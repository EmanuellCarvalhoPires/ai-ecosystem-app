//! Implementação do módulo nativo `ai-log-manager` (`ModuloNativo`), rotas, thread de trabalho e Inspector.

use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{mpsc, Arc, Mutex, PoisonError};
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant};

use ai_ecosystem_core::catalogo::ToolCatalogo;
use ai_ecosystem_core::config::{Config, ConfigLogs, ModoLogs};
use ai_ecosystem_core::erros::Resultado;
use ai_ecosystem_core::integracao::pasta_pessoal;
use ai_ecosystem_core::mcp::Futuro;
use ai_ecosystem_core::nativos::{ContextoModulo, ModuloNativo};
use ai_ecosystem_core::pastas::pasta_spool;
use ai_ecosystem_core::rotas::Destino;
use ai_ecosystem_core::spool::consumir as consumir_spool;
use ai_ecosystem_core::uso::{Chamada, Diferenca};
use chrono::{DateTime, SecondsFormat, Utc};
use serde_json::{json, Value};

use crate::antigravity_sync::{homes_antigravity, sincronizar_antigravity};
use crate::checkpoints::Checkpoints;
use crate::grok::{pasta_projetos_grok, sincronizar_grok, AlvoGrok};
use crate::motor::{
    ConfigMotor, EventoMotor, Motor, OpcoesSync, RelatorioReconciliacao, StatusSync,
};
use crate::observador::{AlvosObservador, Mensagem, ObservadorLogs};
use crate::projetos::RastreadorProjetos;
use crate::sombra;
use crate::{
    ARQUIVO_CHECKPOINTS, ARQUIVO_CHECKPOINTS_SOMBRA, CAMINHO_CHECKPOINTS_PLUGIN, MODULO,
    PASTA_LOGS, PASTA_SOMBRA,
};

const INTERVALO_RECV_TRABALHO: Duration = Duration::from_secs(60);
const INTERVALO_TURNO_PARADO: Duration = Duration::from_secs(5 * 60);

enum ComandoTrabalho {
    Mensagem(Mensagem),
    ReconciliarSincrono {
        forcar: bool,
        resposta: mpsc::Sender<RelatorioReconciliacao>,
    },
}

struct HandleAtivo {
    motor: Arc<Motor>,
    tx: mpsc::Sender<ComandoTrabalho>,
    observando: Arc<AtomicBool>,
    saida: PathBuf,
}

struct TrabalhadorAtivo {
    tx: mpsc::Sender<ComandoTrabalho>,
    observador: Option<ObservadorLogs>,
    thread: Option<JoinHandle<()>>,
}

impl TrabalhadorAtivo {
    fn parar(mut self) {
        if let Some(obs) = self.observador.take() {
            obs.parar();
        }
        let _ = self.tx.send(ComandoTrabalho::Mensagem(Mensagem::Parar));
        if let Some(handle) = self.thread.take() {
            let _ = handle.join();
        }
    }
}

struct EstadoInterno {
    rota: Destino,
    modo: ModoLogs,
    ativo: Option<HandleAtivo>,
}

/// Módulo nativo de gerenciamento automático de logs (`ai-log-manager`).
pub struct ModuloLogs {
    ctx: ContextoModulo,
    pasta_pessoal: PathBuf,
    transicao: Mutex<()>,
    estado: Mutex<EstadoInterno>,
    trabalhador: Mutex<Option<TrabalhadorAtivo>>,
    ultimo_erro: Arc<Mutex<Option<String>>>,
}

impl ModuloLogs {
    /// Abre o módulo usando a pasta pessoal padrão do sistema operacional.
    pub fn abrir(ctx: &ContextoModulo) -> Resultado<Arc<Self>> {
        Self::abrir_com_pessoal(ctx, pasta_pessoal())
    }

    /// Abre o módulo informando explicitamente a pasta pessoal (útil para testes isolados).
    pub fn abrir_com_pessoal(ctx: &ContextoModulo, pasta_pessoal: PathBuf) -> Resultado<Arc<Self>> {
        let (cfg_logs, erro_cfg) = carregar_config_logs(&ctx.pasta_dados);
        Ok(Arc::new(Self {
            ctx: ctx.clone(),
            pasta_pessoal,
            transicao: Mutex::new(()),
            estado: Mutex::new(EstadoInterno {
                rota: Destino::Servico,
                modo: cfg_logs.modo,
                ativo: None,
            }),
            trabalhador: Mutex::new(None),
            ultimo_erro: Arc::new(Mutex::new(erro_cfg)),
        }))
    }

    /// Executa uma reconciliação imediata na thread de trabalho e devolve o relatório.
    pub fn reconciliar_agora(&self, forcar: bool) -> RelatorioReconciliacao {
        let tx = {
            let guarda = self.estado.lock().unwrap_or_else(PoisonError::into_inner);
            guarda.ativo.as_ref().map(|h| h.tx.clone())
        };
        let Some(tx) = tx else {
            return RelatorioReconciliacao::default();
        };

        let (tx_resp, rx_resp) = mpsc::channel();
        if tx
            .send(ComandoTrabalho::ReconciliarSincrono {
                forcar,
                resposta: tx_resp,
            })
            .is_err()
        {
            return RelatorioReconciliacao::default();
        }
        rx_resp.recv().unwrap_or_default()
    }

    fn parar_atual(&self) {
        {
            let mut guarda = self.estado.lock().unwrap_or_else(PoisonError::into_inner);
            guarda.ativo = None;
        }
        let antigo = {
            let mut guarda = self
                .trabalhador
                .lock()
                .unwrap_or_else(PoisonError::into_inner);
            guarda.take()
        };
        if let Some(trabalhador) = antigo {
            trabalhador.parar();
        }
    }

    fn registrar_erro(&self, msg: impl Into<String>) {
        let mut guarda = self
            .ultimo_erro
            .lock()
            .unwrap_or_else(PoisonError::into_inner);
        *guarda = Some(msg.into());
    }

    fn limpar_erro(&self) {
        let mut guarda = self
            .ultimo_erro
            .lock()
            .unwrap_or_else(PoisonError::into_inner);
        *guarda = None;
    }

    fn subir_rota(&self, destino: Destino) {
        self.parar_atual();
        self.limpar_erro();

        let (config_logs, erro_cfg) = carregar_config_logs(&self.ctx.pasta_dados);
        if let Some(err) = erro_cfg {
            self.registrar_erro(err);
        }

        {
            let mut guarda = self.estado.lock().unwrap_or_else(PoisonError::into_inner);
            guarda.rota = destino;
            guarda.modo = config_logs.modo;
        }

        if destino == Destino::Plugin {
            return;
        }

        let (saida, caminho_cp, importar_plugin) = match destino {
            Destino::Sombra => (
                self.ctx.pasta_dados.join(PASTA_SOMBRA),
                self.ctx
                    .pasta_dados
                    .join(PASTA_LOGS)
                    .join(ARQUIVO_CHECKPOINTS_SOMBRA),
                false,
            ),
            Destino::Servico => (
                self.ctx.pasta_cofre.clone(),
                self.ctx
                    .pasta_dados
                    .join(PASTA_LOGS)
                    .join(ARQUIVO_CHECKPOINTS),
                true,
            ),
            Destino::Plugin => unreachable!(),
        };

        let existir_antes = caminho_cp.exists();
        let (mut checkpoints, aviso_cp) = Checkpoints::carregar(&caminho_cp);
        if let Some(aviso) = aviso_cp {
            self.registrar_erro(aviso);
        }

        if importar_plugin && !existir_antes {
            let caminho_plugin = self.ctx.pasta_cofre.join(CAMINHO_CHECKPOINTS_PLUGIN);
            if caminho_plugin.is_file() {
                match checkpoints.importar_do_plugin(&caminho_plugin) {
                    Ok(_) => {
                        if let Err(err) = checkpoints.salvar() {
                            self.registrar_erro(format!(
                                "Falha ao salvar checkpoints importados do plugin: {err}"
                            ));
                        }
                    }
                    Err(err) => {
                        self.registrar_erro(format!(
                            "Falha ao importar checkpoints do plugin: {err}"
                        ));
                    }
                }
            }
        }

        let tem_pendente = Arc::new(AtomicBool::new(tem_turno_pendente(&checkpoints)));
        let pasta_claude = config_logs
            .pasta_claude
            .clone()
            .unwrap_or_else(|| self.pasta_pessoal.join(".claude"));
        let homes = homes_antigravity(&self.pasta_pessoal);

        let rastreador = RastreadorProjetos::novo(
            self.ctx.pasta_cofre.clone(),
            config_logs.pastas_acompanhadas.clone(),
        );
        let cfg_motor = ConfigMotor {
            cofre: self.ctx.pasta_cofre.clone(),
            saida: saida.clone(),
            pasta_claude: pasta_claude.clone(),
            modo: config_logs.modo,
            config: config_logs.clone(),
            ..ConfigMotor::default()
        };

        let motor = Arc::new(Motor::novo(cfg_motor, checkpoints, rastreador));
        motor.definir_observador(criar_observador_motor(
            Arc::clone(&self.ctx.servicos),
            self.ctx.pasta_cofre.clone(),
            saida.clone(),
            destino == Destino::Sombra,
            Arc::clone(&tem_pendente),
            Arc::clone(&self.ultimo_erro),
        ));

        let (tx, rx) = mpsc::channel::<ComandoTrabalho>();
        let _ = tx.send(ComandoTrabalho::Mensagem(Mensagem::Reconciliar {
            forcar: false,
        }));
        let _ = tx.send(ComandoTrabalho::Mensagem(Mensagem::Spool));
        let _ = tx.send(ComandoTrabalho::Mensagem(Mensagem::Antigravity(None)));
        let _ = tx.send(ComandoTrabalho::Mensagem(Mensagem::Grok));

        let observador = if config_logs.observar_arquivos {
            let alvos = AlvosObservador {
                projetos_claude: pasta_claude.join("projects"),
                homes_antigravity: homes.clone(),
                spool: pasta_spool(&self.ctx.pasta_dados),
            };
            let tx_obs = tx.clone();
            Some(ObservadorLogs::iniciar(
                alvos,
                Duration::from_secs(config_logs.debounce_segundos),
                Box::new(move |msg| {
                    let _ = tx_obs.send(ComandoTrabalho::Mensagem(msg));
                }),
            ))
        } else {
            None
        };

        let observando = observador
            .as_ref()
            .map(ObservadorLogs::flag_ativo)
            .unwrap_or_else(|| Arc::new(AtomicBool::new(false)));

        let ctx_worker = ContextoTrabalhador {
            motor: Arc::clone(&motor),
            pasta_dados: self.ctx.pasta_dados.clone(),
            pasta_pessoal: self.pasta_pessoal.clone(),
            homes_iniciais: homes,
            caminho_checkpoints: caminho_cp,
            tem_pendente,
            ultimo_erro: Arc::clone(&self.ultimo_erro),
        };

        let thread = thread::Builder::new()
            .name("ai-logs-trabalho".to_string())
            .spawn(move || loop_trabalhador(rx, ctx_worker))
            .ok();

        if thread.is_none() {
            if let Some(obs) = observador {
                obs.parar();
            }
            self.registrar_erro("Falha ao iniciar thread de trabalho de logs");
            return;
        }

        {
            let mut guarda = self.estado.lock().unwrap_or_else(PoisonError::into_inner);
            guarda.ativo = Some(HandleAtivo {
                motor,
                tx: tx.clone(),
                observando,
                saida,
            });
        }
        {
            let mut guarda = self
                .trabalhador
                .lock()
                .unwrap_or_else(PoisonError::into_inner);
            *guarda = Some(TrabalhadorAtivo {
                tx,
                observador,
                thread,
            });
        }
    }
}

impl Drop for ModuloLogs {
    fn drop(&mut self) {
        let _transicao = self
            .transicao
            .lock()
            .unwrap_or_else(PoisonError::into_inner);
        self.parar_atual();
    }
}

impl ModuloNativo for ModuloLogs {
    fn modulo(&self) -> &str {
        MODULO
    }

    fn tools(&self) -> Vec<ToolCatalogo> {
        Vec::new()
    }

    fn chamar<'a>(&'a self, tool: &'a str, _args: Value) -> Futuro<'a, Value> {
        let msg = format!(
            "O módulo '{MODULO}' não expõe tools (chamada '{tool}' não suportada; os logs são gerados automaticamente)."
        );
        Box::pin(async move {
            json!({
                "content": [{
                    "type": "text",
                    "text": msg
                }],
                "isError": true
            })
        })
    }

    fn estado(&self) -> Value {
        let (rota, modo, handle) = {
            let guarda = self.estado.lock().unwrap_or_else(PoisonError::into_inner);
            let handle = guarda.ativo.as_ref().map(|h| {
                (
                    Arc::clone(&h.motor),
                    h.observando.load(Ordering::Relaxed),
                    h.saida.to_string_lossy().into_owned(),
                )
            });
            (guarda.rota, guarda.modo, handle)
        };

        let (ativo, observando, rastreadas, ignoradas, ultima_ms, pasta_saida) = match handle {
            Some((motor, obs, saida)) => {
                let (r, i, ms) = motor.estatisticas();
                (true, obs, r, i, ms, Some(saida))
            }
            None => (false, false, 0usize, 0usize, 0u64, None),
        };

        let ultima_reconciliacao = if ultima_ms > 0 {
            DateTime::<Utc>::from_timestamp_millis(i64::try_from(ultima_ms).unwrap_or(i64::MAX))
                .map(|dt| Value::String(dt.to_rfc3339_opts(SecondsFormat::Secs, true)))
                .unwrap_or(Value::Null)
        } else {
            Value::Null
        };

        let ultimo_erro = self
            .ultimo_erro
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .clone();

        json!({
            "rota": nome_rota(rota),
            "ativo": ativo,
            "modo": nome_modo(modo),
            "observando": observando,
            "rastreadas": rastreadas,
            "ignoradas": ignoradas,
            "ultima_reconciliacao": ultima_reconciliacao,
            "ultimo_erro": ultimo_erro,
            "pasta_saida": pasta_saida,
        })
    }

    fn oculta_tools_do_plugin(&self) -> bool {
        true
    }

    fn rota_mudou(&self, destino: Destino) {
        let _transicao = self
            .transicao
            .lock()
            .unwrap_or_else(PoisonError::into_inner);
        let precisa_mudar = {
            let guarda = self.estado.lock().unwrap_or_else(PoisonError::into_inner);
            match destino {
                Destino::Plugin => guarda.rota != Destino::Plugin || guarda.ativo.is_some(),
                Destino::Sombra | Destino::Servico => {
                    guarda.rota != destino || guarda.ativo.is_none()
                }
            }
        };
        if !precisa_mudar {
            return;
        }
        self.subir_rota(destino);
    }
}

struct ContextoTrabalhador {
    motor: Arc<Motor>,
    pasta_dados: PathBuf,
    pasta_pessoal: PathBuf,
    homes_iniciais: Vec<PathBuf>,
    caminho_checkpoints: PathBuf,
    tem_pendente: Arc<AtomicBool>,
    ultimo_erro: Arc<Mutex<Option<String>>>,
}

fn loop_trabalhador(rx: mpsc::Receiver<ComandoTrabalho>, ctx: ContextoTrabalhador) {
    let mut ultima_verificacao_pendentes = Instant::now();

    loop {
        match rx.recv_timeout(INTERVALO_RECV_TRABALHO) {
            Ok(cmd) => {
                if !tratar_comando(cmd, &ctx) {
                    break;
                }
            }
            Err(mpsc::RecvTimeoutError::Timeout) => {}
            Err(mpsc::RecvTimeoutError::Disconnected) => break,
        }

        if ultima_verificacao_pendentes.elapsed() >= INTERVALO_TURNO_PARADO {
            ultima_verificacao_pendentes = Instant::now();
            if ctx.tem_pendente.load(Ordering::Relaxed) {
                let rel = executar_reconciliacao(&ctx, false);
                let _ = rel;
            }
        }
    }

    if let Err(err) = ctx.motor.salvar_checkpoints() {
        registrar_erro_arc(
            &ctx.ultimo_erro,
            format!("Erro ao salvar checkpoints: {err}"),
        );
    }
}

fn tratar_comando(cmd: ComandoTrabalho, ctx: &ContextoTrabalhador) -> bool {
    match cmd {
        ComandoTrabalho::Mensagem(Mensagem::Parar) => return false,
        ComandoTrabalho::Mensagem(Mensagem::Reconciliar { forcar }) => {
            let _ = executar_reconciliacao(ctx, forcar);
        }
        ComandoTrabalho::ReconciliarSincrono { forcar, resposta } => {
            let rel = executar_reconciliacao(ctx, forcar);
            let _ = resposta.send(rel);
        }
        ComandoTrabalho::Mensagem(Mensagem::Spool) => {
            let pasta = pasta_spool(&ctx.pasta_dados);
            for ev in consumir_spool(&pasta, Utc::now()) {
                // O transcript do Grok Build tem formato próprio: vai para o leitor dele.
                if ev.agente.as_deref() == Some("grok") {
                    let alvo = AlvoGrok {
                        id: ev.sessao.clone(),
                        cwd: ev.cwd.clone(),
                        transcript: ev.transcript_path.as_deref().map(PathBuf::from),
                    };
                    let _ = sincronizar_grok(
                        &ctx.motor,
                        &pasta_projetos_grok(&ctx.pasta_pessoal),
                        OpcoesSync::default(),
                        Some(&alvo),
                    );
                    continue;
                }
                let _ = ctx.motor.tratar_evento(
                    &ev.evento,
                    &ev.sessao,
                    ev.cwd.as_deref(),
                    ev.transcript_path.as_deref(),
                );
            }
            if let Err(err) = ctx.motor.salvar_checkpoints() {
                registrar_erro_arc(
                    &ctx.ultimo_erro,
                    format!("Erro ao salvar checkpoints: {err}"),
                );
            }
        }
        ComandoTrabalho::Mensagem(Mensagem::Transcript(caminho)) => {
            let _ = ctx
                .motor
                .sincronizar_transcript(&caminho, OpcoesSync::default());
            if let Err(err) = ctx.motor.salvar_checkpoints() {
                registrar_erro_arc(
                    &ctx.ultimo_erro,
                    format!("Erro ao salvar checkpoints: {err}"),
                );
            }
        }
        ComandoTrabalho::Mensagem(Mensagem::Grok) => {
            let _ = sincronizar_grok(
                &ctx.motor,
                &pasta_projetos_grok(&ctx.pasta_pessoal),
                OpcoesSync::default(),
                None,
            );
            if let Err(err) = ctx.motor.salvar_checkpoints() {
                registrar_erro_arc(
                    &ctx.ultimo_erro,
                    format!("Erro ao salvar checkpoints: {err}"),
                );
            }
        }
        ComandoTrabalho::Mensagem(Mensagem::Antigravity(so_id)) => {
            let homes_atuais = homes_antigravity(&ctx.pasta_pessoal);
            let lista = if homes_atuais.is_empty() {
                &ctx.homes_iniciais
            } else {
                &homes_atuais
            };
            let _ =
                sincronizar_antigravity(&ctx.motor, lista, OpcoesSync::default(), so_id.as_deref());
            if let Err(err) = ctx.motor.salvar_checkpoints() {
                registrar_erro_arc(
                    &ctx.ultimo_erro,
                    format!("Erro ao salvar checkpoints: {err}"),
                );
            }
        }
    }
    true
}

fn executar_reconciliacao(ctx: &ContextoTrabalhador, forcar: bool) -> RelatorioReconciliacao {
    let rel = ctx.motor.reconciliar(forcar);
    if let Some(ultimo) = rel.erros.last() {
        registrar_erro_arc(&ctx.ultimo_erro, ultimo.clone());
    }
    let (cp, _) = Checkpoints::carregar(&ctx.caminho_checkpoints);
    ctx.tem_pendente
        .store(tem_turno_pendente(&cp), Ordering::Relaxed);
    rel
}

fn criar_observador_motor(
    servicos: Arc<ai_ecosystem_core::compartilhado::ServicosCompartilhados>,
    cofre: PathBuf,
    saida: PathBuf,
    em_sombra: bool,
    tem_pendente: Arc<AtomicBool>,
    ultimo_erro: Arc<Mutex<Option<String>>>,
) -> Box<dyn Fn(&EventoMotor) + Send + Sync> {
    Box::new(move |ev: &EventoMotor| {
        if matches!(
            ev.resultado.status,
            StatusSync::Pendente
                | StatusSync::Criada
                | StatusSync::Atualizada
                | StatusSync::Observada
        ) {
            tem_pendente.store(true, Ordering::Relaxed);
        }

        if ev.resultado.status == StatusSync::Erro {
            let msg =
                ev.resultado.detalhe.clone().unwrap_or_else(|| {
                    format!("Erro ao sincronizar sessão {}", ev.resultado.sessao)
                });
            registrar_erro_arc(&ultimo_erro, msg);
        }

        if !matches!(
            ev.resultado.status,
            StatusSync::Criada | StatusSync::Atualizada | StatusSync::Erro
        ) {
            return;
        }

        let Some(reg) = servicos.registro() else {
            return;
        };

        let erro = if ev.resultado.status == StatusSync::Erro {
            Some(
                ev.resultado
                    .detalhe
                    .clone()
                    .unwrap_or_else(|| "Erro desconhecido na sincronização".to_string()),
            )
        } else {
            None
        };
        let destino = ev
            .resultado
            .nota
            .clone()
            .unwrap_or_else(|| ev.resultado.sessao.clone());

        reg.registrar(Chamada {
            momento: Utc::now(),
            agente: Some(ev.agente.as_str().to_string()),
            sessao: Some(ev.resultado.sessao.clone()),
            tool: "logs:sincronizar".to_string(),
            destino,
            duracao_ms: ev.duracao_ms,
            erro,
            bytes_resposta: 0,
        });

        if em_sombra
            && matches!(
                ev.resultado.status,
                StatusSync::Criada | StatusSync::Atualizada
            )
        {
            if let Some(ref nota_rel) = ev.resultado.nota {
                if let Some(dif) = sombra::comparar_com_cofre(&cofre, &saida, nota_rel) {
                    reg.registrar_diferenca(Diferenca {
                        momento: Utc::now(),
                        agente: Some(ev.agente.as_str().to_string()),
                        sessao: Some(ev.resultado.sessao.clone()),
                        tool: "logs:nota".to_string(),
                        args: nota_rel.clone(),
                        resumo: dif.resumo,
                        plugin: dif.cofre,
                        servico: dif.sombra,
                    });
                }
            }
        }
    })
}

fn registrar_erro_arc(alvo: &Mutex<Option<String>>, msg: String) {
    let mut guarda = alvo.lock().unwrap_or_else(PoisonError::into_inner);
    *guarda = Some(msg);
}

fn tem_turno_pendente(checkpoints: &Checkpoints) -> bool {
    checkpoints
        .todos()
        .any(|(_, cp)| cp.tem_turno_pendente == Some(true))
}

fn carregar_config_logs(pasta_dados: &Path) -> (ConfigLogs, Option<String>) {
    match Config::carregar(pasta_dados) {
        Ok(Some(cfg)) => (cfg.logs, None),
        Ok(None) => (ConfigLogs::default(), None),
        Err(err) => (ConfigLogs::default(), Some(err.to_string())),
    }
}

fn nome_rota(destino: Destino) -> &'static str {
    match destino {
        Destino::Plugin => "plugin",
        Destino::Sombra => "sombra",
        Destino::Servico => "servico",
    }
}

fn nome_modo(modo: ModoLogs) -> &'static str {
    match modo {
        ModoLogs::Ativo => "ativo",
        ModoLogs::Observar => "observar",
    }
}
