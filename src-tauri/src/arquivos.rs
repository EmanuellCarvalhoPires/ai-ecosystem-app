//! Comandos de leitura de documentos do cofre (docx, xlsx, pdf e csv). Só leem: nada é gravado.

use std::io::ErrorKind;
use std::path::{Path, PathBuf};

use ai_ecosystem_index::exibicao_docx::{self, DocumentoExibicao};
use ai_ecosystem_index::{leitor_pdf, leitor_xlsx, tabular};
use ai_ecosystem_notas::arquivo_texto;
use ai_ecosystem_notas::caminho::{
    normalizar_relativo_arquivo, resolver_arquivo_no_cofre, resolver_pasta_no_cofre,
};
use serde::Serialize;
use tauri::State;

use super::notas::{em_segundo_plano, pasta_do_cofre};
use super::{texto, EstadoApp};

/// Maior documento (docx, xlsx, pdf) que os comandos abrem.
pub const TAMANHO_MAXIMO_DOCUMENTO: u64 = 50 * 1024 * 1024;
/// Máximo de linhas devolvidas por aba ou tabela.
pub const LIMITE_LINHAS: usize = 5000;
/// Máximo de colunas devolvidas por linha.
pub const LIMITE_COLUNAS: usize = 200;
/// Maior texto aceito por `tabela_csv_texto` (o mesmo limite da nota).
const LIMITE_TEXTO_BYTES: usize = 2 * 1024 * 1024;

/// Uma aba da planilha, com o aviso de corte, as células numéricas e as linhas congeladas.
#[derive(Serialize)]
pub struct AbaPlanilha {
    pub nome: String,
    pub linhas: Vec<Vec<String>>,
    pub numericas: Vec<Vec<usize>>,
    pub linhas_congeladas: u32,
    pub truncada: bool,
}

/// Tabela lida de um texto delimitado, com o aviso de corte.
#[derive(Serialize)]
pub struct TabelaCsv {
    pub delimitador: String,
    pub linhas: Vec<Vec<String>>,
    pub truncada: bool,
}

/// Lê um documento do cofre depois de conferir caminho, extensão e tamanho.
fn ler_documento(cofre: &Path, caminho: &str, extensao: &str) -> Result<Vec<u8>, String> {
    let normalizado = normalizar_relativo_arquivo(caminho).map_err(texto)?;
    let real = resolver_arquivo_no_cofre(cofre, &normalizado).map_err(texto)?;
    let extensao_real = normalizado
        .rsplit('/')
        .next()
        .and_then(|nome| nome.rsplit_once('.'))
        .map(|(_, ext)| ext.to_lowercase())
        .unwrap_or_default();
    if extensao_real != extensao {
        return Err(format!("Este comando só abre arquivos .{extensao}."));
    }
    let metadados = match std::fs::metadata(&real) {
        Ok(m) if m.is_file() => m,
        Ok(_) => return Err(format!("O arquivo não existe: {caminho}")),
        Err(erro) if erro.kind() == ErrorKind::NotFound => {
            return Err(format!("O arquivo não existe: {caminho}"))
        }
        Err(erro) => return Err(texto(erro)),
    };
    if metadados.len() > TAMANHO_MAXIMO_DOCUMENTO {
        return Err("O arquivo tem mais de 50 MB e não pode ser aberto aqui.".to_string());
    }
    std::fs::read(&real).map_err(texto)
}

/// Corta a tabela em `LIMITE_LINHAS` linhas e `LIMITE_COLUNAS` colunas; o `bool` diz se cortou.
fn cortar_tabela(mut linhas: Vec<Vec<String>>) -> (Vec<Vec<String>>, bool) {
    let mut cortou = false;
    if linhas.len() > LIMITE_LINHAS {
        linhas.truncate(LIMITE_LINHAS);
        cortou = true;
    }
    for linha in &mut linhas {
        if linha.len() > LIMITE_COLUNAS {
            linha.truncate(LIMITE_COLUNAS);
            cortou = true;
        }
    }
    (linhas, cortou)
}

/// Converte um texto delimitado em tabela cortada.
fn montar_tabela(conteudo: &str) -> TabelaCsv {
    let tabela = tabular::analisar_delimitado(conteudo);
    let (linhas, truncada) = cortar_tabela(tabela.linhas);
    TabelaCsv {
        delimitador: tabela.delimitador.to_string(),
        linhas,
        truncada,
    }
}

/// Blocos e avisos de um arquivo `.docx` do cofre para exibição.
#[tauri::command]
pub(crate) async fn documento_docx(
    estado: State<'_, EstadoApp>,
    caminho: String,
) -> Result<DocumentoExibicao, String> {
    let cofre = pasta_do_cofre(&estado).await?;
    em_segundo_plano(move || {
        let bytes = ler_documento(&cofre, &caminho, "docx")?;
        exibicao_docx::analisar_docx_exibicao(&bytes)
    })
    .await
}

/// Abas de um arquivo `.xlsx` do cofre, cada uma cortada nos limites e com valores formatados.
#[tauri::command]
pub(crate) async fn planilha_xlsx(
    estado: State<'_, EstadoApp>,
    caminho: String,
) -> Result<Vec<AbaPlanilha>, String> {
    let cofre = pasta_do_cofre(&estado).await?;
    em_segundo_plano(move || {
        let bytes = ler_documento(&cofre, &caminho, "xlsx")?;
        let abas = leitor_xlsx::analisar_xlsx_exibicao(&bytes)?;
        Ok(abas
            .into_iter()
            .map(|aba| {
                let (linhas, truncada) = cortar_tabela(aba.linhas);
                let mut numericas = aba.numericas;
                if numericas.len() > LIMITE_LINHAS {
                    numericas.truncate(LIMITE_LINHAS);
                }
                for cols in &mut numericas {
                    cols.retain(|&c| c < LIMITE_COLUNAS);
                }
                AbaPlanilha {
                    nome: aba.nome,
                    linhas,
                    numericas,
                    linhas_congeladas: aba.linhas_congeladas,
                    truncada,
                }
            })
            .collect())
    })
    .await
}

/// Texto de cada página de um arquivo `.pdf` do cofre.
#[tauri::command]
pub(crate) async fn pdf_texto(
    estado: State<'_, EstadoApp>,
    caminho: String,
) -> Result<Vec<String>, String> {
    let cofre = pasta_do_cofre(&estado).await?;
    em_segundo_plano(move || {
        let bytes = ler_documento(&cofre, &caminho, "pdf")?;
        leitor_pdf::extrair_paginas_pdf(&bytes)
    })
    .await
}

/// Tabela de um arquivo `.csv` do cofre (UTF-8, até 2 MB).
#[tauri::command]
pub(crate) async fn tabela_csv(
    estado: State<'_, EstadoApp>,
    caminho: String,
) -> Result<TabelaCsv, String> {
    let cofre = pasta_do_cofre(&estado).await?;
    em_segundo_plano(move || {
        let normalizado = normalizar_relativo_arquivo(&caminho).map_err(texto)?;
        if !normalizado.to_lowercase().ends_with(".csv") {
            return Err("Este comando só abre arquivos .csv.".to_string());
        }
        let lida = arquivo_texto::ler_arquivo_texto(&cofre, &caminho).map_err(texto)?;
        Ok(montar_tabela(&lida.texto))
    })
    .await
}

/// Tabela de um texto delimitado que o editor ainda não gravou.
#[tauri::command]
pub(crate) async fn tabela_csv_texto(conteudo: String) -> Result<TabelaCsv, String> {
    if conteudo.len() > LIMITE_TEXTO_BYTES {
        return Err("O texto é grande demais para a grade.".to_string());
    }
    em_segundo_plano(move || Ok(montar_tabela(&conteudo))).await
}

/// Valida e resolve um arquivo existente no cofre para abertura no aplicativo padrão do sistema.
fn resolver_arquivo_para_abrir(cofre: &Path, caminho: &str) -> Result<PathBuf, String> {
    let real = resolver_pasta_no_cofre(cofre, caminho).map_err(texto)?;
    match std::fs::metadata(&real) {
        Ok(m) if m.is_file() => Ok(real),
        Ok(_) => Err(format!("O caminho não é um arquivo: {caminho}")),
        Err(erro) if erro.kind() == ErrorKind::NotFound => {
            Err(format!("O arquivo não existe: {caminho}"))
        }
        Err(erro) => Err(texto(erro)),
    }
}

/// Valida e resolve um arquivo ou pasta existente no cofre para exibição no gerenciador de arquivos.
fn resolver_item_no_cofre(cofre: &Path, caminho: &str) -> Result<PathBuf, String> {
    let real = resolver_pasta_no_cofre(cofre, caminho).map_err(texto)?;
    match std::fs::metadata(&real) {
        Ok(_) => Ok(real),
        Err(erro) if erro.kind() == ErrorKind::NotFound => {
            Err(format!("O arquivo ou pasta não existe: {caminho}"))
        }
        Err(erro) => Err(texto(erro)),
    }
}

/// Abre o gerenciador de arquivos do sistema destacando o arquivo ou pasta informado.
pub(crate) fn abrir_no_explorer_caminho(caminho: &Path) -> Result<(), String> {
    let bruto = caminho.to_string_lossy();
    let alvo = bruto.strip_prefix(r"\\?\").unwrap_or(&bruto);

    #[cfg(target_os = "windows")]
    {
        use std::os::windows::process::CommandExt;
        let seguro = alvo.replace('"', "");
        std::process::Command::new("explorer.exe")
            .raw_arg(format!("/select,\"{seguro}\""))
            .spawn()
            .map(|_| ())
            .map_err(texto)
    }
    #[cfg(target_os = "macos")]
    {
        std::process::Command::new("open")
            .args(["-R", alvo])
            .spawn()
            .map(|_| ())
            .map_err(texto)
    }
    #[cfg(all(unix, not(target_os = "macos")))]
    {
        let pasta = Path::new(alvo)
            .parent()
            .filter(|p| !p.as_os_str().is_empty())
            .unwrap_or_else(|| Path::new(alvo));
        std::process::Command::new("xdg-open")
            .arg(pasta)
            .spawn()
            .map(|_| ())
            .map_err(texto)
    }
}

/// Abre um arquivo existente no aplicativo padrão do sistema operacional.
pub(crate) fn abrir_caminho_no_sistema(caminho: &Path) -> Result<(), String> {
    let bruto = caminho.to_string_lossy();
    let alvo = bruto.strip_prefix(r"\\?\").unwrap_or(&bruto);

    #[cfg(target_os = "windows")]
    {
        use windows::core::PCWSTR;
        use windows::Win32::UI::Shell::ShellExecuteW;
        use windows::Win32::UI::WindowsAndMessaging::SW_SHOWNORMAL;

        let op_utf16: Vec<u16> = "open\0".encode_utf16().collect();
        let alvo_utf16: Vec<u16> = alvo.encode_utf16().chain(std::iter::once(0)).collect();
        // SAFETY: os ponteiros UTF-16 terminam em NUL e permanecem válidos durante toda a chamada.
        let resultado = unsafe {
            ShellExecuteW(
                None,
                PCWSTR(op_utf16.as_ptr()),
                PCWSTR(alvo_utf16.as_ptr()),
                PCWSTR::null(),
                PCWSTR::null(),
                SW_SHOWNORMAL,
            )
        };
        let codigo = resultado.0 as isize;
        if codigo <= 32 {
            if codigo == 31 {
                return Err(
                    "Nenhum aplicativo padrão está associado a este tipo de arquivo.".to_string(),
                );
            }
            return Err(format!(
                "Não foi possível abrir o arquivo no aplicativo padrão (código {codigo})."
            ));
        }
        Ok(())
    }
    #[cfg(target_os = "macos")]
    {
        std::process::Command::new("open")
            .arg(alvo)
            .spawn()
            .map(|_| ())
            .map_err(texto)
    }
    #[cfg(all(unix, not(target_os = "macos")))]
    {
        std::process::Command::new("xdg-open")
            .arg(alvo)
            .spawn()
            .map(|_| ())
            .map_err(texto)
    }
}

/// Abre um arquivo do cofre no aplicativo padrão do sistema operacional.
#[tauri::command]
pub(crate) async fn arquivo_abrir_no_sistema(
    estado: State<'_, EstadoApp>,
    caminho: String,
) -> Result<(), String> {
    let cofre = pasta_do_cofre(&estado).await?;
    em_segundo_plano(move || {
        let real = resolver_arquivo_para_abrir(&cofre, &caminho)?;
        abrir_caminho_no_sistema(&real)
    })
    .await
}

/// Abre o gerenciador de arquivos do sistema operacional selecionando o arquivo ou pasta do cofre.
#[tauri::command]
pub(crate) async fn arquivo_abrir_no_explorer(
    estado: State<'_, EstadoApp>,
    caminho: String,
) -> Result<(), String> {
    let cofre = pasta_do_cofre(&estado).await?;
    em_segundo_plano(move || {
        let real = resolver_item_no_cofre(&cofre, &caminho)?;
        abrir_no_explorer_caminho(&real)
    })
    .await
}

#[cfg(test)]
mod testes {
    use super::*;
    use tempfile::TempDir;

    #[test]
    fn cortar_tabela_limita_linhas_e_colunas() {
        let larga = vec!["x".to_string(); LIMITE_COLUNAS + 5];
        let linhas = vec![larga; LIMITE_LINHAS + 10];
        let (cortada, truncada) = cortar_tabela(linhas);
        assert!(truncada);
        assert_eq!(cortada.len(), LIMITE_LINHAS);
        assert!(cortada.iter().all(|l| l.len() == LIMITE_COLUNAS));

        let (inteira, truncada) = cortar_tabela(vec![vec!["a".to_string(), "b".to_string()]]);
        assert!(!truncada);
        assert_eq!(inteira.len(), 1);
    }

    #[test]
    fn ler_documento_recusa_extensao_errada() {
        let cofre = TempDir::new().unwrap();
        std::fs::write(cofre.path().join("a.xlsx"), b"x").unwrap();
        let erro = ler_documento(cofre.path(), "a.xlsx", "docx").unwrap_err();
        assert_eq!(erro, "Este comando só abre arquivos .docx.");
        let erro = ler_documento(cofre.path(), "nao.docx", "docx").unwrap_err();
        assert!(erro.starts_with("O arquivo não existe"), "{erro}");
        assert_eq!(ler_documento(cofre.path(), "a.xlsx", "xlsx").unwrap(), b"x");
    }

    #[test]
    fn resolver_arquivo_para_abrir_valida_arquivo_e_recusa_pasta_ou_escape() {
        let cofre = TempDir::new().unwrap();
        std::fs::create_dir(cofre.path().join("Docs")).unwrap();
        std::fs::write(cofre.path().join("Docs/Manual.docx"), b"docx").unwrap();
        std::fs::write(cofre.path().join("LEIAME"), b"txt").unwrap();

        let resolvido = resolver_arquivo_para_abrir(cofre.path(), "Docs/Manual.docx").unwrap();
        assert_eq!(resolvido, cofre.path().join("Docs").join("Manual.docx"));

        let sem_extensao = resolver_arquivo_para_abrir(cofre.path(), "LEIAME").unwrap();
        assert_eq!(sem_extensao, cofre.path().join("LEIAME"));

        let erro_pasta = resolver_arquivo_para_abrir(cofre.path(), "Docs").unwrap_err();
        assert!(
            erro_pasta.starts_with("O caminho não é um arquivo"),
            "{erro_pasta}"
        );

        let erro_ausente =
            resolver_arquivo_para_abrir(cofre.path(), "Docs/Falta.pptx").unwrap_err();
        assert!(
            erro_ausente.starts_with("O arquivo não existe"),
            "{erro_ausente}"
        );

        assert!(resolver_arquivo_para_abrir(cofre.path(), "../fora.docx").is_err());
        assert!(resolver_arquivo_para_abrir(cofre.path(), ".git/config").is_err());
    }

    #[test]
    fn resolver_item_no_cofre_aceita_arquivo_e_pasta_e_recusa_escape() {
        let cofre = TempDir::new().unwrap();
        std::fs::create_dir(cofre.path().join("Pasta")).unwrap();
        std::fs::write(cofre.path().join("Pasta/Nota.md"), b"ok").unwrap();

        assert_eq!(
            resolver_item_no_cofre(cofre.path(), "Pasta/Nota.md").unwrap(),
            cofre.path().join("Pasta").join("Nota.md")
        );
        assert_eq!(
            resolver_item_no_cofre(cofre.path(), "Pasta").unwrap(),
            cofre.path().join("Pasta")
        );

        let erro_ausente = resolver_item_no_cofre(cofre.path(), "Pasta/Falta.md").unwrap_err();
        assert!(
            erro_ausente.starts_with("O arquivo ou pasta não existe"),
            "{erro_ausente}"
        );
        assert!(resolver_item_no_cofre(cofre.path(), "../fora").is_err());
        assert!(resolver_item_no_cofre(cofre.path(), ".obsidian").is_err());
    }
}
