//! Testes da leitura de sessões (Claude Code e Antigravity) para a tela Sessões de IA.

use std::fs;
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use ai_ecosystem_logs::sessoes::{ler_prefixo, ler_sessao, listar_sessoes, LIMITE_PREFIXO};
use serde_json::json;
use tempfile::TempDir;

fn linha_usuario(id: &str, texto: &str) -> String {
    let obj = json!({
        "type": "user",
        "timestamp": "2026-10-21T15:00:00.000Z",
        "sessionId": id,
        "cwd": "C:\\x",
        "message": { "role": "user", "content": texto }
    });
    format!("{obj}\n")
}

fn linha_assistente(texto: &str) -> String {
    let obj = json!({
        "type": "assistant",
        "timestamp": "2026-10-21T15:00:30.000Z",
        "message": {
            "role": "assistant",
            "stop_reason": "end_turn",
            "content": [{ "type": "text", "text": texto }]
        }
    });
    format!("{obj}\n")
}

fn escrever_claude(pasta: &Path, projeto: &str, id: &str, conteudo: &str) -> PathBuf {
    let dir = pasta.join("projects").join(projeto);
    fs::create_dir_all(&dir).expect("criar pasta do projeto");
    let caminho = dir.join(format!("{id}.jsonl"));
    fs::write(&caminho, conteudo).expect("escrever transcript");
    caminho
}

fn escrever_antigravity(home: &Path, id: &str, texto: &str) -> PathBuf {
    let caminho = home
        .join("brain")
        .join(id)
        .join(".system_generated")
        .join("logs")
        .join("transcript_full.jsonl");
    fs::create_dir_all(caminho.parent().expect("pai")).expect("criar pasta de logs");
    let usuario = json!({
        "step_index": 0,
        "source": "USER_EXPLICIT",
        "type": "USER_INPUT",
        "status": "DONE",
        "created_at": "2026-10-21T15:00:00.000Z",
        "content": format!("<USER_REQUEST>\n{texto}\n</USER_REQUEST>")
    });
    let resposta = json!({
        "step_index": 1,
        "source": "MODEL",
        "type": "PLANNER_RESPONSE",
        "status": "DONE",
        "created_at": "2026-10-21T15:00:30.000Z",
        "content": "Resposta do modelo."
    });
    fs::write(&caminho, format!("{usuario}\n{resposta}\n")).expect("escrever transcript_full");
    caminho
}

fn definir_mtime(caminho: &Path, momento: SystemTime) {
    let arquivo = fs::OpenOptions::new()
        .write(true)
        .open(caminho)
        .expect("abrir para ajustar mtime");
    arquivo.set_modified(momento).expect("ajustar mtime");
}

fn agora_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .expect("relógio")
        .as_millis() as u64
}

#[test]
fn lista_sessao_do_claude_com_titulo_do_primeiro_pedido() {
    let pasta = TempDir::new().expect("tempdir");
    let conteudo = format!(
        "{}{}",
        linha_usuario("a", "Olá mundo"),
        linha_assistente("Oi")
    );
    escrever_claude(pasta.path(), "p", "a", &conteudo);

    let lista = listar_sessoes(pasta.path(), &[], 0, 10);
    assert_eq!(lista.len(), 1);
    assert_eq!(lista[0].agente, "claude");
    assert_eq!(lista[0].id, "a");
    assert_eq!(lista[0].titulo, "Olá mundo");
    assert_eq!(lista[0].cwd.as_deref(), Some("C:\\x"));
    assert!(!lista[0].oculta);
}

#[test]
fn lista_sessao_do_antigravity() {
    let pasta = TempDir::new().expect("tempdir");
    let home = TempDir::new().expect("tempdir");
    escrever_antigravity(home.path(), "x", "Explica o índice");

    let lista = listar_sessoes(pasta.path(), &[home.path().to_path_buf()], 0, 10);
    assert_eq!(lista.len(), 1);
    assert_eq!(lista[0].agente, "antigravity");
    assert_eq!(lista[0].id, "x");
    assert_eq!(lista[0].titulo, "Explica o índice");
    assert!(!lista[0].oculta);
}

#[test]
fn lista_respeita_desde_e_limite() {
    let pasta = TempDir::new().expect("tempdir");
    let conteudo = linha_usuario("s", "Pedido");
    let base = SystemTime::now() - Duration::from_secs(10_000);
    for (indice, id) in ["velha", "meio", "nova"].iter().enumerate() {
        let caminho = escrever_claude(pasta.path(), "p", id, &conteudo);
        definir_mtime(&caminho, base + Duration::from_secs(1_000 * indice as u64));
    }
    let desde = base.duration_since(UNIX_EPOCH).expect("epoch").as_millis() as u64 + 500;

    let recentes = listar_sessoes(pasta.path(), &[], desde, 10);
    let ids: Vec<&str> = recentes.iter().map(|r| r.id.as_str()).collect();
    assert_eq!(ids, vec!["nova", "meio"]);

    let limitada = listar_sessoes(pasta.path(), &[], 0, 1);
    assert_eq!(limitada.len(), 1);
    assert_eq!(limitada[0].id, "nova");
}

#[test]
fn ler_sessao_devolve_eventos_em_ordem() {
    let pasta = TempDir::new().expect("tempdir");
    let conteudo = format!(
        "{}{}",
        linha_usuario("a", "Olá mundo"),
        linha_assistente("Oi")
    );
    escrever_claude(pasta.path(), "p", "a", &conteudo);

    let detalhe = ler_sessao(pasta.path(), &[], "claude", "a").expect("ler sessão");
    assert_eq!(detalhe.turnos, 1);
    assert!(!detalhe.cortada);
    assert_eq!(detalhe.resumo.titulo, "Olá mundo");
    let tipos: Vec<&str> = detalhe.eventos.iter().map(|e| e.tipo.as_str()).collect();
    assert_eq!(tipos, vec!["usuario", "assistente"]);
    assert_eq!(detalhe.eventos[0].texto, "Olá mundo");
    assert_eq!(detalhe.eventos[1].texto, "Oi");
}

#[test]
fn ler_sessao_recusa_id_invalido() {
    let pasta = TempDir::new().expect("tempdir");
    for id in ["..\\fora", "", "a/b", "a\\b", "a..b"] {
        let erro = ler_sessao(pasta.path(), &[], "claude", id).expect_err("id inválido");
        assert_eq!(erro, "Sessão inválida.", "id {id:?}");
    }
    let comprido = "a".repeat(201);
    let erro = ler_sessao(pasta.path(), &[], "claude", &comprido).expect_err("id longo");
    assert_eq!(erro, "Sessão inválida.");
}

#[test]
fn ler_sessao_inexistente_da_erro() {
    let pasta = TempDir::new().expect("tempdir");
    let erro = ler_sessao(pasta.path(), &[], "claude", "nao-existe").expect_err("inexistente");
    assert_eq!(erro, "Sessão não encontrada.");
    let erro = ler_sessao(pasta.path(), &[], "antigravity", "nao-existe").expect_err("inexistente");
    assert_eq!(erro, "Sessão não encontrada.");
    let erro = ler_sessao(pasta.path(), &[], "outro", "a").expect_err("agente");
    assert_eq!(erro, "Agente desconhecido.");
}

#[test]
fn prefixo_grande_e_cortado_na_ultima_linha() {
    let pasta = TempDir::new().expect("tempdir");
    let caminho = pasta.path().join("grande.jsonl");
    let mut conteudo = String::new();
    let mut contador = 0;
    while (conteudo.len() as u64) < LIMITE_PREFIXO * 2 {
        conteudo.push_str(&format!(
            "linha numero {contador} com algum texto de enchimento\n"
        ));
        contador += 1;
    }
    fs::write(&caminho, &conteudo).expect("escrever arquivo grande");

    let prefixo = ler_prefixo(&caminho, LIMITE_PREFIXO).expect("ler prefixo");
    assert!(prefixo.len() as u64 <= LIMITE_PREFIXO);
    assert!(prefixo.ends_with('\n'));
    assert!(conteudo.starts_with(&prefixo));
    for linha in prefixo.lines() {
        assert!(linha.starts_with("linha numero "), "linha cortada: {linha}");
        assert!(linha.ends_with("enchimento"), "linha cortada: {linha}");
    }

    // Arquivo menor que o limite volta inteiro, mesmo sem quebra de linha final.
    let pequeno = pasta.path().join("pequeno.jsonl");
    fs::write(&pequeno, "sem quebra").expect("escrever arquivo pequeno");
    assert_eq!(
        ler_prefixo(&pequeno, LIMITE_PREFIXO).expect("ler pequeno"),
        "sem quebra"
    );

    // A lista continua achando o título quando o transcript passa de 64 KB.
    let grande = format!(
        "{}{}",
        linha_usuario("g", "Primeiro pedido"),
        "x".repeat((LIMITE_PREFIXO * 2) as usize)
    );
    escrever_claude(pasta.path(), "p", "g", &grande);
    let lista = listar_sessoes(pasta.path(), &[], agora_ms().saturating_sub(60_000), 10);
    let sessao = lista.iter().find(|s| s.id == "g").expect("sessão g");
    assert_eq!(sessao.titulo, "Primeiro pedido");
}
