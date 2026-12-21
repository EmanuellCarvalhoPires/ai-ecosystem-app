//! A tool `session_search`: inferência do modo pelos argumentos, filtros de tempo (ISO ou
//! relativos), consultas no banco FTS5 e os cortes rígidos de tamanho. Zero LLM.
//!
//! Modos:
//! - `discover` (`query`): sessões com trechos que batem, interativas antes das automações e dos
//!   subagentes;
//! - `search_in_session` (`query` + `session_id`): mensagens de uma sessão que batem;
//! - `scroll` (`session_id` + `around_message_id`): janela de mensagens em volta de uma;
//! - `browse` (sem `query` nem `session_id`): sessões recentes.

use std::collections::HashMap;

use chrono::{DateTime, Duration, NaiveDate, NaiveDateTime, TimeZone, Utc};
use rusqlite::types::Value as ValorSql;
use rusqlite::Connection;
use serde_json::{json, Value};

/// Máximo de caracteres de uma mensagem lida (`search_in_session` e `scroll`).
pub const LIMITE_MENSAGEM: usize = 2_000;
/// Máximo de caracteres da saída de uma ferramenta lida (`scroll` e `search_in_session`).
pub const LIMITE_SAIDA_FERRAMENTA: usize = 1_500;
/// Máximo de caracteres da prévia de argumentos (e dos trechos) na descoberta.
pub const LIMITE_PREVIA_ARGUMENTOS: usize = 200;
/// Sessões por resposta, padrão e teto.
pub const LIMITE_SESSOES_PADRAO: usize = 10;
pub const LIMITE_SESSOES_MAXIMO: usize = 50;
/// Trechos por sessão na descoberta.
pub const TRECHOS_POR_SESSAO: usize = 3;
/// Janela padrão e máxima do `scroll` (mensagens antes e depois).
pub const JANELA_PADRAO: usize = 5;
pub const JANELA_MAXIMA: usize = 25;
/// Mensagens por resposta no `search_in_session`.
pub const LIMITE_MENSAGENS_PADRAO: usize = 20;
/// Mensagens candidatas lidas do FTS5 antes de agrupar por sessão.
const CANDIDATOS_DESCOBERTA: usize = 1_000;

/// Modo inferido dos argumentos.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Modo {
    Descoberta,
    BuscaNaSessao,
    Rolagem,
    Navegacao,
}

impl Modo {
    pub fn id(self) -> &'static str {
        match self {
            Modo::Descoberta => "discover",
            Modo::BuscaNaSessao => "search_in_session",
            Modo::Rolagem => "scroll",
            Modo::Navegacao => "browse",
        }
    }
}

/// Pedido interpretado.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Pedido {
    pub query: Option<String>,
    pub sessao: Option<String>,
    pub agente: Option<String>,
    pub em_volta: Option<i64>,
    pub janela: usize,
    pub desde_ms: Option<i64>,
    pub ate_ms: Option<i64>,
    pub projeto: Option<String>,
    pub limite: Option<usize>,
    pub incluir_automacao: bool,
}

fn texto(args: &Value, nome: &str) -> Option<String> {
    args.get(nome)
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_string)
}

fn inteiro(args: &Value, nome: &str) -> Result<Option<i64>, String> {
    match args.get(nome) {
        None | Some(Value::Null) => Ok(None),
        Some(Value::Number(n)) => n
            .as_i64()
            .map(Some)
            .ok_or_else(|| format!("`{nome}` precisa ser um número inteiro")),
        Some(Value::String(s)) if s.trim().is_empty() => Ok(None),
        Some(Value::String(s)) => s
            .trim()
            .parse::<i64>()
            .map(Some)
            .map_err(|_| format!("`{nome}` precisa ser um número inteiro (recebido \"{s}\")")),
        Some(_) => Err(format!("`{nome}` precisa ser um número inteiro")),
    }
}

/// Id do agente a partir do nome ou de um apelido.
pub fn normalizar_agente(texto: &str) -> Option<&'static str> {
    let t = texto.trim().to_ascii_lowercase().replace([' ', '_'], "-");
    match t.as_str() {
        "claude" | "claude-code" | "claudecode" => Some("claude-code"),
        "antigravity" | "gemini" => Some("antigravity"),
        "codex" | "openai-codex" => Some("codex"),
        "grok" | "grok-build" | "grokbuild" => Some("grok-build"),
        _ => None,
    }
}

/// Interpreta um momento: relativo (`30m`, `24h`, `7d`, `2w`; conta para trás a partir de
/// `agora`), RFC 3339, `AAAA-MM-DDTHH:MM[:SS]` (UTC) ou `AAAA-MM-DD` (início do dia, ou fim do
/// dia com `fim_do_dia`).
pub fn interpretar_momento(
    texto: &str,
    agora: DateTime<Utc>,
    fim_do_dia: bool,
) -> Result<i64, String> {
    let t = texto.trim();
    let minusculo = t.to_ascii_lowercase();
    let digitos: String = minusculo.chars().take_while(char::is_ascii_digit).collect();
    if !digitos.is_empty() {
        let unidade = minusculo[digitos.len()..].trim();
        let quantidade: i64 = digitos.parse().map_err(|_| "número grande demais")?;
        let duracao = match unidade {
            "m" | "min" | "mins" | "minutos" => Some(Duration::minutes(quantidade)),
            "h" | "hr" | "hrs" | "horas" => Some(Duration::hours(quantidade)),
            "d" | "dia" | "dias" | "days" => Some(Duration::days(quantidade)),
            "w" | "sem" | "semanas" | "weeks" => Some(Duration::weeks(quantidade)),
            _ => None,
        };
        if let Some(duracao) = duracao {
            return Ok((agora - duracao).timestamp_millis());
        }
    }
    if let Ok(d) = DateTime::parse_from_rfc3339(t) {
        return Ok(d.with_timezone(&Utc).timestamp_millis());
    }
    for formato in ["%Y-%m-%dT%H:%M:%S", "%Y-%m-%dT%H:%M", "%Y-%m-%d %H:%M"] {
        if let Ok(d) = NaiveDateTime::parse_from_str(t, formato) {
            return Ok(Utc.from_utc_datetime(&d).timestamp_millis());
        }
    }
    if let Ok(dia) = NaiveDate::parse_from_str(t, "%Y-%m-%d") {
        let hora = if fim_do_dia {
            dia.and_hms_milli_opt(23, 59, 59, 999)
        } else {
            dia.and_hms_opt(0, 0, 0)
        };
        if let Some(h) = hora {
            return Ok(Utc.from_utc_datetime(&h).timestamp_millis());
        }
    }
    Err(format!(
        "momento inválido \"{t}\": use ISO (2026-12-01 ou 2026-12-01T13:00:00Z) ou relativo (30m, 24h, 7d, 2w)"
    ))
}

impl Pedido {
    /// Lê os argumentos da tool.
    pub fn de_args(args: &Value, agora: DateTime<Utc>) -> Result<Pedido, String> {
        let agente = match texto(args, "agent") {
            Some(a) => Some(
                normalizar_agente(&a)
                    .ok_or_else(|| {
                        format!(
                            "`agent` desconhecido \"{a}\": use claude-code, antigravity, codex ou grok-build"
                        )
                    })?
                    .to_string(),
            ),
            None => None,
        };
        let desde_ms = texto(args, "since")
            .map(|t| interpretar_momento(&t, agora, false))
            .transpose()?;
        let ate_ms = texto(args, "until")
            .map(|t| interpretar_momento(&t, agora, true))
            .transpose()?;
        if let (Some(d), Some(a)) = (desde_ms, ate_ms) {
            if d > a {
                return Err("`since` vem depois de `until`".to_string());
            }
        }
        let limite = inteiro(args, "limit")?.map(|n| usize::try_from(n.max(1)).unwrap_or(1));
        let janela = inteiro(args, "window")?
            .map(|n| usize::try_from(n.max(0)).unwrap_or(0))
            .unwrap_or(JANELA_PADRAO)
            .min(JANELA_MAXIMA);
        let incluir_automacao = args
            .get("include_automation")
            .and_then(Value::as_bool)
            .unwrap_or(true);
        Ok(Pedido {
            query: texto(args, "query"),
            sessao: texto(args, "session_id"),
            agente,
            em_volta: inteiro(args, "around_message_id")?,
            janela,
            desde_ms,
            ate_ms,
            projeto: texto(args, "project"),
            limite,
            incluir_automacao,
        })
    }

    /// Modo inferido.
    pub fn modo(&self) -> Modo {
        match (&self.query, &self.sessao, self.em_volta) {
            (_, Some(_), Some(_)) => Modo::Rolagem,
            (Some(_), Some(_), None) => Modo::BuscaNaSessao,
            (Some(_), None, _) => Modo::Descoberta,
            _ => Modo::Navegacao,
        }
    }
}

/// Corta em `limite` caracteres no total (com `…` no fim quando corta). Devolve se cortou.
pub fn cortar(texto: &str, limite: usize) -> (String, bool) {
    let total = texto.chars().count();
    if total <= limite {
        return (texto.to_string(), false);
    }
    let mut saida: String = texto.chars().take(limite.saturating_sub(1)).collect();
    saida.push('…');
    (saida, true)
}

/// Termos da busca em sintaxe FTS5 (cada palavra entre aspas), unidos por `juncao`.
pub fn consulta_fts(query: &str, juncao: &str) -> Option<String> {
    let termos: Vec<String> = query
        .split(|c: char| !(c.is_alphanumeric() || c == '_'))
        .filter(|t| !t.is_empty())
        .map(|t| format!("\"{}\"", t.replace('"', "\"\"")))
        .collect();
    (!termos.is_empty()).then(|| termos.join(juncao))
}

fn iso(ms: i64) -> String {
    DateTime::<Utc>::from_timestamp_millis(ms)
        .map(|d| d.to_rfc3339_opts(chrono::SecondsFormat::Secs, true))
        .unwrap_or_default()
}

/// Filtros comuns sobre `sessoes s` (agente, Projeto, automação) e o período.
struct Filtros {
    sql: String,
    valores: Vec<ValorSql>,
}

fn filtros_sessao(pedido: &Pedido) -> Filtros {
    let mut sql = String::new();
    let mut valores = Vec::new();
    if let Some(agente) = &pedido.agente {
        sql.push_str(" AND s.agente = ?");
        valores.push(ValorSql::Text(agente.clone()));
    }
    if let Some(projeto) = &pedido.projeto {
        sql.push_str(" AND (s.projeto LIKE ? OR s.cwd LIKE ?)");
        let padrao = format!("%{projeto}%");
        valores.push(ValorSql::Text(padrao.clone()));
        valores.push(ValorSql::Text(padrao));
    }
    if !pedido.incluir_automacao {
        sql.push_str(" AND s.peso = 0");
    }
    Filtros { sql, valores }
}

/// Uma sessão do índice.
#[derive(Debug, Clone)]
struct LinhaSessao {
    chave: String,
    agente: String,
    id: String,
    titulo: String,
    cwd: Option<String>,
    projeto: Option<String>,
    classe: String,
    peso: i64,
    pai: Option<String>,
    inicio: i64,
    fim: i64,
    mensagens: i64,
}

const COLUNAS_SESSAO: &str =
    "s.chave, s.agente, s.id, s.titulo, s.cwd, s.projeto, s.classe, s.peso, s.pai, s.inicio, s.fim, s.mensagens";

fn ler_sessao(l: &rusqlite::Row<'_>) -> rusqlite::Result<LinhaSessao> {
    Ok(LinhaSessao {
        chave: l.get(0)?,
        agente: l.get(1)?,
        id: l.get(2)?,
        titulo: l.get(3)?,
        cwd: l.get(4)?,
        projeto: l.get(5)?,
        classe: l.get(6)?,
        peso: l.get(7)?,
        pai: l.get(8)?,
        inicio: l.get(9)?,
        fim: l.get(10)?,
        mensagens: l.get(11)?,
    })
}

fn json_sessao(s: &LinhaSessao) -> serde_json::Map<String, Value> {
    let mut m = serde_json::Map::new();
    m.insert("session_id".into(), json!(s.id));
    m.insert("agent".into(), json!(s.agente));
    m.insert("title".into(), json!(s.titulo));
    if let Some(p) = &s.projeto {
        m.insert("project".into(), json!(p));
    }
    if let Some(c) = &s.cwd {
        m.insert("cwd".into(), json!(c));
    }
    m.insert("class".into(), json!(s.classe));
    if let Some(p) = &s.pai {
        m.insert("parent_session_id".into(), json!(p));
    }
    m.insert("started_at".into(), json!(iso(s.inicio)));
    m.insert("ended_at".into(), json!(iso(s.fim)));
    m.insert("message_count".into(), json!(s.mensagens));
    m
}

fn erro_sql(e: rusqlite::Error) -> String {
    format!("falha ao consultar o índice de sessões: {e}")
}

/// Executa o pedido no banco e devolve o JSON da resposta.
pub fn executar(conn: &Connection, pedido: &Pedido) -> Result<Value, String> {
    match pedido.modo() {
        Modo::Descoberta => descobrir(conn, pedido),
        Modo::BuscaNaSessao => buscar_na_sessao(conn, pedido),
        Modo::Rolagem => rolar(conn, pedido),
        Modo::Navegacao => navegar(conn, pedido),
    }
}

fn limite_sessoes(pedido: &Pedido) -> usize {
    pedido
        .limite
        .unwrap_or(LIMITE_SESSOES_PADRAO)
        .min(LIMITE_SESSOES_MAXIMO)
}

struct Acerto {
    sessao: String,
    ordem: i64,
    papel: String,
    ferramenta: Option<String>,
    momento: i64,
    pontos: f64,
    trecho: String,
    texto: String,
}

fn acertos(
    conn: &Connection,
    pedido: &Pedido,
    fts: &str,
    so_sessao: Option<&str>,
    limite: usize,
) -> Result<Vec<Acerto>, String> {
    let filtros = filtros_sessao(pedido);
    let mut sql = format!(
        "SELECT m.sessao, m.ordem, m.papel, m.ferramenta, m.momento, bm25(mensagens_fts),
                snippet(mensagens_fts, -1, '«', '»', '…', 16), m.texto
         FROM mensagens_fts
         JOIN mensagens m ON m.rid = mensagens_fts.rowid
         JOIN sessoes s ON s.chave = m.sessao
         WHERE mensagens_fts MATCH ?{}",
        filtros.sql
    );
    let mut valores = vec![ValorSql::Text(fts.to_string())];
    valores.extend(filtros.valores);
    if let Some(chave) = so_sessao {
        sql.push_str(" AND m.sessao = ?");
        valores.push(ValorSql::Text(chave.to_string()));
    }
    if let Some(d) = pedido.desde_ms {
        sql.push_str(" AND m.momento >= ?");
        valores.push(ValorSql::Integer(d));
    }
    if let Some(a) = pedido.ate_ms {
        sql.push_str(" AND m.momento <= ?");
        valores.push(ValorSql::Integer(a));
    }
    sql.push_str(" ORDER BY bm25(mensagens_fts) LIMIT ?");
    valores.push(ValorSql::Integer(limite as i64));
    let mut stmt = conn.prepare(&sql).map_err(erro_sql)?;
    let linhas = stmt
        .query_map(rusqlite::params_from_iter(valores), |l| {
            Ok(Acerto {
                sessao: l.get(0)?,
                ordem: l.get(1)?,
                papel: l.get(2)?,
                ferramenta: l.get(3)?,
                momento: l.get(4)?,
                pontos: l.get(5)?,
                trecho: l.get(6)?,
                texto: l.get(7)?,
            })
        })
        .map_err(erro_sql)?;
    linhas
        .collect::<rusqlite::Result<Vec<_>>>()
        .map_err(erro_sql)
}

/// Busca com todos os termos; sem resultado, com qualquer um deles.
fn acertos_com_reserva(
    conn: &Connection,
    pedido: &Pedido,
    query: &str,
    so_sessao: Option<&str>,
    limite: usize,
) -> Result<(Vec<Acerto>, &'static str), String> {
    let Some(todos) = consulta_fts(query, " ") else {
        return Err("`query` não tem nenhum termo pesquisável".to_string());
    };
    let lista = acertos(conn, pedido, &todos, so_sessao, limite)?;
    if !lista.is_empty() {
        return Ok((lista, "all"));
    }
    let qualquer = consulta_fts(query, " OR ").unwrap_or(todos);
    Ok((acertos(conn, pedido, &qualquer, so_sessao, limite)?, "any"))
}

fn sessoes_por_chave(
    conn: &Connection,
    chaves: &[String],
) -> Result<HashMap<String, LinhaSessao>, String> {
    let mut mapa = HashMap::new();
    let mut stmt = conn
        .prepare(&format!(
            "SELECT {COLUNAS_SESSAO} FROM sessoes s WHERE s.chave = ?1"
        ))
        .map_err(erro_sql)?;
    for chave in chaves {
        if let Some(s) = stmt
            .query_map([chave], ler_sessao)
            .map_err(erro_sql)?
            .next()
            .transpose()
            .map_err(erro_sql)?
        {
            mapa.insert(chave.clone(), s);
        }
    }
    Ok(mapa)
}

fn descobrir(conn: &Connection, pedido: &Pedido) -> Result<Value, String> {
    let query = pedido.query.as_deref().unwrap_or("");
    let (lista, casamento) = acertos_com_reserva(conn, pedido, query, None, CANDIDATOS_DESCOBERTA)?;
    // Agrupa por sessão mantendo a ordem de relevância.
    let mut ordem_sessoes: Vec<String> = Vec::new();
    let mut por_sessao: HashMap<String, Vec<&Acerto>> = HashMap::new();
    for a in &lista {
        por_sessao
            .entry(a.sessao.clone())
            .or_insert_with(|| {
                ordem_sessoes.push(a.sessao.clone());
                Vec::new()
            })
            .push(a);
    }
    let sessoes = sessoes_por_chave(conn, &ordem_sessoes)?;
    let mut grupos: Vec<(&LinhaSessao, f64, Vec<&Acerto>)> = ordem_sessoes
        .iter()
        .filter_map(|chave| {
            let s = sessoes.get(chave)?;
            let hits = por_sessao.remove(chave)?;
            let melhor = hits.iter().map(|a| a.pontos).fold(f64::INFINITY, f64::min);
            Some((s, melhor, hits))
        })
        .collect();
    // Rebaixamento: interativas antes de automações e subagentes; depois relevância e recência.
    grupos.sort_by(|a, b| {
        a.0.peso
            .cmp(&b.0.peso)
            .then(a.1.partial_cmp(&b.1).unwrap_or(std::cmp::Ordering::Equal))
            .then(b.0.fim.cmp(&a.0.fim))
    });
    let total = grupos.len();
    let limite = limite_sessoes(pedido);
    let resultado: Vec<Value> = grupos
        .into_iter()
        .take(limite)
        .map(|(s, _, hits)| {
            let mut m = json_sessao(s);
            let lista: Vec<Value> = hits
                .into_iter()
                .take(TRECHOS_POR_SESSAO)
                .map(|a| {
                    let mut h = serde_json::Map::new();
                    h.insert("message_id".into(), json!(a.ordem));
                    h.insert("role".into(), json!(a.papel));
                    h.insert("timestamp".into(), json!(iso(a.momento)));
                    if let Some(f) = &a.ferramenta {
                        h.insert("tool".into(), json!(f));
                        let argumentos = a
                            .texto
                            .strip_prefix(f.as_str())
                            .unwrap_or(&a.texto)
                            .trim_start();
                        h.insert(
                            "args_preview".into(),
                            json!(cortar(argumentos, LIMITE_PREVIA_ARGUMENTOS).0),
                        );
                    }
                    h.insert(
                        "snippet".into(),
                        json!(cortar(&a.trecho, LIMITE_PREVIA_ARGUMENTOS).0),
                    );
                    Value::Object(h)
                })
                .collect();
            m.insert("hits".into(), Value::Array(lista));
            Value::Object(m)
        })
        .collect();
    Ok(json!({
        "mode": Modo::Descoberta.id(),
        "match": casamento,
        "total_sessions": total,
        "sessions": resultado,
        "next": "Para ler: session_search com session_id + around_message_id (scroll) ou session_id + query (search_in_session).",
    }))
}

fn achar_sessao(conn: &Connection, pedido: &Pedido) -> Result<LinhaSessao, String> {
    let id = pedido.sessao.as_deref().unwrap_or("");
    let mut sql = format!("SELECT {COLUNAS_SESSAO} FROM sessoes s WHERE s.id = ?1");
    let mut valores = vec![ValorSql::Text(id.to_string())];
    if let Some(a) = &pedido.agente {
        sql.push_str(" AND s.agente = ?2");
        valores.push(ValorSql::Text(a.clone()));
    }
    let mut stmt = conn.prepare(&sql).map_err(erro_sql)?;
    let lista = stmt
        .query_map(rusqlite::params_from_iter(valores), ler_sessao)
        .map_err(erro_sql)?
        .collect::<rusqlite::Result<Vec<_>>>()
        .map_err(erro_sql)?;
    match lista.len() {
        0 => Err(format!(
            "a sessão \"{id}\" não está no índice; use o modo discover (`query`) ou browse para achar o session_id"
        )),
        1 => Ok(lista.into_iter().next().expect("um item")),
        _ => Err(format!(
            "há mais de uma sessão com o id \"{id}\" ({}); envie também `agent`",
            lista
                .iter()
                .map(|s| s.agente.as_str())
                .collect::<Vec<_>>()
                .join(", ")
        )),
    }
}

fn json_mensagem(
    ordem: i64,
    papel: &str,
    ferramenta: Option<&str>,
    texto: &str,
    saida: Option<&str>,
    momento: i64,
) -> Value {
    let mut m = serde_json::Map::new();
    m.insert("message_id".into(), json!(ordem));
    m.insert("role".into(), json!(papel));
    m.insert("timestamp".into(), json!(iso(momento)));
    if let Some(f) = ferramenta {
        m.insert("tool".into(), json!(f));
    }
    let (texto, cortado) = cortar(texto, LIMITE_MENSAGEM);
    m.insert("text".into(), json!(texto));
    if cortado {
        m.insert("text_truncated".into(), json!(true));
    }
    if let Some(s) = saida.filter(|s| !s.is_empty()) {
        let (s, cortada) = cortar(s, LIMITE_SAIDA_FERRAMENTA);
        m.insert("output".into(), json!(s));
        if cortada {
            m.insert("output_truncated".into(), json!(true));
        }
    }
    Value::Object(m)
}

fn buscar_na_sessao(conn: &Connection, pedido: &Pedido) -> Result<Value, String> {
    let sessao = achar_sessao(conn, pedido)?;
    let query = pedido.query.as_deref().unwrap_or("");
    let limite = pedido
        .limite
        .unwrap_or(LIMITE_MENSAGENS_PADRAO)
        .min(LIMITE_SESSOES_MAXIMO);
    let (mut lista, casamento) =
        acertos_com_reserva(conn, pedido, query, Some(&sessao.chave), limite)?;
    lista.sort_by_key(|a| a.ordem);
    let mut stmt = conn
        .prepare("SELECT saida FROM mensagens WHERE sessao = ?1 AND ordem = ?2")
        .map_err(erro_sql)?;
    let mut mensagens = Vec::new();
    for a in &lista {
        let saida: Option<String> = stmt
            .query_row(rusqlite::params![sessao.chave, a.ordem], |l| l.get(0))
            .unwrap_or(None);
        mensagens.push(json_mensagem(
            a.ordem,
            &a.papel,
            a.ferramenta.as_deref(),
            &a.texto,
            saida.as_deref(),
            a.momento,
        ));
    }
    Ok(json!({
        "mode": Modo::BuscaNaSessao.id(),
        "match": casamento,
        "session": Value::Object(json_sessao(&sessao)),
        "messages": mensagens,
    }))
}

fn rolar(conn: &Connection, pedido: &Pedido) -> Result<Value, String> {
    let sessao = achar_sessao(conn, pedido)?;
    let centro = pedido.em_volta.unwrap_or(1);
    if centro < 1 || centro > sessao.mensagens {
        return Err(format!(
            "`around_message_id` {centro} fora da sessão (mensagens de 1 a {})",
            sessao.mensagens
        ));
    }
    let janela = pedido.janela as i64;
    let de = (centro - janela).max(1);
    let ate = (centro + janela).min(sessao.mensagens);
    let mut stmt = conn
        .prepare(
            "SELECT ordem, papel, ferramenta, texto, saida, momento FROM mensagens
             WHERE sessao = ?1 AND ordem BETWEEN ?2 AND ?3 ORDER BY ordem",
        )
        .map_err(erro_sql)?;
    let mensagens = stmt
        .query_map(rusqlite::params![sessao.chave, de, ate], |l| {
            let ferramenta: Option<String> = l.get(2)?;
            let saida: Option<String> = l.get(4)?;
            Ok(json_mensagem(
                l.get(0)?,
                &l.get::<_, String>(1)?,
                ferramenta.as_deref(),
                &l.get::<_, String>(3)?,
                saida.as_deref(),
                l.get(5)?,
            ))
        })
        .map_err(erro_sql)?
        .collect::<rusqlite::Result<Vec<_>>>()
        .map_err(erro_sql)?;
    Ok(json!({
        "mode": Modo::Rolagem.id(),
        "session": Value::Object(json_sessao(&sessao)),
        "around_message_id": centro,
        "has_before": de > 1,
        "has_after": ate < sessao.mensagens,
        "messages": mensagens,
    }))
}

fn navegar(conn: &Connection, pedido: &Pedido) -> Result<Value, String> {
    let filtros = filtros_sessao(pedido);
    let mut sql = format!(
        "SELECT {COLUNAS_SESSAO} FROM sessoes s WHERE s.mensagens > 0{}",
        filtros.sql
    );
    let mut valores = filtros.valores;
    if let Some(d) = pedido.desde_ms {
        sql.push_str(" AND s.fim >= ?");
        valores.push(ValorSql::Integer(d));
    }
    if let Some(a) = pedido.ate_ms {
        sql.push_str(" AND s.inicio <= ?");
        valores.push(ValorSql::Integer(a));
    }
    let limite = limite_sessoes(pedido);
    sql.push_str(" ORDER BY s.peso ASC, s.fim DESC LIMIT ?");
    valores.push(ValorSql::Integer(limite as i64));
    let mut stmt = conn.prepare(&sql).map_err(erro_sql)?;
    let lista = stmt
        .query_map(rusqlite::params_from_iter(valores), ler_sessao)
        .map_err(erro_sql)?
        .collect::<rusqlite::Result<Vec<_>>>()
        .map_err(erro_sql)?;
    let mut primeiro = conn
        .prepare(
            "SELECT texto FROM mensagens WHERE sessao = ?1 AND papel = 'user' ORDER BY ordem LIMIT 1",
        )
        .map_err(erro_sql)?;
    let sessoes: Vec<Value> = lista
        .iter()
        .map(|s| {
            let mut m = json_sessao(s);
            let pedido_inicial: Option<String> = primeiro.query_row([&s.chave], |l| l.get(0)).ok();
            if let Some(p) = pedido_inicial {
                m.insert(
                    "first_request".into(),
                    json!(cortar(&p, LIMITE_PREVIA_ARGUMENTOS).0),
                );
            }
            Value::Object(m)
        })
        .collect();
    Ok(json!({
        "mode": Modo::Navegacao.id(),
        "sessions": sessoes,
    }))
}

#[cfg(test)]
mod testes {
    use super::*;

    fn agora() -> DateTime<Utc> {
        DateTime::parse_from_rfc3339("2026-12-21T12:00:00Z")
            .unwrap()
            .with_timezone(&Utc)
    }

    #[test]
    fn momentos_relativos_e_iso() {
        let a = agora();
        assert_eq!(
            interpretar_momento("7d", a, false).unwrap(),
            (a - Duration::days(7)).timestamp_millis()
        );
        assert_eq!(
            interpretar_momento("24h", a, false).unwrap(),
            (a - Duration::hours(24)).timestamp_millis()
        );
        assert_eq!(
            interpretar_momento("2026-12-01", a, false).unwrap(),
            DateTime::parse_from_rfc3339("2026-12-01T00:00:00Z")
                .unwrap()
                .timestamp_millis()
        );
        assert!(interpretar_momento("2026-12-01", a, true).unwrap() > 0);
        assert!(interpretar_momento("2026-12-01T10:00:00-03:00", a, false).is_ok());
        assert!(interpretar_momento("ontem", a, false).is_err());
    }

    #[test]
    fn modo_inferido_pelos_argumentos() {
        let modo = |v: Value| Pedido::de_args(&v, agora()).unwrap().modo();
        assert_eq!(modo(json!({"query": "x"})), Modo::Descoberta);
        assert_eq!(
            modo(json!({"query": "x", "session_id": "s"})),
            Modo::BuscaNaSessao
        );
        assert_eq!(
            modo(json!({"session_id": "s", "around_message_id": 3})),
            Modo::Rolagem
        );
        assert_eq!(modo(json!({})), Modo::Navegacao);
        assert_eq!(modo(json!({"since": "7d"})), Modo::Navegacao);
    }

    #[test]
    fn corte_respeita_o_limite_total() {
        let (t, c) = cortar(&"a".repeat(3000), 2000);
        assert!(c);
        assert_eq!(t.chars().count(), 2000);
        let (t, c) = cortar("curto", 2000);
        assert!(!c);
        assert_eq!(t, "curto");
    }

    #[test]
    fn consulta_fts_cita_os_termos() {
        assert_eq!(
            consulta_fts("ADR 0033: FTS5", " ").unwrap(),
            "\"ADR\" \"0033\" \"FTS5\""
        );
        assert!(consulta_fts("::", " ").is_none());
    }
}
