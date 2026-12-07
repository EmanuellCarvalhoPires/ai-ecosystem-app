//! Entrevista dos módulos opcionais depois que o cofre já foi configurado (ADR 0028).

use std::path::Path;

use ai_ecosystem_core::configuracao_modulos as cm;

use crate::protocolo::{DecisaoHook, EntradaHook};

/// Decide o próximo passo da entrevista de módulo pendente para qualquer agente.
pub fn decidir(entrada: &EntradaHook, cofre: &Path, pasta_dados: &Path, exe: &Path) -> DecisaoHook {
    let Some(pendencia) = cm::primeira_pendencia(pasta_dados, cofre) else {
        return DecisaoHook::Liberar;
    };
    if liberar(pasta_dados, cofre, &pendencia, &entrada.prompt) {
        DecisaoHook::InjetarContexto(cm::texto_conduzir(&pendencia, exe))
    } else {
        DecisaoHook::Bloquear(cm::texto_bloqueio(&pendencia))
    }
}

fn liberar(
    pasta_dados: &Path,
    cofre: &Path,
    pendencia: &cm::PendenciaModulo,
    prompt: &str,
) -> bool {
    if cm::caminho_andamento(cofre, &pendencia.id).is_file() {
        return true;
    }
    let modulo = ai_ecosystem_core::modulos_opcionais::listar(pasta_dados, Some(cofre))
        .ok()
        .and_then(|lista| lista.into_iter().find(|item| item.id == pendencia.id));
    let Some(modulo) = modulo else {
        return true;
    };
    if !cm::pedido_da_entrevista(prompt, &modulo) {
        return false;
    }
    let _ = cm::iniciar_andamento(cofre, &pendencia.id);
    true
}
