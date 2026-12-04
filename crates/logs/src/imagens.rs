//! Extração, validação, deduplicação por SHA-256 e gravação de imagens das sessões.

use std::collections::HashSet;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};

use ai_ecosystem_core::pastas::{garantir_pasta, gravar_atomico};
use ai_ecosystem_index::exibicao_docx::base64 as codificar_base64;

use crate::titulo::{decodificar_uri, nome_base};

/// Pasta padrão dentro do cofre (ou diretório de saída) onde os anexos de log são gravados.
pub const PASTA_ANEXOS_LOGS: &str = "Anexos/Logs";

/// Limite máximo aceito por imagem extraída (25 MB).
pub const LIMITE_IMAGEM_BYTES: usize = 25 * 1024 * 1024;

/// Origem da imagem dentro de um turno da conversa.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum OrigemImagem {
    Usuario,
    Assistente,
}

/// Imagem extraída de um transcript ou banco de sessão.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ImagemExtraida {
    pub origem: OrigemImagem,
    pub mime: String,
    pub extensao: String,
    pub nome_original: Option<String>,
    pub hash_sha256: String,
    pub dados: Vec<u8>,
}

/// Referências Markdown `![[...]]` separadas por origem para um turno.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ImagensTurnoMd {
    pub usuario: Vec<String>,
    pub assistente: Vec<String>,
}

/// Gravação pendente de uma imagem deduplicada no cofre/saída.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GravacaoImagem {
    pub caminho_abs: PathBuf,
    pub caminho_relativo: String,
    pub hash_sha256: String,
    pub dados: Vec<u8>,
}

impl ImagemExtraida {
    /// Constrói e valida uma imagem a partir dos bytes brutos, farejando o formato real.
    pub fn de_bytes(
        origem: OrigemImagem,
        dados: Vec<u8>,
        mime_declarado: Option<&str>,
        nome_original: Option<&str>,
    ) -> Option<Self> {
        if dados.is_empty() || dados.len() > LIMITE_IMAGEM_BYTES {
            return None;
        }
        let (mime, ext) = detectar_mime_e_extensao(&dados, mime_declarado, nome_original)?;
        let hash_sha256 = sha256_hex(&dados);
        let nome_limpo = nome_original
            .map(|n| nome_base(n).trim().to_string())
            .filter(|n| !n.is_empty());

        Some(Self {
            origem,
            mime: mime.to_string(),
            extensao: ext.to_string(),
            nome_original: nome_limpo,
            hash_sha256,
            dados,
        })
    }

    /// Constrói uma imagem a partir de texto base64 (com ou sem prefixo `data:...;base64,`).
    pub fn de_base64(
        origem: OrigemImagem,
        b64: &str,
        mime_declarado: Option<&str>,
        nome_original: Option<&str>,
    ) -> Option<Self> {
        let (mime_data_url, corpo_b64) = if let Some(resto) = b64.trim().strip_prefix("data:") {
            let (cabecalho, dados) = resto.split_once(";base64,")?;
            (Some(cabecalho.trim()), dados)
        } else {
            (None, b64)
        };
        let bytes = decodificar_base64(corpo_b64)?;
        let mime = mime_declarado.or(mime_data_url);
        Self::de_bytes(origem, bytes, mime, nome_original)
    }

    /// Lê uma imagem de um caminho local ou URI `file://` e valida o formato.
    pub fn de_uri(origem: OrigemImagem, uri: &str, mime_declarado: Option<&str>) -> Option<Self> {
        // Rejeita explicitamente tipos não-imagem (como audio/wav ou video/mp4) antes de ler do disco.
        if let Some(m) = mime_declarado.map(str::trim).filter(|m| !m.is_empty()) {
            let baixo = m.to_ascii_lowercase();
            if !baixo.starts_with("image/") && baixo != "application/octet-stream" {
                return None;
            }
        }
        let caminho = caminho_de_uri(uri)?;
        let meta = fs::metadata(&caminho).ok()?;
        if !meta.is_file() || meta.len() == 0 || meta.len() > LIMITE_IMAGEM_BYTES as u64 {
            return None;
        }
        let bytes = fs::read(&caminho).ok()?;
        let nome = caminho.file_name().and_then(|n| n.to_str());
        Self::de_bytes(origem, bytes, mime_declarado, nome)
    }

    /// Nome amigável da imagem para exibição em UI e `alt`.
    pub fn nome_exibicao(&self) -> String {
        if let Some(ref nome) = self.nome_original {
            return nome.clone();
        }
        let curto: String = self.hash_sha256.chars().take(12).collect();
        format!("{curto}.{}", self.extensao)
    }

    /// Codifica os bytes da imagem em Base64 padrão.
    pub fn em_base64(&self) -> String {
        codificar_base64(&self.dados)
    }
}

/// Calcula o hash SHA-256 em hexadecimal minúsculo (64 caracteres).
pub fn sha256_hex(dados: &[u8]) -> String {
    const K: [u32; 64] = [
        0x428a2f98, 0x71374491, 0xb5c0fbcf, 0xe9b5dba5, 0x3956c25b, 0x59f111f1, 0x923f82a4,
        0xab1c5ed5, 0xd807aa98, 0x12835b01, 0x243185be, 0x550c7dc3, 0x72be5d74, 0x80deb1fe,
        0x9bdc06a7, 0xc19bf174, 0xe49b69c1, 0xefbe4786, 0x0fc19dc6, 0x240ca1cc, 0x2de92c6f,
        0x4a7484aa, 0x5cb0a9dc, 0x76f988da, 0x983e5152, 0xa831c66d, 0xb00327c8, 0xbf597fc7,
        0xc6e00bf3, 0xd5a79147, 0x06ca6351, 0x14292967, 0x27b70a85, 0x2e1b2138, 0x4d2c6dfc,
        0x53380d13, 0x650a7354, 0x766a0abb, 0x81c2c92e, 0x92722c85, 0xa2bfe8a1, 0xa81a664b,
        0xc24b8b70, 0xc76c51a3, 0xd192e819, 0xd6990624, 0xf40e3585, 0x106aa070, 0x19a4c116,
        0x1e376c08, 0x2748774c, 0x34b0bcb5, 0x391c0cb3, 0x4ed8aa4a, 0x5b9cca4f, 0x682e6ff3,
        0x748f82ee, 0x78a5636f, 0x84c87814, 0x8cc70208, 0x90befffa, 0xa4506ceb, 0xbef9a3f7,
        0xc67178f2,
    ];
    let mut h: [u32; 8] = [
        0x6a09e667, 0xbb67ae85, 0x3c6ef372, 0xa54ff53a, 0x510e527f, 0x9b05688c, 0x1f83d9ab,
        0x5be0cd19,
    ];

    let bit_len = (dados.len() as u64).wrapping_mul(8);
    let mut msg = Vec::with_capacity(dados.len() + 64);
    msg.extend_from_slice(dados);
    msg.push(0x80);
    while (msg.len() % 64) != 56 {
        msg.push(0);
    }
    msg.extend_from_slice(&bit_len.to_be_bytes());

    for bloco in msg.as_chunks::<64>().0 {
        let mut w = [0u32; 64];
        for (i, parte) in bloco.as_chunks::<4>().0.iter().enumerate() {
            w[i] = u32::from_be_bytes(*parte);
        }
        for i in 16..64 {
            let s0 = w[i - 15].rotate_right(7) ^ w[i - 15].rotate_right(18) ^ (w[i - 15] >> 3);
            let s1 = w[i - 2].rotate_right(17) ^ w[i - 2].rotate_right(19) ^ (w[i - 2] >> 10);
            w[i] = w[i - 16]
                .wrapping_add(s0)
                .wrapping_add(w[i - 7])
                .wrapping_add(s1);
        }

        let [mut a, mut b, mut c, mut d, mut e, mut f, mut g, mut hh] = h;
        for i in 0..64 {
            let s1 = e.rotate_right(6) ^ e.rotate_right(11) ^ e.rotate_right(25);
            let ch = (e & f) ^ ((!e) & g);
            let temp1 = hh
                .wrapping_add(s1)
                .wrapping_add(ch)
                .wrapping_add(K[i])
                .wrapping_add(w[i]);
            let s0 = a.rotate_right(2) ^ a.rotate_right(13) ^ a.rotate_right(22);
            let maj = (a & b) ^ (a & c) ^ (b & c);
            let temp2 = s0.wrapping_add(maj);

            hh = g;
            g = f;
            f = e;
            e = d.wrapping_add(temp1);
            d = c;
            c = b;
            b = a;
            a = temp1.wrapping_add(temp2);
        }

        h[0] = h[0].wrapping_add(a);
        h[1] = h[1].wrapping_add(b);
        h[2] = h[2].wrapping_add(c);
        h[3] = h[3].wrapping_add(d);
        h[4] = h[4].wrapping_add(e);
        h[5] = h[5].wrapping_add(f);
        h[6] = h[6].wrapping_add(g);
        h[7] = h[7].wrapping_add(hh);
    }

    let mut hex = String::with_capacity(64);
    for palavra in h {
        hex.push_str(&format!("{palavra:08x}"));
    }
    hex
}

/// Decodifica Base64 padrão ou URL-safe ignorando quebras de linha e espaços.
pub fn decodificar_base64(texto: &str) -> Option<Vec<u8>> {
    let mut valores = Vec::with_capacity(texto.len());
    let mut padding = 0usize;

    for &b in texto.as_bytes() {
        if b.is_ascii_whitespace() {
            continue;
        }
        if b == b'=' {
            padding += 1;
            continue;
        }
        if padding > 0 {
            return None;
        }
        let val = match b {
            b'A'..=b'Z' => b - b'A',
            b'a'..=b'z' => b - b'a' + 26,
            b'0'..=b'9' => b - b'0' + 52,
            b'+' | b'-' => 62,
            b'/' | b'_' => 63,
            _ => return None,
        };
        valores.push(val);
    }

    if valores.is_empty() || valores.len() % 4 == 1 || padding > 2 {
        return None;
    }

    let mut saida = Vec::with_capacity((valores.len() * 3) / 4);
    for bloco in valores.chunks(4) {
        let v0 = u32::from(bloco[0]);
        let v1 = u32::from(bloco[1]);
        let v2 = u32::from(*bloco.get(2).unwrap_or(&0));
        let v3 = u32::from(*bloco.get(3).unwrap_or(&0));
        let n = (v0 << 18) | (v1 << 12) | (v2 << 6) | v3;
        saida.push(((n >> 16) & 0xff) as u8);
        if bloco.len() > 2 {
            saida.push(((n >> 8) & 0xff) as u8);
        }
        if bloco.len() > 3 {
            saida.push((n & 0xff) as u8);
        }
    }

    Some(saida)
}

/// Detecta o tipo MIME e a extensão real da imagem pelos magic bytes (preferido),
/// MIME declarado ou extensão do nome de arquivo.
pub fn detectar_mime_e_extensao(
    dados: &[u8],
    mime_declarado: Option<&str>,
    nome_hint: Option<&str>,
) -> Option<(&'static str, &'static str)> {
    if dados.starts_with(&[0x89, b'P', b'N', b'G', b'\r', b'\n', 0x1a, b'\n']) {
        return Some(("image/png", "png"));
    }
    if dados.starts_with(&[0xff, 0xd8, 0xff]) {
        return Some(("image/jpeg", "jpg"));
    }
    if dados.starts_with(b"GIF87a") || dados.starts_with(b"GIF89a") {
        return Some(("image/gif", "gif"));
    }
    if dados.len() >= 12 && &dados[0..4] == b"RIFF" && &dados[8..12] == b"WEBP" {
        return Some(("image/webp", "webp"));
    }
    if dados.len() >= 26 && &dados[0..2] == b"BM" {
        return Some(("image/bmp", "bmp"));
    }
    if dados.len() >= 12
        && &dados[4..8] == b"ftyp"
        && (&dados[8..12] == b"avif" || &dados[8..12] == b"avis")
    {
        return Some(("image/avif", "avif"));
    }
    let inicio_texto = std::str::from_utf8(&dados[..dados.len().min(512)])
        .ok()
        .map(str::trim_start);
    if let Some(txt) = inicio_texto {
        let baixo = txt.to_ascii_lowercase();
        if baixo.starts_with("<svg") || (baixo.starts_with("<?xml") && baixo.contains("<svg")) {
            return Some(("image/svg+xml", "svg"));
        }
    }

    if let Some(mime) = mime_declarado {
        if let Some(par) = mapear_mime_imagem(mime) {
            return Some(par);
        }
    }

    if let Some(nome) = nome_hint {
        if let Some(par) = mapear_extensao_imagem(nome) {
            return Some(par);
        }
    }

    None
}

fn mapear_mime_imagem(mime: &str) -> Option<(&'static str, &'static str)> {
    match mime.trim().to_ascii_lowercase().as_str() {
        "image/png" => Some(("image/png", "png")),
        "image/jpeg" | "image/jpg" => Some(("image/jpeg", "jpg")),
        "image/gif" => Some(("image/gif", "gif")),
        "image/webp" => Some(("image/webp", "webp")),
        "image/bmp" | "image/x-ms-bmp" => Some(("image/bmp", "bmp")),
        "image/svg+xml" => Some(("image/svg+xml", "svg")),
        "image/avif" => Some(("image/avif", "avif")),
        _ => None,
    }
}

fn mapear_extensao_imagem(caminho: &str) -> Option<(&'static str, &'static str)> {
    let ext = caminho.rsplit('.').next()?.trim().to_ascii_lowercase();
    match ext.as_str() {
        "png" => Some(("image/png", "png")),
        "jpg" | "jpeg" => Some(("image/jpeg", "jpg")),
        "gif" => Some(("image/gif", "gif")),
        "webp" => Some(("image/webp", "webp")),
        "bmp" => Some(("image/bmp", "bmp")),
        "svg" => Some(("image/svg+xml", "svg")),
        "avif" => Some(("image/avif", "avif")),
        _ => None,
    }
}

/// Converte uma URI `file://` ou caminho local para [`PathBuf`].
pub fn caminho_de_uri(uri: &str) -> Option<PathBuf> {
    let aparado = uri.trim();
    if aparado.is_empty() {
        return None;
    }
    let sem_esquema = if let Some(resto) = aparado.strip_prefix("file://") {
        let decodificado = decodificar_uri(resto);
        let bytes = decodificado.as_bytes();
        if bytes.len() >= 3
            && bytes[0] == b'/'
            && bytes[1].is_ascii_alphabetic()
            && bytes[2] == b':'
        {
            decodificado[1..].to_string()
        } else {
            decodificado
        }
    } else if aparado.contains("://") {
        // Rejeita URLs remotas (http/https/data/etc.) na leitura em disco.
        return None;
    } else {
        aparado.to_string()
    };

    if sem_esquema.trim().is_empty() {
        None
    } else {
        Some(PathBuf::from(sem_esquema))
    }
}

/// Sanitiza o identificador da sessão para compor um nome de subpasta seguro no cofre.
pub fn sanitizar_pasta_sessao(id_sessao: &str) -> String {
    let limpo: String = id_sessao
        .trim()
        .replace("..", "-")
        .chars()
        .map(|c| match c {
            '\\' | '/' | ':' | '*' | '?' | '"' | '<' | '>' | '|' => '-',
            _ if c.is_control() => '-',
            _ => c,
        })
        .collect();
    let aparado = limpo.trim_matches(|c| c == '.' || c == ' ').to_string();
    if aparado.is_empty() {
        "sessao".to_string()
    } else {
        aparado
    }
}

/// Resolve o caminho relativo deduplicado em `Anexos/Logs/<id-sessao>/<hash>.<ext>`
/// e prepara a gravação se o arquivo ainda não existir com o mesmo SHA-256.
pub fn preparar_imagens_turno(
    saida: &Path,
    id_sessao: &str,
    imagens: &[ImagemExtraida],
    hashes_ja_planejados: &mut HashSet<String>,
) -> (ImagensTurnoMd, Vec<GravacaoImagem>) {
    let mut refs = ImagensTurnoMd::default();
    let mut gravacoes = Vec::new();
    let mut vistos_no_turno: HashSet<(OrigemImagem, String)> = HashSet::new();
    let pasta_sessao = sanitizar_pasta_sessao(id_sessao);

    for img in imagens {
        if !vistos_no_turno.insert((img.origem, img.hash_sha256.clone())) {
            continue;
        }

        let hash_curto: String = img.hash_sha256.chars().take(16).collect();
        let rel_curto = format!(
            "{PASTA_ANEXOS_LOGS}/{pasta_sessao}/{hash_curto}.{}",
            img.extensao
        );
        let abs_curto = saida.join(&rel_curto);

        let (rel_escolhido, abs_escolhido, precisa_gravar) =
            if let Some(mesmo) = arquivo_tem_mesmo_hash(&abs_curto, &img.hash_sha256) {
                if mesmo {
                    (rel_curto, abs_curto, false)
                } else {
                    // Colisão improvável nos 16 primeiros hex: cai para os 64 caracteres completos.
                    let rel_full = format!(
                        "{PASTA_ANEXOS_LOGS}/{pasta_sessao}/{}.{}",
                        img.hash_sha256, img.extensao
                    );
                    let abs_full = saida.join(&rel_full);
                    let ja_existe =
                        arquivo_tem_mesmo_hash(&abs_full, &img.hash_sha256).unwrap_or(false);
                    (rel_full, abs_full, !ja_existe)
                }
            } else {
                (rel_curto, abs_curto, true)
            };

        if precisa_gravar && hashes_ja_planejados.insert(rel_escolhido.clone()) {
            gravacoes.push(GravacaoImagem {
                caminho_abs: abs_escolhido,
                caminho_relativo: rel_escolhido.clone(),
                hash_sha256: img.hash_sha256.clone(),
                dados: img.dados.clone(),
            });
        }

        let embed = format!("![[{rel_escolhido}]]");
        match img.origem {
            OrigemImagem::Usuario => refs.usuario.push(embed),
            OrigemImagem::Assistente => refs.assistente.push(embed),
        }
    }

    (refs, gravacoes)
}

fn arquivo_tem_mesmo_hash(caminho: &Path, hash_esperado: &str) -> Option<bool> {
    if !caminho.is_file() {
        return None;
    }
    let bytes = fs::read(caminho).ok()?;
    Some(sha256_hex(&bytes) == hash_esperado)
}

/// Grava atomicamente no disco todas as imagens pendentes, pulando arquivos já existentes.
pub fn gravar_imagens_pendentes(gravacoes: &[GravacaoImagem]) -> io::Result<()> {
    for g in gravacoes {
        if g.caminho_abs.is_file() {
            if let Ok(existentes) = fs::read(&g.caminho_abs) {
                if sha256_hex(&existentes) == g.hash_sha256 {
                    continue;
                }
            }
        }
        if let Some(pai) = g.caminho_abs.parent() {
            garantir_pasta(pai).map_err(io::Error::other)?;
        }
        gravar_atomico(&g.caminho_abs, &g.dados).map_err(io::Error::other)?;
    }
    Ok(())
}

#[cfg(test)]
mod testes {
    use super::*;
    use tempfile::TempDir;

    const PNG_1X1: &[u8] = &[
        0x89, b'P', b'N', b'G', 0x0d, 0x0a, 0x1a, 0x0a, 0x00, 0x00, 0x00, 0x0d, b'I', b'H', b'D',
        b'R', 0x00, 0x00, 0x00, 0x01, 0x00, 0x00, 0x00, 0x01, 0x08, 0x06, 0x00, 0x00, 0x00, 0x1f,
        0x15, 0xc4, 0x89, 0x00, 0x00, 0x00, 0x0a, b'I', b'D', b'A', b'T', 0x78, 0x9c, 0x63, 0x00,
        0x01, 0x00, 0x00, 0x05, 0x00, 0x01, 0x0d, 0x0a, 0x2d, 0xb4, 0x00, 0x00, 0x00, 0x00, b'I',
        b'E', b'N', b'D', 0xae, 0x42, 0x60, 0x82,
    ];

    #[test]
    fn sha256_bate_com_vetores_conhecidos() {
        assert_eq!(
            sha256_hex(b""),
            "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855"
        );
        assert_eq!(
            sha256_hex(b"abc"),
            "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"
        );
    }

    #[test]
    fn base64_ida_e_volta() {
        let cod = codificar_base64(PNG_1X1);
        let dec = decodificar_base64(&cod).expect("base64 válido");
        assert_eq!(dec, PNG_1X1);
        assert!(decodificar_base64("abc$%").is_none());
        assert!(decodificar_base64("a").is_none());
    }

    #[test]
    fn fareja_magic_bytes_mesmo_com_mime_errado() {
        let jpeg = vec![0xff, 0xd8, 0xff, 0xe0, 0x00, 0x10, b'J', b'F', b'I', b'F'];
        let img = ImagemExtraida::de_bytes(
            OrigemImagem::Usuario,
            jpeg,
            Some("image/png"),
            Some("image.png"),
        )
        .expect("jpeg válido");
        assert_eq!(img.mime, "image/jpeg");
        assert_eq!(img.extensao, "jpg");
    }

    #[test]
    fn rejeita_audio_e_video_em_de_uri() {
        let dir = TempDir::new().unwrap();
        let arq = dir.path().join("som.wav");
        fs::write(&arq, b"RIFF....WAVE").unwrap();
        assert!(ImagemExtraida::de_uri(
            OrigemImagem::Usuario,
            arq.to_str().unwrap(),
            Some("audio/wav")
        )
        .is_none());
    }

    #[test]
    fn deduplica_por_sha256_no_mesmo_turno_e_entre_turnos() {
        let dir = TempDir::new().unwrap();
        let saida = dir.path();

        let img1 = ImagemExtraida::de_bytes(
            OrigemImagem::Usuario,
            PNG_1X1.to_vec(),
            Some("image/png"),
            None,
        )
        .unwrap();
        let img1_dup = img1.clone();

        let mut planejados = HashSet::new();
        let (refs1, grav1) =
            preparar_imagens_turno(saida, "sess-1", &[img1.clone(), img1_dup], &mut planejados);
        assert_eq!(refs1.usuario.len(), 1);
        assert_eq!(grav1.len(), 1);
        assert!(refs1.usuario[0].starts_with("![[Anexos/Logs/sess-1/"));
        assert!(refs1.usuario[0].ends_with(".png]]"));

        gravar_imagens_pendentes(&grav1).unwrap();
        assert!(grav1[0].caminho_abs.is_file());

        // Segundo turno com a mesma imagem não agenda nova gravação no disco.
        let mut planejados2 = HashSet::new();
        let (refs2, grav2) = preparar_imagens_turno(saida, "sess-1", &[img1], &mut planejados2);
        assert_eq!(refs2.usuario, refs1.usuario);
        assert!(grav2.is_empty());
    }
}
