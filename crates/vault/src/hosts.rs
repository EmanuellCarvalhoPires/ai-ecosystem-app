//! Validação e casamento de hosts permitidos e regras de URL de destino.

use regex::Regex;
use std::sync::LazyLock;
use url::Url;

/// Sufixos onde cada subdomínio pertence a um cliente diferente.
/// Um curinga nestes sufixos pode alcançar ambientes de outros clientes.
pub const SUFIXOS_MULTITENANT: &[&str] = &[
    "atlassian.net",
    "jira.com",
    "amazonaws.com",
    "s3.amazonaws.com",
    "cloudfront.net",
    "azurewebsites.net",
    "azure-api.net",
    "blob.core.windows.net",
    "cloudapp.azure.com",
    "appspot.com",
    "run.app",
    "web.app",
    "firebaseapp.com",
    "firebaseio.com",
    "herokuapp.com",
    "github.io",
    "githubusercontent.com",
    "gitlab.io",
    "vercel.app",
    "netlify.app",
    "pages.dev",
    "workers.dev",
    "onrender.com",
    "fly.dev",
    "railway.app",
    "supabase.co",
    "myshopify.com",
    "zendesk.com",
    "freshdesk.com",
    "salesforce.com",
    "force.com",
    "my.salesforce.com",
    "service-now.com",
    "slack.com",
    "monday.com",
    "notion.site",
    "ngrok.io",
    "ngrok-free.app",
    "trycloudflare.com",
];

/// Sufixos públicos de segundo nível (ex.: "*.com.br" tratado como "*.com").
const SEGUNDO_NIVEL_PUBLICO: &[&str] = &[
    "com.br", "net.br", "org.br", "gov.br", "co.uk", "org.uk", "com.au", "net.au", "co.jp",
    "co.nz", "com.mx", "com.ar", "co.in", "com.cn", "co.za",
];

static REGEX_ESQUEMA: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"^[a-zA-Z][a-zA-Z0-9+.-]*://").expect("regex de esquema válida"));

static REGEX_PORTA: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"^(.*):(\d{1,5})$").expect("regex de porta válida"));

static REGEX_CAMINHO_AMBIGUO: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"(?i)%2f|%5c|\\").expect("regex de caminho ambíguo válida"));

/// Representação de um padrão de host analisado.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PadraoAnalisado {
    pub curinga: bool,
    pub host: String,
    pub porta: Option<String>,
    pub prefixo_caminho: Option<String>,
}

/// Risco identificado no uso de curinga (*.dominio).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RiscoCuringa {
    SufixoPublico,
    Multitenant,
}

/// Normaliza um nome de host: minúsculas, sem espaços e sem ponto final.
pub fn normalizar_host(host: &str) -> String {
    host.trim().to_lowercase().trim_end_matches('.').to_string()
}

/// Analisa uma string de padrão de destino (ex.: "api.example.com/v1/*", "*.example.com", "example.com:8443").
pub fn analisar_padrao(padrao: &str) -> Option<PadraoAnalisado> {
    let p = padrao.trim();
    if p.is_empty() {
        return None;
    }

    let sem_esquema = REGEX_ESQUEMA.replace(p, "");
    let slash_idx = sem_esquema.find('/');
    let (parte_host, parte_caminho) = match slash_idx {
        Some(idx) => (&sem_esquema[..idx], &sem_esquema[idx..]),
        None => (sem_esquema.as_ref(), ""),
    };

    let mut h = parte_host.to_lowercase();
    let curinga = h.starts_with("*.");
    if curinga {
        h = h[2..].to_string();
    }
    if h.is_empty() || h.contains('*') || h.contains('@') {
        return None;
    }

    let mut porta = None;
    if !h.starts_with('[') {
        if let Some(caps) = REGEX_PORTA.captures(&h.clone()) {
            porta = caps.get(2).map(|m| m.as_str().to_string());
            if let Some(host_mat) = caps.get(1) {
                h = host_mat.as_str().to_string();
            }
        }
    }

    let dummy_url = format!("https://{}", h);
    let parsed_dummy = Url::parse(&dummy_url).ok()?;
    let host = normalizar_host(parsed_dummy.host_str()?);
    if host.is_empty() {
        return None;
    }

    let prefixo_caminho = normalizar_prefixo_caminho(parte_caminho)?;

    Some(PadraoAnalisado {
        curinga,
        host,
        porta,
        prefixo_caminho,
    })
}

fn normalizar_prefixo_caminho(caminho_bruto: &str) -> Option<Option<String>> {
    if caminho_bruto.is_empty() {
        return Some(None);
    }

    let sem_query = caminho_bruto.split(['?', '#']).next().unwrap_or("");
    let mut path = sem_query;
    if path.ends_with("/*") {
        path = &path[..path.len() - 2];
    } else if path.ends_with('*') {
        return None;
    }

    if path.contains('*') {
        return None;
    }

    let dummy_str = format!(
        "https://placeholder.invalid{}",
        if path.starts_with('/') {
            path.to_string()
        } else {
            format!("/{}", path)
        }
    );
    let dummy_url = Url::parse(&dummy_str).ok()?;
    let normalizado = dummy_url.path().trim_end_matches('/');

    if normalizado.is_empty() {
        Some(None)
    } else {
        Some(Some(normalizado.to_string()))
    }
}

/// Identifica se um padrão com curinga oferece risco de segurança (sufixo público ou multitenant).
pub fn risco_curinga(padrao: &str) -> Option<RiscoCuringa> {
    let parsed = analisar_padrao(padrao)?;
    if !parsed.curinga {
        return None;
    }

    let rotulos: Vec<&str> = parsed.host.split('.').collect();
    if rotulos.len() == 1 || SEGUNDO_NIVEL_PUBLICO.contains(&parsed.host.as_str()) {
        return Some(RiscoCuringa::SufixoPublico);
    }

    if SUFIXOS_MULTITENANT
        .iter()
        .any(|s| parsed.host == *s || parsed.host.ends_with(&format!(".{}", s)))
    {
        return Some(RiscoCuringa::Multitenant);
    }

    None
}

/// Valida se uma string de padrão é sintaticamente correta e não utiliza curinga em sufixo público.
pub fn validar_padrao(padrao: &str) -> Result<(), String> {
    let parsed =
        analisar_padrao(padrao).ok_or_else(|| format!("Invalid host pattern: {}.", padrao))?;
    if parsed.curinga && risco_curinga(padrao) == Some(RiscoCuringa::SufixoPublico) {
        return Err(format!(
            "Wildcard on public suffix not allowed: {}.",
            padrao
        ));
    }
    Ok(())
}

/// Retorna mensagem de alerta caso o padrão use curinga sobre plataforma compartilhada (multitenant).
pub fn alerta_multitenant(padrao: &str) -> Option<String> {
    if risco_curinga(padrao) == Some(RiscoCuringa::Multitenant) {
        Some(format!("{padrao} also matches other customers' tenants."))
    } else {
        None
    }
}

fn porta_padrao(url: &Url) -> &'static str {
    if url.scheme() == "http" {
        "80"
    } else {
        "443"
    }
}

fn tem_caminho_ambiguo(caminho: &str) -> bool {
    REGEX_CAMINHO_AMBIGUO.is_match(caminho)
}

/// Verifica se o caminho da URL atende ao prefixo especificado.
pub fn caminho_casa(prefixo: Option<&str>, caminho: &str) -> bool {
    let Some(pref) = prefixo else {
        return true;
    };
    if tem_caminho_ambiguo(caminho) {
        return false;
    }
    caminho == pref || caminho.starts_with(&format!("{}/", pref))
}

/// Verifica se uma URL atende ao padrão especificado.
pub fn url_casa_padrao(url: &Url, padrao: &str) -> bool {
    let Some(parsed) = analisar_padrao(padrao) else {
        return false;
    };
    if risco_curinga(padrao) == Some(RiscoCuringa::SufixoPublico) {
        return false;
    }

    let Some(url_host_str) = url.host_str() else {
        return false;
    };
    let host = normalizar_host(url_host_str);

    let host_ok = if parsed.curinga {
        host.ends_with(&format!(".{}", parsed.host)) && host.len() > parsed.host.len() + 1
    } else {
        host == parsed.host
    };

    if !host_ok {
        return false;
    }

    let url_porta = match url.port() {
        Some(p) => p.to_string(),
        None => porta_padrao(url).to_string(),
    };
    let porta_esperada = parsed.porta.as_deref().unwrap_or_else(|| porta_padrao(url));

    if url_porta != porta_esperada {
        return false;
    }

    caminho_casa(parsed.prefixo_caminho.as_deref(), url.path())
}

/// Verifica se uma URL atende a pelo menos um dos padrões da lista permitida.
pub fn url_permitida(url: &Url, padroes: &[String]) -> bool {
    padroes.iter().any(|p| url_casa_padrao(url, p))
}

/// Verifica se o destino da URL é localhost (127.0.0.1, [::1] ou localhost).
pub fn eh_localhost(url: &Url) -> bool {
    let Some(host) = url.host_str() else {
        return false;
    };
    let h = normalizar_host(host);
    h == "localhost" || h == "127.0.0.1" || h == "[::1]" || h == "::1"
}

/// Verifica se o esquema da URL é permitido pelas políticas do cofre:
/// HTTPS é obrigatório para internet; HTTP simples só para localhost se explicitamente habilitado.
pub fn esquema_permitido(url: &Url, http_localhost: bool) -> bool {
    if url.scheme() == "http" {
        http_localhost && eh_localhost(url)
    } else {
        url.scheme() == "https"
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn regras_hosts_curinga_e_sufixo() {
        assert_eq!(
            risco_curinga("*.atlassian.net"),
            Some(RiscoCuringa::Multitenant)
        );
        assert_eq!(
            risco_curinga("*.s3.amazonaws.com"),
            Some(RiscoCuringa::Multitenant)
        );
        assert_eq!(risco_curinga("*.example.com"), None);
        assert_eq!(risco_curinga("acme.atlassian.net"), None);
        assert_eq!(risco_curinga("*.com"), Some(RiscoCuringa::SufixoPublico));
        assert_eq!(risco_curinga("*.com.br"), Some(RiscoCuringa::SufixoPublico));

        assert!(validar_padrao("*.com").is_err());
        assert!(validar_padrao("*.com.br").is_err());
        assert!(validar_padrao("*.atlassian.net").is_ok());

        let url_com = Url::parse("https://anything.com/").unwrap();
        assert!(!url_casa_padrao(&url_com, "*.com"));

        assert_eq!(
            alerta_multitenant("*.atlassian.net"),
            Some("*.atlassian.net also matches other customers' tenants.".to_string())
        );
        assert_eq!(alerta_multitenant("*.example.com"), None);
    }

    #[test]
    fn prefixos_de_caminho() {
        let pattern = "api.example.com/v1/workspaces/123/*";
        let parsed = analisar_padrao(pattern).expect("analisa padrao");
        assert_eq!(
            parsed.prefixo_caminho.as_deref(),
            Some("/v1/workspaces/123")
        );

        let u = |s: &str| Url::parse(s).unwrap();
        assert!(url_casa_padrao(
            &u("https://api.example.com/v1/workspaces/123"),
            pattern
        ));
        assert!(url_casa_padrao(
            &u("https://api.example.com/v1/workspaces/123/items?x=1"),
            pattern
        ));
        assert!(!url_casa_padrao(
            &u("https://api.example.com/v1/workspaces/1234"),
            pattern
        ));
        assert!(!url_casa_padrao(
            &u("https://api.example.com/v1/workspaces/999/items"),
            pattern
        ));
        assert!(!url_casa_padrao(
            &u("https://api.example.com/v1/workspaces/123/../../admin"),
            pattern
        ));
        assert!(!url_casa_padrao(
            &u("https://api.example.com/v1/workspaces/123%2F..%2Fadmin"),
            pattern
        ));
        assert!(!url_casa_padrao(
            &u("https://api.example.com/v1/workspaces/123/%2e%2e/%2e%2e/admin"),
            pattern
        ));

        assert!(!validar_padrao("api.example.com/v1/*/items").is_ok());
    }

    #[test]
    fn portas_e_esquemas() {
        let padrao_porta = "api.example.com:8443";
        let u1 = Url::parse("https://api.example.com:8443/test").unwrap();
        let u2 = Url::parse("https://api.example.com/test").unwrap();
        assert!(url_casa_padrao(&u1, padrao_porta));
        assert!(!url_casa_padrao(&u2, padrao_porta));

        let local_http = Url::parse("http://127.0.0.1:8080/").unwrap();
        let local_host = Url::parse("http://localhost:8080/").unwrap();
        let remote_http = Url::parse("http://api.example.com/").unwrap();
        let remote_https = Url::parse("https://api.example.com/").unwrap();

        assert!(eh_localhost(&local_http));
        assert!(eh_localhost(&local_host));
        assert!(!eh_localhost(&remote_http));

        assert!(esquema_permitido(&local_http, true));
        assert!(!esquema_permitido(&local_http, false));
        assert!(!esquema_permitido(&remote_http, true));
        assert!(esquema_permitido(&remote_https, false));
    }
}
