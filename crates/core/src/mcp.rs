//! Servidor MCP: protocolo JSON-RPC, sessões e segurança.
//!
//! Fala Streamable HTTP em POST /mcp, sempre com resposta JSON (nunca SSE), como o servidor do
//! plugin que os agentes já conhecem. O trabalho das tools fica com um [`Despachante`]; aqui só se
//! cuida do protocolo, das sessões e das conferências de Host, Origin e token.

use std::collections::{HashMap, VecDeque};
use std::future::Future;
use std::pin::Pin;
use std::sync::{Arc, Mutex, MutexGuard};

use axum::body::Bytes;
use axum::extract::{DefaultBodyLimit, State};
use axum::http::{header, HeaderMap, HeaderValue, StatusCode};
use axum::response::{IntoResponse, Response};
use axum::routing::post;
use axum::{Json, Router};
use serde_json::{json, Value};

use crate::clientes::{Autenticador, ClienteContexto};

/// Futuro devolvido pelos métodos do [`Despachante`].
pub type Futuro<'a, T> = Pin<Box<dyn Future<Output = T> + Send + 'a>>;

/// Versões do protocolo MCP aceitas no initialize.
pub const VERSOES_PROTOCOLO: [&str; 4] = ["2025-11-25", "2025-06-18", "2025-03-26", "2024-11-05"];
/// Versão usada quando o cliente pede uma desconhecida ou não passa pelo initialize.
pub const VERSAO_PADRAO: &str = "2025-06-18";
/// Cabeçalho com o id da sessão MCP.
pub const CABECALHO_SESSAO: &str = "mcp-session-id";
/// Cabeçalho com o id da sessão do próprio agente (Claude Code), quando ele manda.
pub const CABECALHO_SESSAO_EXTERNA: &str = "x-claude-code-session-id";
/// Máximo de sessões guardadas; acima disso a mais antiga sai.
pub const MAXIMO_SESSOES: usize = 1000;
/// Tamanho máximo do corpo de uma requisição (10 MB).
pub const LIMITE_CORPO: usize = 10 * 1024 * 1024;

const MENSAGEM_TOKEN_INVALIDO: &str =
    "Token ausente ou inválido. Aponte o agente para o app na tela Configurações do AI Ecosystem.";

/// Dados de quem fez a chamada, entregues ao despachante.
#[derive(Debug, Clone)]
pub struct ContextoChamada {
    pub sessao_id: String,
    pub sessao_externa: Option<String>,
    pub cliente: ClienteContexto,
    pub client_info: Value,
    pub versao_protocolo: String,
}

impl ContextoChamada {
    /// Id de sessão para exibir: o do agente, se ele mandou, senão o da sessão MCP.
    pub fn sessao_exibida(&self) -> &str {
        self.sessao_externa.as_deref().unwrap_or(&self.sessao_id)
    }
}

/// Erro JSON-RPC devolvido ao agente.
#[derive(Debug, Clone, PartialEq)]
pub struct ErroRpc {
    pub codigo: i64,
    pub mensagem: String,
}

/// Quem faz o trabalho das tools: instruções, listagem, chamada e fim de sessão.
pub trait Despachante: Send + Sync {
    /// Texto de instruções devolvido no initialize, se houver.
    fn instrucoes<'a>(&'a self, ctx: &'a ContextoChamada) -> Futuro<'a, Option<String>>;
    /// Objeto result do tools/list, por exemplo {"tools":[...]}.
    fn listar_tools<'a>(&'a self, ctx: &'a ContextoChamada) -> Futuro<'a, Result<Value, ErroRpc>>;
    /// Objeto result do tools/call.
    fn chamar_tool<'a>(
        &'a self,
        ctx: &'a ContextoChamada,
        params: Value,
    ) -> Futuro<'a, Result<Value, ErroRpc>>;
    /// Avisa que a sessão foi encerrada pelo agente.
    fn encerrar_sessao<'a>(&'a self, ctx: &'a ContextoChamada) -> Futuro<'a, ()>;
}

/// Dados guardados de uma sessão MCP.
#[derive(Debug, Clone)]
struct Sessao {
    cliente: ClienteContexto,
    client_info: Value,
    versao_protocolo: String,
    sessao_externa: Option<String>,
}

/// Sessões MCP em memória, limitadas a [`MAXIMO_SESSOES`] (sai a mais antiga).
#[derive(Default)]
pub struct Sessoes {
    mapa: Mutex<(HashMap<String, Sessao>, VecDeque<String>)>,
}

impl Sessoes {
    /// Cria o conjunto vazio.
    pub fn new() -> Self {
        Self::default()
    }

    fn travar(&self) -> MutexGuard<'_, (HashMap<String, Sessao>, VecDeque<String>)> {
        self.mapa.lock().unwrap_or_else(|e| e.into_inner())
    }

    /// Guarda uma sessão nova e devolve o id gerado (uuid v4).
    fn criar(&self, sessao: Sessao) -> String {
        let id = uuid::Uuid::new_v4().to_string();
        let mut guarda = self.travar();
        let (mapa, ordem) = &mut *guarda;
        mapa.insert(id.clone(), sessao);
        ordem.push_back(id.clone());
        while mapa.len() > MAXIMO_SESSOES {
            match ordem.pop_front() {
                Some(antiga) => {
                    mapa.remove(&antiga);
                }
                None => break,
            }
        }
        id
    }

    /// Cópia dos dados da sessão, se ela existir.
    fn obter(&self, id: &str) -> Option<Sessao> {
        self.travar().0.get(id).cloned()
    }

    /// Remove a sessão, se ela existir.
    pub fn remover(&self, id: &str) {
        let mut guarda = self.travar();
        let (mapa, ordem) = &mut *guarda;
        if mapa.remove(id).is_some() {
            ordem.retain(|outro| outro != id);
        }
    }

    /// Quantas sessões estão guardadas.
    pub fn quantidade(&self) -> usize {
        self.travar().0.len()
    }
}

/// Estado compartilhado das rotas MCP.
#[derive(Clone)]
struct EstadoMcp {
    porta: u16,
    autenticador: Arc<dyn Autenticador>,
    despachante: Arc<dyn Despachante>,
    sessoes: Arc<Sessoes>,
}

/// Rotas do MCP (POST, GET e DELETE em /mcp), com limite de corpo de 10 MB.
pub fn rotas_mcp(
    porta: u16,
    autenticador: Arc<dyn Autenticador>,
    despachante: Arc<dyn Despachante>,
) -> Router {
    let estado = EstadoMcp {
        porta,
        autenticador,
        despachante,
        sessoes: Arc::new(Sessoes::new()),
    };
    Router::new()
        .route(
            "/mcp",
            post(tratar_post).get(tratar_get).delete(tratar_delete),
        )
        .layer(DefaultBodyLimit::max(LIMITE_CORPO))
        .with_state(estado)
}

fn texto_cabecalho(cabecalhos: &HeaderMap, nome: &str) -> Option<String> {
    cabecalhos
        .get(nome)
        .and_then(|valor| valor.to_str().ok())
        .map(str::to_owned)
}

fn erro_json(status: StatusCode, codigo: i64, mensagem: &str) -> Response {
    (
        status,
        Json(json!({
            "jsonrpc": "2.0",
            "id": null,
            "error": { "code": codigo, "message": mensagem }
        })),
    )
        .into_response()
}

/// Motivo de uma requisição ser recusada antes de chegar ao protocolo.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Recusa {
    Host,
    Origem,
    Token,
}

impl IntoResponse for Recusa {
    fn into_response(self) -> Response {
        match self {
            Recusa::Host => {
                (StatusCode::MISDIRECTED_REQUEST, "Host não permitido.").into_response()
            }
            Recusa::Origem => (StatusCode::FORBIDDEN, "Origem não permitida.").into_response(),
            // 403, e não 401: o app não tem OAuth. Um 401 faz o Claude Code tentar o login OAuth
            // (descoberta e registro dinâmico em /register), que falha com 404 e deixa o
            // servidor marcado como "não foi possível fazer login".
            Recusa::Token => erro_json(StatusCode::FORBIDDEN, -32001, MENSAGEM_TOKEN_INVALIDO),
        }
    }
}

/// Confere Host, Origin e token; devolve o cliente autenticado ou o motivo da recusa.
fn conferir(estado: &EstadoMcp, cabecalhos: &HeaderMap) -> Result<ClienteContexto, Recusa> {
    let host = cabecalhos
        .get(header::HOST)
        .and_then(|valor| valor.to_str().ok())
        .unwrap_or_default();
    if host != format!("127.0.0.1:{}", estado.porta)
        && host != format!("localhost:{}", estado.porta)
    {
        return Err(Recusa::Host);
    }
    if cabecalhos.contains_key(header::ORIGIN) {
        return Err(Recusa::Origem);
    }
    let authorization = cabecalhos
        .get(header::AUTHORIZATION)
        .and_then(|valor| valor.to_str().ok());
    estado
        .autenticador
        .autenticar(authorization)
        .ok_or(Recusa::Token)
}

/// Contexto de um pedido que não é initialize: usa a sessão do cabeçalho, se ela existir e for do
/// mesmo cliente; senão cria uma sessão implícita.
fn contexto_do_pedido(
    estado: &EstadoMcp,
    cliente: &ClienteContexto,
    sessao_cabecalho: Option<&str>,
    sessao_externa: Option<String>,
) -> ContextoChamada {
    if let Some(id) = sessao_cabecalho {
        if let Some(sessao) = estado.sessoes.obter(id) {
            // Uma sessão aberta por outro cliente não é reaproveitada.
            if sessao.cliente.id == cliente.id {
                return ContextoChamada {
                    sessao_id: id.to_owned(),
                    sessao_externa: sessao_externa.or(sessao.sessao_externa),
                    cliente: sessao.cliente,
                    client_info: sessao.client_info,
                    versao_protocolo: sessao.versao_protocolo,
                };
            }
        }
    }
    let sessao = Sessao {
        cliente: cliente.clone(),
        client_info: json!({}),
        versao_protocolo: VERSAO_PADRAO.to_owned(),
        sessao_externa: sessao_externa.clone(),
    };
    let id = estado.sessoes.criar(sessao.clone());
    ContextoChamada {
        sessao_id: id,
        sessao_externa,
        cliente: sessao.cliente,
        client_info: sessao.client_info,
        versao_protocolo: sessao.versao_protocolo,
    }
}

/// Trata o initialize: cria a sessão e devolve o id novo e o result.
async fn inicializar(
    estado: &EstadoMcp,
    cliente: &ClienteContexto,
    params: Option<&Value>,
    sessao_externa: Option<String>,
) -> (String, Value) {
    let pedida = params
        .and_then(|p| p.get("protocolVersion"))
        .and_then(Value::as_str);
    let versao = match pedida {
        Some(v) if VERSOES_PROTOCOLO.contains(&v) => v.to_owned(),
        _ => VERSAO_PADRAO.to_owned(),
    };
    let client_info = params
        .and_then(|p| p.get("clientInfo"))
        .cloned()
        .unwrap_or_else(|| json!({}));
    let sessao = Sessao {
        cliente: cliente.clone(),
        client_info: client_info.clone(),
        versao_protocolo: versao.clone(),
        sessao_externa: sessao_externa.clone(),
    };
    let id = estado.sessoes.criar(sessao);
    let ctx = ContextoChamada {
        sessao_id: id.clone(),
        sessao_externa,
        cliente: cliente.clone(),
        client_info,
        versao_protocolo: versao.clone(),
    };
    let instrucoes = estado.despachante.instrucoes(&ctx).await;
    let mut resultado = json!({
        "protocolVersion": versao,
        "capabilities": { "tools": { "listChanged": false } },
        "serverInfo": { "name": "ai-ecosystem-2", "version": crate::VERSAO }
    });
    if let (Some(texto), Some(objeto)) = (instrucoes, resultado.as_object_mut()) {
        objeto.insert("instructions".to_owned(), Value::String(texto));
    }
    (id, resultado)
}

/// Trata um pedido que não é initialize.
async fn despachar(
    estado: &EstadoMcp,
    metodo: &str,
    params: Option<Value>,
    ctx: &ContextoChamada,
) -> Result<Value, ErroRpc> {
    match metodo {
        "ping" => Ok(json!({})),
        "tools/list" => estado.despachante.listar_tools(ctx).await,
        "tools/call" => {
            let params = params.unwrap_or_else(|| json!({}));
            estado.despachante.chamar_tool(ctx, params).await
        }
        "resources/list" => Ok(json!({ "resources": [] })),
        "resources/templates/list" => Ok(json!({ "resourceTemplates": [] })),
        "prompts/list" => Ok(json!({ "prompts": [] })),
        outro => Err(ErroRpc {
            codigo: -32601,
            mensagem: format!("Método não suportado: {outro}"),
        }),
    }
}

fn montar_resposta(id: Value, resultado: Result<Value, ErroRpc>) -> Value {
    match resultado {
        Ok(result) => json!({ "jsonrpc": "2.0", "id": id, "result": result }),
        Err(erro) => json!({
            "jsonrpc": "2.0",
            "id": id,
            "error": { "code": erro.codigo, "message": erro.mensagem }
        }),
    }
}

async fn tratar_post(
    State(estado): State<EstadoMcp>,
    cabecalhos: HeaderMap,
    corpo: Bytes,
) -> Response {
    let cliente = match conferir(&estado, &cabecalhos) {
        Ok(cliente) => cliente,
        Err(recusa) => return recusa.into_response(),
    };
    let valor: Value = match serde_json::from_slice(&corpo) {
        Ok(valor) => valor,
        Err(_) => return erro_json(StatusCode::BAD_REQUEST, -32700, "JSON inválido."),
    };
    let (mensagens, lote) = match valor {
        Value::Array(itens) => (itens, true),
        outro => (vec![outro], false),
    };
    let sessao_cabecalho = texto_cabecalho(&cabecalhos, CABECALHO_SESSAO);
    let sessao_externa = texto_cabecalho(&cabecalhos, CABECALHO_SESSAO_EXTERNA);

    let mut respostas = Vec::new();
    let mut sessao_nova: Option<String> = None;
    let mut contexto: Option<ContextoChamada> = None;
    for mensagem in mensagens {
        // Sem "method" é resposta do cliente; sem "id" é notificação. Nenhuma das duas é respondida.
        let Some(metodo) = mensagem.get("method") else {
            continue;
        };
        let Some(id) = mensagem.get("id").cloned() else {
            continue;
        };
        let metodo = metodo.as_str().unwrap_or_default();
        let params = mensagem.get("params");
        let resultado = if metodo == "initialize" {
            let (id_sessao, result) =
                inicializar(&estado, &cliente, params, sessao_externa.clone()).await;
            sessao_nova = Some(id_sessao);
            Ok(result)
        } else {
            let ctx = contexto.get_or_insert_with(|| {
                contexto_do_pedido(
                    &estado,
                    &cliente,
                    sessao_cabecalho.as_deref(),
                    sessao_externa.clone(),
                )
            });
            despachar(&estado, metodo, params.cloned(), ctx).await
        };
        respostas.push(montar_resposta(id, resultado));
    }

    if respostas.is_empty() {
        return StatusCode::ACCEPTED.into_response();
    }
    let corpo = if lote {
        Value::Array(respostas)
    } else {
        respostas.swap_remove(0)
    };
    let mut resposta = (StatusCode::OK, Json(corpo)).into_response();
    if let Some(id) = sessao_nova {
        if let Ok(valor) = HeaderValue::from_str(&id) {
            resposta.headers_mut().insert(CABECALHO_SESSAO, valor);
        }
    }
    resposta
}

/// O porteiro não abre stream SSE.
async fn tratar_get() -> Response {
    (
        StatusCode::METHOD_NOT_ALLOWED,
        [(header::ALLOW, "POST, DELETE")],
    )
        .into_response()
}

async fn tratar_delete(State(estado): State<EstadoMcp>, cabecalhos: HeaderMap) -> Response {
    let cliente = match conferir(&estado, &cabecalhos) {
        Ok(cliente) => cliente,
        Err(recusa) => return recusa.into_response(),
    };
    let Some(id) = texto_cabecalho(&cabecalhos, CABECALHO_SESSAO) else {
        return StatusCode::OK.into_response();
    };
    let Some(sessao) = estado.sessoes.obter(&id) else {
        return StatusCode::OK.into_response();
    };
    // Só o cliente que abriu a sessão pode encerrá-la.
    if sessao.cliente.id != cliente.id {
        return StatusCode::OK.into_response();
    }
    let ctx = ContextoChamada {
        sessao_id: id.clone(),
        sessao_externa: texto_cabecalho(&cabecalhos, CABECALHO_SESSAO_EXTERNA)
            .or(sessao.sessao_externa),
        cliente: sessao.cliente,
        client_info: sessao.client_info,
        versao_protocolo: sessao.versao_protocolo,
    };
    estado.sessoes.remover(&id);
    estado.despachante.encerrar_sessao(&ctx).await;
    StatusCode::OK.into_response()
}

#[cfg(test)]
mod testes {
    use super::*;

    fn sessao_qualquer() -> Sessao {
        Sessao {
            cliente: ClienteContexto {
                id: "c1".into(),
                nome: "Claude Code".into(),
                agente: "claude-code".into(),
            },
            client_info: json!({}),
            versao_protocolo: VERSAO_PADRAO.into(),
            sessao_externa: None,
        }
    }

    #[test]
    fn sessoes_acima_do_maximo_descartam_a_mais_antiga() {
        let sessoes = Sessoes::new();
        let primeira = sessoes.criar(sessao_qualquer());
        let segunda = sessoes.criar(sessao_qualquer());
        for _ in 0..MAXIMO_SESSOES - 1 {
            sessoes.criar(sessao_qualquer());
        }
        assert_eq!(sessoes.quantidade(), MAXIMO_SESSOES);
        assert!(sessoes.obter(&primeira).is_none());
        assert!(sessoes.obter(&segunda).is_some());
        sessoes.remover(&segunda);
        assert!(sessoes.obter(&segunda).is_none());
        assert_eq!(sessoes.quantidade(), MAXIMO_SESSOES - 1);
    }
}
