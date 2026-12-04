//! Leitura versionada e gravação segura com detecção de conflito e releitura.

use std::collections::hash_map::DefaultHasher;
use std::fs::{self, OpenOptions};
use std::hash::{Hash, Hasher};
use std::io::{ErrorKind, Write};
use std::path::Path;
use std::sync::{Mutex, OnceLock};

use sha2::{Digest, Sha256};

use crate::erros::{ErroNucleo, Resultado};
use crate::pastas::{gravar_atomico, gravar_temporario};

const TRILHOS_TRAVA: usize = 64;

fn travas_por_caminho() -> &'static [Mutex<()>] {
    static TRAVAS: OnceLock<Vec<Mutex<()>>> = OnceLock::new();
    TRAVAS.get_or_init(|| (0..TRILHOS_TRAVA).map(|_| Mutex::new(())).collect())
}

fn indice_trava_caminho(caminho: &Path) -> usize {
    let absoluto = std::path::absolute(caminho).unwrap_or_else(|_| caminho.to_path_buf());
    let mut base = absoluto.clone();
    let mut sufixo = Vec::new();
    for ancestral in absoluto.ancestors() {
        if let Ok(canon) = fs::canonicalize(ancestral) {
            let mut montado = canon;
            for parte in sufixo.into_iter().rev() {
                montado.push(parte);
            }
            base = montado;
            break;
        }
        if let Some(nome) = ancestral.file_name() {
            sufixo.push(nome.to_os_string());
        }
    }
    let mut hasher = DefaultHasher::new();
    let texto = base.to_string_lossy();
    if cfg!(windows) {
        texto.to_lowercase().hash(&mut hasher);
    } else {
        texto.hash(&mut hasher);
    }
    (hasher.finish() as usize) % TRILHOS_TRAVA
}

/// Número padrão de tentativas de atualização em caso de alteração concorrente.
pub const TENTATIVAS_PADRAO: u32 = 5;

/// Impressão digital de um conteúdo textual medida pelo hash SHA-256 e tamanho em bytes.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Versao {
    /// Hash SHA-256 em hexadecimal dos bytes do texto.
    pub hash: String,
    /// Tamanho do texto em bytes.
    pub tamanho: u64,
}

impl Versao {
    /// Calcula a versão a partir dos bytes exatos de `texto`.
    pub fn de_texto(texto: &str) -> Versao {
        Versao {
            hash: hex::encode(Sha256::digest(texto.as_bytes())),
            tamanho: texto.len() as u64,
        }
    }
}

/// Conteúdo lido do disco acompanhado da versão correspondente.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Lido {
    /// Texto completo exatamente como está no arquivo (preservando BOM e quebras de linha).
    pub texto: String,
    /// Versão calculada sobre `texto`.
    pub versao: Versao,
}

/// Resultado de uma tentativa de gravação condicional.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ResultadoGravacao {
    /// O arquivo foi gravado com sucesso e assumiu a nova versão informada.
    Gravado(Versao),
    /// O arquivo mudou (ou surgiu/sumiu) desde a leitura esperada; nada foi gravado.
    Conflito,
}

/// Resultado consolidado de `atualizar_com_releitura`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SaidaAtualizacao {
    /// Indica se houve gravação efetiva no disco.
    pub gravou: bool,
    /// Quantas rodadas de leitura e tentativa foram executadas.
    pub tentativas: u32,
    /// Texto final conhecido para o arquivo após a conclusão.
    pub texto_final: Option<String>,
}

/// Lê o arquivo em `caminho` como UTF-8 preservando BOM e quebras de linha originais.
/// Devolve `Ok(None)` quando o arquivo não existe; demais erros de leitura ou UTF-8 inválido
/// retornam `Err`.
pub fn ler_versionado(caminho: &Path) -> Resultado<Option<Lido>> {
    let texto = match fs::read_to_string(caminho) {
        Ok(conteudo) => conteudo,
        Err(erro) if erro.kind() == ErrorKind::NotFound => return Ok(None),
        Err(erro) => return Err(ErroNucleo::arquivo(caminho)(erro)),
    };
    let versao = Versao::de_texto(&texto);
    Ok(Some(Lido { texto, versao }))
}

/// Confere o estado atual do arquivo em `caminho` contra `esperado` (`None` exige que o arquivo
/// não exista e faz criação exclusiva atômica; `Some(v)` exige que exista com o mesmo hash
/// SHA-256 de `v`) e grava `texto` de forma atômica apenas se não houver divergência.
///
/// Serializa gravações concorrentes no mesmo caminho dentro do processo para evitar corrida entre
/// releitura e renomeação; contra processos externos (ex.: Obsidian) em arquivos já existentes,
/// resta apenas a janela mínima entre a conferência do conteúdo e o `fs::rename`.
pub fn gravar_se_inalterado(
    caminho: &Path,
    esperado: Option<&Versao>,
    texto: &str,
) -> Resultado<ResultadoGravacao> {
    let trava = &travas_por_caminho()[indice_trava_caminho(caminho)];
    let _guarda = trava
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);

    let Some(versao_esperada) = esperado else {
        return criar_exclusivo_se_ausente(caminho, texto);
    };
    let Some(lido) = ler_versionado(caminho)? else {
        return Ok(ResultadoGravacao::Conflito);
    };
    if lido.versao.hash != versao_esperada.hash {
        return Ok(ResultadoGravacao::Conflito);
    }
    gravar_atomico(caminho, texto.as_bytes())?;
    Ok(ResultadoGravacao::Gravado(Versao::de_texto(texto)))
}

fn criar_exclusivo_se_ausente(caminho: &Path, texto: &str) -> Resultado<ResultadoGravacao> {
    if ler_versionado(caminho)?.is_some() {
        return Ok(ResultadoGravacao::Conflito);
    }
    let temporario = gravar_temporario(caminho, texto.as_bytes())?;
    criar_exclusivo_de_temporario(&temporario, caminho, texto)
}

#[cfg(windows)]
fn renomear_sem_sobrescrever(origem: &Path, destino: &Path) -> std::io::Result<()> {
    use std::os::windows::ffi::OsStrExt;

    #[link(name = "kernel32")]
    extern "system" {
        fn MoveFileExW(src: *const u16, dst: *const u16, flags: u32) -> i32;
    }

    let mut orig: Vec<u16> = origem.as_os_str().encode_wide().collect();
    let mut dest: Vec<u16> = destino.as_os_str().encode_wide().collect();
    if orig.contains(&0) || dest.contains(&0) {
        return Err(std::io::Error::new(
            ErrorKind::InvalidInput,
            "Caminho contém byte nulo",
        ));
    }
    orig.push(0);
    dest.push(0);

    // SAFETY: `orig` e `dest` são buffers UTF-16 válidos terminados em zero e vivos na chamada;
    // `flags = 0` garante falha com ERROR_ALREADY_EXISTS se `destino` já existir, evitando hard link + delete.
    let ok = unsafe { MoveFileExW(orig.as_ptr(), dest.as_ptr(), 0) };
    if ok != 0 {
        Ok(())
    } else {
        Err(std::io::Error::last_os_error())
    }
}

#[cfg(windows)]
fn criar_exclusivo_de_temporario(
    temporario: &Path,
    caminho: &Path,
    texto: &str,
) -> Resultado<ResultadoGravacao> {
    let resultado = match renomear_sem_sobrescrever(temporario, caminho) {
        Ok(()) => return Ok(ResultadoGravacao::Gravado(Versao::de_texto(texto))),
        Err(erro) if erro.kind() == ErrorKind::AlreadyExists => Ok(ResultadoGravacao::Conflito),
        Err(erro) if erro.kind() == ErrorKind::Unsupported => {
            criar_exclusivo_aberto(caminho, texto)
        }
        Err(erro) => Err(ErroNucleo::arquivo(caminho)(erro)),
    };
    let _ = fs::remove_file(temporario);
    resultado
}

#[cfg(not(windows))]
fn criar_exclusivo_de_temporario(
    temporario: &Path,
    caminho: &Path,
    texto: &str,
) -> Resultado<ResultadoGravacao> {
    let resultado = match fs::hard_link(temporario, caminho) {
        Ok(()) => Ok(ResultadoGravacao::Gravado(Versao::de_texto(texto))),
        Err(erro) if erro.kind() == ErrorKind::AlreadyExists => Ok(ResultadoGravacao::Conflito),
        Err(erro) if erro.kind() == ErrorKind::Unsupported => {
            criar_exclusivo_aberto(caminho, texto)
        }
        Err(erro) => Err(ErroNucleo::arquivo(caminho)(erro)),
    };
    let _ = fs::remove_file(temporario);
    resultado
}

fn criar_exclusivo_aberto(caminho: &Path, texto: &str) -> Resultado<ResultadoGravacao> {
    match OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(caminho)
    {
        Ok(mut arquivo) => {
            if let Err(erro) = arquivo.write_all(texto.as_bytes()) {
                drop(arquivo);
                let _ = fs::remove_file(caminho);
                return Err(ErroNucleo::arquivo(caminho)(erro));
            }
            Ok(ResultadoGravacao::Gravado(Versao::de_texto(texto)))
        }
        Err(erro) if erro.kind() == ErrorKind::AlreadyExists => Ok(ResultadoGravacao::Conflito),
        Err(erro) => Err(ErroNucleo::arquivo(caminho)(erro)),
    }
}

/// Lê o arquivo, calcula a atualização via `f` e grava somente se o disco permanecer igual ao que
/// foi lido. Em caso de conflito, relê o arquivo e reaplica `f` até `max_tentativas` vezes.
///
/// Observação: a janela entre a conferência dentro de `gravar_se_inalterado` e a troca do arquivo
/// é mínima, mas existe, e o Obsidian também pode gravar nesse intervalo.
pub fn atualizar_com_releitura<F>(
    caminho: &Path,
    max_tentativas: u32,
    mut f: F,
) -> Resultado<SaidaAtualizacao>
where
    F: FnMut(Option<&str>) -> Resultado<Option<String>>,
{
    for tentativa in 1..=max_tentativas {
        let lido = ler_versionado(caminho)?;
        let atual = lido.as_ref().map(|item| item.texto.as_str());
        let esperado = lido.as_ref().map(|item| &item.versao);

        let Some(novo) = f(atual)? else {
            return Ok(SaidaAtualizacao {
                gravou: false,
                tentativas: tentativa,
                texto_final: lido.map(|item| item.texto),
            });
        };

        if atual == Some(novo.as_str()) {
            return Ok(SaidaAtualizacao {
                gravou: false,
                tentativas: tentativa,
                texto_final: Some(novo),
            });
        }

        match gravar_se_inalterado(caminho, esperado, &novo)? {
            ResultadoGravacao::Gravado(_) => {
                return Ok(SaidaAtualizacao {
                    gravou: true,
                    tentativas: tentativa,
                    texto_final: Some(novo),
                });
            }
            ResultadoGravacao::Conflito => continue,
        }
    }

    Err(ErroNucleo::Modulo(format!(
        "O arquivo foi alterado por outro programa durante a gravação ({max_tentativas} tentativas): {}",
        caminho.display()
    )))
}
