//! Análise léxica: transforma o texto de uma consulta em tokens com posição.

use crate::erros::{ErroConsulta, Posicao};

/// Símbolos de dois caracteres, testados antes dos de um caractere.
const SIMBOLOS_DUPLOS: [&str; 6] = ["!=", "==", "<=", ">=", "&&", "||"];

/// Símbolos de um caractere.
const SIMBOLOS_SIMPLES: [&str; 14] = [
    "(", ")", "[", "]", ",", ".", "=", "<", ">", "+", "-", "*", "/", "!",
];

/// Um token da consulta.
#[derive(Debug, Clone, PartialEq)]
pub enum Token {
    /// Identificador ou palavra-chave, como escrito.
    Palavra(String),
    /// Texto entre aspas, com os escapes já resolvidos.
    Texto(String),
    /// Número (inteiro ou com ponto decimal).
    Numero(f64),
    /// Tag sem o "#", ex.: "dev/projeto".
    Tag(String),
    /// Conteúdo entre "[[" e "]]" (pode ser vazio).
    Link(String),
    /// Operador ou pontuação.
    Simbolo(&'static str),
    /// Fim do texto.
    Fim,
}

/// Token com a posição de início (linha e coluna) e o intervalo em bytes no texto original.
#[derive(Debug, Clone, PartialEq)]
pub struct TokenPos {
    pub token: Token,
    pub posicao: Posicao,
    pub inicio: usize,
    pub fim: usize,
}

/// Percorre o texto caractere a caractere, acompanhando linha e coluna.
struct Leitor<'a> {
    texto: &'a str,
    caracteres: Vec<(usize, char)>,
    indice: usize,
    linha: usize,
    coluna: usize,
}

impl<'a> Leitor<'a> {
    fn novo(texto: &'a str) -> Self {
        Self {
            texto,
            caracteres: texto.char_indices().collect(),
            indice: 0,
            linha: 1,
            coluna: 1,
        }
    }

    /// Caractere `deslocamento` posições à frente do atual, sem consumir.
    fn espiar(&self, deslocamento: usize) -> Option<char> {
        self.caracteres
            .get(self.indice + deslocamento)
            .map(|&(_, caractere)| caractere)
    }

    /// Byte do caractere atual (ou o tamanho do texto, no fim).
    fn byte(&self) -> usize {
        self.caracteres
            .get(self.indice)
            .map_or(self.texto.len(), |&(byte, _)| byte)
    }

    fn posicao(&self) -> Posicao {
        Posicao {
            linha: self.linha,
            coluna: self.coluna,
        }
    }

    /// Consome e devolve o caractere atual.
    fn avancar(&mut self) -> Option<char> {
        let caractere = self.espiar(0)?;
        self.indice += 1;
        if caractere == '\n' {
            self.linha += 1;
            self.coluna = 1;
        } else {
            self.coluna += 1;
        }
        Some(caractere)
    }

    /// Consome caracteres enquanto a condição valer.
    fn avancar_enquanto(&mut self, condicao: impl Fn(char) -> bool) {
        while let Some(caractere) = self.espiar(0) {
            if !condicao(caractere) {
                break;
            }
            self.avancar();
        }
    }

    fn fatia(&self, inicio: usize, fim: usize) -> &'a str {
        self.texto.get(inicio..fim).unwrap_or("")
    }
}

/// Transforma o texto em tokens. A lista sempre termina com `Token::Fim`.
pub fn tokenizar(texto: &str) -> Result<Vec<TokenPos>, ErroConsulta> {
    let mut leitor = Leitor::novo(texto);
    let mut tokens = Vec::new();

    while let Some(caractere) = leitor.espiar(0) {
        // Espaços e quebras de linha só separam tokens.
        if matches!(caractere, ' ' | '\t' | '\r' | '\n') {
            leitor.avancar();
            continue;
        }
        // Comentário até o fim da linha.
        if caractere == '/' && leitor.espiar(1) == Some('/') {
            leitor.avancar_enquanto(|c| c != '\n');
            continue;
        }

        let inicio = leitor.byte();
        let posicao = leitor.posicao();
        let token = if caractere.is_alphabetic() || caractere == '_' {
            leitor.avancar();
            leitor.avancar_enquanto(|c| c.is_alphanumeric() || c == '_' || c == '-');
            Token::Palavra(leitor.fatia(inicio, leitor.byte()).to_string())
        } else if caractere.is_ascii_digit() {
            ler_numero(&mut leitor, inicio, posicao)?
        } else if caractere == '"' || caractere == '\'' {
            ler_texto(&mut leitor, caractere, posicao)?
        } else if caractere == '#' {
            leitor.avancar();
            let inicio_tag = leitor.byte();
            leitor.avancar_enquanto(|c| c.is_alphanumeric() || matches!(c, '_' | '-' | '/'));
            let tag = leitor.fatia(inicio_tag, leitor.byte());
            if tag.is_empty() {
                return Err(ErroConsulta::em("Tag vazia.", posicao));
            }
            Token::Tag(tag.to_string())
        } else if caractere == '[' && leitor.espiar(1) == Some('[') {
            ler_link(&mut leitor, posicao)?
        } else if let Some(simbolo) = simbolo_em(caractere, leitor.espiar(1)) {
            for _ in simbolo.chars() {
                leitor.avancar();
            }
            Token::Simbolo(simbolo)
        } else {
            return Err(ErroConsulta::em(
                format!("Caractere inesperado: {caractere}"),
                posicao,
            ));
        };
        tokens.push(TokenPos {
            token,
            posicao,
            inicio,
            fim: leitor.byte(),
        });
    }

    tokens.push(TokenPos {
        token: Token::Fim,
        posicao: leitor.posicao(),
        inicio: texto.len(),
        fim: texto.len(),
    });
    Ok(tokens)
}

/// Dígitos com ponto decimal opcional (o ponto só conta se vier seguido de dígito).
fn ler_numero(
    leitor: &mut Leitor<'_>,
    inicio: usize,
    posicao: Posicao,
) -> Result<Token, ErroConsulta> {
    leitor.avancar_enquanto(|c| c.is_ascii_digit());
    if leitor.espiar(0) == Some('.') && leitor.espiar(1).is_some_and(|c| c.is_ascii_digit()) {
        leitor.avancar();
        leitor.avancar_enquanto(|c| c.is_ascii_digit());
    }
    let fatia = leitor.fatia(inicio, leitor.byte());
    fatia
        .parse::<f64>()
        .map(Token::Numero)
        .map_err(|_| ErroConsulta::em(format!("Número inválido: {fatia}."), posicao))
}

/// Texto entre aspas (duplas ou simples), resolvendo os escapes \" \' \\ \n \t.
/// Outros escapes ficam como escritos (a barra invertida é mantida).
fn ler_texto(leitor: &mut Leitor<'_>, aspa: char, posicao: Posicao) -> Result<Token, ErroConsulta> {
    let sem_fechamento = || ErroConsulta::em("Texto sem aspas de fechamento.", posicao);
    leitor.avancar();
    let mut texto = String::new();
    loop {
        match leitor.avancar() {
            None => return Err(sem_fechamento()),
            Some(caractere) if caractere == aspa => break,
            Some('\\') => match leitor.avancar() {
                None => return Err(sem_fechamento()),
                Some('"') => texto.push('"'),
                Some('\'') => texto.push('\''),
                Some('\\') => texto.push('\\'),
                Some('n') => texto.push('\n'),
                Some('t') => texto.push('\t'),
                Some(outro) => {
                    texto.push('\\');
                    texto.push(outro);
                }
            },
            Some(caractere) => texto.push(caractere),
        }
    }
    Ok(Token::Texto(texto))
}

/// Link entre "[[" e "]]"; o conteúdo vai bruto.
fn ler_link(leitor: &mut Leitor<'_>, posicao: Posicao) -> Result<Token, ErroConsulta> {
    leitor.avancar();
    leitor.avancar();
    let inicio_conteudo = leitor.byte();
    loop {
        match leitor.espiar(0) {
            None => return Err(ErroConsulta::em("Link sem ]] de fechamento.", posicao)),
            Some(']') if leitor.espiar(1) == Some(']') => {
                let conteudo = leitor.fatia(inicio_conteudo, leitor.byte()).to_string();
                leitor.avancar();
                leitor.avancar();
                return Ok(Token::Link(conteudo));
            }
            Some(_) => {
                leitor.avancar();
            }
        }
    }
}

/// Símbolo que começa no caractere atual, testando primeiro os de dois caracteres.
fn simbolo_em(atual: char, seguinte: Option<char>) -> Option<&'static str> {
    if let Some(seguinte) = seguinte {
        let par: String = [atual, seguinte].iter().collect();
        if let Some(simbolo) = SIMBOLOS_DUPLOS.iter().find(|s| **s == par).copied() {
            return Some(simbolo);
        }
    }
    let mut buffer = [0u8; 4];
    let unico: &str = atual.encode_utf8(&mut buffer);
    SIMBOLOS_SIMPLES.iter().find(|s| **s == unico).copied()
}
