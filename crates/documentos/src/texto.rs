//! Saída em texto puro: o Markdown sem marcação, com listas, tabelas e títulos legíveis.

use crate::modelo::{texto_simples, Bloco, Documento};

fn blocos(lista: &[Bloco], recuo: &str, compacto: bool, saida: &mut String) {
    for (i, b) in lista.iter().enumerate() {
        if i > 0 && !compacto {
            saida.push('\n');
        }
        match b {
            Bloco::Paragrafo(t) => {
                escrever_linhas(&texto_simples(t), recuo, saida);
            }
            Bloco::Titulo { nivel, texto } => {
                let t = texto_simples(texto);
                saida.push_str(recuo);
                saida.push_str(&t);
                saida.push('\n');
                let marca = if *nivel <= 1 { '=' } else { '-' };
                if *nivel <= 2 {
                    saida.push_str(recuo);
                    saida.extend(std::iter::repeat_n(marca, t.chars().count().max(3)));
                    saida.push('\n');
                }
            }
            Bloco::Lista {
                ordenada,
                inicio,
                itens,
            } => {
                for (n, item) in itens.iter().enumerate() {
                    let marcador = if *ordenada {
                        format!("{}. ", inicio + n as u64)
                    } else {
                        "- ".to_string()
                    };
                    let recuo_interno = format!("{recuo}{}", " ".repeat(marcador.chars().count()));
                    let mut interno = String::new();
                    blocos(item, "", true, &mut interno);
                    for (k, linha) in interno.trim_end_matches('\n').lines().enumerate() {
                        saida.push_str(if k == 0 { recuo } else { &recuo_interno });
                        if k == 0 {
                            saida.push_str(&marcador);
                        }
                        saida.push_str(linha);
                        saida.push('\n');
                    }
                }
            }
            Bloco::Citacao(internos) => {
                let mut interno = String::new();
                blocos(internos, "", false, &mut interno);
                for linha in interno.trim_end_matches('\n').lines() {
                    saida.push_str(recuo);
                    saida.push_str("> ");
                    saida.push_str(linha);
                    saida.push('\n');
                }
            }
            Bloco::Codigo(c) => escrever_linhas(c, &format!("{recuo}    "), saida),
            Bloco::Regua => {
                saida.push_str(recuo);
                saida.push_str("----------------------------------------\n");
            }
            Bloco::Tabela { cabecalho, linhas } => {
                let celula = |c: &Vec<crate::modelo::Inline>| texto_simples(c).replace('\n', " ");
                saida.push_str(recuo);
                saida.push_str(&cabecalho.iter().map(celula).collect::<Vec<_>>().join(" | "));
                saida.push('\n');
                for linha in linhas {
                    saida.push_str(recuo);
                    saida.push_str(&linha.iter().map(celula).collect::<Vec<_>>().join(" | "));
                    saida.push('\n');
                }
            }
        }
    }
}

fn escrever_linhas(texto: &str, recuo: &str, saida: &mut String) {
    for linha in texto.lines() {
        saida.push_str(recuo);
        saida.push_str(linha);
        saida.push('\n');
    }
    if texto.is_empty() {
        saida.push('\n');
    }
}

/// Gera o texto puro do documento.
pub fn gerar(doc: &Documento) -> String {
    let mut saida = String::new();
    blocos(&doc.blocos, "", false, &mut saida);
    saida
}

#[cfg(test)]
mod testes {
    use super::*;
    use crate::modelo::analisar_markdown;

    #[test]
    fn remove_marcacao_e_mantem_estrutura() {
        let doc = analisar_markdown(
            "# Título\n\nTexto **forte** e [link](https://a.com).\n\n- um\n- dois\n\n1. a\n2. b\n",
        );
        let txt = gerar(&doc);
        assert!(txt.starts_with("Título\n======"));
        assert!(txt.contains("Texto forte e link."));
        assert!(txt.contains("- um\n- dois"));
        assert!(txt.contains("1. a\n2. b"));
        assert!(!txt.contains("**"));
    }
}
