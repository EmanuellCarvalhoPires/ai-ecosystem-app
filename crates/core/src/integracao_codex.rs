//! Integração com o OpenAI Codex (ADR 0033): registro do MCP no `config.toml` e hooks no
//! `hooks.json` do usuário.
//!
//! Formatos conferidos no Codex instalado (CLI 0.162, app desktop) e na documentação oficial:
//!
//! - **MCP:** `~/.codex/config.toml`, tabela `[mcp_servers.<nome>]` com `url` e a subtabela
//!   `http_headers` (`Authorization = "Bearer <token>"`). O arquivo é TOML editado preservando
//!   comentários, ordem e formatação (`toml_edit`); só a entrada do app muda.
//! - **Hooks:** `~/.codex/hooks.json`, `{"hooks": {"<Evento>": [{"matcher"?, "hooks": [{"type":
//!   "command", "command", "timeout"}]}]}}`, o mesmo desenho do Claude Code. O app ocupa o
//!   `SessionStart` (subcomando `codex inicio`) e o `Stop` (fim de turno, `codex log`). Hooks fora
//!   da pasta gerenciada só rodam depois que o usuário os aprova no `/hooks` do Codex (a aprovação
//!   fica presa ao hash do hook).
//!
//! Toda escrita guarda backup antes, grava de forma atômica e relê para conferir. Nenhum token vai
//! para mensagem de erro ou log.

use std::fs;
use std::path::{Path, PathBuf};

use serde_json::{json, Value};
use toml_edit::{DocumentMut, InlineTable, Item, Table, TableLike};

use crate::agentes::TipoAgente;
use crate::erros::{ErroNucleo, Resultado};
use crate::integracao::{
    alvo_da_url, backups_do_arquivo, comandos_do_evento, erro_agente, fazer_backup, gravar_json,
    hooks_do_settings, ler_json, tirar_hooks, url_do_servico, AlvoMcp, EntradaMcp, SituacaoHook,
    NOME_ENTRADA_GROK,
};
use crate::pastas::gravar_atomico;

/// Tabela do `config.toml` que guarda os servidores MCP.
const CHAVE_SERVIDORES: &str = "mcp_servers";
/// Subtabela dos cabeçalhos HTTP de uma entrada.
const CHAVE_CABECALHOS: &str = "http_headers";

/// Eventos do Codex que o app ocupa, o subcomando do hook e o prazo (s).
const HOOKS_CODEX: [(&str, &str, u64); 2] = [("SessionStart", "inicio", 20), ("Stop", "log", 10)];

// ---------------------------------------------------------------------------------------------
// Leitura e gravação do TOML
// ---------------------------------------------------------------------------------------------

/// Lê o `config.toml`. Ausente: None. Ilegível ou inválido: erro sem detalhes do conteúdo (o
/// arquivo guarda tokens), sem tocar no arquivo.
fn ler_toml(caminho: &Path) -> Resultado<Option<DocumentMut>> {
    let bytes = match fs::read(caminho) {
        Ok(bytes) => bytes,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(None),
        Err(e) => return Err(erro_agente(caminho, format!("não consegui ler: {e}"))),
    };
    let texto = String::from_utf8(bytes)
        .map_err(|_| erro_agente(caminho, "o arquivo não está em UTF-8"))?;
    let texto = texto.strip_prefix('\u{feff}').unwrap_or(&texto);
    texto
        .parse::<DocumentMut>()
        .map(Some)
        .map_err(|_| erro_agente(caminho, "o TOML é inválido"))
}

/// Grava o TOML de forma atômica, relê e confere. Se não bater, restaura o backup mais recente.
fn gravar_toml(caminho: &Path, doc: &DocumentMut, pasta_backups: &Path) -> Resultado<()> {
    let texto = doc.to_string();
    gravar_atomico(caminho, texto.as_bytes())?;
    let conferiu = matches!(ler_toml(caminho), Ok(Some(lido)) if lido.to_string() == texto);
    if conferiu {
        return Ok(());
    }
    match backups_do_arquivo(caminho, pasta_backups).last() {
        Some(backup) => {
            let _ = fs::copy(backup, caminho);
        }
        None => {
            let _ = fs::remove_file(caminho);
        }
    }
    Err(erro_agente(
        caminho,
        "a conferência depois de gravar falhou; o arquivo anterior foi restaurado",
    ))
}

/// Entradas com `url` da tabela `mcp_servers`.
fn entradas_do_toml(doc: &DocumentMut, porta_app: u16) -> Vec<EntradaMcp> {
    let Some(servidores) = doc.get(CHAVE_SERVIDORES).and_then(Item::as_table_like) else {
        return Vec::new();
    };
    servidores
        .iter()
        .filter_map(|(nome, item)| {
            let url = item.as_table_like()?.get("url")?.as_str()?;
            Some(EntradaMcp {
                nome: nome.to_string(),
                url: url.to_string(),
                aponta_para: alvo_da_url(url, porta_app),
            })
        })
        .collect()
}

/// Lista as entradas com URL do `config.toml` do Codex. Arquivo ausente: lista vazia.
pub fn listar_entradas_codex(arquivo: &Path, porta_app: u16) -> Resultado<Vec<EntradaMcp>> {
    Ok(ler_toml(arquivo)?
        .map(|doc| entradas_do_toml(&doc, porta_app))
        .unwrap_or_default())
}

/// Chave do cabeçalho de autorização, sem diferenciar maiúsculas.
fn chave_autorizacao(cabecalhos: &dyn TableLike) -> Option<String> {
    cabecalhos
        .iter()
        .map(|(k, _)| k)
        .find(|k| k.eq_ignore_ascii_case("authorization"))
        .map(str::to_string)
}

/// Troca a URL e o cabeçalho de autorização de uma entrada (tabela ou tabela inline).
fn trocar_entrada(item: &mut Item, url: &str, token: &str, arquivo: &Path) -> Resultado<()> {
    let entrada_e_tabela = item.is_table();
    let entrada = item
        .as_table_like_mut()
        .ok_or_else(|| erro_agente(arquivo, "uma entrada de mcp_servers não é uma tabela"))?;
    entrada.insert("url", toml_edit::value(url));
    let autorizacao = format!("Bearer {token}");
    let tem_cabecalhos = entrada
        .get(CHAVE_CABECALHOS)
        .is_some_and(|c| c.is_table_like());
    if !tem_cabecalhos {
        // Sem cabeçalhos (ou com um valor que não é tabela): cria no mesmo estilo da entrada.
        let novo = if entrada_e_tabela {
            Item::Table(Table::new())
        } else {
            Item::Value(toml_edit::Value::InlineTable(InlineTable::new()))
        };
        entrada.insert(CHAVE_CABECALHOS, novo);
    }
    let cabecalhos = entrada
        .get_mut(CHAVE_CABECALHOS)
        .and_then(Item::as_table_like_mut)
        .ok_or_else(|| erro_agente(arquivo, "http_headers não é uma tabela"))?;
    let chave = chave_autorizacao(cabecalhos).unwrap_or_else(|| "Authorization".to_string());
    cabecalhos.insert(&chave, toml_edit::value(autorizacao));
    Ok(())
}

/// Registra o servidor do app no `config.toml` do Codex. Atualiza as entradas que já apontam para
/// o app; sem nenhuma, cria `[mcp_servers.ai-ecosystem]` com `url` e `http_headers`. Arquivo
/// ausente: cria; existente: backup antes, preservando comentários e as outras entradas.
pub fn registrar_codex(
    arquivo: &Path,
    porta_app: u16,
    token_app: &str,
    pasta_backups: &Path,
) -> Resultado<Vec<String>> {
    let mut doc = ler_toml(arquivo)?.unwrap_or_default();
    let mut nomes: Vec<String> = entradas_do_toml(&doc, porta_app)
        .into_iter()
        .filter(|e| e.aponta_para == AlvoMcp::App)
        .map(|e| e.nome)
        .collect();
    let criar = nomes.is_empty();
    if criar {
        nomes.push(NOME_ENTRADA_GROK.to_string());
    }
    if doc.get(CHAVE_SERVIDORES).is_none() {
        let mut tabela = Table::new();
        // Tabela só de subtabelas: sem cabeçalho `[mcp_servers]` vazio no arquivo.
        tabela.set_implicit(true);
        doc.insert(CHAVE_SERVIDORES, Item::Table(tabela));
    }
    let url = url_do_servico(porta_app);
    {
        let servidores_e_tabela = doc.get(CHAVE_SERVIDORES).is_some_and(|s| s.is_table());
        let servidores = doc
            .get_mut(CHAVE_SERVIDORES)
            .and_then(Item::as_table_like_mut)
            .ok_or_else(|| erro_agente(arquivo, "mcp_servers não é uma tabela"))?;
        if criar {
            let nova = if servidores_e_tabela {
                Item::Table(Table::new())
            } else {
                Item::Value(toml_edit::Value::InlineTable(InlineTable::new()))
            };
            servidores.insert(NOME_ENTRADA_GROK, nova);
        }
        for nome in &nomes {
            let Some(item) = servidores.get_mut(nome) else {
                continue;
            };
            trocar_entrada(item, &url, token_app, arquivo)?;
        }
    }
    if let Some(pasta) = arquivo.parent() {
        fs::create_dir_all(pasta).map_err(ErroNucleo::arquivo(pasta))?;
    }
    fazer_backup(arquivo, pasta_backups)?;
    gravar_toml(arquivo, &doc, pasta_backups)?;
    Ok(nomes)
}

/// Tira do `config.toml` do Codex as entradas que apontam para o app. Nenhuma: NadaParaTrocar.
pub fn remover_registro_codex(
    arquivo: &Path,
    porta_app: u16,
    pasta_backups: &Path,
) -> Resultado<Vec<String>> {
    let mut doc =
        ler_toml(arquivo)?.ok_or_else(|| ErroNucleo::NadaParaTrocar(arquivo.to_path_buf()))?;
    let nomes: Vec<String> = entradas_do_toml(&doc, porta_app)
        .into_iter()
        .filter(|e| e.aponta_para == AlvoMcp::App)
        .map(|e| e.nome)
        .collect();
    if nomes.is_empty() {
        return Err(ErroNucleo::NadaParaTrocar(arquivo.to_path_buf()));
    }
    if let Some(servidores) = doc
        .get_mut(CHAVE_SERVIDORES)
        .and_then(Item::as_table_like_mut)
    {
        for nome in &nomes {
            servidores.remove(nome);
        }
    }
    fazer_backup(arquivo, pasta_backups)?;
    gravar_toml(arquivo, &doc, pasta_backups)?;
    Ok(nomes)
}

// ---------------------------------------------------------------------------------------------
// Hooks (`~/.codex/hooks.json`)
// ---------------------------------------------------------------------------------------------

/// Arquivo de hooks do usuário no Codex.
pub fn caminho_hooks_codex(pasta_pessoal: &Path) -> PathBuf {
    TipoAgente::Codex.caminho_hooks(pasta_pessoal, None)
}

/// Comando do hook do app para o Codex (`"<exe>" codex <subcomando>`).
fn eh_nosso_do_codex(comando: &str) -> bool {
    crate::integracao::eh_nosso(comando) && comando.contains(" codex ")
}

/// Instala os hooks do app no `hooks.json` do Codex: `SessionStart` (início de sessão) e `Stop`
/// (fim de turno, para os logs). Troca só as entradas do app e preserva as dos outros. Backup
/// antes, gravação atômica e releitura de conferência.
pub fn instalar_hooks_codex(arquivo: &Path, exe: &Path, pasta_backups: &Path) -> Resultado<()> {
    let mut raiz = ler_json(arquivo)?.unwrap_or_else(|| json!({}));
    let exe_texto = exe.display().to_string();
    {
        let hooks = hooks_do_settings(&mut raiz, arquivo)?;
        for (evento, subcomando, prazo) in HOOKS_CODEX {
            tirar_hooks(hooks, evento, arquivo, &eh_nosso_do_codex)?;
            let lista = hooks
                .entry(evento)
                .or_insert_with(|| Value::Array(Vec::new()))
                .as_array_mut()
                .ok_or_else(|| erro_agente(arquivo, format!("hooks.{evento} não é uma lista")))?;
            lista.push(json!({
                "hooks": [{
                    "type": "command",
                    "command": format!("\"{exe_texto}\" codex {subcomando}"),
                    "timeout": prazo
                }]
            }));
        }
    }
    if let Some(pasta) = arquivo.parent() {
        fs::create_dir_all(pasta).map_err(ErroNucleo::arquivo(pasta))?;
    }
    fazer_backup(arquivo, pasta_backups)?;
    gravar_json(arquivo, &raiz, pasta_backups)
}

/// Remove só as entradas do app do `hooks.json` do Codex (eventos que ficam vazios saem).
pub fn remover_hooks_codex(arquivo: &Path, pasta_backups: &Path) -> Resultado<()> {
    let Some(mut raiz) = ler_json(arquivo)? else {
        return Ok(());
    };
    if raiz.get("hooks").is_none() {
        return Ok(());
    }
    let mut mudou = false;
    {
        let hooks = hooks_do_settings(&mut raiz, arquivo)?;
        for (evento, _, _) in HOOKS_CODEX {
            if tirar_hooks(hooks, evento, arquivo, &eh_nosso_do_codex)? {
                mudou = true;
                let vazio = hooks
                    .get(evento)
                    .and_then(Value::as_array)
                    .is_some_and(|l| l.is_empty());
                if vazio {
                    hooks.shift_remove(evento);
                }
            }
        }
    }
    if !mudou {
        return Ok(());
    }
    fazer_backup(arquivo, pasta_backups)?;
    gravar_json(arquivo, &raiz, pasta_backups)
}

/// Situação dos hooks do Codex. Instalado só com os dois eventos do app presentes. Nunca falha.
pub fn situacao_hooks_codex(arquivo: &Path, exe: &Path) -> SituacaoHook {
    let mut instalado = false;
    if let Ok(Some(raiz)) = ler_json(arquivo) {
        instalado = HOOKS_CODEX.iter().all(|(evento, subcomando, _)| {
            comandos_do_evento(&raiz, evento)
                .iter()
                .any(|c| eh_nosso_do_codex(c) && c.ends_with(&format!(" codex {subcomando}")))
        });
    }
    SituacaoHook {
        settings: arquivo.display().to_string(),
        instalado,
        exe: exe.display().to_string(),
        exe_existe: exe.is_file(),
        nucleo_antigo: false,
    }
}

/// Comandos do app no `hooks.json` do Codex (para diagnóstico e testes).
pub fn comandos_do_app_codex(arquivo: &Path) -> Vec<String> {
    let Ok(Some(raiz)) = ler_json(arquivo) else {
        return Vec::new();
    };
    HOOKS_CODEX
        .iter()
        .flat_map(|(evento, _, _)| comandos_do_evento(&raiz, evento))
        .filter(|c| eh_nosso_do_codex(c))
        .collect()
}

#[cfg(test)]
mod testes {
    use super::*;
    use crate::integracao::NOME_EXE_HOOK;

    const PORTA: u16 = 28457;

    /// `config.toml` mínimo e anonimizado no formato do Codex instalado (comentário, chaves soltas,
    /// servidor stdio e servidor HTTP de outro app).
    const CONFIG_CODEX: &str = r#"# configuração do usuário
model = "gpt-x"

[mcp_servers.node_repl]
command = "node"
args = ["repl.js"]

[mcp_servers.outro-http]
url = "http://127.0.0.1:9999/mcp"

[mcp_servers.outro-http.http_headers]
Authorization = "Bearer alheio"

[projects."c:\\users\\pessoa\\repo"]
trust_level = "trusted"
"#;

    #[test]
    fn registra_no_config_toml_preserva_o_resto_e_remove() {
        let pasta = tempfile::tempdir().unwrap();
        let arquivo = TipoAgente::Codex.caminho_mcp(pasta.path());
        let backups = pasta.path().join("backups");
        fs::create_dir_all(arquivo.parent().unwrap()).unwrap();
        fs::write(&arquivo, CONFIG_CODEX).unwrap();

        let entradas = listar_entradas_codex(&arquivo, PORTA).unwrap();
        assert_eq!(entradas.len(), 1);
        assert_eq!(entradas[0].aponta_para, AlvoMcp::Outro);

        let nomes = registrar_codex(&arquivo, PORTA, "tok123", &backups).unwrap();
        assert_eq!(nomes, vec![NOME_ENTRADA_GROK.to_string()]);
        let texto = fs::read_to_string(&arquivo).unwrap();
        assert!(texto.starts_with("# configuração do usuário"));
        assert!(texto.contains("[mcp_servers.ai-ecosystem]"));
        assert!(texto.contains("[mcp_servers.ai-ecosystem.http_headers]"));
        assert!(texto.contains("trust_level = \"trusted\""));
        let doc: DocumentMut = texto.parse().unwrap();
        let nossa = &doc["mcp_servers"]["ai-ecosystem"];
        assert_eq!(nossa["url"].as_str(), Some("http://127.0.0.1:28457/mcp"));
        assert_eq!(
            nossa["http_headers"]["Authorization"].as_str(),
            Some("Bearer tok123")
        );
        assert_eq!(
            doc["mcp_servers"]["outro-http"]["http_headers"]["Authorization"].as_str(),
            Some("Bearer alheio")
        );
        // Backup do arquivo anterior.
        assert_eq!(backups_do_arquivo(&arquivo, &backups).len(), 1);

        // Repetir troca só o token, sem duplicar.
        registrar_codex(&arquivo, PORTA, "tok456", &backups).unwrap();
        let doc = ler_toml(&arquivo).unwrap().unwrap();
        assert_eq!(
            doc["mcp_servers"]["ai-ecosystem"]["http_headers"]["Authorization"].as_str(),
            Some("Bearer tok456")
        );
        let app: Vec<_> = listar_entradas_codex(&arquivo, PORTA)
            .unwrap()
            .into_iter()
            .filter(|e| e.aponta_para == AlvoMcp::App)
            .collect();
        assert_eq!(app.len(), 1);

        let tirados = remover_registro_codex(&arquivo, PORTA, &backups).unwrap();
        assert_eq!(tirados, vec![NOME_ENTRADA_GROK.to_string()]);
        let texto = fs::read_to_string(&arquivo).unwrap();
        assert!(!texto.contains("ai-ecosystem"));
        assert!(texto.contains("[mcp_servers.node_repl]"));
        assert!(matches!(
            remover_registro_codex(&arquivo, PORTA, &backups),
            Err(ErroNucleo::NadaParaTrocar(_))
        ));
    }

    #[test]
    fn atualiza_entrada_existente_com_outro_nome_e_tabela_inline() {
        let pasta = tempfile::tempdir().unwrap();
        let arquivo = pasta.path().join("config.toml");
        let backups = pasta.path().join("backups");
        fs::write(
            &arquivo,
            "[mcp_servers]\nmeu-app = { url = \"http://localhost:28457/mcp/\", http_headers = { authorization = \"Bearer velho\" } }\n",
        )
        .unwrap();
        let nomes = registrar_codex(&arquivo, PORTA, "novo", &backups).unwrap();
        assert_eq!(nomes, vec!["meu-app".to_string()]);
        let doc = ler_toml(&arquivo).unwrap().unwrap();
        let entrada = &doc["mcp_servers"]["meu-app"];
        assert_eq!(entrada["url"].as_str(), Some("http://127.0.0.1:28457/mcp"));
        assert_eq!(
            entrada["http_headers"]["authorization"].as_str(),
            Some("Bearer novo")
        );
        assert!(doc["mcp_servers"].get("ai-ecosystem").is_none());
    }

    #[test]
    fn cria_o_arquivo_e_recusa_toml_invalido_sem_tocar() {
        let pasta = tempfile::tempdir().unwrap();
        let arquivo = pasta.path().join(".codex").join("config.toml");
        let backups = pasta.path().join("backups");
        registrar_codex(&arquivo, PORTA, "tok", &backups).unwrap();
        let texto = fs::read_to_string(&arquivo).unwrap();
        assert!(!texto.contains("[mcp_servers]\n"));
        assert!(texto.contains("[mcp_servers.ai-ecosystem]"));

        fs::write(&arquivo, "isto = [nao fecha").unwrap();
        let erro = registrar_codex(&arquivo, PORTA, "segredo-nao-vaza", &backups).unwrap_err();
        assert!(!erro.to_string().contains("segredo"));
        assert_eq!(fs::read_to_string(&arquivo).unwrap(), "isto = [nao fecha");
        assert!(listar_entradas_codex(&arquivo, PORTA).is_err());
    }

    #[test]
    fn hooks_instala_preserva_alheios_faz_backup_e_remove() {
        let pasta = tempfile::tempdir().unwrap();
        let arquivo = caminho_hooks_codex(pasta.path());
        let backups = pasta.path().join("backups");
        let exe = pasta.path().join("Pasta Com Espaco").join(NOME_EXE_HOOK);
        fs::create_dir_all(arquivo.parent().unwrap()).unwrap();
        fs::write(
            &arquivo,
            r#"{"description":"meus hooks","hooks":{"Stop":[{"hooks":[{"type":"command","command":"outro.exe"}]}],"PreToolUse":[{"matcher":"Bash","hooks":[{"type":"command","command":"lint"}]}]}}"#,
        )
        .unwrap();
        assert!(!situacao_hooks_codex(&arquivo, &exe).instalado);

        instalar_hooks_codex(&arquivo, &exe, &backups).unwrap();
        assert_eq!(backups_do_arquivo(&arquivo, &backups).len(), 1);
        // Repetir não duplica.
        instalar_hooks_codex(&arquivo, &exe, &backups).unwrap();
        assert!(situacao_hooks_codex(&arquivo, &exe).instalado);
        let raiz = ler_json(&arquivo).unwrap().unwrap();
        assert_eq!(raiz["description"], "meus hooks");
        assert_eq!(
            raiz["hooks"]["PreToolUse"][0]["hooks"][0]["command"],
            "lint"
        );
        let stop = raiz["hooks"]["Stop"].as_array().unwrap();
        assert_eq!(stop.len(), 2);
        assert_eq!(stop[0]["hooks"][0]["command"], "outro.exe");
        let nosso = &stop[1]["hooks"][0];
        assert_eq!(nosso["type"], "command");
        assert_eq!(nosso["timeout"], 10);
        assert_eq!(nosso["command"], format!("\"{}\" codex log", exe.display()));
        let inicio = &raiz["hooks"]["SessionStart"][0]["hooks"][0];
        assert!(inicio["command"]
            .as_str()
            .unwrap()
            .ends_with(" codex inicio"));
        assert_eq!(comandos_do_app_codex(&arquivo).len(), 2);

        remover_hooks_codex(&arquivo, &backups).unwrap();
        let raiz = ler_json(&arquivo).unwrap().unwrap();
        assert_eq!(raiz["hooks"]["Stop"].as_array().unwrap().len(), 1);
        assert!(raiz["hooks"].get("SessionStart").is_none());
        assert_eq!(
            raiz["hooks"]["PreToolUse"][0]["hooks"][0]["command"],
            "lint"
        );
        assert!(!situacao_hooks_codex(&arquivo, &exe).instalado);
        assert!(
            crate::integracao::comando_do_hook(&raiz["hooks"]["Stop"][0]["hooks"][0]).is_some()
        );
    }

    #[test]
    fn hooks_cria_o_arquivo_e_remover_sem_arquivo_nao_falha() {
        let pasta = tempfile::tempdir().unwrap();
        let arquivo = caminho_hooks_codex(pasta.path());
        let backups = pasta.path().join("backups");
        remover_hooks_codex(&arquivo, &backups).unwrap();
        assert!(!arquivo.exists());
        instalar_hooks_codex(&arquivo, Path::new(NOME_EXE_HOOK), &backups).unwrap();
        assert!(arquivo.is_file());
        // Sem arquivo anterior não há backup.
        assert!(backups_do_arquivo(&arquivo, &backups).is_empty());
        fs::write(&arquivo, "[1]").unwrap();
        assert!(instalar_hooks_codex(&arquivo, Path::new(NOME_EXE_HOOK), &backups).is_err());
        assert_eq!(fs::read_to_string(&arquivo).unwrap(), "[1]");
    }
}
