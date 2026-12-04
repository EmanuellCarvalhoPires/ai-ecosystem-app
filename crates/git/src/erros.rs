//! Erros, códigos do contrato e construtores de resposta MCP do módulo Git.

use serde_json::{json, Map, Value};
use thiserror::Error;

/// Erros produzidos pelas camadas do crate `git`.
#[derive(Debug, Error)]
pub enum ErroGit {
    #[error("{0}")]
    ArgumentoInvalido(String),
    #[error("{0}")]
    RepoNaoPermitido(String),
    #[error("{0}")]
    GitAusente(String),
    #[error("{mensagem}")]
    GitFalhou {
        mensagem: String,
        dica: Option<Value>,
        codigo_saida: Option<i32>,
    },
    #[error("{0}")]
    TempoLimite(String),
    #[error("{0}")]
    Cancelado(String),
    #[error("{mensagem}")]
    Remoto {
        codigo: String,
        mensagem: String,
        status: Option<u16>,
        dica: Option<Value>,
    },
}

impl ErroGit {
    pub fn argumento(msg: impl Into<String>) -> Self {
        Self::ArgumentoInvalido(msg.into())
    }

    pub fn repo(msg: impl Into<String>) -> Self {
        Self::RepoNaoPermitido(msg.into())
    }

    pub fn git_falhou(msg: impl Into<String>) -> Self {
        Self::GitFalhou {
            mensagem: msg.into(),
            dica: None,
            codigo_saida: None,
        }
    }

    pub fn git_falhou_com_dica(msg: impl Into<String>, dica: impl Into<String>) -> Self {
        Self::GitFalhou {
            mensagem: msg.into(),
            dica: Some(Value::String(dica.into())),
            codigo_saida: None,
        }
    }

    pub fn remoto(
        codigo: impl Into<String>,
        mensagem: impl Into<String>,
        status: Option<u16>,
        dica: Option<Value>,
    ) -> Self {
        Self::Remoto {
            codigo: codigo.into(),
            mensagem: mensagem.into(),
            status,
            dica,
        }
    }

    pub fn codigo(&self) -> String {
        match self {
            Self::ArgumentoInvalido(_) => "argumento_invalido".to_string(),
            Self::RepoNaoPermitido(_) => "repo_nao_permitido".to_string(),
            Self::GitAusente(_)
            | Self::GitFalhou { .. }
            | Self::TempoLimite(_)
            | Self::Cancelado(_) => "git_falhou".to_string(),
            Self::Remoto { codigo, .. } => codigo.clone(),
        }
    }
}

pub type ResultadoGit<T> = Result<T, ErroGit>;

/// Código de erro HTTP de provedor no formato do contrato (`provedor_http_<status>`).
pub fn codigo_http(status: u16) -> String {
    format!("provedor_http_{status}")
}

/// Resposta MCP de sucesso no formato do contrato do `ai-git-tools`.
pub fn ok(texto: impl Into<String>, mut dados: Map<String, Value>) -> Value {
    let texto = texto.into();
    let mut estruturado = Map::new();
    estruturado.insert("ok".to_string(), Value::Bool(true));
    estruturado.append(&mut dados);
    json!({
        "content": [{ "type": "text", "text": texto }],
        "structuredContent": Value::Object(estruturado),
    })
}

/// Resposta MCP de sucesso com `nota` e/ou `avisos` opcionais.
pub fn ok_com_extras(
    texto: impl Into<String>,
    mut dados: Map<String, Value>,
    nota: Option<&str>,
    avisos: &[String],
) -> Value {
    if let Some(n) = nota {
        dados.insert("nota".to_string(), Value::String(n.to_string()));
    }
    if !avisos.is_empty() {
        dados.insert("avisos".to_string(), json!(avisos));
    }
    ok(texto, dados)
}

/// Resposta MCP de falha no formato do contrato (`isError: true`, `ok: false`, `codigo`, `mensagem`, `dica?`).
pub fn falha(codigo: &str, mensagem: impl Into<String>, dica: Option<Value>) -> Value {
    let mensagem = mensagem.into();
    let mut estruturado = Map::new();
    estruturado.insert("ok".to_string(), Value::Bool(false));
    estruturado.insert("codigo".to_string(), Value::String(codigo.to_string()));
    estruturado.insert("mensagem".to_string(), Value::String(mensagem.clone()));
    if let Some(d) = dica {
        estruturado.insert("dica".to_string(), d);
    }
    json!({
        "isError": true,
        "content": [{ "type": "text", "text": mensagem }],
        "structuredContent": Value::Object(estruturado),
    })
}

/// Falha com campos extras no topo de `structuredContent` (ex.: `conflitos`, `arquivos_sensiveis`).
pub fn falha_com_dados(
    codigo: &str,
    mensagem: impl Into<String>,
    dica: Option<Value>,
    mut extras: Map<String, Value>,
) -> Value {
    let mensagem = mensagem.into();
    let mut estruturado = Map::new();
    estruturado.insert("ok".to_string(), Value::Bool(false));
    estruturado.insert("codigo".to_string(), Value::String(codigo.to_string()));
    estruturado.insert("mensagem".to_string(), Value::String(mensagem.clone()));
    if let Some(d) = dica {
        estruturado.insert("dica".to_string(), d);
    }
    estruturado.append(&mut extras);
    json!({
        "isError": true,
        "content": [{ "type": "text", "text": mensagem }],
        "structuredContent": Value::Object(estruturado),
    })
}

/// Converte um [`ErroGit`] na resposta MCP de falha, aplicando `redigir` à mensagem.
pub fn de_erro(erro: &ErroGit, redigir: &dyn Fn(&str) -> String) -> Value {
    match erro {
        ErroGit::ArgumentoInvalido(msg) => falha("argumento_invalido", redigir(msg), None),
        ErroGit::RepoNaoPermitido(msg) => falha("repo_nao_permitido", redigir(msg), None),
        ErroGit::GitAusente(msg) => falha(
            "git_falhou",
            redigir(msg),
            Some(Value::String(
                "O aplicativo tenta baixar o Git sozinho; se isso falhar, instale o Git para Windows em https://git-scm.com/download/win e reinicie o aplicativo."
                    .to_string(),
            )),
        ),
        ErroGit::GitFalhou { mensagem, dica, .. } => {
            falha("git_falhou", redigir(mensagem), dica.clone())
        }
        ErroGit::TempoLimite(msg) => falha("git_falhou", redigir(msg), None),
        ErroGit::Cancelado(msg) => falha("git_falhou", redigir(msg), None),
        ErroGit::Remoto {
            codigo,
            mensagem,
            dica,
            ..
        } => falha(codigo, redigir(mensagem), dica.clone()),
    }
}
