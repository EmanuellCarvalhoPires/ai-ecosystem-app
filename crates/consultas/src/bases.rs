//! Bases do Obsidian (arquivos .base): lê o YAML, filtra os arquivos do índice, escolhe as colunas
//! e ordena. Só a visão em tabela é suportada; fórmulas e recursos não suportados viram avisos.

use std::cmp::Ordering;

use ai_ecosystem_index::cofre::IndiceCofre;
use serde::Serialize;
use serde_yaml::Value as Yaml;

use crate::analisador::analisar_expressao;
use crate::avaliador::{avaliar_na_nota, OpcoesExecucao};
use crate::sintaxe::Expr;
use crate::valores::{comparar, para_saida, verdadeiro, Valor, ValorSaida};

/// Máximo de linhas no resultado.
const MAXIMO_LINHAS: usize = 5000;

/// Nome e tipo de uma visão da base.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct ResumoVisao {
    pub nome: String,
    pub tipo: String,
}

/// Coluna da tabela: o id (expressão) e o rótulo exibido.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct ColunaBase {
    pub id: String,
    pub rotulo: String,
}

/// Linha da tabela: o arquivo e o valor de cada coluna.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct LinhaBase {
    pub caminho: String,
    pub valores: Vec<ValorSaida>,
}

/// Resultado de uma base, pronto para a interface.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct ResultadoBase {
    pub visoes: Vec<ResumoVisao>,
    pub visao: Option<String>,
    pub colunas: Vec<ColunaBase>,
    pub linhas: Vec<LinhaBase>,
    pub total: usize,
    pub filtros: Vec<String>,
    pub avisos: Vec<String>,
    pub erro: Option<String>,
}

impl ResultadoBase {
    fn com_erro(mensagem: String) -> Self {
        Self {
            visoes: Vec::new(),
            visao: None,
            colunas: Vec::new(),
            linhas: Vec::new(),
            total: 0,
            filtros: Vec::new(),
            avisos: Vec::new(),
            erro: Some(mensagem),
        }
    }
}

/// Avisos sem repetição, na ordem em que aparecem.
#[derive(Default)]
struct Avisos(Vec<String>);

impl Avisos {
    fn adicionar(&mut self, aviso: String) {
        if !self.0.contains(&aviso) {
            self.0.push(aviso);
        }
    }
}

/// Dados fixos da execução.
struct Contexto<'a> {
    indice: &'a IndiceCofre,
    origem: &'a str,
    opcoes: &'a OpcoesExecucao<'a>,
}

/// Filtro já analisado.
enum Filtro {
    /// Filtro ignorado (conta como verdadeiro).
    Sempre,
    Expressao {
        texto: String,
        expr: Expr,
    },
    Todos(Vec<Filtro>),
    Algum(Vec<Filtro>),
    Nenhum(Vec<Filtro>),
}

fn compilar_filtro(yaml: &Yaml, avisos: &mut Avisos) -> Filtro {
    match yaml {
        Yaml::String(texto) => match analisar_expressao(texto) {
            Ok(expr) => Filtro::Expressao {
                texto: texto.clone(),
                expr,
            },
            Err(erro) => {
                avisos.adicionar(format!("Filtro ignorado: {texto} ({erro})."));
                Filtro::Sempre
            }
        },
        Yaml::Mapping(mapa) => {
            let achado = mapa.iter().find_map(|(chave, valor)| {
                let nome = chave.as_str()?;
                matches!(nome, "and" | "or" | "not").then_some((nome, valor))
            });
            if let Some((nome, Yaml::Sequence(itens))) = achado {
                let filhos: Vec<Filtro> = itens
                    .iter()
                    .map(|item| compilar_filtro(item, avisos))
                    .collect();
                return match nome {
                    "and" => Filtro::Todos(filhos),
                    "or" => Filtro::Algum(filhos),
                    _ => Filtro::Nenhum(filhos),
                };
            }
            avisos.adicionar("Filtro em formato desconhecido ignorado.".to_string());
            Filtro::Sempre
        }
        _ => {
            avisos.adicionar("Filtro em formato desconhecido ignorado.".to_string());
            Filtro::Sempre
        }
    }
}

fn descrever_filtro(filtro: &Filtro) -> Option<String> {
    match filtro {
        Filtro::Sempre => None,
        Filtro::Expressao { texto, .. } => Some(texto.trim().to_string()),
        Filtro::Todos(filhos) => {
            let partes: Vec<String> = filhos.iter().filter_map(descrever_filtro).collect();
            (!partes.is_empty()).then(|| partes.join(" E "))
        }
        Filtro::Algum(filhos) => {
            let partes: Vec<String> = filhos.iter().filter_map(descrever_filtro).collect();
            (!partes.is_empty()).then(|| partes.join(" OU "))
        }
        Filtro::Nenhum(filhos) => {
            let partes: Vec<String> = filhos.iter().filter_map(descrever_filtro).collect();
            (!partes.is_empty()).then(|| format!("NÃO ({})", partes.join(", ")))
        }
    }
}

fn passa_filtro(filtro: &Filtro, ctx: &Contexto<'_>, caminho: &str, avisos: &mut Avisos) -> bool {
    match filtro {
        Filtro::Sempre => true,
        Filtro::Expressao { texto, expr } => {
            match avaliar_na_nota(expr, ctx.indice, caminho, ctx.origem, ctx.opcoes) {
                Ok(valor) => verdadeiro(&valor),
                Err(erro) => {
                    avisos.adicionar(format!("Filtro ignorado: {texto} ({erro})."));
                    true
                }
            }
        }
        Filtro::Todos(filhos) => filhos
            .iter()
            .all(|filho| passa_filtro(filho, ctx, caminho, avisos)),
        Filtro::Algum(filhos) => filhos
            .iter()
            .any(|filho| passa_filtro(filho, ctx, caminho, avisos)),
        Filtro::Nenhum(filhos) => !filhos
            .iter()
            .any(|filho| passa_filtro(filho, ctx, caminho, avisos)),
    }
}

/// Expressão de uma coluna ou chave de ordenação; None quando não dá para avaliar.
fn compilar_propriedade(id: &str, avisos: &mut Avisos) -> Option<Expr> {
    if let Some(nome) = id.strip_prefix("formula.") {
        avisos.adicionar(format!("Fórmulas ainda não são suportadas no app: {nome}."));
        return None;
    }
    match analisar_expressao(id) {
        Ok(expr) => Some(expr),
        Err(erro) => {
            avisos.adicionar(format!("Propriedade ignorada: {id} ({erro})."));
            None
        }
    }
}

fn valor_da_propriedade(
    expr: Option<&Expr>,
    id: &str,
    ctx: &Contexto<'_>,
    caminho: &str,
    avisos: &mut Avisos,
) -> Valor {
    let Some(expr) = expr else {
        return Valor::Nulo;
    };
    match avaliar_na_nota(expr, ctx.indice, caminho, ctx.origem, ctx.opcoes) {
        Ok(valor) => valor,
        Err(erro) => {
            avisos.adicionar(format!("Propriedade ignorada: {id} ({erro})."));
            Valor::Nulo
        }
    }
}

/// Rótulo das colunas padrão do Obsidian; as outras mostram o id sem o prefixo "note.".
fn rotulo_padrao(id: &str) -> String {
    let conhecido = match id {
        "file.name" => "Nome do arquivo",
        "file.path" => "Caminho",
        "file.folder" => "Pasta",
        "file.ext" => "Extensão",
        "file.mtime" => "Modificado em",
        "file.ctime" => "Criado em",
        "file.size" => "Tamanho",
        "file.tags" => "Tags",
        _ => return id.strip_prefix("note.").unwrap_or(id).to_string(),
    };
    conhecido.to_string()
}

/// Ordenação pedida pela visão.
struct Ordem {
    id: String,
    expr: Option<Expr>,
    decrescente: bool,
}

/// Avisa das chaves do mapa que não estão em `conhecidas`.
fn avisar_chaves_desconhecidas(yaml: &Yaml, conhecidas: &[&str], avisos: &mut Avisos) {
    let Yaml::Mapping(mapa) = yaml else {
        return;
    };
    for chave in mapa.keys() {
        if let Some(nome) = chave.as_str() {
            if !conhecidas.contains(&nome) {
                avisos.adicionar(format!(
                    "Recurso da base ainda não suportado no app: {nome}."
                ));
            }
        }
    }
}

fn texto_da_chave(visao: &Yaml, chave: &str) -> Option<String> {
    visao.get(chave).and_then(Yaml::as_str).map(str::to_string)
}

/// Executa a base: `texto_yaml` é o conteúdo do .base, `caminho_base` é a base (usada como
/// `this`) e `visao` o nome da visão a mostrar (a primeira se não existir).
pub fn executar_base(
    texto_yaml: &str,
    indice: &IndiceCofre,
    caminho_base: &str,
    visao: Option<&str>,
    opcoes: &OpcoesExecucao<'_>,
) -> ResultadoBase {
    let raiz: Yaml = match serde_yaml::from_str(texto_yaml) {
        Ok(raiz) => raiz,
        Err(erro) => return ResultadoBase::com_erro(format!("Não consegui ler a base: {erro}")),
    };
    if !matches!(raiz, Yaml::Mapping(_) | Yaml::Null) {
        return ResultadoBase::com_erro(
            "Não consegui ler a base: o conteúdo não é um mapa YAML.".to_string(),
        );
    }
    let mut avisos = Avisos::default();
    avisar_chaves_desconhecidas(
        &raiz,
        &["filters", "formulas", "properties", "views"],
        &mut avisos,
    );

    // Visões.
    let mut lista: Vec<Yaml> = match raiz.get("views") {
        Some(Yaml::Sequence(itens)) => itens.clone(),
        _ => Vec::new(),
    };
    if lista.is_empty() {
        lista.push(Yaml::Mapping(serde_yaml::Mapping::new()));
    }
    let resumos: Vec<ResumoVisao> = lista
        .iter()
        .map(|v| ResumoVisao {
            nome: texto_da_chave(v, "name").unwrap_or_else(|| "Tabela".to_string()),
            tipo: texto_da_chave(v, "type").unwrap_or_else(|| "table".to_string()),
        })
        .collect();
    let escolhida = visao
        .and_then(|nome| resumos.iter().position(|r| r.nome == nome))
        .unwrap_or(0);
    let resumo = resumos[escolhida].clone();
    let definicao = &lista[escolhida];

    if resumo.tipo != "table" {
        avisos.adicionar(format!(
            "A visão do tipo {} aparece como tabela no app.",
            resumo.tipo
        ));
    }
    avisar_chaves_desconhecidas(
        definicao,
        &["type", "name", "filters", "order", "sort", "limit"],
        &mut avisos,
    );

    let ctx = Contexto {
        indice,
        origem: caminho_base,
        opcoes,
    };

    // Filtros: os de topo e os da visão.
    let filtros: Vec<Filtro> = [raiz.get("filters"), definicao.get("filters")]
        .into_iter()
        .flatten()
        .map(|f| compilar_filtro(f, &mut avisos))
        .collect();
    let filtros_descritos: Vec<String> = filtros.iter().filter_map(descrever_filtro).collect();
    let mut caminhos: Vec<&String> = Vec::new();
    for caminho in indice.arquivos().keys() {
        if filtros
            .iter()
            .all(|filtro| passa_filtro(filtro, &ctx, caminho, &mut avisos))
        {
            caminhos.push(caminho);
        }
    }

    // Colunas.
    let propriedades = raiz.get("properties");
    let ids: Vec<String> = match definicao.get("order") {
        Some(Yaml::Sequence(itens)) => {
            let mut ids = Vec::new();
            for item in itens {
                match item.as_str() {
                    Some(id) => ids.push(id.to_string()),
                    None => {
                        avisos.adicionar("Coluna em formato desconhecido ignorada.".to_string())
                    }
                }
            }
            ids
        }
        _ => vec!["file.name".to_string()],
    };
    let colunas: Vec<ColunaBase> = ids
        .iter()
        .map(|id| {
            let nome_exibido = propriedades
                .and_then(|p| p.get(id.as_str()))
                .and_then(|p| p.get("displayName"))
                .and_then(Yaml::as_str);
            ColunaBase {
                id: id.clone(),
                rotulo: nome_exibido.map_or_else(|| rotulo_padrao(id), str::to_string),
            }
        })
        .collect();
    let expressoes: Vec<Option<Expr>> = ids
        .iter()
        .map(|id| compilar_propriedade(id, &mut avisos))
        .collect();

    // Ordenação.
    let mut ordens: Vec<Ordem> = Vec::new();
    if let Some(Yaml::Sequence(itens)) = definicao.get("sort") {
        for item in itens {
            let Some(id) = texto_da_chave(item, "property") else {
                avisos.adicionar("Ordenação em formato desconhecido ignorada.".to_string());
                continue;
            };
            let decrescente = texto_da_chave(item, "direction")
                .is_some_and(|direcao| direcao.eq_ignore_ascii_case("desc"));
            let expr = compilar_propriedade(&id, &mut avisos);
            ordens.push(Ordem {
                id,
                expr,
                decrescente,
            });
        }
    }
    let mut itens: Vec<(&String, Vec<Valor>)> = caminhos
        .into_iter()
        .map(|caminho| {
            let chaves = ordens
                .iter()
                .map(|o| valor_da_propriedade(o.expr.as_ref(), &o.id, &ctx, caminho, &mut avisos))
                .collect();
            (caminho, chaves)
        })
        .collect();
    if !ordens.is_empty() {
        itens.sort_by(|a, b| {
            for (i, ordem) in ordens.iter().enumerate() {
                let mut resultado = comparar(&a.1[i], &b.1[i]);
                if ordem.decrescente {
                    resultado = resultado.reverse();
                }
                if resultado != Ordering::Equal {
                    return resultado;
                }
            }
            Ordering::Equal
        });
    }

    // Limites.
    let total = itens.len();
    let limite_da_visao = definicao
        .get("limit")
        .and_then(Yaml::as_u64)
        .and_then(|n| usize::try_from(n).ok());
    if let Some(limite) = limite_da_visao {
        itens.truncate(limite);
    }
    if itens.len() > MAXIMO_LINHAS {
        itens.truncate(MAXIMO_LINHAS);
        avisos.adicionar("Mostrando só as primeiras 5.000 linhas.".to_string());
    }

    // Valores das colunas.
    let linhas: Vec<LinhaBase> = itens
        .into_iter()
        .map(|(caminho, _)| {
            let valores = ids
                .iter()
                .zip(&expressoes)
                .map(|(id, expr)| {
                    para_saida(&valor_da_propriedade(
                        expr.as_ref(),
                        id,
                        &ctx,
                        caminho,
                        &mut avisos,
                    ))
                })
                .collect();
            LinhaBase {
                caminho: caminho.clone(),
                valores,
            }
        })
        .collect();

    ResultadoBase {
        visoes: resumos,
        visao: Some(resumo.nome),
        colunas,
        linhas,
        total,
        filtros: filtros_descritos,
        avisos: avisos.0,
        erro: None,
    }
}
