//! Tipos de dados de quadros e tickets do Kanban, espelhando o JSON do plugin AI Kanban.

use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};

pub use crate::{
    CHAVE_COLUNAS_CONCLUIDAS, PASTA_ANEXOS, PASTA_ARQUIVADOS, TITULO_SECAO_ARQUIVADOS,
};

/// Tipos suportados para campos personalizados de tickets.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum TipoCampoPersonalizado {
    Text,
    Number,
    Select,
    Date,
    Checkbox,
}

/// Definição de um campo personalizado configurável para os tickets.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CampoPersonalizado {
    pub id: String,
    pub name: String,
    #[serde(rename = "type")]
    pub tipo: TipoCampoPersonalizado,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub options: Option<Vec<String>>,
    pub show_badge: bool,
}

/// Datas associadas a um ticket (início, entrega e conclusão).
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DatasTicket {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub start: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub due: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub completed: Option<bool>,
}

/// Item da lista de verificação (checklist) de um ticket.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ItemChecklist {
    pub id: String,
    pub text: String,
    pub completed: bool,
}

/// Comentário registrado na seção `## Comentários` de um ticket.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Comentario {
    pub id: String,
    pub author: String,
    pub timestamp: String,
    pub content: String,
}

/// Registro de atividade na seção `## Histórico` de um ticket.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Atividade {
    pub id: String,
    pub author: String,
    pub timestamp: String,
    pub action: String,
}

/// Tipos de vínculo entre tickets (estilo Jira). Cada tipo possui um inverso para o outro lado.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TipoVinculo {
    Relates,
    Blocks,
    BlockedBy,
    Duplicates,
    DuplicatedBy,
}

impl TipoVinculo {
    /// Devolve o tipo inverso gravado no ticket de destino (espelho de `INVERSE_LINK_TYPE`).
    pub const fn inverso(self) -> Self {
        match self {
            Self::Relates => Self::Relates,
            Self::Blocks => Self::BlockedBy,
            Self::BlockedBy => Self::Blocks,
            Self::Duplicates => Self::DuplicatedBy,
            Self::DuplicatedBy => Self::Duplicates,
        }
    }
}

/// Função espelho da tabela `INVERSE_LINK_TYPE` do plugin TypeScript.
pub const fn tipo_vinculo_inverso(tipo: TipoVinculo) -> TipoVinculo {
    tipo.inverso()
}

/// Arquivo anexado a um ticket na pasta oculta `.ai-kanban/anexos/<Quadro>/<Chave>/`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Anexo {
    pub name: String,
    pub path: String,
}

/// Vínculo de um ticket para outro ticket de qualquer quadro do cofre.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct VinculoTicket {
    #[serde(rename = "type")]
    pub tipo: TipoVinculo,
    pub target: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub target_path: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub target_key: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub target_title: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub target_status: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub target_completed: Option<bool>,
}

/// Vínculo de um ticket para uma nota comum, outro quadro Kanban ou log de conversa.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct VinculoNota {
    pub link: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub path: Option<String>,
}

/// Agente de IA ao qual uma skill pertence: Claude Code ou Google Antigravity.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum HarnessSkill {
    Claude,
    Antigravity,
}

/// Lista canônica dos harnesses suportados (`SKILL_HARNESSES`).
pub const HARNESSES_SKILL: [HarnessSkill; 2] = [HarnessSkill::Claude, HarnessSkill::Antigravity];

/// Skill ativada para um ticket no frontmatter (`skills: [{ harness, name }]`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SkillTicket {
    pub harness: HarnessSkill,
    pub name: String,
}

/// Skills favoritas do usuário por harness (`FavoriteSkills`).
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SkillsFavoritas {
    #[serde(default)]
    pub claude: Vec<String>,
    #[serde(default)]
    pub antigravity: Vec<String>,
}

/// Vínculo unidirecional (Jira -> Kanban) com a issue de origem no Jira.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LinkJira {
    pub key: String,
    pub instance: String,
    pub url: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub status: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none", rename = "type")]
    pub tipo: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub synced_at: Option<String>,
}

fn eh_none_ou_falso(valor: &Option<bool>) -> bool {
    !matches!(valor, Some(true))
}

/// Dados estruturados de uma nota de ticket (`TicketData`).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Ticket {
    pub file_title: String,
    pub file_path: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub title: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub key: Option<String>,
    pub status: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cover_color: Option<String>,
    pub labels: Vec<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub dates: Option<DatasTicket>,
    pub members: Vec<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub assignee: Option<String>,
    pub custom_fields: Map<String, Value>,
    pub description: String,
    /// Decisões, restrições e regras da demanda (seção `## Contexto e Regras`, AIE-56).
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub context_rules: String,
    pub checklists: Vec<ItemChecklist>,
    pub comments: Vec<Comentario>,
    pub activity: Vec<Atividade>,
    pub attachments: Vec<Anexo>,
    pub links: Vec<VinculoTicket>,
    pub notes: Vec<VinculoNota>,
    pub kanbans: Vec<VinculoNota>,
    pub logs: Vec<VinculoNota>,
    pub skills: Vec<SkillTicket>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub agent_model: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub agent_effort: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub jira: Option<LinkJira>,
    #[serde(default, skip_serializing_if = "eh_none_ou_falso")]
    pub archived: Option<bool>,
    /// Coluna em que o ticket estava ao ser arquivado (`arquivado_coluna`, AIE-94).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub archived_from: Option<String>,
    /// Instante do arquivamento em ISO-8601 UTC (`arquivado_em`, AIE-94).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub archived_at: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub created_at: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub updated_at: Option<String>,
}

/// Referência a um card dentro de uma coluna ou na seção de arquivados (`CardReference`).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Card {
    pub id: String,
    pub raw_text: String,
    pub title: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub key: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub description_lines: Option<Vec<String>>,
    pub is_ticket: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub note_path: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ticket_data: Option<Ticket>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub archived_from: Option<String>,
}

/// Coluna de um quadro Kanban (`ColumnData`).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Coluna {
    pub id: String,
    pub name: String,
    pub cards: Vec<Card>,
    #[serde(default, skip_serializing_if = "eh_none_ou_falso")]
    pub done: Option<bool>,
}

/// Dados estruturados de uma nota de quadro Kanban (`BoardData`).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Quadro {
    pub file_path: String,
    pub title: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub key: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub card_counter: Option<u64>,
    pub columns: Vec<Coluna>,
    pub archived: Vec<Card>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub settings_block: Option<Map<String, Value>>,
    pub frontmatter: Map<String, Value>,
    pub raw_content: String,
}
