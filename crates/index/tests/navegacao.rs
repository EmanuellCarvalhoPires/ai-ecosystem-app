//! Testes da navegação do cofre (árvore, tags, menções, links, cabeçalhos, grafo e busca) e da
//! alça do Vault Search. Tudo em pastas temporárias; nunca toca o cofre real.

use std::path::Path;
use std::sync::{Arc, RwLock};
use std::time::{Duration, Instant};

use ai_ecosystem_core::compartilhado::ServicosCompartilhados;
use ai_ecosystem_core::nativos::{ContextoModulo, FabricaModulo};
use ai_ecosystem_index::cofre::{reconciliar, IndiceCofre};
use ai_ecosystem_index::navegacao::{
    arvore, buscar, cabecalhos, grafo, links_saida, mencoes, notas_com_tag, tags, ArestaGrafo,
    LinkSaida, Ocorrencia, OpcoesGrafo, TagContagem,
};
use ai_ecosystem_index::parser::Cabecalho;
use ai_ecosystem_index::servico::{AlcaBusca, FabricaBusca};
use serde_json::json;
use tempfile::TempDir;

/// Cofre temporário e o índice já reconciliado sobre ele.
struct Cofre {
    _pasta: TempDir,
    indice: IndiceCofre,
}

fn pasta_temp(prefixo: &str) -> TempDir {
    tempfile::Builder::new()
        .prefix(prefixo)
        .tempdir()
        .expect("pasta temporária")
}

fn escrever_notas(raiz: &Path, notas: &[(&str, &str)]) {
    for (caminho, texto) in notas {
        let destino = raiz.join(caminho);
        std::fs::create_dir_all(destino.parent().unwrap()).unwrap();
        std::fs::write(destino, texto).unwrap();
    }
}

fn montar(notas: &[(&str, &str)]) -> Cofre {
    let pasta = pasta_temp("cofre-");
    escrever_notas(pasta.path(), notas);
    let indice = RwLock::new(IndiceCofre::novo(pasta.path().to_path_buf()));
    reconciliar(&indice, None);
    Cofre {
        _pasta: pasta,
        indice: indice.into_inner().unwrap(),
    }
}

const NOTA_A: &str = "---\ntags: [dev/projeto]\nup: \"[[B]]\"\n---\n# A\n\nTexto com link para [[B]] e [[Inexistente#Sec]].\n\n## Seção dois\n\n![[imagem.png]]\n";

/// Cofre de base: A liga B (corpo e up), C embute B e liga D, solta é órfã.
fn cofre_base() -> Cofre {
    montar(&[
        ("A.md", NOTA_A),
        (
            "B.md",
            "# B\n\n## Detalhes\n\nNota B com #Dev e a palavra zumbalafuta.\n",
        ),
        (
            "pasta/C.md",
            "Linha um\nVeja ![[B]] aqui.\nFim com #dev/outra e [[D]]\n",
        ),
        ("pasta/sub/D.md", "Nota D.\n"),
        ("solta.md", "Sozinha, sem links.\n"),
        ("imagem.png", "png"),
        (".oculta/x.md", "Nota oculta com [[B]].\n"),
        (".obsidian/app.json", "{}"),
    ])
}

fn ids(g: &ai_ecosystem_index::navegacao::Grafo) -> Vec<&str> {
    g.nos.iter().map(|n| n.id.as_str()).collect()
}

fn aresta(de: &str, para: &str) -> ArestaGrafo {
    ArestaGrafo {
        de: de.to_string(),
        para: para.to_string(),
    }
}

#[test]
fn arvore_lista_pastas_e_arquivos() {
    let c = cofre_base();
    let entradas = arvore(&c.indice);
    let caminhos: Vec<(&str, bool)> = entradas
        .iter()
        .map(|e| (e.caminho.as_str(), e.eh_pasta))
        .collect();
    assert_eq!(
        caminhos,
        vec![
            ("pasta", true),
            ("pasta/sub", true),
            ("A.md", false),
            ("B.md", false),
            ("imagem.png", false),
            ("pasta/C.md", false),
            ("pasta/sub/D.md", false),
            ("solta.md", false),
        ]
    );
    let sub = &entradas[1];
    assert_eq!(sub.nome, "sub");
    assert_eq!(sub.extensao, "");
    assert_eq!(sub.tamanho, 0);
    assert_eq!(sub.mtime_ms, 0);
    let imagem = entradas.iter().find(|e| e.caminho == "imagem.png").unwrap();
    assert_eq!(imagem.nome, "imagem");
    assert_eq!(imagem.extensao, "png");
    assert_eq!(imagem.tamanho, 3);
    assert!(imagem.mtime_ms > 0);
}

#[test]
fn arvore_ignora_ocultos() {
    let c = cofre_base();
    let entradas = arvore(&c.indice);
    assert!(!entradas.is_empty());
    assert!(entradas
        .iter()
        .all(|e| !e.caminho.contains(".oculta") && !e.caminho.contains(".obsidian")));
}

#[test]
fn tags_contam_notas_e_pais() {
    let c = cofre_base();
    assert_eq!(
        tags(&c.indice),
        vec![
            TagContagem {
                tag: "dev".to_string(),
                total: 3
            },
            TagContagem {
                tag: "dev/outra".to_string(),
                total: 1
            },
            TagContagem {
                tag: "dev/projeto".to_string(),
                total: 1
            },
        ]
    );
}

#[test]
fn tags_juntam_maiusculas_e_minusculas() {
    let c = montar(&[
        ("a.md", "Texto com #Projeto aqui.\n"),
        ("b.md", "Texto com #projeto e #PROJETO/Fase aqui.\n"),
    ]);
    assert_eq!(
        tags(&c.indice),
        vec![
            TagContagem {
                tag: "Projeto".to_string(),
                total: 2
            },
            TagContagem {
                tag: "PROJETO/Fase".to_string(),
                total: 1
            },
        ]
    );
}

#[test]
fn tags_ignoram_numeros_letra_solta_e_cores_hexadecimais() {
    let c = montar(&[(
        "a.md",
        "Cores #1b1815 #F3F4F6 #23645A #a e ano #2024 mas #dead, #bug e #dev/1b1815 ficam.
",
    )]);
    let nomes: Vec<String> = tags(&c.indice).into_iter().map(|t| t.tag).collect();
    assert_eq!(nomes, vec!["bug", "dead", "dev", "dev/1b1815"]);
}

#[test]
fn notas_com_tag_incluem_subtags() {
    let c = cofre_base();
    assert_eq!(
        notas_com_tag(&c.indice, "#DEV"),
        vec!["A.md", "B.md", "pasta/C.md"]
    );
    assert_eq!(notas_com_tag(&c.indice, "dev/projeto"), vec!["A.md"]);
    assert!(notas_com_tag(&c.indice, "de").is_empty());
    assert!(notas_com_tag(&c.indice, "#").is_empty());
}

#[test]
fn mencoes_acham_links_embeds_e_frontmatter() {
    let c = cofre_base();
    let m = mencoes(&c.indice, "B.md");
    let origens: Vec<&str> = m.iter().map(|x| x.origem.as_str()).collect();
    assert_eq!(origens, vec!["A.md", "pasta/C.md"]);
    assert_eq!(
        m[0].ocorrencias,
        vec![
            Ocorrencia {
                linha: Some(7),
                texto: "Texto com link para [[B]] e [[Inexistente#Sec]].".to_string(),
            },
            Ocorrencia {
                linha: None,
                texto: "up: [[B]]".to_string(),
            },
        ]
    );
    assert_eq!(
        m[1].ocorrencias,
        vec![Ocorrencia {
            linha: Some(2),
            texto: "Veja ![[B]] aqui.".to_string(),
        }]
    );
    assert!(mencoes(&c.indice, "solta.md").is_empty());
}

#[test]
fn mencoes_ignoram_a_propria_nota() {
    let c = montar(&[
        ("E.md", "# E\n\nLiga [[E]] e [[#E]].\n"),
        ("F.md", "Fala de [[E]].\n"),
    ]);
    let m = mencoes(&c.indice, "E.md");
    assert_eq!(m.len(), 1);
    assert_eq!(m[0].origem, "F.md");
}

#[test]
fn mencoes_trazem_a_linha_a_partir_de_um() {
    let longa = "x".repeat(400);
    let c = montar(&[
        ("alvo.md", "Alvo.\n"),
        (
            "crlf.md",
            "primeira\r\n   segunda com [[alvo]]   \r\nterceira\r\n",
        ),
        ("longa.md", &format!("{longa} [[alvo]]\n")),
    ]);
    let m = mencoes(&c.indice, "alvo.md");
    assert_eq!(m.len(), 2);
    assert_eq!(m[0].origem, "crlf.md");
    assert_eq!(
        m[0].ocorrencias,
        vec![Ocorrencia {
            linha: Some(2),
            texto: "segunda com [[alvo]]".to_string(),
        }]
    );
    assert_eq!(m[1].origem, "longa.md");
    assert_eq!(m[1].ocorrencias[0].linha, Some(1));
    let texto = &m[1].ocorrencias[0].texto;
    assert_eq!(texto.chars().count(), 303);
    assert!(texto.ends_with("..."));
}

#[test]
fn links_saida_marcam_nao_resolvidos() {
    let c = cofre_base();
    assert_eq!(
        links_saida(&c.indice, "A.md"),
        vec![
            LinkSaida {
                link: "B".to_string(),
                destino: Some("B.md".to_string()),
                linha: Some(7),
            },
            LinkSaida {
                link: "Inexistente#Sec".to_string(),
                destino: None,
                linha: Some(7),
            },
            LinkSaida {
                link: "imagem.png".to_string(),
                destino: Some("imagem.png".to_string()),
                linha: Some(11),
            },
            LinkSaida {
                link: "B".to_string(),
                destino: Some("B.md".to_string()),
                linha: None,
            },
        ]
    );
    assert!(links_saida(&c.indice, "nao-existe.md").is_empty());
}

#[test]
fn cabecalhos_vem_do_indice() {
    let c = cofre_base();
    assert_eq!(
        cabecalhos(&c.indice, "A.md"),
        vec![
            Cabecalho {
                nivel: 1,
                titulo: "A".to_string(),
                linha: 4,
            },
            Cabecalho {
                nivel: 2,
                titulo: "Seção dois".to_string(),
                linha: 8,
            },
        ]
    );
    assert!(cabecalhos(&c.indice, "nao-existe.md").is_empty());
}

#[test]
fn grafo_liga_notas_e_ignora_orfas() {
    let c = cofre_base();
    let g = grafo(&c.indice, &OpcoesGrafo::default());
    assert_eq!(
        ids(&g),
        vec!["A.md", "B.md", "pasta/C.md", "pasta/sub/D.md"]
    );
    assert_eq!(
        g.arestas,
        vec![
            aresta("A.md", "B.md"),
            aresta("pasta/C.md", "B.md"),
            aresta("pasta/C.md", "pasta/sub/D.md"),
        ]
    );
    let graus: Vec<usize> = g.nos.iter().map(|n| n.grau).collect();
    assert_eq!(graus, vec![1, 2, 2, 1]);
    assert!(g.nos.iter().all(|n| n.tipo == "nota"));
    assert_eq!(g.nos[2].rotulo, "C");
    assert!(!g.truncado);

    let com_orfas = grafo(
        &c.indice,
        &OpcoesGrafo {
            incluir_orfas: true,
            ..OpcoesGrafo::default()
        },
    );
    let solta = com_orfas.nos.iter().find(|n| n.id == "solta.md").unwrap();
    assert_eq!(solta.grau, 0);
    assert_eq!(com_orfas.nos.len(), 5);
}

#[test]
fn grafo_com_tags_e_nao_resolvidos() {
    let c = cofre_base();
    let g = grafo(
        &c.indice,
        &OpcoesGrafo {
            incluir_tags: true,
            incluir_nao_resolvidos: true,
            incluir_anexos: true,
            ..OpcoesGrafo::default()
        },
    );
    let no = |id: &str| g.nos.iter().find(|n| n.id == id).unwrap();

    let inexistente = no("?Inexistente");
    assert_eq!(inexistente.rotulo, "Inexistente");
    assert_eq!(inexistente.tipo, "nao-resolvido");
    assert_eq!(inexistente.grau, 1);

    let imagem = no("imagem.png");
    assert_eq!(imagem.rotulo, "imagem.png");
    assert_eq!(imagem.tipo, "anexo");

    let dev = no("#dev");
    assert_eq!(dev.rotulo, "#Dev");
    assert_eq!(dev.tipo, "tag");
    assert_eq!(no("#dev/projeto").tipo, "tag");
    assert_eq!(no("#dev/outra").tipo, "tag");

    assert!(g.arestas.contains(&aresta("A.md", "?Inexistente")));
    assert!(g.arestas.contains(&aresta("A.md", "imagem.png")));
    assert!(g.arestas.contains(&aresta("A.md", "#dev/projeto")));
    assert!(g.arestas.contains(&aresta("B.md", "#dev")));
    // A nota A liga B, ?Inexistente, imagem.png e #dev/projeto.
    assert_eq!(no("A.md").grau, 4);

    // Sem as opções, nada disso entra.
    let simples = grafo(&c.indice, &OpcoesGrafo::default());
    assert!(simples.nos.iter().all(|n| n.tipo == "nota"));
}

#[test]
fn grafo_local_respeita_a_profundidade() {
    let c = montar(&[
        ("um.md", "[[dois]]\n"),
        ("dois.md", "[[tres]]\n"),
        ("tres.md", "[[quatro]]\n"),
        ("quatro.md", "Fim.\n"),
        ("cinco.md", "Solta.\n"),
    ]);
    let local = |profundidade: u32| {
        grafo(
            &c.indice,
            &OpcoesGrafo {
                centro: Some("um.md".to_string()),
                profundidade,
                incluir_orfas: true,
                ..OpcoesGrafo::default()
            },
        )
    };
    let g1 = local(1);
    assert_eq!(ids(&g1), vec!["dois.md", "um.md"]);
    assert_eq!(g1.arestas, vec![aresta("um.md", "dois.md")]);
    assert_eq!(ids(&local(0)), vec!["dois.md", "um.md"]);
    assert_eq!(ids(&local(2)), vec!["dois.md", "tres.md", "um.md"]);
    assert_eq!(
        ids(&local(9)),
        vec!["dois.md", "quatro.md", "tres.md", "um.md"]
    );

    // A busca não tem direção: do meio da cadeia alcança os dois lados.
    let meio = grafo(
        &c.indice,
        &OpcoesGrafo {
            centro: Some("tres.md".to_string()),
            profundidade: 1,
            ..OpcoesGrafo::default()
        },
    );
    assert_eq!(ids(&meio), vec!["dois.md", "quatro.md", "tres.md"]);

    // O centro órfão fica mesmo sem incluir órfãs.
    let orfao = grafo(
        &c.indice,
        &OpcoesGrafo {
            centro: Some("cinco.md".to_string()),
            profundidade: 2,
            ..OpcoesGrafo::default()
        },
    );
    assert_eq!(ids(&orfao), vec!["cinco.md"]);
    assert!(orfao.arestas.is_empty());
}

#[test]
fn grafo_filtra_por_caminho() {
    let c = cofre_base();
    let g = grafo(
        &c.indice,
        &OpcoesGrafo {
            filtro_caminho: Some("PASTA".to_string()),
            ..OpcoesGrafo::default()
        },
    );
    assert_eq!(ids(&g), vec!["pasta/C.md", "pasta/sub/D.md"]);
    assert_eq!(g.arestas, vec![aresta("pasta/C.md", "pasta/sub/D.md")]);
    assert!(g.nos.iter().all(|n| n.grau == 1));

    // Filtro vazio não filtra.
    let vazio = grafo(
        &c.indice,
        &OpcoesGrafo {
            filtro_caminho: Some(String::new()),
            ..OpcoesGrafo::default()
        },
    );
    assert_eq!(vazio.nos.len(), 4);
}

#[test]
fn buscar_devolve_trecho_e_linha() {
    let c = cofre_base();
    let r = buscar(&c.indice, &[], "zumbalafuta", 10);
    assert!(!r.is_empty());
    assert_eq!(r[0].caminho, "B.md");
    assert_eq!(r[0].nome, "B");
    assert_eq!(r[0].linha, Some(5));
    assert!(r[0]
        .trecho
        .as_deref()
        .is_some_and(|t| t.contains("zumbalafuta")));
    assert_eq!(r[0].secao_titulo.as_deref(), Some("Detalhes"));
}

#[test]
fn buscar_sem_termo_devolve_vazio() {
    let c = cofre_base();
    assert!(buscar(&c.indice, &[], "", 10).is_empty());
    assert!(buscar(&c.indice, &[], "   ", 10).is_empty());
    // Limite 0 vira 1.
    assert!(buscar(&c.indice, &[], "nota", 0).len() <= 1);
}

fn contexto(cofre: &Path, dados: &Path) -> ContextoModulo {
    ContextoModulo {
        pasta_cofre: cofre.to_path_buf(),
        pasta_dados: dados.to_path_buf(),
        pastas_projeto: Vec::new(),
        limite_resposta: 20000,
        chave: None,
        aprovacoes: None,
        espera_aprovacao: Duration::from_secs(120),
        servicos: ServicosCompartilhados::novo(),
    }
}

fn esperar_pronto(alca: &AlcaBusca) {
    let limite = Instant::now() + Duration::from_secs(20);
    while !alca.pronto() {
        assert!(Instant::now() < limite, "o serviço não ficou pronto");
        std::thread::sleep(Duration::from_millis(50));
    }
}

/// Cofre e pasta de dados para abrir o serviço pela fábrica.
fn pastas_do_servico() -> (TempDir, TempDir) {
    let cofre = pasta_temp("cofre-");
    escrever_notas(
        cofre.path(),
        &[
            ("A.md", NOTA_A),
            ("B.md", "# B\n\nNota B com a palavra zumbalafuta.\n"),
            ("pasta/C.md", "Liga [[B]].\n"),
        ],
    );
    std::fs::create_dir_all(cofre.path().join(".obsidian")).unwrap();
    (cofre, pasta_temp("dados-"))
}

#[test]
fn alca_busca_fica_vazia_antes_de_abrir_e_le_depois() {
    let (cofre, dados) = pastas_do_servico();
    let alca = AlcaBusca::nova();
    assert!(!alca.aberta());
    assert!(!alca.pronto());
    assert_eq!(alca.ler(|i| i.notas().count()), None);
    assert!(alca.pasta_cofre().is_none());
    assert!(alca.buscar("zumbalafuta", 10).is_none());

    let fabrica = FabricaBusca {
        alca: Arc::clone(&alca),
    };
    let modulo = fabrica
        .abrir(&contexto(cofre.path(), dados.path()))
        .expect("abrir");
    assert!(alca.aberta());
    assert_eq!(alca.ler(|i| i.notas().count()), Some(3));
    esperar_pronto(&alca);
    assert_eq!(alca.pasta_cofre().as_deref(), Some(cofre.path()));

    let achados = alca.buscar("zumbalafuta", 10).expect("alça aberta");
    assert_eq!(achados[0].caminho, "B.md");
    let resposta = alca
        .executar_tool("find", &json!({"query": "B"}))
        .expect("alça aberta");
    assert!(resposta["content"][0]["text"]
        .as_str()
        .is_some_and(|t| t.contains("B.md")));
    drop(modulo);
}

#[test]
fn alca_busca_limpa_ao_fechar() {
    let (cofre, dados) = pastas_do_servico();
    let alca = AlcaBusca::nova();
    let fabrica = FabricaBusca {
        alca: Arc::clone(&alca),
    };
    let modulo = fabrica
        .abrir(&contexto(cofre.path(), dados.path()))
        .expect("abrir");
    esperar_pronto(&alca);
    assert!(alca.aberta());

    fabrica.fechar();
    assert!(!alca.aberta());
    assert!(!alca.pronto());
    assert_eq!(alca.ler(|i| i.notas().count()), None);
    assert!(alca.pasta_cofre().is_none());
    assert!(alca.buscar("zumbalafuta", 10).is_none());
    assert!(alca.executar_tool("find", &json!({"query": "B"})).is_none());
    drop(modulo);
}
