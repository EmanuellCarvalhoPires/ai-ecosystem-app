//! Cor da barra de título nativa do Windows, para acompanhar o tema do app.

/// Pinta a barra de título e o texto dela com as cores do tema (RGB, 0 a 255).
/// No Windows 11 a cor vem do DWM; em versões sem suporte, o Windows ignora o
/// pedido e a barra continua como está. Em outros sistemas não faz nada.
#[tauri::command]
pub(crate) fn definir_cores_barra_titulo(
    janela: tauri::WebviewWindow,
    fundo: [u8; 3],
    texto: [u8; 3],
    borda: [u8; 3],
) -> Result<(), String> {
    #[cfg(windows)]
    {
        use std::ffi::c_void;
        use windows::Win32::Foundation::HWND;
        use windows::Win32::Graphics::Dwm::{
            DwmSetWindowAttribute, DWMWA_BORDER_COLOR, DWMWA_CAPTION_COLOR, DWMWA_TEXT_COLOR,
        };

        let hwnd = janela.hwnd().map_err(|e| e.to_string())?;
        let hwnd = HWND(hwnd.0);
        // COLORREF: 0x00BBGGRR.
        let colorref = |c: [u8; 3]| -> u32 {
            u32::from(c[0]) | (u32::from(c[1]) << 8) | (u32::from(c[2]) << 16)
        };
        for (atributo, cor) in [
            (DWMWA_CAPTION_COLOR, colorref(fundo)),
            (DWMWA_TEXT_COLOR, colorref(texto)),
            (DWMWA_BORDER_COLOR, colorref(borda)),
        ] {
            // Falha (Windows 10, por exemplo) não é erro do app: a barra só não muda.
            // SAFETY: o ponteiro aponta para um u32 vivo durante a chamada e o tamanho confere.
            let _ = unsafe {
                DwmSetWindowAttribute(
                    hwnd,
                    atributo,
                    &cor as *const u32 as *const c_void,
                    std::mem::size_of::<u32>() as u32,
                )
            };
        }
    }
    #[cfg(not(windows))]
    {
        let _ = (janela, fundo, texto, borda);
    }
    Ok(())
}
