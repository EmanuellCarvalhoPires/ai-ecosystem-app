use crate::localizador::InfoSessaoJson;
use crate::transcript::EstadoTranscript;

/// Determina se uma sessão do Claude Code é não interativa (executada via SDK, `claude -p`, agendada, etc.).
///
/// Avalia nesta ordem:
/// 1. `sessao_json` com `tipo` informado diferente de `"interactive"` (sem diferenciar maiúsculas/minúsculas) → `true`;
/// 2. `entrypoint` começando com `"sdk"` (sem diferenciar maiúsculas/minúsculas, ex.: `"sdk-cli"`, `"SDK_RUNNER"`) → `true`;
/// 3. `turn_origin` igual a `"sdk"` ou `"scheduled"` (sem diferenciar maiúsculas/minúsculas) → `true`;
/// 4. `turn_origin` igual a `"human"` ou `entrypoint` igual a `"claude-desktop"` (sem diferenciar maiúsculas/minúsculas) → `false`
///    (sessão interativa do Claude Desktop, onde `promptSource: "sdk"` é apenas o canal IPC);
/// 5. `prompt_source` igual a `"sdk"` (sem diferenciar maiúsculas/minúsculas) → `true`;
/// 6. Caso contrário (na dúvida ou campos ausentes), é considerada interativa (`false`).
pub fn eh_nao_interativa(estado: &EstadoTranscript, sessao_json: Option<&InfoSessaoJson>) -> bool {
    if let Some(sj) = sessao_json {
        if let Some(ref tipo) = sj.tipo {
            if !tipo.eq_ignore_ascii_case("interactive") {
                return true;
            }
        }
    }

    if let Some(ref ep) = estado.entrypoint {
        if ep.to_ascii_lowercase().starts_with("sdk") {
            return true;
        }
    }

    if let Some(ref to) = estado.turn_origin {
        if to.eq_ignore_ascii_case("sdk") || to.eq_ignore_ascii_case("scheduled") {
            return true;
        }
        if to.eq_ignore_ascii_case("human") {
            return false;
        }
    }

    if let Some(ref ep) = estado.entrypoint {
        if ep.eq_ignore_ascii_case("claude-desktop") {
            return false;
        }
    }

    if let Some(ref ps) = estado.prompt_source {
        if ps.eq_ignore_ascii_case("sdk") {
            return true;
        }
    }

    false
}

/// Identifica o id da sessão pai em um fork de transcript.
///
/// Retorna o identificador imediatamente anterior a `proprio` na lista ordenada de `ids`,
/// somente se `proprio` estiver presente na lista em índice maior que 0.
pub fn pai_do_fork(ids: &[String], proprio: &str) -> Option<String> {
    let pos = ids.iter().position(|id| id == proprio)?;
    if pos > 0 {
        Some(ids[pos - 1].clone())
    } else {
        None
    }
}
