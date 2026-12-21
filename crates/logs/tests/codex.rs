//! Leitura das sessões do Codex pelo motor de logs, ponta a ponta, sobre uma fixture gravada e
//! anonimizada. Tudo em pastas temporárias: nunca toca em `~/.codex` nem no cofre real.

use std::fs;
use std::path::{Path, PathBuf};
use std::time::Duration;

use ai_ecosystem_core::config::ModoLogs;
use ai_ecosystem_logs::checkpoints::Checkpoints;
use ai_ecosystem_logs::codex::{sincronizar_codex, AlvoCodex};
use ai_ecosystem_logs::motor::{ConfigMotor, Motor, OpcoesSync, StatusSync};
use ai_ecosystem_logs::projetos::RastreadorProjetos;
use tempfile::TempDir;

const ID: &str = "01a00000-0000-7000-8000-000000000001";
const NOME_FIXTURE: &str = "rollout-2026-12-21T10-00-00-01a00000-0000-7000-8000-000000000001.jsonl";

struct Ambiente {
    _tmp: TempDir,
    cofre: PathBuf,
    sessoes: PathBuf,
    motor: Motor,
}

/// Segredo falso montado em tempo de execução (nunca fica escrito no código).
fn segredo_falso() -> String {
    format!("ghp_{}", "Z".repeat(36))
}

fn ambiente() -> Ambiente {
    let tmp = TempDir::new().unwrap();
    let cofre = tmp.path().join("cofre");
    let sessoes = tmp.path().join("home").join(".codex").join("sessions");
    fs::create_dir_all(&cofre).unwrap();
    let cfg = ConfigMotor {
        cofre: cofre.clone(),
        saida: cofre.clone(),
        pasta_claude: tmp.path().join("claude-vazio"),
        modo: ModoLogs::Ativo,
        tempo_turno_parado: Duration::ZERO,
        ..ConfigMotor::default()
    };
    let checkpoints = Checkpoints::vazio(tmp.path().join("checkpoints.json"));
    let motor = Motor::novo(
        cfg,
        checkpoints,
        RastreadorProjetos::novo(cofre.clone(), Vec::new()),
    );
    Ambiente {
        _tmp: tmp,
        cofre,
        sessoes,
        motor,
    }
}

/// Copia a fixture para `sessions/AAAA/MM/DD`, trocando o cwd e o segredo falso.
fn gravar_sessao(amb: &Ambiente, ajuste: impl Fn(String) -> String) -> PathBuf {
    let origem = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests")
        .join("fixtures")
        .join("codex")
        .join(NOME_FIXTURE);
    let cwd = amb.cofre.display().to_string().replace('\\', "\\\\");
    let texto = fs::read_to_string(origem)
        .unwrap()
        .replace("__CWD__", &cwd)
        .replace("__SEGREDO__", &segredo_falso());
    let dia = amb.sessoes.join("2026").join("12").join("21");
    fs::create_dir_all(&dia).unwrap();
    let destino = dia.join(NOME_FIXTURE);
    fs::write(&destino, ajuste(texto)).unwrap();
    destino
}

fn opcoes() -> OpcoesSync {
    OpcoesSync {
        forcar: true,
        descarregar: true,
    }
}

#[test]
fn sessao_interativa_vira_nota_com_entidades_e_segredos_redigidos() {
    let amb = ambiente();
    gravar_sessao(&amb, |t| t);
    let resultados = sincronizar_codex(&amb.motor, &amb.sessoes, opcoes(), None);
    assert_eq!(resultados.len(), 1, "{resultados:?}");
    let r = &resultados[0];
    assert_eq!(r.sessao, ID);
    assert!(
        matches!(r.status, StatusSync::Criada | StatusSync::Atualizada),
        "{r:?}"
    );
    let nota = amb.cofre.join(r.nota.as_ref().expect("nota criada"));
    let conteudo = fs::read_to_string(&nota).unwrap();
    assert!(conteudo.contains("  - codex"), "{conteudo}");
    assert!(conteudo.contains("Configura a integração"), "{conteudo}");
    assert!(conteudo.contains("tickets_citados:"), "{conteudo}");
    assert!(conteudo.contains("AIE-244"), "{conteudo}");
    assert!(!conteudo.contains(&segredo_falso()), "{conteudo}");
    assert!(conteudo.contains("[REDIGIDO]"), "{conteudo}");
}

#[test]
fn evento_do_hook_sincroniza_so_a_sessao_pelo_transcript() {
    let amb = ambiente();
    let transcript = gravar_sessao(&amb, |t| t);
    let alvo = AlvoCodex {
        id: ID.to_string(),
        cwd: Some(amb.cofre.display().to_string()),
        transcript: Some(transcript),
    };
    let resultados = sincronizar_codex(&amb.motor, Path::new("nao-existe"), opcoes(), Some(&alvo));
    assert_eq!(resultados.len(), 1);
    assert!(resultados[0].nota.is_some(), "{resultados:?}");

    let ausente = AlvoCodex {
        id: "outro-id".to_string(),
        ..AlvoCodex::default()
    };
    let r = sincronizar_codex(&amb.motor, &amb.sessoes, opcoes(), Some(&ausente));
    assert_eq!(r[0].status, StatusSync::Ignorada);
    assert_eq!(r[0].detalhe.as_deref(), Some("transcript_nao_encontrado"));
}

#[test]
fn sessoes_nao_interativas_sao_ignoradas_como_no_claude_code() {
    for (origem, thread) in [
        (r#""source":"exec""#, r#""thread_source":"user""#),
        (
            r#""source":{"subagent":{"thread_spawn":{"parent_thread_id":"p"}}}"#,
            r#""thread_source":"subagent""#,
        ),
    ] {
        let amb = ambiente();
        gravar_sessao(&amb, |t| {
            t.replace(r#""source":"vscode""#, origem)
                .replace(r#""thread_source":"user""#, thread)
        });
        let resultados = sincronizar_codex(&amb.motor, &amb.sessoes, opcoes(), None);
        assert_eq!(resultados.len(), 1);
        assert_eq!(resultados[0].status, StatusSync::Ignorada);
        assert_eq!(resultados[0].detalhe.as_deref(), Some("nao_interativa"));
        assert!(resultados[0].nota.is_none());
    }
}
