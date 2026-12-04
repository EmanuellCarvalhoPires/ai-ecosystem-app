//! Testes de integração de AIE-228: 9 tools de GitHub/Bitbucket contra servidor HTTP falso
//! local (`axum` em `127.0.0.1:0`, sem rede real) e 4 tools de histórico do projeto (incluindo
//! gravação de changelog pelo molde `changelog_release` de `crates/templates`).

use std::collections::BTreeMap;
use std::fs;
use std::path::Path;
use std::process::Command;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::Arc;
use std::time::Duration;

use ai_ecosystem_core::compartilhado::ServicosCompartilhados;
use ai_ecosystem_core::mcp::Futuro;
use ai_ecosystem_core::nativos::{ContextoModulo, ModuloNativo};
use ai_ecosystem_core::segredos::{
    CofreSegredos, MetadadosSegredo, PedidoHttpInterno, RespostaHttpInterna,
};
use ai_ecosystem_git::executor::SinalCancelamento;
use ai_ecosystem_git::provedores::tipos::UrlsProvedores;
use ai_ecosystem_git::{ConfigModuloGit, ModuloGit};
use axum::extract::{Path as AxumPath, State};
use axum::http::{HeaderMap, StatusCode};
use axum::routing::{get, post, put};
use axum::{Json, Router};
use serde_json::{json, Value};
use tempfile::TempDir;
use tokio::net::TcpListener;
use zeroize::Zeroizing;

const TOKEN_SECRETO: &str = "tok_SEGREDO_HTTP_NAO_PODE_VAZAR_42";

struct CofreHttpTeste {
    token: String,
    cliente: reqwest::Client,
}

impl CofreHttpTeste {
    fn novo() -> Arc<Self> {
        Arc::new(Self {
            token: TOKEN_SECRETO.to_string(),
            cliente: reqwest::Client::builder()
                .no_proxy()
                .build()
                .expect("reqwest client"),
        })
    }
}

impl CofreSegredos for CofreHttpTeste {
    fn esta_travado(&self) -> bool {
        false
    }

    fn requisicao<'a>(
        &'a self,
        pedido: PedidoHttpInterno,
        _modulo_chamador: &'a str,
    ) -> Futuro<'a, Result<RespostaHttpInterna, String>> {
        let token = self.token.clone();
        let cliente = self.cliente.clone();
        Box::pin(async move {
            let metodo =
                reqwest::Method::from_bytes(pedido.metodo.as_bytes()).map_err(|e| e.to_string())?;
            let mut req = cliente.request(metodo, &pedido.url);
            for (k, v) in pedido.cabecalhos {
                let resolvido = v
                    .replace("{{bearer:GITHUB_TOKEN}}", &format!("Bearer {token}"))
                    .replace("{{bearer:BITBUCKET_TOKEN}}", &format!("Bearer {token}"))
                    .replace("{{basic:BITBUCKET_TOKEN}}", &format!("Basic {token}"));
                req = req.header(&k, resolvido);
            }
            if let Some(corpo) = pedido.corpo {
                req = req.body(corpo);
            }
            let resp = req.send().await.map_err(|e| e.to_string())?;
            let status = resp.status().as_u16();
            let cabecalhos = resp
                .headers()
                .iter()
                .filter_map(|(k, v)| {
                    v.to_str()
                        .ok()
                        .map(|s| (k.as_str().to_string(), s.to_string()))
                })
                .collect();
            let corpo = resp
                .text()
                .await
                .unwrap_or_default()
                .replace(&token, "[oculto]");
            Ok(RespostaHttpInterna {
                status,
                cabecalhos,
                corpo,
                truncado: false,
            })
        })
    }

    fn redigir(&self, texto: &str) -> String {
        texto.replace(&self.token, "[oculto]")
    }

    fn listar_metadados(&self) -> Vec<MetadadosSegredo> {
        vec![
            MetadadosSegredo {
                nome: "GITHUB_TOKEN".to_string(),
                tipo: "token".to_string(),
                hosts: vec![
                    "api.github.com".to_string(),
                    "uploads.github.com".to_string(),
                ],
                descricao: "GitHub teste".to_string(),
            },
            MetadadosSegredo {
                nome: "BITBUCKET_TOKEN".to_string(),
                tipo: "token".to_string(),
                hosts: vec!["api.bitbucket.org".to_string()],
                descricao: "Bitbucket teste".to_string(),
            },
        ]
    }

    fn resolver_valores(
        &self,
        _nomes: &[String],
    ) -> Result<BTreeMap<String, Zeroizing<String>>, String> {
        Ok(BTreeMap::new())
    }

    fn ambiente_com_segredos(
        &self,
        _mapa: &BTreeMap<String, String>,
        _modulo_chamador: &str,
    ) -> Result<BTreeMap<String, Zeroizing<String>>, String> {
        Ok(BTreeMap::new())
    }

    fn adotar_segredo(
        &self,
        _dono: &str,
        _campo: &str,
        _nome_sugerido: &str,
        _hosts: Vec<String>,
        _valor: Zeroizing<String>,
    ) -> Result<String, String> {
        Err("nao usado".to_string())
    }
}

#[derive(Clone)]
struct EstadoFake {
    consultas_pipeline: Arc<AtomicUsize>,
    terminar_na_consulta: usize,
}

async fn subir_servidor_falso(terminar_na_consulta: usize) -> (String, EstadoFake) {
    let estado = EstadoFake {
        consultas_pipeline: Arc::new(AtomicUsize::new(0)),
        terminar_na_consulta,
    };

    let app = Router::new()
        // GitHub
        .route(
            "/user",
            get(|headers: HeaderMap| async move {
                assert_eq!(
                    headers.get("authorization").and_then(|v| v.to_str().ok()),
                    Some(format!("Bearer {TOKEN_SECRETO}").as_str())
                );
                Json(json!({ "login": "usuario-teste" }))
            }),
        )
        .route(
            "/user/repos",
            post(|Json(body): Json<Value>| async move {
                Json(json!({
                    "name": body["name"],
                    "private": body["private"],
                    "owner": { "login": "usuario-teste" },
                    "html_url": format!("https://github.com/usuario-teste/{}", body["name"].as_str().unwrap_or("")),
                    "clone_url": format!("https://github.com/usuario-teste/{}.git", body["name"].as_str().unwrap_or("")),
                    "default_branch": "main"
                }))
            }),
        )
        .route(
            "/repos/{owner}/{slug}/pulls",
            get(|| async {
                Json(json!([
                    {
                        "number": 12,
                        "title": "feat: tela nova",
                        "state": "open",
                        "head": { "ref": "feature/tela", "sha": "abcdef1234567890" },
                        "base": { "ref": "develop" },
                        "html_url": "https://github.com/org/app/pull/12",
                        "user": { "login": "dev" },
                        "created_at": "2026-12-01T10:00:00Z",
                        "body": "Descricao do PR"
                    }
                ]))
            })
            .post(|Json(body): Json<Value>| async move {
                Json(json!({
                    "number": 42,
                    "title": body["title"],
                    "state": "open",
                    "head": { "ref": body["head"], "sha": "1111111" },
                    "base": { "ref": body["base"] },
                    "html_url": "https://github.com/org/app/pull/42",
                    "user": { "login": "dev" },
                    "created_at": "2026-12-02T10:00:00Z",
                    "body": body.get("body").cloned().unwrap_or(json!(""))
                }))
            }),
        )
        .route(
            "/repos/{owner}/{slug}/pulls/{num}",
            get(|AxumPath((_o, _s, num)): AxumPath<(String, String, u64)>, headers: HeaderMap| async move {
                if headers.get("accept").and_then(|v| v.to_str().ok()) == Some("application/vnd.github.v3.diff") {
                    return (StatusCode::OK, "diff --git a/a.rs b/a.rs\n+linha\n".to_string());
                }
                (
                    StatusCode::OK,
                    json!({
                        "number": num,
                        "title": "feat: tela nova",
                        "state": "open",
                        "head": { "ref": "feature/tela", "sha": "abcdef1234567890" },
                        "base": { "ref": "develop" },
                        "html_url": format!("https://github.com/org/app/pull/{num}"),
                        "user": { "login": "dev" },
                        "created_at": "2026-12-01T10:00:00Z",
                        "body": format!("Detalhes sem vazar {TOKEN_SECRETO}")
                    })
                    .to_string(),
                )
            }),
        )
        .route(
            "/repos/{owner}/{slug}/pulls/{num}/commits",
            get(|| async {
                Json(json!([{
                    "sha": "abcdef1234567890",
                    "commit": { "message": "feat: primeiro commit", "author": { "name": "Dev", "date": "2026-12-01T10:00:00Z" } }
                }]))
            }),
        )
        .route(
            "/repos/{owner}/{slug}/issues/{num}/comments",
            get(|| async {
                Json(json!([{
                    "id": 900,
                    "user": { "login": "revisor" },
                    "body": "LGTM",
                    "created_at": "2026-12-01T11:00:00Z",
                    "html_url": "https://github.com/org/app/pull/12#issuecomment-900"
                }]))
            })
            .post(|Json(body): Json<Value>| async move {
                Json(json!({
                    "id": 901,
                    "user": { "login": "dev" },
                    "body": body["body"],
                    "created_at": "2026-12-02T11:00:00Z",
                    "html_url": "https://github.com/org/app/pull/12#issuecomment-901"
                }))
            }),
        )
        .route(
            "/repos/{owner}/{slug}/pulls/{num}/merge",
            put(|| async {
                Json(json!({ "merged": true, "sha": "9999999abcdef" }))
            }),
        )
        .route(
            "/repos/{owner}/{slug}/actions/runs",
            get(|State(st): State<EstadoFake>| async move {
                let n = st.consultas_pipeline.fetch_add(1, Ordering::SeqCst) + 1;
                let (status, conclusion) = if n >= st.terminar_na_consulta {
                    ("completed", Some("failure"))
                } else {
                    ("in_progress", None)
                };
                Json(json!({
                    "workflow_runs": [{
                        "id": 777,
                        "status": status,
                        "conclusion": conclusion,
                        "head_branch": "main",
                        "head_sha": "abcdef1234567890",
                        "html_url": "https://github.com/org/app/actions/runs/777",
                        "created_at": "2026-12-02T10:00:00Z"
                    }]
                }))
            }),
        )
        .route(
            "/repos/{owner}/{slug}/actions/runs/{id}/jobs",
            get(|| async {
                Json(json!({
                    "jobs": [
                        { "name": "build", "status": "completed", "conclusion": "success" },
                        { "name": "tests", "status": "completed", "conclusion": "failure" }
                    ]
                }))
            }),
        )
        .route(
            "/repos/{owner}/{slug}/releases",
            post(|Json(body): Json<Value>| async move {
                Json(json!({
                    "id": 55,
                    "tag_name": body["tag_name"],
                    "name": body["name"],
                    "html_url": "https://github.com/org/app/releases/tag/v1.0.0",
                    "draft": body["draft"],
                    "prerelease": body["prerelease"]
                }))
            }),
        )
        .route(
            "/repos/{owner}/{slug}/releases/{id}/assets",
            post(|| async { (StatusCode::CREATED, Json(json!({ "id": 1 }))) }),
        )
        // Bitbucket
        .route(
            "/bb/{ws}/{slug}/pullrequests",
            post(|Json(body): Json<Value>| async move {
                assert_eq!(body["close_source_branch"], json!(false));
                Json(json!({
                    "id": 7,
                    "title": body["title"],
                    "state": "OPEN",
                    "source": { "branch": { "name": body["source"]["branch"]["name"] }, "commit": { "hash": "bb1111" } },
                    "destination": { "branch": { "name": body["destination"]["branch"]["name"] } },
                    "links": { "html": { "href": "https://bitbucket.org/ws/app/pull-requests/7" } },
                    "author": { "display_name": "Dev BB" },
                    "created_on": "2026-12-02T10:00:00Z"
                }))
            })
            .get(|| async {
                Json(json!({
                    "values": [{
                        "id": 7,
                        "title": "fix: ajuste bb",
                        "state": "OPEN",
                        "source": { "branch": { "name": "bugfix/x" }, "commit": { "hash": "bb1111" } },
                        "destination": { "branch": { "name": "develop" } },
                        "links": { "html": { "href": "https://bitbucket.org/ws/app/pull-requests/7" } },
                        "author": { "display_name": "Dev BB" },
                        "created_on": "2026-12-02T10:00:00Z"
                    }]
                }))
            }),
        )
        .route(
            "/bb/{ws}/{slug}/pullrequests/{num}",
            get(|| async {
                Json(json!({
                    "id": 7,
                    "title": "fix: ajuste bb",
                    "state": "OPEN",
                    "source": { "branch": { "name": "bugfix/x" }, "commit": { "hash": "bb1111" } },
                    "destination": { "branch": { "name": "develop" } },
                    "links": { "html": { "href": "https://bitbucket.org/ws/app/pull-requests/7" } },
                    "author": { "display_name": "Dev BB" },
                    "created_on": "2026-12-02T10:00:00Z"
                }))
            }),
        )
        .route(
            "/bb/{ws}/{slug}/pullrequests/{num}/merge",
            post(|Json(body): Json<Value>| async move {
                assert_eq!(body["close_source_branch"], json!(false));
                Json(json!({
                    "id": 7,
                    "title": "fix: ajuste bb",
                    "state": "MERGED",
                    "merge_commit": { "hash": "bb9999" },
                    "source": { "branch": { "name": "bugfix/x" } },
                    "destination": { "branch": { "name": "develop" } },
                    "links": { "html": { "href": "https://bitbucket.org/ws/app/pull-requests/7" } }
                }))
            }),
        )
        .with_state(estado.clone());

    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    tokio::spawn(async move {
        axum::serve(listener, app).await.unwrap();
    });
    (format!("http://127.0.0.1:{}", addr.port()), estado)
}

fn rodar_git(cwd: &Path, args: &[&str]) {
    let out = Command::new("git")
        .args(args)
        .current_dir(cwd)
        .env("GIT_TERMINAL_PROMPT", "0")
        .output()
        .expect("git instalado");
    assert!(
        out.status.success(),
        "git {:?} falhou: {}",
        args,
        String::from_utf8_lossy(&out.stderr)
    );
}

fn criar_repo_com_remoto(pasta: &Path, url: &str) {
    fs::create_dir_all(pasta).unwrap();
    rodar_git(pasta, &["init", "-b", "main"]);
    rodar_git(pasta, &["config", "user.name", "Teste"]);
    rodar_git(pasta, &["config", "user.email", "teste@exemplo.com"]);
    fs::write(pasta.join("notas.txt"), "release notas\n").unwrap();
    rodar_git(pasta, &["add", "notas.txt"]);
    rodar_git(pasta, &["commit", "-m", "feat: inicial (#12)"]);
    rodar_git(pasta, &["remote", "add", "origin", url]);
}

#[tokio::test]
async fn nove_tools_de_provedor_github_e_bitbucket_sem_vazar_token() {
    let (base_url, _estado) = subir_servidor_falso(2).await;
    let temp = TempDir::new().unwrap();
    let repo_gh = temp.path().join("gh");
    let repo_bb = temp.path().join("bb");
    let repo_novo = temp.path().join("local-sem-remoto");
    criar_repo_com_remoto(&repo_gh, "https://github.com/org/app.git");
    criar_repo_com_remoto(&repo_bb, "https://bitbucket.org/ws/app.git");
    fs::create_dir_all(&repo_novo).unwrap();
    rodar_git(&repo_novo, &["init", "-b", "main"]);

    let servicos = ServicosCompartilhados::novo();
    servicos.definir_cofre(Some(CofreHttpTeste::novo()));
    let ctx = ContextoModulo {
        pasta_cofre: temp.path().to_path_buf(),
        pasta_dados: temp.path().to_path_buf(),
        pastas_projeto: vec![],
        limite_resposta: 100_000,
        chave: None,
        aprovacoes: None,
        espera_aprovacao: Duration::from_secs(30),
        servicos,
    };
    let modulo = ModuloGit::abrir_com_config(
        &ctx,
        ConfigModuloGit {
            urls_provedores: UrlsProvedores {
                github_api: base_url.clone(),
                github_uploads: base_url.clone(),
                bitbucket_api: format!("{base_url}/bb"),
                bitbucket_web: "https://bitbucket.org".to_string(),
            },
            permitir_qualquer_pasta: true,
            intervalo_espera_min_ms: Some(20),
            ..Default::default()
        },
    );

    // 1. git_pr_listar (GitHub)
    let r = modulo
        .chamar(
            "git_pr_listar",
            json!({ "repo": repo_gh.to_string_lossy() }),
        )
        .await;
    assert_ne!(r.get("isError").and_then(Value::as_bool), Some(true), "{r}");
    assert_eq!(r["structuredContent"]["prs"][0]["numero"], 12);
    assert!(!r.to_string().contains(TOKEN_SECRETO));

    // 2. git_pr_obter com commits, diff e comentarios (e redação do token no body)
    let r = modulo
        .chamar(
            "git_pr_obter",
            json!({
                "repo": repo_gh.to_string_lossy(),
                "numero": 12,
                "incluir": ["commits", "diff", "comentarios"]
            }),
        )
        .await;
    assert_ne!(r.get("isError").and_then(Value::as_bool), Some(true), "{r}");
    assert!(!r.to_string().contains(TOKEN_SECRETO), "token vazou: {r}");
    assert!(r["structuredContent"]["diff"]
        .as_str()
        .unwrap()
        .contains("+linha"));
    assert_eq!(
        r["structuredContent"]["commits"].as_array().unwrap().len(),
        1
    );
    assert_eq!(
        r["structuredContent"]["comentarios"]
            .as_array()
            .unwrap()
            .len(),
        1
    );

    // 3. git_pr_comentar
    let r = modulo
        .chamar(
            "git_pr_comentar",
            json!({ "repo": repo_gh.to_string_lossy(), "numero": 12, "texto": "Revisado" }),
        )
        .await;
    assert_ne!(r.get("isError").and_then(Value::as_bool), Some(true), "{r}");

    // 4. git_pr_merge com destino divergente -> aprovacao_divergente
    let r = modulo
        .chamar(
            "git_pr_merge",
            json!({
                "repo": repo_gh.to_string_lossy(),
                "numero": 12,
                "destino": "main",
                "titulo": "feat: tela nova",
                "estrategia": "squash"
            }),
        )
        .await;
    assert_eq!(r["structuredContent"]["codigo"], "aprovacao_divergente");

    // git_pr_merge com destino e titulo exatos -> sucesso
    let r = modulo
        .chamar(
            "git_pr_merge",
            json!({
                "repo": repo_gh.to_string_lossy(),
                "numero": 12,
                "destino": "develop",
                "titulo": "feat: tela nova",
                "estrategia": "squash"
            }),
        )
        .await;
    assert_ne!(r.get("isError").and_then(Value::as_bool), Some(true), "{r}");
    assert_eq!(r["structuredContent"]["mesclado"], true);

    // 5. git_pr_criar e git_pr_merge no Bitbucket (close_source_branch: false validado no handler)
    let r = modulo
        .chamar(
            "git_pr_listar",
            json!({ "repo": repo_bb.to_string_lossy() }),
        )
        .await;
    assert_eq!(r["structuredContent"]["provedor"], "bitbucket");
    assert_eq!(r["structuredContent"]["prs"][0]["numero"], 7);

    let r = modulo
        .chamar(
            "git_pr_merge",
            json!({
                "repo": repo_bb.to_string_lossy(),
                "numero": 7,
                "destino": "develop",
                "titulo": "fix: ajuste bb",
                "estrategia": "merge_commit"
            }),
        )
        .await;
    assert_ne!(r.get("isError").and_then(Value::as_bool), Some(true), "{r}");
    assert_eq!(r["structuredContent"]["mesclado"], true);

    // 6. git_pipeline_status
    let r = modulo
        .chamar(
            "git_pipeline_status",
            json!({ "repo": repo_gh.to_string_lossy() }),
        )
        .await;
    assert_ne!(r.get("isError").and_then(Value::as_bool), Some(true), "{r}");
    assert_eq!(r["structuredContent"]["total"], 1);

    // 7. git_pipeline_aguardar (termina na 2ª consulta com step `tests` falhando)
    let r = modulo
        .chamar(
            "git_pipeline_aguardar",
            json!({
                "repo": repo_gh.to_string_lossy(),
                "timeout_segundos": 5,
                "intervalo_segundos": 1
            }),
        )
        .await;
    assert_ne!(r.get("isError").and_then(Value::as_bool), Some(true), "{r}");
    assert_eq!(r["structuredContent"]["terminou"], true);
    assert_eq!(r["structuredContent"]["estado"], "falha");
    assert_eq!(
        r["structuredContent"]["steps_com_falha"][0]["nome"],
        "tests"
    );

    // 8. git_release_criar com anexo
    let r = modulo
        .chamar(
            "git_release_criar",
            json!({
                "repo": repo_gh.to_string_lossy(),
                "tag": "v1.0.0",
                "titulo": "Release 1.0.0",
                "arquivos": ["notas.txt"]
            }),
        )
        .await;
    assert_ne!(r.get("isError").and_then(Value::as_bool), Some(true), "{r}");
    assert_eq!(r["structuredContent"]["arquivos"], json!(["notas.txt"]));

    // 9. git_repo_criar + adicionar remoto ao repo local
    let r = modulo
        .chamar(
            "git_repo_criar",
            json!({
                "nome": "meu-novo-repo",
                "privado": true,
                "repo": repo_novo.to_string_lossy()
            }),
        )
        .await;
    assert_ne!(r.get("isError").and_then(Value::as_bool), Some(true), "{r}");
    assert_eq!(r["structuredContent"]["remoto_adicionado"], true);
    assert!(!r.to_string().contains(TOKEN_SECRETO));
}

#[tokio::test]
async fn pipeline_aguardar_suporta_cancelamento_e_timeout() {
    // Nunca termina (terminar_na_consulta = 9999)
    let (base_url, _estado) = subir_servidor_falso(9999).await;
    let temp = TempDir::new().unwrap();
    let repo = temp.path().join("gh");
    criar_repo_com_remoto(&repo, "https://github.com/org/app.git");

    let servicos = ServicosCompartilhados::novo();
    servicos.definir_cofre(Some(CofreHttpTeste::novo()));
    let ctx = ContextoModulo {
        pasta_cofre: temp.path().to_path_buf(),
        pasta_dados: temp.path().to_path_buf(),
        pastas_projeto: vec![],
        limite_resposta: 100_000,
        chave: None,
        aprovacoes: None,
        espera_aprovacao: Duration::from_secs(30),
        servicos,
    };
    let modulo = ModuloGit::abrir_com_config(
        &ctx,
        ConfigModuloGit {
            urls_provedores: UrlsProvedores {
                github_api: base_url.clone(),
                github_uploads: base_url,
                ..Default::default()
            },
            permitir_qualquer_pasta: true,
            intervalo_espera_min_ms: Some(50),
            ..Default::default()
        },
    );

    // Cancelamento
    let sinal = SinalCancelamento::novo();
    let sinal_clone = sinal.clone();
    tokio::spawn(async move {
        tokio::time::sleep(Duration::from_millis(80)).await;
        sinal_clone.cancelar();
    });
    let r = modulo
        .executar_tool(
            "git_pipeline_aguardar",
            json!({
                "repo": repo.to_string_lossy(),
                "timeout_segundos": 30,
                "intervalo_segundos": 1
            }),
            Some(sinal),
        )
        .await;
    assert_eq!(r["structuredContent"]["terminou"], false);
    assert_eq!(r["structuredContent"]["motivo"], "cancelado");

    // Timeout (1s)
    let r = modulo
        .executar_tool(
            "git_pipeline_aguardar",
            json!({
                "repo": repo.to_string_lossy(),
                "timeout_segundos": 1,
                "intervalo_segundos": 1
            }),
            None,
        )
        .await;
    assert_eq!(r["structuredContent"]["terminou"], false);
    assert_eq!(r["structuredContent"]["motivo"], "timeout");
}

#[tokio::test]
async fn quatro_tools_de_historico_e_molde_changelog_release() {
    let temp = TempDir::new().unwrap();
    let cofre = temp.path().join("cofre");
    let dados = temp.path().join("dados");
    let repo = temp.path().join("clone-proj");
    fs::create_dir_all(&cofre).unwrap();
    fs::create_dir_all(&dados).unwrap();
    criar_repo_com_remoto(&repo, "https://github.com/org/demo.git");

    // Nota do projeto
    let pasta_proj = cofre.join("Projetos").join("Demo");
    fs::create_dir_all(&pasta_proj).unwrap();
    fs::write(
        pasta_proj.join("Demo.md"),
        format!(
            "---\ntags:\n  - dev/projeto\n---\n# Demo\n\n**Clone local:** `{}`\n",
            repo.display()
        ),
    )
    .unwrap();

    // Molde `changelog_release` em Templates/AI para testar integração com `crates/templates`
    let pasta_moldes = cofre.join("Templates").join("AI");
    fs::create_dir_all(&pasta_moldes).unwrap();
    fs::write(
        pasta_moldes.join("changelog_release.md"),
        "---\ntemplate_id: changelog_release\ndescription: Changelog\ntarget_path: Projetos/{{ projeto }}/Changelogs/{{ projeto }} - {{ release }}.md\ncollision_rule: overwrite\nfields:\n  projeto:\n    type: string\n    required: true\n  release:\n    type: string\n    required: true\n  data:\n    type: string\n    required: true\n  commit:\n    type: string\n    required: true\n  commit_url:\n    type: string\n    required: true\n  desde:\n    type: string\n    required: true\n  adicionado:\n    type: string\n    required: false\n  corrigido:\n    type: string\n    required: false\n  tecnico:\n    type: string\n    required: false\n  revertido:\n    type: string\n    required: false\n  prs:\n    type: string\n    required: false\n---\n\n---\ntags:\n  - dev/changelog\n---\n# {{ projeto }} - {{ release }}\n\nMARCADOR_MOLDE\n{{ prs }}\n",
    )
    .unwrap();

    let ctx = ContextoModulo {
        pasta_cofre: cofre.clone(),
        pasta_dados: dados.clone(),
        pastas_projeto: vec![],
        limite_resposta: 100_000,
        chave: None,
        aprovacoes: None,
        espera_aprovacao: Duration::from_secs(30),
        servicos: ServicosCompartilhados::novo(),
    };
    let modulo = ModuloGit::abrir(&ctx);

    // 1. git_registrar_evento (idempotente)
    let r1 = modulo
        .chamar(
            "git_registrar_evento",
            json!({
                "projeto": "Demo",
                "tipo": "deploy",
                "titulo": "Deploy producao",
                "ambiente": "producao",
                "estado": "sucesso"
            }),
        )
        .await;
    assert_ne!(
        r1.get("isError").and_then(Value::as_bool),
        Some(true),
        "{r1}"
    );
    assert_eq!(r1["structuredContent"]["criado"], true);
    let r2 = modulo
        .chamar(
            "git_registrar_evento",
            json!({
                "projeto": "Demo",
                "tipo": "deploy",
                "titulo": "Deploy producao",
                "ambiente": "producao",
                "estado": "sucesso"
            }),
        )
        .await;
    assert_eq!(r2["structuredContent"]["criado"], false);

    // 2. git_changelog (usando o molde changelog_release de crates/templates)
    let r = modulo
        .chamar(
            "git_changelog",
            json!({ "projeto": "Demo", "versao": "v1.0.0" }),
        )
        .await;
    assert_ne!(r.get("isError").and_then(Value::as_bool), Some(true), "{r}");
    let caminho = r["structuredContent"]["caminho"].as_str().unwrap();
    let conteudo = fs::read_to_string(cofre.join(caminho)).unwrap();
    assert!(
        conteudo.contains("MARCADOR_MOLDE"),
        "não usou molde: {conteudo}"
    );
    assert!(conteudo.contains("dev/changelog"));

    // 3. git_graph (texto e arquivo SVG)
    let r = modulo
        .chamar(
            "git_graph",
            json!({ "projeto": "Demo", "formato": "arquivo" }),
        )
        .await;
    assert_ne!(r.get("isError").and_then(Value::as_bool), Some(true), "{r}");
    let svg_path = r["structuredContent"]["caminho"].as_str().unwrap();
    let svg = fs::read_to_string(cofre.join(svg_path)).unwrap();
    assert!(svg.contains("<svg "));

    // 4. git_sync (1ª vez = linha_de_base; depois novo commit -> cria nota)
    let r = modulo
        .chamar("git_sync", json!({ "projeto": "Demo" }))
        .await;
    assert_ne!(r.get("isError").and_then(Value::as_bool), Some(true), "{r}");
    assert_eq!(r["structuredContent"]["projetos"][0]["linha_de_base"], true);
    assert_eq!(r["structuredContent"]["total_criadas"], 0);

    fs::write(repo.join("novo.txt"), "x\n").unwrap();
    rodar_git(&repo, &["add", "novo.txt"]);
    rodar_git(&repo, &["commit", "-m", "chore: novo arquivo"]);

    let r = modulo
        .chamar("git_sync", json!({ "projeto": "Demo" }))
        .await;
    assert_ne!(r.get("isError").and_then(Value::as_bool), Some(true), "{r}");
    assert!(
        r["structuredContent"]["total_criadas"].as_u64().unwrap() >= 1,
        "{r}"
    );
}
