//! Geração de documentos a partir de uma nota em Markdown: DOCX, PDF, HTML, TXT e MD, mais o
//! arquivo `.7z` protegido por senha. Tudo roda no computador; nada é enviado para fora.
//!
//! Este crate não conhece o cofre de segredos: recebe o texto já com os valores no lugar.

pub mod compactar;
pub mod docx;
pub mod email;
pub mod erros;
pub mod html;
pub mod html_pdf;
pub mod modelo;
pub mod pdf;
pub mod senha;
pub mod texto;

pub use erros::ErroDocumento;
pub use modelo::{analisar_markdown, Documento};
pub use pdf::Fontes;

use serde::{Deserialize, Serialize};

/// Formato do arquivo exportado.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum FormatoSaida {
    Docx,
    Pdf,
    Md,
    Txt,
    Html,
}

impl FormatoSaida {
    /// Extensão do arquivo, sem o ponto.
    pub fn extensao(self) -> &'static str {
        match self {
            Self::Docx => "docx",
            Self::Pdf => "pdf",
            Self::Md => "md",
            Self::Txt => "txt",
            Self::Html => "html",
        }
    }
}

/// Gera os bytes do documento no formato pedido a partir do Markdown (já com os valores).
pub fn gerar(
    formato: FormatoSaida,
    markdown: &str,
    fontes: Option<&Fontes>,
) -> Result<Vec<u8>, ErroDocumento> {
    match formato {
        FormatoSaida::Md => Ok(markdown.as_bytes().to_vec()),
        FormatoSaida::Txt => Ok(texto::gerar(&analisar_markdown(markdown)).into_bytes()),
        FormatoSaida::Html => Ok(html::gerar(&analisar_markdown(markdown)).into_bytes()),
        FormatoSaida::Docx => docx::gerar(&analisar_markdown(markdown)),
        FormatoSaida::Pdf => {
            let doc = analisar_markdown(markdown);
            match fontes {
                Some(f) => pdf::gerar(&doc, f),
                None => pdf::gerar(&doc, &Fontes::carregar(&Fontes::pastas_do_sistema())?),
            }
        }
    }
}
