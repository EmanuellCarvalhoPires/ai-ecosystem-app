//! Arquivos de texto do cofre que não são Markdown (canvas e bases): a mesma leitura, versão,
//! gravação e criação fiéis das notas (BOM, fim de linha, limite de 2 MB, conflito por versão),
//! trocando só a normalização do caminho.

use std::path::{Path, PathBuf};

use crate::caminho::{normalizar_relativo_arquivo, resolver_arquivo_no_cofre};
use crate::erros::{ErroNota, ResultadoNota};
use crate::nota::{
    criar_resolvido, ler_resolvido, salvar_resolvido, versao_resolvida, FimDeLinha, NotaLida,
    ResultadoSalvar, VersaoNota,
};

/// Extensões (em minúsculas, sem ponto) que o app edita como texto além das notas `.md`:
/// canvas, bases, texto puro, csv, json, jsonl e html.
pub const EXTENSOES_TEXTO: &[&str] = &[
    "canvas", "base", "txt", "csv", "json", "jsonl", "html", "htm",
];

/// Normaliza o caminho e exige uma extensão de `EXTENSOES_TEXTO`.
fn normalizar_texto(caminho: &str) -> ResultadoNota<String> {
    let normalizado = normalizar_relativo_arquivo(caminho)?;
    let nome = normalizado.rsplit('/').next().unwrap_or("");
    let extensao = nome
        .rsplit_once('.')
        .map(|(_, ext)| ext.to_lowercase())
        .unwrap_or_default();
    if !EXTENSOES_TEXTO.contains(&extensao.as_str()) {
        return Err(ErroNota::CaminhoInvalido(format!(
            "o app não edita arquivos .{extensao} como texto"
        )));
    }
    Ok(normalizado)
}

/// Normaliza e resolve o caminho dentro do cofre.
fn resolver_texto(cofre: &Path, caminho: &str) -> ResultadoNota<(String, PathBuf)> {
    let normalizado = normalizar_texto(caminho)?;
    let real = resolver_arquivo_no_cofre(cofre, &normalizado)?;
    Ok((normalizado, real))
}

/// Lê um arquivo de texto do cofre, como `ler_nota`.
pub fn ler_arquivo_texto(cofre: &Path, caminho: &str) -> ResultadoNota<NotaLida> {
    let (normalizado, real) = resolver_texto(cofre, caminho)?;
    ler_resolvido(normalizado, &real)
}

/// Versão atual do arquivo de texto no disco, como `versao_nota`.
pub fn versao_arquivo_texto(cofre: &Path, caminho: &str) -> ResultadoNota<Option<VersaoNota>> {
    let (normalizado, real) = resolver_texto(cofre, caminho)?;
    versao_resolvida(&normalizado, &real)
}

/// Salva o arquivo de texto se ainda estiver na versão `versao_base`, como `salvar_nota`.
pub fn salvar_arquivo_texto(
    cofre: &Path,
    caminho: &str,
    texto: &str,
    fim_de_linha: FimDeLinha,
    bom: bool,
    versao_base: &str,
) -> ResultadoNota<ResultadoSalvar> {
    let (normalizado, real) = resolver_texto(cofre, caminho)?;
    salvar_resolvido(normalizado, &real, texto, fim_de_linha, bom, versao_base)
}

/// Cria um arquivo de texto novo (e as pastas que faltarem) sem nunca sobrescrever um existente,
/// como `criar_nota`.
pub fn criar_arquivo_texto(
    cofre: &Path,
    caminho: &str,
    texto_inicial: &str,
) -> ResultadoNota<NotaLida> {
    let (normalizado, real) = resolver_texto(cofre, caminho)?;
    criar_resolvido(normalizado, &real, texto_inicial)
}
