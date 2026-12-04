//! Chat lateral nos comentários do Kanban (AIE-74): estado persistido por ticket e caixa de
//! entrada para entrega de mensagens confirmadas ao agente principal via hook.

use std::collections::hash_map::DefaultHasher;
use std::fs;
use std::hash::{Hash, Hasher};
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

use serde::{Deserialize, Serialize};

use crate::pastas::gravar_atomico;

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
}
