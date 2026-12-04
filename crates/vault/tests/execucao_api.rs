//! Testes de integracao para execucao nativa de tools de API e dicas (`vault_tool_hint` / `via_tool`).
//!
//! Todos os testes criam pacote `.db` e nota de instancia em pasta temporaria e falam apenas com
//! um servidor axum local em `127.0.0.1`. Nunca escrevem em `Cofre`.

use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::fs;
use std::net::SocketAddr;
use std::path::Path;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};

use ai_ecosystem_core::mcp::Futuro;
use ai_ecosystem_vault::catalogo_api::CatalogoApi;
use ai_ecosystem_vault::execucao_api::executar_tool_api;
use ai_ecosystem_vault::http::{executar_http_request, Aprovador};
use ai_ecosystem_vault::modelo::{Aprovacao, Segredo, TipoSegredo, ValorSecreto};
use axum::extract::{Path as AxumPath, Query, State};
use axum::http::{header, HeaderMap, Uri};
use axum::response::IntoResponse;
use axum::routing::{get, post};
use axum::Router;
use rusqlite::Connection;
use serde_json::{json, Value};
use tempfile::TempDir;

const SEGREDO_BEARER: &str = "token-secreto-teste-execucao-api-123456";
const SEGREDO_EXTRA: &str = "segredo-extra-instancia-nao-enviado-999";

#[derive(Default)]
struct EstadoServidor {
    chamadas: Mutex<Vec<String>>,
    auths: Mutex<Vec<String>>,
}

type Compartilhado = Arc<EstadoServidor>;

struct ServidorTeste {
    porta: u16,
    estado: Compartilhado,
}

impl ServidorTeste {
    fn url(&self, caminho: &str) -> String {
        format!("http://127.0.0.1:{}{}", self.porta, caminho)
    }

    fn host(&self) -> String {
        format!("127.0.0.1:{}", self.porta)
    }

    fn chamadas(&self) -> Vec<String> {
        self.estado.chamadas.lock().unwrap().clone()
    }

    fn auths(&self) -> Vec<String> {
        self.estado.auths.lock().unwrap().clone()
    }
}

fn registrar_chamada(estado: &Compartilhado, uri: &Uri, headers: &HeaderMap) -> String {
    let completo = uri
        .path_and_query()
        .map(|pq| pq.as_str().to_string())
        .unwrap_or_else(|| uri.path().to_string());
    let auth = headers
        .get(header::AUTHORIZATION)
        .and_then(|v| v.to_str().ok())
        .unwrap_or("")
        .to_string();
    estado.chamadas.lock().unwrap().push(completo);
    estado.auths.lock().unwrap().push(auth.clone());
    auth
}

async fn rota_get_item(
    State(estado): State<Compartilhado>,
    AxumPath(item_id): AxumPath<String>,
    Query(query): Query<HashMap<String, String>>,
    uri: Uri,
    headers: HeaderMap,
) -> impl IntoResponse {
    let auth = registrar_chamada(&estado, &uri, &headers);
    let corpo = json!({
        "id": item_id,
        "fields": query.get("fields").cloned(),
        "echoAuth": auth,
        "extra": { "keep": "ok", "drop": "nao-usado" },
        "padding": "x".repeat(120)
    });
    (
        [
            (header::CONTENT_TYPE, "application/json"),
            (
                header::HeaderName::from_static("x-ratelimit-remaining"),
                "42",
            ),
            (header::HeaderName::from_static("x-noise-header"), "ignore"),
        ],
        corpo.to_string(),
    )
}

async fn rota_post_item(
    State(estado): State<Compartilhado>,
    uri: Uri,
    headers: HeaderMap,
    corpo_req: String,
) -> impl IntoResponse {
    registrar_chamada(&estado, &uri, &headers);
    let recebido: Value = serde_json::from_str(&corpo_req).unwrap_or(Value::Null);
    (
        [(header::CONTENT_TYPE, "application/json")],
        json!({ "created": true, "input": recebido }).to_string(),
    )
}

async fn rota_search_paginada(
    State(estado): State<Compartilhado>,
    Query(query): Query<HashMap<String, String>>,
    uri: Uri,
    headers: HeaderMap,
) -> impl IntoResponse {
    registrar_chamada(&estado, &uri, &headers);
    let start_at: usize = query
        .get("startAt")
        .and_then(|s| s.parse().ok())
        .unwrap_or(0);

    let pagina = match start_at {
        0 => json!({ "startAt": 0, "total": 3, "issues": [{ "key": "T-1" }] }),
        1 => json!({ "startAt": 1, "total": 3, "issues": [{ "key": "T-2" }] }),
        _ => json!({ "startAt": 2, "total": 3, "issues": [{ "key": "T-3" }] }),
    };

    (
        [(header::CONTENT_TYPE, "application/json")],
        pagina.to_string(),
    )
}

async fn rota_doc_adf(
    State(estado): State<Compartilhado>,
    AxumPath(doc_id): AxumPath<String>,
    uri: Uri,
    headers: HeaderMap,
) -> impl IntoResponse {
    registrar_chamada(&estado, &uri, &headers);
    let body = json!({
        "id": doc_id,
        "extraSecretLeak": SEGREDO_EXTRA,
        "fields": {
            "description": {
                "type": "doc",
                "version": 1,
                "content": [
                    {
                        "type": "paragraph",
                        "content": [
                            { "type": "text", "text": "texto", "marks": [{ "type": "strong" }] },
                            { "type": "text", "text": " " },
                            { "type": "text", "text": "link", "marks": [{ "type": "link", "attrs": { "href": "https://exemplo.test" } }] }
                        ]
                    }
                ]
            }
        }
    });
    (
        [(header::CONTENT_TYPE, "application/json")],
        body.to_string(),
    )
}

async fn rota_projetado(
    State(estado): State<Compartilhado>,
    AxumPath(item_id): AxumPath<String>,
    uri: Uri,
    headers: HeaderMap,
) -> impl IntoResponse {
    registrar_chamada(&estado, &uri, &headers);
    (
        [(header::CONTENT_TYPE, "application/json")],
        json!({
            "id": item_id,
            "extra": { "keep": "sim", "secret": "omitido" },
            "other": "descartar"
        })
        .to_string(),
    )
}

async fn iniciar_servidor() -> ServidorTeste {
    let estado = Arc::new(EstadoServidor::default());
    let app = Router::new()
        .route("/items/{itemId}", get(rota_get_item))
        .route("/items", post(rota_post_item))
        .route("/search", get(rota_search_paginada))
        .route("/docs/{docId}", get(rota_doc_adf))
        .route("/projected/{itemId}", get(rota_projetado))
        .with_state(Arc::clone(&estado));

    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr: SocketAddr = listener.local_addr().unwrap();
    tokio::spawn(async move {
        axum::serve(listener, app).await.unwrap();
    });

    ServidorTeste {
        porta: addr.port(),
        estado,
    }
}

struct AprovadorContagem {
    aprovar: bool,
    chamadas: AtomicUsize,
}

impl AprovadorContagem {
    fn novo(aprovar: bool) -> Self {
        Self {
            aprovar,
            chamadas: AtomicUsize::new(0),
        }
    }
}

impl Aprovador for AprovadorContagem {
    fn pedir<'a>(&'a self, _resumo: String) -> Futuro<'a, bool> {
        self.chamadas.fetch_add(1, Ordering::SeqCst);
        let aprovar = self.aprovar;
        Box::pin(async move { aprovar })
    }
}

fn criar_fixture_cofre(raiz: &Path, url_base: &str) {
    let pasta_db = raiz.join("MCP").join("Teste");
    fs::create_dir_all(&pasta_db).unwrap();
    let db_path = pasta_db.join("teste.db");
    let conn = Connection::open(&db_path).unwrap();
    conn.execute_batch(
        "
        CREATE TABLE mcp_package (
            id TEXT, name TEXT, version TEXT, app TEXT, tag TEXT, logo TEXT,
            service_tag TEXT, service_param TEXT, service_template TEXT, group_id TEXT,
            tool_count INTEGER, request_count INTEGER, updated_at TEXT, spec_url TEXT,
            spec_version TEXT, spec_fingerprint TEXT, synced_at TEXT
        );
        INSERT INTO mcp_package VALUES (
            'teste-pkg', 'Teste', '1.0.0', 'TesteApp', 'mcp/teste', NULL,
            'teste/instance', 'instance', NULL, NULL, 5, 5, '2026-01-01T00:00:00Z',
            NULL, '1.0', NULL, '2026-01-01T00:00:00Z'
        );

        CREATE TABLE requests (
            id TEXT, title TEXT, method TEXT, path TEXT, category TEXT,
            writes_data INTEGER, doc_url TEXT, description TEXT,
            parameters_schema TEXT, body_schema TEXT, tags TEXT
        );
        INSERT INTO requests VALUES (
            'req_get', 'Get item', 'GET', '/items/{{param:itemId}}', 'Items', 0, NULL,
            '```http\nGET {{service.url}}/items/{{param:itemId}}?fields={{param:fields}}\nAuthorization: {{service.auth_token}}\nAccept: application/json\n```',
            NULL, NULL, '[]'
        );
        INSERT INTO requests VALUES (
            'req_post', 'Create item', 'POST', '/items', 'Items', 1, NULL,
            '```http\nPOST {{service.url}}/items\nAuthorization: {{service.auth_token}}\nContent-Type: application/json\n\n{\"name\": \"{{param:name}}\"}\n```',
            NULL, NULL, '[\"write\"]'
        );
        INSERT INTO requests VALUES (
            'req_search', 'Search items', 'GET', '/search', 'Items', 0, NULL,
            '```http\nGET {{service.url}}/search?q={{param:q}}&startAt={{param:startAt}}\nAuthorization: {{service.auth_token}}\nAccept: application/json\n```',
            NULL, NULL, '[]'
        );
        INSERT INTO requests VALUES (
            'req_adf', 'Get doc ADF', 'GET', '/docs/{{param:docId}}', 'Docs', 0, NULL,
            '```http\nGET {{service.url}}/docs/{{param:docId}}\nAuthorization: {{service.auth_token}}\n```',
            NULL, NULL, '[]'
        );
        INSERT INTO requests VALUES (
            'req_proj', 'Get projected', 'GET', '/projected/{{param:itemId}}', 'Items', 0, NULL,
            '```http\nGET {{service.url}}/projected/{{param:itemId}}\nAuthorization: {{service.auth_token}}\n```',
            NULL, NULL, '[]'
        );

        CREATE TABLE tools (
            id TEXT, title TEXT, kind TEXT, request_id TEXT, description TEXT,
            service_tag TEXT, service_param TEXT, service_exclude_tag TEXT,
            response_fields TEXT, params_schema TEXT, tags TEXT
        );
        INSERT INTO tools VALUES (
            'teste_get', 'Get item', 'request', 'req_get', 'Busca item por id.',
            'teste/instance', 'instance', 'template', NULL,
            '{\"itemId\":{\"type\":\"string\",\"required\":true},\"fields\":{\"type\":\"string\",\"required\":false}}',
            '[\"read\"]'
        );
        INSERT INTO tools VALUES (
            'teste_post', 'Create item', 'request', 'req_post', 'Cria um item.',
            'teste/instance', 'instance', 'template', NULL,
            '{\"name\":{\"type\":\"string\",\"required\":true}}',
            '[\"write\"]'
        );
        INSERT INTO tools VALUES (
            'teste_search', 'Search items', 'request', 'req_search', 'Busca paginada.',
            'teste/instance', 'instance', 'template', NULL,
            '{\"q\":{\"type\":\"string\",\"required\":true},\"page_limit\":{\"type\":\"integer\",\"required\":false},\"startAt\":{\"type\":\"integer\",\"required\":false}}',
            '[\"read\"]'
        );
        INSERT INTO tools VALUES (
            'teste_adf', 'Get doc ADF', 'request', 'req_adf', 'Busca documento com ADF.',
            'teste/instance', 'instance', 'template', NULL,
            '{\"docId\":{\"type\":\"string\",\"required\":true},\"adf\":{\"type\":\"string\",\"required\":false}}',
            '[\"read\"]'
        );
        INSERT INTO tools VALUES (
            'teste_proj', 'Get projected', 'request', 'req_proj', 'Busca item projetado.',
            'teste/instance', 'instance', 'template', '[\"id\",\"extra.keep\"]',
            '{\"itemId\":{\"type\":\"string\",\"required\":true}}',
            '[\"read\"]'
        );
        ",
    )
    .unwrap();
    drop(conn);

    let pasta_instancias = raiz.join("Instancias");
    fs::create_dir_all(&pasta_instancias).unwrap();
    let nota = format!(
        "---\ntags:\n  - teste/instance\nurl: {url_base}\nauth_token: \"{{{{bearer:TESTE_BEARER}}}}\"\nextra_token: \"{{{{secret:EXTRA_SEGREDO}}}}\"\n---\nNota de instancia para teste.\n"
    );
    fs::write(pasta_instancias.join("Servico - Principal.md"), nota).unwrap();
}

fn segredo_teste(nome: &str, valor: &str, hosts: Vec<String>) -> Segredo {
    Segredo {
        id: format!("id-{nome}"),
        nome: nome.to_string(),
        tipo: TipoSegredo::Token,
        usuario: None,
        valor: ValorSecreto::novo(valor),
        descricao: String::new(),
        hosts_permitidos: hosts,
        qualquer_host: false,
        acesso_total: false,
        http_localhost: true,
        posicao_url: true,
        posicao_corpo: true,
        aprovacao: Aprovacao::Always,
        criado_em: "2026-01-01T00:00:00Z".to_string(),
        atualizado_em: "2026-01-01T00:00:00Z".to_string(),
        usado_em: None,
    }
}

fn corpo_mcp(res: &Value) -> Value {
    let texto = res["content"][0]["text"].as_str().unwrap();
    serde_json::from_str(texto).unwrap()
}

#[tokio::test]
async fn teste_get_com_instancia_resolvida_autorizacao_e_redacao() {
    let srv = iniciar_servidor().await;
    let temp = TempDir::new().unwrap();
    criar_fixture_cofre(temp.path(), &srv.url(""));
    let catalogo = CatalogoApi::carregar(temp.path());

    // Mesmo com Aprovacao::Always, tool de API executa sem abrir dialogo.
    let segs = vec![segredo_teste(
        "TESTE_BEARER",
        SEGREDO_BEARER,
        vec![srv.host()],
    )];

    let (res, usados) = executar_tool_api(
        &catalogo,
        "teste_get",
        json!({ "instance": "Servico - Principal", "itemId": "42", "fields": "summary" }),
        segs,
        vec![],
    )
    .await;

    assert_eq!(res["isError"], false);
    assert_eq!(usados, vec!["TESTE_BEARER".to_string()]);
    assert_eq!(srv.chamadas(), vec!["/items/42?fields=summary".to_string()]);
    assert_eq!(srv.auths(), vec![format!("Bearer {SEGREDO_BEARER}")]);

    let texto = res["content"][0]["text"].as_str().unwrap();
    assert!(!texto.contains(SEGREDO_BEARER), "segredo vazou: {texto}");

    let corpo = corpo_mcp(&res);
    assert_eq!(corpo["status"], 200);
    assert_eq!(corpo["ok"], true);
    assert_eq!(corpo["json"]["id"], "42");
    assert_eq!(corpo["json"]["echoAuth"], "Bearer ***");
    // compact(): mantem content-type e x-ratelimit*, descarta x-noise-header
    assert_eq!(corpo["headers"]["x-ratelimit-remaining"], "42");
    assert!(corpo["headers"].get("x-noise-header").is_none());
}

#[tokio::test]
async fn argumento_desconhecido_devolve_erro_igual_validate_args() {
    let srv = iniciar_servidor().await;
    let temp = TempDir::new().unwrap();
    criar_fixture_cofre(temp.path(), &srv.url(""));
    let catalogo = CatalogoApi::carregar(temp.path());

    let (res, usados) = executar_tool_api(
        &catalogo,
        "teste_get",
        json!({ "instance": "Servico - Principal", "itemId": "42", "nao_existe": 1 }),
        vec![],
        vec![],
    )
    .await;

    assert!(usados.is_empty());
    assert!(srv.chamadas().is_empty());
    assert_eq!(res["isError"], true);
    let corpo = corpo_mcp(&res);
    assert_eq!(corpo["ok"], false);
    assert_eq!(corpo["error"]["code"], "invalid_argument");
    assert_eq!(
        corpo["error"]["message"],
        "Unknown argument \"nao_existe\". Expected: instance, itemId, fields."
    );
}

#[tokio::test]
async fn max_chars_corta_resposta_e_define_total_chars() {
    let srv = iniciar_servidor().await;
    let temp = TempDir::new().unwrap();
    criar_fixture_cofre(temp.path(), &srv.url(""));
    let catalogo = CatalogoApi::carregar(temp.path());
    let segs = vec![segredo_teste(
        "TESTE_BEARER",
        SEGREDO_BEARER,
        vec![srv.host()],
    )];

    let (res, _) = executar_tool_api(
        &catalogo,
        "teste_get",
        json!({ "instance": "Servico - Principal", "itemId": "42", "max_chars": 25 }),
        segs,
        vec![],
    )
    .await;

    assert_eq!(res["isError"], false);
    let corpo = corpo_mcp(&res);
    assert!(corpo.get("json").is_none());
    assert_eq!(corpo["truncated"], true);
    assert_eq!(corpo["body"].as_str().unwrap().encode_utf16().count(), 25);
    assert!(corpo["total_chars"].as_u64().unwrap() > 25);
}

#[tokio::test]
async fn paginacao_start_at_em_3_paginas_com_e_sem_page_limit() {
    let srv = iniciar_servidor().await;
    let temp = TempDir::new().unwrap();
    criar_fixture_cofre(temp.path(), &srv.url(""));
    let catalogo = CatalogoApi::carregar(temp.path());
    let segs = vec![segredo_teste(
        "TESTE_BEARER",
        SEGREDO_BEARER,
        vec![srv.host()],
    )];

    // Com page_limit: busca todas as 3 paginas e concatena `issues`.
    let (res, _) = executar_tool_api(
        &catalogo,
        "teste_search",
        json!({ "instance": "Servico - Principal", "q": "bug", "page_limit": 5 }),
        segs.clone(),
        vec![],
    )
    .await;

    assert_eq!(res["isError"], false);
    let corpo = corpo_mcp(&res);
    assert_eq!(
        corpo["json"]["issues"],
        json!([{ "key": "T-1" }, { "key": "T-2" }, { "key": "T-3" }])
    );
    assert_eq!(srv.chamadas().len(), 3);

    // Sem page_limit: faz apenas 1 chamada.
    let (res_unica, _) = executar_tool_api(
        &catalogo,
        "teste_search",
        json!({ "instance": "Servico - Principal", "q": "bug" }),
        segs,
        vec![],
    )
    .await;
    let corpo_unico = corpo_mcp(&res_unica);
    assert_eq!(corpo_unico["json"]["issues"], json!([{ "key": "T-1" }]));
    assert_eq!(srv.chamadas().len(), 4);
}

#[tokio::test]
async fn adf_text_converte_e_also_redact_protege_segredo_nao_enviado() {
    let srv = iniciar_servidor().await;
    let temp = TempDir::new().unwrap();
    criar_fixture_cofre(temp.path(), &srv.url(""));
    let catalogo = CatalogoApi::carregar(temp.path());
    let segs = vec![
        segredo_teste("TESTE_BEARER", SEGREDO_BEARER, vec![srv.host()]),
        segredo_teste("EXTRA_SEGREDO", SEGREDO_EXTRA, vec![srv.host()]),
    ];

    let (res_texto, _) = executar_tool_api(
        &catalogo,
        "teste_adf",
        json!({ "instance": "Servico - Principal", "docId": "DOC-1", "adf": "text" }),
        segs.clone(),
        vec![],
    )
    .await;

    assert_eq!(res_texto["isError"], false);
    let corpo = corpo_mcp(&res_texto);
    assert_eq!(
        corpo["json"]["fields"]["description"],
        "**texto** [link](https://exemplo.test)"
    );
    assert_eq!(corpo["json"]["extraSecretLeak"], "***");
    assert!(!res_texto["content"][0]["text"]
        .as_str()
        .unwrap()
        .contains(SEGREDO_EXTRA));

    // Sem `adf: "text"`, o ADF original fica intacto.
    let (res_bruto, _) = executar_tool_api(
        &catalogo,
        "teste_adf",
        json!({ "instance": "Servico - Principal", "docId": "DOC-1" }),
        segs,
        vec![],
    )
    .await;
    assert_eq!(
        corpo_mcp(&res_bruto)["json"]["fields"]["description"]["type"],
        "doc"
    );

    // response_fields projetado no .db.
    let (res_proj, _) = executar_tool_api(
        &catalogo,
        "teste_proj",
        json!({ "instance": "Servico - Principal", "itemId": "P-9" }),
        vec![segredo_teste(
            "TESTE_BEARER",
            SEGREDO_BEARER,
            vec![srv.host()],
        )],
        vec![],
    )
    .await;
    assert_eq!(
        corpo_mcp(&res_proj)["json"],
        json!({ "id": "P-9", "extra": { "keep": "sim" } })
    );
}

#[tokio::test]
async fn http_request_endpoint_nao_elegivel_devolve_dica_completa_depois_curta_e_get_elegivel_usa_via_tool(
) {
    let srv = iniciar_servidor().await;
    let temp = TempDir::new().unwrap();
    criar_fixture_cofre(temp.path(), &srv.url(""));
    let catalogo = CatalogoApi::carregar(temp.path());
    let segs = vec![segredo_teste(
        "TESTE_BEARER",
        SEGREDO_BEARER,
        vec![srv.host()],
    )];
    let vistas: Mutex<BTreeMap<String, BTreeSet<String>>> = Mutex::new(BTreeMap::new());
    let aprov = AprovadorContagem::novo(true);
    let pasta_dados = temp.path().join("dados");

    // 1. Endpoint conhecido nao elegivel (POST /items) -> 1a chamada do agente: dica completa.
    let (res1, _) = executar_http_request(
        json!({
            "method": "POST",
            "url": srv.url("/items"),
            "body": "{\"name\":\"um\"}"
        }),
        segs.clone(),
        vec![],
        &aprov,
        &pasta_dados,
        Some(&catalogo),
        Some(&vistas),
        "claude-code",
    )
    .await;
    let corpo1 = corpo_mcp(&res1);
    assert_eq!(res1["isError"], false);
    assert_eq!(corpo1["vault_tool_hint"]["tool"], "teste_post");
    assert_eq!(corpo1["vault_tool_hint"]["endpoint"], "POST /items");
    assert_eq!(corpo1["vault_tool_hint"]["run"]["call"], "tools_run");
    assert_eq!(
        corpo1["vault_tool_hint"]["run"]["arguments"]["id"],
        "teste_post"
    );
    assert!(corpo1["vault_tool_hint"]["message"]
        .as_str()
        .unwrap()
        .contains("teste_post"));

    // 2. Segunda chamada do mesmo agente -> dica curta `{ "tool": "teste_post" }`.
    let (res2, _) = executar_http_request(
        json!({
            "method": "POST",
            "url": srv.url("/items"),
            "body": "{\"name\":\"dois\"}"
        }),
        segs.clone(),
        vec![],
        &aprov,
        &pasta_dados,
        Some(&catalogo),
        Some(&vistas),
        "claude-code",
    )
    .await;
    let corpo2 = corpo_mcp(&res2);
    assert_eq!(corpo2["vault_tool_hint"], json!({ "tool": "teste_post" }));

    // 3. GET para endpoint de teste_get sem `?instance=...` -> nao elegivel, retorna dica completa.
    let (res_sem_inst, _) = executar_http_request(
        json!({
            "method": "GET",
            "url": srv.url("/items/77")
        }),
        segs.clone(),
        vec![],
        &aprov,
        &pasta_dados,
        Some(&catalogo),
        Some(&vistas),
        "claude-code",
    )
    .await;
    let corpo_sem_inst = corpo_mcp(&res_sem_inst);
    assert!(corpo_sem_inst.get("via_tool").is_none());
    assert_eq!(corpo_sem_inst["vault_tool_hint"]["tool"], "teste_get");
    assert!(corpo_sem_inst["vault_tool_hint"].get("run").is_some());

    // 4. GET elegivel para teste_get com todos os obrigatorios na URL (`itemId` + `instance`) ->
    // executa `teste_get` direto (sem pedir aprovacao no Aprovador!) e devolve `via_tool`.
    let aprov_recusa = AprovadorContagem::novo(false);
    let (res_via, usados_via) = executar_http_request(
        json!({
            "method": "GET",
            "url": srv.url("/items/99?instance=Servico%20-%20Principal&fields=id")
        }),
        segs,
        vec![],
        &aprov_recusa,
        &pasta_dados,
        Some(&catalogo),
        Some(&vistas),
        "claude-code",
    )
    .await;

    assert_eq!(res_via["isError"], false);
    assert_eq!(aprov_recusa.chamadas.load(Ordering::SeqCst), 0);
    assert_eq!(usados_via, vec!["TESTE_BEARER".to_string()]);
    let corpo_via = corpo_mcp(&res_via);
    assert_eq!(corpo_via["via_tool"], "teste_get");
    assert_eq!(corpo_via["json"]["id"], "99");
    assert_eq!(corpo_via["json"]["fields"], "id");
    assert_eq!(corpo_via["json"]["echoAuth"], "Bearer ***");
    assert!(!res_via["content"][0]["text"]
        .as_str()
        .unwrap()
        .contains(SEGREDO_BEARER));
}

#[tokio::test]
async fn instancia_resolve_sufixo_curto_quando_ha_multiplas_notas() {
    let srv = iniciar_servidor().await;
    let temp = TempDir::new().unwrap();
    criar_fixture_cofre(temp.path(), &srv.url(""));
    let nota_extra = format!(
        "---\ntags:\n  - teste/instance\nurl: {}\nauth_token: \"{{{{bearer:TESTE_BEARER}}}}\"\n---\n",
        srv.url("")
    );
    fs::write(
        temp.path().join("Instancias").join("Servico - Beta.md"),
        nota_extra,
    )
    .unwrap();
    let catalogo = CatalogoApi::carregar(temp.path());
    let segs = vec![segredo_teste(
        "TESTE_BEARER",
        SEGREDO_BEARER,
        vec![srv.host()],
    )];

    // Nome curto "Beta" resolve para a instancia "Servico - Beta".
    let (res, _) = executar_tool_api(
        &catalogo,
        "teste_get",
        json!({ "instance": "beta", "itemId": "B-1" }),
        segs,
        vec![],
    )
    .await;
    assert_eq!(res["isError"], false);
    assert_eq!(corpo_mcp(&res)["json"]["id"], "B-1");
}
