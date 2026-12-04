//! Testes de edição simultânea (12.2a): comprovam que `kanban_update_ticket` e `kanban_add_comment`
//! preservam edições concorrentes gravadas no cofre por outro processo antes do flush.
//!
//! Nota: `ModuloKanban` instancia `CofreNotas` internamente sem expor injeção do gancho de teste,
//! então estes testes exercitam diretamente `ferramentas::executar` sobre `ServicoKanban` equipado
//! com `CofreNotas::com_gancho_de_teste` (mesmo caminho completo de execução das tools).

use std::fs;
use std::path::Path;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::Arc;

use ai_ecosystem_kanban::cofre::CofreNotas;
use ai_ecosystem_kanban::configuracao::ConfiguracaoKanban;
use ai_ecosystem_kanban::ferramentas;
use ai_ecosystem_kanban::servico::{OpcoesNovoTicket, ServicoKanban};
use ai_ecosystem_kanban::ticket::Agora;
use serde_json::{json, Value};
use tempfile::tempdir;

const QUADRO: &str = "Projetos/Quadro.md";
const QUADRO_INICIAL: &str =
    "---\nkanban-plugin: board\nkanban-key: QDR\n---\n\n## Backlog\n\n## Em Andamento\n";

fn agora_fixa() -> Agora {
    Agora::fixa(
        "2026-11-15T12:00:00.000Z",
        1_763_208_000_000,
        "15/11/2026, 09:00:00",
    )
}

fn escrever(raiz: &Path, rel: &str, conteudo: &str) {
    let destino = raiz.join(rel.replace('/', std::path::MAIN_SEPARATOR_STR));
    if let Some(pai) = destino.parent() {
        fs::create_dir_all(pai).expect("criar pasta pai");
    }
    fs::write(destino, conteudo).expect("escrever arquivo");
}

#[tokio::test]
async fn edicao_simultanea_update_ticket_preserva_alteracao_do_usuario() {
    let dir = tempdir().expect("tempdir");
    escrever(dir.path(), QUADRO, QUADRO_INICIAL);

    let agora = agora_fixa();
    let servico_setup = ServicoKanban::novo(
        Arc::new(CofreNotas::abrir(dir.path().to_path_buf())),
        ConfiguracaoKanban::default(),
    );
    let ticket = servico_setup
        .criar_ticket(
            QUADRO,
            "Backlog",
            "Tarefa simultânea",
            OpcoesNovoTicket::default(),
            "Usuário",
            &agora,
        )
        .expect("criar ticket")
        .ticket;

    let caminho_quadro_abs = dir
        .path()
        .join(QUADRO.replace('/', std::path::MAIN_SEPARATOR_STR));
    let ja_disparou = Arc::new(AtomicBool::new(false));
    let flag_hook = Arc::clone(&ja_disparou);
    let caminho_hook = caminho_quadro_abs.clone();

    let cofre_concorrente = Arc::new(
        CofreNotas::abrir(dir.path().to_path_buf()).com_gancho_de_teste(Arc::new(move || {
            if !flag_hook.swap(true, Ordering::SeqCst) {
                let atual = fs::read_to_string(&caminho_hook).expect("ler quadro no gancho");
                let editado = atual.replace(
                    "## Backlog\n",
                    "## Backlog\n\n- [ ] Card externo do usuário\n",
                );
                fs::write(&caminho_hook, editado).expect("gravar edição concorrente no quadro");
            }
        })),
    );
    let servico_concorrente = Arc::new(ServicoKanban::novo(
        cofre_concorrente,
        ConfiguracaoKanban::default(),
    ));

    let resposta = ferramentas::executar(
        Arc::clone(&servico_concorrente),
        "kanban_update_ticket",
        json!({
            "ticket_path": ticket.file_path,
            "board_path": QUADRO,
            "status": "Em Andamento",
            "detalhe": true
        }),
        "claude-code",
        &agora,
    )
    .await
    .expect("kanban_update_ticket deve concluir após releitura");

    assert!(ja_disparou.load(Ordering::SeqCst));
    let payload: Value = serde_json::from_str(&resposta).expect("JSON válido");
    assert_eq!(payload["sucesso"], true);
    assert_eq!(payload["ticket"]["status"], "Em Andamento");

    let quadro_disco = fs::read_to_string(&caminho_quadro_abs).expect("ler quadro final");
    assert!(quadro_disco.contains("Card externo do usuário"));

    let quadro_final = servico_concorrente
        .obter_quadro_com_agora(QUADRO, &agora)
        .expect("ler quadro final");
    assert_eq!(quadro_final.columns[0].name, "Backlog");
    assert_eq!(quadro_final.columns[0].cards.len(), 1);
    assert_eq!(
        quadro_final.columns[0].cards[0].title,
        "Card externo do usuário"
    );
    assert_eq!(quadro_final.columns[1].name, "Em Andamento");
    assert_eq!(quadro_final.columns[1].cards.len(), 1);
    assert_eq!(
        quadro_final.columns[1].cards[0].key.as_deref(),
        Some("QDR-1")
    );
}

#[tokio::test]
async fn edicao_simultanea_comentario_preserva_alteracao_do_usuario() {
    let dir = tempdir().expect("tempdir");
    escrever(dir.path(), QUADRO, QUADRO_INICIAL);

    let agora = agora_fixa();
    let servico_setup = ServicoKanban::novo(
        Arc::new(CofreNotas::abrir(dir.path().to_path_buf())),
        ConfiguracaoKanban::default(),
    );
    let ticket = servico_setup
        .criar_ticket(
            QUADRO,
            "Backlog",
            "Ticket comentado",
            OpcoesNovoTicket {
                description: Some("Descrição inicial".to_string()),
                ..Default::default()
            },
            "Usuário",
            &agora,
        )
        .expect("criar ticket")
        .ticket;

    let caminho_ticket_abs = dir
        .path()
        .join(ticket.file_path.replace('/', std::path::MAIN_SEPARATOR_STR));
    let ja_disparou = Arc::new(AtomicBool::new(false));
    let flag_hook = Arc::clone(&ja_disparou);
    let caminho_hook = caminho_ticket_abs.clone();

    let cofre_concorrente = Arc::new(
        CofreNotas::abrir(dir.path().to_path_buf()).com_gancho_de_teste(Arc::new(move || {
            if !flag_hook.swap(true, Ordering::SeqCst) {
                let atual = fs::read_to_string(&caminho_hook).expect("ler ticket no gancho");
                let editado = atual.replace(
                    "Descrição inicial",
                    "Descrição inicial\nLinha externa do usuário",
                );
                fs::write(&caminho_hook, editado).expect("gravar edição concorrente no ticket");
            }
        })),
    );
    let servico_concorrente = Arc::new(ServicoKanban::novo(
        cofre_concorrente,
        ConfiguracaoKanban::default(),
    ));

    let resposta = ferramentas::executar(
        Arc::clone(&servico_concorrente),
        "kanban_add_comment",
        json!({
            "ticket_path": ticket.file_path,
            "content": "Comentário via tool",
            "detalhe": true
        }),
        "claude-code",
        &agora,
    )
    .await
    .expect("kanban_add_comment deve concluir após releitura");

    assert!(ja_disparou.load(Ordering::SeqCst));
    let payload: Value = serde_json::from_str(&resposta).expect("JSON válido");
    assert_eq!(payload["sucesso"], true);
    assert!(payload["ticket"]["description"]
        .as_str()
        .is_some_and(|s| s.contains("Linha externa do usuário")));
    assert_eq!(
        payload["ticket"]["comments"][0]["content"],
        "Comentário via tool"
    );
    assert_eq!(payload["ticket"]["comments"][0]["author"], "Claude");

    let texto_final = fs::read_to_string(&caminho_ticket_abs).expect("ler ticket final");
    assert!(texto_final.contains("Linha externa do usuário"));
    assert!(texto_final.contains("> Comentário via tool"));
}

#[tokio::test]
async fn edicao_simultanea_update_ticket_preserva_alteracao_na_nota_do_ticket() {
    let dir = tempdir().expect("tempdir");
    escrever(dir.path(), QUADRO, QUADRO_INICIAL);

    let agora = agora_fixa();
    let servico_setup = ServicoKanban::novo(
        Arc::new(CofreNotas::abrir(dir.path().to_path_buf())),
        ConfiguracaoKanban::default(),
    );
    let ticket = servico_setup
        .criar_ticket(
            QUADRO,
            "Backlog",
            "Ticket atualizado",
            OpcoesNovoTicket {
                description: Some("Descrição base".to_string()),
                ..Default::default()
            },
            "Usuário",
            &agora,
        )
        .expect("criar ticket")
        .ticket;

    let caminho_ticket_abs = dir
        .path()
        .join(ticket.file_path.replace('/', std::path::MAIN_SEPARATOR_STR));
    // Chamada 0 no cofre atualiza o quadro; chamada 1 atualiza a nota do ticket.
    let chamadas = Arc::new(AtomicUsize::new(0));
    let contador_hook = Arc::clone(&chamadas);
    let caminho_hook = caminho_ticket_abs.clone();

    let cofre_concorrente = Arc::new(
        CofreNotas::abrir(dir.path().to_path_buf()).com_gancho_de_teste(Arc::new(move || {
            let n = contador_hook.fetch_add(1, Ordering::SeqCst);
            if n == 1 {
                let atual = fs::read_to_string(&caminho_hook).expect("ler ticket no gancho");
                let editado =
                    format!("{atual}\n## Checklist\n\n- [ ] Item adicionado externamente\n");
                fs::write(&caminho_hook, editado).expect("gravar edição concorrente no ticket");
            }
        })),
    );
    let servico_concorrente = Arc::new(ServicoKanban::novo(
        cofre_concorrente,
        ConfiguracaoKanban::default(),
    ));

    let resposta = ferramentas::executar(
        Arc::clone(&servico_concorrente),
        "kanban_update_ticket",
        json!({
            "ticket_path": ticket.file_path,
            "board_path": QUADRO,
            "status": "Em Andamento",
            "labels": ["urgente"],
            "detalhe": true
        }),
        "claude-code",
        &agora,
    )
    .await
    .expect("kanban_update_ticket deve concluir preservando edição na nota do ticket");

    assert_eq!(chamadas.load(Ordering::SeqCst), 2);
    let payload: Value = serde_json::from_str(&resposta).expect("JSON válido");
    assert_eq!(payload["sucesso"], true);
    assert_eq!(payload["ticket"]["status"], "Em Andamento");
    assert_eq!(payload["ticket"]["labels"], json!(["urgente"]));
    assert_eq!(
        payload["ticket"]["checklists"][0]["text"],
        "Item adicionado externamente"
    );

    let texto_final = fs::read_to_string(&caminho_ticket_abs).expect("ler ticket final");
    assert!(texto_final.contains("Item adicionado externamente"));
    assert!(texto_final.contains("- urgente"));
    assert!(texto_final.contains("moveu de \"Backlog\" para \"Em Andamento\""));
}
