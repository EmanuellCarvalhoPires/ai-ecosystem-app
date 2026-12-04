//! Símbolos de código (porte de symbols.ts): funções, classes, interfaces, tipos e métodos.
//! Só funções puras: trabalham com texto e nunca tocam o sistema de arquivos.
//!
//! Nas expressões regulares, `\w` do JavaScript é ASCII; aqui vira `[A-Za-z0-9_]`.

use std::sync::OnceLock;

use regex::Regex;
use serde::{Deserialize, Serialize};

use crate::conteudo::dividir_linhas;

/// Tipo de um símbolo declarado.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum TipoSimbolo {
    Funcao,
    Classe,
    Interface,
    Tipo,
    Metodo,
}

impl TipoSimbolo {
    /// Nome do tipo como o plugin devolve nas respostas.
    pub fn como_texto(&self) -> &'static str {
        match self {
            TipoSimbolo::Funcao => "funcao",
            TipoSimbolo::Classe => "classe",
            TipoSimbolo::Interface => "interface",
            TipoSimbolo::Tipo => "tipo",
            TipoSimbolo::Metodo => "metodo",
        }
    }
}

/// Um símbolo declarado, com a linha (base 1) da declaração.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Simbolo {
    pub nome: String,
    pub tipo: TipoSimbolo,
    pub linha: usize,
}

/// Bloco completo de um símbolo; `linha_inicio` e `linha_fim` são de base 1 e inclusivas.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct BlocoSimbolo {
    pub nome: String,
    pub linha_inicio: usize,
    pub linha_fim: usize,
    pub conteudo: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Familia {
    Chaves,
    Indentacao,
}

const CHAVES: [&str; 17] = [
    "ts", "tsx", "js", "jsx", "mjs", "cjs", "go", "rs", "java", "cs", "c", "cpp", "h", "php", "kt",
    "swift", "css",
];

fn eh_chaves(ext: &str) -> bool {
    CHAVES.contains(&ext)
}

fn eh_indentacao(ext: &str) -> bool {
    ext == "py"
}

/// Declarações de linguagens com chaves, testadas linha a linha, na ordem do plugin.
fn declaracoes_chaves() -> &'static [(Regex, TipoSimbolo)] {
    static REGRAS: OnceLock<Vec<(Regex, TipoSimbolo)>> = OnceLock::new();
    REGRAS.get_or_init(|| {
        let defs: [(&str, TipoSimbolo); 7] = [
            (
                r"^\s*(?:export\s+)?(?:default\s+)?(?:declare\s+)?(?:abstract\s+)?(?:async\s+)?function\*?\s+([A-Za-z_$][A-Za-z0-9_$]*)",
                TipoSimbolo::Funcao,
            ),
            (
                r"^\s*(?:export\s+)?(?:default\s+)?(?:abstract\s+)?class\s+([A-Za-z_$][A-Za-z0-9_$]*)",
                TipoSimbolo::Classe,
            ),
            (
                r"^\s*(?:export\s+)?interface\s+([A-Za-z_$][A-Za-z0-9_$]*)",
                TipoSimbolo::Interface,
            ),
            (
                r"^\s*(?:export\s+)?type\s+([A-Za-z_$][A-Za-z0-9_$]*)\s*(?:<[^=]*>)?\s*=",
                TipoSimbolo::Tipo,
            ),
            (
                r"^\s*(?:export\s+)?(?:const|let|var)\s+([A-Za-z_$][A-Za-z0-9_$]*)\s*(?::[^=]+)?=\s*(?:async\s*)?(?:\([^)]*\)|[A-Za-z_$][A-Za-z0-9_$]*)\s*(?::[^=]+)?=>",
                TipoSimbolo::Funcao,
            ),
            (
                r"^\s*func\s+(?:\([^)]*\)\s*)?([A-Za-z_][A-Za-z0-9_]*)",
                TipoSimbolo::Funcao,
            ),
            (
                r"^\s*(?:pub\s+)?fn\s+([A-Za-z_][A-Za-z0-9_]*)",
                TipoSimbolo::Funcao,
            ),
        ];
        defs.iter()
            .map(|(padrao, tipo)| (Regex::new(padrao).expect("regex de declaracao"), *tipo))
            .collect()
    })
}

/// Método declarado com indentação, por exemplo "  dobro(x: number) {".
fn regex_metodo_chaves() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    RE.get_or_init(|| {
        Regex::new(
            r"^\s+(?:public\s+|private\s+|protected\s+|static\s+|async\s+|readonly\s+|override\s+)*([A-Za-z_$][A-Za-z0-9_$]*)\s*\([^)]*\)\s*(?::\s*[^{=]+)?\{\s*$",
        )
        .expect("regex de metodo")
    })
}

const PALAVRAS_NAO_METODO: [&str; 7] = [
    "if", "for", "while", "switch", "catch", "return", "function",
];

fn regex_def_py() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    RE.get_or_init(|| Regex::new(r"^\s*(?:async\s+)?def\s+([A-Za-z0-9_]+)").expect("regex de def"))
}

fn regex_class_py() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    RE.get_or_init(|| Regex::new(r"^\s*class\s+([A-Za-z0-9_]+)").expect("regex de class"))
}

/// Espaço em branco como o `trim` do JavaScript (inclui o BOM U+FEFF).
fn eh_espaco_js(c: char) -> bool {
    matches!(
        c,
        '\t' | '\n' | '\u{b}' | '\u{c}' | '\r' | ' ' | '\u{a0}' | '\u{1680}' | '\u{2000}'
            ..='\u{200a}'
                | '\u{2028}'
                | '\u{2029}'
                | '\u{202f}'
                | '\u{205f}'
                | '\u{3000}'
                | '\u{feff}'
    )
}

/// Extensão em minúsculas, sem espaços nas pontas e sem pontos no início.
fn normalizar_ext(ext: &str) -> String {
    ext.trim_matches(eh_espaco_js)
        .to_lowercase()
        .trim_start_matches('.')
        .to_string()
}

fn familia(ext: &str) -> Option<Familia> {
    let e = normalizar_ext(ext);
    if eh_chaves(&e) {
        Some(Familia::Chaves)
    } else if eh_indentacao(&e) {
        Some(Familia::Indentacao)
    } else {
        None
    }
}

/// Largura da indentação em caracteres (como `length - trimStart().length` do plugin).
fn largura_indentacao(linha: &str) -> usize {
    linha.chars().take_while(|&c| eh_espaco_js(c)).count()
}

/// Detecta o símbolo declarado numa linha; `None` quando a linha não declara nada.
fn detectar(linha: &str, ext: &str) -> Option<(String, TipoSimbolo)> {
    let e = normalizar_ext(ext);
    let indentada = largura_indentacao(linha) > 0;

    if eh_chaves(&e) {
        for (re, tipo) in declaracoes_chaves() {
            if let Some(m) = re.captures(linha) {
                return Some((m[1].to_string(), *tipo));
            }
        }
        if indentada {
            if let Some(m) = regex_metodo_chaves().captures(linha) {
                if !PALAVRAS_NAO_METODO.contains(&&m[1]) {
                    return Some((m[1].to_string(), TipoSimbolo::Metodo));
                }
            }
        }
        return None;
    }

    if eh_indentacao(&e) {
        if let Some(def) = regex_def_py().captures(linha) {
            let tipo = if indentada {
                TipoSimbolo::Metodo
            } else {
                TipoSimbolo::Funcao
            };
            return Some((def[1].to_string(), tipo));
        }
        if let Some(cls) = regex_class_py().captures(linha) {
            return Some((cls[1].to_string(), TipoSimbolo::Classe));
        }
    }
    None
}

/// Lista os símbolos declarados no conteúdo. Extensão sem suporte devolve lista vazia.
pub fn listar_simbolos(conteudo: &str, ext: &str) -> Vec<Simbolo> {
    if familia(ext).is_none() {
        return Vec::new();
    }
    let mut simbolos = Vec::new();
    for (i, linha) in dividir_linhas(conteudo).iter().enumerate() {
        if let Some((nome, tipo)) = detectar(linha, ext) {
            simbolos.push(Simbolo {
                nome,
                tipo,
                linha: i + 1,
            });
        }
    }
    simbolos
}

/// Nome do símbolo mais próximo declarado na linha `indice_linha` (base 0) ou acima dela.
pub fn simbolo_envolvente(
    linhas: &[String],
    indice_linha: usize,
    extensao: &str,
) -> Option<String> {
    if familia(extensao).is_none() || linhas.is_empty() {
        return None;
    }
    let mut i = indice_linha.min(linhas.len() - 1) as isize;
    while i >= 0 {
        if let Some((nome, _)) = detectar(&linhas[i as usize], extensao) {
            return Some(nome);
        }
        i -= 1;
    }
    None
}

/// Última linha (base 0) de um bloco de chaves que começa em `inicio`.
/// A assinatura é lida primeiro: chaves dentro dos parênteses (por exemplo, um tipo de objeto
/// inline num parâmetro) são ignoradas, e a contagem começa na primeira "{" fora deles.
/// Strings ("...", '...', `...` com escape "\"), comentários de linha (//) e de bloco
/// (/* ... */, inclusive de várias linhas) são pulados. Em Rust ("rs") o apóstrofo marca
/// lifetime ou char, então nunca abre string.
/// Limitações conhecidas (as mesmas do plugin): literais de regex (por exemplo /}/) e
/// template literals com `${ ... }` aninhado contendo crases ou chaves não são entendidos;
/// strings com aspas duplas são supostas terminar na mesma linha.
fn fim_bloco_chaves(linhas: &[String], inicio: usize, ext: &str) -> usize {
    let apostrofo_eh_string = normalizar_ext(ext) != "rs";
    let mut profundidade: i64 = 0;
    let mut parenteses: i64 = 0;
    let mut abriu = false;
    let mut em_bloco = false; // dentro de /* ... */
    let mut em_template = false; // dentro de `...` (pode atravessar linhas)
    for (j, linha) in linhas.iter().enumerate().skip(inicio) {
        let cs: Vec<char> = linha.chars().collect();
        let mut codigo = String::new(); // a linha sem strings nem comentários
        let mut aspas: Option<char> = if em_template { Some('`') } else { None };
        let mut k = 0;
        while k < cs.len() {
            let c = cs[k];
            let prox = cs.get(k + 1).copied();
            if em_bloco {
                if c == '*' && prox == Some('/') {
                    em_bloco = false;
                    k += 1;
                }
                k += 1;
                continue;
            }
            if let Some(a) = aspas {
                if c == '\\' {
                    k += 1;
                } else if c == a {
                    aspas = None;
                }
                k += 1;
                continue;
            }
            if c == '/' && prox == Some('/') {
                break;
            }
            if c == '/' && prox == Some('*') {
                em_bloco = true;
                k += 2;
                continue;
            }
            if c == '"' || c == '`' || (c == '\'' && apostrofo_eh_string) {
                aspas = Some(c);
                k += 1;
                continue;
            }
            codigo.push(c);
            k += 1;
        }
        em_template = aspas == Some('`');
        for c in codigo.chars() {
            if !abriu {
                // Ainda na assinatura: só conta parênteses e a primeira "{" fora deles.
                if c == '(' {
                    parenteses += 1;
                } else if c == ')' {
                    parenteses -= 1;
                } else if c == '{' && parenteses == 0 {
                    abriu = true;
                    profundidade += 1;
                }
            } else if c == '{' {
                profundidade += 1;
            } else if c == '}' {
                profundidade -= 1;
            }
        }
        if abriu && profundidade == 0 {
            return j;
        }
        // Declaração terminada em ";" antes de qualquer "{" (type alias, interface de uma linha,
        // arrow sem chaves). Um ";" dentro dos parênteses de assinatura multilinha não encerra.
        if !abriu && parenteses == 0 && codigo.contains(';') {
            return j;
        }
    }
    linhas.len() - 1
}

/// Última linha (base 0) de um bloco por indentação que começa em `inicio`.
fn fim_bloco_indentacao(linhas: &[String], inicio: usize) -> usize {
    let indent_declaracao = largura_indentacao(&linhas[inicio]);
    let mut ultimo = inicio;
    for (j, linha) in linhas.iter().enumerate().skip(inicio + 1) {
        if linha.trim_matches(eh_espaco_js).is_empty() {
            continue;
        }
        if largura_indentacao(linha) <= indent_declaracao {
            break;
        }
        ultimo = j;
    }
    ultimo
}

/// Extrai o bloco completo de um símbolo. Procura o nome exato primeiro e depois sem diferenciar maiúsculas.
pub fn extrair_bloco_simbolo(conteudo: &str, ext: &str, nome: &str) -> Option<BlocoSimbolo> {
    let fam = familia(ext)?;

    let simbolos = listar_simbolos(conteudo, ext);
    let alvo = simbolos.iter().find(|s| s.nome == nome).or_else(|| {
        let minusculo = nome.to_lowercase();
        simbolos.iter().find(|s| s.nome.to_lowercase() == minusculo)
    })?;

    let linhas = dividir_linhas(conteudo);
    let inicio = alvo.linha - 1;
    let fim = match fam {
        Familia::Chaves => fim_bloco_chaves(&linhas, inicio, ext),
        Familia::Indentacao => fim_bloco_indentacao(&linhas, inicio),
    };

    Some(BlocoSimbolo {
        nome: alvo.nome.clone(),
        linha_inicio: alvo.linha,
        linha_fim: fim + 1,
        conteudo: linhas[inicio..=fim].join("\n"),
    })
}

#[cfg(test)]
mod testes {
    use super::*;

    const TS: &str = "export function soma(a: number, b: number) {\n  return a + b;\n}\nexport class Calc {\n  dobro(x: number) {\n    return x * 2;\n  }\n}\n";
    const PY: &str = "def a():\n    return 1\n\ndef b():\n    return 2\n";

    fn linhas(texto: &str) -> Vec<String> {
        texto.split('\n').map(|s| s.to_string()).collect()
    }

    fn simbolo(nome: &str, tipo: TipoSimbolo, linha: usize) -> Simbolo {
        Simbolo {
            nome: nome.to_string(),
            tipo,
            linha,
        }
    }

    #[test]
    fn lista_funcoes_classes_e_metodos_com_a_linha_de_cada_um() {
        assert_eq!(
            listar_simbolos(TS, "ts"),
            vec![
                simbolo("soma", TipoSimbolo::Funcao, 1),
                simbolo("Calc", TipoSimbolo::Classe, 4),
                simbolo("dobro", TipoSimbolo::Metodo, 5),
            ]
        );
    }

    #[test]
    fn extensao_sem_familia_devolve_lista_vazia() {
        assert_eq!(listar_simbolos(TS, "txt"), Vec::<Simbolo>::new());
    }

    #[test]
    fn acha_o_simbolo_que_envolve_a_linha_do_return_do_metodo() {
        assert_eq!(
            simbolo_envolvente(&linhas(TS), 5, "ts").as_deref(),
            Some("dobro")
        );
    }

    #[test]
    fn acha_a_funcao_de_topo_para_uma_linha_dentro_dela() {
        assert_eq!(
            simbolo_envolvente(&linhas(TS), 1, "ts").as_deref(),
            Some("soma")
        );
    }

    #[test]
    fn extrai_o_bloco_completo_de_uma_funcao_em_chaves() {
        assert_eq!(
            extrair_bloco_simbolo(TS, "ts", "soma"),
            Some(BlocoSimbolo {
                nome: "soma".to_string(),
                linha_inicio: 1,
                linha_fim: 3,
                conteudo: "export function soma(a: number, b: number) {\n  return a + b;\n}"
                    .to_string(),
            })
        );
    }

    #[test]
    fn extrai_o_bloco_de_um_metodo_pelo_nome() {
        assert_eq!(
            extrair_bloco_simbolo(TS, "ts", "dobro"),
            Some(BlocoSimbolo {
                nome: "dobro".to_string(),
                linha_inicio: 5,
                linha_fim: 7,
                conteudo: "  dobro(x: number) {\n    return x * 2;\n  }".to_string(),
            })
        );
    }

    #[test]
    fn procura_o_nome_ignorando_maiusculas_quando_nao_ha_correspondencia_exata() {
        let bloco = extrair_bloco_simbolo(TS, "ts", "CALC").unwrap();
        assert_eq!(bloco.nome, "Calc");
        assert_eq!(bloco.linha_inicio, 4);
        assert_eq!(bloco.linha_fim, 8);
    }

    #[test]
    fn extrai_o_bloco_de_uma_funcao_em_python_pela_indentacao() {
        let bloco = extrair_bloco_simbolo(PY, "py", "a").unwrap();
        assert_eq!(bloco.linha_inicio, 1);
        assert_eq!(bloco.linha_fim, 2);
        assert_eq!(bloco.conteudo, "def a():\n    return 1");
    }

    #[test]
    fn ignora_chaves_de_tipo_inline_dentro_da_assinatura_multilinha() {
        let src = "export function f(\n  a: number,\n  opts?: { x?: number },\n): number {\n  return a;\n}\n";
        let bloco = extrair_bloco_simbolo(src, "ts", "f").unwrap();
        assert_eq!(bloco.linha_inicio, 1);
        assert_eq!(bloco.linha_fim, 6);
        assert!(bloco.conteudo.contains("return a;"));
    }

    #[test]
    fn devolve_none_para_nome_inexistente() {
        assert_eq!(extrair_bloco_simbolo(TS, "ts", "inexistente"), None);
    }

    #[test]
    fn devolve_none_para_extensao_sem_familia() {
        assert_eq!(extrair_bloco_simbolo(TS, "txt", "soma"), None);
    }

    #[test]
    fn ignora_chave_dentro_de_string() {
        let src = "function f() {\n  const s = \"}\";\n  return s;\n}\n";
        assert_eq!(extrair_bloco_simbolo(src, "ts", "f").unwrap().linha_fim, 4);
    }

    #[test]
    fn conta_a_chave_depois_de_string_com_barras() {
        let src =
            "function f() {\n  const x = \"http://x\"; if (x) {\n    g();\n  }\n  return x;\n}\n";
        assert_eq!(extrair_bloco_simbolo(src, "ts", "f").unwrap().linha_fim, 6);
    }

    #[test]
    fn ignora_chave_em_comentario_de_bloco() {
        let src = "function f() {\n  /* { */\n  return 1;\n}\nfunction g() {\n}\n";
        assert_eq!(extrair_bloco_simbolo(src, "ts", "f").unwrap().linha_fim, 4);
    }

    #[test]
    fn trata_lifetime_do_rust_como_nao_string() {
        let src = "fn f<'a>(x: &'a str) {\n  x\n}\n";
        assert_eq!(extrair_bloco_simbolo(src, "rs", "f").unwrap().linha_fim, 3);
    }

    #[test]
    fn extensao_normalizada_e_metodo_python() {
        let src = "class A:\n    def m(self):\n        pass\n";
        let s = listar_simbolos(src, " .PY ");
        assert_eq!(
            s,
            vec![
                simbolo("A", TipoSimbolo::Classe, 1),
                simbolo("m", TipoSimbolo::Metodo, 2)
            ]
        );
    }

    #[test]
    fn aceita_quebra_de_linha_crlf() {
        let src = "function f() {\r\n  return 1;\r\n}\r\n";
        let bloco = extrair_bloco_simbolo(src, "ts", "f").unwrap();
        assert_eq!(bloco.linha_fim, 3);
        assert_eq!(bloco.conteudo, "function f() {\n  return 1;\n}");
    }

    #[test]
    fn palavras_de_controle_nao_viram_metodo() {
        assert_eq!(listar_simbolos("  if (x) {\n", "ts"), Vec::<Simbolo>::new());
    }
}
