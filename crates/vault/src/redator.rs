//! Mascaramento e redação de credenciais (Redator).
//!
//! Suporta mascaramento de variantes completas (cru, base64, percent-encoding, hex, JSON, basic auth)
//! e mascaramento de trechos parciais (janela deslizante de 12 caracteres com algoritmo Rabin-Karp)
//! para segredos longos (>= 16 caracteres).

use base64::prelude::*;
use std::collections::{HashMap, HashSet};
use std::fmt;
use zeroize::Zeroizing;

use crate::agrupamentos::{extrair_strings_json, Sensibilidade};
use crate::modelo::{Segredo, TipoValor, Valor};

pub const MASCARA_PADRAO: &str = "***";
pub const MASCARA_INSPECTOR: &str = "[REDACTED]";

/// Tamanho mínimo de variante para mascaramento (evita colisão com palavras comuns curtas).
const MIN_TAMANHO_VARIANTE: usize = 4;

/// Tamanho da janela para busca parcial de fragmentos de token.
pub const JANELA_PARCIAL: usize = 12;

/// Segredos com pelo menos este tamanho são submetidos à busca parcial de fragmentos.
const MIN_SEGREDO_PARCIAL: usize = 16;

/// Values com pelo menos este tamanho são mascarados (values menores são ignorados para evitar falso positivo).
pub const MIN_TAMANHO_VALOR: usize = 6;

const BASE: u64 = 257;
const MOD: u64 = 2_147_483_629; // Primo abaixo de 2^31

/// Mascarador de credenciais do cofre de segredos.
pub struct Redator {
    mascara: String,
    variantes: Vec<String>,
    fontes_parciais: Vec<String>,
    /// Janelas das fontes parciais indexadas pelo hash, montadas uma vez na criação do redator
    /// (antes eram refeitas a cada chamada de `redigir`, o que deixava o resumo do catálogo lento).
    janelas: HashMap<u64, Vec<String>>,
}

impl Redator {
    /// Cria um novo redator a partir de pares de (valor_secreto, usuario_opcional).
    pub fn novo(
        valores: Vec<(Zeroizing<String>, Option<Zeroizing<String>>)>,
        mascara: &str,
    ) -> Self {
        let mut conjunto_variantes = HashSet::new();
        let mut fontes_parciais = Vec::new();

        for (val, usuario) in valores {
            for v in codificacoes_de(&val) {
                conjunto_variantes.insert(v);
            }

            if val.len() >= MIN_SEGREDO_PARCIAL {
                fontes_parciais.push(val.to_string());
                let b64 = BASE64_STANDARD.encode(val.as_bytes());
                fontes_parciais.push(b64.trim_end_matches('=').to_string());
            }

            if let Some(user) = usuario {
                let basic = BASE64_STANDARD
                    .encode(format!("{}:{}", user.as_str(), val.as_str()).as_bytes());
                conjunto_variantes.insert(basic.clone());
                conjunto_variantes.insert(basic.trim_end_matches('=').to_string());
                conjunto_variantes.insert(
                    basic
                        .replace('+', "-")
                        .replace('/', "_")
                        .trim_end_matches('=')
                        .to_string(),
                );

                let basic_sem_padding = basic.trim_end_matches('=').to_string();
                if basic_sem_padding.len() >= MIN_SEGREDO_PARCIAL {
                    fontes_parciais.push(basic_sem_padding);
                }
            }
        }

        let mut variantes: Vec<String> = conjunto_variantes
            .into_iter()
            .filter(|v| v.len() >= MIN_TAMANHO_VARIANTE)
            .collect();

        // Ordena da mais longa para a mais curta para priorizar substituição mais específica
        variantes.sort_by(|a, b| b.len().cmp(&a.len()).then_with(|| a.cmp(b)));

        let janelas = indexar_janelas(&fontes_parciais, JANELA_PARCIAL);
        Self {
            mascara: mascara.to_string(),
            variantes,
            fontes_parciais,
            janelas,
        }
    }

    /// Cria um redator a partir dos segredos e values de um cofre.
    pub fn de_cofre(segredos: &[Segredo], valores: &[Valor], mascara: &str) -> Self {
        Self::de_cofre_completo(segredos, valores, &[], mascara)
    }

    /// Cria um redator completo a partir dos segredos, values e agrupamentos de um cofre.
    pub fn de_cofre_completo(
        segredos: &[Segredo],
        valores: &[Valor],
        agrupamentos: &[crate::agrupamentos::Agrupamento],
        mascara: &str,
    ) -> Self {
        let mut entradas: Vec<(Zeroizing<String>, Option<Zeroizing<String>>)> = Vec::new();
        for s in segredos {
            entradas.push((
                Zeroizing::new(s.valor.expor().to_string()),
                s.usuario
                    .as_ref()
                    .map(|u| Zeroizing::new(u.expor().to_string())),
            ));
        }

        let mut valores_completos: Vec<&str> = Vec::new();
        for ag in agrupamentos {
            for campo in &ag.campos {
                let val_str = campo.valor.expor();
                if val_str.is_empty() {
                    continue;
                }
                match campo.sensibilidade {
                    Sensibilidade::Token => {
                        if campo.tipo_valor == TipoValor::Json {
                            if val_str.len() >= MIN_TAMANHO_VALOR {
                                valores_completos.push(val_str);
                            }
                            for folha in extrair_strings_json(val_str) {
                                if folha.len() >= MIN_TAMANHO_VALOR {
                                    entradas.push((Zeroizing::new(folha), None));
                                }
                            }
                        } else {
                            entradas.push((Zeroizing::new(val_str.to_string()), None));
                        }
                    }
                    Sensibilidade::DadoPessoal => {
                        if val_str.len() >= MIN_TAMANHO_VALOR {
                            valores_completos.push(val_str);
                        }
                    }
                    Sensibilidade::Visivel => {}
                }
            }
        }

        let mut redator = Self::novo(entradas, mascara);

        // Values, campos DadoPessoal e JSON bruto de Token com tamanho >= MIN_TAMANHO_VALOR entram apenas nas variantes completas, sem janela parcial
        let mut conjunto_extra = HashSet::new();
        for val_str in valores
            .iter()
            .map(|v| v.valor.expor())
            .chain(valores_completos)
        {
            if val_str.len() >= MIN_TAMANHO_VALOR {
                for enc in codificacoes_de(val_str) {
                    if enc.len() >= MIN_TAMANHO_VARIANTE {
                        conjunto_extra.insert(enc);
                    }
                }
            }
        }

        for v in redator.variantes {
            conjunto_extra.insert(v);
        }

        let mut variantes: Vec<String> = conjunto_extra.into_iter().collect();
        variantes.sort_by(|a, b| b.len().cmp(&a.len()).then_with(|| a.cmp(b)));
        redator.variantes = variantes;

        redator
    }

    /// Redige o texto mascarando variantes completas e fragmentos parciais encontrados.
    /// Retorna o texto resultante e o número total de substituições realizadas.
    pub fn redigir(&self, texto: &str) -> (String, usize) {
        if texto.is_empty() {
            return (String::new(), 0);
        }

        let (texto_cheio, contagem_cheia) = redigir_texto(texto, &self.variantes, &self.mascara);
        let (texto_parcial, contagem_parcial) =
            redigir_parciais(&texto_cheio, &self.janelas, &self.mascara);

        (texto_parcial, contagem_cheia + contagem_parcial)
    }
}

impl fmt::Debug for Redator {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Redator")
            .field("mascara", &self.mascara)
            .field("variantes_count", &self.variantes.len())
            .field("fontes_parciais_count", &self.fontes_parciais.len())
            .finish()
    }
}

/// Gera todas as variantes de codificação conhecidas para uma credencial.
pub fn codificacoes_de(valor: &str) -> Vec<String> {
    let b64 = BASE64_STANDARD.encode(valor.as_bytes());
    let sem_padding = b64.trim_end_matches('=').to_string();
    let b64_url = b64
        .replace('+', "-")
        .replace('/', "_")
        .trim_end_matches('=')
        .to_string();

    let uri = codificar_uri_component(valor);
    let uri_lower = percent_para_minusculo(&uri);
    let form = uri.replace("%20", "+");
    let form_lower = percent_para_minusculo(&form);

    let all_percent = percent_encode_todos_bytes(valor);
    let all_percent_lower = all_percent.to_lowercase();

    let hex_lower = hex::encode(valor.as_bytes());
    let hex_upper = hex_lower.to_uppercase();

    let json_escaped = serde_json::to_string(valor).unwrap_or_default();
    let json_slice = if json_escaped.len() >= 2 {
        json_escaped[1..json_escaped.len() - 1].to_string()
    } else {
        valor.to_string()
    };

    vec![
        valor.to_string(),
        b64,
        sem_padding,
        b64_url,
        uri,
        uri_lower,
        form,
        form_lower,
        all_percent,
        all_percent_lower,
        hex_lower,
        hex_upper,
        json_slice,
    ]
}

/// Codifica bytes no padrão URI component (A-Za-z0-9 -_.!~*'() não codificados, resto %XX).
fn codificar_uri_component(texto: &str) -> String {
    use std::fmt::Write;
    let mut out = String::with_capacity(texto.len() * 3);
    for b in texto.as_bytes() {
        match *b {
            b'A'..=b'Z'
            | b'a'..=b'z'
            | b'0'..=b'9'
            | b'-'
            | b'_'
            | b'.'
            | b'!'
            | b'~'
            | b'*'
            | b'\''
            | b'('
            | b')' => {
                out.push(*b as char);
            }
            byte => {
                let _ = write!(out, "%{:02X}", byte);
            }
        }
    }
    out
}

fn percent_para_minusculo(texto: &str) -> String {
    let mut out = String::with_capacity(texto.len());
    let mut chars = texto.chars().peekable();
    while let Some(ch) = chars.next() {
        if ch == '%' {
            let c1 = chars.next();
            let c2 = chars.next();
            if let (Some(h1), Some(h2)) = (c1, c2) {
                if h1.is_ascii_hexdigit() && h2.is_ascii_hexdigit() {
                    out.push('%');
                    out.push(h1.to_ascii_lowercase());
                    out.push(h2.to_ascii_lowercase());
                    continue;
                } else {
                    out.push('%');
                    out.push(h1);
                    out.push(h2);
                    continue;
                }
            } else {
                out.push('%');
                if let Some(c) = c1 {
                    out.push(c);
                }
                break;
            }
        }
        out.push(ch);
    }
    out
}

fn percent_encode_todos_bytes(texto: &str) -> String {
    use std::fmt::Write;
    let mut out = String::with_capacity(texto.len() * 3);
    for b in texto.as_bytes() {
        let _ = write!(out, "%{:02X}", b);
    }
    out
}

fn redigir_texto(texto: &str, variantes: &[String], mascara: &str) -> (String, usize) {
    let mut contagem = 0;
    let mut out = texto.to_string();
    for v in variantes {
        if !out.contains(v.as_str()) {
            continue;
        }
        let partes: Vec<&str> = out.split(v.as_str()).collect();
        contagem += partes.len() - 1;
        out = partes.join(mascara);
    }
    (out, contagem)
}

fn hash_janela(chars: &[char], inicio: usize, tamanho: usize) -> u64 {
    let mut h: u64 = 0;
    for i in 0..tamanho {
        h = (h * BASE + (chars[inicio + i] as u64)) % MOD;
    }
    h
}

/// Indexa pelo hash todas as janelas de `k` caracteres das fontes parciais.
fn indexar_janelas(fontes: &[String], k: usize) -> HashMap<u64, Vec<String>> {
    let mut janelas: HashMap<u64, Vec<String>> = HashMap::new();
    for src in fontes {
        let src_chars: Vec<char> = src.chars().collect();
        if src_chars.len() < k {
            continue;
        }
        for i in 0..=(src_chars.len() - k) {
            let w: String = src_chars[i..i + k].iter().collect();
            let h = hash_janela(&src_chars, i, k);
            let bucket = janelas.entry(h).or_default();
            if !bucket.contains(&w) {
                bucket.push(w);
            }
        }
    }
    janelas
}

fn redigir_parciais(
    texto: &str,
    janelas: &HashMap<u64, Vec<String>>,
    mascara: &str,
) -> (String, usize) {
    let k = JANELA_PARCIAL;
    if janelas.is_empty() {
        return (texto.to_string(), 0);
    }
    let chars: Vec<char> = texto.chars().collect();
    if chars.len() < k {
        return (texto.to_string(), 0);
    }

    let mut high: u64 = 1;
    for _ in 0..(k - 1) {
        high = (high * BASE) % MOD;
    }

    let mut hits: Vec<(usize, usize)> = Vec::new();
    let mut h = hash_janela(&chars, 0, k);

    for i in 0..=(chars.len() - k) {
        if let Some(bucket) = janelas.get(&h) {
            let sub: String = chars[i..i + k].iter().collect();
            if bucket.contains(&sub) {
                if let Some(ultimo) = hits.last_mut() {
                    if i <= ultimo.1 {
                        ultimo.1 = i + k;
                    } else {
                        hits.push((i, i + k));
                    }
                } else {
                    hits.push((i, i + k));
                }
            }
        }

        if i + k >= chars.len() {
            break;
        }

        let ch_sai = chars[i] as u64;
        let ch_entra = chars[i + k] as u64;
        h = (h + MOD - ((ch_sai * high) % MOD)) % MOD;
        h = (h * BASE + ch_entra) % MOD;
    }

    if hits.is_empty() {
        return (texto.to_string(), 0);
    }

    let mut out = String::new();
    let mut last = 0;
    for (start, end) in &hits {
        for ch in &chars[last..*start] {
            out.push(*ch);
        }
        out.push_str(mascara);
        last = *end;
    }
    for ch in &chars[last..] {
        out.push(*ch);
    }

    let contagem = hits.len();
    (out, contagem)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::modelo::{Aprovacao, TipoSegredo, TipoValor, ValorSecreto};

    fn segredo_teste(nome: &str, usuario: Option<&str>, valor: &str) -> Segredo {
        Segredo {
            id: "s1".to_string(),
            nome: nome.to_string(),
            tipo: if usuario.is_some() {
                TipoSegredo::Basic
            } else {
                TipoSegredo::Token
            },
            usuario: usuario.map(ValorSecreto::novo),
            valor: ValorSecreto::novo(valor),
            descricao: String::new(),
            hosts_permitidos: vec![],
            qualquer_host: false,
            acesso_total: false,
            http_localhost: false,
            posicao_url: true,
            posicao_corpo: true,
            aprovacao: Aprovacao::Never,
            criado_em: "2026-01-01T00:00:00Z".to_string(),
            atualizado_em: "2026-01-01T00:00:00Z".to_string(),
            usado_em: None,
        }
    }

    fn valor_teste(nome: &str, valor: &str) -> Valor {
        Valor {
            id: "v1".to_string(),
            nome: nome.to_string(),
            tipo: TipoValor::Texto,
            valor: ValorSecreto::novo(valor),
            descricao: String::new(),
            hosts_permitidos: vec![],
            criado_por: None,
            criado_em: "2026-01-01T00:00:00Z".to_string(),
            atualizado_em: "2026-01-01T00:00:00Z".to_string(),
            usado_em: None,
        }
    }

    #[test]
    fn bdd_redigir_formas_e_parciais() {
        let s = segredo_teste("SEC", Some("admin"), "tok/en+value=1 with space");
        let red = Redator::de_cofre(&[s], &[], MASCARA_PADRAO);

        // BDD 6: base64, hex, percent de cada byte
        let b64 = BASE64_STANDARD.encode(b"tok/en+value=1 with space");
        let hex = hex::encode(b"tok/en+value=1 with space");
        let pct = percent_encode_todos_bytes("tok/en+value=1 with space");

        let (out_b64, c1) = red.redigir(&format!("inicio {} fim", b64));
        assert_eq!(out_b64, "inicio *** fim");
        assert!(c1 > 0);

        let (out_hex, c2) = red.redigir(&format!("inicio {} fim", hex));
        assert_eq!(out_hex, "inicio *** fim");
        assert!(c2 > 0);

        let (out_pct, c3) = red.redigir(&format!("inicio {} fim", pct));
        assert_eq!(out_pct, "inicio *** fim");
        assert!(c3 > 0);
    }

    #[test]
    fn bdd_redigir_parcial_12_chars() {
        let s = segredo_teste(
            "LONG",
            None,
            "ATATT3xFfGF0abcdefghijklmnopqrstuvwxyz0123456789",
        );
        let red = Redator::de_cofre(&[s], &[], MASCARA_PADRAO);

        let trecho_12 = "abcdefghijkl";
        let (out, count) = red.redigir(&format!("error in token {} details", trecho_12));
        assert_eq!(out, "error in token *** details");
        assert_eq!(count, 1);
    }

    #[test]
    fn redator_ignora_segredos_curtos_no_parcial() {
        let s = segredo_teste("SHORT", None, "abc123def");
        let red = Redator::de_cofre(&[s], &[], MASCARA_PADRAO);
        let (out, count) = red.redigir("abc123 is a common prefix");
        assert_eq!(out, "abc123 is a common prefix");
        assert_eq!(count, 0);
    }

    #[test]
    fn redator_values_tamanho_minimo() {
        let v_longo = valor_teste("SIX", "abcdef");
        let v_curto = valor_teste("FIVE", "vwxyz");
        let red = Redator::de_cofre(&[], &[v_longo, v_curto], MASCARA_INSPECTOR);

        let (out1, c1) = red.redigir("a abcdef b");
        assert_eq!(out1, "a [REDACTED] b");
        assert_eq!(c1, 1);

        let (out2, c2) = red.redigir("a vwxyz b");
        assert_eq!(out2, "a vwxyz b");
        assert_eq!(c2, 0);
    }
}
