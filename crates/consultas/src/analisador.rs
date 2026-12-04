//! Analisador sintático descendente recursivo das consultas (subconjunto do DQL) e das expressões.

use crate::erros::ErroConsulta;
use crate::lexico::{tokenizar, Token, TokenPos};
use crate::sintaxe::{
    CampoTabela, ChaveOrdem, Comando, Consulta, Direcao, Expr, Fonte, Literal, OperadorBinario,
    TipoConsulta,
};

/// Palavras que começam um comando (ou o FROM) e encerram o cabeçalho.
const INICIOS_DE_SECAO: [&str; 6] = ["from", "where", "sort", "group", "flatten", "limit"];

/// Palavras que nunca viram variável: encerram a expressão em vez disso.
const RESERVADAS: [&str; 13] = [
    "where",
    "sort",
    "group",
    "flatten",
    "limit",
    "from",
    "as",
    "asc",
    "ascending",
    "desc",
    "descending",
    "and",
    "or",
];

/// Analisa uma consulta completa (LIST ou TABLE).
pub fn analisar_consulta(texto: &str) -> Result<Consulta, ErroConsulta> {
    let mut analisador = Analisador::novo(texto)?;
    analisador.consulta()
}

/// Analisa uma expressão isolada; o texto inteiro precisa ser uma única expressão.
pub fn analisar_expressao(texto: &str) -> Result<Expr, ErroConsulta> {
    let mut analisador = Analisador::novo(texto)?;
    let expressao = analisador.expressao()?;
    if !analisador.no_fim() {
        return Err(ErroConsulta::em(
            "Sobrou texto depois da expressão.",
            analisador.atual().posicao,
        ));
    }
    Ok(expressao)
}

struct Analisador<'a> {
    texto: &'a str,
    tokens: Vec<TokenPos>,
    indice: usize,
}

impl<'a> Analisador<'a> {
    fn novo(texto: &'a str) -> Result<Self, ErroConsulta> {
        Ok(Self {
            texto,
            tokens: tokenizar(texto)?,
            indice: 0,
        })
    }

    // ---------- Navegação ----------

    /// Token atual. A lista sempre termina em `Token::Fim`, e o índice nunca passa dele.
    fn atual(&self) -> &TokenPos {
        let ultimo = self.tokens.len().saturating_sub(1);
        &self.tokens[self.indice.min(ultimo)]
    }

    /// Token `deslocamento` posições à frente (o Fim se passar do último).
    fn espiar(&self, deslocamento: usize) -> &Token {
        let ultimo = self.tokens.len().saturating_sub(1);
        &self.tokens[(self.indice + deslocamento).min(ultimo)].token
    }

    fn avancar(&mut self) -> TokenPos {
        let token = self.atual().clone();
        if self.indice + 1 < self.tokens.len() {
            self.indice += 1;
        }
        token
    }

    fn no_fim(&self) -> bool {
        matches!(self.atual().token, Token::Fim)
    }

    fn eh_palavra(&self, chave: &str) -> bool {
        matches!(&self.atual().token, Token::Palavra(p) if p.eq_ignore_ascii_case(chave))
    }

    fn eh_simbolo(&self, simbolo: &str) -> bool {
        matches!(&self.atual().token, Token::Simbolo(s) if *s == simbolo)
    }

    /// O cabeçalho termina aqui: Fim, FROM ou o início de um comando.
    fn fim_de_secao(&self) -> bool {
        self.no_fim()
            || INICIOS_DE_SECAO
                .iter()
                .any(|palavra| self.eh_palavra(palavra))
    }

    /// Texto original entre o início do token `inicio` e o fim do token `fim - 1`.
    fn fatia(&self, inicio: usize, fim: usize) -> String {
        if fim <= inicio {
            return String::new();
        }
        let (Some(primeiro), Some(ultimo)) = (self.tokens.get(inicio), self.tokens.get(fim - 1))
        else {
            return String::new();
        };
        self.texto
            .get(primeiro.inicio..ultimo.fim)
            .unwrap_or("")
            .to_string()
    }

    /// Erro "Esperava ..., encontrei ..." no token atual (ou "Fim inesperado" no fim).
    fn erro_esperava(&self, o_que: &str) -> ErroConsulta {
        let atual = self.atual();
        if matches!(atual.token, Token::Fim) {
            return ErroConsulta::em("Fim inesperado da consulta.", atual.posicao);
        }
        let encontrado = self.texto.get(atual.inicio..atual.fim).unwrap_or("");
        ErroConsulta::em(
            format!("Esperava {o_que}, encontrei {encontrado}."),
            atual.posicao,
        )
    }

    fn esperar_simbolo(&mut self, simbolo: &str) -> Result<(), ErroConsulta> {
        if self.eh_simbolo(simbolo) {
            self.avancar();
            Ok(())
        } else {
            Err(self.erro_esperava(&format!("\"{simbolo}\"")))
        }
    }

    // ---------- Consulta ----------

    fn consulta(&mut self) -> Result<Consulta, ErroConsulta> {
        let tipo = self.cabecalho()?;
        let fonte = if self.eh_palavra("from") {
            self.avancar();
            Some(self.fonte_ou()?)
        } else {
            None
        };
        let mut comandos = Vec::new();
        while !self.no_fim() {
            comandos.push(self.comando()?);
        }
        Ok(Consulta {
            tipo,
            fonte,
            comandos,
        })
    }

    fn cabecalho(&mut self) -> Result<TipoConsulta, ErroConsulta> {
        let primeiro = self.atual().clone();
        let palavra = match &primeiro.token {
            Token::Palavra(p) => p.to_ascii_lowercase(),
            _ => String::new(),
        };
        match palavra.as_str() {
            "list" => {
                self.avancar();
                let expressao = if self.fim_de_secao() {
                    None
                } else {
                    Some(self.expressao()?)
                };
                Ok(TipoConsulta::Lista { expressao })
            }
            "table" => {
                self.avancar();
                let sem_id = if self.eh_palavra("without") {
                    self.avancar();
                    if !self.eh_palavra("id") {
                        return Err(self.erro_esperava("ID depois de WITHOUT"));
                    }
                    self.avancar();
                    true
                } else {
                    false
                };
                let mut campos = Vec::new();
                if !self.fim_de_secao() {
                    loop {
                        campos.push(self.campo_tabela()?);
                        if self.eh_simbolo(",") {
                            self.avancar();
                        } else {
                            break;
                        }
                    }
                }
                Ok(TipoConsulta::Tabela { sem_id, campos })
            }
            "task" => Err(ErroConsulta::em(
                "TASK ainda não é suportado no app.",
                primeiro.posicao,
            )),
            "calendar" => Err(ErroConsulta::em(
                "CALENDAR ainda não é suportado no app.",
                primeiro.posicao,
            )),
            _ => Err(ErroConsulta::em(
                "A consulta precisa começar com LIST ou TABLE.",
                primeiro.posicao,
            )),
        }
    }

    fn campo_tabela(&mut self) -> Result<CampoTabela, ErroConsulta> {
        let (expressao, texto_original) = self.expressao_com_texto()?;
        let rotulo = self.apelido_opcional("um rótulo depois de AS")?;
        Ok(CampoTabela {
            expressao,
            rotulo: rotulo.unwrap_or(texto_original),
        })
    }

    /// Expressão e o texto original dela (com os espaços internos preservados).
    fn expressao_com_texto(&mut self) -> Result<(Expr, String), ErroConsulta> {
        let inicio = self.indice;
        let expressao = self.expressao()?;
        let texto = self.fatia(inicio, self.indice);
        Ok((expressao, texto))
    }

    /// `AS` seguido de texto entre aspas ou palavra; None se não houver `AS`.
    fn apelido_opcional(&mut self, o_que: &str) -> Result<Option<String>, ErroConsulta> {
        if !self.eh_palavra("as") {
            return Ok(None);
        }
        self.avancar();
        match &self.atual().token {
            Token::Texto(t) | Token::Palavra(t) => {
                let apelido = t.clone();
                self.avancar();
                Ok(Some(apelido))
            }
            _ => Err(self.erro_esperava(o_que)),
        }
    }

    fn comando(&mut self) -> Result<Comando, ErroConsulta> {
        let atual = self.atual().clone();
        let Token::Palavra(palavra) = &atual.token else {
            return Err(self.erro_esperava("um comando (WHERE, SORT, GROUP BY, FLATTEN ou LIMIT)"));
        };
        match palavra.to_ascii_lowercase().as_str() {
            "where" => {
                self.avancar();
                Ok(Comando::Onde(self.expressao()?))
            }
            "sort" => {
                self.avancar();
                let mut chaves = vec![self.chave_ordem()?];
                while self.eh_simbolo(",") {
                    self.avancar();
                    chaves.push(self.chave_ordem()?);
                }
                Ok(Comando::Ordenar(chaves))
            }
            "group" => {
                self.avancar();
                if !self.eh_palavra("by") {
                    return Err(self.erro_esperava("BY depois de GROUP"));
                }
                self.avancar();
                let (expressao, texto) = self.expressao_com_texto()?;
                let nome = self.apelido_opcional("um nome depois de AS")?;
                Ok(Comando::Agrupar {
                    expressao,
                    nome: nome.unwrap_or(texto),
                })
            }
            "flatten" => {
                self.avancar();
                let (expressao, texto) = self.expressao_com_texto()?;
                let nome = self.apelido_opcional("um nome depois de AS")?;
                Ok(Comando::Achatar {
                    expressao,
                    nome: nome.unwrap_or(texto),
                })
            }
            "limit" => {
                self.avancar();
                match self.atual().token {
                    Token::Numero(n) if n >= 0.0 && n.fract() == 0.0 && n <= usize::MAX as f64 => {
                        self.avancar();
                        Ok(Comando::Limite(n as usize))
                    }
                    _ => Err(self
                        .erro_esperava("um número inteiro maior ou igual a zero depois de LIMIT")),
                }
            }
            _ => Err(ErroConsulta::em(
                format!("Comando desconhecido: {palavra}."),
                atual.posicao,
            )),
        }
    }

    fn chave_ordem(&mut self) -> Result<ChaveOrdem, ErroConsulta> {
        let expressao = self.expressao()?;
        let direcao = if self.eh_palavra("asc") || self.eh_palavra("ascending") {
            self.avancar();
            Direcao::Asc
        } else if self.eh_palavra("desc") || self.eh_palavra("descending") {
            self.avancar();
            Direcao::Desc
        } else {
            Direcao::Asc
        };
        Ok(ChaveOrdem { expressao, direcao })
    }

    // ---------- Fonte (FROM) ----------

    fn fonte_ou(&mut self) -> Result<Fonte, ErroConsulta> {
        let mut fonte = self.fonte_e()?;
        while self.eh_palavra("or") {
            self.avancar();
            let direita = self.fonte_e()?;
            fonte = Fonte::Ou(Box::new(fonte), Box::new(direita));
        }
        Ok(fonte)
    }

    fn fonte_e(&mut self) -> Result<Fonte, ErroConsulta> {
        let mut fonte = self.fonte_unaria()?;
        while self.eh_palavra("and") {
            self.avancar();
            let direita = self.fonte_unaria()?;
            fonte = Fonte::E(Box::new(fonte), Box::new(direita));
        }
        Ok(fonte)
    }

    fn fonte_unaria(&mut self) -> Result<Fonte, ErroConsulta> {
        if self.eh_simbolo("-") || self.eh_simbolo("!") {
            self.avancar();
            return Ok(Fonte::Nao(Box::new(self.fonte_unaria()?)));
        }
        self.fonte_atomo()
    }

    fn fonte_atomo(&mut self) -> Result<Fonte, ErroConsulta> {
        let atual = self.atual().clone();
        match &atual.token {
            Token::Texto(pasta) => {
                self.avancar();
                if pasta.is_empty() {
                    return Ok(Fonte::Tudo);
                }
                let normalizada = pasta.replace('\\', "/");
                Ok(Fonte::Pasta(normalizada.trim_end_matches('/').to_string()))
            }
            Token::Tag(tag) => {
                self.avancar();
                Ok(Fonte::Tag(tag.clone()))
            }
            Token::Link(link) => {
                self.avancar();
                let alvo = link.split(['|', '#']).next().unwrap_or("").trim();
                if alvo.is_empty() {
                    Ok(Fonte::LinkPara(None))
                } else {
                    Ok(Fonte::LinkPara(Some(alvo.to_string())))
                }
            }
            Token::Simbolo("(") => {
                self.avancar();
                let fonte = self.fonte_ou()?;
                self.esperar_simbolo(")")?;
                Ok(fonte)
            }
            Token::Palavra(p)
                if (p.eq_ignore_ascii_case("outgoing") || p.eq_ignore_ascii_case("incoming"))
                    && matches!(self.espiar(1), Token::Simbolo("(")) =>
            {
                Err(ErroConsulta::em(
                    "outgoing() e incoming() ainda não são suportados no app.",
                    atual.posicao,
                ))
            }
            _ => Err(self
                .erro_esperava("uma fonte (pasta entre aspas, #tag ou [[link]]) depois de FROM")),
        }
    }

    // ---------- Expressões ----------

    fn expressao(&mut self) -> Result<Expr, ErroConsulta> {
        self.ou()
    }

    fn ou(&mut self) -> Result<Expr, ErroConsulta> {
        let mut esquerda = self.e()?;
        while self.eh_palavra("or") || self.eh_simbolo("||") {
            self.avancar();
            let direita = self.e()?;
            esquerda = binaria(OperadorBinario::Ou, esquerda, direita);
        }
        Ok(esquerda)
    }

    fn e(&mut self) -> Result<Expr, ErroConsulta> {
        let mut esquerda = self.comparacao()?;
        while self.eh_palavra("and") || self.eh_simbolo("&&") {
            self.avancar();
            let direita = self.comparacao()?;
            esquerda = binaria(OperadorBinario::E, esquerda, direita);
        }
        Ok(esquerda)
    }

    fn comparacao(&mut self) -> Result<Expr, ErroConsulta> {
        let esquerda = self.aditiva()?;
        let operador = match self.atual().token {
            Token::Simbolo("=") | Token::Simbolo("==") => OperadorBinario::Igual,
            Token::Simbolo("!=") => OperadorBinario::Diferente,
            Token::Simbolo("<") => OperadorBinario::Menor,
            Token::Simbolo("<=") => OperadorBinario::MenorIgual,
            Token::Simbolo(">") => OperadorBinario::Maior,
            Token::Simbolo(">=") => OperadorBinario::MaiorIgual,
            _ => return Ok(esquerda),
        };
        self.avancar();
        let direita = self.aditiva()?;
        Ok(binaria(operador, esquerda, direita))
    }

    fn aditiva(&mut self) -> Result<Expr, ErroConsulta> {
        let mut esquerda = self.multiplicativa()?;
        loop {
            let operador = match self.atual().token {
                Token::Simbolo("+") => OperadorBinario::Mais,
                Token::Simbolo("-") => OperadorBinario::Menos,
                _ => return Ok(esquerda),
            };
            self.avancar();
            let direita = self.multiplicativa()?;
            esquerda = binaria(operador, esquerda, direita);
        }
    }

    fn multiplicativa(&mut self) -> Result<Expr, ErroConsulta> {
        let mut esquerda = self.unaria()?;
        loop {
            let operador = match self.atual().token {
                Token::Simbolo("*") => OperadorBinario::Vezes,
                Token::Simbolo("/") => OperadorBinario::Dividido,
                _ => return Ok(esquerda),
            };
            self.avancar();
            let direita = self.unaria()?;
            esquerda = binaria(operador, esquerda, direita);
        }
    }

    fn unaria(&mut self) -> Result<Expr, ErroConsulta> {
        if self.eh_simbolo("!") {
            self.avancar();
            return Ok(Expr::Negacao(Box::new(self.unaria()?)));
        }
        if self.eh_simbolo("-") {
            self.avancar();
            return Ok(Expr::Negativo(Box::new(self.unaria()?)));
        }
        self.posfixa()
    }

    fn posfixa(&mut self) -> Result<Expr, ErroConsulta> {
        let mut expressao = self.primaria()?;
        loop {
            if self.eh_simbolo(".") {
                self.avancar();
                let Token::Palavra(nome) = &self.atual().token else {
                    return Err(self.erro_esperava("um nome de campo depois de \".\""));
                };
                let nome = nome.clone();
                self.avancar();
                if self.eh_simbolo("(") {
                    let argumentos = self.argumentos()?;
                    expressao = Expr::Metodo {
                        alvo: Box::new(expressao),
                        nome,
                        argumentos,
                    };
                } else {
                    expressao = Expr::Campo {
                        alvo: Box::new(expressao),
                        nome,
                    };
                }
            } else if self.eh_simbolo("[") {
                self.avancar();
                let indice = self.expressao()?;
                self.esperar_simbolo("]")?;
                expressao = Expr::Indice {
                    alvo: Box::new(expressao),
                    indice: Box::new(indice),
                };
            } else {
                return Ok(expressao);
            }
        }
    }

    fn primaria(&mut self) -> Result<Expr, ErroConsulta> {
        let atual = self.atual().clone();
        match &atual.token {
            Token::Numero(n) => {
                self.avancar();
                Ok(Expr::Literal(Literal::Numero(*n)))
            }
            Token::Texto(t) => {
                self.avancar();
                Ok(Expr::Literal(Literal::Texto(t.clone())))
            }
            Token::Link(l) => {
                self.avancar();
                Ok(Expr::Literal(Literal::Link(l.clone())))
            }
            Token::Palavra(p) => {
                let minusculo = p.to_lowercase();
                match minusculo.as_str() {
                    "true" => {
                        self.avancar();
                        return Ok(Expr::Literal(Literal::Booleano(true)));
                    }
                    "false" => {
                        self.avancar();
                        return Ok(Expr::Literal(Literal::Booleano(false)));
                    }
                    "null" => {
                        self.avancar();
                        return Ok(Expr::Literal(Literal::Nulo));
                    }
                    _ => {}
                }
                if RESERVADAS.contains(&minusculo.as_str()) {
                    return Err(self.erro_esperava("uma expressão"));
                }
                self.avancar();
                if self.eh_simbolo("(") {
                    let argumentos = self.argumentos()?;
                    return Ok(Expr::Chamada {
                        funcao: minusculo,
                        argumentos,
                    });
                }
                Ok(Expr::Variavel(p.clone()))
            }
            Token::Simbolo("(") => {
                self.avancar();
                let expressao = self.expressao()?;
                self.esperar_simbolo(")")?;
                Ok(expressao)
            }
            Token::Simbolo("[") => {
                self.avancar();
                let mut itens = Vec::new();
                if !self.eh_simbolo("]") {
                    loop {
                        itens.push(self.expressao()?);
                        if self.eh_simbolo(",") {
                            self.avancar();
                        } else {
                            break;
                        }
                    }
                }
                self.esperar_simbolo("]")?;
                Ok(Expr::Lista(itens))
            }
            _ => Err(self.erro_esperava("uma expressão")),
        }
    }

    /// "(" [expressão ("," expressão)*] ")".
    fn argumentos(&mut self) -> Result<Vec<Expr>, ErroConsulta> {
        self.esperar_simbolo("(")?;
        let mut argumentos = Vec::new();
        if !self.eh_simbolo(")") {
            loop {
                argumentos.push(self.expressao()?);
                if self.eh_simbolo(",") {
                    self.avancar();
                } else {
                    break;
                }
            }
        }
        self.esperar_simbolo(")")?;
        Ok(argumentos)
    }
}

fn binaria(operador: OperadorBinario, esquerda: Expr, direita: Expr) -> Expr {
    Expr::Binaria {
        operador,
        esquerda: Box::new(esquerda),
        direita: Box::new(direita),
    }
}
