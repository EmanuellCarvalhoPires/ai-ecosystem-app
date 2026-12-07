//! Chat lateral nos comentários do Kanban (AIE-74): estado persistido por ticket, caixa de
//! entrada para entrega de mensagens ao agente principal via hook e orquestração de perguntas,
//! cancelamentos e encerramento com resumo.

use std::collections::hash_map::DefaultHasher;
use std::collections::HashMap;
use std::fs;
use std::hash::{Hash, Hasher};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use serde::{Deserialize, Serialize};
use serde_yaml::{Mapping as YamlMapping, Value as YamlValue};

pub use crate::clis::resolver_id_modelo_agy;
use crate::clis::{
    caminho_agy, caminho_claude, executar_agy, executar_claude, OpcoesExecucaoCli, ESFORCO_AGY,
    ESFORCO_CLAUDE, MODELO_CLAUDE_HAIKU,
};
use crate::pastas::gravar_atomico;
use crate::yaml::{parsear as parsear_yaml, separar_frontmatter};

/// Subpasta na pasta de dados do app onde o estado do chat lateral e a caixa de entrada vivem.
pub const PASTA_CHAT_LATERAL: &str = "kanban-chat";
/// Subpasta com o estado individual de cada ticket.
pub const SUBPASTA_ESTADOS: &str = "estados";
/// Arquivo único da caixa de entrada entregue pelo `ai-ecosystem-hook`.
pub const ARQUIVO_INBOX: &str = "inbox.json";
/// Prazo de inatividade para encerrar e resumir uma conversa automaticamente (30 minutos).
pub const PRAZO_INATIVIDADE_MS: u64 = 30 * 60 * 1000;
/// Quantidade máxima de conversas encerradas mantidas por ticket.
pub const LIMITE_CONVERSAS_ENCERRADAS: usize = 50;
/// Quantidade máxima de mensagens retidas no arquivo de inbox (entregues antigas são podadas).
pub const LIMITE_MENSAGENS_INBOX: usize = 200;

/// Motor usado pelo chat lateral do ticket.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum MotorChatLateral {
    Claude,
    Antigravity,
}

impl MotorChatLateral {
    /// Identificador curto usado nos hooks (`"claude"` ou `"antigravity"`).
    pub fn como_agente(self) -> &'static str {
        match self {
            Self::Claude => "claude",
            Self::Antigravity => "antigravity",
        }
    }

    /// Nome amigável do modelo/esforço usado no chat lateral.
    pub fn rotulo_modelo(self) -> &'static str {
        match self {
            Self::Claude => "Haiku · high",
            Self::Antigravity => "Hydrogen · medium",
        }
    }

    /// Nome completo do autor exibido nas bolhas da IA.
    pub fn rotulo_autor(self) -> &'static str {
        match self {
            Self::Claude => "Claude · Haiku",
            Self::Antigravity => "Antigravity · Hydrogen",
        }
    }
}

/// Autor de uma mensagem no chat lateral.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum AutorMensagemChat {
    Usuario,
    Ia,
}

/// Estado de uma sugestão de mensagem ao agente principal.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum StatusSugestaoAgente {
    AguardandoConfirmacao,
    Descartada,
    NaFila,
    Entregue,
    SessaoOciosa,
}

/// Sugestão opcional gerada pela IA do chat lateral para o agente principal (sempre sob confirmação).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SugestaoAgentePrincipal {
    pub id: String,
    pub texto: String,
    pub status: StatusSugestaoAgente,
    #[serde(default)]
    pub mensagem_inbox_id: Option<String>,
    #[serde(default)]
    pub entregue_em_ms: Option<u64>,
}

/// Mensagem individual de uma conversa do chat lateral.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct MensagemChatLateral {
    pub id: String,
    pub autor: AutorMensagemChat,
    pub texto: String,
    pub criada_em_ms: u64,
    #[serde(default)]
    pub duracao_ms: Option<u64>,
    #[serde(default)]
    pub motor: Option<MotorChatLateral>,
    #[serde(default)]
    pub arquivos_lidos: Vec<String>,
    #[serde(default)]
    pub sugestao_agente: Option<SugestaoAgentePrincipal>,
}

/// Conversa em andamento no chat lateral de um ticket.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ConversaChatLateral {
    pub id: String,
    pub iniciada_em_ms: u64,
    pub ultima_atividade_em_ms: u64,
    pub motor: MotorChatLateral,
    #[serde(default)]
    pub mensagens: Vec<MensagemChatLateral>,
}

/// Motivo pelo qual uma conversa do chat lateral foi encerrada.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum MotivoEncerramento {
    Manual,
    Inatividade,
}

/// Conversa encerrada e resumida em card colapsável com dropdown na seção de comentários.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ConversaEncerrada {
    pub id: String,
    pub titulo: String,
    pub resumo: String,
    pub motor: MotorChatLateral,
    pub motivo_encerramento: MotivoEncerramento,
    pub iniciada_em_ms: u64,
    pub encerrada_em_ms: u64,
    #[serde(default)]
    pub mensagens_enviadas_agente: usize,
    #[serde(default)]
    pub mensagens: Vec<MensagemChatLateral>,
}

/// Estado persistido do chat lateral de um ticket.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct EstadoChatTicket {
    pub ticket_caminho: String,
    /// Toggle on/off da seção de comentários; começa desligado e persiste por ticket.
    #[serde(default)]
    pub ativo: bool,
    /// Escolha manual do motor; `None` segue automaticamente o log vinculado ao ticket.
    #[serde(default)]
    pub motor_escolhido: Option<MotorChatLateral>,
    /// Escolha manual do modelo (ex.: `"haiku"`, `"sonnet"`, `"opus"`, `"hydrogen"`, `"flash"`, `"neon"`).
    #[serde(default)]
    pub modelo_escolhido: Option<String>,
    /// Escolha manual do esforço (`"low"`, `"medium"`, `"high"`, `"xhigh"`, `"max"`).
    #[serde(default)]
    pub esforco_escolhido: Option<String>,
    #[serde(default)]
    pub conversa_ativa: Option<ConversaChatLateral>,
    #[serde(default)]
    pub conversas_encerradas: Vec<ConversaEncerrada>,
}

impl EstadoChatTicket {
    /// Cria o estado inicial de um ticket (toggle desligado, motor automático).
    pub fn novo(ticket_caminho: impl Into<String>) -> Self {
        Self {
            ticket_caminho: ticket_caminho.into(),
            ativo: false,
            motor_escolhido: None,
            modelo_escolhido: None,
            esforco_escolhido: None,
            conversa_ativa: None,
            conversas_encerradas: Vec::new(),
        }
    }
}

/// Mensagem confirmada pelo usuário aguardando entrega ao agente principal pelo hook.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct MensagemInboxAgente {
    pub id: String,
    pub ticket_chave: String,
    pub ticket_caminho: String,
    #[serde(default)]
    pub sessoes_alvo: Vec<String>,
    #[serde(default)]
    pub agente_alvo: Option<String>,
    pub texto: String,
    pub criada_em_ms: u64,
    #[serde(default)]
    pub entregue_em_ms: Option<u64>,
    #[serde(default)]
    pub entregue_para_sessao: Option<String>,
}

/// Arquivo da caixa de entrada compartilhada entre o app e o `ai-ecosystem-hook`.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct InboxAgente {
    #[serde(default)]
    pub mensagens: Vec<MensagemInboxAgente>,
}

/// Momento atual em milissegundos desde o epoch Unix.
pub fn agora_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis() as u64)
        .unwrap_or(0)
}

/// Identificador estável para o arquivo de estado de um ticket.
pub fn chave_arquivo_ticket(ticket_caminho: &str) -> String {
    let normalizado = ticket_caminho
        .trim()
        .replace('\\', "/")
        .to_ascii_lowercase();
    let mut hasher = DefaultHasher::new();
    normalizado.hash(&mut hasher);
    format!("{:016x}.json", hasher.finish())
}

/// Caminho do arquivo de estado de um ticket dentro da pasta de dados.
pub fn caminho_estado_ticket(pasta_dados: &Path, ticket_caminho: &str) -> PathBuf {
    pasta_dados
        .join(PASTA_CHAT_LATERAL)
        .join(SUBPASTA_ESTADOS)
        .join(chave_arquivo_ticket(ticket_caminho))
}

/// Caminho do arquivo de caixa de entrada compartilhada com o hook.
pub fn caminho_inbox(pasta_dados: &Path) -> PathBuf {
    pasta_dados.join(PASTA_CHAT_LATERAL).join(ARQUIVO_INBOX)
}

/// Lê o estado persistido de um ticket (ou devolve o estado inicial se ainda não existe).
pub fn carregar_estado_ticket(pasta_dados: &Path, ticket_caminho: &str) -> EstadoChatTicket {
    let caminho = caminho_estado_ticket(pasta_dados, ticket_caminho);
    let Ok(conteudo) = fs::read_to_string(&caminho) else {
        return EstadoChatTicket::novo(ticket_caminho);
    };
    serde_json::from_str(&conteudo).unwrap_or_else(|_| EstadoChatTicket::novo(ticket_caminho))
}

/// Salva o estado de um ticket de forma atômica.
pub fn salvar_estado_ticket(pasta_dados: &Path, estado: &EstadoChatTicket) -> Result<(), String> {
    let caminho = caminho_estado_ticket(pasta_dados, &estado.ticket_caminho);
    let json = serde_json::to_string_pretty(estado).map_err(|e| e.to_string())?;
    gravar_atomico(&caminho, json.as_bytes()).map_err(|e| e.to_string())
}

/// Lê a caixa de entrada do agente principal.
pub fn carregar_inbox(pasta_dados: &Path) -> InboxAgente {
    let caminho = caminho_inbox(pasta_dados);
    let Ok(conteudo) = fs::read_to_string(&caminho) else {
        return InboxAgente::default();
    };
    serde_json::from_str(&conteudo).unwrap_or_default()
}

/// Salva a caixa de entrada de forma atômica, podando entradas entregues muito antigas.
pub fn salvar_inbox(pasta_dados: &Path, inbox: &mut InboxAgente) -> Result<(), String> {
    if inbox.mensagens.len() > LIMITE_MENSAGENS_INBOX {
        let excesso = inbox.mensagens.len() - LIMITE_MENSAGENS_INBOX;
        let mut removidas = 0usize;
        inbox.mensagens.retain(|m| {
            if removidas < excesso && m.entregue_em_ms.is_some() {
                removidas += 1;
                false
            } else {
                true
            }
        });
    }
    let caminho = caminho_inbox(pasta_dados);
    let json = serde_json::to_string_pretty(inbox).map_err(|e| e.to_string())?;
    gravar_atomico(&caminho, json.as_bytes()).map_err(|e| e.to_string())
}

/// Registra uma mensagem confirmada pelo usuário na caixa de entrada do hook.
pub fn enfileirar_mensagem_inbox(
    pasta_dados: &Path,
    mensagem: MensagemInboxAgente,
) -> Result<(), String> {
    let mut inbox = carregar_inbox(pasta_dados);
    inbox.mensagens.push(mensagem);
    salvar_inbox(pasta_dados, &mut inbox)
}

/// Sincroniza no estado do ticket o status `Entregue` das sugestões que já foram consumidas no inbox.
pub fn sincronizar_entregas_no_estado(pasta_dados: &Path, estado: &mut EstadoChatTicket) -> bool {
    let inbox = carregar_inbox(pasta_dados);
    let mut mudou = false;

    let mut aplicar = |mensagens: &mut [MensagemChatLateral]| {
        for msg in mensagens {
            let Some(sug) = msg.sugestao_agente.as_mut() else {
                continue;
            };
            let Some(inbox_id) = sug.mensagem_inbox_id.as_deref() else {
                continue;
            };
            if sug.status == StatusSugestaoAgente::Entregue {
                continue;
            }
            if let Some(item) = inbox.mensagens.iter().find(|i| i.id == inbox_id) {
                if let Some(entregue_em) = item.entregue_em_ms {
                    sug.status = StatusSugestaoAgente::Entregue;
                    sug.entregue_em_ms = Some(entregue_em);
                    mudou = true;
                }
            }
        }
    };

    if let Some(ativa) = estado.conversa_ativa.as_mut() {
        aplicar(&mut ativa.mensagens);
    }
    for enc in &mut estado.conversas_encerradas {
        aplicar(&mut enc.mensagens);
    }

    mudou
}

/// Verifica se uma mensagem da caixa de entrada corresponde à sessão/agente que disparou o hook.
fn corresponde_ao_hook(item: &MensagemInboxAgente, agente: &str, sessao_id: Option<&str>) -> bool {
    if item.entregue_em_ms.is_some() {
        return false;
    }
    if let Some(alvo_agente) = item.agente_alvo.as_deref() {
        if !alvo_agente.eq_ignore_ascii_case(agente) {
            return false;
        }
    }
    if item.sessoes_alvo.is_empty() {
        return true;
    }
    let Some(sid) = sessao_id.map(str::trim).filter(|s| !s.is_empty()) else {
        return false;
    };
    item.sessoes_alvo
        .iter()
        .any(|alvo| alvo.eq_ignore_ascii_case(sid))
}

/// Consome as mensagens pendentes da caixa de entrada para a sessão atual do agente.
///
/// Marca cada mensagem como entregue no `inbox.json` e atualiza o estado do ticket correspondente.
/// Nunca falha nem bloqueia: em qualquer erro de leitura/gravação devolve lista vazia.
pub fn consumir_mensagens_para_sessao(
    pasta_dados: &Path,
    agente: &str,
    sessao_id: Option<&str>,
) -> Vec<MensagemInboxAgente> {
    let mut inbox = carregar_inbox(pasta_dados);
    if inbox.mensagens.is_empty() {
        return Vec::new();
    }
    let agora = agora_ms();
    let mut entregues = Vec::new();
    let mut tickets_afetados: Vec<String> = Vec::new();

    for item in &mut inbox.mensagens {
        if corresponde_ao_hook(item, agente, sessao_id) {
            item.entregue_em_ms = Some(agora);
            item.entregue_para_sessao = sessao_id.map(String::from);
            if !tickets_afetados.contains(&item.ticket_caminho) {
                tickets_afetados.push(item.ticket_caminho.clone());
            }
            entregues.push(item.clone());
        }
    }

    if entregues.is_empty() {
        return Vec::new();
    }

    if salvar_inbox(pasta_dados, &mut inbox).is_err() {
        return Vec::new();
    }

    for caminho in tickets_afetados {
        let mut estado = carregar_estado_ticket(pasta_dados, &caminho);
        if sincronizar_entregas_no_estado(pasta_dados, &mut estado) {
            let _ = salvar_estado_ticket(pasta_dados, &estado);
        }
    }

    entregues
}

/// Formata as mensagens entregues pelo hook em texto claro para `additionalContext`.
pub fn formatar_contexto_adicional_inbox(mensagens: &[MensagemInboxAgente]) -> String {
    let mut blocos = Vec::with_capacity(mensagens.len());
    for m in mensagens {
        let chave = if m.ticket_chave.trim().is_empty() {
            "ticket do Kanban"
        } else {
            m.ticket_chave.trim()
        };
        blocos.push(format!(
            "[Orientação do usuário via chat lateral do ticket {chave}]: {}",
            m.texto.trim()
        ));
    }
    format!(
        "{}\nLeve essa orientação em conta no trabalho atual do ticket (este aviso não bloqueia a ferramenta).",
        blocos.join("\n")
    )
}

/// Indica se a conversa ativa passou do limite de 30 minutos sem atividade.
pub fn conversa_expirou_inatividade(conversa: &ConversaChatLateral, agora: u64) -> bool {
    agora.saturating_sub(conversa.ultima_atividade_em_ms) >= PRAZO_INATIVIDADE_MS
}

/// Extrai um bloco opcional `<sugestao_agente>...</sugestao_agente>` da resposta da IA,
/// devolvendo `(texto_visivel_limpo, sugestao_opcional)`.
pub fn extrair_sugestao_da_resposta(resposta: &str) -> (String, Option<String>) {
    const ABRE: &str = "<sugestao_agente>";
    const FECHA: &str = "</sugestao_agente>";

    let Some(inicio) = resposta.find(ABRE) else {
        return (resposta.trim().to_string(), None);
    };
    let apos_abre = inicio + ABRE.len();
    let Some(rel_fim) = resposta[apos_abre..].find(FECHA) else {
        return (resposta.trim().to_string(), None);
    };
    let fim_conteudo = apos_abre + rel_fim;
    let sugestao = resposta[apos_abre..fim_conteudo].trim().to_string();

    let antes = resposta[..inicio].trim_end();
    let depois = resposta[fim_conteudo + FECHA.len()..].trim_start();
    let texto_limpo = match (antes.is_empty(), depois.is_empty()) {
        (true, true) => String::new(),
        (false, true) => antes.to_string(),
        (true, false) => depois.to_string(),
        (false, false) => format!("{antes}\n\n{depois}"),
    };

    let sugestao_opt = if sugestao.is_empty() {
        None
    } else {
        Some(sugestao)
    };
    (texto_limpo, sugestao_opt)
}

/// Interpreta o título e o resumo devolvidos pela IA ao encerrar a conversa,
/// com fallback determinístico baseado nas mensagens quando o texto não traz JSON válido.
pub fn analisar_titulo_e_resumo(
    resposta_bruta: &str,
    mensagens: &[MensagemChatLateral],
) -> (String, String) {
    let limpo = resposta_bruta
        .trim()
        .trim_start_matches("```json")
        .trim_start_matches("```")
        .trim_end_matches("```")
        .trim();

    if let Some((ini, fim)) = limpo.find('{').zip(limpo.rfind('}')) {
        if ini < fim {
            if let Ok(valor) = serde_json::from_str::<serde_json::Value>(&limpo[ini..=fim]) {
                let titulo = valor
                    .get("titulo")
                    .and_then(|v| v.as_str())
                    .map(str::trim)
                    .filter(|s| !s.is_empty());
                let resumo = valor
                    .get("resumo")
                    .and_then(|v| v.as_str())
                    .map(str::trim)
                    .filter(|s| !s.is_empty());
                if let (Some(t), Some(r)) = (titulo, resumo) {
                    return (cortar_texto(t, 80), cortar_texto(r, 240));
                }
            }
        }
    }

    let primeira_pergunta = mensagens
        .iter()
        .find(|m| m.autor == AutorMensagemChat::Usuario)
        .map(|m| m.texto.trim())
        .unwrap_or("Conversa sobre o ticket");
    let ultima_resposta = mensagens
        .iter()
        .rev()
        .find(|m| m.autor == AutorMensagemChat::Ia)
        .map(|m| m.texto.trim())
        .unwrap_or("Conversa encerrada sem resposta registrada.");

    (
        cortar_texto(primeira_pergunta, 68),
        cortar_texto(ultima_resposta, 180),
    )
}

fn cortar_texto(texto: &str, max_chars: usize) -> String {
    let linha = texto.split_whitespace().collect::<Vec<_>>().join(" ");
    let mut chars = linha.chars();
    let prefixo: String = chars.by_ref().take(max_chars).collect();
    if chars.next().is_some() {
        format!("{}…", prefixo.trim_end())
    } else {
        prefixo
    }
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

/// Pergunta em andamento no chat lateral de um ticket (AIE-82). Vive só em memória: a execução
/// da CLI continua em segundo plano mesmo que a tela do ticket seja fechada.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct PerguntaEmAndamento {
    pub pergunta: String,
    pub iniciada_em_ms: u64,
}

/// Resposta completa devolvida à interface do Kanban para renderizar o chat lateral.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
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

/// Item de checklist de um ticket fornecido ao chat lateral.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ItemChecklistChat {
    pub texto: String,
    pub concluido: bool,
}

/// Comentário de um ticket fornecido ao chat lateral.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ComentarioTicketChat {
    pub autor: String,
    pub conteudo: String,
}

/// Log vinculado a um ticket com situação de atividade avaliada pelo adapter.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LogVinculadoTicket {
    pub caminho_relativo: String,
    pub ativo: bool,
}

/// Contexto de um ticket desacoplado de `crates/kanban` e `crates/logs`.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ContextoTicketChat {
    pub chave: String,
    pub titulo: String,
    pub status: String,
    pub descricao: String,
    pub contexto_regras: String,
    pub checklist: Vec<ItemChecklistChat>,
    pub comentarios: Vec<ComentarioTicketChat>,
    pub logs: Vec<LogVinculadoTicket>,
}

/// Porta para carregar o contexto estruturado de um ticket no cofre.
pub trait ContextoChatTicket: Send + Sync {
    fn obter_ticket(&self, ticket_caminho: &str) -> Result<Option<ContextoTicketChat>, String>;
}

/// Informações inferidas a partir dos logs vinculados ao ticket.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct InfoLogsTicket {
    pub motor_detectado: Option<MotorChatLateral>,
    pub sessoes_vinculadas: Vec<String>,
    pub sessao_ativa: bool,
    pub rotulo_agente: Option<String>,
    pub trecho_recente_log: Option<String>,
}

/// Parâmetros de uma invocação de CLI emitida pelo gestor do chat lateral.
#[derive(Debug, Clone)]
pub struct RequisicaoCli<'a> {
    pub motor: MotorChatLateral,
    pub modelo: &'a str,
    pub esforco: &'a str,
    pub prompt: &'a str,
    pub pasta_trabalho: &'a Path,
    pub token_claude: Option<&'a str>,
    pub somente_leitura_com_tools: bool,
    pub timeout: Duration,
    pub cancelar: Option<Arc<AtomicBool>>,
}

/// Porta de execução das CLIs (`claude -p` / `agy -p`) para desacoplar processos externos nos testes.
pub trait ExecutorCli: Send + Sync {
    fn disponivel(&self, motor: MotorChatLateral) -> bool;
    fn executar(&self, req: RequisicaoCli<'_>) -> Result<String, String>;
}

/// Adapter de produção que invoca `claude` e `agy` no sistema via `core::clis`.
#[derive(Debug, Default, Clone, Copy)]
pub struct ExecutorCliSistema;

impl ExecutorCli for ExecutorCliSistema {
    fn disponivel(&self, motor: MotorChatLateral) -> bool {
        match motor {
            MotorChatLateral::Claude => caminho_claude().is_some(),
            MotorChatLateral::Antigravity => caminho_agy().is_some(),
        }
    }

    fn executar(&self, req: RequisicaoCli<'_>) -> Result<String, String> {
        let op = OpcoesExecucaoCli {
            modelo: req.modelo,
            esforco: req.esforco,
            prompt: req.prompt,
            pasta_trabalho: req.pasta_trabalho,
            token_claude: req.token_claude,
            somente_leitura_com_tools: req.somente_leitura_com_tools,
            timeout: req.timeout,
            cancelar: req.cancelar,
        };
        match req.motor {
            MotorChatLateral::Claude => executar_claude(&op),
            MotorChatLateral::Antigravity => executar_agy(&op),
        }
    }
}

/// Caminhos e credenciais resolvidos pelo adapter para uma operação do chat lateral.
#[derive(Debug, Clone, Copy)]
pub struct AmbienteChatLateral<'a> {
    pub pasta_dados: &'a Path,
    pub raiz_cofre: &'a Path,
    pub pasta_trabalho: &'a Path,
    pub token_claude: Option<&'a str>,
}

/// Escolha manual de motor, modelo e esforço enviada pela interface.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct EscolhaMotorChat {
    pub motor: Option<MotorChatLateral>,
    pub modelo: Option<String>,
    pub esforco: Option<String>,
}

fn buscar_valor_yaml<'a>(mapa: &'a YamlMapping, chave: &str) -> Option<&'a YamlValue> {
    mapa.iter().find_map(|(k, v)| match k {
        YamlValue::String(s) if s.eq_ignore_ascii_case(chave) => Some(v),
        _ => None,
    })
}

fn extrair_texto_chave(mapa: &YamlMapping, chaves: &[&str]) -> Option<String> {
    for chave in chaves {
        let Some(valor) = buscar_valor_yaml(mapa, chave) else {
            continue;
        };
        let bruto = match valor {
            YamlValue::String(s) => s.trim().to_string(),
            YamlValue::Number(n) => n.to_string(),
            _ => continue,
        };
        if !bruto.is_empty() {
            return Some(bruto);
        }
    }
    None
}

fn detectar_motor_yaml(valor: &YamlValue) -> Option<MotorChatLateral> {
    match valor {
        YamlValue::String(s) => {
            let minuscula = s.to_ascii_lowercase();
            if minuscula.contains("antigravity") || minuscula.contains("gemini") {
                Some(MotorChatLateral::Antigravity)
            } else if minuscula.contains("claude") {
                Some(MotorChatLateral::Claude)
            } else {
                None
            }
        }
        YamlValue::Sequence(lista) => lista.iter().find_map(detectar_motor_yaml),
        _ => None,
    }
}

/// Lê todas as sessões (`sessao`, `session_id`, `sessao_pai`) e o motor (`Claude` ou `Antigravity`)
/// do frontmatter YAML de uma nota de log. Em logs de subagente, preserva tanto a sessão própria
/// quanto `sessao_pai` para que hooks disparados pela sessão pai casem com o `inbox.json`.
pub fn ler_sessoes_e_motor_nota_log(conteudo: &str) -> (Vec<String>, Option<MotorChatLateral>) {
    let sem_bom = conteudo.strip_prefix('\u{feff}').unwrap_or(conteudo);
    let (Some(yaml_bruto), _) = separar_frontmatter(sem_bom) else {
        return (Vec::new(), None);
    };
    let Ok(YamlValue::Mapping(mapa)) = parsear_yaml(&yaml_bruto) else {
        return (Vec::new(), None);
    };

    let mut sessoes = Vec::new();
    for chave in ["sessao", "session_id", "sessao_pai"] {
        if let Some(valor) = extrair_texto_chave(&mapa, &[chave]) {
            if !sessoes.contains(&valor) {
                sessoes.push(valor);
            }
        }
    }

    let mut motor = ["agente", "agent", "tags", "up"]
        .iter()
        .find_map(|chave| buscar_valor_yaml(&mapa, chave).and_then(detectar_motor_yaml));

    if motor.is_none() {
        motor = mapa.iter().find_map(|(k, v)| {
            let chave = k.as_str().unwrap_or_default();
            if chave.eq_ignore_ascii_case("sessao")
                || chave.eq_ignore_ascii_case("session_id")
                || chave.eq_ignore_ascii_case("sessao_pai")
            {
                return None;
            }
            detectar_motor_yaml(v)
        });
    }

    (sessoes, motor)
}

/// Lê a sessão principal (`sessao`, `session_id` ou fallback `sessao_pai`) e o motor (`Claude` ou
/// `Antigravity`) do frontmatter YAML de uma nota de log.
pub fn ler_metadados_nota_log(conteudo: &str) -> (Option<String>, Option<MotorChatLateral>) {
    let (sessoes, motor) = ler_sessoes_e_motor_nota_log(conteudo);
    (sessoes.into_iter().next(), motor)
}

/// Inspeciona os logs vinculados ao ticket para descobrir motor, `session_id`, atividade e trecho recente.
pub fn inspecionar_logs_ticket(raiz_cofre: &Path, logs: &[LogVinculadoTicket]) -> InfoLogsTicket {
    let mut info = InfoLogsTicket::default();

    for vinculo in logs.iter().rev() {
        let caminho_rel = vinculo.caminho_relativo.trim();
        if caminho_rel.is_empty() {
            continue;
        }
        if vinculo.ativo {
            info.sessao_ativa = true;
        }

        let caminho_abs = raiz_cofre.join(caminho_rel);
        let Ok(conteudo) = fs::read_to_string(&caminho_abs) else {
            continue;
        };

        let (sessoes, motor) = ler_sessoes_e_motor_nota_log(&conteudo);
        for sid in sessoes {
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

/// Resolve o motor efetivo (manual ou herdado do log vinculado) e indica se foi automático.
pub fn resolver_motor(
    estado: &EstadoChatTicket,
    info: &InfoLogsTicket,
) -> (MotorChatLateral, bool) {
    if let Some(escolhido) = estado.motor_escolhido {
        return (escolhido, false);
    }
    let detectado = info.motor_detectado.unwrap_or(MotorChatLateral::Claude);
    (detectado, true)
}

/// Resolve o modelo e o nível de esforço efetivos para o motor escolhido.
pub fn resolver_modelo_e_esforco(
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

/// Monta o prompt somente-leitura enviado à CLI para responder uma pergunta do chat lateral.
pub fn montar_prompt_pergunta(
    ticket: &ContextoTicketChat,
    info: &InfoLogsTicket,
    historico: &[MensagemChatLateral],
    pergunta: &str,
) -> String {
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

    prompt.push_str(&format!(
        "=== TICKET {}: {} ===\n",
        ticket.chave, ticket.titulo
    ));
    prompt.push_str(&format!("Status: {}\n", ticket.status));
    if !ticket.descricao.trim().is_empty() {
        prompt.push_str("\nDescrição:\n");
        prompt.push_str(&recortar_inicio(ticket.descricao.trim(), 2_500));
        prompt.push('\n');
    }
    if !ticket.contexto_regras.trim().is_empty() {
        prompt.push_str("\nContexto e Regras:\n");
        prompt.push_str(&recortar_inicio(ticket.contexto_regras.trim(), 2_500));
        prompt.push('\n');
    }
    if !ticket.checklist.is_empty() {
        prompt.push_str("\nChecklist:\n");
        for item in ticket.checklist.iter().take(20) {
            let marca = if item.concluido { "[x]" } else { "[ ]" };
            prompt.push_str(&format!("- {marca} {}\n", item.texto));
        }
    }
    if !ticket.comentarios.is_empty() {
        prompt.push_str("\nComentários recentes do ticket:\n");
        for c in ticket.comentarios.iter().rev().take(6).rev() {
            let autor = if c.autor.trim().is_empty() {
                "Usuário"
            } else {
                c.autor.trim()
            };
            prompt.push_str(&format!(
                "- {autor}: {}\n",
                recortar_inicio(c.conteudo.trim(), 400)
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

/// Monta o prompt curto de encerramento para resumir uma conversa em card.
pub fn montar_prompt_resumo(ticket_chave: &str, mensagens: &[MensagemChatLateral]) -> String {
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

/// Callback disparado quando uma pergunta inicia (`true`) ou termina (`false`) no ticket.
pub type CallbackAndamento = Arc<dyn Fn(&str, bool) + Send + Sync>;
/// Fonte de relógio em milissegundos desde o epoch Unix.
pub type RelogioMs = Arc<dyn Fn() -> u64 + Send + Sync>;

/// Orquestrador do chat lateral com estado de instância isolado (sem globais de processo).
pub struct GestorChatLateral {
    executor: Arc<dyn ExecutorCli>,
    ao_mudar_andamento: CallbackAndamento,
    relogio: RelogioMs,
    em_andamento: Mutex<HashMap<String, PerguntaEmAndamento>>,
    cancelamentos: Mutex<HashMap<String, Arc<AtomicBool>>>,
    contador_id: AtomicU64,
}

/// Guarda RAII que limpa o estado de pergunta em andamento e cancelamento mesmo em erro.
struct GuardaPergunta<'a> {
    gestor: &'a GestorChatLateral,
    ticket_caminho: String,
}

impl<'a> GuardaPergunta<'a> {
    fn iniciar(
        gestor: &'a GestorChatLateral,
        ticket_caminho: &str,
        pergunta: &str,
    ) -> Result<(Self, Arc<AtomicBool>), String> {
        let cancelar = Arc::new(AtomicBool::new(false));
        {
            let mut mapa = gestor
                .em_andamento
                .lock()
                .map_err(|_| "Estado do chat indisponível.".to_string())?;
            if mapa.contains_key(ticket_caminho) {
                return Err(
                    "A IA ainda está respondendo a pergunta anterior deste ticket.".to_string(),
                );
            }
            mapa.insert(
                ticket_caminho.to_string(),
                PerguntaEmAndamento {
                    pergunta: pergunta.to_string(),
                    iniciada_em_ms: gestor.agora(),
                },
            );
        }
        if let Ok(mut mapa_canc) = gestor.cancelamentos.lock() {
            mapa_canc.insert(ticket_caminho.to_string(), Arc::clone(&cancelar));
        }
        (gestor.ao_mudar_andamento)(ticket_caminho, true);
        Ok((
            Self {
                gestor,
                ticket_caminho: ticket_caminho.to_string(),
            },
            cancelar,
        ))
    }
}

impl Drop for GuardaPergunta<'_> {
    fn drop(&mut self) {
        if let Ok(mut mapa) = self.gestor.em_andamento.lock() {
            mapa.remove(&self.ticket_caminho);
        }
        if let Ok(mut mapa_canc) = self.gestor.cancelamentos.lock() {
            mapa_canc.remove(&self.ticket_caminho);
        }
        (self.gestor.ao_mudar_andamento)(&self.ticket_caminho, false);
    }
}

impl GestorChatLateral {
    /// Cria uma instância isolada do gestor com executor de CLI e callback de andamento.
    pub fn novo(executor: Arc<dyn ExecutorCli>, ao_mudar_andamento: CallbackAndamento) -> Self {
        Self {
            executor,
            ao_mudar_andamento,
            relogio: Arc::new(agora_ms),
            em_andamento: Mutex::new(HashMap::new()),
            cancelamentos: Mutex::new(HashMap::new()),
            contador_id: AtomicU64::new(1),
        }
    }

    /// Substitui a fonte de tempo (útil para testes determinísticos de inatividade).
    pub fn com_relogio(mut self, relogio: RelogioMs) -> Self {
        self.relogio = relogio;
        self
    }

    fn agora(&self) -> u64 {
        (self.relogio)()
    }

    fn novo_id(&self, prefixo: &str) -> String {
        let seq = self.contador_id.fetch_add(1, Ordering::Relaxed);
        format!("{prefixo}-{}-{seq}", self.agora())
    }

    fn pergunta_em_andamento(&self, ticket_caminho: &str) -> Option<PerguntaEmAndamento> {
        self.em_andamento
            .lock()
            .ok()
            .and_then(|mapa| mapa.get(ticket_caminho).cloned())
    }

    /// Lista os caminhos de tickets com pergunta em andamento no momento.
    pub fn listar_em_andamento(&self) -> Vec<String> {
        self.em_andamento
            .lock()
            .map(|mapa| mapa.keys().cloned().collect())
            .unwrap_or_default()
    }

    /// Sinaliza cancelamento cooperativo para a pergunta em andamento deste ticket.
    pub fn cancelar(&self, ticket_caminho: &str) -> bool {
        if let Ok(mapa) = self.cancelamentos.lock() {
            if let Some(flag) = mapa.get(ticket_caminho) {
                flag.store(true, Ordering::Relaxed);
                return true;
            }
        }
        false
    }

    fn montar_dto(
        &self,
        estado: EstadoChatTicket,
        info: &InfoLogsTicket,
    ) -> RespostaEstadoChatLateral {
        let (motor_efetivo, motor_automatico) = resolver_motor(&estado, info);
        let (modelo_efetivo, esforco_efetivo) = resolver_modelo_e_esforco(motor_efetivo, &estado);
        RespostaEstadoChatLateral {
            pergunta_em_andamento: self.pergunta_em_andamento(&estado.ticket_caminho),
            estado,
            motor_efetivo,
            modelo_efetivo,
            esforco_efetivo,
            motor_automatico,
            sessao_principal_ativa: info.sessao_ativa,
            agente_principal_rotulo: info.rotulo_agente.clone(),
            claude_disponivel: self.executor.disponivel(MotorChatLateral::Claude),
            antigravity_disponivel: self.executor.disponivel(MotorChatLateral::Antigravity),
        }
    }

    fn carregar_contexto_logs(
        contexto: &dyn ContextoChatTicket,
        raiz_cofre: &Path,
        ticket_caminho: &str,
    ) -> Result<(Option<ContextoTicketChat>, InfoLogsTicket, String), String> {
        let ticket = contexto.obter_ticket(ticket_caminho)?;
        let info = ticket
            .as_ref()
            .map(|t| inspecionar_logs_ticket(raiz_cofre, &t.logs))
            .unwrap_or_default();
        let chave = ticket
            .as_ref()
            .map(|t| t.chave.clone())
            .filter(|c| !c.trim().is_empty())
            .unwrap_or_else(|| ticket_caminho.to_string());
        Ok((ticket, info, chave))
    }

    /// Encerra a conversa ativa, gerando título e resumo (com fallback determinístico se a CLI falhar).
    fn fechar_conversa_em_card(
        &self,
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
        let resposta_resumo = self
            .executor
            .executar(RequisicaoCli {
                motor: ativa.motor,
                modelo: modelo_resumo,
                esforco: esforco_resumo,
                prompt: &prompt_resumo,
                pasta_trabalho,
                token_claude,
                somente_leitura_com_tools: false,
                timeout: Duration::from_secs(30),
                cancelar: None,
            })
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
            encerrada_em_ms: self.agora(),
            mensagens_enviadas_agente,
            mensagens: ativa.mensagens,
        };

        estado.conversas_encerradas.insert(0, card);
        estado
            .conversas_encerradas
            .truncate(LIMITE_CONVERSAS_ENCERRADAS);
        true
    }

    /// Lê o estado do ticket, sincroniza entregas do inbox e encerra conversa expirada por inatividade.
    pub fn obter_estado(
        &self,
        contexto: &dyn ContextoChatTicket,
        amb: AmbienteChatLateral<'_>,
        ticket_caminho: &str,
    ) -> Result<RespostaEstadoChatLateral, String> {
        let (_, info, chave) =
            Self::carregar_contexto_logs(contexto, amb.raiz_cofre, ticket_caminho)?;
        let mut chat = carregar_estado_ticket(amb.pasta_dados, ticket_caminho);
        let mut mudou = sincronizar_entregas_no_estado(amb.pasta_dados, &mut chat);

        if self.pergunta_em_andamento(ticket_caminho).is_none()
            && chat
                .conversa_ativa
                .as_ref()
                .is_some_and(|ativa| conversa_expirou_inatividade(ativa, self.agora()))
            && self.fechar_conversa_em_card(
                &mut chat,
                &chave,
                MotivoEncerramento::Inatividade,
                amb.pasta_trabalho,
                amb.token_claude,
            )
        {
            mudou = true;
        }

        if mudou {
            salvar_estado_ticket(amb.pasta_dados, &chat)?;
        }
        Ok(self.montar_dto(chat, &info))
    }

    /// Liga ou desliga o toggle do Chat IA para o ticket.
    pub fn definir_ativo(
        &self,
        contexto: &dyn ContextoChatTicket,
        pasta_dados: &Path,
        raiz_cofre: &Path,
        ticket_caminho: &str,
        ativo: bool,
    ) -> Result<RespostaEstadoChatLateral, String> {
        let (_, info, _) = Self::carregar_contexto_logs(contexto, raiz_cofre, ticket_caminho)?;
        let mut chat = carregar_estado_ticket(pasta_dados, ticket_caminho);
        chat.ativo = ativo;
        sincronizar_entregas_no_estado(pasta_dados, &mut chat);
        salvar_estado_ticket(pasta_dados, &chat)?;
        Ok(self.montar_dto(chat, &info))
    }

    /// Define escolha manual de motor, modelo e esforço (`motor = None` volta ao automático).
    pub fn definir_motor(
        &self,
        contexto: &dyn ContextoChatTicket,
        pasta_dados: &Path,
        raiz_cofre: &Path,
        ticket_caminho: &str,
        escolha: EscolhaMotorChat,
    ) -> Result<RespostaEstadoChatLateral, String> {
        let (_, info, _) = Self::carregar_contexto_logs(contexto, raiz_cofre, ticket_caminho)?;
        let mut chat = carregar_estado_ticket(pasta_dados, ticket_caminho);
        chat.motor_escolhido = escolha.motor;
        chat.modelo_escolhido = if escolha.motor.is_none() {
            None
        } else {
            escolha.modelo
        };
        chat.esforco_escolhido = if escolha.motor.is_none() {
            None
        } else {
            escolha.esforco
        };
        salvar_estado_ticket(pasta_dados, &chat)?;
        Ok(self.montar_dto(chat, &info))
    }

    /// Executa uma pergunta no chat lateral em modo somente-leitura, atualizando histórico e estado.
    pub fn perguntar(
        &self,
        contexto: &dyn ContextoChatTicket,
        amb: AmbienteChatLateral<'_>,
        ticket_caminho: &str,
        pergunta: &str,
    ) -> Result<RespostaEstadoChatLateral, String> {
        let texto_pergunta = pergunta.trim().to_string();
        if texto_pergunta.is_empty() {
            return Err("Escreva uma pergunta antes de enviar.".to_string());
        }

        let (guarda, cancelar) = GuardaPergunta::iniciar(self, ticket_caminho, &texto_pergunta)?;

        let (ticket_opt, info, chave_ticket) =
            Self::carregar_contexto_logs(contexto, amb.raiz_cofre, ticket_caminho)?;
        let ticket = ticket_opt.ok_or_else(|| "Ticket não encontrado no cofre.".to_string())?;

        let mut chat = carregar_estado_ticket(amb.pasta_dados, ticket_caminho);
        sincronizar_entregas_no_estado(amb.pasta_dados, &mut chat);

        if chat
            .conversa_ativa
            .as_ref()
            .is_some_and(|ativa| conversa_expirou_inatividade(ativa, self.agora()))
        {
            self.fechar_conversa_em_card(
                &mut chat,
                &chave_ticket,
                MotivoEncerramento::Inatividade,
                amb.pasta_trabalho,
                amb.token_claude,
            );
            salvar_estado_ticket(amb.pasta_dados, &chat)?;
        }

        let (motor, _) = resolver_motor(&chat, &info);
        let (modelo_efetivo, esforco_efetivo) = resolver_modelo_e_esforco(motor, &chat);
        let agora = self.agora();
        let historico_previo = chat
            .conversa_ativa
            .as_ref()
            .map(|c| c.mensagens.clone())
            .unwrap_or_default();

        let prompt = montar_prompt_pergunta(&ticket, &info, &historico_previo, &texto_pergunta);
        let inicio = Instant::now();
        let resposta_bruta = self.executor.executar(RequisicaoCli {
            motor,
            modelo: &modelo_efetivo,
            esforco: &esforco_efetivo,
            prompt: &prompt,
            pasta_trabalho: amb.pasta_trabalho,
            token_claude: amb.token_claude,
            somente_leitura_com_tools: true,
            timeout: Duration::from_secs(180),
            cancelar: Some(cancelar),
        })?;
        let duracao_ms = inicio.elapsed().as_millis() as u64;

        // Recarrega o estado: durante a execução o usuário pode ter trocado o motor, confirmado
        // ou descartado uma sugestão; gravar o estado antigo desfaria essas mudanças.
        let mut chat = carregar_estado_ticket(amb.pasta_dados, ticket_caminho);
        sincronizar_entregas_no_estado(amb.pasta_dados, &mut chat);

        let (texto_visivel, sugestao_texto) = extrair_sugestao_da_resposta(&resposta_bruta);
        if texto_visivel.is_empty() && sugestao_texto.is_none() {
            return Err(
                "A IA retornou uma resposta vazia. Tente perguntar novamente ou ajustar o modelo/esforço."
                    .to_string(),
            );
        }
        let sugestao = sugestao_texto.map(|txt| SugestaoAgentePrincipal {
            id: self.novo_id("sug"),
            texto: txt,
            status: StatusSugestaoAgente::AguardandoConfirmacao,
            mensagem_inbox_id: None,
            entregue_em_ms: None,
        });

        let id_conv = self.novo_id("conv");
        let id_msg_usuario = self.novo_id("msg");
        let id_msg_ia = self.novo_id("msg");
        let agora_fim = self.agora();

        let ativa = chat
            .conversa_ativa
            .get_or_insert_with(|| ConversaChatLateral {
                id: id_conv,
                iniciada_em_ms: agora,
                ultima_atividade_em_ms: agora,
                motor,
                mensagens: Vec::new(),
            });

        ativa.motor = motor;
        ativa.mensagens.push(MensagemChatLateral {
            id: id_msg_usuario,
            autor: AutorMensagemChat::Usuario,
            texto: texto_pergunta,
            criada_em_ms: agora,
            duracao_ms: None,
            motor: None,
            arquivos_lidos: Vec::new(),
            sugestao_agente: None,
        });

        ativa.ultima_atividade_em_ms = agora_fim;
        ativa.mensagens.push(MensagemChatLateral {
            id: id_msg_ia,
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

        salvar_estado_ticket(amb.pasta_dados, &chat)?;
        drop(guarda);
        Ok(self.montar_dto(chat, &info))
    }

    /// Confirma e enfileira uma sugestão de mensagem para o agente principal no `inbox.json`.
    pub fn confirmar_sugestao(
        &self,
        contexto: &dyn ContextoChatTicket,
        pasta_dados: &Path,
        raiz_cofre: &Path,
        ticket_caminho: &str,
        sugestao_id: &str,
        texto_editado: Option<String>,
    ) -> Result<RespostaEstadoChatLateral, String> {
        let (_, info, ticket_chave) =
            Self::carregar_contexto_logs(contexto, raiz_cofre, ticket_caminho)?;
        let mut chat = carregar_estado_ticket(pasta_dados, ticket_caminho);
        let (motor_efetivo, _) = resolver_motor(&chat, &info);

        let mut achou = false;
        let mut mensagem_para_inbox = None;
        let inbox_id = self.novo_id("inb");
        let status_destino = if info.sessao_ativa {
            StatusSugestaoAgente::NaFila
        } else {
            StatusSugestaoAgente::SessaoOciosa
        };

        if let Some(ativa) = chat.conversa_ativa.as_mut() {
            for msg in &mut ativa.mensagens {
                let Some(sug) = msg.sugestao_agente.as_mut() else {
                    continue;
                };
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

        if !achou {
            return Err("Sugestão não encontrada na conversa ativa.".to_string());
        }

        if let Some(texto_final) = mensagem_para_inbox {
            enfileirar_mensagem_inbox(
                pasta_dados,
                MensagemInboxAgente {
                    id: inbox_id,
                    ticket_chave,
                    ticket_caminho: ticket_caminho.to_string(),
                    sessoes_alvo: info.sessoes_vinculadas.clone(),
                    agente_alvo: Some(motor_efetivo.como_agente().to_string()),
                    texto: texto_final,
                    criada_em_ms: self.agora(),
                    entregue_em_ms: None,
                    entregue_para_sessao: None,
                },
            )?;
        }

        salvar_estado_ticket(pasta_dados, &chat)?;
        Ok(self.montar_dto(chat, &info))
    }

    /// Descarta uma sugestão de envio ao agente principal sem colocá-la na fila.
    pub fn descartar_sugestao(
        &self,
        contexto: &dyn ContextoChatTicket,
        pasta_dados: &Path,
        raiz_cofre: &Path,
        ticket_caminho: &str,
        sugestao_id: &str,
    ) -> Result<RespostaEstadoChatLateral, String> {
        let (_, info, _) = Self::carregar_contexto_logs(contexto, raiz_cofre, ticket_caminho)?;
        let mut chat = carregar_estado_ticket(pasta_dados, ticket_caminho);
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
        salvar_estado_ticket(pasta_dados, &chat)?;
        Ok(self.montar_dto(chat, &info))
    }

    /// Encerra a conversa ativa (manualmente ou por inatividade), gerando título + resumo em card.
    pub fn encerrar_conversa(
        &self,
        contexto: &dyn ContextoChatTicket,
        amb: AmbienteChatLateral<'_>,
        ticket_caminho: &str,
        motivo: Option<MotivoEncerramento>,
    ) -> Result<RespostaEstadoChatLateral, String> {
        if self.pergunta_em_andamento(ticket_caminho).is_some() {
            return Err(
                "A IA ainda está respondendo: espere terminar ou pare a pergunta antes de encerrar."
                    .to_string(),
            );
        }
        let (_, info, chave) =
            Self::carregar_contexto_logs(contexto, amb.raiz_cofre, ticket_caminho)?;
        let mut chat = carregar_estado_ticket(amb.pasta_dados, ticket_caminho);
        sincronizar_entregas_no_estado(amb.pasta_dados, &mut chat);
        self.fechar_conversa_em_card(
            &mut chat,
            &chave,
            motivo.unwrap_or(MotivoEncerramento::Manual),
            amb.pasta_trabalho,
            amb.token_claude,
        );
        salvar_estado_ticket(amb.pasta_dados, &chat)?;
        Ok(self.montar_dto(chat, &info))
    }
}

#[cfg(test)]
mod testes {
    use super::*;

    #[test]
    fn estado_persiste_toggle_e_motor_por_ticket() {
        let dir = tempfile::tempdir().unwrap();
        let caminho = "Projetos/App/Cards/AIE-74.md";

        let inicial = carregar_estado_ticket(dir.path(), caminho);
        assert!(!inicial.ativo);
        assert_eq!(inicial.motor_escolhido, None);

        let mut atualizado = inicial;
        atualizado.ativo = true;
        atualizado.motor_escolhido = Some(MotorChatLateral::Antigravity);
        salvar_estado_ticket(dir.path(), &atualizado).unwrap();

        let recarregado = carregar_estado_ticket(dir.path(), caminho);
        assert!(recarregado.ativo);
        assert_eq!(
            recarregado.motor_escolhido,
            Some(MotorChatLateral::Antigravity)
        );
    }

    #[test]
    fn extrai_sugestao_do_agente_e_limpa_texto() {
        let bruta = "Sim, o hook suporta additionalContext.\n\n<sugestao_agente>Use a fila por ticket no PreToolUse.</sugestao_agente>";
        let (visivel, sugestao) = extrair_sugestao_da_resposta(bruta);
        assert_eq!(visivel, "Sim, o hook suporta additionalContext.");
        assert_eq!(
            sugestao.as_deref(),
            Some("Use a fila por ticket no PreToolUse.")
        );

        let sem = "Resposta simples sem sugestão.";
        let (v2, s2) = extrair_sugestao_da_resposta(sem);
        assert_eq!(v2, sem);
        assert!(s2.is_none());
    }

    #[test]
    fn inbox_entrega_apenas_para_sessao_alvo_e_atualiza_estado_do_ticket() {
        let dir = tempfile::tempdir().unwrap();
        let caminho = "Projetos/App/Cards/AIE-74.md";

        let mut estado = EstadoChatTicket::novo(caminho);
        estado.ativo = true;
        estado.conversa_ativa = Some(ConversaChatLateral {
            id: "conv-1".into(),
            iniciada_em_ms: 1000,
            ultima_atividade_em_ms: 1000,
            motor: MotorChatLateral::Claude,
            mensagens: vec![MensagemChatLateral {
                id: "m-1".into(),
                autor: AutorMensagemChat::Ia,
                texto: "Ok".into(),
                criada_em_ms: 1000,
                duracao_ms: Some(1200),
                motor: Some(MotorChatLateral::Claude),
                arquivos_lidos: vec![],
                sugestao_agente: Some(SugestaoAgentePrincipal {
                    id: "sug-1".into(),
                    texto: "Não mexer no parser antigo.".into(),
                    status: StatusSugestaoAgente::NaFila,
                    mensagem_inbox_id: Some("inb-1".into()),
                    entregue_em_ms: None,
                }),
            }],
        });
        salvar_estado_ticket(dir.path(), &estado).unwrap();

        enfileirar_mensagem_inbox(
            dir.path(),
            MensagemInboxAgente {
                id: "inb-1".into(),
                ticket_chave: "AIE-74".into(),
                ticket_caminho: caminho.into(),
                sessoes_alvo: vec!["sess-abc".into()],
                agente_alvo: Some("claude".into()),
                texto: "Não mexer no parser antigo.".into(),
                criada_em_ms: 1000,
                entregue_em_ms: None,
                entregue_para_sessao: None,
            },
        )
        .unwrap();

        // Outra sessão ou outro agente não consome.
        assert!(
            consumir_mensagens_para_sessao(dir.path(), "claude", Some("sess-outra")).is_empty()
        );
        assert!(
            consumir_mensagens_para_sessao(dir.path(), "antigravity", Some("sess-abc")).is_empty()
        );

        // Sessão alvo consome uma única vez.
        let entregues = consumir_mensagens_para_sessao(dir.path(), "claude", Some("sess-abc"));
        assert_eq!(entregues.len(), 1);
        assert_eq!(entregues[0].ticket_chave, "AIE-74");
        assert!(consumir_mensagens_para_sessao(dir.path(), "claude", Some("sess-abc")).is_empty());

        // Estado do ticket foi sincronizado para Entregue.
        let depois = carregar_estado_ticket(dir.path(), caminho);
        let sug = depois.conversa_ativa.unwrap().mensagens[0]
            .sugestao_agente
            .clone()
            .unwrap();
        assert_eq!(sug.status, StatusSugestaoAgente::Entregue);
        assert!(sug.entregue_em_ms.is_some());
    }

    #[test]
    fn expira_apos_30_minutos_de_inatividade() {
        let conv = ConversaChatLateral {
            id: "c1".into(),
            iniciada_em_ms: 1_000,
            ultima_atividade_em_ms: 1_000,
            motor: MotorChatLateral::Claude,
            mensagens: vec![],
        };
        assert!(!conversa_expirou_inatividade(
            &conv,
            1_000 + PRAZO_INATIVIDADE_MS - 1
        ));
        assert!(conversa_expirou_inatividade(
            &conv,
            1_000 + PRAZO_INATIVIDADE_MS
        ));
    }

    #[test]
    fn analisa_titulo_e_resumo_em_json_e_fallback() {
        let (t, r) = analisar_titulo_e_resumo(
            r#"```json
{"titulo": "Ponte com hook", "resumo": "Confirmado uso de additionalContext."}
```"#,
            &[],
        );
        assert_eq!(t, "Ponte com hook");
        assert_eq!(r, "Confirmado uso de additionalContext.");

        let msgs = vec![
            MensagemChatLateral {
                id: "1".into(),
                autor: AutorMensagemChat::Usuario,
                texto: "Onde ficam os comentários?".into(),
                criada_em_ms: 1,
                duracao_ms: None,
                motor: None,
                arquivos_lidos: vec![],
                sugestao_agente: None,
            },
            MensagemChatLateral {
                id: "2".into(),
                autor: AutorMensagemChat::Ia,
                texto: "Ficam em PainelComentarios.tsx e operacoes.rs.".into(),
                criada_em_ms: 2,
                duracao_ms: None,
                motor: Some(MotorChatLateral::Claude),
                arquivos_lidos: vec![],
                sugestao_agente: None,
            },
        ];
        let (tf, rf) = analisar_titulo_e_resumo("texto invalido", &msgs);
        assert_eq!(tf, "Onde ficam os comentários?");
        assert_eq!(rf, "Ficam em PainelComentarios.tsx e operacoes.rs.");
    }

    struct ContextoFake {
        tickets: Mutex<HashMap<String, ContextoTicketChat>>,
    }

    impl ContextoFake {
        fn com_ticket(caminho: &str, ticket: ContextoTicketChat) -> Self {
            let mut mapa = HashMap::new();
            mapa.insert(caminho.to_string(), ticket);
            Self {
                tickets: Mutex::new(mapa),
            }
        }
    }

    impl ContextoChatTicket for ContextoFake {
        fn obter_ticket(&self, ticket_caminho: &str) -> Result<Option<ContextoTicketChat>, String> {
            Ok(self.tickets.lock().unwrap().get(ticket_caminho).cloned())
        }
    }

    type HandlerCliFake = Box<dyn Fn(RequisicaoCli<'_>) -> Result<String, String> + Send + Sync>;

    struct ExecutorCliFake {
        claude_ok: bool,
        agy_ok: bool,
        prompts: Mutex<Vec<String>>,
        handler: HandlerCliFake,
    }

    impl ExecutorCliFake {
        fn novo(
            handler: impl Fn(RequisicaoCli<'_>) -> Result<String, String> + Send + Sync + 'static,
        ) -> Self {
            Self {
                claude_ok: true,
                agy_ok: true,
                prompts: Mutex::new(Vec::new()),
                handler: Box::new(handler),
            }
        }
    }

    impl ExecutorCli for ExecutorCliFake {
        fn disponivel(&self, motor: MotorChatLateral) -> bool {
            match motor {
                MotorChatLateral::Claude => self.claude_ok,
                MotorChatLateral::Antigravity => self.agy_ok,
            }
        }

        fn executar(&self, req: RequisicaoCli<'_>) -> Result<String, String> {
            self.prompts.lock().unwrap().push(req.prompt.to_string());
            (self.handler)(req)
        }
    }

    fn ticket_exemplo(logs: Vec<LogVinculadoTicket>) -> ContextoTicketChat {
        ContextoTicketChat {
            chave: "AIE-74".into(),
            titulo: "Chat lateral".into(),
            status: "Em andamento".into(),
            descricao: "Descrição do ticket".into(),
            contexto_regras: "Somente leitura".into(),
            checklist: vec![ItemChecklistChat {
                texto: "Criar módulo no core".into(),
                concluido: true,
            }],
            comentarios: vec![ComentarioTicketChat {
                autor: "Emanuell".into(),
                conteudo: "Usar trait para CLI".into(),
            }],
            logs,
        }
    }

    #[test]
    fn ler_metadados_nota_log_usa_yaml_e_prioriza_tags() {
        let md_gemini = "\u{feff}---\r\ntags: [log, gemini, sessao/ativo]\r\nup: \"[[Memória Claude]]\"\r\nsessao: \"sess-gem-1\"\r\n---\r\n# Log\r\n";
        assert_eq!(
            ler_metadados_nota_log(md_gemini),
            (
                Some("sess-gem-1".to_string()),
                Some(MotorChatLateral::Antigravity)
            )
        );

        let md_claude = "---\nsession_id: sess-cld-9\ntags:\n  - log\n  - claude\n---\nCorpo";
        assert_eq!(
            ler_metadados_nota_log(md_claude),
            (
                Some("sess-cld-9".to_string()),
                Some(MotorChatLateral::Claude)
            )
        );

        assert_eq!(ler_metadados_nota_log("sem frontmatter"), (None, None));
    }

    #[test]
    fn ler_metadados_nota_log_suporta_sessao_pai_em_logs_de_subagente() {
        let md_somente_pai =
            "---\ntags: [log, claude, subagente]\nsessao_pai: \"sess-pai-42\"\n---\nCorpo";
        assert_eq!(
            ler_metadados_nota_log(md_somente_pai),
            (
                Some("sess-pai-42".to_string()),
                Some(MotorChatLateral::Claude)
            )
        );

        let md_subagente_completo = "---\ntags: [log, claude, subagente]\nsessao: agent-sub-7\nsessao_pai: \"sess-pai-42\"\n---\nCorpo";
        assert_eq!(
            ler_metadados_nota_log(md_subagente_completo),
            (
                Some("agent-sub-7".to_string()),
                Some(MotorChatLateral::Claude)
            )
        );
        assert_eq!(
            ler_sessoes_e_motor_nota_log(md_subagente_completo),
            (
                vec!["agent-sub-7".to_string(), "sess-pai-42".to_string()],
                Some(MotorChatLateral::Claude)
            )
        );

        let dir = tempfile::tempdir().unwrap();
        let raiz_cofre = dir.path();
        fs::create_dir_all(raiz_cofre.join("Logs/Subagentes")).unwrap();
        fs::write(
            raiz_cofre.join("Logs/Subagentes/sub-1.md"),
            md_subagente_completo,
        )
        .unwrap();

        let info = inspecionar_logs_ticket(
            raiz_cofre,
            &[LogVinculadoTicket {
                caminho_relativo: "Logs/Subagentes/sub-1.md".into(),
                ativo: true,
            }],
        );
        assert_eq!(
            info.sessoes_vinculadas,
            vec!["agent-sub-7".to_string(), "sess-pai-42".to_string()]
        );
        assert_eq!(info.motor_detectado, Some(MotorChatLateral::Claude));
    }

    #[test]
    fn ciclo_multi_turno_sugestao_confirmacao_e_descarte() {
        let dir = tempfile::tempdir().unwrap();
        let pasta_dados = dir.path().join("dados");
        let raiz_cofre = dir.path().join("cofre");
        fs::create_dir_all(raiz_cofre.join("Logs")).unwrap();
        fs::write(
            raiz_cofre.join("Logs/log-1.md"),
            "---\ntags: [log, gemini]\nsessao: sess-principal\n---\nÚltimo turno do log.",
        )
        .unwrap();

        let ticket_caminho = "Quadros/AIE-74.md";
        let ctx = ContextoFake::com_ticket(
            ticket_caminho,
            ticket_exemplo(vec![LogVinculadoTicket {
                caminho_relativo: "Logs/log-1.md".into(),
                ativo: true,
            }]),
        );

        let eventos: Arc<Mutex<Vec<(String, bool)>>> = Arc::new(Mutex::new(Vec::new()));
        let eventos_cb = Arc::clone(&eventos);
        let executor = Arc::new(ExecutorCliFake::novo(|req| {
            assert_eq!(req.motor, MotorChatLateral::Antigravity);
            assert!(req.somente_leitura_com_tools);
            if req.prompt.contains("Segunda pergunta") {
                Ok("Resposta 2.\n<sugestao_agente>Seguir plano B</sugestao_agente>".into())
            } else {
                Ok("Resposta 1.\n<sugestao_agente>Sugestão descartável</sugestao_agente>".into())
            }
        }));

        let relogio_ms = Arc::new(AtomicU64::new(10_000));
        let relogio_cb = Arc::clone(&relogio_ms);
        let gestor = GestorChatLateral::novo(
            executor.clone(),
            Arc::new(move |caminho, ativo| {
                eventos_cb
                    .lock()
                    .unwrap()
                    .push((caminho.to_string(), ativo));
            }),
        )
        .com_relogio(Arc::new(move || relogio_cb.load(Ordering::Relaxed)));

        let amb = AmbienteChatLateral {
            pasta_dados: &pasta_dados,
            raiz_cofre: &raiz_cofre,
            pasta_trabalho: &raiz_cofre,
            token_claude: None,
        };

        let r1 = gestor
            .perguntar(&ctx, amb, ticket_caminho, "Primeira pergunta?")
            .unwrap();
        assert_eq!(r1.motor_efetivo, MotorChatLateral::Antigravity);
        assert!(r1.motor_automatico);
        assert!(r1.pergunta_em_andamento.is_none());
        assert_eq!(
            r1.estado.conversa_ativa.as_ref().unwrap().mensagens.len(),
            2
        );
        let sug1_id = r1.estado.conversa_ativa.as_ref().unwrap().mensagens[1]
            .sugestao_agente
            .as_ref()
            .unwrap()
            .id
            .clone();

        // Descarta a primeira sugestão.
        let apos_desc = gestor
            .descartar_sugestao(&ctx, &pasta_dados, &raiz_cofre, ticket_caminho, &sug1_id)
            .unwrap();
        assert_eq!(
            apos_desc.estado.conversa_ativa.as_ref().unwrap().mensagens[1]
                .sugestao_agente
                .as_ref()
                .unwrap()
                .status,
            StatusSugestaoAgente::Descartada
        );

        // Segundo turno inclui histórico no prompt e gera sugestão confirmada no inbox.
        relogio_ms.store(20_000, Ordering::Relaxed);
        let r2 = gestor
            .perguntar(&ctx, amb, ticket_caminho, "Segunda pergunta?")
            .unwrap();
        let prompts = executor.prompts.lock().unwrap();
        assert!(prompts[1].contains("Primeira pergunta?"));
        assert!(prompts[1].contains("Resposta 1."));
        drop(prompts);

        let sug2_id = r2.estado.conversa_ativa.as_ref().unwrap().mensagens[3]
            .sugestao_agente
            .as_ref()
            .unwrap()
            .id
            .clone();
        let apos_conf = gestor
            .confirmar_sugestao(
                &ctx,
                &pasta_dados,
                &raiz_cofre,
                ticket_caminho,
                &sug2_id,
                Some("Orientação editada".into()),
            )
            .unwrap();
        let sug2 = apos_conf.estado.conversa_ativa.unwrap().mensagens[3]
            .sugestao_agente
            .clone()
            .unwrap();
        assert_eq!(sug2.status, StatusSugestaoAgente::NaFila);
        assert_eq!(sug2.texto, "Orientação editada");

        let inbox = carregar_inbox(&pasta_dados);
        assert_eq!(inbox.mensagens.len(), 1);
        assert_eq!(inbox.mensagens[0].sessoes_alvo, vec!["sess-principal"]);
        assert_eq!(
            inbox.mensagens[0].agente_alvo.as_deref(),
            Some("antigravity")
        );
        assert_eq!(inbox.mensagens[0].texto, "Orientação editada");

        assert_eq!(
            *eventos.lock().unwrap(),
            vec![
                (ticket_caminho.to_string(), true),
                (ticket_caminho.to_string(), false),
                (ticket_caminho.to_string(), true),
                (ticket_caminho.to_string(), false),
            ]
        );
    }

    #[test]
    fn pergunta_concorrente_mesmo_ticket_falha_e_tickets_distintos_rodam_em_paralelo() {
        let dir = tempfile::tempdir().unwrap();
        let pasta_dados = dir.path().join("dados");
        let raiz_cofre = dir.path().join("cofre");
        fs::create_dir_all(&raiz_cofre).unwrap();

        let mut mapa = HashMap::new();
        mapa.insert("t/a.md".to_string(), ticket_exemplo(vec![]));
        mapa.insert("t/b.md".to_string(), ticket_exemplo(vec![]));
        let ctx = Arc::new(ContextoFake {
            tickets: Mutex::new(mapa),
        });

        let (tx_entrou, rx_entrou) = std::sync::mpsc::channel();
        let liberar = Arc::new(AtomicBool::new(false));
        let liberar_cli = Arc::clone(&liberar);

        let executor = Arc::new(ExecutorCliFake::novo(move |req| {
            if req.prompt.contains("Ticket A") {
                let _ = tx_entrou.send(());
                while !liberar_cli.load(Ordering::Acquire) {
                    std::thread::sleep(Duration::from_millis(5));
                }
            }
            Ok("Ok".into())
        }));

        let gestor = Arc::new(GestorChatLateral::novo(executor, Arc::new(|_, _| {})));

        let g1 = Arc::clone(&gestor);
        let c1 = Arc::clone(&ctx);
        let pd1 = pasta_dados.clone();
        let rc1 = raiz_cofre.clone();
        let handle = std::thread::spawn(move || {
            let amb = AmbienteChatLateral {
                pasta_dados: &pd1,
                raiz_cofre: &rc1,
                pasta_trabalho: &rc1,
                token_claude: None,
            };
            g1.perguntar(c1.as_ref(), amb, "t/a.md", "Ticket A")
        });

        rx_entrou.recv_timeout(Duration::from_secs(2)).unwrap();
        assert_eq!(gestor.listar_em_andamento(), vec!["t/a.md".to_string()]);

        let amb = AmbienteChatLateral {
            pasta_dados: &pasta_dados,
            raiz_cofre: &raiz_cofre,
            pasta_trabalho: &raiz_cofre,
            token_claude: None,
        };
        // Mesmo ticket é recusado enquanto roda.
        let err = gestor
            .perguntar(ctx.as_ref(), amb, "t/a.md", "Duplicada")
            .unwrap_err();
        assert!(err.contains("anterior"));

        // Outro ticket roda normalmente em paralelo.
        let ok_b = gestor
            .perguntar(ctx.as_ref(), amb, "t/b.md", "Ticket B")
            .unwrap();
        assert_eq!(ok_b.estado.conversa_ativa.unwrap().mensagens.len(), 2);

        liberar.store(true, Ordering::Release);
        handle.join().unwrap().unwrap();
        assert!(gestor.listar_em_andamento().is_empty());
    }

    #[test]
    fn cancelamento_aborta_e_limpa_estado_em_andamento() {
        let dir = tempfile::tempdir().unwrap();
        let pasta_dados = dir.path().join("dados");
        let raiz_cofre = dir.path().join("cofre");
        fs::create_dir_all(&raiz_cofre).unwrap();

        let ctx = Arc::new(ContextoFake::com_ticket(
            "t/cancel.md",
            ticket_exemplo(vec![]),
        ));
        let (tx_entrou, rx_entrou) = std::sync::mpsc::channel();
        let executor = Arc::new(ExecutorCliFake::novo(move |req| {
            let _ = tx_entrou.send(());
            let flag = req.cancelar.unwrap();
            while !flag.load(Ordering::Relaxed) {
                std::thread::sleep(Duration::from_millis(5));
            }
            Err("Pergunta cancelada.".into())
        }));

        let eventos: Arc<Mutex<Vec<bool>>> = Arc::new(Mutex::new(Vec::new()));
        let eventos_cb = Arc::clone(&eventos);
        let gestor = Arc::new(GestorChatLateral::novo(
            executor,
            Arc::new(move |_, ativo| eventos_cb.lock().unwrap().push(ativo)),
        ));

        let g1 = Arc::clone(&gestor);
        let c1 = Arc::clone(&ctx);
        let pd1 = pasta_dados.clone();
        let rc1 = raiz_cofre.clone();
        let handle = std::thread::spawn(move || {
            let amb = AmbienteChatLateral {
                pasta_dados: &pd1,
                raiz_cofre: &rc1,
                pasta_trabalho: &rc1,
                token_claude: None,
            };
            g1.perguntar(c1.as_ref(), amb, "t/cancel.md", "Vai cancelar")
        });

        rx_entrou.recv_timeout(Duration::from_secs(2)).unwrap();
        assert!(gestor.cancelar("t/cancel.md"));
        assert!(!gestor.cancelar("t/inexistente.md"));

        let res = handle.join().unwrap();
        assert_eq!(res.unwrap_err(), "Pergunta cancelada.");
        assert!(gestor.listar_em_andamento().is_empty());
        assert!(!gestor.cancelar("t/cancel.md"));
        assert_eq!(*eventos.lock().unwrap(), vec![true, false]);
    }

    #[test]
    fn inatividade_encerra_e_gera_resumo_com_fallback_quando_cli_falha() {
        let dir = tempfile::tempdir().unwrap();
        let pasta_dados = dir.path().join("dados");
        let raiz_cofre = dir.path().join("cofre");
        fs::create_dir_all(&raiz_cofre).unwrap();

        let ticket_caminho = "t/expira.md";
        let ctx = ContextoFake::com_ticket(ticket_caminho, ticket_exemplo(vec![]));
        let executor = Arc::new(ExecutorCliFake::novo(|req| {
            if req.somente_leitura_com_tools {
                Ok("Explicação detalhada do módulo.".into())
            } else {
                Err("falha proposital no resumo".into())
            }
        }));

        let relogio_ms = Arc::new(AtomicU64::new(5_000));
        let relogio_cb = Arc::clone(&relogio_ms);
        let gestor = GestorChatLateral::novo(executor, Arc::new(|_, _| {}))
            .com_relogio(Arc::new(move || relogio_cb.load(Ordering::Relaxed)));
        let amb = AmbienteChatLateral {
            pasta_dados: &pasta_dados,
            raiz_cofre: &raiz_cofre,
            pasta_trabalho: &raiz_cofre,
            token_claude: None,
        };

        gestor
            .perguntar(&ctx, amb, ticket_caminho, "Como funciona o cache?")
            .unwrap();

        // Avança exatamente 30 minutos e consulta estado -> encerra com fallback determinístico.
        relogio_ms.store(5_000 + PRAZO_INATIVIDADE_MS, Ordering::Relaxed);
        let estado = gestor.obter_estado(&ctx, amb, ticket_caminho).unwrap();
        assert!(estado.estado.conversa_ativa.is_none());
        assert_eq!(estado.estado.conversas_encerradas.len(), 1);
        let card = &estado.estado.conversas_encerradas[0];
        assert_eq!(card.motivo_encerramento, MotivoEncerramento::Inatividade);
        assert_eq!(card.titulo, "Como funciona o cache?");
        assert_eq!(card.resumo, "Explicação detalhada do módulo.");
    }

    #[test]
    fn instancias_do_gestor_tem_estado_em_memoria_isolado() {
        let executor = Arc::new(ExecutorCliFake::novo(|_| Ok("ok".into())));
        let g1 = GestorChatLateral::novo(executor.clone(), Arc::new(|_, _| {}));
        let g2 = GestorChatLateral::novo(executor, Arc::new(|_, _| {}));

        let (_guarda, _canc) = GuardaPergunta::iniciar(&g1, "t/isolado.md", "Oi").unwrap();
        assert_eq!(g1.listar_em_andamento(), vec!["t/isolado.md".to_string()]);
        assert!(g2.listar_em_andamento().is_empty());
    }
}
