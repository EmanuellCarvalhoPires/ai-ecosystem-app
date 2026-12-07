//! Primitivas de janelas flutuantes e configuração de Sticky Notes no Core (ADRs 0028 e 0030).
//!
//! Os comandos de notas e fila de foco (`sticky_*`, `foco_*`) vão pelo seam único
//! `modulo_ui_comando` para o módulo opcional `sticky-foco-ditado`.

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::OnceLock;

use ai_ecosystem_core::config::ConfigSticky;
use ai_ecosystem_core::modulos_opcionais::OpcoesChamada;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use tauri::menu::MenuItem;
use tauri::{AppHandle, Manager, State, WebviewUrl, WebviewWindowBuilder, Wry};

use super::notas::em_segundo_plano;
use super::{texto, EstadoApp};

const ID_MODULO: &str = "sticky-foco-ditado";
const PREFIXO_ROTULO_NOTA: &str = "nota-";
const ROTULO_FOCO: &str = "foco";
/// Tamanho lógico da janela flutuante do widget de Foco no modo pílula/bolinha.
pub const TAMANHO_BOLINHA: (f64, f64) = (180.0, 56.0);

pub(crate) const ITEM_NOVA_NOTA: &str = "sticky-nova-nota";
pub(crate) const ITEM_FOCO: &str = "sticky-foco";
pub(crate) const ITEM_NOTAS: &str = "sticky-alternar-notas";

static NOTAS_VISIVEIS: AtomicBool = AtomicBool::new(true);
static ITEM_ALTERNAR: OnceLock<MenuItem<Wry>> = OnceLock::new();

#[derive(Debug, Clone, Serialize, Deserialize)]
pub(crate) struct EstadoJanela {
    pub rotulo: String,
    pub aberta: bool,
    pub fixada: bool,
    pub protegida: bool,
    pub bolinha: bool,
    pub x: f64,
    pub y: f64,
    pub largura: f64,
    pub altura: f64,
}

fn rotulo_flutuante_valido(rotulo: &str) -> bool {
    rotulo == ROTULO_FOCO
        || rotulo.strip_prefix(PREFIXO_ROTULO_NOTA).is_some_and(|s| {
            !s.is_empty()
                && s.chars()
                    .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_')
        })
}

// ---- Configuração ----

#[tauri::command]
pub(crate) async fn sticky_config_ler(
    estado: State<'_, EstadoApp>,
) -> Result<ConfigSticky, String> {
    estado.servico.lock().await.sticky().map_err(texto)
}

#[tauri::command]
pub(crate) async fn sticky_config_salvar(
    estado: State<'_, EstadoApp>,
    config: ConfigSticky,
) -> Result<ConfigSticky, String> {
    estado
        .servico
        .lock()
        .await
        .definir_sticky(config)
        .map_err(texto)
}

// ---- Primitivas de janelas flutuantes (Core) ----

fn abrir_janela_simples(
    app: &AppHandle,
    rotulo: &str,
    url: &str,
    largura: f64,
    altura: f64,
    fixada: bool,
    protegida: bool,
) -> Result<EstadoJanela, String> {
    if let Some(j) = app.get_webview_window(rotulo) {
        let _ = j.show();
        let _ = j.set_focus();
    } else {
        let janela = WebviewWindowBuilder::new(app, rotulo, WebviewUrl::App(url.into()))
            .title(rotulo)
            .inner_size(largura, altura)
            .decorations(false)
            .always_on_top(fixada)
            .skip_taskbar(true)
            .build()
            .map_err(texto)?;
        let _ = janela.set_content_protected(protegida);
    }
    Ok(EstadoJanela {
        rotulo: rotulo.to_string(),
        aberta: true,
        fixada,
        protegida,
        bolinha: false,
        x: 0.0,
        y: 0.0,
        largura,
        altura,
    })
}

/// Abre ou foca uma janela flutuante a partir da capacidade `janelas.flutuante` do Core.
pub(crate) fn abrir_janela_flutuante_por_params(
    app: &AppHandle,
    params: &Value,
) -> Result<Value, String> {
    let tipo = params.get("tipo").and_then(Value::as_str).unwrap_or("foco");
    let nota_id = params
        .get("nota_id")
        .or_else(|| params.get("id"))
        .and_then(Value::as_str);
    let fixada = params
        .get("fixada")
        .and_then(Value::as_bool)
        .unwrap_or(true);
    let protegida = params
        .get("protegida")
        .and_then(Value::as_bool)
        .unwrap_or(false);
    let (rotulo, url, largura_padrao, altura_padrao) = match (tipo, nota_id) {
        ("nota", Some(id)) => {
            let rotulo = format!("{PREFIXO_ROTULO_NOTA}{id}");
            if !rotulo_flutuante_valido(&rotulo) {
                return Err(format!("Identificador de nota inválido: {id}."));
            }
            (
                rotulo,
                format!("window.html?tipo=nota&id={id}"),
                280.0,
                320.0,
            )
        }
        _ => (
            ROTULO_FOCO.to_string(),
            "window.html?tipo=foco".to_string(),
            300.0,
            220.0,
        ),
    };
    let largura = params
        .get("largura")
        .and_then(Value::as_f64)
        .filter(|v| *v > 80.0)
        .unwrap_or(largura_padrao);
    let altura = params
        .get("altura")
        .and_then(Value::as_f64)
        .filter(|v| *v > 40.0)
        .unwrap_or(altura_padrao);
    let estado = abrir_janela_simples(app, &rotulo, &url, largura, altura, fixada, protegida)?;
    serde_json::to_value(estado).map_err(texto)
}

#[tauri::command]
pub(crate) async fn janela_nota_abrir(
    app: AppHandle,
    estado: State<'_, EstadoApp>,
    id: String,
) -> Result<EstadoJanela, String> {
    let cfg = estado.servico.lock().await.sticky().map_err(texto)?;
    let rotulo = format!("{PREFIXO_ROTULO_NOTA}{id}");
    if !rotulo_flutuante_valido(&rotulo) {
        return Err(format!("Identificador de nota inválido: {id}."));
    }
    let url = format!("window.html?tipo=nota&id={id}");
    abrir_janela_simples(
        &app,
        &rotulo,
        &url,
        280.0,
        320.0,
        cfg.fixar_padrao,
        cfg.protecao_padrao,
    )
}

#[tauri::command]
pub(crate) async fn janela_foco_abrir(
    app: AppHandle,
    estado: State<'_, EstadoApp>,
) -> Result<EstadoJanela, String> {
    let cfg = estado.servico.lock().await.sticky().map_err(texto)?;
    abrir_janela_simples(
        &app,
        ROTULO_FOCO,
        "window.html?tipo=foco",
        300.0,
        220.0,
        cfg.fixar_padrao,
        cfg.protecao_padrao,
    )
}

#[tauri::command]
pub(crate) async fn janela_flutuante_fechar(app: AppHandle, rotulo: String) -> Result<(), String> {
    if !rotulo_flutuante_valido(&rotulo) {
        return Err(format!("Janela flutuante desconhecida: {rotulo}."));
    }
    if let Some(j) = app.get_webview_window(&rotulo) {
        j.close().map_err(texto)?;
    }
    Ok(())
}

#[tauri::command]
pub(crate) async fn janela_flutuante_fixar(
    app: AppHandle,
    rotulo: String,
    fixada: bool,
) -> Result<EstadoJanela, String> {
    let j = app
        .get_webview_window(&rotulo)
        .ok_or_else(|| format!("Janela {rotulo} não está aberta."))?;
    j.set_always_on_top(fixada).map_err(texto)?;
    Ok(EstadoJanela {
        rotulo,
        aberta: true,
        fixada,
        protegida: false,
        bolinha: false,
        x: 0.0,
        y: 0.0,
        largura: 280.0,
        altura: 320.0,
    })
}

#[tauri::command]
pub(crate) async fn janela_flutuante_proteger(
    app: AppHandle,
    rotulo: String,
    protegida: bool,
) -> Result<EstadoJanela, String> {
    let j = app
        .get_webview_window(&rotulo)
        .ok_or_else(|| format!("Janela {rotulo} não está aberta."))?;
    j.set_content_protected(protegida).map_err(texto)?;
    Ok(EstadoJanela {
        rotulo,
        aberta: true,
        fixada: false,
        protegida,
        bolinha: false,
        x: 0.0,
        y: 0.0,
        largura: 280.0,
        altura: 320.0,
    })
}

#[tauri::command]
pub(crate) async fn janela_flutuante_bolinha(
    app: AppHandle,
    rotulo: String,
    bolinha: bool,
) -> Result<EstadoJanela, String> {
    let j = app
        .get_webview_window(&rotulo)
        .ok_or_else(|| format!("Janela {rotulo} não está aberta."))?;
    let (largura, altura) = if bolinha {
        TAMANHO_BOLINHA
    } else {
        (300.0, 220.0)
    };
    j.set_size(tauri::LogicalSize::new(largura, altura))
        .map_err(texto)?;
    Ok(EstadoJanela {
        rotulo,
        aberta: true,
        fixada: true,
        protegida: false,
        bolinha,
        x: 0.0,
        y: 0.0,
        largura,
        altura,
    })
}

#[tauri::command]
pub(crate) async fn janela_flutuante_tamanho(
    app: AppHandle,
    rotulo: String,
    largura: f64,
    altura: f64,
    _ancora: Option<String>,
) -> Result<(), String> {
    if let Some(j) = app.get_webview_window(&rotulo) {
        j.set_size(tauri::LogicalSize::new(largura, altura))
            .map_err(texto)?;
    }
    Ok(())
}

#[tauri::command]
pub(crate) async fn janelas_flutuantes_listar(app: AppHandle) -> Result<Vec<EstadoJanela>, String> {
    let mut lista = Vec::new();
    for (rotulo, _j) in app.webview_windows() {
        if rotulo_flutuante_valido(&rotulo) {
            lista.push(EstadoJanela {
                rotulo,
                aberta: true,
                fixada: true,
                protegida: false,
                bolinha: false,
                x: 0.0,
                y: 0.0,
                largura: 280.0,
                altura: 320.0,
            });
        }
    }
    Ok(lista)
}

#[tauri::command]
pub(crate) async fn janelas_notas_mostrar(app: AppHandle, mostrar: bool) -> Result<(), String> {
    NOTAS_VISIVEIS.store(mostrar, Ordering::SeqCst);
    for (rotulo, janela) in app.webview_windows() {
        if rotulo.starts_with(PREFIXO_ROTULO_NOTA) {
            let _ = if mostrar {
                janela.show()
            } else {
                janela.hide()
            };
        }
    }
    if let Some(item) = ITEM_ALTERNAR.get() {
        let _ = item.set_text(if mostrar {
            "Ocultar notas adesivas"
        } else {
            "Mostrar notas adesivas"
        });
    }
    Ok(())
}

// ---- Bandeja e ciclo de vida ----

pub(crate) fn registrar_item_alternar(item: MenuItem<Wry>) {
    let _ = ITEM_ALTERNAR.set(item);
}

pub(crate) async fn nova_nota_pela_bandeja(app: AppHandle) {
    let estado = app.state::<EstadoApp>();
    let host = estado.host_modulos.clone();
    let criada = em_segundo_plano(move || {
        host.executar_ui_comando(
            ID_MODULO,
            "sticky_criar",
            json!({ "cor": null }),
            &OpcoesChamada::default(),
        )
        .map_err(|e| e.to_string())
    })
    .await;
    if let Ok(nota) = criada {
        if let Some(id) = nota.get("id").and_then(Value::as_str) {
            let _ = janela_nota_abrir(app.clone(), estado, id.to_string()).await;
        }
    }
}

pub(crate) async fn abrir_foco_pela_bandeja(app: AppHandle) {
    let estado = app.state::<EstadoApp>();
    let _ = janela_foco_abrir(app.clone(), estado).await;
}

pub(crate) fn alternar_notas_pela_bandeja(app: &AppHandle) {
    let mostrar = !NOTAS_VISIVEIS.load(Ordering::SeqCst);
    NOTAS_VISIVEIS.store(mostrar, Ordering::SeqCst);
    for (rotulo, janela) in app.webview_windows() {
        if rotulo.starts_with(PREFIXO_ROTULO_NOTA) {
            let _ = if mostrar {
                janela.show()
            } else {
                janela.hide()
            };
        }
    }
}

pub(crate) fn eh_janela_flutuante(rotulo: &str) -> bool {
    rotulo_flutuante_valido(rotulo)
}

pub(crate) fn fechar_flutuantes(app: &AppHandle) {
    for (rotulo, janela) in app.webview_windows() {
        if rotulo_flutuante_valido(&rotulo) {
            let _ = janela.destroy();
        }
    }
}
