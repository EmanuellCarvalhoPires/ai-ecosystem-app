//! Execucao nativa de tools de API do catalogo (porte de `ToolsService.execute` do plugin).

use std::collections::HashSet;
use std::sync::{Arc, LazyLock, Mutex};

use base64::engine::general_purpose::STANDARD as BASE64;
use base64::Engine;
use regex::Regex;
use serde_json::{json, Map, Value};
use url::Url;

use crate::adf::converter_campos_adf;
use crate::catalogo_api::{CatalogoApi, ToolApi};
use crate::http::{inteiro_de, resultado_mcp, segredo_nos_bytes, texto_js, LimitesHttp};
use crate::instancias::{resolver_escolha_estrito, Instancia};
use crate::modelo::{Segredo, Valor};
use crate::modelo_requisicao::{extrair_bloco_http, resolver, ModeloRequisicao};
use crate::pacotes::RequisicaoDb;
use crate::paginacao::paginar;
use crate::placeholders::encontrar;
use crate::preparo::{
    preparar, DecisaoRedirecionamento, EntradaRequisicao, ErroPolitica, OpcoesPreparo,
};
use crate::redator::{Redator, MASCARA_PADRAO};
use crate::resposta::{aplicar_max_chars, projetar_campos};
use crate::transporte::{codificacao_do_corpo, enviar_com_limites};

const MAX_CHARS_MAX: i64 = 1_000_000;
const PROFUNDIDADE_MAXIMA_INSTANCIA: usize = 8;

static REGEX_CT_JSON: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"(?i)json").expect("regex content-type json valida"));
static REGEX_INICIO_JSON: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"^\s*[\[\{]").expect("regex inicio json valida"));

#[derive(Debug, Clone)]
struct ErroTool {
    codigo: &'static str,
    mensagem: String,
}

impl ErroTool {
    fn novo(codigo: &'static str, mensagem: impl Into<String>) -> Self {
        Self {
            codigo,
            mensagem: mensagem.into(),
        }
    }

    fn em_resultado_mcp(&self) -> Value {
        resultado_mcp(
            json!({
                "ok": false,
                "error": {
                    "code": self.codigo,
                    "message": self.mensagem
                }
            }),
            true,
        )
    }
}

#[derive(Debug, Clone)]
struct SpecParametro {
    nome: String,
    tipo: String,
    obrigatorio: bool,
    valores_enum: Option<Vec<Value>>,
    valor_padrao: Option<Value>,
}

/// Executa uma tool de API do catalogo com os limites padrao de rede.
///
/// Devolve `(resultado_mcp, nomes_usados)` no formato `tools_run` do plugin:
/// `{"content":[{"type":"text","text":...}], "structuredContent":..., "isError":...}`.
/// Nao abre dialogo de aprovacao, mas continua aplicando politica de hosts, posicao e redacao.
pub async fn executar_tool_api(
    catalogo: &CatalogoApi,
    id: &str,
    args: Value,
    segredos: Vec<Segredo>,
    valores: Vec<Valor>,
) -> (Value, Vec<String>) {
    executar_tool_api_com_limites(
        catalogo,
        id,
        args,
        segredos,
        valores,
        LimitesHttp::default(),
    )
    .await
}

/// Igual a [`executar_tool_api`], permitindo configurar limites HTTP (para testes).
pub async fn executar_tool_api_com_limites(
    catalogo: &CatalogoApi,
    id: &str,
    args: Value,
    segredos: Vec<Segredo>,
    valores: Vec<Valor>,
    limites: LimitesHttp,
) -> (Value, Vec<String>) {
    match executar_tool_api_interno(catalogo, id, args, &segredos, &valores, limites).await {
        Ok((valor, usados)) => (resultado_mcp(valor, false), usados),
        Err(erro) => (erro.em_resultado_mcp(), Vec::new()),
    }
}

async fn executar_tool_api_interno(
    catalogo: &CatalogoApi,
    id: &str,
    args: Value,
    segredos: &[Segredo],
    valores: &[Valor],
    limites: LimitesHttp,
) -> Result<(Value, Vec<String>), ErroTool> {
    let tool = catalogo.tools.get(id).ok_or_else(|| {
        ErroTool::novo(
            "unknown_tool",
            format!(
                "There is no vault tool named \"{id}\". Call list_vault_tools to see the available tools."
            ),
        )
    })?;

    // 1. takeMaxChars antes de validar argumentos.
    let (args_sem_max, max_chars) = extrair_max_chars(args)?;

    // 2. Resolucao de instancia (withResolvedInstance).
    let candidatos = instancias_da_tool(catalogo, tool);
    let args_resolvidos = com_instancia_resolvida(tool, &candidatos, args_sem_max)?;

    // 3. Validacao dos argumentos declarados (validateArgs).
    let args_validados = validar_argumentos(tool, args_resolvidos)?;

    // 4. Escolha da nota de instancia e placeholders extras para redacao.
    let instancia_escolhida = selecionar_instancia(tool, &candidatos, &args_validados)?;
    let instancia_vazia = Instancia {
        id: String::new(),
        nome_nota: String::new(),
        caminho: String::new(),
        campos: Map::new(),
    };
    let instancia_efetiva = instancia_escolhida.unwrap_or(&instancia_vazia);
    let extra_redacao = nomes_segredos_instancia(instancia_efetiva);

    // 5. Obter requisicao e analisar bloco ```http.
    let req_db = obter_requisicao_da_tool(catalogo, tool)?;
    let bloco = extrair_bloco_http(&req_db.descricao).ok_or_else(|| {
        ErroTool::novo(
            "invalid_request_note",
            format!("{} has no ```http block.", req_db.id),
        )
    })?;
    let modelo = ModeloRequisicao::analisar(&bloco)
        .map_err(|msg| ErroTool::novo("invalid_request_note", msg))?;

    // 6. Envio unico ou paginado conforme `page_limit`.
    let mut usados_totais: Vec<String> = Vec::new();
    let mut resposta = if let Some(limite_val) = args_validados.get("page_limit") {
        let limite = inteiro_de(limite_val).unwrap_or(1).max(1) as usize;
        let mut args_pagina1 = args_validados.clone();
        args_pagina1.insert("startAt".to_string(), json!(0));
        let (primeira_res, usados_p1) = executar_uma_pagina(
            &modelo,
            instancia_efetiva,
            &args_pagina1,
            segredos,
            valores,
            &extra_redacao,
            limites,
        )
        .await?;
        acumular_usados(&mut usados_totais, usados_p1);

        let usados_mutex = Arc::new(Mutex::new(Vec::<String>::new()));
        let base_args = &args_validados;
        let modelo_ref = &modelo;
        let extra_ref = &extra_redacao;
        let resultado_paginado = paginar(
            primeira_res,
            limite,
            Some(limites.resposta_maxima),
            |cursor| {
                let mut args_prox = base_args.clone();
                if let Some(start_at) = cursor.start_at {
                    args_prox.insert("startAt".to_string(), json!(start_at));
                }
                if let Some(token) = cursor.next_page_token {
                    args_prox.insert("nextPageToken".to_string(), Value::String(token));
                }
                let usados_acc = Arc::clone(&usados_mutex);
                async move {
                    let (res, usados) = executar_uma_pagina(
                        modelo_ref,
                        instancia_efetiva,
                        &args_prox,
                        segredos,
                        valores,
                        extra_ref,
                        limites,
                    )
                    .await?;
                    // Mutex travado apenas de forma sincrona apos o await.
                    if let Ok(mut guard) = usados_acc.lock() {
                        guard.extend(usados);
                    }
                    Ok::<Value, ErroTool>(res)
                }
            },
        )
        .await?;

        if let Ok(guard) = usados_mutex.lock() {
            acumular_usados(&mut usados_totais, guard.clone());
        }
        resultado_paginado
    } else {
        let (res, usados) = executar_uma_pagina(
            &modelo,
            instancia_efetiva,
            &args_validados,
            segredos,
            valores,
            &extra_redacao,
            limites,
        )
        .await?;
        acumular_usados(&mut usados_totais, usados);
        res
    };

    // 7. Conversao ADF (quando `adf == "text"`).
    if args_validados.get("adf").and_then(Value::as_str) == Some("text") {
        if let Some(json_val) = resposta.get_mut("json") {
            if !json_val.is_null() {
                converter_campos_adf(json_val);
            }
        }
    }

    // 8. Projecao de `response_fields`.
    if let Some(fields_csv) = extrair_response_fields_csv(tool) {
        if let Some(json_val) = resposta.get_mut("json") {
            if !json_val.is_null() {
                *json_val = projetar_campos(json_val, &fields_csv);
            }
        }
    }

    // 9. Compactacao dos headers e corte por `max_chars`.
    compactar_cabecalhos(&mut resposta);
    if let Some(max) = max_chars {
        limitar_resposta(&mut resposta, max);
    }

    Ok((resposta, usados_totais))
}

fn extrair_max_chars(args: Value) -> Result<(Value, Option<usize>), ErroTool> {
    let Value::Object(mut mapa) = args else {
        return Ok((args, None));
    };
    if !mapa.contains_key("max_chars") {
        return Ok((Value::Object(mapa), None));
    }
    let valor = mapa.shift_remove("max_chars").unwrap_or(Value::Null);
    if valor.is_null() {
        return Ok((Value::Object(mapa), None));
    }
    let Some(n) = inteiro_de(&valor).filter(|&n| (1..=MAX_CHARS_MAX).contains(&n)) else {
        return Err(ErroTool::novo(
            "invalid_argument",
            "Argument \"max_chars\" must be an integer between 1 and 1000000.",
        ));
    };
    Ok((Value::Object(mapa), Some(n as usize)))
}

fn instancias_da_tool<'a>(catalogo: &'a CatalogoApi, tool: &ToolApi) -> Vec<&'a Instancia> {
    let (Some(tag), Some(param)) = (&tool.service_tag, &tool.service_param) else {
        return Vec::new();
    };
    let Some(lista) = catalogo.instancias_por_tag.get(tag) else {
        return Vec::new();
    };

    let enum_ids = tool
        .schema
        .get("properties")
        .and_then(|p| p.get(param))
        .and_then(|p| p.get("enum"))
        .and_then(Value::as_array)
        .map(|arr| {
            arr.iter()
                .filter_map(Value::as_str)
                .collect::<HashSet<&str>>()
        });

    match enum_ids {
        Some(permitidos) => lista
            .iter()
            .filter(|inst| permitidos.contains(inst.id.as_str()))
            .collect(),
        None => lista.iter().collect(),
    }
}

fn com_instancia_resolvida(
    tool: &ToolApi,
    candidatos: &[&Instancia],
    args: Value,
) -> Result<Value, ErroTool> {
    let Some(param) = tool.service_param.as_deref() else {
        return Ok(args);
    };
    let Value::Object(mut mapa) = args else {
        return Ok(args);
    };
    let Some(digitado) = mapa.get(param).and_then(Value::as_str).map(str::to_string) else {
        return Ok(Value::Object(mapa));
    };
    if candidatos.is_empty() {
        return Ok(Value::Object(mapa));
    }
    let copias: Vec<Instancia> = candidatos.iter().map(|i| (*i).clone()).collect();
    match resolver_escolha_estrito(&copias, &digitado) {
        Ok(Some(inst)) => {
            mapa.insert(param.to_string(), Value::String(inst.id.clone()));
            Ok(Value::Object(mapa))
        }
        Ok(None) => Ok(Value::Object(mapa)),
        Err(msg) => Err(ErroTool::novo("invalid_argument", msg)),
    }
}

fn validar_argumentos(tool: &ToolApi, args: Value) -> Result<Map<String, Value>, ErroTool> {
    let entrada = match args {
        Value::Null => Map::new(),
        Value::Object(mapa) => mapa,
        _ => {
            return Err(ErroTool::novo(
                "invalid_argument",
                "arguments must be an object.",
            ))
        }
    };

    let specs = specs_do_schema(&tool.schema);
    let expected = if specs.is_empty() {
        "none".to_string()
    } else {
        specs
            .iter()
            .map(|s| s.nome.as_str())
            .collect::<Vec<_>>()
            .join(", ")
    };

    let mut out = Map::new();
    let mut errors: Vec<String> = Vec::new();

    for (chave, valor) in entrada {
        let Some(spec) = specs.iter().find(|s| s.nome == chave) else {
            errors.push(format!(
                "Unknown argument \"{chave}\". Expected: {expected}."
            ));
            continue;
        };
        if valor.is_null() {
            continue;
        }
        let mut val = valor;
        if spec.tipo == "string" && (val.is_number() || val.is_boolean()) {
            val = Value::String(texto_js(&val));
        }
        if chave == "page_limit" {
            let valido = inteiro_de(&val).is_some_and(|n| (1..=1000).contains(&n));
            if !valido {
                errors.push("\"page_limit\" must be an integer between 1 and 1000.".to_string());
                continue;
            }
        }
        if chave == "adf" && !val.is_string() {
            errors.push("\"adf\" must be of type string.".to_string());
            continue;
        }

        if let Some(err) = verificar_valor(spec, &val) {
            errors.push(format!("\"{chave}\" {err}"));
        } else {
            out.insert(chave, val);
        }
    }

    for spec in &specs {
        if out.contains_key(&spec.nome) {
            continue;
        }
        if let Some(padrao) = &spec.valor_padrao {
            out.insert(spec.nome.clone(), padrao.clone());
        } else if spec.obrigatorio {
            errors.push(format!("Missing required argument \"{}\".", spec.nome));
        }
    }

    if !errors.is_empty() {
        return Err(ErroTool::novo("invalid_argument", errors.join(" ")));
    }
    Ok(out)
}

fn specs_do_schema(schema: &Value) -> Vec<SpecParametro> {
    let Some(props) = schema.get("properties").and_then(Value::as_object) else {
        return Vec::new();
    };
    let obrigatorios: HashSet<&str> = schema
        .get("required")
        .and_then(Value::as_array)
        .map(|arr| arr.iter().filter_map(Value::as_str).collect())
        .unwrap_or_default();

    let mut specs = Vec::new();
    for (nome, val) in props {
        // `max_chars` eh aceito por toda tool HTTP em `extrair_max_chars`, mas nao faz parte de `entry.params`.
        if nome == "max_chars" {
            continue;
        }
        let Some(obj) = val.as_object() else {
            continue;
        };
        let tipo = obj
            .get("type")
            .and_then(Value::as_str)
            .unwrap_or("string")
            .to_string();
        let valores_enum = obj.get("enum").and_then(Value::as_array).cloned();
        let valor_padrao = obj.get("default").cloned();
        let obrigatorio = obrigatorios.contains(nome.as_str());

        specs.push(SpecParametro {
            nome: nome.clone(),
            tipo,
            obrigatorio,
            valores_enum,
            valor_padrao,
        });
    }
    specs
}

fn verificar_valor(spec: &SpecParametro, val: &Value) -> Option<String> {
    let tipo_ok = match spec.tipo.as_str() {
        "string" => val.is_string(),
        "number" => val.is_number(),
        "integer" => inteiro_de(val).is_some(),
        "boolean" => val.is_boolean(),
        "object" => val.is_object(),
        "array" => val.is_array(),
        _ => true,
    };
    if !tipo_ok {
        return Some(format!("must be of type {}.", spec.tipo));
    }
    if let Some(lista) = &spec.valores_enum {
        if !lista.iter().any(|item| valores_iguais_js(item, val)) {
            let opcoes: Vec<String> = lista.iter().map(texto_js).collect();
            return Some(format!("must be one of: {}.", opcoes.join(", ")));
        }
    }
    None
}

fn valores_iguais_js(a: &Value, b: &Value) -> bool {
    match (a, b) {
        (Value::Number(na), Value::Number(nb)) => na.as_f64() == nb.as_f64(),
        _ => a == b,
    }
}

fn selecionar_instancia<'a>(
    tool: &ToolApi,
    candidatos: &[&'a Instancia],
    args: &Map<String, Value>,
) -> Result<Option<&'a Instancia>, ErroTool> {
    let Some(param) = tool.service_param.as_deref() else {
        return Ok(None);
    };
    let escolhido = args.get(param).and_then(Value::as_str);
    if let Some(id_escolhido) = escolhido {
        if let Some(inst) = candidatos.iter().copied().find(|i| i.id == id_escolhido) {
            return Ok(Some(inst));
        }
    }
    let ids = candidatos
        .iter()
        .map(|i| i.id.as_str())
        .collect::<Vec<_>>()
        .join(", ");
    Err(ErroTool::novo(
        "invalid_argument",
        format!("\"{param}\" must be one of: {ids}."),
    ))
}

fn obter_requisicao_da_tool<'a>(
    catalogo: &'a CatalogoApi,
    tool: &ToolApi,
) -> Result<&'a RequisicaoDb, ErroTool> {
    let req_id = tool.request_id.as_deref().ok_or_else(|| {
        ErroTool::novo(
            "invalid_tool",
            format!("Tool \"{}\" has no linked request.", tool.id),
        )
    })?;
    catalogo.requisicoes.get(req_id).ok_or_else(|| {
        ErroTool::novo(
            "note_not_found",
            format!("Request note \"{req_id}\" was not found in the vault."),
        )
    })
}

fn nomes_segredos_instancia(instancia: &Instancia) -> Vec<String> {
    let mut conjunto = HashSet::new();
    let mut lista = Vec::new();
    let raiz = Value::Object(instancia.campos.clone());
    coletar_placeholders_valor(&raiz, 0, &mut conjunto, &mut lista);
    lista
}

fn coletar_placeholders_valor(
    valor: &Value,
    profundidade: usize,
    vistos: &mut HashSet<String>,
    saida: &mut Vec<String>,
) {
    if profundidade > PROFUNDIDADE_MAXIMA_INSTANCIA {
        return;
    }
    match valor {
        Value::String(s) => {
            for p in encontrar(s) {
                if vistos.insert(p.nome.clone()) {
                    saida.push(p.nome);
                }
            }
        }
        Value::Array(itens) => {
            for item in itens {
                coletar_placeholders_valor(item, profundidade + 1, vistos, saida);
            }
        }
        Value::Object(mapa) => {
            for v in mapa.values() {
                coletar_placeholders_valor(v, profundidade + 1, vistos, saida);
            }
        }
        _ => {}
    }
}

async fn executar_uma_pagina(
    modelo: &ModeloRequisicao,
    instancia: &Instancia,
    args: &Map<String, Value>,
    segredos: &[Segredo],
    valores: &[Valor],
    extra_redacao: &[String],
    limites: LimitesHttp,
) -> Result<(Value, Vec<String>), ErroTool> {
    let entrada: EntradaRequisicao = resolver(modelo, instancia, args)
        .map_err(|msg| ErroTool::novo(classificar_erro_modelo(&msg), msg))?;

    let preparada = preparar(&entrada, segredos, valores, &OpcoesPreparo::default())
        .map_err(|e| ErroTool::novo("request_failed", format!("{}: {}", e.codigo, e.mensagem)))?;

    let mut usados = preparada.segredos_usados.clone();
    usados.extend(preparada.valores_usados.iter().cloned());

    let mut nomes_redacao: HashSet<&str> = preparada
        .segredos_usados
        .iter()
        .map(String::as_str)
        .collect();
    for nome in extra_redacao {
        nomes_redacao.insert(nome.as_str());
    }
    let segredos_para_redator: Vec<Segredo> = segredos
        .iter()
        .filter(|s| nomes_redacao.contains(s.nome.as_str()))
        .cloned()
        .collect();
    let valores_para_redator: Vec<Valor> = valores
        .iter()
        .filter(|v| preparada.valores_usados.contains(&v.nome))
        .cloned()
        .collect();
    let redator = Redator::de_cofre(
        &segredos_para_redator,
        &valores_para_redator,
        MASCARA_PADRAO,
    );

    // Tools de API nao abrem dialogo de aprovacao (`fromVaultTool: true`).
    let revalidar = |proxima: &Url, status: u16| -> Result<(), ErroPolitica> {
        match preparada.decisao_redirecionamento(proxima, status, segredos, valores) {
            DecisaoRedirecionamento::Seguir => Ok(()),
            DecisaoRedirecionamento::Parar => Err(ErroPolitica::host_not_allowed(
                "Redirect not allowed for this request.",
            )),
        }
    };

    let bruta = enviar_com_limites(
        &preparada,
        limites.tempo_limite,
        limites.resposta_maxima,
        limites.redirecionamentos_maximos,
        &revalidar,
    )
    .await
    .map_err(|e| {
        let mensagem = redator.redigir(&e.0).0;
        ErroTool::novo("request_failed", format!("upstream_error: {mensagem}"))
    })?;

    let mut cabecalhos = Map::new();
    for (k, v) in &bruta.cabecalhos {
        cabecalhos.insert(k.clone(), Value::String(redator.redigir(v).0));
    }

    let content_type = bruta
        .cabecalhos
        .iter()
        .find(|(k, _)| k == "content-type")
        .map(|(_, v)| v.as_str())
        .unwrap_or("");
    let mut codificacao = codificacao_do_corpo(content_type);
    let corpo_b64 = if codificacao == "base64" {
        Some(BASE64.encode(&bruta.corpo))
    } else {
        None
    };

    let tem_segredo_bytes = codificacao == "base64" && segredo_nos_bytes(&bruta.corpo, &redator);
    if tem_segredo_bytes {
        codificacao = "omitted";
    }

    let status_text = redator.redigir(&bruta.status_text).0;
    let ok = (200..300).contains(&bruta.status);

    let mut res = Map::new();
    res.insert("status".to_string(), json!(bruta.status));
    res.insert("statusText".to_string(), Value::String(status_text));
    res.insert("ok".to_string(), Value::Bool(ok));
    res.insert("headers".to_string(), Value::Object(cabecalhos));

    if codificacao == "base64" {
        res.insert(
            "bodyBase64".to_string(),
            Value::String(corpo_b64.unwrap_or_default()),
        );
    } else {
        let corpo_texto = if tem_segredo_bytes {
            String::new()
        } else if codificacao == "text" {
            let bruto = String::from_utf8_lossy(&bruta.corpo).into_owned();
            redator.redigir(&bruto).0
        } else {
            String::new()
        };

        let tentar_json =
            REGEX_CT_JSON.is_match(content_type) || REGEX_INICIO_JSON.is_match(&corpo_texto);
        if tentar_json {
            if let Ok(json_val) = serde_json::from_str::<Value>(&corpo_texto) {
                res.insert("json".to_string(), json_val);
            } else {
                res.insert("body".to_string(), Value::String(corpo_texto));
            }
        } else {
            res.insert("body".to_string(), Value::String(corpo_texto));
        }
    }

    res.insert("truncated".to_string(), Value::Bool(bruta.truncado));
    Ok((Value::Object(res), usados))
}

fn classificar_erro_modelo(msg: &str) -> &'static str {
    if msg.starts_with("Service note ")
        || msg.starts_with("request note:")
        || msg.contains("is not a text")
        || msg.contains("has a malformed placeholder")
    {
        "invalid_request_note"
    } else {
        "invalid_argument"
    }
}

fn extrair_response_fields_csv(tool: &ToolApi) -> Option<String> {
    let val = tool.response_fields.as_ref()?;
    match val {
        Value::Array(itens) => {
            let lista: Vec<&str> = itens
                .iter()
                .filter_map(Value::as_str)
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .collect();
            if lista.is_empty() {
                None
            } else {
                Some(lista.join(","))
            }
        }
        Value::String(s) => {
            let aparado = s.trim();
            if aparado.is_empty() {
                None
            } else {
                Some(aparado.to_string())
            }
        }
        _ => None,
    }
}

fn compactar_cabecalhos(resposta: &mut Value) {
    let Some(obj) = resposta.as_object_mut() else {
        return;
    };
    let Some(Value::Object(headers)) = obj.get("headers") else {
        return;
    };
    let mut filtrados = Map::new();
    for (k, v) in headers {
        let lower = k.to_ascii_lowercase();
        if matches!(
            lower.as_str(),
            "content-type" | "location" | "link" | "retry-after"
        ) || lower.starts_with("x-ratelimit")
        {
            filtrados.insert(k.clone(), v.clone());
        }
    }
    obj.insert("headers".to_string(), Value::Object(filtrados));
}

fn limitar_resposta(resposta: &mut Value, max_chars: usize) {
    let Some(obj) = resposta.as_object_mut() else {
        return;
    };
    let texto_fonte = if let Some(json_val) = obj.get("json") {
        Some(json_val.to_string())
    } else {
        obj.get("body").and_then(Value::as_str).map(String::from)
    };
    let Some(texto) = texto_fonte else {
        return;
    };
    let (cortado, cortou, total) = aplicar_max_chars(&Value::String(texto), max_chars);
    if !cortou {
        return;
    }
    obj.shift_remove("json");
    obj.insert("body".to_string(), cortado);
    obj.insert("truncated".to_string(), Value::Bool(true));
    obj.insert("total_chars".to_string(), json!(total));
}

fn acumular_usados(destino: &mut Vec<String>, novos: Vec<String>) {
    for nome in novos {
        if !destino.contains(&nome) {
            destino.push(nome);
        }
    }
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeMap;

    use super::*;

    fn tool_exemplo() -> ToolApi {
        ToolApi {
            id: "teste_tool".to_string(),
            titulo: "Tool de Teste".to_string(),
            descricao: "GET /items/{id}".to_string(),
            categoria: "Teste".to_string(),
            efeito: "leitura".to_string(),
            schema: json!({
                "type": "object",
                "properties": {
                    "id": { "type": "string" },
                    "count": { "type": "integer", "default": 10 },
                    "mode": { "type": "string", "enum": ["fast", "full"] },
                    "page_limit": { "type": "integer" },
                    "adf": { "type": "string" },
                    "max_chars": { "type": "integer" }
                },
                "required": ["id"],
                "additionalProperties": false
            }),
            request_id: Some("req_1".to_string()),
            service_tag: None,
            service_param: None,
            service_exclude_tag: None,
            response_fields: None,
            grava: false,
        }
    }

    #[test]
    fn validate_args_coercao_defaults_e_erros() {
        let tool = tool_exemplo();

        // Numero vira string quando tipo eh string; aplica default em count.
        let ok = validar_argumentos(&tool, json!({ "id": 123, "mode": "fast" })).unwrap();
        assert_eq!(ok.get("id"), Some(&json!("123")));
        assert_eq!(ok.get("count"), Some(&json!(10)));

        // Desconhecido lista esperados sem max_chars.
        let err_desc = validar_argumentos(&tool, json!({ "id": "a", "foo": 1 })).unwrap_err();
        assert_eq!(err_desc.codigo, "invalid_argument");
        assert_eq!(
            err_desc.mensagem,
            "Unknown argument \"foo\". Expected: id, count, mode, page_limit, adf."
        );

        // page_limit fora do intervalo 1..=1000.
        let err_page =
            validar_argumentos(&tool, json!({ "id": "a", "page_limit": 1001 })).unwrap_err();
        assert_eq!(
            err_page.mensagem,
            "\"page_limit\" must be an integer between 1 and 1000."
        );
    }

    #[test]
    fn take_max_chars_valida_intervalo_e_remove_campo() {
        let (rest, max) = extrair_max_chars(json!({ "id": "1", "max_chars": 50 })).unwrap();
        assert_eq!(max, Some(50));
        assert_eq!(rest, json!({ "id": "1" }));

        let err = extrair_max_chars(json!({ "max_chars": 0 })).unwrap_err();
        assert_eq!(err.codigo, "invalid_argument");
        assert_eq!(
            err.mensagem,
            "Argument \"max_chars\" must be an integer between 1 and 1000000."
        );
    }

    #[test]
    fn limit_response_converte_json_em_body_truncado_e_mantem_cabecalhos_compactos() {
        let mut res = json!({
            "status": 200,
            "statusText": "OK",
            "ok": true,
            "headers": {
                "content-type": "application/json",
                "x-ratelimit-remaining": "99",
                "x-custom-noise": "drop"
            },
            "json": { "texto": "abcdefghij" },
            "truncated": false
        });
        compactar_cabecalhos(&mut res);
        assert!(res["headers"].get("x-custom-noise").is_none());
        assert_eq!(res["headers"]["x-ratelimit-remaining"], "99");

        limitar_resposta(&mut res, 10);
        assert!(res.get("json").is_none());
        assert_eq!(res["truncated"], true);
        assert_eq!(res["body"].as_str().unwrap().encode_utf16().count(), 10);
        assert!(res["total_chars"].as_u64().unwrap() > 10);
    }

    #[tokio::test]
    async fn tool_inexistente_devolve_erro_unknown_tool_no_formato_mcp() {
        let catalogo = CatalogoApi {
            tools: BTreeMap::new(),
            requisicoes: BTreeMap::new(),
            instancias_por_tag: BTreeMap::new(),
            avisos: Vec::new(),
        };
        let (res, usados) =
            executar_tool_api(&catalogo, "nao_existe", json!({}), vec![], vec![]).await;
        assert!(usados.is_empty());
        assert_eq!(res["isError"], true);
        assert_eq!(res["structuredContent"]["ok"], false);
        assert_eq!(res["structuredContent"]["error"]["code"], "unknown_tool");
    }
}
