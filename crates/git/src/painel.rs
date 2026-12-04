//! Operações do painel de controle de versão (AIE-229): status com marcação de arquivos
//! protegidos, stage/unstage/descartar, commit com modelo de mensagem, pull, push e prévia de diff.

use std::fs;
use std::sync::Arc;

use ai_ecosystem_core::segredos::CofreSegredos;
use chrono::{DateTime, Local};
use serde::{Deserialize, Serialize};

use crate::cadastro::{resolver_raiz_e_subpasta, RepositorioCadastrado};
use crate::credencial::resolver_credencial_cofre;
use crate::erros::{ErroGit, ResultadoGit};
use crate::executor::{ExecutorGit, OpcoesGit};
use crate::guardas::{eh_caminho_sensivel, validar_pathspec};
use crate::local::status::analisar_status_porcelain_v2;
use crate::repositorios::{esta_dentro, limpar_caminho_canonico};

/// Entrada de mudança exibida nas listas do painel (Preparados, Alterações, Em conflito).
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct ItemMudancaUi {
    pub caminho: String,
    /// Letra do estado: M, A, D, R, C, U (novo/não rastreado), ! (conflito).
    pub codigo: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub origem: Option<String>,
    pub rastreado: bool,
    pub protegido: bool,
}

/// Estado completo de um repositório para o painel de controle de versão e barra de status.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct StatusPainelGit {
    pub repositorio_id: String,
    pub nome: String,
    pub branch: Option<String>,
    pub upstream: Option<String>,
    pub ahead: u32,
    pub behind: u32,
    pub limpo: bool,
    pub limitacao_pasta: Option<String>,
    pub preparados: Vec<ItemMudancaUi>,
    pub alteracoes: Vec<ItemMudancaUi>,
    pub em_conflito: Vec<ItemMudancaUi>,
    pub tem_protegidos_pendentes: bool,
}

/// Resultado de preparar arquivos (informa se algum arquivo de credencial foi pulado).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ResultadoPreparar {
    pub preparados: usize,
    pub protegidos_ignorados: Vec<String>,
}

/// Resultado de um commit feito pelo painel.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ResultadoCommitPainel {
    pub hash: String,
    pub hash_curto: String,
    pub mensagem: String,
    pub arquivos: usize,
    pub protegidos_ignorados: Vec<String>,
}

/// Resultado de pull pelo painel.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ResultadoPullPainel {
    pub ok: bool,
    pub conflitos: Vec<String>,
    pub mensagem: String,
    pub resumo: String,
}

/// Resultado de push pelo painel.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ResultadoPushPainel {
    pub ok: bool,
    pub precisa_upstream: bool,
    pub mensagem: String,
    pub resumo: String,
}

/// Prévia do diff de um arquivo selecionado no painel.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PreviaDiffArquivo {
    pub caminho: String,
    pub protegido: bool,
    pub diff: String,
    pub truncado: bool,
}

/// Renderiza o modelo de mensagem com os placeholders `{{data}}`, `{{arquivos}}`,
/// `{{maquina}}` e `{{repositorio}}`.
pub fn renderizar_modelo_mensagem(
    modelo: &str,
    nome_repositorio: &str,
    qtd_arquivos: usize,
    agora: DateTime<Local>,
) -> String {
    let base = if modelo.trim().is_empty() {
        crate::cadastro::MODELO_MENSAGEM_PADRAO
    } else {
        modelo
    };
    let data = agora.format("%d/%m/%Y %H:%M").to_string();
    let arquivos = if qtd_arquivos == 1 {
        "1 arquivo".to_string()
    } else {
        format!("{qtd_arquivos} arquivos")
    };
    let maquina = std::env::var("COMPUTERNAME")
        .or_else(|_| std::env::var("HOSTNAME"))
        .unwrap_or_else(|_| "este-pc".to_string());

    base.replace("{{data}}", &data)
        .replace("{{arquivos}}", &arquivos)
        .replace("{{maquina}}", &maquina)
        .replace("{{repositorio}}", nome_repositorio)
}

/// Obtém o status detalhado do repositório para o painel e barra de status.
pub async fn status_painel(
    git: &ExecutorGit,
    repo: &RepositorioCadastrado,
) -> ResultadoGit<StatusPainelGit> {
    let (raiz, subpasta) = resolver_raiz_e_subpasta(git, repo).await?;
    let mut args = vec![
        "status".to_string(),
        "--porcelain=v2".to_string(),
        "--branch".to_string(),
        "-z".to_string(),
    ];
    if let Some(ref sub) = subpasta {
        args.push("--".to_string());
        args.push(sub.clone());
    }
    let saida = git
        .executar_owned(&raiz, &args, OpcoesGit::default())
        .await?;
    let parsed = analisar_status_porcelain_v2(&saida.stdout);

    let preparados: Vec<ItemMudancaUi> = parsed
        .staged
        .into_iter()
        .map(|e| {
            let protegido = eh_caminho_sensivel(&e.caminho);
            ItemMudancaUi {
                caminho: e.caminho,
                codigo: e.status,
                origem: e.origem,
                rastreado: true,
                protegido,
            }
        })
        .collect();

    let mut alteracoes: Vec<ItemMudancaUi> = parsed
        .unstaged
        .into_iter()
        .map(|e| {
            let protegido = eh_caminho_sensivel(&e.caminho);
            ItemMudancaUi {
                caminho: e.caminho,
                codigo: e.status,
                origem: e.origem,
                rastreado: true,
                protegido,
            }
        })
        .collect();

    for caminho in parsed.untracked {
        let protegido = eh_caminho_sensivel(&caminho);
        alteracoes.push(ItemMudancaUi {
            caminho,
            codigo: "U".to_string(),
            origem: None,
            rastreado: false,
            protegido,
        });
    }

    alteracoes.sort_by(|a, b| a.caminho.cmp(&b.caminho));

    let em_conflito: Vec<ItemMudancaUi> = parsed
        .conflitos
        .into_iter()
        .map(|caminho| {
            let protegido = eh_caminho_sensivel(&caminho);
            ItemMudancaUi {
                caminho,
                codigo: "!".to_string(),
                origem: None,
                rastreado: true,
                protegido,
            }
        })
        .collect();

    let tem_protegidos_pendentes =
        alteracoes.iter().any(|i| i.protegido) || preparados.iter().any(|i| i.protegido);

    let limpo = preparados.is_empty() && alteracoes.is_empty() && em_conflito.is_empty();

    Ok(StatusPainelGit {
        repositorio_id: repo.id.clone(),
        nome: repo.nome.clone(),
        branch: parsed.branch,
        upstream: parsed.upstream,
        ahead: parsed.ahead,
        behind: parsed.behind,
        limpo,
        limitacao_pasta: subpasta,
        preparados,
        alteracoes,
        em_conflito,
        tem_protegidos_pendentes,
    })
}

/// Prepara arquivos (stage). Em modo `todos`, exclui automaticamente arquivos de credenciais
/// a menos que `incluir_protegidos` seja explicitamente `true`.
pub async fn preparar_arquivos(
    git: &ExecutorGit,
    repo: &RepositorioCadastrado,
    caminhos: &[String],
    todos: bool,
    incluir_protegidos: bool,
) -> ResultadoGit<ResultadoPreparar> {
    let (raiz, _) = resolver_raiz_e_subpasta(git, repo).await?;

    let mut selecionados = Vec::new();
    let mut protegidos_ignorados = Vec::new();

    if todos {
        let st = status_painel(git, repo).await?;
        for item in st.alteracoes.into_iter().chain(st.em_conflito) {
            if item.protegido && !incluir_protegidos {
                protegidos_ignorados.push(item.caminho);
            } else {
                selecionados.push(item.caminho);
            }
        }
    } else {
        validar_pathspec(caminhos)?;
        for caminho in caminhos {
            if eh_caminho_sensivel(caminho) && !incluir_protegidos {
                protegidos_ignorados.push(caminho.clone());
            } else {
                selecionados.push(caminho.clone());
            }
        }
    }

    if selecionados.is_empty() {
        return Ok(ResultadoPreparar {
            preparados: 0,
            protegidos_ignorados,
        });
    }

    let mut args = vec!["add".to_string(), "--".to_string()];
    args.extend(selecionados.iter().cloned());
    git.executar_owned(&raiz, &args, OpcoesGit::default())
        .await?;

    Ok(ResultadoPreparar {
        preparados: selecionados.len(),
        protegidos_ignorados,
    })
}

/// Remove arquivos do stage (unstage), tratando repositórios ainda sem primeiro commit.
pub async fn despreparar_arquivos(
    git: &ExecutorGit,
    repo: &RepositorioCadastrado,
    caminhos: &[String],
    todos: bool,
) -> ResultadoGit<usize> {
    let (raiz, subpasta) = resolver_raiz_e_subpasta(git, repo).await?;
    let tem_head = git
        .executar(&raiz, &["rev-parse", "--verify", "HEAD"])
        .await
        .is_ok();

    if todos {
        let st = status_painel(git, repo).await?;
        if st.preparados.is_empty() {
            return Ok(0);
        }
        let qtd = st.preparados.len();
        if tem_head {
            let mut args = vec!["reset".to_string(), "HEAD".to_string(), "--".to_string()];
            if let Some(sub) = subpasta {
                args.push(sub);
            } else {
                args.push(".".to_string());
            }
            git.executar_owned(&raiz, &args, OpcoesGit::default())
                .await?;
        } else {
            let mut args = vec![
                "rm".to_string(),
                "--cached".to_string(),
                "-r".to_string(),
                "--".to_string(),
            ];
            for item in &st.preparados {
                args.push(item.caminho.clone());
            }
            git.executar_owned(&raiz, &args, OpcoesGit::default())
                .await?;
        }
        return Ok(qtd);
    }

    validar_pathspec(caminhos)?;
    if tem_head {
        let mut args = vec!["reset".to_string(), "HEAD".to_string(), "--".to_string()];
        args.extend(caminhos.iter().cloned());
        git.executar_owned(&raiz, &args, OpcoesGit::default())
            .await?;
    } else {
        let mut args = vec!["rm".to_string(), "--cached".to_string(), "--".to_string()];
        args.extend(caminhos.iter().cloned());
        git.executar_owned(&raiz, &args, OpcoesGit::default())
            .await?;
    }
    Ok(caminhos.len())
}

/// Descarta alterações locais (irreversível; a UI deve confirmar antes de chamar).
pub async fn descartar_arquivos(
    git: &ExecutorGit,
    repo: &RepositorioCadastrado,
    caminhos: &[String],
) -> ResultadoGit<usize> {
    validar_pathspec(caminhos)?;
    let (raiz, _) = resolver_raiz_e_subpasta(git, repo).await?;
    let st = status_painel(git, repo).await?;

    let mut rastreados = Vec::new();
    let mut nao_rastreados = Vec::new();
    for caminho in caminhos {
        let eh_untracked = st
            .alteracoes
            .iter()
            .any(|i| !i.rastreado && i.caminho == *caminho);
        if eh_untracked {
            nao_rastreados.push(caminho.clone());
        } else {
            rastreados.push(caminho.clone());
        }
    }

    if !rastreados.is_empty() {
        let mut args = vec!["checkout".to_string(), "--".to_string()];
        args.extend(rastreados.iter().cloned());
        git.executar_owned(&raiz, &args, OpcoesGit::default())
            .await?;
    }

    for rel in &nao_rastreados {
        let alvo = raiz.join(rel);
        if alvo.exists() {
            let canon = fs::canonicalize(&alvo)
                .map(limpar_caminho_canonico)
                .unwrap_or_else(|_| alvo.clone());
            if !esta_dentro(&raiz, &canon) {
                return Err(ErroGit::argumento(format!(
                    "Caminho fora do repositório: {rel}"
                )));
            }
            if canon.is_dir() {
                fs::remove_dir_all(&canon).map_err(|e| {
                    ErroGit::git_falhou(format!("Falha ao remover pasta {rel}: {e}"))
                })?;
            } else {
                fs::remove_file(&canon).map_err(|e| {
                    ErroGit::git_falhou(format!("Falha ao remover arquivo {rel}: {e}"))
                })?;
            }
        }
    }

    Ok(caminhos.len())
}

/// Cria um commit pelo painel. Se não houver nada preparado e `preparar_tudo_se_vazio` estiver
/// ligado, prepara tudo exceto credenciais protegidas.
pub async fn commit_painel(
    git: &ExecutorGit,
    repo: &RepositorioCadastrado,
    mensagem: &str,
) -> ResultadoGit<ResultadoCommitPainel> {
    let (raiz, _) = resolver_raiz_e_subpasta(git, repo).await?;
    let mut st = status_painel(git, repo).await?;
    if !st.em_conflito.is_empty() {
        return Err(ErroGit::git_falhou(
            "Resolva os arquivos em conflito antes de criar o commit.",
        ));
    }

    let mut protegidos_ignorados = Vec::new();
    if st.preparados.is_empty() {
        if repo.preparar_tudo_se_vazio {
            let prep = preparar_arquivos(git, repo, &[], true, false).await?;
            protegidos_ignorados = prep.protegidos_ignorados;
            st = status_painel(git, repo).await?;
        }
        if st.preparados.is_empty() {
            return Err(ErroGit::argumento(
                "Não há alterações preparadas para commitar.",
            ));
        }
    }

    let qtd_arquivos = st.preparados.len();
    let msg_final = if mensagem.trim().is_empty() {
        renderizar_modelo_mensagem(
            &repo.modelo_mensagem,
            &repo.nome,
            qtd_arquivos,
            Local::now(),
        )
    } else {
        mensagem.trim().to_string()
    };

    git.executar(&raiz, &["commit", "-m", &msg_final]).await?;
    let hash = git
        .executar(&raiz, &["rev-parse", "HEAD"])
        .await
        .unwrap_or_default()
        .trim()
        .to_string();
    let hash_curto = hash.chars().take(7).collect();

    Ok(ResultadoCommitPainel {
        hash,
        hash_curto,
        mensagem: msg_final,
        arquivos: qtd_arquivos,
        protegidos_ignorados,
    })
}

/// Executa `git pull` usando a estratégia configurada do repositório e askpass quando há secret.
pub async fn pull_painel(
    git: &ExecutorGit,
    cofre: Option<&Arc<dyn CofreSegredos>>,
    repo: &RepositorioCadastrado,
) -> ResultadoGit<ResultadoPullPainel> {
    let (raiz, _) = resolver_raiz_e_subpasta(git, repo).await?;
    let credencial = resolver_credencial_opcional(cofre, repo.secret.as_deref())?;

    let mut args = vec![
        "pull".to_string(),
        repo.estrategia_pull.flag_git().to_string(),
    ];
    let remoto = repo.remoto.trim();
    if !remoto.is_empty() {
        args.push(remoto.to_string());
        if !repo.branch.trim().is_empty() {
            args.push(repo.branch.trim().to_string());
        }
    }

    let saida = git
        .executar_owned(
            &raiz,
            &args,
            OpcoesGit {
                credencial,
                permitir_flags_internas: true,
                ..OpcoesGit::default()
            },
        )
        .await;

    match saida {
        Ok(res) => Ok(ResultadoPullPainel {
            ok: true,
            conflitos: Vec::new(),
            mensagem: "Alterações trazidas com sucesso.".to_string(),
            resumo: res.stdout.trim().to_string(),
        }),
        Err(ErroGit::GitAusente(m)) => Err(ErroGit::GitAusente(m)),
        Err(erro) => {
            let st = status_painel(git, repo).await.ok();
            let conflitos: Vec<String> = st
                .map(|s| s.em_conflito.into_iter().map(|i| i.caminho).collect())
                .unwrap_or_default();
            let msg = git.redigir(&erro.to_string());
            if !conflitos.is_empty() {
                return Ok(ResultadoPullPainel {
                    ok: false,
                    conflitos,
                    mensagem: "Conflito ao trazer alterações. Resolva os arquivos listados em Em conflito."
                        .to_string(),
                    resumo: msg,
                });
            }
            Ok(ResultadoPullPainel {
                ok: false,
                conflitos: Vec::new(),
                mensagem: formatar_erro_remoto(repo.secret.as_deref(), &msg),
                resumo: msg,
            })
        }
    }
}

/// Executa `git push` usando askpass quando há secret configurada.
pub async fn push_painel(
    git: &ExecutorGit,
    cofre: Option<&Arc<dyn CofreSegredos>>,
    repo: &RepositorioCadastrado,
    configurar_upstream: bool,
) -> ResultadoGit<ResultadoPushPainel> {
    let (raiz, _) = resolver_raiz_e_subpasta(git, repo).await?;
    let credencial = resolver_credencial_opcional(cofre, repo.secret.as_deref())?;

    let st = status_painel(git, repo).await?;
    let branch = st
        .branch
        .clone()
        .filter(|b| !b.is_empty())
        .unwrap_or_else(|| repo.branch.clone());
    let remoto = if repo.remoto.trim().is_empty() {
        "origin"
    } else {
        repo.remoto.trim()
    };

    if st.upstream.is_none() && !configurar_upstream {
        return Ok(ResultadoPushPainel {
            ok: false,
            precisa_upstream: true,
            mensagem: format!(
                "A branch \"{branch}\" ainda não está ligada ao remoto \"{remoto}\". Confirme para enviar e criar o vínculo (upstream)."
            ),
            resumo: String::new(),
        });
    }

    let mut args = vec!["push".to_string()];
    if configurar_upstream {
        args.push("--set-upstream".to_string());
    }
    args.push(remoto.to_string());
    if !branch.is_empty() {
        args.push(branch);
    }

    let saida = git
        .executar_owned(
            &raiz,
            &args,
            OpcoesGit {
                credencial,
                ..OpcoesGit::default()
            },
        )
        .await;

    match saida {
        Ok(res) => Ok(ResultadoPushPainel {
            ok: true,
            precisa_upstream: false,
            mensagem: "Alterações enviadas para o remoto.".to_string(),
            resumo: if res.stderr.trim().is_empty() {
                res.stdout.trim().to_string()
            } else {
                res.stderr.trim().to_string()
            },
        }),
        Err(ErroGit::GitAusente(m)) => Err(ErroGit::GitAusente(m)),
        Err(erro) => {
            let msg = git.redigir(&erro.to_string());
            Ok(ResultadoPushPainel {
                ok: false,
                precisa_upstream: false,
                mensagem: formatar_erro_remoto(repo.secret.as_deref(), &msg),
                resumo: msg,
            })
        }
    }
}

/// Obtém uma prévia do diff de um arquivo para o painel lateral (zona 7).
pub async fn diff_arquivo_painel(
    git: &ExecutorGit,
    repo: &RepositorioCadastrado,
    caminho: &str,
    staged: bool,
) -> ResultadoGit<PreviaDiffArquivo> {
    validar_pathspec(&[caminho.to_string()])?;
    let protegido = eh_caminho_sensivel(caminho);
    if protegido {
        return Ok(PreviaDiffArquivo {
            caminho: caminho.to_string(),
            protegido: true,
            diff: "Arquivo de credencial protegido: o conteúdo fica oculto na prévia.".to_string(),
            truncado: false,
        });
    }

    let (raiz, _) = resolver_raiz_e_subpasta(git, repo).await?;
    let args: Vec<&str> = if staged {
        vec!["diff", "--cached", "--", caminho]
    } else {
        vec!["diff", "--", caminho]
    };
    let mut texto = git.executar(&raiz, &args).await.unwrap_or_default();

    // Se vazio (ex.: arquivo novo ainda não rastreado), mostra o início do arquivo.
    if texto.trim().is_empty() && !staged {
        let alvo = raiz.join(caminho);
        if alvo.is_file() {
            if let Ok(conteudo) = fs::read_to_string(&alvo) {
                texto = conteudo
                    .lines()
                    .take(200)
                    .map(|l| format!("+{l}"))
                    .collect::<Vec<_>>()
                    .join("\n");
            }
        }
    }

    const LIMITE_PREVIA: usize = 32_000;
    let truncado = texto.len() > LIMITE_PREVIA;
    if truncado {
        let mut fim = LIMITE_PREVIA;
        while fim > 0 && !texto.is_char_boundary(fim) {
            fim -= 1;
        }
        texto.truncate(fim);
    }

    Ok(PreviaDiffArquivo {
        caminho: caminho.to_string(),
        protegido: false,
        diff: texto,
        truncado,
    })
}

pub(crate) fn resolver_credencial_opcional(
    cofre: Option<&Arc<dyn CofreSegredos>>,
    secret: Option<&str>,
) -> ResultadoGit<Option<crate::credencial::CredencialGit>> {
    match secret.map(str::trim).filter(|s| !s.is_empty()) {
        Some(nome) => {
            let c = cofre.ok_or_else(|| {
                ErroGit::remoto(
                    "cofre_bloqueado",
                    format!(
                        "A secret \"{nome}\" não pôde ser lida porque os segredos estão travados."
                    ),
                    None,
                    None,
                )
            })?;
            Ok(Some(resolver_credencial_cofre(c.as_ref(), nome)?))
        }
        None => Ok(None),
    }
}

pub(crate) fn formatar_erro_remoto(secret: Option<&str>, msg: &str) -> String {
    let lower = msg.to_lowercase();
    let parece_auth = lower.contains("authentication")
        || lower.contains("permission denied")
        || lower.contains("could not read username")
        || lower.contains("401")
        || lower.contains("403");
    if parece_auth {
        if let Some(nome) = secret.map(str::trim).filter(|s| !s.is_empty()) {
            return format!(
                "Falha de credencial usando a secret \"{nome}\" do Environment Keys. Verifique o token e tente novamente."
            );
        }
        return "Falha de credencial ao acessar o remoto. Verifique suas credenciais do Git ou escolha uma secret do Environment Keys."
            .to_string();
    }
    msg.to_string()
}

#[cfg(test)]
mod testes {
    use super::*;
    use crate::cadastro::{iniciar_repositorio, PedidoInitRepositorio};
    use tempfile::TempDir;

    #[test]
    fn renderiza_modelo_mensagem_com_placeholders() {
        let dt = Local::now();
        let texto = renderizar_modelo_mensagem(
            "Backup {{repositorio}} ({{arquivos}}) em {{data}} por {{maquina}}",
            "Cofre",
            3,
            dt,
        );
        assert!(texto.contains("Cofre"));
        assert!(texto.contains("3 arquivos"));
        assert!(!texto.contains("{{"));
    }

    #[tokio::test]
    async fn preparar_todos_exclui_credenciais_por_padrao() {
        let tmp = TempDir::new().unwrap();
        let dados = tmp.path().join("dados");
        let pasta = tmp.path().join("repo");
        let git = ExecutorGit::padrao(None);

        let repo = iniciar_repositorio(
            &git,
            None,
            &dados,
            PedidoInitRepositorio {
                pasta: pasta.to_string_lossy().to_string(),
                nome: Some("Repo".to_string()),
                branch_inicial: Some("main".to_string()),
                url_remoto: None,
                secret: None,
            },
        )
        .await
        .unwrap();
        // Remove .gitignore para testar a proteção mesmo sem gitignore
        fs::remove_file(pasta.join(".gitignore")).unwrap();
        fs::write(pasta.join("nota.md"), "conteudo\n").unwrap();
        fs::write(pasta.join(".env"), "SEGREDO=123\n").unwrap();
        fs::write(pasta.join("segredos.enc"), "bin").unwrap();

        let st = status_painel(&git, &repo).await.unwrap();
        assert!(st.tem_protegidos_pendentes);
        assert!(st
            .alteracoes
            .iter()
            .any(|a| a.caminho == ".env" && a.protegido));
        assert!(st
            .alteracoes
            .iter()
            .any(|a| a.caminho == "segredos.enc" && a.protegido));

        let res = preparar_arquivos(&git, &repo, &[], true, false)
            .await
            .unwrap();
        assert_eq!(res.preparados, 1);
        assert!(res.protegidos_ignorados.contains(&".env".to_string()));
        assert!(res
            .protegidos_ignorados
            .contains(&"segredos.enc".to_string()));

        let st2 = status_painel(&git, &repo).await.unwrap();
        assert_eq!(st2.preparados.len(), 1);
        assert_eq!(st2.preparados[0].caminho, "nota.md");
    }
}
