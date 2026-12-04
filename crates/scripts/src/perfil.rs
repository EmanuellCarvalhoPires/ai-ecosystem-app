//! Montador do perfil "Sobre mim" a partir de notas ligadas ao MOC no cofre.

use std::fs;
use std::path::{Path, PathBuf};

use regex::Regex;
use serde_json::json;

use crate::frontmatter::normalizar_quebras;
use crate::notas::ler_texto;

/// Configuração do extrator de perfil do usuário.
#[derive(Debug, Clone)]
pub struct ConfigPerfil {
    /// Nome do MOC (ex.: "MOC - Sobre mim").
    pub moc: String,
    /// Subpasta preferencial do perfil (ex.: "Sobre mim").
    pub pasta: String,
    /// Nomes de notas excluídas do perfil (ex.: dados sensíveis).
    pub excluir: Vec<String>,
    /// Limite máximo de caracteres do texto final.
    pub limite: usize,
}

impl From<&ai_ecosystem_core::config::ConfigScripts> for ConfigPerfil {
    fn from(cfg: &ai_ecosystem_core::config::ConfigScripts) -> Self {
        Self {
            moc: cfg.perfil_moc.clone(),
            pasta: cfg.perfil_pasta.clone(),
            excluir: cfg.perfil_excluir.clone(),
            limite: cfg.perfil_limite_caracteres,
        }
    }
}

/// Extrai (frontmatter, resto) de um texto.
fn extrair_frontmatter(texto: &str) -> (&str, &str) {
    let re = Regex::new(r"(?s)^---\n(.*?)\n---\n?").unwrap();
    if let Some(m) = re.find(texto) {
        let caps = re.captures(texto).unwrap();
        let fm = caps.get(1).map(|c| c.as_str()).unwrap_or("");
        let resto = &texto[m.end()..];
        (fm, resto)
    } else {
        ("", texto)
    }
}

/// Localiza todas as notas Markdown sob `raiz` ligadas ao `moc` e não presentes em `excluir`,
/// pulando pastas ou arquivos ocultos (que começam com '.').
pub fn filhas(raiz: &Path, moc: &str, excluir: &[String]) -> Vec<PathBuf> {
    let mut achadas = Vec::new();
    varrer_filhas(raiz, raiz, moc, excluir, &mut achadas);

    achadas.sort_by(|a, b| {
        let a_str = a.to_string_lossy();
        let b_str = b.to_string_lossy();
        let a_claude = a_str.contains("Perfil para o Claude");
        let b_claude = b_str.contains("Perfil para o Claude");
        match (a_claude, b_claude) {
            (true, false) => std::cmp::Ordering::Less,
            (false, true) => std::cmp::Ordering::Greater,
            _ => {
                let a_stem = a.file_stem().and_then(|s| s.to_str()).unwrap_or("");
                let b_stem = b.file_stem().and_then(|s| s.to_str()).unwrap_or("");
                a_stem.cmp(b_stem)
            }
        }
    });

    achadas
}

fn varrer_filhas(
    raiz: &Path,
    atual: &Path,
    moc: &str,
    excluir: &[String],
    achadas: &mut Vec<PathBuf>,
) {
    let Ok(entradas) = fs::read_dir(atual) else {
        return;
    };

    let moc_link = format!("[[{moc}]]");

    for entrada in entradas.flatten() {
        let caminho = entrada.path();
        let Ok(relativo) = caminho.strip_prefix(raiz) else {
            continue;
        };

        let tem_oculto = relativo
            .components()
            .any(|c| c.as_os_str().to_string_lossy().starts_with('.'));
        if tem_oculto {
            continue;
        }

        let Ok(tipo) = entrada.file_type() else {
            continue;
        };

        if tipo.is_dir() {
            varrer_filhas(raiz, &caminho, moc, excluir, achadas);
        } else if tipo.is_file() {
            let eh_md = caminho
                .extension()
                .map(|ext| ext.to_string_lossy().eq_ignore_ascii_case("md"))
                .unwrap_or(false);

            if !eh_md {
                continue;
            }

            let stem = caminho
                .file_stem()
                .and_then(|s| s.to_str())
                .unwrap_or("")
                .to_string();

            if excluir.iter().any(|e| e == &stem) {
                continue;
            }

            let Some(texto_bruto) = ler_texto(&caminho) else {
                continue;
            };
            let texto = normalizar_quebras(&texto_bruto);
            let (fm, _) = extrair_frontmatter(&texto);

            if fm.contains(&moc_link) {
                achadas.push(caminho);
            }
        }
    }
}

/// Monta o texto de perfil consolidado lendo as notas vinculadas ao MOC e respeitando o limite em caracteres.
pub fn montar_perfil(cofre: &Path, cfg: &ConfigPerfil) -> String {
    let mut notas = Vec::new();
    let pasta_perfil = cofre.join(&cfg.pasta);
    if pasta_perfil.is_dir() {
        notas = filhas(&pasta_perfil, &cfg.moc, &cfg.excluir);
    }
    if notas.is_empty() {
        notas = filhas(cofre, &cfg.moc, &cfg.excluir);
    }

    let mut partes = vec![
        "# Perfil do usuário (notas ligadas ao MOC - Sobre mim)".to_string(),
        "Lido automaticamente no início da sessão. Use para entender o usuário; \
        registre novas informações nas notas de categoria, como manda o CLAUDE.md."
            .to_string(),
    ];

    for nota in notas {
        let stem = nota
            .file_stem()
            .and_then(|s| s.to_str())
            .unwrap_or("")
            .to_string();

        let Some(texto_bruto) = ler_texto(&nota) else {
            continue;
        };
        let texto = normalizar_quebras(&texto_bruto);
        let (_, corpo) = extrair_frontmatter(&texto);
        let corpo_aparado = corpo.trim();

        partes.push(format!("\n## Nota: {stem}\n{corpo_aparado}"));
    }

    let consolidado = partes.join("\n");
    consolidado.chars().take(cfg.limite).collect()
}

/// Gera o payload JSON de contexto para Claude Code (hook SessionStart).
pub fn json_claude(contexto: &str) -> serde_json::Value {
    json!({
        "hookSpecificOutput": {
            "hookEventName": "SessionStart",
            "additionalContext": contexto
        }
    })
}

/// Gera o payload JSON de contexto para Antigravity.
pub fn json_antigravity(contexto: &str) -> serde_json::Value {
    json!({
        "injectSteps": [
            {
                "systemMessage": {
                    "systemMessage": contexto
                }
            }
        ]
    })
}
