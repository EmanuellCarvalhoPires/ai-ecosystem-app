//! Conversor de Atlassian Document Format (ADF) para texto em Markdown simples.

use serde_json::Value;

/// Converte um no ou documento ADF em uma string Markdown simples.
///
/// Suporta paragrafos, cabecalhos, listas com marcadores/numeradas, blocos de codigo, links,
/// mencoes, quebras de linha, citacoes, separadores horizontais, negrito, italico, tachado e
/// codigo inline. Nos desconhecidos concatenam recursivamente o texto dos filhos.
pub fn adf_para_texto(valor: &Value) -> String {
    match valor {
        Value::Null | Value::Bool(_) | Value::Number(_) => String::new(),
        Value::String(s) => s.clone(),
        Value::Array(itens) => itens.iter().map(adf_para_texto).collect::<String>(),
        Value::Object(mapa) => {
            let tipo = mapa.get("type").and_then(Value::as_str).unwrap_or("");
            let conteudo = mapa
                .get("content")
                .and_then(Value::as_array)
                .map(Vec::as_slice)
                .unwrap_or(&[]);

            match tipo {
                "doc" => conteudo
                    .iter()
                    .map(adf_para_texto)
                    .filter(|s| !s.is_empty())
                    .collect::<Vec<_>>()
                    .join("\n\n"),

                "paragraph" => conteudo.iter().map(adf_para_texto).collect::<String>(),

                "heading" => {
                    let nivel = mapa
                        .get("attrs")
                        .and_then(|a| a.get("level"))
                        .and_then(|v| {
                            v.as_u64().or_else(|| {
                                v.as_f64()
                                    .filter(|n| n.is_finite() && *n >= 1.0 && *n <= 6.0)
                                    .map(|n| n as u64)
                            })
                        })
                        .filter(|&n| (1..=6).contains(&n))
                        .unwrap_or(1) as usize;
                    let texto = conteudo.iter().map(adf_para_texto).collect::<String>();
                    format!("{} {}", "#".repeat(nivel), texto)
                }

                "bulletList" => conteudo
                    .iter()
                    .map(|item| renderizar_item_lista(item, "- "))
                    .filter(|s| !s.is_empty())
                    .collect::<Vec<_>>()
                    .join("\n"),

                "orderedList" => conteudo
                    .iter()
                    .enumerate()
                    .map(|(indice, item)| renderizar_item_lista(item, &format!("{}. ", indice + 1)))
                    .filter(|s| !s.is_empty())
                    .collect::<Vec<_>>()
                    .join("\n"),

                "listItem" => conteudo
                    .iter()
                    .map(adf_para_texto)
                    .collect::<Vec<_>>()
                    .join("\n"),

                "codeBlock" => {
                    let linguagem = mapa
                        .get("attrs")
                        .and_then(|a| a.get("language"))
                        .and_then(Value::as_str)
                        .unwrap_or("");
                    let codigo = if !conteudo.is_empty() {
                        conteudo.iter().map(adf_para_texto).collect::<String>()
                    } else {
                        mapa.get("text")
                            .and_then(Value::as_str)
                            .unwrap_or("")
                            .to_string()
                    };
                    format!("```{linguagem}\n{codigo}\n```")
                }

                "text" => {
                    let texto_bruto = mapa.get("text").and_then(Value::as_str).unwrap_or("");
                    if texto_bruto.is_empty() {
                        return String::new();
                    }
                    let marcas = mapa
                        .get("marks")
                        .and_then(Value::as_array)
                        .map(Vec::as_slice)
                        .unwrap_or(&[]);
                    aplicar_marcas(texto_bruto, marcas)
                }

                "mention" => {
                    let attrs = mapa.get("attrs");
                    if let Some(texto) = attrs
                        .and_then(|a| a.get("text"))
                        .and_then(Value::as_str)
                        .filter(|s| !s.is_empty())
                    {
                        if texto.starts_with('@') {
                            texto.to_string()
                        } else {
                            format!("@{texto}")
                        }
                    } else if let Some(id) = attrs
                        .and_then(|a| a.get("id"))
                        .and_then(Value::as_str)
                        .filter(|s| !s.is_empty())
                    {
                        format!("@{id}")
                    } else {
                        "@unknown".to_string()
                    }
                }

                "hardBreak" => "\n".to_string(),

                "blockquote" => {
                    let interno = conteudo
                        .iter()
                        .map(adf_para_texto)
                        .collect::<Vec<_>>()
                        .join("\n");
                    interno
                        .split('\n')
                        .map(|linha| format!("> {linha}"))
                        .collect::<Vec<_>>()
                        .join("\n")
                }

                "rule" => "---".to_string(),

                _ => {
                    if !conteudo.is_empty() {
                        conteudo.iter().map(adf_para_texto).collect::<String>()
                    } else if let Some(texto) = mapa.get("text").and_then(Value::as_str) {
                        texto.to_string()
                    } else {
                        String::new()
                    }
                }
            }
        }
    }
}

/// Renderiza um elemento `listItem` com o prefixo da lista (ex: `"- "` ou `"1. "`).
fn renderizar_item_lista(item: &Value, prefixo: &str) -> String {
    let Some(mapa) = item.as_object() else {
        return String::new();
    };
    let conteudo = mapa
        .get("content")
        .and_then(Value::as_array)
        .map(Vec::as_slice)
        .unwrap_or(&[]);
    if conteudo.is_empty() {
        return prefixo.to_string();
    }

    let blocos: Vec<String> = conteudo
        .iter()
        .map(|filho| {
            let tipo_filho = filho.get("type").and_then(Value::as_str).unwrap_or("");
            if tipo_filho == "bulletList" || tipo_filho == "orderedList" {
                adf_para_texto(filho)
                    .split('\n')
                    .map(|linha| format!("  {linha}"))
                    .collect::<Vec<_>>()
                    .join("\n")
            } else {
                adf_para_texto(filho)
            }
        })
        .collect();

    let Some((primeiro, restante)) = blocos.split_first() else {
        return prefixo.to_string();
    };
    if restante.is_empty() {
        return format!("{prefixo}{primeiro}");
    }

    let restante_indentado: Vec<String> = restante
        .iter()
        .map(|bloco| {
            bloco
                .split('\n')
                .map(|linha| {
                    if linha.starts_with("  ") {
                        linha.to_string()
                    } else {
                        format!("  {linha}")
                    }
                })
                .collect::<Vec<_>>()
                .join("\n")
        })
        .collect();

    format!("{prefixo}{primeiro}\n{}", restante_indentado.join("\n"))
}

/// Aplica marcas de formatacao de dentro para fora: code -> em -> strong -> strike -> link.
fn aplicar_marcas(texto: &str, marcas: &[Value]) -> String {
    if texto.is_empty() {
        return String::new();
    }

    fn prioridade(tipo: &str) -> u8 {
        match tipo {
            "code" => 1,
            "em" => 2,
            "strong" => 3,
            "strike" => 4,
            "link" => 5,
            _ => 99,
        }
    }

    let mut ordenadas: Vec<&Value> = marcas.iter().collect();
    ordenadas.sort_by_key(|marca| {
        let tipo = marca.get("type").and_then(Value::as_str).unwrap_or("");
        prioridade(tipo)
    });

    let mut res = texto.to_string();
    for marca in ordenadas {
        let tipo = marca.get("type").and_then(Value::as_str).unwrap_or("");
        match tipo {
            "code" => res = format!("`{res}`"),
            "em" => res = format!("*{res}*"),
            "strong" => res = format!("**{res}**"),
            "strike" => res = format!("~~{res}~~"),
            "link" => {
                let attrs = marca.get("attrs");
                let href = attrs
                    .and_then(|a| a.get("href").and_then(Value::as_str))
                    .or_else(|| attrs.and_then(|a| a.get("url").and_then(Value::as_str)))
                    .unwrap_or("");
                res = format!("[{res}]({href})");
            }
            _ => {}
        }
    }
    res
}

/// Retorna verdadeiro quando o valor e uma raiz de documento ADF (`type: "doc"` com `content` array).
pub fn eh_doc_adf(valor: &Value) -> bool {
    let Some(mapa) = valor.as_object() else {
        return false;
    };
    mapa.get("type").and_then(Value::as_str) == Some("doc")
        && mapa.get("content").is_some_and(Value::is_array)
}

/// Retorna verdadeiro quando o valor e qualquer no ADF valido.
pub fn eh_no_adf(valor: &Value) -> bool {
    let Some(mapa) = valor.as_object() else {
        return false;
    };
    let Some(tipo) = mapa.get("type").and_then(Value::as_str) else {
        return false;
    };
    mapa.get("content").is_some_and(Value::is_array)
        || mapa.get("text").and_then(Value::as_str).is_some()
        || tipo == "hardBreak"
}

/// Percorre `valor` recursivamente e converte qualquer documento ADF (`type: "doc"`) em string.
pub fn converter_campos_adf(valor: &mut Value) {
    if eh_doc_adf(valor) {
        *valor = Value::String(adf_para_texto(valor));
        return;
    }

    match valor {
        Value::Array(itens) => {
            for item in itens {
                converter_campos_adf(item);
            }
        }
        Value::Object(mapa) => {
            for (_, v) in mapa.iter_mut() {
                converter_campos_adf(v);
            }
        }
        _ => {}
    }
}

/// Converte nos ADF apenas nos caminhos separados por ponto informados; se `caminhos` for vazio,
/// aplica auto-deteccao em todo o valor via [`converter_campos_adf`].
pub fn converter_campos_adf_em_caminhos(valor: &mut Value, caminhos: &[&str]) {
    if caminhos.is_empty() {
        converter_campos_adf(valor);
        return;
    }

    for caminho_bruto in caminhos {
        let aparado = caminho_bruto.trim();
        if aparado.is_empty() {
            continue;
        }
        let segmentos: Vec<&str> = aparado.split('.').filter(|s| !s.is_empty()).collect();
        if !segmentos.is_empty() {
            converter_no_caminho(valor, &segmentos);
        }
    }
}

fn converter_no_caminho(alvo: &mut Value, segmentos: &[&str]) {
    match alvo {
        Value::Array(itens) => {
            for item in itens {
                converter_no_caminho(item, segmentos);
            }
        }
        Value::Object(mapa) => {
            let Some((cabeca, cauda)) = segmentos.split_first() else {
                if eh_no_adf(alvo) {
                    *alvo = Value::String(adf_para_texto(alvo));
                }
                return;
            };
            let Some(valor_campo) = mapa.get_mut(*cabeca) else {
                return;
            };
            if cauda.is_empty() {
                if let Value::Array(itens) = valor_campo {
                    for item in itens {
                        if eh_no_adf(item) {
                            *item = Value::String(adf_para_texto(item));
                        }
                    }
                } else if eh_no_adf(valor_campo) {
                    *valor_campo = Value::String(adf_para_texto(valor_campo));
                }
            } else {
                converter_no_caminho(valor_campo, cauda);
            }
        }
        _ => {}
    }
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    #[test]
    fn converte_paragrafo_com_negrito_e_link_para_markdown() {
        let no = json!({
            "type": "paragraph",
            "content": [
                { "type": "text", "text": "texto", "marks": [{ "type": "strong" }] },
                { "type": "text", "text": " " },
                { "type": "text", "text": "rótulo", "marks": [{ "type": "link", "attrs": { "href": "url" } }] }
            ]
        });

        assert_eq!(adf_para_texto(&no), "**texto** [rótulo](url)");
    }

    #[test]
    fn converte_heading_nivel_2() {
        let no = json!({
            "type": "heading",
            "attrs": { "level": 2 },
            "content": [{ "type": "text", "text": "Título Nível 2" }]
        });

        assert_eq!(adf_para_texto(&no), "## Título Nível 2");
    }

    #[test]
    fn converte_lista_com_marcadores_e_ordenada() {
        let bullet_list = json!({
            "type": "bulletList",
            "content": [
                {
                    "type": "listItem",
                    "content": [{ "type": "paragraph", "content": [{ "type": "text", "text": "Primeiro item" }] }]
                },
                {
                    "type": "listItem",
                    "content": [{ "type": "paragraph", "content": [{ "type": "text", "text": "Segundo item" }] }]
                }
            ]
        });
        assert_eq!(
            adf_para_texto(&bullet_list),
            "- Primeiro item\n- Segundo item"
        );

        let ordered_list = json!({
            "type": "orderedList",
            "content": [
                {
                    "type": "listItem",
                    "content": [{ "type": "paragraph", "content": [{ "type": "text", "text": "Passo 1" }] }]
                },
                {
                    "type": "listItem",
                    "content": [{ "type": "paragraph", "content": [{ "type": "text", "text": "Passo 2" }] }]
                }
            ]
        });
        assert_eq!(adf_para_texto(&ordered_list), "1. Passo 1\n2. Passo 2");
    }

    #[test]
    fn converte_code_block_com_linguagem() {
        let no = json!({
            "type": "codeBlock",
            "attrs": { "language": "typescript" },
            "content": [{ "type": "text", "text": "const answer = 42;" }]
        });

        assert_eq!(
            adf_para_texto(&no),
            "```typescript\nconst answer = 42;\n```"
        );
    }

    #[test]
    fn no_desconhecido_retorna_texto_dos_filhos_sem_erro() {
        let no_desconhecido = json!({
            "type": "customWidgetOrPanel",
            "attrs": { "color": "blue" },
            "content": [
                { "type": "text", "text": "Texto do filho 1 " },
                { "type": "text", "text": "e filho 2" }
            ]
        });

        assert_eq!(
            adf_para_texto(&no_desconhecido),
            "Texto do filho 1 e filho 2"
        );
    }

    #[test]
    fn trata_italico_codigo_inline_mencoes_e_quebra_linha() {
        let no = json!({
            "type": "paragraph",
            "content": [
                { "type": "text", "text": "itálico", "marks": [{ "type": "em" }] },
                { "type": "hardBreak" },
                { "type": "text", "text": "código", "marks": [{ "type": "code" }] },
                { "type": "text", "text": " com " },
                { "type": "mention", "attrs": { "id": "user-123", "text": "@maria" } }
            ]
        });

        assert_eq!(adf_para_texto(&no), "*itálico*\n`código` com @maria");
    }

    #[test]
    fn converte_doc_raiz_separando_blocos_com_linha_dupla() {
        let doc = json!({
            "type": "doc",
            "version": 1,
            "content": [
                {
                    "type": "heading",
                    "attrs": { "level": 1 },
                    "content": [{ "type": "text", "text": "Header" }]
                },
                {
                    "type": "paragraph",
                    "content": [{ "type": "text", "text": "First paragraph" }]
                }
            ]
        });

        assert_eq!(adf_para_texto(&doc), "# Header\n\nFirst paragraph");
    }

    #[test]
    fn converte_campos_adf_nos_caminhos_especificados() {
        let mut obj = json!({
            "key": "JIRA-123",
            "fields": {
                "summary": "Summary text",
                "description": {
                    "type": "doc",
                    "version": 1,
                    "content": [
                        {
                            "type": "paragraph",
                            "content": [{ "type": "text", "text": "Descricao em ", "marks": [{ "type": "strong" }] }]
                        }
                    ]
                }
            }
        });

        converter_campos_adf_em_caminhos(&mut obj, &["fields.description"]);
        assert_eq!(obj["key"], "JIRA-123");
        assert_eq!(obj["fields"]["summary"], "Summary text");
        assert_eq!(obj["fields"]["description"], "**Descricao em **");
    }

    #[test]
    fn converte_campos_adf_sem_caminhos_detectando_raizes_doc() {
        let mut obj = json!({
            "key": "JIRA-123",
            "fields": {
                "description": {
                    "type": "doc",
                    "version": 1,
                    "content": [
                        {
                            "type": "paragraph",
                            "content": [{ "type": "text", "text": "Auto converted" }]
                        }
                    ]
                }
            }
        });

        converter_campos_adf(&mut obj);
        assert_eq!(obj["fields"]["description"], "Auto converted");
    }

    #[test]
    fn preserva_campos_nao_adf_e_ausentes() {
        let original = json!({
            "key": "JIRA-123",
            "status": "Done",
            "plainText": "Already text"
        });
        let mut copia = original.clone();

        converter_campos_adf_em_caminhos(&mut copia, &["plainText", "missing"]);
        assert_eq!(copia, original);
    }

    #[test]
    fn suporta_blockquote_regra_horizontal_tachado_lista_aninhada_e_mencao_fallback() {
        let doc = json!({
            "type": "doc",
            "content": [
                {
                    "type": "blockquote",
                    "content": [
                        { "type": "paragraph", "content": [{ "type": "text", "text": "citado", "marks": [{ "type": "strike" }] }] }
                    ]
                },
                { "type": "rule" },
                {
                    "type": "bulletList",
                    "content": [
                        {
                            "type": "listItem",
                            "content": [
                                { "type": "paragraph", "content": [{ "type": "text", "text": "pai" }] },
                                {
                                    "type": "bulletList",
                                    "content": [
                                        { "type": "listItem", "content": [{ "type": "paragraph", "content": [{ "type": "text", "text": "filho" }] }] }
                                    ]
                                }
                            ]
                        }
                    ]
                },
                {
                    "type": "paragraph",
                    "content": [
                        { "type": "mention", "attrs": { "id": "abc" } },
                        { "type": "text", "text": " " },
                        { "type": "mention", "attrs": {} }
                    ]
                }
            ]
        });

        assert_eq!(
            adf_para_texto(&doc),
            "> ~~citado~~\n\n---\n\n- pai\n  - filho\n\n@abc @unknown"
        );
    }
}
