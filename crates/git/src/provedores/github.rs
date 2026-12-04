//! Cliente REST do GitHub (API v3 / `2022-11-28`) sobre [`ContextoHttp`].

use std::sync::OnceLock;

use regex::Regex;
use serde_json::{json, Map, Value};

use crate::erros::{ErroGit, ResultadoGit};
use crate::local::leitura::truncar_utf8;
use crate::provedores::http::{
    analisar_json, codificar_segmento, garantir_ok, mensagem_provedor, ContextoHttp,
};
use crate::provedores::tipos::{
    AtivoRelease, DetalhePr, EstadoPipeline, EstadoPr, EstrategiaMerge, InfoComentario,
    InfoCommitPr, InfoPipeline, InfoPr, InfoRelease, ListaPaginada, RepoCriado, ResultadoMergePr,
    StepPipeline, UrlsProvedores,
};
use crate::repositorios::{IdProvedor, ReferenciaRemota};

pub const GITHUB_API_VERSION: &str = "2022-11-28";
const ACCEPT_JSON: &str = "application/vnd.github+json";
const ACCEPT_DIFF: &str = "application/vnd.github.v3.diff";
const MAX_PAGINAS: usize = 5;

fn str_campo(v: &Value, chave: &str) -> Option<String> {
    v.get(chave).and_then(Value::as_str).map(str::to_string)
}

fn id_texto(v: Option<&Value>) -> String {
    match v {
        Some(Value::Number(n)) => n.to_string(),
        Some(Value::String(s)) => s.clone(),
        _ => String::new(),
    }
}

fn estado_pr(raw: &Value) -> EstadoPr {
    if raw
        .get("merged_at")
        .and_then(Value::as_str)
        .is_some_and(|s| !s.is_empty())
    {
        return EstadoPr::Mesclado;
    }
    if raw.get("state").and_then(Value::as_str) == Some("closed") {
        EstadoPr::Fechado
    } else {
        EstadoPr::Aberto
    }
}

fn para_pr(raw: &Value) -> InfoPr {
    let head = raw.get("head").unwrap_or(&Value::Null);
    let base = raw.get("base").unwrap_or(&Value::Null);
    InfoPr {
        numero: raw.get("number").and_then(Value::as_u64).unwrap_or(0),
        titulo: str_campo(raw, "title").unwrap_or_default(),
        estado: estado_pr(raw),
        origem: str_campo(head, "ref").unwrap_or_default(),
        destino: str_campo(base, "ref").unwrap_or_default(),
        url: str_campo(raw, "html_url").unwrap_or_default(),
        autor: raw
            .get("user")
            .and_then(|u| str_campo(u, "login"))
            .unwrap_or_default(),
        criado_em: str_campo(raw, "created_at").unwrap_or_default(),
        descricao: str_campo(raw, "body"),
        head_sha: str_campo(head, "sha"),
    }
}

fn para_commit(raw: &Value) -> InfoCommitPr {
    let commit = raw.get("commit").unwrap_or(&Value::Null);
    let author = commit.get("author").unwrap_or(&Value::Null);
    InfoCommitPr {
        hash: str_campo(raw, "sha").unwrap_or_default(),
        mensagem: str_campo(commit, "message").unwrap_or_default(),
        autor: str_campo(author, "name")
            .or_else(|| raw.get("author").and_then(|a| str_campo(a, "login")))
            .unwrap_or_default(),
        data: str_campo(author, "date").unwrap_or_default(),
    }
}

fn para_comentario(raw: &Value) -> InfoComentario {
    InfoComentario {
        id: id_texto(raw.get("id")),
        autor: raw
            .get("user")
            .and_then(|u| str_campo(u, "login"))
            .unwrap_or_default(),
        texto: str_campo(raw, "body").unwrap_or_default(),
        criado_em: str_campo(raw, "created_at").unwrap_or_default(),
        url: str_campo(raw, "html_url"),
    }
}

/// Normaliza `status` e `conclusion` de um workflow run ou job do GitHub Actions.
pub fn mapear_estado_run(status: Option<&str>, conclusion: Option<&str>) -> EstadoPipeline {
    let concl = conclusion.unwrap_or("");
    if status == Some("completed") || !concl.is_empty() {
        return match concl {
            "success" => EstadoPipeline::Sucesso,
            "failure" | "timed_out" | "startup_failure" => EstadoPipeline::Falha,
            _ => EstadoPipeline::Parado,
        };
    }
    match status.unwrap_or("") {
        "in_progress" => EstadoPipeline::Executando,
        _ => EstadoPipeline::Pendente,
    }
}

fn cabecalhos_github(accept: &str) -> Vec<(String, String)> {
    vec![
        ("Accept".to_string(), accept.to_string()),
        (
            "X-GitHub-Api-Version".to_string(),
            GITHUB_API_VERSION.to_string(),
        ),
    ]
}

fn extrair_link_next(link_header: Option<&str>) -> Option<String> {
    let header = link_header?;
    for parte in header.split(',') {
        if parte.contains("rel=\"next\"") {
            let ini = parte.find('<')?;
            let fim = parte.find('>')?;
            if fim > ini + 1 {
                return Some(parte[ini + 1..fim].to_string());
            }
        }
    }
    None
}

pub struct ClienteGithub<'a> {
    http: &'a ContextoHttp<'a>,
    referencia: &'a ReferenciaRemota,
    urls: &'a UrlsProvedores,
}

impl<'a> ClienteGithub<'a> {
    pub fn novo(
        http: &'a ContextoHttp<'a>,
        referencia: &'a ReferenciaRemota,
        urls: &'a UrlsProvedores,
    ) -> Self {
        Self {
            http,
            referencia,
            urls,
        }
    }

    fn repo_base(&self) -> String {
        format!(
            "{}/repos/{}/{}",
            self.urls.github_api.trim_end_matches('/'),
            codificar_segmento(&self.referencia.dono),
            codificar_segmento(&self.referencia.slug)
        )
    }

    async fn get_json(&self, url: &str) -> ResultadoGit<Value> {
        let resp = garantir_ok(
            IdProvedor::Github,
            self.http
                .requisitar("GET", url, cabecalhos_github(ACCEPT_JSON), None, false)
                .await?,
            |t| self.http.redigir(t),
        )?;
        analisar_json(&resp)
    }

    async fn paginar(
        &self,
        url_inicial: String,
        limite: usize,
        extrair: impl Fn(&Value) -> Vec<Value>,
    ) -> ResultadoGit<ListaPaginada<Value>> {
        let mut itens = Vec::new();
        let mut atual = Some(url_inicial);
        let mut paginas = 0;
        let mut truncado = false;

        while let Some(url) = atual {
            if paginas >= MAX_PAGINAS {
                truncado = true;
                break;
            }
            paginas += 1;
            let resp = garantir_ok(
                IdProvedor::Github,
                self.http
                    .requisitar("GET", &url, cabecalhos_github(ACCEPT_JSON), None, false)
                    .await?,
                |t| self.http.redigir(t),
            )?;
            let proximo = extrair_link_next(resp.cabecalhos.get("link").map(String::as_str));
            let corpo = analisar_json(&resp)?;
            for item in extrair(&corpo) {
                if itens.len() < limite {
                    itens.push(item);
                } else {
                    truncado = true;
                }
            }
            if itens.len() >= limite {
                if proximo.is_some() {
                    truncado = true;
                }
                break;
            }
            atual = proximo;
        }

        Ok(ListaPaginada { itens, truncado })
    }

    pub async fn criar_pr(
        &self,
        origem: &str,
        destino: &str,
        titulo: &str,
        descricao: Option<&str>,
        rascunho: bool,
    ) -> ResultadoGit<InfoPr> {
        let mut body = Map::new();
        body.insert("title".to_string(), json!(titulo));
        body.insert("head".to_string(), json!(origem));
        body.insert("base".to_string(), json!(destino));
        if let Some(d) = descricao {
            body.insert("body".to_string(), json!(d));
        }
        if rascunho {
            body.insert("draft".to_string(), json!(true));
        }
        let resp = garantir_ok(
            IdProvedor::Github,
            self.http
                .requisitar(
                    "POST",
                    &format!("{}/pulls", self.repo_base()),
                    cabecalhos_github(ACCEPT_JSON),
                    Some(Value::Object(body).to_string()),
                    false,
                )
                .await?,
            |t| self.http.redigir(t),
        )?;
        Ok(para_pr(&analisar_json(&resp)?))
    }

    pub async fn listar_prs(
        &self,
        estado: &str,
        origem: Option<&str>,
        destino: Option<&str>,
        limite: usize,
    ) -> ResultadoGit<ListaPaginada<InfoPr>> {
        let state = match estado {
            "aberto" => "open",
            "todos" => "all",
            _ => "closed",
        };
        let mut params = vec![
            format!("state={state}"),
            format!("per_page={}", limite.min(100)),
        ];
        if let Some(o) = origem.filter(|s| !s.is_empty()) {
            params.push(format!(
                "head={}",
                codificar_segmento(&format!("{}:{o}", self.referencia.dono))
            ));
        }
        if let Some(d) = destino.filter(|s| !s.is_empty()) {
            params.push(format!("base={}", codificar_segmento(d)));
        }
        let url = format!("{}/pulls?{}", self.repo_base(), params.join("&"));
        let estado_owned = estado.to_string();
        let pag = self
            .paginar(url, limite, move |corpo| {
                let lista = corpo.as_array().cloned().unwrap_or_default();
                match estado_owned.as_str() {
                    "mesclado" => lista
                        .into_iter()
                        .filter(|i| {
                            i.get("merged_at")
                                .and_then(Value::as_str)
                                .is_some_and(|s| !s.is_empty())
                        })
                        .collect(),
                    "fechado" => lista
                        .into_iter()
                        .filter(|i| {
                            i.get("merged_at")
                                .and_then(Value::as_str)
                                .is_none_or(str::is_empty)
                        })
                        .collect(),
                    _ => lista,
                }
            })
            .await?;

        Ok(ListaPaginada {
            itens: pag.itens.iter().map(para_pr).collect(),
            truncado: pag.truncado,
        })
    }

    pub async fn obter_pr(
        &self,
        numero: u64,
        incluir: &[String],
        max_bytes_diff: usize,
    ) -> ResultadoGit<DetalhePr> {
        let raw = self
            .get_json(&format!("{}/pulls/{numero}", self.repo_base()))
            .await?;
        let pr = para_pr(&raw);

        let commits = if incluir.iter().any(|i| i == "commits") {
            let pag = self
                .paginar(
                    format!("{}/pulls/{numero}/commits?per_page=100", self.repo_base()),
                    250,
                    |v| v.as_array().cloned().unwrap_or_default(),
                )
                .await?;
            Some(pag.itens.iter().map(para_commit).collect())
        } else {
            None
        };

        let (diff, diff_truncado) = if incluir.iter().any(|i| i == "diff") {
            let resp = garantir_ok(
                IdProvedor::Github,
                self.http
                    .requisitar(
                        "GET",
                        &format!("{}/pulls/{numero}", self.repo_base()),
                        cabecalhos_github(ACCEPT_DIFF),
                        None,
                        false,
                    )
                    .await?,
                |t| self.http.redigir(t),
            )?;
            let (texto, trunc) = truncar_utf8(&resp.corpo, max_bytes_diff);
            (Some(texto), Some(trunc))
        } else {
            (None, None)
        };

        let comentarios = if incluir.iter().any(|i| i == "comentarios") {
            let pag = self
                .paginar(
                    format!("{}/issues/{numero}/comments?per_page=100", self.repo_base()),
                    100,
                    |v| v.as_array().cloned().unwrap_or_default(),
                )
                .await?;
            Some(pag.itens.iter().map(para_comentario).collect())
        } else {
            None
        };

        Ok(DetalhePr {
            pr,
            commits,
            diff,
            diff_truncado,
            comentarios,
        })
    }

    pub async fn comentar_pr(&self, numero: u64, texto: &str) -> ResultadoGit<InfoComentario> {
        let resp = garantir_ok(
            IdProvedor::Github,
            self.http
                .requisitar(
                    "POST",
                    &format!("{}/issues/{numero}/comments", self.repo_base()),
                    cabecalhos_github(ACCEPT_JSON),
                    Some(json!({ "body": texto }).to_string()),
                    false,
                )
                .await?,
            |t| self.http.redigir(t),
        )?;
        Ok(para_comentario(&analisar_json(&resp)?))
    }

    pub async fn mesclar_pr(
        &self,
        numero: u64,
        estrategia: EstrategiaMerge,
        titulo: &str,
        mensagem: Option<&str>,
        sha: Option<&str>,
    ) -> ResultadoGit<ResultadoMergePr> {
        if estrategia == EstrategiaMerge::FastForward {
            return Err(ErroGit::argumento(
                "O GitHub não oferece fast-forward ao mesclar PR pela API. Use a estratégia merge (commit de merge) ou squash.",
            ));
        }

        let mut body = Map::new();
        body.insert("merge_method".to_string(), json!(estrategia.as_str()));
        body.insert("commit_title".to_string(), json!(titulo));
        if let Some(m) = mensagem {
            body.insert("commit_message".to_string(), json!(m));
        }
        if let Some(s) = sha.filter(|s| !s.is_empty()) {
            body.insert("sha".to_string(), json!(s));
        }

        let resp = self
            .http
            .requisitar(
                "PUT",
                &format!("{}/pulls/{numero}/merge", self.repo_base()),
                cabecalhos_github(ACCEPT_JSON),
                Some(Value::Object(body).to_string()),
                false,
            )
            .await?;

        if resp.status == 405 || resp.status == 409 {
            let extra = mensagem_provedor(&resp.corpo)
                .map(|m| format!(" Detalhe do GitHub: {}", self.http.redigir(&m)))
                .unwrap_or_default();
            let msg = if resp.status == 405 {
                format!("O PR #{numero} não pode ser mesclado agora (405): há conflitos, checks ou revisões pendentes, ou ele já foi fechado.{extra}")
            } else {
                format!("A cabeça do PR #{numero} mudou depois da conferência (409): leia o PR de novo e repita a aprovação.{extra}")
            };
            return Err(ErroGit::remoto(
                format!("provedor_http_{}", resp.status),
                msg,
                Some(resp.status),
                None,
            ));
        }

        let ok_resp = garantir_ok(IdProvedor::Github, resp, |t| self.http.redigir(t))?;
        let out = analisar_json(&ok_resp)?;
        Ok(ResultadoMergePr {
            numero,
            mesclado: out.get("merged").and_then(Value::as_bool) != Some(false),
            estado: EstadoPr::Mesclado,
            commit: str_campo(&out, "sha"),
            url: Some(format!(
                "https://github.com/{}/{}/pull/{numero}",
                self.referencia.dono, self.referencia.slug
            )),
        })
    }

    pub async fn status_pipelines(
        &self,
        branch: Option<&str>,
        commit: Option<&str>,
        numero_pr: Option<u64>,
        limite: usize,
        incluir_steps: bool,
    ) -> ResultadoGit<ListaPaginada<InfoPipeline>> {
        let mut head_sha = commit.map(str::to_string);
        if let Some(num) = numero_pr {
            let pr_raw = self
                .get_json(&format!("{}/pulls/{num}", self.repo_base()))
                .await?;
            if let Some(s) = pr_raw.get("head").and_then(|h| str_campo(h, "sha")) {
                head_sha = Some(s);
            }
        }
        let mut params = vec![format!("per_page={}", limite.min(100))];
        if let Some(b) = branch.filter(|s| !s.is_empty()) {
            params.push(format!("branch={}", codificar_segmento(b)));
        }
        if let Some(ref s) = head_sha.filter(|s| !s.is_empty()) {
            params.push(format!("head_sha={}", codificar_segmento(s)));
        }
        let url = format!("{}/actions/runs?{}", self.repo_base(), params.join("&"));
        let pag = self
            .paginar(url, limite, |v| {
                v.get("workflow_runs")
                    .and_then(Value::as_array)
                    .cloned()
                    .unwrap_or_default()
            })
            .await?;

        let mut itens = Vec::with_capacity(pag.itens.len());
        for run in &pag.itens {
            let id = id_texto(run.get("id"));
            let mut steps = Vec::new();
            if incluir_steps && !id.is_empty() {
                let jobs_json = self
                    .get_json(&format!(
                        "{}/actions/runs/{}/jobs?per_page=100",
                        self.repo_base(),
                        codificar_segmento(&id)
                    ))
                    .await?;
                if let Some(jobs) = jobs_json.get("jobs").and_then(Value::as_array) {
                    for job in jobs {
                        steps.push(StepPipeline {
                            nome: str_campo(job, "name").unwrap_or_default(),
                            estado: mapear_estado_run(
                                job.get("status").and_then(Value::as_str),
                                job.get("conclusion").and_then(Value::as_str),
                            ),
                        });
                    }
                }
            }
            itens.push(InfoPipeline {
                id,
                estado: mapear_estado_run(
                    run.get("status").and_then(Value::as_str),
                    run.get("conclusion").and_then(Value::as_str),
                ),
                branch: str_campo(run, "head_branch").unwrap_or_default(),
                commit: str_campo(run, "head_sha").unwrap_or_default(),
                url: str_campo(run, "html_url").unwrap_or_default(),
                criado_em: str_campo(run, "created_at").unwrap_or_default(),
                steps,
            });
        }

        Ok(ListaPaginada {
            itens,
            truncado: pag.truncado,
        })
    }

    async fn enviar_ativos(
        &self,
        id: &str,
        tag: &str,
        ativos: &[AtivoRelease],
    ) -> ResultadoGit<Vec<String>> {
        let mut anexados = Vec::new();
        for ativo in ativos {
            let url = format!(
                "{}/repos/{}/{}/releases/{}/assets?name={}",
                self.urls.github_uploads.trim_end_matches('/'),
                codificar_segmento(&self.referencia.dono),
                codificar_segmento(&self.referencia.slug),
                codificar_segmento(id),
                codificar_segmento(&ativo.nome),
            );
            let mut cab = cabecalhos_github(ACCEPT_JSON);
            cab.push(("Content-Type".to_string(), ativo.content_type.clone()));
            let resp = self
                .http
                .requisitar("POST", &url, cab, Some(ativo.conteudo.clone()), true)
                .await?;
            if let Err(err) = garantir_ok(IdProvedor::Github, resp, |t| self.http.redigir(t)) {
                let feitos = if anexados.is_empty() {
                    "nenhum arquivo foi anexado".to_string()
                } else {
                    format!("anexados: {}", anexados.join(", "))
                };
                return Err(ErroGit::remoto(
                    err.codigo(),
                    format!(
                        "Falha ao enviar {} para a release {} ({feitos}). {err}",
                        ativo.nome, tag
                    ),
                    None,
                    None,
                ));
            }
            anexados.push(ativo.nome.clone());
        }
        Ok(anexados)
    }

    #[allow(clippy::too_many_arguments)]
    pub async fn criar_release(
        &self,
        tag: &str,
        titulo: Option<&str>,
        notas: Option<&str>,
        gerar_notas: bool,
        alvo: Option<&str>,
        rascunho: bool,
        prerelease: bool,
        ativos: &[AtivoRelease],
    ) -> ResultadoGit<InfoRelease> {
        let com_notas = notas.is_some_and(|n| !n.is_empty());
        let mut body = Map::new();
        body.insert("tag_name".to_string(), json!(tag));
        body.insert("name".to_string(), json!(titulo.unwrap_or(tag)));
        body.insert("draft".to_string(), json!(rascunho));
        body.insert("prerelease".to_string(), json!(prerelease));
        body.insert(
            "generate_release_notes".to_string(),
            json!(gerar_notas && !com_notas),
        );
        if let Some(n) = notas.filter(|n| !n.is_empty()) {
            body.insert("body".to_string(), json!(n));
        }
        if let Some(a) = alvo {
            body.insert("target_commitish".to_string(), json!(a));
        }

        let resp = garantir_ok(
            IdProvedor::Github,
            self.http
                .requisitar(
                    "POST",
                    &format!("{}/releases", self.repo_base()),
                    cabecalhos_github(ACCEPT_JSON),
                    Some(Value::Object(body).to_string()),
                    false,
                )
                .await?,
            |t| self.http.redigir(t),
        )?;
        let created = analisar_json(&resp)?;
        let id = id_texto(created.get("id"));
        let url = str_campo(&created, "html_url").unwrap_or_default();
        let anexados = self.enviar_ativos(&id, tag, ativos).await?;

        Ok(InfoRelease {
            id,
            tag: str_campo(&created, "tag_name").unwrap_or_else(|| tag.to_string()),
            titulo: str_campo(&created, "name")
                .unwrap_or_else(|| titulo.unwrap_or(tag).to_string()),
            url,
            rascunho: created.get("draft").and_then(Value::as_bool) == Some(true),
            prerelease: created.get("prerelease").and_then(Value::as_bool) == Some(true),
            ativos: anexados,
        })
    }

    pub async fn anexar_release(
        &self,
        tag: &str,
        ativos: &[AtivoRelease],
    ) -> ResultadoGit<InfoRelease> {
        let found = self
            .get_json(&format!(
                "{}/releases/tags/{}",
                self.repo_base(),
                codificar_segmento(tag)
            ))
            .await?;
        let id = id_texto(found.get("id"));
        if id.is_empty() {
            return Err(ErroGit::remoto(
                "provedor_http_404",
                format!("Não há release com a tag {tag} no GitHub."),
                Some(404),
                None,
            ));
        }
        let anexados = self.enviar_ativos(&id, tag, ativos).await?;
        Ok(InfoRelease {
            id,
            tag: str_campo(&found, "tag_name").unwrap_or_else(|| tag.to_string()),
            titulo: str_campo(&found, "name").unwrap_or_else(|| tag.to_string()),
            url: str_campo(&found, "html_url").unwrap_or_default(),
            rascunho: found.get("draft").and_then(Value::as_bool) == Some(true),
            prerelease: found.get("prerelease").and_then(Value::as_bool) == Some(true),
            ativos: anexados,
        })
    }
}

fn regex_nome_repo() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    RE.get_or_init(|| Regex::new(r"^[A-Za-z0-9._-]{1,100}$").expect("regex repo"))
}

/// Cria um repositório novo no GitHub (do usuário autenticado ou da organização `dono`).
pub async fn criar_repo_github(
    http: &ContextoHttp<'_>,
    urls: &UrlsProvedores,
    nome: &str,
    privado: bool,
    descricao: Option<&str>,
    dono: Option<&str>,
) -> ResultadoGit<RepoCriado> {
    if !regex_nome_repo().is_match(nome) || nome == "." || nome == ".." {
        return Err(ErroGit::argumento(
            "Nome de repositório inválido. Use letras, números, ponto, hífen e sublinhado (até 100).",
        ));
    }
    let dono_limpo = dono.map(str::trim).unwrap_or("");
    if !dono_limpo.is_empty() && !regex_nome_repo().is_match(dono_limpo) {
        return Err(ErroGit::argumento("Nome de dono inválido."));
    }

    let base = urls.github_api.trim_end_matches('/');
    let me_resp = garantir_ok(
        IdProvedor::Github,
        http.requisitar(
            "GET",
            &format!("{base}/user"),
            cabecalhos_github(ACCEPT_JSON),
            None,
            false,
        )
        .await?,
        |t| http.redigir(t),
    )?;
    let me = analisar_json(&me_resp)?;
    let login = str_campo(&me, "login").unwrap_or_default();

    let caminho = if dono_limpo.is_empty() || dono_limpo.eq_ignore_ascii_case(&login) {
        "/user/repos".to_string()
    } else {
        format!("/orgs/{}/repos", codificar_segmento(dono_limpo))
    };

    let mut body = Map::new();
    body.insert("name".to_string(), json!(nome));
    body.insert("private".to_string(), json!(privado));
    body.insert("auto_init".to_string(), json!(false));
    if let Some(d) = descricao {
        body.insert("description".to_string(), json!(d));
    }

    let resp = garantir_ok(
        IdProvedor::Github,
        http.requisitar(
            "POST",
            &format!("{base}{caminho}"),
            cabecalhos_github(ACCEPT_JSON),
            Some(Value::Object(body).to_string()),
            false,
        )
        .await?,
        |t| http.redigir(t),
    )?;
    let res = analisar_json(&resp)?;

    Ok(RepoCriado {
        provedor: "github".to_string(),
        dono: res
            .get("owner")
            .and_then(|o| str_campo(o, "login"))
            .unwrap_or_else(|| {
                if !dono_limpo.is_empty() {
                    dono_limpo.to_string()
                } else {
                    login
                }
            }),
        slug: str_campo(&res, "name").unwrap_or_else(|| nome.to_string()),
        privado: res.get("private").and_then(Value::as_bool) == Some(true),
        url: str_campo(&res, "html_url").unwrap_or_default(),
        clone_url: str_campo(&res, "clone_url").unwrap_or_default(),
        branch_padrao: str_campo(&res, "default_branch").unwrap_or_else(|| "main".to_string()),
    })
}
