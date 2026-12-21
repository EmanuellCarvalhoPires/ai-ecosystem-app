//! Comandos do módulo nativo Aprendizado (AIE-246): estado da Memória curada, migração assistida
//! do perfil "Sobre mim" para `USER.md`, Fonte Única da Verdade no Claude Code e no Codex e
//! desfazer pelo Registro de mutações. A tela vem no AIE-250; aqui só os adapters finos.
//! AIE-249: configuração, estado e disparo manual do Revisor em segundo plano, desfazer por
//! rodada e as contas disponíveis para a fila (só nomes de segredos, nunca valores).
//! AIE-251/AIE-252: Curador (estado, configuração, Fase 1 com prévia, prévia e aplicação da
//! Fase 2), ciclo de vida das skills (adotar, arquivar, restaurar, skills manuais) e teste de
//! conta da fila.

use std::path::PathBuf;
use std::sync::Arc;

use ai_ecosystem_aprendizado::config::{ConfigCurador, ConfigRevisor, Orcamentos};
use ai_ecosystem_aprendizado::curador::consolidacao::{PlanoConsolidacao, RelatorioConsolidacao};
use ai_ecosystem_aprendizado::curador::{EstadoCurador, RelatorioFase1};
use ai_ecosystem_aprendizado::interface::{DetalheMutacao, MemoriaProjeto};
use ai_ecosystem_aprendizado::memoria::{EstadoEscopo, ResultadoMutacao};
use ai_ecosystem_aprendizado::migracao::PreviaMigracao;
use ai_ecosystem_aprendizado::recall::{EstadoRecall, RelatorioIndexacao};
use ai_ecosystem_aprendizado::registro::{EntradaMutacao, ResultadoDesfazer};
use ai_ecosystem_aprendizado::revisor::executor::{ContaCli, ContasDisponiveis};
use ai_ecosystem_aprendizado::revisor::{
    EstadoRevisor, RelatorioCiclo, RelatorioRodada, TesteConta,
};
use ai_ecosystem_aprendizado::skills::espelho::SituacaoEspelho;
use ai_ecosystem_aprendizado::skills::telemetria::Telemetria;
use ai_ecosystem_aprendizado::skills::StatusSkill;
use ai_ecosystem_aprendizado::ssot::{RelatorioSsot, SituacaoSsot};
use ai_ecosystem_aprendizado::ModuloAprendizado;
use ai_ecosystem_core::integracao;
use tauri::State;

use crate::{texto, EstadoApp};

/// Origem gravada no Registro de mutações para ações feitas pela interface.
const ORIGEM_USUARIO: &str = "usuario";

fn modulo(estado: &EstadoApp) -> Result<Arc<ModuloAprendizado>, String> {
    estado
        .alcas
        .aprendizado
        .obter()
        .ok_or_else(|| "O módulo Aprendizado não está aberto: destrave o app.".to_string())
}

/// Pasta do perfil "Sobre mim" configurada (Scripts), com o padrão quando não houver.
async fn pasta_perfil(estado: &EstadoApp) -> String {
    if let Some(config) = estado.alcas.scripts.configuracao_efetiva() {
        return config.perfil_pasta;
    }
    estado
        .servico
        .lock()
        .await
        .scripts()
        .map(|c| c.perfil_pasta)
        .unwrap_or_else(|_| "Sobre mim".to_string())
}

#[tauri::command]
pub async fn aprendizado_estado_memoria(
    estado: State<'_, EstadoApp>,
    repo: Option<String>,
    projeto: Option<String>,
    entradas: Option<bool>,
) -> Result<Vec<EstadoEscopo>, String> {
    let modulo = modulo(&estado)?;
    tokio::task::spawn_blocking(move || {
        modulo.estado_memoria(
            projeto.as_deref(),
            repo.map(PathBuf::from).as_deref(),
            entradas.unwrap_or(false),
        )
    })
    .await
    .map_err(texto)?
    .map_err(texto)
}

#[tauri::command]
pub async fn aprendizado_previa_migracao(
    estado: State<'_, EstadoApp>,
) -> Result<PreviaMigracao, String> {
    let modulo = modulo(&estado)?;
    let pasta = pasta_perfil(&estado).await;
    tokio::task::spawn_blocking(move || modulo.previa_migracao(&pasta))
        .await
        .map_err(texto)?
        .map_err(texto)
}

#[tauri::command]
pub async fn aprendizado_aplicar_migracao(
    estado: State<'_, EstadoApp>,
    selecao: Option<Vec<String>>,
) -> Result<ResultadoMutacao, String> {
    let modulo = modulo(&estado)?;
    let pasta = pasta_perfil(&estado).await;
    tokio::task::spawn_blocking(move || modulo.aplicar_migracao(&pasta, selecao))
        .await
        .map_err(texto)?
        .map_err(texto)
}

#[tauri::command]
pub async fn aprendizado_situacao_ssot(
    estado: State<'_, EstadoApp>,
) -> Result<SituacaoSsot, String> {
    let modulo = modulo(&estado)?;
    tokio::task::spawn_blocking(move || modulo.situacao_ssot(&integracao::pasta_pessoal()))
        .await
        .map_err(texto)
}

#[tauri::command]
pub async fn aprendizado_definir_ssot(
    estado: State<'_, EstadoApp>,
    ligar: bool,
) -> Result<RelatorioSsot, String> {
    let modulo = modulo(&estado)?;
    tokio::task::spawn_blocking(move || modulo.definir_ssot(&integracao::pasta_pessoal(), ligar))
        .await
        .map_err(texto)?
        .map_err(texto)
}

#[tauri::command]
pub async fn aprendizado_historico(
    estado: State<'_, EstadoApp>,
) -> Result<Vec<EntradaMutacao>, String> {
    let modulo = modulo(&estado)?;
    tokio::task::spawn_blocking(move || modulo.historico())
        .await
        .map_err(texto)?
        .map_err(texto)
}

#[tauri::command]
pub async fn aprendizado_desfazer(
    estado: State<'_, EstadoApp>,
    id: String,
) -> Result<ResultadoDesfazer, String> {
    let modulo = modulo(&estado)?;
    tokio::task::spawn_blocking(move || modulo.desfazer(&id, ORIGEM_USUARIO))
        .await
        .map_err(texto)?
        .map_err(texto)
}

/// AIE-247: situação do índice do Recall episódico.
#[tauri::command]
pub async fn aprendizado_estado_recall(
    estado: State<'_, EstadoApp>,
) -> Result<EstadoRecall, String> {
    let modulo = modulo(&estado)?;
    tokio::task::spawn_blocking(move || modulo.estado_recall())
        .await
        .map_err(texto)
}

/// AIE-247: varredura incremental do Recall episódico agora.
#[tauri::command]
pub async fn aprendizado_indexar_sessoes(
    estado: State<'_, EstadoApp>,
) -> Result<RelatorioIndexacao, String> {
    let modulo = modulo(&estado)?;
    tokio::task::spawn_blocking(move || modulo.indexar_sessoes())
        .await
        .map_err(texto)?
}

/// AIE-248: Skills aprendidas globais (e do Repositório, se dado) com telemetria e espelhos.
/// AIE-252: com `manuais`, junta as skills manuais que podem ser adotadas.
#[tauri::command]
pub async fn aprendizado_estado_skills(
    estado: State<'_, EstadoApp>,
    repo: Option<String>,
    arquivadas: Option<bool>,
    manuais: Option<bool>,
) -> Result<Vec<StatusSkill>, String> {
    let modulo = modulo(&estado)?;
    tokio::task::spawn_blocking(move || {
        let repo = repo.map(PathBuf::from);
        let mut lista = modulo.estado_skills(repo.as_deref(), arquivadas.unwrap_or(false))?;
        if manuais.unwrap_or(false) {
            lista.extend(modulo.skills_manuais(repo.as_deref())?);
        }
        Ok(lista)
    })
    .await
    .map_err(texto)?
}

/// AIE-251: adota uma skill manual (ou do `/learn`) para a curadoria.
#[tauri::command]
pub async fn aprendizado_adotar_skill(
    estado: State<'_, EstadoApp>,
    nome: String,
    repo: Option<String>,
) -> Result<serde_json::Value, String> {
    let modulo = modulo(&estado)?;
    tokio::task::spawn_blocking(move || {
        modulo.adotar_skill(&nome, repo.map(PathBuf::from).as_deref(), ORIGEM_USUARIO)
    })
    .await
    .map_err(texto)?
}

/// AIE-251: arquiva uma Skill aprendida em `.archive/` (recuperável).
#[tauri::command]
pub async fn aprendizado_arquivar_skill(
    estado: State<'_, EstadoApp>,
    nome: String,
    repo: Option<String>,
) -> Result<serde_json::Value, String> {
    let modulo = modulo(&estado)?;
    tokio::task::spawn_blocking(move || {
        modulo.arquivar_skill(&nome, repo.map(PathBuf::from).as_deref(), ORIGEM_USUARIO)
    })
    .await
    .map_err(texto)?
}

/// AIE-251: restaura uma skill do arquivo morto (`pasta` = nome da pasta em `.archive/`).
#[tauri::command]
pub async fn aprendizado_restaurar_skill(
    estado: State<'_, EstadoApp>,
    pasta: String,
    repo: Option<String>,
) -> Result<serde_json::Value, String> {
    let modulo = modulo(&estado)?;
    tokio::task::spawn_blocking(move || {
        modulo.restaurar_skill(&pasta, repo.map(PathBuf::from).as_deref(), ORIGEM_USUARIO)
    })
    .await
    .map_err(texto)?
}

/// AIE-251: situação do Curador (configuração, última Fase 1, plano da Fase 2).
#[tauri::command]
pub async fn aprendizado_estado_curador(
    estado: State<'_, EstadoApp>,
) -> Result<EstadoCurador, String> {
    let modulo = modulo(&estado)?;
    tokio::task::spawn_blocking(move || modulo.curador().estado())
        .await
        .map_err(texto)
}

/// AIE-251: grava a configuração do Curador (com os limites presos).
#[tauri::command]
pub async fn aprendizado_definir_config_curador(
    estado: State<'_, EstadoApp>,
    config: ConfigCurador,
) -> Result<ConfigCurador, String> {
    let modulo = modulo(&estado)?;
    tokio::task::spawn_blocking(move || {
        let mut atual = modulo.config();
        atual.curador = config;
        modulo.salvar_config(&atual).map_err(texto)?;
        Ok(modulo.config().curador)
    })
    .await
    .map_err(texto)?
}

/// AIE-251: Fase 1 agora (`aplicar: false` = só a prévia).
#[tauri::command]
pub async fn aprendizado_curador_fase1(
    estado: State<'_, EstadoApp>,
    aplicar: bool,
    repo: Option<String>,
) -> Result<RelatorioFase1, String> {
    let modulo = modulo(&estado)?;
    tokio::task::spawn_blocking(move || {
        modulo.curador().rodar_fase1(
            chrono::Utc::now(),
            aplicar,
            false,
            repo.map(PathBuf::from).as_deref(),
        )
    })
    .await
    .map_err(texto)
}

/// AIE-251: prévia (dry-run) da Fase 2 (bloqueia até a CLI responder).
#[tauri::command]
pub async fn aprendizado_curador_previa(
    estado: State<'_, EstadoApp>,
    repo: Option<String>,
) -> Result<PlanoConsolidacao, String> {
    let modulo = modulo(&estado)?;
    tokio::task::spawn_blocking(move || {
        modulo
            .curador()
            .previa_consolidacao(repo.map(PathBuf::from).as_deref())
    })
    .await
    .map_err(texto)?
}

/// AIE-251: aplica o plano da última prévia da Fase 2.
#[tauri::command]
pub async fn aprendizado_curador_aplicar(
    estado: State<'_, EstadoApp>,
    plano: String,
) -> Result<RelatorioConsolidacao, String> {
    let modulo = modulo(&estado)?;
    tokio::task::spawn_blocking(move || modulo.curador().aplicar_consolidacao(&plano))
        .await
        .map_err(texto)?
}

/// AIE-252: testa uma conta da fila com um pedido mínimo (sem expor token).
#[tauri::command]
pub async fn aprendizado_testar_conta(
    estado: State<'_, EstadoApp>,
    conta: ContaCli,
) -> Result<TesteConta, String> {
    let modulo = modulo(&estado)?;
    tokio::task::spawn_blocking(move || modulo.revisor().testar_conta(&conta))
        .await
        .map_err(texto)
}

/// AIE-248: ressincroniza os espelhos das Skills aprendidas (skills manuais nunca são tocadas).
#[tauri::command]
pub async fn aprendizado_sincronizar_skills(
    estado: State<'_, EstadoApp>,
    repo: Option<String>,
) -> Result<Vec<SituacaoEspelho>, String> {
    let modulo = modulo(&estado)?;
    tokio::task::spawn_blocking(move || {
        modulo.sincronizar_skills(repo.map(PathBuf::from).as_deref())
    })
    .await
    .map_err(texto)?
}

/// AIE-248: fixa (`pinned`) ou trava (`locked`) uma Skill aprendida.
#[tauri::command]
pub async fn aprendizado_marcar_skill(
    estado: State<'_, EstadoApp>,
    nome: String,
    repo: Option<String>,
    fixada: Option<bool>,
    travada: Option<bool>,
) -> Result<Telemetria, String> {
    let modulo = modulo(&estado)?;
    tokio::task::spawn_blocking(move || {
        modulo.marcar_skill(&nome, repo.map(PathBuf::from).as_deref(), fixada, travada)
    })
    .await
    .map_err(texto)?
}

/// AIE-249: configuração do Revisor em segundo plano (fila de contas, limiares, ociosidade).
#[tauri::command]
pub async fn aprendizado_config_revisor(
    estado: State<'_, EstadoApp>,
) -> Result<ConfigRevisor, String> {
    let modulo = modulo(&estado)?;
    Ok(modulo.config().revisor)
}

/// AIE-249: grava a configuração do Revisor (validada e com os limites presos).
#[tauri::command]
pub async fn aprendizado_definir_config_revisor(
    estado: State<'_, EstadoApp>,
    config: ConfigRevisor,
) -> Result<ConfigRevisor, String> {
    let modulo = modulo(&estado)?;
    tokio::task::spawn_blocking(move || {
        let mut atual = modulo.config();
        atual.revisor = config;
        modulo.salvar_config(&atual).map_err(texto)?;
        Ok(modulo.config().revisor)
    })
    .await
    .map_err(texto)?
}

/// AIE-249: situação do Revisor (fila, pendências de aprovação, última rodada, contas).
#[tauri::command]
pub async fn aprendizado_estado_revisor(
    estado: State<'_, EstadoApp>,
) -> Result<EstadoRevisor, String> {
    let modulo = modulo(&estado)?;
    tokio::task::spawn_blocking(move || modulo.revisor().estado())
        .await
        .map_err(texto)
}

/// AIE-249: "Revisar agora" (bloqueia até a CLI responder; sem sessão, usa a mais recente).
#[tauri::command]
pub async fn aprendizado_revisar_agora(
    estado: State<'_, EstadoApp>,
    agente: Option<String>,
    sessao: Option<String>,
) -> Result<RelatorioCiclo, String> {
    let modulo = modulo(&estado)?;
    tokio::task::spawn_blocking(move || {
        modulo
            .revisor()
            .revisar_agora(agente.as_deref(), sessao.as_deref())
    })
    .await
    .map_err(texto)?
}

/// AIE-249: últimas rodadas do Revisor, da mais nova para a mais antiga.
#[tauri::command]
pub async fn aprendizado_rodadas_revisor(
    estado: State<'_, EstadoApp>,
    limite: Option<usize>,
) -> Result<Vec<RelatorioRodada>, String> {
    let modulo = modulo(&estado)?;
    tokio::task::spawn_blocking(move || modulo.revisor().rodadas(limite.unwrap_or(50).min(500)))
        .await
        .map_err(texto)
}

/// AIE-249: desfaz uma rodada inteira do Registro de mutações.
#[tauri::command]
pub async fn aprendizado_desfazer_rodada(
    estado: State<'_, EstadoApp>,
    rodada: String,
) -> Result<Vec<ResultadoDesfazer>, String> {
    let modulo = modulo(&estado)?;
    tokio::task::spawn_blocking(move || modulo.desfazer_rodada(&rodada, ORIGEM_USUARIO))
        .await
        .map_err(texto)?
}

/// AIE-249: CLIs instaladas e nomes dos tokens do Claude Code no cofre de segredos.
#[tauri::command]
pub async fn aprendizado_contas_disponiveis(
    estado: State<'_, EstadoApp>,
) -> Result<ContasDisponiveis, String> {
    let modulo = modulo(&estado)?;
    tokio::task::spawn_blocking(move || modulo.contas_disponiveis())
        .await
        .map_err(texto)
}

/// AIE-250: memórias de Projeto e de Repositório que já existem no cofre.
#[tauri::command]
pub async fn aprendizado_memorias_projetos(
    estado: State<'_, EstadoApp>,
) -> Result<Vec<MemoriaProjeto>, String> {
    let modulo = modulo(&estado)?;
    tokio::task::spawn_blocking(move || modulo.memorias_de_projetos())
        .await
        .map_err(texto)
}

/// AIE-250: estado com as entradas de um arquivo da Memória curada (caminho relativo ao cofre).
#[tauri::command]
pub async fn aprendizado_estado_arquivo_memoria(
    estado: State<'_, EstadoApp>,
    relativo: String,
) -> Result<EstadoEscopo, String> {
    let modulo = modulo(&estado)?;
    tokio::task::spawn_blocking(move || modulo.estado_de_relativo(&relativo))
        .await
        .map_err(texto)?
        .map_err(texto)
}

/// AIE-250: edita a Memória curada pela interface (`add`, `patch`, `remove`), com orçamento,
/// varredura de segurança e Registro de mutações.
#[tauri::command]
pub async fn aprendizado_mutar_memoria(
    estado: State<'_, EstadoApp>,
    relativo: String,
    operacoes: Vec<serde_json::Value>,
) -> Result<ResultadoMutacao, String> {
    let modulo = modulo(&estado)?;
    tokio::task::spawn_blocking(move || modulo.mutar_pela_interface(&relativo, &operacoes))
        .await
        .map_err(texto)?
        .map_err(texto)
}

/// AIE-250: antes e depois de uma entrada do Registro de mutações.
#[tauri::command]
pub async fn aprendizado_detalhe_mutacao(
    estado: State<'_, EstadoApp>,
    id: String,
) -> Result<DetalheMutacao, String> {
    let modulo = modulo(&estado)?;
    tokio::task::spawn_blocking(move || modulo.detalhe_mutacao(&id))
        .await
        .map_err(texto)?
        .map_err(texto)
}

/// AIE-250: orçamentos de caracteres da Memória curada.
#[tauri::command]
pub async fn aprendizado_orcamentos(estado: State<'_, EstadoApp>) -> Result<Orcamentos, String> {
    let modulo = modulo(&estado)?;
    Ok(modulo.config().orcamentos)
}

/// AIE-250: grava os orçamentos (cada um entre o mínimo e o máximo aceitos).
#[tauri::command]
pub async fn aprendizado_definir_orcamentos(
    estado: State<'_, EstadoApp>,
    orcamentos: Orcamentos,
) -> Result<Orcamentos, String> {
    let modulo = modulo(&estado)?;
    tokio::task::spawn_blocking(move || {
        let mut atual = modulo.config();
        atual.orcamentos = orcamentos;
        modulo.salvar_config(&atual).map_err(texto)?;
        Ok(modulo.config().orcamentos)
    })
    .await
    .map_err(texto)?
}
