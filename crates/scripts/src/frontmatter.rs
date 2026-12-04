//! Leitor e analisador de frontmatter YAML e extração do corpo da nota.

use regex::Regex;
use std::collections::BTreeMap;

/// Valor de uma propriedade de frontmatter: texto único ou lista de textos.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Valor {
    Texto(String),
    Lista(Vec<String>),
}

impl Valor {
    /// Retorna o valor como fatia de string se for Texto.
    pub fn como_texto(&self) -> Option<&str> {
        match self {
            Valor::Texto(s) => Some(s.as_str()),
            Valor::Lista(_) => None,
        }
    }

    /// Retorna o valor como vetor de strings: se for Texto, devolve vetor de 1 elemento; se Lista, a lista.
    pub fn como_lista(&self) -> Vec<String> {
        match self {
            Valor::Texto(s) => vec![s.clone()],
            Valor::Lista(l) => l.clone(),
        }
    }
}

/// Dicionário ordenado de propriedades do frontmatter.
pub type Props = BTreeMap<String, Valor>;

/// Normaliza quebras de linha substituindo `\r\n` por `\n`.
pub fn normalizar_quebras(texto: &str) -> String {
    texto.replace("\r\n", "\n")
}

/// Apara espaços; se tem 2 ou mais caracteres e o primeiro é igual ao último e é " ou ', remove as aspas.
pub fn limpar(v: &str) -> String {
    let s = v.trim();
    let count = s.chars().count();
    if count >= 2 {
        let first = s.chars().next().unwrap();
        let last = s.chars().last().unwrap();
        if (first == '"' || first == '\'') && first == last {
            let skip_first = first.len_utf8();
            let skip_last = last.len_utf8();
            return s[skip_first..s.len() - skip_last].to_string();
        }
    }
    s.to_string()
}

/// Extrai as propriedades de frontmatter YAML no formato simplificado das notas do cofre.
pub fn ler_props(texto: &str) -> Props {
    let texto = normalizar_quebras(texto);
    if !texto.starts_with("---\n") {
        return BTreeMap::new();
    }
    let Some(fim_rel) = texto[4..].find("\n---") else {
        return BTreeMap::new();
    };
    let fim = 4 + fim_rel;
    let bloco = &texto[4..fim];

    let re_linha = Regex::new(r"^([^\s:#][^:]*):\s*(.*)$").unwrap();
    let re_item = Regex::new(r"^\s+-\s+").unwrap();

    let mut props = BTreeMap::new();
    let mut chave_atual: Option<String> = None;

    for linha in bloco.lines() {
        if let Some(caps) = re_linha.captures(linha) {
            let chave = caps.get(1).unwrap().as_str().trim().to_string();
            let valor_cru = caps.get(2).map(|m| m.as_str()).unwrap_or("");
            let valor_limpo = limpar(valor_cru);
            chave_atual = Some(chave.clone());
            if valor_limpo.is_empty() {
                props.insert(chave, Valor::Lista(Vec::new()));
            } else {
                props.insert(chave, Valor::Texto(valor_limpo));
            }
        } else if let Some(ref chave) = chave_atual {
            if re_item.is_match(linha) {
                let sem_prefixo = re_item.replace(linha, "");
                let item = limpar(&sem_prefixo);
                match props.get_mut(chave) {
                    Some(Valor::Texto(t)) => {
                        let antigo = std::mem::take(t);
                        let mut lista = Vec::new();
                        if !antigo.is_empty() {
                            lista.push(antigo);
                        }
                        lista.push(item);
                        props.insert(chave.clone(), Valor::Lista(lista));
                    }
                    Some(Valor::Lista(l)) => {
                        l.push(item);
                    }
                    None => {
                        props.insert(chave.clone(), Valor::Lista(vec![item]));
                    }
                }
            }
        }
    }

    props
}

/// Devolve as tags da nota com o prefixo '#' removido de cada uma.
pub fn tags(props: &Props) -> Vec<String> {
    props
        .get("tags")
        .map(|v| {
            v.como_lista()
                .into_iter()
                .map(|t| t.strip_prefix('#').unwrap_or(&t).to_string())
                .collect()
        })
        .unwrap_or_default()
}

/// Extrai o corpo da nota descartando o bloco de frontmatter inicial, devolvendo o resto aparado mais "\n".
pub fn corpo_da_nota(texto: &str) -> String {
    let mut texto = normalizar_quebras(texto);
    if texto.starts_with("---\n") {
        let fim = texto[4..].find("\n---").map(|i| i + 4);
        let start_search = match fim {
            Some(f) => f + 1,
            None => 0,
        };
        if let Some(pos) = texto[start_search..].find('\n') {
            texto = texto[start_search + pos + 1..].to_string();
        } else {
            texto = String::new();
        }
    }
    let aparado = texto.trim();
    format!("{aparado}\n")
}
