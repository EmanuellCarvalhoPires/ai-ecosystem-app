//! App Tauri do AI Ecosystem: janela, alças dos módulos nativos, ciclo de vida e comandos gerais.

use std::fmt::Display;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use ai_ecosystem_aprendizado::{AlcaAprendizado, FabricaAprendizado};
use ai_ecosystem_core::config::{
    self, ConfigAnimacoes, ConfigTemplates, SituacaoPastaProjeto, ValidacaoPasta,
};
use ai_ecosystem_core::nativos::{EstadoModuloNativo, FabricaModulo, PastasProjeto};
use ai_ecosystem_core::notificacoes::{AlcaNotificacoes, FabricaNotificacoes};
use ai_ecosystem_core::pastas;
use ai_ecosystem_core::servico::{EstadoServico, Servico};
use ai_ecosystem_core::ErroNucleo;
use ai_ecosystem_index::externas::EstadoPastaIndexada;
use ai_ecosystem_index::servico::{AlcaBusca, FabricaBusca};
use ai_ecosystem_kanban::{AlcaKanban, FabricaKanban};
use ai_ecosystem_logs::{AlcaLogs, FabricaLogs};
use ai_ecosystem_notas::{AlcaNotas, FabricaNotas};
use ai_ecosystem_scripts::{AlcaScripts, FabricaScripts};
use ai_ecosystem_vault::servico::{AlcaSegredos, FabricaSegredos};
use serde::Serialize;
use tauri::{AppHandle, Emitter, Manager, State, WindowEvent};
use tauri_plugin_notification::NotificationExt;
use tokio::sync::Mutex;

mod agentes;
mod agrupamentos;
mod aparencia;
mod aprendizado;
mod arquivos;
mod atualizacao;
mod bandeja;
mod barra_titulo;
mod busca;
mod chat_lateral;
mod construcao;
mod consultas;
mod dependencias;
mod ditado;
mod git;
mod graphify;
mod inspector;
mod kanban;
mod links;
mod modulos_catalogo;
mod navegacao;
mod notas;
mod relatorio;
mod segredos;
mod sessoes;
mod sticky_notes;

pub(crate) use bandeja::{emitir_estado_atual, sair_pela_bandeja};
pub(crate) use segredos::servico_segredos;

/// Evento que a interface escuta para saber que o estado mudou.
pub(crate) const EVENTO_ESTADO: &str = "estado-mudou";
/// Evento que avisa a interface de um pedido de aprovação novo.
const EVENTO_APROVACAO: &str = "aprovacao-pedida";
/// Evento que avisa a interface de uma notificação nativa enviada por um agente (AIE-235).
const EVENTO_NOTIFICACAO_APP: &str = "notificacao-app";
/// Evento que avisa a interface de uma proposta de edição de nota nova.
const EVENTO_PROPOSTA: &str = "proposta-pedida";
/// Evento que avisa a interface de um pedido de criação de segredo novo.
const EVENTO_SEGREDO_PEDIDO: &str = "segredo-pedido";
/// Evento que avisa a interface quando um documento `.7z` protegido entra na fila em memória.
const EVENTO_DOCUMENTO_GERADO: &str = "documento-gerado";
/// Evento que pede à interface para trocar de tela ("status", "inspector", "aprovacoes" ou "configuracoes").
pub(crate) const EVENTO_NAVEGAR: &str = "navegar";
/// Evento que avisa a interface de que a aparência (tema, modo, trechos) mudou.
pub(crate) const EVENTO_APARENCIA: &str = "aparencia-mudou";
/// Evento que avisa a interface de que arquivos do cofre mudaram.
const EVENTO_COFRE: &str = "cofre-mudou";
/// Evento emitido quando um agente inicia ou finaliza uma chamada MCP.
const EVENTO_TOOL_MCP: &str = "tool-mcp-evento";
/// Evento emitido quando as preferências de animações mudam nas Configurações.
const EVENTO_ANIMACOES_CONFIG: &str = "animacoes-config-mudou";
/// Evento que pede à interface para salvar as notas abertas antes de o app sair.
/// A interface responde com `sair_do_app` (tudo salvo) ou `cancelar_saida`.
pub(crate) const EVENTO_SALVAR_ANTES_DE_SAIR: &str = "salvar-antes-de-sair";
/// Rótulo da janela principal (tauri.conf.json).
const JANELA_PRINCIPAL: &str = "main";

/// Cache em memória das skills do Claude e Antigravity descobertas no disco para o cofre atual.
type CacheSkillsKanban =
    Arc<std::sync::Mutex<Option<(PathBuf, Vec<ai_ecosystem_kanban::skills::SkillDescoberta>)>>>;

/// Conjunto das alças dos módulos nativos registradas no serviço e compartilhadas pelos comandos.
pub(crate) struct AlcasModulos {
    pub(crate) busca: Arc<AlcaBusca>,
    pub(crate) segredos: Arc<AlcaSegredos>,
    pub(crate) kanban: Arc<AlcaKanban>,
    pub(crate) logs: Arc<AlcaLogs>,
    pub(crate) scripts: Arc<AlcaScripts>,
    pub(crate) notas: Arc<AlcaNotas>,
    pub(crate) notificacoes: Arc<AlcaNotificacoes>,
    pub(crate) aprendizado: Arc<AlcaAprendizado>,
}

impl AlcasModulos {
    /// Cria as alças vazias antes da abertura do serviço.
    pub(crate) fn novas() -> Self {
        Self {
            busca: AlcaBusca::nova(),
            segredos: AlcaSegredos::nova(),
            kanban: AlcaKanban::nova(),
            logs: AlcaLogs::nova(),
            scripts: AlcaScripts::nova(),
            notas: AlcaNotas::nova(),
            notificacoes: AlcaNotificacoes::nova(),
            aprendizado: AlcaAprendizado::nova(),
        }
    }

    /// Monta as fábricas na ordem esperada pelo `Servico` (incluindo Git nativo).
    fn fabricas(&self) -> Vec<Arc<dyn FabricaModulo>> {
        vec![
            Arc::new(FabricaBusca {
                alca: Arc::clone(&self.busca),
            }),
            Arc::new(FabricaSegredos {
                alca: Arc::clone(&self.segredos),
            }),
            Arc::new(FabricaLogs {
                alca: Arc::clone(&self.logs),
            }),
            Arc::new(FabricaScripts {
                alca: Arc::clone(&self.scripts),
            }),
            Arc::new(FabricaKanban {
                alca: Arc::clone(&self.kanban),
            }),
            Arc::new(FabricaNotas {
                alca: Arc::clone(&self.notas),
            }),
            Arc::new(FabricaNotificacoes {
                alca: Arc::clone(&self.notificacoes),
            }),
            Arc::new(ai_ecosystem_git::FabricaGit::default()),
            Arc::new(
                FabricaAprendizado::padrao(Arc::clone(&self.aprendizado))
                    .com_notificacoes(Arc::clone(&self.notificacoes)),
            ),
        ]
    }

    /// Conecta os avisos em tempo real do índice de busca e dos módulos nativos ao `AppHandle`.
    fn ligar_avisos(&self, app: &AppHandle, servico: &Servico, estado_git: &Arc<git::EstadoGit>) {
        // Mudança no cofre: registra o aviso ANTES de iniciar o serviço para nunca perder a
        // reconciliação inicial nem eventos imediatos.
        let alca_cofre = app.clone();
        let segredos_aviso = Arc::clone(&self.segredos);
        let estado_git_cofre = Arc::clone(estado_git);
        let pasta_cofre_git = servico.config().map(|c| c.pasta_cofre.clone());
        self.busca.definir_aviso(Arc::new(move |mudanca| {
            // Pacotes `.db` e notas de instância alimentam o catálogo de API: a tela mostra o
            // cache e recarrega em segundo plano na próxima abertura (AIE-52).
            if mudanca.tudo
                || mudanca
                    .caminhos
                    .iter()
                    .any(|c| c.ends_with(".db") || c.ends_with(".md"))
            {
                if let Some(serv) = segredos_aviso.servico() {
                    serv.marcar_catalogo_desatualizado();
                }
            }
            if let Some(ref pasta_cofre) = pasta_cofre_git {
                git::notificar_mudanca_cofre(
                    alca_cofre.clone(),
                    estado_git_cofre.clone(),
                    pasta_cofre.clone(),
                );
            }
            let _ = alca_cofre.emit(EVENTO_COFRE, mudanca.clone());
        }));

        // Eventos em tempo real das chamadas MCP para animações no Kanban e na pílula global.
        let alca_mcp = app.clone();
        servico.definir_aviso_tool_mcp(Some(Arc::new(move |evento| {
            let _ = alca_mcp.emit(EVENTO_TOOL_MCP, evento);
        })));

        // Notificação nativa de agente (AIE-235): exibe toast na interface e notificação do
        // Windows quando a janela não está em foco.
        let alca_notif_app = app.clone();
        self.notificacoes
            .definir_ouvinte(Arc::new(move |notificacao| {
                notificar_windows_se_fora_de_foco(
                    &alca_notif_app,
                    &notificacao.titulo,
                    &notificacao.mensagem,
                );
                let _ = alca_notif_app.emit(EVENTO_NOTIFICACAO_APP, notificacao);
            }));

        // Pedido de criação de segredo novo: avisa a interface e traz a janela para a frente.
        let alca_janela = app.clone();
        self.segredos
            .pedidos()
            .definir_aviso(Arc::new(move |pedido| {
                let _ = alca_janela.emit(EVENTO_SEGREDO_PEDIDO, pedido);
                mostrar_janela(&alca_janela);
            }));

        // Documento preenchido em `.7z` com senha temporária em memória: avisa a interface.
        let alca_entrega = app.clone();
        self.segredos
            .definir_aviso_entrega(Some(Arc::new(move |entrega| {
                let dto = agrupamentos::EntregaDocumentoDto::from(entrega);
                let _ = alca_entrega.emit(EVENTO_DOCUMENTO_GERADO, dto);
            })));

        // Proposta de edição nova: avisa a interface e traz a janela para a frente.
        let alca_proposta = app.clone();
        self.notas
            .propostas()
            .definir_aviso(Arc::new(move |proposta| {
                let _ = alca_proposta.emit(EVENTO_PROPOSTA, proposta.clone());
                mostrar_janela(&alca_proposta);
            }));
    }
}

/// Estado gerenciado pelo Tauri.
pub(crate) struct EstadoApp {
    pub(crate) servico: Mutex<Servico>,
    pub(crate) host_modulos: Arc<ai_ecosystem_core::modulos_opcionais::HostModulos>,
    pub(crate) alcas: AlcasModulos,
    pub(crate) skills_kanban: CacheSkillsKanban,
    pub(crate) menu: bandeja::MenuBandeja,
}

/// Mostra e foca a janela principal.
pub(crate) fn mostrar_janela(app: &AppHandle) {
    if let Some(janela) = app.get_webview_window(JANELA_PRINCIPAL) {
        let _ = janela.unminimize();
        let _ = janela.show();
        let _ = janela.set_focus();
    }
}

/// Envia uma notificação nativa do Windows quando a janela principal está oculta, minimizada ou
/// sem foco (AIE-235).
fn notificar_windows_se_fora_de_foco(app: &AppHandle, titulo: &str, corpo: &str) {
    let janela_visivel_e_focada = app
        .get_webview_window(JANELA_PRINCIPAL)
        .map(|janela| {
            let visivel = janela.is_visible().unwrap_or(false);
            let minimizada = janela.is_minimized().unwrap_or(false);
            let focada = janela.is_focused().unwrap_or(false);
            visivel && !minimizada && focada
        })
        .unwrap_or(false);
    if janela_visivel_e_focada {
        return;
    }
    if let Err(erro) = app
        .notification()
        .builder()
        .title(titulo)
        .body(corpo)
        .show()
    {
        eprintln!("ai-ecosystem-app: falha ao mostrar notificação do Windows: {erro}");
    }
}

/// Converte um erro no texto devolvido à interface.
pub(crate) fn texto(erro: impl Display) -> String {
    erro.to_string()
}

#[tauri::command]
async fn estado_app(estado: State<'_, EstadoApp>) -> Result<EstadoServico, String> {
    Ok(estado.servico.lock().await.estado())
}

#[tauri::command]
fn inspecionar_pasta(caminho: String) -> ValidacaoPasta {
    config::inspecionar_pasta_cofre(&PathBuf::from(caminho))
}

#[tauri::command]
async fn configurar(
    app: AppHandle,
    estado: State<'_, EstadoApp>,
    pasta_cofre: String,
    porta: u32,
    senha: String,
) -> Result<EstadoServico, String> {
    let novo = {
        let mut servico = estado.servico.lock().await;
        servico
            .configurar(PathBuf::from(pasta_cofre), porta, &senha)
            .await
            .map_err(|e| e.to_string())?;
        agentes::preparar_configuracao_inicial(&servico);
        servico.estado()
    };
    bandeja::avisar_mudanca(&app, &estado.menu, &novo);
    Ok(novo)
}

#[tauri::command]
async fn destravar(
    app: AppHandle,
    estado: State<'_, EstadoApp>,
    senha: String,
) -> Result<EstadoServico, String> {
    let novo = {
        let mut servico = estado.servico.lock().await;
        servico.destravar(&senha).await.map_err(|e| e.to_string())?;
        servico.estado()
    };
    bandeja::avisar_mudanca(&app, &estado.menu, &novo);
    Ok(novo)
}

#[tauri::command]
async fn travar(app: AppHandle, estado: State<'_, EstadoApp>) -> Result<EstadoServico, String> {
    let novo = {
        let mut servico = estado.servico.lock().await;
        servico.travar_segredos().await.map_err(|e| e.to_string())?;
        servico.estado()
    };
    bandeja::avisar_mudanca(&app, &estado.menu, &novo);
    Ok(novo)
}

#[tauri::command]
async fn estado_modulos_nativos(
    estado: State<'_, EstadoApp>,
) -> Result<Vec<EstadoModuloNativo>, String> {
    Ok(estado.servico.lock().await.estado_nativos())
}

#[tauri::command]
async fn reconstruir_indice_cofre(
    estado: State<'_, EstadoApp>,
) -> Result<Vec<EstadoModuloNativo>, String> {
    let alca = Arc::clone(&estado.alcas.busca);
    tokio::task::spawn_blocking(move || alca.reconstruir())
        .await
        .map_err(texto)??;
    Ok(estado.servico.lock().await.estado_nativos())
}

/// Estado de cada pasta indexada configurada: o do índice aberto ou "aguardando" (app travado ou
/// busca fora do app).
fn estados_pastas_indexadas(alca: &AlcaBusca, lista: &[PathBuf]) -> Vec<EstadoPastaIndexada> {
    let abertos = alca.estado_pastas_indexadas();
    lista
        .iter()
        .map(|pasta| {
            let caminho = pasta.display().to_string();
            abertos
                .as_ref()
                .and_then(|estados| estados.iter().find(|e| e.caminho == caminho).cloned())
                .unwrap_or_else(|| EstadoPastaIndexada::aguardando(pasta))
        })
        .collect()
}

/// Leva a lista gravada ao índice aberto (fora da thread do Tauri: parar uma pasta espera a
/// thread dela) e devolve os estados.
async fn aplicar_pastas_indexadas(
    alca: &Arc<AlcaBusca>,
    lista: Vec<PathBuf>,
) -> Result<Vec<EstadoPastaIndexada>, String> {
    let alca = Arc::clone(alca);
    tokio::task::spawn_blocking(move || {
        alca.definir_pastas_indexadas(&lista);
        estados_pastas_indexadas(&alca, &lista)
    })
    .await
    .map_err(texto)
}

#[tauri::command]
async fn pastas_indexadas(
    estado: State<'_, EstadoApp>,
) -> Result<Vec<EstadoPastaIndexada>, String> {
    let lista = estado
        .servico
        .lock()
        .await
        .pastas_indexadas()
        .map_err(texto)?;
    Ok(estados_pastas_indexadas(&estado.alcas.busca, &lista))
}

#[tauri::command]
async fn adicionar_pasta_indexada(
    estado: State<'_, EstadoApp>,
    caminho: String,
) -> Result<Vec<EstadoPastaIndexada>, String> {
    let lista = estado
        .servico
        .lock()
        .await
        .adicionar_pasta_indexada(&PathBuf::from(caminho))
        .map_err(texto)?;
    aplicar_pastas_indexadas(&estado.alcas.busca, lista).await
}

#[tauri::command]
async fn remover_pasta_indexada(
    estado: State<'_, EstadoApp>,
    caminho: String,
) -> Result<Vec<EstadoPastaIndexada>, String> {
    let lista = estado
        .servico
        .lock()
        .await
        .remover_pasta_indexada(&PathBuf::from(caminho))
        .map_err(texto)?;
    aplicar_pastas_indexadas(&estado.alcas.busca, lista).await
}

#[tauri::command]
async fn reindexar_pasta_indexada(
    estado: State<'_, EstadoApp>,
    caminho: String,
) -> Result<Vec<EstadoPastaIndexada>, String> {
    let lista = estado
        .servico
        .lock()
        .await
        .pastas_indexadas()
        .map_err(texto)?;
    let alca = Arc::clone(&estado.alcas.busca);
    let alvo = PathBuf::from(caminho);
    let reindexou = tokio::task::spawn_blocking(move || alca.reindexar_pasta_indexada(&alvo))
        .await
        .map_err(texto)?;
    if !reindexou {
        return Err(
            "O índice das pastas abre quando o app é destravado. Destrave o app e tente de novo."
                .to_string(),
        );
    }
    Ok(estados_pastas_indexadas(&estado.alcas.busca, &lista))
}

#[tauri::command]
async fn pastas_projeto(estado: State<'_, EstadoApp>) -> Result<PastasProjeto, String> {
    estado.servico.lock().await.pastas_projeto().map_err(texto)
}

#[tauri::command]
fn inspecionar_pasta_projeto(caminho: String) -> SituacaoPastaProjeto {
    config::inspecionar_pasta_projeto(&PathBuf::from(caminho))
}

#[tauri::command]
async fn definir_pastas_projeto(
    estado: State<'_, EstadoApp>,
    pastas: Option<Vec<String>>,
) -> Result<PastasProjeto, String> {
    let pastas = pastas.map(|lista| lista.into_iter().map(PathBuf::from).collect());
    estado
        .servico
        .lock()
        .await
        .definir_pastas_projeto(pastas)
        .map_err(texto)
}

#[tauri::command]
async fn aplicar_pastas_projeto_agora(
    estado: State<'_, EstadoApp>,
) -> Result<PastasProjeto, String> {
    estado
        .servico
        .lock()
        .await
        .aplicar_pastas_projeto_agora()
        .map_err(texto)
}

/// Limite de resposta das tools, em caracteres, e o piso aceito (AIE-44).
#[derive(Debug, Clone, Serialize)]
struct LimiteResposta {
    limite: usize,
    minimo: usize,
    padrao: usize,
}

fn limite_resposta_de(limite: usize) -> LimiteResposta {
    LimiteResposta {
        limite,
        minimo: ai_ecosystem_core::config::LIMITE_RESPOSTA_MINIMO,
        padrao: ai_ecosystem_core::config::LIMITE_RESPOSTA_PADRAO,
    }
}

#[tauri::command]
async fn limite_resposta(estado: State<'_, EstadoApp>) -> Result<LimiteResposta, String> {
    let limite = estado
        .servico
        .lock()
        .await
        .limite_resposta()
        .map_err(texto)?;
    Ok(limite_resposta_de(limite))
}

/// Grava o limite de resposta (piso de 1.000 caracteres) e aplica na hora ao porteiro e aos
/// módulos em execução, sem reiniciar o serviço.
#[tauri::command]
async fn definir_limite_resposta(
    estado: State<'_, EstadoApp>,
    limite: u64,
) -> Result<LimiteResposta, String> {
    let gravado = estado
        .servico
        .lock()
        .await
        .definir_limite_resposta(limite)
        .map_err(texto)?;
    Ok(limite_resposta_de(gravado))
}

#[tauri::command]
async fn config_animacoes(estado: State<'_, EstadoApp>) -> Result<ConfigAnimacoes, String> {
    estado.servico.lock().await.animacoes().map_err(texto)
}

#[tauri::command]
async fn definir_config_animacoes(
    app: AppHandle,
    estado: State<'_, EstadoApp>,
    config: ConfigAnimacoes,
) -> Result<ConfigAnimacoes, String> {
    let salva = estado
        .servico
        .lock()
        .await
        .definir_animacoes(config)
        .map_err(texto)?;
    let _ = app.emit(EVENTO_ANIMACOES_CONFIG, salva.clone());
    Ok(salva)
}

#[tauri::command]
async fn ordem_modulos(estado: State<'_, EstadoApp>) -> Result<Vec<String>, String> {
    Ok(estado.servico.lock().await.ordem_modulos())
}

#[tauri::command]
async fn definir_ordem_modulos(
    estado: State<'_, EstadoApp>,
    ordem: Vec<String>,
) -> Result<Vec<String>, String> {
    estado
        .servico
        .lock()
        .await
        .definir_ordem_modulos(ordem)
        .map_err(texto)
}

#[tauri::command]
async fn ler_caminhos_cofre(
    estado: State<'_, EstadoApp>,
) -> Result<ai_ecosystem_core::config::ConfigCaminhosCofre, String> {
    estado.servico.lock().await.caminhos_cofre().map_err(texto)
}

#[tauri::command]
async fn salvar_caminhos_cofre(
    estado: State<'_, EstadoApp>,
    caminhos: ai_ecosystem_core::config::ConfigCaminhosCofre,
) -> Result<ai_ecosystem_core::config::ConfigCaminhosCofre, String> {
    estado
        .servico
        .lock()
        .await
        .salvar_caminhos_cofre(caminhos)
        .map_err(texto)
}

#[tauri::command]
async fn ler_preferencias_sistema(
    estado: State<'_, EstadoApp>,
) -> Result<ai_ecosystem_core::config::PreferenciasSistema, String> {
    Ok(estado.servico.lock().await.preferencias_sistema())
}

#[tauri::command]
async fn salvar_preferencias_sistema(
    estado: State<'_, EstadoApp>,
    verificar_atualizacoes_ao_abrir: bool,
    modo_desenvolvedor: bool,
) -> Result<ai_ecosystem_core::config::PreferenciasSistema, String> {
    estado
        .servico
        .lock()
        .await
        .salvar_preferencias_sistema(verificar_atualizacoes_ao_abrir, modo_desenvolvedor)
        .map_err(texto)
}

/// Problema encontrado ao carregar uma nota de molde.
#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
struct ProblemaMolde {
    nota: String,
    mensagem: String,
}

/// Estado atual do módulo `ai-templates` exposto para a interface.
#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
struct EstadoTemplates {
    moldes: usize,
    problemas: Vec<ProblemaMolde>,
    ultimo_erro: Option<String>,
}

fn montar_estado_templates(pasta_dados: &Path) -> EstadoTemplates {
    let _ = pasta_dados;
    EstadoTemplates {
        moldes: 0,
        problemas: Vec::new(),
        ultimo_erro: None,
    }
}

#[tauri::command]
async fn estado_templates(_estado: State<'_, EstadoApp>) -> Result<EstadoTemplates, String> {
    let dados = pastas::pasta_dados();
    tokio::task::spawn_blocking(move || montar_estado_templates(&dados))
        .await
        .map_err(texto)
}

#[tauri::command]
async fn config_templates(estado: State<'_, EstadoApp>) -> Result<ConfigTemplates, String> {
    estado.servico.lock().await.templates().map_err(texto)
}

#[tauri::command]
async fn definir_config_templates(
    estado: State<'_, EstadoApp>,
    config: ConfigTemplates,
) -> Result<ConfigTemplates, String> {
    estado
        .servico
        .lock()
        .await
        .definir_templates(config)
        .map_err(texto)
}

fn pacote_instalado(pasta_dados: &Path, id: &str) -> bool {
    pasta_dados
        .join("modulos")
        .join(id)
        .join("modulo.json")
        .is_file()
}

pub(crate) fn criar_servico_app(
    pasta_dados: PathBuf,
    alcas: &AlcasModulos,
) -> ai_ecosystem_core::Resultado<Servico> {
    let fabricas = alcas.fabricas();
    let mut servico = Servico::com_fabricas(pasta_dados, fabricas)?;
    servico.definir_recuperador(Arc::new(|pasta_dados, codigo, nova_chave| {
        ai_ecosystem_vault::cofre::recuperar_com_codigo(pasta_dados, codigo, nova_chave)
            .map_err(|e| ErroNucleo::Modulo(e.to_string()))
    }));
    Ok(servico)
}

fn ligar_capacidades_modulos(app: &AppHandle, servico: &Servico, alca_busca: &Arc<AlcaBusca>) {
    let cap = servico.capacidades_modulos();
    let busca_cap = Arc::clone(alca_busca);
    cap.definir_busca(Some(Arc::new(move |params| {
        let tool = params
            .get("tool")
            .and_then(serde_json::Value::as_str)
            .unwrap_or("search");
        let args = params
            .get("argumentos")
            .or_else(|| params.get("arguments"))
            .or_else(|| params.get("args"))
            .unwrap_or(&params);
        busca_cap
            .executar_tool(tool, args)
            .ok_or_else(|| "O índice de busca do Core não está aberto nesta sessão.".to_string())
    })));

    cap.definir_logs_leitura(Some(Arc::new(move |params| {
        let acao = params
            .get("acao")
            .and_then(serde_json::Value::as_str)
            .unwrap_or("listar");
        if acao == "ler" {
            let agente = params
                .get("agente")
                .and_then(serde_json::Value::as_str)
                .unwrap_or("")
                .to_string();
            let id = params
                .get("id")
                .and_then(serde_json::Value::as_str)
                .unwrap_or("")
                .to_string();
            let detalhe = tauri::async_runtime::block_on(sessoes::sessao_ler(agente, id))?;
            return serde_json::to_value(detalhe).map_err(texto);
        }
        let limite = params
            .get("limite")
            .and_then(serde_json::Value::as_u64)
            .and_then(|n| usize::try_from(n).ok());
        let lista = tauri::async_runtime::block_on(sessoes::sessoes_listar(limite))?;
        serde_json::to_value(lista).map_err(texto)
    })));

    let pasta_dados_logs = servico.pasta_dados().to_path_buf();
    cap.definir_logs_ia_local(Some(Arc::new(move |params| {
        let cfg = ai_ecosystem_core::config::Config::carregar(&pasta_dados_logs)
            .map_err(texto)?
            .ok_or_else(|| "O cofre ainda não está configurado.".to_string())?;
        let relativo = params
            .get("caminho_nota")
            .and_then(serde_json::Value::as_str)
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(str::to_string)
            .unwrap_or_else(|| {
                let id = params
                    .get("id")
                    .and_then(serde_json::Value::as_str)
                    .unwrap_or("conversa");
                let seguro: String = id
                    .chars()
                    .map(|c| {
                        if c.is_ascii_alphanumeric() || c == '-' || c == '_' {
                            c
                        } else {
                            '_'
                        }
                    })
                    .collect();
                format!(
                    "{}/IA Local - {seguro}.md",
                    cfg.caminhos.logs.trim_end_matches('/')
                )
            });
        let normal = relativo.replace('\\', "/");
        if !ai_ecosystem_core::modulos_opcionais::caminho_relativo_seguro(&normal)
            || ai_ecosystem_core::protecao::eh_caminho_sensivel_no_cofre(&normal, ".obsidian")
        {
            return Err("Caminho da nota de log inválido ou sensível.".to_string());
        }
        let destino = cfg.pasta_cofre.join(&normal);
        if let Some(pai) = destino.parent() {
            std::fs::create_dir_all(pai).map_err(texto)?;
        }
        let conteudo = params
            .get("conteudo")
            .and_then(serde_json::Value::as_str)
            .map(str::to_string)
            .unwrap_or_else(|| {
                let titulo = params
                    .get("titulo")
                    .and_then(serde_json::Value::as_str)
                    .unwrap_or("Conversa da IA local");
                let solicitacao = params
                    .get("solicitacao")
                    .and_then(serde_json::Value::as_str)
                    .unwrap_or("");
                let resposta = params
                    .get("resposta")
                    .and_then(serde_json::Value::as_str)
                    .unwrap_or("");
                format!(
                    "---\ntags:\n  - log\n  - ia-local\n---\n# {titulo}\n\n**Solicitação:** {solicitacao}\n\n**Resposta:** {resposta}\n"
                )
            });
        let redigido = ai_ecosystem_core::protecao::redigir(&conteudo, None);
        pastas::gravar_atomico(&destino, redigido.as_bytes()).map_err(texto)?;
        Ok(serde_json::json!({ "ok": true, "caminho_nota": normal }))
    })));

    let app_janela = app.clone();
    cap.definir_janela_flutuante(Some(Arc::new(move |params| {
        sticky_notes::abrir_janela_flutuante_por_params(&app_janela, &params)
    })));

    let app_ui = app.clone();
    cap.definir_ui_evento(Some(Arc::new(move |_modulo, params| {
        let evento = params
            .get("evento")
            .or_else(|| params.get("nome"))
            .or_else(|| params.get("event"))
            .and_then(serde_json::Value::as_str)
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .ok_or_else(|| "Evento de UI sem nome.".to_string())?;
        let payload = params
            .get("payload")
            .or_else(|| params.get("dados"))
            .cloned()
            .unwrap_or(params.clone());
        app_ui.emit(evento, payload).map_err(texto)?;
        Ok(serde_json::json!({ "emitido": true, "evento": evento }))
    })));
}

/// Inicia o app.
pub fn run() {
    // LANC-1: migra uma única vez a pasta de dados provisória ("AI Ecosystem") para a definitiva,
    // antes de qualquer leitura do config.json. Falha não impede o app de abrir.
    if let Err(erro) = pastas::migrar_pasta_legada_se_necessario() {
        eprintln!("Não foi possível migrar a pasta de dados anterior: {erro}");
    }
    tauri::Builder::default()
        // A instância única precisa ser o primeiro plugin.
        .plugin(tauri_plugin_single_instance::init(
            |app, _argumentos, _pasta| {
                mostrar_janela(app);
            },
        ))
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_notification::init())
        .plugin(tauri_plugin_process::init())
        .plugin(tauri_plugin_updater::Builder::new().build())
        .setup(|app| {
            // Relatório de uso (AIE-64): liga os agregados antes de o serviço aceitar chamadas.
            relatorio::iniciar();
            // Busca com IA local (AIE-61): aviso do índice do computador e reindexação agendada.
            if pacote_instalado(&pastas::pasta_dados(), "busca-ia-local") {
                busca::iniciar(app.handle().clone());
            }
            let alcas = AlcasModulos::novas();
            let estado_git = Arc::new(git::EstadoGit::novo(pastas::pasta_dados()));
            let mut servico = criar_servico_app(pastas::pasta_dados(), &alcas)?;
            let host_modulos = servico.host_modulos();
            ligar_capacidades_modulos(app.handle(), &servico, &alcas.busca);
            alcas.ligar_avisos(app.handle(), &servico, &estado_git);

            // Se o app já foi configurado, abre o cofre e o servidor direto, mantendo só os
            // segredos do Environment Keys travados até o usuário informar a senha.
            if servico.config().is_some() {
                if let Err(erro) = tauri::async_runtime::block_on(servico.iniciar_aberto()) {
                    eprintln!(
                        "ai-ecosystem-app: falha ao iniciar o serviço automaticamente: {erro}"
                    );
                }
                agentes::preparar_configuracao_inicial(&servico);
            }
            let inicial = servico.estado();

            // Pedido de aprovação novo: avisa a interface, notifica no Windows se fora de foco e
            // traz a janela para a frente.
            let aprovacoes = servico.aprovacoes();
            let alca = app.handle().clone();
            aprovacoes.definir_aviso(Arc::new(move |pedido| {
                notificar_windows_se_fora_de_foco(
                    &alca,
                    "Aprovação pendente — AI Ecosystem",
                    &format!("{}: {}", pedido.tool, pedido.resumo_args),
                );
                let _ = alca.emit(EVENTO_APROVACAO, pedido);
                mostrar_janela(&alca);
            }));

            let sticky_instalado = pacote_instalado(&pastas::pasta_dados(), "sticky-foco-ditado");
            let menu_bandeja =
                bandeja::iniciar_bandeja(app, &inicial, Arc::clone(&aprovacoes), sticky_instalado)?;

            let alca_segredos_git = Arc::clone(&alcas.segredos);
            app.manage(EstadoApp {
                servico: Mutex::new(servico),
                host_modulos,
                alcas,
                skills_kanban: Arc::new(std::sync::Mutex::new(None)),
                menu: menu_bandeja,
            });
            app.manage(estado_git.clone());
            git::iniciar_agendador(app.handle().clone(), alca_segredos_git, estado_git);
            graphify::iniciar(app.handle().clone());
            Ok(())
        })
        .on_window_event(|janela, evento| {
            // As janelas flutuantes fecham de verdade (cuidam de si em `sticky_notes`).
            if sticky_notes::eh_janela_flutuante(janela.label()) {
                return;
            }
            // Fechar a janela só esconde: o app continua na bandeja.
            if let WindowEvent::CloseRequested { api, .. } = evento {
                api.prevent_close();
                let _ = janela.hide();
            }
        })
        .invoke_handler(tauri::generate_handler![
            estado_app,
            agentes::agentes_encontrados,
            inspecionar_pasta,
            configurar,
            destravar,
            travar,
            segredos::destravar_segredos,
            segredos::travar_segredos,
            inspector::listar_chamadas,
            inspector::resumo_uso,
            inspector::limpar_historico_chamadas,
            inspector::uso_por_tool,
            estado_modulos_nativos,
            reconstruir_indice_cofre,
            pastas_projeto,
            inspecionar_pasta_projeto,
            definir_pastas_projeto,
            aplicar_pastas_projeto_agora,
            pastas_indexadas,
            adicionar_pasta_indexada,
            remover_pasta_indexada,
            reindexar_pasta_indexada,
            inspector::listar_regras,
            inspector::adicionar_regra,
            inspector::editar_regra,
            inspector::remover_regra,
            agentes::saude_agentes,
            agentes::apontar_agente,
            agentes::desconectar_agente,
            agentes::instalar_hook,
            agentes::remover_hook,
            agentes::gerar_documentacao,
            agentes::previa_inserir_marcadores_documentacao,
            agentes::inserir_marcadores_documentacao,
            inspector::aprovacoes_pendentes,
            inspector::aprovacoes_decididas,
            inspector::decidir_aprovacao,
            segredos::estado_segredos,
            segredos::listar_segredos,
            segredos::catalogo_api_resumo,
            segredos::catalogo_api_desatualizado,
            segredos::recarregar_catalogo_api,
            segredos::criar_segredo,
            segredos::editar_segredo,
            segredos::remover_segredo,
            segredos::listar_valores,
            segredos::criar_valor,
            segredos::editar_valor,
            segredos::remover_valor,
            segredos::importar_segredos_plugin,
            segredos::codigo_recuperacao_pendente,
            segredos::confirmar_codigo_recuperacao,
            segredos::salvar_codigo_recuperacao,
            segredos::gerar_novo_codigo_recuperacao,
            segredos::trocar_senha,
            segredos::recuperar_senha,
            segredos::pedidos_segredo_pendentes,
            segredos::responder_pedido_segredo,
            agrupamentos::listar_tipos_agrupamento,
            agrupamentos::criar_tipo_agrupamento,
            agrupamentos::remover_tipo_agrupamento,
            agrupamentos::listar_agrupamentos,
            agrupamentos::criar_agrupamento,
            agrupamentos::editar_agrupamento,
            agrupamentos::remover_agrupamento,
            agrupamentos::analisar_referencias_nota,
            agrupamentos::previa_referencias_nota,
            agrupamentos::previa_pdf_nota,
            agrupamentos::gerar_senha_exportacao,
            agrupamentos::exportar_nota_com_valores,
            agrupamentos::listar_entregas_documentos,
            agrupamentos::descartar_entrega_documento,
            agrupamentos::validar_modelo_documento,
            agrupamentos::preencher_documento_ui,
            agrupamentos::abrir_pasta_documento,
            agentes::estado_logs,
            agentes::config_logs,
            agentes::definir_config_logs,
            agentes::situacao_hooks_logs,
            agentes::instalar_hooks_logs,
            agentes::remover_hooks_logs,
            agentes::reconciliar_logs,
            agentes::estado_scripts,
            agentes::config_scripts,
            agentes::definir_config_scripts,
            agentes::listar_scripts_permitidos,
            agentes::sincronizar_skills_agora,
            agentes::situacao_hooks_inicio,
            agentes::instalar_hook_inicio,
            agentes::remover_hook_inicio,
            aprendizado::aprendizado_estado_memoria,
            aprendizado::aprendizado_previa_migracao,
            aprendizado::aprendizado_aplicar_migracao,
            aprendizado::aprendizado_situacao_ssot,
            aprendizado::aprendizado_definir_ssot,
            aprendizado::aprendizado_historico,
            aprendizado::aprendizado_desfazer,
            aprendizado::aprendizado_estado_recall,
            aprendizado::aprendizado_indexar_sessoes,
            aprendizado::aprendizado_estado_skills,
            aprendizado::aprendizado_sincronizar_skills,
            aprendizado::aprendizado_marcar_skill,
            aprendizado::aprendizado_config_revisor,
            aprendizado::aprendizado_definir_config_revisor,
            aprendizado::aprendizado_estado_revisor,
            aprendizado::aprendizado_revisar_agora,
            aprendizado::aprendizado_rodadas_revisor,
            aprendizado::aprendizado_desfazer_rodada,
            aprendizado::aprendizado_contas_disponiveis,
            aprendizado::aprendizado_memorias_projetos,
            aprendizado::aprendizado_estado_arquivo_memoria,
            aprendizado::aprendizado_mutar_memoria,
            aprendizado::aprendizado_detalhe_mutacao,
            aprendizado::aprendizado_orcamentos,
            aprendizado::aprendizado_definir_orcamentos,
            aprendizado::aprendizado_adotar_skill,
            aprendizado::aprendizado_arquivar_skill,
            aprendizado::aprendizado_restaurar_skill,
            aprendizado::aprendizado_estado_curador,
            aprendizado::aprendizado_definir_config_curador,
            aprendizado::aprendizado_curador_fase1,
            aprendizado::aprendizado_curador_previa,
            aprendizado::aprendizado_curador_aplicar,
            aprendizado::aprendizado_testar_conta,
            kanban::estado_kanban,
            kanban::config_kanban,
            kanban::definir_config_kanban,
            config_animacoes,
            definir_config_animacoes,
            ordem_modulos,
            definir_ordem_modulos,
            ler_caminhos_cofre,
            salvar_caminhos_cofre,
            ler_preferencias_sistema,
            salvar_preferencias_sistema,
            limite_resposta,
            definir_limite_resposta,
            estado_templates,
            config_templates,
            definir_config_templates,
            aparencia::aparencia_atual,
            aparencia::listar_temas,
            aparencia::definir_aparencia,
            aparencia::instalar_tema,
            aparencia::remover_tema,
            aparencia::variaveis_tema,
            aparencia::salvar_tema,
            aparencia::exportar_tema,
            aparencia::listar_trechos,
            aparencia::abrir_pasta_trechos,
            bandeja::sair_do_app,
            bandeja::cancelar_saida,
            notas::nota_ler,
            notas::nota_salvar,
            notas::nota_normalizar_fim_de_linha,
            notas::nota_versao,
            notas::nota_localizar_movida,
            notas::nota_criar,
            notas::nota_nova,
            notas::nota_anexar,
            notas::nota_anexar_bytes,
            notas::notas_sugerir,
            notas::links_sugerir,
            notas::link_resolver,
            notas::nota_titulos,
            notas::propriedades_conhecidas,
            notas::propriedades_ler,
            notas::propriedades_aplicar,
            notas::propostas_listar,
            notas::proposta_descartar,
            notas::cofre_notas_total,
            navegacao::cofre_arvore,
            navegacao::cofre_arvore_delta,
            navegacao::cofre_caminho,
            navegacao::cofre_buscar,
            navegacao::cofre_tags,
            navegacao::cofre_notas_da_tag,
            navegacao::nota_mencoes,
            navegacao::nota_links_saida,
            navegacao::nota_cabecalhos,
            navegacao::cofre_grafo,
            navegacao::arquivo_renomear,
            navegacao::pasta_criar,
            navegacao::arquivo_excluir,
            navegacao::historico_listar,
            navegacao::historico_ler,
            navegacao::historico_restaurar,
            navegacao::favoritos_ler,
            navegacao::favoritos_salvar,
            navegacao::nota_diaria,
            consultas::consulta_executar,
            consultas::base_executar,
            consultas::arquivo_texto_ler,
            consultas::arquivo_texto_versao,
            consultas::arquivo_texto_salvar,
            consultas::arquivo_texto_criar,
            consultas::arquivo_ler_binario,
            kanban::kanban_eh_quadro,
            kanban::kanban_config,
            kanban::kanban_quadros,
            kanban::kanban_quadro,
            kanban::kanban_ticket,
            kanban::kanban_buscar_tickets,
            kanban::kanban_listar_notas,
            kanban::kanban_link_da_coluna,
            kanban::kanban_ler_anexo,
            kanban::kanban_atividade_logs,
            kanban::kanban_criar_quadro,
            kanban::kanban_dono_da_chave,
            kanban::kanban_definir_chave,
            kanban::kanban_criar_coluna,
            kanban::kanban_renomear_coluna,
            kanban::kanban_mover_coluna,
            kanban::kanban_excluir_coluna,
            kanban::kanban_coluna_concluida,
            kanban::kanban_mover_card,
            kanban::kanban_criar_ticket,
            kanban::kanban_converter_card,
            kanban::kanban_arquivar_ticket,
            kanban::kanban_restaurar_ticket,
            kanban::kanban_editar_ticket,
            kanban::kanban_campos_ticket,
            kanban::kanban_checklist,
            kanban::kanban_comentar,
            kanban::kanban_editar_comentario,
            kanban::kanban_excluir_comentario,
            kanban::kanban_anexar,
            chat_lateral::kanban_chat_obter_estado,
            chat_lateral::kanban_chat_definir_ativo,
            chat_lateral::kanban_chat_definir_motor,
            chat_lateral::kanban_chat_perguntar,
            chat_lateral::kanban_chat_cancelar,
            chat_lateral::kanban_chat_listar_em_andamento,
            chat_lateral::kanban_chat_confirmar_sugestao,
            chat_lateral::kanban_chat_descartar_sugestao,
            chat_lateral::kanban_chat_encerrar_conversa,
            relatorio::relatorio_estado,
            relatorio::relatorio_definir,
            relatorio::relatorio_registrar_evento,
            relatorio::relatorio_bug_enviar,
            relatorio::relatorio_bugs_listar,
            relatorio::relatorio_bug_arquivo,
            relatorio::relatorio_exportar,
            ditado::ditado_estado,
            ditado::ditado_definir,
            ditado::ditado_escolher_handy,
            ditado::ditado_handy,
            ditado::ditado_abrir_handy,
            ditado::ditado_sistema,
            busca::ia_local_log_caminho,
            busca::busca_chave_claude_adicionar,
            busca::busca_chave_claude_remover,
            busca::busca_chave_claude_ativar,
            busca::busca_abrir_arquivo,
            kanban::kanban_remover_anexo,
            kanban::kanban_abrir_anexo,
            kanban::kanban_vincular_ticket,
            kanban::kanban_desvincular_ticket,
            kanban::kanban_vincular_nota,
            kanban::kanban_desvincular_nota,
            kanban::kanban_vincular_kanban,
            kanban::kanban_desvincular_kanban,
            kanban::kanban_vincular_log,
            kanban::kanban_desvincular_log,
            kanban::kanban_arquivar_card,
            kanban::kanban_excluir_card,
            kanban::kanban_restaurar_card,
            kanban::kanban_excluir_arquivado,
            kanban::kanban_listar_arquivados,
            kanban::kanban_coluna,
            kanban::kanban_skills_listar,
            kanban::kanban_skills_definir,
            kanban::kanban_skills_favoritar,
            kanban::kanban_jira_resolver,
            kanban::kanban_jira_importar,
            kanban::kanban_jira_atualizar,
            kanban::kanban_jira_atualizar_todos,
            kanban::kanban_pasta_cofre,
            kanban::kanban_abrir_uri_agente,
            sessoes::sessoes_listar,
            sessoes::sessao_ler,
            sessoes::sessao_bruto,
            sessoes::sessao_caminho,
            sessoes::sessao_resumo_extra,
            sessoes::sessao_abrir_pasta,
            sessoes::sessao_nota_log,
            arquivos::documento_docx,
            arquivos::planilha_xlsx,
            arquivos::pdf_texto,
            arquivos::tabela_csv,
            arquivos::tabela_csv_texto,
            arquivos::arquivo_abrir_no_sistema,
            arquivos::arquivo_abrir_no_explorer,
            links::link_previa,
            links::link_abrir_externo,
            barra_titulo::definir_cores_barra_titulo,
            sticky_notes::sticky_config_ler,
            sticky_notes::sticky_config_salvar,
            sticky_notes::janela_nota_abrir,
            sticky_notes::janela_foco_abrir,
            sticky_notes::janela_flutuante_fechar,
            sticky_notes::janela_flutuante_fixar,
            sticky_notes::janela_flutuante_proteger,
            sticky_notes::janela_flutuante_bolinha,
            sticky_notes::janela_flutuante_tamanho,
            sticky_notes::janelas_flutuantes_listar,
            sticky_notes::janelas_notas_mostrar,
            atualizacao::atualizacao_estado,
            atualizacao::atualizacao_definir_instalador,
            atualizacao::atualizacao_executar,
            construcao::construcao_estado,
            construcao::construcao_definir_repositorio,
            construcao::construcao_iniciar,
            construcao::construcao_cancelar,
            graphify::graphify_status_arvore,
            graphify::graphify_ler,
            graphify::graphify_atualizar,
            graphify::graphify_ler_artefato,
            graphify::graphify_ler_wiki_artigo,
            graphify::graphify_abrir_artefato_sistema,
            graphify::graphify_abrir_pasta_saida,
            graphify::graphify_reapontar,
            git::git_verificar_ambiente,
            git::git_instalar_se_ausente,
            git::git_repositorios_listar,
            git::git_repositorio_salvar,
            git::git_repositorio_remover,
            git::git_inspecionar_pasta,
            git::git_init,
            git::git_validar_url_remoto,
            git::git_clonar,
            git::git_conferir_acesso,
            git::git_status_ui,
            git::git_diff_arquivo_ui,
            git::git_preparar,
            git::git_despreparar,
            git::git_descartar,
            git::git_commit_ui,
            git::git_pull_ui,
            git::git_push_ui,
            git::git_sync_agora,
            git::git_sync_texto_confirmacao,
            git::git_sync_validar_remoto,
            git::git_sync_ligar,
            git::git_sync_desligar,
            git::git_sync_retomar,
            git::git_sync_rodadas_listar,
            git::git_notificar_edicao,
            git::git_secrets_disponiveis,
            git::git_log_ui,
            git::git_commit_arquivos_ui,
            git::git_reverter_commit_ui,
            git::git_diff_completo_ui,
            git::git_trecho,
            git::git_versoes_arquivo_listar,
            git::git_versao_arquivo_ler,
            git::git_versao_arquivo_restaurar,
            git::git_versao_arquivo_salvar_copia,
            git::git_editor_contexto,
            git::git_editor_marcas,
            git::git_editor_blame,
            git::git_editor_marcar_resolvido,
            git::git_branches_listar,
            git::git_branch_trocar,
            git::git_branch_criar,
            git::git_branch_apagar_local,
            git::git_branch_calcular_pr_remota,
            git::git_branch_abrir_pr_remota,
            git::git_stashes_listar,
            git::git_stash_aplicar,
            git::git_stash_descartar,
            git::git_remotos_listar,
            git::git_remoto_adicionar,
            git::git_remoto_editar,
            git::git_remoto_remover,
            git::git_gitignore_ler,
            git::git_gitignore_salvar,
            git::git_gitignore_adicionar,
            git::git_provedor_links,
            git::git_provedor_abrir_url,
            git::git_repositorio_apagar,
            modulos_catalogo::modulos_listar,
            modulos_catalogo::modulos_instalar_zip,
            modulos_catalogo::modulos_desinstalar,
            modulos_catalogo::modulo_ativos_ui,
            modulos_catalogo::modulo_ui_comando,
            dependencias::dependencias_listar,
            dependencias::dependencias_instalar,
            modulos_catalogo::modulos_consultar_catalogo,
            modulos_catalogo::modulos_instalar_url
        ])
        .run(tauri::generate_context!())
        .expect("erro ao iniciar o AI Ecosystem");
}

#[cfg(test)]
pub(crate) mod testes_suporte {
    use std::path::PathBuf;

    pub(crate) struct PastaTemp {
        pub(crate) raiz: PathBuf,
    }

    impl PastaTemp {
        pub(crate) fn nova(sufixo: &str) -> Self {
            let nanos = std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map_or(0, |d| d.as_nanos());
            let raiz = std::env::temp_dir().join(format!(
                "ai-eco-app-teste-{}-{}-{}",
                sufixo,
                std::process::id(),
                nanos
            ));
            let _ = std::fs::remove_dir_all(&raiz);
            std::fs::create_dir_all(&raiz).expect("criar pasta temporária");
            Self { raiz }
        }
    }

    impl Drop for PastaTemp {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.raiz);
        }
    }

    pub(crate) fn porta_livre() -> u32 {
        let listener = std::net::TcpListener::bind("127.0.0.1:0").expect("reservar porta livre");
        u32::from(listener.local_addr().expect("ler porta").port())
    }
}

#[cfg(test)]
mod testes {
    use super::testes_suporte::{porta_livre, PastaTemp};
    use super::*;

    fn montar_cofre_kanban_e_templates(raiz: &Path) {
        let quadros = raiz.join("Quadros");
        let moldes = raiz.join("Templates").join("AI");
        std::fs::create_dir_all(&quadros).expect("criar pasta quadros");
        std::fs::create_dir_all(&moldes).expect("criar pasta moldes");

        std::fs::write(
            quadros.join("Projeto.md"),
            "---\nkanban-plugin: board\nkanban-key: PRJ\n---\n\n## Backlog\n\n## Concluído\n\n%% kanban:settings\n{\"kanban-plugin\":\"board\",\"board-key\":\"PRJ\",\"card-counter\":0}\n%%\n",
        )
        .expect("gravar quadro");

        std::fs::write(
            moldes.join("nota_teste.md"),
            "---\ntemplate_id: nota_teste\ndescription: Molde de teste\ntarget_path: Notas/Teste.md\nfields:\n  titulo:\n    type: string\n    required: true\n---\n# {{ titulo }}\n",
        )
        .expect("gravar molde valido");

        std::fs::write(
            moldes.join("quebrado.md"),
            "---\ntemplate_id: ID Invalido!\ndescription: Molde quebrado\nfields: {}\n---\nCorpo\n",
        )
        .expect("gravar molde invalido");
    }

    #[tokio::test]
    async fn servico_app_abre_kanban_e_templates() {
        let temp = PastaTemp::nova("abre-kanban-templates");
        let dados = temp.raiz.join("dados");
        let cofre = temp.raiz.join("cofre");
        std::fs::create_dir_all(&dados).expect("criar dados");
        montar_cofre_kanban_e_templates(&cofre);

        let alcas = AlcasModulos::novas();
        let alca_kanban = Arc::clone(&alcas.kanban);
        let mut servico = criar_servico_app(dados.clone(), &alcas).expect("criar servico do app");
        servico
            .configurar(cofre.clone(), porta_livre(), "senha-inicial-123")
            .await
            .expect("configurar");

        let estados = servico.estado_nativos();
        let modulo = estados
            .iter()
            .find(|m| m.modulo == "ai-kanban")
            .expect("módulo ai-kanban ausente");
        assert!(
            modulo.aberto,
            "módulo ai-kanban deveria abrir: {:?}",
            modulo.erro
        );
        assert!(
            modulo.erro.is_none(),
            "erro inesperado em ai-kanban: {:?}",
            modulo.erro
        );

        let est_kanban = kanban::montar_estado_kanban(&alca_kanban);
        assert_eq!(est_kanban.quadros, 1);
        assert_eq!(est_kanban.tools, 19);
        assert!(est_kanban.ultimo_erro.is_none());

        // Sem o módulo opcional `moldes` instalado, o estado de templates fica vazio.
        let est_templates = montar_estado_templates(&dados);
        assert_eq!(est_templates.moldes, 0);

        servico.travar().await.expect("travar");
        assert!(alca_kanban.estado().is_none());
        let travado_kanban = kanban::montar_estado_kanban(&alca_kanban);
        assert_eq!(travado_kanban.quadros, 0);
    }

    #[tokio::test]
    async fn porteiro_servico_responde_kanban_e_templates_sem_plugin() {
        use ai_ecosystem_core::clientes::ClienteContexto;
        use ai_ecosystem_core::mcp::{ContextoChamada, Despachante, VERSAO_PADRAO};
        use serde_json::{json, Value};

        let temp = PastaTemp::nova("porteiro-kanban-templates");
        let dados = temp.raiz.join("dados");
        let cofre = temp.raiz.join("cofre");
        std::fs::create_dir_all(&dados).expect("criar dados");
        montar_cofre_kanban_e_templates(&cofre);

        let alcas = AlcasModulos::novas();
        let alca_kanban = Arc::clone(&alcas.kanban);
        let mut servico = criar_servico_app(dados, &alcas).expect("criar servico do app");
        servico
            .configurar(cofre.clone(), porta_livre(), "senha-inicial-123")
            .await
            .expect("configurar");

        let porteiro = servico.porteiro().expect("porteiro aberto");
        assert_eq!(kanban::montar_estado_kanban(&alca_kanban).quadros, 1);

        let ctx = ContextoChamada {
            sessao_id: "sessao-teste".to_string(),
            sessao_externa: None,
            cliente: ClienteContexto {
                id: "teste".to_string(),
                nome: "Claude Code".to_string(),
                agente: "claude-code".to_string(),
            },
            client_info: json!({ "name": "claude-code", "version": "1" }),
            versao_protocolo: VERSAO_PADRAO.to_string(),
        };

        let resp_kanban = porteiro
            .chamar_tool(
                &ctx,
                json!({ "name": "kanban_list_boards", "arguments": {} }),
            )
            .await
            .expect("chamar kanban_list_boards");
        assert_ne!(
            resp_kanban.get("isError").and_then(Value::as_bool),
            Some(true),
            "kanban_list_boards falhou: {resp_kanban}"
        );
        let texto_kanban = resp_kanban["content"][0]["text"]
            .as_str()
            .expect("texto kanban");
        let json_kanban: Value = serde_json::from_str(texto_kanban).expect("json kanban");
        assert_eq!(json_kanban["total"], 1);
        assert_eq!(json_kanban["boards"][0]["filePath"], "Quadros/Projeto.md");

        // Sem o módulo opcional `moldes` instalado, `list_templates` não fica no núcleo.
        let resp_templates = porteiro
            .chamar_tool(&ctx, json!({ "name": "list_templates", "arguments": {} }))
            .await
            .expect("chamar list_templates");
        assert_eq!(
            resp_templates.get("isError").and_then(Value::as_bool),
            Some(true),
            "list_templates não deve existir no núcleo sem o módulo opcional moldes: {resp_templates}"
        );

        servico.travar().await.expect("travar no fim");
    }
}
