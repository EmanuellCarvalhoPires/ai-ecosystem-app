//! Formato das respostas das tools (porte de format.ts): JSON compacto, texto no estilo ripgrep,
//! leitura de seções e resultado de erro, sempre com os segredos redigidos.

use std::sync::OnceLock;

use regex::Regex;
use serde_json::{json, Map, Value};

use crate::protecao::{redigir_achado, Redator};
use crate::texto::texto_seguro;

/// Um resultado de busca, com as chaves na mesma ordem do plugin.
pub type Achado = Map<String, Value>;

/// Chaves do topo que ficam mesmo vazias, para quem chama poder contar com elas.
const MANTER_SEMPRE: [&str; 2] = ["total", "resultados"];

/// Campos repetidos ou longos que a resposta enxuta deixa de fora.
const SAIDA_RESULTADO: [&str; 5] = ["pontos", "modificada", "tags", "up", "nome"];
/// Campos do arquivo que o agrupamento tira de cada trecho (ficam no grupo).
const SAIDA_TRECHO: [&str; 9] = [
    "caminho",
    "nome",
    "extensao",
    "modificada",
    "tipo",
    "tamanho_bytes",
    "pontos",
    "tags",
    "up",
];

/// Equivalente ao SearchResultPayload do plugin.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Payload {
    pub consulta: Map<String, Value>,
    pub total: usize,
    pub tempo_ms: u64,
    pub resultados: Vec<Achado>,
    pub truncado: Option<bool>,
    pub restantes: Option<usize>,
    pub dicas: Vec<String>,
    pub estatisticas: Option<Value>,
}

impl Payload {
    /// Objeto JSON na ordem do plugin: consulta, total, tempo_ms, resultados, truncado, restantes,
    /// dicas, estatisticas (opcionais e dicas vazias ficam de fora).
    pub fn para_valor(&self) -> Value {
        let mut m = Map::new();
        m.insert("consulta".into(), Value::Object(self.consulta.clone()));
        m.insert("total".into(), json!(self.total));
        m.insert("tempo_ms".into(), json!(self.tempo_ms));
        m.insert(
            "resultados".into(),
            Value::Array(
                self.resultados
                    .iter()
                    .map(|r| Value::Object(r.clone()))
                    .collect(),
            ),
        );
        if let Some(t) = self.truncado {
            m.insert("truncado".into(), json!(t));
        }
        if let Some(r) = self.restantes {
            m.insert("restantes".into(), json!(r));
        }
        if !self.dicas.is_empty() {
            m.insert("dicas".into(), json!(self.dicas));
        }
        if let Some(e) = &self.estatisticas {
            m.insert("estatisticas".into(), e.clone());
        }
        Value::Object(m)
    }
}

fn sem_chaves(obj: &Achado, chaves: &[&str]) -> Achado {
    let mut copia = obj.clone();
    for chave in chaves {
        copia.shift_remove(*chave);
    }
    copia
}

fn texto_do_campo(achado: &Achado, campo: &str) -> Option<String> {
    match achado.get(campo) {
        Some(Value::String(s)) => Some(s.clone()),
        _ => None,
    }
}

/// Resposta enxuta da busca: sem consulta e sem campos repetidos por resultado. Com `agrupar`,
/// os trechos do mesmo arquivo viram um grupo só. Com `detalhe`, nada muda além da redação.
pub fn enxugar(
    payload: &Payload,
    detalhe: bool,
    agrupar: bool,
    redator: Option<&Redator>,
) -> Value {
    let redigidos: Vec<Achado> = payload
        .resultados
        .iter()
        .map(|a| redigir_achado(a, redator))
        .collect();
    let Value::Object(mut saida) = payload.para_valor() else {
        return Value::Null;
    };
    let como_valor =
        |lista: Vec<Achado>| Value::Array(lista.into_iter().map(Value::Object).collect());
    saida.insert("resultados".into(), como_valor(redigidos.clone()));
    if detalhe {
        return Value::Object(saida);
    }
    saida.shift_remove("consulta");

    if agrupar {
        let mut ordem: Vec<String> = Vec::new();
        let mut grupos: Vec<Achado> = Vec::new();
        for r in &redigidos {
            let chave = texto_do_campo(r, "caminho").unwrap_or_default();
            let pos = match ordem.iter().position(|c| *c == chave) {
                Some(p) => p,
                None => {
                    let mut g = Map::new();
                    if let Some(c) = r.get("caminho") {
                        g.insert("caminho".into(), c.clone());
                    }
                    if let Some(t) = r.get("tipo") {
                        g.insert("tipo".into(), t.clone());
                    }
                    g.insert("trechos".into(), Value::Array(Vec::new()));
                    ordem.push(chave);
                    grupos.push(g);
                    grupos.len() - 1
                }
            };
            if let Some(Value::Array(trechos)) = grupos[pos].get_mut("trechos") {
                trechos.push(Value::Object(sem_chaves(r, &SAIDA_TRECHO)));
            }
        }
        saida.insert("resultados".into(), como_valor(grupos));
        return Value::Object(saida);
    }

    saida.insert(
        "resultados".into(),
        como_valor(
            redigidos
                .iter()
                .map(|r| sem_chaves(r, &SAIDA_RESULTADO))
                .collect(),
        ),
    );
    Value::Object(saida)
}

fn vazio(v: &Value) -> bool {
    match v {
        Value::Null => true,
        Value::String(s) => s.is_empty(),
        Value::Array(a) => a.is_empty(),
        Value::Object(o) => o.is_empty(),
        _ => false,
    }
}

/// Tira null, "", [] e {} recursivamente (booleanos e números, inclusive 0, ficam).
/// No topo mantém `total` e `resultados`.
pub fn compactar(valor: &Value, topo: bool) -> Value {
    match valor {
        Value::Array(itens) => Value::Array(itens.iter().map(|v| compactar(v, false)).collect()),
        Value::Object(obj) => {
            let mut saida = Map::new();
            for (k, v) in obj {
                let c = compactar(v, false);
                if vazio(&c) && !(topo && MANTER_SEMPRE.contains(&k.as_str())) {
                    continue;
                }
                saida.insert(k.clone(), c);
            }
            Value::Object(saida)
        }
        outro => outro.clone(),
    }
}

/// Redige os segredos dos resultados de um payload já em JSON.
fn redigir_payload(payload: &Value, redator: Option<&Redator>) -> Value {
    let Value::Object(obj) = payload else {
        return payload.clone();
    };
    let Some(Value::Array(resultados)) = obj.get("resultados") else {
        return payload.clone();
    };
    let novos: Vec<Value> = resultados
        .iter()
        .map(|r| match r {
            Value::Object(o) => Value::Object(redigir_achado(o, redator)),
            outro => outro.clone(),
        })
        .collect();
    let mut copia = obj.clone();
    copia.insert("resultados".into(), Value::Array(novos));
    Value::Object(copia)
}

fn resultado_texto(texto: String) -> Value {
    json!({"content": [{"type": "text", "text": texto}]})
}

/// Resultado da tool com o payload uma vez só, como texto JSON compacto e redigido.
pub fn json_result(payload: &Value, redator: Option<&Redator>) -> Value {
    let compacto = compactar(&redigir_payload(payload, redator), true);
    resultado_texto(serde_json::to_string(&compacto).unwrap_or_default())
}

fn texto_zero_resultados(dicas: &[String]) -> String {
    let mut linhas = vec!["0 resultados".to_string()];
    linhas.extend(dicas.iter().map(|d| format!("- {d}")));
    linhas.join("\n")
}

fn campo_presente<'a>(achado: &'a Achado, campo: &str) -> Option<&'a Value> {
    achado.get(campo).filter(|v| !v.is_null())
}

/// Formata a leitura de conteúdo (`get_section`) com um cabeçalho curto e o texto cru quando algum
/// resultado traz `conteudo` (ou quando `resultados` está vazio). Para listagens estruturais
/// (`cabecalhos_disponiveis`, `simbolos_disponiveis`), volta a `json_result`.
pub fn section_result(payload: &Payload, compacto: bool, redator: Option<&Redator>) -> Value {
    if !compacto {
        return json_result(&payload.para_valor(), redator);
    }
    let resultados: Vec<Achado> = payload
        .resultados
        .iter()
        .map(|a| redigir_achado(a, redator))
        .collect();
    let tem_conteudo = resultados
        .iter()
        .any(|r| matches!(r.get("conteudo"), Some(Value::String(_))));
    if !tem_conteudo && !resultados.is_empty() {
        let mut copia = payload.clone();
        copia.resultados = resultados;
        return json_result(&copia.para_valor(), redator);
    }
    if resultados.is_empty() {
        return resultado_texto(texto_zero_resultados(&payload.dicas));
    }

    let mut blocos: Vec<String> = Vec::new();
    for r in &resultados {
        let mut meta: Vec<String> = vec![texto_do_campo(r, "caminho").unwrap_or_default()];
        if let Some(Value::String(t)) = r.get("secao_titulo") {
            if !t.is_empty() {
                meta.push(format!("[{t}]"));
            }
        }
        let numero = |campo: &str| campo_presente(r, campo).map(texto_seguro);
        if let (Some(ini), Some(fim)) = (numero("linha_inicio"), numero("linha_fim")) {
            meta.push(format!("L{ini}-{fim}"));
        } else if let Some(l) = numero("linha") {
            meta.push(format!("L{l}"));
        } else if let Some(l) = numero("secao_linha") {
            meta.push(format!("L{l}"));
        } else if let Some(p) = numero("pagina") {
            meta.push(format!("p.{p}"));
        }
        blocos.push(format!(
            "=== {} ===\n{}",
            meta.join(" "),
            texto_do_campo(r, "conteudo").unwrap_or_default()
        ));
    }
    if !payload.dicas.is_empty() {
        blocos.push(
            payload
                .dicas
                .iter()
                .map(|d| format!("- {d}"))
                .collect::<Vec<_>>()
                .join("\n"),
        );
    }
    resultado_texto(blocos.join("\n\n"))
}

fn re_quebras() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    RE.get_or_init(|| Regex::new(r"[\r\n]+").expect("regex quebras"))
}

/// Resultados no estilo ripgrep: "caminho:linha:trecho" (sem trecho: "caminho:linha" ou "caminho").
pub fn format_ripgrep(resultados: &[Achado], redator: Option<&Redator>) -> String {
    if resultados.is_empty() {
        return String::new();
    }
    resultados
        .iter()
        .map(|bruto| {
            let r = redigir_achado(bruto, redator);
            let caminho = texto_do_campo(&r, "caminho").unwrap_or_default();
            let linha_exibida = campo_presente(&r, "linha")
                .or_else(|| campo_presente(&r, "secao_linha"))
                .map(texto_seguro);
            let trecho_bruto = ["trecho", "secao_trecho", "conteudo"]
                .iter()
                .find_map(|c| campo_presente(&r, c))
                .map(texto_seguro)
                .unwrap_or_default();
            let trecho =
                crate::texto::aparar_js(&re_quebras().replace_all(&trecho_bruto, " ")).to_string();
            if trecho.is_empty() {
                return match linha_exibida {
                    Some(l) => format!("{caminho}:{l}"),
                    None => caminho,
                };
            }
            format!(
                "{caminho}:{}:{trecho}",
                linha_exibida.unwrap_or_else(|| "1".to_string())
            )
        })
        .collect::<Vec<_>>()
        .join("\n")
}

/// Texto compacto da busca. Sem resultados: "0 resultados" com as dicas. Com resultados: as linhas,
/// "+N" quando há restantes (ou "+" se truncado) e as dicas ao final.
pub fn ripgrep_result(payload: &Payload, redator: Option<&Redator>) -> Value {
    if payload.resultados.is_empty() {
        return resultado_texto(texto_zero_resultados(&payload.dicas));
    }
    let mut linhas = vec![format_ripgrep(&payload.resultados, redator)];
    let restantes = payload
        .restantes
        .unwrap_or_else(|| payload.total.saturating_sub(payload.resultados.len()));
    if restantes > 0 {
        linhas.push(format!("+{restantes}"));
    } else if payload.truncado == Some(true) {
        linhas.push("+".to_string());
    }
    for dica in &payload.dicas {
        linhas.push(format!("- {dica}"));
    }
    resultado_texto(linhas.join("\n"))
}

/// Resultado de erro da tool: "<prefixo>: <erro>".
pub fn error_result(prefixo: &str, erro: &str) -> Value {
    json!({"isError": true, "content": [{"type": "text", "text": format!("{prefixo}: {erro}")}]})
}

#[cfg(test)]
mod testes {
    use super::*;

    fn achado(v: Value) -> Achado {
        v.as_object().expect("objeto").clone()
    }

    fn texto_de(res: &Value) -> String {
        res["content"][0]["text"].as_str().unwrap().to_string()
    }

    fn payload_dois() -> Payload {
        Payload {
            consulta: achado(json!({"acao": "buscar", "termos": ["alvo"]})),
            total: 2,
            tempo_ms: 7,
            resultados: vec![
                achado(
                    json!({"caminho": "a.md", "nome": "a", "pontos": 3, "modificada": "x", "tags": ["t"], "up": ["u"], "trecho": "oi"}),
                ),
                achado(
                    json!({"caminho": "b.md", "nome": "b", "pontos": 2, "modificada": "y", "tags": [], "up": [], "trecho": "tchau"}),
                ),
            ],
            ..Payload::default()
        }
    }

    #[test]
    fn enxugar_sem_detalhe_tira_consulta_e_as_5_chaves() {
        let out = enxugar(&payload_dois(), false, false, None);
        assert!(out.get("consulta").is_none());
        assert_eq!(out["total"], 2);
        assert_eq!(out["tempo_ms"], 7);
        let r0 = out["resultados"][0].as_object().unwrap();
        let mut chaves: Vec<&str> = r0.keys().map(String::as_str).collect();
        chaves.sort();
        assert_eq!(chaves, vec!["caminho", "trecho"]);
        assert_eq!(r0["trecho"], "oi");
        assert_eq!(r0["caminho"], "a.md");
    }

    #[test]
    fn enxugar_com_detalhe_sai_igual() {
        let p = payload_dois();
        assert_eq!(enxugar(&p, true, false, None), p.para_valor());
    }

    #[test]
    fn enxugar_nao_altera_o_payload() {
        let p = payload_dois();
        let antes = p.clone();
        enxugar(&p, false, true, None);
        enxugar(&p, false, false, None);
        assert_eq!(p, antes);
    }

    fn payload_agrupar() -> Payload {
        Payload {
            consulta: achado(json!({"acao": "buscar"})),
            total: 3,
            resultados: vec![
                achado(
                    json!({"tipo": "codigo", "caminho": "a.ts", "nome": "a", "extensao": "ts", "modificada": "d1", "tamanho_bytes": 10, "linha": 1, "trecho": "alvo 1"}),
                ),
                achado(
                    json!({"tipo": "codigo", "caminho": "a.ts", "nome": "a", "extensao": "ts", "modificada": "d1", "tamanho_bytes": 10, "linha": 4, "trecho": "alvo 2"}),
                ),
                achado(
                    json!({"tipo": "texto", "caminho": "b.md", "nome": "b", "extensao": "md", "modificada": "d2", "linha": 2, "trecho": "outro"}),
                ),
            ],
            ..Payload::default()
        }
    }

    #[test]
    fn agrupar_cria_um_grupo_por_arquivo() {
        let out = enxugar(&payload_agrupar(), false, true, None);
        let grupos = out["resultados"].as_array().unwrap();
        assert_eq!(grupos.len(), 2);
        assert_eq!(grupos[0]["caminho"], "a.ts");
        assert_eq!(grupos[0]["tipo"], "codigo");
        assert_eq!(grupos[0]["trechos"].as_array().unwrap().len(), 2);
        assert_eq!(
            grupos[0]["trechos"][0],
            json!({"linha": 1, "trecho": "alvo 1"})
        );
        assert_eq!(out["total"], 3);
    }

    #[test]
    fn com_detalhe_e_agrupar_nada_e_agrupado() {
        let p = Payload {
            consulta: achado(json!({"acao": "buscar"})),
            total: 1,
            resultados: vec![achado(
                json!({"tipo": "codigo", "caminho": "a.ts", "nome": "a", "linha": 1, "trecho": "alvo"}),
            )],
            ..Payload::default()
        };
        assert_eq!(enxugar(&p, true, true, None), p.para_valor());
    }

    #[test]
    fn ordem_das_chaves_do_payload() {
        let p = Payload {
            truncado: Some(true),
            restantes: Some(2),
            dicas: vec!["x".into()],
            estatisticas: Some(json!({"a": 1})),
            ..Payload::default()
        };
        let chaves: Vec<String> = p
            .para_valor()
            .as_object()
            .unwrap()
            .keys()
            .cloned()
            .collect();
        assert_eq!(
            chaves,
            vec![
                "consulta",
                "total",
                "tempo_ms",
                "resultados",
                "truncado",
                "restantes",
                "dicas",
                "estatisticas"
            ]
        );
    }

    #[test]
    fn ripgrep_sem_trecho_sai_so_o_caminho_ou_caminho_e_linha() {
        assert_eq!(
            format_ripgrep(&[achado(json!({"caminho": "a.md"}))], None),
            "a.md"
        );
        assert_eq!(
            format_ripgrep(&[achado(json!({"caminho": "a.md", "linha": 3}))], None),
            "a.md:3"
        );
    }

    #[test]
    fn ripgrep_troca_quebras_por_espaco() {
        assert_eq!(
            format_ripgrep(
                &[achado(
                    json!({"caminho": "a.md", "linha": 3, "trecho": "x\r\ny"})
                )],
                None
            ),
            "a.md:3:x y"
        );
        assert_eq!(
            format_ripgrep(&[achado(json!({"caminho": "a.md", "trecho": "x"}))], None),
            "a.md:1:x"
        );
    }

    #[test]
    fn sem_resultados_mostra_zero_e_as_dicas() {
        let p = Payload {
            dicas: vec!["tente menos termos".into()],
            ..Payload::default()
        };
        let res = ripgrep_result(&p, None);
        assert_eq!(texto_de(&res), "0 resultados\n- tente menos termos");
        assert!(res.get("structuredContent").is_none());
        let p = Payload {
            dicas: vec!["x".into()],
            ..Payload::default()
        };
        assert_eq!(texto_de(&ripgrep_result(&p, None)), "0 resultados\n- x");
    }

    fn um_resultado(total: usize) -> Payload {
        Payload {
            total,
            resultados: vec![achado(json!({"caminho": "a.md"}))],
            ..Payload::default()
        }
    }

    #[test]
    fn com_mais_resultados_que_os_devolvidos_a_ultima_linha_e_mais_n() {
        assert_eq!(
            texto_de(&ripgrep_result(&um_resultado(5), None)),
            "a.md\n+4"
        );
    }

    #[test]
    fn restantes_tem_prioridade_sobre_total() {
        let p = Payload {
            restantes: Some(7),
            ..um_resultado(5)
        };
        assert_eq!(texto_de(&ripgrep_result(&p, None)), "a.md\n+7");
    }

    #[test]
    fn truncado_sem_restantes_termina_com_mais() {
        let p = Payload {
            truncado: Some(true),
            ..um_resultado(1)
        };
        assert_eq!(texto_de(&ripgrep_result(&p, None)), "a.md\n+");
    }

    #[test]
    fn compactar_tira_vazios_e_mantem_zero_e_false() {
        let entrada = json!({"a": null, "c": "", "d": [], "e": {}, "f": 0, "g": false, "h": [{"x": "", "y": 1}]});
        assert_eq!(
            compactar(&entrada, false),
            json!({"f": 0, "g": false, "h": [{"y": 1}]})
        );
    }

    #[test]
    fn compactar_mantem_total_e_resultados_no_topo() {
        let entrada = json!({"total": 0, "resultados": [], "dicas": []});
        assert_eq!(
            compactar(&entrada, true),
            json!({"total": 0, "resultados": []})
        );
    }

    #[test]
    fn json_result_emite_um_texto_compacto() {
        let r = json_result(&json!({"total": 1, "resultados": [{"nome": "x"}]}), None);
        assert!(r.get("structuredContent").is_none());
        assert_eq!(r["content"].as_array().unwrap().len(), 1);
        assert!(!serde_json::to_string(&r).unwrap().contains("\\n"));
        let r = json_result(&json!({"total": 0, "resultados": [], "dicas": []}), None);
        assert_eq!(texto_de(&r), r#"{"total":0,"resultados":[]}"#);
    }

    #[test]
    fn json_result_redige_segredos() {
        let r = json_result(
            &json!({"total": 1, "resultados": [{"trecho": "Bearer abc123xyz"}]}),
            None,
        );
        assert!(texto_de(&r).contains("Bearer [REDIGIDO]"));
    }

    #[test]
    fn section_result_com_conteudo_e_sem_resultados() {
        let p = Payload {
            total: 1,
            resultados: vec![achado(
                json!({"caminho": "n.md", "secao_titulo": "Passos", "linha_inicio": 6, "linha_fim": 7, "conteudo": "## Passos\nx"}),
            )],
            dicas: vec!["d".into()],
            ..Payload::default()
        };
        assert_eq!(
            texto_de(&section_result(&p, true, None)),
            "=== n.md [Passos] L6-7 ===\n## Passos\nx\n\n- d"
        );
        let vazio = Payload::default();
        assert_eq!(
            texto_de(&section_result(&vazio, true, None)),
            "0 resultados"
        );
    }

    #[test]
    fn error_result_tem_prefixo_e_flag() {
        assert_eq!(
            error_result("search falhou", "boom"),
            json!({"isError": true, "content": [{"type": "text", "text": "search falhou: boom"}]})
        );
    }
}
