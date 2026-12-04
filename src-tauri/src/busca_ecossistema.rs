//! Fila de aprovação de tools e desbloqueio do cofre de segredos durante a busca com IA (AIE-81).

use std::collections::HashMap;
use std::sync::{mpsc, Mutex, OnceLock};

use serde::Serialize;
use tauri::{AppHandle, Emitter, State};

use super::EstadoApp;

#[allow(dead_code)]
pub(crate) const EVENTO_TOOL_PENDENTE: &str = "busca-tool-pendente";
#[allow(dead_code)]
pub(crate) const EVENTO_DESBLOQUEIO: &str = "busca-desbloqueio-cofre";
pub(crate) const EVENTO_DESBLOQUEIO_FIM: &str = "busca-desbloqueio-fim";

#[derive(Debug, Clone, Serialize)]
pub(crate) struct PedidoToolBusca {
    pub id: String,
    pub id_conversa: String,
    pub tool: String,
    pub resumo: String,
    pub argumentos: String,
}

#[derive(Debug, Clone, Serialize)]
pub(crate) struct PedidoDesbloqueio {
    pub id: String,
    pub id_conversa: String,
    pub tool: String,
}

type FilaTool = HashMap<String, (PedidoToolBusca, mpsc::Sender<bool>)>;
type FilaDesbloqueio = HashMap<String, (PedidoDesbloqueio, mpsc::Sender<bool>)>;

fn pendentes() -> std::sync::MutexGuard<'static, FilaTool> {
    static FILA: OnceLock<Mutex<FilaTool>> = OnceLock::new();
    FILA.get_or_init(|| Mutex::new(HashMap::new()))
        .lock()
        .unwrap_or_else(|e| e.into_inner())
}

fn desbloqueios() -> std::sync::MutexGuard<'static, FilaDesbloqueio> {
    static FILA: OnceLock<Mutex<FilaDesbloqueio>> = OnceLock::new();
    FILA.get_or_init(|| Mutex::new(HashMap::new()))
        .lock()
        .unwrap_or_else(|e| e.into_inner())
}

#[tauri::command]
pub(crate) async fn busca_tool_pendentes(
    id_conversa: String,
) -> Result<Vec<PedidoToolBusca>, String> {
    Ok(pendentes()
        .values()
        .filter(|(p, _)| p.id_conversa == id_conversa)
        .map(|(p, _)| p.clone())
        .collect())
}

#[tauri::command]
pub(crate) async fn busca_desbloqueio_pendentes(
    id_conversa: String,
) -> Result<Vec<PedidoDesbloqueio>, String> {
    Ok(desbloqueios()
        .values()
        .filter(|(p, _)| p.id_conversa == id_conversa)
        .map(|(p, _)| p.clone())
        .collect())
}

#[tauri::command]
pub(crate) async fn busca_desbloqueio_senha(
    app: AppHandle,
    estado: State<'_, EstadoApp>,
    id: String,
    senha: String,
) -> Result<(), String> {
    let ok = {
        let mut servico = estado.servico.lock().await;
        servico.destravar_segredos(&senha).await.is_ok()
    };
    if !ok {
        return Err("Senha incorreta.".to_string());
    }
    if let Some((_, enviar)) = desbloqueios().remove(&id) {
        let _ = enviar.send(true);
    }
    let _ = app.emit(EVENTO_DESBLOQUEIO_FIM, &id);
    Ok(())
}

#[tauri::command]
pub(crate) async fn busca_desbloqueio_cancelar(id: String) -> Result<(), String> {
    if let Some((_, enviar)) = desbloqueios().remove(&id) {
        let _ = enviar.send(false);
    }
    Ok(())
}

#[tauri::command]
pub(crate) async fn busca_tool_decidir(id: String, aprovado: bool) -> Result<(), String> {
    let (_, enviar) = pendentes()
        .remove(&id)
        .ok_or("Este pedido já foi decidido ou a busca foi parada.")?;
    let _ = enviar.send(aprovado);
    Ok(())
}
