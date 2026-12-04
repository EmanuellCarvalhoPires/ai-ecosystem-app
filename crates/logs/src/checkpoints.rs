//! Armazenamento e importação de checkpoints de sincronização de sessões.
//!
//! Mantém compatibilidade fiel com o formato `checkpoints.json` do plugin
//! `ai-log-manager` no Obsidian (camelCase e preservação de campos desconhecidos).

use std::collections::{BTreeMap, HashSet};
use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

use ai_ecosystem_core::pastas::gravar_atomico;
use ai_ecosystem_core::ErroNucleo;
use serde::{Deserialize, Deserializer, Serialize};

/// Erros específicos das operações de checkpoints.
#[derive(Debug, thiserror::Error)]
pub enum ErroCheckpoints {
    #[error("Erro de arquivo em {}: {origem}", .caminho.display())]
    Arquivo {
        caminho: PathBuf,
        #[source]
        origem: io::Error,
    },
    #[error("JSON inválido em {}: {detalhe}", .caminho.display())]
    JsonInvalido { caminho: PathBuf, detalhe: String },
    #[error(transparent)]
    Nucleo(#[from] ErroNucleo),
}

/// Resultado padrão das operações de checkpoints.
pub type Resultado<T> = Result<T, ErroCheckpoints>;

fn versao_padrao() -> u32 {
    1
}

/// Desserializa um inteiro `u64` aceitando também representações `f64` vindas do JS (ex.: `1700.0`).
fn desserializar_u64_flexivel<'de, D>(deserializer: D) -> Result<u64, D::Error>
where
    D: Deserializer<'de>,
{
    #[derive(Deserialize)]
    #[serde(untagged)]
    enum Numero {
        Inteiro(u64),
        ComSinal(i64),
        Real(f64),
    }

    match Numero::deserialize(deserializer)? {
        Numero::Inteiro(v) => Ok(v),
        Numero::ComSinal(v) if v >= 0 => Ok(v as u64),
        Numero::Real(v) if v.is_finite() && v >= 0.0 && v <= u64::MAX as f64 => {
            Ok(v.trunc() as u64)
        }
        _ => Err(serde::de::Error::custom(
            "esperado inteiro não negativo para timestamp/offset",
        )),
    }
}

/// Estado persistido de sincronização de uma sessão, fork ou subagente.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct Checkpoint {
    #[serde(default)]
    pub sessao: String,
    #[serde(default)]
    pub host_session_id: String,
    #[serde(default)]
    pub caminho_transcript: String,
    #[serde(default, deserialize_with = "desserializar_u64_flexivel")]
    pub offset: u64,
    #[serde(default)]
    pub mtime_ms: f64,
    #[serde(default)]
    pub hash_ultimo_registro: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ultimo_registro_utc: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tem_turno_pendente: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub nota_log: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub projeto: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ignorada: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub apagada_pelo_usuario: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub titulo_pendente: Option<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub branches_pendentes: Vec<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub jsonl_registrado: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub fork_registrado: Option<String>,
    /// Motivo pelo qual a sessão foi ignorada (campo exclusivo do app; omitido quando None).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub motivo_ignorada: Option<String>,
    /// Campos desconhecidos preservados para fidelidade na importação/gravação.
    #[serde(flatten)]
    pub extras: BTreeMap<String, serde_json::Value>,
}

impl Checkpoint {
    /// Verdadeiro quando o arquivo do transcript mantém exatamente o mesmo tamanho e `mtimeMs`
    /// da última sincronização (nada a fazer).
    pub fn mesmo_tamanho_e_mtime(&self, tamanho: u64, mtime_ms: f64) -> bool {
        self.offset == tamanho && self.mtime_ms == mtime_ms
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct ArquivoCheckpoints {
    #[serde(default = "versao_padrao")]
    version: u32,
    #[serde(default, deserialize_with = "desserializar_u64_flexivel")]
    last_reconcile_ms: u64,
    #[serde(default)]
    sessions: BTreeMap<String, Checkpoint>,
    #[serde(default)]
    project_answers: BTreeMap<String, serde_json::Value>,
    #[serde(flatten)]
    extras: BTreeMap<String, serde_json::Value>,
}

impl Default for ArquivoCheckpoints {
    fn default() -> Self {
        Self {
            version: 1,
            last_reconcile_ms: 0,
            sessions: BTreeMap::new(),
            project_answers: BTreeMap::new(),
            extras: BTreeMap::new(),
        }
    }
}

/// Repositório em memória dos checkpoints persistidos em arquivo JSON único.
#[derive(Debug, Clone)]
pub struct Checkpoints {
    caminho: PathBuf,
    dados: ArquivoCheckpoints,
    sujo: bool,
}

fn remover_bom(texto: &str) -> &str {
    texto.strip_prefix('\u{feff}').unwrap_or(texto)
}

fn epoch_ms_atual() -> u128 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_millis())
}

fn caminho_backup_corrupt(caminho: &Path, epoch: u128) -> PathBuf {
    let mut os = caminho.as_os_str().to_owned();
    os.push(format!(".corrupt-{epoch}"));
    PathBuf::from(os)
}

impl Checkpoints {
    /// Cria uma instância vazia associada a `caminho`, sem marcar como suja.
    pub fn vazio(caminho: impl Into<PathBuf>) -> Self {
        Self {
            caminho: caminho.into(),
            dados: ArquivoCheckpoints::default(),
            sujo: false,
        }
    }

    /// Monta a chave padrão de um subagente no mapa de checkpoints.
    pub fn chave_subagente(session_id: &str, agent_id: &str) -> String {
        format!("{session_id}/agent-{agent_id}")
    }

    /// Carrega os checkpoints de `caminho`.
    ///
    /// Se o arquivo não existir, devolve vazio sem aviso.
    /// Se o JSON estiver corrompido, move o arquivo para `<arquivo>.corrupt-<epoch>`,
    /// devolve vazio e retorna um aviso em português.
    pub fn carregar(caminho: impl Into<PathBuf>) -> (Self, Option<String>) {
        let caminho = caminho.into();
        let texto = match fs::read_to_string(&caminho) {
            Ok(t) => t,
            Err(e) if e.kind() == io::ErrorKind::NotFound => {
                return (Self::vazio(caminho), None);
            }
            Err(e) => {
                let aviso = format!(
                    "Não consegui ler o arquivo de checkpoints ({}): {e}. Iniciando com estado vazio.",
                    caminho.display()
                );
                return (Self::vazio(caminho), Some(aviso));
            }
        };

        let limpo = remover_bom(&texto);
        match serde_json::from_str::<ArquivoCheckpoints>(limpo) {
            Ok(dados) => (
                Self {
                    caminho,
                    dados,
                    sujo: false,
                },
                None,
            ),
            Err(e) => {
                let backup = caminho_backup_corrupt(&caminho, epoch_ms_atual());
                let aviso = match fs::rename(&caminho, &backup) {
                    Ok(()) => format!(
                        "Arquivo de checkpoints corrompido ({e}); movido para {} e iniciado vazio.",
                        backup.display()
                    ),
                    Err(err_move) => format!(
                        "Arquivo de checkpoints corrompido ({e}); não foi possível mover para {} ({err_move}). Iniciando vazio.",
                        backup.display()
                    ),
                };
                (Self::vazio(caminho), Some(aviso))
            }
        }
    }

    /// Caminho do arquivo de checkpoints associado a esta instância.
    pub fn caminho(&self) -> &Path {
        &self.caminho
    }

    /// Obtém o checkpoint da chave informada (`sessionId` ou `<sessionId>/agent-<agentId>`).
    pub fn obter(&self, chave: &str) -> Option<&Checkpoint> {
        self.dados.sessions.get(chave)
    }

    /// Define ou atualiza o checkpoint da chave informada.
    ///
    /// Ignora a escrita (não marca como sujo) se o JSON resultante for idêntico ao atual.
    pub fn definir(&mut self, chave: impl Into<String>, checkpoint: Checkpoint) {
        let chave = chave.into();
        if let Some(atual) = self.dados.sessions.get(&chave) {
            let json_atual = serde_json::to_string(atual).ok();
            let json_novo = serde_json::to_string(&checkpoint).ok();
            if json_atual.is_some() && json_atual == json_novo {
                return;
            }
        }
        self.dados.sessions.insert(chave, checkpoint);
        self.sujo = true;
    }

    /// Remove o checkpoint de `chave`, marcando o store como sujo caso existisse.
    pub fn remover(&mut self, chave: &str) -> Option<Checkpoint> {
        let removido = self.dados.sessions.remove(chave);
        if removido.is_some() {
            self.sujo = true;
        }
        removido
    }

    /// Lista todas as chaves armazenadas.
    pub fn chaves(&self) -> Vec<String> {
        self.dados.sessions.keys().cloned().collect()
    }

    /// Quantidade de entradas registradas.
    pub fn quantidade(&self) -> usize {
        self.dados.sessions.len()
    }

    /// Iterador sobre todas as entradas `(chave, checkpoint)`.
    pub fn todos(&self) -> impl Iterator<Item = (&str, &Checkpoint)> {
        self.dados.sessions.iter().map(|(k, v)| (k.as_str(), v))
    }

    /// Epoch em milissegundos da última reconciliação completa (`0` se ainda não houver).
    pub fn ultima_reconciliacao_ms(&self) -> u64 {
        self.dados.last_reconcile_ms
    }

    /// Atualiza o instante em milissegundos da última reconciliação completa.
    pub fn marcar_reconciliado(&mut self, ms: u64) {
        self.dados.last_reconcile_ms = ms;
        self.sujo = true;
    }

    /// Resposta salva para pergunta de criação de projeto em um `cwd` normalizado.
    pub fn resposta_projeto(&self, cwd_chave: &str) -> Option<&str> {
        self.dados
            .project_answers
            .get(cwd_chave)
            .and_then(|v| v.as_str())
    }

    /// Registra a resposta para um `cwd` normalizado em `projectAnswers`.
    pub fn definir_resposta_projeto(
        &mut self,
        cwd_chave: impl Into<String>,
        resposta: impl Into<String>,
    ) {
        let chave = cwd_chave.into();
        let valor = serde_json::Value::String(resposta.into());
        if self.dados.project_answers.get(&chave) == Some(&valor) {
            return;
        }
        self.dados.project_answers.insert(chave, valor);
        self.sujo = true;
    }

    /// Indica se há alterações pendentes não gravadas em disco.
    pub fn esta_sujo(&self) -> bool {
        self.sujo
    }

    /// Grava o arquivo atomicamente caso existam alterações pendentes.
    pub fn salvar(&mut self) -> Resultado<()> {
        if !self.sujo {
            return Ok(());
        }
        let bytes = serde_json::to_vec(&self.dados).map_err(|e| ErroCheckpoints::JsonInvalido {
            caminho: self.caminho.clone(),
            detalhe: e.to_string(),
        })?;
        gravar_atomico(&self.caminho, &bytes)?;
        self.sujo = false;
        Ok(())
    }

    /// Remove checkpoints cujos transcripts não existem mais segundo `existe`.
    ///
    /// Preserva entradas de `.db` (Antigravity), entradas sem `caminhoTranscript`
    /// e subagentes (`<sessionId>/agent-<id>`) cujo transcript pai ainda existe.
    pub fn podar_transcripts_sumidos(&mut self, existe: &dyn Fn(&Path) -> bool) -> usize {
        let mut remover: Vec<String> = Vec::new();
        let mut caminhos_existentes: HashSet<&str> = HashSet::new();

        for cp in self.dados.sessions.values() {
            if !cp.caminho_transcript.is_empty()
                && !cp.caminho_transcript.to_ascii_lowercase().ends_with(".db")
                && existe(Path::new(&cp.caminho_transcript))
            {
                caminhos_existentes.insert(cp.caminho_transcript.as_str());
            }
        }

        for (chave, cp) in &self.dados.sessions {
            if cp.caminho_transcript.is_empty()
                || cp.caminho_transcript.to_ascii_lowercase().ends_with(".db")
            {
                continue;
            }

            let proprio_existe = caminhos_existentes.contains(cp.caminho_transcript.as_str())
                || existe(Path::new(&cp.caminho_transcript));

            let pai_existe = chave
                .split_once("/agent-")
                .and_then(|(pai_id, _)| self.dados.sessions.get(pai_id))
                .map(|pai_cp| pai_cp.caminho_transcript.as_str())
                .filter(|p| !p.is_empty())
                .is_some_and(|p| caminhos_existentes.contains(p) || existe(Path::new(p)));

            if !proprio_existe && !pai_existe {
                remover.push(chave.clone());
            }
        }

        let removidos = remover.len();
        for chave in remover {
            self.dados.sessions.remove(&chave);
        }
        if removidos > 0 {
            self.sujo = true;
        }
        removidos
    }

    /// Importa sessões e metadados de um `checkpoints.json` do plugin em modo somente leitura.
    ///
    /// Nunca modifica ou remove `caminho_plugin`, nunca sobrescreve sessões já existentes
    /// no app e adota `lastReconcileMs` do plugin quando o app ainda tem `0`.
    /// Retorna quantas sessões novas foram importadas.
    pub fn importar_do_plugin(&mut self, caminho_plugin: &Path) -> Resultado<usize> {
        let texto = match fs::read_to_string(caminho_plugin) {
            Ok(t) => t,
            Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(0),
            Err(e) => {
                return Err(ErroCheckpoints::Arquivo {
                    caminho: caminho_plugin.to_path_buf(),
                    origem: e,
                });
            }
        };

        let limpo = remover_bom(&texto);
        let origem: ArquivoCheckpoints =
            serde_json::from_str(limpo).map_err(|e| ErroCheckpoints::JsonInvalido {
                caminho: caminho_plugin.to_path_buf(),
                detalhe: e.to_string(),
            })?;

        let mut alterado = false;
        if self.dados.last_reconcile_ms == 0 && origem.last_reconcile_ms > 0 {
            self.dados.last_reconcile_ms = origem.last_reconcile_ms;
            alterado = true;
        }

        let mut importadas = 0;
        for (chave, cp) in origem.sessions {
            if let std::collections::btree_map::Entry::Vacant(vaga) =
                self.dados.sessions.entry(chave)
            {
                vaga.insert(cp);
                importadas += 1;
                alterado = true;
            }
        }

        for (chave, resposta) in origem.project_answers {
            if let std::collections::btree_map::Entry::Vacant(vaga) =
                self.dados.project_answers.entry(chave)
            {
                vaga.insert(resposta);
                alterado = true;
            }
        }

        for (chave, extra) in origem.extras {
            if let std::collections::btree_map::Entry::Vacant(vaga) = self.dados.extras.entry(chave)
            {
                vaga.insert(extra);
                alterado = true;
            }
        }

        if alterado {
            self.sujo = true;
        }

        Ok(importadas)
    }
}
