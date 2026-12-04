//! Atividade de um log vinculado a um ticket do Kanban (AIE-48).
//!
//! A interface do Kanban mantém o realce de um card enquanto o agente ainda trabalha nele.
//! O sinal vem do próprio log: a nota do AI Log Manager guarda o caminho do transcript
//! (`jsonl_caminho`), e é dele que se tira o estado real, sem depender de a nota ser
//! atualizada a tempo (a nota de um subagente só nasce quando ele termina, e o
//! `Status da Sessão` do log fica `Ativo` até a rotina diária de arquivamento).
//!
//! Regras, da mais forte para a mais fraca:
//!
//! - **Log de subagente** (`tags` com `subagente` ou `sessao` começando por `agent-`): ativo
//!   enquanto o `agent-<id>.meta.json` ao lado do transcript não tiver `finished: true` e o
//!   transcript tiver sido gravado há menos de `subagente_travado`. Com `finished: true` o log
//!   está finalizado.
//! - **Log de sessão principal**: ativo se algum subagente da sessão (pasta `<sessão>/subagents`)
//!   ainda não terminou e escreveu há menos de `subagente_travado`, ou se o transcript da própria
//!   sessão foi gravado há menos de `turno_ocioso` (um turno em andamento).
//! - Sem `jsonl_caminho` (Antigravity, nota sem transcript) ou transcript ausente: indisponível,
//!   e a interface cai no tempo após a última tool.

use std::fs;
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

use serde::Serialize;

/// Tempo parado depois do qual um turno da sessão principal deixa de contar como em andamento.
pub const TURNO_OCIOSO_PADRAO_MS: u64 = 90_000;

/// Tempo sem escrita depois do qual um subagente sem `finished` é tratado como travado.
pub const SUBAGENTE_TRAVADO_PADRAO_MS: u64 = 20 * 60_000;

/// Limite de bytes lidos do início da nota para achar o frontmatter.
const LIMITE_CABECALHO_BYTES: u64 = 16 * 1024;

/// Limites de tempo usados para decidir se um log está ativo.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct LimitesAtividade {
    pub turno_ocioso_ms: u64,
    pub subagente_travado_ms: u64,
}

impl Default for LimitesAtividade {
    fn default() -> Self {
        Self {
            turno_ocioso_ms: TURNO_OCIOSO_PADRAO_MS,
            subagente_travado_ms: SUBAGENTE_TRAVADO_PADRAO_MS,
        }
    }
}

/// Situação de um log vinculado.
#[derive(Debug, Clone, Copy, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub enum SituacaoLog {
    /// O agente ainda escreve no transcript (turno em andamento ou subagente rodando).
    Ativo,
    /// O subagente terminou (`finished: true` no `.meta.json`).
    Finalizado,
    /// Sem escrita há tempo demais: sessão ociosa ou subagente travado.
    Parado,
    /// Não dá para saber: nota ausente, sem transcript ou de outro agente.
    Indisponivel,
}

/// Tipo do log, pelo que a nota diz.
#[derive(Debug, Clone, Copy, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub enum TipoLog {
    Subagente,
    Sessao,
}

/// Resultado da avaliação de um log.
#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct AtividadeLog {
    /// Caminho da nota, como foi pedido.
    pub nota: String,
    pub tipo: Option<TipoLog>,
    pub situacao: SituacaoLog,
    /// Última gravação vista (transcript ou subagente), em milissegundos desde a época.
    pub ultima_atividade_ms: Option<u64>,
}

/// Campos do frontmatter que interessam à avaliação.
#[derive(Debug, Default, PartialEq, Eq)]
struct CabecalhoLog {
    sessao: Option<String>,
    sessao_pai: Option<String>,
    jsonl_caminho: Option<String>,
    subagente: bool,
}

/// Agora, em milissegundos desde a época.
pub fn agora_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| u64::try_from(d.as_millis()).unwrap_or(u64::MAX))
}

fn limpar_valor(bruto: &str) -> Option<String> {
    let limpo = bruto.trim().trim_matches('"').trim_matches('\'').trim();
    (!limpo.is_empty()).then(|| limpo.replace("\\\\", "\\"))
}

/// Lê o frontmatter de uma nota de log. `None` se a nota não tem frontmatter.
fn ler_cabecalho(texto: &str) -> Option<CabecalhoLog> {
    let norm = texto.strip_prefix('\u{feff}').unwrap_or(texto);
    let mut linhas = norm.lines();
    if linhas.next()?.trim() != "---" {
        return None;
    }
    let mut cab = CabecalhoLog::default();
    let mut em_tags = false;
    for linha in linhas {
        let aparada = linha.trim_end();
        if aparada.trim() == "---" {
            break;
        }
        if em_tags {
            if let Some(item) = aparada.trim_start().strip_prefix("- ") {
                if item.trim().trim_matches('"') == "subagente" {
                    cab.subagente = true;
                }
                continue;
            }
            em_tags = false;
        }
        let Some((chave, valor)) = aparada.split_once(':') else {
            continue;
        };
        // Só chaves de primeiro nível (sem indentação).
        if chave.starts_with(' ') || chave.starts_with('\t') {
            continue;
        }
        match chave.trim() {
            "tags" => {
                em_tags = valor.trim().is_empty();
                if valor.contains("subagente") {
                    cab.subagente = true;
                }
            }
            "sessao" => cab.sessao = limpar_valor(valor),
            "sessao_pai" => cab.sessao_pai = limpar_valor(valor),
            "jsonl_caminho" => cab.jsonl_caminho = limpar_valor(valor),
            _ => {}
        }
    }
    Some(cab)
}

fn mtime_ms(caminho: &Path) -> Option<u64> {
    let meta = fs::metadata(caminho).ok()?;
    let mtime = meta.modified().ok()?;
    mtime
        .duration_since(UNIX_EPOCH)
        .ok()
        .map(|d| u64::try_from(d.as_millis()).unwrap_or(u64::MAX))
}

/// `finished` do `agent-<id>.meta.json` que acompanha o transcript do subagente.
fn subagente_terminou(transcript: &Path) -> bool {
    let Some(nome) = transcript.file_stem().and_then(|n| n.to_str()) else {
        return false;
    };
    let meta = transcript.with_file_name(format!("{nome}.meta.json"));
    let Ok(texto) = fs::read_to_string(meta) else {
        return false;
    };
    let limpo = texto.strip_prefix('\u{feff}').unwrap_or(&texto);
    serde_json::from_str::<serde_json::Value>(limpo)
        .ok()
        .and_then(|v| v.get("finished").and_then(serde_json::Value::as_bool))
        == Some(true)
}

/// Última gravação entre os subagentes ainda não terminados da sessão, se algum existir.
fn subagente_em_andamento(transcript_pai: &Path) -> Option<u64> {
    let texto = transcript_pai.to_string_lossy();
    let sem_ext = texto.strip_suffix(".jsonl")?;
    let pasta = PathBuf::from(sem_ext).join("subagents");
    let mut mais_recente: Option<u64> = None;
    for entrada in fs::read_dir(pasta).ok()?.flatten() {
        let caminho = entrada.path();
        let Some(nome) = caminho.file_name().and_then(|n| n.to_str()) else {
            continue;
        };
        if !nome.starts_with("agent-") || !nome.ends_with(".jsonl") {
            continue;
        }
        if subagente_terminou(&caminho) {
            continue;
        }
        if let Some(ms) = mtime_ms(&caminho) {
            mais_recente = Some(mais_recente.map_or(ms, |atual| atual.max(ms)));
        }
    }
    mais_recente
}

fn indisponivel(nota: &str, tipo: Option<TipoLog>) -> AtividadeLog {
    AtividadeLog {
        nota: nota.to_string(),
        tipo,
        situacao: SituacaoLog::Indisponivel,
        ultima_atividade_ms: None,
    }
}

/// Avalia a atividade de um log pelo texto da nota e pelo estado do transcript no disco.
pub fn avaliar_log_texto(
    nota: &str,
    texto_nota: &str,
    agora: u64,
    limites: LimitesAtividade,
) -> AtividadeLog {
    let Some(cab) = ler_cabecalho(texto_nota) else {
        return indisponivel(nota, None);
    };
    let eh_subagente = cab.subagente
        || cab.sessao_pai.is_some()
        || cab
            .sessao
            .as_deref()
            .is_some_and(|s| s.starts_with("agent-"));
    let tipo = if eh_subagente {
        TipoLog::Subagente
    } else {
        TipoLog::Sessao
    };
    let Some(jsonl) = cab.jsonl_caminho.as_deref() else {
        return indisponivel(nota, Some(tipo));
    };
    let transcript = PathBuf::from(jsonl);
    if transcript.extension().and_then(|e| e.to_str()) != Some("jsonl") {
        return indisponivel(nota, Some(tipo));
    }
    let Some(ultima) = mtime_ms(&transcript) else {
        return indisponivel(nota, Some(tipo));
    };
    let ocioso = |ms: u64, limite: u64| agora.saturating_sub(ms) > limite;

    let (situacao, ultima_atividade_ms) = match tipo {
        TipoLog::Subagente => {
            if subagente_terminou(&transcript) {
                (SituacaoLog::Finalizado, ultima)
            } else if ocioso(ultima, limites.subagente_travado_ms) {
                (SituacaoLog::Parado, ultima)
            } else {
                (SituacaoLog::Ativo, ultima)
            }
        }
        TipoLog::Sessao => {
            let sub = subagente_em_andamento(&transcript)
                .filter(|ms| !ocioso(*ms, limites.subagente_travado_ms));
            if let Some(ms) = sub {
                (SituacaoLog::Ativo, ms.max(ultima))
            } else if ocioso(ultima, limites.turno_ocioso_ms) {
                (SituacaoLog::Parado, ultima)
            } else {
                (SituacaoLog::Ativo, ultima)
            }
        }
    };

    AtividadeLog {
        nota: nota.to_string(),
        tipo: Some(tipo),
        situacao,
        ultima_atividade_ms: Some(ultima_atividade_ms),
    }
}

/// Lê o cabeçalho da nota no cofre e avalia a atividade. `nota` é o caminho relativo ao cofre,
/// com ou sem `.md`.
pub fn avaliar_log(
    cofre: &Path,
    nota: &str,
    agora: u64,
    limites: LimitesAtividade,
) -> AtividadeLog {
    let relativo = nota.trim().replace('\\', "/");
    if relativo.is_empty()
        || relativo.starts_with('/')
        || relativo.split('/').any(|parte| parte == "..")
        || relativo.contains(':')
    {
        return indisponivel(nota, None);
    }
    let com_ext = if relativo.ends_with(".md") {
        relativo
    } else {
        format!("{relativo}.md")
    };
    let Ok(arquivo) = fs::File::open(cofre.join(&com_ext)) else {
        return indisponivel(nota, None);
    };
    let mut texto = String::new();
    {
        use std::io::Read;
        let mut bytes = Vec::new();
        if arquivo
            .take(LIMITE_CABECALHO_BYTES)
            .read_to_end(&mut bytes)
            .is_err()
        {
            return indisponivel(nota, None);
        }
        texto.push_str(&String::from_utf8_lossy(&bytes));
    }
    avaliar_log_texto(nota, &texto, agora, limites)
}

#[cfg(test)]
mod testes {
    use super::*;
    use std::fs;
    use tempfile::TempDir;

    const AGORA: u64 = 10_000_000_000_000;

    fn nota_sessao(jsonl: &Path) -> String {
        format!(
            "---\ntags:\n  - log\n  - claude\n  - sessao/ativo\nsessao: local_abc\nStatus da Sessão: Ativo\njsonl_caminho: \"{}\"\n---\n# Sessão\n",
            jsonl.to_string_lossy().replace('\\', "/")
        )
    }

    fn nota_subagente(jsonl: &Path) -> String {
        format!(
            "---\ntags:\n  - log\n  - claude\n  - subagente\n  - sessao/ativo\nsessao: agent-xyz\nStatus da Sessão: Ativo\nsessao_pai: \"pai-1\"\njsonl_caminho: \"{}\"\n---\n# Sub\n",
            jsonl.to_string_lossy().replace('\\', "/")
        )
    }

    /// Os arquivos de teste têm o mtime de agora; o relógio da avaliação é relativo a ele.
    fn agora_apos(caminho: &Path, depois_ms: u64) -> u64 {
        mtime_ms(caminho).unwrap() + depois_ms
    }

    #[test]
    fn cabecalho_le_tags_em_lista_e_campos() {
        let cab = ler_cabecalho(&nota_subagente(Path::new("C:/a/b/agent-xyz.jsonl"))).unwrap();
        assert!(cab.subagente);
        assert_eq!(cab.sessao.as_deref(), Some("agent-xyz"));
        assert_eq!(cab.sessao_pai.as_deref(), Some("pai-1"));
        assert_eq!(cab.jsonl_caminho.as_deref(), Some("C:/a/b/agent-xyz.jsonl"));
    }

    #[test]
    fn cabecalho_de_sessao_comum_nao_e_subagente() {
        let cab = ler_cabecalho(&nota_sessao(Path::new("C:/a/pai-1.jsonl"))).unwrap();
        assert!(!cab.subagente);
        assert_eq!(cab.sessao_pai, None);
    }

    #[test]
    fn cabecalho_sem_frontmatter_e_none() {
        assert!(ler_cabecalho("# So texto\n").is_none());
    }

    #[test]
    fn subagente_sem_finished_e_recente_esta_ativo() {
        let dir = TempDir::new().unwrap();
        let jsonl = dir.path().join("pai-1/subagents/agent-xyz.jsonl");
        fs::create_dir_all(jsonl.parent().unwrap()).unwrap();
        fs::write(&jsonl, "{}\n").unwrap();
        fs::write(
            jsonl.with_file_name("agent-xyz.meta.json"),
            "{\"agentType\":\"x\"}",
        )
        .unwrap();
        let r = avaliar_log_texto(
            "n",
            &nota_subagente(&jsonl),
            agora_apos(&jsonl, 5_000),
            LimitesAtividade::default(),
        );
        assert_eq!(r.situacao, SituacaoLog::Ativo);
        assert_eq!(r.tipo, Some(TipoLog::Subagente));
    }

    #[test]
    fn subagente_com_finished_esta_finalizado() {
        let dir = TempDir::new().unwrap();
        let jsonl = dir.path().join("pai-1/subagents/agent-xyz.jsonl");
        fs::create_dir_all(jsonl.parent().unwrap()).unwrap();
        fs::write(&jsonl, "{}\n").unwrap();
        fs::write(
            jsonl.with_file_name("agent-xyz.meta.json"),
            "{\"finished\":true}",
        )
        .unwrap();
        let r = avaliar_log_texto(
            "n",
            &nota_subagente(&jsonl),
            agora_apos(&jsonl, 1_000),
            LimitesAtividade::default(),
        );
        assert_eq!(r.situacao, SituacaoLog::Finalizado);
    }

    #[test]
    fn subagente_sem_escrita_ha_muito_tempo_esta_parado() {
        let dir = TempDir::new().unwrap();
        let jsonl = dir.path().join("pai-1/subagents/agent-xyz.jsonl");
        fs::create_dir_all(jsonl.parent().unwrap()).unwrap();
        fs::write(&jsonl, "{}\n").unwrap();
        let limites = LimitesAtividade::default();
        let r = avaliar_log_texto(
            "n",
            &nota_subagente(&jsonl),
            agora_apos(&jsonl, limites.subagente_travado_ms + 1),
            limites,
        );
        assert_eq!(r.situacao, SituacaoLog::Parado);
    }

    #[test]
    fn sessao_com_subagente_rodando_esta_ativa_mesmo_ociosa() {
        let dir = TempDir::new().unwrap();
        let pai = dir.path().join("pai-1.jsonl");
        fs::write(&pai, "{}\n").unwrap();
        let sub = dir.path().join("pai-1/subagents/agent-a.jsonl");
        fs::create_dir_all(sub.parent().unwrap()).unwrap();
        fs::write(&sub, "{}\n").unwrap();
        let limites = LimitesAtividade::default();
        // A sessão está ociosa há mais que o turno, mas o subagente escreveu agora há pouco.
        let agora = agora_apos(&pai, limites.turno_ocioso_ms + 30_000);
        let r = avaliar_log_texto("n", &nota_sessao(&pai), agora, limites);
        assert_eq!(r.situacao, SituacaoLog::Ativo);
        assert_eq!(r.tipo, Some(TipoLog::Sessao));
    }

    #[test]
    fn sessao_so_com_subagentes_terminados_e_ociosa_esta_parada() {
        let dir = TempDir::new().unwrap();
        let pai = dir.path().join("pai-1.jsonl");
        fs::write(&pai, "{}\n").unwrap();
        let sub = dir.path().join("pai-1/subagents/agent-a.jsonl");
        fs::create_dir_all(sub.parent().unwrap()).unwrap();
        fs::write(&sub, "{}\n").unwrap();
        fs::write(
            sub.with_file_name("agent-a.meta.json"),
            "{\"finished\":true}",
        )
        .unwrap();
        let limites = LimitesAtividade::default();
        let agora = agora_apos(&pai, limites.turno_ocioso_ms + 1);
        let r = avaliar_log_texto("n", &nota_sessao(&pai), agora, limites);
        assert_eq!(r.situacao, SituacaoLog::Parado);
    }

    #[test]
    fn sessao_com_turno_recente_esta_ativa() {
        let dir = TempDir::new().unwrap();
        let pai = dir.path().join("pai-1.jsonl");
        fs::write(&pai, "{}\n").unwrap();
        let r = avaliar_log_texto(
            "n",
            &nota_sessao(&pai),
            agora_apos(&pai, 10_000),
            LimitesAtividade::default(),
        );
        assert_eq!(r.situacao, SituacaoLog::Ativo);
    }

    #[test]
    fn sem_transcript_ou_sem_caminho_e_indisponivel() {
        let dir = TempDir::new().unwrap();
        let ausente = dir.path().join("nao-existe.jsonl");
        let r = avaliar_log_texto(
            "n",
            &nota_sessao(&ausente),
            AGORA,
            LimitesAtividade::default(),
        );
        assert_eq!(r.situacao, SituacaoLog::Indisponivel);

        let sem_caminho = "---\ntags:\n  - log\nsessao: local_x\n---\n";
        let r = avaliar_log_texto("n", sem_caminho, AGORA, LimitesAtividade::default());
        assert_eq!(r.situacao, SituacaoLog::Indisponivel);
    }

    #[test]
    fn avaliar_log_le_a_nota_do_cofre_e_barra_caminhos_perigosos() {
        let dir = TempDir::new().unwrap();
        let cofre = dir.path().join("cofre");
        fs::create_dir_all(cofre.join("Logs")).unwrap();
        let pai = dir.path().join("pai-1.jsonl");
        fs::write(&pai, "{}\n").unwrap();
        fs::write(cofre.join("Logs/Sessao.md"), nota_sessao(&pai)).unwrap();

        let agora = agora_apos(&pai, 5_000);
        let ok = avaliar_log(&cofre, "Logs/Sessao", agora, LimitesAtividade::default());
        assert_eq!(ok.situacao, SituacaoLog::Ativo);
        let com_ext = avaliar_log(&cofre, "Logs/Sessao.md", agora, LimitesAtividade::default());
        assert_eq!(com_ext.situacao, SituacaoLog::Ativo);

        for ruim in ["../fora", "/abs", "C:/x", "", "Logs/../../x"] {
            let r = avaliar_log(&cofre, ruim, agora, LimitesAtividade::default());
            assert_eq!(r.situacao, SituacaoLog::Indisponivel, "{ruim}");
        }
        let nao_existe = avaliar_log(&cofre, "Logs/Outra", agora, LimitesAtividade::default());
        assert_eq!(nao_existe.situacao, SituacaoLog::Indisponivel);
    }
}
