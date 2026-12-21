//! Ponta a ponta pelo servidor MCP do app: serviço destravado com a fábrica do Aprendizado, as
//! tools no catálogo federado e uma chamada por `tools_run`. Pastas temporárias e tokens
//! inventados; nunca toca o cofre real.

use std::sync::Arc;

use ai_ecosystem_aprendizado::{AlcaAprendizado, FabricaAprendizado, MODULO};
use ai_ecosystem_core::nativos::FabricaModulo;
use ai_ecosystem_core::servico::Servico;
use serde_json::{json, Value};

const SENHA: &str = "senha-de-teste-1";

fn porta_livre() -> u16 {
    let ouvinte = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    ouvinte.local_addr().unwrap().port()
}

async fn post(
    http: &reqwest::Client,
    porta: u16,
    token: &str,
    sessao: Option<&str>,
    corpo: Value,
) -> reqwest::Response {
    let mut pedido = http
        .post(format!("http://127.0.0.1:{porta}/mcp"))
        .header("Authorization", format!("Bearer {token}"))
        .json(&corpo);
    if let Some(sessao) = sessao {
        pedido = pedido.header("Mcp-Session-Id", sessao);
    }
    pedido.send().await.unwrap()
}

#[tokio::test]
async fn memory_tools_estao_no_catalogo_e_respondem_pelo_mcp() {
    let dados = tempfile::tempdir().unwrap();
    let cofre = tempfile::tempdir().unwrap();
    let alca = AlcaAprendizado::nova();
    let fabricas: Vec<Arc<dyn FabricaModulo>> = vec![Arc::new(FabricaAprendizado {
        alca: Arc::clone(&alca),
        pasta_pessoal: None,
        notificacoes: None,
    })];
    let mut servico = Servico::com_fabricas(dados.path().to_path_buf(), fabricas).unwrap();
    servico
        .configurar(cofre.path().to_path_buf(), u32::from(porta_livre()), SENHA)
        .await
        .unwrap();
    assert!(servico.esta_destravado());
    assert!(
        servico
            .estado_nativos()
            .iter()
            .any(|e| e.modulo == MODULO && e.aberto),
        "o módulo Aprendizado abre com o serviço"
    );
    assert!(alca.obter().is_some());

    let token = servico.emitir_token("Claude Code", "claude-code").unwrap();
    let porta = servico.porta_servico().unwrap();
    let http = reqwest::Client::builder().no_proxy().build().unwrap();

    let inicio = post(
        &http,
        porta,
        &token,
        None,
        json!({"jsonrpc": "2.0", "id": 1, "method": "initialize", "params": {
            "protocolVersion": "2025-06-18", "capabilities": {},
            "clientInfo": {"name": "claude-code", "version": "1"}}}),
    )
    .await;
    assert_eq!(inicio.status(), 200);
    let sessao = inicio
        .headers()
        .get("mcp-session-id")
        .unwrap()
        .to_str()
        .unwrap()
        .to_string();

    let chamar = |nome: &'static str, args: Value| {
        let http = http.clone();
        let token = token.clone();
        let sessao = sessao.clone();
        async move {
            let r = post(
                &http,
                porta,
                &token,
                Some(&sessao),
                json!({"jsonrpc": "2.0", "id": 2, "method": "tools/call",
                       "params": {"name": nome, "arguments": args}}),
            )
            .await;
            assert_eq!(r.status(), 200);
            r.json::<Value>().await.unwrap()
        }
    };

    let busca = chamar("search", json!({"tools": true, "terms": "memory_mutate"})).await;
    let texto_busca = busca["result"]["content"][0]["text"]
        .as_str()
        .unwrap_or_default()
        .to_string();
    assert!(texto_busca.contains("memory_mutate"), "{texto_busca}");

    let r = chamar(
        "tools_run",
        json!({"id": "memory_mutate", "args": {"scope": "user", "action": "add", "content": "Fala português."}}),
    )
    .await;
    assert_ne!(r["result"]["isError"], json!(true), "{r}");
    let gravado = std::fs::read_to_string(cofre.path().join("Knowledge/Memoria/USER.md")).unwrap();
    assert_eq!(gravado, "Fala português.\n");

    let r = chamar("tools_run", json!({"id": "memory_status", "args": {}})).await;
    let texto = r["result"]["content"][0]["text"].as_str().unwrap();
    assert!(texto.contains("\"caracteres\": 15"), "{texto}");

    servico.encerrar().await.unwrap();
}
