//! Caminhos de notas: todo caminho recebido é não confiável e precisa passar por aqui antes de
//! qualquer acesso ao disco.

use std::fs;
use std::path::{Path, PathBuf};

use crate::erros::{ErroNota, ResultadoNota};

/// Quantidade máxima de caracteres de um caminho relativo.
const MAXIMO_CARACTERES: usize = 400;

/// Cria o erro de caminho inválido com o motivo.
fn invalido(motivo: &str) -> ErroNota {
    ErroNota::CaminhoInvalido(motivo.to_string())
}

/// Diz se o segmento é um nome reservado do Windows (CON, PRN, AUX, NUL, COM1 a COM9, LPT1 a
/// LPT9), comparando sem diferenciar maiúsculas o trecho antes do primeiro ponto.
pub(crate) fn nome_reservado_do_windows(segmento: &str) -> bool {
    let base = segmento
        .split('.')
        .next()
        .unwrap_or("")
        .trim_end_matches(' ')
        .to_ascii_uppercase();
    matches!(base.as_str(), "CON" | "PRN" | "AUX" | "NUL")
        || matches!(
            base.strip_prefix("COM").or_else(|| base.strip_prefix("LPT")),
            Some(numero) if matches!(numero.as_bytes(), [b'1'..=b'9'])
        )
}

/// Normaliza o caminho relativo de uma nota: usa "/" como separador e recusa tudo o que não for
/// uma nota `.md` comum dentro do cofre (vazio, absoluto, com "..", oculto, com caracteres
/// proibidos ou de outra extensão).
pub fn normalizar_relativo(caminho: &str) -> ResultadoNota<String> {
    let normalizado = validar_relativo(caminho)?;

    let minusculo = normalizado.to_lowercase();
    if !minusculo.ends_with(".md") || minusculo.len() <= 3 {
        return Err(invalido("a nota precisa ter a extensão .md"));
    }

    Ok(normalizado)
}

/// Normaliza o caminho relativo de um arquivo de qualquer extensão: as mesmas regras de
/// `normalizar_relativo`, mas o último segmento só precisa ter extensão (um "." que não seja o
/// primeiro nem o último caractere).
pub fn normalizar_relativo_arquivo(caminho: &str) -> ResultadoNota<String> {
    let normalizado = validar_relativo(caminho)?;
    let nome = normalizado.rsplit('/').next().unwrap_or("");
    let tem_extensao = nome
        .char_indices()
        .any(|(i, c)| c == '.' && i > 0 && i + c.len_utf8() < nome.len());
    if !tem_extensao {
        return Err(invalido("o arquivo precisa ter extensão"));
    }
    Ok(normalizado)
}

/// Normaliza o caminho relativo de uma pasta (ou de um arquivo ou pasta, quando o tipo ainda não
/// é conhecido): só as regras gerais de segurança, sem exigir extensão.
pub fn normalizar_relativo_pasta(caminho: &str) -> ResultadoNota<String> {
    validar_relativo(caminho)
}

/// Valida e normaliza um caminho relativo ao cofre: usa "/" como separador e recusa caminho vazio,
/// absoluto, com "..", oculto, com caracteres proibidos ou com nomes reservados do Windows.
fn validar_relativo(caminho: &str) -> ResultadoNota<String> {
    let trocado = caminho.replace('\\', "/");
    let aparado = trocado.trim();
    let sem_ponto = aparado.strip_prefix("./").unwrap_or(aparado);

    if sem_ponto.is_empty() {
        return Err(invalido("o caminho está vazio"));
    }
    if sem_ponto.chars().count() > MAXIMO_CARACTERES {
        return Err(invalido("o caminho tem mais de 400 caracteres"));
    }
    if sem_ponto.starts_with('/') {
        return Err(invalido("o caminho precisa ser relativo ao cofre"));
    }
    let mut letras = sem_ponto.chars();
    if let (Some(primeira), Some(':')) = (letras.next(), letras.next()) {
        if primeira.is_ascii_alphabetic() {
            return Err(invalido("o caminho não pode ter letra de unidade"));
        }
    }
    if sem_ponto
        .chars()
        .any(|c| c.is_control() || matches!(c, '<' | '>' | ':' | '"' | '|' | '?' | '*'))
    {
        return Err(invalido("o caminho tem caracteres proibidos"));
    }

    for segmento in sem_ponto.split('/') {
        if segmento.is_empty() {
            return Err(invalido("o caminho tem uma pasta com nome vazio"));
        }
        if segmento == ".." {
            return Err(invalido("o caminho não pode conter \"..\""));
        }
        if segmento.starts_with('.') {
            return Err(invalido(
                "o caminho não pode ter pastas ou arquivos ocultos",
            ));
        }
        if segmento.ends_with(' ') || segmento.ends_with('.') {
            return Err(invalido("nenhum nome pode terminar em espaço ou ponto"));
        }
        if nome_reservado_do_windows(segmento) {
            return Err(invalido("o caminho usa um nome reservado do Windows"));
        }
    }

    Ok(sem_ponto.to_string())
}

/// Resolve o caminho relativo de uma nota dentro do cofre, garantindo que o resultado não sai da
/// pasta do cofre, nem por links simbólicos. Devolve o caminho não canônico para o acesso.
pub fn resolver_no_cofre(cofre: &Path, relativo: &str) -> ResultadoNota<PathBuf> {
    let normalizado = normalizar_relativo(relativo)?;
    resolver_validado(cofre, &normalizado)
}

/// Resolve o caminho relativo de um arquivo de qualquer extensão dentro do cofre, com as mesmas
/// garantias de `resolver_no_cofre`.
pub fn resolver_arquivo_no_cofre(cofre: &Path, relativo: &str) -> ResultadoNota<PathBuf> {
    let normalizado = normalizar_relativo_arquivo(relativo)?;
    resolver_validado(cofre, &normalizado)
}

/// Resolve o caminho relativo de uma pasta (ou de um arquivo ou pasta) dentro do cofre, com as
/// mesmas garantias de `resolver_no_cofre`.
pub fn resolver_pasta_no_cofre(cofre: &Path, relativo: &str) -> ResultadoNota<PathBuf> {
    let normalizado = normalizar_relativo_pasta(relativo)?;
    resolver_validado(cofre, &normalizado)
}

/// Junta o caminho já normalizado ao cofre e confere, pelo ancestral existente mais próximo, que
/// o resultado não sai da pasta do cofre (nem por links simbólicos).
fn resolver_validado(cofre: &Path, normalizado: &str) -> ResultadoNota<PathBuf> {
    let cofre_canonico = fs::canonicalize(cofre)
        .map_err(|erro| ErroNota::Disco(format!("{}: {erro}", cofre.display())))?;

    let mut resultado = cofre.to_path_buf();
    for segmento in normalizado.split('/') {
        resultado.push(segmento);
    }

    // Procura o ancestral existente mais próximo e confere que ele continua dentro do cofre.
    for ancestral in resultado.ancestors() {
        match fs::canonicalize(ancestral) {
            Ok(canonico) => {
                if canonico.starts_with(&cofre_canonico) {
                    return Ok(resultado);
                }
                return Err(ErroNota::ForaDoCofre);
            }
            Err(_) => {
                // Um link simbólico quebrado existe no disco mas não se resolve: não é seguro.
                if fs::symlink_metadata(ancestral).is_ok() {
                    return Err(ErroNota::ForaDoCofre);
                }
            }
        }
    }
    Err(ErroNota::ForaDoCofre)
}
