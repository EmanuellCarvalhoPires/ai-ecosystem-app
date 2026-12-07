//! Comandos do Inspector: registro de chamadas, métricas de uso, regras de política e aprovações.

use std::path::PathBuf;

use ai_ecosystem_core::politicas::{NovaRegra, Regra};
use ai_ecosystem_core::porteiro::{AprovacaoDecidida, PedidoAprovacao};
use ai_ecosystem_core::uso::{self, ChamadaRegistrada, FiltroChamadas, ResumoUso, UsoTool};
use ai_ecosystem_core::ErroNucleo;
use tauri::State;

use crate::{texto, EstadoApp};

/// Caminho do banco de uso, exigindo o serviço destravado. Solta o lock ao sair.
async fn caminho_banco_destravado(estado: &EstadoApp) -> Result<PathBuf, String> {
    let servico = estado.servico.lock().await;
    if !servico.esta_destravado() {
        return Err(texto(ErroNucleo::Travado));
    }
    Ok(servico.caminho_banco())
}

#[tauri::command]
pub async fn listar_chamadas(
    estado: State<'_, EstadoApp>,
    filtro: FiltroChamadas,
) -> Result<Vec<ChamadaRegistrada>, String> {
    let caminho = caminho_banco_destravado(&estado).await?;
    tokio::task::spawn_blocking(move || uso::consultar(&caminho, &filtro))
        .await
        .map_err(texto)?
        .map_err(texto)
}

#[tauri::command]
pub async fn resumo_uso(estado: State<'_, EstadoApp>) -> Result<ResumoUso, String> {
    let caminho = caminho_banco_destravado(&estado).await?;
    tokio::task::spawn_blocking(move || uso::resumir(&caminho))
        .await
        .map_err(texto)?
        .map_err(texto)
}

/// Apaga o histórico de chamadas do Inspector. Devolve quantas.
#[tauri::command]
pub async fn limpar_historico_chamadas(estado: State<'_, EstadoApp>) -> Result<usize, String> {
    let caminho = caminho_banco_destravado(&estado).await?;
    tokio::task::spawn_blocking(move || uso::limpar_historico_em(&caminho))
        .await
        .map_err(texto)?
        .map_err(texto)
}

#[tauri::command]
pub async fn uso_por_tool(estado: State<'_, EstadoApp>, dias: u32) -> Result<Vec<UsoTool>, String> {
    let dias = dias.clamp(1, 365);
    let caminho = caminho_banco_destravado(&estado).await?;
    tokio::task::spawn_blocking(move || uso::uso_por_tool_em(&caminho, dias))
        .await
        .map_err(texto)?
        .map_err(texto)
}

#[tauri::command]
pub async fn listar_regras(estado: State<'_, EstadoApp>) -> Result<Vec<Regra>, String> {
    let servico = estado.servico.lock().await;
    Ok(servico.porteiro().map_err(texto)?.regras())
}

#[tauri::command]
pub async fn adicionar_regra(
    estado: State<'_, EstadoApp>,
    regra: NovaRegra,
) -> Result<Vec<Regra>, String> {
    let servico = estado.servico.lock().await;
    servico
        .porteiro()
        .map_err(texto)?
        .adicionar_regra(regra)
        .map_err(texto)
}

#[tauri::command]
pub async fn editar_regra(
    estado: State<'_, EstadoApp>,
    id: String,
    regra: NovaRegra,
) -> Result<Vec<Regra>, String> {
    let servico = estado.servico.lock().await;
    servico
        .porteiro()
        .map_err(texto)?
        .editar_regra(&id, regra)
        .map_err(texto)
}

#[tauri::command]
pub async fn remover_regra(estado: State<'_, EstadoApp>, id: String) -> Result<Vec<Regra>, String> {
    let servico = estado.servico.lock().await;
    servico
        .porteiro()
        .map_err(texto)?
        .remover_regra(&id)
        .map_err(texto)
}

#[tauri::command]
pub async fn aprovacoes_pendentes(
    estado: State<'_, EstadoApp>,
) -> Result<Vec<PedidoAprovacao>, String> {
    let aprovacoes = estado.servico.lock().await.aprovacoes();
    Ok(aprovacoes.pendentes())
}

#[tauri::command]
pub async fn aprovacoes_decididas(
    estado: State<'_, EstadoApp>,
) -> Result<Vec<AprovacaoDecidida>, String> {
    let aprovacoes = estado.servico.lock().await.aprovacoes();
    Ok(aprovacoes.decididas_hoje())
}

#[tauri::command]
pub async fn decidir_aprovacao(
    estado: State<'_, EstadoApp>,
    id: String,
    aprovado: bool,
) -> Result<bool, String> {
    let aprovacoes = estado.servico.lock().await.aprovacoes();
    Ok(aprovacoes.decidir(&id, aprovado))
}
