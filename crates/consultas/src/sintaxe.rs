//! Árvore sintática das consultas (subconjunto do DQL) e das expressões (também usadas pelas Bases).

/// Valor literal escrito na consulta.
#[derive(Debug, Clone, PartialEq)]
pub enum Literal {
    // null
    Nulo,
    // true ou false
    Booleano(bool),
    // Número, ex.: 5 ou 1.5
    Numero(f64),
    // Texto entre aspas, com os escapes resolvidos
    Texto(String),
    // Link [[...]] com o conteúdo bruto
    Link(String),
}

/// Operador entre duas expressões.
#[derive(Debug, Clone, PartialEq)]
pub enum OperadorBinario {
    // = ou ==
    Igual,
    // !=
    Diferente,
    // <
    Menor,
    // <=
    MenorIgual,
    // >
    Maior,
    // >=
    MaiorIgual,
    // AND ou &&
    E,
    // OR ou ||
    Ou,
    // +
    Mais,
    // -
    Menos,
    // *
    Vezes,
    // /
    Dividido,
}

/// Expressão.
#[derive(Debug, Clone, PartialEq)]
pub enum Expr {
    // Valor literal
    Literal(Literal),
    // Nome solto, como escrito (campo da nota, this, file, row...)
    Variavel(String),
    // Acesso a campo: alvo.nome
    Campo {
        alvo: Box<Expr>,
        nome: String,
    },
    // Acesso por índice: alvo[indice]
    Indice {
        alvo: Box<Expr>,
        indice: Box<Expr>,
    },
    // Chamada de função: funcao(argumentos), com o nome em minúsculas
    Chamada {
        funcao: String,
        argumentos: Vec<Expr>,
    },
    // Chamada de método: alvo.nome(argumentos)
    Metodo {
        alvo: Box<Expr>,
        nome: String,
        argumentos: Vec<Expr>,
    },
    // Negação lógica: !expr
    Negacao(Box<Expr>),
    // Negativo numérico: -expr
    Negativo(Box<Expr>),
    // Operação entre duas expressões
    Binaria {
        operador: OperadorBinario,
        esquerda: Box<Expr>,
        direita: Box<Expr>,
    },
    // Lista literal: [a, b, c]
    Lista(Vec<Expr>),
}

/// Coluna de uma TABLE.
#[derive(Debug, Clone, PartialEq)]
pub struct CampoTabela {
    pub expressao: Expr,
    pub rotulo: String,
}

/// Tipo da consulta, com o que vai no cabeçalho.
#[derive(Debug, Clone, PartialEq)]
pub enum TipoConsulta {
    // LIST [expressão]
    Lista {
        expressao: Option<Expr>,
    },
    // TABLE [WITHOUT ID] campos
    Tabela {
        sem_id: bool,
        campos: Vec<CampoTabela>,
    },
}

/// Fonte das notas (FROM).
#[derive(Debug, Clone, PartialEq)]
pub enum Fonte {
    // "" (o cofre inteiro)
    Tudo,
    // "pasta" (sem barra no fim, com barras normais)
    Pasta(String),
    // #tag (sem o "#")
    Tag(String),
    // [[nota]] (notas que linkam para ela); [[]] é a própria nota da consulta (None)
    LinkPara(Option<String>),
    // -fonte ou !fonte
    Nao(Box<Fonte>),
    // fonte AND fonte
    E(Box<Fonte>, Box<Fonte>),
    // fonte OR fonte
    Ou(Box<Fonte>, Box<Fonte>),
}

/// Direção de ordenação.
#[derive(Debug, Clone, PartialEq)]
pub enum Direcao {
    // ASC ou ASCENDING (padrão)
    Asc,
    // DESC ou DESCENDING
    Desc,
}

/// Chave de um SORT.
#[derive(Debug, Clone, PartialEq)]
pub struct ChaveOrdem {
    pub expressao: Expr,
    pub direcao: Direcao,
}

/// Comando depois do cabeçalho e do FROM.
#[derive(Debug, Clone, PartialEq)]
pub enum Comando {
    // WHERE expressão
    Onde(Expr),
    // SORT chave, chave...
    Ordenar(Vec<ChaveOrdem>),
    // GROUP BY expressão [AS nome]
    Agrupar { expressao: Expr, nome: String },
    // FLATTEN expressão [AS nome]
    Achatar { expressao: Expr, nome: String },
    // LIMIT n
    Limite(usize),
}

/// Consulta completa.
#[derive(Debug, Clone, PartialEq)]
pub struct Consulta {
    pub tipo: TipoConsulta,
    pub fonte: Option<Fonte>,
    pub comandos: Vec<Comando>,
}
