//! Chat lateral nos comentários do Kanban (AIE-74): comandos Tauri para alternar o modo Chat IA,
//! perguntar com Haiku (high) ou Hydrogen (medium) em modo somente-leitura, confirmar envio ao
//! agente principal via hook e encerrar/resumir conversas em cards com dropdown.

use std::collections::HashMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex, OnceLock};
use std::time::{Duration, Instant};

use ai_ecosystem_core::chat_lateral::{
    agora_ms, analisar_titulo_e_resumo, carregar_estado_ticket, conversa_expirou_inatividade,
    enfileirar_mensagem_inbox, extrair_sugestao_da_resposta, salvar_estado_ticket,
    sincronizar_entregas_no_estado, AutorMensagemChat, ConversaChatLateral, ConversaEncerrada,
    EstadoChatTicket, MensagemChatLateral, MensagemInboxAgente, MotivoEncerramento,
    MotorChatLateral, StatusSugestaoAgente, SugestaoAgentePrincipal, LIMITE_CONVERSAS_ENCERRADAS,
};
use ai_ecosystem_core::clis::{
    caminho_agy, caminho_claude, chave_claude_ativa_salva, ler_resposta_agy, ler_resposta_claude,
    VARIAVEL_TOKEN_CLAUDE,
};
use ai_ecosystem_core::pastas;
use ai_ecosystem_core::processo::rodar;
use ai_ecosystem_kanban::ticket::Agora;
use ai_ecosystem_kanban::tipos::Ticket;
use ai_ecosystem_logs::atividade::{avaliar_log, LimitesAtividade, SituacaoLog};
use serde::Serialize;
use tauri::{AppHandle, Emitter, State};

use super::notas::em_segundo_plano;
use super::{texto, EstadoApp};

/// Identificador exato do modelo Hydrogen (médio) aceito pela CLI `agy`.
const MODELO_AGY_HYDROGEN: &str = "gemini-4-hydrogen-medium";
/// Modelo e esforço usados na CLI `claude -p`.
const MODELO_CLAUDE_HAIKU: &str = "haiku";
const ESFORCO_CLAUDE: &str = "high";
const ESFORCO_AGY: &str = "medium";

/// Sequencial em memória para compor IDs únicos sem depender de UUID externo.
static CONTADOR_ID: AtomicU64 = AtomicU64::new(1);

fn novo_id(prefixo: &str) -> String {
    let seq = CONTADOR_ID.fetch_add(1, Ordering::Relaxed);
    format!("{prefixo}-{}-{seq}", agora_ms())
}

fn mapa_cancelamentos() -> &'static Mutex<HashMap<String, Arc<AtomicBool>>> {
    static MAPA: OnceLock<Mutex<HashMap<String, Arc<AtomicBool>>>> = OnceLock::new();
    MAPA.get_or_init(|| Mutex::new(HashMap::new()))
}

/// Evento emitido quando uma pergunta do chat lateral começa ou termina (AIE-82), para o card do
/// quadro e para o ticket aberto mostrarem a animação mesmo sem a tela do ticket montada.
const EVENTO_CHAT_MUDOU: &str = "kanban-chat-mudou";

/// Pergunta em andamento no chat lateral de um ticket (AIE-82). Vive só em memória: a execução
/// da CLI continua em segundo plano mesmo que a tela do ticket seja fechada.
#[derive(Debug, Clone, Serialize)]
pub struct PerguntaEmAndamento {
    pub pergunta: String,
    pub iniciada_em_ms: u64,
}

/// Carga do evento `kanban-chat-mudou`.
#[derive(Debug, Clone, Serialize)]
struct MudancaChat {
    ticket_caminho: String,
    em_andamento: bool,
}

fn mapa_em_andamento() -> &'static Mutex<HashMap<String, PerguntaEmAndamento>> {
    static MAPA: OnceLock<Mutex<HashMap<String, PerguntaEmAndamento>>> = OnceLock::new();
    MAPA.get_or_init(|| Mutex::new(HashMap::new()))
}

/// Marca o ticket como "perguntando"; falha se já houver uma pergunta rodando nele.
fn registrar_pergunta_em_andamento(ticket_caminho: &str, pergunta: &str) -> Result<(), String> {
    let mut mapa = mapa_em_andamento()
        .lock()
        .map_err(|_| "Estado do chat indisponível.".to_string())?;
    if mapa.contains_key(ticket_caminho) {
        return Err("A IA ainda está respondendo a pergunta anterior deste ticket.".to_string());
    }
    mapa.insert(
        ticket_caminho.to_string(),
        PerguntaEmAndamento {
            pergunta: pergunta.to_string(),
            iniciada_em_ms: agora_ms(),
        },
    );
    Ok(())
}

fn remover_pergunta_em_andamento(ticket_caminho: &str) {
    if let Ok(mut mapa) = mapa_em_andamento().lock() {
        mapa.remove(ticket_caminho);
    }
}

fn pergunta_em_andamento(ticket_caminho: &str) -> Option<PerguntaEmAndamento> {
    mapa_em_andamento()
        .lock()
        .ok()
        .and_then(|mapa| mapa.get(ticket_caminho).cloned())
}

/// Garante que a marca de "perguntando" saia (e o evento parta) mesmo se a execução falhar.
struct GuardaPergunta {
    app: AppHandle,
    ticket_caminho: String,
}

impl GuardaPergunta {
    fn iniciar(app: AppHandle, ticket_caminho: &str, pergunta: &str) -> Result<Self, String> {
        registrar_pergunta_em_andamento(ticket_caminho, pergunta)?;
        let _ = app.emit(
            EVENTO_CHAT_MUDOU,
            MudancaChat {
                ticket_caminho: ticket_caminho.to_string(),
                em_andamento: true,
            },
        );
        Ok(Self {
            app,
            ticket_caminho: ticket_caminho.to_string(),
        })
    }
}

impl Drop for GuardaPergunta {
    fn drop(&mut self) {
        remover_pergunta_em_andamento(&self.ticket_caminho);
        let _ = self.app.emit(
            EVENTO_CHAT_MUDOU,
            MudancaChat {
                ticket_caminho: self.ticket_caminho.clone(),
                em_andamento: false,
            },
        );
    }
}

/// Resposta completa devolvida à interface do Kanban para renderizar o chat lateral.
#[derive(Debug, Clone, Serialize)]
pub struct RespostaEstadoChatLateral {
    pub estado: EstadoChatTicket,
    /// Pergunta ainda rodando em segundo plano (AIE-82); `null` quando a IA está livre.
    pub pergunta_em_andamento: Option<PerguntaEmAndamento>,
    /// Motor resolvido na prática (se `motor_escolhido` for nulo, vem do log vinculado).
    pub motor_efetivo: MotorChatLateral,
    /// Modelo resolvido (ex.: `"haiku"`, `"hydrogen"`).
    pub modelo_efetivo: String,
    /// Esforço resolvido (ex.: `"high"`, `"medium"`).
    pub esforco_efetivo: String,
    /// `true` quando o motor efetivo veio automaticamente do log vinculado (e não de escolha manual).
    pub motor_automatico: bool,
    /// Se existe uma sessão ativa de agente vinculada a este ticket no momento.
    pub sessao_principal_ativa: bool,
    /// Nome legível da sessão/agente principal detectado no log vinculado.
    pub agente_principal_rotulo: Option<String>,
    /// Disponibilidade das duas CLIs na máquina.
    pub claude_disponivel: bool,
    pub antigravity_disponivel: bool,
}

/// Informações inferidas a partir dos logs vinculados ao ticket.
#[derive(Debug, Default)]
struct InfoLogsTicket {
    motor_detectado: Option<MotorChatLateral>,
    sessoes_vinculadas: Vec<String>,
    sessao_ativa: bool,
    rotulo_agente: Option<String>,
    trecho_recente_log: Option<String>,
}

fn servico_kanban_leitura(
    estado: &EstadoApp,
) -> Result<Arc<ai_ecosystem_kanban::servico::ServicoKanban>, String> {
    let modulo = estado
        .alca_kanban
        .obter()
        .ok_or_else(|| "O módulo Kanban não está aberto. Destrave o app.".to_string())?;
    Ok(modulo.servico_para_interface().0)
}

fn pasta_dados_atual() -> PathBuf {
    pastas::pasta_dados()
}

/// Token do Claude configurado na Busca com IA (se os segredos estiverem destravados).
fn resolver_token_claude(estado: &EstadoApp, pasta_dados: &Path) -> Option<String> {
    let nome = chave_claude_ativa_salva(pasta_dados)?;
    let segredos = estado.alca_segredos.servico()?;
    segredos.com_valor_segredo(&nome, str::to_string)
}

/// Pasta de trabalho para as CLIs rodarem em modo somente-leitura (cofre ou pasta do projeto).
fn pasta_trabalho_cli(estado: &EstadoApp, raiz_cofre: &Path) -> PathBuf {
    if let Ok(servico) = estado.servico.try_lock() {
        if let Some(cfg) = servico.config() {
            if let Some(primeira) = cfg.pastas_projeto.as_deref().and_then(|v| v.first()) {
                if primeira.is_dir() {
                    return primeira.clone();
                }
            }
        }
    }
    raiz_cofre.to_path_buf()
}

/// Inspeciona os logs vinculados ao ticket para descobrir motor, session_id, atividade e resumo.
fn inspecionar_logs_ticket(raiz_cofre: &Path, ticket: &Ticket) -> InfoLogsTicket {
    let mut info = InfoLogsTicket::default();
    let agora = agora_ms();

    for vinculo in ticket.logs.iter().rev() {
        let Some(caminho_rel) = vinculo
            .path
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
        else {
            continue;
        };
        let aval = avaliar_log(raiz_cofre, caminho_rel, agora, LimitesAtividade::default());
        if aval.situacao == SituacaoLog::Ativo {
            info.sessao_ativa = true;
        }

        let caminho_abs = raiz_cofre.join(caminho_rel);
        let Ok(conteudo) = fs::read_to_string(&caminho_abs) else {
            continue;
        };

        let (sessao, motor) = ler_metadados_nota_log(&conteudo);
        if let Some(sid) = sessao {
            if !info.sessoes_vinculadas.contains(&sid) {
                info.sessoes_vinculadas.push(sid);
            }
        }
        if info.motor_detectado.is_none() {
            if let Some(m) = motor {
                info.motor_detectado = Some(m);
                info.rotulo_agente = Some(match m {
                    MotorChatLateral::Claude => "Claude Code".to_string(),
                    MotorChatLateral::Antigravity => "Antigravity".to_string(),
                });
            }
        }
        if info.trecho_recente_log.is_none() {
            info.trecho_recente_log = Some(recortar_fim(&conteudo, 2_800));
        }
    }

    info
}

fn ler_metadados_nota_log(conteudo: &str) -> (Option<String>, Option<MotorChatLateral>) {
    let mut sessao = None;
    let mut motor = None;
    let mut no_frontmatter = false;

    for (idx, linha) in conteudo.lines().take(60).enumerate() {
        let aparada = linha.trim();
        if idx == 0 && aparada == "---" {
            no_frontmatter = true;
            continue;
        }
        if no_frontmatter && aparada == "---" {
            break;
        }
        if !no_frontmatter {
            break;
        }
        let minuscula = aparada.to_ascii_lowercase();
        if let Some(resto) = aparada
            .strip_prefix("sessao:")
            .or_else(|| aparada.strip_prefix("session_id:"))
        {
            let limpo = resto.trim().trim_matches('"').trim_matches('\'');
            if !limpo.is_empty() {
                sessao = Some(limpo.to_string());
            }
        } else if minuscula.contains("antigravity") || minuscula.contains("gemini") {
            motor = Some(MotorChatLateral::Antigravity);
        } else if minuscula.contains("claude") {
            motor = Some(MotorChatLateral::Claude);
        }
    }

    (sessao, motor)
}

fn recortar_fim(texto: &str, max_chars: usize) -> String {
    let total = texto.chars().count();
    if total <= max_chars {
        return texto.to_string();
    }
    texto.chars().skip(total - max_chars).collect()
}

fn recortar_inicio(texto: &str, max_chars: usize) -> String {
    let mut iter = texto.chars();
    let prefixo: String = iter.by_ref().take(max_chars).collect();
    if iter.next().is_some() {
        format!("{prefixo}…")
    } else {
        prefixo
    }
}

fn resolver_motor(estado: &EstadoChatTicket, info: &InfoLogsTicket) -> (MotorChatLateral, bool) {
    if let Some(escolhido) = estado.motor_escolhido {
        return (escolhido, false);
    }
    let detectado = info.motor_detectado.unwrap_or(MotorChatLateral::Claude);
    (detectado, true)
}

fn resolver_modelo_e_esforco(
    motor: MotorChatLateral,
    estado: &EstadoChatTicket,
) -> (String, String) {
    let (modelo_padrao, esforco_padrao) = match motor {
        MotorChatLateral::Claude => (MODELO_CLAUDE_HAIKU, ESFORCO_CLAUDE),
        MotorChatLateral::Antigravity => ("hydrogen", ESFORCO_AGY),
    };
    let modelo = estado
        .modelo_escolhido
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .unwrap_or(modelo_padrao)
        .to_ascii_lowercase();
    let esforco = estado
        .esforco_escolhido
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .unwrap_or(esforco_padrao)
        .to_ascii_lowercase();
    (modelo, esforco)
}

fn resolver_id_modelo_agy(modelo: &str, esforco: &str) -> String {
    let esf_valido = match esforco {
        "low" | "medium" | "high" | "xhigh" => esforco,
        "max" => "xhigh",
        _ => "medium",
    };
    match modelo {
        "hydrogen" => format!("gemini-4-hydrogen-{esf_valido}"),
        "neon" => format!("gemini-4-neon-{esf_valido}"),
        "carbon" => {
            let e = if esf_valido == "xhigh" {
                "high"
            } else {
                esf_valido
            };
            format!("gemini-4-carbon-{e}")
        }
        "argon" => {
            let e = if esf_valido == "xhigh" {
                "high"
            } else {
                esf_valido
            };
            format!("gemini-4-argon-{e}")
        }
        "flash" => {
            let e = if esf_valido == "xhigh" {
                "high"
            } else {
                esf_valido
            };
            format!("gemini-3.8-flash-{e}")
        }
        outro if outro.starts_with("gemini-") => outro.to_string(),
        _ => MODELO_AGY_HYDROGEN.to_string(),
    }
}

fn montar_prompt_pergunta(
    ticket: &Ticket,
    info: &InfoLogsTicket,
    historico: &[MensagemChatLateral],
    pergunta: &str,
) -> String {
    let chave = ticket.key.as_deref().unwrap_or(&ticket.file_title);
    let titulo = ticket.title.as_deref().unwrap_or(&ticket.file_title);

    let mut prompt = String::new();
    prompt.push_str(
        "Você é o assistente de chat lateral de um ticket no Kanban do AI Ecosystem.\n\
         Responda SEMPRE em português do Brasil, em texto claro, direto e objetivo.\n\
         REGRAS IMPORTANTES:\n\
         - Você opera estritamente em modo SOMENTE-LEITURA. Nunca proponha edições de arquivo, \
           nunca edite notas/código e nunca rode comandos que alterem nada.\n\
         - Responda diretamente à pergunta do usuário com base no contexto do ticket, do log \
           vinculado e (se necessário) na leitura de arquivos do projeto.\n\
         - NUNCA assuma que sua resposta será enviada ao agente principal automaticamente. \
           Apenas quando o usuário pedir explicitamente para avisar/orientar o agente principal \
           (ou quando houver uma correção/decisão clara que o agente principal precisa saber), \
           inclua ao final da sua resposta em texto um único bloco:\n\
           <sugestao_agente>mensagem curta e objetiva para o agente principal</sugestao_agente>\n\
           Em perguntas normais (ex.: progresso, dúvidas, explicações), NÃO inclua esse bloco.\n\n",
    );

    prompt.push_str(&format!("=== TICKET {chave}: {titulo} ===\n"));
    prompt.push_str(&format!("Status: {}\n", ticket.status));
    if !ticket.description.trim().is_empty() {
        prompt.push_str("\nDescrição:\n");
        prompt.push_str(&recortar_inicio(ticket.description.trim(), 2_500));
        prompt.push('\n');
    }
    if !ticket.context_rules.trim().is_empty() {
        prompt.push_str("\nContexto e Regras:\n");
        prompt.push_str(&recortar_inicio(ticket.context_rules.trim(), 2_500));
        prompt.push('\n');
    }
    if !ticket.checklists.is_empty() {
        prompt.push_str("\nChecklist:\n");
        for item in ticket.checklists.iter().take(20) {
            let marca = if item.completed { "[x]" } else { "[ ]" };
            prompt.push_str(&format!("- {marca} {}\n", item.text));
        }
    }
    if !ticket.comments.is_empty() {
        prompt.push_str("\nComentários recentes do ticket:\n");
        for c in ticket.comments.iter().rev().take(6).rev() {
            let autor = if c.author.trim().is_empty() {
                "Usuário"
            } else {
                c.author.trim()
            };
            prompt.push_str(&format!(
                "- {autor}: {}\n",
                recortar_inicio(c.content.trim(), 400)
            ));
        }
    }
    if let Some(trecho) = info.trecho_recente_log.as_deref() {
        prompt.push_str("\nTrecho recente do log vinculado ao ticket:\n");
        prompt.push_str(trecho);
        prompt.push('\n');
    }
    if !historico.is_empty() {
        prompt.push_str("\nHistórico desta conversa lateral:\n");
        for m in historico.iter().rev().take(10).rev() {
            let quem = match m.autor {
                AutorMensagemChat::Usuario => "Usuário",
                AutorMensagemChat::Ia => "IA",
            };
            prompt.push_str(&format!("{quem}: {}\n", recortar_inicio(&m.texto, 800)));
        }
    }
    prompt.push_str(&format!("\nPergunta atual do usuário:\n{pergunta}\n"));
    prompt
}

fn montar_prompt_resumo(ticket_chave: &str, mensagens: &[MensagemChatLateral]) -> String {
    let mut texto = format!(
        "Resuma a conversa lateral abaixo sobre o ticket {ticket_chave} em português do Brasil.\n\
         Devolva APENAS um JSON válido neste formato exato:\n\
         {{\"titulo\": \"título curto com até 60 caracteres\", \"resumo\": \"resumo objetivo em 1 a 2 frases (até 200 caracteres)\"}}\n\n\
         Conversa:\n"
    );
    for m in mensagens {
        let quem = match m.autor {
            AutorMensagemChat::Usuario => "Usuário",
            AutorMensagemChat::Ia => "IA",
        };
        texto.push_str(&format!("- {quem}: {}\n", recortar_inicio(&m.texto, 600)));
    }
    texto
}

/// Executa a CLI escolhida com o modelo e esforço configurados.
#[allow(clippy::too_many_arguments)]
fn executar_cli(
    motor: MotorChatLateral,
    modelo: &str,
    esforco: &str,
    prompt: &str,
    pasta_trabalho: &Path,
    token_claude: Option<&str>,
    somente_leitura_com_tools: bool,
    timeout: Duration,
    cancelar: Option<Arc<AtomicBool>>,
) -> Result<String, String> {
    match motor {
        MotorChatLateral::Claude => {
            let caminho = caminho_claude()
                .ok_or_else(|| "Claude Code não encontrado na máquina.".to_string())?;
            let modelo_cli = match modelo {
                "opus" | "sonnet" | "haiku" => modelo,
                _ => MODELO_CLAUDE_HAIKU,
            };
            let esforco_cli = match esforco {
                "low" | "medium" | "high" | "xhigh" | "max" => esforco,
                _ => ESFORCO_CLAUDE,
            };
            let mut cmd = Command::new(&caminho);
            cmd.arg("-p")
                .args(["--model", modelo_cli])
                .args(["--effort", esforco_cli])
                .args(["--output-format", "json"])
                .arg("--no-session-persistence")
                .current_dir(pasta_trabalho);
            if somente_leitura_com_tools {
                cmd.args(["--permission-mode", "plan"])
                    .args(["--allowedTools", "Read,Grep,Glob"]);
            } else {
                cmd.args(["--tools", ""])
                    .args(["--permission-mode", "dontAsk"]);
            }
            if let Some(tok) = token_claude {
                cmd.env(VARIAVEL_TOKEN_CLAUDE, tok)
                    .env_remove("ANTHROPIC_API_KEY");
            }
            let saida = rodar(&mut cmd, Some(prompt), timeout, cancelar.clone())?;
            if cancelar.as_ref().is_some_and(|c| c.load(Ordering::Relaxed)) {
                return Err("Pergunta cancelada.".to_string());
            }
            if saida.estourou_tempo {
                return Err("O Claude demorou além do limite e foi encerrado.".to_string());
            }
            if !saida.sucesso() && saida.stdout.trim().is_empty() {
                return Err(format!(
                    "O Claude Code falhou: {}",
                    recortar_inicio(saida.stderr.trim(), 320)
                ));
            }
            ler_resposta_claude(&saida.stdout)
        }
        MotorChatLateral::Antigravity => {
            let caminho = caminho_agy()
                .ok_or_else(|| "CLI do Antigravity (agy) não encontrada na máquina.".to_string())?;
            let prompt_arg = recortar_inicio(prompt, 24_000);
            let timeout_arg = format!("{}s", timeout.as_secs().saturating_sub(5).max(15));
            let id_modelo = resolver_id_modelo_agy(modelo, esforco);
            let esforco_cli = match esforco {
                "low" | "medium" | "high" | "xhigh" => esforco,
                "max" => "xhigh",
                _ => ESFORCO_AGY,
            };
            let mut cmd = Command::new(&caminho);
            cmd.args(["-p", &prompt_arg])
                .args(["--model", &id_modelo])
                .args(["--effort", esforco_cli])
                .args(["--output-format", "json"])
                .args(["--mode", "plan"])
                .args(["--print-timeout", &timeout_arg])
                .current_dir(pasta_trabalho);
            let saida = rodar(&mut cmd, None, timeout, cancelar.clone())?;
            if cancelar.as_ref().is_some_and(|c| c.load(Ordering::Relaxed)) {
                return Err("Pergunta cancelada.".to_string());
            }
            if saida.estourou_tempo {
                return Err("O Antigravity demorou além do limite e foi encerrado.".to_string());
            }
            if saida.stdout.trim().is_empty() {
                return Err(format!(
                    "O Antigravity falhou: {}",
                    recortar_inicio(saida.stderr.trim(), 320)
                ));
            }
            ler_resposta_agy(&saida.stdout)
        }
    }
}

/// Encerra a conversa ativa, gerando título + resumo (com fallback determinístico se a CLI falhar).
fn fechar_conversa_em_card(
    estado: &mut EstadoChatTicket,
    ticket_chave: &str,
    motivo: MotivoEncerramento,
    pasta_trabalho: &Path,
    token_claude: Option<&str>,
) -> bool {
    let Some(ativa) = estado.conversa_ativa.take() else {
        return false;
    };
    if ativa.mensagens.is_empty() {
        return true;
    }

    let prompt_resumo = montar_prompt_resumo(ticket_chave, &ativa.mensagens);
    let (modelo_resumo, esforco_resumo) = match ativa.motor {
        MotorChatLateral::Claude => (MODELO_CLAUDE_HAIKU, "low"),
        MotorChatLateral::Antigravity => ("hydrogen", "low"),
    };
    let resposta_resumo = executar_cli(
        ativa.motor,
        modelo_resumo,
        esforco_resumo,
        &prompt_resumo,
        pasta_trabalho,
        token_claude,
        false,
        Duration::from_secs(30),
        None,
    )
    .unwrap_or_default();

    let (titulo, resumo) = analisar_titulo_e_resumo(&resposta_resumo, &ativa.mensagens);
    let mensagens_enviadas_agente = ativa
        .mensagens
        .iter()
        .filter(|m| {
            m.sugestao_agente.as_ref().is_some_and(|s| {
                matches!(
                    s.status,
                    StatusSugestaoAgente::NaFila
                        | StatusSugestaoAgente::Entregue
                        | StatusSugestaoAgente::SessaoOciosa
                )
            })
        })
        .count();

    let card = ConversaEncerrada {
        id: ativa.id,
        titulo,
        resumo,
        motor: ativa.motor,
        motivo_encerramento: motivo,
        iniciada_em_ms: ativa.iniciada_em_ms,
        encerrada_em_ms: agora_ms(),
        mensagens_enviadas_agente,
        mensagens: ativa.mensagens,
    };

    estado.conversas_encerradas.insert(0, card);
    estado
        .conversas_encerradas
        .truncate(LIMITE_CONVERSAS_ENCERRADAS);
    true
}

fn montar_dto(estado: EstadoChatTicket, info: &InfoLogsTicket) -> RespostaEstadoChatLateral {
    let (motor_efetivo, motor_automatico) = resolver_motor(&estado, info);
    let (modelo_efetivo, esforco_efetivo) = resolver_modelo_e_esforco(motor_efetivo, &estado);
    RespostaEstadoChatLateral {
        pergunta_em_andamento: pergunta_em_andamento(&estado.ticket_caminho),
        estado,
        motor_efetivo,
        modelo_efetivo,
        esforco_efetivo,
        motor_automatico,
        sessao_principal_ativa: info.sessao_ativa,
        agente_principal_rotulo: info.rotulo_agente.clone(),
        claude_disponivel: caminho_claude().is_some(),
        antigravity_disponivel: caminho_agy().is_some(),
    }
}

/// Lê o estado do chat lateral de um ticket, sincroniza entregas do hook e fecha conversa se
/// passou de 30 minutos de inatividade.
#[tauri::command]
pub async fn kanban_chat_obter_estado(
    estado: State<'_, EstadoApp>,
    ticket_caminho: String,
) -> Result<RespostaEstadoChatLateral, String> {
    let servico = servico_kanban_leitura(&estado)?;
    let raiz = servico.cofre().raiz().to_path_buf();
    let pasta_dados = pasta_dados_atual();
    let pasta_cli = pasta_trabalho_cli(&estado, &raiz);
    let token_claude = resolver_token_claude(&estado, &pasta_dados);

    em_segundo_plano(move || {
        let ticket = servico
            .obter_ticket_com_agora(&ticket_caminho, "", &Agora::agora())
            .map_err(texto)?;
        let info = ticket
            .as_ref()
            .map(|t| inspecionar_logs_ticket(&raiz, t))
            .unwrap_or_default();
        let chave = ticket
            .as_ref()
            .and_then(|t| t.key.clone())
            .unwrap_or_else(|| ticket_caminho.clone());

        let mut chat = carregar_estado_ticket(&pasta_dados, &ticket_caminho);
        let mut mudou = sincronizar_entregas_no_estado(&pasta_dados, &mut chat);

        // AIE-82: nunca fecha por inatividade uma conversa cuja pergunta ainda está rodando.
        if pergunta_em_andamento(&ticket_caminho).is_none()
            && chat
                .conversa_ativa
                .as_ref()
                .is_some_and(|ativa| conversa_expirou_inatividade(ativa, agora_ms()))
            && fechar_conversa_em_card(
                &mut chat,
                &chave,
                MotivoEncerramento::Inatividade,
                &pasta_cli,
                token_claude.as_deref(),
            )
        {
            mudou = true;
        }

        if mudou {
            salvar_estado_ticket(&pasta_dados, &chat)?;
        }

        Ok(montar_dto(chat, &info))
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
    let servico = servico_kanban_leitura(&estado)?;
    let raiz = servico.cofre().raiz().to_path_buf();
    let pasta_dados = pasta_dados_atual();

    em_segundo_plano(move || {
        let ticket = servico
            .obter_ticket_com_agora(&ticket_caminho, "", &Agora::agora())
            .map_err(texto)?;
        let info = ticket
            .as_ref()
            .map(|t| inspecionar_logs_ticket(&raiz, t))
            .unwrap_or_default();

        let mut chat = carregar_estado_ticket(&pasta_dados, &ticket_caminho);
        chat.ativo = ativo;
        sincronizar_entregas_no_estado(&pasta_dados, &mut chat);
        salvar_estado_ticket(&pasta_dados, &chat)?;
        Ok(montar_dto(chat, &info))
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
    let servico = servico_kanban_leitura(&estado)?;
    let raiz = servico.cofre().raiz().to_path_buf();
    let pasta_dados = pasta_dados_atual();

    em_segundo_plano(move || {
        let ticket = servico
            .obter_ticket_com_agora(&ticket_caminho, "", &Agora::agora())
            .map_err(texto)?;
        let info = ticket
            .as_ref()
            .map(|t| inspecionar_logs_ticket(&raiz, t))
            .unwrap_or_default();

        let mut chat = carregar_estado_ticket(&pasta_dados, &ticket_caminho);
        chat.motor_escolhido = motor;
        chat.modelo_escolhido = if motor.is_none() { None } else { modelo };
        chat.esforco_escolhido = if motor.is_none() { None } else { esforco };
        salvar_estado_ticket(&pasta_dados, &chat)?;
        Ok(montar_dto(chat, &info))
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
    let texto_pergunta = pergunta.trim().to_string();
    if texto_pergunta.is_empty() {
        return Err("Escreva uma pergunta antes de enviar.".to_string());
    }

    let servico = servico_kanban_leitura(&estado)?;
    let raiz = servico.cofre().raiz().to_path_buf();
    let pasta_dados = pasta_dados_atual();
    let pasta_cli = pasta_trabalho_cli(&estado, &raiz);
    let token_claude = resolver_token_claude(&estado, &pasta_dados);

    // AIE-82: a marca de "perguntando" vive no backend e só sai quando a execução termina, quer
    // a tela do ticket esteja aberta ou não.
    let _guarda = GuardaPergunta::iniciar(app, &ticket_caminho, &texto_pergunta)?;

    let cancelar = Arc::new(AtomicBool::new(false));
    if let Ok(mut mapa) = mapa_cancelamentos().lock() {
        mapa.insert(ticket_caminho.clone(), Arc::clone(&cancelar));
    }

    let chave_canc = ticket_caminho.clone();
    let resultado = em_segundo_plano(move || {
        let ticket = servico
            .obter_ticket_com_agora(&ticket_caminho, "", &Agora::agora())
            .map_err(texto)?
            .ok_or_else(|| "Ticket não encontrado no cofre.".to_string())?;

        let info = inspecionar_logs_ticket(&raiz, &ticket);
        let chave_ticket = ticket
            .key
            .clone()
            .unwrap_or_else(|| ticket.file_title.clone());
        let mut chat = carregar_estado_ticket(&pasta_dados, &ticket_caminho);
        sincronizar_entregas_no_estado(&pasta_dados, &mut chat);

        if let Some(ativa) = chat.conversa_ativa.as_ref() {
            if conversa_expirou_inatividade(ativa, agora_ms()) {
                fechar_conversa_em_card(
                    &mut chat,
                    &chave_ticket,
                    MotivoEncerramento::Inatividade,
                    &pasta_cli,
                    token_claude.as_deref(),
                );
                // Grava já: o estado é recarregado depois da execução da CLI.
                salvar_estado_ticket(&pasta_dados, &chat)?;
            }
        }

        let (motor, _) = resolver_motor(&chat, &info);
        let (modelo_efetivo, esforco_efetivo) = resolver_modelo_e_esforco(motor, &chat);
        let agora = agora_ms();
        let historico_previo = chat
            .conversa_ativa
            .as_ref()
            .map(|c| c.mensagens.clone())
            .unwrap_or_default();

        let prompt = montar_prompt_pergunta(&ticket, &info, &historico_previo, &texto_pergunta);
        let inicio = Instant::now();
        let resposta_bruta = executar_cli(
            motor,
            &modelo_efetivo,
            &esforco_efetivo,
            &prompt,
            &pasta_cli,
            token_claude.as_deref(),
            true,
            Duration::from_secs(180),
            Some(cancelar),
        )?;
        let duracao_ms = inicio.elapsed().as_millis() as u64;

        // Recarrega o estado: durante a execução o usuário pode ter trocado o motor, confirmado
        // ou descartado uma sugestão; gravar o estado antigo desfaria essas mudanças.
        let mut chat = carregar_estado_ticket(&pasta_dados, &ticket_caminho);
        sincronizar_entregas_no_estado(&pasta_dados, &mut chat);

        let (texto_visivel, sugestao_texto) = extrair_sugestao_da_resposta(&resposta_bruta);
        if texto_visivel.is_empty() && sugestao_texto.is_none() {
            return Err(
                "A IA retornou uma resposta vazia. Tente perguntar novamente ou ajustar o modelo/esforço."
                    .to_string(),
            );
        }
        let sugestao = sugestao_texto.map(|txt| SugestaoAgentePrincipal {
            id: novo_id("sug"),
            texto: txt,
            status: StatusSugestaoAgente::AguardandoConfirmacao,
            mensagem_inbox_id: None,
            entregue_em_ms: None,
        });

        let ativa = chat
            .conversa_ativa
            .get_or_insert_with(|| ConversaChatLateral {
                id: novo_id("conv"),
                iniciada_em_ms: agora,
                ultima_atividade_em_ms: agora,
                motor,
                mensagens: Vec::new(),
            });

        ativa.motor = motor;
        ativa.mensagens.push(MensagemChatLateral {
            id: novo_id("msg"),
            autor: AutorMensagemChat::Usuario,
            texto: texto_pergunta,
            criada_em_ms: agora,
            duracao_ms: None,
            motor: None,
            arquivos_lidos: Vec::new(),
            sugestao_agente: None,
        });

        let agora_fim = agora_ms();
        ativa.ultima_atividade_em_ms = agora_fim;
        ativa.mensagens.push(MensagemChatLateral {
            id: novo_id("msg"),
            autor: AutorMensagemChat::Ia,
            texto: if texto_visivel.is_empty() {
                "Pronto — preparei a sugestão abaixo para o agente principal.".to_string()
            } else {
                texto_visivel
            },
            criada_em_ms: agora_fim,
            duracao_ms: Some(duracao_ms),
            motor: Some(motor),
            arquivos_lidos: Vec::new(),
            sugestao_agente: sugestao,
        });

        salvar_estado_ticket(&pasta_dados, &chat)?;
        let mut dto = montar_dto(chat, &info);
        // A resposta já está salva: a pergunta deixou de estar em andamento.
        dto.pergunta_em_andamento = None;
        Ok(dto)
    })
    .await;

    if let Ok(mut mapa) = mapa_cancelamentos().lock() {
        mapa.remove(&chave_canc);
    }

    resultado
}

/// Caminhos dos tickets com pergunta do chat lateral em andamento (AIE-82): o quadro usa para
/// animar os cards ao abrir, antes de qualquer evento chegar.
#[tauri::command]
pub fn kanban_chat_listar_em_andamento() -> Vec<String> {
    mapa_em_andamento()
        .lock()
        .map(|mapa| mapa.keys().cloned().collect())
        .unwrap_or_default()
}

/// Cancela uma pergunta em andamento no chat lateral deste ticket.
#[tauri::command]
pub fn kanban_chat_cancelar(ticket_caminho: String) -> bool {
    if let Ok(mapa) = mapa_cancelamentos().lock() {
        if let Some(flag) = mapa.get(&ticket_caminho) {
            flag.store(true, Ordering::Relaxed);
            return true;
        }
    }
    false
}

/// Confirma e enfileira uma sugestão de mensagem para o agente principal (entregue via hook).
#[tauri::command]
pub async fn kanban_chat_confirmar_sugestao(
    estado: State<'_, EstadoApp>,
    ticket_caminho: String,
    sugestao_id: String,
    texto_editado: Option<String>,
) -> Result<RespostaEstadoChatLateral, String> {
    let servico = servico_kanban_leitura(&estado)?;
    let raiz = servico.cofre().raiz().to_path_buf();
    let pasta_dados = pasta_dados_atual();

    em_segundo_plano(move || {
        let ticket = servico
            .obter_ticket_com_agora(&ticket_caminho, "", &Agora::agora())
            .map_err(texto)?;
        let info = ticket
            .as_ref()
            .map(|t| inspecionar_logs_ticket(&raiz, t))
            .unwrap_or_default();
        let ticket_chave = ticket
            .as_ref()
            .and_then(|t| t.key.clone())
            .unwrap_or_else(|| ticket_caminho.clone());

        let mut chat = carregar_estado_ticket(&pasta_dados, &ticket_caminho);
        let (motor_efetivo, _) = resolver_motor(&chat, &info);

        let mut achou = false;
        let mut mensagem_para_inbox = None;
        let inbox_id = novo_id("inb");
        let status_destino = if info.sessao_ativa {
            StatusSugestaoAgente::NaFila
        } else {
            StatusSugestaoAgente::SessaoOciosa
        };

        if let Some(ativa) = chat.conversa_ativa.as_mut() {
            for msg in &mut ativa.mensagens {
                if let Some(sug) = msg.sugestao_agente.as_mut() {
                    if sug.id == sugestao_id {
                        let texto_final = texto_editado
                            .as_deref()
                            .map(str::trim)
                            .filter(|s| !s.is_empty())
                            .map(String::from)
                            .unwrap_or_else(|| sug.texto.clone());
                        sug.texto = texto_final.clone();
                        sug.status = status_destino;
                        sug.mensagem_inbox_id = Some(inbox_id.clone());
                        mensagem_para_inbox = Some(texto_final);
                        achou = true;
                        break;
                    }
                }
            }
        }

        if !achou {
            return Err("Sugestão não encontrada na conversa ativa.".to_string());
        }

        if let Some(texto_final) = mensagem_para_inbox {
            enfileirar_mensagem_inbox(
                &pasta_dados,
                MensagemInboxAgente {
                    id: inbox_id,
                    ticket_chave,
                    ticket_caminho: ticket_caminho.clone(),
                    sessoes_alvo: info.sessoes_vinculadas.clone(),
                    agente_alvo: Some(motor_efetivo.como_agente().to_string()),
                    texto: texto_final,
                    criada_em_ms: agora_ms(),
                    entregue_em_ms: None,
                    entregue_para_sessao: None,
                },
            )?;
        }

        salvar_estado_ticket(&pasta_dados, &chat)?;
        Ok(montar_dto(chat, &info))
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
    let servico = servico_kanban_leitura(&estado)?;
    let raiz = servico.cofre().raiz().to_path_buf();
    let pasta_dados = pasta_dados_atual();

    em_segundo_plano(move || {
        let ticket = servico
            .obter_ticket_com_agora(&ticket_caminho, "", &Agora::agora())
            .map_err(texto)?;
        let info = ticket
            .as_ref()
            .map(|t| inspecionar_logs_ticket(&raiz, t))
            .unwrap_or_default();

        let mut chat = carregar_estado_ticket(&pasta_dados, &ticket_caminho);
        if let Some(ativa) = chat.conversa_ativa.as_mut() {
            for msg in &mut ativa.mensagens {
                if let Some(sug) = msg.sugestao_agente.as_mut() {
                    if sug.id == sugestao_id {
                        sug.status = StatusSugestaoAgente::Descartada;
                        break;
                    }
                }
            }
        }
        salvar_estado_ticket(&pasta_dados, &chat)?;
        Ok(montar_dto(chat, &info))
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
    if pergunta_em_andamento(&ticket_caminho).is_some() {
        return Err(
            "A IA ainda está respondendo: espere terminar ou pare a pergunta antes de encerrar."
                .to_string(),
        );
    }
    let servico = servico_kanban_leitura(&estado)?;
    let raiz = servico.cofre().raiz().to_path_buf();
    let pasta_dados = pasta_dados_atual();
    let pasta_cli = pasta_trabalho_cli(&estado, &raiz);
    let token_claude = resolver_token_claude(&estado, &pasta_dados);

    em_segundo_plano(move || {
        let ticket = servico
            .obter_ticket_com_agora(&ticket_caminho, "", &Agora::agora())
            .map_err(texto)?;
        let info = ticket
            .as_ref()
            .map(|t| inspecionar_logs_ticket(&raiz, t))
            .unwrap_or_default();
        let chave = ticket
            .as_ref()
            .and_then(|t| t.key.clone())
            .unwrap_or_else(|| ticket_caminho.clone());

        let mut chat = carregar_estado_ticket(&pasta_dados, &ticket_caminho);
        sincronizar_entregas_no_estado(&pasta_dados, &mut chat);
        fechar_conversa_em_card(
            &mut chat,
            &chave,
            motivo.unwrap_or(MotivoEncerramento::Manual),
            &pasta_cli,
            token_claude.as_deref(),
        );
        salvar_estado_ticket(&pasta_dados, &chat)?;
        Ok(montar_dto(chat, &info))
    })
    .await
}

#[cfg(test)]
mod testes {
    use super::*;

    #[test]
    fn pergunta_em_andamento_e_registrada_e_removida() {
        let ticket = "teste-aie-82/a.md";
        assert!(pergunta_em_andamento(ticket).is_none());
        registrar_pergunta_em_andamento(ticket, "Como está?").unwrap();
        let atual = pergunta_em_andamento(ticket).expect("deve estar em andamento");
        assert_eq!(atual.pergunta, "Como está?");
        assert!(kanban_chat_listar_em_andamento().contains(&ticket.to_string()));
        remover_pergunta_em_andamento(ticket);
        assert!(pergunta_em_andamento(ticket).is_none());
        assert!(!kanban_chat_listar_em_andamento().contains(&ticket.to_string()));
    }

    #[test]
    fn segunda_pergunta_no_mesmo_ticket_e_recusada() {
        let ticket = "teste-aie-82/b.md";
        registrar_pergunta_em_andamento(ticket, "Primeira").unwrap();
        assert!(registrar_pergunta_em_andamento(ticket, "Segunda").is_err());
        remover_pergunta_em_andamento(ticket);
        assert!(registrar_pergunta_em_andamento(ticket, "Segunda").is_ok());
        remover_pergunta_em_andamento(ticket);
    }
}
