//! Implementação do módulo nativo `ai-kanban` (`ModuloNativo`), estado, sombra e despacho de tools.

use std::path::Path;
use std::sync::{Arc, Mutex, PoisonError};

use ai_ecosystem_core::catalogo::ToolCatalogo;
use ai_ecosystem_core::config::{Config, ConfigKanban};
use ai_ecosystem_core::contrato::resultado_texto;
use ai_ecosystem_core::erros::Resultado;
use ai_ecosystem_core::mcp::Futuro;
use ai_ecosystem_core::nativos::{ContextoChamadaNativa, ContextoModulo, ModuloNativo};
use ai_ecosystem_core::rotas::Destino;
use serde_json::{json, Value};

use crate::cofre::CofreNotas;
use crate::configuracao::ConfiguracaoKanban;
use crate::ferramentas;
use crate::servico::ServicoKanban;
use crate::skills::FonteDeSkills;
use crate::ticket::Agora;
use crate::MODULO;

/// Módulo nativo de quadros e tickets Kanban (`ai-kanban`).
pub struct ModuloKanban {
    ctx: ContextoModulo,
    rota: Mutex<Destino>,
    ultimo_erro: Mutex<Option<String>>,
    /// AIE-208: um único `CofreNotas` por módulo aberto, para que o índice de arquivos guardado nele
    /// sirva a todas as ações (cada comando antes abria um cofre novo e varria o disco inteiro).
    cofre: Arc<CofreNotas>,
}

impl ModuloKanban {
    /// Abre o módulo usando o contexto fornecido pelo núcleo.
    pub fn abrir(ctx: &ContextoModulo) -> Resultado<Arc<Self>> {
        let (_, erro_cfg) = carregar_config_kanban(&ctx.pasta_dados);
        Ok(Arc::new(Self {
            ctx: ctx.clone(),
            rota: Mutex::new(Destino::Servico),
            ultimo_erro: Mutex::new(erro_cfg),
            cofre: Arc::new(CofreNotas::abrir(ctx.pasta_cofre.clone())),
        }))
    }

    fn construir_servico(&self) -> (Arc<ServicoKanban>, Option<String>) {
        let (cfg_app, erro_cfg) = carregar_config_kanban(&self.ctx.pasta_dados);
        let configuracao = ConfiguracaoKanban::carregar(&self.ctx.pasta_cofre, &cfg_app);
        let mut servico = ServicoKanban::novo(Arc::clone(&self.cofre), configuracao)
            .com_fonte_de_skills(FonteDeSkills::do_sistema(Some(
                self.ctx.pasta_cofre.clone(),
            )));

        if let Some(executor) = self.ctx.servicos.executor() {
            servico = servico.com_executor(executor);
        }

        (Arc::new(servico), erro_cfg)
    }

    /// Serviço montado com a configuração atual, para os comandos da interface do app.
    pub fn servico_para_interface(&self) -> (Arc<ServicoKanban>, Option<String>) {
        self.construir_servico()
    }

    /// Rota atual do módulo (plugin, sombra ou serviço).
    pub fn rota_atual(&self) -> Destino {
        *self.rota.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn registrar_erro(&self, msg: Option<String>) {
        let mut guarda = self
            .ultimo_erro
            .lock()
            .unwrap_or_else(PoisonError::into_inner);
        *guarda = msg;
    }

    async fn executar_chamada(&self, agente: &str, tool: &str, args: Value) -> Value {
        let ctx_clone = self.ctx.clone();
        let cofre = Arc::clone(&self.cofre);
        let construido = tokio::task::spawn_blocking(move || {
            let (cfg_app, erro_cfg) = carregar_config_kanban(&ctx_clone.pasta_dados);
            let configuracao = ConfiguracaoKanban::carregar(&ctx_clone.pasta_cofre, &cfg_app);
            let mut servico = ServicoKanban::novo(cofre, configuracao).com_fonte_de_skills(
                FonteDeSkills::do_sistema(Some(ctx_clone.pasta_cofre.clone())),
            );
            if let Some(executor) = ctx_clone.servicos.executor() {
                servico = servico.com_executor(executor);
            }
            (Arc::new(servico), erro_cfg)
        })
        .await;

        let (servico, erro_cfg) = match construido {
            Ok(par) => par,
            Err(e) => {
                let msg = format!("Falha interna ao preparar serviço Kanban: {e}");
                self.registrar_erro(Some(msg.clone()));
                return resultado_texto(format!("Error: {msg}"), true);
            }
        };

        if let Some(erro) = erro_cfg {
            self.registrar_erro(Some(erro));
        }

        let agora = Agora::agora();
        match ferramentas::executar(servico, tool, args, agente, &agora).await {
            Ok(texto) => resultado_texto(texto, false),
            Err(msg) => {
                self.registrar_erro(Some(msg.clone()));
                resultado_texto(format!("Error: {msg}"), true)
            }
        }
    }
}

impl ModuloNativo for ModuloKanban {
    fn modulo(&self) -> &str {
        MODULO
    }

    fn tools(&self) -> Vec<ToolCatalogo> {
        ferramentas::catalogo()
    }

    fn chamar<'a>(&'a self, tool: &'a str, args: Value) -> Futuro<'a, Value> {
        Box::pin(async move { self.executar_chamada("", tool, args).await })
    }

    fn chamar_com_contexto<'a>(
        &'a self,
        ctx: &'a ContextoChamadaNativa,
        tool: &'a str,
        args: Value,
    ) -> Futuro<'a, Value> {
        Box::pin(async move { self.executar_chamada(&ctx.agente, tool, args).await })
    }

    fn estado(&self) -> Value {
        let rota = *self.rota.lock().unwrap_or_else(PoisonError::into_inner);
        let (servico, erro_cfg) = self.construir_servico();
        let quadros = servico.listar_quadros().len();
        let ultimo_erro = self
            .ultimo_erro
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .clone()
            .or(erro_cfg);

        json!({
            "rota": nome_rota(rota),
            "quadros": quadros,
            "tools": ferramentas::catalogo().len(),
            "ultimo_erro": ultimo_erro,
        })
    }

    fn tools_assumidas(&self) -> bool {
        true
    }

    fn oculta_tools_do_plugin(&self) -> bool {
        false
    }

    fn rota_mudou(&self, destino: Destino) {
        let mut guarda = self.rota.lock().unwrap_or_else(PoisonError::into_inner);
        *guarda = destino;
    }

    fn comparar_na_sombra(&self, tool: &str) -> bool {
        tool != "kanban_get_ticket"
    }
}

fn carregar_config_kanban(pasta_dados: &Path) -> (ConfigKanban, Option<String>) {
    match Config::carregar(pasta_dados) {
        Ok(Some(cfg)) => (cfg.kanban, None),
        Ok(None) => (ConfigKanban::default(), None),
        Err(err) => (ConfigKanban::default(), Some(err.to_string())),
    }
}

fn nome_rota(destino: Destino) -> &'static str {
    match destino {
        Destino::Plugin => "plugin",
        Destino::Sombra => "sombra",
        Destino::Servico => "servico",
    }
}
