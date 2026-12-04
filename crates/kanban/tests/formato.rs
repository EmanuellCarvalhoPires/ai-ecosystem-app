use ai_ecosystem_kanban::quadro::{
    adicionar_card, adicionar_coluna, alias_do_card, analisar_link_de_coluna, analisar_quadro,
    arquivar_card, definir_coluna_concluida, excluir_coluna, gerar_chave_do_quadro,
    montar_link_de_coluna, mover_card, mover_coluna, remover_card, remover_card_arquivado,
    renomear_coluna, restaurar_card_arquivado, serializar_quadro, Posicao,
};
use ai_ecosystem_kanban::ticket::{
    adicionar_comentario, analisar_skills_ticket, analisar_ticket, eh_conteudo_de_log,
    registrar_atividade, serializar_ticket, Agora, INSTRUCAO_LOGS_IA, INSTRUCAO_SKILLS_IA,
};
use ai_ecosystem_kanban::tipos::{
    tipo_vinculo_inverso, Card, HarnessSkill, LinkJira, SkillTicket, TipoVinculo, VinculoNota,
    VinculoTicket,
};
use serde_json::json;

const QUADRO_EXEMPLO: &str = "---
kanban-plugin: board
---

## Backlog

- [ ] [[DEVAT-10 Card Demonstrativo]]
- [ ] Card de texto simples legado

## Em Andamento

- [ ] [[DEVAT-11 Outro Card]]

## Concluído

%% kanban:settings
```
{\"kanban-plugin\":\"board\",\"list-collapse\":[false,false,false]}
```
%%
";

const QUADRO_COM_ARQUIVO: &str = "---
kanban-plugin: board
kanban-key: BOAR
kanban-done-columns:
  - Concluído
---

## Backlog

- [ ] [[BOAR-1 Um|Um]]

## Concluído

- [ ] [[BOAR-2 Dois|Dois]]

***

## Arquivados

- [ ] [[BOAR-7 Sete|Sete]] (coluna: Concluído)
- [ ] [[BOAR-5 Cinco|Cinco]]

%% kanban:settings
```
{\"kanban-plugin\":\"board\",\"board-key\":\"BOAR\",\"card-counter\":2}
```
%%
";

const TICKET_EXEMPLO: &str = "---
status: Backlog
labels:
  - Bug
  - Urgente
dates:
  start: 2026-11-05
  due: 2026-11-10
  completed: false
members:
  - Pessoa Exemplo
priority: Alta
---

## Descrição
Erro ao renderizar componente na tela.

## Checklist
- [x] Reproduzir bug
- [ ] Escrever teste
- [ ] Corrigir erro

## Comentários
> **Pessoa Exemplo** (05/11/2026 15:30):
> Prioridade alta para a sprint.

## Histórico
- 05/11/2026 15:00 - Pessoa Exemplo: criou o ticket no Backlog
";

fn agora_fixa() -> Agora {
    Agora::fixa(
        "2026-11-15T12:00:00.000Z",
        1_763_208_000_000,
        "15/11/2026, 09:00:00",
    )
}

// ---------------------------------------------------------------------------
// Testes BDD de Quadro e Link de Coluna (Etapa 3.2)
// ---------------------------------------------------------------------------

#[test]
fn quadro_analisa_colunas_e_cards() {
    let quadro = analisar_quadro(QUADRO_COM_ARQUIVO, "Projetos/Board1.md");
    assert_eq!(quadro.title, "Board1");
    assert_eq!(quadro.key.as_deref(), Some("BOAR"));
    assert_eq!(
        quadro
            .columns
            .iter()
            .map(|c| c.name.as_str())
            .collect::<Vec<_>>(),
        vec!["Backlog", "Concluído"]
    );
    assert_eq!(quadro.columns[0].cards.len(), 1);
    assert_eq!(
        quadro.columns[0].cards[0].note_path.as_deref(),
        Some("BOAR-1 Um")
    );
    assert_eq!(quadro.columns[1].done, Some(true));
    assert_eq!(quadro.archived.len(), 2);
    assert_eq!(
        quadro.archived[0].archived_from.as_deref(),
        Some("Concluído")
    );
    assert_eq!(quadro.archived[1].archived_from, None);
    assert_eq!(quadro.card_counter, Some(7));
}

#[test]
fn quadro_ida_e_volta_preserva_arquivados() {
    let original = analisar_quadro(QUADRO_COM_ARQUIVO, "Projetos/Board1.md");
    let texto = serializar_quadro(&original);
    let relido = analisar_quadro(&texto, "Projetos/Board1.md");

    assert_eq!(relido.columns.len(), original.columns.len());
    assert_eq!(relido.archived.len(), original.archived.len());
    assert_eq!(
        relido.archived[0].archived_from,
        original.archived[0].archived_from
    );
    assert_eq!(relido.archived[0].note_path, original.archived[0].note_path);
    assert_eq!(relido.key, original.key);
    assert_eq!(relido.card_counter, original.card_counter);

    let sb = relido.settings_block.as_ref().expect("settingsBlock");
    assert_eq!(sb.get("kanban-plugin"), Some(&json!("board")));
    assert_eq!(sb.get("board-key"), Some(&json!("BOAR")));
    assert_eq!(sb.get("card-counter"), Some(&json!(7)));
}

#[test]
fn quadro_gera_chave_do_titulo() {
    assert_eq!(gerar_chave_do_quadro("Meus Cards"), "MEU");
    assert_eq!(gerar_chave_do_quadro("Ação & Cia"), "ACA");
    assert_eq!(gerar_chave_do_quadro("AI Ecosystem"), "AE");
    assert_eq!(gerar_chave_do_quadro("Kanban"), "KANB");
    assert_eq!(gerar_chave_do_quadro("   "), "KB");
    assert_eq!(gerar_chave_do_quadro("ab-cd-ef"), "ACE");
}

#[test]
fn link_de_coluna_analisa_uri_do_obsidian() {
    let link = analisar_link_de_coluna(
        "obsidian://open?vault=Cofre&file=Projetos%2FKanban%23Em%20Andamento",
    )
    .expect("link válido");
    assert_eq!(link.vault, "Cofre");
    assert_eq!(link.board_path, "Projetos/Kanban.md");
    assert_eq!(link.column, "Em Andamento");
}

// ---------------------------------------------------------------------------
// Espelhos de tests/board.test.ts
// ---------------------------------------------------------------------------

#[test]
fn espelho_board_parses_columns_tickets_and_legacy_cards() {
    let board = analisar_quadro(QUADRO_EXEMPLO, "Projetos/Kanban.md");

    assert_eq!(board.title, "Kanban");
    assert_eq!(board.columns.len(), 3);
    assert_eq!(board.columns[0].name, "Backlog");
    assert_eq!(board.columns[0].cards.len(), 2);

    let card1 = &board.columns[0].cards[0];
    assert!(card1.is_ticket);
    assert_eq!(
        card1.note_path.as_deref(),
        Some("DEVAT-10 Card Demonstrativo")
    );
    assert_eq!(card1.title, "DEVAT-10 Card Demonstrativo");

    let card2 = &board.columns[0].cards[1];
    assert!(!card2.is_ticket);
    assert_eq!(card2.title, "Card de texto simples legado");

    assert_eq!(board.columns[1].name, "Em Andamento");
    assert_eq!(board.columns[1].cards.len(), 1);

    assert_eq!(board.columns[2].name, "Concluído");
    assert_eq!(board.columns[2].cards.len(), 0);
}

#[test]
fn espelho_board_adds_a_ticket_to_a_column_and_serializes_correctly() {
    let mut board = analisar_quadro(QUADRO_EXEMPLO, "Projetos/Kanban.md");
    adicionar_card(
        &mut board,
        "Backlog",
        Card {
            id: "ticket_Novo".to_string(),
            raw_text: "- [ ] [[Novo Ticket]]".to_string(),
            title: "Novo Ticket".to_string(),
            key: None,
            description_lines: None,
            is_ticket: true,
            note_path: Some("Novo Ticket".to_string()),
            ticket_data: None,
            archived_from: None,
        },
        Posicao::Fim,
    );

    assert_eq!(board.columns[0].cards.len(), 3);
    let serialized = serializar_quadro(&board);
    assert!(serialized.contains("- [ ] [[Novo Ticket]]"));
    assert!(serialized.contains("%% kanban:settings"));
}

#[test]
fn espelho_board_moves_a_card_from_one_column_to_another() {
    let mut board = analisar_quadro(QUADRO_EXEMPLO, "Projetos/Kanban.md");
    let moved_card = mover_card(&mut board, "Backlog", 0, "Em Andamento", 1);

    assert!(moved_card.is_some());
    assert_eq!(board.columns[0].cards.len(), 1);
    assert_eq!(board.columns[1].cards.len(), 2);
    assert_eq!(
        board.columns[1].cards[1].title,
        "DEVAT-10 Card Demonstrativo"
    );
}

#[test]
fn espelho_board_removes_a_card_from_a_column() {
    let mut board = analisar_quadro(QUADRO_EXEMPLO, "Projetos/Kanban.md");
    let removed = remover_card(&mut board, "Backlog", "DEVAT-10 Card Demonstrativo");

    assert!(removed);
    assert_eq!(board.columns[0].cards.len(), 1);
}

#[test]
fn espelho_board_parses_multiline_cards_with_notes_descriptions() {
    let raw = "---\nkanban-plugin: board\n---\n\n## Backlog\n\n- [ ] Card com notas\n\tPrimeira linha de nota\n\tSegunda linha de nota\n\n***\n\n## Arquivado\n\n- [ ] Arquivado 1\n";
    let board = analisar_quadro(raw, "Test.md");
    assert_eq!(board.columns.len(), 2);
    assert_eq!(board.columns[0].cards.len(), 1);
    assert_eq!(board.columns[0].cards[0].title, "Card com notas");
    assert_eq!(
        board.columns[0].cards[0].description_lines,
        Some(vec![
            "\tPrimeira linha de nota".to_string(),
            "\tSegunda linha de nota".to_string()
        ])
    );
    assert_eq!(board.columns[1].name, "Arquivado");
}

#[test]
fn espelho_board_card_counter_ignores_keys_of_other_projects() {
    let md = "---\nkanban-plugin: board\nkanban-key: QD\n---\n\n## Backlog\n\n- [[QD-3 Local]]\n- [[ATL-437 Do Jira]]\n";
    let board = analisar_quadro(md, "Quadro.md");
    assert_eq!(board.card_counter, Some(3));
}

// ---------------------------------------------------------------------------
// Espelhos de tests/kanban-archive.test.ts (seção Arquivados)
// ---------------------------------------------------------------------------

#[test]
fn espelho_archive_is_never_a_column_and_keeps_origin_column() {
    let board = analisar_quadro(QUADRO_COM_ARQUIVO, "Projetos/Board1.md");
    assert_eq!(
        board
            .columns
            .iter()
            .map(|c| c.name.as_str())
            .collect::<Vec<_>>(),
        vec!["Backlog", "Concluído"]
    );
    assert_eq!(board.columns[1].cards.len(), 1);
    assert_eq!(
        board
            .archived
            .iter()
            .map(|c| c.note_path.as_deref().unwrap())
            .collect::<Vec<_>>(),
        vec!["BOAR-7 Sete", "BOAR-5 Cinco"]
    );
    assert_eq!(
        board.archived[0].archived_from.as_deref(),
        Some("Concluído")
    );
    assert_eq!(board.archived[0].title, "Sete");
    assert_eq!(board.archived[1].archived_from, None);
}

#[test]
fn espelho_archive_archived_keys_count_for_card_counter() {
    assert_eq!(
        analisar_quadro(QUADRO_COM_ARQUIVO, "Projetos/Board1.md").card_counter,
        Some(7)
    );
}

#[test]
fn espelho_archive_round_trips_same_board_and_text() {
    let first = serializar_quadro(&analisar_quadro(QUADRO_COM_ARQUIVO, "Projetos/Board1.md"));
    let second = serializar_quadro(&analisar_quadro(&first, "Projetos/Board1.md"));
    assert_eq!(second, first);

    let again = analisar_quadro(&first, "Projetos/Board1.md");
    assert_eq!(
        again
            .columns
            .iter()
            .map(|c| c.name.as_str())
            .collect::<Vec<_>>(),
        vec!["Backlog", "Concluído"]
    );
    assert_eq!(
        again
            .archived
            .iter()
            .map(|c| (c.note_path.as_deref(), c.archived_from.as_deref()))
            .collect::<Vec<_>>(),
        vec![
            (Some("BOAR-7 Sete"), Some("Concluído")),
            (Some("BOAR-5 Cinco"), None),
        ]
    );
    assert_eq!(again.columns[1].done, Some(true));
    assert!(first.contains(
        "***\n\n## Arquivados\n\n- [ ] [[BOAR-7 Sete|Sete]] (coluna: Concluído)\n- [ ] [[BOAR-5 Cinco|Cinco]]\n"
    ));
    assert!(first.find("## Arquivados").unwrap() < first.find("%% kanban:settings").unwrap());
}

#[test]
fn espelho_archive_column_name_with_parentheses_survives() {
    let md = "---\nkanban-plugin: board\n---\n\n## Pronto (QA)\n\n***\n\n## Arquivados\n\n- [ ] [[X-1 a|a]] (coluna: Pronto (QA))\n";
    let board = analisar_quadro(md, "Projetos/Board1.md");
    assert_eq!(
        board.archived[0].archived_from.as_deref(),
        Some("Pronto (QA)")
    );
    assert!(serializar_quadro(&board).contains("[[X-1 a|a]] (coluna: Pronto (QA))"));
}

#[test]
fn espelho_archive_board_without_section_has_empty_archive() {
    let initial =
        "---\nkanban-plugin: board\n---\n\n## Backlog\n\n## Em Andamento\n\n## Concluído\n";
    let board = analisar_quadro(initial, "Projetos/Board1.md");
    assert!(board.archived.is_empty());
    assert!(!serializar_quadro(&board).contains("Arquivados"));
}

#[test]
fn espelho_archive_singular_arquivado_is_ordinary_column() {
    let board = analisar_quadro(
        "---\nkanban-plugin: board\n---\n\n## Arquivado\n\n- [ ] [[A-1 x]]\n",
        "Projetos/Board1.md",
    );
    assert_eq!(
        board
            .columns
            .iter()
            .map(|c| c.name.as_str())
            .collect::<Vec<_>>(),
        vec!["Arquivado"]
    );
    assert!(board.archived.is_empty());
}

// ---------------------------------------------------------------------------
// Espelhos de tests/column-link.test.ts
// ---------------------------------------------------------------------------

#[test]
fn espelho_column_link_builds_standard_obsidian_uri() {
    assert_eq!(
        montar_link_de_coluna("Meu Cofre", "Projetos/Kanban.md", "p/ Des."),
        "obsidian://open?vault=Meu%20Cofre&file=Projetos%2FKanban%23p%2F%20Des."
    );
}

#[test]
fn espelho_column_link_round_trips_special_chars() {
    let board = "Projetos/Ação & Cia/Quadro Principal.md";
    for column in [
        "Em Andamento",
        "Concluído ✓",
        "p/ Des.",
        "A #1 & B",
        "100% pronto?",
        "a=b+c",
    ] {
        let link = montar_link_de_coluna("Cofre Pessoal", board, column);
        let parsed = analisar_link_de_coluna(&link).expect("roundtrip");
        assert_eq!(parsed.vault, "Cofre Pessoal");
        assert_eq!(parsed.board_path, board);
        assert_eq!(parsed.column, column);
    }
}

#[test]
fn espelho_column_link_accepts_md_and_hash_or_percent23() {
    let p1 = analisar_link_de_coluna("obsidian://open?vault=V&file=Kanban%23Todo").unwrap();
    assert_eq!(p1.vault, "V");
    assert_eq!(p1.board_path, "Kanban.md");
    assert_eq!(p1.column, "Todo");

    let p2 =
        analisar_link_de_coluna("obsidian://open?vault=V&file=Pasta%2FKanban.md#Em%20Andamento")
            .unwrap();
    assert_eq!(p2.vault, "V");
    assert_eq!(p2.board_path, "Pasta/Kanban.md");
    assert_eq!(p2.column, "Em Andamento");
}

#[test]
fn espelho_column_link_rejects_invalid_links() {
    assert!(analisar_link_de_coluna("")
        .unwrap_err()
        .to_string()
        .contains("vazio"));
    assert!(analisar_link_de_coluna("https://example.com/x")
        .unwrap_err()
        .to_string()
        .contains("Link inválido"));
    assert!(analisar_link_de_coluna("obsidian://open?vault=V")
        .unwrap_err()
        .to_string()
        .contains("file"));
    assert!(
        analisar_link_de_coluna("obsidian://open?vault=V&file=%E0%A4%A")
            .unwrap_err()
            .to_string()
            .contains("codificação")
    );
    assert!(
        analisar_link_de_coluna("obsidian://open?vault=V&file=%23Coluna")
            .unwrap_err()
            .to_string()
            .contains("caminho do quadro")
    );
}

// ---------------------------------------------------------------------------
// Testes adicionais de operações do quadro (board-writer.ts)
// ---------------------------------------------------------------------------

#[test]
fn quadro_operacoes_colunas_e_arquivamento() {
    let mut quadro = analisar_quadro(QUADRO_EXEMPLO, "Projetos/Kanban.md");
    assert_eq!(alias_do_card("  [Urgente]  A | B\n"), "(Urgente) A / B");

    adicionar_coluna(&mut quadro, "QA");
    assert_eq!(quadro.columns.len(), 4);
    adicionar_coluna(&mut quadro, "qa");
    assert_eq!(quadro.columns.len(), 4);

    assert!(definir_coluna_concluida(&mut quadro, "Concluído", true));
    assert!(!definir_coluna_concluida(&mut quadro, "Inexistente", true));

    let arquivado = arquivar_card(&mut quadro, "Backlog", 0).expect("arquivado");
    assert_eq!(arquivado.archived_from.as_deref(), Some("Backlog"));
    assert_eq!(quadro.archived.len(), 1);

    renomear_coluna(&mut quadro, "Backlog", "Triagem");
    assert_eq!(quadro.columns[0].name, "Triagem");
    assert_eq!(quadro.archived[0].archived_from.as_deref(), Some("Triagem"));

    let (restaurado, col_dest, fallback) =
        restaurar_card_arquivado(&mut quadro, 0, "Backlog").expect("restaurado");
    assert_eq!(col_dest, "Triagem");
    assert!(!fallback);
    assert_eq!(restaurado.archived_from, None);
    assert!(quadro.archived.is_empty());

    // Arquivar novamente, excluir a coluna de origem e testar fallback para a primeira coluna.
    arquivar_card(&mut quadro, "Triagem", 1);
    excluir_coluna(&mut quadro, "Triagem");
    let (_, col_fallback, eh_fallback) =
        restaurar_card_arquivado(&mut quadro, 0, "Backlog").expect("restaurado fallback");
    assert_eq!(col_fallback, "Em Andamento");
    assert!(eh_fallback);

    mover_coluna(&mut quadro, 0, 2);
    assert_eq!(quadro.columns[2].name, "Em Andamento");

    arquivar_card(&mut quadro, "Em Andamento", 0);
    assert!(remover_card_arquivado(&mut quadro, 0).is_some());
    assert!(quadro.archived.is_empty());
}

// ---------------------------------------------------------------------------
// Testes BDD de Ticket (Etapa 3.3)
// ---------------------------------------------------------------------------

#[test]
fn ticket_analisa_secoes() {
    let agora = agora_fixa();
    let ticket = analisar_ticket(TICKET_EXEMPLO, "Projetos/Cards/DEVAT-10.md", &agora);

    assert_eq!(ticket.file_title, "DEVAT-10");
    assert_eq!(ticket.key.as_deref(), Some("DEVAT-10"));
    assert_eq!(ticket.status, "Backlog");
    assert_eq!(ticket.description, "Erro ao renderizar componente na tela.");
    assert_eq!(ticket.checklists.len(), 3);
    assert_eq!(ticket.checklists[0].id, format!("chk_0_{}", agora.ms));
    assert_eq!(ticket.comments.len(), 1);
    assert_eq!(ticket.comments[0].id, format!("cmt_0_{}", agora.ms));
    assert_eq!(ticket.activity.len(), 1);
    assert_eq!(ticket.activity[0].id, "act_0");
}

#[test]
fn ticket_serializa_ordem_das_secoes() {
    let agora = agora_fixa();
    let mut ticket = analisar_ticket(
        "---\nstatus: Em Andamento\n---\n\n## Descrição\nCorpo\n",
        "Cards/KB-1 Teste.md",
        &agora,
    );
    ticket
        .checklists
        .push(ai_ecosystem_kanban::tipos::ItemChecklist {
            id: "1".into(),
            text: "Item".into(),
            completed: false,
        });
    ticket.attachments.push(ai_ecosystem_kanban::tipos::Anexo {
        name: "a.pdf".into(),
        path: ".ai-kanban/anexos/Q/KB-1/a.pdf".into(),
    });
    ticket.links.push(VinculoTicket {
        tipo: TipoVinculo::Blocks,
        target: "KB-2".into(),
        target_path: None,
        target_key: None,
        target_title: None,
        target_status: None,
        target_completed: None,
    });
    ticket.notes.push(VinculoNota {
        link: "Nota".into(),
        path: None,
    });
    ticket.kanbans.push(VinculoNota {
        link: "Quadro".into(),
        path: None,
    });
    ticket.logs.push(VinculoNota {
        link: "Sessao".into(),
        path: None,
    });
    ticket.skills.push(SkillTicket {
        harness: HarnessSkill::Claude,
        name: "grill-me".into(),
    });
    adicionar_comentario(&mut ticket, "Mel", "Comentário", &agora);

    let out = serializar_ticket(&ticket, &agora);
    let titulos = [
        "## Descrição",
        "## Checklist",
        "## Anexos",
        "## Tickets relacionados",
        "## Notas vinculadas",
        "## Kanbans vinculados",
        "## Logs vinculados",
        "## Skills ativadas",
        "## Comentários",
        "## Histórico",
    ];
    let posicoes: Vec<usize> = titulos
        .iter()
        .map(|h| out.find(h).unwrap_or_else(|| panic!("faltando seção {h}")))
        .collect();
    let mut ordenadas = posicoes.clone();
    ordenadas.sort_unstable();
    assert_eq!(posicoes, ordenadas);
    assert!(out.contains(&format!("created_at: {}", agora.iso)));
    assert!(out.contains(&format!("updated_at: {}", agora.iso)));
    assert!(out.contains(INSTRUCAO_LOGS_IA));
    assert!(out.contains(INSTRUCAO_SKILLS_IA));
}

#[test]
fn ticket_comentario_sem_data_usa_agora() {
    let agora = Agora::fixa(
        "2026-11-15T12:00:00.000Z",
        1_763_208_000_000,
        "15/11/2026, 09:00:00",
    );
    let md =
        "---\nstatus: Backlog\n---\n\n## Comentários\n\n> **Mel**:\n> Sem carimbo explícito.\n";
    let ticket = analisar_ticket(md, "Cards/KB-1.md", &agora);
    assert_eq!(ticket.comments.len(), 1);
    assert_eq!(ticket.comments[0].author, "Mel");
    assert_eq!(ticket.comments[0].timestamp, "15/11/2026, 09:00:00");
    assert_eq!(ticket.comments[0].content, "Sem carimbo explícito.");
}

#[test]
fn ticket_chaves_desconhecidas_viram_campos_personalizados() {
    let md = "---\nstatus: Backlog\nzebra: último\npriority: Alta\nalpha: 42\ncreated_at: 2026-11-01T00:00:00.000Z\n---\n\n## Descrição\nTexto\n";
    let ticket = analisar_ticket(md, "Cards/KB-1.md", &agora_fixa());
    let chaves: Vec<&String> = ticket.custom_fields.keys().collect();
    assert_eq!(chaves, vec!["zebra", "priority", "alpha"]);
    assert_eq!(ticket.custom_fields.get("zebra"), Some(&json!("último")));
    assert_eq!(ticket.custom_fields.get("priority"), Some(&json!("Alta")));
    assert_eq!(ticket.custom_fields.get("alpha"), Some(&json!(42)));
}

// ---------------------------------------------------------------------------
// Espelhos de tests/ticket.test.ts
// ---------------------------------------------------------------------------

#[test]
fn espelho_ticket_parses_frontmatter_sections_checklists_comments_activities() {
    let agora = agora_fixa();
    let ticket = analisar_ticket(TICKET_EXEMPLO, "Projetos/Cards/DEVAT-10.md", &agora);

    assert_eq!(ticket.file_title, "DEVAT-10");
    assert_eq!(ticket.status, "Backlog");
    assert_eq!(ticket.labels, vec!["Bug", "Urgente"]);
    assert_eq!(
        ticket.dates.as_ref().and_then(|d| d.due.as_deref()),
        Some("2026-11-10")
    );
    assert_eq!(ticket.members, vec!["Pessoa Exemplo"]);
    assert_eq!(ticket.custom_fields.get("priority"), Some(&json!("Alta")));
    assert_eq!(ticket.description, "Erro ao renderizar componente na tela.");

    assert_eq!(ticket.checklists.len(), 3);
    assert!(ticket.checklists[0].completed);
    assert_eq!(ticket.checklists[0].text, "Reproduzir bug");
    assert!(!ticket.checklists[1].completed);

    assert_eq!(ticket.comments.len(), 1);
    assert_eq!(ticket.comments[0].author, "Pessoa Exemplo");
    assert_eq!(ticket.comments[0].content, "Prioridade alta para a sprint.");

    assert_eq!(ticket.activity.len(), 1);
    assert_eq!(ticket.activity[0].action, "criou o ticket no Backlog");
}

#[test]
fn espelho_ticket_serializes_and_roundtrips_ticket_data() {
    let agora = agora_fixa();
    let mut ticket = analisar_ticket(TICKET_EXEMPLO, "Projetos/Cards/DEVAT-10.md", &agora);
    adicionar_comentario(&mut ticket, "Mel", "Já verifiquei e reproduzi.", &agora);
    registrar_atividade(&mut ticket, "Mel", "moveu para Em Andamento", &agora);

    let markdown = serializar_ticket(&ticket, &agora);
    let roundtrip = analisar_ticket(&markdown, "Projetos/Cards/DEVAT-10.md", &agora);

    assert_eq!(roundtrip.status, "Backlog");
    assert_eq!(roundtrip.comments.len(), 2);
    assert_eq!(roundtrip.comments[1].author, "Mel");
    assert_eq!(roundtrip.comments[1].content, "Já verifiquei e reproduzi.");
    assert!(roundtrip.activity.len() >= 2);
}

// ---------------------------------------------------------------------------
// Espelhos de tests/ticket-sections.test.ts
// ---------------------------------------------------------------------------

fn com_historico(linhas: &[&str]) -> String {
    format!(
        "---\nstatus: Backlog\n---\n\n## Descrição\nTexto\n\n## Histórico\n{}\n",
        linhas.join("\n")
    )
}

#[test]
fn espelho_activity_parses_pt_br_timestamps_with_comma_and_seconds() {
    let t = analisar_ticket(
        &com_historico(&["- 05/11/2026, 17:41:31 - Usuário: moveu de \"A\" para \"B\""]),
        "Cards/KB-1.md",
        &agora_fixa(),
    );
    assert_eq!(t.activity.len(), 1);
    assert_eq!(t.activity[0].timestamp, "05/11/2026, 17:41:31");
    assert_eq!(t.activity[0].author, "Usuário");
    assert_eq!(t.activity[0].action, "moveu de \"A\" para \"B\"");
}

#[test]
fn espelho_activity_parses_timestamps_without_comma_and_without_seconds() {
    let t = analisar_ticket(
        &com_historico(&["- 05/11/2026 15:00 - Pessoa Exemplo: criou o ticket no Backlog"]),
        "",
        &agora_fixa(),
    );
    assert_eq!(t.activity[0].timestamp, "05/11/2026 15:00");
    assert_eq!(t.activity[0].author, "Pessoa Exemplo");
    assert_eq!(t.activity[0].action, "criou o ticket no Backlog");
}

#[test]
fn espelho_activity_parses_iso_timestamps() {
    let t = analisar_ticket(
        &com_historico(&[
            "- 2026-11-05T17:41:31.000Z - Mel: concluiu",
            "- 2026-11-05 17:41 - Mel: reabriu",
            "- 2026-11-05 - Mel: criou",
        ]),
        "",
        &agora_fixa(),
    );
    let triplas: Vec<(&str, &str, &str)> = t
        .activity
        .iter()
        .map(|a| (a.timestamp.as_str(), a.author.as_str(), a.action.as_str()))
        .collect();
    assert_eq!(
        triplas,
        vec![
            ("2026-11-05T17:41:31.000Z", "Mel", "concluiu"),
            ("2026-11-05 17:41", "Mel", "reabriu"),
            ("2026-11-05", "Mel", "criou"),
        ]
    );
}

#[test]
fn espelho_activity_keeps_colons_inside_action() {
    let t = analisar_ticket(
        &com_historico(&["- 05/11/2026, 17:41:31 - Ana: comentou: \"Veja isso: urgente\""]),
        "",
        &agora_fixa(),
    );
    assert_eq!(t.activity[0].author, "Ana");
    assert_eq!(t.activity[0].action, "comentou: \"Veja isso: urgente\"");
}

#[test]
fn espelho_activity_parses_lines_without_author() {
    let t = analisar_ticket(
        &com_historico(&[
            "- 05/11/2026, 17:41:31 - moveu de \"A\" para \"B\"",
            "- 05/11/2026 17:41: criou o ticket",
            "- criou o ticket",
        ]),
        "",
        &agora_fixa(),
    );
    assert_eq!(t.activity[0].timestamp, "05/11/2026, 17:41:31");
    assert_eq!(t.activity[0].author, "");
    assert_eq!(t.activity[0].action, "moveu de \"A\" para \"B\"");

    assert_eq!(t.activity[1].timestamp, "05/11/2026 17:41");
    assert_eq!(t.activity[1].author, "");
    assert_eq!(t.activity[1].action, "criou o ticket");

    assert_eq!(t.activity[2].timestamp, "");
    assert_eq!(t.activity[2].author, "");
    assert_eq!(t.activity[2].action, "criou o ticket");
}

#[test]
fn espelho_activity_round_trips_lines() {
    let agora = agora_fixa();
    let t = analisar_ticket(
        &com_historico(&["- 05/11/2026, 17:41:31 - Usuário: moveu de \"A\" para \"B\""]),
        "",
        &agora,
    );
    let again = analisar_ticket(&serializar_ticket(&t, &agora), "", &agora);
    assert_eq!(again.activity[0].timestamp, "05/11/2026, 17:41:31");
    assert_eq!(again.activity[0].author, "Usuário");
    assert_eq!(again.activity[0].action, "moveu de \"A\" para \"B\"");
}

#[test]
fn espelho_comment_parses_serializes_and_parses_again() {
    let agora = agora_fixa();
    let md = "---\nstatus: Backlog\n---\n\n## Descrição\nTexto\n\n## Comentários\n\n> **Mel** (05/11/2026, 17:12:31):\n> Primeira linha\n> \n> Segunda linha **negrito**\n\n> **Ana** (05/11/2026, 18:00:00):\n> Outro comentário\n";
    let first = analisar_ticket(md, "Cards/KB-1.md", &agora);
    assert_eq!(first.comments.len(), 2);
    assert_eq!(first.comments[0].author, "Mel");
    assert_eq!(first.comments[0].timestamp, "05/11/2026, 17:12:31");
    assert_eq!(
        first.comments[0].content,
        "Primeira linha\n\nSegunda linha **negrito**"
    );

    let second = analisar_ticket(&serializar_ticket(&first, &agora), "Cards/KB-1.md", &agora);
    let c1: Vec<(&str, &str, &str)> = first
        .comments
        .iter()
        .map(|c| (c.author.as_str(), c.timestamp.as_str(), c.content.as_str()))
        .collect();
    let c2: Vec<(&str, &str, &str)> = second
        .comments
        .iter()
        .map(|c| (c.author.as_str(), c.timestamp.as_str(), c.content.as_str()))
        .collect();
    assert_eq!(c2, c1);
}

#[test]
fn espelho_comment_does_not_treat_bold_line_as_new_comment() {
    let md = "---\nstatus: Backlog\n---\n\n## Comentários\n\n> **Mel** (05/11/2026, 17:12:31):\n> **Importante** revisar isso\n";
    let t = analisar_ticket(md, "", &agora_fixa());
    assert_eq!(t.comments.len(), 1);
    assert_eq!(t.comments[0].content, "**Importante** revisar isso");
}

const MD_SECOES_NOVAS: &str = "---
status: Backlog
---

## Descrição
Texto

## Checklist
- [ ] Item

## Anexos

- [file name.pdf](<.ai-kanban/anexos/Board/KEY-1/file name.pdf>)
- [img.png](<.ai-kanban/anexos/Board/KEY-1/img.png>)

## Tickets relacionados

- bloqueia [[KEY-2 Outro ticket]]
- é bloqueado por [[KEY-3 Terceiro]]
- relacionado a [[KEY-4 Quarto]]
- duplica [[KEY-5 Quinto]]
- é duplicado por [[KEY-6 Sexto]]

## Notas vinculadas

- [[Projetos/Notas/Especificação]]
- [[Reunião]]

## Comentários

> **Mel** (05/11/2026, 17:12:31):
> Oi

## Histórico

- 05/11/2026, 17:41:31 - Mel: anexou \"file name.pdf\"
";

#[test]
fn espelho_sections_parses_all_three_sections() {
    let t = analisar_ticket(MD_SECOES_NOVAS, "Cards/KEY-1 Teste.md", &agora_fixa());
    assert_eq!(t.attachments.len(), 2);
    assert_eq!(t.attachments[0].name, "file name.pdf");
    assert_eq!(
        t.attachments[0].path,
        ".ai-kanban/anexos/Board/KEY-1/file name.pdf"
    );
    assert_eq!(t.attachments[1].name, "img.png");

    let links: Vec<(TipoVinculo, &str)> = t
        .links
        .iter()
        .map(|l| (l.tipo, l.target.as_str()))
        .collect();
    assert_eq!(
        links,
        vec![
            (TipoVinculo::Blocks, "KEY-2 Outro ticket"),
            (TipoVinculo::BlockedBy, "KEY-3 Terceiro"),
            (TipoVinculo::Relates, "KEY-4 Quarto"),
            (TipoVinculo::Duplicates, "KEY-5 Quinto"),
            (TipoVinculo::DuplicatedBy, "KEY-6 Sexto"),
        ]
    );
    assert_eq!(
        t.notes.iter().map(|n| n.link.as_str()).collect::<Vec<_>>(),
        vec!["Projetos/Notas/Especificação", "Reunião"]
    );
    assert_eq!(t.comments.len(), 1);
    assert_eq!(t.activity.len(), 1);
}

#[test]
fn espelho_sections_accepts_english_names_and_link_words() {
    let md = "---\nstatus: Backlog\n---\n\n## Attachments\n- [a.txt](.ai-kanban/anexos/B/K-1/a.txt)\n\n## Linked tickets\n- relates to [[K-2]]\n- blocks [[K-3]]\n- is blocked by [[K-4]]\n- duplicates [[K-5]]\n- is duplicated by [[K-6]]\n\n## Linked notes\n- [[Nota]]\n";
    let t = analisar_ticket(md, "", &agora_fixa());
    assert_eq!(t.attachments.len(), 1);
    assert_eq!(t.attachments[0].name, "a.txt");
    assert_eq!(t.attachments[0].path, ".ai-kanban/anexos/B/K-1/a.txt");
    assert_eq!(
        t.links.iter().map(|l| l.tipo).collect::<Vec<_>>(),
        vec![
            TipoVinculo::Relates,
            TipoVinculo::Blocks,
            TipoVinculo::BlockedBy,
            TipoVinculo::Duplicates,
            TipoVinculo::DuplicatedBy,
        ]
    );
    assert_eq!(t.notes.len(), 1);
    assert_eq!(t.notes[0].link, "Nota");
}

#[test]
fn espelho_sections_defaults_arrays_to_empty() {
    let t = analisar_ticket(
        "---\nstatus: Backlog\n---\n\n## Descrição\nSó isso\n",
        "",
        &agora_fixa(),
    );
    assert!(t.attachments.is_empty());
    assert!(t.links.is_empty());
    assert!(t.notes.is_empty());
}

#[test]
fn espelho_sections_round_trips_order_between_checklist_and_comentarios() {
    let agora = agora_fixa();
    let first = analisar_ticket(MD_SECOES_NOVAS, "Cards/KEY-1 Teste.md", &agora);
    let out = serializar_ticket(&first, &agora);
    let second = analisar_ticket(&out, "Cards/KEY-1 Teste.md", &agora);

    assert_eq!(second.attachments, first.attachments);
    assert_eq!(second.links, first.links);
    assert_eq!(second.notes, first.notes);

    let headings = [
        "## Checklist",
        "## Anexos",
        "## Tickets relacionados",
        "## Notas vinculadas",
        "## Comentários",
        "## Histórico",
    ];
    let pos: Vec<usize> = headings.iter().map(|h| out.find(h).unwrap()).collect();
    let mut ord = pos.clone();
    ord.sort_unstable();
    assert_eq!(pos, ord);
    assert!(out.contains("- [file name.pdf](<.ai-kanban/anexos/Board/KEY-1/file name.pdf>)"));
    assert!(out.contains("- bloqueia [[KEY-2 Outro ticket]]"));
    assert!(out.contains("- é bloqueado por [[KEY-3 Terceiro]]"));
    assert!(out.contains("- [[Projetos/Notas/Especificação]]"));
}

#[test]
fn espelho_sections_omits_empty_sections() {
    let agora = agora_fixa();
    let t = analisar_ticket(
        "---\nstatus: Backlog\n---\n\n## Descrição\nTexto\n",
        "",
        &agora,
    );
    let out = serializar_ticket(&t, &agora);
    assert!(!out.contains("## Anexos"));
    assert!(!out.contains("## Tickets relacionados"));
    assert!(!out.contains("## Notas vinculadas"));
}

// ---------------------------------------------------------------------------
// Espelhos de tests/log-links.test.ts
// ---------------------------------------------------------------------------

#[test]
fn espelho_is_log_content_accepts_and_rejects() {
    assert!(eh_conteudo_de_log(
        "---\ntags: [log, claude, sessao/ativo]\n---\n\n# Sessão\n"
    ));
    assert!(eh_conteudo_de_log("---\ntags:\n  - log\n  - gemini\n---\n"));
    assert!(!eh_conteudo_de_log("---\ntags: [logistica]\n---\n"));
    assert!(!eh_conteudo_de_log("# sem frontmatter\ntags: [log]"));
}

#[test]
fn espelho_logs_parses_section_and_ignores_instruction() {
    let agora = agora_fixa();
    let md = "---\nstatus: Backlog\n---\n\n## Logs vinculados\n\n- [[Knowledge/Logs/Sessao A]]\n- [[B]]\n";
    let ticket = analisar_ticket(md, "Cards/T.md", &agora);
    assert_eq!(
        ticket
            .logs
            .iter()
            .map(|l| l.link.as_str())
            .collect::<Vec<_>>(),
        vec!["Knowledge/Logs/Sessao A", "B"]
    );
    let with_instruction = serializar_ticket(&ticket, &agora);
    assert!(with_instruction.contains(&format!("> {INSTRUCAO_LOGS_IA}")));
    assert_eq!(
        analisar_ticket(&with_instruction, "Cards/T.md", &agora).logs,
        ticket.logs
    );
}

#[test]
fn espelho_logs_round_trips_without_duplicating_instruction() {
    let agora = agora_fixa();
    let md = "---\nstatus: Backlog\n---\n\n## Logs vinculados\n\n- [[Knowledge/Logs/Sessao A]]\n- [[B]]\n\n## Kanbans vinculados\n\n- [[Q]]\n";
    let mut ticket = analisar_ticket(md, "Cards/T.md", &agora);
    let mut out = serializar_ticket(&ticket, &agora);
    for _ in 0..3 {
        ticket = analisar_ticket(&out, "Cards/T.md", &agora);
        out = serializar_ticket(&ticket, &agora);
    }
    assert_eq!(out.matches(INSTRUCAO_LOGS_IA).count(), 1);
    assert!(out.find("## Kanbans vinculados").unwrap() < out.find("## Logs vinculados").unwrap());
    assert_eq!(ticket.logs.len(), 2);
    assert_eq!(ticket.description, "");
}

#[test]
fn espelho_logs_emits_neither_heading_nor_instruction_when_empty() {
    let agora = agora_fixa();
    let out = serializar_ticket(&analisar_ticket("# T\n", "Cards/T.md", &agora), &agora);
    assert!(!out.contains("Logs vinculados"));
    assert!(!out.contains(INSTRUCAO_LOGS_IA));
}

#[test]
fn espelho_logs_accepts_english_heading() {
    let ticket = analisar_ticket(
        "# T\n\n## Linked logs\n\n- [[L]]\n",
        "Cards/T.md",
        &agora_fixa(),
    );
    assert_eq!(ticket.logs.len(), 1);
    assert_eq!(ticket.logs[0].link, "L");
}

// ---------------------------------------------------------------------------
// Testes extras de fidelidade (tipos, JSON, UTF-8, skills, Jira)
// ---------------------------------------------------------------------------

#[test]
fn tipos_serializacao_json_espelha_plugin() {
    assert_eq!(
        tipo_vinculo_inverso(TipoVinculo::Relates),
        TipoVinculo::Relates
    );
    assert_eq!(
        tipo_vinculo_inverso(TipoVinculo::Blocks),
        TipoVinculo::BlockedBy
    );
    assert_eq!(
        tipo_vinculo_inverso(TipoVinculo::BlockedBy),
        TipoVinculo::Blocks
    );
    assert_eq!(
        tipo_vinculo_inverso(TipoVinculo::Duplicates),
        TipoVinculo::DuplicatedBy
    );
    assert_eq!(
        tipo_vinculo_inverso(TipoVinculo::DuplicatedBy),
        TipoVinculo::Duplicates
    );

    let agora = agora_fixa();
    let mut ticket = analisar_ticket(TICKET_EXEMPLO, "Projetos/Cards/DEVAT-10.md", &agora);
    ticket.jira = Some(LinkJira {
        key: "DEVAT-10".into(),
        instance: "Globex".into(),
        url: "https://example.atlassian.net/browse/DEVAT-10".into(),
        status: Some("Em Andamento".into()),
        tipo: Some("História".into()),
        synced_at: Some("2026-11-15T10:00:00.000Z".into()),
    });

    let val = serde_json::to_value(&ticket).expect("serializar JSON");
    let obj = val.as_object().expect("objeto JSON");
    assert!(obj.contains_key("fileTitle"));
    assert!(obj.contains_key("filePath"));
    assert!(!obj.contains_key("archived"));
    assert_eq!(
        obj.get("jira").and_then(|j| j.get("type")),
        Some(&json!("História"))
    );

    ticket.archived = Some(false);
    let val_falso = serde_json::to_value(&ticket).unwrap();
    assert!(!val_falso.as_object().unwrap().contains_key("archived"));

    ticket.archived = Some(true);
    let val_verdadeiro = serde_json::to_value(&ticket).unwrap();
    assert_eq!(val_verdadeiro.get("archived"), Some(&json!(true)));
}

#[test]
fn ticket_skills_jira_e_cortes_utf8() {
    let agora = agora_fixa();
    let parsed_skills = analisar_skills_ticket(Some(&json!([
        "claude:grill-me",
        "claude:GRILL-ME",
        {"harness": "antigravity", "name": "iniciar-demanda"},
        {"harness": "invalido", "name": "x"},
        "sem-dois-pontos"
    ])));
    assert_eq!(
        parsed_skills,
        vec![
            SkillTicket {
                harness: HarnessSkill::Claude,
                name: "grill-me".into()
            },
            SkillTicket {
                harness: HarnessSkill::Antigravity,
                name: "iniciar-demanda".into()
            }
        ]
    );

    let md = "---\nstatus: Backlog\njira_key: 123\njira_instance: Globex\njira_url: https://x\njira_type: Bug\narquivado: true\nskills:\n  - harness: claude\n    name: grill-me\n---\n\n## DESCRIÇÃO\n_Sem descrição._\n";
    let mut ticket = analisar_ticket(md, "Cards/T-1.md", &agora);
    assert_eq!(ticket.description, "");
    assert_eq!(ticket.archived, Some(true));
    assert_eq!(ticket.jira.as_ref().map(|j| j.key.as_str()), Some("123"));
    assert_eq!(
        ticket.jira.as_ref().and_then(|j| j.tipo.as_deref()),
        Some("Bug")
    );
    assert_eq!(ticket.skills.len(), 1);

    // Corte de 40 caracteres Unicode com acentos e emojis sem pânico em fronteira UTF-8.
    let texto_longo = "Ação 🚀 crítica com acentuação e mais texto além de quarenta caracteres";
    adicionar_comentario(&mut ticket, " ", texto_longo, &agora);
    assert_eq!(ticket.comments[0].author, "Usuário");
    assert_eq!(
        ticket.activity[0].action,
        "comentou: \"Ação 🚀 crítica com acentuação e mais tex...\""
    );
}

#[test]
fn link_de_coluna_aceita_utf8_multibyte_sem_panico() {
    let uri = montar_link_de_coluna("V", "aéé", "Coluna é");
    let analisado = analisar_link_de_coluna(&uri).expect("URI multibyte válida");
    assert_eq!(analisado.board_path, "aéé.md");
    assert_eq!(analisado.column, "Coluna é");

    let erro = analisar_link_de_coluna("obsidian://opená").unwrap_err();
    assert!(erro.to_string().contains("Link inválido"));

    let direto = analisar_link_de_coluna("obsidian://open?vault=V&file=a%C3%A9%C3%A9%23Col")
        .expect("URI decodificada multibyte");
    assert_eq!(direto.board_path, "aéé.md");
    assert_eq!(direto.column, "Col");
}
