//! Leitor de formato wire do Protobuf sem schema (para blobs do Antigravity).
//!
//! Nunca falha ou entra em pânico: qualquer blob inválido devolve lista vazia.

/// Valor decodificado de um campo no wire format do Protobuf.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ValorPb<'a> {
    Varint(u64),
    Bytes(&'a [u8]),
}

impl<'a> ValorPb<'a> {
    /// Devolve o valor inteiro caso seja um varint (`wire = 0`).
    pub fn como_varint(&self) -> Option<u64> {
        match self {
            ValorPb::Varint(v) => Some(*v),
            ValorPb::Bytes(_) => None,
        }
    }

    /// Devolve a fatia de bytes caso seja um campo de bytes (`wire = 1, 2, 5`).
    pub fn como_bytes(&self) -> Option<&'a [u8]> {
        match self {
            ValorPb::Bytes(b) => Some(b),
            ValorPb::Varint(_) => None,
        }
    }

    /// Decodifica bytes como UTF-8 com substituição de sequências inválidas (vazio para varint).
    pub fn como_texto(&self) -> String {
        match self {
            ValorPb::Bytes(b) => String::from_utf8_lossy(b).into_owned(),
            ValorPb::Varint(_) => String::new(),
        }
    }
}

/// Campo de primeiro nível extraído de uma mensagem Protobuf.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CampoPb<'a> {
    pub campo: u64,
    pub wire: u8,
    pub valor: ValorPb<'a>,
}

fn ler_varint(buf: &[u8], inicio: usize) -> Option<(u64, usize)> {
    let mut resultado: u64 = 0;
    let mut deslocamento: u32 = 0;
    let mut i = inicio;

    while i < buf.len() {
        let byte = buf[i];
        i += 1;
        if deslocamento >= 64 {
            return None;
        }
        // No 10º byte (bit 63), apenas 0 ou 1 cabem em u64 sem continuação nem estouro.
        if deslocamento == 63 && byte > 1 {
            return None;
        }
        resultado |= u64::from(byte & 0x7f) << deslocamento;
        if (byte & 0x80) == 0 {
            return Some((resultado, i));
        }
        deslocamento += 7;
    }

    None
}

/// Extrai os campos de primeiro nível de uma mensagem em ordem.
///
/// Devolve lista vazia se o buffer estiver corrompido ou não representar uma mensagem válida.
pub fn campos_pb(buf: &[u8]) -> Vec<CampoPb<'_>> {
    let mut saida = Vec::new();
    let mut i = 0;

    while i < buf.len() {
        let Some((chave, prox)) = ler_varint(buf, i) else {
            return Vec::new();
        };
        i = prox;
        let campo = chave >> 3;
        let wire = (chave & 0x07) as u8;
        if campo == 0 {
            return Vec::new();
        }

        match wire {
            0 => {
                let Some((valor, prox_val)) = ler_varint(buf, i) else {
                    return Vec::new();
                };
                saida.push(CampoPb {
                    campo,
                    wire,
                    valor: ValorPb::Varint(valor),
                });
                i = prox_val;
            }
            1 | 5 => {
                let tam = if wire == 1 { 8 } else { 4 };
                let Some(fim) = i.checked_add(tam) else {
                    return Vec::new();
                };
                if fim > buf.len() {
                    return Vec::new();
                }
                saida.push(CampoPb {
                    campo,
                    wire,
                    valor: ValorPb::Bytes(&buf[i..fim]),
                });
                i = fim;
            }
            2 => {
                let Some((tam_u64, prox_dados)) = ler_varint(buf, i) else {
                    return Vec::new();
                };
                let Ok(tam) = usize::try_from(tam_u64) else {
                    return Vec::new();
                };
                let Some(fim) = prox_dados.checked_add(tam) else {
                    return Vec::new();
                };
                if fim > buf.len() {
                    return Vec::new();
                }
                saida.push(CampoPb {
                    campo,
                    wire,
                    valor: ValorPb::Bytes(&buf[prox_dados..fim]),
                });
                i = fim;
            }
            _ => return Vec::new(),
        }
    }

    saida
}

/// Devolve o primeiro valor encontrado seguindo o caminho de números de campo (ex.: `&[20, 1]`).
pub fn obter_pb<'a>(buf: &'a [u8], caminho: &[u64]) -> Option<ValorPb<'a>> {
    if caminho.is_empty() {
        return None;
    }
    let mut atual = ValorPb::Bytes(buf);
    for &campo in caminho {
        let ValorPb::Bytes(bytes) = atual else {
            return None;
        };
        atual = campos_pb(bytes)
            .into_iter()
            .find(|f| f.campo == campo)?
            .valor;
    }
    Some(atual)
}

/// Devolve todos os valores de um campo repetido no primeiro nível do buffer.
pub fn todos_pb(buf: &[u8], campo: u64) -> Vec<ValorPb<'_>> {
    campos_pb(buf)
        .into_iter()
        .filter(|f| f.campo == campo)
        .map(|f| f.valor)
        .collect()
}

/// Decodifica um valor Protobuf como texto UTF-8 (vazio se ausente ou varint).
pub fn texto_pb(valor: Option<&ValorPb<'_>>) -> String {
    valor.map(ValorPb::como_texto).unwrap_or_default()
}

/// Extrai os segundos de uma mensagem Timestamp Protobuf (`{1: seconds, 2: nanos}`).
pub fn segundos_pb(valor: Option<&ValorPb<'_>>) -> Option<i64> {
    let ValorPb::Bytes(bytes) = valor? else {
        return None;
    };
    let ValorPb::Varint(segundos) = obter_pb(bytes, &[1])? else {
        return None;
    };
    i64::try_from(segundos).ok()
}
