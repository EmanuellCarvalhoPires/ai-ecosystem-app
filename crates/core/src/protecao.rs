//! Proteção unificada do núcleo: guarda de arquivos sensíveis e redação de segredos.
//!
//! Centraliza em um módulo profundo as regras antes espalhadas entre `credenciais.rs`,
//! `redacao.rs`, `crates/index/src/protecao.rs`, `crates/logs/src/redator.rs` e
//! `crates/git/src/guardas.rs`.
//!
//! Ordem fixa da redação:
//! 1. Proteger placeholders (`{{secret:...}}`, `{{bearer:...}}`, `{{basic:...}}`, `{{...}}`)
//!    com sentinelas `\u{E000}` (sanitizando `\u{E000}` preexistentes para `\u{FFFD}`).
//! 2. Executar o redator de valores reais do cofre (`redator_valores`), se presente.
//! 3. Aplicar os padrões regex canônicos (apenas `regex` puro, sem `fancy_regex`).
//! 4. Restaurar os placeholders protegidos.

use std::path::{Component, Path};
use std::sync::{Arc, LazyLock};

use regex::{Captures, Regex};

/// Marca padrão que substitui segredos na busca, nos logs e no build.
pub const MARCA_REDIGIDO: &str = "[REDIGIDO]";

/// Função que recebe um texto e devolve o texto com os valores reais do cofre mascarados.
pub type Redator = Arc<dyn Fn(&str) -> String + Send + Sync>;

const SENTINELA: char = '\u{E000}';
const PADRAO_CONFIG_DIR: &str = ".obsidian";

// ---------------------------------------------------------------------------------------------
// Guarda canônica de arquivos sensíveis
// ---------------------------------------------------------------------------------------------

/// Pastas cujo conteúdo inteiro é tratado como sensível.
const PASTAS_SENSIVEIS: &[&str] = &[
    ".ssh",
    ".gnupg",
    ".aws",
    ".azure",
    ".kube",
    ".docker",
    ".password-store",
];

/// Nomes exatos de arquivos sensíveis (comparação sem diferenciar maiúsculas).
const NOMES_SENSIVEIS: &[&str] = &[
    ".env",
    "segredos.enc",
    "credentials",
    "credentials.json",
    "credentials.xml",
    ".netrc",
    "_netrc",
    ".npmrc",
    ".pypirc",
    ".git-credentials",
    ".pgpass",
    "id_rsa",
    "id_dsa",
    "id_ecdsa",
    "id_ed25519",
    "known_hosts",
    "authorized_keys",
    "auth.conf",
    "secrets.json",
    "secrets.yaml",
    "secrets.yml",
    "token.json",
    "keystore.jks",
    "wallet.dat",
    "login data",
    "cookies",
    ".deploy-target",
];

/// Extensões de chaves, certificados e cofres de senha.
const EXTENSOES_SENSIVEIS: &[&str] = &[
    "pem", "key", "pfx", "p12", "ppk", "kdbx", "kdb", "keystore", "jks", "asc", "gpg", "pgp",
    "ovpn", "p8", "der", "crt", "cer", "enc",
];

fn nome_arquivo_sensivel(nome: &str) -> bool {
    if NOMES_SENSIVEIS.contains(&nome) {
        return true;
    }
    nome.starts_with(".env")
        || nome.starts_with("id_rsa")
        || nome.starts_with("id_ed25519")
        || nome.starts_with("id_ecdsa")
        || nome.starts_with("id_dsa")
        || nome.starts_with(".credentials")
}

/// Verdadeiro quando `caminho` aponta para (ou está dentro de) um arquivo sensível.
pub fn eh_sensivel(caminho: &Path) -> bool {
    for parte in caminho.components() {
        if let Component::Normal(nome) = parte {
            let nome = nome.to_string_lossy().to_lowercase();
            if PASTAS_SENSIVEIS.contains(&nome.as_str()) {
                return true;
            }
        }
    }
    let Some(nome) = caminho
        .file_name()
        .map(|n| n.to_string_lossy().to_lowercase())
    else {
        return false;
    };
    if nome_arquivo_sensivel(&nome) {
        return true;
    }
    if let Some(ext) = caminho.extension() {
        let ext = ext.to_string_lossy().to_lowercase();
        if EXTENSOES_SENSIVEIS.contains(&ext.as_str()) {
            return true;
        }
    }
    false
}

/// Versão em texto de [`eh_sensivel`], normalizando barras `\` para `/`.
pub fn eh_sensivel_texto(caminho: &str) -> bool {
    eh_sensivel(Path::new(&caminho.replace('\\', "/")))
}

fn regex_dados_plugin(config_dir: &str) -> Regex {
    let normal = config_dir.replace('\\', "/");
    let aparado = normal.trim_matches('/').to_lowercase();
    let escapado = if aparado.is_empty() {
        regex::escape(PADRAO_CONFIG_DIR)
    } else {
        regex::escape(&aparado)
    };
    Regex::new(&format!(r"(^|/){escapado}/plugins/[^/]+/data\.json$")).expect("regex data.json")
}

static RE_DADOS_PLUGIN_PADRAO: LazyLock<Regex> =
    LazyLock::new(|| regex_dados_plugin(PADRAO_CONFIG_DIR));

/// Verdadeiro para arquivos sensíveis no cofre: todas as regras de [`eh_sensivel_texto`]
/// mais `<config_dir>/plugins/*/data.json` e `.obsidian/plugins/*/data.json`.
/// `data.json` fora de `plugins/` não é bloqueado.
pub fn eh_caminho_sensivel_no_cofre(caminho: &str, config_dir: &str) -> bool {
    if eh_sensivel_texto(caminho) {
        return true;
    }
    let normal = caminho.replace('\\', "/").to_lowercase();
    if RE_DADOS_PLUGIN_PADRAO.is_match(&normal) {
        return true;
    }
    let cfg_norm = config_dir
        .replace('\\', "/")
        .trim_matches('/')
        .to_lowercase();
    if !cfg_norm.is_empty() && cfg_norm != PADRAO_CONFIG_DIR {
        return regex_dados_plugin(&cfg_norm).is_match(&normal);
    }
    false
}

// ---------------------------------------------------------------------------------------------
// Redação canônica de segredos (regex puro)
// ---------------------------------------------------------------------------------------------

static RE_PLACEHOLDER: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"\{\{\s*[A-Za-z][\w.-]*\s*:[^{}]*\}\}|\{\{[A-Za-z][\w.-]+\}\}")
        .expect("regex placeholder valida")
});

static RE_SENTINELA: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"\x{E000}([0-9]+)\x{E000}").expect("regex sentinela valida"));

static RE_BEARER: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r#"(?i)((?-u:\b)Bearer\s+)([^\s"',;}{]{4,})"#).expect("regex bearer valida")
});

static RE_BASIC: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(?i)((?-u:\b)Basic\s+)([A-Za-z0-9._~+/=-]{8,})").expect("regex basic valida")
});

static RE_PARAMETRO: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(
        r#"(?i)(^|[^A-Za-z0-9_-])((?:access_token|refresh_token|id_token|token|api_key|apikey|key|secret|password|client_secret|signature|sig)=)([^\s&"'<>#;]+)"#,
    )
    .expect("regex parametro valida")
});

static RE_PARAMETRO_AUTH: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r#"(?i)([?&]auth=)([^\s&"'<>#;]+)"#).expect("regex parametro auth valida")
});

static RE_CAMPO_JSON: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r#""([A-Za-z0-9_\-. ]{1,64})"(\s*:\s*)"((?:[^"\\]|\\.)*)""#)
        .expect("regex json valida")
});

static RE_CHAVE_SENSIVEL: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(
        r"(?i)password|passwd|secret|token|api[_-]?key|authorization|private[_-]?key|credential",
    )
    .expect("regex chave sensivel valida")
});

static RE_CHAVE_NAO_SENSIVEL: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(
        r"(?i)(?:_|-)(?:type|url|endpoint|count|limit)$|^(?:max|total|input|output|prompt|completion)[_-]?tokens?$",
    )
    .expect("regex chave nao sensivel valida")
});

static RE_CONTAGEM_TOKENS: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(
        r"(?i)tokens(?:$|[_.\-])|max[_.\-]?tokens?|tokens?[_.\-]?(?:count|limit|usage|total)|num[_.\-]?tokens?",
    )
    .expect("regex contagem tokens valida")
});

static RE_TOKENS_CONHECIDOS: LazyLock<Vec<Regex>> = LazyLock::new(|| {
    let r = |p: &str| Regex::new(p).expect("regex token valido");
    vec![
        // Chave privada PEM (inclui chaves truncadas sem linha END)
        r(r"(?s)-----BEGIN [A-Z0-9 ]*PRIVATE KEY-----.*?(?:-----END [A-Z0-9 ]*PRIVATE KEY-----|$)"),
        // JWT
        r(r"(?-u:\b)eyJ[A-Za-z0-9_-]{5,}\.eyJ[A-Za-z0-9_-]{5,}\.[A-Za-z0-9_-]*"),
        // GitHub
        r(r"(?-u:\b)gh[pousr]_[A-Za-z0-9_]{20,}(?-u:\b)"),
        r(r"(?-u:\b)github_pat_[A-Za-z0-9_]{20,}(?-u:\b)"),
        // Slack
        r(r"(?-u:\b)xox[abposr]-[A-Za-z0-9-]{10,}(?-u:\b)"),
        // Anthropic e OpenAI
        r(r"(?-u:\b)sk-ant-[A-Za-z0-9_-]{10,}(?-u:\b)"),
        r(r"(?-u:\b)sk-[A-Za-z0-9_-]{16,}(?-u:\b)"),
        // AWS
        r(r"(?-u:\b)(?:AKIA|ASIA)[0-9A-Z]{16}(?-u:\b)"),
        // Atlassian
        r(r"(?-u:\b)ATATT[A-Za-z0-9_=+/-]{20,}"),
        // Prefixos do ecossistema
        r(r"(?-u:\b)(?:evc|aie|eco)_[A-Za-z0-9_-]{8,}(?-u:\b)"),
    ]
});

/// Token de bot do Telegram em regex puro (8-12 dígitos, dois-pontos e 30+ chars de token),
/// preservando o prefixo não-numérico anterior (como espaço ou `bot`).
static RE_TELEGRAM: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(^|\D)([0-9]{8,12}:[A-Za-z0-9_-]{30,})").expect("regex telegram")
});

const TERMOS_SENSIVEIS_PAR: &str = r"senha|password|passwd|passphrase|pwd|secret|segredo|token|api[_.-]?key|access[_.-]?key|private[_.-]?key|credential|credencial|authorization|cookie";

static RE_PAR_SENSIVEL: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(&format!(
        r#"(?i)(?P<chave>[A-Za-z0-9_.\-]*(?:{TERMOS_SENSIVEIS_PAR})[A-Za-z0-9_.\-]*)(?P<sep>["']?\s*[=:]\s*)(?P<valor>"[^"\r\n]*"|'[^'\r\n]*'|[^\s,;&"'<>()\[\]{{}}]+)"#
    ))
    .expect("regex par sensivel valida")
});

fn contem_sentinela(s: &str) -> bool {
    s.contains(SENTINELA)
}

fn ja_redigido(val: &str, marca: &str) -> bool {
    val.is_empty()
        || contem_sentinela(val)
        || val == marca
        || val.starts_with(marca)
        || val == MARCA_REDIGIDO
        || val.starts_with(MARCA_REDIGIDO)
        || val == "[REDACTED]"
        || val == "***"
}

fn e_chave_sensivel(chave: &str) -> bool {
    RE_CHAVE_SENSIVEL.is_match(chave)
        && !RE_CHAVE_NAO_SENSIVEL.is_match(chave)
        && !RE_CONTAGEM_TOKENS.is_match(chave)
}

fn parece_basic_token(token: &str) -> bool {
    let tem_digito_ou_igual = token.chars().any(|c| c.is_ascii_digit() || c == '=');
    let tem_minuscula = token.chars().any(|c| c.is_ascii_lowercase());
    let tem_maiuscula = token.chars().any(|c| c.is_ascii_uppercase());
    tem_digito_ou_igual || (tem_minuscula && tem_maiuscula)
}

fn proteger_placeholders(texto: &str) -> (String, Vec<String>) {
    let limpo = if texto.contains(SENTINELA) {
        texto.replace(SENTINELA, "\u{FFFD}")
    } else {
        texto.to_string()
    };
    let mut guardados: Vec<String> = Vec::new();
    let protegido = RE_PLACEHOLDER
        .replace_all(&limpo, |c: &Captures| -> String {
            let idx = guardados.len();
            guardados.push(c[0].to_string());
            format!("{SENTINELA}{idx}{SENTINELA}")
        })
        .into_owned();
    (protegido, guardados)
}

fn restaurar_placeholders(texto: String, guardados: &[String]) -> String {
    if guardados.is_empty() {
        return texto;
    }
    RE_SENTINELA
        .replace_all(&texto, |c: &Captures| -> String {
            c[1].parse::<usize>()
                .ok()
                .and_then(|i| guardados.get(i))
                .cloned()
                .unwrap_or_default()
        })
        .into_owned()
}

/// Redige segredos substituindo por [`MARCA_REDIGIDO`] (`[REDIGIDO]`).
/// Se `redator_valores` for fornecido, mascara os valores reais do cofre antes das regexes,
/// sempre preservando placeholders `{{...}}`. Idempotente.
pub fn redigir(texto: &str, redator_valores: Option<&Redator>) -> String {
    redigir_com_marca(texto, MARCA_REDIGIDO, redator_valores)
}

/// Como [`redigir`], usando uma marca de substituição parametrizável (ex.: `"[SEGREDO]"`).
pub fn redigir_com_marca(texto: &str, marca: &str, redator_valores: Option<&Redator>) -> String {
    if texto.is_empty() {
        return String::new();
    }

    // 1. Proteger placeholders {{...}} antes de qualquer substituição
    let (mut saida, guardados) = proteger_placeholders(texto);

    // 2. Redigir valores reais do cofre enquanto placeholders estão protegidos
    if let Some(redator) = redator_valores {
        saida = redator(&saida);
    }

    // 3a. Bearer
    saida = RE_BEARER
        .replace_all(&saida, |c: &Captures| -> String {
            if ja_redigido(&c[2], marca) {
                c[0].to_string()
            } else {
                format!("{}{marca}", &c[1])
            }
        })
        .into_owned();

    // 3b. Basic (evita falsos positivos em texto comum como "Basic secrettoken")
    saida = RE_BASIC
        .replace_all(&saida, |c: &Captures| -> String {
            let token = &c[2];
            if ja_redigido(token, marca) || !parece_basic_token(token) {
                c[0].to_string()
            } else {
                format!("{}{marca}", &c[1])
            }
        })
        .into_owned();

    // 3c. Parâmetros sensíveis em URLs e linhas chave=valor
    saida = RE_PARAMETRO
        .replace_all(&saida, |c: &Captures| -> String {
            if ja_redigido(&c[3], marca) {
                c[0].to_string()
            } else {
                format!("{}{}{marca}", &c[1], &c[2])
            }
        })
        .into_owned();

    saida = RE_PARAMETRO_AUTH
        .replace_all(&saida, |c: &Captures| -> String {
            if ja_redigido(&c[2], marca) {
                c[0].to_string()
            } else {
                format!("{}{marca}", &c[1])
            }
        })
        .into_owned();

    // 3d. Campos JSON sensíveis
    saida = RE_CAMPO_JSON
        .replace_all(&saida, |c: &Captures| -> String {
            let key = &c[1];
            let sep = &c[2];
            let val = &c[3];
            if e_chave_sensivel(key) && !ja_redigido(val, marca) {
                format!("\"{key}\"{sep}\"{marca}\"")
            } else {
                c[0].to_string()
            }
        })
        .into_owned();

    // 3e. Formatos de tokens conhecidos (PEM, JWT, GitHub, Slack, OpenAI/Anthropic, AWS, Atlassian, ecossistema)
    for re in RE_TOKENS_CONHECIDOS.iter() {
        if re.is_match(&saida) {
            saida = re.replace_all(&saida, marca).into_owned();
        }
    }

    // 3f. Token do Telegram (regex puro)
    saida = RE_TELEGRAM
        .replace_all(&saida, |c: &Captures| -> String {
            format!("{}{marca}", &c[1])
        })
        .into_owned();

    // 4. Restaurar placeholders protegidos
    restaurar_placeholders(saida, &guardados)
}

/// Esconde segredos conhecidos, valores do cofre e pares `CHAVE=valor` / `chave: valor`,
/// pulando chaves de contagem de tokens (`input_tokens`, `max_tokens`), placeholders `{{...}}`
/// e valores já mascarados. Substitui por [`MARCA_REDIGIDO`].
pub fn mascarar(texto: &str, redator_valores: Option<&Redator>) -> String {
    mascarar_com_marca(texto, MARCA_REDIGIDO, redator_valores)
}

/// Como [`mascarar`], usando uma marca de substituição parametrizável.
pub fn mascarar_com_marca(texto: &str, marca: &str, redator_valores: Option<&Redator>) -> String {
    let base = redigir_com_marca(texto, marca, redator_valores);
    if base.is_empty() {
        return String::new();
    }
    RE_PAR_SENSIVEL
        .replace_all(&base, |c: &Captures| -> String {
            let valor = &c["valor"];
            let inicio = c.get(0).map_or(0, |m| m.start());
            if base[..inicio].trim_end().ends_with("{{") {
                return c[0].to_string();
            }
            if c["sep"].trim_end().ends_with(':') && valor.starts_with(':') {
                return c[0].to_string();
            }
            let sem_aspas = valor.trim_matches(|x| x == '"' || x == '\'');
            if RE_CONTAGEM_TOKENS.is_match(&c["chave"])
                || ja_redigido(sem_aspas, marca)
                || sem_aspas.contains("{{")
                || sem_aspas.eq_ignore_ascii_case("bearer")
                || sem_aspas.eq_ignore_ascii_case("basic")
            {
                c[0].to_string()
            } else if valor.starts_with('"') {
                format!("{}{}\"{marca}\"", &c["chave"], &c["sep"])
            } else if valor.starts_with('\'') {
                format!("{}{}'{marca}'", &c["chave"], &c["sep"])
            } else {
                format!("{}{}{marca}", &c["chave"], &c["sep"])
            }
        })
        .into_owned()
}

#[cfg(test)]
mod testes {
    use super::*;

    fn falso_sk() -> String {
        format!("sk-ant-{}", "A".repeat(30))
    }

    fn falso_gh() -> String {
        format!("ghp_{}", "B".repeat(30))
    }

    fn falso_bearer() -> String {
        format!("Bearer {}", "C".repeat(30))
    }

    #[test]
    fn guarda_bloqueia_pastas_nomes_prefixos_extensoes_e_plugins_data_json() {
        for c in [
            "C:/proj/.env",
            "C:/proj/.env.local",
            "pasta/.env.production",
            "C:/Users/x/.ssh/config",
            "C:/Users/x/.ssh/id_rsa",
            "C:/Users/x/.gnupg/pubring.kbx",
            "C:/Users/x/.aws/credentials",
            "C:/Users/x/.azure/accessTokens.json",
            "C:/Users/x/.kube/config",
            "C:/Users/x/.docker/config.json",
            "C:/Users/x/.password-store/banco.gpg",
            "C:/Users/x/AppData/Roaming/AI Ecosystem/segredos.enc",
            "C:\\Users\\x\\.claude\\.credentials.json",
            "C:/Users/x/.credentials",
            ".netrc",
            "_netrc",
            ".npmrc",
            ".pypirc",
            ".git-credentials",
            ".pgpass",
            "id_rsa",
            "id_rsa.pub",
            "id_ed25519.pub",
            "id_ecdsa",
            "id_dsa",
            "known_hosts",
            "authorized_keys",
            "auth.conf",
            "secrets.json",
            "secrets.yaml",
            "secrets.yml",
            "token.json",
            "keystore.jks",
            "wallet.dat",
            "Login Data",
            "Cookies",
            ".deploy-target",
            "chave.pem",
            "priv.key",
            "certs/cliente.pfx",
            "certs/cliente.p12",
            "chave.ppk",
            "Senhas.kdbx",
            "velho.kdb",
            "app.keystore",
            "assinatura.asc",
            "segredo.gpg",
            "segredo.pgp",
            "vpn.ovpn",
            "chave.p8",
            "cert.der",
            "cert.crt",
            "cert.cer",
            "cofre.enc",
            ".obsidian/plugins/ai-x/data.json",
            "C:/Cofre/.obsidian/plugins/ai-x/data.json",
        ] {
            assert!(
                eh_caminho_sensivel_no_cofre(c, ".obsidian"),
                "deveria bloquear: {c}"
            );
        }
    }

    #[test]
    fn guarda_libera_arquivos_comuns_e_data_json_fora_de_plugins() {
        for c in [
            "data.json",
            "dados/data.json",
            "src/data.json",
            "Projetos/ambiente.md",
            "Notas/env.md",
            "src/envio.ts",
            "src/main.rs",
            "dados/id_clientes.csv",
            "Projetos/chaves e fechaduras.md",
            "docs/credenciais.md",
            ".obsidian/plugins/ai-x/manifest.json",
            "README.md",
        ] {
            assert!(
                !eh_caminho_sensivel_no_cofre(c, ".obsidian"),
                "não deveria bloquear: {c}"
            );
        }
        assert!(eh_caminho_sensivel_no_cofre(
            "cfg/plugins/p/data.json",
            "cfg"
        ));
        assert!(!eh_caminho_sensivel_no_cofre("cfg/data.json", "cfg"));
    }

    #[test]
    fn ordem_protege_placeholders_chama_valores_do_cofre_antes_das_regexes() {
        // Se o valor real do cofre for um segredo curto ou apareça colado a texto,
        // o redator do cofre roda antes das regexes, enquanto {{...}} está protegido.
        let redator: Redator = Arc::new(|t: &str| {
            // Mesmo se um redator tentasse mexer em "TOKEN", o placeholder já virou sentinela.
            t.replace("TOKEN", "VAZOU_PLACEHOLDER")
                .replace("segredo_cofre_123", "***")
        });
        let entrada = format!(
            "cofre=segredo_cofre_123 local={} placeholder={{{{secret:TOKEN}}}}",
            falso_sk()
        );
        let saida = redigir(&entrada, Some(&redator));
        assert_eq!(
            saida,
            "cofre=*** local=[REDIGIDO] placeholder={{secret:TOKEN}}"
        );
    }

    #[test]
    fn redigir_com_marca_personalizada_e_idempotente() {
        let entrada = format!(
            "a {} b {} c {} d ?token=abc123&auth=xyz e {{\"password\":\"x1\"}} f\npassword=zzz",
            falso_sk(),
            falso_gh(),
            falso_bearer()
        );
        let primeira = redigir_com_marca(&entrada, "[SEGREDO]", None);
        assert!(primeira.contains("a [SEGREDO] b [SEGREDO] c Bearer [SEGREDO]"));
        assert!(primeira.contains("?token=[SEGREDO]&auth=[SEGREDO]"));
        assert!(primeira.contains("\"password\":\"[SEGREDO]\""));
        assert!(primeira.contains("password=[SEGREDO]"));
        assert_eq!(redigir_com_marca(&primeira, "[SEGREDO]", None), primeira);
    }

    #[test]
    fn redige_telegram_em_regex_puro_e_demais_tokens_conhecidos() {
        let telegram_texto = "Token bot 123456789:abcdefghijklmnopqrstuvwxyz012345678 pronto";
        assert_eq!(redigir(telegram_texto, None), "Token bot [REDIGIDO] pronto");

        let telegram_url =
            "https://api.telegram.org/bot123456789:abcdefghijklmnopqrstuvwxyz012345678/getMe";
        assert_eq!(
            redigir(telegram_url, None),
            "https://api.telegram.org/bot[REDIGIDO]/getMe"
        );

        let tokens = [
            "ghp_1234567890abcdefghijklmnopqrstuvwx",
            "github_pat_1234567890abcdefghijklmnopqrstuvwx",
            "xoxb-1234567890-abcdefghij",
            "sk-ant-api03-1234567890abcdefghijklmnopqrstuvwx",
            "sk-proj-1234567890abcdefghijklmnop",
            "AKIA1234567890ABCDEF",
            "ASIA1234567890ABCDEF",
            "ATATT1234567890abcdefghijklmnopqrstuvwx",
            "evc_1234567890abcdef",
            "aie_1234567890abcdef",
            "eco_1234567890abcdef1234567890abcdef",
            "eyJhbGciOiJIUzI1NiJ9.eyJzdWIiOiJmYWxzbyJ9.assinatura123",
            "-----BEGIN RSA PRIVATE KEY-----\nMIIEowIBAAKCAQEA\n-----END RSA PRIVATE KEY-----",
        ];
        for t in tokens {
            assert_eq!(redigir(t, None), MARCA_REDIGIDO, "token: {t}");
        }
    }

    #[test]
    fn mascarar_cobre_pares_sensiveis_pula_contagens_placeholders_e_ja_mascarados() {
        assert_eq!(mascarar("SENHA=hunter2", None), "SENHA=[REDIGIDO]");
        assert_eq!(
            mascarar("api_key: \"segredo99\"", None),
            "api_key: \"[REDIGIDO]\""
        );
        assert_eq!(mascarar("input_tokens: 120", None), "input_tokens: 120");
        assert_eq!(mascarar("max_tokens=500", None), "max_tokens=500");
        assert_eq!(
            mascarar("token={{secret:GITHUB_TOKEN}}", None),
            "token={{secret:GITHUB_TOKEN}}"
        );
        assert_eq!(
            mascarar("password=\"{{secret:PASS}}\"", None),
            "password=\"{{secret:PASS}}\""
        );
        assert_eq!(
            mascarar("use token::novo() no código", None),
            "use token::novo() no código"
        );
        let ja = mascarar("SENHA=[REDIGIDO]", None);
        assert_eq!(ja, "SENHA=[REDIGIDO]");
        assert_eq!(
            mascarar("Authorization: Basic secrettoken", None),
            "Authorization: Basic secrettoken"
        );
        assert_eq!(
            mascarar("Authorization: Basic dXN1YXJpbzpzZW5oYQ==", None),
            "Authorization: Basic [REDIGIDO]"
        );
    }

    #[test]
    fn sanitiza_sentinela_preexistente_e_eh_idempotente() {
        let com_sentinela = "texto \u{E000}0\u{E000} e {{secret:X}} e sk-ant-AAAAAAAAAAAA";
        let uma = redigir(com_sentinela, None);
        assert!(uma.contains('\u{FFFD}'));
        assert!(uma.contains("{{secret:X}}"));
        assert!(uma.contains("[REDIGIDO]"));
        assert_eq!(redigir(&uma, None), uma);
    }
}
