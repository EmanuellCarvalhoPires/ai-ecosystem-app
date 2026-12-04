//! Testes do hook de configuração inicial (AIE-55), ponta a ponta, com pastas temporárias
//! (nunca tocam nos dados, no cofre nem nos arquivos dos agentes reais).

use std::fs;
use std::io::Write;
use std::path::Path;
use std::process::{Command, Stdio};

use serde_json::{json, Value};
use tempfile::TempDir;

struct Ambiente {
    dados: TempDir,
    cofre: TempDir,
}

fn ambiente() -> Ambiente {
    let dados = tempfile::tempdir().unwrap();
    let cofre = tempfile::tempdir().unwrap();
    let config = json!({
        "versao": 1,
        "pasta_cofre": cofre.path(),
        "porta": 28457,
        "senha_hash": "x",
        "retencao_dias": 90
    });
    fs::write(dados.path().join("config.json"), config.to_string()).unwrap();
    Ambiente { dados, cofre }
}

fn rodar(amb: &Ambiente, args: &[&str], entrada: &str) -> (Option<i32>, String) {
    let mut filho = Command::new(env!("CARGO_BIN_EXE_ai-ecosystem-hook"))
        .args(args)
        .env("AI_ECOSYSTEM_DADOS", amb.dados.path())
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .unwrap();
    filho
        .stdin
        .take()
        .unwrap()
        .write_all(entrada.as_bytes())
        .unwrap();
    let saida = filho.wait_with_output().unwrap();
    (
        saida.status.code(),
        String::from_utf8_lossy(&saida.stdout).into_owned(),
    )
}

fn prompt_claude(cofre: &Path, texto: &str) -> String {
    json!({
        "hook_event_name": "UserPromptSubmit",
        "session_id": "s1",
        "cwd": cofre,
        "prompt": texto
    })
    .to_string()
}

#[test]
fn claude_barra_sem_marcador_e_libera_com_marcador() {
    let amb = ambiente();
    let cofre = amb.cofre.path();
    let (codigo, saida) = rodar(
        &amb,
        &["claude", "configuracao"],
        &prompt_claude(cofre, "resume o ticket"),
    );
    assert_eq!(codigo, Some(0));
    let valor: Value = serde_json::from_str(saida.trim()).unwrap();
    assert_eq!(valor["decision"], "block", "{saida}");

    let (_, saida) = rodar(
        &amb,
        &["claude", "configuracao"],
        &prompt_claude(cofre, "/configurar-ai-ecosystem"),
    );
    let valor: Value = serde_json::from_str(saida.trim()).unwrap();
    assert!(valor.get("decision").is_none(), "{saida}");
    assert_eq!(
        valor["hookSpecificOutput"]["hookEventName"],
        "UserPromptSubmit"
    );

    // Com o marcador (o que `configuracao concluir` grava), o hook não diz nada. O `concluir` em si
    // é testado no núcleo com pastas temporárias: aqui ele mexeria no ~/.gemini real.
    let marcador = cofre.join(".claude").join("ai-ecosystem-app");
    fs::create_dir_all(&marcador).unwrap();
    fs::write(marcador.join("configurado.json"), "{}").unwrap();
    let (codigo, saida) = rodar(
        &amb,
        &["claude", "configuracao"],
        &prompt_claude(cofre, "resume o ticket"),
    );
    assert_eq!(codigo, Some(0));
    assert!(saida.trim().is_empty(), "{saida}");
}

#[test]
fn antigravity_termina_sem_marcador() {
    let amb = ambiente();
    let entrada = json!({
        "workspacePaths": [amb.cofre.path()],
        "lastUserInput": "oi",
        "invocationNum": 1
    })
    .to_string();
    let (codigo, saida) = rodar(&amb, &["antigravity", "configuracao"], &entrada);
    assert_eq!(codigo, Some(0));
    let valor: Value = serde_json::from_str(saida.trim()).unwrap();
    assert_eq!(valor["terminationBehavior"], "terminate", "{saida}");
}

#[test]
fn entrada_invalida_libera() {
    let amb = ambiente();
    let (codigo, saida) = rodar(&amb, &["claude", "configuracao"], "não é json");
    assert_eq!(codigo, Some(0));
    assert!(saida.trim().is_empty());
    let (_, saida) = rodar(&amb, &["antigravity", "configuracao"], "{");
    assert_eq!(saida.trim(), "{}");
}
