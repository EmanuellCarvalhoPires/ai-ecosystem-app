//! Telemetria de uso e proveniência de uma Skill aprendida, num arquivo sidecar `.usage.json` ao
//! lado do `SKILL.md` canônico (nunca no frontmatter e nunca copiado para os espelhos).

use std::fs;
use std::path::Path;

use ai_ecosystem_core::pastas::gravar_atomico;
use serde::{Deserialize, Serialize};

use crate::erros::{ErroAprendizado, Resultado};

/// Nome do arquivo sidecar.
pub const ARQUIVO_USO: &str = ".usage.json";
/// Estado de uma skill em uso.
pub const ESTADO_ATIVA: &str = "ativa";
/// Estado de uma skill sem atividade recente, marcada pelo Curador (AIE-251).
pub const ESTADO_OBSOLETA: &str = "obsoleta";
/// Estado de uma skill arquivada em `.archive/`.
pub const ESTADO_ARQUIVADA: &str = "arquivada";
/// Proveniência: criada pelo agente (Revisor em segundo plano, Curador ou `skill_manage` por
/// iniciativa do agente). Só estas (e as adotadas) ficam sob a curadoria automática.
pub const PROVENIENCIA_AGENTE: &str = "agent";
/// Proveniência: criada a pedido do usuário pela skill `/learn`.
pub const PROVENIENCIA_LEARN: &str = "learn";
/// Proveniência: skill manual (sem marca de geração do app ou sem telemetria de criação).
pub const PROVENIENCIA_MANUAL: &str = "manual";

/// Normaliza o estado gravado: aceita o vocabulário antigo em inglês (`active`, `stale`,
/// `archived`, gravado antes do AIE-251) e o canônico em português.
pub fn normalizar_estado(estado: &str) -> &'static str {
    match estado.trim().to_lowercase().as_str() {
        "obsoleta" | "stale" => ESTADO_OBSOLETA,
        "arquivada" | "archived" => ESTADO_ARQUIVADA,
        _ => ESTADO_ATIVA,
    }
}

/// Normaliza a proveniência pedida (`agent`, `learn` ou `manual`).
pub fn normalizar_proveniencia(texto: &str) -> Option<&'static str> {
    match texto.trim().to_lowercase().as_str() {
        "agent" | "agente" => Some(PROVENIENCIA_AGENTE),
        "learn" => Some(PROVENIENCIA_LEARN),
        "manual" => Some(PROVENIENCIA_MANUAL),
        _ => None,
    }
}

/// Conteúdo do `.usage.json`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Telemetria {
    /// Usos observados nos transcripts (Recall episódico).
    pub use_count: u64,
    /// Leituras pela tool `skill_manage` (`read`).
    pub view_count: u64,
    /// Mutações pela tool `skill_manage`.
    pub patch_count: u64,
    /// Última atividade (RFC 3339).
    pub last_activity_at: Option<String>,
    /// Quem criou (agente, `usuario`...).
    pub created_by: Option<String>,
    pub created_at: Option<String>,
    /// `ativa`, `obsoleta` ou `arquivada` (os valores antigos em inglês são aceitos na leitura).
    pub state: String,
    /// Fixada: o Curador não arquiva.
    pub pinned: bool,
    /// Travada: `skill_manage` não altera.
    pub locked: bool,
    /// `agent`, `learn` ou `manual` (AIE-251). Ausente: deduzida de `created_by`.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub provenance: Option<String>,
    /// Adotada pelo usuário para a curadoria (RFC 3339).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub adopted_at: Option<String>,
    /// De onde a skill manual adotada veio (agente ou pasta).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub adopted_from: Option<String>,
    /// Quando o Curador marcou a skill como obsoleta.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub stale_since: Option<String>,
    /// Quando a skill foi arquivada.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub archived_at: Option<String>,
    /// Skill guarda-chuva que absorveu esta (consolidação da Fase 2 do Curador).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub absorbed_into: Option<String>,
    /// Quando a skill foi restaurada do arquivo morto.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub restored_at: Option<String>,
}

impl Default for Telemetria {
    fn default() -> Self {
        Self {
            use_count: 0,
            view_count: 0,
            patch_count: 0,
            last_activity_at: None,
            created_by: None,
            created_at: None,
            state: ESTADO_ATIVA.to_string(),
            pinned: false,
            locked: false,
            provenance: None,
            adopted_at: None,
            adopted_from: None,
            stale_since: None,
            archived_at: None,
            absorbed_into: None,
            restored_at: None,
        }
    }
}

/// Momento atual em RFC 3339.
pub fn agora() -> String {
    chrono::Utc::now().to_rfc3339_opts(chrono::SecondsFormat::Secs, true)
}

fn ler_momento(texto: Option<&str>) -> Option<chrono::DateTime<chrono::Utc>> {
    texto
        .and_then(|t| chrono::DateTime::parse_from_rfc3339(t).ok())
        .map(|d| d.with_timezone(&chrono::Utc))
}

impl Telemetria {
    /// Proveniência efetiva. Sem `provenance` gravada (skills anteriores ao AIE-251): `revisor`
    /// ou `curador` em `created_by` = `agent`; outro agente = `learn` (caminho conservador: não
    /// entra na curadoria automática); sem `created_by` = `manual`.
    pub fn proveniencia(&self) -> &'static str {
        if let Some(p) = self.provenance.as_deref().and_then(normalizar_proveniencia) {
            return p;
        }
        match self.created_by.as_deref().map(str::trim) {
            Some("revisor") | Some("curador") => PROVENIENCIA_AGENTE,
            Some(c) if !c.is_empty() => PROVENIENCIA_LEARN,
            _ => PROVENIENCIA_MANUAL,
        }
    }

    /// Fica sob a curadoria automática (Fase 1) e pode ser consolidada (Fase 2): criada pelo
    /// agente ou adotada explicitamente pelo usuário.
    pub fn curada(&self) -> bool {
        self.proveniencia() == PROVENIENCIA_AGENTE || self.adopted_at.is_some()
    }

    /// Momento mais recente entre atividade, criação, adoção e restauração.
    pub fn referencia_atividade(&self) -> Option<chrono::DateTime<chrono::Utc>> {
        [
            self.last_activity_at.as_deref(),
            self.created_at.as_deref(),
            self.adopted_at.as_deref(),
            self.restored_at.as_deref(),
        ]
        .into_iter()
        .filter_map(|m| ler_momento(m))
        .max()
    }

    /// Momento de nascimento para a carência (criação, adoção ou restauração mais recente).
    pub fn nascimento(&self) -> Option<chrono::DateTime<chrono::Utc>> {
        [
            self.created_at.as_deref(),
            self.adopted_at.as_deref(),
            self.restored_at.as_deref(),
        ]
        .into_iter()
        .filter_map(|m| ler_momento(m))
        .max()
    }

    /// Registra atividade agora.
    pub fn tocar(&mut self) {
        self.last_activity_at = Some(agora());
    }

    /// Considera um momento de atividade (fica o mais recente).
    pub fn considerar_atividade(&mut self, momento: &str) -> bool {
        let mais_novo = match &self.last_activity_at {
            Some(atual) => {
                let a = chrono::DateTime::parse_from_rfc3339(atual).ok();
                let b = chrono::DateTime::parse_from_rfc3339(momento).ok();
                matches!((a, b), (Some(a), Some(b)) if b > a) || (a.is_none() && b.is_some())
            }
            None => true,
        };
        if mais_novo {
            self.last_activity_at = Some(momento.to_string());
        }
        mais_novo
    }
}

/// Lê a telemetria da pasta da skill (ausente ou inválida vira o padrão), com o estado
/// normalizado para o vocabulário canônico.
pub fn ler(pasta_skill: &Path) -> Telemetria {
    let mut t: Telemetria = fs::read_to_string(pasta_skill.join(ARQUIVO_USO))
        .ok()
        .and_then(|t| serde_json::from_str(&t).ok())
        .unwrap_or_default();
    t.state = normalizar_estado(&t.state).to_string();
    t
}

/// Bytes atuais do `.usage.json` (para o Registro de mutações).
pub fn bytes(pasta_skill: &Path) -> Option<Vec<u8>> {
    fs::read(pasta_skill.join(ARQUIVO_USO)).ok()
}

/// Grava a telemetria de forma atômica.
pub fn gravar(pasta_skill: &Path, telemetria: &Telemetria) -> Resultado<()> {
    let caminho = pasta_skill.join(ARQUIVO_USO);
    let json = serde_json::to_vec_pretty(telemetria)
        .map_err(|e| ErroAprendizado::Invalido(format!("telemetria inválida: {e}")))?;
    gravar_atomico(&caminho, &json).map_err(|e| ErroAprendizado::do_nucleo(&caminho, e))
}

#[cfg(test)]
mod testes {
    use super::*;

    #[test]
    fn ida_e_volta_e_padrao() {
        let dir = tempfile::tempdir().unwrap();
        assert_eq!(ler(dir.path()), Telemetria::default());
        let mut t = Telemetria {
            use_count: 3,
            created_by: Some("Codex".into()),
            ..Telemetria::default()
        };
        t.tocar();
        gravar(dir.path(), &t).unwrap();
        assert_eq!(ler(dir.path()), t);
    }

    #[test]
    fn estados_antigos_sao_aceitos_na_leitura() {
        let dir = tempfile::tempdir().unwrap();
        fs::write(
            dir.path().join(ARQUIVO_USO),
            r#"{"state": "archived", "created_by": "revisor"}"#,
        )
        .unwrap();
        let t = ler(dir.path());
        assert_eq!(t.state, ESTADO_ARQUIVADA);
        assert_eq!(t.proveniencia(), PROVENIENCIA_AGENTE);
        assert_eq!(normalizar_estado("stale"), ESTADO_OBSOLETA);
        assert_eq!(normalizar_estado("active"), ESTADO_ATIVA);
        assert_eq!(normalizar_estado("obsoleta"), ESTADO_OBSOLETA);
    }

    #[test]
    fn proveniencia_e_curadoria() {
        let mut t = Telemetria::default();
        assert_eq!(t.proveniencia(), PROVENIENCIA_MANUAL);
        assert!(!t.curada());
        t.created_by = Some("Claude Code".into());
        assert_eq!(t.proveniencia(), PROVENIENCIA_LEARN);
        t.provenance = Some("agent".into());
        assert!(t.curada());
        t.provenance = Some("manual".into());
        assert!(!t.curada());
        t.adopted_at = Some(agora());
        assert!(t.curada());
    }

    #[test]
    fn atividade_fica_a_mais_recente() {
        let mut t = Telemetria::default();
        assert!(t.considerar_atividade("2026-12-01T00:00:00Z"));
        assert!(!t.considerar_atividade("2026-11-01T00:00:00Z"));
        assert!(t.considerar_atividade("2026-12-02T00:00:00Z"));
        assert_eq!(t.last_activity_at.as_deref(), Some("2026-12-02T00:00:00Z"));
    }
}
