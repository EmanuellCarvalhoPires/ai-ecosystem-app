//! Crate `ai-ecosystem-git`: motor nativo do Git e módulo MCP `ai-git-tools` (ADR 0009).
//! Chama o programa `git` instalado no sistema (sem `libgit2` nem `gix`), entrega credenciais
//! do Environment Keys via askpass interno e implementa as 29 tools `git_*`.

pub mod aliases;
pub mod cadastro;
pub mod coordenador;
pub mod credencial;
pub mod erros;
pub mod executor;
pub mod gerenciar;
pub mod guardas;
pub mod historico;
pub mod instalar;
pub mod local;
pub mod localizar;
pub mod modulo;
pub mod painel;
pub mod provedores;
pub mod repositorios;
pub mod schemas;
pub mod sync;
pub mod trechos;
pub mod versoes;

/// Id do módulo nativo (igual ao `module_id` do plugin descontinuado).
pub const MODULO: &str = "ai-git-tools";

pub use coordenador::{AmbienteGit, ConfigAgendador, CoordenadorGit, OuvinteEventosGit};
pub use modulo::{ConfigModuloGit, FabricaGit, ModuloGit};
