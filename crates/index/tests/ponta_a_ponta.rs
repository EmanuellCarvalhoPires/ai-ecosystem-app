//! Ponta a ponta do Vault Search pelo app: serviço destravado com a fábrica do módulo, chamadas
//! MCP por HTTP, rota "servico" com o Obsidian fechado e rota "plugin" sem o Obsidian.
//! Tudo em pastas temporárias, com tokens inventados; nunca toca o cofre real.

use std::collections::BTreeMap;
use std::path::Path;
use std::sync::Arc;
use std::time::{Duration, Instant};

use ai_ecosystem_core::nativos::FabricaModulo;
use ai_ecosystem_core::rotas::Destino;
use ai_ecosystem_core::servico::Servico;
use ai_ecosystem_core::uso::{self, FiltroChamadas};
use ai_ecosystem_index::servico::{AlcaBusca, FabricaBusca, MODULO};
use serde_json::{json, Value};

const SENHA: &str = "senha-de-teste-1";

/// Token do plugin inventado; nada escuta na porta dele.
fn token_plugin() -> String {
    format!("aie2_{}", "1".repeat(64))
}

/// Pede uma porta livre ao sistema e a solta em seguida.
fn porta_livre() -> u16 {
    let ouvinte = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    ouvinte.local_addr().unwrap().port()
}

fn escrever(raiz: &Path, rel: &str, conteudo: &str) {
    let destino = raiz.join(rel);
    std::fs::create_dir_all(destino.parent().unwrap()).unwrap();
    std::fs::write(destino, conteudo).unwrap();
}

/// Cofre temporário com .obsidian, algumas notas e a porta do plugin (fechada) no data.json.
fn criar_cofre(porta_plugin: u16) -> tempfile::TempDir {
    let cofre = tempfile::Builder::new().prefix("cofre-").tempdir().unwrap();
    escrever(
        cofre.path(),
        ".obsidian/plugins/ai-ecosystem/data.json",
        &json!({ "lastPort": porta_plugin }).to_string(),
    );
    escrever(
        cofre.path(),
        "Raiz.md",
        "# Raiz\n\nNota raiz com a palavra zumbalafuta.\n",
    );
    escrever(
        cofre.path(),
        "Projetos/Sub/Filha.md",
        "---\nup: \"[[Raiz]]\"\n---\n# Filha\n\nConteudo da filha com o passo unico.\n",
    );
    escrever(
        cofre.path(),
        "Projetos/Outra.md",
        "# Outra\n\nOutra nota.\n",
    );
    cofre
}

/// App destravado com a fábrica do Vault Search e um agente com token.
struct Ambiente {
    servico: Servico,
    token: String,
    porta: u16,
    http: reqwest::Client,
    cofre: tempfile::TempDir,
    _dados: tempfile::TempDir,
}

impl Ambiente {
    async fn novo() -> Ambiente {
        let dados = tempfile::tempdir().unwrap();
        let cofre = criar_cofre(porta_livre());
        let fabricas: Vec<Arc<dyn FabricaModulo>> = vec![Arc::new(FabricaBusca {
            alca: AlcaBusca::nova(),
        })];
        let mut servico = Servico::com_fabricas(dados.path().to_path_buf(), fabricas).unwrap();
        servico
            .configurar(cofre.path().to_path_buf(), u32::from(porta_livre()), SENHA)
            .await
            .unwrap();
        // Configurar já deixa o serviço destravado.
        assert!(servico.esta_destravado());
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
            cofre,
            _dados: dados,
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
            .expect("initialize devolve Mcp-Session-Id")
            .to_str()
            .unwrap()
            .to_string()
    }

    /// Faz um tools/call e devolve a resposta JSON-RPC inteira.
    async fn chamar(&self, sessao: &str, nome: &str, argumentos: Value) -> Value {
        let resposta = self
            .post(
                Some(sessao),
                json!({
                    "jsonrpc": "2.0",
                    "id": 2,
                    "method": "tools/call",
                    "params": {"name": nome, "arguments": argumentos}
                }),
            )
            .await;
        assert_eq!(resposta.status(), 200);
        resposta.json().await.unwrap()
    }

    /// Espera até 20 s o módulo terminar a primeira reconciliação.
    async fn esperar_pronto(&self) {
        let limite = Instant::now() + Duration::from_secs(20);
        loop {
            let estados = self.servico.estado_nativos();
            if estados
                .iter()
                .any(|e| e.modulo == MODULO && e.detalhe["pronto"] == json!(true))
            {
                return;
            }
            assert!(Instant::now() < limite, "o Vault Search não ficou pronto");
            tokio::time::sleep(Duration::from_millis(50)).await;
        }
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
async fn vault_search_responde_pelo_app_com_o_obsidian_fechado() {
    let mut amb = Ambiente::novo().await;
    let porteiro = amb.servico.porteiro().unwrap();
    porteiro.definir_rota(MODULO, Destino::Servico).unwrap();
    amb.esperar_pronto().await;

    // O módulo aparece aberto no estado dos módulos nativos.
    let estados = amb.servico.estado_nativos();
    assert_eq!(estados.len(), 1);
    assert_eq!(estados[0].modulo, MODULO);
    assert!(estados[0].aberto, "{:?}", estados[0]);
    assert_eq!(estados[0].erro, None);

    let sessao = amb.inicializar().await;

    // find acha a nota.
    let achado = amb.chamar(&sessao, "find", json!({"query": "Filha"})).await;
    assert!(!eh_erro(&achado), "{achado}");
    assert!(texto(&achado).contains("Projetos/Sub/Filha.md"), "{achado}");

    // search com "pasta" usando barras invertidas é aceito.
    let busca = amb
        .chamar(
            &sessao,
            "search",
            json!({"termos": ["passo"], "pasta": "Projetos\\Sub"}),
        )
        .await;
    assert!(!eh_erro(&busca), "{busca}");
    assert!(texto(&busca).contains("Filha.md"), "{busca}");
    assert!(!texto(&busca).contains("Outra.md"), "{busca}");

    // Uma nota criada depois aparece no find em até 2 s.
    escrever(
        amb.cofre.path(),
        "Novissima.md",
        "# Novissima\n\nrecem criada\n",
    );
    let limite = Instant::now() + Duration::from_secs(2);
    loop {
        let r = amb
            .chamar(&sessao, "find", json!({"query": "Novissima"}))
            .await;
        if texto(&r).contains("Novissima.md") {
            break;
        }
        assert!(Instant::now() < limite, "a nota não apareceu em 2 s: {r}");
        tokio::time::sleep(Duration::from_millis(50)).await;
    }

    // Com a rota em plugin e o Obsidian fechado, a tool avisa em vez de responder.
    porteiro.definir_rota(MODULO, Destino::Plugin).unwrap();
    let recusada = amb.chamar(&sessao, "find", json!({"query": "Filha"})).await;
    assert!(eh_erro(&recusada), "{recusada}");
    assert_eq!(
        texto(&recusada),
        "O módulo AI Vault Search ainda roda no Obsidian. Abra o Obsidian para usar esta tool."
    );
    drop(porteiro);

    // Trava para o registro gravar a fila e confere o destino de cada chamada.
    amb.servico.travar().await.unwrap();
    let linhas = uso::consultar(&amb.servico.caminho_banco(), &FiltroChamadas::default()).unwrap();
    let do_servico: Vec<_> = linhas.iter().filter(|l| l.destino == "servico").collect();
    assert!(do_servico.len() >= 3, "{linhas:?}");
    assert!(do_servico.iter().all(|l| l.erro.is_none()), "{linhas:?}");
    assert!(
        do_servico.iter().any(|l| l.tool == "find")
            && do_servico.iter().any(|l| l.tool == "search"),
        "{linhas:?}"
    );
    // A chamada com a rota em plugin não foi atendida pelo serviço.
    let indisponiveis: Vec<_> = linhas
        .iter()
        .filter(|l| l.destino == "indisponivel")
        .collect();
    assert_eq!(indisponiveis.len(), 1, "{linhas:?}");
    assert!(indisponiveis[0].erro.is_some(), "{linhas:?}");
}
