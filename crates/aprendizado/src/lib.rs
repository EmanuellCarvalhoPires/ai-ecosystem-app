//! Módulo nativo **Aprendizado** do AI Ecosystem (ADRs 0031 a 0033): Memória curada em três
//! escopos com orçamento de caracteres, varredura de segurança na escrita e o Registro de mutações
//! (JSONL só-adição, blobs SHA-256 deduplicados e desfazer cirúrgico). Sem agente nem LLM local.
//!
//! Peças reutilizáveis pelos próximos tickets (skills, revisor, curador):
//! - [`registro::RegistroMutacoes`]: grava qualquer mutação com o estado antes e depois e desfaz.
//! - [`seguranca::varrer`]: varredura de prompt injection, Unicode invisível/bidi e segredos.
//! - [`memoria::Memoria`]: aplica operações na Memória curada respeitando o orçamento.
//!
//! AIE-246: [`snapshot`] (Snapshot congelado do `SessionStart`), [`migracao`] (perfil Sobre mim
//! para `USER.md`) e [`ssot`] (Fonte Única da Verdade no Claude Code e no Codex).
//!
//! AIE-247: [`recall`] (Recall episódico: índice SQLite FTS5 das sessões dos 4 agentes e a tool
//! `session_search`). AIE-248: [`skills`] (Skills aprendidas com escopo duplo, espelhos atômicos
//! com marca de propriedade, telemetria `.usage.json` e as tools `skill_manage` e
//! `skill_usage_status`). AIE-249: [`revisor`] (Revisor em segundo plano: captura leve no hook,
//! fila de ociosidade, fila multi-conta de CLIs com failover, aplicação validada e aprovações).
//! AIE-251: [`curador`] (Curador: Fase 1 sem LLM por inatividade semanal, `ativa` -> `obsoleta`
//! -> `arquivada`, e Fase 2 de consolidação *umbrella-building* sob demanda pela mesma fila de
//! CLIs) e o ciclo de vida das skills em [`skills::ciclo`] (fixar, travar, adotar, arquivar,
//! restaurar), com snapshot do pacote inteiro no Registro de mutações.

pub mod alca;
pub mod config;
pub mod curador;
pub mod entradas;
pub mod erros;
pub mod escopo;
pub mod fabrica;
pub mod interface;
pub mod memoria;
pub mod migracao;
pub mod modulo;
pub mod recall;
pub mod registro;
pub mod revisor;
pub mod seguranca;
pub mod skills;
pub mod snapshot;
pub mod ssot;

pub use alca::AlcaAprendizado;
pub use fabrica::FabricaAprendizado;
pub use modulo::{ModuloAprendizado, OpcoesAbertura};

/// Id do módulo nativo nos registros, no catálogo e nas mensagens.
pub const MODULO: &str = "ai-ecosystem-aprendizado";
