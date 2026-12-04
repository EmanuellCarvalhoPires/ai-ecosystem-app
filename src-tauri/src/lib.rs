//! App Tauri do AI Ecosystem: janela, bandeja e comandos que ligam a interface ao núcleo.

use std::collections::BTreeMap;
use std::fmt::Display;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::Arc;
use std::time::Duration;

use ai_ecosystem_core::agentes::{self, Agente};
use ai_ecosystem_core::aparencia;
use ai_ecosystem_core::config::{
    self, ConfigAnimacoes, ConfigKanban, ConfigLogs, ConfigScripts, ConfigTemplates,
    SituacaoPastaProjeto, ValidacaoPasta,
};
use ai_ecosystem_core::configuracao_inicial::{self, AlvosConfiguracao};
use ai_ecosystem_core::documentacao::ResultadoArquivo;
use ai_ecosystem_core::integracao::{
    self, SaudeAgente, SituacaoHookInicio, SituacaoHooksLogs, TipoAgente, NOME_EXE_HOOK,
};
use ai_ecosystem_core::nativos::{EstadoModuloNativo, FabricaModulo, PastasProjeto};
use ai_ecosystem_core::notificacoes::{AlcaNotificacoes, FabricaNotificacoes};
use ai_ecosystem_core::pastas;
use ai_ecosystem_core::politicas::{NovaRegra, Regra};
use ai_ecosystem_core::porteiro::{AprovacaoDecidida, PedidoAprovacao, RotaModulo};
use ai_ecosystem_core::rotas::Destino;
use ai_ecosystem_core::servico::{EstadoServico, Servico};
use ai_ecosystem_core::skills_embutidas;
use ai_ecosystem_core::uso::{
    self, ChamadaRegistrada, DiferencaRegistrada, FiltroChamadas, FiltroDiferencas,
    ResumoDiferencaTool, ResumoUso, UsoTool,
};
use ai_ecosystem_core::ErroNucleo;
use ai_ecosystem_index::externas::EstadoPastaIndexada;
use ai_ecosystem_index::servico::{AlcaBusca, FabricaBusca};
use ai_ecosystem_kanban::{AlcaKanban, FabricaKanban};
use ai_ecosystem_logs::{AlcaLogs, FabricaLogs, RelatorioReconciliacao};
use ai_ecosystem_notas::{AlcaNotas, FabricaNotas};
use ai_ecosystem_scripts::declarados::ScriptListado;
use ai_ecosystem_scripts::skills::RelatorioSkills;
use ai_ecosystem_scripts::{AlcaScripts, FabricaScripts};
use ai_ecosystem_vault::importacao::{self, RelatorioImportacao};
use ai_ecosystem_vault::modelo::{
    AlteracaoSegredo, AlteracaoValor, NovoSegredo, NovoValor, SegredoResumo, ValorResumo,
};
use ai_ecosystem_vault::pedidos::PedidoSegredo;
use ai_ecosystem_vault::servico::{AlcaSegredos, EstadoSegredos, FabricaSegredos, ServicoSegredos};
use serde::Serialize;
use tauri::menu::{Menu, MenuItem, PredefinedMenuItem};
use tauri::tray::TrayIconBuilder;
use tauri::{AppHandle, Emitter, Manager, State, WindowEvent, Wry};
use tauri_plugin_dialog::DialogExt;
use tauri_plugin_notification::NotificationExt;
use tokio::sync::Mutex;

mod agrupamentos;
mod arquivos;
mod atualizacao;
mod barra_titulo;
mod busca;
mod busca_ecossistema;
mod busca_interface;
mod chat_lateral;
mod construcao;
mod consultas;
mod dependencias;
mod ditado;
mod git;
mod graphify;
mod kanban;
mod links;
mod modulos_catalogo;
mod moldes;
mod navegacao;
mod notas;
mod relatorio;
mod sessoes;
mod sticky_notes;

/// Evento que a interface escuta para saber que o estado mudou.
const EVENTO_ESTADO: &str = "estado-mudou";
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
const EVENTO_NAVEGAR: &str = "navegar";
/// Evento que avisa a interface de que a aparência (tema, modo, trechos) mudou.
const EVENTO_APARENCIA: &str = "aparencia-mudou";
/// Evento que avisa a interface de que arquivos do cofre mudaram.
const EVENTO_COFRE: &str = "cofre-mudou";
/// Evento emitido quando um agente inicia ou finaliza uma chamada MCP.
const EVENTO_TOOL_MCP: &str = "tool-mcp-evento";
/// Evento emitido quando as preferências de animações mudam nas Configurações.
const EVENTO_ANIMACOES_CONFIG: &str = "animacoes-config-mudou";
/// Evento que pede à interface para salvar as notas abertas antes de o app sair.
/// A interface responde com `sair_do_app` (tudo salvo) ou `cancelar_saida`.
const EVENTO_SALVAR_ANTES_DE_SAIR: &str = "salvar-antes-de-sair";
/// Prazo da interface para salvar; depois dele o app sai de qualquer jeito, para
/// nunca ficar preso se a interface não responder.
const LIMITE_SAIDA: Duration = Duration::from_secs(4);

/// Número do pedido de saída armado (0 = nenhum). O prazo de um pedido só força
/// a saída se esse pedido ainda estiver armado.
static SAIDA_ARMADA: AtomicU64 = AtomicU64::new(0);
/// Contador dos pedidos de saída feitos pela bandeja.
static PEDIDOS_DE_SAIDA: AtomicU64 = AtomicU64::new(0);
/// Garante que o encerramento rode uma vez só (comando e prazo podem coincidir).
static ENCERRANDO: AtomicBool = AtomicBool::new(false);
/// Rótulo da janela principal (tauri.conf.json).
const JANELA_PRINCIPAL: &str = "main";
/// Erro exibido quando comandos do cofre de segredos rodam com os segredos travados.
const ERRO_COFRE_FECHADO: &str =
    "Os segredos do Environment Keys estão travados. Libere os segredos para continuar.";

/// Itens da bandeja que mudam com o estado.
struct MenuBandeja {
    status: MenuItem<Wry>,
    aprovacoes: MenuItem<Wry>,
    destravar: MenuItem<Wry>,
    travar: MenuItem<Wry>,
}

/// Intervalo com que a bandeja confere quantas aprovações estão pendentes.
const INTERVALO_BANDEJA_APROVACOES: Duration = Duration::from_secs(3);

/// Texto do item "Ver aprovações" da bandeja.
fn texto_aprovacoes(pendentes: usize) -> String {
    format!("Ver aprovações ({pendentes})")
}

/// Cache em memória das skills do Claude e Antigravity descobertas no disco para o cofre atual.
type CacheSkillsKanban =
    Arc<std::sync::Mutex<Option<(PathBuf, Vec<ai_ecosystem_kanban::skills::SkillDescoberta>)>>>;

/// Estado gerenciado pelo Tauri.
pub(crate) struct EstadoApp {
    servico: Mutex<Servico>,
    alca_segredos: Arc<AlcaSegredos>,
    alca_logs: Arc<AlcaLogs>,
    alca_scripts: Arc<AlcaScripts>,
    alca_kanban: Arc<AlcaKanban>,
    alca_notas: Arc<AlcaNotas>,
    alca_busca: Arc<AlcaBusca>,
    skills_kanban: CacheSkillsKanban,
    menu: MenuBandeja,
}

/// Texto da primeira linha da bandeja.
fn texto_status(estado: &EstadoServico) -> String {
    if !estado.configurado {
        return "Não configurado".to_string();
    }
    match (estado.destravado, estado.segredos_destravados, estado.porta) {
        (true, true, Some(porta)) => format!("Ativo (segredos liberados), porta {porta}"),
        (true, true, None) => "Ativo (segredos liberados)".to_string(),
        (true, false, Some(porta)) => format!("Ativo (segredos travados), porta {porta}"),
        (true, false, None) => "Ativo (segredos travados)".to_string(),
        (false, _, _) => "Serviço parado".to_string(),
    }
}

/// Atualiza o texto e os itens habilitados da bandeja.
fn atualizar_bandeja(menu: &MenuBandeja, estado: &EstadoServico) {
    let _ = menu.status.set_text(texto_status(estado));
    let _ = menu
        .destravar
        .set_enabled(estado.configurado && !estado.segredos_destravados);
    let _ = menu.travar.set_enabled(estado.segredos_destravados);
}

/// Atualiza a bandeja e avisa a interface.
fn avisar_mudanca(app: &AppHandle, menu: &MenuBandeja, estado: &EstadoServico) {
    atualizar_bandeja(menu, estado);
    let _ = app.emit(EVENTO_ESTADO, estado.clone());
}

/// Mostra e foca a janela principal.
fn mostrar_janela(app: &AppHandle) {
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

/// Caminho do executável do hook, ao lado do executável do app.
fn caminho_exe_hook() -> PathBuf {
    std::env::current_exe()
        .map(|exe| exe.with_file_name(NOME_EXE_HOOK))
        .unwrap_or_else(|_| PathBuf::from(NOME_EXE_HOOK))
}

/// Converte um erro no texto devolvido à interface.
pub(crate) fn texto(erro: impl Display) -> String {
    erro.to_string()
}

/// Saúde da integração dos agentes, com a pasta pessoal e o hook ao lado do app.
fn saude_do_servico(servico: &Servico) -> Result<Vec<SaudeAgente>, String> {
    servico
        .saude_agentes(&integracao::pasta_pessoal(), &caminho_exe_hook())
        .map_err(texto)
}

/// Converte o id vindo da interface no tipo de agente.
fn tipo_agente(agente: &str) -> Result<TipoAgente, String> {
    TipoAgente::de_id(agente).ok_or_else(|| format!("Agente desconhecido: {agente}."))
}

/// Caminho do banco de uso, exigindo o serviço destravado. Solta o lock ao sair.
async fn caminho_banco_destravado(estado: &EstadoApp) -> Result<PathBuf, String> {
    let servico = estado.servico.lock().await;
    if !servico.esta_destravado() {
        return Err(texto(ErroNucleo::Travado));
    }
    Ok(servico.caminho_banco())
}

#[tauri::command]
async fn estado_app(estado: State<'_, EstadoApp>) -> Result<EstadoServico, String> {
    Ok(estado.servico.lock().await.estado())
}

#[tauri::command]
fn agentes_encontrados() -> Vec<Agente> {
    agentes::detectar()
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
        preparar_configuracao_inicial(&servico);
        servico.estado()
    };
    avisar_mudanca(&app, &estado.menu, &novo);
    Ok(novo)
}

/// AIE-59: instala (ou atualiza, se a versão embutida for mais nova) as skills embutidas no app,
/// como a `trabalhar-com-kanban`, nas pastas globais do Claude Code e do Antigravity detectados.
/// Roda numa thread própria, sem aviso nem ação do usuário; falhas só vão para o log.
fn instalar_skills_embutidas_em_segundo_plano() {
    std::thread::spawn(|| {
        for (relatorio, erro) in skills_embutidas::instalar_todas(&integracao::pasta_pessoal()) {
            if let Some(erro) = erro {
                eprintln!(
                    "ai-ecosystem-app: falha ao instalar a skill {} no {}: {erro}",
                    relatorio.skill, relatorio.agente
                );
            }
        }
    });
}

/// AIE-55: num cofre sem o marcador de "configurado", instala o questionário e o hook de
/// configuração inicial (Claude Code e Antigravity); com o marcador, garante que o hook saiu.
/// Melhor esforço: uma falha só vai para o log e nunca impede o app de abrir.
fn preparar_configuracao_inicial(servico: &Servico) {
    instalar_skills_embutidas_em_segundo_plano();
    let Some(config) = servico.config() else {
        return;
    };
    let alvos = AlvosConfiguracao::padrao(
        &config.pasta_cofre,
        &integracao::pasta_pessoal(),
        &caminho_exe_hook(),
        &servico.pasta_dados().join(pastas::PASTA_BACKUPS),
    );
    if let Err(erro) = configuracao_inicial::preparar(&alvos) {
        eprintln!("ai-ecosystem-app: falha ao preparar a configuração inicial do cofre: {erro}");
    }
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
    avisar_mudanca(&app, &estado.menu, &novo);
    Ok(novo)
}

#[tauri::command]
async fn travar(app: AppHandle, estado: State<'_, EstadoApp>) -> Result<EstadoServico, String> {
    let novo = {
        let mut servico = estado.servico.lock().await;
        servico.travar_segredos().await.map_err(|e| e.to_string())?;
        servico.estado()
    };
    avisar_mudanca(&app, &estado.menu, &novo);
    Ok(novo)
}

#[tauri::command]
async fn destravar_segredos(
    app: AppHandle,
    estado: State<'_, EstadoApp>,
    senha: String,
) -> Result<EstadoServico, String> {
    let novo = {
        let mut servico = estado.servico.lock().await;
        servico
            .destravar_segredos(&senha)
            .await
            .map_err(|e| e.to_string())?;
        servico.estado()
    };
    avisar_mudanca(&app, &estado.menu, &novo);
    Ok(novo)
}

#[tauri::command]
async fn travar_segredos(
    app: AppHandle,
    estado: State<'_, EstadoApp>,
) -> Result<EstadoServico, String> {
    let novo = {
        let mut servico = estado.servico.lock().await;
        servico.travar_segredos().await.map_err(|e| e.to_string())?;
        servico.estado()
    };
    avisar_mudanca(&app, &estado.menu, &novo);
    Ok(novo)
}

// Comandos de leitura.

#[tauri::command]
async fn listar_chamadas(
    estado: State<'_, EstadoApp>,
    filtro: FiltroChamadas,
) -> Result<Vec<ChamadaRegistrada>, String> {
    let caminho = caminho_banco_destravado(&estado).await?;
    tokio::task::spawn_blocking(move || uso::consultar(&caminho, &filtro))
        .await
        .map_err(texto)?
        .map_err(texto)
}

#[tauri::command]
async fn resumo_uso(estado: State<'_, EstadoApp>) -> Result<ResumoUso, String> {
    let caminho = caminho_banco_destravado(&estado).await?;
    tokio::task::spawn_blocking(move || uso::resumir(&caminho))
        .await
        .map_err(texto)?
        .map_err(texto)
}

/// Apaga o histórico de chamadas do Inspector (as diferenças do modo sombra ficam). Devolve quantas.
#[tauri::command]
async fn limpar_historico_chamadas(estado: State<'_, EstadoApp>) -> Result<usize, String> {
    let caminho = caminho_banco_destravado(&estado).await?;
    tokio::task::spawn_blocking(move || uso::limpar_historico_em(&caminho))
        .await
        .map_err(texto)?
        .map_err(texto)
}

#[tauri::command]
async fn uso_por_tool(estado: State<'_, EstadoApp>, dias: u32) -> Result<Vec<UsoTool>, String> {
    let dias = dias.clamp(1, 365);
    let caminho = caminho_banco_destravado(&estado).await?;
    tokio::task::spawn_blocking(move || uso::uso_por_tool_em(&caminho, dias))
        .await
        .map_err(texto)?
        .map_err(texto)
}

#[tauri::command]
async fn listar_diferencas(
    estado: State<'_, EstadoApp>,
    filtro: FiltroDiferencas,
) -> Result<Vec<DiferencaRegistrada>, String> {
    let caminho = caminho_banco_destravado(&estado).await?;
    tokio::task::spawn_blocking(move || uso::consultar_diferencas(&caminho, &filtro))
        .await
        .map_err(texto)?
        .map_err(texto)
}

#[tauri::command]
async fn resumo_diferencas(
    estado: State<'_, EstadoApp>,
) -> Result<Vec<ResumoDiferencaTool>, String> {
    let caminho = caminho_banco_destravado(&estado).await?;
    tokio::task::spawn_blocking(move || uso::resumir_diferencas_em(&caminho))
        .await
        .map_err(texto)?
        .map_err(texto)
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
    let alca = Arc::clone(&estado.alca_busca);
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
    Ok(estados_pastas_indexadas(&estado.alca_busca, &lista))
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
    aplicar_pastas_indexadas(&estado.alca_busca, lista).await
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
    aplicar_pastas_indexadas(&estado.alca_busca, lista).await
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
    let alca = Arc::clone(&estado.alca_busca);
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
    Ok(estados_pastas_indexadas(&estado.alca_busca, &lista))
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
async fn listar_rotas(estado: State<'_, EstadoApp>) -> Result<Vec<RotaModulo>, String> {
    let servico = estado.servico.lock().await;
    Ok(servico.porteiro().map_err(texto)?.rotas())
}

#[tauri::command]
async fn listar_regras(estado: State<'_, EstadoApp>) -> Result<Vec<Regra>, String> {
    let servico = estado.servico.lock().await;
    Ok(servico.porteiro().map_err(texto)?.regras())
}

#[tauri::command]
async fn saude_agentes(estado: State<'_, EstadoApp>) -> Result<Vec<SaudeAgente>, String> {
    let servico = estado.servico.lock().await;
    saude_do_servico(&servico)
}

#[tauri::command]
async fn aprovacoes_pendentes(
    estado: State<'_, EstadoApp>,
) -> Result<Vec<PedidoAprovacao>, String> {
    let aprovacoes = estado.servico.lock().await.aprovacoes();
    Ok(aprovacoes.pendentes())
}

#[tauri::command]
async fn aprovacoes_decididas(
    estado: State<'_, EstadoApp>,
) -> Result<Vec<AprovacaoDecidida>, String> {
    let aprovacoes = estado.servico.lock().await.aprovacoes();
    Ok(aprovacoes.decididas_hoje())
}

// Comandos de ação.

#[tauri::command]
async fn definir_rota(
    estado: State<'_, EstadoApp>,
    modulo: String,
    destino: Destino,
) -> Result<Vec<RotaModulo>, String> {
    let servico = estado.servico.lock().await;
    servico
        .porteiro()
        .map_err(texto)?
        .definir_rota(&modulo, destino)
        .map_err(texto)
}

#[tauri::command]
async fn adicionar_regra(
    estado: State<'_, EstadoApp>,
    regra: NovaRegra,
) -> Result<Vec<Regra>, String> {
    let servico = estado.servico.lock().await;
    servico
        .porteiro()
        .map_err(texto)?
        .adicionar_regra(regra)
        .map_err(texto)
}

#[tauri::command]
async fn editar_regra(
    estado: State<'_, EstadoApp>,
    id: String,
    regra: NovaRegra,
) -> Result<Vec<Regra>, String> {
    let servico = estado.servico.lock().await;
    servico
        .porteiro()
        .map_err(texto)?
        .editar_regra(&id, regra)
        .map_err(texto)
}

#[tauri::command]
async fn remover_regra(estado: State<'_, EstadoApp>, id: String) -> Result<Vec<Regra>, String> {
    let servico = estado.servico.lock().await;
    servico
        .porteiro()
        .map_err(texto)?
        .remover_regra(&id)
        .map_err(texto)
}

#[tauri::command]
async fn apontar_agente(
    estado: State<'_, EstadoApp>,
    agente: String,
) -> Result<Vec<SaudeAgente>, String> {
    let tipo = tipo_agente(&agente)?;
    let servico = estado.servico.lock().await;
    servico
        .apontar_agente(tipo, &integracao::pasta_pessoal())
        .map_err(texto)?;
    saude_do_servico(&servico)
}

#[tauri::command]
async fn voltar_agente(
    estado: State<'_, EstadoApp>,
    agente: String,
) -> Result<Vec<SaudeAgente>, String> {
    let tipo = tipo_agente(&agente)?;
    let servico = estado.servico.lock().await;
    servico
        .voltar_agente(tipo, &integracao::pasta_pessoal())
        .map_err(texto)?;
    saude_do_servico(&servico)
}

#[tauri::command]
async fn instalar_hook(
    estado: State<'_, EstadoApp>,
    agente: String,
) -> Result<Vec<SaudeAgente>, String> {
    let tipo = tipo_agente(&agente)?;
    let servico = estado.servico.lock().await;
    servico
        .instalar_hook(tipo, &integracao::pasta_pessoal(), &caminho_exe_hook())
        .map_err(texto)?;
    saude_do_servico(&servico)
}

#[tauri::command]
async fn remover_hook(
    estado: State<'_, EstadoApp>,
    agente: String,
) -> Result<Vec<SaudeAgente>, String> {
    let tipo = tipo_agente(&agente)?;
    let servico = estado.servico.lock().await;
    servico
        .remover_hook(tipo, &integracao::pasta_pessoal())
        .map_err(texto)?;
    saude_do_servico(&servico)
}

#[tauri::command]
async fn gerar_documentacao(estado: State<'_, EstadoApp>) -> Result<Vec<ResultadoArquivo>, String> {
    let servico = estado.servico.lock().await;
    servico
        .gerar_documentacao(&integracao::pasta_pessoal())
        .map_err(texto)
}

#[tauri::command]
async fn decidir_aprovacao(
    estado: State<'_, EstadoApp>,
    id: String,
    aprovado: bool,
) -> Result<bool, String> {
    let aprovacoes = estado.servico.lock().await.aprovacoes();
    Ok(aprovacoes.decidir(&id, aprovado))
}

// Comandos do cofre de segredos (M3).

fn exigir_servico_segredos(alca: &AlcaSegredos) -> Result<Arc<ServicoSegredos>, String> {
    alca.servico().ok_or_else(|| ERRO_COFRE_FECHADO.to_string())
}

pub(crate) fn servico_segredos(estado: &EstadoApp) -> Result<Arc<ServicoSegredos>, String> {
    exigir_servico_segredos(&estado.alca_segredos)
}

pub(crate) async fn emitir_estado_atual(app: &AppHandle, estado: &EstadoApp) {
    let atual = estado.servico.lock().await.estado();
    avisar_mudanca(app, &estado.menu, &atual);
}

#[tauri::command]
async fn estado_segredos(estado: State<'_, EstadoApp>) -> Result<EstadoSegredos, String> {
    if let Some(serv) = estado.alca_segredos.servico() {
        return tokio::task::spawn_blocking(move || serv.estado_segredos())
            .await
            .map_err(texto);
    }

    let (erro, pasta_cofre) = {
        let servico = estado.servico.lock().await;
        let erro = servico
            .estado_nativos()
            .into_iter()
            .find(|m| m.modulo == ai_ecosystem_vault::MODULO)
            .and_then(|m| m.erro);
        let pasta_cofre = servico.config().map(|c| c.pasta_cofre.clone());
        (erro, pasta_cofre)
    };
    let plugin_tem_cofre = match pasta_cofre {
        Some(pasta) => tokio::task::spawn_blocking(move || importacao::plugin_tem_cofre(&pasta))
            .await
            .map_err(texto)?,
        None => false,
    };
    Ok(EstadoSegredos {
        aberto: false,
        erro,
        segredos: 0,
        valores: 0,
        agrupamentos: 0,
        pacotes: 0,
        tools_api: 0,
        instancias: 0,
        plugin_tem_cofre,
        codigo_pendente: false,
    })
}

/// Resumo do catálogo de API (instâncias, tools e requests) para as telas do Environment Keys.
/// Vem do cache do serviço já em JSON (AIE-52): só a primeira chamada depois de destravar monta
/// o resumo.
#[tauri::command]
async fn catalogo_api_resumo(estado: State<'_, EstadoApp>) -> Result<tauri::ipc::Response, String> {
    let serv = servico_segredos(&estado)?;
    let json = tokio::task::spawn_blocking(move || serv.resumo_catalogo_api_json())
        .await
        .map_err(texto)?;
    Ok(tauri::ipc::Response::new(json.as_str().to_string()))
}

/// `true` quando um `.db` ou uma nota mudou depois da última carga do catálogo de API.
#[tauri::command]
async fn catalogo_api_desatualizado(estado: State<'_, EstadoApp>) -> Result<bool, String> {
    Ok(servico_segredos(&estado)?.catalogo_desatualizado())
}

/// Relê os pacotes `.db` e as notas de instância do disco e devolve o resumo novo.
#[tauri::command]
async fn recarregar_catalogo_api(
    estado: State<'_, EstadoApp>,
) -> Result<tauri::ipc::Response, String> {
    let serv = servico_segredos(&estado)?;
    let json = tokio::task::spawn_blocking(move || serv.recarregar_catalogo_api())
        .await
        .map_err(texto)?;
    Ok(tauri::ipc::Response::new(json.as_str().to_string()))
}

#[tauri::command]
async fn listar_segredos(estado: State<'_, EstadoApp>) -> Result<Vec<SegredoResumo>, String> {
    let serv = servico_segredos(&estado)?;
    Ok(serv.resumo_segredos())
}

#[tauri::command]
async fn criar_segredo(
    app: AppHandle,
    estado: State<'_, EstadoApp>,
    novo: NovoSegredo,
) -> Result<(), String> {
    let serv = servico_segredos(&estado)?;
    tokio::task::spawn_blocking(move || serv.criar_segredo(novo))
        .await
        .map_err(texto)?
        .map_err(texto)?;
    emitir_estado_atual(&app, &estado).await;
    Ok(())
}

#[tauri::command]
async fn editar_segredo(
    app: AppHandle,
    estado: State<'_, EstadoApp>,
    nome: String,
    alteracao: AlteracaoSegredo,
) -> Result<(), String> {
    let serv = servico_segredos(&estado)?;
    tokio::task::spawn_blocking(move || serv.editar_segredo(&nome, alteracao))
        .await
        .map_err(texto)?
        .map_err(texto)?;
    emitir_estado_atual(&app, &estado).await;
    Ok(())
}

#[tauri::command]
async fn remover_segredo(
    app: AppHandle,
    estado: State<'_, EstadoApp>,
    nome: String,
) -> Result<bool, String> {
    let serv = servico_segredos(&estado)?;
    let removeu = tokio::task::spawn_blocking(move || serv.remover_segredo(&nome))
        .await
        .map_err(texto)?
        .map_err(texto)?;
    emitir_estado_atual(&app, &estado).await;
    Ok(removeu)
}

#[tauri::command]
async fn listar_valores(estado: State<'_, EstadoApp>) -> Result<Vec<ValorResumo>, String> {
    let serv = servico_segredos(&estado)?;
    Ok(serv.resumo_valores())
}

#[tauri::command]
async fn criar_valor(
    app: AppHandle,
    estado: State<'_, EstadoApp>,
    novo: NovoValor,
) -> Result<(), String> {
    let serv = servico_segredos(&estado)?;
    tokio::task::spawn_blocking(move || serv.criar_valor(novo))
        .await
        .map_err(texto)?
        .map_err(texto)?;
    emitir_estado_atual(&app, &estado).await;
    Ok(())
}

#[tauri::command]
async fn editar_valor(
    app: AppHandle,
    estado: State<'_, EstadoApp>,
    nome: String,
    alteracao: AlteracaoValor,
) -> Result<(), String> {
    let serv = servico_segredos(&estado)?;
    tokio::task::spawn_blocking(move || serv.editar_valor(&nome, alteracao))
        .await
        .map_err(texto)?
        .map_err(texto)?;
    emitir_estado_atual(&app, &estado).await;
    Ok(())
}

#[tauri::command]
async fn remover_valor(
    app: AppHandle,
    estado: State<'_, EstadoApp>,
    nome: String,
) -> Result<bool, String> {
    let serv = servico_segredos(&estado)?;
    let removeu = tokio::task::spawn_blocking(move || serv.remover_valor(&nome))
        .await
        .map_err(texto)?
        .map_err(texto)?;
    emitir_estado_atual(&app, &estado).await;
    Ok(removeu)
}

#[tauri::command]
async fn importar_segredos_plugin(
    app: AppHandle,
    estado: State<'_, EstadoApp>,
    senha_plugin: String,
) -> Result<RelatorioImportacao, String> {
    let serv = servico_segredos(&estado)?;
    let relatorio = tokio::task::spawn_blocking(move || serv.importar_do_plugin(&senha_plugin))
        .await
        .map_err(texto)?
        .map_err(texto)?;
    emitir_estado_atual(&app, &estado).await;
    Ok(relatorio)
}

#[tauri::command]
async fn codigo_recuperacao_pendente(
    estado: State<'_, EstadoApp>,
) -> Result<Option<String>, String> {
    let _ = servico_segredos(&estado)?;
    Ok(estado
        .alca_segredos
        .codigo_pendente()
        .map(|codigo| codigo.to_string()))
}

#[tauri::command]
async fn confirmar_codigo_recuperacao(
    app: AppHandle,
    estado: State<'_, EstadoApp>,
) -> Result<EstadoServico, String> {
    let _ = servico_segredos(&estado)?;
    estado.alca_segredos.confirmar_codigo_pendente();
    let atual = estado.servico.lock().await.estado();
    avisar_mudanca(&app, &estado.menu, &atual);
    Ok(atual)
}

#[tauri::command]
async fn salvar_codigo_recuperacao(app: AppHandle, codigo: String) -> Result<bool, String> {
    let codigo_limpo = codigo.trim().to_string();
    if codigo_limpo.is_empty() {
        return Err("Nenhum código de recuperação disponível para salvar.".to_string());
    }
    let destino: Option<PathBuf> = tokio::task::spawn_blocking(move || {
        let escolhido = app
            .dialog()
            .file()
            .set_title("Salvar código de recuperação")
            .set_file_name("ai-ecosystem-codigo-recuperacao.txt")
            .add_filter("Arquivo de texto", &["txt"])
            .blocking_save_file();
        match escolhido {
            None => Ok(None),
            Some(caminho) => caminho.into_path().map(Some).map_err(|e| e.to_string()),
        }
    })
    .await
    .map_err(texto)??;
    let Some(mut destino) = destino else {
        return Ok(false);
    };
    if destino.extension().is_none() {
        destino.set_extension("txt");
    }
    let conteudo = format!(
        "AI Ecosystem — Código de recuperação\r\n\r\n\
        Guarde este arquivo em um local seguro.\r\n\
        Use este código na tela de destravar para criar uma nova senha caso você a esqueça.\r\n\r\n\
        Código de recuperação:\r\n\
        {codigo_limpo}\r\n"
    );
    tokio::task::spawn_blocking(move || pastas::gravar_atomico(&destino, conteudo.as_bytes()))
        .await
        .map_err(texto)?
        .map_err(texto)?;
    Ok(true)
}

#[tauri::command]
async fn gerar_novo_codigo_recuperacao(
    app: AppHandle,
    estado: State<'_, EstadoApp>,
) -> Result<String, String> {
    let serv = servico_segredos(&estado)?;
    let codigo = tokio::task::spawn_blocking(move || serv.novo_codigo())
        .await
        .map_err(texto)?
        .map_err(texto)?;
    emitir_estado_atual(&app, &estado).await;
    Ok(codigo.to_string())
}

#[tauri::command]
async fn trocar_senha(
    estado: State<'_, EstadoApp>,
    atual: String,
    nova: String,
) -> Result<(), String> {
    let _ = servico_segredos(&estado)?;
    estado
        .servico
        .lock()
        .await
        .trocar_senha(&atual, &nova)
        .await
        .map_err(texto)
}

#[tauri::command]
async fn recuperar_senha(
    app: AppHandle,
    estado: State<'_, EstadoApp>,
    codigo: String,
    nova: String,
) -> Result<usize, String> {
    let descartados = estado
        .servico
        .lock()
        .await
        .recuperar_senha(&codigo, &nova)
        .await
        .map_err(texto)?;
    emitir_estado_atual(&app, &estado).await;
    Ok(descartados)
}

#[tauri::command]
async fn pedidos_segredo_pendentes(
    estado: State<'_, EstadoApp>,
) -> Result<Vec<PedidoSegredo>, String> {
    let _ = servico_segredos(&estado)?;
    Ok(estado.alca_segredos.pedidos().pendentes())
}

#[tauri::command]
async fn responder_pedido_segredo(
    estado: State<'_, EstadoApp>,
    id: String,
    resposta: Option<NovoSegredo>,
) -> Result<bool, String> {
    let _ = servico_segredos(&estado)?;
    Ok(estado.alca_segredos.pedidos().responder(&id, resposta))
}

// Comandos do gerenciador de logs (M5).

/// Estado atual do sincronizador de logs e situação dos hooks do Claude Code.
#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
struct EstadoLogs {
    rota: String,
    ativo: bool,
    modo: String,
    observando: bool,
    rastreadas: usize,
    ignoradas: usize,
    ultima_reconciliacao: Option<String>,
    ultimo_erro: Option<String>,
    pasta_saida: Option<String>,
    hooks: SituacaoHooksLogs,
}

fn validar_nome_pasta_logs(rotulo: &str, valor: &str) -> Result<(), String> {
    if valor.trim().is_empty() {
        return Err(format!("{rotulo} não pode ficar vazio."));
    }
    if valor.contains("..") || valor.contains('\\') || valor.contains(':') {
        return Err(format!(
            "{rotulo} não pode conter \"..\", \"\\\" nem \":\"."
        ));
    }
    Ok(())
}

/// Valida a configuração do sincronizador de logs antes de salvar no config.json.
fn validar_config_logs(config: &ConfigLogs) -> Result<(), String> {
    if config.debounce_segundos > 300 {
        return Err("O debounce precisa ficar entre 0 e 300 segundos.".to_string());
    }
    if !(1..=365).contains(&config.reconciliar_ultimos_dias) {
        return Err("Os dias de reconciliação precisam ficar entre 1 e 365.".to_string());
    }
    validar_nome_pasta_logs("A raiz de projetos", &config.raiz_projetos)?;
    validar_nome_pasta_logs("A pasta de logs do projeto", &config.pasta_logs_projeto)?;
    for pasta in &config.pastas_acompanhadas {
        if !pasta.is_dir() {
            return Err(format!(
                "A pasta acompanhada não existe: {}.",
                pasta.display()
            ));
        }
    }
    if let Some(ref pasta_claude) = config.pasta_claude {
        if !pasta_claude.is_dir() {
            return Err(format!(
                "A pasta do Claude não existe: {}.",
                pasta_claude.display()
            ));
        }
    }
    Ok(())
}

fn hooks_logs_atuais(pasta_pessoal: &Path, exe_hook: &Path) -> SituacaoHooksLogs {
    let settings = integracao::caminho_settings_pessoal(pasta_pessoal);
    integracao::situacao_hooks_logs_claude(&settings, exe_hook)
}

fn montar_estado_logs(alca_logs: &AlcaLogs, pasta_pessoal: &Path, exe_hook: &Path) -> EstadoLogs {
    let hooks = hooks_logs_atuais(pasta_pessoal, exe_hook);
    let Some(valor) = alca_logs.estado() else {
        return EstadoLogs {
            rota: String::new(),
            ativo: false,
            modo: String::new(),
            observando: false,
            rastreadas: 0,
            ignoradas: 0,
            ultima_reconciliacao: None,
            ultimo_erro: None,
            pasta_saida: None,
            hooks,
        };
    };
    let str_campo = |chave: &str| -> String {
        valor
            .get(chave)
            .and_then(serde_json::Value::as_str)
            .unwrap_or_default()
            .to_string()
    };
    let opt_str_campo = |chave: &str| -> Option<String> {
        valor
            .get(chave)
            .and_then(serde_json::Value::as_str)
            .map(str::to_string)
    };
    let usize_campo = |chave: &str| -> usize {
        valor
            .get(chave)
            .and_then(serde_json::Value::as_u64)
            .and_then(|n| usize::try_from(n).ok())
            .unwrap_or(0)
    };
    EstadoLogs {
        rota: str_campo("rota"),
        ativo: valor
            .get("ativo")
            .and_then(serde_json::Value::as_bool)
            .unwrap_or(false),
        modo: str_campo("modo"),
        observando: valor
            .get("observando")
            .and_then(serde_json::Value::as_bool)
            .unwrap_or(false),
        rastreadas: usize_campo("rastreadas"),
        ignoradas: usize_campo("ignoradas"),
        ultima_reconciliacao: opt_str_campo("ultima_reconciliacao"),
        ultimo_erro: opt_str_campo("ultimo_erro"),
        pasta_saida: opt_str_campo("pasta_saida"),
        hooks,
    }
}

async fn atualizar_hooks_logs<F>(estado: &EstadoApp, acao: F) -> Result<SituacaoHooksLogs, String>
where
    F: FnOnce(&Path, &Path, &Path) -> ai_ecosystem_core::Resultado<()> + Send + 'static,
{
    let pasta_backups = {
        let servico = estado.servico.lock().await;
        servico.pasta_dados().join(pastas::PASTA_BACKUPS)
    };
    tokio::task::spawn_blocking(move || {
        let pessoal = integracao::pasta_pessoal();
        let settings = integracao::caminho_settings_pessoal(&pessoal);
        let exe = caminho_exe_hook();
        acao(&settings, &exe, &pasta_backups).map_err(texto)?;
        Ok(integracao::situacao_hooks_logs_claude(&settings, &exe))
    })
    .await
    .map_err(texto)?
}

#[tauri::command]
async fn estado_logs(estado: State<'_, EstadoApp>) -> Result<EstadoLogs, String> {
    let alca = Arc::clone(&estado.alca_logs);
    tokio::task::spawn_blocking(move || {
        montar_estado_logs(&alca, &integracao::pasta_pessoal(), &caminho_exe_hook())
    })
    .await
    .map_err(texto)
}

#[tauri::command]
async fn config_logs(estado: State<'_, EstadoApp>) -> Result<ConfigLogs, String> {
    estado.servico.lock().await.logs().map_err(texto)
}

#[tauri::command]
async fn definir_config_logs(
    estado: State<'_, EstadoApp>,
    config: ConfigLogs,
) -> Result<ConfigLogs, String> {
    let para_validar = config.clone();
    tokio::task::spawn_blocking(move || validar_config_logs(&para_validar))
        .await
        .map_err(texto)??;
    estado
        .servico
        .lock()
        .await
        .definir_logs(config)
        .map_err(texto)
}

#[tauri::command]
async fn situacao_hooks_logs(_estado: State<'_, EstadoApp>) -> Result<SituacaoHooksLogs, String> {
    tokio::task::spawn_blocking(|| {
        hooks_logs_atuais(&integracao::pasta_pessoal(), &caminho_exe_hook())
    })
    .await
    .map_err(texto)
}

#[tauri::command]
async fn instalar_hooks_logs(estado: State<'_, EstadoApp>) -> Result<SituacaoHooksLogs, String> {
    atualizar_hooks_logs(&estado, integracao::instalar_hooks_logs_claude).await
}

#[tauri::command]
async fn remover_hooks_logs(estado: State<'_, EstadoApp>) -> Result<SituacaoHooksLogs, String> {
    atualizar_hooks_logs(&estado, |settings, _exe, pasta_backups| {
        integracao::remover_hooks_logs_claude(settings, pasta_backups)
    })
    .await
}

#[tauri::command]
async fn reconciliar_logs(
    estado: State<'_, EstadoApp>,
    forcar: bool,
) -> Result<RelatorioReconciliacao, String> {
    let alca = Arc::clone(&estado.alca_logs);
    tokio::task::spawn_blocking(move || alca.reconciliar_agora(forcar))
        .await
        .map_err(texto)
}

// Comandos do módulo de scripts, skills e perfil Sobre mim (M6).

/// Resumo do último relatório de sincronização de skills no estado do módulo.
#[derive(Debug, Clone, Default, Serialize, PartialEq, Eq)]
struct UltimoRelatorioSkills {
    mudancas: Vec<String>,
    erros: Vec<String>,
}

/// Situação dos hooks de início de sessão do Claude Code e do Antigravity.
#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
struct SituacoesHooksInicio {
    claude: SituacaoHookInicio,
    antigravity: SituacaoHookInicio,
}

/// Estado atual do módulo `ai-ecosystem-scripts` e dos hooks de início de sessão.
#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
struct EstadoScripts {
    rota: String,
    ativo: bool,
    restricoes_ligadas: bool,
    pastas_permitidas: Vec<String>,
    timeout_maximo_segundos: u64,
    importado_do_plugin: bool,
    scripts: usize,
    skills_ativas: usize,
    observando: bool,
    ultima_sincronizacao: Option<String>,
    ultimo_relatorio: UltimoRelatorioSkills,
    ultimo_erro: Option<String>,
    interpretadores: BTreeMap<String, Option<String>>,
    hooks: SituacoesHooksInicio,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum AgenteHookInicio {
    Claude,
    Antigravity,
}

fn validar_agente_hook_inicio(agente: &str) -> Result<AgenteHookInicio, String> {
    match agente {
        "claude" => Ok(AgenteHookInicio::Claude),
        "antigravity" => Ok(AgenteHookInicio::Antigravity),
        _ => Err(format!(
            "Agente desconhecido para hook de início: {agente}."
        )),
    }
}

/// Valida a configuração do módulo de scripts antes de salvar no config.json.
fn validar_config_scripts(config: &ConfigScripts) -> Result<(), String> {
    if !(1..=3600).contains(&config.timeout_maximo_segundos) {
        return Err("O timeout máximo precisa ficar entre 1 e 3600 segundos.".to_string());
    }
    if config.debounce_segundos > 300 {
        return Err("O debounce precisa ficar entre 0 e 300 segundos.".to_string());
    }
    if !(1_000..=200_000).contains(&config.perfil_limite_caracteres) {
        return Err(
            "O limite de caracteres do perfil precisa ficar entre 1000 e 200000.".to_string(),
        );
    }
    for pasta in &config.pastas_permitidas {
        let limpo = pasta.trim();
        if limpo.is_empty() {
            return Err("A pasta permitida não pode ficar vazia.".to_string());
        }
        if limpo.contains(':')
            || limpo.starts_with('/')
            || limpo.starts_with('\\')
            || Path::new(limpo).is_absolute()
        {
            return Err(format!(
                "A pasta permitida precisa ser relativa ao cofre: {pasta}."
            ));
        }
        if limpo.split(['/', '\\']).any(|parte| parte.trim() == "..") {
            return Err(format!(
                "A pasta permitida não pode conter \"..\": {pasta}."
            ));
        }
    }
    validar_nome_pasta_logs("A pasta do perfil", &config.perfil_pasta)?;
    if config.perfil_moc.trim().is_empty() {
        return Err("O MOC do perfil não pode ficar vazio.".to_string());
    }
    if config
        .perfil_excluir
        .iter()
        .any(|item| item.trim().is_empty())
    {
        return Err("A lista de notas excluídas do perfil não pode ter itens vazios.".to_string());
    }
    for (chave, caminho) in &config.interpretadores {
        if !["python", "node", "bash", "powershell"].contains(&chave.as_str()) {
            return Err(format!("Interpretador desconhecido: {chave}."));
        }
        let limpo = caminho.trim();
        if limpo.is_empty() || !Path::new(limpo).is_file() {
            return Err(format!(
                "O arquivo do interpretador {chave} não existe: {caminho}."
            ));
        }
    }
    Ok(())
}

fn hooks_inicio_atuais(
    pasta_cofre: Option<&Path>,
    pasta_pessoal: &Path,
    exe_hook: &Path,
) -> SituacoesHooksInicio {
    let claude = match pasta_cofre {
        Some(cofre) => {
            let settings = integracao::caminho_settings_cofre(cofre);
            integracao::situacao_hook_inicio_claude(&settings, exe_hook)
        }
        None => SituacaoHookInicio {
            settings: String::new(),
            instalado: false,
            exe: exe_hook.display().to_string(),
            exe_existe: exe_hook.is_file(),
            scripts_antigos: false,
        },
    };
    let arquivo_ag = integracao::caminho_hooks_antigravity(pasta_pessoal);
    let antigravity = integracao::situacao_hook_inicio_antigravity(&arquivo_ag, exe_hook);
    SituacoesHooksInicio {
        claude,
        antigravity,
    }
}

fn montar_estado_scripts(
    alca_scripts: &AlcaScripts,
    pasta_cofre: Option<&Path>,
    pasta_pessoal: &Path,
    exe_hook: &Path,
) -> EstadoScripts {
    let hooks = hooks_inicio_atuais(pasta_cofre, pasta_pessoal, exe_hook);
    let Some(valor) = alca_scripts.estado() else {
        return EstadoScripts {
            rota: String::new(),
            ativo: false,
            restricoes_ligadas: false,
            pastas_permitidas: Vec::new(),
            timeout_maximo_segundos: 0,
            importado_do_plugin: false,
            scripts: 0,
            skills_ativas: 0,
            observando: false,
            ultima_sincronizacao: None,
            ultimo_relatorio: UltimoRelatorioSkills::default(),
            ultimo_erro: None,
            interpretadores: BTreeMap::new(),
            hooks,
        };
    };

    let str_campo = |chave: &str| -> String {
        valor
            .get(chave)
            .and_then(serde_json::Value::as_str)
            .unwrap_or_default()
            .to_string()
    };
    let opt_str_campo = |chave: &str| -> Option<String> {
        valor
            .get(chave)
            .and_then(serde_json::Value::as_str)
            .map(str::to_string)
    };
    let bool_campo = |chave: &str| -> bool {
        valor
            .get(chave)
            .and_then(serde_json::Value::as_bool)
            .unwrap_or(false)
    };
    let usize_campo = |chave: &str| -> usize {
        valor
            .get(chave)
            .and_then(serde_json::Value::as_u64)
            .and_then(|n| usize::try_from(n).ok())
            .unwrap_or(0)
    };
    let lista_str = |v: Option<&serde_json::Value>| -> Vec<String> {
        v.and_then(serde_json::Value::as_array)
            .map(|arr| {
                arr.iter()
                    .filter_map(serde_json::Value::as_str)
                    .map(str::to_string)
                    .collect()
            })
            .unwrap_or_default()
    };

    let mut interpretadores = BTreeMap::new();
    if let Some(mapa) = valor
        .get("interpretadores")
        .and_then(serde_json::Value::as_object)
    {
        for (chave, val) in mapa {
            interpretadores.insert(chave.clone(), val.as_str().map(str::to_string));
        }
    }

    let ultimo_relatorio = UltimoRelatorioSkills {
        mudancas: lista_str(
            valor
                .get("ultimo_relatorio")
                .and_then(|r| r.get("mudancas")),
        ),
        erros: lista_str(valor.get("ultimo_relatorio").and_then(|r| r.get("erros"))),
    };

    EstadoScripts {
        rota: str_campo("rota"),
        ativo: true,
        restricoes_ligadas: bool_campo("restricoes_ligadas"),
        pastas_permitidas: lista_str(valor.get("pastas_permitidas")),
        timeout_maximo_segundos: valor
            .get("timeout_maximo_segundos")
            .and_then(serde_json::Value::as_u64)
            .unwrap_or(0),
        importado_do_plugin: bool_campo("importado_do_plugin"),
        scripts: usize_campo("scripts"),
        skills_ativas: usize_campo("skills_ativas"),
        observando: bool_campo("observando"),
        ultima_sincronizacao: opt_str_campo("ultima_sincronizacao"),
        ultimo_relatorio,
        ultimo_erro: opt_str_campo("ultimo_erro"),
        interpretadores,
        hooks,
    }
}

fn executar_hook_inicio(
    agente: &str,
    instalar: bool,
    pasta_cofre: Option<&Path>,
    pasta_pessoal: &Path,
    exe_hook: &Path,
    pasta_backups: &Path,
) -> Result<SituacoesHooksInicio, String> {
    let alvo = validar_agente_hook_inicio(agente)?;
    let cofre = pasta_cofre.ok_or_else(|| texto(ErroNucleo::NaoConfigurado))?;
    match (alvo, instalar) {
        (AgenteHookInicio::Claude, true) => {
            let settings = integracao::caminho_settings_cofre(cofre);
            integracao::instalar_hook_inicio_claude(&settings, exe_hook, pasta_backups)
                .map_err(texto)?;
        }
        (AgenteHookInicio::Claude, false) => {
            let settings = integracao::caminho_settings_cofre(cofre);
            integracao::remover_hook_inicio_claude(&settings, pasta_backups).map_err(texto)?;
        }
        (AgenteHookInicio::Antigravity, true) => {
            let arquivo = integracao::caminho_hooks_antigravity(pasta_pessoal);
            integracao::instalar_hook_inicio_antigravity(&arquivo, exe_hook, pasta_backups)
                .map_err(texto)?;
        }
        (AgenteHookInicio::Antigravity, false) => {
            let arquivo = integracao::caminho_hooks_antigravity(pasta_pessoal);
            integracao::remover_hook_inicio_antigravity(&arquivo, pasta_backups).map_err(texto)?;
        }
    }
    Ok(hooks_inicio_atuais(Some(cofre), pasta_pessoal, exe_hook))
}

async fn atualizar_hook_inicio(
    estado: &EstadoApp,
    agente: String,
    instalar: bool,
) -> Result<SituacoesHooksInicio, String> {
    let (pasta_cofre, pasta_backups) = {
        let servico = estado.servico.lock().await;
        (
            servico.config().map(|c| c.pasta_cofre.clone()),
            servico.pasta_dados().join(pastas::PASTA_BACKUPS),
        )
    };
    tokio::task::spawn_blocking(move || {
        executar_hook_inicio(
            &agente,
            instalar,
            pasta_cofre.as_deref(),
            &integracao::pasta_pessoal(),
            &caminho_exe_hook(),
            &pasta_backups,
        )
    })
    .await
    .map_err(texto)?
}

#[tauri::command]
async fn estado_scripts(estado: State<'_, EstadoApp>) -> Result<EstadoScripts, String> {
    let pasta_cofre = {
        let servico = estado.servico.lock().await;
        servico.config().map(|c| c.pasta_cofre.clone())
    };
    let alca = Arc::clone(&estado.alca_scripts);
    tokio::task::spawn_blocking(move || {
        montar_estado_scripts(
            &alca,
            pasta_cofre.as_deref(),
            &integracao::pasta_pessoal(),
            &caminho_exe_hook(),
        )
    })
    .await
    .map_err(texto)
}

#[tauri::command]
async fn config_scripts(estado: State<'_, EstadoApp>) -> Result<ConfigScripts, String> {
    if let Some(config) = estado.alca_scripts.configuracao_efetiva() {
        return Ok(config);
    }
    estado.servico.lock().await.scripts().map_err(texto)
}

#[tauri::command]
async fn definir_config_scripts(
    estado: State<'_, EstadoApp>,
    mut config: ConfigScripts,
) -> Result<ConfigScripts, String> {
    config.importou_do_plugin = true;
    let para_validar = config.clone();
    tokio::task::spawn_blocking(move || validar_config_scripts(&para_validar))
        .await
        .map_err(texto)??;
    estado
        .servico
        .lock()
        .await
        .definir_scripts(config)
        .map_err(texto)
}

#[tauri::command]
async fn listar_scripts_permitidos(
    estado: State<'_, EstadoApp>,
) -> Result<Vec<ScriptListado>, String> {
    let alca = Arc::clone(&estado.alca_scripts);
    tokio::task::spawn_blocking(move || alca.listar_scripts())
        .await
        .map_err(texto)
}

#[tauri::command]
async fn sincronizar_skills_agora(estado: State<'_, EstadoApp>) -> Result<RelatorioSkills, String> {
    let alca = Arc::clone(&estado.alca_scripts);
    tokio::task::spawn_blocking(move || alca.sincronizar_agora())
        .await
        .map_err(texto)
}

#[tauri::command]
async fn situacao_hooks_inicio(
    estado: State<'_, EstadoApp>,
) -> Result<SituacoesHooksInicio, String> {
    let pasta_cofre = {
        let servico = estado.servico.lock().await;
        servico.config().map(|c| c.pasta_cofre.clone())
    };
    tokio::task::spawn_blocking(move || {
        hooks_inicio_atuais(
            pasta_cofre.as_deref(),
            &integracao::pasta_pessoal(),
            &caminho_exe_hook(),
        )
    })
    .await
    .map_err(texto)
}

#[tauri::command]
async fn instalar_hook_inicio(
    estado: State<'_, EstadoApp>,
    agente: String,
) -> Result<SituacoesHooksInicio, String> {
    atualizar_hook_inicio(&estado, agente, true).await
}

#[tauri::command]
async fn remover_hook_inicio(
    estado: State<'_, EstadoApp>,
    agente: String,
) -> Result<SituacoesHooksInicio, String> {
    atualizar_hook_inicio(&estado, agente, false).await
}

// Comandos dos módulos Kanban e moldes (M7).

/// Estado atual do módulo `ai-kanban` exposto para a interface.
#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
struct EstadoKanban {
    rota: String,
    quadros: usize,
    tools: usize,
    ultimo_erro: Option<String>,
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
    rota: String,
    moldes: usize,
    problemas: Vec<ProblemaMolde>,
    ultimo_erro: Option<String>,
}

fn contem_caracter_invalido_de_caminho(valor: &str) -> bool {
    valor.chars().any(char::is_control)
        || valor.contains("..")
        || valor
            .chars()
            .any(|c| matches!(c, '\\' | ':' | '*' | '?' | '"' | '<' | '>' | '|'))
}

/// Valida as sobreposições de configuração do Kanban antes de salvar no config.json.
fn validar_config_kanban(config: &ConfigKanban) -> Result<(), String> {
    if let Some(ref pasta) = config.pasta_dos_cards {
        let limpo = pasta.trim();
        if limpo.is_empty() {
            return Err("A pasta dos cards não pode ficar vazia.".to_string());
        }
        if limpo.starts_with('/')
            || limpo.starts_with('~')
            || contem_caracter_invalido_de_caminho(limpo)
        {
            return Err("A pasta dos cards contém caminho ou caracteres inválidos.".to_string());
        }
    }
    if let Some(ref usuario) = config.usuario_ativo {
        let limpo = usuario.trim();
        if limpo.is_empty() {
            return Err("O usuário ativo não pode ficar vazio.".to_string());
        }
        if limpo.contains('/') || contem_caracter_invalido_de_caminho(limpo) {
            return Err("O usuário ativo contém caracteres inválidos de caminho.".to_string());
        }
    }
    for (nome, prompt) in [
        ("ticket", &config.prompt_agente_ticket),
        ("coluna", &config.prompt_agente_coluna),
        ("board", &config.prompt_agente_board),
    ] {
        if let Some(texto) = prompt {
            if texto.trim().is_empty() {
                return Err(format!(
                    "O prompt do agente para {nome} não pode ficar vazio."
                ));
            }
            if texto.chars().count() > LIMITE_PROMPT_AGENTE {
                return Err(format!(
                    "O prompt do agente para {nome} passa de {LIMITE_PROMPT_AGENTE} caracteres."
                ));
            }
        }
    }
    Ok(())
}

/// Tamanho máximo, em caracteres, de cada prompt enviado ao agente pelo botão "Agents".
const LIMITE_PROMPT_AGENTE: usize = 4000;

/// Valida as sobreposições e limites da configuração de moldes antes de salvar no config.json.
fn validar_config_templates(config: &ConfigTemplates) -> Result<(), String> {
    if let Some(ref pasta) = config.pasta_dos_moldes {
        let limpo = pasta.trim();
        if limpo.is_empty() {
            return Err("A pasta dos moldes não pode ficar vazia.".to_string());
        }
        if limpo.starts_with('/')
            || limpo.starts_with('\\')
            || limpo.contains(':')
            || limpo.starts_with('~')
            || Path::new(limpo).is_absolute()
        {
            return Err(
                "A pasta dos moldes precisa ser relativa ao cofre e sem barra inicial.".to_string(),
            );
        }
        if limpo.split(['/', '\\']).any(|parte| parte.trim() == "..")
            || contem_caracter_invalido_de_caminho(limpo)
        {
            return Err("A pasta dos moldes contém \"..\" ou caracteres inválidos.".to_string());
        }
    }
    if let Some(ref regra) = config.regra_de_colisao {
        if !matches!(regra.as_str(), "incremental" | "overwrite" | "error") {
            return Err(
                "A regra de colisão precisa ser incremental, overwrite ou error.".to_string(),
            );
        }
    }
    if let Some(ref pastas) = config.pastas_de_imagem {
        if pastas
            .iter()
            .any(|pasta| pasta.trim().is_empty() || pasta.chars().any(char::is_control))
        {
            return Err("A lista de pastas de imagem não pode ter itens vazios.".to_string());
        }
    }
    if let Some(limite) = config.limite_base64_mb {
        if !limite.is_finite() || !(0.1..=50.0).contains(&limite) {
            return Err("O limite de base64 precisa ficar entre 0,1 e 50 MB.".to_string());
        }
    }
    if let Some(ref formato) = config.formato_data_padrao {
        if formato.trim().is_empty() {
            return Err("O formato de data padrão não pode ficar vazio.".to_string());
        }
    }
    if let Some(ref idioma) = config.idioma_datas {
        let valido = matches!(
            idioma.trim().to_ascii_lowercase().as_str(),
            "pt-br" | "pt" | "en" | "en-us"
        );
        if !valido {
            return Err("O idioma das datas precisa ser pt-BR ou en.".to_string());
        }
    }
    Ok(())
}

fn montar_estado_kanban(alca_kanban: &AlcaKanban) -> EstadoKanban {
    let Some(valor) = alca_kanban.estado() else {
        return EstadoKanban {
            rota: String::new(),
            quadros: 0,
            tools: 0,
            ultimo_erro: None,
        };
    };
    let usize_campo = |chave: &str| -> usize {
        valor
            .get(chave)
            .and_then(serde_json::Value::as_u64)
            .and_then(|n| usize::try_from(n).ok())
            .unwrap_or(0)
    };
    EstadoKanban {
        rota: valor
            .get("rota")
            .and_then(serde_json::Value::as_str)
            .unwrap_or_default()
            .to_string(),
        quadros: usize_campo("quadros"),
        tools: usize_campo("tools"),
        ultimo_erro: valor
            .get("ultimo_erro")
            .and_then(serde_json::Value::as_str)
            .map(str::to_string),
    }
}

fn montar_estado_templates(pasta_dados: &Path) -> EstadoTemplates {
    if !pacote_instalado(pasta_dados, "moldes") {
        return EstadoTemplates {
            rota: String::new(),
            moldes: 0,
            problemas: Vec::new(),
            ultimo_erro: None,
        };
    }
    EstadoTemplates {
        rota: "modulo".to_string(),
        moldes: 0,
        problemas: Vec::new(),
        ultimo_erro: None,
    }
}

#[tauri::command]
async fn estado_kanban(estado: State<'_, EstadoApp>) -> Result<EstadoKanban, String> {
    let alca = Arc::clone(&estado.alca_kanban);
    tokio::task::spawn_blocking(move || montar_estado_kanban(&alca))
        .await
        .map_err(texto)
}

#[tauri::command]
async fn config_kanban(estado: State<'_, EstadoApp>) -> Result<ConfigKanban, String> {
    estado.servico.lock().await.kanban().map_err(texto)
}

#[tauri::command]
async fn definir_config_kanban(
    estado: State<'_, EstadoApp>,
    config: ConfigKanban,
) -> Result<ConfigKanban, String> {
    validar_config_kanban(&config)?;
    estado
        .servico
        .lock()
        .await
        .definir_kanban(config)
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
    validar_config_templates(&config)?;
    estado
        .servico
        .lock()
        .await
        .definir_templates(config)
        .map_err(texto)
}

/// Lê a aparência gravada e monta o CSS do tema e dos trechos ativos.
#[tauri::command]
async fn aparencia_atual() -> Result<aparencia::AparenciaAtiva, String> {
    tokio::task::spawn_blocking(move || {
        let pasta = pastas::pasta_dados();
        aparencia::aparencia_ativa(&pasta).map_err(texto)
    })
    .await
    .map_err(texto)?
}

/// Lista os temas disponíveis (padrão, incluídos e instalados).
#[tauri::command]
async fn listar_temas() -> Result<aparencia::ListaTemas, String> {
    tokio::task::spawn_blocking(move || {
        let pasta = pastas::pasta_dados();
        aparencia::listar_temas(&pasta).map_err(texto)
    })
    .await
    .map_err(texto)?
}

/// Grava a aparência escolhida e avisa a interface.
#[tauri::command]
async fn definir_aparencia(
    app: AppHandle,
    aparencia: aparencia::Aparencia,
) -> Result<aparencia::AparenciaAtiva, String> {
    let ativa = tokio::task::spawn_blocking(move || {
        let pasta = pastas::pasta_dados();
        aparencia::gravar_aparencia(&pasta, &aparencia).map_err(texto)?;
        aparencia::aparencia_ativa(&pasta).map_err(texto)
    })
    .await
    .map_err(texto)??;
    let _ = app.emit(EVENTO_APARENCIA, ativa.clone());
    Ok(ativa)
}

/// Instala um tema a partir de uma pasta.
#[tauri::command]
async fn instalar_tema(pasta: String) -> Result<aparencia::TemaListado, String> {
    tokio::task::spawn_blocking(move || {
        let pasta_dados = pastas::pasta_dados();
        aparencia::instalar_tema_de_pasta(&pasta_dados, Path::new(&pasta)).map_err(texto)
    })
    .await
    .map_err(texto)?
}

/// Remove um tema instalado e avisa a interface.
#[tauri::command]
async fn remover_tema(app: AppHandle, id: String) -> Result<aparencia::AparenciaAtiva, String> {
    let ativa = tokio::task::spawn_blocking(move || {
        let pasta = pastas::pasta_dados();
        aparencia::remover_tema(&pasta, &id).map_err(texto)?;
        aparencia::aparencia_ativa(&pasta).map_err(texto)
    })
    .await
    .map_err(texto)??;
    let _ = app.emit(EVENTO_APARENCIA, ativa.clone());
    Ok(ativa)
}

/// Devolve as variáveis CSS de um tema.
#[tauri::command]
async fn variaveis_tema(id: String) -> Result<aparencia::VariaveisTema, String> {
    tokio::task::spawn_blocking(move || {
        let pasta = pastas::pasta_dados();
        aparencia::variaveis_do_tema(&pasta, &id).map_err(texto)
    })
    .await
    .map_err(texto)?
}

/// Salva um tema criado no editor visual.
#[tauri::command]
async fn salvar_tema(
    tema: aparencia::NovoTema,
    sobrescrever: bool,
) -> Result<aparencia::TemaListado, String> {
    tokio::task::spawn_blocking(move || {
        let pasta = pastas::pasta_dados();
        aparencia::salvar_tema(&pasta, &tema, sobrescrever).map_err(texto)
    })
    .await
    .map_err(texto)?
}

/// Exporta um tema para um destino e devolve o caminho criado.
#[tauri::command]
async fn exportar_tema(id: String, destino: String) -> Result<String, String> {
    tokio::task::spawn_blocking(move || {
        let pasta = pastas::pasta_dados();
        aparencia::exportar_tema(&pasta, &id, Path::new(&destino))
            .map(|caminho| caminho.display().to_string())
            .map_err(texto)
    })
    .await
    .map_err(texto)?
}

/// Lista os trechos CSS da pasta de trechos.
#[tauri::command]
async fn listar_trechos() -> Result<Vec<aparencia::Trecho>, String> {
    tokio::task::spawn_blocking(move || {
        let pasta = pastas::pasta_dados();
        aparencia::listar_trechos(&pasta).map_err(texto)
    })
    .await
    .map_err(texto)?
}

/// Abre a pasta de trechos CSS no Explorer, criando-a se preciso.
#[tauri::command]
async fn abrir_pasta_trechos() -> Result<(), String> {
    tokio::task::spawn_blocking(move || {
        let pasta = pastas::pasta_dados();
        let trechos = aparencia::pasta_trechos(&pasta);
        pastas::garantir_pasta(&trechos).map_err(texto)?;
        std::process::Command::new("explorer.exe")
            .arg(&trechos)
            .spawn()
            .map(|_| ())
            .map_err(texto)
    })
    .await
    .map_err(texto)?
}

/// "Travar segredos" na bandeja.
async fn travar_pela_bandeja(app: AppHandle) {
    let estado = app.state::<EstadoApp>();
    let novo = {
        let mut servico = estado.servico.lock().await;
        let _ = servico.travar_segredos().await;
        servico.estado()
    };
    avisar_mudanca(&app, &estado.menu, &novo);
}

/// Trava e fecha o app; só a primeira chamada tem efeito.
async fn encerrar_e_sair(app: AppHandle) {
    if ENCERRANDO.swap(true, Ordering::SeqCst) {
        return;
    }
    {
        let estado = app.state::<EstadoApp>();
        let mut servico = estado.servico.lock().await;
        let _ = servico.encerrar().await;
    }
    // As janelas flutuantes gravam a posição e fecham no fim da saída.
    sticky_notes::fechar_flutuantes(&app);
    app.exit(0);
}

/// "Sair" na bandeja: pede à interface para salvar as notas e arma o prazo;
/// se a interface não sair nem cancelar a tempo, o app sai assim mesmo.
pub(crate) async fn sair_pela_bandeja(app: AppHandle) {
    let pedido = PEDIDOS_DE_SAIDA.fetch_add(1, Ordering::SeqCst) + 1;
    SAIDA_ARMADA.store(pedido, Ordering::SeqCst);
    let _ = app.emit(EVENTO_SALVAR_ANTES_DE_SAIR, ());
    tokio::time::sleep(LIMITE_SAIDA).await;
    if SAIDA_ARMADA.load(Ordering::SeqCst) == pedido {
        encerrar_e_sair(app).await;
    }
}

/// A interface salvou tudo: trava e fecha o app.
#[tauri::command]
async fn sair_do_app(app: AppHandle) {
    encerrar_e_sair(app).await;
}

/// A interface não conseguiu salvar alguma nota: desarma o prazo da saída e
/// traz a janela para a frente, para o usuário resolver.
#[tauri::command]
fn cancelar_saida(app: AppHandle) {
    SAIDA_ARMADA.store(0, Ordering::SeqCst);
    mostrar_janela(&app);
}

fn pacote_instalado(pasta_dados: &Path, id: &str) -> bool {
    pasta_dados
        .join("modulos")
        .join(id)
        .join("modulo.json")
        .is_file()
}

// Cada alça compartilhada entre o serviço e os comandos é um parâmetro próprio.
#[allow(clippy::too_many_arguments)]
fn criar_servico_app(
    pasta_dados: PathBuf,
    alca_busca: &Arc<AlcaBusca>,
    alca_segredos: &Arc<AlcaSegredos>,
    alca_logs: &Arc<AlcaLogs>,
    alca_scripts: &Arc<AlcaScripts>,
    alca_kanban: &Arc<AlcaKanban>,
    alca_notas: &Arc<AlcaNotas>,
    alca_notificacoes: &Arc<AlcaNotificacoes>,
) -> ai_ecosystem_core::Resultado<Servico> {
    let fabricas: Vec<Arc<dyn FabricaModulo>> = vec![
        Arc::new(FabricaBusca {
            alca: Arc::clone(alca_busca),
        }),
        Arc::new(FabricaSegredos {
            alca: Arc::clone(alca_segredos),
        }),
        Arc::new(FabricaLogs {
            alca: Arc::clone(alca_logs),
        }),
        Arc::new(FabricaScripts {
            alca: Arc::clone(alca_scripts),
        }),
        Arc::new(FabricaKanban {
            alca: Arc::clone(alca_kanban),
        }),
        Arc::new(FabricaNotas {
            alca: Arc::clone(alca_notas),
        }),
        Arc::new(FabricaNotificacoes {
            alca: Arc::clone(alca_notificacoes),
        }),
        Arc::new(ai_ecosystem_git::FabricaGit::default()),
    ];
    let mut servico = Servico::com_fabricas(pasta_dados, fabricas)?;
    servico.definir_recuperador(Arc::new(|pasta_dados, codigo, nova_chave| {
        ai_ecosystem_vault::cofre::recuperar_com_codigo(pasta_dados, codigo, nova_chave)
            .map_err(|e| ErroNucleo::Modulo(e.to_string()))
    }));
    Ok(servico)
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
            let alca_segredos = AlcaSegredos::nova();
            let alca_logs = AlcaLogs::nova();
            let alca_scripts = AlcaScripts::nova();
            let alca_kanban = AlcaKanban::nova();
            let alca_notas = AlcaNotas::nova();
            let alca_notificacoes = AlcaNotificacoes::nova();
            let alca_busca = AlcaBusca::nova();
            let estado_git = Arc::new(git::EstadoGit::novo(pastas::pasta_dados()));
            let mut servico = criar_servico_app(
                pastas::pasta_dados(),
                &alca_busca,
                &alca_segredos,
                &alca_logs,
                &alca_scripts,
                &alca_kanban,
                &alca_notas,
                &alca_notificacoes,
            )?;

            // Mudança no cofre: registra o aviso ANTES de iniciar o serviço para nunca perder a
            // reconciliação inicial nem eventos imediatos.
            let alca_cofre = app.handle().clone();
            let segredos_aviso = alca_segredos.clone();
            let estado_git_cofre = estado_git.clone();
            let pasta_cofre_git = servico.config().map(|c| c.pasta_cofre.clone());
            alca_busca.definir_aviso(Arc::new(move |mudanca| {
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
            let alca_mcp = app.handle().clone();
            servico.definir_aviso_tool_mcp(Some(Arc::new(move |evento| {
                let _ = alca_mcp.emit(EVENTO_TOOL_MCP, evento);
            })));

            // Se o app já foi configurado, abre o cofre e o servidor direto, mantendo só os
            // segredos do Environment Keys travados até o usuário informar a senha.
            if servico.config().is_some() {
                if let Err(erro) = tauri::async_runtime::block_on(servico.iniciar_aberto()) {
                    eprintln!(
                        "ai-ecosystem-app: falha ao iniciar o serviço automaticamente: {erro}"
                    );
                }
                preparar_configuracao_inicial(&servico);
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

            // Notificação nativa de agente (AIE-235): exibe toast na interface e notificação do
            // Windows quando a janela não está em foco.
            let alca_notif_app = app.handle().clone();
            alca_notificacoes.definir_ouvinte(Arc::new(move |notificacao| {
                notificar_windows_se_fora_de_foco(
                    &alca_notif_app,
                    &notificacao.titulo,
                    &notificacao.mensagem,
                );
                let _ = alca_notif_app.emit(EVENTO_NOTIFICACAO_APP, notificacao);
            }));

            // Pedido de criação de segredo novo: avisa a interface e traz a janela para a frente.
            let alca_janela = app.handle().clone();
            alca_segredos
                .pedidos()
                .definir_aviso(Arc::new(move |pedido| {
                    let _ = alca_janela.emit(EVENTO_SEGREDO_PEDIDO, pedido);
                    mostrar_janela(&alca_janela);
                }));

            // Documento preenchido em `.7z` com senha temporária em memória: avisa a interface.
            let alca_entrega = app.handle().clone();
            alca_segredos.definir_aviso_entrega(Some(Arc::new(move |entrega| {
                let dto = agrupamentos::EntregaDocumentoDto::from(entrega);
                let _ = alca_entrega.emit(EVENTO_DOCUMENTO_GERADO, dto);
            })));

            // Proposta de edição nova: avisa a interface e traz a janela para a frente.
            let alca_proposta = app.handle().clone();
            alca_notas
                .propostas()
                .definir_aviso(Arc::new(move |proposta| {
                    let _ = alca_proposta.emit(EVENTO_PROPOSTA, proposta.clone());
                    mostrar_janela(&alca_proposta);
                }));

            let item_status =
                MenuItem::with_id(app, "status", texto_status(&inicial), false, None::<&str>)?;
            let item_abrir = MenuItem::with_id(app, "abrir", "Abrir janela", true, None::<&str>)?;
            let item_aprovacoes =
                MenuItem::with_id(app, "aprovacoes", texto_aprovacoes(0), true, None::<&str>)?;
            let item_inspector =
                MenuItem::with_id(app, "inspector", "Abrir Inspector", true, None::<&str>)?;
            let item_destravar =
                MenuItem::with_id(app, "destravar", "Liberar segredos", false, None::<&str>)?;
            let item_travar =
                MenuItem::with_id(app, "travar", "Travar segredos", false, None::<&str>)?;
            let item_sair = MenuItem::with_id(
                app,
                "sair",
                "Sair (os agentes ficam sem tools)",
                true,
                None::<&str>,
            )?;
            let item_nova_nota = MenuItem::with_id(
                app,
                sticky_notes::ITEM_NOVA_NOTA,
                "Nova nota adesiva",
                true,
                None::<&str>,
            )?;
            let item_foco = MenuItem::with_id(
                app,
                sticky_notes::ITEM_FOCO,
                "Widget de Foco",
                true,
                None::<&str>,
            )?;
            let item_notas = MenuItem::with_id(
                app,
                sticky_notes::ITEM_NOTAS,
                "Ocultar notas",
                true,
                None::<&str>,
            )?;
            let sticky_instalado = pacote_instalado(&pastas::pasta_dados(), "sticky-foco-ditado");
            let separador_1 = PredefinedMenuItem::separator(app)?;
            let separador_2 = PredefinedMenuItem::separator(app)?;
            let separador_3 = PredefinedMenuItem::separator(app)?;
            let menu = if sticky_instalado {
                Menu::with_items(
                    app,
                    &[
                        &item_status,
                        &separador_1,
                        &item_abrir,
                        &item_aprovacoes,
                        &item_inspector,
                        &item_destravar,
                        &item_travar,
                        &separador_2,
                        &item_nova_nota,
                        &item_foco,
                        &item_notas,
                        &separador_3,
                        &item_sair,
                    ],
                )?
            } else {
                Menu::with_items(
                    app,
                    &[
                        &item_status,
                        &separador_1,
                        &item_abrir,
                        &item_aprovacoes,
                        &item_inspector,
                        &item_destravar,
                        &item_travar,
                        &separador_3,
                        &item_sair,
                    ],
                )?
            };
            if sticky_instalado {
                sticky_notes::registrar_item_alternar(item_notas.clone());
            }

            let icone = app
                .default_window_icon()
                .cloned()
                .ok_or("o app está sem ícone")?;
            TrayIconBuilder::with_id("bandeja")
                .icon(icone)
                .tooltip("AI Ecosystem")
                .menu(&menu)
                .on_menu_event(|app, evento| match evento.id.as_ref() {
                    "abrir" => mostrar_janela(app),
                    "destravar" => {
                        mostrar_janela(app);
                        let _ = app.emit(EVENTO_NAVEGAR, "segredos");
                    }
                    "inspector" => {
                        mostrar_janela(app);
                        let _ = app.emit(EVENTO_NAVEGAR, "inspector");
                    }
                    "aprovacoes" => {
                        mostrar_janela(app);
                        let _ = app.emit(EVENTO_NAVEGAR, "aprovacoes");
                    }
                    "travar" => {
                        tauri::async_runtime::spawn(travar_pela_bandeja(app.clone()));
                    }
                    // As janelas flutuantes não podem ser criadas na thread do menu (a principal).
                    sticky_notes::ITEM_NOVA_NOTA => {
                        tauri::async_runtime::spawn(sticky_notes::nova_nota_pela_bandeja(
                            app.clone(),
                        ));
                    }
                    sticky_notes::ITEM_FOCO => {
                        tauri::async_runtime::spawn(sticky_notes::abrir_foco_pela_bandeja(
                            app.clone(),
                        ));
                    }
                    sticky_notes::ITEM_NOTAS => sticky_notes::alternar_notas_pela_bandeja(app),
                    "sair" => {
                        tauri::async_runtime::spawn(sair_pela_bandeja(app.clone()));
                    }
                    _ => {}
                })
                .build(app)?;

            let menu_bandeja = MenuBandeja {
                status: item_status,
                aprovacoes: item_aprovacoes,
                destravar: item_destravar,
                travar: item_travar,
            };
            atualizar_bandeja(&menu_bandeja, &inicial);
            // O número de pedidos pendentes na bandeja acompanha as aprovações do serviço
            // (o mesmo objeto de `aprovacoes_pendentes`); o texto só muda quando o número muda.
            let item_pendentes = menu_bandeja.aprovacoes.clone();
            let aprovacoes_bandeja = aprovacoes.clone();
            tauri::async_runtime::spawn(async move {
                let mut ultimo = 0usize;
                loop {
                    tokio::time::sleep(INTERVALO_BANDEJA_APROVACOES).await;
                    let atual = aprovacoes_bandeja.pendentes().len();
                    if atual != ultimo {
                        ultimo = atual;
                        let _ = item_pendentes.set_text(texto_aprovacoes(atual));
                    }
                }
            });
            let alca_segredos_git = alca_segredos.clone();
            app.manage(EstadoApp {
                servico: Mutex::new(servico),
                alca_segredos,
                alca_logs,
                alca_scripts,
                alca_kanban,
                alca_notas,
                alca_busca,
                skills_kanban: Arc::new(std::sync::Mutex::new(None)),
                menu: menu_bandeja,
            });
            app.manage(estado_git.clone());
            git::iniciar_agendador(app.handle().clone(), alca_segredos_git, estado_git);
            if pacote_instalado(&pastas::pasta_dados(), "sticky-foco-ditado") {
                sticky_notes::iniciar(app.handle());
            }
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
            agentes_encontrados,
            inspecionar_pasta,
            configurar,
            destravar,
            travar,
            destravar_segredos,
            travar_segredos,
            listar_chamadas,
            resumo_uso,
            limpar_historico_chamadas,
            uso_por_tool,
            listar_diferencas,
            resumo_diferencas,
            estado_modulos_nativos,
            reconstruir_indice_cofre,
            pastas_projeto,
            inspecionar_pasta_projeto,
            definir_pastas_projeto,
            pastas_indexadas,
            adicionar_pasta_indexada,
            remover_pasta_indexada,
            reindexar_pasta_indexada,
            listar_rotas,
            definir_rota,
            listar_regras,
            adicionar_regra,
            editar_regra,
            remover_regra,
            saude_agentes,
            apontar_agente,
            voltar_agente,
            instalar_hook,
            remover_hook,
            gerar_documentacao,
            aprovacoes_pendentes,
            aprovacoes_decididas,
            decidir_aprovacao,
            estado_segredos,
            listar_segredos,
            catalogo_api_resumo,
            catalogo_api_desatualizado,
            recarregar_catalogo_api,
            criar_segredo,
            editar_segredo,
            remover_segredo,
            listar_valores,
            criar_valor,
            editar_valor,
            remover_valor,
            importar_segredos_plugin,
            codigo_recuperacao_pendente,
            confirmar_codigo_recuperacao,
            salvar_codigo_recuperacao,
            gerar_novo_codigo_recuperacao,
            trocar_senha,
            recuperar_senha,
            pedidos_segredo_pendentes,
            responder_pedido_segredo,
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
            estado_logs,
            config_logs,
            definir_config_logs,
            situacao_hooks_logs,
            instalar_hooks_logs,
            remover_hooks_logs,
            reconciliar_logs,
            estado_scripts,
            config_scripts,
            definir_config_scripts,
            listar_scripts_permitidos,
            sincronizar_skills_agora,
            situacao_hooks_inicio,
            instalar_hook_inicio,
            remover_hook_inicio,
            estado_kanban,
            config_kanban,
            definir_config_kanban,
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
            aparencia_atual,
            listar_temas,
            definir_aparencia,
            instalar_tema,
            remover_tema,
            variaveis_tema,
            salvar_tema,
            exportar_tema,
            listar_trechos,
            abrir_pasta_trechos,
            sair_do_app,
            cancelar_saida,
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
            busca::busca_estado,
            busca::busca_instalar,
            busca::busca_cancelar_instalacao,
            busca::busca_remover_modelo,
            busca::busca_ativar_modelo,
            busca::busca_motor_iniciar,
            busca::busca_motor_parar,
            busca::busca_perguntar,
            busca::busca_cancelar_pergunta,
            busca_ecossistema::busca_tool_pendentes,
            busca_ecossistema::busca_tool_decidir,
            busca_ecossistema::busca_desbloqueio_pendentes,
            busca_ecossistema::busca_desbloqueio_senha,
            busca_ecossistema::busca_desbloqueio_cancelar,
            busca::busca_acao_aprovar,
            busca::busca_acao_recusar,
            busca_interface::busca_interface_mostrar,
            busca::busca_config_definir,
            busca::busca_raciocinio_medir,
            busca::ia_local_logs_listar,
            busca::ia_local_log_ler,
            busca::ia_local_log_bruto,
            busca::ia_local_log_caminho,
            busca::ia_local_log_apagar,
            busca::ia_local_log_regravar,
            busca::busca_indice_pc_iniciar,
            busca::busca_indice_pc_pausar,
            busca::busca_indice_pc_retomar,
            busca::busca_indice_pc_limpar,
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
            moldes::moldes_listar,
            moldes::molde_schema,
            moldes::molde_previa,
            moldes::molde_criar_nota,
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
            sticky_notes::sticky_listar,
            sticky_notes::sticky_criar,
            sticky_notes::sticky_salvar,
            sticky_notes::sticky_definir_cor,
            sticky_notes::sticky_arquivar,
            sticky_notes::sticky_excluir,
            sticky_notes::foco_ler,
            sticky_notes::foco_adicionar,
            sticky_notes::foco_editar,
            sticky_notes::foco_remover,
            sticky_notes::foco_mover,
            sticky_notes::foco_pular,
            sticky_notes::foco_concluir,
            sticky_notes::foco_timer,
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
mod testes {
    use super::*;

    fn estado(
        configurado: bool,
        destravado: bool,
        segredos_destravados: bool,
        porta: Option<u16>,
    ) -> EstadoServico {
        EstadoServico {
            configurado,
            destravado,
            segredos_destravados,
            codigo_pendente: false,
            porta,
            pasta_cofre: None,
        }
    }

    #[test]
    fn status_nao_configurado() {
        assert_eq!(
            texto_status(&estado(false, false, false, None)),
            "Não configurado"
        );
    }

    #[test]
    fn status_travado() {
        assert_eq!(
            texto_status(&estado(true, true, false, Some(28457))),
            "Ativo (segredos travados), porta 28457"
        );
    }

    #[test]
    fn status_destravado() {
        assert_eq!(
            texto_status(&estado(true, true, true, Some(28457))),
            "Ativo (segredos liberados), porta 28457"
        );
    }

    #[test]
    fn exe_hook_ao_lado_do_app() {
        let caminho = caminho_exe_hook();
        assert!(caminho.ends_with("ai-ecosystem-hook.exe"));
        assert_eq!(
            caminho.file_name().and_then(|nome| nome.to_str()),
            Some("ai-ecosystem-hook.exe")
        );
    }

    struct PastaTemp {
        raiz: PathBuf,
    }

    impl PastaTemp {
        fn nova(sufixo: &str) -> Self {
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

    fn porta_livre() -> u32 {
        let listener = std::net::TcpListener::bind("127.0.0.1:0").expect("reservar porta livre");
        u32::from(listener.local_addr().expect("ler porta").port())
    }

    #[tokio::test]
    async fn ciclo_completo_segredos_troca_travamento_e_recuperacao() {
        use ai_ecosystem_vault::modelo::{Aprovacao, TipoSegredo, ValorSecreto};
        use std::collections::BTreeMap;

        let temp = PastaTemp::nova("segredos");
        let dados = temp.raiz.join("dados");
        let cofre = temp.raiz.join("cofre");
        std::fs::create_dir_all(&dados).expect("criar dados");
        std::fs::create_dir_all(&cofre).expect("criar cofre");

        let alca = AlcaSegredos::nova();
        let mut servico = criar_servico_app(
            dados,
            &AlcaBusca::nova(),
            &alca,
            &AlcaLogs::nova(),
            &AlcaScripts::nova(),
            &AlcaKanban::nova(),
            &AlcaNotas::nova(),
            &AlcaNotificacoes::nova(),
        )
        .expect("criar servico do app");

        // Ao configurar pela primeira vez, gera o código de recuperação e o mantém idempotente até confirmação.
        servico
            .configurar(cofre, porta_livre(), "senha-inicial-123")
            .await
            .expect("configurar");
        assert!(servico.estado().codigo_pendente);
        let codigo = alca
            .codigo_pendente()
            .expect("codigo pendente ao criar cofre");
        let codigo_repetido = alca
            .codigo_pendente()
            .expect("leitura repetida preserva codigo pendente");
        assert_eq!(codigo.as_str(), codigo_repetido.as_str());
        assert!(alca.confirmar_codigo_pendente());
        assert!(alca.codigo_pendente().is_none());
        assert!(!servico.estado().codigo_pendente);

        // Cria um segredo e emite token com token do plugin associado.
        {
            let segredos = exigir_servico_segredos(&alca).expect("cofre aberto");
            segredos
                .criar_segredo(NovoSegredo {
                    nome: "CHAVE_API".into(),
                    tipo: TipoSegredo::Bearer,
                    usuario: None,
                    valor: ValorSecreto::novo("segredo-teste-nao-logar"),
                    descricao: "Token de teste".into(),
                    hosts_permitidos: vec!["api.exemplo.com".into()],
                    qualquer_host: false,
                    acesso_total: false,
                    http_localhost: false,
                    posicao_url: false,
                    posicao_corpo: false,
                    aprovacao: Aprovacao::Never,
                })
                .expect("criar segredo");
            assert_eq!(segredos.resumo_segredos().len(), 1);
        }

        let mut tokens_plugin = BTreeMap::new();
        tokens_plugin.insert("vault-search".into(), "token-plugin-antigo".into());
        let token_app = servico
            .emitir_token("agente", "claude-code", &tokens_plugin)
            .expect("emitir token");
        assert!(!token_app.is_empty());

        // Troca a senha destravado: senha antiga para de abrir; nova senha abre e mantém segredo.
        servico
            .trocar_senha("senha-inicial-123", "senha-trocada-456")
            .await
            .expect("trocar senha");
        servico.travar().await.expect("travar");
        assert_eq!(
            exigir_servico_segredos(&alca).err(),
            Some(ERRO_COFRE_FECHADO.to_string())
        );

        let err_antiga = servico.destravar("senha-inicial-123").await.unwrap_err();
        assert!(matches!(err_antiga, ErroNucleo::SenhaIncorreta));

        servico
            .destravar("senha-trocada-456")
            .await
            .expect("destravar com nova senha");
        assert_eq!(
            exigir_servico_segredos(&alca)
                .expect("cofre reaberto")
                .resumo_segredos()
                .len(),
            1
        );

        // Recuperação exige app travado; descarta token do plugin e recifra cofre para a nova senha.
        assert!(servico
            .recuperar_senha(&codigo, "senha-recuperada-789")
            .await
            .is_err());
        servico.travar().await.expect("travar para recuperar");
        let descartados = servico
            .recuperar_senha(&codigo, "senha-recuperada-789")
            .await
            .expect("recuperar senha");
        assert_eq!(descartados, 1);

        servico
            .destravar("senha-recuperada-789")
            .await
            .expect("destravar apos recuperacao");
        let resumo = exigir_servico_segredos(&alca)
            .expect("cofre aberto apos recuperacao")
            .resumo_segredos();
        assert_eq!(resumo.len(), 1);
        assert_eq!(resumo[0].nome, "CHAVE_API");

        servico.travar().await.expect("travar no fim");
    }

    #[test]
    fn validar_config_logs_aceita_padrao() {
        let mut cfg = ConfigLogs::default();
        assert!(validar_config_logs(&cfg).is_ok());

        let temp = PastaTemp::nova("logs-valido");
        let extra = temp.raiz.join("extra");
        let claude = temp.raiz.join("claude");
        std::fs::create_dir_all(&extra).expect("criar pasta extra");
        std::fs::create_dir_all(&claude).expect("criar pasta claude");

        cfg.debounce_segundos = 300;
        cfg.reconciliar_ultimos_dias = 365;
        cfg.pastas_acompanhadas = vec![extra];
        cfg.pasta_claude = Some(claude);
        assert!(validar_config_logs(&cfg).is_ok());
    }

    #[test]
    fn validar_config_logs_recusa_debounce_alto() {
        let mut cfg = ConfigLogs {
            debounce_segundos: 500,
            ..Default::default()
        };
        assert!(validar_config_logs(&cfg).is_err());

        cfg.debounce_segundos = 301;
        assert!(validar_config_logs(&cfg).is_err());

        cfg.debounce_segundos = 4;
        cfg.reconciliar_ultimos_dias = 0;
        assert!(validar_config_logs(&cfg).is_err());

        cfg.reconciliar_ultimos_dias = 366;
        assert!(validar_config_logs(&cfg).is_err());
    }

    #[test]
    fn validar_config_logs_recusa_pasta_inexistente() {
        let temp = PastaTemp::nova("logs-inexistente");
        let inexistente = temp.raiz.join("nao-existe");

        let cfg = ConfigLogs {
            pastas_acompanhadas: vec![inexistente.clone()],
            ..Default::default()
        };
        assert!(validar_config_logs(&cfg).is_err());

        let cfg_claude = ConfigLogs {
            pasta_claude: Some(inexistente),
            ..Default::default()
        };
        assert!(validar_config_logs(&cfg_claude).is_err());
    }

    #[test]
    fn validar_config_logs_recusa_nome_com_barra() {
        for invalido in ["a\\b", "../fora", "C:pasta", "  "] {
            let cfg_raiz = ConfigLogs {
                raiz_projetos: invalido.to_string(),
                ..Default::default()
            };
            assert!(
                validar_config_logs(&cfg_raiz).is_err(),
                "raiz_projetos deveria falhar para {invalido:?}"
            );

            let cfg_logs = ConfigLogs {
                pasta_logs_projeto: invalido.to_string(),
                ..Default::default()
            };
            assert!(
                validar_config_logs(&cfg_logs).is_err(),
                "pasta_logs_projeto deveria falhar para {invalido:?}"
            );
        }
    }

    #[tokio::test]
    async fn estado_logs_travado_devolve_inativo() {
        let temp = PastaTemp::nova("logs-travado");
        let dados = temp.raiz.join("dados");
        let cofre = temp.raiz.join("cofre");
        let pessoal = temp.raiz.join("pessoal");
        std::fs::create_dir_all(&dados).expect("criar dados");
        std::fs::create_dir_all(&cofre).expect("criar cofre");
        std::fs::create_dir_all(&pessoal).expect("criar pessoal");
        let exe = temp.raiz.join(NOME_EXE_HOOK);

        let alca_logs = AlcaLogs::nova();
        let inicial = montar_estado_logs(&alca_logs, &pessoal, &exe);
        assert!(!inicial.ativo);
        assert!(inicial.rota.is_empty());
        assert!(inicial.modo.is_empty());
        assert!(!inicial.observando);
        assert_eq!(inicial.rastreadas, 0);
        assert_eq!(inicial.ignoradas, 0);
        assert!(inicial.ultima_reconciliacao.is_none());
        assert!(inicial.ultimo_erro.is_none());
        assert!(inicial.pasta_saida.is_none());
        assert!(!inicial.hooks.instalado);
        assert!(!inicial.hooks.exe_existe);
        assert!(!inicial.hooks.plugin_antigo);

        // Após configurar e travar, a alça volta a ser limpa e estado continua inativo.
        let mut servico = criar_servico_app(
            dados,
            &AlcaBusca::nova(),
            &AlcaSegredos::nova(),
            &alca_logs,
            &AlcaScripts::nova(),
            &AlcaKanban::nova(),
            &AlcaNotas::nova(),
            &AlcaNotificacoes::nova(),
        )
        .expect("criar servico do app");
        servico
            .configurar(cofre, porta_livre(), "senha-inicial-123")
            .await
            .expect("configurar");
        assert!(alca_logs.estado().is_some());

        servico.travar().await.expect("travar");
        let travado = montar_estado_logs(&alca_logs, &pessoal, &exe);
        assert!(!travado.ativo);
        assert!(travado.rota.is_empty());
        assert!(travado.modo.is_empty());
        assert_eq!(travado.rastreadas, 0);
        assert_eq!(travado.ignoradas, 0);
    }

    #[test]
    fn validar_config_scripts_aceita_padrao() {
        let mut cfg = ConfigScripts::default();
        assert!(validar_config_scripts(&cfg).is_ok());

        let temp = PastaTemp::nova("scripts-valido");
        let exe = temp.raiz.join("python-falso.exe");
        std::fs::write(&exe, b"bin").expect("criar exe falso");

        cfg.pastas_permitidas = vec!["scripts".to_string(), "Knowledge/Scripts".to_string()];
        cfg.timeout_maximo_segundos = 3600;
        cfg.debounce_segundos = 300;
        cfg.perfil_limite_caracteres = 200_000;
        cfg.interpretadores
            .insert("python".to_string(), exe.display().to_string());
        assert!(validar_config_scripts(&cfg).is_ok());
    }

    #[test]
    fn validar_config_scripts_recusa_timeout_zero() {
        let cfg_zero = ConfigScripts {
            timeout_maximo_segundos: 0,
            ..Default::default()
        };
        assert!(validar_config_scripts(&cfg_zero).is_err());

        let cfg_alto = ConfigScripts {
            timeout_maximo_segundos: 3601,
            ..Default::default()
        };
        assert!(validar_config_scripts(&cfg_alto).is_err());
    }

    #[test]
    fn validar_config_scripts_recusa_pasta_com_ponto_ponto() {
        for invalida in ["../fora", "scripts/../fora", "a\\..\\b"] {
            let cfg = ConfigScripts {
                pastas_permitidas: vec![invalida.to_string()],
                ..Default::default()
            };
            assert!(
                validar_config_scripts(&cfg).is_err(),
                "pasta_permitida deveria falhar para {invalida:?}"
            );
        }
    }

    #[test]
    fn validar_config_scripts_recusa_pasta_absoluta() {
        for invalida in [
            "C:\\Windows",
            "C:/Windows",
            "/etc",
            "\\servidor\\pasta",
            "C:pasta",
        ] {
            let cfg = ConfigScripts {
                pastas_permitidas: vec![invalida.to_string()],
                ..Default::default()
            };
            assert!(
                validar_config_scripts(&cfg).is_err(),
                "pasta_permitida deveria falhar para {invalida:?}"
            );
        }
    }

    #[test]
    fn validar_config_scripts_recusa_interpretador_inexistente() {
        let temp = PastaTemp::nova("scripts-interp");
        let inexistente = temp.raiz.join("nao-existe.exe");

        let mut cfg = ConfigScripts::default();
        cfg.interpretadores
            .insert("python".to_string(), inexistente.display().to_string());
        assert!(validar_config_scripts(&cfg).is_err());
    }

    #[test]
    fn validar_config_scripts_recusa_chave_de_interpretador_invalida() {
        let temp = PastaTemp::nova("scripts-chave");
        let exe = temp.raiz.join("ruby.exe");
        std::fs::write(&exe, b"bin").expect("criar exe");

        let mut cfg = ConfigScripts::default();
        cfg.interpretadores
            .insert("ruby".to_string(), exe.display().to_string());
        assert!(validar_config_scripts(&cfg).is_err());
    }

    #[tokio::test]
    async fn estado_scripts_travado_devolve_inativo() {
        let temp = PastaTemp::nova("scripts-travado");
        let dados = temp.raiz.join("dados");
        let cofre = temp.raiz.join("cofre");
        let pessoal = temp.raiz.join("pessoal");
        std::fs::create_dir_all(&dados).expect("criar dados");
        std::fs::create_dir_all(&cofre).expect("criar cofre");
        std::fs::create_dir_all(&pessoal).expect("criar pessoal");
        let exe = temp.raiz.join(NOME_EXE_HOOK);

        let alca_scripts = AlcaScripts::nova();
        let inicial = montar_estado_scripts(&alca_scripts, Some(&cofre), &pessoal, &exe);
        assert!(!inicial.ativo);
        assert!(inicial.rota.is_empty());
        assert!(!inicial.restricoes_ligadas);
        assert!(inicial.pastas_permitidas.is_empty());
        assert_eq!(inicial.scripts, 0);
        assert_eq!(inicial.skills_ativas, 0);
        assert!(!inicial.observando);
        assert!(inicial.ultima_sincronizacao.is_none());
        assert!(inicial.ultimo_erro.is_none());
        assert!(inicial.interpretadores.is_empty());
        assert!(!inicial.hooks.claude.instalado);
        assert!(!inicial.hooks.antigravity.instalado);

        let mut servico = criar_servico_app(
            dados,
            &AlcaBusca::nova(),
            &AlcaSegredos::nova(),
            &AlcaLogs::nova(),
            &alca_scripts,
            &AlcaKanban::nova(),
            &AlcaNotas::nova(),
            &AlcaNotificacoes::nova(),
        )
        .expect("criar servico do app");
        servico
            .configurar(cofre.clone(), porta_livre(), "senha-inicial-123")
            .await
            .expect("configurar");
        assert!(alca_scripts.estado().is_some());
        let aberto = montar_estado_scripts(&alca_scripts, Some(&cofre), &pessoal, &exe);
        assert!(aberto.ativo);
        assert_eq!(aberto.rota, "plugin");

        servico.travar().await.expect("travar");
        let travado = montar_estado_scripts(&alca_scripts, Some(&cofre), &pessoal, &exe);
        assert!(!travado.ativo);
        assert!(travado.rota.is_empty());
        assert_eq!(travado.scripts, 0);
        assert_eq!(travado.skills_ativas, 0);
    }

    #[test]
    fn instalar_hook_inicio_recusa_agente_desconhecido() {
        assert!(validar_agente_hook_inicio("gemini").is_err());
        assert!(validar_agente_hook_inicio("outro").is_err());
        assert_eq!(
            validar_agente_hook_inicio("claude"),
            Ok(AgenteHookInicio::Claude)
        );
        assert_eq!(
            validar_agente_hook_inicio("antigravity"),
            Ok(AgenteHookInicio::Antigravity)
        );

        let temp = PastaTemp::nova("hook-inicio-agente");
        let cofre = temp.raiz.join("cofre");
        let pessoal = temp.raiz.join("pessoal");
        let backups = temp.raiz.join("backups");
        let exe = temp.raiz.join(NOME_EXE_HOOK);
        assert!(
            executar_hook_inicio("gemini", true, Some(&cofre), &pessoal, &exe, &backups).is_err()
        );
    }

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

        let alca_kanban = AlcaKanban::nova();
        let mut servico = criar_servico_app(
            dados.clone(),
            &AlcaBusca::nova(),
            &AlcaSegredos::nova(),
            &AlcaLogs::nova(),
            &AlcaScripts::nova(),
            &alca_kanban,
            &AlcaNotas::nova(),
            &AlcaNotificacoes::nova(),
        )
        .expect("criar servico do app");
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

        let est_kanban = montar_estado_kanban(&alca_kanban);
        assert_eq!(est_kanban.rota, "servico");
        assert_eq!(est_kanban.quadros, 1);
        assert_eq!(est_kanban.tools, 19);
        assert!(est_kanban.ultimo_erro.is_none());

        // Sem o módulo opcional `moldes` instalado, o estado de templates fica vazio.
        let est_templates = montar_estado_templates(&dados);
        assert!(est_templates.rota.is_empty());

        servico.travar().await.expect("travar");
        assert!(alca_kanban.estado().is_none());
        let travado_kanban = montar_estado_kanban(&alca_kanban);
        assert!(travado_kanban.rota.is_empty());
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

        let alca_kanban = AlcaKanban::nova();
        let mut servico = criar_servico_app(
            dados,
            &AlcaBusca::nova(),
            &AlcaSegredos::nova(),
            &AlcaLogs::nova(),
            &AlcaScripts::nova(),
            &alca_kanban,
            &AlcaNotas::nova(),
            &AlcaNotificacoes::nova(),
        )
        .expect("criar servico do app");
        servico
            .configurar(cofre.clone(), porta_livre(), "senha-inicial-123")
            .await
            .expect("configurar");

        let porteiro = servico.porteiro().expect("porteiro aberto");
        porteiro
            .definir_rota("ai-kanban", Destino::Servico)
            .expect("rota servico kanban");

        assert_eq!(montar_estado_kanban(&alca_kanban).rota, "servico");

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

        let resp_templates = porteiro
            .chamar_tool(&ctx, json!({ "name": "list_templates", "arguments": {} }))
            .await
            .expect("chamar list_templates");
        assert_ne!(
            resp_templates.get("isError").and_then(Value::as_bool),
            Some(true),
            "list_templates falhou: {resp_templates}"
        );
        let texto_templates = resp_templates["content"][0]["text"]
            .as_str()
            .expect("texto templates");
        let json_templates: Value = serde_json::from_str(texto_templates).expect("json templates");
        assert_eq!(json_templates["templates"][0]["id"], "nota_teste");

        servico.travar().await.expect("travar no fim");
    }

    #[test]
    fn validar_config_templates_recusa_valores_invalidos() {
        assert!(validar_config_templates(&ConfigTemplates::default()).is_ok());

        let valido = ConfigTemplates {
            pasta_dos_moldes: Some("Templates/AI".to_string()),
            regra_de_colisao: Some("incremental".to_string()),
            pastas_de_imagem: Some(vec!["{tmpdir}".to_string(), "{tmpdir}/claude".to_string()]),
            limite_base64_mb: Some(2.0),
            links_markdown_classicos: Some(false),
            formato_data_padrao: Some("DD/MM/YYYY".to_string()),
            idioma_datas: Some("en".to_string()),
            ler_dados_do_plugin: true,
        };
        assert!(validar_config_templates(&valido).is_ok());

        assert!(validar_config_templates(&ConfigTemplates {
            idioma_datas: Some("pt-BR".to_string()),
            ..ConfigTemplates::default()
        })
        .is_ok());
        for formato_invalido in ["", "   ", "\t\n"] {
            assert_eq!(
                validar_config_templates(&ConfigTemplates {
                    formato_data_padrao: Some(formato_invalido.to_string()),
                    ..ConfigTemplates::default()
                }),
                Err("O formato de data padrão não pode ficar vazio.".to_string()),
                "formato_data_padrao={formato_invalido:?} deveria falhar"
            );
        }
        for idioma_invalido in ["", "pt", "PT-BR", "pt-br", "es", "en-US", " en"] {
            assert_eq!(
                validar_config_templates(&ConfigTemplates {
                    idioma_datas: Some(idioma_invalido.to_string()),
                    ..ConfigTemplates::default()
                }),
                Err("O idioma das datas precisa ser pt-BR ou en.".to_string()),
                "idioma_datas={idioma_invalido:?} deveria falhar"
            );
        }

        for regra in ["overwrite", "error"] {
            assert!(validar_config_templates(&ConfigTemplates {
                regra_de_colisao: Some(regra.to_string()),
                ..ConfigTemplates::default()
            })
            .is_ok());
        }
        for limite in [0.1, 50.0] {
            assert!(validar_config_templates(&ConfigTemplates {
                limite_base64_mb: Some(limite),
                ..ConfigTemplates::default()
            })
            .is_ok());
        }

        for limite_invalido in [0.0, -1.0, 0.09, 50.1, 51.0, f64::NAN, f64::INFINITY] {
            assert!(
                validar_config_templates(&ConfigTemplates {
                    limite_base64_mb: Some(limite_invalido),
                    ..ConfigTemplates::default()
                })
                .is_err(),
                "limite_base64_mb={limite_invalido} deveria falhar"
            );
        }

        for regra_invalida in ["", "append", "invalida"] {
            assert!(
                validar_config_templates(&ConfigTemplates {
                    regra_de_colisao: Some(regra_invalida.to_string()),
                    ..ConfigTemplates::default()
                })
                .is_err(),
                "regra={regra_invalida:?} deveria falhar"
            );
        }

        for pasta_invalida in [
            "",
            "   ",
            "../fora",
            "Moldes/../fora",
            "/Moldes",
            "\\Moldes",
            "C:\\Moldes",
        ] {
            assert!(
                validar_config_templates(&ConfigTemplates {
                    pasta_dos_moldes: Some(pasta_invalida.to_string()),
                    ..ConfigTemplates::default()
                })
                .is_err(),
                "pasta_dos_moldes={pasta_invalida:?} deveria falhar"
            );
        }

        assert!(validar_config_templates(&ConfigTemplates {
            pastas_de_imagem: Some(vec!["{tmpdir}".to_string(), "  ".to_string()]),
            ..ConfigTemplates::default()
        })
        .is_err());
    }

    #[test]
    fn validar_config_kanban_recusa_vazios() {
        assert!(validar_config_kanban(&ConfigKanban::default()).is_ok());
        assert!(validar_config_kanban(&ConfigKanban {
            pasta_dos_cards: Some("Cards/{{boardName}}".to_string()),
            usuario_ativo: Some("João Silva".to_string()),
            ler_dados_do_plugin: false,
            prompt_agente_ticket: Some("Faça o ticket {chave}.".to_string()),
            ..ConfigKanban::default()
        })
        .is_ok());

        for invalido in [
            String::new(),
            "   ".to_string(),
            "x".repeat(LIMITE_PROMPT_AGENTE + 1),
        ] {
            assert!(
                validar_config_kanban(&ConfigKanban {
                    prompt_agente_coluna: Some(invalido.clone()),
                    ..ConfigKanban::default()
                })
                .is_err(),
                "prompt_agente_coluna de {} caracteres deveria falhar",
                invalido.chars().count()
            );
        }

        for invalida in [
            "",
            "   ",
            "../fora",
            "/absoluta",
            "a\\b",
            "C:cards",
            "cards*?",
        ] {
            assert!(
                validar_config_kanban(&ConfigKanban {
                    pasta_dos_cards: Some(invalida.to_string()),
                    ..ConfigKanban::default()
                })
                .is_err(),
                "pasta_dos_cards={invalida:?} deveria falhar"
            );
        }

        for invalido in ["", "   ", "../fora", "a/b", "a\\b", "C:nome", "nome:1"] {
            assert!(
                validar_config_kanban(&ConfigKanban {
                    usuario_ativo: Some(invalido.to_string()),
                    ..ConfigKanban::default()
                })
                .is_err(),
                "usuario_ativo={invalido:?} deveria falhar"
            );
        }
    }
}
