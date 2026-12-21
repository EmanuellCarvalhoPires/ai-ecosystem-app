//! Hook de logs (Claude Code, Grok Build e Codex): registra eventos `Stop` e `SessionEnd` no spool
//! sem atrasar o agente. Para os 4 agentes (Antigravity incluso), grava também o evento leve do
//! Revisor em segundo plano (AIE-249): contadores de turnos e de chamadas de ferramenta, sem LLM.

use std::path::Path;

use ai_ecosystem_aprendizado::revisor::captura::{capturar, Captura};
use ai_ecosystem_core::{pastas, spool};
use serde_json::Value;

use crate::protocolo::{AgenteHook, EntradaHook};

/// Eventos equivalentes do Claude Code que disparam gravação no spool.
const EVENTOS_CLAUDE: [&str; 2] = ["Stop", "SessionEnd"];
/// Eventos do Codex que disparam gravação no spool (mesmos nomes do Claude Code).
const EVENTOS_CODEX: [&str; 2] = ["Stop", "SessionEnd"];
/// Eventos do Grok Build que disparam gravação no spool e seus equivalentes canônicos.
const EVENTOS_GROK: [(&str, &str); 2] = [("stop", "Stop"), ("sessionEnd", "SessionEnd")];

/// Evento canônico (`Stop` ou `SessionEnd`) do Revisor para o evento do agente.
fn evento_revisor(agente: AgenteHook, nome: &str) -> Option<&'static str> {
    match (agente, nome) {
        (AgenteHook::Claude | AgenteHook::Codex | AgenteHook::Antigravity, "Stop") => Some("Stop"),
        (AgenteHook::Claude | AgenteHook::Codex, "SessionEnd") => Some("SessionEnd"),
        (AgenteHook::Grok, "stop") => Some("Stop"),
        (AgenteHook::Grok, "sessionEnd") => Some("SessionEnd"),
        _ => None,
    }
}

/// Grava o evento leve do Revisor em segundo plano (contadores incrementais do transcript).
fn capturar_revisor(entrada: &EntradaHook, nome: &str, pasta_dados: &Path) {
    let Some(evento) = evento_revisor(entrada.agente, nome) else {
        return;
    };
    let Some(sessao) = entrada.sessao.as_deref() else {
        return;
    };
    let cwd = entrada
        .cwd
        .as_deref()
        .or_else(|| entrada.workspaces.first().map(String::as_str));
    let _ = capturar(
        pasta_dados,
        &Captura {
            agente: entrada.agente.id_chat_lateral(),
            evento,
            sessao,
            cwd,
            transcript_path: entrada.transcript_path.as_deref(),
        },
    );
}

/// Normaliza e grava no spool eventos de fim de turno/sessão, sem nunca copiar o prompt.
pub fn executar(entrada: &EntradaHook, pasta_dados: &Path) {
    let nome = match entrada.hook_event_name.as_deref() {
        Some(n) => n,
        None => return,
    };
    capturar_revisor(entrada, nome, pasta_dados);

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
        AgenteHook::Codex => {
            if !EVENTOS_CODEX.contains(&nome) {
                return;
            }
            let Some(sessao) = entrada.sessao.as_deref() else {
                return;
            };
            // Só os campos do evento: nunca o prompt nem a última resposta do assistente.
            let mut obj = serde_json::json!({
                "evento": nome,
                "sessao": sessao,
                "agente": "codex",
            });
            if let Some(mapa) = obj.as_object_mut() {
                if let Some(c) = &entrada.cwd {
                    mapa.insert("cwd".into(), Value::String(c.clone()));
                }
                if let Some(t) = &entrada.transcript_path {
                    mapa.insert("transcript_path".into(), Value::String(t.clone()));
                }
            }
            (nome, "codex", obj)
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
    fn codex_grava_stop_com_o_agente_sem_a_resposta() {
        let pasta = tempfile::tempdir().unwrap();
        let codex = |v: Value| EntradaHook::de_json(AgenteHook::Codex, v);
        executar(
            &codex(json!({
                "hook_event_name": "Stop",
                "session_id": "019b-codex",
                "cwd": "C:/Users/Pessoa/Documents/Cofre",
                "transcript_path": "C:/Users/Pessoa/.codex/sessions/2026/12/21/rollout-x.jsonl",
                "turn_id": "t1",
                "last_assistant_message": "resposta que nao vai",
                "stop_hook_active": false
            })),
            pasta.path(),
        );
        executar(
            &codex(json!({"hook_event_name": "SessionStart", "session_id": "s2"})),
            pasta.path(),
        );
        let spool = pastas::pasta_spool(pasta.path());
        let eventos: Vec<spool::EventoSpool> = fs::read_dir(&spool)
            .unwrap()
            .map(|e| {
                let conteudo = fs::read_to_string(e.unwrap().path()).unwrap();
                assert!(!conteudo.contains("resposta que nao vai"));
                serde_json::from_str(&conteudo).unwrap()
            })
            .collect();
        assert_eq!(eventos.len(), 1);
        assert_eq!(eventos[0].evento, "Stop");
        assert_eq!(eventos[0].sessao, "019b-codex");
        assert_eq!(eventos[0].agente.as_deref(), Some("codex"));
        assert!(eventos[0].transcript_path.is_some());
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
    fn revisor_captura_os_quatro_agentes_com_contadores() {
        use ai_ecosystem_aprendizado::revisor::captura::pasta_spool;
        let pasta = tempfile::tempdir().unwrap();
        let transcript = pasta.path().join("t.jsonl");
        fs::write(
            &transcript,
            "{\"type\":\"assistant\",\"message\":{\"content\":[{\"type\":\"tool_use\",\"name\":\"Bash\"}]}}\n",
        )
        .unwrap();
        let t = transcript.display().to_string();
        let casos = [
            (
                AgenteHook::Claude,
                json!({"hook_event_name": "Stop", "session_id": "c1", "transcript_path": t}),
            ),
            (
                AgenteHook::Codex,
                json!({"hook_event_name": "Stop", "session_id": "x1"}),
            ),
            (
                AgenteHook::Grok,
                json!({"hook_event_name": "sessionEnd", "conversation_id": "g1"}),
            ),
            (
                AgenteHook::Antigravity,
                json!({"hookEventName": "Stop", "conversationId": "a1", "transcriptPath": t, "workspacePaths": ["C:/Dev/app"], "terminationReason": "NO_TOOL_CALL"}),
            ),
            (
                AgenteHook::Antigravity,
                json!({"hookEventName": "PreToolUse", "conversationId": "a2"}),
            ),
        ];
        for (agente, valor) in casos {
            executar(&EntradaHook::de_json(agente, valor), pasta.path());
        }
        let mut eventos: Vec<Value> = fs::read_dir(pasta_spool(pasta.path()))
            .unwrap()
            .map(|e| serde_json::from_str(&fs::read_to_string(e.unwrap().path()).unwrap()).unwrap())
            .collect();
        eventos.sort_by_key(|e| e["sessao"].as_str().unwrap().to_string());
        let sessoes: Vec<&str> = eventos
            .iter()
            .map(|e| e["sessao"].as_str().unwrap())
            .collect();
        assert_eq!(sessoes, vec!["a1", "c1", "g1", "x1"]);
        assert_eq!(eventos[0]["agente"], "antigravity");
        assert_eq!(eventos[0]["cwd"], "C:/Dev/app");
        assert_eq!(eventos[1]["ferramentas"], 1);
        assert_eq!(eventos[1]["turnos"], 1);
        assert_eq!(eventos[2]["fim_sessao"], true);
        // O Antigravity não ganha evento no spool de logs (só o do Revisor).
        let logs = pastas::pasta_spool(pasta.path());
        let nomes: Vec<String> = fs::read_dir(&logs)
            .map(|l| {
                l.map(|e| fs::read_to_string(e.unwrap().path()).unwrap())
                    .collect()
            })
            .unwrap_or_default();
        assert!(nomes.iter().all(|c| !c.contains("\"a1\"")));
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
