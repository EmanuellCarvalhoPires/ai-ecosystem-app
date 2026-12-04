//! Tool `http_request` e requisição interna (API `CofreSegredos`), com aprovação, redirecionamentos
//! seguros e redação dos segredos. Porte de `secrets/broker.ts`, do trecho do `http_request` em
//! `server/mcp.ts` e do `request` de `secrets/secretVaultService.ts` do plugin Environment Keys.
//!
//! Nada de segredo cruza um `.await` dentro de um lock: as funções recebem cópias dos registros.

use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;
use std::sync::Mutex;
use std::time::Duration;

use ai_ecosystem_core::mcp::Futuro;
use ai_ecosystem_core::segredos::{PedidoHttpInterno, RespostaHttpInterna};
use base64::engine::general_purpose::STANDARD as BASE64;
use base64::Engine;
use serde_json::{json, Map, Value};
use url::Url;

use crate::catalogo_api::CatalogoApi;
use crate::dica::{dica_para, get_elegivel, IndiceEndpoints};
use crate::execucao_api::executar_tool_api_com_limites;
use crate::modelo::{Segredo, Valor};
use crate::preparo::{
    preparar, DecisaoRedirecionamento, EntradaRequisicao, ErroPolitica, OpcoesPreparo,
};
use crate::redator::{Redator, MASCARA_INSPECTOR, MASCARA_PADRAO};
use crate::resposta::{aplicar_max_chars, lista_de_campos, projetar_campos, salvar_resposta};
use crate::transporte::{
    codificacao_do_corpo, enviar_com_limites, RespostaBruta, REDIRECIONAMENTOS_MAXIMOS,
    RESPOSTA_MAXIMA, TEMPO_LIMITE_PADRAO,
};

/// Texto da recusa, igual ao do broker do plugin (que cita o Obsidian: mantido para a paridade da sombra).
const MENSAGEM_NEGADA: &str = "The user denied this request in Obsidian.";

/// Argumentos que o schema do `http_request` aceita.
const ARGUMENTOS_CONHECIDOS: &[&str] = &[
    "method",
    "url",
    "headers",
    "body",
    "fields",
    "max_chars",
    "save_to",
];

/// Pede ao usuário que aprove um envio. `true` = aprovado; recusa ou tempo esgotado = `false`.
pub trait Aprovador: Send + Sync {
    fn pedir<'a>(&'a self, resumo: String) -> Futuro<'a, bool>;
}

/// Limites do transporte (os do plugin; os testes usam valores menores).
#[derive(Debug, Clone, Copy)]
pub struct LimitesHttp {
    pub tempo_limite: Duration,
    pub resposta_maxima: usize,
    pub redirecionamentos_maximos: usize,
}

impl Default for LimitesHttp {
    fn default() -> Self {
        Self {
            tempo_limite: TEMPO_LIMITE_PADRAO,
            resposta_maxima: RESPOSTA_MAXIMA,
            redirecionamentos_maximos: REDIRECIONAMENTOS_MAXIMOS,
        }
    }
}

/// Result MCP como o `toolResult` do plugin: o texto é o JSON compacto (`JSON.stringify` sem
/// indentação) e `structuredContent` é o próprio objeto.
pub fn resultado_mcp(valor: Value, erro: bool) -> Value {
    let estruturado = if valor.is_object() {
        valor.clone()
    } else {
        json!({ "result": valor })
    };
    json!({
        "content": [{ "type": "text", "text": valor.to_string() }],
        "structuredContent": estruturado,
        "isError": erro,
    })
}

fn falha(codigo: &str, mensagem: &str) -> Value {
    falha_com_dica(codigo, mensagem, None)
}

fn falha_com_dica(codigo: &str, mensagem: &str, dica: Option<&Value>) -> Value {
    let mut obj = Map::new();
    obj.insert("ok".to_string(), Value::Bool(false));
    obj.insert(
        "error".to_string(),
        json!({ "code": codigo, "message": mensagem }),
    );
    if let Some(d) = dica {
        obj.insert("vault_tool_hint".to_string(), d.clone());
    }
    resultado_mcp(Value::Object(obj), true)
}

fn argumento_invalido(mensagem: &str) -> (Value, Vec<String>) {
    (falha("invalid_argument", mensagem), Vec::new())
}

/// `String(v)` do JavaScript, para os valores de cabeçalho que não vêm como texto.
pub(crate) fn texto_js(v: &Value) -> String {
    match v {
        Value::String(s) => s.clone(),
        Value::Null => "null".to_string(),
        Value::Bool(b) => b.to_string(),
        Value::Number(n) => match n.as_f64() {
            Some(f) if f.fract() == 0.0 && f.abs() < 1e21 => format!("{f:.0}"),
            _ => n.to_string(),
        },
        Value::Array(a) => a.iter().map(texto_js).collect::<Vec<_>>().join(","),
        Value::Object(_) => "[object Object]".to_string(),
    }
}

pub(crate) fn inteiro_de(v: &Value) -> Option<i64> {
    match v {
        Value::Number(n) => n.as_i64().or_else(|| {
            n.as_f64()
                .filter(|f| f.fract() == 0.0 && f.abs() < 9.0e15)
                .map(|f| f as i64)
        }),
        _ => None,
    }
}

/// Executa a tool `http_request` com os limites do plugin.
///
/// Devolve o result MCP e os nomes dos segredos e Values usados (para `marcar_uso`; vazio quando
/// nada foi enviado).
#[allow(clippy::too_many_arguments)]
pub async fn executar_http_request(
    args: Value,
    segredos: Vec<Segredo>,
    valores: Vec<Valor>,
    aprovador: &dyn Aprovador,
    pasta_dados: &Path,
    catalogo: Option<&CatalogoApi>,
    vistas: Option<&Mutex<BTreeMap<String, BTreeSet<String>>>>,
    agente: &str,
) -> (Value, Vec<String>) {
    executar_http_request_com_limites(
        args,
        segredos,
        valores,
        aprovador,
        pasta_dados,
        LimitesHttp::default(),
        catalogo,
        vistas,
        agente,
    )
    .await
}

/// Igual a [`executar_http_request`], com os limites parametrizáveis (para os testes).
#[allow(clippy::too_many_arguments)]
pub async fn executar_http_request_com_limites(
    args: Value,
    segredos: Vec<Segredo>,
    valores: Vec<Valor>,
    aprovador: &dyn Aprovador,
    pasta_dados: &Path,
    limites: LimitesHttp,
    catalogo: Option<&CatalogoApi>,
    vistas: Option<&Mutex<BTreeMap<String, BTreeSet<String>>>>,
    agente: &str,
) -> (Value, Vec<String>) {
    let vazio = Map::new();
    let argumentos = args.as_object().unwrap_or(&vazio);

    // 1. Validação dos argumentos.
    if ["path", "filePath", "save_path"]
        .iter()
        .any(|k| argumentos.contains_key(*k))
    {
        return argumento_invalido("Specifying a custom path is not allowed.");
    }
    if let Some(desconhecido) = argumentos
        .keys()
        .find(|k| !ARGUMENTOS_CONHECIDOS.contains(&k.as_str()))
    {
        return argumento_invalido(&format!("Unknown argument \"{desconhecido}\"."));
    }
    if let Some(v) = argumentos.get("save_to") {
        if !v.is_boolean() {
            return argumento_invalido("Argument \"save_to\" must be a boolean.");
        }
    }
    let mut campos: Option<Vec<String>> = None;
    if let Some(v) = argumentos.get("fields") {
        match v.as_str() {
            Some(texto) => campos = Some(lista_de_campos(texto)),
            None => return argumento_invalido("Argument \"fields\" must be a string."),
        }
    }
    let mut max_chars: Option<usize> = None;
    if let Some(v) = argumentos.get("max_chars") {
        match inteiro_de(v) {
            Some(n) if (1..=1_000_000).contains(&n) => max_chars = Some(n as usize),
            _ => {
                return argumento_invalido(
                    "Argument \"max_chars\" must be an integer between 1 and 1000000.",
                )
            }
        }
    }
    let mut incluir_cabecalhos = false;
    let mut cabecalhos_envio: Vec<(String, String)> = Vec::new();
    if let Some(v) = argumentos.get("headers") {
        match v {
            Value::Bool(b) => incluir_cabecalhos = *b,
            Value::Object(m) => {
                for (k, valor) in m {
                    cabecalhos_envio.push((k.clone(), texto_js(valor)));
                }
            }
            _ => return argumento_invalido("Argument \"headers\" must be a boolean."),
        }
    }
    let salvar = argumentos.get("save_to") == Some(&Value::Bool(true));

    let entrada = EntradaRequisicao {
        metodo: argumentos
            .get("method")
            .and_then(Value::as_str)
            .unwrap_or("")
            .to_string(),
        url: argumentos
            .get("url")
            .and_then(Value::as_str)
            .unwrap_or("")
            .to_string(),
        cabecalhos: cabecalhos_envio,
        corpo: argumentos
            .get("body")
            .and_then(Value::as_str)
            .map(String::from),
    };

    // 1b. Antes de enviar, GET elegível executa a tool de API direto e devolve com `via_tool`.
    let mut dica: Option<Value> = None;
    if let Some(cat) = catalogo {
        let indice = IndiceEndpoints::novo(cat);
        if let Some((tool_id, args_tool)) =
            get_elegivel(cat, &indice, &entrada.metodo, &entrada.url)
        {
            let (res_tool, usados_tool) = executar_tool_api_com_limites(
                cat,
                &tool_id,
                args_tool,
                segredos.clone(),
                valores.clone(),
                limites,
            )
            .await;
            if res_tool.get("isError") == Some(&Value::Bool(false)) {
                if let Some(mut obj) = res_tool
                    .get("structuredContent")
                    .and_then(Value::as_object)
                    .cloned()
                {
                    obj.insert("via_tool".to_string(), Value::String(tool_id));
                    return (resultado_mcp(Value::Object(obj), false), usados_tool);
                }
            }
        }
        dica = dica_para(&indice, &entrada.metodo, &entrada.url, vistas, agente);
    }

    // 2. Preparo: placeholders, hosts e políticas.
    let preparada = match preparar(&entrada, &segredos, &valores, &OpcoesPreparo::default()) {
        Ok(p) => p,
        Err(e) => {
            return (
                falha_com_dica(e.codigo.as_str(), &e.mensagem, dica.as_ref()),
                Vec::new(),
            )
        }
    };

    let mut nomes = preparada.segredos_usados.clone();
    nomes.extend(preparada.valores_usados.iter().cloned());

    // Só os registros usados entram no redator da resposta (como o plugin).
    let segredos_usados: Vec<Segredo> = segredos
        .iter()
        .filter(|s| preparada.segredos_usados.contains(&s.nome))
        .cloned()
        .collect();
    let valores_usados: Vec<Valor> = valores
        .iter()
        .filter(|v| preparada.valores_usados.contains(&v.nome))
        .cloned()
        .collect();
    let redator = Redator::de_cofre(&segredos_usados, &valores_usados, MASCARA_PADRAO);

    // 3. Aprovação.
    if preparada.precisa_aprovacao {
        let resumo = format!(
            "Posso enviar {} para {}?",
            preparada.metodo,
            redator.redigir(&preparada.alvo_exibicao).0
        );
        if !aprovador.pedir(resumo).await {
            return (
                falha_com_dica("denied", MENSAGEM_NEGADA, dica.as_ref()),
                Vec::new(),
            );
        }
    }

    // 4. Envio, revalidando o destino a cada redirecionamento.
    let revalidar = |proxima: &Url, status: u16| -> Result<(), ErroPolitica> {
        match preparada.decisao_redirecionamento(proxima, status, &segredos, &valores) {
            DecisaoRedirecionamento::Seguir => Ok(()),
            DecisaoRedirecionamento::Parar => Err(ErroPolitica::host_not_allowed(
                "Redirect not allowed for this request.",
            )),
        }
    };
    let bruta = match enviar_com_limites(
        &preparada,
        limites.tempo_limite,
        limites.resposta_maxima,
        limites.redirecionamentos_maximos,
        &revalidar,
    )
    .await
    {
        Ok(r) => r,
        Err(e) => {
            let mensagem = redator.redigir(&e.0).0;
            return (
                falha_com_dica("upstream_error", &mensagem, dica.as_ref()),
                Vec::new(),
            );
        }
    };

    // 5. Redação com "***".
    let redacoes = std::cell::Cell::new(0usize);
    let limpar = |texto: &str| -> String {
        let (limpo, n) = redator.redigir(texto);
        redacoes.set(redacoes.get() + n);
        limpo
    };
    let mut cabecalhos = Map::new();
    for (k, v) in &bruta.cabecalhos {
        cabecalhos.insert(k.clone(), Value::String(limpar(v)));
    }
    let content_type = bruta
        .cabecalhos
        .iter()
        .find(|(k, _)| k == "content-type")
        .map(|(_, v)| v.as_str())
        .unwrap_or("");
    let mut codificacao = codificacao_do_corpo(content_type);
    let corpo_texto_base64 = if codificacao == "base64" {
        Some(BASE64.encode(&bruta.corpo))
    } else {
        None
    };
    let segredo_nos_bytes = codificacao == "base64" && segredo_nos_bytes(&bruta.corpo, &redator);
    if segredo_nos_bytes {
        redacoes.set(redacoes.get() + 1);
        codificacao = "omitted";
    }
    let corpo_texto = if segredo_nos_bytes {
        String::new()
    } else {
        match codificacao {
            "text" => {
                let bruto = String::from_utf8_lossy(&bruta.corpo).into_owned();
                limpar(&bruto)
            }
            "base64" => corpo_texto_base64.unwrap_or_default(),
            _ => String::new(),
        }
    };
    let url_final = limpar(&bruta.url_final);
    let status_text = limpar(&bruta.status_text);
    let redacoes_total = redacoes.get();

    // 6. Resposta.
    let usados = nomes;
    if salvar {
        let salva = match salvar_resposta(pasta_dados, &Value::String(corpo_texto)) {
            Ok(s) => s,
            Err(e) => {
                let mensagem = redator.redigir(&e).0;
                return (
                    falha_com_dica("internal_error", &mensagem, dica.as_ref()),
                    usados,
                );
            }
        };
        let mut res = Map::new();
        res.insert("ok".to_string(), Value::Bool(true));
        res.insert("status".to_string(), json!(bruta.status));
        res.insert("headers".to_string(), Value::Object(cabecalhos));
        for chave in ["saved_to", "bytes", "top_keys"] {
            res.insert(chave.to_string(), salva[chave].clone());
        }
        if let Some(d) = dica {
            res.insert("vault_tool_hint".to_string(), d);
        }
        return (resultado_mcp(Value::Object(res), false), usados);
    }

    let analisado = serde_json::from_str::<Value>(&corpo_texto)
        .ok()
        .filter(|v| v.is_object() || v.is_array());
    let corpo_final: Value = match analisado {
        Some(json_corpo) => match campos.as_deref() {
            Some(lista) if !lista.is_empty() => projetar_campos(&json_corpo, &lista.join(",")),
            _ => json_corpo,
        },
        None => Value::String(corpo_texto),
    };
    let mut truncado = bruta.truncado;
    let mut total_chars: Option<usize> = None;
    let corpo_resposta = match max_chars {
        Some(max) => {
            let (cortado, cortou, total) = aplicar_max_chars(&corpo_final, max);
            if cortou {
                truncado = true;
                total_chars = Some(total);
            }
            cortado
        }
        None => corpo_final,
    };

    let mut res = Map::new();
    res.insert("ok".to_string(), Value::Bool(true));
    res.insert("status".to_string(), json!(bruta.status));
    res.insert("statusText".to_string(), Value::String(status_text));
    if incluir_cabecalhos {
        res.insert("headers".to_string(), Value::Object(cabecalhos));
    }
    res.insert("body".to_string(), corpo_resposta);
    res.insert("bodyEncoding".to_string(), json!(codificacao));
    res.insert("bodyBytes".to_string(), json!(bruta.corpo.len()));
    res.insert("truncated".to_string(), Value::Bool(truncado));
    if let Some(total) = total_chars {
        res.insert("total_chars".to_string(), json!(total));
    }
    res.insert("finalUrl".to_string(), Value::String(url_final));
    res.insert("redactions".to_string(), json!(redacoes_total));
    if let Some(d) = dica {
        res.insert("vault_tool_hint".to_string(), d);
    }
    (resultado_mcp(Value::Object(res), false), usados)
}

/// Diz se um valor guardado (ou uma codificação dele) está nos bytes, lidos como Latin-1 e como UTF-8.
pub(crate) fn segredo_nos_bytes(bytes: &[u8], redator: &Redator) -> bool {
    let latin1: String = bytes.iter().map(|&b| b as char).collect();
    redator.redigir(&latin1).1 > 0 || redator.redigir(&String::from_utf8_lossy(bytes)).1 > 0
}

/// Requisição interna, igual ao `secrets.request` do plugin: placeholders em URL e corpo
/// permitidos, Value fora dos hosts = erro (sem diálogo), `corpo_cru` recusa corpo com valor
/// guardado, e a resposta mascara todos os segredos com `[REDACTED]`.
pub async fn executar_interno(
    pedido: PedidoHttpInterno,
    segredos: Vec<Segredo>,
    valores: Vec<Valor>,
    modulo_chamador: &str,
) -> Result<RespostaHttpInterna, String> {
    executar_interno_com_uso(pedido, segredos, valores, modulo_chamador)
        .await
        .0
}

/// Igual a [`executar_interno`], e devolve também os nomes usados (para `marcar_uso`).
pub async fn executar_interno_com_uso(
    pedido: PedidoHttpInterno,
    segredos: Vec<Segredo>,
    valores: Vec<Valor>,
    modulo_chamador: &str,
) -> (Result<RespostaHttpInterna, String>, Vec<String>) {
    executar_interno_com_limites(
        pedido,
        segredos,
        valores,
        modulo_chamador,
        LimitesHttp::default(),
    )
    .await
}

/// Igual a [`executar_interno_com_uso`], com os limites parametrizáveis (para os testes).
pub async fn executar_interno_com_limites(
    pedido: PedidoHttpInterno,
    segredos: Vec<Segredo>,
    valores: Vec<Valor>,
    // O plugin só usa o chamador como rótulo do log de auditoria, que o app não tem (o Inspector cobre).
    _modulo_chamador: &str,
    mut limites: LimitesHttp,
) -> (Result<RespostaHttpInterna, String>, Vec<String>) {
    // Máscara de todos os segredos e Values conhecidos, em qualquer mensagem que saia daqui.
    let redator = Redator::de_cofre(&segredos, &valores, MASCARA_INSPECTOR);
    let mascarar = |texto: &str| redator.redigir(texto).0;

    if let Some(ms) = pedido.tempo_limite_ms.filter(|ms| *ms > 0) {
        limites.tempo_limite = Duration::from_millis(ms);
    }

    let entrada = EntradaRequisicao {
        metodo: pedido.metodo.to_uppercase(),
        url: pedido.url.clone(),
        cabecalhos: pedido.cabecalhos.clone(),
        corpo: pedido.corpo.clone(),
    };
    let opcoes = OpcoesPreparo {
        permitir_url_e_corpo: true,
        corpo_cru: pedido.corpo_cru,
    };
    let preparada = match preparar(&entrada, &segredos, &valores, &opcoes) {
        Ok(p) => p,
        Err(e) => return (Err(mascarar(&e.mensagem)), Vec::new()),
    };
    // Sem diálogo neste caminho: um Value só pode ir aos hosts dele, como um segredo.
    if !preparada.valores_fora_do_host.is_empty() {
        let mensagem = format!(
            "{} is not allowed for {}. Add the host to the value's allowed hosts in Obsidian.",
            preparada.valores_fora_do_host.join(", "),
            preparada.alvo_exibicao
        );
        return (Err(mascarar(&mensagem)), Vec::new());
    }

    let mut nomes = preparada.segredos_usados.clone();
    nomes.extend(preparada.valores_usados.iter().cloned());

    let revalidar = |proxima: &Url, status: u16| -> Result<(), ErroPolitica> {
        match preparada.decisao_redirecionamento(proxima, status, &segredos, &valores) {
            DecisaoRedirecionamento::Seguir => Ok(()),
            DecisaoRedirecionamento::Parar => Err(ErroPolitica::host_not_allowed(
                "Redirect not allowed for this request.",
            )),
        }
    };
    let bruta: RespostaBruta = match enviar_com_limites(
        &preparada,
        limites.tempo_limite,
        limites.resposta_maxima,
        limites.redirecionamentos_maximos,
        &revalidar,
    )
    .await
    {
        Ok(r) => r,
        Err(e) => return (Err(mascarar(&e.0)), Vec::new()),
    };

    let content_type = bruta
        .cabecalhos
        .iter()
        .find(|(k, _)| k == "content-type")
        .map(|(_, v)| v.as_str())
        .unwrap_or("");
    let corpo = match codificacao_do_corpo(content_type) {
        "text" => String::from_utf8_lossy(&bruta.corpo).into_owned(),
        "base64" => BASE64.encode(&bruta.corpo),
        _ => String::new(),
    };
    let cabecalhos: Vec<(String, String)> = bruta
        .cabecalhos
        .iter()
        .map(|(k, v)| (k.clone(), mascarar(v)))
        .collect();

    (
        Ok(RespostaHttpInterna {
            status: bruta.status,
            cabecalhos,
            corpo: mascarar(&corpo),
            truncado: bruta.truncado,
        }),
        nomes,
    )
}
