//! Contrato das tools: normalização de argumentos e paginação de respostas.

use std::collections::HashMap;
use std::time::{Duration, Instant};

use serde_json::{json, Map, Number, Value};

/// Grupos de nomes de parâmetro que significam a mesma coisa.
const SINONIMOS: &[&[&str]] = &[
    &["caminho", "path", "arquivo", "file"],
    &["repo", "repositorio", "projeto", "cwd", "dir", "diretorio"],
    &["numero", "pr", "pr_number", "number", "id_pr"],
    &["mensagem", "message", "msg"],
    &["origem", "source", "head", "source_branch"],
    &["destino", "base", "target", "target_branch"],
    &["limite", "limit", "max", "maximo"],
    &["timeout_segundos", "timeout", "tempo_limite"],
    &["stage", "staged"],
    &["consulta", "query", "q"],
    &["titulo", "title"],
    &["descricao", "description", "desc"],
    &["texto", "conteudo", "content"],
];

/// Limite mínimo de caracteres por página.
const LIMITE_MINIMO_PAGINA: usize = 1000;

/// Argumentos normalizados e a lista dos nomes que foram trocados (original, novo).
#[derive(Debug, Clone, PartialEq)]
pub struct ResultadoNormalizacao {
    pub args: Value,
    pub renomeados: Vec<(String, String)>,
}

/// Dobra as barras invertidas soltas de um JSON escrito com caminhos do Windows.
/// "\\" seguido de "\\" ou de aspas é copiado como par; qualquer outra "\\" vira "\\\\".
pub fn consertar_barras(texto: &str) -> String {
    let caracteres: Vec<char> = texto.chars().collect();
    let mut saida = String::with_capacity(texto.len() + 8);
    let mut i = 0;
    while i < caracteres.len() {
        let c = caracteres[i];
        if c == '\\' {
            match caracteres.get(i + 1) {
                Some('\\') | Some('"') => {
                    saida.push(c);
                    saida.push(caracteres[i + 1]);
                    i += 2;
                }
                _ => {
                    saida.push_str("\\\\");
                    i += 1;
                }
            }
        } else {
            saida.push(c);
            i += 1;
        }
    }
    saida
}

/// Forma comparável de um nome de parâmetro: minúsculas e "-" vira "_".
fn forma_comparavel(nome: &str) -> String {
    nome.to_lowercase().replace('-', "_")
}

/// Acha a propriedade do schema que corresponde à chave informada, se houver.
fn propriedade_equivalente(chave: &str, propriedades: &Map<String, Value>) -> Option<String> {
    let comparavel = forma_comparavel(chave);
    if let Some(p) = propriedades.keys().find(|p| p.to_lowercase() == comparavel) {
        return Some(p.clone());
    }
    let grupo = SINONIMOS
        .iter()
        .find(|g| g.contains(&comparavel.as_str()))?;
    grupo
        .iter()
        .find(|membro| propriedades.contains_key(**membro))
        .map(|membro| (*membro).to_string())
}

/// Converte o valor para o tipo pedido pelo schema, quando a conversão é segura.
fn converter_tipo(valor: Value, tipo: &str) -> Value {
    match (tipo, &valor) {
        ("boolean", Value::String(s)) => {
            if s.eq_ignore_ascii_case("true") {
                Value::Bool(true)
            } else if s.eq_ignore_ascii_case("false") {
                Value::Bool(false)
            } else {
                valor
            }
        }
        ("integer", Value::String(s)) => match s.trim().parse::<i64>() {
            Ok(n) => Value::Number(Number::from(n)),
            Err(_) => valor,
        },
        ("number", Value::String(s)) => {
            match s.trim().parse::<f64>().ok().and_then(Number::from_f64) {
                Some(n) => Value::Number(n),
                None => valor,
            }
        }
        ("array", Value::String(_)) => Value::Array(vec![valor]),
        _ => valor,
    }
}

/// Normaliza os argumentos de uma chamada de tool: texto vira objeto, nomes parecidos viram os do
/// schema e valores de texto viram o tipo pedido.
pub fn normalizar_args(
    args: Option<Value>,
    schema: Option<&Value>,
) -> Result<ResultadoNormalizacao, String> {
    let bruto = match args {
        None | Some(Value::Null) => Value::Object(Map::new()),
        Some(Value::String(s)) => match serde_json::from_str::<Value>(&s) {
            Ok(v) => v,
            Err(_) => serde_json::from_str::<Value>(&consertar_barras(&s)).map_err(|erro| {
                format!(
                    "Os argumentos não são um JSON válido ({erro}). Envie os argumentos como objeto JSON."
                )
            })?,
        },
        Some(outro) => outro,
    };
    let objeto = match bruto {
        Value::Object(mapa) => mapa,
        _ => return Err("Os argumentos precisam ser um objeto JSON.".to_string()),
    };

    let propriedades = schema
        .and_then(|s| s.get("properties"))
        .and_then(|p| p.as_object());
    let Some(propriedades) = propriedades else {
        return Ok(ResultadoNormalizacao {
            args: Value::Object(objeto),
            renomeados: Vec::new(),
        });
    };

    let mut renomeados = Vec::new();
    let mut novo = Map::new();
    for (chave, valor) in &objeto {
        if propriedades.contains_key(chave) {
            novo.insert(chave.clone(), valor.clone());
            continue;
        }
        let destino = propriedade_equivalente(chave, propriedades)
            .filter(|p| !objeto.contains_key(p) && !novo.contains_key(p));
        match destino {
            Some(p) => {
                novo.insert(p.clone(), valor.clone());
                renomeados.push((chave.clone(), p));
            }
            None => {
                novo.insert(chave.clone(), valor.clone());
            }
        }
    }

    for (chave, valor) in novo.iter_mut() {
        let tipo = propriedades
            .get(chave)
            .and_then(|p| p.get("type"))
            .and_then(|t| t.as_str());
        if let Some(tipo) = tipo {
            let atual = std::mem::take(valor);
            *valor = converter_tipo(atual, tipo);
        }
    }

    Ok(ResultadoNormalizacao {
        args: Value::Object(novo),
        renomeados,
    })
}

/// Remove "_pagina" dos argumentos e devolve o número pedido (1 se ausente).
pub fn extrair_pagina(args: &mut Value) -> Result<usize, String> {
    let Some(objeto) = args.as_object_mut() else {
        return Ok(1);
    };
    let Some(valor) = objeto.remove("_pagina") else {
        return Ok(1);
    };
    let numero = match &valor {
        Value::Number(n) => n.as_u64().map(|n| n as usize),
        Value::String(s) => s.trim().parse::<usize>().ok(),
        _ => None,
    };
    match numero {
        Some(n) if n >= 1 => Ok(n),
        _ => Err("\"_pagina\" precisa ser um número a partir de 1.".to_string()),
    }
}

/// Corta o texto em páginas de até `limite` caracteres (mínimo de 1000), sem partir caracteres.
pub fn dividir_em_paginas(texto: &str, limite: usize) -> Vec<String> {
    let limite = limite.max(LIMITE_MINIMO_PAGINA);
    if texto.is_empty() {
        return vec![String::new()];
    }
    let mut paginas = Vec::new();
    let mut inicio = 0;
    let mut contados = 0;
    for (posicao, _) in texto.char_indices() {
        if contados == limite {
            paginas.push(texto[inicio..posicao].to_string());
            inicio = posicao;
            contados = 0;
        }
        contados += 1;
    }
    paginas.push(texto[inicio..].to_string());
    paginas
}

/// Aviso colocado no fim de cada página de uma resposta cortada.
pub fn aviso_de_pagina(pagina: usize, total: usize, limite: usize) -> String {
    if pagina < total {
        format!(
            "\n\n[Resposta cortada: página {pagina} de {total}, até {limite} caracteres por página. Para a próxima, chame de novo a mesma tool com os mesmos argumentos e \"_pagina\": {}.]",
            pagina + 1
        )
    } else {
        format!("\n\n[Página {total} de {total}: fim da resposta.]")
    }
}

/// Cópia do valor com as chaves de todos os objetos ordenadas.
pub fn canonico(valor: &Value) -> Value {
    match valor {
        Value::Object(mapa) => {
            let mut chaves: Vec<&String> = mapa.keys().collect();
            chaves.sort();
            let mut novo = Map::new();
            for chave in chaves {
                novo.insert(chave.clone(), canonico(&mapa[chave]));
            }
            Value::Object(novo)
        }
        Value::Array(itens) => Value::Array(itens.iter().map(canonico).collect()),
        outro => outro.clone(),
    }
}

/// Chave do cache de páginas: sessão, tool e argumentos em forma canônica.
pub fn chave_de_cache(sessao: &str, tool: &str, args: &Value) -> String {
    let texto = serde_json::to_string(&canonico(args)).unwrap_or_default();
    format!("{sessao}|{tool}|{texto}")
}

/// Cache em memória das páginas de respostas grandes, com validade e tamanho máximo.
pub struct CachePaginas {
    entradas: HashMap<String, (Instant, Vec<String>)>,
    ttl: Duration,
    maximo: usize,
}

impl CachePaginas {
    pub fn novo(ttl: Duration, maximo: usize) -> Self {
        Self {
            entradas: HashMap::new(),
            ttl,
            maximo,
        }
    }

    fn remover_vencidas(&mut self) {
        let ttl = self.ttl;
        self.entradas
            .retain(|_, (criada, _)| criada.elapsed() <= ttl);
    }

    /// Guarda as páginas sob a chave; descarta as vencidas e, se passar do máximo, a mais antiga.
    pub fn guardar(&mut self, chave: String, paginas: Vec<String>) {
        self.remover_vencidas();
        self.entradas.insert(chave, (Instant::now(), paginas));
        while self.entradas.len() > self.maximo {
            let mais_antiga = self
                .entradas
                .iter()
                .min_by_key(|(_, (criada, _))| *criada)
                .map(|(chave, _)| chave.clone());
            match mais_antiga {
                Some(chave) => {
                    self.entradas.remove(&chave);
                }
                None => break,
            }
        }
    }

    /// Devolve o texto da página (a partir de 1) e o total de páginas.
    /// Página fora do intervalo devolve texto vazio. None se a entrada não existe ou venceu.
    pub fn pagina(&mut self, chave: &str, numero: usize) -> Option<(String, usize)> {
        let vencida = self
            .entradas
            .get(chave)
            .is_some_and(|(criada, _)| criada.elapsed() > self.ttl);
        if vencida {
            self.entradas.remove(chave);
            return None;
        }
        let (_, paginas) = self.entradas.get(chave)?;
        let total = paginas.len();
        let texto = numero
            .checked_sub(1)
            .and_then(|i| paginas.get(i))
            .cloned()
            .unwrap_or_default();
        Some((texto, total))
    }
}

/// Junta com "\n" o texto dos itens do tipo "text" de um resultado de tool.
pub fn texto_do_resultado(resultado: &Value) -> String {
    resultado
        .get("content")
        .and_then(|c| c.as_array())
        .map(|itens| {
            itens
                .iter()
                .filter(|item| item.get("type").and_then(|t| t.as_str()) == Some("text"))
                .filter_map(|item| item.get("text").and_then(|t| t.as_str()))
                .collect::<Vec<_>>()
                .join("\n")
        })
        .unwrap_or_default()
}

/// Monta um resultado de tool com um único item de texto.
pub fn resultado_texto(texto: String, erro: bool) -> Value {
    json!({"content": [{"type": "text", "text": texto}], "isError": erro})
}

#[cfg(test)]
mod testes {
    use super::*;

    fn schema_caminho() -> Value {
        json!({"properties": {"caminho": {"type": "string"}}})
    }

    #[test]
    fn path_vira_caminho() {
        let r = normalizar_args(Some(json!({"path": "C:/a"})), Some(&schema_caminho())).unwrap();
        assert_eq!(r.args, json!({"caminho": "C:/a"}));
        assert_eq!(
            r.renomeados,
            vec![("path".to_string(), "caminho".to_string())]
        );
    }

    #[test]
    fn chave_em_maiusculas_vira_caminho() {
        let r = normalizar_args(Some(json!({"Caminho": "x"})), Some(&schema_caminho())).unwrap();
        assert_eq!(r.args, json!({"caminho": "x"}));
    }

    #[test]
    fn content_vira_texto() {
        let schema = json!({"properties": {
            "caminho": {"type": "string"},
            "texto": {"type": "string"}
        }});
        let r =
            normalizar_args(Some(json!({"path": "a.md", "content": "x"})), Some(&schema)).unwrap();
        assert_eq!(r.args, json!({"caminho": "a.md", "texto": "x"}));
    }

    #[test]
    fn nao_sobrescreve_caminho_existente() {
        let r = normalizar_args(
            Some(json!({"caminho": "a", "path": "b"})),
            Some(&schema_caminho()),
        )
        .unwrap();
        assert_eq!(r.args, json!({"caminho": "a", "path": "b"}));
        assert!(r.renomeados.is_empty());
    }

    #[test]
    fn barras_simples_sao_consertadas() {
        let texto = r#"{"caminho":"C:\Users\novo"}"#;
        assert_eq!(consertar_barras(texto), r#"{"caminho":"C:\\Users\\novo"}"#);
        let r = normalizar_args(Some(Value::String(texto.to_string())), None).unwrap();
        assert_eq!(r.args, json!({"caminho": "C:\\Users\\novo"}));
    }

    #[test]
    fn json_lixo_da_erro() {
        let erro = normalizar_args(Some(Value::String("{lixo".to_string())), None).unwrap_err();
        assert!(erro.contains("não são um JSON válido"));
    }

    #[test]
    fn array_no_lugar_de_objeto_da_erro() {
        let erro = normalizar_args(Some(json!([1, 2])), None).unwrap_err();
        assert_eq!(erro, "Os argumentos precisam ser um objeto JSON.");
    }

    #[test]
    fn converte_tipos_pelo_schema() {
        let schema = json!({"properties": {
            "n": {"type": "integer"},
            "f": {"type": "boolean"},
            "l": {"type": "array"},
            "x": {"type": "number"}
        }});
        let r = normalizar_args(
            Some(json!({"n": "5", "f": "TRUE", "l": "x", "x": "1.5"})),
            Some(&schema),
        )
        .unwrap();
        assert_eq!(r.args, json!({"n": 5, "f": true, "l": ["x"], "x": 1.5}));
    }

    #[test]
    fn none_vira_objeto_vazio() {
        let r = normalizar_args(None, None).unwrap();
        assert_eq!(r.args, json!({}));
    }

    #[test]
    fn extrair_pagina_aceita_numero_e_texto() {
        let mut a = json!({"_pagina": 2, "x": 1});
        assert_eq!(extrair_pagina(&mut a), Ok(2));
        assert_eq!(a, json!({"x": 1}));
        assert_eq!(extrair_pagina(&mut json!({"_pagina": "3"})), Ok(3));
        assert!(extrair_pagina(&mut json!({"_pagina": 0})).is_err());
        assert!(extrair_pagina(&mut json!({"_pagina": "x"})).is_err());
        assert_eq!(extrair_pagina(&mut json!({})), Ok(1));
    }

    #[test]
    fn divide_em_tres_paginas() {
        let texto = "a".repeat(100_000);
        let paginas = dividir_em_paginas(&texto, 40_000);
        let tamanhos: Vec<usize> = paginas.iter().map(|p| p.chars().count()).collect();
        assert_eq!(tamanhos, vec![40_000, 40_000, 20_000]);
    }

    #[test]
    fn nunca_corta_no_meio_de_caractere() {
        let texto = "çã".repeat(1500);
        let paginas = dividir_em_paginas(&texto, 1001);
        assert_eq!(paginas.concat(), texto);
        assert!(paginas.iter().all(|p| p.chars().count() <= 1001));
    }

    #[test]
    fn limite_pequeno_vira_mil() {
        let paginas = dividir_em_paginas(&"a".repeat(2500), 10);
        let tamanhos: Vec<usize> = paginas.iter().map(|p| p.len()).collect();
        assert_eq!(tamanhos, vec![1000, 1000, 500]);
        assert_eq!(dividir_em_paginas("", 10), vec![String::new()]);
    }

    #[test]
    fn canonico_ordena_chaves_aninhadas() {
        let valor = json!({"b": {"z": 1, "a": 2}, "a": [{"y": 1, "x": 2}]});
        let texto = serde_json::to_string(&canonico(&valor)).unwrap();
        assert_eq!(texto, r#"{"a":[{"x":2,"y":1}],"b":{"a":2,"z":1}}"#);
        assert_eq!(chave_de_cache("s", "t", &valor), format!("s|t|{texto}"));
    }

    #[test]
    fn cache_devolve_pagina_e_total() {
        let mut cache = CachePaginas::novo(Duration::from_secs(60), 10);
        cache.guardar("k".into(), vec!["p1".into(), "p2".into()]);
        assert_eq!(cache.pagina("k", 2), Some(("p2".to_string(), 2)));
        assert_eq!(cache.pagina("k", 9), Some((String::new(), 2)));
        assert_eq!(cache.pagina("outra", 1), None);
    }

    #[test]
    fn cache_vence_depois_do_ttl() {
        let mut cache = CachePaginas::novo(Duration::from_millis(50), 10);
        cache.guardar("k".into(), vec!["p".into()]);
        std::thread::sleep(Duration::from_millis(80));
        assert_eq!(cache.pagina("k", 1), None);
    }

    #[test]
    fn cache_descarta_a_mais_antiga() {
        let mut cache = CachePaginas::novo(Duration::from_secs(60), 2);
        cache.guardar("a".into(), vec!["1".into()]);
        std::thread::sleep(Duration::from_millis(5));
        cache.guardar("b".into(), vec!["2".into()]);
        std::thread::sleep(Duration::from_millis(5));
        cache.guardar("c".into(), vec!["3".into()]);
        assert_eq!(cache.pagina("a", 1), None);
        assert!(cache.pagina("b", 1).is_some());
        assert!(cache.pagina("c", 1).is_some());
    }

    #[test]
    fn aviso_da_ultima_pagina_diz_fim() {
        assert!(aviso_de_pagina(3, 3, 40_000).contains("fim da resposta"));
        let aviso = aviso_de_pagina(1, 3, 40_000);
        assert!(aviso.contains("\"_pagina\": 2"));
    }

    #[test]
    fn texto_e_resultado_de_tool() {
        let r = resultado_texto("oi".to_string(), false);
        assert_eq!(texto_do_resultado(&r), "oi");
        let varios = json!({"content": [
            {"type": "text", "text": "a"},
            {"type": "image", "data": "x"},
            {"type": "text", "text": "b"}
        ]});
        assert_eq!(texto_do_resultado(&varios), "a\nb");
    }
}
