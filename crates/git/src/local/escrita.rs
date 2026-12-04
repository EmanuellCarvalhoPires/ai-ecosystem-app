//! Operações locais de escrita: `git_add`, `git_commit`, `git_checkout`, `git_fetch`, `git_pull`,
//! `git_push`, `git_merge`, `git_revert`, `git_stash`, `git_tag` e `git_clone`.

use std::collections::{HashMap, HashSet};
use std::fs;
use std::path::{Path, PathBuf};

use serde::Serialize;

use crate::credencial::{mascarar_credenciais, CredencialGit};
use crate::erros::{ErroGit, ResultadoGit};
use crate::executor::{ExecutorGit, OpcoesGit, TEMPO_LIMITE_CLONE};
use crate::guardas::{
    eh_caminho_sensivel, validar_nome_ref, validar_nome_ref_sintaxe, validar_pathspec,
    validar_revisao,
};
use crate::local::leitura::{branch_atual, head_hash, truncar_utf8, MAX_BYTES_DIFF_PADRAO};
use crate::local::status::{git_status, EntradaStatus};
use crate::repositorios::{analisar_url_remota, esta_dentro, limpar_caminho_canonico};

fn validar_nome_remoto(nome: &str) -> ResultadoGit<String> {
    let limpo = nome.trim();
    if limpo.is_empty()
        || limpo.contains("://")
        || limpo.contains('@')
        || limpo.starts_with('-')
        || limpo.chars().any(|c| c.is_whitespace() || c.is_control())
    {
        return Err(ErroGit::argumento(format!(
            "Nome de remoto inválido (informe só o nome, ex.: origin): {nome}"
        )));
    }
    Ok(limpo.to_string())
}

// ---------------------------------------------------------------------------
// git_add
// ---------------------------------------------------------------------------

#[derive(Debug, Clone)]
pub struct ResultadoAdd {
    pub recusado: bool,
    pub sensiveis: Vec<String>,
    pub adicionados: Vec<String>,
    pub staged: Vec<EntradaStatus>,
    pub sensiveis_confirmados: Vec<String>,
    pub avisos: Vec<String>,
}

pub async fn git_add(
    git: &ExecutorGit,
    raiz: &Path,
    caminhos: Option<Vec<String>>,
    todos: bool,
    confirmar_sensivel: bool,
) -> ResultadoGit<ResultadoAdd> {
    let tem_caminhos = caminhos.as_ref().is_some_and(|c| !c.is_empty());
    if tem_caminhos && todos {
        return Err(ErroGit::argumento(
            "Informe \"caminhos\" OU \"todos=true\", nunca os dois.",
        ));
    }
    if !tem_caminhos && !todos {
        return Err(ErroGit::argumento(
            "Informe \"caminhos\" ou \"todos=true\".",
        ));
    }

    let antes = git_status(git, raiz).await?;
    let staged_antes: HashSet<String> = antes.staged.iter().map(|e| e.caminho.clone()).collect();

    let candidatos: Vec<String> = if todos {
        let mut lista = Vec::new();
        for e in &antes.unstaged {
            lista.push(e.caminho.clone());
        }
        for u in &antes.untracked {
            lista.push(u.clone());
        }
        lista
    } else {
        let c = caminhos.clone().unwrap_or_default();
        validar_pathspec(&c)?;
        c
    };

    let sensiveis: Vec<String> = candidatos
        .iter()
        .filter(|p| eh_caminho_sensivel(p))
        .cloned()
        .collect();

    if !sensiveis.is_empty() && !confirmar_sensivel {
        return Ok(ResultadoAdd {
            recusado: true,
            sensiveis,
            adicionados: Vec::new(),
            staged: antes.staged,
            sensiveis_confirmados: Vec::new(),
            avisos: Vec::new(),
        });
    }

    let mut args = vec!["add".to_string()];
    if todos {
        args.push("-A".to_string());
    } else {
        args.push("--".to_string());
        args.extend(caminhos.unwrap_or_default());
    }

    git.executar_owned(raiz, &args, OpcoesGit::default())
        .await?;

    let depois = git_status(git, raiz).await?;
    let adicionados: Vec<String> = depois
        .staged
        .iter()
        .filter(|e| !staged_antes.contains(&e.caminho))
        .map(|e| e.caminho.clone())
        .collect();

    Ok(ResultadoAdd {
        recusado: false,
        sensiveis: Vec::new(),
        adicionados,
        staged: depois.staged,
        sensiveis_confirmados: if confirmar_sensivel {
            sensiveis
        } else {
            Vec::new()
        },
        avisos: Vec::new(),
    })
}

// ---------------------------------------------------------------------------
// git_commit
// ---------------------------------------------------------------------------

#[derive(Debug, Clone)]
pub struct ResultadoCommit {
    pub criado: bool,
    pub hash: String,
    pub branch: Option<String>,
    pub titulo: String,
    pub mensagem: String,
    pub arquivos: Vec<String>,
    pub estatistica: String,
}

pub async fn git_commit(
    git: &ExecutorGit,
    raiz: &Path,
    mensagem: &str,
    descricao: Option<&str>,
    permitir_vazio: bool,
) -> ResultadoGit<ResultadoCommit> {
    let msg_limpa = mensagem.trim();
    if msg_limpa.is_empty() {
        return Err(ErroGit::argumento("\"mensagem\" não pode ser vazia."));
    }

    let st = git_status(git, raiz).await?;
    if !st.conflitos.is_empty() {
        return Err(ErroGit::argumento(format!(
            "Há conflitos não resolvidos ({} arquivo(s)): resolva e use git_add antes de commitar.",
            st.conflitos.len()
        )));
    }
    if st.staged.is_empty() && !permitir_vazio {
        return Ok(ResultadoCommit {
            criado: false,
            hash: String::new(),
            branch: st.branch,
            titulo: msg_limpa.lines().next().unwrap_or("").to_string(),
            mensagem: msg_limpa.to_string(),
            arquivos: Vec::new(),
            estatistica: String::new(),
        });
    }

    let completa = match descricao.map(str::trim).filter(|d| !d.is_empty()) {
        Some(desc) => format!("{msg_limpa}\n\n{desc}"),
        None => msg_limpa.to_string(),
    };

    let mut args = vec!["commit".to_string(), "-F".to_string(), "-".to_string()];
    if permitir_vazio {
        args.push("--allow-empty".to_string());
    }

    git.executar_owned(
        raiz,
        &args,
        OpcoesGit {
            entrada_stdin: Some(completa.clone()),
            ..Default::default()
        },
    )
    .await?;

    let hash = head_hash(git, raiz).await.unwrap_or_default();
    let branch = branch_atual(git, raiz).await;
    let titulo = msg_limpa.lines().next().unwrap_or(msg_limpa).to_string();
    let arquivos_out = git
        .executar(raiz, &["show", "--name-only", "--format=", "HEAD"])
        .await
        .unwrap_or_default();
    let arquivos: Vec<String> = arquivos_out
        .lines()
        .map(str::trim)
        .filter(|l| !l.is_empty())
        .map(str::to_string)
        .collect();
    let estatistica = git
        .executar(raiz, &["show", "--stat", "--format=", "HEAD"])
        .await
        .map(|s| s.trim().to_string())
        .unwrap_or_default();

    Ok(ResultadoCommit {
        criado: true,
        hash,
        branch,
        titulo,
        mensagem: completa,
        arquivos,
        estatistica,
    })
}

// ---------------------------------------------------------------------------
// git_checkout
// ---------------------------------------------------------------------------

#[derive(Debug, Clone)]
pub struct ResultadoCheckout {
    pub branch: String,
    pub anterior: Option<String>,
    pub hash: Option<String>,
    pub criada: bool,
    pub base: Option<String>,
    pub avisos: Vec<String>,
}

pub async fn git_checkout(
    git: &ExecutorGit,
    raiz: &Path,
    branch: &str,
    criar: bool,
    base: Option<&str>,
) -> ResultadoGit<ResultadoCheckout> {
    let branch = branch.trim();
    validar_nome_ref(branch, Some((git, raiz))).await?;
    if !criar && base.is_some() {
        return Err(ErroGit::argumento("\"base\" só vale com criar=true."));
    }
    let base_ok = match base {
        Some(b) => Some(validar_revisao(b)?),
        None => None,
    };

    let anterior = branch_atual(git, raiz).await;
    let mut avisos = Vec::new();
    let mut args = vec!["switch".to_string()];
    if criar {
        args.push("-c".to_string());
        args.push(branch.to_string());
        if let Some(ref b) = base_ok {
            args.push(b.clone());
        } else {
            avisos.push(format!(
                "Branch {branch} criada a partir do HEAD atual (nenhuma base foi informada)."
            ));
        }
    } else {
        args.push(branch.to_string());
    }

    git.executar_owned(raiz, &args, OpcoesGit::default())
        .await?;
    let hash = head_hash(git, raiz).await;

    Ok(ResultadoCheckout {
        branch: branch.to_string(),
        anterior,
        hash,
        criada: criar,
        base: base_ok,
        avisos,
    })
}

// ---------------------------------------------------------------------------
// git_fetch
// ---------------------------------------------------------------------------

#[derive(Debug, Clone)]
pub struct ResultadoFetch {
    pub remoto: String,
    pub novas: Vec<String>,
    pub atualizadas: Vec<String>,
}

async fn mapa_refs_remotas(
    git: &ExecutorGit,
    raiz: &Path,
    remoto: &str,
) -> HashMap<String, String> {
    let prefixo = format!("refs/remotes/{remoto}");
    let out = git
        .executar(
            raiz,
            &[
                "for-each-ref",
                "--format=%(refname:short)\t%(objectname)",
                &prefixo,
                "refs/tags",
            ],
        )
        .await
        .unwrap_or_default();
    let mut mapa = HashMap::new();
    for linha in out.lines() {
        if let Some((nome, hash)) = linha.split_once('\t') {
            mapa.insert(nome.trim().to_string(), hash.trim().to_string());
        }
    }
    mapa
}

pub async fn git_fetch(
    git: &ExecutorGit,
    raiz: &Path,
    remoto: Option<&str>,
    credencial: Option<CredencialGit>,
) -> ResultadoGit<ResultadoFetch> {
    let remoto = validar_nome_remoto(remoto.unwrap_or("origin"))?;
    let antes = mapa_refs_remotas(git, raiz, &remoto).await;

    git.executar_com_opcoes(
        raiz,
        &["fetch", "--tags", &remoto],
        OpcoesGit {
            credencial,
            ..Default::default()
        },
    )
    .await?;

    let depois = mapa_refs_remotas(git, raiz, &remoto).await;
    let mut novas = Vec::new();
    let mut atualizadas = Vec::new();
    for (nome, hash) in &depois {
        match antes.get(nome) {
            None => novas.push(nome.clone()),
            Some(antigo) if antigo != hash => atualizadas.push(nome.clone()),
            _ => {}
        }
    }
    novas.sort();
    atualizadas.sort();

    Ok(ResultadoFetch {
        remoto,
        novas,
        atualizadas,
    })
}

// ---------------------------------------------------------------------------
// git_push
// ---------------------------------------------------------------------------

#[derive(Debug, Clone)]
pub struct ResultadoPush {
    pub remoto: String,
    pub branch: Option<String>,
    pub tag: Option<String>,
    pub hash: String,
    pub branch_nova: bool,
    pub tag_nova: bool,
    pub em_dia: bool,
    pub upstream_definido: bool,
}

pub async fn git_push(
    git: &ExecutorGit,
    raiz: &Path,
    remoto: Option<&str>,
    branch: Option<&str>,
    definir_upstream: bool,
    tag: Option<&str>,
    credencial: Option<CredencialGit>,
) -> ResultadoGit<ResultadoPush> {
    if branch.is_some() && tag.is_some() {
        return Err(ErroGit::argumento("Não use \"branch\" junto com \"tag\"."));
    }
    if tag.is_some() && definir_upstream {
        return Err(ErroGit::argumento(
            "\"definir_upstream\" não vale para \"tag\".",
        ));
    }

    let remoto = validar_nome_remoto(remoto.unwrap_or("origin"))?;

    let (args, alvo_branch, alvo_tag, hash) = if let Some(t) = tag {
        let t = t.trim();
        validar_nome_ref(t, Some((git, raiz))).await?;
        let spec = format!("refs/tags/{t}");
        let hash = git
            .executar(
                raiz,
                &["rev-parse", "--verify", &format!("{spec}^{{commit}}")],
            )
            .await
            .map_err(|_| ErroGit::argumento(format!("A tag \"{t}\" não existe localmente.")))?
            .trim()
            .to_string();
        (
            vec!["push".to_string(), remoto.clone(), spec],
            None,
            Some(t.to_string()),
            hash,
        )
    } else {
        let b = match branch {
            Some(b) => {
                let b = b.trim();
                validar_nome_ref(b, Some((git, raiz))).await?;
                b.to_string()
            }
            None => branch_atual(git, raiz).await.ok_or_else(|| {
                ErroGit::argumento(
                    "O repositório está com o HEAD solto: informe \"branch\" ou \"tag\".",
                )
            })?,
        };
        let hash = git
            .executar(raiz, &["rev-parse", "--verify", &format!("refs/heads/{b}")])
            .await?
            .trim()
            .to_string();
        let mut args = vec!["push".to_string()];
        if definir_upstream {
            args.push("-u".to_string());
        }
        args.push(remoto.clone());
        args.push(format!("refs/heads/{b}:refs/heads/{b}"));
        (args, Some(b), None, hash)
    };

    let saida = git
        .executar_owned(
            raiz,
            &args,
            OpcoesGit {
                credencial,
                ..Default::default()
            },
        )
        .await
        .map_err(|erro| match erro {
            ErroGit::GitFalhou { mensagem, .. }
                if mensagem.contains("non-fast-forward")
                    || mensagem.contains("[rejected]")
                    || mensagem.contains("fetch first") =>
            {
                ErroGit::git_falhou_com_dica(
                    format!("O remoto rejeitou o push (há commits novos lá): {mensagem}"),
                    "Traga as novidades com git_pull e tente git_push novamente.",
                )
            }
            outro => outro,
        })?;

    let combinado = format!("{}\n{}", saida.stdout, saida.stderr);
    let em_dia = combinado.contains("Everything up-to-date");
    let branch_nova = alvo_branch.is_some() && combinado.contains("[new branch]");
    let tag_nova = alvo_tag.is_some() && combinado.contains("[new tag]");

    Ok(ResultadoPush {
        remoto,
        branch: alvo_branch,
        tag: alvo_tag,
        hash,
        branch_nova,
        tag_nova,
        em_dia,
        upstream_definido: definir_upstream,
    })
}

// ---------------------------------------------------------------------------
// git_pull
// ---------------------------------------------------------------------------

#[derive(Debug, Clone)]
pub struct ResultadoPull {
    pub modo: String,
    pub remoto: Option<String>,
    pub branch: Option<String>,
    pub antes: Option<String>,
    pub depois: Option<String>,
    pub atualizado: bool,
    pub commits_novos: usize,
    pub conflito: bool,
    pub arquivos_conflito: Vec<String>,
}

pub async fn git_pull(
    git: &ExecutorGit,
    raiz: &Path,
    remoto: Option<&str>,
    branch: Option<&str>,
    modo: Option<&str>,
    credencial: Option<CredencialGit>,
) -> ResultadoGit<ResultadoPull> {
    let modo = modo.unwrap_or("ff-only");
    if modo != "ff-only" && modo != "merge" {
        return Err(ErroGit::argumento(format!(
            "modo inválido: {modo} (use ff-only ou merge)."
        )));
    }

    let remoto_ok = match remoto {
        Some(r) => Some(validar_nome_remoto(r)?),
        None => None,
    };
    let branch_ok = match branch {
        Some(b) => {
            validar_nome_ref_sintaxe(b.trim())?;
            Some(b.trim().to_string())
        }
        None => None,
    };

    let antes = head_hash(git, raiz).await;
    let mut args = vec!["pull".to_string()];
    if modo == "ff-only" {
        args.push("--ff-only".to_string());
    } else {
        args.push("--no-rebase".to_string());
        args.push("--no-edit".to_string());
    }

    let remoto_usado = match (&remoto_ok, &branch_ok) {
        (Some(r), _) => Some(r.clone()),
        (None, Some(_)) => Some("origin".to_string()),
        (None, None) => None,
    };
    if let Some(ref r) = remoto_usado {
        args.push(r.clone());
    }
    if let Some(ref b) = branch_ok {
        args.push(b.clone());
    }

    let res = git
        .executar_owned(
            raiz,
            &args,
            OpcoesGit {
                credencial,
                ..Default::default()
            },
        )
        .await;

    match res {
        Ok(_) => {
            let depois = head_hash(git, raiz).await;
            let atualizado = antes != depois;
            let commits_novos = match (&antes, &depois) {
                (Some(a), Some(d)) if a != d => git
                    .executar(raiz, &["rev-list", "--count", &format!("{a}..{d}")])
                    .await
                    .ok()
                    .and_then(|s| s.trim().parse().ok())
                    .unwrap_or(0),
                _ => 0,
            };
            Ok(ResultadoPull {
                modo: modo.to_string(),
                remoto: remoto_usado,
                branch: branch_ok,
                antes,
                depois,
                atualizado,
                commits_novos,
                conflito: false,
                arquivos_conflito: Vec::new(),
            })
        }
        Err(ErroGit::GitFalhou { mensagem, .. }) => {
            let st = git_status(git, raiz).await?;
            if !st.conflitos.is_empty() {
                return Ok(ResultadoPull {
                    modo: modo.to_string(),
                    remoto: remoto_usado,
                    branch: branch_ok,
                    antes,
                    depois: head_hash(git, raiz).await,
                    atualizado: false,
                    commits_novos: 0,
                    conflito: true,
                    arquivos_conflito: st.conflitos,
                });
            }
            if modo == "ff-only"
                && (mensagem.contains("Not possible to fast-forward")
                    || mensagem.contains("divergent branches"))
            {
                return Err(ErroGit::git_falhou_com_dica(
                    format!(
                        "Não foi possível fazer fast-forward (as histórias divergiram): {mensagem}"
                    ),
                    "Chame git_pull com modo=\"merge\" para juntar as histórias.",
                ));
            }
            Err(ErroGit::git_falhou(mensagem))
        }
        Err(outro) => Err(outro),
    }
}

// ---------------------------------------------------------------------------
// git_merge
// ---------------------------------------------------------------------------

#[derive(Debug, Clone)]
pub enum ResultadoMergeLocal {
    Abortado {
        branch: Option<String>,
        hash: Option<String>,
    },
    Conflito {
        origem: String,
        arquivos: Vec<String>,
    },
    Concluido {
        origem: String,
        branch: Option<String>,
        hash: String,
        hash_curto: String,
        fast_forward: bool,
        ja_atualizado: bool,
    },
}

pub async fn git_merge(
    git: &ExecutorGit,
    raiz: &Path,
    origem: Option<&str>,
    mensagem: Option<&str>,
    sem_ff: bool,
    abortar: bool,
) -> ResultadoGit<ResultadoMergeLocal> {
    if abortar {
        if origem.is_some() {
            return Err(ErroGit::argumento(
                "Não informe \"origem\" junto com \"abortar=true\".",
            ));
        }
        git.executar(raiz, &["merge", "--abort"]).await?;
        return Ok(ResultadoMergeLocal::Abortado {
            branch: branch_atual(git, raiz).await,
            hash: head_hash(git, raiz).await,
        });
    }

    let origem = origem
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .ok_or_else(|| {
            ErroGit::argumento("\"origem\" é obrigatório (a menos que abortar=true).")
        })?;
    let origem_ok = validar_revisao(origem)?;

    let antes = head_hash(git, raiz).await;
    let mut args = vec!["merge".to_string(), "--no-edit".to_string()];
    if sem_ff {
        args.push("--no-ff".to_string());
    }
    if let Some(m) = mensagem.map(str::trim).filter(|m| !m.is_empty()) {
        args.push("-m".to_string());
        args.push(m.to_string());
    }
    args.push(origem_ok.clone());

    match git.executar_owned(raiz, &args, OpcoesGit::default()).await {
        Ok(saida) => {
            let depois = head_hash(git, raiz).await.unwrap_or_default();
            let hash_curto = depois.chars().take(7).collect();
            let ja_atualizado = saida.stdout.contains("Already up to date");
            let fast_forward = saida.stdout.contains("Fast-forward");
            let _ = antes;
            Ok(ResultadoMergeLocal::Concluido {
                origem: origem_ok,
                branch: branch_atual(git, raiz).await,
                hash: depois,
                hash_curto,
                fast_forward,
                ja_atualizado,
            })
        }
        Err(ErroGit::GitFalhou { mensagem, .. }) => {
            let st = git_status(git, raiz).await?;
            if !st.conflitos.is_empty() {
                return Ok(ResultadoMergeLocal::Conflito {
                    origem: origem_ok,
                    arquivos: st.conflitos,
                });
            }
            Err(ErroGit::git_falhou(mensagem))
        }
        Err(outro) => Err(outro),
    }
}

// ---------------------------------------------------------------------------
// git_revert
// ---------------------------------------------------------------------------

#[derive(Debug, Clone)]
pub enum ResultadoRevert {
    Abortado {
        branch: Option<String>,
        hash: Option<String>,
    },
    Conflito {
        commit: String,
        arquivos: Vec<String>,
    },
    Concluido {
        commit: String,
        branch: Option<String>,
        hash: String,
        hash_curto: String,
        titulo: String,
    },
}

pub async fn git_revert(
    git: &ExecutorGit,
    raiz: &Path,
    commit: Option<&str>,
    merge_pai: Option<u32>,
    abortar: bool,
) -> ResultadoGit<ResultadoRevert> {
    if abortar {
        if commit.is_some() {
            return Err(ErroGit::argumento(
                "Não informe \"commit\" junto com \"abortar=true\".",
            ));
        }
        git.executar(raiz, &["revert", "--abort"]).await?;
        return Ok(ResultadoRevert::Abortado {
            branch: branch_atual(git, raiz).await,
            hash: head_hash(git, raiz).await,
        });
    }

    let commit = commit
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .ok_or_else(|| {
            ErroGit::argumento("\"commit\" é obrigatório (a menos que abortar=true).")
        })?;
    let commit_ok = validar_revisao(commit)?;

    let mut args = vec!["revert".to_string(), "--no-edit".to_string()];
    if let Some(m) = merge_pai {
        if m == 0 {
            return Err(ErroGit::argumento(
                "\"merge_pai\" tem de ser maior ou igual a 1.",
            ));
        }
        args.push("-m".to_string());
        args.push(m.to_string());
    }
    args.push(commit_ok.clone());

    match git.executar_owned(raiz, &args, OpcoesGit::default()).await {
        Ok(_) => {
            let hash = head_hash(git, raiz).await.unwrap_or_default();
            let hash_curto = hash.chars().take(7).collect();
            let titulo = git
                .executar(raiz, &["show", "-s", "--format=%s", "HEAD"])
                .await
                .map(|s| s.trim().to_string())
                .unwrap_or_default();
            Ok(ResultadoRevert::Concluido {
                commit: commit_ok,
                branch: branch_atual(git, raiz).await,
                hash,
                hash_curto,
                titulo,
            })
        }
        Err(ErroGit::GitFalhou { mensagem, .. }) => {
            let st = git_status(git, raiz).await?;
            if !st.conflitos.is_empty() {
                return Ok(ResultadoRevert::Conflito {
                    commit: commit_ok,
                    arquivos: st.conflitos,
                });
            }
            if mensagem.contains("is a merge but no -m option was given") {
                return Err(ErroGit::git_falhou_com_dica(
                    format!(
                        "O commit {commit_ok} é um merge: informe \"merge_pai\" (geralmente 1)."
                    ),
                    "Chame git_revert novamente com merge_pai=1.",
                ));
            }
            Err(ErroGit::git_falhou(mensagem))
        }
        Err(outro) => Err(outro),
    }
}

// ---------------------------------------------------------------------------
// git_stash
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, Serialize)]
pub struct EntradaStash {
    pub indice: usize,
    #[serde(rename = "ref")]
    pub ref_stash: String,
    pub hash: String,
    pub data: String,
    pub descricao: String,
}

#[derive(Debug, Clone)]
pub enum ResultadoStash {
    Salvo {
        salvo: bool,
        entrada: Option<EntradaStash>,
        total: usize,
    },
    Listado {
        entradas: Vec<EntradaStash>,
        total: usize,
    },
    Mostrado {
        indice: usize,
        ref_stash: String,
        diff: String,
        truncado: bool,
        bytes: usize,
        bytes_total: usize,
        vazio: bool,
    },
    Aplicado {
        acao: String,
        indice: usize,
        ref_stash: String,
        mantido: bool,
        total: usize,
    },
    Conflito {
        acao: String,
        ref_stash: String,
        arquivos: Vec<String>,
    },
}

async fn listar_stashes(git: &ExecutorGit, raiz: &Path) -> ResultadoGit<Vec<EntradaStash>> {
    let out = git
        .executar(raiz, &["stash", "list", "--format=%gd%x1f%H%x1f%aI%x1f%gs"])
        .await?;
    let mut entradas = Vec::new();
    for (idx, linha) in out.lines().enumerate() {
        if linha.trim().is_empty() {
            continue;
        }
        let partes: Vec<&str> = linha.split('\x1f').collect();
        if partes.len() < 4 {
            continue;
        }
        entradas.push(EntradaStash {
            indice: idx,
            ref_stash: partes[0].to_string(),
            hash: partes[1].to_string(),
            data: partes[2].to_string(),
            descricao: partes[3].to_string(),
        });
    }
    Ok(entradas)
}

pub async fn git_stash(
    git: &ExecutorGit,
    raiz: &Path,
    acao: &str,
    mensagem: Option<&str>,
    incluir_nao_rastreados: bool,
    indice: Option<usize>,
) -> ResultadoGit<ResultadoStash> {
    match acao {
        "salvar" => {
            let antes = listar_stashes(git, raiz).await?.len();
            let mut args = vec!["stash".to_string(), "push".to_string()];
            if incluir_nao_rastreados {
                args.push("-u".to_string());
            }
            if let Some(m) = mensagem.map(str::trim).filter(|m| !m.is_empty()) {
                args.push("-m".to_string());
                args.push(m.to_string());
            }
            git.executar_owned(raiz, &args, OpcoesGit::default())
                .await?;
            let depois = listar_stashes(git, raiz).await?;
            let salvo = depois.len() > antes;
            Ok(ResultadoStash::Salvo {
                salvo,
                entrada: if salvo { depois.first().cloned() } else { None },
                total: depois.len(),
            })
        }
        "listar" => {
            let entradas = listar_stashes(git, raiz).await?;
            let total = entradas.len();
            Ok(ResultadoStash::Listado { entradas, total })
        }
        "mostrar" => {
            let idx = indice.unwrap_or(0);
            let ref_stash = format!("stash@{{{idx}}}");
            let bruto = git
                .executar(raiz, &["stash", "show", "-p", "--no-color", &ref_stash])
                .await?;
            let bytes_total = bruto.len();
            let (diff, truncado) = truncar_utf8(&bruto, MAX_BYTES_DIFF_PADRAO);
            let bytes = diff.len();
            let vazio = diff.trim().is_empty();
            Ok(ResultadoStash::Mostrado {
                indice: idx,
                ref_stash,
                diff,
                truncado,
                bytes,
                bytes_total,
                vazio,
            })
        }
        "aplicar" | "pop" => {
            let idx = indice.unwrap_or(0);
            let ref_stash = format!("stash@{{{idx}}}");
            let sub = if acao == "pop" { "pop" } else { "apply" };
            match git.executar(raiz, &["stash", sub, &ref_stash]).await {
                Ok(_) => {
                    let total = listar_stashes(git, raiz).await?.len();
                    Ok(ResultadoStash::Aplicado {
                        acao: acao.to_string(),
                        indice: idx,
                        ref_stash,
                        mantido: acao == "aplicar",
                        total,
                    })
                }
                Err(ErroGit::GitFalhou { mensagem, .. }) => {
                    let st = git_status(git, raiz).await?;
                    if !st.conflitos.is_empty() {
                        return Ok(ResultadoStash::Conflito {
                            acao: acao.to_string(),
                            ref_stash,
                            arquivos: st.conflitos,
                        });
                    }
                    Err(ErroGit::git_falhou(mensagem))
                }
                Err(outro) => Err(outro),
            }
        }
        outro => Err(ErroGit::argumento(format!(
            "acao inválida: {outro} (use salvar, listar, mostrar, aplicar ou pop)."
        ))),
    }
}

// ---------------------------------------------------------------------------
// git_tag
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, Serialize)]
pub struct InfoTag {
    pub nome: String,
    pub hash: String,
    pub data: String,
    pub assunto: String,
}

#[derive(Debug, Clone)]
pub enum ResultadoTag {
    Listado {
        tags: Vec<InfoTag>,
        total: usize,
        truncado: bool,
    },
    Criado {
        nome: String,
        hash: String,
        mensagem: String,
    },
}

pub async fn git_tag(
    git: &ExecutorGit,
    raiz: &Path,
    acao: &str,
    nome: Option<&str>,
    commit: Option<&str>,
    mensagem: Option<&str>,
) -> ResultadoGit<ResultadoTag> {
    match acao {
        "listar" => {
            let out = git
                .executar(
                    raiz,
                    &[
                        "for-each-ref",
                        "--sort=-creatordate",
                        "--format=%(refname:short)%1f%(objectname)%1f%(creatordate:iso-strict)%1f%(subject)",
                        "refs/tags",
                    ],
                )
                .await?;
            let mut todas = Vec::new();
            for linha in out.lines() {
                if linha.trim().is_empty() {
                    continue;
                }
                let partes: Vec<&str> = linha.split('\x1f').collect();
                if partes.len() < 4 {
                    continue;
                }
                todas.push(InfoTag {
                    nome: partes[0].to_string(),
                    hash: partes[1].to_string(),
                    data: partes[2].to_string(),
                    assunto: partes[3].to_string(),
                });
            }
            let total = todas.len();
            let truncado = total > 200;
            todas.truncate(200);
            Ok(ResultadoTag::Listado {
                tags: todas,
                total,
                truncado,
            })
        }
        "criar" => {
            let nome = nome
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .ok_or_else(|| ErroGit::argumento("\"nome\" é obrigatório com acao=criar."))?;
            validar_nome_ref(nome, Some((git, raiz))).await?;
            let mensagem = mensagem
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .ok_or_else(|| ErroGit::argumento("\"mensagem\" é obrigatória com acao=criar."))?;

            // Recusa tag já existente
            if git
                .executar(
                    raiz,
                    &["rev-parse", "--verify", "-q", &format!("refs/tags/{nome}")],
                )
                .await
                .is_ok()
            {
                return Err(ErroGit::argumento(format!("A tag \"{nome}\" já existe.")));
            }

            let mut args = vec![
                "tag".to_string(),
                "-a".to_string(),
                nome.to_string(),
                "-m".to_string(),
                mensagem.to_string(),
            ];
            if let Some(c) = commit {
                args.push(validar_revisao(c)?);
            }
            git.executar_owned(raiz, &args, OpcoesGit::default())
                .await?;

            let hash = git
                .executar(
                    raiz,
                    &[
                        "rev-parse",
                        "--verify",
                        &format!("refs/tags/{nome}^{{commit}}"),
                    ],
                )
                .await
                .unwrap_or_default()
                .trim()
                .to_string();

            Ok(ResultadoTag::Criado {
                nome: nome.to_string(),
                hash,
                mensagem: mensagem.to_string(),
            })
        }
        outro => Err(ErroGit::argumento(format!(
            "acao inválida: {outro} (use listar ou criar)."
        ))),
    }
}

// ---------------------------------------------------------------------------
// git_clone
// ---------------------------------------------------------------------------

#[derive(Debug, Clone)]
pub struct ResultadoClone {
    pub destino: String,
    pub url: String,
    pub branch: Option<String>,
    pub hash: Option<String>,
    pub profundidade: Option<u32>,
}

pub fn validar_url_clone_padrao(url: &str) -> ResultadoGit<String> {
    let limpo = url.trim();
    if limpo.is_empty() {
        return Err(ErroGit::argumento("\"url\" é obrigatório."));
    }
    if limpo.starts_with('-') {
        return Err(ErroGit::argumento("URL não pode começar com \"-\"."));
    }
    if limpo.contains('@') && limpo.starts_with("http") && limpo.contains(':') {
        // Verifica se há senha embutida (`https://user:pass@host`)
        if let Some(pos_at) = limpo.find('@') {
            if let Some(apos_scheme) = limpo.find("://") {
                let cred = &limpo[apos_scheme + 3..pos_at];
                if cred.contains(':') {
                    return Err(ErroGit::argumento(
                        "Não coloque senha ou token na URL do clone.",
                    ));
                }
            }
        }
    }
    if analisar_url_remota(limpo).is_none() {
        return Err(ErroGit::argumento(
            "URL não permitida: use um repositório em github.com ou bitbucket.org (https ou ssh git@).",
        ));
    }
    Ok(limpo.to_string())
}

#[allow(clippy::too_many_arguments)]
pub async fn git_clone(
    git: &ExecutorGit,
    url: &str,
    destino: &str,
    branch: Option<&str>,
    profundidade: Option<u32>,
    raizes_permitidas: &[PathBuf],
    permitir_qualquer_pasta: bool,
    permitir_url_local: bool,
    credencial: Option<CredencialGit>,
) -> ResultadoGit<ResultadoClone> {
    let url_ok = if permitir_url_local {
        let u = url.trim();
        if u.is_empty() || u.starts_with('-') {
            return Err(ErroGit::argumento("URL inválida."));
        }
        u.to_string()
    } else {
        validar_url_clone_padrao(url)?
    };

    let destino_limpo = destino.trim();
    if destino_limpo.is_empty() {
        return Err(ErroGit::argumento("\"destino\" é obrigatório."));
    }
    let caminho_dest = PathBuf::from(destino_limpo);
    if !caminho_dest.is_absolute() {
        return Err(ErroGit::repo(format!(
            "O destino tem de ser um caminho absoluto: {destino_limpo}"
        )));
    }
    if destino_limpo.split(['/', '\\']).any(|s| s == "..") {
        return Err(ErroGit::repo(format!(
            "O destino não pode conter \"..\": {destino_limpo}"
        )));
    }
    if caminho_dest.exists() {
        return Err(ErroGit::argumento(format!(
            "A pasta de destino já existe: {destino_limpo}"
        )));
    }

    let pai = caminho_dest
        .parent()
        .ok_or_else(|| ErroGit::repo(format!("Destino inválido sem pasta pai: {destino_limpo}")))?;
    if !pai.is_dir() {
        return Err(ErroGit::repo(format!(
            "A pasta pai do destino não existe: {}",
            pai.display()
        )));
    }
    let pai_real = fs::canonicalize(pai)
        .map(limpar_caminho_canonico)
        .map_err(|_| ErroGit::repo(format!("Pasta pai inacessível: {}", pai.display())))?;

    if !permitir_qualquer_pasta
        && !raizes_permitidas
            .iter()
            .filter_map(|r| fs::canonicalize(r).ok().map(limpar_caminho_canonico))
            .any(|r| esta_dentro(&r, &pai_real))
    {
        return Err(ErroGit::repo(format!(
            "O destino está fora das pastas permitidas: {destino_limpo}"
        )));
    }

    let mut args = vec!["clone".to_string()];
    if let Some(b) = branch {
        validar_nome_ref_sintaxe(b.trim())?;
        args.push("--branch".to_string());
        args.push(b.trim().to_string());
    }
    if let Some(prof) = profundidade {
        if prof == 0 || prof > 100_000 {
            return Err(ErroGit::argumento(
                "\"profundidade\" tem de estar entre 1 e 100000.",
            ));
        }
        args.push("--depth".to_string());
        args.push(prof.to_string());
    }
    args.push("--".to_string());
    args.push(url_ok.clone());
    args.push(destino_limpo.to_string());

    git.executar_owned(
        &pai_real,
        &args,
        OpcoesGit {
            tempo_limite: Some(TEMPO_LIMITE_CLONE),
            credencial,
            ..Default::default()
        },
    )
    .await?;

    let dest_real = fs::canonicalize(&caminho_dest)
        .map(limpar_caminho_canonico)
        .unwrap_or(caminho_dest);
    let br = branch_atual(git, &dest_real).await;
    let hash = head_hash(git, &dest_real).await;

    Ok(ResultadoClone {
        destino: dest_real.to_string_lossy().to_string(),
        url: mascarar_credenciais(&url_ok),
        branch: br,
        hash,
        profundidade,
    })
}
