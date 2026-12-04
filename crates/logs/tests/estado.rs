use std::collections::HashSet;
use std::fs;
use std::path::{Path, PathBuf};

use ai_ecosystem_logs::checkpoints::{Checkpoint, Checkpoints};
use ai_ecosystem_logs::entidades::{extrair, mesclar, Entidades, PrefixosJira};
use ai_ecosystem_logs::projetos::{DecisaoCwd, MotivoRastreamento, Projeto, RastreadorProjetos};

fn escrever_nota(cofre: &Path, relativa: &str, conteudo: &str) {
    let destino = cofre.join(relativa);
    if let Some(pai) = destino.parent() {
        fs::create_dir_all(pai).unwrap();
    }
    fs::write(destino, conteudo).unwrap();
}

fn hash_fnv1a(bytes: &[u8]) -> u64 {
    let mut h: u64 = 0xcbf2_9ce4_8422_2325;
    for &b in bytes {
        h ^= u64::from(b);
        h = h.wrapping_mul(0x0100_0000_01b3);
    }
    h
}

#[test]
fn checkpoints_ida_e_volta_formato_do_plugin() {
    let tmp = tempfile::tempdir().unwrap();
    let caminho = tmp.path().join("checkpoints.json");

    let json_plugin = serde_json::json!({
        "version": 1,
        "lastReconcileMs": 1_700_000_100_000_u64,
        "campoRaizExtra": "preservado",
        "sessions": {
            "sess-1": {
                "sessao": "sess-1",
                "hostSessionId": "local_sess-1",
                "caminhoTranscript": "C:/claude/projects/p/sess-1.jsonl",
                "offset": 4096,
                "mtimeMs": 1_700_000_100_500.25,
                "hashUltimoRegistro": "21/10/2026 - 12:00 - Primeiro",
                "ultimoRegistroUtc": "2026-10-21T15:00:00.000Z",
                "temTurnoPendente": true,
                "notaLog": "Projetos/App/Logs/21-10-2026 - 12h00 - Primeiro.md",
                "projeto": "App",
                "ignorada": false,
                "apagadaPeloUsuario": false,
                "tituloPendente": "Título pendente",
                "branchesPendentes": ["feat/login", "fix/cors"],
                "jsonlRegistrado": "C:/claude/projects/p/sess-1.jsonl",
                "forkRegistrado": "sess-0",
                "campoDesconhecido": { "aninhado": 42 }
            }
        },
        "projectAnswers": {
            "c:/repos/app": "created"
        }
    });
    fs::write(&caminho, serde_json::to_string(&json_plugin).unwrap()).unwrap();

    let (mut store, aviso) = Checkpoints::carregar(&caminho);
    assert!(aviso.is_none());
    assert!(!store.esta_sujo());
    assert_eq!(store.ultima_reconciliacao_ms(), 1_700_000_100_000);
    assert_eq!(store.resposta_projeto("c:/repos/app"), Some("created"));

    let cp1 = store.obter("sess-1").unwrap().clone();
    assert_eq!(cp1.sessao, "sess-1");
    assert_eq!(cp1.host_session_id, "local_sess-1");
    assert_eq!(cp1.offset, 4096);
    assert_eq!(cp1.mtime_ms, 1_700_000_100_500.25);
    assert_eq!(cp1.tem_turno_pendente, Some(true));
    assert_eq!(
        cp1.branches_pendentes,
        vec!["feat/login".to_string(), "fix/cors".to_string()]
    );
    assert_eq!(cp1.fork_registrado.as_deref(), Some("sess-0"));
    assert_eq!(cp1.motivo_ignorada, None);
    assert_eq!(
        cp1.extras.get("campoDesconhecido"),
        Some(&serde_json::json!({ "aninhado": 42 }))
    );

    // Adiciona uma segunda sessão com `motivo_ignorada` para forçar gravação e validar serialização.
    let cp2 = Checkpoint {
        sessao: "sess-sdk".to_string(),
        host_session_id: "local_sess-sdk".to_string(),
        caminho_transcript: "C:/claude/projects/p/sess-sdk.jsonl".to_string(),
        ignorada: Some(true),
        motivo_ignorada: Some("nao_interativa".to_string()),
        ..Default::default()
    };
    store.definir("sess-sdk", cp2.clone());
    assert!(store.esta_sujo());
    store.salvar().unwrap();
    assert!(!store.esta_sujo());

    // Garante que não sobrou arquivo `.tmp`.
    let arquivos: Vec<String> = fs::read_dir(tmp.path())
        .unwrap()
        .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
        .collect();
    assert_eq!(arquivos, vec!["checkpoints.json".to_string()]);

    // Confere no JSON salvo a presença de todos os campos camelCase e a omissão de motivoIgnorada quando None.
    let bruto: serde_json::Value =
        serde_json::from_str(&fs::read_to_string(&caminho).unwrap()).unwrap();
    assert_eq!(bruto["version"], 1);
    assert_eq!(bruto["lastReconcileMs"], 1_700_000_100_000_u64);
    assert_eq!(bruto["campoRaizExtra"], "preservado");
    assert_eq!(bruto["projectAnswers"]["c:/repos/app"], "created");

    let s1 = bruto["sessions"]["sess-1"].as_object().unwrap();
    for chave in [
        "sessao",
        "hostSessionId",
        "caminhoTranscript",
        "offset",
        "mtimeMs",
        "hashUltimoRegistro",
        "ultimoRegistroUtc",
        "temTurnoPendente",
        "notaLog",
        "projeto",
        "ignorada",
        "apagadaPeloUsuario",
        "tituloPendente",
        "branchesPendentes",
        "jsonlRegistrado",
        "forkRegistrado",
        "campoDesconhecido",
    ] {
        assert!(s1.contains_key(chave), "campo ausente após salvar: {chave}");
    }
    assert!(!s1.contains_key("motivoIgnorada"));

    let s2 = bruto["sessions"]["sess-sdk"].as_object().unwrap();
    assert_eq!(
        s2.get("motivoIgnorada").and_then(|v| v.as_str()),
        Some("nao_interativa")
    );

    let (recarregado, aviso2) = Checkpoints::carregar(&caminho);
    assert!(aviso2.is_none());
    assert_eq!(recarregado.obter("sess-1"), Some(&cp1));
    assert_eq!(recarregado.obter("sess-sdk"), Some(&cp2));
}

#[test]
fn checkpoints_corrompido_vai_para_corrupt() {
    let tmp = tempfile::tempdir().unwrap();
    let caminho = tmp.path().join("checkpoints.json");

    // Arquivo ausente: vazio sem aviso.
    let (vazio, aviso_ausente) = Checkpoints::carregar(&caminho);
    assert!(aviso_ausente.is_none());
    assert_eq!(vazio.quantidade(), 0);

    // Arquivo truncado: move para .corrupt-<epoch>, inicia vazio e emite aviso em português.
    let conteudo_truncado = r#"{"version":1,"sess"#;
    fs::write(&caminho, conteudo_truncado).unwrap();

    let (store, aviso) = Checkpoints::carregar(&caminho);
    assert!(aviso.is_some());
    assert_eq!(store.quantidade(), 0);
    assert_eq!(store.ultima_reconciliacao_ms(), 0);
    assert!(!caminho.exists());

    let backups: Vec<PathBuf> = fs::read_dir(tmp.path())
        .unwrap()
        .map(|e| e.unwrap().path())
        .filter(|p| {
            p.file_name()
                .is_some_and(|n| n.to_string_lossy().starts_with("checkpoints.json.corrupt-"))
        })
        .collect();
    assert_eq!(backups.len(), 1);
    assert_eq!(fs::read_to_string(&backups[0]).unwrap(), conteudo_truncado);
}

#[test]
fn checkpoints_mesmo_tamanho_e_mtime_e_sem_mudanca() {
    let tmp = tempfile::tempdir().unwrap();
    let caminho = tmp.path().join("checkpoints.json");
    let mut store = Checkpoints::vazio(&caminho);

    let cp = Checkpoint {
        sessao: "sess-1".to_string(),
        host_session_id: "local_sess-1".to_string(),
        caminho_transcript: "C:/claude/p/sess-1.jsonl".to_string(),
        offset: 512,
        mtime_ms: 1_700_000_123_456.25,
        hash_ultimo_registro: "21/10/2026 - 12:00 - Turno".to_string(),
        ..Default::default()
    };

    store.definir("sess-1", cp.clone());
    assert!(store.esta_sujo());
    store.salvar().unwrap();
    assert!(!store.esta_sujo());

    // Redefinir com conteúdo JSON idêntico não marca como sujo.
    store.definir("sess-1", cp);
    assert!(!store.esta_sujo());

    // Mesmo tamanho e mtimeMs indicam que não há nada a fazer; mudança em qualquer um invalida.
    let salvo = store.obter("sess-1").unwrap();
    assert!(salvo.mesmo_tamanho_e_mtime(512, 1_700_000_123_456.25));
    assert!(!salvo.mesmo_tamanho_e_mtime(513, 1_700_000_123_456.25));
    assert!(!salvo.mesmo_tamanho_e_mtime(512, 1_700_000_123_457.0));
}

#[test]
fn importa_checkpoints_do_plugin_sem_alterar_origem() {
    let tmp = tempfile::tempdir().unwrap();
    let plugin_path = tmp
        .path()
        .join("cofre/.obsidian/plugins/ai-log-manager/checkpoints.json");
    fs::create_dir_all(plugin_path.parent().unwrap()).unwrap();

    let conteudo_plugin = serde_json::json!({
        "version": 1,
        "lastReconcileMs": 1_700_000_500_000_u64,
        "sessions": {
            "sess-a": {
                "sessao": "sess-a",
                "hostSessionId": "local_sess-a",
                "caminhoTranscript": "C:/claude/proj/sess-a.jsonl",
                "offset": 100,
                "mtimeMs": 1_700_000_400_000.0,
                "hashUltimoRegistro": "h1",
                "notaLog": "Knowledge/Logs/A.md"
            },
            "sess-a/agent-sub1": {
                "sessao": "sess-a/agent-sub1",
                "hostSessionId": "agent-sub1",
                "caminhoTranscript": "C:/claude/proj/sess-a/subagents/agent-sub1.jsonl",
                "offset": 50,
                "mtimeMs": 1_700_000_450_000.0,
                "hashUltimoRegistro": ""
            }
        },
        "projectAnswers": {
            "c:/repo/x": "declined"
        }
    });
    fs::write(
        &plugin_path,
        serde_json::to_string_pretty(&conteudo_plugin).unwrap(),
    )
    .unwrap();

    let bytes_antes = fs::read(&plugin_path).unwrap();
    let hash_antes = hash_fnv1a(&bytes_antes);

    let app_path = tmp.path().join("dados/checkpoints.json");
    let (mut app_store, aviso) = Checkpoints::carregar(&app_path);
    assert!(aviso.is_none());
    assert_eq!(app_store.ultima_reconciliacao_ms(), 0);

    let importadas = app_store.importar_do_plugin(&plugin_path).unwrap();
    assert_eq!(importadas, 2);
    assert!(app_store.esta_sujo());
    assert_eq!(app_store.ultima_reconciliacao_ms(), 1_700_000_500_000);
    assert!(app_store.obter("sess-a").is_some());
    assert!(app_store.obter("sess-a/agent-sub1").is_some());
    assert_eq!(app_store.resposta_projeto("c:/repo/x"), Some("declined"));

    let bytes_depois = fs::read(&plugin_path).unwrap();
    let hash_depois = hash_fnv1a(&bytes_depois);
    assert_eq!(hash_antes, hash_depois);
    assert_eq!(bytes_antes, bytes_depois);
}

#[test]
fn importacao_nao_sobrescreve_existentes() {
    let tmp = tempfile::tempdir().unwrap();
    let app_path = tmp.path().join("app/checkpoints.json");
    let plugin_path = tmp.path().join("plugin/checkpoints.json");
    fs::create_dir_all(plugin_path.parent().unwrap()).unwrap();

    let mut app_store = Checkpoints::vazio(&app_path);
    app_store.marcar_reconciliado(1_800_000_000_000);
    app_store.definir_resposta_projeto("c:/repo/a", "created");
    app_store.definir(
        "sess-existente",
        Checkpoint {
            sessao: "sess-existente".to_string(),
            host_session_id: "host-app".to_string(),
            caminho_transcript: "C:/claude/p/sess-existente.jsonl".to_string(),
            offset: 999,
            mtime_ms: 1_800_000_000_000.0,
            hash_ultimo_registro: "app-hash".to_string(),
            nota_log: Some("App/NotaAtual.md".to_string()),
            ..Default::default()
        },
    );
    app_store.salvar().unwrap();

    let plugin_json = serde_json::json!({
        "version": 1,
        "lastReconcileMs": 1_500_000_000_000_u64,
        "sessions": {
            "sess-existente": {
                "sessao": "sess-existente",
                "hostSessionId": "host-plugin",
                "caminhoTranscript": "C:/claude/p/sess-existente.jsonl",
                "offset": 100,
                "mtimeMs": 1_500_000_000_000.0,
                "hashUltimoRegistro": "plugin-hash",
                "notaLog": "Plugin/NotaAntiga.md"
            },
            "sess-nova": {
                "sessao": "sess-nova",
                "hostSessionId": "local_sess-nova",
                "caminhoTranscript": "C:/claude/p/sess-nova.jsonl",
                "offset": 250,
                "mtimeMs": 1_600_000_000_000.0,
                "hashUltimoRegistro": "nova-hash"
            }
        },
        "projectAnswers": {
            "c:/repo/a": "declined",
            "c:/repo/b": "created"
        }
    });
    fs::write(&plugin_path, serde_json::to_string(&plugin_json).unwrap()).unwrap();

    let n1 = app_store.importar_do_plugin(&plugin_path).unwrap();
    assert_eq!(n1, 1);
    assert_eq!(app_store.ultima_reconciliacao_ms(), 1_800_000_000_000);
    assert_eq!(app_store.resposta_projeto("c:/repo/a"), Some("created"));
    assert_eq!(app_store.resposta_projeto("c:/repo/b"), Some("created"));

    let existente = app_store.obter("sess-existente").unwrap();
    assert_eq!(existente.offset, 999);
    assert_eq!(existente.nota_log.as_deref(), Some("App/NotaAtual.md"));
    assert!(app_store.obter("sess-nova").is_some());

    app_store.salvar().unwrap();

    // Segunda importação não traz nem sobrescreve nada.
    let n2 = app_store.importar_do_plugin(&plugin_path).unwrap();
    assert_eq!(n2, 0);
    assert!(!app_store.esta_sujo());
}

#[test]
fn poda_transcripts_sumidos() {
    let tmp = tempfile::tempdir().unwrap();
    let mut store = Checkpoints::vazio(tmp.path().join("checkpoints.json"));

    let sess_viva = "C:/claude/proj/sess-viva.jsonl";
    let sess_morta = "C:/claude/proj/sess-morta.jsonl";
    let sub_de_viva = "C:/claude/proj/sess-viva/subagents/agent-a1.jsonl";
    let sub_de_morta = "C:/claude/proj/sess-morta/subagents/agent-a2.jsonl";
    let gemini_db = "C:/gemini/conversations/g1.db";

    for (chave, caminho) in [
        ("sess-viva", sess_viva),
        ("sess-morta", sess_morta),
        ("sess-viva/agent-a1", sub_de_viva),
        ("sess-morta/agent-a2", sub_de_morta),
        ("gemini-1", gemini_db),
        ("sem-caminho", ""),
    ] {
        store.definir(
            chave,
            Checkpoint {
                sessao: chave.to_string(),
                caminho_transcript: caminho.to_string(),
                ..Default::default()
            },
        );
    }

    let existentes: HashSet<PathBuf> = [PathBuf::from(sess_viva)].into_iter().collect();
    let removidos = store.podar_transcripts_sumidos(&|p| existentes.contains(p));

    assert_eq!(removidos, 2);
    assert!(store.obter("sess-viva").is_some());
    assert!(store.obter("sess-viva/agent-a1").is_some());
    assert!(store.obter("gemini-1").is_some());
    assert!(store.obter("sem-caminho").is_some());
    assert!(store.obter("sess-morta").is_none());
    assert!(store.obter("sess-morta/agent-a2").is_none());
}

#[test]
fn projeto_pelo_clone() {
    let tmp = tempfile::tempdir().unwrap();
    let cofre = tmp.path().join("cofre");
    let clone_dir = tmp.path().join("Repos").join("Clonador");
    fs::create_dir_all(clone_dir.join("src")).unwrap();

    escrever_nota(
        &cofre,
        "Projetos/Clonador/Clonador de Projetos.md",
        &format!(
            "---\ntags:\n  - dev/projeto\n---\n# Clonador\n\n**Clone local:** `{}`\n",
            clone_dir.display()
        ),
    );
    // Nota comum sem tag dev/projeto não deve ser listada.
    escrever_nota(
        &cofre,
        "Notas/Rascunho.md",
        &format!(
            "**Clone local:** `{}`\n",
            tmp.path().join("Outro").display()
        ),
    );

    let rastreador = RastreadorProjetos::novo(cofre, vec![]);
    let lista = rastreador.listar();
    assert_eq!(lista.len(), 1);
    assert_eq!(lista[0].nome, "Clonador de Projetos");
    assert_eq!(lista[0].pasta, "Projetos/Clonador");
    assert_eq!(
        lista[0].caminho_nota,
        "Projetos/Clonador/Clonador de Projetos.md"
    );
    assert_eq!(lista[0].clone_path.as_deref(), Some(clone_dir.as_path()));

    // Comparação ignora barras e caixa (Windows).
    let subpasta_mista =
        format!("{}\\SRC", clone_dir.to_string_lossy().replace('/', "\\")).to_lowercase();
    assert_eq!(
        rastreador.resolver_cwd(&subpasta_mista),
        DecisaoCwd::Rastrear(MotivoRastreamento::Projeto(
            "Clonador de Projetos".to_string()
        ))
    );

    // Prefixo parecido não casa outro diretório irmão.
    let irmao = format!("{}-Outro", clone_dir.display());
    assert_eq!(rastreador.resolver_cwd(&irmao), DecisaoCwd::Fora);
}

#[test]
fn cwd_no_cofre_rastreia() {
    let tmp = tempfile::tempdir().unwrap();
    let cofre = tmp.path().join("MeuCofre");
    fs::create_dir_all(cofre.join("SubPasta")).unwrap();

    let rastreador = RastreadorProjetos::novo(cofre.clone(), vec![]);
    let cwd_cofre = cofre.to_string_lossy().to_uppercase();
    let cwd_sub = cofre.join("subpasta").to_string_lossy().replace('\\', "/");

    assert_eq!(
        rastreador.resolver_cwd(&cwd_cofre),
        DecisaoCwd::Rastrear(MotivoRastreamento::Cofre)
    );
    assert_eq!(
        rastreador.resolver_cwd(&cwd_sub),
        DecisaoCwd::Rastrear(MotivoRastreamento::Cofre)
    );
}

#[test]
fn cwd_em_pasta_acompanhada() {
    let tmp = tempfile::tempdir().unwrap();
    let cofre = tmp.path().join("Cofre");
    let acompanhada = tmp.path().join("WorkspaceExtra");
    fs::create_dir_all(&cofre).unwrap();
    fs::create_dir_all(acompanhada.join("servico")).unwrap();

    let rastreador = RastreadorProjetos::novo(cofre, vec![acompanhada.clone()]);
    let cwd = acompanhada
        .join("SERVICO")
        .to_string_lossy()
        .replace('/', "\\");

    assert_eq!(
        rastreador.resolver_cwd(&cwd),
        DecisaoCwd::Rastrear(MotivoRastreamento::Pasta)
    );
}

#[test]
fn cwd_fora_ignora() {
    let tmp = tempfile::tempdir().unwrap();
    let cofre = tmp.path().join("Cofre");
    let acompanhada = tmp.path().join("Acompanhada");
    let fora = tmp.path().join("QualquerOutra");
    fs::create_dir_all(&cofre).unwrap();
    fs::create_dir_all(&acompanhada).unwrap();
    fs::create_dir_all(&fora).unwrap();

    let rastreador = RastreadorProjetos::novo(cofre, vec![acompanhada]);
    assert_eq!(
        rastreador.resolver_cwd(&fora.to_string_lossy()),
        DecisaoCwd::Fora
    );
    assert_eq!(rastreador.resolver_cwd(""), DecisaoCwd::Fora);
}

#[test]
fn casa_projeto_por_nome_sem_acento() {
    let tmp = tempfile::tempdir().unwrap();
    let cofre = tmp.path().join("Cofre");
    escrever_nota(
        &cofre,
        "Projetos/Gestão Ágil.md",
        "---\ntags: [dev/projeto]\n---\n# Gestão Ágil\n",
    );

    let rastreador = RastreadorProjetos::novo(cofre, vec![]);
    assert_eq!(
        rastreador
            .por_nome("[[Projetos/Gestao Agil.md|Apelido]]")
            .map(|p| p.nome),
        Some("Gestão Ágil".to_string())
    );
    assert_eq!(
        rastreador.por_nome("  gestao   agil  ").map(|p| p.nome),
        Some("Gestão Ágil".to_string())
    );
    assert_eq!(
        rastreador.por_nome("GESTÃO ÁGIL").map(|p| p.nome),
        Some("Gestão Ágil".to_string())
    );
    assert!(rastreador.por_nome("Inexistente").is_none());
}

#[test]
fn casa_projeto_no_prompt_palavra_inteira() {
    let tmp = tempfile::tempdir().unwrap();
    let cofre = tmp.path().join("Cofre");
    escrever_nota(
        &cofre,
        "Projetos/Clonador de Projetos.md",
        "---\ntags: [dev/projeto]\n---\n",
    );
    escrever_nota(&cofre, "Projetos/AI.md", "---\ntags: [dev/projeto]\n---\n");
    escrever_nota(
        &cofre,
        "Projetos/AI Ecosystem.md",
        "---\ntags: [dev/projeto]\n---\n",
    );

    let rastreador = RastreadorProjetos::novo(cofre, vec![]);

    assert_eq!(
        rastreador
            .casar_no_texto("vamos mexer no clonador de projetos")
            .map(|p| p.nome),
        Some("Clonador de Projetos".to_string())
    );
    assert!(rastreador.casar_no_texto("clonador").is_none());
    assert_eq!(
        rastreador
            .casar_no_texto("ajustando o ai ecosystem agora")
            .map(|p| p.nome),
        Some("AI Ecosystem".to_string())
    );
    assert!(rastreador.casar_no_texto("usando AI2 e AIx").is_none());
}

#[test]
fn sugere_projeto_proximo() {
    let tmp = tempfile::tempdir().unwrap();
    let cofre = tmp.path().join("Cofre");
    escrever_nota(
        &cofre,
        "Projetos/Clonador de Projetos.md",
        "---\ntags: [dev/projeto]\n---\n",
    );
    escrever_nota(
        &cofre,
        "Projetos/Automação.md",
        "---\ntags: [dev/projeto]\n---\n",
    );
    escrever_nota(
        &cofre,
        "Projetos/Zebra.md",
        "---\ntags: [dev/projeto]\n---\n",
    );

    let rastreador = RastreadorProjetos::novo(cofre, vec![]);
    assert!(rastreador
        .sugerir("Clonador")
        .contains(&"Clonador de Projetos".to_string()));
    assert!(rastreador
        .sugerir("Automaao")
        .contains(&"Automação".to_string()));
    assert!(rastreador.sugerir("xyzabc123").is_empty());
}

#[test]
fn entidades_tickets_com_prefixos_da_nota() {
    let tmp = tempfile::tempdir().unwrap();
    let cofre = tmp.path().join("Cofre");
    escrever_nota(
        &cofre,
        "MCP/Prefixos de Projetos Jira.md",
        "| Prefixo | Projeto |\n| --- | --- |\n| `ATL` | Agile |\n| `DEVAT` | Dev |\n",
    );

    let prefixos = PrefixosJira::carregar(&cofre);
    assert!(prefixos.contem("ATL"));
    assert!(prefixos.contem("DEVAT"));

    let ent = extrair(
        &["DEVAT-45 e PR #36 com ATL-437, FOO-99 e UTF-8"],
        &prefixos,
        &[],
    );
    assert_eq!(ent.tickets, vec!["DEVAT-45", "ATL-437"]);
    assert_eq!(ent.prs, vec!["PR #36"]);
}

#[test]
fn entidades_sem_nota_usa_stopwords() {
    let tmp = tempfile::tempdir().unwrap();
    let cofre = tmp.path().join("CofreVazio");
    fs::create_dir_all(&cofre).unwrap();

    let prefixos = PrefixosJira::carregar(&cofre);
    assert!(prefixos.esta_vazio());

    let ent = extrair(
        &["Ver DEVAT-45 e ATL-437; ignorar UTF-8, SHA-256, ISO-8601 e GPT-4."],
        &prefixos,
        &[],
    );
    assert_eq!(ent.tickets, vec!["DEVAT-45", "ATL-437"]);
    assert!(!ent.tickets.contains(&"UTF-8".to_string()));
    assert!(!ent.tickets.contains(&"GPT-4".to_string()));
}

#[test]
fn entidades_prs_e_projetos() {
    let projetos = vec![
        Projeto {
            nome: "Clonador de Projetos".to_string(),
            pasta: "Projetos/Clonador".to_string(),
            caminho_nota: "Projetos/Clonador/Clonador de Projetos.md".to_string(),
            clone_path: None,
        },
        Projeto {
            nome: "Outro".to_string(),
            pasta: "Projetos/Outro".to_string(),
            caminho_nota: "Projetos/Outro/Outro.md".to_string(),
            clone_path: None,
        },
    ];
    let prefixos = PrefixosJira::de_conjunto(["DEVAT"]);

    let ent = extrair(
        &[
            "Vamos tratar o DEVAT-45 e o PR #36 no clonador de projetos",
            "Também ver PR#7 e DEVAT-45 de novo; clonador sozinho não conta.",
        ],
        &prefixos,
        &projetos,
    );
    assert_eq!(ent.tickets, vec!["DEVAT-45"]);
    assert_eq!(ent.prs, vec!["PR #36", "PR #7"]);
    assert_eq!(ent.projetos, vec!["Clonador de Projetos"]);

    let sem_nome_inteiro = extrair(&["clonador"], &prefixos, &projetos);
    assert!(sem_nome_inteiro.projetos.is_empty());
}

#[test]
fn mescla_entidades_sem_duplicar() {
    let existentes = Entidades {
        tickets: vec!["DEVAT-45".to_string(), "ATL-10".to_string()],
        prs: vec!["PR #36".to_string()],
        projetos: vec!["Beta".to_string(), "Alfa".to_string()],
    };
    let novas = Entidades {
        tickets: vec![
            "ATL-10".to_string(),
            "DEVAT-46".to_string(),
            "DEVAT-45".to_string(),
        ],
        prs: vec!["PR #36".to_string(), "PR #7".to_string()],
        projetos: vec!["Alfa".to_string(), "Gama".to_string()],
    };

    let combinado = mesclar(&existentes, &novas);
    assert_eq!(combinado.tickets, vec!["DEVAT-45", "ATL-10", "DEVAT-46"]);
    assert_eq!(combinado.prs, vec!["PR #36", "PR #7"]);
    assert_eq!(combinado.projetos, vec!["Beta", "Alfa", "Gama"]);
}
