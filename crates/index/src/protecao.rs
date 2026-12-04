//! Arquivos bloqueados e redação de segredos (porte de protecao.ts).
//! Aplica as regras locais e, em seguida, o redator externo registrado no núcleo (M3).

use std::sync::OnceLock;

use regex::{Captures, Regex};
use serde_json::{Map, Value};

/// Marca que substitui qualquer segredo encontrado.
pub const MARCA_REDIGIDO: &str = "[REDIGIDO]";

const PADRAO_CONFIG_DIR: &str = ".obsidian";
const SENTINELA: char = '\u{E000}';
const CAMPOS_TEXTO: [&str; 5] = ["conteudo", "trecho", "secao_trecho", "valor", "corpo"];

fn re_id_ssh() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    RE.get_or_init(|| Regex::new(r"^id_(rsa|dsa|ecdsa|ed25519)(\.pub)?$").expect("regex id ssh"))
}

fn re_extensoes_chave() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    RE.get_or_init(|| Regex::new(r"(?i)\.(pem|key|pfx|p12|kdbx)$").expect("regex chaves"))
}

/// Regex do data.json de plugins dentro da pasta de configuração informada.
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

fn re_dados_plugin_padrao() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    RE.get_or_init(|| regex_dados_plugin(PADRAO_CONFIG_DIR))
}

/// Verdadeiro para arquivos de credencial, chave e configuração que nenhuma tool pode ler ou listar.
pub fn eh_caminho_bloqueado(caminho: &str, config_dir: &str) -> bool {
    let normal = caminho.replace('\\', "/").to_lowercase();
    let segmentos: Vec<&str> = normal.split('/').filter(|s| !s.is_empty()).collect();
    let base = segmentos.last().copied().unwrap_or("");

    if base.starts_with(".credentials") {
        return true;
    }
    if base.starts_with(".env") {
        return true;
    }
    if base == ".git-credentials" || base == ".netrc" || base == ".npmrc" {
        return true;
    }
    if re_extensoes_chave().is_match(base) {
        return true;
    }
    if re_id_ssh().is_match(base) {
        return true;
    }
    if segmentos.iter().any(|s| *s == ".ssh" || *s == ".aws") {
        return true;
    }
    if re_dados_plugin_padrao().is_match(&normal) {
        return true;
    }
    if config_dir != PADRAO_CONFIG_DIR && regex_dados_plugin(config_dir).is_match(&normal) {
        return true;
    }
    false
}

fn re_placeholder() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    RE.get_or_init(|| {
        Regex::new(r"\{\{(?:secret|bearer|basic):[A-Za-z0-9_.-]+\}\}").expect("regex placeholder")
    })
}

fn re_sentinela() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    RE.get_or_init(|| Regex::new(r"\x{E000}([0-9]+)\x{E000}").expect("regex sentinela"))
}

/// Padrão de segredo: a regex e o tipo de substituição.
enum Troca {
    /// Substitui o trecho todo pela marca.
    Tudo,
    /// Mantém o grupo 1 e troca o grupo 2 pela marca, sem tocar quem já está redigido.
    G1,
    /// Mantém os grupos 1 e 2 e troca o grupo 3 pela marca, sem tocar quem já está redigido.
    G1G2,
    /// Como G1, mas fecha com aspas (formato JSON).
    G1Aspas,
}

fn padroes() -> &'static Vec<(Regex, Troca)> {
    static PADROES: OnceLock<Vec<(Regex, Troca)>> = OnceLock::new();
    PADROES.get_or_init(|| {
        let r = |p: &str| Regex::new(p).expect("regex de segredo");
        vec![
            (r(r#"(?i)((?-u:\b)Bearer\s+)([^\s"',;}{]{4,})"#), Troca::G1),
            (r(r"(?i)((?-u:\b)Basic\s+)([A-Za-z0-9+/=]{8,})"), Troca::G1),
            (
                r(
                    r#"(?i)([?&](?:token|access_token|refresh_token|api_key|apikey|secret|password|client_secret|auth)=)([^&\s"'#]+)"#,
                ),
                Troca::G1,
            ),
            (
                r(
                    r#"(?im)(^|[&\s])((?:token|access_token|refresh_token|api_key|apikey|secret|password|client_secret)=)([^&\s"'#]+)"#,
                ),
                Troca::G1G2,
            ),
            (
                r(
                    r#"(?i)("(?:password|secret|token|api_?key|access_token|refresh_token|client_secret|private_key|authorization)"\s*:\s*")([^"]+)""#,
                ),
                Troca::G1Aspas,
            ),
            (
                r(
                    r"-----BEGIN [A-Z0-9 ]*PRIVATE KEY-----[\s\S]*?-----END [A-Z0-9 ]*PRIVATE KEY-----",
                ),
                Troca::Tudo,
            ),
            (r(r"(?-u:\b)gh[pousr]_[A-Za-z0-9_]{20,}(?-u:\b)"), Troca::Tudo),
            (r(r"(?-u:\b)github_pat_[A-Za-z0-9_]{20,}(?-u:\b)"), Troca::Tudo),
            (r(r"(?-u:\b)xox[abprs]-[A-Za-z0-9-]{10,}(?-u:\b)"), Troca::Tudo),
            (r(r"(?-u:\b)sk-ant-[A-Za-z0-9_-]{10,}(?-u:\b)"), Troca::Tudo),
            (r(r"(?-u:\b)sk-[A-Za-z0-9_-]{20,}(?-u:\b)"), Troca::Tudo),
            (r(r"(?-u:\b)(?:AKIA|ASIA)[0-9A-Z]{16}(?-u:\b)"), Troca::Tudo),
            (r(r"(?-u:\b)ATATT3xFfGF0[A-Za-z0-9+/=_-]{20,}"), Troca::Tudo),
            (r(r"(?-u:\b)(?:evc|aie)_[A-Za-z0-9_-]{16,}(?-u:\b)"), Troca::Tudo),
            (r(r"(?-u:\b)[0-9]{8,12}:[A-Za-z0-9_-]{30,}(?-u:\b)"), Troca::Tudo),
            (
                r(
                    r"(?-u:\b)eyJ[A-Za-z0-9_-]{10,}\.eyJ[A-Za-z0-9_-]{10,}\.[A-Za-z0-9_-]{10,}(?-u:\b)",
                ),
                Troca::Tudo,
            ),
        ]
    })
}

fn aplicar_padrao(re: &Regex, troca: &Troca, texto: &str) -> String {
    re.replace_all(texto, |c: &Captures| -> String {
        let original = c.get(0).map_or("", |m| m.as_str());
        match troca {
            Troca::Tudo => MARCA_REDIGIDO.to_string(),
            Troca::G1 | Troca::G1Aspas => {
                // Equivale ao lookahead negativo (?!\[REDIGIDO\]) do plugin.
                if c[2].starts_with(MARCA_REDIGIDO) {
                    return original.to_string();
                }
                let fim = if matches!(troca, Troca::G1Aspas) {
                    "\""
                } else {
                    ""
                };
                format!("{}{MARCA_REDIGIDO}{fim}", &c[1])
            }
            Troca::G1G2 => {
                if c[3].starts_with(MARCA_REDIGIDO) {
                    return original.to_string();
                }
                format!("{}{}{MARCA_REDIGIDO}", &c[1], &c[2])
            }
        }
    })
    .into_owned()
}

/// Troca formatos conhecidos de segredo por `[REDIGIDO]`. Aplicar duas vezes dá o mesmo resultado.
pub fn redigir_segredos(texto: &str) -> String {
    if texto.is_empty() {
        return String::new();
    }
    let limpo = if texto.contains(SENTINELA) {
        texto.replace(SENTINELA, "\u{FFFD}")
    } else {
        texto.to_string()
    };
    let mut guardados: Vec<String> = Vec::new();
    let mut saida = re_placeholder()
        .replace_all(&limpo, |c: &Captures| -> String {
            let idx = guardados.len();
            guardados.push(c[0].to_string());
            format!("{SENTINELA}{idx}{SENTINELA}")
        })
        .into_owned();

    for (re, troca) in padroes() {
        saida = aplicar_padrao(re, troca, &saida);
    }

    if !guardados.is_empty() {
        saida = re_sentinela()
            .replace_all(&saida, |c: &Captures| -> String {
                c[1].parse::<usize>()
                    .ok()
                    .and_then(|i| guardados.get(i))
                    .cloned()
                    .unwrap_or_default()
            })
            .into_owned();
    }
    ai_ecosystem_core::redacao::redigir_externo(&saida)
}

fn redigir_valor_simples(v: &Value) -> Value {
    match v {
        Value::String(s) => Value::String(redigir_segredos(s)),
        outro => outro.clone(),
    }
}

fn redigir_objeto(obj: &Map<String, Value>) -> Map<String, Value> {
    let mut saida = Map::new();
    for (k, v) in obj {
        let novo = match v {
            Value::String(s) => Value::String(redigir_segredos(s)),
            Value::Array(itens) => Value::Array(itens.iter().map(redigir_valor_simples).collect()),
            Value::Object(o) => Value::Object(redigir_objeto(o)),
            outro => outro.clone(),
        };
        saida.insert(k.clone(), novo);
    }
    saida
}

/// Cópia do achado com os segredos redigidos nos campos de texto. O original não muda.
pub fn redigir_achado(achado: &Map<String, Value>) -> Map<String, Value> {
    let mut copia = achado.clone();
    for campo in CAMPOS_TEXTO {
        if let Some(Value::String(s)) = copia.get(campo) {
            let novo = redigir_segredos(s);
            copia.insert(campo.to_string(), Value::String(novo));
        }
    }
    if let Some(Value::Object(fm)) = copia.get("frontmatter") {
        let novo = redigir_objeto(fm);
        copia.insert("frontmatter".to_string(), Value::Object(novo));
    }
    if let Some(Value::Array(trechos)) = copia.get("trechos") {
        let novo: Vec<Value> = trechos
            .iter()
            .map(|t| match t {
                Value::Object(o) => Value::Object(redigir_achado(o)),
                outro => outro.clone(),
            })
            .collect();
        copia.insert("trechos".to_string(), Value::Array(novo));
    }
    copia
}

#[cfg(test)]
mod testes {
    use super::*;
    use serde_json::json;

    fn falso() -> String {
        format!("sk-ant-{}", "A".repeat(30))
    }
    fn gh() -> String {
        format!("ghp_{}", "B".repeat(30))
    }
    fn bearer() -> String {
        format!("Bearer {}", "C".repeat(30))
    }

    #[test]
    fn bloqueia_caminhos_sensiveis() {
        for c in [
            "C:\\Users\\x\\.claude\\.credentials.json",
            "/home/x/.env",
            "proj/.env.local",
            "chaves/servidor.PEM",
            "C:/Users/x/.ssh/id_rsa",
            "C:/Users/x/.ssh/config",
            "C:/Users/x/.aws/credentials",
            "C:/Users/x/.npmrc",
            ".obsidian/plugins/ai-x/data.json",
            "C:/Cofre/.obsidian/plugins/ai-x/data.json",
            "~/id_ed25519.pub",
            "C:/Users/x/.credentials.json",
            "pasta/.env.local",
        ] {
            assert!(eh_caminho_bloqueado(c, ".obsidian"), "{c}");
        }
    }

    #[test]
    fn libera_caminhos_comuns() {
        for c in [
            "Projetos/ambiente.md",
            "src/envio.ts",
            "dados/id_clientes.csv",
            ".obsidian/plugins/ai-x/manifest.json",
            "docs/credenciais.md",
            "C:/Users/x/Documents/notas.txt",
            "notas/a.md",
        ] {
            assert!(!eh_caminho_bloqueado(c, ".obsidian"), "{c}");
        }
    }

    #[test]
    fn bloqueia_pelo_caminho_do_credentials_com_barras() {
        assert!(eh_caminho_bloqueado(
            "C:/Users/x/.claude/.credentials.json",
            ".obsidian"
        ));
    }

    #[test]
    fn pasta_de_config_personalizada() {
        assert!(eh_caminho_bloqueado("cfg/plugins/p/data.json", "cfg"));
    }

    #[test]
    fn troca_sk_ant_e_mantem_o_resto() {
        assert_eq!(
            redigir_segredos(&format!("chave {} fim", falso())),
            format!("chave {MARCA_REDIGIDO} fim")
        );
    }

    #[test]
    fn troca_ghp() {
        assert_eq!(
            redigir_segredos(&format!("token {} fim", gh())),
            format!("token {MARCA_REDIGIDO} fim")
        );
    }

    #[test]
    fn troca_bearer() {
        assert_eq!(
            redigir_segredos(&format!("auth: {} ok", bearer())),
            format!("auth: Bearer {MARCA_REDIGIDO} ok")
        );
        assert_eq!(
            redigir_segredos("Authorization: Bearer abc123xyz"),
            "Authorization: Bearer [REDIGIDO]"
        );
    }

    #[test]
    fn texto_sem_segredo_fica_identico() {
        let t = "Reuniao de terca, 10h. Pauta: orcamento e metas.";
        assert_eq!(redigir_segredos(t), t);
    }

    #[test]
    fn aplicar_duas_vezes_da_o_mesmo_resultado() {
        let uma = redigir_segredos(&format!(
            "a {} b {} c {} d ?token=abc123 e {{\"password\":\"x1\"}} f\npassword=zzz",
            falso(),
            gh(),
            bearer()
        ));
        assert_eq!(redigir_segredos(&uma), uma);
        assert!(uma.contains("?token=[REDIGIDO]"));
        assert!(uma.contains("\"password\":\"[REDIGIDO]\""));
        assert!(uma.contains("password=[REDIGIDO]"));
    }

    #[test]
    fn placeholders_ficam_intactos() {
        assert_eq!(redigir_segredos("{{secret:TOKEN}}"), "{{secret:TOKEN}}");
        assert_eq!(
            redigir_segredos("Authorization: Bearer {{bearer:API}}"),
            "Authorization: Bearer {{bearer:API}}"
        );
    }

    #[test]
    fn achado_redigido_sem_alterar_o_original() {
        let original = json!({
            "caminho": "/notas/ok.txt",
            "nome": "ok.txt",
            "trecho": format!("alvo {}", falso()),
            "conteudo": format!("linha {}", falso()),
            "frontmatter": {"k": format!("v {}", gh()), "l": [format!("x {}", gh()), 1]},
            "trechos": [{"trecho": format!("t {}", falso())}]
        });
        let mapa = original.as_object().unwrap().clone();
        let copia = redigir_achado(&mapa);
        assert_eq!(copia["trecho"], format!("alvo {MARCA_REDIGIDO}"));
        assert_eq!(copia["conteudo"], format!("linha {MARCA_REDIGIDO}"));
        assert_eq!(copia["frontmatter"]["k"], format!("v {MARCA_REDIGIDO}"));
        assert_eq!(copia["frontmatter"]["l"][0], format!("x {MARCA_REDIGIDO}"));
        assert_eq!(copia["trechos"][0]["trecho"], format!("t {MARCA_REDIGIDO}"));
        assert_eq!(mapa["trecho"], format!("alvo {}", falso()));
        assert_eq!(mapa["conteudo"], format!("linha {}", falso()));
    }

    static TRINCO_REDATOR: std::sync::Mutex<()> = std::sync::Mutex::new(());

    struct LimparRedatorAoSair;

    impl Drop for LimparRedatorAoSair {
        fn drop(&mut self) {
            ai_ecosystem_core::redacao::definir_redator_externo(None);
        }
    }

    #[test]
    fn redigir_segredos_aplica_redator_externo_depois_das_regras_locais() {
        let _guarda = TRINCO_REDATOR.lock().unwrap_or_else(|e| e.into_inner());
        let _limpar = LimparRedatorAoSair;
        ai_ecosystem_core::redacao::definir_redator_externo(Some(std::sync::Arc::new(
            |texto: &str| texto.replace("segredo-externo-m3-teste", "***"),
        )));

        let entrada = format!(
            "local {} externo segredo-externo-m3-teste placeholder {{{{secret:TOKEN}}}}",
            falso()
        );
        let saida = redigir_segredos(&entrada);
        assert_eq!(
            saida,
            "local [REDIGIDO] externo *** placeholder {{secret:TOKEN}}"
        );
    }
}
