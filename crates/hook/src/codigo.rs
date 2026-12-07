//! AIE-222: dica da `code_search` no hook de busca. Quando o alvo de um `Grep`, `Glob` ou busca no
//! shell (Claude Code) ou de um `grep_search`/`find_by_name` (Antigravity) está num repositório com
//! grafo de código (`graphify-out/graph.json`), o hook sugere a `code_search`, uma vez por sessão e
//! por repositório. Para isso guarda um arquivo de estado em disco (`hook-dicas-codigo.json` na
//! pasta de dados do app), porque cada chamada do hook é um processo novo. Só avisa: qualquer erro
//! de leitura ou gravação termina sem dica ou com a dica repetida, nunca bloqueia o agente.
//!
//! O estado é `{ "<sessão>": { "<raiz do repositório normalizada>": <segundos Unix> } }`. A sessão
//! vem de `session_id` (Claude Code) ou `conversationId` (Antigravity); sem identificador vale a
//! chave `sem-sessao`, e então a dica volta a cada 10 minutos em vez de ficar calada para sempre.

use std::path::{Path, PathBuf};

use ai_ecosystem_core::pastas;
use serde_json::{json, Map, Value};

use crate::dicas::{INTERVALO_AVISO_S, RETENCAO_AVISO_S};
use crate::protocolo::normalizar_caminho;

/// Nome do arquivo (na pasta de dados) com as dicas já dadas por sessão e repositório.
pub const NOME_ARQUIVO_DICAS: &str = "hook-dicas-codigo.json";
/// Chave usada quando o agente não entrega identificador de sessão.
pub const SEM_SESSAO: &str = "sem-sessao";
/// Quantos níveis acima do alvo a procura do repositório sobe.
const NIVEIS_MAXIMOS: usize = 40;

/// Raiz do repositório com grafo que contém o alvo: a própria pasta (ou a pasta do arquivo) ou a
/// primeira acima dela que tenha `graphify-out/graph.json`.
pub fn raiz_com_grafo(alvo: &str) -> Option<PathBuf> {
    if alvo.trim().is_empty() {
        return None;
    }
    Path::new(alvo)
        .ancestors()
        .take(NIVEIS_MAXIMOS)
        .find(|pasta| pasta.join("graphify-out").join("graph.json").is_file())
        .map(Path::to_path_buf)
}

/// Esta dica ainda não foi dada nesta sessão para este repositório (ou, sem sessão, passou o
/// intervalo mínimo).
pub fn deve_dicar(
    registro: &Map<String, Value>,
    sessao: Option<&str>,
    raiz: &str,
    agora: u64,
) -> bool {
    let chave = sessao.unwrap_or(SEM_SESSAO);
    let ultimo = registro
        .get(chave)
        .and_then(|repos| repos.get(raiz))
        .and_then(Value::as_u64);
    match ultimo {
        None => true,
        Some(quando) => chave == SEM_SESSAO && agora.saturating_sub(quando) >= INTERVALO_AVISO_S,
    }
}

/// Registra que a dica foi dada agora.
pub fn marcar(registro: &mut Map<String, Value>, sessao: Option<&str>, raiz: &str, agora: u64) {
    let chave = sessao.unwrap_or(SEM_SESSAO).to_string();
    let repos = registro.entry(chave).or_insert_with(|| json!({}));
    if !repos.is_object() {
        *repos = json!({});
    }
    repos[raiz] = json!(agora);
}

/// Tira do registro as dicas antigas, as de valor inválido e as sessões que ficaram vazias.
pub fn podar(registro: &mut Map<String, Value>, agora: u64) {
    registro.retain(|_, repos| {
        let Some(mapa) = repos.as_object_mut() else {
            return false;
        };
        mapa.retain(|_, quando| {
            quando
                .as_u64()
                .is_some_and(|q| agora.saturating_sub(q) <= RETENCAO_AVISO_S)
        });
        !mapa.is_empty()
    });
}

fn ler_registro(arquivo: &Path) -> Map<String, Value> {
    std::fs::read(arquivo)
        .ok()
        .and_then(|bruto| {
            let limpo = bruto.strip_prefix(&[0xEF, 0xBB, 0xBF]).unwrap_or(&bruto);
            serde_json::from_slice::<Value>(limpo).ok()
        })
        .and_then(|valor| match valor {
            Value::Object(mapa) => Some(mapa),
            _ => None,
        })
        .unwrap_or_default()
}

/// Decide se a dica da `code_search` cabe agora para este alvo e, se couber, registra que foi dada.
/// `true` só quando o alvo está num repositório com grafo e a dica ainda não saiu nesta sessão para
/// ele. A gravação é de melhor esforço (por `gravar_atomico`, só se a pasta de dados existe).
pub fn consumir_dica(pasta_dados: &Path, alvo: &str, sessao: Option<&str>, agora: u64) -> bool {
    let Some(raiz) = raiz_com_grafo(alvo) else {
        return false;
    };
    let raiz = normalizar_caminho(&raiz.to_string_lossy());
    let arquivo = pasta_dados.join(NOME_ARQUIVO_DICAS);
    let mut registro = ler_registro(&arquivo);
    podar(&mut registro, agora);
    if !deve_dicar(&registro, sessao, &raiz, agora) {
        return false;
    }
    marcar(&mut registro, sessao, &raiz, agora);
    if pasta_dados.is_dir() {
        let _ = pastas::gravar_atomico(&arquivo, Value::Object(registro).to_string().as_bytes());
    }
    true
}

#[cfg(test)]
mod testes {
    use super::*;
    use std::fs;

    fn repo_com_grafo() -> tempfile::TempDir {
        let dir = tempfile::tempdir().unwrap();
        fs::create_dir_all(dir.path().join("graphify-out")).unwrap();
        fs::write(dir.path().join("graphify-out/graph.json"), "{}").unwrap();
        fs::create_dir_all(dir.path().join("crates/x/src")).unwrap();
        fs::write(dir.path().join("crates/x/src/lib.rs"), "").unwrap();
        dir
    }

    #[test]
    fn raiz_sobe_ate_o_repositorio_com_grafo() {
        let repo = repo_com_grafo();
        let raiz = repo.path().to_path_buf();
        assert_eq!(raiz_com_grafo(&raiz.to_string_lossy()), Some(raiz.clone()));
        let fundo = raiz.join("crates/x/src");
        assert_eq!(raiz_com_grafo(&fundo.to_string_lossy()), Some(raiz.clone()));
        // Arquivo e pasta que ainda não existe também resolvem pelo caminho.
        let arquivo = fundo.join("lib.rs");
        assert_eq!(
            raiz_com_grafo(&arquivo.to_string_lossy()),
            Some(raiz.clone())
        );
        let futura = raiz.join("ui/src/nova");
        assert_eq!(raiz_com_grafo(&futura.to_string_lossy()), Some(raiz));
    }

    #[test]
    fn raiz_ausente_sem_grafo_ou_sem_alvo() {
        let sem_grafo = tempfile::tempdir().unwrap();
        assert_eq!(raiz_com_grafo(&sem_grafo.path().to_string_lossy()), None);
        // `graphify-out` sem o graph.json não é grafo.
        fs::create_dir_all(sem_grafo.path().join("graphify-out")).unwrap();
        assert_eq!(raiz_com_grafo(&sem_grafo.path().to_string_lossy()), None);
        assert_eq!(raiz_com_grafo(""), None);
        assert_eq!(raiz_com_grafo("   "), None);
    }

    #[test]
    fn dica_uma_vez_por_sessao_e_repositorio() {
        let mut registro = Map::new();
        assert!(deve_dicar(&registro, Some("s1"), "c:/a", 1000));
        marcar(&mut registro, Some("s1"), "c:/a", 1000);
        // Mesma sessão e repositório: calada, por mais tempo que passe.
        assert!(!deve_dicar(&registro, Some("s1"), "c:/a", 1001));
        assert!(!deve_dicar(&registro, Some("s1"), "c:/a", 1000 + 3600));
        // Outro repositório na mesma sessão e outra sessão no mesmo repositório avisam.
        assert!(deve_dicar(&registro, Some("s1"), "c:/b", 1001));
        assert!(deve_dicar(&registro, Some("s2"), "c:/a", 1001));
    }

    #[test]
    fn sem_sessao_a_dica_volta_depois_do_intervalo() {
        let mut registro = Map::new();
        marcar(&mut registro, None, "c:/a", 1000);
        assert!(!deve_dicar(
            &registro,
            None,
            "c:/a",
            1000 + INTERVALO_AVISO_S - 1
        ));
        assert!(deve_dicar(
            &registro,
            None,
            "c:/a",
            1000 + INTERVALO_AVISO_S
        ));
        assert!(registro.contains_key(SEM_SESSAO));
    }

    #[test]
    fn podar_tira_o_antigo_o_invalido_e_a_sessao_vazia() {
        let mut registro = Map::new();
        marcar(&mut registro, Some("velha"), "c:/a", 1000);
        marcar(&mut registro, Some("mista"), "c:/a", 1000);
        marcar(
            &mut registro,
            Some("mista"),
            "c:/b",
            1000 + RETENCAO_AVISO_S,
        );
        registro.insert("lixo".into(), json!("texto"));
        registro.insert("lixo2".into(), json!({"c:/a": "x"}));
        podar(&mut registro, 1000 + RETENCAO_AVISO_S + 1);
        assert!(!registro.contains_key("velha"));
        assert!(!registro.contains_key("lixo"));
        assert!(!registro.contains_key("lixo2"));
        assert!(registro["mista"].get("c:/a").is_none());
        assert!(registro["mista"].get("c:/b").is_some());
    }

    #[test]
    fn consumir_grava_o_estado_e_so_avisa_na_primeira() {
        let repo = repo_com_grafo();
        let dados = tempfile::tempdir().unwrap();
        let alvo = repo.path().join("crates/x").to_string_lossy().into_owned();
        assert!(consumir_dica(dados.path(), &alvo, Some("s1"), 5_000));
        assert!(!consumir_dica(dados.path(), &alvo, Some("s1"), 5_001));
        assert!(!consumir_dica(
            dados.path(),
            &repo.path().to_string_lossy(),
            Some("s1"),
            5_002
        ));
        assert!(consumir_dica(dados.path(), &alvo, Some("s2"), 5_003));
        let gravado: Value =
            serde_json::from_slice(&fs::read(dados.path().join(NOME_ARQUIVO_DICAS)).unwrap())
                .unwrap();
        assert!(gravado["s1"].is_object() && gravado["s2"].is_object());
    }

    #[test]
    fn consumir_sem_grafo_ou_com_estado_quebrado_nao_falha() {
        let sem_grafo = tempfile::tempdir().unwrap();
        let dados = tempfile::tempdir().unwrap();
        let alvo = sem_grafo.path().to_string_lossy().into_owned();
        assert!(!consumir_dica(dados.path(), &alvo, Some("s1"), 1));
        assert!(!dados.path().join(NOME_ARQUIVO_DICAS).exists());
        // Estado ilegível vale como vazio, e com BOM também lê.
        let repo = repo_com_grafo();
        let alvo = repo.path().to_string_lossy().into_owned();
        fs::write(dados.path().join(NOME_ARQUIVO_DICAS), "isto não é json").unwrap();
        assert!(consumir_dica(dados.path(), &alvo, Some("s1"), 1));
        let mut com_bom = vec![0xEF, 0xBB, 0xBF];
        com_bom.extend_from_slice(&fs::read(dados.path().join(NOME_ARQUIVO_DICAS)).unwrap());
        fs::write(dados.path().join(NOME_ARQUIVO_DICAS), com_bom).unwrap();
        assert!(!consumir_dica(dados.path(), &alvo, Some("s1"), 2));
        // Pasta de dados que não existe: dá a dica e segue, sem criar nada.
        let ausente = dados.path().join("nao-existe");
        assert!(consumir_dica(&ausente, &alvo, Some("s9"), 3));
        assert!(!ausente.exists());
    }
}
