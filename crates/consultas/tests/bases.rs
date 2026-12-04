//! Testes das Bases do Obsidian sobre um cofre temporário.

use std::fs;
use std::path::Path;
use std::sync::RwLock;

use ai_ecosystem_consultas::{executar_base, OpcoesExecucao, ResultadoBase, ValorSaida};
use ai_ecosystem_index::cofre::{reconciliar, IndiceCofre};
use tempfile::TempDir;

const BASE_REAL: &str = "views:\n  - type: table\n    name: Visualizaçao padrão\n";

fn escrever(pasta: &Path, caminho: &str, conteudo: &[u8]) {
    let abs = pasta.join(caminho);
    fs::create_dir_all(abs.parent().unwrap()).unwrap();
    fs::write(abs, conteudo).unwrap();
}

fn montar_cofre() -> (TempDir, IndiceCofre) {
    let pasta = tempfile::Builder::new().prefix("cofre").tempdir().unwrap();
    escrever(
        pasta.path(),
        "Projetos/Alfa.md",
        b"---\ntags: [dev]\nstatus: b\n---\n# Alfa\n",
    );
    escrever(
        pasta.path(),
        "Projetos/Beta.md",
        b"---\ntags: [dev/x]\nstatus: a\n---\n# Beta\n",
    );
    escrever(
        pasta.path(),
        "Outros/Gama.md",
        b"---\nstatus: c\n---\n# Gama\n",
    );
    escrever(
        pasta.path(),
        "Outros/imagem.png",
        &[0x89, 0x50, 0x4e, 0x47, 1, 2, 3],
    );
    let indice = RwLock::new(IndiceCofre::novo(pasta.path().to_path_buf()));
    reconciliar(&indice, None);
    (pasta, indice.into_inner().unwrap())
}

fn sem_ctime(_caminho: &str) -> Option<i64> {
    None
}

fn rodar(indice: &IndiceCofre, yaml: &str, visao: Option<&str>) -> ResultadoBase {
    let opcoes = OpcoesExecucao {
        ctime_ms: &sem_ctime,
    };
    executar_base(yaml, indice, "Bases/Minha.base", visao, &opcoes)
}

fn caminhos(resultado: &ResultadoBase) -> Vec<&str> {
    resultado
        .linhas
        .iter()
        .map(|l| l.caminho.as_str())
        .collect()
}

#[test]
fn base_real_sem_filtros_lista_todos_os_arquivos() {
    let (_pasta, indice) = montar_cofre();
    let resultado = rodar(&indice, BASE_REAL, None);
    assert_eq!(resultado.erro, None);
    assert_eq!(resultado.visoes.len(), 1);
    assert_eq!(resultado.visoes[0].nome, "Visualizaçao padrão");
    assert_eq!(resultado.visoes[0].tipo, "table");
    assert_eq!(resultado.visao.as_deref(), Some("Visualizaçao padrão"));
    assert_eq!(resultado.colunas.len(), 1);
    assert_eq!(resultado.colunas[0].id, "file.name");
    assert_eq!(resultado.colunas[0].rotulo, "Nome do arquivo");
    assert_eq!(
        caminhos(&resultado),
        [
            "Outros/Gama.md",
            "Outros/imagem.png",
            "Projetos/Alfa.md",
            "Projetos/Beta.md"
        ]
    );
    assert_eq!(resultado.total, 4);
    assert_eq!(
        resultado.linhas[0].valores,
        vec![ValorSaida::Texto("Gama".to_string())]
    );
    assert!(resultado.avisos.is_empty(), "{:?}", resultado.avisos);
}

#[test]
fn filtro_and_com_has_tag_e_in_folder() {
    let (_pasta, indice) = montar_cofre();
    let yaml = "filters:\n  and:\n    - file.hasTag(\"dev\")\n    - file.inFolder(\"Projetos\")\nviews:\n  - type: table\n    name: T\n";
    let resultado = rodar(&indice, yaml, None);
    assert_eq!(resultado.erro, None);
    assert_eq!(
        caminhos(&resultado),
        ["Projetos/Alfa.md", "Projetos/Beta.md"]
    );
    assert_eq!(resultado.total, 2);
    assert_eq!(
        resultado.filtros,
        vec!["file.hasTag(\"dev\") E file.inFolder(\"Projetos\")".to_string()]
    );
    assert!(resultado.avisos.is_empty(), "{:?}", resultado.avisos);

    // Filtro de texto simples no topo e filtro da visão: os dois precisam passar.
    let yaml = "filters: file.hasTag(\"dev\")\nviews:\n  - type: table\n    name: T\n    filters:\n      and:\n        - file.hasTag(\"dev/x\")\n";
    let resultado = rodar(&indice, yaml, None);
    assert_eq!(caminhos(&resultado), ["Projetos/Beta.md"]);
}

#[test]
fn filtro_or_e_not() {
    let (_pasta, indice) = montar_cofre();
    let yaml = "filters:\n  or:\n    - status == \"a\"\n    - status == \"c\"\nviews:\n  - type: table\n    name: T\n";
    let resultado = rodar(&indice, yaml, None);
    assert_eq!(caminhos(&resultado), ["Outros/Gama.md", "Projetos/Beta.md"]);

    let yaml = "views:\n  - type: table\n    name: T\n    filters:\n      not:\n        - file.hasTag(\"dev\")\n";
    let resultado = rodar(&indice, yaml, None);
    assert_eq!(
        caminhos(&resultado),
        ["Outros/Gama.md", "Outros/imagem.png"]
    );

    // Aninhado e com filtro de formato desconhecido.
    let yaml = "filters:\n  and:\n    - or:\n        - status == \"a\"\n        - status == \"b\"\n    - 42\nviews:\n  - type: table\n    name: T\n";
    let resultado = rodar(&indice, yaml, None);
    assert_eq!(
        caminhos(&resultado),
        ["Projetos/Alfa.md", "Projetos/Beta.md"]
    );
    assert_eq!(
        resultado.avisos,
        vec!["Filtro em formato desconhecido ignorado.".to_string()]
    );
}

#[test]
fn order_define_colunas_e_rotulos() {
    let (_pasta, indice) = montar_cofre();
    let yaml = "properties:\n  status:\n    displayName: Situação\nviews:\n  - type: table\n    name: T\n    filters: file.ext == \"md\"\n    order:\n      - file.name\n      - note.status\n      - status\n      - file.folder\n      - file.path\n";
    let resultado = rodar(&indice, yaml, None);
    assert_eq!(resultado.erro, None);
    let rotulos: Vec<&str> = resultado
        .colunas
        .iter()
        .map(|c| c.rotulo.as_str())
        .collect();
    assert_eq!(
        rotulos,
        ["Nome do arquivo", "status", "Situação", "Pasta", "Caminho"]
    );
    let ids: Vec<&str> = resultado.colunas.iter().map(|c| c.id.as_str()).collect();
    assert_eq!(
        ids,
        [
            "file.name",
            "note.status",
            "status",
            "file.folder",
            "file.path"
        ]
    );
    assert_eq!(resultado.linhas.len(), 3);
    let alfa = &resultado.linhas[1];
    assert_eq!(alfa.caminho, "Projetos/Alfa.md");
    assert_eq!(
        alfa.valores,
        vec![
            ValorSaida::Texto("Alfa".to_string()),
            ValorSaida::Texto("b".to_string()),
            ValorSaida::Texto("b".to_string()),
            ValorSaida::Texto("Projetos".to_string()),
            ValorSaida::Texto("Projetos/Alfa.md".to_string()),
        ]
    );
    assert!(resultado.avisos.is_empty(), "{:?}", resultado.avisos);
}

#[test]
fn sort_desc_e_limit() {
    let (_pasta, indice) = montar_cofre();
    let yaml = "views:\n  - type: table\n    name: T\n    order:\n      - file.name\n      - status\n    sort:\n      - property: status\n        direction: DESC\n    limit: 2\n";
    let resultado = rodar(&indice, yaml, None);
    assert_eq!(resultado.erro, None);
    assert_eq!(caminhos(&resultado), ["Outros/Gama.md", "Projetos/Alfa.md"]);
    assert_eq!(resultado.total, 4);

    let yaml = "views:\n  - type: table\n    name: T\n    filters: file.ext == \"md\"\n    sort:\n      - property: status\n        direction: ASC\n";
    let resultado = rodar(&indice, yaml, None);
    assert_eq!(
        caminhos(&resultado),
        ["Projetos/Beta.md", "Projetos/Alfa.md", "Outros/Gama.md"]
    );
}

#[test]
fn visao_cards_vira_tabela_com_aviso() {
    let (_pasta, indice) = montar_cofre();
    let yaml = "views:\n  - type: cards\n    name: Cartões\n    groupBy:\n      property: status\n";
    let resultado = rodar(&indice, yaml, None);
    assert_eq!(resultado.erro, None);
    assert_eq!(resultado.visoes[0].tipo, "cards");
    assert_eq!(resultado.linhas.len(), 4);
    assert!(resultado
        .avisos
        .contains(&"A visão do tipo cards aparece como tabela no app.".to_string()));
    assert!(resultado
        .avisos
        .contains(&"Recurso da base ainda não suportado no app: groupBy.".to_string()));
}

#[test]
fn formula_vira_aviso() {
    let (_pasta, indice) = montar_cofre();
    let yaml = "formulas:\n  dobro: status + status\nviews:\n  - type: table\n    name: T\n    order:\n      - file.name\n      - formula.dobro\n";
    let resultado = rodar(&indice, yaml, None);
    assert_eq!(resultado.erro, None);
    assert_eq!(resultado.colunas.len(), 2);
    assert_eq!(resultado.colunas[1].rotulo, "formula.dobro");
    assert!(resultado
        .avisos
        .contains(&"Fórmulas ainda não são suportadas no app: dobro.".to_string()));
    assert!(resultado
        .linhas
        .iter()
        .all(|l| l.valores[1] == ValorSaida::Nulo));
}

#[test]
fn yaml_invalido_devolve_erro_legivel() {
    let (_pasta, indice) = montar_cofre();
    let resultado = rodar(&indice, "views: [\n  - a: b\n  : :", None);
    let erro = resultado.erro.expect("deveria haver erro");
    assert!(erro.starts_with("Não consegui ler a base: "), "{erro}");
    assert!(resultado.linhas.is_empty());
    assert!(resultado.colunas.is_empty());
    assert!(resultado.visoes.is_empty());
    assert_eq!(resultado.total, 0);
}

#[test]
fn escolhe_visao_pelo_nome() {
    let (_pasta, indice) = montar_cofre();
    let yaml = "views:\n  - type: table\n    name: Primeira\n    filters: file.hasTag(\"dev/x\")\n  - type: table\n    name: Segunda\n    filters: file.folder == \"Outros\"\n";
    let resultado = rodar(&indice, yaml, Some("Segunda"));
    assert_eq!(resultado.visao.as_deref(), Some("Segunda"));
    assert_eq!(
        caminhos(&resultado),
        ["Outros/Gama.md", "Outros/imagem.png"]
    );
    assert_eq!(resultado.visoes.len(), 2);

    let resultado = rodar(&indice, yaml, Some("Não existe"));
    assert_eq!(resultado.visao.as_deref(), Some("Primeira"));
    assert_eq!(caminhos(&resultado), ["Projetos/Beta.md"]);

    let resultado = rodar(&indice, yaml, None);
    assert_eq!(resultado.visao.as_deref(), Some("Primeira"));
}
