//! Baixa o MinGit portátil (Git for Windows) para a pasta de dados quando o `git` do
//! sistema não está instalado. Sem privilégio de administrador; o SHA-256 é fixo.

use std::fs::{self, File};
use std::io::{Cursor, Write};
use std::path::{Path, PathBuf};
use std::sync::OnceLock;

#[cfg(windows)]
use std::time::Duration;

#[cfg(windows)]
use sha2::{Digest, Sha256};
use tokio::sync::Mutex;
use zip::ZipArchive;

use crate::erros::{ErroGit, ResultadoGit};
use crate::localizar::{
    binario_mingit, lembrar_binario_git, localizar_git_no_sistema, pasta_mingit,
};

/// Relatório de progresso do download/extração (para a interface).
#[derive(Debug, Clone)]
pub struct ProgressoInstalacaoGit {
    pub etapa: String,
    pub bytes: u64,
    pub total: Option<u64>,
}

#[cfg(all(windows, target_arch = "x86_64"))]
mod pacote {
    pub const VERSAO: &str = "2.51.2.2";
    pub const URL: &str = "https://github.com/git-for-windows/git/releases/download/v2.51.2.windows.2/MinGit-2.51.2.2-64-bit.zip";
    pub const SHA256: &str = "3133d7ff6ffac9bef6e946226a4b4354b4d263c59b73cda320b03775589dd402";
}

#[cfg(all(windows, target_arch = "aarch64"))]
mod pacote {
    pub const VERSAO: &str = "2.51.2.2";
    pub const URL: &str = "https://github.com/git-for-windows/git/releases/download/v2.51.2.windows.2/MinGit-2.51.2.2-arm64.zip";
    pub const SHA256: &str = "bf19ff3d6b13d64f1876f02a2a891c38d88d8ac2466c8e49f347f3ead15a5106";
}

#[cfg(not(windows))]
mod pacote {
    pub const VERSAO: &str = "";
    pub const URL: &str = "";
    pub const SHA256: &str = "";
}

static TRAVA: OnceLock<Mutex<()>> = OnceLock::new();

fn trava() -> &'static Mutex<()> {
    TRAVA.get_or_init(|| Mutex::new(()))
}

/// Se o Git já está no PC, devolve o caminho; senão baixa o MinGit (Windows) e devolve o novo binário.
pub async fn garantir_git(
    pasta_dados: &Path,
    mut progresso: impl FnMut(ProgressoInstalacaoGit),
) -> ResultadoGit<PathBuf> {
    let _guarda = trava().lock().await;
    if let Some(caminho) = localizar_git_no_sistema() {
        lembrar_binario_git(caminho.clone());
        return Ok(caminho);
    }
    #[cfg(not(windows))]
    {
        let _ = pasta_dados;
        let _ = &mut progresso;
        return Err(ErroGit::GitAusente(
            "O Git não foi encontrado neste computador. Instale o Git (ex.: git via o gerenciador de pacotes) e reinicie o aplicativo."
                .to_string(),
        ));
    }
    #[cfg(windows)]
    {
        progresso(ProgressoInstalacaoGit {
            etapa: format!("Baixando o Git {} (MinGit portátil)...", pacote::VERSAO),
            bytes: 0,
            total: None,
        });
        let bytes = baixar_mingit(&mut progresso).await?;
        progresso(ProgressoInstalacaoGit {
            etapa: "Conferindo o arquivo baixado...".into(),
            bytes: bytes.len() as u64,
            total: Some(bytes.len() as u64),
        });
        conferir_sha256(&bytes)?;
        progresso(ProgressoInstalacaoGit {
            etapa: "Extraindo o Git...".into(),
            bytes: bytes.len() as u64,
            total: Some(bytes.len() as u64),
        });
        extrair_mingit(pasta_dados, &bytes)?;
        let binario = binario_mingit(pasta_dados);
        if !binario.is_file() {
            return Err(ErroGit::GitAusente(
                "O MinGit foi extraído, mas o git.exe não apareceu na pasta esperada.".into(),
            ));
        }
        lembrar_binario_git(binario.clone());
        progresso(ProgressoInstalacaoGit {
            etapa: format!("Git {} pronto.", pacote::VERSAO),
            bytes: bytes.len() as u64,
            total: Some(bytes.len() as u64),
        });
        Ok(binario)
    }
}

#[cfg(windows)]
async fn baixar_mingit(
    progresso: &mut impl FnMut(ProgressoInstalacaoGit),
) -> ResultadoGit<Vec<u8>> {
    let cliente = reqwest::Client::builder()
        .user_agent("AI-Ecosystem")
        .timeout(Duration::from_secs(600))
        .build()
        .map_err(|e| {
            ErroGit::GitAusente(format!("Não foi possível preparar o download do Git: {e}"))
        })?;
    let resposta = cliente
        .get(pacote::URL)
        .send()
        .await
        .map_err(|e| {
            ErroGit::GitAusente(format!(
                "Não foi possível baixar o Git ({e}). Verifique a internet ou instale o Git para Windows em https://git-scm.com/download/win."
            ))
        })?;
    if !resposta.status().is_success() {
        return Err(ErroGit::GitAusente(format!(
            "O download do Git falhou (HTTP {}). Instale o Git para Windows em https://git-scm.com/download/win.",
            resposta.status()
        )));
    }
    let total = resposta.content_length();
    let bytes = resposta.bytes().await.map_err(|e| {
        ErroGit::GitAusente(format!("A transferência do Git foi interrompida: {e}"))
    })?;
    progresso(ProgressoInstalacaoGit {
        etapa: "Download concluído.".into(),
        bytes: bytes.len() as u64,
        total: total.or(Some(bytes.len() as u64)),
    });
    Ok(bytes.to_vec())
}

#[cfg(windows)]
fn conferir_sha256(bytes: &[u8]) -> ResultadoGit<()> {
    let hash = hex::encode(Sha256::digest(bytes));
    if !hash.eq_ignore_ascii_case(pacote::SHA256) {
        return Err(ErroGit::GitAusente(
            "O SHA-256 do Git baixado não confere. Nada foi instalado. Instale o Git para Windows em https://git-scm.com/download/win."
                .into(),
        ));
    }
    Ok(())
}

/// Extrai o zip do MinGit em `pasta_dados/git-mingit`. Visível nos testes.
pub fn extrair_mingit(pasta_dados: &Path, zip_bytes: &[u8]) -> ResultadoGit<()> {
    let destino = pasta_mingit(pasta_dados);
    let temporario = pasta_dados.join(format!(
        "{}.tmp.{}",
        crate::localizar::PASTA_MINGIT,
        std::process::id()
    ));
    if temporario.exists() {
        fs::remove_dir_all(&temporario).map_err(|e| {
            ErroGit::GitAusente(format!(
                "Não foi possível limpar a pasta temporária do Git: {e}"
            ))
        })?;
    }
    fs::create_dir_all(&temporario)
        .map_err(|e| ErroGit::GitAusente(format!("Não foi possível criar a pasta do Git: {e}")))?;
    if let Err(erro) = extrair_zip_seguro(&temporario, zip_bytes) {
        let _ = fs::remove_dir_all(&temporario);
        return Err(erro);
    }
    if destino.exists() {
        fs::remove_dir_all(&destino).map_err(|e| {
            ErroGit::GitAusente(format!(
                "Não foi possível substituir a pasta antiga do Git: {e}"
            ))
        })?;
    }
    fs::rename(&temporario, &destino).map_err(|e| {
        let _ = fs::remove_dir_all(&temporario);
        ErroGit::GitAusente(format!(
            "Não foi possível finalizar a instalação do Git: {e}"
        ))
    })?;
    Ok(())
}

fn extrair_zip_seguro(destino: &Path, zip_bytes: &[u8]) -> ResultadoGit<()> {
    let mut arquivo = ZipArchive::new(Cursor::new(zip_bytes))
        .map_err(|e| ErroGit::GitAusente(format!("O pacote do Git não é um zip válido: {e}")))?;
    for indice in 0..arquivo.len() {
        let mut entrada = arquivo
            .by_index(indice)
            .map_err(|e| ErroGit::GitAusente(format!("Entrada inválida no pacote do Git: {e}")))?;
        let nome = entrada.name().replace('\\', "/");
        if nome.ends_with('/') {
            continue;
        }
        if !caminho_zip_seguro(&nome) {
            return Err(ErroGit::GitAusente(format!(
                "O pacote do Git tenta gravar fora da pasta ({nome})."
            )));
        }
        let alvo = destino.join(Path::new(&nome));
        if let Some(pai) = alvo.parent() {
            fs::create_dir_all(pai).map_err(|e| {
                ErroGit::GitAusente(format!("Não foi possível criar {} : {e}", pai.display()))
            })?;
        }
        let mut saida = File::create(&alvo).map_err(|e| {
            ErroGit::GitAusente(format!("Não foi possível gravar {}: {e}", alvo.display()))
        })?;
        std::io::copy(&mut entrada, &mut saida)
            .map_err(|e| ErroGit::GitAusente(format!("Falha ao extrair {nome}: {e}")))?;
        saida.flush().ok();
    }
    Ok(())
}

fn caminho_zip_seguro(caminho: &str) -> bool {
    if caminho.is_empty() || caminho.starts_with('/') {
        return false;
    }
    let mut partes = caminho.split('/');
    partes.clone().next().is_some_and(|p| !p.is_empty())
        && partes.all(|parte| !parte.is_empty() && parte != "." && parte != "..")
}

#[cfg(test)]
mod testes {
    use super::*;
    use std::io::Write;
    use zip::write::SimpleFileOptions;
    use zip::ZipWriter;

    fn zip_com(nome: &str, conteudo: &[u8]) -> Vec<u8> {
        let mut buf = Cursor::new(Vec::new());
        {
            let mut zip = ZipWriter::new(&mut buf);
            zip.start_file(nome, SimpleFileOptions::default()).unwrap();
            zip.write_all(conteudo).unwrap();
            zip.finish().unwrap();
        }
        buf.into_inner()
    }

    #[test]
    fn recusa_caminho_com_parent() {
        assert!(!caminho_zip_seguro("../git.exe"));
        assert!(!caminho_zip_seguro("cmd/../../git.exe"));
        assert!(caminho_zip_seguro("cmd/git.exe"));
    }

    #[test]
    fn extrai_cmd_git_exe() {
        let pasta = tempfile::tempdir().unwrap();
        let zip = zip_com("cmd/git.exe", b"fake-git");
        extrair_mingit(pasta.path(), &zip).unwrap();
        let alvo = binario_mingit(pasta.path());
        assert_eq!(fs::read(&alvo).unwrap(), b"fake-git");
    }

    #[test]
    fn recusa_zip_com_traversal() {
        let pasta = tempfile::tempdir().unwrap();
        let zip = zip_com("../fora.exe", b"x");
        let erro = extrair_mingit(pasta.path(), &zip).unwrap_err();
        let msg = erro.to_string();
        assert!(msg.contains("fora"), "{msg}");
        assert!(!pasta.path().join("fora.exe").exists());
    }
}
