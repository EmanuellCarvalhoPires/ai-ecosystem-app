use serde::Deserialize;
use std::collections::HashMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::time::UNIX_EPOCH;

/// Informações resumidas de um transcript de conversa localizado em disco.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct InfoTranscript {
    pub caminho: PathBuf,
    pub id: String,
    pub mtime_ms: u64,
    pub tamanho: u64,
}

/// Informações de arquivo de um subagente antes da leitura de `.meta.json`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ArquivoSubagente {
    pub caminho: PathBuf,
    pub id_agente: String,
    pub mtime_ms: u64,
    pub tamanho: u64,
}
/// Informações de um subagente associado a uma sessão.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct InfoSubagente {
    pub caminho: PathBuf,
    pub id_agente: String,
    pub tipo: Option<String>,
    pub descricao: Option<String>,
    pub modelo: Option<String>,
    pub concluido: bool,
}

/// Metadados de sessão lidos de sessions/*.json.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct InfoSessaoJson {
    pub session_id: String,
    pub host_session_id: Option<String>,
    pub nome: Option<String>,
    pub nome_origem: Option<String>,
    pub cwd: Option<String>,
    pub tipo: Option<String>,
}

#[derive(Deserialize)]
struct SubagenteMetaBruto {
    #[serde(default, rename = "agentType")]
    agent_type: Option<String>,
    #[serde(default)]
    description: Option<String>,
    #[serde(default)]
    model: Option<String>,
    #[serde(default)]
    finished: Option<bool>,
}

#[derive(Deserialize)]
struct SessaoJsonBruta {
    #[serde(rename = "sessionId")]
    session_id: Option<String>,
    #[serde(rename = "hostSessionId")]
    host_session_id: Option<String>,
    name: Option<String>,
    #[serde(rename = "nameSource")]
    name_source: Option<String>,
    cwd: Option<String>,
    kind: Option<String>,
}

/// Localizador de sessões, transcripts e subagentes do Claude Code.
#[derive(Debug, Clone)]
pub struct Localizador {
    pasta_claude: PathBuf,
}

fn tirar_bom(texto: &str) -> &str {
    texto.strip_prefix('\u{feff}').unwrap_or(texto)
}

impl Localizador {
    /// Cria uma nova instância apontando para a pasta raiz do Claude (ex.: ~/.claude).
    pub fn novo(pasta_claude: PathBuf) -> Self {
        Self { pasta_claude }
    }

    /// Lista todos os transcripts em projects/*/*.jsonl, ordenados por mtime decrescente.
    pub fn listar_transcripts(&self) -> Vec<InfoTranscript> {
        let pasta_projects = self.pasta_claude.join("projects");
        let mut out = Vec::new();

        let entries_projects = match fs::read_dir(&pasta_projects) {
            Ok(e) => e,
            Err(_) => return out,
        };

        for entry_proj in entries_projects.flatten() {
            let path_proj = entry_proj.path();
            if !path_proj.is_dir() {
                continue;
            }

            let entries_files = match fs::read_dir(&path_proj) {
                Ok(e) => e,
                Err(_) => continue,
            };

            for entry_file in entries_files.flatten() {
                let path_file = entry_file.path();
                if !path_file.is_file() {
                    continue;
                }

                let nome = entry_file.file_name().to_string_lossy().to_string();
                if let Some(id) = nome.strip_suffix(".jsonl") {
                    let id_str = id.to_string();
                    let (mtime_ms, tamanho) = match entry_file.metadata() {
                        Ok(m) => {
                            let mtime = m
                                .modified()
                                .ok()
                                .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
                                .map(|d| d.as_millis() as u64)
                                .unwrap_or(0);
                            (mtime, m.len())
                        }
                        Err(_) => (0, 0),
                    };

                    out.push(InfoTranscript {
                        caminho: path_file,
                        id: id_str,
                        mtime_ms,
                        tamanho,
                    });
                }
            }
        }

        out.sort_by_key(|a| std::cmp::Reverse(a.mtime_ms));
        out
    }

    /// Localiza o caminho de um transcript pelo seu id (sessionId).
    pub fn caminho_transcript(&self, id: &str) -> Option<PathBuf> {
        let pasta_projects = self.pasta_claude.join("projects");
        let entries_projects = fs::read_dir(&pasta_projects).ok()?;

        let nome_esperado = format!("{}.jsonl", id);
        for entry_proj in entries_projects.flatten() {
            let path_proj = entry_proj.path();
            if path_proj.is_dir() {
                let candidato = path_proj.join(&nome_esperado);
                if candidato.is_file() {
                    return Some(candidato);
                }
            }
        }

        None
    }

    /// Lista apenas os caminhos e metadados de sistema dos subagentes (sem ler `.meta.json`).
    pub fn listar_subagentes_arquivos(&self, caminho_pai: &Path) -> Vec<ArquivoSubagente> {
        let caminho_str = caminho_pai.to_string_lossy();
        let sem_ext = caminho_str.strip_suffix(".jsonl").unwrap_or(&caminho_str);
        let pasta_subagents = PathBuf::from(sem_ext).join("subagents");

        let mut out = Vec::new();
        let entries = match fs::read_dir(&pasta_subagents) {
            Ok(e) => e,
            Err(_) => return out,
        };

        for entry in entries.flatten() {
            let path_file = entry.path();
            if !path_file.is_file() {
                continue;
            }
            let nome = match path_file.file_name().and_then(|n| n.to_str()) {
                Some(n) => n,
                None => continue,
            };
            if !nome.starts_with("agent-") || !nome.ends_with(".jsonl") {
                continue;
            }
            let base = &nome[..nome.len() - ".jsonl".len()];
            let id_agente = base.strip_prefix("agent-").unwrap_or(base).to_string();
            let (mtime_ms, tamanho) = match entry.metadata() {
                Ok(m) => (
                    m.modified()
                        .ok()
                        .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
                        .map(|d| d.as_millis() as u64)
                        .unwrap_or(0),
                    m.len(),
                ),
                Err(_) => (0, 0),
            };
            out.push(ArquivoSubagente {
                caminho: path_file,
                id_agente,
                mtime_ms,
                tamanho,
            });
        }

        out
    }

    /// Lê apenas os metadados de um subagente a partir de `agent-<id>.meta.json`.
    pub fn ler_info_subagente(&self, arq: &ArquivoSubagente) -> InfoSubagente {
        let meta_path = arq
            .caminho
            .with_file_name(format!("agent-{}.meta.json", arq.id_agente));
        let mut concluido = false;
        let mut tipo = None;
        let mut descricao = None;
        let mut modelo = None;

        if let Ok(conteudo) = fs::read_to_string(&meta_path) {
            let limpo = tirar_bom(&conteudo);
            if let Ok(meta) = serde_json::from_str::<SubagenteMetaBruto>(limpo) {
                concluido = meta.finished == Some(true);
                tipo = meta.agent_type.filter(|s| !s.is_empty());
                descricao = meta.description.filter(|s| !s.is_empty());
                modelo = meta.model.filter(|s| !s.is_empty());
            }
        }

        InfoSubagente {
            caminho: arq.caminho.clone(),
            id_agente: arq.id_agente.clone(),
            tipo,
            descricao,
            modelo,
            concluido,
        }
    }

    /// Lista os subagentes associados a um transcript de sessão pai.
    pub fn listar_subagentes(&self, caminho_pai: &Path) -> Vec<InfoSubagente> {
        self.listar_subagentes_arquivos(caminho_pai)
            .iter()
            .map(|arq| self.ler_info_subagente(arq))
            .collect()
    }

    /// Carrega todos os arquivos válidos de `sessions/*.json` de uma só vez, indexados por `sessionId`.
    pub fn ler_todas_sessoes_json(&self) -> HashMap<String, InfoSessaoJson> {
        let mut mapa = HashMap::new();
        let pasta_sessions = self.pasta_claude.join("sessions");
        let Ok(entries) = fs::read_dir(&pasta_sessions) else {
            return mapa;
        };

        for entry in entries.flatten() {
            let path_file = entry.path();
            if !path_file.is_file() {
                continue;
            }
            let Some(nome) = path_file.file_name().and_then(|n| n.to_str()) else {
                continue;
            };
            if !nome.ends_with(".json") || nome.ends_with(".prefix.json") {
                continue;
            }
            let Ok(conteudo) = fs::read_to_string(&path_file) else {
                continue;
            };
            let limpo = tirar_bom(&conteudo);
            let Ok(bruta) = serde_json::from_str::<SessaoJsonBruta>(limpo) else {
                continue;
            };
            let Some(session_id) = bruta.session_id.filter(|s| !s.is_empty()) else {
                continue;
            };
            mapa.entry(session_id.clone()).or_insert(InfoSessaoJson {
                session_id,
                host_session_id: bruta.host_session_id.filter(|s| !s.is_empty()),
                nome: bruta.name.filter(|s| !s.is_empty()),
                nome_origem: bruta.name_source.filter(|s| !s.is_empty()),
                cwd: bruta.cwd.filter(|s| !s.is_empty()),
                tipo: bruta.kind.filter(|s| !s.is_empty()),
            });
        }

        mapa
    }

    /// Lê os metadados de uma sessão a partir de sessions/*.json.
    pub fn ler_sessao_json(&self, session_id: &str) -> Option<InfoSessaoJson> {
        self.ler_todas_sessoes_json().remove(session_id)
    }
}

#[cfg(test)]
mod testes_localizador {
    use super::*;
    use tempfile::TempDir;

    #[test]
    fn carrega_todas_sessoes_json_em_lote() {
        let dir = TempDir::new().unwrap();
        let pasta_sessions = dir.path().join("sessions");
        fs::create_dir_all(&pasta_sessions).unwrap();

        fs::write(
            pasta_sessions.join("111.json"),
            r#"{"sessionId":"s1","name":"Primeira","cwd":"C:\\a","kind":"interactive"}"#,
        )
        .unwrap();
        fs::write(
            pasta_sessions.join("222.json"),
            "\u{feff}{\"sessionId\":\"s2\",\"name\":\"\",\"cwd\":\"C:\\\\b\",\"kind\":\"sdk\"}",
        )
        .unwrap();
        fs::write(
            pasta_sessions.join("222.prefix.json"),
            r#"{"sessionId":"s3","name":"Ignorar"}"#,
        )
        .unwrap();
        fs::write(pasta_sessions.join("quebrado.json"), "nao e json").unwrap();

        let loc = Localizador::novo(dir.path().to_path_buf());
        let todas = loc.ler_todas_sessoes_json();

        assert_eq!(todas.len(), 2);
        assert_eq!(todas["s1"].nome.as_deref(), Some("Primeira"));
        assert_eq!(todas["s1"].tipo.as_deref(), Some("interactive"));
        assert_eq!(todas["s2"].nome, None);
        assert_eq!(todas["s2"].cwd.as_deref(), Some("C:\\b"));
        assert!(!todas.contains_key("s3"));
    }

    #[test]
    fn lista_subagentes_arquivos_e_le_info_sob_demanda() {
        let dir = TempDir::new().unwrap();
        let pasta_proj = dir.path().join("projects").join("proj-a");
        let pasta_sub = pasta_proj.join("pai-1").join("subagents");
        fs::create_dir_all(&pasta_sub).unwrap();

        let caminho_pai = pasta_proj.join("pai-1.jsonl");
        fs::write(&caminho_pai, "{}\n").unwrap();
        fs::write(pasta_sub.join("agent-sub1.jsonl"), "{}\n").unwrap();
        fs::write(
            pasta_sub.join("agent-sub1.meta.json"),
            r#"{"agentType":"Explore","description":"Investigar cache","finished":true}"#,
        )
        .unwrap();
        fs::write(pasta_sub.join("ignorado.jsonl"), "{}\n").unwrap();

        let loc = Localizador::novo(dir.path().to_path_buf());
        let arqs = loc.listar_subagentes_arquivos(&caminho_pai);
        assert_eq!(arqs.len(), 1);
        assert_eq!(arqs[0].id_agente, "sub1");
        assert!(arqs[0].tamanho > 0);

        let info = loc.ler_info_subagente(&arqs[0]);
        assert_eq!(info.descricao.as_deref(), Some("Investigar cache"));
        assert_eq!(info.tipo.as_deref(), Some("Explore"));
        assert!(info.concluido);
    }
}
