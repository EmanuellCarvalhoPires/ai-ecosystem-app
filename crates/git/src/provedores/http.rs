//! Camada HTTP autenticada sobre `CofreSegredos::requisicao`: placeholders `{{bearer:NOME}}` /
//! `{{basic:NOME}}` resolvidos dentro do processo do cofre; resposta e erros sempre redigidos.

use std::collections::HashMap;
use std::sync::{Arc, OnceLock};

use ai_ecosystem_core::segredos::{CofreSegredos, MetadadosSegredo, PedidoHttpInterno};
use percent_encoding::{utf8_percent_encode, NON_ALPHANUMERIC};
use regex::Regex;
use serde_json::{json, Value};

use crate::credencial::redigir_texto;
use crate::erros::{codigo_http, ErroGit, ResultadoGit};
use crate::repositorios::IdProvedor;
use crate::MODULO;

pub const USER_AGENT: &str = "ai-ecosystem-git";
pub const TIMEOUT_HTTP_MS: u64 = 30_000;

#[derive(Debug, Clone)]
pub struct RespostaHttp {
    pub status: u16,
    pub cabecalhos: HashMap<String, String>,
    pub corpo: String,
}

/// Contexto HTTP autenticado de uma chamada a um provedor.
pub struct ContextoHttp<'a> {
    pub cofre: &'a Arc<dyn CofreSegredos>,
    pub nome_secret: String,
    pub tipo_secret: String,
}

impl<'a> ContextoHttp<'a> {
    /// Monta o valor do cabeçalho `Authorization` com placeholder do Environment Keys.
    pub fn valor_authorization(&self) -> ResultadoGit<String> {
        validar_nome_secret(&self.nome_secret)?;
        let kind = if self.tipo_secret.eq_ignore_ascii_case("basic") {
            "basic"
        } else {
            "bearer"
        };
        Ok(format!("{{{{{kind}:{}}}}}", self.nome_secret))
    }

    pub fn redigir(&self, texto: &str) -> String {
        redigir_texto(texto, Some(self.cofre), &[])
    }

    /// Executa a requisição através do `CofreSegredos::requisicao`.
    pub async fn requisitar(
        &self,
        metodo: &str,
        url: &str,
        cabecalhos_extras: Vec<(String, String)>,
        corpo: Option<String>,
        corpo_cru: bool,
    ) -> ResultadoGit<RespostaHttp> {
        if self.cofre.esta_travado() {
            return Err(ErroGit::remoto(
                "cofre_bloqueado",
                "O cofre de segredos está bloqueado. Desbloqueie o app para acessar o provedor.",
                None,
                None,
            ));
        }

        let auth = self.valor_authorization()?;
        let mut cabecalhos: Vec<(String, String)> = Vec::with_capacity(cabecalhos_extras.len() + 4);
        cabecalhos.push(("Authorization".to_string(), auth));
        cabecalhos.push(("User-Agent".to_string(), USER_AGENT.to_string()));
        let tem_accept = cabecalhos_extras
            .iter()
            .any(|(k, _)| k.eq_ignore_ascii_case("accept"));
        if !tem_accept {
            cabecalhos.push(("Accept".to_string(), "application/json".to_string()));
        }
        let tem_ct = cabecalhos_extras
            .iter()
            .any(|(k, _)| k.eq_ignore_ascii_case("content-type"));
        if corpo.is_some() && !corpo_cru && !tem_ct {
            cabecalhos.push(("Content-Type".to_string(), "application/json".to_string()));
        }
        cabecalhos.extend(cabecalhos_extras);

        let pedido = PedidoHttpInterno {
            metodo: metodo.to_string(),
            url: url.to_string(),
            cabecalhos,
            corpo,
            tempo_limite_ms: Some(TIMEOUT_HTTP_MS),
            corpo_cru,
        };

        let resp = self
            .cofre
            .requisicao(pedido, MODULO)
            .await
            .map_err(|erro| mapear_erro_cofre(&erro, |t| self.redigir(t)))?;

        let mut mapa = HashMap::new();
        for (k, v) in resp.cabecalhos {
            mapa.insert(k.to_lowercase(), v);
        }

        Ok(RespostaHttp {
            status: resp.status,
            cabecalhos: mapa,
            corpo: self.redigir(&resp.corpo),
        })
    }
}

fn regex_nome_secret() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    RE.get_or_init(|| Regex::new(r"^[A-Za-z_][A-Za-z0-9_]{0,63}$").expect("regex secret"))
}

pub fn validar_nome_secret(nome: &str) -> ResultadoGit<()> {
    if !regex_nome_secret().is_match(nome) {
        return Err(ErroGit::argumento(
            "Nome de secret inválido. Use letras, números e _ (máximo 64), sem começar por número.",
        ));
    }
    Ok(())
}

/// Localiza a secret adequada para o provedor nos metadados do cofre (ou usa a configurada).
pub fn localizar_secret_provedor(
    cofre: &Arc<dyn CofreSegredos>,
    provedor: IdProvedor,
    configurada: Option<&str>,
) -> ResultadoGit<MetadadosSegredo> {
    if cofre.esta_travado() {
        return Err(ErroGit::remoto(
            "cofre_bloqueado",
            "O cofre de segredos está bloqueado. Desbloqueie o app para acessar o provedor.",
            None,
            None,
        ));
    }
    let lista = cofre.listar_metadados();
    if let Some(nome) = configurada.map(str::trim).filter(|s| !s.is_empty()) {
        if let Some(m) = lista.iter().find(|m| m.nome == nome) {
            return Ok(m.clone());
        }
        return Ok(MetadadosSegredo {
            nome: nome.to_string(),
            tipo: "token".to_string(),
            hosts: Vec::new(),
            descricao: String::new(),
        });
    }

    let host_alvo = match provedor {
        IdProvedor::Github => "github.com",
        IdProvedor::Bitbucket => "bitbucket.org",
    };
    if let Some(m) = lista
        .iter()
        .find(|m| m.hosts.iter().any(|h| h.to_lowercase().contains(host_alvo)))
    {
        return Ok(m.clone());
    }

    let prefixo = match provedor {
        IdProvedor::Github => "GITHUB",
        IdProvedor::Bitbucket => "BITBUCKET",
    };
    if let Some(m) = lista
        .iter()
        .find(|m| m.nome.to_uppercase().contains(prefixo))
    {
        return Ok(m.clone());
    }

    Err(ErroGit::remoto(
        "secret_nao_configurada",
        format!(
            "Nenhuma secret do {} está configurada no cofre de segredos.",
            provedor.nome_exibicao()
        ),
        None,
        Some(Value::String(
            "Configure uma secret para o provedor no Environment Keys.".to_string(),
        )),
    ))
}

fn mapear_erro_cofre(erro: &str, redigir: impl Fn(&str) -> String) -> ErroGit {
    let limpo = redigir(erro);
    let lower = limpo.to_lowercase();
    if lower.contains("travado") || lower.contains("bloqueado") || lower.contains("locked") {
        return ErroGit::remoto(
            "cofre_bloqueado",
            "O cofre de segredos está bloqueado.",
            None,
            None,
        );
    }
    if lower.contains("unknown_secret")
        || lower.contains("não encontrada")
        || lower.contains("nao encontrada")
    {
        return ErroGit::remoto(
            "secret_nao_configurada",
            "A secret configurada não existe no Environment Keys.",
            None,
            None,
        );
    }
    if lower.contains("host") && (lower.contains("permit") || lower.contains("recus")) {
        return ErroGit::remoto("politica_secret", limpo, None, None);
    }
    ErroGit::remoto(
        "rede",
        format!("Falha de rede ao chamar o provedor: {limpo}"),
        None,
        None,
    )
}

/// Extrai mensagem de erro do corpo JSON do GitHub ou Bitbucket.
pub fn mensagem_provedor(corpo: &str) -> Option<String> {
    let valor: Value = serde_json::from_str(corpo).ok()?;
    let obj = valor.as_object()?;
    let mut partes: Vec<String> = Vec::new();
    if let Some(erro) = obj.get("error") {
        if let Some(eo) = erro.as_object() {
            if let Some(m) = eo
                .get("message")
                .and_then(Value::as_str)
                .filter(|s| !s.is_empty())
            {
                partes.push(m.to_string());
            }
            if let Some(d) = eo
                .get("detail")
                .and_then(Value::as_str)
                .filter(|s| !s.is_empty())
            {
                partes.push(d.to_string());
            }
        } else if let Some(s) = erro.as_str().filter(|s| !s.is_empty()) {
            partes.push(s.to_string());
        }
    }
    if let Some(m) = obj
        .get("message")
        .and_then(Value::as_str)
        .filter(|s| !s.is_empty())
    {
        partes.push(m.to_string());
    }
    if let Some(erros) = obj.get("errors").and_then(Value::as_array) {
        for e in erros {
            if let Some(s) = e.as_str() {
                partes.push(s.to_string());
            } else if let Some(m) = e.get("message").and_then(Value::as_str) {
                partes.push(m.to_string());
            }
        }
    }
    partes.dedup();
    if partes.is_empty() {
        return None;
    }
    let texto = partes.join("; ");
    if texto.chars().count() > 300 {
        let corte: String = texto.chars().take(300).collect();
        Some(format!("{corte}..."))
    } else {
        Some(texto)
    }
}

/// Converte resposta HTTP não-2xx em [`ErroGit::Remoto`] com código `provedor_http_<status>`.
pub fn erro_http(
    provedor: IdProvedor,
    resp: &RespostaHttp,
    redigir: impl Fn(&str) -> String,
) -> ErroGit {
    let nome = provedor.nome_exibicao();
    let status = resp.status;
    let detalhe = mensagem_provedor(&resp.corpo)
        .map(|m| format!(" Detalhe do {nome}: {}", redigir(&m)))
        .unwrap_or_default();
    let codigo = codigo_http(status);
    let dica_cred = Some(Value::String(
        "Confira o token da secret e as permissões dele no provedor.".to_string(),
    ));

    match status {
        401 => ErroGit::remoto(
            codigo,
            format!("O {nome} recusou as credenciais (401).{detalhe}"),
            Some(status),
            dica_cred,
        ),
        403 | 429 => {
            let rate = status == 429
                || resp.cabecalhos.get("x-ratelimit-remaining").map(String::as_str) == Some("0")
                || resp.cabecalhos.contains_key("retry-after");
            if rate {
                let quando = resp
                    .cabecalhos
                    .get("retry-after")
                    .map(|s| format!(" Tente de novo em {s} s."))
                    .unwrap_or_else(|| " Tente de novo em alguns minutos.".to_string());
                ErroGit::remoto(
                    codigo,
                    format!("O {nome} limitou as requisições ({status}).{quando}{detalhe}"),
                    Some(status),
                    None,
                )
            } else {
                ErroGit::remoto(
                    codigo,
                    format!("Sem permissão no {nome} (403): a secret não tem acesso a esta operação.{detalhe}"),
                    Some(status),
                    dica_cred,
                )
            }
        }
        404 => ErroGit::remoto(
            codigo,
            format!("Não encontrado no {nome} (404): o repositório, o PR ou a branch não existe, ou a secret não enxerga o repositório.{detalhe}"),
            Some(status),
            dica_cred,
        ),
        409 => ErroGit::remoto(
            codigo,
            format!("Conflito no {nome} (409): o estado do PR ou da branch mudou ou impede a operação.{detalhe}"),
            Some(status),
            None,
        ),
        422 => ErroGit::remoto(
            codigo,
            format!("O {nome} recusou os dados enviados (422).{detalhe}"),
            Some(status),
            None,
        ),
        500..=599 => ErroGit::remoto(
            codigo,
            format!("O {nome} falhou ({status}). Tente de novo em instantes.{detalhe}"),
            Some(status),
            None,
        ),
        _ => ErroGit::remoto(
            codigo,
            format!("O {nome} respondeu {status}.{detalhe}"),
            Some(status),
            None,
        ),
    }
}

pub fn garantir_ok(
    provedor: IdProvedor,
    resp: RespostaHttp,
    redigir: impl Fn(&str) -> String,
) -> ResultadoGit<RespostaHttp> {
    if (200..300).contains(&resp.status) {
        Ok(resp)
    } else {
        Err(erro_http(provedor, &resp, redigir))
    }
}

pub fn analisar_json(resp: &RespostaHttp) -> ResultadoGit<Value> {
    serde_json::from_str(&resp.corpo).map_err(|_| {
        ErroGit::remoto(
            "resposta_invalida",
            "O provedor devolveu uma resposta que não é JSON válido.",
            Some(resp.status),
            None,
        )
    })
}

pub fn codificar_segmento(texto: &str) -> String {
    utf8_percent_encode(texto, NON_ALPHANUMERIC).to_string()
}

pub fn dica_fora_da_lista(provedor: IdProvedor, nome_secret: &str) -> Value {
    match provedor {
        IdProvedor::Bitbucket => {
            json!({ "mcp": "Bitbucket", "usar": "search_vault_tools + run_vault_tool" })
        }
        IdProvedor::Github => json!({
            "usar": "http_request",
            "cabecalho": format!("Authorization: {{{{bearer:{nome_secret}}}}}"),
            "host": "api.github.com",
        }),
    }
}
