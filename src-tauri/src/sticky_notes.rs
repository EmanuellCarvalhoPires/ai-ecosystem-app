//! Primitivas de janelas flutuantes (Core) + ponte fina via `ui/comando` para o módulo opcional
//! `sticky-foco-ditado` (ADR 0028 / LANC-7).

use std::collections::BTreeMap;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::OnceLock;

use ai_ecosystem_core::config::ConfigSticky;
use ai_ecosystem_core::modulos_opcionais;
use ai_ecosystem_core::pastas::pasta_dados;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use tauri::menu::MenuItem;
use tauri::{AppHandle, Emitter, Manager, State, WebviewUrl, WebviewWindowBuilder, Wry};

use super::notas::{em_segundo_plano, pasta_do_cofre};
use super::{texto, EstadoApp};

const ID_MODULO: &str = "sticky-foco-ditado";
const PREFIXO_ROTULO_NOTA: &str = "nota-";
const ROTULO_FOCO: &str = "foco";
/// Tamanho lógico da janela flutuante do widget de Foco no modo pílula/bolinha.
pub const TAMANHO_BOLINHA: (f64, f64) = (180.0, 56.0);
const EVENTO_STICKY_MUDOU: &str = "sticky-mudou";
const EVENTO_FOCO_MUDOU: &str = "foco-mudou";

pub(crate) const ITEM_NOVA_NOTA: &str = "sticky-nova-nota";
pub(crate) const ITEM_FOCO: &str = "sticky-foco";
pub(crate) const ITEM_NOTAS: &str = "sticky-alternar-notas";

static NOTAS_VISIVEIS: AtomicBool = AtomicBool::new(true);
static SAINDO: AtomicBool = AtomicBool::new(false);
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

async fn chamar_sticky(
    estado: &EstadoApp,
    comando: &'static str,
    argumentos: Value,
) -> Result<Value, String> {
    let cofre = pasta_do_cofre(estado).await?;
    let dados = pasta_dados();
    em_segundo_plano(move || {
        modulos_opcionais::executar_ui_comando(
            &dados,
            &cofre,
            ID_MODULO,
            comando,
            argumentos,
            &BTreeMap::new(),
        )
        .map_err(|e| e.to_string())
    })
    .await
}

// ---- Comandos: notas ----

#[tauri::command]
pub(crate) async fn sticky_listar(estado: State<'_, EstadoApp>) -> Result<Value, String> {
    chamar_sticky(&estado, "sticky_listar", json!({})).await
}

#[tauri::command]
pub(crate) async fn sticky_criar(
    app: AppHandle,
    estado: State<'_, EstadoApp>,
    cor: Option<u8>,
) -> Result<Value, String> {
    let nota = chamar_sticky(&estado, "sticky_criar", json!({ "cor": cor })).await?;
    let _ = app.emit(EVENTO_STICKY_MUDOU, &nota);
    Ok(nota)
}

#[tauri::command]
pub(crate) async fn sticky_salvar(
    app: AppHandle,
    estado: State<'_, EstadoApp>,
    id: String,
    corpo: String,
    versao_esperada: Option<String>,
) -> Result<Value, String> {
    let nota = chamar_sticky(
        &estado,
        "sticky_salvar",
        json!({ "id": id, "corpo": corpo, "versao_esperada": versao_esperada }),
    )
    .await?;
    let _ = app.emit(EVENTO_STICKY_MUDOU, &nota);
    Ok(nota)
}

#[tauri::command]
pub(crate) async fn sticky_definir_cor(
    app: AppHandle,
    estado: State<'_, EstadoApp>,
    id: String,
    cor: u8,
) -> Result<Value, String> {
    let nota = chamar_sticky(
        &estado,
        "sticky_definir_cor",
        json!({ "id": id, "cor": cor }),
    )
    .await?;
    let _ = app.emit(EVENTO_STICKY_MUDOU, &nota);
    Ok(nota)
}

#[tauri::command]
pub(crate) async fn sticky_arquivar(
    app: AppHandle,
    estado: State<'_, EstadoApp>,
    id: String,
    arquivada: bool,
) -> Result<Value, String> {
    let nota = chamar_sticky(
        &estado,
        "sticky_arquivar",
        json!({ "id": id, "arquivada": arquivada }),
    )
    .await?;
    let _ = app.emit(EVENTO_STICKY_MUDOU, &nota);
    Ok(nota)
}

#[tauri::command]
pub(crate) async fn sticky_excluir(
    app: AppHandle,
    estado: State<'_, EstadoApp>,
    id: String,
) -> Result<(), String> {
    chamar_sticky(&estado, "sticky_excluir", json!({ "id": id })).await?;
    let rotulo = format!("{PREFIXO_ROTULO_NOTA}{id}");
    if let Some(j) = app.get_webview_window(&rotulo) {
        let _ = j.close();
    }
    let _ = app.emit(EVENTO_STICKY_MUDOU, json!({ "id": id, "excluida": true }));
    Ok(())
}

// ---- Comandos: foco ----

#[tauri::command]
pub(crate) async fn foco_ler(estado: State<'_, EstadoApp>) -> Result<Value, String> {
    chamar_sticky(&estado, "foco_ler", json!({})).await
}

#[tauri::command]
pub(crate) async fn foco_adicionar(
    app: AppHandle,
    estado: State<'_, EstadoApp>,
    titulo: String,
    duracao_min: Option<u32>,
    horario: Option<String>,
) -> Result<Value, String> {
    let res = chamar_sticky(
        &estado,
        "foco_adicionar",
        json!({ "titulo": titulo, "duracao_min": duracao_min, "horario": horario }),
    )
    .await?;
    let _ = app.emit(EVENTO_FOCO_MUDOU, &res);
    Ok(res)
}

#[tauri::command]
pub(crate) async fn foco_editar(
    app: AppHandle,
    estado: State<'_, EstadoApp>,
    indice: usize,
    titulo_esperado: String,
    titulo: String,
    duracao_min: Option<u32>,
    horario: Option<String>,
) -> Result<Value, String> {
    let res = chamar_sticky(
        &estado,
        "foco_editar",
        json!({
            "indice": indice,
            "titulo_esperado": titulo_esperado,
            "titulo": titulo,
            "duracao_min": duracao_min,
            "horario": horario
        }),
    )
    .await?;
    let _ = app.emit(EVENTO_FOCO_MUDOU, &res);
    Ok(res)
}

#[tauri::command]
pub(crate) async fn foco_remover(
    app: AppHandle,
    estado: State<'_, EstadoApp>,
    indice: usize,
    titulo_esperado: String,
) -> Result<Value, String> {
    let res = chamar_sticky(
        &estado,
        "foco_remover",
        json!({ "indice": indice, "titulo_esperado": titulo_esperado }),
    )
    .await?;
    let _ = app.emit(EVENTO_FOCO_MUDOU, &res);
    Ok(res)
}

#[tauri::command]
pub(crate) async fn foco_mover(
    app: AppHandle,
    estado: State<'_, EstadoApp>,
    de: usize,
    para: usize,
    titulo_esperado: String,
) -> Result<Value, String> {
    let res = chamar_sticky(
        &estado,
        "foco_mover",
        json!({ "de": de, "para": para, "titulo_esperado": titulo_esperado }),
    )
    .await?;
    let _ = app.emit(EVENTO_FOCO_MUDOU, &res);
    Ok(res)
}

#[tauri::command]
pub(crate) async fn foco_pular(
    app: AppHandle,
    estado: State<'_, EstadoApp>,
    titulo_esperado: String,
) -> Result<Value, String> {
    let res = chamar_sticky(
        &estado,
        "foco_pular",
        json!({ "titulo_esperado": titulo_esperado }),
    )
    .await?;
    let _ = app.emit(EVENTO_FOCO_MUDOU, &res);
    Ok(res)
}

#[tauri::command]
pub(crate) async fn foco_concluir(
    app: AppHandle,
    estado: State<'_, EstadoApp>,
    titulo_esperado: String,
) -> Result<Value, String> {
    let res = chamar_sticky(
        &estado,
        "foco_concluir",
        json!({ "titulo_esperado": titulo_esperado }),
    )
    .await?;
    let _ = app.emit(EVENTO_FOCO_MUDOU, &res);
    Ok(res)
}

#[tauri::command]
pub(crate) async fn foco_timer(
    app: AppHandle,
    estado: State<'_, EstadoApp>,
    acao: String,
    minutos: Option<u32>,
) -> Result<Value, String> {
    let res = chamar_sticky(
        &estado,
        "foco_timer",
        json!({ "acao": acao, "minutos": minutos }),
    )
    .await?;
    let _ = app.emit(EVENTO_FOCO_MUDOU, &res);
    Ok(res)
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

#[tauri::command]
pub(crate) async fn janela_nota_abrir(
    app: AppHandle,
    estado: State<'_, EstadoApp>,
    id: String,
) -> Result<EstadoJanela, String> {
    let cfg = estado.servico.lock().await.sticky().map_err(texto)?;
    let rotulo = format!("{PREFIXO_ROTULO_NOTA}{id}");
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

pub(crate) fn iniciar(_app: &AppHandle) {}

pub(crate) fn registrar_item_alternar(item: MenuItem<Wry>) {
    let _ = ITEM_ALTERNAR.set(item);
}

pub(crate) async fn nova_nota_pela_bandeja(app: AppHandle) {
    let estado = app.state::<EstadoApp>();
    if let Ok(nota) = chamar_sticky(&estado, "sticky_criar", json!({ "cor": null })).await {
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
    SAINDO.store(true, Ordering::SeqCst);
    for (rotulo, janela) in app.webview_windows() {
        if rotulo_flutuante_valido(&rotulo) {
            let _ = janela.destroy();
        }
    }
}
