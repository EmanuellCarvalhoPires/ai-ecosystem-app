//! Varredura de notas do cofre e leitura de texto com tolerância a codificação.

use std::fs;
use std::path::{Path, PathBuf};

const IGNORAR_PASTAS: &[&str] = &[
    ".obsidian",
    ".trash",
    ".git",
    "scratch",
    "Legado",
    "node_modules",
    ".claude",
    ".agents",
];

const IGNORAR_SUBPASTAS_MCP: &[&str] = &["Tools", "Requests"];

/// Lê o conteúdo do arquivo como texto UTF-8 substituindo caracteres inválidos por U+FFFD. Retorna None se não abrir.
pub fn ler_texto(caminho: &Path) -> Option<String> {
    fs::read(caminho)
        .ok()
        .map(|bytes| String::from_utf8_lossy(&bytes).into_owned())
}

/// Lista todas as notas Markdown (.md) sob o cofre, em ordem alfabética de caminho,
/// ignorando pastas reservadas (.obsidian, .trash, .git, scratch, Legado, node_modules, .claude, .agents)
/// e subpastas Tools/Requests dentro de MCPs. A conferência é sobre o caminho relativo ao cofre.
pub fn listar_notas(cofre: &Path) -> Vec<PathBuf> {
    let mut notas = Vec::new();
    varrer_pasta(cofre, cofre, &mut notas);
    notas.sort();
    notas
}

fn varrer_pasta(raiz: &Path, atual: &Path, notas: &mut Vec<PathBuf>) {
    let Ok(entradas) = fs::read_dir(atual) else {
        return;
    };

    for entrada in entradas.flatten() {
        let caminho = entrada.path();
        let Ok(relativo) = caminho.strip_prefix(raiz) else {
            continue;
        };

        let partes: Vec<String> = relativo
            .components()
            .map(|c| c.as_os_str().to_string_lossy().into_owned())
            .collect();

        if partes.iter().any(|p| IGNORAR_PASTAS.contains(&p.as_str())) {
            continue;
        }

        let mut dentro_mcps = false;
        let mut ignorar_mcp = false;
        for p in &partes {
            if p == "MCPs" {
                dentro_mcps = true;
            } else if dentro_mcps && IGNORAR_SUBPASTAS_MCP.contains(&p.as_str()) {
                ignorar_mcp = true;
                break;
            }
        }
        if ignorar_mcp {
            continue;
        }

        let Ok(tipo) = entrada.file_type() else {
            continue;
        };

        if tipo.is_dir() {
            varrer_pasta(raiz, &caminho, notas);
        } else if tipo.is_file() {
            if let Some(ext) = caminho.extension() {
                if ext.to_string_lossy().eq_ignore_ascii_case("md") {
                    notas.push(caminho);
                }
            }
        }
    }
}
