//! Testes de integração com os agentes: hook do Claude Code e registro do MCP.
//! Tudo roda em pastas temporárias; nunca toca nos arquivos reais do usuário.

use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};

use ai_ecosystem_core::integracao::{
    apontar_para_app, apontar_para_obsidian, caminho_config, caminho_hooks_antigravity,
    instalar_hook_antigravity, instalar_hook_claude, listar_entradas, nome_servidor_claude,
    remover_hook_antigravity, remover_hook_claude, situacao_hook_antigravity, situacao_hook_claude,
    AlvoMcp, TipoAgente, NOME_EXE_HOOK,
};
use ai_ecosystem_core::servico::Servico;
use ai_ecosystem_core::{pastas, ErroNucleo};
use serde_json::{json, Value};

const PORTA_PLUGIN: u16 = 27150;
const PORTA_APP: u16 = 28457;

/// Os testes do Claude Code leem CLAUDE_CONFIG_DIR; este trinco impede que corram juntos.
static TRAVA: tokio::sync::Mutex<()> = tokio::sync::Mutex::const_new(());

fn token_antigo() -> String {
    format!("aie_{}", "0".repeat(64))
}

fn ler(caminho: &Path) -> Value {
    serde_json::from_str(&fs::read_to_string(caminho).unwrap()).unwrap()
}

fn escrever(caminho: &Path, valor: &Value) {
    fs::create_dir_all(caminho.parent().unwrap()).unwrap();
    fs::write(caminho, serde_json::to_string_pretty(valor).unwrap()).unwrap();
}

fn porta_livre() -> u16 {
    let ouvinte = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    ouvinte.local_addr().unwrap().port()
}

fn comando_antigo(evento: &str) -> String {
    format!(
        "node \"C:/cofre/.claude/ai-ecosystem/hooks/ai-ecosystem-hook.mjs\" ai-ecosystem {evento}"
    )
}

fn gancho(comando: &str) -> Value {
    json!({ "type": "command", "command": comando, "timeout": 10 })
}

/// Todos os comandos de hook de um evento.
fn comandos(settings: &Value, evento: &str) -> Vec<String> {
    settings["hooks"][evento]
        .as_array()
        .map(|grupos| {
            grupos
                .iter()
                .flat_map(|g| g["hooks"].as_array().cloned().unwrap_or_default())
                .map(|h| h["command"].as_str().unwrap().to_string())
                .collect()
        })
        .unwrap_or_default()
}

/// Settings como o do plugin antigo, com um hook de outro módulo no meio.
fn settings_do_plugin() -> Value {
    json!({
        "permissions": { "allow": ["Bash(ls)"] },
        "hooks": {
            "SessionStart": [
                { "hooks": [ gancho(&comando_antigo("resumo")) ] }
            ],
            "PreToolUse": [
                {
                    "matcher": "Grep|Glob|Bash|PowerShell|Write",
                    "hooks": [ gancho(&comando_antigo("despacho")) ]
                },
                {
                    "matcher": "Bash",
                    "hooks": [ gancho("node \"C:/cofre/.claude/ai-log-manager/hook.mjs\" ai-log-manager stop") ]
                }
            ],
            "PostToolUseFailure": [
                {
                    "matcher": "mcp__.*",
                    "hooks": [ gancho(&comando_antigo("falha")) ]
                }
            ]
        }
    })
}

/// Pasta temporária com o settings do plugin e um exe falso.
fn cenario_hook() -> (tempfile::TempDir, PathBuf, PathBuf, PathBuf) {
    let pasta = tempfile::tempdir().unwrap();
    let settings = pasta.path().join("cofre").join("settings.local.json");
    escrever(&settings, &settings_do_plugin());
    let exe = pasta.path().join(NOME_EXE_HOOK);
    fs::write(&exe, b"exe").unwrap();
    let backups = pasta.path().join(pastas::PASTA_BACKUPS);
    (pasta, settings, exe, backups)
}

#[test]
fn instala_hook_troca_os_do_nucleo_e_mantem_resumo() {
    let (_pasta, settings, exe, backups) = cenario_hook();
    let antes = situacao_hook_claude(&settings, &exe);
    assert!(antes.nucleo_antigo);
    assert!(!antes.instalado);
    assert!(antes.exe_existe);

    instalar_hook_claude(&settings, &exe, &backups).unwrap();

    let json = ler(&settings);
    assert_eq!(json["permissions"]["allow"][0], "Bash(ls)");
    assert_eq!(
        comandos(&json, "SessionStart"),
        vec![comando_antigo("resumo")]
    );
    let pre = comandos(&json, "PreToolUse");
    assert_eq!(pre.len(), 2);
    assert!(pre[0].contains("ai-log-manager stop"));
    assert_eq!(pre[1], format!("\"{}\" claude pretool", exe.display()));
    let falha = comandos(&json, "PostToolUseFailure");
    assert_eq!(falha, vec![format!("\"{}\" claude falha", exe.display())]);
    let texto = json.to_string();
    assert!(!texto.contains("ai-ecosystem despacho"));
    assert!(!texto.contains("ai-ecosystem falha"));
    let grupo_novo = &json["hooks"]["PreToolUse"][1];
    assert_eq!(grupo_novo["matcher"], "Grep|Glob|Bash|PowerShell");
    assert_eq!(grupo_novo["hooks"][0]["timeout"], 5);

    let depois = situacao_hook_claude(&settings, &exe);
    assert!(depois.instalado);
    assert!(!depois.nucleo_antigo);
}

#[test]
fn instalar_duas_vezes_nao_duplica() {
    let (_pasta, settings, exe, backups) = cenario_hook();

    instalar_hook_claude(&settings, &exe, &backups).unwrap();
    let primeira = ler(&settings);
    instalar_hook_claude(&settings, &exe, &backups).unwrap();

    assert_eq!(ler(&settings), primeira);
    assert_eq!(comandos(&primeira, "PreToolUse").len(), 2);
    assert_eq!(comandos(&primeira, "PostToolUseFailure").len(), 1);
}

#[test]
fn instalar_cria_o_settings_quando_ausente() {
    let pasta = tempfile::tempdir().unwrap();
    let settings = pasta.path().join(".claude").join("settings.local.json");
    let exe = pasta.path().join(NOME_EXE_HOOK);

    instalar_hook_claude(&settings, &exe, &pasta.path().join("backups")).unwrap();

    assert!(situacao_hook_claude(&settings, &exe).instalado);
    assert!(!situacao_hook_claude(&settings, &exe).exe_existe);
}

#[test]
fn remover_tira_so_os_nossos() {
    let (_pasta, settings, exe, backups) = cenario_hook();
    instalar_hook_claude(&settings, &exe, &backups).unwrap();

    remover_hook_claude(&settings, &backups).unwrap();

    let json = ler(&settings);
    assert_eq!(
        comandos(&json, "SessionStart"),
        vec![comando_antigo("resumo")]
    );
    let pre = comandos(&json, "PreToolUse");
    assert_eq!(pre.len(), 1);
    assert!(pre[0].contains("ai-log-manager stop"));
    assert!(comandos(&json, "PostToolUseFailure").is_empty());
    assert!(!json.to_string().contains(NOME_EXE_HOOK));
    // Os hooks antigos não voltam.
    assert!(!json.to_string().contains("ai-ecosystem despacho"));
    let situacao = situacao_hook_claude(&settings, &exe);
    assert!(!situacao.instalado);
    assert!(!situacao.nucleo_antigo);
}

#[test]
fn backup_mantem_cinco() {
    let (_pasta, settings, exe, backups) = cenario_hook();

    for _ in 0..7 {
        instalar_hook_claude(&settings, &exe, &backups).unwrap();
    }

    let baks: Vec<_> = fs::read_dir(&backups)
        .unwrap()
        .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
        .filter(|n| n.starts_with("settings.local.json.") && n.ends_with(".bak"))
        .collect();
    assert_eq!(baks.len(), 5, "{baks:?}");
}

/// Escreve o .claude.json do teste e devolve o caminho.
fn escrever_claude_json(pessoal: &Path) -> PathBuf {
    let arquivo = pessoal.join(".claude.json");
    escrever(
        &arquivo,
        &json!({
            "numStartups": 42,
            "theme": "dark",
            "mcpServers": {
                "AI-Ecosystem": {
                    "type": "http",
                    "url": "http://127.0.0.1:27150/mcp",
                    "headers": { "Authorization": format!("Bearer {}", token_antigo()) },
                    "alwaysLoad": true
                },
                "atlassian": { "command": "npx", "args": ["-y", "mcp-remote"] }
            },
            "projects": { "C:/x": { "allowedTools": [] } }
        }),
    );
    arquivo
}

#[tokio::test]
async fn aponta_claude_para_o_app_e_volta() {
    let _trava = TRAVA.lock().await;
    std::env::remove_var("CLAUDE_CONFIG_DIR");
    let dados = tempfile::tempdir().unwrap();
    let cofre = tempfile::tempdir().unwrap();
    let pessoal = tempfile::tempdir().unwrap();
    let porta = porta_livre();
    let mut servico = Servico::novo(dados.path().to_path_buf()).unwrap();
    servico
        .configurar(
            cofre.path().to_path_buf(),
            u32::from(porta),
            "senha-de-teste",
        )
        .await
        .unwrap();
    let arquivo = escrever_claude_json(pessoal.path());
    assert_eq!(
        arquivo,
        caminho_config(TipoAgente::ClaudeCode, pessoal.path())
    );
    let chaves_antes: Vec<String> = ler(&arquivo).as_object().unwrap().keys().cloned().collect();

    let trocadas = servico
        .apontar_agente(TipoAgente::ClaudeCode, pessoal.path())
        .unwrap();

    assert_eq!(trocadas, vec!["AI-Ecosystem".to_string()]);
    let depois = ler(&arquivo);
    let entrada = &depois["mcpServers"]["AI-Ecosystem"];
    assert_eq!(entrada["url"], format!("http://127.0.0.1:{porta}/mcp"));
    let cabecalho = entrada["headers"]["Authorization"].as_str().unwrap();
    assert!(cabecalho.starts_with("Bearer "));
    assert_ne!(cabecalho, format!("Bearer {}", token_antigo()));
    assert_eq!(entrada["alwaysLoad"], true);
    assert_eq!(entrada["type"], "http");
    assert_eq!(depois["numStartups"], 42);
    assert_eq!(depois["mcpServers"]["atlassian"]["command"], "npx");
    let chaves_depois: Vec<String> = depois.as_object().unwrap().keys().cloned().collect();
    assert_eq!(chaves_antes, chaves_depois);
    let resumo = servico.clientes_resumo().unwrap();
    let cliente = resumo.iter().find(|c| c.agente == "claude-code").unwrap();
    assert!(cliente.tem_token_plugin);
    assert_eq!(
        nome_servidor_claude(pessoal.path(), porta, PORTA_PLUGIN).as_deref(),
        Some("AI-Ecosystem")
    );
    let saude = servico
        .saude_agentes(pessoal.path(), &pessoal.path().join(NOME_EXE_HOOK))
        .unwrap();
    assert_eq!(saude.len(), 3);
    assert_eq!(saude[2].agente, TipoAgente::GrokBuild);
    assert!(saude[2].hook.as_ref().is_some_and(|h| !h.instalado));
    assert_eq!(saude[0].agente, TipoAgente::ClaudeCode);
    assert_eq!(saude[0].entradas.len(), 1);
    assert_eq!(saude[0].entradas[0].aponta_para, AlvoMcp::App);
    assert!(saude[0].cliente.is_some());
    assert!(saude[0].hook.is_some());
    assert!(saude[1].hook.is_some());
    assert!(!saude[1].config_existe);

    let voltou = servico
        .voltar_agente(TipoAgente::ClaudeCode, pessoal.path())
        .unwrap();

    assert_eq!(voltou, vec!["AI-Ecosystem".to_string()]);
    let final_ = ler(&arquivo);
    assert!(final_["mcpServers"].get("AI-Ecosystem").is_none());
    assert_eq!(final_["mcpServers"]["atlassian"]["command"], "npx");
    assert!(servico
        .clientes_resumo()
        .unwrap()
        .iter()
        .all(|c| c.agente != "claude-code"));
    // Os backups ficam na pasta de dados.
    assert!(dados.path().join(pastas::PASTA_BACKUPS).is_dir());
    servico.travar().await.unwrap();
}

#[tokio::test]
async fn registra_o_grok_build_no_app_e_remove() {
    let _trava = TRAVA.lock().await;
    std::env::remove_var("CLAUDE_CONFIG_DIR");
    let dados = tempfile::tempdir().unwrap();
    let cofre = tempfile::tempdir().unwrap();
    let pessoal = tempfile::tempdir().unwrap();
    let porta = porta_livre();
    let mut servico = Servico::novo(dados.path().to_path_buf()).unwrap();
    servico
        .configurar(
            cofre.path().to_path_buf(),
            u32::from(porta),
            "senha-de-teste",
        )
        .await
        .unwrap();
    let arquivo = caminho_config(TipoAgente::GrokBuild, pessoal.path());
    assert!(arquivo.ends_with(std::path::Path::new(".cursor").join("mcp.json")));

    // Sem arquivo nenhum, o app cria a entrada.
    let criadas = servico
        .apontar_agente(TipoAgente::GrokBuild, pessoal.path())
        .unwrap();
    assert_eq!(criadas, vec!["ai-ecosystem".to_string()]);
    let raiz = ler(&arquivo);
    let entrada = &raiz["mcpServers"]["ai-ecosystem"];
    assert_eq!(entrada["url"], format!("http://127.0.0.1:{porta}/mcp"));
    assert!(entrada["headers"]["Authorization"]
        .as_str()
        .unwrap()
        .starts_with("Bearer "));
    let resumo = servico.clientes_resumo().unwrap();
    assert!(resumo.iter().any(|c| c.agente == "grok-build"));
    let saude = servico
        .saude_agentes(pessoal.path(), &pessoal.path().join(NOME_EXE_HOOK))
        .unwrap();
    let grok = saude
        .iter()
        .find(|s| s.agente == TipoAgente::GrokBuild)
        .unwrap();
    assert_eq!(grok.entradas.len(), 1);
    assert_eq!(grok.entradas[0].aponta_para, AlvoMcp::App);
    assert!(grok.cliente.is_some() && grok.config_existe && grok.erro.is_none());

    // Hooks da Janela de Agentes em `~/.cursor/hooks.json` (pasta pessoal temporária).
    let exe = pessoal.path().join(NOME_EXE_HOOK);
    servico
        .instalar_hook(TipoAgente::GrokBuild, pessoal.path(), &exe)
        .unwrap();
    let hooks = ler(&pessoal.path().join(".cursor").join("hooks.json"));
    assert!(hooks["hooks"]["sessionStart"][0]["command"]
        .as_str()
        .unwrap()
        .ends_with(" grok inicio"));
    let saude = servico.saude_agentes(pessoal.path(), &exe).unwrap();
    let grok = saude
        .iter()
        .find(|s| s.agente == TipoAgente::GrokBuild)
        .unwrap();
    assert!(grok.hook.as_ref().is_some_and(|h| h.instalado));
    servico
        .remover_hook(TipoAgente::GrokBuild, pessoal.path())
        .unwrap();
    let hooks = ler(&pessoal.path().join(".cursor").join("hooks.json"));
    assert!(hooks["hooks"].as_object().unwrap().is_empty());

    let tiradas = servico
        .voltar_agente(TipoAgente::GrokBuild, pessoal.path())
        .unwrap();
    assert_eq!(tiradas, vec!["ai-ecosystem".to_string()]);
    assert!(ler(&arquivo)["mcpServers"].get("ai-ecosystem").is_none());
    assert!(servico
        .clientes_resumo()
        .unwrap()
        .iter()
        .all(|c| c.agente != "grok-build"));
    servico.travar().await.unwrap();
}

#[test]
fn antigravity_troca_as_duas_e_mantem_a_terceira() {
    let pessoal = tempfile::tempdir().unwrap();
    let backups = pessoal.path().join(pastas::PASTA_BACKUPS);
    let arquivo = caminho_config(TipoAgente::Antigravity, pessoal.path());
    escrever(
        &arquivo,
        &json!({
            "mcpServers": {
                "environment-variables": {
                    "serverUrl": "http://127.0.0.1:27150/mcp",
                    "headers": { "Authorization": "Bearer evc_um" }
                },
                "environment-variables-ai-vault": {
                    "serverUrl": "http://127.0.0.1:27150/mcp",
                    "headers": { "Authorization": "Bearer evc_dois" }
                },
                "atlassian-mcp-server": { "command": "npx", "args": ["-y", "mcp-remote"] }
            }
        }),
    );

    let entradas =
        listar_entradas(TipoAgente::Antigravity, &arquivo, PORTA_APP, PORTA_PLUGIN).unwrap();
    assert_eq!(entradas.len(), 2);
    assert!(entradas.iter().all(|e| e.aponta_para == AlvoMcp::Obsidian));
    let tokens = ai_ecosystem_core::integracao::ler_tokens_plugin(
        TipoAgente::Antigravity,
        &arquivo,
        PORTA_PLUGIN,
    )
    .unwrap();
    assert_eq!(tokens["environment-variables"], "evc_um");
    assert_eq!(tokens["environment-variables-ai-vault"], "evc_dois");

    let trocadas = apontar_para_app(
        TipoAgente::Antigravity,
        &arquivo,
        PORTA_APP,
        PORTA_PLUGIN,
        "tok_app",
        &backups,
    )
    .unwrap();

    assert_eq!(trocadas.len(), 2);
    let json = ler(&arquivo);
    for nome in ["environment-variables", "environment-variables-ai-vault"] {
        assert_eq!(
            json["mcpServers"][nome]["serverUrl"],
            "http://127.0.0.1:28457/mcp"
        );
        assert_eq!(
            json["mcpServers"][nome]["headers"]["Authorization"],
            "Bearer tok_app"
        );
    }
    assert_eq!(json["mcpServers"]["atlassian-mcp-server"]["command"], "npx");

    let voltou = apontar_para_obsidian(
        TipoAgente::Antigravity,
        &arquivo,
        PORTA_APP,
        PORTA_PLUGIN,
        &tokens,
        &backups,
    )
    .unwrap();

    assert_eq!(voltou.len(), 2);
    let json = ler(&arquivo);
    assert!(json["mcpServers"].get("environment-variables").is_none());
    assert!(json["mcpServers"]
        .get("environment-variables-ai-vault")
        .is_none());
    assert_eq!(json["mcpServers"]["atlassian-mcp-server"]["command"], "npx");
}

#[test]
fn json_invalido_nao_grava() {
    let pessoal = tempfile::tempdir().unwrap();
    let backups = pessoal.path().join(pastas::PASTA_BACKUPS);
    let arquivo = caminho_config(TipoAgente::Antigravity, pessoal.path());
    fs::create_dir_all(arquivo.parent().unwrap()).unwrap();
    fs::write(&arquivo, "{ quebrado").unwrap();

    let resultado = apontar_para_app(
        TipoAgente::Antigravity,
        &arquivo,
        PORTA_APP,
        PORTA_PLUGIN,
        "tok",
        &backups,
    );

    assert!(matches!(resultado, Err(ErroNucleo::ArquivoAgente { .. })));
    assert_eq!(fs::read_to_string(&arquivo).unwrap(), "{ quebrado");
    assert!(!backups.exists());

    let settings = pessoal.path().join("settings.local.json");
    fs::write(&settings, "{ quebrado").unwrap();
    let exe = pessoal.path().join(NOME_EXE_HOOK);
    assert!(matches!(
        instalar_hook_claude(&settings, &exe, &backups),
        Err(ErroNucleo::ArquivoAgente { .. })
    ));
    assert_eq!(fs::read_to_string(&settings).unwrap(), "{ quebrado");
    let situacao = situacao_hook_claude(&settings, &exe);
    assert!(!situacao.instalado);
    assert!(!situacao.nucleo_antigo);
}

#[test]
fn conectar_do_zero_cria_o_arquivo_do_claude_code_com_tipo_http() {
    let pessoal = tempfile::tempdir().unwrap();
    let backups = pessoal.path().join(pastas::PASTA_BACKUPS);
    let arquivo = pessoal.path().join("subpasta").join(".claude.json");

    let nomes = ai_ecosystem_core::integracao::registrar_json(
        TipoAgente::ClaudeCode,
        &arquivo,
        PORTA_APP,
        PORTA_PLUGIN,
        "tok_novo",
        &backups,
    )
    .unwrap();

    assert_eq!(nomes, vec!["ai-ecosystem".to_string()]);
    let entrada = &ler(&arquivo)["mcpServers"]["ai-ecosystem"];
    assert_eq!(entrada["type"], "http");
    assert_eq!(entrada["url"], "http://127.0.0.1:28457/mcp");
    assert_eq!(entrada["headers"]["Authorization"], "Bearer tok_novo");
    // Não havia arquivo antes, então não há o que guardar.
    assert!(!backups.exists() || fs::read_dir(&backups).unwrap().next().is_none());
}

#[test]
fn conectar_do_zero_antigravity_preserva_o_resto_e_guarda_backup() {
    let pessoal = tempfile::tempdir().unwrap();
    let backups = pessoal.path().join(pastas::PASTA_BACKUPS);
    let arquivo = caminho_config(TipoAgente::Antigravity, pessoal.path());
    escrever(
        &arquivo,
        &json!({
            "extra": 1,
            "mcpServers": { "atlassian-mcp-server": { "command": "npx" } }
        }),
    );

    let nomes = apontar_para_app(
        TipoAgente::Antigravity,
        &arquivo,
        PORTA_APP,
        PORTA_PLUGIN,
        "tok1",
        &backups,
    )
    .unwrap();

    assert_eq!(nomes, vec!["ai-ecosystem".to_string()]);
    let json = ler(&arquivo);
    assert_eq!(json["extra"], 1);
    assert_eq!(json["mcpServers"]["atlassian-mcp-server"]["command"], "npx");
    let entrada = &json["mcpServers"]["ai-ecosystem"];
    assert_eq!(entrada["serverUrl"], "http://127.0.0.1:28457/mcp");
    assert!(entrada.get("url").is_none());
    assert!(entrada.get("type").is_none());
    assert_eq!(entrada["headers"]["Authorization"], "Bearer tok1");
    assert!(
        fs::read_dir(&backups).unwrap().next().is_some(),
        "o arquivo existente deve ter backup antes da troca"
    );
}

#[test]
fn conectar_de_novo_atualiza_so_o_token_e_desconectar_remove_so_a_entrada_do_app() {
    let pessoal = tempfile::tempdir().unwrap();
    let backups = pessoal.path().join(pastas::PASTA_BACKUPS);
    let arquivo = caminho_config(TipoAgente::Antigravity, pessoal.path());
    escrever(
        &arquivo,
        &json!({ "mcpServers": { "atlassian-mcp-server": { "command": "npx" } } }),
    );

    for token in ["tok1", "tok2"] {
        apontar_para_app(
            TipoAgente::Antigravity,
            &arquivo,
            PORTA_APP,
            PORTA_PLUGIN,
            token,
            &backups,
        )
        .unwrap();
    }
    let json = ler(&arquivo);
    assert_eq!(json["mcpServers"].as_object().unwrap().len(), 2);
    assert_eq!(
        json["mcpServers"]["ai-ecosystem"]["headers"]["Authorization"],
        "Bearer tok2"
    );

    let tiradas = apontar_para_obsidian(
        TipoAgente::Antigravity,
        &arquivo,
        PORTA_APP,
        PORTA_PLUGIN,
        &BTreeMap::new(),
        &backups,
    )
    .unwrap();

    assert_eq!(tiradas, vec!["ai-ecosystem".to_string()]);
    let json = ler(&arquivo);
    assert!(json["mcpServers"].get("ai-ecosystem").is_none());
    assert_eq!(json["mcpServers"]["atlassian-mcp-server"]["command"], "npx");
    // Sem nenhuma entrada do app, desconectar de novo não tem o que remover.
    assert!(matches!(
        apontar_para_obsidian(
            TipoAgente::Antigravity,
            &arquivo,
            PORTA_APP,
            PORTA_PLUGIN,
            &BTreeMap::new(),
            &backups,
        ),
        Err(ErroNucleo::NadaParaTrocar(_))
    ));
}

#[test]
fn voltar_remove_entrada_do_app_mesmo_sem_token_do_plugin() {
    let pessoal = tempfile::tempdir().unwrap();
    let backups = pessoal.path().join(pastas::PASTA_BACKUPS);
    let arquivo = caminho_config(TipoAgente::Antigravity, pessoal.path());
    escrever(
        &arquivo,
        &json!({ "mcpServers": { "a": {
            "serverUrl": "http://127.0.0.1:28457/mcp",
            "headers": { "Authorization": "Bearer tok_app" }
        } } }),
    );

    let removidas = apontar_para_obsidian(
        TipoAgente::Antigravity,
        &arquivo,
        PORTA_APP,
        PORTA_PLUGIN,
        &BTreeMap::new(),
        &backups,
    )
    .unwrap();

    assert_eq!(removidas, vec!["a".to_string()]);
    assert!(ler(&arquivo)["mcpServers"].get("a").is_none());
}

#[test]
fn nome_servidor_claude_acha_a_entrada() {
    let _trava = TRAVA.blocking_lock();
    std::env::remove_var("CLAUDE_CONFIG_DIR");
    let pessoal = tempfile::tempdir().unwrap();
    assert_eq!(
        nome_servidor_claude(pessoal.path(), PORTA_APP, PORTA_PLUGIN),
        None
    );

    let arquivo = pessoal.path().join(".claude.json");
    escrever(
        &arquivo,
        &json!({ "mcpServers": {
            "so-plugin": { "type": "http", "url": "http://localhost:27150/mcp/" },
            "outro": { "type": "http", "url": "https://exemplo.com/mcp" }
        } }),
    );
    assert_eq!(
        nome_servidor_claude(pessoal.path(), PORTA_APP, PORTA_PLUGIN).as_deref(),
        Some("so-plugin")
    );

    escrever(
        &arquivo,
        &json!({ "mcpServers": {
            "so-plugin": { "type": "http", "url": "http://127.0.0.1:27150/mcp" },
            "no-app": { "type": "http", "url": "http://127.0.0.1:28457/mcp" }
        } }),
    );
    assert_eq!(
        nome_servidor_claude(pessoal.path(), PORTA_APP, PORTA_PLUGIN).as_deref(),
        Some("no-app")
    );
}

// ---------------------------------------------------------------------------------------------
// Hook do Antigravity
// ---------------------------------------------------------------------------------------------

/// Pasta temporária com o caminho do hooks.json, um exe falso e a pasta de backups.
fn cenario_antigravity() -> (tempfile::TempDir, PathBuf, PathBuf, PathBuf) {
    let pasta = tempfile::tempdir().unwrap();
    let arquivo = caminho_hooks_antigravity(pasta.path());
    let exe = pasta.path().join(NOME_EXE_HOOK);
    fs::write(&exe, b"exe").unwrap();
    let backups = pasta.path().join(pastas::PASTA_BACKUPS);
    (pasta, arquivo, exe, backups)
}

fn hooks_de_outros() -> Value {
    json!({
        "lint-checker": { "PostToolUse": [ {
            "matcher": "run_command",
            "hooks": [ { "type": "command", "command": "./scripts/lint.sh", "timeout": 10 } ]
        } ] },
        "reminder": { "PreInvocation": [
            { "type": "command", "command": "./scripts/reminder.sh" }
        ] }
    })
}

fn contar_baks(backups: &Path) -> usize {
    fs::read_dir(backups)
        .map(|l| {
            l.filter_map(|e| e.ok())
                .filter(|e| e.file_name().to_string_lossy().ends_with(".bak"))
                .count()
        })
        .unwrap_or(0)
}

#[test]
fn antigravity_instala_em_arquivo_vazio() {
    let (_pasta, arquivo, exe, backups) = cenario_antigravity();
    escrever(&arquivo, &json!({}));

    instalar_hook_antigravity(&arquivo, &exe, &backups).unwrap();

    let nosso = &ler(&arquivo)["ai-ecosystem"];
    let pre = nosso["PreToolUse"].as_array().unwrap();
    assert_eq!(pre.len(), 1);
    assert_eq!(pre[0]["matcher"], "grep_search|find_by_name");
    assert_eq!(pre[0]["hooks"].as_array().unwrap().len(), 1);
    assert_eq!(pre[0]["hooks"][0]["type"], "command");
    assert_eq!(
        pre[0]["hooks"][0]["command"],
        format!("\"{}\" antigravity pretool", exe.display())
    );
    assert_eq!(pre[0]["hooks"][0]["timeout"], 5);
    let inv = nosso["PreInvocation"].as_array().unwrap();
    assert_eq!(inv.len(), 1);
    assert_eq!(inv[0]["type"], "command");
    assert_eq!(
        inv[0]["command"],
        format!("\"{}\" antigravity invocacao", exe.display())
    );
    assert_eq!(inv[0]["timeout"], 5);
}

#[test]
fn antigravity_mantem_outros_hooks_e_ordem() {
    let (_pasta, arquivo, exe, backups) = cenario_antigravity();
    let antes = hooks_de_outros();
    escrever(&arquivo, &antes);

    instalar_hook_antigravity(&arquivo, &exe, &backups).unwrap();

    let depois = ler(&arquivo);
    let chaves: Vec<&String> = depois.as_object().unwrap().keys().collect();
    assert_eq!(chaves, vec!["lint-checker", "reminder", "ai-ecosystem"]);
    assert_eq!(depois["lint-checker"], antes["lint-checker"]);
    assert_eq!(depois["reminder"], antes["reminder"]);
    assert_eq!(contar_baks(&backups), 1);
}

#[test]
fn antigravity_instalar_duas_vezes_nao_duplica() {
    let (_pasta, arquivo, exe, backups) = cenario_antigravity();
    escrever(&arquivo, &hooks_de_outros());

    instalar_hook_antigravity(&arquivo, &exe, &backups).unwrap();
    let primeira = ler(&arquivo);
    instalar_hook_antigravity(&arquivo, &exe, &backups).unwrap();

    let depois = ler(&arquivo);
    assert_eq!(depois, primeira);
    let chaves = depois
        .as_object()
        .unwrap()
        .keys()
        .filter(|k| *k == "ai-ecosystem")
        .count();
    assert_eq!(chaves, 1);
    assert_eq!(
        depois["ai-ecosystem"]["PreToolUse"]
            .as_array()
            .unwrap()
            .len(),
        1
    );
    assert_eq!(
        depois["ai-ecosystem"]["PreInvocation"]
            .as_array()
            .unwrap()
            .len(),
        1
    );
}

#[test]
fn antigravity_remover_tira_so_a_nossa_chave() {
    let (_pasta, arquivo, exe, backups) = cenario_antigravity();
    escrever(&arquivo, &hooks_de_outros());
    instalar_hook_antigravity(&arquivo, &exe, &backups).unwrap();

    remover_hook_antigravity(&arquivo, &backups).unwrap();

    let depois = ler(&arquivo);
    assert!(depois.get("ai-ecosystem").is_none());
    assert_eq!(depois["lint-checker"], hooks_de_outros()["lint-checker"]);
    assert_eq!(depois["reminder"], hooks_de_outros()["reminder"]);

    // Uma chave com o mesmo nome que não cita o exe do app não é tocada.
    let alheio = tempfile::tempdir().unwrap();
    let outro = alheio.path().join("hooks.json");
    escrever(
        &outro,
        &json!({ "ai-ecosystem": { "PreInvocation": [
            { "type": "command", "command": "outro.exe" }
        ] } }),
    );
    let bytes = fs::read(&outro).unwrap();
    remover_hook_antigravity(&outro, &alheio.path().join("backups")).unwrap();
    assert_eq!(fs::read(&outro).unwrap(), bytes);
}

#[test]
fn antigravity_situacao() {
    let (_pasta, arquivo, exe, backups) = cenario_antigravity();

    let antes = situacao_hook_antigravity(&arquivo, &exe);
    assert!(!antes.instalado);
    assert!(antes.exe_existe);

    instalar_hook_antigravity(&arquivo, &exe, &backups).unwrap();

    let depois = situacao_hook_antigravity(&arquivo, &exe);
    assert!(depois.instalado);
    assert_eq!(depois.settings, arquivo.display().to_string());
    assert!(!depois.nucleo_antigo);
}

#[test]
fn antigravity_json_invalido_nao_grava() {
    let (_pasta, arquivo, exe, backups) = cenario_antigravity();
    fs::create_dir_all(arquivo.parent().unwrap()).unwrap();
    fs::write(&arquivo, "{ quebrado").unwrap();

    let erro = instalar_hook_antigravity(&arquivo, &exe, &backups).unwrap_err();

    assert!(matches!(erro, ErroNucleo::ArquivoAgente { .. }));
    assert_eq!(fs::read(&arquivo).unwrap(), b"{ quebrado");
}

#[tokio::test]
async fn servico_instala_hook_do_antigravity_e_mostra_na_saude() {
    let _trava = TRAVA.lock().await;
    std::env::remove_var("CLAUDE_CONFIG_DIR");
    let dados = tempfile::tempdir().unwrap();
    let cofre = tempfile::tempdir().unwrap();
    let pessoal = tempfile::tempdir().unwrap();
    let porta = porta_livre();
    let mut servico = Servico::novo(dados.path().to_path_buf()).unwrap();
    servico
        .configurar(
            cofre.path().to_path_buf(),
            u32::from(porta),
            "senha-de-teste",
        )
        .await
        .unwrap();
    let exe = pessoal.path().join(NOME_EXE_HOOK);
    let hooks = caminho_hooks_antigravity(pessoal.path());

    let saude = servico.saude_agentes(pessoal.path(), &exe).unwrap();
    let hook = saude[1].hook.as_ref().unwrap();
    assert!(!hook.instalado);
    assert_eq!(hook.settings, hooks.display().to_string());

    servico
        .instalar_hook(TipoAgente::Antigravity, pessoal.path(), &exe)
        .unwrap();

    assert!(ler(&hooks).get("ai-ecosystem").is_some());
    let saude = servico.saude_agentes(pessoal.path(), &exe).unwrap();
    assert!(saude[1].hook.as_ref().unwrap().instalado);

    servico
        .remover_hook(TipoAgente::Antigravity, pessoal.path())
        .unwrap();
    assert!(ler(&hooks).get("ai-ecosystem").is_none());
    servico.travar().await.unwrap();
}

#[tokio::test]
async fn cofre_vazio_nao_cria_subpastas_e_caminhos_customizados_sincronizam() {
    let dados = tempfile::tempdir().unwrap();
    let cofre = tempfile::tempdir().unwrap();
    let porta = porta_livre();
    let mut servico = Servico::novo(dados.path().to_path_buf()).unwrap();
    servico
        .configurar(
            cofre.path().to_path_buf(),
            u32::from(porta),
            "senha-de-teste",
        )
        .await
        .unwrap();

    // Cofre totalmente vazio continua sem subpastas criadas antecipadamente.
    let entradas: Vec<_> = fs::read_dir(cofre.path()).unwrap().collect();
    assert!(
        entradas.is_empty(),
        "cofre vazio não deve ganhar subpastas antecipadamente: {entradas:?}"
    );

    let custom = ai_ecosystem_core::config::ConfigCaminhosCofre {
        projetos: "MeusProjetos".to_string(),
        logs: "Diario/Logs".to_string(),
        anexos: "Arquivos/Anexos".to_string(),
        perfil_pasta: "Perfil".to_string(),
        perfil_moc: "MOC Perfil".to_string(),
        prefixos_jira: "Jira/Prefixos.md".to_string(),
    };
    let salvo = servico.salvar_caminhos_cofre(custom.clone()).unwrap();
    assert_eq!(salvo, custom);
    assert_eq!(servico.caminhos_cofre().unwrap(), custom);
    let cfg = servico.config().unwrap();
    assert_eq!(cfg.logs.raiz_projetos, "MeusProjetos");
    assert_eq!(cfg.scripts.perfil_pasta, "Perfil");
    assert_eq!(cfg.scripts.perfil_moc, "MOC Perfil");
    servico.travar().await.unwrap();
}
