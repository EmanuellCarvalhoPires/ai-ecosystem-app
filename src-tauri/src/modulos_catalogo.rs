//! Catálogo de módulos opcionais: consulta explícita, pacote local e desinstalação.

use std::path::PathBuf;

use crate::texto;
use ai_ecosystem_core::config::Config;
use ai_ecosystem_core::modulos_opcionais::{self, CatalogoRemoto, ModuloInstalado};
use ai_ecosystem_core::pastas;
use serde::Serialize;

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
pub(crate) fn modulos_listar() -> Result<Vec<ModuloInstalado>, String> {
    modulos_opcionais::listar(&pasta_dados(), cofre_se_houver().as_deref()).map_err(texto)
}

#[tauri::command]
pub(crate) fn modulos_instalar_zip(
    caminho: String,
    sha256: Option<String>,
    tamanho: Option<u64>,
) -> Result<ModuloInstalado, String> {
    modulos_opcionais::instalar_zip(
        &pasta_dados(),
        cofre_se_houver().as_deref(),
        std::path::Path::new(&caminho),
        sha256.as_deref(),
        tamanho,
    )
    .map_err(texto)
}

#[tauri::command]
pub(crate) fn modulos_desinstalar(id: String) -> Result<(), String> {
    modulos_opcionais::desinstalar(&pasta_dados(), cofre_se_houver().as_deref(), &id).map_err(texto)
}

#[tauri::command]
pub(crate) fn modulo_ativos_ui(id: String) -> Result<modulos_opcionais::AtivosUiModulo, String> {
    modulos_opcionais::ler_ativos_ui(&pasta_dados(), &id).map_err(texto)
}

#[tauri::command]
pub(crate) fn modulo_ui_comando(
    id: String,
    comando: String,
    argumentos: serde_json::Value,
) -> Result<serde_json::Value, String> {
    let cofre =
        cofre_se_houver().ok_or_else(|| "O cofre ainda não está configurado.".to_string())?;
    let sem_segredos = std::collections::BTreeMap::new();
    modulos_opcionais::executar_ui_comando(
        &pasta_dados(),
        &cofre,
        &id,
        &comando,
        argumentos,
        &sem_segredos,
    )
    .map_err(texto)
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
    let cofre = cofre_se_houver();
    let dados = pasta_dados();
    tokio::task::spawn_blocking(move || {
        modulos_opcionais::instalar_zip(
            &dados,
            cofre.as_deref(),
            &caminho,
            Some(&sha256),
            Some(tamanho),
        )
        .map_err(texto)
    })
    .await
    .map_err(|erro| erro.to_string())?
}
