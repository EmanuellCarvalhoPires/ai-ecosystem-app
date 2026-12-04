//! Gera o zip do relatório numa pasta temporária a partir de dados falsos e confere o conteúdo e o
//! mascaramento. Nada aqui lê ou grava a pasta de dados real, o cofre real ou os logs reais.

use std::io::Read;

use ai_ecosystem_core::uso::{BancoUso, Chamada};
use ai_ecosystem_relatorio::bugs::{salvar_bug, NovoArquivo};
use ai_ecosystem_relatorio::coleta::{coletar, Fontes};
use ai_ecosystem_relatorio::config::{ler_momento, ConfigRelatorio};
use ai_ecosystem_relatorio::exportar::{exportar, nome_sugerido, OpcoesExportacao};
use chrono::{Duration, Utc};
use serde_json::{json, Value};

const SESSAO: &str = "11111111-2222-3333-4444-555555555555";
const SEGREDO_FALSO: &str = "ghp_FALSOabcdefghijklmnopqrstuvwxyz0123";
const ATLASSIAN_FALSO: &str = "ATATT3xFfGF0FALSOFALSOFALSOFALSO99";

fn linha(v: Value) -> String {
    format!("{v}\n")
}

/// Monta uma pasta `.claude` falsa com uma conversa que usa `get_section`.
fn preparar_claude(raiz: &std::path::Path, cofre: &std::path::Path) -> std::path::PathBuf {
    let pasta_claude = raiz.join(".claude");
    let projeto = pasta_claude
        .join("projects")
        .join("C--Users-pessoa-falsa-Projeto");
    std::fs::create_dir_all(&projeto).unwrap();
    std::fs::write(cofre.join("nota.md"), "a".repeat(8_200)).unwrap();
    let agora = Utc::now();
    let t0 = (agora - Duration::minutes(10)).to_rfc3339();
    let t1 = (agora - Duration::minutes(9)).to_rfc3339();
    let t2 = (agora - Duration::minutes(8)).to_rfc3339();
    let mut texto = String::new();
    texto += &linha(
        json!({"type":"user","timestamp":t0,"cwd":"C:\\Users\\pessoa.falsa\\Projeto","sessionId":SESSAO,
        "message":{"role":"user","content":format!("Use o token {SEGREDO_FALSO} e me mande em fulano@exemplo.com, veja https://intranet.exemplo.com/a?senha=x e C:\\Users\\pessoa.falsa\\doc.md")}}),
    );
    texto += &linha(json!({"type":"assistant","timestamp":t1,"sessionId":SESSAO,
        "message":{"id":"msg_a","model":"modelo-falso","usage":{"input_tokens":1000,"output_tokens":10,"cache_creation_input_tokens":0,"cache_read_input_tokens":500},
        "content":[{"type":"tool_use","id":"tu_a","name":"mcp__AI-Ecosystem__get_section","input":{"file":"nota.md","section":"X"}}]}}));
    texto += &linha(json!({"type":"assistant","timestamp":t1,"sessionId":SESSAO,
        "message":{"id":"msg_a","model":"modelo-falso","usage":{"input_tokens":1000,"output_tokens":40,"cache_creation_input_tokens":0,"cache_read_input_tokens":500},
        "content":[{"type":"text","text":"Lendo."}]}}));
    texto += &linha(json!({"type":"user","timestamp":t1,"sessionId":SESSAO,
        "message":{"role":"user","content":[{"type":"tool_result","tool_use_id":"tu_a","content":"x".repeat(200)}]}}));
    texto += &linha(json!({"type":"assistant","timestamp":t2,"sessionId":SESSAO,
        "message":{"id":"msg_b","model":"modelo-falso","usage":{"input_tokens":20,"output_tokens":5},
        "content":[{"type":"text","text":format!("Feito. Chave {ATLASSIAN_FALSO} guardada.")}]}}));
    std::fs::write(projeto.join(format!("{SESSAO}.jsonl")), texto).unwrap();
    pasta_claude
}

fn ler_zip(caminho: &std::path::Path) -> std::collections::BTreeMap<String, Vec<u8>> {
    let mut zip = zip::ZipArchive::new(std::fs::File::open(caminho).unwrap()).unwrap();
    let mut arquivos = std::collections::BTreeMap::new();
    for i in 0..zip.len() {
        let mut entrada = zip.by_index(i).unwrap();
        let mut bytes = Vec::new();
        entrada.read_to_end(&mut bytes).unwrap();
        arquivos.insert(entrada.name().to_string(), bytes);
    }
    arquivos
}

#[test]
fn gera_zip_com_dados_falsos_e_mascara_o_texto() {
    let raiz = tempfile::tempdir().unwrap();
    let dados = raiz.path().join("dados");
    let cofre = raiz.path().join("cofre");
    std::fs::create_dir_all(&cofre).unwrap();
    let pasta_claude = preparar_claude(raiz.path(), &cofre);

    let mut config = ConfigRelatorio {
        nome_pessoa: "Pessoa Falsa".to_string(),
        aviso_visto: true,
        ..Default::default()
    };
    config.garantir_inicio(&(Utc::now() - Duration::days(1)));
    config.salvar(&dados).unwrap();

    // Agregados de tools (o app soma pelo registro; aqui direto no banco temporário).
    let banco = BancoUso::abrir(&dados.join("uso.sqlite")).unwrap();
    let chamada = Chamada {
        momento: Utc::now(),
        agente: Some("claude".to_string()),
        sessao: None,
        tool: "get_section".to_string(),
        destino: "servico".to_string(),
        duracao_ms: 12,
        erro: Some(format!("falhou com Bearer {SEGREDO_FALSO}")),
        bytes_resposta: 400,
    };
    banco.agregar(&chamada).unwrap();
    drop(banco);

    // Coleta das conversas falsas.
    let fontes = Fontes {
        pasta_claude,
        homes_antigravity: Vec::new(),
        pasta_cofre: Some(cofre.clone()),
        pasta_projetos_grok: None,
    };
    let resumo = coletar(&dados, &fontes, &config, Utc::now()).unwrap();
    assert_eq!(resumo.sessoes_lidas, 1, "{resumo:?}");
    assert_eq!(resumo.pedidos_gravados, 1);
    // Segunda coleta sem mudança não relê o arquivo.
    let de_novo = coletar(&dados, &fontes, &config, Utc::now()).unwrap();
    assert_eq!(de_novo.sessoes_sem_mudanca, 1);

    // Bug com segredo no texto e um print.
    salvar_bug(
        &dados,
        "Erro ao salvar",
        &format!(
            "Apareceu senha=abc123, DB_PASSWORD=hunter2 e {SEGREDO_FALSO} ![print-1.png](arquivos/print-1.png)"
        ),
        vec![
            NovoArquivo {
                nome: "print-1.png".to_string(),
                tipo: "print".to_string(),
                bytes: vec![137, 80, 78, 71],
            },
            NovoArquivo {
                nome: "log de fulano@exemplo.com.txt".to_string(),
                tipo: "anexo".to_string(),
                bytes: b"conteudo".to_vec(),
            },
        ],
        "0.1.0",
        &Utc::now(),
    )
    .unwrap();

    // Exporta com as conversas.
    let destino = raiz
        .path()
        .join("saida")
        .join(nome_sugerido(&config.nome_pessoa, &Utc::now()));
    let resultado = exportar(
        &dados,
        &destino,
        OpcoesExportacao {
            incluir_conversas: true,
        },
        &config,
        "0.1.0",
        &Utc::now(),
    )
    .unwrap();
    assert_eq!(resultado.pedidos, 1);
    assert_eq!(resultado.bugs, 1);
    assert!(destino.exists());
    assert!(!destino.with_extension("zip.parcial").exists());

    let arquivos = ler_zip(&destino);
    for nome in [
        "manifesto.json",
        "LEIA-ME.md",
        "INSTRUCOES-PARA-IA.md",
        "METODO-DAS-ESTIMATIVAS.md",
        "dados/resumo.json",
        "dados/pedidos.jsonl",
        "dados/uso_tools_diario.jsonl",
        "dados/erros_tools.jsonl",
        "dados/uso_app_diario.jsonl",
        "dados/bugs.jsonl",
    ] {
        assert!(arquivos.contains_key(nome), "faltou {nome}");
    }
    let bug_print = arquivos
        .keys()
        .find(|k| k.starts_with("bugs/") && k.ends_with("/print-1.png"))
        .expect("print do bug no zip");
    assert_eq!(
        arquivos[bug_print],
        vec![137, 80, 78, 71],
        "prints vão como estão"
    );

    // O anexo com e-mail no nome vai com o nome mascarado (e o conteúdo como está).
    assert!(
        arquivos
            .keys()
            .any(|k| k.starts_with("bugs/") && k.ends_with("log de [EMAIL]")),
        "arquivos no zip: {:?}",
        arquivos.keys().collect::<Vec<_>>()
    );

    // Nenhum segredo, e-mail, URL ou nome de usuário em texto nenhum do zip nem nos caminhos.
    let mut tudo: String = arquivos
        .iter()
        .filter(|(k, _)| !k.starts_with("bugs/"))
        .map(|(_, v)| String::from_utf8_lossy(v).into_owned())
        .collect();
    tudo.extend(arquivos.keys().cloned());
    for proibido in [
        SEGREDO_FALSO,
        ATLASSIAN_FALSO,
        "fulano@exemplo.com",
        "intranet.exemplo.com",
        "pessoa.falsa",
        "abc123",
        "hunter2",
    ] {
        assert!(!tudo.contains(proibido), "vazou {proibido:?}");
    }

    let manifesto: Value = serde_json::from_slice(&arquivos["manifesto.json"]).unwrap();
    assert_eq!(manifesto["versao_esquema"], 1);
    assert_eq!(manifesto["pessoa"], "Pessoa Falsa");
    assert_eq!(manifesto["incluiu_conversas"], true);

    let pedido: Value = serde_json::from_slice(
        arquivos["dados/pedidos.jsonl"]
            .split(|b| *b == b'\n')
            .next()
            .unwrap(),
    )
    .unwrap();
    assert_eq!(pedido["tokens_informados"], true);
    // msg_a conta uma vez (o último valor, 40 de saída) e msg_b soma 5.
    assert_eq!(pedido["tokens_entrada"], 1020);
    assert_eq!(pedido["tokens_saida"], 45);
    assert_eq!(pedido["tokens_cache_leitura"], 500);
    assert_eq!(pedido["respostas_modelo"], 2);
    // 8.200 bytes do arquivo - 200 da resposta = 8.000 bytes = 2.000 tokens estimados.
    assert_eq!(pedido["economia_bytes_estimada"], 8000);
    assert_eq!(pedido["economia_tokens_estimada"], 2000);
    assert!(pedido["texto_pedido"].as_str().unwrap().contains("[URL]"));
    assert!(pedido["texto_pedido"].as_str().unwrap().contains("[EMAIL]"));

    let resumo: Value = serde_json::from_slice(&arquivos["dados/resumo.json"]).unwrap();
    assert_eq!(
        resumo["por_agente"]["claude"]["economia_estimada"]["tokens"],
        2000
    );
    assert_eq!(resumo["chamadas_de_tools"], 1);

    // Sem as conversas, os textos somem e os números ficam.
    let sem = raiz.path().join("sem-conversas.zip");
    exportar(
        &dados,
        &sem,
        OpcoesExportacao {
            incluir_conversas: false,
        },
        &config,
        "0.1.0",
        &Utc::now(),
    )
    .unwrap();
    let arquivos = ler_zip(&sem);
    let pedido: Value = serde_json::from_slice(
        arquivos["dados/pedidos.jsonl"]
            .split(|b| *b == b'\n')
            .next()
            .unwrap(),
    )
    .unwrap();
    assert!(pedido["texto_pedido"].is_null());
    assert!(pedido["trecho_resposta"].is_null());
    assert_eq!(pedido["tokens_saida"], 45);
}

#[test]
fn coleta_desligada_nao_le_nada() {
    let raiz = tempfile::tempdir().unwrap();
    let dados = raiz.path().join("dados");
    let cofre = raiz.path().join("cofre");
    std::fs::create_dir_all(&cofre).unwrap();
    let pasta_claude = preparar_claude(raiz.path(), &cofre);
    let mut config = ConfigRelatorio::default();
    config.garantir_inicio(&ler_momento("2020-01-01T00:00:00Z").unwrap());
    config.definir_coleta(false, &Utc::now());
    let fontes = Fontes {
        pasta_claude,
        homes_antigravity: Vec::new(),
        pasta_cofre: Some(cofre),
        pasta_projetos_grok: None,
    };
    let resumo = coletar(&dados, &fontes, &config, Utc::now()).unwrap();
    assert_eq!(resumo.sessoes_lidas, 0);
    assert!(!dados.join("relatorio").join("relatorio.sqlite").exists());
}
