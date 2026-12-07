//! Hook de logs (Claude Code e Grok Build): registra eventos `Stop` e `SessionEnd` no spool sem atrasar o agente.

use std::path::Path;

use ai_ecosystem_core::{pastas, spool};
use serde_json::Value;

use crate::protocolo::{AgenteHook, EntradaHook};

/// Eventos equivalentes do Claude Code que disparam gravação no spool.
const EVENTOS_CLAUDE: [&str; 2] = ["Stop", "SessionEnd"];
/// Eventos do Grok Build que disparam gravação no spool e seus equivalentes canônicos.
const EVENTOS_GROK: [(&str, &str); 2] = [("stop", "Stop"), ("sessionEnd", "SessionEnd")];

/// Normaliza e grava no spool eventos de fim de turno/sessão, sem nunca copiar o prompt.
pub fn executar(entrada: &EntradaHook, pasta_dados: &Path) {
    let nome = match entrada.hook_event_name.as_deref() {
        Some(n) => n,
        None => return,
    };

    let (evento, agente_spool, payload_normalizado) = match entrada.agente {
        AgenteHook::Claude => {
            if !EVENTOS_CLAUDE.contains(&nome) {
                return;
            }
            let Some(ev) = spool::de_entrada_do_hook(&entrada.bruto) else {
                return;
            };
            let _ = spool::gravar_evento(&pastas::pasta_spool(pasta_dados), &ev);
            return;
        }
        AgenteHook::Grok => {
            let Some((_, canonico)) = EVENTOS_GROK.iter().find(|(g, _)| *g == nome) else {
                return;
            };
            let Some(sessao) = entrada.sessao.as_deref() else {
                return;
            };
            // O transcript do Grok Build não traz tokens: o `stop` traz, e fica guardado para o relatório.
            if nome == "stop" {
                let _ = spool::registrar_uso_grok(pasta_dados, &entrada.bruto);
            }
            let cwd = entrada
                .bruto
                .get("workspace_roots")
                .and_then(|w| w.get(0))
                .and_then(Value::as_str)
                .or_else(|| entrada.bruto.get("cwd").and_then(Value::as_str));
            let mut obj = serde_json::json!({
                "evento": canonico,
                "sessao": sessao,
                "agente": "grok",
            });
            if let Some(mapa) = obj.as_object_mut() {
                if let Some(c) = cwd {
                    mapa.insert("cwd".into(), Value::String(c.to_string()));
                }
                if let Some(t) = &entrada.transcript_path {
                    mapa.insert("transcript_path".into(), Value::String(t.clone()));
                }
            }
            (*canonico, "grok", obj)
        }
        AgenteHook::Antigravity => return,
    };

    let _ = (evento, agente_spool);
    let Some(ev) = spool::de_entrada_do_hook(&payload_normalizado) else {
        return;
    };
    let _ = spool::gravar_evento(&pastas::pasta_spool(pasta_dados), &ev);
}

#[cfg(test)]
mod testes {
    use super::*;
    use serde_json::json;
    use std::fs;

    #[test]
    fn grok_grava_stop_e_session_end_com_o_agente() {
        let pasta = tempfile::tempdir().unwrap();
        let grok = |v: Value| EntradaHook::de_json(AgenteHook::Grok, v);
        executar(
            &grok(json!({
                "hook_event_name": "stop",
                "conversation_id": "c1",
                "workspace_roots": ["/c:/Users/Pessoa/Documents/Cofre"],
                "transcript_path": "C:/Users/x/.cursor/projects/p/agent-transcripts/c1/c1.jsonl",
                "cursor_version": "3.32.25",
                "input_tokens": 12,
                "output_tokens": 3,
                "prompt": "nao deve ir"
            })),
            pasta.path(),
        );
        executar(
            &grok(json!({"hook_event_name": "sessionEnd", "session_id": "c2"})),
            pasta.path(),
        );
        executar(
            &grok(json!({"hook_event_name": "preToolUse", "conversation_id": "c3"})),
            pasta.path(),
        );
        executar(&grok(json!({"hook_event_name": "stop"})), pasta.path());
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
        let claude = |v: Value| EntradaHook::de_json(AgenteHook::Claude, v);
        executar(
            &claude(json!({
                "hook_event_name": "Stop",
                "session_id": "s1",
                "cwd": "C:/Dev/app",
                "transcript_path": "C:/Dev/s1.jsonl",
                "prompt": "nao deve ir para o spool"
            })),
            pasta.path(),
        );
        executar(
            &claude(json!({
                "hook_event_name": "SessionEnd",
                "session_id": "s2"
            })),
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
        let claude = |v: Value| EntradaHook::de_json(AgenteHook::Claude, v);
        for evento in [
            "SessionStart",
            "UserPromptSubmit",
            "PreToolUse",
            "PostToolUse",
        ] {
            executar(
                &claude(json!({
                    "hook_event_name": evento,
                    "session_id": "s1"
                })),
                pasta.path(),
            );
        }
        executar(&claude(json!({ "hook_event_name": "Stop" })), pasta.path());
        executar(&claude(json!("lixo")), pasta.path());

        assert!(!pastas::pasta_spool(pasta.path()).exists());
    }
}
