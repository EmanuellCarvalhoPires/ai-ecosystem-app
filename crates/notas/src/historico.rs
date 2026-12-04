//! Histórico de versões dos arquivos salvos pelo app. Cada arquivo tem uma pasta própria dentro
//! da pasta de histórico (nomeada pelo hash do caminho), com `caminho.txt` e uma versão por
//! arquivo `<momento_ms>.txt`, com o conteúdo exato.

use std::fs;
use std::io::ErrorKind;
use std::path::{Path, PathBuf};

use ai_ecosystem_core::escrita::{gravar_se_inalterado, ler_versionado, ResultadoGravacao, Versao};
use ai_ecosystem_core::pastas::gravar_atomico;
use serde::Serialize;

use crate::caminho::{normalizar_relativo_arquivo, resolver_arquivo_no_cofre};
use crate::erros::{ErroNota, ResultadoNota};
use crate::nota::{mtime_do_arquivo, ResultadoSalvar};

/// Intervalo mínimo entre duas versões automáticas: 5 minutos.
pub const INTERVALO_MINIMO_MS: i64 = 5 * 60 * 1000;
/// Por quanto tempo uma versão é guardada: 7 dias.
pub const RETENCAO_MS: i64 = 7 * 24 * 60 * 60 * 1000;
/// Quantidade máxima de versões guardadas por arquivo.
pub const MAXIMO_VERSOES: usize = 50;

/// Arquivo com o caminho relativo do arquivo dono da pasta de histórico.
const ARQUIVO_CAMINHO: &str = "caminho.txt";
/// Extensão dos arquivos de versão.
const EXTENSAO_VERSAO: &str = ".txt";

/// Uma versão guardada de um arquivo.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct VersaoHistorico {
    /// Identificador da versão (o momento em milissegundos, em texto).
    pub id: String,
    /// Momento em que a versão foi guardada, em milissegundos desde 1970.
    pub momento_ms: i64,
    /// Tamanho da versão em bytes.
    pub tamanho: u64,
}

/// Erro de disco com o caminho.
fn erro_disco(caminho: &Path, erro: std::io::Error) -> ErroNota {
    ErroNota::Disco(format!("{}: {erro}", caminho.display()))
}

/// Diz se o id é válido: de 1 a 16 dígitos ASCII.
fn id_valido(id: &str) -> bool {
    (1..=16).contains(&id.len()) && id.bytes().all(|b| b.is_ascii_digit())
}

/// Confere o id e devolve o erro de id inválido.
fn conferir_id(id: &str) -> ResultadoNota<()> {
    if id_valido(id) {
        Ok(())
    } else {
        Err(ErroNota::CaminhoInvalido(
            "id de versão inválido".to_string(),
        ))
    }
}

/// Pasta de histórico de um arquivo (caminho já normalizado).
fn pasta_do_arquivo(pasta_historico: &Path, normalizado: &str) -> PathBuf {
    let hash = Versao::de_texto(normalizado).hash;
    let curto = hash.get(..32).unwrap_or(&hash);
    pasta_historico.join(curto)
}

/// Caminho do arquivo de uma versão.
fn arquivo_da_versao(pasta: &Path, id: &str) -> PathBuf {
    pasta.join(format!("{id}{EXTENSAO_VERSAO}"))
}

/// Lista as versões guardadas numa pasta de arquivo, da mais nova para a mais antiga.
fn versoes_da_pasta(pasta: &Path) -> ResultadoNota<Vec<VersaoHistorico>> {
    let entradas = match fs::read_dir(pasta) {
        Ok(entradas) => entradas,
        Err(erro) if erro.kind() == ErrorKind::NotFound => return Ok(Vec::new()),
        Err(erro) => return Err(erro_disco(pasta, erro)),
    };
    let mut versoes = Vec::new();
    for entrada in entradas {
        let entrada = entrada.map_err(|erro| erro_disco(pasta, erro))?;
        let nome = entrada.file_name().to_string_lossy().into_owned();
        let Some(id) = nome.strip_suffix(EXTENSAO_VERSAO) else {
            continue;
        };
        if !id_valido(id) {
            continue;
        }
        let Ok(momento_ms) = id.parse::<i64>() else {
            continue;
        };
        let metadados = entrada
            .metadata()
            .map_err(|erro| erro_disco(&entrada.path(), erro))?;
        if !metadados.is_file() {
            continue;
        }
        versoes.push(VersaoHistorico {
            id: id.to_string(),
            momento_ms,
            tamanho: metadados.len(),
        });
    }
    versoes.sort_by_key(|versao| std::cmp::Reverse(versao.momento_ms));
    Ok(versoes)
}

/// Lista as versões guardadas de um arquivo, da mais nova para a mais antiga.
pub fn listar_versoes(
    pasta_historico: &Path,
    caminho: &str,
) -> ResultadoNota<Vec<VersaoHistorico>> {
    let normalizado = normalizar_relativo_arquivo(caminho)?;
    versoes_da_pasta(&pasta_do_arquivo(pasta_historico, &normalizado))
}

/// Remove o arquivo de uma versão; um arquivo que já sumiu não é erro.
fn apagar_versao(pasta: &Path, id: &str) -> ResultadoNota<()> {
    let arquivo = arquivo_da_versao(pasta, id);
    match fs::remove_file(&arquivo) {
        Ok(()) => Ok(()),
        Err(erro) if erro.kind() == ErrorKind::NotFound => Ok(()),
        Err(erro) => Err(erro_disco(&arquivo, erro)),
    }
}

/// Guarda uma versão do arquivo. Não guarda se o conteúdo é igual ao da versão mais nova nem, sem
/// `forcar`, se a mais nova tem menos de `INTERVALO_MINIMO_MS`. Depois apaga as versões mais
/// velhas que `RETENCAO_MS` e as que passarem de `MAXIMO_VERSOES`. Devolve se guardou.
pub fn registrar_versao(
    pasta_historico: &Path,
    caminho: &str,
    texto: &str,
    agora_ms: i64,
    forcar: bool,
) -> ResultadoNota<bool> {
    let normalizado = normalizar_relativo_arquivo(caminho)?;
    let pasta = pasta_do_arquivo(pasta_historico, &normalizado);

    if let Some(mais_nova) = versoes_da_pasta(&pasta)?.first() {
        let arquivo = arquivo_da_versao(&pasta, &mais_nova.id);
        let conteudo = fs::read(&arquivo).map_err(|erro| erro_disco(&arquivo, erro))?;
        if conteudo == texto.as_bytes() {
            return Ok(false);
        }
        if !forcar && agora_ms.saturating_sub(mais_nova.momento_ms) < INTERVALO_MINIMO_MS {
            return Ok(false);
        }
    }

    let mut momento = agora_ms;
    while fs::symlink_metadata(arquivo_da_versao(&pasta, &momento.to_string())).is_ok() {
        momento = momento.saturating_add(1);
    }
    let id = momento.to_string();
    conferir_id(&id)?;
    gravar_atomico(&arquivo_da_versao(&pasta, &id), texto.as_bytes())?;
    gravar_atomico(&pasta.join(ARQUIVO_CAMINHO), normalizado.as_bytes())?;

    // Limpeza: primeiro pela idade, depois pela quantidade.
    let limite = agora_ms.saturating_sub(RETENCAO_MS);
    let mut restantes = Vec::new();
    for versao in versoes_da_pasta(&pasta)? {
        if versao.momento_ms < limite {
            apagar_versao(&pasta, &versao.id)?;
        } else {
            restantes.push(versao);
        }
    }
    for versao in restantes.iter().skip(MAXIMO_VERSOES) {
        apagar_versao(&pasta, &versao.id)?;
    }
    Ok(true)
}

/// Lê o conteúdo exato de uma versão guardada.
pub fn ler_versao(pasta_historico: &Path, caminho: &str, id: &str) -> ResultadoNota<String> {
    let normalizado = normalizar_relativo_arquivo(caminho)?;
    conferir_id(id)?;
    let arquivo = arquivo_da_versao(&pasta_do_arquivo(pasta_historico, &normalizado), id);
    match fs::read_to_string(&arquivo) {
        Ok(texto) => Ok(texto),
        Err(erro) if erro.kind() == ErrorKind::NotFound => Err(ErroNota::ArquivoNaoExiste(
            format!("{normalizado} (versão {id})"),
        )),
        Err(erro) => Err(erro_disco(&arquivo, erro)),
    }
}

/// Volta o arquivo para uma versão guardada. Antes guarda o conteúdo atual como versão nova e só
/// grava se o arquivo não mudou desde a leitura.
pub fn restaurar_versao(
    pasta_historico: &Path,
    cofre: &Path,
    caminho: &str,
    id: &str,
    agora_ms: i64,
) -> ResultadoNota<ResultadoSalvar> {
    let normalizado = normalizar_relativo_arquivo(caminho)?;
    let real = resolver_arquivo_no_cofre(cofre, &normalizado)?;
    let lido =
        ler_versionado(&real)?.ok_or_else(|| ErroNota::ArquivoNaoExiste(normalizado.clone()))?;
    let antigo = ler_versao(pasta_historico, &normalizado, id)?;
    registrar_versao(pasta_historico, &normalizado, &lido.texto, agora_ms, true)?;

    match gravar_se_inalterado(&real, Some(&lido.versao), &antigo)? {
        ResultadoGravacao::Gravado(versao) => Ok(ResultadoSalvar::Gravado {
            versao: versao.hash,
            mtime_ms: mtime_do_arquivo(&real)?,
        }),
        ResultadoGravacao::Conflito => {
            let versao_disco = ler_versionado(&real)
                .ok()
                .flatten()
                .map(|atual| atual.versao.hash);
            Ok(ResultadoSalvar::Conflito { versao_disco })
        }
    }
}

/// Leva o histórico de um arquivo renomeado ou movido para o caminho novo. Versões que colidem
/// com as que já existem no destino ficam de fora.
pub fn mover_historico(pasta_historico: &Path, de: &str, para: &str) -> ResultadoNota<()> {
    let de_n = normalizar_relativo_arquivo(de)?;
    let para_n = normalizar_relativo_arquivo(para)?;
    let pasta_de = pasta_do_arquivo(pasta_historico, &de_n);
    let pasta_para = pasta_do_arquivo(pasta_historico, &para_n);

    if !pasta_de.is_dir() {
        return Ok(());
    }
    if pasta_de != pasta_para {
        if !pasta_para.exists() {
            fs::rename(&pasta_de, &pasta_para).map_err(|erro| erro_disco(&pasta_de, erro))?;
        } else {
            for versao in versoes_da_pasta(&pasta_de)? {
                let origem = arquivo_da_versao(&pasta_de, &versao.id);
                let destino = arquivo_da_versao(&pasta_para, &versao.id);
                if fs::symlink_metadata(&destino).is_ok() {
                    continue;
                }
                fs::rename(&origem, &destino).map_err(|erro| erro_disco(&origem, erro))?;
            }
            fs::remove_dir_all(&pasta_de).map_err(|erro| erro_disco(&pasta_de, erro))?;
        }
    }
    gravar_atomico(&pasta_para.join(ARQUIVO_CAMINHO), para_n.as_bytes())?;
    Ok(())
}
