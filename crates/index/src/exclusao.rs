//! Pastas ignoradas e pastas fora do índice (porte de exclusion.ts e do topo de search-engine.ts).
//! Os caminhos são relativos ao cofre, com "/", e comparados por segmento inteiro de pasta.

use std::collections::HashMap;
use std::sync::OnceLock;

use regex::Regex;
use serde_json::Value;

use crate::texto::{aparar_js, comparar_locale};

/// Nome padrão da pasta de configuração do Obsidian.
pub const PASTA_CONFIG: &str = ".obsidian";

fn re_barras_repetidas() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    RE.get_or_init(|| Regex::new(r"/{2,}").expect("regex barras"))
}

fn re_inicio() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    RE.get_or_init(|| Regex::new(r"^\.?/+").expect("regex inicio"))
}

/// Limpa a lista do usuário: apara, unifica separadores e tira vazios, "." e duplicados.
pub fn normalizar_pastas(valor: &Value) -> Vec<String> {
    let Value::Array(itens) = valor else {
        return Vec::new();
    };
    let mut saida: Vec<String> = Vec::new();
    for bruto in itens {
        let Value::String(s) = bruto else {
            continue;
        };
        let t = aparar_js(s).replace('\\', "/");
        let t = re_barras_repetidas().replace_all(&t, "/").into_owned();
        let t = re_inicio().replace(&t, "").into_owned();
        let pasta = t.trim_end_matches('/').to_string();
        if !pasta.is_empty() && pasta != "." && !saida.contains(&pasta) {
            saida.push(pasta);
        }
    }
    saida
}

/// Minúsculas e com "/": o disco ignora a caixa no Windows, a comparação também.
fn chave(valor: &str) -> String {
    valor.replace('\\', "/").to_lowercase()
}

/// Verdadeiro quando o caminho é uma das pastas ou está dentro de uma delas (sem diferenciar caixa).
pub fn esta_excluida(caminho: &str, pastas: &[String]) -> bool {
    let k = chave(caminho);
    pastas.iter().any(|pasta| {
        let f = chave(pasta);
        k == f || k.starts_with(&format!("{f}/"))
    })
}

/// As pastas com mais arquivos, como candidatas a ficar fora do índice. A contagem é recursiva,
/// olha os dois primeiros níveis e pula a subpasta que guarda tudo o que a pasta-mãe guarda.
pub fn maiores_pastas(
    caminhos: &[String],
    limite: usize,
    pular: &[String],
) -> Vec<(String, usize)> {
    // Ordem de inserção preservada, como o Map do JavaScript.
    let mut ordem: Vec<String> = Vec::new();
    let mut contagem: HashMap<String, usize> = HashMap::new();
    for caminho in caminhos {
        let mut partes: Vec<&str> = caminho.split('/').collect();
        partes.pop();
        for profundidade in 1..=partes.len().min(2) {
            let pasta = partes[..profundidade].join("/");
            if !contagem.contains_key(&pasta) {
                ordem.push(pasta.clone());
            }
            *contagem.entry(pasta).or_insert(0) += 1;
        }
    }
    let mut lista: Vec<(String, usize)> = Vec::new();
    for pasta in ordem {
        let arquivos = contagem[&pasta];
        if esta_excluida(&pasta, pular) {
            continue;
        }
        if let Some(barra) = pasta.rfind('/') {
            if barra > 0 && contagem.get(&pasta[..barra]) == Some(&arquivos) {
                continue;
            }
        }
        lista.push((pasta, arquivos));
    }
    lista.sort_by(|a, b| b.1.cmp(&a.1).then_with(|| comparar_locale(&a.0, &b.0)));
    lista.truncate(limite);
    lista
}

/// Verdadeiro quando o caminho é o prefixo ou está dentro dele, por segmento inteiro.
pub fn eh_prefixo_de_segmento(caminho: &str, prefixo: &str) -> bool {
    let normal = caminho.replace('\\', "/");
    let p = prefixo.replace('\\', "/");
    let p = p.trim_matches('/');
    normal == p || normal.starts_with(&format!("{p}/"))
}

/// Caminhos que o índice ignora: pasta de configuração, .trash, .git, .claude e scratch.
pub fn ignorada(caminho: &str, config_dir: &str) -> bool {
    eh_prefixo_de_segmento(caminho, config_dir)
        || eh_prefixo_de_segmento(caminho, ".trash")
        || eh_prefixo_de_segmento(caminho, ".git")
        || eh_prefixo_de_segmento(caminho, ".claude")
        || eh_prefixo_de_segmento(caminho, "scratch")
}

#[cfg(test)]
mod testes {
    use super::*;
    use serde_json::json;

    fn v(itens: &[&str]) -> Vec<String> {
        itens.iter().map(|s| s.to_string()).collect()
    }

    #[test]
    fn normaliza_a_lista() {
        assert_eq!(
            normalizar_pastas(&json!([
                " Anexos/ ",
                "Arquivo\\Velho",
                "./MCP//Tools",
                "",
                ".",
                3,
                "Anexos"
            ])),
            v(&["Anexos", "Arquivo/Velho", "MCP/Tools"])
        );
        assert!(normalizar_pastas(&json!("x")).is_empty());
    }

    #[test]
    fn exclui_a_pasta_e_o_que_esta_dentro_por_segmento() {
        let pastas = v(&["Anexos", "MCP/Tools"]);
        assert!(esta_excluida("Anexos/a.png", &pastas));
        assert!(esta_excluida("Anexos", &pastas));
        assert!(esta_excluida("MCP/Tools/x/y.md", &pastas));
        assert!(!esta_excluida("Anexos2/a.md", &pastas));
        assert!(!esta_excluida("MCP/Requests/a.md", &pastas));
        assert!(!esta_excluida("Notas/Anexos/a.md", &pastas));
    }

    #[test]
    fn ignora_a_caixa_das_letras() {
        let pastas = v(&["Arquivo"]);
        assert!(esta_excluida("arquivo/x.md", &pastas));
        assert!(esta_excluida("ARQUIVO/x.md", &pastas));
        assert!(esta_excluida("arquivo", &pastas));
        assert!(!esta_excluida("Arquivo2/x.md", &pastas));
        assert!(!esta_excluida("Notas/Arquivo/x.md", &pastas));
    }

    #[test]
    fn sugere_as_maiores_pastas_sem_repetir_maes_nem_excluidas() {
        let mut caminhos: Vec<String> = (0..5).map(|i| format!("Anexos/img{i}.png")).collect();
        caminhos.extend((0..3).map(|i| format!("MCP/Tools/t{i}.md")));
        caminhos.extend(v(&["MCP/Requests/r.md", "Notas/a.md", "root.md"]));
        assert_eq!(
            maiores_pastas(&caminhos, 8, &[]),
            vec![
                ("Anexos".to_string(), 5),
                ("MCP".to_string(), 4),
                ("MCP/Tools".to_string(), 3),
                ("MCP/Requests".to_string(), 1),
                ("Notas".to_string(), 1),
            ]
        );
        assert_eq!(maiores_pastas(&caminhos, 2, &[]).len(), 2);
        assert!(!maiores_pastas(&caminhos, 8, &v(&["Anexos"]))
            .iter()
            .any(|(p, _)| p == "Anexos"));
    }

    #[test]
    fn ignorada_cobre_as_pastas_do_sistema() {
        assert!(ignorada(".trash/nota.md", PASTA_CONFIG));
        assert!(ignorada("scratch/x.md", PASTA_CONFIG));
        assert!(ignorada(".obsidian/app.json", PASTA_CONFIG));
        assert!(ignorada(".git", PASTA_CONFIG));
        assert!(!ignorada("Projetos/x.md", PASTA_CONFIG));
    }
}
