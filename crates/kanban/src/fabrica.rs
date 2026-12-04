//! Fábrica do módulo `ai-kanban` e alça compartilhada para a interface e comandos do app.

use std::sync::{Arc, PoisonError, RwLock};

use ai_ecosystem_core::erros::Resultado;
use ai_ecosystem_core::nativos::{ContextoModulo, FabricaModulo, ModuloNativo};
use serde_json::Value;

use crate::modulo::ModuloKanban;
use crate::MODULO;

/// Referência compartilhada ao [`ModuloKanban`] atualmente aberto pelo serviço do app.
#[derive(Default)]
pub struct AlcaKanban {
    atual: RwLock<Option<Arc<ModuloKanban>>>,
}

impl AlcaKanban {
    /// Cria uma nova alça vazia.
    pub fn nova() -> Arc<Self> {
        Arc::new(Self::default())
    }

    /// Armazena o módulo aberto na alça.
    pub(crate) fn guardar(&self, modulo: Arc<ModuloKanban>) {
        let mut guarda = self.atual.write().unwrap_or_else(PoisonError::into_inner);
        *guarda = Some(modulo);
    }

    /// Remove a referência ao módulo ao travar/fechar o app.
    pub fn limpar(&self) {
        let mut guarda = self.atual.write().unwrap_or_else(PoisonError::into_inner);
        *guarda = None;
    }

    /// Obtém o módulo aberto no momento, se houver.
    pub fn obter(&self) -> Option<Arc<ModuloKanban>> {
        self.atual
            .read()
            .unwrap_or_else(PoisonError::into_inner)
            .clone()
    }

    /// Lê o estado JSON atual do módulo, se estiver aberto.
    pub fn estado(&self) -> Option<Value> {
        self.obter().map(|m| m.estado())
    }
}

/// Fábrica que instancia [`ModuloKanban`] a cada destravar e atualiza [`AlcaKanban`].
pub struct FabricaKanban {
    pub alca: Arc<AlcaKanban>,
}

impl FabricaModulo for FabricaKanban {
    fn modulo(&self) -> &str {
        MODULO
    }

    fn abrir(&self, ctx: &ContextoModulo) -> Resultado<Arc<dyn ModuloNativo>> {
        let modulo = ModuloKanban::abrir(ctx)?;
        self.alca.guardar(Arc::clone(&modulo));
        Ok(modulo)
    }

    fn fechar(&self) {
        self.alca.limpar();
    }
}
