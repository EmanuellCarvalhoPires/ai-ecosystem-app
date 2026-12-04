//! Testes de rede do `http_request` e da requisição interna. Só falam com um servidor axum em
//! 127.0.0.1 (porta livre), com segredos de valor inventado e `http_localhost = true`.

use std::net::SocketAddr;
use std::path::PathBuf;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};

use ai_ecosystem_core::mcp::Futuro;
use ai_ecosystem_core::segredos::PedidoHttpInterno;
use ai_ecosystem_vault::http::{
    executar_http_request, executar_http_request_com_limites, executar_interno,
    executar_interno_com_uso, Aprovador, LimitesHttp,
};
use ai_ecosystem_vault::modelo::{Aprovacao, Segredo, TipoSegredo, TipoValor, Valor, ValorSecreto};
use axum::extract::{Query, State};
use axum::http::{header, HeaderMap, Method, StatusCode, Uri};
use axum::response::IntoResponse;
use axum::routing::any;
use axum::Router;
use base64::engine::general_purpose::STANDARD as BASE64;
use base64::Engine;
use serde_json::{json, Value};
use std::collections::HashMap;

const VALOR: &str = "valor-de-teste-0000000000000001";

#[derive(Default)]
struct Estado {
    chamadas: Mutex<Vec<String>>,
}

type Compartilhado = Arc<Estado>;

struct Servidor {
    porta: u16,
    estado: Compartilhado,
}

impl Servidor {
    fn chamadas(&self) -> Vec<String> {
        self.estado.chamadas.lock().unwrap().clone()
    }

    fn url(&self, caminho: &str) -> String {
        format!("http://127.0.0.1:{}{}", self.porta, caminho)
    }

    fn host(&self) -> String {
        format!("127.0.0.1:{}", self.porta)
    }
}

async fn registrar(estado: &Compartilhado, uri: &Uri) {
    estado.chamadas.lock().unwrap().push(uri.path().to_string());
}

async fn eco(State(e): State<Compartilhado>, uri: Uri, h: HeaderMap) -> impl IntoResponse {
    registrar(&e, &uri).await;
    let auth = h
        .get(header::AUTHORIZATION)
        .and_then(|v| v.to_str().ok())
        .unwrap_or("")
        .to_string();
    (
        [(header::CONTENT_TYPE, "application/json")],
        json!({ "auth": auth }).to_string(),
    )
}

async fn ecoar(
    State(e): State<Compartilhado>,
    uri: Uri,
    h: HeaderMap,
    corpo: String,
) -> impl IntoResponse {
    registrar(&e, &uri).await;
    let auth = h
        .get(header::AUTHORIZATION)
        .and_then(|v| v.to_str().ok())
        .unwrap_or("")
        .to_string();
    (
        [
            (header::CONTENT_TYPE, "text/plain".to_string()),
            (header::HeaderName::from_static("x-eco"), auth),
        ],
        corpo,
    )
}

async fn dados(State(e): State<Compartilhado>, uri: Uri) -> impl IntoResponse {
    registrar(&e, &uri).await;
    (
        [(header::CONTENT_TYPE, "application/json")],
        r#"{"a":{"b":1,"c":2},"lista":[1,2,3],"x":"y"}"#,
    )
}

async fn grande(State(e): State<Compartilhado>, uri: Uri) -> impl IntoResponse {
    registrar(&e, &uri).await;
    ([(header::CONTENT_TYPE, "text/plain")], "a".repeat(5000))
}

async fn redirecionar_outra_origem(
    State(e): State<Compartilhado>,
    uri: Uri,
    h: HeaderMap,
) -> impl IntoResponse {
    registrar(&e, &uri).await;
    let porta = h
        .get(header::HOST)
        .and_then(|v| v.to_str().ok())
        .and_then(|v| v.rsplit(':').next())
        .unwrap_or("0")
        .to_string();
    (
        StatusCode::FOUND,
        [(header::LOCATION, format!("http://localhost:{porta}/eco"))],
    )
}

async fn redirecionar_mesma_origem(State(e): State<Compartilhado>, uri: Uri) -> impl IntoResponse {
    registrar(&e, &uri).await;
    (StatusCode::FOUND, [(header::LOCATION, "/eco".to_string())])
}

async fn redirecionar_307_outra_origem(
    State(e): State<Compartilhado>,
    uri: Uri,
    h: HeaderMap,
) -> impl IntoResponse {
    registrar(&e, &uri).await;
    let porta = h
        .get(header::HOST)
        .and_then(|v| v.to_str().ok())
        .and_then(|v| v.rsplit(':').next())
        .unwrap_or("0")
        .to_string();
    (
        StatusCode::TEMPORARY_REDIRECT,
        [(header::LOCATION, format!("http://localhost:{porta}/ecoar"))],
    )
}

async fn redirecionar_em_cadeia(
    State(e): State<Compartilhado>,
    uri: Uri,
    Query(q): Query<HashMap<String, String>>,
) -> impl IntoResponse {
    registrar(&e, &uri).await;
    let passo: usize = q.get("n").and_then(|s| s.parse().ok()).unwrap_or(0);
    if passo > 0 {
        (
            StatusCode::FOUND,
            [(header::LOCATION, format!("/cadeia?n={}", passo - 1))],
        )
            .into_response()
    } else {
        (StatusCode::OK, "fim").into_response()
    }
}

async fn inspecionar_metodo(
    State(e): State<Compartilhado>,
    uri: Uri,
    metodo: Method,
    h: HeaderMap,
    corpo: String,
) -> impl IntoResponse {
    registrar(&e, &uri).await;
    let tem_ct = h.contains_key(header::CONTENT_TYPE);
    (
        [(header::CONTENT_TYPE, "application/json")],
        json!({
            "method": metodo.as_str(),
            "body": corpo,
            "hasContentType": tem_ct,
        })
        .to_string(),
    )
}

async fn redirecionar_para_inspecionar(
    State(e): State<Compartilhado>,
    uri: Uri,
) -> impl IntoResponse {
    registrar(&e, &uri).await;
    (
        StatusCode::FOUND,
        [(header::LOCATION, "/metodo".to_string())],
    )
}

async fn binario(
    State(e): State<Compartilhado>,
    uri: Uri,
    Query(q): Query<HashMap<String, String>>,
) -> impl IntoResponse {
    registrar(&e, &uri).await;
    let modo = q.get("modo").map(String::as_str).unwrap_or("png");
    match modo {
        "png" => (
            [(header::CONTENT_TYPE, "image/png")],
            vec![0x89u8, 0x50, 0x4e, 0x47, 0x0d, 0x0a, 0x1a, 0x0a, 0x00, 0xff],
        ),
        "png-vazado" => {
            let mut dados = vec![0x89u8, 0x50, 0x4e, 0x47];
            dados.extend_from_slice(VALOR.as_bytes());
            ([(header::CONTENT_TYPE, "image/png")], dados)
        }
        _ => (
            [(header::CONTENT_TYPE, "application/pdf")],
            b"%PDF-1".to_vec(),
        ),
    }
}

async fn iniciar() -> Servidor {
    let estado: Compartilhado = Arc::new(Estado::default());
    let app = Router::new()
        .route("/eco", any(eco))
        .route("/ecoar", any(ecoar))
        .route("/dados", any(dados))
        .route("/grande", any(grande))
        .route("/redir-outra", any(redirecionar_outra_origem))
        .route("/redir-mesma", any(redirecionar_mesma_origem))
        .route("/redir-307-outra", any(redirecionar_307_outra_origem))
        .route("/cadeia", any(redirecionar_em_cadeia))
        .route("/metodo", any(inspecionar_metodo))
        .route("/redir-metodo", any(redirecionar_para_inspecionar))
        .route("/binario", any(binario))
        .with_state(estado.clone());
    let ouvinte = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let porta = ouvinte.local_addr().unwrap().port();
    tokio::spawn(async move {
        axum::serve(
            ouvinte,
            app.into_make_service_with_connect_info::<SocketAddr>(),
        )
        .await
        .unwrap();
    });
    Servidor { porta, estado }
}

/// Aprovador de teste: aprova ou recusa e guarda os resumos recebidos.
struct AprovadorTeste {
    aprovar: bool,
    resumos: Mutex<Vec<String>>,
    chamadas: AtomicUsize,
}

impl AprovadorTeste {
    fn novo(aprovar: bool) -> Self {
        Self {
            aprovar,
            resumos: Mutex::new(Vec::new()),
            chamadas: AtomicUsize::new(0),
        }
    }
}

impl Aprovador for AprovadorTeste {
    fn pedir<'a>(&'a self, resumo: String) -> Futuro<'a, bool> {
        self.chamadas.fetch_add(1, Ordering::SeqCst);
        self.resumos.lock().unwrap().push(resumo);
        let resposta = self.aprovar;
        Box::pin(async move { resposta })
    }
}

fn segredo(nome: &str, valor: &str, hosts: Vec<String>) -> Segredo {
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
        aprovacao: Aprovacao::Never,
        criado_em: "2026-01-01T00:00:00Z".to_string(),
        atualizado_em: "2026-01-01T00:00:00Z".to_string(),
        usado_em: None,
    }
}

fn valor_guardado(nome: &str, valor: &str, hosts: Vec<String>) -> Valor {
    Valor {
        id: format!("val-{nome}"),
        nome: nome.to_string(),
        tipo: TipoValor::Texto,
        valor: ValorSecreto::novo(valor),
        descricao: String::new(),
        hosts_permitidos: hosts,
        criado_por: None,
        criado_em: "2026-01-01T00:00:00Z".to_string(),
        atualizado_em: "2026-01-01T00:00:00Z".to_string(),
        usado_em: None,
    }
}

/// Texto do result MCP, já como JSON.
fn corpo_do_resultado(res: &Value) -> Value {
    let texto = res["content"][0]["text"].as_str().unwrap();
    serde_json::from_str(texto).unwrap()
}

fn pasta_vazia() -> PathBuf {
    std::env::temp_dir().join("ai-ecosystem-teste-http-sem-uso")
}

#[tokio::test]
async fn bearer_chega_no_servidor_e_a_resposta_nunca_mostra_o_valor() {
    let srv = iniciar().await;
    let s = segredo("X", VALOR, vec![srv.host()]);
    let aprov = AprovadorTeste::novo(true);

    let (res, usados) = executar_http_request(
        json!({
            "url": srv.url("/eco"),
            "headers": {"Authorization": "{{bearer:X}}"},
        }),
        vec![s],
        vec![],
        &aprov,
        &pasta_vazia(),
        None,
        None,
        "teste",
    )
    .await;

    assert_eq!(res["isError"], json!(false));
    assert_eq!(usados, vec!["X".to_string()]);
    assert_eq!(aprov.chamadas.load(Ordering::SeqCst), 0);
    // O servidor recebeu o cabeçalho certo (ele devolve o que recebeu, mascarado na resposta).
    assert_eq!(srv.chamadas(), vec!["/eco".to_string()]);
    let texto = res["content"][0]["text"].as_str().unwrap();
    assert!(!texto.contains(VALOR), "o valor vazou: {texto}");
    let corpo = corpo_do_resultado(&res);
    assert_eq!(corpo["ok"], json!(true));
    assert_eq!(corpo["status"], json!(200));
    assert_eq!(corpo["body"]["auth"], json!("Bearer ***"));
    assert_eq!(corpo["bodyEncoding"], json!("text"));
    assert_eq!(corpo["truncated"], json!(false));
    assert!(corpo["redactions"].as_u64().unwrap() > 0);
    assert_eq!(corpo["finalUrl"], json!(srv.url("/eco")));
    assert!(corpo.get("headers").is_none());
    // A ordem das chaves é a do plugin.
    let chaves: Vec<&str> = corpo
        .as_object()
        .unwrap()
        .keys()
        .map(String::as_str)
        .collect();
    assert_eq!(
        chaves,
        vec![
            "ok",
            "status",
            "statusText",
            "body",
            "bodyEncoding",
            "bodyBytes",
            "truncated",
            "finalUrl",
            "redactions"
        ]
    );
}

#[tokio::test]
async fn texto_do_result_e_json_compacto_igual_ao_do_plugin() {
    let srv = iniciar().await;
    let aprov = AprovadorTeste::novo(true);
    let (res, _) = executar_http_request(
        json!({"url": srv.url("/dados"), "headers": true}),
        vec![],
        vec![],
        &aprov,
        &pasta_vazia(),
        None,
        None,
        "teste",
    )
    .await;
    let texto = res["content"][0]["text"].as_str().unwrap();
    assert!(texto.starts_with(r#"{"ok":true,"status":200,"statusText":"OK","headers":{"#));
    assert!(texto
        .contains(r#""body":{"a":{"b":1,"c":2},"lista":[1,2,3],"x":"y"},"bodyEncoding":"text""#));
    assert_eq!(res["structuredContent"], corpo_do_resultado(&res));
}

#[tokio::test]
async fn host_fora_da_lista_da_erro_e_nada_e_enviado() {
    let srv = iniciar().await;
    let s = segredo("X", VALOR, vec!["api.exemplo.test".to_string()]);
    let aprov = AprovadorTeste::novo(true);

    let (res, usados) = executar_http_request(
        json!({
            "url": srv.url("/eco"),
            "headers": {"Authorization": "{{bearer:X}}"},
        }),
        vec![s],
        vec![],
        &aprov,
        &pasta_vazia(),
        None,
        None,
        "teste",
    )
    .await;

    assert_eq!(res["isError"], json!(true));
    assert!(usados.is_empty());
    let corpo = corpo_do_resultado(&res);
    assert_eq!(corpo["ok"], json!(false));
    assert_eq!(corpo["error"]["code"], json!("host_not_allowed"));
    assert!(srv.chamadas().is_empty(), "o servidor recebeu uma chamada");
    assert!(!res["content"][0]["text"].as_str().unwrap().contains(VALOR));
}

#[tokio::test]
async fn aprovacao_always_recusada_da_denied_e_nada_e_enviado() {
    let srv = iniciar().await;
    let mut s = segredo("X", VALOR, vec![srv.host()]);
    s.aprovacao = Aprovacao::Always;
    let aprov = AprovadorTeste::novo(false);

    let (res, usados) = executar_http_request(
        json!({
            "url": srv.url("/eco"),
            "headers": {"Authorization": "{{bearer:X}}"},
        }),
        vec![s],
        vec![],
        &aprov,
        &pasta_vazia(),
        None,
        None,
        "teste",
    )
    .await;

    let corpo = corpo_do_resultado(&res);
    assert_eq!(res["isError"], json!(true));
    assert_eq!(corpo["error"]["code"], json!("denied"));
    assert_eq!(
        corpo["error"]["message"],
        json!("The user denied this request in Obsidian.")
    );
    assert!(usados.is_empty());
    assert!(srv.chamadas().is_empty());
    assert_eq!(aprov.chamadas.load(Ordering::SeqCst), 1);
    assert_eq!(
        aprov.resumos.lock().unwrap().clone(),
        vec![format!("Posso enviar GET para {}?", srv.url("/eco"))]
    );
}

#[tokio::test]
async fn aprovacao_always_aprovada_envia() {
    let srv = iniciar().await;
    let mut s = segredo("X", VALOR, vec![srv.host()]);
    s.aprovacao = Aprovacao::Always;
    let aprov = AprovadorTeste::novo(true);

    let (res, usados) = executar_http_request(
        json!({"url": srv.url("/eco"), "headers": {"Authorization": "{{bearer:X}}"}}),
        vec![s],
        vec![],
        &aprov,
        &pasta_vazia(),
        None,
        None,
        "teste",
    )
    .await;
    assert_eq!(res["isError"], json!(false));
    assert_eq!(usados, vec!["X".to_string()]);
    assert_eq!(srv.chamadas(), vec!["/eco".to_string()]);
}

#[tokio::test]
async fn aprovacao_writes_so_pede_para_metodo_de_escrita() {
    let srv = iniciar().await;
    let mut s = segredo("X", VALOR, vec![srv.host()]);
    s.aprovacao = Aprovacao::Writes;
    let aprov = AprovadorTeste::novo(false);

    let (leitura, _) = executar_http_request(
        json!({"url": srv.url("/eco"), "headers": {"Authorization": "{{bearer:X}}"}}),
        vec![s.clone()],
        vec![],
        &aprov,
        &pasta_vazia(),
        None,
        None,
        "teste",
    )
    .await;
    assert_eq!(leitura["isError"], json!(false));
    assert_eq!(aprov.chamadas.load(Ordering::SeqCst), 0);

    let (escrita, _) = executar_http_request(
        json!({"method": "POST", "url": srv.url("/eco"), "headers": {"Authorization": "{{bearer:X}}"}}),
        vec![s],
        vec![],
        &aprov,
        &pasta_vazia(),
        None,
        None,
        "teste",
    )
    .await;
    assert_eq!(
        corpo_do_resultado(&escrita)["error"]["code"],
        json!("denied")
    );
    assert_eq!(aprov.chamadas.load(Ordering::SeqCst), 1);
    assert_eq!(srv.chamadas(), vec!["/eco".to_string()]);
}

#[tokio::test]
async fn value_fora_dos_hosts_pede_aprovacao() {
    let srv = iniciar().await;
    let v = valor_guardado(
        "V",
        "valor-do-value-000000000000002",
        vec!["api.exemplo.test".to_string()],
    );
    let aprov = AprovadorTeste::novo(false);

    let (res, _) = executar_http_request(
        json!({"url": srv.url("/eco?q={{secret:V}}")}),
        vec![],
        vec![v],
        &aprov,
        &pasta_vazia(),
        None,
        None,
        "teste",
    )
    .await;
    assert_eq!(corpo_do_resultado(&res)["error"]["code"], json!("denied"));
    assert_eq!(aprov.chamadas.load(Ordering::SeqCst), 1);
    assert!(srv.chamadas().is_empty());
}

#[tokio::test]
async fn redirect_para_outra_origem_com_segredo_na_url_e_recusado() {
    let srv = iniciar().await;
    let s = segredo(
        "X",
        VALOR,
        vec![srv.host(), format!("localhost:{}", srv.porta)],
    );
    let aprov = AprovadorTeste::novo(true);

    let (res, _) = executar_http_request(
        json!({"url": srv.url("/redir-outra?t={{secret:X}}")}),
        vec![s],
        vec![],
        &aprov,
        &pasta_vazia(),
        None,
        None,
        "teste",
    )
    .await;

    let corpo = corpo_do_resultado(&res);
    assert_eq!(corpo["ok"], json!(true));
    // Parou no 3xx: o destino de outra origem nunca foi chamado.
    assert_eq!(corpo["status"], json!(302));
    assert_eq!(srv.chamadas(), vec!["/redir-outra".to_string()]);
    let final_url = corpo["finalUrl"].as_str().unwrap();
    assert!(final_url.contains("/redir-outra"));
    assert!(!final_url.contains(VALOR));
    assert!(final_url.contains("t=***"));
}

#[tokio::test]
async fn redirect_na_mesma_origem_e_seguido() {
    let srv = iniciar().await;
    let s = segredo("X", VALOR, vec![srv.host()]);
    let aprov = AprovadorTeste::novo(true);

    let (res, _) = executar_http_request(
        json!({"url": srv.url("/redir-mesma"), "headers": {"Authorization": "{{bearer:X}}"}}),
        vec![s],
        vec![],
        &aprov,
        &pasta_vazia(),
        None,
        None,
        "teste",
    )
    .await;
    let corpo = corpo_do_resultado(&res);
    assert_eq!(corpo["status"], json!(200));
    assert_eq!(corpo["finalUrl"], json!(srv.url("/eco")));
    assert_eq!(corpo["body"]["auth"], json!("Bearer ***"));
    assert_eq!(
        srv.chamadas(),
        vec!["/redir-mesma".to_string(), "/eco".to_string()]
    );
}

#[tokio::test]
async fn fields_e_max_chars_seguem_o_formato_do_plugin() {
    let srv = iniciar().await;
    let aprov = AprovadorTeste::novo(true);

    let (res, _) = executar_http_request(
        json!({"url": srv.url("/dados"), "fields": "a.b, lista.0, ausente"}),
        vec![],
        vec![],
        &aprov,
        &pasta_vazia(),
        None,
        None,
        "teste",
    )
    .await;
    let corpo = corpo_do_resultado(&res);
    assert_eq!(
        corpo["body"],
        json!({"a": {"b": 1}, "lista": [1, 2, 3], "ausente": null})
    );

    let (res, _) = executar_http_request(
        json!({"url": srv.url("/dados"), "fields": "a", "max_chars": 8}),
        vec![],
        vec![],
        &aprov,
        &pasta_vazia(),
        None,
        None,
        "teste",
    )
    .await;
    let corpo = corpo_do_resultado(&res);
    // {"a":{"b":1,"c":2}} tem 19 caracteres.
    assert_eq!(corpo["body"], json!("{\"a\":{\"b"));
    assert_eq!(corpo["truncated"], json!(true));
    assert_eq!(corpo["total_chars"], json!(19));
    let chaves: Vec<&str> = corpo
        .as_object()
        .unwrap()
        .keys()
        .map(String::as_str)
        .collect();
    assert_eq!(
        chaves,
        vec![
            "ok",
            "status",
            "statusText",
            "body",
            "bodyEncoding",
            "bodyBytes",
            "truncated",
            "total_chars",
            "finalUrl",
            "redactions"
        ]
    );

    // Cabe: nada é cortado.
    let (res, _) = executar_http_request(
        json!({"url": srv.url("/dados"), "fields": "a", "max_chars": 1000}),
        vec![],
        vec![],
        &aprov,
        &pasta_vazia(),
        None,
        None,
        "teste",
    )
    .await;
    let corpo = corpo_do_resultado(&res);
    assert_eq!(corpo["truncated"], json!(false));
    assert!(corpo.get("total_chars").is_none());
}

#[tokio::test]
async fn save_to_grava_na_pasta_de_dados() {
    let srv = iniciar().await;
    let pasta = tempfile::tempdir().unwrap();
    let aprov = AprovadorTeste::novo(true);

    let (res, _) = executar_http_request(
        json!({"url": srv.url("/dados"), "save_to": true}),
        vec![],
        vec![],
        &aprov,
        pasta.path(),
        None,
        None,
        "teste",
    )
    .await;
    assert_eq!(res["isError"], json!(false));
    let corpo = corpo_do_resultado(&res);
    assert_eq!(corpo["ok"], json!(true));
    assert_eq!(corpo["status"], json!(200));
    assert!(corpo["headers"].is_object());
    assert!(corpo.get("body").is_none());
    let caminho = PathBuf::from(corpo["saved_to"].as_str().unwrap());
    assert!(caminho.starts_with(pasta.path().join("respostas")));
    let gravado = std::fs::read_to_string(&caminho).unwrap();
    assert_eq!(gravado, r#"{"a":{"b":1,"c":2},"lista":[1,2,3],"x":"y"}"#);
    assert_eq!(corpo["bytes"], json!(gravado.len()));
    assert_eq!(corpo["top_keys"], json!(["a", "lista", "x"]));
}

#[tokio::test]
async fn corpo_maior_que_o_limite_vem_truncado() {
    let srv = iniciar().await;
    let aprov = AprovadorTeste::novo(true);
    let limites = LimitesHttp {
        resposta_maxima: 1000,
        ..LimitesHttp::default()
    };

    let (res, _) = executar_http_request_com_limites(
        json!({"url": srv.url("/grande")}),
        vec![],
        vec![],
        &aprov,
        &pasta_vazia(),
        limites,
        None,
        None,
        "teste",
    )
    .await;
    let corpo = corpo_do_resultado(&res);
    assert_eq!(corpo["truncated"], json!(true));
    assert_eq!(corpo["bodyBytes"], json!(1000));
    assert_eq!(corpo["body"].as_str().unwrap().len(), 1000);

    // Com o limite padrão cabe tudo.
    let (res, _) = executar_http_request(
        json!({"url": srv.url("/grande")}),
        vec![],
        vec![],
        &aprov,
        &pasta_vazia(),
        None,
        None,
        "teste",
    )
    .await;
    let corpo = corpo_do_resultado(&res);
    assert_eq!(corpo["truncated"], json!(false));
    assert_eq!(corpo["bodyBytes"], json!(5000));
}

#[tokio::test]
async fn argumentos_invalidos_sao_recusados_antes_de_enviar() {
    let srv = iniciar().await;
    let aprov = AprovadorTeste::novo(true);
    let casos = vec![
        (
            json!({"url": srv.url("/eco"), "path": "x"}),
            "Specifying a custom path is not allowed.",
        ),
        (
            json!({"url": srv.url("/eco"), "filePath": "x"}),
            "Specifying a custom path is not allowed.",
        ),
        (
            json!({"url": srv.url("/eco"), "save_path": "x"}),
            "Specifying a custom path is not allowed.",
        ),
        (
            json!({"url": srv.url("/eco"), "save_to": "sim"}),
            "Argument \"save_to\" must be a boolean.",
        ),
        (
            json!({"url": srv.url("/eco"), "fields": 3}),
            "Argument \"fields\" must be a string.",
        ),
        (
            json!({"url": srv.url("/eco"), "max_chars": 0}),
            "Argument \"max_chars\" must be an integer between 1 and 1000000.",
        ),
        (
            json!({"url": srv.url("/eco"), "max_chars": 1000001}),
            "Argument \"max_chars\" must be an integer between 1 and 1000000.",
        ),
        (
            json!({"url": srv.url("/eco"), "max_chars": 1.5}),
            "Argument \"max_chars\" must be an integer between 1 and 1000000.",
        ),
        (
            json!({"url": srv.url("/eco"), "headers": "sim"}),
            "Argument \"headers\" must be a boolean.",
        ),
        (
            json!({"url": srv.url("/eco"), "extra": 1}),
            "Unknown argument \"extra\".",
        ),
    ];
    for (args, mensagem) in casos {
        let (res, usados) = executar_http_request(
            args.clone(),
            vec![],
            vec![],
            &aprov,
            &pasta_vazia(),
            None,
            None,
            "teste",
        )
        .await;
        let corpo = corpo_do_resultado(&res);
        assert_eq!(res["isError"], json!(true), "{args}");
        assert_eq!(corpo["error"]["code"], json!("invalid_argument"), "{args}");
        assert_eq!(corpo["error"]["message"], json!(mensagem), "{args}");
        assert!(usados.is_empty());
    }
    assert!(srv.chamadas().is_empty());

    // url ausente: erro do preparo, como no plugin.
    let (res, _) = executar_http_request(
        json!({}),
        vec![],
        vec![],
        &aprov,
        &pasta_vazia(),
        None,
        None,
        "teste",
    )
    .await;
    let corpo = corpo_do_resultado(&res);
    assert_eq!(corpo["error"]["code"], json!("invalid_request"));
    assert_eq!(corpo["error"]["message"], json!("url is required."));
}

#[tokio::test]
async fn erro_de_rede_vira_upstream_error_sem_vazar_o_valor() {
    // Porta fechada: abre e fecha um ouvinte para pegar uma porta livre.
    let porta = {
        let l = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        l.local_addr().unwrap().port()
    };
    let s = segredo("X", VALOR, vec![format!("127.0.0.1:{porta}")]);
    let aprov = AprovadorTeste::novo(true);
    let (res, usados) = executar_http_request(
        json!({"url": format!("http://127.0.0.1:{porta}/eco?t={{{{secret:X}}}}")}),
        vec![s],
        vec![],
        &aprov,
        &pasta_vazia(),
        None,
        None,
        "teste",
    )
    .await;
    let corpo = corpo_do_resultado(&res);
    assert_eq!(res["isError"], json!(true));
    assert_eq!(corpo["error"]["code"], json!("upstream_error"));
    assert!(usados.is_empty());
    assert!(!res["content"][0]["text"].as_str().unwrap().contains(VALOR));
}

fn pedido(metodo: &str, url: String) -> PedidoHttpInterno {
    PedidoHttpInterno {
        metodo: metodo.to_string(),
        url,
        cabecalhos: vec![],
        corpo: None,
        tempo_limite_ms: None,
        corpo_cru: false,
    }
}

#[tokio::test]
async fn interno_mascara_com_redacted() {
    let srv = iniciar().await;
    let s = segredo("X", VALOR, vec![srv.host()]);
    let mut p = pedido("POST", srv.url("/ecoar"));
    p.cabecalhos = vec![("Authorization".to_string(), "{{bearer:X}}".to_string())];
    p.corpo = Some("token={{secret:X}}&ok=1".to_string());

    let (res, usados) = executar_interno_com_uso(p, vec![s], vec![], "ai-vault-search").await;
    let r = res.unwrap();
    assert_eq!(usados, vec!["X".to_string()]);
    assert_eq!(r.status, 200);
    assert_eq!(r.corpo, "token=[REDACTED]&ok=1");
    let eco = r.cabecalhos.iter().find(|(k, _)| k == "x-eco").unwrap();
    assert_eq!(eco.1, "Bearer [REDACTED]");
    assert!(!r.truncado);
}

#[tokio::test]
async fn interno_mascara_segredos_que_nao_foram_usados() {
    let srv = iniciar().await;
    let usado = segredo("X", VALOR, vec![srv.host()]);
    let outro = segredo("Y", "outro-valor-de-teste-000000000003", vec![srv.host()]);
    let mut p = pedido("POST", srv.url("/ecoar"));
    p.cabecalhos = vec![("Authorization".to_string(), "{{bearer:X}}".to_string())];
    p.corpo = Some("eco outro-valor-de-teste-000000000003".to_string());

    let (res, _) = executar_interno_com_uso(p, vec![usado, outro], vec![], "m").await;
    assert_eq!(res.unwrap().corpo, "eco [REDACTED]");
}

#[tokio::test]
async fn interno_value_fora_dos_hosts_da_erro_sem_enviar() {
    let srv = iniciar().await;
    let v = valor_guardado(
        "V",
        "valor-do-value-000000000000002",
        vec!["api.exemplo.test".to_string()],
    );
    let p = pedido("GET", srv.url("/eco?q={{secret:V}}"));
    let (res, usados) = executar_interno_com_uso(p, vec![], vec![v], "m").await;
    let erro = res.unwrap_err();
    assert!(erro.contains("V is not allowed for"), "{erro}");
    assert!(erro.contains("allowed hosts"), "{erro}");
    assert!(!erro.contains("valor-do-value"));
    assert!(usados.is_empty());
    assert!(srv.chamadas().is_empty());
}

#[tokio::test]
async fn interno_corpo_cru_recusa_corpo_com_valor_guardado() {
    let srv = iniciar().await;
    let s = segredo("X", VALOR, vec![srv.host()]);
    let mut p = pedido("POST", srv.url("/ecoar"));
    p.corpo = Some(format!("conteudo com {VALOR} dentro"));
    p.corpo_cru = true;
    let (res, _) = executar_interno_com_uso(p, vec![s.clone()], vec![], "m").await;
    let erro = res.unwrap_err();
    assert!(
        erro.contains("The body contains the value of a secret"),
        "{erro}"
    );
    assert!(!erro.contains(VALOR));
    assert!(srv.chamadas().is_empty());

    // Corpo cru sem valor guardado: placeholders ficam como texto e nada é resolvido.
    let mut p = pedido("POST", srv.url("/ecoar"));
    p.corpo = Some("texto {{secret:X}} literal".to_string());
    p.corpo_cru = true;
    let (res, usados) = executar_interno_com_uso(p, vec![s], vec![], "m").await;
    assert_eq!(res.unwrap().corpo, "texto {{secret:X}} literal");
    assert!(usados.is_empty());
}

#[tokio::test]
async fn interno_permite_url_e_corpo_mesmo_com_flags_desligadas() {
    let srv = iniciar().await;
    let mut s = segredo("X", VALOR, vec![srv.host()]);
    s.posicao_url = false;
    s.posicao_corpo = false;
    let mut p = pedido("POST", srv.url("/ecoar?q={{secret:X}}"));
    p.corpo = Some("corpo={{secret:X}}".to_string());

    let res = executar_interno(p, vec![s], vec![], "modulo-nativo")
        .await
        .unwrap();
    assert_eq!(res.status, 200);
    assert_eq!(res.corpo, "corpo=[REDACTED]");
}

#[tokio::test]
async fn corpos_binarios_e_imagem_com_segredo() {
    let srv = iniciar().await;
    let s = segredo("X", VALOR, vec![srv.host()]);
    let aprov = AprovadorTeste::novo(true);

    // image/png sem segredo -> base64
    let (res_png, _) = executar_http_request(
        json!({"url": srv.url("/binario?modo=png")}),
        vec![],
        vec![],
        &aprov,
        &pasta_vazia(),
        None,
        None,
        "teste",
    )
    .await;
    let corpo_png = corpo_do_resultado(&res_png);
    assert_eq!(corpo_png["bodyEncoding"], json!("base64"));
    assert_eq!(corpo_png["bodyBytes"], json!(10));
    let decodificado = BASE64.decode(corpo_png["body"].as_str().unwrap()).unwrap();
    assert_eq!(
        decodificado,
        vec![0x89u8, 0x50, 0x4e, 0x47, 0x0d, 0x0a, 0x1a, 0x0a, 0x00, 0xff]
    );

    // image/png com segredo nos bytes -> omitted e redactions > 0
    let (res_vazado, _) = executar_http_request(
        json!({
            "url": srv.url("/binario?modo=png-vazado"),
            "headers": {"Authorization": "{{bearer:X}}"},
        }),
        vec![s],
        vec![],
        &aprov,
        &pasta_vazia(),
        None,
        None,
        "teste",
    )
    .await;
    let corpo_vazado = corpo_do_resultado(&res_vazado);
    assert_eq!(corpo_vazado["bodyEncoding"], json!("omitted"));
    assert_eq!(corpo_vazado["body"], json!(""));
    assert!(corpo_vazado["redactions"].as_u64().unwrap() > 0);

    // application/pdf -> omitted mantendo bodyBytes
    let (res_pdf, _) = executar_http_request(
        json!({"url": srv.url("/binario?modo=pdf")}),
        vec![],
        vec![],
        &aprov,
        &pasta_vazia(),
        None,
        None,
        "teste",
    )
    .await;
    let corpo_pdf = corpo_do_resultado(&res_pdf);
    assert_eq!(corpo_pdf["bodyEncoding"], json!("omitted"));
    assert_eq!(corpo_pdf["body"], json!(""));
    assert_eq!(corpo_pdf["bodyBytes"], json!(6));
}

#[tokio::test]
async fn redirect_post_302_vira_get_307_outra_origem_para_e_respeita_max_redirects() {
    let srv = iniciar().await;
    let aprov = AprovadorTeste::novo(true);

    // POST -> 302 vira GET sem corpo nem Content-Type
    let (res_302, _) = executar_http_request(
        json!({
            "method": "POST",
            "url": srv.url("/redir-metodo"),
            "headers": {"Content-Type": "application/json"},
            "body": "{\"oi\":1}",
        }),
        vec![],
        vec![],
        &aprov,
        &pasta_vazia(),
        None,
        None,
        "teste",
    )
    .await;
    let corpo_302 = corpo_do_resultado(&res_302);
    assert_eq!(corpo_302["status"], json!(200));
    assert_eq!(corpo_302["body"]["method"], json!("GET"));
    assert_eq!(corpo_302["body"]["body"], json!(""));
    assert_eq!(corpo_302["body"]["hasContentType"], json!(false));

    // POST com segredo no corpo + 307 para outra origem -> recusado (para no 307)
    let s = segredo(
        "X",
        VALOR,
        vec![srv.host(), format!("localhost:{}", srv.porta)],
    );
    let (res_307, _) = executar_http_request(
        json!({
            "method": "POST",
            "url": srv.url("/redir-307-outra"),
            "body": "segredo={{secret:X}}",
        }),
        vec![s],
        vec![],
        &aprov,
        &pasta_vazia(),
        None,
        None,
        "teste",
    )
    .await;
    let corpo_307 = corpo_do_resultado(&res_307);
    assert_eq!(corpo_307["status"], json!(307));

    // Limite máximo de redirecionamentos
    let limites = LimitesHttp {
        redirecionamentos_maximos: 2,
        ..LimitesHttp::default()
    };
    let (res_lim, _) = executar_http_request_com_limites(
        json!({"url": srv.url("/cadeia?n=3")}),
        vec![],
        vec![],
        &aprov,
        &pasta_vazia(),
        limites,
        None,
        None,
        "teste",
    )
    .await;
    assert_eq!(corpo_do_resultado(&res_lim)["status"], json!(302));
}

#[tokio::test]
async fn qualquer_host_pede_aprovacao_no_get_e_acesso_total_nao_pede_no_post() {
    let srv = iniciar().await;
    let mut s_any = segredo("ANY", VALOR, vec![]);
    s_any.qualquer_host = true;
    let aprov_recusa = AprovadorTeste::novo(false);

    let (res_any, _) = executar_http_request(
        json!({"url": srv.url("/eco"), "headers": {"Authorization": "{{bearer:ANY}}"}}),
        vec![s_any],
        vec![],
        &aprov_recusa,
        &pasta_vazia(),
        None,
        None,
        "teste",
    )
    .await;
    assert_eq!(
        corpo_do_resultado(&res_any)["error"]["code"],
        json!("denied")
    );
    assert_eq!(aprov_recusa.chamadas.load(Ordering::SeqCst), 1);

    let mut s_full = segredo("FULL", VALOR, vec![]);
    s_full.acesso_total = true;
    s_full.qualquer_host = true;
    s_full.aprovacao = Aprovacao::Always;
    let (res_full, _) = executar_http_request(
        json!({
            "method": "POST",
            "url": srv.url("/eco"),
            "headers": {"Authorization": "{{bearer:FULL}}"},
        }),
        vec![s_full],
        vec![],
        &aprov_recusa,
        &pasta_vazia(),
        None,
        None,
        "teste",
    )
    .await;
    assert_eq!(res_full["isError"], json!(false));
    assert_eq!(aprov_recusa.chamadas.load(Ordering::SeqCst), 1);
}

#[tokio::test]
async fn save_to_grava_corpo_ja_mascarado() {
    let srv = iniciar().await;
    let pasta = tempfile::tempdir().unwrap();
    let s = segredo("X", VALOR, vec![srv.host()]);
    let aprov = AprovadorTeste::novo(true);

    let (res, _) = executar_http_request(
        json!({
            "url": srv.url("/eco"),
            "headers": {"Authorization": "{{bearer:X}}"},
            "save_to": true,
        }),
        vec![s],
        vec![],
        &aprov,
        pasta.path(),
        None,
        None,
        "teste",
    )
    .await;
    assert_eq!(res["isError"], json!(false));
    let corpo = corpo_do_resultado(&res);
    let caminho = PathBuf::from(corpo["saved_to"].as_str().unwrap());
    let conteudo = std::fs::read_to_string(&caminho).unwrap();
    assert!(!conteudo.contains(VALOR));
    assert_eq!(conteudo, r#"{"auth":"Bearer ***"}"#);
}
