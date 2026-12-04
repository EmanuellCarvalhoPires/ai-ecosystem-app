//! Linhas invalidadas, seções prioritárias e chaves de ticket (porte de invalidados.ts).
//! Funções puras: sem disco.

use std::collections::BTreeSet;
use std::sync::OnceLock;

use regex::Regex;
use serde_json::Value;

use crate::texto::{normalizar, texto_seguro};

/// Peso extra dos achados nas seções prioritárias.
pub const BOOST_SECAO_PRIORITARIA: f64 = 1.5;

/// Seções cujos achados pesam mais (as decisões destiladas, não a conversa bruta).
const SECOES_PRIORITARIAS: [&str; 2] = [
    "decisoes e fatos da sessao",
    "estado atual / decisoes vigentes",
];

fn re_marcador() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    RE.get_or_init(|| Regex::new(r"(?i)\[INVALIDAD[OA](?-u:\b)").expect("regex marcador"))
}

fn re_status() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    RE.get_or_init(|| Regex::new(r"^substituid[oa]$").expect("regex status"))
}

fn re_cerca() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    RE.get_or_init(|| Regex::new(r"^\s*(```|~~~)").expect("regex cerca"))
}

fn re_titulo() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    RE.get_or_init(|| Regex::new(r"^(#{1,6})\s+(.*?)\s*#*\s*$").expect("regex titulo"))
}

fn re_espacos() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    RE.get_or_init(|| Regex::new(r"\s+").expect("regex espacos"))
}

fn re_barra() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    RE.get_or_init(|| Regex::new(r"\s*/\s*").expect("regex barra"))
}

fn re_chave() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    RE.get_or_init(|| {
        Regex::new(r"(?-u:\b)[A-Z][A-Z0-9]{1,9}-[0-9]+(?-u:\b)").expect("regex chave")
    })
}

/// Só o marcador explícito invalida a linha. Tachado sozinho não conta.
pub fn linha_invalidada(linha: &str) -> bool {
    re_marcador().is_match(linha)
}

/// status: substituido / Substituída / substituída (sem acento e sem caixa).
pub fn status_substituido(valor: Option<&Value>) -> bool {
    match valor {
        Some(v @ (Value::String(_) | Value::Number(_))) => {
            re_status().is_match(&normalizar(&texto_seguro(v)))
        }
        _ => false,
    }
}

/// Verdadeiro quando o título é de uma seção prioritária.
pub fn secao_prioritaria(titulo: &str) -> bool {
    let n = normalizar(titulo);
    let n = re_espacos().replace_all(&n, " ");
    let n = re_barra().replace_all(&n, " / ");
    SECOES_PRIORITARIAS.contains(&n.as_ref())
}

/// Corpo de uma nota dividido nos três campos do índice.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct CorpoDividido {
    pub corpo: String,
    pub prioritario: String,
    pub invalidado: String,
}

/// Divide o corpo em linhas normais, linhas de seções prioritárias e linhas invalidadas
/// (separadas para um índice servir aos dois modos de consulta).
pub fn dividir_corpo(corpo: &str) -> CorpoDividido {
    let mut normal: Vec<&str> = Vec::new();
    let mut prioritario: Vec<&str> = Vec::new();
    let mut invalidado: Vec<&str> = Vec::new();
    let mut nivel_prioritario = 0usize; // 0 = fora de seção prioritária
    let mut cercado = false;

    for bruta in corpo.split('\n') {
        let linha = bruta.strip_suffix('\r').unwrap_or(bruta);
        if re_cerca().is_match(linha) {
            cercado = !cercado;
        }
        let h = if cercado {
            None
        } else {
            re_titulo().captures(linha)
        };
        if let Some(h) = h {
            let nivel = h[1].len();
            if nivel_prioritario > 0 && nivel <= nivel_prioritario {
                nivel_prioritario = 0;
            }
            if nivel_prioritario == 0 && secao_prioritaria(&h[2]) {
                nivel_prioritario = nivel;
            }
        }
        if linha_invalidada(linha) {
            invalidado.push(linha);
        } else if nivel_prioritario > 0 {
            prioritario.push(linha);
        } else {
            normal.push(linha);
        }
    }
    CorpoDividido {
        corpo: normal.join("\n"),
        prioritario: prioritario.join("\n"),
        invalidado: invalidado.join("\n"),
    }
}

/// Chaves no estilo Jira, como "DEVAT-45", devolvidas em minúsculas.
pub fn extrair_chaves(texto: &str) -> BTreeSet<String> {
    re_chave()
        .find_iter(texto)
        .map(|m| m.as_str().to_lowercase())
        .collect()
}

#[cfg(test)]
mod testes {
    use super::*;
    use serde_json::json;

    #[test]
    fn so_o_marcador_invalida() {
        assert!(linha_invalidada(
            "- ~~[01/11/2026] antigo~~ [INVALIDADO em 05/11/2026: motivo]"
        ));
        assert!(linha_invalidada("- x [invalidada em 05/11]"));
        assert!(!linha_invalidada("- ~~tarefa feita~~"));
        assert!(!linha_invalidada("texto INVALIDADOS sem colchete"));
    }

    #[test]
    fn status_substituido_sem_acento_e_sem_caixa() {
        for s in ["substituido", "Substituída", "substituída", "SUBSTITUIDO"] {
            assert!(status_substituido(Some(&json!(s))), "{s}");
        }
        assert!(!status_substituido(Some(&json!("vigente"))));
        assert!(!status_substituido(None));
        assert!(!status_substituido(Some(&json!(true))));
    }

    #[test]
    fn divide_linhas_invalidadas_e_prioritarias() {
        let d = dividir_corpo(
            "# Nota\nnormal\n## Estado Atual / Decisões Vigentes\n- decisao viva\n- velha [INVALIDADO em 01/01/2026: x]\n### Sub\nainda prioritaria\n## Outra\nfora",
        );
        assert!(d.prioritario.contains("decisao viva"));
        assert!(d.prioritario.contains("ainda prioritaria"));
        assert!(!d.prioritario.contains("fora"));
        assert!(d.invalidado.contains("velha"));
        assert!(d.corpo.contains("normal"));
        assert!(d.corpo.contains("fora"));
    }

    #[test]
    fn extrai_chaves_jira_em_texto_puro() {
        let chaves: Vec<String> = extrair_chaves("veja DEVAT-45 e ATL-2, mas não utf-8")
            .into_iter()
            .collect();
        assert_eq!(chaves, vec!["atl-2".to_string(), "devat-45".to_string()]);
    }

    #[test]
    fn secoes_prioritarias() {
        assert!(secao_prioritaria("Decisões e Fatos da Sessão"));
        assert!(secao_prioritaria("Estado Atual/Decisões  Vigentes"));
        assert!(!secao_prioritaria("Conversa"));
    }
}
