//! Erros do módulo Aprendizado.

use std::path::{Path, PathBuf};

/// Erro de uma operação do módulo Aprendizado.
#[derive(Debug, thiserror::Error)]
pub enum ErroAprendizado {
    /// Falha de leitura ou gravação de arquivo.
    #[error("falha ao acessar {caminho}: {erro}")]
    Arquivo { caminho: PathBuf, erro: String },
    /// Pedido inválido (argumento faltando, trecho ambíguo, alvo inexistente...).
    #[error("{0}")]
    Invalido(String),
    /// Texto recusado pela varredura de segurança.
    #[error("{0}")]
    Seguranca(String),
}

/// Resultado das operações do módulo Aprendizado.
pub type Resultado<T> = std::result::Result<T, ErroAprendizado>;

impl ErroAprendizado {
    /// Fecha um erro de E/S num caminho.
    pub fn arquivo(caminho: &Path) -> impl FnOnce(std::io::Error) -> ErroAprendizado + '_ {
        move |erro| ErroAprendizado::Arquivo {
            caminho: caminho.to_path_buf(),
            erro: erro.to_string(),
        }
    }

    /// Converte um erro do núcleo (ex.: `gravar_atomico`) num erro de arquivo.
    pub fn do_nucleo(caminho: &Path, erro: ai_ecosystem_core::ErroNucleo) -> ErroAprendizado {
        ErroAprendizado::Arquivo {
            caminho: caminho.to_path_buf(),
            erro: erro.to_string(),
        }
    }
}
