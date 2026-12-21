//! Funções da tela **Aprendizado** (AIE-250): memórias de Projeto/Repositório existentes, alvo por
//! caminho relativo (só os quatro formatos da Memória curada), edição pela interface e o antes e
//! depois de uma entrada do Registro de mutações.

use std::fs;
use std::path::Path;

use serde::Serialize;

use crate::erros::{ErroAprendizado, Resultado};
use crate::escopo::{
    alvo_global, alvo_usuario, AlvoMemoria, Escopo, ARQUIVO_MEMORIA, PASTA_MEMORIA, PASTA_PROJETOS,
    PASTA_REPOS,
};
use crate::memoria::{ler_documento, percentual};
use crate::registro::{EntradaMutacao, RegistroMutacoes};

/// Maior texto devolvido no antes/depois (caracteres).
pub const LIMITE_DETALHE: usize = 200_000;

/// Uma memória de Projeto ou Repositório que já existe no cofre.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct MemoriaProjeto {
    /// Caminho relativo ao cofre, com `/`.
    pub relativo: String,
    /// Pasta do Projeto em `Projetos/`, quando for o caso.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub projeto: Option<String>,
    /// Repositório do fallback sob demanda (frontmatter `repositorio`), quando for o caso.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub repositorio: Option<String>,
    pub caracteres: usize,
    pub orcamento: usize,
    pub percentual: usize,
    pub entradas: usize,
}

/// Antes e depois de uma entrada do Registro de mutações.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct DetalheMutacao {
    pub entrada: EntradaMutacao,
    /// Texto antes (`None` = o alvo não existia).
    pub antes: Option<String>,
    /// Texto depois (`None` = o alvo foi removido).
    pub depois: Option<String>,
    /// Algum dos lados não é texto UTF-8 (não é mostrado).
    pub binario: bool,
    /// Algum dos lados passou de [`LIMITE_DETALHE`] e foi cortado.
    pub cortado: bool,
}

fn absoluto(cofre: &Path, relativo: &str) -> std::path::PathBuf {
    relativo
        .split('/')
        .fold(cofre.to_path_buf(), |acc, parte| acc.join(parte))
}

fn nome_simples(nome: &str) -> bool {
    !nome.is_empty()
        && nome != "."
        && nome != ".."
        && !nome.contains(['/', '\\', ':'])
        && !nome.starts_with('.')
}

fn repositorio_do_frontmatter(texto: &str) -> Option<String> {
    let resto = texto.strip_prefix("---")?;
    let fim = resto.find("\n---")?;
    resto[..fim].lines().find_map(|linha| {
        let valor = linha.trim().strip_prefix("repositorio:")?.trim();
        let valor = valor.trim_matches('"').trim_matches('\'').trim();
        (!valor.is_empty()).then(|| valor.to_string())
    })
}

/// Alvo da Memória curada pelo caminho relativo: `Knowledge/Memoria/USER.md`,
/// `Knowledge/Memoria/MEMORY.md`, `Projetos/<Projeto>/MEMORY.md` (pasta existente) ou
/// `Knowledge/Memoria/Repos/<slug>.md` (arquivo existente). Qualquer outro caminho é recusado.
pub fn alvo_de_relativo(cofre: &Path, relativo: &str) -> Resultado<AlvoMemoria> {
    let relativo = relativo.trim().replace('\\', "/");
    let usuario = alvo_usuario(cofre);
    if relativo == usuario.relativo {
        return Ok(usuario);
    }
    let global = alvo_global(cofre);
    if relativo == global.relativo {
        return Ok(global);
    }
    let partes: Vec<&str> = relativo.split('/').collect();
    if let [PASTA_PROJETOS, nome, ARQUIVO_MEMORIA] = partes.as_slice() {
        if nome_simples(nome) && absoluto(cofre, &format!("{PASTA_PROJETOS}/{nome}")).is_dir() {
            return Ok(AlvoMemoria {
                escopo: Escopo::Projeto,
                absoluto: absoluto(cofre, &relativo),
                relativo: relativo.clone(),
                projeto: Some(nome.to_string()),
                repositorio: None,
                sob_demanda: false,
            });
        }
    }
    let prefixo_repos = format!("{PASTA_MEMORIA}/{PASTA_REPOS}/");
    if let Some(arquivo) = relativo.strip_prefix(&prefixo_repos) {
        let caminho = absoluto(cofre, &relativo);
        if nome_simples(arquivo) && arquivo.ends_with(".md") && caminho.is_file() {
            let repositorio = fs::read_to_string(&caminho)
                .ok()
                .and_then(|t| repositorio_do_frontmatter(&t));
            return Ok(AlvoMemoria {
                escopo: Escopo::Projeto,
                absoluto: caminho,
                relativo: relativo.clone(),
                projeto: None,
                repositorio,
                sob_demanda: true,
            });
        }
    }
    Err(ErroAprendizado::Invalido(format!(
        "\"{relativo}\" não é um arquivo da Memória curada"
    )))
}

fn memoria_de(alvo: &AlvoMemoria, orcamento: usize) -> Option<MemoriaProjeto> {
    let (doc, bytes) = ler_documento(alvo).ok()?;
    bytes.as_ref()?;
    let caracteres = doc.caracteres();
    Some(MemoriaProjeto {
        relativo: alvo.relativo.clone(),
        projeto: alvo.projeto.clone(),
        repositorio: alvo.repositorio.clone(),
        caracteres,
        orcamento,
        percentual: percentual(caracteres, orcamento),
        entradas: doc.entradas.len(),
    })
}

/// Memórias de Projeto (`Projetos/*/MEMORY.md`) e de Repositório sob demanda
/// (`Knowledge/Memoria/Repos/*.md`) que já existem, em ordem alfabética.
pub fn memorias_de_projetos(cofre: &Path, orcamento: usize) -> Vec<MemoriaProjeto> {
    let mut lista = Vec::new();
    if let Ok(pastas) = fs::read_dir(cofre.join(PASTA_PROJETOS)) {
        for pasta in pastas.filter_map(Result::ok) {
            let nome = pasta.file_name().to_string_lossy().into_owned();
            if !pasta.path().join(ARQUIVO_MEMORIA).is_file() {
                continue;
            }
            let relativo = format!("{PASTA_PROJETOS}/{nome}/{ARQUIVO_MEMORIA}");
            if let Some(m) = alvo_de_relativo(cofre, &relativo)
                .ok()
                .and_then(|a| memoria_de(&a, orcamento))
            {
                lista.push(m);
            }
        }
    }
    if let Ok(arquivos) = fs::read_dir(absoluto(cofre, &format!("{PASTA_MEMORIA}/{PASTA_REPOS}"))) {
        for arquivo in arquivos.filter_map(Result::ok) {
            let nome = arquivo.file_name().to_string_lossy().into_owned();
            let relativo = format!("{PASTA_MEMORIA}/{PASTA_REPOS}/{nome}");
            if let Some(m) = alvo_de_relativo(cofre, &relativo)
                .ok()
                .and_then(|a| memoria_de(&a, orcamento))
            {
                lista.push(m);
            }
        }
    }
    lista.sort_by_key(|m| m.relativo.to_lowercase());
    lista
}

fn texto_do_blob(
    registro: &RegistroMutacoes,
    hash: Option<&str>,
    binario: &mut bool,
    cortado: &mut bool,
) -> Resultado<Option<String>> {
    let Some(hash) = hash else {
        return Ok(None);
    };
    let bytes = registro.ler_blob(hash)?;
    match String::from_utf8(bytes) {
        Ok(texto) => {
            if texto.chars().count() > LIMITE_DETALHE {
                *cortado = true;
                Ok(Some(texto.chars().take(LIMITE_DETALHE).collect()))
            } else {
                Ok(Some(texto))
            }
        }
        Err(_) => {
            *binario = true;
            Ok(None)
        }
    }
}

/// Antes e depois de uma entrada do Registro de mutações, lidos dos blobs.
pub fn detalhe_mutacao(registro: &RegistroMutacoes, id: &str) -> Resultado<DetalheMutacao> {
    let entrada = registro
        .obter(id)?
        .ok_or_else(|| ErroAprendizado::Invalido(format!("a mutação {id} não existe")))?;
    let mut binario = false;
    let mut cortado = false;
    let antes = texto_do_blob(
        registro,
        entrada.hash_antes.as_deref(),
        &mut binario,
        &mut cortado,
    )?;
    let depois = texto_do_blob(
        registro,
        entrada.hash_depois.as_deref(),
        &mut binario,
        &mut cortado,
    )?;
    Ok(DetalheMutacao {
        entrada,
        antes,
        depois,
        binario,
        cortado,
    })
}

#[cfg(test)]
mod testes {
    use super::*;

    #[test]
    fn alvo_por_relativo_aceita_so_os_formatos_da_memoria() {
        let dir = tempfile::tempdir().unwrap();
        let cofre = dir.path();
        fs::create_dir_all(cofre.join("Projetos").join("App")).unwrap();
        let repos = cofre.join("Knowledge").join("Memoria").join("Repos");
        fs::create_dir_all(&repos).unwrap();
        fs::write(
            repos.join("app-1234.md"),
            "---\nrepositorio: \"C:/Dev/app\"\ntags: [memoria]\n---\nUsa pnpm.\n",
        )
        .unwrap();
        fs::write(
            cofre.join("Projetos").join("App").join("MEMORY.md"),
            "Testes com cargo.\n§\nLint com npm.\n",
        )
        .unwrap();
        assert_eq!(
            alvo_de_relativo(cofre, "Knowledge/Memoria/USER.md")
                .unwrap()
                .escopo,
            Escopo::Usuario
        );
        let projeto = alvo_de_relativo(cofre, "Projetos/App/MEMORY.md").unwrap();
        assert_eq!(projeto.projeto.as_deref(), Some("App"));
        let repo = alvo_de_relativo(cofre, "Knowledge/Memoria/Repos/app-1234.md").unwrap();
        assert_eq!(repo.repositorio.as_deref(), Some("C:/Dev/app"));
        for ruim in [
            "Projetos/../MEMORY.md",
            "Projetos/Nao existe/MEMORY.md",
            "Knowledge/Memoria/Repos/falta.md",
            "Outra/nota.md",
            "Projetos/App/outra.md",
        ] {
            assert!(alvo_de_relativo(cofre, ruim).is_err(), "{ruim}");
        }
        let lista = memorias_de_projetos(cofre, 1000);
        assert_eq!(lista.len(), 2);
        let app = lista.iter().find(|m| m.projeto.is_some()).unwrap();
        assert_eq!(app.entradas, 2);
        assert!(app.caracteres > 0);
    }
}
