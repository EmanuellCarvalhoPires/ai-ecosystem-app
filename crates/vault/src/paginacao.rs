//! Paginacao sequencial para tools de API (Jira, Confluence, etc.).
//!
//! Suporta cursores baseados em `startAt` (com `total` ou `isLast`) e `nextPageToken` (com
//! `isLast`), respeitando o limite maximo fixo de [`MAX_PAGE_LIMIT`] paginas e corte por
//! tamanho em bytes (`max_bytes`).

use std::future::Future;

use serde_json::{Map, Value};

/// Limite maximo fixo de paginas buscadas em uma chamada paginada.
pub const MAX_PAGE_LIMIT: usize = 20;

const CHAVES_ARRAY_CANDIDATAS: &[&str] = &["issues", "values", "items", "results", "data"];

/// Cursor passado para a funcao que busca a proxima pagina.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CursorPagina {
    /// Indice da pagina (base 1: 1, 2, 3...).
    pub pagina: usize,
    /// Deslocamento `startAt` para a proxima pagina, quando aplicavel.
    pub start_at: Option<u64>,
    /// Token `nextPageToken` para a proxima pagina, quando aplicavel.
    pub next_page_token: Option<String>,
}

/// Pagina uma requisicao sequencialmente a partir da `primeira_resposta`.
///
/// Detecta o array principal de itens em `issues`, `values`, `items`, `results`, `data` ou no
/// primeiro campo array do objeto. Segue `startAt` ou `nextPageToken` ate atingir `limite_paginas`
/// (limitado a [`MAX_PAGE_LIMIT`]), o fim dos dados da API ou `max_bytes`.
pub async fn paginar<F, Fut, E>(
    primeira_resposta: Value,
    limite_paginas: usize,
    max_bytes: Option<usize>,
    mut buscar_proxima: F,
) -> Result<Value, E>
where
    F: FnMut(CursorPagina) -> Fut,
    Fut: Future<Output = Result<Value, E>>,
{
    let limite_efetivo = if limite_paginas >= 1 {
        limite_paginas.min(MAX_PAGE_LIMIT)
    } else {
        1
    };

    if primeira_resposta.is_null() {
        return Ok(primeira_resposta);
    }

    let eh_resposta_http = eh_envelope_http(&primeira_resposta);
    let payload_opt = if eh_resposta_http {
        primeira_resposta.get("json")
    } else {
        Some(&primeira_resposta)
    };

    let Some(p_obj) = payload_opt.and_then(Value::as_object) else {
        return Ok(primeira_resposta);
    };

    let Some(chave_itens) = encontrar_chave_itens(p_obj) else {
        return Ok(primeira_resposta);
    };

    let mut itens_acumulados = p_obj
        .get(&chave_itens)
        .and_then(Value::as_array)
        .cloned()
        .unwrap_or_default();

    // Marcadores de paginacao da primeira pagina.
    let tem_start_at = p_obj.get("startAt").is_some_and(Value::is_number);
    let mut start_at_atual = p_obj
        .get("startAt")
        .and_then(numero_nao_negativo)
        .unwrap_or(0);
    let mut total = p_obj.get("total").and_then(numero_nao_negativo);
    let eh_ultima = p_obj.get("isLast") == Some(&Value::Bool(true));

    let token_inicial = p_obj
        .get("nextPageToken")
        .and_then(Value::as_str)
        .filter(|s| !s.is_empty())
        .map(String::from);
    let tem_next_page_token = token_inicial.is_some();
    let mut token_atual = token_inicial;

    if !tem_start_at && !tem_next_page_token {
        return Ok(primeira_resposta);
    }

    let primeira_contagem = itens_acumulados.len() as u64;
    let mut api_terminou = false;

    if tem_start_at {
        start_at_atual += primeira_contagem;
        if primeira_contagem == 0 || total.is_some_and(|t| start_at_atual >= t) || eh_ultima {
            api_terminou = true;
        }
    } else if tem_next_page_token
        && (token_atual.as_deref().is_none_or(str::is_empty) || eh_ultima || primeira_contagem == 0)
    {
        api_terminou = true;
    }

    if api_terminou || limite_efetivo <= 1 {
        return Ok(primeira_resposta);
    }

    let mut pagina_atual = 1usize;
    let mut truncado = false;
    let mut ultimo_payload = p_obj.clone();

    while pagina_atual < limite_efetivo {
        pagina_atual += 1;
        let cursor = CursorPagina {
            pagina: pagina_atual,
            start_at: tem_start_at.then_some(start_at_atual),
            next_page_token: if tem_next_page_token {
                token_atual.clone()
            } else {
                None
            },
        };

        let prox_res = buscar_proxima(cursor).await?;
        if prox_res.is_null() {
            break;
        }

        let prox_payload = if eh_resposta_http {
            prox_res.get("json")
        } else {
            Some(&prox_res)
        };

        let Some(prox_rec) = prox_payload.and_then(Value::as_object) else {
            break;
        };
        ultimo_payload = prox_rec.clone();

        let Some(novos_itens) = prox_rec.get(&chave_itens).and_then(Value::as_array) else {
            break;
        };
        if novos_itens.is_empty() {
            break;
        }

        itens_acumulados.extend(novos_itens.iter().cloned());

        if let Some(max) = max_bytes.filter(|&m| m > 0) {
            let bytes_atuais = tamanho_json_bytes(&itens_acumulados);
            if bytes_atuais > max {
                truncado = true;
                while itens_acumulados.len() > 1 && tamanho_json_bytes(&itens_acumulados) > max {
                    itens_acumulados.pop();
                }
                break;
            }
        }

        if tem_start_at {
            start_at_atual += novos_itens.len() as u64;
            if let Some(novo_total) = prox_rec.get("total").and_then(numero_nao_negativo) {
                total = Some(novo_total);
            }
            if total.is_some_and(|t| start_at_atual >= t)
                || prox_rec.get("isLast") == Some(&Value::Bool(true))
            {
                break;
            }
        }

        if tem_next_page_token {
            token_atual = prox_rec
                .get("nextPageToken")
                .and_then(Value::as_str)
                .filter(|s| !s.is_empty())
                .map(String::from);
            if token_atual.is_none() || prox_rec.get("isLast") == Some(&Value::Bool(true)) {
                break;
            }
        }
    }

    if eh_resposta_http {
        let mut orig_http = primeira_resposta.as_object().cloned().unwrap_or_default();
        let mut json_mesclado = orig_http
            .get("json")
            .and_then(Value::as_object)
            .cloned()
            .unwrap_or_default();
        aplicar_mesclagem(
            &mut json_mesclado,
            &chave_itens,
            itens_acumulados,
            &ultimo_payload,
            truncado,
        );
        let truncado_original = orig_http.get("truncated") == Some(&Value::Bool(true));
        orig_http.insert("json".to_string(), Value::Object(json_mesclado));
        orig_http.insert(
            "truncated".to_string(),
            Value::Bool(truncado_original || truncado),
        );
        Ok(Value::Object(orig_http))
    } else {
        let mut mesclado = p_obj.clone();
        aplicar_mesclagem(
            &mut mesclado,
            &chave_itens,
            itens_acumulados,
            &ultimo_payload,
            truncado,
        );
        Ok(Value::Object(mesclado))
    }
}

fn eh_envelope_http(valor: &Value) -> bool {
    let Some(obj) = valor.as_object() else {
        return false;
    };
    obj.contains_key("status")
        && obj.contains_key("ok")
        && (obj.contains_key("json") || obj.contains_key("body"))
}

fn encontrar_chave_itens(obj: &Map<String, Value>) -> Option<String> {
    for &candidata in CHAVES_ARRAY_CANDIDATAS {
        if obj.get(candidata).is_some_and(Value::is_array) {
            return Some(candidata.to_string());
        }
    }
    for (chave, val) in obj {
        if val.is_array() {
            return Some(chave.clone());
        }
    }
    None
}

fn aplicar_mesclagem(
    destino: &mut Map<String, Value>,
    chave_itens: &str,
    itens: Vec<Value>,
    ultimo_payload: &Map<String, Value>,
    truncado: bool,
) {
    destino.insert(chave_itens.to_string(), Value::Array(itens));
    if let Some(is_last) = ultimo_payload.get("isLast") {
        destino.insert("isLast".to_string(), is_last.clone());
    }
    let ultimo_nao_eh_last = !eh_truthy(ultimo_payload.get("isLast"));
    match ultimo_payload.get("nextPageToken") {
        Some(tok) if !tok.is_null() && ultimo_nao_eh_last => {
            destino.insert("nextPageToken".to_string(), tok.clone());
        }
        _ => {
            destino.shift_remove("nextPageToken");
        }
    }
    if truncado {
        destino.insert("truncated".to_string(), Value::Bool(true));
    }
}

fn numero_nao_negativo(valor: &Value) -> Option<u64> {
    valor.as_u64().or_else(|| {
        valor
            .as_f64()
            .filter(|n| n.is_finite() && *n >= 0.0)
            .map(|n| n as u64)
    })
}

fn eh_truthy(valor: Option<&Value>) -> bool {
    match valor {
        None | Some(Value::Null) => false,
        Some(Value::Bool(b)) => *b,
        Some(Value::Number(n)) => n.as_f64().is_some_and(|x| x != 0.0 && !x.is_nan()),
        Some(Value::String(s)) => !s.is_empty(),
        Some(Value::Array(_)) | Some(Value::Object(_)) => true,
    }
}

fn tamanho_json_bytes(itens: &[Value]) -> usize {
    serde_json::to_string(itens).map(|s| s.len()).unwrap_or(0)
}

#[cfg(test)]
mod tests {
    use std::convert::Infallible;
    use std::sync::atomic::{AtomicUsize, Ordering};
    use std::sync::Arc;

    use serde_json::json;

    use super::*;

    #[tokio::test]
    async fn start_at_com_3_paginas_e_page_limit_5_retorna_todos_e_para() {
        let paginas = [
            json!({ "startAt": 0, "total": 3, "issues": [{ "id": "1", "key": "A-1" }] }),
            json!({ "startAt": 1, "total": 3, "issues": [{ "id": "2", "key": "A-2" }] }),
            json!({ "startAt": 2, "total": 3, "issues": [{ "id": "3", "key": "A-3" }] }),
        ];

        let chamadas = Arc::new(AtomicUsize::new(1));
        let chamadas_closure = Arc::clone(&chamadas);

        let res = paginar(paginas[0].clone(), 5, None, move |cursor| {
            let chamadas_c = Arc::clone(&chamadas_closure);
            let item = paginas[cursor.pagina - 1].clone();
            async move {
                chamadas_c.fetch_add(1, Ordering::SeqCst);
                Ok::<Value, Infallible>(item)
            }
        })
        .await
        .unwrap();

        assert_eq!(chamadas.load(Ordering::SeqCst), 3);
        assert_eq!(
            res,
            json!({
                "startAt": 0,
                "total": 3,
                "issues": [
                    { "id": "1", "key": "A-1" },
                    { "id": "2", "key": "A-2" },
                    { "id": "3", "key": "A-3" }
                ]
            })
        );
    }

    #[tokio::test]
    async fn segue_next_page_token_ate_is_last_true() {
        let paginas = [
            json!({ "nextPageToken": "tok-2", "isLast": false, "values": ["item-1", "item-2"] }),
            json!({ "nextPageToken": "tok-3", "isLast": false, "values": ["item-3", "item-4"] }),
            json!({ "isLast": true, "values": ["item-5"] }),
        ];

        let chamadas = Arc::new(AtomicUsize::new(1));
        let chamadas_closure = Arc::clone(&chamadas);
        let tokens_recebidos = Arc::new(std::sync::Mutex::new(Vec::new()));
        let tokens_closure = Arc::clone(&tokens_recebidos);

        let res = paginar(paginas[0].clone(), 10, None, move |cursor| {
            let chamadas_c = Arc::clone(&chamadas_closure);
            let tokens_c = Arc::clone(&tokens_closure);
            let pagina = paginas[cursor.pagina - 1].clone();
            let token = cursor.next_page_token.clone();
            async move {
                chamadas_c.fetch_add(1, Ordering::SeqCst);
                tokens_c.lock().unwrap().push(token);
                Ok::<Value, Infallible>(pagina)
            }
        })
        .await
        .unwrap();

        assert_eq!(chamadas.load(Ordering::SeqCst), 3);
        assert_eq!(
            *tokens_recebidos.lock().unwrap(),
            vec![Some("tok-2".to_string()), Some("tok-3".to_string())]
        );
        assert_eq!(
            res,
            json!({
                "values": ["item-1", "item-2", "item-3", "item-4", "item-5"],
                "isLast": true
            })
        );
    }

    #[tokio::test]
    async fn respeita_limite_fixo_de_20_paginas_mesmo_com_page_limit_maior() {
        let chamadas = Arc::new(AtomicUsize::new(1));
        let chamadas_closure = Arc::clone(&chamadas);

        let primeira = json!({
            "startAt": 0,
            "total": 500,
            "issues": [{ "id": "1" }]
        });

        let res = paginar(primeira, 25, None, move |cursor| {
            let chamadas_c = Arc::clone(&chamadas_closure);
            async move {
                chamadas_c.fetch_add(1, Ordering::SeqCst);
                Ok::<Value, Infallible>(json!({
                    "startAt": (cursor.pagina - 1) * 10,
                    "total": 500,
                    "issues": [{ "id": cursor.pagina.to_string() }]
                }))
            }
        })
        .await
        .unwrap();

        assert_eq!(chamadas.load(Ordering::SeqCst), 20);
        assert_eq!(res["issues"].as_array().unwrap().len(), 20);
    }

    #[tokio::test]
    async fn para_na_quinta_pagina_quando_page_limit_eh_5() {
        let chamadas = Arc::new(AtomicUsize::new(1));
        let chamadas_closure = Arc::clone(&chamadas);

        let primeira = json!({
            "startAt": 0,
            "total": 100,
            "issues": [{ "id": "1" }]
        });

        let res = paginar(primeira, 5, None, move |cursor| {
            let chamadas_c = Arc::clone(&chamadas_closure);
            async move {
                chamadas_c.fetch_add(1, Ordering::SeqCst);
                Ok::<Value, Infallible>(json!({
                    "startAt": (cursor.pagina - 1) * 10,
                    "total": 100,
                    "issues": [{ "id": cursor.pagina.to_string() }]
                }))
            }
        })
        .await
        .unwrap();

        assert_eq!(chamadas.load(Ordering::SeqCst), 5);
        assert_eq!(res["issues"].as_array().unwrap().len(), 5);
    }

    #[tokio::test]
    async fn trunca_resposta_e_marca_truncated_quando_max_bytes_excedido() {
        let chamadas = Arc::new(AtomicUsize::new(1));
        let chamadas_closure = Arc::clone(&chamadas);
        let payload_grande = "x".repeat(300);

        let primeira = json!({
            "startAt": 0,
            "total": 100,
            "issues": [{ "id": "1", "data": payload_grande }]
        });

        let res = paginar(primeira, 10, Some(500), move |cursor| {
            let chamadas_c = Arc::clone(&chamadas_closure);
            let dado = payload_grande.clone();
            async move {
                chamadas_c.fetch_add(1, Ordering::SeqCst);
                Ok::<Value, Infallible>(json!({
                    "startAt": (cursor.pagina - 1) * 10,
                    "total": 100,
                    "issues": [{ "id": cursor.pagina.to_string(), "data": dado }]
                }))
            }
        })
        .await
        .unwrap();

        assert_eq!(res["truncated"], true);
        assert!(chamadas.load(Ordering::SeqCst) < 10);
        assert_eq!(res["issues"].as_array().unwrap().len(), 1);
    }

    #[tokio::test]
    async fn envelope_http_mescla_em_json_e_propaga_truncated_externo() {
        let primeira = json!({
            "status": 200,
            "statusText": "OK",
            "ok": true,
            "headers": { "content-type": "application/json" },
            "json": {
                "startAt": 0,
                "total": 100,
                "results": [{ "id": "1", "texto": "a".repeat(250) }]
            },
            "truncated": false
        });

        let res = paginar(primeira, 5, Some(300), move |cursor| async move {
            Ok::<Value, Infallible>(json!({
                "status": 200,
                "statusText": "OK",
                "ok": true,
                "json": {
                    "startAt": cursor.start_at.unwrap_or(0),
                    "total": 100,
                    "results": [{ "id": cursor.pagina.to_string(), "texto": "b".repeat(250) }]
                },
                "truncated": false
            }))
        })
        .await
        .unwrap();

        assert_eq!(res["truncated"], true);
        assert_eq!(res["json"]["truncated"], true);
        assert_eq!(res["json"]["results"].as_array().unwrap().len(), 1);
    }

    #[tokio::test]
    async fn detecta_array_fallback_quando_chaves_candidatas_nao_existem() {
        let primeira = json!({
            "startAt": 0,
            "total": 2,
            "customRows": [{ "n": 1 }]
        });

        let res = paginar(primeira, 5, None, move |_| async move {
            Ok::<Value, Infallible>(json!({
                "startAt": 1,
                "total": 2,
                "customRows": [{ "n": 2 }]
            }))
        })
        .await
        .unwrap();

        assert_eq!(res["customRows"], json!([{ "n": 1 }, { "n": 2 }]));
    }
}
