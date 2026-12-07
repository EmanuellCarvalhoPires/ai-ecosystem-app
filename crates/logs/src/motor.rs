//! Motor síncrono e thread-safe de sincronização de logs de conversa em Markdown.

use std::collections::{BTreeMap, HashSet};
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, PoisonError};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use ai_ecosystem_core::compartilhado::ServicosCompartilhados;
use ai_ecosystem_core::config::{ConfigLogs, ModoLogs};
use ai_ecosystem_index::cofre::varrer;
use chrono::SecondsFormat;

use crate::adocao;
use crate::checkpoints::{Checkpoint, Checkpoints, Resultado as ResultadoCheckpoints};
use crate::classificar::{eh_nao_interativa, pai_do_fork};
use crate::entidades::{extrair as extrair_entidades, PrefixosJira};
use crate::fila::FilaSessoes;
use crate::imagens::{
    gravar_imagens_pendentes, preparar_imagens_turno, GravacaoImagem, ImagemExtraida,
};
use crate::localizador::{InfoSessaoJson, Localizador};
use crate::nota::{
    acrescentar_entradas, adicionar_a_lista, caminho_unico, definir_propriedade, mesclar_entidades,
    montar_nota_com_redator, nome_arquivo, Agente, CabecalhoNota, EntradaNota,
};
use crate::projetos::{Projeto, RastreadorProjetos};
use crate::redator::{redigir_com_redator, Redator};
use crate::subnotas::{
    atualizar_nota_atomico, caminho_relativo_com_barra, gravar_nota_nova, ler_carimbo_arquivo,
    montar_entrada_com_imagens, nome_nota_sem_ext, normalizar_barra_str, sincronizar_subagentes,
    ContextoSubagentes,
};
use crate::titulo::{gerar_titulo_entrada_com_redator, normalizar_nome_sessao, DadosTurnoTitulo};
use crate::transcript::{analisar_texto_completo, nome_base, OpcoesTranscript, Turno};

const PASTA_LOGS_PADRAO: &str = "Knowledge/Logs";
const NOME_NOTA_MEMORIA: &str = "Memória Claude";
const TEMPO_TURNO_PARADO_PADRAO: Duration = Duration::from_secs(5 * 60);

/// Configuração para criação do [`Motor`].
#[derive(Debug, Clone)]
pub struct ConfigMotor {
    pub cofre: PathBuf,
    pub saida: PathBuf,
    pub pasta_claude: PathBuf,
    pub modo: ModoLogs,
    pub config: ConfigLogs,
    pub deslocamento_min: Option<i32>,
    pub tempo_turno_parado: Duration,
}

impl Default for ConfigMotor {
    fn default() -> Self {
        Self {
            cofre: PathBuf::new(),
            saida: PathBuf::new(),
            pasta_claude: PathBuf::new(),
            modo: ModoLogs::Ativo,
            config: ConfigLogs::default(),
            deslocamento_min: None,
            tempo_turno_parado: TEMPO_TURNO_PARADO_PADRAO,
        }
    }
}

/// Opções que controlam uma execução individual de sincronização.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct OpcoesSync {
    pub forcar: bool,
    pub descarregar: bool,
}

/// Estado resultante de uma sincronização de sessão.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StatusSync {
    Criada,
    Atualizada,
    SemMudanca,
    Ignorada,
    Observada,
    Pendente,
    Erro,
}

/// Resumo retornado após sincronizar uma sessão.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ResultadoSync {
    pub sessao: String,
    pub status: StatusSync,
    pub entradas_adicionadas: usize,
    pub nota: Option<String>,
    pub detalhe: Option<String>,
}

/// Resumo agregado da reconciliação completa de transcripts.
#[derive(Debug, Clone, Default, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct RelatorioReconciliacao {
    pub verificadas: usize,
    pub criadas: usize,
    pub atualizadas: usize,
    pub ignoradas: usize,
    pub entradas_adicionadas: usize,
    pub erros: Vec<String>,
}

/// Evento emitido ao observador após cada sincronização.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EventoMotor {
    pub resultado: ResultadoSync,
    pub agente: Agente,
    pub duracao_ms: u64,
}

/// Sessão já analisada oriunda de fonte externa (como bancos do Antigravity).
#[derive(Debug, Clone)]
pub struct SessaoExterna {
    pub agente: Agente,
    pub id: String,
    pub id_host: Option<String>,
    pub turnos: Vec<Turno>,
    pub cwd: Option<String>,
    pub titulo: Option<String>,
    pub caminho_fonte: PathBuf,
    pub tamanho: u64,
    pub mtime_ms: u64,
}

type CallbackObservador = Arc<dyn Fn(&EventoMotor) + Send + Sync>;

struct EstadoMotor {
    cfg: ConfigMotor,
    checkpoints: Mutex<Checkpoints>,
    rastreador: RastreadorProjetos,
    localizador: Localizador,
    fila: FilaSessoes,
    observador: Mutex<Option<CallbackObservador>>,
    servicos: Option<Arc<ServicosCompartilhados>>,
}

/// Motor central de sincronização de logs em Markdown (clonável e thread-safe).
#[derive(Clone)]
pub struct Motor {
    estado: Arc<EstadoMotor>,
}

struct InfoFork {
    pai_id: String,
    /// Presente quando a sessão vira subnota em `Forks/` sob uma nota pai válida.
    subnota: Option<DestinoSubnotaFork>,
}

struct DestinoSubnotaFork {
    nota_pai_rel: String,
    nota_raiz_rel: String,
}

struct DadosNotaComum<'a> {
    agente: Agente,
    chave_cp: &'a str,
    sessao_prop: String,
    ids_adocao: Vec<String>,
    turnos_brutos: Vec<Turno>,
    imagens_por_turno: Vec<Vec<ImagemExtraida>>,
    nome_sessao_bruto: String,
    titulo_auto_fallback: Option<String>,
    caminho_fonte: &'a Path,
    tamanho: u64,
    mtime_ms: f64,
    parado: bool,
    fork: Option<InfoFork>,
}

struct VerificacaoInicial {
    tamanho: u64,
    mtime_ms: f64,
    parado: bool,
    op: OpcoesSync,
}

struct DadosIgnorada<'a> {
    host: &'a str,
    caminho: &'a Path,
    tamanho: u64,
    mtime_ms: f64,
    motivo: &'a str,
}

struct RetornoPipeline {
    resultado: ResultadoSync,
    vincular_fork_pai: Option<(String, String, String)>,
    subagentes_nota_pai: Option<(String, Option<String>)>,
}

impl RetornoPipeline {
    fn apenas(resultado: ResultadoSync) -> Self {
        Self {
            resultado,
            vincular_fork_pai: None,
            subagentes_nota_pai: None,
        }
    }
}

enum AcaoSync {
    Concluido {
        resultado: ResultadoSync,
        /// Quando uma subnota de fork é criada, o vínculo na nota pai é feito fora do lock do filho.
        vincular_fork_pai: Option<(String, String, String)>,
    },
    SincronizarPaiPrimeiro(String),
}

impl Motor {
    /// Cria uma nova instância do motor com configuração, loja de checkpoints e rastreador de projetos.
    pub fn novo(
        cfg: ConfigMotor,
        checkpoints: Checkpoints,
        rastreador: RastreadorProjetos,
    ) -> Self {
        Self::novo_com_servicos_opcional(cfg, checkpoints, rastreador, None)
    }

    /// Cria uma instância do motor ligada aos serviços compartilhados (para usar o redator do cofre).
    pub fn novo_com_servicos(
        cfg: ConfigMotor,
        checkpoints: Checkpoints,
        rastreador: RastreadorProjetos,
        servicos: Arc<ServicosCompartilhados>,
    ) -> Self {
        Self::novo_com_servicos_opcional(cfg, checkpoints, rastreador, Some(servicos))
    }

    fn novo_com_servicos_opcional(
        cfg: ConfigMotor,
        checkpoints: Checkpoints,
        rastreador: RastreadorProjetos,
        servicos: Option<Arc<ServicosCompartilhados>>,
    ) -> Self {
        let localizador = Localizador::novo(cfg.pasta_claude.clone());
        Self {
            estado: Arc::new(EstadoMotor {
                cfg,
                checkpoints: Mutex::new(checkpoints),
                rastreador,
                localizador,
                fila: FilaSessoes::novo(),
                observador: Mutex::new(None),
                servicos,
            }),
        }
    }

    fn redator(&self) -> Option<Redator> {
        self.estado.servicos.as_ref().and_then(|s| s.redator())
    }

    /// Registra um observador chamado ao término de cada sincronização.
    pub fn definir_observador(&self, cb: Box<dyn Fn(&EventoMotor) + Send + Sync>) {
        let mut guarda = self
            .estado
            .observador
            .lock()
            .unwrap_or_else(PoisonError::into_inner);
        *guarda = Some(Arc::from(cb));
    }

    /// Sincroniza um arquivo de transcript `.jsonl` específico do Claude Code.
    pub fn sincronizar_transcript(&self, caminho: &Path, op: OpcoesSync) -> ResultadoSync {
        let mut visitados = HashSet::new();
        self.sincronizar_transcript_interno(caminho, op, &mut visitados)
    }

    /// Localiza e sincroniza uma sessão do Claude Code pelo seu identificador.
    pub fn sincronizar_sessao(&self, id: &str, op: OpcoesSync) -> ResultadoSync {
        let mut visitados = HashSet::new();
        self.sincronizar_sessao_interno(id, op, &mut visitados)
    }

    /// Trata um evento recebido pelos hooks do Claude Code (`Stop` ou `SessionEnd`).
    pub fn tratar_evento(
        &self,
        evento: &str,
        sessao: &str,
        _cwd: Option<&str>,
        transcript: Option<&str>,
    ) -> ResultadoSync {
        let op = match evento {
            "Stop" => OpcoesSync {
                forcar: true,
                descarregar: false,
            },
            "SessionEnd" => OpcoesSync {
                forcar: true,
                descarregar: true,
            },
            _ => {
                return ResultadoSync {
                    sessao: sessao.to_string(),
                    status: StatusSync::SemMudanca,
                    entradas_adicionadas: 0,
                    nota: None,
                    detalhe: None,
                };
            }
        };

        if let Some(caminho) = transcript.map(str::trim).filter(|p| !p.is_empty()) {
            self.sincronizar_transcript(Path::new(caminho), op)
        } else {
            self.sincronizar_sessao(sessao, op)
        }
    }

    /// Reconcilia os transcripts alterados desde a última reconciliação ou ainda pendentes.
    pub fn reconciliar(&self, forcar: bool) -> RelatorioReconciliacao {
        let mut relatorio = RelatorioReconciliacao::default();
        let mut transcripts = self.estado.localizador.listar_transcripts();
        // Pais antes de forks (ordem crescente por mtime_ms).
        transcripts.sort_by(|a, b| {
            a.mtime_ms
                .cmp(&b.mtime_ms)
                .then_with(|| a.caminho.cmp(&b.caminho))
        });

        let agora_ms = agora_epoch_ms();
        let janela_dias_ms = self
            .estado
            .cfg
            .config
            .reconciliar_ultimos_dias
            .saturating_mul(86_400_000);
        let corte_sem_cp = agora_ms.saturating_sub(janela_dias_ms);
        let parado_ms =
            u64::try_from(self.estado.cfg.tempo_turno_parado.as_millis()).unwrap_or(u64::MAX);

        let (ultima_reconciliacao_ms, snapshot) = {
            let guarda = self
                .estado
                .checkpoints
                .lock()
                .unwrap_or_else(PoisonError::into_inner);
            let mapa: BTreeMap<String, Checkpoint> = guarda
                .todos()
                .map(|(k, v)| (k.to_string(), v.clone()))
                .collect();
            (guarda.ultima_reconciliacao_ms(), mapa)
        };

        for t in &transcripts {
            let cp = snapshot.get(&t.id);
            if cp.is_some_and(|c| c.apagada_pelo_usuario == Some(true) || c.ignorada == Some(true))
            {
                continue;
            }

            let parado = agora_ms.saturating_sub(t.mtime_ms) >= parado_ms;
            let tem_pendente = cp.is_some_and(|c| c.tem_turno_pendente == Some(true));

            let elegivel = match cp {
                None => t.mtime_ms >= corte_sem_cp,
                Some(c) => {
                    if forcar {
                        true
                    } else if c.offset > 0
                        && c.mesmo_tamanho_e_mtime(t.tamanho, t.mtime_ms as f64)
                        && !(tem_pendente && parado)
                    {
                        false
                    } else {
                        t.mtime_ms > ultima_reconciliacao_ms
                            || tem_pendente
                            || !c.mesmo_tamanho_e_mtime(t.tamanho, t.mtime_ms as f64)
                    }
                }
            };

            if !elegivel {
                continue;
            }

            relatorio.verificadas += 1;
            let op = OpcoesSync {
                forcar: forcar || (tem_pendente && parado),
                descarregar: false,
            };
            let res = self.sincronizar_transcript(&t.caminho, op);
            match res.status {
                StatusSync::Criada => {
                    relatorio.criadas += 1;
                    relatorio.entradas_adicionadas += res.entradas_adicionadas;
                }
                StatusSync::Atualizada => {
                    relatorio.atualizadas += 1;
                    relatorio.entradas_adicionadas += res.entradas_adicionadas;
                }
                StatusSync::Ignorada => {
                    relatorio.ignoradas += 1;
                }
                StatusSync::Erro => {
                    relatorio.erros.push(format!(
                        "{}: {}",
                        res.sessao,
                        res.detalhe.as_deref().unwrap_or("erro desconhecido")
                    ));
                }
                StatusSync::SemMudanca | StatusSync::Observada | StatusSync::Pendente => {}
            }
        }

        let mut guarda = self
            .estado
            .checkpoints
            .lock()
            .unwrap_or_else(PoisonError::into_inner);
        guarda.podar_transcripts_sumidos(&|p| p.is_file());
        guarda.marcar_reconciliado(agora_ms);
        if let Err(err) = guarda.salvar() {
            relatorio
                .erros
                .push(format!("Erro ao salvar checkpoints: {err}"));
        }

        relatorio
    }

    /// Marca como apagada pelo usuário e ignorada toda sessão cuja `nota_log` seja `caminho_relativo`.
    pub fn nota_apagada(&self, caminho_relativo: &str) {
        let alvo = normalizar_relativo(caminho_relativo);
        let mut guarda = self
            .estado
            .checkpoints
            .lock()
            .unwrap_or_else(PoisonError::into_inner);
        let afetados: Vec<(String, Checkpoint)> = guarda
            .todos()
            .filter_map(|(chave, cp)| {
                let nota = cp.nota_log.as_deref().map(normalizar_relativo)?;
                if nota == alvo {
                    Some((chave.to_string(), cp.clone()))
                } else {
                    None
                }
            })
            .collect();

        for (chave, mut cp) in afetados {
            cp.nota_log = None;
            cp.ignorada = Some(true);
            cp.apagada_pelo_usuario = Some(true);
            guarda.definir(chave, cp);
        }
    }

    /// Sincroniza uma sessão pronta de agente externo (como Antigravity/Gemini), sem forks nem subagentes.
    pub fn sincronizar_externa(&self, sessao: SessaoExterna, op: OpcoesSync) -> ResultadoSync {
        self.sincronizar_externa_com_imagens(sessao, Vec::new(), op)
    }

    /// Sincroniza uma sessão pronta de agente externo com imagens extraídas por turno.
    pub fn sincronizar_externa_com_imagens(
        &self,
        sessao: SessaoExterna,
        imagens_por_turno: Vec<Vec<ImagemExtraida>>,
        op: OpcoesSync,
    ) -> ResultadoSync {
        let inicio = Instant::now();
        let agente = sessao.agente;
        let chave = sessao.id.clone();
        if chave.trim().is_empty() {
            let res = erro_resultado("", "Identificador de sessão externa vazio");
            self.notificar_observador(&res, agente, inicio.elapsed());
            return res;
        }

        let resultado = self.estado.fila.executar(&chave, || {
            let agora_ms = agora_epoch_ms();
            let parado_ms =
                u64::try_from(self.estado.cfg.tempo_turno_parado.as_millis()).unwrap_or(u64::MAX);
            let parado = parado_ms == 0 || agora_ms.saturating_sub(sessao.mtime_ms) >= parado_ms;

            let conhecido = {
                let guarda = self
                    .estado
                    .checkpoints
                    .lock()
                    .unwrap_or_else(PoisonError::into_inner);
                guarda.obter(&chave).cloned()
            };

            let host = sessao
                .id_host
                .as_deref()
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .map(str::to_string)
                .or_else(|| {
                    conhecido
                        .as_ref()
                        .map(|c| c.host_session_id.clone())
                        .filter(|s| !s.trim().is_empty() && !s.starts_with("local_"))
                })
                .unwrap_or_else(|| chave.clone());

            let mut ids_adocao = vec![host.clone()];
            if !ids_adocao.contains(&chave) {
                ids_adocao.push(chave.clone());
            }

            if let Some(res_early) = self.checar_checkpoint_inicial(
                &chave,
                conhecido.as_ref(),
                &ids_adocao,
                VerificacaoInicial {
                    tamanho: sessao.tamanho,
                    mtime_ms: sessao.mtime_ms as f64,
                    parado,
                    op,
                },
            ) {
                return res_early;
            }

            let cwd = sessao.cwd.as_deref().unwrap_or("");
            let decisao = self.estado.rastreador.resolver_cwd(cwd);
            if !decisao.deve_rastrear() {
                self.gravar_cp_ignorada(
                    &chave,
                    conhecido.as_ref(),
                    DadosIgnorada {
                        host: &host,
                        caminho: &sessao.caminho_fonte,
                        tamanho: sessao.tamanho,
                        mtime_ms: sessao.mtime_ms as f64,
                        motivo: "fora_das_pastas",
                    },
                );
                return ResultadoSync {
                    sessao: chave.clone(),
                    status: StatusSync::Ignorada,
                    entradas_adicionadas: 0,
                    nota: None,
                    detalhe: Some("fora_das_pastas".to_string()),
                };
            }

            let nome_sessao = sessao
                .titulo
                .as_deref()
                .map(str::trim)
                .filter(|t| !t.is_empty() && *t != chave)
                .map(str::to_string)
                .unwrap_or_default();

            self.executar_pipeline_nota(
                DadosNotaComum {
                    agente,
                    chave_cp: &chave,
                    sessao_prop: host,
                    ids_adocao,
                    turnos_brutos: sessao.turnos,
                    imagens_por_turno,
                    nome_sessao_bruto: nome_sessao,
                    titulo_auto_fallback: None,
                    caminho_fonte: &sessao.caminho_fonte,
                    tamanho: sessao.tamanho,
                    mtime_ms: sessao.mtime_ms as f64,
                    parado,
                    fork: None,
                },
                conhecido.as_ref(),
                decisao.projeto().map(str::to_string),
                op,
            )
            .resultado
        });

        self.notificar_observador(&resultado, agente, inicio.elapsed());
        resultado
    }

    /// Persiste no disco quaisquer alterações pendentes de checkpoints.
    pub fn salvar_checkpoints(&self) -> ResultadoCheckpoints<()> {
        let mut guarda = self
            .estado
            .checkpoints
            .lock()
            .unwrap_or_else(PoisonError::into_inner);
        guarda.salvar()
    }

    /// Devolve `(rastreadas, ignoradas, ultima_reconciliacao_ms)` com base nos checkpoints em memória.
    pub fn estatisticas(&self) -> (usize, usize, u64) {
        let guarda = self
            .estado
            .checkpoints
            .lock()
            .unwrap_or_else(PoisonError::into_inner);
        let mut rastreadas = 0usize;
        let mut ignoradas = 0usize;
        for (_, cp) in guarda.todos() {
            if cp.ignorada == Some(true) {
                ignoradas += 1;
            } else {
                rastreadas += 1;
            }
        }
        (rastreadas, ignoradas, guarda.ultima_reconciliacao_ms())
    }

    // -------------------------------------------------------------------------
    // Implementação interna do fluxo do Claude Code e pipeline compartilhado
    // -------------------------------------------------------------------------

    fn sincronizar_sessao_interno(
        &self,
        id: &str,
        op: OpcoesSync,
        visitados: &mut HashSet<String>,
    ) -> ResultadoSync {
        let inicio = Instant::now();
        let caminho_cp = {
            let guarda = self
                .estado
                .checkpoints
                .lock()
                .unwrap_or_else(PoisonError::into_inner);
            if let Some(cp) = guarda.obter(id) {
                if cp.apagada_pelo_usuario == Some(true) || cp.ignorada == Some(true) {
                    let res = ResultadoSync {
                        sessao: id.to_string(),
                        status: StatusSync::Ignorada,
                        entradas_adicionadas: 0,
                        nota: None,
                        detalhe: cp.motivo_ignorada.clone(),
                    };
                    drop(guarda);
                    self.notificar_observador(&res, Agente::Claude, inicio.elapsed());
                    return res;
                }
                if !cp.caminho_transcript.trim().is_empty() {
                    let p = PathBuf::from(&cp.caminho_transcript);
                    if p.is_file() {
                        Some(p)
                    } else {
                        None
                    }
                } else {
                    None
                }
            } else {
                None
            }
        };

        let caminho = caminho_cp.or_else(|| self.estado.localizador.caminho_transcript(id));
        match caminho {
            Some(p) => self.sincronizar_transcript_interno(&p, op, visitados),
            None => {
                let res = erro_resultado(id, "Transcript da sessão não encontrado");
                self.notificar_observador(&res, Agente::Claude, inicio.elapsed());
                res
            }
        }
    }

    fn sincronizar_transcript_interno(
        &self,
        caminho: &Path,
        op: OpcoesSync,
        visitados: &mut HashSet<String>,
    ) -> ResultadoSync {
        let inicio = Instant::now();
        let sessao_id = caminho
            .file_stem()
            .and_then(|s| s.to_str())
            .unwrap_or("")
            .trim()
            .to_string();
        if sessao_id.is_empty() {
            let res = erro_resultado("", "Caminho de transcript sem identificador de sessão");
            self.notificar_observador(&res, Agente::Claude, inicio.elapsed());
            return res;
        }

        visitados.insert(sessao_id.clone());
        let mut pais_tentados = HashSet::new();

        let resultado = loop {
            let acao = self.estado.fila.executar(&sessao_id, || {
                self.tentar_sincronizar_claude(&sessao_id, caminho, op, visitados)
            });

            match acao {
                AcaoSync::SincronizarPaiPrimeiro(pai_id) => {
                    if !pais_tentados.insert(pai_id.clone()) || visitados.contains(&pai_id) {
                        // Guarda extra contra laço; re-executa sem tentar o pai novamente.
                        visitados.insert(pai_id);
                        continue;
                    }
                    let op_pai = OpcoesSync {
                        forcar: false,
                        descarregar: op.descarregar,
                    };
                    let _ = self.sincronizar_sessao_interno(&pai_id, op_pai, visitados);
                }
                AcaoSync::Concluido {
                    resultado,
                    vincular_fork_pai,
                } => {
                    if let Some((pai_id, pai_nota_rel, nome_subnota)) = vincular_fork_pai {
                        self.estado.fila.executar(&pai_id, || {
                            let alvo_pai = self.estado.cfg.saida.join(&pai_nota_rel);
                            let _ = atualizar_nota_atomico(&alvo_pai, |conteudo| {
                                (adicionar_a_lista(conteudo, "forks", &nome_subnota), ())
                            });
                        });
                    }
                    break resultado;
                }
            }
        };

        self.notificar_observador(&resultado, Agente::Claude, inicio.elapsed());
        resultado
    }

    fn tentar_sincronizar_claude(
        &self,
        sessao_id: &str,
        caminho: &Path,
        op: OpcoesSync,
        visitados: &HashSet<String>,
    ) -> AcaoSync {
        let carimbo = match ler_carimbo_arquivo(caminho) {
            Ok(c) => c,
            Err(err) => {
                return AcaoSync::Concluido {
                    resultado: erro_resultado(
                        sessao_id,
                        &format!("Falha ao ler metadados de {}: {err}", caminho.display()),
                    ),
                    vincular_fork_pai: None,
                };
            }
        };

        let conhecido = {
            let guarda = self
                .estado
                .checkpoints
                .lock()
                .unwrap_or_else(PoisonError::into_inner);
            guarda.obter(sessao_id).cloned()
        };

        let meta_sessao: Option<InfoSessaoJson> =
            self.estado.localizador.ler_sessao_json(sessao_id);
        let host = conhecido
            .as_ref()
            .map(|c| c.host_session_id.clone())
            .filter(|s| !s.trim().is_empty())
            .or_else(|| {
                meta_sessao
                    .as_ref()
                    .and_then(|m| m.host_session_id.clone())
                    .filter(|s| !s.trim().is_empty())
            })
            .unwrap_or_else(|| format!("local_{sessao_id}"));
        let ids_adocao = montar_ids_adocao(&host, sessao_id);
        let parado = arquivo_parado(carimbo.mtime, self.estado.cfg.tempo_turno_parado);

        // (b) Checkpoints e verificação de nota removida / inalterada
        if let Some(res_early) = self.checar_checkpoint_inicial(
            sessao_id,
            conhecido.as_ref(),
            &ids_adocao,
            VerificacaoInicial {
                tamanho: carimbo.tamanho,
                mtime_ms: carimbo.mtime_ms as f64,
                parado,
                op,
            },
        ) {
            return AcaoSync::Concluido {
                resultado: res_early,
                vincular_fork_pai: None,
            };
        }

        // (c) Lê e analisa o transcript inteiro
        let bytes = match fs::read(caminho) {
            Ok(b) => b,
            Err(err) => {
                return AcaoSync::Concluido {
                    resultado: erro_resultado(
                        sessao_id,
                        &format!("Falha ao ler transcript {}: {err}", caminho.display()),
                    ),
                    vincular_fork_pai: None,
                };
            }
        };
        let bruto = String::from_utf8_lossy(&bytes);
        let texto_limpo = bruto.strip_prefix('\u{feff}').unwrap_or(&bruto);
        let (estado, imagens_por_turno) = analisar_texto_completo(
            texto_limpo,
            &OpcoesTranscript {
                incluir_sidechain: false,
            },
        );

        // (d) Sessão não interativa (claude -p / SDK) é ignorada sem nota
        if eh_nao_interativa(&estado, meta_sessao.as_ref()) {
            self.gravar_cp_ignorada(
                sessao_id,
                conhecido.as_ref(),
                DadosIgnorada {
                    host: &host,
                    caminho,
                    tamanho: carimbo.tamanho,
                    mtime_ms: carimbo.mtime_ms as f64,
                    motivo: "nao_interativa",
                },
            );
            return AcaoSync::Concluido {
                resultado: ResultadoSync {
                    sessao: sessao_id.to_string(),
                    status: StatusSync::Ignorada,
                    entradas_adicionadas: 0,
                    nota: None,
                    detalhe: Some("nao_interativa".to_string()),
                },
                vincular_fork_pai: None,
            };
        }

        // (e) CWD fora das pastas acompanhadas
        let cwd = estado
            .cwd
            .as_deref()
            .or_else(|| meta_sessao.as_ref().and_then(|m| m.cwd.as_deref()))
            .unwrap_or("");
        let decisao = self.estado.rastreador.resolver_cwd(cwd);
        if !decisao.deve_rastrear() {
            self.gravar_cp_ignorada(
                sessao_id,
                conhecido.as_ref(),
                DadosIgnorada {
                    host: &host,
                    caminho,
                    tamanho: carimbo.tamanho,
                    mtime_ms: carimbo.mtime_ms as f64,
                    motivo: "fora_das_pastas",
                },
            );
            return AcaoSync::Concluido {
                resultado: ResultadoSync {
                    sessao: sessao_id.to_string(),
                    status: StatusSync::Ignorada,
                    entradas_adicionadas: 0,
                    nota: None,
                    detalhe: Some("fora_das_pastas".to_string()),
                },
                vincular_fork_pai: None,
            };
        }

        // Resolução de fork (antes de montar turnos/notas)
        let pai_fork = pai_do_fork(&estado.ids_sessao, sessao_id);
        let nota_ja_conhecida = conhecido
            .as_ref()
            .and_then(|c| c.nota_log.as_ref())
            .filter(|rel| self.estado.cfg.saida.join(rel).is_file())
            .cloned();

        let info_fork = if let Some(pai_id) = pai_fork {
            let nota_subnota_existente = nota_ja_conhecida
                .as_ref()
                .is_some_and(|rel| eh_caminho_forks(rel));
            if nota_subnota_existente {
                // Subnota já criada pelo app: continua filtrando apenas os turnos do fork.
                let raiz = self.encontrar_nota_raiz_fork(&pai_id, sessao_id);
                Some(InfoFork {
                    pai_id: pai_id.clone(),
                    subnota: raiz.map(|(pai_rel, raiz_rel)| DestinoSubnotaFork {
                        nota_pai_rel: pai_rel,
                        nota_raiz_rel: raiz_rel,
                    }),
                })
            } else if nota_ja_conhecida.is_some() {
                // Nota antiga de fork já no checkpoint (criada pelo plugin): mantém todos os turnos no mesmo arquivo.
                None
            } else {
                // Sem nota_log no checkpoint: verifica se precisa sincronizar o pai primeiro.
                let precisa_sync_pai = {
                    let guarda = self
                        .estado
                        .checkpoints
                        .lock()
                        .unwrap_or_else(PoisonError::into_inner);
                    match guarda.obter(&pai_id) {
                        None => true,
                        Some(cp_pai) => {
                            cp_pai.ignorada != Some(true)
                                && cp_pai.apagada_pelo_usuario != Some(true)
                                && !cp_pai
                                    .nota_log
                                    .as_ref()
                                    .is_some_and(|rel| self.estado.cfg.saida.join(rel).is_file())
                        }
                    }
                };
                if precisa_sync_pai && !visitados.contains(&pai_id) {
                    return AcaoSync::SincronizarPaiPrimeiro(pai_id);
                }

                let destino_pai = self.encontrar_nota_raiz_fork(&pai_id, sessao_id);
                Some(InfoFork {
                    pai_id,
                    subnota: destino_pai.map(|(pai_rel, raiz_rel)| DestinoSubnotaFork {
                        nota_pai_rel: pai_rel,
                        nota_raiz_rel: raiz_rel,
                    }),
                })
            }
        } else {
            None
        };

        let nome_sessao_bruto = match meta_sessao.as_ref() {
            Some(m) if m.nome_origem.as_deref() == Some("user") => {
                m.nome.clone().unwrap_or_default()
            }
            _ => estado.titulo_customizado.clone().unwrap_or_default(),
        };

        let RetornoPipeline {
            resultado,
            vincular_fork_pai,
            subagentes_nota_pai,
        } = self.executar_pipeline_nota(
            DadosNotaComum {
                agente: Agente::Claude,
                chave_cp: sessao_id,
                sessao_prop: host,
                ids_adocao,
                turnos_brutos: estado.turnos,
                imagens_por_turno,
                nome_sessao_bruto,
                titulo_auto_fallback: estado.titulo_customizado,
                caminho_fonte: caminho,
                tamanho: carimbo.tamanho,
                mtime_ms: carimbo.mtime_ms as f64,
                parado,
                fork: info_fork,
            },
            conhecido.as_ref(),
            decisao.projeto().map(str::to_string),
            op,
        );

        if let Some((nota_pai_rel, projeto_pai)) = subagentes_nota_pai {
            let pastas_busca = self.pastas_busca_logs(Some(&nota_pai_rel));
            let redator = self.redator();
            let ctx = ContextoSubagentes {
                saida: &self.estado.cfg.saida,
                sessao_id,
                caminho_transcript_pai: caminho,
                nota_pai_rel: &nota_pai_rel,
                projeto: projeto_pai.as_deref(),
                localizador: &self.estado.localizador,
                checkpoints: &self.estado.checkpoints,
                deslocamento_min: self.estado.cfg.deslocamento_min,
                pastas_busca: &pastas_busca,
                redator: redator.as_ref(),
            };
            sincronizar_subagentes(&ctx);
        }

        AcaoSync::Concluido {
            resultado,
            vincular_fork_pai,
        }
    }

    fn checar_checkpoint_inicial(
        &self,
        chave_cp: &str,
        conhecido: Option<&Checkpoint>,
        ids_adocao: &[String],
        verif: VerificacaoInicial,
    ) -> Option<ResultadoSync> {
        let cp = conhecido?;

        if cp.ignorada == Some(true) || cp.apagada_pelo_usuario == Some(true) {
            return Some(ResultadoSync {
                sessao: chave_cp.to_string(),
                status: StatusSync::Ignorada,
                entradas_adicionadas: 0,
                nota: None,
                detalhe: cp.motivo_ignorada.clone(),
            });
        }

        // Verifica se a nota registrada no checkpoint ainda existe no diretório de saída.
        let mut nota_atual = cp.nota_log.clone();
        if let Some(ref rel) = nota_atual {
            if !self.estado.cfg.saida.join(rel).is_file() {
                let pastas = self.pastas_busca_logs(Some(rel));
                if let Some(achada) =
                    adocao::procurar_por_sessao(&self.estado.cfg.saida, &pastas, ids_adocao)
                {
                    if let Some(nova_rel) =
                        caminho_relativo_com_barra(&self.estado.cfg.saida, &achada)
                    {
                        nota_atual = Some(nova_rel.clone());
                        if self.estado.cfg.modo == ModoLogs::Ativo {
                            let mut atualizado = cp.clone();
                            atualizado.nota_log = Some(nova_rel);
                            let mut guarda = self
                                .estado
                                .checkpoints
                                .lock()
                                .unwrap_or_else(PoisonError::into_inner);
                            guarda.definir(chave_cp, atualizado);
                        }
                    }
                } else if self.estado.cfg.modo == ModoLogs::Ativo {
                    let mut apagada = cp.clone();
                    apagada.nota_log = None;
                    apagada.ignorada = Some(true);
                    apagada.apagada_pelo_usuario = Some(true);
                    let mut guarda = self
                        .estado
                        .checkpoints
                        .lock()
                        .unwrap_or_else(PoisonError::into_inner);
                    guarda.definir(chave_cp, apagada);
                    return Some(ResultadoSync {
                        sessao: chave_cp.to_string(),
                        status: StatusSync::Ignorada,
                        entradas_adicionadas: 0,
                        nota: None,
                        detalhe: Some("nota apagada pelo usuário".to_string()),
                    });
                }
            }
        }

        let pendente_pronto = cp.tem_turno_pendente == Some(true) && verif.parado;
        if !verif.op.forcar
            && !verif.op.descarregar
            && !pendente_pronto
            && cp.mesmo_tamanho_e_mtime(verif.tamanho, verif.mtime_ms)
        {
            return Some(ResultadoSync {
                sessao: chave_cp.to_string(),
                status: StatusSync::SemMudanca,
                entradas_adicionadas: 0,
                nota: nota_atual,
                detalhe: None,
            });
        }

        None
    }

    fn executar_pipeline_nota(
        &self,
        dados: DadosNotaComum<'_>,
        conhecido: Option<&Checkpoint>,
        projeto_cwd: Option<String>,
        op: OpcoesSync,
    ) -> RetornoPipeline {
        let eh_subnota_fork = dados.fork.as_ref().is_some_and(|f| f.subnota.is_some());

        // Filtra turnos e imagens do fork em lockstep quando ele vira subnota própria em Forks/.
        let mut imagens_iter = dados.imagens_por_turno.into_iter();
        let (turnos_base, imagens_base): (Vec<Turno>, Vec<Vec<ImagemExtraida>>) = if eh_subnota_fork
        {
            let mut ts = Vec::new();
            let mut imgs = Vec::new();
            for t in dados.turnos_brutos {
                let im = imagens_iter.next().unwrap_or_default();
                if t.id_sessao.as_deref() == Some(dados.chave_cp) {
                    ts.push(t);
                    imgs.push(im);
                }
            }
            (ts, imgs)
        } else {
            let ts = dados.turnos_brutos;
            let imgs = ts
                .iter()
                .map(|_| imagens_iter.next().unwrap_or_default())
                .collect();
            (ts, imgs)
        };

        // (f) Último turno incompleto só entra com descarregar ou se parado > tempo_turno_parado
        let tem_turno_pendente =
            turnos_base.last().is_some_and(|t| !t.completo) && !(op.descarregar || dados.parado);
        let mut turnos = Vec::new();
        let mut imagens_turnos = Vec::new();
        for (t, im) in turnos_base.into_iter().zip(imagens_base) {
            if t.completo || op.descarregar || dados.parado {
                turnos.push(t);
                imagens_turnos.push(im);
            }
        }

        let mut projeto_nome = conhecido
            .and_then(|c| c.projeto.clone())
            .filter(|s| !s.trim().is_empty())
            .or_else(|| projeto_cwd.clone());
        let projeto_resolvido = projeto_nome
            .as_deref()
            .and_then(|n| self.estado.rastreador.por_nome(n));
        if let Some(ref p) = projeto_resolvido {
            projeto_nome = Some(p.nome.clone());
        }

        // (i) Localiza nota existente no checkpoint ou adota pela propriedade `sessao:` em saida
        let mut nota_existente = conhecido
            .and_then(|c| c.nota_log.as_ref())
            .filter(|rel| self.estado.cfg.saida.join(rel).is_file())
            .cloned();
        if nota_existente.is_none() {
            let pasta_raiz_fork_hint = dados
                .fork
                .as_ref()
                .and_then(|f| f.subnota.as_ref())
                .map(|s| s.nota_raiz_rel.as_str());
            let pastas = self.pastas_busca_logs(pasta_raiz_fork_hint);
            if let Some(achada) =
                adocao::procurar_por_sessao(&self.estado.cfg.saida, &pastas, &dados.ids_adocao)
            {
                nota_existente = caminho_relativo_com_barra(&self.estado.cfg.saida, &achada);
            }
        }

        let caminho_fonte_str = normalizar_barra_str(dados.caminho_fonte);
        let fork_registrado = dados
            .fork
            .as_ref()
            .map(|f| f.pai_id.clone())
            .or_else(|| conhecido.and_then(|c| c.fork_registrado.clone()));

        if turnos.is_empty() {
            let mut cp = self.construir_checkpoint_base(
                dados.chave_cp,
                conhecido,
                &dados.sessao_prop,
                &caminho_fonte_str,
                dados.tamanho,
                dados.mtime_ms,
                nota_existente.clone(),
                projeto_nome,
                tem_turno_pendente,
                fork_registrado,
            );
            if nota_existente.is_none() {
                cp.titulo_pendente = conhecido.and_then(|c| c.titulo_pendente.clone());
                cp.branches_pendentes =
                    conhecido.map_or_else(Vec::new, |c| c.branches_pendentes.clone());
            }
            if self.estado.cfg.modo == ModoLogs::Observar {
                cp.offset = 0;
                cp.mtime_ms = 0.0;
            }
            {
                let mut guarda = self
                    .estado
                    .checkpoints
                    .lock()
                    .unwrap_or_else(PoisonError::into_inner);
                guarda.definir(dados.chave_cp, cp);
            }
            return RetornoPipeline::apenas(ResultadoSync {
                sessao: dados.chave_cp.to_string(),
                status: StatusSync::Pendente,
                entradas_adicionadas: 0,
                nota: nota_existente,
                detalhe: None,
            });
        }

        let projetos_todos = self.estado.rastreador.listar();
        let prefixos_jira = PrefixosJira::carregar(&self.estado.cfg.cofre);

        let redator = self.redator();
        if let Some(nota_rel) = nota_existente {
            // Caminho de atualização de nota existente
            let contexto_entrada = if !dados.nome_sessao_bruto.trim().is_empty() {
                normalizar_nome_sessao(&redigir_com_redator(
                    &dados.nome_sessao_bruto,
                    redator.as_ref(),
                ))
            } else {
                String::new()
            };
            let (entradas, gravacoes_todas) = self.montar_entradas_com_imagens(
                dados.chave_cp,
                &turnos,
                &imagens_turnos,
                &contexto_entrada,
            );

            let caminho_abs = self.estado.cfg.saida.join(&nota_rel);

            if self.estado.cfg.modo == ModoLogs::Observar {
                let Ok(bruto) = fs::read_to_string(&caminho_abs) else {
                    return RetornoPipeline::apenas(erro_resultado(
                        dados.chave_cp,
                        &format!("Não foi possível ler {}", caminho_abs.display()),
                    ));
                };
                let sem_bom = bruto.strip_prefix('\u{feff}').unwrap_or(&bruto);
                let (_, seriam_adicionadas) = acrescentar_entradas(sem_bom, &entradas);
                let mut cp = self.construir_checkpoint_base(
                    dados.chave_cp,
                    conhecido,
                    &dados.sessao_prop,
                    &caminho_fonte_str,
                    0,
                    0.0,
                    Some(nota_rel.clone()),
                    projeto_nome,
                    tem_turno_pendente,
                    fork_registrado,
                );
                cp.offset = 0;
                cp.mtime_ms = 0.0;
                let mut guarda = self
                    .estado
                    .checkpoints
                    .lock()
                    .unwrap_or_else(PoisonError::into_inner);
                guarda.definir(dados.chave_cp, cp);
                return RetornoPipeline::apenas(ResultadoSync {
                    sessao: dados.chave_cp.to_string(),
                    status: StatusSync::Observada,
                    entradas_adicionadas: seriam_adicionadas,
                    nota: Some(nota_rel),
                    detalhe: None,
                });
            }

            let ((adicionadas, pendentes_gravacao), gravou) =
                match atualizar_nota_atomico(&caminho_abs, |conteudo| {
                    let (novo, qtd) = acrescentar_entradas(conteudo, &entradas);
                    let pendentes = if qtd > 0 {
                        gravacoes_todas
                            .iter()
                            .filter(|g| {
                                let embed = format!("![[{}]]", g.caminho_relativo);
                                novo.contains(&embed) && !conteudo.contains(&embed)
                            })
                            .cloned()
                            .collect()
                    } else {
                        Vec::new()
                    };
                    (novo, (qtd, pendentes))
                }) {
                    Ok(res) => res,
                    Err(err) => {
                        return RetornoPipeline::apenas(erro_resultado(
                            dados.chave_cp,
                            &format!("Erro ao atualizar nota {}: {err}", caminho_abs.display()),
                        ));
                    }
                };
            if gravou && !pendentes_gravacao.is_empty() {
                if let Err(err) = gravar_imagens_pendentes(&pendentes_gravacao) {
                    return RetornoPipeline::apenas(erro_resultado(
                        dados.chave_cp,
                        &format!("Erro ao gravar imagens de {nota_rel}: {err}"),
                    ));
                }
            }

            if adicionadas > 0 {
                let textos_refs: Vec<&str> = turnos
                    .iter()
                    .flat_map(|t| {
                        std::iter::once(t.texto_usuario.as_str())
                            .chain(t.textos_assistente.iter().map(String::as_str))
                    })
                    .collect();
                let entidades = extrair_entidades(&textos_refs, &prefixos_jira, &projetos_todos);
                if !entidades.tickets.is_empty()
                    || !entidades.prs.is_empty()
                    || !entidades.projetos.is_empty()
                {
                    if let Err(err) = atualizar_nota_atomico(&caminho_abs, |conteudo| {
                        (
                            mesclar_entidades(
                                conteudo,
                                &entidades.tickets,
                                &entidades.prs,
                                &entidades.projetos,
                            ),
                            (),
                        )
                    }) {
                        return RetornoPipeline::apenas(erro_resultado(
                            dados.chave_cp,
                            &format!("Erro ao mesclar entidades em {nota_rel}: {err}"),
                        ));
                    }
                }
            }

            // (k) Liga projeto pelo primeiro turno de usuário caso ainda não tenha projeto nem cwd de clone
            if projeto_nome.is_none() && projeto_cwd.is_none() {
                if let Some(proj) = self.primeiro_projeto_no_texto(&turnos) {
                    projeto_nome = Some(proj.nome.clone());
                    let incluir_up = !eh_caminho_forks(&nota_rel);
                    let _ = atualizar_nota_atomico(&caminho_abs, |conteudo| {
                        (
                            vincular_projeto_no_frontmatter(conteudo, &proj.nome, incluir_up),
                            (),
                        )
                    });
                }
            }

            // (l) Atualiza checkpoint
            let hash_ultimo = entradas.last().map_or_default(EntradaNota::cabecalho);
            let ultimo_utc = turnos
                .last()
                .map(|t| t.inicio.to_rfc3339_opts(SecondsFormat::Millis, true));
            let mut cp = self.construir_checkpoint_base(
                dados.chave_cp,
                conhecido,
                &dados.sessao_prop,
                &caminho_fonte_str,
                dados.tamanho,
                dados.mtime_ms,
                Some(nota_rel.clone()),
                projeto_nome.clone(),
                tem_turno_pendente,
                fork_registrado,
            );
            cp.hash_ultimo_registro = hash_ultimo;
            cp.ultimo_registro_utc = ultimo_utc;
            cp.apagada_pelo_usuario = None;
            cp.ignorada = Some(false);
            {
                let mut guarda = self
                    .estado
                    .checkpoints
                    .lock()
                    .unwrap_or_else(PoisonError::into_inner);
                guarda.definir(dados.chave_cp, cp);
            }

            let status = if adicionadas > 0 {
                StatusSync::Atualizada
            } else if tem_turno_pendente {
                StatusSync::Pendente
            } else {
                StatusSync::SemMudanca
            };

            let subagentes = if dados.agente == Agente::Claude && !eh_subnota_fork {
                Some((nota_rel.clone(), projeto_nome))
            } else {
                None
            };

            return RetornoPipeline {
                resultado: ResultadoSync {
                    sessao: dados.chave_cp.to_string(),
                    status,
                    entradas_adicionadas: adicionadas,
                    nota: Some(nota_rel),
                    detalhe: None,
                },
                vincular_fork_pai: None,
                subagentes_nota_pai: subagentes,
            };
        }

        // Caminho de criação de nova nota
        // (g) Título da nota: titulo_pendente -> nome_sessao (sessions com nameSource user ou customTitle) -> gerado do 1º turno
        let escolhido = conhecido
            .and_then(|c| c.titulo_pendente.as_deref())
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(str::to_string)
            .or_else(|| {
                let s = dados.nome_sessao_bruto.trim();
                if s.is_empty() {
                    None
                } else {
                    Some(s.to_string())
                }
            });

        let titulo_base_bruto = escolhido.unwrap_or_else(|| {
            let fallback_custom = dados.titulo_auto_fallback.as_deref().unwrap_or("");
            gerar_titulo_entrada_com_redator(
                &DadosTurnoTitulo::from(&turnos[0]),
                fallback_custom,
                redator.as_ref(),
            )
        });
        let titulo_limpo =
            normalizar_nome_sessao(&redigir_com_redator(&titulo_base_bruto, redator.as_ref()));
        let titulo_base = if titulo_limpo.trim().is_empty() {
            "Sessão sem título".to_string()
        } else {
            titulo_limpo
        };

        // (h) Pasta de destino
        let (pasta_destino, titulo_nota, nome_para_entradas) =
            if let Some(DestinoSubnotaFork {
                ref nota_raiz_rel, ..
            }) = dados.fork.as_ref().and_then(|f| f.subnota.as_ref())
            {
                let pasta_raiz = pasta_sem_forks_final(nota_raiz_rel);
                let pasta_forks = if pasta_raiz.is_empty() {
                    "Forks".to_string()
                } else {
                    format!("{pasta_raiz}/Forks")
                };
                (
                    pasta_forks,
                    format!("Fork - {titulo_base}"),
                    titulo_base.clone(),
                )
            } else {
                let pasta = match projeto_resolvido {
                    Some(ref proj) => {
                        if proj.pasta.is_empty() {
                            self.estado.cfg.config.pasta_logs_projeto.clone()
                        } else {
                            format!(
                                "{}/{}",
                                proj.pasta, self.estado.cfg.config.pasta_logs_projeto
                            )
                        }
                    }
                    None => descobrir_pasta_memoria(&self.estado.cfg.cofre),
                };
                (pasta, titulo_base.clone(), titulo_base.clone())
            };

        let primeiro_instante = turnos[0].inicio;
        let nome_arq = nome_arquivo(
            primeiro_instante,
            &titulo_nota,
            self.estado.cfg.deslocamento_min,
        );
        let pasta_abs = if pasta_destino.is_empty() {
            self.estado.cfg.saida.clone()
        } else {
            self.estado.cfg.saida.join(&pasta_destino)
        };
        let caminho_alvo = caminho_unico(&pasta_abs, &nome_arq, dados.chave_cp, &|p| p.exists());
        let nota_alvo_rel = caminho_relativo_com_barra(&self.estado.cfg.saida, &caminho_alvo)
            .unwrap_or_else(|| {
                if pasta_destino.is_empty() {
                    nome_arq.clone()
                } else {
                    format!("{pasta_destino}/{nome_arq}")
                }
            });

        if self.estado.cfg.modo == ModoLogs::Observar {
            let mut cp = self.construir_checkpoint_base(
                dados.chave_cp,
                conhecido,
                &dados.sessao_prop,
                &caminho_fonte_str,
                0,
                0.0,
                None,
                projeto_nome,
                tem_turno_pendente,
                fork_registrado,
            );
            cp.offset = 0;
            cp.mtime_ms = 0.0;
            let mut guarda = self
                .estado
                .checkpoints
                .lock()
                .unwrap_or_else(PoisonError::into_inner);
            guarda.definir(dados.chave_cp, cp);
            return RetornoPipeline::apenas(ResultadoSync {
                sessao: dados.chave_cp.to_string(),
                status: StatusSync::Observada,
                entradas_adicionadas: turnos.len(),
                nota: None,
                detalhe: Some(format!("criaria {nota_alvo_rel}")),
            });
        }

        let (entradas, gravacoes_todas) = self.montar_entradas_com_imagens(
            dados.chave_cp,
            &turnos,
            &imagens_turnos,
            &nome_para_entradas,
        );

        let textos_refs: Vec<&str> = turnos
            .iter()
            .flat_map(|t| {
                std::iter::once(t.texto_usuario.as_str())
                    .chain(t.textos_assistente.iter().map(String::as_str))
            })
            .collect();
        let entidades = extrair_entidades(&textos_refs, &prefixos_jira, &projetos_todos);

        let mut tags_extras = Vec::new();
        let mut props_extras = Vec::new();
        let up = match dados.fork.as_ref() {
            Some(InfoFork {
                pai_id,
                subnota: Some(dest),
            }) => {
                tags_extras.push("fork".to_string());
                let pai_nome = nome_nota_sem_ext(&dest.nota_pai_rel);
                props_extras.push(("sessao_pai".to_string(), pai_id.clone()));
                props_extras.push(("fork_de".to_string(), format!("[[{pai_nome}]]")));
                vec![pai_nome]
            }
            Some(InfoFork {
                pai_id,
                subnota: None,
            }) => {
                tags_extras.push("fork".to_string());
                props_extras.push(("sessao_pai".to_string(), pai_id.clone()));
                montar_up_padrao(projeto_nome.as_deref())
            }
            None => montar_up_padrao(projeto_nome.as_deref()),
        };

        let branches = conhecido.map_or_else(Vec::new, |c| c.branches_pendentes.clone());
        let cab = CabecalhoNota {
            agente: dados.agente,
            tags_extras,
            up,
            sessao: dados.sessao_prop.clone(),
            props_extras,
            jsonl: Some(nome_base(&caminho_fonte_str)),
            jsonl_caminho: Some(caminho_fonte_str.clone()),
            projeto: projeto_nome.clone(),
            branches,
            tickets: entidades.tickets,
            prs: entidades.prs,
            projetos_citados: entidades.projetos,
            subagentes: Vec::new(),
            forks: Vec::new(),
        };
        if let Err(err) = gravar_imagens_pendentes(&gravacoes_todas) {
            return RetornoPipeline::apenas(erro_resultado(
                dados.chave_cp,
                &format!("Erro ao gravar imagens da nota {nota_alvo_rel}: {err}"),
            ));
        }
        let conteudo =
            montar_nota_com_redator(&titulo_nota, &cab, &[], &entradas, redator.as_ref());
        if let Err(err) = gravar_nota_nova(&caminho_alvo, &conteudo) {
            return RetornoPipeline::apenas(erro_resultado(
                dados.chave_cp,
                &format!("Erro ao criar nota {}: {err}", caminho_alvo.display()),
            ));
        }

        adocao::registrar(&self.estado.cfg.saida, &dados.sessao_prop, &caminho_alvo);
        adocao::registrar(&self.estado.cfg.saida, dados.chave_cp, &caminho_alvo);

        // (k) Liga o projeto pelo texto após criação, caso ainda sem projeto e sem cwd de clone
        if projeto_nome.is_none() && projeto_cwd.is_none() {
            if let Some(proj) = self.primeiro_projeto_no_texto(&turnos) {
                projeto_nome = Some(proj.nome.clone());
                let incluir_up = !eh_subnota_fork;
                let _ = atualizar_nota_atomico(&caminho_alvo, |texto| {
                    (
                        vincular_projeto_no_frontmatter(texto, &proj.nome, incluir_up),
                        (),
                    )
                });
            }
        }

        // (l) Atualiza checkpoint
        let hash_ultimo = entradas.last().map_or_default(EntradaNota::cabecalho);
        let ultimo_utc = turnos
            .last()
            .map(|t| t.inicio.to_rfc3339_opts(SecondsFormat::Millis, true));
        let mut cp = self.construir_checkpoint_base(
            dados.chave_cp,
            conhecido,
            &dados.sessao_prop,
            &caminho_fonte_str,
            dados.tamanho,
            dados.mtime_ms,
            Some(nota_alvo_rel.clone()),
            projeto_nome.clone(),
            tem_turno_pendente,
            fork_registrado,
        );
        cp.hash_ultimo_registro = hash_ultimo;
        cp.ultimo_registro_utc = ultimo_utc;
        cp.apagada_pelo_usuario = None;
        cp.ignorada = Some(false);
        cp.titulo_pendente = None;
        cp.branches_pendentes.clear();
        cp.jsonl_registrado = Some(caminho_fonte_str);
        {
            let mut guarda = self
                .estado
                .checkpoints
                .lock()
                .unwrap_or_else(PoisonError::into_inner);
            guarda.definir(dados.chave_cp, cp);
        }

        let vincular_fork_pai = dados.fork.and_then(|f| {
            f.subnota.map(|dest| {
                (
                    f.pai_id,
                    dest.nota_pai_rel,
                    nome_nota_sem_ext(&nota_alvo_rel),
                )
            })
        });

        let subagentes = if dados.agente == Agente::Claude && !eh_subnota_fork {
            Some((nota_alvo_rel.clone(), projeto_nome))
        } else {
            None
        };

        RetornoPipeline {
            resultado: ResultadoSync {
                sessao: dados.chave_cp.to_string(),
                status: StatusSync::Criada,
                entradas_adicionadas: entradas.len(),
                nota: Some(nota_alvo_rel),
                detalhe: None,
            },
            vincular_fork_pai,
            subagentes_nota_pai: subagentes,
        }
    }

    fn encontrar_nota_raiz_fork(&self, pai_id: &str, proprio_id: &str) -> Option<(String, String)> {
        let guarda = self
            .estado
            .checkpoints
            .lock()
            .unwrap_or_else(PoisonError::into_inner);

        let cp_pai = guarda.obter(pai_id)?;
        if cp_pai.ignorada == Some(true) || cp_pai.apagada_pelo_usuario == Some(true) {
            return None;
        }
        let nota_pai_rel = cp_pai.nota_log.clone()?;
        if !self.estado.cfg.saida.join(&nota_pai_rel).is_file() {
            return None;
        }

        let mut cursor_id = pai_id.to_string();
        let mut nota_raiz_rel = nota_pai_rel.clone();
        let mut visitados = HashSet::new();
        visitados.insert(proprio_id.to_string());
        visitados.insert(cursor_id.clone());

        loop {
            let pai_acima = guarda
                .obter(&cursor_id)
                .and_then(|c| c.fork_registrado.clone())
                .or_else(|| {
                    ler_sessao_pai_frontmatter(&self.estado.cfg.saida.join(&nota_raiz_rel))
                });

            let Some(prox_id) = pai_acima else {
                break;
            };
            if !visitados.insert(prox_id.clone()) {
                // Laço na cadeia de forks: encerra com a raiz encontrada até aqui.
                break;
            }
            let Some(cp_acima) = guarda.obter(&prox_id) else {
                break;
            };
            if cp_acima.ignorada == Some(true) || cp_acima.apagada_pelo_usuario == Some(true) {
                break;
            }
            let Some(ref nota_acima) = cp_acima.nota_log else {
                break;
            };
            if !self.estado.cfg.saida.join(nota_acima).is_file() {
                break;
            }
            nota_raiz_rel = nota_acima.clone();
            cursor_id = prox_id;
        }

        Some((nota_pai_rel, nota_raiz_rel))
    }

    fn montar_entradas_com_imagens(
        &self,
        id_sessao: &str,
        turnos: &[Turno],
        imagens_por_turno: &[Vec<ImagemExtraida>],
        contexto_titulo: &str,
    ) -> (Vec<EntradaNota>, Vec<GravacaoImagem>) {
        let mut caminhos_planejados = HashSet::new();
        let mut entradas = Vec::with_capacity(turnos.len());
        let mut gravacoes = Vec::new();

        let redator = self.redator();
        for (idx, turno) in turnos.iter().enumerate() {
            let imgs = imagens_por_turno.get(idx).map(Vec::as_slice).unwrap_or(&[]);
            let (refs, gravs) = preparar_imagens_turno(
                &self.estado.cfg.saida,
                id_sessao,
                imgs,
                &mut caminhos_planejados,
            );
            gravacoes.extend(gravs);
            entradas.push(montar_entrada_com_imagens(
                turno,
                contexto_titulo,
                self.estado.cfg.deslocamento_min,
                &refs,
                redator.as_ref(),
            ));
        }

        (entradas, gravacoes)
    }

    fn primeiro_projeto_no_texto(&self, turnos: &[Turno]) -> Option<Projeto> {
        for turno in turnos {
            if let Some(proj) = self.estado.rastreador.casar_no_texto(&turno.texto_usuario) {
                return Some(proj);
            }
        }
        None
    }

    fn gravar_cp_ignorada(
        &self,
        chave: &str,
        conhecido: Option<&Checkpoint>,
        dados: DadosIgnorada<'_>,
    ) {
        let mut cp = self.construir_checkpoint_base(
            chave,
            conhecido,
            dados.host,
            &normalizar_barra_str(dados.caminho),
            dados.tamanho,
            dados.mtime_ms,
            None,
            conhecido.and_then(|c| c.projeto.clone()),
            false,
            conhecido.and_then(|c| c.fork_registrado.clone()),
        );
        cp.ignorada = Some(true);
        cp.motivo_ignorada = Some(dados.motivo.to_string());
        let mut guarda = self
            .estado
            .checkpoints
            .lock()
            .unwrap_or_else(PoisonError::into_inner);
        guarda.definir(chave, cp);
    }

    #[allow(clippy::too_many_arguments)]
    fn construir_checkpoint_base(
        &self,
        chave: &str,
        conhecido: Option<&Checkpoint>,
        host: &str,
        caminho_fonte: &str,
        tamanho: u64,
        mtime_ms: f64,
        nota_log: Option<String>,
        projeto: Option<String>,
        tem_turno_pendente: bool,
        fork_registrado: Option<String>,
    ) -> Checkpoint {
        Checkpoint {
            sessao: chave.to_string(),
            host_session_id: host.to_string(),
            caminho_transcript: caminho_fonte.to_string(),
            offset: tamanho,
            mtime_ms,
            hash_ultimo_registro: conhecido
                .map(|c| c.hash_ultimo_registro.clone())
                .unwrap_or_default(),
            ultimo_registro_utc: conhecido.and_then(|c| c.ultimo_registro_utc.clone()),
            tem_turno_pendente: Some(tem_turno_pendente),
            nota_log,
            projeto,
            ignorada: conhecido.and_then(|c| c.ignorada),
            apagada_pelo_usuario: conhecido.and_then(|c| c.apagada_pelo_usuario),
            titulo_pendente: conhecido.and_then(|c| c.titulo_pendente.clone()),
            branches_pendentes: conhecido
                .map(|c| c.branches_pendentes.clone())
                .unwrap_or_default(),
            jsonl_registrado: conhecido.and_then(|c| c.jsonl_registrado.clone()),
            fork_registrado,
            motivo_ignorada: conhecido.and_then(|c| c.motivo_ignorada.clone()),
            extras: conhecido.map_or_else(BTreeMap::new, |c| c.extras.clone()),
        }
    }

    fn pastas_busca_logs(&self, nota_extra: Option<&str>) -> Vec<PathBuf> {
        let mut pastas = Vec::new();
        let mut vistas = HashSet::new();

        let pasta_mem = descobrir_pasta_memoria(&self.estado.cfg.cofre);
        if vistas.insert(pasta_mem.clone()) {
            pastas.push(PathBuf::from(pasta_mem));
        }

        for proj in self.estado.rastreador.listar() {
            let p = if proj.pasta.is_empty() {
                self.estado.cfg.config.pasta_logs_projeto.clone()
            } else {
                format!(
                    "{}/{}",
                    proj.pasta, self.estado.cfg.config.pasta_logs_projeto
                )
            };
            if vistas.insert(p.clone()) {
                pastas.push(PathBuf::from(p));
            }
        }

        if let Some(rel) = nota_extra {
            if let Some((dir, _)) = rel.rsplit_once('/') {
                if !dir.is_empty() && vistas.insert(dir.to_string()) {
                    pastas.push(PathBuf::from(dir));
                }
            }
        }

        pastas
    }

    fn notificar_observador(&self, resultado: &ResultadoSync, agente: Agente, duracao: Duration) {
        let cb = {
            let guarda = self
                .estado
                .observador
                .lock()
                .unwrap_or_else(PoisonError::into_inner);
            guarda.clone()
        };
        if let Some(callback) = cb {
            let evento = EventoMotor {
                resultado: resultado.clone(),
                agente,
                duracao_ms: u64::try_from(duracao.as_millis()).unwrap_or(u64::MAX),
            };
            callback(&evento);
        }
    }
}

fn erro_resultado(sessao: &str, detalhe: &str) -> ResultadoSync {
    ResultadoSync {
        sessao: sessao.to_string(),
        status: StatusSync::Erro,
        entradas_adicionadas: 0,
        nota: None,
        detalhe: Some(detalhe.to_string()),
    }
}

fn agora_epoch_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| u64::try_from(d.as_millis()).unwrap_or(u64::MAX))
}

fn arquivo_parado(mtime: Option<SystemTime>, limite: Duration) -> bool {
    if limite.is_zero() {
        return true;
    }
    let Some(t) = mtime else {
        return false;
    };
    SystemTime::now()
        .duration_since(t)
        .is_ok_and(|decorrido| decorrido >= limite)
}

fn montar_ids_adocao(host: &str, sessao_id: &str) -> Vec<String> {
    let mut ids = Vec::new();
    for candidato in [
        host.to_string(),
        format!("local_{sessao_id}"),
        sessao_id.to_string(),
    ] {
        if !candidato.trim().is_empty() && !ids.contains(&candidato) {
            ids.push(candidato);
        }
    }
    ids
}

fn normalizar_relativo(caminho: &str) -> String {
    caminho
        .trim()
        .replace('\\', "/")
        .trim_start_matches('/')
        .to_string()
}

fn eh_caminho_forks(caminho_relativo: &str) -> bool {
    let norm = normalizar_relativo(caminho_relativo);
    norm.starts_with("Forks/") || norm.contains("/Forks/")
}

fn pasta_sem_forks_final(caminho_nota: &str) -> String {
    let pasta = match normalizar_relativo(caminho_nota).rsplit_once('/') {
        Some((dir, _)) => dir.to_string(),
        None => String::new(),
    };
    if pasta == "Forks" {
        String::new()
    } else if let Some(sem) = pasta.strip_suffix("/Forks") {
        sem.to_string()
    } else {
        pasta
    }
}

fn descobrir_pasta_memoria(cofre: &Path) -> String {
    let varredura = varrer(cofre);
    let achada = varredura
        .arquivos
        .values()
        .find(|a| a.extensao == "md" && a.nome == NOME_NOTA_MEMORIA);
    match achada {
        Some(arq) => match arq.caminho.rsplit_once('/') {
            Some((dir, _)) => dir.to_string(),
            None => String::new(),
        },
        None => PASTA_LOGS_PADRAO.to_string(),
    }
}

fn montar_up_padrao(projeto: Option<&str>) -> Vec<String> {
    match projeto {
        Some(nome) if !nome.trim().is_empty() => {
            vec![NOME_NOTA_MEMORIA.to_string(), format!("{nome} - Logs")]
        }
        _ => vec![NOME_NOTA_MEMORIA.to_string()],
    }
}

fn vincular_projeto_no_frontmatter(
    texto: &str,
    nome_projeto: &str,
    incluir_up_logs: bool,
) -> String {
    let mut resultado = texto.to_string();
    if incluir_up_logs {
        resultado = adicionar_up_logs(&resultado, nome_projeto);
    }
    let valor_projeto = format!("\"[[{nome_projeto}]]\"");
    definir_propriedade(&resultado, "projeto", &valor_projeto)
}

fn adicionar_up_logs(texto: &str, nome_projeto: &str) -> String {
    let norm = texto.replace("\r\n", "\n");
    let Some(resto) = norm.strip_prefix("---\n") else {
        return texto.to_string();
    };
    let Some(pos_fim) = resto.find("\n---") else {
        return texto.to_string();
    };

    let fm_str = &resto[..pos_fim];
    let corpo = &resto[pos_fim + 1..];
    let mut fm: Vec<String> = fm_str.lines().map(str::to_string).collect();

    let alvo = format!("[[{nome_projeto} - Logs]]");
    let nova_linha = format!("  - \"{alvo}\"");

    let mut idx_up = None;
    for (i, linha) in fm.iter().enumerate() {
        let trim = linha.trim_start();
        if trim == "up:" || trim.starts_with("up:") {
            idx_up = Some(i);
            break;
        }
    }

    match idx_up {
        Some(idx) => {
            let linha_atual = fm[idx].trim_end().to_string();
            if let Some(valor_escalar) = linha_atual.strip_prefix("up:") {
                let valor = valor_escalar.trim();
                if !valor.is_empty() {
                    // Converte propriedade escalar `up: "[[...]]"` para lista YAML preservando o existente.
                    let sem_aspas = valor.trim_matches('"').trim_matches('\'');
                    let existente_linha = format!("  - \"{sem_aspas}\"");
                    fm[idx] = "up:".to_string();
                    fm.insert(idx + 1, existente_linha);
                    if sem_aspas != alvo {
                        fm.insert(idx + 2, nova_linha);
                    }
                    return format!("---\n{}\n{}", fm.join("\n"), corpo);
                }
            }

            let mut existe = false;
            let mut ultimo_idx = idx;
            for (i, linha) in fm.iter().enumerate().skip(idx + 1) {
                if linha.starts_with("  - ") {
                    let item = linha
                        .trim_start_matches("  - ")
                        .trim()
                        .trim_matches('"')
                        .trim_matches('\'');
                    if item == alvo {
                        existe = true;
                        break;
                    }
                    ultimo_idx = i;
                } else {
                    break;
                }
            }
            if !existe {
                fm.insert(ultimo_idx + 1, nova_linha);
            }
        }
        None => {
            fm.push("up:".to_string());
            fm.push(nova_linha);
        }
    }

    format!("---\n{}\n{}", fm.join("\n"), corpo)
}

fn ler_sessao_pai_frontmatter(caminho: &Path) -> Option<String> {
    let texto = fs::read_to_string(caminho).ok()?;
    let norm = texto.strip_prefix('\u{feff}').unwrap_or(&texto);
    let mut linhas = norm.lines();
    if linhas.next()?.trim() != "---" {
        return None;
    }
    for linha in linhas {
        if linha.trim() == "---" {
            break;
        }
        if let Some(resto) = linha.trim_start().strip_prefix("sessao_pai:") {
            let limpo = resto.trim().trim_matches('"').trim_matches('\'').trim();
            if !limpo.is_empty() {
                return Some(limpo.to_string());
            }
        }
    }
    None
}

#[cfg(test)]
mod testes_imagens {
    use super::*;
    use crate::antigravity_sync::sincronizar_antigravity;
    use ai_ecosystem_core::config::{ConfigLogs, ModoLogs};
    use ai_ecosystem_index::exibicao_docx::base64;
    use tempfile::TempDir;

    const PNG_1X1: &[u8] = &[
        0x89, b'P', b'N', b'G', 0x0d, 0x0a, 0x1a, 0x0a, 0x00, 0x00, 0x00, 0x0d, b'I', b'H', b'D',
        b'R', 0x00, 0x00, 0x00, 0x01, 0x00, 0x00, 0x00, 0x01, 0x08, 0x06, 0x00, 0x00, 0x00, 0x1f,
        0x15, 0xc4, 0x89, 0x00, 0x00, 0x00, 0x0a, b'I', b'D', b'A', b'T', 0x78, 0x9c, 0x63, 0x00,
        0x01, 0x00, 0x00, 0x05, 0x00, 0x01, 0x0d, 0x0a, 0x2d, 0xb4, 0x00, 0x00, 0x00, 0x00, b'I',
        b'E', b'N', b'D', 0xae, 0x42, 0x60, 0x82,
    ];

    fn montar_cenario(modo: ModoLogs) -> (TempDir, PathBuf, PathBuf, Motor) {
        let dir = TempDir::new().unwrap();
        let base = dir.path();
        let cofre = base.join("cofre");
        let pasta_claude = base.join("claude");
        fs::create_dir_all(cofre.join("Knowledge/Logs")).unwrap();
        fs::create_dir_all(pasta_claude.join("projects/proj")).unwrap();
        fs::write(
            cofre.join("Knowledge/Logs/Memória Claude.md"),
            "---\ntags:\n  - mapa\n---\n# Memória Claude\n",
        )
        .unwrap();

        let (checkpoints, _) = Checkpoints::carregar(base.join("checkpoints.json"));
        let cfg = ConfigMotor {
            cofre: cofre.clone(),
            saida: cofre.clone(),
            pasta_claude: pasta_claude.clone(),
            modo,
            config: ConfigLogs::default(),
            deslocamento_min: Some(-180),
            tempo_turno_parado: Duration::from_secs(300),
        };
        let rastreador = RastreadorProjetos::novo(cofre.clone(), Vec::new());
        let motor = Motor::novo(cfg, checkpoints, rastreador);
        (dir, cofre, pasta_claude, motor)
    }

    #[test]
    fn cria_e_atualiza_log_claude_com_imagens_deduplicadas() {
        let (_dir, cofre, pasta_claude, motor) = montar_cenario(ModoLogs::Ativo);
        let b64_png = base64(PNG_1X1);
        let jpeg = vec![0xff, 0xd8, 0xff, 0xe0, 0x00, 0x10, b'J', b'F', b'I', b'F'];
        let b64_jpg = base64(&jpeg);

        let caminho = pasta_claude.join("projects/proj/sess-img.jsonl");
        let turno1 = [
            serde_json::json!({
                "type": "user",
                "timestamp": "2026-10-21T15:00:00.000Z",
                "sessionId": "sess-img",
                "cwd": cofre.to_string_lossy(),
                "message": {
                    "role": "user",
                    "content": [
                        { "type": "text", "text": "Analisa este print" },
                        { "type": "image", "source": { "type": "base64", "media_type": "image/png", "data": b64_png } }
                    ]
                }
            }),
            serde_json::json!({
                "type": "assistant",
                "timestamp": "2026-10-21T15:00:05.000Z",
                "message": {
                    "role": "assistant",
                    "stop_reason": "tool_use",
                    "content": [{ "type": "tool_use", "id": "t1", "name": "screenshot", "input": {} }]
                }
            }),
            serde_json::json!({
                "type": "user",
                "timestamp": "2026-10-21T15:00:06.000Z",
                "message": {
                    "role": "user",
                    "content": [{
                        "type": "tool_result",
                        "tool_use_id": "t1",
                        "content": [{ "type": "image", "source": { "type": "base64", "media_type": "image/jpeg", "data": b64_jpg } }]
                    }]
                }
            }),
            serde_json::json!({
                "type": "assistant",
                "timestamp": "2026-10-21T15:00:10.000Z",
                "message": {
                    "role": "assistant",
                    "stop_reason": "end_turn",
                    "content": [{ "type": "text", "text": "Print analisado." }]
                }
            }),
        ]
        .iter()
        .map(|v| format!("{v}\n"))
        .collect::<String>();
        fs::write(&caminho, &turno1).unwrap();

        let res1 = motor.sincronizar_transcript(&caminho, OpcoesSync::default());
        assert_eq!(res1.status, StatusSync::Criada);
        let nota_rel = res1.nota.as_deref().unwrap();
        let md1 = fs::read_to_string(cofre.join(nota_rel)).unwrap();
        assert!(md1.contains("![[Anexos/Logs/sess-img/"));
        assert!(md1.contains(".png]]"));
        assert!(md1.contains(".jpg]]"));

        let pasta_anexos = cofre.join("Anexos/Logs/sess-img");
        let arquivos1: Vec<_> = fs::read_dir(&pasta_anexos)
            .unwrap()
            .filter_map(|e| e.ok())
            .collect();
        assert_eq!(arquivos1.len(), 2);

        // Turno 2 reutiliza o mesmo PNG: não pode duplicar arquivo em disco.
        let turno2 = [
            serde_json::json!({
                "type": "user",
                "timestamp": "2026-10-21T15:05:00.000Z",
                "sessionId": "sess-img",
                "cwd": cofre.to_string_lossy(),
                "message": {
                    "role": "user",
                    "content": [
                        { "type": "text", "text": "Mesmo print de novo" },
                        { "type": "image", "source": { "type": "base64", "media_type": "image/png", "data": b64_png } }
                    ]
                }
            }),
            serde_json::json!({
                "type": "assistant",
                "timestamp": "2026-10-21T15:05:10.000Z",
                "message": {
                    "role": "assistant",
                    "stop_reason": "end_turn",
                    "content": [{ "type": "text", "text": "Confirmado." }]
                }
            }),
        ]
        .iter()
        .map(|v| format!("{v}\n"))
        .collect::<String>();
        fs::write(&caminho, format!("{turno1}{turno2}")).unwrap();

        let res2 = motor.sincronizar_transcript(&caminho, OpcoesSync::default());
        assert_eq!(res2.status, StatusSync::Atualizada);
        let arquivos2: Vec<_> = fs::read_dir(&pasta_anexos)
            .unwrap()
            .filter_map(|e| e.ok())
            .collect();
        assert_eq!(arquivos2.len(), 2);

        let md2 = fs::read_to_string(cofre.join(nota_rel)).unwrap();
        assert_eq!(md2.matches(".png]]").count(), 2);
    }

    #[test]
    fn modo_observar_nao_grava_imagens_nem_nota() {
        let (_dir, cofre, pasta_claude, motor) = montar_cenario(ModoLogs::Observar);
        let b64_png = base64(PNG_1X1);
        let caminho = pasta_claude.join("projects/proj/sess-obs.jsonl");
        let jsonl = format!(
            "{}\n{}\n",
            serde_json::json!({
                "type": "user",
                "timestamp": "2026-10-21T15:00:00.000Z",
                "sessionId": "sess-obs",
                "cwd": cofre.to_string_lossy(),
                "message": {
                    "role": "user",
                    "content": [
                        { "type": "text", "text": "Olha" },
                        { "type": "image", "source": { "type": "base64", "media_type": "image/png", "data": b64_png } }
                    ]
                }
            }),
            serde_json::json!({
                "type": "assistant",
                "timestamp": "2026-10-21T15:00:10.000Z",
                "message": { "role": "assistant", "stop_reason": "end_turn", "content": [{ "type": "text", "text": "Ok" }] }
            }),
        );
        fs::write(&caminho, jsonl).unwrap();

        let res = motor.sincronizar_transcript(&caminho, OpcoesSync::default());
        assert_eq!(res.status, StatusSync::Observada);
        assert!(!cofre.join("Anexos").exists());
    }

    #[test]
    fn antigravity_salva_imagens_de_transcript_e_referencia_na_nota() {
        let (dir, cofre, _pasta_claude, motor) = montar_cenario(ModoLogs::Ativo);
        let home_ag = dir.path().join("usuario/.gemini/antigravity");
        let conv_id = "ag-img-1";
        let dir_brain = home_ag.join("brain").join(conv_id);
        fs::create_dir_all(dir_brain.join(".user_uploaded")).unwrap();
        fs::create_dir_all(dir_brain.join(".system_generated/logs/media")).unwrap();

        let img_u = dir_brain.join(".user_uploaded/print.png");
        let img_a = dir_brain.join(".system_generated/logs/media/step_1_media_0.png");
        fs::write(&img_u, PNG_1X1).unwrap();
        fs::write(&img_a, PNG_1X1).unwrap();

        let tpath = dir_brain.join(".system_generated/logs/transcript_full.jsonl");
        let jsonl = [
            serde_json::json!({
                "type": "USER_INPUT",
                "created_at": "2026-10-21T15:00:00.000Z",
                "content": "<USER_REQUEST>Confere a tela</USER_REQUEST>",
                "media": [{ "mime_type": "image/png", "uri": img_u.to_str().unwrap() }]
            }),
            serde_json::json!({
                "type": "GENERIC",
                "source": "MODEL",
                "created_at": "2026-10-21T15:00:05.000Z",
                "media": [{ "mime_type": "image/png", "uri": img_a.to_str().unwrap() }]
            }),
            serde_json::json!({
                "type": "PLANNER_RESPONSE",
                "created_at": "2026-10-21T15:00:10.000Z",
                "content": "Tudo certo."
            }),
        ]
        .iter()
        .map(|v| format!("{v}\n"))
        .collect::<String>();
        fs::write(&tpath, jsonl).unwrap();

        // Cria conversation_summaries.db apontando o workspace para o cofre temporário.
        let uri_cofre = format!(
            "file:///{}",
            cofre
                .to_string_lossy()
                .replace('\\', "/")
                .trim_start_matches('/')
        );
        let conn = rusqlite::Connection::open(home_ag.join("conversation_summaries.db")).unwrap();
        conn.execute_batch(
            "CREATE TABLE conversation_summaries (conversation_id text, title text, workspace_uris text, last_modified_time text, nesting_depth integer, parent_conversation_id text);",
        )
        .unwrap();
        conn.execute(
            "INSERT INTO conversation_summaries VALUES (?1, ?2, ?3, ?4, 0, '')",
            rusqlite::params![
                conv_id,
                "Sessão AG com imagem",
                serde_json::to_string(&[uri_cofre]).unwrap(),
                "2026-10-21T15:00:10.000Z"
            ],
        )
        .unwrap();
        drop(conn);

        let res = sincronizar_antigravity(&motor, &[home_ag], OpcoesSync::default(), None);
        assert_eq!(res.len(), 1);
        assert_eq!(res[0].status, StatusSync::Criada);
        let nota = fs::read_to_string(cofre.join(res[0].nota.as_deref().unwrap())).unwrap();
        assert!(nota.contains("![[Anexos/Logs/ag-img-1/"));
        // As duas imagens têm bytes idênticos (PNG_1X1): apenas 1 arquivo gravado na pasta da sessão.
        let anexos: Vec<_> = fs::read_dir(cofre.join("Anexos/Logs/ag-img-1"))
            .unwrap()
            .filter_map(|e| e.ok())
            .collect();
        assert_eq!(anexos.len(), 1);
    }
}
