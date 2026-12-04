//! Coleta de scripts declarados por notas do cofre e listagem de scripts executáveis permitidos.

use regex::Regex;
use serde::Serialize;
use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;

use crate::linguagem::Linguagem;

/// Representação de um script disponível e aprovado para execução no cofre.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct ScriptListado {
    pub caminho: String,
    pub linguagem: Linguagem,
}

/// Normaliza um caminho relativo ao cofre, rejeitando navegações com `..` e unidades absolutas.
pub fn caminho_do_cofre(valor: &str) -> Option<String> {
    let valor_limpo = valor.trim().replace('\\', "/");
    let partes: Vec<&str> = valor_limpo
        .split('/')
        .map(|p| p.trim())
        .filter(|p| !p.is_empty() && *p != ".")
        .collect();

    if partes.is_empty() {
        return None;
    }

    if partes.contains(&"..") {
        return None;
    }

    let primeiro = partes[0];
    if primeiro.len() == 2
        && primeiro.as_bytes()[0].is_ascii_alphabetic()
        && primeiro.as_bytes()[1] == b':'
    {
        return None;
    }

    Some(partes.join("/"))
}

/// Coleta todos os caminhos de scripts declarados nas notas do cofre via tag `mcp/script` ou metadados de tool.
pub fn coletar_declarados(cofre: &Path) -> Vec<String> {
    let notas = crate::notas::listar_notas(cofre);
    let mut encontrados = BTreeSet::new();

    let re_corpo_tags = Regex::new(r"#([a-zA-Z0-9_\-\/]+)").unwrap();

    for caminho_nota in notas {
        let Some(conteudo) = crate::notas::ler_texto(&caminho_nota) else {
            continue;
        };

        let props = crate::frontmatter::ler_props(&conteudo);

        // Regra 1: script_id (texto não vazio) e script_path (texto)
        let script_id = props
            .get("script_id")
            .and_then(|v| v.como_texto())
            .map(|s| s.trim())
            .filter(|s| !s.is_empty());
        let script_path = props
            .get("script_path")
            .and_then(|v| v.como_texto())
            .map(|s| s.trim());

        if let (Some(_), Some(caminho)) = (script_id, script_path) {
            if let Some(normalizado) = caminho_do_cofre(caminho) {
                encontrados.insert(normalizado);
            }
            continue;
        }

        // Regra 2: script é texto e tags incluem "mcp/script"
        let script = props
            .get("script")
            .and_then(|v| v.como_texto())
            .map(|s| s.trim());

        if let Some(caminho) = script {
            let mut todas_tags = Vec::new();

            for chave in &["tags", "tag"] {
                if let Some(valor) = props.get(*chave) {
                    for item in valor.como_lista() {
                        for sub in item.split([' ', ',', ';']) {
                            let tag_limpa = sub.trim().trim_start_matches('#').to_ascii_lowercase();
                            if !tag_limpa.is_empty() {
                                todas_tags.push(tag_limpa);
                            }
                        }
                    }
                }
            }

            let corpo = crate::frontmatter::corpo_da_nota(&conteudo);
            for cap in re_corpo_tags.captures_iter(&corpo) {
                if let Some(m) = cap.get(1) {
                    let tag_corpo = m.as_str().trim_start_matches('#').to_ascii_lowercase();
                    if !tag_corpo.is_empty() {
                        todas_tags.push(tag_corpo);
                    }
                }
            }

            if todas_tags.iter().any(|t| t == "mcp/script") {
                if let Some(normalizado) = caminho_do_cofre(caminho) {
                    encontrados.insert(normalizado);
                }
            }
        }
    }

    encontrados.into_iter().collect()
}

/// Lista os scripts permitidos contidos nas pastas autorizadas e os declarados existentes.
pub fn listar_scripts(
    cofre: &Path,
    pastas_permitidas: &[String],
    declarados: &[String],
) -> Vec<ScriptListado> {
    let mut encontrados: BTreeMap<String, ScriptListado> = BTreeMap::new();
    let mut total_arquivos = 0;

    for pasta in pastas_permitidas {
        let Some(rel_pasta) = caminho_do_cofre(pasta) else {
            continue;
        };
        varrer_scripts_pasta(cofre, &rel_pasta, 0, &mut total_arquivos, &mut encontrados);
    }

    for decl in declarados {
        let Some(rel) = caminho_do_cofre(decl) else {
            continue;
        };
        if encontrados.contains_key(&rel) {
            continue;
        }
        let Some(linguagem) = Linguagem::inferir_do_caminho(&rel) else {
            continue;
        };
        let caminho_abs = cofre.join(&rel);
        if caminho_abs.is_file() {
            encontrados.insert(
                rel.clone(),
                ScriptListado {
                    caminho: rel,
                    linguagem,
                },
            );
        }
    }

    let mut lista: Vec<ScriptListado> = encontrados.into_values().collect();
    lista.sort_by(|a, b| a.caminho.cmp(&b.caminho));
    lista
}

fn varrer_scripts_pasta(
    cofre: &Path,
    rel_atual: &str,
    profundidade: usize,
    total_arquivos: &mut usize,
    encontrados: &mut BTreeMap<String, ScriptListado>,
) {
    if profundidade > 6 || *total_arquivos >= 500 {
        return;
    }

    let pasta_abs = cofre.join(rel_atual);
    let Ok(entradas) = std::fs::read_dir(&pasta_abs) else {
        return;
    };

    let mut itens: Vec<std::fs::DirEntry> = entradas.flatten().collect();
    itens.sort_by(|a, b| {
        a.file_name()
            .to_string_lossy()
            .to_ascii_lowercase()
            .cmp(&b.file_name().to_string_lossy().to_ascii_lowercase())
    });

    for entrada in itens {
        if *total_arquivos >= 500 {
            break;
        }
        let nome = entrada.file_name().to_string_lossy().into_owned();
        if nome.starts_with('.') || nome == "node_modules" {
            continue;
        }

        let rel_item = if rel_atual.is_empty() {
            nome.clone()
        } else {
            format!("{}/{}", rel_atual, nome)
        };

        let Ok(tipo) = entrada.file_type() else {
            continue;
        };

        if tipo.is_dir() {
            varrer_scripts_pasta(
                cofre,
                &rel_item,
                profundidade + 1,
                total_arquivos,
                encontrados,
            );
        } else if tipo.is_file() {
            if let Some(linguagem) = Linguagem::inferir_do_caminho(&nome) {
                if !encontrados.contains_key(&rel_item) {
                    encontrados.insert(
                        rel_item.clone(),
                        ScriptListado {
                            caminho: rel_item,
                            linguagem,
                        },
                    );
                    *total_arquivos += 1;
                }
            }
        }
    }
}
