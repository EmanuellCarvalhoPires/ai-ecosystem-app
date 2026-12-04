//! Testes de integração dos módulos nativos no porteiro: destinos "servico" e "sombra", com um
//! módulo nativo falso e um plugin falso.

use std::collections::BTreeMap;
use std::path::Path;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex, OnceLock};
use std::time::{Duration, Instant};

use ai_ecosystem_core::catalogo::ToolCatalogo;
use ai_ecosystem_core::contrato::resultado_texto;
use ai_ecosystem_core::documentacao;
use ai_ecosystem_core::mcp::Futuro;
use ai_ecosystem_core::nativos::{ContextoChamadaNativa, ModuloNativo};
use ai_ecosystem_core::politicas::{Acao, NovaRegra};
use ai_ecosystem_core::porteiro::PedidoAprovacao;
use ai_ecosystem_core::redacao::{definir_redator_externo, redigir_externo, Redator};
use ai_ecosystem_core::rotas::Destino;
use ai_ecosystem_core::servico::Servico;
use ai_ecosystem_core::sugestao::sugerir;
use ai_ecosystem_core::uso::{
    self, ChamadaRegistrada, DiferencaRegistrada, FiltroChamadas, FiltroDiferencas,
};
use axum::body::Bytes;
use axum::extract::State;
use axum::http::{HeaderValue, StatusCode};
use axum::response::{IntoResponse, Response};
use axum::routing::post;
use axum::Router;
use rusqlite::Connection;
use serde_json::{json, Value};

const SENHA: &str = "senha-de-teste";
const MODULO: &str = "ai-vault-search";
const MODULO_LOGS: &str = "ai-log-manager";

const CRIAR_TOOLS: &str = "CREATE TABLE IF NOT EXISTS tools (name TEXT PRIMARY KEY, module_id TEXT NOT NULL, title TEXT, description TEXT NOT NULL DEFAULT '', categoria TEXT NOT NULL DEFAULT '', resumo TEXT NOT NULL DEFAULT '', efeito TEXT NOT NULL DEFAULT 'externo', exposicao TEXT NOT NULL DEFAULT 'indice', aprovacao TEXT, input_schema TEXT, hash TEXT NOT NULL, updated_at INTEGER NOT NULL, kind TEXT NOT NULL DEFAULT 'tool', exemplo_json TEXT)";

/// Token do plugin inventado para os testes.
fn token_plugin() -> String {
    format!("aie_{}", "1".repeat(64))
}

/// Pede uma porta livre ao sistema e a solta em seguida.
fn porta_livre() -> u16 {
    let ouvinte = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    ouvinte.local_addr().unwrap().port()
}

/// Grava uma tool no tools.db do módulo com efeito explícito, criando o banco se preciso.
fn inserir_tool_com_efeito(cofre: &Path, modulo: &str, nome: &str, resumo: &str, efeito: &str) {
    let pasta = cofre.join(".obsidian").join("plugins").join(modulo);
    std::fs::create_dir_all(&pasta).unwrap();
    let conexao = Connection::open(pasta.join("tools.db")).unwrap();
    conexao.execute_batch(CRIAR_TOOLS).unwrap();
    conexao
        .execute(
            "INSERT INTO tools (name, module_id, description, resumo, efeito, exposicao, hash, updated_at) VALUES (?1, ?2, ?3, ?4, ?5, 'indice', 'h', 0)",
            rusqlite::params![nome, modulo, format!("Descrição de {nome}"), resumo, efeito],
        )
        .unwrap();
}

/// Grava uma tool no tools.db do módulo (efeito padrão `'externo'`), criando o banco se preciso.
fn inserir_tool(cofre: &Path, modulo: &str, nome: &str, resumo: &str) {
    inserir_tool_com_efeito(cofre, modulo, nome, resumo, "externo");
}

/// Cofre falso: data.json do plugin apontando para a porta dada; o plugin conhece search (não
/// find, que só o módulo nativo traz) e uma tool do kanban.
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
    inserir_tool_com_efeito(cofre.path(), MODULO, "search", "Busca no cofre", "leitura");
    inserir_tool(
        cofre.path(),
        "ai-kanban",
        "kanban_list_boards",
        "Lista quadros",
    );
    cofre
}

// ---------------------------------------------------------------------------------------------
// Módulo nativo falso
// ---------------------------------------------------------------------------------------------

/// Módulo nativo falso configurável: responde um texto configurável, conta chamadas e guarda
/// os contextos recebidos.
struct ModuloNativoFalso {
    modulo: String,
    texto: Mutex<String>,
    erro: bool,
    tools: Vec<ToolCatalogo>,
    assumidas: bool,
    oculta_tools: bool,
    modulos_ocultos: Vec<String>,
    redator: Option<Redator>,
    chamadas: AtomicUsize,
    vistos: Mutex<Vec<(String, Value)>>,
    contextos: Mutex<Vec<ContextoChamadaNativa>>,
    /// Tools que o módulo pede para não comparar na sombra.
    nao_comparar: Mutex<Vec<String>>,
    /// Rotas recebidas em rota_mudou, na ordem.
    rotas_avisadas: Mutex<Vec<Destino>>,
    /// Sessões recebidas em sessao_encerrada, na ordem.
    sessoes_encerradas: Mutex<Vec<String>>,
}

impl ModuloNativoFalso {
    fn novo(texto: &str) -> Arc<ModuloNativoFalso> {
        Self::configurado(
            MODULO,
            texto,
            false,
            vec![tool_nativa("search"), tool_nativa("find")],
            false,
            None,
        )
    }

    fn configurado(
        modulo: &str,
        texto: &str,
        erro: bool,
        tools: Vec<ToolCatalogo>,
        assumidas: bool,
        redator: Option<Redator>,
    ) -> Arc<ModuloNativoFalso> {
        Arc::new(ModuloNativoFalso {
            modulo: modulo.to_string(),
            texto: Mutex::new(texto.to_string()),
            erro,
            tools,
            assumidas,
            oculta_tools: false,
            modulos_ocultos: Vec::new(),
            redator,
            chamadas: AtomicUsize::new(0),
            vistos: Mutex::new(Vec::new()),
            contextos: Mutex::new(Vec::new()),
            nao_comparar: Mutex::new(Vec::new()),
            rotas_avisadas: Mutex::new(Vec::new()),
            sessoes_encerradas: Mutex::new(Vec::new()),
        })
    }

    fn que_oculta_tools(modulo: &str) -> Arc<ModuloNativoFalso> {
        Arc::new(ModuloNativoFalso {
            modulo: modulo.to_string(),
            texto: Mutex::new(String::new()),
            erro: false,
            tools: Vec::new(),
            assumidas: false,
            oculta_tools: true,
            modulos_ocultos: Vec::new(),
            redator: None,
            chamadas: AtomicUsize::new(0),
            vistos: Mutex::new(Vec::new()),
            contextos: Mutex::new(Vec::new()),
            nao_comparar: Mutex::new(Vec::new()),
            rotas_avisadas: Mutex::new(Vec::new()),
            sessoes_encerradas: Mutex::new(Vec::new()),
        })
    }

    fn que_oculta_modulos_extras(
        modulo: &str,
        tools: Vec<ToolCatalogo>,
        assumidas: bool,
        modulos_ocultos: Vec<String>,
    ) -> Arc<ModuloNativoFalso> {
        Arc::new(ModuloNativoFalso {
            modulo: modulo.to_string(),
            texto: Mutex::new("do servico".to_string()),
            erro: false,
            tools,
            assumidas,
            oculta_tools: false,
            modulos_ocultos,
            redator: None,
            chamadas: AtomicUsize::new(0),
            vistos: Mutex::new(Vec::new()),
            contextos: Mutex::new(Vec::new()),
            nao_comparar: Mutex::new(Vec::new()),
            rotas_avisadas: Mutex::new(Vec::new()),
            sessoes_encerradas: Mutex::new(Vec::new()),
        })
    }

    fn nao_comparar(&self, tool: &str) {
        self.nao_comparar.lock().unwrap().push(tool.to_string());
    }

    fn rotas_avisadas(&self) -> Vec<Destino> {
        self.rotas_avisadas.lock().unwrap().clone()
    }

    fn sessoes_encerradas(&self) -> Vec<String> {
        self.sessoes_encerradas.lock().unwrap().clone()
    }

    fn chamadas(&self) -> usize {
        self.chamadas.load(Ordering::SeqCst)
    }

    fn vistos(&self) -> Vec<(String, Value)> {
        self.vistos.lock().unwrap().clone()
    }

    fn contextos(&self) -> Vec<ContextoChamadaNativa> {
        self.contextos.lock().unwrap().clone()
    }
}

fn tool_nativa_com(modulo: &str, id: &str, efeito: &str) -> ToolCatalogo {
    ToolCatalogo {
        id: id.to_string(),
        modulo: modulo.to_string(),
        titulo: None,
        resumo: format!("{id} nativo"),
        descricao: format!("Tool {id} do módulo nativo"),
        categoria: "busca".to_string(),
        efeito: efeito.to_string(),
        exposicao: "fixa".to_string(),
        kind: "tool".to_string(),
        schema: Some(json!({"type": "object", "properties": {"q": {"type": "string"}}})),
        substituta: None,
    }
}

fn tool_nativa(id: &str) -> ToolCatalogo {
    tool_nativa_com(MODULO, id, "leitura")
}

impl ModuloNativo for ModuloNativoFalso {
    fn modulo(&self) -> &str {
        &self.modulo
    }

    fn tools(&self) -> Vec<ToolCatalogo> {
        self.tools.clone()
    }

    fn chamar<'a>(&'a self, tool: &'a str, args: Value) -> Futuro<'a, Value> {
        Box::pin(async move {
            self.chamadas.fetch_add(1, Ordering::SeqCst);
            self.vistos.lock().unwrap().push((tool.to_string(), args));
            let texto = self.texto.lock().unwrap().clone();
            resultado_texto(texto, self.erro)
        })
    }

    fn chamar_com_contexto<'a>(
        &'a self,
        ctx: &'a ContextoChamadaNativa,
        tool: &'a str,
        args: Value,
    ) -> Futuro<'a, Value> {
        Box::pin(async move {
            self.contextos.lock().unwrap().push(ctx.clone());
            self.chamar(tool, args).await
        })
    }

    fn tools_assumidas(&self) -> bool {
        self.assumidas
    }

    fn oculta_tools_do_plugin(&self) -> bool {
        self.oculta_tools
    }

    fn modulos_do_plugin_ocultos(&self) -> Vec<String> {
        self.modulos_ocultos.clone()
    }

    fn redator(&self) -> Option<Redator> {
        self.redator.clone()
    }

    fn estado(&self) -> Value {
        json!({"pronto": true})
    }

    fn rota_mudou(&self, destino: Destino) {
        self.rotas_avisadas.lock().unwrap().push(destino);
    }

    fn sessao_encerrada(&self, sessao: &str) {
        self.sessoes_encerradas
            .lock()
            .unwrap()
            .push(sessao.to_string());
    }

    fn comparar_na_sombra(&self, tool: &str) -> bool {
        !self.nao_comparar.lock().unwrap().iter().any(|t| t == tool)
    }
}

// ---------------------------------------------------------------------------------------------
// Plugin falso
// ---------------------------------------------------------------------------------------------

/// O que o plugin falso viu e o que ele responde.
#[derive(Default)]
struct PluginFalso {
    chamadas: AtomicUsize,
    resposta: Mutex<Option<String>>,
}

impl PluginFalso {
    fn chamadas(&self) -> usize {
        self.chamadas.load(Ordering::SeqCst)
    }
}

async fn mcp_falso(State(plugin): State<Arc<PluginFalso>>, corpo: Bytes) -> Response {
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
                    "serverInfo": {"name": "falso", "version": "1"}
                }
            });
            let mut r = axum::Json(resposta).into_response();
            r.headers_mut()
                .insert("Mcp-Session-Id", HeaderValue::from_static("plugin-1"));
            r
        }
        Some("tools/call") => {
            plugin.chamadas.fetch_add(1, Ordering::SeqCst);
            let params = pedido.get("params").cloned().unwrap_or(Value::Null);
            let texto = plugin
                .resposta
                .lock()
                .unwrap()
                .clone()
                .unwrap_or_else(|| params.to_string());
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

/// Sobe o plugin falso em 127.0.0.1:0 e devolve a porta e o estado dele.
async fn plugin_falso(resposta: Option<&str>) -> (u16, Arc<PluginFalso>) {
    let plugin = Arc::new(PluginFalso::default());
    *plugin.resposta.lock().unwrap() = resposta.map(str::to_string);
    let app = Router::new()
        .route("/mcp", post(mcp_falso))
        .with_state(plugin.clone());
    let ouvinte = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let porta = ouvinte.local_addr().unwrap().port();
    tokio::spawn(async move {
        axum::serve(ouvinte, app).await.unwrap();
    });
    (porta, plugin)
}

// ---------------------------------------------------------------------------------------------
// Ambiente
// ---------------------------------------------------------------------------------------------

/// Serializa testes que usam `Ambiente` para evitar disputa pelo redator global do núcleo.
fn trinco_redator() -> &'static Arc<tokio::sync::Mutex<()>> {
    static TRINCO: OnceLock<Arc<tokio::sync::Mutex<()>>> = OnceLock::new();
    TRINCO.get_or_init(|| Arc::new(tokio::sync::Mutex::new(())))
}

/// App de pé, com um cliente "Claude Code" e, se pedido, o token do plugin guardado.
struct Ambiente {
    servico: Servico,
    token: String,
    porta: u16,
    http: reqwest::Client,
    _dados: tempfile::TempDir,
    _cofre: tempfile::TempDir,
    _trinco: tokio::sync::OwnedMutexGuard<()>,
}

impl Drop for Ambiente {
    fn drop(&mut self) {
        definir_redator_externo(None);
    }
}

impl Ambiente {
    async fn novo(porta_plugin: u16, com_token_plugin: bool) -> Ambiente {
        let cofre = cofre_de_teste(porta_plugin);
        Self::novo_com_cofre(cofre, com_token_plugin).await
    }

    async fn novo_com_cofre(cofre: tempfile::TempDir, com_token_plugin: bool) -> Ambiente {
        let _trinco = Arc::clone(trinco_redator()).lock_owned().await;
        let dados = tempfile::tempdir().unwrap();
        let mut servico = Servico::novo(dados.path().to_path_buf()).unwrap();
        servico
            .configurar(cofre.path().to_path_buf(), u32::from(porta_livre()), SENHA)
            .await
            .unwrap();
        let mut tokens = BTreeMap::new();
        if com_token_plugin {
            tokens.insert("AI-Ecosystem".to_string(), token_plugin());
        }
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
            _trinco,
        }
    }

    /// Liga o módulo nativo (se houver) e define a rota do Vault Search.
    fn preparar(&self, nativo: Option<&Arc<ModuloNativoFalso>>, destino: Destino) {
        let porteiro = self.servico.porteiro().unwrap();
        if let Some(nativo) = nativo {
            let nativo: Arc<dyn ModuloNativo> = nativo.clone();
            porteiro.definir_nativos(vec![nativo]);
        }
        porteiro.definir_rota(MODULO, destino).unwrap();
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

    /// Encerra a sessão MCP (DELETE /mcp), com o id da sessão do agente se houver.
    async fn encerrar(&self, sessao: &str, externa: Option<&str>) {
        let mut pedido = self
            .http
            .delete(format!("http://127.0.0.1:{}/mcp", self.porta))
            .header("Authorization", format!("Bearer {}", self.token))
            .header("Mcp-Session-Id", sessao);
        if let Some(externa) = externa {
            pedido = pedido.header("x-claude-code-session-id", externa);
        }
        let resposta = pedido.send().await.unwrap();
        assert_eq!(resposta.status(), 200);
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

    /// Diferenças gravadas até agora (lista vazia se o banco estiver ocupado).
    fn diferencas(&self) -> Vec<DiferencaRegistrada> {
        uso::consultar_diferencas(&self.servico.caminho_banco(), &FiltroDiferencas::default())
            .unwrap_or_default()
    }

    /// Espera até 2 s por uma diferença gravada.
    async fn esperar_diferenca(&self) -> Vec<DiferencaRegistrada> {
        let limite = Instant::now() + Duration::from_secs(2);
        loop {
            let linhas = self.diferencas();
            if !linhas.is_empty() {
                return linhas;
            }
            assert!(
                Instant::now() < limite,
                "a diferença não foi gravada em 2 s"
            );
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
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

/// Espera até 2 s o módulo nativo receber `quantas` chamadas.
async fn esperar_chamadas(nativo: &ModuloNativoFalso, quantas: usize) {
    let limite = Instant::now() + Duration::from_secs(2);
    while nativo.chamadas() < quantas {
        assert!(Instant::now() < limite, "o módulo nativo não foi chamado");
        tokio::time::sleep(Duration::from_millis(10)).await;
    }
}

// ---------------------------------------------------------------------------------------------
// Cenários
// ---------------------------------------------------------------------------------------------

#[tokio::test]
async fn servico_responde_com_o_plugin_desligado() {
    // Sem o token do plugin: o caminho do serviço não pode pedi-lo.
    let mut amb = Ambiente::novo(porta_livre(), false).await;
    let nativo = ModuloNativoFalso::novo("resposta do serviço");
    amb.preparar(Some(&nativo), Destino::Servico);
    let sessao = amb.inicializar().await;

    let direta = amb.chamar(&sessao, "search", json!({"q": "x"})).await;
    let simples = amb
        .chamar(
            &sessao,
            "tools_run",
            json!({"id": "find", "args": {"q": "y"}}),
        )
        .await;

    assert!(!eh_erro(&direta), "{direta}");
    assert_eq!(texto(&direta), "resposta do serviço");
    assert!(!eh_erro(&simples), "{simples}");
    assert_eq!(texto(&simples), "resposta do serviço");
    assert_eq!(nativo.chamadas(), 2);
    assert_eq!(
        nativo.vistos(),
        vec![
            ("search".to_string(), json!({"q": "x"})),
            ("find".to_string(), json!({"q": "y"})),
        ]
    );

    let linhas = amb.registro().await;
    assert_eq!(linhas.len(), 2);
    assert!(linhas.iter().all(|l| l.destino == "servico"), "{linhas:?}");
    assert!(linhas.iter().all(|l| l.erro.is_none()));
    let mut tools: Vec<&str> = linhas.iter().map(|l| l.tool.as_str()).collect();
    tools.sort();
    assert_eq!(tools, vec!["find", "search"]);
}

#[tokio::test]
#[ignore = "ponte legada do plugin Obsidian removida na v0.2.0"]
async fn sombra_com_respostas_diferentes_registra_a_diferenca() {
    let (porta_plugin, plugin) = plugin_falso(Some("texto do plugin")).await;
    let mut amb = Ambiente::novo(porta_plugin, true).await;
    let nativo = ModuloNativoFalso::novo("texto do serviço");
    amb.preparar(Some(&nativo), Destino::Sombra);
    let sessao = amb.inicializar().await;

    let resposta = amb.chamar(&sessao, "search", json!({"q": "x"})).await;

    // O agente recebe a resposta do plugin.
    assert!(!eh_erro(&resposta), "{resposta}");
    assert_eq!(texto(&resposta), "texto do plugin");
    assert_eq!(plugin.chamadas(), 1);

    let diferencas = amb.esperar_diferenca().await;
    assert_eq!(diferencas.len(), 1);
    let diferenca = &diferencas[0];
    assert_eq!(diferenca.tool, "search");
    assert_eq!(diferenca.agente.as_deref(), Some("Claude Code"));
    assert_eq!(diferenca.sessao.as_deref(), Some(sessao.as_str()));
    assert_eq!(diferenca.args, r#"{"q":"x"}"#);
    assert_eq!(
        diferenca.resumo,
        "linha 1: plugin «texto do plugin» / serviço «texto do serviço»"
    );
    assert_eq!(diferenca.plugin, "texto do plugin");
    assert_eq!(diferenca.servico, "texto do serviço");
    let tudo = serde_json::to_string(diferenca).unwrap();
    assert!(!tudo.contains(&token_plugin()));
    assert!(!tudo.contains(&amb.token));

    let linhas = amb.registro().await;
    assert_eq!(linhas.len(), 1);
    assert_eq!(linhas[0].destino, "sombra");
    assert_eq!(nativo.chamadas(), 1);
}

#[tokio::test]
#[ignore = "ponte legada do plugin Obsidian removida na v0.2.0"]
async fn sombra_com_respostas_iguais_nao_registra() {
    let (porta_plugin, plugin) =
        plugin_falso(Some(r#"{"total":1,"tempo_ms":5,"resultados":["a"]}"#)).await;
    let mut amb = Ambiente::novo(porta_plugin, true).await;
    let nativo = ModuloNativoFalso::novo(r#"{"resultados":["a"],"tempo_ms":99,"total":1}"#);
    amb.preparar(Some(&nativo), Destino::Sombra);
    let sessao = amb.inicializar().await;

    let resposta = amb.chamar(&sessao, "search", json!({"q": "x"})).await;

    assert!(!eh_erro(&resposta), "{resposta}");
    assert_eq!(
        texto(&resposta),
        r#"{"total":1,"tempo_ms":5,"resultados":["a"]}"#
    );
    assert_eq!(plugin.chamadas(), 1);
    esperar_chamadas(&nativo, 1).await;
    tokio::time::sleep(Duration::from_millis(200)).await;

    let linhas = amb.registro().await;
    assert_eq!(linhas.len(), 1);
    assert_eq!(linhas[0].destino, "sombra");
    assert!(amb.diferencas().is_empty());
}

#[tokio::test]
async fn sombra_com_o_plugin_fora_do_ar_responde_o_nativo() {
    let mut amb = Ambiente::novo(porta_livre(), true).await;
    let nativo = ModuloNativoFalso::novo("resposta do serviço");
    amb.preparar(Some(&nativo), Destino::Sombra);
    let sessao = amb.inicializar().await;

    let resposta = amb.chamar(&sessao, "search", json!({"q": "x"})).await;

    assert!(!eh_erro(&resposta), "{resposta}");
    assert_eq!(texto(&resposta), "resposta do serviço");
    assert_eq!(nativo.chamadas(), 1);
    let linhas = amb.registro().await;
    assert_eq!(linhas.len(), 1);
    assert_eq!(linhas[0].destino, "servico");
    assert!(amb.diferencas().is_empty());
}

#[tokio::test]
async fn lote_com_dois_itens_nativos() {
    let mut amb = Ambiente::novo(porta_livre(), false).await;
    let nativo = ModuloNativoFalso::novo("achei");
    amb.preparar(Some(&nativo), Destino::Servico);
    let sessao = amb.inicializar().await;

    let resposta = amb
        .chamar(
            &sessao,
            "tools_run",
            json!({"calls": [
                {"id": "search", "args": {"q": "a"}},
                {"id": "find", "args": {"q": "b"}}
            ]}),
        )
        .await;

    assert!(!eh_erro(&resposta), "{resposta}");
    assert_eq!(
        texto(&resposta),
        "[1/2] search -> ok\nachei\n\n[2/2] find -> ok\nachei"
    );
    assert_eq!(
        nativo.vistos(),
        vec![
            ("search".to_string(), json!({"q": "a"})),
            ("find".to_string(), json!({"q": "b"})),
        ]
    );
    let linhas = amb.registro().await;
    assert_eq!(linhas.len(), 1);
    assert_eq!(linhas[0].destino, "servico");
    assert_eq!(linhas[0].tool, "tools_run (lote: search, find)");
}

#[tokio::test]
#[ignore = "ponte legada do plugin Obsidian removida na v0.2.0"]
async fn lote_com_item_do_plugin_vai_inteiro_ao_plugin() {
    let (porta_plugin, plugin) = plugin_falso(Some("do plugin")).await;
    let mut amb = Ambiente::novo(porta_plugin, true).await;
    let nativo = ModuloNativoFalso::novo("achei");
    amb.preparar(Some(&nativo), Destino::Servico);
    let sessao = amb.inicializar().await;

    let resposta = amb
        .chamar(
            &sessao,
            "tools_run",
            json!({"calls": [
                {"id": "search", "args": {"q": "a"}},
                {"id": "kanban_list_boards", "args": {}}
            ]}),
        )
        .await;

    assert!(!eh_erro(&resposta), "{resposta}");
    assert_eq!(texto(&resposta), "do plugin");
    assert_eq!(plugin.chamadas(), 1);
    assert_eq!(nativo.chamadas(), 0);
    let linhas = amb.registro().await;
    assert_eq!(linhas[0].destino, "plugin");
}

#[tokio::test]
#[ignore = "ponte legada do plugin Obsidian removida na v0.2.0"]
async fn rota_servico_sem_nativo_cai_no_plugin_com_aviso() {
    let (porta_plugin, plugin) = plugin_falso(Some("do plugin")).await;
    let mut amb = Ambiente::novo(porta_plugin, true).await;
    amb.preparar(None, Destino::Servico);
    let sessao = amb.inicializar().await;

    let resposta = amb.chamar(&sessao, "search", json!({"q": "x"})).await;

    assert!(!eh_erro(&resposta), "{resposta}");
    assert_eq!(
        texto(&resposta),
        "Aviso: o módulo AI Vault Search está em servico, mas não abriu no app; repassei ao Obsidian.\n\ndo plugin"
    );
    assert_eq!(plugin.chamadas(), 1);
    let linhas = amb.registro().await;
    assert_eq!(linhas.len(), 1);
    assert_eq!(linhas[0].destino, "plugin");
}

#[tokio::test]
#[ignore = "ponte legada do plugin Obsidian removida na v0.2.0"]
async fn rotas_mostram_portado_so_para_vault_search() {
    let amb = Ambiente::novo(porta_livre(), false).await;
    let nativo = ModuloNativoFalso::novo("x");
    amb.preparar(Some(&nativo), Destino::Servico);
    let porteiro = amb.servico.porteiro().unwrap();
    porteiro
        .definir_rota("telegram-ai-gateway", Destino::Plugin)
        .unwrap();

    let rotas = porteiro.rotas();

    assert!(
        !rotas.iter().any(|r| r.modulo == "ai-ecosystem"),
        "{rotas:?}"
    );
    assert!(rotas.len() >= 3, "{rotas:?}");
    for rota in &rotas {
        assert_eq!(
            rota.portado,
            ai_ecosystem_core::rotas::esta_portado(&rota.modulo),
            "{rota:?}"
        );
    }
    assert!(rotas.iter().any(|r| r.portado), "{rotas:?}");
    assert!(rotas.iter().any(|r| !r.portado), "{rotas:?}");
    let vault = rotas.iter().find(|r| r.modulo == MODULO).unwrap();
    assert_eq!(vault.destino, Destino::Servico);
    assert_eq!(vault.nome, "AI Vault Search");
    // search (do plugin) e find (só do nativo).
    assert_eq!(vault.tools, 2);
    assert!(porteiro.nativo(MODULO).is_some());
    assert!(porteiro.nativo("ai-kanban").is_none());
}

#[tokio::test]
#[ignore = "ponte legada do plugin Obsidian removida na v0.2.0"]
async fn tool_assumida_troca_modulo_da_entrada_e_segue_rota_do_modulo() {
    let cofre = cofre_de_teste(porta_livre());
    inserir_tool_com_efeito(
        cofre.path(),
        "ai-ecosystem",
        "jira_get_issue",
        "Do plugin",
        "leitura",
    );
    let mut amb = Ambiente::novo_com_cofre(cofre, false).await;
    let porteiro = amb.servico.porteiro().unwrap();
    assert_eq!(
        porteiro.com_catalogo(|c| c.obter("jira_get_issue").unwrap().modulo.clone()),
        "ai-ecosystem"
    );

    let nativo_env = ModuloNativoFalso::configurado(
        "environment-variables",
        "resposta da api nativa",
        false,
        vec![tool_nativa_com(
            "environment-variables",
            "jira_get_issue",
            "leitura",
        )],
        true,
        None,
    );
    porteiro.definir_nativos(vec![nativo_env.clone()]);
    porteiro
        .definir_rota("environment-variables", Destino::Servico)
        .unwrap();

    assert_eq!(
        porteiro.com_catalogo(|c| c.obter("jira_get_issue").unwrap().modulo.clone()),
        "environment-variables"
    );

    let sessao = amb.inicializar().await;
    let resposta = amb.chamar(&sessao, "jira_get_issue", json!({})).await;

    assert!(!eh_erro(&resposta), "{resposta}");
    assert_eq!(texto(&resposta), "resposta da api nativa");
    assert_eq!(nativo_env.chamadas(), 1);
    let linhas = amb.registro().await;
    assert_eq!(linhas.len(), 1);
    assert_eq!(linhas[0].destino, "servico");
    assert_eq!(linhas[0].tool, "jira_get_issue");
}

#[tokio::test]
#[ignore = "ponte legada do plugin Obsidian removida na v0.2.0"]
async fn rota_sombra_com_tool_externo_chama_so_plugin_e_nao_grava_diferenca() {
    let (porta_plugin, plugin) = plugin_falso(Some("resposta do plugin")).await;
    let cofre = cofre_de_teste(porta_plugin);
    inserir_tool_com_efeito(
        cofre.path(),
        MODULO,
        "acao_externa",
        "Ação externa",
        "externo",
    );
    let mut amb = Ambiente::novo_com_cofre(cofre, true).await;
    let nativo = ModuloNativoFalso::configurado(
        MODULO,
        "resposta nativa",
        false,
        vec![
            tool_nativa("search"),
            tool_nativa_com(MODULO, "acao_externa", "externo"),
        ],
        false,
        None,
    );
    amb.preparar(Some(&nativo), Destino::Sombra);
    let sessao = amb.inicializar().await;

    let direta = amb.chamar(&sessao, "acao_externa", json!({})).await;
    assert!(!eh_erro(&direta), "{direta}");
    assert_eq!(texto(&direta), "resposta do plugin");

    // Lote misturando leitura e externo na rota sombra também não dispara comparação.
    let lote = amb
        .chamar(
            &sessao,
            "tools_run",
            json!({"calls": [
                {"id": "search", "args": {"q": "a"}},
                {"id": "acao_externa", "args": {}}
            ]}),
        )
        .await;
    assert!(!eh_erro(&lote), "{lote}");
    assert_eq!(texto(&lote), "resposta do plugin");

    tokio::time::sleep(Duration::from_millis(150)).await;
    assert_eq!(plugin.chamadas(), 2);
    assert_eq!(nativo.chamadas(), 0);
    assert!(amb.diferencas().is_empty());

    let linhas = amb.registro().await;
    assert_eq!(linhas.len(), 2);
    assert!(linhas.iter().all(|l| l.destino == "plugin"), "{linhas:?}");
}

#[tokio::test]
#[ignore = "ponte legada do plugin Obsidian removida na v0.2.0"]
async fn rota_sombra_com_tool_leitura_compara_e_registra_diferenca() {
    let (porta_plugin, plugin) = plugin_falso(Some("leitura do plugin")).await;
    let mut amb = Ambiente::novo(porta_plugin, true).await;
    let nativo = ModuloNativoFalso::configurado(
        "environment-variables",
        "leitura do servico",
        false,
        vec![tool_nativa_com(
            "environment-variables",
            "consulta_leitura",
            "leitura",
        )],
        true,
        None,
    );
    let porteiro = amb.servico.porteiro().unwrap();
    porteiro.definir_nativos(vec![nativo.clone()]);
    porteiro
        .definir_rota("environment-variables", Destino::Sombra)
        .unwrap();
    let sessao = amb.inicializar().await;

    let resposta = amb.chamar(&sessao, "consulta_leitura", json!({})).await;

    assert!(!eh_erro(&resposta), "{resposta}");
    assert_eq!(texto(&resposta), "leitura do plugin");
    assert_eq!(plugin.chamadas(), 1);
    let difs = amb.esperar_diferenca().await;
    assert_eq!(difs.len(), 1);
    assert_eq!(difs[0].tool, "consulta_leitura");
    assert_eq!(nativo.chamadas(), 1);

    let linhas = amb.registro().await;
    assert_eq!(linhas.len(), 1);
    assert_eq!(linhas[0].destino, "sombra");
}

#[tokio::test]
async fn nativo_recebe_nome_do_agente_em_chamar_com_contexto() {
    let (porta_plugin, _plugin) = plugin_falso(Some("plugin")).await;
    let mut amb = Ambiente::novo(porta_plugin, true).await;
    let nativo = ModuloNativoFalso::novo("ok");
    amb.preparar(Some(&nativo), Destino::Servico);
    let sessao = amb.inicializar().await;

    let resp_servico = amb
        .chamar(
            &sessao,
            "search",
            json!({"q": "x", "projeto": "C:/repos/app"}),
        )
        .await;
    assert!(!eh_erro(&resp_servico), "{resp_servico}");

    amb.servico
        .porteiro()
        .unwrap()
        .definir_rota(MODULO, Destino::Sombra)
        .unwrap();
    let resp_sombra = amb.chamar(&sessao, "search", json!({"q": "y"})).await;
    assert!(!eh_erro(&resp_sombra), "{resp_sombra}");
    esperar_chamadas(&nativo, 2).await;

    let contextos = nativo.contextos();
    assert_eq!(contextos.len(), 2);
    assert_eq!(contextos[0].agente, "Claude Code");
    assert_eq!(contextos[0].sessao, sessao);
    assert_eq!(contextos[0].projeto.as_deref(), Some("C:/repos/app"));
    assert_eq!(contextos[1].agente, "Claude Code");
    assert_eq!(contextos[1].sessao, sessao);

    let linhas = amb.registro().await;
    assert_eq!(linhas.len(), 2);
    assert!(linhas
        .iter()
        .all(|l| l.agente.as_deref() == Some("Claude Code")));
}

#[tokio::test]
#[ignore = "ponte legada do plugin Obsidian removida na v0.2.0"]
async fn redator_do_nativo_redige_diferenca_erro_e_aprovacao() {
    let (porta_plugin, _plugin) = plugin_falso(Some("plugin com segredo-de-teste")).await;
    let mut amb = Ambiente::novo(porta_plugin, true).await;
    let redator: Redator = Arc::new(|t: &str| t.replace("segredo-de-teste", "***"));
    let nativo_sombra = ModuloNativoFalso::configurado(
        MODULO,
        "servico com segredo-de-teste",
        false,
        vec![tool_nativa("search")],
        false,
        Some(redator.clone()),
    );
    let nativo_erro = ModuloNativoFalso::configurado(
        "environment-variables",
        "falha com segredo-de-teste",
        true,
        vec![tool_nativa_com(
            "environment-variables",
            "api_falha",
            "externo",
        )],
        true,
        Some(redator),
    );
    let porteiro = amb.servico.porteiro().unwrap();
    porteiro.definir_nativos(vec![nativo_sombra, nativo_erro]);
    porteiro.definir_rota(MODULO, Destino::Sombra).unwrap();
    porteiro
        .definir_rota("environment-variables", Destino::Servico)
        .unwrap();
    porteiro
        .adicionar_regra(NovaRegra {
            tool: "api_falha".to_string(),
            projeto: None,
            acao: Acao::Aprovar,
            descricao: None,
        })
        .unwrap();

    let pedidos: Arc<Mutex<Vec<PedidoAprovacao>>> = Arc::default();
    let aprovacoes = amb.servico.aprovacoes();
    let fraca = Arc::downgrade(&aprovacoes);
    let pedidos_cb = pedidos.clone();
    aprovacoes.definir_aviso(Arc::new(move |pedido: PedidoAprovacao| {
        pedidos_cb.lock().unwrap().push(pedido.clone());
        let fraca = fraca.clone();
        tokio::spawn(async move {
            if let Some(ap) = fraca.upgrade() {
                ap.decidir(&pedido.id, true);
            }
        });
    }));

    let sessao = amb.inicializar().await;

    let resp_sombra = amb
        .chamar(&sessao, "search", json!({"q": "segredo-de-teste"}))
        .await;
    assert!(!eh_erro(&resp_sombra), "{resp_sombra}");
    let difs = amb.esperar_diferenca().await;
    assert_eq!(difs.len(), 1);
    for campo in [
        &difs[0].args,
        &difs[0].resumo,
        &difs[0].plugin,
        &difs[0].servico,
    ] {
        assert!(!campo.contains("segredo-de-teste"), "vazou em {campo}");
        assert!(campo.contains("***"), "faltou *** em {campo}");
    }

    let resp_erro = amb
        .chamar(&sessao, "api_falha", json!({"q": "segredo-de-teste"}))
        .await;
    assert!(eh_erro(&resp_erro), "{resp_erro}");
    {
        let pedidos = pedidos.lock().unwrap();
        assert_eq!(pedidos.len(), 1);
        assert!(!pedidos[0].resumo_args.contains("segredo-de-teste"));
        assert!(pedidos[0].resumo_args.contains("***"));
    }

    let linhas = amb.registro().await;
    let chamada_erro = linhas.iter().find(|l| l.tool == "api_falha").unwrap();
    let msg_erro = chamada_erro.erro.as_deref().unwrap();
    assert!(!msg_erro.contains("segredo-de-teste"), "{msg_erro}");
    assert!(msg_erro.contains("***"), "{msg_erro}");
}

#[tokio::test]
async fn depois_de_travar_redigir_externo_devolve_texto_igual() {
    let mut amb = Ambiente::novo(porta_livre(), false).await;
    let redator: Redator = Arc::new(|t: &str| t.replace("segredo-de-teste", "***"));
    let nativo = ModuloNativoFalso::configurado(
        MODULO,
        "ok",
        false,
        vec![tool_nativa("search")],
        false,
        Some(redator),
    );
    amb.preparar(Some(&nativo), Destino::Servico);

    assert_eq!(
        redigir_externo("antes segredo-de-teste depois"),
        "antes *** depois"
    );

    amb.servico.travar().await.unwrap();

    assert_eq!(
        redigir_externo("antes segredo-de-teste depois"),
        "antes segredo-de-teste depois"
    );
}

/// Cofre de teste com a tool de leitura "x_ler" no plugin do Vault Search, e o módulo nativo
/// falso que também a responde.
async fn ambiente_com_x_ler(
    resposta_plugin: &str,
    resposta_nativo: &str,
) -> (Ambiente, Arc<PluginFalso>, Arc<ModuloNativoFalso>) {
    let (porta_plugin, plugin) = plugin_falso(Some(resposta_plugin)).await;
    let cofre = cofre_de_teste(porta_plugin);
    inserir_tool_com_efeito(cofre.path(), MODULO, "x_ler", "Leitura x", "leitura");
    let amb = Ambiente::novo_com_cofre(cofre, true).await;
    let nativo = ModuloNativoFalso::configurado(
        MODULO,
        resposta_nativo,
        false,
        vec![tool_nativa("x_ler")],
        false,
        None,
    );
    (amb, plugin, nativo)
}

#[tokio::test]
#[ignore = "ponte legada do plugin Obsidian removida na v0.2.0"]
async fn sombra_com_tool_que_o_modulo_nao_compara_vai_so_ao_plugin() {
    let (mut amb, plugin, nativo) = ambiente_com_x_ler("do plugin", "do nativo").await;
    nativo.nao_comparar("x_ler");
    amb.preparar(Some(&nativo), Destino::Sombra);
    let sessao = amb.inicializar().await;

    let resposta = amb.chamar(&sessao, "x_ler", json!({})).await;

    assert!(!eh_erro(&resposta), "{resposta}");
    assert_eq!(texto(&resposta), "do plugin");
    tokio::time::sleep(Duration::from_millis(150)).await;
    assert_eq!(plugin.chamadas(), 1);
    assert_eq!(nativo.chamadas(), 0);
    assert!(amb.diferencas().is_empty());

    let linhas = amb.registro().await;
    assert_eq!(linhas.len(), 1);
    assert_eq!(linhas[0].tool, "x_ler");
    assert_eq!(linhas[0].destino, "plugin");
}

#[tokio::test]
#[ignore = "ponte legada do plugin Obsidian removida na v0.2.0"]
async fn sombra_com_tool_que_o_modulo_compara_segue_na_sombra() {
    let (mut amb, plugin, nativo) = ambiente_com_x_ler("igual", "igual").await;
    amb.preparar(Some(&nativo), Destino::Sombra);
    let sessao = amb.inicializar().await;

    let resposta = amb.chamar(&sessao, "x_ler", json!({})).await;

    assert!(!eh_erro(&resposta), "{resposta}");
    assert_eq!(texto(&resposta), "igual");
    assert_eq!(plugin.chamadas(), 1);
    esperar_chamadas(&nativo, 1).await;
    tokio::time::sleep(Duration::from_millis(200)).await;

    let linhas = amb.registro().await;
    assert_eq!(linhas.len(), 1);
    assert_eq!(linhas[0].destino, "sombra");
}

#[tokio::test]
#[ignore = "ponte legada do plugin Obsidian removida na v0.2.0"]
async fn definir_nativos_e_definir_rota_avisam_rota_mudou() {
    let amb = Ambiente::novo(porta_livre(), false).await;
    let nativo = ModuloNativoFalso::novo("x");
    let porteiro = amb.servico.porteiro().unwrap();

    porteiro.definir_nativos(vec![nativo.clone()]);
    assert_eq!(nativo.rotas_avisadas(), vec![Destino::Plugin]);

    porteiro.definir_rota(MODULO, Destino::Servico).unwrap();
    assert_eq!(
        nativo.rotas_avisadas(),
        vec![Destino::Plugin, Destino::Servico]
    );

    // Rota de outro módulo não avisa este.
    porteiro.definir_rota("ai-kanban", Destino::Plugin).unwrap();
    assert_eq!(nativo.rotas_avisadas().len(), 2);
}

#[tokio::test]
async fn encerrar_sessao_avisa_todos_os_nativos_com_o_id_exibido() {
    let amb = Ambiente::novo(porta_livre(), false).await;
    let vault = ModuloNativoFalso::novo("x");
    let env = ModuloNativoFalso::configurado(
        "environment-variables",
        "y",
        false,
        vec![tool_nativa_com(
            "environment-variables",
            "env_ler",
            "leitura",
        )],
        false,
        None,
    );
    let porteiro = amb.servico.porteiro().unwrap();
    porteiro.definir_nativos(vec![vault.clone(), env.clone()]);

    let sessao_a = amb.inicializar().await;
    let sessao_b = amb.inicializar().await;
    amb.encerrar(&sessao_a, None).await;
    amb.encerrar(&sessao_b, Some("externa-b")).await;

    let esperado = vec![sessao_a.clone(), "externa-b".to_string()];
    assert_eq!(vault.sessoes_encerradas(), esperado);
    assert_eq!(env.sessoes_encerradas(), esperado);
}

/// Ambiente com a tool `x_status` no tools.db do plugin `ai-log-manager` e um módulo nativo falso
/// que oculta as tools do plugin quando a rota é `Servico`.
async fn ambiente_logs(
    porta_plugin: u16,
    com_token_plugin: bool,
) -> (Ambiente, Arc<ModuloNativoFalso>) {
    let cofre = cofre_de_teste(porta_plugin);
    inserir_tool(cofre.path(), MODULO_LOGS, "x_status", "Estado do log");
    let amb = Ambiente::novo_com_cofre(cofre, com_token_plugin).await;
    let nativo = ModuloNativoFalso::que_oculta_tools(MODULO_LOGS);
    (amb, nativo)
}

#[tokio::test]
#[ignore = "ponte legada do plugin Obsidian removida na v0.2.0"]
async fn catalogo_oculta_logs_em_servico() {
    let (porta_plugin, _plugin) = plugin_falso(Some("do plugin")).await;
    let (amb, nativo) = ambiente_logs(porta_plugin, true).await;
    let porteiro = amb.servico.porteiro().unwrap();
    porteiro.definir_nativos(vec![nativo]);
    porteiro
        .definir_rota(MODULO_LOGS, Destino::Servico)
        .unwrap();

    porteiro.com_catalogo(|c| {
        assert!(c.obter("x_status").is_none());
        assert!(!c.todas().any(|t| t.id == "x_status"));
        assert!(!c.modulos().contains(&MODULO_LOGS.to_string()));
        assert_eq!(c.contar_do_modulo(MODULO_LOGS), 0);
        assert!(c.esta_oculta("x_status"));
        assert!(!sugerir("x_status", c, 5).contains(&"x_status".to_string()));
        assert!(!documentacao::gerar_bloco(c, None).contains("x_status"));
        assert!(c.obter("search").is_some());
        assert!(c.obter("kanban_list_boards").is_some());
    });

    let rota = porteiro
        .rotas()
        .into_iter()
        .find(|r| r.modulo == MODULO_LOGS)
        .unwrap();
    assert_eq!(rota.destino, Destino::Servico);
    assert_eq!(rota.tools, 0);
}

#[tokio::test]
#[ignore = "ponte legada do plugin Obsidian removida na v0.2.0"]
async fn catalogo_mantem_logs_em_plugin_e_sombra() {
    let (porta_plugin, plugin) = plugin_falso(Some("do plugin")).await;
    let (mut amb, nativo) = ambiente_logs(porta_plugin, true).await;
    let porteiro = amb.servico.porteiro().unwrap();
    porteiro.definir_nativos(vec![nativo]);
    let sessao = amb.inicializar().await;

    for (chamadas_esperadas, destino) in [(1, Destino::Plugin), (2, Destino::Sombra)] {
        porteiro.definir_rota(MODULO_LOGS, destino).unwrap();
        porteiro.com_catalogo(|c| {
            assert!(c.obter("x_status").is_some(), "sumiu em {destino:?}");
            assert!(c.todas().any(|t| t.id == "x_status"));
            assert!(c.modulos().contains(&MODULO_LOGS.to_string()));
            assert_eq!(c.contar_do_modulo(MODULO_LOGS), 1);
            assert!(!c.esta_oculta("x_status"));
        });
        let resposta = amb.chamar(&sessao, "x_status", json!({})).await;
        assert!(!eh_erro(&resposta), "{resposta}");
        assert_eq!(texto(&resposta), "do plugin");
        assert_eq!(plugin.chamadas(), chamadas_esperadas);
    }

    amb.registro().await;
}

#[tokio::test]
#[ignore = "ponte legada do plugin Obsidian removida na v0.2.0"]
async fn troca_de_rota_reaparece_a_tool() {
    let (porta_plugin, plugin) = plugin_falso(Some("do plugin")).await;
    let (amb, nativo) = ambiente_logs(porta_plugin, true).await;
    let porteiro = amb.servico.porteiro().unwrap();
    porteiro.definir_nativos(vec![nativo]);
    let sessao = amb.inicializar().await;

    let rotas_srv = porteiro
        .definir_rota(MODULO_LOGS, Destino::Servico)
        .unwrap();
    assert_eq!(
        rotas_srv
            .iter()
            .find(|r| r.modulo == MODULO_LOGS)
            .unwrap()
            .tools,
        0
    );
    porteiro.com_catalogo(|c| {
        assert!(c.obter("x_status").is_none());
        assert!(c.esta_oculta("x_status"));
    });

    // De servico para plugin: a tool reaparece na hora, sem reiniciar.
    let rotas_plg = porteiro.definir_rota(MODULO_LOGS, Destino::Plugin).unwrap();
    assert_eq!(
        rotas_plg
            .iter()
            .find(|r| r.modulo == MODULO_LOGS)
            .unwrap()
            .tools,
        1
    );
    porteiro.com_catalogo(|c| {
        assert!(c.obter("x_status").is_some());
        assert!(c.todas().any(|t| t.id == "x_status"));
        assert!(!c.esta_oculta("x_status"));
    });
    let resp_plugin = amb.chamar(&sessao, "x_status", json!({})).await;
    assert!(!eh_erro(&resp_plugin), "{resp_plugin}");
    assert_eq!(plugin.chamadas(), 1);

    // De volta para servico: some de novo.
    porteiro
        .definir_rota(MODULO_LOGS, Destino::Servico)
        .unwrap();
    porteiro.com_catalogo(|c| {
        assert!(c.obter("x_status").is_none());
        assert_eq!(c.contar_do_modulo(MODULO_LOGS), 0);
        assert!(c.esta_oculta("x_status"));
    });
    let resp_servico = amb.chamar(&sessao, "x_status", json!({})).await;
    assert!(eh_erro(&resp_servico), "{resp_servico}");
    assert_eq!(plugin.chamadas(), 1);

    // Para sombra: volta a aparecer.
    porteiro.definir_rota(MODULO_LOGS, Destino::Sombra).unwrap();
    porteiro.com_catalogo(|c| {
        assert!(c.obter("x_status").is_some());
        assert!(!c.esta_oculta("x_status"));
    });
}

#[tokio::test]
#[ignore = "ponte legada do plugin Obsidian removida na v0.2.0"]
async fn ocultacao_sobrevive_a_recarga_do_catalogo() {
    let (porta_plugin, _plugin) = plugin_falso(Some("do plugin")).await;
    let (amb, nativo) = ambiente_logs(porta_plugin, true).await;
    let porteiro = amb.servico.porteiro().unwrap();
    porteiro.definir_nativos(vec![nativo]);
    porteiro
        .definir_rota(MODULO_LOGS, Destino::Servico)
        .unwrap();
    let sessao = amb.inicializar().await;

    tokio::time::sleep(Duration::from_millis(1100)).await;
    inserir_tool(amb._cofre.path(), MODULO_LOGS, "x_nova", "Nova do log");
    inserir_tool(
        amb._cofre.path(),
        "ai-kanban",
        "kanban_nova",
        "Nova do kanban",
    );

    // Chamar a tool nova de outro módulo força recarregar_se_mudou() no porteiro.
    let resp_kanban = amb.chamar(&sessao, "kanban_nova", json!({})).await;
    assert!(!eh_erro(&resp_kanban), "{resp_kanban}");

    porteiro.com_catalogo(|c| {
        assert!(c.obter("kanban_nova").is_some());
        assert!(c.obter("x_status").is_none());
        assert!(c.obter("x_nova").is_none());
        assert_eq!(c.contar_do_modulo(MODULO_LOGS), 0);
        assert!(c.esta_oculta("x_status"));
        assert!(c.esta_oculta("x_nova"));
    });

    let resp_logs = amb.chamar(&sessao, "x_nova", json!({})).await;
    assert!(eh_erro(&resp_logs), "{resp_logs}");
    assert_eq!(
        texto(&resp_logs),
        "A tool x_nova foi removida: o log da conversa é criado e atualizado automaticamente pelo app, sem tool."
    );
}

#[tokio::test]
#[ignore = "ponte legada do plugin Obsidian removida na v0.2.0"]
async fn tool_oculta_responde_mensagem_clara() {
    let (porta_plugin, plugin) = plugin_falso(Some("do plugin")).await;
    let (mut amb, nativo) = ambiente_logs(porta_plugin, true).await;
    let porteiro = amb.servico.porteiro().unwrap();
    porteiro.definir_nativos(vec![nativo.clone()]);
    porteiro
        .definir_rota(MODULO_LOGS, Destino::Servico)
        .unwrap();
    let sessao = amb.inicializar().await;

    let direta = amb.chamar(&sessao, "x_status", json!({})).await;
    let simples = amb
        .chamar(&sessao, "tools_run", json!({"id": "x_status", "args": {}}))
        .await;

    let esperado = "A tool x_status foi removida: o log da conversa é criado e atualizado automaticamente pelo app, sem tool.";
    for resp in [&direta, &simples] {
        assert!(eh_erro(resp), "{resp}");
        let msg = texto(resp);
        assert_eq!(msg, esperado);
        assert!(!msg.to_lowercase().contains("você quis dizer"), "{msg}");
    }
    assert_eq!(plugin.chamadas(), 0);
    assert_eq!(nativo.chamadas(), 0);

    let linhas = amb.registro().await;
    assert_eq!(linhas.len(), 2);
    assert!(linhas.iter().all(|l| l.destino == "porteiro"), "{linhas:?}");
    assert!(linhas.iter().all(|l| l.erro.is_some()));
}

#[tokio::test]
#[ignore = "ponte legada do plugin Obsidian removida na v0.2.0"]
async fn outros_modulos_nao_mudam() {
    let (porta_plugin, plugin) = plugin_falso(Some("do plugin")).await;
    let cofre = cofre_de_teste(porta_plugin);
    inserir_tool(cofre.path(), MODULO_LOGS, "x_status", "Estado do log");
    let mut amb = Ambiente::novo_com_cofre(cofre, true).await;
    let vault = ModuloNativoFalso::novo("resposta do vault");
    let logs = ModuloNativoFalso::que_oculta_tools(MODULO_LOGS);
    let porteiro = amb.servico.porteiro().unwrap();
    porteiro.definir_nativos(vec![vault.clone(), logs]);
    porteiro.definir_rota(MODULO, Destino::Servico).unwrap();
    porteiro
        .definir_rota(MODULO_LOGS, Destino::Servico)
        .unwrap();

    porteiro.com_catalogo(|c| {
        assert!(c.obter("search").is_some());
        assert!(c.obter("find").is_some());
        assert!(c.obter("kanban_list_boards").is_some());
        assert_eq!(c.contar_do_modulo(MODULO), 2);
        assert_eq!(c.contar_do_modulo("ai-kanban"), 1);
        assert!(!c.esta_oculta("search"));
        assert!(!c.esta_oculta("find"));
        assert!(!c.esta_oculta("kanban_list_boards"));
        assert!(c.esta_oculta("x_status"));
    });

    let sessao = amb.inicializar().await;
    let resp_vault = amb.chamar(&sessao, "search", json!({"q": "x"})).await;
    assert!(!eh_erro(&resp_vault), "{resp_vault}");
    assert_eq!(texto(&resp_vault), "resposta do vault");
    assert_eq!(vault.chamadas(), 1);

    let resp_kanban = amb.chamar(&sessao, "kanban_list_boards", json!({})).await;
    assert!(!eh_erro(&resp_kanban), "{resp_kanban}");
    assert_eq!(texto(&resp_kanban), "do plugin");
    assert_eq!(plugin.chamadas(), 1);

    let resp_desconhecida = amb.chamar(&sessao, "serch", json!({})).await;
    assert!(eh_erro(&resp_desconhecida), "{resp_desconhecida}");
    let msg = texto(&resp_desconhecida);
    assert!(msg.contains("Você quis dizer: search"), "{msg}");
    assert!(!msg.contains("x_status"), "{msg}");

    amb.registro().await;
}

const MODULO_SCRIPTS: &str = "ai-ecosystem-scripts";
const MODULO_AI_SCRIPTS: &str = "ai-scripts";

async fn ambiente_scripts(
    porta_plugin: u16,
    com_token_plugin: bool,
) -> (Ambiente, Arc<ModuloNativoFalso>) {
    let cofre = cofre_de_teste(porta_plugin);
    inserir_tool_com_efeito(
        cofre.path(),
        "ai-ecosystem",
        "ecosystem_list_scripts",
        "Lista scripts",
        "leitura",
    );
    inserir_tool(
        cofre.path(),
        MODULO_AI_SCRIPTS,
        "run_ai_script",
        "Roda script do AI Scripts",
    );
    inserir_tool_com_efeito(
        cofre.path(),
        MODULO_AI_SCRIPTS,
        "list_ai_scripts",
        "Lista scripts do AI Scripts",
        "leitura",
    );
    let amb = Ambiente::novo_com_cofre(cofre, com_token_plugin).await;
    let nativo = ModuloNativoFalso::que_oculta_modulos_extras(
        MODULO_SCRIPTS,
        vec![tool_nativa_com(
            MODULO_SCRIPTS,
            "ecosystem_list_scripts",
            "leitura",
        )],
        true,
        vec![MODULO_AI_SCRIPTS.to_string()],
    );
    (amb, nativo)
}

#[tokio::test]
#[ignore = "ponte legada do plugin Obsidian removida na v0.2.0"]
async fn modulos_extras_somem_do_catalogo_em_servico() {
    let (porta_plugin, _plugin) = plugin_falso(Some("do plugin")).await;
    let (amb, nativo) = ambiente_scripts(porta_plugin, true).await;
    let porteiro = amb.servico.porteiro().unwrap();
    porteiro.definir_nativos(vec![nativo]);
    porteiro
        .definir_rota(MODULO_SCRIPTS, Destino::Servico)
        .unwrap();

    porteiro.com_catalogo(|c| {
        assert!(c.obter("run_ai_script").is_none());
        assert!(c.obter("list_ai_scripts").is_none());
        assert!(!c
            .todas()
            .any(|t| t.id == "run_ai_script" || t.id == "list_ai_scripts"));
        assert!(!c.modulos().contains(&MODULO_AI_SCRIPTS.to_string()));
        assert_eq!(c.contar_do_modulo(MODULO_AI_SCRIPTS), 0);
        assert!(c.esta_oculta("run_ai_script"));
        assert!(c.esta_oculta("list_ai_scripts"));
    });
}

#[tokio::test]
#[ignore = "ponte legada do plugin Obsidian removida na v0.2.0"]
async fn modulos_extras_voltam_fora_de_servico() {
    let (porta_plugin, plugin) = plugin_falso(Some("do plugin")).await;
    let (mut amb, nativo) = ambiente_scripts(porta_plugin, true).await;
    let porteiro = amb.servico.porteiro().unwrap();
    porteiro.definir_nativos(vec![nativo]);
    let sessao = amb.inicializar().await;

    porteiro
        .definir_rota(MODULO_SCRIPTS, Destino::Servico)
        .unwrap();
    porteiro.com_catalogo(|c| {
        assert!(c.obter("run_ai_script").is_none());
        assert!(c.esta_oculta("run_ai_script"));
    });

    for (chamadas_esperadas, destino) in [(1, Destino::Plugin), (2, Destino::Sombra)] {
        porteiro.definir_rota(MODULO_SCRIPTS, destino).unwrap();
        porteiro.com_catalogo(|c| {
            assert!(c.obter("run_ai_script").is_some(), "sumiu em {destino:?}");
            assert!(c.obter("list_ai_scripts").is_some());
            assert!(c.modulos().contains(&MODULO_AI_SCRIPTS.to_string()));
            assert_eq!(c.contar_do_modulo(MODULO_AI_SCRIPTS), 2);
            assert!(!c.esta_oculta("run_ai_script"));
            assert!(!c.esta_oculta("list_ai_scripts"));
        });
        let resposta = amb.chamar(&sessao, "run_ai_script", json!({})).await;
        assert!(!eh_erro(&resposta), "{resposta}");
        assert_eq!(texto(&resposta), "do plugin");
        assert_eq!(plugin.chamadas(), chamadas_esperadas);
    }

    amb.registro().await;
}

#[tokio::test]
#[ignore = "ponte legada do plugin Obsidian removida na v0.2.0"]
async fn modulos_extras_nao_afetam_os_modulos_proprios() {
    let (porta_plugin, _plugin) = plugin_falso(Some("do plugin")).await;
    let (mut amb, nativo) = ambiente_scripts(porta_plugin, true).await;
    let porteiro = amb.servico.porteiro().unwrap();
    porteiro.definir_nativos(vec![nativo.clone()]);
    porteiro
        .definir_rota(MODULO_SCRIPTS, Destino::Servico)
        .unwrap();

    porteiro.com_catalogo(|c| {
        // As próprias tools do módulo (oculta_tools_do_plugin == false) e dos outros módulos continuam visíveis.
        assert!(c.obter("ecosystem_list_scripts").is_some());
        assert!(!c.esta_oculta("ecosystem_list_scripts"));
        assert_eq!(c.contar_do_modulo(MODULO_SCRIPTS), 1);
        assert!(c.obter("search").is_some());
        assert!(!c.esta_oculta("search"));
        assert!(c.obter("kanban_list_boards").is_some());
        assert!(!c.esta_oculta("kanban_list_boards"));
        // Já o módulo extra fica oculto.
        assert!(c.obter("run_ai_script").is_none());
        assert!(c.esta_oculta("run_ai_script"));
    });

    let sessao = amb.inicializar().await;
    let resp = amb
        .chamar(&sessao, "ecosystem_list_scripts", json!({}))
        .await;
    assert!(!eh_erro(&resp), "{resp}");
    assert_eq!(texto(&resp), "do servico");
    assert_eq!(nativo.chamadas(), 1);

    amb.registro().await;
}
