//! Decodificação de passos Protobuf e metadados das conversas do Antigravity (Gemini).

use std::sync::LazyLock;

use chrono::{DateTime, Utc};
use regex::Regex;

use crate::imagens::{ImagemExtraida, OrigemImagem};
use crate::protobuf::{obter_pb, segundos_pb, texto_pb, todos_pb};
use crate::titulo::decodificar_uri;
use crate::transcript::{limpar_texto_usuario, nome_base, remover_blocos_sistema, Turno};

/// Tipo de passo correspondente à mensagem do usuário no banco `.db`.
pub const PASSO_USUARIO: i64 = 14;
/// Tipo de passo correspondente à resposta do modelo no banco `.db`.
pub const PASSO_MODELO: i64 = 15;
/// Tipo de passo correspondente à execução de ferramentas no banco `.db`.
pub const PASSO_FERRAMENTA: i64 = 132;

const FERRAMENTAS_ARQUIVO: &[&str] = &[
    "write_to_file",
    "replace_file_content",
    "multi_replace_file_content",
    "edit_file",
    "write_file",
];
const FERRAMENTAS_COMANDO: &[&str] = &["run_command"];

static RE_IMAGEM: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"\[Image:.*?\]").expect("regex valida"));

/// Registra no turno os arquivos modificados ou comandos executados por uma chamada de ferramenta.
pub(crate) fn registrar_chamada_tool(turno: &mut Turno, nome: &str, args: &serde_json::Value) {
    if nome.is_empty() {
        return;
    }

    let obj_parseado;
    let obj = match args {
        serde_json::Value::Object(m) => Some(m),
        serde_json::Value::String(s) => {
            obj_parseado = serde_json::from_str::<serde_json::Value>(s).ok();
            obj_parseado.as_ref().and_then(|v| v.as_object())
        }
        _ => None,
    };

    if FERRAMENTAS_ARQUIVO.contains(&nome) {
        let alvo = obj
            .and_then(|m| {
                ["TargetFile", "Path", "file_path"]
                    .into_iter()
                    .find_map(|chave| {
                        m.get(chave)
                            .and_then(|v| v.as_str())
                            .filter(|s| !s.is_empty())
                    })
            })
            .unwrap_or("");
        if !alvo.is_empty() {
            let fname = nome_base(alvo);
            if !fname.is_empty() && !turno.arquivos_modificados.contains(&fname) {
                turno.arquivos_modificados.push(fname);
            }
        }
    } else if FERRAMENTAS_COMANDO.contains(&nome) {
        let cmd = obj
            .and_then(|m| m.get("CommandLine").and_then(|v| v.as_str()))
            .map(str::trim)
            .unwrap_or("");
        if !cmd.is_empty() {
            let primeira_linha = cmd.lines().next().unwrap_or("").trim();
            let curto: String = primeira_linha.chars().take(80).collect();
            if !curto.is_empty() && !turno.comandos.contains(&curto) {
                turno.comandos.push(curto);
            }
        }
    }
}

fn extrair_midia_pb(bytes_midia: &[u8], origem: OrigemImagem) -> Option<ImagemExtraida> {
    let mime_raw = texto_pb(obter_pb(bytes_midia, &[1]).as_ref());
    let mime = (!mime_raw.trim().is_empty()).then_some(mime_raw.trim());
    let nome_raw = texto_pb(obter_pb(bytes_midia, &[4]).as_ref());
    let nome = (!nome_raw.trim().is_empty()).then_some(nome_raw.trim());

    // Usuário (19.9) grava bytes em 6; ferramenta (140.2.4) grava bytes em 2 ou URI em 5.
    let bytes_embutidos = obter_pb(bytes_midia, &[6])
        .and_then(|v| v.como_bytes())
        .filter(|b| !b.is_empty())
        .or_else(|| {
            obter_pb(bytes_midia, &[2])
                .and_then(|v| v.como_bytes())
                .filter(|b| !b.is_empty())
        });
    if let Some(dados) = bytes_embutidos {
        if let Some(img) = ImagemExtraida::de_bytes(origem, dados.to_vec(), mime, nome) {
            return Some(img);
        }
    }

    let campo_5 = texto_pb(obter_pb(bytes_midia, &[5]).as_ref());
    let caminho_5 = campo_5.trim();
    if !caminho_5.is_empty() {
        if let Some(img) = ImagemExtraida::de_uri(origem, caminho_5, mime) {
            return Some(img);
        }
        if let Some(nome_arq) = nome {
            let combinado = format!("{}/{nome_arq}", caminho_5.trim_end_matches(['/', '\\']));
            if let Some(img) = ImagemExtraida::de_uri(origem, &combinado, mime) {
                return Some(img);
            }
        }
    }
    None
}

fn mensagem_usuario(payload: &[u8]) -> Option<(String, usize, Vec<ImagemExtraida>)> {
    let msg = obter_pb(payload, &[19])?.como_bytes()?;
    let mut texto = texto_pb(obter_pb(msg, &[2]).as_ref()).trim().to_string();
    if texto.is_empty() {
        let partes: Vec<String> = todos_pb(msg, 3)
            .into_iter()
            .filter_map(|item| item.como_bytes())
            .map(|b| texto_pb(obter_pb(b, &[1]).as_ref()))
            .collect();
        texto = partes.join("\n").trim().to_string();
    }
    let midias = todos_pb(msg, 9);
    let imagens = midias.len();
    let mut extraidas = Vec::new();
    for m in midias {
        if let Some(b) = m.como_bytes() {
            if let Some(img) = extrair_midia_pb(b, OrigemImagem::Usuario) {
                extraidas.push(img);
            }
        }
    }
    Some((texto, imagens, extraidas))
}

fn extrair_imagens_passo_ferramenta(payload: &[u8]) -> Vec<ImagemExtraida> {
    let mut saida = Vec::new();
    let Some(res) = obter_pb(payload, &[140, 2]).and_then(|v| v.como_bytes()) else {
        return saida;
    };
    for midia in todos_pb(res, 4) {
        if let Some(b) = midia.como_bytes() {
            if let Some(img) = extrair_midia_pb(b, OrigemImagem::Assistente) {
                saida.push(img);
            }
        }
    }
    saida
}

/// Agrupa passos `(step_type, step_payload)` em turnos de conversa (solicitação x resposta).
pub fn decodificar_passos(passos: &[(i64, Vec<u8>)]) -> Vec<Turno> {
    decodificar_passos_com_imagens(passos).0
}

/// Agrupa passos em turnos de conversa, extraindo também as imagens embutidas ou referenciadas.
pub fn decodificar_passos_com_imagens(
    passos: &[(i64, Vec<u8>)],
) -> (Vec<Turno>, Vec<Vec<ImagemExtraida>>) {
    let mut turnos: Vec<Turno> = Vec::new();
    let mut imagens_por_turno: Vec<Vec<ImagemExtraida>> = Vec::new();
    let mut ultimo_teve_tool = false;

    for (tipo_col, payload) in passos {
        let tipo = obter_pb(payload, &[1])
            .and_then(|v| v.como_varint())
            .and_then(|v| i64::try_from(v).ok())
            .unwrap_or(*tipo_col);

        if tipo == PASSO_FERRAMENTA {
            if let Some(ultimo_imgs) = imagens_por_turno.last_mut() {
                ultimo_imgs.extend(extrair_imagens_passo_ferramenta(payload));
            }
            continue;
        }

        if tipo != PASSO_USUARIO && tipo != PASSO_MODELO {
            continue;
        }

        let inicio = obter_pb(payload, &[5, 1])
            .as_ref()
            .and_then(|v| segundos_pb(Some(v)))
            .and_then(|s| DateTime::from_timestamp(s, 0))
            .unwrap_or_else(Utc::now);

        if tipo == PASSO_USUARIO {
            let Some((texto_bruto, imagens_pb, imagens_usuario)) = mensagem_usuario(payload) else {
                continue;
            };
            let sem_sistema = remover_blocos_sistema(&texto_bruto);
            let limpo = limpar_texto_usuario(&sem_sistema);
            let imagens = imagens_pb + RE_IMAGEM.find_iter(&sem_sistema).count();
            if limpo.is_empty() && imagens == 0 {
                continue;
            }

            let junta_com_anterior = turnos.last().is_some_and(|u| {
                !u.completo && u.textos_assistente.is_empty() && !ultimo_teve_tool
            });

            if junta_com_anterior {
                if let Some(ultimo) = turnos.last_mut() {
                    if !limpo.is_empty() {
                        if ultimo.texto_usuario.is_empty() {
                            ultimo.texto_usuario = limpo;
                        } else {
                            ultimo.texto_usuario.push('\n');
                            ultimo.texto_usuario.push_str(&limpo);
                        }
                    }
                    ultimo.imagens += imagens;
                }
                if let Some(ultimo_imgs) = imagens_por_turno.last_mut() {
                    ultimo_imgs.extend(imagens_usuario);
                }
            } else {
                turnos.push(Turno {
                    inicio,
                    texto_usuario: limpo,
                    imagens,
                    textos_assistente: Vec::new(),
                    arquivos_modificados: Vec::new(),
                    comandos: Vec::new(),
                    completo: false,
                    id_sessao: None,
                });
                imagens_por_turno.push(imagens_usuario);
                ultimo_teve_tool = false;
            }
            continue;
        }

        // Passo do modelo (PASSO_MODELO): campo 20.1 = texto visível, 20.3 = thinking (ignorado), 20.7 = tool calls.
        let Some(ultimo) = turnos.last_mut() else {
            continue;
        };
        let Some(resp) = obter_pb(payload, &[20]).and_then(|v| v.como_bytes()) else {
            continue;
        };

        let texto = texto_pb(obter_pb(resp, &[1]).as_ref()).trim().to_string();
        if !texto.is_empty() {
            ultimo.textos_assistente.push(texto);
        }

        let chamadas = todos_pb(resp, 7);
        ultimo.completo = chamadas.is_empty();
        for chamada in chamadas {
            let Some(chamada_bytes) = chamada.como_bytes() else {
                continue;
            };
            let nome = texto_pb(obter_pb(chamada_bytes, &[2]).as_ref());
            if nome.is_empty() {
                continue;
            }
            ultimo_teve_tool = true;
            let args_texto = texto_pb(obter_pb(chamada_bytes, &[3]).as_ref());
            let args = if args_texto.trim().is_empty() {
                serde_json::json!({})
            } else {
                serde_json::from_str(&args_texto).unwrap_or_else(|_| serde_json::json!({}))
            };
            registrar_chamada_tool(ultimo, &nome, &args);
        }
    }

    let total = turnos.len();
    if total > 1 {
        for turno in &mut turnos[..total - 1] {
            turno.completo = true;
        }
    }
    let manter: Vec<bool> = turnos
        .iter()
        .map(|t| !t.texto_usuario.is_empty() || t.imagens > 0)
        .collect();
    let mut idx_t = 0usize;
    turnos.retain(|_| {
        let m = manter[idx_t];
        idx_t += 1;
        m
    });
    let mut idx_i = 0usize;
    imagens_por_turno.retain(|_| {
        let m = idx_i < manter.len() && manter[idx_i];
        idx_i += 1;
        m
    });
    (turnos, imagens_por_turno)
}

/// Converte uma URI `file://` em caminho normalizado com `/` (ex.: `"file:///c%3A/Cofre"` -> `"c:/Cofre"`).
pub fn workspace_da_uri(uri: &str) -> Option<String> {
    if uri.trim().is_empty() {
        return None;
    }
    let decodificado = decodificar_uri(uri);
    let caminho = if let Some(sem_esquema) = decodificado.strip_prefix("file://") {
        let bytes = sem_esquema.as_bytes();
        if bytes.len() >= 3
            && bytes[0] == b'/'
            && bytes[1].is_ascii_alphabetic()
            && bytes[2] == b':'
        {
            &sem_esquema[1..]
        } else {
            sem_esquema
        }
    } else {
        decodificado.as_str()
    };

    let normalizado = caminho.replace('\\', "/");
    if normalizado.trim().is_empty() {
        None
    } else {
        Some(normalizado)
    }
}

/// Extrai a pasta do workspace do blob de `trajectory_metadata_blob` (campo 7).
pub fn workspace_do_metadado(blob: &[u8]) -> Option<String> {
    let val = obter_pb(blob, &[7])?;
    workspace_da_uri(&val.como_texto())
}

#[cfg(test)]
mod testes {
    use super::*;

    fn varint(mut n: u64) -> Vec<u8> {
        let mut out = Vec::new();
        while n >= 128 {
            out.push(((n & 0x7f) as u8) | 0x80);
            n >>= 7;
        }
        out.push(n as u8);
        out
    }

    fn pb_varint(campo: u64, n: u64) -> Vec<u8> {
        let mut out = varint(campo << 3);
        out.extend_from_slice(&varint(n));
        out
    }

    fn pb_bytes(campo: u64, bytes: &[u8]) -> Vec<u8> {
        let mut out = varint((campo << 3) | 2);
        out.extend_from_slice(&varint(bytes.len() as u64));
        out.extend_from_slice(bytes);
        out
    }

    #[test]
    fn decodifica_imagens_embutidas_em_passo_usuario_e_ferramenta() {
        let png = vec![0x89, b'P', b'N', b'G', 0x0d, 0x0a, 0x1a, 0x0a, 0x01, 0x02];
        let jpeg = vec![0xff, 0xd8, 0xff, 0xe0, 0x00, 0x10];

        let midia_u = [pb_bytes(1, b"image/png"), pb_bytes(6, &png)].concat();
        let msg_u = [pb_bytes(2, b"Veja a imagem"), pb_bytes(9, &midia_u)].concat();
        let payload_u = [pb_varint(1, 14), pb_bytes(19, &msg_u)].concat();

        let midia_tool = [pb_bytes(1, b"image/jpeg"), pb_bytes(2, &jpeg)].concat();
        let res_tool = pb_bytes(4, &midia_tool);
        let campo_140 = pb_bytes(2, &res_tool);
        let payload_tool = [pb_varint(1, 132), pb_bytes(140, &campo_140)].concat();

        let msg_m = pb_bytes(1, b"Imagem recebida.");
        let payload_m = [pb_varint(1, 15), pb_bytes(20, &msg_m)].concat();

        let (turnos, imgs) = decodificar_passos_com_imagens(&[
            (14, payload_u),
            (132, payload_tool),
            (15, payload_m),
        ]);
        assert_eq!(turnos.len(), 1);
        assert_eq!(imgs.len(), 1);
        assert_eq!(imgs[0].len(), 2);
        assert_eq!(imgs[0][0].origem, OrigemImagem::Usuario);
        assert_eq!(imgs[0][0].extensao, "png");
        assert_eq!(imgs[0][1].origem, OrigemImagem::Assistente);
        assert_eq!(imgs[0][1].extensao, "jpg");
    }
}
