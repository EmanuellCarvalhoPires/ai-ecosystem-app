//! Testes do avaliador com as consultas reais do cofre, sobre um cofre temporário.

use std::fs;
use std::path::Path;
use std::sync::RwLock;

use ai_ecosystem_consultas::avaliador::avaliar_na_nota;
use ai_ecosystem_consultas::valores::{iguais, valor_do_json, LinkValor, Valor};
use ai_ecosystem_consultas::{
    analisar_expressao, executar_consulta, ItemLista, OpcoesExecucao, ResultadoConsulta, ValorSaida,
};
use ai_ecosystem_index::cofre::{reconciliar, IndiceCofre};
use chrono::{NaiveDate, Timelike};
use serde_json::json;
use tempfile::TempDir;

// ---------- Cofre de teste ----------

fn escrever(pasta: &Path, caminho: &str, texto: &str) {
    let abs = pasta.join(caminho);
    fs::create_dir_all(abs.parent().unwrap()).unwrap();
    fs::write(abs, texto).unwrap();
}

fn montar_cofre() -> (TempDir, IndiceCofre) {
    let pasta = tempfile::Builder::new().prefix("cofre").tempdir().unwrap();
    let notas: [(&str, &str); 19] = [
        ("Projetos/Projetos.md", "# Projetos\n"),
        (
            "Projetos/Alfa/Alfa.md",
            "---\nup: \"[[Projetos]]\"\ntags: [dev/projeto]\nepico: DEVAT-1\nstatus: Ativo\nrepositorio: alfa\nultima_sincronizacao: 2026-11-10\n---\n# Alfa\n",
        ),
        (
            "Projetos/Beta/Beta.md",
            "---\nup: [\"[[Projetos]]\", \"[[Outra]]\"]\ntags: [dev/projeto]\n---\n# Beta\n",
        ),
        ("Projetos/Gama.md", "---\nup: \"[[Outra]]\"\n---\n# Gama\n"),
        ("Outra.md", "# Outra\n"),
        (
            "Projetos/Alfa/Eventos/E1.md",
            "---\nup: \"[[Alfa]]\"\nevento: commit\nbranch: main\ndata: 2026-11-12\n---\n",
        ),
        (
            "Projetos/Alfa/Eventos/E2.md",
            "---\nup: \"[[Alfa]]\"\nevento: pr\nbranch: dev\ndata: 2026-11-14\n---\n",
        ),
        (
            "Branches/feature-x.md",
            "---\ntags: [dev/branch]\nprojeto: \"[[Alfa]]\"\nbranch: feature/x\nticket: DEVAT-2\nstatus: aberta\n---\n",
        ),
        (
            "Branches/feature-y.md",
            "---\ntags: [dev/branch]\nprojeto: \"[[Outra]]\"\n---\n",
        ),
        (
            "Branches/feature-z.md",
            "---\ntags: [dev/branch]\nprojeto: \"[[Projetos/Alfa/Alfa|apelido]]\"\n---\n",
        ),
        (
            "MOC - Maps of Content/MOC - Templates.md",
            "---\ntags: [template]\n---\n",
        ),
        ("Templates/T1.md", "---\ntags: [template]\n---\n"),
        ("Logs/Memoria.md", "# Memória\n"),
        (
            "Logs/L1.md",
            "---\nup: \"[[Memoria]]\"\n\"Status da Sessão\": Ativo\n---\n",
        ),
        ("Docs/ACME.md", "# ACME\n"),
        (
            "Docs/P1.md",
            "---\ntags: [doc/projeto-jira]\nup: \"[[ACME]]\"\nchave: B\n---\n",
        ),
        (
            "Docs/P2.md",
            "---\ntags: [doc/projeto-jira]\nup: \"[[ACME]]\"\nchave: A\n---\n",
        ),
        (
            "Docs/P3.md",
            "---\ntags: [doc/projeto-jira, arquivado]\nup: \"[[ACME]]\"\nchave: C\n---\n",
        ),
        ("Pessoal/Diario.md", "texto #pessoal e #dev/projeto\n"),
    ];
    for (caminho, texto) in notas {
        escrever(pasta.path(), caminho, texto);
    }
    let indice = RwLock::new(IndiceCofre::novo(pasta.path().to_path_buf()));
    reconciliar(&indice, None);
    (pasta, indice.into_inner().unwrap())
}

// ---------- Auxiliares ----------

fn ctime_fixo(caminho: &str) -> Option<i64> {
    match caminho {
        "Projetos/Alfa/Alfa.md" => Some(1000),
        "Projetos/Beta/Beta.md" => Some(2000),
        _ => None,
    }
}

fn rodar(indice: &IndiceCofre, texto: &str, origem: &str) -> ResultadoConsulta {
    let opcoes = OpcoesExecucao {
        ctime_ms: &ctime_fixo,
    };
    executar_consulta(texto, indice, origem, &opcoes)
}

fn itens(resultado: ResultadoConsulta) -> Vec<ItemLista> {
    match resultado {
        ResultadoConsulta::Lista { itens, .. } => itens,
        outro => panic!("esperava LIST, veio {outro:?}"),
    }
}

fn tabela(resultado: ResultadoConsulta) -> (Vec<String>, Vec<Vec<ValorSaida>>) {
    match resultado {
        ResultadoConsulta::Tabela {
            colunas, linhas, ..
        } => (colunas, linhas),
        outro => panic!("esperava TABLE, veio {outro:?}"),
    }
}

/// Caminho de um valor de saída que é link.
fn caminho_do_link(valor: &ValorSaida) -> String {
    match valor {
        ValorSaida::Link {
            caminho: Some(caminho),
            ..
        } => caminho.clone(),
        outro => panic!("esperava link resolvido, veio {outro:?}"),
    }
}

fn caminhos_da_lista(resultado: ResultadoConsulta) -> Vec<String> {
    itens(resultado)
        .iter()
        .map(|item| caminho_do_link(&item.valor))
        .collect()
}

fn primeira_coluna(linhas: &[Vec<ValorSaida>]) -> Vec<String> {
    linhas.iter().map(|l| caminho_do_link(&l[0])).collect()
}

const CONTEM_UP: &str = "contains(flat(list(up)), this.file.link)";

// ---------- Testes ----------

#[test]
fn from_link_vazio_traz_notas_com_up_texto_ou_lista() {
    let (_pasta, indice) = montar_cofre();
    let esperado = vec!["Projetos/Alfa/Alfa.md", "Projetos/Beta/Beta.md"];

    let p1c = format!("LIST\nFROM \"\"\nWHERE {CONTEM_UP}\nSORT file.name ASC");
    assert_eq!(
        caminhos_da_lista(rodar(&indice, &p1c, "Projetos/Projetos.md")),
        esperado
    );

    let p1 = format!("LIST FROM [[]] WHERE {CONTEM_UP}\nSORT file.name ASC");
    assert_eq!(
        caminhos_da_lista(rodar(&indice, &p1, "Projetos/Projetos.md")),
        esperado
    );
}

#[test]
fn from_link_nomeado_usa_backlinks_da_nota_citada() {
    let (_pasta, indice) = montar_cofre();
    let caminhos = caminhos_da_lista(rodar(
        &indice,
        "LIST FROM [[Alfa]]\nSORT file.name ASC",
        "Outra.md",
    ));
    assert_eq!(
        caminhos,
        vec![
            "Projetos/Alfa/Eventos/E1.md",
            "Projetos/Alfa/Eventos/E2.md",
            "Branches/feature-x.md",
            "Branches/feature-z.md",
        ]
    );

    // Link que não resolve: conjunto vazio e aviso.
    match rodar(&indice, "LIST FROM [[Inexistente]]", "Outra.md") {
        ResultadoConsulta::Lista { itens, avisos } => {
            assert!(itens.is_empty());
            assert_eq!(
                avisos,
                vec!["O link [[Inexistente]] não aponta para nenhuma nota.".to_string()]
            );
        }
        outro => panic!("esperava LIST, veio {outro:?}"),
    }
}

#[test]
fn from_tag_inclui_subtags_e_negacao_de_pasta_exclui() {
    let (_pasta, indice) = montar_cofre();
    let p2 = "LIST FROM #template AND -\"MOC - Maps of Content\"\nSORT file.name ASC";
    assert_eq!(
        caminhos_da_lista(rodar(&indice, p2, "Outra.md")),
        vec!["Templates/T1.md"]
    );

    let dev = caminhos_da_lista(rodar(&indice, "LIST FROM #dev", "Outra.md"));
    for caminho in [
        "Projetos/Alfa/Alfa.md",
        "Projetos/Beta/Beta.md",
        "Pessoal/Diario.md",
    ] {
        assert!(
            dev.contains(&caminho.to_string()),
            "faltou {caminho}: {dev:?}"
        );
    }
    assert!(!dev.contains(&"Templates/T1.md".to_string()));
}

#[test]
fn list_com_expressao_traz_valor_extra_e_where_de_campo() {
    let (_pasta, indice) = montar_cofre();
    let p4 = "LIST epico\nFROM #dev/projeto\nWHERE epico\nSORT file.name ASC";
    let itens = itens(rodar(&indice, p4, "Outra.md"));
    assert_eq!(itens.len(), 1);
    assert_eq!(caminho_do_link(&itens[0].valor), "Projetos/Alfa/Alfa.md");
    assert_eq!(
        itens[0].extra,
        Some(ValorSaida::Texto("DEVAT-1".to_string()))
    );
}

#[test]
fn table_com_aliases_traz_colunas_na_ordem() {
    let (_pasta, indice) = montar_cofre();
    let p5 = "TABLE\n  epico AS \"Épico\",\n  status AS \"Status\",\n  repositorio AS \"Repositório\",\n  ultima_sincronizacao AS \"Última sinc.\"\nFROM #dev/projeto\nSORT file.name ASC";
    let (colunas, linhas) = tabela(rodar(&indice, p5, "Outra.md"));
    assert_eq!(
        colunas,
        vec!["Arquivo", "Épico", "Status", "Repositório", "Última sinc."]
    );
    assert_eq!(caminho_do_link(&linhas[0][0]), "Projetos/Alfa/Alfa.md");
    match &linhas[0][0] {
        ValorSaida::Link { exibicao, .. } => assert_eq!(exibicao, "Alfa"),
        outro => panic!("esperava link, veio {outro:?}"),
    }
    assert_eq!(linhas[0][1], ValorSaida::Texto("DEVAT-1".to_string()));
    assert_eq!(linhas[0][4], ValorSaida::Data("2026-11-10".to_string()));
}

#[test]
fn table_without_id_ordenada_por_ctime_desc() {
    let (_pasta, indice) = montar_cofre();
    let p6 = format!("TABLE WITHOUT ID file.link AS \"Nota\", file.ctime AS \"Criada em\"\nFROM [[]]\nWHERE {CONTEM_UP}\nSORT file.ctime DESC");
    let (colunas, linhas) = tabela(rodar(&indice, &p6, "Projetos/Projetos.md"));
    assert_eq!(colunas, vec!["Nota", "Criada em"]);
    assert_eq!(
        primeira_coluna(&linhas),
        vec!["Projetos/Beta/Beta.md", "Projetos/Alfa/Alfa.md"]
    );
    assert!(matches!(linhas[0][1], ValorSaida::DataHora(_)));
}

#[test]
fn row_entre_colchetes_le_propriedade_com_espacos() {
    let (_pasta, indice) = montar_cofre();
    let p7 = format!("TABLE WITHOUT ID file.link AS \"Log\", row[\"Status da Sessão\"] AS \"Status\", file.ctime AS \"Criado em\"\nFROM [[]]\nWHERE {CONTEM_UP}\nSORT file.ctime DESC");
    let (colunas, linhas) = tabela(rodar(&indice, &p7, "Logs/Memoria.md"));
    assert_eq!(colunas, vec!["Log", "Status", "Criado em"]);
    assert_eq!(linhas.len(), 1);
    assert_eq!(caminho_do_link(&linhas[0][0]), "Logs/L1.md");
    assert_eq!(linhas[0][1], ValorSaida::Texto("Ativo".to_string()));
    assert_eq!(linhas[0][2], ValorSaida::Nulo);
}

#[test]
fn sort_por_data_desc() {
    let (_pasta, indice) = montar_cofre();
    let p8 = format!("TABLE WITHOUT ID file.link AS \"Evento\", evento AS \"Tipo\", branch AS \"Branch\", data AS \"Data\"\nFROM [[]]\nWHERE {CONTEM_UP}\nSORT data DESC");
    let (_, linhas) = tabela(rodar(&indice, &p8, "Projetos/Alfa/Alfa.md"));
    assert_eq!(
        primeira_coluna(&linhas),
        vec!["Projetos/Alfa/Eventos/E2.md", "Projetos/Alfa/Eventos/E1.md"]
    );
    assert_eq!(
        serde_json::to_value(&linhas[0][3]).unwrap(),
        json!({"tipo": "data", "valor": "2026-11-14"})
    );
}

#[test]
fn where_igualdade_de_link_com_this_file_link() {
    let (_pasta, indice) = montar_cofre();
    let p10 = "TABLE WITHOUT ID file.link AS \"Nota\", branch AS \"Branch\", ticket AS \"Ticket\", status AS \"Status\", ultimo_commit AS \"Último commit\"\nFROM #dev/branch\nWHERE projeto = this.file.link\nSORT file.name ASC";
    let (_, linhas) = tabela(rodar(&indice, p10, "Projetos/Alfa/Alfa.md"));
    assert_eq!(
        primeira_coluna(&linhas),
        vec!["Branches/feature-x.md", "Branches/feature-z.md"]
    );
    assert_eq!(linhas[0][1], ValorSaida::Texto("feature/x".to_string()));
}

#[test]
fn where_com_and_e_negacao_exclui_arquivados() {
    let (_pasta, indice) = montar_cofre();
    let p12 = format!("TABLE chave AS \"Chave\", tipo AS \"Tipo\", lead AS \"Lead\", levantado_em AS \"Levantado em\"\nFROM #doc/projeto-jira WHERE {CONTEM_UP} AND !contains(tags, \"arquivado\")\nSORT chave ASC");
    let (colunas, linhas) = tabela(rodar(&indice, &p12, "Docs/ACME.md"));
    assert_eq!(
        colunas,
        vec!["Arquivo", "Chave", "Tipo", "Lead", "Levantado em"]
    );
    assert_eq!(primeira_coluna(&linhas), vec!["Docs/P2.md", "Docs/P1.md"]);
    assert_eq!(linhas[0][1], ValorSaida::Texto("A".to_string()));
    assert_eq!(linhas[1][1], ValorSaida::Texto("B".to_string()));
}

#[test]
fn flatten_e_group_by_produzem_uma_linha_por_tag() {
    let (_pasta, indice) = montar_cofre();
    let p13 = "TABLE WITHOUT ID tag AS Tag, rows.file.link AS Notas\nFROM \"\" AND !\"MCP/Requests\" AND !\"MCP/Tools\" AND !\"Templates\"\nFLATTEN file.etags AS tag\nGROUP BY tag\nSORT tag ASC";
    let (colunas, linhas) = tabela(rodar(&indice, p13, "Outra.md"));
    assert_eq!(colunas, vec!["Tag", "Notas"]);
    let tags: Vec<ValorSaida> = linhas.iter().map(|l| l[0].clone()).collect();
    let esperadas: Vec<ValorSaida> = [
        "#arquivado",
        "#dev/branch",
        "#dev/projeto",
        "#doc/projeto-jira",
        "#pessoal",
        "#template",
    ]
    .iter()
    .map(|t| ValorSaida::Texto(t.to_string()))
    .collect();
    assert_eq!(tags, esperadas);

    for linha in &linhas {
        let ValorSaida::Lista(notas) = &linha[1] else {
            panic!("esperava lista de links, veio {:?}", linha[1]);
        };
        assert!(!notas.is_empty());
        for nota in notas {
            assert!(
                !caminho_do_link(nota).starts_with("Templates/"),
                "nota de Templates não deveria entrar"
            );
        }
    }
    let ValorSaida::Lista(projetos) = &linhas[2][1] else {
        panic!("esperava lista de links");
    };
    let caminhos: Vec<String> = projetos.iter().map(caminho_do_link).collect();
    assert_eq!(
        caminhos,
        vec![
            "Pessoal/Diario.md",
            "Projetos/Alfa/Alfa.md",
            "Projetos/Beta/Beta.md"
        ]
    );
    let ValorSaida::Lista(modelos) = &linhas[5][1] else {
        panic!("esperava lista de links");
    };
    let caminhos: Vec<String> = modelos.iter().map(caminho_do_link).collect();
    assert_eq!(caminhos, vec!["MOC - Maps of Content/MOC - Templates.md"]);
}

#[test]
fn link_igual_independe_da_forma() {
    let (_pasta, indice) = montar_cofre();
    let origem = "Branches/feature-x.md";
    let formas: Vec<Valor> = ["[[Alfa]]", "[[Projetos/Alfa/Alfa]]", "[[Alfa|apelido]]"]
        .iter()
        .map(|t| valor_do_json(&json!(t), origem, indice.resolvedor()))
        .collect();
    for a in &formas {
        assert!(matches!(a, Valor::Link(_)), "esperava link: {a:?}");
        for b in &formas {
            assert!(iguais(a, b), "{a:?} deveria ser igual a {b:?}");
        }
    }
    let outra = valor_do_json(&json!("[[Outra]]"), origem, indice.resolvedor());
    assert!(!iguais(&formas[0], &outra));
}

#[test]
fn funcao_desconhecida_vira_erro_com_posicao() {
    let (_pasta, indice) = montar_cofre();
    match rodar(
        &indice,
        "LIST WHERE regexmatch(\"a\", file.name)",
        "Outra.md",
    ) {
        ResultadoConsulta::Erro { mensagem, posicao } => {
            assert_eq!(mensagem, "Função não suportada no app: regexmatch.");
            let posicao = posicao.expect("o erro deveria ter posição");
            assert_eq!((posicao.linha, posicao.coluna), (1, 12));
        }
        outro => panic!("esperava erro, veio {outro:?}"),
    }
}

#[test]
fn sort_e_estavel_e_nulos_primeiro() {
    let (_pasta, indice) = montar_cofre();
    let caminhos = caminhos_da_lista(rodar(
        &indice,
        "LIST FROM #dev/projeto SORT epico ASC",
        "Outra.md",
    ));
    // Diario e Beta não têm epico (nulo primeiro) e mantêm a ordem do caminho.
    assert_eq!(
        caminhos,
        vec![
            "Pessoal/Diario.md",
            "Projetos/Beta/Beta.md",
            "Projetos/Alfa/Alfa.md"
        ]
    );

    let desc = caminhos_da_lista(rodar(
        &indice,
        "LIST FROM #dev/projeto SORT epico DESC",
        "Outra.md",
    ));
    assert_eq!(desc[0], "Projetos/Alfa/Alfa.md");
}

#[test]
fn valores_do_frontmatter_viram_datas_e_links() {
    let (_pasta, indice) = montar_cofre();
    let resolvedor = indice.resolvedor();
    let origem = "Branches/feature-x.md";

    assert_eq!(
        valor_do_json(&json!("[[Alfa]]"), origem, resolvedor),
        Valor::Link(LinkValor {
            caminho: Some("Projetos/Alfa/Alfa.md".to_string()),
            alvo: "Alfa".to_string(),
            exibicao: None,
        })
    );
    assert_eq!(
        valor_do_json(&json!("2026-11-12"), origem, resolvedor),
        Valor::Data(NaiveDate::from_ymd_opt(2026, 11, 12).unwrap())
    );
    match valor_do_json(&json!("2026-11-12T10:30"), origem, resolvedor) {
        Valor::DataHora(d) => {
            let local = d.naive_local();
            assert_eq!(local.date(), NaiveDate::from_ymd_opt(2026, 11, 12).unwrap());
            assert_eq!((local.hour(), local.minute()), (10, 30));
        }
        outro => panic!("esperava DataHora, veio {outro:?}"),
    }
    assert_eq!(
        valor_do_json(&json!("texto [[x]] solto"), origem, resolvedor),
        Valor::Texto("texto [[x]] solto".to_string())
    );
    assert_eq!(
        valor_do_json(&json!(["[[Outra]]", 3, null]), origem, resolvedor),
        Valor::Lista(vec![
            Valor::Link(LinkValor {
                caminho: Some("Outra.md".to_string()),
                alvo: "Outra".to_string(),
                exibicao: None,
            }),
            Valor::Numero(3.0),
            Valor::Nulo,
        ])
    );
}

#[test]
fn resultado_serializa_com_tipo() {
    let (_pasta, indice) = montar_cofre();
    let lista = serde_json::to_value(rodar(&indice, "LIST FROM \"\" LIMIT 1", "Outra.md")).unwrap();
    assert_eq!(lista["tipo"], json!("lista"));
    assert_eq!(lista["itens"][0]["valor"]["tipo"], json!("link"));

    let tabela =
        serde_json::to_value(rodar(&indice, "TABLE file.name FROM \"Docs\"", "Outra.md")).unwrap();
    assert_eq!(tabela["tipo"], json!("tabela"));
    assert_eq!(tabela["colunas"], json!(["Arquivo", "file.name"]));
}

#[test]
fn limit_corta_as_linhas() {
    let (_pasta, indice) = montar_cofre();
    let itens = itens(rodar(&indice, "LIST FROM \"\" LIMIT 2", "Outra.md"));
    assert_eq!(itens.len(), 2);
}

#[test]
fn metodos_de_bases_has_tag_e_in_folder() {
    let (_pasta, indice) = montar_cofre();
    let expressao =
        analisar_expressao("file.hasTag(\"dev\") && file.inFolder(\"Projetos\")").unwrap();
    let opcoes = OpcoesExecucao {
        ctime_ms: &ctime_fixo,
    };
    assert_eq!(
        avaliar_na_nota(
            &expressao,
            &indice,
            "Projetos/Alfa/Alfa.md",
            "Outra.md",
            &opcoes
        )
        .unwrap(),
        Valor::Booleano(true)
    );
    assert_eq!(
        avaliar_na_nota(
            &expressao,
            &indice,
            "Pessoal/Diario.md",
            "Outra.md",
            &opcoes
        )
        .unwrap(),
        Valor::Booleano(false)
    );
}
