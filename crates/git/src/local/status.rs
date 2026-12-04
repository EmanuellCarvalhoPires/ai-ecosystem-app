//! Parser de `git status --porcelain=v2 --branch -z` e leitura de remotos (`git_status`).

use std::collections::BTreeMap;
use std::path::Path;

use serde::Serialize;

use crate::credencial::mascarar_credenciais;
use crate::erros::ResultadoGit;
use crate::executor::ExecutorGit;
use crate::repositorios::{analisar_url_remota, IdProvedor};

#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
pub struct EntradaStatus {
    pub caminho: String,
    pub status: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub origem: Option<String>,
}

#[derive(Debug, Clone)]
pub struct ResultadoStatus {
    pub branch: Option<String>,
    pub oid: Option<String>,
    pub upstream: Option<String>,
    pub ahead: u32,
    pub behind: u32,
    pub staged: Vec<EntradaStatus>,
    pub unstaged: Vec<EntradaStatus>,
    pub untracked: Vec<String>,
    pub conflitos: Vec<String>,
    pub limpo: bool,
}

#[derive(Debug, Clone, Serialize)]
pub struct InfoRemotoItem {
    pub nome: String,
    pub url_fetch: String,
    pub url_push: String,
}

#[derive(Debug, Clone)]
pub struct ResultadoInfoRemoto {
    pub remotos: Vec<InfoRemotoItem>,
    pub principal: Option<String>,
    pub provedor: Option<IdProvedor>,
    pub dono: Option<String>,
    pub slug: Option<String>,
    pub branch_padrao: Option<String>,
    pub secret_configurada: bool,
}

/// Executa `git status --porcelain=v2 --branch -z` e devolve a estrutura normalizada.
pub async fn git_status(git: &ExecutorGit, raiz: &Path) -> ResultadoGit<ResultadoStatus> {
    let saida = git
        .executar(raiz, &["status", "--porcelain=v2", "--branch", "-z"])
        .await?;
    Ok(analisar_status_porcelain_v2(&saida))
}

/// Parser puro da saída de `git status --porcelain=v2 --branch -z`.
pub fn analisar_status_porcelain_v2(saida: &str) -> ResultadoStatus {
    let mut branch: Option<String> = None;
    let mut oid: Option<String> = None;
    let mut upstream: Option<String> = None;
    let mut ahead: u32 = 0;
    let mut behind: u32 = 0;
    let mut staged = Vec::new();
    let mut unstaged = Vec::new();
    let mut untracked = Vec::new();
    let mut conflitos = Vec::new();

    let partes: Vec<&str> = saida.split('\0').collect();
    let mut i = 0;
    while i < partes.len() {
        let item = partes[i];
        i += 1;
        if item.is_empty() {
            continue;
        }
        if let Some(resto) = item.strip_prefix("# ") {
            if let Some(v) = resto.strip_prefix("branch.oid ") {
                if v != "(initial)" {
                    oid = Some(v.to_string());
                }
            } else if let Some(v) = resto.strip_prefix("branch.head ") {
                if v != "(detached)" {
                    branch = Some(v.to_string());
                }
            } else if let Some(v) = resto.strip_prefix("branch.upstream ") {
                upstream = Some(v.to_string());
            } else if let Some(v) = resto.strip_prefix("branch.ab ") {
                let mut toks = v.split_whitespace();
                if let Some(a) = toks.next().and_then(|s| s.strip_prefix('+')) {
                    ahead = a.parse().unwrap_or(0);
                }
                if let Some(b) = toks.next().and_then(|s| s.strip_prefix('-')) {
                    behind = b.parse().unwrap_or(0);
                }
            }
            continue;
        }

        if let Some(caminho) = item.strip_prefix("? ") {
            untracked.push(caminho.to_string());
            continue;
        }

        if item.starts_with("1 ") {
            // 1 <XY> <sub> <mH> <mI> <mW> <hH> <hI> <path>
            let campos: Vec<&str> = item.splitn(9, ' ').collect();
            if campos.len() == 9 {
                let xy = campos[1].as_bytes();
                let caminho = campos[8].to_string();
                if xy.len() == 2 {
                    if xy[0] != b'.' {
                        staged.push(EntradaStatus {
                            caminho: caminho.clone(),
                            status: (xy[0] as char).to_string(),
                            origem: None,
                        });
                    }
                    if xy[1] != b'.' {
                        unstaged.push(EntradaStatus {
                            caminho,
                            status: (xy[1] as char).to_string(),
                            origem: None,
                        });
                    }
                }
            }
            continue;
        }

        if item.starts_with("2 ") {
            // 2 <XY> <sub> <mH> <mI> <mW> <hH> <hI> <X><score> <path>\0<origPath>
            let campos: Vec<&str> = item.splitn(10, ' ').collect();
            let origem = if i < partes.len() {
                let o = partes[i].to_string();
                i += 1;
                Some(o)
            } else {
                None
            };
            if campos.len() == 10 {
                let xy = campos[1].as_bytes();
                let caminho = campos[9].to_string();
                if xy.len() == 2 {
                    if xy[0] != b'.' {
                        staged.push(EntradaStatus {
                            caminho: caminho.clone(),
                            status: (xy[0] as char).to_string(),
                            origem: origem.clone(),
                        });
                    }
                    if xy[1] != b'.' {
                        unstaged.push(EntradaStatus {
                            caminho,
                            status: (xy[1] as char).to_string(),
                            origem,
                        });
                    }
                }
            }
            continue;
        }

        if item.starts_with("u ") {
            // u <XY> <sub> <m1> <m2> <m3> <mW> <h1> <h2> <h3> <path>
            let campos: Vec<&str> = item.splitn(11, ' ').collect();
            if campos.len() == 11 {
                conflitos.push(campos[10].to_string());
            }
        }
    }

    let limpo =
        staged.is_empty() && unstaged.is_empty() && untracked.is_empty() && conflitos.is_empty();

    ResultadoStatus {
        branch,
        oid,
        upstream,
        ahead,
        behind,
        staged,
        unstaged,
        untracked,
        conflitos,
        limpo,
    }
}

/// Lê os remotos configurados (sem credenciais), provedor, dono/slug, branch padrão e se há secret.
pub async fn git_info_remoto(
    git: &ExecutorGit,
    raiz: &Path,
    tem_secret_github: bool,
    tem_secret_bitbucket: bool,
) -> ResultadoGit<ResultadoInfoRemoto> {
    let saida = git.executar(raiz, &["remote", "-v"]).await?;
    let mut mapa: BTreeMap<String, (String, String)> = BTreeMap::new();
    for linha in saida.lines() {
        let partes: Vec<&str> = linha.split_whitespace().collect();
        if partes.len() < 3 {
            continue;
        }
        let nome = partes[0].to_string();
        let url = mascarar_credenciais(partes[1]);
        let tipo = partes[2];
        let entry = mapa
            .entry(nome)
            .or_insert_with(|| (url.clone(), url.clone()));
        if tipo == "(fetch)" {
            entry.0 = url;
        } else if tipo == "(push)" {
            entry.1 = url;
        }
    }

    let remotos: Vec<InfoRemotoItem> = mapa
        .into_iter()
        .map(|(nome, (url_fetch, url_push))| InfoRemotoItem {
            nome,
            url_fetch,
            url_push,
        })
        .collect();

    let principal_item = remotos
        .iter()
        .find(|r| r.nome == "origin")
        .or_else(|| remotos.first());

    let Some(principal) = principal_item else {
        return Ok(ResultadoInfoRemoto {
            remotos,
            principal: None,
            provedor: None,
            dono: None,
            slug: None,
            branch_padrao: None,
            secret_configurada: false,
        });
    };

    let referencia = analisar_url_remota(&principal.url_fetch);
    let provedor = referencia.as_ref().map(|r| r.provedor);
    let dono = referencia.as_ref().map(|r| r.dono.clone());
    let slug = referencia.as_ref().map(|r| r.slug.clone());

    let sym = format!("refs/remotes/{}/HEAD", principal.nome);
    let branch_padrao = git
        .executar(raiz, &["symbolic-ref", "--short", &sym])
        .await
        .ok()
        .map(|s| {
            let limpo = s.trim();
            let prefixo = format!("{}/", principal.nome);
            limpo.strip_prefix(&prefixo).unwrap_or(limpo).to_string()
        })
        .filter(|s| !s.is_empty());

    let secret_configurada = match provedor {
        Some(IdProvedor::Github) => tem_secret_github,
        Some(IdProvedor::Bitbucket) => tem_secret_bitbucket,
        None => false,
    };

    Ok(ResultadoInfoRemoto {
        principal: Some(principal.nome.clone()),
        remotos,
        provedor,
        dono,
        slug,
        branch_padrao,
        secret_configurada,
    })
}
