//! Redação e mascaramento de segredos para notas de log.
//!
//! Preserva marcadores de segredos no formato `{{secret:NOME}}`, `{{basic:NOME}}` e `{{bearer:NOME}}`,
//! mascarando tokens, credenciais e chaves privadas por `[REDACTED]`.

use fancy_regex::Regex as FancyRegex;
use regex::{Captures, Regex};
use std::sync::LazyLock;

/// Máscara padrão aplicada a segredos identificados.
pub const MASCARA_REDIGIDA: &str = "[REDACTED]";

const SENTINELA: &str = "\u{E000}";

static RE_PLACEHOLDER: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"\{\{\s*[A-Za-z][\w-]*\s*:[^{}]*\}\}").expect("regex valida"));

static RE_APENAS_SENTINELAS: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"^(?:\u{E000}\d+\u{E000})+$").expect("regex valida"));

static RE_CHAVE_SENSIVEL: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(
        r"(?i)password|passwd|secret|token|api[_-]?key|authorization|private[_-]?key|credential",
    )
    .expect("regex valida")
});

static RE_CHAVE_NAO_SENSIVEL: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(?i)(?:_|-)(?:type|url|endpoint|count|limit)$|^(?:max|total|input|output|prompt|completion)[_-]?tokens?$")
        .expect("regex valida")
});

static RE_BEARER: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(?i)\b(Bearer|Basic)(\s+)([A-Za-z0-9._~+/=-]{8,})").expect("regex valida")
});

static RE_PARAMETRO: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r#"(?i)(^|[^A-Za-z0-9_-])((?:access_token|refresh_token|id_token|token|api_key|apikey|key|secret|password|client_secret|signature|sig))=([^\s&"'<>#;]+)"#)
        .expect("regex valida")
});

static RE_CAMPO_JSON: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r#""([A-Za-z0-9_\-. ]{1,64})"(\s*:\s*)"((?:[^"\\]|\\.)*)""#).expect("regex valida")
});

static RE_TOKENS_CONHECIDOS: LazyLock<Vec<Regex>> = LazyLock::new(|| {
    vec![
        // Chave privada PEM
        Regex::new(
            r"(?s)-----BEGIN [A-Z ]*PRIVATE KEY-----.*?(?:-----END [A-Z ]*PRIVATE KEY-----|$)",
        )
        .expect("regex valida"),
        // JWT
        Regex::new(r"\beyJ[A-Za-z0-9_-]{5,}\.eyJ[A-Za-z0-9_-]{5,}\.[A-Za-z0-9_-]*")
            .expect("regex valida"),
        // GitHub
        Regex::new(r"\bgh[pousr]_[A-Za-z0-9]{20,}").expect("regex valida"),
        Regex::new(r"\bgithub_pat_[A-Za-z0-9_]{20,}").expect("regex valida"),
        // Slack
        Regex::new(r"\bxox[abposr]-[A-Za-z0-9-]{10,}").expect("regex valida"),
        // OpenAI / Anthropic
        Regex::new(r"\bsk-[A-Za-z0-9_-]{16,}").expect("regex valida"),
        // AWS
        Regex::new(r"\bAKIA[0-9A-Z]{16}\b").expect("regex valida"),
        // Atlassian
        Regex::new(r"\bATATT[A-Za-z0-9_=+/-]{20,}").expect("regex valida"),
        // Prefixos do ecossistema
        Regex::new(r"\bevc_[0-9a-fA-F]{8,}").expect("regex valida"),
        Regex::new(r"\baie_[0-9a-fA-F]{8,}").expect("regex valida"),
        Regex::new(r"\beco_[0-9a-fA-F]{8,}").expect("regex valida"),
    ]
});

static RE_TELEGRAM: LazyLock<FancyRegex> = LazyLock::new(|| {
    FancyRegex::new(r"(^|\D)(\d{8,10}:[A-Za-z0-9_-]{35})(?![A-Za-z0-9_-])").expect("regex valida")
});

static RE_RESTAURAR: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"\u{E000}(\d+)\u{E000}").expect("regex valida"));

fn e_chave_sensivel(chave: &str) -> bool {
    RE_CHAVE_SENSIVEL.is_match(chave) && !RE_CHAVE_NAO_SENSIVEL.is_match(chave)
}

fn apenas_sentinelas(s: &str) -> bool {
    RE_APENAS_SENTINELAS.is_match(s)
}

/// Redige segredos do texto, primeiro chamando o redator externo do núcleo
/// e depois aplicando os padrões internos do ecossistema.
pub fn redigir(texto: &str) -> String {
    if texto.is_empty() {
        return String::new();
    }

    // 1. Redator externo (se registrado no núcleo)
    let base = ai_ecosystem_core::redacao::redigir_externo(texto);

    // 2. Proteger sentinelas preexistentes e extrair placeholders
    let mut placeholders: Vec<String> = Vec::new();
    let sem_sentinelas = base.replace('\u{E000}', "\u{FFFD}");

    let mut com_sentinelas = RE_PLACEHOLDER
        .replace_all(&sem_sentinelas, |caps: &Captures| {
            let m = &caps[0];
            let idx = placeholders.len();
            placeholders.push(m.to_string());
            format!("{SENTINELA}{idx}{SENTINELA}")
        })
        .into_owned();

    // 3. Mascarar Bearer e Basic
    com_sentinelas = RE_BEARER
        .replace_all(&com_sentinelas, |caps: &Captures| {
            let scheme = &caps[1];
            let space = &caps[2];
            let token = &caps[3];

            if scheme.eq_ignore_ascii_case("basic") {
                let tem_digito_ou_igual = token.chars().any(|c| c.is_ascii_digit() || c == '=');
                let tem_minuscula = token.chars().any(|c| c.is_ascii_lowercase());
                let tem_maiuscula = token.chars().any(|c| c.is_ascii_uppercase());
                let tem_mistura = tem_minuscula && tem_maiuscula;

                if !tem_digito_ou_igual && !tem_mistura {
                    return caps[0].to_string();
                }
            }

            format!("{scheme}{space}{MASCARA_REDIGIDA}")
        })
        .into_owned();

    // 4. Mascarar parâmetros sensíveis em URLs e queries
    com_sentinelas = RE_PARAMETRO
        .replace_all(&com_sentinelas, |caps: &Captures| {
            let pre = &caps[1];
            let name = &caps[2];
            let val = &caps[3];

            if apenas_sentinelas(val) || val == MASCARA_REDIGIDA {
                caps[0].to_string()
            } else {
                format!("{pre}{name}={MASCARA_REDIGIDA}")
            }
        })
        .into_owned();

    // 5. Mascarar campos JSON sensíveis
    com_sentinelas = RE_CAMPO_JSON
        .replace_all(&com_sentinelas, |caps: &Captures| {
            let key = &caps[1];
            let sep = &caps[2];
            let val = &caps[3];

            if e_chave_sensivel(key) && !apenas_sentinelas(val) && val != MASCARA_REDIGIDA {
                format!("\"{key}\"{sep}\"{MASCARA_REDIGIDA}\"")
            } else {
                caps[0].to_string()
            }
        })
        .into_owned();

    // 6. Mascarar formatos de tokens conhecidos
    for re in RE_TOKENS_CONHECIDOS.iter() {
        if re.is_match(&com_sentinelas) {
            com_sentinelas = re
                .replace_all(&com_sentinelas, MASCARA_REDIGIDA)
                .into_owned();
        }
    }

    // 7. Mascarar tokens do Telegram (com lookahead negativo via fancy_regex)
    let telegram_res = RE_TELEGRAM.replace_all(&com_sentinelas, |caps: &fancy_regex::Captures| {
        let pre = caps.get(1).map_or("", |m| m.as_str());
        format!("{pre}{MASCARA_REDIGIDA}")
    });
    let final_com_sentinelas = telegram_res.into_owned();

    // 8. Restaurar placeholders
    RE_RESTAURAR
        .replace_all(&final_com_sentinelas, |caps: &Captures| {
            let idx_str = &caps[1];
            if let Ok(idx) = idx_str.parse::<usize>() {
                if let Some(original) = placeholders.get(idx) {
                    return original.clone();
                }
            }
            String::new()
        })
        .into_owned()
}

const TERMOS_SENSIVEIS_PAR: &str = r"senha|password|passwd|passphrase|pwd|secret|segredo|token|api[_.-]?key|access[_.-]?key|private[_.-]?key|credential|credencial|authorization|cookie";

static RE_PAR_SENSIVEL: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(&format!(
        r#"(?i)(?P<chave>[A-Za-z0-9_.\-]*(?:{TERMOS_SENSIVEIS_PAR})[A-Za-z0-9_.\-]*)(?P<sep>["']?\s*[=:]\s*)(?P<valor>"[^"\r\n]*"|'[^'\r\n]*'|[^\s,;&"'<>()\[\]{{}}]+)"#
    ))
    .expect("regex valida")
});

static RE_CONTAGEM_TOKENS: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(
        r"(?i)tokens(?:$|[_.\-])|max[_.\-]?tokens?|tokens?[_.\-]?(?:count|limit|usage|total)",
    )
    .expect("regex valida")
});

/// Esconde segredos (tokens, Bearer, JSON sensível e pares `CHAVE=valor` / `chave: valor`).
pub fn mascarar(texto: &str) -> String {
    let base = redigir(texto);
    RE_PAR_SENSIVEL
        .replace_all(&base, |c: &Captures| {
            let valor = &c["valor"];
            let inicio = c.get(0).map_or(0, |m| m.start());
            if base[..inicio].trim_end().ends_with("{{") {
                return c[0].to_string();
            }
            let sem_aspas = valor.trim_matches(|x| x == '"' || x == '\'');
            if RE_CONTAGEM_TOKENS.is_match(&c["chave"])
                || sem_aspas == MASCARA_REDIGIDA
                || sem_aspas.is_empty()
                || sem_aspas.eq_ignore_ascii_case("bearer")
                || sem_aspas.eq_ignore_ascii_case("basic")
            {
                c[0].to_string()
            } else if valor.starts_with('"') {
                format!("{}{}\"{MASCARA_REDIGIDA}\"", &c["chave"], &c["sep"])
            } else {
                format!("{}{}{MASCARA_REDIGIDA}", &c["chave"], &c["sep"])
            }
        })
        .into_owned()
}
