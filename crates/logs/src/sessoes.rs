//! Leitura das sessões do Claude Code, do Antigravity e do Grok Build para a tela Sessões de IA do app.
//!
//! Só leitura: nada aqui grava transcripts, checkpoints nem notas. A lista lê apenas o começo
//! de cada transcript; a leitura de uma sessão lê o arquivo inteiro (com limite).

use std::collections::hash_map::DefaultHasher;
use std::collections::{BTreeMap, HashMap, HashSet};
use std::fs::{self, File};
use std::hash::{Hash, Hasher};
use std::io::Read;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{LazyLock, Mutex};
use std::time::UNIX_EPOCH;

use ai_ecosystem_core::agentes::{homes_antigravity, TipoAgente};
use serde::Serialize;

use crate::antigravity::decodificar_passos_com_imagens;
use crate::antigravity_banco::{carimbo_banco, ler_passos_com_midia, ler_resumos, ResumoConversa};
use crate::antigravity_transcript::{
    comeco_de_chamada_do_app, ler_transcript_full, ler_transcript_full_com_imagens,
};
use crate::classificar::{eh_nao_interativa, pai_do_fork};
use crate::imagens::{ImagemExtraida, OrigemImagem};
use crate::localizador::{ArquivoSubagente, InfoSessaoJson, InfoSubagente, Localizador};
use crate::transcript::{
    analisar_texto, analisar_texto_completo, EstadoTranscript, OpcoesTranscript, Turno,
};

/// Máximo de bytes lidos do começo de cada transcript na listagem.
pub const LIMITE_PREFIXO: u64 = 64 * 1024;
/// Tamanho máximo de um transcript aberto por inteiro.
pub const LIMITE_ARQUIVO: u64 = 64 * 1024 * 1024;
/// Máximo de bytes devolvidos na visualização bruta (JSONL ou dump do `.db`).
pub const LIMITE_BRUTO: u64 = 512 * 1024;
/// Máximo de eventos devolvidos na leitura de uma sessão.
pub const LIMITE_EVENTOS: usize = 2000;
/// Máximo de caracteres do texto de cada evento.
pub const LIMITE_TEXTO: usize = 4000;
/// Tamanho máximo de uma imagem serializada para a linha do tempo da sessão (10 MB).
pub const LIMITE_IMAGEM_TIMELINE: usize = 10 * 1024 * 1024;

const MENSAGEM_ID_INVALIDO: &str = "Sessão inválida.";
const LIMITE_TITULO: usize = 80;
const LIMITE_PREFIXO_SUBAGENTE_COM_META: u64 = 8 * 1024;
const LIMITE_CACHE_RESUMOS: usize = 2048;
pub const AGENTE_CLAUDE: &str = "claude";
pub const AGENTE_ANTIGRAVITY: &str = "antigravity";
/// Agente das sessões do Grok Build na lista (o mesmo nome da tag das notas de log).
pub const AGENTE_GROK: &str = "grok";

/// Pastas de origem onde o leitor procura sessões de Claude Code, Antigravity e Grok Build.
#[derive(Debug, Clone, Default)]
pub struct FontesSessoes {
    pub pasta_claude: PathBuf,
    pub homes_antigravity: Vec<PathBuf>,
    pub pasta_projetos_grok: Option<PathBuf>,
}

impl FontesSessoes {
    /// Constrói as fontes padrão a partir da pasta pessoal do usuário (opcionalmente sobrescrevendo
    /// a pasta do Claude Code pela configuração do app).
    pub fn padrao(pasta_pessoal: &Path, pasta_claude_configurada: Option<PathBuf>) -> Self {
        Self {
            pasta_claude: pasta_claude_configurada
                .unwrap_or_else(|| TipoAgente::ClaudeCode.pasta_dados(pasta_pessoal)),
            homes_antigravity: homes_antigravity(pasta_pessoal),
            pasta_projetos_grok: Some(TipoAgente::GrokBuild.pasta_projetos(pasta_pessoal)),
        }
    }
}

#[derive(Clone)]
struct EntradaCacheResumo {
    mtime_ms: u64,
    tamanho: u64,
    assinatura_meta: u64,
    resumo: ResumoSessao,
}

static CACHE_RESUMOS: LazyLock<Mutex<HashMap<PathBuf, EntradaCacheResumo>>> =
    LazyLock::new(|| Mutex::new(HashMap::new()));

fn buscar_cache_resumo(
    chave: &Path,
    mtime_ms: u64,
    tamanho: u64,
    assinatura_meta: u64,
) -> Option<ResumoSessao> {
    let guarda = CACHE_RESUMOS.lock().ok()?;
    let entrada = guarda.get(chave)?;
    if entrada.mtime_ms == mtime_ms
        && entrada.tamanho == tamanho
        && entrada.assinatura_meta == assinatura_meta
    {
        Some(entrada.resumo.clone())
    } else {
        None
    }
}

fn gravar_cache_resumo(
    chave: PathBuf,
    mtime_ms: u64,
    tamanho: u64,
    assinatura_meta: u64,
    resumo: ResumoSessao,
) {
    if let Ok(mut guarda) = CACHE_RESUMOS.lock() {
        if guarda.len() >= LIMITE_CACHE_RESUMOS && !guarda.contains_key(&chave) {
            guarda.clear();
        }
        guarda.insert(
            chave,
            EntradaCacheResumo {
                mtime_ms,
                tamanho,
                assinatura_meta,
                resumo,
            },
        );
    }
}

fn assinatura_claude_pai(id: &str, sessao_json: Option<&InfoSessaoJson>) -> u64 {
    let mut h = DefaultHasher::new();
    id.hash(&mut h);
    if let Some(sj) = sessao_json {
        true.hash(&mut h);
        sj.nome.hash(&mut h);
        sj.cwd.hash(&mut h);
        sj.tipo.hash(&mut h);
    } else {
        false.hash(&mut h);
    }
    h.finish()
}

fn assinatura_claude_subagente(
    pai_id: &str,
    pai_cwd: Option<&str>,
    meta_mtime_ms: u64,
    meta_tam: u64,
) -> u64 {
    let mut h = DefaultHasher::new();
    pai_id.hash(&mut h);
    pai_cwd.hash(&mut h);
    meta_mtime_ms.hash(&mut h);
    meta_tam.hash(&mut h);
    h.finish()
}

fn assinatura_antigravity(id: &str, resumo_db: Option<&ResumoConversa>) -> u64 {
    let mut h = DefaultHasher::new();
    id.hash(&mut h);
    if let Some(r) = resumo_db {
        true.hash(&mut h);
        r.titulo.hash(&mut h);
        r.workspaces.hash(&mut h);
        r.pai_id.hash(&mut h);
    } else {
        false.hash(&mut h);
    }
    h.finish()
}

fn assinatura_grok(id: &str, cwd: Option<&str>) -> u64 {
    let mut h = DefaultHasher::new();
    AGENTE_GROK.hash(&mut h);
    id.hash(&mut h);
    cwd.hash(&mut h);
    h.finish()
}

/// Resumo de uma sessão para a lista lateral.
#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
pub struct ResumoSessao {
    /// `claude` ou `antigravity`.
    pub agente: String,
    pub id: String,
    pub titulo: String,
    pub cwd: Option<String>,
    pub mtime_ms: u64,
    pub tamanho: u64,
    pub oculta: bool,
    /// Id da sessão principal quando esta sessão é filha (subagente, fork ou conversa lateral).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub pai_id: Option<String>,
    /// Tipo de filha: `"subagente"`, `"fork"` ou `"lateral"`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tipo_filha: Option<String>,
}

/// Conteúdo bruto de uma sessão (JSONL do Claude Code / Antigravity ou dump do `.db`).
#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
pub struct BrutoSessao {
    /// `"jsonl"` ou `"db"`.
    pub formato: String,
    pub caminho: String,
    pub conteudo: String,
    pub tamanho: u64,
    pub truncado: bool,
}

/// Imagem embutida em um evento da linha do tempo da sessão.
#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
pub struct ImagemSessao {
    pub nome: String,
    pub mime: String,
    pub dados_base64: String,
}

/// Um evento da linha do tempo de uma sessão.
#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
pub struct EventoSessao {
    /// `usuario`, `assistente`, `arquivo` ou `comando`.
    pub tipo: String,
    /// Momento do turno, em RFC 3339.
    pub momento: String,
    pub texto: String,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub imagens: Vec<ImagemSessao>,
}

/// Sessão aberta: resumo e linha do tempo.
#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
pub struct DetalheSessao {
    pub resumo: ResumoSessao,
    pub eventos: Vec<EventoSessao>,
    pub turnos: usize,
    pub cortada: bool,
}

/// Valida um id vindo da interface: vazio, com `/`, `\`, `..` ou longo demais é recusado.
pub fn validar_id(id: &str) -> Result<(), String> {
    if id.is_empty()
        || id.chars().count() > 200
        || id.contains('/')
        || id.contains('\\')
        || id.contains("..")
    {
        return Err(MENSAGEM_ID_INVALIDO.to_string());
    }
    Ok(())
}

/// Lê no máximo `limite` bytes do começo do arquivo. Se o arquivo é maior que o limite, corta
/// na última quebra de linha (sem nenhuma quebra, devolve vazio).
pub fn ler_prefixo(caminho: &Path, limite: u64) -> std::io::Result<String> {
    let arquivo = File::open(caminho)?;
    let tamanho = arquivo.metadata()?.len();
    let mut bytes = Vec::new();
    arquivo.take(limite).read_to_end(&mut bytes)?;
    if tamanho > bytes.len() as u64 {
        match bytes.iter().rposition(|b| *b == b'\n') {
            Some(posicao) => bytes.truncate(posicao + 1),
            None => bytes.clear(),
        }
    }
    Ok(String::from_utf8_lossy(&bytes).into_owned())
}

fn mtime_e_tamanho(caminho: &Path) -> (u64, u64) {
    match fs::metadata(caminho) {
        Ok(meta) => {
            let mtime = meta
                .modified()
                .ok()
                .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
                .map(|d| d.as_millis() as u64)
                .unwrap_or(0);
            (mtime, meta.len())
        }
        Err(_) => (0, 0),
    }
}

fn caminho_antigravity(home: &Path, id: &str) -> PathBuf {
    home.join("brain")
        .join(id)
        .join(".system_generated")
        .join("logs")
        .join("transcript_full.jsonl")
}

/// Limpa uma linha para servir de título: tira etiquetas (`<tag>`), endereços (`http...`),
/// marcas de Markdown no começo e espaços repetidos.
fn limpar_linha_de_titulo(linha: &str) -> String {
    let mut sem_etiquetas = String::with_capacity(linha.len());
    let mut dentro_de_etiqueta = false;
    for c in linha.chars() {
        match c {
            '<' => dentro_de_etiqueta = true,
            '>' if dentro_de_etiqueta => dentro_de_etiqueta = false,
            _ if !dentro_de_etiqueta => sem_etiquetas.push(c),
            _ => {}
        }
    }
    // Um `<` sem `>` não pode engolir o resto da linha.
    if dentro_de_etiqueta {
        if let Some(posicao) = linha.rfind('<') {
            sem_etiquetas.push_str(&linha[posicao + 1..]);
        }
    }
    let palavras: Vec<&str> = sem_etiquetas
        .split_whitespace()
        .filter(|p| !p.starts_with("http://") && !p.starts_with("https://"))
        .collect();
    palavras
        .join(" ")
        .trim_start_matches(['#', '>', '-', '*', '`', ' '])
        .trim()
        .to_string()
}

/// Primeira linha do texto que sobra depois da limpeza, com no máximo 80 caracteres
/// (reticências quando corta).
fn titulo_do_texto(texto: &str) -> Option<String> {
    let linha = texto
        .lines()
        .map(limpar_linha_de_titulo)
        .find(|l| !l.is_empty())?;
    if linha.chars().count() <= LIMITE_TITULO {
        return Some(linha);
    }
    let mut curta: String = linha.chars().take(LIMITE_TITULO - 1).collect();
    curta.push('…');
    Some(curta)
}

/// Título do primeiro turno que tem texto do usuário; sem nenhum, a primeira resposta do assistente.
fn titulo_do_primeiro_turno(turnos: &[Turno]) -> Option<String> {
    turnos
        .iter()
        .find_map(|t| titulo_do_texto(&t.texto_usuario))
        .or_else(|| {
            turnos
                .iter()
                .flat_map(|t| t.textos_assistente.iter())
                .find_map(|t| titulo_do_texto(t))
        })
}

fn caminho_antigravity_db(home: &Path, id: &str) -> PathBuf {
    home.join("conversations").join(format!("{id}.db"))
}

fn tipo_filha_claude(titulo: &str) -> String {
    let baixo = titulo.trim().to_lowercase();
    if baixo.starts_with("btw ") || baixo.starts_with("conversa lateral") {
        "lateral".to_string()
    } else {
        "fork".to_string()
    }
}

fn construir_resumo_claude(
    id: &str,
    sessao_json: Option<&InfoSessaoJson>,
    estado: &EstadoTranscript,
    mtime_ms: u64,
    tamanho: u64,
) -> ResumoSessao {
    let nome = sessao_json
        .and_then(|s| s.nome.clone())
        .filter(|n| !n.trim().is_empty());
    let titulo = nome
        .or_else(|| estado.titulo_customizado.clone())
        .or_else(|| titulo_do_primeiro_turno(&estado.turnos))
        .unwrap_or_else(|| "Sessão sem título".to_string());
    let cwd = estado
        .cwd
        .clone()
        .or_else(|| sessao_json.and_then(|s| s.cwd.clone()));
    let oculta = eh_nao_interativa(estado, sessao_json);
    let pai_id = pai_do_fork(&estado.ids_sessao, id);
    let tipo_filha = pai_id.as_ref().map(|_| tipo_filha_claude(&titulo));
    ResumoSessao {
        agente: AGENTE_CLAUDE.to_string(),
        id: id.to_string(),
        titulo,
        cwd,
        mtime_ms,
        tamanho,
        oculta,
        pai_id,
        tipo_filha,
    }
}

fn resumo_claude_com_info(
    id: &str,
    sessao_json: Option<&InfoSessaoJson>,
    texto: &str,
    mtime_ms: u64,
    tamanho: u64,
) -> ResumoSessao {
    let estado = analisar_texto(texto, &OpcoesTranscript::default());
    construir_resumo_claude(id, sessao_json, &estado, mtime_ms, tamanho)
}

fn resumo_subagente_claude(
    pai_id: &str,
    pai_cwd: Option<&str>,
    sub: &InfoSubagente,
    texto: &str,
    mtime_ms: u64,
    tamanho: u64,
) -> ResumoSessao {
    let estado = analisar_texto(
        texto,
        &OpcoesTranscript {
            incluir_sidechain: true,
        },
    );
    let titulo = sub
        .descricao
        .clone()
        .filter(|d| !d.trim().is_empty())
        .or_else(|| titulo_do_primeiro_turno(&estado.turnos))
        .or_else(|| sub.tipo.clone())
        .unwrap_or_else(|| format!("Subagente {}", sub.id_agente));
    ResumoSessao {
        agente: AGENTE_CLAUDE.to_string(),
        id: format!("{pai_id}::{}", sub.id_agente),
        titulo,
        cwd: estado.cwd.or_else(|| pai_cwd.map(str::to_string)),
        mtime_ms,
        tamanho,
        oculta: false,
        pai_id: Some(pai_id.to_string()),
        tipo_filha: Some("subagente".to_string()),
    }
}

fn construir_resumo_antigravity<F>(
    id: &str,
    mtime_ms: u64,
    tamanho: u64,
    resumo_db: Option<&ResumoConversa>,
    obter_titulo_fallback: F,
) -> ResumoSessao
where
    F: FnOnce() -> Option<String>,
{
    let titulo = resumo_db
        .and_then(|r| r.titulo.clone())
        .filter(|t| !t.trim().is_empty())
        .or_else(obter_titulo_fallback)
        .unwrap_or_else(|| "Conversa sem título".to_string());
    let cwd = resumo_db.and_then(|r| r.workspaces.first().cloned());
    let pai_id = resumo_db.and_then(|r| r.pai_id.clone());
    let tipo_filha = pai_id.as_ref().map(|_| "subagente".to_string());
    ResumoSessao {
        agente: AGENTE_ANTIGRAVITY.to_string(),
        id: id.to_string(),
        titulo,
        cwd,
        mtime_ms,
        tamanho,
        oculta: false,
        pai_id,
        tipo_filha,
    }
}

fn localizar_caminho_claude(localizador: &Localizador, id: &str) -> Option<(PathBuf, bool)> {
    if let Some((pai_id, sub_id)) = id.split_once("::") {
        let caminho_pai = localizador.caminho_transcript(pai_id)?;
        let sem_ext = caminho_pai.to_string_lossy();
        let base = sem_ext.strip_suffix(".jsonl").unwrap_or(&sem_ext);
        let sub = PathBuf::from(base)
            .join("subagents")
            .join(format!("agent-{sub_id}.jsonl"));
        if sub.is_file() {
            return Some((sub, true));
        }
        return None;
    }
    localizador.caminho_transcript(id).map(|p| (p, false))
}

enum OrigemCandidato {
    ClaudePai {
        caminho: PathBuf,
    },
    ClaudeSubagente {
        pai_id: String,
        arq: ArquivoSubagente,
    },
    AntigravityTranscript {
        caminho: PathBuf,
        resumo_db: Option<ResumoConversa>,
    },
    AntigravityDb {
        resumo_db: Option<ResumoConversa>,
    },
    Grok {
        conversa: crate::grok::ConversaGrok,
    },
}

struct CandidatoSessao {
    agente: &'static str,
    id: String,
    mtime_ms: u64,
    tamanho: u64,
    origem: OrigemCandidato,
}

fn resolver_em_paralelo<T: Send + Sync, R: Send>(
    itens: &[T],
    worker: &(impl Fn(&T) -> R + Sync),
) -> Vec<R> {
    let total = itens.len();
    if total == 0 {
        return Vec::new();
    }
    if total <= 8 {
        return itens.iter().map(worker).collect();
    }
    let threads = std::thread::available_parallelism()
        .map(|n| n.get())
        .unwrap_or(4)
        .clamp(1, 6)
        .min(total);
    let proximo = AtomicUsize::new(0);
    let mut saida: Vec<Option<R>> = (0..total).map(|_| None).collect();
    std::thread::scope(|s| {
        let mut handles = Vec::with_capacity(threads);
        for _ in 0..threads {
            handles.push(s.spawn(|| {
                let mut lote = Vec::new();
                loop {
                    let idx = proximo.fetch_add(1, Ordering::Relaxed);
                    if idx >= total {
                        break;
                    }
                    lote.push((idx, worker(&itens[idx])));
                }
                lote
            }));
        }
        for handle in handles {
            if let Ok(lote) = handle.join() {
                for (idx, res) in lote {
                    saida[idx] = Some(res);
                }
            }
        }
    });
    saida.into_iter().flatten().collect()
}

fn resolver_claude_pai_com_cache(
    id: &str,
    caminho: &Path,
    mtime_ms: u64,
    tamanho: u64,
    sessao_json: Option<&InfoSessaoJson>,
) -> Option<ResumoSessao> {
    let assinatura = assinatura_claude_pai(id, sessao_json);
    if let Some(em_cache) = buscar_cache_resumo(caminho, mtime_ms, tamanho, assinatura) {
        return Some(em_cache);
    }
    let prefixo = ler_prefixo(caminho, LIMITE_PREFIXO).ok()?;
    let resumo = resumo_claude_com_info(id, sessao_json, &prefixo, mtime_ms, tamanho);
    gravar_cache_resumo(
        caminho.to_path_buf(),
        mtime_ms,
        tamanho,
        assinatura,
        resumo.clone(),
    );
    Some(resumo)
}

fn resolver_claude_subagente_com_cache(
    localizador: &Localizador,
    pai_id: &str,
    pai_cwd: Option<&str>,
    arq: &ArquivoSubagente,
) -> ResumoSessao {
    let meta_path = arq
        .caminho
        .with_file_name(format!("agent-{}.meta.json", arq.id_agente));
    let (meta_mtime, meta_tam) = mtime_e_tamanho(&meta_path);
    let assinatura = assinatura_claude_subagente(pai_id, pai_cwd, meta_mtime, meta_tam);
    if let Some(em_cache) = buscar_cache_resumo(&arq.caminho, arq.mtime_ms, arq.tamanho, assinatura)
    {
        return em_cache;
    }
    let sub = localizador.ler_info_subagente(arq);
    let tem_descricao = sub
        .descricao
        .as_deref()
        .is_some_and(|d| !d.trim().is_empty());
    let limite_leitura = if tem_descricao {
        LIMITE_PREFIXO_SUBAGENTE_COM_META
    } else {
        LIMITE_PREFIXO
    };
    let prefixo = ler_prefixo(&arq.caminho, limite_leitura).unwrap_or_default();
    let resumo =
        resumo_subagente_claude(pai_id, pai_cwd, &sub, &prefixo, arq.mtime_ms, arq.tamanho);
    gravar_cache_resumo(
        arq.caminho.clone(),
        arq.mtime_ms,
        arq.tamanho,
        assinatura,
        resumo.clone(),
    );
    resumo
}

fn resolver_antigravity_transcript_com_cache(
    id: &str,
    caminho: &Path,
    mtime_ms: u64,
    tamanho: u64,
    resumo_db: Option<&ResumoConversa>,
) -> Option<ResumoSessao> {
    let tem_titulo_db = resumo_db
        .and_then(|r| r.titulo.as_deref())
        .is_some_and(|t| !t.trim().is_empty());
    if tem_titulo_db {
        return Some(construir_resumo_antigravity(
            id,
            mtime_ms,
            tamanho,
            resumo_db,
            || None,
        ));
    }
    let assinatura = assinatura_antigravity(id, resumo_db);
    if let Some(em_cache) = buscar_cache_resumo(caminho, mtime_ms, tamanho, assinatura) {
        return Some(em_cache);
    }
    let prefixo = ler_prefixo(caminho, LIMITE_PREFIXO).ok()?;
    let resumo = construir_resumo_antigravity(id, mtime_ms, tamanho, resumo_db, || {
        let turnos = ler_transcript_full(&prefixo);
        titulo_do_primeiro_turno(&turnos)
    });
    gravar_cache_resumo(
        caminho.to_path_buf(),
        mtime_ms,
        tamanho,
        assinatura,
        resumo.clone(),
    );
    Some(resumo)
}

fn resolver_grok_com_cache(
    conversa: &crate::grok::ConversaGrok,
    mtime_ms: u64,
    tamanho: u64,
    cwd: Option<String>,
) -> Option<ResumoSessao> {
    let assinatura = assinatura_grok(&conversa.id, cwd.as_deref());
    if let Some(em_cache) = buscar_cache_resumo(&conversa.transcript, mtime_ms, tamanho, assinatura)
    {
        return Some(em_cache);
    }
    let turnos = turnos_grok(&conversa.transcript, mtime_ms).ok()?;
    if turnos.is_empty() || crate::antigravity_transcript::eh_chamada_do_app(&turnos) {
        return None;
    }
    let resumo = resumo_grok(conversa, &turnos, mtime_ms, tamanho, cwd);
    gravar_cache_resumo(
        conversa.transcript.clone(),
        mtime_ms,
        tamanho,
        assinatura,
        resumo.clone(),
    );
    Some(resumo)
}

/// Bytes lidos do começo de um transcript para reconhecer uma chamada interna do app.
const PREFIXO_CHAMADA_DO_APP: u64 = 4096;

/// Lê os bytes crus: [`ler_prefixo`] descarta a linha cortada, e o prompt do app passa do prefixo.
fn transcript_do_app(caminho: &Path) -> bool {
    let mut bytes = Vec::new();
    File::open(caminho)
        .and_then(|a| a.take(PREFIXO_CHAMADA_DO_APP).read_to_end(&mut bytes))
        .is_ok_and(|_| comeco_de_chamada_do_app(&String::from_utf8_lossy(&bytes)))
}

/// Lista as sessões modificadas desde `desde_ms`, das mais novas às mais antigas, até `limite`.
pub fn listar_sessoes(fontes: &FontesSessoes, desde_ms: u64, limite: usize) -> Vec<ResumoSessao> {
    if limite == 0 {
        return Vec::new();
    }

    let localizador = Localizador::novo(fontes.pasta_claude.clone());
    let sessoes_json = localizador.ler_todas_sessoes_json();
    let mut pais_claude: HashMap<String, (PathBuf, u64, u64)> = HashMap::new();
    let mut candidatos: Vec<CandidatoSessao> = Vec::new();

    for info in localizador.listar_transcripts() {
        if info.mtime_ms < desde_ms || validar_id(&info.id).is_err() {
            continue;
        }
        pais_claude.insert(
            info.id.clone(),
            (info.caminho.clone(), info.mtime_ms, info.tamanho),
        );
        for sub_arq in localizador.listar_subagentes_arquivos(&info.caminho) {
            candidatos.push(CandidatoSessao {
                agente: AGENTE_CLAUDE,
                id: format!("{}::{}", info.id, sub_arq.id_agente),
                mtime_ms: sub_arq.mtime_ms,
                tamanho: sub_arq.tamanho,
                origem: OrigemCandidato::ClaudeSubagente {
                    pai_id: info.id.clone(),
                    arq: sub_arq,
                },
            });
        }
        candidatos.push(CandidatoSessao {
            agente: AGENTE_CLAUDE,
            id: info.id,
            mtime_ms: info.mtime_ms,
            tamanho: info.tamanho,
            origem: OrigemCandidato::ClaudePai {
                caminho: info.caminho,
            },
        });
    }

    for home in &fontes.homes_antigravity {
        let mapa_resumos: HashMap<String, ResumoConversa> =
            ler_resumos(&home.join("conversation_summaries.db"))
                .into_iter()
                .map(|r| (r.id.clone(), r))
                .collect();

        let mut mapa_local: BTreeMap<String, (Option<PathBuf>, Option<PathBuf>)> = BTreeMap::new();
        if let Ok(entradas) = fs::read_dir(home.join("brain")) {
            for entrada in entradas.flatten() {
                let Some(id) = entrada.file_name().to_str().map(str::to_string) else {
                    continue;
                };
                if validar_id(&id).is_err() {
                    continue;
                }
                let caminho = caminho_antigravity(home, &id);
                if caminho.is_file() {
                    mapa_local.entry(id).or_default().0 = Some(caminho);
                }
            }
        }
        if let Ok(entradas) = fs::read_dir(home.join("conversations")) {
            for entrada in entradas.flatten() {
                let arq = entrada.path();
                if !arq.is_file() {
                    continue;
                }
                let Some(nome) = arq.file_name().and_then(|n| n.to_str()) else {
                    continue;
                };
                let Some(id) = nome.strip_suffix(".db").map(str::to_string) else {
                    continue;
                };
                if validar_id(&id).is_err() {
                    continue;
                }
                mapa_local.entry(id).or_default().1 = Some(arq);
            }
        }

        for (id, (transcript, banco)) in mapa_local {
            let resumo_db = mapa_resumos.get(&id).cloned();
            if let Some(caminho) = transcript {
                let (mtime_ms, tamanho) = mtime_e_tamanho(&caminho);
                if mtime_ms < desde_ms || transcript_do_app(&caminho) {
                    continue;
                }
                candidatos.push(CandidatoSessao {
                    agente: AGENTE_ANTIGRAVITY,
                    id,
                    mtime_ms,
                    tamanho,
                    origem: OrigemCandidato::AntigravityTranscript { caminho, resumo_db },
                });
            } else if let Some(caminho_db) = banco {
                let Some((tamanho, mtime_ms)) = carimbo_banco(&caminho_db) else {
                    continue;
                };
                let do_app = resumo_db
                    .as_ref()
                    .and_then(|r| r.titulo.as_deref())
                    .is_some_and(|t| {
                        t.trim_start_matches(['#', ' '])
                            .starts_with("INSTRUÇÕES DO APP")
                    });
                if mtime_ms < desde_ms || do_app {
                    continue;
                }
                candidatos.push(CandidatoSessao {
                    agente: AGENTE_ANTIGRAVITY,
                    id,
                    mtime_ms,
                    tamanho,
                    origem: OrigemCandidato::AntigravityDb { resumo_db },
                });
            }
        }
    }

    if let Some(pasta_grok) = fontes.pasta_projetos_grok.as_deref() {
        for conversa in crate::grok::listar_conversas(pasta_grok) {
            if validar_id(&conversa.id).is_err() {
                continue;
            }
            let (mtime_ms, tamanho) = mtime_e_tamanho(&conversa.transcript);
            if mtime_ms < desde_ms
                || tamanho > LIMITE_ARQUIVO
                || transcript_do_app(&conversa.transcript)
            {
                continue;
            }
            candidatos.push(CandidatoSessao {
                agente: AGENTE_GROK,
                id: conversa.id.clone(),
                mtime_ms,
                tamanho,
                origem: OrigemCandidato::Grok { conversa },
            });
        }
    }

    candidatos.sort_by_key(|c| std::cmp::Reverse(c.mtime_ms));
    // Um mesmo id em duas homes do Antigravity aparece uma vez só (a mais nova).
    let mut vistos: HashSet<(&'static str, String)> = HashSet::new();
    candidatos.retain(|c| vistos.insert((c.agente, c.id.clone())));
    candidatos.truncate(limite);

    // Fase 2a: resolve sessões pai do Claude no topo e quaisquer pais extras exigidos por subagentes no topo.
    let mut pais_no_topo: HashMap<String, usize> = HashMap::new();
    let mut pais_extras: HashSet<String> = HashSet::new();
    for (idx, c) in candidatos.iter().enumerate() {
        if matches!(c.origem, OrigemCandidato::ClaudePai { .. }) {
            pais_no_topo.insert(c.id.clone(), idx);
        } else if let OrigemCandidato::ClaudeSubagente { pai_id, .. } = &c.origem {
            pais_extras.insert(pai_id.clone());
        }
    }

    let mut tarefas_pais: Vec<(Option<usize>, String, PathBuf, u64, u64)> = Vec::new();
    for (idx, c) in candidatos.iter().enumerate() {
        if let OrigemCandidato::ClaudePai { caminho } = &c.origem {
            tarefas_pais.push((
                Some(idx),
                c.id.clone(),
                caminho.clone(),
                c.mtime_ms,
                c.tamanho,
            ));
        }
    }
    for pai_id in pais_extras {
        if pais_no_topo.contains_key(&pai_id) {
            continue;
        }
        if let Some((caminho, mtime_ms, tamanho)) = pais_claude.get(&pai_id) {
            tarefas_pais.push((None, pai_id, caminho.clone(), *mtime_ms, *tamanho));
        }
    }

    let resultados_pais = resolver_em_paralelo(&tarefas_pais, &|(
        opt_idx,
        id,
        caminho,
        mtime_ms,
        tamanho,
    )| {
        let sessao_json = sessoes_json.get(id);
        let resumo = resolver_claude_pai_com_cache(id, caminho, *mtime_ms, *tamanho, sessao_json);
        (*opt_idx, id.clone(), resumo)
    });

    let mut saida: Vec<Option<ResumoSessao>> = (0..candidatos.len()).map(|_| None).collect();
    let mut pai_cwds: HashMap<String, Option<String>> = HashMap::new();
    for (opt_idx, id, opt_resumo) in resultados_pais {
        if let Some(resumo) = opt_resumo {
            pai_cwds.insert(id, resumo.cwd.clone());
            if let Some(idx) = opt_idx {
                saida[idx] = Some(resumo);
            }
        }
    }

    // Fase 2b: resolve subagentes e Antigravity (pulando leitura de disco quando DB/cache já trazem tudo).
    let mut indices_restantes: Vec<usize> = Vec::new();
    for (idx, c) in candidatos.iter().enumerate() {
        match &c.origem {
            OrigemCandidato::ClaudePai { .. } => {}
            OrigemCandidato::AntigravityDb { resumo_db } => {
                saida[idx] = Some(construir_resumo_antigravity(
                    &c.id,
                    c.mtime_ms,
                    c.tamanho,
                    resumo_db.as_ref(),
                    || None,
                ));
            }
            _ => indices_restantes.push(idx),
        }
    }

    let mut pastas_grok: HashMap<String, Option<String>> = HashMap::new();
    for c in &candidatos {
        if let OrigemCandidato::Grok { conversa } = &c.origem {
            if let Some(nome) = &conversa.pasta_projeto {
                pastas_grok.entry(nome.clone()).or_insert_with(|| {
                    crate::grok::resolver_pasta_projeto(nome).map(|p| p.display().to_string())
                });
            }
        }
    }

    let resultados_restantes = resolver_em_paralelo(&indices_restantes, &|&idx| {
        let c = &candidatos[idx];
        let resumo = match &c.origem {
            OrigemCandidato::ClaudeSubagente { pai_id, arq } => {
                let pai_cwd = pai_cwds
                    .get(pai_id)
                    .and_then(|o| o.as_deref())
                    .or_else(|| sessoes_json.get(pai_id).and_then(|s| s.cwd.as_deref()));
                Some(resolver_claude_subagente_com_cache(
                    &localizador,
                    pai_id,
                    pai_cwd,
                    arq,
                ))
            }
            OrigemCandidato::AntigravityTranscript { caminho, resumo_db } => {
                resolver_antigravity_transcript_com_cache(
                    &c.id,
                    caminho,
                    c.mtime_ms,
                    c.tamanho,
                    resumo_db.as_ref(),
                )
            }
            OrigemCandidato::Grok { conversa } => {
                let cwd = conversa
                    .pasta_projeto
                    .as_deref()
                    .and_then(|nome| pastas_grok.get(nome))
                    .cloned()
                    .flatten();
                resolver_grok_com_cache(conversa, c.mtime_ms, c.tamanho, cwd)
            }
            OrigemCandidato::ClaudePai { .. } | OrigemCandidato::AntigravityDb { .. } => None,
        };
        (idx, resumo)
    });

    for (idx, opt_resumo) in resultados_restantes {
        saida[idx] = opt_resumo;
    }

    saida.into_iter().flatten().collect()
}

fn cortar_texto(texto: &str) -> String {
    if texto.chars().count() <= LIMITE_TEXTO {
        return texto.to_string();
    }
    let mut curto: String = texto.chars().take(LIMITE_TEXTO).collect();
    curto.push('…');
    curto
}

fn converter_imagens_por_origem(
    imagens: &[ImagemExtraida],
    origem: OrigemImagem,
) -> Vec<ImagemSessao> {
    let mut vistos = HashSet::new();
    let mut saida = Vec::new();
    for img in imagens {
        if img.origem != origem || img.dados.len() > LIMITE_IMAGEM_TIMELINE {
            continue;
        }
        if !vistos.insert(img.hash_sha256.clone()) {
            continue;
        }
        saida.push(ImagemSessao {
            nome: img.nome_exibicao(),
            mime: img.mime.clone(),
            dados_base64: img.em_base64(),
        });
    }
    saida
}

/// Monta os eventos de um turno, na ordem: usuário, comandos, arquivos e respostas.
fn eventos_do_turno(turno: &Turno, imagens: &[ImagemExtraida]) -> Vec<EventoSessao> {
    let momento = turno.inicio.to_rfc3339();
    let mut eventos = Vec::new();
    let imagens_usuario = converter_imagens_por_origem(imagens, OrigemImagem::Usuario);
    let imagens_assistente = converter_imagens_por_origem(imagens, OrigemImagem::Assistente);

    let mut texto_usuario = turno.texto_usuario.clone();
    if turno.imagens > imagens_usuario.len() {
        let restantes = turno.imagens - imagens_usuario.len();
        texto_usuario.push_str(&format!(" (+{restantes} imagens)"));
    }
    eventos.push(EventoSessao {
        tipo: "usuario".to_string(),
        momento: momento.clone(),
        texto: cortar_texto(texto_usuario.trim()),
        imagens: imagens_usuario,
    });
    for comando in &turno.comandos {
        eventos.push(EventoSessao {
            tipo: "comando".to_string(),
            momento: momento.clone(),
            texto: cortar_texto(comando),
            imagens: Vec::new(),
        });
    }
    for arquivo in &turno.arquivos_modificados {
        eventos.push(EventoSessao {
            tipo: "arquivo".to_string(),
            momento: momento.clone(),
            texto: cortar_texto(arquivo),
            imagens: Vec::new(),
        });
    }
    if turno.textos_assistente.is_empty() {
        if !imagens_assistente.is_empty() {
            eventos.push(EventoSessao {
                tipo: "assistente".to_string(),
                momento: momento.clone(),
                texto: String::new(),
                imagens: imagens_assistente,
            });
        }
    } else {
        let ultimo_idx = turno.textos_assistente.len() - 1;
        let mut imgs_opt = Some(imagens_assistente);
        for (idx, resposta) in turno.textos_assistente.iter().enumerate() {
            let imgs = if idx == ultimo_idx {
                imgs_opt.take().unwrap_or_default()
            } else {
                Vec::new()
            };
            eventos.push(EventoSessao {
                tipo: "assistente".to_string(),
                momento: momento.clone(),
                texto: cortar_texto(resposta),
                imagens: imgs,
            });
        }
    }
    eventos
}

/// Lê uma sessão por inteiro e devolve o resumo e a linha do tempo.
pub fn ler_sessao(fontes: &FontesSessoes, agente: &str, id: &str) -> Result<DetalheSessao, String> {
    validar_id(id)?;

    let localizador = Localizador::novo(fontes.pasta_claude.clone());
    let (resumo, turnos, imagens_por_turno) = match agente {
        AGENTE_CLAUDE => {
            let (caminho, eh_subagente) = localizar_caminho_claude(&localizador, id)
                .ok_or_else(|| "Sessão não encontrada.".to_string())?;
            let (mtime_ms, tamanho) = mtime_e_tamanho(&caminho);
            if tamanho > LIMITE_ARQUIVO {
                return Err("A sessão é grande demais para abrir aqui.".to_string());
            }
            let bytes =
                fs::read(&caminho).map_err(|e| format!("Não foi possível ler a sessão: {e}"))?;
            let texto = String::from_utf8_lossy(&bytes);
            if eh_subagente {
                let (pai_id, sub_id) = id.split_once("::").unwrap_or((id, id));
                let (estado, imagens) = analisar_texto_completo(
                    &texto,
                    &OpcoesTranscript {
                        incluir_sidechain: true,
                    },
                );
                let titulo = titulo_do_primeiro_turno(&estado.turnos)
                    .unwrap_or_else(|| format!("Subagente {sub_id}"));
                let resumo = ResumoSessao {
                    agente: AGENTE_CLAUDE.to_string(),
                    id: id.to_string(),
                    titulo,
                    cwd: estado.cwd,
                    mtime_ms,
                    tamanho,
                    oculta: false,
                    pai_id: Some(pai_id.to_string()),
                    tipo_filha: Some("subagente".to_string()),
                };
                (resumo, estado.turnos, imagens)
            } else {
                let sessao_json = localizador.ler_sessao_json(id);
                let (estado, imagens) =
                    analisar_texto_completo(&texto, &OpcoesTranscript::default());
                let resumo =
                    construir_resumo_claude(id, sessao_json.as_ref(), &estado, mtime_ms, tamanho);
                (resumo, estado.turnos, imagens)
            }
        }
        AGENTE_ANTIGRAVITY => {
            let resumo_db = fontes.homes_antigravity.iter().find_map(|home| {
                ler_resumos(&home.join("conversation_summaries.db"))
                    .into_iter()
                    .find(|r| r.id == id)
            });
            if let Some(caminho) = fontes
                .homes_antigravity
                .iter()
                .map(|home| caminho_antigravity(home, id))
                .find(|c| c.is_file())
            {
                let (mtime_ms, tamanho) = mtime_e_tamanho(&caminho);
                if tamanho > LIMITE_ARQUIVO {
                    return Err("A sessão é grande demais para abrir aqui.".to_string());
                }
                let bytes = fs::read(&caminho)
                    .map_err(|e| format!("Não foi possível ler a sessão: {e}"))?;
                let texto = String::from_utf8_lossy(&bytes);
                let (turnos, imagens) = ler_transcript_full_com_imagens(&texto);
                let resumo =
                    construir_resumo_antigravity(id, mtime_ms, tamanho, resumo_db.as_ref(), || {
                        titulo_do_primeiro_turno(&turnos)
                    });
                (resumo, turnos, imagens)
            } else if let Some(caminho_db) = fontes
                .homes_antigravity
                .iter()
                .map(|home| caminho_antigravity_db(home, id))
                .find(|c| c.is_file())
            {
                let (tamanho, mtime_ms) = carimbo_banco(&caminho_db).unwrap_or((0, 0));
                let passos = ler_passos_com_midia(&caminho_db)
                    .map_err(|e| format!("Não foi possível ler o banco da sessão: {e}"))?;
                let (turnos, imagens) = decodificar_passos_com_imagens(&passos);
                let resumo =
                    construir_resumo_antigravity(id, mtime_ms, tamanho, resumo_db.as_ref(), || {
                        titulo_do_primeiro_turno(&turnos)
                    });
                (resumo, turnos, imagens)
            } else {
                return Err("Sessão não encontrada.".to_string());
            }
        }
        AGENTE_GROK => {
            let pasta_projetos = fontes
                .pasta_projetos_grok
                .as_deref()
                .ok_or_else(|| "Sessão não encontrada.".to_string())?;
            let conversa = conversa_grok(pasta_projetos, id)?;
            let (mtime_ms, tamanho) = mtime_e_tamanho(&conversa.transcript);
            if tamanho > LIMITE_ARQUIVO {
                return Err("A sessão é grande demais para abrir aqui.".to_string());
            }
            let turnos = turnos_grok(&conversa.transcript, mtime_ms)?;
            let cwd = conversa
                .pasta_projeto
                .as_deref()
                .and_then(crate::grok::resolver_pasta_projeto)
                .map(|p| p.display().to_string());
            let resumo = resumo_grok(&conversa, &turnos, mtime_ms, tamanho, cwd);
            (resumo, turnos, Vec::new())
        }
        _ => return Err("Agente desconhecido.".to_string()),
    };

    let mut eventos: Vec<EventoSessao> = Vec::new();
    let mut cortada = false;
    'turnos: for (idx, turno) in turnos.iter().enumerate() {
        let imgs = imagens_por_turno.get(idx).map(Vec::as_slice).unwrap_or(&[]);
        for evento in eventos_do_turno(turno, imgs) {
            if eventos.len() >= LIMITE_EVENTOS {
                cortada = true;
                break 'turnos;
            }
            eventos.push(evento);
        }
    }

    Ok(DetalheSessao {
        resumo,
        eventos,
        turnos: turnos.len(),
        cortada,
    })
}

fn ler_bruto_jsonl(caminho: &Path) -> Result<BrutoSessao, String> {
    let (_, tamanho) = mtime_e_tamanho(caminho);
    let truncado = tamanho > LIMITE_BRUTO;
    let conteudo = ler_prefixo(caminho, LIMITE_BRUTO)
        .map_err(|e| format!("Não foi possível ler o JSONL: {e}"))?;
    Ok(BrutoSessao {
        formato: "jsonl".to_string(),
        caminho: caminho.display().to_string(),
        conteudo,
        tamanho,
        truncado,
    })
}

/// Lê o conteúdo bruto da sessão: o `.jsonl` do Claude Code, do Grok Build ou do Antigravity
/// (quando houver `transcript_full.jsonl`), ou a visualização em JSON dos passos extraídos do
/// `.db` do Antigravity.
pub fn ler_sessao_bruto(
    fontes: &FontesSessoes,
    agente: &str,
    id: &str,
) -> Result<BrutoSessao, String> {
    validar_id(id)?;
    let localizador = Localizador::novo(fontes.pasta_claude.clone());

    match agente {
        AGENTE_CLAUDE => {
            let (caminho, _) = localizar_caminho_claude(&localizador, id)
                .ok_or_else(|| "Arquivo JSONL da sessão não encontrado.".to_string())?;
            ler_bruto_jsonl(&caminho)
        }
        AGENTE_ANTIGRAVITY => {
            if let Some(caminho) = fontes
                .homes_antigravity
                .iter()
                .map(|home| caminho_antigravity(home, id))
                .find(|c| c.is_file())
            {
                return ler_bruto_jsonl(&caminho);
            }
            if let Some(caminho_db) = fontes
                .homes_antigravity
                .iter()
                .map(|home| caminho_antigravity_db(home, id))
                .find(|c| c.is_file())
            {
                let (tamanho, _) = carimbo_banco(&caminho_db).unwrap_or((0, 0));
                let passos = ler_passos_com_midia(&caminho_db)
                    .map_err(|e| format!("Não foi possível ler o banco .db: {e}"))?;
                let (turnos, _) = decodificar_passos_com_imagens(&passos);
                let json_passos: Vec<serde_json::Value> = turnos
                    .iter()
                    .enumerate()
                    .map(|(idx, t)| {
                        serde_json::json!({
                            "turno": idx + 1,
                            "inicio": t.inicio.to_rfc3339(),
                            "usuario": t.texto_usuario,
                            "assistente": t.textos_assistente,
                            "comandos": t.comandos,
                            "arquivos": t.arquivos_modificados,
                        })
                    })
                    .collect();
                let mut conteudo = serde_json::to_string_pretty(&serde_json::json!({
                    "origem": caminho_db.display().to_string(),
                    "formato": "sqlite (.db)",
                    "total_passos_brutos": passos.len(),
                    "turnos": json_passos,
                }))
                .unwrap_or_default();
                let truncado = conteudo.len() as u64 > LIMITE_BRUTO;
                if truncado {
                    conteudo = conteudo.chars().take(LIMITE_BRUTO as usize).collect();
                }
                return Ok(BrutoSessao {
                    formato: "db".to_string(),
                    caminho: caminho_db.display().to_string(),
                    conteudo,
                    tamanho,
                    truncado,
                });
            }
            Err("Nenhum arquivo JSONL ou .db encontrado para esta sessão.".to_string())
        }
        AGENTE_GROK => {
            let pasta_projetos = fontes
                .pasta_projetos_grok
                .as_deref()
                .ok_or_else(|| "Sessão não encontrada.".to_string())?;
            let conversa = conversa_grok(pasta_projetos, id)?;
            ler_bruto_jsonl(&conversa.transcript)
        }
        _ => Err("Agente desconhecido.".to_string()),
    }
}

/// Caminho absoluto do arquivo de log da sessão (o mesmo que `ler_sessao_bruto` lê), sem ler o
/// conteúdo: o `.jsonl` do Claude Code ou do Grok Build, o `transcript_full.jsonl` do Antigravity
/// ou, na falta dele, o `.db` do Antigravity.
pub fn caminho_sessao(fontes: &FontesSessoes, agente: &str, id: &str) -> Result<String, String> {
    validar_id(id)?;
    match agente {
        AGENTE_CLAUDE => {
            let localizador = Localizador::novo(fontes.pasta_claude.clone());
            localizar_caminho_claude(&localizador, id)
                .map(|(caminho, _)| caminho.display().to_string())
                .ok_or_else(|| "Arquivo JSONL da sessão não encontrado.".to_string())
        }
        AGENTE_ANTIGRAVITY => fontes
            .homes_antigravity
            .iter()
            .map(|home| caminho_antigravity(home, id))
            .find(|c| c.is_file())
            .or_else(|| {
                fontes
                    .homes_antigravity
                    .iter()
                    .map(|home| caminho_antigravity_db(home, id))
                    .find(|c| c.is_file())
            })
            .map(|caminho| caminho.display().to_string())
            .ok_or_else(|| "Nenhum arquivo JSONL ou .db encontrado para esta sessão.".to_string()),
        AGENTE_GROK => {
            let pasta_projetos = fontes
                .pasta_projetos_grok
                .as_deref()
                .ok_or_else(|| "Sessão não encontrada.".to_string())?;
            conversa_grok(pasta_projetos, id).map(|c| c.transcript.display().to_string())
        }
        _ => Err("Agente desconhecido.".to_string()),
    }
}

// --- Grok Build (helpers internos) ----------------------------------------------------------

/// Lê e analisa o transcript de uma conversa do Grok Build, com a data do arquivo como reserva.
fn turnos_grok(caminho: &Path, mtime_ms: u64) -> Result<Vec<Turno>, String> {
    let bytes = fs::read(caminho).map_err(|e| format!("Não foi possível ler a sessão: {e}"))?;
    let reserva = i64::try_from(mtime_ms)
        .ok()
        .and_then(chrono::DateTime::<chrono::Utc>::from_timestamp_millis)
        .unwrap_or_else(chrono::Utc::now);
    Ok(crate::grok::ler_transcript_grok(
        &String::from_utf8_lossy(&bytes),
        reserva,
    ))
}

fn resumo_grok(
    conversa: &crate::grok::ConversaGrok,
    turnos: &[Turno],
    mtime_ms: u64,
    tamanho: u64,
    cwd: Option<String>,
) -> ResumoSessao {
    ResumoSessao {
        agente: AGENTE_GROK.to_string(),
        id: conversa.id.clone(),
        titulo: titulo_do_primeiro_turno(turnos)
            .unwrap_or_else(|| "Conversa sem título".to_string()),
        cwd,
        mtime_ms,
        tamanho,
        oculta: false,
        pai_id: None,
        tipo_filha: None,
    }
}

fn conversa_grok(pasta_projetos: &Path, id: &str) -> Result<crate::grok::ConversaGrok, String> {
    validar_id(id)?;
    crate::grok::listar_conversas(pasta_projetos)
        .into_iter()
        .find(|c| c.id == id)
        .ok_or_else(|| "Sessão não encontrada.".to_string())
}

#[cfg(test)]
mod testes_caminho_sessao {
    use super::*;

    fn fontes_claude(pasta: PathBuf) -> FontesSessoes {
        FontesSessoes {
            pasta_claude: pasta,
            ..Default::default()
        }
    }

    #[test]
    fn caminho_recusa_id_invalido_e_agente_desconhecido() {
        let fontes = fontes_claude(std::env::temp_dir().join("aie63-sem-sessoes"));
        assert!(caminho_sessao(&fontes, "claude", "../x").is_err());
        assert_eq!(
            caminho_sessao(&fontes, "outro", "abc").unwrap_err(),
            "Agente desconhecido."
        );
    }

    #[test]
    fn caminho_do_claude_aponta_o_jsonl_achado() {
        let pasta = std::env::temp_dir().join(format!("aie63-claude-{}", std::process::id()));
        let projeto = pasta.join("projects").join("p");
        std::fs::create_dir_all(&projeto).unwrap();
        let jsonl = projeto.join("abc-123.jsonl");
        std::fs::write(&jsonl, "{}\n").unwrap();
        let fontes = fontes_claude(pasta.clone());
        let achado = caminho_sessao(&fontes, "claude", "abc-123").unwrap();
        assert!(achado.ends_with("abc-123.jsonl"), "{achado}");
        assert!(caminho_sessao(&fontes, "claude", "nao-existe").is_err());
        let _ = std::fs::remove_dir_all(&pasta);
    }
}

#[cfg(test)]
mod testes_titulo {
    use super::*;

    #[test]
    fn titulo_tira_enderecos_etiquetas_e_marcas() {
        assert_eq!(
            titulo_do_texto("  ## Corrige o login https://exemplo.com/a?b=1 agora ").as_deref(),
            Some("Corrige o login agora")
        );
        assert_eq!(
            titulo_do_texto("<command-name>/init</command-name>").as_deref(),
            Some("/init")
        );
        assert_eq!(
            titulo_do_texto("<ide_opened_file>x.ts</ide_opened_file> Revisa isto").as_deref(),
            Some("x.ts Revisa isto")
        );
    }

    #[test]
    fn titulo_pula_linhas_que_ficam_vazias() {
        assert_eq!(
            titulo_do_texto(
                "https://exemplo.com/so-um-link

Depois o pedido"
            )
            .as_deref(),
            Some("Depois o pedido")
        );
        assert_eq!(
            titulo_do_texto(
                "https://exemplo.com
<a></a>"
            ),
            None
        );
        assert_eq!(titulo_do_texto(""), None);
    }

    #[test]
    fn titulo_longo_ganha_reticencias_e_acentos_nao_quebram() {
        let longo = "ã".repeat(200);
        let titulo = titulo_do_texto(&longo).unwrap();
        assert_eq!(titulo.chars().count(), LIMITE_TITULO);
        assert!(titulo.ends_with('…'));
    }

    #[test]
    fn titulo_com_menor_sem_fechar_nao_engole_a_linha() {
        assert_eq!(
            titulo_do_texto("se a < b entao falha").as_deref(),
            Some("se a b entao falha")
        );
    }
}

#[cfg(test)]
mod testes_imagens_sessao {
    use super::*;
    use ai_ecosystem_index::exibicao_docx::base64;
    use serde_json::json;
    use tempfile::TempDir;

    const PNG_1X1: &[u8] = &[
        0x89, b'P', b'N', b'G', 0x0d, 0x0a, 0x1a, 0x0a, 0x00, 0x00, 0x00, 0x0d, b'I', b'H', b'D',
        b'R', 0x00, 0x00, 0x00, 0x01, 0x00, 0x00, 0x00, 0x01, 0x08, 0x06, 0x00, 0x00, 0x00, 0x1f,
        0x15, 0xc4, 0x89, 0x00, 0x00, 0x00, 0x0a, b'I', b'D', b'A', b'T', 0x78, 0x9c, 0x63, 0x00,
        0x01, 0x00, 0x00, 0x05, 0x00, 0x01, 0x0d, 0x0a, 0x2d, 0xb4, 0x00, 0x00, 0x00, 0x00, b'I',
        b'E', b'N', b'D', 0xae, 0x42, 0x60, 0x82,
    ];

    #[test]
    fn ler_sessao_claude_inclui_imagens_de_usuario_e_tool_result() {
        let dir = TempDir::new().unwrap();
        let pasta_claude = dir.path();
        let proj = pasta_claude.join("projects/p");
        fs::create_dir_all(&proj).unwrap();

        let b64 = base64(PNG_1X1);
        let conteudo = [
            json!({
                "type": "user",
                "timestamp": "2026-10-21T15:00:00.000Z",
                "sessionId": "s-img",
                "cwd": "C:\\x",
                "message": {
                    "role": "user",
                    "content": [
                        { "type": "text", "text": "Olha este print" },
                        { "type": "image", "source": { "type": "base64", "media_type": "image/png", "data": b64 } }
                    ]
                }
            }),
            json!({
                "type": "assistant",
                "timestamp": "2026-10-21T15:00:05.000Z",
                "message": {
                    "role": "assistant",
                    "stop_reason": "tool_use",
                    "content": [{ "type": "tool_use", "id": "t1", "name": "shot", "input": {} }]
                }
            }),
            json!({
                "type": "user",
                "timestamp": "2026-10-21T15:00:06.000Z",
                "message": {
                    "role": "user",
                    "content": [{
                        "type": "tool_result",
                        "tool_use_id": "t1",
                        "content": [{ "type": "image", "source": { "type": "base64", "media_type": "image/png", "data": b64 } }]
                    }]
                }
            }),
            json!({
                "type": "assistant",
                "timestamp": "2026-10-21T15:00:10.000Z",
                "message": {
                    "role": "assistant",
                    "stop_reason": "end_turn",
                    "content": [{ "type": "text", "text": "Analisado." }]
                }
            }),
        ]
        .iter()
        .map(|v| format!("{v}\n"))
        .collect::<String>();
        fs::write(proj.join("s-img.jsonl"), conteudo).unwrap();

        let fontes = FontesSessoes {
            pasta_claude: pasta_claude.to_path_buf(),
            ..Default::default()
        };
        let detalhe = ler_sessao(&fontes, "claude", "s-img").unwrap();
        assert_eq!(detalhe.eventos.len(), 2);
        assert_eq!(detalhe.eventos[0].tipo, "usuario");
        assert_eq!(detalhe.eventos[0].imagens.len(), 1);
        assert_eq!(detalhe.eventos[0].imagens[0].mime, "image/png");
        assert_eq!(detalhe.eventos[1].tipo, "assistente");
        assert_eq!(detalhe.eventos[1].imagens.len(), 1);
        assert_eq!(detalhe.eventos[1].imagens[0].dados_base64, b64);
    }

    #[test]
    fn listar_sessoes_ignora_conteudo_alem_do_limite_e_reaproveita_cache() {
        let dir = TempDir::new().unwrap();
        let pasta_claude = dir.path().join("claude");
        let pasta_proj = pasta_claude.join("projects").join("p1");
        let pasta_sess = pasta_claude.join("sessions");
        fs::create_dir_all(&pasta_proj).unwrap();
        fs::create_dir_all(&pasta_sess).unwrap();

        // Cria 12 sessões; apenas as 2 mais novas entram no limite e devem ser lidas.
        for i in 0..12 {
            let id = format!("sess-{i:02}");
            let arq = pasta_proj.join(format!("{id}.jsonl"));
            let linha = json!({
                "type": "user",
                "timestamp": "2026-11-25T12:00:00.000Z",
                "sessionId": id,
                "cwd": "C:\\proj",
                "message": { "role": "user", "content": format!("Mensagem {i:02}") }
            });
            fs::write(&arq, format!("{linha}\n")).unwrap();
            // Pausa curta apenas nas duas últimas para garantir mtimes maiores.
            if i >= 9 {
                std::thread::sleep(std::time::Duration::from_millis(15));
            }
        }

        // Sessão com nome em sessions/*.json e subagente com meta.json
        fs::write(
            pasta_sess.join("999.json"),
            r#"{"sessionId":"sess-11","name":"Nome Oficial"}"#,
        )
        .unwrap();
        let sub_dir = pasta_proj.join("sess-11").join("subagents");
        fs::create_dir_all(&sub_dir).unwrap();
        std::thread::sleep(std::time::Duration::from_millis(15));
        fs::write(
            sub_dir.join("agent-a1.meta.json"),
            r#"{"agentType":"Explore","description":"Subagente via meta"}"#,
        )
        .unwrap();
        fs::write(
            sub_dir.join("agent-a1.jsonl"),
            r#"{"type":"user","timestamp":"2026-11-25T12:01:00.000Z","message":{"role":"user","content":"Texto fallback"}}"#,
        )
        .unwrap();

        let fontes = FontesSessoes {
            pasta_claude: pasta_claude.clone(),
            ..Default::default()
        };
        let topo = listar_sessoes(&fontes, 0, 3);
        assert_eq!(topo.len(), 3);
        assert_eq!(topo[0].id, "sess-11::a1");
        assert_eq!(topo[0].titulo, "Subagente via meta");
        assert_eq!(topo[0].cwd.as_deref(), Some("C:\\proj"));
        assert_eq!(topo[1].id, "sess-11");
        assert_eq!(topo[1].titulo, "Nome Oficial");

        // Segunda chamada usa o cache para entradas inalteradas e invalida quando sessions/*.json muda.
        fs::write(
            pasta_sess.join("999.json"),
            r#"{"sessionId":"sess-11","name":"Nome Atualizado"}"#,
        )
        .unwrap();
        let topo_2 = listar_sessoes(&fontes, 0, 3);
        assert_eq!(topo_2[1].titulo, "Nome Atualizado");
    }

    #[test]
    fn listar_sessoes_antigravity_pula_jsonl_quando_banco_ja_tem_titulo() {
        let dir = TempDir::new().unwrap();
        let pasta_claude = dir.path().join("claude");
        let home_ag = dir.path().join("ag");
        let pasta_logs = home_ag
            .join("brain")
            .join("ag-1")
            .join(".system_generated")
            .join("logs");
        fs::create_dir_all(&pasta_claude).unwrap();
        fs::create_dir_all(&pasta_logs).unwrap();

        // JSONL inválido como transcript_full: se fosse parseado para título, daria "Conversa sem título".
        fs::write(
            pasta_logs.join("transcript_full.jsonl"),
            "conteudo qualquer\n",
        )
        .unwrap();

        let conn = rusqlite::Connection::open(home_ag.join("conversation_summaries.db")).unwrap();
        conn.execute(
            "CREATE TABLE conversation_summaries (
                conversation_id TEXT PRIMARY KEY,
                title TEXT,
                workspace_uris TEXT,
                last_modified_time TEXT,
                nesting_depth INTEGER,
                parent_conversation_id TEXT
            )",
            [],
        )
        .unwrap();
        conn.execute(
            "INSERT INTO conversation_summaries (conversation_id, title, workspace_uris, last_modified_time, nesting_depth, parent_conversation_id)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
            rusqlite::params!["ag-1", "Titulo do SQLite", "[]", "", 0, ""],
        )
        .unwrap();
        drop(conn);

        let fontes = FontesSessoes {
            pasta_claude,
            homes_antigravity: vec![home_ag],
            ..Default::default()
        };
        let resumos = listar_sessoes(&fontes, 0, 10);
        assert_eq!(resumos.len(), 1);
        assert_eq!(resumos[0].id, "ag-1");
        assert_eq!(resumos[0].titulo, "Titulo do SQLite");
    }
}

#[cfg(test)]
mod testes_transcript_do_app {
    use super::*;

    #[test]
    fn primeira_linha_maior_que_o_prefixo_e_reconhecida() {
        let dir = tempfile::tempdir().unwrap();
        let caminho = dir.path().join("transcript_full.jsonl");
        let linha = serde_json::json!({
            "content": format!("<USER_REQUEST>
### INSTRUÇÕES DO APP
{}", "x".repeat(20_000))
        });
        fs::write(
            &caminho,
            format!(
                "{linha}
"
            ),
        )
        .unwrap();
        assert!(transcript_do_app(&caminho));
    }
}
