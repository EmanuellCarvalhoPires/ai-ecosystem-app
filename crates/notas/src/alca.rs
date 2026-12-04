//! Alça compartilhada entre o módulo MCP e os comandos do app: propostas e índice de nomes.

use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

use crate::nomes::IndiceNomes;
use crate::propostas::Propostas;

/// Estado de notas compartilhado.
pub struct AlcaNotas {
    propostas: Arc<Propostas>,
    indice: Mutex<Option<(PathBuf, Arc<IndiceNomes>)>>,
}

impl AlcaNotas {
    pub fn nova() -> Arc<AlcaNotas> {
        Arc::new(AlcaNotas {
            propostas: Propostas::nova(),
            indice: Mutex::new(None),
        })
    }

    pub fn propostas(&self) -> Arc<Propostas> {
        self.propostas.clone()
    }

    /// Índice do cofre; o mesmo `Arc` enquanto o caminho do cofre não mudar.
    pub fn indice(&self, cofre: &Path) -> Arc<IndiceNomes> {
        let mut guarda = self.indice.lock().unwrap_or_else(|e| e.into_inner());
        if let Some((caminho, indice)) = guarda.as_ref() {
            if caminho == cofre {
                return indice.clone();
            }
        }
        let indice = Arc::new(IndiceNomes::novo(cofre.to_path_buf()));
        *guarda = Some((cofre.to_path_buf(), indice.clone()));
        indice
    }
}
