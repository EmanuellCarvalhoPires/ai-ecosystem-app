//! Testes dos anexos: cópia para a pasta de anexos de um cofre temporário, nomes e limites.

use std::collections::HashSet;
use std::fs;
use std::path::{Path, PathBuf};

use ai_ecosystem_notas::anexos::{
    anexar_arquivo, anexar_bytes, eh_midia, nome_de_anexo_seguro, proximo_nome_livre,
    validar_tamanho, AnexoCriado, LIMITE_ANEXO_BYTES, PASTA_ANEXOS,
};
use ai_ecosystem_notas::erros::ErroNota;
use tempfile::TempDir;

/// Grava um arquivo de teste (criando as pastas) e devolve o caminho.
fn escrever(pasta: &Path, relativo: &str, bytes: &[u8]) -> PathBuf {
    let caminho = pasta.join(relativo);
    if let Some(pai) = caminho.parent() {
        fs::create_dir_all(pai).unwrap();
    }
    fs::write(&caminho, bytes).unwrap();
    caminho
}

/// Nomes dos itens de uma pasta, em ordem.
fn itens(pasta: &Path) -> Vec<String> {
    let mut nomes: Vec<String> = fs::read_dir(pasta)
        .unwrap()
        .map(|item| item.unwrap().file_name().to_string_lossy().into_owned())
        .collect();
    nomes.sort();
    nomes
}

#[test]
fn anexa_arquivo_e_devolve_caminho_relativo() {
    let cofre = TempDir::new().unwrap();
    let fora = TempDir::new().unwrap();
    let origem = escrever(fora.path(), "foto.png", b"\x89PNG bytes");

    let anexo = anexar_arquivo(cofre.path(), &origem).unwrap();

    assert_eq!(
        anexo,
        AnexoCriado {
            caminho: "Anexos/foto.png".to_string(),
            nome: "foto.png".to_string(),
            tamanho: 10,
            eh_midia: true,
        }
    );
    let destino = cofre.path().join(PASTA_ANEXOS).join("foto.png");
    assert_eq!(fs::read(destino).unwrap(), b"\x89PNG bytes");
    // Nenhum temporário sobra e a origem continua no lugar.
    assert_eq!(
        itens(&cofre.path().join(PASTA_ANEXOS)),
        vec!["foto.png".to_string()]
    );
    assert!(origem.exists());
}

#[test]
fn anexo_nao_sobrescreve_e_numera() {
    let cofre = TempDir::new().unwrap();
    let fora = TempDir::new().unwrap();
    escrever(cofre.path(), "Anexos/doc.pdf", b"antigo");
    let origem = escrever(fora.path(), "doc.pdf", b"novo");

    let primeiro = anexar_arquivo(cofre.path(), &origem).unwrap();
    let segundo = anexar_arquivo(cofre.path(), &origem).unwrap();

    assert_eq!(primeiro.caminho, "Anexos/doc 1.pdf");
    assert_eq!(segundo.caminho, "Anexos/doc 2.pdf");
    let anexos = cofre.path().join(PASTA_ANEXOS);
    assert_eq!(fs::read(anexos.join("doc.pdf")).unwrap(), b"antigo");
    assert_eq!(fs::read(anexos.join("doc 1.pdf")).unwrap(), b"novo");
    assert_eq!(fs::read(anexos.join("doc 2.pdf")).unwrap(), b"novo");
    assert_eq!(
        itens(&anexos),
        vec![
            "doc 1.pdf".to_string(),
            "doc 2.pdf".to_string(),
            "doc.pdf".to_string()
        ]
    );
}

#[test]
fn cria_a_pasta_anexos() {
    let cofre = TempDir::new().unwrap();
    let fora = TempDir::new().unwrap();
    let origem = escrever(fora.path(), "planilha.xlsx", b"dados");
    assert!(!cofre.path().join(PASTA_ANEXOS).exists());

    let anexo = anexar_arquivo(cofre.path(), &origem).unwrap();

    assert!(cofre.path().join(PASTA_ANEXOS).is_dir());
    assert_eq!(anexo.caminho, "Anexos/planilha.xlsx");
    assert!(!anexo.eh_midia);
}

#[test]
fn recusa_diretorio_como_origem() {
    let cofre = TempDir::new().unwrap();
    let fora = TempDir::new().unwrap();
    let pasta = fora.path().join("uma pasta");
    fs::create_dir_all(&pasta).unwrap();

    let erro = anexar_arquivo(cofre.path(), &pasta).unwrap_err();

    assert!(matches!(erro, ErroNota::Limite(_)), "{erro:?}");
    assert!(!cofre.path().join(PASTA_ANEXOS).exists());

    let inexistente = fora.path().join("nao-existe.png");
    let erro = anexar_arquivo(cofre.path(), &inexistente).unwrap_err();
    assert!(matches!(erro, ErroNota::Limite(_)), "{erro:?}");
}

#[test]
fn recusa_arquivo_acima_do_limite() {
    assert!(validar_tamanho(0).is_ok());
    assert!(validar_tamanho(LIMITE_ANEXO_BYTES).is_ok());
    let erro = validar_tamanho(LIMITE_ANEXO_BYTES + 1).unwrap_err();
    match erro {
        ErroNota::Limite(mensagem) => assert!(mensagem.contains("200 MB"), "{mensagem}"),
        outro => panic!("erro inesperado: {outro:?}"),
    }
}

#[test]
fn nome_com_caracteres_invalidos_e_saneado() {
    assert_eq!(
        nome_de_anexo_seguro("a<b>c:d\"e/f\\g|h?i*j.png"),
        "a_b_c_d_e_f_g_h_i_j.png"
    );
    assert_eq!(nome_de_anexo_seguro("tab\there\u{1}.txt"), "tab_here_.txt");
    assert_eq!(
        nome_de_anexo_seguro("  relatório final.pdf . "),
        "relatório final.pdf"
    );
    assert_eq!(nome_de_anexo_seguro(".env"), "_env");
    assert_eq!(nome_de_anexo_seguro("  .oculto.txt"), "_oculto.txt");
    assert_eq!(nome_de_anexo_seguro(""), "anexo");
    assert_eq!(nome_de_anexo_seguro(" ... "), "anexo");

    let longo = format!("{}.jpeg", "x".repeat(300));
    let saneado = nome_de_anexo_seguro(&longo);
    assert_eq!(saneado.chars().count(), 200);
    assert!(saneado.ends_with(".jpeg"));
    assert_eq!(saneado, format!("{}.jpeg", "x".repeat(195)));

    let sem_extensao = "é".repeat(250);
    assert_eq!(nome_de_anexo_seguro(&sem_extensao).chars().count(), 200);
}

#[test]
fn nome_com_colchetes_e_cerquilha_e_saneado() {
    assert_eq!(nome_de_anexo_seguro("a [1] #x^y.png"), "a _1_ _x_y.png");
    assert_eq!(nome_de_anexo_seguro("[[nota]].md"), "__nota__.md");
    assert_eq!(nome_de_anexo_seguro("#título^bloco"), "_título_bloco");
}

#[test]
fn nome_reservado_do_windows_ganha_prefixo() {
    assert_eq!(nome_de_anexo_seguro("CON.txt"), "_CON.txt");
    assert_eq!(nome_de_anexo_seguro("nul"), "_nul");
    assert_eq!(nome_de_anexo_seguro("lpt1.png"), "_lpt1.png");
    assert_eq!(nome_de_anexo_seguro("Com9.tar.gz"), "_Com9.tar.gz");
    assert_eq!(nome_de_anexo_seguro("COM10.txt"), "COM10.txt");
    assert_eq!(nome_de_anexo_seguro("console.txt"), "console.txt");
}

#[test]
fn nome_sem_extensao_e_aceito() {
    let cofre = TempDir::new().unwrap();
    let fora = TempDir::new().unwrap();
    let origem = escrever(fora.path(), "LEIAME", b"texto");

    let anexo = anexar_arquivo(cofre.path(), &origem).unwrap();
    let segundo = anexar_arquivo(cofre.path(), &origem).unwrap();

    assert_eq!(anexo.caminho, "Anexos/LEIAME");
    assert_eq!(anexo.nome, "LEIAME");
    assert!(!anexo.eh_midia);
    assert_eq!(segundo.caminho, "Anexos/LEIAME 1");
    assert_eq!(nome_de_anexo_seguro("LEIAME"), "LEIAME");
}

#[test]
fn eh_midia_por_extensao() {
    for nome in [
        "a.png", "a.JPG", "a.jpeg", "a.gif", "a.webp", "a.svg", "a.bmp", "a.avif", "a.mp3",
        "a.wav", "a.ogg", "a.m4a", "a.flac", "a.webm", "a.opus", "a.mp4", "a.MOV", "a.mkv",
        "a.ogv", "a.Pdf",
    ] {
        assert!(eh_midia(nome), "{nome}");
    }
    for nome in ["a.md", "a.txt", "a.xlsx", "png", "_png", "a.png.zip", "a."] {
        assert!(!eh_midia(nome), "{nome}");
    }
}

#[test]
fn proximo_nome_livre_acrescenta_numero() {
    let ocupados: HashSet<&str> = ["foto.png", "foto 1.png", "LEIAME", "a.tar.gz"]
        .into_iter()
        .collect();
    let existe = |nome: &str| ocupados.contains(nome);

    assert_eq!(
        proximo_nome_livre(existe, "nova.png"),
        Some("nova.png".to_string())
    );
    assert_eq!(
        proximo_nome_livre(existe, "foto.png"),
        Some("foto 2.png".to_string())
    );
    assert_eq!(
        proximo_nome_livre(existe, "LEIAME"),
        Some("LEIAME 1".to_string())
    );
    assert_eq!(
        proximo_nome_livre(existe, "a.tar.gz"),
        Some("a.tar 1.gz".to_string())
    );
    assert_eq!(proximo_nome_livre(|_| true, "cheio.png"), None);
}

#[test]
fn anexo_com_origem_dentro_do_cofre_e_copiado() {
    let cofre = TempDir::new().unwrap();
    let origem = escrever(cofre.path(), "Notas/imagem.webp", b"webp");

    let anexo = anexar_arquivo(cofre.path(), &origem).unwrap();

    assert_eq!(anexo.caminho, "Anexos/imagem.webp");
    assert!(anexo.eh_midia);
    assert_eq!(
        fs::read(cofre.path().join("Anexos").join("imagem.webp")).unwrap(),
        b"webp"
    );
    assert_eq!(fs::read(&origem).unwrap(), b"webp");

    // Arquivo dentro de uma pasta oculta do cofre é recusado.
    let oculto = escrever(cofre.path(), ".obsidian/segredo.json", b"{}");
    let erro = anexar_arquivo(cofre.path(), &oculto).unwrap_err();
    assert!(matches!(erro, ErroNota::Limite(_)), "{erro:?}");

    // O próprio arquivo de anexo não é duplicado.
    let ja_anexado = cofre.path().join("Anexos").join("imagem.webp");
    let erro = anexar_arquivo(cofre.path(), &ja_anexado).unwrap_err();
    assert!(matches!(erro, ErroNota::Limite(_)), "{erro:?}");
    assert_eq!(
        itens(&cofre.path().join(PASTA_ANEXOS)),
        vec!["imagem.webp".to_string()]
    );
}

#[test]
fn anexa_bytes_em_memoria_saneando_e_numerando() {
    let cofre = TempDir::new().unwrap();

    let primeiro = anexar_bytes(cofre.path(), "relatório [v1].pdf", b"%PDF-1.7").unwrap();
    let segundo = anexar_bytes(cofre.path(), "relatório [v1].pdf", b"%PDF-1.8").unwrap();

    assert_eq!(primeiro.nome, "relatório _v1_.pdf");
    assert_eq!(primeiro.caminho, "Anexos/relatório _v1_.pdf");
    assert_eq!(primeiro.tamanho, 8);
    assert!(primeiro.eh_midia);

    assert_eq!(segundo.nome, "relatório _v1_ 1.pdf");
    assert_eq!(segundo.caminho, "Anexos/relatório _v1_ 1.pdf");
    assert_eq!(
        fs::read(cofre.path().join(PASTA_ANEXOS).join(&primeiro.nome)).unwrap(),
        b"%PDF-1.7"
    );
    assert_eq!(
        fs::read(cofre.path().join(PASTA_ANEXOS).join(&segundo.nome)).unwrap(),
        b"%PDF-1.8"
    );
}
