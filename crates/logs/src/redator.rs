//! Redação e mascaramento de segredos para notas de log.
//!
//! Delega para a implementação canônica de `ai_ecosystem_core::protecao`, preservando
//! marcadores de segredos no formato `{{secret:NOME}}`, `{{basic:NOME}}` e `{{bearer:NOME}}`
//! e mascarando tokens, credenciais e chaves privadas por `[REDIGIDO]`.

pub use ai_ecosystem_core::protecao::{Redator, MARCA_REDIGIDO as MASCARA_REDIGIDA};

/// Redige segredos do texto usando os padrões canônicos (`[REDIGIDO]`).
pub fn redigir(texto: &str) -> String {
    ai_ecosystem_core::protecao::redigir(texto, None)
}

/// Redige segredos do texto aplicando primeiro o redator de valores do cofre (se presente).
pub fn redigir_com_redator(texto: &str, redator_valores: Option<&Redator>) -> String {
    ai_ecosystem_core::protecao::redigir(texto, redator_valores)
}

/// Esconde segredos (tokens, Bearer, JSON sensível e pares `CHAVE=valor` / `chave: valor`).
pub fn mascarar(texto: &str) -> String {
    ai_ecosystem_core::protecao::mascarar(texto, None)
}
