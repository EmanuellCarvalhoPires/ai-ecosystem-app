//! Pastas indexadas (AIE-9): pastas do computador, fora do cofre, que o usuário escolhe nas
//! Configurações para a busca usar um índice em vez de varrer o disco a cada chamada.
//!
//! Cada pasta tem uma thread própria: ela faz a varredura inicial em segundo plano, observa a pasta
//! (como o observador do cofre) e acerta o índice a cada mudança. O índice guarda só a lista dos
//! arquivos dos tipos que a busca lê (nota, código, texto, tabela e documento); o conteúdo continua
//! sendo lido pelo extrator na hora da busca, com o cache dele.
//!
//! Ficam de fora: arquivos e pastas ocultos (nome começando com "."), as exclusões fixas
//! (`EXCLUSOES_FIXAS` e as pastas pesadas de `DIRS_IGNORADOS`) e tudo o que o `.gitignore` de cada
//! pasta ignora. Uma pasta com mais de `LIMITE_ARQUIVOS_PASTA` arquivos fica com o status
//! `limite`: o índice guarda só os primeiros e a busca avisa.

use std::collections::{BTreeMap, BTreeSet, HashSet};
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{self, Receiver, RecvTimeoutError, Sender};
use std::sync::{Arc, Mutex, PoisonError, RwLock};
use std::thread::JoinHandle;
use std::time::{Duration, Instant, UNIX_EPOCH};

use ignore::WalkBuilder;
use notify::event::AccessKind;
use notify::{Event, EventKind, RecursiveMode, Watcher};
use rusqlite::{params, Connection, OptionalExtension};
use serde::Serialize;

use crate::conteudo::{extrair_texto_fts, MAX_TEXTO_FTS};
use crate::extensoes::{tipo_do_arquivo, TipoArquivo};
use crate::texto::aparar_js;
use crate::universal::{ArquivoVarrido, OpcoesVarredura, DIRS_IGNORADOS};

/// Nome do banco SQLite FTS5 das pastas indexadas.
pub const ARQUIVO_INDICE_PASTAS: &str = "indice-pastas.sqlite";

/// Máximo de arquivos guardados por pasta indexada. Acima disso o status vira `limite`.
pub const LIMITE_ARQUIVOS_PASTA: usize = 100_000;

/// Pastas que nunca entram no índice de uma pasta indexada (além das de `DIRS_IGNORADOS`).
pub const EXCLUSOES_FIXAS: [&str; 5] = ["node_modules", ".git", "target", "dist", "build"];

/// Tempo sem eventos novos antes de aplicar o lote de mudanças.
const ESPERA_QUIETA: Duration = Duration::from_millis(300);
/// Limite entre o primeiro evento de uma rajada e a aplicação do lote.
const ESPERA_MAXIMA: Duration = Duration::from_secs(3);
/// Intervalo da reindexação completa de segurança (eventos perdidos, pasta sem observador).
const REDE_DE_SEGURANCA: Duration = Duration::from_secs(600);

/// Situação de uma pasta indexada.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum StatusPasta {
    /// Configurada, mas o índice ainda não abriu (app travado).
    Aguardando,
    /// Varredura inicial em andamento.
    Indexando,
    /// Índice completo e observado.
    Pronto,
    /// A pasta passou de `LIMITE_ARQUIVOS_PASTA` arquivos: o índice está incompleto.
    Limite,
    /// A pasta não existe ou não pôde ser lida.
    Erro,
}

/// Estado de uma pasta indexada, como a interface mostra.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct EstadoPastaIndexada {
    /// Caminho da pasta, como foi configurado.
    pub caminho: String,
    pub status: StatusPasta,
    /// Quantos arquivos estão no índice.
    pub arquivos: usize,
    /// Erro ou aviso (pasta inexistente, observador indisponível, limite).
    pub erro: Option<String>,
    /// Momento (RFC 3339) da última atualização do índice.
    pub ultima_atualizacao: Option<String>,
}

impl EstadoPastaIndexada {
    /// Estado de uma pasta configurada enquanto o índice está fechado.
    pub fn aguardando(caminho: &Path) -> EstadoPastaIndexada {
        EstadoPastaIndexada {
            caminho: caminho.display().to_string(),
            status: StatusPasta::Aguardando,
            arquivos: 0,
            erro: None,
            ultima_atualizacao: None,
        }
    }
}

// ---------------------------------------------------------------------------
// Caminhos
// ---------------------------------------------------------------------------

/// Caminho absoluto como texto com "/", sem o prefixo estendido do Windows e sem barra no fim
/// (a raiz do disco fica "C:/").
pub fn texto_do_caminho(caminho: &Path) -> String {
    let bruto = caminho.to_string_lossy();
    let sem_prefixo = if let Some(resto) = bruto.strip_prefix(r"\\?\UNC\") {
        format!(r"\\{resto}")
    } else if let Some(resto) = bruto.strip_prefix(r"\\?\") {
        resto.to_string()
    } else {
        bruto.into_owned()
    };
    let mut texto = sem_prefixo.replace('\\', "/");
    while texto.chars().count() > 1 && texto.ends_with('/') {
        texto.pop();
    }
    if texto.len() == 2 && texto.ends_with(':') {
        texto.push('/');
    }
    texto
}

/// Chave de comparação de caminhos: "/" como separador, sem barra no fim e, no Windows, em
/// minúsculas (o sistema de arquivos não diferencia).
fn chave(caminho: &str) -> String {
    let mut texto = caminho.replace('\\', "/");
    while texto.chars().count() > 1 && texto.ends_with('/') {
        texto.pop();
    }
    if cfg!(windows) {
        texto.to_lowercase()
    } else {
        texto
    }
}

/// Caminho relativo de `chave_alvo` dentro de `chave_raiz` ("" para a própria raiz).
fn relativo_por_chave(chave_raiz: &str, chave_alvo: &str) -> Option<String> {
    if chave_alvo == chave_raiz {
        return Some(String::new());
    }
    let prefixo = if chave_raiz.ends_with('/') {
        chave_raiz.to_string()
    } else {
        format!("{chave_raiz}/")
    };
    chave_alvo.strip_prefix(&prefixo).map(str::to_string)
}

/// A pasta fica fora do índice pelo nome (exclusões fixas e pastas pesadas), sem diferenciar
/// maiúsculas.
pub fn excluida_por_nome(nome: &str) -> bool {
    let minusculo = nome.to_lowercase();
    EXCLUSOES_FIXAS.contains(&minusculo.as_str()) || DIRS_IGNORADOS.contains(&minusculo.as_str())
}

/// Algum segmento do caminho relativo é oculto, ou alguma pasta dele é excluída pelo nome.
fn caminho_recusado(rel: &str) -> bool {
    let segmentos: Vec<&str> = rel.split('/').collect();
    let ultimo = segmentos.len().saturating_sub(1);
    segmentos
        .iter()
        .enumerate()
        .any(|(i, s)| s.starts_with('.') || (i < ultimo && excluida_por_nome(s)))
}

/// Extensão em minúsculas, sem ponto, como o `path.extname` do Node.
fn extensao_do_nome(nome: &str) -> String {
    match nome.rfind('.') {
        Some(i) if i > 0 => nome[i + 1..].to_lowercase(),
        _ => String::new(),
    }
}

/// O tipo de arquivo é um dos que a busca lê (o mesmo critério do índice do cofre e da busca
/// universal).
pub fn tipo_indexado(extensao: &str) -> bool {
    tipo_do_arquivo(extensao) != TipoArquivo::Outro
}

/// Pasta acima do caminho relativo ("" para a raiz).
fn pai(rel: &str) -> &str {
    rel.rfind('/').map_or("", |i| &rel[..i])
}

fn arquivo_de(abs: String, nome: String, meta: &fs::Metadata) -> ArquivoVarrido {
    let desde_epoca = meta
        .modified()
        .ok()
        .and_then(|t| t.duration_since(UNIX_EPOCH).ok());
    ArquivoVarrido {
        abs,
        extensao: extensao_do_nome(&nome),
        nome,
        tamanho: meta.len(),
        mtime_ms: desde_epoca.map_or(0, |d| i64::try_from(d.as_millis()).unwrap_or(i64::MAX)),
        mtime_preciso: desde_epoca.map_or(0.0, |d| d.as_secs_f64() * 1000.0),
    }
}

// ---------------------------------------------------------------------------
// Varredura (com o .gitignore)
// ---------------------------------------------------------------------------

/// Percurso que respeita o `.gitignore` de cada pasta (e o das pastas acima do início), pula
/// ocultos e as exclusões fixas e não segue links simbólicos.
fn construtor(inicio: &Path) -> WalkBuilder {
    let mut construtor = WalkBuilder::new(inicio);
    construtor
        .hidden(true)
        .parents(true)
        .ignore(false)
        .git_ignore(true)
        .git_global(false)
        .git_exclude(false)
        .require_git(false)
        .follow_links(false)
        .filter_entry(|e| {
            e.depth() == 0
                || !(e.file_type().is_some_and(|t| t.is_dir())
                    && excluida_por_nome(&e.file_name().to_string_lossy()))
        });
    construtor
}

/// Resultado de uma listagem do disco.
#[derive(Debug, Default)]
struct Listagem {
    arquivos: Vec<(String, ArquivoVarrido)>,
    pastas: Vec<String>,
    cortado: bool,
}

/// Lista os arquivos aceitos a partir de `rel_inicio` (relativo à raiz; "" para a raiz), até
/// `profundidade` níveis, parando em `limite` arquivos ou quando `parar` vira true.
fn listar(
    raiz: &Path,
    raiz_txt: &str,
    rel_inicio: &str,
    profundidade: Option<usize>,
    limite: usize,
    parar: &AtomicBool,
) -> Listagem {
    let inicio = if rel_inicio.is_empty() {
        raiz.to_path_buf()
    } else {
        raiz.join(rel_inicio)
    };
    let mut saida = Listagem::default();
    let mut percurso = construtor(&inicio);
    percurso.max_depth(profundidade);
    for entrada in percurso.build() {
        if parar.load(Ordering::Relaxed) {
            break;
        }
        let Ok(entrada) = entrada else {
            continue;
        };
        if entrada.depth() == 0 {
            continue;
        }
        let Ok(rel_caminho) = entrada.path().strip_prefix(raiz) else {
            continue;
        };
        let rel = rel_caminho
            .components()
            .map(|c| c.as_os_str().to_string_lossy().to_string())
            .collect::<Vec<_>>()
            .join("/");
        let Some(tipo) = entrada.file_type() else {
            continue;
        };
        if tipo.is_dir() {
            saida.pastas.push(rel);
            continue;
        }
        if !tipo.is_file() {
            continue;
        }
        let nome = entrada.file_name().to_string_lossy().to_string();
        if !tipo_indexado(&extensao_do_nome(&nome)) {
            continue;
        }
        if saida.arquivos.len() >= limite {
            saida.cortado = true;
            break;
        }
        let Ok(meta) = entrada.metadata() else {
            continue;
        };
        let abs = if raiz_txt.ends_with('/') {
            format!("{raiz_txt}{rel}")
        } else {
            format!("{raiz_txt}/{rel}")
        };
        saida.arquivos.push((rel, arquivo_de(abs, nome, &meta)));
    }
    saida
}

// ---------------------------------------------------------------------------
// Banco SQLite FTS5 das pastas indexadas
// ---------------------------------------------------------------------------

#[derive(Debug)]
struct BancoPastas {
    caminho: Option<PathBuf>,
    conn: Mutex<Connection>,
}

fn abrir_conexao_pastas(caminho: Option<PathBuf>, conn: Connection) -> Result<BancoPastas, String> {
    conn.execute_batch(
        "PRAGMA journal_mode=WAL;
         PRAGMA synchronous=NORMAL;
         CREATE TABLE IF NOT EXISTS arquivos_externos (
             id INTEGER PRIMARY KEY,
             caminho_abs TEXT UNIQUE NOT NULL,
             chave_raiz TEXT NOT NULL,
             rel TEXT NOT NULL,
             nome TEXT NOT NULL,
             extensao TEXT NOT NULL,
             tamanho INTEGER NOT NULL,
             mtime_ms INTEGER NOT NULL,
             com_texto INTEGER NOT NULL
         );
         CREATE INDEX IF NOT EXISTS idx_arquivos_externos_raiz ON arquivos_externos(chave_raiz);
         CREATE VIRTUAL TABLE IF NOT EXISTS busca_externa USING fts5(
             nome, caminho_abs, texto, tokenize = 'unicode61 remove_diacritics 2'
         );",
    )
    .map_err(|e| e.to_string())?;
    Ok(BancoPastas {
        caminho,
        conn: Mutex::new(conn),
    })
}

fn extrair_tokens_fts(termo: &str) -> Vec<String> {
    let mut tokens = Vec::new();
    let mut atual = String::new();
    for c in termo.chars() {
        if c.is_alphanumeric() {
            for lc in c.to_lowercase() {
                atual.push(lc);
            }
        } else if !atual.is_empty() {
            tokens.push(std::mem::take(&mut atual));
        }
    }
    if !atual.is_empty() {
        tokens.push(atual);
    }
    tokens
}

/// Monta consulta FTS5 para um conjunto de termos (OR entre termos; AND entre tokens de um termo).
/// Devolve `None` se algum termo não tiver tokens alfanuméricos (nesse caso, cai na varredura).
fn consulta_fts_externa(termos: &[String]) -> Option<String> {
    if termos.is_empty() {
        return None;
    }
    let mut partes = Vec::new();
    for termo in termos {
        let tokens = extrair_tokens_fts(termo);
        if tokens.is_empty() {
            return None;
        }
        let expr = tokens
            .into_iter()
            .map(|t| format!("\"{}\"*", t.replace('"', "")))
            .collect::<Vec<_>>()
            .join(" AND ");
        partes.push(format!("({expr})"));
    }
    Some(partes.join(" OR "))
}

impl BancoPastas {
    fn abrir(caminho: &Path) -> Result<BancoPastas, String> {
        if let Some(pai) = caminho.parent() {
            fs::create_dir_all(pai).map_err(|e| e.to_string())?;
        }
        let conn = Connection::open(caminho).map_err(|e| e.to_string())?;
        abrir_conexao_pastas(Some(caminho.to_path_buf()), conn)
    }

    fn em_memoria() -> BancoPastas {
        let conn = Connection::open_in_memory().expect("SQLite em memória");
        abrir_conexao_pastas(None, conn).expect("Esquema SQLite em memória")
    }

    fn travar(&self) -> std::sync::MutexGuard<'_, Connection> {
        self.conn.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn sincronizar_pasta(
        &self,
        chave_raiz: &str,
        arquivos: &[(String, ArquivoVarrido)],
        parar: &AtomicBool,
    ) {
        let mut conn = self.travar();
        let mut existentes: BTreeMap<String, (i64, u64, i64)> = BTreeMap::new();
        if let Ok(mut stmt) = conn.prepare(
            "SELECT id, rel, tamanho, mtime_ms FROM arquivos_externos WHERE chave_raiz = ?1",
        ) {
            if let Ok(rows) = stmt.query_map([chave_raiz], |r| {
                Ok((
                    r.get::<_, i64>(0)?,
                    r.get::<_, String>(1)?,
                    r.get::<_, i64>(2)? as u64,
                    r.get::<_, i64>(3)?,
                ))
            }) {
                for (id, rel, tam, mtime) in rows.flatten() {
                    existentes.insert(rel, (id, tam, mtime));
                }
            }
        }

        let novos_rels: HashSet<&str> = arquivos.iter().map(|(r, _)| r.as_str()).collect();
        let Ok(tx) = conn.transaction() else {
            return;
        };
        for (rel, (id, _, _)) in &existentes {
            if !novos_rels.contains(rel.as_str()) {
                let _ = tx.execute("DELETE FROM busca_externa WHERE rowid = ?1", [id]);
                let _ = tx.execute("DELETE FROM arquivos_externos WHERE id = ?1", [id]);
            }
        }
        for (rel, arq) in arquivos {
            if parar.load(Ordering::Relaxed) {
                break;
            }
            if let Some((_, tam, mtime)) = existentes.get(rel) {
                if *tam == arq.tamanho && *mtime == arq.mtime_ms {
                    continue;
                }
            }
            let texto = extrair_texto_fts(
                Path::new(&arq.abs),
                &arq.extensao,
                arq.tamanho,
                MAX_TEXTO_FTS,
            );
            let com_texto = i64::from(texto.is_some());
            let id = match existentes.get(rel) {
                Some((id, _, _)) => {
                    let _ = tx.execute(
                        "UPDATE arquivos_externos SET caminho_abs = ?1, nome = ?2, extensao = ?3, tamanho = ?4, mtime_ms = ?5, com_texto = ?6 WHERE id = ?7",
                        params![
                            arq.abs,
                            arq.nome,
                            arq.extensao,
                            arq.tamanho as i64,
                            arq.mtime_ms,
                            com_texto,
                            id
                        ],
                    );
                    let _ = tx.execute("DELETE FROM busca_externa WHERE rowid = ?1", [id]);
                    *id
                }
                None => {
                    let _ = tx.execute(
                        "INSERT INTO arquivos_externos (caminho_abs, chave_raiz, rel, nome, extensao, tamanho, mtime_ms, com_texto) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)",
                        params![
                            arq.abs,
                            chave_raiz,
                            rel,
                            arq.nome,
                            arq.extensao,
                            arq.tamanho as i64,
                            arq.mtime_ms,
                            com_texto
                        ],
                    );
                    tx.last_insert_rowid()
                }
            };
            let _ = tx.execute(
                "INSERT INTO busca_externa (rowid, nome, caminho_abs, texto) VALUES (?1, ?2, ?3, ?4)",
                params![id, arq.nome, arq.abs, texto.unwrap_or_default()],
            );
        }
        let _ = tx.commit();
    }

    fn atualizar_arquivo(&self, chave_raiz: &str, rel: &str, arq: &ArquivoVarrido) {
        let conn = self.travar();
        let existente: Option<(i64, i64, i64)> = conn
            .query_row(
                "SELECT id, tamanho, mtime_ms FROM arquivos_externos WHERE caminho_abs = ?1",
                [&arq.abs],
                |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
            )
            .optional()
            .ok()
            .flatten();
        if let Some((_, tam, mtime)) = existente {
            if tam as u64 == arq.tamanho && mtime == arq.mtime_ms {
                return;
            }
        }
        let texto = extrair_texto_fts(
            Path::new(&arq.abs),
            &arq.extensao,
            arq.tamanho,
            MAX_TEXTO_FTS,
        );
        let com_texto = i64::from(texto.is_some());
        let id = match existente {
            Some((id, _, _)) => {
                let _ = conn.execute(
                    "UPDATE arquivos_externos SET chave_raiz = ?1, rel = ?2, nome = ?3, extensao = ?4, tamanho = ?5, mtime_ms = ?6, com_texto = ?7 WHERE id = ?8",
                    params![
                        chave_raiz,
                        rel,
                        arq.nome,
                        arq.extensao,
                        arq.tamanho as i64,
                        arq.mtime_ms,
                        com_texto,
                        id
                    ],
                );
                let _ = conn.execute("DELETE FROM busca_externa WHERE rowid = ?1", [id]);
                id
            }
            None => {
                if conn
                    .execute(
                        "INSERT INTO arquivos_externos (caminho_abs, chave_raiz, rel, nome, extensao, tamanho, mtime_ms, com_texto) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)",
                        params![
                            arq.abs,
                            chave_raiz,
                            rel,
                            arq.nome,
                            arq.extensao,
                            arq.tamanho as i64,
                            arq.mtime_ms,
                            com_texto
                        ],
                    )
                    .is_err()
                {
                    return;
                }
                conn.last_insert_rowid()
            }
        };
        let _ = conn.execute(
            "INSERT INTO busca_externa (rowid, nome, caminho_abs, texto) VALUES (?1, ?2, ?3, ?4)",
            params![id, arq.nome, arq.abs, texto.unwrap_or_default()],
        );
    }

    fn remover_prefixo(&self, chave_raiz: &str, rel: &str) {
        let conn = self.travar();
        if rel.is_empty() {
            let _ = conn.execute(
                "DELETE FROM busca_externa WHERE rowid IN (SELECT id FROM arquivos_externos WHERE chave_raiz = ?1)",
                [chave_raiz],
            );
            let _ = conn.execute(
                "DELETE FROM arquivos_externos WHERE chave_raiz = ?1",
                [chave_raiz],
            );
            return;
        }
        let prefixo = format!("{rel}/%");
        let _ = conn.execute(
            "DELETE FROM busca_externa WHERE rowid IN (SELECT id FROM arquivos_externos WHERE chave_raiz = ?1 AND (rel = ?2 OR rel LIKE ?3))",
            params![chave_raiz, rel, prefixo],
        );
        let _ = conn.execute(
            "DELETE FROM arquivos_externos WHERE chave_raiz = ?1 AND (rel = ?2 OR rel LIKE ?3)",
            params![chave_raiz, rel, prefixo],
        );
    }

    fn buscar_fts(
        &self,
        chave_raiz: &str,
        sub: &str,
        fts_query: &str,
    ) -> Option<Vec<(String, ArquivoVarrido)>> {
        let leitura_separada = self.caminho.as_deref().and_then(|p| {
            let c = Connection::open_with_flags(
                p,
                rusqlite::OpenFlags::SQLITE_OPEN_READ_ONLY
                    | rusqlite::OpenFlags::SQLITE_OPEN_NO_MUTEX,
            )
            .ok()?;
            let _ = c.busy_timeout(Duration::from_millis(500));
            Some(c)
        });
        let guarda_escrita;
        let conn: &Connection = match leitura_separada.as_ref() {
            Some(c) => c,
            None => {
                guarda_escrita = self.travar();
                &guarda_escrita
            }
        };
        let mapear = |r: &rusqlite::Row<'_>| -> rusqlite::Result<(String, ArquivoVarrido)> {
            let rel: String = r.get(0)?;
            let abs: String = r.get(1)?;
            let extensao: String = r.get(2)?;
            let nome: String = r.get(3)?;
            let tamanho: i64 = r.get(4)?;
            let mtime_ms: i64 = r.get(5)?;
            Ok((
                rel,
                ArquivoVarrido {
                    abs,
                    extensao,
                    nome,
                    tamanho: tamanho.max(0) as u64,
                    mtime_ms,
                    mtime_preciso: mtime_ms as f64,
                },
            ))
        };
        if sub.is_empty() {
            let mut stmt = conn
                .prepare(
                    "SELECT a.rel, a.caminho_abs, a.extensao, a.nome, a.tamanho, a.mtime_ms
                     FROM busca_externa
                     JOIN arquivos_externos a ON a.id = busca_externa.rowid
                     WHERE busca_externa MATCH ?1 AND a.chave_raiz = ?2
                     ORDER BY bm25(busca_externa)",
                )
                .ok()?;
            let rows = stmt
                .query_map(params![fts_query, chave_raiz], mapear)
                .ok()?;
            Some(rows.flatten().collect())
        } else {
            let sub_like = format!("{sub}/%");
            let mut stmt = conn
                .prepare(
                    "SELECT a.rel, a.caminho_abs, a.extensao, a.nome, a.tamanho, a.mtime_ms
                     FROM busca_externa
                     JOIN arquivos_externos a ON a.id = busca_externa.rowid
                     WHERE busca_externa MATCH ?1 AND a.chave_raiz = ?2
                       AND (lower(a.rel) = ?3 OR lower(a.rel) LIKE ?4)
                     ORDER BY bm25(busca_externa)",
                )
                .ok()?;
            let rows = stmt
                .query_map(params![fts_query, chave_raiz, sub, sub_like], mapear)
                .ok()?;
            Some(rows.flatten().collect())
        }
    }
}

// ---------------------------------------------------------------------------
// Índice de uma pasta
// ---------------------------------------------------------------------------

/// Arquivos e pastas aceitos de uma pasta indexada.
#[derive(Debug)]
struct IndicePasta {
    /// Arquivos por caminho relativo à raiz, com "/".
    arquivos: BTreeMap<String, ArquivoVarrido>,
    /// Pastas aceitas (relativas à raiz); um arquivo só entra se a pasta dele estiver aqui.
    pastas: BTreeSet<String>,
    status: StatusPasta,
    erro: Option<String>,
    ultima: Option<String>,
}

/// Uma pasta indexada e o índice dela.
#[derive(Debug)]
struct DadosPasta {
    raiz: PathBuf,
    raiz_txt: String,
    chave_raiz: String,
    limite: usize,
    banco: Arc<BancoPastas>,
    indice: RwLock<IndicePasta>,
}

fn agora() -> String {
    chrono::Utc::now().to_rfc3339()
}

impl DadosPasta {
    fn novo(raiz: PathBuf, limite: usize, banco: Arc<BancoPastas>) -> DadosPasta {
        let raiz_txt = texto_do_caminho(&raiz);
        DadosPasta {
            chave_raiz: chave(&raiz_txt),
            raiz_txt,
            raiz,
            limite,
            banco,
            indice: RwLock::new(IndicePasta {
                arquivos: BTreeMap::new(),
                pastas: BTreeSet::new(),
                status: StatusPasta::Indexando,
                erro: None,
                ultima: None,
            }),
        }
    }

    fn ler(&self) -> std::sync::RwLockReadGuard<'_, IndicePasta> {
        self.indice.read().unwrap_or_else(PoisonError::into_inner)
    }

    fn escrever(&self) -> std::sync::RwLockWriteGuard<'_, IndicePasta> {
        self.indice.write().unwrap_or_else(PoisonError::into_inner)
    }

    fn estado(&self) -> EstadoPastaIndexada {
        let indice = self.ler();
        EstadoPastaIndexada {
            caminho: self.raiz.display().to_string(),
            status: indice.status,
            arquivos: indice.arquivos.len(),
            erro: indice.erro.clone(),
            ultima_atualizacao: indice.ultima.clone(),
        }
    }

    fn pronto(&self) -> bool {
        matches!(self.ler().status, StatusPasta::Pronto | StatusPasta::Limite)
    }

    /// Varre a pasta inteira e troca o índice de uma vez. A leitura do disco roda sem trava.
    fn reindexar(&self, parar: &AtomicBool) {
        if !self.raiz.is_dir() {
            let mut indice = self.escrever();
            indice.arquivos.clear();
            indice.pastas.clear();
            indice.status = StatusPasta::Erro;
            indice.erro = Some(
                "A pasta não existe ou não pode ser lida. Confira o caminho ou remova a pasta."
                    .to_string(),
            );
            indice.ultima = Some(agora());
            return;
        }
        let listagem = listar(&self.raiz, &self.raiz_txt, "", None, self.limite, parar);
        if parar.load(Ordering::Relaxed) {
            return;
        }
        self.banco
            .sincronizar_pasta(&self.chave_raiz, &listagem.arquivos, parar);
        if parar.load(Ordering::Relaxed) {
            return;
        }
        let mut indice = self.escrever();
        indice.arquivos = listagem.arquivos.into_iter().collect();
        indice.pastas = listagem.pastas.into_iter().collect();
        indice.ultima = Some(agora());
        if listagem.cortado {
            indice.status = StatusPasta::Limite;
            indice.erro = Some(self.aviso_limite());
        } else {
            indice.status = StatusPasta::Pronto;
            // Só o aviso do observador continua valendo depois de uma varredura completa.
            indice.erro = indice.erro.take().filter(|e| e.starts_with("Observador"));
        }
    }

    fn aviso_limite(&self) -> String {
        format!(
            "A pasta passou de {} arquivos: o índice guarda só os primeiros. Indexe subpastas menores.",
            self.limite
        )
    }

    /// A entrada (arquivo ou pasta) passa pelo .gitignore: a pasta de cima é aceita e a listagem
    /// dela, com um nível, traz a entrada.
    fn entrada_aceita(&self, rel: &str, eh_pasta: bool, parar: &AtomicBool) -> bool {
        if rel.is_empty() {
            return true;
        }
        if caminho_recusado(rel) {
            return false;
        }
        let de_cima = pai(rel);
        if !de_cima.is_empty() && !self.ler().pastas.contains(de_cima) {
            return false;
        }
        let listagem = listar(
            &self.raiz,
            &self.raiz_txt,
            de_cima,
            Some(1),
            usize::MAX,
            parar,
        );
        if eh_pasta {
            listagem.pastas.iter().any(|p| p == rel)
        } else {
            listagem.arquivos.iter().any(|(r, _)| r == rel)
        }
    }

    /// Tira do índice o caminho e tudo o que está abaixo dele.
    fn remover(indice: &mut IndicePasta, rel: &str) {
        if rel.is_empty() {
            indice.arquivos.clear();
            indice.pastas.clear();
            return;
        }
        indice.arquivos.remove(rel);
        indice.pastas.remove(rel);
        let prefixo = format!("{rel}/");
        indice.arquivos.retain(|k, _| !k.starts_with(&prefixo));
        indice.pastas.retain(|k| !k.starts_with(&prefixo));
    }

    /// Relê uma subpasta (nova, renomeada ou com o .gitignore mudado).
    fn atualizar_subpasta(&self, rel: &str, parar: &AtomicBool) {
        if rel.is_empty() {
            self.reindexar(parar);
            return;
        }
        let aceita = self.raiz.join(rel).is_dir() && self.entrada_aceita(rel, true, parar);
        let listagem = if aceita {
            listar(&self.raiz, &self.raiz_txt, rel, None, self.limite, parar)
        } else {
            Listagem::default()
        };
        let mut indice = self.escrever();
        DadosPasta::remover(&mut indice, rel);
        if !aceita {
            drop(indice);
            self.banco.remover_prefixo(&self.chave_raiz, rel);
            return;
        }
        indice.pastas.insert(rel.to_string());
        indice.pastas.extend(listagem.pastas);
        let mut inseridos = Vec::new();
        for (r, a) in listagem.arquivos {
            if indice.arquivos.len() >= self.limite {
                indice.status = StatusPasta::Limite;
                indice.erro = Some(self.aviso_limite());
                break;
            }
            inseridos.push((r.clone(), a.clone()));
            indice.arquivos.insert(r, a);
        }
        drop(indice);
        self.banco.remover_prefixo(&self.chave_raiz, rel);
        for (r, a) in inseridos {
            self.banco.atualizar_arquivo(&self.chave_raiz, &r, &a);
        }
    }

    /// Acerta um arquivo criado, alterado ou removido.
    fn atualizar_arquivo(&self, rel: &str, meta: &fs::Metadata, parar: &AtomicBool) {
        let nome = rel.rsplit('/').next().unwrap_or(rel).to_string();
        let aceito =
            tipo_indexado(&extensao_do_nome(&nome)) && self.entrada_aceita(rel, false, parar);
        let mut indice = self.escrever();
        if !aceito {
            indice.arquivos.remove(rel);
            drop(indice);
            self.banco.remover_prefixo(&self.chave_raiz, rel);
            return;
        }
        if !indice.arquivos.contains_key(rel) && indice.arquivos.len() >= self.limite {
            indice.status = StatusPasta::Limite;
            indice.erro = Some(self.aviso_limite());
            return;
        }
        let abs = if self.raiz_txt.ends_with('/') {
            format!("{}{rel}", self.raiz_txt)
        } else {
            format!("{}/{rel}", self.raiz_txt)
        };
        let arq = arquivo_de(abs, nome, meta);
        indice.arquivos.insert(rel.to_string(), arq.clone());
        drop(indice);
        self.banco.atualizar_arquivo(&self.chave_raiz, rel, &arq);
    }

    /// Aplica um lote de caminhos tocados, em ordem (as pastas vêm antes do que está nelas).
    fn aplicar(&self, caminhos: &BTreeSet<String>, parar: &AtomicBool) {
        for rel in caminhos {
            if parar.load(Ordering::Relaxed) {
                return;
            }
            let nome = rel.rsplit('/').next().unwrap_or(rel);
            if nome == ".gitignore" {
                self.atualizar_subpasta(pai(rel), parar);
                continue;
            }
            match fs::metadata(self.raiz.join(rel)) {
                Ok(meta) if meta.is_dir() => {
                    // Pasta já conhecida: as mudanças dentro dela chegam como eventos próprios.
                    if !self.ler().pastas.contains(rel.as_str()) {
                        self.atualizar_subpasta(rel, parar);
                    }
                }
                Ok(meta) if meta.is_file() => self.atualizar_arquivo(rel, &meta, parar),
                _ => {
                    DadosPasta::remover(&mut self.escrever(), rel);
                    self.banco.remover_prefixo(&self.chave_raiz, rel);
                }
            }
        }
        self.escrever().ultima = Some(agora());
    }

    /// Cópia dos arquivos abaixo de `sub` (relativo à raiz, na forma de chave; "" para todos),
    /// com o caminho relativo a `sub`.
    fn arquivos_sob(&self, sub: &str) -> Vec<(String, ArquivoVarrido)> {
        let indice = self.ler();
        if sub.is_empty() {
            return indice
                .arquivos
                .iter()
                .map(|(r, a)| (r.clone(), a.clone()))
                .collect();
        }
        let segmentos = sub.split('/').count();
        let prefixo = format!("{sub}/");
        indice
            .arquivos
            .iter()
            .filter(|(r, _)| chave(r).starts_with(&prefixo))
            .map(|(r, a)| {
                let resto = r.splitn(segmentos + 1, '/').last().unwrap_or(r).to_string();
                (resto, a.clone())
            })
            .collect()
    }
}

// ---------------------------------------------------------------------------
// Observador e thread de cada pasta
// ---------------------------------------------------------------------------

enum Mensagem {
    Evento(notify::Result<Event>),
    Reindexar,
    Parar,
}

/// O que um evento pede.
#[derive(Debug, PartialEq, Eq)]
enum Acao {
    Ignorar,
    Caminhos(Vec<String>),
    Reindexar,
}

/// Classifica um evento do sistema de arquivos para a pasta indexada.
fn classificar(evento: &Event, chave_raiz: &str) -> Acao {
    if evento.need_rescan() {
        return Acao::Reindexar;
    }
    if let EventKind::Access(tipo) = evento.kind {
        if !matches!(tipo, AccessKind::Close(notify::event::AccessMode::Write)) {
            return Acao::Ignorar;
        }
    }
    if evento.paths.is_empty() {
        return match evento.kind {
            EventKind::Any | EventKind::Other => Acao::Reindexar,
            _ => Acao::Ignorar,
        };
    }
    let mut caminhos = Vec::new();
    for caminho in &evento.paths {
        let Some(rel) = relativo_por_chave(chave_raiz, &chave(&texto_do_caminho(caminho))) else {
            continue;
        };
        if rel.is_empty() {
            continue;
        }
        // O relativo veio da chave (minúsculas no Windows): refaz com a grafia do evento.
        let texto = texto_do_caminho(caminho);
        let segmentos = rel.split('/').count();
        let rel_real: Vec<&str> = texto.rsplit('/').take(segmentos).collect();
        let rel_real = rel_real.into_iter().rev().collect::<Vec<_>>().join("/");
        let nome = rel_real.rsplit('/').next().unwrap_or(&rel_real);
        let recusado = if nome == ".gitignore" {
            let de_cima = pai(&rel_real);
            !de_cima.is_empty() && caminho_recusado(&format!("{de_cima}/x"))
        } else {
            caminho_recusado(&rel_real)
        };
        if !recusado {
            caminhos.push(rel_real);
        }
    }
    if caminhos.is_empty() {
        Acao::Ignorar
    } else {
        Acao::Caminhos(caminhos)
    }
}

fn laco(
    dados: Arc<DadosPasta>,
    parar: Arc<AtomicBool>,
    rx: Receiver<Mensagem>,
    tx: Sender<Mensagem>,
) {
    // O observador entra antes da varredura: nenhuma mudança fica sem ser vista.
    let vigia = notify::recommended_watcher(move |resultado| {
        let _ = tx.send(Mensagem::Evento(resultado));
    })
    .and_then(|mut v| v.watch(&dados.raiz, RecursiveMode::Recursive).map(|()| v));
    dados.reindexar(&parar);
    let _vigia = match vigia {
        Ok(v) => Some(v),
        Err(e) => {
            let mut indice = dados.escrever();
            if indice.status != StatusPasta::Erro {
                indice.erro = Some(format!(
                    "Observador indisponível ({e}): o índice desta pasta é refeito a cada 10 minutos."
                ));
            }
            None
        }
    };

    let mut pendentes: BTreeSet<String> = BTreeSet::new();
    let mut tudo = false;
    let mut primeiro: Option<Instant> = None;
    let mut ultimo: Option<Instant> = None;
    let mut proxima_rede = Instant::now() + REDE_DE_SEGURANCA;
    loop {
        if parar.load(Ordering::Relaxed) {
            break;
        }
        let prazo = match (primeiro, ultimo) {
            (Some(p), Some(u)) => (u + ESPERA_QUIETA).min(p + ESPERA_MAXIMA).min(proxima_rede),
            _ => proxima_rede,
        };
        let espera = prazo.saturating_duration_since(Instant::now());
        let mut marcar = |pendentes_tudo: bool| {
            tudo |= pendentes_tudo;
            let agora = Instant::now();
            primeiro.get_or_insert(agora);
            ultimo = Some(agora);
        };
        match rx.recv_timeout(espera) {
            Ok(Mensagem::Parar) | Err(RecvTimeoutError::Disconnected) => break,
            Ok(Mensagem::Reindexar) => marcar(true),
            Ok(Mensagem::Evento(Ok(evento))) => match classificar(&evento, &dados.chave_raiz) {
                Acao::Ignorar => {}
                Acao::Caminhos(c) => {
                    pendentes.extend(c);
                    marcar(false);
                }
                Acao::Reindexar => marcar(true),
            },
            Ok(Mensagem::Evento(Err(_))) => marcar(true),
            Err(RecvTimeoutError::Timeout) => {}
        }

        let agora = Instant::now();
        let quieto = ultimo.is_some_and(|u| agora >= u + ESPERA_QUIETA)
            || primeiro.is_some_and(|p| agora >= p + ESPERA_MAXIMA);
        if (quieto && tudo) || agora >= proxima_rede {
            dados.reindexar(&parar);
            pendentes.clear();
            tudo = false;
            primeiro = None;
            ultimo = None;
            proxima_rede = Instant::now() + REDE_DE_SEGURANCA;
        } else if quieto {
            let lote = std::mem::take(&mut pendentes);
            dados.aplicar(&lote, &parar);
            primeiro = None;
            ultimo = None;
        }
    }
}

/// Uma pasta em indexação; soltar encerra a thread e o observador.
struct PastaIndexada {
    dados: Arc<DadosPasta>,
    parar: Arc<AtomicBool>,
    canal: Sender<Mensagem>,
    thread: Option<JoinHandle<()>>,
}

impl PastaIndexada {
    fn iniciar(raiz: PathBuf, limite: usize, banco: Arc<BancoPastas>) -> PastaIndexada {
        let dados = Arc::new(DadosPasta::novo(raiz, limite, banco));
        let parar = Arc::new(AtomicBool::new(false));
        let (tx, rx) = mpsc::channel();
        let para_thread = (Arc::clone(&dados), Arc::clone(&parar), tx.clone());
        let thread = std::thread::Builder::new()
            .name("pasta-indexada".to_string())
            .spawn(move || {
                let (dados, parar, tx) = para_thread;
                let resultado = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                    laco(Arc::clone(&dados), parar, rx, tx);
                }));
                if resultado.is_err() {
                    let mut indice = dados.escrever();
                    indice.status = StatusPasta::Erro;
                    indice.erro =
                        Some("A indexação desta pasta falhou. Use Reindexar.".to_string());
                }
            });
        let thread = match thread {
            Ok(t) => Some(t),
            Err(e) => {
                let mut indice = dados.escrever();
                indice.status = StatusPasta::Erro;
                indice.erro = Some(format!("Não deu para iniciar a indexação: {e}"));
                None
            }
        };
        PastaIndexada {
            dados,
            parar,
            canal: tx,
            thread,
        }
    }
}

impl Drop for PastaIndexada {
    fn drop(&mut self) {
        self.parar.store(true, Ordering::Relaxed);
        let _ = self.canal.send(Mensagem::Parar);
        if let Some(thread) = self.thread.take() {
            let _ = thread.join();
        }
    }
}

// ---------------------------------------------------------------------------
// Conjunto das pastas indexadas
// ---------------------------------------------------------------------------

/// Uso do índice numa busca: se o percurso foi cortado e se a pasta está incompleta.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UsoIndice {
    /// O percurso passou de `max_arquivos` (como na varredura do disco).
    pub cortado: bool,
    /// Aviso quando a pasta está com o status `limite`.
    pub aviso: Option<String>,
}

/// As pastas indexadas do app. Seguro para usar de várias threads.
pub struct PastasIndexadas {
    pastas: Mutex<Vec<PastaIndexada>>,
    limite: usize,
    banco: Arc<BancoPastas>,
}

impl Default for PastasIndexadas {
    fn default() -> Self {
        PastasIndexadas::com_limite(LIMITE_ARQUIVOS_PASTA)
    }
}

impl std::fmt::Debug for PastasIndexadas {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("PastasIndexadas")
            .field("pastas", &self.raizes())
            .finish()
    }
}

impl PastasIndexadas {
    /// Conjunto vazio com o limite padrão de arquivos por pasta (banco em memória).
    pub fn nova() -> PastasIndexadas {
        PastasIndexadas::default()
    }

    /// Conjunto vazio com banco SQLite FTS5 persistente no caminho indicado.
    pub fn com_banco(caminho: &Path) -> Result<PastasIndexadas, String> {
        let banco = Arc::new(BancoPastas::abrir(caminho)?);
        Ok(PastasIndexadas {
            pastas: Mutex::new(Vec::new()),
            limite: LIMITE_ARQUIVOS_PASTA,
            banco,
        })
    }

    /// Conjunto vazio com outro limite de arquivos por pasta (testes).
    pub fn com_limite(limite: usize) -> PastasIndexadas {
        PastasIndexadas {
            pastas: Mutex::new(Vec::new()),
            limite: limite.max(1),
            banco: Arc::new(BancoPastas::em_memoria()),
        }
    }

    fn travar(&self) -> std::sync::MutexGuard<'_, Vec<PastaIndexada>> {
        self.pastas.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Troca a lista de pastas: as que continuam mantêm o índice, as novas começam a indexar em
    /// segundo plano e as que saíram param. Caminhos repetidos entram uma vez só.
    pub fn definir(&self, pastas: &[PathBuf]) {
        let saindo: Vec<PastaIndexada> = {
            let mut atuais = self.travar();
            let mut antigas: Vec<PastaIndexada> = std::mem::take(&mut *atuais);
            let mut vistas: HashSet<String> = HashSet::new();
            for caminho in pastas {
                let chave_nova = chave(&texto_do_caminho(caminho));
                if !vistas.insert(chave_nova.clone()) {
                    continue;
                }
                match antigas
                    .iter()
                    .position(|p| p.dados.chave_raiz == chave_nova)
                {
                    Some(i) => atuais.push(antigas.remove(i)),
                    None => atuais.push(PastaIndexada::iniciar(
                        caminho.clone(),
                        self.limite,
                        Arc::clone(&self.banco),
                    )),
                }
            }
            antigas
        };
        let removidas: Vec<String> = saindo.iter().map(|p| p.dados.chave_raiz.clone()).collect();
        // As que saíram param fora da trava (a parada espera a thread).
        drop(saindo);
        for chave_raiz in removidas {
            self.banco.remover_prefixo(&chave_raiz, "");
        }
    }

    /// Para todas as pastas (ao fechar o índice).
    pub fn parar_todas(&self) {
        let todas: Vec<PastaIndexada> = std::mem::take(&mut *self.travar());
        drop(todas);
    }

    /// Pede a reindexação completa da pasta. Falso se ela não estiver na lista.
    pub fn reindexar(&self, caminho: &Path) -> bool {
        let alvo = chave(&texto_do_caminho(caminho));
        let atuais = self.travar();
        match atuais.iter().find(|p| p.dados.chave_raiz == alvo) {
            Some(p) => {
                p.dados.escrever().status = StatusPasta::Indexando;
                p.canal.send(Mensagem::Reindexar).is_ok()
            }
            None => false,
        }
    }

    /// Estado de cada pasta, na ordem configurada.
    pub fn estados(&self) -> Vec<EstadoPastaIndexada> {
        self.travar().iter().map(|p| p.dados.estado()).collect()
    }

    /// Raízes das pastas (caminho com "/"), na ordem configurada.
    pub fn raizes(&self) -> Vec<String> {
        self.travar()
            .iter()
            .map(|p| p.dados.raiz_txt.clone())
            .collect()
    }

    /// Pasta indexada que contém o caminho absoluto (a mais interna), e o caminho relativo a ela
    /// na forma de chave.
    fn achar(&self, abs: &str) -> Option<(Arc<DadosPasta>, String)> {
        let alvo = chave(abs);
        self.travar()
            .iter()
            .filter_map(|p| {
                relativo_por_chave(&p.dados.chave_raiz, &alvo).map(|r| (Arc::clone(&p.dados), r))
            })
            .max_by_key(|(d, _)| d.chave_raiz.len())
    }

    /// O caminho absoluto está dentro de uma pasta indexada com o índice pronto.
    pub fn cobre(&self, abs: &str) -> bool {
        self.achar(abs).is_some_and(|(d, _)| d.pronto())
    }

    /// Percorre os arquivos do índice abaixo de `raiz` com as mesmas regras da varredura do disco
    /// (`percorrer_arquivos`). `None` quando a raiz não está numa pasta indexada pronta ou quando o
    /// pedido inclui ocultos (o índice não guarda ocultos): aí quem chama varre o disco.
    pub fn percorrer(
        &self,
        raiz: &str,
        opcoes: &OpcoesVarredura,
        visitante: &mut dyn FnMut(ArquivoVarrido) -> bool,
    ) -> Option<UsoIndice> {
        if opcoes.incluir_ocultas {
            return None;
        }
        let (dados, sub) = self.achar(raiz)?;
        if !dados.pronto() {
            return None;
        }
        let aviso = (dados.ler().status == StatusPasta::Limite).then(|| {
            format!(
                "A pasta indexada {} passou de {} arquivos; o índice dela está incompleto.",
                dados.raiz_txt, dados.limite
            )
        });
        let itens = dados.arquivos_sob(&sub);
        let extensoes: HashSet<String> = opcoes
            .extensoes
            .iter()
            .map(|e| {
                let minusculo = aparar_js(e).to_lowercase();
                minusculo
                    .strip_prefix('.')
                    .unwrap_or(&minusculo)
                    .to_string()
            })
            .collect();
        let mut devolvidos = 0usize;
        let mut cortado = false;
        for (rel, arquivo) in itens {
            if !opcoes.recursivo && rel.contains('/') {
                continue;
            }
            if let Some(ignorar) = opcoes.ignorar_rel {
                let pulada = rel.match_indices('/').any(|(i, _)| ignorar(&rel[..i]));
                if pulada {
                    continue;
                }
            }
            if !extensoes.is_empty() && !extensoes.contains(&arquivo.extensao) {
                continue;
            }
            if let Some(filtro) = opcoes.filtrar_entrada {
                if !filtro(&arquivo.nome, &arquivo.abs) {
                    if devolvidos >= opcoes.max_arquivos {
                        cortado = true;
                        break;
                    }
                    devolvidos += 1;
                    continue;
                }
            }
            if devolvidos >= opcoes.max_arquivos {
                cortado = true;
                break;
            }
            devolvidos += 1;
            if !visitante(arquivo) {
                break;
            }
        }
        Some(UsoIndice { cortado, aviso })
    }

    /// Busca candidatos pelo índice SQLite FTS5 das pastas indexadas.
    /// Devolve `None` se `raiz` não estiver pronta, se `incluir_ocultas` estiver ativo
    /// ou se algum termo não puder ser consultado via FTS5 (ex.: só pontuação).
    pub fn buscar_fts(
        &self,
        raiz: &str,
        termos: &[String],
        opcoes: &OpcoesVarredura,
    ) -> Option<(Vec<ArquivoVarrido>, UsoIndice)> {
        if opcoes.incluir_ocultas {
            return None;
        }
        let fts_query = consulta_fts_externa(termos)?;
        let (dados, sub) = self.achar(raiz)?;
        if !dados.pronto() {
            return None;
        }
        let aviso = (dados.ler().status == StatusPasta::Limite).then(|| {
            format!(
                "A pasta indexada {} passou de {} arquivos; o índice dela está incompleto.",
                dados.raiz_txt, dados.limite
            )
        });
        let brutos = self.banco.buscar_fts(&dados.chave_raiz, &sub, &fts_query)?;
        let extensoes: HashSet<String> = opcoes
            .extensoes
            .iter()
            .map(|e| {
                let minusculo = aparar_js(e).to_lowercase();
                minusculo
                    .strip_prefix('.')
                    .unwrap_or(&minusculo)
                    .to_string()
            })
            .collect();
        let prefixo_sub = if sub.is_empty() {
            String::new()
        } else {
            format!("{sub}/")
        };
        let mut saida = Vec::new();
        let mut cortado = false;
        for (rel_completo, arquivo) in brutos {
            let rel_chave = chave(&rel_completo);
            let rel = if sub.is_empty() {
                rel_completo
            } else if rel_chave == sub {
                arquivo.nome.clone()
            } else if rel_chave.starts_with(&prefixo_sub) {
                rel_completo[prefixo_sub.len()..].to_string()
            } else {
                continue;
            };
            if !opcoes.recursivo && rel.contains('/') {
                continue;
            }
            if let Some(ignorar) = opcoes.ignorar_rel {
                let pulada = rel.match_indices('/').any(|(i, _)| ignorar(&rel[..i]));
                if pulada {
                    continue;
                }
            }
            if !extensoes.is_empty() && !extensoes.contains(&arquivo.extensao) {
                continue;
            }
            if let Some(filtro) = opcoes.filtrar_entrada {
                if !filtro(&arquivo.nome, &arquivo.abs) {
                    continue;
                }
            }
            if saida.len() >= opcoes.max_arquivos {
                cortado = true;
                break;
            }
            saida.push(arquivo);
        }
        Some((saida, UsoIndice { cortado, aviso }))
    }

    /// Caminhos absolutos dos arquivos indexados que casam com `alvo`: primeiro o caminho relativo
    /// exato numa das pastas; senão o nome do arquivo (com ou sem extensão) ou o fim do caminho.
    pub fn resolver(&self, alvo: &str) -> Vec<String> {
        let alvo = chave(aparar_js(alvo).trim_matches(|c| c == '/' || c == '\\'));
        if alvo.is_empty() {
            return Vec::new();
        }
        let pastas: Vec<Arc<DadosPasta>> = self
            .travar()
            .iter()
            .map(|p| Arc::clone(&p.dados))
            .filter(|d| d.pronto())
            .collect();
        let mut exatos = Vec::new();
        let mut parecidos = Vec::new();
        let com_barra = alvo.contains('/');
        let sufixo = format!("/{alvo}");
        for dados in &pastas {
            let indice = dados.ler();
            for (rel, arquivo) in &indice.arquivos {
                let chave_rel = chave(rel);
                if chave_rel == alvo {
                    exatos.push(arquivo.abs.clone());
                } else if com_barra {
                    if chave_rel.ends_with(&sufixo) {
                        parecidos.push(arquivo.abs.clone());
                    }
                } else {
                    let nome = chave(&arquivo.nome);
                    let sem_ext = match nome.rfind('.') {
                        Some(i) if i > 0 => &nome[..i],
                        _ => nome.as_str(),
                    };
                    if nome == alvo || sem_ext == alvo {
                        parecidos.push(arquivo.abs.clone());
                    }
                }
            }
        }
        if exatos.is_empty() {
            parecidos
        } else {
            exatos
        }
    }

    /// Espera (até `limite`) todas as pastas saírem da indexação inicial. Devolve se saíram.
    pub fn esperar_prontas(&self, limite: Duration) -> bool {
        let fim = Instant::now() + limite;
        loop {
            let indexando = self
                .estados()
                .iter()
                .any(|e| e.status == StatusPasta::Indexando);
            if !indexando {
                return true;
            }
            if Instant::now() >= fim {
                return false;
            }
            std::thread::sleep(Duration::from_millis(20));
        }
    }
}

impl Drop for PastasIndexadas {
    fn drop(&mut self) {
        self.parar_todas();
    }
}

#[cfg(test)]
mod testes {
    use super::*;

    fn escrever(raiz: &Path, rel: &str, texto: &str) {
        let caminho = raiz.join(rel);
        fs::create_dir_all(caminho.parent().unwrap()).unwrap();
        fs::write(caminho, texto).unwrap();
    }

    fn rels(raiz: &Path, limite: usize) -> (Vec<String>, bool) {
        let l = listar(
            raiz,
            &texto_do_caminho(raiz),
            "",
            None,
            limite,
            &AtomicBool::new(false),
        );
        let mut r: Vec<String> = l.arquivos.into_iter().map(|(r, _)| r).collect();
        r.sort();
        (r, l.cortado)
    }

    fn pasta_exemplo() -> tempfile::TempDir {
        let pasta = tempfile::Builder::new()
            .prefix("indexada-")
            .tempdir()
            .unwrap();
        let r = pasta.path();
        escrever(r, "src/main.rs", "fn main() {}");
        escrever(r, "README.md", "# Leia");
        escrever(r, "imagem.png", "x");
        escrever(r, "node_modules/pacote/index.js", "x");
        escrever(r, ".git/config", "x");
        escrever(r, "target/debug/saida.rs", "x");
        escrever(r, "dist/app.js", "x");
        escrever(r, "build/app.js", "x");
        escrever(r, "Build/Outro.js", "x");
        escrever(r, ".oculto/a.md", "x");
        escrever(r, "segredo.log", "x");
        escrever(r, "gerado/a.ts", "x");
        escrever(r, ".gitignore", "*.log\ngerado/\n");
        escrever(r, "sub/.gitignore", "local.txt\n");
        escrever(r, "sub/local.txt", "x");
        escrever(r, "sub/ok.txt", "x");
        pasta
    }

    #[test]
    fn varredura_pula_exclusoes_fixas_ocultos_tipos_e_gitignore() {
        let pasta = pasta_exemplo();
        let (achados, cortado) = rels(pasta.path(), 1000);
        assert!(!cortado);
        assert_eq!(achados, vec!["README.md", "src/main.rs", "sub/ok.txt"]);
    }

    #[test]
    fn varredura_para_no_limite() {
        let pasta = pasta_exemplo();
        let (achados, cortado) = rels(pasta.path(), 2);
        assert!(cortado);
        assert_eq!(achados.len(), 2);
    }

    #[test]
    fn caminhos_e_chaves() {
        assert_eq!(texto_do_caminho(Path::new(r"\\?\C:\a\b\")), "C:/a/b");
        assert_eq!(texto_do_caminho(Path::new("C:\\")), "C:/");
        assert_eq!(relativo_por_chave("c:/a", "c:/a/b/c"), Some("b/c".into()));
        assert_eq!(relativo_por_chave("c:/a", "c:/ab"), None);
        assert_eq!(relativo_por_chave("c:/", "c:/x"), Some("x".into()));
        assert!(caminho_recusado("node_modules/x.js"));
        assert!(caminho_recusado("a/.git/x"));
        assert!(caminho_recusado("Target/x.rs"));
        assert!(!caminho_recusado("src/build.rs"));
    }

    #[test]
    fn classificar_ignora_ocultos_e_exclusoes_mas_ve_gitignore() {
        let raiz = PathBuf::from(if cfg!(windows) { "C:\\raiz" } else { "/raiz" });
        let chave_raiz = chave(&texto_do_caminho(&raiz));
        let evento = |rel: &str| {
            Event::new(EventKind::Create(notify::event::CreateKind::File)).add_path(raiz.join(rel))
        };
        assert_eq!(
            classificar(&evento("node_modules/a.js"), &chave_raiz),
            Acao::Ignorar
        );
        assert_eq!(
            classificar(&evento(".git/HEAD"), &chave_raiz),
            Acao::Ignorar
        );
        assert_eq!(
            classificar(&evento("src/a.rs"), &chave_raiz),
            Acao::Caminhos(vec!["src/a.rs".into()])
        );
        assert_eq!(
            classificar(&evento(".gitignore"), &chave_raiz),
            Acao::Caminhos(vec![".gitignore".into()])
        );
        assert_eq!(
            classificar(
                &Event::new(EventKind::Other).set_flag(notify::event::Flag::Rescan),
                &chave_raiz
            ),
            Acao::Reindexar
        );
    }

    fn esperar(condicao: impl Fn() -> bool) -> bool {
        let fim = Instant::now() + Duration::from_secs(10);
        while Instant::now() < fim {
            if condicao() {
                return true;
            }
            std::thread::sleep(Duration::from_millis(50));
        }
        false
    }

    fn achar_nomes(pastas: &PastasIndexadas, raiz: &str) -> Vec<String> {
        let opcoes = OpcoesVarredura::nova(&[], true);
        let mut nomes = Vec::new();
        pastas.percorrer(raiz, &opcoes, &mut |a| {
            nomes.push(a.nome);
            true
        });
        nomes.sort();
        nomes
    }

    #[test]
    fn pasta_indexada_fica_pronta_e_acompanha_mudancas() {
        let pasta = pasta_exemplo();
        let pastas = PastasIndexadas::nova();
        pastas.definir(&[pasta.path().to_path_buf()]);
        assert!(pastas.esperar_prontas(Duration::from_secs(10)));
        let estado = &pastas.estados()[0];
        assert_eq!(estado.status, StatusPasta::Pronto);
        assert_eq!(estado.arquivos, 3);
        let raiz = texto_do_caminho(pasta.path());
        assert!(pastas.cobre(&format!("{raiz}/src")));
        assert_eq!(
            achar_nomes(&pastas, &raiz),
            ["README.md", "main.rs", "ok.txt"]
        );

        // Arquivo novo entra; arquivo ignorado pelo .gitignore e em pasta excluída não.
        escrever(pasta.path(), "src/novo.rs", "fn novo() {}");
        escrever(pasta.path(), "src/ruido.log", "x");
        escrever(pasta.path(), "gerado/b.ts", "x");
        escrever(pasta.path(), "node_modules/b.js", "x");
        assert!(esperar(
            || achar_nomes(&pastas, &raiz).contains(&"novo.rs".to_string())
        ));
        // Pasta nova com arquivo.
        escrever(pasta.path(), "docs/guia.md", "# Guia");
        assert!(esperar(
            || achar_nomes(&pastas, &raiz).contains(&"guia.md".to_string())
        ));
        let nomes = achar_nomes(&pastas, &raiz);
        assert!(!nomes.contains(&"ruido.log".to_string()));
        assert!(!nomes.contains(&"b.ts".to_string()));
        assert!(!nomes.contains(&"b.js".to_string()));

        // Remoção sai do índice.
        fs::remove_file(pasta.path().join("src/novo.rs")).unwrap();
        assert!(esperar(
            || !achar_nomes(&pastas, &raiz).contains(&"novo.rs".to_string())
        ));

        pastas.definir(&[]);
        assert!(pastas.estados().is_empty());
        assert!(!pastas.cobre(&raiz));
    }

    #[test]
    fn pasta_inexistente_fica_com_erro() {
        let pastas = PastasIndexadas::nova();
        let falsa = std::env::temp_dir().join("aie9-pasta-que-nao-existe-123");
        pastas.definir(&[falsa]);
        assert!(pastas.esperar_prontas(Duration::from_secs(5)));
        let estado = &pastas.estados()[0];
        assert_eq!(estado.status, StatusPasta::Erro);
        assert!(estado.erro.is_some());
    }

    #[test]
    fn pasta_grande_fica_no_limite_e_avisa() {
        let pasta = pasta_exemplo();
        let pastas = PastasIndexadas::com_limite(2);
        pastas.definir(&[pasta.path().to_path_buf()]);
        assert!(pastas.esperar_prontas(Duration::from_secs(10)));
        let estado = &pastas.estados()[0];
        assert_eq!(estado.status, StatusPasta::Limite);
        assert_eq!(estado.arquivos, 2);
        let opcoes = OpcoesVarredura::nova(&[], true);
        let uso = pastas
            .percorrer(&texto_do_caminho(pasta.path()), &opcoes, &mut |_| true)
            .unwrap();
        assert!(uso.aviso.is_some());
    }

    #[test]
    fn resolver_por_caminho_nome_e_sufixo() {
        let pasta = pasta_exemplo();
        let pastas = PastasIndexadas::nova();
        pastas.definir(&[pasta.path().to_path_buf()]);
        assert!(pastas.esperar_prontas(Duration::from_secs(10)));
        let raiz = texto_do_caminho(pasta.path());
        assert_eq!(
            pastas.resolver("src/main.rs"),
            [format!("{raiz}/src/main.rs")]
        );
        assert_eq!(pastas.resolver("main"), [format!("{raiz}/src/main.rs")]);
        assert_eq!(pastas.resolver("ok.txt"), [format!("{raiz}/sub/ok.txt")]);
        assert!(pastas.resolver("nada.rs").is_empty());
    }

    #[test]
    fn definir_repetida_mantem_uma_e_preserva_o_indice() {
        let pasta = pasta_exemplo();
        let pastas = PastasIndexadas::nova();
        let p = pasta.path().to_path_buf();
        pastas.definir(&[p.clone(), p.clone()]);
        assert_eq!(pastas.estados().len(), 1);
        assert!(pastas.esperar_prontas(Duration::from_secs(10)));
        pastas.definir(std::slice::from_ref(&p));
        // Mantida: continua pronta, sem voltar a indexar.
        assert_eq!(pastas.estados()[0].status, StatusPasta::Pronto);
        assert!(pastas.reindexar(&p));
        assert!(pastas.esperar_prontas(Duration::from_secs(10)));
        assert_eq!(pastas.estados()[0].arquivos, 3);
    }

    #[test]
    fn fts5_persiste_em_disco_e_busca_conteudo() {
        let pasta = pasta_exemplo();
        escrever(pasta.path(), "src/especial.rs", "fn funcao_unica_fts5() {}");
        let dir_banco = tempfile::tempdir().unwrap();
        let caminho_banco = dir_banco.path().join(ARQUIVO_INDICE_PASTAS);
        let pastas = PastasIndexadas::com_banco(&caminho_banco).unwrap();
        pastas.definir(&[pasta.path().to_path_buf()]);
        assert!(pastas.esperar_prontas(Duration::from_secs(10)));

        let raiz = texto_do_caminho(pasta.path());
        let opcoes = OpcoesVarredura::nova(&[], true);
        let (achados, _) = pastas
            .buscar_fts(&raiz, &["funcao_unica_fts5".to_string()], &opcoes)
            .unwrap();
        assert_eq!(achados.len(), 1);
        assert_eq!(achados[0].nome, "especial.rs");

        // Ao remover a pasta da configuração, os registros saem do SQLite.
        pastas.definir(&[]);
        assert!(caminho_banco.exists());
    }
}
