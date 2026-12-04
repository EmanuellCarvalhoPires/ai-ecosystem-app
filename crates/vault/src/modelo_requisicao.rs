//! Extração, análise e resolução de blocos ```http de modelos de requisição.

use std::collections::HashSet;
use std::sync::LazyLock;

use percent_encoding::{utf8_percent_encode, AsciiSet, NON_ALPHANUMERIC};
use regex::{Captures, Regex};
use serde_json::{Map, Value};

use crate::instancias::Instancia;
use crate::placeholders::{contar_tentativas, encontrar, tem_texto_tipo_placeholder};
use crate::preparo::EntradaRequisicao;

/// Conjunto de caracteres que NÃO são escapados pelo `encodeURIComponent` do JS:
/// `A-Z a-z 0-9 - _ . ! ~ * ' ( )`.
const CONJUNTO_ENCODE_URI_COMPONENT: &AsciiSet = &NON_ALPHANUMERIC
    .remove(b'-')
    .remove(b'_')
    .remove(b'.')
    .remove(b'!')
    .remove(b'~')
    .remove(b'*')
    .remove(b'\'')
    .remove(b'(')
    .remove(b')');

static REGEX_ABERTURA_CERCA: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"^(```+|~~~+)[ \t]*([A-Za-z0-9_+-]*).*$").expect("regex de cerca válida")
});

static REGEX_PRIMEIRA_LINHA: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"^([A-Za-z]+)\s+(\S+)(?:\s+HTTP/[\d.]+)?$").expect("regex de linha HTTP válida")
});

static REGEX_COMENTARIO: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"^\s*(#|//)").expect("regex de comentário válida"));

static REGEX_CABECALHO: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"^([!#$%&'*+.^_`|~0-9A-Za-z-]+)[ \t]*:[ \t]?(.*)$")
        .expect("regex de cabeçalho válida")
});

static REGEX_TOKEN: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(
        r"\{\{\s*(?:service\.([A-Za-z0-9_-]+(?:\.[A-Za-z0-9_-]+)*)|param:([A-Za-z_][A-Za-z0-9_]*)(?:\s*\|\s*inject_service\s*:\s*([A-Za-z0-9_-]+(?:\.[A-Za-z0-9_-]+)*))?)\s*\}\}",
    )
    .expect("regex de token válida")
});

static REGEX_PARAM_EXATO: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"^\{\{\s*param:([A-Za-z_][A-Za-z0-9_]*)\s*\}\}$").expect("regex param exato válida")
});

static REGEX_INJECT_MARCADOR: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"\{\{\s*inject\s*:\s*([A-Za-z0-9_-]+)\s*\}\}").expect("regex inject válida")
});

static REGEX_INJECT_TENTATIVA: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"(?i)\{\{\s*inject\s*:").expect("regex inject tentativa válida"));

static REGEX_JSON_CT: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"(?i)json").expect("regex content-type json válida"));

static REGEX_STRIP_PLACEHOLDER: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(?i)\{\{\s*(secret|basic|bearer)\s*:[^}]*\}\}")
        .expect("regex strip placeholder válida")
});

const METODOS_SUPORTADOS: &[&str] = &["GET", "HEAD", "OPTIONS", "POST", "PUT", "PATCH", "DELETE"];

/// Modelo analisado de um bloco ```http (ou ```rest).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ModeloRequisicao {
    pub metodo: String,
    pub url: String,
    pub cabecalhos: Vec<(String, String)>,
    pub corpo: Option<String>,
}

/// Extrai o primeiro bloco cercado de código cujo idioma é `http` ou `rest` (sem diferenciar maiúsculas).
pub fn extrair_bloco_http(markdown: &str) -> Option<String> {
    let normalizado = markdown.replace("\r\n", "\n");
    let linhas: Vec<&str> = normalizado.split('\n').collect();
    let mut i = 0;

    while i < linhas.len() {
        if let Some(cap) = REGEX_ABERTURA_CERCA.captures(linhas[i]) {
            let cerca = cap.get(1).expect("cerca").as_str();
            let lang = cap.get(2).map_or("", |m| m.as_str());
            let mut j = i + 1;
            while j < linhas.len() {
                let linha_sem_espacos_fim = linhas[j].trim_end_matches([' ', '\t']);
                if linha_sem_espacos_fim == cerca {
                    if lang.eq_ignore_ascii_case("http") || lang.eq_ignore_ascii_case("rest") {
                        return Some(linhas[i + 1..j].join("\n"));
                    }
                    i = j;
                    break;
                }
                j += 1;
            }
        }
        i += 1;
    }

    None
}

impl ModeloRequisicao {
    /// Analisa o conteúdo interno de um bloco ```http em método, URL, cabeçalhos e corpo opcional.
    pub fn analisar(bloco: &str) -> Result<ModeloRequisicao, String> {
        let linhas: Vec<&str> = bloco
            .split('\n')
            .map(|l| l.strip_suffix('\r').unwrap_or(l))
            .collect();

        let mut i = 0;
        while i < linhas.len()
            && (linhas[i].trim().is_empty() || REGEX_COMENTARIO.is_match(linhas[i]))
        {
            i += 1;
        }
        if i >= linhas.len() {
            return Err("The ```http block of request note is empty.".to_string());
        }

        let primeira = linhas[i].trim();
        let (metodo, url) = if let Some(cap) = REGEX_PRIMEIRA_LINHA.captures(primeira) {
            (cap[1].to_uppercase(), cap[2].to_string())
        } else if primeira.chars().any(char::is_whitespace) {
            return Err(format!(
                "First line of request note must be \"METHOD URL\", e.g. \"GET https://api.example.com/items\". Got: {primeira}"
            ));
        } else {
            ("GET".to_string(), primeira.to_string())
        };

        if !METODOS_SUPORTADOS.contains(&metodo.as_str()) {
            return Err(format!("request note: unsupported method {metodo}."));
        }
        i += 1;

        let mut cabecalhos = Vec::new();
        while i < linhas.len() {
            let linha = linhas[i];
            if linha.trim().is_empty() {
                i += 1;
                break;
            }
            let Some(cap) = REGEX_CABECALHO.captures(linha) else {
                return Err(format!(
                    "request note: invalid header line \"{linha}\". Use \"Name: value\", then a blank line before the body."
                ));
            };
            cabecalhos.push((cap[1].to_string(), cap[2].trim().to_string()));
            i += 1;
        }

        let corpo_bruto = linhas[i..].join("\n");
        let corpo_aparado = corpo_bruto.trim_end();
        let corpo = if corpo_aparado.is_empty() {
            None
        } else {
            Some(corpo_aparado.to_string())
        };

        Ok(ModeloRequisicao {
            metodo,
            url,
            cabecalhos,
            corpo,
        })
    }
}

/// Resolve um `ModeloRequisicao` preenchendo `{{service.*}}`, `{{param:*}}` e `inject_service`.
/// Placeholders de segredo (`{{secret:...}}`, `{{basic:...}}`, `{{bearer:...}}`) permanecem no retorno.
pub fn resolver(
    modelo: &ModeloRequisicao,
    instancia: &Instancia,
    args: &Map<String, Value>,
) -> Result<EntradaRequisicao, String> {
    let injetaveis = params_injetaveis(modelo);

    for (chave, valor) in args {
        let texto = match valor {
            Value::String(s) => s.clone(),
            Value::Object(_) | Value::Array(_) => valor.to_string(),
            _ => String::new(),
        };
        if tem_texto_tipo_placeholder(&texto) {
            return Err(format!(
                "Argument \"{chave}\" contains a secret placeholder. Placeholders may only come from service or request notes."
            ));
        }
        if !injetaveis.contains(chave) && REGEX_INJECT_TENTATIVA.is_match(&texto) {
            return Err(format!(
                "Argument \"{chave}\" contains an {{{{inject:...}}}} marker, but request note does not declare {{{{param:{chave}|inject_service:...}}}} in the body."
            ));
        }
    }

    let url = resolver_url(&modelo.url, instancia, args)?;

    let mut cabecalhos = Vec::with_capacity(modelo.cabecalhos.len());
    for (nome, bruto) in &modelo.cabecalhos {
        let resolvido = substituir_tokens(bruto, |cap| {
            if let Some(svc) = cap.get(1) {
                return resolver_service_escalar(instancia, svc.as_str());
            }
            rejeitar_inject(cap.get(3).map(|m| m.as_str()))?;
            let nome_param = cap.get(2).expect("param").as_str();
            let v = obter_param(args, nome_param)?;
            para_escalar(v, nome_param)
        })?;

        if resolvido.contains('\r') || resolvido.contains('\n') {
            return Err(format!("Header {nome} would contain a line break."));
        }
        cabecalhos.push((nome.clone(), resolvido));
    }

    let corpo = if let Some(tpl_corpo) = &modelo.corpo {
        let content_type = cabecalhos
            .iter()
            .rev()
            .find(|(k, _)| k.eq_ignore_ascii_case("content-type"))
            .map_or("", |(_, v)| v.as_str());
        let eh_json =
            REGEX_JSON_CT.is_match(content_type) || tpl_corpo.trim_start().starts_with(['[', '{']);

        let preenchido = substituir_tokens(tpl_corpo, |cap| {
            if let Some(svc) = cap.get(1) {
                return resolver_service_escalar(instancia, svc.as_str());
            }
            let nome_param = cap.get(2).expect("param").as_str();
            let mut v = obter_param(args, nome_param)?.clone();
            if let Some(mapa_path) = cap.get(3) {
                let path_str = mapa_path.as_str();
                let mapa = obter_mapa_inject(instancia, path_str)?;
                v = injetar_em(&v, &mapa, path_str, &instancia.nome_nota)?;
            }
            match v {
                Value::String(s) => {
                    if eh_json {
                        let json_str = serde_json::to_string(&s).map_err(|e| e.to_string())?;
                        Ok(json_str[1..json_str.len() - 1].to_string())
                    } else {
                        Ok(s)
                    }
                }
                Value::Number(n) => Ok(n.to_string()),
                Value::Bool(b) => Ok(b.to_string()),
                outro => serde_json::to_string(&outro).map_err(|e| e.to_string()),
            }
        })?;

        if eh_json {
            let limpo = REGEX_STRIP_PLACEHOLDER.replace_all(&preenchido, "x");
            if let Err(erro) = serde_json::from_str::<Value>(&limpo) {
                return Err(format!(
                    "request note: the body is not valid JSON after filling the parameters ({erro}). Strings go inside quotes: \"{{{{param:x}}}}\"; numbers, booleans, objects and arrays go without quotes."
                ));
            }
        }

        Some(preenchido)
    } else {
        None
    };

    Ok(EntradaRequisicao {
        metodo: modelo.metodo.clone(),
        url,
        cabecalhos,
        corpo,
    })
}

fn substituir_tokens(
    texto: &str,
    mut f: impl FnMut(&Captures<'_>) -> Result<String, String>,
) -> Result<String, String> {
    let mut saida = String::with_capacity(texto.len());
    let mut ultimo = 0;
    for cap in REGEX_TOKEN.captures_iter(texto) {
        let completo = cap.get(0).expect("match completo");
        saida.push_str(&texto[ultimo..completo.start()]);
        saida.push_str(&f(&cap)?);
        ultimo = completo.end();
    }
    saida.push_str(&texto[ultimo..]);
    Ok(saida)
}

fn params_injetaveis(modelo: &ModeloRequisicao) -> HashSet<String> {
    let mut conjunto = HashSet::new();
    let Some(corpo) = &modelo.corpo else {
        return conjunto;
    };
    for cap in REGEX_TOKEN.captures_iter(corpo) {
        if let (Some(param), Some(_)) = (cap.get(2), cap.get(3)) {
            conjunto.insert(param.as_str().to_string());
        }
    }
    conjunto
}

fn valor_servico<'a>(campos: &'a Map<String, Value>, path: &str) -> Option<&'a Value> {
    if let Some(direto) = campos.get(path) {
        return Some(direto);
    }
    let mut partes = path.split('.');
    let primeiro = partes.next()?;
    let mut atual = campos.get(primeiro)?;
    for parte in partes {
        match atual {
            Value::Object(obj) => atual = obj.get(parte)?,
            _ => return None,
        }
    }
    Some(atual)
}

fn buscar_propriedade_servico<'a>(
    instancia: &'a Instancia,
    path: &str,
) -> Result<&'a Value, String> {
    let Some(valor) = valor_servico(&instancia.campos, path) else {
        return Err(format!(
            "Service note \"{}\" has no property \"{path}\".",
            instancia.nome_nota
        ));
    };
    let vazio = match valor {
        Value::Null => true,
        Value::String(s) => s.is_empty(),
        _ => false,
    };
    if vazio {
        return Err(format!(
            "Service note \"{}\" has no property \"{path}\".",
            instancia.nome_nota
        ));
    }
    Ok(valor)
}

fn resolver_service_escalar(instancia: &Instancia, path: &str) -> Result<String, String> {
    let valor = buscar_propriedade_servico(instancia, path)?;
    match valor {
        Value::String(s) => Ok(s.clone()),
        Value::Number(n) => Ok(n.to_string()),
        Value::Bool(b) => Ok(b.to_string()),
        _ => Err(format!(
            "Property \"{path}\" of \"{}\" must be text or a number. For a nested value use {{{{service.{path}.<key>}}}}.",
            instancia.nome_nota
        )),
    }
}

fn obter_mapa_inject(instancia: &Instancia, path: &str) -> Result<Map<String, Value>, String> {
    let valor = buscar_propriedade_servico(instancia, path)?;
    let Value::Object(obj) = valor else {
        return Err(format!(
            "Property \"{path}\" of \"{}\" must be a map of key: value for inject_service.",
            instancia.nome_nota
        ));
    };

    let mut mapa = Map::new();
    for (chave, val) in obj {
        let Some(texto) = val.as_str().filter(|s| !s.is_empty()) else {
            return Err(format!(
                "Key \"{chave}\" of \"{path}\" in \"{}\" must be text, e.g. \"{{{{bearer:NAME}}}}\".",
                instancia.nome_nota
            ));
        };
        if tem_texto_tipo_placeholder(texto) && contar_tentativas(texto) != encontrar(texto).len() {
            return Err(format!(
                "Key \"{chave}\" of \"{path}\" in \"{}\" has a malformed placeholder. Use {{{{secret:NAME}}}}, {{{{basic:NAME}}}} or {{{{bearer:NAME}}}}.",
                instancia.nome_nota
            ));
        }
        mapa.insert(chave.clone(), Value::String(texto.to_string()));
    }

    Ok(mapa)
}

fn injetar_em(
    valor: &Value,
    mapa: &Map<String, Value>,
    mapa_path: &str,
    nome_servico: &str,
) -> Result<Value, String> {
    match valor {
        Value::String(texto) => {
            let tentativas = REGEX_INJECT_TENTATIVA.find_iter(texto).count();
            if tentativas == 0 {
                return Ok(Value::String(texto.clone()));
            }
            let validos = REGEX_INJECT_MARCADOR.find_iter(texto).count();
            if tentativas != validos {
                return Err("Malformed {{inject:...}} marker. Use {{inject:<key>}} with a key of the service note map.".to_string());
            }

            let mut saida = String::with_capacity(texto.len());
            let mut ultimo = 0;
            for cap in REGEX_INJECT_MARCADOR.captures_iter(texto) {
                let completo = cap.get(0).expect("match completo");
                let chave = &cap[1];
                let Some(substituto) = mapa.get(chave).and_then(Value::as_str) else {
                    let declaradas = if mapa.is_empty() {
                        "(none)".to_string()
                    } else {
                        mapa.keys().cloned().collect::<Vec<_>>().join(", ")
                    };
                    return Err(format!(
                        "\"{chave}\" is not declared in \"{mapa_path}\" of \"{nome_servico}\". Declared keys: {declaradas}."
                    ));
                };
                saida.push_str(&texto[ultimo..completo.start()]);
                saida.push_str(substituto);
                ultimo = completo.end();
            }
            saida.push_str(&texto[ultimo..]);
            Ok(Value::String(saida))
        }
        Value::Array(itens) => {
            let mut novos = Vec::with_capacity(itens.len());
            for item in itens {
                novos.push(injetar_em(item, mapa, mapa_path, nome_servico)?);
            }
            Ok(Value::Array(novos))
        }
        Value::Object(obj) => {
            let mut novo = Map::new();
            for (k, v) in obj {
                if REGEX_INJECT_TENTATIVA.is_match(k) {
                    return Err(
                        "{{inject:...}} markers may only appear in values, not in keys."
                            .to_string(),
                    );
                }
                novo.insert(k.clone(), injetar_em(v, mapa, mapa_path, nome_servico)?);
            }
            Ok(Value::Object(novo))
        }
        outro => Ok(outro.clone()),
    }
}

fn obter_param<'a>(args: &'a Map<String, Value>, nome: &str) -> Result<&'a Value, String> {
    args.get(nome)
        .filter(|v| !v.is_null())
        .ok_or_else(|| format!("request note needs a value for {{{{param:{nome}}}}}."))
}

fn rejeitar_inject(inject: Option<&str>) -> Result<(), String> {
    if inject.is_some() {
        return Err(
            "request note: inject_service is only allowed in the body, not in the URL or a header."
                .to_string(),
        );
    }
    Ok(())
}

fn para_escalar(valor: &Value, nome: &str) -> Result<String, String> {
    match valor {
        Value::String(s) => Ok(s.clone()),
        Value::Number(n) => Ok(n.to_string()),
        Value::Bool(b) => Ok(b.to_string()),
        Value::Array(itens) => {
            let partes: Vec<String> = itens
                .iter()
                .map(|x| match x {
                    Value::String(s) => s.clone(),
                    outro => outro.to_string(),
                })
                .collect();
            Ok(partes.join(","))
        }
        _ => Err(format!(
            "Argument \"{nome}\" is an object and cannot go in the URL or a header."
        )),
    }
}

fn codificar_uri_component(texto: &str) -> String {
    utf8_percent_encode(texto, CONJUNTO_ENCODE_URI_COMPONENT).to_string()
}

fn resolver_url(
    bruta: &str,
    instancia: &Instancia,
    args: &Map<String, Value>,
) -> Result<String, String> {
    let (parte_path, parte_query) = match bruta.find('?') {
        Some(idx) => (&bruta[..idx], &bruta[idx + 1..]),
        None => (bruta, ""),
    };

    let preencher = |trecho: &str| -> Result<String, String> {
        substituir_tokens(trecho, |cap| {
            if let Some(svc) = cap.get(1) {
                return resolver_service_escalar(instancia, svc.as_str());
            }
            rejeitar_inject(cap.get(3).map(|m| m.as_str()))?;
            let nome_param = cap.get(2).expect("param").as_str();
            let v = obter_param(args, nome_param)?;
            let texto = para_escalar(v, nome_param)?;
            Ok(codificar_uri_component(&texto))
        })
    };

    let path = preencher(parte_path)?;
    if parte_query.is_empty() {
        return Ok(path);
    }

    let mut pares = Vec::new();
    for par in parte_query.split('&') {
        if par.is_empty() {
            continue;
        }
        if let Some(eq) = par.find('=') {
            let chave = &par[..eq];
            let valor = &par[eq + 1..];
            if let Some(cap) = REGEX_PARAM_EXATO.captures(valor) {
                let nome_param = &cap[1];
                if args.get(nome_param).is_none_or(Value::is_null) {
                    continue;
                }
            }
            pares.push(format!("{}={}", preencher(chave)?, preencher(valor)?));
        } else {
            pares.push(preencher(par)?);
        }
    }

    if pares.is_empty() {
        Ok(path)
    } else {
        Ok(format!("{path}?{}", pares.join("&")))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn instancia_teste() -> Instancia {
        let mut campos = Map::new();
        campos.insert("url".into(), json!("https://acme.atlassian.net"));
        campos.insert("auth_token".into(), json!("{{basic:JIRA_ACME}}"));
        campos.insert(
            "automation_web_auth".into(),
            json!({ "bitbucket": "{{bearer:BB_ACME}}" }),
        );
        Instancia {
            id: "Acme".into(),
            nome_nota: "Jira - Acme".into(),
            caminho: "Instances/Jira - Acme.md".into(),
            campos,
        }
    }

    #[test]
    fn extrair_e_analisar_bloco_http_e_rest() {
        let md = "Texto antes\n```json\n{\"a\":1}\n```\n```HTTP\r\n# comentário\r\nPOST {{service.url}}/rest/api/3/issue HTTP/1.1\r\nAuthorization: {{service.auth_token}}\r\nContent-Type: application/json\r\n\r\n{\"summary\": \"{{param:summary}}\"}\r\n```\n";
        let bloco = extrair_bloco_http(md).expect("bloco http");
        let modelo = ModeloRequisicao::analisar(&bloco).expect("modelo válido");
        assert_eq!(modelo.metodo, "POST");
        assert_eq!(modelo.url, "{{service.url}}/rest/api/3/issue");
        assert_eq!(
            modelo.cabecalhos,
            vec![
                ("Authorization".into(), "{{service.auth_token}}".into()),
                ("Content-Type".into(), "application/json".into()),
            ]
        );
        assert_eq!(
            modelo.corpo.as_deref(),
            Some("{\"summary\": \"{{param:summary}}\"}")
        );

        let rest = "~~~rest\n{{service.url}}/ping\n~~~\n";
        let modelo_rest =
            ModeloRequisicao::analisar(&extrair_bloco_http(rest).expect("bloco rest"))
                .expect("rest get");
        assert_eq!(modelo_rest.metodo, "GET");
        assert_eq!(modelo_rest.url, "{{service.url}}/ping");
    }

    #[test]
    fn resolver_url_codifica_path_e_remove_query_opcional() {
        let inst = instancia_teste();
        let modelo = ModeloRequisicao {
            metodo: "GET".into(),
            url: "{{service.url}}/rest/api/3/issue/{{param:key}}?fields={{param:fields}}&expand={{param:expand}}".into(),
            cabecalhos: vec![
                ("Authorization".into(), "{{service.auth_token}}".into()),
                ("Accept".into(), "application/json".into()),
            ],
            corpo: None,
        };
        let mut args = Map::new();
        args.insert("key".into(), json!("PROJ 1/2"));
        args.insert("expand".into(), json!("names,schema"));

        let entrada = resolver(&modelo, &inst, &args).expect("resolver");
        assert_eq!(
            entrada.url,
            "https://acme.atlassian.net/rest/api/3/issue/PROJ%201%2F2?expand=names%2Cschema"
        );
        assert_eq!(
            entrada.cabecalhos[0],
            ("Authorization".into(), "{{basic:JIRA_ACME}}".into())
        );

        // Todos os query params opcionais ausentes removem o '?'.
        let mut so_key = Map::new();
        so_key.insert("key".into(), json!("ACME-1"));
        let entrada2 = resolver(&modelo, &inst, &so_key).expect("sem query");
        assert_eq!(
            entrada2.url,
            "https://acme.atlassian.net/rest/api/3/issue/ACME-1"
        );
    }

    #[test]
    fn resolver_corpo_json_e_inject_service() {
        let inst = instancia_teste();
        let modelo = ModeloRequisicao {
            metodo: "POST".into(),
            url: "{{service.url}}/rule".into(),
            cabecalhos: vec![("Content-Type".into(), "application/json".into())],
            corpo: Some(
                "{\"title\":\"{{param:title}}\",\"count\":{{param:count}},\"rule\":{{param:rule|inject_service:automation_web_auth}}}"
                    .into(),
            ),
        };
        let mut args = Map::new();
        args.insert("title".into(), json!("Linha 1\n\"Aspas\""));
        args.insert("count".into(), json!(42));
        args.insert(
            "rule".into(),
            json!({"headers": [{"name": "Authorization", "value": "{{inject:bitbucket}}"}]}),
        );

        let entrada = resolver(&modelo, &inst, &args).expect("corpo json");
        let corpo = entrada.corpo.expect("tem corpo");
        let json_val: Value = serde_json::from_str(&corpo).expect("json válido");
        assert_eq!(json_val["title"], json!("Linha 1\n\"Aspas\""));
        assert_eq!(json_val["count"], json!(42));
        assert_eq!(
            json_val["rule"]["headers"][0]["value"],
            json!("{{bearer:BB_ACME}}")
        );
    }

    #[test]
    fn recusa_placeholder_secreto_e_inject_nao_declarado_em_argumentos() {
        let inst = instancia_teste();
        let modelo = ModeloRequisicao {
            metodo: "GET".into(),
            url: "{{service.url}}/items/{{param:id}}".into(),
            cabecalhos: Vec::new(),
            corpo: None,
        };

        let mut args_secret = Map::new();
        args_secret.insert("id".into(), json!("{{secret:API_KEY}}"));
        let err = resolver(&modelo, &inst, &args_secret).expect_err("recusar secret");
        assert!(err.contains("secret placeholder"));

        let mut args_inject = Map::new();
        args_inject.insert("id".into(), json!("{{inject:bitbucket}}"));
        let err_inj = resolver(&modelo, &inst, &args_inject).expect_err("recusar inject");
        assert!(err_inj.contains("inject_service"));
    }
}
