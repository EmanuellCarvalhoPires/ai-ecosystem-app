//! Testes ponta a ponta do Curador de Skills aprendidas (AIE-251): Fase 1 pela costura
//! `ModuloNativo` (skills criadas pela tool `skill_manage`) e Fase 2 pela costura `ExecutorCli`
//! (nenhuma CLI real é acionada). Tudo em pastas temporárias: nada é lido ou gravado em
//! `~\.claude`, `~\.gemini`, `~\.codex`, `~\.agents` ou no cofre real.

use std::fs;
use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use ai_ecosystem_aprendizado::curador::ORIGEM_CURADOR;
use ai_ecosystem_aprendizado::revisor::captura::{capturar, Captura};
use ai_ecosystem_aprendizado::revisor::executor::{
    ContaCli, ExecutorCli, FalhaCli, PedidoCli, TipoCli,
};
use ai_ecosystem_aprendizado::skills::espelho::ARQUIVO_MARCA;
use ai_ecosystem_aprendizado::skills::StatusSkill;
use ai_ecosystem_aprendizado::{ModuloAprendizado, OpcoesAbertura};
use ai_ecosystem_core::compartilhado::ServicosCompartilhados;
use ai_ecosystem_core::contrato::texto_do_resultado;
use ai_ecosystem_core::nativos::{ContextoChamadaNativa, ContextoModulo, ModuloNativo};
use ai_ecosystem_core::notificacoes::{AlcaNotificacoes, NotificacaoApp};
use chrono::{Duration as Intervalo, Utc};
use serde_json::{json, Value};
use tempfile::TempDir;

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

    fn prompts(&self) -> Vec<(String, String)> {
        self.prompts.lock().unwrap().clone()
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
    executor: Arc<ExecutorFalso>,
    notificacoes: Arc<Mutex<Vec<NotificacaoApp>>>,
}

impl Ambiente {
    fn novo() -> Self {
        let dir = TempDir::new().unwrap();
        let raiz = dir.path().to_path_buf();
        let pessoal = raiz.join("pessoal");
        let cofre = raiz.join("cofre");
        let dados = raiz.join("dados");
        for p in [
            pessoal.join(".claude"),
            pessoal.join(".gemini").join("antigravity"),
            cofre.clone(),
            dados.clone(),
        ] {
            fs::create_dir_all(p).unwrap();
        }
        Self {
            _dir: dir,
            pessoal,
            cofre,
            dados,
            executor: Arc::new(ExecutorFalso::default()),
            notificacoes: Arc::new(Mutex::new(Vec::new())),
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
            aprovacoes: None,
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

    fn biblioteca(&self) -> PathBuf {
        self.cofre.join("Knowledge").join("Skills Aprendidas")
    }

    fn espelho_claude(&self, nome: &str) -> PathBuf {
        self.pessoal.join(".claude").join("skills").join(nome)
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

fn ctx() -> ContextoChamadaNativa {
    ContextoChamadaNativa {
        agente: "Claude Code".to_string(),
        sessao: "s1".to_string(),
        projeto: None,
    }
}

async fn chamar(modulo: &ModuloAprendizado, tool: &str, args: Value) -> (bool, Value) {
    let resultado = modulo.chamar_com_contexto(&ctx(), tool, args).await;
    let erro = resultado["isError"].as_bool().unwrap_or(false);
    let texto = texto_do_resultado(&resultado);
    let valor = serde_json::from_str(&texto).unwrap_or(Value::String(texto));
    (erro, valor)
}

async fn criar(modulo: &ModuloAprendizado, nome: &str, extra: Value) {
    let mut args = json!({
        "action": "create",
        "name": nome,
        "description": "Roteiro curto de teste",
        "content": format!("# {nome}\n\n1. Rode o passo principal de {nome}.\n"),
    });
    if let (Some(a), Some(e)) = (args.as_object_mut(), extra.as_object()) {
        for (k, v) in e {
            a.insert(k.clone(), v.clone());
        }
    }
    let (erro, r) = chamar(modulo, "skill_manage", args).await;
    assert!(!erro, "{r}");
}

fn status(modulo: &ModuloAprendizado, nome: &str) -> Option<StatusSkill> {
    modulo
        .estado_skills(None, true)
        .unwrap()
        .into_iter()
        .find(|s| s.name == nome)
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

#[tokio::test]
async fn fase1_obsoleta_em_14_dias_arquiva_em_30_e_desfaz_a_rodada() {
    let amb = Ambiente::novo();
    let modulo = amb.abrir();
    criar(&modulo, "velha", json!({})).await;
    criar(&modulo, "fixa", json!({})).await;
    criar(&modulo, "travada", json!({})).await;
    criar(&modulo, "do-learn", json!({"provenance": "learn"})).await;
    modulo.marcar_skill("fixa", None, Some(true), None).unwrap();
    modulo
        .marcar_skill("travada", None, None, Some(true))
        .unwrap();
    let curador = modulo.curador();
    let agora = Utc::now();

    // Prévia não muda nada.
    let previa = curador.rodar_fase1(agora + Intervalo::days(15), false, false, None);
    assert!(!previa.aplicado);
    assert_eq!(previa.transicoes.len(), 1, "{previa:?}");
    assert_eq!(status(&modulo, "velha").unwrap().telemetry.state, "ativa");

    // Com 13 dias nada transita.
    let r = curador.rodar_fase1(agora + Intervalo::days(13), true, false, None);
    assert!(r.transicoes.is_empty(), "{r:?}");

    let r = curador.rodar_fase1(agora + Intervalo::days(15), true, false, None);
    assert_eq!(r.transicoes.len(), 1, "{r:?}");
    assert_eq!(r.transicoes[0].skill, "velha");
    assert_eq!(r.transicoes[0].para, "obsoleta");
    assert!(r.transicoes[0].mutacao.is_some());
    let s = status(&modulo, "velha").unwrap();
    assert_eq!(s.telemetry.state, "obsoleta");
    assert!(s.telemetry.stale_since.is_some());
    let motivos: Vec<(String, String)> = r
        .puladas
        .iter()
        .map(|p| (p.skill.clone(), p.motivo.clone()))
        .collect();
    assert!(
        motivos.contains(&("fixa".into(), "fixada".into())),
        "{motivos:?}"
    );
    assert!(
        motivos.contains(&("travada".into(), "travada".into())),
        "{motivos:?}"
    );
    assert!(motivos
        .iter()
        .any(|(n, m)| n == "do-learn" && m.contains("learn")));

    // Com 31 dias: a obsoleta vai para .archive/ (pacote inteiro) e sai dos espelhos.
    let r = curador.rodar_fase1(agora + Intervalo::days(31), true, false, None);
    let arquivadas: Vec<&str> = r
        .transicoes
        .iter()
        .filter(|t| t.para == "arquivada")
        .map(|t| t.skill.as_str())
        .collect();
    assert_eq!(arquivadas, vec!["velha"], "{r:?}");
    assert!(!amb.biblioteca().join("velha").exists());
    let arquivo = amb.biblioteca().join(".archive").join("velha");
    assert!(arquivo.join("SKILL.md").is_file());
    assert!(!amb.espelho_claude("velha").exists());
    let s = status(&modulo, "velha").unwrap();
    assert!(s.archived);
    assert_eq!(s.telemetry.state, "arquivada");
    // Fixada, travada e learn continuam onde estavam.
    for nome in ["fixa", "travada", "do-learn"] {
        assert_eq!(
            status(&modulo, nome).unwrap().telemetry.state,
            "ativa",
            "{nome}"
        );
    }
    assert!(amb
        .avisos()
        .iter()
        .any(|n| n.titulo.contains("Curador") && n.mensagem.contains("arquivada")));
    assert!(curador.estado().ultima_fase1_em.is_some());

    // Desfazer a rodada devolve o pacote, o estado e os espelhos.
    let feitos = modulo.desfazer_rodada(&r.rodada, "usuario").unwrap();
    assert_eq!(feitos.len(), 1);
    assert!(feitos[0].conflitos.is_empty(), "{:?}", feitos[0].conflitos);
    assert!(amb.biblioteca().join("velha").join("SKILL.md").is_file());
    assert!(!arquivo.exists());
    assert!(amb.espelho_claude("velha").join("SKILL.md").is_file());
    let s = status(&modulo, "velha").unwrap();
    assert!(!s.archived);
    assert_eq!(s.telemetry.state, "ativa");
}

#[tokio::test]
async fn fase1_respeita_carencia_e_reativa_obsoleta_usada() {
    let amb = Ambiente::novo();
    let modulo = amb.abrir();
    let mut config = modulo.config();
    config.curador.carencia_dias = 21;
    modulo.salvar_config(&config).unwrap();
    criar(&modulo, "nova", json!({})).await;
    let curador = modulo.curador();
    let agora = Utc::now();
    let r = curador.rodar_fase1(agora + Intervalo::days(16), true, false, None);
    assert!(r.transicoes.is_empty(), "{r:?}");
    assert!(r.puladas[0].motivo.contains("carência"), "{r:?}");
    let r = curador.rodar_fase1(agora + Intervalo::days(22), true, false, None);
    assert_eq!(r.transicoes[0].para, "obsoleta", "{r:?}");
    // Uma leitura pela tool conta como atividade: a obsoleta volta a ativa na próxima rodada.
    let (erro, v) = chamar(
        &modulo,
        "skill_manage",
        json!({"action": "read", "name": "nova"}),
    )
    .await;
    assert!(!erro, "{v}");
    let r = curador.rodar_fase1(Utc::now(), true, false, None);
    assert_eq!(r.transicoes.len(), 1, "{r:?}");
    assert_eq!(r.transicoes[0].para, "ativa");
    assert_eq!(status(&modulo, "nova").unwrap().telemetry.state, "ativa");
}

#[tokio::test]
async fn fase1_automatica_adia_a_primeira_rodada_e_espera_ociosidade() {
    let amb = Ambiente::novo();
    let modulo = amb.abrir();
    criar(&modulo, "parada", json!({})).await;
    let curador = modulo.curador();
    let agora = Utc::now();
    // Primeira vista: só registra a instalação.
    assert!(curador
        .talvez_rodar_automatico(agora + Intervalo::days(20))
        .is_none());
    assert!(curador.ler_estado().primeira_vista_em.is_some());
    let primeira = chrono::DateTime::parse_from_rfc3339(
        curador.ler_estado().primeira_vista_em.as_deref().unwrap(),
    )
    .unwrap()
    .with_timezone(&Utc);
    // Antes do adiamento inicial (7 dias), nada.
    assert!(curador
        .talvez_rodar_automatico(primeira + Intervalo::days(3))
        .is_none());
    // Agente ativo agora (evento no spool): não é ocioso.
    capturar(
        &amb.dados,
        &Captura {
            agente: "claude",
            evento: "Stop",
            sessao: "s1",
            cwd: None,
            transcript_path: None,
        },
    )
    .unwrap();
    assert!(!curador.ocioso(Utc::now(), 30));
    assert!(curador.ocioso(Utc::now() + Intervalo::minutes(31), 30));
    // Depois do adiamento e com ociosidade: roda e aplica.
    let r = curador
        .talvez_rodar_automatico(primeira + Intervalo::days(15))
        .expect("rodada automática");
    assert!(r.automatico && r.aplicado);
    assert_eq!(r.transicoes[0].para, "obsoleta", "{r:?}");
    // Uma vez por intervalo (7 dias).
    assert!(curador
        .talvez_rodar_automatico(primeira + Intervalo::days(18))
        .is_none());
    assert!(curador
        .talvez_rodar_automatico(primeira + Intervalo::days(23))
        .is_some());
    // Desligada, não roda.
    let mut config = modulo.config();
    config.curador.automatico = false;
    modulo.salvar_config(&config).unwrap();
    assert!(curador
        .talvez_rodar_automatico(primeira + Intervalo::days(60))
        .is_none());
}

fn plano_json() -> String {
    json!({
        "clusters": [{
            "umbrella": {
                "name": "git-geral",
                "description": "Fluxos de git do dia a dia",
                "content": "# Git geral\n\nSiga references/git-a.md ou references/git-b.md conforme o caso."
            },
            "absorbed": [
                {"name": "git-a", "absorbed_into": "git-geral"},
                {"name": "git-b", "absorbed_into": "git-geral"},
                {"name": "git-c"}
            ],
            "reason": "mesmo assunto"
        }],
        "archive": [{"name": "outra"}],
        "summary": "um grupo"
    })
    .to_string()
}

#[tokio::test]
async fn fase2_previa_nao_muda_nada_e_aplicar_consolida_com_integridade_e_desfaz() {
    let amb = Ambiente::novo();
    let modulo = amb.abrir();
    amb.contas(&modulo, &["principal"]);
    for nome in ["git-a", "git-b", "git-c", "outra"] {
        criar(&modulo, nome, json!({})).await;
    }
    criar(&modulo, "manual-learn", json!({"provenance": "learn"})).await;
    let (erro, v) = chamar(
        &modulo,
        "skill_manage",
        json!({"action": "write_file", "name": "git-b", "path": "references/guia.md",
               "content": "Guia detalhado do git-b."}),
    )
    .await;
    assert!(!erro, "{v}");
    amb.executor.responder("principal", Ok(plano_json()));
    let curador = modulo.curador();
    let plano = curador.previa_consolidacao(None).unwrap();
    // O inventário só leva skills sob a curadoria.
    let prompts = amb.executor.prompts();
    assert_eq!(prompts.len(), 1);
    assert!(prompts[0].1.contains("### git-a"));
    assert!(!prompts[0].1.contains("### manual-learn"));
    assert_eq!(plano.grupos.len(), 1, "{plano:?}");
    let grupo = &plano.grupos[0];
    assert_eq!(grupo.guarda_chuva, "git-geral");
    let nomes: Vec<&str> = grupo.absorvidas.iter().map(|a| a.name.as_str()).collect();
    assert_eq!(nomes, vec!["git-a", "git-b"]);
    // Sem absorbed_into: recusado (git-c e a "outra" ficam).
    assert!(plano.recusadas.iter().any(|r| r.item.contains("git-c")));
    assert!(plano.recusadas.iter().any(|r| r.item.contains("outra")));
    // Dry-run: nada mudou.
    assert!(!amb.biblioteca().join("git-geral").exists());
    assert!(amb.biblioteca().join("git-a").join("SKILL.md").is_file());
    assert_eq!(curador.estado().plano.unwrap().id, plano.id);

    let rel = curador.aplicar_consolidacao(&plano.id).unwrap();
    assert_eq!(rel.aplicados, vec!["git-geral".to_string()], "{rel:?}");
    let u = amb.biblioteca().join("git-geral");
    let skill_md = fs::read_to_string(u.join("SKILL.md")).unwrap();
    assert!(skill_md.starts_with("---\nname: git-geral\n"), "{skill_md}");
    assert!(skill_md.contains("## Skills absorvidas"));
    // Integridade do pacote: SKILL.md original e subpastas das absorvidas dentro da guarda-chuva.
    assert!(fs::read_to_string(u.join("references").join("git-a.md"))
        .unwrap()
        .contains("git-a"));
    assert_eq!(
        fs::read_to_string(u.join("references").join("git-b").join("guia.md")).unwrap(),
        "Guia detalhado do git-b."
    );
    assert!(amb.espelho_claude("git-geral").join("SKILL.md").is_file());
    for a in ["git-a", "git-b"] {
        assert!(!amb.biblioteca().join(a).exists(), "{a}");
        assert!(!amb.espelho_claude(a).exists(), "{a}");
        let s = status(&modulo, a).unwrap();
        assert!(s.archived);
        assert_eq!(s.telemetry.absorbed_into.as_deref(), Some("git-geral"));
    }
    assert!(amb.biblioteca().join("git-c").join("SKILL.md").is_file());
    let u_status = status(&modulo, "git-geral").unwrap();
    assert!(u_status.curated);
    assert_eq!(u_status.provenance, "agent");
    // O mesmo plano não se aplica duas vezes.
    assert!(curador.aplicar_consolidacao(&plano.id).is_err());

    // Desfazer a rodada devolve tudo.
    let feitos = modulo.desfazer_rodada(&rel.rodada, "usuario").unwrap();
    assert!(feitos.iter().all(|f| f.conflitos.is_empty()));
    assert!(!u.join("SKILL.md").exists());
    assert!(!amb.espelho_claude("git-geral").exists());
    for a in ["git-a", "git-b"] {
        assert!(amb.biblioteca().join(a).join("SKILL.md").is_file(), "{a}");
        assert!(amb.espelho_claude(a).join("SKILL.md").is_file(), "{a}");
        assert!(!amb.biblioteca().join(".archive").join(a).exists(), "{a}");
    }
    assert!(amb
        .biblioteca()
        .join("git-b")
        .join("references")
        .join("guia.md")
        .is_file());
}

#[tokio::test]
async fn fase2_recusa_alvo_que_mudou_desde_a_previa() {
    let amb = Ambiente::novo();
    let modulo = amb.abrir();
    amb.contas(&modulo, &["principal"]);
    for nome in ["git-a", "git-b"] {
        criar(&modulo, nome, json!({})).await;
    }
    amb.executor.responder("principal", Ok(plano_json()));
    let curador = modulo.curador();
    let plano = curador.previa_consolidacao(None).unwrap();
    assert_eq!(plano.grupos.len(), 1);
    fs::write(
        amb.biblioteca().join("git-a").join("SKILL.md"),
        "---\nname: git-a\ndescription: \"x\"\n---\n\nmudou\n",
    )
    .unwrap();
    let rel = curador.aplicar_consolidacao(&plano.id).unwrap();
    assert!(rel.aplicados.is_empty());
    assert!(rel.recusadas[0].motivo.contains("mudou desde a prévia"));
    assert!(!amb.biblioteca().join("git-geral").exists());
    assert!(amb.biblioteca().join("git-b").join("SKILL.md").is_file());
}

#[tokio::test]
async fn fase2_todas_as_contas_falhando_avisa_no_sino_sem_mudar_nada() {
    let amb = Ambiente::novo();
    let modulo = amb.abrir();
    amb.contas(&modulo, &["a", "b"]);
    for nome in ["git-a", "git-b"] {
        criar(&modulo, nome, json!({})).await;
    }
    amb.executor
        .responder("a", Err(FalhaCli::Cota("limite".to_string())));
    let curador = modulo.curador();
    let erro = curador.previa_consolidacao(None).unwrap_err();
    assert!(erro.contains("Todas as contas"), "{erro}");
    assert_eq!(amb.executor.prompts().len(), 2);
    assert!(amb
        .avisos()
        .iter()
        .any(|n| n.tipo == "erro" && n.mensagem.contains("Todas as contas")));
    assert!(curador.estado().erro_fase2.is_some());
    assert!(curador.plano_atual().is_none());
    assert!(amb.biblioteca().join("git-a").join("SKILL.md").is_file());
}

#[tokio::test]
async fn tool_skill_curate_gera_so_a_previa_em_segundo_plano() {
    let amb = Ambiente::novo();
    let modulo = amb.abrir();
    amb.contas(&modulo, &["principal"]);
    for nome in ["git-a", "git-b"] {
        criar(&modulo, nome, json!({})).await;
    }
    amb.executor.responder("principal", Ok(plano_json()));
    let (erro, r) = chamar(&modulo, "skill_curate", json!({})).await;
    assert!(!erro, "{r}");
    assert_eq!(r["queued"], true);
    assert_eq!(r["dry_run"], true);
    let curador = modulo.curador();
    assert!(esperar(|| curador.plano_atual().is_some()));
    assert!(esperar(|| !curador.estado().rodando_fase2));
    assert_eq!(curador.plano_atual().unwrap().grupos.len(), 1);
    // Prévia não aplica.
    assert!(!amb.biblioteca().join("git-geral").exists());
    assert!(amb.avisos().iter().any(|n| n.titulo.contains("prévia")));
    let (erro, _) = chamar(&modulo, "skill_curate", json!({"repo": "relativo"})).await;
    assert!(erro);
}

#[tokio::test]
async fn adota_manual_sem_tocar_no_original_arquiva_e_restaura() {
    let amb = Ambiente::novo();
    let modulo = amb.abrir();
    let manual = amb.espelho_claude("minha-manual");
    fs::create_dir_all(manual.join("references")).unwrap();
    fs::write(
        manual.join("SKILL.md"),
        "---\nname: minha-manual\ndescription: \"Skill do usuário\"\n---\n\nPasso a passo.\n",
    )
    .unwrap();
    fs::write(manual.join("references").join("a.md"), "ref").unwrap();
    let manuais = modulo.skills_manuais(None).unwrap();
    let m = manuais
        .iter()
        .find(|s| s.name == "minha-manual")
        .expect("listada");
    assert!(m.manual && !m.curated);
    assert_eq!(m.provenance, "manual");

    let r = modulo
        .adotar_skill("minha-manual", None, "usuario")
        .unwrap();
    assert_eq!(r["action"], "adopt", "{r}");
    let canonica = amb.biblioteca().join("minha-manual");
    assert!(canonica.join("references").join("a.md").is_file());
    // A pasta manual original não muda (sem marca do app).
    assert!(!manual.join(ARQUIVO_MARCA).exists());
    let s = status(&modulo, "minha-manual").unwrap();
    assert!(s.curated);
    assert!(s.telemetry.adopted_at.is_some());

    // Adotar uma skill do /learn só marca a telemetria.
    criar(&modulo, "do-learn", json!({"provenance": "learn"})).await;
    assert!(!status(&modulo, "do-learn").unwrap().curated);
    modulo.adotar_skill("do-learn", None, "usuario").unwrap();
    assert!(status(&modulo, "do-learn").unwrap().curated);
    assert!(modulo.adotar_skill("do-learn", None, "usuario").is_err());

    // Arquivar (recuperável) e restaurar.
    modulo
        .marcar_skill("do-learn", None, None, Some(true))
        .unwrap();
    assert!(modulo.arquivar_skill("do-learn", None, "usuario").is_err());
    modulo
        .marcar_skill("do-learn", None, None, Some(false))
        .unwrap();
    let r = modulo.arquivar_skill("do-learn", None, "usuario").unwrap();
    assert_eq!(r["action"], "archive");
    assert!(amb
        .biblioteca()
        .join(".archive")
        .join("do-learn")
        .join("SKILL.md")
        .is_file());
    let r = modulo.restaurar_skill("do-learn", None, "usuario").unwrap();
    assert_eq!(r["action"], "restore", "{r}");
    let s = status(&modulo, "do-learn").unwrap();
    assert!(!s.archived);
    assert_eq!(s.telemetry.state, "ativa");
    assert!(s.telemetry.restored_at.is_some());
    assert!(amb.espelho_claude("do-learn").join("SKILL.md").is_file());
    assert!(modulo.restaurar_skill("../fora", None, "usuario").is_err());
    // Origem do Curador fica fora destas ações do usuário.
    assert!(modulo
        .registro()
        .listar()
        .unwrap()
        .iter()
        .all(|e| e.origem != ORIGEM_CURADOR));
}

#[test]
fn teste_de_conta_pela_costura_do_executor() {
    let amb = Ambiente::novo();
    let modulo = amb.abrir();
    let conta = ContaCli {
        id: "principal".to_string(),
        ..ContaCli::padrao(TipoCli::Claude)
    };
    amb.executor
        .responder("principal", Ok("{\"ok\": true}".to_string()));
    let t = modulo.revisor().testar_conta(&conta);
    assert!(t.ok, "{t:?}");
    assert_eq!(t.resultado, "ok");
    assert!(t.detalhe.is_empty());
    amb.executor.responder(
        "principal",
        Err(FalhaCli::Erro("credencial expirada".to_string())),
    );
    let t = modulo.revisor().testar_conta(&conta);
    assert!(!t.ok);
    assert_eq!(t.resultado, "erro");
    assert!(t.detalhe.contains("credencial expirada"));
    // Conta sem id é recusada antes de chamar a CLI.
    let t = modulo.revisor().testar_conta(&ContaCli {
        id: String::new(),
        ..ContaCli::padrao(TipoCli::Claude)
    });
    assert_eq!(t.resultado, "invalida");
}
