//! Testes do binário de ponta a ponta, com pastas temporárias (nunca toca nos dados nem no cofre reais).

use std::fs;
use std::io::Write;
use std::net::TcpListener;
use std::path::Path;
use std::process::{Command, Stdio};

use tempfile::TempDir;

struct Ambiente {
    dados: TempDir,
    config_claude: TempDir,
    cofre: TempDir,
}

fn ambiente() -> Ambiente {
    let dados = tempfile::tempdir().unwrap();
    let config_claude = tempfile::tempdir().unwrap();
    let cofre = tempfile::tempdir().unwrap();
    let config = serde_json::json!({
        "versao": 1,
        "pasta_cofre": cofre.path(),
        "porta": 28457,
        "senha_hash": "x",
        "retencao_dias": 90
    });
    fs::write(dados.path().join("config.json"), config.to_string()).unwrap();
    Ambiente {
        dados,
        config_claude,
        cofre,
    }
}

fn rodar(amb: &Ambiente, evento: &str, entrada: &str) -> (Option<i32>, String) {
    rodar_como(amb, "claude", evento, entrada)
}

fn rodar_como(amb: &Ambiente, agente: &str, evento: &str, entrada: &str) -> (Option<i32>, String) {
    let mut filho = Command::new(env!("CARGO_BIN_EXE_ai-ecosystem-hook"))
        .args([agente, evento])
        .env("AI_ECOSYSTEM_DADOS", amb.dados.path())
        .env("CLAUDE_CONFIG_DIR", amb.config_claude.path())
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

fn grep_em(cwd: &Path) -> String {
    serde_json::json!({
        "session_id": "s",
        "cwd": cwd,
        "hook_event_name": "PreToolUse",
        "tool_name": "Grep",
        "tool_input": {"pattern": "x"}
    })
    .to_string()
}

#[test]
fn grep_dentro_do_cofre_com_servico_fora() {
    let amb = ambiente();
    let (codigo, saida) = rodar(&amb, "pretool", &grep_em(amb.cofre.path()));
    assert_eq!(codigo, Some(0));
    assert!(saida.contains("não está respondendo"), "{saida}");
    assert!(saida.contains("PreToolUse"), "{saida}");
    assert!(!saida.contains("permissionDecision"));
}

#[test]
fn grep_fora_do_cofre_com_servico_fora_avisa() {
    let amb = ambiente();
    let fora = tempfile::tempdir().unwrap();
    let (codigo, saida) = rodar(&amb, "pretool", &grep_em(fora.path()));
    assert_eq!(codigo, Some(0));
    assert!(saida.contains("não está respondendo"), "{saida}");
    assert!(saida.contains("PreToolUse"), "{saida}");
}

#[test]
fn stdin_invalido_sem_saida() {
    let amb = ambiente();
    let (codigo, saida) = rodar(&amb, "pretool", "isto não é json");
    assert_eq!(codigo, Some(0));
    assert!(saida.trim().is_empty(), "{saida}");
}

#[test]
fn falha_com_servico_fora() {
    let amb = ambiente();
    let entrada = r#"{"hook_event_name":"PostToolUseFailure","tool_name":"mcp__AI-Ecosystem__search","cwd":"C:\\x"}"#;
    let (codigo, saida) = rodar(&amb, "falha", entrada);
    assert_eq!(codigo, Some(0));
    assert!(saida.contains("PostToolUseFailure"), "{saida}");
    assert!(saida.contains("não está respondendo"), "{saida}");
}

/// Abre uma porta local, grava o servico.json e o .claude.json com a entrada AI-Ecosystem.
fn servico_no_ar(amb: &Ambiente) -> TcpListener {
    let escuta = TcpListener::bind("127.0.0.1:0").unwrap();
    let porta = escuta.local_addr().unwrap().port();
    let descoberta = serde_json::json!({
        "porta": porta, "pid": 1, "versao": "0", "iniciado_em": "x"
    });
    fs::write(
        amb.dados.path().join("servico.json"),
        descoberta.to_string(),
    )
    .unwrap();
    let claude = serde_json::json!({
        "mcpServers": {
            "AI-Ecosystem": {"type": "http", "url": format!("http://127.0.0.1:{porta}/mcp")}
        }
    });
    fs::write(
        amb.config_claude.path().join(".claude.json"),
        claude.to_string(),
    )
    .unwrap();
    escuta
}

#[test]
fn servico_no_ar_com_nome() {
    let amb = ambiente();
    let escuta = servico_no_ar(&amb);
    let (codigo, saida) = rodar(&amb, "pretool", &grep_em(amb.cofre.path()));
    assert_eq!(codigo, Some(0));
    assert!(saida.contains("mcp__AI-Ecosystem__search"), "{saida}");
    assert!(saida.contains("Dentro do cofre"), "{saida}");
    drop(escuta);
}

#[test]
fn servico_no_ar_fora_do_cofre_cita_caminho_absoluto() {
    let amb = ambiente();
    let escuta = servico_no_ar(&amb);
    let fora = tempfile::tempdir().unwrap();
    let (codigo, saida) = rodar(&amb, "pretool", &grep_em(fora.path()));
    assert_eq!(codigo, Some(0));
    assert!(saida.contains("mcp__AI-Ecosystem__search"), "{saida}");
    assert!(saida.contains("caminho absoluto"), "{saida}");
    assert!(!saida.contains("permissionDecision"), "{saida}");
    drop(escuta);
}

fn pretool_antigravity(nome: &str, caminho: &Path) -> String {
    serde_json::json!({
        "toolCall": {"name": nome, "args": {"SearchPath": caminho, "Query": "x"}},
        "workspacePaths": [caminho],
        "conversationId": "c1"
    })
    .to_string()
}

fn invocacao(conversa: &str) -> String {
    serde_json::json!({
        "invocationNum": 1,
        "initialNumSteps": 0,
        "conversationId": conversa,
        "workspacePaths": []
    })
    .to_string()
}

#[test]
fn antigravity_grep_dentro_do_cofre_com_servico_fora() {
    let amb = ambiente();
    let entrada = pretool_antigravity("grep_search", amb.cofre.path());
    let (codigo, saida) = rodar_como(&amb, "antigravity", "pretool", &entrada);
    assert_eq!(codigo, Some(0));
    let valor: serde_json::Value = serde_json::from_str(saida.trim()).unwrap();
    assert_eq!(valor["decision"], "allow");
    assert!(
        valor["reason"]
            .as_str()
            .unwrap()
            .contains("não está respondendo"),
        "{saida}"
    );
}

#[test]
fn antigravity_grep_fora_do_cofre_com_servico_no_ar() {
    let amb = ambiente();
    let escuta = servico_no_ar(&amb);
    let fora = tempfile::tempdir().unwrap();
    let entrada = pretool_antigravity("grep_search", fora.path());
    let (codigo, saida) = rodar_como(&amb, "antigravity", "pretool", &entrada);
    assert_eq!(codigo, Some(0));
    let valor: serde_json::Value = serde_json::from_str(saida.trim()).unwrap();
    assert_eq!(valor["decision"], "allow");
    assert!(
        valor["reason"]
            .as_str()
            .unwrap()
            .contains("caminho absoluto"),
        "{saida}"
    );
    drop(escuta);
}

#[test]
fn antigravity_run_command_sem_saida() {
    let amb = ambiente();
    let entrada = serde_json::json!({
        "toolCall": {"name": "run_command", "args": {"CommandLine": "grep x"}},
        "conversationId": "c1"
    })
    .to_string();
    let (codigo, saida) = rodar_como(&amb, "antigravity", "pretool", &entrada);
    assert_eq!(codigo, Some(0));
    assert!(saida.trim().is_empty(), "{saida}");
}

#[test]
fn antigravity_invocacao_avisa_uma_vez_por_conversa() {
    let amb = ambiente();
    let (codigo, primeira) = rodar_como(&amb, "antigravity", "invocacao", &invocacao("c1"));
    assert_eq!(codigo, Some(0));
    let valor: serde_json::Value = serde_json::from_str(primeira.trim()).unwrap();
    let texto = valor["injectSteps"][0]["systemMessage"]["systemMessage"]
        .as_str()
        .unwrap();
    assert!(texto.contains("não está respondendo"), "{primeira}");
    let (_, segunda) = rodar_como(&amb, "antigravity", "invocacao", &invocacao("c1"));
    assert_eq!(segunda.trim(), "{}");
    let (_, outra) = rodar_como(&amb, "antigravity", "invocacao", &invocacao("c2"));
    assert!(outra.contains("injectSteps"), "{outra}");
    assert!(amb.dados.path().join("hook-avisos.json").exists());
}

#[test]
fn antigravity_invocacao_com_servico_no_ar() {
    let amb = ambiente();
    let escuta = servico_no_ar(&amb);
    let (codigo, saida) = rodar_como(&amb, "antigravity", "invocacao", &invocacao("c1"));
    assert_eq!(codigo, Some(0));
    assert_eq!(saida.trim(), "{}");
    drop(escuta);
}

#[test]
fn antigravity_stdin_invalido_sem_saida() {
    let amb = ambiente();
    for evento in ["pretool", "invocacao"] {
        let (codigo, saida) = rodar_como(&amb, "antigravity", evento, "isto não é json");
        assert_eq!(codigo, Some(0));
        assert!(saida.trim().is_empty(), "{saida}");
    }
}

#[test]
fn claude_stdin_com_bom() {
    let amb = ambiente();
    let entrada = format!("\u{feff}{}", grep_em(amb.cofre.path()));
    let (codigo, saida) = rodar(&amb, "pretool", &entrada);
    assert_eq!(codigo, Some(0));
    assert!(saida.contains("não está respondendo"), "{saida}");
    let (_, sem_bom) = rodar(&amb, "pretool", &grep_em(amb.cofre.path()));
    assert_eq!(saida, sem_bom);
}

// ---- AIE-222: dica da `code_search` (testes de contrato com as amostras de `fixtures/`) ----

/// Lê uma amostra de `tests/fixtures/` (sem o bloco `_fixture`, que só anota a origem e a versão).
fn amostra(nome: &str) -> serde_json::Value {
    let caminho = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests")
        .join("fixtures")
        .join(nome);
    let mut valor: serde_json::Value =
        serde_json::from_slice(&fs::read(&caminho).unwrap()).unwrap();
    let nota = valor.as_object_mut().unwrap().remove("_fixture").unwrap();
    assert!(nota["origem"].is_string() && nota["versao_do_agente"].is_string());
    valor
}

/// Repositório de teste com `graphify-out/graph.json` e as pastas `crates` e `ui`.
fn repo_com_grafo() -> tempfile::TempDir {
    let repo = tempfile::tempdir().unwrap();
    fs::create_dir_all(repo.path().join("graphify-out")).unwrap();
    fs::write(repo.path().join("graphify-out/graph.json"), "{}").unwrap();
    fs::create_dir_all(repo.path().join("crates")).unwrap();
    fs::create_dir_all(repo.path().join("ui")).unwrap();
    repo
}

fn claude_grep(sessao: &str, cwd: &Path, alvo: &Path) -> String {
    let mut entrada = amostra("claude_pretool_grep.json");
    entrada["session_id"] = sessao.into();
    entrada["cwd"] = cwd.to_string_lossy().as_ref().into();
    entrada["tool_input"]["path"] = alvo.to_string_lossy().as_ref().into();
    entrada.to_string()
}

fn claude_bash(sessao: &str, cwd: &Path, comando: &str) -> String {
    let mut entrada = amostra("claude_pretool_bash_busca.json");
    entrada["session_id"] = sessao.into();
    entrada["cwd"] = cwd.to_string_lossy().as_ref().into();
    entrada["tool_input"]["command"] = comando.into();
    entrada.to_string()
}

fn contexto_de(saida: &str) -> String {
    let valor: serde_json::Value = serde_json::from_str(saida.trim()).unwrap();
    assert_eq!(valor["hookSpecificOutput"]["hookEventName"], "PreToolUse");
    valor["hookSpecificOutput"]["additionalContext"]
        .as_str()
        .unwrap()
        .to_string()
}

#[test]
fn claude_grep_em_repositorio_com_grafo_sugere_a_code_search_uma_vez_por_sessao() {
    let amb = ambiente();
    let escuta = servico_no_ar(&amb);
    let repo = repo_com_grafo();
    let alvo = repo.path().join("crates");
    let entrada = claude_grep("s1", repo.path(), &alvo);

    let (codigo, primeira) = rodar(&amb, "pretool", &entrada);
    assert_eq!(codigo, Some(0));
    let texto = contexto_de(&primeira);
    assert!(texto.contains("mcp__AI-Ecosystem__code_search"), "{texto}");
    assert!(
        texto.contains("ToolSearch select:mcp__AI-Ecosystem__code_search"),
        "{texto}"
    );
    assert!(texto.contains("code_impact"), "{texto}");
    assert!(texto.contains("candidatos"), "{texto}");
    // A dica nova vem à frente e a de sempre (search, find e get_section) continua.
    assert!(texto.contains("mcp__AI-Ecosystem__search"), "{texto}");
    assert!(texto.find("code_search").unwrap() < texto.find("mcp__AI-Ecosystem__search").unwrap());
    // Só avisa: nunca decide permissão.
    assert!(!primeira.contains("permissionDecision"), "{primeira}");
    assert!(amb.dados.path().join("hook-dicas-codigo.json").exists());

    // Mesma sessão e mesmo repositório (mesmo em outra pasta dele): só o aviso de sempre.
    let (_, segunda) = rodar(&amb, "pretool", &entrada);
    let texto = contexto_de(&segunda);
    assert!(!texto.contains("code_search"), "{texto}");
    assert!(texto.contains("mcp__AI-Ecosystem__search"), "{texto}");
    let outra_pasta = claude_grep("s1", repo.path(), &repo.path().join("ui"));
    let (_, saida) = rodar(&amb, "pretool", &outra_pasta);
    assert!(!contexto_de(&saida).contains("code_search"));

    // Outra sessão no mesmo repositório avisa de novo.
    let (_, outra_sessao) = rodar(&amb, "pretool", &claude_grep("s2", repo.path(), &alvo));
    assert!(contexto_de(&outra_sessao).contains("code_search"));
    // Outro repositório com grafo na mesma sessão também.
    let outro = repo_com_grafo();
    let (_, outro_repo) = rodar(
        &amb,
        "pretool",
        &claude_grep("s1", outro.path(), &outro.path().join("crates")),
    );
    assert!(contexto_de(&outro_repo).contains("code_search"));
    drop(escuta);
}

#[test]
fn claude_busca_no_shell_usa_o_cwd_e_comando_sem_busca_fica_calado() {
    let amb = ambiente();
    let escuta = servico_no_ar(&amb);
    let repo = repo_com_grafo();
    let fundo = repo.path().join("crates");

    let busca = claude_bash("s1", &fundo, "rg -n montar_estado .");
    let (codigo, saida) = rodar(&amb, "pretool", &busca);
    assert_eq!(codigo, Some(0));
    assert!(contexto_de(&saida).contains("code_search"), "{saida}");
    let listar = claude_bash("s1", &fundo, "Get-ChildItem -Recurse");
    let (_, de_novo) = rodar(&amb, "pretool", &listar);
    assert!(!contexto_de(&de_novo).contains("code_search"));

    // Comando que não é busca: nenhuma saída, e a dica fica guardada para a primeira busca.
    let (codigo, calado) = rodar(&amb, "pretool", &claude_bash("s7", &fundo, "git status"));
    assert_eq!(codigo, Some(0));
    assert!(calado.trim().is_empty(), "{calado}");
    let (_, depois) = rodar(&amb, "pretool", &claude_bash("s7", &fundo, "grep -r x ."));
    assert!(contexto_de(&depois).contains("code_search"));
    drop(escuta);
}

#[test]
fn claude_sem_grafo_ou_com_servico_fora_nao_sugere_a_code_search() {
    let amb = ambiente();
    let sem_grafo = tempfile::tempdir().unwrap();
    // Serviço fora do ar: só o aviso de que o app não responde, mesmo em repositório com grafo.
    let repo = repo_com_grafo();
    let (_, fora) = rodar(
        &amb,
        "pretool",
        &claude_grep("s1", repo.path(), repo.path()),
    );
    let texto = contexto_de(&fora);
    assert!(texto.contains("não está respondendo"), "{texto}");
    assert!(!texto.contains("code_search"), "{texto}");
    assert!(!amb.dados.path().join("hook-dicas-codigo.json").exists());

    let escuta = servico_no_ar(&amb);
    let entrada = claude_grep("s1", sem_grafo.path(), sem_grafo.path());
    let (_, sem) = rodar(&amb, "pretool", &entrada);
    let texto = contexto_de(&sem);
    assert!(!texto.contains("code_search"), "{texto}");
    assert!(texto.contains("mcp__AI-Ecosystem__search"), "{texto}");
    // O aviso que não saiu não gasta a dica: o repositório com grafo ainda a recebe.
    let (_, com) = rodar(
        &amb,
        "pretool",
        &claude_grep("s1", repo.path(), repo.path()),
    );
    assert!(contexto_de(&com).contains("code_search"));
    drop(escuta);
}

fn antigravity_de(nome_amostra: &str, conversa: &str, repo: &Path, alvo: &Path) -> String {
    let mut entrada = amostra(nome_amostra);
    entrada["conversationId"] = conversa.into();
    entrada["workspacePaths"] = serde_json::json!([repo]);
    let args = entrada["toolCall"]["args"].as_object_mut().unwrap();
    for chave in ["SearchPath", "SearchDirectory"] {
        if args.contains_key(chave) {
            args.insert(chave.to_string(), alvo.to_string_lossy().as_ref().into());
        }
    }
    entrada.to_string()
}

#[test]
fn antigravity_sugere_a_code_search_uma_vez_por_conversa_e_nunca_bloqueia() {
    let amb = ambiente();
    let escuta = servico_no_ar(&amb);
    let repo = repo_com_grafo();
    let grep = antigravity_de(
        "antigravity_pretool_grep_search.json",
        "c1",
        repo.path(),
        &repo.path().join("crates"),
    );

    let (codigo, primeira) = rodar_como(&amb, "antigravity", "pretool", &grep);
    assert_eq!(codigo, Some(0));
    let valor: serde_json::Value = serde_json::from_str(primeira.trim()).unwrap();
    assert_eq!(valor["decision"], "allow");
    let motivo = valor["reason"].as_str().unwrap();
    assert!(
        motivo.starts_with("Este repositório tem grafo de código"),
        "{motivo}"
    );
    assert!(motivo.contains("code_search"), "{motivo}");
    assert!(motivo.contains("não bloqueia"), "{motivo}");
    // A dica de sempre continua depois dela.
    assert!(motivo.contains("caminho absoluto"), "{motivo}");
    assert!(
        !primeira.contains("\"deny\"") && !primeira.contains("\"ask\""),
        "{primeira}"
    );

    // Mesma conversa e repositório: só a dica de sempre, pelo grep_search e pelo find_by_name.
    let (_, segunda) = rodar_como(&amb, "antigravity", "pretool", &grep);
    let valor: serde_json::Value = serde_json::from_str(segunda.trim()).unwrap();
    assert_eq!(valor["decision"], "allow");
    assert!(!valor["reason"].as_str().unwrap().contains("code_search"));
    let find = antigravity_de(
        "antigravity_pretool_find_by_name.json",
        "c1",
        repo.path(),
        &repo.path().join("ui"),
    );
    let (_, achar) = rodar_como(&amb, "antigravity", "pretool", &find);
    assert!(!achar.contains("code_search"), "{achar}");

    // Outra conversa avisa de novo, também pelo find_by_name.
    let find_c2 = antigravity_de(
        "antigravity_pretool_find_by_name.json",
        "c2",
        repo.path(),
        &repo.path().join("ui"),
    );
    let (_, nova) = rodar_como(&amb, "antigravity", "pretool", &find_c2);
    let valor: serde_json::Value = serde_json::from_str(nova.trim()).unwrap();
    assert_eq!(valor["decision"], "allow");
    assert!(valor["reason"].as_str().unwrap().contains("code_search"));
    drop(escuta);
}

#[test]
fn antigravity_sem_grafo_com_servico_fora_ou_em_outra_tool_nao_sugere() {
    let amb = ambiente();
    let repo = repo_com_grafo();
    let grep = antigravity_de(
        "antigravity_pretool_grep_search.json",
        "c1",
        repo.path(),
        repo.path(),
    );
    // Serviço fora do ar: só o aviso de que o app não responde.
    let (_, fora) = rodar_como(&amb, "antigravity", "pretool", &grep);
    assert!(fora.contains("não está respondendo"), "{fora}");
    assert!(!fora.contains("code_search"), "{fora}");

    let escuta = servico_no_ar(&amb);
    let sem_grafo = tempfile::tempdir().unwrap();
    let sem = antigravity_de(
        "antigravity_pretool_grep_search.json",
        "c1",
        sem_grafo.path(),
        sem_grafo.path(),
    );
    let (_, saida) = rodar_como(&amb, "antigravity", "pretool", &sem);
    assert!(!saida.contains("code_search"), "{saida}");
    // `run_command` segue sem saída (não há como só avisar: o hook teria de aprovar o comando).
    let mut comando = amostra("antigravity_pretool_grep_search.json");
    comando["toolCall"] =
        serde_json::json!({"name": "run_command", "args": {"CommandLine": "rg x"}});
    comando["workspacePaths"] = serde_json::json!([repo.path()]);
    let (_, calado) = rodar_como(&amb, "antigravity", "pretool", &comando.to_string());
    assert!(calado.trim().is_empty(), "{calado}");
    // A invocação (PreInvocation) só trata o app fechado: não traz a dica de busca.
    let (_, invoc) = rodar_como(&amb, "antigravity", "invocacao", &invocacao("c9"));
    assert_eq!(invoc.trim(), "{}");
    drop(escuta);
}

#[test]
fn sem_identificador_de_sessao_a_dica_nao_repete_a_cada_busca() {
    let amb = ambiente();
    let escuta = servico_no_ar(&amb);
    let repo = repo_com_grafo();
    let mut entrada = amostra("claude_pretool_grep.json");
    entrada.as_object_mut().unwrap().remove("session_id");
    entrada["cwd"] = repo.path().to_string_lossy().as_ref().into();
    entrada["tool_input"]["path"] = repo.path().to_string_lossy().as_ref().into();
    let (_, primeira) = rodar(&amb, "pretool", &entrada.to_string());
    assert!(contexto_de(&primeira).contains("code_search"));
    let (_, segunda) = rodar(&amb, "pretool", &entrada.to_string());
    assert!(!contexto_de(&segunda).contains("code_search"));
    drop(escuta);
}

// --- Grok Build ---------------------------------------------------------------------------

/// Roda o hook com variáveis de ambiente extras (as do Grok Build, por exemplo).
fn rodar_com_ambiente(
    amb: &Ambiente,
    agente: &str,
    evento: &str,
    entrada: &str,
    extras: &[(&str, &str)],
) -> (Option<i32>, String) {
    let mut comando = Command::new(env!("CARGO_BIN_EXE_ai-ecosystem-hook"));
    comando
        .args([agente, evento])
        .env("AI_ECOSYSTEM_DADOS", amb.dados.path())
        .env("CLAUDE_CONFIG_DIR", amb.config_claude.path())
        .env_remove("CURSOR_VERSION")
        .env_remove("CURSOR_PROJECT_DIR");
    for (nome, valor) in extras {
        comando.env(nome, valor);
    }
    let mut filho = comando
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

/// Caminho no formato do `workspace_roots` do Grok Build no Windows (`/C:/...`).
fn raiz_grok(caminho: &Path) -> String {
    let texto = caminho.display().to_string().replace('\\', "/");
    if texto.starts_with('/') {
        texto
    } else {
        format!("/{texto}")
    }
}

#[test]
fn grok_grep_dentro_do_cofre_com_servico_fora_da_contexto() {
    let amb = ambiente();
    let entrada = serde_json::json!({
        "conversation_id": "g1",
        "hook_event_name": "preToolUse",
        "cursor_version": "3.32.25",
        "workspace_roots": [raiz_grok(amb.cofre.path())],
        "tool_name": "Grep",
        "tool_input": {"pattern": "x", "path": amb.cofre.path()}
    })
    .to_string();
    let (codigo, saida) = rodar_com_ambiente(&amb, "grok", "pretool", &entrada, &[]);
    assert_eq!(codigo, Some(0));
    let valor: serde_json::Value = serde_json::from_str(saida.trim()).unwrap();
    assert!(valor["additional_context"].as_str().is_some(), "{saida}");
    // Só avisa: nunca decide a permissão.
    assert!(valor.get("permission").is_none(), "{saida}");
}

#[test]
fn grok_stdin_invalido_sem_saida() {
    let amb = ambiente();
    let (codigo, saida) = rodar_com_ambiente(&amb, "grok", "pretool", "lixo", &[]);
    assert_eq!(codigo, Some(0));
    assert!(saida.trim().is_empty(), "{saida}");
}

#[test]
fn grok_stop_grava_spool_e_uso_sem_prompt() {
    let amb = ambiente();
    let entrada = serde_json::json!({
        "conversation_id": "conv-1",
        "hook_event_name": "stop",
        "cursor_version": "3.32.25",
        "workspace_roots": [raiz_grok(amb.cofre.path())],
        "transcript_path": "c:/x/conv-1.jsonl",
        "input_tokens": 50,
        "output_tokens": 5,
        "cache_read_tokens": 700,
        "cache_write_tokens": 0,
        "prompt": "texto secreto"
    })
    .to_string();
    let (codigo, saida) = rodar_com_ambiente(&amb, "grok", "log", &entrada, &[]);
    assert_eq!(codigo, Some(0));
    assert!(saida.trim().is_empty(), "{saida}");
    let spool = amb.dados.path().join("logs").join("spool");
    let arquivos: Vec<_> = fs::read_dir(&spool).unwrap().flatten().collect();
    assert_eq!(arquivos.len(), 1);
    let conteudo = fs::read_to_string(arquivos[0].path()).unwrap();
    assert!(conteudo.contains("\"agente\":\"grok\""), "{conteudo}");
    assert!(!conteudo.contains("texto secreto"));
    let uso = fs::read_to_string(
        amb.dados
            .path()
            .join("logs")
            .join("uso-grok")
            .join("conv-1.jsonl"),
    )
    .unwrap();
    assert!(uso.contains("\"cache_leitura\":700"), "{uso}");
    assert!(!uso.contains("texto secreto"));
}

#[test]
fn hook_do_claude_fica_calado_dentro_do_grok() {
    let amb = ambiente();
    // Pelo ambiente que o Grok Build passa aos hooks.
    let (codigo, saida) = rodar_com_ambiente(
        &amb,
        "claude",
        "pretool",
        &grep_em(amb.cofre.path()),
        &[
            ("CURSOR_VERSION", "3.32.25"),
            ("CURSOR_PROJECT_DIR", "c:/x"),
        ],
    );
    assert_eq!(codigo, Some(0));
    assert!(saida.trim().is_empty(), "{saida}");
    // Pela entrada (o Grok Build manda `cursor_version` em todo evento).
    let mut entrada: serde_json::Value = serde_json::from_str(&grep_em(amb.cofre.path())).unwrap();
    entrada["cursor_version"] = serde_json::json!("3.32.25");
    let (codigo, saida) = rodar_com_ambiente(&amb, "claude", "pretool", &entrada.to_string(), &[]);
    assert_eq!(codigo, Some(0));
    assert!(saida.trim().is_empty(), "{saida}");
    // Sem nada do Grok, o hook do Claude segue avisando.
    let (_, saida) = rodar_com_ambiente(&amb, "claude", "pretool", &grep_em(amb.cofre.path()), &[]);
    assert!(!saida.trim().is_empty());
}
