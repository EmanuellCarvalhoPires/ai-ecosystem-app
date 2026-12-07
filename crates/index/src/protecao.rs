//! Arquivos bloqueados e redação de segredos: delega para `ai_ecosystem_core::protecao`
//! e aplica redação recursiva nas estruturas JSON de achados.

use serde_json::{Map, Value};

pub use ai_ecosystem_core::protecao::{Redator, MARCA_REDIGIDO};

const CAMPOS_TEXTO: [&str; 5] = ["conteudo", "trecho", "secao_trecho", "valor", "corpo"];

/// Verdadeiro para arquivos de credencial, chave e configuração que nenhuma tool pode ler ou listar.
pub fn eh_caminho_bloqueado(caminho: &str, config_dir: &str) -> bool {
    ai_ecosystem_core::protecao::eh_caminho_sensivel_no_cofre(caminho, config_dir)
}

/// Troca formatos conhecidos de segredo (e valores do cofre, se houver) por `[REDIGIDO]`.
pub fn redigir_segredos(texto: &str, redator: Option<&Redator>) -> String {
    ai_ecosystem_core::protecao::redigir(texto, redator)
}

fn redigir_valor_simples(v: &Value, redator: Option<&Redator>) -> Value {
    match v {
        Value::String(s) => Value::String(redigir_segredos(s, redator)),
        outro => outro.clone(),
    }
}

/// Redige segredos em todos os textos de um objeto JSON, recursivamente.
pub fn redigir_objeto(obj: &Map<String, Value>, redator: Option<&Redator>) -> Map<String, Value> {
    let mut saida = Map::new();
    for (k, v) in obj {
        let novo = match v {
            Value::String(s) => Value::String(redigir_segredos(s, redator)),
            Value::Array(itens) => Value::Array(
                itens
                    .iter()
                    .map(|item| redigir_valor_simples(item, redator))
                    .collect(),
            ),
            Value::Object(o) => Value::Object(redigir_objeto(o, redator)),
            outro => outro.clone(),
        };
        saida.insert(k.clone(), novo);
    }
    saida
}

/// Cópia do achado com os segredos redigidos nos campos de texto. O original não muda.
pub fn redigir_achado(
    achado: &Map<String, Value>,
    redator: Option<&Redator>,
) -> Map<String, Value> {
    let mut copia = achado.clone();
    for campo in CAMPOS_TEXTO {
        if let Some(Value::String(s)) = copia.get(campo) {
            let novo = redigir_segredos(s, redator);
            copia.insert(campo.to_string(), Value::String(novo));
        }
    }
    if let Some(Value::Object(fm)) = copia.get("frontmatter") {
        let novo = redigir_objeto(fm, redator);
        copia.insert("frontmatter".to_string(), Value::Object(novo));
    }
    if let Some(Value::Array(trechos)) = copia.get("trechos") {
        let novo: Vec<Value> = trechos
            .iter()
            .map(|t| match t {
                Value::Object(o) => Value::Object(redigir_achado(o, redator)),
                outro => outro.clone(),
            })
            .collect();
        copia.insert("trechos".to_string(), Value::Array(novo));
    }
    copia
}

#[cfg(test)]
mod testes {
    use std::sync::Arc;

    use super::*;
    use serde_json::json;

    fn falso() -> String {
        format!("sk-ant-{}", "A".repeat(30))
    }

    fn gh() -> String {
        format!("ghp_{}", "B".repeat(30))
    }

    #[test]
    fn bloqueia_caminhos_sensiveis_e_pasta_de_config_personalizada() {
        for c in [
            "C:\\Users\\x\\.claude\\.credentials.json",
            "/home/x/.env",
            "proj/.env.local",
            "chaves/servidor.PEM",
            "C:/Users/x/.ssh/id_rsa",
            "C:/Users/x/.aws/credentials",
            ".obsidian/plugins/ai-x/data.json",
            "C:/Cofre/.obsidian/plugins/ai-x/data.json",
        ] {
            assert!(eh_caminho_bloqueado(c, ".obsidian"), "{c}");
        }
        assert!(eh_caminho_bloqueado("cfg/plugins/p/data.json", "cfg"));
        assert!(!eh_caminho_bloqueado("data.json", ".obsidian"));
        assert!(!eh_caminho_bloqueado("docs/credenciais.md", ".obsidian"));
    }

    #[test]
    fn achado_redigido_sem_alterar_o_original() {
        let original = json!({
            "caminho": "/notas/ok.txt",
            "nome": "ok.txt",
            "trecho": format!("alvo {}", falso()),
            "conteudo": format!("linha {}", falso()),
            "frontmatter": {"k": format!("v {}", gh()), "l": [format!("x {}", gh()), 1]},
            "trechos": [{"trecho": format!("t {}", falso())}]
        });
        let mapa = original.as_object().unwrap().clone();
        let copia = redigir_achado(&mapa, None);
        assert_eq!(copia["trecho"], format!("alvo {MARCA_REDIGIDO}"));
        assert_eq!(copia["conteudo"], format!("linha {MARCA_REDIGIDO}"));
        assert_eq!(copia["frontmatter"]["k"], format!("v {MARCA_REDIGIDO}"));
        assert_eq!(copia["frontmatter"]["l"][0], format!("x {MARCA_REDIGIDO}"));
        assert_eq!(copia["trechos"][0]["trecho"], format!("t {MARCA_REDIGIDO}"));
        assert_eq!(mapa["trecho"], format!("alvo {}", falso()));
        assert_eq!(mapa["conteudo"], format!("linha {}", falso()));
    }

    #[test]
    fn redigir_segredos_aplica_redator_injetado_e_preserva_placeholder() {
        let redator: Redator =
            Arc::new(|texto: &str| texto.replace("segredo-externo-m3-teste", "***"));

        let entrada = format!(
            "local {} externo segredo-externo-m3-teste placeholder {{{{secret:TOKEN}}}}",
            falso()
        );
        let saida = redigir_segredos(&entrada, Some(&redator));
        assert_eq!(
            saida,
            "local [REDIGIDO] externo *** placeholder {{secret:TOKEN}}"
        );
    }
}
