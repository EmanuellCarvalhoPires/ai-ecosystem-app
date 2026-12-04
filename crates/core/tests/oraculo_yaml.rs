use ai_ecosystem_core::yaml::{de_json, emitir, para_json, parsear};
use serde::Deserialize;
use serde_json::Value as JsonValue;
use std::path::{Path, PathBuf};
use std::process::Command;
use tempfile::tempdir;

#[derive(Deserialize)]
struct CasoFixture {
    nome: String,
    valor: JsonValue,
}

#[derive(Deserialize)]
struct SaidaEmitirNode {
    nome: String,
    yaml: String,
}

#[derive(Deserialize)]
struct SaidaParsearNode {
    nome: String,
    valor: Option<JsonValue>,
    erro: Option<String>,
}

fn json_igual_como_f64(a: &JsonValue, b: &JsonValue) -> bool {
    match (a, b) {
        (JsonValue::Null, JsonValue::Null) => true,
        (JsonValue::Bool(x), JsonValue::Bool(y)) => x == y,
        (JsonValue::Number(x), JsonValue::Number(y)) => match (x.as_f64(), y.as_f64()) {
            (Some(fx), Some(fy)) => fx == fy,
            _ => x == y,
        },
        (JsonValue::String(x), JsonValue::String(y)) => x == y,
        (JsonValue::Array(xs), JsonValue::Array(ys)) => {
            xs.len() == ys.len()
                && xs
                    .iter()
                    .zip(ys.iter())
                    .all(|(x, y)| json_igual_como_f64(x, y))
        }
        (JsonValue::Object(mx), JsonValue::Object(my)) => {
            mx.len() == my.len()
                && mx
                    .iter()
                    .all(|(k, vx)| my.get(k).is_some_and(|vy| json_igual_como_f64(vx, vy)))
        }
        _ => false,
    }
}

fn caminho_script_oraculo() -> PathBuf {
    let manifest_dir = Path::new(env!("CARGO_MANIFEST_DIR"));
    let raiz = manifest_dir
        .parent()
        .and_then(|p| p.parent())
        .expect("raiz do workspace");
    let script = raiz.join("tests").join("oraculo-m7").join("yaml.mjs");
    assert!(script.exists(), "script {} deve existir", script.display());
    script
}

fn carregar_casos() -> (PathBuf, Vec<CasoFixture>) {
    let caminho = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/yaml-casos.json");
    let conteudo = std::fs::read_to_string(&caminho).expect("fixture yaml-casos.json deve existir");
    let casos: Vec<CasoFixture> =
        serde_json::from_str(&conteudo).expect("fixture yaml-casos.json deve ser JSON válido");
    (caminho, casos)
}

fn executar_node_oraculo(modo: &str, entrada: &Path, saida: &Path) {
    let script = caminho_script_oraculo();
    let plugin_dir = std::env::var("AIE_PLUGIN_KANBAN")
        .expect("defina a variável de ambiente AIE_PLUGIN_KANBAN");

    let output = Command::new("node")
        .arg(&script)
        .arg(modo)
        .arg(entrada)
        .arg(saida)
        .env("AIE_PLUGIN_KANBAN", plugin_dir)
        .output()
        .expect("comando node deve executar com sucesso");

    assert!(
        output.status.success(),
        "node oráculo falhou ({}): stdout={} stderr={}",
        output.status,
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );
}

#[test]
#[ignore = "precisa do Node e dos plugins TypeScript"]
fn oraculo_yaml_emitir() {
    let (caminho_casos, casos) = carregar_casos();
    let dir = tempdir().expect("tempdir");

    let saida_node_emitir = dir.path().join("node_emitido.json");
    executar_node_oraculo("emitir", &caminho_casos, &saida_node_emitir);
    let node_emitidos: Vec<SaidaEmitirNode> = serde_json::from_str(
        &std::fs::read_to_string(&saida_node_emitir).expect("ler node_emitido.json"),
    )
    .expect("JSON válido de node_emitido");

    let mut rust_emitidos = Vec::with_capacity(casos.len());
    let mut entrada_parsear_node = Vec::with_capacity(casos.len());
    for caso in &casos {
        let yaml_rust = emitir(&de_json(&caso.valor));
        entrada_parsear_node.push(serde_json::json!({
            "nome": caso.nome,
            "yaml": yaml_rust,
        }));
        rust_emitidos.push(yaml_rust);
    }

    let caminho_parsear_entrada = dir.path().join("rust_para_node.json");
    let caminho_parsear_saida = dir.path().join("node_parseado.json");
    std::fs::write(
        &caminho_parsear_entrada,
        serde_json::to_string_pretty(&entrada_parsear_node).unwrap(),
    )
    .expect("gravar rust_para_node.json");

    executar_node_oraculo("parsear", &caminho_parsear_entrada, &caminho_parsear_saida);
    let node_parseados: Vec<SaidaParsearNode> = serde_json::from_str(
        &std::fs::read_to_string(&caminho_parsear_saida).expect("ler node_parseado.json"),
    )
    .expect("JSON válido de node_parseado");

    let mut semanticamente_diferentes = 0usize;
    let mut bytes_diferentes = 0usize;

    for (i, caso) in casos.iter().enumerate() {
        let rust_yaml = &rust_emitidos[i];
        let node_emit = &node_emitidos[i];
        assert_eq!(node_emit.nome, caso.nome);
        let node_yaml = &node_emit.yaml;
        let parsed = &node_parseados[i];
        assert_eq!(parsed.nome, caso.nome);

        if let Some(erro) = &parsed.erro {
            semanticamente_diferentes += 1;
            println!(
                "[SEMANTICA ERRO PARSE NODE] {}: {} | rust_yaml={:?}",
                caso.nome, erro, rust_yaml
            );
        } else {
            let val_node = parsed.valor.as_ref().unwrap_or(&JsonValue::Null);
            if !json_igual_como_f64(&caso.valor, val_node) {
                semanticamente_diferentes += 1;
                println!(
                    "[SEMANTICA DIFERENTE] {}: esperado={} | obtido_node={} | rust_yaml={:?}",
                    caso.nome, caso.valor, val_node, rust_yaml
                );
            }
        }

        if rust_yaml != node_yaml {
            bytes_diferentes += 1;
            println!(
                "[BYTES DIFERENTE] {}:\n  RUST: {:?}\n  NODE: {:?}",
                caso.nome, rust_yaml, node_yaml
            );
        }
    }

    println!(
        "oraculo_yaml_emitir: total={} semanticamente_diferentes={} bytes_diferentes={}",
        casos.len(),
        semanticamente_diferentes,
        bytes_diferentes
    );
    assert_eq!(
        semanticamente_diferentes, 0,
        "há {} casos com diferença semântica na emissão",
        semanticamente_diferentes
    );
}

#[test]
#[ignore = "precisa do Node e dos plugins TypeScript"]
fn oraculo_yaml_parsear() {
    let (caminho_casos, casos) = carregar_casos();
    let dir = tempdir().expect("tempdir");

    let caminho_emitido = dir.path().join("node_emitido.json");
    executar_node_oraculo("emitir", &caminho_casos, &caminho_emitido);

    let caminho_parseado = dir.path().join("node_parseado.json");
    executar_node_oraculo("parsear", &caminho_emitido, &caminho_parseado);

    let node_emitidos: Vec<SaidaEmitirNode> = serde_json::from_str(
        &std::fs::read_to_string(&caminho_emitido).expect("ler node_emitido.json"),
    )
    .expect("JSON válido de node_emitido");
    let node_parseados: Vec<SaidaParsearNode> = serde_json::from_str(
        &std::fs::read_to_string(&caminho_parseado).expect("ler node_parseado.json"),
    )
    .expect("JSON válido de node_parseado");

    let mut diferencas = 0usize;
    for (i, caso) in casos.iter().enumerate() {
        assert_eq!(node_emitidos[i].nome, caso.nome);
        let yaml_node = &node_emitidos[i].yaml;
        let parsed_node = &node_parseados[i];
        assert_eq!(parsed_node.nome, caso.nome);
        if let Some(erro) = &parsed_node.erro {
            diferencas += 1;
            println!("[PARSE NODE ERRO] {}: {}", caso.nome, erro);
            continue;
        }
        let val_node = parsed_node.valor.as_ref().unwrap_or(&JsonValue::Null);
        match parsear(yaml_node) {
            Ok(yaml_val) => {
                let val_rust = para_json(&yaml_val);
                if !json_igual_como_f64(&val_rust, val_node) {
                    diferencas += 1;
                    println!(
                        "[PARSE DIFERENTE] {}: rust={} | node={} | yaml={:?}",
                        caso.nome, val_rust, val_node, yaml_node
                    );
                }
            }
            Err(erro) => {
                diferencas += 1;
                println!(
                    "[PARSE RUST ERRO] {}: {} | yaml={:?}",
                    caso.nome, erro, yaml_node
                );
            }
        }
    }

    println!(
        "oraculo_yaml_parsear: total={} diferencas={}",
        casos.len(),
        diferencas
    );
    assert_eq!(
        diferencas, 0,
        "há {} casos em que parsear(Rust) diferiu do parse(Node)",
        diferencas
    );
}
