//! Forma da resposta do http_request: projeção de campos, corte por caracteres e resposta salva
//! (porte de `tools/responseShape.ts` e `tools/savedResponses.ts` do plugin).

use std::path::Path;

use serde_json::{Map, Value};

use crate::PASTA_RESPOSTAS;

/// Separa uma lista de caminhos por vírgula: apara espaços e descarta entradas vazias.
pub fn lista_de_campos(texto: &str) -> Vec<String> {
    texto
        .split(',')
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
        .collect()
}

/// Grava `valor` no caminho `segmentos`, criando objetos intermediários (um intermediário que não
/// seja objeto é trocado por um objeto novo).
fn gravar_fundo(alvo: &mut Map<String, Value>, segmentos: &[String], valor: Value) {
    let (primeiro, resto) = match segmentos.split_first() {
        Some(par) => par,
        None => return,
    };
    if resto.is_empty() {
        alvo.insert(primeiro.clone(), valor);
        return;
    }
    let precisa_objeto = !matches!(alvo.get(primeiro), Some(Value::Object(_)));
    if precisa_objeto {
        alvo.insert(primeiro.clone(), Value::Object(Map::new()));
    }
    if let Some(Value::Object(filho)) = alvo.get_mut(primeiro) {
        gravar_fundo(filho, resto, valor);
    }
}

/// Projeta os caminhos de `fields` (separados por vírgula, com pontos para aninhar) de `valor`.
/// Caminho inexistente vira `null`; caminho que atravessa um array devolve o array inteiro.
pub fn projetar_campos(valor: &Value, fields: &str) -> Value {
    let mut resultado = Map::new();

    for caminho in lista_de_campos(fields) {
        let segmentos: Vec<String> = caminho
            .split('.')
            .filter(|s| !s.is_empty())
            .map(String::from)
            .collect();
        if segmentos.is_empty() {
            continue;
        }

        let mut atual: Option<&Value> = Some(valor);
        let mut alvo: &[String] = &segmentos;
        let mut encontrado = Value::Null;

        for (i, seg) in segmentos.iter().enumerate() {
            let contenedor = match atual {
                Some(v @ (Value::Object(_) | Value::Array(_))) => v,
                _ => {
                    encontrado = Value::Null;
                    alvo = &segmentos;
                    break;
                }
            };
            let proximo: Option<&Value> = match contenedor {
                Value::Object(m) => m.get(seg),
                Value::Array(a) => seg
                    .parse::<usize>()
                    .ok()
                    .filter(|n| n.to_string() == *seg)
                    .and_then(|n| a.get(n)),
                _ => None,
            };
            if let Some(v @ Value::Array(_)) = proximo {
                // O caminho entrou num array: devolve o array inteiro.
                encontrado = v.clone();
                alvo = &segmentos[..=i];
                break;
            }
            if i == segmentos.len() - 1 {
                encontrado = proximo.cloned().unwrap_or(Value::Null);
                alvo = &segmentos;
            } else {
                atual = proximo;
            }
        }

        gravar_fundo(&mut resultado, alvo, encontrado);
    }

    Value::Object(resultado)
}

/// Texto do corpo como o plugin mede: string é ela mesma, o resto é o JSON compacto.
fn texto_do_corpo(valor: &Value) -> String {
    match valor {
        Value::String(s) => s.clone(),
        outro => outro.to_string(),
    }
}

/// Corta o corpo em `max` caracteres (unidades UTF-16, como o `length` do JavaScript).
/// Devolve `(corpo, cortou, total_de_caracteres)`: se não cortou, o corpo volta como veio e o
/// total é o tamanho do texto.
pub fn aplicar_max_chars(valor: &Value, max: usize) -> (Value, bool, usize) {
    let texto = texto_do_corpo(valor);
    let unidades: Vec<u16> = texto.encode_utf16().collect();
    let total = unidades.len();
    if total <= max {
        return (valor.clone(), false, total);
    }
    let cortado = String::from_utf16_lossy(&unidades[..max]);
    (Value::String(cortado), true, total)
}

/// Grava o corpo (já mascarado) em `<pasta_dados>\respostas\<uuid>.json` e devolve
/// `{saved_to, bytes, top_keys}`. `corpo` string é gravado como está; outro valor vira JSON compacto.
pub fn salvar_resposta(pasta_dados: &Path, corpo: &Value) -> Result<Value, String> {
    let texto = texto_do_corpo(corpo);
    let bytes = texto.len();

    let top_keys = match serde_json::from_str::<Value>(&texto) {
        Ok(Value::Object(m)) => Value::Array(m.keys().map(|k| Value::String(k.clone())).collect()),
        _ => Value::Null,
    };

    let caminho = pasta_dados
        .join(PASTA_RESPOSTAS)
        .join(format!("{}.json", uuid::Uuid::new_v4()));
    ai_ecosystem_core::pastas::gravar_atomico(&caminho, texto.as_bytes())
        .map_err(|e| e.to_string())?;

    let mut saida = Map::new();
    saida.insert(
        "saved_to".to_string(),
        Value::String(caminho.to_string_lossy().into_owned()),
    );
    saida.insert("bytes".to_string(), Value::from(bytes));
    saida.insert("top_keys".to_string(), top_keys);
    Ok(Value::Object(saida))
}

#[cfg(test)]
mod testes {
    use super::*;
    use serde_json::json;

    #[test]
    fn lista_apara_e_descarta_vazios() {
        assert_eq!(
            lista_de_campos(" a , b.c ,, "),
            vec!["a".to_string(), "b.c".to_string()]
        );
    }

    #[test]
    fn projeta_caminhos_simples_e_aninhados() {
        let v = json!({"key": "K-1", "fields": {"summary": "S", "outro": 1}});
        assert_eq!(
            projetar_campos(&v, "key,fields.summary"),
            json!({"key": "K-1", "fields": {"summary": "S"}})
        );
    }

    #[test]
    fn caminho_inexistente_vira_null() {
        let v = json!({"a": {"b": 1}});
        assert_eq!(
            projetar_campos(&v, "x,a.z,a.b.c,a.ausente.d"),
            json!({
                "x": null,
                "a": {
                    "z": null,
                    "b": {"c": null},
                    "ausente": {"d": null}
                }
            })
        );
    }

    #[test]
    fn caminho_que_atravessa_array_devolve_o_array() {
        let v = json!({"itens": [{"id": 1}, {"id": 2}], "n": 3});
        assert_eq!(
            projetar_campos(&v, "itens.id,n"),
            json!({"itens": [{"id": 1}, {"id": 2}], "n": 3})
        );
        let v2 = json!({"a": {"lista": [1, 2, 3]}});
        assert_eq!(
            projetar_campos(&v2, "a.lista.0"),
            json!({"a": {"lista": [1, 2, 3]}})
        );
    }

    #[test]
    fn campos_sem_caminho_valido_dao_objeto_vazio() {
        let v = json!({"a": 1});
        assert_eq!(projetar_campos(&v, " , ."), json!({}));
    }

    #[test]
    fn max_chars_nao_corta_quando_cabe() {
        let v = json!({"a": 1});
        let (corpo, cortou, total) = aplicar_max_chars(&v, 100);
        assert_eq!(corpo, v);
        assert!(!cortou);
        assert_eq!(total, 7);
    }

    #[test]
    fn max_chars_corta_json_como_texto() {
        let v = json!({"abc": "defghij"});
        let (corpo, cortou, total) = aplicar_max_chars(&v, 5);
        assert!(cortou);
        assert_eq!(total, 17);
        assert_eq!(corpo, json!("{\"abc"));
    }

    #[test]
    fn max_chars_em_texto_puro() {
        let (corpo, cortou, total) = aplicar_max_chars(&json!("abcdef"), 3);
        assert_eq!((corpo, cortou, total), (json!("abc"), true, 6));
    }

    #[test]
    fn salvar_grava_arquivo_e_devolve_chaves() {
        let pasta = tempfile::tempdir().unwrap();
        let corpo = json!("{\"b\":1,\"a\":2}");
        let r = salvar_resposta(pasta.path(), &corpo).unwrap();
        let caminho = std::path::PathBuf::from(r["saved_to"].as_str().unwrap());
        assert!(caminho.starts_with(pasta.path().join(PASTA_RESPOSTAS)));
        assert_eq!(
            std::fs::read_to_string(&caminho).unwrap(),
            "{\"b\":1,\"a\":2}"
        );
        assert_eq!(r["bytes"], json!(13));
        assert_eq!(r["top_keys"], json!(["b", "a"]));
    }

    #[test]
    fn salvar_texto_que_nao_e_objeto_tem_top_keys_nulo() {
        let pasta = tempfile::tempdir().unwrap();
        let r = salvar_resposta(pasta.path(), &json!("[1,2]")).unwrap();
        assert_eq!(r["top_keys"], Value::Null);
        let r = salvar_resposta(pasta.path(), &json!("texto livre")).unwrap();
        assert_eq!(r["top_keys"], Value::Null);
    }

    #[test]
    fn salvar_preserva_arquivos_antigos() {
        let pasta = tempfile::tempdir().unwrap();
        let pasta_respostas = pasta.path().join(PASTA_RESPOSTAS);
        std::fs::create_dir_all(&pasta_respostas).unwrap();
        let antigo = pasta_respostas.join("antigo.json");
        std::fs::write(&antigo, "conteudo antigo").unwrap();

        let r = salvar_resposta(pasta.path(), &json!("{\"key\":\"val\"}")).unwrap();
        let novo = std::path::PathBuf::from(r["saved_to"].as_str().unwrap());

        assert_eq!(std::fs::read_to_string(&antigo).unwrap(), "conteudo antigo");
        assert!(novo.exists());
    }
}
