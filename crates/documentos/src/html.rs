//! Saída em HTML: um arquivo único, com o estilo embutido e nenhum recurso externo.

use crate::modelo::{Bloco, Documento, Inline};

/// Escapa `& < > " '` para uso em HTML.
pub fn escapar(texto: &str) -> String {
    let mut saida = String::with_capacity(texto.len());
    for c in texto.chars() {
        match c {
            '&' => saida.push_str("&amp;"),
            '<' => saida.push_str("&lt;"),
            '>' => saida.push_str("&gt;"),
            '"' => saida.push_str("&quot;"),
            '\'' => saida.push_str("&#39;"),
            outro => saida.push(outro),
        }
    }
    saida
}

const ESTILO: &str = "body{font-family:'Segoe UI',Arial,sans-serif;line-height:1.55;max-width:820px;margin:2rem auto;padding:0 1rem;color:#1f2328}\
h1,h2,h3,h4,h5,h6{line-height:1.25;margin:1.4em 0 .5em}\
code{font-family:Consolas,'Courier New',monospace;background:#f2f0ea;padding:.1em .3em;border-radius:3px}\
pre{background:#f2f0ea;padding:.8rem 1rem;border-radius:4px;overflow:auto}pre code{background:none;padding:0}\
blockquote{margin:1em 0;padding:.1em 1em;border-left:3px solid #c9c2b4;color:#57534e}\
table{border-collapse:collapse;margin:1em 0}th,td{border:1px solid #c9c2b4;padding:.35em .7em;text-align:left}th{background:#f2f0ea}\
hr{border:0;border-top:1px solid #c9c2b4;margin:1.5em 0}a{color:#9a4a1f}";

/// Só aceita endereços com esquema conhecido; qualquer outro (inclusive `javascript:`) vira texto.
fn url_segura(url: &str) -> bool {
    let u = url.trim().to_ascii_lowercase();
    u.starts_with("http://")
        || u.starts_with("https://")
        || u.starts_with("mailto:")
        || u.starts_with('#')
        || !u.contains(':')
}

fn inlines(trechos: &[Inline], saida: &mut String) {
    for t in trechos {
        match t {
            Inline::Texto(s) => saida.push_str(&escapar(s)),
            Inline::Negrito(i) => envolver("strong", i, saida),
            Inline::Italico(i) => envolver("em", i, saida),
            Inline::Riscado(i) => envolver("del", i, saida),
            Inline::Codigo(s) => {
                saida.push_str("<code>");
                saida.push_str(&escapar(s));
                saida.push_str("</code>");
            }
            Inline::Link { texto, url } => {
                if url_segura(url) {
                    saida.push_str("<a href=\"");
                    saida.push_str(&escapar(url.trim()));
                    saida.push_str("\">");
                    inlines(texto, saida);
                    saida.push_str("</a>");
                } else {
                    inlines(texto, saida);
                }
            }
            Inline::Quebra => saida.push_str("<br>"),
        }
    }
}

fn envolver(tag: &str, trechos: &[Inline], saida: &mut String) {
    saida.push('<');
    saida.push_str(tag);
    saida.push('>');
    inlines(trechos, saida);
    saida.push_str("</");
    saida.push_str(tag);
    saida.push('>');
}

fn blocos(lista: &[Bloco], saida: &mut String) {
    for b in lista {
        match b {
            Bloco::Paragrafo(t) => {
                saida.push_str("<p>");
                inlines(t, saida);
                saida.push_str("</p>\n");
            }
            Bloco::Titulo { nivel, texto } => {
                let n = (*nivel).clamp(1, 6);
                saida.push_str(&format!("<h{n}>"));
                inlines(texto, saida);
                saida.push_str(&format!("</h{n}>\n"));
            }
            Bloco::Lista {
                ordenada,
                inicio,
                itens,
            } => {
                if *ordenada {
                    if *inicio == 1 {
                        saida.push_str("<ol>\n");
                    } else {
                        saida.push_str(&format!("<ol start=\"{inicio}\">\n"));
                    }
                } else {
                    saida.push_str("<ul>\n");
                }
                for item in itens {
                    saida.push_str("<li>");
                    blocos_de_item(item, saida);
                    saida.push_str("</li>\n");
                }
                saida.push_str(if *ordenada { "</ol>\n" } else { "</ul>\n" });
            }
            Bloco::Citacao(internos) => {
                saida.push_str("<blockquote>\n");
                blocos(internos, saida);
                saida.push_str("</blockquote>\n");
            }
            Bloco::Codigo(c) => {
                saida.push_str("<pre><code>");
                saida.push_str(&escapar(c));
                saida.push_str("</code></pre>\n");
            }
            Bloco::Regua => saida.push_str("<hr>\n"),
            Bloco::Tabela { cabecalho, linhas } => {
                saida.push_str("<table>\n<thead><tr>");
                for c in cabecalho {
                    saida.push_str("<th>");
                    inlines(c, saida);
                    saida.push_str("</th>");
                }
                saida.push_str("</tr></thead>\n<tbody>\n");
                for linha in linhas {
                    saida.push_str("<tr>");
                    for c in linha {
                        saida.push_str("<td>");
                        inlines(c, saida);
                        saida.push_str("</td>");
                    }
                    saida.push_str("</tr>\n");
                }
                saida.push_str("</tbody>\n</table>\n");
            }
        }
    }
}

/// Item de lista: um único parágrafo sai sem a tag `<p>`.
fn blocos_de_item(item: &[Bloco], saida: &mut String) {
    for (i, b) in item.iter().enumerate() {
        match b {
            Bloco::Paragrafo(t) if item.len() == 1 || i == 0 => {
                inlines(t, saida);
                if item.len() > 1 {
                    saida.push('\n');
                }
            }
            outro => blocos(std::slice::from_ref(outro), saida),
        }
    }
}

/// Gera o documento HTML completo.
pub fn gerar(doc: &Documento) -> String {
    let titulo = if doc.titulo.is_empty() {
        "Documento"
    } else {
        doc.titulo.as_str()
    };
    let mut corpo = String::new();
    blocos(&doc.blocos, &mut corpo);
    format!(
        "<!DOCTYPE html>\n<html lang=\"pt-BR\">\n<head>\n<meta charset=\"utf-8\">\n<meta name=\"viewport\" content=\"width=device-width, initial-scale=1\">\n<title>{}</title>\n<style>{ESTILO}</style>\n</head>\n<body>\n{corpo}</body>\n</html>\n",
        escapar(titulo)
    )
}

#[cfg(test)]
mod testes {
    use super::*;
    use crate::modelo::analisar_markdown;

    #[test]
    fn escapa_e_gera_estrutura() {
        let doc = analisar_markdown("# A & B\n\nTexto <b> **forte**.\n\n- um\n- dois\n");
        let html = gerar(&doc);
        assert!(html.contains("<h1>A &amp; B</h1>"));
        assert!(html.contains("Texto &lt;b&gt;"));
        assert!(html.contains("<strong>forte</strong>"));
        assert!(html.contains("<li>um</li>"));
        assert!(html.contains("<title>A &amp; B</title>"));
    }

    #[test]
    fn link_perigoso_vira_texto() {
        let doc = analisar_markdown("[clique](javascript:alert(1)) e [ok](https://exemplo.com)");
        let html = gerar(&doc);
        assert!(!html.contains("javascript:"));
        assert!(html.contains("href=\"https://exemplo.com\""));
    }
}
