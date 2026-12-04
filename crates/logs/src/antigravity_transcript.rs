//! Leitor do arquivo `transcript_full.jsonl` gerado pelo Antigravity.

use std::sync::LazyLock;

use chrono::{DateTime, Utc};
use regex::Regex;
use serde::Deserialize;

use crate::antigravity::registrar_chamada_tool;
use crate::imagens::{ImagemExtraida, OrigemImagem};
use crate::transcript::{limpar_texto_usuario, remover_blocos_sistema, Turno};

static RE_META_FECHADO: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(?s)<ADDITIONAL_METADATA>.*?</ADDITIONAL_METADATA>").expect("regex valida")
});
static RE_META_ABERTO: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"(?s)<ADDITIONAL_METADATA>.*").expect("regex valida"));
static RE_SETTINGS_FECHADO: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(?s)<USER_SETTINGS_CHANGE>.*?</USER_SETTINGS_CHANGE>").expect("regex valida")
});
static RE_SETTINGS_ABERTO: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"(?s)<USER_SETTINGS_CHANGE>.*").expect("regex valida"));
static RE_IMAGEM: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"\[Image:.*?\]").expect("regex valida"));

#[derive(Deserialize, Debug)]
struct MidiaTranscript {
    #[serde(default)]
    mime_type: Option<String>,
    #[serde(default)]
    uri: Option<String>,
    #[serde(default)]
    data: Option<String>,
}

#[derive(Deserialize, Debug)]
struct LinhaTranscriptFull {
    #[serde(default, rename = "type")]
    tipo: Option<String>,
    #[serde(default)]
    created_at: Option<String>,
    #[serde(default)]
    content: Option<serde_json::Value>,
    #[serde(default)]
    tool_calls: Option<Vec<ToolCallBruta>>,
    #[serde(default)]
    media: Option<Vec<MidiaTranscript>>,
    // O campo `thinking` nunca é lido nem armazenado.
}

#[derive(Deserialize, Debug)]
struct ToolCallBruta {
    #[serde(default)]
    name: Option<String>,
    #[serde(default)]
    args: Option<serde_json::Value>,
}

fn extrair_imagens_midia(
    lista: Option<&Vec<MidiaTranscript>>,
    origem: OrigemImagem,
) -> Vec<ImagemExtraida> {
    let Some(itens) = lista else {
        return Vec::new();
    };
    let mut out = Vec::new();
    for item in itens {
        let mime = item.mime_type.as_deref();
        if let Some(ref b64) = item.data {
            if let Some(img) = ImagemExtraida::de_base64(origem, b64, mime, None) {
                out.push(img);
                continue;
            }
        }
        if let Some(ref uri) = item.uri {
            if let Some(img) = ImagemExtraida::de_uri(origem, uri, mime) {
                out.push(img);
            }
        }
    }
    out
}

/// Texto do pedido da pessoa dentro de um `USER_INPUT` (sem metadados nem trocas de configuração).
/// Início do prompt que a busca com IA do app manda às CLIs (`como_texto` do crate da busca).
const MARCA_CHAMADA_DO_APP: &str = "### INSTRUÇÕES DO APP";

/// A conversa é uma chamada interna da busca com IA, e não uma conversa da pessoa: no Antigravity,
/// cada passo da busca abre uma conversa nova, que não entra na lista de sessões nem nos logs.
pub fn eh_chamada_do_app(turnos: &[Turno]) -> bool {
    turnos.first().is_some_and(|t| {
        t.texto_usuario
            .trim_start()
            .starts_with(MARCA_CHAMADA_DO_APP)
    })
}

/// O mesmo que [`eh_chamada_do_app`], olhando só o começo do transcript (a primeira linha pode
/// vir cortada, então não dá para interpretar o JSON).
pub fn comeco_de_chamada_do_app(prefixo: &str) -> bool {
    let primeira = prefixo.lines().next().unwrap_or_default();
    primeira
        .split_once("\"content\":\"")
        .is_some_and(|(_, conteudo)| {
            conteudo
                .strip_prefix("<USER_REQUEST>\\n")
                .unwrap_or(conteudo)
                .starts_with(MARCA_CHAMADA_DO_APP)
        })
}

pub fn extrair_pedido(conteudo: &str) -> String {
    let entre_marcas = if let Some(inicio_tag) = conteudo.find("<USER_REQUEST>") {
        let apos_inicio = &conteudo[inicio_tag + "<USER_REQUEST>".len()..];
        if let Some(fim_tag) = apos_inicio.find("</USER_REQUEST>") {
            &apos_inicio[..fim_tag]
        } else {
            apos_inicio
        }
    } else {
        conteudo
    };

    let sem_meta_1 = RE_META_FECHADO.replace_all(entre_marcas, "");
    let sem_meta_2 = RE_META_ABERTO.replace_all(&sem_meta_1, "");
    let sem_cfg_1 = RE_SETTINGS_FECHADO.replace_all(&sem_meta_2, "");
    let sem_cfg_2 = RE_SETTINGS_ABERTO.replace_all(&sem_cfg_1, "");
    sem_cfg_2
        .replace("<USER_REQUEST>", "")
        .replace("</USER_REQUEST>", "")
        .trim()
        .to_string()
}

fn parsear_created_at(ts: Option<&str>) -> DateTime<Utc> {
    if let Some(s) = ts {
        if let Ok(dt) = DateTime::parse_from_rfc3339(s.trim()) {
            return dt.with_timezone(&Utc);
        }
    }
    Utc::now()
}

/// Analisa o conteúdo de `transcript_full.jsonl` e devolve os turnos de conversa em ordem.
pub fn ler_transcript_full(texto: &str) -> Vec<Turno> {
    ler_transcript_full_com_imagens(texto).0
}

/// Analisa `transcript_full.jsonl` devolvendo os turnos e as imagens extraídas de usuário e agente.
pub fn ler_transcript_full_com_imagens(texto: &str) -> (Vec<Turno>, Vec<Vec<ImagemExtraida>>) {
    let sem_bom = texto.strip_prefix('\u{feff}').unwrap_or(texto);
    let mut turnos: Vec<Turno> = Vec::new();
    let mut imagens_por_turno: Vec<Vec<ImagemExtraida>> = Vec::new();

    for linha in sem_bom.lines() {
        let aparada = linha.trim();
        if aparada.is_empty() {
            continue;
        }
        let Ok(passo) = serde_json::from_str::<LinhaTranscriptFull>(aparada) else {
            continue;
        };

        match passo.tipo.as_deref() {
            Some("USER_INPUT") => {
                let conteudo = passo
                    .content
                    .as_ref()
                    .and_then(|v| v.as_str())
                    .unwrap_or("");
                let pedido = extrair_pedido(conteudo);
                let sem_sistema = remover_blocos_sistema(&pedido);
                let imagens_midia =
                    extrair_imagens_midia(passo.media.as_ref(), OrigemImagem::Usuario);
                let imagens = RE_IMAGEM
                    .find_iter(&sem_sistema)
                    .count()
                    .max(imagens_midia.len());
                let texto_usuario = limpar_texto_usuario(&sem_sistema);
                if texto_usuario.is_empty() && imagens == 0 {
                    continue;
                }

                turnos.push(Turno {
                    inicio: parsear_created_at(passo.created_at.as_deref()),
                    texto_usuario,
                    imagens,
                    textos_assistente: Vec::new(),
                    arquivos_modificados: Vec::new(),
                    comandos: Vec::new(),
                    completo: false,
                    id_sessao: None,
                });
                imagens_por_turno.push(imagens_midia);
            }
            Some("PLANNER_RESPONSE") => {
                let Some(ultimo) = turnos.last_mut() else {
                    continue;
                };
                let visivel = passo
                    .content
                    .as_ref()
                    .and_then(|v| v.as_str())
                    .map(str::trim)
                    .unwrap_or("");
                if !visivel.is_empty() {
                    ultimo.textos_assistente.push(visivel.to_string());
                }

                let chamadas = passo.tool_calls.unwrap_or_default();
                ultimo.completo = chamadas.is_empty();
                for chamada in chamadas {
                    let nome = chamada.name.as_deref().unwrap_or("");
                    if nome.is_empty() {
                        continue;
                    }
                    let args = chamada.args.unwrap_or(serde_json::Value::Null);
                    registrar_chamada_tool(ultimo, nome, &args);
                }

                let imgs = extrair_imagens_midia(passo.media.as_ref(), OrigemImagem::Assistente);
                if !imgs.is_empty() {
                    if let Some(ultimo_imgs) = imagens_por_turno.last_mut() {
                        ultimo_imgs.extend(imgs);
                    }
                }
            }
            _ => {
                let imgs = extrair_imagens_midia(passo.media.as_ref(), OrigemImagem::Assistente);
                if !imgs.is_empty() {
                    if let Some(ultimo_imgs) = imagens_por_turno.last_mut() {
                        ultimo_imgs.extend(imgs);
                    }
                }
            }
        }
    }

    let total = turnos.len();
    if total > 1 {
        for turno in &mut turnos[..total - 1] {
            turno.completo = true;
        }
    }

    (turnos, imagens_por_turno)
}

#[cfg(test)]
mod testes {
    use super::*;
    use std::fs;
    use tempfile::TempDir;

    const PNG_1X1: &[u8] = &[
        0x89, b'P', b'N', b'G', 0x0d, 0x0a, 0x1a, 0x0a, 0x00, 0x00, 0x00, 0x0d, b'I', b'H', b'D',
        b'R', 0x00, 0x00, 0x00, 0x01, 0x00, 0x00, 0x00, 0x01, 0x08, 0x06, 0x00, 0x00, 0x00, 0x1f,
        0x15, 0xc4, 0x89, 0x00, 0x00, 0x00, 0x0a, b'I', b'D', b'A', b'T', 0x78, 0x9c, 0x63, 0x00,
        0x01, 0x00, 0x00, 0x05, 0x00, 0x01, 0x0d, 0x0a, 0x2d, 0xb4, 0x00, 0x00, 0x00, 0x00, b'I',
        b'E', b'N', b'D', 0xae, 0x42, 0x60, 0x82,
    ];

    #[test]
    fn extrai_midia_de_usuario_e_generic_ignorando_audio() {
        let dir = TempDir::new().unwrap();
        let img_user = dir.path().join("user.png");
        let img_agent = dir.path().join("agent.jpg");
        let audio = dir.path().join("voz.wav");
        fs::write(&img_user, PNG_1X1).unwrap();
        fs::write(&img_agent, [0xff, 0xd8, 0xff, 0xe0, 0x00, 0x10]).unwrap();
        fs::write(&audio, b"RIFF....WAVE").unwrap();

        let jsonl = [
            serde_json::json!({
                "type": "USER_INPUT",
                "created_at": "2026-10-21T15:00:00.000Z",
                "content": "<USER_REQUEST>Analise este print</USER_REQUEST>",
                "media": [
                    { "mime_type": "image/png", "uri": img_user.to_str().unwrap() },
                    { "mime_type": "audio/wav", "uri": audio.to_str().unwrap() }
                ]
            }),
            serde_json::json!({
                "type": "GENERIC",
                "source": "MODEL",
                "created_at": "2026-10-21T15:00:05.000Z",
                "media": [
                    { "mime_type": "image/jpeg", "uri": format!("file:///{}", img_agent.to_string_lossy().replace('\\', "/")) }
                ]
            }),
            serde_json::json!({
                "type": "PLANNER_RESPONSE",
                "created_at": "2026-10-21T15:00:10.000Z",
                "content": "Analisei o print."
            }),
        ]
        .iter()
        .map(|v| format!("{v}\n"))
        .collect::<String>();

        let (turnos, imgs) = ler_transcript_full_com_imagens(&jsonl);
        assert_eq!(turnos.len(), 1);
        assert_eq!(turnos[0].imagens, 1);
        assert_eq!(imgs.len(), 1);
        assert_eq!(imgs[0].len(), 2);
        assert_eq!(imgs[0][0].origem, OrigemImagem::Usuario);
        assert_eq!(imgs[0][0].extensao, "png");
        assert_eq!(imgs[0][1].origem, OrigemImagem::Assistente);
        assert_eq!(imgs[0][1].extensao, "jpg");
    }
}

#[cfg(test)]
mod testes_chamada_do_app {
    use super::*;

    fn linha(pedido: &str) -> String {
        serde_json::json!({
            "step_index": 0, "source": "USER_EXPLICIT", "type": "USER_INPUT", "status": "DONE",
            "created_at": "2026-11-27T21:31:44Z",
            "content": format!("<USER_REQUEST>\n{pedido}\n</USER_REQUEST>"),
        })
        .to_string()
    }

    #[test]
    fn reconhece_so_a_chamada_da_busca_do_app() {
        let interna = linha("### INSTRUÇÕES DO APP\nVocê é a busca com IA");
        // `serde_json` ordena as chaves; o transcript real e este trazem "content" como texto.
        assert!(comeco_de_chamada_do_app(&interna));
        assert!(comeco_de_chamada_do_app(&interna[..interna.len() - 20]));
        assert!(eh_chamada_do_app(&ler_transcript_full(&interna)));

        for comum in [
            "Delete os registros do histórico do app",
            "O que são as INSTRUÇÕES DO APP?",
            "Explique este texto: ### INSTRUÇÕES DO APP",
        ] {
            let l = linha(comum);
            assert!(!comeco_de_chamada_do_app(&l), "{comum}");
            assert!(!eh_chamada_do_app(&ler_transcript_full(&l)), "{comum}");
        }
    }
}
