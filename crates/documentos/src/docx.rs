//! Saída em DOCX (Word): pacote OPC mínimo, escrito direto com `zip`, sem modelo externo.

use std::io::{Cursor, Write};

use zip::write::SimpleFileOptions;
use zip::{CompressionMethod, ZipWriter};

use crate::erros::ErroDocumento;
use crate::modelo::{Bloco, Documento, Inline};

const TIPOS: &str = r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<Types xmlns="http://schemas.openxmlformats.org/package/2006/content-types"><Default Extension="rels" ContentType="application/vnd.openxmlformats-package.relationships+xml"/><Default Extension="xml" ContentType="application/xml"/><Override PartName="/word/document.xml" ContentType="application/vnd.openxmlformats-officedocument.wordprocessingml.document.main+xml"/><Override PartName="/word/styles.xml" ContentType="application/vnd.openxmlformats-officedocument.wordprocessingml.styles+xml"/><Override PartName="/docProps/core.xml" ContentType="application/vnd.openxmlformats-package.core-properties+xml"/></Types>"#;

const RELS_RAIZ: &str = r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships"><Relationship Id="rId1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/officeDocument" Target="word/document.xml"/><Relationship Id="rId2" Type="http://schemas.openxmlformats.org/package/2006/relationships/metadata/core-properties" Target="docProps/core.xml"/></Relationships>"#;

fn estilos() -> String {
    let mut s = String::from(
        r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<w:styles xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main"><w:docDefaults><w:rPrDefault><w:rPr><w:rFonts w:ascii="Calibri" w:hAnsi="Calibri" w:eastAsia="Calibri" w:cs="Calibri"/><w:sz w:val="22"/><w:szCs w:val="22"/><w:lang w:val="pt-BR"/></w:rPr></w:rPrDefault><w:pPrDefault><w:pPr><w:spacing w:after="120" w:line="276" w:lineRule="auto"/></w:pPr></w:pPrDefault></w:docDefaults><w:style w:type="paragraph" w:default="1" w:styleId="Normal"><w:name w:val="Normal"/><w:qFormat/></w:style>"#,
    );
    let tamanhos = [40, 32, 28, 26, 24, 22];
    for (i, tam) in tamanhos.iter().enumerate() {
        let n = i + 1;
        s.push_str(&format!(
            r#"<w:style w:type="paragraph" w:styleId="Heading{n}"><w:name w:val="heading {n}"/><w:basedOn w:val="Normal"/><w:next w:val="Normal"/><w:qFormat/><w:pPr><w:keepNext/><w:spacing w:before="280" w:after="100"/><w:outlineLvl w:val="{}"/></w:pPr><w:rPr><w:b/><w:sz w:val="{tam}"/><w:szCs w:val="{tam}"/></w:rPr></w:style>"#,
            i
        ));
    }
    s.push_str(
        r#"<w:style w:type="character" w:styleId="Hyperlink"><w:name w:val="Hyperlink"/><w:rPr><w:color w:val="9A4A1F"/><w:u w:val="single"/></w:rPr></w:style><w:style w:type="table" w:styleId="TableGrid"><w:name w:val="Table Grid"/><w:tblPr><w:tblBorders><w:top w:val="single" w:sz="4" w:space="0" w:color="C9C2B4"/><w:left w:val="single" w:sz="4" w:space="0" w:color="C9C2B4"/><w:bottom w:val="single" w:sz="4" w:space="0" w:color="C9C2B4"/><w:right w:val="single" w:sz="4" w:space="0" w:color="C9C2B4"/><w:insideH w:val="single" w:sz="4" w:space="0" w:color="C9C2B4"/><w:insideV w:val="single" w:sz="4" w:space="0" w:color="C9C2B4"/></w:tblBorders><w:tblCellMar><w:left w:w="100" w:type="dxa"/><w:right w:w="100" w:type="dxa"/></w:tblCellMar></w:tblPr></w:style></w:styles>"#,
    );
    s
}

/// Escapa texto para XML e descarta os caracteres de controle que o XML 1.0 não aceita.
fn xml(texto: &str) -> String {
    let mut saida = String::with_capacity(texto.len());
    for c in texto.chars() {
        match c {
            '&' => saida.push_str("&amp;"),
            '<' => saida.push_str("&lt;"),
            '>' => saida.push_str("&gt;"),
            '"' => saida.push_str("&quot;"),
            '\'' => saida.push_str("&apos;"),
            '\t' | '\n' | '\r' => saida.push(c),
            c if (c as u32) < 0x20 => {}
            c if matches!(c as u32, 0xFFFE | 0xFFFF) => {}
            c => saida.push(c),
        }
    }
    saida
}

#[derive(Clone, Copy, Default)]
struct Estilo {
    negrito: bool,
    italico: bool,
    riscado: bool,
    codigo: bool,
    link: bool,
}

struct Gerador {
    corpo: String,
    ligacoes: Vec<String>,
}

fn url_segura(url: &str) -> bool {
    let u = url.trim().to_ascii_lowercase();
    u.starts_with("http://") || u.starts_with("https://") || u.starts_with("mailto:")
}

impl Gerador {
    fn propriedades(estilo: Estilo, extra_negrito: bool) -> String {
        let mut p = String::new();
        if estilo.link {
            p.push_str(r#"<w:rStyle w:val="Hyperlink"/>"#);
        }
        if estilo.codigo {
            p.push_str(r#"<w:rFonts w:ascii="Consolas" w:hAnsi="Consolas" w:cs="Consolas"/>"#);
        }
        if estilo.negrito || extra_negrito {
            p.push_str("<w:b/>");
        }
        if estilo.italico {
            p.push_str("<w:i/>");
        }
        if estilo.riscado {
            p.push_str("<w:strike/>");
        }
        if estilo.codigo {
            p.push_str(r#"<w:shd w:val="clear" w:color="auto" w:fill="F2F0EA"/>"#);
        }
        if p.is_empty() {
            String::new()
        } else {
            format!("<w:rPr>{p}</w:rPr>")
        }
    }

    fn texto(&self, s: &str, estilo: Estilo, negrito_extra: bool, saida: &mut String) {
        let props = Self::propriedades(estilo, negrito_extra);
        for (i, parte) in s.split('\n').enumerate() {
            if i > 0 {
                saida.push_str("<w:r><w:br/></w:r>");
            }
            if parte.is_empty() {
                continue;
            }
            saida.push_str(&format!(
                "<w:r>{props}<w:t xml:space=\"preserve\">{}</w:t></w:r>",
                xml(parte)
            ));
        }
    }

    fn inlines(
        &mut self,
        trechos: &[Inline],
        estilo: Estilo,
        negrito_extra: bool,
        saida: &mut String,
    ) {
        for t in trechos {
            match t {
                Inline::Texto(s) => self.texto(s, estilo, negrito_extra, saida),
                Inline::Codigo(s) => self.texto(
                    s,
                    Estilo {
                        codigo: true,
                        ..estilo
                    },
                    negrito_extra,
                    saida,
                ),
                Inline::Negrito(i) => self.inlines(
                    i,
                    Estilo {
                        negrito: true,
                        ..estilo
                    },
                    negrito_extra,
                    saida,
                ),
                Inline::Italico(i) => self.inlines(
                    i,
                    Estilo {
                        italico: true,
                        ..estilo
                    },
                    negrito_extra,
                    saida,
                ),
                Inline::Riscado(i) => self.inlines(
                    i,
                    Estilo {
                        riscado: true,
                        ..estilo
                    },
                    negrito_extra,
                    saida,
                ),
                Inline::Quebra => saida.push_str("<w:r><w:br/></w:r>"),
                Inline::Link { texto, url } => {
                    if url_segura(url) {
                        self.ligacoes.push(url.trim().to_string());
                        let id = format!("rIdL{}", self.ligacoes.len());
                        saida.push_str(&format!("<w:hyperlink r:id=\"{id}\">"));
                        self.inlines(
                            texto,
                            Estilo {
                                link: true,
                                ..estilo
                            },
                            negrito_extra,
                            saida,
                        );
                        saida.push_str("</w:hyperlink>");
                    } else {
                        self.inlines(texto, estilo, negrito_extra, saida);
                    }
                }
            }
        }
    }

    fn paragrafo(&mut self, ppr: &str, conteudo: &str) {
        let ppr = if ppr.is_empty() {
            String::new()
        } else {
            format!("<w:pPr>{ppr}</w:pPr>")
        };
        self.corpo.push_str(&format!("<w:p>{ppr}{conteudo}</w:p>"));
    }

    fn blocos(&mut self, lista: &[Bloco], nivel: usize, citacao: bool) {
        let recuo_citacao = if citacao {
            r#"<w:pBdr><w:left w:val="single" w:sz="18" w:space="8" w:color="C9C2B4"/></w:pBdr>"#
        } else {
            ""
        };
        for b in lista {
            match b {
                Bloco::Paragrafo(t) => {
                    let mut c = String::new();
                    self.inlines(t, Estilo::default(), false, &mut c);
                    let ind = if nivel > 0 || citacao {
                        format!("<w:ind w:left=\"{}\"/>", 360 * nivel + if citacao { 360 } else { 0 })
                    } else {
                        String::new()
                    };
                    self.paragrafo(&format!("{recuo_citacao}{ind}"), &c);
                }
                Bloco::Titulo { nivel: n, texto } => {
                    let n = (*n).clamp(1, 6);
                    let mut c = String::new();
                    self.inlines(texto, Estilo::default(), false, &mut c);
                    self.paragrafo(&format!("<w:pStyle w:val=\"Heading{n}\"/>"), &c);
                }
                Bloco::Lista {
                    ordenada,
                    inicio,
                    itens,
                } => {
                    for (i, item) in itens.iter().enumerate() {
                        let marcador = if *ordenada {
                            format!("{}.", inicio + i as u64)
                        } else {
                            "\u{2022}".to_string()
                        };
                        self.item_de_lista(&marcador, item, nivel);
                    }
                }
                Bloco::Citacao(internos) => self.blocos(internos, nivel, true),
                Bloco::Codigo(codigo) => {
                    for linha in codigo.split('\n') {
                        let mut c = String::new();
                        self.texto(
                            linha,
                            Estilo {
                                codigo: true,
                                ..Estilo::default()
                            },
                            false,
                            &mut c,
                        );
                        self.paragrafo(
                            r#"<w:spacing w:after="0" w:line="240" w:lineRule="auto"/><w:ind w:left="240"/>"#,
                            &c,
                        );
                    }
                    self.paragrafo(r#"<w:spacing w:after="0"/>"#, "");
                }
                Bloco::Regua => self.paragrafo(
                    r#"<w:pBdr><w:bottom w:val="single" w:sz="6" w:space="1" w:color="C9C2B4"/></w:pBdr>"#,
                    "",
                ),
                Bloco::Tabela { cabecalho, linhas } => self.tabela(cabecalho, linhas),
            }
        }
    }

    fn item_de_lista(&mut self, marcador: &str, item: &[Bloco], nivel: usize) {
        let esquerda = 360 * (nivel + 1);
        for (i, b) in item.iter().enumerate() {
            match b {
                Bloco::Paragrafo(t) => {
                    let mut c = String::new();
                    if i == 0 {
                        c.push_str(&format!(
                            "<w:r><w:t xml:space=\"preserve\">{}</w:t></w:r><w:r><w:tab/></w:r>",
                            xml(marcador)
                        ));
                    }
                    self.inlines(t, Estilo::default(), false, &mut c);
                    let ind = if i == 0 {
                        format!("<w:ind w:left=\"{esquerda}\" w:hanging=\"360\"/>")
                    } else {
                        format!("<w:ind w:left=\"{esquerda}\"/>")
                    };
                    self.paragrafo(&format!("<w:spacing w:after=\"40\"/>{ind}"), &c);
                }
                outro => self.blocos(std::slice::from_ref(outro), nivel + 1, false),
            }
        }
        if item.is_empty() {
            self.paragrafo(
                &format!("<w:ind w:left=\"{esquerda}\" w:hanging=\"360\"/>"),
                "",
            );
        }
    }

    fn tabela(&mut self, cabecalho: &[Vec<Inline>], linhas: &[Vec<Vec<Inline>>]) {
        let colunas = cabecalho
            .len()
            .max(linhas.iter().map(Vec::len).max().unwrap_or(0))
            .max(1);
        let largura = 9000 / colunas;
        let mut t = String::from(
            "<w:tbl><w:tblPr><w:tblStyle w:val=\"TableGrid\"/><w:tblW w:w=\"0\" w:type=\"auto\"/></w:tblPr><w:tblGrid>",
        );
        for _ in 0..colunas {
            t.push_str(&format!("<w:gridCol w:w=\"{largura}\"/>"));
        }
        t.push_str("</w:tblGrid>");
        let linha_xml = |this: &mut Self, celulas: &[Vec<Inline>], cabecalho: bool| {
            let mut l = String::from("<w:tr>");
            for i in 0..colunas {
                let mut conteudo = String::new();
                if let Some(c) = celulas.get(i) {
                    this.inlines(c, Estilo::default(), cabecalho, &mut conteudo);
                }
                let sombra = if cabecalho {
                    r#"<w:shd w:val="clear" w:color="auto" w:fill="F2F0EA"/>"#
                } else {
                    ""
                };
                l.push_str(&format!(
                    "<w:tc><w:tcPr><w:tcW w:w=\"{largura}\" w:type=\"dxa\"/>{sombra}</w:tcPr><w:p><w:pPr><w:spacing w:after=\"40\"/></w:pPr>{conteudo}</w:p></w:tc>"
                ));
            }
            l.push_str("</w:tr>");
            l
        };
        if !cabecalho.is_empty() {
            let l = linha_xml(self, cabecalho, true);
            t.push_str(&l);
        }
        for linha in linhas {
            let l = linha_xml(self, linha, false);
            t.push_str(&l);
        }
        t.push_str("</w:tbl>");
        self.corpo.push_str(&t);
        self.paragrafo("", "");
    }
}

fn relacionamentos(ligacoes: &[String]) -> String {
    let mut s = String::from(
        r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships"><Relationship Id="rIdE" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/styles" Target="styles.xml"/>"#,
    );
    for (i, url) in ligacoes.iter().enumerate() {
        s.push_str(&format!(
            "<Relationship Id=\"rIdL{}\" Type=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships/hyperlink\" Target=\"{}\" TargetMode=\"External\"/>",
            i + 1,
            xml(url)
        ));
    }
    s.push_str("</Relationships>");
    s
}

/// Gera os bytes do arquivo `.docx`.
pub fn gerar(doc: &Documento) -> Result<Vec<u8>, ErroDocumento> {
    let mut g = Gerador {
        corpo: String::new(),
        ligacoes: Vec::new(),
    };
    g.blocos(&doc.blocos, 0, false);
    let documento = format!(
        "<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\n<w:document xmlns:w=\"http://schemas.openxmlformats.org/wordprocessingml/2006/main\" xmlns:r=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships\"><w:body>{}<w:sectPr><w:pgSz w:w=\"11906\" w:h=\"16838\"/><w:pgMar w:top=\"1134\" w:right=\"1134\" w:bottom=\"1134\" w:left=\"1134\" w:header=\"709\" w:footer=\"709\" w:gutter=\"0\"/></w:sectPr></w:body></w:document>",
        g.corpo
    );
    let propriedades = format!(
        "<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\n<cp:coreProperties xmlns:cp=\"http://schemas.openxmlformats.org/package/2006/metadata/core-properties\" xmlns:dc=\"http://purl.org/dc/elements/1.1/\"><dc:title>{}</dc:title></cp:coreProperties>",
        xml(&doc.titulo)
    );

    let mut zip = ZipWriter::new(Cursor::new(Vec::new()));
    let opcoes = SimpleFileOptions::default().compression_method(CompressionMethod::Deflated);
    let partes: [(&str, String); 6] = [
        ("[Content_Types].xml", TIPOS.to_string()),
        ("_rels/.rels", RELS_RAIZ.to_string()),
        ("docProps/core.xml", propriedades),
        ("word/document.xml", documento),
        ("word/styles.xml", estilos()),
        ("word/_rels/document.xml.rels", relacionamentos(&g.ligacoes)),
    ];
    for (nome, conteudo) in partes {
        zip.start_file(nome, opcoes)
            .map_err(|e| ErroDocumento::Gravacao(e.to_string()))?;
        zip.write_all(conteudo.as_bytes())
            .map_err(|e| ErroDocumento::Gravacao(e.to_string()))?;
    }
    let cursor = zip
        .finish()
        .map_err(|e| ErroDocumento::Gravacao(e.to_string()))?;
    Ok(cursor.into_inner())
}

#[cfg(test)]
mod testes {
    use std::io::Read;

    use super::*;
    use crate::modelo::analisar_markdown;

    fn ler_parte(bytes: &[u8], nome: &str) -> String {
        let mut zip = zip::ZipArchive::new(Cursor::new(bytes)).expect("zip válido");
        let mut parte = zip.by_name(nome).expect("parte existe");
        let mut s = String::new();
        parte.read_to_string(&mut s).expect("utf-8");
        s
    }

    #[test]
    fn gera_pacote_com_texto_escapado() {
        let doc = analisar_markdown(
            "# Título & cia\n\nTexto **forte** <tag> com [site](https://exemplo.com).\n\n- um\n- dois\n\n| A | B |\n|---|---|\n| 1 | 2 |\n",
        );
        let bytes = gerar(&doc).expect("docx");
        assert_eq!(&bytes[..2], b"PK");
        let corpo = ler_parte(&bytes, "word/document.xml");
        assert!(corpo.contains("Título &amp; cia"));
        assert!(corpo.contains("&lt;tag&gt;"));
        assert!(corpo.contains("<w:b/>"));
        assert!(corpo.contains("w:hyperlink"));
        assert!(corpo.contains("<w:tbl>"));
        let rels = ler_parte(&bytes, "word/_rels/document.xml.rels");
        assert!(rels.contains("https://exemplo.com"));
        assert!(!corpo.contains("{{"));
    }
}
