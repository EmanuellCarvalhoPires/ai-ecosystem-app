//! **Revisor em segundo plano** (AIE-249, ADR 0031): avalia sessões com atividade acumulada ou
//! encerradas e aplica aprendizados na Memória curada e nas Skills aprendidas, sem bloquear a
//! conversa ativa e sem agente nem LLM local.
//!
//! Fluxo:
//! 1. **Captura** ([`captura`]): o hook `Stop`/`SessionEnd` dos 4 agentes grava um evento leve no
//!    spool do Revisor com os contadores de turnos e de chamadas de ferramenta.
//! 2. **Fila de ociosidade** ([`fila`]): a thread `aprendizado-revisor` junta os eventos por
//!    sessão e dispara pelo limiar de contadores depois da janela de ociosidade, pelo teto de
//!    espera, pelo fim de sessão relevante ou pelo disparo manual (`/refine`, "Revisar agora").
//! 3. **Execução** ([`executor`]): a fila de contas/CLIs tenta `claude -p` / `agy -p` em ordem,
//!    com failover em erro ou cota, em passada única sem tools e com saída JSON. Se todas
//!    falharem, o item fica no spool e o sino avisa.
//! 4. **Validação e aplicação** ([`proposta`]): o JSON é validado em Rust (orçamento, linter,
//!    varredura de segurança, anti-captura). Adições e correções seguras entram sozinhas no
//!    Registro de mutações (uma rodada por passada) com aviso no sino; remoções e exclusões vão
//!    para a fila de Aprovações com o alvo travado ([`pendentes`]).

pub mod captura;
pub mod digest;
pub mod executor;
pub mod fila;
pub mod pendentes;
pub mod proposta;

use std::collections::BTreeMap;
use std::fs::{self, OpenOptions};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Condvar, Mutex, PoisonError, Weak};
use std::time::Duration;

use ai_ecosystem_core::compartilhado::ServicosCompartilhados;
use ai_ecosystem_core::notificacoes::{AlcaNotificacoes, NotificacaoApp};
use ai_ecosystem_core::pastas::{garantir_pasta, gravar_atomico};
use ai_ecosystem_core::porteiro::{Aprovacoes, DecisaoAprovacao, PedidoAprovacao};
use ai_ecosystem_core::protecao::redigir;
use chrono::{DateTime, Duration as Intervalo, Utc};
use serde::{Deserialize, Serialize};

use crate::config::{carregar_config, ConfigRevisor};
use crate::escopo::{alvo_global, alvo_projeto, alvo_usuario, AlvoMemoria, Escopo};
use crate::memoria::{entrada_com_trecho, estado, Memoria, Operacao, ResultadoMutacao};
use crate::recall::Recall;
use crate::registro::hash_de;
use crate::skills::espelho::hash_da_skill;
use crate::skills::{EscopoSkill, PedidoSkill, Skills, ARQUIVO_SKILL};
use captura::{esquecer_contadores, momento, pasta_revisor, pasta_spool};
use executor::{executar_fila, fila_efetiva, ContaCli, ExecutorCli, PedidoCli, Tentativa};
use fila::{coalescer, compactar, decidir, ler_spool, Decisao, EstadoSessao, ItemFila, Motivo};
use pendentes::{OperacaoPendente, PendenteRevisor, Pendentes};
use proposta::{interpretar, validar, MutacaoMemoria, MutacaoSkill, Recusa};

/// Origem gravada no Registro de mutações.
pub const ORIGEM_REVISOR: &str = "revisor";
/// Arquivo com a situação da última revisão de cada sessão.
pub const ARQUIVO_ESTADO: &str = "estado.json";
/// Histórico das rodadas (JSONL só-adição).
pub const ARQUIVO_RODADAS: &str = "rodadas.jsonl";
/// Pausa depois que todas as contas falharam (o disparo manual ignora a pausa).
pub const PAUSA_APOS_FALHA: Duration = Duration::from_secs(15 * 60);
/// Quanto tempo uma remoção espera na fila de Aprovações.
pub const ESPERA_APROVACAO: Duration = Duration::from_secs(24 * 3600);
/// Mensagens do índice usadas no resumo da sessão.
const MENSAGENS_DIGEST: usize = 400;
/// Nome da ferramenta mostrado na fila de Aprovações.
pub const TOOL_APROVACAO: &str = "aprendizado_revisor";

/// Resultado de uma passada do Revisor sobre uma sessão.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct RelatorioRodada {
    pub rodada: String,
    pub momento: String,
    pub agente: String,
    pub sessao: String,
    pub motivo: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub conta: Option<String>,
    #[serde(default)]
    pub tentativas: Vec<Tentativa>,
    /// Mudanças aplicadas (uma linha cada).
    #[serde(default)]
    pub aplicadas: Vec<String>,
    /// Ids das mutações do Registro gravadas nesta rodada.
    #[serde(default)]
    pub mutacoes: Vec<String>,
    /// Remoções enviadas para aprovação (ids das pendências).
    #[serde(default)]
    pub pendentes: Vec<String>,
    #[serde(default)]
    pub recusadas: Vec<Recusa>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub erro: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub resumo: Option<String>,
    /// Todas as contas falharam: o item ficou no spool.
    #[serde(default)]
    pub esgotou: bool,
}

/// Resultado de um ciclo da fila.
#[derive(Debug, Clone, Default, Serialize)]
pub struct RelatorioCiclo {
    pub itens: usize,
    pub descartados: usize,
    pub esperando: usize,
    pub rodadas: Vec<RelatorioRodada>,
}

/// Situação do Revisor para a interface (aba Worker & Contas).
#[derive(Debug, Clone, Serialize)]
pub struct EstadoRevisor {
    pub ligado: bool,
    pub rodando: bool,
    pub segundo_plano: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub pausado_ate: Option<String>,
    pub fila: Vec<ItemFila>,
    pub pendentes: Vec<PendenteRevisor>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub ultima_rodada: Option<RelatorioRodada>,
    /// Fila efetiva de contas (as configuradas ativas, ou as padrão).
    pub contas: Vec<ContaCli>,
}

/// Resultado do teste de uma conta da fila (AIE-252, aba Worker & Contas). Nunca traz token.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct TesteConta {
    pub conta: String,
    pub ok: bool,
    /// `ok`, `invalida`, `indisponivel`, `cota` ou `erro`.
    pub resultado: String,
    #[serde(skip_serializing_if = "String::is_empty")]
    pub detalhe: String,
    pub duracao_ms: u64,
}

/// Prompt mínimo do teste de conta.
pub const PROMPT_TESTE_CONTA: &str =
    "Teste de conexão do AI Ecosystem. Responda apenas com o JSON {\"ok\": true}.";
/// Tempo máximo do teste de conta.
pub const TEMPO_TESTE_CONTA: Duration = Duration::from_secs(90);

/// Sessão escolhida para o disparo manual.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct AlvoManual {
    pub agente: String,
    pub sessao: String,
}

#[derive(Default)]
struct Sinal {
    parar: bool,
    acordar: bool,
}

/// Dependências do Revisor.
pub struct DependenciasRevisor {
    pub pasta_dados: PathBuf,
    pub cofre: PathBuf,
    pub memoria: Arc<Memoria>,
    pub skills: Arc<Skills>,
    pub recall: Arc<Recall>,
    pub servicos: Arc<ServicosCompartilhados>,
    pub executor: Arc<dyn ExecutorCli>,
    pub notificacoes: Option<Arc<AlcaNotificacoes>>,
    pub aprovacoes: Option<Arc<Aprovacoes>>,
}

/// O Revisor em segundo plano.
pub struct Revisor {
    pasta: PathBuf,
    dep: DependenciasRevisor,
    pendentes: Pendentes,
    trava_ciclo: Mutex<()>,
    rodando: AtomicBool,
    segundo_plano: AtomicBool,
    pausado_ate: Mutex<Option<DateTime<Utc>>>,
    sinal: Arc<(Mutex<Sinal>, Condvar)>,
}

impl Drop for Revisor {
    fn drop(&mut self) {
        self.parar();
    }
}

fn agente_do_recall(agente: &str) -> String {
    match agente {
        "claude-code" => "claude".to_string(),
        "grok-build" => "grok".to_string(),
        outro => captura::normalizar_agente(outro),
    }
}

fn agente_para_recall(agente: &str) -> &'static str {
    match captura::normalizar_agente(agente).as_str() {
        "antigravity" => "antigravity",
        "codex" => "codex",
        "grok" => "grok-build",
        _ => "claude-code",
    }
}

impl Revisor {
    pub fn novo(dep: DependenciasRevisor) -> Arc<Revisor> {
        let pasta = pasta_revisor(&dep.pasta_dados);
        Arc::new(Revisor {
            pendentes: Pendentes::abrir(&pasta),
            pasta,
            dep,
            trava_ciclo: Mutex::new(()),
            rodando: AtomicBool::new(false),
            segundo_plano: AtomicBool::new(false),
            pausado_ate: Mutex::new(None),
            sinal: Arc::new((Mutex::new(Sinal::default()), Condvar::new())),
        })
    }

    /// Pasta do Revisor (`<pasta_dados>\aprendizado\revisor`).
    pub fn pasta(&self) -> &Path {
        &self.pasta
    }

    fn config(&self) -> ConfigRevisor {
        carregar_config(&self.dep.pasta_dados).revisor
    }

    fn redigir(&self, texto: &str) -> String {
        redigir(texto, self.dep.servicos.redator().as_ref())
    }

    // ----------------------------------------------------------------------------------------
    // Thread de segundo plano
    // ----------------------------------------------------------------------------------------

    /// Liga a thread `aprendizado-revisor` (produção) e retoma as aprovações pendentes.
    pub fn iniciar_segundo_plano(self: &Arc<Self>) {
        if self.segundo_plano.swap(true, Ordering::SeqCst) {
            return;
        }
        self.retomar_aprovacoes();
        let fraco: Weak<Revisor> = Arc::downgrade(self);
        let sinal = Arc::clone(&self.sinal);
        let _ = std::thread::Builder::new()
            .name("aprendizado-revisor".to_string())
            .spawn(move || loop {
                let intervalo = match fraco.upgrade() {
                    Some(r) => Duration::from_secs(r.config().intervalo_seg),
                    None => return,
                };
                {
                    let (trava, cv) = &*sinal;
                    let guarda = trava.lock().unwrap_or_else(PoisonError::into_inner);
                    let (mut guarda, _) = cv
                        .wait_timeout_while(guarda, intervalo, |s| !s.parar && !s.acordar)
                        .unwrap_or_else(PoisonError::into_inner);
                    if guarda.parar {
                        return;
                    }
                    guarda.acordar = false;
                }
                match fraco.upgrade() {
                    Some(r) => {
                        r.ciclo(Utc::now());
                    }
                    None => return,
                }
            });
    }

    /// Pede um ciclo agora à thread de segundo plano.
    pub fn acordar(&self) {
        let (trava, cv) = &*self.sinal;
        trava.lock().unwrap_or_else(PoisonError::into_inner).acordar = true;
        cv.notify_all();
    }

    /// Para a thread de segundo plano.
    pub fn parar(&self) {
        let (trava, cv) = &*self.sinal;
        trava.lock().unwrap_or_else(PoisonError::into_inner).parar = true;
        cv.notify_all();
    }

    // ----------------------------------------------------------------------------------------
    // Estado
    // ----------------------------------------------------------------------------------------

    fn ler_estado(&self) -> BTreeMap<String, EstadoSessao> {
        fs::read(self.pasta.join(ARQUIVO_ESTADO))
            .ok()
            .and_then(|b| serde_json::from_slice(&b).ok())
            .unwrap_or_default()
    }

    fn gravar_estado(&self, estado: &BTreeMap<String, EstadoSessao>) {
        if let Ok(bytes) = serde_json::to_vec_pretty(estado) {
            let _ = gravar_atomico(&self.pasta.join(ARQUIVO_ESTADO), &bytes);
        }
    }

    fn registrar_rodada(&self, rodada: &RelatorioRodada) {
        let _ = garantir_pasta(&self.pasta);
        let Ok(mut linha) = serde_json::to_string(rodada) else {
            return;
        };
        linha.push('\n');
        if let Ok(mut arq) = OpenOptions::new()
            .create(true)
            .append(true)
            .open(self.pasta.join(ARQUIVO_RODADAS))
        {
            let _ = arq.write_all(linha.as_bytes());
        }
    }

    /// Últimas rodadas, da mais nova para a mais antiga.
    pub fn rodadas(&self, limite: usize) -> Vec<RelatorioRodada> {
        let texto = fs::read_to_string(self.pasta.join(ARQUIVO_RODADAS)).unwrap_or_default();
        let mut lista: Vec<RelatorioRodada> = texto
            .lines()
            .filter_map(|l| serde_json::from_str(l.trim()).ok())
            .collect();
        lista.reverse();
        lista.truncate(limite);
        lista
    }

    /// Remoções do Revisor que esperam aprovação.
    pub fn pendentes(&self) -> Vec<PendenteRevisor> {
        self.pendentes.listar()
    }

    /// Situação para a interface.
    pub fn estado(&self) -> EstadoRevisor {
        let config = self.config();
        let pausado_ate = *self
            .pausado_ate
            .lock()
            .unwrap_or_else(PoisonError::into_inner);
        EstadoRevisor {
            ligado: config.ligado,
            rodando: self.rodando.load(Ordering::SeqCst),
            segundo_plano: self.segundo_plano.load(Ordering::SeqCst),
            pausado_ate: pausado_ate.filter(|p| *p > Utc::now()).map(momento),
            fila: coalescer(ler_spool(&pasta_spool(&self.dep.pasta_dados))),
            pendentes: self.pendentes.listar(),
            ultima_rodada: self.rodadas(1).into_iter().next(),
            contas: fila_efetiva(&config.contas),
        }
    }

    fn notificar(&self, titulo: &str, mensagem: String, tipo: &str, item: Option<&ItemFila>) {
        let Some(alca) = &self.dep.notificacoes else {
            return;
        };
        alca.emitir(NotificacaoApp {
            id: format!("revisor-{}", uuid::Uuid::new_v4().simple()),
            titulo: titulo.to_string(),
            mensagem: self.redigir(&mensagem),
            tipo: tipo.to_string(),
            agente: "Revisor em segundo plano".to_string(),
            sessao: item.map(|i| i.sessao.clone()).unwrap_or_default(),
            criado_em: Utc::now().to_rfc3339(),
        });
    }

    /// Testa uma conta com um pedido mínimo pela mesma costura `ExecutorCli` (bloqueia até a
    /// CLI responder). O detalhe passa pelo redator: nenhum segredo sai daqui.
    pub fn testar_conta(&self, conta: &ContaCli) -> TesteConta {
        let mut teste = TesteConta {
            conta: conta.id.clone(),
            ok: false,
            resultado: "invalida".to_string(),
            detalhe: String::new(),
            duracao_ms: 0,
        };
        if let Err(e) = conta.validar() {
            teste.detalhe = e;
            return teste;
        }
        let _ = garantir_pasta(&self.pasta);
        let pedido = PedidoCli {
            prompt: PROMPT_TESTE_CONTA,
            pasta_trabalho: &self.pasta,
            timeout: TEMPO_TESTE_CONTA,
        };
        let inicio = std::time::Instant::now();
        let resposta = self.dep.executor.executar(conta, &pedido);
        teste.duracao_ms = u64::try_from(inicio.elapsed().as_millis()).unwrap_or(u64::MAX);
        match resposta {
            Ok(texto) => {
                teste.ok = true;
                teste.resultado = "ok".to_string();
                if proposta::extrair_json(&texto).is_err() {
                    teste.detalhe = "a CLI respondeu, mas fora do JSON pedido no teste".to_string();
                }
            }
            Err(falha) => {
                teste.resultado = falha.rotulo().to_string();
                teste.detalhe = self.redigir(falha.detalhe()).chars().take(300).collect();
            }
        }
        teste
    }

    // ----------------------------------------------------------------------------------------
    // Disparo manual
    // ----------------------------------------------------------------------------------------

    /// Escolhe a sessão do disparo manual e grava o evento `manual` no spool. Sem `sessao`, usa a
    /// sessão mais recente da fila (do agente, se dado) ou do índice do Recall.
    pub fn enfileirar_manual(
        &self,
        agente: Option<&str>,
        sessao: Option<&str>,
    ) -> Result<AlvoManual, String> {
        let spool = pasta_spool(&self.dep.pasta_dados);
        let agente_norm = agente
            .map(str::trim)
            .filter(|a| !a.is_empty())
            .map(captura::normalizar_agente);
        let fila = coalescer(ler_spool(&spool));
        let sessao = sessao.map(str::trim).filter(|s| !s.is_empty());
        let da_fila = |item: &&ItemFila| {
            agente_norm.as_deref().is_none_or(|a| item.agente == a)
                && sessao.is_none_or(|s| item.sessao == s)
        };
        let (ag, id, cwd, transcript) = if let Some(item) = fila
            .iter()
            .filter(da_fila)
            .max_by(|a, b| a.ultimo_em.cmp(&b.ultimo_em))
        {
            (
                item.agente.clone(),
                item.sessao.clone(),
                item.cwd.clone(),
                item.transcript_path.clone(),
            )
        } else if let Some(s) = sessao {
            let achada = self.dep.recall.sessao_por_id(s).or_else(|| {
                let _ = self.dep.recall.indexar();
                self.dep.recall.sessao_por_id(s)
            });
            let achada = achada.ok_or_else(|| {
                format!("a sessão {s} não está na fila do Revisor nem no índice de sessões")
            })?;
            (
                agente_norm.unwrap_or_else(|| agente_do_recall(&achada.agente)),
                s.to_string(),
                achada.cwd,
                Some(achada.caminho),
            )
        } else {
            let filtro = agente.map(agente_para_recall);
            let (id, achada) = self
                .dep
                .recall
                .sessao_mais_recente(filtro)
                .ok_or("nenhuma sessão com atividade para revisar")?;
            (
                agente_do_recall(&achada.agente),
                id,
                achada.cwd,
                Some(achada.caminho),
            )
        };
        fila::enfileirar_manual(&spool, &ag, &id, cwd, transcript, Utc::now())
            .ok_or("não foi possível gravar o pedido no spool do Revisor")?;
        Ok(AlvoManual {
            agente: ag,
            sessao: id,
        })
    }

    /// "Revisar agora": enfileira o disparo manual e roda o ciclo na hora (bloqueia até a CLI
    /// responder).
    pub fn revisar_agora(
        self: &Arc<Self>,
        agente: Option<&str>,
        sessao: Option<&str>,
    ) -> Result<RelatorioCiclo, String> {
        self.enfileirar_manual(agente, sessao)?;
        Ok(self.ciclo_com(Utc::now(), true))
    }

    // ----------------------------------------------------------------------------------------
    // Ciclo
    // ----------------------------------------------------------------------------------------

    /// Uma passada pela fila (a da thread de segundo plano): descarta, espera ou revisa cada
    /// sessão. Respeita a pausa depois que todas as contas falharam, inclusive para os pedidos
    /// manuais que ficaram no spool.
    pub fn ciclo(self: &Arc<Self>, agora: DateTime<Utc>) -> RelatorioCiclo {
        self.ciclo_com(agora, false)
    }

    /// Como [`Revisor::ciclo`]; `forcar` (o "Revisar agora" do usuário) ignora a pausa para os
    /// pedidos manuais.
    pub fn ciclo_com(self: &Arc<Self>, agora: DateTime<Utc>, forcar: bool) -> RelatorioCiclo {
        let _guarda = self
            .trava_ciclo
            .lock()
            .unwrap_or_else(PoisonError::into_inner);
        self.rodando.store(true, Ordering::SeqCst);
        let config = self.config();
        let spool = pasta_spool(&self.dep.pasta_dados);
        let itens = coalescer(ler_spool(&spool));
        let mut estado = self.ler_estado();
        let pausado = self
            .pausado_ate
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .is_some_and(|p| p > agora);
        let mut relatorio = RelatorioCiclo {
            itens: itens.len(),
            ..Default::default()
        };
        let mut esgotou = false;
        for mut item in itens {
            let chave = item.chave();
            if !config.ligado && !item.manual {
                // Revisor automático desligado: o spool não acumula; só o disparo manual roda.
                self.consumir(&item, &mut estado, false);
                relatorio.descartados += 1;
                continue;
            }
            let decisao = decidir(&item, estado.get(&chave), agora, &config);
            let disparar = match decisao {
                Decisao::Descartar => {
                    self.consumir(&item, &mut estado, false);
                    relatorio.descartados += 1;
                    continue;
                }
                Decisao::Esperar => None,
                Decisao::Disparar(Motivo::Manual) => {
                    (!esgotou && (forcar || !pausado)).then_some(Motivo::Manual)
                }
                Decisao::Disparar(m) => (!pausado && !esgotou).then_some(m),
            };
            let Some(motivo) = disparar else {
                compactar(&spool, &mut item);
                relatorio.esperando += 1;
                continue;
            };
            let rodada = self.revisar_item(&item, motivo, &config, agora);
            self.registrar_rodada(&rodada);
            if rodada.esgotou {
                esgotou = true;
                compactar(&spool, &mut item);
                *self
                    .pausado_ate
                    .lock()
                    .unwrap_or_else(PoisonError::into_inner) =
                    Some(agora + Intervalo::from_std(PAUSA_APOS_FALHA).unwrap_or_default());
                self.notificar(
                    "Revisor em segundo plano sem conta disponível",
                    format!(
                        "Todas as contas da fila falharam ({}). A sessão continua na fila e será revisada depois; confira a aba Worker & Contas da tela Aprendizado.",
                        rodada
                            .tentativas
                            .iter()
                            .map(|t| format!("{}: {}", t.conta, t.resultado))
                            .collect::<Vec<_>>()
                            .join(", ")
                    ),
                    "erro",
                    Some(&item),
                );
            } else {
                self.consumir(&item, &mut estado, true);
            }
            relatorio.rodadas.push(rodada);
        }
        self.gravar_estado(&estado);
        self.rodando.store(false, Ordering::SeqCst);
        relatorio
    }

    /// Tira o item do spool e atualiza o estado da sessão (revisada ou descartada).
    fn consumir(
        &self,
        item: &ItemFila,
        estado: &mut BTreeMap<String, EstadoSessao>,
        revisado: bool,
    ) {
        for arquivo in &item.arquivos {
            let _ = fs::remove_file(arquivo);
        }
        let chave = item.chave();
        if item.fim_sessao {
            estado.remove(&chave);
            esquecer_contadores(&self.dep.pasta_dados, &item.agente, &item.sessao);
        } else if revisado {
            let anterior = estado.get(&chave).cloned().unwrap_or_default();
            estado.insert(
                chave,
                EstadoSessao {
                    turnos: item.turnos.max(anterior.turnos),
                    ferramentas: item.ferramentas.max(anterior.ferramentas),
                    revisado_em: momento(Utc::now()),
                },
            );
        }
    }

    fn alvo_memoria(&self, escopo: Escopo, cwd: Option<&str>) -> Result<AlvoMemoria, String> {
        let cofre = &self.dep.cofre;
        match escopo {
            Escopo::Usuario => Ok(alvo_usuario(cofre)),
            Escopo::Global => Ok(alvo_global(cofre)),
            Escopo::Projeto => {
                alvo_projeto(cofre, None, cwd.map(Path::new)).map_err(|e| e.to_string())
            }
        }
    }

    fn escopo_skill(&self, no_repositorio: bool, cwd: Option<&str>) -> Result<EscopoSkill, String> {
        if no_repositorio {
            EscopoSkill::de_args(Some("repo"), cwd)
        } else {
            Ok(EscopoSkill::Global)
        }
    }

    fn linhas_da_sessao(&self, item: &ItemFila) -> Vec<String> {
        let mut msgs = self
            .dep
            .recall
            .mensagens_da_sessao(&item.sessao, MENSAGENS_DIGEST);
        if msgs.is_empty() {
            let _ = self.dep.recall.indexar();
            msgs = self
                .dep
                .recall
                .mensagens_da_sessao(&item.sessao, MENSAGENS_DIGEST);
        }
        if !msgs.is_empty() {
            return digest::linhas_de_mensagens(&msgs);
        }
        item.transcript_path
            .as_deref()
            .map(|t| digest::linhas_de_transcript(Path::new(t)))
            .unwrap_or_default()
    }

    fn inventario(&self, cwd: Option<&str>) -> String {
        let orcamentos = carregar_config(&self.dep.pasta_dados).orcamentos;
        let mut escopos = Vec::new();
        for escopo in Escopo::TODOS {
            if escopo == Escopo::Projeto && cwd.is_none() {
                continue;
            }
            if let Ok(alvo) = self.alvo_memoria(escopo, cwd) {
                if let Ok(e) = estado(&alvo, orcamentos.de(escopo), true) {
                    escopos.push(e);
                }
            }
        }
        let mut skills = self.dep.skills.listar(&EscopoSkill::Global, false);
        if let Ok(repo) = self.escopo_skill(true, cwd) {
            skills.extend(self.dep.skills.listar(&repo, false));
        }
        digest::montar_inventario(&escopos, &skills)
    }

    /// Revisa um item: resumo, CLI com failover, validação e aplicação.
    fn revisar_item(
        self: &Arc<Self>,
        item: &ItemFila,
        motivo: Motivo,
        config: &ConfigRevisor,
        agora: DateTime<Utc>,
    ) -> RelatorioRodada {
        let mut rel = RelatorioRodada {
            rodada: uuid::Uuid::new_v4().to_string(),
            momento: momento(agora),
            agente: item.agente.clone(),
            sessao: item.sessao.clone(),
            motivo: serde_json::to_value(motivo)
                .ok()
                .and_then(|v| v.as_str().map(str::to_string))
                .unwrap_or_default(),
            ..Default::default()
        };
        let cwd = item.cwd.as_deref().filter(|c| Path::new(c).is_absolute());
        let redator = self.dep.servicos.redator();
        let linhas = self.linhas_da_sessao(item);
        if linhas.is_empty() {
            rel.erro = Some("a sessão não tem conteúdo legível para revisar".to_string());
            return rel;
        }
        let resumo = digest::montar_digest(&linhas, digest::LIMITE_DIGEST, redator.as_ref());
        let prompt = digest::montar_prompt(&self.inventario(cwd), &resumo, cwd.is_some());
        let contas = fila_efetiva(&config.contas);
        let _ = garantir_pasta(&self.pasta);
        let pedido = PedidoCli {
            prompt: &prompt,
            pasta_trabalho: &self.pasta,
            timeout: Duration::from_secs(config.timeout_cli_seg),
        };
        let resposta = executar_fila(self.dep.executor.as_ref(), &contas, &pedido, &|t| {
            self.redigir(t)
        });
        rel.tentativas = resposta.tentativas;
        rel.conta = resposta.conta;
        let Some(texto) = resposta.texto else {
            rel.esgotou = true;
            rel.erro = Some(if contas.is_empty() {
                "nenhuma conta ativa na fila do Revisor".to_string()
            } else {
                "todas as contas da fila falharam".to_string()
            });
            return rel;
        };
        let bruta = match interpretar(&texto) {
            Ok(b) => b,
            Err(e) => {
                rel.erro = Some(format!("resposta recusada: {e}"));
                self.notificar(
                    "Revisor em segundo plano",
                    format!("A resposta da CLI não veio no formato JSON esperado; nada foi aplicado ({e})."),
                    "aviso",
                    Some(item),
                );
                return rel;
            }
        };
        let proposta = validar(bruta, cwd.is_some());
        rel.resumo = proposta.resumo.clone();
        rel.recusadas = proposta.recusadas.clone();
        for m in &proposta.memoria {
            self.aplicar_memoria(m, item, cwd, &mut rel);
        }
        for s in &proposta.skills {
            self.aplicar_skill(s, item, cwd, &mut rel);
        }
        if !rel.aplicadas.is_empty() || !rel.pendentes.is_empty() {
            let mut msg = format!(
                "{} mudança(s) aplicada(s) na Memória curada e nas Skills aprendidas",
                rel.aplicadas.len()
            );
            if !rel.pendentes.is_empty() {
                msg.push_str(&format!(
                    "; {} remoção(ões) aguardando aprovação",
                    rel.pendentes.len()
                ));
            }
            msg.push_str(". Desfaça em Aprendizado > Histórico & Rollback.");
            self.notificar("Revisor em segundo plano", msg, "sucesso", Some(item));
        }
        rel
    }

    fn aplicar_memoria(
        self: &Arc<Self>,
        m: &MutacaoMemoria,
        item: &ItemFila,
        cwd: Option<&str>,
        rel: &mut RelatorioRodada,
    ) {
        let rotulo = format!("memória {}", m.escopo.id());
        let alvo = match self.alvo_memoria(m.escopo, cwd) {
            Ok(a) => a,
            Err(e) => {
                rel.recusadas.push(Recusa {
                    item: rotulo,
                    motivo: e,
                });
                return;
            }
        };
        if m.destrutiva {
            let (acao, trecho) = match &m.operacao {
                Operacao::Remover { trecho } => ("remove", trecho.clone()),
                Operacao::Corrigir { antigo, .. } => ("patch", antigo.clone()),
                Operacao::Adicionar { .. } => return,
            };
            match entrada_com_trecho(&alvo, &trecho) {
                Ok(entrada) => {
                    let pendente = PendenteRevisor {
                        id: format!("revisor-{}", uuid::Uuid::new_v4().simple()),
                        criado_em: momento(Utc::now()),
                        rodada: rel.rodada.clone(),
                        agente: item.agente.clone(),
                        sessao: item.sessao.clone(),
                        alvo: alvo.relativo.clone(),
                        resumo: format!(
                            "Remover da {} ({}): \"{}\"",
                            rotulo,
                            alvo.relativo,
                            entrada.chars().take(160).collect::<String>()
                        ),
                        motivo: m.motivo.clone(),
                        hash_alvo: hash_de(entrada.as_bytes()),
                        operacao: OperacaoPendente::Memoria {
                            escopo: m.escopo.id().to_string(),
                            repo: cwd.map(str::to_string),
                            acao: acao.to_string(),
                            trecho,
                        },
                    };
                    self.enviar_para_aprovacao(pendente, rel);
                }
                Err(e) => rel.recusadas.push(Recusa {
                    item: rotulo,
                    motivo: e.to_string(),
                }),
            }
            return;
        }
        let orcamento = carregar_config(&self.dep.pasta_dados)
            .orcamentos
            .de(m.escopo);
        let acao = match m.operacao {
            Operacao::Adicionar { .. } => "add",
            Operacao::Corrigir { .. } => "patch",
            Operacao::Remover { .. } => "remove",
        };
        let redator = self.dep.servicos.redator();
        match self.dep.memoria.mutar_na_rodada(
            &alvo,
            orcamento,
            std::slice::from_ref(&m.operacao),
            ORIGEM_REVISOR,
            acao,
            redator.as_ref(),
            Some(&rel.rodada),
        ) {
            Ok(ResultadoMutacao::Aplicada {
                aplicadas,
                registro,
                ..
            }) => {
                rel.aplicadas.push(format!(
                    "{} ({}): {}",
                    rotulo,
                    alvo.relativo,
                    aplicadas.join("; ")
                ));
                rel.mutacoes.push(registro);
            }
            Ok(ResultadoMutacao::SemMudanca { .. }) => {}
            Ok(ResultadoMutacao::Estouro { excesso, .. }) => rel.recusadas.push(Recusa {
                item: rotulo,
                motivo: format!("orçamento estourado em {excesso} caracteres"),
            }),
            Err(e) => rel.recusadas.push(Recusa {
                item: rotulo,
                motivo: e.to_string(),
            }),
        }
    }

    fn aplicar_skill(
        self: &Arc<Self>,
        s: &MutacaoSkill,
        item: &ItemFila,
        cwd: Option<&str>,
        rel: &mut RelatorioRodada,
    ) {
        let rotulo = format!("skill {} {}", s.pedido.nome, s.pedido.acao);
        let escopo = match self.escopo_skill(s.no_repositorio, cwd) {
            Ok(e) => e,
            Err(motivo) => {
                rel.recusadas.push(Recusa {
                    item: rotulo,
                    motivo,
                });
                return;
            }
        };
        let pasta = self.dep.skills.pasta_canonica(&escopo).join(&s.pedido.nome);
        if s.destrutiva {
            let hash = match s.pedido.acao.as_str() {
                "remove_file" => {
                    let arquivo = s.pedido.arquivo.as_deref().unwrap_or("");
                    match fs::read(pasta.join(arquivo)) {
                        Ok(b) => hash_de(&b),
                        Err(_) => {
                            rel.recusadas.push(Recusa {
                                item: rotulo,
                                motivo: "o arquivo não existe na skill".to_string(),
                            });
                            return;
                        }
                    }
                }
                _ => {
                    if !pasta.join(ARQUIVO_SKILL).is_file() {
                        rel.recusadas.push(Recusa {
                            item: rotulo,
                            motivo: "a skill não existe".to_string(),
                        });
                        return;
                    }
                    hash_da_skill(&pasta)
                }
            };
            let repo = match &escopo {
                EscopoSkill::Repositorio(r) => Some(r.display().to_string()),
                EscopoSkill::Global => None,
            };
            let pendente = PendenteRevisor {
                id: format!("revisor-{}", uuid::Uuid::new_v4().simple()),
                criado_em: momento(Utc::now()),
                rodada: rel.rodada.clone(),
                agente: item.agente.clone(),
                sessao: item.sessao.clone(),
                alvo: format!("skill {} ({})", s.pedido.nome, escopo.id()),
                resumo: match s.pedido.acao.as_str() {
                    "archive" => format!("Arquivar a skill {} ({})", s.pedido.nome, escopo.id()),
                    _ => format!(
                        "Remover {} da skill {} ({})",
                        s.pedido.arquivo.as_deref().unwrap_or(""),
                        s.pedido.nome,
                        escopo.id()
                    ),
                },
                motivo: s.motivo.clone(),
                hash_alvo: hash,
                operacao: OperacaoPendente::Skill {
                    repo,
                    acao: s.pedido.acao.clone(),
                    nome: s.pedido.nome.clone(),
                    arquivo: s.pedido.arquivo.clone(),
                },
            };
            self.enviar_para_aprovacao(pendente, rel);
            return;
        }
        let sessao = format!("{ORIGEM_REVISOR}|{}", rel.rodada);
        if s.pedido.acao != "create" {
            let _ = self.dep.skills.registrar_leitura_interna(
                &sessao,
                &escopo,
                &s.pedido.nome,
                s.pedido.arquivo.as_deref(),
            );
        }
        let pedido = PedidoSkill {
            rodada: Some(rel.rodada.clone()),
            ..s.pedido.clone()
        };
        match self
            .dep
            .skills
            .mutar(ORIGEM_REVISOR, &sessao, &escopo, &pedido)
        {
            Ok(valor) => {
                rel.aplicadas.push(format!("{rotulo} ({})", escopo.id()));
                if let Some(ids) = valor.get("mutations").and_then(|m| m.as_array()) {
                    rel.mutacoes
                        .extend(ids.iter().filter_map(|i| i.as_str().map(str::to_string)));
                }
            }
            Err(motivo) => rel.recusadas.push(Recusa {
                item: rotulo,
                motivo,
            }),
        }
    }

    // ----------------------------------------------------------------------------------------
    // Aprovações
    // ----------------------------------------------------------------------------------------

    fn enviar_para_aprovacao(
        self: &Arc<Self>,
        pendente: PendenteRevisor,
        rel: &mut RelatorioRodada,
    ) {
        if let Err(e) = self.pendentes.acrescentar(pendente.clone()) {
            rel.recusadas.push(Recusa {
                item: pendente.resumo,
                motivo: format!("não foi possível guardar a pendência: {e}"),
            });
            return;
        }
        rel.pendentes.push(pendente.id.clone());
        self.pedir_aprovacao(pendente);
    }

    /// Recoloca na fila de Aprovações as pendências gravadas (depois de reiniciar o app).
    pub fn retomar_aprovacoes(self: &Arc<Self>) {
        for pendente in self.pendentes.listar() {
            self.pedir_aprovacao(pendente);
        }
    }

    fn pedir_aprovacao(self: &Arc<Self>, pendente: PendenteRevisor) {
        let Some(aprovacoes) = self.dep.aprovacoes.clone() else {
            return;
        };
        if aprovacoes.pendentes().iter().any(|p| p.id == pendente.id) {
            return;
        }
        let pedido = PedidoAprovacao {
            id: pendente.id.clone(),
            tool: TOOL_APROVACAO.to_string(),
            agente: "Revisor em segundo plano".to_string(),
            sessao: pendente.sessao.clone(),
            projeto: None,
            resumo_args: self.redigir(&format!(
                "{}{}",
                pendente.resumo,
                if pendente.motivo.trim().is_empty() {
                    String::new()
                } else {
                    format!(" Motivo: {}", pendente.motivo)
                }
            )),
            criado_em: pendente.criado_em.clone(),
        };
        let fraco = Arc::downgrade(self);
        let _ = std::thread::Builder::new()
            .name("aprendizado-revisor-aprovacao".to_string())
            .spawn(move || {
                let Ok(rt) = tokio::runtime::Builder::new_current_thread()
                    .enable_time()
                    .build()
                else {
                    return;
                };
                let decisao = rt.block_on(aprovacoes.pedir(pedido, ESPERA_APROVACAO));
                if let Some(revisor) = fraco.upgrade() {
                    let _ = revisor
                        .decidir_pendente(&pendente.id, decisao == DecisaoAprovacao::Aprovado);
                }
            });
    }

    /// Decide uma pendência: aprovada, confere o alvo travado e aplica; recusada (ou expirada),
    /// descarta sem aplicar. Devolve o resumo do que aconteceu.
    pub fn decidir_pendente(&self, id: &str, aprovar: bool) -> Result<String, String> {
        let pendente = self
            .pendentes
            .retirar(id)
            .ok_or_else(|| format!("a pendência {id} não existe mais"))?;
        if !aprovar {
            return Ok(format!("Recusado: {}", pendente.resumo));
        }
        let resultado = self.aplicar_pendente(&pendente);
        let (titulo, tipo) = match &resultado {
            Ok(_) => ("Remoção aprovada e aplicada", "sucesso"),
            Err(_) => ("Remoção aprovada não foi aplicada", "aviso"),
        };
        let mensagem = match &resultado {
            Ok(m) | Err(m) => m.clone(),
        };
        if let Some(alca) = &self.dep.notificacoes {
            alca.emitir(NotificacaoApp {
                id: format!("revisor-{}", uuid::Uuid::new_v4().simple()),
                titulo: titulo.to_string(),
                mensagem: self.redigir(&mensagem),
                tipo: tipo.to_string(),
                agente: "Revisor em segundo plano".to_string(),
                sessao: pendente.sessao.clone(),
                criado_em: Utc::now().to_rfc3339(),
            });
        }
        resultado
    }

    fn aplicar_pendente(&self, p: &PendenteRevisor) -> Result<String, String> {
        const MUDOU: &str = "o alvo mudou desde a proposta (alvo travado); nada foi aplicado";
        match &p.operacao {
            OperacaoPendente::Memoria {
                escopo,
                repo,
                acao,
                trecho,
            } => {
                let escopo = Escopo::de_texto(escopo).ok_or("escopo inválido na pendência")?;
                let alvo = self.alvo_memoria(escopo, repo.as_deref())?;
                let entrada = entrada_com_trecho(&alvo, trecho).map_err(|_| MUDOU.to_string())?;
                if hash_de(entrada.as_bytes()) != p.hash_alvo {
                    return Err(MUDOU.to_string());
                }
                let operacao = if acao == "patch" {
                    Operacao::Corrigir {
                        antigo: trecho.clone(),
                        novo: String::new(),
                    }
                } else {
                    Operacao::Remover {
                        trecho: trecho.clone(),
                    }
                };
                let orcamento = carregar_config(&self.dep.pasta_dados).orcamentos.de(escopo);
                let redator = self.dep.servicos.redator();
                match self
                    .dep
                    .memoria
                    .mutar_na_rodada(
                        &alvo,
                        orcamento,
                        &[operacao],
                        ORIGEM_REVISOR,
                        acao,
                        redator.as_ref(),
                        Some(&p.rodada),
                    )
                    .map_err(|e| e.to_string())?
                {
                    ResultadoMutacao::Aplicada { .. } => Ok(format!("Aplicado: {}", p.resumo)),
                    _ => Err("nada mudou na memória".to_string()),
                }
            }
            OperacaoPendente::Skill {
                repo,
                acao,
                nome,
                arquivo,
            } => {
                let escopo = match repo {
                    Some(r) => EscopoSkill::de_args(Some("repo"), Some(r))?,
                    None => EscopoSkill::Global,
                };
                let pasta = self.dep.skills.pasta_canonica(&escopo).join(nome);
                let hash = if acao == "remove_file" {
                    fs::read(pasta.join(arquivo.as_deref().unwrap_or("")))
                        .map(|b| hash_de(&b))
                        .map_err(|_| MUDOU.to_string())?
                } else {
                    hash_da_skill(&pasta)
                };
                if hash != p.hash_alvo {
                    return Err(MUDOU.to_string());
                }
                let sessao = format!("{ORIGEM_REVISOR}|{}", p.id);
                let leitura = if acao == "remove_file" {
                    arquivo.as_deref()
                } else {
                    None
                };
                self.dep
                    .skills
                    .registrar_leitura_interna(&sessao, &escopo, nome, leitura)?;
                let pedido = PedidoSkill {
                    acao: acao.clone(),
                    nome: nome.clone(),
                    arquivo: arquivo.clone(),
                    rodada: Some(p.rodada.clone()),
                    ..Default::default()
                };
                self.dep
                    .skills
                    .mutar(ORIGEM_REVISOR, &sessao, &escopo, &pedido)
                    .map(|_| format!("Aplicado: {}", p.resumo))
            }
        }
    }
}

/// Verdadeiro quando este processo é um subprocesso do Revisor (as tools não se reenfileiram).
pub fn subprocesso_do_revisor() -> bool {
    captura::dentro_do_revisor()
}
