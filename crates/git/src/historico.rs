//! Histórico de desenvolvimento no cofre (as 4 tools de histórico de AIE-228):
//! `git_registrar_evento`, `git_changelog`, `git_graph` e `git_sync`.
//! Usa `ai_ecosystem_templates` quando o molde correspondente existe no cofre e grava o estado
//! de checkpoints de forma atômica em `pasta_dados`.

use std::collections::{BTreeMap, HashMap, HashSet};
use std::fs;
use std::path::Path;
use std::sync::{Arc, OnceLock};

use ai_ecosystem_core::pastas::gravar_atomico;
use ai_ecosystem_core::segredos::CofreSegredos;
use chrono::{DateTime, Local, Utc};
use regex::Regex;
use serde::{Deserialize, Serialize};
use serde_json::json;

use crate::erros::{ErroGit, ResultadoGit};
use crate::executor::ExecutorGit;
use crate::guardas::validar_revisao;
use crate::repositorios::{ler_remoto, IdProvedor, InfoProjeto};

pub const LIMITE_COMMITS_CHANGELOG: usize = 500;
pub const LIMITE_GRAFO_PADRAO: usize = 60;
pub const ARQUIVO_CHECKPOINTS: &str = "git-checkpoints.json";
const LINGUAGEM_GRAFO: &str = "ai-git-graph";
const MARCA_BASELINE: &str = "-";

pub const TIPOS_EVENTO: &[&str] = &["commit", "push", "branch", "pr", "deploy"];

#[derive(Debug, Clone)]
pub struct EventoDev {
    pub tipo: String,
    pub projeto: String,
    pub id: String,
    pub titulo: String,
    pub data: DateTime<Utc>,
    pub branch: Option<String>,
    pub hash: Option<String>,
    pub url: Option<String>,
    pub autor: Option<String>,
    pub detalhes: Option<String>,
    pub estado: Option<String>,
    pub ambiente: Option<String>,
}

pub fn id_commit(hash: &str) -> String {
    format!("commit-{hash}")
}

pub fn id_branch(nome: &str, hash: &str) -> String {
    let curto: String = hash.chars().take(7).collect();
    format!("branch-{nome}-{curto}")
}

pub fn id_push(chave: &str, hash: &str) -> String {
    let curto: String = hash.chars().take(7).collect();
    format!("push-{chave}-{curto}")
}

pub fn id_pr(provedor: IdProvedor, repo: &str, numero: u64) -> String {
    format!("pr-{}-{repo}-{numero}", provedor.as_str())
}

pub fn sanitizar_nome_arquivo(nome: &str) -> String {
    nome.chars()
        .filter(|c| !matches!(c, '\\' | '/' | '*' | '?' | ':' | '"' | '<' | '>' | '|'))
        .collect::<String>()
        .trim()
        .to_string()
}

fn slug_evento(s: &str) -> String {
    let trocado = s.replace(['\\', '/'], "-");
    let limpo = sanitizar_nome_arquivo(&trocado);
    let colapsado = limpo.split_whitespace().collect::<Vec<_>>().join(" ");
    colapsado
        .chars()
        .take(70)
        .collect::<String>()
        .trim()
        .to_string()
}

fn yaml_str(s: &str) -> String {
    format!("\"{}\"", s.replace('\\', "\\\\").replace('"', "\\\""))
}

fn rotulo_tipo(tipo: &str) -> &'static str {
    match tipo {
        "commit" => "Commit",
        "push" => "Push",
        "branch" => "Branch",
        "pr" => "PR",
        _ => "Deploy",
    }
}

/// Caminho relativo ao cofre da nota de um evento.
pub fn caminho_nota_evento(pasta_eventos: &str, ev: &EventoDev) -> String {
    let curto: String = ev.hash.as_deref().unwrap_or("").chars().take(7).collect();
    let nome = match ev.tipo.as_str() {
        "commit" => format!("Commit {curto} - {}", slug_evento(&ev.titulo)),
        "push" => format!(
            "Push {} - {curto}",
            slug_evento(ev.branch.as_deref().unwrap_or(""))
        ),
        "branch" => format!(
            "Branch {}",
            slug_evento(ev.branch.as_deref().unwrap_or(&ev.titulo))
        ),
        "pr" => {
            let sufixo = ev.id.rsplit('-').next().unwrap_or(&ev.id);
            format!("PR {} - {}", slug_evento(sufixo), slug_evento(&ev.titulo))
        }
        _ => {
            let sufixo = ev.id.rsplit('-').next().unwrap_or(&ev.id);
            format!(
                "Deploy {} - {}",
                slug_evento(ev.ambiente.as_deref().unwrap_or("")),
                slug_evento(sufixo)
            )
        }
    };
    let limpo = nome.trim_end_matches(" -").trim();
    if pasta_eventos.is_empty() {
        format!("{limpo}.md")
    } else {
        format!("{pasta_eventos}/{limpo}.md")
    }
}

pub fn renderizar_nota_evento(ev: &EventoDev, nota_indice: &str) -> String {
    let mut fm = vec![
        "---".to_string(),
        "tags:".to_string(),
        format!("  - dev/{}", ev.tipo),
        format!("up: \"[[{nota_indice}]]\""),
        format!("projeto: \"[[{}]]\"", ev.projeto),
        format!("evento: {}", ev.tipo),
        format!("evento_id: {}", yaml_str(&ev.id)),
        format!("data: {}", ev.data.to_rfc3339()),
    ];
    if let Some(ref b) = ev.branch {
        fm.push(format!("branch: {}", yaml_str(b)));
    }
    if let Some(ref h) = ev.hash {
        fm.push(format!("hash: {h}"));
    }
    if let Some(ref e) = ev.estado {
        fm.push(format!("estado: {}", yaml_str(e)));
    }
    if let Some(ref a) = ev.ambiente {
        fm.push(format!("ambiente: {}", yaml_str(a)));
    }
    fm.push("---".to_string());

    let mut linhas_tabela: Vec<(&str, String)> = vec![("Projeto", format!("[[{}]]", ev.projeto))];
    if let Some(ref b) = ev.branch {
        linhas_tabela.push(("Branch", format!("`{b}`")));
    }
    if let Some(ref h) = ev.hash {
        let curto: String = h.chars().take(7).collect();
        linhas_tabela.push(("Commit", format!("`{curto}`")));
    }
    if let Some(ref a) = ev.autor {
        linhas_tabela.push(("Autor", a.clone()));
    }
    if let Some(ref e) = ev.estado {
        linhas_tabela.push(("Estado", e.clone()));
    }
    if let Some(ref a) = ev.ambiente {
        linhas_tabela.push(("Ambiente", a.clone()));
    }
    linhas_tabela.push((
        "Data",
        ev.data
            .with_timezone(&Local)
            .format("%d/%m/%Y %H:%M:%S")
            .to_string(),
    ));
    if let Some(ref u) = ev.url {
        linhas_tabela.push(("Link", u.clone()));
    }

    let mut corpo = vec![
        format!("# {} - {}", rotulo_tipo(&ev.tipo), ev.titulo),
        String::new(),
        "| Campo | Valor |".to_string(),
        "| :-- | :-- |".to_string(),
    ];
    for (k, v) in linhas_tabela {
        corpo.push(format!("| {k} | {} |", v.replace('|', "\\|")));
    }
    corpo.push(String::new());
    if let Some(ref d) = ev.detalhes {
        let trimmed = d.trim();
        if !trimmed.is_empty() {
            corpo.push(trimmed.to_string());
            corpo.push(String::new());
        }
    }
    corpo.push("## Grafo do repositório".to_string());
    corpo.push(String::new());
    corpo.push(format!("```{LINGUAGEM_GRAFO}"));
    corpo.push(format!("projeto: {}", ev.projeto));
    if let Some(ref b) = ev.branch {
        corpo.push(format!("branch: {b}"));
    }
    if let Some(ref h) = ev.hash {
        corpo.push(format!("hash: {h}"));
    }
    corpo.push("```".to_string());
    corpo.push(String::new());

    format!("{}\n{}", fm.join("\n"), corpo.join("\n"))
}

fn extrair_evento_id(conteudo: &str) -> Option<String> {
    let resto = conteudo
        .strip_prefix("---\r\n")
        .or_else(|| conteudo.strip_prefix("---\n"))?;
    let fim = resto.find("\n---").or_else(|| resto.find("\r\n---"))?;
    let fm = &resto[..fim];
    for linha in fm.lines() {
        if let Some(v) = linha.trim().strip_prefix("evento_id:") {
            let limpo = v.trim().trim_matches(['"', '\'']);
            if !limpo.is_empty() {
                return Some(limpo.to_string());
            }
        }
    }
    None
}

// ---------------------------------------------------------------------------
// Checkpoints (persistência atômica)
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct EstadoProjetoSync {
    pub cursor_ms: i64,
    pub tips: BTreeMap<String, String>,
    pub branches: Vec<String>,
    pub pr_states: BTreeMap<String, String>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct CheckpointsGit {
    pub projetos: BTreeMap<String, EstadoProjetoSync>,
    pub eventos: BTreeMap<String, String>,
}

impl CheckpointsGit {
    pub fn carregar(pasta_dados: &Path) -> Self {
        let caminho = pasta_dados.join(ARQUIVO_CHECKPOINTS);
        fs::read_to_string(&caminho)
            .ok()
            .and_then(|s| serde_json::from_str(&s).ok())
            .unwrap_or_default()
    }

    pub fn salvar(&self, pasta_dados: &Path) -> ResultadoGit<()> {
        let caminho = pasta_dados.join(ARQUIVO_CHECKPOINTS);
        let bytes = serde_json::to_vec_pretty(self)
            .map_err(|e| ErroGit::git_falhou(format!("Falha ao serializar checkpoints: {e}")))?;
        gravar_atomico(&caminho, &bytes)
            .map_err(|e| ErroGit::git_falhou(format!("Falha ao gravar checkpoints: {e}")))
    }
}

fn pasta_eventos_projeto(projeto: &InfoProjeto) -> String {
    if projeto.pasta.is_empty() {
        "Eventos".to_string()
    } else {
        format!("{}/Eventos", projeto.pasta)
    }
}

fn pasta_changelogs_projeto(projeto: &InfoProjeto) -> String {
    if projeto.pasta.is_empty() {
        "Changelogs".to_string()
    } else {
        format!("{}/Changelogs", projeto.pasta)
    }
}

fn garantir_indice_pasta(
    pasta_cofre: &Path,
    pasta_rel: &str,
    nome_indice: &str,
    projeto: &str,
    descricao: &str,
) -> ResultadoGit<bool> {
    let dir_abs = pasta_cofre.join(pasta_rel);
    fs::create_dir_all(&dir_abs).map_err(|e| {
        ErroGit::git_falhou(format!("Não foi possível criar pasta {pasta_rel}: {e}"))
    })?;
    let arq = dir_abs.join(format!("{nome_indice}.md"));
    if arq.exists() {
        return Ok(false);
    }
    let conteudo = format!(
        "---\ntags:\n  - moc\nup: \"[[{projeto}]]\"\n---\n# {nome_indice}\n\n{descricao}\n\n```dataview\nTABLE WITHOUT ID file.link AS \"Nota\", file.ctime AS \"Criada em\"\nFROM [[]]\nWHERE contains(flat(list(up)), this.file.link)\nSORT file.ctime DESC\n```\n"
    );
    gravar_atomico(&arq, conteudo.as_bytes()).map_err(|e| {
        ErroGit::git_falhou(format!("Não foi possível gravar índice {nome_indice}: {e}"))
    })?;
    Ok(true)
}

/// Grava um evento de desenvolvimento no cofre de forma idempotente (por `evento_id`).
pub fn registrar_evento(
    pasta_cofre: &Path,
    pasta_dados: &Path,
    projeto: &InfoProjeto,
    ev: &EventoDev,
) -> ResultadoGit<(String, bool)> {
    let mut cp = CheckpointsGit::carregar(pasta_dados);
    if let Some(existente) = cp.eventos.get(&ev.id) {
        if existente != MARCA_BASELINE && pasta_cofre.join(existente).exists() {
            return Ok((existente.clone(), false));
        }
    }

    let pasta_ev = pasta_eventos_projeto(projeto);
    let dir_ev = pasta_cofre.join(&pasta_ev);
    if dir_ev.is_dir() {
        if let Ok(entradas) = fs::read_dir(&dir_ev) {
            for ent in entradas.flatten() {
                let p = ent.path();
                if p.extension().and_then(|e| e.to_str()) != Some("md") {
                    continue;
                }
                if let Ok(txt) = fs::read_to_string(&p) {
                    if extrair_evento_id(&txt).as_deref() == Some(ev.id.as_str()) {
                        let rel = p
                            .strip_prefix(pasta_cofre)
                            .unwrap_or(&p)
                            .to_string_lossy()
                            .replace('\\', "/");
                        cp.eventos.insert(ev.id.clone(), rel.clone());
                        let _ = cp.salvar(pasta_dados);
                        return Ok((rel, false));
                    }
                }
            }
        }
    }

    let nome_indice = format!("{} - Eventos", projeto.nome);
    garantir_indice_pasta(
        pasta_cofre,
        &pasta_ev,
        &nome_indice,
        &projeto.nome,
        "Eventos de desenvolvimento registrados pelo módulo Git.",
    )?;

    let rel = caminho_nota_evento(&pasta_ev, ev);
    let abs = pasta_cofre.join(&rel);
    if abs.exists() {
        cp.eventos.insert(ev.id.clone(), rel.clone());
        let _ = cp.salvar(pasta_dados);
        return Ok((rel, false));
    }

    let conteudo = renderizar_nota_evento(ev, &nome_indice);
    gravar_atomico(&abs, conteudo.as_bytes())
        .map_err(|e| ErroGit::git_falhou(format!("Falha ao gravar nota de evento {rel}: {e}")))?;

    cp.eventos.insert(ev.id.clone(), rel.clone());
    let _ = cp.salvar(pasta_dados);
    Ok((rel, true))
}

// ---------------------------------------------------------------------------
// git_changelog (com integração a `crates/templates` quando `changelog_release` existir)
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, Serialize)]
pub struct CommitChangelog {
    pub hash: String,
    pub titulo: String,
    pub autor: String,
}

#[derive(Debug, Clone, Serialize)]
pub struct ItemChangelog {
    pub tipo: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub numero: Option<u64>,
    pub titulo: String,
    pub hash: String,
    pub autor: String,
    pub commits: Vec<CommitChangelog>,
}

#[derive(Debug, Clone)]
pub struct ResultadoChangelog {
    pub caminho: String,
    pub criada: bool,
    pub atualizada: bool,
    pub indice_criado: bool,
    pub versao: String,
    pub desde: Option<String>,
    pub ate: String,
    pub commits: usize,
    pub prs: usize,
    pub truncado: bool,
    pub itens: Vec<ItemChangelog>,
}

struct CommitBruto {
    hash: String,
    pais: Vec<String>,
    autor: String,
    assunto: String,
    corpo: String,
}

struct MatchPr {
    numero: u64,
    titulo: String,
    merge: bool,
}

fn regex_bb_merge() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    RE.get_or_init(|| {
        Regex::new(r"^Merged in (\S+) \(pull request #(\d+)\)").expect("regex bb merge")
    })
}

fn regex_gh_merge() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    RE.get_or_init(|| Regex::new(r"^Merge pull request #(\d+) from (\S+)").expect("regex gh merge"))
}

fn regex_squash_pr() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    RE.get_or_init(|| {
        Regex::new(r"^(.*?)\s*\((?:pull request )?#(\d+)\)\s*$").expect("regex squash pr")
    })
}

fn primeira_linha_util(corpo: &str) -> Option<String> {
    for linha in corpo.lines() {
        let l = linha.trim();
        if l.is_empty() {
            continue;
        }
        let lower = l.to_lowercase();
        if lower.starts_with("approved-by:")
            || lower.starts_with("reviewed-by:")
            || lower.starts_with("co-authored-by:")
            || lower.starts_with("signed-off-by:")
            || lower.starts_with("merged-by:")
            || lower.starts_with("acked-by:")
        {
            continue;
        }
        return Some(l.to_string());
    }
    None
}

fn identificar_pr(c: &CommitBruto) -> Option<MatchPr> {
    let eh_merge = c.pais.len() >= 2;
    if let Some(cap) = regex_bb_merge().captures(&c.assunto) {
        let numero = cap.get(2)?.as_str().parse().ok()?;
        let titulo = primeira_linha_util(&c.corpo).unwrap_or_else(|| {
            cap.get(1)
                .map_or(c.assunto.as_str(), |m| m.as_str())
                .to_string()
        });
        return Some(MatchPr {
            numero,
            titulo,
            merge: eh_merge,
        });
    }
    if let Some(cap) = regex_gh_merge().captures(&c.assunto) {
        let numero = cap.get(1)?.as_str().parse().ok()?;
        let titulo = primeira_linha_util(&c.corpo).unwrap_or_else(|| {
            cap.get(2)
                .map_or(c.assunto.as_str(), |m| m.as_str())
                .to_string()
        });
        return Some(MatchPr {
            numero,
            titulo,
            merge: eh_merge,
        });
    }
    if let Some(cap) = regex_squash_pr().captures(&c.assunto) {
        let numero = cap.get(2)?.as_str().parse().ok()?;
        let raw_t = cap.get(1).map_or("", |m| m.as_str()).trim();
        let titulo = if raw_t.is_empty() {
            c.assunto.clone()
        } else {
            raw_t.to_string()
        };
        return Some(MatchPr {
            numero,
            titulo,
            merge: false,
        });
    }
    None
}

async fn tentar_git(git: &ExecutorGit, cwd: &Path, args: &[&str]) -> Option<String> {
    git.executar(cwd, args)
        .await
        .ok()
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
}

#[allow(clippy::too_many_arguments)]
pub async fn gerar_changelog(
    git: &ExecutorGit,
    pasta_cofre: &Path,
    cofre_segredos: Option<Arc<dyn CofreSegredos>>,
    projeto: &InfoProjeto,
    cwd: &Path,
    desde_opt: Option<&str>,
    ate_opt: Option<&str>,
    versao_opt: Option<&str>,
) -> ResultadoGit<ResultadoChangelog> {
    let ate_ref = match ate_opt {
        Some(a) => validar_revisao(a)?,
        None => "HEAD".to_string(),
    };
    let desde_ref = match desde_opt {
        Some(d) => Some(validar_revisao(d)?),
        None => None,
    };
    let versao_dada = match versao_opt {
        Some(v) => {
            let limpa = v.split_whitespace().collect::<Vec<_>>().join(" ");
            if limpa.is_empty() {
                return Err(ErroGit::argumento("\"versao\" não pode ser vazia."));
            }
            if limpa.chars().count() > 80 {
                return Err(ErroGit::argumento("\"versao\" tem mais de 80 caracteres."));
            }
            Some(limpa)
        }
        None => None,
    };

    let ate_hash = tentar_git(
        git,
        cwd,
        &[
            "rev-parse",
            "--verify",
            "-q",
            &format!("{ate_ref}^{{commit}}"),
        ],
    )
    .await
    .ok_or_else(|| {
        ErroGit::argumento(format!(
            "A referência \"{ate_ref}\" (ate) não existe no repositório."
        ))
    })?;
    if let Some(ref d) = desde_ref {
        if tentar_git(
            git,
            cwd,
            &["rev-parse", "--verify", "-q", &format!("{d}^{{commit}}")],
        )
        .await
        .is_none()
        {
            return Err(ErroGit::argumento(format!(
                "A referência \"{d}\" (desde) não existe no repositório."
            )));
        }
    }

    let tag_exata = tentar_git(
        git,
        cwd,
        &["describe", "--tags", "--exact-match", &ate_hash],
    )
    .await;
    let desde = match desde_ref {
        Some(d) => Some(d),
        None => {
            let alvo_tag = if tag_exata.is_some() {
                format!("{ate_hash}^")
            } else {
                ate_hash.clone()
            };
            tentar_git(git, cwd, &["describe", "--tags", "--abbrev=0", &alvo_tag]).await
        }
    };

    let data_hoje = Local::now().format("%Y-%m-%d").to_string();
    let versao = versao_dada
        .or(tag_exata)
        .unwrap_or_else(|| data_hoje.clone());

    let faixa = match &desde {
        Some(d) => format!("{d}..{ate_hash}"),
        None => ate_hash.clone(),
    };

    let saida = git
        .executar(
            cwd,
            &[
                "log",
                &faixa,
                "--format=%H%x1f%P%x1f%an%x1f%s%x1f%b%x1e",
                "-n",
                &LIMITE_COMMITS_CHANGELOG.to_string(),
            ],
        )
        .await?;

    let mut brutos = Vec::new();
    for bloco in saida.split('\x1e') {
        let bloco = bloco.trim_start();
        if bloco.is_empty() {
            continue;
        }
        let partes: Vec<&str> = bloco.split('\x1f').collect();
        if partes.len() < 4 {
            continue;
        }
        brutos.push(CommitBruto {
            hash: partes[0].to_string(),
            pais: partes[1].split_whitespace().map(str::to_string).collect(),
            autor: partes[2].to_string(),
            assunto: partes[3].to_string(),
            corpo: if partes.len() >= 5 {
                partes[4..].join("\x1f").trim().to_string()
            } else {
                String::new()
            },
        });
    }

    let truncado = brutos.len() >= LIMITE_COMMITS_CHANGELOG;
    let no_intervalo: HashSet<String> = brutos.iter().map(|c| c.hash.clone()).collect();
    let por_hash: HashMap<&str, &CommitBruto> =
        brutos.iter().map(|c| (c.hash.as_str(), c)).collect();

    let mut itens = Vec::new();
    let mut cobertos: HashSet<String> = HashSet::new();
    let mut prs_vistos: HashSet<u64> = HashSet::new();

    for c in &brutos {
        if let Some(pr) = identificar_pr(c) {
            if prs_vistos.contains(&pr.numero) || cobertos.contains(&c.hash) {
                continue;
            }
            prs_vistos.insert(pr.numero);
            cobertos.insert(c.hash.clone());
            let mut membros = Vec::new();
            if pr.merge && c.pais.len() >= 2 {
                let rev_range = format!("{}..{}", c.pais[0], c.pais[1]);
                if let Some(out) = tentar_git(
                    git,
                    cwd,
                    &[
                        "rev-list",
                        &rev_range,
                        "-n",
                        &LIMITE_COMMITS_CHANGELOG.to_string(),
                    ],
                )
                .await
                {
                    for h in out.lines().map(str::trim) {
                        if let Some(m) = por_hash.get(h) {
                            if no_intervalo.contains(h) {
                                cobertos.insert(h.to_string());
                                membros.push(CommitChangelog {
                                    hash: m.hash.clone(),
                                    titulo: m.assunto.clone(),
                                    autor: m.autor.clone(),
                                });
                            }
                        }
                    }
                }
            }
            itens.push(ItemChangelog {
                tipo: "pr".to_string(),
                numero: Some(pr.numero),
                titulo: pr.titulo,
                hash: c.hash.clone(),
                autor: c.autor.clone(),
                commits: membros,
            });
        }
    }

    for c in &brutos {
        if cobertos.contains(&c.hash) {
            continue;
        }
        itens.push(ItemChangelog {
            tipo: "commit".to_string(),
            numero: None,
            titulo: c.assunto.clone(),
            hash: c.hash.clone(),
            autor: c.autor.clone(),
            commits: Vec::new(),
        });
    }

    let total_commits = brutos.len();
    let total_prs = itens.iter().filter(|i| i.tipo == "pr").count();

    let pasta_ch = pasta_changelogs_projeto(projeto);
    let nome_indice = format!("{} - Changelog", projeto.nome);
    let indice_criado = garantir_indice_pasta(
        pasta_cofre,
        &pasta_ch,
        &nome_indice,
        &projeto.nome,
        "Uma nota por release, gerada pela tool git_changelog do AI Git Tools.",
    )?;

    let nome_arq = format!(
        "{} - {}.md",
        sanitizar_nome_arquivo(&projeto.nome),
        sanitizar_nome_arquivo(&versao)
    );
    let caminho_rel = format!("{pasta_ch}/{nome_arq}");
    let caminho_abs = pasta_cofre.join(&caminho_rel);
    let ja_existia = caminho_abs.exists();

    // Tenta gravar pelo molde `changelog_release` via módulo opcional `moldes`, se instalado.
    let _ = cofre_segredos;
    let sem_segredos = std::collections::BTreeMap::new();
    let pasta_dados_mod = ai_ecosystem_core::pastas::pasta_dados();
    if let Ok(ai_ecosystem_core::modulos_opcionais::Despacho::Resposta(resp)) =
        ai_ecosystem_core::modulos_opcionais::executar_tool(
            &pasta_dados_mod,
            pasta_cofre,
            "list_templates",
            json!({}),
            &sem_segredos,
        )
    {
        let tem_molde = resp.to_string().contains("\"changelog_release\"");
        if tem_molde {
            let mut adicionados = Vec::new();
            let mut corrigidos = Vec::new();
            let mut tecnicos = Vec::new();
            let mut revertidos = Vec::new();
            let mut lista_prs = Vec::new();

            for item in &itens {
                let curto: String = item.hash.chars().take(7).collect();
                if item.tipo == "pr" {
                    lista_prs.push(format!(
                        "- #{} {} (`{curto}`, {})",
                        item.numero.unwrap_or(0),
                        item.titulo,
                        item.autor
                    ));
                }
                let lower = item.titulo.to_lowercase();
                let linha = format!("- `{curto}` {} ({})", item.titulo, item.autor);
                if lower.starts_with("fix")
                    || lower.starts_with("bugfix")
                    || lower.starts_with("hotfix")
                {
                    corrigidos.push(linha);
                } else if lower.starts_with("revert") {
                    revertidos.push(linha);
                } else if lower.starts_with("chore")
                    || lower.starts_with("refactor")
                    || lower.starts_with("test")
                    || lower.starts_with("ci")
                    || lower.starts_with("docs")
                {
                    tecnicos.push(linha);
                } else {
                    adicionados.push(linha);
                }
            }

            let juntar = |v: Vec<String>, vazio: &str| {
                if v.is_empty() {
                    vazio.to_string()
                } else {
                    v.join("\n")
                }
            };

            let remoto_url = ler_remoto(git, cwd)
                .await
                .and_then(|r| r.referencia)
                .map(|ref_r| match ref_r.provedor {
                    IdProvedor::Github => {
                        format!("https://github.com/{}/commit/{ate_hash}", ref_r.repo)
                    }
                    IdProvedor::Bitbucket => {
                        format!("https://bitbucket.org/{}/commits/{ate_hash}", ref_r.repo)
                    }
                })
                .unwrap_or_else(|| format!("commit:{ate_hash}"));

            let args_nota = json!({
                "template_id": "changelog_release",
                "data": {
                    "projeto": projeto.nome,
                    "release": versao,
                    "data": data_hoje,
                    "commit": ate_hash.chars().take(7).collect::<String>(),
                    "commit_url": remoto_url,
                    "desde": desde.clone().unwrap_or_else(|| "início".to_string()),
                    "adicionado": juntar(adicionados, "- (nenhum item)"),
                    "corrigido": juntar(corrigidos, "- (nenhum item)"),
                    "tecnico": juntar(tecnicos, "- (nenhum item)"),
                    "revertido": juntar(revertidos, "- (nenhum item)"),
                    "prs": juntar(lista_prs, "- (nenhum PR)"),
                },
                "target_path": caminho_rel,
            });

            if let Ok(ai_ecosystem_core::modulos_opcionais::Despacho::Resposta(r)) =
                ai_ecosystem_core::modulos_opcionais::executar_tool(
                    &pasta_dados_mod,
                    pasta_cofre,
                    "create_note_from_template",
                    args_nota,
                    &sem_segredos,
                )
            {
                if !r.get("isError").and_then(|v| v.as_bool()).unwrap_or(false) {
                    return Ok(ResultadoChangelog {
                        caminho: caminho_rel,
                        criada: !ja_existia,
                        atualizada: ja_existia,
                        indice_criado,
                        versao,
                        desde,
                        ate: ate_ref,
                        commits: total_commits,
                        prs: total_prs,
                        truncado,
                        itens,
                    });
                }
            }
        }
    }

    // Recuo fiel ao formato do plugin quando o molde não está presente no cofre.
    let mut linhas = vec![
        "---".to_string(),
        "tags:".to_string(),
        "  - dev/changelog".to_string(),
        format!("up: \"[[{nome_indice}]]\""),
        format!("projeto: \"[[{}]]\"", projeto.nome),
        format!("versao: {}", yaml_str(&versao)),
    ];
    if let Some(ref d) = desde {
        linhas.push(format!("desde: {}", yaml_str(d)));
    }
    linhas.push(format!("ate: {}", yaml_str(&ate_ref)));
    linhas.push(format!("data: {data_hoje}"));
    linhas.push(format!("commits: {total_commits}"));
    linhas.push("---".to_string());
    linhas.push(format!("# {} - {versao}", projeto.nome));
    linhas.push(String::new());
    let faixa_txt = match &desde {
        Some(d) => format!("de `{d}` até `{ate_ref}`"),
        None => format!("desde o primeiro commit até `{ate_ref}`"),
    };
    linhas.push(format!(
        "Alterações {faixa_txt} ({total_commits} commit{}{}).",
        if total_commits == 1 { "" } else { "s" },
        if total_prs > 0 {
            format!(
                ", {total_prs} pull request{}",
                if total_prs == 1 { "" } else { "s" }
            )
        } else {
            String::new()
        }
    ));
    linhas.push(String::new());
    if truncado {
        linhas.push(format!(
            "> O intervalo tem mais de {LIMITE_COMMITS_CHANGELOG} commits; os mais antigos não estão listados."
        ));
        linhas.push(String::new());
    }
    let prs_itens: Vec<&ItemChangelog> = itens.iter().filter(|i| i.tipo == "pr").collect();
    if !prs_itens.is_empty() {
        linhas.push("## Pull requests".to_string());
        linhas.push(String::new());
        for pr in &prs_itens {
            let curto: String = pr.hash.chars().take(7).collect();
            linhas.push(format!(
                "- #{} {} (`{curto}`, {})",
                pr.numero.unwrap_or(0),
                pr.titulo,
                pr.autor
            ));
            for c in &pr.commits {
                let c7: String = c.hash.chars().take(7).collect();
                linhas.push(format!("  - `{c7}` {} ({})", c.titulo, c.autor));
            }
        }
        linhas.push(String::new());
    }
    let commits_soltos: Vec<&ItemChangelog> = itens.iter().filter(|i| i.tipo == "commit").collect();
    linhas.push("## Commits".to_string());
    linhas.push(String::new());
    if commits_soltos.is_empty() {
        linhas.push(if !prs_itens.is_empty() {
            "- Nenhum commit fora dos pull requests.".to_string()
        } else {
            "- Nenhum commit no intervalo.".to_string()
        });
    } else {
        for c in commits_soltos {
            let c7: String = c.hash.chars().take(7).collect();
            linhas.push(format!("- `{c7}` {} ({})", c.titulo, c.autor));
        }
    }
    linhas.push(String::new());
    linhas.push("## Grafo do repositório".to_string());
    linhas.push(String::new());
    linhas.push(format!("```{LINGUAGEM_GRAFO}"));
    linhas.push(format!("projeto: {}", projeto.nome));
    linhas.push("```".to_string());
    linhas.push(String::new());

    gravar_atomico(&caminho_abs, linhas.join("\n").as_bytes()).map_err(|e| {
        ErroGit::git_falhou(format!("Falha ao gravar changelog {caminho_rel}: {e}"))
    })?;

    Ok(ResultadoChangelog {
        caminho: caminho_rel,
        criada: !ja_existia,
        atualizada: ja_existia,
        indice_criado,
        versao,
        desde,
        ate: ate_ref,
        commits: total_commits,
        prs: total_prs,
        truncado,
        itens,
    })
}

// ---------------------------------------------------------------------------
// git_graph (layout de faixas + SVG)
// ---------------------------------------------------------------------------

#[derive(Debug, Clone)]
pub struct CommitGrafo {
    pub hash: String,
    pub pais: Vec<String>,
    pub refs: Vec<String>,
    pub eh_head: bool,
    pub assunto: String,
    pub tempo: i64,
    pub autor: String,
}

#[derive(Debug, Clone)]
pub struct LinhaGrafo {
    pub hash: String,
    pub assunto: String,
    pub autor: String,
    pub tempo: i64,
    pub refs: Vec<String>,
    pub eh_head: bool,
    pub faixa: usize,
}

#[derive(Debug, Clone)]
pub struct ResultadoGrafo {
    pub linhas: Vec<LinhaGrafo>,
    pub faixas: usize,
    pub svg: String,
}

fn analisar_decoracao(deco: &str) -> (Vec<String>, bool) {
    let mut eh_head = false;
    let mut refs = Vec::new();
    for raw in deco.split(',').map(str::trim).filter(|s| !s.is_empty()) {
        if raw == "HEAD" {
            eh_head = true;
            refs.push("HEAD".to_string());
        } else if let Some(b) = raw.strip_prefix("HEAD -> ") {
            eh_head = true;
            refs.push(b.to_string());
        } else if !raw.ends_with("/HEAD") && raw != "refs/stash" && !raw.starts_with("refs/notes/")
        {
            refs.push(raw.to_string());
        }
    }
    (refs, eh_head)
}

fn analisar_log_grafo(saida: &str) -> Vec<CommitGrafo> {
    let mut commits = Vec::new();
    for bloco in saida.split('\x1e') {
        let bloco = bloco.trim_start();
        if bloco.is_empty() {
            continue;
        }
        let partes: Vec<&str> = bloco.split('\x1f').collect();
        if partes.len() < 6 {
            continue;
        }
        let (refs, eh_head) = analisar_decoracao(partes[2]);
        commits.push(CommitGrafo {
            hash: partes[0].to_string(),
            pais: partes[1].split_whitespace().map(str::to_string).collect(),
            refs,
            eh_head,
            assunto: partes[3].to_string(),
            tempo: partes[4].trim().parse().unwrap_or(0),
            autor: partes[5].to_string(),
        });
    }
    commits
}

fn calcular_layout(commits: &[CommitGrafo]) -> (Vec<LinhaGrafo>, usize) {
    let mut faixas: Vec<Option<String>> = Vec::new();
    let mut linhas = Vec::with_capacity(commits.len());
    let mut maior = 1usize;

    for c in commits {
        let faixa = match faixas
            .iter()
            .position(|x| x.as_deref() == Some(c.hash.as_str()))
        {
            Some(pos) => pos,
            None => match faixas.iter().position(Option::is_none) {
                Some(livre) => livre,
                None => {
                    faixas.push(None);
                    faixas.len() - 1
                }
            },
        };
        for slot in &mut faixas {
            if slot.as_deref() == Some(c.hash.as_str()) {
                *slot = None;
            }
        }
        for (i, pai) in c.pais.iter().enumerate() {
            if faixas.iter().any(|x| x.as_deref() == Some(pai.as_str())) {
                continue;
            }
            if i == 0 {
                faixas[faixa] = Some(pai.clone());
            } else if let Some(livre) = faixas.iter().position(Option::is_none) {
                faixas[livre] = Some(pai.clone());
            } else {
                faixas.push(Some(pai.clone()));
            }
        }
        while faixas.last().is_some_and(Option::is_none) {
            faixas.pop();
        }
        maior = maior.max(faixas.len()).max(faixa + 1);
        linhas.push(LinhaGrafo {
            hash: c.hash.clone(),
            assunto: c.assunto.clone(),
            autor: c.autor.clone(),
            tempo: c.tempo,
            refs: c.refs.clone(),
            eh_head: c.eh_head,
            faixa,
        });
    }

    (linhas, maior)
}

fn escapar_svg(s: &str) -> String {
    s.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
}

fn desenhar_svg(
    linhas: &[LinhaGrafo],
    faixas: usize,
    destaque_branch: Option<&str>,
    destaque_hash: Option<&str>,
) -> String {
    const PALETA: &[&str] = &[
        "#d97757", "#6a9bcc", "#7fa86b", "#a98bd4", "#d4a24c", "#5fa8a0", "#c7799e", "#8f8a80",
    ];
    let w = 420usize;
    let row_h = 36usize;
    let h = linhas.len() * row_h + 8;
    let mostradas = faixas.clamp(1, 8);
    let text_x = 12 + (mostradas - 1) * 14 + 16;

    let mut out = format!(
        "<svg xmlns=\"http://www.w3.org/2000/svg\" viewBox=\"0 0 {w} {h}\" width=\"{w}\" height=\"{h}\" class=\"aigt-graph-svg\" role=\"img\">\n"
    );
    for (i, row) in linhas.iter().enumerate() {
        let cy = 4 + i * row_h + row_h / 2;
        let cx = 12 + row.faixa.min(7) * 14;
        let cor = PALETA[row.faixa % PALETA.len()];
        let marcado_hash = destaque_hash
            .filter(|h| h.len() >= 4)
            .is_some_and(|h| row.hash.starts_with(h));
        let marcado_branch = destaque_branch.is_some_and(|b| {
            row.refs
                .iter()
                .any(|r| r == b || r.ends_with(&format!("/{b}")))
        });
        if marcado_hash || marcado_branch {
            out.push_str(&format!(
                "<rect x=\"0\" y=\"{}\" width=\"{w}\" height=\"{row_h}\" fill=\"#d97757\" fill-opacity=\"0.12\"/>\n",
                4 + i * row_h
            ));
        }
        out.push_str(&format!(
            "<circle cx=\"{cx}\" cy=\"{cy}\" r=\"4\" fill=\"{cor}\"/>\n"
        ));
        let curto: String = row.hash.chars().take(7).collect();
        out.push_str(&format!(
            "<text x=\"{text_x}\" y=\"{}\" font-size=\"12\">{curto} {}</text>\n",
            cy + 4,
            escapar_svg(&row.assunto)
        ));
    }
    out.push_str("</svg>");
    out
}

pub async fn gerar_grafo(
    git: &ExecutorGit,
    cwd: &Path,
    limite: usize,
    destaque_branch: Option<&str>,
    destaque_hash: Option<&str>,
) -> ResultadoGit<ResultadoGrafo> {
    let lim = limite.clamp(1, 500);
    let lim_s = lim.to_string();
    let saida = match git
        .executar(
            cwd,
            &[
                "log",
                "--branches",
                "--tags",
                "--remotes",
                "HEAD",
                "--date-order",
                "--format=%H%x1f%P%x1f%D%x1f%s%x1f%ct%x1f%an%x1e",
                "-n",
                &lim_s,
            ],
        )
        .await
    {
        Ok(s) => s,
        Err(_) => {
            return Ok(ResultadoGrafo {
                linhas: Vec::new(),
                faixas: 0,
                svg: String::new(),
            })
        }
    };

    let commits = analisar_log_grafo(&saida);
    let (linhas, faixas) = calcular_layout(&commits);
    let svg = desenhar_svg(&linhas, faixas, destaque_branch, destaque_hash);
    Ok(ResultadoGrafo {
        linhas,
        faixas,
        svg,
    })
}

pub fn salvar_svg_grafo(
    pasta_cofre: &Path,
    projeto: &InfoProjeto,
    svg: &str,
) -> ResultadoGit<String> {
    let pasta = if projeto.pasta.is_empty() {
        "Anexos".to_string()
    } else {
        format!("{}/Anexos", projeto.pasta)
    };
    let rel = format!(
        "{pasta}/{} - grafo.svg",
        sanitizar_nome_arquivo(&projeto.nome)
    );
    let abs = pasta_cofre.join(&rel);
    if let Some(pai) = abs.parent() {
        fs::create_dir_all(pai)
            .map_err(|e| ErroGit::git_falhou(format!("Falha ao criar pasta Anexos: {e}")))?;
    }
    gravar_atomico(&abs, svg.as_bytes())
        .map_err(|e| ErroGit::git_falhou(format!("Falha ao gravar SVG do grafo: {e}")))?;
    Ok(rel)
}

// ---------------------------------------------------------------------------
// git_sync
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, Serialize)]
pub struct RelatorioSyncProjeto {
    pub projeto: String,
    pub linha_de_base: bool,
    pub criadas: Vec<String>,
    pub erros: Vec<String>,
}

pub async fn sincronizar_projeto_local(
    git: &ExecutorGit,
    pasta_cofre: &Path,
    pasta_dados: &Path,
    projeto: &InfoProjeto,
    cwd: &Path,
) -> RelatorioSyncProjeto {
    let mut rel = RelatorioSyncProjeto {
        projeto: projeto.nome.clone(),
        linha_de_base: false,
        criadas: Vec::new(),
        erros: Vec::new(),
    };

    let refs_out = match git
        .executar(
            cwd,
            &[
                "for-each-ref",
                "--format=%(refname)%1f%(objectname)",
                "refs/heads",
                "refs/remotes",
            ],
        )
        .await
    {
        Ok(s) => s,
        Err(e) => {
            rel.erros.push(e.to_string());
            return rel;
        }
    };

    let mut locais: BTreeMap<String, String> = BTreeMap::new();
    let mut tips: BTreeMap<String, String> = BTreeMap::new();
    for linha in refs_out.lines() {
        let Some((refname, hash)) = linha.trim().split_once('\x1f') else {
            continue;
        };
        if refname.is_empty() || hash.is_empty() || refname.ends_with("/HEAD") {
            continue;
        }
        if let Some(b) = refname.strip_prefix("refs/heads/") {
            locais.insert(b.to_string(), hash.to_string());
        } else if let Some(r) = refname.strip_prefix("refs/remotes/") {
            tips.insert(r.to_string(), hash.to_string());
        }
    }

    let agora = Utc::now();
    let agora_ms = agora.timestamp_millis();
    let mut cp = CheckpointsGit::carregar(pasta_dados);

    if let Some(estado_antigo) = cp.projetos.get(&projeto.nome).cloned() {
        // Novos commits desde o cursor (com margem de 2s)
        let desde_iso = DateTime::<Utc>::from_timestamp_millis(estado_antigo.cursor_ms - 2_000)
            .unwrap_or(agora)
            .to_rfc3339();
        if let Ok(log_out) = git
            .executar(
                cwd,
                &[
                    "log",
                    "--branches",
                    "--tags",
                    "--remotes",
                    "HEAD",
                    "--format=%H%x1f%P%x1f%D%x1f%s%x1f%ct%x1f%an%x1e",
                    &format!("--since={desde_iso}"),
                    "-n",
                    "50",
                ],
            )
            .await
        {
            for c in analisar_log_grafo(&log_out) {
                let ev = EventoDev {
                    tipo: "commit".to_string(),
                    projeto: projeto.nome.clone(),
                    id: id_commit(&c.hash),
                    titulo: c.assunto,
                    data: DateTime::<Utc>::from_timestamp(c.tempo, 0).unwrap_or(agora),
                    branch: c.refs.first().cloned(),
                    hash: Some(c.hash),
                    url: None,
                    autor: Some(c.autor),
                    detalhes: None,
                    estado: None,
                    ambiente: None,
                };
                if let Ok((caminho, criada)) =
                    registrar_evento(pasta_cofre, pasta_dados, projeto, &ev)
                {
                    if criada {
                        rel.criadas.push(caminho);
                    }
                }
            }
        }

        // Novos pushes (tips remotos que avançaram)
        for (chave, hash) in &tips {
            if estado_antigo.tips.get(chave) != Some(hash) {
                let ev = EventoDev {
                    tipo: "push".to_string(),
                    projeto: projeto.nome.clone(),
                    id: id_push(chave, hash),
                    titulo: format!("{chave} atualizado"),
                    data: agora,
                    branch: Some(chave.clone()),
                    hash: Some(hash.clone()),
                    url: None,
                    autor: None,
                    detalhes: None,
                    estado: None,
                    ambiente: None,
                };
                if let Ok((caminho, criada)) =
                    registrar_evento(pasta_cofre, pasta_dados, projeto, &ev)
                {
                    if criada {
                        rel.criadas.push(caminho);
                    }
                }
            }
        }

        // Novas branches locais
        for (nome_b, hash) in &locais {
            if !estado_antigo.branches.contains(nome_b) {
                let ev = EventoDev {
                    tipo: "branch".to_string(),
                    projeto: projeto.nome.clone(),
                    id: id_branch(nome_b, hash),
                    titulo: nome_b.clone(),
                    data: agora,
                    branch: Some(nome_b.clone()),
                    hash: Some(hash.clone()),
                    url: None,
                    autor: None,
                    detalhes: None,
                    estado: None,
                    ambiente: None,
                };
                if let Ok((caminho, criada)) =
                    registrar_evento(pasta_cofre, pasta_dados, projeto, &ev)
                {
                    if criada {
                        rel.criadas.push(caminho);
                    }
                }
            }
        }

        // Recarrega checkpoints para preservar `eventos` gravados acima
        let mut cp_atual = CheckpointsGit::carregar(pasta_dados);
        cp_atual.projetos.insert(
            projeto.nome.clone(),
            EstadoProjetoSync {
                cursor_ms: agora_ms,
                tips,
                branches: locais.keys().cloned().collect(),
                pr_states: estado_antigo.pr_states,
            },
        );
        let _ = cp_atual.salvar(pasta_dados);
    } else {
        // Primeira leitura: apenas guarda a linha de base sem criar notas retroativas
        rel.linha_de_base = true;
        if let Ok(recentes) = git
            .executar(
                cwd,
                &[
                    "log",
                    "--branches",
                    "--tags",
                    "--remotes",
                    "HEAD",
                    "--format=%H%x1f%P%x1f%D%x1f%s%x1f%ct%x1f%an%x1e",
                    "-n",
                    "50",
                ],
            )
            .await
        {
            for c in analisar_log_grafo(&recentes) {
                cp.eventos
                    .entry(id_commit(&c.hash))
                    .or_insert_with(|| MARCA_BASELINE.to_string());
            }
        }
        cp.projetos.insert(
            projeto.nome.clone(),
            EstadoProjetoSync {
                cursor_ms: agora_ms,
                tips,
                branches: locais.keys().cloned().collect(),
                pr_states: BTreeMap::new(),
            },
        );
        let _ = cp.salvar(pasta_dados);
    }

    rel
}
