//! Catálogo de módulos opcionais: consulta explícita, pacote local, desinstalação e seam único `modulo_ui_comando`.

use std::path::PathBuf;
use std::sync::Arc;
use std::time::Duration;

use crate::{texto, EstadoApp};
use ai_ecosystem_core::config::Config;
use ai_ecosystem_core::modulos_opcionais::{
    self, CatalogoRemoto, ModuloInstalado, OpcoesChamada, TIMEOUT_CHAMADA_PADRAO,
};
use ai_ecosystem_core::pastas;
use serde::Serialize;
use serde_json::json;
use tauri::{AppHandle, Emitter, State};

/// Evento emitido sempre que um módulo opcional é instalado, atualizado ou desinstalado.
pub(crate) const EVENTO_MODULOS_MUDARAM: &str = "modulos-mudaram";

#[derive(Debug, Serialize)]
pub(crate) struct ItemCatalogo {
    id: String,
    nome: String,
    descricao: String,
    versao: String,
    tem_tools_ia: bool,
    url_zip: String,
    tamanho_bytes: u64,
    sha256: String,
}

fn pasta_dados() -> PathBuf {
    pastas::pasta_dados()
}

fn cofre_se_houver() -> Option<PathBuf> {
    Config::carregar(&pasta_dados())
        .ok()
        .flatten()
        .map(|c| c.pasta_cofre)
}

#[tauri::command]
pub(crate) fn modulos_listar(estado: State<'_, EstadoApp>) -> Result<Vec<ModuloInstalado>, String> {
    estado.host_modulos.listar().map_err(texto)
}

#[tauri::command]
pub(crate) async fn modulos_instalar_zip(
    app: AppHandle,
    estado: State<'_, EstadoApp>,
    caminho: String,
    sha256: Option<String>,
    tamanho: Option<u64>,
) -> Result<ModuloInstalado, String> {
    let host = estado.host_modulos.clone();
    let instalado = tokio::task::spawn_blocking(move || {
        host.instalar_zip(std::path::Path::new(&caminho), sha256.as_deref(), tamanho)
            .map_err(texto)
    })
    .await
    .map_err(texto)??;
    let _ = app.emit(EVENTO_MODULOS_MUDARAM, &instalado);
    Ok(instalado)
}

#[tauri::command]
pub(crate) async fn modulos_desinstalar(
    app: AppHandle,
    estado: State<'_, EstadoApp>,
    id: String,
) -> Result<(), String> {
    let host = estado.host_modulos.clone();
    let id_evento = id.clone();
    tokio::task::spawn_blocking(move || host.desinstalar(&id).map_err(texto))
        .await
        .map_err(texto)??;
    let _ = app.emit(
        EVENTO_MODULOS_MUDARAM,
        json!({ "id": id_evento, "removido": true }),
    );
    Ok(())
}

#[tauri::command]
pub(crate) fn modulo_ativos_ui(
    estado: State<'_, EstadoApp>,
    id: String,
) -> Result<modulos_opcionais::AtivosUiModulo, String> {
    estado.host_modulos.ler_ativos_ui(&id).map_err(texto)
}

#[tauri::command]
pub(crate) async fn modulo_ui_comando(
    app: AppHandle,
    estado: State<'_, EstadoApp>,
    id: String,
    comando: String,
    argumentos: serde_json::Value,
    timeout_ms: Option<u64>,
) -> Result<serde_json::Value, String> {
    let host = estado.host_modulos.clone();
    let timeout = match timeout_ms {
        Some(0) => None,
        Some(ms) => Some(Duration::from_millis(ms)),
        None => Some(TIMEOUT_CHAMADA_PADRAO),
    };
    let app_notif = app.clone();
    let opcoes = OpcoesChamada {
        timeout,
        cancelar: None,
        ao_notificar: Some(Arc::new(move |metodo, params| {
            let _ = app_notif.emit(metodo, params);
        })),
    };
    tokio::task::spawn_blocking(move || {
        host.executar_ui_comando(&id, &comando, argumentos, &opcoes)
            .map_err(texto)
    })
    .await
    .map_err(texto)?
}

/// Baixa o catálogo só quando a pessoa pede. Não instala nada.
#[tauri::command]
pub(crate) async fn modulos_consultar_catalogo(url: String) -> Result<Vec<ItemCatalogo>, String> {
    if !url.starts_with("https://") {
        return Err("O catálogo só é baixado por https, e só quando você pede.".into());
    }
    let cliente = reqwest::Client::builder()
        .timeout(std::time::Duration::from_secs(20))
        .build()
        .map_err(|erro| erro.to_string())?;
    let catalogo: CatalogoRemoto = cliente
        .get(&url)
        .send()
        .await
        .map_err(|erro| format!("Não consegui baixar o catálogo: {erro}"))?
        .error_for_status()
        .map_err(|erro| format!("O catálogo respondeu com erro: {erro}"))?
        .json()
        .await
        .map_err(|erro| format!("O catálogo não está no formato esperado: {erro}"))?;
    Ok(catalogo
        .modulos
        .into_iter()
        .map(|item| ItemCatalogo {
            id: item.id,
            nome: item.nome,
            descricao: item.descricao,
            versao: item.versao,
            tem_tools_ia: item.tem_tools_ia,
            url_zip: item.url_zip,
            tamanho_bytes: item.tamanho_bytes,
            sha256: item.sha256,
        })
        .collect())
}

/// Baixa o zip anunciado e só instala se o tamanho e o SHA-256 baterem.
#[tauri::command]
pub(crate) async fn modulos_instalar_url(
    app: AppHandle,
    estado: State<'_, EstadoApp>,
    url: String,
    sha256: String,
    tamanho: u64,
) -> Result<ModuloInstalado, String> {
    if !url.starts_with("https://") {
        return Err("O pacote só é baixado por https.".into());
    }
    if tamanho > 512 * 1024 * 1024 {
        return Err("O pacote passa de 512 MB.".into());
    }
    let cliente = reqwest::Client::builder()
        .timeout(std::time::Duration::from_secs(120))
        .build()
        .map_err(|erro| erro.to_string())?;
    let bytes = cliente
        .get(&url)
        .send()
        .await
        .map_err(|erro| format!("Não consegui baixar o pacote: {erro}"))?
        .error_for_status()
        .map_err(|erro| format!("O pacote respondeu com erro: {erro}"))?
        .bytes()
        .await
        .map_err(|erro| format!("O download do pacote falhou: {erro}"))?;
    if bytes.len() as u64 != tamanho {
        return Err(format!(
            "O pacote tem {} bytes; o catálogo anunciou {tamanho}.",
            bytes.len()
        ));
    }
    let pasta = pasta_dados().join("modulos-download");
    std::fs::create_dir_all(&pasta).map_err(|erro| erro.to_string())?;
    let caminho = pasta.join("pacote.zip");
    std::fs::write(&caminho, &bytes).map_err(|erro| erro.to_string())?;
    let host = estado.host_modulos.clone();
    let _ = cofre_se_houver();
    let instalado = tokio::task::spawn_blocking(move || {
        host.instalar_zip(&caminho, Some(&sha256), Some(tamanho))
            .map_err(texto)
    })
    .await
    .map_err(texto)??;
    let _ = app.emit(EVENTO_MODULOS_MUDARAM, &instalado);
    Ok(instalado)
}
