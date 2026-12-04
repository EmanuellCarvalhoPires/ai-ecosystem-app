//! Testes do histórico de versões, com cofre e pasta de histórico temporários.

use std::fs;

use ai_ecosystem_core::escrita::Versao;
use ai_ecosystem_notas::erros::ErroNota;
use ai_ecosystem_notas::historico::{
    ler_versao, listar_versoes, mover_historico, registrar_versao, restaurar_versao,
    INTERVALO_MINIMO_MS, MAXIMO_VERSOES, RETENCAO_MS,
};
use ai_ecosystem_notas::nota::ResultadoSalvar;
use tempfile::TempDir;

/// Momento base dos testes (14/11/2023).
const T0: i64 = 1_700_000_000_000;

fn ids(pasta: &TempDir, caminho: &str) -> Vec<i64> {
    listar_versoes(pasta.path(), caminho)
        .unwrap()
        .into_iter()
        .map(|v| v.momento_ms)
        .collect()
}

fn hash(texto: &str) -> String {
    Versao::de_texto(texto).hash
}

#[test]
fn registrar_versao_respeita_o_intervalo() {
    let historico = TempDir::new().unwrap();
    assert!(registrar_versao(historico.path(), "a.md", "v1", T0, false).unwrap());
    assert!(!registrar_versao(historico.path(), "a.md", "v2", T0 + 60_000, false).unwrap());
    assert!(!registrar_versao(
        historico.path(),
        "a.md",
        "v2",
        T0 + INTERVALO_MINIMO_MS - 1,
        false
    )
    .unwrap());
    assert!(registrar_versao(
        historico.path(),
        "a.md",
        "v2",
        T0 + INTERVALO_MINIMO_MS,
        false
    )
    .unwrap());
    assert_eq!(ids(&historico, "a.md"), vec![T0 + INTERVALO_MINIMO_MS, T0]);
}

#[test]
fn registrar_versao_forcada_ignora_o_intervalo() {
    let historico = TempDir::new().unwrap();
    assert!(registrar_versao(historico.path(), "a.md", "v1", T0, true).unwrap());
    assert!(registrar_versao(historico.path(), "a.md", "v2", T0 + 1, true).unwrap());
    // Mesmo momento: o id seguinte livre é usado.
    assert!(registrar_versao(historico.path(), "a.md", "v3", T0 + 1, true).unwrap());
    assert_eq!(ids(&historico, "a.md"), vec![T0 + 2, T0 + 1, T0]);
    assert_eq!(
        ler_versao(historico.path(), "a.md", &(T0 + 2).to_string()).unwrap(),
        "v3"
    );
}

#[test]
fn conteudo_igual_nao_cria_versao() {
    let historico = TempDir::new().unwrap();
    assert!(registrar_versao(historico.path(), "a.md", "igual\r\n", T0, false).unwrap());
    assert!(!registrar_versao(
        historico.path(),
        "a.md",
        "igual\r\n",
        T0 + 10 * INTERVALO_MINIMO_MS,
        true
    )
    .unwrap());
    assert_eq!(ids(&historico, "a.md"), vec![T0]);
}

#[test]
fn versoes_antigas_sao_apagadas() {
    let historico = TempDir::new().unwrap();
    assert!(registrar_versao(historico.path(), "a.md", "v1", T0, false).unwrap());
    assert!(registrar_versao(
        historico.path(),
        "a.md",
        "v2",
        T0 + INTERVALO_MINIMO_MS,
        false
    )
    .unwrap());
    let depois = T0 + RETENCAO_MS + 1;
    assert!(registrar_versao(historico.path(), "a.md", "v3", depois, false).unwrap());
    assert_eq!(
        ids(&historico, "a.md"),
        vec![depois, T0 + INTERVALO_MINIMO_MS]
    );
}

#[test]
fn maximo_de_versoes_e_respeitado() {
    let historico = TempDir::new().unwrap();
    for i in 0..60 {
        let texto = format!("versão {i}");
        assert!(registrar_versao(historico.path(), "a.md", &texto, T0 + i, true).unwrap());
    }
    let lista = ids(&historico, "a.md");
    assert_eq!(lista.len(), MAXIMO_VERSOES);
    assert_eq!(lista.first(), Some(&(T0 + 59)));
    assert_eq!(lista.last(), Some(&(T0 + 10)));
}

#[test]
fn listar_versoes_vem_da_mais_nova() {
    let historico = TempDir::new().unwrap();
    assert!(listar_versoes(historico.path(), "P/a.md")
        .unwrap()
        .is_empty());
    registrar_versao(historico.path(), "P/a.md", "um", T0, false).unwrap();
    registrar_versao(
        historico.path(),
        "P/a.md",
        "dois!",
        T0 + INTERVALO_MINIMO_MS,
        false,
    )
    .unwrap();
    registrar_versao(
        historico.path(),
        "P\\a.md",
        "três",
        T0 + 2 * INTERVALO_MINIMO_MS,
        false,
    )
    .unwrap();
    let lista = listar_versoes(historico.path(), "P/a.md").unwrap();
    let momentos: Vec<i64> = lista.iter().map(|v| v.momento_ms).collect();
    assert_eq!(
        momentos,
        vec![T0 + 2 * INTERVALO_MINIMO_MS, T0 + INTERVALO_MINIMO_MS, T0]
    );
    assert_eq!(lista[0].id, (T0 + 2 * INTERVALO_MINIMO_MS).to_string());
    assert_eq!(lista[0].tamanho, "três".len() as u64);
    assert_eq!(lista[1].tamanho, 5);
    assert_eq!(lista[2].tamanho, 2);
    // Outro arquivo não enxerga essas versões.
    assert!(listar_versoes(historico.path(), "a.md").unwrap().is_empty());
}

#[test]
fn ler_versao_com_id_invalido_e_recusado() {
    let historico = TempDir::new().unwrap();
    registrar_versao(historico.path(), "a.md", "v1", T0, false).unwrap();
    for id in ["", "abc", "-1", "1.txt", "../1", "12345678901234567"] {
        match ler_versao(historico.path(), "a.md", id) {
            Err(ErroNota::CaminhoInvalido(m)) => assert_eq!(m, "id de versão inválido"),
            outro => panic!("esperava CaminhoInvalido para {id:?}, veio {outro:?}"),
        }
    }
    assert!(matches!(
        ler_versao(historico.path(), "a.md", "123"),
        Err(ErroNota::ArquivoNaoExiste(_))
    ));
    assert_eq!(
        ler_versao(historico.path(), "a.md", &T0.to_string()).unwrap(),
        "v1"
    );
}

#[test]
fn restaurar_versao_guarda_a_atual_e_grava_a_antiga() {
    let cofre = TempDir::new().unwrap();
    let historico = TempDir::new().unwrap();
    let antigo = "\u{feff}antigo\r\nlinha\r\n";
    fs::write(cofre.path().join("nota.md"), antigo).unwrap();
    registrar_versao(historico.path(), "nota.md", antigo, T0, false).unwrap();
    fs::write(cofre.path().join("nota.md"), "novo\n").unwrap();

    let resultado = restaurar_versao(
        historico.path(),
        cofre.path(),
        "nota.md",
        &T0.to_string(),
        T0 + 1,
    )
    .unwrap();

    match resultado {
        ResultadoSalvar::Gravado { versao, .. } => assert_eq!(versao, hash(antigo)),
        outro => panic!("esperava Gravado, veio {outro:?}"),
    }
    assert_eq!(
        fs::read(cofre.path().join("nota.md")).unwrap(),
        antigo.as_bytes()
    );
    assert_eq!(ids(&historico, "nota.md"), vec![T0 + 1, T0]);
    assert_eq!(
        ler_versao(historico.path(), "nota.md", &(T0 + 1).to_string()).unwrap(),
        "novo\n"
    );
}

#[test]
fn restaurar_com_disco_alterado_da_conflito() {
    // O cofre fica dentro da pasta de histórico, na pasta do próprio arquivo "caminho.txt": ao
    // guardar a versão atual antes de restaurar, o histórico regrava "caminho.txt" no meio da
    // operação, e a gravação final precisa perceber que o disco mudou.
    let historico = TempDir::new().unwrap();
    let nome = "caminho.txt";
    let pasta_do_arquivo = &Versao::de_texto(nome).hash[..32];
    let cofre = historico.path().join(pasta_do_arquivo);
    fs::create_dir_all(&cofre).unwrap();
    fs::write(cofre.join(nome), "atual").unwrap();
    let id = "500";
    fs::write(cofre.join(format!("{id}.txt")), "antigo").unwrap();

    let resultado = restaurar_versao(historico.path(), &cofre, nome, id, T0).unwrap();

    match resultado {
        ResultadoSalvar::Conflito { versao_disco } => {
            assert_eq!(versao_disco, Some(hash(nome)))
        }
        outro => panic!("esperava Conflito, veio {outro:?}"),
    }
    // A versão antiga não foi gravada por cima do que estava no disco.
    assert_eq!(fs::read_to_string(cofre.join(nome)).unwrap(), nome);
    // A versão atual foi guardada antes.
    assert_eq!(
        ler_versao(historico.path(), nome, &T0.to_string()).unwrap(),
        "atual"
    );
}

#[test]
fn mover_historico_leva_as_versoes() {
    let historico = TempDir::new().unwrap();
    registrar_versao(historico.path(), "a.md", "um", T0, false).unwrap();
    registrar_versao(
        historico.path(),
        "a.md",
        "dois",
        T0 + INTERVALO_MINIMO_MS,
        false,
    )
    .unwrap();

    mover_historico(historico.path(), "a.md", "P/b.md").unwrap();

    assert!(listar_versoes(historico.path(), "a.md").unwrap().is_empty());
    assert_eq!(
        ids(&historico, "P/b.md"),
        vec![T0 + INTERVALO_MINIMO_MS, T0]
    );
    let pasta_b = historico
        .path()
        .join(&Versao::de_texto("P/b.md").hash[..32]);
    assert_eq!(
        fs::read_to_string(pasta_b.join("caminho.txt")).unwrap(),
        "P/b.md"
    );

    // Destino com histórico: a versão que colide fica a do destino; as outras vão junto.
    registrar_versao(historico.path(), "c.md", "c antigo", T0, false).unwrap();
    registrar_versao(
        historico.path(),
        "c.md",
        "c novo",
        T0 + 3 * INTERVALO_MINIMO_MS,
        false,
    )
    .unwrap();
    mover_historico(historico.path(), "c.md", "P/b.md").unwrap();
    assert!(listar_versoes(historico.path(), "c.md").unwrap().is_empty());
    assert_eq!(
        ids(&historico, "P/b.md"),
        vec![T0 + 3 * INTERVALO_MINIMO_MS, T0 + INTERVALO_MINIMO_MS, T0]
    );
    assert_eq!(
        ler_versao(historico.path(), "P/b.md", &T0.to_string()).unwrap(),
        "um"
    );

    // Sem histórico na origem, nada acontece.
    mover_historico(historico.path(), "sem.md", "outro.md").unwrap();
}
