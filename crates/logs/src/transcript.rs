use chrono::{DateTime, Utc};
use regex::Regex;
use serde::Deserialize;
use std::sync::LazyLock;

use crate::imagens::{ImagemExtraida, OrigemImagem};

static RE_LINHA_MENSAGEM: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r#""type"\s*:\s*"(?:user|assistant|custom-title)""#).expect("regex valida")
});

static RE_SYSTEM_FECHADO: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(?s)<system-reminder>.*?</system-reminder>").expect("regex valida")
});

static RE_SYSTEM_ABERTO: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"(?s)<system-reminder>.*").expect("regex valida"));

static RE_IMAGEM: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"\[Image:.*?\]").expect("regex valida"));

static RE_QUOTE: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"^>(\s|$)").expect("regex valida"));

static RE_CMD_NOME: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"<command-name>\s*([^<]*?)\s*</command-name>").expect("regex valida")
});

static RE_CMD_ARGS: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"(?s)<command-args>(.*?)</command-args>").expect("regex valida"));

/// Representa um turno de conversa (solicitação do usuário e resposta do assistente).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Turno {
    pub inicio: DateTime<Utc>,
    pub texto_usuario: String,
    pub imagens: usize,
    pub textos_assistente: Vec<String>,
    pub arquivos_modificados: Vec<String>,
    pub comandos: Vec<String>,
    pub completo: bool,
    pub id_sessao: Option<String>,
}

/// Estado acumulado durante a análise incremental de transcripts.
#[derive(Default, Debug, Clone, PartialEq, Eq)]
pub struct EstadoTranscript {
    pub turnos: Vec<Turno>,
    pub cwd: Option<String>,
    pub titulo_customizado: Option<String>,
    pub ids_sessao: Vec<String>,
    pub entrypoint: Option<String>,
    pub prompt_source: Option<String>,
    pub turn_origin: Option<String>,
    pub resto: String,
}

/// Opções de configuração para o leitor de transcript.
#[derive(Default, Debug, Clone, PartialEq, Eq)]
pub struct OpcoesTranscript {
    pub incluir_sidechain: bool,
}

#[derive(Deserialize, Debug)]
struct LinhaBruta {
    #[serde(default, rename = "type")]
    tipo: Option<String>,
    #[serde(default)]
    timestamp: Option<String>,
    #[serde(default)]
    cwd: Option<String>,
    #[serde(default, rename = "sessionId")]
    session_id: Option<String>,
    #[serde(default, rename = "isSidechain")]
    is_sidechain: Option<bool>,
    #[serde(default, rename = "isMeta")]
    is_meta: Option<bool>,
    #[serde(default, rename = "isCompactSummary")]
    is_compact_summary: Option<bool>,
    #[serde(default, rename = "isVisibleInTranscriptOnly")]
    is_visible_in_transcript_only: Option<bool>,
    #[serde(default, rename = "customTitle")]
    custom_title: Option<String>,
    #[serde(default)]
    entrypoint: Option<String>,
    #[serde(default, rename = "promptSource")]
    prompt_source: Option<String>,
    #[serde(default, rename = "turnOrigin")]
    turn_origin: Option<String>,
    #[serde(default)]
    message: Option<MensagemBruta>,
}

#[derive(Deserialize, Debug)]
struct MensagemBruta {
    #[serde(default)]
    content: Option<serde_json::Value>,
    #[serde(default)]
    stop_reason: Option<String>,
}

/// Extrai o último segmento de um caminho estilo POSIX ou Windows.
pub fn nome_base(caminho: &str) -> String {
    let partes: Vec<&str> = caminho
        .split(['/', '\\'])
        .filter(|p| !p.is_empty())
        .collect();
    partes.last().copied().unwrap_or("").to_string()
}

/// Remove blocos <system-reminder>...</system-reminder> e blocos sem fechamento.
pub fn remover_blocos_sistema(texto: &str) -> String {
    if texto.is_empty() {
        return String::new();
    }
    let sem_fechado = RE_SYSTEM_FECHADO.replace_all(texto, "");
    let sem_aberto = RE_SYSTEM_ABERTO.replace_all(&sem_fechado, "");
    sem_aberto.trim().to_string()
}

/// Limpa o texto do usuário, removendo marcadores de anexo, citações e tags de imagem.
pub fn limpar_texto_usuario(bruto: &str) -> String {
    if bruto.is_empty() {
        return String::new();
    }
    let mut texto = bruto
        .trim()
        .replace("<!-- attach -->", "")
        .trim()
        .to_string();
    let linhas: Vec<&str> = texto.lines().collect();
    let linhas_nao_quote: Vec<&str> = linhas
        .iter()
        .copied()
        .filter(|l| !RE_QUOTE.is_match(l))
        .collect();
    if !linhas_nao_quote.is_empty() && linhas_nao_quote.iter().any(|l| !l.trim().is_empty()) {
        texto = linhas_nao_quote.join("\n").trim().to_string();
    }
    let sem_imagem = RE_IMAGEM.replace_all(&texto, "");
    sem_imagem.trim().to_string()
}

/// Extrai a representação em texto de um slash command no formato XML.
pub fn extrair_slash_command(texto: &str) -> Option<String> {
    let caps = RE_CMD_NOME.captures(texto)?;
    let nome = caps.get(1)?.as_str().trim();
    if nome.is_empty() {
        return None;
    }
    let args = RE_CMD_ARGS
        .captures(texto)
        .and_then(|c| c.get(1))
        .map(|m| m.as_str().trim())
        .unwrap_or("");
    let comando = if nome.starts_with('/') {
        nome.to_string()
    } else {
        format!("/{}", nome)
    };
    if !args.is_empty() {
        Some(format!("{} {}", comando, args))
    } else {
        Some(comando)
    }
}

fn parsear_timestamp(s: Option<&str>) -> DateTime<Utc> {
    if let Some(ts) = s {
        if let Ok(dt) = DateTime::parse_from_rfc3339(ts) {
            return dt.with_timezone(&Utc);
        }
    }
    Utc::now()
}

fn extrair_imagem_claude(item: &serde_json::Value, origem: OrigemImagem) -> Option<ImagemExtraida> {
    let source = item.get("source")?;
    let media_type = source.get("media_type").and_then(|v| v.as_str());
    let src_type = source.get("type").and_then(|v| v.as_str()).unwrap_or("");
    if src_type == "base64" || source.get("data").is_some() {
        let data = source.get("data").and_then(|v| v.as_str())?;
        return ImagemExtraida::de_base64(origem, data, media_type, None);
    }
    if src_type == "url" || src_type == "file" {
        let uri = source
            .get("url")
            .or_else(|| source.get("path"))
            .and_then(|v| v.as_str())?;
        return ImagemExtraida::de_uri(origem, uri, media_type);
    }
    None
}

fn extrair_imagens_tool_result(item: &serde_json::Value) -> Vec<ImagemExtraida> {
    let mut out = Vec::new();
    let Some(content) = item.get("content") else {
        return out;
    };
    if let Some(arr) = content.as_array() {
        for sub in arr {
            if sub.get("type").and_then(|v| v.as_str()) == Some("image") {
                if let Some(img) = extrair_imagem_claude(sub, OrigemImagem::Assistente) {
                    out.push(img);
                }
            }
        }
    }
    out
}

/// Analisa incrementalmente um pedaço (chunk) de linhas JSONL do transcript.
pub fn analisar_chunk(estado: &mut EstadoTranscript, chunk: &str, opcoes: &OpcoesTranscript) {
    analisar_chunk_interno(estado, None, chunk, opcoes);
}

fn analisar_chunk_interno(
    estado: &mut EstadoTranscript,
    mut imagens_por_turno: Option<&mut Vec<Vec<ImagemExtraida>>>,
    chunk: &str,
    opcoes: &OpcoesTranscript,
) {
    let combinado = format!("{}{}", estado.resto, chunk);
    estado.resto.clear();
    let termina_com_newline = combinado.ends_with('\n');
    let linhas: Vec<&str> = combinado.split('\n').collect();
    let total_linhas = linhas.len();

    for (idx, raw_line) in linhas.into_iter().enumerate() {
        let trimmed = raw_line.trim();
        if trimmed.is_empty() {
            continue;
        }
        let is_last = idx == total_linhas - 1 && !termina_com_newline;

        if !RE_LINHA_MENSAGEM.is_match(trimmed) {
            if is_last {
                estado.resto = raw_line.to_string();
            }
            continue;
        }

        let data: LinhaBruta = match serde_json::from_str(trimmed) {
            Ok(d) => d,
            Err(_) => {
                if is_last {
                    estado.resto = raw_line.to_string();
                }
                continue;
            }
        };

        if data.is_sidechain == Some(true) && !opcoes.incluir_sidechain {
            continue;
        }

        if let Some(ref sid) = data.session_id {
            if !sid.is_empty()
                && !opcoes.incluir_sidechain
                && data.is_sidechain != Some(true)
                && !estado.ids_sessao.iter().any(|s| s == sid)
            {
                estado.ids_sessao.push(sid.clone());
            }
        }

        if estado.cwd.is_none() {
            if let Some(ref c) = data.cwd {
                if !c.is_empty() {
                    estado.cwd = Some(c.clone());
                }
            }
        }

        if data.tipo.as_deref() == Some("custom-title") {
            if let Some(ref ct) = data.custom_title {
                let ctt = ct.trim();
                if !ctt.is_empty() {
                    estado.titulo_customizado = Some(ctt.to_string());
                }
            }
            continue;
        }

        if data.tipo.as_deref() == Some("user") {
            if data.is_compact_summary == Some(true)
                || data.is_visible_in_transcript_only == Some(true)
            {
                continue;
            }

            let mut tem_tool_result = false;
            let mut partes_texto: Vec<String> = Vec::new();
            let mut imagens = 0usize;
            let mut imagens_usuario: Vec<ImagemExtraida> = Vec::new();
            let mut imagens_tool: Vec<ImagemExtraida> = Vec::new();
            let mut raw = String::new();

            if let Some(ref msg) = data.message {
                if let Some(ref content) = msg.content {
                    if let Some(arr) = content.as_array() {
                        for item in arr {
                            let item_type = item.get("type").and_then(|v| v.as_str()).unwrap_or("");
                            if item_type == "tool_result" {
                                tem_tool_result = true;
                                if imagens_por_turno.is_some() {
                                    imagens_tool.extend(extrair_imagens_tool_result(item));
                                }
                            } else if item_type == "text" {
                                if let Some(txt) = item.get("text").and_then(|v| v.as_str()) {
                                    partes_texto.push(txt.to_string());
                                }
                            } else if item_type == "image" {
                                imagens += 1;
                                if imagens_por_turno.is_some() {
                                    if let Some(img) =
                                        extrair_imagem_claude(item, OrigemImagem::Usuario)
                                    {
                                        imagens_usuario.push(img);
                                    }
                                }
                            }
                        }
                        raw = partes_texto.join("\n").trim().to_string();
                    } else if let Some(s) = content.as_str() {
                        raw = s.trim().to_string();
                    }
                }
            }

            if tem_tool_result {
                if !imagens_tool.is_empty() {
                    if let Some(ref mut lista) = imagens_por_turno {
                        if let Some(ultimo_imgs) = lista.last_mut() {
                            ultimo_imgs.extend(imagens_tool);
                        }
                    }
                }
                continue;
            }

            raw = remover_blocos_sistema(&raw);
            imagens += RE_IMAGEM.find_iter(&raw).count();

            let mut cleaned = limpar_texto_usuario(&raw);
            if cleaned.starts_with("<task-notification>")
                || cleaned.starts_with("<local-command")
                || cleaned.starts_with("[Request interrupted")
            {
                continue;
            }

            if let Some(slash) = extrair_slash_command(&cleaned) {
                cleaned = slash.clone();
                raw = slash;
            }

            if data.is_meta == Some(true)
                || cleaned.contains("Base directory for this skill:")
                || raw.contains("Base directory for this skill:")
            {
                continue;
            }

            if cleaned.is_empty() && imagens == 0 && raw.is_empty() {
                continue;
            }

            // Registra metadados de entrada da primeira linha de usuário real
            if data.is_sidechain != Some(true) {
                if estado.entrypoint.is_none() {
                    if let Some(ref ep) = data.entrypoint {
                        if !ep.is_empty() {
                            estado.entrypoint = Some(ep.clone());
                        }
                    }
                }
                if estado.prompt_source.is_none() {
                    if let Some(ref ps) = data.prompt_source {
                        if !ps.is_empty() {
                            estado.prompt_source = Some(ps.clone());
                        }
                    }
                }
                if estado.turn_origin.is_none() {
                    if let Some(ref to) = data.turn_origin {
                        if !to.is_empty() {
                            estado.turn_origin = Some(to.clone());
                        }
                    }
                }
            }

            let data_dt = parsear_timestamp(data.timestamp.as_deref());

            let junta_com_anterior = if let Some(ultimo) = estado.turnos.last() {
                !ultimo.completo
                    && ultimo.textos_assistente.is_empty()
                    && ultimo.arquivos_modificados.is_empty()
                    && ultimo.comandos.is_empty()
            } else {
                false
            };

            if junta_com_anterior {
                if let Some(ultimo) = estado.turnos.last_mut() {
                    if !cleaned.is_empty() {
                        if ultimo.texto_usuario.is_empty() {
                            ultimo.texto_usuario = cleaned;
                        } else {
                            ultimo.texto_usuario.push('\n');
                            ultimo.texto_usuario.push_str(&cleaned);
                        }
                    }
                    ultimo.imagens += imagens;
                    if ultimo.id_sessao.is_none() {
                        ultimo.id_sessao = data.session_id.clone();
                    }
                }
                if let Some(ref mut lista) = imagens_por_turno {
                    if let Some(ultimo_imgs) = lista.last_mut() {
                        ultimo_imgs.extend(imagens_usuario);
                    }
                }
            } else {
                let novo_turno = Turno {
                    inicio: data_dt,
                    texto_usuario: cleaned,
                    imagens,
                    textos_assistente: Vec::new(),
                    arquivos_modificados: Vec::new(),
                    comandos: Vec::new(),
                    completo: false,
                    id_sessao: data.session_id.clone(),
                };
                estado.turnos.push(novo_turno);
                if let Some(ref mut lista) = imagens_por_turno {
                    lista.push(imagens_usuario);
                }
            }
        } else if data.tipo.as_deref() == Some("assistant") {
            let turno_idx = estado.turnos.len().checked_sub(1);
            if let Some(ultimo) = estado.turnos.last_mut() {
                if let Some(ref msg) = data.message {
                    if let Some(ref stop) = msg.stop_reason {
                        ultimo.completo = stop == "end_turn";
                    }
                    if let Some(ref content) = msg.content {
                        if let Some(arr) = content.as_array() {
                            for item in arr {
                                let item_type =
                                    item.get("type").and_then(|v| v.as_str()).unwrap_or("");
                                if item_type == "tool_use" {
                                    let name =
                                        item.get("name").and_then(|v| v.as_str()).unwrap_or("");
                                    let input = item.get("input").and_then(|v| v.as_object());
                                    if ["Write", "Edit", "replace_file_content", "write_to_file"]
                                        .contains(&name)
                                    {
                                        let target = input
                                            .and_then(|i| {
                                                i.get("file_path").and_then(|v| v.as_str()).or_else(
                                                    || i.get("TargetFile").and_then(|v| v.as_str()),
                                                )
                                            })
                                            .unwrap_or("");
                                        if !target.is_empty() {
                                            let fname = nome_base(target);
                                            if !fname.is_empty()
                                                && !ultimo.arquivos_modificados.contains(&fname)
                                            {
                                                ultimo.arquivos_modificados.push(fname);
                                            }
                                        }
                                    } else if ["Bash", "PowerShell", "run_command"].contains(&name)
                                    {
                                        let cmd = input
                                            .and_then(|i| {
                                                i.get("command").and_then(|v| v.as_str()).or_else(
                                                    || {
                                                        i.get("CommandLine")
                                                            .and_then(|v| v.as_str())
                                                    },
                                                )
                                            })
                                            .unwrap_or("");
                                        if !cmd.is_empty() {
                                            let primeira_linha =
                                                cmd.lines().next().unwrap_or("").trim();
                                            let curto: String =
                                                primeira_linha.chars().take(80).collect();
                                            if !curto.is_empty()
                                                && !ultimo.comandos.contains(&curto)
                                            {
                                                ultimo.comandos.push(curto);
                                            }
                                        }
                                    }
                                } else if item_type == "text" {
                                    let t = item
                                        .get("text")
                                        .and_then(|v| v.as_str())
                                        .unwrap_or("")
                                        .trim();
                                    if !t.is_empty() {
                                        ultimo.textos_assistente.push(t.to_string());
                                    }
                                } else if item_type == "image" {
                                    if let (Some(ref mut lista), Some(ti)) =
                                        (imagens_por_turno.as_deref_mut(), turno_idx)
                                    {
                                        if let Some(img) =
                                            extrair_imagem_claude(item, OrigemImagem::Assistente)
                                        {
                                            if let Some(v) = lista.get_mut(ti) {
                                                v.push(img);
                                            }
                                        }
                                    }
                                }
                            }
                        } else if let Some(s) = content.as_str() {
                            let t = s.trim();
                            if !t.is_empty() {
                                ultimo.textos_assistente.push(t.to_string());
                            }
                        }
                    }
                }
            }
        }
    }

    let total_turnos = estado.turnos.len();
    if total_turnos > 1 {
        for turno in &mut estado.turnos[..total_turnos - 1] {
            turno.completo = true;
        }
    }

    let manter: Vec<bool> = estado
        .turnos
        .iter()
        .map(|t| !t.texto_usuario.is_empty() || t.imagens > 0)
        .collect();
    let mut idx_t = 0usize;
    estado.turnos.retain(|_| {
        let m = manter[idx_t];
        idx_t += 1;
        m
    });
    if let Some(lista) = imagens_por_turno {
        let mut idx_i = 0usize;
        lista.retain(|_| {
            let m = idx_i < manter.len() && manter[idx_i];
            idx_i += 1;
            m
        });
    }
}

/// Analisa o texto completo de um transcript JSONL e devolve o estado resultante.
pub fn analisar_texto(texto: &str, opcoes: &OpcoesTranscript) -> EstadoTranscript {
    let mut estado = EstadoTranscript::default();
    analisar_chunk(&mut estado, texto, opcoes);
    estado
}

/// Analisa o transcript JSONL completo devolvendo o estado e as imagens extraídas por turno.
pub fn analisar_texto_completo(
    texto: &str,
    opcoes: &OpcoesTranscript,
) -> (EstadoTranscript, Vec<Vec<ImagemExtraida>>) {
    let mut estado = EstadoTranscript::default();
    let mut imagens_por_turno = Vec::new();
    analisar_chunk_interno(&mut estado, Some(&mut imagens_por_turno), texto, opcoes);
    (estado, imagens_por_turno)
}

#[cfg(test)]
mod testes {
    use super::*;
    use ai_ecosystem_index::exibicao_docx::base64;

    const PNG_1X1: &[u8] = &[
        0x89, b'P', b'N', b'G', 0x0d, 0x0a, 0x1a, 0x0a, 0x00, 0x00, 0x00, 0x0d, b'I', b'H', b'D',
        b'R', 0x00, 0x00, 0x00, 0x01, 0x00, 0x00, 0x00, 0x01, 0x08, 0x06, 0x00, 0x00, 0x00, 0x1f,
        0x15, 0xc4, 0x89, 0x00, 0x00, 0x00, 0x0a, b'I', b'D', b'A', b'T', 0x78, 0x9c, 0x63, 0x00,
        0x01, 0x00, 0x00, 0x05, 0x00, 0x01, 0x0d, 0x0a, 0x2d, 0xb4, 0x00, 0x00, 0x00, 0x00, b'I',
        b'E', b'N', b'D', 0xae, 0x42, 0x60, 0x82,
    ];

    #[test]
    fn extrai_imagens_do_usuario_e_do_tool_result_no_claude() {
        let jpeg = vec![0xff, 0xd8, 0xff, 0xe0, 0x00, 0x10, b'J', b'F', b'I', b'F'];
        let b64_png = base64(PNG_1X1);
        let b64_jpg = base64(&jpeg);

        let user_line = serde_json::json!({
            "type": "user",
            "timestamp": "2026-10-21T15:00:00.000Z",
            "sessionId": "s1",
            "message": {
                "role": "user",
                "content": [
                    { "type": "text", "text": "Veja o print" },
                    { "type": "image", "source": { "type": "base64", "media_type": "image/png", "data": b64_png } }
                ]
            }
        });
        let tool_use_line = serde_json::json!({
            "type": "assistant",
            "timestamp": "2026-10-21T15:00:05.000Z",
            "message": {
                "role": "assistant",
                "stop_reason": "tool_use",
                "content": [{ "type": "tool_use", "id": "t1", "name": "screenshot", "input": {} }]
            }
        });
        let tool_result_line = serde_json::json!({
            "type": "user",
            "timestamp": "2026-10-21T15:00:06.000Z",
            "message": {
                "role": "user",
                "content": [{
                    "type": "tool_result",
                    "tool_use_id": "t1",
                    "content": [
                        { "type": "image", "source": { "type": "base64", "media_type": "image/jpeg", "data": b64_jpg } }
                    ]
                }]
            }
        });
        let assistant_end = serde_json::json!({
            "type": "assistant",
            "timestamp": "2026-10-21T15:00:10.000Z",
            "message": {
                "role": "assistant",
                "stop_reason": "end_turn",
                "content": [{ "type": "text", "text": "Pronto." }]
            }
        });

        let jsonl = format!("{user_line}\n{tool_use_line}\n{tool_result_line}\n{assistant_end}\n");
        let (estado, imgs) = analisar_texto_completo(&jsonl, &OpcoesTranscript::default());
        assert_eq!(estado.turnos.len(), 1);
        assert_eq!(estado.turnos[0].imagens, 1);
        assert_eq!(imgs.len(), 1);
        assert_eq!(imgs[0].len(), 2);
        assert_eq!(imgs[0][0].origem, OrigemImagem::Usuario);
        assert_eq!(imgs[0][0].extensao, "png");
        assert_eq!(imgs[0][1].origem, OrigemImagem::Assistente);
        assert_eq!(imgs[0][1].extensao, "jpg");
    }
}
