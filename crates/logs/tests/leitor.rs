use ai_ecosystem_logs::classificar::{eh_nao_interativa, pai_do_fork};
use ai_ecosystem_logs::localizador::{InfoSessaoJson, Localizador};
use ai_ecosystem_logs::transcript::{
    analisar_chunk, analisar_texto, EstadoTranscript, OpcoesTranscript,
};

fn linha_usuario(texto: &str, extra: Option<serde_json::Value>) -> String {
    let mut obj = serde_json::json!({
        "type": "user",
        "timestamp": "2026-10-21T15:00:00.000Z",
        "sessionId": "s1",
        "message": {
            "role": "user",
            "content": [{ "type": "text", "text": texto }]
        }
    });
    if let Some(extra_val) = extra {
        if let Some(map) = extra_val.as_object() {
            for (k, v) in map {
                obj[k] = v.clone();
            }
        }
    }
    format!("{}\n", serde_json::to_string(&obj).unwrap())
}

fn linha_assistente(texto: &str) -> String {
    let obj = serde_json::json!({
        "type": "assistant",
        "timestamp": "2026-10-21T15:00:30.000Z",
        "message": {
            "role": "assistant",
            "stop_reason": "end_turn",
            "content": [{ "type": "text", "text": texto }]
        }
    });
    format!("{}\n", serde_json::to_string(&obj).unwrap())
}

fn linha_assistente_tool(nome: &str, input: serde_json::Value, stop_reason: &str) -> String {
    let obj = serde_json::json!({
        "type": "assistant",
        "timestamp": "2026-10-21T15:00:30.000Z",
        "message": {
            "role": "assistant",
            "stop_reason": stop_reason,
            "content": [{
                "type": "tool_use",
                "id": "tool_1",
                "name": nome,
                "input": input
            }]
        }
    });
    format!("{}\n", serde_json::to_string(&obj).unwrap())
}

fn linha_custom_title(titulo: &str) -> String {
    let obj = serde_json::json!({
        "type": "custom-title",
        "customTitle": titulo
    });
    format!("{}\n", serde_json::to_string(&obj).unwrap())
}

fn linha_ruido(tipo: &str, campo: &str, valor: serde_json::Value) -> String {
    let mut obj = serde_json::json!({
        "type": tipo,
        "timestamp": "2026-10-21T15:00:10.000Z"
    });
    obj[campo] = valor;
    format!("{}\n", serde_json::to_string(&obj).unwrap())
}

#[test]
fn ignora_linhas_de_ruido() {
    let base = format!(
        "{}{}{}{}",
        linha_usuario("Quero um log", None),
        linha_assistente("ok"),
        linha_usuario("Outro pedido", None),
        linha_assistente("feito")
    );
    let ruido = format!(
        "{}{}{}",
        linha_ruido(
            "progress",
            "data",
            serde_json::json!({ "big": "x".repeat(500) })
        ),
        linha_ruido(
            "attachment",
            "attachment",
            serde_json::json!({ "type": "hook" })
        ),
        linha_ruido(
            "file-history-snapshot",
            "snapshot",
            serde_json::json!({ "files": ["a", "b"] })
        )
    );
    let texto_com_ruido = format!("{}{}{}", ruido, base, ruido);
    let opcoes = OpcoesTranscript::default();
    let res_com_ruido = analisar_texto(&texto_com_ruido, &opcoes);
    let res_base = analisar_texto(&base, &opcoes);

    assert_eq!(res_com_ruido.turnos, res_base.turnos);
    assert_eq!(res_com_ruido.turnos.len(), 2);
    assert_eq!(res_com_ruido.turnos[0].texto_usuario, "Quero um log");
    assert_eq!(res_com_ruido.turnos[1].texto_usuario, "Outro pedido");
}

#[test]
fn ignora_resultado_de_ferramenta() {
    let tool_result = serde_json::json!({
        "type": "user",
        "timestamp": "2026-10-21T15:00:05.000Z",
        "message": {
            "content": [{ "type": "tool_result", "content": "{\"type\":\"user\"}" }]
        }
    });
    let tool_result_str = format!("{}\n", serde_json::to_string(&tool_result).unwrap());
    let texto = format!(
        "{}{}{}",
        linha_usuario("Pedido", None),
        tool_result_str,
        linha_assistente("ok")
    );
    let res = analisar_texto(&texto, &OpcoesTranscript::default());
    let textos: Vec<&str> = res
        .turnos
        .iter()
        .map(|t| t.texto_usuario.as_str())
        .collect();
    assert_eq!(textos, vec!["Pedido"]);
}

#[test]
fn tira_system_reminder() {
    let texto = format!(
        "{}{}",
        linha_usuario(
            "<system-reminder>lembrete importante</system-reminder>Pedido real<system-reminder>sem fim...",
            None
        ),
        linha_assistente("ok")
    );
    let res = analisar_texto(&texto, &OpcoesTranscript::default());
    assert_eq!(res.turnos.len(), 1);
    assert_eq!(res.turnos[0].texto_usuario, "Pedido real");
}

#[test]
fn descarta_interrupcao_e_resumo() {
    let texto = format!(
        "{}{}{}{}{}{}{}{}{}{}",
        linha_usuario("Quero um log", None),
        linha_assistente("ok"),
        linha_usuario(
            "Base directory for this skill: C:/x\n\n# Skill",
            Some(serde_json::json!({ "isMeta": true }))
        ),
        linha_assistente("seguindo a skill"),
        linha_usuario(
            "This session is being continued... resumo longo",
            Some(
                serde_json::json!({ "isCompactSummary": true, "isVisibleInTranscriptOnly": true })
            )
        ),
        linha_assistente("seguindo"),
        linha_usuario("[Request interrupted by user for tool use]", None),
        linha_usuario("[Request interrupted by user]", None),
        linha_usuario("Segue", None),
        linha_assistente("ok2")
    );
    let res = analisar_texto(&texto, &OpcoesTranscript::default());
    let textos: Vec<&str> = res
        .turnos
        .iter()
        .map(|t| t.texto_usuario.as_str())
        .collect();
    assert_eq!(textos, vec!["Quero um log", "Segue"]);
}

#[test]
fn slash_command_vira_texto() {
    let with_args = "<command-message>plano</command-message>\n<command-name>/plano</command-name>\n<command-args>gera isso</command-args>";
    let no_args = "<command-message>clear</command-message>\n<command-name>clear</command-name>\n<command-args></command-args>";
    let texto = format!(
        "{}{}{}{}",
        linha_usuario(with_args, None),
        linha_assistente("ok"),
        linha_usuario(no_args, None),
        linha_assistente("ok2")
    );
    let res = analisar_texto(&texto, &OpcoesTranscript::default());
    let textos: Vec<&str> = res
        .turnos
        .iter()
        .map(|t| t.texto_usuario.as_str())
        .collect();
    assert_eq!(textos, vec!["/plano gera isso", "/clear"]);
}

#[test]
fn junta_prompts_sem_resposta() {
    let texto = format!(
        "{}{}{}",
        linha_usuario("Primeiro pedido", None),
        linha_usuario("Complemento do pedido", None),
        linha_assistente("Resposta final")
    );
    let res = analisar_texto(&texto, &OpcoesTranscript::default());
    assert_eq!(res.turnos.len(), 1);
    assert_eq!(
        res.turnos[0].texto_usuario,
        "Primeiro pedido\nComplemento do pedido"
    );
    assert_eq!(res.turnos[0].textos_assistente, vec!["Resposta final"]);
}

#[test]
fn turno_incompleto_marcado() {
    let texto1 = format!(
        "{}{}",
        linha_usuario("Execute algo", None),
        linha_assistente_tool(
            "Bash",
            serde_json::json!({ "command": "echo 1" }),
            "tool_use"
        )
    );
    let res1 = analisar_texto(&texto1, &OpcoesTranscript::default());
    assert_eq!(res1.turnos.len(), 1);
    assert!(!res1.turnos[0].completo);

    let texto2 = format!(
        "{}{}{}",
        texto1,
        linha_usuario("Segundo turno", None),
        linha_assistente("Feito")
    );
    let res2 = analisar_texto(&texto2, &OpcoesTranscript::default());
    assert_eq!(res2.turnos.len(), 2);
    assert!(res2.turnos[0].completo);
    assert!(res2.turnos[1].completo);
}

#[test]
fn parser_incremental_com_linha_parcial() {
    let texto_completo = format!(
        "{}{}{}{}",
        linha_usuario("Primeiro pedido", None),
        linha_assistente("Resposta 1"),
        linha_usuario("Segundo pedido longo", None),
        linha_assistente("Resposta 2")
    );
    let opcoes = OpcoesTranscript::default();
    let esperado = analisar_texto(&texto_completo, &opcoes);

    let meio = texto_completo.len() / 2;
    let ponto_corte = texto_completo
        .char_indices()
        .map(|(i, _)| i)
        .find(|&i| i >= meio)
        .unwrap();
    let parte1 = &texto_completo[..ponto_corte];
    let parte2 = &texto_completo[ponto_corte..];

    let mut estado = EstadoTranscript::default();
    analisar_chunk(&mut estado, parte1, &opcoes);
    assert!(!estado.resto.is_empty());
    analisar_chunk(&mut estado, parte2, &opcoes);
    assert!(estado.resto.is_empty());

    assert_eq!(estado.turnos, esperado.turnos);
}

#[test]
fn cwd_e_titulo_customizado() {
    let texto = format!(
        "{}{}{}{}",
        linha_usuario("Oi", Some(serde_json::json!({ "cwd": "C:/Dev/MeuApp" }))),
        linha_assistente("Olá"),
        linha_custom_title("Título Inicial"),
        linha_custom_title("Título Atualizado")
    );
    let res = analisar_texto(&texto, &OpcoesTranscript::default());
    assert_eq!(res.cwd, Some("C:/Dev/MeuApp".to_string()));
    assert_eq!(
        res.titulo_customizado,
        Some("Título Atualizado".to_string())
    );
}

#[test]
fn ids_de_sessao_em_ordem() {
    let texto = format!(
        "{}{}{}{}",
        linha_usuario("Oi", Some(serde_json::json!({ "sessionId": "sess-pai" }))),
        linha_assistente("Olá"),
        linha_usuario(
            "Seguindo",
            Some(serde_json::json!({ "sessionId": "sess-filho" }))
        ),
        linha_usuario(
            "Interno",
            Some(serde_json::json!({ "sessionId": "sess-outro", "isSidechain": true }))
        )
    );
    let res = analisar_texto(&texto, &OpcoesTranscript::default());
    assert_eq!(res.ids_sessao, vec!["sess-pai", "sess-filho"]);
}

#[test]
fn fork_pai_pelo_id_anterior() {
    let ids = vec!["a".to_string(), "b".to_string(), "c".to_string()];
    assert_eq!(pai_do_fork(&ids, "c"), Some("b".to_string()));
    assert_eq!(pai_do_fork(&ids, "b"), Some("a".to_string()));
    assert_eq!(pai_do_fork(&ids, "a"), None);
    assert_eq!(pai_do_fork(&ids, "inexistente"), None);

    let ids_unico = vec!["a".to_string()];
    assert_eq!(pai_do_fork(&ids_unico, "a"), None);

    let ids_vazio: Vec<String> = Vec::new();
    assert_eq!(pai_do_fork(&ids_vazio, "a"), None);
}

#[test]
fn sessao_sdk_e_nao_interativa() {
    let est1 = EstadoTranscript {
        entrypoint: Some("sdk-cli".to_string()),
        ..Default::default()
    };
    assert!(eh_nao_interativa(&est1, None));

    let est1_upper = EstadoTranscript {
        entrypoint: Some("SDK_RUNNER".to_string()),
        ..Default::default()
    };
    assert!(eh_nao_interativa(&est1_upper, None));

    let est2 = EstadoTranscript {
        prompt_source: Some("sdk".to_string()),
        ..Default::default()
    };
    assert!(eh_nao_interativa(&est2, None));

    let est3 = EstadoTranscript {
        turn_origin: Some("SDK".to_string()),
        ..Default::default()
    };
    assert!(eh_nao_interativa(&est3, None));

    let est_neutro = EstadoTranscript::default();
    let sessao_batch = InfoSessaoJson {
        session_id: "s1".to_string(),
        host_session_id: None,
        nome: None,
        nome_origem: None,
        cwd: None,
        tipo: Some("batch".to_string()),
    };
    assert!(eh_nao_interativa(&est_neutro, Some(&sessao_batch)));

    let est_desktop_sdk = EstadoTranscript {
        entrypoint: Some("claude-desktop".to_string()),
        prompt_source: Some("sdk".to_string()),
        turn_origin: Some("sdk".to_string()),
        ..Default::default()
    };
    assert!(eh_nao_interativa(&est_desktop_sdk, None));
}

#[test]
fn sessao_humana_e_interativa() {
    let est_vazio = EstadoTranscript::default();
    assert!(!eh_nao_interativa(&est_vazio, None));

    let est_desktop = EstadoTranscript {
        entrypoint: Some("claude-desktop".to_string()),
        ..Default::default()
    };
    let sessao_interativa = InfoSessaoJson {
        session_id: "s1".to_string(),
        host_session_id: None,
        nome: None,
        nome_origem: None,
        cwd: None,
        tipo: Some("interactive".to_string()),
    };
    assert!(!eh_nao_interativa(&est_desktop, Some(&sessao_interativa)));

    let est_desktop_real = EstadoTranscript {
        entrypoint: Some("claude-desktop".to_string()),
        prompt_source: Some("sdk".to_string()),
        turn_origin: Some("human".to_string()),
        ..Default::default()
    };
    assert!(!eh_nao_interativa(&est_desktop_real, None));
}

#[test]
fn localiza_transcripts_e_subagentes() {
    let tmp = tempfile::tempdir().unwrap();
    let claude_home = tmp.path();
    let proj_dir = claude_home.join("projects").join("meu_projeto");
    std::fs::create_dir_all(&proj_dir).unwrap();

    let transcript_path = proj_dir.join("sess_100.jsonl");
    std::fs::write(
        &transcript_path,
        "{\"type\":\"user\",\"message\":{\"content\":\"oi\"}}\n",
    )
    .unwrap();

    let subagents_dir = proj_dir.join("sess_100").join("subagents");
    std::fs::create_dir_all(&subagents_dir).unwrap();

    let sub_agent_path = subagents_dir.join("agent-sub123.jsonl");
    std::fs::write(
        &sub_agent_path,
        "{\"type\":\"user\",\"message\":{\"content\":\"tarefa sub\"}}\n",
    )
    .unwrap();

    let sub_meta_path = subagents_dir.join("agent-sub123.meta.json");
    let meta_json = serde_json::json!({
        "agentType": "Explore",
        "description": "Explorar código",
        "model": "claude-3-sonnet",
        "finished": true
    });
    std::fs::write(&sub_meta_path, serde_json::to_string(&meta_json).unwrap()).unwrap();

    let localizador = Localizador::novo(claude_home.to_path_buf());

    let transcripts = localizador.listar_transcripts();
    assert_eq!(transcripts.len(), 1);
    assert_eq!(transcripts[0].id, "sess_100");
    assert_eq!(transcripts[0].caminho, transcript_path);

    let achei = localizador.caminho_transcript("sess_100");
    assert_eq!(achei, Some(transcript_path.clone()));
    let nao_achei = localizador.caminho_transcript("sess_inexistente");
    assert_eq!(nao_achei, None);

    let subagentes = localizador.listar_subagentes(&transcript_path);
    assert_eq!(subagentes.len(), 1);
    assert_eq!(subagentes[0].id_agente, "sub123");
    assert_eq!(subagentes[0].tipo, Some("Explore".to_string()));
    assert_eq!(subagentes[0].descricao, Some("Explorar código".to_string()));
    assert_eq!(subagentes[0].modelo, Some("claude-3-sonnet".to_string()));
    assert!(subagentes[0].concluido);
}

#[test]
fn subagente_so_se_finished() {
    let tmp = tempfile::tempdir().unwrap();
    let claude_home = tmp.path();
    let proj_dir = claude_home.join("projects").join("proj");
    let transcript_path = proj_dir.join("sess_200.jsonl");
    let subagents_dir = proj_dir.join("sess_200").join("subagents");
    std::fs::create_dir_all(&subagents_dir).unwrap();
    std::fs::write(&transcript_path, "").unwrap();

    let sub1_path = subagents_dir.join("agent-sub1.jsonl");
    let meta1_path = subagents_dir.join("agent-sub1.meta.json");
    std::fs::write(&sub1_path, "").unwrap();
    std::fs::write(&meta1_path, "{\"finished\": true}").unwrap();

    let sub2_path = subagents_dir.join("agent-sub2.jsonl");
    let meta2_path = subagents_dir.join("agent-sub2.meta.json");
    std::fs::write(&sub2_path, "").unwrap();
    std::fs::write(&meta2_path, "{\"finished\": false}").unwrap();

    let sub3_path = subagents_dir.join("agent-sub3.jsonl");
    std::fs::write(&sub3_path, "").unwrap();

    let localizador = Localizador::novo(claude_home.to_path_buf());
    let subs = localizador.listar_subagentes(&transcript_path);
    assert_eq!(subs.len(), 3);

    let s1 = subs.iter().find(|s| s.id_agente == "sub1").unwrap();
    assert!(s1.concluido);

    let s2 = subs.iter().find(|s| s.id_agente == "sub2").unwrap();
    assert!(!s2.concluido);

    let s3 = subs.iter().find(|s| s.id_agente == "sub3").unwrap();
    assert!(!s3.concluido);
}

#[test]
fn le_sessions_json() {
    let tmp = tempfile::tempdir().unwrap();
    let claude_home = tmp.path();
    let sessions_dir = claude_home.join("sessions");
    std::fs::create_dir_all(&sessions_dir).unwrap();

    let sess_path = sessions_dir.join("sess_xyz.json");
    let conteudo_json = "\u{feff}".to_string()
        + &serde_json::to_string(&serde_json::json!({
            "sessionId": "sess_xyz",
            "hostSessionId": "host_123",
            "name": "Sessão Teste",
            "nameSource": "user",
            "cwd": "C:/Projetos/App",
            "kind": "interactive"
        }))
        .unwrap();
    std::fs::write(&sess_path, conteudo_json).unwrap();

    let localizador = Localizador::novo(claude_home.to_path_buf());
    let info = localizador
        .ler_sessao_json("sess_xyz")
        .expect("deve encontrar a sessao");

    assert_eq!(info.session_id, "sess_xyz");
    assert_eq!(info.host_session_id, Some("host_123".to_string()));
    assert_eq!(info.nome, Some("Sessão Teste".to_string()));
    assert_eq!(info.nome_origem, Some("user".to_string()));
    assert_eq!(info.cwd, Some("C:/Projetos/App".to_string()));
    assert_eq!(info.tipo, Some("interactive".to_string()));

    let inexistente = localizador.ler_sessao_json("sess_nao_existe");
    assert!(inexistente.is_none());
}
