//! Hook de logs do Claude Code: registra eventos `Stop` e `SessionEnd` no spool sem atrasar o agente.

use std::path::Path;

use ai_ecosystem_core::{pastas, spool};
use serde_json::Value;

/// Eventos do Claude Code que disparam gravação no spool de logs.
const EVENTOS_ACEITOS: [&str; 2] = ["Stop", "SessionEnd"];

/// Extrai o evento da entrada JSON e grava no spool quando for `Stop` ou `SessionEnd`.
///
/// Falhas de leitura, campos ausentes ou erro de disco são ignorados silenciosamente.
pub fn executar(entrada: &Value, pasta_dados: &Path) {
    let Some(evento) = spool::de_entrada_do_hook(entrada) else {
        return;
    };
    if !EVENTOS_ACEITOS.contains(&evento.evento.as_str()) {
        return;
    }
    let _ = spool::gravar_evento(&pastas::pasta_spool(pasta_dados), &evento);
}

/// Eventos do Grok Build que disparam gravação no spool, com o nome equivalente do Claude Code.
const EVENTOS_GROK: [(&str, &str); 2] = [("stop", "Stop"), ("sessionEnd", "SessionEnd")];

/// Log do Grok Build: grava `stop` e `sessionEnd` no spool como `Stop` e `SessionEnd`, com o
/// agente `grok`, a conversa (`conversation_id` ou `session_id`), o `transcript_path` e a primeira
/// pasta do workspace como `cwd`. Nunca copia o prompt.
pub fn executar_grok(entrada: &Value, pasta_dados: &Path) {
    let Some(nome) = entrada.get("hook_event_name").and_then(Value::as_str) else {
        return;
    };
    let Some((_, evento)) = EVENTOS_GROK.iter().find(|(grok, _)| *grok == nome) else {
        return;
    };
    let sessao = entrada
        .get("conversation_id")
        .or_else(|| entrada.get("session_id"))
        .and_then(Value::as_str)
        .filter(|s| !s.trim().is_empty());
    let Some(sessao) = sessao else {
        return;
    };
    let cwd = entrada
        .get("workspace_roots")
        .and_then(|w| w.get(0))
        .and_then(Value::as_str)
        .or_else(|| entrada.get("cwd").and_then(Value::as_str));
    let mut normalizada = serde_json::json!({
        "evento": evento,
        "sessao": sessao,
        "agente": "grok",
    });
    if let Some(obj) = normalizada.as_object_mut() {
        if let Some(cwd) = cwd {
            obj.insert("cwd".into(), Value::String(cwd.to_string()));
        }
        if let Some(t) = entrada.get("transcript_path").and_then(Value::as_str) {
            obj.insert("transcript_path".into(), Value::String(t.to_string()));
        }
    }
    // O transcript do Grok Build não traz tokens: o `stop` traz, e fica guardado para o relatório.
    if nome == "stop" {
        let _ = spool::registrar_uso_grok(pasta_dados, entrada);
    }
    let Some(evento) = spool::de_entrada_do_hook(&normalizada) else {
        return;
    };
    let _ = spool::gravar_evento(&pastas::pasta_spool(pasta_dados), &evento);
}

#[cfg(test)]
mod testes {
    use super::*;
    use serde_json::json;
    use std::fs;

    #[test]
    fn grok_grava_stop_e_session_end_com_o_agente() {
        let pasta = tempfile::tempdir().unwrap();
        executar_grok(
            &json!({
                "hook_event_name": "stop",
                "conversation_id": "c1",
                "workspace_roots": ["/c:/Users/Pessoa/Documents/Cofre"],
                "transcript_path": "C:/Users/x/.cursor/projects/p/agent-transcripts/c1/c1.jsonl",
                "cursor_version": "3.32.25",
                "input_tokens": 12,
                "output_tokens": 3,
                "prompt": "nao deve ir"
            }),
            pasta.path(),
        );
        executar_grok(
            &json!({"hook_event_name": "sessionEnd", "session_id": "c2"}),
            pasta.path(),
        );
        executar_grok(
            &json!({"hook_event_name": "preToolUse", "conversation_id": "c3"}),
            pasta.path(),
        );
        executar_grok(&json!({"hook_event_name": "stop"}), pasta.path());
        let spool = pastas::pasta_spool(pasta.path());
        let mut eventos: Vec<spool::EventoSpool> = fs::read_dir(&spool)
            .unwrap()
            .map(|e| {
                let conteudo = fs::read_to_string(e.unwrap().path()).unwrap();
                assert!(!conteudo.contains("nao deve ir"));
                serde_json::from_str(&conteudo).unwrap()
            })
            .collect();
        eventos.sort_by(|a, b| a.sessao.cmp(&b.sessao));
        assert_eq!(eventos.len(), 2);
        assert_eq!(eventos[0].evento, "Stop");
        assert_eq!(eventos[0].agente.as_deref(), Some("grok"));
        assert_eq!(
            eventos[0].cwd.as_deref(),
            Some("/c:/Users/Pessoa/Documents/Cofre")
        );
        assert!(eventos[0].transcript_path.is_some());
        assert_eq!(eventos[1].evento, "SessionEnd");
        assert_eq!(eventos[1].sessao, "c2");
        let usos = spool::ler_uso_grok(pasta.path(), "c1");
        assert_eq!(usos.len(), 1);
        assert_eq!(usos[0].entrada, 12);
    }

    #[test]
    fn grava_stop_e_session_end_sem_prompt() {
        let pasta = tempfile::tempdir().unwrap();
        executar(
            &json!({
                "hook_event_name": "Stop",
                "session_id": "s1",
                "cwd": "C:/Dev/app",
                "transcript_path": "C:/Dev/s1.jsonl",
                "prompt": "nao deve ir para o spool"
            }),
            pasta.path(),
        );
        executar(
            &json!({
                "hook_event_name": "SessionEnd",
                "session_id": "s2"
            }),
            pasta.path(),
        );

        let spool = pastas::pasta_spool(pasta.path());
        let mut eventos: Vec<spool::EventoSpool> = fs::read_dir(&spool)
            .unwrap()
            .map(|e| {
                let conteudo = fs::read_to_string(e.unwrap().path()).unwrap();
                assert!(!conteudo.contains("prompt"));
                serde_json::from_str(&conteudo).unwrap()
            })
            .collect();
        eventos.sort_by(|a, b| a.sessao.cmp(&b.sessao));

        assert_eq!(eventos.len(), 2);
        assert_eq!(eventos[0].evento, "Stop");
        assert_eq!(eventos[0].sessao, "s1");
        assert_eq!(eventos[1].evento, "SessionEnd");
        assert_eq!(eventos[1].sessao, "s2");
    }

    #[test]
    fn ignora_outros_eventos_e_entradas_incompletas() {
        let pasta = tempfile::tempdir().unwrap();
        for evento in [
            "SessionStart",
            "UserPromptSubmit",
            "PreToolUse",
            "PostToolUse",
        ] {
            executar(
                &json!({
                    "hook_event_name": evento,
                    "session_id": "s1"
                }),
                pasta.path(),
            );
        }
        executar(&json!({ "hook_event_name": "Stop" }), pasta.path());
        executar(&json!("lixo"), pasta.path());

        assert!(!pastas::pasta_spool(pasta.path()).exists());
    }
}
