//! Scripts, skills e perfil Sobre mim: executor de scripts do cofre, sincronizador de skills e construtor do perfil.

pub mod declarados;
pub mod executor;
pub mod fabrica;
pub mod frontmatter;
pub mod importacao;
pub mod interpretador;
pub mod linguagem;
pub mod modulo;
pub mod notas;
pub mod observador;
pub mod perfil;
pub mod politica;
pub mod saida;
pub mod servico;
pub mod skills;
pub mod tools;

pub use fabrica::{AlcaScripts, FabricaScripts};
pub use modulo::ModuloScripts;

/// Módulo nativo e de plugin "ai-ecosystem-scripts".
pub const MODULO: &str = "ai-ecosystem-scripts";

/// Subpasta ou nome curto "ai-scripts".
pub const MODULO_AI_SCRIPTS: &str = "ai-scripts";

/// Tool para listar scripts disponíveis no cofre.
pub const TOOL_LISTAR: &str = "ecosystem_list_scripts";

/// Tool para executar um script do cofre.
pub const TOOL_EXECUTAR: &str = "ecosystem_run_script";

/// Caminho do arquivo de dados do plugin Obsidian legado.
pub const CAMINHO_DATA_JSON_PLUGIN: &str = ".obsidian/plugins/ai-ecosystem/data.json";

/// Marca de arquivo ou bloco gerado pelo cofre.
pub const MARCA_SKILL: &str = ".gerado-pelo-cofre";
