//! Testes de integração do módulo nativo `ai-log-manager`, observadores, rotas e Inspector.

use std::collections::BTreeMap;
use std::fs::{self, File};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::thread;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use ai_ecosystem_core::compartilhado::ServicosCompartilhados;
use ai_ecosystem_core::config::{
    Config, ConfigKanban, ConfigLogs, ConfigScripts, ConfigTemplates, ModoLogs,
};
use ai_ecosystem_core::nativos::{ContextoModulo, FabricaModulo, ModuloNativo};
use ai_ecosystem_core::pastas::pasta_spool;
use ai_ecosystem_core::registro::RegistroUso;
use ai_ecosystem_core::rotas::Destino;
use ai_ecosystem_core::spool::{gravar_evento, EventoSpool};
use ai_ecosystem_core::uso::{BancoUso, FiltroChamadas, FiltroDiferencas};
use ai_ecosystem_logs::checkpoints::{Checkpoint, Checkpoints};
use ai_ecosystem_logs::observador::{classificar_caminho, AlvosObservador, Mensagem};
use ai_ecosystem_logs::sombra::comparar_com_cofre;
use ai_ecosystem_logs::{
    AlcaLogs, FabricaLogs, ModuloLogs, ARQUIVO_CHECKPOINTS, ARQUIVO_CHECKPOINTS_SOMBRA,
    CAMINHO_CHECKPOINTS_PLUGIN, MODULO, PASTA_LOGS, PASTA_SOMBRA,
};
use chrono::{Local, SecondsFormat, Utc};
use rusqlite::{params, Connection};
use serde_json::json;
use tempfile::TempDir;

struct Ambiente {
    _dir: TempDir,
    cofre: PathBuf,
    pasta_dados: PathBuf,
    pasta_claude: PathBuf,
    pasta_pessoal: PathBuf,
    home_antigravity: PathBuf,
    externo: PathBuf,
    servicos: Arc<ServicosCompartilhados>,
}

impl Ambiente {
    fn novo() -> Self {
        let dir = TempDir::new().expect("tempdir");
        let base = dir.path().to_path_buf();
        let cofre = base.join("cofre");
        let pasta_dados = base.join("dados");
        let pasta_pessoal = base.join("pessoal");
        let pasta_claude = pasta_pessoal.join(".claude");
        let home_antigravity = pasta_pessoal.join(".gemini/antigravity");
        let externo = base.join("externo");

        fs::create_dir_all(cofre.join("Knowledge/Logs")).expect("criar pasta memoria");
        fs::create_dir_all(&pasta_dados).expect("criar pasta dados");
        fs::create_dir_all(pasta_claude.join("projects/proj")).expect("criar projects");
        fs::create_dir_all(pasta_claude.join("sessions")).expect("criar sessions");
        fs::create_dir_all(home_antigravity.join("brain")).expect("criar brain");
        fs::create_dir_all(home_antigravity.join("conversations")).expect("criar conversations");
        fs::create_dir_all(&externo).expect("criar externo");

        let mut env = Self {
            _dir: dir,
            cofre,
            pasta_dados,
            pasta_claude,
            pasta_pessoal,
            home_antigravity,
            externo,
            servicos: ServicosCompartilhados::novo(),
        };
        env.salvar_config(true);
        env
    }

    fn salvar_config(&mut self, observar_arquivos: bool) {
        let cfg = Config {
            versao: 1,
            pasta_cofre: self.cofre.clone(),
            porta: 0,
            senha_hash: String::from("teste"),
            retencao_dias: 7,
            limite_resposta: 20_000,
            porta_plugin: None,
            pastas_projeto: None,
            pastas_indexadas: Vec::new(),
            logs: ConfigLogs {
                modo: ModoLogs::Ativo,
                observar_arquivos,
                debounce_segundos: 0,
                pastas_acompanhadas: Vec::new(),
                raiz_projetos: "Projetos".to_string(),
                pasta_logs_projeto: "Logs".to_string(),
                pasta_claude: Some(self.pasta_claude.clone()),
                reconciliar_ultimos_dias: 7,
            },
            scripts: ConfigScripts::default(),
            kanban: ConfigKanban::default(),
            templates: ConfigTemplates::default(),
            animacoes: Default::default(),
            sticky: Default::default(),
            ordem_modulos: Vec::new(),
            caminhos: Default::default(),
            verificar_atualizacoes_ao_abrir: true,
            modo_desenvolvedor: false,
        };
        cfg.salvar(&self.pasta_dados).expect("salvar config");
    }

    fn contexto(&self) -> ContextoModulo {
        ContextoModulo {
            pasta_cofre: self.cofre.clone(),
            pasta_dados: self.pasta_dados.clone(),
            pastas_projeto: Vec::new(),
            limite_resposta: 20_000,
            chave: None,
            aprovacoes: None,
            espera_aprovacao: Duration::from_secs(5),
            servicos: Arc::clone(&self.servicos),
        }
    }

    fn abrir(&self) -> (Arc<AlcaLogs>, FabricaLogs, Arc<ModuloLogs>) {
        let alca = AlcaLogs::nova();
        let fabrica = FabricaLogs {
            alca: Arc::clone(&alca),
        };
        let modulo = fabrica
            .abrir_com_pessoal(&self.contexto(), self.pasta_pessoal.clone())
            .expect("abrir ModuloLogs");
        (alca, fabrica, modulo)
    }

    fn ativar_inspector(&self) -> (RegistroUso, PathBuf) {
        let banco_path = self.pasta_dados.join("uso.db");
        let reg = RegistroUso::iniciar(&banco_path).expect("iniciar RegistroUso");
        self.servicos.definir_registro(Some(reg.registrador()));
        (reg, banco_path)
    }

    fn escrever_transcript(
        &self,
        arquivo: &str,
        sessao: &str,
        texto_u: &str,
        texto_a: &str,
    ) -> PathBuf {
        let caminho = self.pasta_claude.join("projects/proj").join(arquivo);
        fs::create_dir_all(caminho.parent().expect("pai")).expect("criar pai");
        let conteudo = montar_transcript_simples(sessao, &self.cofre, texto_u, texto_a);
        fs::write(&caminho, conteudo).expect("escrever transcript");
        caminho
    }

    fn escrever_transcript_externo(
        &self,
        arquivo: &str,
        sessao: &str,
        texto_u: &str,
        texto_a: &str,
    ) -> PathBuf {
        let caminho = self.externo.join(arquivo);
        let conteudo = montar_transcript_simples(sessao, &self.cofre, texto_u, texto_a);
        fs::write(&caminho, conteudo).expect("escrever transcript externo");
        caminho
    }

    fn caminho_cp_servico(&self) -> PathBuf {
        self.pasta_dados.join(PASTA_LOGS).join(ARQUIVO_CHECKPOINTS)
    }

    fn caminho_cp_sombra(&self) -> PathBuf {
        self.pasta_dados
            .join(PASTA_LOGS)
            .join(ARQUIVO_CHECKPOINTS_SOMBRA)
    }

    fn pasta_sombra(&self) -> PathBuf {
        self.pasta_dados.join(PASTA_SOMBRA)
    }
}

fn agora_iso() -> String {
    Utc::now().to_rfc3339_opts(SecondsFormat::Millis, true)
}

fn agora_menos_segundos_iso(segs: i64) -> String {
    let ts = Utc::now() - chrono::Duration::seconds(segs);
    ts.to_rfc3339_opts(SecondsFormat::Millis, true)
}

fn montar_transcript_simples(sessao: &str, cwd: &Path, texto_u: &str, texto_a: &str) -> String {
    let t1 = agora_menos_segundos_iso(60);
    let t2 = agora_menos_segundos_iso(30);
    montar_transcript_com_datas(sessao, cwd, texto_u, texto_a, &t1, &t2)
}

fn montar_transcript_com_datas(
    sessao: &str,
    cwd: &Path,
    texto_u: &str,
    texto_a: &str,
    t1: &str,
    t2: &str,
) -> String {
    let u = json!({
        "type": "user",
        "timestamp": t1,
        "sessionId": sessao,
        "cwd": cwd.to_string_lossy(),
        "message": { "role": "user", "content": texto_u }
    });
    let a = json!({
        "type": "assistant",
        "timestamp": t2,
        "sessionId": sessao,
        "message": {
            "role": "assistant",
            "stop_reason": "end_turn",
            "content": [{ "type": "text", "text": texto_a }]
        }
    });
    format!("{u}\n{a}\n")
}

fn esperar<F: FnMut() -> bool>(limite: Duration, mut condicao: F) {
    let inicio = Instant::now();
    loop {
        if condicao() {
            return;
        }
        if inicio.elapsed() >= limite {
            panic!("tempo esgotado esperando condição após {limite:?}");
        }
        thread::sleep(Duration::from_millis(50));
    }
}

fn listar_md(raiz: &Path) -> Vec<String> {
    let mut saida = Vec::new();
    coletar_md(raiz, raiz, &mut saida);
    saida.sort();
    saida
}

fn coletar_md(raiz: &Path, atual: &Path, saida: &mut Vec<String>) {
    let Ok(entradas) = fs::read_dir(atual) else {
        return;
    };
    for ent in entradas.flatten() {
        let p = ent.path();
        if p.is_dir() {
            coletar_md(raiz, &p, saida);
        } else if p
            .extension()
            .and_then(|e| e.to_str())
            .is_some_and(|e| e.eq_ignore_ascii_case("md"))
        {
            if let Ok(rel) = p.strip_prefix(raiz) {
                saida.push(rel.to_string_lossy().replace('\\', "/"));
            }
        }
    }
}

fn snapshot_arvore(raiz: &Path) -> BTreeMap<String, Vec<u8>> {
    let mut mapa = BTreeMap::new();
    coletar_arvore(raiz, raiz, &mut mapa);
    mapa
}

fn coletar_arvore(raiz: &Path, atual: &Path, mapa: &mut BTreeMap<String, Vec<u8>>) {
    let Ok(entradas) = fs::read_dir(atual) else {
        return;
    };
    for ent in entradas.flatten() {
        let p = ent.path();
        if p.is_dir() {
            coletar_arvore(raiz, &p, mapa);
        } else if p.is_file() {
            if let Ok(rel) = p.strip_prefix(raiz) {
                let chave = rel.to_string_lossy().replace('\\', "/");
                mapa.insert(chave, fs::read(&p).expect("ler arquivo"));
            }
        }
    }
}

fn caminho_para_uri(p: &Path) -> String {
    let bruto = p.to_string_lossy().replace('\\', "/");
    let sem_unc = bruto.strip_prefix("//?/").unwrap_or(&bruto);
    let com_espaco = sem_unc.replace(' ', "%20");
    if com_espaco.starts_with('/') {
        format!("file://{com_espaco}")
    } else if com_espaco.as_bytes().get(1) == Some(&b':') {
        format!("file:///{}%3A{}", &com_espaco[..1], &com_espaco[2..])
    } else {
        format!("file:///{com_espaco}")
    }
}

fn criar_resumo_antigravity(home: &Path, id: &str, workspace: &Path) {
    let caminho = home.join("conversation_summaries.db");
    let conn = Connection::open(&caminho).expect("abrir conversation_summaries.db");
    conn.execute_batch(
        "CREATE TABLE IF NOT EXISTS conversation_summaries (
            conversation_id text,
            title text,
            workspace_uris text,
            last_modified_time text,
            nesting_depth integer,
            parent_conversation_id text
        );",
    )
    .expect("criar tabela conversation_summaries");
    let uris = serde_json::to_string(&vec![caminho_para_uri(workspace)]).expect("json uris");
    conn.execute(
        "INSERT INTO conversation_summaries VALUES (?1, ?2, ?3, ?4, 0, '')",
        params![id, "Sessão Antigravity", uris, "2026-10-21 15:00:00+00:00"],
    )
    .expect("inserir resumo");
}

#[test]
fn modulo_sem_tools_e_estado() {
    let env = Ambiente::novo();
    let alca = AlcaLogs::nova();
    let fabrica = FabricaLogs {
        alca: Arc::clone(&alca),
    };

    assert_eq!(fabrica.modulo(), MODULO);
    let modulo_dyn = fabrica
        .abrir(&env.contexto())
        .expect("abrir via FabricaModulo");
    assert_eq!(modulo_dyn.modulo(), "ai-log-manager");
    assert!(modulo_dyn.tools().is_empty());
    assert!(modulo_dyn.oculta_tools_do_plugin());

    let rt = tokio::runtime::Runtime::new().expect("runtime tokio");
    let resp = rt.block_on(modulo_dyn.chamar("logs_qualquer", json!({})));
    assert_eq!(resp["isError"], json!(true));

    let estado = modulo_dyn.estado();
    assert_eq!(estado["rota"], json!("servico"));
    assert_eq!(estado["ativo"], json!(false));
    assert_eq!(estado["modo"], json!("ativo"));
    assert_eq!(estado["observando"], json!(false));
    assert_eq!(estado["rastreadas"], json!(0));
    assert_eq!(estado["ignoradas"], json!(0));
    assert!(estado["ultima_reconciliacao"].is_null());
    assert!(estado["ultimo_erro"].is_null());
    assert!(estado["pasta_saida"].is_null());
    assert_eq!(alca.estado(), Some(estado));

    fabrica.fechar();
    assert!(alca.obter().is_none());
}

#[test]
fn rota_plugin_nao_escreve() {
    let env = Ambiente::novo();
    env.escrever_transcript("ses-plugin.jsonl", "ses-plugin", "Pergunta", "Resposta");
    let (_alca, _fabrica, modulo) = env.abrir();

    modulo.rota_mudou(Destino::Plugin);
    thread::sleep(Duration::from_millis(200));

    assert!(listar_md(&env.cofre).is_empty());
    assert!(listar_md(&env.pasta_sombra()).is_empty());
    assert!(!env.caminho_cp_servico().exists());
    assert!(!env.caminho_cp_sombra().exists());

    let estado = modulo.estado();
    assert_eq!(estado["rota"], json!("plugin"));
    assert_eq!(estado["ativo"], json!(false));
    assert_eq!(estado["observando"], json!(false));
    assert!(estado["pasta_saida"].is_null());
}

#[test]
fn rota_sombra_escreve_so_na_pasta_sombra() {
    let env = Ambiente::novo();
    let antes_cofre = snapshot_arvore(&env.cofre);
    env.escrever_transcript(
        "ses-sombra.jsonl",
        "ses-sombra",
        "Pergunta sombra",
        "Resposta sombra",
    );

    let (_alca, _fabrica, modulo) = env.abrir();
    modulo.rota_mudou(Destino::Sombra);

    esperar(Duration::from_secs(10), || {
        !listar_md(&env.pasta_sombra()).is_empty() && env.caminho_cp_sombra().exists()
    });

    assert_eq!(snapshot_arvore(&env.cofre), antes_cofre);
    assert!(!env.caminho_cp_servico().exists());

    let estado = modulo.estado();
    assert_eq!(estado["rota"], json!("sombra"));
    assert_eq!(estado["ativo"], json!(true));
    assert_eq!(estado["observando"], json!(true));
    assert_eq!(
        estado["pasta_saida"],
        json!(env.pasta_sombra().to_string_lossy())
    );
}

#[test]
fn rota_servico_escreve_no_cofre() {
    let env = Ambiente::novo();
    env.escrever_transcript(
        "ses-srv.jsonl",
        "ses-srv",
        "Pergunta serviço",
        "Resposta serviço",
    );

    let (_alca, _fabrica, modulo) = env.abrir();
    modulo.rota_mudou(Destino::Servico);

    esperar(Duration::from_secs(10), || {
        listar_md(&env.cofre)
            .iter()
            .any(|p| p.starts_with("Knowledge/Logs/") && p != "Knowledge/Logs/Memória Claude.md")
            && env.caminho_cp_servico().exists()
            && modulo.estado()["ultima_reconciliacao"].is_string()
    });

    assert!(!env.pasta_sombra().exists());
    assert!(!env.caminho_cp_sombra().exists());

    let estado = modulo.estado();
    assert_eq!(estado["rota"], json!("servico"));
    assert_eq!(estado["ativo"], json!(true));
    assert_eq!(estado["observando"], json!(true));
    assert_eq!(estado["pasta_saida"], json!(env.cofre.to_string_lossy()));
}

#[test]
fn troca_de_rota_para_o_motor() {
    let env = Ambiente::novo();
    env.escrever_transcript("ses-1.jsonl", "ses-1", "Primeira", "Ok 1");

    let (_alca, _fabrica, modulo) = env.abrir();
    modulo.rota_mudou(Destino::Servico);

    esperar(Duration::from_secs(10), || {
        listar_md(&env.cofre)
            .iter()
            .any(|p| p.starts_with("Knowledge/Logs/") && p != "Knowledge/Logs/Memória Claude.md")
    });

    modulo.rota_mudou(Destino::Plugin);
    let estado_plugin = modulo.estado();
    assert_eq!(estado_plugin["rota"], json!("plugin"));
    assert_eq!(estado_plugin["ativo"], json!(false));
    assert_eq!(estado_plugin["observando"], json!(false));
    assert!(estado_plugin["pasta_saida"].is_null());
    assert!(env.caminho_cp_servico().exists());

    let snapshot_pos_plugin = snapshot_arvore(&env.cofre);
    env.escrever_transcript("ses-2.jsonl", "ses-2", "Segunda", "Ok 2");
    thread::sleep(Duration::from_millis(250));
    assert_eq!(snapshot_arvore(&env.cofre), snapshot_pos_plugin);

    modulo.rota_mudou(Destino::Sombra);
    esperar(Duration::from_secs(10), || {
        listar_md(&env.pasta_sombra()).len() >= 2 && env.caminho_cp_sombra().exists()
    });
    assert_eq!(snapshot_arvore(&env.cofre), snapshot_pos_plugin);
}

#[test]
fn spool_e_consumido_com_app_aberto() {
    let env = Ambiente::novo();
    let (_alca, _fabrica, modulo) = env.abrir();
    modulo.rota_mudou(Destino::Servico);

    esperar(Duration::from_secs(10), || {
        modulo.estado()["observando"] == json!(true)
            && modulo.estado()["ultima_reconciliacao"].is_string()
    });

    let transcript_ext = env.escrever_transcript_externo(
        "ses-spool-live.jsonl",
        "ses-spool-live",
        "Via spool",
        "Ok",
    );
    let spool = pasta_spool(&env.pasta_dados);
    gravar_evento(
        &spool,
        &EventoSpool {
            evento: "Stop".to_string(),
            sessao: "ses-spool-live".to_string(),
            cwd: Some(env.cofre.to_string_lossy().into_owned()),
            transcript_path: Some(transcript_ext.to_string_lossy().into_owned()),
            recebido_em: agora_iso(),
            agente: None,
        },
    )
    .expect("gravar evento spool");

    esperar(Duration::from_secs(10), || {
        let sem_json = fs::read_dir(&spool)
            .expect("read_dir spool")
            .flatten()
            .filter(|e| e.path().extension().and_then(|s| s.to_str()) == Some("json"))
            .count()
            == 0;
        let tem_nota = listar_md(&env.cofre)
            .iter()
            .any(|p| p.starts_with("Knowledge/Logs/") && p != "Knowledge/Logs/Memória Claude.md");
        sem_json && tem_nota
    });
}

#[test]
fn spool_acumulado_e_consumido_ao_abrir() {
    let env = Ambiente::novo();
    let transcript_ext = env.escrever_transcript_externo(
        "ses-spool-boot.jsonl",
        "ses-spool-boot",
        "Antes de abrir",
        "Ok boot",
    );
    let spool = pasta_spool(&env.pasta_dados);
    gravar_evento(
        &spool,
        &EventoSpool {
            evento: "Stop".to_string(),
            sessao: "ses-spool-boot".to_string(),
            cwd: Some(env.cofre.to_string_lossy().into_owned()),
            transcript_path: Some(transcript_ext.to_string_lossy().into_owned()),
            recebido_em: agora_iso(),
            agente: None,
        },
    )
    .expect("gravar evento spool acumulado");

    let (_alca, _fabrica, modulo) = env.abrir();
    modulo.rota_mudou(Destino::Servico);

    esperar(Duration::from_secs(10), || {
        let sem_json = fs::read_dir(&spool)
            .expect("read_dir spool")
            .flatten()
            .filter(|e| e.path().extension().and_then(|s| s.to_str()) == Some("json"))
            .count()
            == 0;
        let tem_nota = listar_md(&env.cofre)
            .iter()
            .any(|p| p.starts_with("Knowledge/Logs/") && p != "Knowledge/Logs/Memória Claude.md");
        sem_json && tem_nota
    });
}

#[test]
fn observador_detecta_jsonl_novo() {
    let env = Ambiente::novo();
    let (_alca, _fabrica, modulo) = env.abrir();
    modulo.rota_mudou(Destino::Servico);

    esperar(Duration::from_secs(10), || {
        modulo.estado()["observando"] == json!(true)
            && modulo.estado()["ultima_reconciliacao"].is_string()
    });
    assert!(listar_md(&env.cofre)
        .iter()
        .all(|p| !p.starts_with("Knowledge/Logs/") || p == "Knowledge/Logs/Memória Claude.md"));

    env.escrever_transcript(
        "ses-live-obs.jsonl",
        "ses-live-obs",
        "Criado ao vivo",
        "Detectado pelo notify",
    );

    esperar(Duration::from_secs(10), || {
        listar_md(&env.cofre).iter().any(|p| {
            p.starts_with("Knowledge/Logs/")
                && p != "Knowledge/Logs/Memória Claude.md"
                && fs::read_to_string(env.cofre.join(p))
                    .map(|c| c.contains("ses-live-obs"))
                    .unwrap_or(false)
        })
    });
}

#[test]
fn observador_detecta_antigravity() {
    let env = Ambiente::novo();
    let id = "conv-obs-gemini";
    criar_resumo_antigravity(&env.home_antigravity, id, &env.cofre);

    let (_alca, _fabrica, modulo) = env.abrir();
    modulo.rota_mudou(Destino::Servico);

    esperar(Duration::from_secs(10), || {
        modulo.estado()["observando"] == json!(true)
            && modulo.estado()["ultima_reconciliacao"].is_string()
    });

    let t1 = agora_menos_segundos_iso(60);
    let t2 = agora_menos_segundos_iso(30);
    let jsonl = format!(
        "{}\n{}\n",
        json!({
            "step_index": 0,
            "source": "USER_EXPLICIT",
            "type": "USER_INPUT",
            "status": "DONE",
            "created_at": t1,
            "content": "<USER_REQUEST>Teste observador Antigravity</USER_REQUEST>"
        }),
        json!({
            "step_index": 1,
            "source": "MODEL",
            "type": "PLANNER_RESPONSE",
            "status": "DONE",
            "created_at": t2,
            "content": "Detectado no Antigravity.",
            "tool_calls": []
        })
    );
    let caminho_t = env
        .home_antigravity
        .join("brain")
        .join(id)
        .join(".system_generated/logs/transcript_full.jsonl");
    fs::create_dir_all(caminho_t.parent().expect("pai")).expect("criar pasta logs");
    fs::write(&caminho_t, jsonl).expect("escrever transcript_full");

    esperar(Duration::from_secs(10), || {
        listar_md(&env.cofre).iter().any(|p| {
            p.starts_with("Knowledge/Logs/")
                && p != "Knowledge/Logs/Memória Claude.md"
                && fs::read_to_string(env.cofre.join(p))
                    .map(|c| c.contains(id) && c.contains("  - gemini"))
                    .unwrap_or(false)
        })
    });
}

#[test]
fn classificar_caminho_mapeia_arquivos() {
    let base = PathBuf::from(r"C:\tmp\teste-logs");
    let projetos = base.join(r".claude\projects");
    let home = base.join(r".gemini\antigravity");
    let spool = base.join(r"dados\logs\spool");
    let alvos = AlvosObservador {
        projetos_claude: projetos.clone(),
        homes_antigravity: vec![home.clone()],
        spool: spool.clone(),
    };

    let t_principal = projetos.join("proj-a").join("sess-1.jsonl");
    assert_eq!(
        classificar_caminho(&alvos, &t_principal),
        Some(Mensagem::Transcript(t_principal.clone()))
    );

    let t_subagente = projetos
        .join("proj-a")
        .join("sess-1")
        .join("subagents")
        .join("agent-xyz.jsonl");
    assert_eq!(
        classificar_caminho(&alvos, &t_subagente),
        Some(Mensagem::Transcript(t_principal))
    );

    let meta_sub = projetos
        .join("proj-a")
        .join("sess-1")
        .join("subagents")
        .join("agent-xyz.meta.json");
    assert_eq!(classificar_caminho(&alvos, &meta_sub), None);

    let ag_jsonl = home
        .join("brain")
        .join("conv-1")
        .join(".system_generated")
        .join("logs")
        .join("transcript_full.jsonl");
    assert_eq!(
        classificar_caminho(&alvos, &ag_jsonl),
        Some(Mensagem::Antigravity(Some("conv-1".to_string())))
    );

    let ag_db = home.join("conversations").join("conv-2.db");
    assert_eq!(
        classificar_caminho(&alvos, &ag_db),
        Some(Mensagem::Antigravity(Some("conv-2".to_string())))
    );

    let ag_wal = home.join("conversations").join("conv-2.db-wal");
    assert_eq!(
        classificar_caminho(&alvos, &ag_wal),
        Some(Mensagem::Antigravity(Some("conv-2".to_string())))
    );

    let ev_spool = spool.join("173000000000000-abc123.json");
    assert_eq!(
        classificar_caminho(&alvos, &ev_spool),
        Some(Mensagem::Spool)
    );

    let tmp_spool = spool.join("173000000000000-abc123.json.tmp");
    assert_eq!(classificar_caminho(&alvos, &tmp_spool), None);
    assert_eq!(classificar_caminho(&alvos, &base.join("outro.md")), None);
}

#[test]
fn importa_checkpoints_na_primeira_abertura_em_servico() {
    let env = Ambiente::novo();
    let caminho_t = env.escrever_transcript("ses-legada.jsonl", "ses-legada", "Antiga", "Feita");
    let meta = fs::metadata(&caminho_t).expect("metadados transcript");
    let mtime_ms = meta
        .modified()
        .ok()
        .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
        .map_or(0, |d| u64::try_from(d.as_millis()).unwrap_or(u64::MAX));

    let caminho_plugin = env.cofre.join(CAMINHO_CHECKPOINTS_PLUGIN);
    let mut cp_plugin = Checkpoints::vazio(&caminho_plugin);
    cp_plugin.definir(
        "ses-legada",
        Checkpoint {
            sessao: "ses-legada".to_string(),
            host_session_id: "ses-legada".to_string(),
            caminho_transcript: caminho_t.to_string_lossy().into_owned(),
            offset: meta.len(),
            mtime_ms: mtime_ms as f64,
            nota_log: Some("Knowledge/Logs/NotaLegada.md".to_string()),
            ..Checkpoint::default()
        },
    );
    cp_plugin.salvar().expect("salvar checkpoints plugin");
    fs::write(
        env.cofre.join("Knowledge/Logs/NotaLegada.md"),
        "---\nsessao: ses-legada\n---\n# Nota Legada\n",
    )
    .expect("escrever nota legada");

    let (_alca, _fabrica, modulo) = env.abrir();
    modulo.rota_mudou(Destino::Sombra);
    esperar(Duration::from_secs(10), || env.caminho_cp_sombra().exists());

    let (cp_sombra, _) = Checkpoints::carregar(env.caminho_cp_sombra());
    let imported_in_sombra = cp_sombra
        .obter("ses-legada")
        .and_then(|c| c.nota_log.as_deref())
        == Some("Knowledge/Logs/NotaLegada.md");
    assert!(
        !imported_in_sombra,
        "modo sombra não deve importar checkpoints do plugin"
    );
    assert!(!env.caminho_cp_servico().exists());

    modulo.rota_mudou(Destino::Servico);
    esperar(Duration::from_secs(10), || {
        modulo.estado()["ultima_reconciliacao"].is_string() && env.caminho_cp_servico().exists()
    });

    let (cp_servico, _) = Checkpoints::carregar(env.caminho_cp_servico());
    let cp = cp_servico
        .obter("ses-legada")
        .expect("checkpoint legado importado em servico");
    assert_eq!(cp.nota_log.as_deref(), Some("Knowledge/Logs/NotaLegada.md"));

    let notas_criadas: Vec<String> = listar_md(&env.cofre)
        .into_iter()
        .filter(|p| {
            p.starts_with("Knowledge/Logs/")
                && p != "Knowledge/Logs/Memória Claude.md"
                && p != "Knowledge/Logs/NotaLegada.md"
        })
        .collect();
    assert!(
        notas_criadas.is_empty(),
        "não deve duplicar nota já apontada pelo checkpoint importado: {notas_criadas:?}"
    );
}

#[test]
fn sombra_registra_diferenca_no_inspector() {
    let env = Ambiente::novo();
    let (_reg, uso_db) = env.ativar_inspector();

    let t1_dt = Utc::now() - chrono::Duration::seconds(60);
    let t2_dt = Utc::now() - chrono::Duration::seconds(30);
    let t1 = t1_dt.to_rfc3339_opts(SecondsFormat::Millis, true);
    let t2 = t2_dt.to_rfc3339_opts(SecondsFormat::Millis, true);
    let carimbo = t1_dt
        .with_timezone(&Local)
        .format("%d/%m/%Y - %H:%M")
        .to_string();

    fs::write(
        env.cofre.join("Knowledge/Logs/SessaoDiff.md"),
        format!(
            "---\nsessao: ses-diff-1\n---\n\n# Sessao Diff\n\n## {carimbo} - Entrada antiga\n\n**Solicitação:** Pergunta igual\n\n**Resposta:** Resposta antiga do plugin\n"
        ),
    )
    .expect("escrever nota no cofre");

    let caminho_t = env.pasta_claude.join("projects/proj/ses-diff-1.jsonl");
    fs::write(
        &caminho_t,
        montar_transcript_com_datas(
            "ses-diff-1",
            &env.cofre,
            "Pergunta igual",
            "Resposta nova do app",
            &t1,
            &t2,
        ),
    )
    .expect("escrever transcript diff");

    let (_alca, _fabrica, modulo) = env.abrir();
    modulo.rota_mudou(Destino::Sombra);

    esperar(Duration::from_secs(10), || {
        let Ok(banco) = BancoUso::abrir(&uso_db) else {
            return false;
        };
        let Ok(difs) = banco.listar_diferencas(&FiltroDiferencas::default()) else {
            return false;
        };
        difs.iter().any(|d| d.tool == "logs:nota")
    });

    let banco = BancoUso::abrir(&uso_db).expect("abrir uso.db");
    let difs = banco
        .listar_diferencas(&FiltroDiferencas::default())
        .expect("listar diferenças");
    let dif = difs
        .iter()
        .find(|d| d.tool == "logs:nota")
        .expect("diferença registrada");
    assert_eq!(dif.agente.as_deref(), Some("claude"));
    assert_eq!(dif.sessao.as_deref(), Some("ses-diff-1"));
    assert!(dif.resumo.contains("1 de 1"));
    assert!(dif.plugin.contains("Resposta antiga do plugin"));
    assert!(dif.servico.contains("Resposta nova do app"));
}

#[test]
fn comparar_com_cofre_so_entradas_em_comum() {
    let dir = TempDir::new().expect("tempdir");
    let cofre = dir.path().join("cofre");
    let sombra = dir.path().join("sombra");
    let rel = "Knowledge/Logs/TesteComum.md";
    fs::create_dir_all(cofre.join("Knowledge/Logs")).expect("criar cofre");
    fs::create_dir_all(sombra.join("Knowledge/Logs")).expect("criar sombra");

    let entrada_a =
        "## 21/10/2026 - 10:00 - Só no cofre\n\n**Solicitação:** p0\n\n**Resposta:** r0\n";
    let entrada_b =
        "## 21/10/2026 - 11:00 - Em comum 1\n\n**Solicitação:** p1\n\n**Resposta:** r1\n";
    let entrada_c =
        "## 21/10/2026 - 12:00 - Em comum 2\n\n**Solicitação:** p2\n\n**Resposta:** r2\n";
    let entrada_d =
        "## 21/10/2026 - 13:00 - Só na sombra\n\n**Solicitação:** p3\n\n**Resposta:** r3\n";

    fs::write(
        cofre.join(rel),
        format!("---\nsessao: ses-comum\n---\n\n{entrada_a}\n{entrada_b}\n{entrada_c}"),
    )
    .expect("escrever nota cofre");
    fs::write(
        sombra.join(rel),
        format!("---\nsessao: ses-comum\n---\n\n{entrada_b}\n{entrada_c}\n{entrada_d}"),
    )
    .expect("escrever nota sombra igual");

    assert_eq!(comparar_com_cofre(&cofre, &sombra, rel), None);

    let entrada_b_dif =
        "## 21/10/2026 - 11:00 - Em comum 1\n\n**Solicitação:** p1\n\n**Resposta:** r1 alterada\n";
    fs::write(
        sombra.join(rel),
        format!("---\nsessao: ses-comum\n---\n\n{entrada_b_dif}\n{entrada_c}\n{entrada_d}"),
    )
    .expect("escrever nota sombra diferente");

    let dif = comparar_com_cofre(&cofre, &sombra, rel).expect("deve acusar diferença comum");
    assert!(dif.resumo.contains("1 de 2"));
    assert!(dif.resumo.contains("só no cofre: 1"));
    assert!(dif.resumo.contains("só na sombra: 1"));
    assert!(dif.cofre.contains("r1"));
    assert!(dif.sombra.contains("r1 alterada"));
    assert!(!dif.cofre.contains("r0"));
    assert!(!dif.sombra.contains("r3"));
}

#[test]
fn reconcilia_so_ultimos_dias() {
    let env = Ambiente::novo();
    env.escrever_transcript("ses-recente.jsonl", "ses-recente", "Recente", "Ok recente");

    let antigo = env.escrever_transcript("ses-antigo.jsonl", "ses-antigo", "Antigo", "Ok antigo");
    let dez_dias_atras = SystemTime::now()
        .checked_sub(Duration::from_secs(10 * 86_400))
        .unwrap_or(UNIX_EPOCH);
    let arq = File::options()
        .write(true)
        .open(&antigo)
        .expect("abrir antigo para ajustar mtime");
    arq.set_modified(dez_dias_atras)
        .expect("ajustar mtime para 10 dias atrás");
    drop(arq);

    let (alca, _fabrica, modulo) = env.abrir();
    modulo.rota_mudou(Destino::Servico);

    let rel = alca.reconciliar_agora(false);
    assert!(rel.erros.is_empty());

    esperar(Duration::from_secs(10), || {
        modulo.estado()["rastreadas"] == json!(1)
    });

    let notas: Vec<String> = listar_md(&env.cofre)
        .into_iter()
        .filter(|p| p.starts_with("Knowledge/Logs/") && p != "Knowledge/Logs/Memória Claude.md")
        .collect();
    assert_eq!(notas.len(), 1);
    let conteudo = fs::read_to_string(env.cofre.join(&notas[0])).expect("ler nota criada");
    assert!(conteudo.contains("ses-recente"));
    assert!(!conteudo.contains("ses-antigo"));
}

#[test]
fn inspector_registra_sincronizacao() {
    let env = Ambiente::novo();
    let (_reg, uso_db) = env.ativar_inspector();
    env.escrever_transcript(
        "ses-insp.jsonl",
        "ses-insp",
        "Pergunta inspector",
        "Resposta inspector",
    );

    let (_alca, _fabrica, modulo) = env.abrir();
    modulo.rota_mudou(Destino::Servico);

    esperar(Duration::from_secs(10), || {
        let Ok(banco) = BancoUso::abrir(&uso_db) else {
            return false;
        };
        let Ok(chamadas) = banco.listar(&FiltroChamadas::default()) else {
            return false;
        };
        chamadas
            .iter()
            .any(|c| c.tool == "logs:sincronizar" && c.sessao.as_deref() == Some("ses-insp"))
    });

    let banco = BancoUso::abrir(&uso_db).expect("abrir uso.db");
    let chamadas = banco
        .listar(&FiltroChamadas::default())
        .expect("listar chamadas");
    let chamada = chamadas
        .iter()
        .find(|c| c.tool == "logs:sincronizar" && c.sessao.as_deref() == Some("ses-insp"))
        .expect("chamada de sincronização registrada");
    assert_eq!(chamada.agente.as_deref(), Some("claude"));
    assert!(chamada.destino.starts_with("Knowledge/Logs/"));
    assert!(chamada.erro.is_none());
}
