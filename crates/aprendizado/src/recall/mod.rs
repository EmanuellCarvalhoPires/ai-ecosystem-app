//! **Recall episódico** (ADR 0033, AIE-247): índice SQLite FTS5 dedicado sobre as mensagens
//! estruturadas dos transcripts de Claude Code, Antigravity, Codex e Grok Build, com a tool
//! `session_search`. Só lê os transcripts (as notas de log em Markdown continuam com o módulo de
//! logs) e não chama LLM.
//!
//! Alimentação em produção: varredura incremental das pastas de sessões dos agentes (assinatura
//! `tamanho` + `mtime` de cada transcript; só os que mudaram são relidos) feita por uma thread do
//! módulo (`aprendizado-recall`), 30 s depois de abrir e a cada 10 min, mais um pedido de
//! varredura quando a `session_search` encontra o índice com mais de 2 min. A primeira consulta
//! com o índice ainda vazio faz a varredura na hora (se a thread não estiver no meio de uma).
//! Sem a thread (testes), toda consulta faz a varredura incremental antes de responder.
//!
//! Segredos: todo texto e toda saída de ferramenta passam por `protecao::redigir` (com os valores
//! do cofre de segredos quando o redator do app estiver disponível) antes de gravar; a saída de
//! ferramentas que tocaram um Arquivo sensível nem é guardada.

pub mod banco;
pub mod consulta;
pub mod extracao;

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Condvar, Mutex, PoisonError, TryLockError, Weak};
use std::time::{Duration, Instant};

use ai_ecosystem_core::compartilhado::ServicosCompartilhados;
use ai_ecosystem_core::protecao::{redigir, Redator};
use chrono::Utc;
use serde::Serialize;
use serde_json::{json, Value};
use std::sync::LazyLock;

use regex::Regex;

use crate::escopo::{alvo_projeto, raiz_repositorio};
use banco::{MensagemIndexada, SessaoIndexada, UsoSkill, META_ULTIMA_VARREDURA};
use extracao::{ler_com_meta, listar_fontes, FonteRecall, FontesRecall};

/// Arquivo do banco dentro de `<pasta_dados>\aprendizado`.
pub const ARQUIVO_BANCO: &str = "recall.sqlite";
/// Espera antes da primeira varredura da thread.
pub const ATRASO_INICIAL: Duration = Duration::from_secs(30);
/// Intervalo entre varreduras da thread.
pub const INTERVALO: Duration = Duration::from_secs(600);
/// Idade a partir da qual uma consulta pede nova varredura.
pub const IDADE_MAXIMA_MS: u64 = 120_000;
/// Erros guardados no relatório.
const ERROS_NO_RELATORIO: usize = 10;

/// Uso de skill numa chamada de ferramenta: a tool `Skill` do Claude Code (`"skill": "<nome>"`)
/// ou a leitura de `.../skills/<nome>/SKILL.md` em qualquer agente.
static RE_USO_SKILL: LazyLock<Vec<Regex>> = LazyLock::new(|| {
    [
        r#"^Skill\s+\{.*?"skill"\s*:\s*"([A-Za-z0-9][A-Za-z0-9_:-]*)""#,
        r"[\\/]skills[\\/]+([A-Za-z0-9][A-Za-z0-9_-]*)[\\/]+SKILL\.md",
    ]
    .into_iter()
    .map(|p| Regex::new(p).expect("regex de uso de skill válida"))
    .collect()
});

/// Nome da skill usada numa mensagem de ferramenta (minúsculo; sem o prefixo `plugin:`).
pub fn skill_usada(texto: &str) -> Option<String> {
    RE_USO_SKILL.iter().find_map(|re| {
        let nome = re.captures(texto)?.get(1)?.as_str();
        let nome = nome.rsplit(':').next().unwrap_or(nome);
        (!nome.is_empty()).then(|| nome.to_ascii_lowercase())
    })
}

/// Chamado depois de cada varredura com os usos de skills observados (nome -> (usos, último ms)).
pub type AoVarrer = Box<dyn Fn(&HashMap<String, (i64, i64)>) + Send + Sync>;

/// Resultado de uma varredura.
#[derive(Debug, Clone, Default, Serialize, PartialEq, Eq)]
pub struct RelatorioIndexacao {
    pub sessoes_vistas: usize,
    pub sessoes_indexadas: usize,
    pub sem_mudanca: usize,
    pub mensagens_gravadas: usize,
    pub erros: Vec<String>,
    pub duracao_ms: u64,
}

/// Situação do índice.
#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
pub struct EstadoRecall {
    pub banco: String,
    pub sessoes: i64,
    pub mensagens: i64,
    /// Última varredura completa (RFC 3339), se houve.
    pub ultima_varredura: Option<String>,
    pub indexando: bool,
    pub segundo_plano: bool,
}

#[derive(Default)]
struct Sinal {
    parar: bool,
    pedido: bool,
}

/// Sessão achada no índice pelo id.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SessaoAchada {
    pub agente: String,
    pub caminho: String,
    pub cwd: Option<String>,
}

/// Mensagem de uma sessão para o resumo do Revisor em segundo plano.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MensagemDigest {
    pub papel: String,
    pub ferramenta: Option<String>,
    pub texto: String,
    pub saida: Option<String>,
}

/// Índice do Recall episódico.
pub struct Recall {
    caminho_banco: PathBuf,
    fontes: FontesRecall,
    cofre: PathBuf,
    servicos: Arc<ServicosCompartilhados>,
    trava: Mutex<()>,
    ultima_ms: AtomicU64,
    indexando: AtomicBool,
    segundo_plano: AtomicBool,
    sinal: Arc<(Mutex<Sinal>, Condvar)>,
    ao_varrer: Mutex<Option<AoVarrer>>,
}

impl Drop for Recall {
    fn drop(&mut self) {
        let (trava, cv) = &*self.sinal;
        trava.lock().unwrap_or_else(PoisonError::into_inner).parar = true;
        cv.notify_all();
    }
}

fn agora_ms() -> u64 {
    u64::try_from(Utc::now().timestamp_millis()).unwrap_or(0)
}

impl Recall {
    /// Abre o índice em `<pasta_aprendizado>\recall.sqlite` (o banco só é criado na primeira
    /// varredura ou consulta).
    pub fn novo(
        pasta_aprendizado: &Path,
        fontes: FontesRecall,
        cofre: PathBuf,
        servicos: Arc<ServicosCompartilhados>,
    ) -> Arc<Recall> {
        let caminho_banco = pasta_aprendizado.join(ARQUIVO_BANCO);
        let ultima = if caminho_banco.is_file() {
            banco::abrir(&caminho_banco)
                .ok()
                .and_then(|c| banco::ler_meta(&c, META_ULTIMA_VARREDURA))
                .and_then(|v| v.parse().ok())
                .unwrap_or(0)
        } else {
            0
        };
        Arc::new(Recall {
            caminho_banco,
            fontes,
            cofre,
            servicos,
            trava: Mutex::new(()),
            ultima_ms: AtomicU64::new(ultima),
            indexando: AtomicBool::new(false),
            segundo_plano: AtomicBool::new(false),
            sinal: Arc::new((Mutex::new(Sinal::default()), Condvar::new())),
            ao_varrer: Mutex::new(None),
        })
    }

    /// Caminho do banco.
    pub fn caminho_banco(&self) -> &Path {
        &self.caminho_banco
    }

    /// Liga a thread de varredura incremental em segundo plano.
    pub fn iniciar_segundo_plano(self: &Arc<Self>, atraso: Duration, intervalo: Duration) {
        if self.segundo_plano.swap(true, Ordering::SeqCst) {
            return;
        }
        let fraco: Weak<Recall> = Arc::downgrade(self);
        let sinal = Arc::clone(&self.sinal);
        let _ = std::thread::Builder::new()
            .name("aprendizado-recall".to_string())
            .spawn(move || {
                let mut espera = atraso;
                loop {
                    {
                        let (trava, cv) = &*sinal;
                        let mut estado = trava.lock().unwrap_or_else(PoisonError::into_inner);
                        if !estado.parar && !estado.pedido {
                            estado = cv
                                .wait_timeout(estado, espera)
                                .unwrap_or_else(PoisonError::into_inner)
                                .0;
                        }
                        if estado.parar {
                            break;
                        }
                        estado.pedido = false;
                    }
                    let Some(recall) = fraco.upgrade() else {
                        break;
                    };
                    let _ = recall.indexar();
                    drop(recall);
                    espera = intervalo;
                }
            });
    }

    fn pedir_varredura(&self) {
        let (trava, cv) = &*self.sinal;
        trava.lock().unwrap_or_else(PoisonError::into_inner).pedido = true;
        cv.notify_all();
    }

    /// Situação do índice.
    pub fn estado(&self) -> EstadoRecall {
        let (sessoes, mensagens) = if self.caminho_banco.is_file() {
            banco::abrir(&self.caminho_banco)
                .map(|c| banco::totais(&c))
                .unwrap_or((0, 0))
        } else {
            (0, 0)
        };
        let ultima = self.ultima_ms.load(Ordering::SeqCst);
        EstadoRecall {
            banco: self.caminho_banco.display().to_string(),
            sessoes,
            mensagens,
            ultima_varredura: (ultima > 0)
                .then(|| {
                    chrono::DateTime::<Utc>::from_timestamp_millis(ultima as i64)
                        .map(|d| d.to_rfc3339())
                })
                .flatten(),
            indexando: self.indexando.load(Ordering::SeqCst),
            segundo_plano: self.segundo_plano.load(Ordering::SeqCst),
        }
    }

    /// Varredura incremental completa (espera outra que esteja em andamento).
    pub fn indexar(&self) -> Result<RelatorioIndexacao, String> {
        let _guarda = self.trava.lock().unwrap_or_else(PoisonError::into_inner);
        self.indexar_com_trava()
    }

    /// Varre só se nenhuma outra varredura estiver em andamento (`None` = ocupado).
    fn tentar_indexar(&self) -> Option<Result<RelatorioIndexacao, String>> {
        let _guarda = match self.trava.try_lock() {
            Ok(g) => g,
            Err(TryLockError::Poisoned(e)) => e.into_inner(),
            Err(TryLockError::WouldBlock) => return None,
        };
        Some(self.indexar_com_trava())
    }

    fn indexar_com_trava(&self) -> Result<RelatorioIndexacao, String> {
        self.indexando.store(true, Ordering::SeqCst);
        let resultado = self.varrer();
        self.indexando.store(false, Ordering::SeqCst);
        resultado
    }

    fn varrer(&self) -> Result<RelatorioIndexacao, String> {
        let inicio = Instant::now();
        let mut conn = banco::abrir(&self.caminho_banco)
            .map_err(|e| format!("falha ao abrir o índice de sessões: {e}"))?;
        let redator = self.servicos.redator();
        let mut relatorio = RelatorioIndexacao::default();
        let mut projetos: HashMap<String, Option<String>> = HashMap::new();
        for fonte in listar_fontes(&self.fontes) {
            relatorio.sessoes_vistas += 1;
            let chave = format!("{}/{}", fonte.agente, fonte.id);
            if banco::assinatura(&conn, &chave) == Some((fonte.tamanho, fonte.mtime_ms)) {
                relatorio.sem_mudanca += 1;
                continue;
            }
            let (mensagens, usos, sessao) =
                match self.preparar(&fonte, redator.as_ref(), &mut projetos) {
                    Ok(par) => par,
                    Err(erro) => {
                        if relatorio.erros.len() < ERROS_NO_RELATORIO {
                            relatorio
                                .erros
                                .push(format!("{} {}: {erro}", fonte.agente, fonte.id));
                        }
                        // Grava a assinatura sem mensagens para não reler a cada varredura.
                        let mtime = i64::try_from(fonte.mtime_ms).unwrap_or(0);
                        (
                            Vec::new(),
                            Vec::new(),
                            self.sessao_base(&fonte, mtime, mtime, &mut projetos),
                        )
                    }
                };
            banco::substituir_sessao(&mut conn, &sessao, &mensagens, &usos)
                .map_err(|e| format!("falha ao gravar no índice de sessões: {e}"))?;
            relatorio.sessoes_indexadas += 1;
            relatorio.mensagens_gravadas += mensagens.len();
        }
        let agora = agora_ms();
        let _ = banco::gravar_meta(&conn, META_ULTIMA_VARREDURA, &agora.to_string());
        self.ultima_ms.store(agora, Ordering::SeqCst);
        relatorio.duracao_ms = inicio.elapsed().as_millis() as u64;
        let gancho = self
            .ao_varrer
            .lock()
            .unwrap_or_else(PoisonError::into_inner);
        if let Some(gancho) = gancho.as_ref() {
            if let Ok(usos) = banco::usos_por_skill(&conn) {
                gancho(&usos);
            }
        }
        Ok(relatorio)
    }

    /// Define o que rodar depois de cada varredura (a telemetria das Skills aprendidas).
    pub fn ao_varrer(&self, gancho: AoVarrer) {
        *self
            .ao_varrer
            .lock()
            .unwrap_or_else(PoisonError::into_inner) = Some(gancho);
    }

    /// Usos de skills observados nos transcripts indexados (nome -> (usos, último momento ms)).
    pub fn usos_de_skills(&self) -> HashMap<String, (i64, i64)> {
        if !self.caminho_banco.is_file() {
            return HashMap::new();
        }
        banco::abrir(&self.caminho_banco)
            .ok()
            .and_then(|c| banco::usos_por_skill(&c).ok())
            .unwrap_or_default()
    }

    fn projeto_de(
        &self,
        cwd: Option<&str>,
        cache: &mut HashMap<String, Option<String>>,
    ) -> Option<String> {
        let cwd = cwd?.trim();
        if cwd.is_empty() {
            return None;
        }
        if let Some(p) = cache.get(cwd) {
            return p.clone();
        }
        let caminho = Path::new(cwd);
        let projeto = if caminho.is_absolute() {
            alvo_projeto(&self.cofre, None, Some(caminho))
                .ok()
                .and_then(|a| a.projeto)
                .or_else(|| {
                    raiz_repositorio(caminho)
                        .file_name()
                        .map(|n| n.to_string_lossy().into_owned())
                })
        } else {
            None
        };
        cache.insert(cwd.to_string(), projeto.clone());
        projeto
    }

    fn sessao_base(
        &self,
        fonte: &FonteRecall,
        inicio_ms: i64,
        fim_ms: i64,
        projetos: &mut HashMap<String, Option<String>>,
    ) -> SessaoIndexada {
        SessaoIndexada {
            chave: format!("{}/{}", fonte.agente, fonte.id),
            agente: fonte.agente.to_string(),
            id: fonte.id.clone(),
            titulo: fonte.titulo.clone(),
            cwd: fonte.cwd.clone(),
            projeto: self.projeto_de(fonte.cwd.as_deref(), projetos),
            classe: fonte.classe.id(),
            peso: fonte.classe.peso(),
            pai: fonte.pai.clone(),
            inicio_ms,
            fim_ms,
            caminho: fonte.caminho.display().to_string(),
            tamanho: fonte.tamanho,
            mtime_ms: fonte.mtime_ms,
        }
    }

    fn preparar(
        &self,
        fonte: &FonteRecall,
        redator: Option<&Redator>,
        projetos: &mut HashMap<String, Option<String>>,
    ) -> Result<(Vec<MensagemIndexada>, Vec<UsoSkill>, SessaoIndexada), String> {
        let (extraidas, meta) = ler_com_meta(fonte)?;
        let mut fonte = fonte.clone();
        if let Some(classe) = meta.classe {
            fonte.classe = classe;
        }
        if fonte.cwd.is_none() {
            fonte.cwd = meta.cwd;
        }
        if fonte.titulo.trim().is_empty() {
            fonte.titulo = meta
                .titulo
                .unwrap_or_else(|| "Sessão sem título".to_string());
        }
        fonte.titulo = redigir(&fonte.titulo, redator);
        let mensagens: Vec<MensagemIndexada> = extraidas
            .into_iter()
            .map(|m| MensagemIndexada {
                papel: m.papel.id(),
                ferramenta: m.ferramenta,
                texto: redigir(&m.texto, redator),
                saida: m.saida.map(|s| redigir(&s, redator)),
                momento_ms: m.momento_ms,
            })
            .collect();
        let reserva = i64::try_from(fonte.mtime_ms).unwrap_or(0);
        let inicio = mensagens
            .iter()
            .map(|m| m.momento_ms)
            .min()
            .unwrap_or(reserva);
        let fim = mensagens
            .iter()
            .map(|m| m.momento_ms)
            .max()
            .unwrap_or(reserva);
        let usos: Vec<UsoSkill> = mensagens
            .iter()
            .enumerate()
            .filter(|(_, m)| m.papel == extracao::Papel::Ferramenta.id())
            .filter_map(|(i, m)| {
                skill_usada(&m.texto).map(|skill| UsoSkill {
                    ordem: i as i64 + 1,
                    skill,
                    momento_ms: m.momento_ms,
                })
            })
            .collect();
        let sessao = self.sessao_base(&fonte, inicio, fim, projetos);
        Ok((mensagens, usos, sessao))
    }

    /// Sessão indexada pelo id (a mais recente, se houver mais de um agente com o mesmo id):
    /// agente do índice, caminho do transcript e pasta de trabalho. Usada pelo Revisor em segundo
    /// plano (AIE-249) no disparo manual sem evento no spool.
    pub fn sessao_por_id(&self, id: &str) -> Option<SessaoAchada> {
        let conn = banco::abrir(&self.caminho_banco).ok()?;
        conn.query_row(
            "SELECT agente, caminho, cwd FROM sessoes WHERE id = ?1 ORDER BY fim DESC LIMIT 1",
            [id],
            |l| {
                Ok(SessaoAchada {
                    agente: l.get(0)?,
                    caminho: l.get(1)?,
                    cwd: l.get(2)?,
                })
            },
        )
        .ok()
    }

    /// Sessão interativa mais recente de um agente do índice (`claude-code`, `antigravity`,
    /// `codex`, `grok-build`), ou de qualquer agente com `None`: o alvo do `/refine` sem sessão.
    pub fn sessao_mais_recente(&self, agente: Option<&str>) -> Option<(String, SessaoAchada)> {
        let conn = banco::abrir(&self.caminho_banco).ok()?;
        let sql = "SELECT id, agente, caminho, cwd FROM sessoes
             WHERE classe = 'interactive' AND (?1 IS NULL OR agente = ?1)
             ORDER BY fim DESC LIMIT 1";
        conn.query_row(sql, [agente], |l| {
            Ok((
                l.get::<_, String>(0)?,
                SessaoAchada {
                    agente: l.get(1)?,
                    caminho: l.get(2)?,
                    cwd: l.get(3)?,
                },
            ))
        })
        .ok()
    }

    /// Últimas `limite` mensagens de uma sessão indexada, em ordem (já redigidas e cortadas pela
    /// indexação). Vazio quando a sessão não está no índice.
    pub fn mensagens_da_sessao(&self, id: &str, limite: usize) -> Vec<MensagemDigest> {
        let Ok(conn) = banco::abrir(&self.caminho_banco) else {
            return Vec::new();
        };
        let Ok(chave) = conn.query_row(
            "SELECT chave FROM sessoes WHERE id = ?1 ORDER BY fim DESC LIMIT 1",
            [id],
            |l| l.get::<_, String>(0),
        ) else {
            return Vec::new();
        };
        let Ok(mut stmt) = conn.prepare(
            "SELECT papel, ferramenta, texto, saida FROM mensagens WHERE sessao = ?1
             ORDER BY ordem DESC LIMIT ?2",
        ) else {
            return Vec::new();
        };
        let linhas = stmt.query_map(rusqlite::params![chave, limite as i64], |l| {
            Ok(MensagemDigest {
                papel: l.get(0)?,
                ferramenta: l.get(1)?,
                texto: l.get(2)?,
                saida: l.get(3)?,
            })
        });
        let mut lista: Vec<MensagemDigest> = match linhas {
            Ok(it) => it.filter_map(Result::ok).collect(),
            Err(_) => Vec::new(),
        };
        lista.reverse();
        lista
    }

    /// A tool `session_search`.
    pub fn buscar(&self, args: &Value) -> Result<Value, String> {
        let pedido = consulta::Pedido::de_args(args, Utc::now())?;
        let mut aviso: Option<&str> = None;
        if self.segundo_plano.load(Ordering::SeqCst) {
            let ultima = self.ultima_ms.load(Ordering::SeqCst);
            if ultima == 0 {
                match self.tentar_indexar() {
                    Some(Err(e)) => return Err(e),
                    Some(Ok(_)) => {}
                    None => aviso = Some("o índice de sessões ainda está sendo montado; a resposta pode estar incompleta"),
                }
            } else if agora_ms().saturating_sub(ultima) > IDADE_MAXIMA_MS {
                self.pedir_varredura();
            }
        } else {
            self.indexar()?;
        }
        let conn = banco::abrir(&self.caminho_banco)
            .map_err(|e| format!("falha ao abrir o índice de sessões: {e}"))?;
        let mut resposta = consulta::executar(&conn, &pedido)?;
        if let (Some(aviso), Some(obj)) = (aviso, resposta.as_object_mut()) {
            obj.insert("warning".into(), json!(aviso));
        }
        Ok(resposta)
    }
}
