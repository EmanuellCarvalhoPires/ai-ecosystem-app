//! **Curador** das Skills aprendidas (AIE-251, ADR 0033): mantém o ciclo de vida das skills
//! criadas pelo agente (ou adotadas pelo usuário) em duas fases.
//!
//! - **Fase 1** (determinística, sem LLM): por inatividade dos agentes, no máximo uma vez por
//!   semana e só depois do adiamento inicial, transita `ativa` -> `obsoleta` (14 dias sem
//!   atividade) -> `arquivada` (30 dias, pasta movida para `.archive/`, nunca apagada), com
//!   carência para skills novas sem uso e sem tocar em skills manuais, `learn`, fixadas ou
//!   travadas. Também reativa uma `obsoleta` que voltou a ser usada.
//! - **Fase 2** ([`consolidacao`], só sob demanda): *umbrella-building* pela mesma fila
//!   multi-conta de CLIs do Revisor, em JSON estruturado. Sempre gera primeiro a prévia
//!   (`dry-run`), guardada como plano com o alvo travado por hash; aplicar é uma ação explícita.
//!
//! Toda mudança entra no Registro de mutações numa rodada (desfazer por entrada ou por rodada).

pub mod consolidacao;

use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Condvar, Mutex, PoisonError, Weak};
use std::time::{Duration, SystemTime};

use ai_ecosystem_core::compartilhado::ServicosCompartilhados;
use ai_ecosystem_core::notificacoes::{AlcaNotificacoes, NotificacaoApp};
use ai_ecosystem_core::pastas::gravar_atomico;
use ai_ecosystem_core::protecao::redigir;
use chrono::{DateTime, Duration as Intervalo, Utc};
use serde::{Deserialize, Serialize};

use crate::config::{carregar_config, pasta_aprendizado, ConfigCurador};
use crate::registro::RegistroMutacoes;
use crate::revisor::captura::{pasta_revisor, PASTA_CONTADORES, PASTA_SPOOL};
use crate::revisor::executor::ExecutorCli;
use crate::skills::pacote::{TIPO_ALVO_PACOTE, TIPO_ALVO_TELEMETRIA};
use crate::skills::telemetria::{Telemetria, ESTADO_ARQUIVADA, ESTADO_ATIVA, ESTADO_OBSOLETA};
use crate::skills::{EscopoSkill, Skills, ARQUIVO_SKILL, TIPO_ALVO_SKILL};
use consolidacao::PlanoConsolidacao;

/// Origem gravada no Registro de mutações.
pub const ORIGEM_CURADOR: &str = "curador";
/// Subpasta do Curador em `<pasta_dados>\aprendizado`.
pub const PASTA_CURADOR: &str = "curador";
/// Estado gravado (primeira vista, última rodada).
pub const ARQUIVO_ESTADO: &str = "estado.json";
/// Atraso da primeira verificação da thread depois de abrir o app.
pub const ATRASO_INICIAL: Duration = Duration::from_secs(10 * 60);
/// Intervalo entre as verificações da thread.
pub const INTERVALO_VERIFICACAO: Duration = Duration::from_secs(60 * 60);

/// Uma transição da Fase 1.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TransicaoFase1 {
    pub skill: String,
    pub scope: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub repo: Option<String>,
    pub de: String,
    pub para: String,
    pub dias_sem_atividade: i64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub mutacao: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub erro: Option<String>,
}

/// Skill que a Fase 1 olhou e deixou como estava.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PuladaFase1 {
    pub skill: String,
    pub scope: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub repo: Option<String>,
    pub motivo: String,
}

/// Resultado de uma rodada (ou prévia) da Fase 1.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct RelatorioFase1 {
    pub rodada: String,
    pub momento: String,
    /// `false` = prévia (`dry-run`): nada foi gravado.
    pub aplicado: bool,
    pub automatico: bool,
    pub analisadas: usize,
    pub transicoes: Vec<TransicaoFase1>,
    pub puladas: Vec<PuladaFase1>,
}

/// O que a Fase 1 faz com uma skill.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum DecisaoFase1 {
    /// Muda para o estado (`obsoleta`, `ativa` ou `arquivada`).
    Transitar { para: &'static str, dias: i64 },
    /// Fica como está (com o motivo).
    Pular(String),
}

/// Regra pura da Fase 1 para uma skill ativa (fora do arquivo morto). `alternativa` é o momento
/// usado quando a telemetria não tem nenhuma data (a data do `SKILL.md`).
pub fn decidir_fase1(
    tel: &Telemetria,
    alternativa: Option<DateTime<Utc>>,
    agora: DateTime<Utc>,
    cfg: &ConfigCurador,
) -> DecisaoFase1 {
    if !tel.curada() {
        return DecisaoFase1::Pular(format!(
            "proveniência {} (só skills do agente ou adotadas entram na curadoria)",
            tel.proveniencia()
        ));
    }
    if tel.pinned {
        return DecisaoFase1::Pular("fixada".to_string());
    }
    if tel.locked {
        return DecisaoFase1::Pular("travada".to_string());
    }
    if tel.state == ESTADO_ARQUIVADA {
        return DecisaoFase1::Pular("já arquivada".to_string());
    }
    let Some(referencia) = tel.referencia_atividade().or(alternativa) else {
        return DecisaoFase1::Pular("sem data de atividade".to_string());
    };
    let dias = (agora - referencia).num_days().max(0);
    let obsoleta = tel.state == ESTADO_OBSOLETA;
    // Obsoleta que voltou a ter atividade é reativada (antes da carência, que só segura a poda).
    if obsoleta && dias < cfg.dias_obsoleta as i64 {
        return DecisaoFase1::Transitar {
            para: ESTADO_ATIVA,
            dias,
        };
    }
    if tel.use_count == 0 {
        let nascimento = tel.nascimento().or(alternativa).unwrap_or(referencia);
        let idade = (agora - nascimento).num_days();
        if idade < cfg.carencia_dias as i64 {
            return DecisaoFase1::Pular(format!(
                "em carência (sem uso, criada há {idade} dia(s); carência de {} dias)",
                cfg.carencia_dias
            ));
        }
    }
    if obsoleta && dias >= cfg.dias_arquivar as i64 {
        return DecisaoFase1::Transitar {
            para: ESTADO_ARQUIVADA,
            dias,
        };
    }
    if !obsoleta && dias >= cfg.dias_obsoleta as i64 {
        return DecisaoFase1::Transitar {
            para: ESTADO_OBSOLETA,
            dias,
        };
    }
    DecisaoFase1::Pular(format!("{dias} dia(s) sem atividade"))
}

/// Estado gravado do Curador.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct EstadoGravado {
    /// Primeira vez que o módulo abriu (base do adiamento da primeira rodada automática).
    pub primeira_vista_em: Option<String>,
    pub ultima_fase1_em: Option<String>,
    pub ultima_fase1: Option<RelatorioFase1>,
    /// Última falha da Fase 2 (todas as contas falharam, JSON inválido...).
    pub erro_fase2: Option<String>,
}

/// Situação do Curador para a interface.
#[derive(Debug, Clone, Serialize)]
pub struct EstadoCurador {
    pub config: ConfigCurador,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub primeira_vista_em: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub ultima_fase1_em: Option<String>,
    /// Quando a próxima rodada automática fica liberada (ainda depende da ociosidade).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub proxima_fase1_em: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub ultima_fase1: Option<RelatorioFase1>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub plano: Option<PlanoConsolidacao>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub erro_fase2: Option<String>,
    pub rodando_fase2: bool,
    pub segundo_plano: bool,
}

/// Dependências do Curador.
pub struct DependenciasCurador {
    pub pasta_dados: PathBuf,
    pub skills: Arc<Skills>,
    pub registro: Arc<RegistroMutacoes>,
    pub servicos: Arc<ServicosCompartilhados>,
    pub executor: Arc<dyn ExecutorCli>,
    pub notificacoes: Option<Arc<AlcaNotificacoes>>,
}

#[derive(Default)]
struct Sinal {
    parar: bool,
}

/// O Curador.
pub struct Curador {
    pasta: PathBuf,
    dep: DependenciasCurador,
    trava_fase1: Mutex<()>,
    trava_fase2: Mutex<()>,
    trava_estado: Mutex<()>,
    rodando_fase2: AtomicBool,
    segundo_plano: AtomicBool,
    sinal: Arc<(Mutex<Sinal>, Condvar)>,
}

impl Drop for Curador {
    fn drop(&mut self) {
        self.parar();
    }
}

fn momento(instante: DateTime<Utc>) -> String {
    instante.to_rfc3339_opts(chrono::SecondsFormat::Secs, true)
}

fn ler_momento(texto: Option<&str>) -> Option<DateTime<Utc>> {
    texto
        .and_then(|t| DateTime::parse_from_rfc3339(t).ok())
        .map(|d| d.with_timezone(&Utc))
}

fn mtime(caminho: &Path) -> Option<DateTime<Utc>> {
    fs::metadata(caminho)
        .and_then(|m| m.modified())
        .ok()
        .map(DateTime::<Utc>::from)
}

fn mais_recente_em(pasta: &Path) -> Option<SystemTime> {
    fs::read_dir(pasta)
        .ok()?
        .flatten()
        .filter_map(|e| e.metadata().and_then(|m| m.modified()).ok())
        .max()
}

impl Curador {
    pub fn novo(dep: DependenciasCurador) -> Arc<Curador> {
        Arc::new(Curador {
            pasta: pasta_aprendizado(&dep.pasta_dados).join(PASTA_CURADOR),
            dep,
            trava_fase1: Mutex::new(()),
            trava_fase2: Mutex::new(()),
            trava_estado: Mutex::new(()),
            rodando_fase2: AtomicBool::new(false),
            segundo_plano: AtomicBool::new(false),
            sinal: Arc::new((Mutex::new(Sinal::default()), Condvar::new())),
        })
    }

    /// Pasta do Curador (`<pasta_dados>\aprendizado\curador`).
    pub fn pasta(&self) -> &Path {
        &self.pasta
    }

    fn config(&self) -> ConfigCurador {
        carregar_config(&self.dep.pasta_dados).curador
    }

    pub(crate) fn redigir(&self, texto: &str) -> String {
        redigir(texto, self.dep.servicos.redator().as_ref())
    }

    pub(crate) fn notificar(&self, titulo: &str, mensagem: String, tipo: &str) {
        let Some(alca) = &self.dep.notificacoes else {
            return;
        };
        alca.emitir(NotificacaoApp {
            id: format!("curador-{}", uuid::Uuid::new_v4().simple()),
            titulo: titulo.to_string(),
            mensagem: self.redigir(&mensagem),
            tipo: tipo.to_string(),
            agente: "Curador de Skills aprendidas".to_string(),
            sessao: String::new(),
            criado_em: Utc::now().to_rfc3339(),
        });
    }

    // ----------------------------------------------------------------------------------------
    // Estado
    // ----------------------------------------------------------------------------------------

    /// Estado gravado.
    pub fn ler_estado(&self) -> EstadoGravado {
        fs::read(self.pasta.join(ARQUIVO_ESTADO))
            .ok()
            .and_then(|b| serde_json::from_slice(&b).ok())
            .unwrap_or_default()
    }

    fn atualizar_estado(&self, mudar: impl FnOnce(&mut EstadoGravado)) {
        let _guarda = self
            .trava_estado
            .lock()
            .unwrap_or_else(PoisonError::into_inner);
        let mut estado = self.ler_estado();
        mudar(&mut estado);
        if let Ok(bytes) = serde_json::to_vec_pretty(&estado) {
            let _ = gravar_atomico(&self.pasta.join(ARQUIVO_ESTADO), &bytes);
        }
    }

    /// Grava a primeira vista do módulo (instalação), se ainda não houver.
    pub fn registrar_primeira_vista(&self, agora: DateTime<Utc>) {
        if self.ler_estado().primeira_vista_em.is_some() {
            return;
        }
        self.atualizar_estado(|e| {
            if e.primeira_vista_em.is_none() {
                e.primeira_vista_em = Some(momento(agora));
            }
        });
    }

    /// Próximo momento em que a rodada automática fica liberada.
    pub fn proxima_fase1(
        &self,
        estado: &EstadoGravado,
        cfg: &ConfigCurador,
    ) -> Option<DateTime<Utc>> {
        let primeira = ler_momento(estado.primeira_vista_em.as_deref())?
            + Intervalo::days(cfg.adiamento_inicial_dias as i64);
        let depois_da_ultima = ler_momento(estado.ultima_fase1_em.as_deref())
            .map(|u| u + Intervalo::days(cfg.intervalo_dias as i64));
        Some(match depois_da_ultima {
            Some(d) => d.max(primeira),
            None => primeira,
        })
    }

    /// Situação para a interface.
    pub fn estado(&self) -> EstadoCurador {
        let cfg = self.config();
        let estado = self.ler_estado();
        EstadoCurador {
            proxima_fase1_em: self.proxima_fase1(&estado, &cfg).map(momento),
            config: cfg,
            primeira_vista_em: estado.primeira_vista_em,
            ultima_fase1_em: estado.ultima_fase1_em,
            ultima_fase1: estado.ultima_fase1,
            plano: self.plano_atual(),
            erro_fase2: estado.erro_fase2,
            rodando_fase2: self.rodando_fase2.load(Ordering::SeqCst),
            segundo_plano: self.segundo_plano.load(Ordering::SeqCst),
        }
    }

    // ----------------------------------------------------------------------------------------
    // Escopos e ociosidade
    // ----------------------------------------------------------------------------------------

    /// Repositórios com Skills aprendidas, achados no Registro de mutações (o app não guarda
    /// outra lista).
    pub fn repositorios_conhecidos(&self) -> Vec<PathBuf> {
        let marcador = "/.agents/skills/";
        let mut lista: Vec<PathBuf> = self
            .dep
            .registro
            .listar()
            .unwrap_or_default()
            .into_iter()
            .filter(|e| {
                [TIPO_ALVO_SKILL, TIPO_ALVO_PACOTE, TIPO_ALVO_TELEMETRIA]
                    .contains(&e.tipo_alvo.as_str())
            })
            .filter_map(|e| e.alvo.find(marcador).map(|p| e.alvo[..p].to_string()))
            .map(PathBuf::from)
            .filter(|p| p.is_absolute() && p.is_dir())
            .collect();
        lista.sort();
        lista.dedup();
        lista
    }

    fn escopos(&self, repo: Option<&Path>) -> Vec<EscopoSkill> {
        let mut escopos = vec![EscopoSkill::Global];
        let mut repos = self.repositorios_conhecidos();
        if let Some(r) = repo {
            repos.push(r.to_path_buf());
        }
        for r in repos {
            if let Ok(e) = EscopoSkill::de_args(Some("repo"), Some(&r.display().to_string())) {
                if !escopos.contains(&e) {
                    escopos.push(e);
                }
            }
        }
        escopos
    }

    /// Verdadeiro se os agentes estão sem atividade (hooks) há `minutos`: nenhum evento novo no
    /// spool nem contador de sessão atualizado no Revisor.
    pub fn ocioso(&self, agora: DateTime<Utc>, minutos: u64) -> bool {
        let revisor = pasta_revisor(&self.dep.pasta_dados);
        let ultima = [PASTA_SPOOL, PASTA_CONTADORES]
            .iter()
            .filter_map(|p| mais_recente_em(&revisor.join(p)))
            .max();
        match ultima {
            None => true,
            Some(t) => DateTime::<Utc>::from(t) + Intervalo::minutes(minutos_i64(minutos)) <= agora,
        }
    }

    // ----------------------------------------------------------------------------------------
    // Fase 1
    // ----------------------------------------------------------------------------------------

    /// Roda a Fase 1 (ou só a prévia, com `aplicar == false`) nas skills globais, nas dos
    /// Repositórios conhecidos e na do `repo` dado.
    pub fn rodar_fase1(
        &self,
        agora: DateTime<Utc>,
        aplicar: bool,
        automatico: bool,
        repo: Option<&Path>,
    ) -> RelatorioFase1 {
        let _guarda = self
            .trava_fase1
            .lock()
            .unwrap_or_else(PoisonError::into_inner);
        let cfg = self.config();
        let mut rel = RelatorioFase1 {
            rodada: uuid::Uuid::new_v4().to_string(),
            momento: momento(agora),
            aplicado: aplicar,
            automatico,
            ..Default::default()
        };
        for escopo in self.escopos(repo) {
            let repo_txt = match &escopo {
                EscopoSkill::Repositorio(r) => Some(r.display().to_string().replace('\\', "/")),
                EscopoSkill::Global => None,
            };
            for status in self.dep.skills.listar(&escopo, false) {
                rel.analisadas += 1;
                let alternativa = mtime(&Path::new(&status.path).join(ARQUIVO_SKILL));
                match decidir_fase1(&status.telemetry, alternativa, agora, &cfg) {
                    DecisaoFase1::Pular(motivo) => rel.puladas.push(PuladaFase1 {
                        skill: status.name.clone(),
                        scope: escopo.id().to_string(),
                        repo: repo_txt.clone(),
                        motivo,
                    }),
                    DecisaoFase1::Transitar { para, dias } => {
                        let mut t = TransicaoFase1 {
                            skill: status.name.clone(),
                            scope: escopo.id().to_string(),
                            repo: repo_txt.clone(),
                            de: status.telemetry.state.clone(),
                            para: para.to_string(),
                            dias_sem_atividade: dias,
                            mutacao: None,
                            erro: None,
                        };
                        if aplicar {
                            let r = if para == ESTADO_ARQUIVADA {
                                self.dep
                                    .skills
                                    .arquivar_skill(
                                        ORIGEM_CURADOR,
                                        &escopo,
                                        &status.name,
                                        Some(&rel.rodada),
                                    )
                                    .map(|v| v["mutations"][0].as_str().map(str::to_string))
                            } else {
                                self.dep.skills.transicionar(
                                    ORIGEM_CURADOR,
                                    &escopo,
                                    &status.name,
                                    para,
                                    &rel.rodada,
                                )
                            };
                            match r {
                                Ok(id) => t.mutacao = id,
                                Err(e) => t.erro = Some(e),
                            }
                        }
                        rel.transicoes.push(t);
                    }
                }
            }
        }
        if aplicar {
            let copia = rel.clone();
            self.atualizar_estado(|e| {
                e.ultima_fase1_em = Some(copia.momento.clone());
                e.ultima_fase1 = Some(copia);
            });
            let feitas: Vec<&TransicaoFase1> =
                rel.transicoes.iter().filter(|t| t.erro.is_none()).collect();
            if !feitas.is_empty() {
                let contar = |estado: &str| feitas.iter().filter(|t| t.para == estado).count();
                self.notificar(
                    "Curador de Skills aprendidas",
                    format!(
                        "{} skill(s) marcada(s) como obsoleta(s), {} arquivada(s) em .archive/ e {} reativada(s). Desfaça em Aprendizado > Histórico & Rollback.",
                        contar(ESTADO_OBSOLETA),
                        contar(ESTADO_ARQUIVADA),
                        contar(ESTADO_ATIVA)
                    ),
                    "info",
                );
            }
        }
        rel
    }

    /// Rodada automática: só quando ligada, depois do adiamento inicial, uma vez por intervalo
    /// e com os agentes ociosos. Devolve o relatório quando rodou.
    pub fn talvez_rodar_automatico(&self, agora: DateTime<Utc>) -> Option<RelatorioFase1> {
        let cfg = self.config();
        if !cfg.automatico {
            return None;
        }
        let estado = self.ler_estado();
        if estado.primeira_vista_em.is_none() {
            self.registrar_primeira_vista(agora);
            return None;
        }
        let liberada = self.proxima_fase1(&estado, &cfg)?;
        if agora < liberada || !self.ocioso(agora, cfg.ociosidade_min) {
            return None;
        }
        Some(self.rodar_fase1(agora, true, true, None))
    }

    // ----------------------------------------------------------------------------------------
    // Thread de segundo plano
    // ----------------------------------------------------------------------------------------

    /// Liga a thread `aprendizado-curador` (produção): grava a primeira vista e confere de hora
    /// em hora se a Fase 1 automática está liberada.
    pub fn iniciar_segundo_plano(self: &Arc<Self>) {
        if self.segundo_plano.swap(true, Ordering::SeqCst) {
            return;
        }
        self.registrar_primeira_vista(Utc::now());
        let fraco: Weak<Curador> = Arc::downgrade(self);
        let sinal = Arc::clone(&self.sinal);
        let _ = std::thread::Builder::new()
            .name("aprendizado-curador".to_string())
            .spawn(move || {
                let mut espera = ATRASO_INICIAL;
                loop {
                    {
                        let (trava, cv) = &*sinal;
                        let guarda = trava.lock().unwrap_or_else(PoisonError::into_inner);
                        let (guarda, _) = cv
                            .wait_timeout_while(guarda, espera, |s| !s.parar)
                            .unwrap_or_else(PoisonError::into_inner);
                        if guarda.parar {
                            return;
                        }
                    }
                    espera = INTERVALO_VERIFICACAO;
                    match fraco.upgrade() {
                        Some(c) => {
                            c.talvez_rodar_automatico(Utc::now());
                        }
                        None => return,
                    }
                }
            });
    }

    /// Para a thread de segundo plano.
    pub fn parar(&self) {
        let (trava, cv) = &*self.sinal;
        trava.lock().unwrap_or_else(PoisonError::into_inner).parar = true;
        cv.notify_all();
    }
}

fn minutos_i64(minutos: u64) -> i64 {
    i64::try_from(minutos).unwrap_or(i64::MAX / 120_000)
}

#[cfg(test)]
mod testes {
    use super::*;
    use crate::skills::telemetria::PROVENIENCIA_AGENTE;

    fn tel(dias_atividade: i64, agora: DateTime<Utc>) -> Telemetria {
        let m = momento(agora - Intervalo::days(dias_atividade));
        Telemetria {
            use_count: 3,
            provenance: Some(PROVENIENCIA_AGENTE.into()),
            created_by: Some("revisor".into()),
            created_at: Some(m.clone()),
            last_activity_at: Some(m),
            ..Telemetria::default()
        }
    }

    #[test]
    fn regra_14_30_com_obsoleta_antes_de_arquivar() {
        let agora = Utc::now();
        let cfg = ConfigCurador::default();
        assert!(matches!(
            decidir_fase1(&tel(13, agora), None, agora, &cfg),
            DecisaoFase1::Pular(_)
        ));
        assert_eq!(
            decidir_fase1(&tel(14, agora), None, agora, &cfg),
            DecisaoFase1::Transitar {
                para: ESTADO_OBSOLETA,
                dias: 14
            }
        );
        // Ativa com 40 dias: primeiro vira obsoleta (nunca pula direto para arquivada).
        assert_eq!(
            decidir_fase1(&tel(40, agora), None, agora, &cfg),
            DecisaoFase1::Transitar {
                para: ESTADO_OBSOLETA,
                dias: 40
            }
        );
        let mut t = tel(29, agora);
        t.state = ESTADO_OBSOLETA.into();
        assert!(matches!(
            decidir_fase1(&t, None, agora, &cfg),
            DecisaoFase1::Pular(_)
        ));
        let mut t = tel(30, agora);
        t.state = ESTADO_OBSOLETA.into();
        assert_eq!(
            decidir_fase1(&t, None, agora, &cfg),
            DecisaoFase1::Transitar {
                para: ESTADO_ARQUIVADA,
                dias: 30
            }
        );
        // Obsoleta que voltou a ser usada é reativada.
        let mut t = tel(2, agora);
        t.state = ESTADO_OBSOLETA.into();
        assert_eq!(
            decidir_fase1(&t, None, agora, &cfg),
            DecisaoFase1::Transitar {
                para: ESTADO_ATIVA,
                dias: 2
            }
        );
    }

    #[test]
    fn protecoes_e_carencia() {
        let agora = Utc::now();
        let cfg = ConfigCurador {
            carencia_dias: 21,
            ..ConfigCurador::default()
        };
        let mut t = tel(40, agora);
        t.pinned = true;
        assert_eq!(
            decidir_fase1(&t, None, agora, &cfg),
            DecisaoFase1::Pular("fixada".into())
        );
        let mut t = tel(40, agora);
        t.locked = true;
        assert_eq!(
            decidir_fase1(&t, None, agora, &cfg),
            DecisaoFase1::Pular("travada".into())
        );
        let mut t = tel(40, agora);
        t.provenance = Some("learn".into());
        assert!(matches!(
            decidir_fase1(&t, None, agora, &cfg),
            DecisaoFase1::Pular(_)
        ));
        let mut t = tel(40, agora);
        t.provenance = Some("manual".into());
        assert!(matches!(
            decidir_fase1(&t, None, agora, &cfg),
            DecisaoFase1::Pular(_)
        ));
        // Sem uso, criada há 15 dias e carência de 21: não transita mesmo com 15 dias parada.
        let mut t = tel(15, agora);
        t.use_count = 0;
        match decidir_fase1(&t, None, agora, &cfg) {
            DecisaoFase1::Pular(m) => assert!(m.contains("carência"), "{m}"),
            outra => panic!("{outra:?}"),
        }
        t.created_at = Some(momento(agora - Intervalo::days(22)));
        assert!(matches!(
            decidir_fase1(&t, None, agora, &cfg),
            DecisaoFase1::Transitar { .. }
        ));
    }
}
