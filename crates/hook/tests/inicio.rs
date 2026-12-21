//! Testes do hook de início de sessão, ponta a ponta, com pastas temporárias
//! (nunca tocam nos dados, no cofre nem nos arquivos dos agentes reais).

use std::fs;
use std::io::Write;
use std::path::Path;
use std::process::{Command, Stdio};

use serde_json::{json, Value};
use tempfile::TempDir;

const TEXTO_PERFIL: &str = "Prefere respostas curtas e em português";
const INSTRUCAO_LOGS: &str = "Antes de responder, consulte os logs de conversa do cofre (`search` com a tag `log`, ou `Knowledge/Logs/`) e veja se há contexto útil sobre este assunto, projeto ou demanda. Use só o que for relevante e não repita o que já está no pedido.";

struct Ambiente {
    dados: TempDir,
    cofre: TempDir,
}

/// Cofre com uma nota do MOC - Sobre mim e uma nota com `skill: true`.
fn cofre_com_notas() -> TempDir {
    let cofre = tempfile::tempdir().unwrap();
    let pasta_perfil = cofre.path().join("Sobre mim");
    fs::create_dir_all(&pasta_perfil).unwrap();
    fs::write(
        pasta_perfil.join("Preferências.md"),
        format!("---\nup: \"[[MOC - Sobre mim]]\"\n---\n{TEXTO_PERFIL}\n"),
    )
    .unwrap();
    fs::write(
        cofre.path().join("Fluxo Teste.md"),
        "---\nskill: true\nskill_descricao: Fluxo de teste do hook\nefeito: leitura\n---\nPasso 1\n",
    )
    .unwrap();
    cofre
}

/// Ambiente com config.json mínimo; `scripts` entra como está (campos que faltam usam o padrão).
fn ambiente_com(scripts: Value) -> Ambiente {
    let dados = tempfile::tempdir().unwrap();
    let cofre = cofre_com_notas();
    let config = json!({
        "versao": 1,
        "pasta_cofre": cofre.path(),
        "porta": 28457,
        "senha_hash": "x",
        "retencao_dias": 90,
        "scripts": scripts
    });
    fs::write(dados.path().join("config.json"), config.to_string()).unwrap();
    Ambiente { dados, cofre }
}

fn ambiente() -> Ambiente {
    ambiente_com(json!({}))
}

fn rodar(dados: &Path, agente: &str, entrada: &str) -> (Option<i32>, String) {
    let mut filho = Command::new(env!("CARGO_BIN_EXE_ai-ecosystem-hook"))
        .args([agente, "inicio"])
        .env("AI_ECOSYSTEM_DADOS", dados)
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

fn entrada_claude() -> String {
    json!({"hook_event_name": "SessionStart", "session_id": "s1", "source": "startup"}).to_string()
}

fn entrada_antigravity(workspaces: &[String]) -> String {
    json!({"conversationId": "c1", "workspacePaths": workspaces}).to_string()
}

fn arquivo_da_skill(cofre: &Path) -> std::path::PathBuf {
    cofre
        .join(".claude")
        .join("skills")
        .join("fluxo-teste")
        .join("SKILL.md")
}

#[test]
fn inicio_claude_aposentou_o_perfil_legado_e_sincroniza_skills() {
    let amb = ambiente();
    let (codigo, saida) = rodar(amb.dados.path(), "claude", &entrada_claude());
    assert_eq!(codigo, Some(0));
    assert_eq!(saida.trim().lines().count(), 1, "{saida}");
    let valor: Value = serde_json::from_str(saida.trim()).unwrap();
    assert_eq!(valor["hookSpecificOutput"]["hookEventName"], "SessionStart");
    let contexto = valor["hookSpecificOutput"]["additionalContext"]
        .as_str()
        .unwrap();
    // AIE-246: o perfil "Sobre mim" não é mais injetado (sem Memória curada, só a instrução).
    assert!(!contexto.contains(TEXTO_PERFIL), "{contexto}");
    assert!(!contexto.contains("Nota: Preferências"), "{contexto}");
    assert_eq!(contexto, INSTRUCAO_LOGS);
    let skill = fs::read_to_string(arquivo_da_skill(amb.cofre.path())).unwrap();
    assert!(skill.contains("name: fluxo-teste"), "{skill}");
}

#[test]
fn inicio_claude_sem_config_nao_emite_nada() {
    let dados = tempfile::tempdir().unwrap();
    let (codigo, saida) = rodar(dados.path(), "claude", &entrada_claude());
    assert_eq!(codigo, Some(0));
    assert!(saida.trim().is_empty(), "{saida}");
}

#[test]
fn inicio_claude_respeita_perfil_desligado() {
    let amb = ambiente_com(json!({"perfil_ativo": false}));
    let (codigo, saida) = rodar(amb.dados.path(), "claude", &entrada_claude());
    assert_eq!(codigo, Some(0));
    // Sem perfil, só a instrução dos logs é injetada.
    let valor: Value = serde_json::from_str(saida.trim()).unwrap();
    let contexto = valor["hookSpecificOutput"]["additionalContext"]
        .as_str()
        .unwrap();
    assert_eq!(contexto, INSTRUCAO_LOGS);
    assert!(!contexto.contains(TEXTO_PERFIL), "{contexto}");
    // As skills continuam sendo sincronizadas.
    assert!(arquivo_da_skill(amb.cofre.path()).is_file());
}

#[test]
fn inicio_claude_respeita_skills_desligadas() {
    let amb = ambiente_com(json!({"skills_automaticas": false}));
    let (codigo, saida) = rodar(amb.dados.path(), "claude", &entrada_claude());
    assert_eq!(codigo, Some(0));
    assert!(saida.contains("logs de conversa do cofre"), "{saida}");
    assert!(!saida.contains(TEXTO_PERFIL), "{saida}");
    assert!(!amb.cofre.path().join(".claude").join("skills").exists());
}

#[test]
fn inicio_antigravity_so_no_workspace_do_cofre() {
    let amb = ambiente();
    let fora = tempfile::tempdir().unwrap();

    let entrada_fora = entrada_antigravity(&[fora.path().display().to_string()]);
    let (codigo, saida) = rodar(amb.dados.path(), "antigravity", &entrada_fora);
    assert_eq!(codigo, Some(0));
    assert_eq!(saida.trim(), "{}");
    assert!(!arquivo_da_skill(amb.cofre.path()).exists());

    let entrada_sem_workspace = entrada_antigravity(&[]);
    let (_, saida) = rodar(amb.dados.path(), "antigravity", &entrada_sem_workspace);
    assert_eq!(saida.trim(), "{}");

    let subpasta = amb.cofre.path().join("Sobre mim");
    for caminho in [amb.cofre.path(), subpasta.as_path()] {
        let entrada = entrada_antigravity(&[
            fora.path().display().to_string(),
            caminho.display().to_string(),
        ]);
        let (codigo, saida) = rodar(amb.dados.path(), "antigravity", &entrada);
        assert_eq!(codigo, Some(0));
        let valor: Value = serde_json::from_str(saida.trim()).unwrap();
        let texto = valor["injectSteps"][0]["systemMessage"]["systemMessage"]
            .as_str()
            .unwrap();
        assert_eq!(texto, INSTRUCAO_LOGS, "{saida}");
    }
    assert!(arquivo_da_skill(amb.cofre.path()).is_file());
}

#[test]
fn inicio_antigravity_e_claude_trazem_a_mesma_instrucao() {
    let amb = ambiente_com(json!({"perfil_ativo": false}));
    let entrada = entrada_antigravity(&[amb.cofre.path().display().to_string()]);
    let (_, saida) = rodar(amb.dados.path(), "antigravity", &entrada);
    let valor: Value = serde_json::from_str(saida.trim()).unwrap();
    let texto = valor["injectSteps"][0]["systemMessage"]["systemMessage"]
        .as_str()
        .unwrap();
    assert_eq!(texto, INSTRUCAO_LOGS);
}

#[test]
fn inicio_antigravity_workspace_como_uri() {
    let amb = ambiente();
    let caminho = amb.cofre.path().display().to_string();
    let uri = format!(
        "file:///{}",
        caminho.replace('\\', "/").replacen(':', "%3A", 1)
    );
    let outra = format!("{uri}-outro");
    let (codigo, saida) = rodar(
        amb.dados.path(),
        "antigravity",
        &entrada_antigravity(&[uri]),
    );
    assert_eq!(codigo, Some(0));
    assert!(saida.contains("injectSteps"), "{saida}");
    assert!(saida.contains("logs de conversa do cofre"), "{saida}");
    assert!(!saida.contains(TEXTO_PERFIL), "{saida}");

    // URI de outra pasta não age.
    let (_, saida) = rodar(
        amb.dados.path(),
        "antigravity",
        &entrada_antigravity(&[outra]),
    );
    assert_eq!(saida.trim(), "{}");
}

#[test]
fn inicio_nunca_falha_com_entrada_invalida() {
    // Sem configuração: entrada inválida no stdin não gera saída nem erro.
    let dados = tempfile::tempdir().unwrap();
    let (codigo, saida) = rodar(dados.path(), "claude", "isto não é json");
    assert_eq!(codigo, Some(0));
    assert!(saida.trim().is_empty(), "{saida}");

    // Configuração quebrada: também termina em silêncio.
    let quebrada = tempfile::tempdir().unwrap();
    fs::write(quebrada.path().join("config.json"), "{ quebrado").unwrap();
    let (codigo, saida) = rodar(quebrada.path(), "claude", "");
    assert_eq!(codigo, Some(0));
    assert!(saida.trim().is_empty(), "{saida}");

    // Antigravity com stdin inválido: código 0 e sem saída.
    let (codigo, saida) = rodar(dados.path(), "antigravity", "isto não é json");
    assert_eq!(codigo, Some(0));
    assert!(saida.trim().is_empty(), "{saida}");
}
