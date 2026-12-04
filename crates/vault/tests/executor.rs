//! Testes de integração da ponte [`ExecutorTools`] exposta pelo módulo `vault`.

use std::fs;
use std::net::SocketAddr;
use std::path::Path;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use ai_ecosystem_core::compartilhado::ServicosCompartilhados;
use ai_ecosystem_core::cripto::Chave;
use ai_ecosystem_core::nativos::{ContextoModulo, FabricaModulo};
use ai_ecosystem_vault::modelo::{Aprovacao, NovoSegredo, TipoSegredo, ValorSecreto};
use ai_ecosystem_vault::servico::{AlcaSegredos, FabricaSegredos};
use axum::extract::{Path as AxumPath, State};
use axum::http::{header, HeaderMap};
use axum::response::IntoResponse;
use axum::routing::get;
use axum::Router;
use rusqlite::Connection;
use serde_json::{json, Value};
use tempfile::TempDir;

const SEGREDO_EXECUTOR: &str = "tok_executor_segredo_nao_vazar_8842";

#[derive(Default)]
struct EstadoServidor {
    chamadas: Mutex<Vec<String>>,
    auths: Mutex<Vec<String>>,
}

struct ServidorTeste {
    porta: u16,
    estado: Arc<EstadoServidor>,
}

impl ServidorTeste {
    fn url_base(&self) -> String {
        format!("http://127.0.0.1:{}", self.porta)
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

async fn rota_item(
    State(estado): State<Arc<EstadoServidor>>,
    AxumPath(item_id): AxumPath<String>,
    headers: HeaderMap,
) -> impl IntoResponse {
    estado
        .chamadas
        .lock()
        .unwrap()
        .push(format!("/items/{item_id}"));
    let auth = headers
        .get(header::AUTHORIZATION)
        .and_then(|v| v.to_str().ok())
        .unwrap_or("")
        .to_string();
    if !auth.is_empty() {
        estado.auths.lock().unwrap().push(auth.clone());
    }
    (
        [(header::CONTENT_TYPE, "application/json")],
        json!({ "id": item_id, "echoAuth": auth }).to_string(),
    )
}

async fn iniciar_servidor() -> ServidorTeste {
    let estado = Arc::new(EstadoServidor::default());
    let app = Router::new()
        .route("/items/{itemId}", get(rota_item))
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

fn contexto_teste(cofre: &Path, dados: &Path) -> ContextoModulo {
    ContextoModulo {
        pasta_cofre: cofre.to_path_buf(),
        pasta_dados: dados.to_path_buf(),
        pastas_projeto: Vec::new(),
        limite_resposta: 32_768,
        chave: Some(Chave::de_bytes([11; 32])),
        aprovacoes: None,
        espera_aprovacao: Duration::from_secs(5),
        servicos: ServicosCompartilhados::novo(),
    }
}

fn criar_fixture_api(raiz: &Path, url_base: &str) {
    let pasta_db = raiz.join("MCP").join("Teste");
    fs::create_dir_all(&pasta_db).unwrap();
    let conn = Connection::open(pasta_db.join("teste.db")).unwrap();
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
            'teste/instance', 'instance', NULL, NULL, 1, 1, '2026-01-01T00:00:00Z',
            NULL, '1.0', NULL, '2026-01-01T00:00:00Z'
        );

        CREATE TABLE requests (
            id TEXT, title TEXT, method TEXT, path TEXT, category TEXT,
            writes_data INTEGER, doc_url TEXT, description TEXT,
            parameters_schema TEXT, body_schema TEXT, tags TEXT
        );
        INSERT INTO requests VALUES (
            'req_get', 'Get item', 'GET', '/items/{{param:itemId}}', 'Items', 0, NULL,
            '```http\nGET {{service.url}}/items/{{param:itemId}}\nAuthorization: {{service.auth_token}}\nAccept: application/json\n```',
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
        "---\ntags:\n  - teste/instance\nurl: {url_base}\nauth_token: \"{{{{bearer:TESTE_BEARER}}}}\"\n---\nInstância de teste.\n"
    );
    fs::write(pasta_instancias.join("Servico - Principal.md"), nota).unwrap();
}

#[tokio::test]
async fn executor_do_cofre_recusa_tool_desconhecida() {
    let cofre = TempDir::new().unwrap();
    let dados = TempDir::new().unwrap();
    let alca = AlcaSegredos::nova();
    let fabrica = FabricaSegredos { alca };
    let modulo = fabrica
        .abrir(&contexto_teste(cofre.path(), dados.path()))
        .unwrap();

    let executor = modulo
        .executor_tools()
        .expect("módulo vault aberto deve fornecer ExecutorTools");

    // Sem catálogo carregado no cofre, não entra em panic e mantém a mensagem esperada.
    let res_sem_catalogo = executor
        .executar("jira_inexistente", json!({}), "ai-kanban")
        .await;
    assert_eq!(res_sem_catalogo["isError"], json!(true));
    let txt_sem_cat = res_sem_catalogo["content"][0]["text"].as_str().unwrap();
    let corpo_sem_cat: Value = serde_json::from_str(txt_sem_cat).unwrap();
    let msg_sem_cat = corpo_sem_cat["error"]["message"].as_str().unwrap();
    assert!(
        msg_sem_cat.contains("There is no vault tool named \"jira_inexistente\""),
        "mensagem inesperada: {msg_sem_cat}"
    );
    assert_eq!(
        res_sem_catalogo["structuredContent"]["error"]["code"],
        json!("unknown_tool")
    );
    assert_eq!(
        res_sem_catalogo["structuredContent"]["error"]["message"],
        json!(msg_sem_cat)
    );

    // Com catálogo carregado, ferramenta ausente também mantém o formato padrão do cofre.
    let cofre_com_cat = TempDir::new().unwrap();
    let dados_com_cat = TempDir::new().unwrap();
    criar_fixture_api(cofre_com_cat.path(), "http://127.0.0.1:9");
    let fabrica_cat = FabricaSegredos {
        alca: AlcaSegredos::nova(),
    };
    let modulo_cat = fabrica_cat
        .abrir(&contexto_teste(cofre_com_cat.path(), dados_com_cat.path()))
        .unwrap();
    let executor_cat = modulo_cat.executor_tools().unwrap();

    let res_desconhecida = executor_cat
        .executar("nao_existe_no_catalogo", json!({}), "ai-templates")
        .await;
    assert_eq!(res_desconhecida["isError"], json!(true));
    let txt = res_desconhecida["content"][0]["text"].as_str().unwrap();
    let corpo: Value = serde_json::from_str(txt).unwrap();
    let msg = corpo["error"]["message"].as_str().unwrap();
    assert!(
        msg.contains("There is no vault tool named \"nao_existe_no_catalogo\""),
        "mensagem inesperada: {msg}"
    );
}

#[tokio::test]
async fn executor_do_cofre_travado_devolve_erro_claro() {
    let cofre = TempDir::new().unwrap();
    let dados = TempDir::new().unwrap();
    let alca = AlcaSegredos::nova();
    let fabrica = FabricaSegredos { alca: alca.clone() };
    let modulo = fabrica
        .abrir(&contexto_teste(cofre.path(), dados.path()))
        .unwrap();

    let executor = modulo
        .executor_tools()
        .expect("módulo vault aberto deve fornecer ExecutorTools");

    // 1. Trava a fábrica mantendo ainda uma referência ao módulo na memória.
    fabrica.fechar();
    assert!(alca.servico().is_none());

    let res_travado = executor
        .executar("teste_get", json!({ "itemId": "1" }), "ai-kanban")
        .await;
    assert_eq!(res_travado["isError"], json!(true));
    assert_eq!(
        res_travado["structuredContent"]["error"]["code"],
        json!("vault_locked")
    );
    let msg = res_travado["structuredContent"]["error"]["message"]
        .as_str()
        .unwrap();
    assert!(
        msg.to_lowercase().contains("travado"),
        "mensagem deveria indicar cofre travado: {msg}"
    );

    // 2. Solta completamente o módulo aberto e garante que não dá panic nem vaza acesso.
    drop(modulo);
    let res_solto = executor
        .executar("teste_get", json!({ "itemId": "1" }), "ai-templates")
        .await;
    assert_eq!(res_solto["isError"], json!(true));
    assert_eq!(
        res_solto["structuredContent"]["error"]["code"],
        json!("vault_locked")
    );
}

#[tokio::test]
async fn executor_do_cofre_executa_tool_de_api_com_redacao_e_politica_de_host() {
    let srv = iniciar_servidor().await;
    let cofre = TempDir::new().unwrap();
    let dados = TempDir::new().unwrap();
    criar_fixture_api(cofre.path(), &srv.url_base());

    let alca = AlcaSegredos::nova();
    let fabrica = FabricaSegredos { alca: alca.clone() };
    let modulo = fabrica
        .abrir(&contexto_teste(cofre.path(), dados.path()))
        .unwrap();

    // Segredo com política de host incompatível precisa bloquear antes de mandar HTTP.
    let servico = alca.servico().unwrap();
    servico
        .criar_segredo(NovoSegredo {
            nome: "TESTE_BEARER".to_string(),
            tipo: TipoSegredo::Token,
            usuario: None,
            valor: ValorSecreto::novo(SEGREDO_EXECUTOR),
            descricao: "Token para testar executor".to_string(),
            hosts_permitidos: vec!["outro-host.invalid".to_string()],
            qualquer_host: false,
            acesso_total: false,
            http_localhost: true,
            posicao_url: true,
            posicao_corpo: true,
            aprovacao: Aprovacao::Never,
        })
        .unwrap();

    let executor = modulo.executor_tools().unwrap();
    let bloqueado: Value = executor
        .executar(
            "teste_get",
            json!({ "instance": "Servico - Principal", "itemId": "99" }),
            "ai-kanban",
        )
        .await;
    assert_eq!(bloqueado["isError"], json!(true));
    assert!(
        srv.chamadas().is_empty(),
        "não deveria disparar HTTP fora do host permitido"
    );

    // Libera o host local e verifica execução real, redação e marcação de uso.
    servico.remover_segredo("TESTE_BEARER").unwrap();
    servico
        .criar_segredo(NovoSegredo {
            nome: "TESTE_BEARER".to_string(),
            tipo: TipoSegredo::Token,
            usuario: None,
            valor: ValorSecreto::novo(SEGREDO_EXECUTOR),
            descricao: "Token para testar executor".to_string(),
            hosts_permitidos: vec![srv.host()],
            qualquer_host: false,
            acesso_total: false,
            http_localhost: true,
            posicao_url: true,
            posicao_corpo: true,
            aprovacao: Aprovacao::Never,
        })
        .unwrap();

    let ok_res = executor
        .executar(
            "teste_get",
            json!({ "instance": "Servico - Principal", "itemId": "42" }),
            "ai-kanban",
        )
        .await;
    assert_eq!(ok_res["isError"], json!(false), "ok_res={ok_res}");
    assert_eq!(srv.chamadas(), vec!["/items/42".to_string()]);
    assert_eq!(srv.auths(), vec![format!("Bearer {SEGREDO_EXECUTOR}")]);

    let texto = ok_res["content"][0]["text"].as_str().unwrap();
    assert!(
        !texto.contains(SEGREDO_EXECUTOR),
        "segredo vazou na resposta do executor: {texto}"
    );
    assert_eq!(ok_res["structuredContent"]["json"]["id"], json!("42"));
    assert_eq!(
        ok_res["structuredContent"]["json"]["echoAuth"],
        json!("Bearer ***")
    );

    let resumo = servico
        .resumo_segredos()
        .into_iter()
        .find(|s| s.nome == "TESTE_BEARER")
        .unwrap();
    assert!(resumo.usado_em.is_some());
}
