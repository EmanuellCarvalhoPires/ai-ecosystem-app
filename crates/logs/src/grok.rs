//! Conversas do Grok Build (janela de agentes, fork do Cursor) no motor de logs.
//!
//! O Grok Build grava cada conversa em
//! `~/.cursor/projects/<pasta do projeto>/agent-transcripts/<id>/<id>.jsonl`, uma linha JSON por
//! mensagem. Formato conferido numa conversa real (versão 3.32.25):
//!
//! - pedido: `{"role":"user","message":{"content":[{"type":"text","text":"<timestamp>...</timestamp>\n<user_query>\n...\n</user_query>"}]}}`;
//! - resposta: `{"role":"assistant","message":{"content":[{"type":"text",...},{"type":"tool_use","name":"Read","input":{...}}]}}`;
//! - fim do turno: `{"type":"turn_ended","status":"success"}`.
//!
//! As linhas não têm id nem data: a data do turno vem do `<timestamp>` do pedido (hora local com o
//! fuso, como `Wednesday, Dec 2, 2026, 3:21 PM (UTC-3)`) e, sem ele, da data do arquivo. O
//! resultado das ferramentas não fica no transcript.

use std::fs;
use std::path::{Path, PathBuf};
use std::sync::LazyLock;

use chrono::{DateTime, FixedOffset, NaiveDate, TimeZone, Utc};
use regex::Regex;
use serde_json::Value;

use crate::antigravity_transcript::eh_chamada_do_app;
use crate::motor::{Motor, OpcoesSync, ResultadoSync, SessaoExterna, StatusSync};
use crate::nota::Agente;
use crate::subnotas::ler_carimbo_arquivo;
use crate::transcript::{limpar_texto_usuario, nome_base, remover_blocos_sistema, Turno};

/// Ferramentas do Grok Build que gravam arquivo.
const FERRAMENTAS_ARQUIVO: &[&str] = &[
    "Write",
    "StrReplace",
    "Edit",
    "MultiEdit",
    "Delete",
    "EditNotebook",
    "ApplyPatch",
];
/// Ferramentas do Grok Build que rodam comando no terminal.
const FERRAMENTAS_COMANDO: &[&str] = &["Shell", "run_terminal_command"];
/// Chaves de caminho no `input` das ferramentas de arquivo.
const CHAVES_ARQUIVO: &[&str] = &["file_path", "path", "target_file", "target_notebook"];

/// Pasta de projeto que o Grok Build usa para janelas sem pasta aberta.
const PASTA_SEM_WORKSPACE: &str = "empty-window";

static RE_CARIMBO: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(
        r"<timestamp>\s*(?:[A-Za-z]+,\s*)?([A-Za-z]{3})[A-Za-z]*\.?\s+(\d{1,2}),\s*(\d{4}),\s*(\d{1,2}):(\d{2})\s*([AaPp][Mm])\s*\(UTC(?:([+-])(\d{1,2})(?::(\d{2}))?)?\)\s*</timestamp>",
    )
    .expect("regex valida")
});
static RE_BLOCO_CARIMBO: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"(?s)<timestamp>.*?</timestamp>").expect("regex valida"));
static RE_PEDIDO: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"(?s)<user_query>(.*?)</user_query>").expect("regex valida"));

/// Pasta dos projetos do Grok Build: `<pasta pessoal>/.cursor/projects`.
pub fn pasta_projetos_grok(pasta_pessoal: &Path) -> PathBuf {
    pasta_pessoal.join(".cursor").join("projects")
}

/// Conversa que o hook do Grok Build mandou sincronizar (evento do spool).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct AlvoGrok {
    pub id: String,
    pub cwd: Option<String>,
    pub transcript: Option<PathBuf>,
}

fn numero_mes(abrev: &str) -> Option<u32> {
    let meses = [
        "jan", "feb", "mar", "apr", "may", "jun", "jul", "aug", "sep", "oct", "nov", "dec",
    ];
    let minusculo = abrev.to_ascii_lowercase();
    meses
        .iter()
        .position(|m| *m == minusculo)
        .and_then(|i| u32::try_from(i + 1).ok())
}

/// Lê o `<timestamp>` do pedido (hora local e fuso) e devolve o instante em UTC.
pub fn ler_carimbo(texto: &str) -> Option<DateTime<Utc>> {
    let c = RE_CARIMBO.captures(texto)?;
    let mes = numero_mes(c.get(1)?.as_str())?;
    let dia: u32 = c.get(2)?.as_str().parse().ok()?;
    let ano: i32 = c.get(3)?.as_str().parse().ok()?;
    let mut hora: u32 = c.get(4)?.as_str().parse().ok()?;
    let minuto: u32 = c.get(5)?.as_str().parse().ok()?;
    let pm = c.get(6)?.as_str().eq_ignore_ascii_case("pm");
    if hora == 12 {
        hora = 0;
    }
    if pm {
        hora += 12;
    }
    let sinal = if c.get(7).map(|m| m.as_str()) == Some("-") {
        -1
    } else {
        1
    };
    let horas_fuso: i32 = c.get(8).map_or(Some(0), |m| m.as_str().parse().ok())?;
    let minutos_fuso: i32 = c.get(9).map_or(Some(0), |m| m.as_str().parse().ok())?;
    let fuso = FixedOffset::east_opt(sinal * (horas_fuso * 3600 + minutos_fuso * 60))?;
    let local = NaiveDate::from_ymd_opt(ano, mes, dia)?.and_hms_opt(hora, minuto, 0)?;
    fuso.from_local_datetime(&local)
        .single()
        .map(|d| d.with_timezone(&Utc))
}

/// Texto do pedido: o que está dentro de `<user_query>` ou, sem ele, o texto sem o carimbo.
fn texto_do_pedido(bruto: &str) -> String {
    let pedido = match RE_PEDIDO.captures(bruto).and_then(|c| c.get(1)) {
        Some(m) => m.as_str().to_string(),
        None => RE_BLOCO_CARIMBO.replace_all(bruto, "").into_owned(),
    };
    limpar_texto_usuario(&remover_blocos_sistema(&pedido))
}

fn registrar_tool(turno: &mut Turno, nome: &str, input: &Value) {
    if FERRAMENTAS_ARQUIVO.contains(&nome) {
        let alvo = CHAVES_ARQUIVO
            .iter()
            .find_map(|k| input.get(*k).and_then(Value::as_str))
            .unwrap_or("");
        let base = nome_base(alvo);
        if !base.is_empty() && !turno.arquivos_modificados.contains(&base) {
            turno.arquivos_modificados.push(base);
        }
    } else if FERRAMENTAS_COMANDO.contains(&nome) {
        let cmd = input
            .get("command")
            .and_then(Value::as_str)
            .map(str::trim)
            .unwrap_or("");
        let curto: String = cmd
            .lines()
            .next()
            .unwrap_or("")
            .trim()
            .chars()
            .take(80)
            .collect();
        if !curto.is_empty() && !turno.comandos.contains(&curto) {
            turno.comandos.push(curto);
        }
    }
}

/// Textos de uma mensagem (`message.content` como lista de partes ou como texto simples).
fn partes(linha: &Value) -> Vec<&Value> {
    match linha.get("message").and_then(|m| m.get("content")) {
        Some(Value::Array(lista)) => lista.iter().collect(),
        Some(v @ Value::String(_)) => vec![v],
        _ => Vec::new(),
    }
}

fn texto_da_parte(parte: &Value) -> Option<&str> {
    match parte {
        Value::String(s) => Some(s),
        Value::Object(_) if parte.get("type").and_then(Value::as_str) == Some("text") => {
            parte.get("text").and_then(Value::as_str)
        }
        _ => None,
    }
}

/// Analisa o transcript do Grok Build. `reserva` é a data usada no turno sem `<timestamp>`.
pub fn ler_transcript_grok(texto: &str, reserva: DateTime<Utc>) -> Vec<Turno> {
    let sem_bom = texto.strip_prefix('\u{feff}').unwrap_or(texto);
    let mut turnos: Vec<Turno> = Vec::new();
    for linha in sem_bom.lines() {
        let aparada = linha.trim();
        if aparada.is_empty() {
            continue;
        }
        let Ok(valor) = serde_json::from_str::<Value>(aparada) else {
            continue;
        };
        if valor.get("type").and_then(Value::as_str) == Some("turn_ended") {
            if let Some(ultimo) = turnos.last_mut() {
                ultimo.completo = true;
            }
            continue;
        }
        match valor.get("role").and_then(Value::as_str) {
            Some("user") => {
                let bruto: Vec<&str> = partes(&valor)
                    .into_iter()
                    .filter_map(texto_da_parte)
                    .collect();
                let bruto = bruto.join("\n");
                let texto_usuario = texto_do_pedido(&bruto);
                if texto_usuario.is_empty() {
                    continue;
                }
                turnos.push(Turno {
                    inicio: ler_carimbo(&bruto).unwrap_or(reserva),
                    texto_usuario,
                    imagens: 0,
                    textos_assistente: Vec::new(),
                    arquivos_modificados: Vec::new(),
                    comandos: Vec::new(),
                    completo: false,
                    id_sessao: None,
                });
            }
            Some("assistant") => {
                let Some(ultimo) = turnos.last_mut() else {
                    continue;
                };
                for parte in partes(&valor) {
                    if let Some(t) = texto_da_parte(parte).map(str::trim) {
                        if !t.is_empty() {
                            ultimo.textos_assistente.push(t.to_string());
                        }
                        continue;
                    }
                    if parte.get("type").and_then(Value::as_str) == Some("tool_use") {
                        let nome = parte.get("name").and_then(Value::as_str).unwrap_or("");
                        let input = parte.get("input").cloned().unwrap_or(Value::Null);
                        registrar_tool(ultimo, nome, &input);
                    }
                }
            }
            _ => {}
        }
    }
    // Um pedido seguido de outro pedido terminou, mesmo sem `turn_ended` (conversa interrompida).
    let total = turnos.len();
    if total > 1 {
        for turno in &mut turnos[..total - 1] {
            turno.completo = true;
        }
    }
    turnos
}

/// Nome da pasta como o Grok Build grava: cada caractere que não é letra ou número vira `-`.
fn codificar_nome(nome: &str) -> String {
    nome.chars()
        .map(|c| if c.is_ascii_alphanumeric() { c } else { '-' })
        .collect()
}

fn procurar_pasta(base: &Path, resto: &str, profundidade: usize) -> Option<PathBuf> {
    if profundidade == 0 {
        return None;
    }
    let mut candidatas: Vec<PathBuf> = fs::read_dir(base)
        .ok()?
        .flatten()
        .map(|e| e.path())
        .filter(|p| p.is_dir())
        .collect();
    candidatas.sort();
    for pasta in candidatas {
        let Some(nome) = pasta.file_name().and_then(|n| n.to_str()) else {
            continue;
        };
        let cod = codificar_nome(nome);
        if cod.is_empty() {
            continue;
        }
        if cod.eq_ignore_ascii_case(resto) {
            return Some(pasta);
        }
        let prefixo = format!("{cod}-");
        if resto.len() > prefixo.len() && resto[..prefixo.len()].eq_ignore_ascii_case(&prefixo) {
            if let Some(achada) = procurar_pasta(&pasta, &resto[prefixo.len()..], profundidade - 1)
            {
                return Some(achada);
            }
        }
    }
    None
}

/// Descobre a pasta do workspace pelo nome da pasta do projeto (`c-Users-Pessoa-Documents-Cofre`).
///
/// O nome perde a diferença entre `-`, espaço e barra, então a busca confere as pastas que existem
/// no disco. Devolve `None` quando nenhuma pasta bate.
pub fn resolver_pasta_projeto(nome: &str) -> Option<PathBuf> {
    if nome.is_empty() || nome == PASTA_SEM_WORKSPACE {
        return None;
    }
    let (raiz, resto) = match nome.split_once('-') {
        Some((letra, resto))
            if letra.len() == 1 && letra.chars().all(|c| c.is_ascii_alphabetic()) =>
        {
            (
                PathBuf::from(format!("{}:\\", letra.to_ascii_uppercase())),
                resto,
            )
        }
        _ => (PathBuf::from("/"), nome),
    };
    if resto.is_empty() || !raiz.is_dir() {
        return None;
    }
    procurar_pasta(&raiz, resto, 16)
}

/// Caminho do workspace vindo do hook (`/c:/Users/...`) na forma do sistema (`C:\Users\...`).
pub fn normalizar_workspace(caminho: &str) -> String {
    let texto = caminho.trim();
    let b = texto.as_bytes();
    if b.len() >= 3 && b[0] == b'/' && b[1].is_ascii_alphabetic() && b[2] == b':' {
        let letra = (b[1] as char).to_ascii_uppercase();
        return format!("{letra}:{}", texto[3..].replace('/', "\\"));
    }
    texto.to_string()
}

fn id_valido(id: &str) -> bool {
    !id.is_empty() && id != "." && id != ".." && !id.contains(['/', '\\'])
}

/// Uma conversa do Grok Build no disco.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ConversaGrok {
    pub id: String,
    pub transcript: PathBuf,
    /// Nome da pasta do projeto (`c-Users-Pessoa-Documents-Cofre`).
    pub pasta_projeto: Option<String>,
}

/// Conversas de todos os projetos: `<projetos>/<projeto>/agent-transcripts/<id>/<id>.jsonl`.
pub fn listar_conversas(pasta_projetos: &Path) -> Vec<ConversaGrok> {
    let mut lista = Vec::new();
    let Ok(projetos) = fs::read_dir(pasta_projetos) else {
        return lista;
    };
    for projeto in projetos.flatten() {
        let caminho_projeto = projeto.path();
        let nome_projeto = caminho_projeto
            .file_name()
            .and_then(|n| n.to_str())
            .unwrap_or("")
            .to_string();
        let Ok(conversas) = fs::read_dir(caminho_projeto.join("agent-transcripts")) else {
            continue;
        };
        for conversa in conversas.flatten() {
            let pasta = conversa.path();
            let Some(id) = pasta.file_name().and_then(|n| n.to_str()) else {
                continue;
            };
            if !id_valido(id) {
                continue;
            }
            let transcript = pasta.join(format!("{id}.jsonl"));
            if transcript.is_file() {
                lista.push(ConversaGrok {
                    id: id.to_string(),
                    transcript,
                    pasta_projeto: Some(nome_projeto.clone()),
                });
            }
        }
    }
    lista.sort_by(|a, b| a.id.cmp(&b.id));
    lista
}

/// Pasta de projeto de um transcript: `<projeto>/agent-transcripts/<id>/<id>.jsonl`.
fn pasta_projeto_do_transcript(transcript: &Path) -> Option<String> {
    transcript
        .parent()?
        .parent()?
        .parent()?
        .file_name()?
        .to_str()
        .map(str::to_string)
}

fn resultado(id: String, status: StatusSync, detalhe: String) -> ResultadoSync {
    ResultadoSync {
        sessao: id,
        status,
        entradas_adicionadas: 0,
        nota: None,
        detalhe: Some(detalhe),
    }
}

fn sincronizar_conversa(
    motor: &Motor,
    conversa: ConversaGrok,
    cwd: Option<String>,
    op: OpcoesSync,
) -> ResultadoSync {
    let id = conversa.id;
    let cwd = cwd.or_else(|| {
        conversa
            .pasta_projeto
            .as_deref()
            .and_then(resolver_pasta_projeto)
            .map(|p| p.display().to_string())
    });
    let Some(cwd) = cwd else {
        return resultado(id, StatusSync::Ignorada, "sem_workspace".to_string());
    };
    let carimbo = match ler_carimbo_arquivo(&conversa.transcript) {
        Ok(c) => c,
        Err(err) => {
            return resultado(
                id,
                StatusSync::Erro,
                format!(
                    "Falha ao ler metadados de {}: {err}",
                    conversa.transcript.display()
                ),
            )
        }
    };
    let bytes = match fs::read(&conversa.transcript) {
        Ok(b) => b,
        Err(err) => {
            return resultado(
                id,
                StatusSync::Erro,
                format!(
                    "Falha ao ler transcript {}: {err}",
                    conversa.transcript.display()
                ),
            )
        }
    };
    let reserva = carimbo
        .mtime
        .map(DateTime::<Utc>::from)
        .unwrap_or_else(Utc::now);
    let turnos = ler_transcript_grok(&String::from_utf8_lossy(&bytes), reserva);
    if turnos.is_empty() {
        return resultado(id, StatusSync::Ignorada, "sem_turnos".to_string());
    }
    if eh_chamada_do_app(&turnos) {
        return resultado(id, StatusSync::Ignorada, "chamada_do_app".to_string());
    }
    let sessao = SessaoExterna {
        agente: Agente::Grok,
        id,
        id_host: None,
        turnos,
        cwd: Some(cwd),
        titulo: None,
        caminho_fonte: conversa.transcript,
        tamanho: carimbo.tamanho,
        mtime_ms: carimbo.mtime_ms,
    };
    motor.sincronizar_externa_com_imagens(sessao, Vec::new(), op)
}

/// Sincroniza as conversas do Grok Build.
///
/// Com `alvo` (evento do hook), sincroniza só aquela conversa, pelo `transcript_path` do hook ou
/// procurando o id nas pastas de projeto, e usa o `cwd` do hook. Sem `alvo`, sincroniza todas.
pub fn sincronizar_grok(
    motor: &Motor,
    pasta_projetos: &Path,
    op: OpcoesSync,
    alvo: Option<&AlvoGrok>,
) -> Vec<ResultadoSync> {
    let Some(alvo) = alvo else {
        return listar_conversas(pasta_projetos)
            .into_iter()
            .map(|c| sincronizar_conversa(motor, c, None, op))
            .collect();
    };
    if !id_valido(&alvo.id) {
        return Vec::new();
    }
    let pelo_hook = alvo
        .transcript
        .as_ref()
        .filter(|t| t.is_file() && t.extension().is_some_and(|e| e == "jsonl"))
        .map(|t| ConversaGrok {
            id: alvo.id.clone(),
            transcript: t.clone(),
            pasta_projeto: pasta_projeto_do_transcript(t),
        });
    let conversa = pelo_hook.or_else(|| {
        listar_conversas(pasta_projetos)
            .into_iter()
            .find(|c| c.id == alvo.id)
    });
    let Some(conversa) = conversa else {
        return vec![resultado(
            alvo.id.clone(),
            StatusSync::Ignorada,
            "transcript_nao_encontrado".to_string(),
        )];
    };
    let cwd = alvo.cwd.as_deref().map(normalizar_workspace);
    vec![sincronizar_conversa(motor, conversa, cwd, op)]
}

#[cfg(test)]
mod testes {
    use super::*;

    /// Amostra de uma conversa real do Grok Build 3.32.25 (textos encurtados).
    const AMOSTRA: &str = concat!(
        r#"{"role":"user","message":{"content":[{"type":"text","text":"<timestamp>Wednesday, Dec 2, 2026, 3:21 PM (UTC-3)</timestamp>\n<user_query>\nOi\n</user_query>"}]}}"#,
        "\n",
        r#"{"role":"assistant","message":{"content":[{"type":"text","text":"Olá! Como posso ajudar?"}]}}"#,
        "\n",
        r#"{"type":"turn_ended","status":"success"}"#,
        "\n",
        r#"{"role":"user","message":{"content":[{"type":"text","text":"<timestamp>Wednesday, Dec 2, 2026, 3:24 PM (UTC-3)</timestamp>\n<user_query>\nListe as tools MCP\n</user_query>"}]}}"#,
        "\n",
        r#"{"role":"assistant","message":{"content":[{"type":"text","text":"Vou verificar."},{"type":"tool_use","name":"GetDynamicTools","input":{}}]}}"#,
        "\n",
        r#"{"role":"assistant","message":{"content":[{"type":"tool_use","name":"Write","input":{"file_path":"c:\\Users\\x\\nota.md","contents":"oi"}},{"type":"tool_use","name":"Shell","input":{"command":"git status\ngit log"}}]}}"#,
        "\n",
        r#"{"role":"assistant","message":{"content":[{"type":"text","text":"Pronto."}]}}"#,
        "\n"
    );

    #[test]
    fn le_turnos_textos_ferramentas_e_datas() {
        let reserva = Utc.with_ymd_and_hms(2020, 1, 1, 0, 0, 0).unwrap();
        let turnos = ler_transcript_grok(AMOSTRA, reserva);
        assert_eq!(turnos.len(), 2);
        assert_eq!(turnos[0].texto_usuario, "Oi");
        assert_eq!(
            turnos[0].inicio,
            Utc.with_ymd_and_hms(2026, 12, 2, 18, 21, 0).unwrap()
        );
        assert!(turnos[0].completo);
        assert_eq!(turnos[0].textos_assistente, vec!["Olá! Como posso ajudar?"]);
        assert_eq!(turnos[1].texto_usuario, "Liste as tools MCP");
        assert_eq!(
            turnos[1].textos_assistente,
            vec!["Vou verificar.", "Pronto."]
        );
        assert_eq!(turnos[1].arquivos_modificados, vec!["nota.md"]);
        assert_eq!(turnos[1].comandos, vec!["git status"]);
        // O segundo turno ainda não tem `turn_ended`.
        assert!(!turnos[1].completo);
    }

    #[test]
    fn carimbo_com_fuso_meia_noite_e_sem_carimbo() {
        assert_eq!(
            ler_carimbo("<timestamp>Monday, Jan 5, 2026, 12:05 AM (UTC+5:30)</timestamp>"),
            Some(Utc.with_ymd_and_hms(2026, 1, 4, 18, 35, 0).unwrap())
        );
        assert_eq!(
            ler_carimbo("<timestamp>Friday, Sep 4, 2026, 12:00 PM (UTC)</timestamp>"),
            Some(Utc.with_ymd_and_hms(2026, 9, 4, 12, 0, 0).unwrap())
        );
        assert_eq!(ler_carimbo("sem data"), None);
        let reserva = Utc.with_ymd_and_hms(2021, 5, 6, 7, 8, 0).unwrap();
        let t = ler_transcript_grok(
            r#"{"role":"user","message":{"content":"pedido simples"}}"#,
            reserva,
        );
        assert_eq!(t[0].inicio, reserva);
        assert_eq!(t[0].texto_usuario, "pedido simples");
    }

    #[test]
    fn ignora_linhas_invalidas_e_resposta_sem_pedido() {
        let reserva = Utc::now();
        let texto = "lixo\n{\"role\":\"assistant\",\"message\":{\"content\":[{\"type\":\"text\",\"text\":\"solto\"}]}}\n";
        assert!(ler_transcript_grok(texto, reserva).is_empty());
    }

    #[test]
    fn normaliza_o_workspace_do_hook() {
        assert_eq!(
            normalizar_workspace("/c:/Users/Pessoa/Documents/Cofre"),
            r"C:\Users\Pessoa\Documents\Cofre"
        );
        assert_eq!(normalizar_workspace("/home/x"), "/home/x");
    }

    #[test]
    fn resolve_a_pasta_do_projeto_pelo_disco() {
        let tmp = tempfile::tempdir().unwrap();
        let alvo = tmp.path().join("Meu Cofre").join("sub-pasta");
        fs::create_dir_all(&alvo).unwrap();
        fs::create_dir_all(tmp.path().join("Meu")).unwrap();
        let resto = "Meu-Cofre-sub-pasta";
        assert_eq!(procurar_pasta(tmp.path(), resto, 8), Some(alvo));
        assert_eq!(procurar_pasta(tmp.path(), "Nao-Existe", 8), None);
        assert_eq!(resolver_pasta_projeto(PASTA_SEM_WORKSPACE), None);
    }

    #[test]
    fn lista_conversas_e_acha_a_pasta_do_projeto() {
        let tmp = tempfile::tempdir().unwrap();
        let conversa = tmp
            .path()
            .join("c-Users-x-Cofre")
            .join("agent-transcripts")
            .join("abc");
        fs::create_dir_all(&conversa).unwrap();
        fs::write(conversa.join("abc.jsonl"), AMOSTRA).unwrap();
        fs::write(conversa.join("outro.jsonl"), AMOSTRA).unwrap();
        let lista = listar_conversas(tmp.path());
        assert_eq!(lista.len(), 1);
        assert_eq!(lista[0].id, "abc");
        assert_eq!(lista[0].pasta_projeto.as_deref(), Some("c-Users-x-Cofre"));
        assert_eq!(
            pasta_projeto_do_transcript(&lista[0].transcript).as_deref(),
            Some("c-Users-x-Cofre")
        );
    }
}
