//! Decisão do hook: funções puras que escolhem o texto de aviso (ou nenhum), sem tocar em disco nem rede.
//! O hook só avisa; nunca bloqueia nem devolve decisão de permissão.

use std::path::{Path, PathBuf};

use serde_json::Value;

use crate::protocolo::{normalizar_caminho, AgenteHook, EntradaHook, EventoHook};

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

/// Nome com que o app registra o servidor no `~/.cursor/mcp.json`.
pub const SERVIDOR_GROK: &str = "ai-ecosystem";

/// O caminho é a própria pasta ou está dentro dela (sem diferenciar maiúsculas nem o tipo de barra).
pub fn dentro_da_pasta(caminho: &str, pasta: &Path) -> bool {
    let pasta = normalizar_caminho(&pasta.to_string_lossy());
    if pasta.is_empty() {
        return false;
    }
    let caminho = normalizar_caminho(caminho);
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

fn resolver_relativo(base: Option<&str>, caminho: &str) -> String {
    match base {
        Some(b) if Path::new(caminho).is_relative() => {
            Path::new(b).join(caminho).to_string_lossy().into_owned()
        }
        _ => caminho.to_string(),
    }
}

/// Chaves de pasta no `tool_input` das buscas do Grok (`Grep` usa `path`, `Glob` usa
/// `target_directory`); as outras ficam por tolerância.
const CHAVES_CAMINHO_GROK: [&str; 4] = ["path", "target_directory", "directory", "dir"];

/// Tools do Antigravity em que o hook responde (só leitura, nunca as que alteram algo).
pub const LEITURA_ANTIGRAVITY: [&str; 2] = ["grep_search", "find_by_name"];

/// Nomes possíveis do argumento de caminho no Antigravity (os argumentos não são documentados).
const CHAVES_CAMINHO_ANTIGRAVITY: [&str; 6] = [
    "SearchPath",
    "SearchDirectory",
    "DirectoryPath",
    "Directory",
    "Path",
    "AbsolutePath",
];

/// Alvo de uma busca em qualquer agente: `None` se a chamada não é uma busca; `Some(None)` se é
/// busca sem pasta conhecida; `Some(Some(pasta))` com a pasta da busca.
fn alvo_pretool(entrada: &EntradaHook) -> Option<Option<String>> {
    let ferramenta = entrada.tool_name.as_deref()?;
    let parametros = entrada.tool_input.as_ref();
    let cwd = entrada.cwd.as_deref();
    match entrada.agente {
        AgenteHook::Claude => match ferramenta {
            "Grep" | "Glob" => {
                let caminho = parametros
                    .and_then(|p| texto(p, "path"))
                    .filter(|p| !p.is_empty())
                    .map(|p| resolver_relativo(cwd, p))
                    .or_else(|| cwd.map(String::from));
                Some(caminho)
            }
            "Bash" | "PowerShell" => {
                let comando = parametros.and_then(|p| texto(p, "command"))?;
                comando_de_busca(comando).then(|| cwd.map(String::from))
            }
            _ => None,
        },
        AgenteHook::Grok => match ferramenta {
            "Grep" | "Glob" => {
                let caminho = CHAVES_CAMINHO_GROK.iter().find_map(|chave| {
                    parametros
                        .and_then(|p| texto(p, chave))
                        .filter(|c| !c.is_empty())
                });
                Some(
                    caminho
                        .map(|c| resolver_relativo(cwd, c))
                        .or_else(|| cwd.map(String::from)),
                )
            }
            "Shell" | "Bash" | "run_terminal_command" => {
                let comando = parametros.and_then(|p| texto(p, "command"))?;
                comando_de_busca(comando).then(|| cwd.map(String::from))
            }
            _ => None,
        },
        // O Codex não tem o hook antes das ferramentas (só início e fim de turno).
        AgenteHook::Codex => None,
        AgenteHook::Antigravity => {
            if !LEITURA_ANTIGRAVITY.contains(&ferramenta) {
                return None;
            }
            let achado = parametros.and_then(Value::as_object).and_then(|args| {
                CHAVES_CAMINHO_ANTIGRAVITY.iter().find_map(|chave| {
                    args.iter()
                        .find(|(nome, valor)| {
                            nome.eq_ignore_ascii_case(chave)
                                && valor.as_str().is_some_and(|v| !v.is_empty())
                        })
                        .and_then(|(_, valor)| valor.as_str())
                })
            });
            Some(
                achado
                    .map(String::from)
                    .or_else(|| entrada.workspaces.first().cloned()),
            )
        }
    }
}

/// AIE-222: pasta-alvo de uma busca em qualquer agente, para decidir se a dica da `code_search` cabe.
pub fn alvo_busca(entrada: &EntradaHook) -> Option<String> {
    alvo_pretool(entrada)?
}

/// Como chamar uma tool do app no Grok Build.
fn como_chamar_grok(tools: &str) -> String {
    format!(
        "pela tool CallMcpTool (server: o identificador do servidor {SERVIDOR_GROK}, como aparece na pasta mcps do projeto; tool_name: {tools})"
    )
}

/// AIE-222: dica da `code_search` para quem vai buscar ou ler arquivos num repositório com grafo.
pub fn dica_code_search(agente: AgenteHook, nome_servidor: Option<&str>) -> String {
    let claude = agente == AgenteHook::Claude;
    let (busca, todas) = match (claude, nome_servidor) {
        (true, Some(n)) => (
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
    let base = format!(
        "Este repositório tem grafo de código. Para implementar ou alterar algo, chame antes {busca} (request: o pedido; terms: nomes e identificadores prováveis, em português e em inglês): devolve os arquivos candidatos a editar, os testes e as referências, sem abrir arquivos. A lista é de candidatos, nunca completa: leia só os trechos indicados e rode code_impact em cada arquivo antes de editá-lo.{carregar} Esta dica aparece uma vez por sessão e repositório e não bloqueia {fim}."
    );
    if agente == AgenteHook::Grok {
        format!(
            "{base} No Grok Build, chame {}.",
            como_chamar_grok("code_search, code_node, code_path ou code_impact via tools_run")
        )
    } else {
        base
    }
}

fn aviso_pretool(entrada: &EntradaHook, ctx: &Contexto) -> Option<String> {
    let alvo = alvo_pretool(entrada)?;
    let sufixo = if entrada.agente == AgenteHook::Antigravity {
        "a busca"
    } else {
        "o comando"
    };
    if !ctx.servico_no_ar {
        return Some(format!(
            "O AI Ecosystem não está respondendo: peça ao usuário para abrir o app e destravar para as tools do cofre voltarem. Este aviso não bloqueia {sufixo}."
        ));
    }
    let dentro = match (alvo.as_deref(), ctx.pasta_cofre.as_ref()) {
        (Some(alvo), Some(pasta)) => dentro_da_pasta(alvo, pasta),
        _ => false,
    };
    Some(match entrada.agente {
        AgenteHook::Claude => match (&ctx.nome_servidor, dentro) {
            (Some(n), true) => format!(
                "Dentro do cofre, prefira as tools do AI Ecosystem: mcp__{n}__search (conteúdo), mcp__{n}__find (nome de arquivo) e mcp__{n}__get_section (leitura de trecho). Se ainda não estiverem carregadas: ToolSearch select:mcp__{n}__search,mcp__{n}__find,mcp__{n}__get_section. Este aviso não bloqueia {sufixo}."
            ),
            (Some(n), false) => format!(
                "Prefira as tools do AI Ecosystem também fora do cofre, passando o caminho absoluto da pasta: mcp__{n}__search (conteúdo), mcp__{n}__find (nome de arquivo) e mcp__{n}__get_section (leitura de trecho). Se ainda não estiverem carregadas: ToolSearch select:mcp__{n}__search,mcp__{n}__find,mcp__{n}__get_section. Este aviso não bloqueia {sufixo}."
            ),
            (None, true) => format!(
                "Dentro do cofre, prefira as tools search, find e get_section do servidor MCP do AI Ecosystem. Este aviso não bloqueia {sufixo}."
            ),
            (None, false) => format!(
                "Prefira as tools search, find e get_section do servidor MCP do AI Ecosystem também fora do cofre, passando o caminho absoluto da pasta. Este aviso não bloqueia {sufixo}."
            ),
        },
        AgenteHook::Antigravity | AgenteHook::Codex => {
            if dentro {
                format!(
                    "Dentro do cofre, prefira as tools search (conteúdo), find (nome de arquivo) e get_section (leitura de trecho) do servidor MCP do AI Ecosystem. Este aviso não bloqueia {sufixo}."
                )
            } else {
                format!(
                    "Prefira as tools search, find e get_section do servidor MCP do AI Ecosystem também fora do cofre, passando o caminho absoluto da pasta. Este aviso não bloqueia {sufixo}."
                )
            }
        }
        AgenteHook::Grok => {
            let chamar = como_chamar_grok("search, find ou get_section");
            if dentro {
                format!(
                    "Dentro do cofre, prefira as tools do AI Ecosystem: search (conteúdo), find (nome de arquivo) e get_section (leitura de trecho), {chamar}. Este aviso não bloqueia {sufixo}."
                )
            } else {
                format!(
                    "Prefira as tools do AI Ecosystem também fora do cofre, passando o caminho absoluto da pasta: search (conteúdo), find (nome de arquivo) e get_section (leitura de trecho), {chamar}. Este aviso não bloqueia {sufixo}."
                )
            }
        }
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

fn falha_e_do_app(entrada: &EntradaHook, ctx: &Contexto) -> bool {
    let Some(ferramenta) = entrada.tool_name.as_deref() else {
        return false;
    };
    match entrada.agente {
        AgenteHook::Claude => {
            let prefixo = match &ctx.nome_servidor {
                Some(n) => format!("mcp__{n}__"),
                None => "mcp__".to_string(),
            };
            ferramenta.starts_with(&prefixo)
        }
        AgenteHook::Grok => {
            if ferramenta == "CallMcpTool" {
                return entrada
                    .tool_input
                    .as_ref()
                    .and_then(|p| texto(p, "server"))
                    .is_some_and(|s| s.to_lowercase().contains(SERVIDOR_GROK));
            }
            if let Some(tool) = ferramenta.strip_prefix("MCP:") {
                let tool = tool.trim();
                return TOOLS_EXPOSTAS_GROK.contains(&tool)
                    || tool.starts_with("kanban_")
                    || tool.starts_with("git_");
            }
            let lower = ferramenta.to_lowercase();
            lower.starts_with(&format!("mcp__{SERVIDOR_GROK}__"))
                || lower.starts_with(&format!("{SERVIDOR_GROK}__"))
        }
        AgenteHook::Antigravity | AgenteHook::Codex => false,
    }
}

fn aviso_falha(entrada: &EntradaHook, ctx: &Contexto) -> Option<String> {
    if !falha_e_do_app(entrada, ctx) {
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
    Some(match entrada.agente {
        AgenteHook::Grok => {
            "A chamada falhou, mas o AI Ecosystem está no ar: leia o erro, corrija os argumentos e chame de novo pelo CallMcpTool."
                .to_string()
        }
        _ => "A chamada falhou, mas o AI Ecosystem está no ar: leia o erro, corrija os argumentos e chame de novo. Se o erro disser que o módulo ainda roda no Obsidian, peça para abrir o Obsidian."
            .to_string(),
    })
}

/// Decide o texto de contexto para o evento (`PreTool` ou `Falha`); `None` = nada a dizer.
pub fn decidir(evento: EventoHook, entrada: &EntradaHook, ctx: &Contexto) -> Option<String> {
    match evento {
        EventoHook::PreTool => aviso_pretool(entrada, ctx),
        EventoHook::Falha => aviso_falha(entrada, ctx),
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

    fn ctx(no_ar: bool, nome: Option<&str>) -> Contexto {
        Contexto {
            pasta_cofre: Some(PathBuf::from("C:\\Cofre")),
            servico_no_ar: no_ar,
            porta: Some(28457),
            nome_servidor: nome.map(String::from),
        }
    }

    fn claude(valor: Value) -> EntradaHook {
        EntradaHook::de_json(AgenteHook::Claude, valor)
    }

    fn ag(valor: Value) -> EntradaHook {
        EntradaHook::de_json(AgenteHook::Antigravity, valor)
    }

    fn grok(valor: Value) -> EntradaHook {
        EntradaHook::de_json(AgenteHook::Grok, valor)
    }

    #[test]
    fn alvo_antigravity_tolerante() {
        let minuscula = ag(
            json!({"toolCall":{"name":"grep_search","args":{"searchpath":"C:\\A"}},"workspacePaths":["C:\\W"]}),
        );
        assert_eq!(alvo_busca(&minuscula).as_deref(), Some("C:\\A"));
        let diretorio =
            ag(json!({"toolCall":{"name":"find_by_name","args":{"SearchDirectory":"C:\\B"}}}));
        assert_eq!(alvo_busca(&diretorio).as_deref(), Some("C:\\B"));
        let sem_chave = ag(
            json!({"toolCall":{"name":"grep_search","args":{"Query":"x"}},"workspacePaths":["C:\\W"]}),
        );
        assert_eq!(alvo_busca(&sem_chave).as_deref(), Some("C:\\W"));
        let nada = ag(json!({"toolCall":{"name":"grep_search","args":{}}}));
        assert_eq!(alvo_busca(&nada), None);
    }

    #[test]
    fn antigravity_pretool_decide_so_leitura() {
        let dentro =
            ag(json!({"toolCall":{"name":"grep_search","args":{"SearchPath":"C:\\Cofre\\N"}}}));
        let fora = ag(json!({"toolCall":{"name":"grep_search","args":{"SearchPath":"C:\\Outro"}}}));
        let busca =
            ag(json!({"toolCall":{"name":"find_by_name","args":{"SearchDirectory":"C:\\Cofre"}}}));
        let comando =
            ag(json!({"toolCall":{"name":"run_command","args":{"CommandLine":"grep x"}}}));
        let ver =
            ag(json!({"toolCall":{"name":"view_file","args":{"AbsolutePath":"C:\\Cofre\\a"}}}));
        let no_ar = ctx(true, None);
        let r = decidir(EventoHook::PreTool, &dentro, &no_ar).unwrap();
        assert!(r.starts_with("Dentro do cofre"));
        let r = decidir(EventoHook::PreTool, &fora, &no_ar).unwrap();
        assert!(r.contains("caminho absoluto"));
        let r = decidir(EventoHook::PreTool, &dentro, &ctx(false, None)).unwrap();
        assert!(r.contains("não está respondendo"));
        let r = decidir(EventoHook::PreTool, &busca, &no_ar).unwrap();
        assert!(r.starts_with("Dentro do cofre"));
        assert_eq!(decidir(EventoHook::PreTool, &comando, &no_ar), None);
        assert_eq!(decidir(EventoHook::PreTool, &ver, &no_ar), None);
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
        let entrada = claude(
            json!({"tool_name":"Grep","cwd":"C:\\Outro","tool_input":{"pattern":"x","path":"C:\\Cofre\\Notas"}}),
        );
        let texto = decidir(
            EventoHook::PreTool,
            &entrada,
            &ctx(true, Some("AI-Ecosystem")),
        )
        .unwrap();
        assert!(texto.contains("mcp__AI-Ecosystem__search"));
        assert!(texto.contains("ToolSearch select:mcp__AI-Ecosystem__search"));
        assert!(texto.starts_with("Dentro do cofre, prefira as tools do AI Ecosystem"));
        assert!(!texto.contains("use Read e Grep direto"));
    }

    #[test]
    fn grep_dentro_do_cofre_sem_nome() {
        let entrada =
            claude(json!({"tool_name":"Grep","cwd":"C:\\Cofre","tool_input":{"pattern":"x"}}));
        let texto = decidir(EventoHook::PreTool, &entrada, &ctx(true, None)).unwrap();
        assert!(texto.starts_with("Dentro do cofre, prefira as tools search, find e get_section"));
        assert!(!texto.contains("use Read e Grep direto"));
    }

    #[test]
    fn grep_fora_do_cofre_avisa_tambem_fora() {
        let entrada = claude(
            json!({"tool_name":"Grep","cwd":"C:\\Cofre","tool_input":{"pattern":"x","path":"C:\\Codigo"}}),
        );
        let com_nome = decidir(
            EventoHook::PreTool,
            &entrada,
            &ctx(true, Some("AI-Ecosystem")),
        )
        .unwrap();
        assert!(com_nome.starts_with("Prefira as tools do AI Ecosystem também fora do cofre"));
        assert!(com_nome.contains("caminho absoluto"));
        assert!(com_nome.contains("mcp__AI-Ecosystem__get_section"));
        let sem_nome = decidir(EventoHook::PreTool, &entrada, &ctx(true, None)).unwrap();
        assert!(sem_nome.starts_with("Prefira as tools search, find e get_section"));
        assert!(sem_nome.contains("também fora do cofre"));
    }

    #[test]
    fn glob_sem_path_usa_cwd() {
        let dentro =
            claude(json!({"tool_name":"Glob","cwd":"C:\\Cofre","tool_input":{"pattern":"*.md"}}));
        let fora =
            claude(json!({"tool_name":"Glob","cwd":"C:\\Codigo","tool_input":{"pattern":"*.md"}}));
        let texto_dentro = decidir(EventoHook::PreTool, &dentro, &ctx(true, None)).unwrap();
        assert!(texto_dentro.starts_with("Dentro do cofre"));
        let texto_fora = decidir(EventoHook::PreTool, &fora, &ctx(true, None)).unwrap();
        assert!(texto_fora.contains("também fora do cofre"));
    }

    #[test]
    fn bash_com_e_sem_busca() {
        let com = claude(
            json!({"tool_name":"Bash","cwd":"C:\\Codigo","tool_input":{"command":"grep -r x ."}}),
        );
        let sem = claude(
            json!({"tool_name":"Bash","cwd":"C:\\Cofre","tool_input":{"command":"git status"}}),
        );
        let ps = claude(
            json!({"tool_name":"PowerShell","cwd":"C:\\Cofre","tool_input":{"command":"Get-ChildItem"}}),
        );
        let texto = decidir(EventoHook::PreTool, &com, &ctx(true, None)).unwrap();
        assert!(texto.contains("também fora do cofre"));
        assert_eq!(decidir(EventoHook::PreTool, &sem, &ctx(true, None)), None);
        let texto_ps = decidir(EventoHook::PreTool, &ps, &ctx(true, None)).unwrap();
        assert!(texto_ps.starts_with("Dentro do cofre"));
    }

    #[test]
    fn outras_tools_ficam_caladas_e_sem_cofre_avisa_como_fora() {
        let leitura = claude(json!({"tool_name":"Read","cwd":"C:\\Cofre","tool_input":{}}));
        assert_eq!(
            decidir(EventoHook::PreTool, &leitura, &ctx(true, None)),
            None
        );
        let grep = claude(json!({"tool_name":"Grep","cwd":"C:\\Cofre","tool_input":{}}));
        let sem_cofre = Contexto {
            servico_no_ar: true,
            ..Contexto::default()
        };
        let texto = decidir(EventoHook::PreTool, &grep, &sem_cofre).unwrap();
        assert!(texto.contains("também fora do cofre"));
        let sem_alvo = claude(json!({"tool_name":"Grep","tool_input":{}}));
        let texto = decidir(EventoHook::PreTool, &sem_alvo, &ctx(true, None)).unwrap();
        assert!(texto.contains("também fora do cofre"));
    }

    #[test]
    fn servico_fora_do_ar_avisa_para_abrir_o_app() {
        let dentro = claude(json!({"tool_name":"Grep","cwd":"C:\\Cofre","tool_input":{}}));
        let fora = claude(json!({"tool_name":"Grep","cwd":"C:\\Codigo","tool_input":{}}));
        for entrada in [dentro, fora] {
            let texto = decidir(
                EventoHook::PreTool,
                &entrada,
                &ctx(false, Some("AI-Ecosystem")),
            )
            .unwrap();
            assert!(texto.contains("não está respondendo"));
        }
    }

    #[test]
    fn falha_com_nome_do_servidor() {
        let propria = claude(json!({"tool_name":"mcp__AI-Ecosystem__search"}));
        let outra = claude(json!({"tool_name":"mcp__Outro__search"}));
        let texto = decidir(
            EventoHook::Falha,
            &propria,
            &ctx(false, Some("AI-Ecosystem")),
        )
        .unwrap();
        assert!(texto.contains("(porta 28457 fechada)"));
        assert_eq!(
            decidir(EventoHook::Falha, &outra, &ctx(false, Some("AI-Ecosystem"))),
            None
        );
        let no_ar = decidir(
            EventoHook::Falha,
            &propria,
            &ctx(true, Some("AI-Ecosystem")),
        )
        .unwrap();
        assert!(no_ar.contains("está no ar"));
    }

    #[test]
    fn falha_sem_nome_do_servidor() {
        let mcp = claude(json!({"tool_name":"mcp__qualquer__tool"}));
        let nativa = claude(json!({"tool_name":"Grep"}));
        assert!(decidir(EventoHook::Falha, &mcp, &ctx(true, None)).is_some());
        assert_eq!(decidir(EventoHook::Falha, &nativa, &ctx(true, None)), None);
        let mut sem_porta = ctx(false, None);
        sem_porta.porta = None;
        let texto = decidir(EventoHook::Falha, &mcp, &sem_porta).unwrap();
        assert!(texto.starts_with("O AI Ecosystem não está respondendo. Peça"));
    }

    #[test]
    fn alvo_de_busca_claude_so_existe_em_busca() {
        let grep = claude(
            json!({"tool_name":"Grep","cwd":"C:\\Repo","tool_input":{"pattern":"x","path":"C:\\Repo\\crates"}}),
        );
        assert_eq!(alvo_busca(&grep).as_deref(), Some("C:\\Repo\\crates"));
        let sem_path =
            claude(json!({"tool_name":"Glob","cwd":"C:\\Repo","tool_input":{"pattern":"*.rs"}}));
        assert_eq!(alvo_busca(&sem_path).as_deref(), Some("C:\\Repo"));
        let shell =
            claude(json!({"tool_name":"Bash","cwd":"C:\\Repo","tool_input":{"command":"rg x"}}));
        assert_eq!(alvo_busca(&shell).as_deref(), Some("C:\\Repo"));
        let ps = claude(
            json!({"tool_name":"PowerShell","cwd":"C:\\Repo","tool_input":{"command":"Get-ChildItem"}}),
        );
        assert_eq!(alvo_busca(&ps).as_deref(), Some("C:\\Repo"));
        let relativo =
            claude(json!({"tool_name":"Grep","cwd":"C:\\Repo","tool_input":{"path":"crates"}}));
        assert_eq!(
            Path::new(&alvo_busca(&relativo).unwrap()),
            Path::new("C:\\Repo").join("crates")
        );
        let git = claude(
            json!({"tool_name":"Bash","cwd":"C:\\Repo","tool_input":{"command":"git status"}}),
        );
        assert_eq!(alvo_busca(&git), None);
        let leitura = claude(json!({"tool_name":"Read","cwd":"C:\\Repo","tool_input":{}}));
        assert_eq!(alvo_busca(&leitura), None);
        let sem_pasta = claude(json!({"tool_name":"Grep","tool_input":{}}));
        assert_eq!(alvo_busca(&sem_pasta), None);
    }

    #[test]
    fn dica_code_search_claude_cita_o_nome_real_e_as_tools_adiadas() {
        let com_nome = dica_code_search(AgenteHook::Claude, Some("AI-Ecosystem"));
        assert!(com_nome.starts_with("Este repositório tem grafo de código"));
        assert!(com_nome.contains("mcp__AI-Ecosystem__code_search (request"));
        assert!(com_nome.contains(
            "ToolSearch select:mcp__AI-Ecosystem__code_search,mcp__AI-Ecosystem__code_node,mcp__AI-Ecosystem__code_path"
        ));
        assert!(com_nome.contains("code_impact"));
        assert!(com_nome.contains("não bloqueia o comando"));
        let sem_nome = dica_code_search(AgenteHook::Claude, None);
        assert!(sem_nome.contains("chame antes code_search (request"));
        assert!(!sem_nome.contains("ToolSearch"));
    }

    #[test]
    fn dica_code_search_antigravity_usa_o_nome_simples() {
        let texto = dica_code_search(AgenteHook::Antigravity, Some("AI-Ecosystem"));
        assert!(texto.contains("chame antes code_search (request"));
        assert!(!texto.contains("mcp__") && !texto.contains("ToolSearch"));
        assert!(texto.contains("não bloqueia a busca"));
    }

    #[test]
    fn grok_pretool_avisa_em_busca_e_cala_no_resto() {
        let grep = grok(
            json!({"tool_name":"Grep","cwd":"C:\\Cofre","tool_input":{"pattern":"x","path":"Notas"},"cursor_version":"3.32.25"}),
        );
        let texto = decidir(EventoHook::PreTool, &grep, &ctx(true, None)).unwrap();
        assert!(texto.starts_with("Dentro do cofre"));
        assert!(texto.contains("CallMcpTool") && !texto.contains("ToolSearch"));
        let glob = grok(
            json!({"tool_name":"Glob","tool_input":{"glob_pattern":"*.rs","target_directory":"C:\\Codigo"},"workspace_roots":["/c:/Cofre"]}),
        );
        assert!(decidir(EventoHook::PreTool, &glob, &ctx(true, None))
            .unwrap()
            .contains("também fora do cofre"));
        let sem_cwd = grok(
            json!({"tool_name":"Grep","tool_input":{"pattern":"x"},"workspace_roots":["/c:/Cofre"]}),
        );
        assert!(decidir(EventoHook::PreTool, &sem_cwd, &ctx(true, None))
            .unwrap()
            .starts_with("Dentro do cofre"));
        let shell = grok(
            json!({"tool_name":"Shell","cwd":"C:\\Cofre","tool_input":{"command":"rg termo"}}),
        );
        assert!(decidir(EventoHook::PreTool, &shell, &ctx(true, None)).is_some());
        let git = grok(
            json!({"tool_name":"Shell","cwd":"C:\\Cofre","tool_input":{"command":"git status"}}),
        );
        assert_eq!(decidir(EventoHook::PreTool, &git, &ctx(true, None)), None);
        let leitura =
            grok(json!({"tool_name":"Read","cwd":"C:\\Cofre","tool_input":{"path":"a.md"}}));
        assert_eq!(
            decidir(EventoHook::PreTool, &leitura, &ctx(true, None)),
            None
        );
        assert!(decidir(EventoHook::PreTool, &grep, &ctx(false, None))
            .unwrap()
            .contains("não está respondendo"));
        assert_eq!(
            alvo_busca(&grep).map(|a| a.replace('\\', "/")),
            Some("C:/Cofre/Notas".to_string())
        );
    }

    #[test]
    fn grok_falha_so_nas_tools_do_app() {
        let chamada = grok(
            json!({"tool_name":"CallMcpTool","tool_input":{"server":"user-ai-ecosystem","tool_name":"search"}}),
        );
        let exposta = grok(json!({"tool_name":"MCP:get_section"}));
        let kanban = grok(json!({"tool_name":"MCP:kanban_get_board"}));
        let alheia = grok(json!({"tool_name":"MCP:list_issues"}));
        let outro_servidor =
            grok(json!({"tool_name":"CallMcpTool","tool_input":{"server":"plugin-gmail-gmail"}}));
        let nativa = grok(json!({"tool_name":"Shell"}));
        for e in [&chamada, &exposta, &kanban] {
            assert!(decidir(EventoHook::Falha, e, &ctx(true, None))
                .unwrap()
                .contains("está no ar"));
        }
        assert!(decidir(EventoHook::Falha, &chamada, &ctx(false, None))
            .unwrap()
            .contains("(porta 28457 fechada)"));
        for e in [&alheia, &outro_servidor, &nativa] {
            assert_eq!(decidir(EventoHook::Falha, e, &ctx(true, None)), None);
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
    fn evento_inicio_nao_emite_dica_de_pretool() {
        let entrada = claude(json!({"tool_name":"Grep","cwd":"C:\\Cofre","tool_input":{}}));
        assert_eq!(
            decidir(EventoHook::Inicio, &entrada, &ctx(true, None)),
            None
        );
    }
}
