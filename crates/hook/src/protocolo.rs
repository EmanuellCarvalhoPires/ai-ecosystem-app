//! Adapter de protocolo de entrada (stdin) e saída (stdout) dos hooks por agente.
//!
//! Normaliza o payload JSON específico de Claude Code, Antigravity, Grok Build e Codex em
//! [`EntradaHook`]
//! e serializa [`DecisaoHook`] no envelope JSON exato que cada agente espera.

use std::path::Path;

use serde_json::{json, Value};

/// Agente que disparou o processo do hook.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AgenteHook {
    Claude,
    Antigravity,
    Grok,
    /// OpenAI Codex (`~/.codex/hooks.json`; eventos `SessionStart` e `Stop`, ADR 0033).
    Codex,
}

impl AgenteHook {
    /// Identifica o agente pelo primeiro argumento da linha de comando.
    pub fn de_arg(arg: &str) -> Option<Self> {
        match arg {
            "claude" => Some(Self::Claude),
            "antigravity" => Some(Self::Antigravity),
            "grok" => Some(Self::Grok),
            "codex" => Some(Self::Codex),
            _ => None,
        }
    }

    /// Identificador do agente usado no inbox do chat lateral.
    pub fn id_chat_lateral(self) -> &'static str {
        match self {
            Self::Claude => "claude",
            Self::Antigravity => "antigravity",
            Self::Grok => "grok",
            Self::Codex => "codex",
        }
    }
}

/// Evento do hook recebido na linha de comando.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EventoHook {
    Inicio,
    Configuracao,
    PreTool,
    Falha,
    Invocacao,
    Log,
}

impl EventoHook {
    /// Converte o par `(agente, subcomando)` em evento válido, quando suportado pelo agente.
    pub fn de_arg(agente: AgenteHook, evento: &str) -> Option<Self> {
        match (agente, evento) {
            (AgenteHook::Claude, "pretool") => Some(Self::PreTool),
            (AgenteHook::Claude, "falha") => Some(Self::Falha),
            (AgenteHook::Claude, "log") => Some(Self::Log),
            (AgenteHook::Claude, "inicio") => Some(Self::Inicio),
            (AgenteHook::Claude, "configuracao") => Some(Self::Configuracao),
            (AgenteHook::Antigravity, "pretool") => Some(Self::PreTool),
            (AgenteHook::Antigravity, "invocacao") => Some(Self::Invocacao),
            (AgenteHook::Antigravity, "inicio") => Some(Self::Inicio),
            (AgenteHook::Antigravity, "configuracao") => Some(Self::Configuracao),
            // Antigravity: `Stop` (fim do loop de execução), só para o Revisor em segundo plano.
            (AgenteHook::Antigravity, "log") => Some(Self::Log),
            (AgenteHook::Grok, "pretool") => Some(Self::PreTool),
            (AgenteHook::Grok, "falha") => Some(Self::Falha),
            (AgenteHook::Grok, "log") => Some(Self::Log),
            (AgenteHook::Grok, "inicio") => Some(Self::Inicio),
            (AgenteHook::Grok, "configuracao") => Some(Self::Configuracao),
            // Codex: início de sessão (`SessionStart`) e fim de turno (`Stop`).
            (AgenteHook::Codex, "inicio") => Some(Self::Inicio),
            (AgenteHook::Codex, "log") => Some(Self::Log),
            _ => None,
        }
    }

    /// Nome oficial do evento no envelope `hookSpecificOutput` do Claude Code.
    pub fn nome_claude(self) -> Option<&'static str> {
        match self {
            Self::Inicio => Some("SessionStart"),
            Self::Configuracao => Some("UserPromptSubmit"),
            Self::PreTool => Some("PreToolUse"),
            Self::Falha => Some("PostToolUseFailure"),
            Self::Invocacao | Self::Log => None,
        }
    }
}

/// Tira o BOM UTF-8 do começo, se houver.
pub fn trim_bom(bruto: &[u8]) -> &[u8] {
    bruto.strip_prefix(&[0xEF, 0xBB, 0xBF]).unwrap_or(bruto)
}

/// Decodifica sequências `%XX` (UTF-8); sequências inválidas ficam como estão.
pub fn decodificar_percentual(texto: &str) -> String {
    let bytes = texto.as_bytes();
    let mut saida = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'%' && i + 2 < bytes.len() {
            let par = std::str::from_utf8(&bytes[i + 1..i + 3])
                .ok()
                .and_then(|h| u8::from_str_radix(h, 16).ok());
            if let Some(byte) = par {
                saida.push(byte);
                i += 3;
                continue;
            }
        }
        saida.push(bytes[i]);
        i += 1;
    }
    String::from_utf8_lossy(&saida).into_owned()
}

/// Tira a barra inicial de um caminho de URI do Windows (`/c:/Users/...` vira `c:/Users/...`).
pub fn sem_barra_de_uri(caminho: &str) -> &str {
    let b = caminho.as_bytes();
    if b.len() >= 3 && b[0] == b'/' && b[1].is_ascii_alphabetic() && b[2] == b':' {
        &caminho[1..]
    } else {
        caminho
    }
}

/// Forma comparável de um caminho: sem `file:///`, decodificado, sem `\\?\`, sem barra inicial
/// antes da letra de unidade, com `/` no lugar de `\`, sem barra final e em minúsculas.
pub fn normalizar_caminho(caminho: &str) -> String {
    let texto = caminho.trim();
    let sem_prefixo = match texto.get(..8) {
        Some(inicio) if inicio.eq_ignore_ascii_case("file:///") => &texto[8..],
        _ => texto,
    };
    let decodificado = decodificar_percentual(sem_prefixo);
    let sem_verbatim = decodificado
        .strip_prefix("\\\\?\\")
        .unwrap_or(&decodificado);
    let sem_barra = sem_barra_de_uri(sem_verbatim);
    sem_barra
        .replace('\\', "/")
        .trim_end_matches('/')
        .to_lowercase()
}

/// O caminho do workspace é o cofre ou uma subpasta dele?
///
/// Aceita caminho simples e URI (`file:///c%3A/Users/...` ou `/c:/...`); ignora caixa e barra final.
pub fn workspace_e_do_cofre(caminho: &str, pasta_cofre: &Path) -> bool {
    let workspace = normalizar_caminho(caminho);
    let cofre = normalizar_caminho(&pasta_cofre.to_string_lossy());
    if workspace.is_empty() || cofre.is_empty() {
        return false;
    }
    workspace == cofre || workspace.starts_with(&format!("{cofre}/"))
}

fn texto_nao_vazio(valor: &Value, campo: &str) -> Option<String> {
    valor
        .get(campo)
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_string)
}

/// Payload normalizado recebido no stdin do hook.
#[derive(Debug, Clone)]
pub struct EntradaHook {
    pub agente: AgenteHook,
    pub bruto: Value,
    pub hook_event_name: Option<String>,
    pub sessao: Option<String>,
    pub prompt: String,
    pub invocation_num: Option<u64>,
    pub cwd: Option<String>,
    pub workspaces: Vec<String>,
    pub tool_name: Option<String>,
    pub tool_input: Option<Value>,
    pub transcript_path: Option<String>,
    pub cursor_version: Option<String>,
}

impl EntradaHook {
    /// Normaliza um JSON já parseado para o agente dado.
    pub fn de_json(agente: AgenteHook, bruto: Value) -> Self {
        // O Antigravity manda os campos comuns em camelCase (`hookEventName`, `transcriptPath`).
        let hook_event_name = texto_nao_vazio(&bruto, "hook_event_name")
            .or_else(|| texto_nao_vazio(&bruto, "hookEventName"));
        let sessao = texto_nao_vazio(&bruto, "session_id")
            .or_else(|| texto_nao_vazio(&bruto, "conversation_id"))
            .or_else(|| texto_nao_vazio(&bruto, "conversationId"));
        let prompt = match agente {
            AgenteHook::Antigravity => bruto
                .get("lastUserInput")
                .and_then(Value::as_str)
                .unwrap_or("")
                .to_string(),
            AgenteHook::Claude | AgenteHook::Grok | AgenteHook::Codex => bruto
                .get("prompt")
                .and_then(Value::as_str)
                .unwrap_or("")
                .to_string(),
        };
        let invocation_num = bruto.get("invocationNum").and_then(Value::as_u64);
        let cwd_bruto = bruto
            .get("cwd")
            .and_then(Value::as_str)
            .filter(|s| !s.trim().is_empty())
            .map(str::to_string);
        let workspaces = match agente {
            AgenteHook::Antigravity => bruto
                .get("workspacePaths")
                .and_then(Value::as_array)
                .map(|lista| {
                    lista
                        .iter()
                        .filter_map(Value::as_str)
                        .map(str::to_string)
                        .collect()
                })
                .unwrap_or_default(),
            AgenteHook::Grok => {
                let mut pastas: Vec<String> = bruto
                    .get("workspace_roots")
                    .and_then(Value::as_array)
                    .map(|lista| {
                        lista
                            .iter()
                            .filter_map(Value::as_str)
                            .map(str::to_string)
                            .collect()
                    })
                    .unwrap_or_default();
                if let Some(c) = &cwd_bruto {
                    pastas.push(c.clone());
                }
                pastas
            }
            AgenteHook::Claude | AgenteHook::Codex => cwd_bruto.clone().into_iter().collect(),
        };
        let cwd = match agente {
            AgenteHook::Grok => cwd_bruto
                .as_deref()
                .or_else(|| {
                    bruto
                        .get("workspace_roots")
                        .and_then(|w| w.get(0))
                        .and_then(Value::as_str)
                })
                .map(|c| sem_barra_de_uri(c).to_string()),
            AgenteHook::Antigravity => cwd_bruto.or_else(|| workspaces.first().cloned()),
            AgenteHook::Claude | AgenteHook::Codex => cwd_bruto,
        };
        let (tool_name, tool_input) = match agente {
            AgenteHook::Antigravity => {
                let tc = bruto.get("toolCall");
                let nome = tc
                    .and_then(|t| t.get("name"))
                    .and_then(Value::as_str)
                    .map(str::to_string);
                let input = tc.and_then(|t| t.get("args")).cloned();
                (nome, input)
            }
            AgenteHook::Claude | AgenteHook::Grok | AgenteHook::Codex => (
                bruto
                    .get("tool_name")
                    .and_then(Value::as_str)
                    .map(str::to_string),
                bruto.get("tool_input").cloned(),
            ),
        };
        let transcript_path = texto_nao_vazio(&bruto, "transcript_path")
            .or_else(|| texto_nao_vazio(&bruto, "transcriptPath"));
        let cursor_version = texto_nao_vazio(&bruto, "cursor_version");

        Self {
            agente,
            bruto,
            hook_event_name,
            sessao,
            prompt,
            invocation_num,
            cwd,
            workspaces,
            tool_name,
            tool_input,
            transcript_path,
            cursor_version,
        }
    }

    /// Lê e normaliza a entrada a partir de bytes crus (removendo BOM UTF-8, se houver).
    pub fn de_bytes(agente: AgenteHook, bytes: &[u8]) -> Option<Self> {
        let valor = serde_json::from_slice::<Value>(trim_bom(bytes)).ok()?;
        Some(Self::de_json(agente, valor))
    }

    /// Indica se o pedido está dentro do cofre (ou subpasta).
    /// No Claude Code, o `settings.local.json` já fica no cofre; sem `cwd`, assume que está.
    pub fn esta_no_cofre(&self, pasta_cofre: &Path) -> bool {
        if self.agente == AgenteHook::Claude && self.workspaces.is_empty() {
            return true;
        }
        self.workspaces
            .iter()
            .any(|w| workspace_e_do_cofre(w, pasta_cofre))
    }

    /// Primeira chamada de modelo no turno (`invocationNum <= 1` ou ausente).
    pub fn primeira_invocacao(&self) -> bool {
        self.invocation_num.is_none_or(|n| n <= 1)
    }
}

/// Resultado abstrato de uma decisão de hook, independente do agente.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum DecisaoHook {
    /// Nenhuma mensagem nem bloqueio.
    Liberar,
    /// Injeta contexto adicional no modelo (SessionStart, UserPromptSubmit, PostToolUseFailure, PreInvocation).
    InjetarContexto(String),
    /// Bloqueia o pedido mostrando uma mensagem ao usuário (usado apenas na configuração inicial/módulos).
    Bloquear(String),
    /// Dica não bloqueante exibida antes de ferramentas de busca.
    DicaPretool(String),
}

/// Envelope `hookSpecificOutput` do Codex para o evento, ou `{}` quando o evento não aceita
/// contexto adicional. O Codex exige JSON no stdout do `Stop` (texto solto é inválido).
fn contexto_codex(evento: EventoHook, texto: String) -> String {
    match evento.nome_claude() {
        Some(nome @ ("SessionStart" | "UserPromptSubmit")) => json!({
            "hookSpecificOutput": {
                "hookEventName": nome,
                "additionalContext": texto,
            }
        })
        .to_string(),
        _ => "{}".to_string(),
    }
}

/// Serializa uma [`DecisaoHook`] no envelope JSON exato do agente e evento.
/// `None` significa não imprimir nada no stdout. O Codex sempre recebe um JSON válido (no mínimo
/// `{}`), que é o que ele espera dos hooks que terminam com código 0.
pub fn formatar_decisao(
    agente: AgenteHook,
    evento: EventoHook,
    decisao: DecisaoHook,
) -> Option<String> {
    match decisao {
        DecisaoHook::Liberar => match (agente, evento) {
            (
                AgenteHook::Antigravity,
                EventoHook::Inicio
                | EventoHook::Configuracao
                | EventoHook::Invocacao
                | EventoHook::Log,
            ) => Some("{}".to_string()),
            (AgenteHook::Codex, _) => Some("{}".to_string()),
            _ => None,
        },
        DecisaoHook::InjetarContexto(texto) => match agente {
            AgenteHook::Claude => {
                let nome = evento.nome_claude()?;
                Some(
                    json!({
                        "hookSpecificOutput": {
                            "hookEventName": nome,
                            "additionalContext": texto,
                        }
                    })
                    .to_string(),
                )
            }
            AgenteHook::Antigravity => Some(
                json!({
                    "injectSteps": [{ "systemMessage": { "systemMessage": texto } }]
                })
                .to_string(),
            ),
            AgenteHook::Grok => Some(match evento {
                EventoHook::Configuracao => json!({
                    "continue": true,
                    "additional_context": texto,
                })
                .to_string(),
                _ => json!({ "additional_context": texto }).to_string(),
            }),
            AgenteHook::Codex => Some(contexto_codex(evento, texto)),
        },
        DecisaoHook::Bloquear(texto) => Some(match agente {
            AgenteHook::Claude | AgenteHook::Codex => {
                json!({ "decision": "block", "reason": texto }).to_string()
            }
            AgenteHook::Antigravity => json!({
                "injectSteps": [{ "errorMessage": { "userMessage": texto } }],
                "terminationBehavior": "terminate",
            })
            .to_string(),
            AgenteHook::Grok => json!({ "continue": false, "user_message": texto }).to_string(),
        }),
        DecisaoHook::DicaPretool(texto) => Some(match agente {
            AgenteHook::Claude => json!({
                "hookSpecificOutput": {
                    "hookEventName": "PreToolUse",
                    "additionalContext": texto,
                }
            })
            .to_string(),
            AgenteHook::Antigravity => json!({
                "decision": "allow",
                "reason": texto,
            })
            .to_string(),
            AgenteHook::Grok => json!({ "additional_context": texto }).to_string(),
            // O Codex não recebe o hook de dicas antes das buscas; se receber, só a mensagem.
            AgenteHook::Codex => json!({ "systemMessage": texto }).to_string(),
        }),
    }
}

#[cfg(test)]
mod testes {
    use super::*;

    #[test]
    fn normaliza_caminhos_de_uris_windows_e_barras() {
        let cofre = Path::new(r"C:\Users\Pessoa\Documents\Cofre");
        assert!(workspace_e_do_cofre(
            r"C:\Users\Pessoa\Documents\Cofre",
            cofre
        ));
        assert!(workspace_e_do_cofre(
            "c:/users/pessoa/documents/cofre/",
            cofre
        ));
        assert!(workspace_e_do_cofre(
            r"C:\Users\Pessoa\Documents\Cofre\Projetos",
            cofre
        ));
        assert!(workspace_e_do_cofre(
            "file:///c%3A/Users/Pessoa/Documents/Cofre/scripts/",
            cofre
        ));
        assert!(workspace_e_do_cofre(
            "/C:/Users/Pessoa/Documents/Cofre/Projetos",
            cofre
        ));
        assert!(!workspace_e_do_cofre(
            r"C:\Users\Pessoa\Documents\Cofre2",
            cofre
        ));
        assert!(!workspace_e_do_cofre("/c:/Users/Pessoa/Documents", cofre));
    }

    #[test]
    fn entrada_hook_normaliza_os_tres_agentes() {
        let claude = EntradaHook::de_json(
            AgenteHook::Claude,
            json!({
                "session_id": "s1",
                "cwd": r"C:\Repo",
                "prompt": "oi",
                "tool_name": "Grep",
                "tool_input": {"pattern": "x"}
            }),
        );
        assert_eq!(claude.sessao.as_deref(), Some("s1"));
        assert_eq!(claude.prompt, "oi");
        assert_eq!(claude.tool_name.as_deref(), Some("Grep"));
        assert_eq!(claude.tool_input.unwrap()["pattern"], "x");

        let ag = EntradaHook::de_json(
            AgenteHook::Antigravity,
            json!({
                "conversationId": "c1",
                "workspacePaths": [r"C:\Cofre"],
                "lastUserInput": "buscar",
                "invocationNum": 2,
                "toolCall": {"name": "grep_search", "args": {"Query": "x"}}
            }),
        );
        assert_eq!(ag.sessao.as_deref(), Some("c1"));
        assert_eq!(ag.prompt, "buscar");
        assert!(!ag.primeira_invocacao());
        assert_eq!(ag.tool_name.as_deref(), Some("grep_search"));
        assert_eq!(ag.tool_input.unwrap()["Query"], "x");

        let grok = EntradaHook::de_json(
            AgenteHook::Grok,
            json!({
                "conversation_id": "g1",
                "workspace_roots": ["/c:/Cofre"],
                "cursor_version": "3.32.25",
                "prompt": "oi",
                "tool_name": "Shell",
                "tool_input": {"command": "rg x"}
            }),
        );
        assert_eq!(grok.sessao.as_deref(), Some("g1"));
        assert_eq!(grok.cwd.as_deref(), Some("c:/Cofre"));
        assert_eq!(grok.cursor_version.as_deref(), Some("3.32.25"));

        let codex = EntradaHook::de_json(
            AgenteHook::Codex,
            json!({
                "session_id": "019a-codex",
                "cwd": r"C:\Cofre",
                "hook_event_name": "Stop",
                "transcript_path": r"C:\Users\x\.codex\sessions\2026\12\21\rollout-a.jsonl",
                "turn_id": "t1",
                "last_assistant_message": "pronto",
                "model": "gpt-x",
                "permission_mode": "default",
                "stop_hook_active": false
            }),
        );
        assert_eq!(codex.sessao.as_deref(), Some("019a-codex"));
        assert_eq!(codex.cwd.as_deref(), Some(r"C:\Cofre"));
        assert_eq!(codex.workspaces, vec![r"C:\Cofre".to_string()]);
        assert!(codex.transcript_path.is_some());
        assert!(codex.esta_no_cofre(Path::new(r"C:\Cofre")));
        assert!(!codex.esta_no_cofre(Path::new(r"C:\Outro")));
    }

    #[test]
    fn codex_reconhece_so_inicio_e_log_e_sempre_emite_json() {
        let codex = AgenteHook::de_arg("codex").unwrap();
        assert_eq!(codex.id_chat_lateral(), "codex");
        assert_eq!(
            EventoHook::de_arg(codex, "inicio"),
            Some(EventoHook::Inicio)
        );
        assert_eq!(EventoHook::de_arg(codex, "log"), Some(EventoHook::Log));
        assert_eq!(EventoHook::de_arg(codex, "pretool"), None);

        let inicio: Value = serde_json::from_str(
            &formatar_decisao(
                codex,
                EventoHook::Inicio,
                DecisaoHook::InjetarContexto("memoria".into()),
            )
            .unwrap(),
        )
        .unwrap();
        assert_eq!(
            inicio["hookSpecificOutput"]["hookEventName"],
            "SessionStart"
        );
        assert_eq!(inicio["hookSpecificOutput"]["additionalContext"], "memoria");
        for evento in [EventoHook::Inicio, EventoHook::Log] {
            assert_eq!(
                formatar_decisao(codex, evento, DecisaoHook::Liberar).as_deref(),
                Some("{}")
            );
        }
        // O `Stop` não aceita contexto adicional: sai `{}` válido.
        assert_eq!(
            formatar_decisao(
                codex,
                EventoHook::Log,
                DecisaoHook::InjetarContexto("x".into())
            )
            .as_deref(),
            Some("{}")
        );
    }

    #[test]
    fn formata_envelopes_de_decisao_por_agente() {
        let ctx_claude: Value = serde_json::from_str(
            &formatar_decisao(
                AgenteHook::Claude,
                EventoHook::Inicio,
                DecisaoHook::InjetarContexto("ola".into()),
            )
            .unwrap(),
        )
        .unwrap();
        assert_eq!(
            ctx_claude["hookSpecificOutput"]["hookEventName"],
            "SessionStart"
        );
        assert_eq!(ctx_claude["hookSpecificOutput"]["additionalContext"], "ola");

        let pre_ag: Value = serde_json::from_str(
            &formatar_decisao(
                AgenteHook::Antigravity,
                EventoHook::PreTool,
                DecisaoHook::DicaPretool("dica".into()),
            )
            .unwrap(),
        )
        .unwrap();
        assert_eq!(pre_ag["decision"], "allow");
        assert_eq!(pre_ag["reason"], "dica");

        let blk_grok: Value = serde_json::from_str(
            &formatar_decisao(
                AgenteHook::Grok,
                EventoHook::Configuracao,
                DecisaoHook::Bloquear("pare".into()),
            )
            .unwrap(),
        )
        .unwrap();
        assert_eq!(blk_grok["continue"], false);
        assert_eq!(blk_grok["user_message"], "pare");

        assert_eq!(
            formatar_decisao(
                AgenteHook::Antigravity,
                EventoHook::Configuracao,
                DecisaoHook::Liberar
            )
            .as_deref(),
            Some("{}")
        );
        assert_eq!(
            formatar_decisao(
                AgenteHook::Antigravity,
                EventoHook::PreTool,
                DecisaoHook::Liberar
            ),
            None
        );
        assert_eq!(
            formatar_decisao(
                AgenteHook::Claude,
                EventoHook::Configuracao,
                DecisaoHook::Liberar
            ),
            None
        );
    }
}
