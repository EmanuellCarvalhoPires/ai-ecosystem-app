//! Hook de início de sessão (Claude Code, Antigravity e Grok Build): sincroniza as skills do
//! cofre e injeta o perfil "Sobre mim" e a instrução de consultar os logs como contexto.
//! Só injeta contexto: qualquer erro termina sem ação.

use std::path::Path;

use ai_ecosystem_core::config::Config;
use ai_ecosystem_scripts::{perfil, skills};

use crate::protocolo::{AgenteHook, DecisaoHook, EntradaHook};

/// Instrução acrescentada ao contexto de toda sessão (AIE-58), igual nos três agentes.
pub const INSTRUCAO_LOGS: &str = "Antes de responder, consulte os logs de conversa do cofre (`search` com a tag `log`, ou `Knowledge/Logs/`) e veja se há contexto útil sobre este assunto, projeto ou demanda. Use só o que for relevante e não repita o que já está no pedido.";

/// Como o Grok Build chama as tools do app (vai junto do contexto do início de sessão).
pub const INSTRUCAO_GROK: &str = "No Grok Build, as tools do AI Ecosystem (search, find, get_section, tools_run, code_search, kanban_* e as demais) são chamadas pela tool CallMcpTool, com server igual ao identificador do servidor ai-ecosystem (veja a pasta mcps do projeto) e tool_name igual ao nome da tool. Onde as instruções do cofre falam em ToolSearch ou em mcp__<servidor>__<tool>, use o CallMcpTool.";

/// Junta o perfil (se houver) e a instrução dos logs, que entra sempre.
fn compor_contexto(perfil: Option<String>) -> String {
    match perfil {
        Some(texto) => format!("{}\n\n{INSTRUCAO_LOGS}", texto.trim_end()),
        None => INSTRUCAO_LOGS.to_string(),
    }
}

/// Sincroniza as skills (se ligado) e monta o contexto: perfil (se ligado) mais a instrução dos logs.
fn preparar_com(config: &Config) -> String {
    if config.scripts.skills_automaticas {
        // O resultado só interessa ao app; no início da sessão ele é ignorado.
        let _ = skills::sincronizar(&config.pasta_cofre, false);
    }
    let texto_perfil = if config.scripts.perfil_ativo {
        let texto = perfil::montar_perfil(
            &config.pasta_cofre,
            &perfil::ConfigPerfil::from(&config.scripts),
        );
        Some(texto).filter(|t| !t.trim().is_empty())
    } else {
        None
    };
    compor_contexto(texto_perfil)
}

/// Decide o contexto inicial da sessão para qualquer agente.
pub fn executar(
    entrada: Option<&EntradaHook>,
    agente: AgenteHook,
    pasta_dados: &Path,
) -> DecisaoHook {
    let Ok(Some(config)) = Config::carregar(pasta_dados) else {
        return DecisaoHook::Liberar;
    };
    if agente != AgenteHook::Claude {
        let Some(entrada) = entrada else {
            return DecisaoHook::Liberar;
        };
        if !entrada.esta_no_cofre(&config.pasta_cofre) {
            return DecisaoHook::Liberar;
        }
    }
    let mut texto = preparar_com(&config);
    if agente == AgenteHook::Grok {
        texto = format!("{texto}\n\n{INSTRUCAO_GROK}");
    }
    DecisaoHook::InjetarContexto(texto)
}
