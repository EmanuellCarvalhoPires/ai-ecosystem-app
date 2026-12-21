//! Testes ponta a ponta do Revisor em segundo plano (AIE-249) pela costura `ExecutorCli`: nenhum
//! binário real é acionado e nada é lido ou gravado em `~\.claude`, `~\.gemini`, `~\.codex`,
//! `~\.agents` ou no cofre real (tudo em pastas temporárias).

use std::fs;
use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use ai_ecosystem_aprendizado::escopo::{alvo_global, alvo_usuario};
use ai_ecosystem_aprendizado::memoria::Operacao;
use ai_ecosystem_aprendizado::revisor::captura::{capturar, Captura};
use ai_ecosystem_aprendizado::revisor::executor::{
    ContaCli, ExecutorCli, FalhaCli, PedidoCli, TipoCli,
};
use ai_ecosystem_aprendizado::revisor::ORIGEM_REVISOR;
use ai_ecosystem_aprendizado::skills::EscopoSkill;
use ai_ecosystem_aprendizado::{ModuloAprendizado, OpcoesAbertura};
use ai_ecosystem_core::compartilhado::ServicosCompartilhados;
use ai_ecosystem_core::nativos::ContextoModulo;
use ai_ecosystem_core::notificacoes::{AlcaNotificacoes, NotificacaoApp};
use ai_ecosystem_core::porteiro::Aprovacoes;
use chrono::Utc;
use serde_json::json;
use tempfile::TempDir;

/// Executor falso: responde por conta, na ordem do roteiro, e guarda os prompts recebidos.
#[derive(Default)]
struct ExecutorFalso {
    respostas: Mutex<Vec<(String, Result<String, FalhaCli>)>>,
    prompts: Mutex<Vec<(String, String)>>,
}

impl ExecutorFalso {
    fn responder(&self, conta: &str, resposta: Result<String, FalhaCli>) {
        self.respostas
            .lock()
            .unwrap()
            .push((conta.to_string(), resposta));
    }

    fn chamadas(&self) -> Vec<String> {
        self.prompts
            .lock()
            .unwrap()
            .iter()
            .map(|(c, _)| c.clone())
            .collect()
    }
}

impl ExecutorCli for ExecutorFalso {
    fn executar(&self, conta: &ContaCli, pedido: &PedidoCli<'_>) -> Result<String, FalhaCli> {
        self.prompts
            .lock()
            .unwrap()
            .push((conta.id.clone(), pedido.prompt.to_string()));
        let mut lista = self.respostas.lock().unwrap();
        match lista.iter().position(|(c, _)| *c == conta.id) {
            Some(pos) => lista.remove(pos).1,
            None => Err(FalhaCli::Erro("sem resposta no roteiro".to_string())),
        }
    }
}

struct Ambiente {
    _dir: TempDir,
    pessoal: PathBuf,
    cofre: PathBuf,
    dados: PathBuf,
    transcripts: PathBuf,
    executor: Arc<ExecutorFalso>,
    notificacoes: Arc<Mutex<Vec<NotificacaoApp>>>,
    aprovacoes: Option<Arc<Aprovacoes>>,
}

impl Ambiente {
    fn novo(com_aprovacoes: bool) -> Self {
        let dir = TempDir::new().unwrap();
        let raiz = dir.path().to_path_buf();
        let pessoal = raiz.join("pessoal");
        let cofre = raiz.join("cofre");
        let dados = raiz.join("dados");
        let transcripts = raiz.join("transcripts");
        for p in [
            pessoal.join(".claude"),
            cofre.clone(),
            dados.clone(),
            transcripts.clone(),
        ] {
            fs::create_dir_all(p).unwrap();
        }
        Self {
            _dir: dir,
            pessoal,
            cofre,
            dados,
            transcripts,
            executor: Arc::new(ExecutorFalso::default()),
            notificacoes: Arc::new(Mutex::new(Vec::new())),
            aprovacoes: com_aprovacoes.then(Aprovacoes::nova),
        }
    }

    fn abrir(&self) -> Arc<ModuloAprendizado> {
        let alca = AlcaNotificacoes::nova();
        let lista = Arc::clone(&self.notificacoes);
        alca.definir_ouvinte(Arc::new(move |n| lista.lock().unwrap().push(n)));
        let ctx = ContextoModulo {
            pasta_cofre: self.cofre.clone(),
            pasta_dados: self.dados.clone(),
            pastas_projeto: Vec::new(),
            limite_resposta: 200_000,
            chave: None,
            aprovacoes: self.aprovacoes.clone(),
            espera_aprovacao: Duration::from_secs(5),
            servicos: ServicosCompartilhados::novo(),
        };
        let executor: Arc<dyn ExecutorCli> = self.executor.clone();
        ModuloAprendizado::abrir_com(
            &ctx,
            OpcoesAbertura {
                pasta_pessoal: Some(self.pessoal.clone()),
                segundo_plano: false,
                notificacoes: Some(alca),
                executor: Some(executor),
            },
        )
    }

    /// Grava um transcript e registra `n` eventos `Stop` da sessão no spool do Revisor.
    fn sessao(&self, id: &str, n: usize) -> String {
        let t = self.transcripts.join(format!("{id}.jsonl"));
        fs::write(
            &t,
            concat!(
                "{\"type\":\"user\",\"message\":{\"role\":\"user\",\"content\":\"Configure o lint do app\"}}\n",
                "{\"type\":\"assistant\",\"message\":{\"role\":\"assistant\",\"content\":[{\"type\":\"text\",\"text\":\"Pronto: npm run lint\"},{\"type\":\"tool_use\",\"name\":\"Bash\"}]}}\n"
            ),
        )
        .unwrap();
        let caminho = t.display().to_string();
        for _ in 0..n {
            capturar(
                &self.dados,
                &Captura {
                    agente: "claude",
                    evento: "Stop",
                    sessao: id,
                    cwd: None,
                    transcript_path: Some(&caminho),
                },
            )
            .expect("evento no spool");
        }
        caminho
    }

    fn contas(&self, modulo: &ModuloAprendizado, ids: &[&str]) {
        let mut config = modulo.config();
        config.revisor.contas = ids
            .iter()
            .map(|id| ContaCli {
                id: id.to_string(),
                ..ContaCli::padrao(TipoCli::Claude)
            })
            .collect();
        modulo.salvar_config(&config).unwrap();
    }

    fn avisos(&self) -> Vec<NotificacaoApp> {
        self.notificacoes.lock().unwrap().clone()
    }
}

fn esperar(mut condicao: impl FnMut() -> bool) -> bool {
    let inicio = Instant::now();
    while inicio.elapsed() < Duration::from_secs(10) {
        if condicao() {
            return true;
        }
        std::thread::sleep(Duration::from_millis(25));
    }
    false
}

#[test]
fn aplica_adicoes_seguras_numa_rodada_e_desfaz_a_rodada_inteira() {
    let amb = Ambiente::novo(false);
    let modulo = amb.abrir();
    amb.contas(&modulo, &["principal"]);
    amb.sessao("s1", 1);
    amb.executor.responder(
        "principal",
        Ok(json!({
            "memory": [
                {"scope": "user", "action": "add", "content": "Prefere respostas curtas em português."},
                {"scope": "memory", "action": "add", "content": "Lint do app roda com npm run lint."},
                {"scope": "memory", "action": "add", "content": "O deploy deu timeout hoje."}
            ],
            "skills": [
                {"action": "create", "name": "rodar-lint", "description": "Roda o lint do app antes do commit", "content": "# Passos\n1. Rode `npm run lint`."}
            ],
            "summary": "lint"
        })
        .to_string()),
    );
    let revisor = modulo.revisor();
    let ciclo = revisor.revisar_agora(Some("claude"), Some("s1")).unwrap();
    assert_eq!(ciclo.rodadas.len(), 1);
    let rodada = &ciclo.rodadas[0];
    assert_eq!(rodada.motivo, "manual");
    assert_eq!(rodada.conta.as_deref(), Some("principal"));
    assert_eq!(rodada.aplicadas.len(), 3, "{rodada:?}");
    assert_eq!(rodada.recusadas.len(), 1, "o timeout não vira memória");
    assert!(rodada.pendentes.is_empty());

    // O prompt levou o resumo da sessão e o inventário.
    let prompt = amb.executor.prompts.lock().unwrap()[0].1.clone();
    assert!(prompt.contains("Configure o lint do app"));
    assert!(prompt.contains("Memória curada"));

    let user = alvo_usuario(&amb.cofre).absoluto;
    let global = alvo_global(&amb.cofre).absoluto;
    assert!(fs::read_to_string(&user)
        .unwrap()
        .contains("respostas curtas"));
    assert!(fs::read_to_string(&global)
        .unwrap()
        .contains("npm run lint"));
    let skill = modulo
        .skills()
        .pasta_canonica(&EscopoSkill::Global)
        .join("rodar-lint");
    assert!(skill.join("SKILL.md").is_file());

    // Registro: todas as entradas da rodada com origem revisor.
    let historico = modulo.historico().unwrap();
    let da_rodada: Vec<_> = historico
        .iter()
        .filter(|e| e.rodada.as_deref() == Some(rodada.rodada.as_str()))
        .collect();
    assert!(da_rodada.len() >= 3);
    assert!(da_rodada.iter().all(|e| e.origem == ORIGEM_REVISOR));

    // Spool consumido, aviso no sino e histórico de rodadas.
    assert!(revisor.estado().fila.is_empty());
    assert!(amb.avisos().iter().any(|n| n.tipo == "sucesso"));
    assert_eq!(revisor.rodadas(10).len(), 1);

    // Desfazer por rodada volta tudo.
    let desfeitas = modulo.desfazer_rodada(&rodada.rodada, "usuario").unwrap();
    assert!(desfeitas.len() >= 3);
    assert!(!fs::read_to_string(&user)
        .unwrap_or_default()
        .contains("respostas curtas"));
    assert!(!fs::read_to_string(&global)
        .unwrap_or_default()
        .contains("npm run lint"));
    assert!(!skill.join("SKILL.md").exists());
    assert!(modulo.desfazer_rodada(&rodada.rodada, "usuario").is_err());
}

#[test]
fn failover_passa_para_a_proxima_conta_em_cota() {
    let amb = Ambiente::novo(false);
    let modulo = amb.abrir();
    amb.contas(&modulo, &["a", "b"]);
    amb.sessao("s2", 1);
    amb.executor
        .responder("a", Err(FalhaCli::Cota("usage limit reached".into())));
    amb.executor
        .responder("b", Ok(r#"{"memory": [], "skills": []}"#.into()));
    let ciclo = modulo
        .revisor()
        .revisar_agora(Some("claude"), Some("s2"))
        .unwrap();
    let rodada = &ciclo.rodadas[0];
    assert_eq!(rodada.conta.as_deref(), Some("b"));
    let resultados: Vec<&str> = rodada
        .tentativas
        .iter()
        .map(|t| t.resultado.as_str())
        .collect();
    assert_eq!(resultados, vec!["cota", "ok"]);
    assert!(!rodada.esgotou);
    assert!(modulo.revisor().estado().fila.is_empty());
}

#[test]
fn contas_esgotadas_mantem_o_item_no_spool_e_avisam_o_sino() {
    let amb = Ambiente::novo(false);
    let modulo = amb.abrir();
    amb.contas(&modulo, &["a", "b"]);
    amb.sessao("s3", 1);
    amb.executor
        .responder("a", Err(FalhaCli::Cota("429 Too Many Requests".into())));
    amb.executor
        .responder("b", Err(FalhaCli::Indisponivel("agy ausente".into())));
    let revisor = modulo.revisor();
    let ciclo = revisor.revisar_agora(Some("claude"), Some("s3")).unwrap();
    assert!(ciclo.rodadas[0].esgotou);
    let estado = revisor.estado();
    assert_eq!(estado.fila.len(), 1, "o item continua no spool");
    assert!(estado.pausado_ate.is_some());
    assert!(amb.avisos().iter().any(|n| n.tipo == "erro"));

    // A thread de segundo plano respeita a pausa: nenhuma CLI é chamada de novo.
    let antes = amb.executor.chamadas().len();
    let ciclo = revisor.ciclo(Utc::now());
    assert!(ciclo.rodadas.is_empty());
    assert_eq!(amb.executor.chamadas().len(), antes);
    assert_eq!(revisor.estado().fila.len(), 1);
}

#[test]
fn json_invalido_nao_aplica_nada() {
    let amb = Ambiente::novo(false);
    let modulo = amb.abrir();
    amb.contas(&modulo, &["a"]);
    amb.sessao("s4", 1);
    amb.executor
        .responder("a", Ok("Não consegui analisar a sessão.".into()));
    let ciclo = modulo
        .revisor()
        .revisar_agora(Some("claude"), Some("s4"))
        .unwrap();
    let rodada = &ciclo.rodadas[0];
    assert!(rodada.erro.as_deref().unwrap().contains("JSON"));
    assert!(rodada.aplicadas.is_empty());
    assert!(modulo.historico().unwrap().is_empty());
    assert!(modulo.revisor().estado().fila.is_empty());
    assert!(amb.avisos().iter().any(|n| n.tipo == "aviso"));
}

fn semear_memoria_global(modulo: &ModuloAprendizado, cofre: &std::path::Path, texto: &str) {
    modulo
        .memoria()
        .mutar(
            &alvo_global(cofre),
            4_000,
            &[Operacao::Adicionar {
                conteudo: texto.to_string(),
            }],
            "teste",
            "add",
            None,
        )
        .unwrap();
}

#[test]
fn remocao_vai_para_aprovacao_e_aplica_so_com_o_sim() {
    let amb = Ambiente::novo(true);
    let modulo = amb.abrir();
    amb.contas(&modulo, &["a"]);
    semear_memoria_global(&modulo, &amb.cofre, "Pacotes com pnpm install.");
    amb.sessao("s5", 1);
    amb.executor.responder(
        "a",
        Ok(json!({"memory": [{"scope": "memory", "action": "remove", "old_text": "pnpm", "reason": "trocou para npm"}], "skills": []}).to_string()),
    );
    let revisor = modulo.revisor();
    let ciclo = revisor.revisar_agora(Some("claude"), Some("s5")).unwrap();
    assert_eq!(ciclo.rodadas[0].pendentes.len(), 1);
    let global = alvo_global(&amb.cofre).absoluto;
    assert!(fs::read_to_string(&global).unwrap().contains("pnpm"));
    assert_eq!(revisor.pendentes().len(), 1);

    let aprovacoes = amb.aprovacoes.clone().unwrap();
    assert!(esperar(|| aprovacoes.pendentes().len() == 1));
    let pedido = aprovacoes.pendentes()[0].clone();
    assert_eq!(pedido.tool, "aprendizado_revisor");
    assert!(aprovacoes.decidir(&pedido.id, true));
    assert!(esperar(|| !fs::read_to_string(&global)
        .unwrap()
        .contains("pnpm")));
    assert!(esperar(|| revisor.pendentes().is_empty()));
}

#[test]
fn alvo_travado_impede_aplicar_quando_a_entrada_mudou() {
    let amb = Ambiente::novo(false);
    let modulo = amb.abrir();
    amb.contas(&modulo, &["a"]);
    semear_memoria_global(&modulo, &amb.cofre, "Pacotes com pnpm install.");
    amb.sessao("s6", 1);
    amb.executor.responder(
        "a",
        Ok(json!({"memory": [{"scope": "memory", "action": "remove", "old_text": "pnpm"}], "skills": []}).to_string()),
    );
    let revisor = modulo.revisor();
    revisor.revisar_agora(Some("claude"), Some("s6")).unwrap();
    let pendente = revisor.pendentes()[0].clone();

    // O usuário muda a entrada antes de aprovar.
    modulo
        .memoria()
        .mutar(
            &alvo_global(&amb.cofre),
            4_000,
            &[Operacao::Corrigir {
                antigo: "pnpm install".into(),
                novo: "pnpm install --frozen-lockfile".into(),
            }],
            "usuario",
            "patch",
            None,
        )
        .unwrap();
    let erro = revisor.decidir_pendente(&pendente.id, true).unwrap_err();
    assert!(erro.contains("alvo travado"), "{erro}");
    let global = alvo_global(&amb.cofre).absoluto;
    assert!(fs::read_to_string(&global)
        .unwrap()
        .contains("--frozen-lockfile"));
    assert!(revisor.pendentes().is_empty());
}

#[test]
fn limiar_espera_a_ociosidade_e_revisor_desligado_descarta() {
    let amb = Ambiente::novo(false);
    let modulo = amb.abrir();
    let mut config = modulo.config();
    config.revisor.ligado = true;
    config.revisor.limiar_turnos = 2;
    config.revisor.janela_ociosidade_seg = 30;
    config.revisor.contas = vec![ContaCli {
        id: "a".into(),
        ..ContaCli::padrao(TipoCli::Claude)
    }];
    modulo.salvar_config(&config).unwrap();
    amb.sessao("s7", 2);
    amb.executor
        .responder("a", Ok(r#"{"memory": [], "skills": []}"#.into()));
    let revisor = modulo.revisor();
    let agora = Utc::now();
    let ciclo = revisor.ciclo(agora);
    assert_eq!(ciclo.esperando, 1, "ainda não ficou ocioso");
    assert!(amb.executor.chamadas().is_empty());
    let ciclo = revisor.ciclo(agora + chrono::Duration::seconds(60));
    assert_eq!(ciclo.rodadas.len(), 1);
    assert_eq!(ciclo.rodadas[0].motivo, "limiar");
    assert!(revisor.estado().fila.is_empty());

    // Desligado: o automático não roda e o spool não acumula.
    config.revisor.ligado = false;
    modulo.salvar_config(&config).unwrap();
    amb.sessao("s8", 5);
    let ciclo = revisor.ciclo(Utc::now() + chrono::Duration::seconds(120));
    assert!(ciclo.rodadas.is_empty());
    assert_eq!(ciclo.descartados, 1);
    assert_eq!(amb.executor.chamadas().len(), 1);
}

#[tokio::test]
async fn tool_session_refine_enfileira_a_sessao() {
    use ai_ecosystem_core::contrato::texto_do_resultado;
    use ai_ecosystem_core::nativos::{ContextoChamadaNativa, ModuloNativo};
    let amb = Ambiente::novo(false);
    let modulo = amb.abrir();
    amb.contas(&modulo, &["a"]);
    amb.sessao("s9", 1);
    amb.executor
        .responder("a", Ok(r#"{"memory": [], "skills": []}"#.into()));
    let ctx = ContextoChamadaNativa {
        agente: "Claude Code".into(),
        sessao: "mcp-1".into(),
        projeto: None,
    };
    let resposta = modulo
        .chamar_com_contexto(&ctx, "session_refine", json!({"session_id": "s9"}))
        .await;
    let texto = texto_do_resultado(&resposta);
    assert!(texto.contains("\"queued\": true"), "{texto}");
    assert!(texto.contains("s9"));
    let revisor = modulo.revisor();
    assert!(esperar(|| amb.executor.chamadas().len() == 1));
    assert!(esperar(|| revisor.rodadas(1).len() == 1));
    let resposta = modulo
        .chamar_com_contexto(&ctx, "session_refine", json!({"session_id": "nao-existe"}))
        .await;
    assert!(texto_do_resultado(&resposta).contains("não está na fila"));
}
