//! Comandos de consultas Dataview, Bases e arquivos de texto e binários do cofre (M13).

use std::io::ErrorKind;

use ai_ecosystem_consultas::{
    ctime_do_disco, executar_base, executar_consulta, OpcoesExecucao, ResultadoBase,
    ResultadoConsulta,
};
use ai_ecosystem_notas::arquivo_texto;
use ai_ecosystem_notas::caminho::{normalizar_relativo_arquivo, resolver_arquivo_no_cofre};
use ai_ecosystem_notas::nota::{FimDeLinha, NotaLida, ResultadoSalvar, VersaoNota};
use tauri::State;

use super::notas::{em_segundo_plano, pasta_do_cofre};
use super::{texto, EstadoApp};

/// Maior arquivo que `arquivo_ler_binario` entrega.
const LIMITE_BINARIO_BYTES: u64 = 50 * 1024 * 1024;

const ERRO_INDICE_CARREGANDO: &str =
    "O índice do cofre ainda está carregando. Tente de novo em alguns segundos.";
const ERRO_DESTRAVAR: &str = "Destrave o app para executar consultas.";

/// Executa uma consulta Dataview a partir da nota `origem`.
#[tauri::command]
pub(crate) async fn consulta_executar(
    estado: State<'_, EstadoApp>,
    consulta: String,
    origem: String,
) -> Result<ResultadoConsulta, String> {
    let alca = std::sync::Arc::clone(&estado.alcas.busca);
    if !alca.pronto() {
        return Err(ERRO_INDICE_CARREGANDO.to_string());
    }
    em_segundo_plano(move || {
        alca.ler(|indice| {
            let ctime = ctime_do_disco(indice.pasta_cofre());
            executar_consulta(
                &consulta,
                indice,
                &origem,
                &OpcoesExecucao { ctime_ms: &ctime },
            )
        })
        .ok_or_else(|| ERRO_DESTRAVAR.to_string())
    })
    .await
}

/// Executa uma base (.base) do cofre, mostrando a visão pedida (ou a primeira).
#[tauri::command]
pub(crate) async fn base_executar(
    estado: State<'_, EstadoApp>,
    caminho: String,
    visao: Option<String>,
) -> Result<ResultadoBase, String> {
    let alca = std::sync::Arc::clone(&estado.alcas.busca);
    if !alca.pronto() {
        return Err(ERRO_INDICE_CARREGANDO.to_string());
    }
    let cofre = pasta_do_cofre(&estado).await?;
    em_segundo_plano(move || {
        let lida = arquivo_texto::ler_arquivo_texto(&cofre, &caminho).map_err(texto)?;
        alca.ler(|indice| {
            let ctime = ctime_do_disco(indice.pasta_cofre());
            executar_base(
                &lida.texto,
                indice,
                &lida.caminho,
                visao.as_deref(),
                &OpcoesExecucao { ctime_ms: &ctime },
            )
        })
        .ok_or_else(|| ERRO_DESTRAVAR.to_string())
    })
    .await
}

/// Lê um arquivo de texto do cofre que não é Markdown (canvas ou base).
#[tauri::command]
pub(crate) async fn arquivo_texto_ler(
    estado: State<'_, EstadoApp>,
    caminho: String,
) -> Result<NotaLida, String> {
    let cofre = pasta_do_cofre(&estado).await?;
    em_segundo_plano(move || arquivo_texto::ler_arquivo_texto(&cofre, &caminho).map_err(texto))
        .await
}

/// Devolve a versão atual do arquivo de texto no disco, ou nada se ele não existe.
#[tauri::command]
pub(crate) async fn arquivo_texto_versao(
    estado: State<'_, EstadoApp>,
    caminho: String,
) -> Result<Option<VersaoNota>, String> {
    let cofre = pasta_do_cofre(&estado).await?;
    em_segundo_plano(move || arquivo_texto::versao_arquivo_texto(&cofre, &caminho).map_err(texto))
        .await
}

/// Salva um arquivo de texto se ele ainda estiver na versão base.
#[tauri::command]
pub(crate) async fn arquivo_texto_salvar(
    estado: State<'_, EstadoApp>,
    caminho: String,
    texto: String,
    fim_de_linha: FimDeLinha,
    bom: bool,
    versao_base: String,
) -> Result<ResultadoSalvar, String> {
    let cofre = pasta_do_cofre(&estado).await?;
    em_segundo_plano(move || {
        arquivo_texto::salvar_arquivo_texto(
            &cofre,
            &caminho,
            &texto,
            fim_de_linha,
            bom,
            &versao_base,
        )
        .map_err(super::texto)
    })
    .await
}

/// Cria um arquivo de texto novo (canvas ou base) com o texto inicial, sem sobrescrever.
#[tauri::command]
pub(crate) async fn arquivo_texto_criar(
    estado: State<'_, EstadoApp>,
    caminho: String,
    texto_inicial: String,
) -> Result<NotaLida, String> {
    let cofre = pasta_do_cofre(&estado).await?;
    em_segundo_plano(move || {
        arquivo_texto::criar_arquivo_texto(&cofre, &caminho, &texto_inicial).map_err(texto)
    })
    .await
}

/// Lê os bytes de um arquivo do cofre (imagem, PDF...), até 50 MB, sem copiar para JSON.
#[tauri::command]
pub(crate) async fn arquivo_ler_binario(
    estado: State<'_, EstadoApp>,
    caminho: String,
) -> Result<tauri::ipc::Response, String> {
    let cofre = pasta_do_cofre(&estado).await?;
    em_segundo_plano(move || {
        let normalizado = normalizar_relativo_arquivo(&caminho).map_err(texto)?;
        let real = resolver_arquivo_no_cofre(&cofre, &normalizado).map_err(texto)?;
        let metadados = match std::fs::metadata(&real) {
            Ok(m) if m.is_file() => m,
            Ok(_) => return Err(format!("O arquivo não existe: {caminho}")),
            Err(erro) if erro.kind() == ErrorKind::NotFound => {
                return Err(format!("O arquivo não existe: {caminho}"))
            }
            Err(erro) => return Err(format!("{caminho}: {erro}")),
        };
        if metadados.len() > LIMITE_BINARIO_BYTES {
            return Err(format!(
                "O arquivo tem {} bytes; o app abre arquivos de até 50 MB.",
                metadados.len()
            ));
        }
        let bytes = std::fs::read(&real).map_err(|erro| format!("{caminho}: {erro}"))?;
        Ok(tauri::ipc::Response::new(bytes))
    })
    .await
}
