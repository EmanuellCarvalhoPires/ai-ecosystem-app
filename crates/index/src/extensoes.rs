//! Tipos de arquivo por extensão e caminhos absolutos (porte de extensions.ts e path-resolver.ts).

use std::sync::OnceLock;

use regex::Regex;

use crate::texto::aparar_js;

/// Tipo de um arquivo pela extensão.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TipoArquivo {
    Nota,
    Codigo,
    Texto,
    Tabela,
    Documento,
    Outro,
}

impl TipoArquivo {
    /// Nome do tipo como o plugin devolve nas respostas.
    pub fn como_texto(&self) -> &'static str {
        match self {
            TipoArquivo::Nota => "nota",
            TipoArquivo::Codigo => "codigo",
            TipoArquivo::Texto => "texto",
            TipoArquivo::Tabela => "tabela",
            TipoArquivo::Documento => "documento",
            TipoArquivo::Outro => "outro",
        }
    }
}

const CODIGO: [&str; 23] = [
    "ts", "tsx", "js", "jsx", "mjs", "cjs", "py", "go", "rs", "java", "cs", "c", "cpp", "h", "rb",
    "php", "sh", "ps1", "css", "html", "sql", "kt", "swift",
];
// "jsonl" e "ndjson": um JSON por linha (ex.: transcrições do Claude Code), buscados como texto.
const TEXTO: [&str; 10] = [
    "txt", "json", "jsonl", "ndjson", "yaml", "yml", "xml", "log", "ini", "toml",
];
const TABELA: [&str; 3] = ["csv", "tsv", "xlsx"];
const DOCUMENTO: [&str; 2] = ["pdf", "docx"];

/// Junta `extensoes` e `extensao` (separadas por vírgula) em extensões normalizadas, sem ponto.
/// "*" significa todas as extensões, devolvidas como lista vazia.
pub fn parse_extensoes(extensoes: &[String], extensao: Option<&str>) -> Vec<String> {
    let mut brutos: Vec<String> = extensoes.to_vec();
    if let Some(e) = extensao {
        brutos.extend(e.split(',').map(|s| s.to_string()));
    }
    let mut resultado: Vec<String> = Vec::new();
    for bruto in brutos {
        let ext = aparar_js(&bruto).trim_start_matches('.').to_lowercase();
        if ext.is_empty() {
            continue;
        }
        if ext == "*" {
            return Vec::new();
        }
        if !resultado.contains(&ext) {
            resultado.push(ext);
        }
    }
    resultado
}

/// Classifica a extensão (sem ponto, em qualquer caixa) em um tipo de arquivo.
pub fn tipo_do_arquivo(ext: &str) -> TipoArquivo {
    let e = aparar_js(ext).to_lowercase();
    let e = e.as_str();
    if e == "md" {
        TipoArquivo::Nota
    } else if CODIGO.contains(&e) {
        TipoArquivo::Codigo
    } else if TEXTO.contains(&e) {
        TipoArquivo::Texto
    } else if TABELA.contains(&e) {
        TipoArquivo::Tabela
    } else if DOCUMENTO.contains(&e) {
        TipoArquivo::Documento
    } else {
        TipoArquivo::Outro
    }
}

/// O pedido é universal quando mira uma pasta absoluta ou pede extensão que não seja markdown.
pub fn eh_pedido_universal(pasta: Option<&str>, exts: &[String]) -> bool {
    if let Some(p) = pasta {
        if eh_caminho_absoluto(aparar_js(p)) {
            return true;
        }
    }
    exts.iter().any(|e| aparar_js(e).to_lowercase() != "md")
}

/// Escopo de uma busca ou leitura: caminho dentro do cofre ou caminho absoluto no computador.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Escopo {
    Cofre { rel: String },
    Fs { abs: String },
}

fn re_unidade() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    RE.get_or_init(|| Regex::new(r"^[a-zA-Z]:[\\/]").expect("regex de unidade"))
}

/// Verdadeiro para caminhos de unidade do Windows (C:\ ou C:/), POSIX (/...) e UNC (\\...).
pub fn eh_caminho_absoluto(caminho: &str) -> bool {
    re_unidade().is_match(caminho) || caminho.starts_with('/') || caminho.starts_with("\\\\")
}

fn eh_so_unidade(s: &str) -> bool {
    let mut cs = s.chars();
    match (cs.next(), cs.next(), cs.next()) {
        (Some(a), Some(':'), None) => a.is_ascii_alphabetic(),
        _ => false,
    }
}

/// Transforma o argumento `pasta` do usuário em escopo relativo ao cofre ou absoluto.
pub fn resolver_escopo(pasta: Option<&str>) -> Escopo {
    let bruto = aparar_js(pasta.unwrap_or(""));
    if bruto.is_empty() || bruto == "." || bruto == "/" {
        return Escopo::Cofre { rel: String::new() };
    }
    if eh_caminho_absoluto(bruto) {
        let mut abs = bruto.replace('\\', "/");
        while abs.chars().count() > 1 && abs.ends_with('/') {
            abs.pop();
        }
        // Mantém a raiz do disco como "C:/" em vez de "C:".
        if eh_so_unidade(&abs) {
            abs.push('/');
        }
        return Escopo::Fs { abs };
    }
    let rel = bruto.replace('\\', "/").trim_matches('/').to_string();
    Escopo::Cofre { rel }
}

/// Normaliza um caminho como o `path.join` do Node: resolve "." e ".." e junta barras repetidas.
fn juntar_normalizado(base: &str, rel: &str) -> String {
    let junto = if rel.is_empty() {
        base.replace('\\', "/")
    } else {
        format!("{}/{}", base.replace('\\', "/"), rel.replace('\\', "/"))
    };
    let unc = junto.starts_with("//");
    let absoluto = junto.starts_with('/');
    let mut pilha: Vec<&str> = Vec::new();
    for seg in junto.split('/') {
        match seg {
            "" | "." => {}
            ".." => {
                if pilha
                    .last()
                    .is_some_and(|u| *u != ".." && !u.ends_with(':'))
                {
                    pilha.pop();
                } else if !absoluto && !pilha.last().is_some_and(|u| u.ends_with(':')) {
                    pilha.push("..");
                }
            }
            outro => pilha.push(outro),
        }
    }
    let corpo = pilha.join("/");
    if unc {
        format!("//{corpo}")
    } else if absoluto {
        format!("/{corpo}")
    } else {
        corpo
    }
}

/// Converte um escopo em caminho absoluto no disco, usando a base do cofre para escopos do cofre.
pub fn para_absoluto(escopo: &Escopo, base_path: &str) -> String {
    match escopo {
        Escopo::Fs { abs } => abs.clone(),
        Escopo::Cofre { rel } => juntar_normalizado(base_path, rel),
    }
}

/// Caminho relativo ao cofre (com "/") quando `abs` está estritamente dentro de `base_path`;
/// vazio quando é o próprio cofre; None fora dele. A comparação ignora a caixa.
pub fn relativo_ao_cofre(abs: &str, base_path: &str) -> Option<String> {
    if base_path.is_empty() {
        return None;
    }
    let norm_abs = abs.replace('\\', "/").trim_end_matches('/').to_string();
    let norm_base = base_path
        .replace('\\', "/")
        .trim_end_matches('/')
        .to_string();
    let abs_min = norm_abs.to_lowercase();
    let base_min = norm_base.to_lowercase();
    if abs_min == base_min {
        return Some(String::new());
    }
    if abs_min.starts_with(&format!("{base_min}/")) {
        return norm_abs.get(norm_base.len() + 1..).map(|s| s.to_string());
    }
    None
}

/// Mostra o caminho relativo ao cofre quando está dentro dele; senão, o caminho completo.
pub fn caminho_de_exibicao(abs: &str, base_path: &str) -> String {
    let norm_abs = abs.replace('\\', "/").trim_end_matches('/').to_string();
    let norm_base = base_path
        .replace('\\', "/")
        .trim_end_matches('/')
        .to_string();
    if norm_abs
        .to_lowercase()
        .starts_with(&format!("{}/", norm_base.to_lowercase()))
    {
        if let Some(resto) = norm_abs.get(norm_base.len() + 1..) {
            return resto.to_string();
        }
    }
    norm_abs
}

#[cfg(test)]
mod testes {
    use super::*;

    fn v(itens: &[&str]) -> Vec<String> {
        itens.iter().map(|s| s.to_string()).collect()
    }

    #[test]
    fn junta_normaliza_e_remove_duplicados() {
        assert_eq!(
            parse_extensoes(&v(&[".TS", "py"]), Some("js, ts")),
            v(&["ts", "py", "js"])
        );
    }

    #[test]
    fn asterisco_vira_lista_vazia() {
        assert!(parse_extensoes(&[], Some("*")).is_empty());
    }

    #[test]
    fn classifica_por_tipo() {
        assert_eq!(tipo_do_arquivo("ts"), TipoArquivo::Codigo);
        assert_eq!(tipo_do_arquivo("xlsx"), TipoArquivo::Tabela);
        assert_eq!(tipo_do_arquivo("pdf"), TipoArquivo::Documento);
        assert_eq!(tipo_do_arquivo("md"), TipoArquivo::Nota);
        assert_eq!(tipo_do_arquivo("zip"), TipoArquivo::Outro);
        assert_eq!(tipo_do_arquivo("JSON"), TipoArquivo::Texto);
        assert_eq!(TipoArquivo::Documento.como_texto(), "documento");
    }

    #[test]
    fn pedido_universal() {
        assert!(eh_pedido_universal(Some("C:/Users/x"), &[]));
        assert!(!eh_pedido_universal(Some("Knowledge"), &v(&["md"])));
        assert!(eh_pedido_universal(None, &v(&["ts"])));
    }

    #[test]
    fn caminho_absoluto() {
        assert!(eh_caminho_absoluto("C:\\x"));
        assert!(eh_caminho_absoluto("/x"));
        assert!(eh_caminho_absoluto("\\\\srv\\x"));
        assert!(!eh_caminho_absoluto("x/y"));
    }

    #[test]
    fn escopo_absoluto_com_barra_final_vira_fs() {
        assert_eq!(
            resolver_escopo(Some("C:\\Users\\x\\")),
            Escopo::Fs {
                abs: "C:/Users/x".to_string()
            }
        );
        assert_eq!(
            resolver_escopo(Some("C:\\")),
            Escopo::Fs {
                abs: "C:/".to_string()
            }
        );
    }

    #[test]
    fn escopo_relativo_vira_cofre() {
        assert_eq!(
            resolver_escopo(Some("Knowledge\\Sub\\")),
            Escopo::Cofre {
                rel: "Knowledge/Sub".to_string()
            }
        );
    }

    #[test]
    fn escopo_vazio_vira_a_raiz() {
        assert_eq!(resolver_escopo(None), Escopo::Cofre { rel: String::new() });
    }

    #[test]
    fn para_absoluto_junta_o_cofre_e_devolve_o_fs() {
        assert_eq!(
            para_absoluto(
                &Escopo::Cofre {
                    rel: "Notas".to_string()
                },
                "C:/Cofre"
            ),
            "C:/Cofre/Notas"
        );
        assert_eq!(
            para_absoluto(
                &Escopo::Fs {
                    abs: "D:/x".to_string()
                },
                "C:/Cofre"
            ),
            "D:/x"
        );
    }

    #[test]
    fn exibicao_dentro_do_cofre_e_relativa() {
        assert_eq!(
            caminho_de_exibicao("C:/Cofre/Notas/a.md", "C:/Cofre"),
            "Notas/a.md"
        );
    }

    #[test]
    fn exibicao_fora_do_cofre_e_absoluta() {
        assert_eq!(caminho_de_exibicao("D:/x/a.ts", "C:/Cofre"), "D:/x/a.ts");
    }

    #[test]
    fn exibicao_ignora_a_caixa() {
        assert_eq!(
            caminho_de_exibicao("c:/cofre/Notas/a.md", "C:/Cofre"),
            "Notas/a.md"
        );
    }

    #[test]
    fn relativo_ao_cofre_casos() {
        assert_eq!(
            relativo_ao_cofre("C:/Cofre/Notas/a.md", "C:/Cofre"),
            Some("Notas/a.md".to_string())
        );
        assert_eq!(
            relativo_ao_cofre("c:/cofre/", "C:/Cofre"),
            Some(String::new())
        );
        assert_eq!(relativo_ao_cofre("D:/x", "C:/Cofre"), None);
        assert_eq!(relativo_ao_cofre("C:/Cofre/a", ""), None);
    }
}
