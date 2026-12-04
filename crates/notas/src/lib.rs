//! Editor de notas do AI Ecosystem: leitura e gravação seguras de notas do cofre, propriedades de frontmatter, índice de nomes e propostas de edição.

pub mod alca;
pub mod anexos;
pub mod arquivo_texto;
pub mod arquivos;
pub mod caminho;
pub mod erros;
pub mod fabrica;
pub mod historico;
pub mod modulo;
pub mod nomes;
pub mod nota;
pub mod patch;
pub mod propostas;
pub mod propriedades;
pub mod reescrita;

pub use alca::AlcaNotas;
pub use fabrica::FabricaNotas;
pub use modulo::ModuloNotas;

/// Nome do módulo nos registros e mensagens.
pub const MODULO: &str = "ai-ecosystem-notas";

/// Tamanho máximo, em bytes, de uma nota que o editor aceita abrir ou gravar.
pub const TAMANHO_MAXIMO_BYTES: u64 = 2 * 1024 * 1024;
