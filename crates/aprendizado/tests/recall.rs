//! Testes ponta a ponta do Recall episódico (AIE-247) pela costura `ModuloNativo`, com fixtures
//! de transcripts dos quatro agentes (Claude Code, Antigravity, Codex e Grok Build) numa pasta
//! pessoal temporária. Nunca lê nem grava `~\.claude`, `~\.gemini`, `~\.cursor` ou `~\.codex`.

use std::fs;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Duration;

use ai_ecosystem_aprendizado::recall::consulta::{
    LIMITE_MENSAGEM, LIMITE_PREVIA_ARGUMENTOS, LIMITE_SAIDA_FERRAMENTA,
};
use ai_ecosystem_aprendizado::{ModuloAprendizado, OpcoesAbertura};
use ai_ecosystem_core::compartilhado::ServicosCompartilhados;
use ai_ecosystem_core::contrato::texto_do_resultado;
use ai_ecosystem_core::nativos::{ContextoChamadaNativa, ContextoModulo, ModuloNativo};
use chrono::{DateTime, Utc};
use serde_json::{json, Value};
use tempfile::TempDir;

const PALAVRA: &str = "zebrafinal";

struct Ambiente {
    _dir: TempDir,
    pessoal: PathBuf,
    cofre: PathBuf,
    dados: PathBuf,
    repo: PathBuf,
}

fn iso(d: DateTime<Utc>) -> String {
    d.to_rfc3339_opts(chrono::SecondsFormat::Millis, true)
}

fn escrever(caminho: &Path, linhas: &[Value]) {
    fs::create_dir_all(caminho.parent().unwrap()).unwrap();
    let texto: String = linhas.iter().map(|l| format!("{l}\n")).collect();
    fs::write(caminho, texto).unwrap();
}

/// Segredo inventado no formato de token do GitHub (montado em tempo de execução).
fn segredo() -> String {
    format!("ghp_{}", "Ab1".repeat(12))
}

impl Ambiente {
    fn novo() -> Self {
        let dir = TempDir::new().unwrap();
        let raiz = dir.path().to_path_buf();
        let pessoal = raiz.join("pessoal");
        let cofre = raiz.join("cofre");
        let dados = raiz.join("dados");
        let repo = raiz.join("repos").join("app");
        for p in [&pessoal, &cofre, &dados] {
            fs::create_dir_all(p).unwrap();
        }
        fs::create_dir_all(repo.join(".git")).unwrap();
        let amb = Self {
            _dir: dir,
            pessoal,
            cofre,
            dados,
            repo,
        };
        amb.fixtures();
        amb
    }

    fn contexto(&self) -> ContextoModulo {
        ContextoModulo {
            pasta_cofre: self.cofre.clone(),
            pasta_dados: self.dados.clone(),
            pastas_projeto: Vec::new(),
            limite_resposta: 200_000,
            chave: None,
            aprovacoes: None,
            espera_aprovacao: Duration::from_secs(5),
            servicos: ServicosCompartilhados::novo(),
        }
    }

    fn abrir(&self) -> Arc<ModuloAprendizado> {
        ModuloAprendizado::abrir_com(
            &self.contexto(),
            OpcoesAbertura {
                pasta_pessoal: Some(self.pessoal.clone()),
                segundo_plano: false,
                ..Default::default()
            },
        )
    }

    fn pasta_claude(&self) -> PathBuf {
        self.pessoal
            .join(".claude")
            .join("projects")
            .join("C--repos-app")
    }

    fn linha_claude(
        &self,
        id: &str,
        tipo: &str,
        quando: DateTime<Utc>,
        conteudo: Value,
        extra: Value,
    ) -> Value {
        let mut l = json!({
            "type": tipo,
            "timestamp": iso(quando),
            "sessionId": id,
            "cwd": self.repo.display().to_string(),
            "message": {"role": tipo, "content": conteudo},
        });
        if let Value::Object(m) = extra {
            for (k, v) in m {
                l[k] = v;
            }
        }
        if tipo == "assistant" {
            l["message"]["stop_reason"] = json!("end_turn");
        }
        l
    }

    fn fixtures(&self) {
        let agora = Utc::now();
        let h = |horas: i64| agora - chrono::Duration::hours(horas);
        let nada = json!({});

        // Claude Code interativo, com ferramentas, saída longa, Arquivo sensível e segredo.
        let comando_longo = format!("echo {PALAVRA} {}", "argumento ".repeat(60));
        let c1 = vec![
            self.linha_claude(
                "c1",
                "user",
                h(3),
                json!([{"type": "text", "text": format!("Como decidimos o índice do recall {PALAVRA}?")}]),
                json!({"entrypoint": "cli"}),
            ),
            self.linha_claude(
                "c1",
                "assistant",
                h(3),
                json!([{"type": "tool_use", "id": "t1", "name": "Bash", "input": {"command": "cat .env"}}]),
                nada.clone(),
            ),
            self.linha_claude(
                "c1",
                "user",
                h(3),
                json!([{"type": "tool_result", "tool_use_id": "t1", "content": "API_KEY=valorsupersecreto"}]),
                nada.clone(),
            ),
            self.linha_claude(
                "c1",
                "assistant",
                h(3),
                json!([{"type": "tool_use", "id": "t2", "name": "Bash", "input": {"command": comando_longo}}]),
                nada.clone(),
            ),
            self.linha_claude(
                "c1",
                "user",
                h(3),
                json!([{"type": "tool_result", "tool_use_id": "t2", "content": "s".repeat(5_000)}]),
                nada.clone(),
            ),
            self.linha_claude(
                "c1",
                "assistant",
                h(3),
                json!([{"type": "text", "text": format!("Decidimos SQLite FTS5 com bm25 ({PALAVRA}). Token usado: {}", segredo())}]),
                nada.clone(),
            ),
            self.linha_claude(
                "c1",
                "user",
                h(2),
                json!([{"type": "text", "text": format!("Agora um texto enorme {}", "palavra ".repeat(800))}]),
                nada.clone(),
            ),
            self.linha_claude(
                "c1",
                "assistant",
                h(2),
                json!([{"type": "text", "text": "Entendido."}]),
                nada.clone(),
            ),
        ];
        escrever(&self.pasta_claude().join("c1.jsonl"), &c1);

        // Subagente do c1.
        let sub = vec![
            self.linha_claude(
                "c1",
                "user",
                h(3),
                json!([{"type": "text", "text": format!("Subtarefa sobre {PALAVRA}")}]),
                json!({"isSidechain": true}),
            ),
            self.linha_claude(
                "c1",
                "assistant",
                h(3),
                json!([{"type": "text", "text": format!("Feito {PALAVRA} no subagente")}]),
                json!({"isSidechain": true}),
            ),
        ];
        escrever(
            &self
                .pasta_claude()
                .join("c1")
                .join("subagents")
                .join("agent-sub1.jsonl"),
            &sub,
        );

        // Claude Code automação (SDK), muito relevante, mas deve vir depois das interativas.
        let c2 = vec![
            self.linha_claude(
                "c2",
                "user",
                h(1),
                json!([{"type": "text", "text": format!("{PALAVRA} {PALAVRA} {PALAVRA} automação")}]),
                json!({"entrypoint": "sdk-cli"}),
            ),
            self.linha_claude(
                "c2",
                "assistant",
                h(1),
                json!([{"type": "text", "text": format!("{PALAVRA} {PALAVRA}")}]),
                json!({"entrypoint": "sdk-cli"}),
            ),
        ];
        escrever(&self.pasta_claude().join("c2.jsonl"), &c2);

        // Claude Code antigo (30 dias), para os filtros de tempo.
        let antigo = agora - chrono::Duration::days(30);
        let c3 = vec![
            self.linha_claude(
                "c3",
                "user",
                antigo,
                json!([{"type": "text", "text": format!("Decisão antiga {PALAVRA}")}]),
                json!({"entrypoint": "cli"}),
            ),
            self.linha_claude(
                "c3",
                "assistant",
                antigo,
                json!([{"type": "text", "text": "Ok antigo."}]),
                nada.clone(),
            ),
        ];
        escrever(&self.pasta_claude().join("c3.jsonl"), &c3);

        // Antigravity.
        let ag = vec![
            json!({"step_index": 0, "source": "USER_EXPLICIT", "type": "USER_INPUT", "status": "DONE",
                "created_at": iso(h(4)),
                "content": format!("<USER_REQUEST>\nPergunta no Antigravity sobre {PALAVRA}\n</USER_REQUEST>")}),
            json!({"step_index": 1, "source": "MODEL", "type": "PLANNER_RESPONSE", "status": "DONE",
                "created_at": iso(h(4)), "content": format!("Resposta do Antigravity {PALAVRA}"),
                "tool_calls": [{"name": "run_command", "args": {"CommandLine": "cargo test"}}]}),
            json!({"step_index": 2, "source": "SYSTEM", "type": "GENERIC", "status": "DONE",
                "created_at": iso(h(4)), "content": "testes passaram"}),
        ];
        escrever(
            &self
                .pessoal
                .join(".gemini")
                .join("antigravity")
                .join("brain")
                .join("a1")
                .join(".system_generated")
                .join("logs")
                .join("transcript_full.jsonl"),
            &ag,
        );

        // Grok Build.
        let gk = vec![
            json!({"role": "user", "message": {"content": [{"type": "text",
                "text": format!("<user_query>\nPergunta no Grok sobre {PALAVRA}\n</user_query>")}]}}),
            json!({"role": "assistant", "message": {"content": [{"type": "text", "text": format!("Grok responde {PALAVRA}")}]}}),
        ];
        escrever(
            &self
                .pessoal
                .join(".cursor")
                .join("projects")
                .join("c-repos-app")
                .join("agent-transcripts")
                .join("g1")
                .join("g1.jsonl"),
            &gk,
        );

        // Codex interativo e Codex `exec` (automação).
        let codex = |id: &str, origem: &str, texto: &str| -> Vec<Value> {
            vec![
                json!({"timestamp": iso(h(5)), "type": "session_meta", "payload": {"id": id,
                    "cwd": self.repo.display().to_string(), "source": origem, "originator": "codex"}}),
                json!({"timestamp": iso(h(5)), "type": "event_msg", "payload": {"type": "item_completed",
                    "item": {"type": "UserMessage", "content": [{"type": "text", "text": texto}]}}}),
                json!({"timestamp": iso(h(5)), "type": "event_msg", "payload": {"type": "item_completed",
                    "item": {"type": "CommandExecution", "command": ["git status"]}}}),
                json!({"timestamp": iso(h(5)), "type": "event_msg", "payload": {"type": "item_completed",
                    "item": {"type": "AgentMessage", "content": [{"type": "Text", "text": format!("Codex fez {PALAVRA}")}]}}}),
                json!({"timestamp": iso(h(5)), "type": "event_msg", "payload": {"type": "task_complete"}}),
            ]
        };
        let pasta_codex = self
            .pessoal
            .join(".codex")
            .join("sessions")
            .join("2026")
            .join("12")
            .join("21");
        escrever(
            &pasta_codex
                .join("rollout-2026-12-21T10-00-00-01a00000-0000-7000-8000-000000000001.jsonl"),
            &codex(
                "01a00000-0000-7000-8000-000000000001",
                "vscode",
                &format!("Pergunta no Codex sobre {PALAVRA}"),
            ),
        );
        escrever(
            &pasta_codex
                .join("rollout-2026-12-21T11-00-00-01a00000-0000-7000-8000-000000000002.jsonl"),
            &codex(
                "01a00000-0000-7000-8000-000000000002",
                "exec",
                &format!("Execução automática {PALAVRA}"),
            ),
        );
    }
}

fn ctx_agente() -> ContextoChamadaNativa {
    ContextoChamadaNativa {
        agente: "Codex".to_string(),
        sessao: "s1".to_string(),
        projeto: None,
    }
}

async fn buscar(modulo: &ModuloAprendizado, args: Value) -> (bool, Value) {
    let resultado = modulo
        .chamar_com_contexto(&ctx_agente(), "session_search", args)
        .await;
    let erro = resultado["isError"].as_bool().unwrap_or(false);
    let texto = texto_do_resultado(&resultado);
    let valor = serde_json::from_str(&texto).unwrap_or(Value::String(texto));
    (erro, valor)
}

fn sessoes(v: &Value) -> Vec<Value> {
    v["sessions"].as_array().cloned().unwrap_or_default()
}

#[tokio::test]
async fn discover_acha_os_quatro_agentes_e_rebaixa_automacoes() {
    let amb = Ambiente::novo();
    let modulo = amb.abrir();
    let (erro, v) = buscar(&modulo, json!({"query": PALAVRA, "limit": 50})).await;
    assert!(!erro, "{v}");
    assert_eq!(v["mode"], "discover");
    let lista = sessoes(&v);
    let agentes: std::collections::BTreeSet<String> = lista
        .iter()
        .map(|s| s["agent"].as_str().unwrap().to_string())
        .collect();
    for a in ["claude-code", "antigravity", "codex", "grok-build"] {
        assert!(agentes.contains(a), "faltou {a}: {v}");
    }
    // Interativas primeiro; automações e subagentes no fim.
    let classes: Vec<&str> = lista.iter().map(|s| s["class"].as_str().unwrap()).collect();
    let primeira_nao_interativa = classes
        .iter()
        .position(|c| *c != "interactive")
        .expect("há automações nas fixtures");
    assert!(classes[primeira_nao_interativa..]
        .iter()
        .all(|c| *c != "interactive"));
    assert!(classes.contains(&"automation"));
    assert!(classes.contains(&"subagent"));
    let c2 = lista.iter().find(|s| s["session_id"] == "c2").unwrap();
    assert_eq!(c2["class"], "automation");
    let codex_exec = lista
        .iter()
        .find(|s| s["session_id"] == "01a00000-0000-7000-8000-000000000002")
        .unwrap();
    assert_eq!(codex_exec["class"], "automation");
    // Projeto pelo Repositório da pasta de trabalho.
    let c1 = lista.iter().find(|s| s["session_id"] == "c1").unwrap();
    assert_eq!(c1["project"], "app");

    // Prévia de argumentos e trechos com no máximo 200 caracteres.
    for s in &lista {
        for h in s["hits"].as_array().unwrap() {
            if let Some(p) = h["args_preview"].as_str() {
                assert!(p.chars().count() <= LIMITE_PREVIA_ARGUMENTOS);
            }
            assert!(h["snippet"].as_str().unwrap().chars().count() <= LIMITE_PREVIA_ARGUMENTOS);
        }
    }
    let previa = lista
        .iter()
        .flat_map(|s| s["hits"].as_array().unwrap().clone())
        .find_map(|h| h["args_preview"].as_str().map(str::to_string))
        .expect("um acerto de ferramenta com prévia");
    assert_eq!(previa.chars().count(), LIMITE_PREVIA_ARGUMENTOS);

    // Sem automações.
    let (_, v) = buscar(
        &modulo,
        json!({"query": PALAVRA, "include_automation": false, "limit": 50}),
    )
    .await;
    assert!(sessoes(&v).iter().all(|s| s["class"] == "interactive"));

    // Filtro por agente.
    let (_, v) = buscar(&modulo, json!({"query": PALAVRA, "agent": "grok"})).await;
    let lista = sessoes(&v);
    assert_eq!(lista.len(), 1);
    assert_eq!(lista[0]["agent"], "grok-build");
}

#[tokio::test]
async fn segredos_e_arquivos_sensiveis_nao_saem_do_indice() {
    let amb = Ambiente::novo();
    let modulo = amb.abrir();
    let (_, v) = buscar(&modulo, json!({"query": "valorsupersecreto"})).await;
    assert!(sessoes(&v).is_empty(), "saída de .env indexada: {v}");
    let (_, v) = buscar(
        &modulo,
        json!({"session_id": "c1", "around_message_id": 3, "window": 25}),
    )
    .await;
    let texto = v.to_string();
    assert!(!texto.contains(&segredo()), "segredo vazou: {texto}");
    assert!(texto.contains("[REDIGIDO]"));
    assert!(texto.contains("Arquivo sensível"));
    // Nem o banco guarda o segredo.
    let banco = fs::read(modulo.recall().caminho_banco()).unwrap();
    let banco = String::from_utf8_lossy(&banco);
    assert!(!banco.contains(&segredo()));
    assert!(!banco.contains("valorsupersecreto"));
}

#[tokio::test]
async fn scroll_e_search_in_session_respeitam_os_cortes() {
    let amb = Ambiente::novo();
    let modulo = amb.abrir();
    let (erro, v) = buscar(
        &modulo,
        json!({"session_id": "c1", "around_message_id": 4, "window": 25}),
    )
    .await;
    assert!(!erro, "{v}");
    assert_eq!(v["mode"], "scroll");
    let mensagens = v["messages"].as_array().unwrap();
    assert!(!v["has_before"].as_bool().unwrap());
    let papeis: Vec<&str> = mensagens
        .iter()
        .map(|m| m["role"].as_str().unwrap())
        .collect();
    assert_eq!(papeis[0], "user");
    assert!(papeis.contains(&"tool"));
    assert!(papeis.contains(&"assistant"));
    let longa = mensagens
        .iter()
        .find(|m| {
            m["text"]
                .as_str()
                .unwrap()
                .starts_with("Agora um texto enorme")
        })
        .unwrap();
    assert_eq!(
        longa["text"].as_str().unwrap().chars().count(),
        LIMITE_MENSAGEM
    );
    assert_eq!(longa["text_truncated"], true);
    let saida = mensagens
        .iter()
        .filter_map(|m| m["output"].as_str())
        .find(|s| s.starts_with("sss"))
        .unwrap();
    assert!(saida.chars().count() <= LIMITE_SAIDA_FERRAMENTA);

    // Janela pequena.
    let (_, v) = buscar(
        &modulo,
        json!({"session_id": "c1", "around_message_id": 4, "window": 1}),
    )
    .await;
    let ids: Vec<i64> = v["messages"]
        .as_array()
        .unwrap()
        .iter()
        .map(|m| m["message_id"].as_i64().unwrap())
        .collect();
    assert_eq!(ids, vec![3, 4, 5]);
    assert_eq!(v["has_before"], true);

    // Busca dentro de uma sessão: só mensagens dela.
    let (erro, v) = buscar(&modulo, json!({"query": "bm25", "session_id": "c1"})).await;
    assert!(!erro, "{v}");
    assert_eq!(v["mode"], "search_in_session");
    assert_eq!(v["session"]["session_id"], "c1");
    let msgs = v["messages"].as_array().unwrap();
    assert_eq!(msgs.len(), 1);
    assert!(msgs[0]["text"].as_str().unwrap().contains("FTS5"));

    // Sessão desconhecida e mensagem fora da sessão dão erro legível.
    let (erro, _) = buscar(
        &modulo,
        json!({"session_id": "nao-existe", "around_message_id": 1}),
    )
    .await;
    assert!(erro);
    let (erro, _) = buscar(
        &modulo,
        json!({"session_id": "c1", "around_message_id": 999}),
    )
    .await;
    assert!(erro);
}

#[tokio::test]
async fn browse_e_filtros_de_tempo() {
    let amb = Ambiente::novo();
    let modulo = amb.abrir();
    let (erro, v) = buscar(&modulo, json!({"limit": 50})).await;
    assert!(!erro, "{v}");
    assert_eq!(v["mode"], "browse");
    let lista = sessoes(&v);
    assert!(lista.len() >= 7, "{v}");
    assert_eq!(lista[0]["class"], "interactive");
    assert!(lista.iter().any(|s| s["session_id"] == "c3"));
    assert!(lista[0]["first_request"].as_str().is_some());

    // `since` relativo tira a sessão de 30 dias atrás; ISO também funciona.
    let (_, v) = buscar(&modulo, json!({"since": "7d", "limit": 50})).await;
    assert!(!sessoes(&v).iter().any(|s| s["session_id"] == "c3"));
    let (_, v) = buscar(
        &modulo,
        json!({"query": PALAVRA, "until": "14d", "limit": 50}),
    )
    .await;
    let lista = sessoes(&v);
    assert_eq!(lista.len(), 1, "{v}");
    assert_eq!(lista[0]["session_id"], "c3");
    let (erro, _) = buscar(&modulo, json!({"since": "ontem"})).await;
    assert!(erro);
}

#[tokio::test]
async fn indexacao_e_incremental() {
    let amb = Ambiente::novo();
    let modulo = amb.abrir();
    let primeiro = modulo.indexar_sessoes().unwrap();
    assert!(primeiro.sessoes_indexadas >= 8, "{primeiro:?}");
    assert!(primeiro.erros.is_empty(), "{primeiro:?}");
    let segundo = modulo.indexar_sessoes().unwrap();
    assert_eq!(segundo.sessoes_indexadas, 0);
    assert_eq!(segundo.sem_mudanca, primeiro.sessoes_vistas);

    // Uma sessão nova do Grok entra na próxima varredura.
    escrever(
        &amb.pessoal
            .join(".cursor/projects/c-repos-app/agent-transcripts/g2/g2.jsonl"),
        &[
            json!({"role": "user", "message": {"content": [{"type": "text",
            "text": "<user_query>\nNovidade ornitorrinco\n</user_query>"}]}}),
        ],
    );
    let (_, v) = buscar(&modulo, json!({"query": "ornitorrinco"})).await;
    let lista = sessoes(&v);
    assert_eq!(lista.len(), 1);
    assert_eq!(lista[0]["session_id"], "g2");
    let estado = modulo.estado_recall();
    assert!(estado.sessoes >= 9);
    assert!(estado.ultima_varredura.is_some());
}

#[tokio::test]
async fn sem_pasta_pessoal_o_indice_fica_vazio() {
    let amb = Ambiente::novo();
    let modulo = ModuloAprendizado::abrir(&amb.contexto());
    let (erro, v) = buscar(&modulo, json!({"query": PALAVRA})).await;
    assert!(!erro, "{v}");
    assert!(sessoes(&v).is_empty());
}
