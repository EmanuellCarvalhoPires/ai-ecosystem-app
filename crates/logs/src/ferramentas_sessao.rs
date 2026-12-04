//! Chamadas de ferramenta das sessões do Claude Code e do Antigravity (AIE-225).
//!
//! Só leitura: nada aqui grava transcripts, checkpoints nem notas. Ao contrário de `transcript`
//! (que guarda por turno só o nome dos arquivos editados), este módulo devolve cada chamada com o
//! nome da ferramenta, os argumentos completos, o resultado em texto e o momento, na ordem em que
//! aconteceram, juntando a sessão principal e os subagentes. Quem consome decide o que procurar
//! (o relatório de acerto da `code_search` olha as chamadas dela, as leituras e as edições).

use std::collections::{HashMap, HashSet};
use std::fs::{self, File};
use std::io::Read;
use std::path::{Path, PathBuf};
use std::sync::LazyLock;
use std::time::UNIX_EPOCH;

use chrono::{DateTime, Utc};
use regex::Regex;
use serde_json::Value;

use crate::antigravity_sync::homes_antigravity;
use crate::localizador::Localizador;
use crate::sessoes::{validar_id, LIMITE_ARQUIVO};

/// Valor de `agente` das sessões do Claude Code.
pub const AGENTE_CLAUDE: &str = "claude";
/// Valor de `agente` das sessões do Antigravity.
pub const AGENTE_ANTIGRAVITY: &str = "antigravity";

/// Máximo de caracteres do resultado de uma chamada guardado em memória.
const LIMITE_RESULTADO: usize = 200_000;
/// Máximo de bytes lidos de um arquivo de saída gravado à parte pelo Antigravity.
const LIMITE_SAIDA_EXTERNA: u64 = 2 * 1024 * 1024;
/// Bytes lidos do começo do transcript para reconhecer a chamada interna da busca com IA do app.
const PREFIXO_CHAMADA_DO_APP: u64 = 4096;

static RE_SAIDA_EXTERNA: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"file:///(\S+?[/\\]output\.txt)").expect("regex valida"));

/// Uma chamada de ferramenta de uma sessão.
#[derive(Debug, Clone, PartialEq)]
pub struct ChamadaFerramenta {
    /// Posição na sessão inteira (principal e subagentes juntos, por momento).
    pub ordem: usize,
    /// Momento da chamada, quando o transcript tem.
    pub momento: Option<DateTime<Utc>>,
    /// Nome da ferramenta como o agente registrou (`mcp__AI-Ecosystem__code_search`, `Edit`,
    /// `edit_file`, `call_mcp_tool`...).
    pub nome: String,
    /// Argumentos (`input` no Claude Code, `args` no Antigravity).
    pub entrada: Value,
    /// Resultado em texto, quando já voltou e o transcript o guarda.
    pub resultado: Option<String>,
    /// A chamada falhou.
    pub erro: bool,
    /// Id do subagente que fez a chamada (`None` na sessão principal).
    pub subagente: Option<String>,
}

/// Onde está uma sessão no disco.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FonteSessao {
    /// `claude` ou `antigravity`.
    pub agente: &'static str,
    pub id: String,
    /// Transcript da sessão principal.
    pub caminho: PathBuf,
    /// Transcripts dos subagentes (só no Claude Code).
    pub subagentes: Vec<(String, PathBuf)>,
    pub mtime_ms: u64,
}

/// Uma sessão lida: as chamadas de ferramenta em ordem.
#[derive(Debug, Clone, PartialEq)]
pub struct SessaoFerramentas {
    pub agente: &'static str,
    pub id: String,
    /// Pasta de trabalho da sessão (Claude Code).
    pub cwd: Option<String>,
    pub caminho: PathBuf,
    pub chamadas: Vec<ChamadaFerramenta>,
    /// O transcript passou do limite de tamanho e foi pulado.
    pub grande_demais: bool,
}

fn mtime_e_tamanho(caminho: &Path) -> (u64, u64) {
    match fs::metadata(caminho) {
        Ok(meta) => (
            meta.modified()
                .ok()
                .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
                .map_or(0, |d| d.as_millis() as u64),
            meta.len(),
        ),
        Err(_) => (0, 0),
    }
}

fn momento_de(texto: Option<&str>) -> Option<DateTime<Utc>> {
    texto
        .and_then(|t| DateTime::parse_from_rfc3339(t.trim()).ok())
        .map(|d| d.with_timezone(&Utc))
}

fn cortar(mut texto: String) -> String {
    if texto.chars().count() > LIMITE_RESULTADO {
        texto = texto.chars().take(LIMITE_RESULTADO).collect();
    }
    texto
}

// ------------------------------------------------------------------ Claude Code

/// Texto de um `tool_result` do Claude Code: string, lista de blocos de texto ou nada.
fn texto_do_resultado_claude(conteudo: Option<&Value>) -> String {
    match conteudo {
        Some(Value::String(texto)) => texto.clone(),
        Some(Value::Array(blocos)) => blocos
            .iter()
            .filter_map(|b| b.get("text").and_then(Value::as_str))
            .collect::<Vec<_>>()
            .join("\n"),
        _ => String::new(),
    }
}

/// Lê um transcript JSONL do Claude Code e devolve as chamadas de ferramenta (com o resultado
/// ligado pelo `tool_use_id`) e a pasta de trabalho. `subagente` marca de quem são as chamadas.
pub fn ler_chamadas_claude(
    texto: &str,
    subagente: Option<&str>,
) -> (Vec<ChamadaFerramenta>, Option<String>) {
    let sem_bom = texto.strip_prefix('\u{feff}').unwrap_or(texto);
    let mut chamadas: Vec<ChamadaFerramenta> = Vec::new();
    let mut por_id: HashMap<String, usize> = HashMap::new();
    let mut cwd: Option<String> = None;
    let mut ultimo_momento: Option<DateTime<Utc>> = None;

    for linha in sem_bom.lines() {
        let aparada = linha.trim();
        if aparada.is_empty() {
            continue;
        }
        let tem_ferramenta =
            aparada.contains("\"tool_use\"") || aparada.contains("\"tool_result\"");
        if !tem_ferramenta && cwd.is_some() {
            continue;
        }
        let Ok(dados) = serde_json::from_str::<Value>(aparada) else {
            continue;
        };
        if cwd.is_none() {
            cwd = dados
                .get("cwd")
                .and_then(Value::as_str)
                .filter(|c| !c.is_empty())
                .map(str::to_string);
        }
        if !tem_ferramenta {
            continue;
        }
        let momento = momento_de(dados.get("timestamp").and_then(Value::as_str)).or(ultimo_momento);
        if momento.is_some() {
            ultimo_momento = momento;
        }
        let Some(blocos) = dados
            .get("message")
            .and_then(|m| m.get("content"))
            .and_then(Value::as_array)
        else {
            continue;
        };
        for bloco in blocos {
            match bloco.get("type").and_then(Value::as_str) {
                Some("tool_use") => {
                    let id = bloco.get("id").and_then(Value::as_str).unwrap_or_default();
                    let nome = bloco
                        .get("name")
                        .and_then(Value::as_str)
                        .unwrap_or_default();
                    if nome.is_empty() || (!id.is_empty() && por_id.contains_key(id)) {
                        continue;
                    }
                    if !id.is_empty() {
                        por_id.insert(id.to_string(), chamadas.len());
                    }
                    chamadas.push(ChamadaFerramenta {
                        ordem: 0,
                        momento,
                        nome: nome.to_string(),
                        entrada: bloco.get("input").cloned().unwrap_or(Value::Null),
                        resultado: None,
                        erro: false,
                        subagente: subagente.map(str::to_string),
                    });
                }
                Some("tool_result") => {
                    let Some(indice) = bloco
                        .get("tool_use_id")
                        .and_then(Value::as_str)
                        .and_then(|id| por_id.get(id))
                        .copied()
                    else {
                        continue;
                    };
                    let chamada = &mut chamadas[indice];
                    if chamada.resultado.is_none() {
                        chamada.resultado =
                            Some(cortar(texto_do_resultado_claude(bloco.get("content"))));
                        chamada.erro = bloco.get("is_error").and_then(Value::as_bool) == Some(true);
                    }
                }
                _ => {}
            }
        }
    }
    (chamadas, cwd)
}

// ------------------------------------------------------------------ Antigravity

/// Tira do começo do resultado de um passo as linhas `Created At:` e `Completed At:`.
fn sem_cabecalho_de_tempo(conteudo: &str) -> String {
    let mut resto = conteudo;
    loop {
        let aparado = resto.trim_start_matches(['\r', '\n']);
        if aparado.starts_with("Created At:") || aparado.starts_with("Completed At:") {
            resto = aparado.split_once('\n').map_or("", |(_, depois)| depois);
        } else {
            return aparado.to_string();
        }
    }
}

/// Caminho local de um `file:///...output.txt` citado no resultado, só se estiver dentro da
/// pasta `.system_generated` do Antigravity (o arquivo da saída grande de uma ferramenta).
fn saida_externa(resultado: &str) -> Option<PathBuf> {
    let capturado = RE_SAIDA_EXTERNA.captures(resultado)?.get(1)?.as_str();
    let caminho = PathBuf::from(capturado.replace('/', std::path::MAIN_SEPARATOR_STR));
    let valido = caminho
        .components()
        .any(|c| c.as_os_str() == ".system_generated")
        && caminho.file_name().is_some_and(|n| n == "output.txt")
        && !caminho
            .components()
            .any(|c| matches!(c, std::path::Component::ParentDir));
    valido.then_some(caminho)
}

fn ler_saida_externa(caminho: &Path) -> Option<String> {
    let mut bytes = Vec::new();
    File::open(caminho)
        .ok()?
        .take(LIMITE_SAIDA_EXTERNA)
        .read_to_end(&mut bytes)
        .ok()?;
    Some(String::from_utf8_lossy(&bytes).into_owned())
}

/// Lê o `transcript_full.jsonl` do Antigravity: cada `PLANNER_RESPONSE` traz as chamadas
/// (`tool_calls`) e os passos `GENERIC` que vêm depois trazem os resultados, na mesma ordem.
/// `ler_saida(chamada)` diz se, para aquela chamada, vale abrir o arquivo de saída grande que o
/// Antigravity grava à parte (o resultado cortado cita o caminho em `output.txt`).
pub fn ler_chamadas_antigravity(
    texto: &str,
    ler_saida: &dyn Fn(&ChamadaFerramenta) -> bool,
) -> Vec<ChamadaFerramenta> {
    let sem_bom = texto.strip_prefix('\u{feff}').unwrap_or(texto);
    let mut chamadas: Vec<ChamadaFerramenta> = Vec::new();
    let mut pendentes: std::collections::VecDeque<usize> = std::collections::VecDeque::new();

    for linha in sem_bom.lines() {
        let aparada = linha.trim();
        if aparada.is_empty() {
            continue;
        }
        let Ok(passo) = serde_json::from_str::<Value>(aparada) else {
            continue;
        };
        match passo.get("type").and_then(Value::as_str) {
            Some("PLANNER_RESPONSE") => {
                pendentes.clear();
                let momento = momento_de(passo.get("created_at").and_then(Value::as_str));
                let Some(lista) = passo.get("tool_calls").and_then(Value::as_array) else {
                    continue;
                };
                for chamada in lista {
                    let nome = chamada
                        .get("name")
                        .and_then(Value::as_str)
                        .unwrap_or_default();
                    if nome.is_empty() {
                        continue;
                    }
                    pendentes.push_back(chamadas.len());
                    chamadas.push(ChamadaFerramenta {
                        ordem: 0,
                        momento,
                        nome: nome.to_string(),
                        entrada: chamada.get("args").cloned().unwrap_or(Value::Null),
                        resultado: None,
                        erro: false,
                        subagente: None,
                    });
                }
            }
            Some("GENERIC") => {
                let Some(indice) = pendentes.pop_front() else {
                    continue;
                };
                let conteudo = passo
                    .get("content")
                    .and_then(Value::as_str)
                    .map(sem_cabecalho_de_tempo)
                    .unwrap_or_default();
                let chamada = &mut chamadas[indice];
                chamada.erro = passo.get("status").and_then(Value::as_str) == Some("ERROR")
                    || passo.get("error").is_some();
                let mut resultado = conteudo;
                if ler_saida(chamada) {
                    if let Some(caminho) = saida_externa(&resultado) {
                        if let Some(completo) = ler_saida_externa(&caminho) {
                            resultado = sem_cabecalho_de_tempo(&completo);
                        }
                    }
                }
                chamada.resultado = Some(cortar(resultado));
            }
            Some("USER_INPUT") => pendentes.clear(),
            _ => {}
        }
    }
    chamadas
}

// ------------------------------------------------------------------ descoberta e leitura

fn transcript_do_app(caminho: &Path) -> bool {
    let mut bytes = Vec::new();
    File::open(caminho)
        .and_then(|a| a.take(PREFIXO_CHAMADA_DO_APP).read_to_end(&mut bytes))
        .is_ok_and(|_| {
            crate::antigravity_transcript::comeco_de_chamada_do_app(&String::from_utf8_lossy(
                &bytes,
            ))
        })
}

/// Lista as sessões (Claude Code e Antigravity) com transcript modificado depois de `desde_ms`.
/// Não lê o conteúdo. As conversas internas da busca com IA do app ficam de fora.
pub fn listar_fontes(pasta_claude: &Path, homes: &[PathBuf], desde_ms: u64) -> Vec<FonteSessao> {
    let mut fontes: Vec<FonteSessao> = Vec::new();

    let localizador = Localizador::novo(pasta_claude.to_path_buf());
    for info in localizador.listar_transcripts() {
        if validar_id(&info.id).is_err() {
            continue;
        }
        let subagentes: Vec<(String, PathBuf)> = localizador
            .listar_subagentes_arquivos(&info.caminho)
            .into_iter()
            .map(|a| (a.id_agente, a.caminho))
            .collect();
        let mtime_ms = subagentes
            .iter()
            .map(|(_, c)| mtime_e_tamanho(c).0)
            .fold(info.mtime_ms, u64::max);
        if mtime_ms < desde_ms {
            continue;
        }
        fontes.push(FonteSessao {
            agente: AGENTE_CLAUDE,
            id: info.id,
            caminho: info.caminho,
            subagentes,
            mtime_ms,
        });
    }

    for home in homes {
        let Ok(entradas) = fs::read_dir(home.join("brain")) else {
            continue;
        };
        for entrada in entradas.flatten() {
            let Some(id) = entrada.file_name().to_str().map(str::to_string) else {
                continue;
            };
            if validar_id(&id).is_err() {
                continue;
            }
            let caminho = entrada
                .path()
                .join(".system_generated")
                .join("logs")
                .join("transcript_full.jsonl");
            if !caminho.is_file() {
                continue;
            }
            let (mtime_ms, _) = mtime_e_tamanho(&caminho);
            if mtime_ms < desde_ms || transcript_do_app(&caminho) {
                continue;
            }
            fontes.push(FonteSessao {
                agente: AGENTE_ANTIGRAVITY,
                id,
                caminho,
                subagentes: Vec::new(),
                mtime_ms,
            });
        }
    }

    // Um mesmo id em duas homes do Antigravity vale uma vez (a mais nova).
    fontes.sort_by_key(|f| std::cmp::Reverse(f.mtime_ms));
    let mut vistos: HashSet<(&'static str, String)> = HashSet::new();
    fontes.retain(|f| vistos.insert((f.agente, f.id.clone())));
    fontes
}

/// As pastas padrão: `<pasta pessoal>/.claude` (ou a configurada) e as homes do Antigravity.
pub fn pastas_padrao(
    pasta_pessoal: &Path,
    pasta_claude: Option<PathBuf>,
) -> (PathBuf, Vec<PathBuf>) {
    (
        pasta_claude.unwrap_or_else(|| pasta_pessoal.join(".claude")),
        homes_antigravity(pasta_pessoal),
    )
}

fn ler_texto_limitado(caminho: &Path) -> Option<Option<String>> {
    let (_, tamanho) = mtime_e_tamanho(caminho);
    if tamanho > LIMITE_ARQUIVO {
        return Some(None);
    }
    let bytes = fs::read(caminho).ok()?;
    Some(Some(String::from_utf8_lossy(&bytes).into_owned()))
}

/// Lê uma sessão: as chamadas de ferramenta da principal e dos subagentes, por momento.
/// `ler_saida` vale só para o Antigravity (ver [`ler_chamadas_antigravity`]).
pub fn ler_sessao_ferramentas(
    fonte: &FonteSessao,
    ler_saida: &dyn Fn(&ChamadaFerramenta) -> bool,
) -> Option<SessaoFerramentas> {
    let texto = match ler_texto_limitado(&fonte.caminho)? {
        Some(texto) => texto,
        None => {
            return Some(SessaoFerramentas {
                agente: fonte.agente,
                id: fonte.id.clone(),
                cwd: None,
                caminho: fonte.caminho.clone(),
                chamadas: Vec::new(),
                grande_demais: true,
            })
        }
    };
    let (mut chamadas, cwd) = if fonte.agente == AGENTE_ANTIGRAVITY {
        (ler_chamadas_antigravity(&texto, ler_saida), None)
    } else {
        ler_chamadas_claude(&texto, None)
    };
    for (id_agente, caminho) in &fonte.subagentes {
        if let Some(Some(texto)) = ler_texto_limitado(caminho) {
            chamadas.extend(ler_chamadas_claude(&texto, Some(id_agente)).0);
        }
    }
    // Por momento, mantendo a ordem de leitura (principal antes dos subagentes) nos empates.
    chamadas.sort_by_key(|c| c.momento);
    for (ordem, chamada) in chamadas.iter_mut().enumerate() {
        chamada.ordem = ordem;
    }
    Some(SessaoFerramentas {
        agente: fonte.agente,
        id: fonte.id.clone(),
        cwd,
        caminho: fonte.caminho.clone(),
        chamadas,
        grande_demais: false,
    })
}

#[cfg(test)]
mod testes {
    use super::*;
    use serde_json::json;
    use tempfile::TempDir;

    fn linha(v: Value) -> String {
        format!("{v}\n")
    }

    #[test]
    fn claude_liga_resultado_pelo_id_e_guarda_cwd_e_erro() {
        let jsonl = [
            linha(json!({"type":"user","cwd":"C:\\app","timestamp":"2026-12-01T10:00:00Z",
                "message":{"role":"user","content":"oi"}})),
            linha(json!({"type":"assistant","timestamp":"2026-12-01T10:00:05Z","message":{"content":[
                {"type":"tool_use","id":"t1","name":"mcp__X__code_search","input":{"request":"a"}},
                {"type":"tool_use","id":"t2","name":"Edit","input":{"file_path":"C:\\app\\a.rs"}}]}})),
            linha(json!({"type":"user","timestamp":"2026-12-01T10:00:06Z","message":{"content":[
                {"type":"tool_result","tool_use_id":"t1","content":[{"type":"text","text":"Repositório: C:\\app"}]},
                {"type":"tool_result","tool_use_id":"t2","is_error":true,"content":"falhou"}]}})),
            // o mesmo tool_use repetido (retomada da sessão) não duplica
            linha(json!({"type":"assistant","message":{"content":[
                {"type":"tool_use","id":"t1","name":"mcp__X__code_search","input":{}}]}})),
        ]
        .concat();
        let (chamadas, cwd) = ler_chamadas_claude(&jsonl, None);
        assert_eq!(cwd.as_deref(), Some("C:\\app"));
        assert_eq!(chamadas.len(), 2);
        assert_eq!(
            chamadas[0].resultado.as_deref(),
            Some("Repositório: C:\\app")
        );
        assert!(!chamadas[0].erro);
        assert!(chamadas[1].erro);
        assert_eq!(chamadas[1].entrada["file_path"], "C:\\app\\a.rs");
        assert!(chamadas[0].momento.is_some());
    }

    #[test]
    fn antigravity_liga_resultados_na_ordem_e_tira_o_cabecalho_de_tempo() {
        let jsonl = [
            linha(json!({"type":"USER_INPUT","created_at":"2026-12-01T10:00:00Z","content":"x"})),
            linha(json!({"type":"PLANNER_RESPONSE","created_at":"2026-12-01T10:00:01Z","tool_calls":[
                {"name":"call_mcp_tool","args":{"ServerName":"s","ToolName":"code_search","Arguments":{"request":"a"}}},
                {"name":"read_file","args":{"Path":"C:\\app\\a.rs"}}]})),
            linha(json!({"type":"GENERIC","source":"MODEL","status":"DONE",
                "content":"Created At: 1\nCompleted At: 2\nCreated At: 1\nCompleted At: 2\nRepositório: C:\\app"})),
            linha(json!({"type":"GENERIC","source":"MODEL","status":"ERROR","error":"nao","content":"Created At: 1\nCompleted At: 2\nboom"})),
            linha(json!({"type":"SYSTEM_MESSAGE","source":"SYSTEM","content":"ignorado"})),
        ]
        .concat();
        let chamadas = ler_chamadas_antigravity(&jsonl, &|_| false);
        assert_eq!(chamadas.len(), 2);
        assert_eq!(
            chamadas[0].resultado.as_deref(),
            Some("Repositório: C:\\app")
        );
        assert!(!chamadas[0].erro);
        assert_eq!(chamadas[1].resultado.as_deref(), Some("boom"));
        assert!(chamadas[1].erro);
    }

    #[test]
    fn antigravity_segue_a_saida_gravada_a_parte_so_dentro_do_system_generated() {
        let dir = TempDir::new().unwrap();
        let pasta = dir.path().join(".system_generated").join("steps").join("3");
        fs::create_dir_all(&pasta).unwrap();
        let saida = pasta.join("output.txt");
        fs::write(&saida, "Created At: 1\nResultado completo").unwrap();
        let uri = format!("file:///{}", saida.to_string_lossy().replace('\\', "/"));
        let jsonl = [
            linha(json!({"type":"PLANNER_RESPONSE","tool_calls":[{"name":"x","args":{}},{"name":"y","args":{}}]})),
            linha(json!({"type":"GENERIC","content":format!("saved to: {uri}")})),
            // fora de .system_generated: nunca é lido
            linha(json!({"type":"GENERIC","content":"saved to: file:///C:/Windows/Temp/output.txt"})),
        ]
        .concat();
        let chamadas = ler_chamadas_antigravity(&jsonl, &|_| true);
        assert_eq!(chamadas[0].resultado.as_deref(), Some("Resultado completo"));
        assert!(chamadas[1]
            .resultado
            .as_deref()
            .unwrap()
            .contains("C:/Windows/Temp/output.txt"));
        // sem pedir, o texto cortado fica como está
        let sem = ler_chamadas_antigravity(&jsonl, &|_| false);
        assert!(sem[0].resultado.as_deref().unwrap().starts_with("saved to"));
    }

    #[test]
    fn sessao_junta_principal_e_subagente_por_momento() {
        let dir = TempDir::new().unwrap();
        let pasta = dir.path().join("projects").join("p");
        let sub = pasta.join("s1").join("subagents");
        fs::create_dir_all(&sub).unwrap();
        let chamada = |t: &str, nome: &str, hora: &str| {
            linha(
                json!({"type":"assistant","timestamp":hora,"message":{"content":[
                {"type":"tool_use","id":t,"name":nome,"input":{}}]}}),
            )
        };
        fs::write(
            pasta.join("s1.jsonl"),
            [
                chamada("a", "Read", "2026-12-01T10:00:00Z"),
                chamada("c", "Edit", "2026-12-01T10:00:20Z"),
            ]
            .concat(),
        )
        .unwrap();
        fs::write(
            sub.join("agent-x1.jsonl"),
            chamada("b", "Write", "2026-12-01T10:00:10Z"),
        )
        .unwrap();
        let fontes = listar_fontes(dir.path(), &[], 0);
        assert_eq!(fontes.len(), 1);
        assert_eq!(fontes[0].subagentes.len(), 1);
        let sessao = ler_sessao_ferramentas(&fontes[0], &|_| false).unwrap();
        let nomes: Vec<&str> = sessao.chamadas.iter().map(|c| c.nome.as_str()).collect();
        assert_eq!(nomes, ["Read", "Write", "Edit"]);
        assert_eq!(sessao.chamadas[1].subagente.as_deref(), Some("x1"));
        assert_eq!(sessao.chamadas[2].ordem, 2);
    }
}
