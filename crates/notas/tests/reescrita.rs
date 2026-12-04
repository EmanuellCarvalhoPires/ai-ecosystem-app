//! Testes da reescrita de links quando arquivos mudam de nome ou de pasta.

use std::collections::BTreeMap;

use ai_ecosystem_index::links::ResolvedorLinks;
use ai_ecosystem_notas::reescrita::{reescrever_links, ContextoReescrita, TextoReescrito};

/// Reescreve `texto` (da nota `origem`) para a mudança `mapa`, num cofre com `arquivos`.
fn reescrever(
    arquivos: &[&str],
    mapa: &[(&str, &str)],
    origem: &str,
    texto: &str,
) -> Option<TextoReescrito> {
    let mapa: BTreeMap<String, String> = mapa
        .iter()
        .map(|(de, para)| (de.to_string(), para.to_string()))
        .collect();
    let antes = ResolvedorLinks::novo(arquivos.iter().map(|c| c.to_string()));
    let depois = ResolvedorLinks::novo(
        arquivos
            .iter()
            .map(|c| mapa.get(*c).cloned().unwrap_or_else(|| c.to_string())),
    );
    let origem_depois = mapa
        .get(origem)
        .cloned()
        .unwrap_or_else(|| origem.to_string());
    let ctx = ContextoReescrita {
        antes: &antes,
        depois: &depois,
        mapa: &mapa,
    };
    reescrever_links(texto, origem, &origem_depois, &ctx)
}

#[test]
fn wikilink_simples_troca_o_nome() {
    let r = reescrever(
        &["A.md", "B.md"],
        &[("B.md", "C.md")],
        "A.md",
        "veja [[B]] aqui\n",
    )
    .unwrap();
    assert_eq!(r.texto, "veja [[C]] aqui\n");
    assert_eq!(r.links, 1);
}

#[test]
fn wikilink_com_apelido_secao_e_bloco_mantem_o_resto() {
    let r = reescrever(
        &["A.md", "B.md"],
        &[("B.md", "C.md")],
        "A.md",
        "[[ B#Seção|o apelido ]] e [[B#^bloco]] e [[B|só apelido]]",
    )
    .unwrap();
    assert_eq!(
        r.texto,
        "[[ C#Seção|o apelido ]] e [[C#^bloco]] e [[C|só apelido]]"
    );
    assert_eq!(r.links, 3);
}

#[test]
fn embed_troca_o_alvo() {
    let r = reescrever(
        &["A.md", "img.png"],
        &[("img.png", "foto.png")],
        "A.md",
        "antes ![[img.png|300]] depois",
    )
    .unwrap();
    assert_eq!(r.texto, "antes ![[foto.png|300]] depois");
    assert_eq!(r.links, 1);
}

#[test]
fn wikilink_com_caminho_vira_caminho_novo() {
    let r = reescrever(
        &["A.md", "P/B.md"],
        &[("P/B.md", "Q/C.md")],
        "A.md",
        "[[P/B]] e [[P/B#Topo]]",
    )
    .unwrap();
    assert_eq!(r.texto, "[[Q/C]] e [[Q/C#Topo]]");
    assert_eq!(r.links, 2);
}

#[test]
fn wikilink_com_extensao_mantem_a_extensao() {
    let r = reescrever(
        &["A.md", "B.md"],
        &[("B.md", "C.md")],
        "A.md",
        "[[B.md]] e [[B]]",
    )
    .unwrap();
    assert_eq!(r.texto, "[[C.md]] e [[C]]");
}

#[test]
fn nome_ambiguo_usa_o_caminho_mais_curto() {
    // Depois da mudança há dois "Nota.md"; o mais curto (Y/Nota.md) ganharia pelo nome, então o
    // link precisa do menor sufixo que ainda chega no arquivo movido.
    let r = reescrever(
        &["A.md", "Y/Nota.md", "Z/Sub/B.md"],
        &[("Z/Sub/B.md", "Z/Sub/Nota.md")],
        "A.md",
        "[[B]]",
    )
    .unwrap();
    assert_eq!(r.texto, "[[Sub/Nota]]");
}

#[test]
fn link_markdown_troca_o_caminho_codificado() {
    let texto = "[texto](P/B%20X.md#Seção \"título\")\n[t](<P/B X.md>)\n[sem](P/B%20X)\n";
    let r = reescrever(
        &["A.md", "P/B X.md"],
        &[("P/B X.md", "P/C Y.md")],
        "A.md",
        texto,
    )
    .unwrap();
    assert_eq!(
        r.texto,
        "[texto](P/C%20Y.md#Seção \"título\")\n[t](<P/C Y.md>)\n[sem](P/C%20Y)\n"
    );
    assert_eq!(r.links, 3);
}

#[test]
fn frontmatter_up_e_atualizado() {
    let texto = "---\nup: \"[[B]]\"\nrelacionados:\n  - \"[[B|apelido]]\"\n---\ncorpo [[B]]\n";
    let r = reescrever(&["A.md", "B.md"], &[("B.md", "C.md")], "A.md", texto).unwrap();
    assert_eq!(
        r.texto,
        "---\nup: \"[[C]]\"\nrelacionados:\n  - \"[[C|apelido]]\"\n---\ncorpo [[C]]\n"
    );
    assert_eq!(r.links, 3);
}

#[test]
fn dois_links_iguais_na_mesma_linha_mudam_os_dois() {
    let r = reescrever(
        &["A.md", "B.md"],
        &[("B.md", "C.md")],
        "A.md",
        "[[B]] e [[B]] e ![[B]]",
    )
    .unwrap();
    assert_eq!(r.texto, "[[C]] e [[C]] e ![[C]]");
    assert_eq!(r.links, 3);
}

#[test]
fn link_para_outra_nota_nao_muda() {
    let r = reescrever(
        &["A.md", "B.md", "D.md"],
        &[("B.md", "C.md")],
        "A.md",
        "[[D]] e [[B]] e [x](D.md)",
    )
    .unwrap();
    assert_eq!(r.texto, "[[D]] e [[C]] e [x](D.md)");
    assert_eq!(r.links, 1);
}

#[test]
fn bom_e_crlf_sao_preservados_byte_a_byte() {
    let texto =
        "\u{feff}---\r\nup: \"[[B]]\"\r\n---\r\nlinha [[B]] fim  \r\n\r\n  outra\ttab \r\nfinal";
    let r = reescrever(&["A.md", "B.md"], &[("B.md", "C.md")], "A.md", texto).unwrap();
    let esperado =
        "\u{feff}---\r\nup: \"[[C]]\"\r\n---\r\nlinha [[C]] fim  \r\n\r\n  outra\ttab \r\nfinal";
    assert_eq!(r.texto.as_bytes(), esperado.as_bytes());
    assert_eq!(r.links, 2);
}

#[test]
fn sem_link_afetado_devolve_none() {
    let arquivos = ["A.md", "B.md", "D.md"];
    let mapa = [("B.md", "C.md")];
    assert_eq!(reescrever(&arquivos, &mapa, "A.md", "[[D]] texto"), None);
    assert_eq!(reescrever(&arquivos, &mapa, "A.md", "sem links"), None);
    assert_eq!(
        reescrever(&arquivos, &mapa, "A.md", "`[[B]]` em código"),
        None
    );
}

#[test]
fn separador_escapado_de_tabela_e_mantido() {
    let texto = "| a | b |\n| - | - |\n| [[B\\|apelido]] | [[B#Seção\\|x]] |\n";
    let r = reescrever(&["A.md", "B.md"], &[("B.md", "C.md")], "A.md", texto).unwrap();
    assert_eq!(
        r.texto,
        "| a | b |\n| - | - |\n| [[C\\|apelido]] | [[C#Seção\\|x]] |\n"
    );
    assert_eq!(r.links, 2);
}
