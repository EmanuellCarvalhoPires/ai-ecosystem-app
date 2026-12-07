//! Comandos de aparência do aplicativo: temas visuais, variáveis CSS e trechos personalizados.

use std::path::Path;

use ai_ecosystem_core::aparencia;
use ai_ecosystem_core::pastas;
use tauri::{AppHandle, Emitter};

use crate::{texto, EVENTO_APARENCIA};

/// Lê a aparência gravada e monta o CSS do tema e dos trechos ativos.
#[tauri::command]
pub async fn aparencia_atual() -> Result<aparencia::AparenciaAtiva, String> {
    tokio::task::spawn_blocking(move || {
        let pasta = pastas::pasta_dados();
        aparencia::aparencia_ativa(&pasta).map_err(texto)
    })
    .await
    .map_err(texto)?
}

/// Lista os temas disponíveis (padrão, incluídos e instalados).
#[tauri::command]
pub async fn listar_temas() -> Result<aparencia::ListaTemas, String> {
    tokio::task::spawn_blocking(move || {
        let pasta = pastas::pasta_dados();
        aparencia::listar_temas(&pasta).map_err(texto)
    })
    .await
    .map_err(texto)?
}

/// Grava a aparência escolhida e avisa a interface.
#[tauri::command]
pub async fn definir_aparencia(
    app: AppHandle,
    aparencia: aparencia::Aparencia,
) -> Result<aparencia::AparenciaAtiva, String> {
    let ativa = tokio::task::spawn_blocking(move || {
        let pasta = pastas::pasta_dados();
        aparencia::gravar_aparencia(&pasta, &aparencia).map_err(texto)?;
        aparencia::aparencia_ativa(&pasta).map_err(texto)
    })
    .await
    .map_err(texto)??;
    let _ = app.emit(EVENTO_APARENCIA, ativa.clone());
    Ok(ativa)
}

/// Instala um tema a partir de uma pasta.
#[tauri::command]
pub async fn instalar_tema(pasta: String) -> Result<aparencia::TemaListado, String> {
    tokio::task::spawn_blocking(move || {
        let pasta_dados = pastas::pasta_dados();
        aparencia::instalar_tema_de_pasta(&pasta_dados, Path::new(&pasta)).map_err(texto)
    })
    .await
    .map_err(texto)?
}

/// Remove um tema instalado e avisa a interface.
#[tauri::command]
pub async fn remover_tema(app: AppHandle, id: String) -> Result<aparencia::AparenciaAtiva, String> {
    let ativa = tokio::task::spawn_blocking(move || {
        let pasta = pastas::pasta_dados();
        aparencia::remover_tema(&pasta, &id).map_err(texto)?;
        aparencia::aparencia_ativa(&pasta).map_err(texto)
    })
    .await
    .map_err(texto)??;
    let _ = app.emit(EVENTO_APARENCIA, ativa.clone());
    Ok(ativa)
}

/// Devolve as variáveis CSS de um tema.
#[tauri::command]
pub async fn variaveis_tema(id: String) -> Result<aparencia::VariaveisTema, String> {
    tokio::task::spawn_blocking(move || {
        let pasta = pastas::pasta_dados();
        aparencia::variaveis_do_tema(&pasta, &id).map_err(texto)
    })
    .await
    .map_err(texto)?
}

/// Salva um tema criado no editor visual.
#[tauri::command]
pub async fn salvar_tema(
    tema: aparencia::NovoTema,
    sobrescrever: bool,
) -> Result<aparencia::TemaListado, String> {
    tokio::task::spawn_blocking(move || {
        let pasta = pastas::pasta_dados();
        aparencia::salvar_tema(&pasta, &tema, sobrescrever).map_err(texto)
    })
    .await
    .map_err(texto)?
}

/// Exporta um tema para um destino e devolve o caminho criado.
#[tauri::command]
pub async fn exportar_tema(id: String, destino: String) -> Result<String, String> {
    tokio::task::spawn_blocking(move || {
        let pasta = pastas::pasta_dados();
        aparencia::exportar_tema(&pasta, &id, Path::new(&destino))
            .map(|caminho| caminho.display().to_string())
            .map_err(texto)
    })
    .await
    .map_err(texto)?
}

/// Lista os trechos CSS da pasta de trechos.
#[tauri::command]
pub async fn listar_trechos() -> Result<Vec<aparencia::Trecho>, String> {
    tokio::task::spawn_blocking(move || {
        let pasta = pastas::pasta_dados();
        aparencia::listar_trechos(&pasta).map_err(texto)
    })
    .await
    .map_err(texto)?
}

/// Abre a pasta de trechos CSS no Explorer, criando-a se preciso.
#[tauri::command]
pub async fn abrir_pasta_trechos() -> Result<(), String> {
    tokio::task::spawn_blocking(move || {
        let pasta = pastas::pasta_dados();
        let trechos = aparencia::pasta_trechos(&pasta);
        pastas::garantir_pasta(&trechos).map_err(texto)?;
        std::process::Command::new("explorer.exe")
            .arg(&trechos)
            .spawn()
            .map(|_| ())
            .map_err(texto)
    })
    .await
    .map_err(texto)?
}
