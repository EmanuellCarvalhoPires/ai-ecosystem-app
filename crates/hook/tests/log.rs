//! Testes de ponta a ponta do subcomando `claude log` do binário `ai-ecosystem-hook`.
//! Tudo roda em pastas temporárias via `AI_ECOSYSTEM_DADOS`.

use std::fs;
use std::io::Write;
use std::path::PathBuf;
use std::process::{Command, Stdio};

use ai_ecosystem_core::pastas;
use ai_ecosystem_core::spool::EventoSpool;
use serde_json::{json, Value};
use tempfile::TempDir;

fn rodar_log(dados: &TempDir, entrada: &[u8]) -> (Option<i32>, Vec<u8>) {
    let mut filho = Command::new(env!("CARGO_BIN_EXE_ai-ecosystem-hook"))
        .args(["claude", "log"])
        .env("AI_ECOSYSTEM_DADOS", dados.path())
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    filho.stdin.take().unwrap().write_all(entrada).unwrap();
    let saida = filho.wait_with_output().unwrap();
    (saida.status.code(), saida.stdout)
}

fn arquivos_spool(dados: &TempDir) -> Vec<PathBuf> {
    let spool = pastas::pasta_spool(dados.path());
    let Ok(entradas) = fs::read_dir(spool) else {
        return Vec::new();
    };
    let mut caminhos: Vec<PathBuf> = entradas.filter_map(|e| e.ok()).map(|e| e.path()).collect();
    caminhos.sort();
    caminhos
}

#[test]
fn hook_log_grava_evento_no_spool() {
    let dados = TempDir::new().unwrap();
    let entrada_stop = json!({
        "hook_event_name": "Stop",
        "session_id": "sess-abc",
        "cwd": "C:/Dev/repo",
        "transcript_path": "C:/Dev/sess-abc.jsonl",
        "prompt": "prompt sensível não deve ser gravado"
    })
    .to_string();
    let (codigo, stdout) = rodar_log(&dados, entrada_stop.as_bytes());
    assert_eq!(codigo, Some(0));
    assert!(stdout.is_empty());

    let entrada_fim = json!({
        "hook_event_name": "SessionEnd",
        "session_id": "sess-xyz",
        "cwd": "C:/Dev/repo"
    })
    .to_string();
    let (codigo_fim, stdout_fim) = rodar_log(&dados, entrada_fim.as_bytes());
    assert_eq!(codigo_fim, Some(0));
    assert!(stdout_fim.is_empty());

    let arquivos = arquivos_spool(&dados);
    assert_eq!(arquivos.len(), 2, "{arquivos:?}");
    for caminho in &arquivos {
        let nome = caminho.file_name().unwrap().to_string_lossy();
        assert!(!nome.ends_with(".tmp"));
        let (ms, resto) = nome.split_once('-').unwrap();
        assert_eq!(ms.len(), 15);
        assert!(ms.chars().all(|c| c.is_ascii_digit()));
        let hex = resto.strip_suffix(".json").unwrap();
        assert_eq!(hex.len(), 6);
        assert!(hex.chars().all(|c| c.is_ascii_hexdigit()));

        let bruto = fs::read_to_string(caminho).unwrap();
        assert!(!bruto.contains("prompt"));
        assert!(!bruto.contains("sensível"));
        let valor: Value = serde_json::from_str(&bruto).unwrap();
        let obj = valor.as_object().unwrap();
        assert!(!obj.contains_key("prompt"));
    }

    let primeiro: EventoSpool =
        serde_json::from_str(&fs::read_to_string(&arquivos[0]).unwrap()).unwrap();
    let segundo: EventoSpool =
        serde_json::from_str(&fs::read_to_string(&arquivos[1]).unwrap()).unwrap();
    let eventos = [primeiro, segundo];
    assert!(eventos.iter().any(|e| {
        e.evento == "Stop"
            && e.sessao == "sess-abc"
            && e.cwd.as_deref() == Some("C:/Dev/repo")
            && e.transcript_path.as_deref() == Some("C:/Dev/sess-abc.jsonl")
            && !e.recebido_em.is_empty()
    }));
    assert!(eventos
        .iter()
        .any(|e| e.evento == "SessionEnd" && e.sessao == "sess-xyz"));
}

#[test]
fn hook_log_ignora_outros_eventos() {
    let dados = TempDir::new().unwrap();
    for evento in [
        "SessionStart",
        "UserPromptSubmit",
        "PreToolUse",
        "PostToolUse",
    ] {
        let payload = json!({
            "hook_event_name": evento,
            "session_id": "sess-1",
            "cwd": "C:/Dev/repo"
        })
        .to_string();
        let (codigo, stdout) = rodar_log(&dados, payload.as_bytes());
        assert_eq!(codigo, Some(0));
        assert!(stdout.is_empty());
    }
    assert!(arquivos_spool(&dados).is_empty());
}

#[test]
fn hook_log_sai_zero_com_entrada_invalida() {
    let dados = TempDir::new().unwrap();
    let invalidos: [&[u8]; 6] = [
        b"isto nao e json",
        b"",
        b"{}",
        b"[1, 2, 3]",
        br#"{"hook_event_name":"Stop"}"#,
        &[0xFF, 0xFE, 0x00],
    ];
    for entrada in invalidos {
        let (codigo, stdout) = rodar_log(&dados, entrada);
        assert_eq!(codigo, Some(0));
        assert!(stdout.is_empty());
    }
    assert!(arquivos_spool(&dados).is_empty());
}

#[test]
fn hook_log_nao_imprime_nada() {
    let dados = TempDir::new().unwrap();
    let com_bom = format!(
        "\u{feff}{}",
        json!({
            "hook_event_name": "Stop",
            "session_id": "sess-bom"
        })
    );
    let entradas = [
        com_bom,
        json!({"hook_event_name": "SessionEnd", "session_id": "sess-fim"}).to_string(),
        json!({"hook_event_name": "SessionStart", "session_id": "sess-ini"}).to_string(),
        "{ quebrado".to_string(),
    ];
    for entrada in entradas {
        let (codigo, stdout) = rodar_log(&dados, entrada.as_bytes());
        assert_eq!(codigo, Some(0));
        assert_eq!(stdout, b"");
    }

    let arquivos = arquivos_spool(&dados);
    assert_eq!(arquivos.len(), 2);
}
