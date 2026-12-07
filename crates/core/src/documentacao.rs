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

/// Prévia da inserção dos marcadores ao final de um arquivo sem eles (não altera o disco).
#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
pub struct PreviaInsercaoMarcadores {
    pub caminho: String,
    pub contexto_final: String,
    pub trecho_adicionado: String,
    pub fim_de_linha: String,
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

/// Fim de linha predominante no arquivo: preserva CRLF se presente, senão LF.
fn detectar_fim_de_linha(texto: &str) -> &'static str {
    if texto.contains("\r\n") {
        "\r\n"
    } else {
        "\n"
    }
}

/// Aplica o fim de linha escolhido ao bloco gerado (que usa "\n").
fn normalizar_bloco_eol(bloco: &str, eol: &str) -> String {
    if eol == "\r\n" {
        bloco.replace('\n', "\r\n")
    } else {
        bloco.to_string()
    }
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

/// Monta o novo texto com os marcadores + bloco ao final do arquivo, preservando o fim de linha.
/// Devolve `None` se o texto já contém ambos os marcadores.
pub fn montar_insercao_marcadores(texto: &str, bloco: &str) -> Option<(String, String)> {
    let eol = detectar_fim_de_linha(texto);
    let bloco_do_arquivo = normalizar_bloco_eol(bloco, eol);
    if aplicar_bloco(texto, &bloco_do_arquivo).is_some() {
        return None;
    }
    let separador = if texto.is_empty() || texto.ends_with("\r\n\r\n") || texto.ends_with("\n\n") {
        String::new()
    } else if texto.ends_with("\r\n") || texto.ends_with('\n') {
        eol.to_string()
    } else {
        format!("{eol}{eol}")
    };
    let trecho_adicionado = format!("{bloco_do_arquivo}{eol}");
    let novo = format!("{texto}{separador}{trecho_adicionado}");
    Some((novo, trecho_adicionado))
}

/// Confere se o caminho corresponde a um dos arquivos padrão do cofre (evita escrita arbitrária).
fn validar_arquivo_padrao(pasta_cofre: &Path, caminho: &Path) -> Result<PathBuf, String> {
    let padroes = arquivos_padrao(pasta_cofre);
    let alvo_canonico = std::fs::canonicalize(caminho).ok();
    for padrao in padroes {
        if padrao == caminho {
            return Ok(padrao);
        }
        if let (Some(a), Ok(p)) = (&alvo_canonico, std::fs::canonicalize(&padrao)) {
            if a == &p {
                return Ok(padrao);
            }
        }
    }
    Err("Só é permitido inserir marcadores nos arquivos padrão de instruções do cofre.".to_string())
}

/// Monta a prévia da inserção de marcadores para confirmação explícita do usuário, sem gravar no disco.
pub fn previa_insercao_marcadores(
    pasta_cofre: &Path,
    caminho: &Path,
    bloco: &str,
) -> Result<PreviaInsercaoMarcadores, String> {
    let arquivo = validar_arquivo_padrao(pasta_cofre, caminho)?;
    let texto = std::fs::read_to_string(&arquivo).map_err(|e| {
        if e.kind() == std::io::ErrorKind::NotFound {
            "O arquivo não existe no cofre.".to_string()
        } else {
            format!("Não foi possível ler o arquivo: {e}")
        }
    })?;
    let eol = detectar_fim_de_linha(&texto);
    let (_, trecho_adicionado) = montar_insercao_marcadores(&texto, bloco).ok_or_else(|| {
        "Este arquivo já possui os marcadores do catálogo. Rode \"Gerar catálogo\" para atualizá-lo."
            .to_string()
    })?;
    let linhas: Vec<&str> = texto.lines().collect();
    let inicio_contexto = linhas.len().saturating_sub(6);
    let contexto_final = linhas[inicio_contexto..].join("\n");
    Ok(PreviaInsercaoMarcadores {
        caminho: arquivo.display().to_string(),
        contexto_final,
        trecho_adicionado: trecho_adicionado.replace("\r\n", "\n"),
        fim_de_linha: if eol == "\r\n" {
            "CRLF".to_string()
        } else {
            "LF".to_string()
        },
    })
}

/// Insere os marcadores e o bloco no arquivo (só após confirmação explícita na interface), preservando o fim de linha.
pub fn inserir_marcadores_arquivo(
    pasta_cofre: &Path,
    caminho: &Path,
    bloco: &str,
) -> Result<ResultadoArquivo, String> {
    let arquivo = validar_arquivo_padrao(pasta_cofre, caminho)?;
    let texto = std::fs::read_to_string(&arquivo).map_err(|e| {
        if e.kind() == std::io::ErrorKind::NotFound {
            "O arquivo não existe no cofre.".to_string()
        } else {
            format!("Não foi possível ler o arquivo: {e}")
        }
    })?;
    let eol = detectar_fim_de_linha(&texto);
    let bloco_do_arquivo = normalizar_bloco_eol(bloco, eol);
    let novo = match aplicar_bloco(&texto, &bloco_do_arquivo) {
        Some(atualizado) => atualizado,
        None => {
            let (inserido, _) = montar_insercao_marcadores(&texto, bloco).ok_or_else(|| {
                "Não foi possível preparar a inserção dos marcadores.".to_string()
            })?;
            inserido
        }
    };
    let situacao = if novo == texto {
        "sem mudança".to_string()
    } else {
        pastas::gravar_atomico(&arquivo, novo.as_bytes())
            .map_err(|e| format!("Não foi possível gravar o arquivo: {e}"))?;
        "atualizado".to_string()
    };
    Ok(ResultadoArquivo {
        caminho: arquivo.display().to_string(),
        situacao,
    })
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
        // Fora da lista padrão e ausente do catálogo: não entra.
        assert!(!linha.contains("sticky_create"));
        assert!(!linha.contains("git_commit"));
        assert!(!linha.contains("jira_get_issue"));
    }

    fn extrair_ids_expostos_do_bloco(bloco: &str) -> Vec<String> {
        let linha = bloco
            .lines()
            .find(|l| l.starts_with("**Expostas direto**"))
            .expect("linha de expostas direto ausente");
        let (_, resto) = linha
            .split_once("): ")
            .expect("formato esperado: **Expostas direto** (...): ...");
        resto
            .trim_end_matches('.')
            .split(", ")
            .map(|item| item.trim_matches('`').to_string())
            .collect()
    }

    #[test]
    fn bloco_lista_exatamente_expostas_do_app_e_expostas_padrao_presentes() {
        let mut itens: Vec<ToolCatalogo> = crate::unificacao::EXPOSTAS_PADRAO
            .iter()
            .map(|id| tool(id, "ai-ecosystem", "core", "indice", "tool"))
            .collect();
        // Extras que não entram: tools de índice fora da lista padrão e alias oculto mesmo como fixa.
        itens.push(tool(
            "sticky_create",
            "ai-ecosystem-sticky",
            "sticky",
            "indice",
            "tool",
        ));
        itens.push(tool(
            "git_commit",
            "ai-git-tools",
            "git/escrita",
            "indice",
            "tool",
        ));
        itens.push(tool(
            "code_search",
            "ai-ecosystem-codigo",
            "codigo",
            "indice",
            "tool",
        ));
        itens.push(tool(
            "read_table",
            "ai-vault-search",
            "busca",
            "fixa",
            "tool",
        ));

        let catalogo = Catalogo::a_partir_de(itens);
        let bloco = gerar_bloco(&catalogo, None);
        let listadas = extrair_ids_expostos_do_bloco(&bloco);

        let esperado: Vec<String> = crate::unificacao::EXPOSTAS
            .iter()
            .chain(crate::unificacao::EXPOSTAS_PADRAO.iter())
            .map(|id| (*id).to_string())
            .collect();

        assert_eq!(listadas, esperado);
        assert_eq!(
            listadas.len(),
            crate::unificacao::EXPOSTAS.len() + crate::unificacao::EXPOSTAS_PADRAO.len()
        );
    }

    #[test]
    fn bloco_inclui_fixa_extra_e_so_subconjunto_presente_de_expostas_padrao() {
        let catalogo = Catalogo::a_partir_de(vec![
            tool(
                "git_status",
                "ai-git-tools",
                "git/leitura",
                "indice",
                "tool",
            ),
            tool(
                "app_notificar",
                "ai-ecosystem-notificacoes",
                "notificacoes",
                "indice",
                "tool",
            ),
            tool("modulo_extra_tool", "modulo-extra", "extra", "fixa", "tool"),
            tool("tools_find", "ai-ecosystem", "descoberta", "fixa", "tool"),
            tool(
                "git_commit",
                "ai-git-tools",
                "git/escrita",
                "indice",
                "tool",
            ),
        ]);

        let bloco = gerar_bloco(&catalogo, Some("AI-Ecosystem"));
        let listadas = extrair_ids_expostos_do_bloco(&bloco);

        assert_eq!(
            listadas,
            vec![
                "search",
                "find",
                "get_section",
                "tools_run",
                "modulo_extra_tool",
                "app_notificar",
                "git_status",
            ]
        );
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

    #[test]
    fn previa_insercao_nao_altera_arquivo_no_disco() {
        let d = tempfile::tempdir().unwrap();
        let arquivo = d.path().join("GEMINI.md");
        std::fs::write(&arquivo, "# Regras\nTexto inicial\n").unwrap();
        let bloco = gerar_bloco(&catalogo_de_teste(), None);

        let previa = previa_insercao_marcadores(d.path(), &arquivo, &bloco).unwrap();
        assert_eq!(previa.fim_de_linha, "LF");
        assert!(previa.contexto_final.contains("Texto inicial"));
        assert!(previa.trecho_adicionado.contains(MARCA_INICIO));
        assert!(previa.trecho_adicionado.contains(MARCA_FIM));
        assert_eq!(
            std::fs::read_to_string(&arquivo).unwrap(),
            "# Regras\nTexto inicial\n"
        );
    }

    #[test]
    fn inserir_marcadores_preserva_conteudo_e_crlf() {
        let d = tempfile::tempdir().unwrap();
        let arquivo = d.path().join("CLAUDE.md");
        std::fs::write(&arquivo, "# Instruções\r\nLinha final\r\n").unwrap();
        let bloco = gerar_bloco(&catalogo_de_teste(), None);

        let resultado = inserir_marcadores_arquivo(d.path(), &arquivo, &bloco).unwrap();
        assert_eq!(resultado.situacao, "atualizado");

        let texto = std::fs::read_to_string(&arquivo).unwrap();
        assert!(texto.starts_with("# Instruções\r\nLinha final\r\n\r\n"));
        assert!(texto.contains(MARCA_INICIO));
        assert!(texto.contains(MARCA_FIM));
        assert_eq!(texto.matches('\n').count(), texto.matches("\r\n").count());
    }

    #[test]
    fn inserir_marcadores_recusa_arquivo_fora_dos_padrao() {
        let d = tempfile::tempdir().unwrap();
        let outro = d.path().join("Outro.md");
        std::fs::write(&outro, "conteudo\n").unwrap();
        let bloco = gerar_bloco(&catalogo_de_teste(), None);

        assert!(previa_insercao_marcadores(d.path(), &outro, &bloco).is_err());
        assert!(inserir_marcadores_arquivo(d.path(), &outro, &bloco).is_err());
        assert_eq!(std::fs::read_to_string(&outro).unwrap(), "conteudo\n");
    }
}
