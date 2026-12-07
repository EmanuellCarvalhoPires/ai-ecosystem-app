//! Módulo nativo ai-kanban: quadros e tickets do Kanban do cofre, no formato do plugin AI Kanban.

pub mod adf_markdown;
pub mod anexos;
pub mod arquivados;
pub mod arquivo;
pub mod chaves;
pub mod cofre;
pub mod colunas;
pub mod configuracao;
pub mod contexto_regras;
pub mod dados_plugin;
pub mod edicoes;
pub mod fabrica;
pub mod ferramentas;
pub mod interface;
pub mod jira;
pub mod modulo;
pub mod notas_vinculo;
pub mod operacoes;
pub mod quadro;
pub mod servico;
pub mod skills;
pub mod ticket;
pub mod tipos;
pub mod vinculos;

pub use fabrica::{AlcaKanban, FabricaKanban};
pub use modulo::ModuloKanban;

/// Identificador do módulo no catálogo e nas rotas do app.
pub const MODULO: &str = "ai-kanban";
/// Caminho relativo ao cofre onde o plugin AI Kanban salva sua configuração.
pub const CAMINHO_DADOS_PLUGIN: &str = ".obsidian/plugins/ai-kanban/data.json";
/// Pasta padrão de anexos dos tickets no cofre.
pub const PASTA_ANEXOS: &str = ".ai-kanban/anexos";
/// Pasta padrão de tickets arquivados no cofre.
pub const PASTA_ARQUIVADOS: &str = ".ai-kanban/arquivados";
/// Título da seção de arquivados na nota do quadro.
pub const TITULO_SECAO_ARQUIVADOS: &str = "Arquivados";
/// Chave de frontmatter que lista as colunas consideradas concluídas no quadro.
pub const CHAVE_COLUNAS_CONCLUIDAS: &str = "kanban-done-columns";
