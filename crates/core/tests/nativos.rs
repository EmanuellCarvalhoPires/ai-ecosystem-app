//! Testes de integração dos módulos nativos no porteiro.

use std::path::Path;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};

use ai_ecosystem_core::catalogo::ToolCatalogo;
use ai_ecosystem_core::contrato::resultado_texto;
use ai_ecosystem_core::mcp::Futuro;
use ai_ecosystem_core::nativos::{ContextoChamadaNativa, ModuloNativo};
use ai_ecosystem_core::protecao::{redigir, Redator};
use ai_ecosystem_core::servico::Servico;
use ai_ecosystem_core::uso::{self, ChamadaRegistrada, FiltroChamadas};
use rusqlite::Connection;
use serde_json::{json, Value};

const SENHA: &str = "senha-de-teste";
const MODULO: &str = "ai-vault-search";

const CRIAR_TOOLS: &str = "CREATE TABLE IF NOT EXISTS tools (name TEXT PRIMARY KEY, module_id TEXT NOT NULL, title TEXT, description TEXT NOT NULL DEFAULT '', categoria TEXT NOT NULL DEFAULT '', resumo TEXT NOT NULL DEFAULT '', efeito TEXT NOT NULL DEFAULT 'externo', exposicao TEXT NOT NULL DEFAULT 'indice', aprovacao TEXT, input_schema TEXT, hash TEXT NOT NULL, updated_at INTEGER NOT NULL, kind TEXT NOT NULL DEFAULT 'tool', exemplo_json TEXT)";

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

/// Cofre falso de teste.
fn cofre_de_teste() -> tempfile::TempDir {
    let cofre = tempfile::tempdir().unwrap();
    inserir_tool_com_efeito(cofre.path(), MODULO, "search", "Busca no cofre", "leitura");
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
    redator: Option<Redator>,
    chamadas: AtomicUsize,
    vistos: Mutex<Vec<(String, Value)>>,
    contextos: Mutex<Vec<ContextoChamadaNativa>>,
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
            None,
        )
    }

    fn configurado(
        modulo: &str,
        texto: &str,
        erro: bool,
        tools: Vec<ToolCatalogo>,
        redator: Option<Redator>,
    ) -> Arc<ModuloNativoFalso> {
        Arc::new(ModuloNativoFalso {
            modulo: modulo.to_string(),
            texto: Mutex::new(texto.to_string()),
            erro,
            tools,
            redator,
            chamadas: AtomicUsize::new(0),
            vistos: Mutex::new(Vec::new()),
            contextos: Mutex::new(Vec::new()),
            sessoes_encerradas: Mutex::new(Vec::new()),
        })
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

    fn redator(&self) -> Option<Redator> {
        self.redator.clone()
    }

    fn estado(&self) -> Value {
        json!({"pronto": true})
    }

    fn sessao_encerrada(&self, sessao: &str) {
        self.sessoes_encerradas
            .lock()
            .unwrap()
            .push(sessao.to_string());
    }
}

// ---------------------------------------------------------------------------------------------
// Ambiente
// ---------------------------------------------------------------------------------------------

struct Ambiente {
    servico: Servico,
    token: String,
    porta: u16,
    http: reqwest::Client,
    _dados: tempfile::TempDir,
    _cofre: tempfile::TempDir,
}

impl Ambiente {
    async fn novo() -> Ambiente {
        let cofre = cofre_de_teste();
        let dados = tempfile::tempdir().unwrap();
        let mut servico = Servico::novo(dados.path().to_path_buf()).unwrap();
        servico
            .configurar(cofre.path().to_path_buf(), u32::from(porta_livre()), SENHA)
            .await
            .unwrap();
        let token = servico.emitir_token("Claude Code", "claude-code").unwrap();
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

    fn preparar(&self, nativo: &Arc<ModuloNativoFalso>) {
        let porteiro = self.servico.porteiro().unwrap();
        let nativo: Arc<dyn ModuloNativo> = nativo.clone();
        porteiro.definir_nativos(vec![nativo]);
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

// ---------------------------------------------------------------------------------------------
// Cenários
// ---------------------------------------------------------------------------------------------

#[tokio::test]
async fn servico_responde_direto_e_via_tools_run() {
    let mut amb = Ambiente::novo().await;
    let nativo = ModuloNativoFalso::novo("resposta do serviço");
    amb.preparar(&nativo);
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
async fn lote_com_dois_itens_nativos() {
    let mut amb = Ambiente::novo().await;
    let nativo = ModuloNativoFalso::novo("achei");
    amb.preparar(&nativo);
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
async fn nativo_recebe_nome_do_agente_em_chamar_com_contexto() {
    let mut amb = Ambiente::novo().await;
    let nativo = ModuloNativoFalso::novo("ok");
    amb.preparar(&nativo);
    let sessao = amb.inicializar().await;

    let resp_servico = amb
        .chamar(
            &sessao,
            "search",
            json!({"q": "x", "projeto": "C:/repos/app"}),
        )
        .await;
    assert!(!eh_erro(&resp_servico), "{resp_servico}");
    assert_eq!(nativo.chamadas(), 1);

    let contextos = nativo.contextos();
    assert_eq!(contextos.len(), 1);
    assert_eq!(contextos[0].agente, "Claude Code");
    assert_eq!(contextos[0].sessao, sessao);
    assert_eq!(contextos[0].projeto.as_deref(), Some("C:/repos/app"));

    let linhas = amb.registro().await;
    assert_eq!(linhas.len(), 1);
    assert!(linhas
        .iter()
        .all(|l| l.agente.as_deref() == Some("Claude Code")));
}

#[tokio::test]
async fn depois_de_travar_redator_dos_servicos_e_limpo() {
    let mut amb = Ambiente::novo().await;
    let redator: Redator = Arc::new(|t: &str| t.replace("segredo-de-teste", "***"));
    let nativo = ModuloNativoFalso::configurado(
        MODULO,
        "ok",
        false,
        vec![tool_nativa("search")],
        Some(redator),
    );
    amb.preparar(&nativo);

    let servicos = amb.servico.servicos().unwrap();
    assert_eq!(
        redigir("antes segredo-de-teste depois", servicos.redator().as_ref()),
        "antes *** depois"
    );

    amb.servico.travar().await.unwrap();

    assert!(servicos.redator().is_none());
    assert_eq!(
        redigir("antes segredo-de-teste depois", servicos.redator().as_ref()),
        "antes segredo-de-teste depois"
    );
}

#[tokio::test]
async fn encerrar_sessao_avisa_todos_os_nativos_com_o_id_exibido() {
    let amb = Ambiente::novo().await;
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
