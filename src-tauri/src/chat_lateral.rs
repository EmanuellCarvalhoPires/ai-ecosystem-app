//! Adapter Tauri do chat lateral nos comentários do Kanban (AIE-74): expõe os 9 comandos IPC,
//! resolve contexto do Kanban/logs/segredos e delega a orquestração para `core::chat_lateral`.

use std::path::{Path, PathBuf};
use std::sync::{Arc, OnceLock};

use ai_ecosystem_core::chat_lateral::{
    agora_ms, AmbienteChatLateral, CallbackAndamento, ComentarioTicketChat, ContextoChatTicket,
    ContextoTicketChat, EscolhaMotorChat, ExecutorCliSistema, GestorChatLateral, ItemChecklistChat,
    LogVinculadoTicket, MotivoEncerramento, MotorChatLateral, RespostaEstadoChatLateral,
};
use ai_ecosystem_core::clis::chave_claude_ativa_salva;
use ai_ecosystem_core::pastas;
use ai_ecosystem_kanban::servico::ServicoKanban;
use ai_ecosystem_kanban::ticket::Agora;
use ai_ecosystem_logs::atividade::{avaliar_log, LimitesAtividade, SituacaoLog};
use serde::Serialize;
use tauri::{AppHandle, Emitter, State};

use super::notas::em_segundo_plano;
use super::{texto, EstadoApp};

/// Evento emitido quando uma pergunta do chat lateral começa ou termina (AIE-82).
const EVENTO_CHAT_MUDOU: &str = "kanban-chat-mudou";

/// Carga do evento `kanban-chat-mudou`.
#[derive(Debug, Clone, Serialize)]
struct MudancaChat {
    ticket_caminho: String,
    em_andamento: bool,
}

static APP_EVENTOS: OnceLock<AppHandle> = OnceLock::new();
static GESTOR_CHAT: OnceLock<Arc<GestorChatLateral>> = OnceLock::new();

fn gestor() -> &'static Arc<GestorChatLateral> {
    GESTOR_CHAT.get_or_init(|| {
        let ao_mudar: CallbackAndamento = Arc::new(|ticket_caminho, em_andamento| {
            if let Some(app) = APP_EVENTOS.get() {
                let _ = app.emit(
                    EVENTO_CHAT_MUDOU,
                    MudancaChat {
                        ticket_caminho: ticket_caminho.to_string(),
                        em_andamento,
                    },
                );
            }
        });
        Arc::new(GestorChatLateral::novo(
            Arc::new(ExecutorCliSistema),
            ao_mudar,
        ))
    })
}

struct ContextoKanbanTauri {
    servico: Arc<ServicoKanban>,
    raiz_cofre: PathBuf,
}

impl ContextoChatTicket for ContextoKanbanTauri {
    fn obter_ticket(&self, ticket_caminho: &str) -> Result<Option<ContextoTicketChat>, String> {
        let ticket = self
            .servico
            .obter_ticket_com_agora(ticket_caminho, "", &Agora::agora())
            .map_err(texto)?;
        let Some(t) = ticket else {
            return Ok(None);
        };
        let agora = agora_ms();
        let logs = t
            .logs
            .iter()
            .filter_map(|vinculo| {
                let rel = vinculo
                    .path
                    .as_deref()
                    .map(str::trim)
                    .filter(|s| !s.is_empty())?;
                let aval = avaliar_log(&self.raiz_cofre, rel, agora, LimitesAtividade::default());
                Some(LogVinculadoTicket {
                    caminho_relativo: rel.to_string(),
                    ativo: aval.situacao == SituacaoLog::Ativo,
                })
            })
            .collect();

        Ok(Some(ContextoTicketChat {
            chave: t.key.clone().unwrap_or_else(|| t.file_title.clone()),
            titulo: t.title.clone().unwrap_or_else(|| t.file_title.clone()),
            status: t.status,
            descricao: t.description,
            contexto_regras: t.context_rules,
            checklist: t
                .checklists
                .into_iter()
                .map(|i| ItemChecklistChat {
                    texto: i.text,
                    concluido: i.completed,
                })
                .collect(),
            comentarios: t
                .comments
                .into_iter()
                .map(|c| ComentarioTicketChat {
                    autor: c.author,
                    conteudo: c.content,
                })
                .collect(),
            logs,
        }))
    }
}

fn resolver_token_claude(estado: &EstadoApp, pasta_dados: &Path) -> Option<String> {
    let nome = chave_claude_ativa_salva(pasta_dados)?;
    estado
        .alcas
        .segredos
        .servico()?
        .com_valor_segredo(&nome, str::to_string)
}

async fn pasta_trabalho_cli(estado: &EstadoApp, raiz_cofre: &Path) -> PathBuf {
    let servico = estado.servico.lock().await;
    if let Some(cfg) = servico.config() {
        if let Some(primeira) = cfg.pastas_projeto.as_deref().and_then(|v| v.first()) {
            if primeira.is_dir() {
                return primeira.clone();
            }
        }
    }
    raiz_cofre.to_path_buf()
}

async fn executar_no_kanban<F>(
    estado: &EstadoApp,
    com_cli: bool,
    acao: F,
) -> Result<RespostaEstadoChatLateral, String>
where
    F: FnOnce(
            &ContextoKanbanTauri,
            AmbienteChatLateral<'_>,
        ) -> Result<RespostaEstadoChatLateral, String>
        + Send
        + 'static,
{
    let modulo = estado
        .alcas
        .kanban
        .obter()
        .ok_or_else(|| "O módulo Kanban não está aberto. Destrave o app.".to_string())?;
    let servico = modulo.servico_para_interface().0;
    let raiz = servico.cofre().raiz().to_path_buf();
    let pasta_dados = pastas::pasta_dados();
    let (pasta_cli, token_claude) = if com_cli {
        (
            pasta_trabalho_cli(estado, &raiz).await,
            resolver_token_claude(estado, &pasta_dados),
        )
    } else {
        (raiz.clone(), None)
    };

    em_segundo_plano(move || {
        let ctx = ContextoKanbanTauri {
            servico,
            raiz_cofre: raiz.clone(),
        };
        let amb = AmbienteChatLateral {
            pasta_dados: &pasta_dados,
            raiz_cofre: &raiz,
            pasta_trabalho: &pasta_cli,
            token_claude: token_claude.as_deref(),
        };
        acao(&ctx, amb)
    })
    .await
}

/// Lê o estado do chat lateral de um ticket, sincroniza entregas do hook e fecha conversa expirada.
#[tauri::command]
pub async fn kanban_chat_obter_estado(
    estado: State<'_, EstadoApp>,
    ticket_caminho: String,
) -> Result<RespostaEstadoChatLateral, String> {
    executar_no_kanban(&estado, true, move |ctx, amb| {
        gestor().obter_estado(ctx, amb, &ticket_caminho)
    })
    .await
}

/// Liga ou desliga o toggle do Chat IA para o ticket (persiste por ticket; desligar apenas pausa).
#[tauri::command]
pub async fn kanban_chat_definir_ativo(
    estado: State<'_, EstadoApp>,
    ticket_caminho: String,
    ativo: bool,
) -> Result<RespostaEstadoChatLateral, String> {
    executar_no_kanban(&estado, false, move |ctx, amb| {
        gestor().definir_ativo(ctx, amb.pasta_dados, amb.raiz_cofre, &ticket_caminho, ativo)
    })
    .await
}

/// Define escolha manual de motor, modelo e esforço (`motor = null` volta para automático).
#[tauri::command]
pub async fn kanban_chat_definir_motor(
    estado: State<'_, EstadoApp>,
    ticket_caminho: String,
    motor: Option<MotorChatLateral>,
    modelo: Option<String>,
    esforco: Option<String>,
) -> Result<RespostaEstadoChatLateral, String> {
    executar_no_kanban(&estado, false, move |ctx, amb| {
        gestor().definir_motor(
            ctx,
            amb.pasta_dados,
            amb.raiz_cofre,
            &ticket_caminho,
            EscolhaMotorChat {
                motor,
                modelo,
                esforco,
            },
        )
    })
    .await
}

/// Envia uma pergunta no chat lateral do ticket (roda Haiku high ou Hydrogen medium em read-only).
#[tauri::command]
pub async fn kanban_chat_perguntar(
    app: AppHandle,
    estado: State<'_, EstadoApp>,
    ticket_caminho: String,
    pergunta: String,
) -> Result<RespostaEstadoChatLateral, String> {
    let _ = APP_EVENTOS.get_or_init(|| app.clone());
    executar_no_kanban(&estado, true, move |ctx, amb| {
        gestor().perguntar(ctx, amb, &ticket_caminho, &pergunta)
    })
    .await
}

/// Caminhos dos tickets com pergunta do chat lateral em andamento (AIE-82).
#[tauri::command]
pub fn kanban_chat_listar_em_andamento() -> Vec<String> {
    gestor().listar_em_andamento()
}

/// Cancela uma pergunta em andamento no chat lateral deste ticket.
#[tauri::command]
pub fn kanban_chat_cancelar(ticket_caminho: String) -> bool {
    gestor().cancelar(&ticket_caminho)
}

/// Confirma e enfileira uma sugestão de mensagem para o agente principal (entregue via hook).
#[tauri::command]
pub async fn kanban_chat_confirmar_sugestao(
    estado: State<'_, EstadoApp>,
    ticket_caminho: String,
    sugestao_id: String,
    texto_editado: Option<String>,
) -> Result<RespostaEstadoChatLateral, String> {
    executar_no_kanban(&estado, false, move |ctx, amb| {
        gestor().confirmar_sugestao(
            ctx,
            amb.pasta_dados,
            amb.raiz_cofre,
            &ticket_caminho,
            &sugestao_id,
            texto_editado,
        )
    })
    .await
}

/// Descarta uma sugestão de envio ao agente principal sem colocá-la na fila.
#[tauri::command]
pub async fn kanban_chat_descartar_sugestao(
    estado: State<'_, EstadoApp>,
    ticket_caminho: String,
    sugestao_id: String,
) -> Result<RespostaEstadoChatLateral, String> {
    executar_no_kanban(&estado, false, move |ctx, amb| {
        gestor().descartar_sugestao(
            ctx,
            amb.pasta_dados,
            amb.raiz_cofre,
            &ticket_caminho,
            &sugestao_id,
        )
    })
    .await
}

/// Encerra a conversa ativa (manualmente ou por inatividade), gerando título + resumo em card.
#[tauri::command]
pub async fn kanban_chat_encerrar_conversa(
    estado: State<'_, EstadoApp>,
    ticket_caminho: String,
    motivo: Option<MotivoEncerramento>,
) -> Result<RespostaEstadoChatLateral, String> {
    executar_no_kanban(&estado, true, move |ctx, amb| {
        gestor().encerrar_conversa(ctx, amb, &ticket_caminho, motivo)
    })
    .await
}
