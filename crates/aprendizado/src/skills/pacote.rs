//! Snapshot do pacote inteiro de uma Skill aprendida (AIE-251) para o Registro de mutações:
//! arquivar, restaurar, adotar e consolidar mexem na pasta toda, então a entrada guarda o pacote
//! (todos os arquivos, inclusive a marca e o `.usage.json`) num único blob JSON determinístico.
//!
//! O desfazer usa o [`AlvoPacote`]: gravar um pacote deixa a pasta ativa igual a ele (e tira do
//! arquivo morto a cópia idêntica que sobrou do arquivamento); "remover" o pacote nunca apaga:
//! move a pasta para `.archive/`.

use std::collections::BTreeMap;
use std::fs;
use std::path::{Component, Path, PathBuf};

use ai_ecosystem_core::pastas::gravar_atomico;
use serde::{Deserialize, Serialize};

use crate::erros::{ErroAprendizado, Resultado};
use crate::registro::{AlvoDesfazer, Reversao, Reversor};
use crate::skills::espelho::hash_da_skill;
use crate::skills::telemetria::{self, ARQUIVO_USO, ESTADO_ARQUIVADA};
use crate::skills::ARQUIVO_SKILL;

/// `tipo_alvo` das entradas com o pacote inteiro.
pub const TIPO_ALVO_PACOTE: &str = "skill_pacote";
/// `tipo_alvo` das entradas que mudam só a telemetria (estado, fixar, travar, adotar).
pub const TIPO_ALVO_TELEMETRIA: &str = "skill_telemetria";
/// Maior pacote aceito num snapshot (adoção de skill manual grande).
pub const LIMITE_PACOTE: usize = 24 * 1024 * 1024;
/// Máximo de arquivos num pacote.
pub const LIMITE_ARQUIVOS: usize = 2_000;

/// Conteúdo do blob: caminho relativo (com `/`) -> bytes em hexadecimal.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Pacote {
    pub arquivos: BTreeMap<String, String>,
}

fn coletar(base: &Path, pasta: &Path, saida: &mut Vec<(String, PathBuf)>) {
    let Ok(entradas) = fs::read_dir(pasta) else {
        return;
    };
    for entrada in entradas.flatten() {
        let caminho = entrada.path();
        if caminho.is_dir() {
            coletar(base, &caminho, saida);
        } else if caminho.is_file() {
            if let Ok(relativo) = caminho.strip_prefix(base) {
                saida.push((relativo.to_string_lossy().replace('\\', "/"), caminho));
            }
        }
    }
}

/// Todos os arquivos da pasta (inclusive os ocultos: marca e telemetria), em ordem.
pub fn arquivos_completos(pasta: &Path) -> Vec<(String, PathBuf)> {
    let mut lista = Vec::new();
    coletar(pasta, pasta, &mut lista);
    lista.sort();
    lista
}

/// Snapshot da pasta (`None` quando não há `SKILL.md`).
pub fn capturar(pasta: &Path) -> Result<Option<Vec<u8>>, String> {
    if !pasta.join(ARQUIVO_SKILL).is_file() {
        return Ok(None);
    }
    let lista = arquivos_completos(pasta);
    if lista.len() > LIMITE_ARQUIVOS {
        return Err(format!(
            "o pacote tem {} arquivos (máximo {LIMITE_ARQUIVOS})",
            lista.len()
        ));
    }
    let mut pacote = Pacote::default();
    let mut total = 0usize;
    for (relativo, caminho) in lista {
        let bytes = fs::read(&caminho).map_err(|e| format!("falha ao ler {relativo}: {e}"))?;
        total += bytes.len();
        if total > LIMITE_PACOTE {
            return Err(format!(
                "o pacote passa de {} MB",
                LIMITE_PACOTE / (1024 * 1024)
            ));
        }
        pacote.arquivos.insert(relativo, hex::encode(bytes));
    }
    serde_json::to_vec(&pacote)
        .map(Some)
        .map_err(|e| e.to_string())
}

/// Lê um snapshot.
pub fn ler(bytes: &[u8]) -> Result<Pacote, String> {
    serde_json::from_slice(bytes).map_err(|e| format!("snapshot de pacote inválido: {e}"))
}

/// O snapshot sem a telemetria (que muda a cada uso e não conta como mudança do pacote).
fn sem_telemetria(bytes: Option<&[u8]>) -> Result<Option<Pacote>, String> {
    bytes
        .map(|b| {
            let mut p = ler(b)?;
            p.arquivos.remove(ARQUIVO_USO);
            Ok(p)
        })
        .transpose()
}

fn relativo_seguro(relativo: &str) -> bool {
    !relativo.is_empty()
        && !relativo.contains(':')
        && Path::new(relativo)
            .components()
            .all(|c| matches!(c, Component::Normal(_)))
}

/// Deixa `pasta` igual ao snapshot: grava cada arquivo de forma atômica e tira os que sobram.
pub fn gravar(pasta: &Path, bytes: &[u8]) -> Result<(), String> {
    let pacote = ler(bytes)?;
    let mut decodificados = Vec::with_capacity(pacote.arquivos.len());
    for (relativo, hexa) in &pacote.arquivos {
        if !relativo_seguro(relativo) {
            return Err(format!("caminho inválido no snapshot: {relativo}"));
        }
        let conteudo = hex::decode(hexa).map_err(|e| format!("{relativo}: {e}"))?;
        decodificados.push((relativo.clone(), conteudo));
    }
    fs::create_dir_all(pasta).map_err(|e| e.to_string())?;
    for (relativo, conteudo) in &decodificados {
        gravar_atomico(&pasta.join(relativo), conteudo).map_err(|e| e.to_string())?;
    }
    for (relativo, caminho) in arquivos_completos(pasta) {
        if !pacote.arquivos.contains_key(&relativo) {
            fs::remove_file(&caminho).map_err(|e| format!("falha ao tirar {relativo}: {e}"))?;
        }
    }
    remover_pastas_vazias(pasta);
    Ok(())
}

/// Tira as subpastas vazias (a própria `pasta` fica).
pub fn remover_pastas_vazias(pasta: &Path) {
    let Ok(entradas) = fs::read_dir(pasta) else {
        return;
    };
    for entrada in entradas.flatten() {
        let caminho = entrada.path();
        if caminho.is_dir() {
            remover_pastas_vazias(&caminho);
            if fs::read_dir(&caminho).is_ok_and(|mut d| d.next().is_none()) {
                let _ = fs::remove_dir(&caminho);
            }
        }
    }
}

/// Nome livre no arquivo morto para a skill (`<nome>` ou `<nome>-<AAAAMMDDhhmmss>`).
pub fn destino_no_arquivo(base_arquivo: &Path, nome: &str) -> PathBuf {
    let destino = base_arquivo.join(nome);
    if !destino.exists() {
        return destino;
    }
    let carimbo = chrono::Utc::now().format("%Y%m%d%H%M%S");
    let mut candidato = base_arquivo.join(format!("{nome}-{carimbo}"));
    let mut n = 2;
    while candidato.exists() {
        candidato = base_arquivo.join(format!("{nome}-{carimbo}-{n}"));
        n += 1;
    }
    candidato
}

/// Move a pasta ativa para o arquivo morto e marca a telemetria como arquivada. Nunca apaga.
pub fn mover_para_arquivo(
    ativa: &Path,
    base_arquivo: &Path,
    nome: &str,
    absorvida_em: Option<&str>,
) -> Result<PathBuf, String> {
    fs::create_dir_all(base_arquivo).map_err(|e| e.to_string())?;
    let destino = destino_no_arquivo(base_arquivo, nome);
    fs::rename(ativa, &destino).map_err(|e| format!("falha ao arquivar: {e}"))?;
    let mut tel = telemetria::ler(&destino);
    tel.state = ESTADO_ARQUIVADA.to_string();
    tel.archived_at = Some(telemetria::agora());
    tel.stale_since = None;
    if let Some(guarda_chuva) = absorvida_em {
        tel.absorbed_into = Some(guarda_chuva.to_string());
    }
    let _ = telemetria::gravar(&destino, &tel);
    Ok(destino)
}

/// Pastas do arquivo morto que guardam a mesma skill (`<nome>` ou `<nome>-...`).
pub fn copias_arquivadas(base_arquivo: &Path, nome: &str) -> Vec<PathBuf> {
    let Ok(entradas) = fs::read_dir(base_arquivo) else {
        return Vec::new();
    };
    let prefixo = format!("{nome}-");
    let mut lista: Vec<PathBuf> = entradas
        .flatten()
        .filter(|e| {
            let n = e.file_name().to_string_lossy().into_owned();
            n == nome || n.starts_with(&prefixo)
        })
        .map(|e| e.path())
        .filter(|p| p.join(ARQUIVO_SKILL).is_file())
        .collect();
    lista.sort();
    lista
}

/// Alvo do desfazer para o pacote de uma skill.
pub struct AlvoPacote {
    /// Pasta ativa (`<canônica>/<nome>`).
    pub ativa: PathBuf,
    /// Arquivo morto do escopo (`<canônica>/.archive`).
    pub arquivo: PathBuf,
    pub nome: String,
}

impl AlvoDesfazer for AlvoPacote {
    fn ler(&self) -> Resultado<Option<Vec<u8>>> {
        capturar(&self.ativa).map_err(ErroAprendizado::Invalido)
    }

    fn gravar(&self, conteudo: Option<&[u8]>) -> Resultado<()> {
        match conteudo {
            Some(bytes) => {
                gravar(&self.ativa, bytes).map_err(ErroAprendizado::Invalido)?;
                // A cópia idêntica que ficou no arquivo morto sai (o conteúdo voltou à ativa e
                // continua no blob do Registro).
                let hash = hash_da_skill(&self.ativa);
                for copia in copias_arquivadas(&self.arquivo, &self.nome) {
                    if hash_da_skill(&copia) == hash {
                        let _ = fs::remove_dir_all(&copia);
                    }
                }
                Ok(())
            }
            None => {
                if self.ativa.exists() {
                    mover_para_arquivo(&self.ativa, &self.arquivo, &self.nome, None)
                        .map_err(ErroAprendizado::Invalido)?;
                }
                Ok(())
            }
        }
    }
}

/// Reversor do pacote: volta ao snapshot anterior se o pacote (sem a telemetria) não mudou
/// depois da mutação.
pub struct ReversorPacote;

impl Reversor for ReversorPacote {
    fn reverter(
        &self,
        antes: Option<&[u8]>,
        depois: Option<&[u8]>,
        atual: Option<&[u8]>,
    ) -> Result<Reversao, String> {
        if sem_telemetria(atual)? != sem_telemetria(depois)? {
            return Err(
                "o pacote da skill mudou depois desta mutação; desfaça antes as mutações mais novas"
                    .to_string(),
            );
        }
        Ok(Reversao {
            conteudo: antes.map(<[u8]>::to_vec),
            conflitos: Vec::new(),
        })
    }
}

/// Reversor da telemetria: devolve só os campos que a mutação mudou, se eles não mudaram depois
/// (os contadores de uso continuam como estão).
pub struct ReversorTelemetria;

impl Reversor for ReversorTelemetria {
    fn reverter(
        &self,
        antes: Option<&[u8]>,
        depois: Option<&[u8]>,
        atual: Option<&[u8]>,
    ) -> Result<Reversao, String> {
        let objeto = |b: Option<&[u8]>| -> serde_json::Map<String, serde_json::Value> {
            b.and_then(|b| serde_json::from_slice::<serde_json::Value>(b).ok())
                .and_then(|v| v.as_object().cloned())
                .unwrap_or_default()
        };
        let antes = objeto(antes);
        let depois = objeto(depois);
        let Some(atual_bytes) = atual else {
            return Err("a telemetria da skill não existe mais".to_string());
        };
        let mut novo = objeto(Some(atual_bytes));
        let mut conflitos = Vec::new();
        let chaves: std::collections::BTreeSet<&String> =
            antes.keys().chain(depois.keys()).collect();
        for chave in chaves {
            let (a, d) = (antes.get(chave), depois.get(chave));
            if a == d {
                continue;
            }
            if novo.get(chave) != d {
                conflitos.push(format!("`{chave}` mudou depois desta mutação"));
                continue;
            }
            match a {
                Some(v) => {
                    novo.insert(chave.clone(), v.clone());
                }
                None => {
                    novo.remove(chave);
                }
            }
        }
        let bytes = serde_json::to_vec_pretty(&serde_json::Value::Object(novo))
            .map_err(|e| e.to_string())?;
        Ok(Reversao {
            conteudo: Some(bytes),
            conflitos,
        })
    }
}

#[cfg(test)]
mod testes {
    use super::*;

    #[test]
    fn captura_e_grava_o_pacote_inteiro() {
        let dir = tempfile::tempdir().unwrap();
        let a = dir.path().join("a");
        fs::create_dir_all(a.join("references")).unwrap();
        fs::write(a.join("SKILL.md"), "---\nname: a\n---\n").unwrap();
        fs::write(a.join("references").join("x.md"), "x").unwrap();
        fs::write(a.join(ARQUIVO_USO), "{}").unwrap();
        let snap = capturar(&a).unwrap().unwrap();
        let b = dir.path().join("b");
        fs::create_dir_all(b.join("sobra")).unwrap();
        fs::write(b.join("sobra").join("y.md"), "y").unwrap();
        gravar(&b, &snap).unwrap();
        assert_eq!(capturar(&b).unwrap().unwrap(), snap);
        assert!(!b.join("sobra").exists());
        assert!(capturar(&dir.path().join("nada")).unwrap().is_none());
    }

    #[test]
    fn reversor_de_telemetria_so_mexe_nos_campos_da_mutacao() {
        let antes = br#"{"state": "ativa", "use_count": 1}"#;
        let depois = br#"{"state": "obsoleta", "use_count": 1}"#;
        let atual = br#"{"state": "obsoleta", "use_count": 5}"#;
        let r = ReversorTelemetria
            .reverter(Some(antes), Some(depois), Some(atual))
            .unwrap();
        let v: serde_json::Value = serde_json::from_slice(&r.conteudo.unwrap()).unwrap();
        assert_eq!(v["state"], "ativa");
        assert_eq!(v["use_count"], 5);
        assert!(r.conflitos.is_empty());
    }
}
