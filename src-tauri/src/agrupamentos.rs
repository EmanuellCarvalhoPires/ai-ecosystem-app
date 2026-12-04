//! Comandos Tauri do módulo de Agrupamentos e Tipos de Agrupamento do cofre de segredos.

use std::path::PathBuf;

use ai_ecosystem_vault::agrupamentos::{
    AgrupamentoResumo, AlteracaoAgrupamento, DefinicaoTipo, NovoAgrupamento, NovoTipoAgrupamento,
    Sensibilidade,
};
use ai_ecosystem_vault::exportacao::{
    ErroExportacao, ItemPrevia, PedidoExportacao, ReferenciaDaNota, ResultadoExportacao,
    ResultadoPreviaPdf,
};
use ai_ecosystem_vault::servico::EntregaDocumento;
use ai_ecosystem_vault::substituicao::{
    ErroSubstituicao, OrigemPreenchimento, PedidoPreenchimento, ProblemaSubstituicao,
    ResultadoPreenchimento,
};
use serde::{Deserialize, Serialize};
use tauri::{AppHandle, State};

use super::{emitir_estado_atual, servico_segredos, texto, EstadoApp};

#[tauri::command]
pub async fn listar_tipos_agrupamento(
    estado: State<'_, EstadoApp>,
) -> Result<Vec<DefinicaoTipo>, String> {
    let serv = servico_segredos(&estado)?;
    tokio::task::spawn_blocking(move || serv.resumo_tipos_agrupamento())
        .await
        .map_err(texto)
}

#[tauri::command]
pub async fn criar_tipo_agrupamento(
    app: AppHandle,
    estado: State<'_, EstadoApp>,
    novo: NovoTipoAgrupamento,
) -> Result<DefinicaoTipo, String> {
    let serv = servico_segredos(&estado)?;
    let criado = tokio::task::spawn_blocking(move || serv.criar_tipo_agrupamento(novo))
        .await
        .map_err(texto)?
        .map_err(texto)?;
    emitir_estado_atual(&app, &estado).await;
    Ok(criado)
}

#[tauri::command]
pub async fn remover_tipo_agrupamento(
    app: AppHandle,
    estado: State<'_, EstadoApp>,
    id: String,
) -> Result<bool, String> {
    let serv = servico_segredos(&estado)?;
    let removeu = tokio::task::spawn_blocking(move || serv.remover_tipo_agrupamento(&id))
        .await
        .map_err(texto)?
        .map_err(texto)?;
    emitir_estado_atual(&app, &estado).await;
    Ok(removeu)
}

#[tauri::command]
pub async fn listar_agrupamentos(
    estado: State<'_, EstadoApp>,
) -> Result<Vec<AgrupamentoResumo>, String> {
    let serv = servico_segredos(&estado)?;
    tokio::task::spawn_blocking(move || serv.resumo_agrupamentos())
        .await
        .map_err(texto)
}

#[tauri::command]
pub async fn criar_agrupamento(
    app: AppHandle,
    estado: State<'_, EstadoApp>,
    novo: NovoAgrupamento,
) -> Result<AgrupamentoResumo, String> {
    let serv = servico_segredos(&estado)?;
    let criado = tokio::task::spawn_blocking(move || serv.criar_agrupamento(novo))
        .await
        .map_err(texto)?
        .map_err(texto)?;
    emitir_estado_atual(&app, &estado).await;
    Ok(criado)
}

#[tauri::command]
pub async fn editar_agrupamento(
    app: AppHandle,
    estado: State<'_, EstadoApp>,
    id: String,
    alteracao: AlteracaoAgrupamento,
) -> Result<AgrupamentoResumo, String> {
    let serv = servico_segredos(&estado)?;
    let atualizado = tokio::task::spawn_blocking(move || serv.editar_agrupamento(&id, alteracao))
        .await
        .map_err(texto)?
        .map_err(texto)?;
    emitir_estado_atual(&app, &estado).await;
    Ok(atualizado)
}

#[tauri::command]
pub async fn remover_agrupamento(
    app: AppHandle,
    estado: State<'_, EstadoApp>,
    id: String,
) -> Result<bool, String> {
    let serv = servico_segredos(&estado)?;
    let removeu = tokio::task::spawn_blocking(move || serv.remover_agrupamento(&id))
        .await
        .map_err(texto)?
        .map_err(texto)?;
    emitir_estado_atual(&app, &estado).await;
    Ok(removeu)
}

/// Mensagem para a tela: nas referências inválidas lista cada uma com o motivo (nunca valores).
fn mensagem_exportacao(erro: &ErroExportacao) -> String {
    match erro {
        ErroExportacao::ReferenciasInvalidas { problemas } => {
            let itens = problemas
                .iter()
                .map(|p| format!("{} ({})", p.referencia, p.motivo))
                .collect::<Vec<_>>()
                .join("; ");
            format!("A nota tem referências que não podem ser substituídas: {itens}")
        }
        outro => outro.to_string(),
    }
}

/// Situação de cada referência de agrupamento do texto da nota. Sem valores (AIE-70).
#[tauri::command]
pub async fn analisar_referencias_nota(
    estado: State<'_, EstadoApp>,
    texto_nota: String,
) -> Result<Vec<ReferenciaDaNota>, String> {
    let serv = servico_segredos(&estado)?;
    tokio::task::spawn_blocking(move || serv.analisar_referencias_nota(&texto_nota))
        .await
        .map_err(texto)?
        .map_err(|e| mensagem_exportacao(&e))
}

/// Valores das referências para a prévia visual. Só vão para a tela, nunca para a IA (AIE-70).
#[tauri::command]
pub async fn previa_referencias_nota(
    estado: State<'_, EstadoApp>,
    referencias: Vec<String>,
    tipos: Vec<Sensibilidade>,
) -> Result<Vec<ItemPrevia>, String> {
    let serv = servico_segredos(&estado)?;
    tokio::task::spawn_blocking(move || serv.previa_referencias_nota(&referencias, &tipos))
        .await
        .map_err(texto)?
        .map_err(|e| mensagem_exportacao(&e))
}

/// Gera o PDF da nota em memória para prévia visual. Nunca grava em disco (AIE-70).
#[tauri::command]
pub async fn previa_pdf_nota(
    estado: State<'_, EstadoApp>,
    texto_nota: String,
    tipos: Vec<Sensibilidade>,
) -> Result<ResultadoPreviaPdf, String> {
    let serv = servico_segredos(&estado)?;
    tokio::task::spawn_blocking(move || serv.previa_pdf_nota(&texto_nota, &tipos))
        .await
        .map_err(texto)?
        .map_err(|e| mensagem_exportacao(&e))
}

/// Sorteia uma senha forte para o arquivo `.7z`. O app não a guarda (AIE-70).
#[tauri::command]
pub fn gerar_senha_exportacao() -> Result<String, String> {
    ai_ecosystem_documentos::senha::gerar_senha_aleatoria().map_err(texto)
}

/// Exporta a nota com os valores no lugar das referências, direto no destino escolhido (AIE-70).
#[tauri::command]
pub async fn exportar_nota_com_valores(
    estado: State<'_, EstadoApp>,
    pedido: PedidoExportacao,
) -> Result<ResultadoExportacao, String> {
    let serv = servico_segredos(&estado)?;
    tokio::task::spawn_blocking(move || serv.exportar_nota(&pedido))
        .await
        .map_err(texto)?
        .map_err(|e| mensagem_exportacao(&e))
}

/// DTO serializável de [`EntregaDocumento`] enviado à interface para exibir a senha temporária
/// do `.7z` gerado. Implementa `Debug` mascarando a senha.
#[derive(Clone, Serialize)]
pub struct EntregaDocumentoDto {
    pub id: String,
    pub caminho_7z: String,
    pub nome_arquivo: String,
    pub formato: String,
    pub trocadas: usize,
    pub chaves_usadas: Vec<String>,
    pub criado_em: String,
    pub senha: String,
}

impl std::fmt::Debug for EntregaDocumentoDto {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("EntregaDocumentoDto")
            .field("id", &self.id)
            .field("caminho_7z", &self.caminho_7z)
            .field("nome_arquivo", &self.nome_arquivo)
            .field("formato", &self.formato)
            .field("trocadas", &self.trocadas)
            .field("chaves_usadas", &self.chaves_usadas)
            .field("criado_em", &self.criado_em)
            .field("senha", &"***")
            .finish()
    }
}

impl From<&EntregaDocumento> for EntregaDocumentoDto {
    fn from(e: &EntregaDocumento) -> Self {
        Self {
            id: e.id.clone(),
            caminho_7z: e.caminho_7z.clone(),
            nome_arquivo: e.nome_arquivo.clone(),
            formato: e.formato.clone(),
            trocadas: e.trocadas,
            chaves_usadas: e.chaves_usadas.clone(),
            criado_em: e.criado_em.clone(),
            senha: e.senha.as_str().to_string(),
        }
    }
}

/// Entrada do comando `validar_modelo_documento` (`dry_run`).
#[derive(Debug, Clone, Deserialize)]
pub struct PedidoValidacaoModelo {
    pub origem: String,
    pub formato_saida: Option<String>,
}

/// Resultado da validação prévia (`dry_run`) de um arquivo modelo de documento.
#[derive(Debug, Clone, Serialize)]
pub struct ResultadoValidacaoModelo {
    pub valido: bool,
    pub formato: String,
    pub chaves_usadas: Vec<String>,
    pub total_referencias: usize,
    pub problemas: Vec<ProblemaSubstituicao>,
    pub mensagem: Option<String>,
}

/// Entrada do comando `preencher_documento_ui`.
#[derive(Debug, Clone, Deserialize)]
pub struct PedidoPreenchimentoUi {
    pub origem: String,
    pub pasta_destino: String,
    pub nome_arquivo: Option<String>,
    pub formato_saida: Option<String>,
    pub sobrescrever: bool,
    pub proteger: bool,
}

/// Lista as entregas de documentos `.7z` pendentes na fila em memória (vazia se o cofre estiver travado).
#[tauri::command]
pub async fn listar_entregas_documentos(
    estado: State<'_, EstadoApp>,
) -> Result<Vec<EntregaDocumentoDto>, String> {
    let Ok(serv) = servico_segredos(&estado) else {
        return Ok(Vec::new());
    };
    tokio::task::spawn_blocking(move || {
        serv.listar_entregas_documentos()
            .iter()
            .map(EntregaDocumentoDto::from)
            .collect()
    })
    .await
    .map_err(texto)
}

/// Zera a senha e remove da fila em memória a entrega identificada por `id`.
#[tauri::command]
pub async fn descartar_entrega_documento(
    estado: State<'_, EstadoApp>,
    id: String,
) -> Result<bool, String> {
    let Ok(serv) = servico_segredos(&estado) else {
        return Ok(false);
    };
    tokio::task::spawn_blocking(move || serv.descartar_entrega_documento(&id))
        .await
        .map_err(texto)
}

/// Valida as referências de um arquivo modelo (`dry_run: true`) sem gravar nada em disco.
#[tauri::command]
pub async fn validar_modelo_documento(
    estado: State<'_, EstadoApp>,
    pedido: PedidoValidacaoModelo,
) -> Result<ResultadoValidacaoModelo, String> {
    let serv = servico_segredos(&estado)?;
    let origem = pedido.origem.trim().to_string();
    if origem.is_empty() {
        return Err("Escolha um arquivo modelo.".to_string());
    }
    let formato_saida = pedido
        .formato_saida
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_string);

    let req = PedidoPreenchimento {
        origem: OrigemPreenchimento::Arquivo(PathBuf::from(origem)),
        nome_arquivo: None,
        destino: std::env::temp_dir(),
        formato_saida,
        sobrescrever: true,
        dry_run: true,
        proteger: true,
    };

    let resultado = tokio::task::spawn_blocking(move || serv.preencher_documento(&req))
        .await
        .map_err(texto)?;

    match resultado {
        Ok(res) => Ok(ResultadoValidacaoModelo {
            valido: true,
            formato: res.formato,
            chaves_usadas: res.chaves_usadas,
            total_referencias: res.total_referencias,
            problemas: Vec::new(),
            mensagem: None,
        }),
        Err(ErroSubstituicao::ReferenciasInvalidas { problemas }) => Ok(ResultadoValidacaoModelo {
            valido: false,
            formato: String::new(),
            chaves_usadas: Vec::new(),
            total_referencias: 0,
            mensagem: Some(format!(
                "{} problema(s) encontrado(s) nas referências do modelo.",
                problemas.len()
            )),
            problemas,
        }),
        Err(erro) => Err(erro.to_string()),
    }
}

/// Preenche um arquivo modelo com os agrupamentos do cofre pela UI (com ou sem `.7z`).
#[tauri::command]
pub async fn preencher_documento_ui(
    estado: State<'_, EstadoApp>,
    pedido: PedidoPreenchimentoUi,
) -> Result<ResultadoPreenchimento, String> {
    let serv = servico_segredos(&estado)?;
    let origem = pedido.origem.trim().to_string();
    if origem.is_empty() {
        return Err("Escolha um arquivo modelo.".to_string());
    }
    let pasta = pedido.pasta_destino.trim().to_string();
    if pasta.is_empty() {
        return Err("Escolha a pasta de destino.".to_string());
    }

    let nome_arquivo = pedido
        .nome_arquivo
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_string);
    let formato_saida = pedido
        .formato_saida
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_string);

    let req = PedidoPreenchimento {
        origem: OrigemPreenchimento::Arquivo(PathBuf::from(origem)),
        nome_arquivo,
        destino: PathBuf::from(pasta),
        formato_saida,
        sobrescrever: pedido.sobrescrever,
        dry_run: false,
        proteger: pedido.proteger,
    };

    tokio::task::spawn_blocking(move || serv.preencher_documento(&req))
        .await
        .map_err(texto)?
        .map_err(|e| e.to_string())
}

/// Abre o gerenciador de arquivos do sistema destacando o documento gerado (ou sua pasta).
#[tauri::command]
pub async fn abrir_pasta_documento(
    estado: State<'_, EstadoApp>,
    caminho: String,
) -> Result<(), String> {
    let _ = servico_segredos(&estado)?;
    tokio::task::spawn_blocking(move || {
        let alvo = PathBuf::from(caminho.trim());
        let para_abrir = if alvo.exists() {
            alvo
        } else if let Some(pai) = alvo.parent().filter(|p| p.is_dir()) {
            pai.to_path_buf()
        } else {
            return Err(format!("O arquivo ou pasta não existe: {caminho}"));
        };
        let real = std::fs::canonicalize(&para_abrir).map_err(texto)?;
        super::arquivos::abrir_no_explorer_caminho(&real)
    })
    .await
    .map_err(texto)?
}
