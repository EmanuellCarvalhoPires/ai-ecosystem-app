//! Decisão do hook: funções puras que escolhem o texto de aviso (ou nenhum), sem tocar em disco nem rede.
//! O hook só avisa; nunca bloqueia nem devolve decisão de permissão.

use std::path::{Path, PathBuf};

use serde_json::Value;

/// Situação do ambiente no momento da chamada do hook.
#[derive(Debug, Clone, Default)]
pub struct Contexto {
    /// Pasta do cofre configurada no app (None: app ainda não configurado).
    pub pasta_cofre: Option<PathBuf>,
    /// O serviço do app aceitou uma conexão na porta conhecida.
    pub servico_no_ar: bool,
    /// Porta do serviço, se o servico.json existe.
    pub porta: Option<u16>,
    /// Nome real do servidor MCP no config do Claude Code.
    pub nome_servidor: Option<String>,
}

/// Normaliza um caminho para comparação: minúsculas, "/" no lugar de "\\" e sem barra final.
pub fn normalizar(caminho: &str) -> String {
    let mut texto = caminho.to_lowercase().replace('\\', "/");
    while texto.ends_with('/') {
        texto.pop();
    }
    texto
}

/// O caminho é a própria pasta ou está dentro dela (sem diferenciar maiúsculas nem o tipo de barra).
pub fn dentro_da_pasta(caminho: &str, pasta: &Path) -> bool {
    let pasta = normalizar(&pasta.to_string_lossy());
    if pasta.is_empty() {
        return false;
    }
    let caminho = normalizar(caminho);
    caminho == pasta || caminho.starts_with(&format!("{pasta}/"))
}

const PALAVRAS_BUSCA: [&str; 14] = [
    "grep",
    "rg",
    "findstr",
    "select-string",
    "get-childitem",
    "gci",
    "ls",
    "dir",
    "find",
    "cat",
    "type",
    "get-content",
    "head",
    "tail",
];

/// O comando de shell contém, como palavra, algum comando de busca ou leitura de arquivos.
pub fn comando_de_busca(comando: &str) -> bool {
    let minusculo = comando.to_lowercase();
    minusculo
        .split(|c: char| c.is_whitespace() || matches!(c, '|' | ';' | '(' | ')'))
        .any(|palavra| PALAVRAS_BUSCA.contains(&palavra))
}

fn texto<'a>(entrada: &'a Value, campo: &str) -> Option<&'a str> {
    entrada.get(campo).and_then(Value::as_str)
}

/// Alvo de uma busca do Claude Code: `None` se a chamada não é uma busca (outra tool, ou shell sem
/// comando de busca); `Some(None)` se é uma busca sem pasta conhecida; `Some(Some(pasta))` com a
/// pasta do `Grep`/`Glob` (`path`, senão o `cwd`) ou o `cwd` de uma busca no shell.
fn alvo_pretool(entrada: &Value) -> Option<Option<&str>> {
    let ferramenta = texto(entrada, "tool_name")?;
    let cwd = texto(entrada, "cwd");
    let parametros = entrada.get("tool_input");
    match ferramenta {
        "Grep" | "Glob" => Some(
            parametros
                .and_then(|p| texto(p, "path"))
                .filter(|p| !p.is_empty())
                .or(cwd),
        ),
        "Bash" | "PowerShell" => {
            let comando = parametros.and_then(|p| texto(p, "command"))?;
            comando_de_busca(comando).then_some(cwd)
        }
        _ => None,
    }
}

/// AIE-222: pasta-alvo de uma busca do Claude Code (`Grep`, `Glob` ou busca no shell), para decidir
/// se a dica da `code_search` cabe. Caminho relativo vale a partir do `cwd`.
pub fn alvo_de_busca_claude(entrada: &Value) -> Option<String> {
    let alvo = alvo_pretool(entrada)??;
    let caminho = Path::new(alvo);
    match texto(entrada, "cwd") {
        Some(cwd) if caminho.is_relative() => {
            Some(Path::new(cwd).join(caminho).to_string_lossy().into_owned())
        }
        _ => Some(alvo.to_string()),
    }
}

/// AIE-222: dica da `code_search` para quem vai buscar ou ler arquivos num repositório com grafo.
/// `nome_servidor` é o nome real do servidor MCP no Claude Code (sem ele, o nome simples da tool);
/// `claude` liga a instrução de carregar as tools adiadas (o Antigravity as vê direto). Só avisa.
pub fn dica_code_search(nome_servidor: Option<&str>, claude: bool) -> String {
    let (busca, todas) = match nome_servidor {
        Some(n) if claude => (
            format!("mcp__{n}__code_search"),
            format!("mcp__{n}__code_search,mcp__{n}__code_node,mcp__{n}__code_path"),
        ),
        _ => ("code_search".to_string(), String::new()),
    };
    let carregar = if todas.is_empty() {
        String::new()
    } else {
        format!(" Se as tools não estiverem carregadas: ToolSearch select:{todas}.")
    };
    let fim = if claude { "o comando" } else { "a busca" };
    format!(
        "Este repositório tem grafo de código. Para implementar ou alterar algo, chame antes {busca} (request: o pedido; terms: nomes e identificadores prováveis, em português e em inglês): devolve os arquivos candidatos a editar, os testes e as referências, sem abrir arquivos. A lista é de candidatos, nunca completa: leia só os trechos indicados e rode code_impact em cada arquivo antes de editá-lo.{carregar} Esta dica aparece uma vez por sessão e repositório e não bloqueia {fim}."
    )
}

fn aviso_pretool(entrada: &Value, ctx: &Contexto) -> Option<String> {
    let alvo = alvo_pretool(entrada)?;
    let dentro = match (alvo, ctx.pasta_cofre.as_ref()) {
        (Some(alvo), Some(pasta)) => dentro_da_pasta(alvo, pasta),
        _ => false,
    };
    if !ctx.servico_no_ar {
        return Some(
            "O AI Ecosystem não está respondendo: peça ao usuário para abrir o app e destravar para as tools do cofre voltarem. Este aviso não bloqueia o comando."
                .to_string(),
        );
    }
    let aviso = match (&ctx.nome_servidor, dentro) {
        (Some(n), true) => format!(
            "Dentro do cofre, prefira as tools do AI Ecosystem: mcp__{n}__search (conteúdo), mcp__{n}__find (nome de arquivo) e mcp__{n}__get_section (leitura de trecho). Se ainda não estiverem carregadas: ToolSearch select:mcp__{n}__search,mcp__{n}__find,mcp__{n}__get_section. Este aviso não bloqueia o comando."
        ),
        (Some(n), false) => format!(
            "Prefira as tools do AI Ecosystem também fora do cofre, passando o caminho absoluto da pasta: mcp__{n}__search (conteúdo), mcp__{n}__find (nome de arquivo) e mcp__{n}__get_section (leitura de trecho). Se ainda não estiverem carregadas: ToolSearch select:mcp__{n}__search,mcp__{n}__find,mcp__{n}__get_section. Este aviso não bloqueia o comando."
        ),
        (None, true) => "Dentro do cofre, prefira as tools search, find e get_section do servidor MCP do AI Ecosystem. Este aviso não bloqueia o comando.".to_string(),
        (None, false) => "Prefira as tools search, find e get_section do servidor MCP do AI Ecosystem também fora do cofre, passando o caminho absoluto da pasta. Este aviso não bloqueia o comando.".to_string(),
    };
    Some(aviso)
}

fn aviso_falha(entrada: &Value, ctx: &Contexto) -> Option<String> {
    let ferramenta = texto(entrada, "tool_name")?;
    let prefixo = match &ctx.nome_servidor {
        Some(n) => format!("mcp__{n}__"),
        None => "mcp__".to_string(),
    };
    if !ferramenta.starts_with(&prefixo) {
        return None;
    }
    if !ctx.servico_no_ar {
        let porta = ctx
            .porta
            .map(|p| format!(" (porta {p} fechada)"))
            .unwrap_or_default();
        return Some(format!(
            "O AI Ecosystem não está respondendo{porta}. Peça ao usuário para abrir o app e destravar; repetir a chamada não resolve."
        ));
    }
    Some(
        "A chamada falhou, mas o AI Ecosystem está no ar: leia o erro, corrija os argumentos e chame de novo. Se o erro disser que o módulo ainda roda no Obsidian, peça para abrir o Obsidian."
            .to_string(),
    )
}

/// Decide o texto de contexto para o evento ("pretool" ou "falha"); None = nada a dizer.
pub fn decidir(evento: &str, entrada: &Value, ctx: &Contexto) -> Option<String> {
    match evento {
        "pretool" => aviso_pretool(entrada, ctx),
        "falha" => aviso_falha(entrada, ctx),
        _ => None,
    }
}

// ---------------------------------------------------------------------------------------------
// Grok Build (Janela de Agentes, fork do Cursor)
// ---------------------------------------------------------------------------------------------
//
// Conferido no código do Grok Build 3.32.25: o `preToolUse` chega com `tool_name` (`Shell`, `Grep`,
// `Glob`, `Read`...), `tool_input`, `cwd`, `conversation_id` e `workspace_roots`; as tools MCP são
// chamadas pelo modelo com a tool `CallMcpTool` (`server`, `tool_name`, `tool_args`) e aparecem nos
// matchers como `MCP:<tool>`. O `additional_context` do `preToolUse` só chega ao modelo depois da
// chamada: a dica vale para as próximas, e o hook nunca bloqueia (`permission` fica de fora).

/// Nome com que o app registra o servidor no `~/.cursor/mcp.json`.
pub const SERVIDOR_GROK: &str = "ai-ecosystem";

/// Chaves de pasta no `tool_input` das buscas do Grok (`Grep` usa `path`, `Glob` usa
/// `target_directory`); as outras ficam por tolerância.
const CHAVES_CAMINHO_GROK: [&str; 4] = ["path", "target_directory", "directory", "dir"];

/// Tira a barra de um caminho de URI do Windows (`/c:/Users/...` vira `c:/Users/...`).
fn sem_barra_de_uri(caminho: &str) -> &str {
    let b = caminho.as_bytes();
    if b.len() >= 3 && b[0] == b'/' && b[1].is_ascii_alphabetic() && b[2] == b':' {
        &caminho[1..]
    } else {
        caminho
    }
}

/// Pasta de trabalho do Grok: `cwd`, senão a primeira de `workspace_roots` (que vem como
/// `uri.path`, com barra antes da letra do disco no Windows).
fn cwd_grok(entrada: &Value) -> Option<&str> {
    texto(entrada, "cwd")
        .filter(|c| !c.is_empty())
        .or_else(|| {
            entrada
                .get("workspace_roots")
                .and_then(|w| w.get(0))
                .and_then(Value::as_str)
        })
        .map(sem_barra_de_uri)
}

/// Alvo de uma busca do Grok: `None` se não é busca; `Some(None)` se é busca sem pasta conhecida.
fn alvo_pretool_grok(entrada: &Value) -> Option<Option<String>> {
    let ferramenta = texto(entrada, "tool_name")?;
    let cwd = cwd_grok(entrada);
    let parametros = entrada.get("tool_input");
    let junta = |caminho: &str| -> String {
        match cwd {
            Some(base) if Path::new(caminho).is_relative() => {
                Path::new(base).join(caminho).to_string_lossy().into_owned()
            }
            _ => caminho.to_string(),
        }
    };
    match ferramenta {
        "Grep" | "Glob" => {
            let caminho = CHAVES_CAMINHO_GROK.iter().find_map(|chave| {
                parametros
                    .and_then(|p| texto(p, chave))
                    .filter(|c| !c.is_empty())
            });
            Some(caminho.map(junta).or_else(|| cwd.map(String::from)))
        }
        "Shell" | "Bash" | "run_terminal_command" => {
            let comando = parametros.and_then(|p| texto(p, "command"))?;
            comando_de_busca(comando).then(|| cwd.map(String::from))
        }
        _ => None,
    }
}

/// AIE-222: pasta-alvo de uma busca do Grok, para a dica da `code_search`.
pub fn alvo_de_busca_grok(entrada: &Value) -> Option<String> {
    alvo_pretool_grok(entrada)?
}

/// Como chamar uma tool do app no Grok Build.
fn como_chamar_grok(tools: &str) -> String {
    format!(
        "pela tool CallMcpTool (server: o identificador do servidor {SERVIDOR_GROK}, como aparece na pasta mcps do projeto; tool_name: {tools})"
    )
}

/// Dica da `code_search` para o Grok Build.
pub fn dica_code_search_grok() -> String {
    format!(
        "{} No Grok Build, chame {}.",
        dica_code_search(None, false),
        como_chamar_grok("code_search, code_node, code_path ou code_impact via tools_run")
    )
}

fn aviso_pretool_grok(entrada: &Value, ctx: &Contexto) -> Option<String> {
    let alvo = alvo_pretool_grok(entrada)?;
    if !ctx.servico_no_ar {
        return Some(
            "O AI Ecosystem não está respondendo: peça ao usuário para abrir o app e destravar para as tools do cofre voltarem. Este aviso não bloqueia o comando."
                .to_string(),
        );
    }
    let dentro = match (alvo, ctx.pasta_cofre.as_ref()) {
        (Some(alvo), Some(pasta)) => dentro_da_pasta(&alvo, pasta),
        _ => false,
    };
    let chamar = como_chamar_grok("search, find ou get_section");
    Some(if dentro {
        format!("Dentro do cofre, prefira as tools do AI Ecosystem: search (conteúdo), find (nome de arquivo) e get_section (leitura de trecho), {chamar}. Este aviso não bloqueia o comando.")
    } else {
        format!("Prefira as tools do AI Ecosystem também fora do cofre, passando o caminho absoluto da pasta: search (conteúdo), find (nome de arquivo) e get_section (leitura de trecho), {chamar}. Este aviso não bloqueia o comando.")
    })
}

/// Tools expostas pelo app no `tools/list` (as que podem chegar como `MCP:<tool>` no Grok).
const TOOLS_EXPOSTAS_GROK: [&str; 7] = [
    "search",
    "find",
    "get_section",
    "tools_run",
    "code_search",
    "code_node",
    "code_path",
];

/// A falha é de uma tool do app? `CallMcpTool` com o servidor do app, `MCP:<tool>` de uma tool
/// exposta pelo app (o nome do servidor não vem junto) ou `mcp__<servidor do app>__*`.
fn falha_e_do_app_grok(entrada: &Value) -> bool {
    let Some(ferramenta) = texto(entrada, "tool_name") else {
        return false;
    };
    if ferramenta == "CallMcpTool" {
        return entrada
            .get("tool_input")
            .and_then(|p| texto(p, "server"))
            .is_some_and(|s| s.to_lowercase().contains(SERVIDOR_GROK));
    }
    if let Some(tool) = ferramenta.strip_prefix("MCP:") {
        let tool = tool.trim();
        return TOOLS_EXPOSTAS_GROK.contains(&tool)
            || tool.starts_with("kanban_")
            || tool.starts_with("git_");
    }
    ferramenta
        .to_lowercase()
        .starts_with(&format!("mcp__{SERVIDOR_GROK}__"))
        || ferramenta
            .to_lowercase()
            .starts_with(&format!("{SERVIDOR_GROK}__"))
}

fn aviso_falha_grok(entrada: &Value, ctx: &Contexto) -> Option<String> {
    if !falha_e_do_app_grok(entrada) {
        return None;
    }
    if !ctx.servico_no_ar {
        let porta = ctx
            .porta
            .map(|p| format!(" (porta {p} fechada)"))
            .unwrap_or_default();
        return Some(format!(
            "O AI Ecosystem não está respondendo{porta}. Peça ao usuário para abrir o app e destravar; repetir a chamada não resolve."
        ));
    }
    Some(
        "A chamada falhou, mas o AI Ecosystem está no ar: leia o erro, corrija os argumentos e chame de novo pelo CallMcpTool."
            .to_string(),
    )
}

/// Decide o texto de contexto do Grok para o evento ("pretool" ou "falha"); None = nada a dizer.
pub fn decidir_grok(evento: &str, entrada: &Value, ctx: &Contexto) -> Option<String> {
    match evento {
        "pretool" => aviso_pretool_grok(entrada, ctx),
        "falha" => aviso_falha_grok(entrada, ctx),
        _ => None,
    }
}

/// O hook do Claude foi disparado pelo Grok Build? O Grok Build roda os hooks de
/// `~/.claude/settings.json` e `.claude/settings*.json` com a própria entrada (que traz
/// `cursor_version`) e define `CURSOR_VERSION` e `CURSOR_PROJECT_DIR` no ambiente do hook.
pub fn disparado_pelo_grok(entrada: Option<&Value>, ambiente: &dyn Fn(&str) -> bool) -> bool {
    let na_entrada = entrada.is_some_and(|e| e.get("cursor_version").is_some());
    na_entrada || (ambiente("CURSOR_VERSION") && ambiente("CURSOR_PROJECT_DIR"))
}

/// Tools do Antigravity em que o hook responde (só leitura, nunca as que alteram algo).
pub const LEITURA_ANTIGRAVITY: [&str; 2] = ["grep_search", "find_by_name"];

/// Nomes possíveis do argumento de caminho (os argumentos não são documentados).
const CHAVES_CAMINHO: [&str; 6] = [
    "SearchPath",
    "SearchDirectory",
    "DirectoryPath",
    "Directory",
    "Path",
    "AbsolutePath",
];

/// Caminho-alvo da busca do Antigravity: argumento tolerante, senão a primeira pasta do workspace.
pub fn alvo_antigravity(entrada: &Value) -> Option<String> {
    if let Some(args) = entrada
        .get("toolCall")
        .and_then(|t| t.get("args"))
        .and_then(Value::as_object)
    {
        for chave in CHAVES_CAMINHO {
            let achado = args
                .iter()
                .find(|(nome, valor)| {
                    nome.eq_ignore_ascii_case(chave)
                        && valor.as_str().is_some_and(|v| !v.is_empty())
                })
                .and_then(|(_, valor)| valor.as_str());
            if let Some(caminho) = achado {
                return Some(caminho.to_string());
            }
        }
    }
    entrada
        .get("workspacePaths")
        .and_then(|w| w.get(0))
        .and_then(Value::as_str)
        .map(String::from)
}

/// Decisão do PreToolUse do Antigravity: só "allow" com a dica em "reason", e só em tools de leitura.
pub fn decidir_antigravity_pretool(entrada: &Value, ctx: &Contexto) -> Option<Value> {
    let nome = entrada
        .get("toolCall")
        .and_then(|t| t.get("name"))
        .and_then(Value::as_str)?;
    if !LEITURA_ANTIGRAVITY.contains(&nome) {
        return None;
    }
    let dentro = match (alvo_antigravity(entrada), ctx.pasta_cofre.as_ref()) {
        (Some(alvo), Some(pasta)) => dentro_da_pasta(&alvo, pasta),
        _ => false,
    };
    let texto = if !ctx.servico_no_ar {
        "O AI Ecosystem não está respondendo: peça ao usuário para abrir o app e destravar para as tools do cofre voltarem. Este aviso não bloqueia a busca."
    } else if dentro {
        "Dentro do cofre, prefira as tools search (conteúdo), find (nome de arquivo) e get_section (leitura de trecho) do servidor MCP do AI Ecosystem. Este aviso não bloqueia a busca."
    } else {
        "Prefira as tools search, find e get_section do servidor MCP do AI Ecosystem também fora do cofre, passando o caminho absoluto da pasta. Este aviso não bloqueia a busca."
    };
    Some(serde_json::json!({"decision": "allow", "reason": texto}))
}

/// Texto do aviso do PreInvocation (app fechado).
pub fn texto_invocacao(ctx: &Contexto) -> String {
    let porta = ctx
        .porta
        .map(|p| format!(" (porta {p} fechada)"))
        .unwrap_or_default();
    format!(
        "O AI Ecosystem não está respondendo{porta}. As tools do cofre (search, find, get_section e as demais do servidor MCP do AI Ecosystem) vão falhar até o usuário abrir o app e destravar: avise o usuário e não repita as chamadas."
    )
}

/// Nome do arquivo (na pasta de dados) com o registro dos avisos por conversa.
pub const NOME_ARQUIVO_AVISOS: &str = "hook-avisos.json";
/// Intervalo mínimo entre dois avisos na mesma conversa.
pub const INTERVALO_AVISO_S: u64 = 600;
/// Tempo em que o registro de uma conversa é mantido.
pub const RETENCAO_AVISO_S: u64 = 86_400;

/// Passou tempo suficiente desde o último aviso desta conversa (ou nunca avisou).
pub fn deve_avisar(registro: &serde_json::Map<String, Value>, conversa: &str, agora: u64) -> bool {
    match registro.get(conversa).and_then(Value::as_u64) {
        Some(ultimo) => agora.saturating_sub(ultimo) >= INTERVALO_AVISO_S,
        None => true,
    }
}

/// Remove do registro as conversas antigas ou com valor inválido.
pub fn podar_avisos(registro: &mut serde_json::Map<String, Value>, agora: u64) {
    registro.retain(|_, valor| {
        valor
            .as_u64()
            .is_some_and(|v| agora.saturating_sub(v) <= RETENCAO_AVISO_S)
    });
}

#[cfg(test)]
mod testes {
    use super::*;
    use serde_json::json;

    #[test]
    fn alvo_antigravity_tolerante() {
        let minuscula = json!({"toolCall":{"name":"grep_search","args":{"searchpath":"C:\\A"}},"workspacePaths":["C:\\W"]});
        assert_eq!(alvo_antigravity(&minuscula).as_deref(), Some("C:\\A"));
        let diretorio =
            json!({"toolCall":{"name":"find_by_name","args":{"SearchDirectory":"C:\\B"}}});
        assert_eq!(alvo_antigravity(&diretorio).as_deref(), Some("C:\\B"));
        let sem_chave = json!({"toolCall":{"name":"grep_search","args":{"Query":"x"}},"workspacePaths":["C:\\W"]});
        assert_eq!(alvo_antigravity(&sem_chave).as_deref(), Some("C:\\W"));
        let nada = json!({"toolCall":{"name":"grep_search","args":{}}});
        assert_eq!(alvo_antigravity(&nada), None);
    }

    #[test]
    fn antigravity_pretool_decide_so_leitura() {
        let dentro =
            json!({"toolCall":{"name":"grep_search","args":{"SearchPath":"C:\\Cofre\\N"}}});
        let fora = json!({"toolCall":{"name":"grep_search","args":{"SearchPath":"C:\\Outro"}}});
        let busca =
            json!({"toolCall":{"name":"find_by_name","args":{"SearchDirectory":"C:\\Cofre"}}});
        let comando = json!({"toolCall":{"name":"run_command","args":{"CommandLine":"grep x"}}});
        let ver = json!({"toolCall":{"name":"view_file","args":{"AbsolutePath":"C:\\Cofre\\a"}}});
        let no_ar = ctx(true, None);
        let r = decidir_antigravity_pretool(&dentro, &no_ar).unwrap();
        assert!(r["reason"].as_str().unwrap().starts_with("Dentro do cofre"));
        let r = decidir_antigravity_pretool(&fora, &no_ar).unwrap();
        assert!(r["reason"].as_str().unwrap().contains("caminho absoluto"));
        let r = decidir_antigravity_pretool(&dentro, &ctx(false, None)).unwrap();
        assert!(r["reason"]
            .as_str()
            .unwrap()
            .contains("não está respondendo"));
        let r = decidir_antigravity_pretool(&busca, &no_ar).unwrap();
        assert!(r["reason"].as_str().unwrap().starts_with("Dentro do cofre"));
        assert_eq!(decidir_antigravity_pretool(&comando, &no_ar), None);
        assert_eq!(decidir_antigravity_pretool(&ver, &no_ar), None);
        for entrada in [&dentro, &fora, &busca] {
            for c in [ctx(true, None), ctx(false, None)] {
                let r = decidir_antigravity_pretool(entrada, &c).unwrap();
                assert_eq!(r["decision"], "allow");
            }
        }
    }

    #[test]
    fn texto_invocacao_cita_a_porta() {
        assert!(texto_invocacao(&ctx(false, None)).contains("(porta 28457 fechada)"));
        let mut sem_porta = ctx(false, None);
        sem_porta.porta = None;
        assert!(texto_invocacao(&sem_porta).starts_with("O AI Ecosystem não está respondendo."));
    }

    #[test]
    fn deve_avisar_respeita_o_intervalo() {
        let mut registro = serde_json::Map::new();
        assert!(deve_avisar(&registro, "c1", 1000));
        registro.insert("c1".into(), json!(1000));
        assert!(!deve_avisar(&registro, "c1", 1599));
        assert!(deve_avisar(&registro, "c1", 1600));
        assert!(deve_avisar(&registro, "c2", 1001));
    }

    #[test]
    fn podar_avisos_tira_so_os_antigos() {
        let mut registro = serde_json::Map::new();
        registro.insert("velha".into(), json!(1000));
        registro.insert("nova".into(), json!(1000 + 86_401 - 10));
        podar_avisos(&mut registro, 1000 + 86_401);
        assert!(!registro.contains_key("velha"));
        assert!(registro.contains_key("nova"));
    }

    fn ctx(no_ar: bool, nome: Option<&str>) -> Contexto {
        Contexto {
            pasta_cofre: Some(PathBuf::from("C:\\Cofre")),
            servico_no_ar: no_ar,
            porta: Some(28457),
            nome_servidor: nome.map(String::from),
        }
    }

    #[test]
    fn dentro_da_pasta_ignora_maiusculas_e_barras() {
        let pasta = Path::new("C:\\Cofre");
        assert!(dentro_da_pasta("c:\\cofre", pasta));
        assert!(dentro_da_pasta("C:/Cofre/Notas/a.md", pasta));
        assert!(dentro_da_pasta("C:\\COFRE\\", pasta));
        assert!(dentro_da_pasta("C:\\Cofre\\Notas", Path::new("c:/cofre/")));
    }

    #[test]
    fn dentro_da_pasta_rejeita_prefixo_parecido_e_fora() {
        let pasta = Path::new("C:\\Cofre");
        assert!(!dentro_da_pasta("C:\\Cofre2", pasta));
        assert!(!dentro_da_pasta("C:\\Cofre2\\a", pasta));
        assert!(!dentro_da_pasta("C:\\Outro", pasta));
    }

    #[test]
    fn comando_de_busca_reconhece_palavras() {
        assert!(!comando_de_busca("npm test"));
        assert!(!comando_de_busca("git status"));
        assert!(comando_de_busca("rg termo"));
        assert!(comando_de_busca("Get-ChildItem -Recurse"));
        assert!(comando_de_busca("echo a|grep a"));
        assert!(comando_de_busca("(gci);ls"));
    }

    #[test]
    fn grep_dentro_do_cofre_com_nome() {
        let entrada = json!({"tool_name":"Grep","cwd":"C:\\Outro","tool_input":{"pattern":"x","path":"C:\\Cofre\\Notas"}});
        let texto = decidir("pretool", &entrada, &ctx(true, Some("AI-Ecosystem"))).unwrap();
        assert!(texto.contains("mcp__AI-Ecosystem__search"));
        assert!(texto.contains("ToolSearch select:mcp__AI-Ecosystem__search"));
        assert!(texto.starts_with("Dentro do cofre, prefira as tools do AI Ecosystem"));
        assert!(!texto.contains("use Read e Grep direto"));
    }

    #[test]
    fn grep_dentro_do_cofre_sem_nome() {
        let entrada = json!({"tool_name":"Grep","cwd":"C:\\Cofre","tool_input":{"pattern":"x"}});
        let texto = decidir("pretool", &entrada, &ctx(true, None)).unwrap();
        assert!(texto.starts_with("Dentro do cofre, prefira as tools search, find e get_section"));
        assert!(!texto.contains("use Read e Grep direto"));
    }

    #[test]
    fn grep_fora_do_cofre_avisa_tambem_fora() {
        let entrada = json!({"tool_name":"Grep","cwd":"C:\\Cofre","tool_input":{"pattern":"x","path":"C:\\Codigo"}});
        let com_nome = decidir("pretool", &entrada, &ctx(true, Some("AI-Ecosystem"))).unwrap();
        assert!(com_nome.starts_with("Prefira as tools do AI Ecosystem também fora do cofre"));
        assert!(com_nome.contains("caminho absoluto"));
        assert!(com_nome.contains("mcp__AI-Ecosystem__get_section"));
        assert!(!com_nome.contains("use Read e Grep direto"));
        let sem_nome = decidir("pretool", &entrada, &ctx(true, None)).unwrap();
        assert!(sem_nome.starts_with("Prefira as tools search, find e get_section"));
        assert!(sem_nome.contains("também fora do cofre"));
    }

    #[test]
    fn glob_sem_path_usa_cwd() {
        let dentro = json!({"tool_name":"Glob","cwd":"C:\\Cofre","tool_input":{"pattern":"*.md"}});
        let fora = json!({"tool_name":"Glob","cwd":"C:\\Codigo","tool_input":{"pattern":"*.md"}});
        let texto_dentro = decidir("pretool", &dentro, &ctx(true, None)).unwrap();
        assert!(texto_dentro.starts_with("Dentro do cofre"));
        let texto_fora = decidir("pretool", &fora, &ctx(true, None)).unwrap();
        assert!(texto_fora.contains("também fora do cofre"));
    }

    #[test]
    fn bash_com_e_sem_busca() {
        let com =
            json!({"tool_name":"Bash","cwd":"C:\\Codigo","tool_input":{"command":"grep -r x ."}});
        let sem =
            json!({"tool_name":"Bash","cwd":"C:\\Cofre","tool_input":{"command":"git status"}});
        let ps = json!({"tool_name":"PowerShell","cwd":"C:\\Cofre","tool_input":{"command":"Get-ChildItem"}});
        let texto = decidir("pretool", &com, &ctx(true, None)).unwrap();
        assert!(texto.contains("também fora do cofre"));
        assert_eq!(decidir("pretool", &sem, &ctx(true, None)), None);
        let texto_ps = decidir("pretool", &ps, &ctx(true, None)).unwrap();
        assert!(texto_ps.starts_with("Dentro do cofre"));
    }

    #[test]
    fn outras_tools_ficam_caladas_e_sem_cofre_avisa_como_fora() {
        let leitura = json!({"tool_name":"Read","cwd":"C:\\Cofre","tool_input":{}});
        assert_eq!(decidir("pretool", &leitura, &ctx(true, None)), None);
        let grep = json!({"tool_name":"Grep","cwd":"C:\\Cofre","tool_input":{}});
        let sem_cofre = Contexto {
            servico_no_ar: true,
            ..Contexto::default()
        };
        let texto = decidir("pretool", &grep, &sem_cofre).unwrap();
        assert!(texto.contains("também fora do cofre"));
        let sem_alvo = json!({"tool_name":"Grep","tool_input":{}});
        let texto = decidir("pretool", &sem_alvo, &ctx(true, None)).unwrap();
        assert!(texto.contains("também fora do cofre"));
    }

    #[test]
    fn servico_fora_do_ar_avisa_para_abrir_o_app() {
        let dentro = json!({"tool_name":"Grep","cwd":"C:\\Cofre","tool_input":{}});
        let fora = json!({"tool_name":"Grep","cwd":"C:\\Codigo","tool_input":{}});
        for entrada in [dentro, fora] {
            let texto = decidir("pretool", &entrada, &ctx(false, Some("AI-Ecosystem"))).unwrap();
            assert!(texto.contains("não está respondendo"));
        }
    }

    #[test]
    fn falha_com_nome_do_servidor() {
        let propria = json!({"tool_name":"mcp__AI-Ecosystem__search"});
        let outra = json!({"tool_name":"mcp__Outro__search"});
        let texto = decidir("falha", &propria, &ctx(false, Some("AI-Ecosystem"))).unwrap();
        assert!(texto.contains("(porta 28457 fechada)"));
        assert_eq!(
            decidir("falha", &outra, &ctx(false, Some("AI-Ecosystem"))),
            None
        );
        let no_ar = decidir("falha", &propria, &ctx(true, Some("AI-Ecosystem"))).unwrap();
        assert!(no_ar.contains("está no ar"));
    }

    #[test]
    fn falha_sem_nome_do_servidor() {
        let mcp = json!({"tool_name":"mcp__qualquer__tool"});
        let nativa = json!({"tool_name":"Grep"});
        assert!(decidir("falha", &mcp, &ctx(true, None)).is_some());
        assert_eq!(decidir("falha", &nativa, &ctx(true, None)), None);
        let mut sem_porta = ctx(false, None);
        sem_porta.porta = None;
        let texto = decidir("falha", &mcp, &sem_porta).unwrap();
        assert!(texto.starts_with("O AI Ecosystem não está respondendo. Peça"));
    }

    #[test]
    fn alvo_de_busca_claude_so_existe_em_busca() {
        let grep = json!({"tool_name":"Grep","cwd":"C:\\Repo","tool_input":{"pattern":"x","path":"C:\\Repo\\crates"}});
        assert_eq!(
            alvo_de_busca_claude(&grep).as_deref(),
            Some("C:\\Repo\\crates")
        );
        let sem_path = json!({"tool_name":"Glob","cwd":"C:\\Repo","tool_input":{"pattern":"*.rs"}});
        assert_eq!(alvo_de_busca_claude(&sem_path).as_deref(), Some("C:\\Repo"));
        let shell = json!({"tool_name":"Bash","cwd":"C:\\Repo","tool_input":{"command":"rg x"}});
        assert_eq!(alvo_de_busca_claude(&shell).as_deref(), Some("C:\\Repo"));
        let ps = json!({"tool_name":"PowerShell","cwd":"C:\\Repo","tool_input":{"command":"Get-ChildItem"}});
        assert_eq!(alvo_de_busca_claude(&ps).as_deref(), Some("C:\\Repo"));
        let relativo = json!({"tool_name":"Grep","cwd":"C:\\Repo","tool_input":{"path":"crates"}});
        assert_eq!(
            Path::new(&alvo_de_busca_claude(&relativo).unwrap()),
            Path::new("C:\\Repo").join("crates")
        );
        // Não é busca, ou não há onde procurar.
        let git =
            json!({"tool_name":"Bash","cwd":"C:\\Repo","tool_input":{"command":"git status"}});
        assert_eq!(alvo_de_busca_claude(&git), None);
        let leitura = json!({"tool_name":"Read","cwd":"C:\\Repo","tool_input":{}});
        assert_eq!(alvo_de_busca_claude(&leitura), None);
        let sem_pasta = json!({"tool_name":"Grep","tool_input":{}});
        assert_eq!(alvo_de_busca_claude(&sem_pasta), None);
    }

    #[test]
    fn dica_code_search_claude_cita_o_nome_real_e_as_tools_adiadas() {
        let com_nome = dica_code_search(Some("AI-Ecosystem"), true);
        assert!(com_nome.starts_with("Este repositório tem grafo de código"));
        assert!(com_nome.contains("mcp__AI-Ecosystem__code_search (request"));
        assert!(com_nome.contains(
            "ToolSearch select:mcp__AI-Ecosystem__code_search,mcp__AI-Ecosystem__code_node,mcp__AI-Ecosystem__code_path"
        ));
        assert!(com_nome.contains("code_impact"));
        assert!(com_nome.contains("não bloqueia o comando"));
        let sem_nome = dica_code_search(None, true);
        assert!(sem_nome.contains("chame antes code_search (request"));
        assert!(!sem_nome.contains("ToolSearch"));
    }

    #[test]
    fn dica_code_search_antigravity_usa_o_nome_simples() {
        let texto = dica_code_search(Some("AI-Ecosystem"), false);
        assert!(texto.contains("chame antes code_search (request"));
        assert!(!texto.contains("mcp__") && !texto.contains("ToolSearch"));
        assert!(texto.contains("não bloqueia a busca"));
    }

    #[test]
    fn grok_pretool_avisa_em_busca_e_cala_no_resto() {
        let grep = json!({"tool_name":"Grep","cwd":"C:\\Cofre","tool_input":{"pattern":"x","path":"Notas"},"cursor_version":"3.32.25"});
        let texto = decidir_grok("pretool", &grep, &ctx(true, None)).unwrap();
        assert!(texto.starts_with("Dentro do cofre"));
        assert!(texto.contains("CallMcpTool") && !texto.contains("ToolSearch"));
        let glob = json!({"tool_name":"Glob","tool_input":{"glob_pattern":"*.rs","target_directory":"C:\\Codigo"},"workspace_roots":["/c:/Cofre"]});
        assert!(decidir_grok("pretool", &glob, &ctx(true, None))
            .unwrap()
            .contains("também fora do cofre"));
        // Sem cwd, a raiz do workspace (`/c:/...`) vale como pasta.
        let sem_cwd = json!({"tool_name":"Grep","tool_input":{"pattern":"x"},"workspace_roots":["/c:/Cofre"]});
        assert!(decidir_grok("pretool", &sem_cwd, &ctx(true, None))
            .unwrap()
            .starts_with("Dentro do cofre"));
        let shell =
            json!({"tool_name":"Shell","cwd":"C:\\Cofre","tool_input":{"command":"rg termo"}});
        assert!(decidir_grok("pretool", &shell, &ctx(true, None)).is_some());
        let git =
            json!({"tool_name":"Shell","cwd":"C:\\Cofre","tool_input":{"command":"git status"}});
        assert_eq!(decidir_grok("pretool", &git, &ctx(true, None)), None);
        let leitura = json!({"tool_name":"Read","cwd":"C:\\Cofre","tool_input":{"path":"a.md"}});
        assert_eq!(decidir_grok("pretool", &leitura, &ctx(true, None)), None);
        assert!(decidir_grok("pretool", &grep, &ctx(false, None))
            .unwrap()
            .contains("não está respondendo"));
        assert_eq!(
            alvo_de_busca_grok(&grep).map(|a| a.replace('\\', "/")),
            Some("C:/Cofre/Notas".to_string())
        );
    }

    #[test]
    fn grok_falha_so_nas_tools_do_app() {
        let chamada = json!({"tool_name":"CallMcpTool","tool_input":{"server":"user-ai-ecosystem","tool_name":"search"}});
        let exposta = json!({"tool_name":"MCP:get_section"});
        let kanban = json!({"tool_name":"MCP:kanban_get_board"});
        let alheia = json!({"tool_name":"MCP:list_issues"});
        let outro_servidor =
            json!({"tool_name":"CallMcpTool","tool_input":{"server":"plugin-gmail-gmail"}});
        let nativa = json!({"tool_name":"Shell"});
        for e in [&chamada, &exposta, &kanban] {
            assert!(decidir_grok("falha", e, &ctx(true, None))
                .unwrap()
                .contains("está no ar"));
        }
        assert!(decidir_grok("falha", &chamada, &ctx(false, None))
            .unwrap()
            .contains("(porta 28457 fechada)"));
        for e in [&alheia, &outro_servidor, &nativa] {
            assert_eq!(decidir_grok("falha", e, &ctx(true, None)), None);
        }
    }

    #[test]
    fn hook_do_claude_reconhece_o_disparo_pelo_grok() {
        let nada = |_: &str| false;
        let tudo = |_: &str| true;
        let so_versao = |n: &str| n == "CURSOR_VERSION";
        let do_grok = json!({"hook_event_name":"stop","cursor_version":"3.32.25"});
        let do_claude = json!({"hook_event_name":"Stop","session_id":"s"});
        assert!(disparado_pelo_grok(Some(&do_grok), &nada));
        assert!(!disparado_pelo_grok(Some(&do_claude), &nada));
        assert!(disparado_pelo_grok(Some(&do_claude), &tudo));
        assert!(!disparado_pelo_grok(None, &so_versao));
        assert!(disparado_pelo_grok(None, &tudo));
    }

    #[test]
    fn evento_desconhecido_nao_diz_nada() {
        let entrada = json!({"tool_name":"Grep","cwd":"C:\\Cofre","tool_input":{}});
        assert_eq!(decidir("outro", &entrada, &ctx(true, None)), None);
    }
}
