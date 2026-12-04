use std::collections::BTreeSet;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::Duration;

use ai_ecosystem_core::compartilhado::ServicosCompartilhados;
use ai_ecosystem_core::contrato::texto_do_resultado;
use ai_ecosystem_core::nativos::{ContextoModulo, ModuloNativo};
use ai_ecosystem_core::rotas::Destino;
use ai_ecosystem_index::links::ResolvedorLinks;
use ai_ecosystem_kanban::cofre::CofreNotas;
use ai_ecosystem_kanban::ticket::{analisar_ticket, Agora};
use ai_ecosystem_kanban::ModuloKanban;
use serde::Deserialize;
use serde_json::Value;
use tempfile::tempdir;

#[derive(Deserialize)]
struct ChamadaNode {
    tool: String,
    args: Value,
    texto: String,
    erro: bool,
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
        .join("kanban-tools.mjs");
    assert!(script.exists(), "script {} deve existir", script.display());
    script
}

fn executar_node_tools(pasta_cofre: &Path, saida: &Path, agora_iso: &str) {
    let script = caminho_script_oraculo();
    let plugin_dir = std::env::var("AIE_PLUGIN_KANBAN")
        .expect("defina a variável de ambiente AIE_PLUGIN_KANBAN");

    let output = Command::new("node")
        .arg(&script)
        .arg(pasta_cofre)
        .arg(saida)
        .env("AIE_PLUGIN_KANBAN", plugin_dir)
        .env("AIE_AGORA_ISO", agora_iso)
        .output()
        .expect("comando node deve executar com sucesso");

    assert!(
        output.status.success(),
        "node oráculo (tools) falhou ({}): stdout={} stderr={}",
        output.status,
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );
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

fn normalizar_ticket_json(val: &mut Value, comentarios_sem_data: &[usize]) {
    let Some(obj) = val.as_object_mut() else {
        return;
    };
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

fn primeira_diferenca(caminho: &str, rust_val: &Value, node_val: &Value) -> String {
    match (rust_val, node_val) {
        (Value::Array(ra), Value::Array(na)) => {
            if ra.len() != na.len() {
                return format!("{caminho}: len {} != {}", ra.len(), na.len());
            }
            for (i, (r, n)) in ra.iter().zip(na.iter()).enumerate() {
                if !json_igual_como_f64(r, n) {
                    return primeira_diferenca(&format!("{caminho}[{i}]"), r, n);
                }
            }
            caminho.to_string()
        }
        (Value::Object(rm), Value::Object(nm)) => {
            let rk: BTreeSet<&str> = rm.keys().map(String::as_str).collect();
            let nk: BTreeSet<&str> = nm.keys().map(String::as_str).collect();
            if rk != nk {
                let so_rust: Vec<_> = rk.difference(&nk).copied().collect();
                let so_node: Vec<_> = nk.difference(&rk).copied().collect();
                return format!("{caminho}: chaves diferem (+rust={so_rust:?} +node={so_node:?})");
            }
            for k in rk {
                let rv = &rm[k];
                let nv = &nm[k];
                if !json_igual_como_f64(rv, nv) {
                    return primeira_diferenca(&format!("{caminho}.{k}"), rv, nv);
                }
            }
            caminho.to_string()
        }
        _ => format!("{caminho}: valor difere"),
    }
}

#[tokio::test]
#[ignore = "precisa do Node e dos plugins TypeScript"]
async fn oraculo_tools_leitura_cofre_real() {
    let raiz_cofre = PathBuf::from(
        std::env::var("AIE_COFRE_REAL").expect("defina a variável de ambiente AIE_COFRE_REAL"),
    );
    assert!(
        raiz_cofre.exists(),
        "cofre real {} deve existir",
        raiz_cofre.display()
    );

    let dir_tmp = tempdir().expect("tempdir");
    let arquivo_node = dir_tmp.path().join("tools_node.json");
    let agora_iso = "2026-11-15T12:00:00.000Z";
    executar_node_tools(&raiz_cofre, &arquivo_node, agora_iso);

    let texto_node = std::fs::read_to_string(&arquivo_node).expect("ler saída do node");
    let chamadas_node: Vec<ChamadaNode> =
        serde_json::from_str(&texto_node).expect("parsear saída do node");

    let ctx = ContextoModulo {
        pasta_cofre: raiz_cofre.clone(),
        pasta_dados: dir_tmp.path().to_path_buf(),
        pastas_projeto: Vec::new(),
        limite_resposta: 1_000_000,
        chave: None,
        aprovacoes: None,
        espera_aprovacao: Duration::from_secs(5),
        servicos: ServicosCompartilhados::novo(),
    };

    let modulo = ModuloKanban::abrir(&ctx).expect("abrir ModuloKanban");
    modulo.rota_mudou(Destino::Servico);

    let cofre = CofreNotas::abrir(raiz_cofre);
    let todos_md = cofre.listar_markdown();
    let resolvedor = ResolvedorLinks::novo(todos_md);

    let mut comparadas = 0usize;
    let mut diferentes = 0usize;

    for item in &chamadas_node {
        comparadas += 1;
        let res_rust = modulo.chamar(&item.tool, item.args.clone()).await;
        let rust_erro = res_rust
            .get("isError")
            .and_then(Value::as_bool)
            .unwrap_or(false);
        let rust_texto = texto_do_resultado(&res_rust);

        if rust_erro != item.erro {
            diferentes += 1;
            let quadro = item
                .args
                .get("board_path")
                .and_then(Value::as_str)
                .unwrap_or("-");
            eprintln!(
                "DIFERENÇA tool={} quadro={} motivo=isError ({rust_erro} vs {})",
                item.tool, quadro, item.erro
            );
            continue;
        }

        if item.erro {
            continue;
        }

        let Ok(mut rust_json) = serde_json::from_str::<Value>(&rust_texto) else {
            diferentes += 1;
            let quadro = item
                .args
                .get("board_path")
                .and_then(Value::as_str)
                .unwrap_or("-");
            eprintln!(
                "DIFERENÇA tool={} quadro={} motivo=json_rust_invalido",
                item.tool, quadro
            );
            continue;
        };
        let Ok(mut node_json) = serde_json::from_str::<Value>(&item.texto) else {
            diferentes += 1;
            let quadro = item
                .args
                .get("board_path")
                .and_then(Value::as_str)
                .unwrap_or("-");
            eprintln!(
                "DIFERENÇA tool={} quadro={} motivo=json_node_invalido",
                item.tool, quadro
            );
            continue;
        };

        if item.tool == "kanban_get_ticket" {
            let ticket_ref = item
                .args
                .get("ticket_path")
                .and_then(Value::as_str)
                .unwrap_or("");
            let board_ref = item
                .args
                .get("board_path")
                .and_then(Value::as_str)
                .unwrap_or("");
            let caminho = CofreNotas::resolver_com_indice(&resolvedor, ticket_ref, board_ref);
            let indices_sem_data = cofre
                .ler(&caminho)
                .map(|c| indices_comentarios_sem_data(&c, &caminho))
                .unwrap_or_default();
            normalizar_ticket_json(&mut rust_json, &indices_sem_data);
            normalizar_ticket_json(&mut node_json, &indices_sem_data);
        }

        if !json_igual_como_f64(&rust_json, &node_json) {
            diferentes += 1;
            let quadro = item
                .args
                .get("board_path")
                .and_then(Value::as_str)
                .unwrap_or("-");
            let motivo = primeira_diferenca("$", &rust_json, &node_json);
            eprintln!(
                "DIFERENÇA tool={} quadro={} detalhe={}",
                item.tool, quadro, motivo
            );
        }
    }

    println!("tools_comparadas={comparadas} tools_diferentes={diferentes}");
    assert_eq!(
        diferentes, 0,
        "esperado tools_diferentes=0, encontrado {diferentes} de {comparadas}"
    );
}
