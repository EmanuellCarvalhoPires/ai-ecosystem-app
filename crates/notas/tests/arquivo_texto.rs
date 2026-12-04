//! Testes de leitura, gravação e criação de arquivos de texto do cofre que não são Markdown.

use std::fs;

use ai_ecosystem_notas::arquivo_texto::{
    criar_arquivo_texto, ler_arquivo_texto, salvar_arquivo_texto,
};
use ai_ecosystem_notas::erros::ErroNota;
use ai_ecosystem_notas::nota::{FimDeLinha, ResultadoSalvar};
use tempfile::TempDir;

const CANVAS: &str = "{\n\t\"nodes\":[],\n\t\"edges\":[]\n}";
const BASE_REAL: &str = "views:\n  - type: table\n    name: Visualizaçao padrão\n";

#[test]
fn le_canvas_com_tabs_sem_fim_de_linha_final() {
    let cofre = TempDir::new().unwrap();
    fs::write(cofre.path().join("a.canvas"), CANVAS).unwrap();
    let lido = ler_arquivo_texto(cofre.path(), "a.canvas").unwrap();
    assert_eq!(lido.caminho, "a.canvas");
    assert_eq!(lido.texto, CANVAS);
    assert_eq!(lido.fim_de_linha, FimDeLinha::Lf);
    assert!(!lido.bom);
    assert!(!lido.somente_leitura);
    assert_eq!(lido.tamanho, CANVAS.len() as u64);
}

#[test]
fn salvar_canvas_preserva_bytes() {
    let cofre = TempDir::new().unwrap();
    let real = cofre.path().join("Telas/a.canvas");
    fs::create_dir_all(real.parent().unwrap()).unwrap();
    fs::write(&real, CANVAS).unwrap();
    let lido = ler_arquivo_texto(cofre.path(), "Telas/a.canvas").unwrap();
    let resultado = salvar_arquivo_texto(
        cofre.path(),
        "Telas/a.canvas",
        &lido.texto,
        lido.fim_de_linha,
        lido.bom,
        &lido.versao,
    )
    .unwrap();
    assert!(matches!(resultado, ResultadoSalvar::Gravado { .. }));
    assert_eq!(fs::read(&real).unwrap(), CANVAS.as_bytes());
}

#[test]
fn extensao_fora_da_lista_e_recusada() {
    let cofre = TempDir::new().unwrap();
    fs::write(cofre.path().join("x.exe"), "oi\n").unwrap();
    fs::write(cofre.path().join("x.docx"), "oi\n").unwrap();
    for caminho in ["x.exe", "x.docx"] {
        let erro = ler_arquivo_texto(cofre.path(), caminho).unwrap_err();
        assert!(
            matches!(erro, ErroNota::CaminhoInvalido(_)),
            "{caminho}: {erro:?}"
        );
        let erro = salvar_arquivo_texto(cofre.path(), caminho, "x", FimDeLinha::Lf, false, "v")
            .unwrap_err();
        assert!(matches!(erro, ErroNota::CaminhoInvalido(_)));
    }
}

#[test]
fn json_com_crlf_e_bom_mantem_os_bytes_ao_salvar() {
    let cofre = TempDir::new().unwrap();
    let real = cofre.path().join("dados.json");
    let original = b"\xEF\xBB\xBF{\r\n  \"a\": 1\r\n}\r\n";
    fs::write(&real, original).unwrap();
    let lido = ler_arquivo_texto(cofre.path(), "dados.json").unwrap();
    assert_eq!(lido.fim_de_linha, FimDeLinha::Crlf);
    assert!(lido.bom);
    // Sem alteração: os bytes se mantêm.
    let resultado = salvar_arquivo_texto(
        cofre.path(),
        "dados.json",
        &lido.texto,
        lido.fim_de_linha,
        lido.bom,
        &lido.versao,
    )
    .unwrap();
    assert!(matches!(resultado, ResultadoSalvar::Gravado { .. }));
    assert_eq!(fs::read(&real).unwrap(), original);
    // Com alteração: BOM e CRLF continuam.
    let lido = ler_arquivo_texto(cofre.path(), "dados.json").unwrap();
    let novo = lido.texto.replace('1', "2");
    let resultado = salvar_arquivo_texto(
        cofre.path(),
        "dados.json",
        &novo,
        lido.fim_de_linha,
        lido.bom,
        &lido.versao,
    )
    .unwrap();
    assert!(matches!(resultado, ResultadoSalvar::Gravado { .. }));
    assert_eq!(
        fs::read(&real).unwrap(),
        b"\xEF\xBB\xBF{\r\n  \"a\": 2\r\n}\r\n"
    );
}

#[test]
fn txt_e_csv_e_html_sao_aceitos() {
    let cofre = TempDir::new().unwrap();
    for caminho in [
        "a.txt", "a.csv", "a.json", "a.jsonl", "a.html", "a.htm", "B.TXT",
    ] {
        fs::write(cofre.path().join(caminho), "oi\n").unwrap();
        let lido = ler_arquivo_texto(cofre.path(), caminho).unwrap();
        assert_eq!(lido.texto, "oi\n", "{caminho}");
    }
}

#[test]
fn base_com_lf_ida_e_volta() {
    let cofre = TempDir::new().unwrap();
    let real = cofre.path().join("Minha.base");
    fs::write(&real, BASE_REAL).unwrap();
    let lido = ler_arquivo_texto(cofre.path(), "Minha.base").unwrap();
    assert_eq!(lido.texto, BASE_REAL);
    assert_eq!(lido.fim_de_linha, FimDeLinha::Lf);
    assert!(!lido.bom);
    let resultado = salvar_arquivo_texto(
        cofre.path(),
        "Minha.base",
        &lido.texto,
        lido.fim_de_linha,
        lido.bom,
        &lido.versao,
    )
    .unwrap();
    assert!(matches!(resultado, ResultadoSalvar::Gravado { .. }));
    assert_eq!(fs::read(&real).unwrap(), BASE_REAL.as_bytes());
}

#[test]
fn conflito_de_versao() {
    let cofre = TempDir::new().unwrap();
    let real = cofre.path().join("a.canvas");
    fs::write(&real, CANVAS).unwrap();
    let lido = ler_arquivo_texto(cofre.path(), "a.canvas").unwrap();
    fs::write(&real, "{\"nodes\":[]}").unwrap();
    let resultado = salvar_arquivo_texto(
        cofre.path(),
        "a.canvas",
        "{}",
        lido.fim_de_linha,
        lido.bom,
        &lido.versao,
    )
    .unwrap();
    assert!(matches!(resultado, ResultadoSalvar::Conflito { .. }));
    assert_eq!(fs::read(&real).unwrap(), b"{\"nodes\":[]}");
}

#[test]
fn criar_arquivo_texto_nao_sobrescreve() {
    let cofre = TempDir::new().unwrap();
    let criado = criar_arquivo_texto(cofre.path(), "novo.canvas", "{}").unwrap();
    assert_eq!(criado.texto, "{}");
    let erro = criar_arquivo_texto(cofre.path(), "novo.canvas", "{\"nodes\":[]}").unwrap_err();
    assert!(matches!(erro, ErroNota::JaExiste(_)), "{erro:?}");
    assert_eq!(fs::read(cofre.path().join("novo.canvas")).unwrap(), b"{}");
}

#[test]
fn criar_arquivo_texto_cria_pastas_e_recusa_extensao() {
    let cofre = TempDir::new().unwrap();
    let criado = criar_arquivo_texto(cofre.path(), "a/b/novo.canvas", "{}").unwrap();
    assert_eq!(criado.caminho, "a/b/novo.canvas");
    assert!(cofre.path().join("a/b/novo.canvas").is_file());

    let erro = criar_arquivo_texto(cofre.path(), "a/novo.exe", "x").unwrap_err();
    assert!(matches!(erro, ErroNota::CaminhoInvalido(_)), "{erro:?}");
    assert!(!cofre.path().join("a/novo.exe").exists());

    let erro = criar_arquivo_texto(cofre.path(), "a/crlf.canvas", "a\r\nb").unwrap_err();
    assert!(matches!(erro, ErroNota::TextoInvalido(_)), "{erro:?}");
    assert!(!cofre.path().join("a/crlf.canvas").exists());
}
