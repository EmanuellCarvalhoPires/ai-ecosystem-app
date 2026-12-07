//! Comandos de integração com agentes, hooks, documentação, logs e scripts/skills.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use ai_ecosystem_core::agentes::{self, Agente};
use ai_ecosystem_core::config::{ConfigLogs, ConfigScripts};
use ai_ecosystem_core::configuracao_inicial::{self, AlvosConfiguracao};
use ai_ecosystem_core::documentacao::{PreviaInsercaoMarcadores, ResultadoArquivo};
use ai_ecosystem_core::integracao::{
    self, SaudeAgente, SituacaoHookInicio, SituacaoHooksLogs, TipoAgente, NOME_EXE_HOOK,
};
use ai_ecosystem_core::pastas;
use ai_ecosystem_core::servico::Servico;
use ai_ecosystem_core::skills_embutidas;
use ai_ecosystem_core::ErroNucleo;
use ai_ecosystem_logs::{AlcaLogs, RelatorioReconciliacao};
use ai_ecosystem_scripts::declarados::ScriptListado;
use ai_ecosystem_scripts::skills::RelatorioSkills;
use ai_ecosystem_scripts::AlcaScripts;
use serde::Serialize;
use tauri::State;

use crate::{texto, EstadoApp};

/// Caminho do executável do hook, ao lado do executável do app.
pub(crate) fn caminho_exe_hook() -> PathBuf {
    std::env::current_exe()
        .map(|exe| exe.with_file_name(NOME_EXE_HOOK))
        .unwrap_or_else(|_| PathBuf::from(NOME_EXE_HOOK))
}

/// Saúde da integração dos agentes, com a pasta pessoal e o hook ao lado do app.
fn saude_do_servico(servico: &Servico) -> Result<Vec<SaudeAgente>, String> {
    servico
        .saude_agentes(&integracao::pasta_pessoal(), &caminho_exe_hook())
        .map_err(texto)
}

/// Converte o id vindo da interface no tipo de agente.
fn tipo_agente(agente: &str) -> Result<TipoAgente, String> {
    TipoAgente::de_id(agente).ok_or_else(|| format!("Agente desconhecido: {agente}."))
}

/// AIE-59: instala (ou atualiza, se a versão embutida for mais nova) as skills embutidas no app,
/// como a `trabalhar-com-kanban`, nas pastas globais do Claude Code e do Antigravity detectados.
/// Roda numa thread própria, sem aviso nem ação do usuário; falhas só vão para o log.
fn instalar_skills_embutidas_em_segundo_plano() {
    std::thread::spawn(|| {
        for (relatorio, erro) in skills_embutidas::instalar_todas(&integracao::pasta_pessoal()) {
            if let Some(erro) = erro {
                eprintln!(
                    "ai-ecosystem-app: falha ao instalar a skill {} no {}: {erro}",
                    relatorio.skill, relatorio.agente
                );
            }
        }
    });
}

/// AIE-55: num cofre sem o marcador de "configurado", instala o questionário e o hook de
/// configuração inicial (Claude Code e Antigravity); com o marcador, garante que o hook saiu.
/// Melhor esforço: uma falha só vai para o log e nunca impede o app de abrir.
pub(crate) fn preparar_configuracao_inicial(servico: &Servico) {
    instalar_skills_embutidas_em_segundo_plano();
    let Some(config) = servico.config() else {
        return;
    };
    let alvos = AlvosConfiguracao::padrao(
        &config.pasta_cofre,
        &integracao::pasta_pessoal(),
        &caminho_exe_hook(),
        &servico.pasta_dados().join(pastas::PASTA_BACKUPS),
    );
    if let Err(erro) = configuracao_inicial::preparar(&alvos) {
        eprintln!("ai-ecosystem-app: falha ao preparar a configuração inicial do cofre: {erro}");
    }
}

#[tauri::command]
pub fn agentes_encontrados() -> Vec<Agente> {
    agentes::detectar()
}

#[tauri::command]
pub async fn saude_agentes(estado: State<'_, EstadoApp>) -> Result<Vec<SaudeAgente>, String> {
    let servico = estado.servico.lock().await;
    saude_do_servico(&servico)
}

#[tauri::command]
pub async fn apontar_agente(
    estado: State<'_, EstadoApp>,
    agente: String,
) -> Result<Vec<SaudeAgente>, String> {
    let tipo = tipo_agente(&agente)?;
    let servico = estado.servico.lock().await;
    servico
        .apontar_agente(tipo, &integracao::pasta_pessoal())
        .map_err(texto)?;
    saude_do_servico(&servico)
}

#[tauri::command]
pub async fn desconectar_agente(
    estado: State<'_, EstadoApp>,
    agente: String,
) -> Result<Vec<SaudeAgente>, String> {
    let tipo = tipo_agente(&agente)?;
    let servico = estado.servico.lock().await;
    servico
        .desconectar_agente(tipo, &integracao::pasta_pessoal())
        .map_err(texto)?;
    saude_do_servico(&servico)
}

#[tauri::command]
pub async fn instalar_hook(
    estado: State<'_, EstadoApp>,
    agente: String,
) -> Result<Vec<SaudeAgente>, String> {
    let tipo = tipo_agente(&agente)?;
    let servico = estado.servico.lock().await;
    servico
        .instalar_hook(tipo, &integracao::pasta_pessoal(), &caminho_exe_hook())
        .map_err(texto)?;
    saude_do_servico(&servico)
}

#[tauri::command]
pub async fn remover_hook(
    estado: State<'_, EstadoApp>,
    agente: String,
) -> Result<Vec<SaudeAgente>, String> {
    let tipo = tipo_agente(&agente)?;
    let servico = estado.servico.lock().await;
    servico
        .remover_hook(tipo, &integracao::pasta_pessoal())
        .map_err(texto)?;
    saude_do_servico(&servico)
}

#[tauri::command]
pub async fn gerar_documentacao(
    estado: State<'_, EstadoApp>,
) -> Result<Vec<ResultadoArquivo>, String> {
    let servico = estado.servico.lock().await;
    servico
        .gerar_documentacao(&integracao::pasta_pessoal())
        .map_err(texto)
}

#[tauri::command]
pub async fn previa_inserir_marcadores_documentacao(
    estado: State<'_, EstadoApp>,
    caminho: String,
) -> Result<PreviaInsercaoMarcadores, String> {
    let servico = estado.servico.lock().await;
    servico
        .previa_inserir_marcadores_documentacao(&integracao::pasta_pessoal(), Path::new(&caminho))
        .map_err(texto)
}

#[tauri::command]
pub async fn inserir_marcadores_documentacao(
    estado: State<'_, EstadoApp>,
    caminho: String,
) -> Result<ResultadoArquivo, String> {
    let servico = estado.servico.lock().await;
    servico
        .inserir_marcadores_documentacao(&integracao::pasta_pessoal(), Path::new(&caminho))
        .map_err(texto)
}

// Comandos do gerenciador de logs (M5).

/// Estado atual do sincronizador de logs e situação dos hooks do Claude Code.
#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
pub struct EstadoLogs {
    ativo: bool,
    modo: String,
    observando: bool,
    rastreadas: usize,
    ignoradas: usize,
    ultima_reconciliacao: Option<String>,
    ultimo_erro: Option<String>,
    pasta_saida: Option<String>,
    hooks: SituacaoHooksLogs,
}

fn hooks_logs_atuais(pasta_pessoal: &Path, exe_hook: &Path) -> SituacaoHooksLogs {
    let settings = integracao::caminho_settings_pessoal(pasta_pessoal);
    integracao::situacao_hooks_logs_claude(&settings, exe_hook)
}

fn montar_estado_logs(alca_logs: &AlcaLogs, pasta_pessoal: &Path, exe_hook: &Path) -> EstadoLogs {
    let hooks = hooks_logs_atuais(pasta_pessoal, exe_hook);
    let Some(valor) = alca_logs.estado() else {
        return EstadoLogs {
            ativo: false,
            modo: String::new(),
            observando: false,
            rastreadas: 0,
            ignoradas: 0,
            ultima_reconciliacao: None,
            ultimo_erro: None,
            pasta_saida: None,
            hooks,
        };
    };
    let opt_str_campo = |chave: &str| -> Option<String> {
        valor
            .get(chave)
            .and_then(serde_json::Value::as_str)
            .map(str::to_string)
    };
    let usize_campo = |chave: &str| -> usize {
        valor
            .get(chave)
            .and_then(serde_json::Value::as_u64)
            .and_then(|n| usize::try_from(n).ok())
            .unwrap_or(0)
    };
    EstadoLogs {
        ativo: valor
            .get("ativo")
            .and_then(serde_json::Value::as_bool)
            .unwrap_or(false),
        modo: opt_str_campo("modo").unwrap_or_default(),
        observando: valor
            .get("observando")
            .and_then(serde_json::Value::as_bool)
            .unwrap_or(false),
        rastreadas: usize_campo("rastreadas"),
        ignoradas: usize_campo("ignoradas"),
        ultima_reconciliacao: opt_str_campo("ultima_reconciliacao"),
        ultimo_erro: opt_str_campo("ultimo_erro"),
        pasta_saida: opt_str_campo("pasta_saida"),
        hooks,
    }
}

async fn atualizar_hooks_logs<F>(estado: &EstadoApp, acao: F) -> Result<SituacaoHooksLogs, String>
where
    F: FnOnce(&Path, &Path, &Path) -> ai_ecosystem_core::Resultado<()> + Send + 'static,
{
    let pasta_backups = {
        let servico = estado.servico.lock().await;
        servico.pasta_dados().join(pastas::PASTA_BACKUPS)
    };
    tokio::task::spawn_blocking(move || {
        let pessoal = integracao::pasta_pessoal();
        let settings = integracao::caminho_settings_pessoal(&pessoal);
        let exe = caminho_exe_hook();
        acao(&settings, &exe, &pasta_backups).map_err(texto)?;
        Ok(integracao::situacao_hooks_logs_claude(&settings, &exe))
    })
    .await
    .map_err(texto)?
}

#[tauri::command]
pub async fn estado_logs(estado: State<'_, EstadoApp>) -> Result<EstadoLogs, String> {
    let alca = Arc::clone(&estado.alcas.logs);
    tokio::task::spawn_blocking(move || {
        montar_estado_logs(&alca, &integracao::pasta_pessoal(), &caminho_exe_hook())
    })
    .await
    .map_err(texto)
}

#[tauri::command]
pub async fn config_logs(estado: State<'_, EstadoApp>) -> Result<ConfigLogs, String> {
    estado.servico.lock().await.logs().map_err(texto)
}

#[tauri::command]
pub async fn definir_config_logs(
    estado: State<'_, EstadoApp>,
    config: ConfigLogs,
) -> Result<ConfigLogs, String> {
    estado
        .servico
        .lock()
        .await
        .definir_logs(config)
        .map_err(texto)
}

#[tauri::command]
pub async fn situacao_hooks_logs(
    _estado: State<'_, EstadoApp>,
) -> Result<SituacaoHooksLogs, String> {
    tokio::task::spawn_blocking(|| {
        hooks_logs_atuais(&integracao::pasta_pessoal(), &caminho_exe_hook())
    })
    .await
    .map_err(texto)
}

#[tauri::command]
pub async fn instalar_hooks_logs(
    estado: State<'_, EstadoApp>,
) -> Result<SituacaoHooksLogs, String> {
    atualizar_hooks_logs(&estado, integracao::instalar_hooks_logs_claude).await
}

#[tauri::command]
pub async fn remover_hooks_logs(estado: State<'_, EstadoApp>) -> Result<SituacaoHooksLogs, String> {
    atualizar_hooks_logs(&estado, |settings, _exe, pasta_backups| {
        integracao::remover_hooks_logs_claude(settings, pasta_backups)
    })
    .await
}

#[tauri::command]
pub async fn reconciliar_logs(
    estado: State<'_, EstadoApp>,
    forcar: bool,
) -> Result<RelatorioReconciliacao, String> {
    let alca = Arc::clone(&estado.alcas.logs);
    tokio::task::spawn_blocking(move || alca.reconciliar_agora(forcar))
        .await
        .map_err(texto)
}

// Comandos do módulo de scripts, skills e perfil Sobre mim (M6).

/// Resumo do último relatório de sincronização de skills no estado do módulo.
#[derive(Debug, Clone, Default, Serialize, PartialEq, Eq)]
struct UltimoRelatorioSkills {
    mudancas: Vec<String>,
    erros: Vec<String>,
}

/// Situação dos hooks de início de sessão do Claude Code e do Antigravity.
#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
pub struct SituacoesHooksInicio {
    claude: SituacaoHookInicio,
    antigravity: SituacaoHookInicio,
}

/// Estado atual do módulo `ai-ecosystem-scripts` e dos hooks de início de sessão.
#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
pub struct EstadoScripts {
    ativo: bool,
    restricoes_ligadas: bool,
    pastas_permitidas: Vec<String>,
    timeout_maximo_segundos: u64,
    importado_do_plugin: bool,
    scripts: usize,
    skills_ativas: usize,
    observando: bool,
    ultima_sincronizacao: Option<String>,
    ultimo_relatorio: UltimoRelatorioSkills,
    ultimo_erro: Option<String>,
    interpretadores: BTreeMap<String, Option<String>>,
    hooks: SituacoesHooksInicio,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum AgenteHookInicio {
    Claude,
    Antigravity,
}

fn validar_agente_hook_inicio(agente: &str) -> Result<AgenteHookInicio, String> {
    match agente {
        "claude" => Ok(AgenteHookInicio::Claude),
        "antigravity" => Ok(AgenteHookInicio::Antigravity),
        _ => Err(format!(
            "Agente desconhecido para hook de início: {agente}."
        )),
    }
}

fn hooks_inicio_atuais(
    pasta_cofre: Option<&Path>,
    pasta_pessoal: &Path,
    exe_hook: &Path,
) -> SituacoesHooksInicio {
    let claude = match pasta_cofre {
        Some(cofre) => {
            let settings = integracao::caminho_settings_cofre(cofre);
            integracao::situacao_hook_inicio_claude(&settings, exe_hook)
        }
        None => SituacaoHookInicio {
            settings: String::new(),
            instalado: false,
            exe: exe_hook.display().to_string(),
            exe_existe: exe_hook.is_file(),
            scripts_antigos: false,
        },
    };
    let arquivo_ag = integracao::caminho_hooks_antigravity(pasta_pessoal);
    let antigravity = integracao::situacao_hook_inicio_antigravity(&arquivo_ag, exe_hook);
    SituacoesHooksInicio {
        claude,
        antigravity,
    }
}

fn montar_estado_scripts(
    alca_scripts: &AlcaScripts,
    pasta_cofre: Option<&Path>,
    pasta_pessoal: &Path,
    exe_hook: &Path,
) -> EstadoScripts {
    let hooks = hooks_inicio_atuais(pasta_cofre, pasta_pessoal, exe_hook);
    let Some(valor) = alca_scripts.estado() else {
        return EstadoScripts {
            ativo: false,
            restricoes_ligadas: false,
            pastas_permitidas: Vec::new(),
            timeout_maximo_segundos: 0,
            importado_do_plugin: false,
            scripts: 0,
            skills_ativas: 0,
            observando: false,
            ultima_sincronizacao: None,
            ultimo_relatorio: UltimoRelatorioSkills::default(),
            ultimo_erro: None,
            interpretadores: BTreeMap::new(),
            hooks,
        };
    };

    let opt_str_campo = |chave: &str| -> Option<String> {
        valor
            .get(chave)
            .and_then(serde_json::Value::as_str)
            .map(str::to_string)
    };
    let bool_campo = |chave: &str| -> bool {
        valor
            .get(chave)
            .and_then(serde_json::Value::as_bool)
            .unwrap_or(false)
    };
    let usize_campo = |chave: &str| -> usize {
        valor
            .get(chave)
            .and_then(serde_json::Value::as_u64)
            .and_then(|n| usize::try_from(n).ok())
            .unwrap_or(0)
    };
    let lista_str = |v: Option<&serde_json::Value>| -> Vec<String> {
        v.and_then(serde_json::Value::as_array)
            .map(|arr| {
                arr.iter()
                    .filter_map(serde_json::Value::as_str)
                    .map(str::to_string)
                    .collect()
            })
            .unwrap_or_default()
    };

    let mut interpretadores = BTreeMap::new();
    if let Some(mapa) = valor
        .get("interpretadores")
        .and_then(serde_json::Value::as_object)
    {
        for (chave, val) in mapa {
            interpretadores.insert(chave.clone(), val.as_str().map(str::to_string));
        }
    }

    let ultimo_relatorio = UltimoRelatorioSkills {
        mudancas: lista_str(
            valor
                .get("ultimo_relatorio")
                .and_then(|r| r.get("mudancas")),
        ),
        erros: lista_str(valor.get("ultimo_relatorio").and_then(|r| r.get("erros"))),
    };

    EstadoScripts {
        ativo: true,
        restricoes_ligadas: bool_campo("restricoes_ligadas"),
        pastas_permitidas: lista_str(valor.get("pastas_permitidas")),
        timeout_maximo_segundos: valor
            .get("timeout_maximo_segundos")
            .and_then(serde_json::Value::as_u64)
            .unwrap_or(0),
        importado_do_plugin: bool_campo("importado_do_plugin"),
        scripts: usize_campo("scripts"),
        skills_ativas: usize_campo("skills_ativas"),
        observando: bool_campo("observando"),
        ultima_sincronizacao: opt_str_campo("ultima_sincronizacao"),
        ultimo_relatorio,
        ultimo_erro: opt_str_campo("ultimo_erro"),
        interpretadores,
        hooks,
    }
}

fn executar_hook_inicio(
    agente: &str,
    instalar: bool,
    pasta_cofre: Option<&Path>,
    pasta_pessoal: &Path,
    exe_hook: &Path,
    pasta_backups: &Path,
) -> Result<SituacoesHooksInicio, String> {
    let alvo = validar_agente_hook_inicio(agente)?;
    let cofre = pasta_cofre.ok_or_else(|| texto(ErroNucleo::NaoConfigurado))?;
    match (alvo, instalar) {
        (AgenteHookInicio::Claude, true) => {
            let settings = integracao::caminho_settings_cofre(cofre);
            integracao::instalar_hook_inicio_claude(&settings, exe_hook, pasta_backups)
                .map_err(texto)?;
        }
        (AgenteHookInicio::Claude, false) => {
            let settings = integracao::caminho_settings_cofre(cofre);
            integracao::remover_hook_inicio_claude(&settings, pasta_backups).map_err(texto)?;
        }
        (AgenteHookInicio::Antigravity, true) => {
            let arquivo = integracao::caminho_hooks_antigravity(pasta_pessoal);
            integracao::instalar_hook_inicio_antigravity(&arquivo, exe_hook, pasta_backups)
                .map_err(texto)?;
        }
        (AgenteHookInicio::Antigravity, false) => {
            let arquivo = integracao::caminho_hooks_antigravity(pasta_pessoal);
            integracao::remover_hook_inicio_antigravity(&arquivo, pasta_backups).map_err(texto)?;
        }
    }
    Ok(hooks_inicio_atuais(Some(cofre), pasta_pessoal, exe_hook))
}

async fn atualizar_hook_inicio(
    estado: &EstadoApp,
    agente: String,
    instalar: bool,
) -> Result<SituacoesHooksInicio, String> {
    let (pasta_cofre, pasta_backups) = {
        let servico = estado.servico.lock().await;
        (
            servico.config().map(|c| c.pasta_cofre.clone()),
            servico.pasta_dados().join(pastas::PASTA_BACKUPS),
        )
    };
    tokio::task::spawn_blocking(move || {
        executar_hook_inicio(
            &agente,
            instalar,
            pasta_cofre.as_deref(),
            &integracao::pasta_pessoal(),
            &caminho_exe_hook(),
            &pasta_backups,
        )
    })
    .await
    .map_err(texto)?
}

#[tauri::command]
pub async fn estado_scripts(estado: State<'_, EstadoApp>) -> Result<EstadoScripts, String> {
    let pasta_cofre = {
        let servico = estado.servico.lock().await;
        servico.config().map(|c| c.pasta_cofre.clone())
    };
    let alca = Arc::clone(&estado.alcas.scripts);
    tokio::task::spawn_blocking(move || {
        montar_estado_scripts(
            &alca,
            pasta_cofre.as_deref(),
            &integracao::pasta_pessoal(),
            &caminho_exe_hook(),
        )
    })
    .await
    .map_err(texto)
}

#[tauri::command]
pub async fn config_scripts(estado: State<'_, EstadoApp>) -> Result<ConfigScripts, String> {
    if let Some(config) = estado.alcas.scripts.configuracao_efetiva() {
        return Ok(config);
    }
    estado.servico.lock().await.scripts().map_err(texto)
}

#[tauri::command]
pub async fn definir_config_scripts(
    estado: State<'_, EstadoApp>,
    mut config: ConfigScripts,
) -> Result<ConfigScripts, String> {
    config.importou_do_plugin = true;
    estado
        .servico
        .lock()
        .await
        .definir_scripts(config)
        .map_err(texto)
}

#[tauri::command]
pub async fn listar_scripts_permitidos(
    estado: State<'_, EstadoApp>,
) -> Result<Vec<ScriptListado>, String> {
    let alca = Arc::clone(&estado.alcas.scripts);
    tokio::task::spawn_blocking(move || alca.listar_scripts())
        .await
        .map_err(texto)
}

#[tauri::command]
pub async fn sincronizar_skills_agora(
    estado: State<'_, EstadoApp>,
) -> Result<RelatorioSkills, String> {
    let alca = Arc::clone(&estado.alcas.scripts);
    tokio::task::spawn_blocking(move || alca.sincronizar_agora())
        .await
        .map_err(texto)
}

#[tauri::command]
pub async fn situacao_hooks_inicio(
    estado: State<'_, EstadoApp>,
) -> Result<SituacoesHooksInicio, String> {
    let pasta_cofre = {
        let servico = estado.servico.lock().await;
        servico.config().map(|c| c.pasta_cofre.clone())
    };
    tokio::task::spawn_blocking(move || {
        hooks_inicio_atuais(
            pasta_cofre.as_deref(),
            &integracao::pasta_pessoal(),
            &caminho_exe_hook(),
        )
    })
    .await
    .map_err(texto)
}

#[tauri::command]
pub async fn instalar_hook_inicio(
    estado: State<'_, EstadoApp>,
    agente: String,
) -> Result<SituacoesHooksInicio, String> {
    atualizar_hook_inicio(&estado, agente, true).await
}

#[tauri::command]
pub async fn remover_hook_inicio(
    estado: State<'_, EstadoApp>,
    agente: String,
) -> Result<SituacoesHooksInicio, String> {
    atualizar_hook_inicio(&estado, agente, false).await
}

#[cfg(test)]
mod testes {
    use super::*;
    use crate::testes_suporte::{porta_livre, PastaTemp};
    use crate::{criar_servico_app, AlcasModulos};

    #[test]
    fn exe_hook_ao_lado_do_app() {
        let caminho = caminho_exe_hook();
        assert!(caminho.ends_with("ai-ecosystem-hook.exe"));
        assert_eq!(
            caminho.file_name().and_then(|nome| nome.to_str()),
            Some("ai-ecosystem-hook.exe")
        );
    }

    #[tokio::test]
    async fn estado_logs_travado_devolve_inativo() {
        let temp = PastaTemp::nova("logs-travado");
        let dados = temp.raiz.join("dados");
        let cofre = temp.raiz.join("cofre");
        let pessoal = temp.raiz.join("pessoal");
        std::fs::create_dir_all(&dados).expect("criar dados");
        std::fs::create_dir_all(&cofre).expect("criar cofre");
        std::fs::create_dir_all(&pessoal).expect("criar pessoal");
        let exe = temp.raiz.join(NOME_EXE_HOOK);

        let alca_vazia = AlcaLogs::nova();
        let inicial = montar_estado_logs(&alca_vazia, &pessoal, &exe);
        assert!(!inicial.ativo);
        assert!(inicial.modo.is_empty());
        assert!(!inicial.observando);
        assert_eq!(inicial.rastreadas, 0);
        assert_eq!(inicial.ignoradas, 0);
        assert!(inicial.ultima_reconciliacao.is_none());
        assert!(inicial.ultimo_erro.is_none());
        assert!(inicial.pasta_saida.is_none());
        assert!(!inicial.hooks.instalado);
        assert!(!inicial.hooks.exe_existe);

        // Após configurar e travar, a alça volta a ser limpa e estado continua inativo.
        let alcas = AlcasModulos::novas();
        let alca_logs = Arc::clone(&alcas.logs);
        let mut servico = criar_servico_app(dados, &alcas).expect("criar servico do app");
        servico
            .configurar(cofre, porta_livre(), "senha-inicial-123")
            .await
            .expect("configurar");
        assert!(alca_logs.estado().is_some());

        servico.travar().await.expect("travar");
        let travado = montar_estado_logs(&alca_logs, &pessoal, &exe);
        assert!(!travado.ativo);
        assert!(travado.modo.is_empty());
        assert_eq!(travado.rastreadas, 0);
        assert_eq!(travado.ignoradas, 0);
    }

    #[tokio::test]
    async fn estado_scripts_travado_devolve_inativo() {
        let temp = PastaTemp::nova("scripts-travado");
        let dados = temp.raiz.join("dados");
        let cofre = temp.raiz.join("cofre");
        let pessoal = temp.raiz.join("pessoal");
        std::fs::create_dir_all(&dados).expect("criar dados");
        std::fs::create_dir_all(&cofre).expect("criar cofre");
        std::fs::create_dir_all(&pessoal).expect("criar pessoal");
        let exe = temp.raiz.join(NOME_EXE_HOOK);

        let alca_vazia = AlcaScripts::nova();
        let inicial = montar_estado_scripts(&alca_vazia, Some(&cofre), &pessoal, &exe);
        assert!(!inicial.ativo);
        assert!(!inicial.restricoes_ligadas);
        assert!(inicial.pastas_permitidas.is_empty());
        assert_eq!(inicial.scripts, 0);
        assert_eq!(inicial.skills_ativas, 0);
        assert!(!inicial.observando);
        assert!(inicial.ultima_sincronizacao.is_none());
        assert!(inicial.ultimo_erro.is_none());
        assert!(inicial.interpretadores.is_empty());
        assert!(!inicial.hooks.claude.instalado);
        assert!(!inicial.hooks.antigravity.instalado);

        let alcas = AlcasModulos::novas();
        let alca_scripts = Arc::clone(&alcas.scripts);
        let mut servico = criar_servico_app(dados, &alcas).expect("criar servico do app");
        servico
            .configurar(cofre.clone(), porta_livre(), "senha-inicial-123")
            .await
            .expect("configurar");
        assert!(alca_scripts.estado().is_some());
        let aberto = montar_estado_scripts(&alca_scripts, Some(&cofre), &pessoal, &exe);
        assert!(aberto.ativo);

        servico.travar().await.expect("travar");
        let travado = montar_estado_scripts(&alca_scripts, Some(&cofre), &pessoal, &exe);
        assert!(!travado.ativo);
        assert_eq!(travado.scripts, 0);
        assert_eq!(travado.skills_ativas, 0);
    }

    #[test]
    fn instalar_hook_inicio_recusa_agente_desconhecido() {
        assert!(validar_agente_hook_inicio("gemini").is_err());
        assert!(validar_agente_hook_inicio("outro").is_err());
        assert_eq!(
            validar_agente_hook_inicio("claude"),
            Ok(AgenteHookInicio::Claude)
        );
        assert_eq!(
            validar_agente_hook_inicio("antigravity"),
            Ok(AgenteHookInicio::Antigravity)
        );

        let temp = PastaTemp::nova("hook-inicio-agente");
        let cofre = temp.raiz.join("cofre");
        let pessoal = temp.raiz.join("pessoal");
        let backups = temp.raiz.join("backups");
        let exe = temp.raiz.join(NOME_EXE_HOOK);
        assert!(
            executar_hook_inicio("gemini", true, Some(&cofre), &pessoal, &exe, &backups).is_err()
        );
    }
}
