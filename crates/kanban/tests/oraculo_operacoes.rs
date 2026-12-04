use std::collections::BTreeSet;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::Arc;

use ai_ecosystem_kanban::cofre::CofreNotas;
use ai_ecosystem_kanban::configuracao::ConfiguracaoKanban;
use ai_ecosystem_kanban::operacoes::{AcaoChecklist, AlvoChecklist};
use ai_ecosystem_kanban::quadro::analisar_quadro;
use ai_ecosystem_kanban::servico::{OpcoesNovoTicket, ServicoKanban};
use ai_ecosystem_kanban::ticket::{analisar_ticket, Agora};
use ai_ecosystem_kanban::tipos::TipoVinculo;
use serde::Deserialize;
use serde_json::Value;
use tempfile::tempdir;

#[derive(Deserialize)]
struct SaidaParseNode {
    caminho: String,
    resultado: Value,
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

fn executar_node_parse(modo: &str, entrada: &Path, saida: &Path, agora_iso: &str) {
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

fn normalizar_ticket_json(mut val: Value) -> Value {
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
    }
    val
}

fn escrever_arquivo(raiz: &Path, rel: &str, conteudo: &str) {
    let destino = raiz.join(rel.replace('/', std::path::MAIN_SEPARATOR_STR));
    if let Some(pai) = destino.parent() {
        std::fs::create_dir_all(pai).unwrap();
    }
    std::fs::write(destino, conteudo).unwrap();
}

#[test]
#[ignore = "precisa do Node e dos plugins TypeScript"]
fn oraculo_operacoes() {
    let dir_cofre = tempdir().unwrap();
    let dir_externo = tempdir().unwrap();
    let dir_io = tempdir().unwrap();

    let quadro_path = "Projetos/Oraculo.md";
    let outro_quadro_path = "Projetos/Auxiliar.md";
    let nota_comum_path = "Notas/Especificacao.md";
    let log_path = "Logs/Sessao.md";

    escrever_arquivo(
        dir_cofre.path(),
        quadro_path,
        "---\nkanban-plugin: board\n---\n\n## Backlog\n- [ ] Card de texto legado\n  Detalhe legado\n\n## Em Andamento\n\n## Concluído\n",
    );
    escrever_arquivo(
        dir_cofre.path(),
        outro_quadro_path,
        "---\nkanban-plugin: board\n---\n\n## Backlog\n",
    );
    escrever_arquivo(dir_cofre.path(), nota_comum_path, "# Especificação\n");
    escrever_arquivo(
        dir_cofre.path(),
        log_path,
        "---\ntags: [log, gemini, sessao/ativo]\n---\n\n# Sessão\n",
    );

    let anexo_externo = dir_externo.path().join("relatorio.txt");
    std::fs::write(&anexo_externo, b"conteudo binario do anexo").unwrap();

    let agora = Agora::fixa(
        "2026-11-15T12:00:00.000Z",
        1_763_208_000_000,
        "15/11/2026, 09:00:00",
    );

    let cofre = Arc::new(CofreNotas::abrir(dir_cofre.path().to_path_buf()));
    let cfg = ConfiguracaoKanban {
        usuario_ativo: "Mel".to_string(),
        ..Default::default()
    };
    let servico = ServicoKanban::novo(Arc::clone(&cofre), cfg);

    // 4 tickets iniciais + 1 card legado convertido posteriormente.
    let mut t1 = servico
        .criar_ticket(
            quadro_path,
            "Backlog",
            "Ticket Um",
            OpcoesNovoTicket {
                description: Some("Descrição inicial do ticket 1.".to_string()),
                labels: Some(vec!["Core".to_string()]),
                ..Default::default()
            },
            "Gemini",
            &agora,
        )
        .unwrap()
        .ticket;
    let t2 = servico
        .criar_ticket(
            quadro_path,
            "Backlog",
            "Ticket Dois",
            OpcoesNovoTicket::default(),
            "Gemini",
            &agora,
        )
        .unwrap()
        .ticket;
    let t3 = servico
        .criar_ticket(
            quadro_path,
            "Concluído",
            "Ticket Três",
            OpcoesNovoTicket::default(),
            "Gemini",
            &agora,
        )
        .unwrap()
        .ticket;
    let t4 = servico
        .criar_ticket(
            quadro_path,
            "Backlog",
            "Ticket Quatro",
            OpcoesNovoTicket::default(),
            "Gemini",
            &agora,
        )
        .unwrap()
        .ticket;

    // 1. Mover card por atualizar_ticket com novo status
    t1.status = "Em Andamento".to_string();
    servico
        .atualizar_ticket(t1.clone(), quadro_path, "Gemini", &agora)
        .unwrap();

    // 2. Comentar
    servico
        .adicionar_comentario_ao_ticket(
            &t1.file_path,
            "Claude",
            "Comentário multi-linha\nsegunda linha",
            &agora,
        )
        .unwrap();

    // 3. Checklist add / toggle por texto e por índice / remove
    servico
        .gerenciar_checklist(
            &t1.file_path,
            AcaoChecklist::Add,
            AlvoChecklist::Texto("Subtarefa A"),
            "Gemini",
            &agora,
        )
        .unwrap();
    servico
        .gerenciar_checklist(
            &t1.file_path,
            AcaoChecklist::Add,
            AlvoChecklist::Texto("Subtarefa B"),
            "Gemini",
            &agora,
        )
        .unwrap();
    servico
        .gerenciar_checklist(
            &t1.file_path,
            AcaoChecklist::Add,
            AlvoChecklist::Texto("Subtarefa C"),
            "Gemini",
            &agora,
        )
        .unwrap();
    servico
        .gerenciar_checklist(
            &t1.file_path,
            AcaoChecklist::Toggle,
            AlvoChecklist::Texto("Subtarefa A"),
            "Gemini",
            &agora,
        )
        .unwrap();
    servico
        .gerenciar_checklist(
            &t1.file_path,
            AcaoChecklist::Toggle,
            AlvoChecklist::Indice(1),
            "Gemini",
            &agora,
        )
        .unwrap();
    servico
        .gerenciar_checklist(
            &t1.file_path,
            AcaoChecklist::Remove,
            AlvoChecklist::Indice(2),
            "Gemini",
            &agora,
        )
        .unwrap();

    // 4. Vincular dois tickets + nota + kanban + log
    servico
        .vincular_tickets(
            &t1.file_path,
            &t2.file_path,
            TipoVinculo::Blocks,
            "Gemini",
            &agora,
        )
        .unwrap();
    servico
        .vincular_nota(&t1.file_path, nota_comum_path, "Gemini", &agora)
        .unwrap();
    servico
        .vincular_kanban(&t1.file_path, outro_quadro_path, "Gemini", &agora)
        .unwrap();
    servico
        .vincular_log(&t1.file_path, log_path, "Gemini", &agora)
        .unwrap();

    // 5. Anexar arquivo pequeno
    servico
        .anexar_arquivo(
            &t1.file_path,
            quadro_path,
            &anexo_externo.to_string_lossy(),
            "Gemini",
            &agora,
        )
        .unwrap();

    // 6. Marcar coluna concluída, arquivar t3 e testar ciclo arquivar+restaurar em t4
    servico
        .definir_coluna_concluida_do_quadro(quadro_path, "Concluído", true)
        .unwrap();
    servico
        .arquivar_ticket(quadro_path, &t3.file_path, "Gemini", &agora)
        .unwrap();
    servico
        .arquivar_ticket(quadro_path, &t4.file_path, "Gemini", &agora)
        .unwrap();
    servico
        .restaurar_ticket(quadro_path, &t4.file_path, "Gemini", &agora)
        .unwrap();

    // 7. Converter card de texto legado em ticket (e vincular t4 para cobrir todos)
    let t5 = servico
        .converter_card(
            quadro_path,
            "Backlog",
            "Card de texto legado",
            "Gemini",
            &agora,
        )
        .unwrap();

    let mut caminhos_tickets: BTreeSet<String> = BTreeSet::new();
    caminhos_tickets.insert(t1.file_path);
    caminhos_tickets.insert(t2.file_path);
    caminhos_tickets.insert(t3.file_path);
    caminhos_tickets.insert(t4.file_path);
    caminhos_tickets.insert(t5.file_path);

    let conteudo_quadro = cofre.ler(quadro_path).unwrap();
    let payload_quadro = serde_json::json!([{
        "caminho": quadro_path,
        "conteudo": conteudo_quadro,
    }]);
    let in_q = dir_io.path().join("quadro-in.json");
    let out_q = dir_io.path().join("quadro-out.json");
    std::fs::write(
        &in_q,
        serde_json::to_string_pretty(&payload_quadro).unwrap(),
    )
    .unwrap();
    executar_node_parse("parse-quadro", &in_q, &out_q, &agora.iso);

    let parsed_quadros_node: Vec<SaidaParseNode> =
        serde_json::from_str(&std::fs::read_to_string(&out_q).unwrap()).unwrap();

    let mut ok = 0usize;
    let mut diferentes = 0usize;

    for item in parsed_quadros_node {
        let rust_q =
            serde_json::to_value(analisar_quadro(&conteudo_quadro, &item.caminho)).unwrap();
        if json_igual_como_f64(&rust_q, &item.resultado) {
            ok += 1;
        } else {
            diferentes += 1;
            eprintln!(
                "DIF quadro {}:\nRUST={}\nNODE={}",
                item.caminho, rust_q, item.resultado
            );
        }
    }

    let mut payload_tickets = Vec::new();
    let mut textos_tickets = Vec::new();
    for caminho in &caminhos_tickets {
        let txt = cofre.ler(caminho).unwrap();
        payload_tickets.push(serde_json::json!({
            "caminho": caminho,
            "conteudo": txt,
        }));
        textos_tickets.push((caminho.clone(), txt));
    }

    let in_t = dir_io.path().join("tickets-in.json");
    let out_t = dir_io.path().join("tickets-out.json");
    std::fs::write(
        &in_t,
        serde_json::to_string_pretty(&payload_tickets).unwrap(),
    )
    .unwrap();
    executar_node_parse("parse-ticket", &in_t, &out_t, &agora.iso);

    let parsed_tickets_node: Vec<SaidaParseNode> =
        serde_json::from_str(&std::fs::read_to_string(&out_t).unwrap()).unwrap();

    for ((caminho, txt), item) in textos_tickets.into_iter().zip(parsed_tickets_node) {
        assert_eq!(caminho, item.caminho);
        let rust_t = normalizar_ticket_json(
            serde_json::to_value(analisar_ticket(&txt, &caminho, &agora)).unwrap(),
        );
        let node_t = normalizar_ticket_json(item.resultado);
        if json_igual_como_f64(&rust_t, &node_t) {
            ok += 1;
        } else {
            diferentes += 1;
            eprintln!("DIF ticket {}:\nRUST={}\nNODE={}", caminho, rust_t, node_t);
        }
    }

    println!("ok={ok} diferentes={diferentes}");
    assert!(ok > 0);
    assert_eq!(diferentes, 0);
}
