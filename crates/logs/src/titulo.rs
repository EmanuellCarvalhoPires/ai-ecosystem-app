//! Geração e higienização de títulos de entradas de log e sessões.

use crate::redator::{redigir_com_redator, Redator};
use regex::{Captures, Regex};
use std::sync::LazyLock;

static RE_OBSIDIAN_LINK: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r#"obsidian://open\?[^\s]+file=([^&\s"'<>)\]]+)"#).expect("regex valida")
});

static RE_HTTP_URL: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"https?://\S+").expect("regex valida"));

static RE_ANEXO_ARQUIVO: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r#"@"([^"]+)""#).expect("regex valida"));

static RE_REMOVER_FORMATACAO_TITULO: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"[#*`_]").expect("regex valida"));

static RE_PREFIXO_HEADING: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"^#+\s*").expect("regex valida"));

static RE_PREFIXO_CAMINHO: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"^Caminho [AB][^:]*:\s*").expect("regex valida"));

static RE_CARACTERES_PROIBIDOS_CABECALHO: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"[\[\]|#^]").expect("regex valida"));

static RE_WIKILINK_CABECALHO: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"\[\[([^\]|]*)(?:\|[^\]]*)?\]\]").expect("regex valida"));

static RE_ESPACOS_MULTIPLOS: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"\s{2,}").expect("regex valida"));

static RE_HIFENS_PONTAS: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"^[\s-]+|[\s-]+$").expect("regex valida"));

static RE_EXTENSAO_ARQUIVO: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"\.[^.]+$").expect("regex valida"));

static RE_EXTENSAO_OBSIDIAN: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"(?i)\.(md|canvas|base)$").expect("regex valida"));

/// Extrai o nome base de um caminho (Windows ou POSIX).
pub fn nome_base(caminho: &str) -> &str {
    let partes: Vec<&str> = caminho
        .split(['/', '\\'])
        .filter(|p| !p.is_empty())
        .collect();
    partes.last().copied().unwrap_or("")
}

/// Decodifica percent-encoding simples de URIs (ex.: `%20` -> `" "`).
pub fn decodificar_uri(texto: &str) -> String {
    let mut resultado = Vec::new();
    let bytes = texto.as_bytes();
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'%' && i + 2 < bytes.len() {
            if let Ok(val) =
                u8::from_str_radix(std::str::from_utf8(&bytes[i + 1..i + 3]).unwrap_or(""), 16)
            {
                resultado.push(val);
                i += 3;
                continue;
            }
        }
        resultado.push(bytes[i]);
        i += 1;
    }
    String::from_utf8(resultado).unwrap_or_else(|_| texto.to_string())
}

/// Remove caracteres que o Windows não aceita em nomes de arquivos.
pub fn sanitizar_nome_arquivo(nome: &str) -> String {
    nome.chars()
        .filter(|c| !matches!(c, '\\' | '/' | '*' | '?' | ':' | '"' | '<' | '>' | '|'))
        .collect::<String>()
        .trim()
        .to_string()
}

/// Corta o texto na primeira pontuação (`.`, `?`, `!`) seguida de espaço ou fim de string.
pub fn cortar_frase(texto: &str) -> String {
    let chars: Vec<char> = texto.chars().collect();
    let mut corte = chars.len();
    for i in 0..chars.len() {
        let c = chars[i];
        if c == '.' || c == '?' || c == '!' {
            let seguido_de_espaco_ou_fim = i + 1 == chars.len() || chars[i + 1].is_whitespace();
            if seguido_de_espaco_ou_fim {
                corte = i;
                break;
            }
        }
    }
    let s: String = chars[..corte].iter().collect();
    s.trim().to_string()
}

/// Obtém a primeira frase da primeira linha não vazia de um texto.
pub fn primeira_frase(texto: &str) -> String {
    for linha in texto.lines() {
        let l = linha.trim();
        if !l.is_empty() {
            return cortar_frase(l);
        }
    }
    String::new()
}

/// Corta o texto no limite de palavras de modo que o tamanho em caracteres não exceda `max_chars`.
pub fn encurtar_por_palavra(texto: &str, max_chars: usize) -> String {
    let mut out = String::new();
    for palavra in texto.split_whitespace() {
        let atual_len = out.chars().count();
        let palavra_len = palavra.chars().count();
        let espaco = if atual_len == 0 { 0 } else { 1 };
        if atual_len + espaco + palavra_len > max_chars {
            break;
        }
        if out.is_empty() {
            out.push_str(palavra);
        } else {
            out.push(' ');
            out.push_str(palavra);
        }
    }
    out
}

/// Dados mínimos de um turno necessários para gerar o título de uma entrada.
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct DadosTurnoTitulo {
    pub texto_usuario: String,
    pub texto_bruto: String,
    pub imagens: usize,
    pub arquivos_modificados: Vec<String>,
    pub textos_assistente: Vec<String>,
}

impl From<&crate::transcript::Turno> for DadosTurnoTitulo {
    fn from(t: &crate::transcript::Turno) -> Self {
        Self {
            texto_usuario: t.texto_usuario.clone(),
            texto_bruto: String::new(),
            imagens: t.imagens,
            arquivos_modificados: t.arquivos_modificados.clone(),
            textos_assistente: t.textos_assistente.clone(),
        }
    }
}

/// Gera o título de uma entrada seguindo as regras 1 a 8 do plugin em ordem estrita.
pub fn gerar_titulo_entrada(turno: &DadosTurnoTitulo, nome_sessao: &str) -> String {
    gerar_titulo_entrada_com_redator(turno, nome_sessao, None)
}

/// Como [`gerar_titulo_entrada`], aceitando um redator opcional de valores do cofre.
pub fn gerar_titulo_entrada_com_redator(
    turno: &DadosTurnoTitulo,
    nome_sessao: &str,
    redator: Option<&Redator>,
) -> String {
    let source = if !turno.texto_bruto.is_empty() {
        &turno.texto_bruto
    } else {
        &turno.texto_usuario
    };

    // Regra 1: Link obsidian://open?file=
    if let Some(caps) = RE_OBSIDIAN_LINK.captures(source) {
        if let Some(m) = caps.get(1) {
            let decodificado = decodificar_uri(m.as_str());
            let base = nome_base(&decodificado);
            let nota = base.strip_suffix(".md").unwrap_or(base);
            return format!("Link da nota [[{nota}]]");
        }
    }

    // Regra 2: Primeira frase do texto do usuário (sem URLs, @"...", obsidian://, #*`_)
    let mut limpo = redigir_com_redator(&turno.texto_usuario, redator);
    limpo = RE_HTTP_URL.replace_all(&limpo, "").into_owned();
    limpo = RE_ANEXO_ARQUIVO.replace_all(&limpo, "").into_owned();
    limpo = Regex::new(r"obsidian://\S+")
        .expect("regex valida")
        .replace_all(&limpo, "")
        .into_owned();
    limpo = RE_REMOVER_FORMATACAO_TITULO
        .replace_all(&limpo, "")
        .into_owned();
    limpo = limpo.trim().to_string();

    let frase = primeira_frase(&limpo);
    let frase_len = frase.chars().count();
    if (5..=55).contains(&frase_len) {
        return frase;
    }
    if frase_len > 55 {
        let curta = encurtar_por_palavra(&frase, 50);
        if !curta.is_empty() {
            return curta;
        }
    }

    // Regra 3: Anexo de arquivo @"..."
    if let Some(caps) = RE_ANEXO_ARQUIVO.captures(source) {
        if let Some(m) = caps.get(1) {
            let fname = nome_base(m.as_str());
            if fname.to_lowercase().contains("pipelinelog") {
                return "Análise do log do pipeline".to_string();
            }
            let sem_ext = RE_EXTENSAO_ARQUIVO.replace(fname, "");
            let base_curto: String = sem_ext.chars().take(30).collect();
            return format!("Análise do arquivo {base_curto}");
        }
    }

    // Regra 4: Nome da sessão válido (não padrão)
    let nome_sessao_trimmed = nome_sessao.trim();
    if !nome_sessao_trimmed.is_empty() {
        let lower = nome_sessao_trimmed.to_lowercase();
        if lower != "sessão claude code" && lower != "untitled session" {
            let redigido = redigir_com_redator(nome_sessao_trimmed, redator);
            let titulo_sessao: String = redigido.chars().take(50).collect();
            return titulo_sessao;
        }
    }

    // Regra 5: Primeira linha do texto do assistente
    for texto in &turno.textos_assistente {
        let texto_redigido = redigir_com_redator(texto, redator);
        for raw_line in texto_redigido.lines() {
            let l1 = RE_PREFIXO_HEADING.replace(raw_line, "");
            let l2 = RE_PREFIXO_CAMINHO.replace(l1.trim(), "");
            let linha = l2.trim();
            let linha_chars = linha.chars().count();

            if linha_chars >= 10
                && !linha.starts_with("http")
                && !linha.starts_with("```")
                && !linha.starts_with('{')
                && !linha.starts_with('<')
            {
                let sent = cortar_frase(linha);
                let sent_len = sent.chars().count();
                if (10..=50).contains(&sent_len) {
                    return sent;
                }
                if sent_len > 50 {
                    let short = encurtar_por_palavra(&sent, 50);
                    if short.chars().count() >= 10 {
                        return short;
                    }
                }
            }
        }
    }

    // Regra 6: Alterações em arquivos
    if !turno.arquivos_modificados.is_empty() {
        let arquivos: Vec<String> = turno.arquivos_modificados.iter().take(2).cloned().collect();
        return format!("Alterações em {}", arquivos.join(", "));
    }

    // Regra 7: Imagem/print enviado
    if turno.imagens > 0 {
        return "Análise de print / imagem enviada".to_string();
    }

    // Regra 8: Fallback padrão
    "Solicitação do usuário".to_string()
}

/// Remove colchetes de wikilink, pipes, hashes e acentos circunflexos para uso seguro em títulos de cabeçalho.
pub fn limpar_titulo_cabecalho(titulo: &str) -> String {
    let s1 = RE_WIKILINK_CABECALHO.replace_all(titulo, "$1");
    let s2 = RE_CARACTERES_PROIBIDOS_CABECALHO.replace_all(&s1, "");
    let s3 = RE_ESPACOS_MULTIPLOS.replace_all(&s2, " ");
    s3.trim().to_string()
}

/// Normaliza títulos de sessão que contêm links colados ou caracteres sujos.
pub fn normalizar_nome_sessao(nome: &str) -> String {
    if nome.is_empty() {
        return "Sessão Claude Code".to_string();
    }

    let re_obsidian = Regex::new(r"obsidian://\S+").expect("regex valida");
    let re_url = Regex::new(r"https?://\S+").expect("regex valida");

    let out1 = re_obsidian.replace_all(nome, |caps: &Captures| {
        let url_str = &caps[0];
        if let Some(f) = RE_OBSIDIAN_LINK.captures(url_str) {
            if let Some(m) = f.get(1) {
                let dec = decodificar_uri(m.as_str());
                let b = nome_base(&dec);
                return RE_EXTENSAO_OBSIDIAN.replace(b, "").into_owned();
            }
        }
        String::new()
    });

    let out2 = re_url.replace_all(&out1, |caps: &Captures| {
        let mut u = caps[0].trim_end_matches('/').to_string();
        if let Some(idx) = u.find("://") {
            u = u[idx + 3..].to_string();
        }
        if let Some(idx) = u.find('?') {
            u = u[..idx].to_string();
        }
        if let Some(idx) = u.find('#') {
            u = u[..idx].to_string();
        }
        let partes: Vec<&str> = u.split('/').filter(|p| !p.is_empty()).collect();
        if let Some(last) = partes.last() {
            decodificar_uri(last)
        } else {
            String::new()
        }
    });

    let mut out = out2.replace('…', "").replace("%20", " ");
    out = RE_ESPACOS_MULTIPLOS.replace_all(&out, " ").into_owned();
    out = RE_HIFENS_PONTAS.replace_all(&out, "").into_owned();
    let res = out.trim();
    if res.is_empty() {
        "Sessão Claude Code".to_string()
    } else {
        res.to_string()
    }
}
