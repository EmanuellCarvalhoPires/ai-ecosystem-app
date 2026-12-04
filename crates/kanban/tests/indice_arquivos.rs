//! AIE-208: o índice de arquivos do cofre é guardado entre as ações, sem ficar velho para quem
//! cria, move ou apaga notas.

use std::fs;
use std::path::Path;
use std::time::{Duration, Instant};

use ai_ecosystem_kanban::cofre::CofreNotas;

fn escrever(raiz: &Path, rel: &str, conteudo: &str) {
    let destino = raiz.join(rel);
    fs::create_dir_all(destino.parent().unwrap()).unwrap();
    fs::write(destino, conteudo).unwrap();
}

#[test]
fn nota_criada_por_fora_depois_do_primeiro_uso_ainda_e_encontrada() {
    let dir = tempfile::tempdir().unwrap();
    escrever(dir.path(), "Cards/AIE-1 Primeiro.md", "a");
    let cofre = CofreNotas::abrir(dir.path().to_path_buf());
    assert_eq!(
        cofre.resolver("AIE-1 Primeiro", "Quadro.md"),
        "Cards/AIE-1 Primeiro.md"
    );

    // Criada por outro programa, com o índice ainda guardado.
    escrever(dir.path(), "Cards/AIE-2 Segundo.md", "b");
    assert_eq!(
        cofre.resolver("AIE-2 Segundo", "Quadro.md"),
        "Cards/AIE-2 Segundo.md"
    );
}

#[test]
fn nota_apagada_ou_movida_pelo_cofre_nao_fica_no_indice() {
    let dir = tempfile::tempdir().unwrap();
    escrever(dir.path(), "Cards/AIE-1 Primeiro.md", "a");
    let cofre = CofreNotas::abrir(dir.path().to_path_buf());
    assert_eq!(
        cofre.resolver("AIE-1 Primeiro", "Quadro.md"),
        "Cards/AIE-1 Primeiro.md"
    );

    cofre
        .mover("Cards/AIE-1 Primeiro.md", "Arquivo/AIE-1 Primeiro.md")
        .unwrap();
    assert_eq!(
        cofre.resolver("AIE-1 Primeiro", "Quadro.md"),
        "Arquivo/AIE-1 Primeiro.md"
    );

    cofre.remover("Arquivo/AIE-1 Primeiro.md").unwrap();
    assert!(!cofre.existe(&cofre.resolver("AIE-1 Primeiro", "Quadro.md")));
}

#[test]
fn nota_criada_pelo_cofre_entra_no_resolvedor() {
    let dir = tempfile::tempdir().unwrap();
    escrever(dir.path(), "A.md", "a");
    let cofre = CofreNotas::abrir(dir.path().to_path_buf());
    let _ = cofre.resolvedor();
    cofre
        .atualizar("Cards/Nova.md", |_| Ok(Some("x".into())))
        .unwrap();
    let resolvedor = cofre.resolvedor();
    assert_eq!(
        CofreNotas::resolver_com_indice(&resolvedor, "Nova", "A.md"),
        "Cards/Nova.md"
    );
}

/// Referência de desempenho: com o índice guardado, resolver milhares de vezes num cofre com muitos
/// arquivos não varre o disco a cada chamada (antes, cada chamada varria o cofre inteiro).
#[test]
fn resolver_varias_vezes_nao_varre_o_cofre_a_cada_chamada() {
    let dir = tempfile::tempdir().unwrap();
    for i in 0..1500 {
        escrever(dir.path(), &format!("Notas/{}/Nota {i}.md", i % 30), "x");
    }
    let cofre = CofreNotas::abrir(dir.path().to_path_buf());
    let _ = cofre.resolver("Nota 0", "Q.md");
    let inicio = Instant::now();
    for i in 0..300 {
        assert!(cofre
            .resolver(&format!("Nota {i}"), "Q.md")
            .ends_with(&format!("Nota {i}.md")));
    }
    assert!(
        inicio.elapsed() < Duration::from_secs(5),
        "300 resoluções levaram {:?}",
        inicio.elapsed()
    );
}
