//! Fábrica do módulo `ai-ecosystem-aprendizado`: abre um [`ModuloAprendizado`] a cada destravar e
//! o guarda na [`AlcaAprendizado`] compartilhada com os comandos do app.

use std::path::PathBuf;
use std::sync::Arc;

use ai_ecosystem_core::erros::Resultado;
use ai_ecosystem_core::nativos::{ContextoModulo, FabricaModulo, ModuloNativo};
use ai_ecosystem_core::notificacoes::AlcaNotificacoes;

use crate::alca::AlcaAprendizado;
use crate::modulo::{ModuloAprendizado, OpcoesAbertura};
use crate::MODULO;

/// Fábrica do módulo Aprendizado.
pub struct FabricaAprendizado {
    pub alca: Arc<AlcaAprendizado>,
    /// Pasta pessoal dos agentes. `Some` (produção): o Recall episódico lê as sessões dela com a
    /// varredura em segundo plano ligada. `None`: sem fonte de sessões (testes).
    pub pasta_pessoal: Option<PathBuf>,
    /// Sino do app para os avisos do Revisor em segundo plano (AIE-249). `None`: sem avisos.
    pub notificacoes: Option<Arc<AlcaNotificacoes>>,
}

impl FabricaAprendizado {
    /// Fábrica de produção: pasta pessoal do usuário e varredura em segundo plano.
    pub fn padrao(alca: Arc<AlcaAprendizado>) -> Self {
        Self {
            alca,
            pasta_pessoal: Some(ai_ecosystem_core::integracao::pasta_pessoal()),
            notificacoes: None,
        }
    }

    /// Liga os avisos do Revisor em segundo plano ao sino do app.
    pub fn com_notificacoes(mut self, notificacoes: Arc<AlcaNotificacoes>) -> Self {
        self.notificacoes = Some(notificacoes);
        self
    }
}

impl FabricaModulo for FabricaAprendizado {
    fn modulo(&self) -> &str {
        MODULO
    }

    fn abrir(&self, ctx: &ContextoModulo) -> Resultado<Arc<dyn ModuloNativo>> {
        let modulo = ModuloAprendizado::abrir_com(
            ctx,
            OpcoesAbertura {
                pasta_pessoal: self.pasta_pessoal.clone(),
                segundo_plano: self.pasta_pessoal.is_some(),
                notificacoes: self.notificacoes.clone(),
                executor: None,
            },
        );
        self.alca.guardar(Arc::clone(&modulo));
        Ok(modulo)
    }

    fn fechar(&self) {
        self.alca.limpar();
    }
}
