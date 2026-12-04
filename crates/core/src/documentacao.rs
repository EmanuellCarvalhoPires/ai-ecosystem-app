//! Gerador do bloco de catálogo para a documentação.

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};

use serde::Serialize;

use crate::catalogo::{nome_do_modulo, Catalogo};
use crate::pastas;

/// Marcador de início do bloco gerado.
pub const MARCA_INICIO: &str = "<!-- ai-ecosystem-2:catalogo:inicio -->";
/// Marcador de fim do bloco gerado.
pub const MARCA_FIM: &str = "<!-- ai-ecosystem-2:catalogo:fim -->";
/// Arquivos do cofre que recebem o bloco, relativos à pasta do cofre.
pub const ARQUIVOS_CATALOGO: [&str; 3] = [
    "CLAUDE.md",
    "GEMINI.md",
    "Knowledge/Referências do Cofre/Referência - AI Ecosystem.md",
];
/// Quantos ids de exemplo aparecem por módulo.
const EXEMPLOS_POR_MODULO: usize = 6;

/// O que aconteceu com um arquivo ao atualizar o bloco.
#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
pub struct ResultadoArquivo {
    pub caminho: String,
    pub situacao: String,
}

/// Caminhos absolutos dos arquivos padrão dentro do cofre.
pub fn arquivos_padrao(pasta_cofre: &Path) -> Vec<PathBuf> {
    ARQUIVOS_CATALOGO
        .iter()
        .map(|relativo| {
            relativo
                .split('/')
                .fold(pasta_cofre.to_path_buf(), |caminho, parte| {
                    caminho.join(parte)
                })
        })
        .collect()
}

struct Grupo {
    tools: usize,
    categorias: BTreeSet<String>,
    exemplos: Vec<String>,
}

/// Gera o bloco (com os marcadores) a partir do catálogo. Saída determinística, com "\n".
pub fn gerar_bloco(catalogo: &Catalogo, nome_servidor: Option<&str>) -> String {
    let expostas = crate::unificacao::ids_expostos(
        catalogo
            .fixas()
            .into_iter()
            .chain(catalogo.padrao())
            .map(|tool| tool.id.as_str()),
    );
    let servidor = match nome_servidor {
        Some(nome) => format!("servidor `{nome}`"),
        None => "servidor do AI Ecosystem".to_string(),
    };

    let mut por_modulo: BTreeMap<String, Grupo> = BTreeMap::new();
    let mut apis: BTreeMap<String, usize> = BTreeMap::new();
    let mut total_api = 0usize;
    for tool in catalogo.todas() {
        if tool.exposicao == "descoberta" {
            continue;
        }
        if tool.kind == "api" {
            total_api += 1;
            let categoria = if tool.categoria.is_empty() {
                "sem categoria".to_string()
            } else {
                tool.categoria.clone()
            };
            *apis.entry(categoria).or_default() += 1;
            continue;
        }
        let grupo = por_modulo
            .entry(tool.modulo.clone())
            .or_insert_with(|| Grupo {
                tools: 0,
                categorias: BTreeSet::new(),
                exemplos: Vec::new(),
            });
        grupo.tools += 1;
        if !tool.categoria.is_empty() {
            grupo.categorias.insert(tool.categoria.clone());
        }
        grupo.exemplos.push(tool.id.clone());
    }

    let mut linhas: Vec<String> = vec![
        MARCA_INICIO.to_string(),
        "<!-- Gerado pelo AI Ecosystem a partir do catálogo de tools. Não edite à mão: a próxima geração substitui este bloco. -->".to_string(),
        String::new(),
        format!(
            "**Expostas direto** ({servidor}): {}.",
            expostas
                .iter()
                .map(|id| format!("`{id}`"))
                .collect::<Vec<_>>()
                .join(", ")
        ),
        String::new(),
        "| Módulo | Tools | Categorias | Exemplos |".to_string(),
        "| --- | --- | --- | --- |".to_string(),
    ];
    for (modulo, grupo) in &por_modulo {
        let categorias = if grupo.categorias.is_empty() {
            "-".to_string()
        } else {
            grupo
                .categorias
                .iter()
                .cloned()
                .collect::<Vec<_>>()
                .join(", ")
        };
        let exemplos = grupo
            .exemplos
            .iter()
            .take(EXEMPLOS_POR_MODULO)
            .map(|id| format!("`{id}`"))
            .collect::<Vec<_>>()
            .join(", ");
        linhas.push(format!(
            "| {} | {} | {} | {} |",
            nome_do_modulo(modulo),
            grupo.tools,
            categorias,
            exemplos
        ));
    }
    if total_api > 0 {
        linhas.push(String::new());
        linhas.push(format!(
            "**Tools de API: {total_api}**, por categoria: {}.",
            apis.iter()
                .map(|(categoria, quantidade)| format!("{categoria} ({quantidade})"))
                .collect::<Vec<_>>()
                .join(", ")
        ));
    }
    linhas.push(String::new());
    linhas.push(MARCA_FIM.to_string());
    linhas.join("\n")
}

/// Troca o trecho entre os marcadores pelo bloco. Sem os dois marcadores, devolve None.
pub fn aplicar_bloco(texto: &str, bloco: &str) -> Option<String> {
    let i = texto.find(MARCA_INICIO)?;
    let j = i + texto[i..].find(MARCA_FIM)?;
    Some(format!(
        "{}{}{}",
        &texto[..i],
        bloco,
        &texto[j + MARCA_FIM.len()..]
    ))
}

/// Atualiza o bloco em cada arquivo que tenha os marcadores. Nunca cria arquivos.
pub fn atualizar_arquivos(arquivos: &[PathBuf], bloco: &str) -> Vec<ResultadoArquivo> {
    arquivos
        .iter()
        .map(|arquivo| {
            let caminho = arquivo.display().to_string();
            let texto = match std::fs::read_to_string(arquivo) {
                Ok(texto) => texto,
                Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
                    return ResultadoArquivo {
                        caminho,
                        situacao: "arquivo não existe".to_string(),
                    };
                }
                Err(e) => {
                    return ResultadoArquivo {
                        caminho,
                        situacao: format!("erro: {e}"),
                    };
                }
            };
            let bloco_do_arquivo = if texto.contains("\r\n") {
                bloco.replace('\n', "\r\n")
            } else {
                bloco.to_string()
            };
            let situacao = match aplicar_bloco(&texto, &bloco_do_arquivo) {
                None => format!(
                    "sem marcadores: acrescente {MARCA_INICIO} e {MARCA_FIM} onde o bloco deve ficar"
                ),
                Some(novo) if novo == texto => "sem mudança".to_string(),
                Some(novo) => match pastas::gravar_atomico(arquivo, novo.as_bytes()) {
                    Ok(()) => "atualizado".to_string(),
                    Err(e) => format!("erro: {e}"),
                },
            };
            ResultadoArquivo { caminho, situacao }
        })
        .collect()
}

#[cfg(test)]
mod testes {
    use super::*;
    use crate::catalogo::ToolCatalogo;

    fn tool(id: &str, modulo: &str, categoria: &str, exposicao: &str, kind: &str) -> ToolCatalogo {
        ToolCatalogo {
            id: id.to_string(),
            modulo: modulo.to_string(),
            titulo: None,
            resumo: "resumo".to_string(),
            descricao: "descrição".to_string(),
            categoria: categoria.to_string(),
            efeito: "leitura".to_string(),
            exposicao: exposicao.to_string(),
            kind: kind.to_string(),
            schema: None,
            substituta: None,
        }
    }

    fn catalogo_de_teste() -> Catalogo {
        Catalogo::a_partir_de(vec![
            tool(
                "git_status",
                "ai-git-tools",
                "git/leitura",
                "indice",
                "tool",
            ),
            tool(
                "git_commit",
                "ai-git-tools",
                "git/escrita",
                "indice",
                "tool",
            ),
            tool("search", "ai-vault-search", "busca", "fixa", "tool"),
            tool("jira_a", "ai-ecosystem", "Jira Cloud", "indice", "api"),
            tool("jira_b", "ai-ecosystem", "Jira Cloud", "indice", "api"),
            tool("jira_c", "ai-ecosystem", "Jira Cloud", "indice", "api"),
        ])
    }

    #[test]
    fn bloco_tem_marcadores_e_expostas() {
        let bloco = gerar_bloco(&catalogo_de_teste(), Some("AI-Ecosystem"));
        assert!(bloco.starts_with(MARCA_INICIO));
        assert!(bloco.ends_with(MARCA_FIM));
        assert!(bloco.contains("`search`"));
        assert!(bloco.contains("servidor `AI-Ecosystem`"));
    }

    #[test]
    fn bloco_lista_as_expostas_por_padrao_que_estao_no_catalogo() {
        let catalogo = Catalogo::a_partir_de(vec![
            tool("kanban_get_ticket", "ai-kanban", "kanban", "indice", "tool"),
            tool(
                "sticky_create",
                "ai-ecosystem-sticky",
                "sticky",
                "indice",
                "tool",
            ),
            tool(
                "git_commit",
                "ai-git-tools",
                "git/escrita",
                "indice",
                "tool",
            ),
        ]);
        let bloco = gerar_bloco(&catalogo, None);
        let linha = bloco
            .lines()
            .find(|l| l.starts_with("**Expostas direto**"))
            .unwrap();
        assert!(linha.contains("`search`, `find`, `get_section`, `tools_run`"));
        assert!(linha.contains("`kanban_get_ticket`"));
        assert!(linha.contains("`sticky_create`"));
        // Fora da lista padrão e ausente do catálogo: não entra.
        assert!(!linha.contains("git_commit"));
        assert!(!linha.contains("jira_get_issue"));
    }

    #[test]
    fn bloco_tem_linha_de_api() {
        let bloco = gerar_bloco(&catalogo_de_teste(), None);
        assert!(bloco.contains("**Tools de API: 3**"));
        assert!(bloco.contains("Jira Cloud (3)"));
    }

    #[test]
    fn bloco_lista_modulo() {
        let bloco = gerar_bloco(&catalogo_de_teste(), None);
        assert!(bloco.contains("| AI Git Tools | 2 |"));
    }

    #[test]
    fn atualiza_so_entre_marcadores() {
        let d = tempfile::tempdir().unwrap();
        let arquivo = d.path().join("CLAUDE.md");
        let original = format!("# Cabeçalho\n\n{MARCA_INICIO}\nvelho\n{MARCA_FIM}\n\nRodapé\n");
        std::fs::write(&arquivo, &original).unwrap();
        let bloco = gerar_bloco(&catalogo_de_teste(), None);

        let primeira = atualizar_arquivos(std::slice::from_ref(&arquivo), &bloco);
        assert_eq!(primeira[0].situacao, "atualizado");
        let texto = std::fs::read_to_string(&arquivo).unwrap();
        assert!(texto.starts_with("# Cabeçalho\n\n"));
        assert!(texto.ends_with("\n\nRodapé\n"));
        assert!(texto.contains(&bloco));
        assert!(!texto.contains("velho"));

        let segunda = atualizar_arquivos(std::slice::from_ref(&arquivo), &bloco);
        assert_eq!(segunda[0].situacao, "sem mudança");
    }

    #[test]
    fn sem_marcadores_nao_grava() {
        let d = tempfile::tempdir().unwrap();
        let arquivo = d.path().join("GEMINI.md");
        std::fs::write(&arquivo, "sem marcas\n").unwrap();
        let bloco = gerar_bloco(&catalogo_de_teste(), None);

        let resultado = atualizar_arquivos(std::slice::from_ref(&arquivo), &bloco);
        assert!(resultado[0].situacao.starts_with("sem marcadores"));
        assert_eq!(std::fs::read_to_string(&arquivo).unwrap(), "sem marcas\n");
    }

    #[test]
    fn arquivo_inexistente() {
        let d = tempfile::tempdir().unwrap();
        let arquivo = d.path().join("nao_existe.md");
        let bloco = gerar_bloco(&catalogo_de_teste(), None);

        let resultado = atualizar_arquivos(std::slice::from_ref(&arquivo), &bloco);
        assert_eq!(resultado[0].situacao, "arquivo não existe");
        assert!(!arquivo.exists());
    }

    #[test]
    fn mantem_crlf() {
        let d = tempfile::tempdir().unwrap();
        let arquivo = d.path().join("CLAUDE.md");
        let original = format!("antes\r\n{MARCA_INICIO}\r\nvelho\r\n{MARCA_FIM}\r\ndepois\r\n");
        std::fs::write(&arquivo, &original).unwrap();
        let bloco = gerar_bloco(&catalogo_de_teste(), None);

        let resultado = atualizar_arquivos(std::slice::from_ref(&arquivo), &bloco);
        assert_eq!(resultado[0].situacao, "atualizado");
        let texto = std::fs::read_to_string(&arquivo).unwrap();
        assert!(texto.contains(&bloco.replace('\n', "\r\n")));
        assert!(texto.contains("\r\n"));
        assert_eq!(texto.matches('\n').count(), texto.matches("\r\n").count());
        assert!(texto.starts_with("antes\r\n"));
        assert!(texto.ends_with("\r\ndepois\r\n"));
    }

    #[test]
    fn arquivos_padrao_monta_tres_caminhos() {
        let base = Path::new("cofre-teste");
        let arquivos = arquivos_padrao(base);
        assert_eq!(arquivos.len(), 3);
        assert_eq!(arquivos[0], base.join("CLAUDE.md"));
        assert_eq!(arquivos[1], base.join("GEMINI.md"));
        assert_eq!(
            arquivos[2],
            base.join("Knowledge")
                .join("Referências do Cofre")
                .join("Referência - AI Ecosystem.md")
        );
    }
}
