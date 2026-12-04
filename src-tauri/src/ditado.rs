//! Comandos do ditado por voz (AIE-67): as preferências, o Handy (IA local de fala para texto,
//! controlada pela linha de comando) e o ditado do sistema (recurso nativo do Windows, sem
//! modelo de IA instalado pelo app). Os dois colam o texto no campo que estiver com o foco.

use std::path::PathBuf;

use ai_ecosystem_core::ditado::{
    abrir_handy, acionar_handy, localizar_handy_no_sistema, AcaoHandy, ConfigDitado,
};
use ai_ecosystem_core::pastas::pasta_dados;
use serde::Serialize;
use tauri::AppHandle;
use tauri_plugin_dialog::DialogExt;

use super::notas::em_segundo_plano;

/// Estado do ditado para a interface.
#[derive(Debug, Serialize)]
pub struct EstadoDitado {
    /// Mostra os botões de ditado nos campos de texto.
    pub botoes_visiveis: bool,
    /// Caminho do `handy.exe` escolhido pela pessoa (vazio: procura nos lugares usuais).
    pub handy_caminho_configurado: Option<String>,
    /// Onde o `handy.exe` foi achado, se foi.
    pub handy_encontrado: Option<String>,
    /// O ditado do sistema só existe no Windows.
    pub sistema_disponivel: bool,
}

fn montar_estado() -> EstadoDitado {
    let config = ConfigDitado::carregar(&pasta_dados());
    let encontrado = localizar_handy_no_sistema(config.handy_caminho.as_deref());
    EstadoDitado {
        botoes_visiveis: config.botoes_visiveis,
        handy_caminho_configurado: config.handy_caminho,
        handy_encontrado: encontrado.map(|c| c.display().to_string()),
        sistema_disponivel: cfg!(windows),
    }
}

fn handy_ou_erro() -> Result<PathBuf, String> {
    let config = ConfigDitado::carregar(&pasta_dados());
    localizar_handy_no_sistema(config.handy_caminho.as_deref()).ok_or_else(|| {
        "O Handy não foi encontrado neste computador. Instale em handy.computer (ou com \
         `winget install cjpais.Handy`) ou aponte o handy.exe em Configurações > Ditado por voz."
            .to_string()
    })
}

/// Preferências e situação do Handy.
#[tauri::command]
pub async fn ditado_estado() -> Result<EstadoDitado, String> {
    em_segundo_plano(|| Ok(montar_estado())).await
}

/// Muda o interruptor dos botões e/ou o caminho do `handy.exe` (texto vazio volta a procurar).
#[tauri::command]
pub async fn ditado_definir(
    botoes_visiveis: Option<bool>,
    handy_caminho: Option<String>,
) -> Result<EstadoDitado, String> {
    em_segundo_plano(move || {
        let dados = pasta_dados();
        let mut config = ConfigDitado::carregar(&dados);
        if let Some(visiveis) = botoes_visiveis {
            config.botoes_visiveis = visiveis;
        }
        if let Some(caminho) = handy_caminho {
            let caminho = caminho.trim().to_string();
            config.handy_caminho = if caminho.is_empty() {
                None
            } else {
                Some(caminho)
            };
        }
        config.salvar(&dados)?;
        Ok(montar_estado())
    })
    .await
}

/// Abre o seletor de arquivos para escolher o `handy.exe`; `None` quando a pessoa cancela.
#[tauri::command]
pub async fn ditado_escolher_handy(app: AppHandle) -> Result<Option<String>, String> {
    em_segundo_plano(move || {
        let escolhido = app
            .dialog()
            .file()
            .set_title("Escolher o handy.exe")
            .add_filter("Executável", &["exe"])
            .blocking_pick_file();
        match escolhido {
            None => Ok(None),
            Some(caminho) => caminho
                .into_path()
                .map(|c| Some(c.display().to_string()))
                .map_err(|e| e.to_string()),
        }
    })
    .await
}

/// Envia `alternar` (inicia ou para e transcreve) ou `cancelar` ao Handy.
#[tauri::command]
pub async fn ditado_handy(acao: String) -> Result<(), String> {
    let acao =
        AcaoHandy::do_texto(&acao).ok_or_else(|| "Ação de ditado desconhecida.".to_string())?;
    em_segundo_plano(move || acionar_handy(&handy_ou_erro()?, acao)).await
}

/// Abre o Handy para a pessoa escolher o atalho e baixar um modelo.
#[tauri::command]
pub async fn ditado_abrir_handy() -> Result<(), String> {
    em_segundo_plano(|| abrir_handy(&handy_ou_erro()?)).await
}

/// Liga ou desliga o ditado do Windows (Win+H), que escreve no campo com o foco.
#[tauri::command]
pub async fn ditado_sistema() -> Result<(), String> {
    em_segundo_plano(alternar_ditado_sistema).await
}

#[cfg(windows)]
fn alternar_ditado_sistema() -> Result<(), String> {
    use windows::Win32::UI::Input::KeyboardAndMouse::{
        SendInput, INPUT, INPUT_0, INPUT_KEYBOARD, KEYBDINPUT, KEYBD_EVENT_FLAGS, KEYEVENTF_KEYUP,
        VIRTUAL_KEY, VK_H, VK_LWIN,
    };

    fn tecla(vk: VIRTUAL_KEY, solta: bool) -> INPUT {
        INPUT {
            r#type: INPUT_KEYBOARD,
            Anonymous: INPUT_0 {
                ki: KEYBDINPUT {
                    wVk: vk,
                    wScan: 0,
                    dwFlags: if solta {
                        KEYEVENTF_KEYUP
                    } else {
                        KEYBD_EVENT_FLAGS(0)
                    },
                    time: 0,
                    dwExtraInfo: 0,
                },
            },
        }
    }

    let entradas = [
        tecla(VK_LWIN, false),
        tecla(VK_H, false),
        tecla(VK_H, true),
        tecla(VK_LWIN, true),
    ];
    // SAFETY: `entradas` é um vetor vivo de INPUT válidos e o tamanho informado é o de um INPUT.
    let enviadas = unsafe { SendInput(&entradas, std::mem::size_of::<INPUT>() as i32) };
    if enviadas as usize == entradas.len() {
        Ok(())
    } else {
        Err("O Windows recusou o atalho do ditado (Win+H).".to_string())
    }
}

#[cfg(not(windows))]
fn alternar_ditado_sistema() -> Result<(), String> {
    Err("O ditado do sistema só está disponível no Windows.".to_string())
}
