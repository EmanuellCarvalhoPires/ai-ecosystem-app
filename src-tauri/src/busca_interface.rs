//! Primitiva de slot de interface (`interface-ia`) da casca para módulos opcionais (ADR 0024/0028).

use std::collections::BTreeMap;

use ai_ecosystem_core::modulos_opcionais;
use ai_ecosystem_core::pastas::pasta_dados;
use serde_json::{json, Value};
use tauri::{AppHandle, Emitter, State};

use super::notas::{em_segundo_plano, pasta_do_cofre};
use super::EstadoApp;

/// Evento que a casca ouve para mostrar a ação na tela.
pub(crate) const EVENTO_INTERFACE: &str = "interface-ia";

/// Botão "Mostrar de novo" do passo no chat: delega a validação ao módulo `busca-ia-local`
/// e emite o evento `interface-ia` na casca quando aprovado.
#[tauri::command]
pub(crate) async fn busca_interface_mostrar(
    app: AppHandle,
    estado: State<'_, EstadoApp>,
    tool: String,
    args: Value,
) -> Result<String, String> {
    let cofre = pasta_do_cofre(&estado).await?;
    let dados = pasta_dados();
    let resposta = em_segundo_plano(move || {
        modulos_opcionais::executar_ui_comando(
            &dados,
            &cofre,
            "busca-ia-local",
            "busca_interface_mostrar",
            json!({ "tool": tool, "args": args }),
            &BTreeMap::new(),
        )
        .map_err(|e| e.to_string())
    })
    .await?;
    if let Some(payload) = resposta.get("evento") {
        app.emit(EVENTO_INTERFACE, payload.clone())
            .map_err(|e| format!("Não consegui falar com a tela do app: {e}"))?;
    }
    Ok(resposta
        .get("mensagem")
        .and_then(Value::as_str)
        .unwrap_or("Ação exibida na tela.")
        .to_string())
}
