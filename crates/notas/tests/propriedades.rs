//! Testes do módulo de propriedades: leitura tipada e edição que só mexe nas linhas da chave editada.

use ai_ecosystem_notas::erros::ErroNota;
use ai_ecosystem_notas::propriedades::{
    aplicar_edicao, ler_propriedades, Edicao, Propriedade, ValorPropriedade,
};
use serde_json::json;

fn definir(chave: &str, valor: ValorPropriedade) -> Edicao {
    Edicao::Definir {
        chave: chave.to_string(),
        valor,
    }
}

fn remover(chave: &str) -> Edicao {
    Edicao::Remover {
        chave: chave.to_string(),
    }
}

fn renomear(de: &str, para: &str) -> Edicao {
    Edicao::Renomear {
        de: de.to_string(),
        para: para.to_string(),
    }
}

fn texto(s: &str) -> ValorPropriedade {
    ValorPropriedade::Texto(s.to_string())
}

fn lista(itens: &[&str]) -> ValorPropriedade {
    ValorPropriedade::Lista(itens.iter().map(|s| s.to_string()).collect())
}

fn item(chave: &str, valor: ValorPropriedade) -> Propriedade {
    Propriedade {
        chave: chave.to_string(),
        valor,
    }
}

#[test]
fn le_listas_textos_e_links() {
    let nota = "---\ntags:\n  - a\n  - b\nup: \"[[Projeto X]]\"\ntitulo: Olá mundo\nvazia: []\nmista: [1, true, ~, x]\nrelacionados:\n  - \"[[A]]\"\n  - \"[[B]]\"\n---\n# Corpo\n";
    let props = ler_propriedades(nota);
    assert!(props.existe);
    assert!(props.valida);
    assert_eq!(props.erro, None);
    assert_eq!(
        props.itens,
        vec![
            item("tags", lista(&["a", "b"])),
            item("up", texto("[[Projeto X]]")),
            item("titulo", texto("Olá mundo")),
            item("vazia", lista(&[])),
            item("mista", lista(&["1", "true", "", "x"])),
            item("relacionados", lista(&["[[A]]", "[[B]]"])),
        ]
    );
}

#[test]
fn le_data_data_hora_numero_booleano_e_complexo() {
    let nota = "---\ndata: 2026-11-16\nquando: 2026-11-16T10:30\nquando_seg: 2026-11-16 10:30:15\nquase_data: 2026-11-16T10\nn: 3\nf: 1.5\nb: true\nnada:\nobj:\n  a: 1\n  b: [x]\nlista_obj:\n  - a: 1\n1: um\n---\n";
    let props = ler_propriedades(nota);
    assert!(props.valida, "{:?}", props.erro);
    assert_eq!(
        props.itens,
        vec![
            item("data", ValorPropriedade::Data("2026-11-16".to_string())),
            item(
                "quando",
                ValorPropriedade::DataHora("2026-11-16T10:30".to_string())
            ),
            item(
                "quando_seg",
                ValorPropriedade::DataHora("2026-11-16 10:30:15".to_string())
            ),
            item("quase_data", texto("2026-11-16T10")),
            item("n", ValorPropriedade::Numero(3.0)),
            item("f", ValorPropriedade::Numero(1.5)),
            item("b", ValorPropriedade::Booleano(true)),
            item("nada", ValorPropriedade::Nulo),
            item(
                "obj",
                ValorPropriedade::Complexo(json!({"a": 1, "b": ["x"]}))
            ),
            item("lista_obj", ValorPropriedade::Complexo(json!([{"a": 1}]))),
            item("1", texto("um")),
        ]
    );
}

#[test]
fn le_sem_frontmatter() {
    for nota in [
        "",
        "# Título\n\ncorpo\n",
        "---\nsem fechamento\n",
        "texto\n---\na: 1\n---\n",
    ] {
        let props = ler_propriedades(nota);
        assert!(!props.existe, "{nota:?}");
        assert!(props.valida);
        assert_eq!(props.erro, None);
        assert!(props.itens.is_empty());
    }
}

#[test]
fn le_frontmatter_invalido() {
    for nota in [
        "---\na: [1, 2\nb: 3\n---\ncorpo",
        "---\nsó um texto solto\n---\n",
        "---\n- a\n- b\n---\n",
        "---\na: 1\na: 2\n---\n",
    ] {
        let props = ler_propriedades(nota);
        assert!(props.existe, "{nota:?}");
        assert!(!props.valida, "{nota:?}");
        assert!(props.erro.is_some());
        assert!(props.itens.is_empty());
        let erro = aplicar_edicao(nota, &definir("x", texto("y")));
        assert!(
            matches!(erro, Err(ErroNota::FrontmatterInvalido(_))),
            "{nota:?}: {erro:?}"
        );
    }
}

#[test]
fn define_texto_so_muda_a_propria_linha() {
    let nota = "---\nstatus: aberto\nup: \"[[X]]\"   \n# comentário\ntags: [a,  b]\n---\n# Corpo\n\ntexto: com dois pontos\n";
    let saida = aplicar_edicao(nota, &definir("status", texto("feito"))).unwrap();
    assert_eq!(
        saida,
        "---\nstatus: feito\nup: \"[[X]]\"   \n# comentário\ntags: [a,  b]\n---\n# Corpo\n\ntexto: com dois pontos\n"
    );
    let saida = aplicar_edicao(nota, &definir("up", texto("[[Y]]"))).unwrap();
    assert_eq!(
        saida,
        "---\nstatus: aberto\nup: \"[[Y]]\"\n# comentário\ntags: [a,  b]\n---\n# Corpo\n\ntexto: com dois pontos\n"
    );
}

#[test]
fn define_lista_troca_o_bloco_da_chave() {
    let nota = "---\ntitulo: X\ntags:\n  - a\n  - b\n\nup: y\n---\ncorpo";
    let saida = aplicar_edicao(nota, &definir("tags", lista(&["c", "d e"]))).unwrap();
    assert_eq!(
        saida,
        "---\ntitulo: X\ntags:\n  - c\n  - d e\n\nup: y\n---\ncorpo"
    );
    let nota = "---\ntags: [a, b]\nup: y\n---\ncorpo";
    let saida = aplicar_edicao(nota, &definir("tags", lista(&["a"]))).unwrap();
    assert_eq!(saida, "---\ntags:\n  - a\nup: y\n---\ncorpo");
    let saida = aplicar_edicao(nota, &definir("tags", lista(&[]))).unwrap();
    assert_eq!(saida, "---\ntags: []\nup: y\n---\ncorpo");
}

#[test]
fn mantem_comentarios_entre_chaves() {
    let nota = "---\n# topo\na: 1 # na linha\n# entre a e b\nb: 2\n\n# fim\n---\ncorpo\n";
    let saida = aplicar_edicao(nota, &definir("b", ValorPropriedade::Numero(3.0))).unwrap();
    assert_eq!(
        saida,
        "---\n# topo\na: 1 # na linha\n# entre a e b\nb: 3\n\n# fim\n---\ncorpo\n"
    );
    let saida = aplicar_edicao(nota, &definir("a", ValorPropriedade::Numero(1.5))).unwrap();
    assert_eq!(
        saida,
        "---\n# topo\na: 1.5\n# entre a e b\nb: 2\n\n# fim\n---\ncorpo\n"
    );
    let saida = aplicar_edicao(nota, &definir("c", texto("novo"))).unwrap();
    assert_eq!(
        saida,
        "---\n# topo\na: 1 # na linha\n# entre a e b\nb: 2\nc: novo\n\n# fim\n---\ncorpo\n"
    );
}

#[test]
fn define_em_texto_sem_frontmatter_cria_o_bloco() {
    let saida = aplicar_edicao("# Título\n\ncorpo\n", &definir("status", texto("feito"))).unwrap();
    assert_eq!(saida, "---\nstatus: feito\n---\n# Título\n\ncorpo\n");
    let saida = aplicar_edicao("", &definir("tags", lista(&["a", "b"]))).unwrap();
    assert_eq!(saida, "---\ntags:\n  - a\n  - b\n---\n");
}

#[test]
fn define_chave_nova_no_fim() {
    let nota = "---\na: 1\nb:\n  - x\n---\ncorpo";
    let saida = aplicar_edicao(
        nota,
        &definir("data", ValorPropriedade::Data("2026-11-16".to_string())),
    )
    .unwrap();
    assert_eq!(saida, "---\na: 1\nb:\n  - x\ndata: 2026-11-16\n---\ncorpo");
    let saida = aplicar_edicao(nota, &definir("feito", ValorPropriedade::Booleano(false))).unwrap();
    assert_eq!(saida, "---\na: 1\nb:\n  - x\nfeito: false\n---\ncorpo");
}

#[test]
fn define_em_frontmatter_vazio() {
    let props = ler_propriedades("---\n---\n");
    assert!(props.existe);
    assert!(props.valida);
    assert!(props.itens.is_empty());
    let saida = aplicar_edicao("---\n---\n", &definir("chave", texto("v"))).unwrap();
    assert_eq!(saida, "---\nchave: v\n---\n");
    let saida = aplicar_edicao("---\n---\ncorpo\n", &definir("chave", texto("v"))).unwrap();
    assert_eq!(saida, "---\nchave: v\n---\ncorpo\n");
    let saida =
        aplicar_edicao("---\n# só comentário\n---\n", &definir("chave", texto("v"))).unwrap();
    assert_eq!(saida, "---\n# só comentário\nchave: v\n---\n");
}

#[test]
fn remove_chave_e_preserva_o_resto() {
    let nota = "---\na: 1\ntags:\n  - x\n  - y\n# comentário\nb: 2\n---\ncorpo\n";
    let saida = aplicar_edicao(nota, &remover("tags")).unwrap();
    assert_eq!(saida, "---\na: 1\n# comentário\nb: 2\n---\ncorpo\n");
    let saida = aplicar_edicao(nota, &remover("b")).unwrap();
    assert_eq!(
        saida,
        "---\na: 1\ntags:\n  - x\n  - y\n# comentário\n---\ncorpo\n"
    );
    let saida = aplicar_edicao("---\na: 1\n---\ncorpo", &remover("a")).unwrap();
    assert_eq!(saida, "---\n---\ncorpo");
}

#[test]
fn remove_chave_inexistente_da_erro() {
    let erro = aplicar_edicao("---\na: 1\n---\n", &remover("b"));
    assert!(
        matches!(erro, Err(ErroNota::ChaveNaoExiste(ref c)) if c == "b"),
        "{erro:?}"
    );
    let erro = aplicar_edicao("só corpo\n", &remover("a"));
    assert!(matches!(erro, Err(ErroNota::ChaveNaoExiste(_))), "{erro:?}");
}

#[test]
fn renomeia_so_o_nome_da_chave() {
    let nota = "---\nstatus:   aberto # comentário\n\"tipo\": nota\ntags:\n  - a\n---\ncorpo";
    let saida = aplicar_edicao(nota, &renomear("status", "estado")).unwrap();
    assert_eq!(
        saida,
        "---\nestado:   aberto # comentário\n\"tipo\": nota\ntags:\n  - a\n---\ncorpo"
    );
    let saida = aplicar_edicao(nota, &renomear("tipo", "categoria")).unwrap();
    assert_eq!(
        saida,
        "---\nstatus:   aberto # comentário\n\"categoria\": nota\ntags:\n  - a\n---\ncorpo"
    );
    let saida = aplicar_edicao(nota, &renomear("tags", "minhas etiquetas")).unwrap();
    assert_eq!(
        saida,
        "---\nstatus:   aberto # comentário\n\"tipo\": nota\nminhas etiquetas:\n  - a\n---\ncorpo"
    );
    let igual = aplicar_edicao(nota, &renomear("status", "status")).unwrap();
    assert_eq!(igual, nota);
    let erro = aplicar_edicao(nota, &renomear("status", "true"));
    assert!(matches!(erro, Err(ErroNota::ChaveInvalida(_))), "{erro:?}");
}

#[test]
fn renomear_para_chave_existente_da_erro() {
    let nota = "---\na: 1\nb: 2\n---\n";
    let erro = aplicar_edicao(nota, &renomear("a", "b"));
    assert!(
        matches!(erro, Err(ErroNota::ChaveJaExiste(ref c)) if c == "b"),
        "{erro:?}"
    );
    let erro = aplicar_edicao(nota, &renomear("c", "d"));
    assert!(
        matches!(erro, Err(ErroNota::ChaveNaoExiste(ref c)) if c == "c"),
        "{erro:?}"
    );
}

#[test]
fn valor_igual_nao_muda_nenhum_byte() {
    let nota = "---\nstatus:    'feito'   # c\nn: 3.0\ntags: [ a,b ]\ndata: \"2026-11-16\"\nobj: {a: 1}\nnada: ~\n---\ncorpo\n";
    let casos = [
        definir("status", texto("feito")),
        definir("n", ValorPropriedade::Numero(3.0)),
        definir("tags", lista(&["a", "b"])),
        definir("data", ValorPropriedade::Data("2026-11-16".to_string())),
        definir("obj", ValorPropriedade::Complexo(json!({"a": 1}))),
        definir("nada", ValorPropriedade::Nulo),
    ];
    for edicao in casos {
        let saida = aplicar_edicao(nota, &edicao).unwrap();
        assert_eq!(saida, nota, "{edicao:?}");
    }
}

#[test]
fn preserva_crlf_nas_linhas_novas() {
    let nota = "---\r\na: 1\r\ntags: [x]\r\n---\r\ncorpo\r\n";
    let saida = aplicar_edicao(nota, &definir("tags", lista(&["a", "b"]))).unwrap();
    assert_eq!(
        saida,
        "---\r\na: 1\r\ntags:\r\n  - a\r\n  - b\r\n---\r\ncorpo\r\n"
    );
    let saida = aplicar_edicao(nota, &definir("novo", texto("v"))).unwrap();
    assert_eq!(
        saida,
        "---\r\na: 1\r\ntags: [x]\r\nnovo: v\r\n---\r\ncorpo\r\n"
    );
    let saida = aplicar_edicao(nota, &remover("a")).unwrap();
    assert_eq!(saida, "---\r\ntags: [x]\r\n---\r\ncorpo\r\n");
}

#[test]
fn aceita_bloco_isolado_sem_corpo() {
    let bloco = "---\na: 1\n---\n";
    assert_eq!(
        ler_propriedades(bloco).itens,
        vec![item("a", ValorPropriedade::Numero(1.0))]
    );
    let saida = aplicar_edicao(bloco, &definir("b", texto("x"))).unwrap();
    assert_eq!(saida, "---\na: 1\nb: x\n---\n");
    let sem_quebra = "---\na: 1\n---";
    let saida = aplicar_edicao(sem_quebra, &definir("a", ValorPropriedade::Numero(2.0))).unwrap();
    assert_eq!(saida, "---\na: 2\n---");
}

#[test]
fn chave_invalida_e_recusada() {
    let nota = "---\na: 1\n---\n";
    let longa = "x".repeat(101);
    for chave in [
        "",
        "a:b",
        "a#b",
        "a\nb",
        " a",
        "a ",
        "-a",
        "[a",
        "{a",
        "&a",
        "*a",
        "!a",
        "|a",
        ">a",
        "%a",
        "@a",
        "`a",
        "\"a",
        "'a",
        longa.as_str(),
    ] {
        let erro = aplicar_edicao(nota, &definir(chave, texto("v")));
        assert!(
            matches!(erro, Err(ErroNota::ChaveInvalida(_))),
            "{chave:?}: {erro:?}"
        );
        let erro = aplicar_edicao(nota, &renomear("a", chave));
        assert!(
            matches!(erro, Err(ErroNota::ChaveInvalida(_))),
            "{chave:?}: {erro:?}"
        );
    }
    let limite = "y".repeat(100);
    let saida = aplicar_edicao(nota, &definir(&limite, texto("v"))).unwrap();
    assert_eq!(saida, format!("---\na: 1\n{limite}: v\n---\n"));
}

#[test]
fn itens_de_lista_na_coluna_zero_pertencem_a_chave() {
    let nota = "---\ntags:\n- a\n- b\nup: x\n---\n";
    let saida = aplicar_edicao(nota, &definir("up", texto("y"))).unwrap();
    assert_eq!(saida, "---\ntags:\n- a\n- b\nup: y\n---\n");
    let saida = aplicar_edicao(nota, &definir("tags", lista(&["c"]))).unwrap();
    assert_eq!(saida, "---\ntags:\n  - c\nup: x\n---\n");
}
