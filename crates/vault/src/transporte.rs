//! Transporte HTTP com redirecionamentos manuais (porte de `secrets/transport.ts` do plugin).
//!
//! Um redirecionamento só é seguido quando a revalidação permite, para que um segredo nunca chegue
//! a um destino que não esteja liberado para ele.

use std::sync::OnceLock;
use std::time::Duration;

use regex::Regex;
use reqwest::redirect::Policy;
use reqwest::{Client, Method};
use url::Url;
use zeroize::Zeroizing;

use crate::preparo::{ErroPolitica, RequisicaoPreparada};

/// Tempo limite padrão de uma requisição HTTP.
pub const TEMPO_LIMITE_PADRAO: Duration = Duration::from_secs(30);

/// Tamanho máximo do corpo lido da resposta (o que passar disso é cortado).
pub const RESPOSTA_MAXIMA: usize = 10 * 1024 * 1024;

/// Quantidade máxima de redirecionamentos seguidos.
pub const REDIRECIONAMENTOS_MAXIMOS: usize = 5;

/// Falha de rede ou de transporte (código `upstream_error` na resposta da tool).
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
#[error("{0}")]
pub struct ErroEnvio(pub String);

/// Resposta HTTP como veio da rede, antes da redação.
pub struct RespostaBruta {
    pub status: u16,
    pub status_text: String,
    /// Nomes em minúsculas; cabeçalhos repetidos são juntados com ", ".
    pub cabecalhos: Vec<(String, String)>,
    pub corpo: Vec<u8>,
    pub truncado: bool,
    pub url_final: String,
}

impl std::fmt::Debug for RespostaBruta {
    // O corpo pode ecoar segredos: o Debug mostra só o tamanho.
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("RespostaBruta")
            .field("status", &self.status)
            .field("cabecalhos_count", &self.cabecalhos.len())
            .field("corpo_bytes", &self.corpo.len())
            .field("truncado", &self.truncado)
            .finish()
    }
}

/// Tipos de conteúdo devolvidos como texto (igual ao `TEXT_TYPES` do plugin).
fn tipos_texto() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    RE.get_or_init(|| {
        Regex::new(
            r"(?i-u)^(text/|application/(json|xml|javascript|x-www-form-urlencoded|graphql)|application/vnd\.github(\.v3)?\.(diff|patch)\b|[\w.-]+/[\w.+-]*\+(json|xml)\b)",
        )
        .expect("regex dos tipos de texto")
    })
}

/// Como o corpo vai na resposta: "text", "base64" (imagens) ou "omitted" (qualquer outro binário).
/// Content-type vazio conta como texto.
pub fn codificacao_do_corpo(content_type: &str) -> &'static str {
    if content_type.is_empty() || tipos_texto().is_match(content_type) {
        return "text";
    }
    if content_type
        .as_bytes()
        .get(..6)
        .is_some_and(|prefixo| prefixo.eq_ignore_ascii_case(b"image/"))
    {
        "base64"
    } else {
        "omitted"
    }
}

/// Envia a requisição já preparada, com os limites padrão do plugin.
///
/// `revalidar(proxima, status)` é chamado antes de cada redirecionamento: `Err` = não seguir
/// (a resposta 3xx é devolvida como está).
pub async fn enviar(
    req: &RequisicaoPreparada,
    tempo_limite: Duration,
    revalidar: &(dyn Fn(&Url, u16) -> Result<(), ErroPolitica> + Sync),
) -> Result<RespostaBruta, ErroEnvio> {
    enviar_com_limites(
        req,
        tempo_limite,
        RESPOSTA_MAXIMA,
        REDIRECIONAMENTOS_MAXIMOS,
        revalidar,
    )
    .await
}

/// Igual a [`enviar`], com os limites de corpo e de redirecionamentos parametrizáveis (usado nos testes).
pub async fn enviar_com_limites(
    req: &RequisicaoPreparada,
    tempo_limite: Duration,
    resposta_maxima: usize,
    redirecionamentos_maximos: usize,
    revalidar: &(dyn Fn(&Url, u16) -> Result<(), ErroPolitica> + Sync),
) -> Result<RespostaBruta, ErroEnvio> {
    let cliente = Client::builder()
        .redirect(Policy::none())
        // O plugin (Node) não usa proxy: o app também não, e assim o localhost nunca passa por um.
        .no_proxy()
        .build()
        .map_err(|e| ErroEnvio(descrever_erro(&e, tempo_limite)))?;

    let mut url = Url::parse(&req.url)
        .map_err(|_| ErroEnvio("url is not a valid absolute URL.".to_string()))?;
    let mut metodo = req.metodo.clone();
    let mut corpo: Option<Zeroizing<String>> = req.corpo.clone();
    let mut cabecalhos: Vec<(String, Zeroizing<String>)> = req.cabecalhos.clone();

    let mut redirecionamentos = 0usize;
    loop {
        let res = enviar_uma_vez(
            &cliente,
            &metodo,
            &url,
            &cabecalhos,
            corpo.as_deref().map(String::as_str),
            tempo_limite,
            resposta_maxima,
        )
        .await?;

        let local = res
            .cabecalhos
            .iter()
            .find(|(k, _)| k == "location")
            .map(|(_, v)| v.clone())
            .unwrap_or_default();

        if (300..400).contains(&res.status) && res.status != 304 && !local.is_empty() {
            if let Some(proxima) = proxima_url(
                &url,
                &local,
                redirecionamentos,
                redirecionamentos_maximos,
                res.status,
                revalidar,
            ) {
                if res.status == 303
                    || ((res.status == 301 || res.status == 302) && metodo == "POST")
                {
                    metodo = "GET".to_string();
                    corpo = None;
                    cabecalhos.retain(|(k, _)| {
                        !k.eq_ignore_ascii_case("content-type")
                            && !k.eq_ignore_ascii_case("content-length")
                    });
                }
                url = proxima;
                redirecionamentos += 1;
                continue;
            }
        }

        return Ok(RespostaBruta {
            url_final: url.to_string(),
            ..res
        });
    }
}

/// Decide se o redirecionamento é seguido e devolve a nova URL (`None` = parar e devolver o 3xx).
fn proxima_url(
    atual: &Url,
    local: &str,
    ja_seguidos: usize,
    maximo: usize,
    status: u16,
    revalidar: &(dyn Fn(&Url, u16) -> Result<(), ErroPolitica> + Sync),
) -> Option<Url> {
    if ja_seguidos >= maximo {
        return None;
    }
    let proxima = atual.join(local).ok()?;
    if proxima.scheme() != "https" && proxima.scheme() != "http" {
        return None;
    }
    // Nunca de https para http.
    if atual.scheme() == "https" && proxima.scheme() == "http" {
        return None;
    }
    if !proxima.username().is_empty() || proxima.password().is_some() {
        return None;
    }
    revalidar(&proxima, status).ok()?;
    Some(proxima)
}

/// Uma ida à rede, sem seguir redirecionamentos. O `url_final` fica vazio: quem chama preenche.
async fn enviar_uma_vez(
    cliente: &Client,
    metodo: &str,
    url: &Url,
    cabecalhos: &[(String, Zeroizing<String>)],
    corpo: Option<&str>,
    tempo_limite: Duration,
    resposta_maxima: usize,
) -> Result<RespostaBruta, ErroEnvio> {
    let metodo_http = Method::from_bytes(metodo.as_bytes())
        .map_err(|_| ErroEnvio(format!("Unsupported method {metodo}.")))?;
    let mut pedido = cliente
        .request(metodo_http, url.as_str())
        .timeout(tempo_limite);
    for (nome, valor) in cabecalhos {
        pedido = pedido.header(nome.as_str(), valor.as_str());
    }
    if let Some(texto) = corpo {
        pedido = pedido.body(texto.as_bytes().to_vec());
    }

    let mut resposta = pedido
        .send()
        .await
        .map_err(|e| ErroEnvio(descrever_erro(&e, tempo_limite)))?;

    let status = resposta.status();
    let mut planos: Vec<(String, String)> = Vec::new();
    for (nome, valor) in resposta.headers() {
        let nome = nome.as_str().to_ascii_lowercase();
        let valor = String::from_utf8_lossy(valor.as_bytes()).into_owned();
        match planos.iter_mut().find(|(k, _)| *k == nome) {
            Some((_, existente)) => {
                existente.push_str(", ");
                existente.push_str(&valor);
            }
            None => planos.push((nome, valor)),
        }
    }

    let mut bytes: Vec<u8> = Vec::new();
    let mut truncado = false;
    loop {
        match resposta.chunk().await {
            Ok(Some(pedaco)) => {
                if bytes.len() + pedaco.len() > resposta_maxima {
                    let cabe = resposta_maxima - bytes.len();
                    bytes.extend_from_slice(&pedaco[..cabe]);
                    truncado = true;
                    break;
                }
                bytes.extend_from_slice(&pedaco);
            }
            Ok(None) => break,
            Err(e) => return Err(ErroEnvio(descrever_erro(&e, tempo_limite))),
        }
    }

    Ok(RespostaBruta {
        status: status.as_u16(),
        status_text: status.canonical_reason().unwrap_or("").to_string(),
        cabecalhos: planos,
        corpo: bytes,
        truncado,
        url_final: String::new(),
    })
}

/// Mensagem de erro sem a URL (que pode carregar segredo) e com a cadeia de causas.
fn descrever_erro(erro: &reqwest::Error, tempo_limite: Duration) -> String {
    if erro.is_timeout() {
        return format!("Request timed out after {} ms.", tempo_limite.as_millis());
    }
    let mut partes: Vec<String> = Vec::new();
    let mut atual: Option<&(dyn std::error::Error + 'static)> = Some(erro);
    while let Some(e) = atual {
        let texto = e.to_string();
        if !partes.contains(&texto) {
            partes.push(texto);
        }
        atual = e.source();
    }
    let mut mensagem = partes.join(": ");
    // reqwest cita a URL entre parênteses no fim da mensagem de alguns erros.
    if let Some(url) = erro.url() {
        mensagem = mensagem.replace(url.as_str(), "<url>");
    }
    mensagem
}

#[cfg(test)]
mod testes {
    use super::*;

    fn sempre_seguir(_: &Url, _: u16) -> Result<(), ErroPolitica> {
        Ok(())
    }

    #[test]
    fn codificacao_segue_o_plugin() {
        assert_eq!(codificacao_do_corpo(""), "text");
        assert_eq!(codificacao_do_corpo("text/html; charset=utf-8"), "text");
        assert_eq!(codificacao_do_corpo("application/json"), "text");
        assert_eq!(codificacao_do_corpo("application/vnd.api+json"), "text");
        assert_eq!(codificacao_do_corpo("image/svg+xml"), "text");
        assert_eq!(
            codificacao_do_corpo("application/vnd.github.v3.diff"),
            "text"
        );
        assert_eq!(codificacao_do_corpo("image/png"), "base64");
        assert_eq!(codificacao_do_corpo("Image/PNG"), "base64");
        assert_eq!(codificacao_do_corpo("application/pdf"), "omitted");
        assert_eq!(codificacao_do_corpo("application/octet-stream"), "omitted");
        assert_eq!(codificacao_do_corpo("áéíóú/binário"), "omitted");
    }

    #[test]
    fn nunca_segue_de_https_para_http() {
        let base = Url::parse("https://api.exemplo.test/a").unwrap();
        assert!(proxima_url(
            &base,
            "http://api.exemplo.test/b",
            0,
            5,
            302,
            &sempre_seguir
        )
        .is_none());
        assert!(proxima_url(
            &base,
            "https://api.exemplo.test/b",
            0,
            5,
            302,
            &sempre_seguir
        )
        .is_some());
    }

    #[test]
    fn para_em_esquema_estranho_credencial_na_url_ou_limite() {
        let base = Url::parse("http://127.0.0.1:1/a").unwrap();
        assert!(proxima_url(&base, "ftp://127.0.0.1/b", 0, 5, 302, &sempre_seguir).is_none());
        assert!(proxima_url(&base, "http://u:p@127.0.0.1/b", 0, 5, 302, &sempre_seguir).is_none());
        assert!(proxima_url(&base, "/b", 5, 5, 302, &sempre_seguir).is_none());
        assert_eq!(
            proxima_url(&base, "/b", 4, 5, 302, &sempre_seguir)
                .unwrap()
                .as_str(),
            "http://127.0.0.1:1/b"
        );
    }

    #[test]
    fn revalidacao_negada_para_o_redirecionamento() {
        let base = Url::parse("http://127.0.0.1:1/a").unwrap();
        let negar = |_: &Url, _: u16| Err(ErroPolitica::host_not_allowed("não"));
        assert!(proxima_url(&base, "/b", 0, 5, 302, &negar).is_none());
    }
}
