//! Testes de integração do motor de sincronização (`ai_ecosystem_logs::motor`).

use std::collections::{BTreeMap, BTreeSet};
use std::fs::{self, File};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Barrier, Mutex};
use std::thread;
use std::time::{Duration, SystemTime};

use ai_ecosystem_core::config::{ConfigLogs, ModoLogs};
use ai_ecosystem_logs::checkpoints::{Checkpoint, Checkpoints};
use ai_ecosystem_logs::motor::{
    ConfigMotor, EventoMotor, Motor, OpcoesSync, SessaoExterna, StatusSync,
};
use ai_ecosystem_logs::nota::Agente;
use ai_ecosystem_logs::projetos::RastreadorProjetos;
use ai_ecosystem_logs::transcript::Turno;
use chrono::{DateTime, Utc};
use serde_json::json;
use tempfile::TempDir;

const T1: &str = "2026-10-21T15:00:00.000Z";
const T2: &str = "2026-10-21T15:01:00.000Z";
const T3: &str = "2026-10-21T15:10:00.000Z";
const T4: &str = "2026-10-21T15:11:00.000Z";
const T5: &str = "2026-10-21T15:20:00.000Z";
const T6: &str = "2026-10-21T15:21:00.000Z";
const TZ: i32 = -180;

struct Cenario {
    _dir: TempDir,
    cofre: PathBuf,
    saida: PathBuf,
    pasta_claude: PathBuf,
    caminho_cp: PathBuf,
}

impl Cenario {
    fn novo(saida_separada: bool) -> Self {
        let dir = TempDir::new().expect("tempdir");
        let base = dir.path().to_path_buf();
        let cofre = base.join("cofre");
        let saida = if saida_separada {
            base.join("saida")
        } else {
            cofre.clone()
        };
        let pasta_claude = base.join("claude");
        fs::create_dir_all(cofre.join("Knowledge/Logs")).expect("criar pasta memoria");
        fs::create_dir_all(&saida).expect("criar saida");
        fs::create_dir_all(pasta_claude.join("projects/proj")).expect("criar pasta projects");
        fs::create_dir_all(pasta_claude.join("sessions")).expect("criar pasta sessions");

        fs::write(
            cofre.join("Knowledge/Logs/Memória Claude.md"),
            "---\ntags:\n  - mapa\n---\n# Memória Claude\n",
        )
        .expect("escrever Memoria Claude");

        Self {
            _dir: dir,
            cofre,
            saida,
            pasta_claude,
            caminho_cp: base.join("checkpoints.json"),
        }
    }

    fn motor(&self, modo: ModoLogs) -> Motor {
        let (checkpoints, _) = Checkpoints::carregar(&self.caminho_cp);
        self.motor_com_cp(modo, checkpoints)
    }

    fn motor_com_cp(&self, modo: ModoLogs, checkpoints: Checkpoints) -> Motor {
        let cfg = ConfigMotor {
            cofre: self.cofre.clone(),
            saida: self.saida.clone(),
            pasta_claude: self.pasta_claude.clone(),
            modo,
            config: ConfigLogs::default(),
            deslocamento_min: Some(TZ),
            tempo_turno_parado: Duration::from_secs(5 * 60),
        };
        let rastreador = RastreadorProjetos::novo(self.cofre.clone(), Vec::new());
        Motor::novo(cfg, checkpoints, rastreador)
    }

    fn criar_projeto(&self, nome: &str, pasta: &str, clone: Option<&Path>) {
        let dir_proj = self.cofre.join(pasta);
        fs::create_dir_all(&dir_proj).expect("criar pasta do projeto");
        let clone_linha = clone.map_or_else(String::new, |p| {
            format!("\n**Clone local:** `{}`\n", p.to_string_lossy())
        });
        let conteudo = format!("---\ntags:\n  - dev/projeto\n---\n# {nome}\n{clone_linha}");
        fs::write(dir_proj.join(format!("{nome}.md")), conteudo).expect("escrever nota projeto");
    }

    fn escrever_transcript(&self, arquivo: &str, linhas: &str) -> PathBuf {
        let caminho = self.pasta_claude.join("projects/proj").join(arquivo);
        fs::create_dir_all(caminho.parent().expect("pai")).expect("criar pai");
        fs::write(&caminho, linhas).expect("escrever transcript");
        caminho
    }

    fn anexar_transcript(&self, caminho: &Path, linhas: &str) {
        let mut atual = fs::read_to_string(caminho).unwrap_or_default();
        atual.push_str(linhas);
        fs::write(caminho, atual).expect("anexar transcript");
    }

    fn escrever_sessao_json(&self, nome_arq: &str, valor: serde_json::Value) {
        let caminho = self.pasta_claude.join("sessions").join(nome_arq);
        fs::write(caminho, valor.to_string()).expect("escrever sessao json");
    }

    fn listar_notas_saida(&self) -> Vec<String> {
        let mut out = Vec::new();
        coletar_md(&self.saida, &self.saida, &mut out);
        out.sort();
        out
    }

    fn notas_logs_saida(&self) -> Vec<String> {
        self.listar_notas_saida()
            .into_iter()
            .filter(|rel| !rel.ends_with("/Memória Claude.md") && *rel != "Memória Claude.md")
            .filter(|rel| {
                let txt = fs::read_to_string(self.saida.join(rel)).unwrap_or_default();
                txt.contains("  - log")
            })
            .collect()
    }

    fn ler_nota(&self, rel: &str) -> String {
        fs::read_to_string(self.saida.join(rel)).expect("ler nota")
    }
}

fn coletar_md(raiz: &Path, atual: &Path, out: &mut Vec<String>) {
    let Ok(entradas) = fs::read_dir(atual) else {
        return;
    };
    for ent in entradas.flatten() {
        let p = ent.path();
        if p.is_dir() {
            coletar_md(raiz, &p, out);
        } else if p
            .extension()
            .and_then(|e| e.to_str())
            .is_some_and(|e| e.eq_ignore_ascii_case("md"))
        {
            if let Ok(rel) = p.strip_prefix(raiz) {
                out.push(rel.to_string_lossy().replace('\\', "/"));
            }
        }
    }
}

fn snapshot_arvore(raiz: &Path) -> BTreeMap<String, Vec<u8>> {
    let mut mapa = BTreeMap::new();
    let mut stack = vec![raiz.to_path_buf()];
    while let Some(dir) = stack.pop() {
        let Ok(entradas) = fs::read_dir(&dir) else {
            continue;
        };
        for ent in entradas.flatten() {
            let p = ent.path();
            if p.is_dir() {
                stack.push(p);
            } else if let Ok(rel) = p.strip_prefix(raiz) {
                let bytes = fs::read(&p).unwrap_or_default();
                mapa.insert(rel.to_string_lossy().replace('\\', "/"), bytes);
            }
        }
    }
    mapa
}

fn linha_usuario(texto: &str, ts: &str, sessao: &str, cwd: &Path) -> String {
    let v = json!({
        "type": "user",
        "timestamp": ts,
        "sessionId": sessao,
        "cwd": cwd.to_string_lossy(),
        "message": { "role": "user", "content": texto }
    });
    format!("{v}\n")
}

fn linha_assistente(texto: &str, ts: &str, sessao: &str) -> String {
    let v = json!({
        "type": "assistant",
        "timestamp": ts,
        "sessionId": sessao,
        "message": { "role": "assistant", "stop_reason": "end_turn", "content": [{ "type": "text", "text": texto }] }
    });
    format!("{v}\n")
}

fn linha_tool_use(nome: &str, ts: &str, sessao: &str) -> String {
    let v = json!({
        "type": "assistant",
        "timestamp": ts,
        "sessionId": sessao,
        "message": { "role": "assistant", "stop_reason": "tool_use", "content": [{ "type": "tool_use", "name": nome, "input": { "command": "cargo test" } }] }
    });
    format!("{v}\n")
}

fn linha_sidechain_usuario(texto: &str, ts: &str, sessao: &str, cwd: &Path) -> String {
    let v = json!({
        "type": "user",
        "isSidechain": true,
        "timestamp": ts,
        "sessionId": sessao,
        "cwd": cwd.to_string_lossy(),
        "message": { "role": "user", "content": texto }
    });
    format!("{v}\n")
}

fn linha_sidechain_assistente(texto: &str, ts: &str, sessao: &str) -> String {
    let v = json!({
        "type": "assistant",
        "isSidechain": true,
        "timestamp": ts,
        "sessionId": sessao,
        "message": { "role": "assistant", "stop_reason": "end_turn", "content": [{ "type": "text", "text": texto }] }
    });
    format!("{v}\n")
}

fn contar_entradas(markdown: &str) -> usize {
    markdown
        .lines()
        .filter(|l| l.starts_with("## ") && l.contains('/'))
        .count()
}

fn parse_utc(iso: &str) -> DateTime<Utc> {
    DateTime::parse_from_rfc3339(iso)
        .expect("data valida")
        .with_timezone(&Utc)
}

fn definir_mtime(caminho: &Path, instante: SystemTime) {
    let arq = File::options()
        .write(true)
        .open(caminho)
        .expect("abrir para mtime");
    arq.set_modified(instante).expect("set_modified");
}

#[test]
fn cria_log_com_titulo_e_uma_entrada() {
    let c = Cenario::novo(false);
    let motor = c.motor(ModoLogs::Ativo);
    let eventos: Arc<Mutex<Vec<EventoMotor>>> = Arc::new(Mutex::new(Vec::new()));
    let ev_clone = Arc::clone(&eventos);
    motor.definir_observador(Box::new(move |ev| {
        ev_clone.lock().unwrap().push(ev.clone());
    }));

    let jsonl = format!(
        "{}{}",
        linha_usuario("Ajusta o timeout da fila", T1, "sess-1", &c.cofre),
        linha_assistente("Ajustado para 30s.", T2, "sess-1"),
    );
    let caminho = c.escrever_transcript("sess-1.jsonl", &jsonl);

    let res = motor.sincronizar_transcript(&caminho, OpcoesSync::default());
    assert_eq!(res.status, StatusSync::Criada);
    assert_eq!(res.entradas_adicionadas, 1);
    let nota_rel = res.nota.as_deref().expect("nota criada");
    assert_eq!(
        nota_rel,
        "Knowledge/Logs/21-10-2026 - 12h00 - Ajusta o timeout da fila.md"
    );

    let conteudo = c.ler_nota(nota_rel);
    assert!(conteudo.contains("# Ajusta o timeout da fila"));
    assert!(conteudo.contains("sessao: local_sess-1"));
    assert!(conteudo.contains("up: \"[[Memória Claude]]\""));
    assert!(conteudo.contains("jsonl: \"sess-1.jsonl\""));
    assert!(conteudo.contains("**Solicitação:** Ajusta o timeout da fila"));
    assert!(conteudo.contains("**Resposta:** Ajustado para 30s."));
    assert_eq!(contar_entradas(&conteudo), 1);

    let evs = eventos.lock().unwrap();
    assert_eq!(evs.len(), 1);
    assert_eq!(evs[0].agente, Agente::Claude);
    assert_eq!(evs[0].resultado.status, StatusSync::Criada);
}

#[test]
fn append_sem_alterar_antigo() {
    let c = Cenario::novo(false);
    let motor = c.motor(ModoLogs::Ativo);
    let caminho = c.escrever_transcript(
        "sess-1.jsonl",
        &format!(
            "{}{}",
            linha_usuario("Primeira pergunta", T1, "sess-1", &c.cofre),
            linha_assistente("Primeira resposta.", T2, "sess-1"),
        ),
    );

    let r1 = motor.sincronizar_transcript(&caminho, OpcoesSync::default());
    let nota_rel = r1.nota.expect("nota");
    let mut antes = c.ler_nota(&nota_rel);
    antes.push_str("\n> Anotação manual na primeira entrada.\n");
    fs::write(c.saida.join(&nota_rel), &antes).expect("adicionar anotacao manual");

    c.anexar_transcript(
        &caminho,
        &format!(
            "{}{}",
            linha_usuario("Segunda pergunta", T3, "sess-1", &c.cofre),
            linha_assistente("Segunda resposta.", T4, "sess-1"),
        ),
    );

    let r2 = motor.sincronizar_transcript(&caminho, OpcoesSync::default());
    assert_eq!(r2.status, StatusSync::Atualizada);
    assert_eq!(r2.entradas_adicionadas, 1);

    let depois = c.ler_nota(&nota_rel);
    assert_eq!(contar_entradas(&depois), 2);
    // O bloco da primeira entrada (incluindo anotação manual) permanece intocado
    let trecho_antigo = antes.split("## ").nth(2).expect("entrada 1");
    assert!(depois.contains(trecho_antigo));
    assert!(depois.contains("> Anotação manual na primeira entrada."));
    assert!(depois.contains("Segunda resposta."));
}

#[test]
fn idempotente_com_forcar() {
    let c = Cenario::novo(false);
    let motor = c.motor(ModoLogs::Ativo);
    let caminho = c.escrever_transcript(
        "sess-1.jsonl",
        &format!(
            "{}{}",
            linha_usuario("Mesma pergunta", T1, "sess-1", &c.cofre),
            linha_assistente("Mesma resposta.", T2, "sess-1"),
        ),
    );

    let r1 = motor.sincronizar_transcript(&caminho, OpcoesSync::default());
    let nota_rel = r1.nota.expect("nota");
    let conteudo_inicial = c.ler_nota(&nota_rel);

    let r2 = motor.sincronizar_transcript(
        &caminho,
        OpcoesSync {
            forcar: true,
            descarregar: false,
        },
    );
    assert_eq!(r2.status, StatusSync::SemMudanca);
    assert_eq!(r2.entradas_adicionadas, 0);
    assert_eq!(c.ler_nota(&nota_rel), conteudo_inicial);
}

#[test]
fn nao_escreve_turno_incompleto() {
    let c = Cenario::novo(false);
    let motor = c.motor(ModoLogs::Ativo);
    let caminho = c.escrever_transcript(
        "sess-1.jsonl",
        &format!(
            "{}{}",
            linha_usuario("Faz algo longo", T1, "sess-1", &c.cofre),
            linha_tool_use("Bash", T2, "sess-1"),
        ),
    );

    let res = motor.sincronizar_transcript(&caminho, OpcoesSync::default());
    assert_eq!(res.status, StatusSync::Pendente);
    assert_eq!(res.entradas_adicionadas, 0);
    assert!(c.notas_logs_saida().is_empty());

    // Mesmo após Stop (forcar=true, descarregar=false), continua pendente sem escrever
    let res_stop = motor.tratar_evento("Stop", "sess-1", None, caminho.to_str());
    assert_eq!(res_stop.status, StatusSync::Pendente);
    assert!(c.notas_logs_saida().is_empty());
}

#[test]
fn flush_escreve_turno_incompleto() {
    let c = Cenario::novo(false);
    let motor = c.motor(ModoLogs::Ativo);
    let caminho = c.escrever_transcript(
        "sess-1.jsonl",
        &format!(
            "{}{}",
            linha_usuario("Encerra a sessão no meio", T1, "sess-1", &c.cofre),
            linha_tool_use("Bash", T2, "sess-1"),
        ),
    );

    let res = motor.tratar_evento("SessionEnd", "sess-1", None, caminho.to_str());
    assert_eq!(res.status, StatusSync::Criada);
    assert_eq!(res.entradas_adicionadas, 1);
    let nota = c.ler_nota(res.nota.as_deref().expect("nota"));
    assert!(nota.contains("Encerra a sessão no meio"));
}

#[test]
fn turno_parado_vira_entrada_apos_5_min() {
    let c = Cenario::novo(false);
    let motor = c.motor(ModoLogs::Ativo);
    let caminho = c.escrever_transcript(
        "sess-1.jsonl",
        &format!(
            "{}{}{}",
            linha_usuario("Primeiro turno", T1, "sess-1", &c.cofre),
            linha_assistente("Resposta 1.", T2, "sess-1"),
            linha_usuario("Segundo turno sem resposta", T5, "sess-1", &c.cofre),
        ),
    );

    let rep1 = motor.reconciliar(false);
    assert_eq!(rep1.criadas, 1);
    let nota_rel = c.notas_logs_saida().into_iter().next().expect("nota");
    assert!(!c.ler_nota(&nota_rel).contains("Segundo turno sem resposta"));

    // Simula arquivo parado há mais de 5 minutos
    definir_mtime(&caminho, SystemTime::now() - Duration::from_secs(6 * 60));

    let rep2 = motor.reconciliar(false);
    assert_eq!(rep2.atualizadas, 1);
    assert_eq!(rep2.entradas_adicionadas, 1);
    assert!(c.ler_nota(&nota_rel).contains("Segundo turno sem resposta"));
}

#[test]
fn adota_nota_existente_pela_propriedade_sessao() {
    let c = Cenario::novo(false);
    let nota_existente = "Knowledge/Logs/21-10-2026 - 12h00 - Nota Antiga.md";
    fs::write(
        c.saida.join(nota_existente),
        "---\ntags:\n  - log\n  - claude\n  - sessao/ativo\nup: \"[[Memória Claude]]\"\nsessao: local_sess-1\nStatus da Sessão: Ativo\n---\n# Nota Antiga\n\n## Sumário\n- [[#21/10/2026 - 12:00 - Primeira|21/10/2026 - 12:00 - Primeira]]\n\n---\n\n## 21/10/2026 - 12:00 - Primeira\n\n**Solicitação:** Primeira\n\n**Resposta:** Resposta 1.\n",
    )
    .expect("escrever nota existente");

    let motor = c.motor(ModoLogs::Ativo);
    let caminho = c.escrever_transcript(
        "sess-1.jsonl",
        &format!(
            "{}{}{}{}",
            linha_usuario("Primeira", T1, "sess-1", &c.cofre),
            linha_assistente("Resposta 1.", T2, "sess-1"),
            linha_usuario("Nova entrada adotada", T3, "sess-1", &c.cofre),
            linha_assistente("Acrescentada na mesma nota.", T4, "sess-1"),
        ),
    );

    let res = motor.sincronizar_transcript(&caminho, OpcoesSync::default());
    assert_eq!(res.status, StatusSync::Atualizada);
    assert_eq!(res.nota.as_deref(), Some(nota_existente));
    assert_eq!(res.entradas_adicionadas, 1);
    assert_eq!(c.notas_logs_saida(), vec![nota_existente.to_string()]);
    assert!(c
        .ler_nota(nota_existente)
        .contains("Acrescentada na mesma nota."));
}

#[test]
fn usa_host_session_id() {
    let c = Cenario::novo(false);
    c.escrever_sessao_json(
        "999.json",
        json!({
            "sessionId": "sess-1",
            "hostSessionId": "host-abc-123",
            "kind": "interactive"
        }),
    );

    let motor = c.motor(ModoLogs::Ativo);
    let caminho = c.escrever_transcript(
        "sess-1.jsonl",
        &format!(
            "{}{}",
            linha_usuario("Pergunta com host", T1, "sess-1", &c.cofre),
            linha_assistente("Resposta com host.", T2, "sess-1"),
        ),
    );

    let res = motor.sincronizar_transcript(&caminho, OpcoesSync::default());
    assert_eq!(res.status, StatusSync::Criada);
    let conteudo = c.ler_nota(res.nota.as_deref().expect("nota"));
    assert!(conteudo.contains("sessao: host-abc-123"));
}

#[test]
fn sessoes_diferentes_logs_separados() {
    let c = Cenario::novo(false);
    let motor = c.motor(ModoLogs::Ativo);

    let p1 = c.escrever_transcript(
        "s1.jsonl",
        &format!(
            "{}{}",
            linha_usuario("Assunto Alfa", T1, "s1", &c.cofre),
            linha_assistente("Resposta Alfa.", T2, "s1"),
        ),
    );
    let p2 = c.escrever_transcript(
        "s2.jsonl",
        &format!(
            "{}{}",
            linha_usuario("Assunto Beta", T3, "s2", &c.cofre),
            linha_assistente("Resposta Beta.", T4, "s2"),
        ),
    );

    let r1 = motor.sincronizar_transcript(&p1, OpcoesSync::default());
    let r2 = motor.sincronizar_transcript(&p2, OpcoesSync::default());
    assert_eq!(r1.status, StatusSync::Criada);
    assert_eq!(r2.status, StatusSync::Criada);
    assert_ne!(r1.nota, r2.nota);

    let n1 = c.ler_nota(r1.nota.as_deref().expect("nota 1"));
    let n2 = c.ler_nota(r2.nota.as_deref().expect("nota 2"));
    assert!(n1.contains("Resposta Alfa.") && !n1.contains("Resposta Beta."));
    assert!(n2.contains("Resposta Beta.") && !n2.contains("Resposta Alfa."));
}

#[test]
fn triggers_concorrentes_geram_uma_nota() {
    let c = Cenario::novo(false);
    let caminho = c.escrever_transcript(
        "sess-1.jsonl",
        &format!(
            "{}{}{}{}",
            linha_usuario("Pergunta 1", T1, "sess-1", &c.cofre),
            linha_assistente("Resposta 1.", T2, "sess-1"),
            linha_usuario("Pergunta 2", T3, "sess-1", &c.cofre),
            linha_assistente("Resposta 2.", T4, "sess-1"),
        ),
    );

    let motor = c.motor(ModoLogs::Ativo);
    let barreira = Arc::new(Barrier::new(6));
    let mut handles = Vec::new();
    for i in 0..6 {
        let m = motor.clone();
        let b = Arc::clone(&barreira);
        let p = caminho.clone();
        handles.push(thread::spawn(move || {
            b.wait();
            if i % 2 == 0 {
                m.sincronizar_transcript(&p, OpcoesSync::default())
            } else {
                m.tratar_evento("Stop", "sess-1", None, p.to_str())
            }
        }));
    }

    for h in handles {
        let r = h.join().expect("thread sem panico");
        assert_ne!(r.status, StatusSync::Erro);
    }

    let notas = c.notas_logs_saida();
    assert_eq!(notas.len(), 1);
    assert_eq!(contar_entradas(&c.ler_nota(&notas[0])), 2);
}

#[test]
fn cwd_fora_nao_escreve() {
    let c = Cenario::novo(false);
    let motor = c.motor(ModoLogs::Ativo);
    let fora = c._dir.path().join("pasta-externa");
    fs::create_dir_all(&fora).expect("criar fora");

    let caminho = c.escrever_transcript(
        "sess-fora.jsonl",
        &format!(
            "{}{}",
            linha_usuario("Mensagem fora", T1, "sess-fora", &fora),
            linha_assistente("Resposta fora.", T2, "sess-fora"),
        ),
    );

    let res = motor.sincronizar_transcript(&caminho, OpcoesSync::default());
    assert_eq!(res.status, StatusSync::Ignorada);
    assert_eq!(res.detalhe.as_deref(), Some("fora_das_pastas"));
    assert!(c.notas_logs_saida().is_empty());

    let (_, ignoradas, _) = motor.estatisticas();
    assert_eq!(ignoradas, 1);
}

#[test]
fn projeto_do_clone_usa_pasta_do_projeto() {
    let c = Cenario::novo(false);
    let clone_app = c._dir.path().join("clones/meu-app");
    fs::create_dir_all(clone_app.join("src")).expect("criar clone");
    c.criar_projeto("Meu App", "Projetos/Meu App", Some(&clone_app));

    let motor = c.motor(ModoLogs::Ativo);
    let caminho = c.escrever_transcript(
        "sess-proj.jsonl",
        &format!(
            "{}{}",
            linha_usuario("Corrige o bug", T1, "sess-proj", &clone_app.join("src")),
            linha_assistente("Corrigido.", T2, "sess-proj"),
        ),
    );

    let res = motor.sincronizar_transcript(&caminho, OpcoesSync::default());
    assert_eq!(res.status, StatusSync::Criada);
    let rel = res.nota.as_deref().expect("nota");
    assert_eq!(
        rel,
        "Projetos/Meu App/Logs/21-10-2026 - 12h00 - Corrige o bug.md"
    );

    let nota = c.ler_nota(rel);
    assert!(nota.contains("  - \"[[Memória Claude]]\""));
    assert!(nota.contains("  - \"[[Meu App - Logs]]\""));
    assert!(nota.contains("projeto: \"[[Meu App]]\""));
}

#[test]
fn projeto_citado_liga_uma_vez() {
    let c = Cenario::novo(false);
    let clone_alfa = c._dir.path().join("clones/alfa");
    let clone_beta = c._dir.path().join("clones/beta");
    fs::create_dir_all(&clone_alfa).expect("clone alfa");
    fs::create_dir_all(&clone_beta).expect("clone beta");
    c.criar_projeto("Projeto Alfa", "Projetos/Projeto Alfa", Some(&clone_alfa));
    c.criar_projeto("Projeto Beta", "Projetos/Projeto Beta", Some(&clone_beta));

    let motor = c.motor(ModoLogs::Ativo);
    let caminho = c.escrever_transcript(
        "sess-cite.jsonl",
        &format!(
            "{}{}{}{}",
            linha_usuario("Vamos mexer no Projeto Alfa", T1, "sess-cite", &c.cofre),
            linha_assistente("Feito no Alfa.", T2, "sess-cite"),
            linha_usuario("Compare com o Projeto Beta", T3, "sess-cite", &c.cofre),
            linha_assistente("Comparado.", T4, "sess-cite"),
        ),
    );

    let res = motor.sincronizar_transcript(&caminho, OpcoesSync::default());
    let nota = c.ler_nota(res.nota.as_deref().expect("nota"));
    assert!(nota.contains("projeto: \"[[Projeto Alfa]]\""));
    assert!(!nota.contains("projeto: \"[[Projeto Beta]]\""));
    assert!(nota.contains("  - \"[[Projeto Alfa - Logs]]\""));
    assert!(nota.contains("  - \"[[Projeto Beta]]\""));

    // Terceiro turno citando Projeto Beta novamente não troca `projeto:`
    c.anexar_transcript(
        &caminho,
        &format!(
            "{}{}",
            linha_usuario(
                "Mais um detalhe sobre Projeto Beta",
                T5,
                "sess-cite",
                &c.cofre
            ),
            linha_assistente("Anotado.", T6, "sess-cite"),
        ),
    );
    let r2 = motor.sincronizar_transcript(&caminho, OpcoesSync::default());
    assert_eq!(r2.status, StatusSync::Atualizada);
    let nota2 = c.ler_nota(r2.nota.as_deref().expect("nota"));
    assert!(nota2.contains("projeto: \"[[Projeto Alfa]]\""));
}

#[test]
fn modo_observar_nao_grava() {
    let c = Cenario::novo(false);
    let motor = c.motor(ModoLogs::Observar);
    let caminho = c.escrever_transcript(
        "sess-obs.jsonl",
        &format!(
            "{}{}",
            linha_usuario("Apenas observe", T1, "sess-obs", &c.cofre),
            linha_assistente("Observado.", T2, "sess-obs"),
        ),
    );

    let res = motor.sincronizar_transcript(&caminho, OpcoesSync::default());
    assert_eq!(res.status, StatusSync::Observada);
    assert_eq!(res.entradas_adicionadas, 1);
    assert!(c.notas_logs_saida().is_empty());

    // Segunda chamada não usa offset da observação anterior porque offset guardado é 0
    let res2 = motor.sincronizar_transcript(&caminho, OpcoesSync::default());
    assert_eq!(res2.status, StatusSync::Observada);
}

#[test]
fn reconciliar_so_o_que_mudou() {
    let c = Cenario::novo(false);
    let motor = c.motor(ModoLogs::Ativo);

    let p_antiga = c.escrever_transcript(
        "s-antiga.jsonl",
        &format!(
            "{}{}",
            linha_usuario("Sessão antiga", T1, "s-antiga", &c.cofre),
            linha_assistente("Ok antiga.", T2, "s-antiga"),
        ),
    );
    let p_ativa = c.escrever_transcript(
        "s-ativa.jsonl",
        &format!(
            "{}{}",
            linha_usuario("Sessão ativa", T3, "s-ativa", &c.cofre),
            linha_assistente("Ok ativa.", T4, "s-ativa"),
        ),
    );
    let p_velha_10d = c.escrever_transcript(
        "s-10dias.jsonl",
        &format!(
            "{}{}",
            linha_usuario("De dez dias atrás", T1, "s-10dias", &c.cofre),
            linha_assistente("Muito velha.", T2, "s-10dias"),
        ),
    );

    let agora = SystemTime::now();
    definir_mtime(&p_antiga, agora - Duration::from_secs(120));
    definir_mtime(&p_ativa, agora - Duration::from_secs(60));
    definir_mtime(&p_velha_10d, agora - Duration::from_secs(10 * 86_400));

    let rep1 = motor.reconciliar(false);
    assert_eq!(rep1.verificadas, 2);
    assert_eq!(rep1.criadas, 2);

    // Só s-ativa recebe novo turno
    c.anexar_transcript(
        &p_ativa,
        &format!(
            "{}{}",
            linha_usuario("Novo turno ativa", T5, "s-ativa", &c.cofre),
            linha_assistente("Atualizada.", T6, "s-ativa"),
        ),
    );
    definir_mtime(&p_ativa, SystemTime::now());

    let rep2 = motor.reconciliar(false);
    assert_eq!(rep2.verificadas, 1);
    assert_eq!(rep2.atualizadas, 1);
    assert_eq!(rep2.entradas_adicionadas, 1);

    // Mesmo com forcar=true, s-10dias (sem checkpoint) continua respeitando a janela de 7 dias
    let rep3 = motor.reconciliar(true);
    assert_eq!(rep3.verificadas, 2);
    assert_eq!(c.notas_logs_saida().len(), 2);
}

#[test]
fn recupera_entradas_com_app_fechado() {
    let c = Cenario::novo(false);
    let motor = c.motor(ModoLogs::Ativo);
    let caminho = c.escrever_transcript(
        "sess-1.jsonl",
        &format!(
            "{}{}",
            linha_usuario("Entrada A", T1, "sess-1", &c.cofre),
            linha_assistente("Resp A.", T2, "sess-1"),
        ),
    );
    definir_mtime(&caminho, SystemTime::now() - Duration::from_secs(300));
    motor.reconciliar(false);

    c.anexar_transcript(
        &caminho,
        &format!(
            "{}{}{}{}",
            linha_usuario("Entrada B", T3, "sess-1", &c.cofre),
            linha_assistente("Resp B.", T4, "sess-1"),
            linha_usuario("Entrada C", T5, "sess-1", &c.cofre),
            linha_assistente("Resp C.", T6, "sess-1"),
        ),
    );

    let rep = motor.reconciliar(false);
    assert_eq!(rep.atualizadas, 1);
    assert_eq!(rep.entradas_adicionadas, 2);

    let notas = c.notas_logs_saida();
    assert_eq!(notas.len(), 1);
    assert_eq!(contar_entradas(&c.ler_nota(&notas[0])), 3);
}

#[test]
fn titulo_escolhido_vs_sessions_json() {
    // 1) sessions/*.json com nameSource = "user" ganha de customTitle e do prompt
    let c1 = Cenario::novo(false);
    c1.escrever_sessao_json(
        "101.json",
        json!({
            "sessionId": "s-user",
            "name": "Nome do Usuário",
            "nameSource": "user",
            "kind": "interactive"
        }),
    );
    let p1 = c1.escrever_transcript(
        "s-user.jsonl",
        &format!(
            "{}{}{}",
            json!({"type":"custom-title","sessionId":"s-user","customTitle":"Título customizado"})
                .to_string()
                + "\n",
            linha_usuario("Prompt inicial longo", T1, "s-user", &c1.cofre),
            linha_assistente("Ok.", T2, "s-user"),
        ),
    );
    let r1 = c1
        .motor(ModoLogs::Ativo)
        .sincronizar_transcript(&p1, OpcoesSync::default());
    assert_eq!(
        r1.nota.as_deref(),
        Some("Knowledge/Logs/21-10-2026 - 12h00 - Nome do Usuário.md")
    );

    // 2) sessions/*.json sem nameSource = "user" cai para customTitle
    let c2 = Cenario::novo(false);
    c2.escrever_sessao_json(
        "102.json",
        json!({
            "sessionId": "s-custom",
            "name": "Nome automático",
            "nameSource": "auto",
            "kind": "interactive"
        }),
    );
    let p2 = c2.escrever_transcript(
        "s-custom.jsonl",
        &format!(
            "{}{}{}",
            json!({"type":"custom-title","sessionId":"s-custom","customTitle":"Título customizado"})
                .to_string() + "\n",
            linha_usuario("Prompt inicial", T1, "s-custom", &c2.cofre),
            linha_assistente("Ok.", T2, "s-custom"),
        ),
    );
    let r2 = c2
        .motor(ModoLogs::Ativo)
        .sincronizar_transcript(&p2, OpcoesSync::default());
    assert_eq!(
        r2.nota.as_deref(),
        Some("Knowledge/Logs/21-10-2026 - 12h00 - Título customizado.md")
    );

    // 3) titulo_pendente no checkpoint ganha de sessions/*.json e customTitle
    let c3 = Cenario::novo(false);
    c3.escrever_sessao_json(
        "103.json",
        json!({
            "sessionId": "s-pend",
            "name": "Nome do Usuário",
            "nameSource": "user",
            "kind": "interactive"
        }),
    );
    let (mut cps, _) = Checkpoints::carregar(&c3.caminho_cp);
    cps.definir(
        "s-pend",
        Checkpoint {
            sessao: "s-pend".to_string(),
            titulo_pendente: Some("Título Pendente Escolhido".to_string()),
            ..Default::default()
        },
    );
    let p3 = c3.escrever_transcript(
        "s-pend.jsonl",
        &format!(
            "{}{}",
            linha_usuario("Prompt qualquer", T1, "s-pend", &c3.cofre),
            linha_assistente("Ok.", T2, "s-pend"),
        ),
    );
    let r3 = c3
        .motor_com_cp(ModoLogs::Ativo, cps)
        .sincronizar_transcript(&p3, OpcoesSync::default());
    assert_eq!(
        r3.nota.as_deref(),
        Some("Knowledge/Logs/21-10-2026 - 12h00 - Título Pendente Escolhido.md")
    );
}

#[test]
fn nota_apagada_nao_recria() {
    let c = Cenario::novo(false);
    let motor = c.motor(ModoLogs::Ativo);
    let caminho = c.escrever_transcript(
        "sess-1.jsonl",
        &format!(
            "{}{}",
            linha_usuario("Criar nota", T1, "sess-1", &c.cofre),
            linha_assistente("Criada.", T2, "sess-1"),
        ),
    );

    let criada = motor.sincronizar_transcript(&caminho, OpcoesSync::default());
    let nota_rel = criada.nota.expect("nota criada");
    fs::remove_file(c.saida.join(&nota_rel)).expect("apagar nota");
    motor.nota_apagada(&nota_rel);

    c.anexar_transcript(
        &caminho,
        &format!(
            "{}{}",
            linha_usuario("Mais mensagens", T3, "sess-1", &c.cofre),
            linha_assistente("Ignorada.", T4, "sess-1"),
        ),
    );

    let rep = motor.reconciliar(true);
    assert_eq!(rep.criadas, 0);
    let res = motor.sincronizar_transcript(
        &caminho,
        OpcoesSync {
            forcar: true,
            descarregar: true,
        },
    );
    assert_eq!(res.status, StatusSync::Ignorada);
    assert!(c.notas_logs_saida().is_empty());
}

#[test]
fn subagente_vira_subnota() {
    let c = Cenario::novo(false);
    let motor = c.motor(ModoLogs::Ativo);
    let caminho = c.escrever_transcript(
        "sess-1.jsonl",
        &format!(
            "{}{}",
            linha_usuario("Investigue o projeto", T1, "sess-1", &c.cofre),
            linha_assistente("Deleguei para subagente.", T2, "sess-1"),
        ),
    );

    let pasta_sub = c.pasta_claude.join("projects/proj/sess-1/subagents");
    fs::create_dir_all(&pasta_sub).expect("criar subagents");

    // Subagente concluído
    fs::write(
        pasta_sub.join("agent-a1.meta.json"),
        json!({
            "agentType": "Explore",
            "description": "Analisar arquitetura",
            "model": "claude-sonnet",
            "finished": true
        })
        .to_string(),
    )
    .expect("meta sub1");
    let prompt_longo = "X".repeat(1600);
    fs::write(
        pasta_sub.join("agent-a1.jsonl"),
        format!(
            "{}{}",
            linha_sidechain_usuario(&prompt_longo, T1, "sess-1", &c.cofre),
            linha_sidechain_assistente("Análise concluída.", T2, "sess-1"),
        ),
    )
    .expect("jsonl sub1");

    // Subagente não concluído não deve gerar subnota
    fs::write(
        pasta_sub.join("agent-a2.meta.json"),
        json!({ "agentType": "Plan", "finished": false }).to_string(),
    )
    .expect("meta sub2");
    fs::write(
        pasta_sub.join("agent-a2.jsonl"),
        format!(
            "{}{}",
            linha_sidechain_usuario("Em andamento", T3, "sess-1", &c.cofre),
            linha_sidechain_assistente("Parcial.", T4, "sess-1"),
        ),
    )
    .expect("jsonl sub2");

    let res = motor.sincronizar_transcript(&caminho, OpcoesSync::default());
    assert_eq!(res.status, StatusSync::Criada);

    let notas = c.notas_logs_saida();
    let subnotas: Vec<&String> = notas
        .iter()
        .filter(|n| n.contains("/Subagentes/"))
        .collect();
    assert_eq!(subnotas.len(), 1);

    let txt_sub = c.ler_nota(subnotas[0]);
    assert!(txt_sub.contains("  - subagente"));
    assert!(txt_sub.contains("sessao: agent-a1"));
    assert!(txt_sub.contains("sessao_pai: \"sess-1\""));
    assert!(txt_sub.contains("subagente_tipo: \"Explore\""));
    assert!(txt_sub.contains("modelo: \"claude-sonnet\""));
    assert!(txt_sub.contains("# Subagente - Analisar arquitetura"));
    assert!(txt_sub.contains("## 21/10/2026 - 12:00 - Analisar arquitetura"));
    // Prompt truncado em 1500 caracteres + …
    assert!(txt_sub.contains(&format!("{}…", "X".repeat(1500))));
    assert!(!txt_sub.contains(&"X".repeat(1505)));

    let txt_pai = c.ler_nota(res.nota.as_deref().expect("pai"));
    assert!(txt_pai.contains("subagentes:"));
}

#[test]
fn subagente_varios_turnos() {
    let c = Cenario::novo(false);
    let motor = c.motor(ModoLogs::Ativo);
    let caminho = c.escrever_transcript(
        "sess-1.jsonl",
        &format!(
            "{}{}",
            linha_usuario("Principal", T1, "sess-1", &c.cofre),
            linha_assistente("Ok.", T2, "sess-1"),
        ),
    );

    let pasta_sub = c.pasta_claude.join("projects/proj/sess-1/subagents");
    fs::create_dir_all(&pasta_sub).expect("criar subagents");
    fs::write(
        pasta_sub.join("agent-sub123.meta.json"),
        json!({ "agentType": "Explore", "description": "Analisar código", "finished": true })
            .to_string(),
    )
    .expect("meta");
    let sub_jsonl = pasta_sub.join("agent-sub123.jsonl");
    fs::write(
        &sub_jsonl,
        format!(
            "{}{}{}{}",
            linha_sidechain_usuario("Turno 1 do subagente", T1, "sess-1", &c.cofre),
            linha_sidechain_assistente("Resposta 1 do subagente", T2, "sess-1"),
            linha_sidechain_usuario("Turno 2 do subagente", T3, "sess-1", &c.cofre),
            linha_sidechain_assistente("Resposta 2 do subagente", T4, "sess-1"),
        ),
    )
    .expect("sub jsonl");

    motor.sincronizar_transcript(&caminho, OpcoesSync::default());
    let subnota = c
        .notas_logs_saida()
        .into_iter()
        .find(|n| n.contains("/Subagentes/"))
        .expect("subnota");
    let txt1 = c.ler_nota(&subnota);
    assert!(txt1.contains("Turno 1 do subagente"));
    assert!(txt1.contains("Turno 2 do subagente"));

    c.anexar_transcript(
        &sub_jsonl,
        &format!(
            "{}{}",
            linha_sidechain_usuario("Turno 3 do subagente", T5, "sess-1", &c.cofre),
            linha_sidechain_assistente("Resposta 3 do subagente", T6, "sess-1"),
        ),
    );
    motor.sincronizar_transcript(
        &caminho,
        OpcoesSync {
            forcar: true,
            descarregar: false,
        },
    );

    let txt2 = c.ler_nota(&subnota);
    assert_eq!(contar_entradas(&txt2), 3);
    assert!(txt2.contains("Turno 3 do subagente"));
}

#[test]
fn sessao_nao_interativa_nao_cria_log() {
    let c = Cenario::novo(false);
    let (checkpoints, _) = Checkpoints::carregar(&c.caminho_cp);
    let motor = c.motor_com_cp(ModoLogs::Ativo, checkpoints);

    let linha_sdk = json!({
        "type": "user",
        "entrypoint": "sdk-cli",
        "timestamp": T1,
        "sessionId": "sess-sdk",
        "cwd": c.cofre.to_string_lossy(),
        "message": { "role": "user", "content": "Roda em headless" }
    })
    .to_string()
        + "\n";
    let caminho = c.escrever_transcript(
        "sess-sdk.jsonl",
        &format!("{linha_sdk}{}", linha_assistente("Feito.", T2, "sess-sdk")),
    );

    let res = motor.sincronizar_transcript(&caminho, OpcoesSync::default());
    assert_eq!(res.status, StatusSync::Ignorada);
    assert_eq!(res.detalhe.as_deref(), Some("nao_interativa"));
    assert!(c.notas_logs_saida().is_empty());

    motor.salvar_checkpoints().expect("salvar cp");
    let (cps_lido, _) = Checkpoints::carregar(&c.caminho_cp);
    let cp = cps_lido.obter("sess-sdk").expect("checkpoint ignorada");
    assert_eq!(cp.ignorada, Some(true));
    assert_eq!(cp.motivo_ignorada.as_deref(), Some("nao_interativa"));
}

#[test]
fn fork_vira_subnota_do_pai() {
    let c = Cenario::novo(false);
    let motor = c.motor(ModoLogs::Ativo);

    let p_pai = c.escrever_transcript(
        "sess-pai.jsonl",
        &format!(
            "{}{}",
            linha_usuario("Conversa raiz", T1, "sess-pai", &c.cofre),
            linha_assistente("Resposta raiz.", T2, "sess-pai"),
        ),
    );
    let p_fork = c.escrever_transcript(
        "sess-fork.jsonl",
        &format!(
            "{}{}{}{}",
            linha_usuario("Conversa raiz", T1, "sess-pai", &c.cofre),
            linha_assistente("Resposta raiz.", T2, "sess-pai"),
            linha_usuario("Explora caminho alternativo", T3, "sess-fork", &c.cofre),
            linha_assistente("Resposta exclusiva do fork.", T4, "sess-fork"),
        ),
    );

    let r_pai = motor.sincronizar_transcript(&p_pai, OpcoesSync::default());
    assert_eq!(r_pai.status, StatusSync::Criada);

    let r_fork = motor.sincronizar_transcript(&p_fork, OpcoesSync::default());
    assert_eq!(r_fork.status, StatusSync::Criada);
    let fork_rel = r_fork.nota.as_deref().expect("nota fork");
    assert!(fork_rel.starts_with("Knowledge/Logs/Forks/"));
    assert!(fork_rel.contains(" - Fork - "));

    let txt_fork = c.ler_nota(fork_rel);
    assert!(txt_fork.contains("  - fork"));
    assert!(txt_fork.contains("sessao_pai: \"sess-pai\""));
    assert!(txt_fork.contains("fork_de: \"[[21-10-2026 - 12h00 - Conversa raiz]]\""));
    assert!(txt_fork.contains("up: \"[[21-10-2026 - 12h00 - Conversa raiz]]\""));
    // Só os turnos do fork entram na subnota
    assert!(txt_fork.contains("Resposta exclusiva do fork."));
    assert!(!txt_fork.contains("Resposta raiz."));
    assert_eq!(contar_entradas(&txt_fork), 1);

    let txt_pai = c.ler_nota(r_pai.nota.as_deref().expect("nota pai"));
    assert!(txt_pai.contains("forks:"));
    assert!(txt_pai.contains("Fork - Explora caminho alternativo"));
}

#[test]
fn fork_de_fork_na_raiz_sem_loop() {
    let c = Cenario::novo(false);
    let motor = c.motor(ModoLogs::Ativo);

    let p_raiz = c.escrever_transcript(
        "s-raiz.jsonl",
        &format!(
            "{}{}",
            linha_usuario("Raiz inicial", T1, "s-raiz", &c.cofre),
            linha_assistente("Resp raiz.", T2, "s-raiz"),
        ),
    );
    let p_f1 = c.escrever_transcript(
        "s-f1.jsonl",
        &format!(
            "{}{}{}{}",
            linha_usuario("Raiz inicial", T1, "s-raiz", &c.cofre),
            linha_assistente("Resp raiz.", T2, "s-raiz"),
            linha_usuario("Primeiro fork", T3, "s-f1", &c.cofre),
            linha_assistente("Resp f1.", T4, "s-f1"),
        ),
    );
    let p_f2 = c.escrever_transcript(
        "s-f2.jsonl",
        &format!(
            "{}{}{}{}{}{}",
            linha_usuario("Raiz inicial", T1, "s-raiz", &c.cofre),
            linha_assistente("Resp raiz.", T2, "s-raiz"),
            linha_usuario("Primeiro fork", T3, "s-f1", &c.cofre),
            linha_assistente("Resp f1.", T4, "s-f1"),
            linha_usuario("Segundo fork aninhado", T5, "s-f2", &c.cofre),
            linha_assistente("Resp f2.", T6, "s-f2"),
        ),
    );

    let r_raiz = motor.sincronizar_transcript(&p_raiz, OpcoesSync::default());
    let r_f1 = motor.sincronizar_transcript(&p_f1, OpcoesSync::default());
    let r_f2 = motor.sincronizar_transcript(&p_f2, OpcoesSync::default());

    assert_eq!(r_raiz.status, StatusSync::Criada);
    assert_eq!(r_f1.status, StatusSync::Criada);
    assert_eq!(r_f2.status, StatusSync::Criada);

    let f2_rel = r_f2.nota.as_deref().expect("nota f2");
    assert!(f2_rel.starts_with("Knowledge/Logs/Forks/"));
    assert!(!f2_rel.contains("Forks/Forks"));

    let txt_f2 = c.ler_nota(f2_rel);
    assert!(txt_f2.contains("sessao_pai: \"s-f1\""));
    assert!(txt_f2.contains("fork_de: \"[[21-10-2026 - 12h10 - Fork - Primeiro fork]]\""));
    assert!(txt_f2.contains("Resp f2."));
    assert!(!txt_f2.contains("Resp f1."));
    assert!(!txt_f2.contains("Resp raiz."));

    // Também testa guarda explícita contra laço nos checkpoints
    let (mut cps_laco, _) = Checkpoints::carregar(&c.caminho_cp);
    let note_b = "Knowledge/Logs/b.md";
    let note_a = "Knowledge/Logs/a.md";
    fs::write(c.saida.join(note_b), "---\nsessao: s-b\n---\n# B\n").expect("b");
    fs::write(c.saida.join(note_a), "---\nsessao: s-a\n---\n# A\n").expect("a");
    cps_laco.definir(
        "s-a",
        Checkpoint {
            sessao: "s-a".into(),
            nota_log: Some(note_a.into()),
            fork_registrado: Some("s-b".into()),
            ..Default::default()
        },
    );
    cps_laco.definir(
        "s-b",
        Checkpoint {
            sessao: "s-b".into(),
            nota_log: Some(note_b.into()),
            fork_registrado: Some("s-a".into()),
            ..Default::default()
        },
    );
    let motor_laco = c.motor_com_cp(ModoLogs::Ativo, cps_laco);
    let p_fc = c.escrever_transcript(
        "s-c.jsonl",
        &format!(
            "{}{}{}{}",
            linha_usuario("Base B", T1, "s-b", &c.cofre),
            linha_assistente("Resp B.", T2, "s-b"),
            linha_usuario("Fork C em ciclo", T3, "s-c", &c.cofre),
            linha_assistente("Resp C.", T4, "s-c"),
        ),
    );
    let res_laco = motor_laco.sincronizar_transcript(&p_fc, OpcoesSync::default());
    assert_eq!(res_laco.status, StatusSync::Criada);
}

#[test]
fn fork_sem_pai_vira_nota_propria() {
    let c = Cenario::novo(false);
    let motor = c.motor(ModoLogs::Ativo);

    // O transcript do pai "pai-sumido" não existe em pasta_claude
    let p_fork = c.escrever_transcript(
        "fork-orfao.jsonl",
        &format!(
            "{}{}{}{}",
            linha_usuario("Contexto do pai sumido", T1, "pai-sumido", &c.cofre),
            linha_assistente("Resposta antiga.", T2, "pai-sumido"),
            linha_usuario("Continuando sozinho", T3, "fork-orfao", &c.cofre),
            linha_assistente("Resposta no fork órfão.", T4, "fork-orfao"),
        ),
    );

    let res = motor.sincronizar_transcript(&p_fork, OpcoesSync::default());
    assert_eq!(res.status, StatusSync::Criada);
    let rel = res.nota.as_deref().expect("nota fork orfao");
    assert!(rel.starts_with("Knowledge/Logs/"));
    assert!(!rel.contains("/Forks/"));

    let txt = c.ler_nota(rel);
    assert!(txt.contains("  - fork"));
    assert!(txt.contains("sessao_pai: \"pai-sumido\""));
    assert!(!txt.contains("fork_de:"));
    assert!(txt.contains("Resposta no fork órfão."));
}

#[test]
fn nota_antiga_de_fork_continua_no_mesmo_arquivo() {
    let c = Cenario::novo(false);
    let nota_antiga = "Knowledge/Logs/21-10-2026 - 12h00 - Fork legado.md";
    fs::write(
        c.saida.join(nota_antiga),
        "---\ntags:\n  - log\n  - claude\n  - fork\n  - sessao/ativo\nup: \"[[Memória Claude]]\"\nsessao: local_sess-fork\nStatus da Sessão: Ativo\n---\n# Fork legado\n\n## Sumário\n- [[#21/10/2026 - 12:00 - Turno do pai|21/10/2026 - 12:00 - Turno do pai]]\n\n---\n\n## 21/10/2026 - 12:00 - Turno do pai\n\n**Solicitação:** Turno do pai\n\n**Resposta:** Resp pai.\n",
    )
    .expect("nota antiga");

    let (mut cps, _) = Checkpoints::carregar(&c.caminho_cp);
    cps.definir(
        "sess-fork",
        Checkpoint {
            sessao: "sess-fork".into(),
            host_session_id: "local_sess-fork".into(),
            nota_log: Some(nota_antiga.into()),
            ..Default::default()
        },
    );
    let motor = c.motor_com_cp(ModoLogs::Ativo, cps);

    let p_fork = c.escrever_transcript(
        "sess-fork.jsonl",
        &format!(
            "{}{}{}{}",
            linha_usuario("Turno do pai", T1, "sess-pai", &c.cofre),
            linha_assistente("Resp pai.", T2, "sess-pai"),
            linha_usuario("Novo turno no legado", T3, "sess-fork", &c.cofre),
            linha_assistente("Acrescentado no legado.", T4, "sess-fork"),
        ),
    );

    let res = motor.sincronizar_transcript(&p_fork, OpcoesSync::default());
    assert_eq!(res.status, StatusSync::Atualizada);
    assert_eq!(res.nota.as_deref(), Some(nota_antiga));
    assert_eq!(c.notas_logs_saida(), vec![nota_antiga.to_string()]);
    let txt = c.ler_nota(nota_antiga);
    assert!(txt.contains("Turno do pai"));
    assert!(txt.contains("Acrescentado no legado."));
}

#[test]
fn sessao_externa_cria_nota_gemini() {
    let c = Cenario::novo(false);
    let motor = c.motor(ModoLogs::Ativo);
    let fonte = c._dir.path().join("antigravity/conv-gem-1.pb");
    fs::create_dir_all(fonte.parent().expect("pai")).expect("dir");
    fs::write(&fonte, b"db").expect("db");

    let sessao = SessaoExterna {
        agente: Agente::Gemini,
        id: "conv-gem-1".into(),
        id_host: Some("gem-host-99".into()),
        turnos: vec![Turno {
            inicio: parse_utc(T1),
            texto_usuario: "Explica o índice de busca".into(),
            imagens: 0,
            textos_assistente: vec!["O índice varre arquivos Markdown.".into()],
            arquivos_modificados: Vec::new(),
            comandos: Vec::new(),
            completo: true,
            id_sessao: None,
        }],
        cwd: Some(c.cofre.to_string_lossy().into_owned()),
        titulo: Some("Índice Antigravity".into()),
        caminho_fonte: fonte,
        tamanho: 120,
        mtime_ms: 1_761_058_800_000,
    };

    let res1 = motor.sincronizar_externa(sessao.clone(), OpcoesSync::default());
    assert_eq!(res1.status, StatusSync::Criada);
    assert_eq!(res1.entradas_adicionadas, 1);
    let rel = res1.nota.as_deref().expect("nota gemini");
    let txt = c.ler_nota(rel);
    assert!(txt.contains("  - gemini"));
    assert!(txt.contains("sessao: gem-host-99"));
    assert!(txt.contains("# Índice Antigravity"));
    assert!(txt.contains("**Resposta:** O índice varre arquivos Markdown."));

    // Mesmos tamanho e mtime_ms devolvem SemMudanca
    let res2 = motor.sincronizar_externa(sessao, OpcoesSync::default());
    assert_eq!(res2.status, StatusSync::SemMudanca);
}

#[test]
fn tres_sessoes_paralelas_sem_duplicar() {
    let c = Cenario::novo(false);
    let p1 = c.escrever_transcript(
        "s1.jsonl",
        &format!(
            "{}{}",
            linha_usuario("Sessão 1 turno 1", T1, "s1", &c.cofre),
            linha_assistente("Resp S1-T1.", T2, "s1"),
        ),
    );
    let p2 = c.escrever_transcript(
        "s2.jsonl",
        &format!(
            "{}{}{}{}",
            linha_usuario("Sessão 2 turno 1", T1, "s2", &c.cofre),
            linha_assistente("Resp S2-T1.", T2, "s2"),
            linha_usuario("Sessão 2 turno 2", T3, "s2", &c.cofre),
            linha_assistente("Resp S2-T2.", T4, "s2"),
        ),
    );
    let p3 = c.escrever_transcript(
        "s3.jsonl",
        &format!(
            "{}{}{}{}{}{}",
            linha_usuario("Sessão 3 turno 1", T1, "s3", &c.cofre),
            linha_assistente("Resp S3-T1.", T2, "s3"),
            linha_usuario("Sessão 3 turno 2", T3, "s3", &c.cofre),
            linha_assistente("Resp S3-T2.", T4, "s3"),
            linha_usuario("Sessão 3 turno 3", T5, "s3", &c.cofre),
            linha_assistente("Resp S3-T3.", T6, "s3"),
        ),
    );

    let motor = c.motor(ModoLogs::Ativo);
    let barreira = Arc::new(Barrier::new(6));
    let caminhos = [p1, p2, p3];
    let mut handles = Vec::new();
    for i in 0..6 {
        let m = motor.clone();
        let b = Arc::clone(&barreira);
        let p = caminhos[i % 3].clone();
        handles.push(thread::spawn(move || {
            b.wait();
            let a = m.sincronizar_transcript(&p, OpcoesSync::default());
            let b_res = m.sincronizar_transcript(
                &p,
                OpcoesSync {
                    forcar: true,
                    descarregar: false,
                },
            );
            (a, b_res)
        }));
    }

    for h in handles {
        let (a, b_res) = h.join().expect("thread");
        assert_ne!(a.status, StatusSync::Erro);
        assert_ne!(b_res.status, StatusSync::Erro);
    }

    let notas = c.notas_logs_saida();
    assert_eq!(notas.len(), 3);

    let mut contagens: BTreeSet<(usize, bool)> = BTreeSet::new();
    for rel in notas {
        let txt = c.ler_nota(&rel);
        let n = contar_entradas(&txt);
        let isolada = match n {
            1 => {
                txt.contains("Resp S1-T1.")
                    && !txt.contains("Resp S2-")
                    && !txt.contains("Resp S3-")
            }
            2 => {
                txt.contains("Resp S2-T1.")
                    && txt.contains("Resp S2-T2.")
                    && !txt.contains("Resp S1-")
                    && !txt.contains("Resp S3-")
            }
            3 => {
                txt.contains("Resp S3-T1.")
                    && txt.contains("Resp S3-T2.")
                    && txt.contains("Resp S3-T3.")
                    && !txt.contains("Resp S1-")
                    && !txt.contains("Resp S2-")
            }
            _ => false,
        };
        assert!(isolada, "nota inesperada: {rel}");
        contagens.insert((n, isolada));
    }
    assert_eq!(contagens.len(), 3);
}

#[test]
fn saida_diferente_do_cofre_nao_escreve_no_cofre() {
    let c = Cenario::novo(true);
    let clone_app = c._dir.path().join("clones/meu-app");
    fs::create_dir_all(&clone_app).expect("clone");
    c.criar_projeto("Meu App", "Projetos/Meu App", Some(&clone_app));

    let antes_cofre = snapshot_arvore(&c.cofre);

    let motor = c.motor(ModoLogs::Ativo);
    let p_pai = c.escrever_transcript(
        "s-pai.jsonl",
        &format!(
            "{}{}",
            linha_usuario("Principal em sombra", T1, "s-pai", &clone_app),
            linha_assistente("Resp sombra pai.", T2, "s-pai"),
        ),
    );
    let pasta_sub = c.pasta_claude.join("projects/proj/s-pai/subagents");
    fs::create_dir_all(&pasta_sub).expect("subagents");
    fs::write(
        pasta_sub.join("agent-sub9.meta.json"),
        json!({ "agentType": "Explore", "finished": true }).to_string(),
    )
    .expect("meta");
    fs::write(
        pasta_sub.join("agent-sub9.jsonl"),
        format!(
            "{}{}",
            linha_sidechain_usuario("Subagente sombra", T1, "s-pai", &clone_app),
            linha_sidechain_assistente("Resp sub sombra.", T2, "s-pai"),
        ),
    )
    .expect("sub jsonl");

    let p_fork = c.escrever_transcript(
        "s-fork.jsonl",
        &format!(
            "{}{}{}{}",
            linha_usuario("Principal em sombra", T1, "s-pai", &clone_app),
            linha_assistente("Resp sombra pai.", T2, "s-pai"),
            linha_usuario("Fork em sombra", T3, "s-fork", &clone_app),
            linha_assistente("Resp fork sombra.", T4, "s-fork"),
        ),
    );

    let r_pai = motor.sincronizar_transcript(&p_pai, OpcoesSync::default());
    let r_fork = motor.sincronizar_transcript(&p_fork, OpcoesSync::default());
    let r_ext = motor.sincronizar_externa(
        SessaoExterna {
            agente: Agente::Gemini,
            id: "gem-sombra".into(),
            id_host: None,
            turnos: vec![Turno {
                inicio: parse_utc(T1),
                texto_usuario: "Nota gemini sombra".into(),
                imagens: 0,
                textos_assistente: vec!["Gravada apenas em saída.".into()],
                arquivos_modificados: Vec::new(),
                comandos: Vec::new(),
                completo: true,
                id_sessao: None,
            }],
            cwd: Some(c.cofre.to_string_lossy().into_owned()),
            titulo: None,
            caminho_fonte: c._dir.path().join("gem.pb"),
            tamanho: 50,
            mtime_ms: 1_761_058_800_000,
        },
        OpcoesSync::default(),
    );

    assert_eq!(r_pai.status, StatusSync::Criada);
    assert_eq!(r_fork.status, StatusSync::Criada);
    assert_eq!(r_ext.status, StatusSync::Criada);

    // O cofre não sofreu nenhuma escrita ou alteração
    assert_eq!(snapshot_arvore(&c.cofre), antes_cofre);

    // Todas as notas (pai, subagente, fork e gemini) foram gravadas em saida
    let notas_saida = c.notas_logs_saida();
    assert_eq!(notas_saida.len(), 4);
    assert!(notas_saida
        .iter()
        .any(|n| n.starts_with("Projetos/Meu App/Logs/Forks/")));
    assert!(notas_saida
        .iter()
        .any(|n| n.starts_with("Projetos/Meu App/Logs/Subagentes/")));
    assert!(notas_saida.iter().any(|n| n.starts_with("Knowledge/Logs/")));
}
