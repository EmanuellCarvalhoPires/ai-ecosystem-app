//! Hook de início de sessão (Claude Code, Antigravity, Grok Build e Codex): injeta o Snapshot
//! congelado da Memória curada (AIE-246, ADR 0032) em qualquer pasta de trabalho e, nas sessões
//! do cofre, sincroniza as skills e acrescenta a instrução de consultar os logs.
//! A injeção legada do perfil "Sobre mim" (até 30.000 caracteres) foi aposentada: o perfil agora
//! vive no `USER.md` da Memória curada. Só injeta contexto: qualquer erro termina sem ação.

use std::path::{Path, PathBuf};

use ai_ecosystem_aprendizado::snapshot;
use ai_ecosystem_core::config::Config;
use ai_ecosystem_scripts::skills;

use crate::protocolo::{
    decodificar_percentual, sem_barra_de_uri, AgenteHook, DecisaoHook, EntradaHook,
};

/// Instrução acrescentada ao contexto das sessões do cofre (AIE-58), igual nos agentes.
pub const INSTRUCAO_LOGS: &str = "Antes de responder, consulte os logs de conversa do cofre (`search` com a tag `log`, ou `Knowledge/Logs/`) e veja se há contexto útil sobre este assunto, projeto ou demanda. Use só o que for relevante e não repita o que já está no pedido.";

/// Como o Grok Build chama as tools do app (vai junto do contexto do início de sessão).
pub const INSTRUCAO_GROK: &str = "No Grok Build, as tools do AI Ecosystem (search, find, get_section, tools_run, code_search, kanban_* e as demais) são chamadas pela tool CallMcpTool, com server igual ao identificador do servidor ai-ecosystem (veja a pasta mcps do projeto) e tool_name igual ao nome da tool. Onde as instruções do cofre falam em ToolSearch ou em mcp__<servidor>__<tool>, use o CallMcpTool.";

/// Caminho local da pasta de trabalho (aceita `file:///` com `%3A`, como manda o Antigravity).
fn caminho_local(bruto: &str) -> Option<PathBuf> {
    let texto = bruto.trim();
    let sem_prefixo = match texto.get(..8) {
        Some(inicio) if inicio.eq_ignore_ascii_case("file:///") => {
            decodificar_percentual(&texto[8..])
        }
        _ => texto.to_string(),
    };
    let caminho = PathBuf::from(sem_barra_de_uri(&sem_prefixo));
    if caminho.as_os_str().is_empty() {
        return None;
    }
    if caminho.is_absolute() {
        Some(caminho)
    } else {
        Some(PathBuf::from(format!(
            "/{}",
            sem_prefixo.trim_start_matches('/')
        )))
        .filter(|p| p.is_absolute())
    }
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
    let diretorio = entrada
        .and_then(|e| e.cwd.as_deref())
        .and_then(caminho_local);
    // O hook do Claude Code fica no `settings.local.json` do cofre: ali vale sempre, como antes.
    let no_cofre = agente == AgenteHook::Claude
        || entrada.is_some_and(|e| e.esta_no_cofre(&config.pasta_cofre));

    let mut partes = Vec::new();
    if let Some(texto) =
        snapshot::texto_snapshot(&config.pasta_cofre, pasta_dados, diretorio.as_deref())
    {
        partes.push(texto);
    }
    if no_cofre {
        if config.scripts.skills_automaticas {
            // O resultado só interessa ao app; no início da sessão ele é ignorado.
            let _ = skills::sincronizar(&config.pasta_cofre, false);
        }
        partes.push(INSTRUCAO_LOGS.to_string());
    }
    if partes.is_empty() {
        return DecisaoHook::Liberar;
    }
    if agente == AgenteHook::Grok {
        partes.push(INSTRUCAO_GROK.to_string());
    }
    DecisaoHook::InjetarContexto(partes.join("\n\n"))
}
