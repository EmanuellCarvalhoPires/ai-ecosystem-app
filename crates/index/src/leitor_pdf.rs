//! Leitor de .pdf (substitui o pdf-reader.ts, que usava o pdf.js do Obsidian): a extração
//! de texto usa o lopdf. O texto de cada página pode diferir levemente do pdf.js (ordem de
//! leitura, espaços e quebras entre itens), mas a regra de limpeza é a mesma do plugin.

use std::panic::{catch_unwind, AssertUnwindSafe};
use std::sync::OnceLock;

use lopdf::Document;
use regex::Regex;

use crate::texto::aparar_js;

fn regex_espacos() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    RE.get_or_init(|| Regex::new(r"[ \t]+").expect("regex de espacos"))
}

/// Troca sequências de espaço e tab por um espaço e corta as pontas.
fn limpar_pagina(texto: &str) -> String {
    aparar_js(&regex_espacos().replace_all(texto, " ")).to_string()
}

/// Texto de cada página; o índice 0 é a página 1.
/// Erro numa página dá página vazia; erro no documento dá `Err`.
pub fn extrair_paginas_pdf(bytes: &[u8]) -> Result<Vec<String>, String> {
    // O lopdf pode entrar em pânico com PDFs malformados: isso também vira erro do documento.
    let resultado = catch_unwind(AssertUnwindSafe(|| {
        let doc = Document::load_mem(bytes).map_err(|e| format!("PDF inválido: {e}"))?;
        let mut paginas = Vec::new();
        for numero in doc.get_pages().keys() {
            let texto = catch_unwind(AssertUnwindSafe(|| doc.extract_text(&[*numero])))
                .ok()
                .and_then(|r| r.ok())
                .unwrap_or_default();
            paginas.push(limpar_pagina(&texto));
        }
        Ok::<Vec<String>, String>(paginas)
    }));
    match resultado {
        Ok(r) => r,
        Err(_) => Err("PDF inválido".to_string()),
    }
}

#[cfg(test)]
mod testes {
    use super::*;
    use lopdf::content::{Content, Operation};
    use lopdf::{dictionary, Object, Stream};

    /// Gera um PDF simples com uma página por texto recebido.
    fn criar_pdf(textos: &[&str]) -> Vec<u8> {
        let mut doc = Document::with_version("1.5");
        let pages_id = doc.new_object_id();
        let font_id = doc.add_object(dictionary! {
            "Type" => "Font",
            "Subtype" => "Type1",
            "BaseFont" => "Courier",
            "Encoding" => "WinAnsiEncoding",
        });
        let resources_id = doc.add_object(dictionary! {
            "Font" => dictionary! { "F1" => font_id },
        });
        let mut kids: Vec<Object> = Vec::new();
        for texto in textos {
            let content = Content {
                operations: vec![
                    Operation::new("BT", vec![]),
                    Operation::new("Tf", vec!["F1".into(), 24.into()]),
                    Operation::new("Td", vec![50.into(), 700.into()]),
                    Operation::new("Tj", vec![Object::string_literal(*texto)]),
                    Operation::new("ET", vec![]),
                ],
            };
            let content_id = doc.add_object(Stream::new(dictionary! {}, content.encode().unwrap()));
            let page_id = doc.add_object(dictionary! {
                "Type" => "Page",
                "Parent" => pages_id,
                "Contents" => content_id,
            });
            kids.push(page_id.into());
        }
        let contagem = kids.len() as i64;
        let pages = dictionary! {
            "Type" => "Pages",
            "Kids" => kids,
            "Count" => contagem,
            "Resources" => resources_id,
            "MediaBox" => vec![0.into(), 0.into(), 595.into(), 842.into()],
        };
        doc.objects.insert(pages_id, Object::Dictionary(pages));
        let catalog_id = doc.add_object(dictionary! {
            "Type" => "Catalog",
            "Pages" => pages_id,
        });
        doc.trailer.set("Root", catalog_id);
        let mut bytes = Vec::new();
        doc.save_to(&mut bytes).unwrap();
        bytes
    }

    #[test]
    fn le_o_texto_de_um_pdf_de_duas_paginas() {
        let pdf = criar_pdf(&["primeira   pagina", "segunda"]);
        let paginas = extrair_paginas_pdf(&pdf).unwrap();
        assert_eq!(paginas.len(), 2);
        assert_eq!(paginas[0], "primeira pagina");
        assert_eq!(paginas[1], "segunda");
    }

    #[test]
    fn bytes_invalidos_dao_erro() {
        assert!(extrair_paginas_pdf(&[1, 2, 3, 4, 5]).is_err());
        assert!(extrair_paginas_pdf(b"").is_err());
        assert!(extrair_paginas_pdf(b"%PDF-falso").is_err());
    }

    #[test]
    fn limpeza_troca_sequencias_de_espaco_e_tab_e_apara() {
        assert_eq!(limpar_pagina("  a \t\t b\nc  "), "a b\nc");
    }
}
