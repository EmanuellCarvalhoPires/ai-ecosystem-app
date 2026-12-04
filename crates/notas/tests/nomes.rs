use std::fs;
use std::path::Path;
use std::time::{Duration, SystemTime};

use ai_ecosystem_notas::nomes::{IndiceNomes, TituloNota};
use tempfile::TempDir;

/// Escreve um arquivo com data de modificação fixa (segundos desde a época).
fn escrever(cofre: &Path, caminho: &str, texto: &str, segundos: u64) {
    let destino = cofre.join(caminho);
    if let Some(pai) = destino.parent() {
        fs::create_dir_all(pai).unwrap();
    }
    fs::write(&destino, texto).unwrap();
    let arquivo = fs::OpenOptions::new().write(true).open(&destino).unwrap();
    arquivo
        .set_modified(SystemTime::UNIX_EPOCH + Duration::from_secs(1_700_000_000 + segundos))
        .unwrap();
}

fn novo(cofre: &TempDir) -> IndiceNomes {
    IndiceNomes::novo(cofre.path().to_path_buf())
}

#[test]
fn sugere_links_com_nome_ambiguo_usa_o_caminho() {
    let cofre = TempDir::new().unwrap();
    escrever(cofre.path(), "a/Reuniao.md", "x", 1);
    escrever(cofre.path(), "b/reuniao.md", "x", 2);
    escrever(cofre.path(), "Unica.md", "x", 3);
    let indice = novo(&cofre);
    let links = indice.sugerir_links("reuniao", "", 10);
    assert_eq!(links.len(), 2);
    let textos: Vec<&str> = links.iter().map(|l| l.texto_link.as_str()).collect();
    assert!(textos.contains(&"a/Reuniao"));
    assert!(textos.contains(&"b/reuniao"));
    let unica = indice.sugerir_links("unica", "", 10);
    assert_eq!(unica[0].texto_link, "Unica");
}

#[test]
fn sugere_por_alias_com_texto_link_de_alias() {
    let cofre = TempDir::new().unwrap();
    escrever(
        cofre.path(),
        "Maria Souza.md",
        "---\naliases:\n  - Mariazinha\n---\ncorpo\n",
        1,
    );
    let indice = novo(&cofre);
    let links = indice.sugerir_links("mariaz", "", 10);
    assert_eq!(links.len(), 1);
    assert_eq!(links[0].texto_link, "Maria Souza|Mariazinha");
    assert_eq!(links[0].exibicao, "Mariazinha");
    assert_eq!(links[0].alias.as_deref(), Some("Mariazinha"));
    let notas = indice.sugerir_notas("mariaz", 10);
    assert_eq!(notas[0].alias.as_deref(), Some("Mariazinha"));
    assert_eq!(notas[0].nome, "Maria Souza");
}

#[test]
fn prefixo_vem_antes_de_meio_do_nome() {
    let cofre = TempDir::new().unwrap();
    escrever(cofre.path(), "Plano de cliente.md", "x", 9);
    escrever(cofre.path(), "Cliente A.md", "x", 1);
    escrever(cofre.path(), "Pre-cliente.md", "x", 5);
    escrever(cofre.path(), "Descliente.md", "x", 7);
    let indice = novo(&cofre);
    let nomes: Vec<String> = indice
        .sugerir_notas("cliente", 10)
        .into_iter()
        .map(|s| s.nome)
        .collect();
    assert_eq!(nomes[0], "Cliente A");
    assert_eq!(nomes.last().map(String::as_str), Some("Descliente"));
    assert_eq!(nomes.len(), 4);
}

#[test]
fn consulta_vazia_ordena_do_mais_recente() {
    let cofre = TempDir::new().unwrap();
    escrever(cofre.path(), "Velha.md", "x", 1);
    escrever(cofre.path(), "Nova.md", "x", 300);
    escrever(cofre.path(), "Media.md", "x", 100);
    let indice = novo(&cofre);
    let nomes: Vec<String> = indice
        .sugerir_notas("  ", 10)
        .into_iter()
        .map(|s| s.nome)
        .collect();
    assert_eq!(nomes, vec!["Nova", "Media", "Velha"]);
}

#[test]
fn ignora_acentos_e_maiusculas() {
    let cofre = TempDir::new().unwrap();
    escrever(cofre.path(), "pasta/Reunião de Ação.md", "x", 1);
    let indice = novo(&cofre);
    let a = indice.sugerir_notas("REUNIAO", 10);
    assert_eq!(a.len(), 1);
    assert_eq!(a[0].pasta, "pasta");
    assert_eq!(indice.sugerir_notas("acao", 10).len(), 1);
    assert_eq!(indice.sugerir_notas("reunião", 10).len(), 1);
}

#[test]
fn subsequencia_acha_nome_com_letra_faltando() {
    let cofre = TempDir::new().unwrap();
    escrever(cofre.path(), "Planejamento.md", "x", 1);
    escrever(cofre.path(), "Outra.md", "x", 2);
    let indice = novo(&cofre);
    let r = indice.sugerir_notas("plnjmnt", 10);
    assert_eq!(r.len(), 1);
    assert_eq!(r[0].nome, "Planejamento");
}

#[test]
fn resolve_link_por_nome() {
    let cofre = TempDir::new().unwrap();
    escrever(cofre.path(), "pasta/Alvo.md", "x", 1);
    escrever(cofre.path(), "Origem.md", "x", 1);
    let indice = novo(&cofre);
    assert_eq!(
        indice.resolver("Alvo", "Origem.md").as_deref(),
        Some("pasta/Alvo.md")
    );
}

#[test]
fn resolve_prefere_a_mesma_pasta() {
    let cofre = TempDir::new().unwrap();
    escrever(cofre.path(), "a/Nota.md", "x", 1);
    escrever(cofre.path(), "b/Nota.md", "x", 1);
    escrever(cofre.path(), "b/Origem.md", "x", 1);
    let indice = novo(&cofre);
    assert_eq!(
        indice.resolver("Nota", "b/Origem.md").as_deref(),
        Some("b/Nota.md")
    );
}

#[test]
fn resolve_link_inexistente_da_none() {
    let cofre = TempDir::new().unwrap();
    escrever(cofre.path(), "Origem.md", "x", 1);
    let indice = novo(&cofre);
    assert_eq!(indice.resolver("Nao existe", "Origem.md"), None);
}

#[test]
fn titulos_da_nota_em_ordem() {
    let cofre = TempDir::new().unwrap();
    escrever(cofre.path(), "N.md", "# Um\ntexto\n## Dois\n### Três\n", 1);
    let indice = novo(&cofre);
    let titulos = indice.titulos("N.md").unwrap();
    assert_eq!(
        titulos,
        vec![
            TituloNota {
                nivel: 1,
                texto: "Um".into()
            },
            TituloNota {
                nivel: 2,
                texto: "Dois".into()
            },
            TituloNota {
                nivel: 3,
                texto: "Três".into()
            },
        ]
    );
    assert!(indice.titulos("Inexistente.md").is_err());
}

#[test]
fn arquivo_novo_aparece_depois_de_atualizar() {
    let cofre = TempDir::new().unwrap();
    escrever(cofre.path(), "Primeira.md", "x", 1);
    let indice = novo(&cofre);
    assert_eq!(indice.total_notas(), 0);
    indice.atualizar();
    assert_eq!(indice.total_notas(), 1);
    escrever(cofre.path(), "Segunda.md", "x", 2);
    indice.atualizar_se_velho(Duration::from_secs(3600));
    assert_eq!(indice.total_notas(), 1);
    indice.invalidar();
    indice.atualizar_se_velho(Duration::from_secs(3600));
    assert_eq!(indice.total_notas(), 2);
    escrever(cofre.path(), "Terceira.md", "x", 3);
    indice.atualizar_se_velho(Duration::ZERO);
    assert_eq!(indice.total_notas(), 3);
}

#[test]
fn arquivos_ocultos_nao_entram() {
    let cofre = TempDir::new().unwrap();
    escrever(cofre.path(), ".oculta/Segredo.md", "x", 1);
    escrever(cofre.path(), ".Escondida.md", "x", 1);
    escrever(cofre.path(), "Visivel.md", "x", 1);
    escrever(cofre.path(), "imagem.png", "x", 1);
    let indice = novo(&cofre);
    indice.atualizar();
    assert_eq!(indice.total_notas(), 1);
    assert_eq!(indice.sugerir_notas("", 10)[0].nome, "Visivel");
}

#[test]
fn propriedades_conhecidas_juntam_notas_e_types_json() {
    let cofre = TempDir::new().unwrap();
    escrever(
        cofre.path(),
        "A.md",
        "---\nstatus: vigente\ntags: [x]\ncriado: 2026-11-17\nativo: true\n---\ncorpo\n",
        1,
    );
    escrever(
        cofre.path(),
        "B.md",
        "---\nstatus: feito\nnota: 3\n---\ncorpo\n",
        2,
    );
    escrever(cofre.path(), "C.md", "sem frontmatter", 3);
    escrever(
        cofre.path(),
        ".obsidian/types.json",
        r#"{"types":{"aliases":"aliases","TQ_explain":"checkbox","status":"text"}}"#,
        4,
    );
    let indice = novo(&cofre);
    let lista = indice.propriedades_conhecidas();
    let chaves: Vec<&str> = lista.iter().map(|p| p.chave.as_str()).collect();
    // Ordem alfabética sem diferenciar maiúsculas; declaradas sem uso entram com 0 usos.
    assert_eq!(
        chaves,
        vec![
            "aliases",
            "ativo",
            "criado",
            "nota",
            "status",
            "tags",
            "TQ_explain"
        ]
    );
    let por_chave = |c: &str| lista.iter().find(|p| p.chave == c).unwrap();
    assert_eq!(por_chave("status").usos, 2);
    assert_eq!(por_chave("status").tipo, "texto");
    assert_eq!(por_chave("tags").tipo, "lista");
    assert_eq!(por_chave("criado").tipo, "data");
    assert_eq!(por_chave("ativo").tipo, "booleano");
    assert_eq!(por_chave("nota").tipo, "numero");
    assert_eq!(por_chave("aliases").tipo, "lista");
    assert_eq!(por_chave("aliases").usos, 0);
    assert_eq!(por_chave("TQ_explain").tipo, "booleano");
}

#[test]
fn sugerir_abertura_inclui_canvas_e_base_sem_afetar_notas_nem_links() {
    let cofre = TempDir::new().unwrap();
    escrever(cofre.path(), "Projetos/Plano.md", "# Plano", 10);
    escrever(
        cofre.path(),
        "Projetos/Canvas - AI Ecosystem 2.0.canvas",
        "{}",
        30,
    );
    escrever(cofre.path(), "Tarefas.base", "views: []", 20);
    escrever(cofre.path(), "Anexos/foto.png", "png", 40);
    escrever(cofre.path(), ".oculta/Escondido.canvas", "{}", 50);

    let indice = novo(&cofre);
    indice.atualizar();

    // Contagem e wikilinks continuam restritos às notas .md.
    assert_eq!(indice.total_notas(), 1);
    assert_eq!(indice.sugerir_notas("", 10).len(), 1);
    assert_eq!(indice.sugerir_links("canvas", "", 10).len(), 0);
    assert_eq!(indice.sugerir_links("tarefas", "", 10).len(), 0);

    // Abertura rápida sem consulta lista .canvas, .base e .md por mtime decrescente.
    let vazias = indice.sugerir_abertura("", 10);
    let caminhos: Vec<&str> = vazias.iter().map(|s| s.caminho.as_str()).collect();
    assert_eq!(
        caminhos,
        vec![
            "Projetos/Canvas - AI Ecosystem 2.0.canvas",
            "Tarefas.base",
            "Projetos/Plano.md"
        ]
    );

    // Busca por nome acha o .canvas e o .base.
    let por_nome = indice.sugerir_abertura("Canvas - AI Ecosystem", 10);
    assert_eq!(por_nome.len(), 1);
    assert_eq!(por_nome[0].nome, "Canvas - AI Ecosystem 2.0");
    assert_eq!(por_nome[0].pasta, "Projetos");
    assert_eq!(
        por_nome[0].caminho,
        "Projetos/Canvas - AI Ecosystem 2.0.canvas"
    );

    // Busca pela extensão acha .base e .canvas.
    let por_ext_base = indice.sugerir_abertura(".base", 10);
    assert_eq!(por_ext_base.len(), 1);
    assert_eq!(por_ext_base[0].caminho, "Tarefas.base");

    let por_ext_canvas = indice.sugerir_abertura("canvas", 10);
    assert_eq!(por_ext_canvas.len(), 1);
    assert_eq!(
        por_ext_canvas[0].caminho,
        "Projetos/Canvas - AI Ecosystem 2.0.canvas"
    );
}
