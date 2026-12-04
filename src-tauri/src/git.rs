//! Comandos Tauri e agendador do módulo Git nativo (AIE-229 e AIE-230).

use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::{Duration, Instant};

use ai_ecosystem_core::nativos::ModuloNativo;
use ai_ecosystem_core::pastas::PASTA_HISTORICO;
use ai_ecosystem_core::segredos::CofreSegredos;
use ai_ecosystem_git::cadastro::{
    carregar_cadastro, clonar_repositorio, conferir_acesso, iniciar_repositorio, inspecionar_pasta,
    obter_repositorio, remover_repositorio, resolver_raiz_e_subpasta, salvar_repositorio,
    validar_url_remota_acesso, InspecaoPasta, ModoSync, PedidoClonarRepositorio,
    PedidoInitRepositorio, RepositorioCadastrado, ResultadoConferenciaAcesso,
};
use ai_ecosystem_git::executor::ExecutorGit;
use ai_ecosystem_git::gerenciar::{
    abrir_pr_apagar_remota, adicionar_ao_gitignore_gerenciar, adicionar_remoto_gerenciar,
    apagar_branch_local_gerenciar, apagar_repositorio_git, aplicar_stash_gerenciar,
    calcular_pr_apagar_remota, criar_branch_gerenciar, descartar_stash_gerenciar,
    editar_remoto_gerenciar, gerar_links_provedor, ler_gitignore_gerenciar,
    listar_branches_gerenciar, listar_remotos_gerenciar, listar_stashes_gerenciar,
    remover_remoto_gerenciar, salvar_gitignore_gerenciar, trocar_branch_gerenciar,
    DestinoGitflowPr, EstadoGitignoreUi, LinksProvedorUi, ListaBranchesUi, ListaStashesUi,
    RemotoGerenciarUi, ResultadoAdicionarGitignore, ResultadoApagarRepositorio,
    ResultadoPrApagarRemota, ResultadoTrocaBranch,
};
use ai_ecosystem_git::guardas::eh_caminho_sensivel;
use ai_ecosystem_git::instalar::garantir_git;
use ai_ecosystem_git::painel::{
    commit_painel, descartar_arquivos, despreparar_arquivos, diff_arquivo_painel,
    preparar_arquivos, pull_painel, push_painel, status_painel, PreviaDiffArquivo,
    ResultadoCommitPainel, ResultadoPreparar, ResultadoPullPainel, ResultadoPushPainel,
    StatusPainelGit,
};
use ai_ecosystem_git::repositorios::esta_dentro;
use ai_ecosystem_git::sync::{
    desligar_sync, executar_rodada_sync, gerar_texto_confirmacao_sync, ligar_sync_validado,
    listar_rodadas, precisa_rodada_atrasada, retomar_sync, validar_remoto_para_sync, GatilhoSync,
    RespostaRodadaSync, RodadaSync,
};
use ai_ecosystem_git::trechos::{
    aplicar_trecho, blame_arquivo_editor, diff_completo_ui, marcas_arquivo_editor, AcaoTrecho,
    BlameArquivoEditor, DiffCompletoUi, MarcasArquivoEditor, ModoDiffUi,
};
use ai_ecosystem_git::versoes::{
    arquivos_do_commit_ui, encontrar_repositorio_do_arquivo, ler_versao_arquivo_git,
    listar_commits_ui, listar_versoes_arquivo_git, restaurar_arquivo_preservando_formato,
    reverter_commit_ui, salvar_copia_versao_arquivo, ArquivoCommitUi, PaginaCommitsUi,
    ResultadoReverterCommit, VersaoArquivoGit,
};
use ai_ecosystem_notas::historico as historico_notas;
use ai_ecosystem_vault::servico::AlcaSegredos;
use chrono::Utc;
use serde::Serialize;
use tauri::{AppHandle, Emitter, State};
use tokio::sync::Mutex;

use crate::{texto, EstadoApp};

/// Evento emitido quando o status de um repositório cadastrado muda.
pub const EVENTO_GIT_STATUS: &str = "git://status-mudou";
/// Evento emitido ao concluir uma rodada de sync.
pub const EVENTO_GIT_SYNC_RODADA: &str = "git://sync-rodada";
/// Evento emitido quando o sync encontra conflitos no pull e pausa o repositório.
pub const EVENTO_GIT_CONFLITO: &str = "git://conflito";
/// Evento emitido enquanto o app procura ou baixa o Git.
pub const EVENTO_GIT_AMBIENTE: &str = "git://ambiente";

/// Intervalo do ciclo do agendador de sync.
const INTERVALO_AGENDADOR: Duration = Duration::from_secs(30);
/// Debounce para reagir a salvamentos do cofre.
const DEBOUNCE_COFRE: Duration = Duration::from_millis(600);

/// Estado compartilhado do módulo Git no processo Tauri.
pub struct EstadoGit {
    pasta_dados: PathBuf,
    locks: Mutex<HashMap<String, Arc<Mutex<()>>>>,
    ultimas_edicoes: Mutex<HashMap<String, Instant>>,
    edicao_pendente: Mutex<HashSet<String>>,
    ultimo_aviso_cofre: Mutex<Option<Instant>>,
}

impl EstadoGit {
    pub fn novo(pasta_dados: PathBuf) -> Self {
        Self {
            pasta_dados,
            locks: Mutex::new(HashMap::new()),
            ultimas_edicoes: Mutex::new(HashMap::new()),
            edicao_pendente: Mutex::new(HashSet::new()),
            ultimo_aviso_cofre: Mutex::new(None),
        }
    }

    pub fn pasta_dados(&self) -> &Path {
        &self.pasta_dados
    }

    async fn lock_repo(&self, id: &str) -> Arc<Mutex<()>> {
        let mut mapa = self.locks.lock().await;
        mapa.entry(id.to_string())
            .or_insert_with(|| Arc::new(Mutex::new(())))
            .clone()
    }

    async fn registrar_edicao_repo(&self, id: &str) {
        let mut mapa = self.ultimas_edicoes.lock().await;
        mapa.insert(id.to_string(), Instant::now());
    }

    async fn tem_edicao_pendente(&self) -> bool {
        !self.edicao_pendente.lock().await.is_empty()
    }
}

#[derive(Debug, Clone, Serialize)]
pub struct AmbienteGit {
    pub disponivel: bool,
    pub versao: Option<String>,
    pub mensagem: Option<String>,
    pub instalando: bool,
    pub progresso: Option<u8>,
    pub etapa: Option<String>,
    pub caminho: Option<String>,
}

fn emitir_ambiente(app: &AppHandle, ambiente: &AmbienteGit) {
    let _ = app.emit(EVENTO_GIT_AMBIENTE, ambiente);
}

async fn ambiente_git_garantido(
    app: &AppHandle,
    pasta_dados: &Path,
    cofre: Option<Arc<dyn CofreSegredos>>,
) -> AmbienteGit {
    emitir_ambiente(
        app,
        &AmbienteGit {
            disponivel: false,
            versao: None,
            mensagem: Some("Procurando o Git neste computador...".into()),
            instalando: true,
            progresso: Some(0),
            etapa: Some("Procurando o Git...".into()),
            caminho: None,
        },
    );
    let app_progresso = app.clone();
    let resultado = garantir_git(pasta_dados, move |p| {
        let pct = match p.total {
            Some(t) if t > 0 => ((p.bytes.min(t) as f64 / t as f64) * 100.0).round() as u8,
            _ => 0,
        };
        emitir_ambiente(
            &app_progresso,
            &AmbienteGit {
                disponivel: false,
                versao: None,
                mensagem: Some(p.etapa.clone()),
                instalando: true,
                progresso: Some(pct),
                etapa: Some(p.etapa),
                caminho: None,
            },
        );
    })
    .await;
    match resultado {
        Ok(caminho) => {
            let git = ExecutorGit::com_binario(caminho.clone(), cofre);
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
    }
}

#[derive(Debug, Clone, Serialize)]
struct EventoStatusMudou {
    repositorio_id: String,
}

#[derive(Debug, Clone, Serialize)]
struct EventoSyncRodada {
    repositorio_id: String,
    gatilho: GatilhoSync,
    resultado: ai_ecosystem_git::sync::ResultadoSync,
    commit: Option<String>,
    arquivos: usize,
    erro: Option<String>,
    stash_mantido: bool,
}

#[derive(Debug, Clone, Serialize)]
struct EventoConflitoGit {
    repositorio_id: String,
    nome_repositorio: String,
    arquivos: Vec<String>,
}

fn cofre_atual(alca: &AlcaSegredos) -> Option<Arc<dyn CofreSegredos>> {
    alca.servico()
        .and_then(|s| ModuloNativo::cofre_segredos(s.as_ref()))
}

fn executor_atual(alca: &AlcaSegredos) -> (ExecutorGit, Option<Arc<dyn CofreSegredos>>) {
    let cofre = cofre_atual(alca);
    let git = ExecutorGit::padrao(cofre.clone());
    (git, cofre)
}

fn emitir_status(app: &AppHandle, repositorio_id: &str) {
    let _ = app.emit(
        EVENTO_GIT_STATUS,
        EventoStatusMudou {
            repositorio_id: repositorio_id.to_string(),
        },
    );
}

fn emitir_resultado_rodada(
    app: &AppHandle,
    repo: &RepositorioCadastrado,
    resp: &RespostaRodadaSync,
) {
    let _ = app.emit(
        EVENTO_GIT_SYNC_RODADA,
        EventoSyncRodada {
            repositorio_id: repo.id.clone(),
            gatilho: resp.rodada.gatilho,
            resultado: resp.rodada.resultado,
            commit: resp.rodada.commit.clone(),
            arquivos: resp.rodada.arquivos,
            erro: resp.rodada.erro.clone(),
            stash_mantido: resp.rodada.stash_mantido,
        },
    );
    if resp.pausado_por_conflito && !resp.conflitos.is_empty() {
        let _ = app.emit(
            EVENTO_GIT_CONFLITO,
            EventoConflitoGit {
                repositorio_id: repo.id.clone(),
                nome_repositorio: repo.nome.clone(),
                arquivos: resp.conflitos.clone(),
            },
        );
    }
    emitir_status(app, &repo.id);
}

/// Notifica o módulo Git que arquivos do cofre mudaram (com debounce), atualizando o painel
/// e registrando atividade para repositórios em modo `apos_edicao`.
pub fn notificar_mudanca_cofre(app: AppHandle, estado_git: Arc<EstadoGit>, pasta_cofre: PathBuf) {
    tauri::async_runtime::spawn(async move {
        {
            let mut ultimo = estado_git.ultimo_aviso_cofre.lock().await;
            if let Some(inst) = *ultimo {
                if inst.elapsed() < DEBOUNCE_COFRE {
                    return;
                }
            }
            *ultimo = Some(Instant::now());
        }

        let Ok(repos) = carregar_cadastro(estado_git.pasta_dados()) else {
            return;
        };
        for repo in repos {
            let pasta_repo = Path::new(&repo.pasta);
            if esta_dentro(pasta_repo, &pasta_cofre) || esta_dentro(&pasta_cofre, pasta_repo) {
                estado_git.registrar_edicao_repo(&repo.id).await;
                emitir_status(&app, &repo.id);
            }
        }
    });
}

/// Inicia o agendador em segundo plano: executa `pull_ao_abrir` e rodadas atrasadas ao iniciar,
/// e dispara rodadas por intervalo ou após edição respeitando o salvamento do editor.
pub fn iniciar_agendador(
    app: AppHandle,
    alca_segredos: Arc<AlcaSegredos>,
    estado_git: Arc<EstadoGit>,
) {
    tauri::async_runtime::spawn(async move {
        let pasta = estado_git.pasta_dados().to_path_buf();
        let _ = garantir_git(&pasta, |_| {}).await;

        // Espera o app terminar a inicialização inicial.
        tokio::time::sleep(Duration::from_secs(3)).await;

        // 1. Abertura: pull_ao_abrir e rodadas atrasadas.
        if let Ok(repos) = carregar_cadastro(estado_git.pasta_dados()) {
            let agora = Utc::now();
            for repo in repos {
                if !repo.sync.ativo || repo.sync.pausado_por.is_some() {
                    continue;
                }
                if repo.sync.pull_ao_abrir {
                    let _ = rodar_sync_protegido(
                        &app,
                        &alca_segredos,
                        &estado_git,
                        &repo.id,
                        GatilhoSync::Abertura,
                    )
                    .await;
                }
                if precisa_rodada_atrasada(&repo, agora) {
                    let _ = rodar_sync_protegido(
                        &app,
                        &alca_segredos,
                        &estado_git,
                        &repo.id,
                        GatilhoSync::Intervalo,
                    )
                    .await;
                }
            }
        }

        // 2. Ciclo contínuo a cada 30 segundos.
        loop {
            tokio::time::sleep(INTERVALO_AGENDADOR).await;
            if estado_git.tem_edicao_pendente().await {
                // Respeita o salvamento automático do editor: aguarda ficar salvo.
                continue;
            }
            let Ok(repos) = carregar_cadastro(estado_git.pasta_dados()) else {
                continue;
            };
            let agora = Utc::now();
            for repo in repos {
                if !repo.sync.ativo || repo.sync.pausado_por.is_some() {
                    continue;
                }
                match repo.sync.modo {
                    ModoSync::Intervalo => {
                        if precisa_rodada_atrasada(&repo, agora) {
                            let _ = rodar_sync_protegido(
                                &app,
                                &alca_segredos,
                                &estado_git,
                                &repo.id,
                                GatilhoSync::Intervalo,
                            )
                            .await;
                        }
                    }
                    ModoSync::AposEdicao => {
                        let pronta = {
                            let mapa = estado_git.ultimas_edicoes.lock().await;
                            mapa.get(&repo.id).is_some_and(|inst| {
                                inst.elapsed()
                                    >= Duration::from_secs((repo.sync.minutos as u64) * 60)
                            })
                        };
                        if pronta {
                            {
                                let mut mapa = estado_git.ultimas_edicoes.lock().await;
                                mapa.remove(&repo.id);
                            }
                            let _ = rodar_sync_protegido(
                                &app,
                                &alca_segredos,
                                &estado_git,
                                &repo.id,
                                GatilhoSync::AposEdicao,
                            )
                            .await;
                        }
                    }
                }
            }
        }
    });
}

async fn rodar_sync_protegido(
    app: &AppHandle,
    alca_segredos: &AlcaSegredos,
    estado_git: &EstadoGit,
    repositorio_id: &str,
    gatilho: GatilhoSync,
) -> Result<RespostaRodadaSync, String> {
    let lock = estado_git.lock_repo(repositorio_id).await;
    let _guard = lock.lock().await;
    let repo = obter_repositorio(estado_git.pasta_dados(), repositorio_id).map_err(texto)?;
    let (git, cofre) = executor_atual(alca_segredos);
    let resp = executar_rodada_sync(
        &git,
        cofre.as_ref(),
        estado_git.pasta_dados(),
        &repo,
        gatilho,
    )
    .await
    .map_err(texto)?;
    emitir_resultado_rodada(app, &repo, &resp);
    Ok(resp)
}

#[tauri::command]
pub async fn git_verificar_ambiente(
    app: AppHandle,
    estado: State<'_, EstadoApp>,
    estado_git: State<'_, Arc<EstadoGit>>,
) -> Result<AmbienteGit, String> {
    let cofre = cofre_atual(&estado.alca_segredos);
    let ambiente = ambiente_git_garantido(&app, estado_git.pasta_dados(), cofre).await;
    emitir_ambiente(&app, &ambiente);
    Ok(ambiente)
}

#[tauri::command]
pub async fn git_instalar_se_ausente(
    app: AppHandle,
    estado: State<'_, EstadoApp>,
    estado_git: State<'_, Arc<EstadoGit>>,
) -> Result<AmbienteGit, String> {
    let cofre = cofre_atual(&estado.alca_segredos);
    let ambiente = ambiente_git_garantido(&app, estado_git.pasta_dados(), cofre).await;
    emitir_ambiente(&app, &ambiente);
    Ok(ambiente)
}

#[tauri::command]
pub async fn git_repositorios_listar(
    estado_git: State<'_, Arc<EstadoGit>>,
) -> Result<Vec<RepositorioCadastrado>, String> {
    carregar_cadastro(estado_git.pasta_dados()).map_err(texto)
}

#[tauri::command]
pub async fn git_repositorio_salvar(
    app: AppHandle,
    estado_git: State<'_, Arc<EstadoGit>>,
    repositorio: RepositorioCadastrado,
) -> Result<RepositorioCadastrado, String> {
    let salvo = salvar_repositorio(estado_git.pasta_dados(), repositorio).map_err(texto)?;
    emitir_status(&app, &salvo.id);
    Ok(salvo)
}

#[tauri::command]
pub async fn git_repositorio_remover(
    app: AppHandle,
    estado_git: State<'_, Arc<EstadoGit>>,
    id: String,
) -> Result<bool, String> {
    let removido = remover_repositorio(estado_git.pasta_dados(), &id).map_err(texto)?;
    emitir_status(&app, &id);
    Ok(removido)
}

#[tauri::command]
pub async fn git_inspecionar_pasta(
    estado: State<'_, EstadoApp>,
    pasta: String,
) -> Result<InspecaoPasta, String> {
    let (git, _) = executor_atual(&estado.alca_segredos);
    inspecionar_pasta(&git, Path::new(&pasta))
        .await
        .map_err(texto)
}

#[tauri::command]
pub async fn git_init(
    app: AppHandle,
    estado: State<'_, EstadoApp>,
    estado_git: State<'_, Arc<EstadoGit>>,
    pedido: PedidoInitRepositorio,
) -> Result<RepositorioCadastrado, String> {
    let (git, cofre) = executor_atual(&estado.alca_segredos);
    let salvo = iniciar_repositorio(&git, cofre.as_ref(), estado_git.pasta_dados(), pedido)
        .await
        .map_err(texto)?;
    emitir_status(&app, &salvo.id);
    Ok(salvo)
}

#[tauri::command]
pub async fn git_validar_url_remoto(
    estado: State<'_, EstadoApp>,
    url: String,
    secret: Option<String>,
) -> Result<ResultadoConferenciaAcesso, String> {
    let (git, cofre) = executor_atual(&estado.alca_segredos);
    validar_url_remota_acesso(&git, cofre.as_ref(), &url, secret.as_deref())
        .await
        .map_err(texto)
}

#[tauri::command]
pub async fn git_clonar(
    app: AppHandle,
    estado: State<'_, EstadoApp>,
    estado_git: State<'_, Arc<EstadoGit>>,
    pedido: PedidoClonarRepositorio,
) -> Result<RepositorioCadastrado, String> {
    let (git, cofre) = executor_atual(&estado.alca_segredos);
    let salvo = clonar_repositorio(&git, cofre.as_ref(), estado_git.pasta_dados(), pedido)
        .await
        .map_err(texto)?;
    emitir_status(&app, &salvo.id);
    Ok(salvo)
}

#[tauri::command]
pub async fn git_conferir_acesso(
    estado: State<'_, EstadoApp>,
    estado_git: State<'_, Arc<EstadoGit>>,
    repositorio: RepositorioCadastrado,
) -> Result<ResultadoConferenciaAcesso, String> {
    let (git, cofre) = executor_atual(&estado.alca_segredos);
    conferir_acesso(
        &git,
        cofre.as_ref(),
        Some(estado_git.pasta_dados()),
        &repositorio,
    )
    .await
    .map_err(texto)
}

#[tauri::command]
pub async fn git_status_ui(
    estado: State<'_, EstadoApp>,
    estado_git: State<'_, Arc<EstadoGit>>,
    repositorio_id: String,
) -> Result<StatusPainelGit, String> {
    let repo = obter_repositorio(estado_git.pasta_dados(), &repositorio_id).map_err(texto)?;
    let (git, _) = executor_atual(&estado.alca_segredos);
    status_painel(&git, &repo).await.map_err(texto)
}

#[tauri::command]
pub async fn git_diff_arquivo_ui(
    estado: State<'_, EstadoApp>,
    estado_git: State<'_, Arc<EstadoGit>>,
    repositorio_id: String,
    caminho: String,
    staged: bool,
) -> Result<PreviaDiffArquivo, String> {
    let repo = obter_repositorio(estado_git.pasta_dados(), &repositorio_id).map_err(texto)?;
    let (git, _) = executor_atual(&estado.alca_segredos);
    diff_arquivo_painel(&git, &repo, &caminho, staged)
        .await
        .map_err(texto)
}

#[tauri::command]
pub async fn git_preparar(
    app: AppHandle,
    estado: State<'_, EstadoApp>,
    estado_git: State<'_, Arc<EstadoGit>>,
    repositorio_id: String,
    caminhos: Vec<String>,
    todos: bool,
    incluir_protegidos: bool,
) -> Result<ResultadoPreparar, String> {
    let repo = obter_repositorio(estado_git.pasta_dados(), &repositorio_id).map_err(texto)?;
    let (git, _) = executor_atual(&estado.alca_segredos);
    let res = preparar_arquivos(&git, &repo, &caminhos, todos, incluir_protegidos)
        .await
        .map_err(texto)?;
    emitir_status(&app, &repositorio_id);
    Ok(res)
}

#[tauri::command]
pub async fn git_despreparar(
    app: AppHandle,
    estado: State<'_, EstadoApp>,
    estado_git: State<'_, Arc<EstadoGit>>,
    repositorio_id: String,
    caminhos: Vec<String>,
    todos: bool,
) -> Result<usize, String> {
    let repo = obter_repositorio(estado_git.pasta_dados(), &repositorio_id).map_err(texto)?;
    let (git, _) = executor_atual(&estado.alca_segredos);
    let qtd = despreparar_arquivos(&git, &repo, &caminhos, todos)
        .await
        .map_err(texto)?;
    emitir_status(&app, &repositorio_id);
    Ok(qtd)
}

#[tauri::command]
pub async fn git_descartar(
    app: AppHandle,
    estado: State<'_, EstadoApp>,
    estado_git: State<'_, Arc<EstadoGit>>,
    repositorio_id: String,
    caminhos: Vec<String>,
) -> Result<usize, String> {
    let repo = obter_repositorio(estado_git.pasta_dados(), &repositorio_id).map_err(texto)?;
    let (git, _) = executor_atual(&estado.alca_segredos);
    let qtd = descartar_arquivos(&git, &repo, &caminhos)
        .await
        .map_err(texto)?;
    emitir_status(&app, &repositorio_id);
    Ok(qtd)
}

#[tauri::command]
pub async fn git_commit_ui(
    app: AppHandle,
    estado: State<'_, EstadoApp>,
    estado_git: State<'_, Arc<EstadoGit>>,
    repositorio_id: String,
    mensagem: String,
) -> Result<ResultadoCommitPainel, String> {
    let repo = obter_repositorio(estado_git.pasta_dados(), &repositorio_id).map_err(texto)?;
    let (git, _) = executor_atual(&estado.alca_segredos);
    let res = commit_painel(&git, &repo, &mensagem).await.map_err(texto)?;
    emitir_status(&app, &repositorio_id);
    Ok(res)
}

#[tauri::command]
pub async fn git_pull_ui(
    app: AppHandle,
    estado: State<'_, EstadoApp>,
    estado_git: State<'_, Arc<EstadoGit>>,
    repositorio_id: String,
) -> Result<ResultadoPullPainel, String> {
    let repo = obter_repositorio(estado_git.pasta_dados(), &repositorio_id).map_err(texto)?;
    let (git, cofre) = executor_atual(&estado.alca_segredos);
    let res = pull_painel(&git, cofre.as_ref(), &repo)
        .await
        .map_err(texto)?;
    emitir_status(&app, &repositorio_id);
    Ok(res)
}

#[tauri::command]
pub async fn git_push_ui(
    app: AppHandle,
    estado: State<'_, EstadoApp>,
    estado_git: State<'_, Arc<EstadoGit>>,
    repositorio_id: String,
    configurar_upstream: bool,
) -> Result<ResultadoPushPainel, String> {
    let repo = obter_repositorio(estado_git.pasta_dados(), &repositorio_id).map_err(texto)?;
    let (git, cofre) = executor_atual(&estado.alca_segredos);
    let res = push_painel(&git, cofre.as_ref(), &repo, configurar_upstream)
        .await
        .map_err(texto)?;
    emitir_status(&app, &repositorio_id);
    Ok(res)
}

#[tauri::command]
pub async fn git_sync_agora(
    app: AppHandle,
    estado: State<'_, EstadoApp>,
    estado_git: State<'_, Arc<EstadoGit>>,
    repositorio_id: String,
) -> Result<RespostaRodadaSync, String> {
    rodar_sync_protegido(
        &app,
        &estado.alca_segredos,
        &estado_git,
        &repositorio_id,
        GatilhoSync::Manual,
    )
    .await
}

#[tauri::command]
pub async fn git_sync_texto_confirmacao(
    estado_git: State<'_, Arc<EstadoGit>>,
    repositorio_id: String,
) -> Result<String, String> {
    let repo = obter_repositorio(estado_git.pasta_dados(), &repositorio_id).map_err(texto)?;
    Ok(gerar_texto_confirmacao_sync(&repo))
}

#[tauri::command]
pub async fn git_sync_validar_remoto(
    estado: State<'_, EstadoApp>,
    estado_git: State<'_, Arc<EstadoGit>>,
    repositorio_id: String,
) -> Result<ResultadoConferenciaAcesso, String> {
    let repo = obter_repositorio(estado_git.pasta_dados(), &repositorio_id).map_err(texto)?;
    let (git, cofre) = executor_atual(&estado.alca_segredos);
    validar_remoto_para_sync(&git, cofre.as_ref(), estado_git.pasta_dados(), &repo)
        .await
        .map_err(texto)
}

#[tauri::command]
pub async fn git_sync_ligar(
    app: AppHandle,
    estado: State<'_, EstadoApp>,
    estado_git: State<'_, Arc<EstadoGit>>,
    repositorio_id: String,
    confirmacao: Option<String>,
) -> Result<RepositorioCadastrado, String> {
    let (git, cofre) = executor_atual(&estado.alca_segredos);
    let salvo = ligar_sync_validado(
        &git,
        cofre.as_ref(),
        estado_git.pasta_dados(),
        &repositorio_id,
        confirmacao,
    )
    .await
    .map_err(texto)?;
    emitir_status(&app, &repositorio_id);
    Ok(salvo)
}

#[tauri::command]
pub async fn git_sync_desligar(
    app: AppHandle,
    estado_git: State<'_, Arc<EstadoGit>>,
    repositorio_id: String,
) -> Result<RepositorioCadastrado, String> {
    let salvo = desligar_sync(estado_git.pasta_dados(), &repositorio_id).map_err(texto)?;
    emitir_status(&app, &repositorio_id);
    Ok(salvo)
}

#[tauri::command]
pub async fn git_sync_retomar(
    app: AppHandle,
    estado: State<'_, EstadoApp>,
    estado_git: State<'_, Arc<EstadoGit>>,
    repositorio_id: String,
) -> Result<RepositorioCadastrado, String> {
    let (git, _) = executor_atual(&estado.alca_segredos);
    let salvo = retomar_sync(&git, estado_git.pasta_dados(), &repositorio_id)
        .await
        .map_err(texto)?;
    emitir_status(&app, &repositorio_id);
    Ok(salvo)
}

#[tauri::command]
pub async fn git_sync_rodadas_listar(
    estado_git: State<'_, Arc<EstadoGit>>,
    repositorio_id: String,
    limite: Option<usize>,
) -> Result<Vec<RodadaSync>, String> {
    listar_rodadas(
        estado_git.pasta_dados(),
        &repositorio_id,
        limite.unwrap_or(50),
    )
    .map_err(texto)
}

#[tauri::command]
pub async fn git_notificar_edicao(
    estado_git: State<'_, Arc<EstadoGit>>,
    caminho: String,
    pendente: bool,
) -> Result<(), String> {
    let mut set = estado_git.edicao_pendente.lock().await;
    if pendente {
        set.insert(caminho);
    } else {
        set.remove(&caminho);
    }
    Ok(())
}

/// Lista apenas os NOMES das secrets disponíveis no Environment Keys (nunca valores).
#[tauri::command]
pub async fn git_secrets_disponiveis(estado: State<'_, EstadoApp>) -> Result<Vec<String>, String> {
    let Some(serv) = estado.alca_segredos.servico() else {
        return Ok(Vec::new());
    };
    let mut nomes: Vec<String> = serv.resumo_segredos().into_iter().map(|s| s.nome).collect();
    nomes.sort();
    Ok(nomes)
}

// ---------------------------------------------------------------------------
// AIE-231: Histórico de commits, diff lado a lado, trechos e Histórico de versão
// ---------------------------------------------------------------------------

#[tauri::command]
#[allow(clippy::too_many_arguments)]
pub async fn git_log_ui(
    estado: State<'_, EstadoApp>,
    estado_git: State<'_, Arc<EstadoGit>>,
    repositorio_id: String,
    skip: Option<usize>,
    limite: Option<usize>,
    busca: Option<String>,
    autor: Option<String>,
    caminho: Option<String>,
) -> Result<PaginaCommitsUi, String> {
    let repo = obter_repositorio(estado_git.pasta_dados(), &repositorio_id).map_err(texto)?;
    let (git, _) = executor_atual(&estado.alca_segredos);
    listar_commits_ui(
        &git,
        &repo,
        skip.unwrap_or(0),
        limite.unwrap_or(20),
        busca.as_deref(),
        autor.as_deref(),
        caminho.as_deref(),
    )
    .await
    .map_err(texto)
}

#[tauri::command]
pub async fn git_commit_arquivos_ui(
    estado: State<'_, EstadoApp>,
    estado_git: State<'_, Arc<EstadoGit>>,
    repositorio_id: String,
    hash: String,
) -> Result<Vec<ArquivoCommitUi>, String> {
    let repo = obter_repositorio(estado_git.pasta_dados(), &repositorio_id).map_err(texto)?;
    let (git, _) = executor_atual(&estado.alca_segredos);
    arquivos_do_commit_ui(&git, &repo, &hash)
        .await
        .map_err(texto)
}

#[tauri::command]
pub async fn git_reverter_commit_ui(
    app: AppHandle,
    estado: State<'_, EstadoApp>,
    estado_git: State<'_, Arc<EstadoGit>>,
    repositorio_id: String,
    hash: String,
) -> Result<ResultadoReverterCommit, String> {
    let repo = obter_repositorio(estado_git.pasta_dados(), &repositorio_id).map_err(texto)?;
    let (git, _) = executor_atual(&estado.alca_segredos);
    let res = reverter_commit_ui(&git, &repo, &hash)
        .await
        .map_err(texto)?;
    emitir_status(&app, &repositorio_id);
    Ok(res)
}

#[tauri::command]
#[allow(clippy::too_many_arguments)]
pub async fn git_diff_completo_ui(
    estado: State<'_, EstadoApp>,
    estado_git: State<'_, Arc<EstadoGit>>,
    repositorio_id: String,
    caminho: String,
    modo: ModoDiffUi,
    base: Option<String>,
    head: Option<String>,
    ignorar_espacos: Option<bool>,
) -> Result<DiffCompletoUi, String> {
    let repo = obter_repositorio(estado_git.pasta_dados(), &repositorio_id).map_err(texto)?;
    let (git, _) = executor_atual(&estado.alca_segredos);
    diff_completo_ui(
        &git,
        &repo,
        &caminho,
        modo,
        base.as_deref(),
        head.as_deref(),
        ignorar_espacos.unwrap_or(false),
    )
    .await
    .map_err(texto)
}

#[tauri::command]
pub async fn git_trecho(
    app: AppHandle,
    estado: State<'_, EstadoApp>,
    estado_git: State<'_, Arc<EstadoGit>>,
    repositorio_id: String,
    patch: String,
    acao: AcaoTrecho,
) -> Result<(), String> {
    let repo = obter_repositorio(estado_git.pasta_dados(), &repositorio_id).map_err(texto)?;
    let (git, _) = executor_atual(&estado.alca_segredos);
    aplicar_trecho(&git, &repo, &patch, acao)
        .await
        .map_err(texto)?;
    emitir_status(&app, &repositorio_id);
    Ok(())
}

/// Cópia local do módulo 003 exibida acima das versões Git como "Local, não versionada".
#[derive(Debug, Clone, Serialize)]
pub struct CopiaLocalVersaoUi {
    pub id: String,
    pub momento_ms: i64,
    pub tamanho: u64,
}

/// Resposta completa da janela "Histórico de versão" (estilo OneDrive).
#[derive(Debug, Clone, Serialize)]
pub struct HistoricoVersaoArquivoUi {
    pub caminho: String,
    pub caminho_absoluto: String,
    pub em_repositorio: bool,
    pub repositorio_id: Option<String>,
    pub repositorio_nome: Option<String>,
    pub pasta_sugerida: String,
    pub caminho_no_repo: Option<String>,
    pub protegido: bool,
    pub copias_locais: Vec<CopiaLocalVersaoUi>,
    pub versoes_git: Vec<VersaoArquivoGit>,
    pub total_versoes_git: usize,
    pub tem_mais: bool,
}

/// Conteúdo lido de uma versão (mais o conteúdo atual do arquivo para comparação lado a lado).
#[derive(Debug, Clone, Serialize)]
pub struct ConteudoVersaoUi {
    pub conteudo: String,
    pub conteudo_atual: String,
}

async fn resolver_caminho_arquivo_ui(
    estado: &EstadoApp,
    caminho: &str,
) -> Result<(PathBuf, Option<String>), String> {
    let p = Path::new(caminho);
    if p.is_absolute() {
        let rel_cofre = crate::notas::pasta_do_cofre(estado)
            .await
            .ok()
            .and_then(|cofre| {
                p.strip_prefix(&cofre)
                    .ok()
                    .map(|r| r.to_string_lossy().replace('\\', "/"))
            });
        return Ok((p.to_path_buf(), rel_cofre));
    }
    let cofre = crate::notas::pasta_do_cofre(estado).await?;
    let limpo = caminho.trim_start_matches(['/', '\\']).replace('\\', "/");
    Ok((cofre.join(&limpo), Some(limpo)))
}

#[tauri::command]
pub async fn git_versoes_arquivo_listar(
    estado: State<'_, EstadoApp>,
    estado_git: State<'_, Arc<EstadoGit>>,
    caminho: String,
    skip: Option<usize>,
    limite: Option<usize>,
) -> Result<HistoricoVersaoArquivoUi, String> {
    let (caminho_abs, rel_cofre) = resolver_caminho_arquivo_ui(&estado, &caminho).await?;
    let pasta_sugerida = caminho_abs
        .parent()
        .map(|p| p.to_string_lossy().into_owned())
        .unwrap_or_default();

    let repos = carregar_cadastro(estado_git.pasta_dados()).map_err(texto)?;
    let (git, _) = executor_atual(&estado.alca_segredos);
    let encontrado = encontrar_repositorio_do_arquivo(&git, &repos, &caminho_abs).await;

    let mut protegido = eh_caminho_sensivel(&caminho);
    let mut versoes_git = Vec::new();
    let mut total_versoes_git = 0usize;
    let mut tem_mais = false;
    let mut ultimo_commit_ms: Option<i64> = None;
    let mut repositorio_id = None;
    let mut repositorio_nome = None;
    let mut caminho_no_repo = None;
    let mut em_repositorio = false;

    if let Some((repo, rel_repo)) = encontrado {
        em_repositorio = true;
        repositorio_id = Some(repo.id.clone());
        repositorio_nome = Some(repo.nome.clone());
        caminho_no_repo = Some(rel_repo.clone());
        let (raiz_git, _) = resolver_raiz_e_subpasta(&git, &repo).await.map_err(texto)?;
        let pag = listar_versoes_arquivo_git(
            &git,
            &raiz_git,
            &rel_repo,
            skip.unwrap_or(0),
            limite.unwrap_or(50),
        )
        .await
        .map_err(texto)?;
        protegido = protegido || pag.protegido;
        versoes_git = pag.versoes;
        total_versoes_git = pag.total_versoes;
        tem_mais = pag.tem_mais;
        ultimo_commit_ms = pag.ultimo_commit_ms;
    }

    // Cópias locais do módulo 003 (apenas na primeira página; mais novas que o último commit).
    let mut copias_locais = Vec::new();
    if skip.unwrap_or(0) == 0 {
        if let Some(ref rel) = rel_cofre {
            let pasta_hist = estado_git.pasta_dados().join(PASTA_HISTORICO);
            if let Ok(lista) = historico_notas::listar_versoes(&pasta_hist, rel) {
                for v in lista {
                    if ultimo_commit_ms.is_none_or(|ultimo| v.momento_ms > ultimo) {
                        copias_locais.push(CopiaLocalVersaoUi {
                            id: v.id,
                            momento_ms: v.momento_ms,
                            tamanho: v.tamanho,
                        });
                    }
                }
            }
        }
    }

    Ok(HistoricoVersaoArquivoUi {
        caminho,
        caminho_absoluto: caminho_abs.to_string_lossy().into_owned(),
        em_repositorio,
        repositorio_id,
        repositorio_nome,
        pasta_sugerida,
        caminho_no_repo,
        protegido,
        copias_locais,
        versoes_git,
        total_versoes_git,
        tem_mais,
    })
}

#[tauri::command]
#[allow(clippy::too_many_arguments)]
pub async fn git_versao_arquivo_ler(
    estado: State<'_, EstadoApp>,
    estado_git: State<'_, Arc<EstadoGit>>,
    caminho: String,
    origem: String,
    repositorio_id: Option<String>,
    hash: Option<String>,
    caminho_na_versao: Option<String>,
    id_local: Option<String>,
) -> Result<ConteudoVersaoUi, String> {
    let (caminho_abs, rel_cofre) = resolver_caminho_arquivo_ui(&estado, &caminho).await?;
    let conteudo_atual = std::fs::read_to_string(&caminho_abs).unwrap_or_default();

    let conteudo = if origem == "local" {
        let rel =
            rel_cofre.ok_or_else(|| "Cópia local só existe para arquivos do cofre.".to_string())?;
        let id = id_local.ok_or_else(|| "Informe o id da cópia local.".to_string())?;
        let pasta_hist = estado_git.pasta_dados().join(PASTA_HISTORICO);
        historico_notas::ler_versao(&pasta_hist, &rel, &id).map_err(texto)?
    } else {
        let repo_id = repositorio_id.ok_or_else(|| "Repositório não informado.".to_string())?;
        let h = hash.ok_or_else(|| "Commit não informado.".to_string())?;
        let cam =
            caminho_na_versao.ok_or_else(|| "Caminho da versão não informado.".to_string())?;
        let repo = obter_repositorio(estado_git.pasta_dados(), &repo_id).map_err(texto)?;
        let (git, _) = executor_atual(&estado.alca_segredos);
        let (raiz_git, _) = resolver_raiz_e_subpasta(&git, &repo).await.map_err(texto)?;
        ler_versao_arquivo_git(&git, &raiz_git, &h, &cam)
            .await
            .map_err(texto)?
    };

    Ok(ConteudoVersaoUi {
        conteudo,
        conteudo_atual,
    })
}

#[tauri::command]
#[allow(clippy::too_many_arguments)]
pub async fn git_versao_arquivo_restaurar(
    app: AppHandle,
    estado: State<'_, EstadoApp>,
    estado_git: State<'_, Arc<EstadoGit>>,
    caminho: String,
    origem: String,
    repositorio_id: Option<String>,
    hash: Option<String>,
    caminho_na_versao: Option<String>,
    id_local: Option<String>,
) -> Result<(), String> {
    let (caminho_abs, rel_cofre) = resolver_caminho_arquivo_ui(&estado, &caminho).await?;

    // Registra snapshot local do estado atual antes de sobrescrever (segurança extra).
    if let Some(ref rel) = rel_cofre {
        if let Ok(atual) = std::fs::read_to_string(&caminho_abs) {
            let pasta_hist = estado_git.pasta_dados().join(PASTA_HISTORICO);
            let agora_ms = Utc::now().timestamp_millis();
            let _ = historico_notas::registrar_versao(&pasta_hist, rel, &atual, agora_ms, true);
        }
    }

    let conteudo = if origem == "local" {
        let rel =
            rel_cofre.ok_or_else(|| "Cópia local só existe para arquivos do cofre.".to_string())?;
        let id = id_local.ok_or_else(|| "Informe o id da cópia local.".to_string())?;
        let pasta_hist = estado_git.pasta_dados().join(PASTA_HISTORICO);
        historico_notas::ler_versao(&pasta_hist, &rel, &id).map_err(texto)?
    } else {
        let repo_id = repositorio_id
            .as_deref()
            .ok_or_else(|| "Repositório não informado.".to_string())?;
        let h = hash.ok_or_else(|| "Commit não informado.".to_string())?;
        let cam =
            caminho_na_versao.ok_or_else(|| "Caminho da versão não informado.".to_string())?;
        let repo = obter_repositorio(estado_git.pasta_dados(), repo_id).map_err(texto)?;
        let (git, _) = executor_atual(&estado.alca_segredos);
        let (raiz_git, _) = resolver_raiz_e_subpasta(&git, &repo).await.map_err(texto)?;
        ler_versao_arquivo_git(&git, &raiz_git, &h, &cam)
            .await
            .map_err(texto)?
    };

    restaurar_arquivo_preservando_formato(&caminho_abs, &conteudo).map_err(texto)?;

    if let Some(repo_id) = repositorio_id {
        emitir_status(&app, &repo_id);
    }
    Ok(())
}

#[tauri::command]
#[allow(clippy::too_many_arguments)]
pub async fn git_versao_arquivo_salvar_copia(
    estado: State<'_, EstadoApp>,
    estado_git: State<'_, Arc<EstadoGit>>,
    caminho: String,
    rotulo_versao: String,
    origem: String,
    repositorio_id: Option<String>,
    hash: Option<String>,
    caminho_na_versao: Option<String>,
    id_local: Option<String>,
) -> Result<String, String> {
    let (caminho_abs, rel_cofre) = resolver_caminho_arquivo_ui(&estado, &caminho).await?;

    let conteudo = if origem == "local" {
        let rel =
            rel_cofre.ok_or_else(|| "Cópia local só existe para arquivos do cofre.".to_string())?;
        let id = id_local.ok_or_else(|| "Informe o id da cópia local.".to_string())?;
        let pasta_hist = estado_git.pasta_dados().join(PASTA_HISTORICO);
        historico_notas::ler_versao(&pasta_hist, &rel, &id).map_err(texto)?
    } else {
        let repo_id = repositorio_id.ok_or_else(|| "Repositório não informado.".to_string())?;
        let h = hash.ok_or_else(|| "Commit não informado.".to_string())?;
        let cam =
            caminho_na_versao.ok_or_else(|| "Caminho da versão não informado.".to_string())?;
        let repo = obter_repositorio(estado_git.pasta_dados(), &repo_id).map_err(texto)?;
        let (git, _) = executor_atual(&estado.alca_segredos);
        let (raiz_git, _) = resolver_raiz_e_subpasta(&git, &repo).await.map_err(texto)?;
        ler_versao_arquivo_git(&git, &raiz_git, &h, &cam)
            .await
            .map_err(texto)?
    };

    let destino =
        salvar_copia_versao_arquivo(&caminho_abs, &rotulo_versao, &conteudo).map_err(texto)?;
    Ok(destino
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_else(|| destino.to_string_lossy().into_owned()))
}

// ---------------------------------------------------------------------------
// AIE-232: Git no editor CodeMirror 6 (contexto, marcas, blame, conflitos)
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, Serialize)]
pub struct ContextoGitEditor {
    pub em_repositorio: bool,
    pub repositorio_id: Option<String>,
    pub repositorio_nome: Option<String>,
    pub caminho_relativo: Option<String>,
}

#[tauri::command]
pub async fn git_editor_contexto(
    estado: State<'_, EstadoApp>,
    estado_git: State<'_, Arc<EstadoGit>>,
    caminho: String,
) -> Result<ContextoGitEditor, String> {
    let Ok((caminho_abs, _)) = resolver_caminho_arquivo_ui(&estado, &caminho).await else {
        return Ok(ContextoGitEditor {
            em_repositorio: false,
            repositorio_id: None,
            repositorio_nome: None,
            caminho_relativo: None,
        });
    };
    let Ok(repos) = carregar_cadastro(estado_git.pasta_dados()) else {
        return Ok(ContextoGitEditor {
            em_repositorio: false,
            repositorio_id: None,
            repositorio_nome: None,
            caminho_relativo: None,
        });
    };
    let (git, _) = executor_atual(&estado.alca_segredos);
    if let Some((repo, rel)) = encontrar_repositorio_do_arquivo(&git, &repos, &caminho_abs).await {
        Ok(ContextoGitEditor {
            em_repositorio: true,
            repositorio_id: Some(repo.id),
            repositorio_nome: Some(repo.nome),
            caminho_relativo: Some(rel),
        })
    } else {
        Ok(ContextoGitEditor {
            em_repositorio: false,
            repositorio_id: None,
            repositorio_nome: None,
            caminho_relativo: None,
        })
    }
}

#[tauri::command]
pub async fn git_editor_marcas(
    estado: State<'_, EstadoApp>,
    estado_git: State<'_, Arc<EstadoGit>>,
    repositorio_id: String,
    caminho_relativo: String,
) -> Result<MarcasArquivoEditor, String> {
    let repo = obter_repositorio(estado_git.pasta_dados(), &repositorio_id).map_err(texto)?;
    let (git, _) = executor_atual(&estado.alca_segredos);
    marcas_arquivo_editor(&git, &repo, &caminho_relativo)
        .await
        .map_err(texto)
}

#[tauri::command]
pub async fn git_editor_blame(
    estado: State<'_, EstadoApp>,
    estado_git: State<'_, Arc<EstadoGit>>,
    repositorio_id: String,
    caminho_relativo: String,
) -> Result<BlameArquivoEditor, String> {
    let repo = obter_repositorio(estado_git.pasta_dados(), &repositorio_id).map_err(texto)?;
    let (git, _) = executor_atual(&estado.alca_segredos);
    blame_arquivo_editor(&git, &repo, &caminho_relativo)
        .await
        .map_err(texto)
}

#[tauri::command]
pub async fn git_editor_marcar_resolvido(
    app: AppHandle,
    estado: State<'_, EstadoApp>,
    estado_git: State<'_, Arc<EstadoGit>>,
    repositorio_id: String,
    caminho_relativo: String,
) -> Result<(), String> {
    let repo = obter_repositorio(estado_git.pasta_dados(), &repositorio_id).map_err(texto)?;
    let (git, _) = executor_atual(&estado.alca_segredos);
    preparar_arquivos(&git, &repo, &[caminho_relativo], false, true)
        .await
        .map_err(texto)?;
    emitir_status(&app, &repositorio_id);
    Ok(())
}

// ---------------------------------------------------------------------------
// AIE-233: Gerenciar repositório (branches, PR remota, stashes, remotos,
// .gitignore, abrir no provedor e apagar repositório)
// ---------------------------------------------------------------------------

#[tauri::command]
pub async fn git_branches_listar(
    estado: State<'_, EstadoApp>,
    estado_git: State<'_, Arc<EstadoGit>>,
    repositorio_id: String,
) -> Result<ListaBranchesUi, String> {
    let repo = obter_repositorio(estado_git.pasta_dados(), &repositorio_id).map_err(texto)?;
    let pasta_cofre = crate::notas::pasta_do_cofre(&estado).await.ok();
    let (git, _) = executor_atual(&estado.alca_segredos);
    listar_branches_gerenciar(&git, &repo, pasta_cofre.as_deref())
        .await
        .map_err(texto)
}

#[tauri::command]
pub async fn git_branch_trocar(
    app: AppHandle,
    estado: State<'_, EstadoApp>,
    estado_git: State<'_, Arc<EstadoGit>>,
    repositorio_id: String,
    branch: String,
    remota: bool,
    guardar_em_stash: bool,
) -> Result<ResultadoTrocaBranch, String> {
    let repo = obter_repositorio(estado_git.pasta_dados(), &repositorio_id).map_err(texto)?;
    let (git, _) = executor_atual(&estado.alca_segredos);
    let res = trocar_branch_gerenciar(&git, &repo, &branch, remota, guardar_em_stash)
        .await
        .map_err(texto)?;
    emitir_status(&app, &repositorio_id);
    Ok(res)
}

#[tauri::command]
pub async fn git_branch_criar(
    app: AppHandle,
    estado: State<'_, EstadoApp>,
    estado_git: State<'_, Arc<EstadoGit>>,
    repositorio_id: String,
    nome: String,
    base: Option<String>,
    trocar: bool,
) -> Result<String, String> {
    let repo = obter_repositorio(estado_git.pasta_dados(), &repositorio_id).map_err(texto)?;
    let (git, _) = executor_atual(&estado.alca_segredos);
    let criada = criar_branch_gerenciar(&git, &repo, &nome, base.as_deref(), trocar)
        .await
        .map_err(texto)?;
    emitir_status(&app, &repositorio_id);
    Ok(criada)
}

#[tauri::command]
pub async fn git_branch_apagar_local(
    app: AppHandle,
    estado: State<'_, EstadoApp>,
    estado_git: State<'_, Arc<EstadoGit>>,
    repositorio_id: String,
    nome: String,
    forcar: bool,
) -> Result<(), String> {
    let repo = obter_repositorio(estado_git.pasta_dados(), &repositorio_id).map_err(texto)?;
    let (git, _) = executor_atual(&estado.alca_segredos);
    apagar_branch_local_gerenciar(&git, &repo, &nome, forcar)
        .await
        .map_err(texto)?;
    emitir_status(&app, &repositorio_id);
    Ok(())
}

#[tauri::command]
pub async fn git_branch_calcular_pr_remota(
    estado: State<'_, EstadoApp>,
    estado_git: State<'_, Arc<EstadoGit>>,
    repositorio_id: String,
    branch: String,
) -> Result<DestinoGitflowPr, String> {
    let repo = obter_repositorio(estado_git.pasta_dados(), &repositorio_id).map_err(texto)?;
    let (git, _) = executor_atual(&estado.alca_segredos);
    calcular_pr_apagar_remota(&git, &repo, &branch)
        .await
        .map_err(texto)
}

#[tauri::command]
#[allow(clippy::too_many_arguments)]
pub async fn git_branch_abrir_pr_remota(
    estado: State<'_, EstadoApp>,
    estado_git: State<'_, Arc<EstadoGit>>,
    repositorio_id: String,
    origem: String,
    destino: String,
    titulo: String,
    descricao: Option<String>,
) -> Result<ResultadoPrApagarRemota, String> {
    let repo = obter_repositorio(estado_git.pasta_dados(), &repositorio_id).map_err(texto)?;
    let (git, cofre) = executor_atual(&estado.alca_segredos);
    abrir_pr_apagar_remota(
        &git,
        &repo,
        cofre.as_ref(),
        &origem,
        &destino,
        &titulo,
        descricao.as_deref(),
    )
    .await
    .map_err(texto)
}

#[tauri::command]
pub async fn git_stashes_listar(
    estado: State<'_, EstadoApp>,
    estado_git: State<'_, Arc<EstadoGit>>,
    repositorio_id: String,
) -> Result<ListaStashesUi, String> {
    let repo = obter_repositorio(estado_git.pasta_dados(), &repositorio_id).map_err(texto)?;
    let (git, _) = executor_atual(&estado.alca_segredos);
    listar_stashes_gerenciar(&git, &repo).await.map_err(texto)
}

#[tauri::command]
pub async fn git_stash_aplicar(
    app: AppHandle,
    estado: State<'_, EstadoApp>,
    estado_git: State<'_, Arc<EstadoGit>>,
    repositorio_id: String,
    referencia: String,
    remover: bool,
) -> Result<String, String> {
    let repo = obter_repositorio(estado_git.pasta_dados(), &repositorio_id).map_err(texto)?;
    let (git, _) = executor_atual(&estado.alca_segredos);
    let msg = aplicar_stash_gerenciar(&git, &repo, &referencia, remover)
        .await
        .map_err(texto)?;
    emitir_status(&app, &repositorio_id);
    Ok(msg)
}

#[tauri::command]
pub async fn git_stash_descartar(
    app: AppHandle,
    estado: State<'_, EstadoApp>,
    estado_git: State<'_, Arc<EstadoGit>>,
    repositorio_id: String,
    referencia: String,
) -> Result<(), String> {
    let repo = obter_repositorio(estado_git.pasta_dados(), &repositorio_id).map_err(texto)?;
    let (git, _) = executor_atual(&estado.alca_segredos);
    descartar_stash_gerenciar(&git, &repo, &referencia)
        .await
        .map_err(texto)?;
    emitir_status(&app, &repositorio_id);
    Ok(())
}

#[tauri::command]
pub async fn git_remotos_listar(
    estado: State<'_, EstadoApp>,
    estado_git: State<'_, Arc<EstadoGit>>,
    repositorio_id: String,
) -> Result<Vec<RemotoGerenciarUi>, String> {
    let repo = obter_repositorio(estado_git.pasta_dados(), &repositorio_id).map_err(texto)?;
    let (git, _) = executor_atual(&estado.alca_segredos);
    listar_remotos_gerenciar(&git, &repo).await.map_err(texto)
}

#[tauri::command]
pub async fn git_remoto_adicionar(
    app: AppHandle,
    estado: State<'_, EstadoApp>,
    estado_git: State<'_, Arc<EstadoGit>>,
    repositorio_id: String,
    nome: String,
    url: String,
) -> Result<(), String> {
    let repo = obter_repositorio(estado_git.pasta_dados(), &repositorio_id).map_err(texto)?;
    let (git, _) = executor_atual(&estado.alca_segredos);
    adicionar_remoto_gerenciar(&git, &repo, &nome, &url)
        .await
        .map_err(texto)?;
    emitir_status(&app, &repositorio_id);
    Ok(())
}

#[tauri::command]
pub async fn git_remoto_editar(
    app: AppHandle,
    estado: State<'_, EstadoApp>,
    estado_git: State<'_, Arc<EstadoGit>>,
    repositorio_id: String,
    nome: String,
    url: String,
) -> Result<(), String> {
    let repo = obter_repositorio(estado_git.pasta_dados(), &repositorio_id).map_err(texto)?;
    let (git, _) = executor_atual(&estado.alca_segredos);
    editar_remoto_gerenciar(&git, &repo, &nome, &url)
        .await
        .map_err(texto)?;
    emitir_status(&app, &repositorio_id);
    Ok(())
}

#[tauri::command]
pub async fn git_remoto_remover(
    app: AppHandle,
    estado: State<'_, EstadoApp>,
    estado_git: State<'_, Arc<EstadoGit>>,
    repositorio_id: String,
    nome: String,
) -> Result<(), String> {
    let repo = obter_repositorio(estado_git.pasta_dados(), &repositorio_id).map_err(texto)?;
    let (git, _) = executor_atual(&estado.alca_segredos);
    remover_remoto_gerenciar(&git, &repo, &nome)
        .await
        .map_err(texto)?;
    emitir_status(&app, &repositorio_id);
    Ok(())
}

#[tauri::command]
pub async fn git_gitignore_ler(
    estado: State<'_, EstadoApp>,
    estado_git: State<'_, Arc<EstadoGit>>,
    repositorio_id: String,
) -> Result<EstadoGitignoreUi, String> {
    let repo = obter_repositorio(estado_git.pasta_dados(), &repositorio_id).map_err(texto)?;
    let (git, _) = executor_atual(&estado.alca_segredos);
    ler_gitignore_gerenciar(&git, &repo).await.map_err(texto)
}

#[tauri::command]
pub async fn git_gitignore_salvar(
    app: AppHandle,
    estado: State<'_, EstadoApp>,
    estado_git: State<'_, Arc<EstadoGit>>,
    repositorio_id: String,
    conteudo: String,
) -> Result<(), String> {
    let repo = obter_repositorio(estado_git.pasta_dados(), &repositorio_id).map_err(texto)?;
    let (git, _) = executor_atual(&estado.alca_segredos);
    salvar_gitignore_gerenciar(&git, &repo, &conteudo)
        .await
        .map_err(texto)?;
    emitir_status(&app, &repositorio_id);
    Ok(())
}

#[tauri::command]
pub async fn git_gitignore_adicionar(
    app: AppHandle,
    estado: State<'_, EstadoApp>,
    estado_git: State<'_, Arc<EstadoGit>>,
    repositorio_id: String,
    caminho_relativo: String,
) -> Result<ResultadoAdicionarGitignore, String> {
    let repo = obter_repositorio(estado_git.pasta_dados(), &repositorio_id).map_err(texto)?;
    let (git, _) = executor_atual(&estado.alca_segredos);
    let res = adicionar_ao_gitignore_gerenciar(&git, &repo, &caminho_relativo)
        .await
        .map_err(texto)?;
    emitir_status(&app, &repositorio_id);
    Ok(res)
}

#[tauri::command]
pub async fn git_provedor_links(
    estado: State<'_, EstadoApp>,
    estado_git: State<'_, Arc<EstadoGit>>,
    repositorio_id: String,
    arquivo_atual: Option<String>,
) -> Result<LinksProvedorUi, String> {
    let repo = obter_repositorio(estado_git.pasta_dados(), &repositorio_id).map_err(texto)?;
    let (git, _) = executor_atual(&estado.alca_segredos);
    gerar_links_provedor(&git, &repo, arquivo_atual.as_deref())
        .await
        .map_err(texto)
}

#[tauri::command]
pub async fn git_provedor_abrir_url(url: String) -> Result<(), String> {
    let limpa = url.trim();
    if !(limpa.starts_with("https://") || limpa.starts_with("http://")) {
        return Err("URL inválida: apenas endereços http(s) podem ser abertos.".to_string());
    }
    #[cfg(windows)]
    {
        std::process::Command::new("explorer")
            .arg(limpa)
            .spawn()
            .map_err(|e| format!("Não foi possível abrir o navegador: {e}"))?;
    }
    #[cfg(not(windows))]
    {
        std::process::Command::new("xdg-open")
            .arg(limpa)
            .spawn()
            .map_err(|e| format!("Não foi possível abrir o navegador: {e}"))?;
    }
    Ok(())
}

#[tauri::command]
pub async fn git_repositorio_apagar(
    app: AppHandle,
    estado_git: State<'_, Arc<EstadoGit>>,
    repositorio_id: String,
    confirmacao_nome: String,
) -> Result<ResultadoApagarRepositorio, String> {
    let res = apagar_repositorio_git(
        estado_git.pasta_dados(),
        &repositorio_id,
        &confirmacao_nome,
        true,
    )
    .map_err(texto)?;
    emitir_status(&app, &repositorio_id);
    Ok(res)
}
