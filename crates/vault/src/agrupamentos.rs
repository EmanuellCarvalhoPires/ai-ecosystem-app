//! Modelos, tipos predefinidos e validações de Agrupamentos do cofre.

use std::collections::HashSet;

use serde::{Deserialize, Serialize};

use crate::erros::{ErroSegredos, ResultadoSegredos};
use crate::modelo::{validar_nome, TipoValor, ValorSecreto};

/// Nível de sensibilidade de um campo dentro de um agrupamento.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Sensibilidade {
    Token,
    DadoPessoal,
    Visivel,
}

/// Definição de um campo dentro de um tipo de agrupamento.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CampoTipo {
    pub chave: String,
    pub rotulo: String,
    pub tipo_valor: TipoValor,
    pub sensibilidade_padrao: Sensibilidade,
    pub obrigatorio: bool,
    pub descricao: String,
}

/// Definição de um tipo de agrupamento (predefinido ou personalizado).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DefinicaoTipo {
    pub id: String,
    pub nome: String,
    pub descricao: String,
    pub predefinido: bool,
    pub campos: Vec<CampoTipo>,
}

/// Retorna os 4 tipos de agrupamento predefinidos do cofre.
pub fn tipos_predefinidos() -> Vec<DefinicaoTipo> {
    vec![
        DefinicaoTipo {
            id: "empresa".to_string(),
            nome: "Empresa".to_string(),
            descricao: "Dados cadastrais e de contato de uma empresa.".to_string(),
            predefinido: true,
            campos: vec![
                CampoTipo {
                    chave: "razao_social".to_string(),
                    rotulo: "Razão social".to_string(),
                    tipo_valor: TipoValor::Texto,
                    sensibilidade_padrao: Sensibilidade::Visivel,
                    obrigatorio: true,
                    descricao: "Razão social da empresa.".to_string(),
                },
                CampoTipo {
                    chave: "nome_fantasia".to_string(),
                    rotulo: "Nome fantasia".to_string(),
                    tipo_valor: TipoValor::Texto,
                    sensibilidade_padrao: Sensibilidade::Visivel,
                    obrigatorio: false,
                    descricao: "Nome fantasia ou comercial da empresa.".to_string(),
                },
                CampoTipo {
                    chave: "cnpj".to_string(),
                    rotulo: "CNPJ".to_string(),
                    tipo_valor: TipoValor::Texto,
                    sensibilidade_padrao: Sensibilidade::DadoPessoal,
                    obrigatorio: false,
                    descricao: "Cadastro Nacional da Pessoa Jurídica.".to_string(),
                },
                CampoTipo {
                    chave: "email".to_string(),
                    rotulo: "E-mail".to_string(),
                    tipo_valor: TipoValor::Email,
                    sensibilidade_padrao: Sensibilidade::DadoPessoal,
                    obrigatorio: false,
                    descricao: "E-mail principal de contato da empresa.".to_string(),
                },
                CampoTipo {
                    chave: "telefone".to_string(),
                    rotulo: "Telefone".to_string(),
                    tipo_valor: TipoValor::Texto,
                    sensibilidade_padrao: Sensibilidade::DadoPessoal,
                    obrigatorio: false,
                    descricao: "Telefone de contato da empresa.".to_string(),
                },
                CampoTipo {
                    chave: "endereco".to_string(),
                    rotulo: "Endereço".to_string(),
                    tipo_valor: TipoValor::Texto,
                    sensibilidade_padrao: Sensibilidade::DadoPessoal,
                    obrigatorio: false,
                    descricao: "Endereço completo da empresa.".to_string(),
                },
            ],
        },
        DefinicaoTipo {
            id: "pessoa".to_string(),
            nome: "Pessoa".to_string(),
            descricao: "Dados pessoais e de contato de uma pessoa.".to_string(),
            predefinido: true,
            campos: vec![
                CampoTipo {
                    chave: "nome_completo".to_string(),
                    rotulo: "Nome completo".to_string(),
                    tipo_valor: TipoValor::Texto,
                    sensibilidade_padrao: Sensibilidade::DadoPessoal,
                    obrigatorio: true,
                    descricao: "Nome completo da pessoa.".to_string(),
                },
                CampoTipo {
                    chave: "cpf".to_string(),
                    rotulo: "CPF".to_string(),
                    tipo_valor: TipoValor::Texto,
                    sensibilidade_padrao: Sensibilidade::DadoPessoal,
                    obrigatorio: false,
                    descricao: "Cadastro de Pessoas Físicas.".to_string(),
                },
                CampoTipo {
                    chave: "email".to_string(),
                    rotulo: "E-mail".to_string(),
                    tipo_valor: TipoValor::Email,
                    sensibilidade_padrao: Sensibilidade::DadoPessoal,
                    obrigatorio: false,
                    descricao: "E-mail pessoal ou corporativo.".to_string(),
                },
                CampoTipo {
                    chave: "telefone".to_string(),
                    rotulo: "Telefone".to_string(),
                    tipo_valor: TipoValor::Texto,
                    sensibilidade_padrao: Sensibilidade::DadoPessoal,
                    obrigatorio: false,
                    descricao: "Telefone de contato.".to_string(),
                },
                CampoTipo {
                    chave: "cargo".to_string(),
                    rotulo: "Cargo".to_string(),
                    tipo_valor: TipoValor::Texto,
                    sensibilidade_padrao: Sensibilidade::Visivel,
                    obrigatorio: false,
                    descricao: "Cargo ou função exercida.".to_string(),
                },
            ],
        },
        DefinicaoTipo {
            id: "credencial_api".to_string(),
            nome: "Credencial de API".to_string(),
            descricao: "Credencial para APIs externas no formato JSON ENV-1 (custom auth inspirado no n8n)."
                .to_string(),
            predefinido: true,
            campos: vec![
                CampoTipo {
                    chave: "url_base".to_string(),
                    rotulo: "URL base".to_string(),
                    tipo_valor: TipoValor::Url,
                    sensibilidade_padrao: Sensibilidade::Visivel,
                    obrigatorio: false,
                    descricao: "URL base do serviço ou API.".to_string(),
                },
                CampoTipo {
                    chave: "auth_json".to_string(),
                    rotulo: "Autenticação (JSON ENV-1)".to_string(),
                    tipo_valor: TipoValor::Json,
                    sensibilidade_padrao: Sensibilidade::Token,
                    obrigatorio: true,
                    descricao: "Configuração custom auth em JSON no formato ENV-1 inspirado no n8n."
                        .to_string(),
                },
                CampoTipo {
                    chave: "hosts_permitidos".to_string(),
                    rotulo: "Hosts permitidos".to_string(),
                    tipo_valor: TipoValor::Texto,
                    sensibilidade_padrao: Sensibilidade::Visivel,
                    obrigatorio: false,
                    descricao: "Lista de hosts autorizados para envio desta credencial."
                        .to_string(),
                },
            ],
        },
        DefinicaoTipo {
            id: "livre".to_string(),
            nome: "Livre".to_string(),
            descricao: "Agrupamento livre sem esquema fixo de campos.".to_string(),
            predefinido: true,
            campos: Vec::new(),
        },
    ]
}

/// Campo armazenado dentro de um agrupamento no cofre.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CampoAgrupamento {
    pub chave: String,
    pub rotulo: String,
    pub tipo_valor: TipoValor,
    pub sensibilidade: Sensibilidade,
    pub valor: ValorSecreto,
    pub descricao: String,
}

/// Agrupamento completo armazenado no cofre.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Agrupamento {
    pub id: String,
    pub nome: String,
    pub tipo_id: String,
    pub descricao: String,
    pub campos: Vec<CampoAgrupamento>,
    pub criado_em: String,
    pub atualizado_em: String,
}

/// Campo de entrada na criação de um agrupamento.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct NovoCampoAgrupamento {
    pub chave: String,
    pub rotulo: String,
    pub tipo_valor: TipoValor,
    pub sensibilidade: Sensibilidade,
    pub valor: ValorSecreto,
    #[serde(default)]
    pub descricao: String,
}

/// Campo de entrada na edição de um agrupamento.
/// Quando `valor` é `None` e a chave já existe, o valor secreto anterior é preservado.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AlteracaoCampoAgrupamento {
    pub chave: String,
    pub rotulo: String,
    pub tipo_valor: TipoValor,
    pub sensibilidade: Sensibilidade,
    #[serde(default)]
    pub valor: Option<ValorSecreto>,
    #[serde(default)]
    pub descricao: String,
}

/// Dados de entrada para criação de um agrupamento.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct NovoAgrupamento {
    pub nome: String,
    pub tipo_id: String,
    #[serde(default)]
    pub descricao: String,
    #[serde(default)]
    pub campos: Vec<NovoCampoAgrupamento>,
}

/// Dados parciais para edição de um agrupamento existente.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct AlteracaoAgrupamento {
    pub nome: Option<String>,
    pub tipo_id: Option<String>,
    pub descricao: Option<String>,
    pub campos: Option<Vec<AlteracaoCampoAgrupamento>>,
}

/// Dados de entrada para criação de um tipo de agrupamento personalizado.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct NovoTipoAgrupamento {
    pub id: String,
    pub nome: String,
    #[serde(default)]
    pub descricao: String,
    #[serde(default)]
    pub campos: Vec<CampoTipo>,
}

/// Resumo seguro de um campo de agrupamento.
/// Nunca expõe valores de campos com sensibilidade `Token` ou `DadoPessoal`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CampoResumo {
    pub chave: String,
    pub rotulo: String,
    pub tipo_valor: TipoValor,
    pub sensibilidade: Sensibilidade,
    pub preenchido: bool,
    pub valor_visivel: Option<String>,
    pub descricao: String,
}

impl From<&CampoAgrupamento> for CampoResumo {
    fn from(c: &CampoAgrupamento) -> Self {
        let preenchido = !c.valor.expor().is_empty();
        let valor_visivel = match c.sensibilidade {
            Sensibilidade::Visivel if preenchido => Some(c.valor.expor().to_string()),
            Sensibilidade::Visivel | Sensibilidade::Token | Sensibilidade::DadoPessoal => None,
        };
        Self {
            chave: c.chave.clone(),
            rotulo: c.rotulo.clone(),
            tipo_valor: c.tipo_valor,
            sensibilidade: c.sensibilidade,
            preenchido,
            valor_visivel,
            descricao: c.descricao.clone(),
        }
    }
}

/// Resumo seguro de um agrupamento (nunca expõe valores secretos nem dados pessoais).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AgrupamentoResumo {
    pub id: String,
    pub nome: String,
    pub tipo_id: String,
    pub descricao: String,
    pub campos: Vec<CampoResumo>,
    pub criado_em: String,
    pub atualizado_em: String,
}

impl From<&Agrupamento> for AgrupamentoResumo {
    fn from(a: &Agrupamento) -> Self {
        Self {
            id: a.id.clone(),
            nome: a.nome.clone(),
            tipo_id: a.tipo_id.clone(),
            descricao: a.descricao.clone(),
            campos: a.campos.iter().map(CampoResumo::from).collect(),
            criado_em: a.criado_em.clone(),
            atualizado_em: a.atualizado_em.clone(),
        }
    }
}

/// Valida que todas as chaves seguem `validar_nome` e não há duplicidade (case-insensitive).
pub fn validar_chaves_sem_duplicidade<'a>(
    chaves: impl IntoIterator<Item = &'a str>,
) -> ResultadoSegredos<()> {
    let mut vistas = HashSet::new();
    for chave in chaves {
        validar_nome(chave)?;
        let normalizada = chave.to_ascii_lowercase();
        if !vistas.insert(normalizada) {
            return Err(ErroSegredos::CampoRepetido(chave.to_string()));
        }
    }
    Ok(())
}

/// Valida o conteúdo JSON quando o tipo do campo é `TipoValor::Json` e o valor não está vazio.
pub fn validar_campo_json(
    chave: &str,
    tipo_valor: TipoValor,
    valor: &ValorSecreto,
) -> ResultadoSegredos<()> {
    if tipo_valor == TipoValor::Json && !valor.expor().trim().is_empty() {
        serde_json::from_str::<serde_json::Value>(valor.expor()).map_err(|e| {
            ErroSegredos::JsonInvalido {
                campo: chave.to_string(),
                detalhe: e.to_string(),
            }
        })?;
    }
    Ok(())
}

/// Valida identificador, nome de exibição e chaves de campos de uma definição de tipo.
pub fn validar_definicao_tipo(id: &str, nome: &str, campos: &[CampoTipo]) -> ResultadoSegredos<()> {
    validar_nome(id)?;
    if nome.trim().is_empty() {
        return Err(ErroSegredos::NomeInvalido(nome.to_string()));
    }
    validar_chaves_sem_duplicidade(campos.iter().map(|c| c.chave.as_str()))
}

/// Coleta recursivamente todos os valores de string folha de um texto JSON válido.
/// Retorna lista vazia se o texto não for JSON válido.
pub fn extrair_strings_json(texto: &str) -> Vec<String> {
    let Ok(valor) = serde_json::from_str::<serde_json::Value>(texto) else {
        return Vec::new();
    };
    let mut saida = Vec::new();
    coletar_strings_json(&valor, &mut saida);
    saida
}

fn coletar_strings_json(valor: &serde_json::Value, saida: &mut Vec<String>) {
    match valor {
        serde_json::Value::String(s) => saida.push(s.clone()),
        serde_json::Value::Array(itens) => {
            for item in itens {
                coletar_strings_json(item, saida);
            }
        }
        serde_json::Value::Object(mapa) => {
            for (_, v) in mapa {
                coletar_strings_json(v, saida);
            }
        }
        serde_json::Value::Null | serde_json::Value::Bool(_) | serde_json::Value::Number(_) => {}
    }
}

#[cfg(test)]
mod testes {
    use super::*;

    #[test]
    fn extrair_strings_json_coleta_folhas_recursivamente() {
        let json = r#"{
            "headers": {
                "Authorization": "Bearer segredo_abc_123",
                "X-Tenant": "acme"
            },
            "tags": ["um", "dois", 42, true, null],
            "aninhado": [{"token": "chave_aninhada_999"}]
        }"#;
        let strings = extrair_strings_json(json);
        assert_eq!(
            strings,
            vec![
                "Bearer segredo_abc_123",
                "acme",
                "um",
                "dois",
                "chave_aninhada_999"
            ]
        );
        assert!(extrair_strings_json("{invalido").is_empty());
    }

    #[test]
    fn validar_chaves_recusa_duplicadas_case_insensitive() {
        assert!(validar_chaves_sem_duplicidade(["chave_a", "chave_b"]).is_ok());
        let err = validar_chaves_sem_duplicidade(["Email", "email"]).unwrap_err();
        assert!(matches!(err, ErroSegredos::CampoRepetido(_)));
    }
}
