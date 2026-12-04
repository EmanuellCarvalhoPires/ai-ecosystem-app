//! Avaliador das consultas (subconjunto do DQL do Dataview) sobre o índice do cofre: monta as
//! linhas a partir do FROM, aplica WHERE, SORT, GROUP BY, FLATTEN e LIMIT na ordem escrita e
//! devolve uma lista ou uma tabela já na forma da interface.

use std::cell::RefCell;
use std::cmp::Ordering;
use std::collections::{BTreeSet, HashMap};
use std::path::Path;
use std::rc::Rc;
use std::time::UNIX_EPOCH;

use ai_ecosystem_index::cofre::IndiceCofre;
use ai_ecosystem_index::navegacao;
use serde::Serialize;

use crate::analisador::analisar_consulta;
use crate::erros::{ErroConsulta, Posicao};
use crate::funcoes::{chamar_funcao, chamar_metodo, ContextoMetodo};
use crate::lexico::{tokenizar, Token};
use crate::sintaxe::{
    Comando, Consulta, Direcao, Expr, Fonte, Literal, OperadorBinario, TipoConsulta,
};
use crate::valores::{
    comparar, data_hora_de_ms, iguais, link_de_conteudo, para_saida, texto_de, valor_do_json,
    verdadeiro, LinkValor, Valor, ValorSaida,
};

/// Máximo de linhas no resultado.
const MAXIMO_LINHAS: usize = 2000;

/// Aviso quando o resultado é cortado.
const AVISO_CORTE: &str = "Mostrando só as primeiras 2.000 linhas.";

/// Opções da execução.
pub struct OpcoesExecucao<'a> {
    /// Data de criação do arquivo (ms desde 1970) a partir do caminho relativo ao cofre.
    pub ctime_ms: &'a dyn Fn(&str) -> Option<i64>,
}

/// Data de criação lida do disco (`created()` do sistema de arquivos); erro vira None.
pub fn ctime_do_disco(pasta_cofre: &Path) -> impl Fn(&str) -> Option<i64> + '_ {
    move |caminho: &str| {
        let metadados = std::fs::metadata(pasta_cofre.join(caminho)).ok()?;
        let criado = metadados.created().ok()?;
        let duracao = criado.duration_since(UNIX_EPOCH).ok()?;
        i64::try_from(duracao.as_millis()).ok()
    }
}

/// Item de uma LIST: o link (ou a chave do grupo) e o valor da expressão, se houver.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct ItemLista {
    pub valor: ValorSaida,
    pub extra: Option<ValorSaida>,
}

/// Resultado de uma consulta, pronto para a interface.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(tag = "tipo", rename_all = "lowercase")]
pub enum ResultadoConsulta {
    Lista {
        itens: Vec<ItemLista>,
        avisos: Vec<String>,
    },
    Tabela {
        colunas: Vec<String>,
        linhas: Vec<Vec<ValorSaida>>,
        avisos: Vec<String>,
    },
    Erro {
        mensagem: String,
        posicao: Option<Posicao>,
    },
}

/// Analisa e executa a consulta. Qualquer erro (de análise ou de avaliação) vira
/// `ResultadoConsulta::Erro`.
pub fn executar_consulta(
    texto: &str,
    indice: &IndiceCofre,
    origem: &str,
    opcoes: &OpcoesExecucao<'_>,
) -> ResultadoConsulta {
    let resultado = analisar_consulta(texto).and_then(|consulta| {
        executar_interno(&consulta, indice, origem, opcoes).map_err(|f| f.para_erro(Some(texto)))
    });
    match resultado {
        Ok(resultado) => resultado,
        Err(erro) => ResultadoConsulta::Erro {
            mensagem: erro.mensagem,
            posicao: erro.posicao,
        },
    }
}

/// Executa uma consulta já analisada, a partir da nota `origem`.
pub fn executar(
    consulta: &Consulta,
    indice: &IndiceCofre,
    origem: &str,
    opcoes: &OpcoesExecucao<'_>,
) -> Result<ResultadoConsulta, ErroConsulta> {
    executar_interno(consulta, indice, origem, opcoes).map_err(|f| f.para_erro(None))
}

/// Avalia a expressão sobre a linha do arquivo `caminho` (para arquivo que não é nota, o
/// frontmatter é vazio), com `origem` como `this`.
pub fn avaliar_na_nota(
    expr: &Expr,
    indice: &IndiceCofre,
    caminho: &str,
    origem: &str,
    opcoes: &OpcoesExecucao<'_>,
) -> Result<Valor, ErroConsulta> {
    let execucao = Execucao::nova(indice, origem, opcoes, menciona_inlinks(expr));
    let linha = Linha::Nota {
        caminho: caminho.to_string(),
        extras: Vec::new(),
    };
    execucao
        .avaliar(expr, &linha)
        .map_err(|f| f.para_erro(None))
}

// ---------------------------------------------------------------------------
// Erros internos
// ---------------------------------------------------------------------------

/// Onde procurar a posição de um erro no texto da consulta.
enum Ancora {
    Funcao(String),
    Metodo(String),
}

/// Falha da avaliação; a posição é achada depois, se houver o texto da consulta.
struct Falha {
    mensagem: String,
    ancora: Option<Ancora>,
}

impl Falha {
    fn simples(mensagem: impl Into<String>) -> Self {
        Self {
            mensagem: mensagem.into(),
            ancora: None,
        }
    }

    fn com_ancora(mensagem: String, ancora: Ancora) -> Self {
        Self {
            mensagem,
            ancora: Some(ancora),
        }
    }

    fn para_erro(self, texto: Option<&str>) -> ErroConsulta {
        let posicao = match (texto, &self.ancora) {
            (Some(texto), Some(ancora)) => posicao_da_ancora(texto, ancora),
            _ => None,
        };
        ErroConsulta {
            mensagem: self.mensagem,
            posicao,
        }
    }
}

/// Posição da primeira chamada da função (ou do método) com o nome da âncora.
fn posicao_da_ancora(texto: &str, ancora: &Ancora) -> Option<Posicao> {
    let tokens = tokenizar(texto).ok()?;
    tokens.iter().enumerate().find_map(|(i, token)| {
        let Token::Palavra(palavra) = &token.token else {
            return None;
        };
        let seguido_de_parentese = matches!(
            tokens.get(i + 1).map(|t| &t.token),
            Some(Token::Simbolo("("))
        );
        let depois_de_ponto = i > 0
            && matches!(
                tokens.get(i - 1).map(|t| &t.token),
                Some(Token::Simbolo("."))
            );
        let casa = match ancora {
            Ancora::Funcao(nome) => !depois_de_ponto && palavra.to_lowercase() == *nome,
            Ancora::Metodo(nome) => depois_de_ponto && palavra == nome,
        };
        (casa && seguido_de_parentese).then_some(token.posicao)
    })
}

// ---------------------------------------------------------------------------
// Linhas e dados das notas
// ---------------------------------------------------------------------------

/// Linha do resultado: uma nota (com as variáveis criadas por FLATTEN) ou um grupo.
#[derive(Debug, Clone)]
enum Linha {
    Nota {
        caminho: String,
        extras: Vec<(String, Valor)>,
    },
    Grupo {
        nome: String,
        chave: Valor,
        linhas: Vec<Linha>,
        extras: Vec<(String, Valor)>,
    },
}

impl Linha {
    fn extras(&self) -> &[(String, Valor)] {
        match self {
            Linha::Nota { extras, .. } | Linha::Grupo { extras, .. } => extras,
        }
    }

    /// Cria (ou troca) a variável da linha.
    fn definir(&mut self, nome: &str, valor: Valor) {
        let extras = match self {
            Linha::Nota { extras, .. } | Linha::Grupo { extras, .. } => extras,
        };
        definir_par(extras, nome, valor);
    }
}

/// Troca o valor da chave ou acrescenta o par no fim.
fn definir_par(pares: &mut Vec<(String, Valor)>, chave: &str, valor: Valor) {
    match pares.iter_mut().find(|(k, _)| k == chave) {
        Some(par) => par.1 = valor,
        None => pares.push((chave.to_string(), valor)),
    }
}

/// Chave normalizada: minúsculas e espaços trocados por "-".
fn normalizar_chave(chave: &str) -> String {
    chave.to_lowercase().replace(' ', "-")
}

/// Valor da chave: exata, depois sem diferenciar maiúsculas, depois normalizada.
fn buscar_tolerante<'v>(pares: &'v [(String, Valor)], chave: &str) -> Option<&'v Valor> {
    if let Some((_, valor)) = pares.iter().find(|(k, _)| k == chave) {
        return Some(valor);
    }
    let minuscula = chave.to_lowercase();
    if let Some((_, valor)) = pares.iter().find(|(k, _)| k.to_lowercase() == minuscula) {
        return Some(valor);
    }
    let normalizada = normalizar_chave(chave);
    pares
        .iter()
        .find(|(k, _)| normalizar_chave(k) == normalizada)
        .map(|(_, valor)| valor)
}

/// Dados de um arquivo calculados uma vez por execução.
struct DadosNota {
    /// Campos do objeto file.
    file: Vec<(String, Valor)>,
    /// Frontmatter já convertido.
    frontmatter: Vec<(String, Valor)>,
    /// Tags sem "#" (tags_todas).
    tags: Vec<String>,
    /// Chaves do frontmatter.
    chaves: Vec<String>,
    /// Caminhos resolvidos dos links de saída (corpo, embeds e frontmatter).
    links: Vec<String>,
    caminho: String,
}

impl DadosNota {
    fn link(&self) -> Valor {
        buscar_tolerante(&self.file, "link")
            .cloned()
            .unwrap_or(Valor::Nulo)
    }
}

/// Nome sem a última extensão e extensão em minúsculas (para caminho fora do índice).
fn nome_e_extensao(caminho: &str) -> (String, String) {
    let arquivo = caminho.rsplit('/').next().unwrap_or(caminho);
    match arquivo.rfind('.') {
        Some(i) if i > 0 => (arquivo[..i].to_string(), arquivo[i + 1..].to_lowercase()),
        _ => (arquivo.to_string(), String::new()),
    }
}

/// A expressão menciona "inlinks" (campo ou texto): só então file.inlinks é calculado.
fn menciona_inlinks(expr: &Expr) -> bool {
    match expr {
        Expr::Literal(Literal::Texto(texto)) => texto.eq_ignore_ascii_case("inlinks"),
        Expr::Literal(_) | Expr::Variavel(_) => false,
        Expr::Campo { alvo, nome } => {
            nome.eq_ignore_ascii_case("inlinks") || menciona_inlinks(alvo)
        }
        Expr::Indice { alvo, indice } => menciona_inlinks(alvo) || menciona_inlinks(indice),
        Expr::Chamada { argumentos, .. } => argumentos.iter().any(menciona_inlinks),
        Expr::Metodo {
            alvo, argumentos, ..
        } => menciona_inlinks(alvo) || argumentos.iter().any(menciona_inlinks),
        Expr::Negacao(interna) | Expr::Negativo(interna) => menciona_inlinks(interna),
        Expr::Binaria {
            esquerda, direita, ..
        } => menciona_inlinks(esquerda) || menciona_inlinks(direita),
        Expr::Lista(itens) => itens.iter().any(menciona_inlinks),
    }
}

/// Alguma expressão da consulta menciona "inlinks".
fn consulta_menciona_inlinks(consulta: &Consulta) -> bool {
    let no_tipo = match &consulta.tipo {
        TipoConsulta::Lista { expressao } => expressao.as_ref().is_some_and(menciona_inlinks),
        TipoConsulta::Tabela { campos, .. } => {
            campos.iter().any(|c| menciona_inlinks(&c.expressao))
        }
    };
    no_tipo
        || consulta.comandos.iter().any(|comando| match comando {
            Comando::Onde(expr)
            | Comando::Agrupar {
                expressao: expr, ..
            }
            | Comando::Achatar {
                expressao: expr, ..
            } => menciona_inlinks(expr),
            Comando::Ordenar(chaves) => chaves.iter().any(|c| menciona_inlinks(&c.expressao)),
            Comando::Limite(_) => false,
        })
}

/// Nome do tipo do valor, para mensagens.
fn nome_do_tipo(valor: &Valor) -> &'static str {
    match valor {
        Valor::Nulo => "nulo",
        Valor::Booleano(_) => "booleano",
        Valor::Numero(_) => "número",
        Valor::Texto(_) => "texto",
        Valor::Data(_) => "data",
        Valor::DataHora(_) => "data e hora",
        Valor::Link(_) => "link",
        Valor::Lista(_) => "lista",
        Valor::Objeto(_) => "objeto",
    }
}

fn operacao_invalida(a: &Valor, b: &Valor) -> Falha {
    Falha::simples(format!(
        "Operação inválida entre {} e {}.",
        nome_do_tipo(a),
        nome_do_tipo(b)
    ))
}

// ---------------------------------------------------------------------------
// Execução
// ---------------------------------------------------------------------------

struct Execucao<'a> {
    indice: &'a IndiceCofre,
    origem: &'a str,
    ctime_ms: &'a dyn Fn(&str) -> Option<i64>,
    com_inlinks: bool,
    cache: RefCell<HashMap<String, Rc<DadosNota>>>,
}

impl<'a> Execucao<'a> {
    fn nova(
        indice: &'a IndiceCofre,
        origem: &'a str,
        opcoes: &'a OpcoesExecucao<'a>,
        com_inlinks: bool,
    ) -> Self {
        Self {
            indice,
            origem,
            ctime_ms: opcoes.ctime_ms,
            com_inlinks,
            cache: RefCell::new(HashMap::new()),
        }
    }

    /// Dados do arquivo, calculados na primeira vez e guardados.
    fn dados(&self, caminho: &str) -> Rc<DadosNota> {
        if let Some(dados) = self.cache.borrow().get(caminho) {
            return Rc::clone(dados);
        }
        let dados = Rc::new(self.montar_dados(caminho));
        self.cache
            .borrow_mut()
            .insert(caminho.to_string(), Rc::clone(&dados));
        dados
    }

    fn montar_dados(&self, caminho: &str) -> DadosNota {
        let indice = self.indice;
        let resolvedor = indice.resolvedor();
        let nota = indice.nota(caminho);
        let arquivo = nota
            .map(|n| &n.arquivo)
            .or_else(|| indice.arquivos().get(caminho));
        let (nome, extensao) = match arquivo {
            Some(a) => (a.nome.clone(), a.extensao.clone()),
            None => nome_e_extensao(caminho),
        };
        let pasta = caminho.rfind('/').map_or("", |i| &caminho[..i]);

        let frontmatter: Vec<(String, Valor)> = nota
            .and_then(|n| n.meta.frontmatter.as_ref())
            .map(|fm| {
                fm.iter()
                    .map(|(chave, valor)| {
                        (chave.clone(), valor_do_json(valor, caminho, resolvedor))
                    })
                    .collect()
            })
            .unwrap_or_default();
        let chaves: Vec<String> = frontmatter.iter().map(|(k, _)| k.clone()).collect();

        let tags = nota.map(|n| n.meta.tags_todas()).unwrap_or_default();
        let etags: Vec<Valor> = tags.iter().map(|t| Valor::Texto(format!("#{t}"))).collect();
        let mut com_prefixos: Vec<String> = Vec::new();
        for tag in &tags {
            let prefixos = tag
                .match_indices('/')
                .map(|(i, _)| &tag[..i])
                .filter(|p| !p.is_empty())
                .chain(std::iter::once(tag.as_str()));
            for parte in prefixos {
                let com_cerquilha = format!("#{parte}");
                if !com_prefixos.contains(&com_cerquilha) {
                    com_prefixos.push(com_cerquilha);
                }
            }
        }

        let aliases: Vec<Valor> = nota
            .map(|n| n.meta.aliases())
            .unwrap_or_default()
            .into_iter()
            .map(Valor::Texto)
            .collect();

        let mut outlinks: Vec<LinkValor> = Vec::new();
        let mut links: Vec<String> = Vec::new();
        if let Some(nota) = nota {
            for l in &nota.meta.links {
                let link = LinkValor {
                    caminho: resolvedor.resolver(&l.link, caminho),
                    alvo: l.link.clone(),
                    exibicao: None,
                };
                if !outlinks.contains(&link) {
                    outlinks.push(link);
                }
            }
            let todos = nota
                .meta
                .links
                .iter()
                .chain(&nota.meta.embeds)
                .map(|l| l.link.as_str())
                .chain(nota.meta.links_frontmatter.iter().map(|l| l.link.as_str()));
            for link in todos {
                if let Some(destino) = resolvedor.resolver(link, caminho) {
                    if !links.contains(&destino) {
                        links.push(destino);
                    }
                }
            }
        }

        let link_proprio = Valor::Link(LinkValor {
            caminho: Some(caminho.to_string()),
            alvo: caminho.to_string(),
            exibicao: Some(nome.clone()),
        });
        let mtime = arquivo.and_then(|a| data_hora_de_ms(a.mtime_ms));
        let ctime = (self.ctime_ms)(caminho).and_then(data_hora_de_ms);
        let data_hora = |d: Option<chrono::DateTime<chrono::FixedOffset>>| {
            d.map_or(Valor::Nulo, Valor::DataHora)
        };
        let dia = |d: Option<chrono::DateTime<chrono::FixedOffset>>| {
            d.map_or(Valor::Nulo, |d| Valor::Data(d.date_naive()))
        };

        let mut file = vec![
            ("name".to_string(), Valor::Texto(nome)),
            ("path".to_string(), Valor::Texto(caminho.to_string())),
            ("folder".to_string(), Valor::Texto(pasta.to_string())),
            ("ext".to_string(), Valor::Texto(extensao)),
            ("link".to_string(), link_proprio),
            (
                "size".to_string(),
                arquivo.map_or(Valor::Nulo, |a| Valor::Numero(a.tamanho as f64)),
            ),
            ("ctime".to_string(), data_hora(ctime)),
            ("mtime".to_string(), data_hora(mtime)),
            ("cday".to_string(), dia(ctime)),
            ("mday".to_string(), dia(mtime)),
            (
                "tags".to_string(),
                Valor::Lista(com_prefixos.into_iter().map(Valor::Texto).collect()),
            ),
            ("etags".to_string(), Valor::Lista(etags)),
            ("aliases".to_string(), Valor::Lista(aliases)),
            (
                "outlinks".to_string(),
                Valor::Lista(outlinks.into_iter().map(Valor::Link).collect()),
            ),
        ];
        if self.com_inlinks {
            let inlinks = navegacao::mencoes(indice, caminho)
                .into_iter()
                .map(|m| {
                    Valor::Link(LinkValor {
                        caminho: Some(m.origem.clone()),
                        alvo: m.origem,
                        exibicao: None,
                    })
                })
                .collect();
            file.push(("inlinks".to_string(), Valor::Lista(inlinks)));
        }
        file.push((
            "frontmatter".to_string(),
            Valor::Objeto(frontmatter.clone()),
        ));

        DadosNota {
            file,
            frontmatter,
            tags,
            chaves,
            links,
            caminho: caminho.to_string(),
        }
    }

    /// Objeto da nota: o frontmatter mais "file".
    fn objeto_nota(&self, caminho: &str) -> Valor {
        let dados = self.dados(caminho);
        let mut pares = dados.frontmatter.clone();
        definir_par(&mut pares, "file", Valor::Objeto(dados.file.clone()));
        Valor::Objeto(pares)
    }

    /// Objeto da linha: o da nota com as variáveis do FLATTEN, ou o do grupo.
    fn objeto_linha(&self, linha: &Linha) -> Valor {
        match linha {
            Linha::Nota { caminho, extras } => {
                let Valor::Objeto(mut pares) = self.objeto_nota(caminho) else {
                    return Valor::Nulo;
                };
                for (chave, valor) in extras {
                    definir_par(&mut pares, chave, valor.clone());
                }
                Valor::Objeto(pares)
            }
            Linha::Grupo {
                nome,
                chave,
                linhas,
                extras,
            } => {
                let mut pares = vec![("key".to_string(), chave.clone())];
                definir_par(&mut pares, nome, chave.clone());
                definir_par(&mut pares, "rows", self.linhas_do_grupo(linhas));
                for (k, valor) in extras {
                    definir_par(&mut pares, k, valor.clone());
                }
                Valor::Objeto(pares)
            }
        }
    }

    fn linhas_do_grupo(&self, linhas: &[Linha]) -> Valor {
        Valor::Lista(linhas.iter().map(|l| self.objeto_linha(l)).collect())
    }

    /// Link da linha (file.link) ou a chave do grupo.
    fn identificacao(&self, linha: &Linha) -> Valor {
        match linha {
            Linha::Nota { caminho, .. } => self.dados(caminho).link(),
            Linha::Grupo { chave, .. } => chave.clone(),
        }
    }

    fn variavel(&self, linha: &Linha, nome: &str) -> Valor {
        if let Some((_, valor)) = linha.extras().iter().find(|(k, _)| k == nome) {
            return valor.clone();
        }
        match linha {
            Linha::Nota { caminho, .. } => match nome {
                "file" => Valor::Objeto(self.dados(caminho).file.clone()),
                "this" => self.objeto_nota(self.origem),
                "row" => self.objeto_linha(linha),
                "note" => Valor::Objeto(self.dados(caminho).frontmatter.clone()),
                _ => buscar_tolerante(&self.dados(caminho).frontmatter, nome)
                    .cloned()
                    .unwrap_or(Valor::Nulo),
            },
            Linha::Grupo {
                nome: nome_grupo,
                chave,
                linhas,
                ..
            } => {
                if nome == "key" || nome == nome_grupo {
                    chave.clone()
                } else if nome == "rows" {
                    self.linhas_do_grupo(linhas)
                } else if nome == "this" {
                    self.objeto_nota(self.origem)
                } else if nome == "row" {
                    self.objeto_linha(linha)
                } else {
                    Valor::Nulo
                }
            }
        }
    }

    /// Campo sobre um valor: objeto pela chave; lista mapeia; link acessa a nota do link.
    fn campo(&self, valor: &Valor, nome: &str) -> Valor {
        match valor {
            Valor::Objeto(pares) => buscar_tolerante(pares, nome)
                .cloned()
                .unwrap_or(Valor::Nulo),
            Valor::Lista(itens) => {
                Valor::Lista(itens.iter().map(|i| self.campo(i, nome)).collect())
            }
            Valor::Link(LinkValor {
                caminho: Some(caminho),
                ..
            }) if self.indice.nota(caminho).is_some()
                || self.indice.arquivos().contains_key(caminho) =>
            {
                let objeto = self.objeto_nota(caminho);
                self.campo(&objeto, nome)
            }
            _ => Valor::Nulo,
        }
    }

    fn indexar(&self, valor: &Valor, indice: &Valor) -> Valor {
        match (valor, indice) {
            (Valor::Objeto(pares), Valor::Texto(chave)) => buscar_tolerante(pares, chave)
                .cloned()
                .unwrap_or(Valor::Nulo),
            (Valor::Lista(itens), Valor::Numero(n)) => {
                if *n >= 0.0 && n.fract() == 0.0 {
                    itens.get(*n as usize).cloned().unwrap_or(Valor::Nulo)
                } else {
                    Valor::Nulo
                }
            }
            (Valor::Lista(_) | Valor::Link(_), Valor::Texto(chave)) => self.campo(valor, chave),
            _ => Valor::Nulo,
        }
    }

    /// Dados do arquivo para os métodos: o do objeto file (pelo "path") ou o da linha.
    fn dados_para_metodo(&self, alvo: &Valor, linha: &Linha) -> Option<Rc<DadosNota>> {
        if let Valor::Objeto(pares) = alvo {
            if let Some((_, Valor::Texto(caminho))) = pares.iter().find(|(k, _)| k == "path") {
                return Some(self.dados(caminho));
            }
        }
        match linha {
            Linha::Nota { caminho, .. } => Some(self.dados(caminho)),
            Linha::Grupo { .. } => None,
        }
    }

    fn literal(&self, literal: &Literal) -> Valor {
        match literal {
            Literal::Nulo => Valor::Nulo,
            Literal::Booleano(b) => Valor::Booleano(*b),
            Literal::Numero(n) => Valor::Numero(*n),
            Literal::Texto(t) => Valor::Texto(t.clone()),
            Literal::Link(conteudo) => Valor::Link(link_de_conteudo(
                conteudo,
                self.origem,
                self.indice.resolvedor(),
            )),
        }
    }

    fn avaliar(&self, expr: &Expr, linha: &Linha) -> Result<Valor, Falha> {
        match expr {
            Expr::Literal(literal) => Ok(self.literal(literal)),
            Expr::Variavel(nome) => Ok(self.variavel(linha, nome)),
            Expr::Campo { alvo, nome } => {
                // Atalho para file.campo: evita copiar o objeto file inteiro.
                if let (Expr::Variavel(variavel), Linha::Nota { caminho, extras }) =
                    (alvo.as_ref(), linha)
                {
                    if variavel == "file" && !extras.iter().any(|(k, _)| k == "file") {
                        return Ok(buscar_tolerante(&self.dados(caminho).file, nome)
                            .cloned()
                            .unwrap_or(Valor::Nulo));
                    }
                }
                let valor = self.avaliar(alvo, linha)?;
                Ok(self.campo(&valor, nome))
            }
            Expr::Indice { alvo, indice } => {
                let valor = self.avaliar(alvo, linha)?;
                let indice = self.avaliar(indice, linha)?;
                Ok(self.indexar(&valor, &indice))
            }
            Expr::Chamada { funcao, argumentos } => {
                let argumentos = argumentos
                    .iter()
                    .map(|a| self.avaliar(a, linha))
                    .collect::<Result<Vec<_>, _>>()?;
                chamar_funcao(funcao, argumentos)
                    .map_err(|m| Falha::com_ancora(m, Ancora::Funcao(funcao.to_lowercase())))
            }
            Expr::Metodo {
                alvo,
                nome,
                argumentos,
            } => {
                let valor = self.avaliar(alvo, linha)?;
                let argumentos = argumentos
                    .iter()
                    .map(|a| self.avaliar(a, linha))
                    .collect::<Result<Vec<_>, _>>()?;
                let dados = self.dados_para_metodo(&valor, linha);
                let contexto = match &dados {
                    Some(d) => ContextoMetodo {
                        tags: &d.tags,
                        caminho: &d.caminho,
                        frontmatter_chaves: &d.chaves,
                        links: &d.links,
                    },
                    None => ContextoMetodo {
                        tags: &[],
                        caminho: "",
                        frontmatter_chaves: &[],
                        links: &[],
                    },
                };
                chamar_metodo(&valor, nome, argumentos, &contexto)
                    .map_err(|m| Falha::com_ancora(m, Ancora::Metodo(nome.clone())))
            }
            Expr::Negacao(interna) => {
                let valor = self.avaliar(interna, linha)?;
                Ok(Valor::Booleano(!verdadeiro(&valor)))
            }
            Expr::Negativo(interna) => match self.avaliar(interna, linha)? {
                Valor::Numero(n) => Ok(Valor::Numero(-n)),
                outro => Err(Falha::simples(format!(
                    "Operação inválida: não dá para negar {}.",
                    nome_do_tipo(&outro)
                ))),
            },
            Expr::Binaria {
                operador,
                esquerda,
                direita,
            } => self.binaria(operador, esquerda, direita, linha),
            Expr::Lista(itens) => Ok(Valor::Lista(
                itens
                    .iter()
                    .map(|i| self.avaliar(i, linha))
                    .collect::<Result<Vec<_>, _>>()?,
            )),
        }
    }

    fn binaria(
        &self,
        operador: &OperadorBinario,
        esquerda: &Expr,
        direita: &Expr,
        linha: &Linha,
    ) -> Result<Valor, Falha> {
        let a = self.avaliar(esquerda, linha)?;
        match operador {
            OperadorBinario::E => {
                if !verdadeiro(&a) {
                    return Ok(Valor::Booleano(false));
                }
                let b = self.avaliar(direita, linha)?;
                return Ok(Valor::Booleano(verdadeiro(&b)));
            }
            OperadorBinario::Ou => {
                if verdadeiro(&a) {
                    return Ok(Valor::Booleano(true));
                }
                let b = self.avaliar(direita, linha)?;
                return Ok(Valor::Booleano(verdadeiro(&b)));
            }
            _ => {}
        }
        let b = self.avaliar(direita, linha)?;
        let resultado = match operador {
            OperadorBinario::Igual => Valor::Booleano(iguais(&a, &b)),
            OperadorBinario::Diferente => Valor::Booleano(!iguais(&a, &b)),
            OperadorBinario::Menor => Valor::Booleano(comparar(&a, &b) == Ordering::Less),
            OperadorBinario::MenorIgual => Valor::Booleano(comparar(&a, &b) != Ordering::Greater),
            OperadorBinario::Maior => Valor::Booleano(comparar(&a, &b) == Ordering::Greater),
            OperadorBinario::MaiorIgual => Valor::Booleano(comparar(&a, &b) != Ordering::Less),
            OperadorBinario::Mais => match (&a, &b) {
                (Valor::Numero(x), Valor::Numero(y)) => Valor::Numero(x + y),
                (Valor::Texto(_), _) | (_, Valor::Texto(_)) => {
                    Valor::Texto(format!("{}{}", texto_de(&a), texto_de(&b)))
                }
                _ => return Err(operacao_invalida(&a, &b)),
            },
            OperadorBinario::Menos => match (&a, &b) {
                (Valor::Numero(x), Valor::Numero(y)) => Valor::Numero(x - y),
                _ => return Err(operacao_invalida(&a, &b)),
            },
            OperadorBinario::Vezes => match (&a, &b) {
                (Valor::Numero(x), Valor::Numero(y)) => Valor::Numero(x * y),
                _ => return Err(operacao_invalida(&a, &b)),
            },
            OperadorBinario::Dividido => match (&a, &b) {
                (Valor::Numero(_), Valor::Numero(y)) if *y == 0.0 => Valor::Nulo,
                (Valor::Numero(x), Valor::Numero(y)) => Valor::Numero(x / y),
                _ => return Err(operacao_invalida(&a, &b)),
            },
            OperadorBinario::E | OperadorBinario::Ou => Valor::Nulo,
        };
        Ok(resultado)
    }

    // ---------- Fonte ----------

    fn fonte(
        &self,
        fonte: &Fonte,
        todas: &BTreeSet<String>,
        avisos: &mut Vec<String>,
    ) -> BTreeSet<String> {
        match fonte {
            Fonte::Tudo => todas.clone(),
            Fonte::Pasta(pasta) => {
                let pasta = pasta.to_lowercase();
                let prefixo = format!("{pasta}/");
                let arquivo = format!("{pasta}.md");
                todas
                    .iter()
                    .filter(|caminho| {
                        let minusculo = caminho.to_lowercase();
                        minusculo.starts_with(&prefixo)
                            || minusculo == pasta
                            || minusculo == arquivo
                    })
                    .cloned()
                    .collect()
            }
            Fonte::Tag(tag) => {
                let alvo = tag.to_lowercase();
                let prefixo = format!("{alvo}/");
                todas
                    .iter()
                    .filter(|caminho| {
                        self.dados(caminho).tags.iter().any(|t| {
                            let t = t.to_lowercase();
                            t == alvo || t.starts_with(&prefixo)
                        })
                    })
                    .cloned()
                    .collect()
            }
            Fonte::LinkPara(alvo) => {
                let destino = match alvo {
                    None => Some(self.origem.to_string()),
                    Some(alvo) => {
                        let destino = self.indice.resolvedor().resolver(alvo, self.origem);
                        if destino.is_none() {
                            avisos.push(format!("O link [[{alvo}]] não aponta para nenhuma nota."));
                        }
                        destino
                    }
                };
                match destino {
                    Some(destino) => navegacao::mencoes(self.indice, &destino)
                        .into_iter()
                        .map(|m| m.origem)
                        .filter(|origem| todas.contains(origem))
                        .collect(),
                    None => BTreeSet::new(),
                }
            }
            Fonte::Nao(interna) => {
                let excluidas = self.fonte(interna, todas, avisos);
                todas.difference(&excluidas).cloned().collect()
            }
            Fonte::E(a, b) => {
                let a = self.fonte(a, todas, avisos);
                let b = self.fonte(b, todas, avisos);
                a.intersection(&b).cloned().collect()
            }
            Fonte::Ou(a, b) => {
                let a = self.fonte(a, todas, avisos);
                let b = self.fonte(b, todas, avisos);
                a.union(&b).cloned().collect()
            }
        }
    }

    // ---------- Comandos ----------

    fn ordenar(
        &self,
        linhas: Vec<Linha>,
        chaves: &[crate::sintaxe::ChaveOrdem],
    ) -> Result<Vec<Linha>, Falha> {
        let mut com_chaves = Vec::with_capacity(linhas.len());
        for linha in linhas {
            let valores = chaves
                .iter()
                .map(|c| self.avaliar(&c.expressao, &linha))
                .collect::<Result<Vec<_>, _>>()?;
            com_chaves.push((valores, linha));
        }
        com_chaves.sort_by(|(a, _), (b, _)| {
            for (i, chave) in chaves.iter().enumerate() {
                let (Some(x), Some(y)) = (a.get(i), b.get(i)) else {
                    continue;
                };
                let mut ordem = comparar(x, y);
                if chave.direcao == Direcao::Desc {
                    ordem = ordem.reverse();
                }
                if ordem != Ordering::Equal {
                    return ordem;
                }
            }
            Ordering::Equal
        });
        Ok(com_chaves.into_iter().map(|(_, linha)| linha).collect())
    }

    fn agrupar(
        &self,
        linhas: Vec<Linha>,
        expressao: &Expr,
        nome: &str,
    ) -> Result<Vec<Linha>, Falha> {
        let mut grupos: Vec<(Valor, Vec<Linha>)> = Vec::new();
        for linha in linhas {
            let chave = self.avaliar(expressao, &linha)?;
            match grupos.iter_mut().find(|(k, _)| iguais(k, &chave)) {
                Some(grupo) => grupo.1.push(linha),
                None => grupos.push((chave, vec![linha])),
            }
        }
        grupos.sort_by(|a, b| comparar(&a.0, &b.0));
        Ok(grupos
            .into_iter()
            .map(|(chave, linhas)| Linha::Grupo {
                nome: nome.to_string(),
                chave,
                linhas,
                extras: Vec::new(),
            })
            .collect())
    }

    fn achatar(
        &self,
        linhas: Vec<Linha>,
        expressao: &Expr,
        nome: &str,
    ) -> Result<Vec<Linha>, Falha> {
        let mut saida = Vec::with_capacity(linhas.len());
        for mut linha in linhas {
            match self.avaliar(expressao, &linha)? {
                Valor::Lista(itens) => {
                    for item in itens {
                        let mut nova = linha.clone();
                        nova.definir(nome, item);
                        saida.push(nova);
                    }
                }
                outro => {
                    linha.definir(nome, outro);
                    saida.push(linha);
                }
            }
        }
        Ok(saida)
    }
}

/// Execução com o erro interno (que guarda onde procurar a posição).
fn executar_interno(
    consulta: &Consulta,
    indice: &IndiceCofre,
    origem: &str,
    opcoes: &OpcoesExecucao<'_>,
) -> Result<ResultadoConsulta, Falha> {
    let execucao = Execucao::nova(indice, origem, opcoes, consulta_menciona_inlinks(consulta));
    let mut avisos = Vec::new();

    // Só notas (.md); a ordem inicial é a do caminho.
    let todas: BTreeSet<String> = indice
        .notas()
        .filter(|n| n.arquivo.extensao == "md")
        .map(|n| n.arquivo.caminho.clone())
        .collect();
    let caminhos = match &consulta.fonte {
        Some(fonte) => execucao.fonte(fonte, &todas, &mut avisos),
        None => todas,
    };
    let mut linhas: Vec<Linha> = caminhos
        .into_iter()
        .map(|caminho| Linha::Nota {
            caminho,
            extras: Vec::new(),
        })
        .collect();

    let mut nome_grupo: Option<String> = None;
    for comando in &consulta.comandos {
        linhas = match comando {
            Comando::Onde(expr) => {
                let mut mantidas = Vec::with_capacity(linhas.len());
                for linha in linhas {
                    if verdadeiro(&execucao.avaliar(expr, &linha)?) {
                        mantidas.push(linha);
                    }
                }
                mantidas
            }
            Comando::Ordenar(chaves) => execucao.ordenar(linhas, chaves)?,
            Comando::Agrupar { expressao, nome } => {
                nome_grupo = Some(nome.clone());
                execucao.agrupar(linhas, expressao, nome)?
            }
            Comando::Achatar { expressao, nome } => execucao.achatar(linhas, expressao, nome)?,
            Comando::Limite(n) => {
                linhas.truncate(*n);
                linhas
            }
        };
    }

    if linhas.len() > MAXIMO_LINHAS {
        linhas.truncate(MAXIMO_LINHAS);
        avisos.push(AVISO_CORTE.to_string());
    }

    match &consulta.tipo {
        TipoConsulta::Lista { expressao } => {
            let mut itens = Vec::with_capacity(linhas.len());
            for linha in &linhas {
                let valor = para_saida(&execucao.identificacao(linha));
                let extra = match (expressao, linha) {
                    (Some(expr), _) => Some(para_saida(&execucao.avaliar(expr, linha)?)),
                    (
                        None,
                        Linha::Grupo {
                            linhas: internas, ..
                        },
                    ) => Some(para_saida(&Valor::Lista(
                        internas.iter().map(|l| execucao.identificacao(l)).collect(),
                    ))),
                    (None, Linha::Nota { .. }) => None,
                };
                itens.push(ItemLista { valor, extra });
            }
            Ok(ResultadoConsulta::Lista { itens, avisos })
        }
        TipoConsulta::Tabela { sem_id, campos } => {
            let mut colunas = Vec::with_capacity(campos.len() + 1);
            if !sem_id {
                colunas.push(nome_grupo.clone().unwrap_or_else(|| "Arquivo".to_string()));
            }
            colunas.extend(campos.iter().map(|c| c.rotulo.clone()));
            let mut saida = Vec::with_capacity(linhas.len());
            for linha in &linhas {
                let mut celulas = Vec::with_capacity(colunas.len());
                if !sem_id {
                    celulas.push(para_saida(&execucao.identificacao(linha)));
                }
                for campo in campos {
                    celulas.push(para_saida(&execucao.avaliar(&campo.expressao, linha)?));
                }
                saida.push(celulas);
            }
            Ok(ResultadoConsulta::Tabela {
                colunas,
                linhas: saida,
                avisos,
            })
        }
    }
}
