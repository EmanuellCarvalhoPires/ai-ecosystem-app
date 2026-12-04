//! Gerenciamento de repositório (AIE-233, design v2):
//! - Branches: listar locais e remotas (atual, mesclada, sem_remota, a_frente, atras),
//!   trocar (com opção de guardar alterações em stash), criar (com detecção de projeto
//!   do fluxo com Jira `#dev/projeto`), apagar local (`-d` / `-D`), e apagar remota via PR
//!   pelo gitflow com `close_source_branch: true` (sem jamais fazer merge).
//! - Stashes: listar com origem (`Sync automático` / `Manual`) e lista de arquivos,
//!   aplicar (`apply`), aplicar e remover (`pop`), descartar (`drop`).
//! - Remotos: listar, adicionar, editar URL, remover.
//! - `.gitignore`: ler, salvar (preservando EOL), adicionar caminho atual (avisando se rastreado).
//! - Links do provedor (GitHub / Bitbucket): repositório, branch, commits, PRs, arquivo e histórico.
//! - Apagar repositório: exige confirmação com nome exato, remove apenas `.git` (lixeira quando
//!   possível), preserva 100% dos arquivos de trabalho e descadastra o repositório.

use std::collections::HashSet;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use ai_ecosystem_core::segredos::CofreSegredos;
use serde::{Deserialize, Serialize};

use crate::cadastro::{
    obter_repositorio, remover_repositorio, resolver_raiz_e_subpasta, validar_url_remota_sintaxe,
    RepositorioCadastrado,
};
use crate::erros::{ErroGit, ResultadoGit};
use crate::executor::{ExecutorGit, OpcoesGit};
use crate::local::status::git_info_remoto;
use crate::provedores::bitbucket::ClienteBitbucket;
use crate::provedores::github::ClienteGithub;
use crate::provedores::http::{localizar_secret_provedor, ContextoHttp};
use crate::provedores::tipos::UrlsProvedores;
use crate::repositorios::{analisar_url_remota, listar_projetos_cofre, IdProvedor};

const SEP_CAMPO: char = '\x1f';
const SEP_REGISTRO: char = '\x1e';
const PREFIXO_STASH_SYNC: &str = "aie-sync-auto";

// ---------------------------------------------------------------------------
// Branches
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BranchGerenciarUi {
    pub nome: String,
    pub remota: bool,
    pub atual: bool,
    pub mesclada: bool,
    pub sem_remota: bool,
    pub upstream: Option<String>,
    pub a_frente: u32,
    pub atras: u32,
    pub hash_curto: String,
    pub ultimo_commit: String,
    pub data_iso: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ListaBranchesUi {
    pub atual: Option<String>,
    pub eh_projeto_jira: bool,
    pub nome_projeto_jira: Option<String>,
    pub tem_alteracoes_locais: bool,
    pub locais: Vec<BranchGerenciarUi>,
    pub remotas: Vec<BranchGerenciarUi>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ResultadoTrocaBranch {
    pub branch: String,
    pub stash_criado: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DestinoGitflowPr {
    pub origem: String,
    pub destino: String,
    pub destinos_possiveis: Vec<String>,
    pub provedor: Option<String>,
    pub nome_provedor: Option<String>,
    pub pode_abrir_pr: bool,
    pub motivo_indisponivel: Option<String>,
    pub titulo_sugerido: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ResultadoPrApagarRemota {
    pub numero: u64,
    pub url: String,
    pub origem: String,
    pub destino: String,
    pub provedor: String,
    pub fechar_origem_ativo: bool,
}

/// Normaliza caminho para comparação insensível a maiúsculas no Windows.
fn normalizar_caminho_comp(p: &Path) -> String {
    let s = fs::canonicalize(p)
        .unwrap_or_else(|_| p.to_path_buf())
        .to_string_lossy()
        .replace('\\', "/");
    let limpo = s
        .strip_prefix("//?/")
        .unwrap_or(&s)
        .trim_end_matches('/')
        .to_string();
    if cfg!(windows) {
        limpo.to_lowercase()
    } else {
        limpo
    }
}

/// Detecta se a raiz do repositório corresponde a um projeto `#dev/projeto` no cofre.
pub fn detectar_projeto_jira(raiz: &Path, pasta_cofre: Option<&Path>) -> Option<String> {
    let cofre = pasta_cofre?;
    let alvo = normalizar_caminho_comp(raiz);
    for proj in listar_projetos_cofre(cofre) {
        if let Some(ref clone) = proj.caminho_clone {
            if normalizar_caminho_comp(Path::new(clone)) == alvo {
                return Some(proj.nome);
            }
        }
    }
    None
}

fn analisar_track(track: &str) -> (u32, u32, bool) {
    let limpo = track.trim().trim_start_matches('[').trim_end_matches(']');
    if limpo.is_empty() {
        return (0, 0, false);
    }
    let mut a_frente = 0u32;
    let mut atras = 0u32;
    let mut gone = false;
    for parte in limpo.split(',') {
        let p = parte.trim();
        if let Some(n) = p.strip_prefix("ahead ") {
            a_frente = n.trim().parse().unwrap_or(0);
        } else if let Some(n) = p.strip_prefix("behind ") {
            atras = n.trim().parse().unwrap_or(0);
        } else if p == "gone" {
            gone = true;
        }
    }
    (a_frente, atras, gone)
}

async fn listar_mescladas(git: &ExecutorGit, raiz: &Path, remotas: bool) -> HashSet<String> {
    let args: &[&str] = if remotas {
        &["branch", "-r", "--merged", "--format=%(refname:short)"]
    } else {
        &["branch", "--merged", "--format=%(refname:short)"]
    };
    git.executar(raiz, args)
        .await
        .unwrap_or_default()
        .lines()
        .map(|l| l.trim().to_string())
        .filter(|l| !l.is_empty())
        .collect()
}

/// Lista branches locais e remotas do repositório para a aba Gerenciar.
pub async fn listar_branches_gerenciar(
    git: &ExecutorGit,
    repo: &RepositorioCadastrado,
    pasta_cofre: Option<&Path>,
) -> ResultadoGit<ListaBranchesUi> {
    let (raiz, _) = resolver_raiz_e_subpasta(git, repo).await?;
    let formato = format!(
        "--format=%(refname:short){SEP_CAMPO}%(HEAD){SEP_CAMPO}%(upstream:short){SEP_CAMPO}%(upstream:track){SEP_CAMPO}%(objectname:short){SEP_CAMPO}%(contents:subject){SEP_CAMPO}%(committerdate:iso-strict){SEP_REGISTRO}"
    );

    let saida_locais = git
        .executar(&raiz, &["for-each-ref", &formato, "refs/heads"])
        .await
        .unwrap_or_default();
    let saida_remotas = git
        .executar(&raiz, &["for-each-ref", &formato, "refs/remotes"])
        .await
        .unwrap_or_default();

    let mescladas_locais = listar_mescladas(git, &raiz, false).await;
    let mescladas_remotas = listar_mescladas(git, &raiz, true).await;

    let mut atual: Option<String> = None;
    let mut locais = Vec::new();
    for reg in saida_locais.split(SEP_REGISTRO) {
        let r = reg.trim_matches(['\r', '\n']);
        if r.is_empty() {
            continue;
        }
        let cols: Vec<&str> = r.split(SEP_CAMPO).collect();
        if cols.len() < 7 {
            continue;
        }
        let nome = cols[0].to_string();
        let eh_atual = cols[1].trim() == "*";
        if eh_atual {
            atual = Some(nome.clone());
        }
        let upstream = if cols[2].trim().is_empty() {
            None
        } else {
            Some(cols[2].trim().to_string())
        };
        let (a_frente, atras, gone) = analisar_track(cols[3]);
        let sem_remota = upstream.is_none() || gone;
        let mesclada = !eh_atual && mescladas_locais.contains(&nome);
        locais.push(BranchGerenciarUi {
            nome,
            remota: false,
            atual: eh_atual,
            mesclada,
            sem_remota,
            upstream,
            a_frente,
            atras,
            hash_curto: cols[4].to_string(),
            ultimo_commit: cols[5].to_string(),
            data_iso: cols[6].to_string(),
        });
    }

    // Ordena: branch atual primeiro, depois ordem alfabética.
    locais.sort_by(|a, b| b.atual.cmp(&a.atual).then_with(|| a.nome.cmp(&b.nome)));

    let mut remotas = Vec::new();
    for reg in saida_remotas.split(SEP_REGISTRO) {
        let r = reg.trim_matches(['\r', '\n']);
        if r.is_empty() {
            continue;
        }
        let cols: Vec<&str> = r.split(SEP_CAMPO).collect();
        if cols.len() < 7 {
            continue;
        }
        let nome = cols[0].to_string();
        if nome.ends_with("/HEAD") || !nome.contains('/') {
            continue;
        }
        let mesclada = mescladas_remotas.contains(&nome);
        remotas.push(BranchGerenciarUi {
            nome,
            remota: true,
            atual: false,
            mesclada,
            sem_remota: false,
            upstream: None,
            a_frente: 0,
            atras: 0,
            hash_curto: cols[4].to_string(),
            ultimo_commit: cols[5].to_string(),
            data_iso: cols[6].to_string(),
        });
    }
    remotas.sort_by(|a, b| a.nome.cmp(&b.nome));

    let status_curto = git
        .executar(&raiz, &["status", "--porcelain"])
        .await
        .unwrap_or_default();
    let tem_alteracoes_locais = !status_curto.trim().is_empty();

    let nome_projeto_jira = detectar_projeto_jira(&raiz, pasta_cofre);

    Ok(ListaBranchesUi {
        atual,
        eh_projeto_jira: nome_projeto_jira.is_some(),
        nome_projeto_jira,
        tem_alteracoes_locais,
        locais,
        remotas,
    })
}

/// Troca de branch, opcionalmente guardando alterações locais em stash antes.
pub async fn trocar_branch_gerenciar(
    git: &ExecutorGit,
    repo: &RepositorioCadastrado,
    branch: &str,
    remota: bool,
    guardar_em_stash: bool,
) -> ResultadoGit<ResultadoTrocaBranch> {
    let nome = branch.trim();
    if nome.is_empty() {
        return Err(ErroGit::argumento("Informe o nome da branch."));
    }
    let (raiz, _) = resolver_raiz_e_subpasta(git, repo).await?;

    let mut stash_criado = false;
    if guardar_em_stash {
        let msg = format!("Troca de branch para {nome}");
        let out = git
            .executar(&raiz, &["stash", "push", "-u", "-m", &msg])
            .await?;
        if !out.contains("No local changes to save") {
            stash_criado = true;
        }
    }

    let branch_final = if remota {
        let curto = nome.split_once('/').map(|(_, resto)| resto).unwrap_or(nome);
        // Se já existe branch local com esse nome, apenas faz checkout dela.
        let ref_local = format!("refs/heads/{curto}");
        if git
            .executar(&raiz, &["show-ref", "--verify", "--quiet", &ref_local])
            .await
            .is_ok()
        {
            git.executar(&raiz, &["checkout", curto]).await?;
        } else {
            git.executar(&raiz, &["checkout", "--track", nome]).await?;
        }
        curto.to_string()
    } else {
        git.executar(&raiz, &["checkout", nome]).await?;
        nome.to_string()
    };

    Ok(ResultadoTrocaBranch {
        branch: branch_final,
        stash_criado,
    })
}

/// Cria uma nova branch local (opcionalmente a partir de `base` e trocando para ela).
pub async fn criar_branch_gerenciar(
    git: &ExecutorGit,
    repo: &RepositorioCadastrado,
    nome: &str,
    base: Option<&str>,
    trocar: bool,
) -> ResultadoGit<String> {
    let limpo = nome.trim();
    if limpo.is_empty() {
        return Err(ErroGit::argumento("Informe o nome da nova branch."));
    }
    let (raiz, _) = resolver_raiz_e_subpasta(git, repo).await?;
    git.executar(&raiz, &["check-ref-format", "--branch", limpo])
        .await
        .map_err(|_| {
            ErroGit::argumento(format!(
                "Nome de branch inválido: \"{limpo}\". Evite espaços e caracteres especiais."
            ))
        })?;

    let base_limpa = base.map(str::trim).filter(|s| !s.is_empty());
    match (trocar, base_limpa) {
        (true, Some(b)) => {
            git.executar(&raiz, &["checkout", "-b", limpo, b]).await?;
        }
        (true, None) => {
            git.executar(&raiz, &["checkout", "-b", limpo]).await?;
        }
        (false, Some(b)) => {
            git.executar(&raiz, &["branch", limpo, b]).await?;
        }
        (false, None) => {
            git.executar(&raiz, &["branch", limpo]).await?;
        }
    }
    Ok(limpo.to_string())
}

/// Apaga uma branch local (`git branch -d` ou `-D`). Nunca apaga a branch atual nem remota.
pub async fn apagar_branch_local_gerenciar(
    git: &ExecutorGit,
    repo: &RepositorioCadastrado,
    nome: &str,
    forcar: bool,
) -> ResultadoGit<()> {
    let limpo = nome.trim();
    if limpo.is_empty() {
        return Err(ErroGit::argumento("Informe o nome da branch local."));
    }
    let (raiz, _) = resolver_raiz_e_subpasta(git, repo).await?;
    let atual = git
        .executar(&raiz, &["rev-parse", "--abbrev-ref", "HEAD"])
        .await
        .unwrap_or_default();
    if atual.trim() == limpo {
        return Err(ErroGit::argumento(
            "Não é possível apagar a branch atual. Troque para outra branch antes.",
        ));
    }
    let flag = if forcar { "-D" } else { "-d" };
    let args = vec!["branch".to_string(), flag.to_string(), limpo.to_string()];
    git.executar_owned(
        &raiz,
        &args,
        OpcoesGit {
            permitir_flags_internas: true,
            ..OpcoesGit::default()
        },
    )
    .await?;
    Ok(())
}

/// Calcula o destino padrão do gitflow para uma branch (usado no modal "Abrir PR para apagar a branch remota").
pub fn destino_gitflow_padrao(origem: &str, disponiveis: &[String]) -> String {
    let tem = |b: &str| disponiveis.iter().any(|x| x == b);
    let padrao_principal = if tem("main") {
        "main"
    } else if tem("master") {
        "master"
    } else {
        disponiveis.first().map(String::as_str).unwrap_or("main")
    };

    if origem.starts_with("feature/")
        || origem.starts_with("bugfix/")
        || origem.starts_with("chore/")
    {
        if tem("develop") {
            return "develop".to_string();
        }
        return padrao_principal.to_string();
    }
    if origem.starts_with("hotfix/") {
        if tem("develop") {
            return "develop".to_string();
        }
        return padrao_principal.to_string();
    }
    if origem == "develop" {
        return padrao_principal.to_string();
    }
    if tem("develop") && origem != "main" && origem != "master" {
        return "develop".to_string();
    }
    padrao_principal.to_string()
}

/// Remove prefixo de remoto (ex.: `origin/feature/x` -> `feature/x`).
fn limpar_nome_branch_remota(branch: &str, remoto_padrao: &str) -> String {
    let limpo = branch.trim();
    let pref = format!("{remoto_padrao}/");
    if let Some(resto) = limpo.strip_prefix(&pref) {
        return resto.to_string();
    }
    if let Some((_, resto)) = limpo.split_once('/') {
        // Só remove se o primeiro segmento parecer um remoto e não prefixo gitflow conhecido.
        let primeiro = limpo.split('/').next().unwrap_or("");
        if !matches!(
            primeiro,
            "feature" | "bugfix" | "hotfix" | "chore" | "release" | "fix" | "docs"
        ) {
            return resto.to_string();
        }
    }
    limpo.to_string()
}

/// Prepara os dados do modal "Abrir PR para apagar a branch remota".
pub async fn calcular_pr_apagar_remota(
    git: &ExecutorGit,
    repo: &RepositorioCadastrado,
    branch: &str,
) -> ResultadoGit<DestinoGitflowPr> {
    let (raiz, _) = resolver_raiz_e_subpasta(git, repo).await?;
    let remoto_nome = if repo.remoto.trim().is_empty() {
        "origin"
    } else {
        repo.remoto.trim()
    };
    let origem = limpar_nome_branch_remota(branch, remoto_nome);

    let lista = listar_branches_gerenciar(git, repo, None).await?;
    let mut disponiveis: Vec<String> = Vec::new();
    for b in &lista.locais {
        if b.nome != origem && !disponiveis.contains(&b.nome) {
            disponiveis.push(b.nome.clone());
        }
    }
    for b in &lista.remotas {
        let curto = limpar_nome_branch_remota(&b.nome, remoto_nome);
        if curto != origem && !disponiveis.contains(&curto) {
            disponiveis.push(curto);
        }
    }
    if disponiveis.is_empty() {
        disponiveis.push("main".to_string());
    }

    let destino = destino_gitflow_padrao(&origem, &disponiveis);

    let info_rem = git_info_remoto(git, &raiz, true, true).await.ok();
    let provedor_enum = info_rem.as_ref().and_then(|i| i.provedor);
    let (provedor, nome_provedor, pode_abrir_pr, motivo_indisponivel) = match provedor_enum {
        Some(IdProvedor::Github) => (
            Some("github".to_string()),
            Some("GitHub".to_string()),
            true,
            None,
        ),
        Some(IdProvedor::Bitbucket) => (
            Some("bitbucket".to_string()),
            Some("Bitbucket".to_string()),
            true,
            None,
        ),
        None => (
            None,
            None,
            false,
            Some(
                "O remoto deste repositório não é do GitHub nem do Bitbucket. Abra o PR manualmente no seu provedor."
                    .to_string(),
            ),
        ),
    };

    let titulo_sugerido = format!("Encerrar branch {origem}");

    Ok(DestinoGitflowPr {
        origem,
        destino,
        destinos_possiveis: disponiveis,
        provedor,
        nome_provedor,
        pode_abrir_pr,
        motivo_indisponivel,
        titulo_sugerido,
    })
}

/// Abre um Pull Request para encerrar a branch remota (com `close_source_branch: true` no Bitbucket).
/// Nunca faz merge — o usuário revisa e faz o merge no GitHub/Bitbucket.
pub async fn abrir_pr_apagar_remota(
    git: &ExecutorGit,
    repo: &RepositorioCadastrado,
    cofre: Option<&Arc<dyn CofreSegredos>>,
    origem: &str,
    destino: &str,
    titulo: &str,
    descricao: Option<&str>,
) -> ResultadoGit<ResultadoPrApagarRemota> {
    let (raiz, _) = resolver_raiz_e_subpasta(git, repo).await?;
    let remoto_nome = if repo.remoto.trim().is_empty() {
        "origin"
    } else {
        repo.remoto.trim()
    };
    let origem_limpa = limpar_nome_branch_remota(origem, remoto_nome);
    let destino_limpo = destino.trim();
    if origem_limpa.is_empty() || destino_limpo.is_empty() {
        return Err(ErroGit::argumento(
            "Informe a branch de origem e a branch de destino.",
        ));
    }
    if origem_limpa == destino_limpo {
        return Err(ErroGit::argumento(
            "A branch de origem e a de destino não podem ser iguais.",
        ));
    }

    let info_rem = git_info_remoto(git, &raiz, true, true).await?;
    let rem_item = info_rem
        .remotos
        .iter()
        .find(|r| r.nome == remoto_nome)
        .or_else(|| info_rem.remotos.first())
        .ok_or_else(|| {
            ErroGit::argumento("O repositório não tem remoto configurado para abrir PR.")
        })?;
    let referencia = analisar_url_remota(&rem_item.url_fetch).ok_or_else(|| {
        ErroGit::argumento(
            "O remoto não é do GitHub nem do Bitbucket. Não é possível abrir PR pelo app.",
        )
    })?;
    let cofre_arc = cofre.ok_or_else(|| {
        ErroGit::remoto(
            "cofre_bloqueado",
            "Libere os segredos do Environment Keys para abrir o PR no provedor.",
            None,
            None,
        )
    })?;

    let meta_secret =
        localizar_secret_provedor(cofre_arc, referencia.provedor, repo.secret.as_deref())?;
    let http = ContextoHttp {
        cofre: cofre_arc,
        nome_secret: meta_secret.nome,
        tipo_secret: meta_secret.tipo,
    };
    let urls = UrlsProvedores::default();
    let titulo_final = if titulo.trim().is_empty() {
        format!("Encerrar branch {origem_limpa}")
    } else {
        titulo.trim().to_string()
    };

    let pr = match referencia.provedor {
        IdProvedor::Bitbucket => {
            let cli = ClienteBitbucket::novo(&http, &referencia, &urls);
            cli.criar_pr_com_fechar_origem(
                &origem_limpa,
                destino_limpo,
                &titulo_final,
                descricao,
                false,
                true,
            )
            .await?
        }
        IdProvedor::Github => {
            let cli = ClienteGithub::novo(&http, &referencia, &urls);
            cli.criar_pr(
                &origem_limpa,
                destino_limpo,
                &titulo_final,
                descricao,
                false,
            )
            .await?
        }
    };

    Ok(ResultadoPrApagarRemota {
        numero: pr.numero,
        url: pr.url,
        origem: origem_limpa,
        destino: destino_limpo.to_string(),
        provedor: referencia.provedor.as_str().to_string(),
        fechar_origem_ativo: true,
    })
}

// ---------------------------------------------------------------------------
// Stashes (decisão v2)
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ItemStashUi {
    pub indice: usize,
    pub referencia: String,
    pub mensagem: String,
    pub branch: String,
    pub data_iso: String,
    pub arquivos_count: usize,
    pub origem: String,
    pub eh_sync_auto: bool,
    pub arquivos: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ListaStashesUi {
    pub stashes: Vec<ItemStashUi>,
    pub tem_stash_sync_pendente: bool,
}

fn extrair_branch_e_mensagem_stash(raw: &str) -> (String, String) {
    // Formatos comuns do git:
    // "On main: aie-sync-auto" ou "WIP on feature/x: abc1234 msg"
    if let Some((prefixo, resto)) = raw.split_once(": ") {
        let branch = prefixo
            .strip_prefix("On ")
            .or_else(|| prefixo.strip_prefix("WIP on "))
            .unwrap_or("")
            .trim()
            .to_string();
        return (branch, resto.trim().to_string());
    }
    (String::new(), raw.trim().to_string())
}

fn validar_referencia_stash(referencia: &str) -> ResultadoGit<&str> {
    let r = referencia.trim();
    let valida = r
        .strip_prefix("stash@{")
        .and_then(|s| s.strip_suffix('}'))
        .is_some_and(|n| !n.is_empty() && n.chars().all(|c| c.is_ascii_digit()));
    if !valida {
        return Err(ErroGit::argumento(format!(
            "Referência de stash inválida: \"{r}\"."
        )));
    }
    Ok(r)
}

/// Lista os stashes do repositório com origem (`Sync automático` ou `Manual`) e arquivos.
pub async fn listar_stashes_gerenciar(
    git: &ExecutorGit,
    repo: &RepositorioCadastrado,
) -> ResultadoGit<ListaStashesUi> {
    let (raiz, _) = resolver_raiz_e_subpasta(git, repo).await?;
    let formato = format!("%gd{SEP_CAMPO}%gs{SEP_CAMPO}%aI{SEP_REGISTRO}");
    let saida = git
        .executar(&raiz, &["stash", "list", &format!("--format={formato}")])
        .await
        .unwrap_or_default();

    let mut stashes = Vec::new();
    for (idx, reg) in saida.split(SEP_REGISTRO).enumerate() {
        let r = reg.trim_matches(['\r', '\n']);
        if r.is_empty() {
            continue;
        }
        let cols: Vec<&str> = r.split(SEP_CAMPO).collect();
        if cols.len() < 3 {
            continue;
        }
        let referencia = cols[0].trim().to_string();
        let (branch, mensagem) = extrair_branch_e_mensagem_stash(cols[1]);
        let data_iso = cols[2].trim().to_string();
        let eh_sync_auto = mensagem.contains(PREFIXO_STASH_SYNC);
        let origem = if eh_sync_auto {
            "Sync automático".to_string()
        } else {
            "Manual".to_string()
        };

        let arquivos_raw = git
            .executar(
                &raiz,
                &[
                    "stash",
                    "show",
                    "--include-untracked",
                    "--name-only",
                    &referencia,
                ],
            )
            .await
            .or_else(|_| {
                // Fallback sem --include-untracked para stashes só com rastreados
                Ok::<String, ErroGit>(String::new())
            })
            .unwrap_or_default();
        let arquivos: Vec<String> = if arquivos_raw.trim().is_empty() {
            git.executar(&raiz, &["stash", "show", "--name-only", &referencia])
                .await
                .unwrap_or_default()
                .lines()
                .map(|l| l.trim().to_string())
                .filter(|l| !l.is_empty())
                .collect()
        } else {
            arquivos_raw
                .lines()
                .map(|l| l.trim().to_string())
                .filter(|l| !l.is_empty())
                .collect()
        };

        stashes.push(ItemStashUi {
            indice: idx,
            referencia,
            mensagem,
            branch,
            data_iso,
            arquivos_count: arquivos.len(),
            origem,
            eh_sync_auto,
            arquivos,
        });
    }

    let tem_stash_sync_pendente = stashes.iter().any(|s| s.eh_sync_auto);
    Ok(ListaStashesUi {
        stashes,
        tem_stash_sync_pendente,
    })
}

/// Aplica um stash (`git stash apply` ou `git stash pop`).
pub async fn aplicar_stash_gerenciar(
    git: &ExecutorGit,
    repo: &RepositorioCadastrado,
    referencia: &str,
    remover: bool,
) -> ResultadoGit<String> {
    let r = validar_referencia_stash(referencia)?;
    let (raiz, _) = resolver_raiz_e_subpasta(git, repo).await?;
    let sub = if remover { "pop" } else { "apply" };
    git.executar(&raiz, &["stash", sub, r]).await?;
    Ok(if remover {
        format!("Stash {r} aplicado e removido.")
    } else {
        format!("Stash {r} aplicado.")
    })
}

/// Descarta um stash (`git stash drop`).
pub async fn descartar_stash_gerenciar(
    git: &ExecutorGit,
    repo: &RepositorioCadastrado,
    referencia: &str,
) -> ResultadoGit<()> {
    let r = validar_referencia_stash(referencia)?;
    let (raiz, _) = resolver_raiz_e_subpasta(git, repo).await?;
    git.executar(&raiz, &["stash", "drop", r]).await?;
    Ok(())
}

// ---------------------------------------------------------------------------
// Remotos
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RemotoGerenciarUi {
    pub nome: String,
    pub url_fetch: String,
    pub url_push: String,
    pub eh_padrao_sync: bool,
}

pub async fn listar_remotos_gerenciar(
    git: &ExecutorGit,
    repo: &RepositorioCadastrado,
) -> ResultadoGit<Vec<RemotoGerenciarUi>> {
    let (raiz, _) = resolver_raiz_e_subpasta(git, repo).await?;
    let info = git_info_remoto(git, &raiz, false, false).await?;
    let padrao = if repo.remoto.trim().is_empty() {
        "origin"
    } else {
        repo.remoto.trim()
    };
    Ok(info
        .remotos
        .into_iter()
        .map(|r| RemotoGerenciarUi {
            eh_padrao_sync: r.nome == padrao,
            nome: r.nome,
            url_fetch: r.url_fetch,
            url_push: r.url_push,
        })
        .collect())
}

fn validar_nome_remoto(nome: &str) -> ResultadoGit<()> {
    let valido = !nome.is_empty()
        && !nome.starts_with('-')
        && nome
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '_' | '-' | '.'));
    if !valido {
        return Err(ErroGit::argumento(format!(
            "Nome de remoto inválido: \"{nome}\". Use apenas letras, números, ponto, traço ou sublinhado."
        )));
    }
    Ok(())
}

pub async fn adicionar_remoto_gerenciar(
    git: &ExecutorGit,
    repo: &RepositorioCadastrado,
    nome: &str,
    url: &str,
) -> ResultadoGit<()> {
    let nome_limpo = nome.trim();
    validar_nome_remoto(nome_limpo)?;
    let url_limpa = validar_url_remota_sintaxe(url)?;
    let (raiz, _) = resolver_raiz_e_subpasta(git, repo).await?;
    git.executar(&raiz, &["remote", "add", nome_limpo, &url_limpa])
        .await?;
    Ok(())
}

pub async fn editar_remoto_gerenciar(
    git: &ExecutorGit,
    repo: &RepositorioCadastrado,
    nome: &str,
    url: &str,
) -> ResultadoGit<()> {
    let nome_limpo = nome.trim();
    validar_nome_remoto(nome_limpo)?;
    let url_limpa = validar_url_remota_sintaxe(url)?;
    let (raiz, _) = resolver_raiz_e_subpasta(git, repo).await?;
    git.executar(&raiz, &["remote", "set-url", nome_limpo, &url_limpa])
        .await?;
    Ok(())
}

pub async fn remover_remoto_gerenciar(
    git: &ExecutorGit,
    repo: &RepositorioCadastrado,
    nome: &str,
) -> ResultadoGit<()> {
    let nome_limpo = nome.trim();
    validar_nome_remoto(nome_limpo)?;
    let (raiz, _) = resolver_raiz_e_subpasta(git, repo).await?;
    git.executar(&raiz, &["remote", "remove", nome_limpo])
        .await?;
    Ok(())
}

// ---------------------------------------------------------------------------
// .gitignore
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct EstadoGitignoreUi {
    pub existe: bool,
    pub caminho: String,
    pub conteudo: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ResultadoAdicionarGitignore {
    pub adicionado: bool,
    pub ja_existia: bool,
    pub ja_rastreado: bool,
    pub conteudo: String,
}

fn detectar_eol(texto: &str) -> &'static str {
    if texto.contains("\r\n") {
        "\r\n"
    } else {
        "\n"
    }
}

fn normalizar_para_eol(texto: &str, eol: &str) -> String {
    let unix = texto.replace("\r\n", "\n");
    if eol == "\r\n" {
        unix.replace('\n', "\r\n")
    } else {
        unix
    }
}

pub async fn ler_gitignore_gerenciar(
    git: &ExecutorGit,
    repo: &RepositorioCadastrado,
) -> ResultadoGit<EstadoGitignoreUi> {
    let (raiz, _) = resolver_raiz_e_subpasta(git, repo).await?;
    let caminho = raiz.join(".gitignore");
    let existe = caminho.is_file();
    let conteudo = if existe {
        fs::read_to_string(&caminho)
            .map_err(|e| ErroGit::git_falhou(format!("Não foi possível ler o .gitignore: {e}")))?
    } else {
        String::new()
    };
    Ok(EstadoGitignoreUi {
        existe,
        caminho: caminho.to_string_lossy().into_owned(),
        conteudo,
    })
}

pub async fn salvar_gitignore_gerenciar(
    git: &ExecutorGit,
    repo: &RepositorioCadastrado,
    conteudo: &str,
) -> ResultadoGit<()> {
    let (raiz, _) = resolver_raiz_e_subpasta(git, repo).await?;
    let caminho = raiz.join(".gitignore");
    let eol = if caminho.is_file() {
        fs::read_to_string(&caminho)
            .map(|s| detectar_eol(&s))
            .unwrap_or("\n")
    } else {
        "\n"
    };
    let final_texto = normalizar_para_eol(conteudo, eol);
    fs::write(&caminho, final_texto.as_bytes())
        .map_err(|e| ErroGit::git_falhou(format!("Não foi possível salvar o .gitignore: {e}")))?;
    Ok(())
}

pub async fn adicionar_ao_gitignore_gerenciar(
    git: &ExecutorGit,
    repo: &RepositorioCadastrado,
    caminho_relativo: &str,
) -> ResultadoGit<ResultadoAdicionarGitignore> {
    let entrada = caminho_relativo
        .trim()
        .replace('\\', "/")
        .trim_start_matches('/')
        .to_string();
    if entrada.is_empty() {
        return Err(ErroGit::argumento(
            "Informe o caminho relativo do arquivo para adicionar ao .gitignore.",
        ));
    }
    let (raiz, _) = resolver_raiz_e_subpasta(git, repo).await?;
    let ja_rastreado = git
        .executar(&raiz, &["ls-files", "--error-unmatch", "--", &entrada])
        .await
        .is_ok();

    let caminho_gi = raiz.join(".gitignore");
    let atual = if caminho_gi.is_file() {
        fs::read_to_string(&caminho_gi).unwrap_or_default()
    } else {
        String::new()
    };
    let eol = if atual.is_empty() {
        "\n"
    } else {
        detectar_eol(&atual)
    };

    let ja_existia = atual.lines().any(|l| l.trim() == entrada);
    if ja_existia {
        return Ok(ResultadoAdicionarGitignore {
            adicionado: false,
            ja_existia: true,
            ja_rastreado,
            conteudo: atual,
        });
    }

    let mut novo = atual;
    if !novo.is_empty() && !novo.ends_with('\n') {
        novo.push_str(eol);
    }
    novo.push_str(&entrada);
    novo.push_str(eol);

    fs::write(&caminho_gi, novo.as_bytes()).map_err(|e| {
        ErroGit::git_falhou(format!("Não foi possível atualizar o .gitignore: {e}"))
    })?;

    Ok(ResultadoAdicionarGitignore {
        adicionado: true,
        ja_existia: false,
        ja_rastreado,
        conteudo: novo,
    })
}

// ---------------------------------------------------------------------------
// Abrir no GitHub / Bitbucket
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct LinksProvedorUi {
    pub provedor: Option<String>,
    pub nome_provedor: Option<String>,
    pub url_repositorio: Option<String>,
    pub url_branch: Option<String>,
    pub url_commits: Option<String>,
    pub url_prs: Option<String>,
    pub url_arquivo: Option<String>,
    pub url_historico_arquivo: Option<String>,
}

const CONJUNTO_SEGMENTO_URL: &percent_encoding::AsciiSet = &percent_encoding::CONTROLS
    .add(b' ')
    .add(b'"')
    .add(b'#')
    .add(b'%')
    .add(b'<')
    .add(b'>')
    .add(b'?')
    .add(b'`')
    .add(b'{')
    .add(b'}')
    .add(b'[')
    .add(b']')
    .add(b'&')
    .add(b'+');

fn codificar_caminho_url(caminho: &str) -> String {
    caminho
        .replace('\\', "/")
        .trim_start_matches('/')
        .split('/')
        .filter(|s| !s.is_empty())
        .map(|seg| percent_encoding::utf8_percent_encode(seg, CONJUNTO_SEGMENTO_URL).to_string())
        .collect::<Vec<_>>()
        .join("/")
}

/// Gera as URLs do repositório, branch, commits, PRs, arquivo atual e histórico no GitHub/Bitbucket.
pub async fn gerar_links_provedor(
    git: &ExecutorGit,
    repo: &RepositorioCadastrado,
    arquivo_atual: Option<&str>,
) -> ResultadoGit<LinksProvedorUi> {
    let (raiz, _) = resolver_raiz_e_subpasta(git, repo).await?;
    let info = git_info_remoto(git, &raiz, false, false).await?;
    let remoto_nome = if repo.remoto.trim().is_empty() {
        "origin"
    } else {
        repo.remoto.trim()
    };
    let rem = info
        .remotos
        .iter()
        .find(|r| r.nome == remoto_nome)
        .or_else(|| info.remotos.first());
    let Some(referencia) = rem.and_then(|r| analisar_url_remota(&r.url_fetch)) else {
        return Ok(LinksProvedorUi {
            provedor: None,
            nome_provedor: None,
            url_repositorio: None,
            url_branch: None,
            url_commits: None,
            url_prs: None,
            url_arquivo: None,
            url_historico_arquivo: None,
        });
    };

    let branch = git
        .executar(&raiz, &["rev-parse", "--abbrev-ref", "HEAD"])
        .await
        .ok()
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty() && s != "HEAD")
        .unwrap_or_else(|| {
            if repo.branch.trim().is_empty() {
                "main".to_string()
            } else {
                repo.branch.trim().to_string()
            }
        });

    let branch_enc = codificar_caminho_url(&branch);
    let arq_enc = arquivo_atual
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(codificar_caminho_url);

    let (provedor, nome_provedor, base, url_branch, url_commits, url_prs, url_arq, url_hist) =
        match referencia.provedor {
            IdProvedor::Github => {
                let base = format!("https://github.com/{}/{}", referencia.dono, referencia.slug);
                let u_branch = format!("{base}/tree/{branch_enc}");
                let u_commits = format!("{base}/commits/{branch_enc}");
                let u_prs = format!("{base}/pulls");
                let u_arq = arq_enc
                    .as_ref()
                    .map(|a| format!("{base}/blob/{branch_enc}/{a}"));
                let u_hist = arq_enc
                    .as_ref()
                    .map(|a| format!("{base}/commits/{branch_enc}/{a}"));
                (
                    "github", "GitHub", base, u_branch, u_commits, u_prs, u_arq, u_hist,
                )
            }
            IdProvedor::Bitbucket => {
                let base = format!(
                    "https://bitbucket.org/{}/{}",
                    referencia.dono, referencia.slug
                );
                let u_branch = format!("{base}/src/{branch_enc}/");
                let u_commits = format!("{base}/commits/branch/{branch_enc}");
                let u_prs = format!("{base}/pull-requests/");
                let u_arq = arq_enc
                    .as_ref()
                    .map(|a| format!("{base}/src/{branch_enc}/{a}"));
                let u_hist = arq_enc
                    .as_ref()
                    .map(|a| format!("{base}/history-node/{branch_enc}/{a}"));
                (
                    "bitbucket",
                    "Bitbucket",
                    base,
                    u_branch,
                    u_commits,
                    u_prs,
                    u_arq,
                    u_hist,
                )
            }
        };

    Ok(LinksProvedorUi {
        provedor: Some(provedor.to_string()),
        nome_provedor: Some(nome_provedor.to_string()),
        url_repositorio: Some(base),
        url_branch: Some(url_branch),
        url_commits: Some(url_commits),
        url_prs: Some(url_prs),
        url_arquivo: url_arq,
        url_historico_arquivo: url_hist,
    })
}

// ---------------------------------------------------------------------------
// Apagar repositório (remove apenas .git, preserva arquivos, descadastra)
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ResultadoApagarRepositorio {
    pub pasta: String,
    pub enviou_para_lixeira: bool,
    pub descadastrado: bool,
}

/// Nome exato esperado na confirmação de "Apagar repositório".
pub fn nome_confirmacao_repositorio(repo: &RepositorioCadastrado) -> String {
    Path::new(&repo.pasta)
        .file_name()
        .and_then(|n| n.to_str())
        .filter(|s| !s.trim().is_empty())
        .unwrap_or(&repo.nome)
        .to_string()
}

/// Remove a pasta/arquivo `.git` de um repositório (tentando enviar para a Lixeira quando
/// `enviar_para_lixeira` é verdadeiro e disponível), preservando 100% dos arquivos de trabalho,
/// e descadastra o repositório do app.
pub fn apagar_repositorio_git(
    pasta_dados: &Path,
    repositorio_id: &str,
    confirmacao_nome: &str,
    usar_lixeira: bool,
) -> ResultadoGit<ResultadoApagarRepositorio> {
    let repo = obter_repositorio(pasta_dados, repositorio_id)?;
    let nome_pasta = nome_confirmacao_repositorio(&repo);
    let digitado = confirmacao_nome.trim();
    if digitado != nome_pasta && digitado != repo.nome.trim() {
        return Err(ErroGit::argumento(format!(
            "Confirmação incorreta. Digite exatamente \"{nome_pasta}\" para apagar o controle de versão."
        )));
    }

    let pasta_repo = PathBuf::from(&repo.pasta);
    let ponto_git = pasta_repo.join(".git");
    let mut enviou_para_lixeira = false;

    if ponto_git.exists() {
        if usar_lixeira && enviar_para_lixeira_windows(&ponto_git) {
            enviou_para_lixeira = true;
        } else if ponto_git.is_dir() {
            remover_dir_com_somente_leitura(&ponto_git).map_err(|e| {
                ErroGit::git_falhou(format!(
                    "Não foi possível remover a pasta .git em {}: {e}",
                    ponto_git.display()
                ))
            })?;
        } else {
            fs::remove_file(&ponto_git).map_err(|e| {
                ErroGit::git_falhou(format!(
                    "Não foi possível remover .git em {}: {e}",
                    ponto_git.display()
                ))
            })?;
        }
    }

    let descadastrado = remover_repositorio(pasta_dados, repositorio_id)?;

    Ok(ResultadoApagarRepositorio {
        pasta: repo.pasta,
        enviou_para_lixeira,
        descadastrado,
    })
}

/// Limpa atributos readonly (comuns em `.git/objects/pack` no Windows) antes de apagar.
#[allow(clippy::permissions_set_readonly_false)]
fn remover_dir_com_somente_leitura(dir: &Path) -> std::io::Result<()> {
    for entrada in fs::read_dir(dir)? {
        let entrada = entrada?;
        let caminho = entrada.path();
        if let Ok(meta) = fs::symlink_metadata(&caminho) {
            let mut perms = meta.permissions();
            if perms.readonly() {
                perms.set_readonly(false);
                let _ = fs::set_permissions(&caminho, perms);
            }
            if meta.is_dir() {
                remover_dir_com_somente_leitura(&caminho)?;
            } else {
                fs::remove_file(&caminho)?;
            }
        }
    }
    fs::remove_dir(dir)
}

#[cfg(windows)]
fn enviar_para_lixeira_windows(caminho: &Path) -> bool {
    use std::os::windows::process::CommandExt;
    use std::process::Command;

    const CREATE_NO_WINDOW: u32 = 0x0800_0000;
    let abs = fs::canonicalize(caminho).unwrap_or_else(|_| caminho.to_path_buf());
    let texto = abs.to_string_lossy();
    let limpo = texto.strip_prefix(r"\\?\").unwrap_or(&texto);
    let escapado = limpo.replace('\'', "''");
    let script = if caminho.is_dir() {
        format!(
            "Add-Type -AssemblyName Microsoft.VisualBasic; [Microsoft.VisualBasic.FileIO.FileSystem]::DeleteDirectory('{escapado}', 'OnlyErrorDialogs', 'SendToRecycleBin')"
        )
    } else {
        format!(
            "Add-Type -AssemblyName Microsoft.VisualBasic; [Microsoft.VisualBasic.FileIO.FileSystem]::DeleteFile('{escapado}', 'OnlyErrorDialogs', 'SendToRecycleBin')"
        )
    };
    Command::new("powershell")
        .args(["-NoProfile", "-NonInteractive", "-Command", &script])
        .creation_flags(CREATE_NO_WINDOW)
        .status()
        .is_ok_and(|s| s.success())
        && !caminho.exists()
}

#[cfg(not(windows))]
fn enviar_para_lixeira_windows(_caminho: &Path) -> bool {
    false
}
