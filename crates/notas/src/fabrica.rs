//! Fábrica do módulo `ai-ecosystem-notas`: abre um [`ModuloNotas`] a cada destravar, sempre com a
//! mesma [`AlcaNotas`] compartilhada com os comandos do app.

use std::sync::Arc;

use ai_ecosystem_core::erros::Resultado;
use ai_ecosystem_core::nativos::{ContextoModulo, FabricaModulo, ModuloNativo};

use crate::alca::AlcaNotas;
use crate::modulo::ModuloNotas;
use crate::MODULO;

/// Fábrica que instancia [`ModuloNotas`] com a alça compartilhada.
pub struct FabricaNotas {
    pub alca: Arc<AlcaNotas>,
}

impl FabricaModulo for FabricaNotas {
    fn modulo(&self) -> &str {
        MODULO
    }

    fn abrir(&self, ctx: &ContextoModulo) -> Resultado<Arc<dyn ModuloNativo>> {
        Ok(ModuloNotas::abrir(ctx, Arc::clone(&self.alca)))
    }
}
