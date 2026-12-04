//! Testes do analisador com as consultas reais do cofre.

use ai_ecosystem_consultas::sintaxe::{
    ChaveOrdem, Comando, Consulta, Direcao, Expr, Fonte, Literal, OperadorBinario, TipoConsulta,
};
use ai_ecosystem_consultas::{analisar_consulta, analisar_expressao, ErroConsulta};

// ---------- Auxiliares ----------

fn var(nome: &str) -> Expr {
    Expr::Variavel(nome.to_string())
}

fn campo(alvo: Expr, nome: &str) -> Expr {
    Expr::Campo {
        alvo: Box::new(alvo),
        nome: nome.to_string(),
    }
}

fn chamada(funcao: &str, argumentos: Vec<Expr>) -> Expr {
    Expr::Chamada {
        funcao: funcao.to_string(),
        argumentos,
    }
}

fn texto(valor: &str) -> Expr {
    Expr::Literal(Literal::Texto(valor.to_string()))
}

fn binaria(operador: OperadorBinario, esquerda: Expr, direita: Expr) -> Expr {
    Expr::Binaria {
        operador,
        esquerda: Box::new(esquerda),
        direita: Box::new(direita),
    }
}

/// this.file.link
fn this_file_link() -> Expr {
    campo(campo(var("this"), "file"), "link")
}

/// contains(flat(list(up)), this.file.link)
fn contem_up() -> Expr {
    chamada(
        "contains",
        vec![
            chamada("flat", vec![chamada("list", vec![var("up")])]),
            this_file_link(),
        ],
    )
}

fn ordem(expressao: Expr, direcao: Direcao) -> ChaveOrdem {
    ChaveOrdem { expressao, direcao }
}

/// SORT file.name ASC
fn sort_file_name_asc() -> Comando {
    Comando::Ordenar(vec![ordem(campo(var("file"), "name"), Direcao::Asc)])
}

fn pasta(nome: &str) -> Fonte {
    Fonte::Pasta(nome.to_string())
}

fn tag(nome: &str) -> Fonte {
    Fonte::Tag(nome.to_string())
}

fn nao(fonte: Fonte) -> Fonte {
    Fonte::Nao(Box::new(fonte))
}

fn e(esquerda: Fonte, direita: Fonte) -> Fonte {
    Fonte::E(Box::new(esquerda), Box::new(direita))
}

fn consulta(texto: &str) -> Consulta {
    match analisar_consulta(texto) {
        Ok(consulta) => consulta,
        Err(erro) => panic!("a consulta deveria ser válida: {erro}\n{texto}"),
    }
}

fn erro(texto: &str) -> ErroConsulta {
    match analisar_consulta(texto) {
        Ok(consulta) => panic!("a consulta deveria falhar: {consulta:?}"),
        Err(erro) => erro,
    }
}

fn tabela(consulta: &Consulta) -> (bool, Vec<String>) {
    match &consulta.tipo {
        TipoConsulta::Tabela { sem_id, campos } => {
            (*sem_id, campos.iter().map(|c| c.rotulo.clone()).collect())
        }
        outro => panic!("esperava TABLE, veio {outro:?}"),
    }
}

// ---------- Consultas reais ----------

#[test]
fn p1_list_from_link_vazio_where_contains_sort() {
    let c = consulta(
        "LIST FROM [[]] WHERE contains(flat(list(up)), this.file.link)\nSORT file.name ASC",
    );
    assert_eq!(c.tipo, TipoConsulta::Lista { expressao: None });
    assert_eq!(c.fonte, Some(Fonte::LinkPara(None)));
    assert_eq!(
        c.comandos,
        vec![Comando::Onde(contem_up()), sort_file_name_asc()]
    );
}

#[test]
fn p1b_list_from_link_nomeado() {
    let c = consulta(
        "LIST FROM [[MOC - Tools]] WHERE contains(flat(list(up)), this.file.link)\nSORT file.name ASC",
    );
    assert_eq!(
        c.fonte,
        Some(Fonte::LinkPara(Some("MOC - Tools".to_string())))
    );
    assert_eq!(
        c.comandos,
        vec![Comando::Onde(contem_up()), sort_file_name_asc()]
    );
}

#[test]
fn p1c_list_from_tudo_multilinha() {
    let c = consulta(
        "LIST\nFROM \"\"\nWHERE contains(flat(list(up)), this.file.link)\nSORT file.name ASC",
    );
    assert_eq!(c.fonte, Some(Fonte::Tudo));
    let numa_linha = consulta(
        "LIST FROM \"\" WHERE contains(flat(list(up)), this.file.link) SORT file.name ASC",
    );
    assert_eq!(c, numa_linha);
}

#[test]
fn p2_list_from_tag_e_negacao_de_pasta() {
    let c = consulta("LIST FROM #template AND -\"MOC - Maps of Content\"\nSORT file.name ASC");
    assert_eq!(
        c.fonte,
        Some(e(tag("template"), nao(pasta("MOC - Maps of Content"))))
    );
    assert_eq!(c.comandos, vec![sort_file_name_asc()]);
}

#[test]
fn p3_list_numa_linha_so() {
    let c = consulta(
        "LIST FROM #automacao WHERE contains(flat(list(up)), this.file.link) SORT file.name ASC",
    );
    assert_eq!(c.fonte, Some(tag("automacao")));
    assert_eq!(
        c.comandos,
        vec![Comando::Onde(contem_up()), sort_file_name_asc()]
    );
}

#[test]
fn p4_list_com_expressao_e_where_de_campo() {
    let c = consulta("LIST epico\nFROM #dev/projeto\nWHERE epico\nSORT file.name ASC");
    assert_eq!(
        c.tipo,
        TipoConsulta::Lista {
            expressao: Some(var("epico"))
        }
    );
    assert_eq!(c.fonte, Some(tag("dev/projeto")));
    assert_eq!(
        c.comandos,
        vec![Comando::Onde(var("epico")), sort_file_name_asc()]
    );
}

#[test]
fn p5_table_com_aliases_entre_aspas_multilinha() {
    let c = consulta(
        "TABLE\n  epico AS \"Épico\",\n  status AS \"Status\",\n  repositorio AS \"Repositório\",\n  ultima_sincronizacao AS \"Última sinc.\"\nFROM #dev/projeto\nSORT file.name ASC",
    );
    let (sem_id, rotulos) = tabela(&c);
    assert!(!sem_id);
    assert_eq!(
        rotulos,
        vec!["Épico", "Status", "Repositório", "Última sinc."]
    );
    match &c.tipo {
        TipoConsulta::Tabela { campos, .. } => {
            let expressoes: Vec<Expr> = campos.iter().map(|c| c.expressao.clone()).collect();
            assert_eq!(
                expressoes,
                vec![
                    var("epico"),
                    var("status"),
                    var("repositorio"),
                    var("ultima_sincronizacao")
                ]
            );
        }
        outro => panic!("esperava TABLE, veio {outro:?}"),
    }
    assert_eq!(c.fonte, Some(tag("dev/projeto")));
    assert_eq!(c.comandos, vec![sort_file_name_asc()]);
}

#[test]
fn p6_table_without_id_com_ctime() {
    let c = consulta(
        "TABLE WITHOUT ID file.link AS \"Nota\", file.ctime AS \"Criada em\"\nFROM [[]]\nWHERE contains(flat(list(up)), this.file.link)\nSORT file.ctime DESC",
    );
    let (sem_id, rotulos) = tabela(&c);
    assert!(sem_id);
    assert_eq!(rotulos, vec!["Nota", "Criada em"]);
    assert_eq!(c.fonte, Some(Fonte::LinkPara(None)));
    assert_eq!(
        c.comandos,
        vec![
            Comando::Onde(contem_up()),
            Comando::Ordenar(vec![ordem(campo(var("file"), "ctime"), Direcao::Desc)])
        ]
    );
}

#[test]
fn p7_table_com_row_entre_colchetes() {
    let c = consulta(
        "TABLE WITHOUT ID file.link AS \"Log\", row[\"Status da Sessão\"] AS \"Status\", file.ctime AS \"Criado em\"\nFROM [[]]\nWHERE contains(flat(list(up)), this.file.link)\nSORT file.ctime DESC",
    );
    let (sem_id, rotulos) = tabela(&c);
    assert!(sem_id);
    assert_eq!(rotulos, vec!["Log", "Status", "Criado em"]);
    match &c.tipo {
        TipoConsulta::Tabela { campos, .. } => {
            assert_eq!(
                campos[1].expressao,
                Expr::Indice {
                    alvo: Box::new(var("row")),
                    indice: Box::new(texto("Status da Sessão")),
                }
            );
        }
        outro => panic!("esperava TABLE, veio {outro:?}"),
    }
}

#[test]
fn p8_table_sort_por_campo_desc() {
    let c = consulta(
        "TABLE WITHOUT ID file.link AS \"Evento\", evento AS \"Tipo\", branch AS \"Branch\", data AS \"Data\"\nFROM [[]]\nWHERE contains(flat(list(up)), this.file.link)\nSORT data DESC",
    );
    let (_, rotulos) = tabela(&c);
    assert_eq!(rotulos, vec!["Evento", "Tipo", "Branch", "Data"]);
    assert_eq!(
        c.comandos,
        vec![
            Comando::Onde(contem_up()),
            Comando::Ordenar(vec![ordem(var("data"), Direcao::Desc)])
        ]
    );
}

#[test]
fn p9_table_as_minusculo() {
    let c = consulta(
        "TABLE WITHOUT ID\n  file.link as \"Ticket\",\n  chave as \"Chave\",\n  status as \"Status\",\n  labels as \"Labels\",\n  total_consultas as \"Consultas\",\n  ultima_consulta as \"Última Consulta\"\nFROM [[]]\nWHERE contains(flat(list(up)), this.file.link)\nSORT file.name ASC",
    );
    let (sem_id, rotulos) = tabela(&c);
    assert!(sem_id);
    assert_eq!(
        rotulos,
        vec![
            "Ticket",
            "Chave",
            "Status",
            "Labels",
            "Consultas",
            "Última Consulta"
        ]
    );
    assert_eq!(
        c.comandos,
        vec![Comando::Onde(contem_up()), sort_file_name_asc()]
    );
}

#[test]
fn p10_where_igualdade_com_this_file_link() {
    let c = consulta(
        "TABLE WITHOUT ID file.link AS \"Nota\", branch AS \"Branch\", ticket AS \"Ticket\", status AS \"Status\", ultimo_commit AS \"Último commit\"\nFROM #dev/branch\nWHERE projeto = this.file.link\nSORT file.name ASC",
    );
    let (_, rotulos) = tabela(&c);
    assert_eq!(
        rotulos,
        vec!["Nota", "Branch", "Ticket", "Status", "Último commit"]
    );
    assert_eq!(c.fonte, Some(tag("dev/branch")));
    assert_eq!(
        c.comandos,
        vec![
            Comando::Onde(binaria(
                OperadorBinario::Igual,
                var("projeto"),
                this_file_link()
            )),
            sort_file_name_asc()
        ]
    );
}

#[test]
fn p11_from_tag_e_where_na_mesma_linha() {
    let c = consulta(
        "TABLE chave AS \"Chave\", tipo AS \"Tipo\", lead AS \"Lead\", levantado_em AS \"Levantado em\"\nFROM #doc/projeto-jira WHERE contains(flat(list(up)), this.file.link)\nSORT chave ASC",
    );
    let (sem_id, rotulos) = tabela(&c);
    assert!(!sem_id);
    assert_eq!(rotulos, vec!["Chave", "Tipo", "Lead", "Levantado em"]);
    assert_eq!(c.fonte, Some(tag("doc/projeto-jira")));
    assert_eq!(
        c.comandos,
        vec![
            Comando::Onde(contem_up()),
            Comando::Ordenar(vec![ordem(var("chave"), Direcao::Asc)])
        ]
    );
}

#[test]
fn p12_where_com_and_e_negacao_de_contains() {
    let c = consulta(
        "TABLE chave AS \"Chave\", tipo AS \"Tipo\", lead AS \"Lead\", levantado_em AS \"Levantado em\"\nFROM #doc/projeto-jira WHERE contains(flat(list(up)), this.file.link) AND !contains(tags, \"arquivado\")\nSORT chave ASC",
    );
    assert_eq!(c.fonte, Some(tag("doc/projeto-jira")));
    assert_eq!(
        c.comandos[0],
        Comando::Onde(binaria(
            OperadorBinario::E,
            contem_up(),
            Expr::Negacao(Box::new(chamada(
                "contains",
                vec![var("tags"), texto("arquivado")]
            )))
        ))
    );
    assert_eq!(c.comandos.len(), 2);
}

#[test]
fn p13_from_com_negacoes_flatten_group_by_e_alias_sem_aspas() {
    let c = consulta(
        "TABLE WITHOUT ID tag AS Tag, rows.file.link AS Notas\nFROM \"\" AND !\"MCP/Requests\" AND !\"MCP/Tools\" AND !\"Templates\"\nFLATTEN file.etags AS tag\nGROUP BY tag\nSORT tag ASC",
    );
    let (sem_id, rotulos) = tabela(&c);
    assert!(sem_id);
    assert_eq!(rotulos, vec!["Tag", "Notas"]);
    assert_eq!(
        c.fonte,
        Some(e(
            e(
                e(Fonte::Tudo, nao(pasta("MCP/Requests"))),
                nao(pasta("MCP/Tools"))
            ),
            nao(pasta("Templates"))
        ))
    );
    assert_eq!(
        c.comandos,
        vec![
            Comando::Achatar {
                expressao: campo(var("file"), "etags"),
                nome: "tag".to_string(),
            },
            Comando::Agrupar {
                expressao: var("tag"),
                nome: "tag".to_string(),
            },
            Comando::Ordenar(vec![ordem(var("tag"), Direcao::Asc)]),
        ]
    );
}

// ---------- Erros e casos de borda ----------

#[test]
fn task_e_calendar_dao_erro_claro() {
    let tarefa = erro("TASK FROM \"\"");
    assert_eq!(tarefa.mensagem, "TASK ainda não é suportado no app.");
    let posicao = tarefa.posicao.expect("o erro deveria ter posição");
    assert_eq!((posicao.linha, posicao.coluna), (1, 1));

    let calendario = erro("CALENDAR file.ctime");
    assert_eq!(
        calendario.mensagem,
        "CALENDAR ainda não é suportado no app."
    );
    let posicao = calendario.posicao.expect("o erro deveria ter posição");
    assert_eq!((posicao.linha, posicao.coluna), (1, 1));
}

#[test]
fn erro_traz_linha_e_coluna() {
    let fim = erro("LIST FROM [[]]\nWHERE contains(up,");
    assert_eq!(fim.mensagem, "Fim inesperado da consulta.");
    assert_eq!(fim.posicao.expect("o erro deveria ter posição").linha, 2);

    let desconhecido = erro("LIST FROM [[]] WHERE x ORDER");
    assert_eq!(desconhecido.mensagem, "Comando desconhecido: ORDER.");
    let posicao = desconhecido.posicao.expect("o erro deveria ter posição");
    assert_eq!((posicao.linha, posicao.coluna), (1, 24));
}

#[test]
fn fonte_com_menos_e_exclamacao_sao_negacao() {
    let menos = consulta("LIST FROM -\"a\"");
    let exclamacao = consulta("LIST FROM !\"a\"");
    assert_eq!(menos.fonte, Some(nao(pasta("a"))));
    assert_eq!(menos.fonte, exclamacao.fonte);

    let composta = consulta("LIST FROM (#a OR #b) AND -\"c/\"");
    assert_eq!(
        composta.fonte,
        Some(e(
            Fonte::Ou(Box::new(tag("a")), Box::new(tag("b"))),
            nao(pasta("c"))
        ))
    );
}

#[test]
fn palavras_chave_sem_diferenciar_maiusculas() {
    assert_eq!(
        consulta("list from #a where x sort file.name desc"),
        consulta("LIST FROM #a WHERE x SORT file.name DESC")
    );
}

#[test]
fn expressao_de_bases_com_metodo_e_igual_duplo() {
    let expressao = analisar_expressao("file.hasTag(\"x\") && status == \"ok\"")
        .expect("a expressão deveria ser válida");
    assert_eq!(
        expressao,
        binaria(
            OperadorBinario::E,
            Expr::Metodo {
                alvo: Box::new(var("file")),
                nome: "hasTag".to_string(),
                argumentos: vec![texto("x")],
            },
            binaria(OperadorBinario::Igual, var("status"), texto("ok"))
        )
    );
    assert!(analisar_expressao("file.inFolder(\"Projetos\") || !(a != 1)").is_ok());
}

#[test]
fn texto_com_escapes() {
    assert_eq!(analisar_expressao("\"a\\\"b\""), Ok(texto("a\"b")));
}

#[test]
fn limit_e_comandos_repetidos() {
    let c = consulta("LIST WHERE a WHERE b LIMIT 5 SORT c");
    assert_eq!(c.fonte, None);
    assert_eq!(
        c.comandos,
        vec![
            Comando::Onde(var("a")),
            Comando::Onde(var("b")),
            Comando::Limite(5),
            Comando::Ordenar(vec![ordem(var("c"), Direcao::Asc)]),
        ]
    );

    let limite = erro("LIST LIMIT x");
    assert!(
        limite.mensagem.contains("Esperava"),
        "mensagem: {}",
        limite.mensagem
    );
}

#[test]
fn outgoing_da_erro_de_nao_suportado() {
    assert_eq!(
        erro("LIST FROM outgoing([[X]])").mensagem,
        "outgoing() e incoming() ainda não são suportados no app."
    );
}
