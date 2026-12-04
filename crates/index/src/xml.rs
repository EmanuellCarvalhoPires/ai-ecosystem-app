//! Utilitários de XML (porte de xml-utils.ts): leitura de texto XML com expressões regulares,
//! sem parser de DOM.

use std::cell::RefCell;
use std::collections::HashMap;
use std::sync::OnceLock;

use regex::{Captures, Regex};

fn regex_entidades() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    RE.get_or_init(|| {
        Regex::new(r"&(#x[0-9a-fA-F]+|#[0-9]+|amp|lt|gt|quot|apos);").expect("regex de entidades")
    })
}

/// Decodifica &amp; &lt; &gt; &quot; &apos; e referências numéricas (&#NN; e &#xHH;) numa passada só.
/// Referência acima de U+10FFFF fica como está. Referência a um surrogate (que o JavaScript
/// devolveria como unidade solta) vira U+FFFD, porque uma String de Rust não guarda surrogates.
pub fn decodificar_xml(s: &str) -> String {
    regex_entidades()
        .replace_all(s, |c: &Captures| {
            let todo = &c[0];
            let corpo = &c[1];
            if let Some(resto) = corpo.strip_prefix('#') {
                let (digitos, base) = match resto.strip_prefix('x') {
                    Some(hex) => (hex, 16),
                    None => (resto, 10),
                };
                // Número grande demais para u32 também passa de 0x10FFFF: mantém o texto original.
                return match u32::from_str_radix(digitos, base) {
                    Ok(codigo) if codigo <= 0x10ffff => {
                        char::from_u32(codigo).unwrap_or('\u{fffd}').to_string()
                    }
                    _ => todo.to_string(),
                };
            }
            match corpo {
                "amp" => "&",
                "lt" => "<",
                "gt" => ">",
                "quot" => "\"",
                _ => "'",
            }
            .to_string()
        })
        .into_owned()
}

thread_local! {
    // Cache das regexes de atributo por nome: o leitor de xlsx chama `atributo` a cada célula.
    static REGEX_ATRIBUTOS: RefCell<HashMap<String, Regex>> = RefCell::new(HashMap::new());
}

/// Valor do atributo `nome` dentro do texto de uma tag, por exemplo
/// `atributo("<sheet r:id=\"rId1\"/>", "r:id")`. Aceita prefixo de namespace.
/// O valor volta cru (sem decodificar).
pub fn atributo(tag: &str, nome: &str) -> Option<String> {
    REGEX_ATRIBUTOS.with(|cache| {
        let mut cache = cache.borrow_mut();
        if !cache.contains_key(nome) {
            let padrao = format!(
                r#"(?:^|\s){}\s*=\s*(?:"([^"]*)"|'([^']*)')"#,
                regex::escape(nome)
            );
            let re = Regex::new(&padrao).ok()?;
            cache.insert(nome.to_string(), re);
        }
        let re = cache.get(nome)?;
        let c = re.captures(tag)?;
        c.get(1)
            .or_else(|| c.get(2))
            .map(|m| m.as_str().to_string())
    })
}

#[cfg(test)]
mod testes {
    use super::*;

    #[test]
    fn decodifica_entidades_nomeadas_e_numericas_em_uma_passada() {
        assert_eq!(decodificar_xml("&#233;&#x41;&lt;&apos;&quot;"), "éA<'\"");
        assert_eq!(decodificar_xml("&amp;lt;"), "&lt;");
    }

    #[test]
    fn referencia_invalida_fica_como_esta() {
        assert_eq!(decodificar_xml("&#1114112;"), "&#1114112;");
        assert_eq!(decodificar_xml("&#99999999999999;"), "&#99999999999999;");
        assert_eq!(
            decodificar_xml("&desconhecida; &amp"),
            "&desconhecida; &amp"
        );
    }

    #[test]
    fn le_o_atributo_com_e_sem_prefixo_de_namespace() {
        let tag = r#"<Relationship r:id="rId9" Id="x"/>"#;
        assert_eq!(atributo(tag, "r:id").as_deref(), Some("rId9"));
        assert_eq!(atributo(tag, "Id").as_deref(), Some("x"));
        assert_eq!(atributo(tag, "Target"), None);
    }

    #[test]
    fn atributo_aceita_aspas_simples_e_nome_com_metacaractere() {
        assert_eq!(atributo("<a x.y='1'/>", "x.y").as_deref(), Some("1"));
        assert_eq!(atributo("<a xzy='1'/>", "x.y"), None);
        // O nome precisa começar a tag ou vir depois de espaço.
        assert_eq!(atributo(r#"<a bId="1"/>"#, "Id"), None);
    }
}
