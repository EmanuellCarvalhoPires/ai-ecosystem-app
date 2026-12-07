//! Coleta das conversas: lê os logs de sessão do Claude Code, do Antigravity e do Grok Build e
//! grava no banco do
//! relatório um registro por pedido, já mascarado, com o uso de tokens que o agente informou, as
//! tools usadas e a economia estimada das leituras parciais.
//!
//! Só lê os logs dos agentes; nunca grava neles. Os pedidos ficam no banco do relatório mesmo
//! depois que o agente apagar o log antigo.

use std::collections::{BTreeMap, HashMap};
use std::path::{Path, PathBuf};
use std::time::UNIX_EPOCH;

use ai_ecosystem_core::spool::{ler_uso_grok, pasta_uso_grok};
use ai_ecosystem_core::uso::BYTES_POR_TOKEN;
use ai_ecosystem_logs::antigravity::decodificar_passos;
use ai_ecosystem_logs::antigravity_banco::ler_passos;
use ai_ecosystem_logs::antigravity_transcript::extrair_pedido;
use ai_ecosystem_logs::sessoes::{self, FontesSessoes, ResumoSessao};
use ai_ecosystem_logs::transcript::{
    extrair_slash_command, limpar_texto_usuario, nome_base, remover_blocos_sistema,
};
use chrono::{DateTime, Duration, Utc};
use serde_json::Value;

use crate::armazem::{Armazem, Pedido, PedidoComUso, UsoMensagem};
use crate::config::{formatar, ler_momento, pasta_relatorio, ConfigRelatorio};
use crate::mascaramento::mascarar_e_cortar;
use crate::ARQUIVO_BANCO;

/// Tamanho máximo do texto de um pedido no relatório (depois de mascarar).
pub const LIMITE_TEXTO_PEDIDO: usize = 2000;
/// Tamanho máximo do trecho de resposta no relatório (depois de mascarar).
pub const LIMITE_TRECHO_RESPOSTA: usize = 400;
/// Janela máxima de conversas lidas a cada coleta.
pub const JANELA_DIAS: i64 = 90;
/// Máximo de sessões lidas a cada coleta.
const LIMITE_SESSOES: usize = 5000;

/// Extensões de texto aceitas na estimativa de economia (o tamanho em disco é o do texto).
const EXTENSOES_TEXTO: &[&str] = &[
    "md", "txt", "rs", "ts", "tsx", "js", "jsx", "mjs", "cjs", "json", "jsonl", "py", "css",
    "scss", "html", "htm", "yml", "yaml", "toml", "csv", "tsv", "ps1", "sh", "bat", "xml", "sql",
    "java", "kt", "go", "c", "h", "cpp", "hpp", "cs", "ini", "cfg", "log",
];

/// Onde estão os logs dos agentes e o cofre (para medir o tamanho dos arquivos lidos).
#[derive(Debug, Clone)]
pub struct Fontes {
    pub pasta_claude: PathBuf,
    pub homes_antigravity: Vec<PathBuf>,
    pub pasta_cofre: Option<PathBuf>,
    /// Pasta dos projetos do Grok Build (`~/.cursor/projects`); `None` deixa o Grok de fora.
    pub pasta_projetos_grok: Option<PathBuf>,
}

impl Fontes {
    /// Fontes padrão para os três agentes a partir da pasta pessoal (via `core::agentes`).
    pub fn padrao(
        pasta_pessoal: &Path,
        pasta_claude_configurada: Option<PathBuf>,
        pasta_cofre: Option<PathBuf>,
    ) -> Self {
        let sessoes = FontesSessoes::padrao(pasta_pessoal, pasta_claude_configurada);
        Self {
            pasta_claude: sessoes.pasta_claude,
            homes_antigravity: sessoes.homes_antigravity,
            pasta_cofre,
            pasta_projetos_grok: sessoes.pasta_projetos_grok,
        }
    }

    fn para_sessoes(&self) -> FontesSessoes {
        FontesSessoes {
            pasta_claude: self.pasta_claude.clone(),
            homes_antigravity: self.homes_antigravity.clone(),
            pasta_projetos_grok: self.pasta_projetos_grok.clone(),
        }
    }
}

/// Resultado de uma coleta.
#[derive(Debug, Clone, Default, serde::Serialize, PartialEq, Eq)]
pub struct ResumoColeta {
    pub sessoes_lidas: usize,
    pub sessoes_sem_mudanca: usize,
    pub pedidos_gravados: usize,
    pub falhas: usize,
}

/// Um pedido sendo montado a partir das linhas do log.
#[derive(Debug, Clone)]
struct Montagem {
    inicio: DateTime<Utc>,
    fim: DateTime<Utc>,
    texto: String,
    ultima_resposta: String,
    modelo: Option<String>,
    mensagens: Vec<(String, UsoMensagem)>,
    tokens_informados: bool,
    tools_detalhadas: bool,
    tools: BTreeMap<String, i64>,
    tools_total: i64,
    tools_ai_ecosystem: i64,
    tools_erros: i64,
    buscas: i64,
    economia_bytes: i64,
    chamadas_economia: i64,
}

impl Montagem {
    fn nova(inicio: DateTime<Utc>, texto: String, tools_detalhadas: bool) -> Self {
        Self {
            inicio,
            fim: inicio,
            texto,
            ultima_resposta: String::new(),
            modelo: None,
            mensagens: Vec::new(),
            tokens_informados: false,
            tools_detalhadas,
            tools: BTreeMap::new(),
            tools_total: 0,
            tools_ai_ecosystem: 0,
            tools_erros: 0,
            buscas: 0,
            economia_bytes: 0,
            chamadas_economia: 0,
        }
    }

    fn tocar(&mut self, momento: Option<DateTime<Utc>>) {
        if let Some(m) = momento {
            if m > self.fim {
                self.fim = m;
            }
        }
    }

    /// Guarda o uso de uma mensagem; a mesma mensagem repetida em várias linhas vale uma vez só
    /// (fica o último valor visto, que é o final).
    fn guardar_uso(&mut self, id: String, uso: UsoMensagem) {
        self.tokens_informados = true;
        if let Some(existente) = self.mensagens.iter_mut().find(|(i, _)| *i == id) {
            existente.1 = uso;
        } else {
            self.mensagens.push((id, uso));
        }
    }

    fn contar_tool(&mut self, chave: String, ai_ecosystem: bool, busca: bool) {
        *self.tools.entry(chave).or_insert(0) += 1;
        self.tools_total += 1;
        if ai_ecosystem {
            self.tools_ai_ecosystem += 1;
        }
        if busca {
            self.buscas += 1;
        }
    }
}

fn momento_da_linha(linha: &Value, campo: &str) -> Option<DateTime<Utc>> {
    linha
        .get(campo)
        .and_then(Value::as_str)
        .and_then(ler_momento)
}

fn numero(valor: Option<&Value>) -> i64 {
    valor.and_then(Value::as_i64).unwrap_or(0)
}

/// Indica se o nome do servidor MCP é o do AI Ecosystem (o nome da entrada varia por instalação:
/// `AI-Ecosystem`, `ai_ecosystem` ou o nome antigo do plugin, `environment-variables`).
pub fn servidor_ai_ecosystem(servidor: &str) -> bool {
    let normal: String = servidor
        .chars()
        .filter(char::is_ascii_alphanumeric)
        .collect::<String>()
        .to_ascii_lowercase();
    normal.contains("aiecosystem") || normal == "environmentvariables"
}

/// Indica se a tool é de busca (no cofre, em arquivos ou na web).
pub fn tool_de_busca(nome_curto: &str) -> bool {
    matches!(
        nome_curto.to_ascii_lowercase().as_str(),
        "search"
            | "find"
            | "grep"
            | "glob"
            | "grep_search"
            | "find_by_name"
            | "codebase_search"
            | "websearch"
            | "search_web"
            | "tools_find"
    )
}

/// Separa `mcp__<servidor>__<tool>` do Claude Code em servidor e tool.
fn separar_mcp_claude(nome: &str) -> Option<(&str, &str)> {
    nome.strip_prefix("mcp__")?.rsplit_once("__")
}

/// Texto de um `tool_result` do Claude Code (texto puro ou lista de blocos de texto).
fn texto_do_resultado(conteudo: Option<&Value>) -> usize {
    match conteudo {
        Some(Value::String(texto)) => texto.len(),
        Some(Value::Array(blocos)) => blocos
            .iter()
            .filter_map(|b| b.get("text").and_then(Value::as_str))
            .map(str::len)
            .sum(),
        _ => 0,
    }
}

fn resolver_arquivo(arquivo: &str, pasta: Option<&str>, cofre: Option<&Path>) -> Option<PathBuf> {
    let candidato = Path::new(arquivo);
    let caminho = if candidato.is_absolute() {
        candidato.to_path_buf()
    } else if let Some(base) = pasta.map(Path::new).filter(|p| p.is_absolute()) {
        base.join(candidato)
    } else {
        cofre?.join(candidato)
    };
    if caminho.is_file() {
        return Some(caminho);
    }
    let com_md = caminho.with_extension("md");
    (caminho.extension().is_none() && com_md.is_file()).then_some(com_md)
}

fn eh_texto(caminho: &Path) -> bool {
    caminho
        .extension()
        .and_then(|e| e.to_str())
        .map(|e| EXTENSOES_TEXTO.contains(&e.to_ascii_lowercase().as_str()))
        .unwrap_or(false)
}

/// Estimativa de bytes poupados por uma leitura parcial (`get_section`): soma do tamanho dos
/// arquivos de texto pedidos menos o tamanho da resposta. Sem arquivo identificável, arquivo que
/// não é texto, ou pedido de esquema de tool, não dá para estimar (`None`).
pub fn estimar_economia_leitura(
    entrada: &Value,
    bytes_resposta: u64,
    cofre: Option<&Path>,
) -> Option<u64> {
    if entrada.get("tool").is_some() {
        return None;
    }
    let pasta = entrada.get("folder").and_then(Value::as_str);
    let mut arquivos: Vec<&str> = Vec::new();
    if let Some(lote) = entrada.get("batch").and_then(Value::as_array) {
        for item in lote {
            arquivos.push(item.get("file")?.as_str()?);
        }
    } else {
        arquivos.push(entrada.get("file")?.as_str()?);
    }
    if arquivos.is_empty() {
        return None;
    }
    let mut total: u64 = 0;
    for arquivo in arquivos {
        let caminho = resolver_arquivo(arquivo, pasta, cofre)?;
        if !eh_texto(&caminho) {
            return None;
        }
        total += std::fs::metadata(&caminho).ok()?.len();
    }
    Some(total.saturating_sub(bytes_resposta))
}

/// Texto do pedido numa linha `user` do Claude Code; `None` quando a linha não é um pedido da
/// pessoa (resultado de tool, mensagem do sistema, saída de comando).
fn texto_pedido_claude(linha: &Value) -> Option<String> {
    if linha.get("isMeta").and_then(Value::as_bool) == Some(true)
        || linha.get("isCompactSummary").and_then(Value::as_bool) == Some(true)
    {
        return None;
    }
    let conteudo = linha.get("message")?.get("content")?;
    let bruto = match conteudo {
        Value::String(texto) => texto.clone(),
        Value::Array(blocos) => {
            if blocos
                .iter()
                .any(|b| b.get("type").and_then(Value::as_str) == Some("tool_result"))
            {
                return None;
            }
            blocos
                .iter()
                .filter(|b| b.get("type").and_then(Value::as_str) == Some("text"))
                .filter_map(|b| b.get("text").and_then(Value::as_str))
                .collect::<Vec<_>>()
                .join("\n")
        }
        _ => return None,
    };
    if let Some(comando) = extrair_slash_command(&bruto) {
        return Some(comando);
    }
    let limpo = limpar_texto_usuario(&remover_blocos_sistema(&bruto));
    let inicio = limpo.trim_start();
    if limpo.is_empty()
        || inicio.starts_with("<local-command")
        || inicio.starts_with("<task-notification")
        || inicio.starts_with("<bash-")
        || inicio.starts_with("Caveat:")
        || inicio.starts_with("[Request interrupted")
    {
        return None;
    }
    Some(limpo)
}

/// Lê um log JSONL do Claude Code e devolve os pedidos em montagem.
fn ler_claude(texto: &str, cofre: Option<&Path>) -> Vec<Montagem> {
    let mut pedidos: Vec<Montagem> = Vec::new();
    let mut pendentes: HashMap<String, (String, Value)> = HashMap::new();
    for linha_texto in texto.lines() {
        let Ok(linha) = serde_json::from_str::<Value>(linha_texto) else {
            continue;
        };
        let tipo = linha.get("type").and_then(Value::as_str).unwrap_or("");
        let momento = momento_da_linha(&linha, "timestamp");
        match tipo {
            "user" => {
                if let Some(texto_pedido) = texto_pedido_claude(&linha) {
                    pedidos.push(Montagem::nova(
                        momento.unwrap_or_else(Utc::now),
                        texto_pedido,
                        true,
                    ));
                    continue;
                }
                let Some(atual) = pedidos.last_mut() else {
                    continue;
                };
                atual.tocar(momento);
                let blocos = linha
                    .get("message")
                    .and_then(|m| m.get("content"))
                    .and_then(Value::as_array);
                for bloco in blocos.into_iter().flatten() {
                    if bloco.get("type").and_then(Value::as_str) != Some("tool_result") {
                        continue;
                    }
                    if bloco.get("is_error").and_then(Value::as_bool) == Some(true) {
                        atual.tools_erros += 1;
                    }
                    let Some(id) = bloco.get("tool_use_id").and_then(Value::as_str) else {
                        continue;
                    };
                    let Some((nome, entrada)) = pendentes.remove(id) else {
                        continue;
                    };
                    let Some((servidor, curto)) = separar_mcp_claude(&nome) else {
                        continue;
                    };
                    if servidor_ai_ecosystem(servidor) && curto == "get_section" {
                        let bytes = texto_do_resultado(bloco.get("content")) as u64;
                        if let Some(poupado) = estimar_economia_leitura(&entrada, bytes, cofre) {
                            atual.economia_bytes += i64::try_from(poupado).unwrap_or(i64::MAX);
                            atual.chamadas_economia += 1;
                        }
                    }
                }
            }
            "assistant" => {
                if pedidos.is_empty() {
                    pedidos.push(Montagem::nova(
                        momento.unwrap_or_else(Utc::now),
                        String::new(),
                        true,
                    ));
                }
                let Some(atual) = pedidos.last_mut() else {
                    continue;
                };
                atual.tocar(momento);
                let Some(mensagem) = linha.get("message") else {
                    continue;
                };
                if let Some(modelo) = mensagem.get("model").and_then(Value::as_str) {
                    if !modelo.starts_with('<') {
                        atual.modelo = Some(modelo.to_string());
                    }
                }
                if let (Some(id), Some(uso)) = (
                    mensagem.get("id").and_then(Value::as_str),
                    mensagem.get("usage"),
                ) {
                    atual.guardar_uso(
                        id.to_string(),
                        UsoMensagem {
                            entrada: numero(uso.get("input_tokens")),
                            saida: numero(uso.get("output_tokens")),
                            cache_criacao: numero(uso.get("cache_creation_input_tokens")),
                            cache_leitura: numero(uso.get("cache_read_input_tokens")),
                        },
                    );
                }
                let blocos = mensagem.get("content").and_then(Value::as_array);
                for bloco in blocos.into_iter().flatten() {
                    match bloco.get("type").and_then(Value::as_str) {
                        Some("text") => {
                            if let Some(t) = bloco.get("text").and_then(Value::as_str) {
                                if !t.trim().is_empty() {
                                    atual.ultima_resposta = t.to_string();
                                }
                            }
                        }
                        Some("tool_use") => {
                            let nome = bloco
                                .get("name")
                                .and_then(Value::as_str)
                                .unwrap_or("")
                                .to_string();
                            let (ai, curto) = match separar_mcp_claude(&nome) {
                                Some((servidor, curto)) => (servidor_ai_ecosystem(servidor), curto),
                                None => (false, nome.as_str()),
                            };
                            let busca = tool_de_busca(curto);
                            atual.contar_tool(nome.clone(), ai, busca);
                            if let Some(id) = bloco.get("id").and_then(Value::as_str) {
                                let entrada = bloco.get("input").cloned().unwrap_or(Value::Null);
                                pendentes.insert(id.to_string(), (nome, entrada));
                            }
                        }
                        _ => {}
                    }
                }
            }
            _ => {}
        }
    }
    pedidos
}

/// Lê o `transcript_full.jsonl` do Antigravity e devolve os pedidos em montagem.
fn ler_antigravity_jsonl(texto: &str, sessao: &str) -> Vec<Montagem> {
    let mut pedidos: Vec<Montagem> = Vec::new();
    for linha_texto in texto.trim_start_matches('\u{feff}').lines() {
        let Ok(linha) = serde_json::from_str::<Value>(linha_texto) else {
            continue;
        };
        let tipo = linha.get("type").and_then(Value::as_str).unwrap_or("");
        let momento = momento_da_linha(&linha, "created_at");
        if tipo == "USER_INPUT" {
            let bruto = linha.get("content").and_then(Value::as_str).unwrap_or("");
            pedidos.push(Montagem::nova(
                momento.unwrap_or_else(Utc::now),
                extrair_pedido(bruto),
                true,
            ));
            continue;
        }
        if pedidos.is_empty() {
            pedidos.push(Montagem::nova(
                momento.unwrap_or_else(Utc::now),
                String::new(),
                true,
            ));
        }
        let Some(atual) = pedidos.last_mut() else {
            continue;
        };
        atual.tocar(momento);
        if linha.get("status").and_then(Value::as_str) == Some("ERROR") && tipo == "GENERIC" {
            atual.tools_erros += 1;
        }
        if linha.get("input_tokens").is_some() || linha.get("output_tokens").is_some() {
            let passo = linha
                .get("step_index")
                .map(|v| v.to_string())
                .unwrap_or_else(|| atual.mensagens.len().to_string());
            atual.guardar_uso(
                format!("antigravity:{sessao}:{passo}"),
                UsoMensagem {
                    entrada: numero(linha.get("input_tokens")),
                    saida: numero(linha.get("output_tokens")),
                    cache_criacao: 0,
                    cache_leitura: numero(linha.get("cache_read_tokens")),
                },
            );
        }
        if tipo != "PLANNER_RESPONSE" {
            continue;
        }
        if let Some(modelo) = linha.get("model").and_then(Value::as_str) {
            atual.modelo = Some(modelo.to_string());
        }
        if let Some(t) = linha.get("content").and_then(Value::as_str) {
            if !t.trim().is_empty() {
                atual.ultima_resposta = t.to_string();
            }
        }
        for chamada in linha
            .get("tool_calls")
            .and_then(Value::as_array)
            .into_iter()
            .flatten()
        {
            let nome = chamada.get("name").and_then(Value::as_str).unwrap_or("");
            if nome == "call_mcp_tool" {
                let args = chamada.get("args");
                let servidor = args
                    .and_then(|a| a.get("ServerName"))
                    .and_then(Value::as_str)
                    .unwrap_or("");
                let tool = args
                    .and_then(|a| a.get("ToolName"))
                    .and_then(Value::as_str)
                    .unwrap_or("");
                atual.contar_tool(
                    format!("mcp:{servidor}/{tool}"),
                    servidor_ai_ecosystem(servidor),
                    tool_de_busca(tool),
                );
            } else {
                atual.contar_tool(nome.to_string(), false, tool_de_busca(nome));
            }
        }
    }
    pedidos
}

/// Lê o transcript do Grok Build e junta o uso de tokens que o hook guardou no `stop` de cada
/// turno. O transcript não tem data por linha: o turno começa no `<timestamp>` do pedido e termina
/// no `stop` que o hook registrou; o uso vai para o último pedido que começou antes dele.
fn ler_grok(
    texto: &str,
    sessao: &str,
    pasta_dados: &Path,
    reserva: DateTime<Utc>,
) -> Vec<Montagem> {
    let mut pedidos: Vec<Montagem> = Vec::new();
    for linha_texto in texto.trim_start_matches('\u{feff}').lines() {
        let Ok(linha) = serde_json::from_str::<Value>(linha_texto.trim()) else {
            continue;
        };
        let partes: Vec<&Value> = match linha.get("message").and_then(|m| m.get("content")) {
            Some(Value::Array(lista)) => lista.iter().collect(),
            Some(v @ Value::String(_)) => vec![v],
            _ => Vec::new(),
        };
        match linha.get("role").and_then(Value::as_str) {
            Some("user") => {
                let bruto: Vec<String> = partes.iter().filter_map(|p| texto_grok(p)).collect();
                let inicio =
                    ai_ecosystem_logs::grok::ler_carimbo(&bruto.join("\n")).unwrap_or(reserva);
                let pedido = ai_ecosystem_logs::grok::ler_transcript_grok(linha_texto, inicio)
                    .into_iter()
                    .next()
                    .map(|t| t.texto_usuario)
                    .unwrap_or_default();
                if pedido.trim().is_empty() {
                    continue;
                }
                pedidos.push(Montagem::nova(inicio, pedido, true));
            }
            Some("assistant") => {
                let Some(atual) = pedidos.last_mut() else {
                    continue;
                };
                for parte in partes {
                    if let Some(t) = texto_grok(parte) {
                        if !t.trim().is_empty() {
                            atual.ultima_resposta = t;
                        }
                        continue;
                    }
                    if parte.get("type").and_then(Value::as_str) != Some("tool_use") {
                        continue;
                    }
                    let nome = parte.get("name").and_then(Value::as_str).unwrap_or("");
                    if nome == "CallMcpTool" {
                        let input = parte.get("input");
                        let servidor = input
                            .and_then(|a| a.get("server"))
                            .and_then(Value::as_str)
                            .unwrap_or("");
                        let tool = input
                            .and_then(|a| a.get("tool_name").or_else(|| a.get("toolName")))
                            .and_then(Value::as_str)
                            .unwrap_or("");
                        atual.contar_tool(
                            format!("mcp:{servidor}/{tool}"),
                            servidor_ai_ecosystem(servidor),
                            tool_de_busca(tool),
                        );
                    } else if !nome.is_empty() {
                        atual.contar_tool(nome.to_string(), false, tool_de_busca(nome));
                    }
                }
            }
            _ => {}
        }
    }
    for (indice, uso) in ler_uso_grok(pasta_dados, sessao).into_iter().enumerate() {
        let Some(momento) = ler_momento(&uso.momento) else {
            continue;
        };
        let Some(alvo) = pedidos.iter_mut().rev().find(|m| m.inicio <= momento) else {
            continue;
        };
        alvo.tocar(Some(momento));
        if let Some(modelo) = uso.modelo {
            alvo.modelo = Some(modelo);
        }
        alvo.guardar_uso(
            format!("grok:{sessao}:{indice}"),
            UsoMensagem {
                entrada: uso.entrada,
                saida: uso.saida,
                cache_criacao: uso.cache_escrita,
                cache_leitura: uso.cache_leitura,
            },
        );
    }
    pedidos
}

/// Texto de uma parte de mensagem do Grok Build (texto simples ou bloco `text`).
fn texto_grok(parte: &Value) -> Option<String> {
    match parte {
        Value::String(t) => Some(t.clone()),
        _ if parte.get("type").and_then(Value::as_str) == Some("text") => parte
            .get("text")
            .and_then(Value::as_str)
            .map(str::to_string),
        _ => None,
    }
}

/// Lê o `.db` do Antigravity (sem `transcript_full.jsonl`): só texto e horário; o banco não traz
/// tokens nem a lista de tools num formato que o app saiba ler.
fn ler_antigravity_db(caminho: &Path) -> Result<Vec<Montagem>, String> {
    let passos = ler_passos(caminho).map_err(|e| e.to_string())?;
    Ok(decodificar_passos(&passos)
        .into_iter()
        .map(|turno| {
            let mut m = Montagem::nova(turno.inicio, turno.texto_usuario, false);
            if let Some(ultima) = turno.textos_assistente.last() {
                m.ultima_resposta = ultima.clone();
            }
            m
        })
        .collect())
}

fn carimbo(caminho: &Path) -> (u64, u64) {
    std::fs::metadata(caminho)
        .map(|m| {
            let mtime = m
                .modified()
                .ok()
                .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
                .map(|d| d.as_millis() as u64)
                .unwrap_or(0);
            (mtime, m.len())
        })
        .unwrap_or((0, 0))
}

/// Transforma as montagens de uma sessão em pedidos do relatório, deixando de fora o que caiu
/// antes do início da coleta ou num período desligado.
fn finalizar(
    montagens: Vec<Montagem>,
    sessao: &ResumoSessao,
    config: &ConfigRelatorio,
) -> Vec<PedidoComUso> {
    let subagente = sessao.tipo_filha.as_deref() == Some("subagente");
    let projeto = sessao
        .cwd
        .as_deref()
        .map(nome_base)
        .filter(|n| !n.is_empty())
        .map(|n| mascarar_e_cortar(&n, 120));
    montagens
        .into_iter()
        .enumerate()
        .filter(|(_, m)| config.momento_coletavel(&m.inicio))
        .map(|(indice, m)| {
            let economia = (m.chamadas_economia > 0).then_some(m.economia_bytes);
            let pedido = Pedido {
                agente: sessao.agente.clone(),
                sessao: sessao.id.clone(),
                indice: indice as i64,
                tipo: if subagente { "subagente" } else { "pedido" }.to_string(),
                sessao_pai: sessao.pai_id.clone(),
                projeto: projeto.clone(),
                inicio: formatar(&m.inicio),
                fim: formatar(&m.fim),
                duracao_s: (m.fim - m.inicio).num_seconds().max(0),
                modelo: m.modelo.clone(),
                texto_pedido: (!subagente && !m.texto.trim().is_empty())
                    .then(|| mascarar_e_cortar(&m.texto, LIMITE_TEXTO_PEDIDO)),
                trecho_resposta: (!subagente && !m.ultima_resposta.trim().is_empty())
                    .then(|| mascarar_e_cortar(&m.ultima_resposta, LIMITE_TRECHO_RESPOSTA)),
                tokens_informados: m.tokens_informados,
                tools_detalhadas: m.tools_detalhadas,
                tools_total: m.tools_detalhadas.then_some(m.tools_total),
                tools_ai_ecosystem: m.tools_detalhadas.then_some(m.tools_ai_ecosystem),
                tools_erros: m.tools_detalhadas.then_some(m.tools_erros),
                buscas: m.tools_detalhadas.then_some(m.buscas),
                tools_nomes: m.tools.clone(),
                economia_bytes_estimada: economia,
                economia_tokens_estimada: economia
                    .map(|b| (b as u64).div_ceil(BYTES_POR_TOKEN) as i64),
                chamadas_com_economia: m.chamadas_economia,
                ..Default::default()
            };
            (pedido, m.mensagens)
        })
        .collect()
}

/// Lê uma sessão e devolve os pedidos dela.
fn ler_sessao(
    sessao: &ResumoSessao,
    caminho: &Path,
    fontes: &Fontes,
    config: &ConfigRelatorio,
    pasta_dados: &Path,
) -> Result<Vec<PedidoComUso>, String> {
    let ehdb = caminho
        .extension()
        .and_then(|e| e.to_str())
        .is_some_and(|e| e.eq_ignore_ascii_case("db"));
    let montagens = if ehdb {
        ler_antigravity_db(caminho)?
    } else {
        let (_, tamanho) = carimbo(caminho);
        if tamanho > sessoes::LIMITE_ARQUIVO {
            return Err("Log de sessão grande demais.".to_string());
        }
        let bytes = std::fs::read(caminho).map_err(|e| e.to_string())?;
        let texto = String::from_utf8_lossy(&bytes);
        if sessao.agente == "antigravity" {
            ler_antigravity_jsonl(&texto, &sessao.id)
        } else if sessao.agente == sessoes::AGENTE_GROK {
            let reserva = i64::try_from(sessao.mtime_ms)
                .ok()
                .and_then(DateTime::<Utc>::from_timestamp_millis)
                .unwrap_or_else(Utc::now);
            ler_grok(&texto, &sessao.id, pasta_dados, reserva)
        } else {
            ler_claude(&texto, fontes.pasta_cofre.as_deref())
        }
    };
    Ok(finalizar(montagens, sessao, config))
}

/// Coleta as conversas novas ou alteradas desde a última vez. Com a coleta desligada, não lê nada.
pub fn coletar(
    pasta_dados: &Path,
    fontes: &Fontes,
    config: &ConfigRelatorio,
    agora: DateTime<Utc>,
) -> Result<ResumoColeta, String> {
    let mut resumo = ResumoColeta::default();
    if !config.coleta_ligada {
        return Ok(resumo);
    }
    let Some(desde) = config.coleta_desde.as_deref().and_then(ler_momento) else {
        return Ok(resumo);
    };
    let limite = agora - Duration::days(JANELA_DIAS);
    let desde = desde.max(limite);
    let desde_ms = u64::try_from(desde.timestamp_millis()).unwrap_or(0);
    let fontes_sessoes = fontes.para_sessoes();
    let mut lista = sessoes::listar_sessoes(&fontes_sessoes, desde_ms, LIMITE_SESSOES);
    // As sessões principais primeiro: elas ficam donas das mensagens que os forks repetem.
    lista.sort_by_key(|s| (s.pai_id.is_some(), s.mtime_ms));

    let mut armazem = Armazem::abrir(&pasta_relatorio(pasta_dados).join(ARQUIVO_BANCO))?;
    for sessao in &lista {
        let Ok(caminho) = sessoes::caminho_sessao(&fontes_sessoes, &sessao.agente, &sessao.id)
        else {
            continue;
        };
        let caminho = PathBuf::from(caminho);
        let (mut mtime, mut tamanho) = carimbo(&caminho);
        if sessao.agente == sessoes::AGENTE_GROK {
            // O uso de tokens chega depois do transcript: a mudança nele também conta.
            let (mtime_uso, tamanho_uso) =
                carimbo(&pasta_uso_grok(pasta_dados).join(format!("{}.jsonl", sessao.id)));
            mtime = mtime.max(mtime_uso);
            tamanho += tamanho_uso;
        }
        let chave = caminho.display().to_string();
        if armazem.arquivo_igual(&chave, mtime, tamanho)? {
            resumo.sessoes_sem_mudanca += 1;
            continue;
        }
        match ler_sessao(sessao, &caminho, fontes, config, pasta_dados) {
            Ok(pedidos) => {
                resumo.pedidos_gravados += armazem.substituir_sessao(
                    &sessao.agente,
                    &sessao.id,
                    pedidos,
                    Some((&chave, mtime, tamanho)),
                )?;
                resumo.sessoes_lidas += 1;
            }
            Err(_) => resumo.falhas += 1,
        }
    }
    Ok(resumo)
}

#[cfg(test)]
mod testes {
    use super::*;
    use serde_json::json;

    fn linha(valor: Value) -> String {
        format!("{}\n", valor)
    }

    /// Transcript falso do Claude Code: um pedido, a mesma mensagem repetida em duas linhas (como o
    /// agente grava por bloco de conteúdo), um `get_section` e um erro de tool.
    fn transcript_claude(arquivo: &str) -> String {
        let mut t = String::new();
        t += &linha(json!({"type":"user","timestamp":"2026-11-20T10:00:00Z",
            "message":{"role":"user","content":"Resuma a nota de teste, token=abc123segredo"}}));
        t += &linha(
            json!({"type":"assistant","timestamp":"2026-11-20T10:00:05Z",
            "message":{"id":"msg_1","model":"modelo-x","usage":{"input_tokens":100,"output_tokens":5,"cache_creation_input_tokens":10,"cache_read_input_tokens":1000},
            "content":[{"type":"tool_use","id":"tu_1","name":"mcp__AI-Ecosystem__get_section","input":{"file":arquivo,"section":"Parte"}}]}}),
        );
        t += &linha(
            json!({"type":"assistant","timestamp":"2026-11-20T10:00:05Z",
            "message":{"id":"msg_1","model":"modelo-x","usage":{"input_tokens":100,"output_tokens":20,"cache_creation_input_tokens":10,"cache_read_input_tokens":1000},
            "content":[{"type":"tool_use","id":"tu_2","name":"Grep","input":{"pattern":"x"}}]}}),
        );
        t += &linha(json!({"type":"user","timestamp":"2026-11-20T10:00:06Z",
            "message":{"role":"user","content":[{"type":"tool_result","tool_use_id":"tu_1","content":"0123456789"}]}}));
        t += &linha(json!({"type":"user","timestamp":"2026-11-20T10:00:07Z",
            "message":{"role":"user","content":[{"type":"tool_result","tool_use_id":"tu_2","is_error":true,"content":"falhou"}]}}));
        t += &linha(
            json!({"type":"assistant","timestamp":"2026-11-20T10:00:30Z",
            "message":{"id":"msg_2","model":"modelo-x","usage":{"input_tokens":50,"output_tokens":7},
            "content":[{"type":"text","text":"Pronto, veja https://exemplo.com/x"}]}}),
        );
        t
    }

    #[test]
    fn claude_conta_tokens_uma_vez_por_mensagem_e_estima_economia() {
        let pasta = tempfile::tempdir().unwrap();
        let nota = pasta.path().join("nota.md");
        std::fs::write(&nota, "x".repeat(4010)).unwrap();
        let montagens = ler_claude(&transcript_claude("nota.md"), Some(pasta.path()));
        assert_eq!(montagens.len(), 1);
        let m = &montagens[0];
        assert_eq!(m.mensagens.len(), 2);
        let msg1 = &m.mensagens[0].1;
        assert_eq!(msg1.saida, 20, "fica o último valor da mensagem repetida");
        assert_eq!(m.tools_total, 2);
        assert_eq!(m.tools_ai_ecosystem, 1);
        assert_eq!(m.buscas, 1);
        assert_eq!(m.tools_erros, 1);
        assert_eq!(m.chamadas_economia, 1);
        assert_eq!(m.economia_bytes, 4000);
        assert_eq!((m.fim - m.inicio).num_seconds(), 30);
        assert_eq!(m.modelo.as_deref(), Some("modelo-x"));
    }

    #[test]
    fn economia_sem_arquivo_identificavel_fica_vazia() {
        let pasta = tempfile::tempdir().unwrap();
        let montagens = ler_claude(&transcript_claude("nao-existe.md"), Some(pasta.path()));
        assert_eq!(montagens[0].chamadas_economia, 0);
        let sessao = ResumoSessao {
            agente: "claude".to_string(),
            id: "s1".to_string(),
            titulo: String::new(),
            cwd: Some(r"C:\Users\pessoa\Projetos\meu-projeto".to_string()),
            mtime_ms: 0,
            tamanho: 0,
            oculta: false,
            pai_id: None,
            tipo_filha: None,
        };
        let mut config = ConfigRelatorio::default();
        config.garantir_inicio(&ler_momento("2026-11-01T00:00:00Z").unwrap());
        let pedidos = finalizar(montagens, &sessao, &config);
        assert_eq!(pedidos.len(), 1);
        let p = &pedidos[0].0;
        assert_eq!(p.economia_tokens_estimada, None);
        assert_eq!(p.projeto.as_deref(), Some("meu-projeto"));
        let texto = p.texto_pedido.as_deref().unwrap();
        assert!(!texto.contains("abc123segredo"), "{texto}");
        let resposta = p.trecho_resposta.as_deref().unwrap();
        assert!(!resposta.contains("exemplo.com"), "{resposta}");
    }

    #[test]
    fn pedido_antes_do_inicio_da_coleta_fica_fora() {
        let montagens = ler_claude(&transcript_claude("x.md"), None);
        let sessao = ResumoSessao {
            agente: "claude".to_string(),
            id: "s1".to_string(),
            titulo: String::new(),
            cwd: None,
            mtime_ms: 0,
            tamanho: 0,
            oculta: false,
            pai_id: None,
            tipo_filha: None,
        };
        let mut config = ConfigRelatorio::default();
        config.garantir_inicio(&ler_momento("2026-11-25T00:00:00Z").unwrap());
        assert!(finalizar(montagens, &sessao, &config).is_empty());
    }

    #[test]
    fn antigravity_le_tokens_tools_e_erros() {
        let mut t = String::new();
        t += &linha(
            json!({"type":"USER_INPUT","created_at":"2026-11-20T10:00:00Z","content":"<USER_REQUEST>Liste as notas</USER_REQUEST>"}),
        );
        t += &linha(
            json!({"type":"PLANNER_RESPONSE","created_at":"2026-11-20T10:00:02Z","step_index":1,"model":"modelo-g",
            "input_tokens":300,"output_tokens":30,"cache_read_tokens":200,"content":null,
            "tool_calls":[{"name":"call_mcp_tool","args":{"ServerName":"environment-variables","ToolName":"search","Arguments":{}}},{"name":"read_file","args":{}}]}),
        );
        t += &linha(
            json!({"type":"GENERIC","created_at":"2026-11-20T10:00:03Z","status":"ERROR","content":"x"}),
        );
        t += &linha(
            json!({"type":"PLANNER_RESPONSE","created_at":"2026-11-20T10:00:09Z","step_index":2,
            "input_tokens":310,"output_tokens":12,"cache_read_tokens":0,"content":"Feito."}),
        );
        let montagens = ler_antigravity_jsonl(&t, "sessao-g");
        assert_eq!(montagens.len(), 1);
        let m = &montagens[0];
        assert_eq!(m.texto, "Liste as notas");
        assert_eq!(m.mensagens.len(), 2);
        assert_eq!(m.tools_total, 2);
        assert_eq!(m.tools_ai_ecosystem, 1);
        assert_eq!(m.buscas, 1);
        assert_eq!(m.tools_erros, 1);
        assert_eq!(m.ultima_resposta, "Feito.");
    }

    #[test]
    fn servidores_do_ai_ecosystem() {
        assert!(servidor_ai_ecosystem("AI-Ecosystem"));
        assert!(servidor_ai_ecosystem("ai_ecosystem"));
        assert!(servidor_ai_ecosystem("environment-variables"));
        assert!(!servidor_ai_ecosystem("atlassian-mcp-server"));
    }

    #[test]
    fn grok_le_pedidos_tools_e_junta_o_uso_do_stop() {
        let dados = tempfile::tempdir().unwrap();
        let mut t = String::new();
        t += &linha(json!({"role":"user","message":{"content":[{"type":"text",
            "text":"<timestamp>Wednesday, Dec 2, 2026, 3:21 PM (UTC-3)</timestamp>\n<user_query>\nResuma a nota\n</user_query>"}]}}));
        t += &linha(json!({"role":"assistant","message":{"content":[
            {"type":"tool_use","name":"CallMcpTool","input":{"server":"user-ai-ecosystem","tool_name":"search","tool_args":{}}},
            {"type":"tool_use","name":"Read","input":{"path":"x.md"}},
            {"type":"text","text":"Feito."}]}}));
        t += &linha(json!({"type":"turn_ended","status":"success"}));
        let stop = json!({"conversation_id":"c-1","input_tokens":100,"output_tokens":7,
            "cache_read_tokens":900,"cache_write_tokens":3,"model":"grok-x"});
        assert!(ai_ecosystem_core::spool::registrar_uso_grok(dados.path(), &stop).unwrap());
        let reserva = Utc::now();
        let pedidos = ler_grok(&t, "c-1", dados.path(), reserva);
        assert_eq!(pedidos.len(), 1);
        let p = &pedidos[0];
        assert_eq!(p.texto, "Resuma a nota");
        assert_eq!(p.ultima_resposta, "Feito.");
        assert_eq!(p.tools_total, 2);
        assert_eq!(p.tools_ai_ecosystem, 1);
        assert_eq!(p.buscas, 1);
        assert!(p.tokens_informados);
        assert_eq!(p.modelo.as_deref(), Some("grok-x"));
        assert_eq!(p.mensagens.len(), 1);
        assert_eq!(p.mensagens[0].1.cache_leitura, 900);
        assert_eq!(p.mensagens[0].1.cache_criacao, 3);
    }
}
