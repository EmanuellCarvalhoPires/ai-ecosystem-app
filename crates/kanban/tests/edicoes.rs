use std::collections::BTreeMap;
use std::fs;
use std::path::Path;
use std::sync::Arc;

use ai_ecosystem_kanban::cofre::CofreNotas;
use ai_ecosystem_kanban::configuracao::ConfiguracaoKanban;
use ai_ecosystem_kanban::edicoes::CamposTicket;
use ai_ecosystem_kanban::operacoes::{AcaoChecklist, AlvoChecklist};
use ai_ecosystem_kanban::servico::{OpcoesNovoTicket, ServicoKanban};
use ai_ecosystem_kanban::ticket::Agora;
use ai_ecosystem_kanban::tipos::DatasTicket;
use serde_json::{json, Value};

const CAMINHO_QUADRO: &str = "Projetos/Quadro.md";

fn agora_fixa() -> Agora {
    Agora::fixa(
        "2026-11-15T12:00:00.000Z",
        1_763_208_000_000,
        "15/11/2026, 09:00:00",
    )
}

fn escrever_arquivo(raiz: &Path, rel: &str, conteudo: &str) {
    let destino = raiz.join(rel.replace('/', std::path::MAIN_SEPARATOR_STR));
    if let Some(pai) = destino.parent() {
        fs::create_dir_all(pai).unwrap();
    }
    fs::write(destino, conteudo).unwrap();
}

fn criar_servico_com_ticket() -> (tempfile::TempDir, Arc<CofreNotas>, ServicoKanban, String) {
    let dir = tempfile::tempdir().unwrap();
    escrever_arquivo(
        dir.path(),
        CAMINHO_QUADRO,
        "---\nkanban-plugin: board\nkanban-key: QDR\n---\n\n## Backlog\n\n## Feito\n",
    );
    let cofre = Arc::new(CofreNotas::abrir(dir.path().to_path_buf()));
    let servico = ServicoKanban::novo(
        Arc::clone(&cofre),
        ConfiguracaoKanban {
            usuario_ativo: "Alice".to_string(),
            ..Default::default()
        },
    );
    let criado = servico
        .criar_ticket(
            CAMINHO_QUADRO,
            "Backlog",
            "Ticket Base",
            OpcoesNovoTicket::default(),
            "Alice",
            &agora_fixa(),
        )
        .unwrap();
    (dir, cofre, servico, criado.ticket.file_path)
}

#[test]
fn editar_comentario_troca_texto_e_registra_atividade() {
    let (_dir, _cofre, servico, ticket_path) = criar_servico_com_ticket();
    let agora = agora_fixa();

    servico
        .adicionar_comentario_ao_ticket(&ticket_path, "Alice", "Primeiro texto", &agora)
        .unwrap();
    servico
        .adicionar_comentario_ao_ticket(&ticket_path, "Bob", "Segundo texto", &agora)
        .unwrap();

    let err = servico
        .editar_comentario(&ticket_path, 0, "   ", "Alice", &agora)
        .unwrap_err();
    assert_eq!(err.to_string(), "Escreva o comentário.");

    let editado = servico
        .editar_comentario(&ticket_path, 0, "  Texto atualizado  ", "Alice", &agora)
        .unwrap();
    assert_eq!(editado.comments.len(), 2);
    assert_eq!(editado.comments[0].content, "Texto atualizado");
    assert_eq!(editado.comments[1].content, "Segundo texto");
    assert_eq!(editado.activity[0].action, "editou um comentário");
    assert_eq!(editado.activity[0].author, "Alice");

    let relido = servico
        .obter_ticket_com_agora(&ticket_path, CAMINHO_QUADRO, &agora)
        .unwrap()
        .unwrap();
    assert_eq!(relido.comments[0].content, "Texto atualizado");
}

#[test]
fn excluir_comentario_remove_por_indice_sem_atividade() {
    let (_dir, _cofre, servico, ticket_path) = criar_servico_com_ticket();
    let agora = agora_fixa();

    servico
        .adicionar_comentario_ao_ticket(&ticket_path, "Alice", "Comentário A", &agora)
        .unwrap();
    let antes = servico
        .adicionar_comentario_ao_ticket(&ticket_path, "Alice", "Comentário B", &agora)
        .unwrap();
    let qtd_atividades_antes = antes.activity.len();

    let depois = servico
        .excluir_comentario(&ticket_path, 0, "Alice", &agora)
        .unwrap();
    assert_eq!(depois.comments.len(), 1);
    assert_eq!(depois.comments[0].content, "Comentário B");
    assert_eq!(depois.activity.len(), qtd_atividades_antes);
}

#[test]
fn remover_anexo_apaga_so_dentro_da_pasta_de_anexos() {
    let (dir, cofre, servico, ticket_path) = criar_servico_com_ticket();
    let agora = agora_fixa();

    // 1. Anexo válido dentro de .ai-kanban/anexos
    let com_anexo = servico
        .anexar_bytes(
            &ticket_path,
            CAMINHO_QUADRO,
            "prova.txt",
            b"conteudo",
            "Alice",
            &agora,
        )
        .unwrap();
    let caminho_interno = com_anexo.attachments[0].path.clone();
    assert!(cofre.existe(&caminho_interno));

    // 2. Arquivo comum fora da pasta de anexos referenciado manualmente na nota
    escrever_arquivo(dir.path(), "Notas/Importante.md", "# Não apagar");
    let mut md = cofre.ler(&ticket_path).unwrap();
    md = md.replace(
        "## Histórico",
        "- [Importante.md](<Notas/Importante.md>)\n- [Traversal](<.ai-kanban/anexos/../Notas/Importante.md>)\n\n## Histórico",
    );
    // Caso não tenha seção ## Anexos ainda (já tem por causa de prova.txt), inserimos direto dentro dela
    escrever_arquivo(dir.path(), &ticket_path, &md);

    // Remover anexo interno apaga o arquivo físico
    let apos_interno = servico
        .remover_anexo(&ticket_path, &caminho_interno, "Alice", &agora)
        .unwrap();
    assert!(!cofre.existe(&caminho_interno));
    assert_eq!(apos_interno.attachments.len(), 2);
    assert_eq!(
        apos_interno.activity[0].action,
        "removeu o anexo \"prova.txt\""
    );

    // Remover referência externa ou com traversal tira só da nota, preservando o arquivo no cofre
    let apos_externo = servico
        .remover_anexo(&ticket_path, "Notas/Importante.md", "Alice", &agora)
        .unwrap();
    assert!(cofre.existe("Notas/Importante.md"));
    assert_eq!(apos_externo.attachments.len(), 1);
    assert_eq!(
        apos_externo.activity[0].action,
        "removeu o anexo \"Importante.md\""
    );

    let apos_traversal = servico
        .remover_anexo(
            &ticket_path,
            ".ai-kanban/anexos/../Notas/Importante.md",
            "Alice",
            &agora,
        )
        .unwrap();
    assert!(cofre.existe("Notas/Importante.md"));
    assert!(apos_traversal.attachments.is_empty());
}

#[test]
fn checklist_renomeia_item_e_limpa_tudo() {
    let (_dir, cofre, servico, ticket_path) = criar_servico_com_ticket();
    let agora = agora_fixa();

    servico
        .gerenciar_checklist(
            &ticket_path,
            AcaoChecklist::Add,
            AlvoChecklist::Texto("Passo 1"),
            "Alice",
            &agora,
        )
        .unwrap();
    servico
        .gerenciar_checklist(
            &ticket_path,
            AcaoChecklist::Add,
            AlvoChecklist::Texto("Passo 2"),
            "Alice",
            &agora,
        )
        .unwrap();

    // Texto vazio é recusado
    assert!(servico
        .renomear_item_do_checklist(&ticket_path, 0, "   ", "Alice", &agora)
        .is_err());

    let renomeado = servico
        .renomear_item_do_checklist(&ticket_path, 0, "  Passo 1 revisado  ", "Alice", &agora)
        .unwrap();
    assert_eq!(renomeado.checklists[0].text, "Passo 1 revisado");
    assert_eq!(renomeado.checklists[1].text, "Passo 2");
    assert_eq!(
        renomeado.activity[0].action,
        "renomeou tarefa do checklist: \"Passo 1\" para \"Passo 1 revisado\""
    );

    // Limpar todo o checklist
    let limpo = servico
        .gerenciar_checklist(
            &ticket_path,
            AcaoChecklist::Clear,
            AlvoChecklist::Texto(""),
            "Alice",
            &agora,
        )
        .unwrap();
    assert!(limpo.checklists.is_empty());
    assert_eq!(limpo.activity[0].action, "removeu o checklist");
    assert!(!cofre.ler(&ticket_path).unwrap().contains("## Checklist"));
}

#[test]
fn campos_do_ticket_substituem_so_os_informados() {
    let (_dir, _cofre, servico, ticket_path) = criar_servico_com_ticket();
    let agora = agora_fixa();

    // Preenche inicialmente todos os campos
    let mut campos_iniciais = BTreeMap::new();
    campos_iniciais.insert("priority".to_string(), json!("Alta"));
    campos_iniciais.insert("obs".to_string(), json!("Original"));

    let inicial = servico
        .atualizar_campos_do_ticket(
            &ticket_path,
            CAMINHO_QUADRO,
            CamposTicket {
                titulo: None,
                etiquetas: Some(vec!["Bug".to_string()]),
                membros: Some(vec!["Alice".to_string()]),
                datas: Some(DatasTicket {
                    start: Some("2026-11-10".to_string()),
                    due: Some("2026-11-20".to_string()),
                    completed: Some(false),
                }),
                capa: Some("#2abb7f".to_string()),
                campos_personalizados: Some(campos_iniciais),
                ..Default::default()
            },
            "Alice",
            &agora,
        )
        .unwrap();
    let atividades_iniciais = inicial.activity.len();
    assert_eq!(inicial.labels, vec!["Bug"]);
    assert_eq!(inicial.members, vec!["Alice"]);
    assert_eq!(inicial.cover_color.as_deref(), Some("#2abb7f"));
    assert_eq!(inicial.custom_fields.get("priority"), Some(&json!("Alta")));

    // Deserializa JSON parcial: apenas título e capa "" (para remover)
    let parcial: CamposTicket = serde_json::from_value(json!({
        "titulo": "Título Novo",
        "capa": ""
    }))
    .unwrap();
    let apos_parcial = servico
        .atualizar_campos_do_ticket(&ticket_path, CAMINHO_QUADRO, parcial, "Alice", &agora)
        .unwrap();
    assert_eq!(apos_parcial.title.as_deref(), Some("Título Novo"));
    assert!(apos_parcial.cover_color.is_none());
    // Campos não informados permanecem preservados
    assert_eq!(apos_parcial.labels, vec!["Bug"]);
    assert_eq!(apos_parcial.members, vec!["Alice"]);
    assert_eq!(
        apos_parcial.dates.as_ref().and_then(|d| d.due.as_deref()),
        Some("2026-11-20")
    );
    assert_eq!(
        apos_parcial.custom_fields.get("obs"),
        Some(&json!("Original"))
    );
    // Não registra atividade
    assert_eq!(apos_parcial.activity.len(), atividades_iniciais);
    // Título muda também no card do quadro
    let quadro = servico.obter_quadro(CAMINHO_QUADRO).unwrap();
    assert_eq!(quadro.columns[0].cards[0].title, "Título Novo");

    // Datas vazias removem `dates`; camposPersonalizados substitui o conjunto e omite null/false/""
    let segundo: CamposTicket = serde_json::from_value(json!({
        "datas": { "start": "", "due": "", "completed": false },
        "camposPersonalizados": {
            "priority": "Urgente",
            "vazio": "",
            "desligado": false,
            "nulo": Value::Null
        }
    }))
    .unwrap();
    let final_tk = servico
        .atualizar_campos_do_ticket(&ticket_path, CAMINHO_QUADRO, segundo, "Alice", &agora)
        .unwrap();
    assert!(final_tk.dates.is_none());
    assert_eq!(final_tk.custom_fields.len(), 1);
    assert_eq!(
        final_tk.custom_fields.get("priority"),
        Some(&json!("Urgente"))
    );
    assert!(!final_tk.custom_fields.contains_key("obs"));
    assert_eq!(final_tk.activity.len(), atividades_iniciais);
}
