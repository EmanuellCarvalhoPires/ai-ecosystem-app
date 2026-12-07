//! Coordenação de repositórios Git, travas por repositório, fábrica compartilhada
//! de `ExecutorGit` e agendador de sync automático (ADR 0030 #6).

use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex as StdMutex};
use std::time::{Duration, Instant};

use ai_ecosystem_core::segredos::CofreSegredos;
use chrono::Utc;
use serde::Serialize;
use tokio::sync::Mutex;

use crate::cadastro::{carregar_cadastro, obter_repositorio, ModoSync, RepositorioCadastrado};
use crate::erros::ResultadoGit;
use crate::executor::{ExecutorGit, SinalCancelamento};
use crate::instalar::garantir_git;
use crate::repositorios::esta_dentro;
use crate::sync::{executar_rodada_sync, precisa_rodada_atrasada, GatilhoSync, RespostaRodadaSync};

/// Estado do ambiente do executável `git` no computador.
#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
pub struct AmbienteGit {
    pub disponivel: bool,
    pub versao: Option<String>,
    pub mensagem: Option<String>,
    pub instalando: bool,
    pub progresso: Option<u8>,
    pub etapa: Option<String>,
    pub caminho: Option<String>,
}

/// Configuração injetável do agendador e do debounce de mudanças do cofre.
#[derive(Debug, Clone)]
pub struct ConfigAgendador {
    /// Atraso inicial antes do `pull_ao_abrir` e da checagem de rodadas atrasadas.
    pub atraso_inicial: Duration,
    /// Intervalo entre ciclos do agendador contínuo.
    pub intervalo_ciclo: Duration,
    /// Janela de debounce ao reagir a salvamentos do cofre.
    pub debounce_cofre: Duration,
    /// Duração equivalente a 1 minuto para o modo `apos_edicao` (60 s em produção).
    pub unidade_minuto: Duration,
}

impl Default for ConfigAgendador {
    fn default() -> Self {
        Self {
            atraso_inicial: Duration::from_secs(3),
            intervalo_ciclo: Duration::from_secs(30),
            debounce_cofre: Duration::from_millis(600),
            unidade_minuto: Duration::from_secs(60),
        }
    }
}

/// Porta de saída para eventos de coordenação e sync do Git, desacoplada de Tauri.
pub trait OuvinteEventosGit: Send + Sync {
    /// Disparado quando o estado local ou o cadastro de um repositório muda.
    fn ao_status_mudou(&self, repositorio_id: &str);
    /// Disparado ao concluir uma rodada de sync.
    fn ao_sync_concluido(&self, repo: &RepositorioCadastrado, resposta: &RespostaRodadaSync);
    /// Disparado quando uma rodada pausa o repositório por conflitos no pull.
    fn ao_conflito_detectado(&self, repo: &RepositorioCadastrado, arquivos: &[String]);
    /// Disparado durante a verificação ou instalação do executável `git`.
    fn ao_ambiente_atualizado(&self, ambiente: &AmbienteGit);
    /// Notificação textual resumida (ex.: conflito detectado em segundo plano).
    fn ao_notificar(&self, titulo: &str, mensagem: &str);
}

/// Coordenador único de travas por repositório, fábrica cacheada de `ExecutorGit`,
/// controle de edições pendentes no editor e agendador de sync automático.
pub struct CoordenadorGit {
    pasta_dados: PathBuf,
    config: ConfigAgendador,
    locks: Mutex<HashMap<String, Arc<Mutex<()>>>>,
    ultimas_edicoes: Mutex<HashMap<String, Instant>>,
    edicao_pendente: Mutex<HashSet<String>>,
    ultimo_aviso_cofre: Mutex<Option<Instant>>,
    executor_base: StdMutex<Option<ExecutorGit>>,
}

impl CoordenadorGit {
    /// Cria o coordenador com a configuração padrão de produção.
    pub fn novo(pasta_dados: PathBuf) -> Self {
        Self::com_config(pasta_dados, ConfigAgendador::default())
    }

    /// Cria o coordenador com intervalos e janelas configuráveis (útil em testes).
    pub fn com_config(pasta_dados: PathBuf, config: ConfigAgendador) -> Self {
        Self {
            pasta_dados,
            config,
            locks: Mutex::new(HashMap::new()),
            ultimas_edicoes: Mutex::new(HashMap::new()),
            edicao_pendente: Mutex::new(HashSet::new()),
            ultimo_aviso_cofre: Mutex::new(None),
            executor_base: StdMutex::new(None),
        }
    }

    /// Define um `ExecutorGit` base inicial para a fábrica cacheada.
    pub fn com_executor_base(self, base: ExecutorGit) -> Self {
        let mut guarda = self.executor_base.lock().unwrap_or_else(|e| e.into_inner());
        *guarda = Some(base.com_cofre(None));
        drop(guarda);
        self
    }

    pub fn pasta_dados(&self) -> &Path {
        &self.pasta_dados
    }

    pub fn config(&self) -> &ConfigAgendador {
        &self.config
    }

    /// Devolve um `ExecutorGit` reutilizando o binário/askpass cacheados e anexando `cofre`.
    pub fn executor(&self, cofre: Option<Arc<dyn CofreSegredos>>) -> ExecutorGit {
        let mut guarda = self.executor_base.lock().unwrap_or_else(|e| e.into_inner());
        let base = guarda
            .get_or_insert_with(|| ExecutorGit::padrao(None))
            .clone();
        base.com_cofre(cofre)
    }

    /// Atualiza o caminho do binário `git` na fábrica cacheada (preservando askpass configurado).
    pub fn atualizar_binario_executor(&self, binario: PathBuf) {
        let mut guarda = self.executor_base.lock().unwrap_or_else(|e| e.into_inner());
        let askpass = guarda.as_ref().map(|e| e.askpass_exe().to_path_buf());
        let mut novo = ExecutorGit::com_binario(binario, None);
        if let Some(exe) = askpass {
            novo = novo.com_askpass(exe);
        }
        *guarda = Some(novo);
    }

    /// Obtém a trava exclusiva de um repositório (serializa syncs concorrentes do mesmo repo).
    pub async fn lock_repo(&self, id: &str) -> Arc<Mutex<()>> {
        let mut mapa = self.locks.lock().await;
        mapa.entry(id.to_string())
            .or_insert_with(|| Arc::new(Mutex::new(())))
            .clone()
    }

    /// Registra o instante da última edição percebida em um repositório.
    pub async fn registrar_edicao_repo(&self, id: &str) {
        let mut mapa = self.ultimas_edicoes.lock().await;
        mapa.insert(id.to_string(), Instant::now());
    }

    /// Marca ou limpa um arquivo com edição não salva no editor.
    pub async fn definir_edicao_pendente(&self, caminho: String, pendente: bool) {
        let mut set = self.edicao_pendente.lock().await;
        if pendente {
            set.insert(caminho);
        } else {
            set.remove(&caminho);
        }
    }

    /// Indica se existe ao menos um arquivo com edição pendente no editor.
    pub async fn tem_edicao_pendente(&self) -> bool {
        !self.edicao_pendente.lock().await.is_empty()
    }

    /// Reage a mudanças detectadas no cofre respeitando o debounce configurado,
    /// atualizando `ultimas_edicoes` e notificando `ao_status_mudou` dos repositórios atingidos.
    pub async fn notificar_mudanca_cofre(
        &self,
        pasta_cofre: &Path,
        ouvinte: &dyn OuvinteEventosGit,
    ) -> Vec<String> {
        {
            let mut ultimo = self.ultimo_aviso_cofre.lock().await;
            if let Some(inst) = *ultimo {
                if inst.elapsed() < self.config.debounce_cofre {
                    return Vec::new();
                }
            }
            *ultimo = Some(Instant::now());
        }

        let Ok(repos) = carregar_cadastro(&self.pasta_dados) else {
            return Vec::new();
        };
        let mut afetados = Vec::new();
        for repo in repos {
            let pasta_repo = Path::new(&repo.pasta);
            if esta_dentro(pasta_repo, pasta_cofre) || esta_dentro(pasta_cofre, pasta_repo) {
                self.registrar_edicao_repo(&repo.id).await;
                ouvinte.ao_status_mudou(&repo.id);
                afetados.push(repo.id);
            }
        }
        afetados
    }

    /// Garante a disponibilidade do executável `git` (instalando o MinGit se ausente no Windows)
    /// e emite o progresso pelo ouvinte injetado.
    pub async fn verificar_ambiente(
        &self,
        cofre: Option<Arc<dyn CofreSegredos>>,
        ouvinte: &dyn OuvinteEventosGit,
    ) -> AmbienteGit {
        ouvinte.ao_ambiente_atualizado(&AmbienteGit {
            disponivel: false,
            versao: None,
            mensagem: Some("Procurando o Git neste computador...".into()),
            instalando: true,
            progresso: Some(0),
            etapa: Some("Procurando o Git...".into()),
            caminho: None,
        });
        let resultado = garantir_git(&self.pasta_dados, |p| {
            let pct = match p.total {
                Some(t) if t > 0 => ((p.bytes.min(t) as f64 / t as f64) * 100.0).round() as u8,
                _ => 0,
            };
            ouvinte.ao_ambiente_atualizado(&AmbienteGit {
                disponivel: false,
                versao: None,
                mensagem: Some(p.etapa.clone()),
                instalando: true,
                progresso: Some(pct),
                etapa: Some(p.etapa),
                caminho: None,
            });
        })
        .await;
        let ambiente = match resultado {
            Ok(caminho) => {
                self.atualizar_binario_executor(caminho.clone());
                let git = self.executor(cofre);
                match git.versao().await {
                    Ok(versao) => AmbienteGit {
                        disponivel: true,
                        versao: Some(versao),
                        mensagem: None,
                        instalando: false,
                        progresso: Some(100),
                        etapa: None,
                        caminho: Some(caminho.display().to_string()),
                    },
                    Err(erro) => AmbienteGit {
                        disponivel: false,
                        versao: None,
                        mensagem: Some(erro.to_string()),
                        instalando: false,
                        progresso: None,
                        etapa: None,
                        caminho: Some(caminho.display().to_string()),
                    },
                }
            }
            Err(erro) => AmbienteGit {
                disponivel: false,
                versao: None,
                mensagem: Some(erro.to_string()),
                instalando: false,
                progresso: None,
                etapa: None,
                caminho: None,
            },
        };
        ouvinte.ao_ambiente_atualizado(&ambiente);
        ambiente
    }

    /// Executa uma rodada de sync sob trava exclusiva do repositório e publica os eventos no ouvinte.
    pub async fn rodar_sync_protegido(
        &self,
        cofre: Option<Arc<dyn CofreSegredos>>,
        repositorio_id: &str,
        gatilho: GatilhoSync,
        ouvinte: &dyn OuvinteEventosGit,
    ) -> ResultadoGit<RespostaRodadaSync> {
        let lock = self.lock_repo(repositorio_id).await;
        let _guard = lock.lock().await;
        let repo = obter_repositorio(&self.pasta_dados, repositorio_id)?;
        let git = self.executor(cofre.clone());
        let resp =
            executar_rodada_sync(&git, cofre.as_ref(), &self.pasta_dados, &repo, gatilho).await?;
        ouvinte.ao_sync_concluido(&repo, &resp);
        if resp.pausado_por_conflito && !resp.conflitos.is_empty() {
            ouvinte.ao_conflito_detectado(&repo, &resp.conflitos);
            ouvinte.ao_notificar(
                &format!("Conflito no sync de {}", repo.nome),
                &format!(
                    "O sync automático foi pausado devido a {} arquivo(s) em conflito.",
                    resp.conflitos.len()
                ),
            );
        }
        ouvinte.ao_status_mudou(&repo.id);
        Ok(resp)
    }

    /// Executa o passo de abertura do app: `pull_ao_abrir` e rodadas atrasadas (`ModoSync::Intervalo`).
    pub async fn pull_ao_abrir(
        &self,
        cofre: Option<Arc<dyn CofreSegredos>>,
        ouvinte: &dyn OuvinteEventosGit,
    ) {
        let Ok(repos) = carregar_cadastro(&self.pasta_dados) else {
            return;
        };
        let agora = Utc::now();
        for repo in repos {
            if !repo.sync.ativo || repo.sync.pausado_por.is_some() {
                continue;
            }
            if repo.sync.pull_ao_abrir {
                let _ = self
                    .rodar_sync_protegido(cofre.clone(), &repo.id, GatilhoSync::Abertura, ouvinte)
                    .await;
            }
            if precisa_rodada_atrasada(&repo, agora) {
                let _ = self
                    .rodar_sync_protegido(cofre.clone(), &repo.id, GatilhoSync::Intervalo, ouvinte)
                    .await;
            }
        }
    }

    /// Executa um ciclo do agendador contínuo respeitando edições pendentes no editor,
    /// `ModoSync::Intervalo` e janela de silêncio de `ModoSync::AposEdicao`.
    pub async fn executar_ciclo_agendador(
        &self,
        cofre: Option<Arc<dyn CofreSegredos>>,
        ouvinte: &dyn OuvinteEventosGit,
    ) {
        if self.tem_edicao_pendente().await {
            // Respeita o salvamento automático do editor: aguarda ficar salvo.
            return;
        }
        let Ok(repos) = carregar_cadastro(&self.pasta_dados) else {
            return;
        };
        let agora = Utc::now();
        for repo in repos {
            if !repo.sync.ativo || repo.sync.pausado_por.is_some() {
                continue;
            }
            match repo.sync.modo {
                ModoSync::Intervalo => {
                    if precisa_rodada_atrasada(&repo, agora) {
                        let _ = self
                            .rodar_sync_protegido(
                                cofre.clone(),
                                &repo.id,
                                GatilhoSync::Intervalo,
                                ouvinte,
                            )
                            .await;
                    }
                }
                ModoSync::AposEdicao => {
                    let janela = self.config.unidade_minuto.saturating_mul(repo.sync.minutos);
                    let pronta = {
                        let mapa = self.ultimas_edicoes.lock().await;
                        mapa.get(&repo.id)
                            .is_some_and(|inst| inst.elapsed() >= janela)
                    };
                    if pronta {
                        {
                            let mut mapa = self.ultimas_edicoes.lock().await;
                            mapa.remove(&repo.id);
                        }
                        let _ = self
                            .rodar_sync_protegido(
                                cofre.clone(),
                                &repo.id,
                                GatilhoSync::AposEdicao,
                                ouvinte,
                            )
                            .await;
                    }
                }
            }
        }
    }

    /// Inicia o loop contínuo do agendador de sync (garante git, aguarda abertura,
    /// roda `pull_ao_abrir` e cicla continuamente).
    pub async fn iniciar_agendador(
        &self,
        obter_cofre: impl Fn() -> Option<Arc<dyn CofreSegredos>> + Send + Sync,
        ouvinte: &dyn OuvinteEventosGit,
    ) {
        self.iniciar_agendador_ate(obter_cofre, ouvinte, SinalCancelamento::novo())
            .await;
    }

    /// Versão cancelável do agendador para encerramento limpo ou testes.
    pub async fn iniciar_agendador_ate(
        &self,
        obter_cofre: impl Fn() -> Option<Arc<dyn CofreSegredos>> + Send + Sync,
        ouvinte: &dyn OuvinteEventosGit,
        cancelamento: SinalCancelamento,
    ) {
        let _ = garantir_git(&self.pasta_dados, |_| {}).await;

        tokio::select! {
            _ = tokio::time::sleep(self.config.atraso_inicial) => {}
            _ = cancelamento.aguardar() => return,
        }

        self.pull_ao_abrir(obter_cofre(), ouvinte).await;

        loop {
            tokio::select! {
                _ = tokio::time::sleep(self.config.intervalo_ciclo) => {}
                _ = cancelamento.aguardar() => return,
            }
            self.executar_ciclo_agendador(obter_cofre(), ouvinte).await;
        }
    }
}
