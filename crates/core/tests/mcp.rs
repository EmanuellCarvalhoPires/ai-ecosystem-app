//! Testes de integração do servidor MCP (protocolo, sessões e segurança).

use std::sync::{Arc, Mutex};

use ai_ecosystem_core::clientes::{Autenticador, ClienteContexto};
use ai_ecosystem_core::mcp::{ContextoChamada, Despachante, ErroRpc, Futuro};
use ai_ecosystem_core::servidor::Servidor;
use serde_json::{json, Value};

fn cabecalho_valido() -> String {
    format!("Bearer aie2_{}", "1".repeat(64))
}

struct AutenticadorFalso;

impl Autenticador for AutenticadorFalso {
    fn autenticar(&self, authorization: Option<&str>) -> Option<ClienteContexto> {
        (authorization == Some(cabecalho_valido().as_str())).then(|| ClienteContexto {
            id: "c1".into(),
            nome: "Claude Code".into(),
            agente: "claude-code".into(),
        })
    }
}

#[derive(Default)]
struct DespachanteFalso {
    contextos: Arc<Mutex<Vec<ContextoChamada>>>,
    encerradas: Arc<Mutex<Vec<String>>>,
}

impl Despachante for DespachanteFalso {
    fn instrucoes<'a>(&'a self, _ctx: &'a ContextoChamada) -> Futuro<'a, Option<String>> {
        Box::pin(async { Some("instrucoes falsas".to_owned()) })
    }

    fn listar_tools<'a>(&'a self, _ctx: &'a ContextoChamada) -> Futuro<'a, Result<Value, ErroRpc>> {
        Box::pin(async {
            Ok(json!({"tools": [{"name": "eco", "inputSchema": {"type": "object"}}]}))
        })
    }

    fn chamar_tool<'a>(
        &'a self,
        ctx: &'a ContextoChamada,
        params: Value,
    ) -> Futuro<'a, Result<Value, ErroRpc>> {
        Box::pin(async move {
            self.contextos.lock().unwrap().push(ctx.clone());
            let nome = params
                .get("name")
                .and_then(Value::as_str)
                .unwrap_or_default()
                .to_owned();
            if nome == "falha" {
                return Err(ErroRpc {
                    codigo: -32602,
                    mensagem: "falhou".into(),
                });
            }
            Ok(json!({"content": [{"type": "text", "text": nome}], "isError": false}))
        })
    }

    fn encerrar_sessao<'a>(&'a self, ctx: &'a ContextoChamada) -> Futuro<'a, ()> {
        Box::pin(async move {
            self.encerradas.lock().unwrap().push(ctx.sessao_id.clone());
        })
    }
}

struct Ambiente {
    servidor: Servidor,
    porta: u16,
    http: reqwest::Client,
    contextos: Arc<Mutex<Vec<ContextoChamada>>>,
    encerradas: Arc<Mutex<Vec<String>>>,
}

impl Ambiente {
    async fn subir() -> Self {
        let despachante = DespachanteFalso::default();
        let contextos = despachante.contextos.clone();
        let encerradas = despachante.encerradas.clone();
        let servidor =
            Servidor::iniciar_com_mcp(0, Arc::new(AutenticadorFalso), Arc::new(despachante))
                .await
                .unwrap();
        let porta = servidor.porta();
        let http = reqwest::Client::builder().no_proxy().build().unwrap();
        Self {
            servidor,
            porta,
            http,
            contextos,
            encerradas,
        }
    }

    fn url(&self) -> String {
        format!("http://127.0.0.1:{}/mcp", self.porta)
    }

    fn pedido(&self, sessao: Option<&str>) -> reqwest::RequestBuilder {
        let mut pedido = self
            .http
            .post(self.url())
            .header("Authorization", cabecalho_valido());
        if let Some(sessao) = sessao {
            pedido = pedido.header("Mcp-Session-Id", sessao);
        }
        pedido
    }

    async fn enviar(&self, corpo: Value, sessao: Option<&str>) -> reqwest::Response {
        self.pedido(sessao).json(&corpo).send().await.unwrap()
    }

    /// Faz o initialize e devolve o id da sessão e o result.
    async fn inicializar(&self, versao: &str) -> (String, Value) {
        let resposta = self
            .enviar(
                json!({
                    "jsonrpc": "2.0",
                    "id": 1,
                    "method": "initialize",
                    "params": {
                        "protocolVersion": versao,
                        "capabilities": {},
                        "clientInfo": {"name": "teste", "version": "1.0"}
                    }
                }),
                None,
            )
            .await;
        assert_eq!(resposta.status(), 200);
        let sessao = resposta
            .headers()
            .get("mcp-session-id")
            .expect("initialize devolve Mcp-Session-Id")
            .to_str()
            .unwrap()
            .to_owned();
        let corpo: Value = resposta.json().await.unwrap();
        (sessao, corpo["result"].clone())
    }

    async fn chamar(&self, nome: &str, sessao: Option<&str>) -> Value {
        let resposta = self
            .enviar(
                json!({
                    "jsonrpc": "2.0",
                    "id": 7,
                    "method": "tools/call",
                    "params": {"name": nome, "arguments": {}}
                }),
                sessao,
            )
            .await;
        assert_eq!(resposta.status(), 200);
        resposta.json().await.unwrap()
    }
}

#[tokio::test]
async fn initialize_devolve_sessao_versao_e_instrucoes() {
    let amb = Ambiente::subir().await;
    let (sessao, result) = amb.inicializar("2025-03-26").await;
    assert!(!sessao.is_empty());
    assert_eq!(result["protocolVersion"], "2025-03-26");
    assert_eq!(result["instructions"], "instrucoes falsas");
    assert_eq!(result["serverInfo"]["name"], "ai-ecosystem-2");
    assert_eq!(result["serverInfo"]["version"], ai_ecosystem_core::VERSAO);
    assert_eq!(result["capabilities"]["tools"]["listChanged"], false);

    let (outra, result) = amb.inicializar("1999-01-01").await;
    assert_ne!(sessao, outra);
    assert_eq!(result["protocolVersion"], "2025-06-18");
    amb.servidor.parar().await;
}

#[tokio::test]
async fn tools_list_e_call_passam_pelo_despachante() {
    let amb = Ambiente::subir().await;
    let (sessao, _) = amb.inicializar("2025-06-18").await;

    let resposta = amb
        .enviar(
            json!({"jsonrpc": "2.0", "id": 2, "method": "tools/list"}),
            Some(&sessao),
        )
        .await;
    assert_eq!(resposta.status(), 200);
    assert!(resposta
        .headers()
        .get("content-type")
        .unwrap()
        .to_str()
        .unwrap()
        .starts_with("application/json"));
    let corpo: Value = resposta.json().await.unwrap();
    assert_eq!(
        corpo,
        json!({
            "jsonrpc": "2.0",
            "id": 2,
            "result": {"tools": [{"name": "eco", "inputSchema": {"type": "object"}}]}
        })
    );

    let corpo = amb.chamar("eco", Some(&sessao)).await;
    assert_eq!(
        corpo,
        json!({
            "jsonrpc": "2.0",
            "id": 7,
            "result": {"content": [{"type": "text", "text": "eco"}], "isError": false}
        })
    );
    let contextos = amb.contextos.lock().unwrap().clone();
    assert_eq!(contextos.len(), 1);
    assert_eq!(contextos[0].sessao_id, sessao);
    assert_eq!(contextos[0].cliente.id, "c1");
    assert_eq!(contextos[0].client_info["name"], "teste");
    assert_eq!(contextos[0].versao_protocolo, "2025-06-18");
    amb.servidor.parar().await;
}

#[tokio::test]
async fn duas_sessoes_tem_ids_diferentes() {
    let amb = Ambiente::subir().await;
    let (primeira, _) = amb.inicializar("2025-06-18").await;
    let (segunda, _) = amb.inicializar("2025-06-18").await;
    assert_ne!(primeira, segunda);
    amb.chamar("eco", Some(&primeira)).await;
    amb.chamar("eco", Some(&segunda)).await;
    let contextos = amb.contextos.lock().unwrap().clone();
    assert_eq!(contextos.len(), 2);
    assert_eq!(contextos[0].sessao_id, primeira);
    assert_eq!(contextos[1].sessao_id, segunda);
    assert_ne!(contextos[0].sessao_id, contextos[1].sessao_id);
    amb.servidor.parar().await;
}

#[tokio::test]
async fn cabecalho_de_sessao_externa_vira_sessao_exibida() {
    let amb = Ambiente::subir().await;
    let (sessao, _) = amb.inicializar("2025-06-18").await;
    let resposta = amb
        .pedido(Some(&sessao))
        .header("X-Claude-Code-Session-Id", "externa-123")
        .json(&json!({
            "jsonrpc": "2.0",
            "id": 3,
            "method": "tools/call",
            "params": {"name": "eco"}
        }))
        .send()
        .await
        .unwrap();
    assert_eq!(resposta.status(), 200);
    let contextos = amb.contextos.lock().unwrap().clone();
    assert_eq!(contextos.len(), 1);
    assert_eq!(contextos[0].sessao_id, sessao);
    assert_eq!(contextos[0].sessao_externa.as_deref(), Some("externa-123"));
    assert_eq!(contextos[0].sessao_exibida(), "externa-123");
    amb.servidor.parar().await;
}

#[tokio::test]
async fn sessao_desconhecida_nao_da_erro() {
    let amb = Ambiente::subir().await;
    let resposta = amb
        .enviar(
            json!({
                "jsonrpc": "2.0",
                "id": 4,
                "method": "tools/call",
                "params": {"name": "eco"}
            }),
            Some("nao-existe"),
        )
        .await;
    assert_eq!(resposta.status(), 200);
    assert!(resposta.headers().get("mcp-session-id").is_none());
    let corpo: Value = resposta.json().await.unwrap();
    assert_eq!(corpo["result"]["content"][0]["text"], "eco");

    // Sem cabeçalho de sessão também funciona.
    let corpo = amb.chamar("eco", None).await;
    assert_eq!(corpo["result"]["isError"], false);

    let contextos = amb.contextos.lock().unwrap().clone();
    assert_eq!(contextos.len(), 2);
    assert_ne!(contextos[0].sessao_id, "nao-existe");
    assert!(!contextos[0].sessao_id.is_empty());
    assert_eq!(contextos[0].versao_protocolo, "2025-06-18");
    assert_eq!(contextos[0].client_info, json!({}));
    assert_eq!(contextos[0].sessao_exibida(), contextos[0].sessao_id);
    amb.servidor.parar().await;
}

#[tokio::test]
async fn host_errado_421() {
    let amb = Ambiente::subir().await;
    let resposta = amb
        .pedido(None)
        .header("Host", format!("exemplo.com:{}", amb.porta))
        .json(&json!({"jsonrpc": "2.0", "id": 1, "method": "ping"}))
        .send()
        .await
        .unwrap();
    assert_eq!(resposta.status(), 421);
    assert_eq!(resposta.text().await.unwrap(), "Host não permitido.");

    // localhost na porta certa é aceito.
    let resposta = amb
        .pedido(None)
        .header("Host", format!("localhost:{}", amb.porta))
        .json(&json!({"jsonrpc": "2.0", "id": 1, "method": "ping"}))
        .send()
        .await
        .unwrap();
    assert_eq!(resposta.status(), 200);
    amb.servidor.parar().await;
}

#[tokio::test]
async fn origin_403() {
    let amb = Ambiente::subir().await;
    let resposta = amb
        .pedido(None)
        .header("Origin", "http://exemplo.com")
        .json(&json!({"jsonrpc": "2.0", "id": 1, "method": "ping"}))
        .send()
        .await
        .unwrap();
    assert_eq!(resposta.status(), 403);
    assert_eq!(resposta.text().await.unwrap(), "Origem não permitida.");
    amb.servidor.parar().await;
}

#[tokio::test]
async fn token_invalido_403_sem_oauth_em_portugues() {
    let amb = Ambiente::subir().await;
    for authorization in [Some("Bearer aie2_errado"), None] {
        let mut pedido = amb.http.post(amb.url());
        if let Some(valor) = authorization {
            pedido = pedido.header("Authorization", valor);
        }
        let resposta = pedido
            .json(&json!({"jsonrpc": "2.0", "id": 1, "method": "ping"}))
            .send()
            .await
            .unwrap();
        assert_eq!(resposta.status(), 403);
        assert!(resposta.headers().get("www-authenticate").is_none());
        let corpo: Value = resposta.json().await.unwrap();
        assert_eq!(corpo["error"]["code"], -32001);
        assert_eq!(corpo["id"], Value::Null);
        assert!(corpo["error"]["message"]
            .as_str()
            .unwrap()
            .contains("Token ausente ou inválido"));
    }
    assert!(amb.contextos.lock().unwrap().is_empty());
    amb.servidor.parar().await;
}

#[tokio::test]
async fn json_invalido_400() {
    let amb = Ambiente::subir().await;
    let resposta = amb
        .pedido(None)
        .header("Content-Type", "application/json")
        .body("{nao e json")
        .send()
        .await
        .unwrap();
    assert_eq!(resposta.status(), 400);
    let corpo: Value = resposta.json().await.unwrap();
    assert_eq!(
        corpo,
        json!({"jsonrpc": "2.0", "id": null, "error": {"code": -32700, "message": "JSON inválido."}})
    );
    amb.servidor.parar().await;
}

#[tokio::test]
async fn lote_responde_so_aos_pedidos() {
    let amb = Ambiente::subir().await;
    let resposta = amb
        .enviar(
            json!([
                {"jsonrpc": "2.0", "id": 1, "method": "ping"},
                {"jsonrpc": "2.0", "method": "notifications/initialized"},
                {"jsonrpc": "2.0", "id": "b", "method": "tools/list"},
                {"jsonrpc": "2.0", "id": 99, "result": {}}
            ]),
            None,
        )
        .await;
    assert_eq!(resposta.status(), 200);
    let corpo: Value = resposta.json().await.unwrap();
    assert_eq!(
        corpo,
        json!([
            {"jsonrpc": "2.0", "id": 1, "result": {}},
            {
                "jsonrpc": "2.0",
                "id": "b",
                "result": {"tools": [{"name": "eco", "inputSchema": {"type": "object"}}]}
            }
        ])
    );
    amb.servidor.parar().await;
}

#[tokio::test]
async fn so_notificacao_202() {
    let amb = Ambiente::subir().await;
    let resposta = amb
        .enviar(
            json!({"jsonrpc": "2.0", "method": "notifications/initialized"}),
            None,
        )
        .await;
    assert_eq!(resposta.status(), 202);
    assert!(resposta.bytes().await.unwrap().is_empty());

    // Lote só com notificação e resposta do cliente também dá 202.
    let resposta = amb
        .enviar(
            json!([
                {"jsonrpc": "2.0", "method": "notifications/cancelled", "params": {}},
                {"jsonrpc": "2.0", "id": 5, "result": {}}
            ]),
            None,
        )
        .await;
    assert_eq!(resposta.status(), 202);
    assert!(resposta.bytes().await.unwrap().is_empty());
    assert!(amb.contextos.lock().unwrap().is_empty());
    amb.servidor.parar().await;
}

#[tokio::test]
async fn metodo_desconhecido_32601() {
    let amb = Ambiente::subir().await;
    let resposta = amb
        .enviar(
            json!({"jsonrpc": "2.0", "id": 8, "method": "foo/bar"}),
            None,
        )
        .await;
    assert_eq!(resposta.status(), 200);
    let corpo: Value = resposta.json().await.unwrap();
    assert_eq!(
        corpo,
        json!({
            "jsonrpc": "2.0",
            "id": 8,
            "error": {"code": -32601, "message": "Método não suportado: foo/bar"}
        })
    );

    // Listas vazias de resources e prompts.
    let resposta = amb
        .enviar(
            json!([
                {"jsonrpc": "2.0", "id": 1, "method": "resources/list"},
                {"jsonrpc": "2.0", "id": 2, "method": "resources/templates/list"},
                {"jsonrpc": "2.0", "id": 3, "method": "prompts/list"}
            ]),
            None,
        )
        .await;
    let corpo: Value = resposta.json().await.unwrap();
    assert_eq!(corpo[0]["result"], json!({"resources": []}));
    assert_eq!(corpo[1]["result"], json!({"resourceTemplates": []}));
    assert_eq!(corpo[2]["result"], json!({"prompts": []}));
    amb.servidor.parar().await;
}

#[tokio::test]
async fn erro_do_despachante_vira_erro_rpc() {
    let amb = Ambiente::subir().await;
    let corpo = amb.chamar("falha", None).await;
    assert_eq!(
        corpo,
        json!({
            "jsonrpc": "2.0",
            "id": 7,
            "error": {"code": -32602, "message": "falhou"}
        })
    );
    amb.servidor.parar().await;
}

#[tokio::test]
async fn get_405() {
    let amb = Ambiente::subir().await;
    let resposta = amb
        .http
        .get(amb.url())
        .header("Authorization", cabecalho_valido())
        .send()
        .await
        .unwrap();
    assert_eq!(resposta.status(), 405);
    assert_eq!(resposta.headers().get("allow").unwrap(), "POST, DELETE");
    amb.servidor.parar().await;
}

#[tokio::test]
async fn delete_encerra_sessao() {
    let amb = Ambiente::subir().await;
    let (sessao, _) = amb.inicializar("2025-06-18").await;

    // Sem token não encerra.
    let resposta = amb
        .http
        .delete(amb.url())
        .header("Mcp-Session-Id", &sessao)
        .send()
        .await
        .unwrap();
    assert_eq!(resposta.status(), 403);
    assert!(amb.encerradas.lock().unwrap().is_empty());

    let resposta = amb
        .http
        .delete(amb.url())
        .header("Authorization", cabecalho_valido())
        .header("Mcp-Session-Id", &sessao)
        .send()
        .await
        .unwrap();
    assert_eq!(resposta.status(), 200);
    assert!(resposta.bytes().await.unwrap().is_empty());
    assert_eq!(amb.encerradas.lock().unwrap().clone(), vec![sessao.clone()]);

    // A sessão sumiu: o próximo pedido com ela ganha uma sessão implícita nova.
    amb.chamar("eco", Some(&sessao)).await;
    let contextos = amb.contextos.lock().unwrap().clone();
    assert_ne!(contextos[0].sessao_id, sessao);

    // Encerrar de novo (sessão inexistente) também dá 200, sem chamar o despachante.
    let resposta = amb
        .http
        .delete(amb.url())
        .header("Authorization", cabecalho_valido())
        .header("Mcp-Session-Id", &sessao)
        .send()
        .await
        .unwrap();
    assert_eq!(resposta.status(), 200);
    assert_eq!(amb.encerradas.lock().unwrap().len(), 1);
    amb.servidor.parar().await;
}

#[tokio::test]
async fn saude_continua_respondendo() {
    let amb = Ambiente::subir().await;
    let resposta = amb
        .http
        .get(format!("http://127.0.0.1:{}/saude", amb.porta))
        .send()
        .await
        .unwrap();
    assert_eq!(resposta.status(), 200);
    let corpo: Value = resposta.json().await.unwrap();
    assert_eq!(
        corpo,
        json!({"status": "ok", "versao": ai_ecosystem_core::VERSAO})
    );
    amb.servidor.parar().await;
}
