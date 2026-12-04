//! Sintaxe `{{group:Grupo:campo}}` (e a forma antiga `{{Grupo.campo}}`), filtros de formatação, validação/resolução e
//! geração de metadados seguros para a IA (`list_groups`).

use std::fmt;
use std::sync::LazyLock;

use regex::Regex;
use serde::{Deserialize, Serialize};
use serde_json::{json, Map, Value};
use zeroize::Zeroizing;

use crate::agrupamentos::{Agrupamento, CampoAgrupamento, Sensibilidade};
use crate::modelo::TipoValor;

static REGEX_REFERENCIA: LazyLock<Option<Regex>> = LazyLock::new(|| {
    Regex::new(
        r"\{\{\s*([A-Za-z_][A-Za-z0-9_]{0,63})\.([A-Za-z_][A-Za-z0-9_]{0,63})((?:\s*\|\s*[A-Za-z_][A-Za-z0-9_]*)*)\s*\}\}",
    )
    .ok()
});

/// Forma de três níveis `{{group:Grupo:campo | filtro}}` (AIE-53), equivalente a `{{Grupo.campo}}`.
static REGEX_REFERENCIA_GROUP: LazyLock<Option<Regex>> = LazyLock::new(|| {
    Regex::new(
        r"\{\{\s*(?i:group)\s*:\s*([A-Za-z_][A-Za-z0-9_]{0,63})\s*:\s*([A-Za-z_][A-Za-z0-9_]{0,63})((?:\s*\|\s*[A-Za-z_][A-Za-z0-9_]*)*)\s*\}\}",
    )
    .ok()
});

/// Filtros de formatação suportados na sintaxe `{{Grupo.campo | filtro}}`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Filtro {
    SemPontuacao,
    Maiusculo,
    Lista,
    ListaItens,
}

impl Filtro {
    /// Resolve o filtro a partir do nome informado na sintaxe (sem diferenciar maiúsculas/minúsculas).
    pub fn de_nome(nome: &str) -> Option<Self> {
        match nome.trim().to_ascii_lowercase().as_str() {
            "sem_pontuacao" => Some(Self::SemPontuacao),
            "maiusculo" => Some(Self::Maiusculo),
            "lista" => Some(Self::Lista),
            "lista_itens" => Some(Self::ListaItens),
            _ => None,
        }
    }

    /// Nome canônico do filtro usado na sintaxe.
    pub fn nome(&self) -> &'static str {
        match self {
            Self::SemPontuacao => "sem_pontuacao",
            Self::Maiusculo => "maiusculo",
            Self::Lista => "lista",
            Self::ListaItens => "lista_itens",
        }
    }

    /// Aplica o filtro ao valor informado.
    pub fn aplicar(&self, valor: &str) -> String {
        match self {
            Self::SemPontuacao => valor.chars().filter(|c| c.is_alphanumeric()).collect(),
            Self::Maiusculo => valor.to_uppercase(),
            Self::Lista => separar_itens_lista(valor).join(", "),
            Self::ListaItens => separar_itens_lista(valor)
                .into_iter()
                .map(|item| format!("- {item}"))
                .collect::<Vec<String>>()
                .join("\n"),
        }
    }
}

fn separar_itens_lista(valor: &str) -> Vec<&str> {
    valor
        .split([',', ';', '\n'])
        .map(str::trim)
        .filter(|item| !item.is_empty())
        .collect()
}

/// Metadado descritivo de um filtro disponível para exibição à IA.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub struct InfoFiltro {
    pub nome: &'static str,
    pub descricao: &'static str,
    pub exemplo: &'static str,
}

/// Retorna a lista completa dos 4 filtros disponíveis com nome, descrição e exemplo.
pub fn todos_filtros() -> Vec<InfoFiltro> {
    vec![
        InfoFiltro {
            nome: "sem_pontuacao",
            descricao: "Remove pontuação, espaços e símbolos, mantendo apenas caracteres alfanuméricos.",
            exemplo: "{{group:Empresa:cnpj | sem_pontuacao}}",
        },
        InfoFiltro {
            nome: "maiusculo",
            descricao: "Converte todo o texto do valor para letras maiúsculas.",
            exemplo: "{{group:Empresa:razao_social | maiusculo}}",
        },
        InfoFiltro {
            nome: "lista",
            descricao: "Separa itens por vírgula, ponto e vírgula ou quebra de linha, limpa espaços e junta com \", \".",
            exemplo: "{{group:Empresa:socios | lista}}",
        },
        InfoFiltro {
            nome: "lista_itens",
            descricao: "Separa itens por vírgula, ponto e vírgula ou quebra de linha e formata um por linha com prefixo \"- \".",
            exemplo: "{{group:Empresa:socios | lista_itens}}",
        },
    ]
}

/// Ocorrência de uma referência `{{Grupo.campo}}` (com ou sem filtros) encontrada em um texto.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ReferenciaEncontrada {
    pub inicio: usize,
    pub fim: usize,
    pub bruto: String,
    pub grupo: String,
    pub campo: String,
    pub filtros: Vec<String>,
}

/// Encontra todas as referências de agrupamento no texto, nas duas formas aceitas:
/// `{{group:<Grupo>:<campo> | filtro}}` e a antiga `{{<Grupo>.<campo> | filtro}}`.
/// A forma antiga ignora placeholders com `:` (como `{{secret:...}}` ou `{{value:...}}`).
pub fn encontrar_referencias(texto: &str) -> Vec<ReferenciaEncontrada> {
    let mut encontradas = Vec::new();
    if let Some(re) = REGEX_REFERENCIA_GROUP.as_ref() {
        coletar(re, texto, false, &mut encontradas);
    }
    if let Some(re) = REGEX_REFERENCIA.as_ref() {
        coletar(re, texto, true, &mut encontradas);
    }
    encontradas.sort_by_key(|r| r.inicio);
    encontradas
}

fn coletar(
    re: &Regex,
    texto: &str,
    ignorar_com_dois_pontos: bool,
    encontradas: &mut Vec<ReferenciaEncontrada>,
) {
    for cap in re.captures_iter(texto) {
        let (Some(mat), Some(m_grupo), Some(m_campo)) = (cap.get(0), cap.get(1), cap.get(2)) else {
            continue;
        };
        let bruto = mat.as_str();
        if ignorar_com_dois_pontos && bruto.contains(':') {
            continue;
        }
        let filtros = cap
            .get(3)
            .map(|m| {
                m.as_str()
                    .split('|')
                    .map(str::trim)
                    .filter(|s| !s.is_empty())
                    .map(str::to_string)
                    .collect()
            })
            .unwrap_or_default();

        encontradas.push(ReferenciaEncontrada {
            inicio: mat.start(),
            fim: mat.end(),
            bruto: bruto.to_string(),
            grupo: m_grupo.as_str().to_string(),
            campo: m_campo.as_str().to_string(),
            filtros,
        });
    }
}

/// Erros de validação ou resolução de uma referência `{{Grupo.campo}}`.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error, Serialize, Deserialize)]
pub enum ErroReferencia {
    #[error("Agrupamento \"{grupo}\" não encontrado.")]
    GrupoNaoEncontrado { grupo: String },

    #[error("Campo \"{campo}\" não encontrado no agrupamento \"{grupo}\".")]
    CampoNaoEncontrado { grupo: String, campo: String },

    #[error("O campo \"{campo}\" do agrupamento \"{grupo}\" está vazio.")]
    CampoVazio { grupo: String, campo: String },

    #[error(
        "Filtro \"{filtro}\" desconhecido na referência \"{referencia}\". Filtros aceitos: sem_pontuacao, maiusculo, lista, lista_itens."
    )]
    FiltroDesconhecido { referencia: String, filtro: String },
}

/// Resultado da resolução de referências `{{Grupo.campo}}` em um texto.
#[derive(Clone, PartialEq, Eq)]
pub struct ResultadoResolucao {
    pub texto: Zeroizing<String>,
    pub chaves_usadas: Vec<String>,
    pub erros: Vec<ErroReferencia>,
}

impl fmt::Debug for ResultadoResolucao {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("ResultadoResolucao")
            .field("texto", &"***")
            .field("chaves_usadas", &self.chaves_usadas)
            .field("erros", &self.erros)
            .finish()
    }
}

/// Resolve todas as referências `{{Grupo.campo}}` válidas no texto usando os agrupamentos informados.
/// Referências inválidas são mantidas no texto original e registradas em `erros`.
pub fn resolver_referencias(texto: &str, agrupamentos: &[Agrupamento]) -> ResultadoResolucao {
    processar_referencias(texto, agrupamentos, true)
}

/// Valida todas as referências `{{Grupo.campo}}` presentes no texto sem retornar o texto expandido.
pub fn validar_referencias(texto: &str, agrupamentos: &[Agrupamento]) -> Vec<ErroReferencia> {
    processar_referencias(texto, agrupamentos, false).erros
}

fn processar_referencias(
    texto: &str,
    agrupamentos: &[Agrupamento],
    construir_texto: bool,
) -> ResultadoResolucao {
    let refs = encontrar_referencias(texto);
    if refs.is_empty() {
        return ResultadoResolucao {
            texto: Zeroizing::new(if construir_texto {
                texto.to_string()
            } else {
                String::new()
            }),
            chaves_usadas: Vec::new(),
            erros: Vec::new(),
        };
    }

    let mut saida = if construir_texto {
        Zeroizing::new(String::with_capacity(texto.len()))
    } else {
        Zeroizing::new(String::new())
    };
    let mut chaves_usadas: Vec<String> = Vec::new();
    let mut erros: Vec<ErroReferencia> = Vec::new();
    let mut cursor = 0usize;

    for r in &refs {
        if construir_texto {
            saida.push_str(&texto[cursor..r.inicio]);
        }

        match resolver_uma(r, agrupamentos, construir_texto) {
            Ok((valor_resolvido, chave_canonica)) => {
                if construir_texto {
                    saida.push_str(&valor_resolvido);
                }
                if !chaves_usadas.iter().any(|c| c == &chave_canonica) {
                    chaves_usadas.push(chave_canonica);
                }
            }
            Err(novos_erros) => {
                if construir_texto {
                    saida.push_str(&r.bruto);
                }
                erros.extend(novos_erros);
            }
        }

        cursor = r.fim;
    }

    if construir_texto {
        saida.push_str(&texto[cursor..]);
    }

    ResultadoResolucao {
        texto: saida,
        chaves_usadas,
        erros,
    }
}

fn resolver_uma(
    r: &ReferenciaEncontrada,
    agrupamentos: &[Agrupamento],
    construir_texto: bool,
) -> Result<(Zeroizing<String>, String), Vec<ErroReferencia>> {
    let Some(agrupamento) = agrupamentos
        .iter()
        .find(|a| a.nome.eq_ignore_ascii_case(&r.grupo))
    else {
        return Err(vec![ErroReferencia::GrupoNaoEncontrado {
            grupo: r.grupo.clone(),
        }]);
    };

    let Some(campo) = agrupamento
        .campos
        .iter()
        .find(|c| c.chave.eq_ignore_ascii_case(&r.campo))
    else {
        return Err(vec![ErroReferencia::CampoNaoEncontrado {
            grupo: r.grupo.clone(),
            campo: r.campo.clone(),
        }]);
    };

    let mut filtros_compilados = Vec::with_capacity(r.filtros.len());
    let mut erros_filtros = Vec::new();
    for nome_filtro in &r.filtros {
        match Filtro::de_nome(nome_filtro) {
            Some(f) => filtros_compilados.push(f),
            None => erros_filtros.push(ErroReferencia::FiltroDesconhecido {
                referencia: format!("{}.{}", r.grupo, r.campo),
                filtro: nome_filtro.clone(),
            }),
        }
    }
    if !erros_filtros.is_empty() {
        return Err(erros_filtros);
    }

    if campo.valor.expor().trim().is_empty() {
        return Err(vec![ErroReferencia::CampoVazio {
            grupo: r.grupo.clone(),
            campo: r.campo.clone(),
        }]);
    }

    let chave_canonica = format!("{}.{}", agrupamento.nome, campo.chave);
    if !construir_texto {
        return Ok((Zeroizing::new(String::new()), chave_canonica));
    }

    let mut valor = Zeroizing::new(campo.valor.expor().to_string());
    for filtro in filtros_compilados {
        valor = Zeroizing::new(filtro.aplicar(&valor));
    }
    Ok((valor, chave_canonica))
}

/// Infere o formato semântico do campo a partir da chave e do `TipoValor`.
pub fn formato_do_campo(chave: &str, tipo: TipoValor) -> &'static str {
    match tipo {
        TipoValor::Email => "e-mail",
        TipoValor::Url => "URL",
        TipoValor::Json => "JSON",
        TipoValor::Numero => "número",
        TipoValor::Senha => "secreto",
        TipoValor::Texto => {
            let k = chave.to_ascii_lowercase();
            if k.contains("cnpj") {
                "CNPJ (00.000.000/0000-00)"
            } else if k.contains("cpf") {
                "CPF (000.000.000-00)"
            } else if k.contains("telefone") || k.contains("celular") {
                "telefone"
            } else {
                "texto"
            }
        }
    }
}

/// Gera a representação segura dos agrupamentos para consumo da IA (tool `list_groups`).
///
/// Campos `Token` e `DadoPessoal` nunca expõem valor (apenas metadados); somente campos
/// `Visivel` preenchidos incluem `valor_visivel`.
pub fn metadados_para_ia(agrupamentos: &[Agrupamento], filtro_grupo: Option<&str>) -> Vec<Value> {
    let filtro_normalizado = filtro_grupo.map(str::trim).filter(|s| !s.is_empty());

    agrupamentos
        .iter()
        .filter(|ag| {
            filtro_normalizado
                .map(|nome| ag.nome.eq_ignore_ascii_case(nome))
                .unwrap_or(true)
        })
        .map(|ag| {
            let campos: Vec<Value> = ag
                .campos
                .iter()
                .map(|campo| metadado_campo_para_ia(&ag.nome, campo))
                .collect();

            json!({
                "nome": ag.nome,
                "tipo": ag.tipo_id,
                "descricao": ag.descricao,
                "campos": campos,
            })
        })
        .collect()
}

fn metadado_campo_para_ia(nome_grupo: &str, campo: &CampoAgrupamento) -> Value {
    let preenchido = !campo.valor.expor().trim().is_empty();
    let mut obj = Map::new();
    obj.insert("chave".to_string(), json!(campo.chave));
    obj.insert("rotulo".to_string(), json!(campo.rotulo));
    obj.insert("tipo".to_string(), json!(campo.tipo_valor));
    obj.insert(
        "formato".to_string(),
        json!(formato_do_campo(&campo.chave, campo.tipo_valor)),
    );
    obj.insert("sensibilidade".to_string(), json!(campo.sensibilidade));
    obj.insert("descricao".to_string(), json!(campo.descricao));
    obj.insert("preenchido".to_string(), json!(preenchido));
    obj.insert(
        "referencia".to_string(),
        json!(format!("{{{{group:{}:{}}}}}", nome_grupo, campo.chave)),
    );
    if campo.sensibilidade == Sensibilidade::Visivel && preenchido {
        obj.insert("valor_visivel".to_string(), json!(campo.valor.expor()));
    }
    Value::Object(obj)
}
