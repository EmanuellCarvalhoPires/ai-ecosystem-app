//! Indice de endpoints e geracao de dicas (`vault_tool_hint` / `via_tool`) para `http_request`.
//!
//! Porte de `compileEndpoint` / `matchEndpoint` (`tools/toolSearch.ts`) e `hintFor` (`tools/service.ts`).

use std::collections::{BTreeMap, BTreeSet};
use std::sync::{LazyLock, Mutex};

use regex::Regex;
use serde_json::{json, Map, Value};
use url::Url;

use crate::catalogo_api::{CatalogoApi, ToolApi};
use crate::modelo_requisicao::{extrair_bloco_http, ModeloRequisicao};

static REGEX_PLACEHOLDER_INICIAL: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"^\{\{[^}]*\}\}").expect("regex placeholder inicial valida"));
static REGEX_ORIGEM_HTTP: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"(?i)^https?://[^/]+").expect("regex origem http valida"));
static REGEX_TOKEN_PARAM: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(\{\{\s*param\s*:\s*[^}]+\}\}|\{[A-Za-z0-9_]+\})")
        .expect("regex token param valida")
});
static REGEX_PARAM_CHAVES: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"^\{\{\s*param\s*:\s*([^}]+?)\s*\}\}$").expect("regex param chaves valida")
});
static REGEX_PARAM_SIMPLES: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"^\{([A-Za-z0-9_]+)\}$").expect("regex param simples valida"));
static REGEX_PARAM_EXIBICAO: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"\{\{\s*param\s*:\s*([^}]+?)\s*\}\}").expect("regex param exibicao valida")
});
static REGEX_QUALQUER_PLACEHOLDER: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"\{\{[^}]*\}\}").expect("regex qualquer placeholder valida"));

/// Padrao compilado de um endpoint de tool de API do catalogo.
#[derive(Debug, Clone)]
pub struct PadraoEndpoint {
    pub tool_id: String,
    pub metodo: String,
    pub path: String,
    pub re: Regex,
    pub params: Vec<String>,
    pub literal: usize,
}

/// Resultado de casamento de uma URL contra um [`PadraoEndpoint`].
#[derive(Debug, Clone)]
pub struct MatchEndpoint {
    pub tool_id: String,
    pub metodo: String,
    pub path: String,
    pub literal: usize,
    pub args: Map<String, Value>,
}

/// Indice em memoria dos endpoints das tools de API presentes em [`CatalogoApi`].
#[derive(Debug, Clone, Default)]
pub struct IndiceEndpoints {
    padroes: Vec<PadraoEndpoint>,
}

impl IndiceEndpoints {
    /// Constroi o indice de endpoints a partir de `catalogo.tools` e `catalogo.requisicoes`.
    pub fn novo(catalogo: &CatalogoApi) -> Self {
        let mut padroes = Vec::new();
        for tool in catalogo.tools.values() {
            let Some(req_id) = tool.request_id.as_deref() else {
                continue;
            };
            let Some(req) = catalogo.requisicoes.get(req_id) else {
                continue;
            };

            let endpoint = if !req.metodo.trim().is_empty() && !req.path.trim().is_empty() {
                Some((req.metodo.clone(), req.path.clone()))
            } else {
                extrair_bloco_http(&req.descricao)
                    .and_then(|bloco| ModeloRequisicao::analisar(&bloco).ok())
                    .map(|modelo| (modelo.metodo, modelo.url))
            };

            let Some((metodo, path_bruto)) = endpoint else {
                continue;
            };
            if let Some(padrao) = compilar_endpoint(&tool.id, &metodo, &path_bruto) {
                padroes.push(padrao);
            }
        }
        Self { padroes }
    }

    /// Constroi um indice diretamente a partir de padroes compilados (util em testes).
    pub fn de_padroes(padroes: Vec<PadraoEndpoint>) -> Self {
        Self { padroes }
    }

    /// Retorna todos os padroes que casam `metodo` + `url`, do mais especifico para o menos especifico.
    pub fn casar(&self, metodo: &str, url: &str) -> Vec<MatchEndpoint> {
        casar_padroes(&self.padroes, metodo, url)
    }

    pub fn padroes(&self) -> &[PadraoEndpoint] {
        &self.padroes
    }
}

/// Compila o path de uma requisicao (com `{{service.*}}`, `{{param:x}}` ou `{x}`) em um matcher
/// ancorado no final do path da URL (`/?$`).
pub fn compilar_endpoint(tool_id: &str, metodo: &str, path_bruto: &str) -> Option<PadraoEndpoint> {
    let sem_query = path_bruto.split('?').next().unwrap_or("");
    let sem_base = REGEX_PLACEHOLDER_INICIAL.replace(sem_query, "");
    let path = REGEX_ORIGEM_HTTP.replace(&sem_base, "");

    let mut params = Vec::new();
    let mut literal = 0usize;
    let mut source = String::new();
    let mut ultimo = 0usize;

    for m in REGEX_TOKEN_PARAM.find_iter(&path) {
        let trecho = &path[ultimo..m.start()];
        adicionar_trecho_literal(trecho, &mut literal, &mut source);

        let peca = m.as_str();
        if let Some(cap) = REGEX_PARAM_CHAVES
            .captures(peca)
            .or_else(|| REGEX_PARAM_SIMPLES.captures(peca))
        {
            params.push(cap[1].to_string());
            source.push_str("([^/]+)");
        }
        ultimo = m.end();
    }
    adicionar_trecho_literal(&path[ultimo..], &mut literal, &mut source);

    if !source.starts_with('/') {
        return None;
    }

    let path_exibicao = REGEX_PARAM_EXIBICAO.replace_all(&path, "{$1}").into_owned();
    let re_fonte = format!("{}/?$", source.strip_suffix('/').unwrap_or(&source));
    let re = Regex::new(&re_fonte).ok()?;

    Some(PadraoEndpoint {
        tool_id: tool_id.to_string(),
        metodo: metodo.to_ascii_uppercase(),
        path: path_exibicao,
        re,
        params,
        literal,
    })
}

fn adicionar_trecho_literal(trecho: &str, literal: &mut usize, source: &mut String) {
    if trecho.is_empty() {
        return;
    }
    let sem_placeholders = REGEX_QUALQUER_PLACEHOLDER.replace_all(trecho, "");
    *literal += sem_placeholders.encode_utf16().count();

    let partes: Vec<&str> = REGEX_QUALQUER_PLACEHOLDER.split(trecho).collect();
    for (i, parte) in partes.iter().enumerate() {
        if i > 0 {
            source.push_str("[^/]*");
        }
        source.push_str(&regex::escape(parte));
    }
}

fn casar_padroes(padroes: &[PadraoEndpoint], metodo: &str, url: &str) -> Vec<MatchEndpoint> {
    let Some(pathname) = extrair_pathname_decodificado(url) else {
        return Vec::new();
    };
    let procurado = if metodo.is_empty() {
        "GET".to_string()
    } else {
        metodo.to_ascii_uppercase()
    };

    let mut saida = Vec::new();
    for padrao in padroes {
        if padrao.metodo != procurado {
            continue;
        }
        let Some(cap) = padrao.re.captures(&pathname) else {
            continue;
        };
        let mut args = Map::new();
        for (i, nome) in padrao.params.iter().enumerate() {
            if let Some(m) = cap.get(i + 1) {
                args.insert(nome.clone(), Value::String(m.as_str().to_string()));
            }
        }
        saida.push(MatchEndpoint {
            tool_id: padrao.tool_id.clone(),
            metodo: padrao.metodo.clone(),
            path: padrao.path.clone(),
            literal: padrao.literal,
            args,
        });
    }

    saida.sort_by_key(|a| std::cmp::Reverse(a.literal));
    saida
}

fn extrair_pathname_decodificado(url: &str) -> Option<String> {
    let parsed = Url::parse(url)
        .or_else(|_| Url::parse("https://x.invalid").and_then(|base| base.join(url)))
        .ok()?;
    decodificar_uri_preservando_reservados(parsed.path())
}

/// Equivalente ao `decodeURI` do JavaScript para o `pathname`: decodifica sequencias `%XX` UTF-8
/// validas mantendo caracteres reservados de URI (`;`, `/`, `?`, `:`, `@`, `&`, `=`, `+`, `$`, `,`, `#`).
fn decodificar_uri_preservando_reservados(entrada: &str) -> Option<String> {
    let bytes = entrada.as_bytes();
    let mut saida = String::with_capacity(entrada.len());
    let mut i = 0usize;

    while i < bytes.len() {
        if bytes[i] != b'%' {
            let resto = &entrada[i..];
            let ch = resto.chars().next()?;
            saida.push(ch);
            i += ch.len_utf8();
            continue;
        }

        // Decodifica bloco contiguo de escapes `%XX` para validar UTF-8 corretamente.
        let mut bloco = Vec::new();
        let inicio_bloco = i;
        while i < bytes.len() && bytes[i] == b'%' {
            if i + 2 >= bytes.len() {
                return None;
            }
            let h1 = (bytes[i + 1] as char).to_digit(16)?;
            let h2 = (bytes[i + 2] as char).to_digit(16)?;
            let byte = ((h1 << 4) | h2) as u8;

            // Preserva escape original se for ASCII reservado do `decodeURI`.
            if bloco.is_empty() && eh_reservado_uri(byte) {
                saida.push_str(&entrada[i..i + 3]);
                i += 3;
                break;
            }

            bloco.push(byte);
            i += 3;

            // Se o proximo `%XX` for reservado, encerramos o bloco UTF-8 aqui.
            if i + 2 < bytes.len() && bytes[i] == b'%' {
                let prox_h1 = (bytes[i + 1] as char).to_digit(16);
                let prox_h2 = (bytes[i + 2] as char).to_digit(16);
                if let (Some(a), Some(b)) = (prox_h1, prox_h2) {
                    if eh_reservado_uri(((a << 4) | b) as u8) {
                        break;
                    }
                }
            }
        }

        if !bloco.is_empty() {
            let texto = std::str::from_utf8(&bloco).ok()?;
            saida.push_str(texto);
        } else if i == inicio_bloco {
            return None;
        }
    }

    Some(saida)
}

fn eh_reservado_uri(b: u8) -> bool {
    matches!(
        b,
        b';' | b'/' | b'?' | b':' | b'@' | b'&' | b'=' | b'+' | b'$' | b',' | b'#'
    )
}

/// Verifica se um `http_request` GET casa exatamente 1 tool e possui todos os parametros
/// obrigatorios no path ou na query string da `url`.
///
/// Retorna `Some((tool_id, args))` quando elegivel para execucao direta com `via_tool`.
pub fn get_elegivel(
    catalogo: &CatalogoApi,
    indice: &IndiceEndpoints,
    metodo: &str,
    url: &str,
) -> Option<(String, Value)> {
    if url.is_empty() {
        return None;
    }
    let eh_get = if metodo.is_empty() {
        true
    } else {
        metodo.eq_ignore_ascii_case("GET")
    };
    if !eh_get {
        return None;
    }

    let matches = indice.casar(metodo, url);
    if matches.len() != 1 {
        return None;
    }

    let m = &matches[0];
    let tool = catalogo.tools.get(&m.tool_id)?;
    let mut args = m.args.clone();

    if let Ok(parsed) =
        Url::parse(url).or_else(|_| Url::parse("https://x.invalid").and_then(|base| base.join(url)))
    {
        for (k, v) in parsed.query_pairs() {
            let chave = k.into_owned();
            if !args.contains_key(&chave) {
                args.insert(chave, Value::String(v.into_owned()));
            }
        }
    }

    if !todos_obrigatorios_preenchidos(tool, &args) {
        return None;
    }

    Some((tool.id.clone(), Value::Object(args)))
}

fn todos_obrigatorios_preenchidos(tool: &ToolApi, args: &Map<String, Value>) -> bool {
    let Some(req_arr) = tool.schema.get("required").and_then(Value::as_array) else {
        return true;
    };
    for nome_val in req_arr {
        let Some(nome) = nome_val.as_str() else {
            continue;
        };
        if nome == "max_chars" {
            continue;
        }
        match args.get(nome) {
            None | Some(Value::Null) => return false,
            Some(Value::String(s)) if s.is_empty() => return false,
            _ => {}
        }
    }
    true
}

/// Gera o objeto `vault_tool_hint` para um `http_request` quando a URL casa um endpoint conhecido.
///
/// Na primeira aparicao da tool para `agente`, registra em `vistas` e retorna a dica completa
/// (`{tool, endpoint, run, message}`). Nas chamadas seguintes do mesmo agente, retorna apenas
/// `{tool}`. Nunca segura lock do `Mutex` atraves de `.await`.
pub fn dica_para(
    indice: &IndiceEndpoints,
    metodo: &str,
    url: &str,
    vistas: Option<&Mutex<BTreeMap<String, BTreeSet<String>>>>,
    agente: &str,
) -> Option<Value> {
    if url.is_empty() {
        return None;
    }
    let matches = indice.casar(metodo, url);
    let melhor = matches.first()?;

    let ja_vista = if let (Some(mutex), false) = (vistas, agente.is_empty()) {
        if let Ok(mut mapa) = mutex.lock() {
            let vistas_agente = mapa.entry(agente.to_string()).or_default();
            !vistas_agente.insert(melhor.tool_id.clone())
        } else {
            false
        }
    } else {
        false
    };

    if ja_vista {
        return Some(json!({ "tool": melhor.tool_id }));
    }

    Some(json!({
        "tool": melhor.tool_id,
        "endpoint": format!("{} {}", melhor.metodo, melhor.path),
        "run": {
            "call": "tools_run",
            "arguments": {
                "id": melhor.tool_id,
                "args": Value::Object(melhor.args.clone())
            }
        },
        "message": format!(
            "The vault tool \"{}\" covers this endpoint. Next time use it instead of http_request.",
            melhor.tool_id
        )
    }))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn catalogo_vazio_com_tool(
        id: &str,
        metodo: &str,
        path: &str,
        required: Vec<&str>,
    ) -> CatalogoApi {
        let mut tools = BTreeMap::new();
        let mut requisicoes = BTreeMap::new();

        tools.insert(
            id.to_string(),
            ToolApi {
                id: id.to_string(),
                titulo: id.to_string(),
                descricao: format!("{metodo} {path}"),
                categoria: "Teste".to_string(),
                efeito: "leitura".to_string(),
                schema: json!({
                    "type": "object",
                    "properties": {
                        "instance": { "type": "string" },
                        "key": { "type": "string" }
                    },
                    "required": required
                }),
                request_id: Some("req".to_string()),
                service_tag: None,
                service_param: None,
                service_exclude_tag: None,
                response_fields: None,
                grava: false,
            },
        );
        requisicoes.insert(
            "req".to_string(),
            crate::pacotes::RequisicaoDb {
                id: "req".to_string(),
                titulo: "Req".to_string(),
                metodo: metodo.to_string(),
                path: path.to_string(),
                categoria: Some("Teste".to_string()),
                grava: false,
                descricao: format!("```http\n{metodo} https://api.example.com{path}\n```"),
            },
        );

        CatalogoApi {
            tools,
            requisicoes,
            instancias_por_tag: BTreeMap::new(),
            avisos: Vec::new(),
        }
    }

    #[test]
    fn compila_e_casa_urls_reais_priorizando_mais_especifico() {
        let changelog = compilar_endpoint(
            "jira_get_changelogs",
            "GET",
            "{{service.url}}/rest/api/3/issue/{{param:issueIdOrKey}}/changelog?startAt={{param:startAt}}",
        )
        .unwrap();
        let issue = compilar_endpoint(
            "jira_get_issue",
            "GET",
            "{{service.url}}/rest/api/3/issue/{{param:issueIdOrKey}}",
        )
        .unwrap();
        let repo = compilar_endpoint(
            "bitbucket_get_a_repository",
            "GET",
            "{{service.url}}/repositories/{workspace}/{repo_slug}",
        )
        .unwrap();

        let indice = IndiceEndpoints::de_padroes(vec![issue, changelog.clone(), repo]);

        let m = indice.casar(
            "GET",
            "https://acme.atlassian.net/rest/api/3/issue/CHG-1119/changelog",
        );
        let ids: Vec<&str> = m.iter().map(|x| x.tool_id.as_str()).collect();
        assert_eq!(ids, vec!["jira_get_changelogs"]);
        assert_eq!(m[0].args.get("issueIdOrKey"), Some(&json!("CHG-1119")));
        assert_eq!(changelog.path, "/rest/api/3/issue/{issueIdOrKey}/changelog");

        let r = indice.casar(
            "get",
            "https://api.bitbucket.org/2.0/repositories/acme/web/",
        );
        assert_eq!(r[0].args.get("workspace"), Some(&json!("acme")));
        assert_eq!(r[0].args.get("repo_slug"), Some(&json!("web")));

        assert!(indice
            .casar("DELETE", "https://acme.atlassian.net/rest/api/3/issue/A-1")
            .is_empty());
        assert!(compilar_endpoint("x", "GET", "relative/path").is_none());
    }

    #[test]
    fn dica_para_entrega_dica_completa_na_primeira_e_curta_nas_seguintes_por_agente() {
        let cat = catalogo_vazio_com_tool("jira_update", "PUT", "/issue/{key}", vec!["key"]);
        let indice = IndiceEndpoints::novo(&cat);
        let vistas = Mutex::new(BTreeMap::new());

        let primeira = dica_para(
            &indice,
            "PUT",
            "https://acme.atlassian.net/issue/ABC-1",
            Some(&vistas),
            "agente-a",
        )
        .expect("primeira dica");
        assert_eq!(primeira["tool"], "jira_update");
        assert_eq!(primeira["endpoint"], "PUT /issue/{key}");
        assert_eq!(primeira["run"]["call"], "tools_run");
        assert_eq!(primeira["run"]["arguments"]["id"], "jira_update");
        assert_eq!(primeira["run"]["arguments"]["args"]["key"], "ABC-1");
        assert!(primeira["message"]
            .as_str()
            .unwrap()
            .contains("jira_update"));

        let segunda = dica_para(
            &indice,
            "PUT",
            "https://acme.atlassian.net/issue/ABC-2",
            Some(&vistas),
            "agente-a",
        )
        .expect("segunda dica");
        assert_eq!(segunda, json!({ "tool": "jira_update" }));

        // Outro agente recebe a dica completa na primeira chamada dele.
        let outro_agente = dica_para(
            &indice,
            "PUT",
            "https://acme.atlassian.net/issue/ABC-2",
            Some(&vistas),
            "agente-b",
        )
        .expect("outro agente");
        assert!(outro_agente.get("run").is_some());
    }

    #[test]
    fn get_elegivel_exige_todos_obrigatorios_do_path_ou_query() {
        let cat =
            catalogo_vazio_com_tool("teste_get", "GET", "/items/{key}", vec!["instance", "key"]);
        let indice = IndiceEndpoints::novo(&cat);

        // Falta `instance` na URL -> nao elegivel.
        assert!(get_elegivel(&cat, &indice, "GET", "http://127.0.0.1:8080/items/42").is_none());

        // `instance` na query + `key` no path -> elegivel.
        let (id, args) = get_elegivel(
            &cat,
            &indice,
            "GET",
            "http://127.0.0.1:8080/items/42?instance=Alpha",
        )
        .expect("elegivel");
        assert_eq!(id, "teste_get");
        assert_eq!(args, json!({ "key": "42", "instance": "Alpha" }));

        // POST nunca eh GET elegivel.
        assert!(get_elegivel(
            &cat,
            &indice,
            "POST",
            "http://127.0.0.1:8080/items/42?instance=Alpha"
        )
        .is_none());
    }
}
