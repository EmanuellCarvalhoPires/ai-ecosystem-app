//! Erros da geração de documentos. As mensagens nunca trazem o conteúdo do documento.

/// Falha ao gerar ou compactar um documento.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum ErroDocumento {
    #[error("Não consegui gerar o arquivo: {0}")]
    Gravacao(String),
    #[error(
        "Não encontrei uma fonte do sistema para gerar o PDF. Instale a fonte Arial ou Segoe UI."
    )]
    SemFonte,
    #[error(
        "Não encontrei o Microsoft Edge ou Chromium instalado no sistema para converter HTML em PDF."
    )]
    NavegadorNaoEncontrado,
    #[error("A senha precisa ter pelo menos {minimo} caracteres.")]
    SenhaCurta { minimo: usize },
}
