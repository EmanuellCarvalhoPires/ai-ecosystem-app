//! Respostas nativas de `tools_find` e `tools_describe`, montadas a partir do catálogo federado.
//! Seguem o formato do plugin do Obsidian (`discovery-tools.ts`), para que a descoberta funcione
//! mesmo com o Obsidian fechado.

use serde_json::{json, Map, Value};

use std::borrow::Cow;

use crate::catalogo::{Catalogo, ToolCatalogo};
use crate::unificacao::definicao_exposta;

/// Quantidade padrão de resultados do `tools_find`.
pub const LIMITE_PADRAO: usize = 10;
/// Quantidade máxima de resultados do `tools_find`.
pub const LIMITE_MAXIMO: usize = 50;
/// Quantidade máxima de ids num `tools_describe`.
pub const MAXIMO_IDS: usize = 20;

const MAXIMO_PARAMETROS_ASSINATURA: usize = 8;
const MAXIMO_TAMANHO_PADRAO: usize = 20;
const DESCRICAO_ENXUTA: usize = 300;
const DESCRICAO_PROPRIEDADE_ENXUTA: usize = 80;

/// Diz se a tool é de descoberta e tem resposta nativa aqui.
pub fn responde_nativo(id: &str) -> bool {
    matches!(id, "tools_find" | "tools_describe")
}

/// Texto do argumento, aparado; None se ausente ou vazio.
fn texto_arg(args: &Value, chave: &str) -> Option<String> {
    args.get(chave)
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|t| !t.is_empty())
        .map(str::to_string)
}

/// Corta o texto em `maximo` caracteres, terminando em reticências.
fn cortar(texto: &str, maximo: usize) -> String {
    if texto.chars().count() <= maximo {
        return texto.to_string();
    }
    let corte: String = texto.chars().take(maximo - 1).collect();
    format!("{}…", corte.trim_end())
}

/// `nome(obrigatorio*, opcional?, comPadrao=valor)`: os parâmetros do schema, obrigatórios primeiro.
pub fn assinatura(nome: &str, schema: Option<&Value>) -> String {
    let vazio = Map::new();
    let propriedades = schema
        .and_then(|s| s.get("properties"))
        .and_then(Value::as_object)
        .unwrap_or(&vazio);
    let obrigatorios: Vec<&str> = schema
        .and_then(|s| s.get("required"))
        .and_then(Value::as_array)
        .map(|r| r.iter().filter_map(Value::as_str).collect())
        .unwrap_or_default();
    let mut ordenadas: Vec<&String> = propriedades
        .keys()
        .filter(|k| obrigatorios.contains(&k.as_str()))
        .collect();
    ordenadas.extend(
        propriedades
            .keys()
            .filter(|k| !obrigatorios.contains(&k.as_str())),
    );
    let mut partes: Vec<String> = ordenadas
        .iter()
        .take(MAXIMO_PARAMETROS_ASSINATURA)
        .map(|chave| {
            if obrigatorios.contains(&chave.as_str()) {
                return format!("{chave}*");
            }
            if let Some(padrao) = propriedades[chave.as_str()].get("default") {
                let json = padrao.to_string();
                if json.chars().count() <= MAXIMO_TAMANHO_PADRAO {
                    return format!("{chave}={json}");
                }
            }
            format!("{chave}?")
        })
        .collect();
    if ordenadas.len() > MAXIMO_PARAMETROS_ASSINATURA {
        partes.push("…".to_string());
    }
    format!("{nome}({})", partes.join(", "))
}

/// A tool com o schema e a descrição expostos (em inglês) quando ela está no `tools/list`
/// (search, find, get_section e tools_run); as demais seguem como estão no catálogo.
pub fn com_definicao_exposta(tool: &ToolCatalogo) -> Cow<'_, ToolCatalogo> {
    match definicao_exposta(&tool.id) {
        Some((_, descricao, schema)) => {
            let mut exposta = tool.clone();
            exposta.descricao = descricao.to_string();
            exposta.schema = Some(schema);
            Cow::Owned(exposta)
        }
        None => Cow::Borrowed(tool),
    }
}

/// Uma linha do `tools_find`: `assinatura | resumo | efeito`.
pub fn linha_de_busca(tool: &ToolCatalogo) -> String {
    let tool = com_definicao_exposta(tool);
    let resumo = if tool.resumo.trim().is_empty() {
        "-".to_string()
    } else {
        tool.resumo
            .split(['\r', '\n'])
            .filter(|p| !p.is_empty())
            .collect::<Vec<_>>()
            .join(" ")
            .replace('|', "/")
    };
    format!(
        "{} | {resumo} | {}",
        assinatura(&tool.id, tool.schema.as_ref()),
        tool.efeito
    )
}

/// Pontuação da tool para as palavras: id vale mais, depois resumo e categoria, depois descrição.
/// Devolve (palavras encontradas, pontos).
fn pontuar(tool: &ToolCatalogo, palavras: &[String]) -> (usize, u32) {
    let id = tool.id.to_lowercase();
    let resumo = tool.resumo.to_lowercase();
    let categoria = tool.categoria.to_lowercase();
    let titulo = tool.titulo.clone().unwrap_or_default().to_lowercase();
    let descricao = tool.descricao.to_lowercase();
    let modulo = tool.modulo.to_lowercase();
    let mut achadas = 0;
    let mut pontos = 0;
    for palavra in palavras {
        let mut p = 0;
        if id.contains(palavra.as_str()) {
            p += 8;
        }
        if resumo.contains(palavra.as_str()) || titulo.contains(palavra.as_str()) {
            p += 4;
        }
        if categoria.contains(palavra.as_str()) || modulo.contains(palavra.as_str()) {
            p += 2;
        }
        if descricao.contains(palavra.as_str()) {
            p += 1;
        }
        if p > 0 {
            achadas += 1;
            pontos += p;
        }
    }
    (achadas, pontos)
}

/// Responde o `tools_find`. Devolve o texto e se é erro.
pub fn buscar(catalogo: &Catalogo, args: &Value) -> (String, bool) {
    let limite = match args.get("limit") {
        None | Some(Value::Null) => LIMITE_PADRAO,
        Some(valor) => match valor.as_f64() {
            Some(n) if n.is_finite() => (n.trunc() as i64).clamp(1, LIMITE_MAXIMO as i64) as usize,
            _ => {
                return (
                    "Argumentos inválidos: limit precisa ser um número.".into(),
                    true,
                )
            }
        },
    };
    let modulo = texto_arg(args, "modulo");
    let kind = texto_arg(args, "kind");
    let efeito = texto_arg(args, "efeito");
    let categoria = texto_arg(args, "categoria");
    let tag = texto_arg(args, "tag").map(|t| t.to_lowercase());
    let consulta = texto_arg(args, "q").unwrap_or_default();
    let palavras: Vec<String> = consulta
        .to_lowercase()
        .split_whitespace()
        .map(str::to_string)
        .collect();

    let filtradas: Vec<&ToolCatalogo> = catalogo
        .todas()
        .filter(|t| modulo.as_deref().is_none_or(|m| t.modulo == m))
        .filter(|t| kind.as_deref().is_none_or(|k| t.kind == k))
        .filter(|t| efeito.as_deref().is_none_or(|e| t.efeito == e))
        .filter(|t| {
            categoria
                .as_deref()
                .is_none_or(|c| t.categoria == c || t.categoria.starts_with(&format!("{c}/")))
        })
        // O catálogo não guarda as tags: a tag é procurada na categoria, no resumo e no id.
        .filter(|t| {
            tag.as_deref().is_none_or(|g| {
                t.categoria.to_lowercase().contains(g)
                    || t.resumo.to_lowercase().contains(g)
                    || t.id.to_lowercase().contains(g)
            })
        })
        .collect();

    let mut lista: Vec<(&ToolCatalogo, u32)> = if palavras.is_empty() {
        let mut todas: Vec<(&ToolCatalogo, u32)> = filtradas.into_iter().map(|t| (t, 0)).collect();
        todas.sort_by(|a, b| a.0.modulo.cmp(&b.0.modulo).then(a.0.id.cmp(&b.0.id)));
        todas
    } else {
        let pontuadas: Vec<(&ToolCatalogo, usize, u32)> = filtradas
            .into_iter()
            .map(|t| {
                let (achadas, pontos) = pontuar(t, &palavras);
                (t, achadas, pontos)
            })
            .collect();
        // Primeiro todas as palavras; se nada casar, qualquer uma delas.
        let mut escolhidas: Vec<(&ToolCatalogo, u32)> = pontuadas
            .iter()
            .filter(|(_, achadas, _)| *achadas == palavras.len())
            .map(|(t, _, p)| (*t, *p))
            .collect();
        if escolhidas.is_empty() {
            escolhidas = pontuadas
                .iter()
                .filter(|(_, achadas, _)| *achadas > 0)
                .map(|(t, achadas, p)| (*t, p + (*achadas as u32) * 100))
                .collect();
        }
        // O id exato vem sempre primeiro; as palavras unidas por "_" (ex.: "git status" ->
        // git_status) vêm logo depois.
        let exato = consulta.to_lowercase();
        let unido = palavras.join("_");
        for item in &mut escolhidas {
            let id = item.0.id.to_lowercase();
            if id == exato {
                item.1 = u32::MAX;
            } else if id == unido {
                item.1 = u32::MAX - 1;
            }
        }
        escolhidas.sort_by(|a, b| b.1.cmp(&a.1).then(a.0.id.cmp(&b.0.id)));
        escolhidas
    };

    if lista.is_empty() {
        return (
            "Nenhuma tool encontrada. Tente outras palavras, menos filtros ou uma categoria mais ampla."
                .into(),
            false,
        );
    }
    let mais = lista.len() > limite;
    lista.truncate(limite);
    let mut linhas: Vec<String> = lista.iter().map(|(t, _)| linha_de_busca(t)).collect();
    if mais {
        linhas.push("(mais resultados: refine a busca ou aumente limit)".into());
    }
    (linhas.join("\n"), false)
}

/// Schema sem decoração: títulos, exemplos e additionalProperties booleano saem; descrições
/// são cortadas.
pub fn schema_enxuto(no: &Value) -> Value {
    match no {
        Value::Array(itens) => Value::Array(itens.iter().map(schema_enxuto).collect()),
        Value::Object(mapa) => {
            let mut saida = Map::new();
            for (chave, valor) in mapa {
                match chave.as_str() {
                    "$schema" | "$id" | "$comment" | "title" | "examples" => continue,
                    "additionalProperties" if valor.is_boolean() => continue,
                    "description" if valor.is_string() => {
                        let texto = valor.as_str().unwrap_or_default();
                        saida.insert(
                            chave.clone(),
                            Value::String(cortar(texto, DESCRICAO_PROPRIEDADE_ENXUTA)),
                        );
                    }
                    "properties" if valor.is_object() => {
                        let props: Map<String, Value> = valor
                            .as_object()
                            .into_iter()
                            .flatten()
                            .map(|(nome, prop)| (nome.clone(), schema_enxuto(prop)))
                            .collect();
                        saida.insert(chave.clone(), Value::Object(props));
                    }
                    _ => {
                        saida.insert(chave.clone(), schema_enxuto(valor));
                    }
                }
            }
            Value::Object(saida)
        }
        outro => outro.clone(),
    }
}

fn descrever_uma(tool: &ToolCatalogo, completo: bool) -> Value {
    let tool = com_definicao_exposta(tool);
    let mut saida = Map::new();
    saida.insert("id".into(), json!(tool.id));
    saida.insert("modulo".into(), json!(tool.modulo));
    saida.insert("kind".into(), json!(tool.kind));
    saida.insert("efeito".into(), json!(tool.efeito));
    if !tool.categoria.is_empty() {
        saida.insert("categoria".into(), json!(tool.categoria));
    }
    saida.insert("resumo".into(), json!(tool.resumo));
    saida.insert(
        "assinatura".into(),
        json!(assinatura(&tool.id, tool.schema.as_ref())),
    );
    let schema = tool
        .schema
        .clone()
        .unwrap_or_else(|| json!({"type": "object"}));
    if completo {
        if let Some(titulo) = &tool.titulo {
            saida.insert("titulo".into(), json!(titulo));
        }
        saida.insert("descricao".into(), json!(tool.descricao));
        saida.insert("schema".into(), schema);
    } else {
        if !tool.descricao.is_empty() && tool.descricao != tool.resumo {
            saida.insert(
                "descricao".into(),
                json!(cortar(&tool.descricao, DESCRICAO_ENXUTA)),
            );
        }
        saida.insert("schema".into(), schema_enxuto(&schema));
    }
    if let Some(substituta) = &tool.substituta {
        saida.insert("substituta".into(), json!(substituta));
    }
    saida.insert("exposicao".into(), json!(tool.exposicao));
    Value::Object(saida)
}

/// Responde o `tools_describe`. Devolve o texto (JSON) e se é erro.
pub fn descrever(catalogo: &Catalogo, args: &Value) -> (String, bool) {
    let unico = texto_arg(args, "id");
    let varios: Vec<String> = match args.get("ids") {
        None | Some(Value::Null) => Vec::new(),
        Some(Value::Array(itens)) => itens
            .iter()
            .filter_map(Value::as_str)
            .map(str::trim)
            .filter(|t| !t.is_empty())
            .map(str::to_string)
            .collect(),
        Some(_) => {
            return (
                "Argumentos inválidos: ids precisa ser uma lista de ids de tools.".into(),
                true,
            )
        }
    };
    let mut ids: Vec<String> = Vec::new();
    for id in unico.iter().chain(varios.iter()) {
        if !ids.contains(id) {
            ids.push(id.clone());
        }
    }
    if ids.is_empty() {
        return ("Argumentos inválidos: informe id ou ids.".into(), true);
    }
    if ids.len() > MAXIMO_IDS {
        return (
            format!("Argumentos inválidos: no máximo {MAXIMO_IDS} ids por chamada."),
            true,
        );
    }
    let completo = args.get("full").and_then(Value::as_bool) == Some(true);
    let descritas: Vec<Value> = ids
        .iter()
        .map(|id| match catalogo.obter(id) {
            Some(tool) => descrever_uma(tool, completo),
            None => json!({"id": id, "erro": "não encontrada (procure com search tools=true)"}),
        })
        .collect();
    let carga = if unico.is_some() && varios.is_empty() {
        descritas.into_iter().next().unwrap_or(Value::Null)
    } else {
        Value::Array(descritas)
    };
    (carga.to_string(), false)
}

#[cfg(test)]
mod testes {
    use super::*;

    fn tool(id: &str, modulo: &str, resumo: &str, categoria: &str, efeito: &str) -> ToolCatalogo {
        ToolCatalogo {
            id: id.into(),
            modulo: modulo.into(),
            titulo: None,
            resumo: resumo.into(),
            descricao: format!("{resumo}. Descrição longa."),
            categoria: categoria.into(),
            efeito: efeito.into(),
            exposicao: "indice".into(),
            kind: "tool".into(),
            schema: Some(json!({
                "type": "object",
                "properties": {
                    "repo": {"type": "string", "title": "Repo", "description": "Caminho do repositório"},
                    "limite": {"type": "integer", "default": 10},
                    "ramo": {"type": "string"}
                },
                "required": ["repo"],
                "additionalProperties": false
            })),
            substituta: None,
        }
    }

    fn catalogo() -> Catalogo {
        Catalogo::a_partir_de(vec![
            tool(
                "git_status",
                "ai-git-tools",
                "Status do repositório git",
                "git/leitura",
                "leitura",
            ),
            tool(
                "git_commit",
                "ai-git-tools",
                "Cria um commit",
                "git/escrita",
                "externo",
            ),
            tool(
                "app_notificar",
                "ai-ecosystem-notificacoes",
                "Exibe notificação nativa no app",
                "notificacoes",
                "leitura",
            ),
        ])
    }

    #[test]
    fn assinatura_poe_obrigatorios_primeiro_e_mostra_padrao() {
        let t = tool("x", "m", "r", "c", "leitura");
        assert_eq!(
            assinatura("x", t.schema.as_ref()),
            "x(repo*, limite=10, ramo?)"
        );
        assert_eq!(assinatura("y", None), "y()");
    }

    #[test]
    fn busca_por_texto_acha_e_ordena_pelo_id() {
        let (texto, erro) = buscar(&catalogo(), &json!({"q": "git status"}));
        assert!(!erro);
        let primeira = texto.lines().next().unwrap();
        assert!(primeira.starts_with("git_status(repo*"), "{texto}");
        assert!(primeira.ends_with("| Status do repositório git | leitura"));
        assert!(!texto.contains("app_notificar"));
    }

    #[test]
    fn busca_cai_para_qualquer_palavra_quando_todas_nao_casam() {
        let (texto, _) = buscar(&catalogo(), &json!({"q": "notificar inexistentezz"}));
        assert!(texto.starts_with("app_notificar("), "{texto}");
    }

    #[test]
    fn busca_filtra_por_modulo_categoria_e_efeito() {
        let (texto, _) = buscar(&catalogo(), &json!({"categoria": "git"}));
        assert_eq!(texto.lines().count(), 2, "{texto}");
        let (texto, _) = buscar(
            &catalogo(),
            &json!({"modulo": "ai-git-tools", "efeito": "externo"}),
        );
        assert!(texto.starts_with("git_commit("), "{texto}");
        assert_eq!(texto.lines().count(), 1);
    }

    #[test]
    fn busca_sem_resultado_e_limite() {
        let (texto, erro) = buscar(&catalogo(), &json!({"q": "zzzz"}));
        assert!(!erro);
        assert!(texto.starts_with("Nenhuma tool encontrada"));
        let (texto, _) = buscar(&catalogo(), &json!({"limit": 1}));
        assert!(texto.ends_with("(mais resultados: refine a busca ou aumente limit)"));
        let (_, erro) = buscar(&catalogo(), &json!({"limit": "x"}));
        assert!(erro);
    }

    #[test]
    fn palavras_que_formam_o_id_vem_primeiro() {
        let catalogo = Catalogo::a_partir_de(vec![
            tool(
                "git_pipeline_status",
                "ai-git-tools",
                "Status do pipeline",
                "git",
                "leitura",
            ),
            tool(
                "git_status",
                "ai-git-tools",
                "Estado da árvore",
                "git",
                "leitura",
            ),
        ]);
        let (texto, _) = buscar(&catalogo, &json!({"q": "git status"}));
        assert!(texto.starts_with("git_status("), "{texto}");
    }

    #[test]
    fn busca_por_id_exato_vem_primeiro() {
        let (texto, _) = buscar(&catalogo(), &json!({"q": "tools_find"}));
        assert!(texto.starts_with("tools_find("), "{texto}");
    }

    #[test]
    fn descreve_uma_e_varias() {
        let (texto, erro) = descrever(&catalogo(), &json!({"id": "git_status"}));
        assert!(!erro);
        let valor: Value = serde_json::from_str(&texto).unwrap();
        assert_eq!(valor["modulo"], "ai-git-tools");
        assert_eq!(valor["assinatura"], "git_status(repo*, limite=10, ramo?)");
        assert!(valor["schema"].get("additionalProperties").is_none());
        assert!(valor["schema"]["properties"]["repo"].get("title").is_none());

        let (texto, _) = descrever(
            &catalogo(),
            &json!({"ids": ["git_commit", "nao_existe"], "full": true}),
        );
        let valor: Value = serde_json::from_str(&texto).unwrap();
        assert_eq!(valor.as_array().unwrap().len(), 2);
        assert_eq!(valor[0]["schema"]["additionalProperties"], false);
        assert!(valor[1]["erro"].is_string());
    }

    #[test]
    fn descreve_valida_argumentos() {
        assert!(descrever(&catalogo(), &json!({})).1);
        assert!(descrever(&catalogo(), &json!({"ids": "x"})).1);
        let muitos: Vec<String> = (0..21).map(|i| format!("t{i}")).collect();
        assert!(descrever(&catalogo(), &json!({"ids": muitos})).1);
    }
}
