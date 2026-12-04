//! Testes de integração do porteiro: o app de pé (Servico) falando com um plugin falso.

use std::collections::BTreeMap;
use std::path::Path;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex, RwLock};
use std::time::{Duration, Instant};

use ai_ecosystem_core::clientes::{derivar_chave, ClienteContexto, Clientes};
use ai_ecosystem_core::mcp::{ContextoChamada, Despachante};
use ai_ecosystem_core::politicas::{Acao, NovaRegra};
use ai_ecosystem_core::porteiro::{
    Aprovacoes, ConfigPorteiro, DecisaoAprovacao, PedidoAprovacao, Porteiro,
    ESPERA_APROVACAO_PADRAO, LIMITE_DECIDIDAS,
};
use ai_ecosystem_core::registro::RegistradorUso;
use ai_ecosystem_core::servico::Servico;
use ai_ecosystem_core::uso::{self, ChamadaRegistrada, FiltroChamadas};
use axum::body::Bytes;
use axum::extract::State;
use axum::http::{HeaderMap, HeaderValue, StatusCode};
use axum::response::{IntoResponse, Response};
use axum::routing::post;
use axum::Router;
use rusqlite::Connection;
use serde_json::{json, Value};

const SENHA: &str = "senha-de-teste";

const CRIAR_TOOLS: &str = "CREATE TABLE IF NOT EXISTS tools (name TEXT PRIMARY KEY, module_id TEXT NOT NULL, title TEXT, description TEXT NOT NULL DEFAULT '', categoria TEXT NOT NULL DEFAULT '', resumo TEXT NOT NULL DEFAULT '', efeito TEXT NOT NULL DEFAULT 'externo', exposicao TEXT NOT NULL DEFAULT 'indice', aprovacao TEXT, input_schema TEXT, hash TEXT NOT NULL, updated_at INTEGER NOT NULL, kind TEXT NOT NULL DEFAULT 'tool', exemplo_json TEXT)";

fn token_plugin() -> String {
    format!("aie_{}", "0".repeat(64))
}

/// Pede uma porta livre ao sistema e a solta em seguida.
fn porta_livre() -> u16 {
    let ouvinte = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    ouvinte.local_addr().unwrap().port()
}

/// Grava uma tool no tools.db do módulo, criando o banco se preciso.
fn inserir_tool(
    cofre: &Path,
    modulo: &str,
    nome: &str,
    resumo: &str,
    exposicao: &str,
    schema: Option<&str>,
) {
    let pasta = cofre.join(".obsidian").join("plugins").join(modulo);
    std::fs::create_dir_all(&pasta).unwrap();
    let conexao = Connection::open(pasta.join("tools.db")).unwrap();
    conexao.execute_batch(CRIAR_TOOLS).unwrap();
    conexao
        .execute(
            "INSERT INTO tools (name, module_id, description, resumo, exposicao, input_schema, hash, updated_at) VALUES (?1, ?2, ?3, ?4, ?5, ?6, 'h', 0)",
            rusqlite::params![nome, modulo, format!("Descrição de {nome}"), resumo, exposicao, schema],
        )
        .unwrap();
}

/// Cofre falso: data.json do plugin apontando para a porta dada e tools.db de quatro módulos.
fn cofre_de_teste(porta_plugin: u16) -> tempfile::TempDir {
    let cofre = tempfile::tempdir().unwrap();
    let pasta = cofre
        .path()
        .join(".obsidian")
        .join("plugins")
        .join("ai-ecosystem");
    std::fs::create_dir_all(&pasta).unwrap();
    std::fs::write(
        pasta.join("data.json"),
        json!({ "lastPort": porta_plugin }).to_string(),
    )
    .unwrap();

    let c = cofre.path();
    inserir_tool(
        c,
        "ai-kanban",
        "kanban_list_boards",
        "Lista quadros",
        "indice",
        None,
    );
    inserir_tool(
        c,
        "ai-kanban",
        "kanban_get_board",
        "Lê um quadro",
        "indice",
        None,
    );
    inserir_tool(
        c,
        "ai-log-manager",
        "logs_set",
        "Grava o log",
        "indice",
        None,
    );
    inserir_tool(
        c,
        "ai-log-manager",
        "logs_status",
        "Estado do log",
        "indice",
        None,
    );
    inserir_tool(
        c,
        "ai-log-manager",
        "logs_create",
        "Obsoleta: use logs_set (mesmos argumentos)",
        "indice",
        None,
    );
    inserir_tool(
        c,
        "ai-git-tools",
        "git_status",
        "Estado do repositório",
        "indice",
        Some(r#"{"type":"object","properties":{"caminho":{"type":"string"}}}"#),
    );
    inserir_tool(
        c,
        "ai-kanban",
        "kanban_arquivo",
        "Lê um arquivo do quadro",
        "indice",
        Some(r#"{"type":"object","properties":{"caminho":{"type":"string"}}}"#),
    );
    inserir_tool(
        c,
        "ai-vault-search",
        "search",
        "Busca no cofre",
        "fixa",
        None,
    );
    for (nome, exposicao) in [
        ("find", "fixa"),
        ("get_section", "fixa"),
        ("read_table", "fixa"),
        ("list_files", "indice"),
        ("list_folders", "indice"),
        ("list_tags", "indice"),
        ("recent_notes", "indice"),
    ] {
        inserir_tool(c, "ai-vault-search", nome, "Tool do cofre", exposicao, None);
    }
    cofre
}

/// O que o plugin falso viu.
#[derive(Default)]
struct VistoPeloPlugin {
    chamadas: AtomicUsize,
    authorization: Mutex<Option<String>>,
    params: Mutex<Option<Value>>,
}

impl VistoPeloPlugin {
    fn chamadas(&self) -> usize {
        self.chamadas.load(Ordering::SeqCst)
    }

    fn params(&self) -> Value {
        self.params.lock().unwrap().clone().unwrap_or(Value::Null)
    }

    fn authorization(&self) -> Option<String> {
        self.authorization.lock().unwrap().clone()
    }
}

async fn mcp_falso(
    State(visto): State<Arc<VistoPeloPlugin>>,
    cabecalhos: HeaderMap,
    corpo: Bytes,
) -> Response {
    let pedido: Value = serde_json::from_slice(&corpo).unwrap_or(Value::Null);
    let id = pedido.get("id").cloned().unwrap_or(Value::Null);
    match pedido.get("method").and_then(Value::as_str) {
        Some("initialize") => {
            let resposta = json!({
                "jsonrpc": "2.0",
                "id": id,
                "result": {
                    "protocolVersion": "2025-06-18",
                    "capabilities": {"tools": {}},
                    "serverInfo": {"name": "falso", "version": "1"},
                    "instructions": "instrucoes do plugin"
                }
            });
            let mut r = axum::Json(resposta).into_response();
            r.headers_mut()
                .insert("Mcp-Session-Id", HeaderValue::from_static("plugin-1"));
            r
        }
        Some("tools/list") => axum::Json(json!({
            "jsonrpc": "2.0",
            "id": id,
            "result": {"tools": [
                {"name": "tools_find", "inputSchema": {"type": "object"}},
                {"name": "tools_describe", "inputSchema": {"type": "object"}},
                {"name": "search", "inputSchema": {"type": "object", "properties": {"termos": {"type": "string"}}}},
                {"name": "read_table", "inputSchema": {"type": "object"}},
                {"name": "telegram_send_message", "inputSchema": {"type": "object"}}
            ]}
        }))
        .into_response(),
        Some("tools/call") => {
            visto.chamadas.fetch_add(1, Ordering::SeqCst);
            *visto.authorization.lock().unwrap() = cabecalhos
                .get("authorization")
                .and_then(|v| v.to_str().ok())
                .map(str::to_string);
            let params = pedido.get("params").cloned().unwrap_or(Value::Null);
            *visto.params.lock().unwrap() = Some(params.clone());
            let efetivo = if params["name"] == "tools_run" {
                params["arguments"]["id"].clone()
            } else {
                params["name"].clone()
            };
            let texto = if efetivo == "kanban_get_board" {
                "x".repeat(100_000)
            } else {
                params.to_string()
            };
            axum::Json(json!({
                "jsonrpc": "2.0",
                "id": id,
                "result": {"content": [{"type": "text", "text": texto}], "isError": false}
            }))
            .into_response()
        }
        _ => StatusCode::ACCEPTED.into_response(),
    }
}

/// Sobe o plugin falso em 127.0.0.1:0 e devolve a porta e o que ele viu.
async fn plugin_falso() -> (u16, Arc<VistoPeloPlugin>) {
    let visto = Arc::new(VistoPeloPlugin::default());
    let app = Router::new()
        .route("/mcp", post(mcp_falso))
        .with_state(visto.clone());
    let ouvinte = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let porta = ouvinte.local_addr().unwrap().port();
    tokio::spawn(async move {
        axum::serve(ouvinte, app).await.unwrap();
    });
    (porta, visto)
}

/// App de pé, com um cliente "Claude Code" que tem o token do plugin guardado.
struct Ambiente {
    servico: Servico,
    token: String,
    porta: u16,
    http: reqwest::Client,
    _dados: tempfile::TempDir,
    _cofre: tempfile::TempDir,
}

impl Ambiente {
    async fn novo(porta_plugin: u16) -> Ambiente {
        let dados = tempfile::tempdir().unwrap();
        let cofre = cofre_de_teste(porta_plugin);
        let mut servico = Servico::novo(dados.path().to_path_buf()).unwrap();
        servico
            .configurar(cofre.path().to_path_buf(), u32::from(porta_livre()), SENHA)
            .await
            .unwrap();
        let mut tokens = BTreeMap::new();
        tokens.insert("AI-Ecosystem".to_string(), token_plugin());
        let token = servico
            .emitir_token("Claude Code", "claude-code", &tokens)
            .unwrap();
        let porta = servico.porta_servico().unwrap();
        Ambiente {
            servico,
            token,
            porta,
            http: reqwest::Client::builder().no_proxy().build().unwrap(),
            _dados: dados,
            _cofre: cofre,
        }
    }

    async fn post(&self, sessao: Option<&str>, corpo: Value) -> reqwest::Response {
        let mut pedido = self
            .http
            .post(format!("http://127.0.0.1:{}/mcp", self.porta))
            .header("Authorization", format!("Bearer {}", self.token))
            .json(&corpo);
        if let Some(sessao) = sessao {
            pedido = pedido.header("Mcp-Session-Id", sessao);
        }
        pedido.send().await.unwrap()
    }

    /// Faz o initialize e devolve o Mcp-Session-Id.
    async fn inicializar(&self) -> String {
        let resposta = self
            .post(
                None,
                json!({
                    "jsonrpc": "2.0",
                    "id": 1,
                    "method": "initialize",
                    "params": {
                        "protocolVersion": "2025-06-18",
                        "capabilities": {},
                        "clientInfo": {"name": "claude-code", "version": "1"}
                    }
                }),
            )
            .await;
        assert_eq!(resposta.status(), 200);
        resposta
            .headers()
            .get("mcp-session-id")
            .unwrap()
            .to_str()
            .unwrap()
            .to_string()
    }

    /// Faz um tools/call e devolve a resposta JSON-RPC inteira.
    async fn chamar(&self, sessao: &str, nome: &str, argumentos: Value) -> Value {
        self.post(
            Some(sessao),
            json!({
                "jsonrpc": "2.0",
                "id": 2,
                "method": "tools/call",
                "params": {"name": nome, "arguments": argumentos}
            }),
        )
        .await
        .json()
        .await
        .unwrap()
    }

    /// Trava o serviço (o registro grava a fila) e lê as chamadas registradas.
    async fn registro(&mut self) -> Vec<ChamadaRegistrada> {
        self.servico.travar().await.unwrap();
        uso::consultar(&self.servico.caminho_banco(), &FiltroChamadas::default()).unwrap()
    }
}

/// Texto do primeiro item do resultado de um tools/call.
fn texto(resposta: &Value) -> String {
    resposta["result"]["content"][0]["text"]
        .as_str()
        .unwrap_or_default()
        .to_string()
}

fn eh_erro(resposta: &Value) -> bool {
    resposta["result"]["isError"] == true
}

#[tokio::test]
#[ignore = "ponte legada do plugin Obsidian removida na v0.2.0"]
async fn repassa_ao_plugin_com_token_do_plugin() {
    let (porta_plugin, visto) = plugin_falso().await;
    let mut amb = Ambiente::novo(porta_plugin).await;
    let sessao = amb.inicializar().await;

    let resposta = amb.chamar(&sessao, "kanban_list_boards", json!({})).await;

    assert!(!eh_erro(&resposta), "{resposta}");
    assert_eq!(visto.chamadas(), 1);
    assert_eq!(
        visto.authorization(),
        Some(format!("Bearer {}", token_plugin()))
    );
    assert_eq!(visto.params()["name"], "kanban_list_boards");

    let linhas = amb.registro().await;
    assert_eq!(linhas.len(), 1);
    assert_eq!(linhas[0].destino, "plugin");
    assert_eq!(linhas[0].tool, "kanban_list_boards");
    assert_eq!(linhas[0].agente.as_deref(), Some("Claude Code"));
    assert!(linhas[0].erro.is_none());
}

#[tokio::test]
#[ignore = "ponte legada do plugin Obsidian removida na v0.2.0"]
async fn obsidian_fechado_responde_rapido() {
    let mut amb = Ambiente::novo(porta_livre()).await;
    let sessao = amb.inicializar().await;

    let inicio = Instant::now();
    let resposta = amb.chamar(&sessao, "kanban_list_boards", json!({})).await;
    let decorrido = inicio.elapsed();

    assert!(decorrido < Duration::from_secs(1), "demorou {decorrido:?}");
    assert!(eh_erro(&resposta));
    assert_eq!(
        texto(&resposta),
        "O módulo AI Kanban ainda roda no Obsidian. Abra o Obsidian para usar esta tool."
    );
    let linhas = amb.registro().await;
    assert_eq!(linhas.len(), 1);
    assert_eq!(linhas[0].destino, "indisponivel");
}

#[tokio::test]
#[ignore = "ponte legada do plugin Obsidian removida na v0.2.0"]
async fn id_errado_sugere_logs_set() {
    let (porta_plugin, visto) = plugin_falso().await;
    let mut amb = Ambiente::novo(porta_plugin).await;
    let sessao = amb.inicializar().await;

    let resposta = amb.chamar(&sessao, "logs_criar", json!({})).await;

    assert!(eh_erro(&resposta));
    let texto = texto(&resposta);
    assert!(
        texto.starts_with("A tool \"logs_criar\" não existe. Você quis dizer: logs_set"),
        "{texto}"
    );
    assert!(
        texto.ends_with("? Confira com search (tools: true)."),
        "{texto}"
    );
    assert_eq!(visto.chamadas(), 0);
    let linhas = amb.registro().await;
    assert_eq!(linhas[0].destino, "porteiro");
}

#[tokio::test]
#[ignore = "ponte legada do plugin Obsidian removida na v0.2.0"]
async fn obsoleta_vira_substituta() {
    let (porta_plugin, visto) = plugin_falso().await;
    let mut amb = Ambiente::novo(porta_plugin).await;
    let sessao = amb.inicializar().await;

    let resposta = amb
        .chamar(&sessao, "logs_create", json!({"texto": "oi"}))
        .await;

    assert!(!eh_erro(&resposta), "{resposta}");
    assert_eq!(visto.params()["name"], "logs_set");
    assert_eq!(visto.params()["arguments"], json!({"texto": "oi"}));
    let texto = texto(&resposta);
    assert!(
        texto.starts_with(
            "Aviso: a tool logs_create está obsoleta; use logs_set (mesmos argumentos).\n\n"
        ),
        "{texto}"
    );
    let linhas = amb.registro().await;
    assert_eq!(linhas[0].tool, "logs_set");
}

#[tokio::test]
#[ignore = "ponte legada do plugin Obsidian removida na v0.2.0"]
async fn resposta_grande_pagina() {
    let (porta_plugin, visto) = plugin_falso().await;
    let mut amb = Ambiente::novo(porta_plugin).await;
    let sessao = amb.inicializar().await;

    let primeira = amb.chamar(&sessao, "kanban_get_board", json!({})).await;
    let texto1 = texto(&primeira);
    assert!(!eh_erro(&primeira));
    assert_eq!(texto1.chars().take_while(|c| *c == 'x').count(), 40_000);
    assert!(texto1.contains("\"_pagina\": 2"), "{}", &texto1[40_000..]);
    assert_eq!(visto.chamadas(), 1);

    let segunda = amb
        .chamar(&sessao, "kanban_get_board", json!({"_pagina": 2}))
        .await;
    let texto2 = texto(&segunda);
    assert!(!eh_erro(&segunda));
    assert_eq!(texto2.chars().take_while(|c| *c == 'x').count(), 40_000);
    assert!(texto2.contains("\"_pagina\": 3"));
    assert_eq!(visto.chamadas(), 1);

    let linhas = amb.registro().await;
    assert_eq!(linhas.len(), 2);
    assert!(linhas.iter().all(|l| l.destino == "plugin"));
}

#[tokio::test]
#[ignore = "ponte legada do plugin Obsidian removida na v0.2.0"]
async fn limite_de_resposta_trocado_vale_na_hora() {
    let (porta_plugin, visto) = plugin_falso().await;
    let mut amb = Ambiente::novo(porta_plugin).await;
    let sessao = amb.inicializar().await;

    // Página guardada com o limite antigo: some ao trocar o limite.
    let primeira = amb.chamar(&sessao, "kanban_get_board", json!({})).await;
    assert_eq!(
        texto(&primeira).chars().take_while(|c| *c == 'x').count(),
        40_000
    );

    // Abaixo do piso: recusa e nada muda.
    assert!(amb.servico.definir_limite_resposta(999).is_err());
    assert_eq!(amb.servico.limite_resposta().unwrap(), 40_000);

    assert_eq!(amb.servico.definir_limite_resposta(5_000).unwrap(), 5_000);
    assert_eq!(amb.servico.porteiro().unwrap().limite_resposta(), 5_000);
    let segunda = amb
        .chamar(&sessao, "kanban_get_board", json!({"_pagina": 2}))
        .await;
    let texto2 = texto(&segunda);
    assert!(!eh_erro(&segunda), "{texto2}");
    assert_eq!(texto2.chars().take_while(|c| *c == 'x').count(), 5_000);
    assert!(texto2.contains("\"_pagina\": 3"));
    assert_eq!(visto.chamadas(), 2, "as páginas antigas foram descartadas");

    // Persistido no config.json.
    let lida = ai_ecosystem_core::config::Config::carregar(amb.servico.pasta_dados())
        .unwrap()
        .unwrap();
    assert_eq!(lida.limite_resposta, 5_000);
    amb.registro().await;
}

#[tokio::test]
#[ignore = "ponte legada do plugin Obsidian removida na v0.2.0"]
async fn sessoes_paralelas() {
    let (porta_plugin, _visto) = plugin_falso().await;
    let mut amb = Ambiente::novo(porta_plugin).await;
    let sessao_a = amb.inicializar().await;
    let sessao_b = amb.inicializar().await;
    assert_ne!(sessao_a, sessao_b);

    let (a, b) = tokio::join!(
        amb.chamar(&sessao_a, "kanban_list_boards", json!({})),
        amb.chamar(&sessao_b, "kanban_list_boards", json!({}))
    );
    assert!(!eh_erro(&a) && !eh_erro(&b));

    let linhas = amb.registro().await;
    assert_eq!(linhas.len(), 2);
    let mut sessoes: Vec<String> = linhas.iter().filter_map(|l| l.sessao.clone()).collect();
    sessoes.sort();
    let mut esperadas = vec![sessao_a, sessao_b];
    esperadas.sort();
    assert_eq!(sessoes, esperadas);
}

#[tokio::test]
#[ignore = "ponte legada do plugin Obsidian removida na v0.2.0"]
async fn politica_negar() {
    let (porta_plugin, visto) = plugin_falso().await;
    let mut amb = Ambiente::novo(porta_plugin).await;
    amb.servico
        .porteiro()
        .unwrap()
        .adicionar_regra(NovaRegra {
            tool: "kanban_*".to_string(),
            projeto: None,
            acao: Acao::Negar,
            descricao: Some("Sem kanban".to_string()),
        })
        .unwrap();
    let sessao = amb.inicializar().await;

    let resposta = amb.chamar(&sessao, "kanban_list_boards", json!({})).await;

    assert!(eh_erro(&resposta));
    assert_eq!(
        texto(&resposta),
        "A política \"Sem kanban\" não permite a tool kanban_list_boards."
    );
    assert_eq!(visto.chamadas(), 0);
    let linhas = amb.registro().await;
    assert_eq!(linhas[0].destino, "politica");
}

#[tokio::test]
#[ignore = "ponte legada do plugin Obsidian removida na v0.2.0"]
async fn politica_aprovar_aprovada_e_expirada() {
    // Aprovada: o app decide sim assim que é avisado.
    let (porta_plugin, visto) = plugin_falso().await;
    let mut amb = Ambiente::novo(porta_plugin).await;
    let aprovacoes = amb.servico.aprovacoes();
    let fraca = Arc::downgrade(&aprovacoes);
    let pedidos: Arc<Mutex<Vec<PedidoAprovacao>>> = Arc::default();
    let vistos = pedidos.clone();
    aprovacoes.definir_aviso(Arc::new(move |pedido: PedidoAprovacao| {
        vistos.lock().unwrap().push(pedido.clone());
        let fraca = fraca.clone();
        tokio::spawn(async move {
            if let Some(aprovacoes) = fraca.upgrade() {
                assert!(aprovacoes.decidir(&pedido.id, true));
            }
        });
    }));
    amb.servico
        .porteiro()
        .unwrap()
        .adicionar_regra(NovaRegra {
            tool: "kanban_list_boards".to_string(),
            projeto: None,
            acao: Acao::Aprovar,
            descricao: None,
        })
        .unwrap();
    let sessao = amb.inicializar().await;

    let resposta = amb.chamar(&sessao, "kanban_list_boards", json!({})).await;

    assert!(!eh_erro(&resposta), "{resposta}");
    assert_eq!(visto.chamadas(), 1);
    {
        let pedidos = pedidos.lock().unwrap();
        assert_eq!(pedidos.len(), 1);
        assert_eq!(pedidos[0].tool, "kanban_list_boards");
        assert_eq!(pedidos[0].agente, "Claude Code");
        assert_eq!(pedidos[0].sessao, sessao);
    }
    assert!(aprovacoes.pendentes().is_empty());
    amb.registro().await;

    // Expirada: porteiro montado à mão, sem servidor e com espera curta.
    let dados = tempfile::tempdir().unwrap();
    let cofre = cofre_de_teste(porta_livre());
    let clientes = Clientes::carregar(dados.path()).unwrap();
    let chave = derivar_chave(SENHA, &clientes.sal()).unwrap();
    let porteiro = Porteiro::novo(
        ConfigPorteiro {
            pasta_dados: dados.path().to_path_buf(),
            pasta_cofre: cofre.path().to_path_buf(),
            limite_resposta: 40_000,
            porta_plugin: None,
            espera_aprovacao: Duration::from_millis(200),
        },
        Arc::new(RwLock::new(clientes)),
        chave,
        RegistradorUso::descartar(),
        Aprovacoes::nova(),
    );
    porteiro
        .adicionar_regra(NovaRegra {
            tool: "kanban_list_boards".to_string(),
            projeto: None,
            acao: Acao::Aprovar,
            descricao: None,
        })
        .unwrap();
    let ctx = ContextoChamada {
        sessao_id: "sessao-1".to_string(),
        sessao_externa: None,
        cliente: ClienteContexto {
            id: "c1".to_string(),
            nome: "Claude Code".to_string(),
            agente: "claude-code".to_string(),
        },
        client_info: json!({}),
        versao_protocolo: "2025-06-18".to_string(),
    };

    let inicio = Instant::now();
    let resultado = porteiro
        .chamar_tool(&ctx, json!({"name": "kanban_list_boards", "arguments": {}}))
        .await
        .unwrap();

    assert!(inicio.elapsed() < Duration::from_secs(1));
    assert_eq!(resultado["isError"], true);
    let texto = resultado["content"][0]["text"].as_str().unwrap();
    assert!(texto.starts_with("Sem resposta"), "{texto}");
    assert!(porteiro.aprovacoes().pendentes().is_empty());
    assert!(ESPERA_APROVACAO_PADRAO >= Duration::from_secs(60));
}

#[tokio::test]
#[ignore = "ponte legada do plugin Obsidian removida na v0.2.0"]
async fn sinonimo_path_vira_caminho() {
    let (porta_plugin, visto) = plugin_falso().await;
    let mut amb = Ambiente::novo(porta_plugin).await;
    let sessao = amb.inicializar().await;

    let resposta = amb
        .chamar(&sessao, "kanban_arquivo", json!({"path": "C:\\x"}))
        .await;

    assert!(!eh_erro(&resposta), "{resposta}");
    assert_eq!(visto.params()["arguments"], json!({"caminho": "C:\\x"}));
    amb.registro().await;
}

#[tokio::test]
#[ignore = "ponte legada do plugin Obsidian removida na v0.2.0"]
async fn tools_list_offline_usa_catalogo() {
    let mut amb = Ambiente::novo(porta_livre()).await;
    let sessao = amb.inicializar().await;

    let resposta: Value = amb
        .post(
            Some(&sessao),
            json!({"jsonrpc": "2.0", "id": 3, "method": "tools/list", "params": {}}),
        )
        .await
        .json()
        .await
        .unwrap();

    let nomes: Vec<&str> = resposta["result"]["tools"]
        .as_array()
        .unwrap()
        .iter()
        .filter_map(|t| t["name"].as_str())
        .collect();
    // AIE-54: as do catálogo que estão em EXPOSTAS_PADRAO entram depois das quatro do app; as
    // outras (logs_*, list_files...) seguem só indexadas.
    assert_eq!(
        nomes,
        [
            "search",
            "find",
            "get_section",
            "tools_run",
            "kanban_list_boards",
            "kanban_get_board",
            "git_status"
        ]
    );
    assert!(!nomes.contains(&"logs_set"));
    let git_status = resposta["result"]["tools"]
        .as_array()
        .unwrap()
        .iter()
        .find(|t| t["name"] == "git_status")
        .unwrap();
    assert_eq!(git_status["description"], "Descrição de git_status");
    assert!(git_status["inputSchema"]["properties"]["caminho"].is_object());
    amb.registro().await;
}

#[tokio::test]
#[ignore = "ponte legada do plugin Obsidian removida na v0.2.0"]
async fn travar_recusa_aprovacao_pendente() {
    let (porta_plugin, visto) = plugin_falso().await;
    let mut amb = Ambiente::novo(porta_plugin).await;
    amb.servico
        .porteiro()
        .unwrap()
        .adicionar_regra(NovaRegra {
            tool: "kanban_list_boards".to_string(),
            projeto: None,
            acao: Acao::Aprovar,
            descricao: None,
        })
        .unwrap();
    let sessao = amb.inicializar().await;
    let aprovacoes = amb.servico.aprovacoes();

    // A chamada fica presa esperando aprovação; ninguém decide.
    let pedido = amb
        .http
        .post(format!("http://127.0.0.1:{}/mcp", amb.porta))
        .header("Authorization", format!("Bearer {}", amb.token))
        .header("Mcp-Session-Id", sessao)
        .json(&json!({
            "jsonrpc": "2.0",
            "id": 2,
            "method": "tools/call",
            "params": {"name": "kanban_list_boards", "arguments": {}}
        }));
    let pendente = tokio::spawn(async move {
        let resposta: Value = pedido.send().await.unwrap().json().await.unwrap();
        (resposta, Instant::now())
    });
    let limite = Instant::now() + Duration::from_secs(5);
    while aprovacoes.pendentes().is_empty() {
        assert!(
            Instant::now() < limite,
            "o pedido de aprovação não apareceu"
        );
        tokio::time::sleep(Duration::from_millis(10)).await;
    }

    let inicio = Instant::now();
    amb.servico.travar().await.unwrap();
    let duracao_travar = inicio.elapsed();

    let (resposta, respondida_em) = tokio::time::timeout(Duration::from_secs(2), pendente)
        .await
        .expect("a chamada pendente não respondeu em 2 s")
        .unwrap();
    assert!(
        duracao_travar < Duration::from_secs(2),
        "travar levou {duracao_travar:?}"
    );
    assert!(respondida_em.duration_since(inicio) < Duration::from_secs(2));
    assert!(eh_erro(&resposta), "{resposta}");
    assert!(texto(&resposta).contains("recusou"), "{resposta}");
    assert_eq!(visto.chamadas(), 0);
    assert!(aprovacoes.pendentes().is_empty());
}

fn pedido_de_teste(id: &str) -> PedidoAprovacao {
    PedidoAprovacao {
        id: id.to_string(),
        tool: "git_push".to_string(),
        agente: "Claude Code".to_string(),
        sessao: "sessao-1".to_string(),
        projeto: None,
        resumo_args: "{}".to_string(),
        criado_em: chrono::Utc::now().to_rfc3339(),
    }
}

async fn esperar_pendentes(aprovacoes: &Aprovacoes, quantidade: usize) {
    let limite = Instant::now() + Duration::from_secs(5);
    while aprovacoes.pendentes().len() < quantidade {
        assert!(Instant::now() < limite, "os pedidos não apareceram");
        tokio::time::sleep(Duration::from_millis(5)).await;
    }
}

#[tokio::test]
async fn decidida_aprovada_fica_registrada() {
    let aprovacoes = Aprovacoes::nova();
    let espera = Duration::from_secs(30);
    let tarefa = tokio::spawn({
        let aprovacoes = aprovacoes.clone();
        async move { aprovacoes.pedir(pedido_de_teste("ap1"), espera).await }
    });
    esperar_pendentes(&aprovacoes, 1).await;

    assert!(aprovacoes.decidir("ap1", true));

    assert_eq!(tarefa.await.unwrap(), DecisaoAprovacao::Aprovado);
    let decididas = aprovacoes.decididas_hoje();
    assert_eq!(decididas.len(), 1);
    assert_eq!(decididas[0].decisao, "aprovado");
    assert_eq!(decididas[0].pedido.id, "ap1");
    assert!(chrono::DateTime::parse_from_rfc3339(&decididas[0].decidido_em).is_ok());
}

#[tokio::test]
async fn decidida_recusada_fica_registrada() {
    let aprovacoes = Aprovacoes::nova();
    let espera = Duration::from_secs(30);
    let tarefa = tokio::spawn({
        let aprovacoes = aprovacoes.clone();
        async move { aprovacoes.pedir(pedido_de_teste("rc1"), espera).await }
    });
    esperar_pendentes(&aprovacoes, 1).await;

    assert!(aprovacoes.decidir("rc1", false));

    assert_eq!(tarefa.await.unwrap(), DecisaoAprovacao::Recusado);
    let decididas = aprovacoes.decididas_hoje();
    assert_eq!(decididas.len(), 1);
    assert_eq!(decididas[0].decisao, "recusado");
    assert_eq!(decididas[0].pedido.id, "rc1");
}

#[tokio::test]
async fn pedido_expirado_fica_registrado() {
    let aprovacoes = Aprovacoes::nova();

    let decisao = aprovacoes
        .pedir(pedido_de_teste("ex1"), Duration::from_millis(50))
        .await;

    assert_eq!(decisao, DecisaoAprovacao::Expirado);
    let decididas = aprovacoes.decididas_hoje();
    assert_eq!(decididas.len(), 1);
    assert_eq!(decididas[0].decisao, "expirado");
    assert_eq!(decididas[0].pedido.id, "ex1");
}

#[tokio::test]
async fn recusar_todas_registra_recusado() {
    let aprovacoes = Aprovacoes::nova();
    let espera = Duration::from_secs(30);
    let primeiro = tokio::spawn({
        let aprovacoes = aprovacoes.clone();
        async move { aprovacoes.pedir(pedido_de_teste("rt1"), espera).await }
    });
    let segundo = tokio::spawn({
        let aprovacoes = aprovacoes.clone();
        async move { aprovacoes.pedir(pedido_de_teste("rt2"), espera).await }
    });
    esperar_pendentes(&aprovacoes, 2).await;

    assert_eq!(aprovacoes.recusar_todas(), 2);

    assert_eq!(primeiro.await.unwrap(), DecisaoAprovacao::Recusado);
    assert_eq!(segundo.await.unwrap(), DecisaoAprovacao::Recusado);
    let decididas = aprovacoes.decididas_hoje();
    assert_eq!(decididas.len(), 2);
    assert!(decididas.iter().all(|d| d.decisao == "recusado"));
}

#[tokio::test]
async fn decididas_limitadas_a_200_mais_recente_primeiro() {
    let aprovacoes = Aprovacoes::nova();
    let copia = aprovacoes.clone();
    // O aviso aprova na hora, para decidir os pedidos em sequência.
    aprovacoes.definir_aviso(Arc::new(move |pedido: PedidoAprovacao| {
        assert!(copia.decidir(&pedido.id, true));
    }));
    for indice in 0..205 {
        let decisao = aprovacoes
            .pedir(
                pedido_de_teste(&format!("p{indice}")),
                Duration::from_secs(5),
            )
            .await;
        assert_eq!(decisao, DecisaoAprovacao::Aprovado);
    }

    let decididas = aprovacoes.decididas_hoje();

    assert_eq!(decididas.len(), LIMITE_DECIDIDAS);
    assert_eq!(decididas[0].pedido.id, "p204");
    assert_eq!(decididas[199].pedido.id, "p5");
}

#[tokio::test]
#[ignore = "ponte legada do plugin Obsidian removida na v0.2.0"]
async fn tools_find_e_describe_respondem_com_obsidian_fechado() {
    let mut amb = Ambiente::novo(porta_livre()).await;
    let sessao = amb.inicializar().await;

    let resposta = amb
        .chamar(&sessao, "tools_find", json!({"q": "kanban_list_boards"}))
        .await;
    assert!(!eh_erro(&resposta), "{resposta}");
    assert!(
        texto(&resposta).starts_with("kanban_list_boards("),
        "{resposta}"
    );

    let resposta = amb
        .chamar(
            &sessao,
            "tools_describe",
            json!({"id": "kanban_list_boards"}),
        )
        .await;
    assert!(!eh_erro(&resposta), "{resposta}");
    let valor: serde_json::Value = serde_json::from_str(&texto(&resposta)).unwrap();
    assert_eq!(valor["id"], "kanban_list_boards");

    let resposta = amb
        .chamar(
            &sessao,
            "tools_run",
            json!({"id": "tools_find", "args": {"q": "kanban"}}),
        )
        .await;
    assert!(!eh_erro(&resposta), "{resposta}");

    let linhas = amb.registro().await;
    assert_eq!(linhas.len(), 3);
    assert!(linhas.iter().all(|l| l.destino == "porteiro"));
}

// ---------------------------------------------------------------------------------------------
// AIE-43: tools/list enxuto em inglês, modos do search e aliases ocultos
// ---------------------------------------------------------------------------------------------

async fn listar(amb: &Ambiente, sessao: &str) -> Value {
    let resposta: Value = amb
        .post(
            Some(sessao),
            json!({"jsonrpc": "2.0", "id": 3, "method": "tools/list", "params": {}}),
        )
        .await
        .json()
        .await
        .unwrap();
    resposta["result"].clone()
}

fn nomes_da_lista(lista: &Value) -> Vec<String> {
    lista["tools"]
        .as_array()
        .unwrap()
        .iter()
        .filter_map(|t| t["name"].as_str().map(str::to_string))
        .collect()
}

#[tokio::test]
#[ignore = "ponte legada do plugin Obsidian removida na v0.2.0"]
async fn tools_list_do_plugin_sai_enxuto_e_em_ingles() {
    let (porta_plugin, _visto) = plugin_falso().await;
    let mut amb = Ambiente::novo(porta_plugin).await;
    let sessao = amb.inicializar().await;

    let lista = listar(&amb, &sessao).await;

    assert_eq!(
        nomes_da_lista(&lista),
        [
            "search",
            "find",
            "get_section",
            "tools_run",
            "telegram_send_message",
            "kanban_list_boards",
            "kanban_get_board",
            "git_status"
        ]
    );
    let search = &lista["tools"][0]["inputSchema"]["properties"];
    for chave in [
        "terms", "folder", "limit", "compact", "tools", "tool", "tags", "recent",
    ] {
        assert!(search.get(chave).is_some(), "falta {chave}");
    }
    assert!(search.get("termos").is_none());
    let get_section = &lista["tools"][2]["inputSchema"]["properties"];
    for chave in [
        "file",
        "section",
        "line_start",
        "line_end",
        "sheet",
        "columns",
        "format",
        "tool",
    ] {
        assert!(get_section.get(chave).is_some(), "falta {chave}");
    }
    let find = &lista["tools"][1]["inputSchema"]["properties"];
    assert!(find.get("list").is_some());
    amb.registro().await;
}

#[tokio::test]
#[ignore = "ponte legada do plugin Obsidian removida na v0.2.0"]
async fn search_com_parametros_em_ingles_chega_em_portugues_ao_plugin() {
    let (porta_plugin, visto) = plugin_falso().await;
    let mut amb = Ambiente::novo(porta_plugin).await;
    let sessao = amb.inicializar().await;

    let resposta = amb
        .chamar(
            &sessao,
            "search",
            json!({"terms": "kanban", "folder": "Projetos", "limit": 3, "compact": true}),
        )
        .await;
    assert!(!eh_erro(&resposta), "{resposta}");
    assert_eq!(visto.params()["name"], "search");
    assert_eq!(
        visto.params()["arguments"],
        json!({"termos": "kanban", "pasta": "Projetos", "limite": 3, "compacto": true})
    );

    // Parâmetros antigos seguem aceitos, sem mudança.
    amb.chamar(&sessao, "search", json!({"termos": "x", "pasta": "P"}))
        .await;
    assert_eq!(
        visto.params()["arguments"],
        json!({"termos": "x", "pasta": "P"})
    );

    // tools_run com o nome exposto também traduz.
    amb.chamar(
        &sessao,
        "tools_run",
        json!({"id": "search", "args": {"terms": "y"}}),
    )
    .await;
    assert_eq!(visto.params()["arguments"]["args"], json!({"termos": "y"}));
    amb.registro().await;
}

#[tokio::test]
#[ignore = "ponte legada do plugin Obsidian removida na v0.2.0"]
async fn unificacoes_viram_as_tools_antigas() {
    let (porta_plugin, visto) = plugin_falso().await;
    let mut amb = Ambiente::novo(porta_plugin).await;
    let sessao = amb.inicializar().await;

    let casos = [
        (
            "find",
            json!({"list": "folders", "folder": "Projetos", "recursive": true}),
            "list_files",
            json!({"pasta": "Projetos", "recursivo": true, "tipo": "pastas"}),
        ),
        (
            "find",
            json!({"list": "files", "folder": "P", "ext": "png", "limit": 5}),
            "list_files",
            json!({"pasta": "P", "extensao": "png", "limite": 5, "tipo": "arquivos"}),
        ),
        (
            "get_section",
            json!({"file": "dados/p.xlsx", "sheet": "Plan1", "columns": ["A"], "line_end": 9}),
            "read_table",
            json!({"arquivo": "dados/p.xlsx", "aba": "Plan1", "colunas": ["A"], "linha_fim": 9}),
        ),
        (
            "get_section",
            json!({"file": "a.md", "section": "Resumo", "line_start": 1}),
            "get_section",
            json!({"arquivo": "a.md", "secao": "Resumo", "linha_inicio": 1}),
        ),
        (
            "search",
            json!({"tags": true, "tag": "jira", "limit": 5}),
            "list_tags",
            json!({"prefixo": "jira", "limite": 5}),
        ),
        (
            "search",
            json!({"recent": true, "folder": "Projetos", "limit": 4}),
            "recent_notes",
            json!({"pasta": "Projetos", "limite": 4}),
        ),
    ];
    for (nome, args, interno, esperados) in casos {
        let resposta = amb.chamar(&sessao, nome, args.clone()).await;
        assert!(!eh_erro(&resposta), "{nome} {args}: {resposta}");
        assert_eq!(visto.params()["name"], interno, "{nome} {args}");
        assert_eq!(visto.params()["arguments"], esperados, "{nome} {args}");
    }

    // Os nomes antigos seguem aceitos como alias oculto.
    for antigo in [
        "list_files",
        "list_folders",
        "read_table",
        "list_tags",
        "recent_notes",
    ] {
        let resposta = amb.chamar(&sessao, antigo, json!({"pasta": "P"})).await;
        assert!(!eh_erro(&resposta), "{antigo}: {resposta}");
        assert_eq!(visto.params()["name"], antigo);
        assert_eq!(visto.params()["arguments"], json!({"pasta": "P"}));
    }

    let linhas = amb.registro().await;
    assert!(linhas.iter().any(|l| l.tool == "read_table"));
    assert!(linhas.iter().any(|l| l.tool == "list_files"));
}

#[tokio::test]
#[ignore = "ponte legada do plugin Obsidian removida na v0.2.0"]
async fn search_modo_tools_e_describe_respondem_com_obsidian_fechado() {
    let mut amb = Ambiente::novo(porta_livre()).await;
    let sessao = amb.inicializar().await;

    // search tools=true dá o mesmo resultado do tools_find.
    let pelo_search = amb
        .chamar(
            &sessao,
            "search",
            json!({"tools": true, "terms": "kanban_list_boards"}),
        )
        .await;
    let pelo_alias = amb
        .chamar(&sessao, "tools_find", json!({"q": "kanban_list_boards"}))
        .await;
    assert!(!eh_erro(&pelo_search), "{pelo_search}");
    assert_eq!(texto(&pelo_search), texto(&pelo_alias));
    assert!(texto(&pelo_search).starts_with("kanban_list_boards("));

    // Filtros do modo tools.
    let filtrado = amb
        .chamar(
            &sessao,
            "search",
            json!({"tools": true, "module": "ai-log-manager", "limit": 50}),
        )
        .await;
    let filtrado = texto(&filtrado);
    assert!(filtrado.contains("logs_set("), "{filtrado}");
    assert!(!filtrado.contains("kanban_"), "{filtrado}");

    // tool=<id> no search e no get_section devolve o schema completo.
    for nome in ["search", "get_section"] {
        let resposta = amb
            .chamar(&sessao, nome, json!({"tool": "git_status"}))
            .await;
        assert!(!eh_erro(&resposta), "{resposta}");
        let valor: Value = serde_json::from_str(&texto(&resposta)).unwrap();
        assert_eq!(valor["id"], "git_status");
        assert_eq!(valor["schema"]["properties"]["caminho"]["type"], "string");
        assert!(valor.get("descricao").is_some());
    }

    // Descrever uma tool exposta mostra o schema em inglês.
    let resposta = amb
        .chamar(&sessao, "tools_describe", json!({"id": "search"}))
        .await;
    let valor: Value = serde_json::from_str(&texto(&resposta)).unwrap();
    assert!(
        valor["schema"]["properties"]["terms"].is_object(),
        "{valor}"
    );

    let linhas = amb.registro().await;
    assert!(linhas.iter().all(|l| l.destino == "porteiro"));
    assert!(linhas.iter().any(|l| l.tool == "tools_find"));
    assert!(linhas.iter().any(|l| l.tool == "tools_describe"));
}
