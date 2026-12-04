//! Comandos da tela Templates: ponte fina via `ui/comando` para o módulo opcional `moldes`.

use std::collections::BTreeMap;

use ai_ecosystem_core::modulos_opcionais;
use ai_ecosystem_core::pastas::pasta_dados;
use serde_json::{json, Value};
use tauri::State;

use super::notas::{em_segundo_plano, pasta_do_cofre};
use super::EstadoApp;

const ID_MODULO: &str = "moldes";

async fn chamar_moldes(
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

/// Lista os moldes do cofre e os problemas do carregamento.
#[tauri::command]
pub async fn moldes_listar(estado: State<'_, EstadoApp>) -> Result<Value, String> {
    chamar_moldes(&estado, "moldes_listar", json!({})).await
}

/// Schema (campos, exemplo e notas) de um molde.
#[tauri::command]
pub async fn molde_schema(estado: State<'_, EstadoApp>, id: String) -> Result<Value, String> {
    chamar_moldes(&estado, "molde_schema", json!({ "id": id })).await
}

/// Prévia da nota: Markdown, caminho de destino e avisos, sem gravar nada.
#[tauri::command]
pub async fn molde_previa(
    estado: State<'_, EstadoApp>,
    id: String,
    dados: Value,
) -> Result<Value, String> {
    chamar_moldes(&estado, "molde_previa", json!({ "id": id, "dados": dados })).await
}

/// Cria a nota pelo molde (com a regra de colisão do molde).
#[tauri::command]
pub async fn molde_criar_nota(
    estado: State<'_, EstadoApp>,
    id: String,
    dados: Value,
) -> Result<Value, String> {
    chamar_moldes(
        &estado,
        "molde_criar_nota",
        json!({ "id": id, "dados": dados }),
    )
    .await
}
