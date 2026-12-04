use std::fs;
use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;

use ai_ecosystem_core::config::ConfigKanban;
use ai_ecosystem_kanban::cofre::CofreNotas;
use ai_ecosystem_kanban::configuracao::ConfiguracaoKanban;
use ai_ecosystem_kanban::servico::{eh_conteudo_de_quadro, OpcoesNovoTicket, ServicoKanban};
use ai_ecosystem_kanban::ticket::Agora;
use ai_ecosystem_kanban::CAMINHO_DADOS_PLUGIN;
use serde_json::{Map, Value};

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

#[test]
fn cofre_lista_markdown_sem_pastas_ocultas() {
    let dir = tempfile::tempdir().unwrap();
    escrever_arquivo(dir.path(), "Zebra.md", "# Z");
    escrever_arquivo(dir.path(), "Projetos/Alpha.md", "# A");
    escrever_arquivo(dir.path(), "Projetos/anexo.png", "png");
    escrever_arquivo(
        dir.path(),
        ".obsidian/plugins/ai-kanban/nota.md",
        "# oculto",
    );
    escrever_arquivo(
        dir.path(),
        ".ai-kanban/arquivados/Quadro/Card.md",
        "# oculto",
    );
    escrever_arquivo(dir.path(), ".nota_oculta.md", "# oculto");

    let cofre = CofreNotas::abrir(dir.path().to_path_buf());
    assert_eq!(
        cofre.listar_markdown(),
        vec!["Projetos/Alpha.md".to_string(), "Zebra.md".to_string()]
    );

    // `existe` e `ler` aceitam caminhos em pastas ocultas; `ler` faltante traz texto literal.
    assert!(cofre.existe(".obsidian/plugins/ai-kanban/nota.md"));
    assert!(cofre.existe(".ai-kanban"));
    let erro = cofre.ler("Inexistente.md").unwrap_err().to_string();
    assert!(
        erro.contains("Arquivo não encontrado: Inexistente.md"),
        "{erro}"
    );
}

#[test]
fn cofre_resolve_link_como_obsidian() {
    let dir = tempfile::tempdir().unwrap();
    escrever_arquivo(dir.path(), "Projetos/Alpha/Board.md", "# Board");
    escrever_arquivo(dir.path(), "Projetos/Alpha/Cards/BOAR-1 Tarefa.md", "# T");
    escrever_arquivo(dir.path(), "Recursos/Manual.pdf", "pdf");

    let cofre = CofreNotas::abrir(dir.path().to_path_buf());

    // Por nome sem .md, por nome com .md, e arquivo não-markdown no índice.
    assert_eq!(
        cofre.resolver("BOAR-1 Tarefa", "Projetos/Alpha/Board.md"),
        "Projetos/Alpha/Cards/BOAR-1 Tarefa.md"
    );
    assert_eq!(
        cofre.resolver("BOAR-1 Tarefa.md", "Projetos/Alpha/Board.md"),
        "Projetos/Alpha/Cards/BOAR-1 Tarefa.md"
    );
    assert_eq!(
        cofre.resolver("Manual.pdf", "Projetos/Alpha/Board.md"),
        "Recursos/Manual.pdf"
    );

    // Quando não existe, devolve com .md garantido no fim.
    assert_eq!(cofre.resolver("NaoExiste", ""), "NaoExiste.md");
    assert_eq!(
        cofre.resolver("Pasta/NaoExiste.md", ""),
        "Pasta/NaoExiste.md"
    );

    // Caminhos absolutos ou com `..` escapando da raiz são recusados.
    assert!(cofre.ler("/absoluto.md").is_err());
    assert!(cofre.ler(r"C:\Windows\win.ini").is_err());
    assert!(cofre.ler("../fora.md").is_err());
    assert!(cofre.ler("Projetos/../../fora.md").is_err());
    assert!(!cofre.existe("../fora.md"));
}

#[test]
fn quadro_so_conta_com_chave_no_frontmatter() {
    let dir = tempfile::tempdir().unwrap();
    escrever_arquivo(
        dir.path(),
        "QuadroReal.md",
        "---\nkanban-plugin: board\n---\n\n## Backlog\n",
    );
    escrever_arquivo(
        dir.path(),
        "NotaQueCita.md",
        "---\ntags: [log]\n---\n\nEsta nota apenas cita kanban-plugin: board no corpo.\n",
    );
    escrever_arquivo(
        dir.path(),
        "SemFrontmatter.md",
        "# Nota\n\nkanban-plugin: board\n",
    );

    let cofre = Arc::new(CofreNotas::abrir(dir.path().to_path_buf()));
    let servico = ServicoKanban::novo(cofre, ConfiguracaoKanban::default());

    let lista = servico.listar_quadros();
    assert_eq!(lista.len(), 1);
    assert_eq!(lista[0].file_path, "QuadroReal.md");
}

#[test]
fn servico_lista_quadros() {
    let dir = tempfile::tempdir().unwrap();
    escrever_arquivo(
        dir.path(),
        "A/Quadro Um.md",
        "---\nkanban-plugin: board\n---\n\n## Backlog\n- [ ] Card A\n- [ ] Card B\n\n## Fazendo\n\n***\n\n## Arquivados\n- [ ] [[T-1 Velho|Velho]] (coluna: Backlog)\n",
    );
    escrever_arquivo(
        dir.path(),
        "B/Quadro Dois.md",
        "---\nkanban-plugin: board\n---\n\n## Todo\n- [ ] Card C\n",
    );

    let cofre = Arc::new(CofreNotas::abrir(dir.path().to_path_buf()));
    let servico = ServicoKanban::novo(cofre, ConfiguracaoKanban::default());

    let quadros = servico.listar_quadros();
    assert_eq!(quadros.len(), 2);

    assert_eq!(quadros[0].file_path, "A/Quadro Um.md");
    assert_eq!(quadros[0].title, "Quadro Um");
    assert_eq!(quadros[0].columns_count, 2);
    assert_eq!(quadros[0].cards_count, 2);
    assert_eq!(quadros[0].columns, vec!["Backlog", "Fazendo"]);
    assert_eq!(quadros[0].archived_count, 1);

    assert_eq!(quadros[1].file_path, "B/Quadro Dois.md");
    assert_eq!(quadros[1].title, "Quadro Dois");
    assert_eq!(quadros[1].columns_count, 1);
    assert_eq!(quadros[1].cards_count, 1);
    assert_eq!(quadros[1].archived_count, 0);
}

#[test]
fn servico_obtem_quadro_com_tickets() {
    let dir = tempfile::tempdir().unwrap();
    escrever_arquivo(
        dir.path(),
        "Quadro.md",
        "---\nkanban-plugin: board\nkanban-key: QD\n---\n\n## Backlog\n- [ ] [[QD-1 Primeiro]]\n\n***\n\n## Arquivados\n- [ ] [[QD-2 Antigo]] (coluna: Backlog)\n",
    );
    escrever_arquivo(
        dir.path(),
        "Quadro - Cards/QD-1 Primeiro.md",
        "---\nstatus: Backlog\nlabels:\n  - Bug\n---\n\n## Descrição\nCorpo do primeiro\n",
    );
    escrever_arquivo(
        dir.path(),
        "Quadro - Cards/QD-2 Antigo.md",
        "---\nstatus: Backlog\narquivado: true\n---\n\n## Descrição\nCorpo arquivado\n",
    );

    let cofre = Arc::new(CofreNotas::abrir(dir.path().to_path_buf()));
    let servico = ServicoKanban::novo(cofre, ConfiguracaoKanban::default());

    let quadro = servico.obter_quadro("Quadro.md").unwrap();
    let card_ativo = &quadro.columns[0].cards[0];
    assert!(card_ativo.is_ticket);
    assert_eq!(card_ativo.key.as_deref(), Some("QD-1"));
    assert_eq!(card_ativo.title, "Primeiro");
    let td_ativo = card_ativo.ticket_data.as_ref().unwrap();
    assert_eq!(td_ativo.description, "Corpo do primeiro");
    assert_eq!(td_ativo.labels, vec!["Bug"]);

    // AIE-94: o quadro devolvido não traz arquivados; eles vêm de `listar_arquivados`.
    assert!(quadro.archived.is_empty());
    let arquivados = servico
        .listar_arquivados("Quadro.md", &Agora::agora())
        .unwrap();
    let card_arq = &arquivados[0];
    assert!(card_arq.is_ticket);
    assert_eq!(card_arq.key.as_deref(), Some("QD-2"));
    assert_eq!(card_arq.title, "Antigo");
    assert_eq!(
        card_arq.ticket_data.as_ref().unwrap().description,
        "Corpo arquivado"
    );
}

#[test]
fn servico_obtem_ticket_com_referencias() {
    let dir = tempfile::tempdir().unwrap();
    escrever_arquivo(
        dir.path(),
        "Cards/QD-1 Origem.md",
        "---\nstatus: Em Andamento\n---\n\n## Descrição\nOrigem\n\n## Tickets relacionados\n- bloqueia [[QD-2 Alvo]]\n- relacionado a [[QD-99 Sumido]]\n\n## Notas vinculadas\n- [[Notas/Espec]]\n\n## Kanbans vinculados\n- [[Quadros/MeuQuadro]]\n\n## Logs vinculados\n- [[Logs/Sessao]]\n",
    );
    escrever_arquivo(
        dir.path(),
        "Cards/QD-2 Alvo.md",
        "---\nstatus: Concluído\ndates:\n  completed: true\n---\n\n## Tickets relacionados\n- relacionado a [[QD-1 Origem]]\n",
    );
    escrever_arquivo(dir.path(), "Notas/Espec.md", "# Especificação\n");
    escrever_arquivo(
        dir.path(),
        "Quadros/MeuQuadro.md",
        "---\nkanban-plugin: board\n---\n\n## Backlog\n",
    );
    escrever_arquivo(
        dir.path(),
        "Logs/Sessao.md",
        "---\ntags: [log]\n---\n\n# Log\n",
    );

    let cofre = Arc::new(CofreNotas::abrir(dir.path().to_path_buf()));
    let servico = ServicoKanban::novo(cofre, ConfiguracaoKanban::default());

    let ticket = servico
        .obter_ticket("Cards/QD-1 Origem.md", "")
        .unwrap()
        .unwrap();

    assert_eq!(ticket.links.len(), 2);
    assert_eq!(
        ticket.links[0].target_path.as_deref(),
        Some("Cards/QD-2 Alvo.md")
    );
    assert_eq!(ticket.links[0].target_key.as_deref(), Some("QD-2"));
    assert_eq!(ticket.links[0].target_title.as_deref(), Some("Alvo"));
    assert_eq!(ticket.links[0].target_status.as_deref(), Some("Concluído"));
    assert_eq!(ticket.links[0].target_completed, Some(true));

    assert_eq!(ticket.links[1].target_path, None);

    assert_eq!(ticket.notes[0].path.as_deref(), Some("Notas/Espec.md"));
    assert_eq!(
        ticket.kanbans[0].path.as_deref(),
        Some("Quadros/MeuQuadro.md")
    );
    assert_eq!(ticket.logs[0].path.as_deref(), Some("Logs/Sessao.md"));
}

#[test]
fn servico_cria_ticket_na_coluna() {
    let dir = tempfile::tempdir().unwrap();
    escrever_arquivo(
        dir.path(),
        "Projetos/Sprint.md",
        "---\nkanban-plugin: board\n---\n\n## Backlog\n- [ ] Card existente\n",
    );

    let cofre = Arc::new(CofreNotas::abrir(dir.path().to_path_buf()));
    let servico = ServicoKanban::novo(
        Arc::clone(&cofre),
        ConfiguracaoKanban {
            usuario_ativo: "Mel".to_string(),
            ..ConfiguracaoKanban::default()
        },
    );

    let mut custom = Map::new();
    custom.insert("priority".to_string(), Value::String("Alta".to_string()));

    let criado = servico
        .criar_ticket(
            "Projetos/Sprint.md",
            "Backlog",
            "Implementar Parser",
            OpcoesNovoTicket {
                description: Some("Detalhes do parser".to_string()),
                labels: Some(vec!["Feature".to_string()]),
                due: Some("2026-12-01".to_string()),
                members: Some(vec!["Mel".to_string()]),
                assignee: None,
                custom_fields: Some(custom),
                kanban: Some("Outros/Relacionado.md".to_string()),
                context_rules: None,
            },
            "",
            &agora_fixa(),
        )
        .unwrap();

    assert_eq!(criado.ticket.key.as_deref(), Some("SPRI-1"));
    assert_eq!(
        criado.ticket.file_path,
        "Projetos/Sprint - Cards/SPRI-1 Implementar Parser.md"
    );
    assert_eq!(criado.ticket.activity[0].author, "Mel");
    assert_eq!(
        criado.ticket.activity[0].action,
        "criou este ticket em \"Backlog\""
    );
    assert_eq!(criado.ticket.kanbans[0].link, "Outros/Relacionado");
    assert!(cofre.existe("Projetos/Sprint - Cards/SPRI-1 Implementar Parser.md"));

    // Entra no fim da coluna Backlog (depois de "Card existente").
    assert_eq!(criado.quadro.columns[0].cards.len(), 2);
    assert_eq!(
        criado.quadro.columns[0].cards[1].note_path.as_deref(),
        Some("SPRI-1 Implementar Parser")
    );

    // Coluna inexistente é criada automaticamente ao criar ticket.
    let segundo = servico
        .criar_ticket(
            "Projetos/Sprint.md",
            "Revisão",
            "Segundo Ticket",
            OpcoesNovoTicket::default(),
            "Claude",
            &agora_fixa(),
        )
        .unwrap();
    assert_eq!(segundo.ticket.key.as_deref(), Some("SPRI-2"));
    assert_eq!(segundo.ticket.activity[0].author, "Claude");
    assert!(segundo
        .quadro
        .columns
        .iter()
        .any(|c| c.name == "Revisão" && c.cards.len() == 1));
}

#[test]
fn servico_atualiza_status_move_card() {
    let dir = tempfile::tempdir().unwrap();
    escrever_arquivo(
        dir.path(),
        "Board.md",
        "---\nkanban-plugin: board\n---\n\n## Backlog\n\n## Em Andamento\n",
    );

    let cofre = Arc::new(CofreNotas::abrir(dir.path().to_path_buf()));
    let servico = ServicoKanban::novo(Arc::clone(&cofre), ConfiguracaoKanban::default());

    let mut ticket = servico
        .criar_ticket(
            "Board.md",
            "Backlog",
            "Mover Card",
            OpcoesNovoTicket::default(),
            "Mel",
            &agora_fixa(),
        )
        .unwrap()
        .ticket;

    ticket.status = "Em Andamento".to_string();
    ticket.title = Some("Mover Card Editado".to_string());
    let atualizado = servico
        .atualizar_ticket(ticket, "Board.md", "Claude", &agora_fixa())
        .unwrap();

    assert_eq!(atualizado.status, "Em Andamento");
    assert_eq!(
        atualizado.activity[0].action,
        "moveu de \"Backlog\" para \"Em Andamento\""
    );
    assert_eq!(atualizado.activity[0].author, "Claude");

    let quadro = servico.obter_quadro("Board.md").unwrap();
    assert!(quadro.columns[0].cards.is_empty());
    assert_eq!(quadro.columns[1].cards.len(), 1);
    assert_eq!(quadro.columns[1].cards[0].title, "Mover Card Editado");

    let nota_em_disco = servico
        .obter_ticket(&atualizado.file_path, "Board.md")
        .unwrap()
        .unwrap();
    assert_eq!(nota_em_disco.status, "Em Andamento");
    assert_eq!(nota_em_disco.title.as_deref(), Some("Mover Card Editado"));
}

#[test]
fn servico_mover_card_preserva_edicao_do_usuario() {
    let dir = tempfile::tempdir().unwrap();
    escrever_arquivo(
        dir.path(),
        "Board.md",
        "---\nkanban-plugin: board\n---\n\n## Backlog\n\n## Em Andamento\n",
    );

    let cofre_inicial = Arc::new(CofreNotas::abrir(dir.path().to_path_buf()));
    let servico_inicial = ServicoKanban::novo(cofre_inicial, ConfiguracaoKanban::default());
    let mut ticket = servico_inicial
        .criar_ticket(
            "Board.md",
            "Backlog",
            "Concorrente",
            OpcoesNovoTicket::default(),
            "Mel",
            &agora_fixa(),
        )
        .unwrap()
        .ticket;

    // Simula o usuário editando o quadro no Obsidian logo após a primeira leitura do atualizar.
    let caminho_quadro_disco = dir.path().join("Board.md");
    let ja_disparou = Arc::new(AtomicBool::new(false));
    let flag = Arc::clone(&ja_disparou);
    let caminho_hook = caminho_quadro_disco.clone();

    let cofre_concorrente = Arc::new(
        CofreNotas::abrir(dir.path().to_path_buf()).com_gancho_de_teste(Arc::new(move || {
            if !flag.swap(true, Ordering::SeqCst) {
                let atual = fs::read_to_string(&caminho_hook).unwrap();
                let editado = atual.replace(
                    "## Backlog\n",
                    "## Backlog\n\n- [ ] Card externo do usuário\n",
                );
                fs::write(&caminho_hook, editado).unwrap();
            }
        })),
    );
    let servico = ServicoKanban::novo(cofre_concorrente, ConfiguracaoKanban::default());

    ticket.status = "Em Andamento".to_string();
    servico
        .atualizar_ticket(ticket, "Board.md", "Mel", &agora_fixa())
        .unwrap();

    assert!(ja_disparou.load(Ordering::SeqCst));
    let quadro_final = servico.obter_quadro("Board.md").unwrap();
    assert_eq!(quadro_final.columns[0].cards.len(), 1);
    assert_eq!(
        quadro_final.columns[0].cards[0].title,
        "Card externo do usuário"
    );
    assert_eq!(quadro_final.columns[1].cards.len(), 1);
    assert_eq!(
        quadro_final.columns[1].cards[0].key.as_deref(),
        Some("BOAR-1")
    );
}

#[test]
fn configuracao_le_data_json_do_plugin() {
    let dir = tempfile::tempdir().unwrap();
    escrever_arquivo(
        dir.path(),
        CAMINHO_DADOS_PLUGIN,
        r#"{
  "cardsFolderTemplate": "Cards/{{boardName}}",
  "activeUserName": "Alexandre",
  "boardKeys": {
    "lis": "Meus Cards.md",
    "invalido": 123
  }
}"#,
    );

    let config = ConfiguracaoKanban::carregar(dir.path(), &ConfigKanban::default());
    assert_eq!(config.pasta_dos_cards_modelo, "Cards/{{boardName}}");
    assert_eq!(config.usuario_ativo, "Alexandre");
    assert_eq!(
        config.chaves_registradas.get("LIS").map(String::as_str),
        Some("Meus Cards.md")
    );
    assert!(!config.chaves_registradas.contains_key("INVALIDO"));

    // Tipo errado ou JSON inválido nunca falha e mantém padrões.
    escrever_arquivo(
        dir.path(),
        CAMINHO_DADOS_PLUGIN,
        r#"{ "cardsFolderTemplate": 42, "activeUserName": false }"#,
    );
    let padrao = ConfiguracaoKanban::carregar(dir.path(), &ConfigKanban::default());
    assert_eq!(padrao.pasta_dos_cards_modelo, "{{boardName}} - Cards");
    assert_eq!(padrao.usuario_ativo, "Usuário");

    // Se ler_dados_do_plugin for false, ignora o data.json mesmo quando válido.
    escrever_arquivo(
        dir.path(),
        CAMINHO_DADOS_PLUGIN,
        r#"{ "cardsFolderTemplate": "Outro", "activeUserName": "Fulano" }"#,
    );
    let sem_plugin = ConfiguracaoKanban::carregar(
        dir.path(),
        &ConfigKanban {
            ler_dados_do_plugin: false,
            ..ConfigKanban::default()
        },
    );
    assert_eq!(sem_plugin.pasta_dos_cards_modelo, "{{boardName}} - Cards");
    assert_eq!(sem_plugin.usuario_ativo, "Usuário");
}

#[test]
fn configuracao_sobrepoe_com_config_do_app() {
    let dir = tempfile::tempdir().unwrap();
    escrever_arquivo(
        dir.path(),
        CAMINHO_DADOS_PLUGIN,
        r#"{ "cardsFolderTemplate": "CardsPlugin", "activeUserName": "PluginUser" }"#,
    );

    let app = ConfigKanban {
        pasta_dos_cards: Some("CardsApp/{{boardName}}".to_string()),
        usuario_ativo: Some("AppUser".to_string()),
        ler_dados_do_plugin: true,
        ..ConfigKanban::default()
    };
    let config = ConfiguracaoKanban::carregar(dir.path(), &app);
    assert_eq!(config.pasta_dos_cards_modelo, "CardsApp/{{boardName}}");
    assert_eq!(config.usuario_ativo, "AppUser");

    // Strings vazias no ConfigKanban não apagam o valor herdado do plugin.
    let app_vazio = ConfigKanban {
        pasta_dos_cards: Some("   ".to_string()),
        usuario_ativo: Some(String::new()),
        ler_dados_do_plugin: true,
        ..ConfigKanban::default()
    };
    let herdado = ConfiguracaoKanban::carregar(dir.path(), &app_vazio);
    assert_eq!(herdado.pasta_dos_cards_modelo, "CardsPlugin");
    assert_eq!(herdado.usuario_ativo, "PluginUser");
}

#[test]
fn espelho_service_lists_boards_in_vault() {
    let dir = tempfile::tempdir().unwrap();
    escrever_arquivo(
        dir.path(),
        "Projetos/Board1.md",
        "---\nkanban-plugin: board\n---\n\n## Backlog\n- [ ] Card 1\n",
    );
    escrever_arquivo(dir.path(), "NotaNormal.md", "# Apenas uma nota");

    let cofre = Arc::new(CofreNotas::abrir(dir.path().to_path_buf()));
    let servico = ServicoKanban::novo(cofre, ConfiguracaoKanban::default());
    let boards = servico.listar_quadros();

    assert_eq!(boards.len(), 1);
    assert_eq!(boards[0].title, "Board1");
    assert_eq!(boards[0].columns_count, 1);
    assert_eq!(boards[0].cards_count, 1);
}

#[test]
fn espelho_service_creates_a_ticket_and_inserts_into_board() {
    let dir = tempfile::tempdir().unwrap();
    escrever_arquivo(
        dir.path(),
        "Projetos/Board1.md",
        "---\nkanban-plugin: board\n---\n\n## Backlog\n",
    );

    let cofre = Arc::new(CofreNotas::abrir(dir.path().to_path_buf()));
    let servico = ServicoKanban::novo(Arc::clone(&cofre), ConfiguracaoKanban::default());

    let criado = servico
        .criar_ticket(
            "Projetos/Board1.md",
            "Backlog",
            "Meu Novo Ticket",
            OpcoesNovoTicket {
                labels: Some(vec!["Feature".to_string()]),
                due: Some("2026-11-20".to_string()),
                ..OpcoesNovoTicket::default()
            },
            "",
            &agora_fixa(),
        )
        .unwrap();

    assert_eq!(criado.ticket.file_title, "BOAR-1 Meu Novo Ticket");
    assert_eq!(criado.ticket.key.as_deref(), Some("BOAR-1"));
    assert_eq!(criado.ticket.status, "Backlog");
    assert_eq!(criado.ticket.labels, vec!["Feature"]);
    assert_eq!(
        criado.ticket.dates.as_ref().and_then(|d| d.due.as_deref()),
        Some("2026-11-20")
    );

    assert_eq!(criado.quadro.columns[0].cards.len(), 1);
    assert!(criado.quadro.columns[0].cards[0].is_ticket);
    assert_eq!(criado.quadro.columns[0].cards[0].title, "Meu Novo Ticket");
    assert_eq!(
        criado.quadro.columns[0].cards[0].key.as_deref(),
        Some("BOAR-1")
    );

    let board_on_disk = cofre.ler("Projetos/Board1.md").unwrap();
    assert!(board_on_disk.contains("- [ ] [[BOAR-1 Meu Novo Ticket|Meu Novo Ticket]]"));
}

#[test]
fn espelho_service_persists_ticket_description_title_and_cover() {
    let dir = tempfile::tempdir().unwrap();
    escrever_arquivo(
        dir.path(),
        "Projetos/Board1.md",
        "---\nkanban-plugin: board\n---\n\n## Backlog\n",
    );

    let cofre = Arc::new(CofreNotas::abrir(dir.path().to_path_buf()));
    let servico = ServicoKanban::novo(cofre, ConfiguracaoKanban::default());

    let mut ticket = servico
        .criar_ticket(
            "Projetos/Board1.md",
            "Backlog",
            "Ticket Original",
            OpcoesNovoTicket::default(),
            "",
            &agora_fixa(),
        )
        .unwrap()
        .ticket;

    ticket.description =
        "Linha 1 da descrição\n\n### Subtítulo interno\nDetalhes importantes do ticket."
            .to_string();
    ticket.title = Some("Ticket Renomeado".to_string());
    ticket.cover_color = Some("#2abb7f".to_string());

    servico
        .atualizar_ticket(ticket.clone(), "Projetos/Board1.md", "", &agora_fixa())
        .unwrap();

    let reloaded = servico
        .obter_ticket(&ticket.file_path, "Projetos/Board1.md")
        .unwrap()
        .unwrap();
    assert_eq!(
        reloaded.description,
        "Linha 1 da descrição\n\n### Subtítulo interno\nDetalhes importantes do ticket."
    );
    assert_eq!(reloaded.title.as_deref(), Some("Ticket Renomeado"));
    assert_eq!(reloaded.cover_color.as_deref(), Some("#2abb7f"));

    let board = servico.obter_quadro("Projetos/Board1.md").unwrap();
    assert_eq!(board.columns[0].cards[0].title, "Ticket Renomeado");
    assert!(board.columns[0].cards[0]
        .ticket_data
        .as_ref()
        .unwrap()
        .description
        .contains("Detalhes importantes do ticket."));
}

#[test]
fn espelho_service_links_no_recursion_and_skip_missing() {
    let dir = tempfile::tempdir().unwrap();
    escrever_arquivo(
        dir.path(),
        "Cards/BOAR-1 A.md",
        "---\nstatus: Backlog\n---\n\n## Tickets relacionados\n- relacionado a [[BOAR-2 B]]\n",
    );
    escrever_arquivo(
        dir.path(),
        "Cards/BOAR-2 B.md",
        "---\nstatus: Em Andamento\n---\n\n## Tickets relacionados\n- relacionado a [[BOAR-1 A]]\n",
    );

    let cofre = Arc::new(CofreNotas::abrir(dir.path().to_path_buf()));
    let servico = ServicoKanban::novo(cofre, ConfiguracaoKanban::default());

    let src = servico
        .obter_ticket("Cards/BOAR-1 A.md", "")
        .unwrap()
        .unwrap();
    assert_eq!(
        src.links[0].target_path.as_deref(),
        Some("Cards/BOAR-2 B.md")
    );

    fs::remove_file(dir.path().join("Cards").join("BOAR-2 B.md")).unwrap();
    let src_after = servico
        .obter_ticket("Cards/BOAR-1 A.md", "")
        .unwrap()
        .unwrap();
    assert_eq!(src_after.links.len(), 1);
    assert_eq!(src_after.links[0].target_path, None);
}

#[test]
fn espelho_service_search_tickets_case_accent_insensitive() {
    let dir = tempfile::tempdir().unwrap();
    escrever_arquivo(
        dir.path(),
        "Projetos/Board1.md",
        "---\nkanban-plugin: board\n---\n\n## Backlog\n\n## Em Andamento\n",
    );
    escrever_arquivo(
        dir.path(),
        "Outros/Quadro2.md",
        "---\nkanban-plugin: board\n---\n\n## Backlog\n",
    );

    let cofre = Arc::new(CofreNotas::abrir(dir.path().to_path_buf()));
    let servico = ServicoKanban::novo(cofre, ConfiguracaoKanban::default());

    servico
        .criar_ticket(
            "Projetos/Board1.md",
            "Backlog",
            "Configuração do Ambiente",
            OpcoesNovoTicket::default(),
            "",
            &agora_fixa(),
        )
        .unwrap();
    servico
        .criar_ticket(
            "Projetos/Board1.md",
            "Em Andamento",
            "Outro assunto",
            OpcoesNovoTicket::default(),
            "",
            &agora_fixa(),
        )
        .unwrap();
    servico
        .criar_ticket(
            "Outros/Quadro2.md",
            "Backlog",
            "Ambiente de homologação",
            OpcoesNovoTicket::default(),
            "",
            &agora_fixa(),
        )
        .unwrap();

    let por_titulo = servico.buscar_tickets("CONFIGURACAO", 20);
    assert_eq!(por_titulo.len(), 1);
    assert_eq!(por_titulo[0].key.as_deref(), Some("BOAR-1"));
    assert_eq!(por_titulo[0].title, "Configuração do Ambiente");
    assert_eq!(por_titulo[0].status, "Backlog");
    assert_eq!(por_titulo[0].board_title, "Board1");

    let por_chave = servico.buscar_tickets("boar-2", 20);
    assert_eq!(por_chave.len(), 1);
    assert_eq!(por_chave[0].title, "Outro assunto");

    let multi = servico.buscar_tickets("ambiente", 20);
    assert_eq!(multi.len(), 2);
}

#[test]
fn espelho_service_finds_ticket_and_note_paths() {
    let dir = tempfile::tempdir().unwrap();
    escrever_arquivo(
        dir.path(),
        "Projetos/Board1.md",
        "---\nkanban-plugin: board\n---\n\n## Backlog\n",
    );
    escrever_arquivo(dir.path(), "Notas/N.md", "x");
    escrever_arquivo(dir.path(), "Logs/Sessao.md", "---\ntags: [log]\n---\n");

    let cofre = Arc::new(CofreNotas::abrir(dir.path().to_path_buf()));
    let servico = ServicoKanban::novo(cofre, ConfiguracaoKanban::default());

    let criado = servico
        .criar_ticket(
            "Projetos/Board1.md",
            "Backlog",
            "Achar Por Chave",
            OpcoesNovoTicket::default(),
            "",
            &agora_fixa(),
        )
        .unwrap()
        .ticket;

    assert_eq!(
        servico.achar_caminho_do_ticket("BOAR-1", "").as_deref(),
        Some(criado.file_path.as_str())
    );
    assert_eq!(
        servico
            .achar_caminho_do_ticket("achar por chave", "")
            .as_deref(),
        Some(criado.file_path.as_str())
    );
    assert_eq!(servico.achar_caminho_do_ticket("inexistente", ""), None);
    assert_eq!(
        servico.achar_caminho_da_nota("Notas/N", "").as_deref(),
        Some("Notas/N.md")
    );
    assert_eq!(servico.achar_caminho_da_nota("Nada", ""), None);
    assert_eq!(
        servico.achar_caminho_do_quadro("Board1", "").as_deref(),
        Some("Projetos/Board1.md")
    );
    assert_eq!(servico.achar_caminho_do_quadro("Notas/N", ""), None);
    assert_eq!(
        servico.achar_caminho_do_log("Logs/Sessao", "").as_deref(),
        Some("Logs/Sessao.md")
    );
    assert_eq!(servico.achar_caminho_do_log("Notas/N", ""), None);
}

#[test]
fn espelho_service_is_board_content_accepts_only_frontmatter_key() {
    assert!(eh_conteudo_de_quadro(
        "---\nkanban-plugin: board\n---\n\n## Backlog\n"
    ));
    assert!(eh_conteudo_de_quadro(
        "\u{FEFF}---\r\nkanban-plugin: board\r\n---"
    ));
    assert!(!eh_conteudo_de_quadro(
        "---\ntags: [log]\n---\n# Log\n\nO quadro usa `kanban-plugin: board` no frontmatter.\n"
    ));
    assert!(!eh_conteudo_de_quadro(
        "# Nota\n\n%% kanban:settings\n```\n{}\n```\n%%\n"
    ));
}
