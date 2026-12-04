//! Resolução de placeholders {{secret:N}}, {{basic:N}}, {{bearer:N}} e {{value:N}} (só Values).

use base64::prelude::*;
use regex::Regex;
use std::sync::LazyLock;
use zeroize::Zeroizing;

use crate::modelo::{Segredo, Valor};
use crate::preparo::ErroPolitica;

/// Tipo de placeholder suportado.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TipoPlaceholder {
    Secret,
    Basic,
    Bearer,
    /// `{{value:N}}`: só Values (variáveis comuns); recusado para segredos.
    Value,
}

impl TipoPlaceholder {
    pub fn as_str(&self) -> &'static str {
        match self {
            Self::Secret => "secret",
            Self::Basic => "basic",
            Self::Bearer => "bearer",
            Self::Value => "value",
        }
    }
}

/// Ocorrência de um placeholder no texto.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Placeholder {
    pub tipo: TipoPlaceholder,
    pub nome: String,
    pub campo: Option<String>,
    pub inicio: usize,
    pub fim: usize,
}

static REGEX_PLACEHOLDER: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(
        r"\{\{\s*(secret|basic|bearer|value)\s*:\s*([A-Za-z_][A-Za-z0-9_]*)(?:\.([A-Za-z_]+))?\s*\}\}",
    )
    .expect("regex de placeholder válida")
});

static REGEX_TENTATIVA: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(?i)\{\{\s*(secret|basic|bearer|value)\s*:")
        .expect("regex de tentativa de placeholder válida")
});

/// Encontra todas as ocorrências válidas de placeholders no texto.
pub fn encontrar(texto: &str) -> Vec<Placeholder> {
    let mut resultado = Vec::new();
    for cap in REGEX_PLACEHOLDER.captures_iter(texto) {
        let mat = cap.get(0).expect("match completo");
        let tipo = match cap.get(1).map(|m| m.as_str()) {
            Some("basic") => TipoPlaceholder::Basic,
            Some("bearer") => TipoPlaceholder::Bearer,
            Some("value") => TipoPlaceholder::Value,
            _ => TipoPlaceholder::Secret,
        };
        let nome = cap
            .get(2)
            .map(|m| m.as_str().to_string())
            .unwrap_or_default();
        let campo = cap.get(3).map(|m| m.as_str().to_string());
        resultado.push(Placeholder {
            tipo,
            nome,
            campo,
            inicio: mat.start(),
            fim: mat.end(),
        });
    }
    resultado
}

/// Verifica se o texto contém algo que se parece com uma tentativa de placeholder (com ou sem sintaxe correta).
pub fn tem_texto_tipo_placeholder(texto: &str) -> bool {
    REGEX_TENTATIVA.is_match(texto)
}

/// Conta quantas tentativas de placeholder existem no texto (para validar se todas são bem formadas).
pub fn contar_tentativas(texto: &str) -> usize {
    REGEX_TENTATIVA.find_iter(texto).count()
}

/// Codifica bytes em base64 padrão (equivalente ao utf8ToBase64 do plugin).
pub fn codificar_base64_utf8(texto: &str) -> String {
    BASE64_STANDARD.encode(texto.as_bytes())
}

/// Resolve um placeholder usando os dados de um `Segredo`.
pub fn resolver(p: &Placeholder, s: &Segredo) -> Result<Zeroizing<String>, ErroPolitica> {
    match p.tipo {
        TipoPlaceholder::Value => Err(ErroPolitica::invalid_placeholder(format!(
            "{} is a secret, not a value: use {{{{secret:{}}}}}.",
            s.nome, s.nome
        ))),
        TipoPlaceholder::Basic => {
            let usuario = s.usuario.as_ref().ok_or_else(|| {
                ErroPolitica::invalid_placeholder(format!(
                    "{} has no username, so {{{{basic:{}}}}} cannot be built.",
                    s.nome, s.nome
                ))
            })?;
            let credencial = format!("{}:{}", usuario.expor(), s.valor.expor());
            let b64 = codificar_base64_utf8(&credencial);
            Ok(Zeroizing::new(format!("Basic {}", b64)))
        }
        TipoPlaceholder::Bearer => Ok(Zeroizing::new(format!("Bearer {}", s.valor.expor()))),
        TipoPlaceholder::Secret => match p.campo.as_deref() {
            None | Some("value") | Some("token") | Some("password") => {
                Ok(Zeroizing::new(s.valor.expor().to_string()))
            }
            Some("user") | Some("username") | Some("email") => {
                let usuario = s.usuario.as_ref().ok_or_else(|| {
                    ErroPolitica::invalid_placeholder(format!("{} has no username.", s.nome))
                })?;
                Ok(Zeroizing::new(usuario.expor().to_string()))
            }
            Some(outro) => Err(ErroPolitica::invalid_placeholder(format!(
                r#"Unknown field "{}". Use .user or .token."#,
                outro
            ))),
        },
    }
}

/// Resolve um placeholder usando os dados de um `Valor`.
///
/// Values são textos puros: só {{value:N}} ou {{secret:N}} (opcionalmente .value) são aceitos.
pub fn resolver_valor(p: &Placeholder, v: &Valor) -> Result<Zeroizing<String>, ErroPolitica> {
    if !matches!(p.tipo, TipoPlaceholder::Secret | TipoPlaceholder::Value) {
        return Err(ErroPolitica::invalid_placeholder(format!(
            "{} is a value, not a secret: use {{{{secret:{}}}}}.",
            v.nome, v.nome
        )));
    }
    if let Some(ref campo) = p.campo {
        if campo != "value" {
            return Err(ErroPolitica::invalid_placeholder(format!(
                r#"{} is a value and has no field "{}". Use {{{{secret:{}}}}}."#,
                v.nome, campo, v.nome
            )));
        }
    }
    Ok(Zeroizing::new(v.valor.expor().to_string()))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::modelo::{Aprovacao, TipoSegredo, TipoValor, ValorSecreto};

    fn segredo_teste(nome: &str, usuario: Option<&str>, valor: &str) -> Segredo {
        Segredo {
            id: "s1".to_string(),
            nome: nome.to_string(),
            tipo: if usuario.is_some() {
                TipoSegredo::Basic
            } else {
                TipoSegredo::Token
            },
            usuario: usuario.map(ValorSecreto::novo),
            valor: ValorSecreto::novo(valor),
            descricao: String::new(),
            hosts_permitidos: vec![],
            qualquer_host: false,
            acesso_total: false,
            http_localhost: false,
            posicao_url: true,
            posicao_corpo: true,
            aprovacao: Aprovacao::Never,
            criado_em: "2026-01-01T00:00:00Z".to_string(),
            atualizado_em: "2026-01-01T00:00:00Z".to_string(),
            usado_em: None,
        }
    }

    fn valor_teste(nome: &str, valor: &str) -> Valor {
        Valor {
            id: "v1".to_string(),
            nome: nome.to_string(),
            tipo: TipoValor::Texto,
            valor: ValorSecreto::novo(valor),
            descricao: String::new(),
            hosts_permitidos: vec![],
            criado_por: None,
            criado_em: "2026-01-01T00:00:00Z".to_string(),
            atualizado_em: "2026-01-01T00:00:00Z".to_string(),
            usado_em: None,
        }
    }

    #[test]
    fn bdd_resolver_basic() {
        let s = segredo_teste("TESTE_BASIC", Some("u"), "v");
        let p = Placeholder {
            tipo: TipoPlaceholder::Basic,
            nome: "TESTE_BASIC".to_string(),
            campo: None,
            inicio: 0,
            fim: 21,
        };
        let r = resolver(&p, &s).expect("resolve basic");
        assert_eq!(&*r, "Basic dTp2");
    }

    #[test]
    fn resolver_basic_sem_usuario() {
        let s = segredo_teste("TOKEN_ONLY", None, "v");
        let p = Placeholder {
            tipo: TipoPlaceholder::Basic,
            nome: "TOKEN_ONLY".to_string(),
            campo: None,
            inicio: 0,
            fim: 20,
        };
        let err = resolver(&p, &s).unwrap_err();
        assert_eq!(
            err.mensagem,
            "TOKEN_ONLY has no username, so {{basic:TOKEN_ONLY}} cannot be built."
        );
    }

    #[test]
    fn resolver_bearer() {
        let s = segredo_teste("MY_TOKEN", None, "tok123");
        let p = Placeholder {
            tipo: TipoPlaceholder::Bearer,
            nome: "MY_TOKEN".to_string(),
            campo: None,
            inicio: 0,
            fim: 18,
        };
        let r = resolver(&p, &s).expect("resolve bearer");
        assert_eq!(&*r, "Bearer tok123");
    }

    #[test]
    fn resolver_secret_campos() {
        let s = segredo_teste("CRED", Some("admin@example.com"), "senha123");

        for campo in [None, Some("value"), Some("token"), Some("password")] {
            let p = Placeholder {
                tipo: TipoPlaceholder::Secret,
                nome: "CRED".to_string(),
                campo: campo.map(|c| c.to_string()),
                inicio: 0,
                fim: 10,
            };
            assert_eq!(&*resolver(&p, &s).unwrap(), "senha123");
        }

        for campo in ["user", "username", "email"] {
            let p = Placeholder {
                tipo: TipoPlaceholder::Secret,
                nome: "CRED".to_string(),
                campo: Some(campo.to_string()),
                inicio: 0,
                fim: 10,
            };
            assert_eq!(&*resolver(&p, &s).unwrap(), "admin@example.com");
        }

        let p_invalido = Placeholder {
            tipo: TipoPlaceholder::Secret,
            nome: "CRED".to_string(),
            campo: Some("invalido".to_string()),
            inicio: 0,
            fim: 10,
        };
        let err = resolver(&p_invalido, &s).unwrap_err();
        assert_eq!(
            err.mensagem,
            r#"Unknown field "invalido". Use .user or .token."#
        );
    }

    #[test]
    fn resolver_valor_regras() {
        let v = valor_teste("PAGE_SIZE", "250");
        let p_ok = Placeholder {
            tipo: TipoPlaceholder::Secret,
            nome: "PAGE_SIZE".to_string(),
            campo: None,
            inicio: 0,
            fim: 10,
        };
        assert_eq!(&*resolver_valor(&p_ok, &v).unwrap(), "250");

        let p_val = Placeholder {
            tipo: TipoPlaceholder::Secret,
            nome: "PAGE_SIZE".to_string(),
            campo: Some("value".to_string()),
            inicio: 0,
            fim: 10,
        };
        assert_eq!(&*resolver_valor(&p_val, &v).unwrap(), "250");

        let p_basic = Placeholder {
            tipo: TipoPlaceholder::Basic,
            nome: "PAGE_SIZE".to_string(),
            campo: None,
            inicio: 0,
            fim: 10,
        };
        let err_basic = resolver_valor(&p_basic, &v).unwrap_err();
        assert_eq!(
            err_basic.mensagem,
            "PAGE_SIZE is a value, not a secret: use {{secret:PAGE_SIZE}}."
        );

        let p_campo = Placeholder {
            tipo: TipoPlaceholder::Secret,
            nome: "PAGE_SIZE".to_string(),
            campo: Some("user".to_string()),
            inicio: 0,
            fim: 10,
        };
        let err_campo = resolver_valor(&p_campo, &v).unwrap_err();
        assert_eq!(
            err_campo.mensagem,
            r#"PAGE_SIZE is a value and has no field "user". Use {{secret:PAGE_SIZE}}."#
        );
    }

    #[test]
    fn encontrar_placeholders() {
        let texto = "Authorization: {{basic:JIRA_ACME}}\nToken: {{ secret : TOKEN.user }}\nOther: {{bearer:X}}";
        let encontrados = encontrar(texto);
        assert_eq!(encontrados.len(), 3);
        assert_eq!(encontrados[0].tipo, TipoPlaceholder::Basic);
        assert_eq!(encontrados[0].nome, "JIRA_ACME");
        assert_eq!(encontrados[0].campo, None);

        assert_eq!(encontrados[1].tipo, TipoPlaceholder::Secret);
        assert_eq!(encontrados[1].nome, "TOKEN");
        assert_eq!(encontrados[1].campo.as_deref(), Some("user"));

        assert_eq!(encontrados[2].tipo, TipoPlaceholder::Bearer);
        assert_eq!(encontrados[2].nome, "X");

        assert!(tem_texto_tipo_placeholder(texto));
        assert_eq!(contar_tentativas(texto), 3);

        let malformado = "teste {{secret:NaoFechou e {{basic:Outro}}";
        assert_eq!(encontrar(malformado).len(), 1);
        assert_eq!(contar_tentativas(malformado), 2);
    }

    #[test]
    fn value_aceita_so_values() {
        let achados = encontrar("x {{value:PAGE_SIZE}} y {{ value : OUTRO.value }}");
        assert_eq!(achados.len(), 2);
        assert_eq!(achados[0].tipo, TipoPlaceholder::Value);
        assert_eq!(achados[0].nome, "PAGE_SIZE");
        assert_eq!(contar_tentativas("{{value:PAGE_SIZE}}"), 1);

        let v = valor_teste("PAGE_SIZE", "250");
        assert_eq!(&*resolver_valor(&achados[0], &v).unwrap(), "250");

        let s = segredo_teste("PAGE_SIZE", None, "tok");
        let err = resolver(&achados[0], &s).unwrap_err();
        assert_eq!(
            err.mensagem,
            "PAGE_SIZE is a secret, not a value: use {{secret:PAGE_SIZE}}."
        );
    }
}
