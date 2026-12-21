//! Remoções e exclusões propostas pelo Revisor em segundo plano que esperam a decisão do usuário
//! na fila de Aprovações (AIE-249). Ficam gravadas em `<pasta_revisor>\pendentes.json` (sobrevivem
//! a um reinício) com o **alvo travado**: o SHA-256 do texto-alvo no momento da proposta, conferido
//! de novo na aprovação. Se o alvo mudou, nada é aplicado.

use std::fs;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, PoisonError};

use ai_ecosystem_core::pastas::gravar_atomico;
use serde::{Deserialize, Serialize};

/// Arquivo das pendências.
pub const ARQUIVO_PENDENTES: &str = "pendentes.json";

/// Operação travada à espera de aprovação.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "tipo", rename_all = "snake_case")]
pub enum OperacaoPendente {
    /// `remove` (trecho) ou `patch` que apaga o trecho (`antigo` → vazio) na Memória curada.
    Memoria {
        /// `user`, `memory` ou `project`.
        escopo: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        repo: Option<String>,
        acao: String,
        trecho: String,
    },
    /// `remove_file` ou `archive` numa Skill aprendida.
    Skill {
        #[serde(default, skip_serializing_if = "Option::is_none")]
        repo: Option<String>,
        acao: String,
        nome: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        arquivo: Option<String>,
    },
}

/// Uma pendência do Revisor.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PendenteRevisor {
    /// Id do pedido na fila de Aprovações (`revisor-<uuid>`).
    pub id: String,
    pub criado_em: String,
    pub rodada: String,
    pub agente: String,
    pub sessao: String,
    /// Alvo legível (arquivo relativo ao cofre ou skill).
    pub alvo: String,
    pub resumo: String,
    #[serde(default)]
    pub motivo: String,
    /// SHA-256 do texto-alvo quando a proposta foi feita.
    pub hash_alvo: String,
    pub operacao: OperacaoPendente,
}

/// Lista persistente das pendências.
pub struct Pendentes {
    caminho: PathBuf,
    trava: Mutex<()>,
}

impl Pendentes {
    pub fn abrir(pasta_revisor: &Path) -> Self {
        Self {
            caminho: pasta_revisor.join(ARQUIVO_PENDENTES),
            trava: Mutex::new(()),
        }
    }

    fn ler(&self) -> Vec<PendenteRevisor> {
        fs::read(&self.caminho)
            .ok()
            .and_then(|b| serde_json::from_slice(&b).ok())
            .unwrap_or_default()
    }

    fn gravar(&self, lista: &[PendenteRevisor]) -> Result<(), String> {
        let bytes = serde_json::to_vec_pretty(lista).map_err(|e| e.to_string())?;
        gravar_atomico(&self.caminho, &bytes).map_err(|e| e.to_string())
    }

    /// Todas as pendências, na ordem em que chegaram.
    pub fn listar(&self) -> Vec<PendenteRevisor> {
        let _g = self.trava.lock().unwrap_or_else(PoisonError::into_inner);
        self.ler()
    }

    /// Acrescenta uma pendência.
    pub fn acrescentar(&self, pendente: PendenteRevisor) -> Result<(), String> {
        let _g = self.trava.lock().unwrap_or_else(PoisonError::into_inner);
        let mut lista = self.ler();
        lista.push(pendente);
        self.gravar(&lista)
    }

    /// Tira e devolve uma pendência (decidida).
    pub fn retirar(&self, id: &str) -> Option<PendenteRevisor> {
        let _g = self.trava.lock().unwrap_or_else(PoisonError::into_inner);
        let mut lista = self.ler();
        let pos = lista.iter().position(|p| p.id == id)?;
        let item = lista.remove(pos);
        self.gravar(&lista).ok()?;
        Some(item)
    }
}

#[cfg(test)]
mod testes {
    use super::*;

    fn pendente(id: &str) -> PendenteRevisor {
        PendenteRevisor {
            id: id.into(),
            criado_em: "2026-12-21T10:00:00.000Z".into(),
            rodada: "r".into(),
            agente: "claude".into(),
            sessao: "s".into(),
            alvo: "Knowledge/Memoria/MEMORY.md".into(),
            resumo: "remover".into(),
            motivo: String::new(),
            hash_alvo: "h".into(),
            operacao: OperacaoPendente::Memoria {
                escopo: "memory".into(),
                repo: None,
                acao: "remove".into(),
                trecho: "x".into(),
            },
        }
    }

    #[test]
    fn grava_lista_e_retira() {
        let dir = tempfile::tempdir().unwrap();
        let p = Pendentes::abrir(dir.path());
        p.acrescentar(pendente("a")).unwrap();
        p.acrescentar(pendente("b")).unwrap();
        let reaberto = Pendentes::abrir(dir.path());
        assert_eq!(reaberto.listar().len(), 2);
        assert_eq!(reaberto.retirar("a").unwrap().id, "a");
        assert!(reaberto.retirar("a").is_none());
        assert_eq!(p.listar().len(), 1);
    }
}
