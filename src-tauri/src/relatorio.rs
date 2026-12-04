//! Comandos do relatório de uso (AIE-64): configuração e aviso da primeira abertura, eventos de
//! uso da interface, bugs reportados e exportação do zip. Nada é enviado pela rede.

use std::path::PathBuf;
use std::sync::Mutex;
use std::time::Duration;

use ai_ecosystem_core::config::Config;
use ai_ecosystem_core::integracao::pasta_pessoal;
use ai_ecosystem_core::pastas::{self, pasta_dados};
use ai_ecosystem_core::uso::BancoUso;
use ai_ecosystem_logs::antigravity_sync::homes_antigravity;
use ai_ecosystem_relatorio::armazem::Armazem;
use ai_ecosystem_relatorio::bugs::{self, Bug};
use ai_ecosystem_relatorio::coleta::{self, Fontes, ResumoColeta};
use ai_ecosystem_relatorio::config::{formatar, pasta_relatorio, ConfigRelatorio};
use ai_ecosystem_relatorio::exportar::{self, OpcoesExportacao, ResultadoExportacao};
use ai_ecosystem_relatorio::{aplicar_coleta, registrar_evento, ARQUIVO_BANCO};
use chrono::Utc;
use serde::Serialize;
use tauri::AppHandle;
use tauri_plugin_dialog::DialogExt;

use super::notas::em_segundo_plano;

/// Intervalo entre as coletas automáticas das conversas enquanto o app está aberto.
const INTERVALO_COLETA: Duration = Duration::from_secs(6 * 60 * 60);
/// Espera antes da primeira coleta, para não disputar disco com a abertura do app.
const ESPERA_PRIMEIRA_COLETA: Duration = Duration::from_secs(90);
/// Tipos de evento aceitos da interface.
const TIPOS_EVENTO: &[&str] = &["app", "modulo", "aba", "tempo_ativo"];

/// Uma coleta por vez (a automática e a da exportação podem coincidir).
static TRAVA_COLETA: Mutex<()> = Mutex::new(());

/// Estado do relatório para a interface.
#[derive(Debug, Serialize)]
pub struct EstadoRelatorio {
    pub config: ConfigRelatorio,
    /// Nome de usuário do Windows, para preencher o nome da pessoa no aviso.
    pub usuario_sistema: String,
    /// Pasta em que o relatório fica guardado.
    pub pasta: String,
    pub pedidos: i64,
    pub bugs: usize,
}

fn usuario_sistema() -> String {
    std::env::var("USERNAME")
        .or_else(|_| std::env::var("USER"))
        .unwrap_or_default()
}

fn montar_estado() -> Result<EstadoRelatorio, String> {
    let dados = pasta_dados();
    let config = ConfigRelatorio::carregar(&dados);
    let banco = pasta_relatorio(&dados).join(ARQUIVO_BANCO);
    let pedidos = if banco.exists() {
        Armazem::abrir(&banco)?.contar_pedidos()?
    } else {
        0
    };
    Ok(EstadoRelatorio {
        config,
        usuario_sistema: usuario_sistema(),
        pasta: pasta_relatorio(&dados).display().to_string(),
        pedidos,
        bugs: bugs::listar_bugs(&dados).len(),
    })
}

/// Onde estão os logs dos agentes e o cofre, pela configuração do app.
fn fontes() -> Fontes {
    let pessoal = pasta_pessoal();
    let config = Config::carregar(&pasta_dados()).ok().flatten();
    let pasta_claude = config
        .as_ref()
        .and_then(|c| c.logs.pasta_claude.clone())
        .unwrap_or_else(|| pessoal.join(".claude"));
    Fontes {
        pasta_claude,
        homes_antigravity: homes_antigravity(&pessoal),
        pasta_cofre: config.map(|c| c.pasta_cofre),
        pasta_projetos_grok: Some(ai_ecosystem_logs::grok::pasta_projetos_grok(&pessoal)),
    }
}

/// Coleta as conversas novas (com a coleta ligada) e grava o momento da última coleta.
fn coletar_agora() -> Result<ResumoColeta, String> {
    let _trava = TRAVA_COLETA.lock().unwrap_or_else(|e| e.into_inner());
    let dados = pasta_dados();
    let mut config = ConfigRelatorio::carregar(&dados);
    if !config.coleta_ligada {
        return Ok(ResumoColeta::default());
    }
    let agora = Utc::now();
    config.garantir_inicio(&agora);
    let resumo = coleta::coletar(&dados, &fontes(), &config, agora)?;
    config.ultima_coleta = Some(formatar(&agora));
    config.salvar(&dados)?;
    Ok(resumo)
}

/// Na abertura do app: aplica o interruptor, copia uma vez as chamadas já registradas para os
/// agregados, conta a abertura e agenda as coletas das conversas em segundo plano.
pub fn iniciar() {
    let dados = pasta_dados();
    let mut config = ConfigRelatorio::carregar(&dados);
    aplicar_coleta(config.coleta_ligada);
    if !config.coleta_ligada {
        return;
    }
    if config.garantir_inicio(&Utc::now()) {
        let _ = config.salvar(&dados);
    }
    // Fora da thread da janela: a cópia inicial das chamadas antigas não pode travar a abertura.
    let caminho_uso = dados.join(pastas::ARQUIVO_USO);
    let _ = std::thread::Builder::new()
        .name("relatorio-agregados".to_string())
        .spawn(move || {
            if let Ok(banco) = BancoUso::abrir(&caminho_uso) {
                let _ = banco.iniciar_agregados(Utc::now());
            }
        });
    let _ = registrar_evento(&dados, &config, "app", "aberto", 1);
    let _ = std::thread::Builder::new()
        .name("relatorio-coleta".to_string())
        .spawn(|| {
            std::thread::sleep(ESPERA_PRIMEIRA_COLETA);
            loop {
                if let Err(erro) = coletar_agora() {
                    eprintln!("ai-ecosystem-app: coleta do relatório falhou: {erro}");
                }
                std::thread::sleep(INTERVALO_COLETA);
            }
        });
}

/// Estado do relatório (configuração, pasta, contagens e usuário do Windows).
#[tauri::command]
pub async fn relatorio_estado() -> Result<EstadoRelatorio, String> {
    em_segundo_plano(montar_estado).await
}

/// Muda o interruptor da coleta, o nome da pessoa ou marca o aviso como visto.
#[tauri::command]
pub async fn relatorio_definir(
    coleta_ligada: Option<bool>,
    nome_pessoa: Option<String>,
    aviso_visto: Option<bool>,
) -> Result<EstadoRelatorio, String> {
    em_segundo_plano(move || {
        let dados = pasta_dados();
        let mut config = ConfigRelatorio::carregar(&dados);
        let agora = Utc::now();
        if let Some(nome) = nome_pessoa {
            let nome = nome.trim();
            if nome.chars().count() > 120 {
                return Err("O nome passa de 120 caracteres.".to_string());
            }
            config.nome_pessoa = nome.to_string();
        }
        if let Some(visto) = aviso_visto {
            config.aviso_visto = visto;
        }
        if let Some(ligada) = coleta_ligada {
            config.definir_coleta(ligada, &agora);
            aplicar_coleta(ligada);
            if ligada {
                if let Ok(banco) = BancoUso::abrir(&dados.join(pastas::ARQUIVO_USO)) {
                    let _ = banco.iniciar_agregados(agora);
                }
            }
        }
        config.garantir_inicio(&agora);
        config.salvar(&dados)?;
        montar_estado()
    })
    .await
}

/// Soma um evento de uso da interface (módulo aberto, tipo de aba, minutos ativos).
#[tauri::command]
pub async fn relatorio_registrar_evento(
    tipo: String,
    chave: String,
    quantidade: Option<i64>,
) -> Result<(), String> {
    if !TIPOS_EVENTO.contains(&tipo.as_str())
        || chave.is_empty()
        || chave.len() > 40
        || !chave
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_')
    {
        return Err("Evento inválido.".to_string());
    }
    let quantidade = quantidade.unwrap_or(1).clamp(1, 60);
    em_segundo_plano(move || {
        let dados = pasta_dados();
        let config = ConfigRelatorio::carregar(&dados);
        registrar_evento(&dados, &config, &tipo, &chave, quantidade)
    })
    .await
}

/// Grava um bug: o corpo binário traz o pacote montado pela interface (metadados e arquivos).
#[tauri::command]
pub async fn relatorio_bug_enviar(request: tauri::ipc::Request<'_>) -> Result<Bug, String> {
    let tauri::ipc::InvokeBody::Raw(corpo) = request.body() else {
        return Err("Corpo binário esperado ao enviar o bug.".to_string());
    };
    let corpo = corpo.clone();
    em_segundo_plano(move || {
        let dados = pasta_dados();
        let (titulo, texto, arquivos) = bugs::ler_pacote(&corpo)?;
        let bug = bugs::salvar_bug(
            &dados,
            &titulo,
            &texto,
            arquivos,
            env!("CARGO_PKG_VERSION"),
            &Utc::now(),
        )?;
        let config = ConfigRelatorio::carregar(&dados);
        let _ = registrar_evento(&dados, &config, "bug", "enviado", 1);
        Ok(bug)
    })
    .await
}

/// Bugs já reportados, do mais novo ao mais antigo.
#[tauri::command]
pub async fn relatorio_bugs_listar() -> Result<Vec<Bug>, String> {
    em_segundo_plano(|| Ok(bugs::listar_bugs(&pasta_dados()))).await
}

/// Bytes de um print ou anexo de um bug.
#[tauri::command]
pub async fn relatorio_bug_arquivo(
    id: String,
    nome: String,
) -> Result<tauri::ipc::Response, String> {
    em_segundo_plano(move || {
        let caminho = bugs::caminho_arquivo(&pasta_dados(), &id, &nome)?;
        let bytes = std::fs::read(caminho).map_err(|e| e.to_string())?;
        Ok(tauri::ipc::Response::new(bytes))
    })
    .await
}

/// Coleta as conversas novas, pergunta onde salvar (diálogo do sistema) e grava o zip. Devolve
/// `None` quando a pessoa cancela o diálogo.
#[tauri::command]
pub async fn relatorio_exportar(
    app: AppHandle,
    incluir_conversas: bool,
) -> Result<Option<ResultadoExportacao>, String> {
    let dados = pasta_dados();
    let config = ConfigRelatorio::carregar(&dados);
    let sugerido = exportar::nome_sugerido(&config.nome_pessoa, &Utc::now());
    let destino: Option<PathBuf> = em_segundo_plano(move || {
        let escolhido = app
            .dialog()
            .file()
            .set_title("Salvar relatório de uso")
            .set_file_name(sugerido)
            .add_filter("Arquivo zip", &["zip"])
            .blocking_save_file();
        match escolhido {
            None => Ok(None),
            Some(caminho) => caminho.into_path().map(Some).map_err(|e| e.to_string()),
        }
    })
    .await?;
    let Some(mut destino) = destino else {
        return Ok(None);
    };
    if !destino
        .extension()
        .and_then(|e| e.to_str())
        .is_some_and(|e| e.eq_ignore_ascii_case("zip"))
    {
        destino.set_extension("zip");
    }
    em_segundo_plano(move || {
        // Pega as conversas mais recentes antes de exportar (só com a coleta ligada).
        let _ = coletar_agora();
        let dados = pasta_dados();
        let config = ConfigRelatorio::carregar(&dados);
        exportar::exportar(
            &dados,
            &destino,
            OpcoesExportacao { incluir_conversas },
            &config,
            env!("CARGO_PKG_VERSION"),
            &Utc::now(),
        )
        .map(Some)
    })
    .await
}
