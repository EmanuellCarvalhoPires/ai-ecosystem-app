//! Implementação do módulo nativo `ai-ecosystem-scripts` (`ModuloNativo`), rotas, estado e Inspector.

use std::path::Path;
use std::sync::{Arc, Mutex, OnceLock, PoisonError};
use std::thread;
use std::time::Instant;

use ai_ecosystem_core::catalogo::ToolCatalogo;
use ai_ecosystem_core::compartilhado::ServicosCompartilhados;
use ai_ecosystem_core::config::{Config, ConfigScripts};
use ai_ecosystem_core::erros::Resultado;
use ai_ecosystem_core::mcp::Futuro;
use ai_ecosystem_core::nativos::{ContextoModulo, ModuloNativo};
use ai_ecosystem_core::rotas::Destino;
use ai_ecosystem_core::uso::Chamada;
use chrono::{SecondsFormat, Utc};
use serde_json::{json, Map, Value};

use crate::declarados::ScriptListado;
use crate::importacao;
use crate::interpretador::{self, AmbienteBusca};
use crate::linguagem::Linguagem;
use crate::observador::ObservadorScripts;
use crate::servico::ServicoScripts;
use crate::skills::{self, RelatorioSkills};
use crate::tools;
use crate::{MODULO, MODULO_AI_SCRIPTS, TOOL_LISTAR};

struct EstadoInterno {
    rota: Destino,
    ultima_sincronizacao: Option<String>,
    ultimo_relatorio: RelatorioSkills,
    ultimo_erro: Option<String>,
}

/// Módulo nativo de scripts, skills e perfil Sobre mim (`ai-ecosystem-scripts`).
pub struct ModuloScripts {
    ctx: ContextoModulo,
    config_efetiva: ConfigScripts,
    importado_do_plugin: bool,
    servico: Arc<ServicoScripts>,
    estado: Arc<Mutex<EstadoInterno>>,
    observador: Mutex<Option<ObservadorScripts>>,
    transicao: Mutex<()>,
    interpretadores_cache: OnceLock<Value>,
}

impl ModuloScripts {
    /// Abre o módulo carregando a configuração de `pasta_dados` e aplicando a importação em memória do plugin.
    pub fn abrir(ctx: &ContextoModulo) -> Resultado<Arc<Self>> {
        let (config_bruta, erro_cfg) = carregar_config_scripts(&ctx.pasta_dados);
        let (config_efetiva, importado_do_plugin) =
            importacao::efetiva(&config_bruta, &ctx.pasta_cofre);

        let servicos_cofre = Arc::clone(&ctx.servicos);
        let servico = Arc::new(ServicoScripts::novo(
            ctx.pasta_cofre.clone(),
            config_efetiva.clone(),
            Arc::new(move || servicos_cofre.cofre()),
        ));

        Ok(Arc::new(Self {
            ctx: ctx.clone(),
            config_efetiva,
            importado_do_plugin,
            servico,
            estado: Arc::new(Mutex::new(EstadoInterno {
                rota: Destino::Servico,
                ultima_sincronizacao: None,
                ultimo_relatorio: RelatorioSkills::default(),
                ultimo_erro: erro_cfg,
            })),
            observador: Mutex::new(None),
            transicao: Mutex::new(()),
            interpretadores_cache: OnceLock::new(),
        }))
    }

    /// Executa uma sincronização imediata de skills em thread própria e devolve o relatório.
    pub fn sincronizar_agora(&self) -> RelatorioSkills {
        let pasta_cofre = self.ctx.pasta_cofre.clone();
        let servico = Arc::clone(&self.servico);
        let servicos = Arc::clone(&self.ctx.servicos);
        let estado = Arc::clone(&self.estado);

        match thread::Builder::new()
            .name("ai-scripts-sync".to_string())
            .spawn(move || executar_rodada_skills(&pasta_cofre, &servico, &servicos, &estado))
        {
            Ok(handle) => handle.join().unwrap_or_default(),
            Err(e) => {
                self.registrar_erro(format!("Falha ao iniciar thread de sincronização: {e}"));
                RelatorioSkills::default()
            }
        }
    }

    /// Como `sincronizar_agora`, mas sem esperar: a rodada roda numa thread solta e o relatório
    /// fica no estado do módulo, como o das rodadas do observador.
    fn sincronizar_em_segundo_plano(&self) {
        let pasta_cofre = self.ctx.pasta_cofre.clone();
        let servico = Arc::clone(&self.servico);
        let servicos = Arc::clone(&self.ctx.servicos);
        let estado = Arc::clone(&self.estado);

        if let Err(e) = thread::Builder::new()
            .name("ai-scripts-sync-inicial".to_string())
            .spawn(move || {
                let _ = executar_rodada_skills(&pasta_cofre, &servico, &servicos, &estado);
            })
        {
            self.registrar_erro(format!("Falha ao iniciar thread de sincronização: {e}"));
        }
    }

    /// Lista os scripts disponíveis no cofre segundo a configuração efetiva.
    pub fn listar_scripts(&self) -> Vec<ScriptListado> {
        self.servico.listar()
    }

    /// Devolve a configuração efetiva em uso pelo módulo.
    pub fn configuracao_efetiva(&self) -> ConfigScripts {
        self.config_efetiva.clone()
    }

    fn registrar_erro(&self, msg: impl Into<String>) {
        let mut guarda = self.estado.lock().unwrap_or_else(PoisonError::into_inner);
        guarda.ultimo_erro = Some(msg.into());
    }

    fn parar_observador(&self) {
        let antigo = {
            let mut guarda = self
                .observador
                .lock()
                .unwrap_or_else(PoisonError::into_inner);
            guarda.take()
        };
        if let Some(obs) = antigo {
            obs.parar();
        }
    }

    fn observando(&self) -> bool {
        let guarda = self
            .observador
            .lock()
            .unwrap_or_else(PoisonError::into_inner);
        guarda.as_ref().is_some_and(ObservadorScripts::ativo)
    }

    fn subir_rota(&self, destino: Destino) {
        self.parar_observador();

        {
            let mut guarda = self.estado.lock().unwrap_or_else(PoisonError::into_inner);
            guarda.rota = destino;
        }

        if destino != Destino::Servico {
            return;
        }

        if self.config_efetiva.skills_automaticas {
            // A primeira sincronização das skills varre o cofre inteiro: roda em segundo plano
            // para o destravar do app não esperar por ela.
            self.sincronizar_em_segundo_plano();
        } else {
            self.servico.invalidar_declarados();
        }

        let pasta_cofre = self.ctx.pasta_cofre.clone();
        let servico = Arc::clone(&self.servico);
        let servicos = Arc::clone(&self.ctx.servicos);
        let estado = Arc::clone(&self.estado);
        let skills_automaticas = self.config_efetiva.skills_automaticas;

        let resultado_obs = ObservadorScripts::iniciar(
            self.ctx.pasta_cofre.clone(),
            self.config_efetiva.debounce_segundos,
            Box::new(move || {
                if skills_automaticas {
                    let _ = executar_rodada_skills(&pasta_cofre, &servico, &servicos, &estado);
                } else {
                    servico.invalidar_declarados();
                }
            }),
        );

        match resultado_obs {
            Ok(obs) => {
                let mut guarda = self
                    .observador
                    .lock()
                    .unwrap_or_else(PoisonError::into_inner);
                *guarda = Some(obs);
            }
            Err(erro) => {
                self.registrar_erro(erro);
            }
        }
    }
}

impl Drop for ModuloScripts {
    fn drop(&mut self) {
        let _transicao = self
            .transicao
            .lock()
            .unwrap_or_else(PoisonError::into_inner);
        self.parar_observador();
    }
}

impl ModuloNativo for ModuloScripts {
    fn modulo(&self) -> &str {
        MODULO
    }

    fn tools(&self) -> Vec<ToolCatalogo> {
        tools::definicoes()
    }

    fn tools_assumidas(&self) -> bool {
        true
    }

    fn oculta_tools_do_plugin(&self) -> bool {
        false
    }

    fn modulos_do_plugin_ocultos(&self) -> Vec<String> {
        vec![MODULO_AI_SCRIPTS.to_string()]
    }

    fn chamar<'a>(&'a self, tool: &'a str, args: Value) -> Futuro<'a, Value> {
        Box::pin(async move { self.servico.chamar(tool, args).await })
    }

    fn comparar_na_sombra(&self, tool: &str) -> bool {
        tool == TOOL_LISTAR
    }

    fn estado(&self) -> Value {
        let (rota, ultima_sincronizacao, ultimo_relatorio, ultimo_erro) = {
            let guarda = self.estado.lock().unwrap_or_else(PoisonError::into_inner);
            (
                guarda.rota,
                guarda.ultima_sincronizacao.clone(),
                guarda.ultimo_relatorio.clone(),
                guarda.ultimo_erro.clone(),
            )
        };

        let observando = self.observando();
        let scripts_qtd = self.servico.listar().len();
        let skills_ativas = skills::planejar(&self.ctx.pasta_cofre).skills.len();
        let interpretadores = self
            .interpretadores_cache
            .get_or_init(|| descobrir_interpretadores(&self.ctx.pasta_cofre, &self.config_efetiva))
            .clone();

        json!({
            "modulo": MODULO,
            "rota": nome_rota(rota),
            "restricoes_ligadas": self.config_efetiva.restricoes_ligadas,
            "pastas_permitidas": self.config_efetiva.pastas_permitidas,
            "timeout_maximo_segundos": self.config_efetiva.timeout_maximo_segundos,
            "importado_do_plugin": self.importado_do_plugin,
            "scripts": scripts_qtd,
            "skills_ativas": skills_ativas,
            "observando": observando,
            "ultima_sincronizacao": ultima_sincronizacao,
            "ultimo_relatorio": {
                "mudancas": ultimo_relatorio.mudancas,
                "erros": ultimo_relatorio.erros,
            },
            "ultimo_erro": ultimo_erro,
            "interpretadores": interpretadores,
        })
    }

    fn rota_mudou(&self, destino: Destino) {
        let _transicao = self
            .transicao
            .lock()
            .unwrap_or_else(PoisonError::into_inner);
        let rota_atual = {
            let guarda = self.estado.lock().unwrap_or_else(PoisonError::into_inner);
            guarda.rota
        };
        let obs_ativo = self.observando();

        let precisa_mudar = match destino {
            Destino::Plugin | Destino::Sombra => rota_atual != destino || obs_ativo,
            Destino::Servico => rota_atual != Destino::Servico || !obs_ativo,
        };

        if !precisa_mudar {
            return;
        }

        self.subir_rota(destino);
    }
}

fn executar_rodada_skills(
    pasta_cofre: &Path,
    servico: &ServicoScripts,
    servicos: &ServicosCompartilhados,
    estado: &Mutex<EstadoSincronizacaoAlias>,
) -> RelatorioSkills {
    let inicio = Instant::now();
    let relatorio = skills::sincronizar(pasta_cofre, false);
    let duracao_ms = inicio.elapsed().as_millis() as u64;

    servico.invalidar_declarados();

    let agora_rfc = Utc::now().to_rfc3339_opts(SecondsFormat::Secs, true);
    let erro_relatorio = if relatorio.erros.is_empty() {
        None
    } else {
        Some(relatorio.erros.join("; "))
    };

    if let Some(reg) = servicos.registro() {
        reg.registrar(Chamada {
            momento: Utc::now(),
            agente: None,
            sessao: None,
            tool: "scripts:skills".to_string(),
            destino: "servico".to_string(),
            duracao_ms,
            erro: erro_relatorio.clone(),
            bytes_resposta: 0,
        });
    }

    {
        let mut guarda = estado.lock().unwrap_or_else(PoisonError::into_inner);
        guarda.ultima_sincronizacao = Some(agora_rfc);
        guarda.ultimo_relatorio = relatorio.clone();
        if let Some(ref msg) = erro_relatorio {
            guarda.ultimo_erro = Some(msg.clone());
        }
    }

    relatorio
}

type EstadoSincronizacaoAlias = EstadoInterno;

fn descobrir_interpretadores(pasta_cofre: &Path, config: &ConfigScripts) -> Value {
    let amb = AmbienteBusca::do_processo();
    let existe_fn = |p: &Path| p.exists();
    let mut mapa = Map::new();

    for lang in [
        Linguagem::Python,
        Linguagem::Node,
        Linguagem::Bash,
        Linguagem::Powershell,
    ] {
        let id = lang.id();
        let sobrescrita = config.interpretadores.get(id).map(String::as_str);
        let valor = match interpretador::resolver(
            lang,
            pasta_cofre,
            pasta_cofre,
            sobrescrita,
            &amb,
            &existe_fn,
        ) {
            Ok(interp) => Value::String(interp.comando.to_string_lossy().into_owned()),
            Err(_) => Value::Null,
        };
        mapa.insert(id.to_string(), valor);
    }

    Value::Object(mapa)
}

fn carregar_config_scripts(pasta_dados: &Path) -> (ConfigScripts, Option<String>) {
    match Config::carregar(pasta_dados) {
        Ok(Some(cfg)) => (cfg.scripts, None),
        Ok(None) => (ConfigScripts::default(), None),
        Err(err) => (ConfigScripts::default(), Some(err.to_string())),
    }
}

fn nome_rota(destino: Destino) -> &'static str {
    match destino {
        Destino::Plugin => "plugin",
        Destino::Sombra => "sombra",
        Destino::Servico => "servico",
    }
}
