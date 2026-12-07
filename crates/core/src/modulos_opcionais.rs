//! Instalação e execução persistente dos módulos opcionais (ADRs 0028 e 0030).
//!
//! O pacote `.zip` é conferido (tamanho, SHA-256 e caminho) e extraído em
//! `<pasta de dados>/modulos/<id>`. O [`HostModulos`] mantém sessões persistentes por
//! módulo instalado (respeitando `inicio: "abertura" | "demanda"`, reinício automático em
//! queda e encerramento limpo) e liga as 9 capacidades do SDK via [`CapacidadesHost`].
//! Nenhum módulo lê `segredos.enc` nem recebe o valor real de um segredo: o placeholder
//! é resolvido no Core e a resposta volta redigida.

use std::collections::{BTreeMap, HashMap};
use std::fs::{self, File};
use std::io::{BufRead, BufReader, Read, Write};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::mpsc::{self, Receiver, RecvTimeoutError};
use std::sync::{Arc, Mutex, RwLock, Weak};
use std::thread;
use std::time::{Duration, Instant};

use ai_ecosystem_modulo_sdk::{validar_manifesto, Manifesto, PROTOCOLO};

pub use ai_ecosystem_modulo_sdk::{caminho_relativo_seguro, CatalogoRemoto};
use serde::Serialize;
use serde_json::{json, Value};
use sha2::{Digest, Sha256};

use crate::clientes::ClienteContexto;
use crate::compartilhado::ServicosCompartilhados;
use crate::configuracao_modulos;
use crate::erros::{ErroNucleo, Resultado};
use crate::mcp::{ContextoChamada, Despachante, VERSAO_PADRAO};
use crate::pastas::gravar_atomico;
use crate::porteiro::Porteiro;
use crate::protecao::redigir;

const PASTA_MODULOS: &str = "modulos";
const ARQUIVO_REGISTRO: &str = "modulos-instalados.json";
const ARQUIVO_MANIFESTO: &str = "modulo.json";
const MARCA_ORIGEM: &str = "ORIGEM.txt";
const ORIGEM_APP: &str = "ai-ecosystem-app";

/// Timeout padrão de uma chamada regular ao processo filho (30 s, ADR 0030 §2).
pub const TIMEOUT_CHAMADA_PADRAO: Duration = Duration::from_secs(30);
const TIMEOUT_INICIALIZACAO: Duration = Duration::from_secs(8);
const TIMEOUT_ENCERRAMENTO: Duration = Duration::from_secs(2);
const FATIA_ESPERA: Duration = Duration::from_millis(50);
const ESPERA_CANCELAMENTO: Duration = Duration::from_millis(250);

static PROXIMO_ID: AtomicU64 = AtomicU64::new(1);

/// Callback para notificações JSON-RPC assíncronas emitidas pelo módulo durante uma chamada.
pub type CallbackNotificacao = Arc<dyn Fn(&str, Value) + Send + Sync>;

/// Callback de capacidade simples (`params -> Result<Value, String>`).
pub type CallbackCapacidade =
    Arc<dyn Fn(Value) -> std::result::Result<Value, String> + Send + Sync>;

/// Callback de evento de UI emitido por um módulo (`(id_modulo, params) -> Result<Value, String>`).
pub type CallbackUiEvento =
    Arc<dyn Fn(&str, Value) -> std::result::Result<Value, String> + Send + Sync>;

/// Opções por chamada ao [`HostModulos`]: timeout configurável, cancelamento cooperativo e notificações.
#[derive(Clone)]
pub struct OpcoesChamada {
    /// Tempo máximo de espera pela resposta. `None` significa sem limite (operações longas/canceláveis).
    pub timeout: Option<Duration>,
    /// Sinal cooperativo de cancelamento; quando verdadeiro, envia notificação `modulo/cancelar`.
    pub cancelar: Option<Arc<AtomicBool>>,
    /// Ouvinte de notificações JSON-RPC assíncronas (`method` sem `id` ou com `id: null`).
    pub ao_notificar: Option<CallbackNotificacao>,
}

impl Default for OpcoesChamada {
    fn default() -> Self {
        Self {
            timeout: Some(TIMEOUT_CHAMADA_PADRAO),
            cancelar: None,
            ao_notificar: None,
        }
    }
}

impl OpcoesChamada {
    /// Opções para operações longas sem timeout fixo (ex.: `busca_perguntar`, `code_graph_update`).
    pub fn sem_timeout() -> Self {
        Self {
            timeout: None,
            cancelar: None,
            ao_notificar: None,
        }
    }
}

/// Módulo instalado, como a tela e o hook enxergam.
#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
pub struct ModuloInstalado {
    pub id: String,
    pub nome: String,
    pub versao: String,
    pub descricao: String,
    pub tem_tools_ia: bool,
    pub entrevista_pendente: bool,
    pub skill_id: Option<String>,
    pub palavras_destrave: Vec<String>,
    pub capacidades: Vec<String>,
}

/// Resultado de procurar uma tool entre os módulos instalados.
pub enum Despacho {
    /// Nenhuma tool instalada tem esse id.
    NaoEhModulo,
    /// Resposta já no formato do MCP (`content` / `isError`).
    Resposta(Value),
}

/// Porta (adapter seam) para as 9 capacidades declaradas no `modulo-sdk`.
///
/// As 3 operações de cofre já trazem implementação padrão que aplica
/// [`crate::protecao::eh_caminho_sensivel_no_cofre`] e gravação atômica; as demais são
/// ligadas em produção via [`CapacidadesCore`] e podem ser substituídas por adaptadores
/// falsos em memória nos testes unitários. A 9.ª capacidade (`hook.dica_pretool`) é
/// validada pelo manifesto em [`validar_manifesto`].
pub trait CapacidadesHost: Send + Sync {
    /// `cofre.leitura` — lê um arquivo relativo ao cofre.
    fn cofre_ler(&self, cofre: &Path, caminho: &str) -> std::result::Result<String, String> {
        ler_cofre(cofre, caminho)
    }

    /// `cofre.leitura` — lista entradas relativas ao cofre, ocultando caminhos sensíveis.
    fn cofre_listar(
        &self,
        cofre: &Path,
        caminho: &str,
    ) -> std::result::Result<Vec<String>, String> {
        listar_cofre(cofre, caminho)
    }

    /// `cofre.escrita` — grava arquivo relativo ao cofre de forma atômica.
    fn cofre_gravar_atomico(
        &self,
        cofre: &Path,
        caminho: &str,
        conteudo: &str,
    ) -> std::result::Result<(), String> {
        gravar_cofre(cofre, caminho, conteudo)
    }

    /// `busca.consultar` — consulta o índice de busca do Core.
    fn busca_executar(&self, _params: Value) -> std::result::Result<Value, String> {
        Err("A capacidade busca.consultar não está ligada nesta sessão.".into())
    }

    /// `logs.leitura` — consulta as sessões de IA indexadas pelo Core.
    fn logs_ler_sessoes(&self, _params: Value) -> std::result::Result<Value, String> {
        Err("A capacidade logs.leitura não está ligada nesta sessão.".into())
    }

    /// `logs.escrita_ia_local` — grava ou atualiza nota de log da IA local.
    fn logs_gravar_ia_local(&self, _params: Value) -> std::result::Result<Value, String> {
        Err("A capacidade logs.escrita_ia_local não está ligada nesta sessão.".into())
    }

    /// `mcp.chamar_tool` — executa tool pelo Porteiro/Executor real com resposta redigida.
    fn mcp_chamar_tool(&self, _modulo: &str, _params: Value) -> std::result::Result<Value, String> {
        Err("A capacidade mcp.chamar_tool não está ligada nesta sessão.".into())
    }

    /// `janelas.flutuante` — abre ou ajusta janela flutuante gerenciada pelo Core.
    fn janela_flutuante_abrir(&self, _params: Value) -> std::result::Result<Value, String> {
        Err("A capacidade janelas.flutuante não está ligada nesta sessão.".into())
    }

    /// `ui.slot` — emite evento de interface para a casca do app.
    fn ui_evento(&self, _modulo: &str, _params: Value) -> std::result::Result<Value, String> {
        Err("A capacidade ui.slot não está ligada nesta sessão.".into())
    }
}

/// Adaptador padrão de produção das capacidades do Core.
#[derive(Default)]
pub struct CapacidadesCore {
    servicos: RwLock<Option<Arc<ServicosCompartilhados>>>,
    porteiro: RwLock<Option<Weak<Porteiro>>>,
    runtime: RwLock<Option<tokio::runtime::Handle>>,
    busca: RwLock<Option<CallbackCapacidade>>,
    logs_leitura: RwLock<Option<CallbackCapacidade>>,
    logs_ia_local: RwLock<Option<CallbackCapacidade>>,
    janela_flutuante: RwLock<Option<CallbackCapacidade>>,
    ui_evento: RwLock<Option<CallbackUiEvento>>,
}

impl CapacidadesCore {
    /// Cria o adaptador de capacidades com os callbacks ainda vazios até a abertura da sessão.
    pub fn nova() -> Arc<Self> {
        Arc::new(Self::default())
    }

    /// Liga os serviços compartilhados, o porteiro e o runtime Tokio da sessão aberta.
    pub fn definir_sessao(
        &self,
        servicos: Arc<ServicosCompartilhados>,
        porteiro: Weak<Porteiro>,
        runtime: Option<tokio::runtime::Handle>,
    ) {
        *self.servicos.write().unwrap_or_else(|e| e.into_inner()) = Some(servicos);
        *self.porteiro.write().unwrap_or_else(|e| e.into_inner()) = Some(porteiro);
        *self.runtime.write().unwrap_or_else(|e| e.into_inner()) = runtime;
    }

    /// Limpa referências da sessão ao travar ou encerrar o serviço.
    pub fn limpar_sessao(&self) {
        *self.servicos.write().unwrap_or_else(|e| e.into_inner()) = None;
        *self.porteiro.write().unwrap_or_else(|e| e.into_inner()) = None;
        *self.runtime.write().unwrap_or_else(|e| e.into_inner()) = None;
    }

    pub fn definir_busca(&self, cb: Option<CallbackCapacidade>) {
        *self.busca.write().unwrap_or_else(|e| e.into_inner()) = cb;
    }

    pub fn definir_logs_leitura(&self, cb: Option<CallbackCapacidade>) {
        *self.logs_leitura.write().unwrap_or_else(|e| e.into_inner()) = cb;
    }

    pub fn definir_logs_ia_local(&self, cb: Option<CallbackCapacidade>) {
        *self
            .logs_ia_local
            .write()
            .unwrap_or_else(|e| e.into_inner()) = cb;
    }

    pub fn definir_janela_flutuante(&self, cb: Option<CallbackCapacidade>) {
        *self
            .janela_flutuante
            .write()
            .unwrap_or_else(|e| e.into_inner()) = cb;
    }

    pub fn definir_ui_evento(&self, cb: Option<CallbackUiEvento>) {
        *self.ui_evento.write().unwrap_or_else(|e| e.into_inner()) = cb;
    }

    fn executar_futuro<T: Send + 'static>(
        &self,
        fut: impl std::future::Future<Output = T> + Send + 'static,
    ) -> T {
        let handle = self
            .runtime
            .read()
            .unwrap_or_else(|e| e.into_inner())
            .clone()
            .or_else(|| tokio::runtime::Handle::try_current().ok());
        match handle {
            Some(h) if tokio::runtime::Handle::try_current().is_ok() => {
                // Evita pânico de `block_on` em runtime `current_thread` executando em thread auxiliar.
                thread::spawn(move || h.block_on(fut))
                    .join()
                    .unwrap_or_else(|_| panic!("falha ao aguardar operação assíncrona do Core"))
            }
            Some(h) => h.block_on(fut),
            None => tokio::runtime::Builder::new_current_thread()
                .enable_all()
                .build()
                .expect("criar runtime temporário para capacidade do Core")
                .block_on(fut),
        }
    }
}

impl CapacidadesHost for CapacidadesCore {
    fn busca_executar(&self, params: Value) -> std::result::Result<Value, String> {
        if let Some(cb) = self.busca.read().unwrap_or_else(|e| e.into_inner()).clone() {
            return cb(params);
        }
        let porteiro = self
            .porteiro
            .read()
            .unwrap_or_else(|e| e.into_inner())
            .as_ref()
            .and_then(Weak::upgrade)
            .ok_or_else(|| "A busca do Core ainda não está disponível.".to_string())?;
        let tool = params
            .get("tool")
            .and_then(Value::as_str)
            .unwrap_or("search")
            .to_string();
        let argumentos = params
            .get("argumentos")
            .or_else(|| params.get("arguments"))
            .or_else(|| params.get("args"))
            .cloned()
            .unwrap_or(params);
        let ctx = contexto_chamada_modulo("core-busca");
        let resposta = self
            .executar_futuro(async move {
                porteiro
                    .chamar_tool(&ctx, json!({ "name": tool, "arguments": argumentos }))
                    .await
            })
            .map_err(|e| e.mensagem)?;
        Ok(resposta)
    }

    fn logs_ler_sessoes(&self, params: Value) -> std::result::Result<Value, String> {
        let cb = self
            .logs_leitura
            .read()
            .unwrap_or_else(|e| e.into_inner())
            .clone()
            .ok_or_else(|| {
                "A leitura de sessões ainda não está ligada nesta sessão.".to_string()
            })?;
        cb(params)
    }

    fn logs_gravar_ia_local(&self, params: Value) -> std::result::Result<Value, String> {
        let cb = self
            .logs_ia_local
            .read()
            .unwrap_or_else(|e| e.into_inner())
            .clone()
            .ok_or_else(|| {
                "A gravação de logs da IA local ainda não está ligada nesta sessão.".to_string()
            })?;
        cb(params)
    }

    fn mcp_chamar_tool(&self, modulo: &str, params: Value) -> std::result::Result<Value, String> {
        let servicos = self
            .servicos
            .read()
            .unwrap_or_else(|e| e.into_inner())
            .clone();
        let redator = servicos.as_ref().and_then(|s| s.redator());

        let tool_id = params
            .get("tool")
            .or_else(|| params.get("nome"))
            .or_else(|| params.get("name"))
            .or_else(|| params.get("id"))
            .and_then(Value::as_str)
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(str::to_string);

        let Some(tool_id) = tool_id else {
            // Pedidos legados de mascaramento de placeholders sem id de tool continuam redigidos.
            let cofre = servicos.as_ref().and_then(|s| s.cofre());
            let mut conhecidos = BTreeMap::new();
            if let Some(cofre) = cofre {
                for meta in cofre.listar_metadados() {
                    conhecidos.insert(meta.nome, String::new());
                }
            }
            return Ok(resolver_mcp(&params, &conhecidos));
        };

        let argumentos = params
            .get("argumentos")
            .or_else(|| params.get("arguments"))
            .or_else(|| params.get("args"))
            .cloned()
            .unwrap_or_else(|| json!({}));

        let porteiro = self
            .porteiro
            .read()
            .unwrap_or_else(|e| e.into_inner())
            .as_ref()
            .and_then(Weak::upgrade);

        let resultado = if let Some(porteiro) = porteiro {
            let ctx = contexto_chamada_modulo(modulo);
            let modulo_origem = modulo.to_string();
            let tool = tool_id.clone();
            self.executar_futuro(async move {
                porteiro
                    .chamar_de_modulo(
                        &ctx,
                        json!({ "name": tool, "arguments": argumentos }),
                        Some(&modulo_origem),
                    )
                    .await
            })
            .map_err(|e| redigir(&e.mensagem, redator.as_ref()))?
        } else if let Some(executor) = servicos.as_ref().and_then(|s| s.executor()) {
            let modulo_origem = modulo.to_string();
            let tool = tool_id.clone();
            self.executar_futuro(async move {
                executor.executar(&tool, argumentos, &modulo_origem).await
            })
        } else {
            return Err("O Porteiro e o executor de tools não estão abertos nesta sessão.".into());
        };

        Ok(redigir_valor(resultado, redator.as_ref()))
    }

    fn janela_flutuante_abrir(&self, params: Value) -> std::result::Result<Value, String> {
        let cb = self
            .janela_flutuante
            .read()
            .unwrap_or_else(|e| e.into_inner())
            .clone()
            .ok_or_else(|| {
                "O gerenciador de janelas flutuantes não está disponível nesta sessão.".to_string()
            })?;
        cb(params)
    }

    fn ui_evento(&self, modulo: &str, params: Value) -> std::result::Result<Value, String> {
        let cb = self
            .ui_evento
            .read()
            .unwrap_or_else(|e| e.into_inner())
            .clone()
            .ok_or_else(|| "O barramento de eventos de UI não está ligado.".to_string())?;
        cb(modulo, params)
    }
}

fn contexto_chamada_modulo(modulo: &str) -> ContextoChamada {
    ContextoChamada {
        sessao_id: format!("modulo:{modulo}"),
        sessao_externa: None,
        cliente: ClienteContexto {
            id: format!("modulo:{modulo}"),
            nome: format!("Módulo {modulo}"),
            agente: format!("modulo-{modulo}"),
        },
        client_info: json!({ "name": modulo, "version": "1" }),
        versao_protocolo: VERSAO_PADRAO.to_string(),
    }
}

fn redigir_valor(valor: Value, redator: Option<&crate::protecao::Redator>) -> Value {
    match valor {
        Value::String(s) => Value::String(redigir(&s, redator)),
        Value::Array(itens) => Value::Array(
            itens
                .into_iter()
                .map(|i| redigir_valor(i, redator))
                .collect(),
        ),
        Value::Object(mapa) => Value::Object(
            mapa.into_iter()
                .map(|(k, v)| (k, redigir_valor(v, redator)))
                .collect(),
        ),
        outro => outro,
    }
}

/// Adaptador simples usado pelos helpers compatíveis (`executar_tool` / `executar_ui_comando`).
struct CapacidadesPadrao {
    segredos: BTreeMap<String, String>,
}

impl CapacidadesHost for CapacidadesPadrao {
    fn mcp_chamar_tool(&self, _modulo: &str, params: Value) -> std::result::Result<Value, String> {
        Ok(resolver_mcp(&params, &self.segredos))
    }
}

/// Host persistente de módulos opcionais: gerencia um processo filho por módulo instalado.
pub struct HostModulos {
    pasta_dados: PathBuf,
    cofre: RwLock<Option<PathBuf>>,
    capacidades: Arc<dyn CapacidadesHost>,
    sessoes: Mutex<HashMap<String, Arc<Mutex<Option<Sessao>>>>>,
}

impl HostModulos {
    /// Cria um host com adaptador de capacidades explícito (produção ou falso em testes).
    pub fn novo(
        pasta_dados: PathBuf,
        cofre: Option<PathBuf>,
        capacidades: Arc<dyn CapacidadesHost>,
    ) -> Self {
        Self {
            pasta_dados,
            cofre: RwLock::new(cofre),
            capacidades,
            sessoes: Mutex::new(HashMap::new()),
        }
    }

    /// Cria um host ligado ao [`CapacidadesCore`] compartilhado pela sessão.
    pub fn com_capacidades_core(pasta_dados: PathBuf, capacidades: Arc<CapacidadesCore>) -> Self {
        Self::novo(pasta_dados, None, capacidades)
    }

    pub fn pasta_dados(&self) -> &Path {
        &self.pasta_dados
    }

    pub fn capacidades(&self) -> &Arc<dyn CapacidadesHost> {
        &self.capacidades
    }

    pub fn definir_cofre(&self, cofre: Option<PathBuf>) {
        *self.cofre.write().unwrap_or_else(|e| e.into_inner()) = cofre;
    }

    fn cofre_atual(&self) -> Option<PathBuf> {
        self.cofre.read().unwrap_or_else(|e| e.into_inner()).clone()
    }

    fn exigir_cofre(&self) -> Resultado<PathBuf> {
        self.cofre_atual()
            .ok_or_else(|| ErroNucleo::Modulo("O cofre ainda não está configurado.".to_string()))
    }

    fn slot(&self, id_modulo: &str) -> Arc<Mutex<Option<Sessao>>> {
        let mut mapa = self.sessoes.lock().unwrap_or_else(|e| e.into_inner());
        mapa.entry(id_modulo.to_string())
            .or_insert_with(|| Arc::new(Mutex::new(None)))
            .clone()
    }

    /// Sobe antecipadamente todos os módulos instalados que declaram `inicio: "abertura"`.
    pub fn iniciar_modulos_abertura(&self) {
        let Some(cofre) = self.cofre_atual() else {
            return;
        };
        let Ok(lista) = manifestos(&self.pasta_dados) else {
            return;
        };
        for manifesto in lista {
            if manifesto.inicio != "abertura" {
                continue;
            }
            let slot = self.slot(&manifesto.id);
            let mut guarda = slot.lock().unwrap_or_else(|e| e.into_inner());
            if let Err(erro) = self.garantir_sessao(&mut guarda, &manifesto, &cofre) {
                eprintln!(
                    "ai-ecosystem-app: falha ao iniciar módulo \"{}\" na abertura: {erro}",
                    manifesto.id
                );
            }
        }
    }

    /// Lista os módulos instalados.
    pub fn listar(&self) -> Resultado<Vec<ModuloInstalado>> {
        listar(&self.pasta_dados, self.cofre_atual().as_deref())
    }

    /// Tools declaradas como `expor: true` nos manifestos instalados.
    pub fn tools_expostas(&self) -> Vec<Value> {
        tools_expostas(&self.pasta_dados)
    }

    /// Id do módulo instalado dono da `tool`, se houver.
    pub fn modulo_da_tool(&self, tool: &str) -> Option<String> {
        achar_tool(&self.pasta_dados, tool)
            .ok()
            .flatten()
            .map(|(m, _)| m.id)
    }

    /// Verifica se o módulo instalado declarou a capacidade (inclui `hook.dica_pretool`).
    pub fn tem_capacidade(&self, id_modulo: &str, capacidade: &str) -> bool {
        let Ok(manifesto) = carregar_manifesto(&self.pasta_dados, id_modulo) else {
            return false;
        };
        manifesto.capacidades.iter().any(|c| c == capacidade)
    }

    /// Lê os ativos de UI (`ui.entry` e `ui.css`) do módulo instalado.
    pub fn ler_ativos_ui(&self, id_modulo: &str) -> Resultado<AtivosUiModulo> {
        ler_ativos_ui(&self.pasta_dados, id_modulo)
    }

    /// Verdadeiro quando o módulo tem uma sessão viva em execução no momento.
    pub fn sessao_ativa(&self, id_modulo: &str) -> bool {
        let slot = self.slot(id_modulo);
        let mut guarda = slot.lock().unwrap_or_else(|e| e.into_inner());
        if let Some(s) = guarda.as_mut() {
            if s.esta_viva() {
                return true;
            }
            *guarda = None;
        }
        false
    }

    /// PID do processo filho ativo do módulo, quando houver.
    pub fn pid_sessao(&self, id_modulo: &str) -> Option<u32> {
        let slot = self.slot(id_modulo);
        let mut guarda = slot.lock().unwrap_or_else(|e| e.into_inner());
        if let Some(s) = guarda.as_mut() {
            if s.esta_viva() {
                return Some(s.filho.id());
            }
            *guarda = None;
        }
        None
    }

    /// Instala ou atualiza um pacote `.zip`, encerrando antes a sessão em execução para o mesmo id.
    pub fn instalar_zip(
        &self,
        zip_caminho: &Path,
        sha256: Option<&str>,
        tamanho: Option<u64>,
    ) -> Resultado<ModuloInstalado> {
        let manifesto = inspecionar_manifesto_zip(zip_caminho, sha256, tamanho)?;
        self.encerrar_modulo(&manifesto.id);
        instalar_zip(
            &self.pasta_dados,
            self.cofre_atual().as_deref(),
            zip_caminho,
            sha256,
            tamanho,
        )
    }

    /// Encerra a sessão ativa do módulo (se houver) e remove a instalação do disco.
    pub fn desinstalar(&self, id: &str) -> Resultado<()> {
        if !id_de_pasta(id) {
            return Err(ErroNucleo::Modulo("O id do módulo não é válido.".into()));
        }
        self.encerrar_modulo(id);
        desinstalar(&self.pasta_dados, self.cofre_atual().as_deref(), id)
    }

    /// Encerra de forma limpa a sessão persistente de um módulo (envia `modulo/encerrar` e aguarda/encerra).
    pub fn encerrar_modulo(&self, id_modulo: &str) {
        let slot = {
            let mapa = self.sessoes.lock().unwrap_or_else(|e| e.into_inner());
            mapa.get(id_modulo).cloned()
        };
        let Some(slot) = slot else {
            return;
        };
        let mut guarda = slot.lock().unwrap_or_else(|e| e.into_inner());
        if let Some(mut sessao) = guarda.take() {
            sessao.encerrar_limpo(self.capacidades.as_ref());
        }
    }

    /// Encerra todas as sessões persistentes abertas (chamado ao travar ou sair do app).
    pub fn encerrar_todos(&self) {
        let slots: Vec<Arc<Mutex<Option<Sessao>>>> = {
            let mapa = self.sessoes.lock().unwrap_or_else(|e| e.into_inner());
            mapa.values().cloned().collect()
        };
        for slot in slots {
            let mut guarda = slot.lock().unwrap_or_else(|e| e.into_inner());
            if let Some(mut sessao) = guarda.take() {
                sessao.encerrar_limpo(self.capacidades.as_ref());
            }
        }
    }

    /// Executa uma tool MCP pertencente a algum módulo opcional instalado, reutilizando a sessão.
    pub fn executar_tool(
        &self,
        tool: &str,
        argumentos: Value,
        opcoes: &OpcoesChamada,
    ) -> Resultado<Despacho> {
        let Some((manifesto, _tool)) = achar_tool(&self.pasta_dados, tool)? else {
            return Ok(Despacho::NaoEhModulo);
        };
        let cofre = self.exigir_cofre()?;
        if manifesto.tem_tools_ia
            && !configuracao_modulos::caminho_configurado(&cofre, &manifesto.id).is_file()
        {
            let skill = manifesto
                .entrevista
                .as_ref()
                .map(|e| e.skill_id.as_str())
                .unwrap_or("configurar-modulo");
            return Ok(Despacho::Resposta(resposta_erro(
                &configuracao_modulos::erro_tool_nao_configurada(&manifesto.nome, skill),
            )));
        }
        let resultado = self.chamar_persistente(
            &manifesto,
            &cofre,
            "tool/executar",
            json!({ "nome": tool, "argumentos": argumentos }),
            opcoes,
        )?;
        Ok(Despacho::Resposta(resultado))
    }

    /// Roteia um comando de interface (`ui/comando`) para a sessão persistente do módulo instalado.
    pub fn executar_ui_comando(
        &self,
        id_modulo: &str,
        comando: &str,
        argumentos: Value,
        opcoes: &OpcoesChamada,
    ) -> Resultado<Value> {
        let manifesto = carregar_manifesto(&self.pasta_dados, id_modulo)?;
        let cofre = self.exigir_cofre()?;
        let resultado = self.chamar_persistente(
            &manifesto,
            &cofre,
            "ui/comando",
            json!({ "comando": comando, "argumentos": argumentos }),
            opcoes,
        )?;
        extrair_erro_ui(resultado)
    }

    fn garantir_sessao<'a>(
        &self,
        guarda: &'a mut Option<Sessao>,
        manifesto: &Manifesto,
        cofre: &Path,
    ) -> Resultado<&'a mut Sessao> {
        let precisa_subir = match guarda.as_mut() {
            Some(s) => !s.compativel_e_viva(manifesto, cofre),
            None => true,
        };
        if precisa_subir {
            if let Some(mut antiga) = guarda.take() {
                antiga.encerrar_limpo(self.capacidades.as_ref());
            }
            let exe = pasta_modulos(&self.pasta_dados)
                .join(&manifesto.id)
                .join(&manifesto.executavel);
            let nova = Sessao::subir(
                &exe,
                manifesto,
                &self.pasta_dados,
                cofre,
                self.capacidades.as_ref(),
            )?;
            *guarda = Some(nova);
        }
        Ok(guarda.as_mut().expect("sessão recém-criada"))
    }

    fn chamar_persistente(
        &self,
        manifesto: &Manifesto,
        cofre: &Path,
        metodo: &str,
        params: Value,
        opcoes: &OpcoesChamada,
    ) -> Resultado<Value> {
        let slot = self.slot(&manifesto.id);
        let mut guarda = slot.lock().unwrap_or_else(|e| e.into_inner());

        for tentativa in 0..2 {
            let sessao = self.garantir_sessao(&mut guarda, manifesto, cofre)?;
            match sessao.chamar(
                metodo,
                params.clone(),
                manifesto,
                cofre,
                self.capacidades.as_ref(),
                opcoes,
            ) {
                Ok(valor) => return Ok(valor),
                Err(FalhaSessao::PipeAoEnviar(erro)) if tentativa == 0 => {
                    let _ = erro;
                    *guarda = None;
                    continue;
                }
                Err(FalhaSessao::PipeAoEnviar(erro) | FalhaSessao::Desconectada(erro)) => {
                    *guarda = None;
                    return Err(erro);
                }
                Err(FalhaSessao::Timeout(erro)) => {
                    // Após timeout ou cancelamento sem resposta, mantemos ou reciclamos conforme estado do processo.
                    if guarda.as_mut().is_some_and(|s| !s.esta_viva()) {
                        *guarda = None;
                    }
                    return Err(erro);
                }
                Err(FalhaSessao::Protocolo(erro)) => return Err(erro),
            }
        }
        unreachable!()
    }
}

impl Drop for HostModulos {
    fn drop(&mut self) {
        self.encerrar_todos();
    }
}

fn extrair_erro_ui(resultado: Value) -> Resultado<Value> {
    if resultado.get("isError").and_then(Value::as_bool) == Some(true) {
        let mensagem = resultado
            .get("content")
            .and_then(Value::as_array)
            .and_then(|itens| itens.first())
            .and_then(|item| item.get("text"))
            .and_then(Value::as_str)
            .unwrap_or("O módulo devolveu um erro ao executar o comando.");
        return Err(ErroNucleo::Modulo(mensagem.to_string()));
    }
    Ok(resultado)
}

/// Tool no formato do `tools/list`.
pub fn tools_expostas(pasta_dados: &Path) -> Vec<Value> {
    let Ok(modulos) = manifestos(pasta_dados) else {
        return Vec::new();
    };
    modulos
        .into_iter()
        .flat_map(|manifesto| {
            manifesto
                .tools
                .into_iter()
                .filter(|tool| tool.expor)
                .map(move |tool| {
                    json!({
                        "name": tool.id,
                        "description": if tool.resumo.is_empty() {
                            format!("Tool do módulo {}.", manifesto.nome)
                        } else {
                            tool.resumo
                        },
                        "inputSchema": tool.schema.unwrap_or_else(|| json!({"type": "object"})),
                    })
                })
        })
        .collect()
}

/// Lista o que está instalado. `cofre` define se a entrevista ainda está pendente.
pub fn listar(pasta_dados: &Path, cofre: Option<&Path>) -> Resultado<Vec<ModuloInstalado>> {
    Ok(manifestos(pasta_dados)?
        .into_iter()
        .map(|manifesto| instalado_de(&manifesto, cofre))
        .collect())
}

fn inspecionar_manifesto_zip(
    zip_caminho: &Path,
    sha256: Option<&str>,
    tamanho: Option<u64>,
) -> Resultado<Manifesto> {
    let (manifesto, _, _) = ler_zip_validado(zip_caminho, sha256, tamanho)?;
    Ok(manifesto)
}

type PacoteExtraido = (Manifesto, Vec<u8>, Vec<(String, Vec<u8>)>);

fn ler_zip_validado(
    zip_caminho: &Path,
    sha256: Option<&str>,
    tamanho: Option<u64>,
) -> Resultado<PacoteExtraido> {
    let meta = fs::metadata(zip_caminho).map_err(ErroNucleo::arquivo(zip_caminho))?;
    if let Some(esperado) = tamanho {
        if meta.len() != esperado {
            return Err(ErroNucleo::Modulo(format!(
                "O pacote tem {} bytes; o catálogo anunciou {esperado}.",
                meta.len()
            )));
        }
    }
    let hash = sha256_arquivo(zip_caminho)?;
    if let Some(esperado) = sha256 {
        if !hash.eq_ignore_ascii_case(esperado.trim()) {
            return Err(ErroNucleo::Modulo(
                "O SHA-256 do pacote não confere. Nada foi instalado.".into(),
            ));
        }
    }
    let arquivo = File::open(zip_caminho).map_err(ErroNucleo::arquivo(zip_caminho))?;
    let mut archive = zip::ZipArchive::new(arquivo)
        .map_err(|erro| ErroNucleo::Modulo(format!("Não consegui abrir o pacote: {erro}")))?;
    let mut manifesto_bruto: Option<Vec<u8>> = None;
    let mut entradas: Vec<(String, Vec<u8>)> = Vec::new();
    for indice in 0..archive.len() {
        let mut entrada = archive
            .by_index(indice)
            .map_err(|erro| ErroNucleo::Modulo(format!("Entrada inválida no pacote: {erro}")))?;
        let nome = entrada.name().replace('\\', "/");
        if nome.ends_with('/') {
            continue;
        }
        if !caminho_relativo_seguro(&nome) {
            return Err(ErroNucleo::Modulo(format!(
                "O pacote tenta gravar fora da pasta do módulo ({nome})."
            )));
        }
        let mut bytes = Vec::new();
        entrada
            .read_to_end(&mut bytes)
            .map_err(|erro| ErroNucleo::Modulo(format!("Falha ao ler {nome}: {erro}")))?;
        if nome == ARQUIVO_MANIFESTO {
            manifesto_bruto = Some(bytes);
        } else {
            entradas.push((nome, bytes));
        }
    }
    let bruto = manifesto_bruto
        .ok_or_else(|| ErroNucleo::Modulo("O pacote não tem modulo.json na raiz.".into()))?;
    let manifesto: Manifesto = serde_json::from_slice(&bruto)
        .map_err(|erro| ErroNucleo::Modulo(format!("modulo.json inválido: {erro}")))?;
    validar_manifesto(&manifesto).map_err(|erro| ErroNucleo::Modulo(erro.to_string()))?;
    if !entradas
        .iter()
        .any(|(nome, _)| nome == &manifesto.executavel)
    {
        return Err(ErroNucleo::Modulo(
            "O executável declarado não está no pacote.".into(),
        ));
    }
    Ok((manifesto, bruto, entradas))
}

/// Instala um `.zip` local. `sha256` e `tamanho`, quando informados, têm de bater.
pub fn instalar_zip(
    pasta_dados: &Path,
    cofre: Option<&Path>,
    zip_caminho: &Path,
    sha256: Option<&str>,
    tamanho: Option<u64>,
) -> Resultado<ModuloInstalado> {
    let (manifesto, bruto, entradas) = ler_zip_validado(zip_caminho, sha256, tamanho)?;

    let destino = pasta_modulos(pasta_dados).join(&manifesto.id);
    if destino.exists() {
        remover_pasta_com_espera(&destino)?;
    }
    fs::create_dir_all(&destino).map_err(ErroNucleo::arquivo(&destino))?;
    let gravar = |nome: &str, bytes: &[u8]| -> Resultado<()> {
        let caminho = destino.join(nome);
        if let Some(pasta) = caminho.parent() {
            fs::create_dir_all(pasta).map_err(ErroNucleo::arquivo(pasta))?;
        }
        gravar_atomico(&caminho, bytes)
    };
    if let Err(erro) = (|| -> Resultado<()> {
        gravar(ARQUIVO_MANIFESTO, &bruto)?;
        for (nome, bytes) in &entradas {
            gravar(nome, bytes)?;
        }
        Ok(())
    })() {
        let _ = fs::remove_dir_all(&destino);
        return Err(erro);
    }
    registrar(pasta_dados, &manifesto)?;
    if let Some(cofre) = cofre {
        copiar_skill(cofre, &destino, &manifesto)?;
    }
    Ok(instalado_de(&manifesto, cofre))
}

/// Remove a pasta, o registro, a skill gerada pelo app e os marcadores da entrevista.
pub fn desinstalar(pasta_dados: &Path, cofre: Option<&Path>, id: &str) -> Resultado<()> {
    if !id_de_pasta(id) {
        return Err(ErroNucleo::Modulo("O id do módulo não é válido.".into()));
    }
    let destino = pasta_modulos(pasta_dados).join(id);
    if destino.is_dir() {
        remover_pasta_com_espera(&destino)?;
    }
    let mut registro = carregar_registro(pasta_dados)?;
    registro.modulos.retain(|item| item.id != id);
    salvar_registro(pasta_dados, &registro)?;
    if let Some(cofre) = cofre {
        let _ = fs::remove_file(configuracao_modulos::caminho_configurado(cofre, id));
        let _ = fs::remove_file(configuracao_modulos::caminho_andamento(cofre, id));
        let skill = cofre
            .join(".claude")
            .join("skills")
            .join(format!("configurar-modulo-{id}"));
        let origem = skill.join(MARCA_ORIGEM);
        if origem.is_file() && fs::read_to_string(&origem).unwrap_or_default().trim() == ORIGEM_APP
        {
            let _ = fs::remove_dir_all(&skill);
        }
    }
    Ok(())
}

/// Executa a tool se ela pertence a um módulo instalado (compatível com chamadas pontuais e testes).
/// `segredos` só existe dentro do Core: o valor real nunca volta no JSON do módulo.
pub fn executar_tool(
    pasta_dados: &Path,
    cofre: &Path,
    tool: &str,
    argumentos: Value,
    segredos: &BTreeMap<String, String>,
) -> Resultado<Despacho> {
    let capacidades = Arc::new(CapacidadesPadrao {
        segredos: segredos.clone(),
    });
    let host = HostModulos::novo(
        pasta_dados.to_path_buf(),
        Some(cofre.to_path_buf()),
        capacidades,
    );
    let resultado = host.executar_tool(tool, argumentos, &OpcoesChamada::default());
    host.encerrar_todos();
    resultado
}

/// Conteúdo dos ativos de UI (`ui.entry` e `ui.css`) de um módulo opcional instalado.
#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
pub struct AtivosUiModulo {
    pub id: String,
    pub versao: String,
    pub js: Option<String>,
    pub css: Option<String>,
    pub item_barra_lateral: Option<String>,
    pub slots: Vec<String>,
}

/// Lê os ativos de UI declarados em `modulo.json` (validando caminho relativo seguro dentro do pacote).
pub fn ler_ativos_ui(pasta_dados: &Path, id_modulo: &str) -> Resultado<AtivosUiModulo> {
    let manifesto = carregar_manifesto(pasta_dados, id_modulo)?;
    let pasta = pasta_modulos(pasta_dados).join(id_modulo);

    let ler_relativo = |rel: &Option<String>| -> Resultado<Option<String>> {
        let Some(rel) = rel else {
            return Ok(None);
        };
        if !caminho_relativo_seguro(rel) {
            return Err(ErroNucleo::Modulo(format!(
                "Caminho de UI inválido no manifesto: {rel}"
            )));
        }
        let completo = pasta.join(rel);
        if !completo.is_file() {
            return Ok(None);
        }
        let conteudo = fs::read_to_string(&completo).map_err(ErroNucleo::arquivo(&completo))?;
        Ok(Some(conteudo))
    };

    Ok(AtivosUiModulo {
        id: manifesto.id,
        versao: manifesto.versao,
        js: ler_relativo(&manifesto.ui.entry)?,
        css: ler_relativo(&manifesto.ui.css)?,
        item_barra_lateral: manifesto.ui.item_barra_lateral,
        slots: manifesto.ui.slots,
    })
}

/// Roteia um comando de interface (`ui/comando`) de forma pontual (compatibilidade).
pub fn executar_ui_comando(
    pasta_dados: &Path,
    cofre: &Path,
    id_modulo: &str,
    comando: &str,
    argumentos: Value,
    segredos: &BTreeMap<String, String>,
) -> Resultado<Value> {
    let capacidades = Arc::new(CapacidadesPadrao {
        segredos: segredos.clone(),
    });
    let host = HostModulos::novo(
        pasta_dados.to_path_buf(),
        Some(cofre.to_path_buf()),
        capacidades,
    );
    let resultado =
        host.executar_ui_comando(id_modulo, comando, argumentos, &OpcoesChamada::default());
    host.encerrar_todos();
    resultado
}

pub(crate) fn id_de_pasta(id: &str) -> bool {
    ai_ecosystem_modulo_sdk::id_valido(id)
}

fn pasta_modulos(pasta_dados: &Path) -> PathBuf {
    pasta_dados.join(PASTA_MODULOS)
}

fn carregar_manifesto(pasta_dados: &Path, id_modulo: &str) -> Resultado<Manifesto> {
    if !id_de_pasta(id_modulo) {
        return Err(ErroNucleo::Modulo("Id de módulo inválido.".into()));
    }
    let caminho_manifesto = pasta_modulos(pasta_dados)
        .join(id_modulo)
        .join(ARQUIVO_MANIFESTO);
    let texto = fs::read_to_string(&caminho_manifesto).map_err(|_| {
        ErroNucleo::Modulo(format!(
            "O módulo \"{id_modulo}\" não está instalado. Instale-o em Configurações > Catálogo de módulos."
        ))
    })?;
    let manifesto: Manifesto = serde_json::from_str(texto.trim_start_matches('\u{feff}'))
        .map_err(|e| ErroNucleo::Modulo(format!("Manifesto inválido: {e}")))?;
    validar_manifesto(&manifesto).map_err(|e| ErroNucleo::Modulo(e.to_string()))?;
    Ok(manifesto)
}

fn instalado_de(manifesto: &Manifesto, cofre: Option<&Path>) -> ModuloInstalado {
    let pendente = manifesto.tem_tools_ia
        && cofre.is_none_or(|cofre| {
            !configuracao_modulos::caminho_configurado(cofre, &manifesto.id).is_file()
        });
    ModuloInstalado {
        id: manifesto.id.clone(),
        nome: manifesto.nome.clone(),
        versao: manifesto.versao.clone(),
        descricao: manifesto.descricao.clone(),
        tem_tools_ia: manifesto.tem_tools_ia,
        entrevista_pendente: pendente,
        skill_id: manifesto.entrevista.as_ref().map(|e| e.skill_id.clone()),
        palavras_destrave: manifesto
            .entrevista
            .as_ref()
            .map(|e| e.palavras_destrave.clone())
            .unwrap_or_default(),
        capacidades: manifesto.capacidades.clone(),
    }
}

fn manifestos(pasta_dados: &Path) -> Resultado<Vec<Manifesto>> {
    let pasta = pasta_modulos(pasta_dados);
    if !pasta.is_dir() {
        return Ok(Vec::new());
    }
    let mut lista = Vec::new();
    for entrada in fs::read_dir(&pasta).map_err(ErroNucleo::arquivo(&pasta))? {
        let entrada = entrada.map_err(ErroNucleo::arquivo(&pasta))?;
        let manifesto = entrada.path().join(ARQUIVO_MANIFESTO);
        if !manifesto.is_file() {
            continue;
        }
        let bruto = fs::read(&manifesto).map_err(ErroNucleo::arquivo(&manifesto))?;
        let manifesto: Manifesto =
            serde_json::from_slice(bruto.trim_ascii_start()).map_err(|erro| {
                ErroNucleo::Modulo(format!(
                    "modulo.json inválido em {}: {erro}",
                    entrada.path().display()
                ))
            })?;
        validar_manifesto(&manifesto).map_err(|erro| ErroNucleo::Modulo(erro.to_string()))?;
        lista.push(manifesto);
    }
    lista.sort_by(|a, b| a.nome.cmp(&b.nome));
    Ok(lista)
}

fn achar_tool(pasta_dados: &Path, tool: &str) -> Resultado<Option<(Manifesto, String)>> {
    for manifesto in manifestos(pasta_dados)? {
        if manifesto.tools.iter().any(|item| item.id == tool) {
            return Ok(Some((manifesto, tool.to_string())));
        }
    }
    Ok(None)
}

#[derive(Debug, Clone, Serialize, serde::Deserialize, Default)]
struct Registro {
    #[serde(default)]
    modulos: Vec<RegistroItem>,
}

#[derive(Debug, Clone, Serialize, serde::Deserialize)]
struct RegistroItem {
    id: String,
    nome: String,
    versao: String,
    tem_tools_ia: bool,
}

fn carregar_registro(pasta_dados: &Path) -> Resultado<Registro> {
    let caminho = pasta_dados.join(ARQUIVO_REGISTRO);
    if !caminho.is_file() {
        return Ok(Registro::default());
    }
    let bruto = fs::read(&caminho).map_err(ErroNucleo::arquivo(&caminho))?;
    serde_json::from_slice(bruto.trim_ascii_start())
        .map_err(|erro| ErroNucleo::Modulo(erro.to_string()))
}

fn salvar_registro(pasta_dados: &Path, registro: &Registro) -> Resultado<()> {
    let caminho = pasta_dados.join(ARQUIVO_REGISTRO);
    let bytes =
        serde_json::to_vec_pretty(registro).map_err(|erro| ErroNucleo::Modulo(erro.to_string()))?;
    gravar_atomico(&caminho, &bytes)
}

fn remover_pasta_com_espera(destino: &Path) -> Resultado<()> {
    let mut ultima_falha = None;
    for tentativa in 0..8 {
        match fs::remove_dir_all(destino) {
            Ok(()) => return Ok(()),
            Err(erro) if tentativa < 7 => {
                ultima_falha = Some(erro);
                thread::sleep(Duration::from_millis(50));
            }
            Err(erro) => return Err(ErroNucleo::arquivo(destino)(erro)),
        }
    }
    Err(ErroNucleo::arquivo(destino)(ultima_falha.unwrap()))
}

fn registrar(pasta_dados: &Path, manifesto: &Manifesto) -> Resultado<()> {
    let mut registro = carregar_registro(pasta_dados)?;
    registro.modulos.retain(|item| item.id != manifesto.id);
    registro.modulos.push(RegistroItem {
        id: manifesto.id.clone(),
        nome: manifesto.nome.clone(),
        versao: manifesto.versao.clone(),
        tem_tools_ia: manifesto.tem_tools_ia,
    });
    salvar_registro(pasta_dados, &registro)
}

fn copiar_skill(cofre: &Path, pasta_modulo: &Path, manifesto: &Manifesto) -> Resultado<()> {
    let Some(entrevista) = &manifesto.entrevista else {
        return Ok(());
    };
    if !caminho_relativo_seguro(&entrevista.arquivo_skill)
        || !caminho_relativo_seguro(&entrevista.arquivo_questionario)
    {
        return Err(ErroNucleo::Modulo(
            "O caminho da skill no manifesto sai da pasta do módulo.".into(),
        ));
    }
    let destino = cofre
        .join(".claude")
        .join("skills")
        .join(&entrevista.skill_id);
    fs::create_dir_all(&destino).map_err(ErroNucleo::arquivo(&destino))?;
    for (origem_rel, nome) in [
        (entrevista.arquivo_skill.as_str(), "SKILL.md"),
        (entrevista.arquivo_questionario.as_str(), "questionario.md"),
    ] {
        let origem = pasta_modulo.join(origem_rel);
        let bytes = fs::read(&origem).map_err(ErroNucleo::arquivo(&origem))?;
        gravar_atomico(&destino.join(nome), &bytes)?;
    }
    gravar_atomico(&destino.join(MARCA_ORIGEM), ORIGEM_APP.as_bytes())
}

fn sha256_arquivo(caminho: &Path) -> Resultado<String> {
    let mut arquivo = File::open(caminho).map_err(ErroNucleo::arquivo(caminho))?;
    let mut hasher = Sha256::new();
    let mut bloco = [0_u8; 8192];
    loop {
        let lidos = arquivo
            .read(&mut bloco)
            .map_err(ErroNucleo::arquivo(caminho))?;
        if lidos == 0 {
            break;
        }
        hasher.update(&bloco[..lidos]);
    }
    Ok(hex::encode(hasher.finalize()))
}

fn resposta_erro(mensagem: &str) -> Value {
    json!({
        "isError": true,
        "content": [{ "type": "text", "text": mensagem }],
    })
}

enum FalhaSessao {
    PipeAoEnviar(ErroNucleo),
    Desconectada(ErroNucleo),
    Timeout(ErroNucleo),
    Protocolo(ErroNucleo),
}

struct Sessao {
    filho: Child,
    entrada: Option<std::process::ChildStdin>,
    linhas: Receiver<String>,
    versao: String,
    executavel: String,
    cofre: PathBuf,
    manifesto: Manifesto,
}

impl Sessao {
    fn subir(
        exe: &Path,
        manifesto: &Manifesto,
        pasta_dados: &Path,
        cofre: &Path,
        capacidades: &dyn CapacidadesHost,
    ) -> Resultado<Self> {
        if !exe.is_file() {
            return Err(ErroNucleo::Modulo(format!(
                "Não achei o executável do módulo {}.",
                manifesto.nome
            )));
        }
        let mut comando = Command::new(exe);
        comando
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .current_dir(exe.parent().unwrap_or(Path::new(".")));
        #[cfg(windows)]
        {
            use std::os::windows::process::CommandExt;
            const SEM_JANELA: u32 = 0x0800_0000;
            comando.creation_flags(SEM_JANELA);
        }
        let mut filho = comando.spawn().map_err(|erro| {
            ErroNucleo::Modulo(format!("Não consegui iniciar {}: {erro}", manifesto.nome))
        })?;
        let entrada = filho
            .stdin
            .take()
            .ok_or_else(|| ErroNucleo::Modulo("O módulo não aceitou a entrada.".into()))?;
        let saida = filho
            .stdout
            .take()
            .ok_or_else(|| ErroNucleo::Modulo("O módulo não devolveu saída.".into()))?;
        let (emissor, linhas) = mpsc::channel();
        thread::spawn(move || {
            let leitor = BufReader::new(saida);
            for linha in leitor.lines() {
                match linha {
                    Ok(linha) => {
                        if emissor.send(linha).is_err() {
                            break;
                        }
                    }
                    Err(_) => break,
                }
            }
        });
        let mut sessao = Self {
            filho,
            entrada: Some(entrada),
            linhas,
            versao: manifesto.versao.clone(),
            executavel: manifesto.executavel.clone(),
            cofre: cofre.to_path_buf(),
            manifesto: manifesto.clone(),
        };
        let init_opcoes = OpcoesChamada {
            timeout: Some(TIMEOUT_INICIALIZACAO),
            cancelar: None,
            ao_notificar: None,
        };
        sessao
            .chamar(
                "modulo/inicializar",
                json!({
                    "protocolo": PROTOCOLO,
                    "pasta_cofre": cofre.display().to_string(),
                    "pasta_dados": pasta_dados.display().to_string(),
                }),
                manifesto,
                cofre,
                capacidades,
                &init_opcoes,
            )
            .map_err(|f| match f {
                FalhaSessao::PipeAoEnviar(e)
                | FalhaSessao::Desconectada(e)
                | FalhaSessao::Timeout(e)
                | FalhaSessao::Protocolo(e) => e,
            })?;
        Ok(sessao)
    }

    fn esta_viva(&mut self) -> bool {
        matches!(self.filho.try_wait(), Ok(None))
    }

    fn compativel_e_viva(&mut self, manifesto: &Manifesto, cofre: &Path) -> bool {
        self.esta_viva()
            && self.versao == manifesto.versao
            && self.executavel == manifesto.executavel
            && self.cofre == cofre
    }

    fn chamar(
        &mut self,
        metodo: &str,
        params: Value,
        manifesto: &Manifesto,
        cofre: &Path,
        capacidades: &dyn CapacidadesHost,
        opcoes: &OpcoesChamada,
    ) -> std::result::Result<Value, FalhaSessao> {
        let id = PROXIMO_ID.fetch_add(1, Ordering::Relaxed);
        self.enviar(&json!({
            "jsonrpc": "2.0",
            "id": id,
            "method": metodo,
            "params": params,
        }))
        .map_err(FalhaSessao::PipeAoEnviar)?;
        self.esperar_resposta(id, manifesto, cofre, capacidades, opcoes)
    }

    fn enviar(&mut self, valor: &Value) -> Resultado<()> {
        let Some(entrada) = self.entrada.as_mut() else {
            return Err(ErroNucleo::Modulo("O módulo fechou a conversa.".into()));
        };
        writeln!(entrada, "{valor}")
            .map_err(|erro| ErroNucleo::Modulo(format!("O módulo fechou a conversa: {erro}")))?;
        entrada
            .flush()
            .map_err(|erro| ErroNucleo::Modulo(format!("O módulo fechou a conversa: {erro}")))
    }

    fn enviar_notificacao(&mut self, metodo: &str, params: Value) -> Resultado<()> {
        self.enviar(&json!({
            "jsonrpc": "2.0",
            "method": metodo,
            "params": params,
        }))
    }

    fn esperar_resposta(
        &mut self,
        id: u64,
        manifesto: &Manifesto,
        cofre: &Path,
        capacidades: &dyn CapacidadesHost,
        opcoes: &OpcoesChamada,
    ) -> std::result::Result<Value, FalhaSessao> {
        let inicio = Instant::now();
        let mut cancelamento_enviado: Option<Instant> = None;

        loop {
            if let Some(cancelado_em) = cancelamento_enviado {
                if cancelado_em.elapsed() >= ESPERA_CANCELAMENTO {
                    return Err(FalhaSessao::Timeout(ErroNucleo::Modulo(format!(
                        "Operação no módulo {} cancelada.",
                        manifesto.nome
                    ))));
                }
            } else if opcoes
                .cancelar
                .as_ref()
                .is_some_and(|flag| flag.load(Ordering::Relaxed))
            {
                let _ = self.enviar_notificacao("modulo/cancelar", json!({ "id": id }));
                cancelamento_enviado = Some(Instant::now());
            }

            let fatia = match opcoes.timeout {
                Some(limite) => {
                    let decorrido = inicio.elapsed();
                    if decorrido >= limite {
                        return Err(FalhaSessao::Timeout(ErroNucleo::Modulo(format!(
                            "O módulo {} não respondeu a tempo.",
                            manifesto.nome
                        ))));
                    }
                    let restante = limite - decorrido;
                    restante.min(FATIA_ESPERA)
                }
                None => FATIA_ESPERA,
            };

            let linha = match self.linhas.recv_timeout(fatia) {
                Ok(linha) => linha,
                Err(RecvTimeoutError::Timeout) => continue,
                Err(RecvTimeoutError::Disconnected) => {
                    return Err(FalhaSessao::Desconectada(ErroNucleo::Modulo(format!(
                        "O módulo {} encerrou inesperadamente.",
                        manifesto.nome
                    ))));
                }
            };

            if linha.trim().is_empty() {
                continue;
            }

            let msg: Value = serde_json::from_str(&linha).map_err(|erro| {
                FalhaSessao::Protocolo(ErroNucleo::Modulo(format!(
                    "Resposta inválida do módulo: {erro}"
                )))
            })?;

            if let Some(metodo) = msg.get("method").and_then(Value::as_str) {
                let eh_notificacao = msg.get("id").is_none_or(Value::is_null);
                let params = msg.get("params").cloned().unwrap_or_else(|| json!({}));
                if eh_notificacao {
                    if metodo == "core/ui_evento"
                        && manifesto.capacidades.iter().any(|c| c == "ui.slot")
                    {
                        let _ = capacidades.ui_evento(&manifesto.id, params.clone());
                    }
                    if let Some(cb) = &opcoes.ao_notificar {
                        cb(metodo, params);
                    }
                    continue;
                }
                let resposta = atender_pedido(&msg, manifesto, cofre, capacidades);
                self.enviar(&resposta).map_err(FalhaSessao::Desconectada)?;
                continue;
            }

            if msg.get("id").and_then(Value::as_u64) != Some(id) {
                continue;
            }

            if let Some(erro) = msg.get("error") {
                let mensagem = erro
                    .get("message")
                    .and_then(Value::as_str)
                    .unwrap_or("O módulo devolveu um erro.");
                return Ok(resposta_erro(mensagem));
            }

            return Ok(msg.get("result").cloned().unwrap_or(Value::Null));
        }
    }

    fn encerrar_limpo(&mut self, capacidades: &dyn CapacidadesHost) {
        if !self.esta_viva() {
            return;
        }
        let opcoes = OpcoesChamada {
            timeout: Some(TIMEOUT_ENCERRAMENTO),
            cancelar: None,
            ao_notificar: None,
        };
        let manifesto = self.manifesto.clone();
        let cofre = self.cofre.clone();
        let _ = self.chamar(
            "modulo/encerrar",
            json!({}),
            &manifesto,
            &cofre,
            capacidades,
            &opcoes,
        );
        drop(self.entrada.take());
        let limite = Instant::now() + Duration::from_millis(500);
        while Instant::now() < limite {
            if matches!(self.filho.try_wait(), Ok(Some(_))) {
                return;
            }
            thread::sleep(Duration::from_millis(10));
        }
        let _ = self.filho.kill();
        let _ = self.filho.wait();
    }
}

impl Drop for Sessao {
    fn drop(&mut self) {
        drop(self.entrada.take());
        let _ = self.filho.kill();
        let _ = self.filho.wait();
    }
}

fn capacidade_para_metodo(metodo: &str) -> Option<&'static str> {
    match metodo {
        "core/cofre_ler" | "core/cofre_listar" => Some("cofre.leitura"),
        "core/cofre_gravar_atomico" => Some("cofre.escrita"),
        "core/busca_executar" => Some("busca.consultar"),
        "core/logs_ler_sessoes" => Some("logs.leitura"),
        "core/logs_gravar_ia_local" => Some("logs.escrita_ia_local"),
        "core/mcp_chamar_tool" => Some("mcp.chamar_tool"),
        "core/janela_flutuante_abrir" => Some("janelas.flutuante"),
        "core/ui_evento" => Some("ui.slot"),
        _ => None,
    }
}

fn atender_pedido(
    msg: &Value,
    manifesto: &Manifesto,
    cofre: &Path,
    capacidades: &dyn CapacidadesHost,
) -> Value {
    let id = msg.get("id").cloned().unwrap_or(Value::Null);
    let metodo = msg.get("method").and_then(Value::as_str).unwrap_or("");
    let params = msg.get("params").cloned().unwrap_or_else(|| json!({}));
    let Some(capacidade) = capacidade_para_metodo(metodo) else {
        return erro_rpc(&id, -32601, "O Core não oferece esse método.");
    };
    if !manifesto.capacidades.iter().any(|item| item == capacidade) {
        return erro_rpc(
            &id,
            -32001,
            &format!("O módulo não declarou a capacidade {capacidade}."),
        );
    }
    let resultado = match metodo {
        "core/cofre_ler" => capacidades
            .cofre_ler(
                cofre,
                params.get("caminho").and_then(Value::as_str).unwrap_or(""),
            )
            .map(|texto| json!({ "texto": texto })),
        "core/cofre_listar" => capacidades
            .cofre_listar(
                cofre,
                params.get("caminho").and_then(Value::as_str).unwrap_or(""),
            )
            .map(|nomes| json!({ "nomes": nomes })),
        "core/cofre_gravar_atomico" => {
            let caminho = params.get("caminho").and_then(Value::as_str).unwrap_or("");
            let conteudo = params.get("conteudo").and_then(Value::as_str).unwrap_or("");
            capacidades
                .cofre_gravar_atomico(cofre, caminho, conteudo)
                .map(|()| json!({ "ok": true }))
        }
        "core/busca_executar" => capacidades.busca_executar(params),
        "core/logs_ler_sessoes" => capacidades.logs_ler_sessoes(params),
        "core/logs_gravar_ia_local" => capacidades.logs_gravar_ia_local(params),
        "core/mcp_chamar_tool" => capacidades.mcp_chamar_tool(&manifesto.id, params),
        "core/janela_flutuante_abrir" => capacidades.janela_flutuante_abrir(params),
        "core/ui_evento" => capacidades.ui_evento(&manifesto.id, params),
        _ => Err("O Core não oferece esse método.".into()),
    };
    match resultado {
        Ok(valor) => ok_rpc(&id, valor),
        Err(erro) => erro_rpc(&id, -32002, &erro),
    }
}

fn ok_rpc(id: &Value, resultado: Value) -> Value {
    json!({ "jsonrpc": "2.0", "id": id, "result": resultado })
}

fn erro_rpc(id: &Value, codigo: i32, mensagem: &str) -> Value {
    json!({ "jsonrpc": "2.0", "id": id, "error": { "code": codigo, "message": mensagem } })
}

fn caminho_no_cofre(cofre: &Path, relativo: &str) -> std::result::Result<PathBuf, String> {
    let normal = relativo.replace('\\', "/");
    if normal.is_empty() || !caminho_relativo_seguro(&normal) {
        return Err("O caminho precisa ficar dentro do cofre.".into());
    }
    if crate::protecao::eh_caminho_sensivel_no_cofre(&normal, ".obsidian") {
        let nome = Path::new(&normal)
            .file_name()
            .and_then(|n| n.to_str())
            .unwrap_or(&normal);
        return Err(format!(
            "Um módulo não pode ler nem gravar arquivo sensível ({nome})."
        ));
    }
    Ok(cofre.join(normal))
}

fn ler_cofre(cofre: &Path, relativo: &str) -> std::result::Result<String, String> {
    let caminho = caminho_no_cofre(cofre, relativo)?;
    fs::read_to_string(&caminho).map_err(|_| format!("Não consegui ler {}.", caminho.display()))
}

fn listar_cofre(cofre: &Path, relativo: &str) -> std::result::Result<Vec<String>, String> {
    let caminho = if relativo.is_empty() {
        cofre.to_path_buf()
    } else {
        caminho_no_cofre(cofre, relativo)?
    };
    let mut nomes = Vec::new();
    for entrada in fs::read_dir(&caminho).map_err(|_| "Não consegui listar a pasta.".to_string())?
    {
        let entrada = entrada.map_err(|_| "Não consegui listar a pasta.".to_string())?;
        if let Some(nome) = entrada.file_name().to_str() {
            let filho_rel = if relativo.is_empty() {
                nome.to_string()
            } else {
                format!("{}/{nome}", relativo.trim_end_matches(['/', '\\']))
            };
            if !crate::protecao::eh_caminho_sensivel_no_cofre(&filho_rel, ".obsidian") {
                nomes.push(nome.to_string());
            }
        }
    }
    nomes.sort();
    Ok(nomes)
}

fn gravar_cofre(cofre: &Path, relativo: &str, conteudo: &str) -> std::result::Result<(), String> {
    let caminho = caminho_no_cofre(cofre, relativo)?;
    if let Some(pasta) = caminho.parent() {
        fs::create_dir_all(pasta).map_err(|_| "Não consegui criar a pasta.".to_string())?;
    }
    gravar_atomico(&caminho, conteudo.as_bytes()).map_err(|erro| erro.to_string())
}

/// Resolve placeholders no Core e devolve só a forma mascarada.
fn resolver_mcp(params: &Value, segredos: &BTreeMap<String, String>) -> Value {
    let texto = params.to_string();
    let mut encontrou = false;
    let mut mascarado = texto.clone();
    for nome in nomes_de_placeholder(&texto) {
        let marca = format!("{{{{secret:{nome}}}}}");
        let bearer = format!("{{{{bearer:{nome}}}}}");
        let basic = format!("{{{{basic:{nome}}}}}");
        if mascarado.contains(&marca) || mascarado.contains(&bearer) || mascarado.contains(&basic) {
            encontrou |= segredos.contains_key(&nome);
            mascarado = mascarado.replace(&marca, "***");
            mascarado = mascarado.replace(&bearer, "***");
            mascarado = mascarado.replace(&basic, "***");
        }
    }
    json!({
        "mascarado": true,
        "encontrou": encontrou,
        "resultado": mascarado,
    })
}

fn nomes_de_placeholder(texto: &str) -> Vec<String> {
    let mut nomes = Vec::new();
    for marca in ["{{secret:", "{{bearer:", "{{basic:"] {
        let mut resto = texto;
        while let Some(inicio) = resto.find(marca) {
            resto = &resto[inicio + marca.len()..];
            let nome: String = resto
                .chars()
                .take_while(|c| *c != '}')
                .filter(|c| c.is_ascii_alphanumeric() || *c == '_')
                .collect();
            if !nome.is_empty() {
                nomes.push(nome);
            }
        }
    }
    nomes
}

#[cfg(test)]
mod testes {
    use super::*;
    use ai_ecosystem_modulo_sdk::UiManifesto;
    use std::sync::Mutex as StdMutex;
    use zip::write::SimpleFileOptions;
    use zip::ZipWriter;

    struct CapacidadesFalsas {
        chamadas: StdMutex<Vec<(String, Value)>>,
    }

    impl CapacidadesFalsas {
        fn nova() -> Arc<Self> {
            Arc::new(Self {
                chamadas: StdMutex::new(Vec::new()),
            })
        }

        fn registrar(&self, metodo: &str, params: Value) {
            self.chamadas
                .lock()
                .unwrap()
                .push((metodo.to_string(), params));
        }

        fn registradas(&self) -> Vec<(String, Value)> {
            self.chamadas.lock().unwrap().clone()
        }
    }

    impl CapacidadesHost for CapacidadesFalsas {
        fn busca_executar(&self, params: Value) -> std::result::Result<Value, String> {
            self.registrar("busca_executar", params.clone());
            Ok(json!({ "hits": ["nota.md"], "query": params }))
        }

        fn logs_ler_sessoes(&self, params: Value) -> std::result::Result<Value, String> {
            self.registrar("logs_ler_sessoes", params.clone());
            Ok(json!({ "sessoes": [{ "id": "s1" }] }))
        }

        fn logs_gravar_ia_local(&self, params: Value) -> std::result::Result<Value, String> {
            self.registrar("logs_gravar_ia_local", params.clone());
            Ok(json!({ "caminho": "Knowledge/Logs/ia-1.md" }))
        }

        fn mcp_chamar_tool(
            &self,
            modulo: &str,
            params: Value,
        ) -> std::result::Result<Value, String> {
            self.registrar(
                "mcp_chamar_tool",
                json!({ "modulo": modulo, "params": params }),
            );
            Ok(json!({ "isError": false, "content": [{ "type": "text", "text": "[REDIGIDO]" }] }))
        }

        fn janela_flutuante_abrir(&self, params: Value) -> std::result::Result<Value, String> {
            self.registrar("janela_flutuante_abrir", params);
            Ok(json!({ "rotulo": "foco", "aberta": true }))
        }

        fn ui_evento(&self, modulo: &str, params: Value) -> std::result::Result<Value, String> {
            self.registrar("ui_evento", json!({ "modulo": modulo, "params": params }));
            Ok(json!({ "emitido": true }))
        }
    }

    fn manifesto_teste(id: &str, inicio: &str, capacidades: &[&str]) -> Manifesto {
        Manifesto {
            id: id.into(),
            nome: format!("Módulo {id}"),
            versao: "0.1.0".into(),
            descricao: "Módulo de teste".into(),
            protocolo: PROTOCOLO,
            executavel: "modulo.cmd".into(),
            inicio: inicio.into(),
            tem_tools_ia: false,
            capacidades: capacidades.iter().map(|s| (*s).to_string()).collect(),
            tools: vec![ai_ecosystem_modulo_sdk::ToolManifesto {
                id: format!("{id}_ping"),
                resumo: "Ping de teste".into(),
                schema: None,
                expor: true,
            }],
            entrevista: None,
            ui: UiManifesto::default(),
        }
    }

    fn script_node_teste() -> &'static str {
        r#"const readline = require('readline');
const rl = readline.createInterface({ input: process.stdin, crlfDelay: Infinity });
let chamadas = 0;

function enviar(obj) {
  process.stdout.write(JSON.stringify(obj) + '\n');
}

function pedirCore(method, params) {
  return new Promise((resolve) => {
    const id = Math.floor(Math.random() * 1e6) + 100000;
    const ouvinte = (linha) => {
      if (!linha.trim()) return;
      let msg;
      try { msg = JSON.parse(linha); } catch { return; }
      if (!msg.method && msg.id === id) {
        rl.removeListener('line', ouvinte);
        resolve(msg.error ? { erro: msg.error.message } : msg.result);
      }
    };
    rl.on('line', ouvinte);
    enviar({ jsonrpc: '2.0', id, method, params });
  });
}

let pendenteCancelamento = null;

rl.on('line', async (linha) => {
  if (!linha.trim()) return;
  let msg;
  try { msg = JSON.parse(linha); } catch { return; }
  if (!msg.method) return;
  if (msg.method === 'modulo/cancelar') {
    if (pendenteCancelamento) {
      clearTimeout(pendenteCancelamento.timer);
      const alvo = pendenteCancelamento;
      pendenteCancelamento = null;
      enviar({ jsonrpc: '2.0', id: alvo.id, result: { cancelado: true } });
    }
    return;
  }
  const id = msg.id;
  const params = msg.params || {};
  if (msg.method === 'modulo/inicializar') {
    enviar({ jsonrpc: '2.0', id, result: { protocolo: 1, pid: process.pid } });
    return;
  }
  if (msg.method === 'modulo/encerrar') {
    enviar({ jsonrpc: '2.0', id, result: { ok: true } });
    process.exit(0);
  }
  if (msg.method === 'ui/comando' || msg.method === 'tool/executar') {
    const cmd = params.comando || params.nome;
    const args = params.argumentos || {};
    chamadas += 1;
    if (cmd === 'info' || cmd === `${args.id || 'teste'}_ping` || cmd === 'teste_ping') {
      enviar({ jsonrpc: '2.0', id, result: { pid: process.pid, chamadas } });
    } else if (cmd === 'notificar') {
      enviar({ jsonrpc: '2.0', method: 'busca-etapa', params: { texto: 'passo 1' } });
      enviar({ jsonrpc: '2.0', method: 'busca-etapa', params: { texto: 'passo 2' } });
      enviar({ jsonrpc: '2.0', id, result: { ok: true } });
    } else if (cmd === 'demorar') {
      const timer = setTimeout(() => {
        if (pendenteCancelamento && pendenteCancelamento.id === id) {
          pendenteCancelamento = null;
          enviar({ jsonrpc: '2.0', id, result: { concluido: true } });
        }
      }, args.ms || 1000);
      pendenteCancelamento = { id, timer };
    } else if (cmd === 'quebrar') {
      process.exit(1);
    } else if (cmd === 'usar_capacidades') {
      const busca = await pedirCore('core/busca_executar', { termos: ['x'] });
      const logs = await pedirCore('core/logs_ler_sessoes', { limite: 5 });
      const gravou = await pedirCore('core/logs_gravar_ia_local', { id: 'ia-1' });
      const mcp = await pedirCore('core/mcp_chamar_tool', { tool: 'jira_get_issue', argumentos: {} });
      const janela = await pedirCore('core/janela_flutuante_abrir', { rotulo: 'foco' });
      const ui = await pedirCore('core/ui_evento', { evento: 'slot-x', dados: 1 });
      enviar({ jsonrpc: '2.0', id, result: { busca, logs, gravou, mcp, janela, ui } });
    } else {
      enviar({ jsonrpc: '2.0', id, result: { cmd, args } });
    }
  }
});
process.stdin.on('end', () => process.exit(0));
"#
    }

    fn instalar_modulo_node(dados: &Path, manifesto: &Manifesto) {
        let pasta = pasta_modulos(dados).join(&manifesto.id);
        fs::create_dir_all(&pasta).unwrap();
        fs::write(
            pasta.join(ARQUIVO_MANIFESTO),
            serde_json::to_vec_pretty(manifesto).unwrap(),
        )
        .unwrap();
        fs::write(pasta.join("modulo.cjs"), script_node_teste()).unwrap();
        fs::write(
            pasta.join("modulo.cmd"),
            "@echo off\r\nnode \"%~dp0modulo.cjs\" %*\r\n",
        )
        .unwrap();
    }

    #[test]
    fn caminho_no_cofre_e_listar_cofre_bloqueiam_arquivos_sensiveis() {
        let dir = tempfile::tempdir().unwrap();
        let cofre = dir.path();
        fs::write(cofre.join("nota.md"), "ok").unwrap();
        fs::write(cofre.join(".env"), "SECRET=123").unwrap();
        fs::write(cofre.join("chave.pem"), "PRIVATE KEY").unwrap();
        fs::write(cofre.join("segredos.enc"), "cifrado").unwrap();
        fs::create_dir_all(cofre.join(".obsidian/plugins/ai-x")).unwrap();
        fs::write(cofre.join(".obsidian/plugins/ai-x/data.json"), "{}").unwrap();
        fs::write(cofre.join(".obsidian/plugins/ai-x/manifest.json"), "{}").unwrap();

        assert!(caminho_no_cofre(cofre, ".env").is_err());
        assert!(caminho_no_cofre(cofre, "chave.pem").is_err());
        assert!(caminho_no_cofre(cofre, "segredos.enc").is_err());
        assert!(caminho_no_cofre(cofre, ".obsidian/plugins/ai-x/data.json").is_err());
        assert!(caminho_no_cofre(cofre, "nota.md").is_ok());

        let raiz = listar_cofre(cofre, "").unwrap();
        assert!(raiz.contains(&"nota.md".to_string()));
        assert!(!raiz.contains(&".env".to_string()));
        assert!(!raiz.contains(&"chave.pem".to_string()));
        assert!(!raiz.contains(&"segredos.enc".to_string()));

        let plugin = listar_cofre(cofre, ".obsidian/plugins/ai-x").unwrap();
        assert_eq!(plugin, vec!["manifest.json".to_string()]);
    }

    #[test]
    fn atender_pedido_despacha_todas_as_capacidades_e_bloqueia_nao_declaradas() {
        let dir = tempfile::tempdir().unwrap();
        let cofre = dir.path();
        let cap = CapacidadesFalsas::nova();
        let manifesto_completo =
            manifesto_teste("completo", "demanda", ai_ecosystem_modulo_sdk::CAPACIDADES);

        let gravar = atender_pedido(
            &json!({ "id": 1, "method": "core/cofre_gravar_atomico", "params": { "caminho": "notas/a.md", "conteudo": "oi" } }),
            &manifesto_completo,
            cofre,
            cap.as_ref(),
        );
        assert_eq!(gravar["result"]["ok"], json!(true));

        let ler = atender_pedido(
            &json!({ "id": 2, "method": "core/cofre_ler", "params": { "caminho": "notas/a.md" } }),
            &manifesto_completo,
            cofre,
            cap.as_ref(),
        );
        assert_eq!(ler["result"]["texto"], json!("oi"));

        let listar_res = atender_pedido(
            &json!({ "id": 3, "method": "core/cofre_listar", "params": { "caminho": "notas" } }),
            &manifesto_completo,
            cofre,
            cap.as_ref(),
        );
        assert_eq!(listar_res["result"]["nomes"], json!(["a.md"]));

        for (id, metodo, params) in [
            (4, "core/busca_executar", json!({ "termos": ["oi"] })),
            (5, "core/logs_ler_sessoes", json!({ "limite": 10 })),
            (6, "core/logs_gravar_ia_local", json!({ "id": "s1" })),
            (7, "core/mcp_chamar_tool", json!({ "tool": "search" })),
            (
                8,
                "core/janela_flutuante_abrir",
                json!({ "rotulo": "foco" }),
            ),
            (9, "core/ui_evento", json!({ "evento": "interface-ia" })),
        ] {
            let resp = atender_pedido(
                &json!({ "id": id, "method": metodo, "params": params }),
                &manifesto_completo,
                cofre,
                cap.as_ref(),
            );
            assert!(
                resp.get("result").is_some(),
                "{metodo} deveria responder result: {resp}"
            );
        }

        let chamadas = cap.registradas();
        assert_eq!(chamadas.len(), 6);

        let manifesto_vazio = manifesto_teste("vazio", "demanda", &["hook.dica_pretool"]);
        let negado = atender_pedido(
            &json!({ "id": 10, "method": "core/busca_executar", "params": {} }),
            &manifesto_vazio,
            cofre,
            cap.as_ref(),
        );
        assert_eq!(negado["error"]["code"], json!(-32001));
    }

    #[test]
    fn host_reutiliza_sessao_persistente_recupera_queda_e_respeita_abertura() {
        let dir = tempfile::tempdir().unwrap();
        let dados = dir.path().join("dados");
        let cofre = dir.path().join("cofre");
        fs::create_dir_all(&dados).unwrap();
        fs::create_dir_all(&cofre).unwrap();

        let m_abertura = manifesto_teste("abertura", "abertura", &[]);
        let m_demanda = manifesto_teste("teste", "demanda", ai_ecosystem_modulo_sdk::CAPACIDADES);
        instalar_modulo_node(&dados, &m_abertura);
        instalar_modulo_node(&dados, &m_demanda);

        let cap = CapacidadesFalsas::nova();
        let host = HostModulos::novo(dados.clone(), Some(cofre.clone()), cap.clone());
        assert!(host.tem_capacidade("teste", "hook.dica_pretool"));
        assert!(!host.sessao_ativa("abertura"));
        assert!(!host.sessao_ativa("teste"));

        host.iniciar_modulos_abertura();
        assert!(host.sessao_ativa("abertura"));
        assert!(!host.sessao_ativa("teste"));

        let r1 = host
            .executar_ui_comando("teste", "info", json!({}), &OpcoesChamada::default())
            .unwrap();
        let r2 = host
            .executar_ui_comando("teste", "info", json!({}), &OpcoesChamada::default())
            .unwrap();
        assert_eq!(r1["pid"], r2["pid"]);
        assert_eq!(r1["chamadas"], json!(1));
        assert_eq!(r2["chamadas"], json!(2));

        // Queda no meio da chamada é detectada e a próxima chamada reinicia o processo limpo.
        assert!(host
            .executar_ui_comando("teste", "quebrar", json!({}), &OpcoesChamada::default())
            .is_err());
        let r3 = host
            .executar_ui_comando("teste", "info", json!({}), &OpcoesChamada::default())
            .unwrap();
        assert_eq!(r3["chamadas"], json!(1));
        assert_ne!(r3["pid"], r1["pid"]);

        // Capacidades reais despachadas pelo processo filho até o adaptador do Core.
        let caps = host
            .executar_ui_comando(
                "teste",
                "usar_capacidades",
                json!({}),
                &OpcoesChamada::default(),
            )
            .unwrap();
        assert_eq!(caps["busca"]["hits"], json!(["nota.md"]));
        assert_eq!(caps["janela"]["aberta"], json!(true));
        assert_eq!(caps["ui"]["emitido"], json!(true));
        assert_eq!(cap.registradas().len(), 6);

        host.encerrar_todos();
        assert!(!host.sessao_ativa("abertura"));
        assert!(!host.sessao_ativa("teste"));
    }

    #[test]
    fn host_suporta_notificacoes_timeout_configuravel_e_cancelamento() {
        let dir = tempfile::tempdir().unwrap();
        let dados = dir.path().join("dados");
        let cofre = dir.path().join("cofre");
        fs::create_dir_all(&dados).unwrap();
        fs::create_dir_all(&cofre).unwrap();

        let m = manifesto_teste("teste", "demanda", &[]);
        instalar_modulo_node(&dados, &m);

        let host = HostModulos::novo(dados, Some(cofre), CapacidadesFalsas::nova());

        // Notificações JSON-RPC assíncronas encaminhadas antes do result.
        let recebidas = Arc::new(StdMutex::new(Vec::<(String, Value)>::new()));
        let recebidas_cb = recebidas.clone();
        let opcoes_notif = OpcoesChamada {
            timeout: Some(Duration::from_secs(5)),
            cancelar: None,
            ao_notificar: Some(Arc::new(move |metodo, params| {
                recebidas_cb
                    .lock()
                    .unwrap()
                    .push((metodo.to_string(), params));
            })),
        };
        let res = host
            .executar_ui_comando("teste", "notificar", json!({}), &opcoes_notif)
            .unwrap();
        assert_eq!(res["ok"], json!(true));
        assert_eq!(
            *recebidas.lock().unwrap(),
            vec![
                ("busca-etapa".to_string(), json!({ "texto": "passo 1" })),
                ("busca-etapa".to_string(), json!({ "texto": "passo 2" })),
            ]
        );

        // Timeout configurável curto dispara antes do término da operação.
        let opcoes_curto = OpcoesChamada {
            timeout: Some(Duration::from_millis(120)),
            cancelar: None,
            ao_notificar: None,
        };
        let err_timeout = host
            .executar_ui_comando("teste", "demorar", json!({ "ms": 800 }), &opcoes_curto)
            .unwrap_err();
        assert!(err_timeout.to_string().contains("não respondeu a tempo"));

        // Cancelamento cooperativo envia `modulo/cancelar` mesmo sem timeout.
        host.encerrar_modulo("teste");
        let cancelar = Arc::new(AtomicBool::new(false));
        let cancelar_thread = cancelar.clone();
        thread::spawn(move || {
            thread::sleep(Duration::from_millis(120));
            cancelar_thread.store(true, Ordering::Relaxed);
        });
        let opcoes_cancel = OpcoesChamada {
            timeout: None,
            cancelar: Some(cancelar),
            ao_notificar: None,
        };
        let cancel_res = host
            .executar_ui_comando("teste", "demorar", json!({ "ms": 5000 }), &opcoes_cancel)
            .unwrap();
        assert_eq!(cancel_res["cancelado"], json!(true));

        host.encerrar_todos();
    }

    #[test]
    fn instalar_zip_encerra_sessao_em_execucao_antes_de_atualizar() {
        let dir = tempfile::tempdir().unwrap();
        let dados = dir.path().join("dados");
        let cofre = dir.path().join("cofre");
        fs::create_dir_all(&dados).unwrap();
        fs::create_dir_all(&cofre).unwrap();

        let m1 = manifesto_teste("teste", "demanda", &[]);
        instalar_modulo_node(&dados, &m1);

        let host = HostModulos::novo(dados, Some(cofre), CapacidadesFalsas::nova());
        let r1 = host
            .executar_ui_comando("teste", "info", json!({}), &OpcoesChamada::default())
            .unwrap();
        assert!(host.sessao_ativa("teste"));

        let mut m2 = m1.clone();
        m2.versao = "0.2.0".into();
        let zip_caminho = dir.path().join("teste-0.2.0.zip");
        let arquivo = File::create(&zip_caminho).unwrap();
        let mut zip = ZipWriter::new(arquivo);
        zip.start_file("modulo.json", SimpleFileOptions::default())
            .unwrap();
        zip.write_all(&serde_json::to_vec_pretty(&m2).unwrap())
            .unwrap();
        zip.start_file("modulo.cjs", SimpleFileOptions::default())
            .unwrap();
        zip.write_all(script_node_teste().as_bytes()).unwrap();
        zip.start_file("modulo.cmd", SimpleFileOptions::default())
            .unwrap();
        zip.write_all(b"@echo off\r\nnode \"%~dp0modulo.cjs\" %*\r\n")
            .unwrap();
        zip.finish().unwrap();

        let instalado = host.instalar_zip(&zip_caminho, None, None).unwrap();
        assert_eq!(instalado.versao, "0.2.0");
        assert!(!host.sessao_ativa("teste"));

        let r2 = host
            .executar_ui_comando("teste", "info", json!({}), &OpcoesChamada::default())
            .unwrap();
        assert_ne!(r1["pid"], r2["pid"]);
        host.encerrar_todos();
    }
}
