//! Adoção de notas de log existentes por propriedade `sessao:` no frontmatter.
//!
//! Varre apenas as pastas de logs dentro do diretório de saída e mantém um índice
//! em memória reconstruído sob demanda (em falha de acerto), com limite máximo
//! de uma reconstrução a cada 5 segundos por diretório de saída.

use std::collections::{HashMap, HashSet};
use std::fs::{self, File};
use std::io::{BufRead, BufReader};
use std::path::{Path, PathBuf};
use std::sync::{LazyLock, Mutex, PoisonError};
use std::time::{Duration, Instant};

use crate::projetos::normalizar_caminho_chave;

const INTERVALO_RECONSTRUCAO: Duration = Duration::from_secs(5);

#[derive(Default)]
struct IndiceAdocao {
    atualizado_em: Option<Instant>,
    mapa: HashMap<String, PathBuf>,
}

static INDICES: LazyLock<Mutex<HashMap<String, IndiceAdocao>>> =
    LazyLock::new(|| Mutex::new(HashMap::new()));

/// Procura uma nota em `pastas` dentro de `saida` cuja propriedade `sessao:`
/// case com algum dos identificadores em `ids` (em ordem de prioridade).
pub fn procurar_por_sessao(saida: &Path, pastas: &[PathBuf], ids: &[String]) -> Option<PathBuf> {
    procurar_em(saida, pastas, ids, Instant::now())
}

/// Registra uma nota recém-criada no índice em memória de `saida` para evitar reconstruções desnecessárias.
pub(crate) fn registrar(saida: &Path, id_sessao: &str, caminho: &Path) {
    let id = id_sessao.trim();
    if id.is_empty() {
        return;
    }
    let chave = normalizar_caminho_chave(&saida.to_string_lossy());
    let mut indices = INDICES.lock().unwrap_or_else(PoisonError::into_inner);
    let indice = indices.entry(chave).or_default();
    indice.mapa.insert(id.to_string(), caminho.to_path_buf());
}

fn procurar_em(
    saida: &Path,
    pastas: &[PathBuf],
    ids: &[String],
    agora: Instant,
) -> Option<PathBuf> {
    let ids_limpos: Vec<&str> = ids
        .iter()
        .map(|s| s.trim())
        .filter(|s| !s.is_empty())
        .collect();
    if ids_limpos.is_empty() {
        return None;
    }

    let chave = normalizar_caminho_chave(&saida.to_string_lossy());

    // 1. Tenta acertar no índice já existente, validando que o arquivo ainda existe.
    let pode_reconstruir = {
        let mut indices = INDICES.lock().unwrap_or_else(PoisonError::into_inner);
        let indice = indices.entry(chave.clone()).or_default();

        for id in &ids_limpos {
            if let Some(caminho) = indice.mapa.get(*id) {
                if caminho.is_file() {
                    return Some(caminho.clone());
                }
            }
        }
        // Remove entradas cujo arquivo sumiu antes de decidir pela reconstrução.
        for id in &ids_limpos {
            if let Some(caminho) = indice.mapa.get(*id) {
                if !caminho.is_file() {
                    indice.mapa.remove(*id);
                }
            }
        }

        indice
            .atualizado_em
            .is_none_or(|t| agora.saturating_duration_since(t) >= INTERVALO_RECONSTRUCAO)
    };

    if !pode_reconstruir {
        return None;
    }

    // 2. Reconstrói fora do lock varrendo apenas as pastas informadas dentro de `saida`.
    let novo_mapa = varrer_pastas_saida(saida, pastas);

    let mut indices = INDICES.lock().unwrap_or_else(PoisonError::into_inner);
    let indice = indices.entry(chave).or_default();
    indice.atualizado_em = Some(agora);
    indice.mapa = novo_mapa;

    for id in &ids_limpos {
        if let Some(caminho) = indice.mapa.get(*id) {
            if caminho.is_file() {
                return Some(caminho.clone());
            }
        }
    }

    None
}

fn varrer_pastas_saida(saida: &Path, pastas: &[PathBuf]) -> HashMap<String, PathBuf> {
    let mut mapa = HashMap::new();
    let mut visitadas = HashSet::new();
    let chave_saida = normalizar_caminho_chave(&saida.to_string_lossy());

    for pasta in pastas {
        let alvo = if pasta.is_absolute() {
            pasta.clone()
        } else if pasta.as_os_str().is_empty() {
            saida.to_path_buf()
        } else {
            saida.join(pasta)
        };

        let chave_alvo = normalizar_caminho_chave(&alvo.to_string_lossy());
        if !esta_dentro_ou_igual(&chave_saida, &chave_alvo) {
            continue;
        }
        if !visitadas.insert(chave_alvo) || !alvo.is_dir() {
            continue;
        }

        varrer_dir_recursivo(&alvo, &mut mapa);
    }

    mapa
}

fn esta_dentro_ou_igual(pai: &str, filho: &str) -> bool {
    if pai.is_empty() {
        return false;
    }
    filho == pai
        || filho
            .strip_prefix(pai)
            .is_some_and(|resto| resto.starts_with('/'))
}

fn varrer_dir_recursivo(dir: &Path, mapa: &mut HashMap<String, PathBuf>) {
    let Ok(entradas) = fs::read_dir(dir) else {
        return;
    };
    let mut caminhos: Vec<PathBuf> = entradas.filter_map(|e| e.ok().map(|v| v.path())).collect();
    caminhos.sort();

    for caminho in caminhos {
        let Some(nome) = caminho.file_name().and_then(|n| n.to_str()) else {
            continue;
        };
        if nome.starts_with('.') {
            continue;
        }
        if caminho.is_dir() {
            varrer_dir_recursivo(&caminho, mapa);
        } else if caminho
            .extension()
            .and_then(|e| e.to_str())
            .is_some_and(|ext| ext.eq_ignore_ascii_case("md"))
        {
            if let Some(sessao) = extrair_sessao_frontmatter(&caminho) {
                mapa.entry(sessao).or_insert(caminho);
            }
        }
    }
}

fn extrair_sessao_frontmatter(caminho: &Path) -> Option<String> {
    let arquivo = File::open(caminho).ok()?;
    let mut leitor = BufReader::new(arquivo);
    let mut primeira = String::new();
    if leitor.read_line(&mut primeira).ok()? == 0 {
        return None;
    }
    let primeira_limpa = primeira
        .strip_prefix('\u{feff}')
        .unwrap_or(&primeira)
        .trim_end_matches(&['\r', '\n'][..])
        .trim();
    if primeira_limpa != "---" {
        return None;
    }

    let mut linha = String::new();
    loop {
        linha.clear();
        let lidos = leitor.read_line(&mut linha).ok()?;
        if lidos == 0 {
            return None;
        }
        let sem_quebra = linha.trim_end_matches(&['\r', '\n'][..]);
        if sem_quebra.trim() == "---" {
            return None;
        }
        let aparada = sem_quebra.trim_start();
        if let Some(resto) = aparada.strip_prefix("sessao:") {
            let valor = resto.trim();
            let sem_aspas = remover_aspas_externas(valor).trim();
            if !sem_aspas.is_empty() {
                return Some(sem_aspas.to_string());
            }
        }
    }
}

fn remover_aspas_externas(s: &str) -> &str {
    if s.len() >= 2
        && ((s.starts_with('"') && s.ends_with('"')) || (s.starts_with('\'') && s.ends_with('\'')))
    {
        &s[1..s.len() - 1]
    } else {
        s
    }
}

#[cfg(test)]
mod testes {
    use super::*;
    use tempfile::TempDir;

    #[test]
    fn encontra_por_sessao_apenas_nas_pastas_e_respeita_5s() {
        let dir = TempDir::new().expect("tempdir");
        let saida = dir.path();
        let logs = saida.join("Knowledge/Logs");
        let fora = saida.join("OutraPasta");
        fs::create_dir_all(&logs).expect("criar logs");
        fs::create_dir_all(&fora).expect("criar fora");

        let nota_valida = logs.join("nota1.md");
        fs::write(&nota_valida, "---\nsessao: \"local_abc\"\n---\n# Titulo\n").expect("escrever");
        fs::write(fora.join("ignorada.md"), "---\nsessao: fora_1\n---\n").expect("escrever fora");

        let pastas = vec![PathBuf::from("Knowledge/Logs")];
        let t0 = Instant::now();

        let achada = procurar_em(saida, &pastas, &["local_abc".into()], t0);
        assert_eq!(achada.as_deref(), Some(nota_valida.as_path()));

        // Nota fora das pastas indicadas não é indexada.
        let nao_achada = procurar_em(saida, &pastas, &["fora_1".into()], t0);
        assert!(nao_achada.is_none());

        // Adiciona nova nota antes de completar 5 s: falha de acerto não reconstrói ainda.
        let nota2 = logs.join("nota2.md");
        fs::write(&nota2, "---\nsessao: local_xyz\n---\n# T2\n").expect("escrever nota2");
        let t2 = t0 + Duration::from_secs(2);
        assert!(procurar_em(saida, &pastas, &["local_xyz".into()], t2).is_none());

        // Após 5 s: reconstrói e encontra nota2.
        let t6 = t0 + Duration::from_secs(6);
        let achada2 = procurar_em(saida, &pastas, &["local_xyz".into()], t6);
        assert_eq!(achada2.as_deref(), Some(nota2.as_path()));
    }
}
