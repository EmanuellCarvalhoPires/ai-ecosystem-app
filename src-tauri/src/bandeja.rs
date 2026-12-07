//! Ícone de bandeja do sistema, atualização de status e fluxo de encerramento gracioso.

use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::Arc;
use std::time::Duration;

use ai_ecosystem_core::porteiro::Aprovacoes;
use ai_ecosystem_core::servico::EstadoServico;
use tauri::menu::{Menu, MenuItem, PredefinedMenuItem};
use tauri::tray::TrayIconBuilder;
use tauri::{AppHandle, Emitter, Manager, Wry};

use crate::{
    mostrar_janela, sticky_notes, EstadoApp, EVENTO_ESTADO, EVENTO_NAVEGAR,
    EVENTO_SALVAR_ANTES_DE_SAIR,
};

/// Prazo da interface para salvar; depois dele o app sai de qualquer jeito, para
/// nunca ficar preso se a interface não responder.
const LIMITE_SAIDA: Duration = Duration::from_secs(4);

/// Intervalo com que a bandeja confere quantas aprovações estão pendentes.
const INTERVALO_BANDEJA_APROVACOES: Duration = Duration::from_secs(3);

/// Número do pedido de saída armado (0 = nenhum). O prazo de um pedido só força
/// a saída se esse pedido ainda estiver armado.
static SAIDA_ARMADA: AtomicU64 = AtomicU64::new(0);
/// Contador dos pedidos de saída feitos pela bandeja.
static PEDIDOS_DE_SAIDA: AtomicU64 = AtomicU64::new(0);
/// Garante que o encerramento rode uma vez só (comando e prazo podem coincidir).
static ENCERRANDO: AtomicBool = AtomicBool::new(false);

/// Itens da bandeja que mudam com o estado.
pub(crate) struct MenuBandeja {
    pub(crate) status: MenuItem<Wry>,
    pub(crate) aprovacoes: MenuItem<Wry>,
    pub(crate) destravar: MenuItem<Wry>,
    pub(crate) travar: MenuItem<Wry>,
}

/// Texto do item "Ver aprovações" da bandeja.
fn texto_aprovacoes(pendentes: usize) -> String {
    format!("Ver aprovações ({pendentes})")
}

/// Texto da primeira linha da bandeja.
pub(crate) fn texto_status(estado: &EstadoServico) -> String {
    if !estado.configurado {
        return "Não configurado".to_string();
    }
    match (estado.destravado, estado.segredos_destravados, estado.porta) {
        (true, true, Some(porta)) => format!("Ativo (segredos liberados), porta {porta}"),
        (true, true, None) => "Ativo (segredos liberados)".to_string(),
        (true, false, Some(porta)) => format!("Ativo (segredos travados), porta {porta}"),
        (true, false, None) => "Ativo (segredos travados)".to_string(),
        (false, _, _) => "Serviço parado".to_string(),
    }
}

/// Atualiza o texto e os itens habilitados da bandeja.
pub(crate) fn atualizar_bandeja(menu: &MenuBandeja, estado: &EstadoServico) {
    let _ = menu.status.set_text(texto_status(estado));
    let _ = menu
        .destravar
        .set_enabled(estado.configurado && !estado.segredos_destravados);
    let _ = menu.travar.set_enabled(estado.segredos_destravados);
}

/// Atualiza a bandeja e avisa a interface.
pub(crate) fn avisar_mudanca(app: &AppHandle, menu: &MenuBandeja, estado: &EstadoServico) {
    atualizar_bandeja(menu, estado);
    let _ = app.emit(EVENTO_ESTADO, estado.clone());
}

/// Relê o estado do serviço e propaga para a bandeja e interface.
pub(crate) async fn emitir_estado_atual(app: &AppHandle, estado: &EstadoApp) {
    let atual = estado.servico.lock().await.estado();
    avisar_mudanca(app, &estado.menu, &atual);
}

/// "Travar segredos" na bandeja.
async fn travar_pela_bandeja(app: AppHandle) {
    let estado = app.state::<EstadoApp>();
    let novo = {
        let mut servico = estado.servico.lock().await;
        let _ = servico.travar_segredos().await;
        servico.estado()
    };
    avisar_mudanca(&app, &estado.menu, &novo);
}

/// Trava e fecha o app; só a primeira chamada tem efeito.
async fn encerrar_e_sair(app: AppHandle) {
    if ENCERRANDO.swap(true, Ordering::SeqCst) {
        return;
    }
    {
        let estado = app.state::<EstadoApp>();
        let mut servico = estado.servico.lock().await;
        let _ = servico.encerrar().await;
    }
    // As janelas flutuantes gravam a posição e fecham no fim da saída.
    sticky_notes::fechar_flutuantes(&app);
    app.exit(0);
}

/// "Sair" na bandeja: pede à interface para salvar as notas e arma o prazo;
/// se a interface não sair nem cancelar a tempo, o app sai assim mesmo.
pub(crate) async fn sair_pela_bandeja(app: AppHandle) {
    let pedido = PEDIDOS_DE_SAIDA.fetch_add(1, Ordering::SeqCst) + 1;
    SAIDA_ARMADA.store(pedido, Ordering::SeqCst);
    let _ = app.emit(EVENTO_SALVAR_ANTES_DE_SAIR, ());
    tokio::time::sleep(LIMITE_SAIDA).await;
    if SAIDA_ARMADA.load(Ordering::SeqCst) == pedido {
        encerrar_e_sair(app).await;
    }
}

/// A interface salvou tudo: trava e fecha o app.
#[tauri::command]
pub async fn sair_do_app(app: AppHandle) {
    encerrar_e_sair(app).await;
}

/// A interface não conseguiu salvar alguma nota: desarma o prazo da saída e
/// traz a janela para a frente, para o usuário resolver.
#[tauri::command]
pub fn cancelar_saida(app: AppHandle) {
    SAIDA_ARMADA.store(0, Ordering::SeqCst);
    mostrar_janela(&app);
}

/// Constrói o menu e o ícone da bandeja e inicia o observador de aprovações pendentes.
pub(crate) fn iniciar_bandeja(
    app: &tauri::App,
    inicial: &EstadoServico,
    aprovacoes: Arc<Aprovacoes>,
    sticky_instalado: bool,
) -> Result<MenuBandeja, Box<dyn std::error::Error>> {
    let item_status = MenuItem::with_id(app, "status", texto_status(inicial), false, None::<&str>)?;
    let item_abrir = MenuItem::with_id(app, "abrir", "Abrir janela", true, None::<&str>)?;
    let item_aprovacoes =
        MenuItem::with_id(app, "aprovacoes", texto_aprovacoes(0), true, None::<&str>)?;
    let item_inspector =
        MenuItem::with_id(app, "inspector", "Abrir Inspector", true, None::<&str>)?;
    let item_destravar =
        MenuItem::with_id(app, "destravar", "Liberar segredos", false, None::<&str>)?;
    let item_travar = MenuItem::with_id(app, "travar", "Travar segredos", false, None::<&str>)?;
    let item_sair = MenuItem::with_id(
        app,
        "sair",
        "Sair (os agentes ficam sem tools)",
        true,
        None::<&str>,
    )?;
    let item_nova_nota = MenuItem::with_id(
        app,
        sticky_notes::ITEM_NOVA_NOTA,
        "Nova nota adesiva",
        true,
        None::<&str>,
    )?;
    let item_foco = MenuItem::with_id(
        app,
        sticky_notes::ITEM_FOCO,
        "Widget de Foco",
        true,
        None::<&str>,
    )?;
    let item_notas = MenuItem::with_id(
        app,
        sticky_notes::ITEM_NOTAS,
        "Ocultar notas",
        true,
        None::<&str>,
    )?;
    let separador_1 = PredefinedMenuItem::separator(app)?;
    let separador_2 = PredefinedMenuItem::separator(app)?;
    let separador_3 = PredefinedMenuItem::separator(app)?;
    let menu = if sticky_instalado {
        Menu::with_items(
            app,
            &[
                &item_status,
                &separador_1,
                &item_abrir,
                &item_aprovacoes,
                &item_inspector,
                &item_destravar,
                &item_travar,
                &separador_2,
                &item_nova_nota,
                &item_foco,
                &item_notas,
                &separador_3,
                &item_sair,
            ],
        )?
    } else {
        Menu::with_items(
            app,
            &[
                &item_status,
                &separador_1,
                &item_abrir,
                &item_aprovacoes,
                &item_inspector,
                &item_destravar,
                &item_travar,
                &separador_3,
                &item_sair,
            ],
        )?
    };
    if sticky_instalado {
        sticky_notes::registrar_item_alternar(item_notas.clone());
    }

    let icone = app
        .default_window_icon()
        .cloned()
        .ok_or("o app está sem ícone")?;
    TrayIconBuilder::with_id("bandeja")
        .icon(icone)
        .tooltip("AI Ecosystem")
        .menu(&menu)
        .on_menu_event(|app, evento| match evento.id.as_ref() {
            "abrir" => mostrar_janela(app),
            "destravar" => {
                mostrar_janela(app);
                let _ = app.emit(EVENTO_NAVEGAR, "segredos");
            }
            "inspector" => {
                mostrar_janela(app);
                let _ = app.emit(EVENTO_NAVEGAR, "inspector");
            }
            "aprovacoes" => {
                mostrar_janela(app);
                let _ = app.emit(EVENTO_NAVEGAR, "aprovacoes");
            }
            "travar" => {
                tauri::async_runtime::spawn(travar_pela_bandeja(app.clone()));
            }
            // As janelas flutuantes não podem ser criadas na thread do menu (a principal).
            sticky_notes::ITEM_NOVA_NOTA => {
                tauri::async_runtime::spawn(sticky_notes::nova_nota_pela_bandeja(app.clone()));
            }
            sticky_notes::ITEM_FOCO => {
                tauri::async_runtime::spawn(sticky_notes::abrir_foco_pela_bandeja(app.clone()));
            }
            sticky_notes::ITEM_NOTAS => sticky_notes::alternar_notas_pela_bandeja(app),
            "sair" => {
                tauri::async_runtime::spawn(sair_pela_bandeja(app.clone()));
            }
            _ => {}
        })
        .build(app)?;

    let menu_bandeja = MenuBandeja {
        status: item_status,
        aprovacoes: item_aprovacoes,
        destravar: item_destravar,
        travar: item_travar,
    };
    atualizar_bandeja(&menu_bandeja, inicial);
    // O número de pedidos pendentes na bandeja acompanha as aprovações do serviço
    // (o mesmo objeto de `aprovacoes_pendentes`); o texto só muda quando o número muda.
    let item_pendentes = menu_bandeja.aprovacoes.clone();
    tauri::async_runtime::spawn(async move {
        let mut ultimo = 0usize;
        loop {
            tokio::time::sleep(INTERVALO_BANDEJA_APROVACOES).await;
            let atual = aprovacoes.pendentes().len();
            if atual != ultimo {
                ultimo = atual;
                let _ = item_pendentes.set_text(texto_aprovacoes(atual));
            }
        }
    });

    Ok(menu_bandeja)
}

#[cfg(test)]
mod testes {
    use super::*;

    fn estado(
        configurado: bool,
        destravado: bool,
        segredos_destravados: bool,
        porta: Option<u16>,
    ) -> EstadoServico {
        EstadoServico {
            configurado,
            destravado,
            segredos_destravados,
            codigo_pendente: false,
            porta,
            pasta_cofre: None,
        }
    }

    #[test]
    fn status_nao_configurado() {
        assert_eq!(
            texto_status(&estado(false, false, false, None)),
            "Não configurado"
        );
    }

    #[test]
    fn status_travado() {
        assert_eq!(
            texto_status(&estado(true, true, false, Some(28457))),
            "Ativo (segredos travados), porta 28457"
        );
    }

    #[test]
    fn status_destravado() {
        assert_eq!(
            texto_status(&estado(true, true, true, Some(28457))),
            "Ativo (segredos liberados), porta 28457"
        );
    }
}
