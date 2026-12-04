//! Núcleo do AI Ecosystem: pastas, configuração, senha, descoberta, banco de uso, agentes,
//! servidor MCP (porteiro), contrato das tools, políticas, integração com agentes e ciclo de vida.
//! Não depende do Tauri.

pub mod agentes;
pub mod aparencia;
pub mod catalogo;
pub mod chat_lateral;
pub mod clientes;
pub mod clis;
pub mod compartilhado;
pub mod config;
pub mod configuracao_inicial;
pub mod configuracao_modulos;
pub mod contrato;
pub mod credenciais;
pub mod cripto;
pub mod descoberta;
pub mod ditado;
pub mod documentacao;
pub mod erros;
pub mod escrita;
pub mod indice_tools;
pub mod integracao;
pub mod mcp;
pub mod modulos_opcionais;
pub mod nativos;
pub mod notificacoes;
pub mod pastas;
pub mod politicas;
pub mod porteiro;
pub mod processo;
pub mod redacao;
pub mod registro;
pub mod rotas;
pub mod segredos;
pub mod senha;
pub mod servico;
pub mod servidor;
pub mod skills_embutidas;
pub mod spool;
pub mod sugestao;
pub mod unificacao;
pub mod uso;
pub mod yaml;

pub use erros::{ErroNucleo, Resultado};

/// Versão do núcleo, igual à do workspace.
pub const VERSAO: &str = env!("CARGO_PKG_VERSION");
