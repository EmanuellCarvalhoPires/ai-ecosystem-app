//! Testes das operações de arquivo (renomear, mover, criar pasta e excluir) num cofre temporário.

use std::fs;
use std::path::PathBuf;
use std::time::{Duration, Instant};

use ai_ecosystem_notas::arquivos::{criar_pasta, excluir_para_lixeira, renomear, ArquivoMovido};
use ai_ecosystem_notas::caminho::{normalizar_relativo_arquivo, normalizar_relativo_pasta};
use ai_ecosystem_notas::erros::ErroNota;
use tempfile::TempDir;

/// Grava bytes direto no arquivo do teste.
fn escrever(cofre: &TempDir, relativo: &str, bytes: &[u8]) -> PathBuf {
    let caminho = cofre.path().join(relativo);
    if let Some(pai) = caminho.parent() {
        fs::create_dir_all(pai).unwrap();
    }
    fs::write(&caminho, bytes).unwrap();
    caminho
}

fn ler(cofre: &TempDir, relativo: &str) -> Vec<u8> {
    fs::read(cofre.path().join(relativo)).unwrap()
}

fn existe(cofre: &TempDir, relativo: &str) -> bool {
    cofre.path().join(relativo).exists()
}

#[test]
fn caminho_de_arquivo_aceita_qualquer_extensao() {
    assert_eq!(
        normalizar_relativo_arquivo("Pasta\\img.png").unwrap(),
        "Pasta/img.png"
    );
    assert_eq!(
        normalizar_relativo_arquivo("Quadro.canvas").unwrap(),
        "Quadro.canvas"
    );
    assert_eq!(normalizar_relativo_arquivo("Nota.MD").unwrap(), "Nota.MD");
    assert_eq!(
        normalizar_relativo_arquivo("./Versão 2.0 final.pdf").unwrap(),
        "Versão 2.0 final.pdf"
    );
    assert_eq!(normalizar_relativo_pasta("Pasta/Sub").unwrap(), "Pasta/Sub");
}

#[test]
fn caminho_de_arquivo_exige_extensao() {
    match normalizar_relativo_arquivo("Pasta/sem_extensao") {
        Err(ErroNota::CaminhoInvalido(motivo)) => {
            assert_eq!(motivo, "o arquivo precisa ter extensão")
        }
        outro => panic!("esperava CaminhoInvalido, veio {outro:?}"),
    }
    assert!(matches!(
        normalizar_relativo_arquivo("Pasta/.oculto"),
        Err(ErroNota::CaminhoInvalido(_))
    ));
    assert!(matches!(
        normalizar_relativo_arquivo("../fora.md"),
        Err(ErroNota::CaminhoInvalido(_))
    ));
    assert!(matches!(
        normalizar_relativo_pasta(""),
        Err(ErroNota::CaminhoInvalido(_))
    ));
}

#[test]
fn renomear_arquivo_atualiza_links_nas_outras_notas() {
    let cofre = TempDir::new().unwrap();
    escrever(&cofre, "A.md", b"veja [[B]] e [[B|apelido]]\n");
    escrever(&cofre, "B.md", b"texto de B\n");
    escrever(&cofre, "C.md", b"nada [[A]]\n");

    let rel = renomear(cofre.path(), "B.md", "Pasta/D.md").unwrap();

    assert_eq!(rel.de, "B.md");
    assert_eq!(rel.para, "Pasta/D.md");
    assert!(!rel.eh_pasta);
    assert_eq!(
        rel.movidos,
        vec![ArquivoMovido {
            de: "B.md".into(),
            para: "Pasta/D.md".into()
        }]
    );
    assert_eq!(rel.links_atualizados, 2);
    assert_eq!(rel.notas_atualizadas, vec!["A.md".to_string()]);
    assert!(rel.notas_com_conflito.is_empty());
    assert!(rel.notas_com_erro.is_empty());
    assert_eq!(ler(&cofre, "A.md"), b"veja [[D]] e [[D|apelido]]\n");
    assert_eq!(ler(&cofre, "Pasta/D.md"), b"texto de B\n");
    assert_eq!(ler(&cofre, "C.md"), b"nada [[A]]\n");
    assert!(!existe(&cofre, "B.md"));
}

#[test]
fn renomear_pasta_move_tudo_e_atualiza_links() {
    let cofre = TempDir::new().unwrap();
    escrever(
        &cofre,
        "A.md",
        b"[[B]] ![[img.png]] [[P/B]] [x](P/B.md)\r\n",
    );
    escrever(&cofre, "P/B.md", b"[[A]] e [[P/img.png]]");
    escrever(&cofre, "P/img.png", b"\x89PNG");

    let rel = renomear(cofre.path(), "P", "Q/R").unwrap();

    assert!(rel.eh_pasta);
    assert_eq!(
        rel.movidos,
        vec![
            ArquivoMovido {
                de: "P/B.md".into(),
                para: "Q/R/B.md".into()
            },
            ArquivoMovido {
                de: "P/img.png".into(),
                para: "Q/R/img.png".into()
            },
        ]
    );
    assert_eq!(
        ler(&cofre, "A.md"),
        b"[[B]] ![[img.png]] [[Q/R/B]] [x](Q/R/B.md)\r\n"
    );
    assert_eq!(ler(&cofre, "Q/R/B.md"), b"[[A]] e [[Q/R/img.png]]");
    assert_eq!(ler(&cofre, "Q/R/img.png"), b"\x89PNG");
    assert!(!existe(&cofre, "P"));
    assert_eq!(rel.links_atualizados, 3);
    assert_eq!(
        rel.notas_atualizadas,
        vec!["A.md".to_string(), "Q/R/B.md".to_string()]
    );
}

#[test]
fn mover_pasta_para_dentro_dela_e_recusado() {
    let cofre = TempDir::new().unwrap();
    escrever(&cofre, "P/B.md", b"x");
    for destino in ["P/Sub", "P"] {
        match renomear(cofre.path(), "P", destino) {
            Err(ErroNota::OperacaoInvalida(m)) => {
                assert_eq!(m, "Uma pasta não pode ser movida para dentro dela mesma.")
            }
            outro => panic!("esperava OperacaoInvalida, veio {outro:?}"),
        }
    }
    assert!(existe(&cofre, "P/B.md"));
}

#[test]
fn renomear_para_destino_existente_e_recusado() {
    let cofre = TempDir::new().unwrap();
    escrever(&cofre, "B.md", b"b");
    escrever(&cofre, "D.md", b"d");
    match renomear(cofre.path(), "B.md", "D.md") {
        Err(ErroNota::DestinoJaExiste(c)) => assert_eq!(c, "D.md"),
        outro => panic!("esperava DestinoJaExiste, veio {outro:?}"),
    }
    assert!(matches!(
        renomear(cofre.path(), "nao-existe.md", "E.md"),
        Err(ErroNota::ArquivoNaoExiste(_))
    ));
    assert_eq!(ler(&cofre, "B.md"), b"b");
    assert_eq!(ler(&cofre, "D.md"), b"d");
}

#[test]
fn renomear_so_maiusculas_e_permitido() {
    let cofre = TempDir::new().unwrap();
    escrever(&cofre, "nota.md", b"conteudo");
    escrever(&cofre, "A.md", b"[[nota]]");

    let rel = renomear(cofre.path(), "nota.md", "Nota.md").unwrap();

    assert_eq!(rel.para, "Nota.md");
    let nomes: Vec<String> = fs::read_dir(cofre.path())
        .unwrap()
        .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
        .collect();
    assert!(nomes.contains(&"Nota.md".to_string()));
    assert!(!nomes.contains(&"nota.md".to_string()));
    assert_eq!(ler(&cofre, "Nota.md"), b"conteudo");
    assert_eq!(ler(&cofre, "A.md"), b"[[Nota]]");
}

#[test]
fn renomear_mudando_extensao_e_recusado() {
    let cofre = TempDir::new().unwrap();
    escrever(&cofre, "B.md", b"b");
    match renomear(cofre.path(), "B.md", "B.txt") {
        Err(ErroNota::OperacaoInvalida(m)) => {
            assert_eq!(m, "A extensão do arquivo não pode mudar ao renomear.")
        }
        outro => panic!("esperava OperacaoInvalida, veio {outro:?}"),
    }
    match renomear(cofre.path(), "B.md", "B.md") {
        Err(ErroNota::OperacaoInvalida(m)) => assert_eq!(m, "O nome novo é igual ao atual."),
        outro => panic!("esperava OperacaoInvalida, veio {outro:?}"),
    }
    assert!(existe(&cofre, "B.md"));
}

#[test]
fn nota_alterada_no_meio_vai_para_conflito() {
    // A renomeação não tem ponto de parada: uma thread espera a primeira nota ser regravada e
    // então grava direto a última nota do plano. Com muitas notas no caminho a thread chega
    // antes; se perder a corrida, a tentativa se repete num cofre novo.
    const NOTAS: usize = 300;
    for _ in 0..5 {
        let cofre = TempDir::new().unwrap();
        escrever(&cofre, "B.md", b"alvo");
        for i in 0..NOTAS {
            escrever(&cofre, &format!("n{i:03}.md"), b"[[B]]");
        }
        escrever(&cofre, "zzz.md", b"[[B]] original");

        let primeira = cofre.path().join("n000.md");
        let ultima = cofre.path().join("zzz.md");
        let vigia = std::thread::spawn(move || {
            let limite = Instant::now() + Duration::from_secs(30);
            while Instant::now() < limite {
                let mudou = fs::read(&primeira).map(|b| b == b"[[C]]").unwrap_or(false);
                if mudou {
                    while Instant::now() < limite {
                        if fs::write(&ultima, b"[[B]] mudou no meio").is_ok() {
                            return true;
                        }
                    }
                    return false;
                }
                std::thread::yield_now();
            }
            false
        });

        let rel = renomear(cofre.path(), "B.md", "C.md").unwrap();
        assert!(vigia.join().unwrap(), "a thread não conseguiu gravar");

        if rel.notas_com_conflito == vec!["zzz.md".to_string()] {
            assert_eq!(ler(&cofre, "zzz.md"), b"[[B]] mudou no meio");
            assert!(!rel.notas_atualizadas.contains(&"zzz.md".to_string()));
            assert_eq!(rel.notas_atualizadas.len(), NOTAS);
            assert_eq!(rel.links_atualizados, NOTAS);
            assert!(rel.notas_com_erro.is_empty());
            return;
        }
    }
    panic!("a gravação externa nunca chegou antes da renomeação");
}

#[test]
fn nota_com_utf8_invalido_vai_para_erro() {
    let cofre = TempDir::new().unwrap();
    escrever(&cofre, "A.md", b"[[B]]");
    escrever(&cofre, "B.md", b"b");
    escrever(&cofre, "X.md", b"[[B]] \xff\xfe invalido");

    let rel = renomear(cofre.path(), "B.md", "C.md").unwrap();

    assert_eq!(rel.notas_com_erro, vec!["X.md".to_string()]);
    assert_eq!(rel.notas_atualizadas, vec!["A.md".to_string()]);
    assert_eq!(ler(&cofre, "X.md"), b"[[B]] \xff\xfe invalido");
    assert_eq!(ler(&cofre, "A.md"), b"[[C]]");
}

#[test]
fn criar_pasta_cria_e_recusa_repetida() {
    let cofre = TempDir::new().unwrap();
    assert_eq!(criar_pasta(cofre.path(), "P\\Sub").unwrap(), "P/Sub");
    assert!(cofre.path().join("P").join("Sub").is_dir());
    match criar_pasta(cofre.path(), "P/Sub") {
        Err(ErroNota::DestinoJaExiste(c)) => assert_eq!(c, "P/Sub"),
        outro => panic!("esperava DestinoJaExiste, veio {outro:?}"),
    }
    escrever(&cofre, "arquivo.md", b"x");
    assert!(matches!(
        criar_pasta(cofre.path(), "arquivo.md"),
        Err(ErroNota::DestinoJaExiste(_))
    ));
    assert!(matches!(
        criar_pasta(cofre.path(), ".obsidian/x"),
        Err(ErroNota::CaminhoInvalido(_))
    ));
}

#[test]
fn excluir_move_para_a_lixeira_com_sufixo() {
    let cofre = TempDir::new().unwrap();
    escrever(&cofre, "Pasta/a.md", b"um");
    assert_eq!(
        excluir_para_lixeira(cofre.path(), "Pasta/a.md").unwrap(),
        ".trash/a.md"
    );
    escrever(&cofre, "a.md", b"dois");
    assert_eq!(
        excluir_para_lixeira(cofre.path(), "a.md").unwrap(),
        ".trash/a 1.md"
    );
    escrever(&cofre, "Outra/a.md", b"tres");
    assert_eq!(
        excluir_para_lixeira(cofre.path(), "Outra/a.md").unwrap(),
        ".trash/a 2.md"
    );
    assert_eq!(ler(&cofre, ".trash/a.md"), b"um");
    assert_eq!(ler(&cofre, ".trash/a 1.md"), b"dois");
    assert_eq!(ler(&cofre, ".trash/a 2.md"), b"tres");
    assert!(!existe(&cofre, "a.md"));

    // Pasta inteira, com o mesmo nome de uma pasta já na lixeira.
    escrever(&cofre, "Pasta/b.md", b"b");
    fs::create_dir_all(cofre.path().join(".trash").join("Pasta")).unwrap();
    assert_eq!(
        excluir_para_lixeira(cofre.path(), "Pasta").unwrap(),
        ".trash/Pasta 1"
    );
    assert_eq!(ler(&cofre, ".trash/Pasta 1/b.md"), b"b");
    assert!(!existe(&cofre, "Pasta"));

    assert!(matches!(
        excluir_para_lixeira(cofre.path(), "nao-existe.md"),
        Err(ErroNota::ArquivoNaoExiste(_))
    ));
}

#[test]
fn renomear_em_cofre_maior_usa_caminho_paralelo_e_mantem_links_codificados() {
    let cofre = TempDir::new().unwrap();
    for i in 0..80 {
        escrever(
            &cofre,
            &format!("Ruido/N{i:03}.md"),
            format!("Nota sem relação [[Outra]] e C:\\Users\\Teste\\{i}\n").as_bytes(),
        );
    }
    escrever(&cofre, "Alvo-2.md", b"alvo\n");
    escrever(&cofre, "RefWiki.md", b"veja [[Alvo-2]]\n");
    escrever(&cofre, "RefEscapado.md", b"veja [x](Alvo\\-2.md)\n");
    escrever(&cofre, "RefPct.md", b"veja [x](Alvo%2D2.md)\n");

    let rel = renomear(cofre.path(), "Alvo-2.md", "Destino/Novo-2.md").unwrap();

    assert_eq!(
        rel.notas_atualizadas,
        vec![
            "RefEscapado.md".to_string(),
            "RefPct.md".to_string(),
            "RefWiki.md".to_string(),
        ]
    );
    assert_eq!(ler(&cofre, "RefWiki.md"), b"veja [[Novo-2]]\n");
    assert_eq!(
        ler(&cofre, "RefEscapado.md"),
        b"veja [x](Destino/Novo-2.md)\n"
    );
    assert_eq!(ler(&cofre, "RefPct.md"), b"veja [x](Destino/Novo-2.md)\n");
}
