//! Sessões do OpenAI Codex no motor de logs (ADR 0033).
//!
//! O Codex grava cada sessão (thread) em
//! `~/.codex/sessions/AAAA/MM/DD/rollout-<data>-<id>.jsonl`, uma linha JSON por registro, cada uma
//! com `timestamp`, `type` e `payload`. Formato conferido nas sessões reais do Codex instalado
//! (app desktop e `codex exec`, versões 0.153 a 0.169):
//!
//! - `session_meta`: `payload.id` (id da sessão), `payload.cwd`, `payload.source` (`"vscode"` e
//!   `"cli"` nas sessões interativas, `"exec"` no `codex exec`/SDK e `{"subagent": {...}}` nos
//!   subagentes) e `payload.thread_source` (`"user"`, `"voice_chat"`, `"subagent"` ou
//!   `"agent_created_thread"`);
//! - `event_msg` com `payload.type == "item_completed"` e `payload.item.type`: `UserMessage` (o
//!   pedido, em `content[].text`), `AgentMessage` (resposta), `CommandExecution` (`command`) e
//!   `FileChange` (`changes`, mapa de caminho para a mudança);
//! - `event_msg` `task_complete` ou `turn_aborted`: fim do turno.
//!
//! Versões mais antigas gravavam o pedido e a resposta em `event_msg` `user_message` e
//! `agent_message` (`payload.message`); o leitor usa esse formato quando não há `UserMessage`.
//! As mensagens `response_item` de papel `user` não servem de pedido: trazem também o contexto que
//! o Codex injeta (`<environment_context>`, `AGENTS.md`).

use std::fs;
use std::path::{Path, PathBuf};

use chrono::{DateTime, Utc};
use serde_json::Value;

use crate::antigravity_transcript::eh_chamada_do_app;
use crate::motor::{Motor, OpcoesSync, ResultadoSync, SessaoExterna, StatusSync};
use crate::nota::Agente;
use crate::subnotas::ler_carimbo_arquivo;
use crate::transcript::{limpar_texto_usuario, nome_base, remover_blocos_sistema, Turno};

/// Prefixo dos arquivos de sessão do Codex.
const PREFIXO_ROLLOUT: &str = "rollout-";
/// Profundidade máxima da busca dentro de `sessions` (`AAAA/MM/DD/arquivo`).
const PROFUNDIDADE_SESSOES: usize = 4;
/// Valores de `source` das sessões abertas por uma pessoa (app desktop, extensão e CLI).
const ORIGENS_INTERATIVAS: &[&str] = &["vscode", "cli", "desktop", "app"];
/// Valores de `thread_source` que não são de uma pessoa.
const THREADS_AUTOMATICAS: &[&str] = &["subagent", "agent_created_thread"];

/// Pasta das sessões do Codex: `<pasta pessoal>/.codex/sessions`.
pub fn pasta_sessoes_codex(pasta_pessoal: &Path) -> PathBuf {
    ai_ecosystem_core::agentes::TipoAgente::Codex.pasta_projetos(pasta_pessoal)
}

/// Sessão que o hook do Codex mandou sincronizar (evento do spool).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct AlvoCodex {
    pub id: String,
    pub cwd: Option<String>,
    pub transcript: Option<PathBuf>,
}

/// Metadados da sessão (`session_meta`).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct MetaCodex {
    pub id: Option<String>,
    pub cwd: Option<String>,
    /// `source` em texto (`"vscode"`, `"exec"`...) ou `"subagent"` quando vem como objeto.
    pub origem: Option<String>,
    pub thread_source: Option<String>,
    pub originador: Option<String>,
}

/// Lê o `session_meta` (a primeira linha do arquivo, em geral).
pub fn ler_meta(texto: &str) -> Option<MetaCodex> {
    texto.lines().find_map(|linha| {
        let valor: Value = serde_json::from_str(linha.trim()).ok()?;
        if valor.get("type").and_then(Value::as_str) != Some("session_meta") {
            return None;
        }
        let p = valor.get("payload")?;
        let texto_de = |campo: &str| {
            p.get(campo)
                .and_then(Value::as_str)
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .map(str::to_string)
        };
        let origem = match p.get("source") {
            Some(Value::String(s)) => Some(s.clone()),
            Some(Value::Object(m)) => m.keys().next().cloned(),
            _ => None,
        };
        Some(MetaCodex {
            id: texto_de("id").or_else(|| texto_de("session_id")),
            cwd: texto_de("cwd"),
            origem,
            thread_source: texto_de("thread_source"),
            originador: texto_de("originator"),
        })
    })
}

/// A sessão não foi aberta por uma pessoa (`codex exec`, SDK, subagente ou thread criada por
/// outro agente)? Mesma regra das sessões não interativas do Claude Code: na dúvida, é interativa.
pub fn eh_nao_interativa_codex(meta: &MetaCodex) -> bool {
    if meta.thread_source.as_deref().is_some_and(|t| {
        THREADS_AUTOMATICAS
            .iter()
            .any(|a| t.eq_ignore_ascii_case(a))
    }) {
        return true;
    }
    match meta.origem.as_deref() {
        Some(origem) => !ORIGENS_INTERATIVAS
            .iter()
            .any(|o| origem.eq_ignore_ascii_case(o)),
        None => false,
    }
}

fn instante(linha: &Value) -> Option<DateTime<Utc>> {
    let texto = linha.get("timestamp").and_then(Value::as_str)?;
    DateTime::parse_from_rfc3339(texto)
        .ok()
        .map(|d| d.with_timezone(&Utc))
}

/// Texto das partes de `content` (`[{"type":"text","text":...}]`) ou de um texto simples.
fn textos(conteudo: Option<&Value>) -> String {
    match conteudo {
        Some(Value::String(s)) => s.clone(),
        Some(Value::Array(lista)) => lista
            .iter()
            .filter_map(|parte| parte.get("text").and_then(Value::as_str))
            .collect::<Vec<_>>()
            .join("\n"),
        _ => String::new(),
    }
}

fn imagens(conteudo: Option<&Value>) -> usize {
    conteudo.and_then(Value::as_array).map_or(0, |lista| {
        lista
            .iter()
            .filter(|parte| {
                parte
                    .get("type")
                    .and_then(Value::as_str)
                    .is_some_and(|t| t.to_ascii_lowercase().contains("image"))
            })
            .count()
    })
}

fn novo_turno(inicio: DateTime<Utc>, bruto: &str, imagens: usize) -> Option<Turno> {
    let texto_usuario = limpar_texto_usuario(&remover_blocos_sistema(bruto));
    if texto_usuario.is_empty() && imagens == 0 {
        return None;
    }
    Some(Turno {
        inicio,
        texto_usuario,
        imagens,
        textos_assistente: Vec::new(),
        arquivos_modificados: Vec::new(),
        comandos: Vec::new(),
        completo: false,
        id_sessao: None,
    })
}

/// Primeira linha do comando, com até 80 caracteres. Em `["bash", "-lc", "<comando>"]`, o comando
/// é o último item.
fn comando_curto(comando: &Value) -> String {
    let texto = match comando {
        Value::String(s) => s.as_str(),
        Value::Array(lista) => lista.last().and_then(Value::as_str).unwrap_or(""),
        _ => "",
    };
    texto
        .trim()
        .lines()
        .next()
        .unwrap_or("")
        .trim()
        .chars()
        .take(80)
        .collect()
}

fn registrar_item(turno: &mut Turno, item: &Value) {
    match item.get("type").and_then(Value::as_str) {
        Some("AgentMessage") => {
            let texto = textos(item.get("content"));
            let texto = texto.trim();
            if !texto.is_empty() {
                turno.textos_assistente.push(texto.to_string());
            }
        }
        Some("CommandExecution") => {
            let curto = item.get("command").map(comando_curto).unwrap_or_default();
            if !curto.is_empty() && !turno.comandos.contains(&curto) {
                turno.comandos.push(curto);
            }
        }
        Some("FileChange") => {
            if let Some(mudancas) = item.get("changes").and_then(Value::as_object) {
                for caminho in mudancas.keys() {
                    let base = nome_base(caminho);
                    if !base.is_empty() && !turno.arquivos_modificados.contains(&base) {
                        turno.arquivos_modificados.push(base);
                    }
                }
            }
        }
        _ => {}
    }
}

/// Fecha os turnos: o que tem fim marcado fica completo, e todo pedido seguido de outro também.
fn fechar(mut turnos: Vec<Turno>) -> Vec<Turno> {
    let total = turnos.len();
    if total > 1 {
        for turno in &mut turnos[..total - 1] {
            turno.completo = true;
        }
    }
    turnos
}

/// Analisa o transcript do Codex. `reserva` é a data usada em linha sem `timestamp`.
pub fn ler_transcript_codex(texto: &str, reserva: DateTime<Utc>) -> Vec<Turno> {
    let sem_bom = texto.strip_prefix('\u{feff}').unwrap_or(texto);
    // Formato atual (`item_completed`) e o antigo (`user_message`/`agent_message`), em paralelo.
    let mut atuais: Vec<Turno> = Vec::new();
    let mut antigos: Vec<Turno> = Vec::new();
    for linha in sem_bom.lines() {
        let aparada = linha.trim();
        if aparada.is_empty() {
            continue;
        }
        let Ok(valor) = serde_json::from_str::<Value>(aparada) else {
            continue;
        };
        if valor.get("type").and_then(Value::as_str) != Some("event_msg") {
            continue;
        }
        let Some(p) = valor.get("payload") else {
            continue;
        };
        let quando = instante(&valor).unwrap_or(reserva);
        match p.get("type").and_then(Value::as_str) {
            Some("item_completed") => {
                let Some(item) = p.get("item") else { continue };
                if item.get("type").and_then(Value::as_str) == Some("UserMessage") {
                    let conteudo = item.get("content");
                    if let Some(t) = novo_turno(quando, &textos(conteudo), imagens(conteudo)) {
                        atuais.push(t);
                    }
                } else if let Some(ultimo) = atuais.last_mut() {
                    registrar_item(ultimo, item);
                }
            }
            Some("user_message") => {
                let bruto = p.get("message").and_then(Value::as_str).unwrap_or("");
                let n = p
                    .get("images")
                    .and_then(Value::as_array)
                    .map_or(0, Vec::len);
                if let Some(t) = novo_turno(quando, bruto, n) {
                    antigos.push(t);
                }
            }
            Some("agent_message") => {
                let texto = p
                    .get("message")
                    .and_then(Value::as_str)
                    .unwrap_or("")
                    .trim();
                if let (Some(ultimo), false) = (antigos.last_mut(), texto.is_empty()) {
                    ultimo.textos_assistente.push(texto.to_string());
                }
            }
            Some("task_complete" | "turn_aborted") => {
                for lista in [&mut atuais, &mut antigos] {
                    if let Some(ultimo) = lista.last_mut() {
                        ultimo.completo = true;
                    }
                }
            }
            _ => {}
        }
    }
    fechar(if atuais.is_empty() { antigos } else { atuais })
}

/// Uma sessão do Codex no disco.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SessaoCodex {
    pub id: String,
    pub transcript: PathBuf,
}

/// Id da sessão pelo nome do arquivo (`rollout-<data>-<uuid>.jsonl`: os 36 últimos caracteres).
pub fn id_do_arquivo(caminho: &Path) -> Option<String> {
    let nome = caminho.file_stem()?.to_str()?;
    let resto = nome.strip_prefix(PREFIXO_ROLLOUT)?;
    let inicio = resto.len().checked_sub(36)?;
    let id = resto.get(inicio..)?;
    (id.chars().filter(|c| *c == '-').count() == 4).then(|| id.to_string())
}

fn eh_rollout(caminho: &Path) -> bool {
    caminho.extension().is_some_and(|e| e == "jsonl")
        && caminho
            .file_name()
            .and_then(|n| n.to_str())
            .is_some_and(|n| n.starts_with(PREFIXO_ROLLOUT))
}

fn coletar(pasta: &Path, profundidade: usize, saida: &mut Vec<SessaoCodex>) {
    if profundidade == 0 {
        return;
    }
    let Ok(lista) = fs::read_dir(pasta) else {
        return;
    };
    for entrada in lista.flatten() {
        let caminho = entrada.path();
        if caminho.is_dir() {
            coletar(&caminho, profundidade - 1, saida);
        } else if eh_rollout(&caminho) {
            if let Some(id) = id_do_arquivo(&caminho) {
                saida.push(SessaoCodex {
                    id,
                    transcript: caminho,
                });
            }
        }
    }
}

/// Sessões de `~/.codex/sessions` (todas as datas), em ordem de id.
pub fn listar_sessoes(pasta_sessoes: &Path) -> Vec<SessaoCodex> {
    let mut lista = Vec::new();
    coletar(pasta_sessoes, PROFUNDIDADE_SESSOES, &mut lista);
    lista.sort_by(|a, b| a.id.cmp(&b.id));
    lista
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

fn sincronizar_sessao(
    motor: &Motor,
    sessao: SessaoCodex,
    cwd_hook: Option<String>,
    op: OpcoesSync,
) -> ResultadoSync {
    let id = sessao.id;
    let carimbo = match ler_carimbo_arquivo(&sessao.transcript) {
        Ok(c) => c,
        Err(err) => {
            return resultado(
                id,
                StatusSync::Erro,
                format!(
                    "Falha ao ler metadados de {}: {err}",
                    sessao.transcript.display()
                ),
            )
        }
    };
    let bytes = match fs::read(&sessao.transcript) {
        Ok(b) => b,
        Err(err) => {
            return resultado(
                id,
                StatusSync::Erro,
                format!(
                    "Falha ao ler transcript {}: {err}",
                    sessao.transcript.display()
                ),
            )
        }
    };
    let texto = String::from_utf8_lossy(&bytes);
    let meta = ler_meta(&texto).unwrap_or_default();
    if eh_nao_interativa_codex(&meta) {
        return resultado(id, StatusSync::Ignorada, "nao_interativa".to_string());
    }
    let Some(cwd) = cwd_hook.or(meta.cwd) else {
        return resultado(id, StatusSync::Ignorada, "sem_workspace".to_string());
    };
    let reserva = carimbo
        .mtime
        .map(DateTime::<Utc>::from)
        .unwrap_or_else(Utc::now);
    let turnos = ler_transcript_codex(&texto, reserva);
    if turnos.is_empty() {
        return resultado(id, StatusSync::Ignorada, "sem_turnos".to_string());
    }
    if eh_chamada_do_app(&turnos) {
        return resultado(id, StatusSync::Ignorada, "chamada_do_app".to_string());
    }
    let externa = SessaoExterna {
        agente: Agente::Codex,
        id,
        id_host: None,
        turnos,
        cwd: Some(cwd),
        titulo: None,
        caminho_fonte: sessao.transcript,
        tamanho: carimbo.tamanho,
        mtime_ms: carimbo.mtime_ms,
    };
    motor.sincronizar_externa_com_imagens(externa, Vec::new(), op)
}

fn id_valido(id: &str) -> bool {
    !id.is_empty() && id != "." && id != ".." && !id.contains(['/', '\\'])
}

/// Sincroniza as sessões do Codex.
///
/// Com `alvo` (evento do hook), sincroniza só aquela sessão, pelo `transcript_path` do hook ou
/// procurando o id em `sessions`, e usa o `cwd` do hook. Sem `alvo`, sincroniza todas.
pub fn sincronizar_codex(
    motor: &Motor,
    pasta_sessoes: &Path,
    op: OpcoesSync,
    alvo: Option<&AlvoCodex>,
) -> Vec<ResultadoSync> {
    let Some(alvo) = alvo else {
        return listar_sessoes(pasta_sessoes)
            .into_iter()
            .map(|s| sincronizar_sessao(motor, s, None, op))
            .collect();
    };
    if !id_valido(&alvo.id) {
        return Vec::new();
    }
    let pelo_hook = alvo
        .transcript
        .as_ref()
        .filter(|t| t.is_file() && eh_rollout(t))
        .map(|t| SessaoCodex {
            id: alvo.id.clone(),
            transcript: t.clone(),
        });
    let sessao = pelo_hook.or_else(|| {
        listar_sessoes(pasta_sessoes)
            .into_iter()
            .find(|s| s.id == alvo.id)
    });
    let Some(sessao) = sessao else {
        return vec![resultado(
            alvo.id.clone(),
            StatusSync::Ignorada,
            "transcript_nao_encontrado".to_string(),
        )];
    };
    vec![sincronizar_sessao(motor, sessao, alvo.cwd.clone(), op)]
}

#[cfg(test)]
mod testes {
    use super::*;
    use chrono::TimeZone;

    /// Amostra mínima e anonimizada de uma sessão real do Codex (app desktop, CLI 0.155).
    pub(crate) const AMOSTRA: &str = concat!(
        r#"{"timestamp":"2026-12-21T13:00:00.000Z","type":"session_meta","payload":{"id":"01a00000-0000-7000-8000-000000000001","timestamp":"2026-12-21T13:00:00.000Z","cwd":"C:\\Users\\usuario\\projeto","originator":"Codex Desktop","cli_version":"0.155.0","source":"vscode","thread_source":"user"}}"#,
        "\n",
        r#"{"timestamp":"2026-12-21T13:00:01.000Z","type":"response_item","payload":{"type":"message","role":"user","content":[{"type":"input_text","text":"<environment_context>\n<cwd>C:\\x</cwd>\n</environment_context>"}]}}"#,
        "\n",
        r#"{"timestamp":"2026-12-21T13:00:02.000Z","type":"event_msg","payload":{"type":"item_completed","item":{"type":"UserMessage","id":"u1","content":[{"type":"text","text":"Corrige o teste do AIE-244","text_elements":[]}]}}}"#,
        "\n",
        r#"{"timestamp":"2026-12-21T13:00:03.000Z","type":"event_msg","payload":{"type":"item_completed","item":{"type":"Reasoning","id":"r1"}}}"#,
        "\n",
        r#"{"timestamp":"2026-12-21T13:00:04.000Z","type":"event_msg","payload":{"type":"item_completed","item":{"type":"CommandExecution","id":"c1","command":["powershell.exe","-Command","cargo test -p x\ncargo fmt"],"status":"completed"}}}"#,
        "\n",
        r#"{"timestamp":"2026-12-21T13:00:05.000Z","type":"event_msg","payload":{"type":"item_completed","item":{"type":"FileChange","id":"f1","changes":{"C:\\Users\\usuario\\projeto\\src\\lib.rs":{"type":"update"}},"status":"completed"}}}"#,
        "\n",
        r#"{"timestamp":"2026-12-21T13:00:06.000Z","type":"event_msg","payload":{"type":"item_completed","item":{"type":"AgentMessage","id":"a1","content":[{"type":"Text","text":"Corrigi o teste."}],"phase":"final_answer"}}}"#,
        "\n",
        r#"{"timestamp":"2026-12-21T13:00:07.000Z","type":"event_msg","payload":{"type":"task_complete","turn_id":"t1"}}"#,
        "\n",
        r#"{"timestamp":"2026-12-21T13:05:00.000Z","type":"event_msg","payload":{"type":"item_completed","item":{"type":"UserMessage","id":"u2","content":[{"type":"text","text":"E agora?"},{"type":"localImage","path":"C:\\x.png"}]}}}"#,
        "\n"
    );

    fn reserva() -> DateTime<Utc> {
        Utc.with_ymd_and_hms(2020, 1, 1, 0, 0, 0).unwrap()
    }

    #[test]
    fn le_turnos_comandos_arquivos_e_datas() {
        let turnos = ler_transcript_codex(AMOSTRA, reserva());
        assert_eq!(turnos.len(), 2);
        assert_eq!(turnos[0].texto_usuario, "Corrige o teste do AIE-244");
        assert_eq!(
            turnos[0].inicio,
            Utc.with_ymd_and_hms(2026, 12, 21, 13, 0, 2).unwrap()
        );
        assert!(turnos[0].completo);
        assert_eq!(turnos[0].textos_assistente, vec!["Corrigi o teste."]);
        assert_eq!(turnos[0].comandos, vec!["cargo test -p x"]);
        assert_eq!(turnos[0].arquivos_modificados, vec!["lib.rs"]);
        assert_eq!(turnos[1].texto_usuario, "E agora?");
        assert_eq!(turnos[1].imagens, 1);
        assert!(!turnos[1].completo);
    }

    #[test]
    fn le_o_formato_antigo_de_user_message() {
        let texto = concat!(
            r#"{"timestamp":"2026-01-02T10:00:00Z","type":"event_msg","payload":{"type":"user_message","message":"pedido antigo"}}"#,
            "\n",
            r#"{"timestamp":"2026-01-02T10:00:01Z","type":"event_msg","payload":{"type":"agent_message","message":"resposta antiga"}}"#,
            "\n",
            r#"{"type":"event_msg","payload":{"type":"user_message","message":"sem data"}}"#,
            "\n"
        );
        let turnos = ler_transcript_codex(texto, reserva());
        assert_eq!(turnos.len(), 2);
        assert_eq!(turnos[0].texto_usuario, "pedido antigo");
        assert_eq!(turnos[0].textos_assistente, vec!["resposta antiga"]);
        assert!(turnos[0].completo);
        assert_eq!(turnos[1].inicio, reserva());
    }

    #[test]
    fn ignora_linhas_invalidas_e_resposta_sem_pedido() {
        let texto = "lixo\n{\"type\":\"event_msg\",\"payload\":{\"type\":\"item_completed\",\"item\":{\"type\":\"AgentMessage\",\"content\":[{\"text\":\"solto\"}]}}}\n";
        assert!(ler_transcript_codex(texto, reserva()).is_empty());
    }

    #[test]
    fn classifica_sessoes_interativas_e_nao_interativas() {
        let meta = ler_meta(AMOSTRA).unwrap();
        assert_eq!(
            meta.id.as_deref(),
            Some("01a00000-0000-7000-8000-000000000001")
        );
        assert_eq!(meta.cwd.as_deref(), Some(r"C:\Users\usuario\projeto"));
        assert!(!eh_nao_interativa_codex(&meta));

        let com = |source: &str, thread: &str| {
            let linha = format!(
                r#"{{"type":"session_meta","payload":{{"id":"x","source":{source},"thread_source":"{thread}"}}}}"#
            );
            eh_nao_interativa_codex(&ler_meta(&linha).unwrap())
        };
        assert!(!com(r#""cli""#, "user"));
        assert!(!com(r#""vscode""#, "voice_chat"));
        assert!(com(r#""exec""#, "user"));
        assert!(com(r#"{"subagent":{"thread_spawn":{}}}"#, "subagent"));
        assert!(com(r#""vscode""#, "agent_created_thread"));
        assert!(!eh_nao_interativa_codex(&MetaCodex::default()));
    }

    #[test]
    fn lista_rollouts_por_data_e_tira_o_id_do_nome() {
        let tmp = tempfile::tempdir().unwrap();
        let dia = tmp.path().join("2026").join("12").join("21");
        fs::create_dir_all(&dia).unwrap();
        let nome = "rollout-2026-12-21T10-00-00-01a00000-0000-7000-8000-000000000001.jsonl";
        fs::write(dia.join(nome), AMOSTRA).unwrap();
        fs::write(dia.join("outro.jsonl"), AMOSTRA).unwrap();
        fs::write(dia.join("rollout-quebrado.jsonl"), AMOSTRA).unwrap();
        let lista = listar_sessoes(tmp.path());
        assert_eq!(lista.len(), 1);
        assert_eq!(lista[0].id, "01a00000-0000-7000-8000-000000000001");
        assert_eq!(lista[0].transcript, dia.join(nome));
    }
}
