//! Alça compartilhada entre o serviço (MCP) e os comandos do app: o [`ModuloAprendizado`] aberto.

use std::sync::{Arc, PoisonError, RwLock};

use crate::modulo::ModuloAprendizado;

/// Referência ao módulo Aprendizado aberto no momento.
#[derive(Default)]
pub struct AlcaAprendizado {
    atual: RwLock<Option<Arc<ModuloAprendizado>>>,
}

impl AlcaAprendizado {
    /// Alça vazia, criada antes da abertura do serviço.
    pub fn nova() -> Arc<Self> {
        Arc::new(Self::default())
    }

    pub(crate) fn guardar(&self, modulo: Arc<ModuloAprendizado>) {
        *self.atual.write().unwrap_or_else(PoisonError::into_inner) = Some(modulo);
    }

    /// Solta o módulo (ao travar ou encerrar o app).
    pub fn limpar(&self) {
        *self.atual.write().unwrap_or_else(PoisonError::into_inner) = None;
    }

    /// Módulo aberto, se houver.
    pub fn obter(&self) -> Option<Arc<ModuloAprendizado>> {
        self.atual
            .read()
            .unwrap_or_else(PoisonError::into_inner)
            .clone()
    }
}
