//! Hook de configuração inicial (AIE-55): barra os pedidos num cofre sem o marcador de
//! "configurado" até a IA conduzir o questionário da skill `configurar-ai-ecosystem`.
//!
//! É a única exceção à regra "hooks só avisam" (ADR 0018). Fora do cofre, com o marcador, sem
//! configuração do app ou em qualquer erro, o hook libera (falha aberta).

use std::path::Path;

use ai_ecosystem_core::configuracao_inicial as ci;
use ai_ecosystem_core::pastas;

use crate::protocolo::{AgenteHook, DecisaoHook, EntradaHook};

/// Decide o evento de configuração inicial (`UserPromptSubmit` / `PreInvocation` / `beforeSubmitPrompt`).
pub fn decidir(entrada: &EntradaHook, pasta_cofre: &Path, exe_hook: &Path) -> DecisaoHook {
    decidir_em(
        entrada,
        pasta_cofre,
        &pastas::pasta_dados_leitura(),
        exe_hook,
    )
}

fn decidir_em(
    entrada: &EntradaHook,
    pasta_cofre: &Path,
    pasta_dados: &Path,
    exe_hook: &Path,
) -> DecisaoHook {
    if !entrada.esta_no_cofre(pasta_cofre) {
        return DecisaoHook::Liberar;
    }
    if ci::esta_configurado(pasta_cofre) {
        return crate::modulos::decidir(entrada, pasta_cofre, pasta_dados, exe_hook);
    }
    if !liberar(pasta_cofre, &entrada.prompt) {
        return DecisaoHook::Bloquear(ci::texto_bloqueio());
    }
    // O PreInvocation do Antigravity roda antes de cada chamada ao modelo; o lembrete vai só na
    // primeira do turno para não encher a conversa.
    if entrada.agente == AgenteHook::Antigravity && !entrada.primeira_invocacao() {
        return DecisaoHook::Liberar;
    }
    DecisaoHook::InjetarContexto(ci::texto_conduzir(pasta_cofre, exe_hook))
}

/// O pedido passa? Passa se o questionário já começou ou se o pedido é a configuração (e então
/// registra o início, para as respostas seguintes passarem).
fn liberar(pasta_cofre: &Path, prompt: &str) -> bool {
    if ci::em_andamento(pasta_cofre) {
        return true;
    }
    if !ci::pedido_de_configuracao(prompt) {
        return false;
    }
    // Se o andamento não puder ser gravado, o pedido passa mesmo assim (falha aberta).
    let _ = ci::iniciar_andamento(pasta_cofre);
    true
}

#[cfg(test)]
mod testes {
    use super::*;
    use crate::protocolo::{formatar_decisao, EventoHook};
    use serde_json::{json, Value};

    const EXE: &str = r"C:\app\ai-ecosystem-hook.exe";

    fn para_json(agente: AgenteHook, decisao: DecisaoHook) -> Option<Value> {
        formatar_decisao(agente, EventoHook::Configuracao, decisao)
            .map(|s| serde_json::from_str(&s).unwrap())
    }

    #[test]
    fn claude_barra_libera_com_pedido_e_depois_segue() {
        let cofre = tempfile::tempdir().unwrap();
        let c = cofre.path();
        let exe = Path::new(EXE);
        let entrada = |p: &str| {
            EntradaHook::de_json(
                AgenteHook::Claude,
                json!({"prompt": p, "cwd": c.display().to_string()}),
            )
        };
        let r = para_json(
            AgenteHook::Claude,
            decidir(&entrada("resume o ATL-437"), c, exe),
        )
        .unwrap();
        assert_eq!(r["decision"], "block");
        let r = para_json(
            AgenteHook::Claude,
            decidir(&entrada("configurar o AI Ecosystem"), c, exe),
        )
        .unwrap();
        assert!(r["hookSpecificOutput"]["additionalContext"]
            .as_str()
            .unwrap()
            .contains("configuracao concluir"));
        // Questionário em andamento: a resposta "1a" passa.
        let r = para_json(AgenteHook::Claude, decidir(&entrada("1a"), c, exe)).unwrap();
        assert!(r.get("decision").is_none());
        ci::marcar_configurado(c, "teste").unwrap();
        assert!(para_json(
            AgenteHook::Claude,
            decidir_em(&entrada("qualquer coisa"), c, c, exe)
        )
        .is_none());
    }

    #[test]
    fn claude_fora_do_cofre_libera() {
        let cofre = tempfile::tempdir().unwrap();
        let entrada = EntradaHook::de_json(
            AgenteHook::Claude,
            json!({"prompt": "oi", "cwd": r"C:\outra\pasta"}),
        );
        assert_eq!(
            decidir(&entrada, cofre.path(), Path::new(EXE)),
            DecisaoHook::Liberar
        );
    }

    #[test]
    fn grok_barra_com_mensagem_e_libera_com_contexto() {
        let cofre = tempfile::tempdir().unwrap();
        let c = cofre.path();
        let exe = Path::new(EXE);
        let raiz = format!("/{}", c.display().to_string().replace('\\', "/"));
        let entrada = |p: &str| {
            EntradaHook::de_json(
                AgenteHook::Grok,
                json!({"prompt": p, "workspace_roots": [raiz], "cursor_version": "3.32.25"}),
            )
        };
        let r = para_json(
            AgenteHook::Grok,
            decidir(&entrada("resume o ATL-437"), c, exe),
        )
        .unwrap();
        assert_eq!(r["continue"], false);
        assert!(r["user_message"].as_str().is_some());
        let r = para_json(
            AgenteHook::Grok,
            decidir(&entrada("configurar o AI Ecosystem"), c, exe),
        )
        .unwrap();
        assert_eq!(r["continue"], true);
        assert!(r["additional_context"]
            .as_str()
            .unwrap()
            .contains("configuracao concluir"));
        ci::marcar_configurado(c, "teste").unwrap();
        assert_eq!(decidir_em(&entrada("oi"), c, c, exe), DecisaoHook::Liberar);
        let fora = EntradaHook::de_json(
            AgenteHook::Grok,
            json!({"prompt": "oi", "workspace_roots": ["/c:/outra"]}),
        );
        assert_eq!(decidir(&fora, c, exe), DecisaoHook::Liberar);
    }

    #[test]
    fn antigravity_termina_ou_injeta() {
        let cofre = tempfile::tempdir().unwrap();
        let c = cofre.path();
        let exe = Path::new(EXE);
        let ws = c.display().to_string();
        let entrada = |valor: Value| EntradaHook::de_json(AgenteHook::Antigravity, valor);

        let r = para_json(
            AgenteHook::Antigravity,
            decidir(
                &entrada(json!({"workspacePaths": [ws], "lastUserInput": "oi"})),
                c,
                exe,
            ),
        )
        .unwrap();
        assert_eq!(r["terminationBehavior"], "terminate");
        assert!(r["injectSteps"][0]["errorMessage"]["userMessage"]
            .as_str()
            .is_some());

        let r = para_json(
            AgenteHook::Antigravity,
            decidir(
                &entrada(json!({"workspacePaths": [ws], "lastUserInput": "/configurar-ai-ecosystem", "invocationNum": 1})),
                c,
                exe,
            ),
        )
        .unwrap();
        assert!(r["injectSteps"][0]["systemMessage"]["systemMessage"]
            .as_str()
            .is_some());

        let r = para_json(
            AgenteHook::Antigravity,
            decidir(
                &entrada(
                    json!({"workspacePaths": [ws], "lastUserInput": "2b", "invocationNum": 4}),
                ),
                c,
                exe,
            ),
        )
        .unwrap();
        assert_eq!(r, json!({}));

        let fora = para_json(
            AgenteHook::Antigravity,
            decidir(&entrada(json!({"workspacePaths": [r"C:\x"]})), c, exe),
        )
        .unwrap();
        assert_eq!(fora, json!({}));
    }
}
