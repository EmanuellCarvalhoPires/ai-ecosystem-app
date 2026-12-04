//! Erros do editor de notas. As mensagens aparecem para o usuário, então ficam em português.

use thiserror::Error;

/// Erros que o editor de notas devolve.
#[derive(Debug, Error)]
pub enum ErroNota {
    #[error("Caminho de nota inválido: {0}")]
    CaminhoInvalido(String),
    #[error("O caminho sai da pasta do cofre.")]
    ForaDoCofre,
    #[error("A nota não existe: {0}")]
    NaoExiste(String),
    #[error("A nota já existe: {0}")]
    JaExiste(String),
    #[error("A nota não está em UTF-8 e não pode ser editada: {0}")]
    NaoEhUtf8(String),
    #[error("A nota {caminho} tem {tamanho} bytes; o editor abre notas de até 2 MB.")]
    GrandeDemais { caminho: String, tamanho: u64 },
    #[error("A nota {0} tem fim de linha misto e está somente para leitura.")]
    SomenteLeitura(String),
    #[error("Texto inválido: {0}")]
    TextoInvalido(String),
    #[error("Não consegui ler o frontmatter: {0}")]
    FrontmatterInvalido(String),
    #[error("Nome de propriedade inválido: {0}")]
    ChaveInvalida(String),
    #[error("A propriedade {0} já existe.")]
    ChaveJaExiste(String),
    #[error("A propriedade {0} não existe.")]
    ChaveNaoExiste(String),
    #[error("{0}")]
    Limite(String),
    #[error("Erro de disco: {0}")]
    Disco(String),
    #[error("O arquivo ou pasta não existe: {0}")]
    ArquivoNaoExiste(String),
    #[error("Já existe um arquivo ou pasta em {0}.")]
    DestinoJaExiste(String),
    #[error("{0}")]
    OperacaoInvalida(String),
}

/// Resultado padrão do editor de notas.
pub type ResultadoNota<T> = Result<T, ErroNota>;

impl From<ai_ecosystem_core::erros::ErroNucleo> for ErroNota {
    fn from(erro: ai_ecosystem_core::erros::ErroNucleo) -> Self {
        ErroNota::Disco(erro.to_string())
    }
}
