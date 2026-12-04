use std::fs;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::Arc;

use ai_ecosystem_notas::alca::AlcaNotas;
use ai_ecosystem_notas::erros::ErroNota;
use ai_ecosystem_notas::propostas::{Propostas, LIMITE_TEXTO_PROPOSTA, MAXIMO_PENDENTES};
use tempfile::TempDir;

fn cofre_com(notas: &[(&str, &str)]) -> TempDir {
    let cofre = TempDir::new().unwrap();
    for (caminho, texto) in notas {
        fs::write(cofre.path().join(caminho), texto).unwrap();
    }
    cofre
}

#[test]
fn adiciona_proposta_e_chama_o_aviso_uma_vez() {
    let cofre = cofre_com(&[("A.md", "antigo\n")]);
    let propostas = Propostas::nova();
    let chamadas = Arc::new(AtomicUsize::new(0));
    let contador = chamadas.clone();
    propostas.definir_aviso(Arc::new(move |p| {
        assert_eq!(p.caminho, "A.md");
        contador.fetch_add(1, Ordering::SeqCst);
    }));
    let p = propostas
        .adicionar(cofre.path(), "A.md", "novo\n", "claude", Some("  ajuste  "))
        .unwrap();
    assert_eq!(chamadas.load(Ordering::SeqCst), 1);
    assert_eq!(p.motivo.as_deref(), Some("ajuste"));
    assert_eq!(p.origem, "claude");
    assert!(!p.versao_base.is_empty());
    assert_eq!(propostas.total(), 1);
    assert_eq!(propostas.obter(&p.id), Some(p.clone()));
    assert_eq!(propostas.listar(Some("A.md")).len(), 1);
    assert!(propostas.listar(Some("../x")).is_empty());
}

#[test]
fn recusa_texto_igual_ao_da_nota() {
    let cofre = cofre_com(&[("A.md", "igual\n")]);
    let propostas = Propostas::nova();
    let erro = propostas
        .adicionar(cofre.path(), "A.md", "igual\n", "x", None)
        .unwrap_err();
    assert!(matches!(erro, ErroNota::Limite(m) if m.contains("Nada a propor")));
    assert_eq!(propostas.total(), 0);
}

#[test]
fn recusa_nota_inexistente() {
    let cofre = cofre_com(&[]);
    let propostas = Propostas::nova();
    let erro = propostas
        .adicionar(cofre.path(), "Nada.md", "texto", "x", None)
        .unwrap_err();
    assert!(matches!(erro, ErroNota::NaoExiste(_)));
}

#[test]
fn recusa_texto_grande_demais() {
    let cofre = cofre_com(&[("A.md", "a")]);
    let propostas = Propostas::nova();
    let grande = "x".repeat(LIMITE_TEXTO_PROPOSTA + 1);
    let erro = propostas
        .adicionar(cofre.path(), "A.md", &grande, "x", None)
        .unwrap_err();
    assert!(matches!(erro, ErroNota::Limite(m) if m == "A proposta passa de 1.000.000 bytes."));
}

#[test]
fn segunda_proposta_da_mesma_nota_substitui_a_anterior() {
    let cofre = cofre_com(&[("A.md", "a\n")]);
    let propostas = Propostas::nova();
    let primeira = propostas
        .adicionar(cofre.path(), "A.md", "b\n", "x", None)
        .unwrap();
    let segunda = propostas
        .adicionar(cofre.path(), "./A.md", "c\n", "x", Some(""))
        .unwrap();
    assert_eq!(propostas.total(), 1);
    assert!(propostas.obter(&primeira.id).is_none());
    assert_eq!(propostas.listar(None)[0].id, segunda.id);
    assert_eq!(segunda.motivo, None);
}

#[test]
fn recusa_a_proposta_numero_51() {
    let notas: Vec<String> = (0..=MAXIMO_PENDENTES).map(|i| format!("N{i}.md")).collect();
    let cofre = TempDir::new().unwrap();
    for n in &notas {
        fs::write(cofre.path().join(n), "base\n").unwrap();
    }
    let propostas = Propostas::nova();
    for n in notas.iter().take(MAXIMO_PENDENTES) {
        propostas
            .adicionar(cofre.path(), n, "novo\n", "x", None)
            .unwrap();
    }
    let erro = propostas
        .adicionar(cofre.path(), &notas[MAXIMO_PENDENTES], "novo\n", "x", None)
        .unwrap_err();
    assert!(matches!(erro, ErroNota::Limite(m) if m.contains("propostas demais")));
    // Substituir a de uma nota já pendente continua permitido.
    propostas
        .adicionar(cofre.path(), &notas[0], "outro\n", "x", None)
        .unwrap();
    assert_eq!(propostas.total(), MAXIMO_PENDENTES);
}

#[test]
fn descartar_devolve_true_so_uma_vez() {
    let cofre = cofre_com(&[("A.md", "a\n")]);
    let propostas = Propostas::nova();
    let p = propostas
        .adicionar(cofre.path(), "A.md", "b\n", "x", None)
        .unwrap();
    assert!(propostas.descartar(&p.id));
    assert!(!propostas.descartar(&p.id));
    assert_eq!(propostas.total(), 0);
}

#[test]
fn texto_com_crlf_e_normalizado() {
    let cofre = cofre_com(&[("A.md", "a\n")]);
    let propostas = Propostas::nova();
    let p = propostas
        .adicionar(cofre.path(), "A.md", "b\r\nc\r\n", "x", None)
        .unwrap();
    assert_eq!(p.texto_proposto, "b\nc\n");
}

#[test]
fn alca_reaproveita_o_indice_do_mesmo_cofre() {
    let um = cofre_com(&[("A.md", "a")]);
    let dois = cofre_com(&[("B.md", "b")]);
    let alca = AlcaNotas::nova();
    let i1 = alca.indice(um.path());
    let i2 = alca.indice(um.path());
    assert!(Arc::ptr_eq(&i1, &i2));
    let i3 = alca.indice(dois.path());
    assert!(!Arc::ptr_eq(&i1, &i3));
    assert!(Arc::ptr_eq(&alca.propostas(), &alca.propostas()));
}
