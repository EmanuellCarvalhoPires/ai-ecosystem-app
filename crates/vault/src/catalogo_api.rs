//! Montagem do catálogo nativo de tools de API a partir dos pacotes `.db` e notas de instância.

use std::collections::{BTreeMap, HashMap};
use std::path::Path;
use std::sync::LazyLock;

use ai_ecosystem_core::catalogo::ToolCatalogo;
use regex::Regex;
use serde_json::{json, Map, Value};

use crate::instancias::{carregar_instancias_em_lote_com_varredura, Instancia};
use crate::pacotes::{carregar_pacotes_com_varredura, Pacote, RequisicaoDb, ToolDb};
use crate::MODULO;

const MAX_RESUMO: usize = 100;
const MAX_DESCRICAO: usize = 4000;
const EXPOSICAO_INDICE: &str = "indice";
const KIND_API: &str = "api";

static REGEX_POST_LEITURA: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(?i)/(search(/jql)?|jql/(parse|autocompletedata/suggestions|match))(/|\?|$)")
        .expect("regex de POST de leitura válida")
});

/// Tool de API carregada de um pacote `.db`, pronta para compor o catálogo ou ser executada.
#[derive(Debug, Clone, PartialEq)]
pub struct ToolApi {
    pub id: String,
    pub titulo: String,
    pub descricao: String,
    pub categoria: String,
    pub efeito: String,
    pub schema: Value,
    pub request_id: Option<String>,
    pub service_tag: Option<String>,
    pub service_param: Option<String>,
    pub service_exclude_tag: Option<String>,
    pub response_fields: Option<Value>,
    pub grava: bool,
}

/// Catálogo em memória de tools de API, requisições e instâncias carregados do cofre.
#[derive(Debug, Clone, PartialEq)]
pub struct CatalogoApi {
    pub tools: BTreeMap<String, ToolApi>,
    pub requisicoes: BTreeMap<String, RequisicaoDb>,
    pub instancias_por_tag: BTreeMap<String, Vec<Instancia>>,
    pub avisos: Vec<String>,
}

impl CatalogoApi {
    /// Carrega pacotes `.db` e notas de instância do cofre, montando o catálogo de API.
    pub fn carregar(pasta_cofre: &Path) -> CatalogoApi {
        Self::carregar_com_total_pacotes(pasta_cofre).0
    }

    /// Carrega pacotes `.db` e notas de instância do cofre, devolvendo também quantos pacotes foram lidos.
    pub fn carregar_com_total_pacotes(pasta_cofre: &Path) -> (CatalogoApi, usize) {
        let (catalogo, pacotes) = Self::carregar_com_pacotes(pasta_cofre);
        let total = pacotes.len();
        (catalogo, total)
    }

    /// Carrega pacotes `.db` e notas de instância do cofre, devolvendo também a lista de pacotes lidos.
    pub fn carregar_com_pacotes(pasta_cofre: &Path) -> (CatalogoApi, Vec<Pacote>) {
        let varredura = ai_ecosystem_index::cofre::varrer(pasta_cofre);
        let (pacotes, tools_db, requisicoes, avisos) =
            carregar_pacotes_com_varredura(pasta_cofre, &varredura);

        let categoria_por_tool = mapear_categoria_por_tool(&pacotes);

        let mut pares_instancias: Vec<(&str, Option<&str>)> = tools_db
            .iter()
            .filter(|t| t.kind != "script")
            .filter_map(|t| {
                let tag = t.service_tag.as_deref()?;
                let _param = t.service_param.as_deref()?;
                Some((tag, t.service_exclude_tag.as_deref()))
            })
            .collect();
        for pkg in &pacotes {
            if let Some(tag) = pkg.service_tag.as_deref() {
                pares_instancias.push((tag, None));
            }
        }

        let lotes =
            carregar_instancias_em_lote_com_varredura(pasta_cofre, &varredura, pares_instancias);

        let mut instancias_por_tag: BTreeMap<String, Vec<Instancia>> = BTreeMap::new();
        for ((tag, _), instancias) in &lotes {
            instancias_por_tag
                .entry(tag.clone())
                .or_insert_with(|| instancias.clone());
        }

        let mut tools = BTreeMap::new();
        for tool in tools_db {
            // Mesma regra do apiIndex.ts / package-index.ts: apenas tools "request" vão para o catálogo de API.
            if tool.kind == "script" {
                continue;
            }

            let req = tool
                .request_id
                .as_deref()
                .and_then(|id| requisicoes.get(id));
            let grava = tags_indicam_gravacao(&tool.tags);
            let efeito = calcular_efeito(grava, req);
            let categoria = categoria_por_tool
                .get(&tool.id)
                .cloned()
                .unwrap_or_else(|| "Vault".to_string());
            let descricao = formatar_descricao(&tool, req);

            let instancias = match (&tool.service_tag, &tool.service_param) {
                (Some(tag), Some(_)) => lotes
                    .get(&(tag.clone(), tool.service_exclude_tag.clone()))
                    .map(Vec::as_slice)
                    .unwrap_or(&[]),
                _ => &[],
            };

            let schema = construir_schema(&tool, instancias);

            tools.insert(
                tool.id.clone(),
                ToolApi {
                    id: tool.id,
                    titulo: tool.titulo,
                    descricao,
                    categoria,
                    efeito,
                    schema,
                    request_id: tool.request_id,
                    service_tag: tool.service_tag,
                    service_param: tool.service_param,
                    service_exclude_tag: tool.service_exclude_tag,
                    response_fields: tool.response_fields,
                    grava,
                },
            );
        }

        (
            CatalogoApi {
                tools,
                requisicoes,
                instancias_por_tag,
                avisos,
            },
            pacotes,
        )
    }

    /// Converte as tools carregadas para o formato unificado `ToolCatalogo` usado pelo core.
    pub fn para_catalogo(&self) -> Vec<ToolCatalogo> {
        self.tools
            .values()
            .map(|tool| {
                let req = tool
                    .request_id
                    .as_deref()
                    .and_then(|id| self.requisicoes.get(id));
                let resumo_fonte = if !tool.titulo.trim().is_empty() {
                    tool.titulo.as_str()
                } else if let Some(r) = req.filter(|r| !r.metodo.is_empty() && !r.path.is_empty()) {
                    let prefixo = format!("{} {}. ", r.metodo.to_uppercase(), r.path);
                    tool.descricao
                        .strip_prefix(&prefixo)
                        .unwrap_or(&tool.descricao)
                } else {
                    tool.descricao.as_str()
                };

                ToolCatalogo {
                    id: tool.id.clone(),
                    modulo: MODULO.to_string(),
                    titulo: if tool.titulo.is_empty() {
                        None
                    } else {
                        Some(tool.titulo.clone())
                    },
                    resumo: uma_linha(resumo_fonte, MAX_RESUMO),
                    descricao: tool.descricao.clone(),
                    categoria: tool.categoria.clone(),
                    efeito: tool.efeito.clone(),
                    exposicao: EXPOSICAO_INDICE.to_string(),
                    kind: KIND_API.to_string(),
                    schema: Some(tool.schema.clone()),
                    substituta: None,
                }
            })
            .collect()
    }
}

fn mapear_categoria_por_tool(pacotes: &[Pacote]) -> HashMap<String, String> {
    let mut mapa = HashMap::new();
    for pkg in pacotes {
        let cat = categoria_do_pacote(pkg);
        for tool_id in &pkg.tool_ids {
            mapa.entry(tool_id.clone()).or_insert_with(|| cat.clone());
        }
    }
    mapa
}

fn categoria_do_pacote(pkg: &Pacote) -> String {
    let candidatos = [
        pkg.nome.trim(),
        pkg.app.trim(),
        pkg.pasta.as_deref().unwrap_or("").trim(),
        pkg.caminho_db
            .file_stem()
            .and_then(|s| s.to_str())
            .unwrap_or("")
            .trim(),
    ];
    for c in candidatos {
        if !c.is_empty() {
            return c.to_string();
        }
    }
    "Vault".to_string()
}

fn tags_indicam_gravacao(tags: &[String]) -> bool {
    tags.iter().any(|t| {
        t.contains("write") || t.contains("create") || t.contains("delete") || t.contains("update")
    })
}

/// Port de `effectOf` do `apiIndex.ts`:
/// GET/HEAD/OPTIONS e POST de busca JQL são `"leitura"`; demais métodos são `"externo"`.
/// Sem endpoint vinculado, usa `grava`.
pub(crate) fn calcular_efeito(grava: bool, req: Option<&RequisicaoDb>) -> String {
    let Some(r) = req else {
        return if grava {
            "externo".to_string()
        } else {
            "leitura".to_string()
        };
    };

    let metodo = r.metodo.to_uppercase();
    if matches!(metodo.as_str(), "GET" | "HEAD" | "OPTIONS") {
        return "leitura".to_string();
    }
    if metodo == "POST" && REGEX_POST_LEITURA.is_match(&r.path) {
        return "leitura".to_string();
    }
    "externo".to_string()
}

fn uma_linha(texto: &str, max: usize) -> String {
    let compacto = texto.split_whitespace().collect::<Vec<_>>().join(" ");
    if compacto.chars().count() <= max {
        return compacto;
    }
    let cortado: String = compacto.chars().take(max.saturating_sub(1)).collect();
    format!("{}…", cortado.trim_end())
}

fn formatar_descricao(tool: &ToolDb, req: Option<&RequisicaoDb>) -> String {
    let fonte = if !tool.descricao.trim().is_empty() {
        tool.descricao.as_str()
    } else if !tool.titulo.trim().is_empty() {
        tool.titulo.as_str()
    } else {
        tool.id.as_str()
    };
    let desc = uma_linha(fonte, MAX_DESCRICAO);
    match req {
        Some(r) if !r.metodo.is_empty() && !r.path.is_empty() => {
            format!("{} {}. {}", r.metodo.to_uppercase(), r.path, desc)
        }
        _ => desc,
    }
}

/// Monta o JSON Schema de entrada como `registry.ts` + `definition.ts` + `apiIndex.ts` (`withMaxChars`).
fn construir_schema(tool: &ToolDb, instancias: &[Instancia]) -> Value {
    let mut properties = Map::new();
    let mut required: Vec<Value> = Vec::new();

    if let (Some(tag), Some(param)) = (&tool.service_tag, &tool.service_param) {
        if !instancias.is_empty() {
            let ids: Vec<Value> = instancias
                .iter()
                .map(|i| Value::String(i.id.clone()))
                .collect();
            let mut prop = Map::new();
            prop.insert("type".into(), Value::String("string".into()));
            prop.insert(
                "description".into(),
                Value::String(format!(
                    "Which instance to use. Each value is a note tagged #{tag}."
                )),
            );
            prop.insert("enum".into(), Value::Array(ids));
            properties.insert(param.clone(), Value::Object(prop));
            required.push(Value::String(param.clone()));
        }
    }

    if let Value::Object(params) = &tool.params_schema {
        for (nome, spec_val) in params {
            let Some(spec) = spec_val.as_object() else {
                continue;
            };
            let mut prop = Map::new();
            let tipo = spec.get("type").and_then(Value::as_str).unwrap_or("string");
            prop.insert("type".into(), Value::String(tipo.to_string()));

            if let Some(desc) = spec.get("description").and_then(Value::as_str) {
                if !desc.is_empty() {
                    prop.insert("description".into(), Value::String(desc.to_string()));
                }
            }
            if let Some(enum_val) = spec.get("enum") {
                if !enum_val.is_null() {
                    prop.insert("enum".into(), enum_val.clone());
                }
            }
            let tem_default = match spec.get("default") {
                Some(v) => {
                    prop.insert("default".into(), v.clone());
                    true
                }
                None => false,
            };

            properties.insert(nome.clone(), Value::Object(prop));
            if spec.get("required").and_then(Value::as_bool) == Some(true)
                && !tem_default
                && !required.iter().any(|r| r.as_str() == Some(nome.as_str()))
            {
                required.push(Value::String(nome.clone()));
            }
        }
    }

    if !properties.contains_key("max_chars") {
        properties.insert(
            "max_chars".into(),
            json!({
                "type": "integer",
                "description": "Cut the response after this many characters (1 to 1000000); the answer then has truncated and total_chars."
            }),
        );
    }

    let mut schema = Map::new();
    schema.insert("type".into(), Value::String("object".into()));
    schema.insert("properties".into(), Value::Object(properties));
    schema.insert("additionalProperties".into(), Value::Bool(false));
    if !required.is_empty() {
        schema.insert("required".into(), Value::Array(required));
    }

    Value::Object(schema)
}
