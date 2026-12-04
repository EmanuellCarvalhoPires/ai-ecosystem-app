//! Mascaramento do texto que entra no relatório: segredos, tokens, chaves, e-mails, URLs e
//! caminhos que revelam o nome de usuário.
//!
//! A ordem importa: as URLs saem primeiro (elas podem carregar credenciais e parâmetros), depois os
//! e-mails, depois o redator dos logs (que já conhece `sk-`, `ghp_`, `ATATT`, JWT, Bearer, Basic,
//! chave PEM, AWS, Slack, Telegram, campos JSON sensíveis e os valores do cofre de segredos quando
//! ele está destravado), os pares chave=valor sensíveis, os caminhos de usuário e, por fim, as
//! sequências longas com cara de token.

use std::sync::LazyLock;

use regex::{Captures, Regex};

/// Marcas que substituem o que foi escondido. O LEIA-ME do zip explica cada uma.
pub const MARCA_URL: &str = "[URL]";
pub const MARCA_EMAIL: &str = "[EMAIL]";
pub const MARCA_SEGREDO: &str = "[SEGREDO]";
pub const MARCA_USUARIO: &str = "[usuario]";

static RE_URL: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(
        r#"(?i)\b(?:https?|ftp|ftps|wss?|ssh|git|file|sftp|smb|postgres(?:ql)?|mysql|mongodb(?:\+srv)?|redis|rediss|amqps?|jdbc:[a-z0-9]+)://[^\s<>"'`\)\]\}]+|\bwww\.[a-z0-9-]+(?:\.[a-z0-9-]+)+[^\s<>"'`\)\]\}]*"#,
    )
    .expect("regex valida")
});

static RE_EMAIL: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(?i)\b[a-z0-9._%+-]+@[a-z0-9-]+(?:\.[a-z0-9-]+)*\.[a-z]{2,}\b")
        .expect("regex valida")
});

/// Termos que tornam sensível o nome de uma chave, em qualquer parte do nome (`DB_PASSWORD`,
/// `dbPassword`, `x-api-key`, `AWS_SECRET_ACCESS_KEY`, `apiToken`).
const TERMOS_SENSIVEIS: &str = r"senha|password|passwd|passphrase|pwd|secret|segredo|token|api[_.-]?key|access[_.-]?key|private[_.-]?key|chave[_.-]?(?:api|privada|secreta|de[_.-]?acesso)|credential|credencial|authorization|cookie|session[_.-]?id";

/// Pares `chave = valor`, `chave: valor`, `chave => valor` e `chave := valor` cuja chave contém
/// um termo sensível. A chave aceita prefixo e sufixo (`_`, `-`, `.`, camelCase) e aspas de
/// fechamento, inclusive as de JSON escapado (`\"password\":\"x\"`). O valor pode vir entre aspas
/// (simples, duplas ou duplas escapadas) ou solto.
static RE_PAR_SENSIVEL: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(&format!(
        r#"(?i)(?P<chave>[A-Za-z0-9_.\-]*(?:{TERMOS_SENSIVEIS})[A-Za-z0-9_.\-]*)(?P<sep>(?:\\?["'])?[ \t]*(?:=>|:=|=|:)[ \t]*)(?P<valor>\\"(?:[^"\\]|\\[^"])*\\"|"(?:[^"\\\r\n]|\\.)*"|'[^'\r\n]*'|[^\s,;&"'\\<>()\[\]{{}}]+)"#
    ))
    .expect("regex valida")
});

/// Cabeçalhos HTTP cujo valor inteiro é credencial (até o fim da linha ou da string).
static RE_CABECALHO: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(
        r#"(?i)(?P<nome>\b(?:proxy-authorization|authorization|set-cookie|cookie)[ \t]*:[ \t]*)(?P<valor>[^\r\n"\\]+)"#,
    )
    .expect("regex valida")
});

/// Credencial em linha de comando: `--password x`, `--token=x`, `--api-key x`, `-u usuario:senha`.
static RE_FLAG: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(
        r#"(?i)(?P<flag>(?:^|\s)(?:--?(?:[a-z0-9]+-)*(?:password|passwd|pass|pwd|senha|token|secret|api-?key|apikey|credentials?)|-u|--user))(?P<sep>[ \t]+|=)(?P<valor>"[^"\r\n]*"|'[^'\r\n]*'|[^\s"']+)"#,
    )
    .expect("regex valida")
});

/// Frases como "a senha é X", "o token era X" e "password is X".
static RE_FRASE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(
        r#"(?i)(?P<inicio>\b(?:senha|password|passphrase|passwd|token|segredo|secret|chave(?:\s+(?:da\s+)?api)?|api\s+key)\s+(?:é|eh|era|será|sera|is|was|=|:)\s+)(?P<valor>"[^"\r\n]*"|'[^'\r\n]*'|[^\s,;]+)"#,
    )
    .expect("regex valida")
});

/// Chaves que são contagens de tokens, não credenciais (`input_tokens`, `max_tokens`,
/// `cache_read_input_tokens`, `token_count`).
static RE_CHAVE_CONTAGEM: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(?i)tokens(?:$|[_.\-])|max[_.\-]?tokens?|tokens?[_.\-]?(?:count|limit|usage|total)|num[_.\-]?tokens?")
        .expect("regex valida")
});

/// Valor que já foi escondido, é marcador do cofre de segredos ou não é credencial
/// (vazio, booleano, nulo).
fn valor_inofensivo(valor: &str) -> bool {
    let limpo = valor
        .trim_matches(|c| c == '"' || c == '\'' || c == '\\')
        .trim();
    let baixo = limpo.to_ascii_lowercase();
    limpo.is_empty()
        || limpo.contains("[REDACTED]")
        || limpo.contains(MARCA_SEGREDO)
        || limpo.contains(MARCA_URL)
        || limpo.contains(MARCA_EMAIL)
        || limpo.contains("{{")
        || matches!(
            baixo.as_str(),
            "true" | "false" | "null" | "none" | "undefined" | "nil"
        )
}

fn so_numero(valor: &str) -> bool {
    let limpo = valor.trim_matches(|c| c == '"' || c == '\'' || c == '\\');
    !limpo.is_empty() && limpo.chars().all(|c| c.is_ascii_digit() || c == '.')
}

/// Esconde os pares chave=valor, cabeçalhos, opções de linha de comando e frases com credencial.
fn mascarar_credenciais(texto: &str) -> String {
    let passo = RE_CABECALHO.replace_all(texto, |c: &Captures| {
        if valor_inofensivo(&c["valor"]) {
            c[0].to_string()
        } else {
            format!("{}{MARCA_SEGREDO}", &c["nome"])
        }
    });
    let base = passo.clone();
    let passo = RE_PAR_SENSIVEL.replace_all(&passo, |c: &Captures| {
        let chave = &c["chave"];
        let sep = &c["sep"];
        let valor = &c["valor"];
        let inicio = c.get(0).map_or(0, |m| m.start());
        // `{{secret:NOME}}` é o marcador do cofre de segredos, não um valor: fica como está.
        let marcador = base[..inicio].trim_end().ends_with("{{");
        // `token::novo` é caminho de código, não par chave e valor.
        let caminho_codigo = sep.trim_end().ends_with(':') && valor.starts_with(':');
        let contagem = RE_CHAVE_CONTAGEM.is_match(chave) && so_numero(valor);
        if marcador || caminho_codigo || contagem || valor_inofensivo(valor) {
            c[0].to_string()
        } else {
            let aspas = if valor.starts_with("\\\"") {
                "\\\""
            } else if valor.starts_with('"') {
                "\""
            } else if valor.starts_with('\'') {
                "'"
            } else {
                ""
            };
            format!("{chave}{sep}{aspas}{MARCA_SEGREDO}{aspas}")
        }
    });
    let passo = RE_FLAG.replace_all(&passo, |c: &Captures| {
        if valor_inofensivo(&c["valor"]) {
            c[0].to_string()
        } else {
            format!("{}{}{MARCA_SEGREDO}", &c["flag"], &c["sep"])
        }
    });
    RE_FRASE
        .replace_all(&passo, |c: &Captures| {
            if valor_inofensivo(&c["valor"]) {
                c[0].to_string()
            } else {
                format!("{}{MARCA_SEGREDO}", &c["inicio"])
            }
        })
        .into_owned()
}

/// `C:\Users\<nome>\...` (com uma ou mais barras, inclusive as de JSON escapado) e as variantes
/// em português, de `/home/<nome>` e `/Users/<nome>`.
static RE_CAMINHO_USUARIO: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(
        r#"(?i)(\b[a-z]:[\\/]+(?:users|usuários|usuarios|documents and settings)[\\/]+|(?:^|[\s"'(=])/(?:home|users)/)([^\\/\s"'<>|:*?]+)"#,
    )
    .expect("regex valida")
});

/// Pasta de projeto do Claude Code: `C--Users-<nome>-...`.
static RE_PASTA_CLAUDE: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"(?i)\b([a-z]--users-)([^-\s\\/]+)").expect("regex valida"));

/// Candidatos a token: sequências longas de letras, números e `_-+/=`.
static RE_CANDIDATO_TOKEN: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"[A-Za-z0-9_\-+/=]{32,}").expect("regex valida"));

/// Indica se a sequência parece um token: hexadecimal longo ou mistura de maiúsculas, minúsculas
/// e números (o formato das chaves e dos tokens em base64).
fn parece_token(trecho: &str) -> bool {
    let hex = trecho.chars().all(|c| c.is_ascii_hexdigit()) && trecho.len() >= 32;
    let tem_digito = trecho.chars().any(|c| c.is_ascii_digit());
    let tem_maiuscula = trecho.chars().any(|c| c.is_ascii_uppercase());
    let tem_minuscula = trecho.chars().any(|c| c.is_ascii_lowercase());
    hex || (tem_digito && tem_maiuscula && tem_minuscula)
}

/// Esconde segredos, tokens, chaves, e-mails, URLs e nomes de usuário em caminhos.
pub fn mascarar(texto: &str) -> String {
    if texto.is_empty() {
        return String::new();
    }
    let passo = RE_URL.replace_all(texto, MARCA_URL);
    let passo = RE_EMAIL.replace_all(&passo, MARCA_EMAIL);
    let passo = ai_ecosystem_logs::redator::redigir(&passo);
    let passo = mascarar_credenciais(&passo);
    let passo =
        RE_CAMINHO_USUARIO.replace_all(&passo, |c: &Captures| format!("{}{MARCA_USUARIO}", &c[1]));
    let passo =
        RE_PASTA_CLAUDE.replace_all(&passo, |c: &Captures| format!("{}{MARCA_USUARIO}", &c[1]));
    RE_CANDIDATO_TOKEN
        .replace_all(&passo, |c: &Captures| {
            if parece_token(&c[0]) {
                MARCA_SEGREDO.to_string()
            } else {
                c[0].to_string()
            }
        })
        .into_owned()
}

/// Mascara e corta em até `limite` caracteres (com reticências quando corta). O corte vem depois
/// do mascaramento, para nunca sobrar meio segredo.
pub fn mascarar_e_cortar(texto: &str, limite: usize) -> String {
    let mascarado = mascarar(texto.trim());
    if mascarado.chars().count() <= limite {
        return mascarado;
    }
    let mut curto: String = mascarado.chars().take(limite.saturating_sub(1)).collect();
    curto.push('…');
    curto
}

#[cfg(test)]
mod testes {
    use super::*;

    fn nao_contem(texto: &str, proibidos: &[&str]) {
        let saida = mascarar(texto);
        for p in proibidos {
            assert!(!saida.contains(p), "vazou {p:?} em {saida:?}");
        }
    }

    #[test]
    fn esconde_formatos_comuns_de_token() {
        // Valores falsos, só com o formato dos reais.
        nao_contem(
            "use sk-ant-FALSO1234567890abcdefXYZ e ghp_FALSO1234567890abcdefghijKLMN",
            &["FALSO1234567890abcdef"],
        );
        nao_contem(
            "atlassian ATATT3xFfGF0FALSOFALSOFALSOFALSO1234 fim",
            &["ATATT3xFfGF0FALSO"],
        );
        nao_contem(
            "jwt eyJhbGciOiJIUzI1NiJ9.eyJzdWIiOiJmYWxzbyJ9.FALSOassinatura123",
            &["eyJzdWIiOiJmYWxzbyJ9"],
        );
        nao_contem(
            "Authorization: Bearer abcDEF123456789falso",
            &["abcDEF123456789falso"],
        );
        nao_contem(
            "Authorization: Basic dXN1YXJpbzpzZW5oYQ==",
            &["dXN1YXJpbzpzZW5oYQ=="],
        );
    }

    #[test]
    fn esconde_pares_chave_valor_sensiveis() {
        nao_contem("senha=minhaSenhaFalsa e outra", &["minhaSenhaFalsa"]);
        nao_contem("password: \"falsa com espaco\"", &["falsa com espaco"]);
        nao_contem("api_key=chaveFalsa123", &["chaveFalsa123"]);
        nao_contem("{\"client_secret\": \"segredoFalso\"}", &["segredoFalso"]);
        let saida = mascarar("senha=abc");
        assert!(saida.contains("senha="));
        assert!(saida.contains(MARCA_SEGREDO));
    }

    #[test]
    fn esconde_chaves_com_prefixo_sufixo_e_camelcase() {
        // Valores falsos e curtos (abaixo dos 32 caracteres da regra de sequência longa).
        let casos = [
            ("DB_PASSWORD=hunter2", "hunter2"),
            ("JIRA_TOKEN=abc123", "abc123"),
            ("export GITHUB_TOKEN=\"curto\"", "curto"),
            ("AWS_SECRET_ACCESS_KEY=abc", "abc"),
            ("$env:API_KEY = 'x1'", "x1"),
            ("x-api-key: abc123", "abc123"),
            ("dbPassword: hunter3", "hunter3"),
            ("const apiToken = 'tk42';", "tk42"),
            ("db.password=pass42", "pass42"),
            ("SENHA_BANCO => \"falsa9\"", "falsa9"),
            ("app_secret := segr7", "segr7"),
            ("  smtp_password: valorYaml8", "valorYaml8"),
            ("{\"dbPassword\": \"jsonFalso\"}", "jsonFalso"),
            (r#"{\"db_password\":\"escapado1\"}"#, "escapado1"),
            ("JIRA_TOKEN=123456", "123456"),
        ];
        for (texto, segredo) in casos {
            let saida = mascarar(texto);
            assert!(!saida.contains(segredo), "vazou {segredo:?} em {saida:?}");
            assert!(
                saida.contains(MARCA_SEGREDO) || saida.contains("[REDACTED]"),
                "sem marca em {saida:?}"
            );
        }
    }

    #[test]
    fn esconde_cabecalhos_http_e_cookies() {
        nao_contem(
            "Cookie: sessionid=abc12; csrftoken=def34",
            &["abc12", "def34"],
        );
        nao_contem("Set-Cookie: auth=valor9; Path=/; HttpOnly", &["valor9"]);
        nao_contem("Proxy-Authorization: Digest falso1", &["falso1"]);
    }

    #[test]
    fn esconde_credencial_em_linha_de_comando_e_frases() {
        nao_contem("mysql --password hunter4 --host db", &["hunter4"]);
        nao_contem("gh auth --token=tok55 x", &["tok55"]);
        nao_contem("tool --api-key chave66", &["chave66"]);
        nao_contem(
            "curl -u usuario:senha77 https://x",
            &["usuario:senha77", "senha77"],
        );
        nao_contem("curl --user maria:segredo88", &["segredo88"]);
        nao_contem("a senha é hunter5, anota", &["hunter5"]);
        nao_contem("o token era tk99 ontem", &["tk99"]);
        nao_contem("the password is hunter6", &["hunter6"]);
    }

    #[test]
    fn nao_esconde_contagens_de_tokens_nem_texto_comum() {
        for texto in [
            "input_tokens: 120",
            "max_tokens=500",
            "\"cache_read_input_tokens\": 4000",
            "output_tokens => 30",
            "token_count: 7",
            "tokens_informados: true",
            "use token::novo() no código",
            "use {{secret:JIRA_TOKEN}} e {{bearer:API_TOKEN}}",
            "token={{secret:GITHUB_TOKEN}}",
            "a senha e o usuário ficam no cofre",
        ] {
            assert_eq!(mascarar(texto), texto, "mudou {texto:?}");
        }
    }

    #[test]
    fn esconde_urls_inclusive_com_credenciais_e_emails() {
        let saida = mascarar(
            "abra https://usuario:senha@exemplo.com/caminho?token=x e postgres://u:p@db:5432/base \
             e www.exemplo.com.br/pagina e escreva para fulano.de.tal@exemplo.com.br",
        );
        for proibido in ["usuario:senha", "exemplo.com", "u:p@db", "fulano.de.tal"] {
            assert!(!saida.contains(proibido), "vazou {proibido:?} em {saida:?}");
        }
        assert!(saida.contains(MARCA_URL));
        assert!(saida.contains(MARCA_EMAIL));
    }

    #[test]
    fn esconde_nome_de_usuario_em_caminhos() {
        let saida = mascarar(
            r#"C:\Users\pessoa.teste\Documents\x.md e C:\\Users\\pessoa.teste\\a e /home/pessoa/b e C--Users-pessoa-Documents"#,
        );
        assert!(!saida.contains("pessoa"), "vazou em {saida:?}");
        assert!(saida.contains(r"C:\Users\[usuario]\Documents"));
    }

    #[test]
    fn esconde_sequencias_com_cara_de_token_mas_preserva_texto_comum() {
        nao_contem(
            "chave aB3dE5fG7hI9jK1lM3nO5pQ7rS9tU1vW3xY5 no meio",
            &["aB3dE5fG7hI9jK1lM3nO5pQ7rS9tU1vW3xY5"],
        );
        nao_contem(
            "hash 0123456789abcdef0123456789abcdef",
            &["0123456789abcdef0123"],
        );
        let comum =
            "crates/relatorio/src/mascaramento.rs com teste_de_nome_comprido_sem_numeros_aqui";
        assert_eq!(mascarar(comum), comum);
    }

    #[test]
    fn preserva_placeholders_do_cofre_de_segredos() {
        let texto = "use {{secret:JIRA_TOKEN}} no cabeçalho";
        assert_eq!(mascarar(texto), texto);
    }

    #[test]
    fn corta_depois_de_mascarar() {
        let saida = mascarar_e_cortar("token=abcdefghijklmnop e muito mais texto", 12);
        assert!(!saida.contains("abcdef"));
        assert!(saida.chars().count() <= 12);
        assert!(saida.ends_with('…'));
    }
}
