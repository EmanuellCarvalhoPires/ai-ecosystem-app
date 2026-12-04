//! Spool de eventos gravados pelos hooks e consumidos pelo Log Manager.
//!
//! Cada evento é gravado de forma atômica em `<pasta_dados>\logs\spool\<15 dígitos>-<3 bytes hex>.json`
//! (sem o texto do prompt) e consumido em ordem alfabética, descartando entradas ilegíveis ou com mais de 3 dias.

use std::fs;
use std::path::{Path, PathBuf};

use chrono::{DateTime, Duration, SecondsFormat, Utc};
use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::cripto::bytes_aleatorios;
use crate::erros::{ErroNucleo, Resultado};
use crate::pastas::{garantir_pasta, gravar_atomico};

/// Idade máxima de um evento no spool antes de ser descartado (3 dias).
const IDADE_MAXIMA_DIAS: i64 = 3;

/// Evento mínimo depositado no spool pelo hook (sem prompt).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct EventoSpool {
    pub evento: String,
    pub sessao: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cwd: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub transcript_path: Option<String>,
    pub recebido_em: String,
    /// Agente que gravou o evento (`grok` para o Grok Build). Ausente: Claude Code.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub agente: Option<String>,
}

fn campo_nao_vazio(mapa: &serde_json::Map<String, Value>, chave: &str) -> Option<String> {
    mapa.get(chave)
        .and_then(Value::as_str)
        .filter(|s| !s.trim().is_empty())
        .map(str::to_string)
}

fn parsear_instante(texto: &str) -> Option<DateTime<Utc>> {
    let limpo = texto.trim();
    if let Ok(dt) = DateTime::parse_from_rfc3339(limpo) {
        return Some(dt.with_timezone(&Utc));
    }
    limpo
        .parse::<i64>()
        .ok()
        .and_then(DateTime::from_timestamp_millis)
}

/// Constrói um `EventoSpool` a partir do JSON recebido no stdin do hook.
///
/// Aceita `evento` ou `hook_event_name`, `sessao` ou `session_id`, `cwd` e `transcript_path`.
/// Nunca copia o campo `prompt`.
pub fn de_entrada_do_hook(entrada: &Value) -> Option<EventoSpool> {
    let obj = entrada.as_object()?;
    let evento =
        campo_nao_vazio(obj, "evento").or_else(|| campo_nao_vazio(obj, "hook_event_name"))?;
    let sessao = campo_nao_vazio(obj, "sessao").or_else(|| campo_nao_vazio(obj, "session_id"))?;
    Some(EventoSpool {
        evento,
        sessao,
        cwd: campo_nao_vazio(obj, "cwd"),
        transcript_path: campo_nao_vazio(obj, "transcript_path"),
        recebido_em: Utc::now().to_rfc3339_opts(SecondsFormat::Millis, true),
        agente: campo_nao_vazio(obj, "agente"),
    })
}

fn nome_arquivo_evento(ms: i64) -> String {
    let sufixo = hex::encode(bytes_aleatorios(3));
    format!("{ms:015}-{sufixo}.json")
}

/// Grava um evento no spool usando escrita atômica (`<nome>.tmp` seguido de rename).
pub fn gravar_evento(pasta_spool: &Path, evento: &EventoSpool) -> Resultado<PathBuf> {
    garantir_pasta(pasta_spool)?;
    let ms = parsear_instante(&evento.recebido_em)
        .unwrap_or_else(Utc::now)
        .timestamp_millis()
        .max(0);
    let mut destino = pasta_spool.join(nome_arquivo_evento(ms));
    for _ in 0..8 {
        if !destino.exists() {
            break;
        }
        destino = pasta_spool.join(nome_arquivo_evento(ms));
    }
    let bytes = serde_json::to_vec(evento).map_err(|e| ErroNucleo::ConfigInvalida {
        caminho: destino.clone(),
        detalhe: e.to_string(),
    })?;
    gravar_atomico(&destino, &bytes)?;
    Ok(destino)
}

/// Lê e apaga os arquivos `.json` do spool em ordem alfabética.
///
/// Ignora arquivos `.tmp` e descarta entradas ilegíveis ou com mais de 3 dias em relação a `agora`.
pub fn consumir(pasta_spool: &Path, agora: DateTime<Utc>) -> Vec<EventoSpool> {
    let Ok(entradas) = fs::read_dir(pasta_spool) else {
        return Vec::new();
    };
    let mut arquivos: Vec<(String, PathBuf)> = entradas
        .filter_map(|e| e.ok())
        .filter(|e| e.file_type().is_ok_and(|t| t.is_file()))
        .filter_map(|e| {
            let nome = e.file_name().to_string_lossy().into_owned();
            if nome.ends_with(".json") {
                Some((nome, e.path()))
            } else {
                None
            }
        })
        .collect();
    arquivos.sort_by(|a, b| a.0.cmp(&b.0));

    let limite = Duration::days(IDADE_MAXIMA_DIAS);
    let mut eventos = Vec::new();
    for (_, caminho) in arquivos {
        let lido = fs::read(&caminho);
        let _ = fs::remove_file(&caminho);
        let Ok(bytes) = lido else {
            continue;
        };
        let Ok(texto) = std::str::from_utf8(&bytes) else {
            continue;
        };
        let limpo = texto.strip_prefix('\u{feff}').unwrap_or(texto);
        let Ok(ev) = serde_json::from_str::<EventoSpool>(limpo) else {
            continue;
        };
        if ev.evento.trim().is_empty() || ev.sessao.trim().is_empty() {
            continue;
        }
        let Some(instante) = parsear_instante(&ev.recebido_em) else {
            continue;
        };
        if agora.signed_duration_since(instante) > limite {
            continue;
        }
        eventos.push(ev);
    }
    eventos
}

/// Pasta do uso de tokens que o Grok Build informa no `stop` (um `.jsonl` por conversa).
///
/// O transcript do Grok Build não guarda tokens; o hook guarda aqui o que o `stop` traz para o
/// relatório de uso ler depois. Nunca guarda o prompt.
pub fn pasta_uso_grok(pasta_dados: &Path) -> PathBuf {
    pasta_dados.join(crate::pastas::PASTA_LOGS).join("uso-grok")
}

/// Uso de tokens de um turno do Grok Build, como o `stop` informa.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct UsoGrok {
    pub momento: String,
    #[serde(default)]
    pub entrada: i64,
    #[serde(default)]
    pub saida: i64,
    #[serde(default)]
    pub cache_leitura: i64,
    #[serde(default)]
    pub cache_escrita: i64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub modelo: Option<String>,
}

fn conversa_valida(id: &str) -> bool {
    !id.is_empty()
        && id.len() <= 200
        && id
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_')
}

/// Acrescenta o uso de tokens do `stop` do Grok Build ao arquivo da conversa. Sem nenhum campo de
/// tokens, ou com id estranho, não grava nada.
pub fn registrar_uso_grok(pasta_dados: &Path, entrada: &Value) -> Resultado<bool> {
    let Some(conversa) = entrada
        .get("conversation_id")
        .or_else(|| entrada.get("session_id"))
        .and_then(Value::as_str)
        .filter(|c| conversa_valida(c))
    else {
        return Ok(false);
    };
    let numero = |chave: &str| entrada.get(chave).and_then(Value::as_i64);
    let campos = [
        numero("input_tokens"),
        numero("output_tokens"),
        numero("cache_read_tokens"),
        numero("cache_write_tokens"),
    ];
    if campos.iter().all(Option::is_none) {
        return Ok(false);
    }
    let uso = UsoGrok {
        momento: Utc::now().to_rfc3339_opts(SecondsFormat::Millis, true),
        entrada: campos[0].unwrap_or(0),
        saida: campos[1].unwrap_or(0),
        cache_leitura: campos[2].unwrap_or(0),
        cache_escrita: campos[3].unwrap_or(0),
        modelo: entrada
            .get("model")
            .and_then(Value::as_str)
            .filter(|m| !m.trim().is_empty())
            .map(str::to_string),
    };
    let pasta = pasta_uso_grok(pasta_dados);
    garantir_pasta(&pasta)?;
    let arquivo = pasta.join(format!("{conversa}.jsonl"));
    let mut linha = serde_json::to_string(&uso).map_err(|e| ErroNucleo::ConfigInvalida {
        caminho: arquivo.clone(),
        detalhe: e.to_string(),
    })?;
    linha.push('\n');
    use std::io::Write;
    fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(&arquivo)
        .and_then(|mut a| a.write_all(linha.as_bytes()))
        .map_err(|e| ErroNucleo::Arquivo {
            caminho: arquivo,
            origem: e,
        })?;
    Ok(true)
}

/// Lê o uso de tokens guardado para uma conversa do Grok Build, na ordem em que chegou.
pub fn ler_uso_grok(pasta_dados: &Path, conversa: &str) -> Vec<UsoGrok> {
    if !conversa_valida(conversa) {
        return Vec::new();
    }
    let Ok(texto) =
        fs::read_to_string(pasta_uso_grok(pasta_dados).join(format!("{conversa}.jsonl")))
    else {
        return Vec::new();
    };
    texto
        .lines()
        .filter_map(|l| serde_json::from_str::<UsoGrok>(l.trim()).ok())
        .collect()
}

#[cfg(test)]
mod testes {
    use super::*;
    use chrono::TimeZone;
    use serde_json::json;

    #[test]
    fn uso_do_grok_acumula_por_conversa_e_ignora_sem_tokens() {
        let dados = tempfile::tempdir().unwrap();
        let stop = json!({"hook_event_name":"stop","conversation_id":"abc-1","input_tokens":10,
            "output_tokens":2,"cache_read_tokens":300,"cache_write_tokens":4,"model":"grok-x",
            "prompt":"nao deve ir"});
        assert!(registrar_uso_grok(dados.path(), &stop).unwrap());
        assert!(registrar_uso_grok(dados.path(), &stop).unwrap());
        assert!(!registrar_uso_grok(dados.path(), &json!({"conversation_id":"abc-1"})).unwrap());
        assert!(!registrar_uso_grok(
            dados.path(),
            &json!({"conversation_id":"../x","input_tokens":1})
        )
        .unwrap());
        let usos = ler_uso_grok(dados.path(), "abc-1");
        assert_eq!(usos.len(), 2);
        assert_eq!(usos[0].entrada, 10);
        assert_eq!(usos[0].cache_leitura, 300);
        assert_eq!(usos[0].modelo.as_deref(), Some("grok-x"));
        let bruto = fs::read_to_string(pasta_uso_grok(dados.path()).join("abc-1.jsonl")).unwrap();
        assert!(!bruto.contains("nao deve ir"));
        assert!(ler_uso_grok(dados.path(), "../x").is_empty());
    }

    fn evento_em(sessao: &str, evento: &str, instante: DateTime<Utc>) -> EventoSpool {
        EventoSpool {
            evento: evento.to_string(),
            sessao: sessao.to_string(),
            cwd: Some("C:/Dev/projeto".to_string()),
            transcript_path: Some("C:/Dev/t.jsonl".to_string()),
            recebido_em: instante.to_rfc3339_opts(SecondsFormat::Millis, true),
            agente: None,
        }
    }

    #[test]
    fn spool_grava_e_le_em_ordem() {
        let pasta = tempfile::tempdir().unwrap();
        let spool = crate::pastas::pasta_spool(pasta.path());
        let t1 = Utc.with_ymd_and_hms(2026, 11, 15, 10, 0, 0).unwrap();
        let t2 = Utc.with_ymd_and_hms(2026, 11, 15, 10, 0, 1).unwrap();
        let t3 = Utc.with_ymd_and_hms(2026, 11, 15, 10, 0, 2).unwrap();

        let e1 = evento_em("s1", "Stop", t1);
        let e2 = evento_em("s2", "Stop", t2);
        let e3 = evento_em("s3", "SessionEnd", t3);

        // Grava fora de ordem cronológica para comprovar ordenação pelo nome do arquivo.
        gravar_evento(&spool, &e2).unwrap();
        gravar_evento(&spool, &e3).unwrap();
        gravar_evento(&spool, &e1).unwrap();

        let lidos = consumir(&spool, t3 + Duration::seconds(5));
        assert_eq!(lidos, vec![e1, e2, e3]);
        assert_eq!(fs::read_dir(&spool).unwrap().count(), 0);
    }

    #[test]
    fn spool_descarta_antigo() {
        let pasta = tempfile::tempdir().unwrap();
        let spool = crate::pastas::pasta_spool(pasta.path());
        let agora = Utc.with_ymd_and_hms(2026, 11, 15, 12, 0, 0).unwrap();
        let antigo = evento_em(
            "antiga",
            "Stop",
            agora - Duration::days(3) - Duration::seconds(1),
        );
        let limite_exato = evento_em("limite", "Stop", agora - Duration::days(3));
        let recente = evento_em("recente", "SessionEnd", agora - Duration::hours(2));

        gravar_evento(&spool, &antigo).unwrap();
        gravar_evento(&spool, &limite_exato).unwrap();
        gravar_evento(&spool, &recente).unwrap();
        // Arquivo ilegível deve ser descartado e removido; .tmp deve ser ignorado e mantido.
        fs::write(spool.join("999999999999999-aaaaaa.json"), b"{ quebrado").unwrap();
        let arquivo_tmp = spool.join("000000000000001-bbbbbb.json.tmp");
        fs::write(&arquivo_tmp, b"em andamento").unwrap();

        let lidos = consumir(&spool, agora);
        assert_eq!(lidos, vec![limite_exato, recente]);
        assert!(arquivo_tmp.exists());
        assert!(!spool.join("999999999999999-aaaaaa.json").exists());
    }

    #[test]
    fn spool_atomico_sem_tmp() {
        let pasta = tempfile::tempdir().unwrap();
        let spool = crate::pastas::pasta_spool(pasta.path());
        let entrada = json!({
            "hook_event_name": "Stop",
            "session_id": "sess-1",
            "cwd": "C:/Dev/app",
            "transcript_path": "C:/Dev/sess-1.jsonl",
            "prompt": "texto confidencial que não pode ir para o spool"
        });
        let evento = de_entrada_do_hook(&entrada).unwrap();
        let arquivo = gravar_evento(&spool, &evento).unwrap();

        assert!(arquivo.is_file());
        let nome = arquivo.file_name().unwrap().to_string_lossy();
        let (prefixo, resto) = nome.split_once('-').unwrap();
        assert_eq!(prefixo.len(), 15);
        assert!(prefixo.chars().all(|c| c.is_ascii_digit()));
        let hex_sufixo = resto.strip_suffix(".json").unwrap();
        assert_eq!(hex_sufixo.len(), 6);
        assert!(hex_sufixo.chars().all(|c| c.is_ascii_hexdigit()));

        let conteudo = fs::read_to_string(&arquivo).unwrap();
        assert!(!conteudo.contains("prompt"));
        assert!(!conteudo.contains("confidencial"));

        let restantes: Vec<_> = fs::read_dir(&spool)
            .unwrap()
            .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
            .collect();
        assert_eq!(restantes, vec![nome.into_owned()]);
    }
}
