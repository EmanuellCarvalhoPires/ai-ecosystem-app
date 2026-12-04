//! Tipos normalizados compartilhados pelos provedores GitHub e Bitbucket.

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum EstadoPr {
    Aberto,
    Mesclado,
    Fechado,
}

impl EstadoPr {
    pub fn as_str(&self) -> &'static str {
        match self {
            Self::Aberto => "aberto",
            Self::Mesclado => "mesclado",
            Self::Fechado => "fechado",
        }
    }

    pub fn estado_nota(&self) -> &'static str {
        match self {
            Self::Aberto => "open",
            Self::Mesclado => "merged",
            Self::Fechado => "declined",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EstrategiaMerge {
    Merge,
    Squash,
    FastForward,
}

impl EstrategiaMerge {
    pub fn as_str(&self) -> &'static str {
        match self {
            Self::Merge => "merge",
            Self::Squash => "squash",
            Self::FastForward => "fast_forward",
        }
    }
}

#[derive(Debug, Clone, Serialize)]
pub struct InfoPr {
    pub numero: u64,
    pub titulo: String,
    pub estado: EstadoPr,
    pub origem: String,
    pub destino: String,
    pub url: String,
    pub autor: String,
    pub criado_em: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub descricao: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub head_sha: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
pub struct InfoCommitPr {
    pub hash: String,
    pub mensagem: String,
    pub autor: String,
    pub data: String,
}

#[derive(Debug, Clone, Serialize)]
pub struct InfoComentario {
    pub id: String,
    pub autor: String,
    pub texto: String,
    pub criado_em: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub url: Option<String>,
}

#[derive(Debug, Clone)]
pub struct DetalhePr {
    pub pr: InfoPr,
    pub commits: Option<Vec<InfoCommitPr>>,
    pub diff: Option<String>,
    pub diff_truncado: Option<bool>,
    pub comentarios: Option<Vec<InfoComentario>>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum EstadoPipeline {
    Pendente,
    Executando,
    Sucesso,
    Falha,
    Parado,
}

impl EstadoPipeline {
    pub fn as_str(&self) -> &'static str {
        match self {
            Self::Pendente => "pendente",
            Self::Executando => "executando",
            Self::Sucesso => "sucesso",
            Self::Falha => "falha",
            Self::Parado => "parado",
        }
    }

    pub fn eh_final(&self) -> bool {
        matches!(self, Self::Sucesso | Self::Falha | Self::Parado)
    }
}

#[derive(Debug, Clone, Serialize)]
pub struct StepPipeline {
    pub nome: String,
    pub estado: EstadoPipeline,
}

#[derive(Debug, Clone, Serialize)]
pub struct InfoPipeline {
    pub id: String,
    pub estado: EstadoPipeline,
    pub branch: String,
    pub commit: String,
    pub url: String,
    pub criado_em: String,
    pub steps: Vec<StepPipeline>,
}

#[derive(Debug, Clone)]
pub struct ResultadoMergePr {
    pub numero: u64,
    pub mesclado: bool,
    pub estado: EstadoPr,
    pub commit: Option<String>,
    pub url: Option<String>,
}

#[derive(Debug, Clone)]
pub struct ListaPaginada<T> {
    pub itens: Vec<T>,
    pub truncado: bool,
}

#[derive(Debug, Clone)]
pub struct AtivoRelease {
    pub nome: String,
    pub conteudo: String,
    pub content_type: String,
}

#[derive(Debug, Clone)]
pub struct InfoRelease {
    pub id: String,
    pub tag: String,
    pub titulo: String,
    pub url: String,
    pub rascunho: bool,
    pub prerelease: bool,
    pub ativos: Vec<String>,
}

#[derive(Debug, Clone)]
pub struct RepoCriado {
    pub provedor: String,
    pub dono: String,
    pub slug: String,
    pub privado: bool,
    pub url: String,
    pub clone_url: String,
    pub branch_padrao: String,
}

/// URLs base configuráveis dos provedores (padrão produção; testes apontam para servidor local).
#[derive(Debug, Clone)]
pub struct UrlsProvedores {
    pub github_api: String,
    pub github_uploads: String,
    pub bitbucket_api: String,
    pub bitbucket_web: String,
}

impl Default for UrlsProvedores {
    fn default() -> Self {
        Self {
            github_api: "https://api.github.com".to_string(),
            github_uploads: "https://uploads.github.com".to_string(),
            bitbucket_api: "https://api.bitbucket.org/2.0/repositories".to_string(),
            bitbucket_web: "https://bitbucket.org".to_string(),
        }
    }
}
