//! Porteiro: decide, normaliza e registra cada chamada de tool.
//!
//! Recebe as chamadas do servidor MCP do app ([`Despachante`]): confere o id no catálogo, troca ids
//! obsoletos, normaliza os argumentos, aplica as políticas, responde pelo módulo nativo do app,
//! corta respostas grandes em páginas e registra a chamada.

use std::collections::{BTreeMap, HashMap, VecDeque};
use std::path::PathBuf;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, RwLock, RwLockReadGuard, RwLockWriteGuard};
use std::time::{Duration, Instant};

use chrono::{DateTime, Local, Utc};
use serde::Serialize;
use serde_json::{json, Value};
use tokio::sync::oneshot;

use crate::catalogo::{nome_do_modulo, schemas_descoberta, Catalogo, ToolCatalogo};
use crate::clientes::{Chave, Clientes};
use crate::config::PORTA_PLUGIN_PADRAO;
use crate::contrato::{
    aviso_de_pagina, chave_de_cache, dividir_em_paginas, extrair_pagina, normalizar_args,
    resultado_texto, texto_do_resultado, CachePaginas,
};
use crate::erros::Resultado;
use crate::mcp::{ContextoChamada, Despachante, ErroRpc, Futuro};
use crate::nativos::{ContextoChamadaNativa, ModuloNativo};
use crate::politicas::{projeto_dos_args, Acao, NovaRegra, Politicas, Regra};
use crate::redacao::{definir_redator_externo, redigir_externo, Redator};
use crate::registro::RegistradorUso;
use crate::rotas::{self, Destino, Rotas};
use crate::sugestao::sugerir;
use crate::unificacao::{lista_exposta_com, traduzir};
use crate::uso::Chamada;

/// Tempo padrão de espera por uma aprovação na janela do app.
pub const ESPERA_APROVACAO_PADRAO: Duration = Duration::from_secs(120);

/// Validade das páginas guardadas de respostas grandes.
const VALIDADE_PAGINAS: Duration = Duration::from_secs(10 * 60);
/// Máximo de respostas paginadas guardadas ao mesmo tempo.
const MAXIMO_PAGINAS: usize = 50;
/// Caracteres do resumo dos argumentos mostrado no pedido de aprovação.
const LIMITE_RESUMO_ARGS: usize = 500;
/// Caracteres do nome registrado de uma chamada em lote.
const LIMITE_TOOL_REGISTRO: usize = 200;
/// Caracteres do texto de erro registrado.
const LIMITE_ERRO_REGISTRO: usize = 300;
/// Caracteres do texto de cada item de um lote respondido pelo app.
const LIMITE_ITEM_LOTE: usize = 1500;
/// Caracteres do resumo dos argumentos gravado em cada chamada do Inspector.
const LIMITE_ARGS_REGISTRO: usize = 500;
/// Caracteres dos argumentos entregues ao redator antes do corte final (evita mascarar textos enormes).
const LIMITE_ARGS_ANTES_DE_REDIGIR: usize = 4000;

fn travar<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(|e| e.into_inner())
}

fn ler<T>(trava: &RwLock<T>) -> RwLockReadGuard<'_, T> {
    trava.read().unwrap_or_else(|e| e.into_inner())
}

fn escrever<T>(trava: &RwLock<T>) -> RwLockWriteGuard<'_, T> {
    trava.write().unwrap_or_else(|e| e.into_inner())
}

/// Corta o texto em até `limite` caracteres, sem partir caracteres.
fn cortar(texto: &str, limite: usize) -> String {
    texto.chars().take(limite).collect()
}

/// Resumo dos argumentos de um tools/call para o Inspector: mascarado pelo redator externo e
/// cortado em `LIMITE_ARGS_REGISTRO` caracteres. Sem argumentos (ou nulos), não há resumo.
/// O resumo nunca traz a resposta nem cabeçalhos: só o que o agente pediu.
fn resumo_args_registro(params: &Value) -> Option<String> {
    let argumentos = params.get("arguments").filter(|v| !v.is_null())?;
    let texto = serde_json::to_string(argumentos).ok()?;
    let resumo = cortar(
        &redigir_externo(&cortar(&texto, LIMITE_ARGS_ANTES_DE_REDIGIR)),
        LIMITE_ARGS_REGISTRO,
    );
    if resumo.is_empty() {
        None
    } else {
        Some(resumo)
    }
}

// ---------------------------------------------------------------------------------------------
// Aprovações
// ---------------------------------------------------------------------------------------------

/// Pedido de aprovação mostrado na janela do app.
#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
pub struct PedidoAprovacao {
    pub id: String,
    pub tool: String,
    pub agente: String,
    pub sessao: String,
    pub projeto: Option<String>,
    pub resumo_args: String,
    pub criado_em: String,
}

/// Como terminou um pedido de aprovação.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DecisaoAprovacao {
    Aprovado,
    Recusado,
    Expirado,
}

/// Máximo de aprovações decididas guardadas em memória (as mais antigas saem).
pub const LIMITE_DECIDIDAS: usize = 200;

/// Pedido de aprovação já decidido, guardado só em memória.
#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
pub struct AprovacaoDecidida {
    pub pedido: PedidoAprovacao,
    /// "aprovado", "recusado" ou "expirado".
    pub decisao: String,
    /// Momento da decisão, em RFC 3339 UTC.
    pub decidido_em: String,
}

type Aviso = Arc<dyn Fn(PedidoAprovacao) + Send + Sync>;

/// Fase de execução de uma chamada MCP emitida para a interface.
#[derive(Debug, Clone, Copy, Serialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum FaseToolMcp {
    Inicio,
    Fim,
}

/// Categoria visual da tool MCP para a pílula flutuante e filtros nas Configurações.
#[derive(Debug, Clone, Copy, Serialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum CategoriaToolMcp {
    Busca,
    Notas,
    Kanban,
    Api,
    Scripts,
    Outro,
}

/// Evento emitido em tempo real quando um agente inicia ou conclui uma tool MCP.
#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct EventoToolMcp {
    pub id: String,
    pub fase: FaseToolMcp,
    pub agente: String,
    pub agente_id: String,
    pub sessao: String,
    pub tool: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub modulo: Option<String>,
    pub categoria: CategoriaToolMcp,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub resumo: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub caminho_quadro: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub caminho_ticket: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub coluna: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sucesso: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub duracao_ms: Option<u64>,
}

/// Callback para notificar a interface sobre chamadas MCP em andamento.
pub type AvisoToolMcp = Arc<dyn Fn(EventoToolMcp) + Send + Sync>;

/// Pedidos de aprovação pendentes, os decididos e o aviso que mostra a janela do app.
pub struct Aprovacoes {
    pendentes: Mutex<Vec<(PedidoAprovacao, oneshot::Sender<bool>)>>,
    decididas: Mutex<VecDeque<AprovacaoDecidida>>,
    aviso: Mutex<Option<Aviso>>,
}

/// Tira o pedido da lista quando a espera termina, mesmo se o futuro for cancelado.
struct RemoverAoSair<'a> {
    aprovacoes: &'a Aprovacoes,
    id: String,
}

impl Drop for RemoverAoSair<'_> {
    fn drop(&mut self) {
        travar(&self.aprovacoes.pendentes).retain(|(pedido, _)| pedido.id != self.id);
    }
}

impl Aprovacoes {
    pub fn nova() -> Arc<Aprovacoes> {
        Arc::new(Aprovacoes {
            pendentes: Mutex::new(Vec::new()),
            decididas: Mutex::new(VecDeque::new()),
            aviso: Mutex::new(None),
        })
    }

    /// Define quem é avisado de cada pedido novo (o app, para mostrar a janela).
    pub fn definir_aviso(&self, aviso: Arc<dyn Fn(PedidoAprovacao) + Send + Sync>) {
        *travar(&self.aviso) = Some(aviso);
    }

    /// Guarda o pedido, avisa o app e espera a decisão por até `espera`.
    pub async fn pedir(&self, pedido: PedidoAprovacao, espera: Duration) -> DecisaoAprovacao {
        let (emissor, receptor) = oneshot::channel();
        let _remover = RemoverAoSair {
            aprovacoes: self,
            id: pedido.id.clone(),
        };
        travar(&self.pendentes).push((pedido.clone(), emissor));
        // O aviso é chamado fora do lock: ele pode decidir na hora.
        let aviso = travar(&self.aviso).clone();
        let copia = pedido.clone();
        if let Some(aviso) = aviso {
            aviso(pedido);
        }
        let decisao = match tokio::time::timeout(espera, receptor).await {
            Ok(Ok(true)) => DecisaoAprovacao::Aprovado,
            Ok(Ok(false)) | Ok(Err(_)) => DecisaoAprovacao::Recusado,
            Err(_) => DecisaoAprovacao::Expirado,
        };
        self.registrar_decidida(&copia, decisao);
        decisao
    }

    /// Guarda a decisão no começo da fila, descartando as mais antigas acima do limite.
    fn registrar_decidida(&self, pedido: &PedidoAprovacao, decisao: DecisaoAprovacao) {
        let texto = match decisao {
            DecisaoAprovacao::Aprovado => "aprovado",
            DecisaoAprovacao::Recusado => "recusado",
            DecisaoAprovacao::Expirado => "expirado",
        };
        let mut decididas = travar(&self.decididas);
        decididas.push_front(AprovacaoDecidida {
            pedido: pedido.clone(),
            decisao: texto.to_string(),
            decidido_em: Utc::now().to_rfc3339(),
        });
        while decididas.len() > LIMITE_DECIDIDAS {
            decididas.pop_back();
        }
    }

    /// Aprovações decididas no dia local de hoje, da mais recente para a mais antiga.
    pub fn decididas_hoje(&self) -> Vec<AprovacaoDecidida> {
        let hoje = Local::now().date_naive();
        travar(&self.decididas)
            .iter()
            .filter(|decidida| {
                DateTime::parse_from_rfc3339(&decidida.decidido_em)
                    .map(|momento| momento.with_timezone(&Local).date_naive() == hoje)
                    .unwrap_or(false)
            })
            .cloned()
            .collect()
    }

    /// Decide um pedido pendente. Devolve se o pedido foi encontrado.
    pub fn decidir(&self, id: &str, aprovado: bool) -> bool {
        let achado = {
            let mut pendentes = travar(&self.pendentes);
            pendentes
                .iter()
                .position(|(pedido, _)| pedido.id == id)
                .map(|posicao| pendentes.remove(posicao))
        };
        match achado {
            Some((_, emissor)) => {
                let _ = emissor.send(aprovado);
                true
            }
            None => false,
        }
    }

    /// Recusa todos os pedidos pendentes (por exemplo, ao travar o app). Devolve quantos recusou.
    pub fn recusar_todas(&self) -> usize {
        let todos = std::mem::take(&mut *travar(&self.pendentes));
        // Os oneshots são avisados fora do lock.
        let quantidade = todos.len();
        for (_, emissor) in todos {
            let _ = emissor.send(false);
        }
        quantidade
    }

    /// Cópia dos pedidos pendentes, na ordem em que chegaram.
    pub fn pendentes(&self) -> Vec<PedidoAprovacao> {
        travar(&self.pendentes)
            .iter()
            .map(|(pedido, _)| pedido.clone())
            .collect()
    }
}

// ---------------------------------------------------------------------------------------------
// Porteiro: estado e administração
// ---------------------------------------------------------------------------------------------

/// Configuração do porteiro, montada pelo serviço ao destravar.
#[derive(Debug, Clone)]
pub struct ConfigPorteiro {
    pub pasta_dados: PathBuf,
    pub pasta_cofre: PathBuf,
    pub limite_resposta: usize,
    pub porta_plugin: Option<u16>,
    pub espera_aprovacao: Duration,
}

/// Rota de um módulo, como a interface mostra.
#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
pub struct RotaModulo {
    pub modulo: String,
    pub nome: String,
    pub destino: Destino,
    pub portado: bool,
    pub tools: usize,
}

/// O despachante real das tools do app.
pub struct Porteiro {
    cfg: ConfigPorteiro,
    catalogo: RwLock<Catalogo>,
    rotas: RwLock<Rotas>,
    politicas: RwLock<Politicas>,
    chave: RwLock<Option<Chave>>,
    registro: RegistradorUso,
    aprovacoes: Arc<Aprovacoes>,
    paginas: Mutex<CachePaginas>,
    /// Limite de resposta em vigor (AIE-44): começa com `cfg.limite_resposta` e pode ser trocado
    /// em execução pela tela de Configurações, sem reiniciar o serviço.
    limite_resposta: AtomicUsize,
    listas: Mutex<HashMap<String, Value>>,
    /// Módulos nativos abertos, por id do módulo.
    nativos: RwLock<BTreeMap<String, Arc<dyn ModuloNativo>>>,
    /// Ouvinte opcional de início/fim das chamadas MCP para animações na interface.
    aviso_tool: Mutex<Option<AvisoToolMcp>>,
}

impl Porteiro {
    pub fn novo(
        cfg: ConfigPorteiro,
        clientes: Arc<RwLock<Clientes>>,
        chave: Chave,
        registro: RegistradorUso,
        aprovacoes: Arc<Aprovacoes>,
    ) -> Porteiro {
        Self::novo_com_chave_opcional(cfg, clientes, Some(chave), registro, aprovacoes)
    }

    pub fn novo_com_chave_opcional(
        cfg: ConfigPorteiro,
        clientes: Arc<RwLock<Clientes>>,
        chave: Option<Chave>,
        registro: RegistradorUso,
        aprovacoes: Arc<Aprovacoes>,
    ) -> Porteiro {
        let catalogo = Catalogo::carregar(&cfg.pasta_cofre);
        let mut rotas = Rotas::carregar(&cfg.pasta_dados).unwrap_or_default();
        if rotas.completar(&catalogo.modulos()) {
            // Falha ao gravar não impede o serviço: o mapa em memória já está completo.
            let _ = rotas.salvar(&cfg.pasta_dados);
        }
        let _ = clientes;
        let politicas = Politicas::carregar(&cfg.pasta_dados).unwrap_or_default();
        let limite_resposta = AtomicUsize::new(cfg.limite_resposta);
        Porteiro {
            cfg,
            limite_resposta,
            catalogo: RwLock::new(catalogo),
            rotas: RwLock::new(rotas),
            politicas: RwLock::new(politicas),
            chave: RwLock::new(chave),
            registro,
            aprovacoes,
            paginas: Mutex::new(CachePaginas::novo(VALIDADE_PAGINAS, MAXIMO_PAGINAS)),
            listas: Mutex::new(HashMap::new()),
            nativos: RwLock::new(BTreeMap::new()),
            aviso_tool: Mutex::new(None),
        }
    }

    /// Limite, em caracteres, do texto de uma resposta antes de paginar (`_pagina`).
    pub fn limite_resposta(&self) -> usize {
        self.limite_resposta.load(Ordering::Relaxed)
    }

    /// Troca o limite de resposta em execução (AIE-44). As páginas guardadas com o limite
    /// anterior são descartadas, para a próxima `_pagina` já sair no tamanho novo.
    pub fn definir_limite_resposta(&self, limite: usize) {
        let anterior = self.limite_resposta.swap(limite, Ordering::Relaxed);
        if anterior != limite {
            *travar(&self.paginas) = CachePaginas::novo(VALIDADE_PAGINAS, MAXIMO_PAGINAS);
        }
    }

    /// Define quem é avisado a cada início/fim de chamada MCP (a interface do app).
    pub fn definir_aviso_tool(&self, aviso: Option<AvisoToolMcp>) {
        *travar(&self.aviso_tool) = aviso;
    }

    fn emitir_evento_tool(&self, evento: EventoToolMcp) {
        let aviso = travar(&self.aviso_tool).clone();
        if let Some(aviso) = aviso {
            aviso(evento);
        }
    }

    /// Define os módulos nativos abertos: guarda cada um pelo id, põe as tools deles no catálogo
    /// (onde o plugin não tem a mesma tool, ou substituindo onde o módulo assume a posse) e
    /// acrescenta os módulos às rotas.
    pub fn definir_nativos(&self, nativos: Vec<Arc<dyn ModuloNativo>>) {
        let mut mapa: BTreeMap<String, Arc<dyn ModuloNativo>> = BTreeMap::new();
        let mut tools = Vec::new();
        let mut assumidas = Vec::new();
        let mut redatores: Vec<Redator> = Vec::new();
        for nativo in nativos {
            if nativo.tools_assumidas() {
                assumidas.extend(nativo.tools());
            } else {
                tools.extend(nativo.tools());
            }
            if let Some(redator) = nativo.redator() {
                redatores.push(redator);
            }
            mapa.insert(nativo.modulo().to_string(), nativo);
        }
        let redator_composto: Option<Redator> = if redatores.is_empty() {
            None
        } else if redatores.len() == 1 {
            redatores.pop()
        } else {
            Some(Arc::new(move |texto: &str| {
                let mut atual = texto.to_string();
                for redator in &redatores {
                    atual = redator(&atual);
                }
                atual
            }))
        };
        definir_redator_externo(redator_composto);
        let modulos: Vec<String> = mapa.keys().cloned().collect();
        {
            let mut catalogo = escrever(&self.catalogo);
            catalogo.registrar_nativas(tools);
            catalogo.registrar_nativas_assumidas(assumidas);
        }
        {
            let mut rotas = escrever(&self.rotas);
            if rotas.completar(&modulos) {
                // Falha ao gravar não impede o serviço: o mapa em memória já está completo.
                let _ = rotas.salvar(&self.cfg.pasta_dados);
            }
        }
        let abertos: Vec<Arc<dyn ModuloNativo>> = mapa.values().cloned().collect();
        *escrever(&self.nativos) = mapa;
        // Cada módulo fica sabendo da rota atual; o lock das rotas é solto antes do aviso.
        for nativo in abertos {
            let modulo = nativo.modulo();
            let destino = ler(&self.rotas).destino(modulo);
            self.sincronizar_ocultacao(&*nativo, destino);
            nativo.rota_mudou(destino);
        }
    }

    /// Atualiza no catálogo se as tools do plugin do módulo ficam ocultas conforme a rota.
    fn sincronizar_ocultacao(&self, nativo: &dyn ModuloNativo, destino: Destino) {
        let oculta_proprio = nativo.oculta_tools_do_plugin();
        let extras = nativo.modulos_do_plugin_ocultos();
        if !oculta_proprio && extras.is_empty() {
            return;
        }
        let mut catalogo = escrever(&self.catalogo);
        if oculta_proprio {
            let modulo = nativo.modulo();
            if destino == Destino::Servico {
                catalogo.ocultar_modulo(modulo);
            } else {
                catalogo.mostrar_modulo(modulo);
            }
        }
        for id in &extras {
            if destino == Destino::Servico {
                catalogo.ocultar_modulo(id);
            } else {
                catalogo.mostrar_modulo(id);
            }
        }
    }

    /// Módulo nativo aberto com o id dado, se houver.
    pub fn nativo(&self, modulo: &str) -> Option<Arc<dyn ModuloNativo>> {
        ler(&self.nativos).get(modulo).cloned()
    }

    /// Rotas de todos os módulos conhecidos, em ordem alfabética.
    pub fn rotas(&self) -> Vec<RotaModulo> {
        let lista = ler(&self.rotas).listar();
        let catalogo = ler(&self.catalogo);
        lista
            .into_iter()
            .map(|(modulo, destino)| RotaModulo {
                nome: nome_do_modulo(&modulo),
                portado: rotas::esta_portado(&modulo),
                tools: catalogo.contar_do_modulo(&modulo),
                modulo,
                destino,
            })
            .collect()
    }

    /// Muda o destino de um módulo e grava modulos.json.
    pub fn definir_rota(&self, modulo: &str, destino: Destino) -> Resultado<Vec<RotaModulo>> {
        {
            let mut atual = escrever(&self.rotas);
            let mut novas = atual.clone();
            novas.definir(modulo, destino)?;
            novas.salvar(&self.cfg.pasta_dados)?;
            *atual = novas;
        }
        // O aviso ao módulo nativo acontece com o lock das rotas já solto.
        if let Some(nativo) = self.nativo(modulo) {
            self.sincronizar_ocultacao(&*nativo, destino);
            nativo.rota_mudou(destino);
        }
        Ok(self.rotas())
    }

    /// Regras de política em vigor.
    pub fn regras(&self) -> Vec<Regra> {
        ler(&self.politicas).regras().to_vec()
    }

    /// Acrescenta uma regra e grava politicas.json.
    pub fn adicionar_regra(&self, nova: NovaRegra) -> Resultado<Vec<Regra>> {
        let mut atual = escrever(&self.politicas);
        let mut novas = atual.clone();
        novas.adicionar(nova)?;
        novas.salvar(&self.cfg.pasta_dados)?;
        *atual = novas;
        Ok(atual.regras().to_vec())
    }

    /// Edita uma regra pelo id e grava politicas.json.
    pub fn editar_regra(&self, id: &str, alterada: NovaRegra) -> Resultado<Vec<Regra>> {
        let mut atual = escrever(&self.politicas);
        let mut novas = atual.clone();
        novas.editar(id, alterada)?;
        novas.salvar(&self.cfg.pasta_dados)?;
        *atual = novas;
        Ok(atual.regras().to_vec())
    }

    /// Remove uma regra pelo id e grava politicas.json.
    pub fn remover_regra(&self, id: &str) -> Resultado<Vec<Regra>> {
        let mut atual = escrever(&self.politicas);
        let mut novas = atual.clone();
        if novas.remover(id) {
            novas.salvar(&self.cfg.pasta_dados)?;
            *atual = novas;
        }
        Ok(atual.regras().to_vec())
    }

    /// Executa `f` com o catálogo atual.
    pub fn com_catalogo<T>(&self, f: impl FnOnce(&Catalogo) -> T) -> T {
        f(&ler(&self.catalogo))
    }

    /// Porta antiga do plugin, só para reconhecer um registro de agente que ainda aponta para lá.
    pub fn porta_plugin(&self) -> u16 {
        self.cfg.porta_plugin.unwrap_or(PORTA_PLUGIN_PADRAO)
    }

    pub fn aprovacoes(&self) -> Arc<Aprovacoes> {
        self.aprovacoes.clone()
    }

    /// Atualiza a chave em memória após liberar os segredos ou trocar a senha.
    pub fn atualizar_chave(&self, nova: Chave) {
        *escrever(&self.chave) = Some(nova);
    }

    /// Esquece a chave em memória quando os segredos são travados.
    pub fn limpar_chave(&self) {
        *escrever(&self.chave) = None;
    }

    // -----------------------------------------------------------------------------------------
    // -----------------------------------------------------------------------------------------
    // Lista de tools e escolha do módulo nativo
    // -----------------------------------------------------------------------------------------

    /// Lista de tools do catálogo do app. Não consulta o Obsidian.
    async fn listar(&self, ctx: &ContextoChamada) -> Result<Value, ErroRpc> {
        Ok(self.lista_offline(ctx))
    }

    /// Decide o módulo nativo que responde. Sem nativo, a tool não existe no app.
    fn planejar(&self, forma: &Forma, tools: &[ToolCatalogo]) -> Result<Plano, String> {
        let nativos = ler(&self.nativos);
        if let Forma::Lote = forma {
            let mut escolhidos = Vec::with_capacity(tools.len());
            for tool in tools {
                match nativos.get(&tool.modulo) {
                    Some(nativo) => escolhidos.push(nativo.clone()),
                    None => {
                        return Err(format!("A tool {} não está disponível no app.", tool.id));
                    }
                }
            }
            return Ok(Plano::ServicoLote(escolhidos));
        }
        match nativos.get(&tools[0].modulo) {
            Some(nativo) => Ok(Plano::Servico(nativo.clone())),
            None => Err(format!(
                "A tool {} não está disponível no app.",
                tools[0].id
            )),
        }
    }

    fn lista_do_catalogo(&self) -> Value {
        let catalogo = ler(&self.catalogo);
        let descoberta = schemas_descoberta();
        let tools: Vec<Value> = descoberta
            .iter()
            .chain(catalogo.fixas())
            .map(|t| {
                let descricao = if t.descricao.is_empty() {
                    &t.resumo
                } else {
                    &t.descricao
                };
                json!({
                    "name": t.id,
                    "description": descricao,
                    "inputSchema": t.schema.clone().unwrap_or_else(|| json!({"type": "object"})),
                })
            })
            .collect();
        json!({ "tools": tools })
    }

    /// Lista guardada do agente, se houver, senão a do catálogo.
    fn lista_offline(&self, ctx: &ContextoChamada) -> Value {
        let guardada = travar(&self.listas).get(&ctx.cliente.agente).cloned();
        let mut lista = guardada.unwrap_or_else(|| self.lista_do_catalogo());
        if let Some(tools) = lista.get_mut("tools").and_then(Value::as_array_mut) {
            let mut extras = crate::modulos_opcionais::tools_expostas(&self.cfg.pasta_dados);
            tools.append(&mut extras);
        }
        lista
    }

    /// Tool de um módulo opcional instalado. `None` quando o id não é de módulo.
    async fn chamar_modulo_opcional(&self, tool: &str, argumentos: &Value) -> Option<Saida> {
        let pasta = self.cfg.pasta_dados.clone();
        let cofre = self.cfg.pasta_cofre.clone();
        let tool_id = tool.to_string();
        let args = argumentos.clone();
        let despacho = tokio::task::spawn_blocking(move || {
            crate::modulos_opcionais::executar_tool(
                &pasta,
                &cofre,
                &tool_id,
                args,
                &BTreeMap::new(),
            )
        })
        .await
        .ok()?;
        match despacho {
            Ok(crate::modulos_opcionais::Despacho::NaoEhModulo) => None,
            Ok(crate::modulos_opcionais::Despacho::Resposta(valor)) => Some(Saida {
                resultado: Ok(valor),
                tool: tool.to_string(),
                destino: DESTINO_SERVICO,
            }),
            Err(erro) => Some(Saida::erro(tool, erro.to_string(), DESTINO_SERVICO)),
        }
    }

    /// Busca a tool no catálogo; se não achar, recarrega o catálogo (se mudou) e tenta de novo.
    fn buscar_tool(&self, id: &str) -> Option<ToolCatalogo> {
        let achada = ler(&self.catalogo).obter(id).cloned();
        if achada.is_some() {
            return achada;
        }
        let mut catalogo = escrever(&self.catalogo);
        catalogo.recarregar_se_mudou();
        catalogo.obter(id).cloned()
    }

    /// Faz o tools/call e registra a chamada.
    async fn chamar(&self, ctx: &ContextoChamada, params: Value) -> Result<Value, ErroRpc> {
        let args_registrados = resumo_args_registro(&params);
        let inicio = Instant::now();
        let saida = self.processar(ctx, params).await;
        let duracao_ms = u64::try_from(inicio.elapsed().as_millis()).unwrap_or(u64::MAX);
        let (erro, bytes_resposta) = match &saida.resultado {
            Ok(valor) => {
                let erro = if valor.get("isError").and_then(Value::as_bool) == Some(true) {
                    Some(cortar(
                        &redigir_externo(&texto_do_resultado(valor)),
                        LIMITE_ERRO_REGISTRO,
                    ))
                } else {
                    None
                };
                let bytes = serde_json::to_string(valor).map(|t| t.len()).unwrap_or(0);
                (erro, bytes as u64)
            }
            Err(erro) => (
                Some(cortar(
                    &redigir_externo(&erro.mensagem),
                    LIMITE_ERRO_REGISTRO,
                )),
                0,
            ),
        };
        self.registro.registrar_com_args(
            Chamada {
                momento: Utc::now(),
                agente: Some(ctx.cliente.nome.clone()),
                sessao: Some(ctx.sessao_exibida().to_string()),
                tool: saida.tool,
                destino: saida.destino.to_string(),
                duracao_ms,
                erro,
                bytes_resposta,
            },
            args_registrados,
        );
        saida.resultado
    }

    /// Passos do tools/call, sem o registro.
    async fn processar(&self, ctx: &ContextoChamada, params: Value) -> Saida {
        // 1. Nome e argumentos.
        let Some(mut nome) = params
            .get("name")
            .and_then(Value::as_str)
            .map(str::to_string)
        else {
            return Saida {
                resultado: Err(ErroRpc {
                    codigo: -32602,
                    mensagem: "Falta o nome da tool.".into(),
                }),
                tool: "(sem nome)".into(),
                destino: DESTINO_PORTEIRO,
            };
        };
        let mut argumentos = params.get("arguments").cloned().unwrap_or(Value::Null);
        let eh_tools_run = nome == "tools_run";

        // 2. Página pedida.
        let mut pagina = match extrair_pagina(&mut argumentos) {
            Ok(p) => p,
            Err(mensagem) => return Saida::erro(&nome, mensagem, DESTINO_PORTEIRO),
        };
        if eh_tools_run {
            if let Some(args) = argumentos.get_mut("args").filter(|a| a.is_object()) {
                match extrair_pagina(args) {
                    Ok(p) => pagina = pagina.max(p),
                    Err(mensagem) => return Saida::erro(&nome, mensagem, DESTINO_PORTEIRO),
                }
            }
        }

        // 2b. Nomes expostos em inglês (search, find, get_section) viram as tools internas do
        // catálogo, com os parâmetros em português; nomes e parâmetros antigos passam iguais.
        if eh_tools_run {
            traduzir_tools_run(&mut argumentos);
        } else {
            let (interno, traduzidos) = traduzir(&nome, argumentos);
            nome = interno;
            argumentos = traduzidos;
        }

        // 3. Alvos.
        let forma;
        let mut alvos: Vec<String> = Vec::new();
        if eh_tools_run {
            let calls = argumentos
                .get("calls")
                .and_then(Value::as_array)
                .filter(|c| !c.is_empty());
            if let Some(calls) = calls {
                forma = Forma::Lote;
                for item in calls {
                    match item.get("id").and_then(Value::as_str) {
                        Some(id) => alvos.push(id.to_string()),
                        None => {
                            return Saida::erro(
                                &nome,
                                "Cada item de \"calls\" precisa de \"id\".".into(),
                                DESTINO_PORTEIRO,
                            )
                        }
                    }
                }
            } else if let Some(id) = argumentos.get("id").and_then(Value::as_str) {
                forma = Forma::Simples;
                alvos.push(id.to_string());
            } else {
                return Saida::erro(
                    &nome,
                    "tools_run precisa de \"id\" ou de \"calls\".".into(),
                    DESTINO_PORTEIRO,
                );
            }
        } else {
            forma = Forma::Direta;
            alvos.push(nome.clone());
        }

        // 3b. tools_find e tools_describe são respondidas aqui mesmo, com o catálogo do app, para
        // funcionarem com o Obsidian fechado.
        if !matches!(forma, Forma::Lote) && crate::indice_tools::responde_nativo(&alvos[0]) {
            let args = args_do_alvo(&forma, &argumentos);
            let alvo = alvos[0].clone();
            let id_evento = id_curto();
            let inicio_evento = Instant::now();
            let evento_inicio = construir_evento_tool(
                &id_evento,
                FaseToolMcp::Inicio,
                ctx,
                &alvo,
                None,
                &args,
                None,
                None,
            );
            self.emitir_evento_tool(evento_inicio.clone());
            escrever(&self.catalogo).recarregar_se_mudou();
            let (texto, erro) = self.com_catalogo(|c| {
                if alvo == "tools_find" {
                    crate::indice_tools::buscar(c, &args)
                } else {
                    crate::indice_tools::descrever(c, &args)
                }
            });
            let duracao = u64::try_from(inicio_evento.elapsed().as_millis()).unwrap_or(u64::MAX);
            self.emitir_evento_tool(EventoToolMcp {
                fase: FaseToolMcp::Fim,
                sucesso: Some(!erro),
                duracao_ms: Some(duracao),
                ..evento_inicio
            });
            return Saida {
                resultado: Ok(resultado_texto(texto, erro)),
                tool: alvo,
                destino: DESTINO_PORTEIRO,
            };
        }

        // 4. Conferência no catálogo e troca das obsoletas.
        let mut avisos: Vec<String> = Vec::new();
        let mut tools: Vec<ToolCatalogo> = Vec::with_capacity(alvos.len());
        for (indice, alvo) in alvos.iter_mut().enumerate() {
            let Some(tool) = self.buscar_tool(alvo) else {
                if !matches!(forma, Forma::Lote) {
                    let args = args_do_alvo(&forma, &argumentos);
                    if let Some(saida) = self.chamar_modulo_opcional(alvo, &args).await {
                        return saida;
                    }
                }
                let mensagem = self.com_catalogo(|c| {
                    if c.esta_oculta(alvo) {
                        format!(
                            "A tool {alvo} foi removida: o log da conversa é criado e atualizado automaticamente pelo app, sem tool."
                        )
                    } else {
                        let sugestoes = sugerir(alvo, c, 3);
                        if sugestoes.is_empty() {
                            format!(
                                "A tool \"{alvo}\" não existe. Procure o id certo com search (tools: true)."
                            )
                        } else {
                            format!(
                                "A tool \"{alvo}\" não existe. Você quis dizer: {}? Confira com search (tools: true).",
                                sugestoes.join(", ")
                            )
                        }
                    }
                });
                let registro = nome_registro(&forma, &nome, std::slice::from_ref(alvo));
                return Saida::erro(&registro, mensagem, DESTINO_PORTEIRO);
            };
            let Some(substituta) = tool.substituta.clone() else {
                tools.push(tool);
                continue;
            };
            avisos.push(format!(
                "Aviso: a tool {alvo} está obsoleta; use {substituta} (mesmos argumentos)."
            ));
            match forma {
                Forma::Direta => nome = substituta.clone(),
                Forma::Simples => argumentos["id"] = Value::String(substituta.clone()),
                Forma::Lote => {
                    argumentos["calls"][indice]["id"] = Value::String(substituta.clone())
                }
            }
            // Usa o schema e o módulo da substituta, se ela estiver no catálogo.
            tools.push(self.buscar_tool(&substituta).unwrap_or(tool));
            *alvo = substituta;
        }
        let tool_registro = nome_registro(&forma, &nome, &alvos);

        // 5. Normalização dos argumentos.
        let normalizado = match forma {
            Forma::Direta => normalizar_args(Some(argumentos.take()), tools[0].schema.as_ref())
                .map(|r| argumentos = r.args),
            Forma::Simples => {
                normalizar_args(argumentos.get("args").cloned(), tools[0].schema.as_ref())
                    .map(|r| argumentos["args"] = r.args)
            }
            Forma::Lote => {
                let mut resultado = Ok(());
                for (indice, tool) in tools.iter().enumerate() {
                    let item = &mut argumentos["calls"][indice];
                    match normalizar_args(item.get("args").cloned(), tool.schema.as_ref()) {
                        Ok(r) => item["args"] = r.args,
                        Err(mensagem) => {
                            resultado = Err(mensagem);
                            break;
                        }
                    }
                }
                resultado
            }
        };
        if let Err(mensagem) = normalizado {
            return Saida::erro(&tool_registro, mensagem, DESTINO_PORTEIRO);
        }

        // 6. Políticas.
        for (indice, alvo) in alvos.iter().enumerate() {
            let efetivos = match forma {
                Forma::Direta => argumentos.clone(),
                Forma::Simples => argumentos["args"].clone(),
                Forma::Lote => argumentos["calls"][indice]["args"].clone(),
            };
            let projeto = projeto_dos_args(&efetivos);
            let regra = ler(&self.politicas)
                .avaliar(alvo, projeto.as_deref())
                .cloned();
            let Some(regra) = regra else {
                continue;
            };
            match regra.acao {
                Acao::Permitir => {}
                Acao::Negar => {
                    let nome_regra = regra.descricao.clone().unwrap_or_else(|| regra.id.clone());
                    let mensagem =
                        format!("A política \"{nome_regra}\" não permite a tool {alvo}.");
                    return Saida::erro(&tool_registro, mensagem, DESTINO_POLITICA);
                }
                Acao::Aprovar => {
                    let resumo = serde_json::to_string(&efetivos).unwrap_or_default();
                    let pedido = PedidoAprovacao {
                        id: id_curto(),
                        tool: alvo.clone(),
                        agente: ctx.cliente.nome.clone(),
                        sessao: ctx.sessao_exibida().to_string(),
                        projeto,
                        resumo_args: cortar(&redigir_externo(&resumo), LIMITE_RESUMO_ARGS),
                        criado_em: Utc::now().to_rfc3339(),
                    };
                    let espera = self.cfg.espera_aprovacao;
                    match self.aprovacoes.pedir(pedido, espera).await {
                        DecisaoAprovacao::Aprovado => {}
                        DecisaoAprovacao::Recusado => {
                            let mensagem = format!("O usuário recusou a tool {alvo}.");
                            return Saida::erro(&tool_registro, mensagem, DESTINO_POLITICA);
                        }
                        DecisaoAprovacao::Expirado => {
                            let mensagem = format!(
                                "Sem resposta em {} s: a tool {alvo} não foi executada.",
                                espera.as_secs_f64()
                            );
                            return Saida::erro(&tool_registro, mensagem, DESTINO_POLITICA);
                        }
                    }
                }
            }
        }

        // 7. Módulo nativo que responde.
        let modulo = tools[0].modulo.clone();
        let plano = match self.planejar(&forma, &tools) {
            Ok(plano) => plano,
            Err(mensagem) => return Saida::erro(&tool_registro, mensagem, DESTINO_PORTEIRO),
        };
        let destino = plano.destino();

        // 8. Página guardada de uma resposta grande.
        let limite = self.limite_resposta();
        let chave = chave_de_cache(ctx.sessao_exibida(), &nome, &argumentos);
        if pagina >= 2 {
            let guardada = travar(&self.paginas).pagina(&chave, pagina);
            if let Some((texto, total)) = guardada {
                let resultado = resposta_de_pagina(&texto, pagina, total, limite, false);
                return Saida {
                    resultado: Ok(com_avisos(resultado, &avisos)),
                    tool: tool_registro,
                    destino,
                };
            }
        }

        // 9. Resposta pelo módulo nativo do app.
        let id_evento = id_curto();
        let inicio_evento = Instant::now();
        let args_evento = args_do_alvo(&forma, &argumentos);
        let tool_evento = if matches!(forma, Forma::Lote) {
            tool_registro.as_str()
        } else {
            alvos[0].as_str()
        };
        let evento_inicio = construir_evento_tool(
            &id_evento,
            FaseToolMcp::Inicio,
            ctx,
            tool_evento,
            Some(modulo.as_str()),
            &args_evento,
            None,
            None,
        );
        self.emitir_evento_tool(evento_inicio.clone());

        let (resultado, destino) = match plano {
            Plano::Servico(nativo) => {
                let args = args_do_alvo(&forma, &argumentos);
                let ctx_nativo = contexto_nativo(ctx, &args);
                (
                    nativo
                        .chamar_com_contexto(&ctx_nativo, &alvos[0], args)
                        .await,
                    DESTINO_SERVICO,
                )
            }
            Plano::ServicoLote(nativos) => (
                responder_lote(ctx, &nativos, &alvos, &argumentos).await,
                DESTINO_SERVICO,
            ),
        };

        let erro_chamada = resultado.get("isError").and_then(Value::as_bool) == Some(true);
        let duracao = u64::try_from(inicio_evento.elapsed().as_millis()).unwrap_or(u64::MAX);
        self.emitir_evento_tool(EventoToolMcp {
            fase: FaseToolMcp::Fim,
            sucesso: Some(!erro_chamada),
            duracao_ms: Some(duracao),
            ..evento_inicio
        });

        // 10. Limite de tamanho.
        let texto = texto_do_resultado(&resultado);
        let resultado = if texto.chars().count() > limite {
            let paginas = dividir_em_paginas(&texto, limite);
            let total = paginas.len();
            let escolhida = paginas.get(pagina - 1).cloned().unwrap_or_default();
            travar(&self.paginas).guardar(chave, paginas);
            let erro_original = resultado.get("isError").and_then(Value::as_bool) == Some(true);
            resposta_de_pagina(&escolhida, pagina, total, limite, erro_original)
        } else {
            resultado
        };

        // 11. Avisos de obsoleta.
        Saida {
            resultado: Ok(com_avisos(resultado, &avisos)),
            tool: tool_registro,
            destino,
        }
    }
}

// ---------------------------------------------------------------------------------------------
// Ajudantes do tools/call
// ---------------------------------------------------------------------------------------------

const DESTINO_PORTEIRO: &str = "porteiro";
const DESTINO_POLITICA: &str = "politica";
const DESTINO_SERVICO: &str = "servico";

/// Quem responde a chamada.
enum Plano {
    /// O módulo nativo do alvo.
    Servico(Arc<dyn ModuloNativo>),
    /// Os módulos nativos de cada item do lote, na ordem dos itens.
    ServicoLote(Vec<Arc<dyn ModuloNativo>>),
}

impl Plano {
    /// Destino registrado do caminho escolhido.
    fn destino(&self) -> &'static str {
        match self {
            Plano::Servico(_) | Plano::ServicoLote(_) => DESTINO_SERVICO,
        }
    }
}

/// Contexto de quem chamou e projeto dos argumentos para módulos nativos.
fn contexto_nativo(ctx: &ContextoChamada, args: &Value) -> ContextoChamadaNativa {
    ContextoChamadaNativa {
        agente: ctx.cliente.nome.clone(),
        sessao: ctx.sessao_exibida().to_string(),
        projeto: projeto_dos_args(args),
    }
}

/// Traduz o alvo do tools_run ("id" e "args", ou cada item de "calls") para a tool interna.
fn traduzir_tools_run(argumentos: &mut Value) {
    let traduzir_item = |item: &mut Value| {
        let Some(id) = item.get("id").and_then(Value::as_str).map(str::to_string) else {
            return;
        };
        let tinha_args = item.get("args").is_some();
        let args = item.get("args").cloned().unwrap_or(Value::Null);
        let (interno, traduzidos) = traduzir(&id, args);
        if interno == id && !tinha_args {
            return;
        }
        item["id"] = Value::String(interno);
        item["args"] = traduzidos;
    };
    if let Some(calls) = argumentos.get_mut("calls").and_then(Value::as_array_mut) {
        for item in calls.iter_mut().filter(|i| i.is_object()) {
            traduzir_item(item);
        }
    } else if argumentos.is_object() {
        traduzir_item(argumentos);
    }
}

/// Argumentos efetivos do alvo de uma chamada direta ou simples, já normalizados.
fn args_do_alvo(forma: &Forma, argumentos: &Value) -> Value {
    match forma {
        Forma::Simples => argumentos.get("args").cloned().unwrap_or_else(|| json!({})),
        Forma::Direta | Forma::Lote => argumentos.clone(),
    }
}

/// Responde um lote pelos módulos nativos: uma seção por item, cortada se for longa.
/// O resultado só é erro se todos os itens falharem.
async fn responder_lote(
    ctx: &ContextoChamada,
    nativos: &[Arc<dyn ModuloNativo>],
    alvos: &[String],
    argumentos: &Value,
) -> Value {
    let total = alvos.len();
    let mut secoes = Vec::with_capacity(total);
    let mut falhas = 0;
    for (indice, (nativo, alvo)) in nativos.iter().zip(alvos).enumerate() {
        let args = argumentos["calls"][indice]
            .get("args")
            .cloned()
            .unwrap_or_else(|| json!({}));
        let ctx_nativo = contexto_nativo(ctx, &args);
        let resultado = nativo.chamar_com_contexto(&ctx_nativo, alvo, args).await;
        let erro = resultado.get("isError").and_then(Value::as_bool) == Some(true);
        if erro {
            falhas += 1;
        }
        let texto = texto_do_resultado(&resultado);
        let quantidade = texto.chars().count();
        let corpo = if quantidade > LIMITE_ITEM_LOTE {
            format!(
                "{}\n[... {} characters omitted; call the tool alone for the full answer ...]",
                cortar(&texto, LIMITE_ITEM_LOTE),
                quantidade - LIMITE_ITEM_LOTE
            )
        } else {
            texto
        };
        let estado = if erro { "error" } else { "ok" };
        secoes.push(format!(
            "[{}/{total}] {alvo} -> {estado}\n{corpo}",
            indice + 1
        ));
    }
    resultado_texto(secoes.join("\n\n"), total > 0 && falhas == total)
}

/// Como a tool foi chamada.
enum Forma {
    /// Chamada direta pelo nome.
    Direta,
    /// tools_run com "id".
    Simples,
    /// tools_run com "calls".
    Lote,
}

/// Resultado do tools/call e o que vai para o registro.
struct Saida {
    resultado: Result<Value, ErroRpc>,
    tool: String,
    destino: &'static str,
}

impl Saida {
    fn erro(tool: &str, mensagem: String, destino: &'static str) -> Saida {
        Saida {
            resultado: Ok(resultado_texto(mensagem, true)),
            tool: tool.to_string(),
            destino,
        }
    }
}

/// Nome registrado: o alvo, ou "tools_run (lote: ...)" para lotes.
fn nome_registro(forma: &Forma, nome: &str, alvos: &[String]) -> String {
    match forma {
        Forma::Direta => nome.to_string(),
        Forma::Simples => alvos.first().cloned().unwrap_or_default(),
        Forma::Lote => cortar(
            &format!("tools_run (lote: {})", alvos.join(", ")),
            LIMITE_TOOL_REGISTRO,
        ),
    }
}

/// Id curto (8 caracteres hexadecimais) para pedidos de aprovação.
fn id_curto() -> String {
    cortar(&uuid::Uuid::new_v4().simple().to_string(), 8)
}

/// Classifica a tool MCP em uma das categorias exibidas pela pílula flutuante e pelas Configurações.
pub fn classificar_tool_mcp(tool: &str, modulo: Option<&str>) -> CategoriaToolMcp {
    if tool.starts_with("kanban_") || modulo == Some("ai-kanban") {
        return CategoriaToolMcp::Kanban;
    }
    if matches!(
        tool,
        "search"
            | "find"
            | "get_section"
            | "read_table"
            | "list_files"
            | "list_folders"
            | "list_tags"
            | "recent_notes"
            | "get_note"
            | "tools_find"
            | "tools_describe"
    ) || tool.starts_with("code_")
        || matches!(modulo, Some("ai-vault-search" | "ai-ecosystem-codigo"))
    {
        return CategoriaToolMcp::Busca;
    }
    if matches!(
        tool,
        "propor_edicao_nota"
            | "read_note"
            | "edit_note"
            | "write_note"
            | "create_note_from_template"
            | "list_templates"
            | "get_template_schema"
            | "preview_template"
            | "create_template"
    ) || tool.starts_with("sticky_")
        || tool.starts_with("focus_task_")
        || matches!(
            modulo,
            Some("ai-ecosystem-notas" | "ai-templates" | "ai-ecosystem-sticky")
        )
    {
        return CategoriaToolMcp::Notas;
    }
    if tool.starts_with("script_")
        || matches!(
            tool,
            "ecosystem_run_script" | "run_ai_script" | "list_ai_scripts" | "get_script_schema"
        )
        || modulo == Some("ai-ecosystem-scripts")
    {
        return CategoriaToolMcp::Scripts;
    }
    if tool == "http_request" || modulo == Some("ai-environment-keys") {
        return CategoriaToolMcp::Api;
    }
    CategoriaToolMcp::Outro
}

fn str_nao_vazia(args: &Value, chave: &str) -> Option<String> {
    args.get(chave)
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_string)
}

fn decodificar_componente_uri(bruto: &str) -> String {
    let mut saida = Vec::with_capacity(bruto.len());
    let bytes = bruto.as_bytes();
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'%' && i + 2 < bytes.len() {
            if let Ok(hex_str) = std::str::from_utf8(&bytes[i + 1..i + 3]) {
                if let Ok(val) = u8::from_str_radix(hex_str, 16) {
                    saida.push(val);
                    i += 3;
                    continue;
                }
            }
        }
        if bytes[i] == b'+' {
            saida.push(b' ');
        } else {
            saida.push(bytes[i]);
        }
        i += 1;
    }
    String::from_utf8_lossy(&saida).into_owned()
}

fn extrair_link_coluna(link: &str) -> (Option<String>, Option<String>) {
    let limpo = link.trim();
    if limpo.is_empty() {
        return (None, None);
    }
    let alvo = if let Some((_, query)) = limpo.split_once('?') {
        query
            .split('&')
            .find_map(|par| par.strip_prefix("file="))
            .map(decodificar_componente_uri)
            .unwrap_or_else(|| limpo.to_string())
    } else {
        limpo.to_string()
    };
    if let Some((quadro, col)) = alvo.split_once('#') {
        let q = quadro.trim();
        let c = col.trim();
        (
            (!q.is_empty()).then(|| {
                if q.to_ascii_lowercase().ends_with(".md") {
                    q.to_string()
                } else {
                    format!("{q}.md")
                }
            }),
            (!c.is_empty()).then(|| c.to_string()),
        )
    } else {
        (Some(alvo), None)
    }
}

fn extrair_detalhes_evento(
    tool: &str,
    categoria: CategoriaToolMcp,
    args: &Value,
) -> (
    Option<String>,
    Option<String>,
    Option<String>,
    Option<String>,
) {
    let resumo_seguro = |texto: String| -> Option<String> {
        let limpo = redigir_externo(texto.trim());
        (!limpo.is_empty()).then(|| cortar(&limpo, 100))
    };

    match categoria {
        CategoriaToolMcp::Kanban => {
            let mut caminho_quadro = str_nao_vazia(args, "board_path");
            let mut coluna =
                str_nao_vazia(args, "column").or_else(|| str_nao_vazia(args, "status"));
            if let Some(link) = str_nao_vazia(args, "link") {
                let (q, c) = extrair_link_coluna(&link);
                if caminho_quadro.is_none() {
                    caminho_quadro = q;
                }
                if coluna.is_none() {
                    coluna = c;
                }
            }
            let caminho_ticket = str_nao_vazia(args, "ticket_path")
                .or_else(|| str_nao_vazia(args, "source_path"))
                .or_else(|| str_nao_vazia(args, "title"));
            let resumo = caminho_ticket
                .clone()
                .or_else(|| coluna.clone())
                .or_else(|| caminho_quadro.clone())
                .and_then(resumo_seguro);
            (resumo, caminho_quadro, caminho_ticket, coluna)
        }
        CategoriaToolMcp::Busca => {
            let texto = str_nao_vazia(args, "q")
                .or_else(|| str_nao_vazia(args, "query"))
                .or_else(|| str_nao_vazia(args, "pattern"))
                .or_else(|| str_nao_vazia(args, "path"))
                .or_else(|| str_nao_vazia(args, "id"))
                .or_else(|| {
                    args.get("terms")
                        .and_then(Value::as_array)
                        .map(|arr| {
                            arr.iter()
                                .filter_map(Value::as_str)
                                .collect::<Vec<_>>()
                                .join(" ")
                        })
                        .filter(|s| !s.trim().is_empty())
                });
            (texto.and_then(resumo_seguro), None, None, None)
        }
        CategoriaToolMcp::Notas => {
            let texto = str_nao_vazia(args, "path")
                .or_else(|| str_nao_vazia(args, "caminho"))
                .or_else(|| str_nao_vazia(args, "template_id"))
                .or_else(|| str_nao_vazia(args, "template"))
                .or_else(|| str_nao_vazia(args, "note"));
            (texto.and_then(resumo_seguro), None, None, None)
        }
        CategoriaToolMcp::Scripts => {
            let texto = str_nao_vazia(args, "path")
                .or_else(|| str_nao_vazia(args, "script_id"))
                .or_else(|| Some(tool.to_string()));
            (texto.and_then(resumo_seguro), None, None, None)
        }
        CategoriaToolMcp::Api => {
            let texto = if tool == "http_request" {
                let metodo = str_nao_vazia(args, "method").unwrap_or_else(|| "GET".to_string());
                let host = str_nao_vazia(args, "url")
                    .and_then(|u| {
                        u.split("://")
                            .nth(1)
                            .and_then(|resto| resto.split(['/', '?', '#']).next())
                            .map(str::to_string)
                    })
                    .unwrap_or_else(|| "API".to_string());
                Some(format!("{metodo} {host}"))
            } else {
                Some(tool.to_string())
            };
            (texto.and_then(resumo_seguro), None, None, None)
        }
        CategoriaToolMcp::Outro => (Some(tool.to_string()), None, None, None),
    }
}

#[allow(clippy::too_many_arguments)]
fn construir_evento_tool(
    id: &str,
    fase: FaseToolMcp,
    ctx: &ContextoChamada,
    tool: &str,
    modulo: Option<&str>,
    args: &Value,
    sucesso: Option<bool>,
    duracao_ms: Option<u64>,
) -> EventoToolMcp {
    let categoria = classificar_tool_mcp(tool, modulo);
    let (resumo, caminho_quadro, caminho_ticket, coluna) =
        extrair_detalhes_evento(tool, categoria, args);
    EventoToolMcp {
        id: id.to_string(),
        fase,
        agente: ctx.cliente.nome.clone(),
        agente_id: ctx.cliente.agente.clone(),
        sessao: ctx.sessao_exibida().to_string(),
        tool: tool.to_string(),
        modulo: modulo.map(str::to_string),
        categoria,
        resumo,
        caminho_quadro,
        caminho_ticket,
        coluna,
        sucesso,
        duracao_ms,
    }
}

/// Resultado com uma página: o texto mais o aviso, ou erro se a página não existe.
fn resposta_de_pagina(
    texto: &str,
    pagina: usize,
    total: usize,
    limite: usize,
    erro: bool,
) -> Value {
    if texto.is_empty() {
        return resultado_texto(
            format!("A página {pagina} não existe: a resposta tem {total} páginas."),
            true,
        );
    }
    resultado_texto(
        format!("{texto}{}", aviso_de_pagina(pagina, total, limite)),
        erro,
    )
}

/// Põe os avisos de obsoleta no começo do primeiro item de texto.
fn com_avisos(mut resultado: Value, avisos: &[String]) -> Value {
    if avisos.is_empty() {
        return resultado;
    }
    let prefixo = format!("{}\n\n", avisos.join("\n"));
    let Some(conteudo) = resultado.get_mut("content").and_then(Value::as_array_mut) else {
        if let Some(objeto) = resultado.as_object_mut() {
            objeto.insert(
                "content".to_string(),
                json!([{"type": "text", "text": prefixo}]),
            );
        }
        return resultado;
    };
    let item = conteudo
        .iter_mut()
        .find(|item| item.get("type").and_then(Value::as_str) == Some("text"));
    match item {
        Some(item) => {
            let atual = item.get("text").and_then(Value::as_str).unwrap_or_default();
            item["text"] = Value::String(format!("{prefixo}{atual}"));
        }
        None => conteudo.insert(0, json!({"type": "text", "text": prefixo})),
    }
    resultado
}

// ---------------------------------------------------------------------------------------------
// Despachante
// ---------------------------------------------------------------------------------------------

impl Despachante for Porteiro {
    fn instrucoes<'a>(&'a self, _ctx: &'a ContextoChamada) -> Futuro<'a, Option<String>> {
        Box::pin(async { None })
    }

    fn listar_tools<'a>(&'a self, ctx: &'a ContextoChamada) -> Futuro<'a, Result<Value, ErroRpc>> {
        Box::pin(async move {
            let lista = self.listar(ctx).await?;
            let padrao: Vec<ToolCatalogo> =
                self.com_catalogo(|c| c.padrao().into_iter().cloned().collect());
            Ok(lista_exposta_com(&lista, &padrao))
        })
    }

    fn chamar_tool<'a>(
        &'a self,
        ctx: &'a ContextoChamada,
        params: Value,
    ) -> Futuro<'a, Result<Value, ErroRpc>> {
        Box::pin(self.chamar(ctx, params))
    }

    fn encerrar_sessao<'a>(&'a self, ctx: &'a ContextoChamada) -> Futuro<'a, ()> {
        Box::pin(async move {
            // Os módulos nativos são avisados fora do lock, com o id da sessão como o Inspector mostra.
            let nativos: Vec<Arc<dyn ModuloNativo>> =
                ler(&self.nativos).values().cloned().collect();
            for nativo in nativos {
                nativo.sessao_encerrada(ctx.sessao_exibida());
            }
        })
    }
}

#[cfg(test)]
mod testes {
    use super::*;

    #[test]
    fn resumo_args_registro_mascara_corta_e_ignora_nulos() {
        let sem_args = serde_json::json!({ "name": "search" });
        assert_eq!(resumo_args_registro(&sem_args), None);
        let nulos = serde_json::json!({ "name": "search", "arguments": null });
        assert_eq!(resumo_args_registro(&nulos), None);

        let curtos = serde_json::json!({ "name": "search", "arguments": { "termos": ["a"] } });
        assert_eq!(
            resumo_args_registro(&curtos).as_deref(),
            Some("{\"termos\":[\"a\"]}")
        );

        let longos = serde_json::json!({ "name": "x", "arguments": { "texto": "é".repeat(2000) } });
        let resumo = resumo_args_registro(&longos).unwrap();
        assert_eq!(resumo.chars().count(), LIMITE_ARGS_REGISTRO);
    }

    fn pedido(id: &str) -> PedidoAprovacao {
        PedidoAprovacao {
            id: id.to_string(),
            tool: "git_push".to_string(),
            agente: "Claude Code".to_string(),
            sessao: "s1".to_string(),
            projeto: None,
            resumo_args: "{}".to_string(),
            criado_em: Utc::now().to_rfc3339(),
        }
    }

    #[tokio::test]
    async fn aprovacao_expira_e_sai_da_lista() {
        let aprovacoes = Aprovacoes::nova();
        let decisao = aprovacoes
            .pedir(pedido("a1"), Duration::from_millis(50))
            .await;
        assert_eq!(decisao, DecisaoAprovacao::Expirado);
        assert!(aprovacoes.pendentes().is_empty());
        assert!(!aprovacoes.decidir("a1", true));
    }

    #[tokio::test]
    async fn aviso_que_recusa_na_hora() {
        let aprovacoes = Aprovacoes::nova();
        let copia = aprovacoes.clone();
        aprovacoes.definir_aviso(Arc::new(move |p: PedidoAprovacao| {
            assert!(copia.decidir(&p.id, false));
        }));
        let decisao = aprovacoes.pedir(pedido("a2"), Duration::from_secs(5)).await;
        assert_eq!(decisao, DecisaoAprovacao::Recusado);
        assert!(aprovacoes.pendentes().is_empty());
    }

    #[tokio::test]
    async fn recusar_todas_recusa_os_pendentes() {
        let aprovacoes = Aprovacoes::nova();
        let espera = Duration::from_secs(30);
        let primeiro = tokio::spawn({
            let aprovacoes = aprovacoes.clone();
            async move { aprovacoes.pedir(pedido("r1"), espera).await }
        });
        let segundo = tokio::spawn({
            let aprovacoes = aprovacoes.clone();
            async move { aprovacoes.pedir(pedido("r2"), espera).await }
        });
        let limite = Instant::now() + Duration::from_secs(5);
        while aprovacoes.pendentes().len() < 2 {
            assert!(Instant::now() < limite, "os pedidos não apareceram");
            tokio::time::sleep(Duration::from_millis(5)).await;
        }

        assert_eq!(aprovacoes.recusar_todas(), 2);

        assert!(aprovacoes.pendentes().is_empty());
        assert!(!aprovacoes.decidir("r1", true));
        assert!(!aprovacoes.decidir("r2", true));
        assert_eq!(primeiro.await.unwrap(), DecisaoAprovacao::Recusado);
        assert_eq!(segundo.await.unwrap(), DecisaoAprovacao::Recusado);
        assert!(aprovacoes.pendentes().is_empty());
    }

    #[test]
    fn avisos_vao_no_comeco_do_primeiro_texto() {
        let resultado = resultado_texto("corpo".to_string(), false);
        let com = com_avisos(resultado, &["Aviso: a".to_string(), "Aviso: b".to_string()]);
        assert_eq!(texto_do_resultado(&com), "Aviso: a\nAviso: b\n\ncorpo");
    }

    #[test]
    fn lote_e_cortado_no_registro() {
        let alvos: Vec<String> = (0..100).map(|i| format!("tool_{i}")).collect();
        let nome = nome_registro(&Forma::Lote, "tools_run", &alvos);
        assert!(nome.starts_with("tools_run (lote: tool_0, tool_1"));
        assert_eq!(nome.chars().count(), LIMITE_TOOL_REGISTRO);
    }

    #[test]
    fn classifica_tools_mcp_e_extrai_detalhes_kanban_sem_segredos() {
        assert_eq!(
            classificar_tool_mcp("search", Some("ai-vault-search")),
            CategoriaToolMcp::Busca
        );
        assert_eq!(
            classificar_tool_mcp("propor_edicao_nota", Some("ai-ecosystem-notas")),
            CategoriaToolMcp::Notas
        );
        assert_eq!(
            classificar_tool_mcp("sticky_create", Some("ai-ecosystem-sticky")),
            CategoriaToolMcp::Notas
        );
        assert_eq!(
            classificar_tool_mcp("focus_task_list", None),
            CategoriaToolMcp::Notas
        );
        assert_eq!(
            classificar_tool_mcp("kanban_get_column", Some("ai-kanban")),
            CategoriaToolMcp::Kanban
        );
        assert_eq!(
            classificar_tool_mcp("http_request", Some("ai-environment-keys")),
            CategoriaToolMcp::Api
        );
        assert_eq!(
            classificar_tool_mcp("ecosystem_run_script", Some("ai-ecosystem-scripts")),
            CategoriaToolMcp::Scripts
        );

        let (resumo, quadro, ticket, coluna) = extrair_detalhes_evento(
            "kanban_get_column",
            CategoriaToolMcp::Kanban,
            &json!({
                "link": "obsidian://open?vault=Cofre&file=Projetos%2FBoard%23Em%20Desenvolvimento"
            }),
        );
        assert_eq!(quadro.as_deref(), Some("Projetos/Board.md"));
        assert_eq!(coluna.as_deref(), Some("Em Desenvolvimento"));
        assert_eq!(ticket, None);
        assert_eq!(resumo.as_deref(), Some("Em Desenvolvimento"));

        let (api_resumo, _, _, _) = extrair_detalhes_evento(
            "http_request",
            CategoriaToolMcp::Api,
            &json!({
                "method": "POST",
                "url": "https://api.exemplo.com/v1/issues?token=segredo",
                "headers": { "Authorization": "Bearer supersecreto" }
            }),
        );
        assert_eq!(api_resumo.as_deref(), Some("POST api.exemplo.com"));
    }
}
