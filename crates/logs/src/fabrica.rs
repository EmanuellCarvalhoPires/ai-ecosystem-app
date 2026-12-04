//! Fábrica do módulo `ai-log-manager` e alça compartilhada para a interface e comandos do app.

use std::path::PathBuf;
use std::sync::{Arc, RwLock};

use ai_ecosystem_core::erros::Resultado;
use ai_ecosystem_core::nativos::{ContextoModulo, FabricaModulo, ModuloNativo};
use serde_json::Value;

use crate::modulo::ModuloLogs;
use crate::motor::RelatorioReconciliacao;
use crate::MODULO;

/// Referência compartilhada ao [`ModuloLogs`] atualmente aberto pelo serviço do app.
#[derive(Default)]
pub struct AlcaLogs {
    atual: RwLock<Option<Arc<ModuloLogs>>>,
}

impl AlcaLogs {
    /// Cria uma nova alça vazia.
    pub fn nova() -> Arc<Self> {
        Arc::new(Self::default())
    }

    /// Armazena o módulo aberto na alça.
    pub(crate) fn guardar(&self, modulo: Arc<ModuloLogs>) {
        let mut guarda = self
            .atual
            .write()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        *guarda = Some(modulo);
    }

    /// Remove a referência ao módulo (chamado ao travar/fechar o app).
    pub fn limpar(&self) {
        let mut guarda = self
            .atual
            .write()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        *guarda = None;
    }

    /// Obtém o módulo aberto no momento, se houver.
    pub fn obter(&self) -> Option<Arc<ModuloLogs>> {
        self.atual
            .read()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .clone()
    }

    /// Lê o estado JSON atual do módulo, se estiver aberto.
    pub fn estado(&self) -> Option<Value> {
        self.obter().map(|m| m.estado())
    }

    /// Solicita uma reconciliação imediata ao módulo aberto, ou devolve relatório vazio se fechado.
    pub fn reconciliar_agora(&self, forcar: bool) -> RelatorioReconciliacao {
        match self.obter() {
            Some(modulo) => modulo.reconciliar_agora(forcar),
            None => RelatorioReconciliacao::default(),
        }
    }
}

/// Fábrica que instancia [`ModuloLogs`] a cada destravar e atualiza [`AlcaLogs`].
pub struct FabricaLogs {
    pub alca: Arc<AlcaLogs>,
}

impl FabricaLogs {
    /// Abre o módulo usando uma pasta pessoal específica e o registra na alça (útil em testes).
    pub fn abrir_com_pessoal(
        &self,
        ctx: &ContextoModulo,
        pasta_pessoal: PathBuf,
    ) -> Resultado<Arc<ModuloLogs>> {
        let modulo = ModuloLogs::abrir_com_pessoal(ctx, pasta_pessoal)?;
        self.alca.guardar(Arc::clone(&modulo));
        Ok(modulo)
    }
}

impl FabricaModulo for FabricaLogs {
    fn modulo(&self) -> &str {
        MODULO
    }

    fn abrir(&self, ctx: &ContextoModulo) -> Resultado<Arc<dyn ModuloNativo>> {
        let modulo = ModuloLogs::abrir(ctx)?;
        self.alca.guardar(Arc::clone(&modulo));
        Ok(modulo)
    }

    fn fechar(&self) {
        self.alca.limpar();
    }
}
