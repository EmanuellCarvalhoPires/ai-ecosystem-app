//! Leitura, versão, gravação e criação de notas preservando BOM, fim de linha e bytes.

use std::fs;
use std::io::ErrorKind;
use std::path::Path;
use std::time::UNIX_EPOCH;

use ai_ecosystem_core::erros::ErroNucleo;
use ai_ecosystem_core::escrita::{
    gravar_se_inalterado, ler_versionado, Lido, ResultadoGravacao, Versao,
};
use serde::{Deserialize, Serialize};

use crate::caminho::{normalizar_relativo, resolver_no_cofre};
use crate::erros::{ErroNota, ResultadoNota};
use crate::TAMANHO_MAXIMO_BYTES;

/// Fim de linha usado no arquivo da nota.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum FimDeLinha {
    /// Só `\n`.
    Lf,
    /// Só `\r\n`.
    Crlf,
    /// Mistura de `\n`, `\r\n` ou `\r` solto: a nota só pode ser lida.
    Misto,
}

/// Nota lida do cofre, pronta para o editor.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct NotaLida {
    /// Caminho relativo normalizado.
    pub caminho: String,
    /// Texto sem BOM; com `\r\n` trocado por `\n` quando o fim de linha é CRLF.
    pub texto: String,
    pub fim_de_linha: FimDeLinha,
    /// Indica se o arquivo começa com BOM.
    pub bom: bool,
    /// Hash do texto exato lido do disco (com BOM e `\r\n`).
    pub versao: String,
    /// Tamanho do arquivo em bytes.
    pub tamanho: u64,
    /// Data de modificação em milissegundos desde 1970.
    pub mtime_ms: i64,
    pub somente_leitura: bool,
    pub motivo_somente_leitura: Option<String>,
}

/// Versão atual de uma nota no disco.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct VersaoNota {
    pub versao: String,
    pub mtime_ms: i64,
}

/// Resultado de uma tentativa de salvar uma nota.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(tag = "resultado", rename_all = "lowercase")]
pub enum ResultadoSalvar {
    /// A nota foi gravada e assumiu a nova versão.
    Gravado { versao: String, mtime_ms: i64 },
    /// O arquivo mudou no disco desde a leitura; nada foi gravado.
    Conflito { versao_disco: Option<String> },
}

/// Converte o erro de leitura do núcleo, separando o texto que não é UTF-8.
pub(crate) fn erro_de_leitura(erro: ErroNucleo, caminho: &str) -> ErroNota {
    if let ErroNucleo::Arquivo { origem, .. } = &erro {
        if origem.kind() == ErrorKind::InvalidData {
            return ErroNota::NaoEhUtf8(caminho.to_string());
        }
    }
    ErroNota::from(erro)
}

/// Lê a data de modificação do arquivo em milissegundos desde 1970.
pub(crate) fn mtime_ms(metadados: &fs::Metadata) -> i64 {
    match metadados.modified() {
        Ok(momento) => match momento.duration_since(UNIX_EPOCH) {
            Ok(duracao) => i64::try_from(duracao.as_millis()).unwrap_or(i64::MAX),
            Err(erro) => -i64::try_from(erro.duration().as_millis()).unwrap_or(i64::MAX),
        },
        Err(_) => 0,
    }
}

/// Lê os metadados do arquivo e devolve a data de modificação.
pub(crate) fn mtime_do_arquivo(real: &Path) -> ResultadoNota<i64> {
    let metadados = fs::metadata(real)
        .map_err(|erro| ErroNota::Disco(format!("{}: {erro}", real.display())))?;
    Ok(mtime_ms(&metadados))
}

/// Descobre o fim de linha do texto (já sem BOM).
pub(crate) fn detectar_fim_de_linha(texto: &str) -> FimDeLinha {
    let bytes = texto.as_bytes();
    let (mut crlf, mut lf, mut cr_solto) = (0usize, 0usize, 0usize);
    let mut i = 0;
    while i < bytes.len() {
        match bytes[i] {
            b'\r' => {
                if bytes.get(i + 1) == Some(&b'\n') {
                    crlf += 1;
                    i += 1;
                } else {
                    cr_solto += 1;
                }
            }
            b'\n' => lf += 1,
            _ => {}
        }
        i += 1;
    }
    if cr_solto > 0 || (crlf > 0 && lf > 0) {
        FimDeLinha::Misto
    } else if crlf > 0 {
        FimDeLinha::Crlf
    } else {
        FimDeLinha::Lf
    }
}

/// Lê uma nota do cofre, devolvendo o texto para o editor e o necessário para gravar de volta
/// os mesmos bytes.
pub fn ler_nota(cofre: &Path, caminho: &str) -> ResultadoNota<NotaLida> {
    let normalizado = normalizar_relativo(caminho)?;
    let real = resolver_no_cofre(cofre, &normalizado)?;
    ler_resolvido(normalizado, &real)
}

/// Lê o arquivo de texto já com o caminho normalizado e o caminho real resolvido dentro do cofre.
pub(crate) fn ler_resolvido(normalizado: String, real: &Path) -> ResultadoNota<NotaLida> {
    let metadados = match fs::metadata(real) {
        Ok(m) if m.is_file() => m,
        Ok(_) => return Err(ErroNota::NaoExiste(normalizado)),
        Err(erro) if erro.kind() == ErrorKind::NotFound => {
            return Err(ErroNota::NaoExiste(normalizado))
        }
        Err(erro) => return Err(ErroNota::Disco(format!("{normalizado}: {erro}"))),
    };
    if metadados.len() > TAMANHO_MAXIMO_BYTES {
        return Err(ErroNota::GrandeDemais {
            caminho: normalizado,
            tamanho: metadados.len(),
        });
    }

    let Lido { texto, versao } = ler_versionado(real)
        .map_err(|erro| erro_de_leitura(erro, &normalizado))?
        .ok_or_else(|| ErroNota::NaoExiste(normalizado.clone()))?;

    let (bom, sem_bom) = match texto.strip_prefix('\u{feff}') {
        Some(resto) => (true, resto),
        None => (false, texto.as_str()),
    };
    let fim_de_linha = detectar_fim_de_linha(sem_bom);
    let texto_editor = match fim_de_linha {
        FimDeLinha::Crlf => sem_bom.replace("\r\n", "\n"),
        FimDeLinha::Lf | FimDeLinha::Misto => sem_bom.to_string(),
    };
    let somente_leitura = fim_de_linha == FimDeLinha::Misto;
    let motivo_somente_leitura = somente_leitura.then(|| {
        "Esta nota mistura dois formatos de quebra de linha (LF e CRLF). Normalize o fim de linha para editar.".to_string()
    });

    // A data é lida depois do texto para acompanhar o que foi lido.
    let mtime = match fs::metadata(real) {
        Ok(m) => mtime_ms(&m),
        Err(_) => mtime_ms(&metadados),
    };

    Ok(NotaLida {
        caminho: normalizado,
        texto: texto_editor,
        fim_de_linha,
        bom,
        versao: versao.hash,
        tamanho: texto.len() as u64,
        mtime_ms: mtime,
        somente_leitura,
        motivo_somente_leitura,
    })
}

/// Devolve a versão atual da nota no disco, ou `None` se o arquivo não existe. Não aplica o
/// limite de tamanho.
pub fn versao_nota(cofre: &Path, caminho: &str) -> ResultadoNota<Option<VersaoNota>> {
    let normalizado = normalizar_relativo(caminho)?;
    let real = resolver_no_cofre(cofre, &normalizado)?;
    versao_resolvida(&normalizado, &real)
}

/// Versão do arquivo de texto já com o caminho normalizado e o caminho real resolvido.
pub(crate) fn versao_resolvida(
    normalizado: &str,
    real: &Path,
) -> ResultadoNota<Option<VersaoNota>> {
    let Some(lido) = ler_versionado(real).map_err(|erro| erro_de_leitura(erro, normalizado))?
    else {
        return Ok(None);
    };
    match fs::metadata(real) {
        Ok(m) => Ok(Some(VersaoNota {
            versao: lido.versao.hash,
            mtime_ms: mtime_ms(&m),
        })),
        Err(erro) if erro.kind() == ErrorKind::NotFound => Ok(None),
        Err(erro) => Err(ErroNota::Disco(format!("{normalizado}: {erro}"))),
    }
}

/// Confere o texto vindo do editor: só `\n` e dentro do limite de tamanho.
pub(crate) fn conferir_texto(normalizado: &str, texto: &str) -> ResultadoNota<()> {
    if texto.contains('\r') {
        return Err(ErroNota::TextoInvalido(
            "o texto do editor usa só \\n".to_string(),
        ));
    }
    if texto.len() as u64 > TAMANHO_MAXIMO_BYTES {
        return Err(ErroNota::GrandeDemais {
            caminho: normalizado.to_string(),
            tamanho: texto.len() as u64,
        });
    }
    Ok(())
}

/// Salva a nota se o arquivo no disco ainda estiver na versão `versao_base`; do contrário devolve
/// `Conflito` sem gravar. Restaura o BOM e o fim de linha originais.
pub fn salvar_nota(
    cofre: &Path,
    caminho: &str,
    texto: &str,
    fim_de_linha: FimDeLinha,
    bom: bool,
    versao_base: &str,
) -> ResultadoNota<ResultadoSalvar> {
    let normalizado = normalizar_relativo(caminho)?;
    let real = resolver_no_cofre(cofre, &normalizado)?;
    salvar_resolvido(normalizado, &real, texto, fim_de_linha, bom, versao_base)
}

/// Salva o arquivo de texto já com o caminho normalizado e o caminho real resolvido (mesmas
/// regras de `salvar_nota`).
pub(crate) fn salvar_resolvido(
    normalizado: String,
    real: &Path,
    texto: &str,
    fim_de_linha: FimDeLinha,
    bom: bool,
    versao_base: &str,
) -> ResultadoNota<ResultadoSalvar> {
    if fim_de_linha == FimDeLinha::Misto {
        return Err(ErroNota::SomenteLeitura(normalizado));
    }
    conferir_texto(&normalizado, texto)?;

    let mut final_ = String::with_capacity(texto.len() + 3);
    if bom {
        final_.push('\u{feff}');
    }
    match fim_de_linha {
        FimDeLinha::Crlf => final_.push_str(&texto.replace('\n', "\r\n")),
        FimDeLinha::Lf | FimDeLinha::Misto => final_.push_str(texto),
    }

    let esperada = Versao {
        hash: versao_base.to_string(),
        tamanho: 0,
    };
    match gravar_se_inalterado(real, Some(&esperada), &final_)? {
        ResultadoGravacao::Gravado(versao) => Ok(ResultadoSalvar::Gravado {
            versao: versao.hash,
            mtime_ms: mtime_do_arquivo(real)?,
        }),
        ResultadoGravacao::Conflito => {
            let versao_disco = ler_versionado(real)
                .map_err(|erro| erro_de_leitura(erro, &normalizado))?
                .map(|lido| lido.versao.hash);
            Ok(ResultadoSalvar::Conflito { versao_disco })
        }
    }
}

/// Normaliza uma nota com fim de linha misto (ou qualquer fim de linha) para `fim_de_linha_alvo`
/// (`Lf` ou `Crlf`), conferindo a versão base do disco e preservando o BOM original. Devolve a
/// nota relida do disco após a gravação.
pub fn normalizar_fim_de_linha(
    cofre: &Path,
    caminho: &str,
    fim_de_linha_alvo: FimDeLinha,
    versao_base: &str,
) -> ResultadoNota<NotaLida> {
    if fim_de_linha_alvo == FimDeLinha::Misto {
        return Err(ErroNota::OperacaoInvalida(
            "O fim de linha normalizado precisa ser LF ou CRLF.".to_string(),
        ));
    }
    let normalizado = normalizar_relativo(caminho)?;
    let real = resolver_no_cofre(cofre, &normalizado)?;
    let Lido { texto, versao } = ler_versionado(&real)
        .map_err(|erro| erro_de_leitura(erro, &normalizado))?
        .ok_or_else(|| ErroNota::NaoExiste(normalizado.clone()))?;
    if versao.hash != versao_base {
        return Err(ErroNota::OperacaoInvalida(
            "A nota mudou no disco antes da normalização. Recarregue a nota e tente de novo."
                .to_string(),
        ));
    }
    let (bom, sem_bom) = match texto.strip_prefix('\u{feff}') {
        Some(resto) => (true, resto),
        None => (false, texto.as_str()),
    };
    let texto_lf = sem_bom.replace("\r\n", "\n").replace('\r', "\n");
    match salvar_resolvido(
        normalizado.clone(),
        &real,
        &texto_lf,
        fim_de_linha_alvo,
        bom,
        versao_base,
    )? {
        ResultadoSalvar::Gravado { .. } => ler_resolvido(normalizado, &real),
        ResultadoSalvar::Conflito { .. } => Err(ErroNota::OperacaoInvalida(
            "A nota mudou no disco durante a normalização. Recarregue a nota e tente de novo."
                .to_string(),
        )),
    }
}

/// Cria uma nota nova (e as pastas que faltarem) sem nunca sobrescrever uma existente.
pub fn criar_nota(cofre: &Path, caminho: &str, texto_inicial: &str) -> ResultadoNota<NotaLida> {
    let normalizado = normalizar_relativo(caminho)?;
    let real = resolver_no_cofre(cofre, &normalizado)?;
    criar_resolvido(normalizado, &real, texto_inicial)
}

/// Cria o arquivo de texto já com o caminho normalizado e o caminho real resolvido (mesmas
/// regras de `criar_nota`).
pub(crate) fn criar_resolvido(
    normalizado: String,
    real: &Path,
    texto_inicial: &str,
) -> ResultadoNota<NotaLida> {
    conferir_texto(&normalizado, texto_inicial)?;

    if let Some(pai) = real.parent() {
        fs::create_dir_all(pai)
            .map_err(|erro| ErroNota::Disco(format!("{}: {erro}", pai.display())))?;
    }
    match gravar_se_inalterado(real, None, texto_inicial)? {
        ResultadoGravacao::Gravado(_) => ler_resolvido(normalizado, real),
        ResultadoGravacao::Conflito => Err(ErroNota::JaExiste(normalizado)),
    }
}

/// Cria uma nota vazia chamada "Sem título.md" na raiz do cofre, ou "Sem título N.md" (N de 1 a 99)
/// se o nome já existir.
pub fn criar_nota_sem_titulo(cofre: &Path) -> ResultadoNota<NotaLida> {
    for numero in 0..=99u32 {
        let caminho = if numero == 0 {
            "Sem título.md".to_string()
        } else {
            format!("Sem título {numero}.md")
        };
        match criar_nota(cofre, &caminho, "") {
            Err(ErroNota::JaExiste(_)) => continue,
            outro => return outro,
        }
    }
    Err(ErroNota::Limite(
        "Há notas sem título demais. Renomeie algumas.".to_string(),
    ))
}
