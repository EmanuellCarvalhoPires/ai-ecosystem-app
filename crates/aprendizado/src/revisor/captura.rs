//! Captura leve do Revisor em segundo plano (AIE-249), chamada pelo `crates/hook` nos eventos
//! `Stop` e `SessionEnd` dos agentes. Grava só um evento JSON atômico no spool do Revisor
//! (`<pasta_dados>\aprendizado\revisor\spool`), com os contadores de turnos e de chamadas de
//! ferramenta da sessão, sem prompt, sem resposta e sem chamar LLM.
//!
//! Os contadores são incrementais: o estado de cada sessão (`contadores\<id>.json`) guarda até
//! onde o transcript já foi lido, e cada `Stop` lê só o trecho novo (no máximo
//! [`LIMITE_LEITURA`] bytes), o que mantém o hook bem abaixo de 20 ms.

use std::fs::{self, File};
use std::io::{Read, Seek, SeekFrom};
use std::path::{Path, PathBuf};

use ai_ecosystem_core::pastas::gravar_atomico;
use chrono::{DateTime, SecondsFormat, Utc};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

use crate::config::pasta_aprendizado;

/// Pasta do Revisor dentro da pasta do módulo.
pub const PASTA_REVISOR: &str = "revisor";
/// Spool de eventos do Revisor.
pub const PASTA_SPOOL: &str = "spool";
/// Estado dos contadores por sessão.
pub const PASTA_CONTADORES: &str = "contadores";
/// Variável que marca os subprocessos do próprio Revisor: o hook não captura as sessões deles.
pub const VARIAVEL_REVISOR: &str = "AI_ECOSYSTEM_REVISOR";
/// Máximo de bytes novos do transcript lidos por evento.
pub const LIMITE_LEITURA: u64 = 4 * 1024 * 1024;

/// Evento de fim de sessão.
pub const EVENTO_FIM_SESSAO: &str = "SessionEnd";
/// Evento de fim de turno.
pub const EVENTO_STOP: &str = "Stop";
/// Evento de disparo manual (`/refine` e "Revisar agora").
pub const EVENTO_MANUAL: &str = "manual";

/// Padrões de chamada de ferramenta nos transcripts dos 4 agentes (JSONL compacto ou com espaço).
const PADROES_FERRAMENTA: &[&str] = &[
    "\"type\":\"tool_use\"",
    "\"type\": \"tool_use\"",
    "\"type\":\"function_call\"",
    "\"type\": \"function_call\"",
    "\"type\":\"custom_tool_call\"",
    "\"type\":\"local_shell_call\"",
    "\"toolCall\":",
];

/// Um evento do spool do Revisor.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct EventoRevisor {
    /// `Stop`, `SessionEnd` ou `manual`.
    pub evento: String,
    /// `claude`, `antigravity`, `codex` ou `grok`.
    pub agente: String,
    pub sessao: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cwd: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub transcript_path: Option<String>,
    /// Momento do evento (RFC 3339 com milissegundos, UTC).
    pub recebido_em: String,
    /// Momento do primeiro evento acumulado (só nos eventos já coalescidos).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub primeiro_em: Option<String>,
    /// Turnos acumulados da sessão (um por `Stop`).
    #[serde(default)]
    pub turnos: u64,
    /// Chamadas de ferramenta acumuladas da sessão.
    #[serde(default)]
    pub ferramentas: u64,
    #[serde(default)]
    pub fim_sessao: bool,
    #[serde(default)]
    pub manual: bool,
}

#[derive(Debug, Default, Serialize, Deserialize)]
struct Contadores {
    #[serde(default)]
    offset: u64,
    #[serde(default)]
    turnos: u64,
    #[serde(default)]
    ferramentas: u64,
    #[serde(default)]
    transcript: Option<String>,
}

/// Pasta do Revisor (`<pasta_dados>\aprendizado\revisor`).
pub fn pasta_revisor(pasta_dados: &Path) -> PathBuf {
    pasta_aprendizado(pasta_dados).join(PASTA_REVISOR)
}

/// Spool do Revisor (`<pasta_dados>\aprendizado\revisor\spool`).
pub fn pasta_spool(pasta_dados: &Path) -> PathBuf {
    pasta_revisor(pasta_dados).join(PASTA_SPOOL)
}

/// Chave estável de uma sessão (`agente/sessão`).
pub fn chave_sessao(agente: &str, sessao: &str) -> String {
    format!("{agente}/{sessao}")
}

fn id_arquivo(agente: &str, sessao: &str) -> String {
    let hash = hex::encode(Sha256::digest(chave_sessao(agente, sessao).as_bytes()));
    hash[..24].to_string()
}

/// Momento em RFC 3339 com milissegundos.
pub fn momento(instante: DateTime<Utc>) -> String {
    instante.to_rfc3339_opts(SecondsFormat::Millis, true)
}

/// Lê um momento RFC 3339.
pub fn ler_momento(texto: &str) -> Option<DateTime<Utc>> {
    DateTime::parse_from_rfc3339(texto.trim())
        .ok()
        .map(|d| d.with_timezone(&Utc))
}

/// Normaliza o nome do agente para o spool.
pub fn normalizar_agente(texto: &str) -> String {
    let t = texto.trim().to_lowercase();
    if t.contains("antigravity") || t.contains("gemini") || t == "agy" {
        "antigravity".to_string()
    } else if t.contains("codex") {
        "codex".to_string()
    } else if t.contains("grok") || t.contains("cursor") {
        "grok".to_string()
    } else {
        "claude".to_string()
    }
}

/// Grava um evento no spool de forma atômica (`<15 dígitos ms>-<6 hex>.json`).
pub fn gravar_evento(pasta_spool: &Path, evento: &EventoRevisor) -> Option<PathBuf> {
    let ms = ler_momento(&evento.recebido_em)
        .unwrap_or_else(Utc::now)
        .timestamp_millis()
        .max(0);
    let bytes = serde_json::to_vec(evento).ok()?;
    for _ in 0..8 {
        let sufixo = &uuid::Uuid::new_v4().simple().to_string()[..6];
        let destino = pasta_spool.join(format!("{ms:015}-{sufixo}.json"));
        if destino.exists() {
            continue;
        }
        return gravar_atomico(&destino, &bytes).ok().map(|_| destino);
    }
    None
}

/// Conta chamadas de ferramenta num trecho de transcript.
pub fn contar_ferramentas(texto: &str) -> u64 {
    PADROES_FERRAMENTA
        .iter()
        .map(|p| texto.matches(p).count() as u64)
        .sum()
}

/// Lê só os bytes novos do transcript (até a última quebra de linha) e devolve o novo offset e
/// as chamadas de ferramenta achadas.
fn ler_trecho_novo(caminho: &Path, offset: u64) -> Option<(u64, u64)> {
    let mut arquivo = File::open(caminho).ok()?;
    let tamanho = arquivo.metadata().ok()?.len();
    let mut inicio = if tamanho < offset { 0 } else { offset };
    if tamanho - inicio > LIMITE_LEITURA {
        inicio = tamanho - LIMITE_LEITURA;
    }
    if tamanho == inicio {
        return Some((inicio, 0));
    }
    arquivo.seek(SeekFrom::Start(inicio)).ok()?;
    let mut bytes = Vec::with_capacity((tamanho - inicio) as usize);
    arquivo
        .take(tamanho - inicio)
        .read_to_end(&mut bytes)
        .ok()?;
    let ate = bytes.iter().rposition(|b| *b == b'\n').map(|p| p + 1)?;
    let texto = String::from_utf8_lossy(&bytes[..ate]);
    Some((inicio + ate as u64, contar_ferramentas(&texto)))
}

/// Dados de um evento recebido pelo hook.
#[derive(Debug, Clone, Default)]
pub struct Captura<'a> {
    /// `claude`, `antigravity`, `codex` ou `grok`.
    pub agente: &'a str,
    /// `Stop` ou `SessionEnd`.
    pub evento: &'a str,
    pub sessao: &'a str,
    pub cwd: Option<&'a str>,
    pub transcript_path: Option<&'a str>,
}

/// Verdadeiro quando o processo atual é um subprocesso do próprio Revisor.
pub fn dentro_do_revisor() -> bool {
    std::env::var_os(VARIAVEL_REVISOR).is_some_and(|v| !v.is_empty())
}

/// Atualiza os contadores da sessão e grava o evento no spool do Revisor. Nunca falha de forma
/// visível: qualquer erro só deixa de gravar. Devolve o caminho do evento gravado.
pub fn capturar(pasta_dados: &Path, captura: &Captura<'_>) -> Option<PathBuf> {
    if dentro_do_revisor() {
        return None;
    }
    let sessao = captura.sessao.trim();
    if sessao.is_empty() || sessao.len() > 300 {
        return None;
    }
    let fim_sessao = captura.evento == EVENTO_FIM_SESSAO;
    if captura.evento != EVENTO_STOP && !fim_sessao {
        return None;
    }
    let agente = normalizar_agente(captura.agente);
    let revisor = pasta_revisor(pasta_dados);
    let arquivo_contadores = revisor
        .join(PASTA_CONTADORES)
        .join(format!("{}.json", id_arquivo(&agente, sessao)));
    let mut contadores: Contadores = fs::read(&arquivo_contadores)
        .ok()
        .and_then(|b| serde_json::from_slice(&b).ok())
        .unwrap_or_default();
    if captura.evento == EVENTO_STOP {
        contadores.turnos += 1;
    }
    if let Some(transcript) = captura.transcript_path.filter(|t| !t.trim().is_empty()) {
        if contadores.transcript.as_deref() != Some(transcript) {
            contadores.offset = 0;
            contadores.transcript = Some(transcript.to_string());
        }
        if let Some((offset, achadas)) = ler_trecho_novo(Path::new(transcript), contadores.offset) {
            contadores.offset = offset;
            contadores.ferramentas += achadas;
        }
    }
    if let Ok(bytes) = serde_json::to_vec(&contadores) {
        let _ = gravar_atomico(&arquivo_contadores, &bytes);
    }
    let evento = EventoRevisor {
        evento: captura.evento.to_string(),
        agente,
        sessao: sessao.to_string(),
        cwd: captura
            .cwd
            .filter(|c| !c.trim().is_empty())
            .map(str::to_string),
        transcript_path: contadores.transcript.clone(),
        recebido_em: momento(Utc::now()),
        primeiro_em: None,
        turnos: contadores.turnos,
        ferramentas: contadores.ferramentas,
        fim_sessao,
        manual: false,
    };
    gravar_evento(&revisor.join(PASTA_SPOOL), &evento)
}

/// Apaga o estado dos contadores de uma sessão encerrada (chamado pelo Revisor).
pub fn esquecer_contadores(pasta_dados: &Path, agente: &str, sessao: &str) {
    let arquivo = pasta_revisor(pasta_dados)
        .join(PASTA_CONTADORES)
        .join(format!("{}.json", id_arquivo(agente, sessao)));
    let _ = fs::remove_file(arquivo);
}

#[cfg(test)]
mod testes {
    use super::*;
    use std::io::Write;
    use std::time::Instant;

    fn ler_spool(dados: &Path) -> Vec<EventoRevisor> {
        let mut lista: Vec<(String, EventoRevisor)> = fs::read_dir(pasta_spool(dados))
            .map(|l| {
                l.filter_map(|e| e.ok())
                    .map(|e| {
                        let nome = e.file_name().to_string_lossy().into_owned();
                        let ev = serde_json::from_slice(&fs::read(e.path()).unwrap()).unwrap();
                        (nome, ev)
                    })
                    .collect()
            })
            .unwrap_or_default();
        lista.sort_by(|a, b| a.0.cmp(&b.0));
        lista.into_iter().map(|(_, e)| e).collect()
    }

    #[test]
    fn conta_turnos_e_ferramentas_de_forma_incremental() {
        let dados = tempfile::tempdir().unwrap();
        let transcript = dados.path().join("t.jsonl");
        fs::write(
            &transcript,
            "{\"type\":\"user\",\"message\":\"oi\"}\n{\"type\":\"assistant\",\"content\":[{\"type\":\"tool_use\",\"name\":\"Read\"},{\"type\":\"tool_use\",\"name\":\"Grep\"}]}\n",
        )
        .unwrap();
        let t = transcript.display().to_string();
        let cap = Captura {
            agente: "claude",
            evento: EVENTO_STOP,
            sessao: "s1",
            cwd: Some("C:/Dev/app"),
            transcript_path: Some(&t),
        };
        assert!(capturar(dados.path(), &cap).is_some());
        // Linha nova e uma linha ainda incompleta (não conta até ter a quebra).
        let mut f = fs::OpenOptions::new()
            .append(true)
            .open(&transcript)
            .unwrap();
        f.write_all(b"{\"type\":\"function_call\",\"name\":\"x\"}\n{\"type\":\"tool_use\"")
            .unwrap();
        drop(f);
        assert!(capturar(dados.path(), &cap).is_some());
        let eventos = ler_spool(dados.path());
        assert_eq!(eventos.len(), 2);
        assert_eq!((eventos[0].turnos, eventos[0].ferramentas), (1, 2));
        assert_eq!((eventos[1].turnos, eventos[1].ferramentas), (2, 3));
        assert_eq!(eventos[1].cwd.as_deref(), Some("C:/Dev/app"));
        // Sem prompt nem resposta no spool.
        let bruto: String = fs::read_dir(pasta_spool(dados.path()))
            .unwrap()
            .map(|e| fs::read_to_string(e.unwrap().path()).unwrap())
            .collect();
        assert!(!bruto.contains("oi"));
    }

    #[test]
    fn session_end_marca_fim_sem_somar_turno_e_ignora_outros_eventos() {
        let dados = tempfile::tempdir().unwrap();
        let mut cap = Captura {
            agente: "Codex",
            evento: EVENTO_FIM_SESSAO,
            sessao: "s2",
            ..Default::default()
        };
        capturar(dados.path(), &cap).unwrap();
        cap.evento = "PreToolUse";
        assert!(capturar(dados.path(), &cap).is_none());
        cap.evento = EVENTO_STOP;
        cap.sessao = "  ";
        assert!(capturar(dados.path(), &cap).is_none());
        let eventos = ler_spool(dados.path());
        assert_eq!(eventos.len(), 1);
        assert!(eventos[0].fim_sessao);
        assert_eq!(eventos[0].turnos, 0);
        assert_eq!(eventos[0].agente, "codex");
    }

    #[test]
    fn captura_de_transcript_grande_fica_abaixo_de_20_ms() {
        let dados = tempfile::tempdir().unwrap();
        let transcript = dados.path().join("grande.jsonl");
        let linha = "{\"type\":\"assistant\",\"message\":{\"content\":[{\"type\":\"tool_use\",\"name\":\"Read\",\"input\":{\"file_path\":\"C:/x\"}}]}}\n";
        fs::write(&transcript, linha.repeat(20_000)).unwrap();
        let t = transcript.display().to_string();
        let cap = Captura {
            agente: "claude",
            evento: EVENTO_STOP,
            sessao: "grande",
            cwd: None,
            transcript_path: Some(&t),
        };
        // Primeira leitura (transcript inteiro, ~2 MB) e a incremental seguinte.
        capturar(dados.path(), &cap).unwrap();
        let inicio = Instant::now();
        capturar(dados.path(), &cap).unwrap();
        let incremental = inicio.elapsed();
        assert!(
            incremental.as_millis() < 20,
            "captura incremental levou {incremental:?}"
        );
        let eventos = ler_spool(dados.path());
        assert_eq!(eventos.last().unwrap().ferramentas, 20_000);
    }
}
