//! Leitor de .docx (porte de docx-reader.ts): um zip cujo word/document.xml é lido com
//! expressões regulares.

use std::io::{Cursor, Read};
use std::sync::OnceLock;

use regex::Regex;
use serde::{Deserialize, Serialize};

use crate::xml::{atributo, decodificar_xml};

/// Um parágrafo do documento. `indice` é de base 1 e conta os parágrafos vazios também.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Paragrafo {
    pub indice: usize,
    pub texto: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub estilo: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub nivel: Option<u32>,
}

/// Mensagem de erro para um arquivo que não é um docx válido.
const DOCX_INVALIDO: &str = "DOCX inválido";

// Parágrafos vazios autofechados (<w:p/>, <w:p w14:paraId="1"/>) vêm primeiro para não serem
// engolidos pelo parágrafo seguinte.
fn regex_paragrafo() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    RE.get_or_init(|| {
        Regex::new(r"(?s)<w:p(?:\s[^>]*?)?/>|<w:p(?:\s[^>]*)?>.*?</w:p>")
            .expect("regex de paragrafo")
    })
}

fn regex_parte_texto() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    RE.get_or_init(|| {
        Regex::new(r"(?s)<w:t(?:\s[^>]*)?>(.*?)</w:t>|<w:tab(?:\s[^>]*)?/>|<w:br(?:\s[^>]*)?/>")
            .expect("regex de texto")
    })
}

fn regex_estilo_nivel() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    RE.get_or_init(|| {
        Regex::new(r"(?i)^(?:Heading|Ttulo|Título)\s*([0-9])$").expect("regex de nivel")
    })
}

fn regex_pstyle() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    RE.get_or_init(|| Regex::new(r"<w:pStyle\b[^>]*>").expect("regex de pStyle"))
}

/// Texto de um parágrafo: os <w:t> em ordem, <w:tab/> como tabulação e <w:br/> como quebra de linha.
fn texto_do_paragrafo(xml: &str) -> String {
    let mut texto = String::new();
    for c in regex_parte_texto().captures_iter(xml) {
        if let Some(corpo) = c.get(1) {
            texto.push_str(&decodificar_xml(corpo.as_str()));
        } else if c[0].starts_with("<w:tab") {
            texto.push('\t');
        } else {
            texto.push('\n');
        }
    }
    texto
}

/// Lê um arquivo do zip como texto UTF-8 (bytes inválidos viram U+FFFD, como o JSZip).
fn ler_texto_do_zip(bytes: &[u8], nome: &str) -> Option<String> {
    let mut zip = zip::ZipArchive::new(Cursor::new(bytes)).ok()?;
    let mut arquivo = zip.by_name(nome).ok()?;
    let mut dados = Vec::new();
    arquivo.read_to_end(&mut dados).ok()?;
    Some(String::from_utf8_lossy(&dados).into_owned())
}

/// Lê os parágrafos de um .docx, na ordem do documento.
/// Erro "DOCX inválido" para um arquivo que não é um docx válido.
pub fn analisar_docx(bytes: &[u8]) -> Result<Vec<Paragrafo>, String> {
    let xml =
        ler_texto_do_zip(bytes, "word/document.xml").ok_or_else(|| DOCX_INVALIDO.to_string())?;

    let mut paragrafos = Vec::new();
    for (posicao, m) in regex_paragrafo().find_iter(&xml).enumerate() {
        let indice = posicao + 1;
        let corpo = m.as_str();
        let texto = texto_do_paragrafo(corpo);
        if texto.is_empty() {
            continue;
        }

        let estilo = regex_pstyle()
            .find(corpo)
            .and_then(|p| atributo(p.as_str(), "w:val"));
        let nivel = estilo
            .as_deref()
            .and_then(|e| regex_estilo_nivel().captures(e))
            .and_then(|c| c[1].parse::<u32>().ok());
        paragrafos.push(Paragrafo {
            indice,
            texto,
            estilo,
            nivel,
        });
    }
    Ok(paragrafos)
}

#[cfg(test)]
mod testes {
    use super::*;
    use std::io::Write;
    use zip::write::SimpleFileOptions;

    const DOCUMENTO: &str = r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<w:document xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main">
<w:body>
<w:p><w:pPr><w:pStyle w:val="Heading1"/></w:pPr><w:r><w:t>Introdução</w:t></w:r></w:p>
<w:p><w:r><w:t>Texto normal</w:t></w:r></w:p>
<w:p><w:pPr><w:pStyle w:val="Heading2"/></w:pPr><w:r><w:t>Detalhes</w:t></w:r></w:p>
<w:p><w:pPr></w:pPr></w:p>
</w:body>
</w:document>"#;

    /// Gera um .docx mínimo na memória, só com word/document.xml.
    fn criar_docx(xml: &str) -> Vec<u8> {
        let mut buf = Cursor::new(Vec::new());
        {
            let mut zip = zip::ZipWriter::new(&mut buf);
            zip.start_file("word/document.xml", SimpleFileOptions::default())
                .unwrap();
            zip.write_all(xml.as_bytes()).unwrap();
            zip.finish().unwrap();
        }
        buf.into_inner()
    }

    #[test]
    fn descarta_o_paragrafo_vazio_e_devolve_estilo_e_nivel_dos_titulos() {
        let paragrafos = analisar_docx(&criar_docx(DOCUMENTO)).unwrap();
        assert_eq!(paragrafos.len(), 3);
        assert_eq!(paragrafos[0].texto, "Introdução");
        assert_eq!(paragrafos[0].nivel, Some(1));
        assert_eq!(paragrafos[0].estilo.as_deref(), Some("Heading1"));
    }

    #[test]
    fn mantem_o_indice_contando_os_paragrafos_vazios() {
        let paragrafos = analisar_docx(&criar_docx(DOCUMENTO)).unwrap();
        let detalhes = paragrafos.iter().find(|p| p.texto == "Detalhes").unwrap();
        assert_eq!(detalhes.indice, 3);
        assert_eq!(detalhes.nivel, Some(2));
    }

    #[test]
    fn decodifica_entidades_xml_no_texto() {
        let xml = r#"<w:document xmlns:w="x"><w:body><w:p><w:r><w:t>A &amp; B</w:t></w:r></w:p></w:body></w:document>"#;
        let paragrafos = analisar_docx(&criar_docx(xml)).unwrap();
        assert_eq!(paragrafos[0].texto, "A & B");
    }

    #[test]
    fn conta_o_paragrafo_vazio_autofechado_no_indice() {
        for vazio in [r#"<w:p w14:paraId="1"/>"#, "<w:p/>"] {
            let xml = format!(
                r#"<w:document xmlns:w="x"><w:body><w:p><w:r><w:t>A</w:t></w:r></w:p>{vazio}<w:p><w:r><w:t>C</w:t></w:r></w:p><w:p><w:r><w:t>D</w:t></w:r></w:p></w:body></w:document>"#
            );
            let paragrafos = analisar_docx(&criar_docx(&xml)).unwrap();
            let lido: Vec<(&str, usize)> = paragrafos
                .iter()
                .map(|p| (p.texto.as_str(), p.indice))
                .collect();
            assert_eq!(lido, vec![("A", 1), ("C", 3), ("D", 4)], "vazio = {vazio}");
        }
    }

    #[test]
    fn rejeita_bytes_que_nao_sao_um_docx() {
        assert_eq!(
            analisar_docx(&[1, 2, 3, 4, 5]).unwrap_err(),
            "DOCX inválido"
        );
    }

    #[test]
    fn zip_sem_document_xml_e_invalido() {
        let mut buf = Cursor::new(Vec::new());
        {
            let mut zip = zip::ZipWriter::new(&mut buf);
            zip.start_file("outro.xml", SimpleFileOptions::default())
                .unwrap();
            zip.write_all(b"<x/>").unwrap();
            zip.finish().unwrap();
        }
        assert_eq!(
            analisar_docx(&buf.into_inner()).unwrap_err(),
            "DOCX inválido"
        );
    }

    #[test]
    fn tabulacao_e_quebra_viram_caracteres() {
        let xml = r#"<w:document xmlns:w="x"><w:body><w:p><w:r><w:t>a</w:t><w:tab/><w:t xml:space="preserve">b </w:t><w:br/><w:t>c</w:t></w:r></w:p></w:body></w:document>"#;
        let paragrafos = analisar_docx(&criar_docx(xml)).unwrap();
        assert_eq!(paragrafos[0].texto, "a\tb \nc");
    }
}
