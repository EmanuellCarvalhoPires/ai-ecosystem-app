//! Hook de configuração inicial (AIE-55): barra os pedidos num cofre sem o marcador de
//! "configurado" até a IA conduzir o questionário da skill `configurar-ai-ecosystem`.
//!
//! É a única exceção à regra "hooks só avisam" (ADR 0018). Fora do cofre, com o marcador, sem
//! configuração do app ou em qualquer erro, o hook libera (falha aberta).

use std::path::Path;

use ai_ecosystem_core::configuracao_inicial as ci;
use ai_ecosystem_core::pastas;
use serde_json::{json, Value};

use crate::inicio::workspace_e_do_cofre;

/// Decide o `UserPromptSubmit` do Claude Code. `None`: libera sem dizer nada.
pub fn decidir_claude(entrada: &Value, pasta_cofre: &Path, exe_hook: &Path) -> Option<Value> {
    decidir_claude_em(
        entrada,
        pasta_cofre,
        &pastas::pasta_dados_leitura(),
        exe_hook,
    )
}

fn decidir_claude_em(
    entrada: &Value,
    pasta_cofre: &Path,
    pasta_dados: &Path,
    exe_hook: &Path,
) -> Option<Value> {
    // O settings fica no cofre, mas o `cwd` confirma (subpasta do cofre também conta).
    if let Some(cwd) = entrada.get("cwd").and_then(Value::as_str) {
        if !workspace_e_do_cofre(cwd, pasta_cofre) {
            return None;
        }
    }
    if ci::esta_configurado(pasta_cofre) {
        return crate::modulos::decidir_claude(entrada, pasta_cofre, pasta_dados, exe_hook);
    }
    let prompt = entrada.get("prompt").and_then(Value::as_str).unwrap_or("");
    if liberar(pasta_cofre, prompt) {
        return Some(json!({
            "hookSpecificOutput": {
                "hookEventName": "UserPromptSubmit",
                "additionalContext": ci::texto_conduzir(pasta_cofre, exe_hook),
            }
        }));
    }
    Some(json!({ "decision": "block", "reason": ci::texto_bloqueio() }))
}

/// Decide o `PreInvocation` do Antigravity. Sempre devolve um JSON (`{}` quando libera calado).
pub fn decidir_antigravity(entrada: &Value, pasta_cofre: &Path, exe_hook: &Path) -> Value {
    let no_cofre = entrada
        .get("workspacePaths")
        .and_then(Value::as_array)
        .is_some_and(|lista| {
            lista
                .iter()
                .filter_map(Value::as_str)
                .any(|c| workspace_e_do_cofre(c, pasta_cofre))
        });
    if !no_cofre {
        return json!({});
    }
    if ci::esta_configurado(pasta_cofre) {
        return crate::modulos::decidir_antigravity(
            entrada,
            pasta_cofre,
            &pastas::pasta_dados_leitura(),
            exe_hook,
        );
    }
    let prompt = entrada
        .get("lastUserInput")
        .and_then(Value::as_str)
        .unwrap_or("");
    if liberar(pasta_cofre, prompt) {
        // O PreInvocation roda antes de cada chamada ao modelo; o lembrete vai só na primeira
        // do turno para não encher a conversa.
        let primeira = entrada
            .get("invocationNum")
            .and_then(Value::as_u64)
            .is_none_or(|n| n <= 1);
        if !primeira {
            return json!({});
        }
        return json!({
            "injectSteps": [{
                "systemMessage": { "systemMessage": ci::texto_conduzir(pasta_cofre, exe_hook) }
            }]
        });
    }
    json!({
        "injectSteps": [{ "errorMessage": { "userMessage": ci::texto_bloqueio() } }],
        "terminationBehavior": "terminate"
    })
}

/// Decide o `beforeSubmitPrompt` do Grok Build. `None`: libera sem dizer nada.
///
/// Conferido no código do Grok Build 3.32.25: a resposta aceita `continue`, `user_message` (mostrado
/// ao usuário quando barra) e `additional_context` (entra no contexto do modelo quando passa).
pub fn decidir_grok(entrada: &Value, pasta_cofre: &Path, exe_hook: &Path) -> Option<Value> {
    decidir_grok_em(
        entrada,
        pasta_cofre,
        &pastas::pasta_dados_leitura(),
        exe_hook,
    )
}

fn decidir_grok_em(
    entrada: &Value,
    pasta_cofre: &Path,
    pasta_dados: &Path,
    exe_hook: &Path,
) -> Option<Value> {
    let mut pastas: Vec<&str> = entrada
        .get("workspace_roots")
        .and_then(Value::as_array)
        .map(|lista| lista.iter().filter_map(Value::as_str).collect())
        .unwrap_or_default();
    if let Some(cwd) = entrada.get("cwd").and_then(Value::as_str) {
        pastas.push(cwd);
    }
    if !pastas.iter().any(|c| workspace_e_do_cofre(c, pasta_cofre)) {
        return None;
    }
    if ci::esta_configurado(pasta_cofre) {
        return crate::modulos::decidir_grok(entrada, pasta_cofre, pasta_dados, exe_hook);
    }
    let prompt = entrada.get("prompt").and_then(Value::as_str).unwrap_or("");
    if liberar(pasta_cofre, prompt) {
        return Some(json!({
            "continue": true,
            "additional_context": ci::texto_conduzir(pasta_cofre, exe_hook),
        }));
    }
    Some(json!({ "continue": false, "user_message": ci::texto_bloqueio() }))
}

/// O pedido passa? Passa se o questionário já começou ou se o pedido é a configuração (e então
/// registra o início, para as respostas seguintes passarem).
fn liberar(pasta_cofre: &Path, prompt: &str) -> bool {
    if ci::em_andamento(pasta_cofre) {
        return true;
    }
    if !ci::pedido_de_configuracao(prompt) {
        return false;
    }
    // Se o andamento não puder ser gravado, o pedido passa mesmo assim (falha aberta).
    let _ = ci::iniciar_andamento(pasta_cofre);
    true
}

#[cfg(test)]
mod testes {
    use super::*;

    const EXE: &str = r"C:\app\ai-ecosystem-hook.exe";

    #[test]
    fn claude_barra_libera_com_pedido_e_depois_segue() {
        let cofre = tempfile::tempdir().unwrap();
        let c = cofre.path();
        let exe = Path::new(EXE);
        let pedido = |p: &str| json!({"prompt": p, "cwd": c.display().to_string()});
        let r = decidir_claude(&pedido("resume o ATL-437"), c, exe).unwrap();
        assert_eq!(r["decision"], "block");
        let r = decidir_claude(&pedido("configurar o AI Ecosystem"), c, exe).unwrap();
        assert!(r["hookSpecificOutput"]["additionalContext"]
            .as_str()
            .unwrap()
            .contains("configuracao concluir"));
        // Questionário em andamento: a resposta "1a" passa.
        let r = decidir_claude(&pedido("1a"), c, exe).unwrap();
        assert!(r.get("decision").is_none());
        ci::marcar_configurado(c, "teste").unwrap();
        assert!(decidir_claude_em(&pedido("qualquer coisa"), c, c, exe).is_none());
    }

    #[test]
    fn claude_fora_do_cofre_libera() {
        let cofre = tempfile::tempdir().unwrap();
        let entrada = json!({"prompt": "oi", "cwd": r"C:\outra\pasta"});
        assert!(decidir_claude(&entrada, cofre.path(), Path::new(EXE)).is_none());
    }

    #[test]
    fn grok_barra_com_mensagem_e_libera_com_contexto() {
        let cofre = tempfile::tempdir().unwrap();
        let c = cofre.path();
        let exe = Path::new(EXE);
        // Forma do `workspace_roots` no Windows: `uri.path`, com barra antes da letra do disco.
        let raiz = format!("/{}", c.display().to_string().replace('\\', "/"));
        let pedido =
            |p: &str| json!({"prompt": p, "workspace_roots": [raiz], "cursor_version": "3.32.25"});
        let r = decidir_grok(&pedido("resume o ATL-437"), c, exe).unwrap();
        assert_eq!(r["continue"], false);
        assert!(r["user_message"].as_str().is_some());
        let r = decidir_grok(&pedido("configurar o AI Ecosystem"), c, exe).unwrap();
        assert_eq!(r["continue"], true);
        assert!(r["additional_context"]
            .as_str()
            .unwrap()
            .contains("configuracao concluir"));
        ci::marcar_configurado(c, "teste").unwrap();
        assert!(decidir_grok_em(&pedido("oi"), c, c, exe).is_none());
        let fora = json!({"prompt": "oi", "workspace_roots": ["/c:/outra"]});
        assert!(decidir_grok(&fora, c, exe).is_none());
    }

    #[test]
    fn antigravity_termina_ou_injeta() {
        let cofre = tempfile::tempdir().unwrap();
        let c = cofre.path();
        let exe = Path::new(EXE);
        let ws = c.display().to_string();
        let r = decidir_antigravity(
            &json!({"workspacePaths": [ws], "lastUserInput": "oi"}),
            c,
            exe,
        );
        assert_eq!(r["terminationBehavior"], "terminate");
        assert!(r["injectSteps"][0]["errorMessage"]["userMessage"]
            .as_str()
            .is_some());
        let r = decidir_antigravity(
            &json!({"workspacePaths": [ws], "lastUserInput": "/configurar-ai-ecosystem", "invocationNum": 1}),
            c,
            exe,
        );
        assert!(r["injectSteps"][0]["systemMessage"]["systemMessage"]
            .as_str()
            .is_some());
        let r = decidir_antigravity(
            &json!({"workspacePaths": [ws], "lastUserInput": "2b", "invocationNum": 4}),
            c,
            exe,
        );
        assert_eq!(r, json!({}));
        let fora = decidir_antigravity(&json!({"workspacePaths": [r"C:\x"]}), c, exe);
        assert_eq!(fora, json!({}));
    }
}
