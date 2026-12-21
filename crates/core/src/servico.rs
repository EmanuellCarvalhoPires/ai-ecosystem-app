//! Ciclo de vida do serviço: configurar, destravar, travar e encerrar.

use std::path::{Path, PathBuf};
use std::sync::{Arc, RwLock, RwLockReadGuard, RwLockWriteGuard};

use chrono::Utc;
use serde::Serialize;

use crate::catalogo::nome_do_modulo;
use crate::clientes::{derivar_chave, Autenticador, Chave, ClienteResumo, Clientes};
use crate::compartilhado::ServicosCompartilhados;
use crate::config::{
    self, Config, ConfigAnimacoes, ConfigKanban, ConfigLogs, ConfigScripts, ConfigSticky,
    ConfigTemplates, RETENCAO_PADRAO_DIAS,
};
use crate::descoberta::{self, ArquivoDescoberta};
use crate::erros::{ErroNucleo, Resultado};
use crate::integracao::{self, SaudeAgente, TipoAgente};
use crate::integracao_codex;
use crate::mcp::Despachante;
use crate::modulos_opcionais::{CapacidadesCore, HostModulos};
use crate::nativos::{
    ContextoModulo, EstadoModuloNativo, FabricaModulo, ModuloNativo, PastasProjeto,
};
use crate::pastas::{ARQUIVO_CLIENTES, ARQUIVO_USO, PASTA_BACKUPS};
use crate::porteiro::{
    Aprovacoes, AvisoToolMcp, ConfigPorteiro, Porteiro, ESPERA_APROVACAO_PADRAO,
};
use crate::registro::RegistroUso;
use crate::senha;
use crate::servidor::Servidor;
use crate::uso::BancoUso;
use zeroize::Zeroizing;

/// Estado que a interface e a bandeja mostram.
#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
pub struct EstadoServico {
    /// Se já existe uma configuração salva.
    pub configurado: bool,
    /// Se o serviço do app está aberto (porta ativa, cofre acessível).
    pub destravado: bool,
    /// Se o cofre de segredos do Environment Keys está liberado com a senha.
    pub segredos_destravados: bool,
    /// Se há código de recuperação inicial aguardando confirmação explícita do usuário.
    pub codigo_pendente: bool,
    /// Porta em uso (destravado) ou porta da configuração (travado), se houver.
    pub porta: Option<u16>,
    /// Pasta do cofre configurada, se houver.
    pub pasta_cofre: Option<String>,
}

/// Estado interno: travado, ou destravado com servidor, registro, porteiro, clientes, chave
/// opcional dos segredos e módulos nativos.
enum Estado {
    Travado,
    Destravado {
        servidor: Servidor,
        registro: RegistroUso,
        porteiro: Arc<Porteiro>,
        clientes: Arc<RwLock<Clientes>>,
        chave: Option<Chave>,
        /// Módulos nativos abertos nesta sessão.
        nativos: Vec<Arc<dyn ModuloNativo>>,
        /// Módulos nativos que falharam ao abrir: (módulo, erro).
        falhas_nativos: Vec<(String, String)>,
        /// Serviços compartilhados entregues aos módulos nesta sessão.
        servicos: Arc<ServicosCompartilhados>,
    },
}

/// Função que recupera e recifra um cofre de módulo nativo usando o código de recuperação.
pub type Recuperador = Arc<dyn Fn(&Path, &str, &Chave) -> Resultado<()> + Send + Sync>;

/// O serviço do app. Use dentro de um tokio::sync::Mutex.
pub struct Servico {
    pasta_dados: PathBuf,
    config: Option<Config>,
    estado: Estado,
    aprovacoes: Arc<Aprovacoes>,
    fabricas: Vec<Arc<dyn FabricaModulo>>,
    recuperador: Option<Recuperador>,
    aviso_tool_mcp: std::sync::Mutex<Option<AvisoToolMcp>>,
    capacidades_modulos: Arc<CapacidadesCore>,
    host_modulos: Arc<HostModulos>,
}

fn ler<T>(trava: &RwLock<T>) -> RwLockReadGuard<'_, T> {
    trava.read().unwrap_or_else(|e| e.into_inner())
}

fn escrever<T>(trava: &RwLock<T>) -> RwLockWriteGuard<'_, T> {
    trava.write().unwrap_or_else(|e| e.into_inner())
}

/// Pastas de projeto em vigor para a configuração dada.
fn pastas_projeto_de(config: &Config, aplicado_agora: bool) -> PastasProjeto {
    let efetivas = config.pastas_projeto_efetivas();
    PastasProjeto {
        automatico: config.pastas_projeto.is_none(),
        pastas: efetivas.iter().map(|p| p.display().to_string()).collect(),
        pasta_mae: config
            .pasta_cofre
            .parent()
            .filter(|p| !p.as_os_str().is_empty())
            .map(|p| p.display().to_string()),
        situacoes: efetivas
            .iter()
            .map(|p| config::inspecionar_pasta_projeto(p))
            .collect(),
        aplicado_agora,
    }
}

/// Abre os módulos nativos de cada fábrica. A abertura pode demorar (lê o cofre e bancos), então
/// roda fora do runtime, com uma thread por fábrica: o tempo total é o do módulo mais lento, e a
/// ordem dos módulos e das falhas segue a das fábricas. Falha de um módulo (inclusive pânico)
/// não impede os outros nem o destravar.
async fn abrir_nativos(
    fabricas: Vec<Arc<dyn FabricaModulo>>,
    ctx: ContextoModulo,
) -> (Vec<Arc<dyn ModuloNativo>>, Vec<(String, String)>) {
    if fabricas.is_empty() {
        return (Vec::new(), Vec::new());
    }
    let modulos: Vec<String> = fabricas.iter().map(|f| f.modulo().to_string()).collect();
    let juncao = tokio::task::spawn_blocking(move || {
        let mut nativos: Vec<Arc<dyn ModuloNativo>> = Vec::new();
        let mut falhas: Vec<(String, String)> = Vec::new();
        let resultados: Vec<Result<Arc<dyn ModuloNativo>, String>> = std::thread::scope(|escopo| {
            let ctx = &ctx;
            let tarefas: Vec<_> = fabricas
                .iter()
                .map(|fabrica| {
                    escopo.spawn(move || fabrica.abrir(ctx).map_err(|erro| erro.to_string()))
                })
                .collect();
            tarefas
                .into_iter()
                .map(|tarefa| {
                    tarefa.join().unwrap_or_else(|_| {
                        Err("a abertura do módulo falhou de forma inesperada".to_string())
                    })
                })
                .collect()
        });
        for (fabrica, resultado) in fabricas.iter().zip(resultados) {
            match resultado {
                Ok(nativo) => nativos.push(nativo),
                Err(erro) => falhas.push((fabrica.modulo().to_string(), erro)),
            }
        }
        (nativos, falhas)
    })
    .await;
    match juncao {
        Ok(resultado) => resultado,
        Err(erro) => {
            let falhas = modulos
                .into_iter()
                .map(|modulo| {
                    (
                        modulo,
                        format!("A abertura do módulo foi interrompida: {erro}"),
                    )
                })
                .collect();
            (Vec::new(), falhas)
        }
    }
}

impl Servico {
    /// Carrega a configuração (se houver) e apaga um servico.json que tenha sobrado de uma execução anterior.
    pub fn novo(pasta_dados: PathBuf) -> Resultado<Self> {
        Self::com_fabricas(pasta_dados, Vec::new())
    }

    /// Como `novo`, mas com as fábricas dos módulos nativos que se abrem a cada destravar.
    pub fn com_fabricas(
        pasta_dados: PathBuf,
        fabricas: Vec<Arc<dyn FabricaModulo>>,
    ) -> Resultado<Self> {
        let config = Config::carregar(&pasta_dados)?;
        descoberta::apagar(&pasta_dados)?;
        let capacidades_modulos = CapacidadesCore::nova();
        let host_modulos = Arc::new(HostModulos::com_capacidades_core(
            pasta_dados.clone(),
            capacidades_modulos.clone(),
        ));
        if let Some(cfg) = &config {
            host_modulos.definir_cofre(Some(cfg.pasta_cofre.clone()));
        }
        Ok(Self {
            pasta_dados,
            config,
            estado: Estado::Travado,
            aprovacoes: Aprovacoes::nova(),
            fabricas,
            recuperador: None,
            aviso_tool_mcp: std::sync::Mutex::new(None),
            capacidades_modulos,
            host_modulos,
        })
    }

    /// Host persistente compartilhado para módulos opcionais.
    pub fn host_modulos(&self) -> Arc<HostModulos> {
        self.host_modulos.clone()
    }

    /// Adaptador de capacidades do Core injetado no [`HostModulos`].
    pub fn capacidades_modulos(&self) -> Arc<CapacidadesCore> {
        self.capacidades_modulos.clone()
    }

    /// Define quem recebe eventos em tempo real de início e conclusão das tools MCP.
    pub fn definir_aviso_tool_mcp(&self, aviso: Option<AvisoToolMcp>) {
        {
            let mut guarda = self
                .aviso_tool_mcp
                .lock()
                .unwrap_or_else(|e| e.into_inner());
            *guarda = aviso.clone();
        }
        if let Estado::Destravado { porteiro, .. } = &self.estado {
            porteiro.definir_aviso_tool(aviso);
        }
    }

    /// Define o recuperador usado na redefinição de senha pelo código de recuperação.
    pub fn definir_recuperador(&mut self, recuperador: Recuperador) {
        self.recuperador = Some(recuperador);
    }

    /// Estado de cada módulo nativo (uma linha por fábrica). Travado: nenhum aberto, sem erro.
    pub fn estado_nativos(&self) -> Vec<EstadoModuloNativo> {
        self.fabricas
            .iter()
            .map(|fabrica| {
                let modulo = fabrica.modulo().to_string();
                let (nativo, erro) = match &self.estado {
                    Estado::Destravado {
                        nativos,
                        falhas_nativos,
                        ..
                    } => (
                        nativos.iter().find(|n| n.modulo() == modulo),
                        falhas_nativos
                            .iter()
                            .find(|(id, _)| *id == modulo)
                            .map(|(_, erro)| erro.clone()),
                    ),
                    Estado::Travado => (None, None),
                };
                EstadoModuloNativo {
                    nome: nome_do_modulo(&modulo),
                    aberto: nativo.is_some(),
                    erro,
                    detalhe: nativo.map_or_else(|| serde_json::json!({}), |n| n.estado()),
                    modulo,
                }
            })
            .collect()
    }

    /// Pastas de projeto em vigor e se vêm do modo automático.
    pub fn pastas_projeto(&self) -> Resultado<PastasProjeto> {
        let config = self.config.as_ref().ok_or(ErroNucleo::NaoConfigurado)?;
        let aplicado_agora = matches!(self.estado, Estado::Destravado { .. });
        Ok(pastas_projeto_de(config, aplicado_agora))
    }

    /// Grava as pastas de projeto no config.json (None: automático). Com o app destravado, aplica
    /// na hora aos módulos em execução, sem precisar destravar de novo.
    pub fn definir_pastas_projeto(
        &mut self,
        pastas: Option<Vec<PathBuf>>,
    ) -> Resultado<PastasProjeto> {
        let mut nova = self.config.clone().ok_or(ErroNucleo::NaoConfigurado)?;
        nova.pastas_projeto = pastas;
        nova.salvar(&self.pasta_dados)?;
        let efetivas = nova.pastas_projeto_efetivas();
        let aplicado_agora = if let Estado::Destravado { servicos, .. } = &self.estado {
            servicos.definir_pastas_projeto(efetivas);
            true
        } else {
            false
        };
        let estado = pastas_projeto_de(&nova, aplicado_agora);
        self.config = Some(nova);
        Ok(estado)
    }

    /// Recalcula as pastas de projeto efetivas (no automático, redescobre repositórios `.git` no
    /// disco) e aplica imediatamente aos módulos em execução quando o app está destravado.
    pub fn aplicar_pastas_projeto_agora(&self) -> Resultado<PastasProjeto> {
        let config = self.config.as_ref().ok_or(ErroNucleo::NaoConfigurado)?;
        let efetivas = config.pastas_projeto_efetivas();
        let aplicado_agora = if let Estado::Destravado { servicos, .. } = &self.estado {
            servicos.definir_pastas_projeto(efetivas);
            true
        } else {
            false
        };
        Ok(pastas_projeto_de(config, aplicado_agora))
    }

    /// Pastas do computador indexadas para a busca (AIE-9), na ordem configurada.
    pub fn pastas_indexadas(&self) -> Resultado<Vec<PathBuf>> {
        let config = self.config.as_ref().ok_or(ErroNucleo::NaoConfigurado)?;
        Ok(config.pastas_indexadas.clone())
    }

    /// Acrescenta uma pasta indexada no config.json, depois de validar (caminho completo, pasta
    /// existente, fora do cofre e ainda não indexada). Devolve a lista gravada.
    pub fn adicionar_pasta_indexada(&mut self, caminho: &Path) -> Resultado<Vec<PathBuf>> {
        let mut nova = self.config.clone().ok_or(ErroNucleo::NaoConfigurado)?;
        let aceita =
            config::validar_pasta_indexada(caminho, &nova.pasta_cofre, &nova.pastas_indexadas)
                .map_err(ErroNucleo::PastaIndexada)?;
        nova.pastas_indexadas.push(aceita);
        nova.salvar(&self.pasta_dados)?;
        let lista = nova.pastas_indexadas.clone();
        self.config = Some(nova);
        Ok(lista)
    }

    /// Tira uma pasta indexada do config.json. Devolve a lista gravada.
    pub fn remover_pasta_indexada(&mut self, caminho: &Path) -> Resultado<Vec<PathBuf>> {
        let mut nova = self.config.clone().ok_or(ErroNucleo::NaoConfigurado)?;
        nova.pastas_indexadas = config::sem_pasta_indexada(&nova.pastas_indexadas, caminho);
        nova.salvar(&self.pasta_dados)?;
        let lista = nova.pastas_indexadas.clone();
        self.config = Some(nova);
        Ok(lista)
    }

    /// Limite, em caracteres, do texto de uma resposta de tool antes de paginar.
    pub fn limite_resposta(&self) -> Resultado<usize> {
        let config = self.config.as_ref().ok_or(ErroNucleo::NaoConfigurado)?;
        Ok(config.limite_resposta)
    }

    /// Valida (piso `LIMITE_RESPOSTA_MINIMO`) e grava o limite de resposta no config.json (AIE-44).
    /// Com o app destravado, vale na hora: o porteiro (paginação `_pagina`) e os módulos nativos
    /// passam a usar o limite novo na próxima chamada, sem reiniciar o serviço.
    pub fn definir_limite_resposta(&mut self, limite: u64) -> Resultado<usize> {
        let limite = config::validar_limite_resposta(limite)?;
        let mut nova = self.config.clone().ok_or(ErroNucleo::NaoConfigurado)?;
        nova.limite_resposta = limite;
        nova.salvar(&self.pasta_dados)?;
        self.config = Some(nova);
        if let Estado::Destravado {
            porteiro, servicos, ..
        } = &self.estado
        {
            porteiro.definir_limite_resposta(limite);
            servicos.definir_limite_resposta(limite);
        }
        Ok(limite)
    }

    /// Configuração do sincronizador de logs salva no config.json.
    pub fn logs(&self) -> Resultado<ConfigLogs> {
        Ok(self
            .config
            .as_ref()
            .map(|c| c.logs.clone())
            .unwrap_or_default())
    }

    /// Grava a configuração do sincronizador de logs no config.json. Vale no próximo destravar.
    pub fn definir_logs(&mut self, logs: ConfigLogs) -> Resultado<ConfigLogs> {
        config::validar_config_logs(&logs).map_err(ErroNucleo::ConfiguracaoInvalida)?;
        let mut nova = self.config.clone().ok_or(ErroNucleo::NaoConfigurado)?;
        nova.logs = logs;
        nova.salvar(&self.pasta_dados)?;
        let gravada = nova.logs.clone();
        self.config = Some(nova);
        Ok(gravada)
    }

    /// Configuração do módulo de scripts salva no config.json.
    pub fn scripts(&self) -> Resultado<ConfigScripts> {
        Ok(self
            .config
            .as_ref()
            .map(|c| c.scripts.clone())
            .unwrap_or_default())
    }

    /// Grava a configuração do módulo de scripts no config.json. Vale no próximo destravar.
    pub fn definir_scripts(&mut self, scripts: ConfigScripts) -> Resultado<ConfigScripts> {
        config::validar_config_scripts(&scripts).map_err(ErroNucleo::ConfiguracaoInvalida)?;
        let mut nova = self.config.clone().ok_or(ErroNucleo::NaoConfigurado)?;
        nova.scripts = scripts;
        nova.salvar(&self.pasta_dados)?;
        let gravada = nova.scripts.clone();
        self.config = Some(nova);
        Ok(gravada)
    }

    /// Configuração do módulo Kanban salva no config.json.
    pub fn kanban(&self) -> Resultado<ConfigKanban> {
        Ok(self
            .config
            .as_ref()
            .map(|c| c.kanban.clone())
            .unwrap_or_default())
    }

    /// Grava a configuração do módulo Kanban no config.json. Vale no próximo destravar.
    pub fn definir_kanban(&mut self, kanban: ConfigKanban) -> Resultado<ConfigKanban> {
        config::validar_config_kanban(&kanban).map_err(ErroNucleo::ConfiguracaoInvalida)?;
        let mut nova = self.config.clone().ok_or(ErroNucleo::NaoConfigurado)?;
        nova.kanban = kanban;
        nova.salvar(&self.pasta_dados)?;
        let gravada = nova.kanban.clone();
        self.config = Some(nova);
        Ok(gravada)
    }

    /// Configuração do módulo de moldes salva no config.json.
    pub fn templates(&self) -> Resultado<ConfigTemplates> {
        Ok(self
            .config
            .as_ref()
            .map(|c| c.templates.clone())
            .unwrap_or_default())
    }

    /// Grava a configuração do módulo de moldes no config.json. Vale no próximo destravar.
    pub fn definir_templates(&mut self, templates: ConfigTemplates) -> Resultado<ConfigTemplates> {
        config::validar_config_templates(&templates).map_err(ErroNucleo::ConfiguracaoInvalida)?;
        let mut nova = self.config.clone().ok_or(ErroNucleo::NaoConfigurado)?;
        nova.templates = templates;
        nova.salvar(&self.pasta_dados)?;
        let gravada = nova.templates.clone();
        self.config = Some(nova);
        Ok(gravada)
    }

    /// Preferências de animações visuais salvas no config.json.
    pub fn animacoes(&self) -> Resultado<ConfigAnimacoes> {
        Ok(self
            .config
            .as_ref()
            .map(|c| c.animacoes.clone())
            .unwrap_or_default())
    }

    /// Grava as preferências de animações visuais no config.json.
    pub fn definir_animacoes(&mut self, animacoes: ConfigAnimacoes) -> Resultado<ConfigAnimacoes> {
        let mut nova = self.config.clone().ok_or(ErroNucleo::NaoConfigurado)?;
        nova.animacoes = animacoes;
        nova.salvar(&self.pasta_dados)?;
        let gravada = nova.animacoes.clone();
        self.config = Some(nova);
        Ok(gravada)
    }

    /// Ordem dos ícones da barra de módulos salva no config.json (vazia: ordem padrão).
    pub fn ordem_modulos(&self) -> Vec<String> {
        self.config
            .as_ref()
            .map(|c| c.ordem_modulos.clone())
            .unwrap_or_default()
    }

    /// Grava a ordem dos ícones da barra de módulos no config.json, já normalizada.
    pub fn definir_ordem_modulos(&mut self, ordem: Vec<String>) -> Resultado<Vec<String>> {
        let mut nova = self.config.clone().ok_or(ErroNucleo::NaoConfigurado)?;
        nova.ordem_modulos = config::normalizar_ordem_modulos(ordem);
        nova.salvar(&self.pasta_dados)?;
        let gravada = nova.ordem_modulos.clone();
        self.config = Some(nova);
        Ok(gravada)
    }

    /// Caminhos relativos padrão dentro do cofre (AIE-165 / LANC-6).
    pub fn caminhos_cofre(&self) -> Resultado<config::ConfigCaminhosCofre> {
        let config = self.config.as_ref().ok_or(ErroNucleo::NaoConfigurado)?;
        Ok(config.caminhos.clone())
    }

    /// Valida, grava os caminhos relativos do cofre e sincroniza `logs.raiz_projetos`,
    /// `scripts.perfil_pasta` e `scripts.perfil_moc` para os módulos refletirem a escolha.
    pub fn salvar_caminhos_cofre(
        &mut self,
        caminhos: config::ConfigCaminhosCofre,
    ) -> Resultado<config::ConfigCaminhosCofre> {
        let validados = caminhos
            .validar_e_normalizar()
            .map_err(ErroNucleo::PastaIndexada)?;
        let mut nova = self.config.clone().ok_or(ErroNucleo::NaoConfigurado)?;
        nova.logs.raiz_projetos = validados.projetos.clone();
        nova.scripts.perfil_pasta = validados.perfil_pasta.clone();
        nova.scripts.perfil_moc = validados.perfil_moc.clone();
        nova.caminhos = validados.clone();
        nova.salvar(&self.pasta_dados)?;
        self.config = Some(nova);
        Ok(validados)
    }

    /// Preferências de auto-update e modo desenvolvedor (LANC-10 / LANC-11).
    pub fn preferencias_sistema(&self) -> config::PreferenciasSistema {
        let env_dev = config::modo_desenvolvedor_no_ambiente();
        match &self.config {
            Some(c) => config::PreferenciasSistema {
                verificar_atualizacoes_ao_abrir: c.verificar_atualizacoes_ao_abrir,
                modo_desenvolvedor: c.modo_desenvolvedor || env_dev,
                modo_desenvolvedor_por_env: env_dev,
            },
            None => config::PreferenciasSistema {
                verificar_atualizacoes_ao_abrir: true,
                modo_desenvolvedor: env_dev,
                modo_desenvolvedor_por_env: env_dev,
            },
        }
    }

    /// Atualiza as preferências de auto-update e modo desenvolvedor no `config.json`.
    pub fn salvar_preferencias_sistema(
        &mut self,
        verificar_atualizacoes_ao_abrir: bool,
        modo_desenvolvedor: bool,
    ) -> Resultado<config::PreferenciasSistema> {
        let mut nova = self.config.clone().ok_or(ErroNucleo::NaoConfigurado)?;
        nova.verificar_atualizacoes_ao_abrir = verificar_atualizacoes_ao_abrir;
        nova.modo_desenvolvedor = modo_desenvolvedor;
        nova.salvar(&self.pasta_dados)?;
        self.config = Some(nova);
        Ok(self.preferencias_sistema())
    }

    /// Configuração do módulo Sticky Notes e Foco salva no config.json.
    pub fn sticky(&self) -> Resultado<ConfigSticky> {
        Ok(self
            .config
            .as_ref()
            .map(|c| c.sticky.clone())
            .unwrap_or_default())
    }

    /// Grava a configuração do módulo Sticky Notes e Foco no config.json.
    pub fn definir_sticky(&mut self, sticky: ConfigSticky) -> Resultado<ConfigSticky> {
        let mut nova = self.config.clone().ok_or(ErroNucleo::NaoConfigurado)?;
        nova.sticky = sticky;
        nova.salvar(&self.pasta_dados)?;
        let gravada = nova.sticky.clone();
        self.config = Some(nova);
        Ok(gravada)
    }

    /// Pasta de dados em uso.
    pub fn pasta_dados(&self) -> &Path {
        &self.pasta_dados
    }

    /// Caminho do banco de uso (uso.sqlite).
    pub fn caminho_banco(&self) -> PathBuf {
        self.pasta_dados.join(ARQUIVO_USO)
    }

    /// Configuração salva, se houver.
    pub fn config(&self) -> Option<&Config> {
        self.config.as_ref()
    }

    /// Aprovações pendentes; existem mesmo com o serviço travado.
    pub fn aprovacoes(&self) -> Arc<Aprovacoes> {
        self.aprovacoes.clone()
    }

    /// Se o serviço está destravado.
    pub fn esta_destravado(&self) -> bool {
        matches!(self.estado, Estado::Destravado { .. })
    }

    /// Se os segredos do Environment Keys estão liberados.
    pub fn segredos_destravados(&self) -> bool {
        matches!(self.estado, Estado::Destravado { chave: Some(_), .. })
    }

    /// Porteiro da sessão aberta.
    pub fn porteiro(&self) -> Resultado<Arc<Porteiro>> {
        match &self.estado {
            Estado::Destravado { porteiro, .. } => Ok(porteiro.clone()),
            Estado::Travado => Err(ErroNucleo::Travado),
        }
    }

    /// Serviços compartilhados da sessão aberta.
    pub fn servicos(&self) -> Option<Arc<ServicosCompartilhados>> {
        match &self.estado {
            Estado::Destravado { servicos, .. } => Some(servicos.clone()),
            Estado::Travado => None,
        }
    }

    /// Porta em que o serviço escuta, quando destravado.
    pub fn porta_servico(&self) -> Option<u16> {
        match &self.estado {
            Estado::Destravado { servidor, .. } => Some(servidor.porta()),
            Estado::Travado => None,
        }
    }

    /// Clientes da sessão aberta.
    fn clientes_abertos(&self) -> Resultado<&RwLock<Clientes>> {
        match &self.estado {
            Estado::Destravado { clientes, .. } => Ok(clientes.as_ref()),
            Estado::Travado => Err(ErroNucleo::Travado),
        }
    }

    /// Emite um token do app para o agente.
    pub fn emitir_token(&self, nome: &str, agente: &str) -> Resultado<String> {
        let clientes = self.clientes_abertos()?;
        escrever(clientes).emitir(nome, agente)
    }

    /// Remove o cliente do agente. Devolve se algo foi removido.
    pub fn remover_cliente(&self, agente: &str) -> Resultado<bool> {
        let clientes = self.clientes_abertos()?;
        escrever(clientes).remover_agente(agente)
    }

    /// Resumos dos clientes, sem segredos.
    pub fn clientes_resumo(&self) -> Resultado<Vec<ClienteResumo>> {
        let clientes = self.clientes_abertos()?;
        Ok(ler(clientes).resumos())
    }

    /// Porta do app e pasta de backups. Travado: erro.
    fn porta_e_backups(&self) -> Resultado<(u16, PathBuf)> {
        let porta_app = self.porta_servico().ok_or(ErroNucleo::Travado)?;
        Ok((porta_app, self.pasta_dados.join(PASTA_BACKUPS)))
    }

    /// Settings do Claude Code no cofre configurado.
    fn settings_do_cofre(&self) -> Resultado<PathBuf> {
        let config = self.config.as_ref().ok_or(ErroNucleo::NaoConfigurado)?;
        Ok(integracao::caminho_settings_cofre(&config.pasta_cofre))
    }

    /// Situação da integração de cada agente. Erro ao ler um arquivo vira o campo erro do item.
    pub fn saude_agentes(
        &self,
        pasta_pessoal: &Path,
        exe_hook: &Path,
    ) -> Resultado<Vec<SaudeAgente>> {
        let (porta_app, _) = self.porta_e_backups()?;
        let clientes = self.clientes_resumo()?;
        let mut saude = Vec::new();
        for tipo in TipoAgente::TODOS {
            let arquivo = integracao::caminho_config(tipo, pasta_pessoal);
            let (entradas, erro) = match integracao::listar_entradas(tipo, &arquivo, porta_app) {
                Ok(entradas) => (entradas, None),
                Err(e) => (Vec::new(), Some(e.to_string())),
            };
            let hook = match (tipo, self.config.as_ref()) {
                (TipoAgente::ClaudeCode, Some(config)) => Some(integracao::situacao_hook_claude(
                    &integracao::caminho_settings_cofre(&config.pasta_cofre),
                    exe_hook,
                )),
                (TipoAgente::Antigravity, _) => Some(integracao::situacao_hook_antigravity(
                    &integracao::caminho_hooks_antigravity(pasta_pessoal),
                    exe_hook,
                )),
                (TipoAgente::GrokBuild, _) => Some(integracao::situacao_hooks_grok(
                    &integracao::caminho_hooks_grok(pasta_pessoal),
                    exe_hook,
                )),
                (TipoAgente::Codex, _) => Some(integracao_codex::situacao_hooks_codex(
                    &integracao_codex::caminho_hooks_codex(pasta_pessoal),
                    exe_hook,
                )),
                _ => None,
            };
            saude.push(SaudeAgente {
                agente: tipo,
                nome: tipo.nome().to_string(),
                config: arquivo.display().to_string(),
                config_existe: arquivo.is_file(),
                entradas,
                hook,
                cliente: clientes.iter().find(|c| c.agente == tipo.id()).cloned(),
                erro,
            });
        }
        Ok(saude)
    }

    /// Aponta o registro do MCP do agente para o app, com um token novo do app.
    /// Devolve os nomes das entradas trocadas.
    pub fn apontar_agente(&self, tipo: TipoAgente, pasta_pessoal: &Path) -> Resultado<Vec<String>> {
        let (porta_app, backups) = self.porta_e_backups()?;
        let arquivo = integracao::caminho_config(tipo, pasta_pessoal);
        // Confere que o arquivo existente é um JSON válido antes de emitir um token novo.
        integracao::listar_entradas(tipo, &arquivo, porta_app)?;
        // Nenhum agente precisa de entrada prévia (LANC-4): o app cria a dele (`ai-ecosystem`) do zero
        // e o arquivo, se ainda não existir.
        let token_app = self.emitir_token(tipo.nome(), tipo.id())?;
        integracao::apontar_para_app(tipo, &arquivo, porta_app, &token_app, &backups)
    }

    /// Remove o registro do MCP do agente no app e esquece o cliente.
    pub fn desconectar_agente(
        &self,
        tipo: TipoAgente,
        pasta_pessoal: &Path,
    ) -> Resultado<Vec<String>> {
        let (porta_app, backups) = self.porta_e_backups()?;
        let arquivo = integracao::caminho_config(tipo, pasta_pessoal);
        let nomes = integracao::remover_registro_json(tipo, &arquivo, porta_app, &backups)?;
        self.remover_cliente(tipo.id())?;
        Ok(nomes)
    }

    /// Instala o hook nativo do agente (Claude Code: settings do cofre; Antigravity, Grok Build e
    /// Codex: o hooks.json de cada um).
    pub fn instalar_hook(
        &self,
        tipo: TipoAgente,
        pasta_pessoal: &Path,
        exe_hook: &Path,
    ) -> Resultado<()> {
        let (_, backups) = self.porta_e_backups()?;
        match tipo {
            TipoAgente::ClaudeCode => {
                let settings = self.settings_do_cofre()?;
                integracao::instalar_hook_claude(&settings, exe_hook, &backups)
            }
            TipoAgente::Antigravity => integracao::instalar_hook_antigravity(
                &integracao::caminho_hooks_antigravity(pasta_pessoal),
                exe_hook,
                &backups,
            ),
            TipoAgente::GrokBuild => integracao::instalar_hooks_grok(
                &integracao::caminho_hooks_grok(pasta_pessoal),
                exe_hook,
                &backups,
            ),
            TipoAgente::Codex => integracao_codex::instalar_hooks_codex(
                &integracao_codex::caminho_hooks_codex(pasta_pessoal),
                exe_hook,
                &backups,
            ),
        }
    }

    /// Remove o hook nativo do agente.
    pub fn remover_hook(&self, tipo: TipoAgente, pasta_pessoal: &Path) -> Resultado<()> {
        let (_, backups) = self.porta_e_backups()?;
        match tipo {
            TipoAgente::ClaudeCode => {
                let settings = self.settings_do_cofre()?;
                integracao::remover_hook_claude(&settings, &backups)
            }
            TipoAgente::Antigravity => integracao::remover_hook_antigravity(
                &integracao::caminho_hooks_antigravity(pasta_pessoal),
                &backups,
            ),
            TipoAgente::GrokBuild => integracao::remover_hooks_grok(
                &integracao::caminho_hooks_grok(pasta_pessoal),
                &backups,
            ),
            TipoAgente::Codex => integracao_codex::remover_hooks_codex(
                &integracao_codex::caminho_hooks_codex(pasta_pessoal),
                &backups,
            ),
        }
    }

    /// Estado atual. Destravado: porta real. Travado: porta da configuração, se houver.
    pub fn estado(&self) -> EstadoServico {
        let configurado = self.config.is_some();
        let pasta_cofre = self
            .config
            .as_ref()
            .map(|c| c.pasta_cofre.display().to_string());
        match &self.estado {
            Estado::Destravado {
                servidor,
                chave,
                nativos,
                ..
            } => EstadoServico {
                configurado,
                destravado: true,
                segredos_destravados: chave.is_some(),
                codigo_pendente: nativos.iter().any(|n| n.codigo_pendente()),
                porta: Some(servidor.porta()),
                pasta_cofre,
            },
            Estado::Travado => EstadoServico {
                configurado,
                destravado: false,
                segredos_destravados: false,
                codigo_pendente: false,
                porta: self.config.as_ref().map(|c| c.porta),
                pasta_cofre,
            },
        }
    }

    /// Primeira configuração: valida tudo, abre a porta e só então salva config.json.
    pub async fn configurar(
        &mut self,
        pasta_cofre: PathBuf,
        porta: u32,
        senha_texto: &str,
    ) -> Resultado<()> {
        if self.config.is_some() {
            return Err(ErroNucleo::JaConfigurado);
        }
        config::validar_pasta_cofre(&pasta_cofre)?;
        let porta = config::validar_porta(porta)?;
        let senha_hash = senha::gerar_hash(senha_texto)?;
        let nova = Config {
            versao: 1,
            pasta_cofre,
            porta,
            senha_hash,
            retencao_dias: RETENCAO_PADRAO_DIAS,
            limite_resposta: config::LIMITE_RESPOSTA_PADRAO,
            pastas_projeto: None,
            pastas_indexadas: Vec::new(),
            logs: Default::default(),
            scripts: Default::default(),
            kanban: Default::default(),
            templates: Default::default(),
            animacoes: Default::default(),
            sticky: Default::default(),
            ordem_modulos: Vec::new(),
            caminhos: config::ConfigCaminhosCofre::default(),
            verificar_atualizacoes_ao_abrir: true,
            modo_desenvolvedor: false,
        };
        let clientes = Clientes::carregar(&self.pasta_dados)?;
        let chave = derivar_chave(senha_texto, &clientes.sal())?;
        self.abrir_sessao(&nova, clientes, Some(chave)).await?;
        if let Err(erro) = nova.salvar(&self.pasta_dados) {
            self.travar().await?;
            return Err(erro);
        }
        if let Err(erro) = self.garantir_clientes_salvos() {
            self.travar().await?;
            return Err(erro);
        }
        self.config = Some(nova);
        let host_abertura = self.host_modulos.clone();
        tokio::task::spawn_blocking(move || host_abertura.iniciar_modulos_abertura());
        Ok(())
    }

    /// Salva clientes.json se ainda não existir no disco, preservando o sal da chave.
    fn garantir_clientes_salvos(&self) -> Resultado<()> {
        if self.pasta_dados.join(ARQUIVO_CLIENTES).exists() {
            return Ok(());
        }
        if let Estado::Destravado { clientes, .. } = &self.estado {
            ler(clientes).salvar()?;
        }
        let host_abertura = self.host_modulos.clone();
        tokio::task::spawn_blocking(move || host_abertura.iniciar_modulos_abertura());
        Ok(())
    }

    /// Inicia o serviço e os módulos que não precisam de senha (acesso direto ao cofre).
    /// O cofre de segredos do Environment Keys permanece travado até `destravar_segredos`.
    pub async fn iniciar_aberto(&mut self) -> Resultado<()> {
        let config = self.config.clone().ok_or(ErroNucleo::NaoConfigurado)?;
        if self.esta_destravado() {
            return Ok(());
        }
        let clientes = Clientes::carregar(&self.pasta_dados)?;
        self.abrir_sessao(&config, clientes, None).await?;
        if let Err(erro) = self.garantir_clientes_salvos() {
            self.travar().await?;
            return Err(erro);
        }
        let host_abertura = self.host_modulos.clone();
        tokio::task::spawn_blocking(move || host_abertura.iniciar_modulos_abertura());
        Ok(())
    }

    /// Confere a senha e libera apenas os segredos (Environment Keys) com o serviço já aberto,
    /// ou abre a sessão inteira caso ainda esteja travado.
    pub async fn destravar_segredos(&mut self, senha_texto: &str) -> Resultado<()> {
        if !self.esta_destravado() {
            return self.destravar_completo(senha_texto).await;
        }
        if self.segredos_destravados() {
            return Ok(());
        }
        let config = self.config.clone().ok_or(ErroNucleo::NaoConfigurado)?;
        let sal = {
            let clientes = self.clientes_abertos()?;
            ler(clientes).sal()
        };
        let senha_copia = Zeroizing::new(senha_texto.to_string());
        let hash_esperado = config.senha_hash.clone();
        let chave = tokio::task::spawn_blocking(move || -> Resultado<Chave> {
            if !senha::verificar(&senha_copia, &hash_esperado) {
                return Err(ErroNucleo::SenhaIncorreta);
            }
            derivar_chave(&senha_copia, &sal)
        })
        .await
        .map_err(|e| ErroNucleo::Modulo(format!("Falha ao verificar a senha: {e}")))??;

        let fabricas_chave: Vec<Arc<dyn FabricaModulo>> = self
            .fabricas
            .iter()
            .filter(|f| f.requer_chave())
            .cloned()
            .collect();
        let servicos = match &self.estado {
            Estado::Destravado { servicos, .. } => servicos.clone(),
            Estado::Travado => return Err(ErroNucleo::Travado),
        };
        let ctx = ContextoModulo {
            pasta_cofre: config.pasta_cofre.clone(),
            pasta_dados: self.pasta_dados.clone(),
            pastas_projeto: config.pastas_projeto_efetivas(),
            limite_resposta: config.limite_resposta,
            chave: Some(chave.clone()),
            aprovacoes: Some(self.aprovacoes.clone()),
            espera_aprovacao: ESPERA_APROVACAO_PADRAO,
            servicos: servicos.clone(),
        };
        let (novos_nativos, novas_falhas) = abrir_nativos(fabricas_chave, ctx).await;

        if let Estado::Destravado {
            porteiro,
            chave: chave_estado,
            nativos,
            falhas_nativos,
            servicos,
            ..
        } = &mut self.estado
        {
            let ids_chave: Vec<String> = self
                .fabricas
                .iter()
                .filter(|f| f.requer_chave())
                .map(|f| f.modulo().to_string())
                .collect();
            nativos.retain(|n| !ids_chave.iter().any(|id| id == n.modulo()));
            falhas_nativos.retain(|(id, _)| !ids_chave.contains(id));
            nativos.extend(novos_nativos);
            falhas_nativos.extend(novas_falhas);

            porteiro.atualizar_chave(chave.clone());
            porteiro.definir_nativos(nativos.clone());
            servicos.definir_cofre(nativos.iter().find_map(|n| n.cofre_segredos()));
            servicos.definir_executor(nativos.iter().find_map(|n| n.executor_tools()));
            *chave_estado = Some(chave);
        }
        let host_abertura = self.host_modulos.clone();
        tokio::task::spawn_blocking(move || host_abertura.iniciar_modulos_abertura());
        Ok(())
    }

    /// Trava apenas os segredos do Environment Keys, mantendo o restante do app aberto.
    pub async fn travar_segredos(&mut self) -> Resultado<()> {
        if !self.segredos_destravados() {
            return Ok(());
        }
        let ids_chave: Vec<String> = self
            .fabricas
            .iter()
            .filter(|f| f.requer_chave())
            .map(|f| {
                f.fechar();
                f.modulo().to_string()
            })
            .collect();
        if let Estado::Destravado {
            porteiro,
            chave,
            nativos,
            falhas_nativos,
            servicos,
            ..
        } = &mut self.estado
        {
            nativos.retain(|n| !ids_chave.iter().any(|id| id == n.modulo()));
            falhas_nativos.retain(|(id, _)| !ids_chave.contains(id));
            servicos.definir_cofre(nativos.iter().find_map(|n| n.cofre_segredos()));
            servicos.definir_executor(nativos.iter().find_map(|n| n.executor_tools()));
            porteiro.limpar_chave();
            porteiro.definir_nativos(nativos.clone());
            let _esquecida = chave.take();
        }
        let host_abertura = self.host_modulos.clone();
        tokio::task::spawn_blocking(move || host_abertura.iniciar_modulos_abertura());
        Ok(())
    }

    /// Confere a senha e abre a sessão completa. Já aberto sem segredos: libera os segredos.
    pub async fn destravar(&mut self, senha_texto: &str) -> Resultado<()> {
        if self.esta_destravado() {
            return self.destravar_segredos(senha_texto).await;
        }
        self.destravar_completo(senha_texto).await
    }

    async fn destravar_completo(&mut self, senha_texto: &str) -> Resultado<()> {
        let config = self.config.clone().ok_or(ErroNucleo::NaoConfigurado)?;
        let clientes = Clientes::carregar(&self.pasta_dados)?;
        let sal = clientes.sal();
        let senha_copia = Zeroizing::new(senha_texto.to_string());
        let hash_esperado = config.senha_hash.clone();
        let chave = tokio::task::spawn_blocking(move || -> Resultado<Chave> {
            if !senha::verificar(&senha_copia, &hash_esperado) {
                return Err(ErroNucleo::SenhaIncorreta);
            }
            derivar_chave(&senha_copia, &sal)
        })
        .await
        .map_err(|e| ErroNucleo::Modulo(format!("Falha ao verificar a senha: {e}")))??;
        self.abrir_sessao(&config, clientes, Some(chave)).await?;
        if let Err(erro) = self.garantir_clientes_salvos() {
            self.travar().await?;
            return Err(erro);
        }
        let host_abertura = self.host_modulos.clone();
        tokio::task::spawn_blocking(move || host_abertura.iniciar_modulos_abertura());
        Ok(())
    }

    /// Troca a senha dos segredos com os segredos liberados, recifrando os módulos nativos e tokens.
    pub async fn trocar_senha(&mut self, atual: &str, nova: &str) -> Resultado<()> {
        let (clientes_lock, chave_atual, nativos, porteiro) = match &self.estado {
            Estado::Destravado {
                clientes,
                chave: Some(chave),
                nativos,
                porteiro,
                ..
            } => (
                clientes.clone(),
                chave.clone(),
                nativos.clone(),
                porteiro.clone(),
            ),
            Estado::Destravado { chave: None, .. } => {
                return Err(ErroNucleo::Modulo(
                    "Libere os segredos do Environment Keys antes de trocar a senha.".into(),
                ))
            }
            Estado::Travado => return Err(ErroNucleo::Travado),
        };
        let mut config = self.config.clone().ok_or(ErroNucleo::NaoConfigurado)?;
        if nova.chars().count() < senha::TAMANHO_MINIMO {
            return Err(ErroNucleo::SenhaCurta);
        }

        let pasta_dados = self.pasta_dados.clone();
        let atual = Zeroizing::new(atual.to_string());
        let nova = Zeroizing::new(nova.to_string());

        let (config_atualizada, nova_chave) = tokio::task::spawn_blocking(move || {
            if !senha::verificar(&atual, &config.senha_hash) {
                return Err(ErroNucleo::SenhaIncorreta);
            }
            let sal = ler(&clientes_lock).sal();
            let nova_chave = derivar_chave(&nova, &sal)?;

            for (i, nativo) in nativos.iter().enumerate() {
                if let Err(erro) = nativo.trocar_chave(&nova_chave) {
                    for anterior in nativos[..i].iter().rev() {
                        let _ = anterior.trocar_chave(&chave_atual);
                    }
                    return Err(erro);
                }
            }

            let clientes_lock_guard = ler(&clientes_lock).clone();
            let novo_hash = match senha::gerar_hash(&nova) {
                Ok(h) => h,
                Err(erro) => {
                    for nativo in nativos.iter().rev() {
                        let _ = nativo.trocar_chave(&chave_atual);
                    }
                    return Err(erro);
                }
            };
            config.senha_hash = novo_hash;
            if let Err(erro) = config.salvar(&pasta_dados) {
                let _ = clientes_lock_guard;
                for nativo in nativos.iter().rev() {
                    let _ = nativo.trocar_chave(&chave_atual);
                }
                return Err(erro);
            }

            Ok((config, nova_chave))
        })
        .await
        .map_err(|e| ErroNucleo::Modulo(format!("Falha interna ao trocar a senha: {e}")))??;

        self.config = Some(config_atualizada);
        porteiro.atualizar_chave(nova_chave.clone());
        if let Estado::Destravado { chave, .. } = &mut self.estado {
            *chave = Some(nova_chave);
        }
        let host_abertura = self.host_modulos.clone();
        tokio::task::spawn_blocking(move || host_abertura.iniciar_modulos_abertura());
        Ok(())
    }

    /// Redefine a senha dos segredos usando o código de recuperação (com os segredos travados).
    pub async fn recuperar_senha(&mut self, codigo: &str, nova: &str) -> Resultado<usize> {
        if self.segredos_destravados() {
            return Err(ErroNucleo::Modulo(
                "A recuperação de senha só funciona com os segredos travados.".into(),
            ));
        }
        let mut config = self.config.clone().ok_or(ErroNucleo::NaoConfigurado)?;
        let Some(recuperador) = self.recuperador.clone() else {
            return Err(ErroNucleo::Modulo("recuperação indisponível".into()));
        };
        if nova.chars().count() < senha::TAMANHO_MINIMO {
            return Err(ErroNucleo::SenhaCurta);
        }

        let pasta_dados = self.pasta_dados.clone();
        let codigo = Zeroizing::new(codigo.to_string());
        let nova = Zeroizing::new(nova.to_string());

        let (config_atualizada, clientes_atualizados) = tokio::task::spawn_blocking(move || {
            let clientes = Clientes::carregar(&pasta_dados)?;
            let nova_chave = derivar_chave(&nova, &clientes.sal())?;
            (recuperador)(&pasta_dados, &codigo, &nova_chave)?;

            let novo_hash = senha::gerar_hash(&nova)?;
            if !pasta_dados.join(ARQUIVO_CLIENTES).exists() {
                clientes.salvar()?;
            }
            config.senha_hash = novo_hash;
            config.salvar(&pasta_dados)?;
            Ok((config, clientes))
        })
        .await
        .map_err(|e| ErroNucleo::Modulo(format!("Falha interna ao recuperar a senha: {e}")))??;

        self.config = Some(config_atualizada);
        if let Estado::Destravado { clientes, .. } = &mut self.estado {
            *escrever(clientes) = clientes_atualizados;
        }
        Ok(0)
    }

    /// Fecha a porta, grava o registro pendente, apaga servico.json e esquece a chave.
    /// Travado: não faz nada.
    pub async fn travar(&mut self) -> Resultado<()> {
        let anterior = std::mem::replace(&mut self.estado, Estado::Travado);
        // Chamadas presas esperando aprovação respondem já com a recusa, para o desligamento
        // gracioso do servidor não esperar por elas e nenhuma decisão tardia executar a tool.
        self.aprovacoes.recusar_todas();
        self.capacidades_modulos.limpar_sessao();
        let host = self.host_modulos.clone();
        let _ = tokio::task::spawn_blocking(move || host.encerrar_todos()).await;
        for fabrica in &self.fabricas {
            fabrica.fechar();
        }
        if let Estado::Destravado {
            servidor,
            registro,
            porteiro,
            clientes,
            chave,
            nativos,
            falhas_nativos,
            servicos,
        } = anterior
        {
            // Os serviços compartilhados soltam cofre, registro e executor antes dos módulos.
            servicos.limpar();
            drop(porteiro);
            drop(clientes);
            // Os módulos nativos (índice, observadores) soltam seus recursos antes de o registro parar.
            drop(nativos);
            drop(falhas_nativos);
            {
                // A chave sai de escopo aqui: o app só a conhece enquanto destravado.
                let _esquecida = chave;
            }
            // Grava o que está na fila do registro; é síncrono e rápido.
            registro.parar();
            let apagou = descoberta::apagar(&self.pasta_dados);
            servidor.parar().await;
            apagou?;
        }
        let host_abertura = self.host_modulos.clone();
        tokio::task::spawn_blocking(move || host_abertura.iniciar_modulos_abertura());
        Ok(())
    }

    /// Trava antes de o app sair.
    pub async fn encerrar(&mut self) -> Resultado<()> {
        self.travar().await
    }

    /// Limpa o uso antigo, inicia o registro, monta o porteiro, abre a porta com o MCP e grava
    /// servico.json. Erro em qualquer passo desfaz o que já foi aberto.
    async fn abrir_sessao(
        &mut self,
        config: &Config,
        clientes: Clientes,
        chave: Option<Chave>,
    ) -> Resultado<()> {
        let pasta_dados = self.pasta_dados.clone();
        let caminho_banco = pasta_dados.join(ARQUIVO_USO);
        {
            // O banco é solto antes de qualquer .await: BancoUso não é Sync.
            let banco = BancoUso::abrir(&caminho_banco)?;
            banco.limpar_antigas(config.retencao_dias, Utc::now())?;
        }
        let registro = RegistroUso::iniciar(&caminho_banco)?;
        let clientes = Arc::new(RwLock::new(clientes));
        let porteiro = Arc::new(Porteiro::novo_com_chave_opcional(
            ConfigPorteiro {
                pasta_dados: pasta_dados.clone(),
                pasta_cofre: config.pasta_cofre.clone(),
                limite_resposta: config.limite_resposta,
                espera_aprovacao: ESPERA_APROVACAO_PADRAO,
            },
            clientes.clone(),
            chave.clone(),
            registro.registrador(),
            self.aprovacoes.clone(),
        ));
        let aviso_tool = self
            .aviso_tool_mcp
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .clone();
        porteiro.definir_aviso_tool(aviso_tool);
        let servicos = ServicosCompartilhados::novo();
        servicos.definir_registro(Some(registro.registrador()));
        porteiro.definir_servicos(servicos.clone());
        self.host_modulos
            .definir_cofre(Some(config.pasta_cofre.clone()));
        self.capacidades_modulos.definir_sessao(
            servicos.clone(),
            Arc::downgrade(&porteiro),
            tokio::runtime::Handle::try_current().ok(),
        );
        porteiro.definir_host_modulos(self.host_modulos.clone());
        let ctx = ContextoModulo {
            pasta_cofre: config.pasta_cofre.clone(),
            pasta_dados: pasta_dados.clone(),
            pastas_projeto: config.pastas_projeto_efetivas(),
            limite_resposta: config.limite_resposta,
            chave: chave.clone(),
            aprovacoes: Some(self.aprovacoes.clone()),
            espera_aprovacao: ESPERA_APROVACAO_PADRAO,
            servicos: servicos.clone(),
        };
        let fabricas_a_abrir: Vec<Arc<dyn FabricaModulo>> = if chave.is_some() {
            self.fabricas.clone()
        } else {
            self.fabricas
                .iter()
                .filter(|f| !f.requer_chave())
                .cloned()
                .collect()
        };
        let (nativos, falhas_nativos) = abrir_nativos(fabricas_a_abrir, ctx).await;
        porteiro.definir_nativos(nativos.clone());
        // Cofre e executor vêm do primeiro módulo que os oferece.
        servicos.definir_cofre(nativos.iter().find_map(|nativo| nativo.cofre_segredos()));
        servicos.definir_executor(nativos.iter().find_map(|nativo| nativo.executor_tools()));
        let autenticador: Arc<dyn Autenticador> = clientes.clone();
        let despachante: Arc<dyn Despachante> = porteiro.clone();
        let servidor =
            match Servidor::iniciar_com_mcp(config.porta, autenticador, despachante).await {
                Ok(servidor) => servidor,
                Err(erro) => {
                    self.capacidades_modulos.limpar_sessao();
                    servicos.limpar();
                    for fabrica in &self.fabricas {
                        fabrica.fechar();
                    }
                    drop(porteiro);
                    drop(nativos);
                    registro.parar();
                    return Err(erro);
                }
            };
        if let Err(erro) =
            descoberta::gravar(&pasta_dados, &ArquivoDescoberta::novo(servidor.porta()))
        {
            let _ = descoberta::apagar(&pasta_dados);
            self.capacidades_modulos.limpar_sessao();
            servicos.limpar();
            for fabrica in &self.fabricas {
                fabrica.fechar();
            }
            drop(porteiro);
            drop(nativos);
            registro.parar();
            servidor.parar().await;
            return Err(erro);
        }
        self.estado = Estado::Destravado {
            servidor,
            registro,
            porteiro,
            clientes,
            chave,
            nativos,
            falhas_nativos,
            servicos,
        };
        let host_abertura = self.host_modulos.clone();
        tokio::task::spawn_blocking(move || host_abertura.iniciar_modulos_abertura());
        Ok(())
    }

    fn bloco_documentacao(&self, pasta_pessoal: &Path) -> Resultado<(PathBuf, String)> {
        let porteiro = self.porteiro()?;
        let config = self.config.as_ref().ok_or(ErroNucleo::NaoConfigurado)?;
        let porta_app = self.porta_servico().ok_or(ErroNucleo::Travado)?;
        let nome = crate::integracao::nome_servidor_claude(pasta_pessoal, porta_app);
        let bloco = porteiro
            .com_catalogo(|catalogo| crate::documentacao::gerar_bloco(catalogo, nome.as_deref()));
        Ok((config.pasta_cofre.clone(), bloco))
    }

    /// Gera o bloco do catálogo e grava nos arquivos padrão do cofre que tiverem os marcadores.
    pub fn gerar_documentacao(
        &self,
        pasta_pessoal: &Path,
    ) -> Resultado<Vec<crate::documentacao::ResultadoArquivo>> {
        let (pasta_cofre, bloco) = self.bloco_documentacao(pasta_pessoal)?;
        Ok(crate::documentacao::atualizar_arquivos(
            &crate::documentacao::arquivos_padrao(&pasta_cofre),
            &bloco,
        ))
    }

    /// Monta a prévia da inserção dos marcadores num arquivo padrão sem alterá-lo no disco.
    pub fn previa_inserir_marcadores_documentacao(
        &self,
        pasta_pessoal: &Path,
        caminho: &Path,
    ) -> Resultado<crate::documentacao::PreviaInsercaoMarcadores> {
        let (pasta_cofre, bloco) = self.bloco_documentacao(pasta_pessoal)?;
        crate::documentacao::previa_insercao_marcadores(&pasta_cofre, caminho, &bloco)
            .map_err(ErroNucleo::ConfiguracaoInvalida)
    }

    /// Insere os marcadores e o bloco do catálogo num arquivo padrão após confirmação do usuário.
    pub fn inserir_marcadores_documentacao(
        &self,
        pasta_pessoal: &Path,
        caminho: &Path,
    ) -> Resultado<crate::documentacao::ResultadoArquivo> {
        let (pasta_cofre, bloco) = self.bloco_documentacao(pasta_pessoal)?;
        crate::documentacao::inserir_marcadores_arquivo(&pasta_cofre, caminho, &bloco)
            .map_err(ErroNucleo::ConfiguracaoInvalida)
    }
}
