//! Preparo e validação de requisições com segredos e valores.

use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::fmt;
use url::Url;
use zeroize::Zeroizing;

use crate::hosts::{eh_localhost, url_permitida};
use crate::modelo::{Aprovacao, Segredo, Valor};
use crate::placeholders::{
    contar_tentativas, encontrar, resolver, resolver_valor, tem_texto_tipo_placeholder,
    TipoPlaceholder,
};
use crate::redator::Redator;

/// Códigos de política de segurança (iguais aos do plugin Environment Keys).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CodigoPolitica {
    InvalidRequest,
    UnknownSecret,
    SecretNotPermitted,
    HostNotAllowed,
    InsecureScheme,
    PlacementNotAllowed,
    InvalidPlaceholder,
    SecretInBody,
}

impl CodigoPolitica {
    /// Retorna a string do código em snake_case (igual ao PolicyCode do TypeScript).
    pub fn as_str(&self) -> &'static str {
        match self {
            Self::InvalidRequest => "invalid_request",
            Self::UnknownSecret => "unknown_secret",
            Self::SecretNotPermitted => "secret_not_permitted",
            Self::HostNotAllowed => "host_not_allowed",
            Self::InsecureScheme => "insecure_scheme",
            Self::PlacementNotAllowed => "placement_not_allowed",
            Self::InvalidPlaceholder => "invalid_placeholder",
            Self::SecretInBody => "secret_in_body",
        }
    }
}

impl fmt::Display for CodigoPolitica {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

/// Erro de violação de política ou resolução de credenciais.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
#[error("{mensagem}")]
pub struct ErroPolitica {
    pub codigo: CodigoPolitica,
    pub mensagem: String,
}

impl ErroPolitica {
    pub fn novo(codigo: CodigoPolitica, mensagem: impl Into<String>) -> Self {
        Self {
            codigo,
            mensagem: mensagem.into(),
        }
    }

    pub fn invalid_request(mensagem: impl Into<String>) -> Self {
        Self::novo(CodigoPolitica::InvalidRequest, mensagem)
    }

    pub fn unknown_secret(mensagem: impl Into<String>) -> Self {
        Self::novo(CodigoPolitica::UnknownSecret, mensagem)
    }

    pub fn secret_not_permitted(mensagem: impl Into<String>) -> Self {
        Self::novo(CodigoPolitica::SecretNotPermitted, mensagem)
    }

    pub fn host_not_allowed(mensagem: impl Into<String>) -> Self {
        Self::novo(CodigoPolitica::HostNotAllowed, mensagem)
    }

    pub fn insecure_scheme(mensagem: impl Into<String>) -> Self {
        Self::novo(CodigoPolitica::InsecureScheme, mensagem)
    }

    pub fn placement_not_allowed(mensagem: impl Into<String>) -> Self {
        Self::novo(CodigoPolitica::PlacementNotAllowed, mensagem)
    }

    pub fn invalid_placeholder(mensagem: impl Into<String>) -> Self {
        Self::novo(CodigoPolitica::InvalidPlaceholder, mensagem)
    }

    pub fn secret_in_body(mensagem: impl Into<String>) -> Self {
        Self::novo(CodigoPolitica::SecretInBody, mensagem)
    }
}

/// Parâmetros de entrada para preparar uma requisição HTTP.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EntradaRequisicao {
    pub metodo: String,
    pub url: String,
    pub cabecalhos: Vec<(String, String)>,
    pub corpo: Option<String>,
}

/// Opções para a preparação da requisição.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct OpcoesPreparo {
    pub permitir_url_e_corpo: bool,
    pub corpo_cru: bool,
}

/// Decisão de seguir ou interromper um redirecionamento HTTP.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DecisaoRedirecionamento {
    Seguir,
    Parar,
}

/// Requisição HTTP após a resolução segura de placeholders e validação de políticas.
pub struct RequisicaoPreparada {
    pub metodo: String,
    pub url: Zeroizing<String>,
    pub cabecalhos: Vec<(String, Zeroizing<String>)>,
    pub corpo: Option<Zeroizing<String>>,
    pub segredos_usados: Vec<String>,
    pub valores_usados: Vec<String>,
    pub valores_fora_do_host: Vec<String>,
    pub segredos_com_qualquer_host: Vec<String>,
    pub precisa_aprovacao: bool,
    pub alvo_exibicao: String,
    pub posicao_url: bool,
    pub posicao_corpo: bool,
    pub origem_inicial: String,
}

impl fmt::Debug for RequisicaoPreparada {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("RequisicaoPreparada")
            .field("metodo", &self.metodo)
            .field("url", &"***")
            .field("cabecalhos_count", &self.cabecalhos.len())
            .field("tem_corpo", &self.corpo.is_some())
            .field("segredos_usados", &self.segredos_usados)
            .field("valores_usados", &self.valores_usados)
            .field("valores_fora_do_host", &self.valores_fora_do_host)
            .field(
                "segredos_com_qualquer_host",
                &self.segredos_com_qualquer_host,
            )
            .field("precisa_aprovacao", &self.precisa_aprovacao)
            .field("alvo_exibicao", &self.alvo_exibicao)
            .finish()
    }
}

impl RequisicaoPreparada {
    /// Avalia se um redirecionamento recebido (código HTTP 3xx) para `proxima` pode ser seguido.
    pub fn decisao_redirecionamento(
        &self,
        proxima: &Url,
        status: u16,
        segredos: &[Segredo],
        valores: &[Valor],
    ) -> DecisaoRedirecionamento {
        if self.segredos_usados.is_empty() && self.valores_usados.is_empty() {
            return DecisaoRedirecionamento::Seguir;
        }

        let mesma_origem = proxima.origin().ascii_serialization() == self.origem_inicial;
        let corpo_reenviado = status == 307 || status == 308;

        if !mesma_origem && (self.posicao_url || (self.posicao_corpo && corpo_reenviado)) {
            return DecisaoRedirecionamento::Parar;
        }

        for nome in &self.segredos_usados {
            if let Some(s) = segredos.iter().find(|s| &s.nome == nome) {
                if !mesma_origem && s.qualquer_host && !s.acesso_total {
                    return DecisaoRedirecionamento::Parar;
                }
                if !destino_permitido(s, proxima) {
                    return DecisaoRedirecionamento::Parar;
                }
            }
        }

        for nome in &self.valores_usados {
            if let Some(v) = valores.iter().find(|v| &v.nome == nome) {
                let aprovado = self.valores_fora_do_host.contains(&v.nome);
                if aprovado {
                    if !mesma_origem {
                        return DecisaoRedirecionamento::Parar;
                    }
                } else if !valor_destino_permitido(v, proxima) {
                    return DecisaoRedirecionamento::Parar;
                }

                if proxima.scheme() == "http" && !eh_localhost(proxima) {
                    return DecisaoRedirecionamento::Parar;
                }
            }
        }

        DecisaoRedirecionamento::Seguir
    }
}

const METODOS_VALIDOS: &[&str] = &["GET", "HEAD", "OPTIONS", "POST", "PUT", "PATCH", "DELETE"];
const METODOS_LEITURA: &[&str] = &["GET", "HEAD", "OPTIONS"];

fn indice_fim_autoridade(url: &str) -> usize {
    let scheme_end = url.find("://");
    let start = match scheme_end {
        Some(idx) => idx + 3,
        None => 0,
    };
    let rest = &url[start..];
    let cut = rest.find(['/', '?', '#']);
    match cut {
        Some(idx) => start + idx,
        None => url.len(),
    }
}

fn alvo_exibicao(url: &Url) -> String {
    let base = format!("{}{}", url.origin().ascii_serialization(), url.path());
    base.replace("%7B", "{")
        .replace("%7b", "{")
        .replace("%7D", "}")
        .replace("%7d", "}")
}

fn assert_bem_formado(texto: &str) -> Result<(), ErroPolitica> {
    if !tem_texto_tipo_placeholder(texto) {
        return Ok(());
    }
    let validos = encontrar(texto).len();
    let tentativas = contar_tentativas(texto);
    if tentativas != validos {
        return Err(ErroPolitica::invalid_placeholder(
            "Malformed placeholder. Use {{secret:NAME}}, {{basic:NAME}}, {{bearer:NAME}} or {{value:NAME}}.",
        ));
    }
    Ok(())
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Onde {
    Url,
    Header,
    Corpo,
}

fn checar_posicao(s: &Segredo, onde: Onde) -> Result<(), ErroPolitica> {
    match onde {
        Onde::Url => {
            if !s.posicao_url {
                return Err(ErroPolitica::placement_not_allowed(format!(
                    "{} may only be used in headers, not in the URL.",
                    s.nome
                )));
            }
        }
        Onde::Corpo => {
            if !s.posicao_corpo {
                return Err(ErroPolitica::placement_not_allowed(format!(
                    "{} may only be used in headers, not in the body.",
                    s.nome
                )));
            }
        }
        Onde::Header => {}
    }
    Ok(())
}

/// Verifica se o destino atende às regras do segredo (esquema, hosts, acesso total/qualquer host).
pub fn destino_permitido(s: &Segredo, url: &Url) -> bool {
    if url.scheme() == "http" {
        if !(s.http_localhost && eh_localhost(url)) {
            return false;
        }
    } else if url.scheme() != "https" {
        return false;
    }

    if s.acesso_total || s.qualquer_host {
        return true;
    }

    if s.hosts_permitidos.is_empty() {
        return false;
    }

    url_permitida(url, &s.hosts_permitidos)
}

fn checar_destino(s: &Segredo, url: &Url, display: &str) -> Result<(), ErroPolitica> {
    if s.hosts_permitidos.is_empty() && !s.qualquer_host && !s.acesso_total {
        return Err(ErroPolitica::host_not_allowed(format!(
            "{} has no allowed hosts configured.",
            s.nome
        )));
    }

    if url.scheme() == "http" && !(s.http_localhost && eh_localhost(url)) {
        return Err(ErroPolitica::insecure_scheme(format!(
            "{} can only be sent over https.",
            s.nome
        )));
    }

    if url.scheme() != "http" && url.scheme() != "https" {
        return Err(ErroPolitica::insecure_scheme(format!(
            "Unsupported scheme {}:",
            url.scheme()
        )));
    }

    if !destino_permitido(s, url) {
        return Err(ErroPolitica::host_not_allowed(format!(
            "{} is not allowed for {}. Allowed: {}.",
            s.nome,
            display,
            s.hosts_permitidos.join(", ")
        )));
    }

    Ok(())
}

/// Verifica se o destino atende aos hosts configurados no Value.
pub fn valor_destino_permitido(v: &Valor, url: &Url) -> bool {
    if v.hosts_permitidos.is_empty() {
        return false;
    }
    url_permitida(url, &v.hosts_permitidos)
}

fn checar_esquema_valor(v: &Valor, url: &Url) -> Result<(), ErroPolitica> {
    if url.scheme() == "http" && !eh_localhost(url) {
        return Err(ErroPolitica::insecure_scheme(format!(
            "{} can only be sent over https.",
            v.nome
        )));
    }

    if url.scheme() != "http" && url.scheme() != "https" {
        return Err(ErroPolitica::insecure_scheme(format!(
            "Unsupported scheme {}:",
            url.scheme()
        )));
    }

    Ok(())
}

/// Prepara uma requisição HTTP substituindo placeholders por valores do cofre e validando todas as políticas de segurança.
pub fn preparar(
    entrada: &EntradaRequisicao,
    segredos: &[Segredo],
    valores: &[Valor],
    opcoes: &OpcoesPreparo,
) -> Result<RequisicaoPreparada, ErroPolitica> {
    if entrada.url.trim().is_empty() {
        return Err(ErroPolitica::invalid_request("url is required."));
    }

    let metodo = if entrada.metodo.is_empty() {
        "GET".to_string()
    } else {
        entrada.metodo.to_uppercase()
    };

    if !METODOS_VALIDOS.contains(&metodo.as_str()) {
        return Err(ErroPolitica::invalid_request(format!(
            "Unsupported method {}.",
            metodo
        )));
    }

    // O esquema, host e porta nunca podem conter placeholders
    let fim_autoridade = indice_fim_autoridade(&entrada.url);
    if tem_texto_tipo_placeholder(&entrada.url[..fim_autoridade]) {
        return Err(ErroPolitica::placement_not_allowed(
            "Placeholders are not allowed in the scheme, host or port of the URL.",
        ));
    }

    let alvo_inicial = Url::parse(&entrada.url)
        .map_err(|_| ErroPolitica::invalid_request("url is not a valid absolute URL."))?;

    if !alvo_inicial.username().is_empty() || alvo_inicial.password().is_some() {
        return Err(ErroPolitica::invalid_request(
            "Credentials inside the URL are not allowed.",
        ));
    }

    let display = alvo_exibicao(&alvo_inicial);

    let mut usados: BTreeMap<String, Segredo> = BTreeMap::new();
    let mut valores_usados: BTreeMap<String, Valor> = BTreeMap::new();
    let mut posicao_url = false;
    let mut posicao_corpo = false;

    // Resolução em texto (URL, header ou corpo)
    let resolver_em = |texto: &str,
                       onde: Onde,
                       url_checar: &Url,
                       usados_mut: &mut BTreeMap<String, Segredo>,
                       valores_usados_mut: &mut BTreeMap<String, Valor>,
                       pos_url_mut: &mut bool,
                       pos_corpo_mut: &mut bool|
     -> Result<String, ErroPolitica> {
        assert_bem_formado(texto)?;
        let matches = encontrar(texto);
        if matches.is_empty() {
            return Ok(texto.to_string());
        }

        let mut out = String::with_capacity(texto.len());
        let mut last = 0;

        for m in matches {
            let segredo = segredos.iter().find(|s| s.nome == m.nome);
            let valor = if segredo.is_none() {
                valores.iter().find(|v| v.nome == m.nome)
            } else {
                None
            };

            if let Some(v) = valor {
                valores_usados_mut.insert(v.nome.clone(), v.clone());
                match onde {
                    Onde::Url => *pos_url_mut = true,
                    Onde::Corpo => *pos_corpo_mut = true,
                    Onde::Header => {}
                }
                out.push_str(&texto[last..m.inicio]);
                out.push_str(&resolver_valor(&m, v)?);
                last = m.fim;
                continue;
            }

            // {{value:N}} nunca resolve um segredo: recusa antes de qualquer checagem de destino.
            if m.tipo == TipoPlaceholder::Value {
                if let Some(s) = segredo {
                    resolver(&m, s)?;
                }
            }

            let s = segredo.ok_or_else(|| {
                ErroPolitica::unknown_secret(format!(
                    "No variable named {}. Call list_secrets to see the available keys.",
                    m.nome
                ))
            })?;

            if !opcoes.permitir_url_e_corpo {
                checar_posicao(s, onde)?;
            }

            checar_destino(s, url_checar, &display)?;

            usados_mut.insert(s.nome.clone(), s.clone());
            match onde {
                Onde::Url => *pos_url_mut = true,
                Onde::Corpo => *pos_corpo_mut = true,
                Onde::Header => {}
            }

            out.push_str(&texto[last..m.inicio]);
            out.push_str(&resolver(&m, s)?);
            last = m.fim;
        }

        out.push_str(&texto[last..]);
        Ok(out)
    };

    // 1. Resolve na URL
    let url_resolvida = resolver_em(
        &entrada.url,
        Onde::Url,
        &alvo_inicial,
        &mut usados,
        &mut valores_usados,
        &mut posicao_url,
        &mut posicao_corpo,
    )?;

    let url_final = Url::parse(&url_resolvida)
        .map_err(|_| ErroPolitica::invalid_request("url is not a valid absolute URL."))?;

    // Checa todos os segredos usados na URL final
    for s in usados.values() {
        checar_destino(s, &url_final, &display)?;
    }

    // 2. Resolve cabeçalhos
    let mut cabecalhos_preparados = Vec::new();
    for (nome, valor) in &entrada.cabecalhos {
        if tem_texto_tipo_placeholder(nome) {
            return Err(ErroPolitica::placement_not_allowed(
                "Placeholders are not allowed in header names.",
            ));
        }
        let valor_resolvido = resolver_em(
            valor,
            Onde::Header,
            &url_final,
            &mut usados,
            &mut valores_usados,
            &mut posicao_url,
            &mut posicao_corpo,
        )?;
        cabecalhos_preparados.push((nome.clone(), Zeroizing::new(valor_resolvido)));
    }

    // 3. Resolve corpo
    let corpo_preparado = if opcoes.corpo_cru {
        if let Some(ref corpo_str) = entrada.corpo {
            let redator = Redator::de_cofre(segredos, valores, "[REDACTED]");
            let (_, contagem) = redator.redigir(corpo_str);
            if contagem > 0 {
                return Err(ErroPolitica::secret_in_body(
                    "The body contains the value of a secret in Environment Keys, so it was not sent. Remove the value from the body.",
                ));
            }
            Some(Zeroizing::new(corpo_str.clone()))
        } else {
            None
        }
    } else if let Some(ref corpo_str) = entrada.corpo {
        let corpo_resolvido = resolver_em(
            corpo_str,
            Onde::Corpo,
            &url_final,
            &mut usados,
            &mut valores_usados,
            &mut posicao_url,
            &mut posicao_corpo,
        )?;
        Some(Zeroizing::new(corpo_resolvido))
    } else {
        None
    };

    // Validações de Values
    for v in valores_usados.values() {
        checar_esquema_valor(v, &url_final)?;
    }

    let valores_fora_do_host: Vec<String> = valores_usados
        .values()
        .filter(|v| !valor_destino_permitido(v, &url_final))
        .map(|v| v.nome.clone())
        .collect();

    let eh_metodo_leitura = METODOS_LEITURA.contains(&metodo.as_str());

    let precisa_aprovacao = !valores_fora_do_host.is_empty()
        || usados.values().any(|s| {
            !s.acesso_total
                && (s.qualquer_host
                    || s.aprovacao == Aprovacao::Always
                    || (s.aprovacao == Aprovacao::Writes && !eh_metodo_leitura))
        });

    let segredos_com_qualquer_host: Vec<String> = usados
        .values()
        .filter(|s| s.qualquer_host && !s.acesso_total)
        .map(|s| s.nome.clone())
        .collect();

    let origem_inicial = url_final.origin().ascii_serialization();

    Ok(RequisicaoPreparada {
        metodo,
        url: Zeroizing::new(url_resolvida),
        cabecalhos: cabecalhos_preparados,
        corpo: corpo_preparado,
        segredos_usados: usados.into_keys().collect(),
        valores_usados: valores_usados.into_keys().collect(),
        valores_fora_do_host,
        segredos_com_qualquer_host,
        precisa_aprovacao,
        alvo_exibicao: display,
        posicao_url,
        posicao_corpo,
        origem_inicial,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::modelo::{TipoSegredo, ValorSecreto};

    fn segredo_teste(
        nome: &str,
        hosts: Vec<&str>,
        posicao_url: bool,
        posicao_corpo: bool,
        qualquer_host: bool,
        acesso_total: bool,
    ) -> Segredo {
        Segredo {
            id: "s1".to_string(),
            nome: nome.to_string(),
            tipo: TipoSegredo::Token,
            usuario: None,
            valor: ValorSecreto::novo("super-secret-1234"),
            descricao: String::new(),
            hosts_permitidos: hosts.into_iter().map(String::from).collect(),
            qualquer_host,
            acesso_total,
            http_localhost: false,
            posicao_url,
            posicao_corpo,
            aprovacao: Aprovacao::Never,
            criado_em: "2026-01-01T00:00:00Z".to_string(),
            atualizado_em: "2026-01-01T00:00:00Z".to_string(),
            usado_em: None,
        }
    }

    #[test]
    fn bdd_unknown_secret_nao_existe() {
        let entrada = EntradaRequisicao {
            metodo: "GET".to_string(),
            url: "https://api.example.com/x".to_string(),
            cabecalhos: vec![(
                "Authorization".to_string(),
                "{{secret:NAO_EXISTE}}".to_string(),
            )],
            corpo: None,
        };
        let err = preparar(&entrada, &[], &[], &OpcoesPreparo::default()).unwrap_err();
        assert_eq!(err.codigo, CodigoPolitica::UnknownSecret);
        assert_eq!(
            err.mensagem,
            "No variable named NAO_EXISTE. Call list_secrets to see the available keys."
        );
    }

    #[test]
    fn bdd_host_not_allowed() {
        let s = segredo_teste(
            "API_KEY",
            vec!["api.exemplo.com"],
            false,
            false,
            false,
            false,
        );
        let entrada = EntradaRequisicao {
            metodo: "GET".to_string(),
            url: "https://outro.com/x".to_string(),
            cabecalhos: vec![(
                "Authorization".to_string(),
                "{{secret:API_KEY}}".to_string(),
            )],
            corpo: None,
        };
        let err = preparar(&entrada, &[s], &[], &OpcoesPreparo::default()).unwrap_err();
        assert_eq!(err.codigo, CodigoPolitica::HostNotAllowed);
        assert!(err
            .mensagem
            .contains("API_KEY is not allowed for https://outro.com/x."));
    }

    #[test]
    fn placeholder_na_autoridade_recusado() {
        let entrada = EntradaRequisicao {
            metodo: "GET".to_string(),
            url: "https://{{secret:HOST}}/api".to_string(),
            cabecalhos: vec![],
            corpo: None,
        };
        let err = preparar(&entrada, &[], &[], &OpcoesPreparo::default()).unwrap_err();
        assert_eq!(err.codigo, CodigoPolitica::PlacementNotAllowed);
        assert_eq!(
            err.mensagem,
            "Placeholders are not allowed in the scheme, host or port of the URL."
        );
    }

    #[test]
    fn placeholder_no_nome_do_header_recusado() {
        let entrada = EntradaRequisicao {
            metodo: "GET".to_string(),
            url: "https://api.example.com/x".to_string(),
            cabecalhos: vec![("{{secret:NAME}}".to_string(), "val".to_string())],
            corpo: None,
        };
        let err = preparar(&entrada, &[], &[], &OpcoesPreparo::default()).unwrap_err();
        assert_eq!(err.codigo, CodigoPolitica::PlacementNotAllowed);
        assert_eq!(
            err.mensagem,
            "Placeholders are not allowed in header names."
        );
    }

    #[test]
    fn placeholder_malformado() {
        let entrada = EntradaRequisicao {
            metodo: "GET".to_string(),
            url: "https://api.example.com/x".to_string(),
            cabecalhos: vec![("X-Key".to_string(), "{{secret:KEY".to_string())],
            corpo: None,
        };
        let err = preparar(&entrada, &[], &[], &OpcoesPreparo::default()).unwrap_err();
        assert_eq!(err.codigo, CodigoPolitica::InvalidPlaceholder);
        assert_eq!(
            err.mensagem,
            "Malformed placeholder. Use {{secret:NAME}}, {{basic:NAME}}, {{bearer:NAME}} or {{value:NAME}}."
        );
    }
}
