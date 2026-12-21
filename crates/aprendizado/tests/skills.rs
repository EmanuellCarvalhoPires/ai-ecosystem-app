//! Testes ponta a ponta das Skills aprendidas (AIE-248) pela costura `ModuloNativo`, com pasta
//! pessoal, cofre e Repositório temporários. Nunca lê nem grava `~\.claude`, `~\.gemini`,
//! `~\.codex`, `~\.agents` ou o cofre real.

use std::fs;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Duration;

use ai_ecosystem_aprendizado::skills::espelho::ARQUIVO_MARCA;
use ai_ecosystem_aprendizado::skills::telemetria::ARQUIVO_USO;
use ai_ecosystem_aprendizado::{ModuloAprendizado, OpcoesAbertura};
use ai_ecosystem_core::compartilhado::ServicosCompartilhados;
use ai_ecosystem_core::contrato::texto_do_resultado;
use ai_ecosystem_core::nativos::{ContextoChamadaNativa, ContextoModulo, ModuloNativo};
use serde_json::{json, Value};
use tempfile::TempDir;

struct Ambiente {
    _dir: TempDir,
    pessoal: PathBuf,
    cofre: PathBuf,
    dados: PathBuf,
    repo: PathBuf,
}

impl Ambiente {
    fn novo() -> Self {
        let dir = TempDir::new().unwrap();
        let raiz = dir.path().to_path_buf();
        let pessoal = raiz.join("pessoal");
        let cofre = raiz.join("cofre");
        let dados = raiz.join("dados");
        let repo = raiz.join("repos").join("app");
        for p in [
            pessoal.join(".claude"),
            pessoal.join(".gemini").join("antigravity"),
            pessoal.join(".codex"),
            cofre.clone(),
            dados.clone(),
            repo.join(".git"),
        ] {
            fs::create_dir_all(p).unwrap();
        }
        Self {
            _dir: dir,
            pessoal,
            cofre,
            dados,
            repo,
        }
    }

    fn contexto(&self) -> ContextoModulo {
        ContextoModulo {
            pasta_cofre: self.cofre.clone(),
            pasta_dados: self.dados.clone(),
            pastas_projeto: Vec::new(),
            limite_resposta: 200_000,
            chave: None,
            aprovacoes: None,
            espera_aprovacao: Duration::from_secs(5),
            servicos: ServicosCompartilhados::novo(),
        }
    }

    fn abrir(&self) -> Arc<ModuloAprendizado> {
        ModuloAprendizado::abrir_com(
            &self.contexto(),
            OpcoesAbertura {
                pasta_pessoal: Some(self.pessoal.clone()),
                segundo_plano: false,
                ..Default::default()
            },
        )
    }

    /// Pastas globais de skills dos três agentes.
    fn espelhos(&self, nome: &str) -> Vec<PathBuf> {
        vec![
            self.pessoal.join(".claude").join("skills").join(nome),
            self.pessoal
                .join(".gemini")
                .join("antigravity")
                .join("skills")
                .join(nome),
            self.pessoal.join(".agents").join("skills").join(nome),
        ]
    }

    fn biblioteca(&self, nome: &str) -> PathBuf {
        self.cofre
            .join("Knowledge")
            .join("Skills Aprendidas")
            .join(nome)
    }
}

fn ctx(sessao: &str) -> ContextoChamadaNativa {
    ContextoChamadaNativa {
        agente: "Claude Code".to_string(),
        sessao: sessao.to_string(),
        projeto: None,
    }
}

async fn chamar(
    modulo: &ModuloAprendizado,
    sessao: &str,
    tool: &str,
    args: Value,
) -> (bool, Value) {
    let resultado = modulo.chamar_com_contexto(&ctx(sessao), tool, args).await;
    let erro = resultado["isError"].as_bool().unwrap_or(false);
    let texto = texto_do_resultado(&resultado);
    let valor = serde_json::from_str(&texto).unwrap_or(Value::String(texto));
    (erro, valor)
}

async fn manage(modulo: &ModuloAprendizado, sessao: &str, args: Value) -> (bool, Value) {
    chamar(modulo, sessao, "skill_manage", args).await
}

fn ler(caminho: &Path) -> String {
    fs::read_to_string(caminho).unwrap()
}

const CORPO: &str = "# Publicar release\n\n1. Rode `cargo test` antes de gerar a tag.\n2. Gere o changelog pelo script.\n";

#[tokio::test]
async fn cria_global_espelha_nos_tres_agentes_com_marca_e_telemetria_sidecar() {
    let amb = Ambiente::novo();
    let modulo = amb.abrir();
    let (erro, r) = manage(
        &modulo,
        "s1",
        json!({"action": "create", "name": "publicar-release",
               "description": "Publica release com tag e changelog", "content": CORPO}),
    )
    .await;
    assert!(!erro, "{r}");
    assert_eq!(r["mirrors"].as_array().unwrap().len(), 3, "{r}");
    let skill_md = ler(&amb.biblioteca("publicar-release").join("SKILL.md"));
    assert!(skill_md.starts_with(
        "---\nname: publicar-release\ndescription: \"Publica release com tag e changelog\"\n---\n"
    ));
    // Telemetria fora do frontmatter, num sidecar que não vai para os espelhos.
    assert!(!skill_md.contains("use_count"));
    let uso: Value =
        serde_json::from_str(&ler(&amb.biblioteca("publicar-release").join(ARQUIVO_USO))).unwrap();
    assert_eq!(uso["created_by"], "Claude Code");
    assert_eq!(uso["state"], "ativa");
    for espelho in amb.espelhos("publicar-release") {
        assert_eq!(
            ler(&espelho.join("SKILL.md")),
            skill_md,
            "{}",
            espelho.display()
        );
        assert!(espelho.join(ARQUIVO_MARCA).is_file());
        assert!(!espelho.join(ARQUIVO_USO).exists());
    }
    // Registro de mutações com o alvo relativo ao cofre.
    let entradas = modulo.registro().listar().unwrap();
    assert_eq!(entradas.len(), 1);
    assert_eq!(entradas[0].tipo_alvo, "skill");
    assert_eq!(
        entradas[0].alvo,
        "Knowledge/Skills Aprendidas/publicar-release/SKILL.md"
    );
}

#[tokio::test]
async fn descricao_acima_de_60_e_nome_invalido_sao_recusados() {
    let amb = Ambiente::novo();
    let modulo = amb.abrir();
    let longa = "x".repeat(61);
    let (erro, r) = manage(
        &modulo,
        "s1",
        json!({"action": "create", "name": "a", "description": longa, "content": CORPO}),
    )
    .await;
    assert!(erro);
    assert!(r.as_str().unwrap().contains("61 caracteres"), "{r}");
    let (erro, _) = manage(
        &modulo,
        "s1",
        json!({"action": "create", "name": "Nome Ruim", "description": "ok", "content": CORPO}),
    )
    .await;
    assert!(erro);
    assert!(!amb.cofre.join("Knowledge").exists());
    assert!(modulo.registro().listar().unwrap().is_empty());
}

#[tokio::test]
async fn skill_manual_nunca_e_sobrescrita_removida_nem_sombreada() {
    let amb = Ambiente::novo();
    let modulo = amb.abrir();
    // Skill manual do usuário no Claude Code e skill embutida do app no Codex.
    let manual = amb.pessoal.join(".claude").join("skills").join("minha");
    fs::create_dir_all(&manual).unwrap();
    fs::write(manual.join("SKILL.md"), "manual").unwrap();
    let embutida = amb.pessoal.join(".agents").join("skills").join("embutida");
    fs::create_dir_all(&embutida).unwrap();
    fs::write(embutida.join("SKILL.md"), "embutida").unwrap();
    fs::write(embutida.join(".versao-ai-ecosystem-app"), "1").unwrap();

    let (erro, r) = manage(
        &modulo,
        "s1",
        json!({"action": "create", "name": "minha", "description": "Qualquer", "content": CORPO}),
    )
    .await;
    assert!(erro);
    assert!(r.as_str().unwrap().contains("skill manual"), "{r}");
    assert!(!amb.biblioteca("minha").exists());

    // Mesmo se a fonte aparecer no cofre (ex.: criada à mão), o espelho manual não é tocado.
    let fonte = amb.biblioteca("embutida");
    fs::create_dir_all(&fonte).unwrap();
    fs::write(
        fonte.join("SKILL.md"),
        "---\nname: embutida\ndescription: x\n---\n",
    )
    .unwrap();
    let situacoes = modulo.sincronizar_skills(None).unwrap();
    let codex: Vec<_> = situacoes
        .iter()
        .filter(|s| s.path.contains(".agents"))
        .collect();
    assert_eq!(codex[0].status, "manual_conflict");
    assert_eq!(ler(&embutida.join("SKILL.md")), "embutida");
    assert!(!embutida.join(ARQUIVO_MARCA).exists());
    assert_eq!(ler(&manual.join("SKILL.md")), "manual");

    // Arquivar a skill do app remove só os espelhos com a marca.
    let (_, _) = manage(&modulo, "s1", json!({"action": "read", "name": "embutida"})).await;
    let (erro, r) = manage(
        &modulo,
        "s1",
        json!({"action": "archive", "name": "embutida"}),
    )
    .await;
    assert!(!erro, "{r}");
    assert_eq!(ler(&embutida.join("SKILL.md")), "embutida");
    assert!(!amb.espelhos("embutida")[0].exists());
    // Skill manual sem a marca no `.agents/skills` de um Repositório não é tratada como aprendida.
    let repo_manual = amb.repo.join(".agents").join("skills").join("local");
    fs::create_dir_all(&repo_manual).unwrap();
    fs::write(repo_manual.join("SKILL.md"), "local").unwrap();
    let (erro, _) = manage(
        &modulo,
        "s1",
        json!({"action": "read", "name": "local", "scope": "repo",
               "repo": amb.repo.display().to_string()}),
    )
    .await;
    assert!(erro);
}

#[tokio::test]
async fn ler_antes_de_escrever_e_obrigatorio_e_linter_avisa() {
    let amb = Ambiente::novo();
    let modulo = amb.abrir();
    manage(
        &modulo,
        "s1",
        json!({"action": "create", "name": "deploy", "description": "Faz o deploy", "content": CORPO}),
    )
    .await;
    let patch = json!({"action": "patch", "name": "deploy",
                       "old_text": "Gere o changelog pelo script.",
                       "new_text": "Em 2026-12-01 o PR #45 quebrou: gere o changelog."});
    // Sem leitura nesta sessão: recusa.
    let (erro, r) = manage(&modulo, "s1", patch.clone()).await;
    assert!(erro);
    assert!(r.as_str().unwrap().contains("leia antes"), "{r}");
    // Leitura em outra sessão não vale para esta.
    manage(&modulo, "s2", json!({"action": "read", "name": "deploy"})).await;
    assert!(manage(&modulo, "s1", patch.clone()).await.0);
    // Leitura desatualizada: o arquivo mudou depois.
    manage(&modulo, "s1", json!({"action": "read", "name": "deploy"})).await;
    let caminho = amb.biblioteca("deploy").join("SKILL.md");
    let atual = ler(&caminho);
    fs::write(&caminho, atual.replace("cargo test", "cargo nextest")).unwrap();
    let (erro, r) = manage(&modulo, "s1", patch.clone()).await;
    assert!(erro);
    assert!(r.as_str().unwrap().contains("mudou"), "{r}");
    // Com leitura em dia: grava e devolve o aviso do linter (sem bloquear).
    let (_, lido) = manage(&modulo, "s1", json!({"action": "read", "name": "deploy"})).await;
    assert!(lido["content"].as_str().unwrap().contains("cargo nextest"));
    let (erro, r) = manage(&modulo, "s1", patch).await;
    assert!(!erro, "{r}");
    assert!(
        r["warnings"][0].as_str().unwrap().contains("incidente"),
        "{r}"
    );
    // Descrição longa num patch é recusada.
    let (erro, _) = manage(
        &modulo,
        "s1",
        json!({"action": "patch", "name": "deploy", "description": "y".repeat(70)}),
    )
    .await;
    assert!(erro);
    // Muitos arquivos em references/: aviso.
    let mut ultimo = Value::Null;
    for i in 0..11 {
        let (erro, r) = manage(
            &modulo,
            "s1",
            json!({"action": "write_file", "name": "deploy",
                   "path": format!("references/r{i}.md"), "content": "Passo."}),
        )
        .await;
        assert!(!erro, "{r}");
        ultimo = r;
    }
    assert!(ultimo["warnings"][0]
        .as_str()
        .unwrap()
        .contains("references/"));
    // Corpo grande: aviso.
    manage(&modulo, "s1", json!({"action": "read", "name": "deploy"})).await;
    let (erro, r) = manage(
        &modulo,
        "s1",
        json!({"action": "patch", "name": "deploy", "old_text": "# Publicar release",
               "new_text": format!("# Publicar release\n\n{}", "a".repeat(24_500))}),
    )
    .await;
    assert!(!erro, "{r}");
    assert!(r["warnings"]
        .as_array()
        .unwrap()
        .iter()
        .any(|a| a.as_str().unwrap().contains("24000")));
    // Caminho fora do pacote e remoção do SKILL.md: recusados.
    assert!(
        manage(
            &modulo,
            "s1",
            json!({"action": "write_file", "name": "deploy", "path": "../x.md", "content": "x"}),
        )
        .await
        .0
    );
    assert!(
        manage(
            &modulo,
            "s1",
            json!({"action": "remove_file", "name": "deploy", "path": "SKILL.md"}),
        )
        .await
        .0
    );
    // Telemetria: leituras e mutações contadas no sidecar, espelhos atualizados.
    let uso: Value =
        serde_json::from_str(&ler(&amb.biblioteca("deploy").join(ARQUIVO_USO))).unwrap();
    assert!(uso["view_count"].as_u64().unwrap() >= 4);
    assert_eq!(uso["patch_count"].as_u64().unwrap(), 13);
    for espelho in amb.espelhos("deploy") {
        assert!(espelho.join("references").join("r10.md").is_file());
        assert_eq!(ler(&espelho.join("SKILL.md")), ler(&caminho));
    }
}

#[tokio::test]
async fn skill_travada_recusa_mutacao() {
    let amb = Ambiente::novo();
    let modulo = amb.abrir();
    manage(
        &modulo,
        "s1",
        json!({"action": "create", "name": "fixa", "description": "Fixa", "content": CORPO}),
    )
    .await;
    let tel = modulo
        .marcar_skill("fixa", None, Some(true), Some(true))
        .unwrap();
    assert!(tel.pinned && tel.locked);
    manage(&modulo, "s1", json!({"action": "read", "name": "fixa"})).await;
    let (erro, r) = manage(&modulo, "s1", json!({"action": "archive", "name": "fixa"})).await;
    assert!(erro);
    assert!(r.as_str().unwrap().contains("travada"), "{r}");
}

#[tokio::test]
async fn escopo_repositorio_espelha_entre_agents_e_claude() {
    let amb = Ambiente::novo();
    let modulo = amb.abrir();
    let repo = amb.repo.display().to_string();
    let (erro, r) = manage(
        &modulo,
        "s1",
        json!({"action": "create", "scope": "repo", "repo": repo, "name": "testar-app",
               "description": "Roda os testes do app", "content": CORPO}),
    )
    .await;
    assert!(!erro, "{r}");
    let fonte = amb.repo.join(".agents").join("skills").join("testar-app");
    let espelho = amb.repo.join(".claude").join("skills").join("testar-app");
    assert!(fonte.join(ARQUIVO_MARCA).is_file());
    assert_eq!(ler(&espelho.join("SKILL.md")), ler(&fonte.join("SKILL.md")));
    assert!(espelho.join(ARQUIVO_MARCA).is_file());
    // Nada vai para as pastas globais nem para a biblioteca do cofre.
    assert!(!amb.espelhos("testar-app").iter().any(|p| p.exists()));
    assert!(!amb.biblioteca("testar-app").exists());
    // Repositório tem prioridade: uma subpasta resolve para a raiz.
    let sub = amb.repo.join("src");
    fs::create_dir_all(&sub).unwrap();
    let (erro, lido) = manage(
        &modulo,
        "s1",
        json!({"action": "read", "scope": "repo", "repo": sub.display().to_string(),
               "name": "testar-app"}),
    )
    .await;
    assert!(!erro, "{lido}");
    let (_, status) = chamar(&modulo, "s1", "skill_usage_status", json!({"repo": repo})).await;
    let lista = status["skills"].as_array().unwrap();
    assert_eq!(lista.len(), 1);
    assert_eq!(lista[0]["scope"], "repo");
    assert_eq!(lista[0]["mirrors"][0]["status"], "up_to_date");
    assert_eq!(lista[0]["description"], "Roda os testes do app");
    // Relativo é recusado.
    assert!(
        manage(
            &modulo,
            "s1",
            json!({"action": "read", "scope": "repo", "repo": "repos/app", "name": "testar-app"}),
        )
        .await
        .0
    );
}

#[tokio::test]
async fn desfazer_restaura_a_skill_e_ressincroniza_os_espelhos() {
    let amb = Ambiente::novo();
    let modulo = amb.abrir();
    manage(
        &modulo,
        "s1",
        json!({"action": "create", "name": "revisar", "description": "Revisa PRs", "content": CORPO}),
    )
    .await;
    manage(&modulo, "s1", json!({"action": "read", "name": "revisar"})).await;
    let (_, r) = manage(
        &modulo,
        "s1",
        json!({"action": "patch", "name": "revisar", "old_text": "cargo test", "new_text": "cargo clippy"}),
    )
    .await;
    let id_patch = r["mutations"][0].as_str().unwrap().to_string();
    let espelho = amb.espelhos("revisar")[0].join("SKILL.md");
    assert!(ler(&espelho).contains("cargo clippy"));

    // Desfaz o patch: a fonte e os espelhos voltam.
    modulo.desfazer(&id_patch, "usuario").unwrap();
    assert!(ler(&amb.biblioteca("revisar").join("SKILL.md")).contains("cargo test"));
    for e in amb.espelhos("revisar") {
        assert!(ler(&e.join("SKILL.md")).contains("cargo test"));
    }

    // Arquiva e desfaz o arquivamento: a skill volta e é espelhada de novo.
    manage(&modulo, "s1", json!({"action": "read", "name": "revisar"})).await;
    let (erro, r) = manage(
        &modulo,
        "s1",
        json!({"action": "archive", "name": "revisar"}),
    )
    .await;
    assert!(!erro, "{r}");
    assert!(!amb.biblioteca("revisar").exists());
    let arquivada = amb
        .cofre
        .join("Knowledge")
        .join("Skills Aprendidas")
        .join(".archive")
        .join("revisar");
    assert_eq!(
        serde_json::from_str::<Value>(&ler(&arquivada.join(ARQUIVO_USO))).unwrap()["state"],
        "arquivada"
    );
    assert!(amb.espelhos("revisar").iter().all(|p| !p.exists()));
    let id_archive = r["mutations"][0].as_str().unwrap().to_string();
    modulo.desfazer(&id_archive, "usuario").unwrap();
    assert!(amb.biblioteca("revisar").join("SKILL.md").is_file());
    assert!(amb
        .espelhos("revisar")
        .iter()
        .all(|p| p.join("SKILL.md").is_file()));

    // Desfazer a criação remove a fonte e os espelhos do app.
    let criacao = modulo
        .registro()
        .listar()
        .unwrap()
        .into_iter()
        .find(|e| e.acao == "create")
        .unwrap();
    // A criação foi seguida de outras mutações no mesmo arquivo: desfazer só vale se o conteúdo
    // atual for o que a criação gravou. Restaura esse estado desfazendo o patch já desfeito.
    let atual = ler(&amb.biblioteca("revisar").join("SKILL.md"));
    let gravado = String::from_utf8(
        modulo
            .registro()
            .ler_blob(criacao.hash_depois.as_deref().unwrap())
            .unwrap(),
    )
    .unwrap();
    assert_eq!(atual, gravado);
    modulo.desfazer(&criacao.id, "usuario").unwrap();
    assert!(!amb.biblioteca("revisar").join("SKILL.md").exists());
    assert!(amb.espelhos("revisar").iter().all(|p| !p.exists()));
}

#[tokio::test]
async fn uso_observado_nos_transcripts_alimenta_a_telemetria() {
    let amb = Ambiente::novo();
    let modulo = amb.abrir();
    manage(
        &modulo,
        "s1",
        json!({"action": "create", "name": "publicar-release",
               "description": "Publica release", "content": CORPO}),
    )
    .await;
    // Transcript do Claude Code com duas chamadas da tool Skill e uma leitura do SKILL.md.
    let pasta = amb
        .pessoal
        .join(".claude")
        .join("projects")
        .join("C--repos-app");
    fs::create_dir_all(&pasta).unwrap();
    let agora = chrono::Utc::now();
    let momento = |min: i64| {
        (agora - chrono::Duration::minutes(min))
            .to_rfc3339_opts(chrono::SecondsFormat::Millis, true)
    };
    let cwd = amb.repo.display().to_string();
    let caminho_skill = amb.espelhos("publicar-release")[0]
        .join("SKILL.md")
        .display()
        .to_string();
    let linhas = [
        json!({"type": "user", "timestamp": momento(30), "sessionId": "u1", "cwd": cwd,
               "message": {"role": "user", "content": [{"type": "text", "text": "publica a release"}]}}),
        json!({"type": "assistant", "timestamp": momento(29), "sessionId": "u1", "cwd": cwd,
               "message": {"role": "assistant", "stop_reason": "tool_use", "content": [
                   {"type": "tool_use", "id": "t1", "name": "Skill", "input": {"skill": "publicar-release"}}]}}),
        json!({"type": "user", "timestamp": momento(28), "sessionId": "u1", "cwd": cwd,
               "message": {"role": "user", "content": [
                   {"type": "tool_result", "tool_use_id": "t1", "content": "ok"}]}}),
        json!({"type": "assistant", "timestamp": momento(27), "sessionId": "u1", "cwd": cwd,
               "message": {"role": "assistant", "stop_reason": "tool_use", "content": [
                   {"type": "tool_use", "id": "t2", "name": "Read", "input": {"file_path": caminho_skill}}]}}),
        json!({"type": "user", "timestamp": momento(26), "sessionId": "u1", "cwd": cwd,
               "message": {"role": "user", "content": [
                   {"type": "tool_result", "tool_use_id": "t2", "content": "conteúdo"}]}}),
        json!({"type": "assistant", "timestamp": momento(25), "sessionId": "u1", "cwd": cwd,
               "message": {"role": "assistant", "stop_reason": "end_turn", "content": [
                   {"type": "text", "text": "Release publicada."}]}}),
    ];
    let texto: String = linhas.iter().map(|l| format!("{l}\n")).collect();
    fs::write(pasta.join("u1.jsonl"), texto).unwrap();

    let usos = {
        modulo.indexar_sessoes().unwrap();
        modulo.recall().usos_de_skills()
    };
    assert_eq!(
        usos.get("publicar-release").map(|u| u.0),
        Some(2),
        "{usos:?}"
    );
    let (_, status) = chamar(
        &modulo,
        "s1",
        "skill_usage_status",
        json!({"name": "publicar-release"}),
    )
    .await;
    let skill = &status["skills"][0];
    assert_eq!(skill["telemetry"]["use_count"], 2, "{status}");
    assert_eq!(skill["mirrors"].as_array().unwrap().len(), 3);
    assert!(skill["mirrors"]
        .as_array()
        .unwrap()
        .iter()
        .all(|m| m["status"] == "up_to_date"));
}
