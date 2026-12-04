//! Log Manager nativo: leitores dos agentes, notas de log, checkpoints e motor de sincronização.

/// Identificador do módulo nas rotas e configurações.
pub const MODULO: &str = "ai-log-manager";

/// Subpasta padrão dos logs dentro da pasta de dados do app.
pub const PASTA_LOGS: &str = "logs";

/// Subpasta de eventos pendentes gravados pelos hooks dos agentes.
pub const PASTA_SPOOL: &str = "spool";

/// Pasta de gravação dos logs quando operando em modo sombra.
pub const PASTA_SOMBRA: &str = "logs-sombra";

/// Nome do arquivo de checkpoints principal do sincronizador.
pub const ARQUIVO_CHECKPOINTS: &str = "checkpoints.json";

/// Nome do arquivo de checkpoints utilizado no modo sombra.
pub const ARQUIVO_CHECKPOINTS_SOMBRA: &str = "checkpoints-sombra.json";

/// Caminho relativo aos checkpoints legados do plugin no cofre do Obsidian.
pub const CAMINHO_CHECKPOINTS_PLUGIN: &str = ".obsidian/plugins/ai-log-manager/checkpoints.json";

pub mod adocao;
pub mod antigravity;
pub mod antigravity_banco;
pub mod antigravity_sync;
pub mod antigravity_transcript;
pub mod atividade;
pub mod checkpoints;
pub mod classificar;
pub mod entidades;
pub mod fabrica;
pub mod ferramentas_sessao;
pub mod fila;
pub mod formato;
pub mod grok;
pub mod imagens;
pub mod localizador;
pub mod modulo;
pub mod motor;
pub mod nota;
pub mod observador;
pub mod projetos;
pub mod protobuf;
pub mod redator;
pub mod sessoes;
pub mod sombra;
pub mod subnotas;
pub mod tempo;
pub mod titulo;
pub mod transcript;

pub use fabrica::{AlcaLogs, FabricaLogs};
pub use modulo::ModuloLogs;
pub use motor::RelatorioReconciliacao;
