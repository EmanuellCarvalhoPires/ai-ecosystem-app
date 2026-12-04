//! Bugs reportados pela pessoa: cada um numa pasta `relatorio\bugs\<id>` com `bug.json` e os
//! prints e anexos em `arquivos\`. Nada sai do computador até a exportação do relatório.

use std::path::{Path, PathBuf};

use ai_ecosystem_core::pastas::gravar_atomico;
use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};

use crate::config::{formatar, pasta_relatorio};
use crate::PASTA_BUGS;

/// Tamanho máximo de cada print ou anexo.
pub const LIMITE_ARQUIVO_BYTES: usize = 50 * 1024 * 1024;
/// Tamanho máximo somado dos arquivos de um bug.
pub const LIMITE_TOTAL_BYTES: usize = 100 * 1024 * 1024;
/// Tamanho máximo do título.
pub const LIMITE_TITULO: usize = 200;
/// Tamanho máximo do texto.
pub const LIMITE_TEXTO: usize = 20_000;
/// Subpasta dos arquivos de um bug.
pub const PASTA_ARQUIVOS: &str = "arquivos";
const ARQUIVO_BUG: &str = "bug.json";

/// Um print colado no texto ou um anexo do bug.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct ArquivoBug {
    pub nome: String,
    /// `print` (colado no texto) ou `anexo`.
    pub tipo: String,
    pub tamanho: u64,
}

/// Bug reportado.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct Bug {
    pub id: String,
    pub titulo: String,
    /// Texto em Markdown; os prints aparecem como `![nome](arquivos/nome)`.
    pub texto: String,
    pub criado_em: String,
    pub versao_app: String,
    pub arquivos: Vec<ArquivoBug>,
}

/// Arquivo recebido da interface para gravar com o bug.
#[derive(Debug, Clone)]
pub struct NovoArquivo {
    pub nome: String,
    pub tipo: String,
    pub bytes: Vec<u8>,
}

/// Pasta dos bugs.
pub fn pasta_bugs(pasta_dados: &Path) -> PathBuf {
    pasta_relatorio(pasta_dados).join(PASTA_BUGS)
}

/// Valida o nome de um arquivo: sem separadores, sem caracteres proibidos no Windows, sem ponto
/// no começo e com até 120 caracteres.
pub fn nome_de_arquivo_valido(nome: &str) -> bool {
    let n = nome.trim();
    !n.is_empty()
        && n == nome
        && n.chars().count() <= 120
        && !n.starts_with('.')
        && !n.ends_with('.')
        && !n.chars().any(|c| {
            c.is_control() || matches!(c, '\\' | '/' | ':' | '*' | '?' | '"' | '<' | '>' | '|')
        })
}

/// Id válido: só letras, números e hífen.
pub fn id_valido(id: &str) -> bool {
    !id.is_empty() && id.len() <= 64 && id.chars().all(|c| c.is_ascii_alphanumeric() || c == '-')
}

fn novo_id(agora: &DateTime<Utc>) -> String {
    let nanos = agora.timestamp_subsec_nanos() ^ std::process::id();
    format!("{}-{:05x}", agora.format("%Y%m%d-%H%M%S"), nanos & 0xF_FFFF)
}

/// Grava um bug novo. A pasta é montada com outro nome e só ganha o nome final no fim: um erro
/// no meio não deixa bug pela metade na lista.
pub fn salvar_bug(
    pasta_dados: &Path,
    titulo: &str,
    texto: &str,
    arquivos: Vec<NovoArquivo>,
    versao_app: &str,
    agora: &DateTime<Utc>,
) -> Result<Bug, String> {
    let titulo = titulo.trim();
    if titulo.is_empty() {
        return Err("Escreva um título para o bug.".to_string());
    }
    if titulo.chars().count() > LIMITE_TITULO {
        return Err(format!("O título passa de {LIMITE_TITULO} caracteres."));
    }
    if texto.chars().count() > LIMITE_TEXTO {
        return Err(format!("O texto passa de {LIMITE_TEXTO} caracteres."));
    }
    let mut total = 0usize;
    let mut nomes: Vec<String> = Vec::new();
    for arquivo in &arquivos {
        if !nome_de_arquivo_valido(&arquivo.nome) {
            return Err(format!("Nome de arquivo inválido: {}", arquivo.nome));
        }
        if nomes.iter().any(|n| n.eq_ignore_ascii_case(&arquivo.nome)) {
            return Err(format!("Há dois arquivos com o nome {}.", arquivo.nome));
        }
        if arquivo.tipo != "print" && arquivo.tipo != "anexo" {
            return Err("Tipo de arquivo desconhecido.".to_string());
        }
        if arquivo.bytes.len() > LIMITE_ARQUIVO_BYTES {
            return Err(format!("{} tem mais de 50 MB.", arquivo.nome));
        }
        total += arquivo.bytes.len();
        nomes.push(arquivo.nome.clone());
    }
    if total > LIMITE_TOTAL_BYTES {
        return Err("Os arquivos somam mais de 100 MB.".to_string());
    }

    let base = pasta_bugs(pasta_dados);
    let id = novo_id(agora);
    let parcial = base.join(format!("{id}.parcial"));
    let final_ = base.join(&id);
    std::fs::create_dir_all(parcial.join(PASTA_ARQUIVOS)).map_err(|e| e.to_string())?;
    let resultado = (|| {
        let mut registrados = Vec::new();
        for arquivo in &arquivos {
            std::fs::write(
                parcial.join(PASTA_ARQUIVOS).join(&arquivo.nome),
                &arquivo.bytes,
            )
            .map_err(|e| format!("Não foi possível gravar {}: {e}", arquivo.nome))?;
            registrados.push(ArquivoBug {
                nome: arquivo.nome.clone(),
                tipo: arquivo.tipo.clone(),
                tamanho: arquivo.bytes.len() as u64,
            });
        }
        let bug = Bug {
            id: id.clone(),
            titulo: titulo.to_string(),
            texto: texto.trim().to_string(),
            criado_em: formatar(agora),
            versao_app: versao_app.to_string(),
            arquivos: registrados,
        };
        let json = serde_json::to_vec_pretty(&bug).map_err(|e| e.to_string())?;
        gravar_atomico(&parcial.join(ARQUIVO_BUG), &json).map_err(|e| e.to_string())?;
        std::fs::rename(&parcial, &final_).map_err(|e| e.to_string())?;
        Ok(bug)
    })();
    if resultado.is_err() {
        let _ = std::fs::remove_dir_all(&parcial);
    }
    resultado
}

/// Bugs gravados, do mais novo ao mais antigo.
pub fn listar_bugs(pasta_dados: &Path) -> Vec<Bug> {
    let Ok(entradas) = std::fs::read_dir(pasta_bugs(pasta_dados)) else {
        return Vec::new();
    };
    let mut bugs: Vec<Bug> = entradas
        .flatten()
        .filter(|e| e.path().is_dir())
        .filter(|e| e.file_name().to_str().is_some_and(id_valido))
        .filter_map(|e| std::fs::read(e.path().join(ARQUIVO_BUG)).ok())
        .filter_map(|bytes| serde_json::from_slice::<Bug>(&bytes).ok())
        .collect();
    bugs.sort_by(|a, b| b.criado_em.cmp(&a.criado_em).then(b.id.cmp(&a.id)));
    bugs
}

/// Caminho de um arquivo de um bug, validando o id e o nome.
pub fn caminho_arquivo(pasta_dados: &Path, id: &str, nome: &str) -> Result<PathBuf, String> {
    if !id_valido(id) || !nome_de_arquivo_valido(nome) {
        return Err("Arquivo de bug inválido.".to_string());
    }
    let caminho = pasta_bugs(pasta_dados)
        .join(id)
        .join(PASTA_ARQUIVOS)
        .join(nome);
    if caminho.is_file() {
        Ok(caminho)
    } else {
        Err("Arquivo do bug não encontrado.".to_string())
    }
}

/// Lê o pacote binário da interface: 4 bytes (u32, little-endian) com o tamanho do JSON de
/// metadados, o JSON (`titulo`, `texto`, `arquivos: [{nome, tipo, tamanho}]`) e os bytes de cada
/// arquivo em sequência, na ordem da lista.
pub fn ler_pacote(corpo: &[u8]) -> Result<(String, String, Vec<NovoArquivo>), String> {
    #[derive(Deserialize)]
    struct Meta {
        titulo: String,
        #[serde(default)]
        texto: String,
        #[serde(default)]
        arquivos: Vec<MetaArquivo>,
    }
    #[derive(Deserialize)]
    struct MetaArquivo {
        nome: String,
        tipo: String,
        tamanho: usize,
    }
    let invalido = || "Pacote do bug inválido.".to_string();
    let cabeca: [u8; 4] = corpo
        .get(..4)
        .ok_or_else(invalido)?
        .try_into()
        .map_err(|_| invalido())?;
    let tamanho_meta = u32::from_le_bytes(cabeca) as usize;
    let fim_meta = 4usize.checked_add(tamanho_meta).ok_or_else(invalido)?;
    let meta: Meta = serde_json::from_slice(corpo.get(4..fim_meta).ok_or_else(invalido)?)
        .map_err(|_| invalido())?;
    let mut posicao = fim_meta;
    let mut arquivos = Vec::new();
    for a in meta.arquivos {
        let fim = posicao.checked_add(a.tamanho).ok_or_else(invalido)?;
        let bytes = corpo.get(posicao..fim).ok_or_else(invalido)?.to_vec();
        arquivos.push(NovoArquivo {
            nome: a.nome,
            tipo: a.tipo,
            bytes,
        });
        posicao = fim;
    }
    if posicao != corpo.len() {
        return Err(invalido());
    }
    Ok((meta.titulo, meta.texto, arquivos))
}

#[cfg(test)]
mod testes {
    use super::*;

    fn pacote(meta: serde_json::Value, arquivos: &[&[u8]]) -> Vec<u8> {
        let json = serde_json::to_vec(&meta).unwrap();
        let mut corpo = (json.len() as u32).to_le_bytes().to_vec();
        corpo.extend_from_slice(&json);
        for a in arquivos {
            corpo.extend_from_slice(a);
        }
        corpo
    }

    #[test]
    fn grava_lista_e_le_arquivo() {
        let pasta = tempfile::tempdir().unwrap();
        let corpo = pacote(
            serde_json::json!({"titulo":" Botão some ","texto":"Veja ![print-1.png](arquivos/print-1.png)",
                "arquivos":[{"nome":"print-1.png","tipo":"print","tamanho":3},{"nome":"log.txt","tipo":"anexo","tamanho":2}]}),
            &[b"png", b"ok"],
        );
        let (titulo, texto, arquivos) = ler_pacote(&corpo).unwrap();
        let bug = salvar_bug(
            pasta.path(),
            &titulo,
            &texto,
            arquivos,
            "0.1.0",
            &Utc::now(),
        )
        .unwrap();
        assert_eq!(bug.titulo, "Botão some");
        assert_eq!(bug.arquivos.len(), 2);
        let lista = listar_bugs(pasta.path());
        assert_eq!(lista, vec![bug.clone()]);
        let caminho = caminho_arquivo(pasta.path(), &bug.id, "log.txt").unwrap();
        assert_eq!(std::fs::read(caminho).unwrap(), b"ok");
        assert!(caminho_arquivo(pasta.path(), &bug.id, "../bug.json").is_err());
        // Nada de pasta temporária sobrando.
        let nomes: Vec<String> = std::fs::read_dir(pasta_bugs(pasta.path()))
            .unwrap()
            .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
            .collect();
        assert_eq!(nomes, vec![bug.id]);
    }

    #[test]
    fn recusa_titulo_vazio_nome_invalido_e_pacote_quebrado() {
        let pasta = tempfile::tempdir().unwrap();
        assert!(salvar_bug(pasta.path(), "  ", "", vec![], "0", &Utc::now()).is_err());
        let ruim = NovoArquivo {
            nome: "..\\fora.txt".to_string(),
            tipo: "anexo".to_string(),
            bytes: vec![1],
        };
        assert!(salvar_bug(pasta.path(), "t", "", vec![ruim], "0", &Utc::now()).is_err());
        assert!(listar_bugs(pasta.path()).is_empty());
        assert!(ler_pacote(&[1, 0]).is_err());
        let mut sobrando = pacote(serde_json::json!({"titulo":"t","arquivos":[]}), &[]);
        sobrando.push(9);
        assert!(ler_pacote(&sobrando).is_err());
    }
}
