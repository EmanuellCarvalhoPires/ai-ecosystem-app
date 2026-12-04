//! Modelos de dados do cofre de segredos: segredos, values e contratos da interface.

use std::fmt;
use std::sync::LazyLock;

use regex::Regex;
use serde::{Deserialize, Deserializer, Serialize, Serializer};
use zeroize::{Zeroize, ZeroizeOnDrop, Zeroizing};

use crate::erros::{ErroSegredos, ResultadoSegredos};

static REGEX_NOME: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"^[A-Za-z_][A-Za-z0-9_]{0,63}$").expect("regex de validação de nome válida")
});

/// Valida se o nome segue a convenção do cofre:
/// letras, números e _, começando por letra ou _, até 64 caracteres.
pub fn validar_nome(nome: &str) -> ResultadoSegredos<()> {
    if REGEX_NOME.is_match(nome) {
        Ok(())
    } else {
        Err(ErroSegredos::NomeInvalido(nome.to_string()))
    }
}

/// Valor em memória protegido por `Zeroizing`.
/// Seu `Debug` sempre exibe `***` e a serialização/deserialização é transparente como string.
#[derive(Clone, PartialEq, Eq, Zeroize, ZeroizeOnDrop)]
pub struct ValorSecreto(Zeroizing<String>);

impl ValorSecreto {
    /// Cria um novo valor secreto.
    pub fn novo(valor: impl Into<String>) -> Self {
        Self(Zeroizing::new(valor.into()))
    }

    /// Expõe o valor como referência de string (&str).
    pub fn expor(&self) -> &str {
        &self.0
    }
}

impl From<String> for ValorSecreto {
    fn from(s: String) -> Self {
        Self(Zeroizing::new(s))
    }
}

impl From<&str> for ValorSecreto {
    fn from(s: &str) -> Self {
        Self(Zeroizing::new(s.to_string()))
    }
}

impl fmt::Debug for ValorSecreto {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("***")
    }
}

impl Serialize for ValorSecreto {
    fn serialize<S>(&self, serializer: S) -> Result<S::Ok, S::Error>
    where
        S: Serializer,
    {
        serializer.serialize_str(self.expor())
    }
}

impl<'de> Deserialize<'de> for ValorSecreto {
    fn deserialize<D>(deserializer: D) -> Result<Self, D::Error>
    where
        D: Deserializer<'de>,
    {
        let s = String::deserialize(deserializer)?;
        Ok(ValorSecreto(Zeroizing::new(s)))
    }
}

/// Tipo de credencial armazenada no segredo.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TipoSegredo {
    Token,
    Basic,
    Bearer,
    Header,
    Env,
}

/// Política de aprovação exigida pelo segredo.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Aprovacao {
    Never,
    Writes,
    Always,
}

/// Tipo do dado armazenado na seção de Values.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TipoValor {
    Texto,
    Numero,
    Url,
    Email,
    Json,
    Senha,
}

/// Registro completo de um segredo dentro do cofre.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Segredo {
    pub id: String,
    pub nome: String,
    pub tipo: TipoSegredo,
    pub usuario: Option<ValorSecreto>,
    pub valor: ValorSecreto,
    pub descricao: String,
    pub hosts_permitidos: Vec<String>,
    pub qualquer_host: bool,
    pub acesso_total: bool,
    pub http_localhost: bool,
    pub posicao_url: bool,
    pub posicao_corpo: bool,
    pub aprovacao: Aprovacao,
    pub criado_em: String,
    pub atualizado_em: String,
    pub usado_em: Option<String>,
}

/// Registro completo de um Value dentro do cofre.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Valor {
    pub id: String,
    pub nome: String,
    pub tipo: TipoValor,
    pub valor: ValorSecreto,
    pub descricao: String,
    pub hosts_permitidos: Vec<String>,
    pub criado_por: Option<String>,
    pub criado_em: String,
    pub atualizado_em: String,
    pub usado_em: Option<String>,
}

/// Conteúdo interno decifrado do cofre de segredos.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct ConteudoCofre {
    pub segredos: Vec<Segredo>,
    pub valores: Vec<Valor>,
    #[serde(default)]
    pub agrupamentos: Vec<crate::agrupamentos::Agrupamento>,
    #[serde(default)]
    pub tipos_agrupamento: Vec<crate::agrupamentos::DefinicaoTipo>,
}

/// Resumo seguro de um segredo (nunca expõe valor nem usuário).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SegredoResumo {
    pub nome: String,
    pub tipo: TipoSegredo,
    pub tem_usuario: bool,
    pub descricao: String,
    pub hosts_permitidos: Vec<String>,
    pub qualquer_host: bool,
    pub acesso_total: bool,
    pub http_localhost: bool,
    pub posicao_url: bool,
    pub posicao_corpo: bool,
    pub aprovacao: Aprovacao,
    pub criado_em: String,
    pub atualizado_em: String,
    pub usado_em: Option<String>,
}

impl From<&Segredo> for SegredoResumo {
    fn from(s: &Segredo) -> Self {
        Self {
            nome: s.nome.clone(),
            tipo: s.tipo,
            tem_usuario: s.usuario.is_some(),
            descricao: s.descricao.clone(),
            hosts_permitidos: s.hosts_permitidos.clone(),
            qualquer_host: s.qualquer_host,
            acesso_total: s.acesso_total,
            http_localhost: s.http_localhost,
            posicao_url: s.posicao_url,
            posicao_corpo: s.posicao_corpo,
            aprovacao: s.aprovacao,
            criado_em: s.criado_em.clone(),
            atualizado_em: s.atualizado_em.clone(),
            usado_em: s.usado_em.clone(),
        }
    }
}

/// Dados para criação de um novo segredo.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct NovoSegredo {
    pub nome: String,
    pub tipo: TipoSegredo,
    pub usuario: Option<String>,
    pub valor: ValorSecreto,
    pub descricao: String,
    pub hosts_permitidos: Vec<String>,
    pub qualquer_host: bool,
    pub acesso_total: bool,
    pub http_localhost: bool,
    pub posicao_url: bool,
    pub posicao_corpo: bool,
    pub aprovacao: Aprovacao,
}

/// Dados parciais para atualização de um segredo existente.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct AlteracaoSegredo {
    pub tipo: Option<TipoSegredo>,
    pub usuario: Option<ValorSecreto>,
    pub valor: Option<ValorSecreto>,
    pub descricao: Option<String>,
    pub hosts_permitidos: Option<Vec<String>>,
    pub qualquer_host: Option<bool>,
    pub acesso_total: Option<bool>,
    pub http_localhost: Option<bool>,
    pub posicao_url: Option<bool>,
    pub posicao_corpo: Option<bool>,
    pub aprovacao: Option<Aprovacao>,
}

/// Resumo seguro de um Value (nunca expõe o valor).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ValorResumo {
    pub nome: String,
    pub tipo: TipoValor,
    pub descricao: String,
    pub hosts_permitidos: Vec<String>,
    pub criado_por: Option<String>,
    pub criado_em: String,
    pub atualizado_em: String,
    pub usado_em: Option<String>,
}

impl From<&Valor> for ValorResumo {
    fn from(v: &Valor) -> Self {
        Self {
            nome: v.nome.clone(),
            tipo: v.tipo,
            descricao: v.descricao.clone(),
            hosts_permitidos: v.hosts_permitidos.clone(),
            criado_por: v.criado_por.clone(),
            criado_em: v.criado_em.clone(),
            atualizado_em: v.atualizado_em.clone(),
            usado_em: v.usado_em.clone(),
        }
    }
}

/// Dados para criação de um novo Value.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct NovoValor {
    pub nome: String,
    pub tipo: TipoValor,
    pub valor: ValorSecreto,
    pub descricao: String,
    pub hosts_permitidos: Vec<String>,
}

/// Dados parciais para alteração de um Value existente.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct AlteracaoValor {
    pub tipo: Option<TipoValor>,
    pub valor: Option<ValorSecreto>,
    pub descricao: Option<String>,
    pub hosts_permitidos: Option<Vec<String>>,
}

#[cfg(test)]
mod testes {
    use super::*;

    #[test]
    fn nomes_validos() {
        assert!(validar_nome("A").is_ok());
        assert!(validar_nome("_x").is_ok());
        assert!(validar_nome("ABC_123").is_ok());
        assert!(validar_nome("a_123_XYZ").is_ok());

        let nome_64 = "a".repeat(64);
        assert!(validar_nome(&nome_64).is_ok());
    }

    #[test]
    fn nomes_invalidos() {
        assert!(validar_nome("1A").is_err());
        assert!(validar_nome("a-b").is_err());
        assert!(validar_nome("").is_err());
        assert!(validar_nome("com espaço").is_err());
        assert!(validar_nome("com.ponto").is_err());

        let nome_65 = "a".repeat(65);
        assert!(validar_nome(&nome_65).is_err());
    }

    #[test]
    fn debug_do_segredo_nao_contem_o_valor() {
        let segredo = Segredo {
            id: "teste-id".to_string(),
            nome: "MEU_TOKEN".to_string(),
            tipo: TipoSegredo::Bearer,
            usuario: Some(ValorSecreto::novo("meu_usuario_secreto")),
            valor: ValorSecreto::novo("valor-de-teste-0000000000000001"),
            descricao: "token para testes".to_string(),
            hosts_permitidos: vec!["api.exemplo.com".to_string()],
            qualquer_host: false,
            acesso_total: false,
            http_localhost: false,
            posicao_url: false,
            posicao_corpo: false,
            aprovacao: Aprovacao::Never,
            criado_em: "2026-11-13T00:00:00.000Z".to_string(),
            atualizado_em: "2026-11-13T00:00:00.000Z".to_string(),
            usado_em: None,
        };

        let debug_str = format!("{segredo:?}");
        assert!(debug_str.contains("***"));
        assert!(!debug_str.contains("valor-de-teste-0000000000000001"));
        assert!(!debug_str.contains("meu_usuario_secreto"));
    }

    #[test]
    fn serializacao_e_deserializacao_valor_secreto() {
        let original = ValorSecreto::novo("segredo-123");
        let json = serde_json::to_string(&original).unwrap();
        assert_eq!(json, "\"segredo-123\"");

        let recuperado: ValorSecreto = serde_json::from_str(&json).unwrap();
        assert_eq!(recuperado.expor(), "segredo-123");
    }

    #[test]
    fn resumo_nao_contem_valor_nem_usuario() {
        let segredo = Segredo {
            id: "id-123".to_string(),
            nome: "MEU_BASIC".to_string(),
            tipo: TipoSegredo::Basic,
            usuario: Some(ValorSecreto::novo("admin")),
            valor: ValorSecreto::novo("senha-super-secreta"),
            descricao: "credencial".to_string(),
            hosts_permitidos: vec![],
            qualquer_host: false,
            acesso_total: false,
            http_localhost: false,
            posicao_url: false,
            posicao_corpo: false,
            aprovacao: Aprovacao::Always,
            criado_em: "2026-11-13T00:00:00.000Z".to_string(),
            atualizado_em: "2026-11-13T00:00:00.000Z".to_string(),
            usado_em: None,
        };

        let resumo = SegredoResumo::from(&segredo);
        assert_eq!(resumo.nome, "MEU_BASIC");
        assert!(resumo.tem_usuario);

        let json = serde_json::to_string(&resumo).unwrap();
        assert!(!json.contains("senha-super-secreta"));
        assert!(!json.contains("admin"));
    }
}
