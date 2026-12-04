//! Entrevista dos módulos opcionais depois que o cofre já foi configurado (ADR 0028).

use std::path::Path;

use ai_ecosystem_core::configuracao_modulos as cm;
use serde_json::{json, Value};

/// Claude Code, depois da configuração inicial. `None` libera.
pub fn decidir_claude(
    entrada: &Value,
    cofre: &Path,
    pasta_dados: &Path,
    exe: &Path,
) -> Option<Value> {
    let pendencia = cm::primeira_pendencia(pasta_dados, cofre)?;
    let prompt = entrada.get("prompt").and_then(Value::as_str).unwrap_or("");
    if liberar(pasta_dados, cofre, &pendencia, prompt) {
        return Some(json!({
            "hookSpecificOutput": {
                "hookEventName": "UserPromptSubmit",
                "additionalContext": cm::texto_conduzir(&pendencia, exe),
            }
        }));
    }
    Some(json!({ "decision": "block", "reason": cm::texto_bloqueio(&pendencia) }))
}

/// Antigravity. `{}` libera calado.
pub fn decidir_antigravity(entrada: &Value, cofre: &Path, pasta_dados: &Path, exe: &Path) -> Value {
    let Some(pendencia) = cm::primeira_pendencia(pasta_dados, cofre) else {
        return json!({});
    };
    let prompt = entrada
        .get("lastUserInput")
        .and_then(Value::as_str)
        .unwrap_or("");
    if liberar(pasta_dados, cofre, &pendencia, prompt) {
        return json!({
            "injectSteps": [{
                "systemMessage": { "systemMessage": cm::texto_conduzir(&pendencia, exe) }
            }]
        });
    }
    json!({
        "injectSteps": [{ "errorMessage": { "userMessage": cm::texto_bloqueio(&pendencia) } }],
        "terminationBehavior": "terminate"
    })
}

/// Grok Build. `None` libera.
pub fn decidir_grok(
    entrada: &Value,
    cofre: &Path,
    pasta_dados: &Path,
    exe: &Path,
) -> Option<Value> {
    let pendencia = cm::primeira_pendencia(pasta_dados, cofre)?;
    let prompt = entrada.get("prompt").and_then(Value::as_str).unwrap_or("");
    if liberar(pasta_dados, cofre, &pendencia, prompt) {
        return Some(json!({
            "continue": true,
            "additional_context": cm::texto_conduzir(&pendencia, exe),
        }));
    }
    Some(json!({ "continue": false, "user_message": cm::texto_bloqueio(&pendencia) }))
}

fn liberar(
    pasta_dados: &Path,
    cofre: &Path,
    pendencia: &cm::PendenciaModulo,
    prompt: &str,
) -> bool {
    if cm::caminho_andamento(cofre, &pendencia.id).is_file() {
        return true;
    }
    let modulo = ai_ecosystem_core::modulos_opcionais::listar(pasta_dados, Some(cofre))
        .ok()
        .and_then(|lista| lista.into_iter().find(|item| item.id == pendencia.id));
    let Some(modulo) = modulo else {
        return true;
    };
    if !cm::pedido_da_entrevista(prompt, &modulo) {
        return false;
    }
    let _ = cm::iniciar_andamento(cofre, &pendencia.id);
    true
}
