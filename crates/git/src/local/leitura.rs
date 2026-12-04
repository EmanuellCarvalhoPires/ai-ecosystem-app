//! Operações locais de leitura: `git_diff`, `git_log`, `git_blame`, `git_branches` e utilitários.

use std::collections::{HashMap, HashSet};
use std::path::Path;
use std::time::Duration;

use chrono::{DateTime, Utc};
use serde::Serialize;

use crate::erros::{ErroGit, ResultadoGit};
use crate::executor::{ExecutorGit, OpcoesGit};
use crate::guardas::{validar_intervalo, validar_pathspec, validar_revisao};

pub const MAX_BYTES_DIFF_PADRAO: usize = 40_000;
pub const MAX_BYTES_DIFF_LIMITE: usize = 5_000_000;
pub const LIMITE_LINHAS_BLAME: usize = 2000;

/// Devolve a branch atual, ou `None` em HEAD solto.
pub async fn branch_atual(git: &ExecutorGit, raiz: &Path) -> Option<String> {
    let out = git
        .executar(raiz, &["symbolic-ref", "--short", "-q", "HEAD"])
        .await
        .ok()?;
    let limpo = out.trim();
    if limpo.is_empty() {
        None
    } else {
        Some(limpo.to_string())
    }
}

/// Devolve o hash completo de `HEAD`, se existir.
pub async fn head_hash(git: &ExecutorGit, raiz: &Path) -> Option<String> {
    let out = git
        .executar(raiz, &["rev-parse", "--verify", "-q", "HEAD"])
        .await
        .ok()?;
    let limpo = out.trim();
    if limpo.is_empty() {
        None
    } else {
        Some(limpo.to_string())
    }
}

/// Corta uma string UTF-8 em `max_bytes` sem quebrar caracteres multibyte.
pub fn truncar_utf8(texto: &str, max_bytes: usize) -> (String, bool) {
    if texto.len() <= max_bytes {
        return (texto.to_string(), false);
    }
    let mut fim = max_bytes;
    while fim > 0 && !texto.is_char_boundary(fim) {
        fim -= 1;
    }
    (texto[..fim].to_string(), true)
}

// ---------------------------------------------------------------------------
// git_diff
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AlvoDiff {
    Worktree,
    Staged,
    Refs,
}

impl AlvoDiff {
    pub fn as_str(&self) -> &'static str {
        match self {
            Self::Worktree => "worktree",
            Self::Staged => "staged",
            Self::Refs => "refs",
        }
    }
}

/// Normaliza o parâmetro `alvo` de `git_diff` com os mesmos sinônimos do plugin.
pub fn analisar_alvo_diff(bruto: Option<&str>, tem_refs: bool) -> ResultadoGit<AlvoDiff> {
    let Some(raw) = bruto else {
        return Ok(if tem_refs {
            AlvoDiff::Refs
        } else {
            AlvoDiff::Worktree
        });
    };
    let chave = raw.trim().to_lowercase().replace([' ', '-'], "_");
    match chave.as_str() {
        "worktree" | "unstaged" | "working" | "working_tree" | "workdir" | "work_tree" | "wt"
        | "arvore" | "local" | "nao_staged" | "fora_do_stage" => Ok(AlvoDiff::Worktree),
        "staged" | "stage" | "cached" | "index" | "indice" | "no_stage" => Ok(AlvoDiff::Staged),
        "refs" | "ref" | "commits" | "range" | "intervalo" | "branches" => Ok(AlvoDiff::Refs),
        _ => Err(ErroGit::argumento(format!(
            "alvo inválido: {raw} (use worktree, staged ou refs; também valem unstaged/working, stage/cached/index)."
        ))),
    }
}

#[derive(Debug, Clone, Default)]
pub struct OpcoesDiff {
    pub alvo: Option<AlvoDiff>,
    pub base: Option<String>,
    pub head: Option<String>,
    pub caminhos: Option<Vec<String>>,
    pub stat: bool,
    pub contexto: Option<u32>,
    pub max_bytes: Option<usize>,
}

#[derive(Debug, Clone, Serialize)]
pub struct ArquivoOmitido {
    pub caminho: String,
    pub adicionadas: Option<u64>,
    pub removidas: Option<u64>,
}

#[derive(Debug, Clone)]
pub struct ResultadoDiff {
    pub alvo: AlvoDiff,
    pub base: Option<String>,
    pub head: Option<String>,
    pub diff: String,
    pub truncado: bool,
    pub bytes: usize,
    pub bytes_total: usize,
    pub vazio: bool,
    pub omitidos: Vec<ArquivoOmitido>,
}

fn remover_linhas_index(diff: &str) -> String {
    let mut saida = String::with_capacity(diff.len());
    for linha in diff.split_inclusive('\n') {
        if linha.starts_with("index ") && linha.contains("..") {
            continue;
        }
        saida.push_str(linha);
    }
    saida
}

fn arquivos_no_diff(texto: &str) -> HashSet<String> {
    let mut vistos = HashSet::new();
    for linha in texto.lines() {
        if let Some(resto) = linha.strip_prefix("diff --git a/") {
            if let Some((_, b)) = resto.split_once(" b/") {
                vistos.insert(b.to_string());
            }
        }
    }
    vistos
}

pub async fn git_diff(
    git: &ExecutorGit,
    raiz: &Path,
    opcoes: OpcoesDiff,
) -> ResultadoGit<ResultadoDiff> {
    let alvo = opcoes.alvo.unwrap_or(AlvoDiff::Worktree);
    let mut base_out = None;
    let mut head_out = None;

    let mut args: Vec<String> = vec!["diff".to_string(), "--no-color".to_string()];
    if opcoes.stat {
        args.push("--stat".to_string());
    }
    if let Some(ctx) = opcoes.contexto {
        if ctx > 1000 {
            return Err(ErroGit::argumento(
                "\"contexto\" tem de estar entre 0 e 1000.",
            ));
        }
        args.push(format!("-U{ctx}"));
    }

    let mut numstat_args: Vec<String> = vec!["diff".to_string(), "--numstat".to_string()];

    match alvo {
        AlvoDiff::Worktree => {
            if opcoes.base.is_some() || opcoes.head.is_some() {
                return Err(ErroGit::argumento(
                    "\"base\" e \"head\" só valem com alvo=refs.",
                ));
            }
        }
        AlvoDiff::Staged => {
            if opcoes.base.is_some() || opcoes.head.is_some() {
                return Err(ErroGit::argumento(
                    "\"base\" e \"head\" só valem com alvo=refs.",
                ));
            }
            args.push("--cached".to_string());
            numstat_args.push("--cached".to_string());
        }
        AlvoDiff::Refs => {
            let base = opcoes
                .base
                .as_deref()
                .ok_or_else(|| ErroGit::argumento("\"base\" é obrigatório com alvo=refs."))?;
            let base_ok = validar_revisao(base)?;
            let head_ok = match opcoes.head.as_deref() {
                Some(h) => validar_revisao(h)?,
                None => "HEAD".to_string(),
            };
            args.push(base_ok.clone());
            args.push(head_ok.clone());
            numstat_args.push(base_ok.clone());
            numstat_args.push(head_ok.clone());
            base_out = Some(base_ok);
            head_out = Some(head_ok);
        }
    }

    if let Some(ref caminhos) = opcoes.caminhos {
        if !caminhos.is_empty() {
            validar_pathspec(caminhos)?;
            args.push("--".to_string());
            args.extend(caminhos.iter().cloned());
            numstat_args.push("--".to_string());
            numstat_args.extend(caminhos.iter().cloned());
        }
    }

    let max_bytes = match opcoes.max_bytes {
        Some(0) | None => MAX_BYTES_DIFF_PADRAO,
        Some(n) if n > MAX_BYTES_DIFF_LIMITE => {
            return Err(ErroGit::argumento(format!(
                "\"max_bytes\" não pode passar de {MAX_BYTES_DIFF_LIMITE}."
            )));
        }
        Some(n) => n,
    };

    let bruto = git
        .executar_owned(raiz, &args, OpcoesGit::default())
        .await?
        .stdout;
    let limpo = if opcoes.stat {
        bruto
    } else {
        remover_linhas_index(&bruto)
    };
    let bytes_total = limpo.len();
    let (diff, truncado) = truncar_utf8(&limpo, max_bytes);
    let bytes = diff.len();
    let vazio = diff.trim().is_empty();

    let mut omitidos = Vec::new();
    if truncado && !opcoes.stat {
        let incluidos = arquivos_no_diff(&diff);
        if let Ok(ns) = git
            .executar_owned(raiz, &numstat_args, OpcoesGit::default())
            .await
        {
            for linha in ns.stdout.lines() {
                let partes: Vec<&str> = linha.splitn(3, '\t').collect();
                if partes.len() == 3 {
                    let caminho = partes[2].to_string();
                    if !incluidos.contains(&caminho) {
                        omitidos.push(ArquivoOmitido {
                            caminho,
                            adicionadas: partes[0].parse().ok(),
                            removidas: partes[1].parse().ok(),
                        });
                    }
                }
            }
        }
    }

    Ok(ResultadoDiff {
        alvo,
        base: base_out,
        head: head_out,
        diff,
        truncado,
        bytes,
        bytes_total,
        vazio,
        omitidos,
    })
}

// ---------------------------------------------------------------------------
// git_log
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, Default)]
pub struct OpcoesLog {
    pub ref_alvo: Option<String>,
    pub limite: Option<usize>,
    pub desde: Option<String>,
    pub ate: Option<String>,
    pub autor: Option<String>,
    pub caminho: Option<String>,
    pub intervalo: Option<String>,
    pub hash: Option<String>,
}

#[derive(Debug, Clone)]
pub struct InfoCommit {
    pub hash: String,
    pub hash_curto: String,
    pub autor: String,
    pub email: String,
    pub data: String,
    pub assunto: String,
    pub pais: Vec<String>,
    pub corpo: Option<String>,
}

#[derive(Debug, Clone)]
pub struct ResultadoLog {
    pub commits: Vec<InfoCommit>,
    pub limite: usize,
    pub pode_haver_mais: bool,
    pub estatistica: Option<String>,
}

const US: char = '\x1f';
const RS: char = '\x1e';

pub async fn git_log(
    git: &ExecutorGit,
    raiz: &Path,
    opcoes: OpcoesLog,
) -> ResultadoGit<ResultadoLog> {
    if opcoes.ref_alvo.is_some() && opcoes.intervalo.is_some() {
        return Err(ErroGit::argumento(
            "Não use \"ref\" junto com \"intervalo\".",
        ));
    }

    if let Some(ref hash_raw) = opcoes.hash {
        let hash = validar_revisao(hash_raw)?;
        let fmt = "--format=%H%x1f%h%x1f%an%x1f%ae%x1f%aI%x1f%s%x1f%P%x1f%b%x1e";
        let saida = git
            .executar(raiz, &["show", "--no-patch", fmt, &hash])
            .await?;
        let commits = analisar_commits_log(&saida);
        let stat = git
            .executar(raiz, &["show", "--stat", "--format=", &hash])
            .await
            .map(|s| s.trim().to_string())
            .unwrap_or_default();
        return Ok(ResultadoLog {
            commits,
            limite: 1,
            pode_haver_mais: false,
            estatistica: Some(stat),
        });
    }

    let limite = opcoes.limite.unwrap_or(10);
    if !(1..=200).contains(&limite) {
        return Err(ErroGit::argumento("\"limite\" tem de estar entre 1 e 200."));
    }

    let mut args = vec![
        "log".to_string(),
        format!("-n{}", limite + 1),
        "--format=%H%x1f%h%x1f%an%x1f%ae%x1f%aI%x1f%s%x1f%P%x1e".to_string(),
    ];

    if let Some(ref desde) = opcoes.desde {
        args.push(format!("--since={desde}"));
    }
    if let Some(ref ate) = opcoes.ate {
        args.push(format!("--until={ate}"));
    }
    if let Some(ref autor) = opcoes.autor {
        args.push(format!("--author={autor}"));
    }
    if let Some(ref intervalo) = opcoes.intervalo {
        args.push(validar_intervalo(intervalo)?);
    } else if let Some(ref r) = opcoes.ref_alvo {
        args.push(validar_revisao(r)?);
    }
    if let Some(ref caminho) = opcoes.caminho {
        validar_pathspec(std::slice::from_ref(caminho))?;
        args.push("--".to_string());
        args.push(caminho.clone());
    }

    let saida = match git.executar_owned(raiz, &args, OpcoesGit::default()).await {
        Ok(s) => s.stdout,
        Err(ErroGit::GitFalhou { ref mensagem, .. })
            if mensagem.contains("does not have any commits yet") =>
        {
            String::new()
        }
        Err(e) => return Err(e),
    };

    let mut commits = analisar_commits_log(&saida);
    let pode_haver_mais = commits.len() > limite;
    commits.truncate(limite);

    Ok(ResultadoLog {
        commits,
        limite,
        pode_haver_mais,
        estatistica: None,
    })
}

fn analisar_commits_log(saida: &str) -> Vec<InfoCommit> {
    let mut commits = Vec::new();
    for bloco in saida.split(RS) {
        let bloco = bloco.trim_start();
        if bloco.is_empty() {
            continue;
        }
        let partes: Vec<&str> = bloco.split(US).collect();
        if partes.len() < 7 {
            continue;
        }
        let hash = partes[0].trim().to_string();
        let hash_curto = partes[1].trim().to_string();
        let autor = partes[2].to_string();
        let email = partes[3].to_string();
        let data = partes[4].to_string();
        let assunto = partes[5].to_string();
        let pais = partes[6].split_whitespace().map(str::to_string).collect();
        let corpo = if partes.len() >= 8 {
            let c = partes[7..].join(&US.to_string()).trim().to_string();
            if c.is_empty() {
                None
            } else {
                Some(c)
            }
        } else {
            None
        };
        commits.push(InfoCommit {
            hash,
            hash_curto,
            autor,
            email,
            data,
            assunto,
            pais,
            corpo,
        });
    }
    commits
}

// ---------------------------------------------------------------------------
// git_blame
// ---------------------------------------------------------------------------

#[derive(Debug, Clone)]
pub struct OpcoesBlame {
    pub caminho: String,
    pub linha_inicio: Option<usize>,
    pub linha_fim: Option<usize>,
    pub ref_alvo: Option<String>,
}

#[derive(Debug, Clone)]
pub struct LinhaBlame {
    pub linha: usize,
    pub hash: String,
    pub autor: String,
    pub email: String,
    pub data: String,
    pub resumo: String,
    pub conteudo: String,
}

#[derive(Debug, Clone)]
pub struct ResultadoBlame {
    pub caminho: String,
    pub linhas: Vec<LinhaBlame>,
    pub truncado: bool,
}

pub async fn git_blame(
    git: &ExecutorGit,
    raiz: &Path,
    opcoes: OpcoesBlame,
) -> ResultadoGit<ResultadoBlame> {
    validar_pathspec(std::slice::from_ref(&opcoes.caminho))?;
    if let (Some(ini), Some(fim)) = (opcoes.linha_inicio, opcoes.linha_fim) {
        if ini == 0 || fim == 0 || fim < ini {
            return Err(ErroGit::argumento(
                "Intervalo de linhas inválido (linha_inicio >= 1 e linha_fim >= linha_inicio).",
            ));
        }
    }

    let mut args = vec!["blame".to_string(), "--porcelain".to_string()];
    if let Some(ini) = opcoes.linha_inicio {
        let fim = opcoes.linha_fim.unwrap_or(ini + LIMITE_LINHAS_BLAME - 1);
        args.push(format!("-L{ini},{fim}"));
    } else if let Some(fim) = opcoes.linha_fim {
        args.push(format!("-L1,{fim}"));
    }
    if let Some(ref r) = opcoes.ref_alvo {
        args.push(validar_revisao(r)?);
    }
    args.push("--".to_string());
    args.push(opcoes.caminho.clone());

    let saida = git
        .executar_owned(raiz, &args, OpcoesGit::default())
        .await?
        .stdout;

    let (linhas, truncado) = analisar_blame_porcelain(&saida, LIMITE_LINHAS_BLAME);
    Ok(ResultadoBlame {
        caminho: opcoes.caminho,
        linhas,
        truncado,
    })
}

fn analisar_blame_porcelain(saida: &str, limite: usize) -> (Vec<LinhaBlame>, bool) {
    #[derive(Default, Clone)]
    struct MetaCommit {
        autor: String,
        email: String,
        data: String,
        resumo: String,
    }

    let mut metas: HashMap<String, MetaCommit> = HashMap::new();
    let mut linhas = Vec::new();
    let mut truncado = false;

    let mut hash_atual = String::new();
    let mut linha_atual: usize = 0;

    for raw in saida.lines() {
        if let Some(conteudo) = raw.strip_prefix('\t') {
            if linhas.len() >= limite {
                truncado = true;
                break;
            }
            let meta = metas.get(&hash_atual).cloned().unwrap_or_default();
            linhas.push(LinhaBlame {
                linha: linha_atual,
                hash: hash_atual.clone(),
                autor: meta.autor,
                email: meta.email,
                data: meta.data,
                resumo: meta.resumo,
                conteudo: conteudo.to_string(),
            });
            continue;
        }

        if let Some(autor) = raw.strip_prefix("author ") {
            metas.entry(hash_atual.clone()).or_default().autor = autor.to_string();
        } else if let Some(mail) = raw.strip_prefix("author-mail ") {
            metas.entry(hash_atual.clone()).or_default().email =
                mail.trim_matches(['<', '>']).to_string();
        } else if let Some(ts) = raw.strip_prefix("author-time ") {
            if let Ok(seg) = ts.trim().parse::<i64>() {
                let iso = DateTime::<Utc>::from_timestamp(seg, 0)
                    .map(|d| d.to_rfc3339())
                    .unwrap_or_default();
                metas.entry(hash_atual.clone()).or_default().data = iso;
            }
        } else if let Some(resumo) = raw.strip_prefix("summary ") {
            metas.entry(hash_atual.clone()).or_default().resumo = resumo.to_string();
        } else {
            let partes: Vec<&str> = raw.split_whitespace().collect();
            if partes.len() >= 3
                && partes[0].len() == 40
                && partes[0].chars().all(|c| c.is_ascii_hexdigit())
            {
                hash_atual = partes[0].to_string();
                linha_atual = partes[2].parse().unwrap_or(0);
            }
        }
    }

    (linhas, truncado)
}

// ---------------------------------------------------------------------------
// git_branches + ls-remote
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, Serialize)]
pub struct InfoBranch {
    pub nome: String,
    pub atual: bool,
    pub hash: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub upstream: Option<String>,
    pub ahead: u32,
    pub behind: u32,
    pub upstream_sumiu: bool,
    pub data: String,
    pub assunto: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub sumiu_do_remoto: Option<bool>,
}

#[derive(Debug, Clone)]
pub struct RefRemotaViva {
    pub nome: String,
    pub hash: String,
}

#[derive(Debug, Clone)]
pub struct RemotoVivo {
    pub remoto: String,
    pub ok: bool,
    pub erro: Option<String>,
    pub branches: Vec<RefRemotaViva>,
}

#[derive(Debug, Clone)]
pub struct ResultadoBranches {
    pub atual: Option<String>,
    pub locais: Vec<InfoBranch>,
    pub remotas: Option<Vec<InfoBranch>>,
    pub remoto_vivo: Option<RemotoVivo>,
}

/// Analisa saída de `git ls-remote --heads <remoto>`.
pub fn analisar_ls_remote(saida: &str) -> Vec<RefRemotaViva> {
    let mut res = Vec::new();
    for linha in saida.lines() {
        let mut partes = linha.split_whitespace();
        let Some(hash) = partes.next() else { continue };
        let Some(refname) = partes.next() else {
            continue;
        };
        if let Some(nome) = refname.strip_prefix("refs/heads/") {
            res.push(RefRemotaViva {
                nome: nome.to_string(),
                hash: hash.to_string(),
            });
        }
    }
    res
}

fn analisar_track(track: &str) -> (u32, u32, bool) {
    let limpo = track.trim().trim_matches(['[', ']']);
    if limpo.is_empty() {
        return (0, 0, false);
    }
    if limpo == "gone" {
        return (0, 0, true);
    }
    let mut ahead = 0;
    let mut behind = 0;
    for parte in limpo.split(',') {
        let p = parte.trim();
        if let Some(v) = p.strip_prefix("ahead ") {
            ahead = v.trim().parse().unwrap_or(0);
        } else if let Some(v) = p.strip_prefix("behind ") {
            behind = v.trim().parse().unwrap_or(0);
        }
    }
    (ahead, behind, false)
}

pub async fn git_branches(
    git: &ExecutorGit,
    raiz: &Path,
    incluir_remotas: bool,
    mescladas_em: Option<&str>,
) -> ResultadoGit<ResultadoBranches> {
    let fmt = "%(HEAD)%1f%(refname:short)%1f%(objectname)%1f%(upstream:short)%1f%(upstream:track)%1f%(committerdate:iso-strict)%1f%(subject)";
    let mut args = vec![
        "for-each-ref".to_string(),
        format!("--format={fmt}"),
        "--sort=-committerdate".to_string(),
    ];
    if let Some(ref_m) = mescladas_em {
        let ok_ref = validar_revisao(ref_m)?;
        args.push(format!("--merged={ok_ref}"));
    }
    args.push("refs/heads".to_string());
    if incluir_remotas {
        args.push("refs/remotes".to_string());
    }

    let saida = git
        .executar_owned(raiz, &args, OpcoesGit::default())
        .await?
        .stdout;

    let mut atual = None;
    let mut locais = Vec::new();
    let mut remotas = Vec::new();

    for linha in saida.lines() {
        if linha.trim().is_empty() {
            continue;
        }
        let partes: Vec<&str> = linha.split(US).collect();
        if partes.len() < 7 {
            continue;
        }
        let eh_head = partes[0].trim() == "*";
        let nome = partes[1].to_string();
        if nome.ends_with("/HEAD") {
            continue;
        }
        let hash = partes[2].to_string();
        let upstream = if partes[3].is_empty() {
            None
        } else {
            Some(partes[3].to_string())
        };
        let (ahead, behind, upstream_sumiu) = analisar_track(partes[4]);
        let data = partes[5].to_string();
        let assunto = partes[6].to_string();

        if eh_head {
            atual = Some(nome.clone());
        }

        let info = InfoBranch {
            nome: nome.clone(),
            atual: eh_head,
            hash,
            upstream,
            ahead,
            behind,
            upstream_sumiu,
            data,
            assunto,
            sumiu_do_remoto: None,
        };

        if incluir_remotas
            && !eh_head
            && nome.contains('/')
            && !existe_head_local(git, raiz, &nome).await
        {
            remotas.push(info);
        } else {
            locais.push(info);
        }
    }

    // Reclassifica corretamente quando a branch local tem "/" no nome (ex.: feature/abc)
    if incluir_remotas {
        let saida_locais = git
            .executar(
                raiz,
                &["for-each-ref", "--format=%(refname:short)", "refs/heads"],
            )
            .await
            .unwrap_or_default();
        let conjunto_locais: HashSet<String> = saida_locais
            .lines()
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(str::to_string)
            .collect();
        let mut todas = Vec::new();
        todas.append(&mut locais);
        todas.append(&mut remotas);
        for item in todas {
            if conjunto_locais.contains(&item.nome) {
                locais.push(item);
            } else {
                remotas.push(item);
            }
        }
    }

    let mut remoto_vivo = None;
    if incluir_remotas {
        let remotos_cfg = git.executar(raiz, &["remote"]).await.unwrap_or_default();
        let lista_remotos: Vec<&str> = remotos_cfg
            .lines()
            .map(str::trim)
            .filter(|l| !l.is_empty())
            .collect();
        if let Some(&remoto_nome) = lista_remotos
            .iter()
            .find(|&&r| r == "origin")
            .or_else(|| lista_remotos.first())
        {
            let opcoes = OpcoesGit {
                tempo_limite: Some(Duration::from_secs(30)),
                ..Default::default()
            };
            match git
                .executar_com_opcoes(raiz, &["ls-remote", "--heads", remoto_nome], opcoes)
                .await
            {
                Ok(out) => {
                    let vivas = analisar_ls_remote(&out.stdout);
                    let conjunto_vivas: HashSet<&str> =
                        vivas.iter().map(|b| b.nome.as_str()).collect();
                    let prefixo = format!("{remoto_nome}/");
                    for r in &mut remotas {
                        if let Some(curto) = r.nome.strip_prefix(&prefixo) {
                            if !conjunto_vivas.contains(curto) {
                                r.sumiu_do_remoto = Some(true);
                            }
                        }
                    }
                    remoto_vivo = Some(RemotoVivo {
                        remoto: remoto_nome.to_string(),
                        ok: true,
                        erro: None,
                        branches: vivas,
                    });
                }
                Err(erro) => {
                    remoto_vivo = Some(RemotoVivo {
                        remoto: remoto_nome.to_string(),
                        ok: false,
                        erro: Some(erro.to_string()),
                        branches: Vec::new(),
                    });
                }
            }
        }
    }

    Ok(ResultadoBranches {
        atual,
        locais,
        remotas: if incluir_remotas { Some(remotas) } else { None },
        remoto_vivo,
    })
}

async fn existe_head_local(_git: &ExecutorGit, _raiz: &Path, _nome: &str) -> bool {
    false
}
