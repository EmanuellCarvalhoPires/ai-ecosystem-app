//! Escopos da Memória curada (ADR 0032) e resolução do arquivo de cada um no cofre:
//!
//! - `user` → `Knowledge/Memoria/USER.md` (perfil do usuário);
//! - `memory` → `Knowledge/Memoria/MEMORY.md` (memória global de ambiente);
//! - `project` → `Projetos/<Projeto>/MEMORY.md` quando o Repositório tem Projeto ligado no cofre
//!   (arquivo `.graphify` com `projeto_caminho`), ou, sob demanda, `Knowledge/Memoria/Repos/<slug>.md`.

use std::fs;
use std::path::{Component, Path, PathBuf};

use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

use crate::erros::{ErroAprendizado, Resultado};

/// Pasta da Memória curada no cofre.
pub const PASTA_MEMORIA: &str = "Knowledge/Memoria";
/// Arquivo do perfil do usuário.
pub const ARQUIVO_USUARIO: &str = "USER.md";
/// Arquivo da memória global e da memória de cada Projeto.
pub const ARQUIVO_MEMORIA: &str = "MEMORY.md";
/// Subpasta das memórias de Repositórios sem Projeto no cofre.
pub const PASTA_REPOS: &str = "Repos";
/// Pasta dos Projetos no cofre.
pub const PASTA_PROJETOS: &str = "Projetos";
/// Extensão do arquivo que liga um Projeto ao seu Repositório.
const EXTENSAO_LIGACAO: &str = "graphify";
/// Profundidade máxima da busca por ligações dentro de `Projetos/`.
const PROFUNDIDADE_LIGACOES: usize = 4;

/// Escopo da Memória curada.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Escopo {
    /// Perfil global do usuário (`USER.md`).
    Usuario,
    /// Memória global de ambiente (`MEMORY.md`).
    Global,
    /// Memória de um Projeto ou Repositório.
    Projeto,
}

impl Escopo {
    /// Todos os escopos, na ordem do Snapshot congelado.
    pub const TODOS: [Escopo; 3] = [Escopo::Usuario, Escopo::Global, Escopo::Projeto];

    /// Lê o escopo dos argumentos da tool (`user`, `memory`, `project`, com sinônimos em português).
    pub fn de_texto(texto: &str) -> Option<Escopo> {
        match texto.trim().to_lowercase().as_str() {
            "user" | "usuario" | "usuário" | "perfil" => Some(Escopo::Usuario),
            "memory" | "global" | "memoria" | "memória" => Some(Escopo::Global),
            "project" | "projeto" | "repo" | "repositorio" | "repositório" => {
                Some(Escopo::Projeto)
            }
            _ => None,
        }
    }

    /// Id do escopo na tool (`user`, `memory` ou `project`).
    pub fn id(self) -> &'static str {
        match self {
            Escopo::Usuario => "user",
            Escopo::Global => "memory",
            Escopo::Projeto => "project",
        }
    }
}

/// Arquivo da Memória curada de um escopo, já resolvido no cofre.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct AlvoMemoria {
    pub escopo: Escopo,
    /// Caminho relativo ao cofre, com `/`.
    pub relativo: String,
    /// Caminho absoluto no disco.
    #[serde(skip)]
    pub absoluto: PathBuf,
    /// Nome da pasta do Projeto em `Projetos/`, quando houver.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub projeto: Option<String>,
    /// Raiz do Repositório que levou a este arquivo, quando veio de um caminho.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub repositorio: Option<String>,
    /// Verdadeiro no fallback `Knowledge/Memoria/Repos/<slug>.md` (criado só ao gravar).
    pub sob_demanda: bool,
}

fn alvo_fixo(cofre: &Path, escopo: Escopo, arquivo: &str) -> AlvoMemoria {
    let relativo = format!("{PASTA_MEMORIA}/{arquivo}");
    AlvoMemoria {
        escopo,
        absoluto: absoluto(cofre, &relativo),
        relativo,
        projeto: None,
        repositorio: None,
        sob_demanda: false,
    }
}

fn absoluto(cofre: &Path, relativo: &str) -> PathBuf {
    relativo
        .split('/')
        .fold(cofre.to_path_buf(), |acc, parte| acc.join(parte))
}

/// `Knowledge/Memoria/USER.md`.
pub fn alvo_usuario(cofre: &Path) -> AlvoMemoria {
    alvo_fixo(cofre, Escopo::Usuario, ARQUIVO_USUARIO)
}

/// `Knowledge/Memoria/MEMORY.md`.
pub fn alvo_global(cofre: &Path) -> AlvoMemoria {
    alvo_fixo(cofre, Escopo::Global, ARQUIVO_MEMORIA)
}

/// Resolve a memória do escopo `project`: pelo nome da pasta do Projeto (`projeto`) ou pelo
/// caminho de trabalho (`diretorio`, de onde sai a raiz do Repositório).
pub fn alvo_projeto(
    cofre: &Path,
    projeto: Option<&str>,
    diretorio: Option<&Path>,
) -> Resultado<AlvoMemoria> {
    if let Some(nome) = projeto.map(str::trim).filter(|n| !n.is_empty()) {
        return alvo_de_projeto_nomeado(cofre, nome);
    }
    let Some(diretorio) = diretorio.filter(|d| !d.as_os_str().is_empty()) else {
        return Err(ErroAprendizado::Invalido(
            "o escopo `project` precisa de `repo` (caminho absoluto do Repositório ou da pasta de trabalho) ou de `project` (nome da pasta do Projeto em Projetos/)".to_string(),
        ));
    };
    if !diretorio.is_absolute() {
        return Err(ErroAprendizado::Invalido(format!(
            "`repo` precisa ser um caminho absoluto (recebido {})",
            diretorio.display()
        )));
    }
    let raiz = raiz_repositorio(diretorio);
    let raiz_norm = normalizar_caminho(&raiz);
    let dir_norm = normalizar_caminho(diretorio);

    if let Some(pasta) = projeto_ligado(cofre, &raiz_norm, &dir_norm) {
        let relativo = format!("{pasta}/{ARQUIVO_MEMORIA}");
        let nome = pasta
            .strip_prefix(&format!("{PASTA_PROJETOS}/"))
            .unwrap_or(&pasta)
            .to_string();
        return Ok(AlvoMemoria {
            escopo: Escopo::Projeto,
            absoluto: absoluto(cofre, &relativo),
            relativo,
            projeto: Some(nome),
            repositorio: Some(raiz_norm),
            sob_demanda: false,
        });
    }

    let relativo = format!(
        "{PASTA_MEMORIA}/{PASTA_REPOS}/{}.md",
        slug_repositorio(&raiz, &raiz_norm)
    );
    Ok(AlvoMemoria {
        escopo: Escopo::Projeto,
        absoluto: absoluto(cofre, &relativo),
        relativo,
        projeto: None,
        repositorio: Some(raiz_norm),
        sob_demanda: true,
    })
}

fn alvo_de_projeto_nomeado(cofre: &Path, nome: &str) -> Resultado<AlvoMemoria> {
    let valido = Path::new(nome)
        .components()
        .all(|c| matches!(c, Component::Normal(_)))
        && !nome.contains(['/', '\\', ':']);
    if !valido {
        return Err(ErroAprendizado::Invalido(format!(
            "`project` precisa ser o nome de uma pasta em Projetos/ (recebido \"{nome}\")"
        )));
    }
    let relativo_pasta = format!("{PASTA_PROJETOS}/{nome}");
    if !absoluto(cofre, &relativo_pasta).is_dir() {
        return Err(ErroAprendizado::Invalido(format!(
            "o Projeto \"{nome}\" não existe em Projetos/ do cofre; use `repo` com o caminho do Repositório para a memória sob demanda"
        )));
    }
    let relativo = format!("{relativo_pasta}/{ARQUIVO_MEMORIA}");
    Ok(AlvoMemoria {
        escopo: Escopo::Projeto,
        absoluto: absoluto(cofre, &relativo),
        relativo,
        projeto: Some(nome.to_string()),
        repositorio: None,
        sob_demanda: false,
    })
}

/// Raiz do Repositório: o ancestral mais próximo com `.git`; sem ele, a própria pasta.
pub fn raiz_repositorio(diretorio: &Path) -> PathBuf {
    diretorio
        .ancestors()
        .find(|p| p.join(".git").exists())
        .unwrap_or(diretorio)
        .to_path_buf()
}

/// Forma comparável de um caminho: canônico quando existe, sem o prefixo `\\?\`, com `/` e, no
/// Windows, em minúsculas.
pub fn normalizar_caminho(caminho: &Path) -> String {
    let canonico = fs::canonicalize(caminho).unwrap_or_else(|_| caminho.to_path_buf());
    let mut texto = canonico.to_string_lossy().replace('\\', "/");
    if let Some(resto) = texto.strip_prefix("//?/UNC/") {
        texto = format!("//{resto}");
    } else if let Some(resto) = texto.strip_prefix("//?/") {
        texto = resto.to_string();
    }
    while texto.len() > 1 && texto.ends_with('/') && !texto.ends_with(":/") {
        texto.pop();
    }
    if cfg!(windows) {
        texto.to_lowercase()
    } else {
        texto
    }
}

/// Pasta do Projeto (relativa ao cofre) ligada ao Repositório, pela ligação `.graphify` de maior
/// caminho que contém a pasta de trabalho.
fn projeto_ligado(cofre: &Path, raiz_norm: &str, dir_norm: &str) -> Option<String> {
    let mut ligacoes = Vec::new();
    coletar_ligacoes(&cofre.join(PASTA_PROJETOS), 0, &mut ligacoes);
    ligacoes.sort();
    let mut melhor: Option<(usize, String)> = None;
    for arquivo in ligacoes {
        let Some(caminho_projeto) = ler_ligacao(&arquivo) else {
            continue;
        };
        let alvo = normalizar_caminho(Path::new(&caminho_projeto));
        let cobre = |p: &str| p == alvo || p.starts_with(&format!("{alvo}/"));
        if !(cobre(raiz_norm) || cobre(dir_norm)) {
            continue;
        }
        let Some(pasta) = arquivo.parent().and_then(|p| relativo_ao_cofre(cofre, p)) else {
            continue;
        };
        if melhor.as_ref().is_none_or(|(tam, _)| alvo.len() > *tam) {
            melhor = Some((alvo.len(), pasta));
        }
    }
    melhor.map(|(_, pasta)| pasta)
}

fn coletar_ligacoes(pasta: &Path, profundidade: usize, saida: &mut Vec<PathBuf>) {
    if profundidade > PROFUNDIDADE_LIGACOES {
        return;
    }
    let Ok(entradas) = fs::read_dir(pasta) else {
        return;
    };
    for entrada in entradas.flatten() {
        let caminho = entrada.path();
        let nome = entrada.file_name().to_string_lossy().to_string();
        if nome.starts_with('.') && !nome.ends_with(EXTENSAO_LIGACAO) {
            continue;
        }
        match entrada.file_type() {
            Ok(tipo) if tipo.is_dir() => coletar_ligacoes(&caminho, profundidade + 1, saida),
            Ok(tipo)
                if tipo.is_file()
                    && caminho
                        .extension()
                        .is_some_and(|e| e.eq_ignore_ascii_case(EXTENSAO_LIGACAO)) =>
            {
                saida.push(caminho);
            }
            _ => {}
        }
    }
}

fn ler_ligacao(arquivo: &Path) -> Option<String> {
    let texto = fs::read_to_string(arquivo).ok()?;
    let valor: serde_json::Value = serde_json::from_str(&texto).ok()?;
    valor
        .get("projeto_caminho")
        .and_then(|v| v.as_str())
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_string)
}

fn relativo_ao_cofre(cofre: &Path, pasta: &Path) -> Option<String> {
    let rel = pasta.strip_prefix(cofre).ok()?;
    let partes: Vec<String> = rel
        .components()
        .map(|c| c.as_os_str().to_string_lossy().to_string())
        .collect();
    (!partes.is_empty()).then(|| partes.join("/"))
}

/// Nome do arquivo de memória de um Repositório sem Projeto: nome da pasta + 8 dígitos do hash do
/// caminho normalizado (evita colisão entre pastas de mesmo nome).
pub fn slug_repositorio(raiz: &Path, raiz_norm: &str) -> String {
    let nome = raiz
        .file_name()
        .map(|n| n.to_string_lossy().to_lowercase())
        .unwrap_or_default();
    let mut slug: String = nome
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || c == '-' || c == '_' {
                c
            } else {
                '-'
            }
        })
        .collect();
    slug = slug.trim_matches('-').chars().take(40).collect();
    if slug.is_empty() {
        slug = "repositorio".to_string();
    }
    let hash = hex::encode(Sha256::digest(raiz_norm.as_bytes()));
    format!("{slug}-{}", &hash[..8])
}

#[cfg(test)]
mod testes {
    use super::*;

    #[test]
    fn escopo_de_texto_aceita_ids_e_sinonimos() {
        assert_eq!(Escopo::de_texto("user"), Some(Escopo::Usuario));
        assert_eq!(Escopo::de_texto("MEMORY"), Some(Escopo::Global));
        assert_eq!(Escopo::de_texto("projeto"), Some(Escopo::Projeto));
        assert_eq!(Escopo::de_texto("outro"), None);
    }

    #[test]
    fn slug_e_estavel_e_sem_caracteres_estranhos() {
        let raiz = Path::new("C:/Repos/Meu App (v2)");
        let a = slug_repositorio(raiz, "c:/repos/meu app (v2)");
        let b = slug_repositorio(raiz, "c:/repos/meu app (v2)");
        assert_eq!(a, b);
        assert!(a.starts_with("meu-app--v2-"));
        assert!(a
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_'));
    }

    #[test]
    fn projeto_nomeado_recusa_caminho() {
        let dir = tempfile::tempdir().unwrap();
        assert!(alvo_projeto(dir.path(), Some("../fora"), None).is_err());
        assert!(alvo_projeto(dir.path(), Some("a/b"), None).is_err());
    }
}
