//! Testes de contrato do hook do Codex (`codex inicio` e `codex log`) sobre fixtures gravadas,
//! de ponta a ponta pelo binário, com pastas temporárias (nunca tocam em `~/.codex`, nos dados
//! nem no cofre reais).

use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

use ai_ecosystem_core::pastas;
use ai_ecosystem_core::spool::EventoSpool;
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
        "retencao_dias": 90,
        // Sem perfil e sem skills automáticas: o contexto fica só com a instrução dos logs.
        "scripts": {"perfil_ativo": false, "skills_automaticas": false}
    });
    fs::write(dados.path().join("config.json"), config.to_string()).unwrap();
    Ambiente { dados, cofre }
}

fn fixture(nome: &str) -> Value {
    let caminho = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests")
        .join("fixtures")
        .join(nome);
    let mut valor: Value = serde_json::from_str(&fs::read_to_string(caminho).unwrap()).unwrap();
    valor.as_object_mut().unwrap().remove("_fixture");
    valor
}

fn com_cwd(mut valor: Value, cwd: &Path) -> String {
    valor["cwd"] = json!(cwd);
    valor.to_string()
}

fn rodar(dados: &Path, evento: &str, entrada: &[u8]) -> (Option<i32>, String) {
    let mut filho = Command::new(env!("CARGO_BIN_EXE_ai-ecosystem-hook"))
        .args(["codex", evento])
        .env("AI_ECOSYSTEM_DADOS", dados)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .unwrap();
    filho.stdin.take().unwrap().write_all(entrada).unwrap();
    let saida = filho.wait_with_output().unwrap();
    (
        saida.status.code(),
        String::from_utf8_lossy(&saida.stdout).into_owned(),
    )
}

/// A saída é exatamente um JSON válido numa linha.
fn json_unico(saida: &str) -> Value {
    assert_eq!(saida.trim().lines().count(), 1, "{saida}");
    serde_json::from_str(saida.trim()).unwrap()
}

fn arquivos_spool(dados: &Path) -> Vec<PathBuf> {
    let Ok(lista) = fs::read_dir(pastas::pasta_spool(dados)) else {
        return Vec::new();
    };
    lista.filter_map(|e| e.ok()).map(|e| e.path()).collect()
}

#[test]
fn inicio_no_cofre_injeta_contexto_no_envelope_do_codex() {
    let amb = ambiente();
    let entrada = com_cwd(fixture("codex_session_start.json"), amb.cofre.path());
    let (codigo, saida) = rodar(amb.dados.path(), "inicio", entrada.as_bytes());
    assert_eq!(codigo, Some(0));
    let valor = json_unico(&saida);
    assert_eq!(valor["hookSpecificOutput"]["hookEventName"], "SessionStart");
    let contexto = valor["hookSpecificOutput"]["additionalContext"]
        .as_str()
        .unwrap();
    assert!(contexto.contains("logs de conversa do cofre"), "{contexto}");
}

#[test]
fn inicio_fora_do_cofre_ou_com_entrada_invalida_libera_com_json_vazio() {
    let amb = ambiente();
    let fora = tempfile::tempdir().unwrap();
    let entrada = com_cwd(fixture("codex_session_start.json"), fora.path());
    for bruto in [
        entrada.as_bytes(),
        b"isto nao e json".as_slice(),
        b"".as_slice(),
    ] {
        let (codigo, saida) = rodar(amb.dados.path(), "inicio", bruto);
        assert_eq!(codigo, Some(0));
        assert_eq!(json_unico(&saida), json!({}));
    }
}

#[test]
fn inicio_sem_config_do_app_libera_com_json_vazio() {
    let dados = tempfile::tempdir().unwrap();
    let cofre = tempfile::tempdir().unwrap();
    let entrada = com_cwd(fixture("codex_session_start.json"), cofre.path());
    let (codigo, saida) = rodar(dados.path(), "inicio", entrada.as_bytes());
    assert_eq!(codigo, Some(0));
    assert_eq!(json_unico(&saida), json!({}));
}

#[test]
fn stop_grava_no_spool_sem_a_resposta_e_responde_json_vazio() {
    let amb = ambiente();
    let entrada = com_cwd(fixture("codex_stop.json"), amb.cofre.path());
    let (codigo, saida) = rodar(amb.dados.path(), "log", entrada.as_bytes());
    assert_eq!(codigo, Some(0));
    assert_eq!(json_unico(&saida), json!({}));

    let arquivos = arquivos_spool(amb.dados.path());
    assert_eq!(arquivos.len(), 1, "{arquivos:?}");
    let bruto = fs::read_to_string(&arquivos[0]).unwrap();
    assert!(!bruto.contains("nao deve ir"), "{bruto}");
    let evento: EventoSpool = serde_json::from_str(&bruto).unwrap();
    assert_eq!(evento.evento, "Stop");
    assert_eq!(evento.sessao, "01a00000-0000-7000-8000-000000000001");
    assert_eq!(evento.agente.as_deref(), Some("codex"));
    assert!(evento
        .transcript_path
        .as_deref()
        .is_some_and(|t| t.ends_with(".jsonl")));
}

#[test]
fn stop_com_entrada_invalida_ou_evento_desconhecido_nao_grava_e_libera() {
    let amb = ambiente();
    let mut outro = fixture("codex_stop.json");
    outro["hook_event_name"] = json!("PreToolUse");
    let outro = outro.to_string();
    for bruto in [b"{lixo".as_slice(), b"".as_slice(), outro.as_bytes()] {
        let (codigo, saida) = rodar(amb.dados.path(), "log", bruto);
        assert_eq!(codigo, Some(0));
        assert_eq!(json_unico(&saida), json!({}));
    }
    assert!(arquivos_spool(amb.dados.path()).is_empty());
}

#[test]
fn subcomando_desconhecido_do_codex_sai_calado() {
    let amb = ambiente();
    let entrada = fixture("codex_stop.json").to_string();
    let (codigo, saida) = rodar(amb.dados.path(), "pretool", entrada.as_bytes());
    assert_eq!(codigo, Some(0));
    assert!(saida.trim().is_empty(), "{saida}");
}
