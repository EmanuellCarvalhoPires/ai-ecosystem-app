//! Ponte fina para o módulo opcional `busca-ia-local` via `ui/comando` (ADR 0028 / LANC-7).
//!
//! Nenhum código do crate `ai-ecosystem-busca` é linkado ao Core: todos os comandos da interface
//! são roteados para o processo filho instalado em `<pasta_dados>/modulos/busca-ia-local/`.

use std::collections::BTreeMap;
use std::path::PathBuf;

use ai_ecosystem_core::credenciais::eh_sensivel;
use ai_ecosystem_core::modulos_opcionais;
use ai_ecosystem_core::pastas::pasta_dados;
use serde_json::{json, Value};
use tauri::{AppHandle, State};

use super::notas::{em_segundo_plano, pasta_do_cofre};
use super::EstadoApp;

const ID_MODULO: &str = "busca-ia-local";

/// Chamado na inicialização do app quando `busca-ia-local` está instalado.
pub(crate) fn iniciar(_app: AppHandle) {}

async fn chamar_busca(
    estado: &EstadoApp,
    comando: &'static str,
    argumentos: Value,
) -> Result<Value, String> {
    let cofre = pasta_do_cofre(estado).await?;
    let dados = pasta_dados();
    em_segundo_plano(move || {
        modulos_opcionais::executar_ui_comando(
            &dados,
            &cofre,
            ID_MODULO,
            comando,
            argumentos,
            &BTreeMap::new(),
        )
        .map_err(|e| e.to_string())
    })
    .await
}

async fn chamar_busca_sem_estado(
    comando: &'static str,
    argumentos: Value,
) -> Result<Value, String> {
    let dados = pasta_dados();
    let cofre = ai_ecosystem_core::config::Config::carregar(&dados)
        .ok()
        .flatten()
        .map(|c| c.pasta_cofre)
        .unwrap_or_else(|| dados.clone());
    em_segundo_plano(move || {
        modulos_opcionais::executar_ui_comando(
            &dados,
            &cofre,
            ID_MODULO,
            comando,
            argumentos,
            &BTreeMap::new(),
        )
        .map_err(|e| e.to_string())
    })
    .await
}

#[tauri::command]
pub(crate) async fn busca_estado(estado: State<'_, EstadoApp>) -> Result<Value, String> {
    chamar_busca(&estado, "busca_estado", json!({})).await
}

#[tauri::command]
pub(crate) async fn busca_instalar(_app: AppHandle, modelo_id: String) -> Result<(), String> {
    chamar_busca_sem_estado("busca_instalar", json!({ "modelo_id": modelo_id })).await?;
    Ok(())
}

#[tauri::command]
pub(crate) async fn busca_cancelar_instalacao() -> Result<(), String> {
    chamar_busca_sem_estado("busca_cancelar_instalacao", json!({})).await?;
    Ok(())
}

#[tauri::command]
pub(crate) async fn busca_remover_modelo(
    estado: State<'_, EstadoApp>,
    modelo_id: String,
) -> Result<Value, String> {
    chamar_busca(
        &estado,
        "busca_remover_modelo",
        json!({ "modelo_id": modelo_id }),
    )
    .await
}

#[tauri::command]
pub(crate) async fn busca_ativar_modelo(
    estado: State<'_, EstadoApp>,
    modelo_id: String,
) -> Result<Value, String> {
    chamar_busca(
        &estado,
        "busca_ativar_modelo",
        json!({ "modelo_id": modelo_id }),
    )
    .await
}

#[tauri::command]
pub(crate) async fn busca_motor_iniciar(estado: State<'_, EstadoApp>) -> Result<Value, String> {
    chamar_busca(&estado, "busca_motor_iniciar", json!({})).await
}

#[tauri::command]
pub(crate) async fn busca_motor_parar(estado: State<'_, EstadoApp>) -> Result<Value, String> {
    chamar_busca(&estado, "busca_motor_parar", json!({})).await
}

#[tauri::command]
pub(crate) async fn busca_perguntar(
    _app: AppHandle,
    estado: State<'_, EstadoApp>,
    pedido: Value,
) -> Result<Value, String> {
    chamar_busca(&estado, "busca_perguntar", json!({ "pedido": pedido })).await
}

#[tauri::command]
pub(crate) async fn busca_cancelar_pergunta(id_conversa: String) -> Result<(), String> {
    chamar_busca_sem_estado(
        "busca_cancelar_pergunta",
        json!({ "id_conversa": id_conversa }),
    )
    .await?;
    Ok(())
}

#[tauri::command]
pub(crate) async fn busca_acao_aprovar(
    estado: State<'_, EstadoApp>,
    id: String,
) -> Result<Value, String> {
    chamar_busca(&estado, "busca_acao_aprovar", json!({ "id": id })).await
}

#[tauri::command]
pub(crate) async fn busca_acao_recusar(id: String) -> Result<(), String> {
    chamar_busca_sem_estado("busca_acao_recusar", json!({ "id": id })).await?;
    Ok(())
}

#[tauri::command]
pub(crate) async fn busca_config_definir(
    estado: State<'_, EstadoApp>,
    alteracao: Value,
) -> Result<Value, String> {
    chamar_busca(
        &estado,
        "busca_config_definir",
        json!({ "alteracao": alteracao }),
    )
    .await
}

#[tauri::command]
pub(crate) async fn busca_raciocinio_medir(estado: State<'_, EstadoApp>) -> Result<Value, String> {
    chamar_busca(&estado, "busca_raciocinio_medir", json!({})).await
}

#[tauri::command]
pub(crate) async fn busca_indice_pc_iniciar(estado: State<'_, EstadoApp>) -> Result<Value, String> {
    chamar_busca(&estado, "busca_indice_pc_iniciar", json!({})).await
}

#[tauri::command]
pub(crate) async fn busca_indice_pc_pausar(estado: State<'_, EstadoApp>) -> Result<Value, String> {
    chamar_busca(&estado, "busca_indice_pc_pausar", json!({})).await
}

#[tauri::command]
pub(crate) async fn busca_indice_pc_retomar(estado: State<'_, EstadoApp>) -> Result<Value, String> {
    chamar_busca(&estado, "busca_indice_pc_retomar", json!({})).await
}

#[tauri::command]
pub(crate) async fn busca_indice_pc_limpar(estado: State<'_, EstadoApp>) -> Result<Value, String> {
    chamar_busca(&estado, "busca_indice_pc_limpar", json!({})).await
}

#[tauri::command]
pub(crate) async fn busca_chave_claude_adicionar(
    estado: State<'_, EstadoApp>,
    apelido: String,
    token: String,
) -> Result<Value, String> {
    // Segredos ficam sempre no Core (fronteira de segurança ADR 0028).
    let servico = estado
        .alca_segredos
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
    chamar_busca(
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
        .alca_segredos
        .servico()
        .ok_or("Destrave o cofre de segredos antes de remover a chave.")?;
    servico.remover_segredo(&nome).map_err(|e| e.to_string())?;
    chamar_busca(&estado, "busca_estado", json!({})).await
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
    chamar_busca(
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
pub(crate) async fn ia_local_logs_listar() -> Result<Value, String> {
    chamar_busca_sem_estado("ia_local_logs_listar", json!({})).await
}

#[tauri::command]
pub(crate) async fn ia_local_log_ler(id: String) -> Result<Value, String> {
    chamar_busca_sem_estado("ia_local_log_ler", json!({ "id": id })).await
}

#[tauri::command]
pub(crate) async fn ia_local_log_bruto(id: String) -> Result<Value, String> {
    chamar_busca_sem_estado("ia_local_log_bruto", json!({ "id": id })).await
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

#[tauri::command]
pub(crate) async fn ia_local_log_apagar(id: String) -> Result<(), String> {
    chamar_busca_sem_estado("ia_local_log_apagar", json!({ "id": id })).await?;
    Ok(())
}

#[tauri::command]
pub(crate) async fn ia_local_log_regravar(
    estado: State<'_, EstadoApp>,
    id: String,
) -> Result<Value, String> {
    chamar_busca(&estado, "ia_local_log_regravar", json!({ "id": id })).await
}
