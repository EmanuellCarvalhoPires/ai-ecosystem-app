//! Teste de oráculo: compara o parser de notas e o resolvedor de links com um dump do
//! MetadataCache do Obsidian, gerado pelo script tests/oraculo/dump-metadatacache.js no cofre real.
//! Fica ignorado por padrão porque depende do cofre e do dump. O relatório com os exemplos de
//! diferença vai só para a pasta temporária (pode ter conteúdo de notas); no stdout saem só as
//! contagens.

use std::collections::BTreeMap;
use std::fmt::Write as _;
use std::path::{Path, PathBuf};
use std::time::UNIX_EPOCH;

use ai_ecosystem_index::links::ResolvedorLinks;
use ai_ecosystem_index::parser::{analisar_nota, LinkNota, MetadadosNota};
use serde_json::{Map, Value};

/// Comando que gera o dump (rodar no PowerShell com o Obsidian aberto no cofre).
const COMANDO_DUMP: &str = "obsidian eval vault=Cofre \"code=eval(window.require('fs').readFileSync('C:/Users/Pessoa/Documents/ai-ecosystem-app/crates/index/tests/oraculo/dump-metadatacache.js','utf8'))\"";

const CATEGORIAS: [&str; 9] = [
    "frontmatter",
    "tags",
    "links",
    "embeds",
    "links_frontmatter",
    "cabecalhos",
    "blocos",
    "resolvidos",
    "nao_resolvidos",
];

/// Máximo de exemplos guardados por categoria no relatório.
const MAX_EXEMPLOS: usize = 30;

#[derive(Default)]
struct Categoria {
    comparadas: usize,
    com_diferenca: usize,
    exemplos: Vec<String>,
}

impl Categoria {
    /// Conta a comparação e guarda o exemplo quando há diferença.
    fn comparar(&mut self, caminho: &str, esperado: Value, obtido: Value) {
        self.comparadas += 1;
        if esperado != obtido {
            self.com_diferenca += 1;
            if self.exemplos.len() < MAX_EXEMPLOS {
                self.exemplos.push(format!(
                    "  - {caminho}\n    esperado: {esperado}\n    obtido:   {obtido}"
                ));
            }
        }
    }
}

fn caminho_do_dump() -> PathBuf {
    std::env::var_os("AIE_ORACULO_DUMP")
        .map(PathBuf::from)
        .unwrap_or_else(|| {
            std::env::temp_dir()
                .join("ai-ecosystem-oraculo")
                .join("metadatacache.json")
        })
}

/// Valor canônico para comparar frontmatter: chaves em ordem, sem "position" no topo e números
/// como ponto flutuante (3 e 3.0 ficam iguais).
fn canonico(valor: &Value, topo: bool) -> Value {
    match valor {
        Value::Number(n) => n
            .as_f64()
            .and_then(serde_json::Number::from_f64)
            .map(Value::Number)
            .unwrap_or(Value::Null),
        Value::Array(itens) => Value::Array(itens.iter().map(|v| canonico(v, false)).collect()),
        Value::Object(mapa) => {
            let ordenado: BTreeMap<&String, Value> = mapa
                .iter()
                .filter(|(k, _)| !(topo && k.as_str() == "position"))
                .map(|(k, v)| (k, canonico(v, false)))
                .collect();
            let mut saida = Map::new();
            for (k, v) in ordenado {
                saida.insert(k.clone(), v);
            }
            Value::Object(saida)
        }
        outro => outro.clone(),
    }
}

/// Lista de (chave, linha) a partir dos itens do dump.
fn pares_dump(itens: Option<&Value>, chave: &str) -> Vec<(String, Option<u64>)> {
    itens
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .map(|i| {
            (
                i[chave].as_str().unwrap_or_default().to_string(),
                i["linha"].as_u64(),
            )
        })
        .collect()
}

fn pares_para_json(pares: &[(String, Option<u64>)]) -> Value {
    serde_json::to_value(pares).expect("pares em JSON")
}

fn ordenados(mut pares: Vec<(String, Option<u64>)>) -> Value {
    pares.sort();
    pares_para_json(&pares)
}

fn pares_links(links: &[LinkNota]) -> Vec<(String, Option<u64>)> {
    links
        .iter()
        .map(|l| (l.link.clone(), Some(l.linha as u64)))
        .collect()
}

/// Mapa caminho → vezes do dump (ausente vale mapa vazio).
fn mapa_dump(valor: Option<&Value>) -> Value {
    let mut saida = BTreeMap::new();
    if let Some(Value::Object(mapa)) = valor {
        for (k, v) in mapa {
            saida.insert(k.clone(), v.as_u64().unwrap_or_default());
        }
    }
    serde_json::to_value(saida).expect("mapa em JSON")
}

fn mapa_obtido(mapa: &BTreeMap<String, u32>) -> Value {
    let saida: BTreeMap<&String, u64> = mapa.iter().map(|(k, v)| (k, u64::from(*v))).collect();
    serde_json::to_value(saida).expect("mapa em JSON")
}

/// Texto da nota se ela não mudou depois do dump (mesmo mtime em ms e mesmo tamanho).
fn ler_se_igual(arquivo: &Path, nota: &Value) -> Option<String> {
    let dados = std::fs::metadata(arquivo).ok()?;
    let mtime = dados
        .modified()
        .ok()?
        .duration_since(UNIX_EPOCH)
        .ok()?
        .as_secs_f64()
        * 1000.0;
    let mtime_dump = nota["mtime"].as_f64()?;
    if (mtime - mtime_dump).abs() >= 1.0 || Some(dados.len()) != nota["tamanho"].as_u64() {
        return None;
    }
    let bytes = std::fs::read(arquivo).ok()?;
    Some(String::from_utf8_lossy(&bytes).into_owned())
}

/// Compara todas as categorias de uma nota.
fn comparar_nota(
    categorias: &mut BTreeMap<&'static str, Categoria>,
    caminho: &str,
    nota: &Value,
    meta: &MetadadosNota,
    resolvedor: &ResolvedorLinks,
    dump: &Value,
) {
    let mut cat = |nome: &'static str, esperado: Value, obtido: Value| {
        categorias
            .get_mut(nome)
            .expect("categoria conhecida")
            .comparar(caminho, esperado, obtido);
    };

    let fm_esperado = match &nota["frontmatter"] {
        Value::Null => Value::Null,
        v => canonico(v, true),
    };
    let fm_obtido = meta
        .frontmatter
        .as_ref()
        .map(|m| canonico(&Value::Object(m.clone()), true))
        .unwrap_or(Value::Null);
    cat("frontmatter", fm_esperado, fm_obtido);

    let tags_obtidas = meta
        .tags
        .iter()
        .map(|t| (t.tag.clone(), Some(t.linha as u64)))
        .collect();
    cat(
        "tags",
        ordenados(pares_dump(nota.get("tags"), "tag")),
        ordenados(tags_obtidas),
    );

    cat(
        "links",
        pares_para_json(&pares_dump(nota.get("links"), "link")),
        pares_para_json(&pares_links(&meta.links)),
    );
    cat(
        "embeds",
        pares_para_json(&pares_dump(nota.get("embeds"), "link")),
        pares_para_json(&pares_links(&meta.embeds)),
    );

    let lf_esperado = pares_dump(nota.get("links_frontmatter"), "link")
        .into_iter()
        .map(|(l, _)| (l, None))
        .collect();
    let lf_obtido = meta
        .links_frontmatter
        .iter()
        .map(|l| (l.link.clone(), None))
        .collect();
    cat(
        "links_frontmatter",
        ordenados(lf_esperado),
        ordenados(lf_obtido),
    );

    let cab_esperado: Vec<(u64, String, Option<u64>)> = nota["cabecalhos"]
        .as_array()
        .into_iter()
        .flatten()
        .map(|c| {
            (
                c["nivel"].as_u64().unwrap_or_default(),
                c["titulo"].as_str().unwrap_or_default().to_string(),
                c["linha"].as_u64(),
            )
        })
        .collect();
    let cab_obtido: Vec<(u64, String, Option<u64>)> = meta
        .cabecalhos
        .iter()
        .map(|c| (u64::from(c.nivel), c.titulo.clone(), Some(c.linha as u64)))
        .collect();
    cat(
        "cabecalhos",
        serde_json::to_value(cab_esperado).expect("JSON"),
        serde_json::to_value(cab_obtido).expect("JSON"),
    );

    let blocos_obtidos = meta
        .blocos
        .iter()
        .map(|b| (b.id.clone(), Some(b.linha as u64)))
        .collect();
    cat(
        "blocos",
        ordenados(pares_dump(nota.get("blocos"), "id")),
        ordenados(blocos_obtidos),
    );

    let (resolvidos, nao_resolvidos) = resolvedor.resolvidos(meta, caminho);
    cat(
        "resolvidos",
        mapa_dump(dump["resolvidos"].get(caminho)),
        mapa_obtido(&resolvidos),
    );
    cat(
        "nao_resolvidos",
        mapa_dump(dump["nao_resolvidos"].get(caminho)),
        mapa_obtido(&nao_resolvidos),
    );
}

#[test]
#[ignore]
fn parser_igual_ao_metadatacache() {
    let caminho_dump = caminho_do_dump();
    let Ok(bytes) = std::fs::read(&caminho_dump) else {
        panic!(
            "dump do MetadataCache não encontrado em {}. Gere-o com o Obsidian aberto no cofre:\n{COMANDO_DUMP}\n(ou aponte AIE_ORACULO_DUMP para o arquivo)",
            caminho_dump.display()
        );
    };
    let dump: Value = serde_json::from_slice(&bytes).expect("dump em JSON válido");
    let pasta_cofre = PathBuf::from(dump["pasta_cofre"].as_str().expect("pasta_cofre no dump"));
    let gerado_em = dump["gerado_em"].as_str().unwrap_or("?").to_string();
    let todos: Vec<String> = dump["todos_arquivos"]
        .as_array()
        .expect("todos_arquivos no dump")
        .iter()
        .filter_map(|v| v.as_str().map(str::to_string))
        .collect();
    let resolvedor = ResolvedorLinks::novo(todos);
    let arquivos = dump["arquivos"].as_object().expect("arquivos no dump");

    let mut categorias: BTreeMap<&'static str, Categoria> = CATEGORIAS
        .iter()
        .map(|c| (*c, Categoria::default()))
        .collect();
    let mut puladas = 0usize;
    let mut comparadas = 0usize;
    for (caminho, nota) in arquivos {
        let Some(texto) = ler_se_igual(&pasta_cofre.join(caminho), nota) else {
            puladas += 1;
            continue;
        };
        comparadas += 1;
        let meta = analisar_nota(&texto);
        comparar_nota(&mut categorias, caminho, nota, &meta, &resolvedor, &dump);
    }

    // Relatório completo só na pasta temporária.
    let mut relatorio = String::new();
    let _ = writeln!(
        relatorio,
        "Oráculo do MetadataCache. Dump gerado em {gerado_em}. Notas no dump: {}. Comparadas: {comparadas}. Puladas: {puladas}.\n",
        arquivos.len()
    );
    for (nome, c) in &categorias {
        let _ = writeln!(
            relatorio,
            "## {nome}: comparadas {}, com diferença {}",
            c.comparadas, c.com_diferenca
        );
        for e in &c.exemplos {
            let _ = writeln!(relatorio, "{e}");
        }
        let _ = writeln!(relatorio);
    }
    let pasta_relatorio = std::env::temp_dir().join("ai-ecosystem-oraculo");
    std::fs::create_dir_all(&pasta_relatorio).expect("pasta do relatório");
    let destino = pasta_relatorio.join("relatorio.txt");
    std::fs::write(&destino, relatorio).expect("gravar relatório");

    // No stdout, só contagens.
    println!(
        "dump de {gerado_em}: {} notas, {comparadas} comparadas, {puladas} puladas",
        arquivos.len()
    );
    println!(
        "{:<20} {:>10} {:>14} {:>10}",
        "categoria", "comparadas", "com diferenca", "limite"
    );
    let mut falhas = Vec::new();
    for (nome, c) in &categorias {
        let limite = (c.comparadas * 5).div_ceil(1000);
        println!(
            "{:<20} {:>10} {:>14} {:>10}",
            nome, c.comparadas, c.com_diferenca, limite
        );
        if c.com_diferenca > limite {
            falhas.push(format!("{nome} ({} > {limite})", c.com_diferenca));
        }
    }
    println!("relatório: {}", destino.display());
    assert!(
        comparadas > 1000,
        "só {comparadas} notas comparadas (o dump está velho? gere de novo)"
    );
    assert!(
        falhas.is_empty(),
        "categorias fora da tolerância de 0,5%: {}",
        falhas.join(", ")
    );
}
