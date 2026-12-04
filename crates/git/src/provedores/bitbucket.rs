//! Cliente REST do Bitbucket Cloud (API 2.0) sobre [`ContextoHttp`].
//! `close_source_branch` é sempre `false`.

use std::time::{Duration, Instant};

use serde_json::{json, Map, Value};
use url::Url;

use crate::erros::{ErroGit, ResultadoGit};
use crate::local::leitura::truncar_utf8;
use crate::provedores::http::{
    analisar_json, codificar_segmento, garantir_ok, mensagem_provedor, ContextoHttp, RespostaHttp,
};
use crate::provedores::tipos::{
    DetalhePr, EstadoPipeline, EstadoPr, EstrategiaMerge, InfoComentario, InfoCommitPr,
    InfoPipeline, InfoPr, ListaPaginada, ResultadoMergePr, StepPipeline, UrlsProvedores,
};
use crate::repositorios::{IdProvedor, ReferenciaRemota};

const MAX_PAGELEN: usize = 50;
const MAX_REDIRECTS: usize = 3;
const MAX_PAGINAS: usize = 5;
const MERGE_POLL_INTERVAL: Duration = Duration::from_secs(1);
const MERGE_POLL_TIMEOUT: Duration = Duration::from_secs(30);

fn str_campo(v: &Value, chave: &str) -> Option<String> {
    v.get(chave).and_then(Value::as_str).map(str::to_string)
}

fn estado_pr(state: Option<&str>) -> EstadoPr {
    match state.unwrap_or("").to_uppercase().as_str() {
        "MERGED" => EstadoPr::Mesclado,
        "DECLINED" | "SUPERSEDED" => EstadoPr::Fechado,
        _ => EstadoPr::Aberto,
    }
}

fn para_pr(raw: &Value) -> InfoPr {
    let source = raw.get("source").unwrap_or(&Value::Null);
    let dest = raw.get("destination").unwrap_or(&Value::Null);
    InfoPr {
        numero: raw.get("id").and_then(Value::as_u64).unwrap_or(0),
        titulo: str_campo(raw, "title").unwrap_or_default(),
        estado: estado_pr(raw.get("state").and_then(Value::as_str)),
        origem: source
            .get("branch")
            .and_then(|b| str_campo(b, "name"))
            .unwrap_or_default(),
        destino: dest
            .get("branch")
            .and_then(|b| str_campo(b, "name"))
            .unwrap_or_default(),
        url: raw
            .get("links")
            .and_then(|l| l.get("html"))
            .and_then(|h| str_campo(h, "href"))
            .unwrap_or_default(),
        autor: raw
            .get("author")
            .and_then(|a| str_campo(a, "display_name"))
            .unwrap_or_default(),
        criado_em: str_campo(raw, "created_on").unwrap_or_default(),
        descricao: str_campo(raw, "description"),
        head_sha: source.get("commit").and_then(|c| str_campo(c, "hash")),
    }
}

fn para_commit(raw: &Value) -> InfoCommitPr {
    let author = raw.get("author").unwrap_or(&Value::Null);
    InfoCommitPr {
        hash: str_campo(raw, "hash").unwrap_or_default(),
        mensagem: str_campo(raw, "message")
            .map(|m| m.trim().to_string())
            .unwrap_or_default(),
        autor: author
            .get("user")
            .and_then(|u| str_campo(u, "display_name"))
            .or_else(|| str_campo(author, "raw"))
            .unwrap_or_default(),
        data: str_campo(raw, "date").unwrap_or_default(),
    }
}

fn para_comentario(raw: &Value) -> InfoComentario {
    let id = match raw.get("id") {
        Some(Value::Number(n)) => n.to_string(),
        Some(Value::String(s)) => s.clone(),
        _ => String::new(),
    };
    InfoComentario {
        id,
        autor: raw
            .get("user")
            .and_then(|u| str_campo(u, "display_name"))
            .unwrap_or_default(),
        texto: raw
            .get("content")
            .and_then(|c| str_campo(c, "raw"))
            .unwrap_or_default(),
        criado_em: str_campo(raw, "created_on").unwrap_or_default(),
        url: raw
            .get("links")
            .and_then(|l| l.get("html"))
            .and_then(|h| str_campo(h, "href")),
    }
}

/// Normaliza o estado de um pipeline ou step do Bitbucket.
pub fn mapear_estado_pipeline(raw_state: &Value) -> EstadoPipeline {
    let name = raw_state
        .get("name")
        .and_then(Value::as_str)
        .unwrap_or("")
        .to_uppercase();
    let result = raw_state
        .get("result")
        .and_then(|r| r.get("name"))
        .and_then(Value::as_str)
        .unwrap_or("")
        .to_uppercase();
    let stage = raw_state
        .get("stage")
        .and_then(|s| s.get("name"))
        .and_then(Value::as_str)
        .unwrap_or("")
        .to_uppercase();

    let de_resultado = |r: &str| match r {
        "SUCCESSFUL" => Some(EstadoPipeline::Sucesso),
        "FAILED" | "ERROR" => Some(EstadoPipeline::Falha),
        "STOPPED" | "EXPIRED" => Some(EstadoPipeline::Parado),
        _ => None,
    };

    match name.as_str() {
        "PENDING" => EstadoPipeline::Pendente,
        "IN_PROGRESS" | "RUNNING" => {
            if stage == "PAUSED" || stage == "HALTED" {
                EstadoPipeline::Parado
            } else {
                EstadoPipeline::Executando
            }
        }
        "PAUSED" | "HALTED" => EstadoPipeline::Parado,
        "COMPLETED" => de_resultado(&result).unwrap_or(EstadoPipeline::Parado),
        "SUCCESSFUL" => EstadoPipeline::Sucesso,
        "FAILED" | "ERROR" => EstadoPipeline::Falha,
        "STOPPED" | "EXPIRED" => EstadoPipeline::Parado,
        _ => de_resultado(&result).unwrap_or(EstadoPipeline::Pendente),
    }
}

fn bql_string(valor: &str) -> String {
    format!("\"{}\"", valor.replace('\\', "\\\\").replace('"', "\\\""))
}

fn mesmo_host(base: &str, link: &str, o_que: &str) -> ResultadoGit<String> {
    let a = Url::parse(base).map_err(|_| {
        ErroGit::remoto(
            "resposta_invalida",
            format!("O Bitbucket devolveu {o_que} inválido."),
            None,
            None,
        )
    })?;
    let b = a.join(link).map_err(|_| {
        ErroGit::remoto(
            "resposta_invalida",
            format!("O Bitbucket devolveu {o_que} inválido."),
            None,
            None,
        )
    })?;
    if b.scheme() != a.scheme() || b.host_str() != a.host_str() || b.port() != a.port() {
        return Err(ErroGit::remoto(
            "resposta_invalida",
            format!("O Bitbucket devolveu {o_que} para outro host; a chamada foi interrompida."),
            None,
            None,
        ));
    }
    Ok(b.to_string())
}

pub struct ClienteBitbucket<'a> {
    http: &'a ContextoHttp<'a>,
    referencia: &'a ReferenciaRemota,
    urls: &'a UrlsProvedores,
}

impl<'a> ClienteBitbucket<'a> {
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

    fn base(&self) -> String {
        format!(
            "{}/{}/{}",
            self.urls.bitbucket_api.trim_end_matches('/'),
            codificar_segmento(&self.referencia.dono),
            codificar_segmento(&self.referencia.slug)
        )
    }

    fn pr_base(&self, numero: u64) -> String {
        format!("{}/pullrequests/{numero}", self.base())
    }

    async fn get_json(&self, url: &str) -> ResultadoGit<Value> {
        let resp = garantir_ok(
            IdProvedor::Bitbucket,
            self.http
                .requisitar("GET", url, Vec::new(), None, false)
                .await?,
            |t| self.http.redigir(t),
        )?;
        analisar_json(&resp)
    }

    async fn get_seguindo(
        &self,
        url: &str,
        extras: Vec<(String, String)>,
    ) -> ResultadoGit<RespostaHttp> {
        let mut atual = url.to_string();
        for _ in 0..=MAX_REDIRECTS {
            let resp = self
                .http
                .requisitar("GET", &atual, extras.clone(), None, false)
                .await?;
            if (300..400).contains(&resp.status) {
                if let Some(loc) = resp.cabecalhos.get("location").filter(|l| !l.is_empty()) {
                    atual = mesmo_host(&atual, loc, "um redirecionamento")?;
                    continue;
                }
            }
            return garantir_ok(IdProvedor::Bitbucket, resp, |t| self.http.redigir(t));
        }
        Err(ErroGit::remoto(
            "resposta_invalida",
            "O Bitbucket redirecionou a chamada vezes demais.",
            None,
            None,
        ))
    }

    async fn paginar(
        &self,
        url_inicial: String,
        limite: usize,
        max_paginas: usize,
    ) -> ResultadoGit<ListaPaginada<Value>> {
        let mut itens = Vec::new();
        let mut atual = Some(url_inicial);
        let mut paginas = 0;
        let mut truncado = false;

        while let Some(url) = atual {
            if paginas >= max_paginas {
                truncado = true;
                break;
            }
            paginas += 1;
            let corpo = self.get_json(&url).await?;
            let proximo = corpo
                .get("next")
                .and_then(Value::as_str)
                .filter(|s| !s.is_empty())
                .map(str::to_string);
            if let Some(values) = corpo.get("values").and_then(Value::as_array) {
                for item in values {
                    if itens.len() < limite {
                        itens.push(item.clone());
                    } else {
                        truncado = true;
                    }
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
        self.criar_pr_com_fechar_origem(origem, destino, titulo, descricao, rascunho, false)
            .await
    }

    pub async fn criar_pr_com_fechar_origem(
        &self,
        origem: &str,
        destino: &str,
        titulo: &str,
        descricao: Option<&str>,
        rascunho: bool,
        fechar_origem: bool,
    ) -> ResultadoGit<InfoPr> {
        let mut body = Map::new();
        body.insert("title".to_string(), json!(titulo));
        body.insert("description".to_string(), json!(descricao.unwrap_or("")));
        body.insert(
            "source".to_string(),
            json!({ "branch": { "name": origem } }),
        );
        body.insert(
            "destination".to_string(),
            json!({ "branch": { "name": destino } }),
        );
        body.insert("close_source_branch".to_string(), json!(fechar_origem));
        if rascunho {
            body.insert("draft".to_string(), json!(true));
        }

        let resp = garantir_ok(
            IdProvedor::Bitbucket,
            self.http
                .requisitar(
                    "POST",
                    &format!("{}/pullrequests", self.base()),
                    Vec::new(),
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
        let states: &[&str] = match estado {
            "todos" => &["OPEN", "MERGED", "DECLINED", "SUPERSEDED"],
            "aberto" => &["OPEN"],
            "mesclado" => &["MERGED"],
            _ => &["DECLINED", "SUPERSEDED"],
        };
        let mut partes: Vec<String> = states.iter().map(|s| format!("state={s}")).collect();
        partes.push(format!("pagelen={}", limite.min(MAX_PAGELEN)));
        let mut filtros = Vec::new();
        if let Some(o) = origem.filter(|s| !s.is_empty()) {
            filtros.push(format!("source.branch.name={}", bql_string(o)));
        }
        if let Some(d) = destino.filter(|s| !s.is_empty()) {
            filtros.push(format!("destination.branch.name={}", bql_string(d)));
        }
        if !filtros.is_empty() {
            partes.push(format!("q={}", codificar_segmento(&filtros.join(" AND "))));
        }
        let url = format!("{}/pullrequests?{}", self.base(), partes.join("&"));
        let pag = self.paginar(url, limite, MAX_PAGINAS).await?;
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
        let pr = para_pr(&self.get_json(&self.pr_base(numero)).await?);

        let commits = if incluir.iter().any(|i| i == "commits") {
            let pag = self
                .paginar(
                    format!("{}/commits?pagelen={MAX_PAGELEN}", self.pr_base(numero)),
                    100,
                    MAX_PAGINAS,
                )
                .await?;
            Some(pag.itens.iter().map(para_commit).collect())
        } else {
            None
        };

        let (diff, diff_truncado) = if incluir.iter().any(|i| i == "diff") {
            let resp = self
                .get_seguindo(
                    &format!("{}/diff", self.pr_base(numero)),
                    vec![("Accept".to_string(), "text/plain".to_string())],
                )
                .await?;
            let (texto, trunc) = truncar_utf8(&resp.corpo, max_bytes_diff);
            (Some(texto), Some(trunc))
        } else {
            (None, None)
        };

        let comentarios = if incluir.iter().any(|i| i == "comentarios") {
            let pag = self
                .paginar(
                    format!("{}/comments?pagelen={MAX_PAGELEN}", self.pr_base(numero)),
                    100,
                    MAX_PAGINAS,
                )
                .await?;
            Some(
                pag.itens
                    .iter()
                    .filter(|c| c.get("deleted").and_then(Value::as_bool) != Some(true))
                    .map(para_comentario)
                    .collect(),
            )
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
            IdProvedor::Bitbucket,
            self.http
                .requisitar(
                    "POST",
                    &format!("{}/comments", self.pr_base(numero)),
                    Vec::new(),
                    Some(json!({ "content": { "raw": texto } }).to_string()),
                    false,
                )
                .await?,
            |t| self.http.redigir(t),
        )?;
        Ok(para_comentario(&analisar_json(&resp)?))
    }

    fn merge_de_pr(&self, numero: u64, raw: &Value) -> ResultadoMergePr {
        let pr = para_pr(raw);
        let estado = if raw.get("state").and_then(Value::as_str).is_none() {
            EstadoPr::Mesclado
        } else {
            pr.estado
        };
        ResultadoMergePr {
            numero: if pr.numero > 0 { pr.numero } else { numero },
            mesclado: estado == EstadoPr::Mesclado,
            estado,
            commit: raw.get("merge_commit").and_then(|m| str_campo(m, "hash")),
            url: if pr.url.is_empty() {
                None
            } else {
                Some(pr.url)
            },
        }
    }

    async fn aguardar_merge(
        &self,
        numero: u64,
        location: &str,
        url_inicial: &str,
    ) -> ResultadoGit<ResultadoMergePr> {
        let task_url = mesmo_host(url_inicial, location, "o endereço da tarefa de merge")?;
        let inicio = Instant::now();
        loop {
            if inicio.elapsed() >= MERGE_POLL_TIMEOUT {
                return Err(ErroGit::remoto(
                    "merge_em_andamento",
                    format!(
                        "O Bitbucket ainda não terminou o merge do PR #{numero} depois de {} s. O merge segue em andamento no Bitbucket; isso não é uma falha definitiva.",
                        MERGE_POLL_TIMEOUT.as_secs()
                    ),
                    Some(202),
                    Some(Value::String(format!(
                        "consulte o PR #{numero} com git_pr_obter"
                    ))),
                ));
            }
            let resp = self.get_seguindo(&task_url, Vec::new()).await?;
            let corpo = analisar_json(&resp)?;
            let task = corpo
                .get("task_status")
                .and_then(Value::as_str)
                .unwrap_or("")
                .to_uppercase();
            if task == "SUCCESS"
                || (task.is_empty() && corpo.get("state").and_then(Value::as_str) == Some("MERGED"))
            {
                if let Some(merged) = corpo.get("merge_result").filter(|v| v.is_object()) {
                    return Ok(self.merge_de_pr(numero, merged));
                }
                let pr_atual = self.get_json(&self.pr_base(numero)).await?;
                return Ok(self.merge_de_pr(numero, &pr_atual));
            }
            if !task.is_empty() && task != "PENDING" {
                let extra = mensagem_provedor(&resp.corpo)
                    .map(|m| format!(" Detalhe do Bitbucket: {}", self.http.redigir(&m)))
                    .unwrap_or_default();
                return Err(ErroGit::remoto(
                    "provedor_http_409",
                    format!(
                        "O Bitbucket não conseguiu mesclar o PR #{numero} (tarefa {task}).{extra}"
                    ),
                    Some(409),
                    None,
                ));
            }
            tokio::time::sleep(MERGE_POLL_INTERVAL).await;
        }
    }

    pub async fn mesclar_pr(
        &self,
        numero: u64,
        estrategia: EstrategiaMerge,
        mensagem: Option<&str>,
    ) -> ResultadoGit<ResultadoMergePr> {
        let strategy = match estrategia {
            EstrategiaMerge::Squash => "squash",
            EstrategiaMerge::FastForward => "fast_forward",
            EstrategiaMerge::Merge => "merge_commit",
        };
        let mut body = Map::new();
        body.insert("type".to_string(), json!("pullrequest"));
        body.insert("merge_strategy".to_string(), json!(strategy));
        body.insert("close_source_branch".to_string(), json!(false));
        if let Some(m) = mensagem.filter(|m| !m.is_empty()) {
            body.insert("message".to_string(), json!(m));
        }

        let url = format!("{}/merge", self.pr_base(numero));
        let resp = self
            .http
            .requisitar(
                "POST",
                &url,
                Vec::new(),
                Some(Value::Object(body).to_string()),
                false,
            )
            .await?;

        if resp.status == 202 {
            let loc = resp
                .cabecalhos
                .get("location")
                .filter(|s| !s.is_empty())
                .ok_or_else(|| {
                    ErroGit::remoto(
                        "resposta_invalida",
                        "O Bitbucket aceitou o merge (202) mas não informou onde acompanhar a tarefa.",
                        Some(202),
                        None,
                    )
                })?;
            return self.aguardar_merge(numero, loc, &url).await;
        }
        if resp.status == 555 {
            return Err(ErroGit::remoto(
                "provedor_http_555",
                format!("O Bitbucket demorou demais para mesclar o PR #{numero} (555). Confira o estado do PR antes de tentar de novo."),
                Some(555),
                Some(Value::String(format!(
                    "consulte o PR #{numero} com git_pr_obter"
                ))),
            ));
        }
        if resp.status == 409 {
            let extra = mensagem_provedor(&resp.corpo)
                .map(|m| format!(" Detalhe do Bitbucket: {}", self.http.redigir(&m)))
                .unwrap_or_default();
            return Err(ErroGit::remoto(
                "provedor_http_409",
                format!("O Bitbucket não pôde mesclar o PR #{numero} (409): há conflito, a branch de destino mudou ou o PR não está aberto.{extra}"),
                Some(409),
                Some(Value::String(
                    "resolva o conflito ou atualize o PR e tente de novo".to_string(),
                )),
            ));
        }

        let ok_resp = garantir_ok(IdProvedor::Bitbucket, resp, |t| self.http.redigir(t))?;
        Ok(self.merge_de_pr(numero, &analisar_json(&ok_resp)?))
    }

    pub async fn status_pipelines(
        &self,
        branch: Option<&str>,
        commit: Option<&str>,
        numero_pr: Option<u64>,
        limite: usize,
        incluir_steps: bool,
    ) -> ResultadoGit<ListaPaginada<InfoPipeline>> {
        let mut branch_efetiva = branch.map(str::to_string);
        if let Some(num) = numero_pr {
            let pr = para_pr(&self.get_json(&self.pr_base(num)).await?);
            if !pr.origem.is_empty() {
                branch_efetiva = Some(pr.origem);
            }
        }

        let mut filtros = Vec::new();
        if let Some(b) = branch_efetiva.as_deref().filter(|s| !s.is_empty()) {
            filtros.push(format!("target.ref_name={}", bql_string(b)));
        }
        if let Some(c) = commit.filter(|s| !s.is_empty()) {
            filtros.push(format!("target.commit.hash={}", bql_string(c)));
        }

        let tem_filtro = !filtros.is_empty();
        let pagelen = if tem_filtro {
            limite.clamp(20, 100)
        } else {
            limite.min(100)
        };
        let mut partes = vec!["sort=-created_on".to_string(), format!("pagelen={pagelen}")];
        if tem_filtro {
            partes.push(format!("q={}", codificar_segmento(&filtros.join(" AND "))));
        }

        let pag = self
            .paginar(
                format!("{}/pipelines/?{}", self.base(), partes.join("&")),
                100,
                if tem_filtro { 2 } else { 1 },
            )
            .await?;

        let filtrados: Vec<&Value> = pag
            .itens
            .iter()
            .filter(|pipe| {
                let target = pipe.get("target").unwrap_or(&Value::Null);
                let ref_nome =
                    str_campo(target, "ref_name").or_else(|| str_campo(target, "source"));
                if let Some(b) = branch_efetiva.as_deref().filter(|s| !s.is_empty()) {
                    if ref_nome.as_deref() != Some(b) {
                        return false;
                    }
                }
                if let Some(c) = commit.filter(|s| !s.is_empty()) {
                    let hash = target.get("commit").and_then(|co| str_campo(co, "hash"));
                    match hash {
                        Some(h) if h.starts_with(c) || c.starts_with(&h) => {}
                        _ => return false,
                    }
                }
                true
            })
            .collect();

        let truncado = pag.truncado || filtrados.len() > limite;
        let escolhidos = &filtrados[..filtrados.len().min(limite)];

        let mut itens = Vec::with_capacity(escolhidos.len());
        for pipe in escolhidos {
            let target = pipe.get("target").unwrap_or(&Value::Null);
            let uuid = str_campo(pipe, "uuid").unwrap_or_default();
            let mut steps = Vec::new();
            if incluir_steps && !uuid.is_empty() {
                let pag_steps = self
                    .paginar(
                        format!(
                            "{}/pipelines/{}/steps/",
                            self.base(),
                            codificar_segmento(&uuid)
                        ),
                        100,
                        2,
                    )
                    .await?;
                for st in &pag_steps.itens {
                    steps.push(StepPipeline {
                        nome: str_campo(st, "name").unwrap_or_default(),
                        estado: mapear_estado_pipeline(st.get("state").unwrap_or(&Value::Null)),
                    });
                }
            }
            let build_num = pipe.get("build_number").and_then(Value::as_u64);
            let url = build_num
                .map(|n| {
                    format!(
                        "{}/{}/{}/pipelines/results/{n}",
                        self.urls.bitbucket_web.trim_end_matches('/'),
                        codificar_segmento(&self.referencia.dono),
                        codificar_segmento(&self.referencia.slug)
                    )
                })
                .unwrap_or_default();

            itens.push(InfoPipeline {
                id: uuid,
                estado: mapear_estado_pipeline(pipe.get("state").unwrap_or(&Value::Null)),
                branch: str_campo(target, "ref_name")
                    .or_else(|| str_campo(target, "source"))
                    .unwrap_or_default(),
                commit: target
                    .get("commit")
                    .and_then(|c| str_campo(c, "hash"))
                    .unwrap_or_default(),
                url,
                criado_em: str_campo(pipe, "created_on").unwrap_or_default(),
                steps,
            });
        }

        Ok(ListaPaginada { itens, truncado })
    }
}
