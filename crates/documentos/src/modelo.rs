//! Modelo intermediário de um documento: o Markdown da nota vira blocos e trechos de texto, e cada
//! formato de saída (HTML, TXT, DOCX e PDF) é gerado a partir dele. Não guarda nada além do texto.

use std::iter::Peekable;

use pulldown_cmark::{CodeBlockKind, Event, Options, Parser, Tag, TagEnd};
use regex::Regex;

/// Trecho de texto dentro de um bloco.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Inline {
    Texto(String),
    Negrito(Vec<Inline>),
    Italico(Vec<Inline>),
    Riscado(Vec<Inline>),
    Codigo(String),
    Link { texto: Vec<Inline>, url: String },
    Quebra,
}

/// Bloco do documento.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Bloco {
    Paragrafo(Vec<Inline>),
    Titulo {
        nivel: u8,
        texto: Vec<Inline>,
    },
    Lista {
        ordenada: bool,
        inicio: u64,
        itens: Vec<Vec<Bloco>>,
    },
    Citacao(Vec<Bloco>),
    Codigo(String),
    Regua,
    Tabela {
        cabecalho: Vec<Vec<Inline>>,
        linhas: Vec<Vec<Vec<Inline>>>,
    },
}

/// Documento pronto para ser escrito em qualquer formato.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Documento {
    pub titulo: String,
    pub blocos: Vec<Bloco>,
}

/// Remove o bloco de propriedades (frontmatter YAML) do começo da nota.
pub fn sem_frontmatter(texto: &str) -> &str {
    let sem_bom = texto.strip_prefix('\u{feff}').unwrap_or(texto);
    let Some(resto) = sem_bom
        .strip_prefix("---\r\n")
        .or_else(|| sem_bom.strip_prefix("---\n"))
    else {
        return sem_bom;
    };
    let mut posicao = 0usize;
    for linha in resto.split_inclusive('\n') {
        if linha.trim_end_matches(['\r', '\n']).trim_end() == "---" {
            return resto[posicao + linha.len()..].trim_start_matches(['\r', '\n']);
        }
        posicao += linha.len();
    }
    sem_bom
}

/// Troca os links internos do Obsidian pelo texto visível e tira os embutidos (`![[...]]`).
pub fn limpar_wikilinks(texto: &str) -> String {
    let Ok(embutido) = Regex::new(r"!\[\[[^\]\n]*\]\]") else {
        return texto.to_string();
    };
    let Ok(link) = Regex::new(r"\[\[([^\]\n|]*)(?:\|([^\]\n]*))?\]\]") else {
        return texto.to_string();
    };
    let sem_embutidos = embutido.replace_all(texto, "");
    link.replace_all(&sem_embutidos, |c: &regex::Captures| {
        let alvo = c.get(1).map_or("", |m| m.as_str());
        let apelido = c.get(2).map_or("", |m| m.as_str());
        let escolhido = if apelido.is_empty() { alvo } else { apelido };
        escolhido
            .split('#')
            .next()
            .filter(|_| apelido.is_empty())
            .unwrap_or(escolhido)
            .to_string()
    })
    .into_owned()
}

/// Lê o Markdown e monta o documento. O frontmatter e os links internos são tratados antes.
pub fn analisar_markdown(texto: &str) -> Documento {
    let limpo = limpar_wikilinks(sem_frontmatter(texto));
    let opcoes = Options::ENABLE_TABLES | Options::ENABLE_STRIKETHROUGH | Options::ENABLE_TASKLISTS;
    let mut eventos = Parser::new_ext(&limpo, opcoes).peekable();
    let blocos = blocos_ate(&mut eventos, None);
    let titulo = blocos
        .iter()
        .find_map(|b| match b {
            Bloco::Titulo { texto, .. } => Some(texto_simples(texto)),
            _ => None,
        })
        .unwrap_or_default();
    Documento { titulo, blocos }
}

type Eventos<'a> = Peekable<Parser<'a>>;

fn inicia_bloco(tag: &Tag) -> bool {
    !matches!(
        tag,
        Tag::Emphasis
            | Tag::Strong
            | Tag::Strikethrough
            | Tag::Link { .. }
            | Tag::Image { .. }
            | Tag::Superscript
            | Tag::Subscript
    )
}

fn blocos_ate(eventos: &mut Eventos, fim: Option<TagEnd>) -> Vec<Bloco> {
    let mut blocos = Vec::new();
    while let Some(evento) = eventos.peek() {
        match evento {
            Event::End(tag) => {
                if fim.as_ref() == Some(tag) {
                    eventos.next();
                }
                return blocos;
            }
            Event::Start(tag) if inicia_bloco(tag) => {
                let Some(Event::Start(tag)) = eventos.next() else {
                    return blocos;
                };
                bloco_de(tag, eventos, &mut blocos);
            }
            Event::Rule => {
                eventos.next();
                blocos.push(Bloco::Regua);
            }
            Event::Text(_)
            | Event::Code(_)
            | Event::Html(_)
            | Event::InlineHtml(_)
            | Event::SoftBreak
            | Event::HardBreak
            | Event::Start(_)
            | Event::TaskListMarker(_)
            | Event::FootnoteReference(_)
            | Event::InlineMath(_)
            | Event::DisplayMath(_) => {
                // Texto solto dentro de um item de lista compacta: vira parágrafo.
                let trechos = inlines(eventos);
                if trechos.is_empty() {
                    eventos.next();
                } else {
                    blocos.push(Bloco::Paragrafo(trechos));
                }
            }
        }
    }
    blocos
}

fn bloco_de(tag: Tag, eventos: &mut Eventos, blocos: &mut Vec<Bloco>) {
    match tag {
        Tag::Paragraph => {
            let trechos = inlines(eventos);
            consumir_fim(eventos);
            blocos.push(Bloco::Paragrafo(trechos));
        }
        Tag::Heading { level, .. } => {
            let trechos = inlines(eventos);
            consumir_fim(eventos);
            blocos.push(Bloco::Titulo {
                nivel: level as u8,
                texto: trechos,
            });
        }
        Tag::BlockQuote(_) => {
            let internos = blocos_ate(eventos, Some(TagEnd::BlockQuote(None)));
            blocos.push(Bloco::Citacao(internos));
        }
        Tag::CodeBlock(tipo) => {
            let _ = matches!(tipo, CodeBlockKind::Fenced(_));
            let mut codigo = String::new();
            for evento in eventos.by_ref() {
                match evento {
                    Event::Text(t) => codigo.push_str(&t),
                    Event::End(TagEnd::CodeBlock) => break,
                    _ => {}
                }
            }
            blocos.push(Bloco::Codigo(codigo.trim_end_matches('\n').to_string()));
        }
        Tag::List(inicio) => {
            let mut itens = Vec::new();
            while let Some(evento) = eventos.peek() {
                match evento {
                    Event::Start(Tag::Item) => {
                        eventos.next();
                        itens.push(blocos_ate(eventos, Some(TagEnd::Item)));
                    }
                    Event::End(TagEnd::List(_)) => {
                        eventos.next();
                        break;
                    }
                    _ => {
                        eventos.next();
                    }
                }
            }
            blocos.push(Bloco::Lista {
                ordenada: inicio.is_some(),
                inicio: inicio.unwrap_or(1),
                itens,
            });
        }
        Tag::Table(_) => blocos.push(tabela(eventos)),
        Tag::HtmlBlock => {
            let mut bruto = String::new();
            for evento in eventos.by_ref() {
                match evento {
                    Event::Html(t) | Event::Text(t) => bruto.push_str(&t),
                    Event::End(TagEnd::HtmlBlock) => break,
                    _ => {}
                }
            }
            let texto = bruto.trim();
            if !texto.is_empty() {
                blocos.push(Bloco::Paragrafo(vec![Inline::Texto(texto.to_string())]));
            }
        }
        _ => {
            // Notas de rodapé, listas de definição e outros: lê o conteúdo como blocos comuns.
            let internos = blocos_ate(eventos, None);
            blocos.extend(internos);
        }
    }
}

fn consumir_fim(eventos: &mut Eventos) {
    if matches!(eventos.peek(), Some(Event::End(_))) {
        eventos.next();
    }
}

fn tabela(eventos: &mut Eventos) -> Bloco {
    let mut cabecalho: Vec<Vec<Inline>> = Vec::new();
    let mut linhas: Vec<Vec<Vec<Inline>>> = Vec::new();
    let mut em_cabecalho = false;
    let mut linha_atual: Vec<Vec<Inline>> = Vec::new();
    while let Some(evento) = eventos.next() {
        match evento {
            Event::Start(Tag::TableHead) => em_cabecalho = true,
            Event::End(TagEnd::TableHead) => {
                em_cabecalho = false;
                cabecalho = std::mem::take(&mut linha_atual);
            }
            Event::Start(Tag::TableRow) => linha_atual = Vec::new(),
            Event::End(TagEnd::TableRow) => {
                if !em_cabecalho {
                    linhas.push(std::mem::take(&mut linha_atual));
                }
            }
            Event::Start(Tag::TableCell) => {
                let celula = inlines(eventos);
                linha_atual.push(celula);
            }
            Event::End(TagEnd::Table) => break,
            _ => {}
        }
    }
    Bloco::Tabela { cabecalho, linhas }
}

fn inlines(eventos: &mut Eventos) -> Vec<Inline> {
    let mut saida = Vec::new();
    while let Some(evento) = eventos.peek() {
        match evento {
            Event::End(_) => return saida,
            Event::Start(tag) if inicia_bloco(tag) => return saida,
            _ => {}
        }
        let Some(evento) = eventos.next() else {
            return saida;
        };
        match evento {
            Event::Text(t) => saida.push(Inline::Texto(t.to_string())),
            Event::Code(c) => saida.push(Inline::Codigo(c.to_string())),
            Event::InlineMath(m) | Event::DisplayMath(m) => {
                saida.push(Inline::Codigo(m.to_string()))
            }
            Event::SoftBreak => saida.push(Inline::Texto(" ".to_string())),
            Event::HardBreak => saida.push(Inline::Quebra),
            Event::Html(h) | Event::InlineHtml(h) => {
                let t = h.trim().to_ascii_lowercase();
                if t.starts_with("<br") {
                    saida.push(Inline::Quebra);
                } else if !t.is_empty() {
                    // HTML solto é mantido como texto (escapado na saída): nada do conteúdo some.
                    saida.push(Inline::Texto(h.to_string()));
                }
            }
            Event::TaskListMarker(feita) => {
                saida.push(Inline::Texto(
                    if feita { "[x] " } else { "[ ] " }.to_string(),
                ));
            }
            Event::FootnoteReference(r) => saida.push(Inline::Texto(format!("[^{r}]"))),
            Event::Start(Tag::Emphasis) => {
                let internos = inlines(eventos);
                consumir_fim(eventos);
                saida.push(Inline::Italico(internos));
            }
            Event::Start(Tag::Strong) => {
                let internos = inlines(eventos);
                consumir_fim(eventos);
                saida.push(Inline::Negrito(internos));
            }
            Event::Start(Tag::Strikethrough) => {
                let internos = inlines(eventos);
                consumir_fim(eventos);
                saida.push(Inline::Riscado(internos));
            }
            Event::Start(Tag::Link { dest_url, .. }) => {
                let internos = inlines(eventos);
                consumir_fim(eventos);
                saida.push(Inline::Link {
                    texto: internos,
                    url: dest_url.to_string(),
                });
            }
            Event::Start(Tag::Image { .. }) => {
                let internos = inlines(eventos);
                consumir_fim(eventos);
                saida.extend(internos);
            }
            Event::Start(_) => {
                let internos = inlines(eventos);
                consumir_fim(eventos);
                saida.extend(internos);
            }
            _ => {}
        }
    }
    saida
}

/// Texto puro de uma sequência de trechos (sem formatação).
pub fn texto_simples(trechos: &[Inline]) -> String {
    let mut saida = String::new();
    for t in trechos {
        match t {
            Inline::Texto(s) | Inline::Codigo(s) => saida.push_str(s),
            Inline::Negrito(i) | Inline::Italico(i) | Inline::Riscado(i) => {
                saida.push_str(&texto_simples(i));
            }
            Inline::Link { texto, .. } => saida.push_str(&texto_simples(texto)),
            Inline::Quebra => saida.push('\n'),
        }
    }
    saida
}

#[cfg(test)]
mod testes {
    use super::*;

    #[test]
    fn frontmatter_e_removido() {
        let nota = "---\nagrupamento: Cliente_A\n---\n# Título\n\nTexto.";
        assert_eq!(sem_frontmatter(nota), "# Título\n\nTexto.");
        assert_eq!(sem_frontmatter("sem propriedades"), "sem propriedades");
        assert_eq!(sem_frontmatter("---\nsem fim"), "---\nsem fim");
    }

    #[test]
    fn wikilinks_viram_texto() {
        assert_eq!(
            limpar_wikilinks("ver [[Nota A]] e [[B|apelido]]"),
            "ver Nota A e apelido"
        );
        assert_eq!(limpar_wikilinks("![[imagem.png]] fim"), " fim");
        assert_eq!(limpar_wikilinks("[[Nota#Seção]]"), "Nota");
    }

    #[test]
    fn analisa_titulo_lista_e_tabela() {
        let md = "# Proposta\n\nTexto com **negrito** e `codigo`.\n\n- um\n- dois\n\n1. a\n2. b\n\n| A | B |\n|---|---|\n| 1 | 2 |\n\n```\nlinha\n```\n\n---\n\n> citação\n";
        let doc = analisar_markdown(md);
        assert_eq!(doc.titulo, "Proposta");
        assert!(matches!(doc.blocos[0], Bloco::Titulo { nivel: 1, .. }));
        assert!(matches!(doc.blocos[1], Bloco::Paragrafo(_)));
        match &doc.blocos[2] {
            Bloco::Lista {
                ordenada, itens, ..
            } => {
                assert!(!ordenada);
                assert_eq!(itens.len(), 2);
            }
            outro => panic!("lista esperada, veio {outro:?}"),
        }
        assert!(matches!(doc.blocos[3], Bloco::Lista { ordenada: true, .. }));
        match &doc.blocos[4] {
            Bloco::Tabela { cabecalho, linhas } => {
                assert_eq!(cabecalho.len(), 2);
                assert_eq!(linhas.len(), 1);
            }
            outro => panic!("tabela esperada, veio {outro:?}"),
        }
        assert_eq!(doc.blocos[5], Bloco::Codigo("linha".into()));
        assert_eq!(doc.blocos[6], Bloco::Regua);
        assert!(matches!(doc.blocos[7], Bloco::Citacao(_)));
    }
}
