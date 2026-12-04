//! Funções puras de texto: normalização, tokenização, similaridade e utilidades de formato.
//! Portadas de text-search.ts, indice-bm25.ts, similaridade.ts e do topo de search-engine.ts.

use std::cmp::Ordering;
use std::sync::OnceLock;

use regex::Regex;
use serde_json::Value;
use unicode_normalization::UnicodeNormalization;

/// Quantidade padrão de sugestões devolvidas por `mais_parecidos` (valor padrão de `max` no plugin).
pub const MAX_PARECIDOS_PADRAO: usize = 5;

/// Corta espaços das pontas como o `trim` do JavaScript (inclui o BOM U+FEFF).
pub fn aparar_js(texto: &str) -> &str {
    texto.trim_matches(|c: char| c.is_whitespace() || c == '\u{feff}')
}

/// Minúsculas, sem acentos (U+0300 a U+036F após NFD) e sem espaços nas pontas.
pub fn normalizar(texto: &str) -> String {
    let sem_acentos: String = texto
        .nfd()
        .filter(|c| !('\u{0300}'..='\u{036f}').contains(c))
        .collect();
    aparar_js(&sem_acentos.to_lowercase()).to_string()
}

fn regex_tokens() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    RE.get_or_init(|| Regex::new(r"[a-z0-9]+").expect("regex de tokens"))
}

/// Palavras `[a-z0-9]+` do texto normalizado.
pub fn tokenizar(texto: &str) -> Vec<String> {
    let norm = normalizar(texto);
    regex_tokens()
        .find_iter(&norm)
        .map(|m| m.as_str().to_string())
        .collect()
}

/// Escapa os metacaracteres de regex do texto.
pub fn escapar_regex(texto: &str) -> String {
    regex::escape(texto)
}

/// Distância de Levenshtein entre os textos normalizados (por char).
pub fn distancia(a: &str, b: &str) -> usize {
    let s: Vec<char> = normalizar(a).chars().collect();
    let t: Vec<char> = normalizar(b).chars().collect();
    let mut anterior: Vec<usize> = (0..=t.len()).collect();
    for i in 1..=s.len() {
        let mut atual = vec![i];
        for j in 1..=t.len() {
            let custo = usize::from(s[i - 1] != t[j - 1]);
            let v = (anterior[j] + 1)
                .min(atual[j - 1] + 1)
                .min(anterior[j - 1] + custo);
            atual.push(v);
        }
        anterior = atual;
    }
    anterior[t.len()]
}

/// Texto normalizado sem barras no início e no fim.
fn aparar(texto: &str) -> String {
    normalizar(texto).trim_matches('/').to_string()
}

/// Pontuação e símbolos na ordem da colação ICU/CLDR raiz (a mesma do `localeCompare` do
/// Chromium com o locale padrão), do menor para o maior peso primário. Vêm todos antes
/// dos dígitos, que vêm antes das letras. Ordem conferida com `localeCompare` do Node
/// (mesmo ICU do Electron) sobre todos os caracteres ASCII e Latin-1 de uso comum.
const SIMBOLOS_ICU: &str = "_-,;:!¡?¿.·'\"«»()[]{}§¶@*/\\&#%`´^¯¨¸°©®+±÷×<=>¬|¦~¤¢$£¥";

/// Espaços em branco na ordem do ICU (todos antes da pontuação).
const BRANCOS_ICU: &str = "\t\n\u{b}\u{c}\r ";

/// Peso secundário (acento) de uma marca combinante, na ordem do ICU:
/// agudo, grave, breve, circunflexo, caron, anel, trema, acento duplo, til, ponto,
/// cedilha, ogonek e mácron. Marcas desconhecidas vêm depois, por code point.
fn peso_acento(marca: char) -> u32 {
    match marca {
        '\u{301}' => 1,
        '\u{300}' => 2,
        '\u{306}' => 3,
        '\u{302}' => 4,
        '\u{30c}' => 5,
        '\u{30a}' => 6,
        '\u{308}' => 7,
        '\u{30b}' => 8,
        '\u{303}' => 9,
        '\u{307}' => 10,
        '\u{327}' => 11,
        '\u{328}' => 12,
        '\u{304}' => 13,
        outra => 100 + outra as u32,
    }
}

/// Peso primário de um caractere base; `None` quando é ignorável (controles, invisíveis).
fn peso_primario(c: char) -> Option<u32> {
    if let Some(i) = BRANCOS_ICU.chars().position(|x| x == c) {
        return Some(1 + i as u32);
    }
    if c.is_control() || c == '\u{ad}' || c == '\u{200b}' || c == '\u{feff}' {
        return None;
    }
    if c.is_whitespace() {
        return Some(1 + BRANCOS_ICU.chars().count() as u32 - 1);
    }
    if let Some(i) = SIMBOLOS_ICU.chars().position(|x| x == c) {
        return Some(100 + i as u32);
    }
    match c {
        '0'..='9' => Some(300 + (c as u32 - '0' as u32)),
        'a'..='z' => Some(400 + (c as u32 - 'a' as u32)),
        // Fora da tabela: depois das letras latinas, por code point.
        _ => Some(1000 + c as u32),
    }
}

/// Chaves de colação em três níveis: primário (caractere base), secundário (acento)
/// e terciário (caixa, minúscula antes de maiúscula).
fn chaves_locale(texto: &str) -> (Vec<u32>, Vec<u32>, Vec<u32>) {
    let mut expandido = String::with_capacity(texto.len());
    for c in texto.chars() {
        match c {
            'ß' => expandido.push_str("ss"),
            'æ' => expandido.push_str("ae"),
            'Æ' => expandido.push_str("AE"),
            'œ' => expandido.push_str("oe"),
            'Œ' => expandido.push_str("OE"),
            'ø' => expandido.push_str("o\u{338}"),
            'Ø' => expandido.push_str("O\u{338}"),
            'ł' => expandido.push_str("l\u{338}"),
            'Ł' => expandido.push_str("L\u{338}"),
            'đ' => expandido.push_str("d\u{338}"),
            'Đ' => expandido.push_str("D\u{338}"),
            outro => expandido.push(outro),
        }
    }
    let (mut primarias, mut secundarias, mut terciarias) = (Vec::new(), Vec::new(), Vec::new());
    for c in expandido.nfd() {
        if ('\u{0300}'..='\u{036f}').contains(&c) {
            // Marca combinante: só pesa no segundo nível.
            secundarias.push(peso_acento(c));
            continue;
        }
        let minuscula = c.to_lowercase().next().unwrap_or(c);
        if let Some(p) = peso_primario(minuscula) {
            primarias.push(p);
            secundarias.push(0);
            terciarias.push(u32::from(c != minuscula));
        }
    }
    (primarias, secundarias, terciarias)
}

/// Imita o `localeCompare` do JavaScript no Electron/Chromium (colação ICU, locale padrão):
/// espaços e pontuação vêm antes dos dígitos, e estes antes das letras; letras acentuadas
/// empatam com a base no primeiro nível e desempatam pelo acento e depois pela caixa
/// (minúscula antes de maiúscula).
pub fn comparar_locale(a: &str, b: &str) -> Ordering {
    let (pa, sa, ta) = chaves_locale(a);
    let (pb, sb, tb) = chaves_locale(b);
    pa.cmp(&pb)
        .then_with(|| sa.cmp(&sb))
        .then_with(|| ta.cmp(&tb))
}

/// Candidatos que contêm o alvo (ou são contidos por ele) vêm primeiro, depois por distância de edição.
pub fn mais_parecidos(alvo: &str, candidatos: &[String], max: usize) -> Vec<String> {
    let a = aparar(alvo);
    if a.is_empty() {
        return Vec::new();
    }
    let a_len = a.chars().count();

    let mut vistos: std::collections::HashSet<&str> = std::collections::HashSet::new();
    let mut pontuados: Vec<(String, f64)> = Vec::new();
    for original in candidatos {
        if !vistos.insert(original.as_str()) {
            continue;
        }
        let n = aparar(original);
        // Um nome vazio nunca é uma sugestão útil.
        if n.is_empty() {
            continue;
        }
        let n_len = n.chars().count();
        if n.contains(&a) || a.contains(&n) {
            let dif = a_len.abs_diff(n_len);
            pontuados.push((original.clone(), dif as f64 / 100.0));
            continue;
        }
        let d = distancia(&a, &n);
        if d <= 2usize.max(a_len / 3) {
            pontuados.push((original.clone(), d as f64));
        }
    }

    pontuados.sort_by(|x, y| {
        x.1.partial_cmp(&y.1)
            .unwrap_or(Ordering::Equal)
            .then_with(|| comparar_locale(&x.0, &y.0))
    });
    pontuados.into_iter().take(max).map(|p| p.0).collect()
}

/// Normaliza o parâmetro `limite` para um inteiro em `1..=max` (ou `padrao`).
pub fn normalizar_limite(valor: Option<&Value>, padrao: usize, max: usize) -> usize {
    let n = match valor {
        Some(Value::Number(n)) => n.as_f64().map(f64::floor),
        _ => None,
    };
    match n {
        Some(n) if n.is_finite() && n != 0.0 => {
            if n < 0.0 {
                1
            } else if n >= max as f64 {
                max
            } else {
                n as usize
            }
        }
        _ => padrao,
    }
}

/// Texto de um valor como o `String()` do JavaScript para texto, número e booleano; o resto vira "".
pub fn texto_seguro(v: &Value) -> String {
    match v {
        Value::String(s) => s.clone(),
        Value::Bool(b) => b.to_string(),
        Value::Number(n) => {
            if let Some(i) = n.as_i64() {
                i.to_string()
            } else if let Some(u) = n.as_u64() {
                u.to_string()
            } else {
                let f = n.as_f64().unwrap_or(0.0);
                if f.fract() == 0.0 && f.abs() < 1e21 {
                    format!("{f:.0}")
                } else {
                    f.to_string()
                }
            }
        }
        _ => String::new(),
    }
}

/// Data e hora locais no formato do `toLocaleString("pt-BR")`: "dd/mm/aaaa, hh:mm:ss".
pub fn data_local(mtime_ms: i64) -> String {
    match chrono::DateTime::from_timestamp_millis(mtime_ms) {
        Some(utc) => utc
            .with_timezone(&chrono::Local)
            .format("%d/%m/%Y, %H:%M:%S")
            .to_string(),
        None => String::new(),
    }
}

#[cfg(test)]
mod testes {
    use super::*;
    use serde_json::json;

    fn v(itens: &[&str]) -> Vec<String> {
        itens.iter().map(|s| s.to_string()).collect()
    }

    #[test]
    fn distancia_entre_textos_normalizados() {
        assert_eq!(distancia("gato", "gata"), 1);
        assert_eq!(distancia("Ação", "acao"), 0);
    }

    #[test]
    fn ignora_barras_no_alvo_e_acha_a_pasta_exata() {
        assert_eq!(
            mais_parecidos("mcp/", &v(&["MCP", "Projetos", "Arquivo"]), 5),
            v(&["MCP"])
        );
    }

    #[test]
    fn acha_o_nome_que_contem_o_alvo() {
        let r = mais_parecidos(
            "notificacoes",
            &v(&["Referência - Notificações no Telegram", "Outra"]),
            MAX_PARECIDOS_PADRAO,
        );
        assert_eq!(r[0], "Referência - Notificações no Telegram");
    }

    #[test]
    fn acha_o_nome_com_erro_de_digitacao() {
        assert_eq!(
            mais_parecidos("autmacao", &v(&["automacao", "projeto"]), 5),
            v(&["automacao"])
        );
    }

    #[test]
    fn sem_parecidos_devolve_lista_vazia() {
        assert!(mais_parecidos("xyz", &v(&["abcdef"]), 5).is_empty());
    }

    #[test]
    fn respeita_o_limite_max() {
        assert_eq!(
            mais_parecidos("nota", &v(&["nota1", "nota2", "nota3"]), 2).len(),
            2
        );
    }

    #[test]
    fn alvo_vazio_devolve_lista_vazia() {
        assert!(mais_parecidos("", &v(&["nota"]), 5).is_empty());
        assert!(mais_parecidos("/", &v(&["nota"]), 5).is_empty());
    }

    #[test]
    fn normaliza_e_tokeniza() {
        assert_eq!(normalizar("Ação Ótima"), "acao otima");
        assert_eq!(tokenizar("Olá, mundo-2!"), v(&["ola", "mundo", "2"]));
        assert_eq!(escapar_regex("a.b"), "a\\.b");
    }

    #[test]
    fn limite_normalizado() {
        assert_eq!(normalizar_limite(None, 10, 200), 10);
        assert_eq!(normalizar_limite(Some(&json!(-3)), 10, 200), 1);
        assert_eq!(normalizar_limite(Some(&json!(999)), 10, 200), 200);
        assert_eq!(normalizar_limite(Some(&json!(0)), 10, 200), 10);
        assert_eq!(normalizar_limite(Some(&json!("7")), 10, 200), 10);
        assert_eq!(normalizar_limite(Some(&json!(7.9)), 10, 200), 7);
    }

    #[test]
    fn texto_seguro_como_o_string_do_js() {
        assert_eq!(texto_seguro(&json!("a")), "a");
        assert_eq!(texto_seguro(&json!(3)), "3");
        assert_eq!(texto_seguro(&json!(3.0)), "3");
        assert_eq!(texto_seguro(&json!(true)), "true");
        assert_eq!(texto_seguro(&json!(null)), "");
        assert_eq!(texto_seguro(&json!([1])), "");
    }

    #[test]
    fn comparar_locale_pares_do_revisor() {
        use Ordering::Less;
        assert_eq!(
            comparar_locale(
                "_teste_log_conversa_2",
                "01-10-2026 - 09h04 - CLAUDE.md do Cofre"
            ),
            Less
        );
        assert_eq!(
            comparar_locale("claude_md_projeto", "Claude.md vault config"),
            Less
        );
        assert_eq!(
            comparar_locale(
                "Claude exibir nome da tool - 2",
                "Claude exibir nome da tool (formato)"
            ),
            Less
        );
    }

    #[test]
    fn comparar_locale_acento_e_caixa() {
        use Ordering::{Equal, Greater, Less};
        assert_eq!(comparar_locale("a", "A"), Less);
        assert_eq!(comparar_locale("a", "á"), Less);
        assert_eq!(comparar_locale("Á", "b"), Less);
        assert_eq!(comparar_locale("ola", "Olá"), Less);
        assert_eq!(comparar_locale("Ação", "acao"), Greater);
        assert_eq!(comparar_locale("x", "x"), Equal);
        assert_eq!(comparar_locale("9", "a"), Less);
    }

    /// Ordem gerada com `localeCompare` do Node (mesmo ICU do Electron) sobre estes nomes.
    #[test]
    fn comparar_locale_igual_ao_node() {
        let esperado = [
            "  espaço",
            "_teste_log_conversa",
            "_teste_log_conversa 1",
            "_teste_log_conversa_2",
            "(rascunho)",
            "[nota]",
            "@mencao",
            "&e",
            "#tag",
            "~tmp",
            "$valor",
            "01-10-2026 - 09h04 - CLAUDE.md do Cofre",
            "1",
            "10",
            "1a",
            "2",
            "a",
            "A",
            "á",
            "a 1",
            "a b",
            "a b c",
            "a_1",
            "a_b",
            "a-1",
            "a-b",
            "a,b",
            "a.b",
            "a(b)",
            "a1",
            "A1",
            "abaco",
            "ábaco",
            "Ábaco",
            "acao",
            "Acao",
            "Ação",
            "Acucar",
            "açúcar",
            "ae",
            "b",
            "B",
            "ca",
            "ça",
            "cafe",
            "Cafe",
            "café",
            "Café",
            "cb",
            "Claude exibir nome da tool - 2",
            "Claude exibir nome da tool (formato)",
            "claude_md_projeto",
            "Claude.md vault config",
            "d",
            "eden",
            "éden",
            "Éden",
            "espaço",
            "nandu",
            "ñandu",
            "Ñandu",
            "nota",
            "Nota",
            "nota - 1",
            "nota (1)",
            "Nota 2",
            "nota_1",
            "nota.md",
            "o",
            "ó",
            "ô",
            "ö",
            "õ",
            "Ø",
            "ola",
            "Ola",
            "olá",
            "Olá",
            "OLÁ",
            "sao paulo",
            "Sao Paulo",
            "São Paulo",
            "ss",
            "strasse",
            "x y",
            "x_y",
            "x-y",
            "x.y",
            "xy",
            "zebra",
            "Zebra",
        ];
        let mut embaralhado: Vec<&str> = esperado.iter().rev().copied().collect();
        embaralhado.rotate_left(17);
        embaralhado.sort_by(|a, b| comparar_locale(a, b));
        assert_eq!(embaralhado, esperado);
    }

    #[test]
    fn data_local_tem_o_formato_pt_br() {
        let d = data_local(1_700_000_000_000);
        assert_eq!(d.len(), 20, "{d}");
        assert_eq!(&d[2..3], "/");
        assert_eq!(&d[5..6], "/");
        assert_eq!(&d[10..12], ", ");
    }
}
