//! Módulo de teste do protocolo: devolve os argumentos, ou pede ao Core para ler o cofre
//! ou resolver um placeholder de segredo. Não é distribuído no instalador.

use std::io::{BufRead, BufReader, Write};

use serde_json::{json, Value};

fn main() {
    let stdin = std::io::stdin();
    let mut linhas = BufReader::new(stdin.lock()).lines();
    let mut saida = std::io::stdout().lock();
    while let Some(Ok(linha)) = linhas.next() {
        if linha.trim().is_empty() {
            continue;
        }
        let Ok(msg) = serde_json::from_str::<Value>(&linha) else {
            continue;
        };
        let Some(metodo) = msg.get("method").and_then(Value::as_str) else {
            continue;
        };
        let id = msg.get("id").cloned().unwrap_or(Value::Null);
        let params = msg.get("params").cloned().unwrap_or_else(|| json!({}));
        match metodo {
            "modulo/inicializar" => {
                responder(&mut saida, &id, &json!({ "protocolo": 1 }));
            }
            "tool/executar" => {
                let nome = params.get("nome").and_then(Value::as_str).unwrap_or("");
                let args = params
                    .get("argumentos")
                    .cloned()
                    .unwrap_or_else(|| json!({}));
                let resultado = match nome {
                    "ler" => {
                        let caminho = args.get("caminho").and_then(Value::as_str).unwrap_or("");
                        pedir(
                            &mut linhas,
                            &mut saida,
                            "core/cofre_ler",
                            &json!({ "caminho": caminho }),
                        )
                    }
                    "segredo" => pedir(&mut linhas, &mut saida, "core/mcp_chamar_tool", &args),
                    _ => json!({ "eco": args }),
                };
                responder(&mut saida, &id, &resultado);
            }
            "modulo/encerrar" => {
                responder(&mut saida, &id, &json!({ "ok": true }));
                break;
            }
            _ => responder_erro(&mut saida, &id, -32601, "Método desconhecido."),
        }
    }
}

fn responder(saida: &mut impl Write, id: &Value, resultado: &Value) {
    let _ = writeln!(
        saida,
        "{}",
        json!({ "jsonrpc": "2.0", "id": id, "result": resultado })
    );
    let _ = saida.flush();
}

fn responder_erro(saida: &mut impl Write, id: &Value, codigo: i32, mensagem: &str) {
    let _ = writeln!(
        saida,
        "{}",
        json!({ "jsonrpc": "2.0", "id": id, "error": { "code": codigo, "message": mensagem } })
    );
    let _ = saida.flush();
}

fn pedir(
    linhas: &mut impl Iterator<Item = std::io::Result<String>>,
    saida: &mut impl Write,
    metodo: &str,
    params: &Value,
) -> Value {
    let id = 9001_u64;
    let _ = writeln!(
        saida,
        "{}",
        json!({ "jsonrpc": "2.0", "id": id, "method": metodo, "params": params })
    );
    let _ = saida.flush();
    for linha in linhas.by_ref() {
        let Ok(linha) = linha else { break };
        let Ok(msg) = serde_json::from_str::<Value>(&linha) else {
            continue;
        };
        if msg.get("method").is_none() && msg.get("id") == Some(&json!(id)) {
            if let Some(erro) = msg.get("error") {
                return json!({ "erro": erro.get("message").and_then(Value::as_str).unwrap_or("erro") });
            }
            return msg.get("result").cloned().unwrap_or(Value::Null);
        }
    }
    json!({ "erro": "O Core não respondeu." })
}
