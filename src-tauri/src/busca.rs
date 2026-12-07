//! Primitivas de núcleo ligadas à Busca com IA (gestão de tokens Claude Code no cofre de
//! segredos e abertura/caminhos de arquivos locais). Os comandos de UI do módulo `busca-ia-local`
//! passam pelo seam único `modulo_ui_comando` (ADR 0030).

use std::path::PathBuf;

use ai_ecosystem_core::modulos_opcionais::OpcoesChamada;
use ai_ecosystem_core::pastas::pasta_dados;
use ai_ecosystem_core::protecao::eh_sensivel;
use serde_json::{json, Value};
use tauri::{AppHandle, State};

use super::notas::em_segundo_plano;
use super::EstadoApp;

const ID_MODULO: &str = "busca-ia-local";

/// Chamado na inicialização do app quando `busca-ia-local` está instalado.
pub(crate) fn iniciar(_app: AppHandle) {}

async fn chamar_busca_host(
    estado: &EstadoApp,
    comando: &'static str,
    argumentos: Value,
) -> Result<Value, String> {
    let host = estado.host_modulos.clone();
    em_segundo_plano(move || {
        host.executar_ui_comando(ID_MODULO, comando, argumentos, &OpcoesChamada::default())
            .map_err(|e| e.to_string())
    })
    .await
}

#[tauri::command]
pub(crate) async fn busca_chave_claude_adicionar(
    estado: State<'_, EstadoApp>,
    apelido: String,
    token: String,
) -> Result<Value, String> {
    // Segredos ficam sempre no Core (fronteira de segurança ADR 0028).
    let servico = estado
        .alcas
        .segredos
        .servico()
        .ok_or("Destrave o cofre de segredos antes de salvar uma chave do Claude Code.")?;
    let limpo: String = apelido
        .trim()
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() {
                c.to_ascii_uppercase()
            } else {
                '_'
            }
        })
        .collect();
    if limpo.is_empty() {
        return Err("Informe um apelido para a chave.".to_string());
    }
    let nome = format!("CLAUDE_CODE_TOKEN_{limpo}");
    servico
        .criar_segredo(ai_ecosystem_vault::modelo::NovoSegredo {
            nome: nome.clone(),
            tipo: ai_ecosystem_vault::modelo::TipoSegredo::Bearer,
            usuario: None,
            valor: ai_ecosystem_vault::modelo::ValorSecreto::novo(token),
            descricao: format!("Chave Claude Code ({})", apelido.trim()),
            hosts_permitidos: Vec::new(),
            qualquer_host: false,
            acesso_total: false,
            http_localhost: false,
            posicao_url: false,
            posicao_corpo: false,
            aprovacao: ai_ecosystem_vault::modelo::Aprovacao::Never,
        })
        .map_err(|e| e.to_string())?;
    chamar_busca_host(
        &estado,
        "busca_chave_claude_ativar",
        json!({ "nome": nome }),
    )
    .await
}

#[tauri::command]
pub(crate) async fn busca_chave_claude_remover(
    estado: State<'_, EstadoApp>,
    nome: String,
) -> Result<Value, String> {
    if !nome.starts_with("CLAUDE_CODE_TOKEN_") {
        return Err("Esta não é uma chave do Claude Code.".to_string());
    }
    let servico = estado
        .alcas
        .segredos
        .servico()
        .ok_or("Destrave o cofre de segredos antes de remover a chave.")?;
    servico.remover_segredo(&nome).map_err(|e| e.to_string())?;
    chamar_busca_host(&estado, "busca_estado", json!({})).await
}

#[tauri::command]
pub(crate) async fn busca_chave_claude_ativar(
    estado: State<'_, EstadoApp>,
    nome: Option<String>,
) -> Result<Value, String> {
    if let Some(n) = &nome {
        if !n.starts_with("CLAUDE_CODE_TOKEN_") {
            return Err("Esta não é uma chave do Claude Code.".to_string());
        }
    }
    chamar_busca_host(
        &estado,
        "busca_chave_claude_ativar",
        json!({ "nome": nome }),
    )
    .await
}

#[tauri::command]
pub(crate) async fn busca_abrir_arquivo(caminho: String) -> Result<(), String> {
    let p = PathBuf::from(&caminho);
    if !p.is_absolute() || !p.exists() {
        return Err(format!("{caminho} não foi encontrado."));
    }
    if eh_sensivel(&p) {
        return Err("Arquivos de credenciais não são abertos pela busca.".to_string());
    }
    super::arquivos::abrir_no_explorer_caminho(&p)
}

#[tauri::command]
pub(crate) async fn ia_local_log_caminho(id: String) -> Result<String, String> {
    if id.is_empty() || id.contains('/') || id.contains('\\') || id.contains("..") {
        return Err("Identificador de log inválido.".to_string());
    }
    Ok(pasta_dados()
        .join("busca")
        .join("logs")
        .join(format!("{id}.jsonl"))
        .display()
        .to_string())
}
