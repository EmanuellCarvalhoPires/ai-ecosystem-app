//! Erros das consultas: mensagem em português e, quando houver, a posição no texto.

use serde::Serialize;

/// Posição no texto da consulta. Linha e coluna começam em 1; a coluna conta caracteres, não bytes.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub struct Posicao {
    pub linha: usize,
    pub coluna: usize,
}

/// Erro ao analisar ou avaliar uma consulta.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct ErroConsulta {
    pub mensagem: String,
    pub posicao: Option<Posicao>,
}

impl ErroConsulta {
    /// Erro com posição conhecida no texto.
    pub fn em(mensagem: impl Into<String>, posicao: Posicao) -> Self {
        Self {
            mensagem: mensagem.into(),
            posicao: Some(posicao),
        }
    }

    /// Erro sem posição (por exemplo, falhas da avaliação).
    pub fn sem_posicao(mensagem: impl Into<String>) -> Self {
        Self {
            mensagem: mensagem.into(),
            posicao: None,
        }
    }
}

impl std::fmt::Display for ErroConsulta {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{}", self.mensagem)?;
        if let Some(posicao) = self.posicao {
            write!(f, " (linha {}, coluna {})", posicao.linha, posicao.coluna)?;
        }
        Ok(())
    }
}

impl std::error::Error for ErroConsulta {}

/// Linha e coluna (a partir de 1) do byte `byte` no texto. Um byte além do fim aponta para logo
/// depois do último caractere; um byte no meio de um caractere conta como esse caractere.
pub fn posicao_de(texto: &str, byte: usize) -> Posicao {
    let mut linha = 1;
    let mut coluna = 1;
    for (indice, caractere) in texto.char_indices() {
        if indice >= byte {
            break;
        }
        if indice + caractere.len_utf8() > byte {
            break;
        }
        if caractere == '\n' {
            linha += 1;
            coluna = 1;
        } else {
            coluna += 1;
        }
    }
    Posicao { linha, coluna }
}
