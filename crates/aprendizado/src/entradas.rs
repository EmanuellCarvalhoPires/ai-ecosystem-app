//! Formato do arquivo da Memória curada: um frontmatter opcional seguido das entradas, separadas
//! por uma linha só com `§`. Entradas podem ter várias linhas. O orçamento conta só os caracteres
//! das entradas unidas pelo separador (o frontmatter fica de fora).

use serde::Serialize;

/// Linha que separa duas entradas.
pub const DELIMITADOR: &str = "§";
/// Separador entre entradas no texto gravado.
const SEPARADOR: &str = "\n§\n";

/// Arquivo da Memória curada já dividido em frontmatter e entradas.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct DocumentoMemoria {
    /// Frontmatter com os `---` e a quebra de linha final, ou vazio.
    pub cabecalho: String,
    /// Entradas, sem espaços nas pontas.
    pub entradas: Vec<String>,
}

/// Uma entrada como as tools a mostram.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct EntradaListada {
    /// Posição a partir de 1.
    pub indice: usize,
    pub caracteres: usize,
    pub texto: String,
}

impl DocumentoMemoria {
    /// Lê o texto do arquivo (aceita CRLF).
    pub fn ler(texto: &str) -> Self {
        let texto = texto.replace("\r\n", "\n");
        let (cabecalho, corpo) = separar_frontmatter(&texto);
        let mut entradas = Vec::new();
        let mut atual = String::new();
        for linha in corpo.split('\n') {
            if linha.trim() == DELIMITADOR {
                empurrar(&mut entradas, &atual);
                atual.clear();
            } else {
                atual.push_str(linha);
                atual.push('\n');
            }
        }
        empurrar(&mut entradas, &atual);
        Self {
            cabecalho,
            entradas,
        }
    }

    /// Texto a gravar: frontmatter, entradas separadas por `§` e quebra de linha final.
    pub fn texto(&self) -> String {
        let corpo = self.entradas.join(SEPARADOR);
        if corpo.is_empty() {
            self.cabecalho.clone()
        } else {
            format!("{}{corpo}\n", self.cabecalho)
        }
    }

    /// Caracteres que contam no orçamento.
    pub fn caracteres(&self) -> usize {
        contar_caracteres(&self.entradas)
    }

    /// Entradas numeradas a partir de 1.
    pub fn listar(&self) -> Vec<EntradaListada> {
        self.entradas
            .iter()
            .enumerate()
            .map(|(i, texto)| EntradaListada {
                indice: i + 1,
                caracteres: texto.chars().count(),
                texto: texto.clone(),
            })
            .collect()
    }
}

/// Caracteres das entradas unidas pelo separador.
pub fn contar_caracteres(entradas: &[String]) -> usize {
    if entradas.is_empty() {
        return 0;
    }
    let separadores = (entradas.len() - 1) * SEPARADOR.chars().count();
    entradas.iter().map(|e| e.chars().count()).sum::<usize>() + separadores
}

/// Normaliza o texto de uma entrada nova: CRLF vira LF e as pontas perdem os espaços.
pub fn normalizar_entrada(texto: &str) -> String {
    texto.replace("\r\n", "\n").trim().to_string()
}

/// Verdadeiro se o texto tem uma linha só com o delimitador (quebraria a entrada em duas).
pub fn contem_delimitador(texto: &str) -> bool {
    texto.lines().any(|l| l.trim() == DELIMITADOR)
}

fn empurrar(entradas: &mut Vec<String>, bruto: &str) {
    let limpo = bruto.trim();
    if !limpo.is_empty() {
        entradas.push(limpo.to_string());
    }
}

/// Separa o frontmatter (com os `---`) do corpo. Espera texto com LF.
pub fn separar_frontmatter(texto: &str) -> (String, &str) {
    let Some(resto) = texto.strip_prefix("---\n") else {
        return (String::new(), texto);
    };
    let mut posicao = 0;
    for linha in resto.split_inclusive('\n') {
        posicao += linha.len();
        if linha.trim_end() == "---" {
            let fim = 4 + posicao;
            let mut cabecalho = texto[..fim].to_string();
            if !cabecalho.ends_with('\n') {
                cabecalho.push('\n');
            }
            return (cabecalho, &texto[fim..]);
        }
    }
    (String::new(), texto)
}

#[cfg(test)]
mod testes {
    use super::*;

    #[test]
    fn le_e_grava_entradas_multilinha() {
        let doc = DocumentoMemoria::ler("primeira\nlinha 2\n§\nsegunda\n");
        assert_eq!(doc.entradas, vec!["primeira\nlinha 2", "segunda"]);
        assert_eq!(doc.texto(), "primeira\nlinha 2\n§\nsegunda\n");
    }

    #[test]
    fn frontmatter_fica_fora_do_orcamento() {
        let texto = "---\nrepositorio: c:/x\n---\nabc\n§\nde\n";
        let doc = DocumentoMemoria::ler(texto);
        assert_eq!(doc.cabecalho, "---\nrepositorio: c:/x\n---\n");
        assert_eq!(doc.entradas, vec!["abc", "de"]);
        assert_eq!(doc.caracteres(), 3 + 3 + 2);
        assert_eq!(doc.texto(), texto);
    }

    #[test]
    fn aceita_crlf_e_ignora_entradas_vazias() {
        let doc = DocumentoMemoria::ler("a\r\n§\r\n\r\n§\r\nb\r\n");
        assert_eq!(doc.entradas, vec!["a", "b"]);
    }

    #[test]
    fn contagem_usa_caracteres_e_nao_bytes() {
        assert_eq!(contar_caracteres(&["ção".to_string()]), 3);
        assert_eq!(contar_caracteres(&[]), 0);
    }
}
