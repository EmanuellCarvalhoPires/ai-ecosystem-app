//! Links externos das notas e dos tickets (AIE-41): abrir no navegador padrão do sistema e
//! buscar o título da página para o mini card inline. Só lê a página; nada é gravado.

use std::collections::HashMap;
use std::sync::{Mutex, OnceLock};
use std::time::Duration;

use serde::Serialize;

use super::notas::em_segundo_plano;
#[cfg(not(target_os = "windows"))]
use super::texto;

/// Maior URL aceita pelos comandos.
const TAMANHO_MAXIMO_URL: usize = 2048;
/// Quantos bytes da página são lidos para achar o título.
const LIMITE_BYTES_PAGINA: usize = 512 * 1024;
/// Tempo máximo da requisição do título.
const TEMPO_LIMITE: Duration = Duration::from_secs(6);
/// Maior título devolvido, em caracteres.
const TAMANHO_MAXIMO_TITULO: usize = 200;
/// Entradas guardadas no cache antes de ele ser esvaziado.
const LIMITE_CACHE: usize = 500;

/// Prévia de um link externo, usada pelo mini card.
#[derive(Clone, Serialize, Debug, PartialEq, Eq)]
pub struct PreviaLink {
    pub url: String,
    /// Domínio sem "www." (ex.: "github.com").
    pub dominio: String,
    /// Título da página (og:title ou <title>); None quando não deu para ler.
    pub titulo: Option<String>,
}

/// Esquemas que podem ser abertos no sistema.
fn esquema_permitido(url: &str, aceitar_mailto: bool) -> bool {
    let minusculo = url.to_ascii_lowercase();
    minusculo.starts_with("http://")
        || minusculo.starts_with("https://")
        || (aceitar_mailto && minusculo.starts_with("mailto:"))
}

/// Confere tamanho, caracteres e esquema da URL.
fn validar_url(url: &str, aceitar_mailto: bool) -> Result<String, String> {
    let limpa = url.trim();
    if limpa.is_empty() || limpa.len() > TAMANHO_MAXIMO_URL {
        return Err("Link inválido.".to_string());
    }
    if limpa.chars().any(|c| c.is_control() || c.is_whitespace()) {
        return Err("Link inválido: tem espaços ou caracteres de controle.".to_string());
    }
    if !esquema_permitido(limpa, aceitar_mailto) {
        return Err("Só links http, https e mailto podem ser abertos.".to_string());
    }
    Ok(limpa.to_string())
}

/// Domínio da URL, sem esquema, usuário, porta e "www.".
pub fn dominio_da_url(url: &str) -> String {
    let sem_esquema = url.split_once("://").map(|(_, r)| r).unwrap_or(url);
    let host = sem_esquema
        .split(['/', '?', '#'])
        .next()
        .unwrap_or_default();
    let host = host.rsplit_once('@').map(|(_, h)| h).unwrap_or(host);
    let host = if host.starts_with('[') {
        host
    } else {
        host.split(':').next().unwrap_or(host)
    };
    let host = host.to_ascii_lowercase();
    host.strip_prefix("www.")
        .map(str::to_string)
        .unwrap_or(host)
}

/// Troca as entidades HTML mais comuns pelo caractere.
fn decodificar_entidades(texto: &str) -> String {
    let mut saida = String::with_capacity(texto.len());
    let mut resto = texto;
    while let Some(i) = resto.find('&') {
        saida.push_str(&resto[..i]);
        let depois = &resto[i..];
        let Some(fim) = depois[..depois.len().min(12)].find(';') else {
            saida.push('&');
            resto = &depois[1..];
            continue;
        };
        let nome = &depois[1..fim];
        let trocado = match nome {
            "amp" => Some('&'),
            "lt" => Some('<'),
            "gt" => Some('>'),
            "quot" => Some('"'),
            "apos" => Some('\''),
            "nbsp" => Some(' '),
            _ => {
                let numero = if let Some(hex) = nome.strip_prefix("#x").or(nome.strip_prefix("#X"))
                {
                    u32::from_str_radix(hex, 16).ok()
                } else if let Some(dec) = nome.strip_prefix('#') {
                    dec.parse::<u32>().ok()
                } else {
                    None
                };
                numero.and_then(char::from_u32)
            }
        };
        match trocado {
            Some(c) => {
                saida.push(c);
                resto = &depois[fim + 1..];
            }
            None => {
                saida.push('&');
                resto = &depois[1..];
            }
        }
    }
    saida.push_str(resto);
    saida
}

/// Junta espaços, decodifica entidades e limita o tamanho.
fn limpar_titulo(bruto: &str) -> Option<String> {
    let decodificado = decodificar_entidades(bruto);
    let junto = decodificado
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ");
    if junto.is_empty() {
        return None;
    }
    if junto.chars().count() > TAMANHO_MAXIMO_TITULO {
        let cortado: String = junto.chars().take(TAMANHO_MAXIMO_TITULO - 1).collect();
        return Some(format!("{}…", cortado.trim_end()));
    }
    Some(junto)
}

/// Valor de um atributo dentro de uma tag (`content="..."`), com aspas simples ou duplas.
fn valor_do_atributo(tag: &str, tag_minuscula: &str, atributo: &str) -> Option<String> {
    let mut inicio_busca = 0;
    while let Some(rel) = tag_minuscula[inicio_busca..].find(atributo) {
        let pos = inicio_busca + rel;
        inicio_busca = pos + atributo.len();
        let anterior_ok = pos == 0 || tag_minuscula.as_bytes()[pos - 1].is_ascii_whitespace();
        let depois = tag_minuscula[pos + atributo.len()..].trim_start();
        if !anterior_ok || !depois.starts_with('=') {
            continue;
        }
        let deslocamento = tag.len() - depois.len() + 1;
        let valor = tag[deslocamento..].trim_start();
        let aspas = valor.chars().next()?;
        if aspas == '"' || aspas == '\'' {
            let fim = valor[1..].find(aspas)?;
            return Some(valor[1..1 + fim].to_string());
        }
        let fim = valor
            .find(|c: char| c.is_whitespace() || c == '>')
            .unwrap_or(valor.len());
        return Some(valor[..fim].to_string());
    }
    None
}

/// Título da página: og:title, depois twitter:title, depois <title>.
pub fn extrair_titulo(html: &str) -> Option<String> {
    // Minúsculas só em ASCII preservam os deslocamentos em bytes.
    let minusculo = html.to_ascii_lowercase();
    let mut posicao = 0;
    let mut twitter: Option<String> = None;
    while let Some(rel) = minusculo[posicao..].find("<meta") {
        let inicio = posicao + rel;
        let Some(fim_rel) = minusculo[inicio..].find('>') else {
            break;
        };
        let fim = inicio + fim_rel;
        let tag = &html[inicio..fim];
        let tag_min = &minusculo[inicio..fim];
        posicao = fim;
        let chave = valor_do_atributo(tag, tag_min, "property")
            .or_else(|| valor_do_atributo(tag, tag_min, "name"))
            .map(|c| c.to_ascii_lowercase());
        match chave.as_deref() {
            Some("og:title") => {
                if let Some(t) =
                    valor_do_atributo(tag, tag_min, "content").and_then(|v| limpar_titulo(&v))
                {
                    return Some(t);
                }
            }
            Some("twitter:title") if twitter.is_none() => {
                twitter =
                    valor_do_atributo(tag, tag_min, "content").and_then(|v| limpar_titulo(&v));
            }
            _ => {}
        }
    }
    if twitter.is_some() {
        return twitter;
    }
    let inicio_tag = minusculo.find("<title")?;
    let abre = inicio_tag + minusculo[inicio_tag..].find('>')? + 1;
    let fecha = abre + minusculo[abre..].find("</title")?;
    limpar_titulo(&html[abre..fecha])
}

fn cache() -> &'static Mutex<HashMap<String, PreviaLink>> {
    static CACHE: OnceLock<Mutex<HashMap<String, PreviaLink>>> = OnceLock::new();
    CACHE.get_or_init(|| Mutex::new(HashMap::new()))
}

fn cliente() -> Result<&'static reqwest::Client, String> {
    static CLIENTE: OnceLock<reqwest::Client> = OnceLock::new();
    if let Some(c) = CLIENTE.get() {
        return Ok(c);
    }
    let novo = reqwest::Client::builder()
        .timeout(TEMPO_LIMITE)
        .user_agent("Mozilla/5.0 (compatible; AI-Ecosystem-LinkPreview/1.0)")
        .build()
        .map_err(|e| format!("Não foi possível preparar a prévia do link: {e}"))?;
    Ok(CLIENTE.get_or_init(|| novo))
}

/// Baixa o começo da página e lê o título. Erros viram `None`: o card mostra só o domínio.
async fn buscar_titulo(url: &str) -> Option<String> {
    let cliente = cliente().ok()?;
    let mut resposta = cliente
        .get(url)
        .header("Accept", "text/html,application/xhtml+xml")
        .send()
        .await
        .ok()?;
    if !resposta.status().is_success() {
        return None;
    }
    let tipo = resposta
        .headers()
        .get(reqwest::header::CONTENT_TYPE)
        .and_then(|v| v.to_str().ok())
        .unwrap_or("")
        .to_ascii_lowercase();
    if !tipo.is_empty() && !tipo.contains("html") {
        return None;
    }
    let mut bytes: Vec<u8> = Vec::new();
    while let Ok(Some(pedaco)) = resposta.chunk().await {
        bytes.extend_from_slice(&pedaco);
        if bytes.len() >= LIMITE_BYTES_PAGINA {
            bytes.truncate(LIMITE_BYTES_PAGINA);
            break;
        }
    }
    extrair_titulo(&String::from_utf8_lossy(&bytes))
}

/// Prévia do link (domínio e título), com cache em memória durante a sessão do app.
#[tauri::command]
pub(crate) async fn link_previa(url: String) -> Result<PreviaLink, String> {
    let url = validar_url(&url, false)?;
    if let Some(previa) = cache().lock().ok().and_then(|c| c.get(&url).cloned()) {
        return Ok(previa);
    }
    let titulo = buscar_titulo(&url).await;
    let previa = PreviaLink {
        dominio: dominio_da_url(&url),
        titulo,
        url: url.clone(),
    };
    if let Ok(mut c) = cache().lock() {
        if c.len() >= LIMITE_CACHE {
            c.clear();
        }
        c.insert(url, previa.clone());
    }
    Ok(previa)
}

/// Abre um link http, https ou mailto no aplicativo padrão do sistema (navegador ou e-mail).
#[tauri::command]
pub(crate) async fn link_abrir_externo(url: String) -> Result<(), String> {
    let alvo = validar_url(&url, true)?;
    em_segundo_plano(move || {
        #[cfg(target_os = "windows")]
        {
            use windows::core::PCWSTR;
            use windows::Win32::UI::Shell::ShellExecuteW;
            use windows::Win32::UI::WindowsAndMessaging::SW_SHOWNORMAL;

            let op_utf16: Vec<u16> = "open\0".encode_utf16().collect();
            let alvo_utf16: Vec<u16> = alvo.encode_utf16().chain(std::iter::once(0)).collect();
            // SAFETY: os ponteiros UTF-16 terminam em NUL e permanecem válidos durante toda a chamada.
            let resultado = unsafe {
                ShellExecuteW(
                    None,
                    PCWSTR(op_utf16.as_ptr()),
                    PCWSTR(alvo_utf16.as_ptr()),
                    PCWSTR::null(),
                    PCWSTR::null(),
                    SW_SHOWNORMAL,
                )
            };
            if (resultado.0 as isize) <= 32 {
                return Err(format!(
                    "Não foi possível abrir o link no navegador (código {}).",
                    resultado.0 as isize
                ));
            }
            Ok(())
        }
        #[cfg(target_os = "macos")]
        {
            std::process::Command::new("open")
                .arg(&alvo)
                .spawn()
                .map(|_| ())
                .map_err(texto)
        }
        #[cfg(all(unix, not(target_os = "macos")))]
        {
            std::process::Command::new("xdg-open")
                .arg(&alvo)
                .spawn()
                .map(|_| ())
                .map_err(texto)
        }
    })
    .await
}

#[cfg(test)]
mod testes {
    use super::*;

    #[test]
    fn valida_esquemas() {
        assert!(validar_url("https://a.com/x", false).is_ok());
        assert!(validar_url("HTTP://a.com", false).is_ok());
        assert!(validar_url("mailto:a@b.com", false).is_err());
        assert!(validar_url("mailto:a@b.com", true).is_ok());
        assert!(validar_url("file:///c:/x", true).is_err());
        assert!(validar_url("javascript:alert(1)", true).is_err());
        assert!(validar_url("https://a.com/x y", true).is_err());
        assert!(validar_url("", true).is_err());
    }

    #[test]
    fn dominio_sem_www_porta_e_usuario() {
        assert_eq!(
            dominio_da_url("https://www.GitHub.com/a/b?c#d"),
            "github.com"
        );
        assert_eq!(
            dominio_da_url("http://user:pw@exemplo.com:8080/x"),
            "exemplo.com"
        );
        assert_eq!(
            dominio_da_url("https://globex.atlassian.net"),
            "globex.atlassian.net"
        );
    }

    #[test]
    fn prefere_og_title() {
        let html = r#"<html><head><title>Fallback</title>
            <meta property="og:title" content="Título &amp; mais"></head></html>"#;
        assert_eq!(extrair_titulo(html).as_deref(), Some("Título & mais"));
    }

    #[test]
    fn usa_twitter_e_depois_title() {
        let html = r#"<meta name='twitter:title' content='Tw'><title>T</title>"#;
        assert_eq!(extrair_titulo(html).as_deref(), Some("Tw"));
        let html = "<HTML><TITLE>\n  Página   &#8212; Exemplo\n</TITLE>";
        assert_eq!(extrair_titulo(html).as_deref(), Some("Página — Exemplo"));
        assert_eq!(extrair_titulo("<p>sem título</p>"), None);
        assert_eq!(extrair_titulo("<title>   </title>"), None);
    }

    #[test]
    fn corta_titulo_longo() {
        let longo = "a".repeat(400);
        let t = extrair_titulo(&format!("<title>{longo}</title>")).unwrap();
        assert_eq!(t.chars().count(), TAMANHO_MAXIMO_TITULO);
        assert!(t.ends_with('…'));
    }

    #[test]
    fn entidades_desconhecidas_ficam() {
        assert_eq!(
            decodificar_entidades("a &foo; b & c &lt;"),
            "a &foo; b & c <"
        );
    }
}
