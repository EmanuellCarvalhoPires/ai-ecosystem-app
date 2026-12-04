//! Conversão local de HTML para PDF usando o navegador Chromium/Edge instalado no sistema
//! (`msedge.exe` ou `chromium`/`chrome`) em modo `--headless=new`.
//!
//! O HTML nunca sai do computador: é gravado em um diretório temporário isolado que é removido
//! imediatamente após a leitura dos bytes do PDF (tanto em sucesso quanto em erro).

use std::fmt::Write as _;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

use zeroize::Zeroizing;

use crate::erros::ErroDocumento;

const TEMPO_LIMITE_CONVERSAO: Duration = Duration::from_secs(45);
const INTERVALO_ESPERA: Duration = Duration::from_millis(25);

#[cfg(windows)]
const CREATE_NO_WINDOW: u32 = 0x0800_0000;

/// Localiza o executável do Microsoft Edge, Chrome ou Chromium instalado no sistema.
pub fn localizar_navegador() -> Option<PathBuf> {
    let mut candidatos = candidatos_padrao();

    if let Some(path_env) = std::env::var_os("PATH") {
        for dir in std::env::split_paths(&path_env) {
            for nome in nomes_executaveis_path() {
                candidatos.push(dir.join(nome));
            }
        }
    }

    primeiro_arquivo_existente(&candidatos)
}

fn primeiro_arquivo_existente(candidatos: &[PathBuf]) -> Option<PathBuf> {
    candidatos.iter().find(|p| p.is_file()).cloned()
}

#[cfg(windows)]
fn nomes_executaveis_path() -> &'static [&'static str] {
    &["msedge.exe", "chrome.exe", "chromium.exe"]
}

#[cfg(not(windows))]
fn nomes_executaveis_path() -> &'static [&'static str] {
    &[
        "microsoft-edge",
        "chromium",
        "chromium-browser",
        "google-chrome",
    ]
}

#[cfg(windows)]
fn candidatos_padrao() -> Vec<PathBuf> {
    let mut lista = Vec::new();
    let relativos = [
        r"Microsoft\Edge\Application\msedge.exe",
        r"Google\Chrome\Application\chrome.exe",
        r"Chromium\Application\chrome.exe",
    ];
    for var in ["ProgramFiles(x86)", "ProgramFiles", "LocalAppData"] {
        if let Some(base) = std::env::var_os(var) {
            let base = PathBuf::from(base);
            for rel in relativos {
                lista.push(base.join(rel));
            }
        }
    }
    for fixo in [
        r"C:\Program Files (x86)\Microsoft\Edge\Application\msedge.exe",
        r"C:\Program Files\Microsoft\Edge\Application\msedge.exe",
        r"C:\Program Files\Google\Chrome\Application\chrome.exe",
        r"C:\Program Files (x86)\Google\Chrome\Application\chrome.exe",
    ] {
        let p = PathBuf::from(fixo);
        if !lista.contains(&p) {
            lista.push(p);
        }
    }
    lista
}

#[cfg(not(windows))]
fn candidatos_padrao() -> Vec<PathBuf> {
    [
        "/usr/bin/microsoft-edge",
        "/usr/bin/chromium",
        "/usr/bin/chromium-browser",
        "/usr/bin/google-chrome",
        "/Applications/Microsoft Edge.app/Contents/MacOS/Microsoft Edge",
        "/Applications/Google Chrome.app/Contents/MacOS/Google Chrome",
        "/Applications/Chromium.app/Contents/MacOS/Chromium",
    ]
    .into_iter()
    .map(PathBuf::from)
    .collect()
}

/// Converte HTML completo em PDF usando o navegador local encontrado no sistema.
///
/// Os bytes retornados ficam protegidos por `Zeroizing<Vec<u8>>` para serem zerados da memória
/// após o uso.
pub fn gerar(html: &str) -> Result<Zeroizing<Vec<u8>>, ErroDocumento> {
    let navegador = localizar_navegador().ok_or(ErroDocumento::NavegadorNaoEncontrado)?;
    gerar_com_navegador(&navegador, html)
}

/// Converte HTML completo em PDF usando explicitamente o executável de navegador informado.
pub fn gerar_com_navegador(
    navegador: &Path,
    html: &str,
) -> Result<Zeroizing<Vec<u8>>, ErroDocumento> {
    if !navegador.is_file() {
        return Err(ErroDocumento::NavegadorNaoEncontrado);
    }
    let pasta = tempfile::tempdir()
        .map_err(|e| ErroDocumento::Gravacao(format!("diretório temporário: {e}")))?;
    let resultado = executar_conversao(pasta.path(), navegador, html);
    // Garante remoção explícita imediata tanto em sucesso quanto em erro.
    let _ = pasta.close();
    resultado
}

fn executar_conversao(
    dir: &Path,
    navegador: &Path,
    html: &str,
) -> Result<Zeroizing<Vec<u8>>, ErroDocumento> {
    let html_path = dir.join("documento.html");
    let pdf_path = dir.join("documento.pdf");
    let perfil_dir = dir.join("perfil");

    std::fs::create_dir_all(&perfil_dir)
        .map_err(|e| ErroDocumento::Gravacao(format!("perfil temporário do navegador: {e}")))?;
    std::fs::write(&html_path, html.as_bytes())
        .map_err(|e| ErroDocumento::Gravacao(format!("HTML temporário: {e}")))?;

    let url_html = caminho_para_file_url(&html_path)?;
    let mut cmd = Command::new(navegador);
    cmd.arg("--headless=new")
        .arg("--disable-gpu")
        .arg("--no-pdf-header-footer")
        .arg("--no-first-run")
        .arg("--disable-extensions")
        .arg(format!("--user-data-dir={}", perfil_dir.display()))
        .arg(format!("--print-to-pdf={}", pdf_path.display()))
        .arg(&url_html)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null());

    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        cmd.creation_flags(CREATE_NO_WINDOW);
    }

    let mut filho = cmd
        .spawn()
        .map_err(|e| ErroDocumento::Gravacao(format!("falha ao iniciar navegador: {e}")))?;

    let inicio = Instant::now();
    let status = loop {
        match filho.try_wait() {
            Ok(Some(status)) => break status,
            Ok(None) => {
                if inicio.elapsed() >= TEMPO_LIMITE_CONVERSAO {
                    let _ = filho.kill();
                    let _ = filho.wait();
                    return Err(ErroDocumento::Gravacao(
                        "tempo limite excedido ao gerar PDF pelo navegador".to_string(),
                    ));
                }
                std::thread::sleep(INTERVALO_ESPERA);
            }
            Err(e) => {
                let _ = filho.kill();
                let _ = filho.wait();
                return Err(ErroDocumento::Gravacao(format!(
                    "falha ao aguardar o navegador: {e}"
                )));
            }
        }
    };

    if !status.success() {
        return Err(ErroDocumento::Gravacao(format!(
            "navegador encerrou com código de erro ({status})"
        )));
    }

    let bytes = Zeroizing::new(
        std::fs::read(&pdf_path)
            .map_err(|e| ErroDocumento::Gravacao(format!("leitura do PDF gerado: {e}")))?,
    );
    if !bytes.starts_with(b"%PDF-") {
        return Err(ErroDocumento::Gravacao(
            "o navegador não gerou um arquivo PDF válido".to_string(),
        ));
    }

    Ok(bytes)
}

fn caminho_para_file_url(caminho: &Path) -> Result<String, ErroDocumento> {
    let bruto = caminho.to_string_lossy();
    let normalizado = if let Some(unc) = bruto.strip_prefix(r"\\?\UNC\") {
        format!("//{}", unc.replace('\\', "/"))
    } else if let Some(sem_prefixo) = bruto.strip_prefix(r"\\?\") {
        sem_prefixo.replace('\\', "/")
    } else {
        bruto.replace('\\', "/")
    };

    let mut saida = String::from("file://");
    let bytes = normalizado.as_bytes();
    let tem_drive_windows = bytes.len() >= 2 && bytes[0].is_ascii_alphabetic() && bytes[1] == b':';

    if tem_drive_windows {
        saida.push('/');
    } else if !normalizado.starts_with('/') {
        return Err(ErroDocumento::Gravacao(
            "caminho temporário inválido para URL file://".to_string(),
        ));
    }

    for (idx, &b) in bytes.iter().enumerate() {
        let manter = b.is_ascii_alphanumeric()
            || matches!(b, b'/' | b'-' | b'_' | b'.' | b'~')
            || (tem_drive_windows && idx == 1 && b == b':');
        if manter {
            saida.push(char::from(b));
        } else {
            let _ = write!(saida, "%{b:02X}");
        }
    }

    Ok(saida)
}

#[cfg(test)]
mod testes {
    use super::*;

    #[test]
    fn converte_caminho_para_file_url_com_espacos_e_acentos() {
        #[cfg(windows)]
        {
            let p = Path::new(r"C:\Temp\Minha Pasta\doc ação.html");
            assert_eq!(
                caminho_para_file_url(p).expect("url"),
                "file:///C:/Temp/Minha%20Pasta/doc%20a%C3%A7%C3%A3o.html"
            );

            let unc = Path::new(r"\\?\C:\Users\Teste\a.html");
            assert_eq!(
                caminho_para_file_url(unc).expect("url unc"),
                "file:///C:/Users/Teste/a.html"
            );
        }
        #[cfg(not(windows))]
        {
            let p = Path::new("/tmp/Minha Pasta/doc ação.html");
            assert_eq!(
                caminho_para_file_url(p).expect("url"),
                "file:///tmp/Minha%20Pasta/doc%20a%C3%A7%C3%A3o.html"
            );
        }
    }

    #[test]
    fn primeiro_arquivo_existente_seleciona_primeiro_valido() {
        let dir = tempfile::tempdir().expect("dir");
        let inexistente = dir.path().join("nao-existe.exe");
        let valido = dir.path().join("browser.exe");
        std::fs::write(&valido, b"stub").expect("grava");

        let achado = primeiro_arquivo_existente(&[inexistente, valido.clone()]);
        assert_eq!(achado, Some(valido));
    }

    #[test]
    fn navegador_inexistente_retorna_erro_claro() {
        let err = gerar_com_navegador(Path::new("/caminho/inexistente/msedge.exe"), "<html/>")
            .expect_err("deve falhar");
        assert!(matches!(err, ErroDocumento::NavegadorNaoEncontrado));
        assert!(err.to_string().contains("Edge"));
    }

    #[test]
    fn navegador_falhando_nao_vaza_html_e_limpa_temporario() {
        let dir = tempfile::tempdir().expect("dir");
        let falso = dir.path().join("falso.exe");
        std::fs::write(&falso, b"nao-e-executavel").expect("grava");
        let html_segredo = "<html><body>SEGREDO_ULTRA_SENSIVEL_12345</body></html>";

        let err = gerar_com_navegador(&falso, html_segredo).expect_err("deve falhar");
        assert!(!err.to_string().contains("SEGREDO_ULTRA_SENSIVEL"));
    }

    #[test]
    fn gera_pdf_a_partir_de_html_quando_navegador_esta_disponivel() {
        let Some(navegador) = localizar_navegador() else {
            eprintln!("Aviso: Edge/Chromium não encontrado neste ambiente; pulando teste real de HTML->PDF.");
            return;
        };
        let html = "<!DOCTYPE html><html><head><meta charset=\"utf-8\"><style>body{font-family:sans-serif;}</style></head><body><h1>Contrato de Teste</h1><p>Razão Social: Acme Tecnologia Ltda.</p></body></html>";
        let pdf = gerar_com_navegador(&navegador, html).expect("PDF gerado pelo navegador");
        assert!(pdf.starts_with(b"%PDF-"));
        assert!(pdf.len() > 500);
    }
}
