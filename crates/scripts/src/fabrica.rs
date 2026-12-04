//! Fábrica do módulo `ai-ecosystem-scripts` e alça compartilhada para a interface e comandos do app.

use std::sync::{Arc, PoisonError, RwLock};

use ai_ecosystem_core::config::ConfigScripts;
use ai_ecosystem_core::erros::Resultado;
use ai_ecosystem_core::nativos::{ContextoModulo, FabricaModulo, ModuloNativo};
use serde_json::Value;

use crate::declarados::ScriptListado;
use crate::modulo::ModuloScripts;
use crate::skills::RelatorioSkills;
use crate::MODULO;

/// Referência compartilhada ao [`ModuloScripts`] atualmente aberto pelo serviço do app.
#[derive(Default)]
pub struct AlcaScripts {
    atual: RwLock<Option<Arc<ModuloScripts>>>,
}

impl AlcaScripts {
    /// Cria uma nova alça vazia.
    pub fn nova() -> Arc<Self> {
        Arc::new(Self::default())
    }

    /// Armazena o módulo aberto na alça.
    pub(crate) fn guardar(&self, modulo: Arc<ModuloScripts>) {
        let mut guarda = self.atual.write().unwrap_or_else(PoisonError::into_inner);
        *guarda = Some(modulo);
    }

    /// Remove a referência ao módulo (chamado ao travar/fechar o app).
    pub fn limpar(&self) {
        let mut guarda = self.atual.write().unwrap_or_else(PoisonError::into_inner);
        *guarda = None;
    }

    /// Obtém o módulo aberto no momento, se houver.
    pub fn obter(&self) -> Option<Arc<ModuloScripts>> {
        self.atual
            .read()
            .unwrap_or_else(PoisonError::into_inner)
            .clone()
    }

    /// Lê o estado JSON atual do módulo, se estiver aberto.
    pub fn estado(&self) -> Option<Value> {
        self.obter().map(|m| m.estado())
    }

    /// Executa uma sincronização imediata de skills no módulo aberto, ou devolve relatório vazio se fechado.
    pub fn sincronizar_agora(&self) -> RelatorioSkills {
        match self.obter() {
            Some(modulo) => modulo.sincronizar_agora(),
            None => RelatorioSkills::default(),
        }
    }

    /// Lista os scripts disponíveis no cofre pelo módulo aberto, ou devolve lista vazia se fechado.
    pub fn listar_scripts(&self) -> Vec<ScriptListado> {
        match self.obter() {
            Some(modulo) => modulo.listar_scripts(),
            None => Vec::new(),
        }
    }

    /// Devolve a configuração efetiva em uso pelo módulo aberto, se houver.
    pub fn configuracao_efetiva(&self) -> Option<ConfigScripts> {
        self.obter().map(|m| m.configuracao_efetiva())
    }
}

/// Fábrica que instancia [`ModuloScripts`] a cada destravar e atualiza [`AlcaScripts`].
pub struct FabricaScripts {
    pub alca: Arc<AlcaScripts>,
}

impl FabricaModulo for FabricaScripts {
    fn modulo(&self) -> &str {
        MODULO
    }

    fn abrir(&self, ctx: &ContextoModulo) -> Resultado<Arc<dyn ModuloNativo>> {
        let modulo = ModuloScripts::abrir(ctx)?;
        self.alca.guardar(Arc::clone(&modulo));
        Ok(modulo)
    }

    fn fechar(&self) {
        self.alca.limpar();
    }
}
