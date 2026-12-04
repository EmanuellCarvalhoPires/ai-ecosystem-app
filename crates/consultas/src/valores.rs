//! Valores das consultas: o que uma expressão produz, a igualdade e a ordem entre eles (como no
//! Dataview), a conversão do frontmatter e a forma serializada que vai para a interface.

use std::cmp::Ordering;

use ai_ecosystem_index::links::ResolvedorLinks;
use chrono::{DateTime, FixedOffset, Local, NaiveDate, NaiveDateTime, Offset, TimeZone};
use serde::Serialize;

/// Link para uma nota. `caminho` é o destino resolvido (None se não resolve); `alvo` é o destino
/// como escrito, sem o "|apelido"; `exibicao` é o apelido, se houver.
#[derive(Debug, Clone, PartialEq)]
pub struct LinkValor {
    pub caminho: Option<String>,
    pub alvo: String,
    pub exibicao: Option<String>,
}

impl LinkValor {
    /// Nome do arquivo do link, sem pasta e sem ".md" (do caminho resolvido ou, sem ele, do alvo
    /// sem a parte a partir do "#").
    pub fn nome(&self) -> String {
        let base = match &self.caminho {
            Some(caminho) => caminho.as_str(),
            None => self.alvo.split('#').next().unwrap_or(&self.alvo),
        };
        let ultimo = base.rsplit('/').next().unwrap_or(base);
        sem_md(ultimo).to_string()
    }

    /// Texto que aparece para o usuário: o apelido ou o nome do arquivo.
    pub fn texto(&self) -> String {
        match &self.exibicao {
            Some(exibicao) => exibicao.clone(),
            None => self.nome(),
        }
    }
}

/// Valor de uma expressão.
#[derive(Debug, Clone, PartialEq)]
pub enum Valor {
    Nulo,
    Booleano(bool),
    Numero(f64),
    Texto(String),
    Data(NaiveDate),
    DataHora(DateTime<FixedOffset>),
    Link(LinkValor),
    Lista(Vec<Valor>),
    /// Pares chave e valor, na ordem em que foram definidos.
    Objeto(Vec<(String, Valor)>),
}

/// Valor pronto para a interface, serializado como `{"tipo": ..., "valor": ...}`.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(tag = "tipo", content = "valor", rename_all = "snake_case")]
pub enum ValorSaida {
    Nulo,
    Booleano(bool),
    Numero(f64),
    Texto(String),
    /// AAAA-MM-DD.
    Data(String),
    /// RFC 3339, com o fuso.
    DataHora(String),
    Link {
        caminho: Option<String>,
        alvo: String,
        exibicao: String,
    },
    Lista(Vec<ValorSaida>),
    Objeto(Vec<ParSaida>),
}

/// Par chave e valor de um objeto na saída.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct ParSaida {
    pub chave: String,
    pub valor: ValorSaida,
}

/// Tira o ".md" final, sem diferenciar maiúsculas.
pub(crate) fn sem_md(texto: &str) -> &str {
    let Some(corte) = texto.len().checked_sub(3) else {
        return texto;
    };
    match texto.get(corte..) {
        Some(fim) if fim.eq_ignore_ascii_case(".md") => &texto[..corte],
        _ => texto,
    }
}

/// Verdade do valor: Nulo é falso; número diferente de zero, texto, lista e objeto não vazios
/// são verdadeiros; datas e links são sempre verdadeiros.
pub fn verdadeiro(v: &Valor) -> bool {
    match v {
        Valor::Nulo => false,
        Valor::Booleano(b) => *b,
        Valor::Numero(n) => *n != 0.0,
        Valor::Texto(t) => !t.is_empty(),
        Valor::Lista(itens) => !itens.is_empty(),
        Valor::Objeto(pares) => !pares.is_empty(),
        Valor::Data(_) | Valor::DataHora(_) | Valor::Link(_) => true,
    }
}

/// Data e hora local a partir de milissegundos desde 1970.
pub fn data_hora_de_ms(ms: i64) -> Option<DateTime<FixedOffset>> {
    Local
        .timestamp_millis_opt(ms)
        .earliest()
        .map(|d| d.with_timezone(&d.offset().fix()))
}

/// Data e hora sem fuso, interpretada no fuso local (como UTC se ela não existir no fuso local).
fn no_fuso_local(naive: NaiveDateTime) -> DateTime<FixedOffset> {
    match Local.from_local_datetime(&naive).earliest() {
        Some(d) => d.with_timezone(&d.offset().fix()),
        None => naive.and_utc().fixed_offset(),
    }
}

/// Instante em milissegundos; a Data conta como meia-noite local.
fn instante_ms(v: &Valor) -> Option<i64> {
    match v {
        Valor::Data(d) => {
            Some(no_fuso_local(d.and_time(chrono::NaiveTime::MIN)).timestamp_millis())
        }
        Valor::DataHora(d) => Some(d.timestamp_millis()),
        _ => None,
    }
}

/// Chave de comparação de um link sem caminho resolvido: o alvo sem ".md", em minúsculas.
fn alvo_normalizado(link: &LinkValor) -> String {
    sem_md(&link.alvo).to_lowercase()
}

fn links_iguais(a: &LinkValor, b: &LinkValor) -> bool {
    match (&a.caminho, &b.caminho) {
        (Some(x), Some(y)) => x == y,
        _ => alvo_normalizado(a) == alvo_normalizado(b),
    }
}

/// Igualdade como no Dataview: links pelo destino, datas pelo instante, listas item a item.
/// Tipos diferentes nunca são iguais (Data e DataHora são o mesmo tipo para isso).
pub fn iguais(a: &Valor, b: &Valor) -> bool {
    match (a, b) {
        (Valor::Nulo, Valor::Nulo) => true,
        (Valor::Booleano(x), Valor::Booleano(y)) => x == y,
        (Valor::Numero(x), Valor::Numero(y)) => x == y,
        (Valor::Texto(x), Valor::Texto(y)) => x == y,
        (Valor::Data(x), Valor::Data(y)) => x == y,
        (Valor::Data(_) | Valor::DataHora(_), Valor::Data(_) | Valor::DataHora(_)) => {
            instante_ms(a) == instante_ms(b)
        }
        (Valor::Link(x), Valor::Link(y)) => links_iguais(x, y),
        (Valor::Lista(x), Valor::Lista(y)) => {
            x.len() == y.len() && x.iter().zip(y).all(|(i, j)| iguais(i, j))
        }
        (Valor::Objeto(x), Valor::Objeto(y)) => {
            x.len() == y.len()
                && x.iter()
                    .all(|(k, v)| y.iter().any(|(k2, v2)| k == k2 && iguais(v, v2)))
        }
        _ => false,
    }
}

/// Posição do tipo na ordem entre tipos diferentes.
fn ordem_do_tipo(v: &Valor) -> u8 {
    match v {
        Valor::Nulo => 0,
        Valor::Booleano(_) => 1,
        Valor::Numero(_) => 2,
        Valor::Data(_) | Valor::DataHora(_) => 3,
        Valor::Texto(_) => 4,
        Valor::Link(_) => 5,
        Valor::Lista(_) => 6,
        Valor::Objeto(_) => 7,
    }
}

/// Chave de ordem de um link: o caminho resolvido ou o alvo, em minúsculas.
fn chave_de_ordem_link(link: &LinkValor) -> String {
    link.caminho.as_deref().unwrap_or(&link.alvo).to_lowercase()
}

/// Ordem total entre valores: Nulo < Booleano < Numero < Data/DataHora < Texto < Link < Lista <
/// Objeto. Textos sem diferenciar maiúsculas (e, empatando, pelo original).
pub fn comparar(a: &Valor, b: &Valor) -> Ordering {
    let por_tipo = ordem_do_tipo(a).cmp(&ordem_do_tipo(b));
    if por_tipo != Ordering::Equal {
        return por_tipo;
    }
    match (a, b) {
        (Valor::Booleano(x), Valor::Booleano(y)) => x.cmp(y),
        (Valor::Numero(x), Valor::Numero(y)) => x.partial_cmp(y).unwrap_or(Ordering::Equal),
        (Valor::Data(x), Valor::Data(y)) => x.cmp(y),
        (Valor::Data(_) | Valor::DataHora(_), Valor::Data(_) | Valor::DataHora(_)) => {
            instante_ms(a).cmp(&instante_ms(b))
        }
        (Valor::Texto(x), Valor::Texto(y)) => x
            .to_lowercase()
            .cmp(&y.to_lowercase())
            .then_with(|| x.cmp(y)),
        (Valor::Link(x), Valor::Link(y)) => chave_de_ordem_link(x).cmp(&chave_de_ordem_link(y)),
        (Valor::Lista(x), Valor::Lista(y)) => {
            for (i, j) in x.iter().zip(y) {
                let ordem = comparar(i, j);
                if ordem != Ordering::Equal {
                    return ordem;
                }
            }
            x.len().cmp(&y.len())
        }
        (Valor::Objeto(x), Valor::Objeto(y)) => {
            for ((k1, v1), (k2, v2)) in x.iter().zip(y) {
                let ordem = k1.cmp(k2).then_with(|| comparar(v1, v2));
                if ordem != Ordering::Equal {
                    return ordem;
                }
            }
            x.len().cmp(&y.len())
        }
        _ => Ordering::Equal,
    }
}

/// Número como texto: inteiros sem ".0".
fn texto_do_numero(n: f64) -> String {
    if n.fract() == 0.0 && n.abs() < 1e15 {
        format!("{}", n as i64)
    } else {
        format!("{n}")
    }
}

/// Texto do valor, como aparece ao concatenar ou procurar dentro de um texto.
pub fn texto_de(v: &Valor) -> String {
    match v {
        Valor::Nulo => String::new(),
        Valor::Booleano(b) => b.to_string(),
        Valor::Numero(n) => texto_do_numero(*n),
        Valor::Texto(t) => t.clone(),
        Valor::Data(d) => d.format("%Y-%m-%d").to_string(),
        Valor::DataHora(d) => d.to_rfc3339(),
        Valor::Link(link) => link.texto(),
        Valor::Lista(itens) => itens.iter().map(texto_de).collect::<Vec<_>>().join(", "),
        Valor::Objeto(pares) => {
            let itens: Vec<String> = pares
                .iter()
                .map(|(chave, valor)| format!("{chave}: {}", texto_de(valor)))
                .collect();
            format!("{{ {} }}", itens.join(", "))
        }
    }
}

/// Converte o valor para a forma serializada da interface.
pub fn para_saida(v: &Valor) -> ValorSaida {
    match v {
        Valor::Nulo => ValorSaida::Nulo,
        Valor::Booleano(b) => ValorSaida::Booleano(*b),
        Valor::Numero(n) => ValorSaida::Numero(*n),
        Valor::Texto(t) => ValorSaida::Texto(t.clone()),
        Valor::Data(d) => ValorSaida::Data(d.format("%Y-%m-%d").to_string()),
        Valor::DataHora(d) => ValorSaida::DataHora(d.to_rfc3339()),
        Valor::Link(link) => ValorSaida::Link {
            caminho: link.caminho.clone(),
            alvo: link.alvo.clone(),
            exibicao: link.texto(),
        },
        Valor::Lista(itens) => ValorSaida::Lista(itens.iter().map(para_saida).collect()),
        Valor::Objeto(pares) => ValorSaida::Objeto(
            pares
                .iter()
                .map(|(chave, valor)| ParSaida {
                    chave: chave.clone(),
                    valor: para_saida(valor),
                })
                .collect(),
        ),
    }
}

/// Link a partir do conteúdo entre "[[" e "]]" ("Nota", "Nota|apelido", "Nota#Seção"), resolvido
/// a partir da nota `origem`.
pub fn link_de_conteudo(conteudo: &str, origem: &str, resolvedor: &ResolvedorLinks) -> LinkValor {
    let (alvo, exibicao) = match conteudo.split_once('|') {
        Some((alvo, exibicao)) => (alvo.trim(), Some(exibicao.trim())),
        None => (conteudo.trim(), None),
    };
    LinkValor {
        caminho: resolvedor.resolver(alvo, origem),
        alvo: alvo.to_string(),
        exibicao: exibicao.filter(|e| !e.is_empty()).map(str::to_string),
    }
}

/// Conteúdo do wikilink quando o texto inteiro (com trim) é um único "[[...]]".
fn wikilink_unico(texto: &str) -> Option<&str> {
    let interno = texto.trim().strip_prefix("[[")?.strip_suffix("]]")?;
    if interno.contains("[[") || interno.contains("]]") {
        return None;
    }
    Some(interno)
}

/// Os 10 primeiros caracteres têm a forma AAAA-MM-DD.
fn comeca_com_data(texto: &str) -> bool {
    let bytes = texto.as_bytes();
    bytes.len() >= 10
        && bytes[..10].iter().enumerate().all(|(i, c)| {
            if i == 4 || i == 7 {
                *c == b'-'
            } else {
                c.is_ascii_digit()
            }
        })
}

/// Data (AAAA-MM-DD) ou data e hora (AAAA-MM-DDTHH:MM, com segundos e fuso opcionais).
fn data_do_texto(texto: &str) -> Option<Valor> {
    if !comeca_com_data(texto) {
        return None;
    }
    if texto.len() == 10 {
        return NaiveDate::parse_from_str(texto, "%Y-%m-%d")
            .ok()
            .map(Valor::Data);
    }
    if texto.as_bytes().get(10) != Some(&b'T') {
        return None;
    }
    if let Ok(data_hora) = DateTime::parse_from_rfc3339(texto) {
        return Some(Valor::DataHora(data_hora));
    }
    for formato in ["%Y-%m-%dT%H:%M%:z", "%Y-%m-%dT%H:%M:%S%.f%:z"] {
        if let Ok(data_hora) = DateTime::parse_from_str(texto, formato) {
            return Some(Valor::DataHora(data_hora));
        }
    }
    for formato in ["%Y-%m-%dT%H:%MZ", "%Y-%m-%dT%H:%M:%S%.fZ"] {
        if let Ok(naive) = NaiveDateTime::parse_from_str(texto, formato) {
            return Some(Valor::DataHora(naive.and_utc().fixed_offset()));
        }
    }
    for formato in [
        "%Y-%m-%dT%H:%M",
        "%Y-%m-%dT%H:%M:%S",
        "%Y-%m-%dT%H:%M:%S%.f",
    ] {
        if let Ok(naive) = NaiveDateTime::parse_from_str(texto, formato) {
            return Some(Valor::DataHora(no_fuso_local(naive)));
        }
    }
    None
}

/// Converte um valor do frontmatter: texto que é só um wikilink vira Link (resolvido a partir de
/// `origem`); AAAA-MM-DD vira Data; AAAA-MM-DDTHH:MM (com segundos e fuso opcionais) vira
/// DataHora; listas e objetos são convertidos item a item.
pub fn valor_do_json(
    valor: &serde_json::Value,
    origem: &str,
    resolvedor: &ResolvedorLinks,
) -> Valor {
    use serde_json::Value;
    match valor {
        Value::Null => Valor::Nulo,
        Value::Bool(b) => Valor::Booleano(*b),
        Value::Number(n) => n.as_f64().map_or(Valor::Nulo, Valor::Numero),
        Value::String(texto) => {
            if let Some(conteudo) = wikilink_unico(texto) {
                return Valor::Link(link_de_conteudo(conteudo, origem, resolvedor));
            }
            data_do_texto(texto).unwrap_or_else(|| Valor::Texto(texto.clone()))
        }
        Value::Array(itens) => Valor::Lista(
            itens
                .iter()
                .map(|item| valor_do_json(item, origem, resolvedor))
                .collect(),
        ),
        Value::Object(mapa) => Valor::Objeto(
            mapa.iter()
                .map(|(chave, item)| (chave.clone(), valor_do_json(item, origem, resolvedor)))
                .collect(),
        ),
    }
}
