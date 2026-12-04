use std::collections::BTreeSet;
use std::path::{Path, PathBuf};
use std::process::Command;

use ai_ecosystem_core::yaml;
use ai_ecosystem_index::links::ResolvedorLinks;
use ai_ecosystem_kanban::quadro::{analisar_quadro, serializar_quadro};
use ai_ecosystem_kanban::ticket::{analisar_ticket, serializar_ticket, Agora};
use serde::Deserialize;
use serde_json::Value;
use tempfile::tempdir;

#[derive(Deserialize)]
struct SaidaParseNode {
    caminho: String,
    resultado: Value,
}

#[derive(Deserialize)]
struct SaidaSerializarNode {
    caminho: String,
    texto: String,
}

fn caminho_script_oraculo() -> PathBuf {
    let manifest_dir = Path::new(env!("CARGO_MANIFEST_DIR"));
    let raiz = manifest_dir
        .parent()
        .and_then(|p| p.parent())
        .expect("raiz do workspace");
    let script = raiz
        .join("tests")
        .join("oraculo-m7")
        .join("kanban-formato.mjs");
    assert!(script.exists(), "script {} deve existir", script.display());
    script
}

fn executar_node_oraculo(modo: &str, entrada: &Path, saida: &Path, agora_iso: &str) {
    let script = caminho_script_oraculo();
    let plugin_dir = std::env::var("AIE_PLUGIN_KANBAN")
        .expect("defina a variável de ambiente AIE_PLUGIN_KANBAN");

    let output = Command::new("node")
        .arg(&script)
        .arg(modo)
        .arg(entrada)
        .arg(saida)
        .env("AIE_PLUGIN_KANBAN", plugin_dir)
        .env("AIE_AGORA_ISO", agora_iso)
        .output()
        .expect("comando node deve executar com sucesso");

    assert!(
        output.status.success(),
        "node oráculo ({modo}) falhou ({}): stdout={} stderr={}",
        output.status,
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );
}

fn coletar_markdowns(raiz: &Path, atual: &Path, saida: &mut Vec<String>) {
    let Ok(entradas) = std::fs::read_dir(atual) else {
        return;
    };
    for entrada in entradas.flatten() {
        let caminho = entrada.path();
        let nome = entrada.file_name();
        let nome_str = nome.to_string_lossy();
        if nome_str.starts_with('.') {
            continue;
        }
        let Ok(tipo) = entrada.file_type() else {
            continue;
        };
        if tipo.is_dir() {
            coletar_markdowns(raiz, &caminho, saida);
        } else if tipo.is_file() && nome_str.to_ascii_lowercase().ends_with(".md") {
            if let Ok(rel) = caminho.strip_prefix(raiz) {
                let rel_norm = rel.to_string_lossy().replace('\\', "/");
                saida.push(rel_norm);
            }
        }
    }
}

fn eh_quadro_por_frontmatter(conteudo: &str) -> bool {
    let (Some(fm_texto), _) = yaml::separar_frontmatter(conteudo) else {
        return false;
    };
    let Ok(yaml_val) = yaml::parsear(&fm_texto) else {
        return false;
    };
    let Value::Object(mapa) = yaml::para_json(&yaml_val) else {
        return false;
    };
    mapa.contains_key("kanban-plugin")
}

fn json_igual_como_f64(a: &Value, b: &Value) -> bool {
    match (a, b) {
        (Value::Null, Value::Null) => true,
        (Value::Bool(x), Value::Bool(y)) => x == y,
        (Value::Number(x), Value::Number(y)) => match (x.as_f64(), y.as_f64()) {
            (Some(fx), Some(fy)) => fx == fy,
            _ => x == y,
        },
        (Value::String(x), Value::String(y)) => x == y,
        (Value::Array(xs), Value::Array(ys)) => {
            xs.len() == ys.len()
                && xs
                    .iter()
                    .zip(ys.iter())
                    .all(|(x, y)| json_igual_como_f64(x, y))
        }
        (Value::Object(mx), Value::Object(my)) => {
            mx.len() == my.len()
                && mx
                    .iter()
                    .all(|(k, vx)| my.get(k).is_some_and(|vy| json_igual_como_f64(vx, vy)))
        }
        _ => false,
    }
}

fn normalizar_ticket_json(mut val: Value, comentarios_sem_data: &[usize]) -> Value {
    if let Some(obj) = val.as_object_mut() {
        for secao in ["checklists", "comments", "activity"] {
            if let Some(Value::Array(itens)) = obj.get_mut(secao) {
                for item in itens {
                    if let Some(item_obj) = item.as_object_mut() {
                        item_obj.shift_remove("id");
                    }
                }
            }
        }
        if let Some(Value::Array(comentarios)) = obj.get_mut("comments") {
            for &idx in comentarios_sem_data {
                if let Some(Value::Object(c_obj)) = comentarios.get_mut(idx) {
                    c_obj.shift_remove("timestamp");
                }
            }
        }
    }
    val
}

fn indices_comentarios_sem_data(conteudo: &str, caminho: &str) -> Vec<usize> {
    let a1 = Agora::fixa("2026-11-15T12:00:00.000Z", 1, "__TS_SENTINEL_1__");
    let a2 = Agora::fixa("2026-11-15T12:00:00.000Z", 1, "__TS_SENTINEL_2__");
    let t1 = analisar_ticket(conteudo, caminho, &a1);
    let t2 = analisar_ticket(conteudo, caminho, &a2);
    t1.comments
        .iter()
        .zip(t2.comments.iter())
        .enumerate()
        .filter_map(|(i, (c1, c2))| (c1.timestamp != c2.timestamp).then_some(i))
        .collect()
}

fn classificar_dif_bytes(rust_texto: &str, node_texto: &str) -> &'static str {
    let (fm_r, corpo_r) = yaml::separar_frontmatter(rust_texto);
    let (fm_n, corpo_n) = yaml::separar_frontmatter(node_texto);
    let fm_difere = fm_r != fm_n;
    let corpo_difere = corpo_r != corpo_n;
    match (fm_difere, corpo_difere) {
        (true, false) => "frontmatter_yaml",
        (false, true) => "corpo_markdown",
        (true, true) => "frontmatter_e_corpo",
        (false, false) => "delimitador_ou_outro",
    }
}

#[test]
#[ignore = "precisa do Node e dos plugins TypeScript"]
fn oraculo_parsers_cofre_real() {
    let raiz_cofre = PathBuf::from(
        std::env::var("AIE_COFRE_REAL").expect("defina a variável de ambiente AIE_COFRE_REAL"),
    );
    assert!(
        raiz_cofre.exists(),
        "cofre real {} deve existir",
        raiz_cofre.display()
    );

    let mut todos_md = Vec::new();
    coletar_markdowns(&raiz_cofre, &raiz_cofre, &mut todos_md);
    todos_md.sort();

    let resolvedor = ResolvedorLinks::novo(todos_md.iter().cloned());

    let mut quadros: Vec<(String, String)> = Vec::new();
    let mut caminhos_tickets: BTreeSet<String> = BTreeSet::new();

    for rel in &todos_md {
        let caminho_abs = raiz_cofre.join(rel.replace('/', std::path::MAIN_SEPARATOR_STR));
        let Ok(conteudo) = std::fs::read_to_string(&caminho_abs) else {
            continue;
        };
        if !eh_quadro_por_frontmatter(&conteudo) {
            continue;
        }
        let parsed = analisar_quadro(&conteudo, rel);
        for col in &parsed.columns {
            for card in &col.cards {
                if card.is_ticket {
                    if let Some(ref np) = card.note_path {
                        if let Some(dest) = resolvedor.resolver(np, rel) {
                            if dest.to_ascii_lowercase().ends_with(".md") {
                                caminhos_tickets.insert(dest);
                            }
                        }
                    }
                }
            }
        }
        for card in &parsed.archived {
            if card.is_ticket {
                if let Some(ref np) = card.note_path {
                    if let Some(dest) = resolvedor.resolver(np, rel) {
                        if dest.to_ascii_lowercase().ends_with(".md") {
                            caminhos_tickets.insert(dest);
                        }
                    }
                }
            }
        }
        quadros.push((rel.clone(), conteudo));
    }

    let mut tickets: Vec<(String, String)> = Vec::new();
    for rel in &caminhos_tickets {
        let caminho_abs = raiz_cofre.join(rel.replace('/', std::path::MAIN_SEPARATOR_STR));
        if let Ok(conteudo) = std::fs::read_to_string(&caminho_abs) {
            tickets.push((rel.clone(), conteudo));
        }
    }

    let agora_iso = "2026-11-15T12:00:00.000Z";
    let dt_utc = chrono::DateTime::parse_from_rfc3339(agora_iso)
        .expect("ISO válido")
        .with_timezone(&chrono::Utc);
    let dt_local = dt_utc.with_timezone(&chrono::Local);
    let agora = Agora::fixa(
        agora_iso,
        u128::try_from(dt_utc.timestamp_millis()).expect("ms não negativo"),
        &dt_local.format("%d/%m/%Y, %H:%M:%S").to_string(),
    );

    let dir = tempdir().expect("tempdir");

    let entrada_quadros_path = dir.path().join("entrada_quadros.json");
    let entrada_quadros: Vec<Value> = quadros
        .iter()
        .map(|(c, txt)| serde_json::json!({ "caminho": c, "conteudo": txt }))
        .collect();
    std::fs::write(
        &entrada_quadros_path,
        serde_json::to_string(&entrada_quadros).unwrap(),
    )
    .expect("gravar entrada_quadros.json");

    let entrada_tickets_path = dir.path().join("entrada_tickets.json");
    let entrada_tickets: Vec<Value> = tickets
        .iter()
        .map(|(c, txt)| serde_json::json!({ "caminho": c, "conteudo": txt }))
        .collect();
    std::fs::write(
        &entrada_tickets_path,
        serde_json::to_string(&entrada_tickets).unwrap(),
    )
    .expect("gravar entrada_tickets.json");

    let out_pq = dir.path().join("parse_quadros.json");
    let out_pt = dir.path().join("parse_tickets.json");
    let out_sq = dir.path().join("serializar_quadros.json");
    let out_st = dir.path().join("serializar_tickets.json");

    executar_node_oraculo("parse-quadro", &entrada_quadros_path, &out_pq, agora_iso);
    executar_node_oraculo("parse-ticket", &entrada_tickets_path, &out_pt, agora_iso);
    executar_node_oraculo(
        "serializar-quadro",
        &entrada_quadros_path,
        &out_sq,
        agora_iso,
    );
    executar_node_oraculo(
        "serializar-ticket",
        &entrada_tickets_path,
        &out_st,
        agora_iso,
    );

    let node_pq: Vec<SaidaParseNode> =
        serde_json::from_str(&std::fs::read_to_string(&out_pq).unwrap()).unwrap();
    let node_pt: Vec<SaidaParseNode> =
        serde_json::from_str(&std::fs::read_to_string(&out_pt).unwrap()).unwrap();
    let node_sq: Vec<SaidaSerializarNode> =
        serde_json::from_str(&std::fs::read_to_string(&out_sq).unwrap()).unwrap();
    let node_st: Vec<SaidaSerializarNode> =
        serde_json::from_str(&std::fs::read_to_string(&out_st).unwrap()).unwrap();

    let mut parse_diferentes = 0usize;
    let mut bytes_diferentes_quadro = 0usize;
    let mut bytes_diferentes_ticket = 0usize;

    for (i, (caminho, conteudo)) in quadros.iter().enumerate() {
        let q_rust = analisar_quadro(conteudo, caminho);
        let json_rust = serde_json::to_value(&q_rust).unwrap();
        assert_eq!(&node_pq[i].caminho, caminho);
        if !json_igual_como_f64(&json_rust, &node_pq[i].resultado) {
            parse_diferentes += 1;
            println!("[PARSE QUADRO DIFERENTE] {caminho}");
        }

        let texto_rust = serializar_quadro(&q_rust);
        assert_eq!(&node_sq[i].caminho, caminho);
        if texto_rust != node_sq[i].texto {
            bytes_diferentes_quadro += 1;
            let classe = classificar_dif_bytes(&texto_rust, &node_sq[i].texto);
            println!("[BYTES QUADRO DIFERENTE] ({classe}) {caminho}");
        }
    }

    for (i, (caminho, conteudo)) in tickets.iter().enumerate() {
        let sem_data = indices_comentarios_sem_data(conteudo, caminho);
        let t_rust = analisar_ticket(conteudo, caminho, &agora);
        let json_rust = normalizar_ticket_json(serde_json::to_value(&t_rust).unwrap(), &sem_data);
        assert_eq!(&node_pt[i].caminho, caminho);
        let json_node = normalizar_ticket_json(node_pt[i].resultado.clone(), &sem_data);

        if !json_igual_como_f64(&json_rust, &json_node) {
            parse_diferentes += 1;
            println!("[PARSE TICKET DIFERENTE] {caminho}");
        }

        let texto_rust = serializar_ticket(&t_rust, &agora);
        assert_eq!(&node_st[i].caminho, caminho);
        if texto_rust != node_st[i].texto {
            bytes_diferentes_ticket += 1;
            let classe = classificar_dif_bytes(&texto_rust, &node_st[i].texto);
            println!("[BYTES TICKET DIFERENTE] ({classe}) {caminho}");
        }
    }

    println!(
        "quadros={} tickets={} parse_diferentes={} bytes_diferentes_quadro={} bytes_diferentes_ticket={}",
        quadros.len(),
        tickets.len(),
        parse_diferentes,
        bytes_diferentes_quadro,
        bytes_diferentes_ticket
    );

    assert_eq!(
        parse_diferentes, 0,
        "há {parse_diferentes} arquivos com diferença no parse contra o plugin TypeScript"
    );
}
