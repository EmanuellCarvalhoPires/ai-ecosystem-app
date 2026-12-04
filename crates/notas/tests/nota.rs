//! Testes de leitura, versão, gravação e criação de notas num cofre temporário.

use std::fs;
use std::path::PathBuf;

use ai_ecosystem_core::escrita::Versao;
use ai_ecosystem_notas::caminho::normalizar_relativo;
use ai_ecosystem_notas::erros::ErroNota;
use ai_ecosystem_notas::nota::{
    criar_nota, criar_nota_sem_titulo, ler_nota, normalizar_fim_de_linha, salvar_nota, versao_nota,
    FimDeLinha, ResultadoSalvar,
};
use ai_ecosystem_notas::TAMANHO_MAXIMO_BYTES;
use tempfile::TempDir;

/// Grava bytes direto no arquivo do teste, simulando uma mudança externa.
fn escrever(cofre: &TempDir, relativo: &str, bytes: &[u8]) -> PathBuf {
    let caminho = cofre.path().join(relativo);
    if let Some(pai) = caminho.parent() {
        fs::create_dir_all(pai).unwrap();
    }
    fs::write(&caminho, bytes).unwrap();
    caminho
}

fn hash(texto: &str) -> String {
    Versao::de_texto(texto).hash
}

#[test]
fn ler_nota_lf_devolve_texto_e_versao() {
    let cofre = TempDir::new().unwrap();
    escrever(&cofre, "a.md", b"ola\nmundo\n");
    let nota = ler_nota(cofre.path(), "a.md").unwrap();
    assert_eq!(nota.caminho, "a.md");
    assert_eq!(nota.texto, "ola\nmundo\n");
    assert_eq!(nota.fim_de_linha, FimDeLinha::Lf);
    assert!(!nota.bom);
    assert_eq!(nota.versao, hash("ola\nmundo\n"));
    assert_eq!(nota.tamanho, 10);
    assert!(nota.mtime_ms > 0);
    assert!(!nota.somente_leitura);
    assert_eq!(nota.motivo_somente_leitura, None);
}

#[test]
fn ler_nota_crlf_normaliza_e_marca_crlf() {
    let cofre = TempDir::new().unwrap();
    escrever(&cofre, "a.md", b"um\r\ndois\r\n");
    let nota = ler_nota(cofre.path(), "a.md").unwrap();
    assert_eq!(nota.texto, "um\ndois\n");
    assert_eq!(nota.fim_de_linha, FimDeLinha::Crlf);
    assert_eq!(nota.versao, hash("um\r\ndois\r\n"));
    assert_eq!(nota.tamanho, 10);
    assert!(!nota.somente_leitura);
}

#[test]
fn salvar_nota_crlf_restaura_os_bytes_originais() {
    let cofre = TempDir::new().unwrap();
    let original = b"um\r\ndois\r\n";
    let arquivo = escrever(&cofre, "a.md", original);
    let nota = ler_nota(cofre.path(), "a.md").unwrap();
    let resultado = salvar_nota(
        cofre.path(),
        "a.md",
        &nota.texto,
        nota.fim_de_linha,
        nota.bom,
        &nota.versao,
    )
    .unwrap();
    assert!(matches!(resultado, ResultadoSalvar::Gravado { .. }));
    assert_eq!(fs::read(&arquivo).unwrap(), original);

    let resultado = salvar_nota(
        cofre.path(),
        "a.md",
        "um\ndois\ntres\n",
        FimDeLinha::Crlf,
        false,
        &nota.versao,
    )
    .unwrap();
    assert!(matches!(resultado, ResultadoSalvar::Gravado { .. }));
    assert_eq!(fs::read(&arquivo).unwrap(), b"um\r\ndois\r\ntres\r\n");
}

#[test]
fn ler_nota_com_bom_marca_bom() {
    let cofre = TempDir::new().unwrap();
    escrever(&cofre, "a.md", b"\xEF\xBB\xBFola\n");
    let nota = ler_nota(cofre.path(), "a.md").unwrap();
    assert!(nota.bom);
    assert_eq!(nota.texto, "ola\n");
    assert_eq!(nota.fim_de_linha, FimDeLinha::Lf);
    assert_eq!(nota.versao, hash("\u{feff}ola\n"));
    assert_eq!(nota.tamanho, 7);
}

#[test]
fn salvar_nota_com_bom_mantem_o_bom() {
    let cofre = TempDir::new().unwrap();
    let arquivo = escrever(&cofre, "a.md", b"\xEF\xBB\xBFola\n");
    let nota = ler_nota(cofre.path(), "a.md").unwrap();
    let resultado = salvar_nota(
        cofre.path(),
        "a.md",
        "ola\nnovo\n",
        nota.fim_de_linha,
        nota.bom,
        &nota.versao,
    )
    .unwrap();
    assert!(matches!(resultado, ResultadoSalvar::Gravado { .. }));
    assert_eq!(fs::read(&arquivo).unwrap(), b"\xEF\xBB\xBFola\nnovo\n");
}

#[test]
fn ler_nota_misto_vem_somente_leitura() {
    let cofre = TempDir::new().unwrap();
    escrever(&cofre, "a.md", b"um\r\ndois\ntres\n");
    let nota = ler_nota(cofre.path(), "a.md").unwrap();
    assert_eq!(nota.fim_de_linha, FimDeLinha::Misto);
    assert!(nota.somente_leitura);
    assert_eq!(
        nota.motivo_somente_leitura.as_deref(),
        Some("Esta nota mistura dois formatos de quebra de linha (LF e CRLF). Normalize o fim de linha para editar.")
    );
    assert_eq!(nota.texto, "um\r\ndois\ntres\n");

    // Um \r solto também conta como misto.
    escrever(&cofre, "b.md", b"um\rdois\n");
    let nota = ler_nota(cofre.path(), "b.md").unwrap();
    assert_eq!(nota.fim_de_linha, FimDeLinha::Misto);
    assert!(nota.somente_leitura);
}

#[test]
fn normalizar_fim_de_linha_converte_misto_e_libera_edicao() {
    let cofre = TempDir::new().unwrap();
    let arquivo = escrever(&cofre, "a.md", b"\xEF\xBB\xBFum\r\ndois\ntres\rquatro\n");
    let nota = ler_nota(cofre.path(), "a.md").unwrap();
    assert!(nota.somente_leitura);
    assert_eq!(nota.fim_de_linha, FimDeLinha::Misto);

    // Recusa normalizar para Misto.
    assert!(
        normalizar_fim_de_linha(cofre.path(), "a.md", FimDeLinha::Misto, &nota.versao).is_err()
    );

    // Normaliza para LF preservando BOM.
    let normalizada =
        normalizar_fim_de_linha(cofre.path(), "a.md", FimDeLinha::Lf, &nota.versao).unwrap();
    assert!(!normalizada.somente_leitura);
    assert_eq!(normalizada.fim_de_linha, FimDeLinha::Lf);
    assert!(normalizada.bom);
    assert_eq!(normalizada.texto, "um\ndois\ntres\nquatro\n");
    assert_eq!(
        fs::read(&arquivo).unwrap(),
        b"\xEF\xBB\xBFum\ndois\ntres\nquatro\n"
    );

    // Versão antiga é recusada.
    assert!(normalizar_fim_de_linha(cofre.path(), "a.md", FimDeLinha::Crlf, &nota.versao).is_err());
}

#[test]
fn salvar_nota_misto_da_somente_leitura() {
    let cofre = TempDir::new().unwrap();
    let original = b"um\r\ndois\ntres\n";
    let arquivo = escrever(&cofre, "a.md", original);
    let nota = ler_nota(cofre.path(), "a.md").unwrap();
    let erro = salvar_nota(
        cofre.path(),
        "a.md",
        "qualquer\n",
        FimDeLinha::Misto,
        false,
        &nota.versao,
    )
    .unwrap_err();
    assert!(matches!(erro, ErroNota::SomenteLeitura(_)));
    assert_eq!(fs::read(&arquivo).unwrap(), original);
}

#[test]
fn salvar_nota_com_versao_antiga_da_conflito_e_nao_grava() {
    let cofre = TempDir::new().unwrap();
    let arquivo = escrever(&cofre, "a.md", b"versao um\n");
    let nota = ler_nota(cofre.path(), "a.md").unwrap();

    fs::write(&arquivo, b"mudou por fora\n").unwrap();

    let resultado = salvar_nota(
        cofre.path(),
        "a.md",
        "minha edicao\n",
        nota.fim_de_linha,
        nota.bom,
        &nota.versao,
    )
    .unwrap();
    assert_eq!(
        resultado,
        ResultadoSalvar::Conflito {
            versao_disco: Some(hash("mudou por fora\n"))
        }
    );
    assert_eq!(fs::read(&arquivo).unwrap(), b"mudou por fora\n");

    // Arquivo que sumiu: conflito sem versão do disco.
    fs::remove_file(&arquivo).unwrap();
    let resultado = salvar_nota(
        cofre.path(),
        "a.md",
        "minha edicao\n",
        nota.fim_de_linha,
        nota.bom,
        &nota.versao,
    )
    .unwrap();
    assert_eq!(resultado, ResultadoSalvar::Conflito { versao_disco: None });
    assert!(!arquivo.exists());
}

#[test]
fn salvar_nota_devolve_versao_igual_a_leitura_seguinte() {
    let cofre = TempDir::new().unwrap();
    escrever(&cofre, "a.md", b"\xEF\xBB\xBFum\r\ndois\r\n");
    let nota = ler_nota(cofre.path(), "a.md").unwrap();
    let resultado = salvar_nota(
        cofre.path(),
        "a.md",
        "um\ndois\ntres\n",
        nota.fim_de_linha,
        nota.bom,
        &nota.versao,
    )
    .unwrap();
    let ResultadoSalvar::Gravado { versao, mtime_ms } = resultado else {
        panic!("era esperado Gravado");
    };
    let seguinte = ler_nota(cofre.path(), "a.md").unwrap();
    assert_eq!(seguinte.versao, versao);
    assert_eq!(seguinte.mtime_ms, mtime_ms);
    assert_eq!(seguinte.texto, "um\ndois\ntres\n");
    assert!(seguinte.bom);
    assert_eq!(seguinte.fim_de_linha, FimDeLinha::Crlf);
}

#[test]
fn salvar_nota_recusa_texto_com_retorno_de_carro() {
    let cofre = TempDir::new().unwrap();
    let arquivo = escrever(&cofre, "a.md", b"ola\n");
    let nota = ler_nota(cofre.path(), "a.md").unwrap();
    let erro = salvar_nota(
        cofre.path(),
        "a.md",
        "um\r\ndois\n",
        FimDeLinha::Lf,
        false,
        &nota.versao,
    )
    .unwrap_err();
    assert!(matches!(erro, ErroNota::TextoInvalido(_)));
    assert_eq!(fs::read(&arquivo).unwrap(), b"ola\n");
}

#[test]
fn caminhos_invalidos_sao_recusados() {
    let cofre = TempDir::new().unwrap();
    escrever(&cofre, "x.md", b"x\n");
    for caminho in [
        "../fora.md",
        "C:\\x.md",
        "/x.md",
        ".obsidian/x.md",
        "pasta/.oculta/x.md",
        "x.txt",
        "a:b.md",
        "",
        "a//b.md",
    ] {
        assert!(
            matches!(
                normalizar_relativo(caminho),
                Err(ErroNota::CaminhoInvalido(_))
            ),
            "deveria recusar {caminho:?}"
        );
        assert!(
            matches!(
                ler_nota(cofre.path(), caminho),
                Err(ErroNota::CaminhoInvalido(_))
            ),
            "ler_nota deveria recusar {caminho:?}"
        );
        assert!(
            salvar_nota(cofre.path(), caminho, "x\n", FimDeLinha::Lf, false, "h").is_err(),
            "salvar_nota deveria recusar {caminho:?}"
        );
        assert!(
            criar_nota(cofre.path(), caminho, "x\n").is_err(),
            "criar_nota deveria recusar {caminho:?}"
        );
        assert!(
            versao_nota(cofre.path(), caminho).is_err(),
            "versao_nota deveria recusar {caminho:?}"
        );
    }
    for caminho in [
        ".md",
        "a/.md",
        "a /x.md",
        "a./x.md",
        "a<b.md",
        "a\0b.md",
        "a\u{1}b.md",
    ] {
        assert!(
            matches!(
                normalizar_relativo(caminho),
                Err(ErroNota::CaminhoInvalido(_))
            ),
            "deveria recusar {caminho:?}"
        );
    }
    let longo = format!("{}.md", "a".repeat(400));
    assert!(normalizar_relativo(&longo).is_err());
    assert_eq!(
        normalizar_relativo("  ./Pasta/Nota.MD ").unwrap(),
        "Pasta/Nota.MD"
    );
}

#[test]
fn nomes_reservados_do_windows_sao_recusados() {
    for caminho in [
        "con.md",
        "CON.md",
        "pasta/Nul.md",
        "Com1.md",
        "aux/x.md",
        "lpt9.md",
        "prn.md",
        "com9.md",
        "LPT1.md",
        "con.backup.md",
        "a/b/Aux/c.md",
        "con .md",
    ] {
        match normalizar_relativo(caminho) {
            Err(ErroNota::CaminhoInvalido(motivo)) => {
                assert!(motivo.contains("reservado"), "motivo: {motivo}")
            }
            outro => panic!("deveria recusar {caminho:?}, veio {outro:?}"),
        }
    }
}

#[test]
fn nomes_parecidos_com_reservados_sao_aceitos() {
    for caminho in [
        "console.md",
        "Conta.md",
        "com10.md",
        "comunicado.md",
        "com0.md",
        "lpt0.md",
        "auxiliar/x.md",
        "pasta/nulo.md",
        "prn1.md",
    ] {
        assert_eq!(normalizar_relativo(caminho).unwrap(), caminho);
    }
}

#[test]
fn barra_invertida_vira_barra() {
    let cofre = TempDir::new().unwrap();
    escrever(&cofre, "pasta/x.md", b"ola\n");
    assert_eq!(normalizar_relativo("pasta\\x.md").unwrap(), "pasta/x.md");
    let nota = ler_nota(cofre.path(), "pasta\\x.md").unwrap();
    assert_eq!(nota.caminho, "pasta/x.md");
    assert_eq!(nota.texto, "ola\n");
}

#[test]
fn criar_nota_nao_sobrescreve() {
    let cofre = TempDir::new().unwrap();
    let arquivo = escrever(&cofre, "a.md", b"original\n");
    let erro = criar_nota(cofre.path(), "a.md", "outro\n").unwrap_err();
    assert!(matches!(erro, ErroNota::JaExiste(_)));
    assert_eq!(fs::read(&arquivo).unwrap(), b"original\n");

    let erro = criar_nota(cofre.path(), "b.md", "um\r\ndois\n").unwrap_err();
    assert!(matches!(erro, ErroNota::TextoInvalido(_)));
    assert!(!cofre.path().join("b.md").exists());
}

#[test]
fn criar_nota_cria_pastas() {
    let cofre = TempDir::new().unwrap();
    let nota = criar_nota(cofre.path(), "uma/duas/nova.md", "# Nova\n").unwrap();
    assert_eq!(nota.caminho, "uma/duas/nova.md");
    assert_eq!(nota.texto, "# Nova\n");
    assert_eq!(nota.versao, hash("# Nova\n"));
    assert_eq!(
        fs::read(cofre.path().join("uma").join("duas").join("nova.md")).unwrap(),
        b"# Nova\n"
    );
}

#[test]
fn utf8_invalido_e_recusado() {
    let cofre = TempDir::new().unwrap();
    escrever(&cofre, "a.md", &[0xFF, 0xFE, 0x41, 0x80]);
    let erro = ler_nota(cofre.path(), "a.md").unwrap_err();
    assert!(matches!(erro, ErroNota::NaoEhUtf8(_)), "veio {erro:?}");
}

#[test]
fn nota_grande_e_recusada() {
    let cofre = TempDir::new().unwrap();
    let bytes = vec![b'a'; (TAMANHO_MAXIMO_BYTES + 1) as usize];
    escrever(&cofre, "a.md", &bytes);
    let erro = ler_nota(cofre.path(), "a.md").unwrap_err();
    assert!(
        matches!(erro, ErroNota::GrandeDemais { tamanho, .. } if tamanho == TAMANHO_MAXIMO_BYTES + 1),
        "veio {erro:?}"
    );
    // versao_nota não aplica o limite.
    assert!(versao_nota(cofre.path(), "a.md").unwrap().is_some());
}

#[test]
fn versao_nota_de_arquivo_ausente_e_none() {
    let cofre = TempDir::new().unwrap();
    assert_eq!(versao_nota(cofre.path(), "nao/existe.md").unwrap(), None);
    let erro = ler_nota(cofre.path(), "nao/existe.md").unwrap_err();
    assert!(matches!(erro, ErroNota::NaoExiste(_)));
}

#[test]
fn versao_nota_acompanha_a_gravacao() {
    let cofre = TempDir::new().unwrap();
    let arquivo = escrever(&cofre, "a.md", b"um\r\n");
    let antes = versao_nota(cofre.path(), "a.md").unwrap().unwrap();
    assert_eq!(antes.versao, hash("um\r\n"));

    let nota = ler_nota(cofre.path(), "a.md").unwrap();
    assert_eq!(nota.versao, antes.versao);
    assert_eq!(nota.mtime_ms, antes.mtime_ms);

    let resultado = salvar_nota(
        cofre.path(),
        "a.md",
        "um\ndois\n",
        nota.fim_de_linha,
        nota.bom,
        &nota.versao,
    )
    .unwrap();
    let ResultadoSalvar::Gravado { versao, .. } = resultado else {
        panic!("era esperado Gravado");
    };
    let depois = versao_nota(cofre.path(), "a.md").unwrap().unwrap();
    assert_eq!(depois.versao, versao);
    assert_ne!(depois.versao, antes.versao);

    fs::write(&arquivo, b"mudou\n").unwrap();
    let externa = versao_nota(cofre.path(), "a.md").unwrap().unwrap();
    assert_eq!(externa.versao, hash("mudou\n"));
}

#[test]
fn criar_nota_sem_titulo_numera_os_nomes() {
    let cofre = TempDir::new().unwrap();
    let nomes: Vec<String> = (0..3)
        .map(|_| criar_nota_sem_titulo(cofre.path()).unwrap().caminho)
        .collect();
    assert_eq!(
        nomes,
        vec!["Sem título.md", "Sem título 1.md", "Sem título 2.md"]
    );
}

#[test]
fn criar_nota_sem_titulo_pula_nome_existente() {
    let cofre = TempDir::new().unwrap();
    escrever(&cofre, "Sem título.md", b"x");
    escrever(&cofre, "Sem título 1.md", b"y");
    let nota = criar_nota_sem_titulo(cofre.path()).unwrap();
    assert_eq!(nota.caminho, "Sem título 2.md");
    assert_eq!(fs::read(cofre.path().join("Sem título.md")).unwrap(), b"x");
}
