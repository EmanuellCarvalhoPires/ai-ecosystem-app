use std::fs;
use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;

use ai_ecosystem_kanban::cofre::CofreNotas;
use ai_ecosystem_kanban::configuracao::ConfiguracaoKanban;
use ai_ecosystem_kanban::quadro::{analisar_quadro, excluir_coluna, serializar_quadro};
use ai_ecosystem_kanban::servico::{ErroKanban, OpcoesNovoTicket, ServicoKanban};
use ai_ecosystem_kanban::ticket::{analisar_ticket, eh_conteudo_de_log, Agora};
use ai_ecosystem_kanban::tipos::TipoVinculo;
use tempfile::tempdir;

const QUADRO: &str = "Projetos/Board1.md";
const QUADRO_INICIAL: &str =
    "---\nkanban-plugin: board\n---\n\n## Backlog\n\n## Em Andamento\n\n## Concluído\n";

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

fn configurar() -> (tempfile::TempDir, Arc<CofreNotas>, ServicoKanban) {
    let dir = tempdir().unwrap();
    escrever_arquivo(dir.path(), QUADRO, QUADRO_INICIAL);
    let cofre = Arc::new(CofreNotas::abrir(dir.path().to_path_buf()));
    let config = ConfiguracaoKanban {
        usuario_ativo: "Mel".to_string(),
        ..Default::default()
    };
    let servico = ServicoKanban::novo(Arc::clone(&cofre), config);
    (dir, cofre, servico)
}

#[test]
fn vinculos_tickets_grava_os_dois_lados() {
    let (_dir, cofre, servico) = configurar();
    let agora = agora_fixa();
    let a = servico
        .criar_ticket(
            QUADRO,
            "Backlog",
            "Primeiro",
            OpcoesNovoTicket::default(),
            "",
            &agora,
        )
        .unwrap()
        .ticket;
    let b = servico
        .criar_ticket(
            QUADRO,
            "Em Andamento",
            "Segundo",
            OpcoesNovoTicket::default(),
            "",
            &agora,
        )
        .unwrap()
        .ticket;

    let origem = servico
        .vincular_tickets(&a.file_path, &b.file_path, TipoVinculo::Blocks, "", &agora)
        .unwrap();
    assert_eq!(origem.links.len(), 1);
    assert_eq!(origem.links[0].tipo, TipoVinculo::Blocks);
    assert_eq!(origem.links[0].target, b.file_title);
    assert_eq!(
        origem.links[0].target_path.as_deref(),
        Some(b.file_path.as_str())
    );
    assert_eq!(origem.links[0].target_key.as_deref(), Some("BOAR-2"));
    assert_eq!(origem.links[0].target_title.as_deref(), Some("Segundo"));
    assert_eq!(
        origem.links[0].target_status.as_deref(),
        Some("Em Andamento")
    );
    assert_eq!(origem.links[0].target_completed, Some(false));

    let destino = servico
        .obter_ticket_com_agora(&b.file_path, "", &agora)
        .unwrap()
        .unwrap();
    assert_eq!(destino.links.len(), 1);
    assert_eq!(destino.links[0].tipo, TipoVinculo::BlockedBy);
    assert_eq!(destino.links[0].target, a.file_title);
    assert_eq!(destino.links[0].target_key.as_deref(), Some("BOAR-1"));

    assert!(cofre
        .ler(&a.file_path)
        .unwrap()
        .contains(&format!("- bloqueia [[{}]]", b.file_title)));
    assert!(cofre
        .ler(&b.file_path)
        .unwrap()
        .contains(&format!("- é bloqueado por [[{}]]", a.file_title)));
    assert!(origem.activity[0].action.contains("vinculou"));
    assert!(destino.activity[0].action.contains("vinculou"));
}

#[test]
fn espelho_links_replaces_existing_and_refuses_self_and_removes_both() {
    let (_dir, cofre, servico) = configurar();
    let agora = agora_fixa();
    let a = servico
        .criar_ticket(
            QUADRO,
            "Backlog",
            "Primeiro",
            OpcoesNovoTicket::default(),
            "",
            &agora,
        )
        .unwrap()
        .ticket;
    let b = servico
        .criar_ticket(
            QUADRO,
            "Em Andamento",
            "Segundo",
            OpcoesNovoTicket::default(),
            "",
            &agora,
        )
        .unwrap()
        .ticket;

    let erro_auto = servico
        .vincular_tickets(&a.file_path, &a.file_path, TipoVinculo::Relates, "", &agora)
        .unwrap_err();
    assert_eq!(
        erro_auto.to_string(),
        "Um ticket não pode ser vinculado a ele mesmo."
    );

    servico
        .vincular_tickets(&a.file_path, &b.file_path, TipoVinculo::Relates, "", &agora)
        .unwrap();
    let origem = servico
        .vincular_tickets(
            &a.file_path,
            &b.file_path,
            TipoVinculo::Duplicates,
            "",
            &agora,
        )
        .unwrap();
    assert_eq!(origem.links.len(), 1);
    assert_eq!(origem.links[0].tipo, TipoVinculo::Duplicates);
    let destino = servico
        .obter_ticket_com_agora(&b.file_path, "", &agora)
        .unwrap()
        .unwrap();
    assert_eq!(destino.links.len(), 1);
    assert_eq!(destino.links[0].tipo, TipoVinculo::DuplicatedBy);

    let apos_desvincular = servico
        .desvincular_tickets(&a.file_path, &b.file_path, "", &agora)
        .unwrap();
    assert!(apos_desvincular.links.is_empty());
    let destino_apos = servico
        .obter_ticket_com_agora(&b.file_path, "", &agora)
        .unwrap()
        .unwrap();
    assert!(destino_apos.links.is_empty());
    assert!(!cofre
        .ler(&a.file_path)
        .unwrap()
        .contains("## Tickets relacionados"));
}

#[test]
fn espelho_linked_notes_and_kanban_links() {
    let (dir, cofre, servico) = configurar();
    let agora = agora_fixa();
    escrever_arquivo(dir.path(), "Projetos/Quadro Real.md", QUADRO_INICIAL);
    escrever_arquivo(dir.path(), "Notas/Especificação.md", "# Spec");

    let ticket = servico
        .criar_ticket(
            QUADRO,
            "Backlog",
            "Com vínculos",
            OpcoesNovoTicket::default(),
            "",
            &agora,
        )
        .unwrap()
        .ticket;

    let _ = servico
        .vincular_nota(&ticket.file_path, "Notas/Especificação.md", "", &agora)
        .unwrap();
    let t = servico
        .vincular_nota(&ticket.file_path, "Notas/Especificação", "", &agora)
        .unwrap();
    assert_eq!(t.notes.len(), 1);
    assert_eq!(t.notes[0].link, "Notas/Especificação");
    assert_eq!(t.notes[0].path.as_deref(), Some("Notas/Especificação.md"));
    assert!(cofre
        .ler(&ticket.file_path)
        .unwrap()
        .contains("- [[Notas/Especificação]]"));

    let t = servico
        .desvincular_nota(&ticket.file_path, "Notas/Especificação", "", &agora)
        .unwrap();
    assert!(t.notes.is_empty());

    assert!(servico
        .vincular_kanban(&ticket.file_path, "Notas/Especificação.md", "", &agora)
        .is_err());
    assert!(servico
        .vincular_kanban(&ticket.file_path, "Nao/Existe.md", "", &agora)
        .is_err());

    let _ = servico
        .vincular_kanban(&ticket.file_path, "Projetos/Quadro Real.md", "", &agora)
        .unwrap();
    let t = servico
        .vincular_kanban(&ticket.file_path, "Projetos/Quadro Real.md", "", &agora)
        .unwrap();
    assert_eq!(t.kanbans.len(), 1);
    assert_eq!(t.kanbans[0].link, "Projetos/Quadro Real");
    assert_eq!(
        t.kanbans[0].path.as_deref(),
        Some("Projetos/Quadro Real.md")
    );
    assert_eq!(t.activity[0].action, "vinculou o Kanban \"Quadro Real\"");

    let apos = servico
        .desvincular_kanban(&ticket.file_path, "Projetos/Quadro Real", "", &agora)
        .unwrap();
    assert!(apos.kanbans.is_empty());
    assert_eq!(
        apos.activity[0].action,
        "removeu o vínculo com o Kanban \"Quadro Real\""
    );
}

#[test]
fn vinculos_log_exige_nota_de_log() {
    let (dir, cofre, servico) = configurar();
    let agora = agora_fixa();
    let log1 = "Knowledge/Logs/Sessao A.md";
    let log2 = "Knowledge/Logs/Sessao B.md";
    escrever_arquivo(
        dir.path(),
        log1,
        "---\ntags: [log, claude, sessao/ativo]\n---\n\n# Sessão\n",
    );
    escrever_arquivo(
        dir.path(),
        log2,
        "---\ntags:\n  - log\n  - gemini\n---\n\n# Sessão 2\n",
    );
    escrever_arquivo(
        dir.path(),
        "Notas/Comum.md",
        "---\ntags: [nota]\n---\n# nota",
    );

    assert!(eh_conteudo_de_log(&cofre.ler(log1).unwrap()));
    assert!(eh_conteudo_de_log(&cofre.ler(log2).unwrap()));
    assert!(!eh_conteudo_de_log(&cofre.ler("Notas/Comum.md").unwrap()));

    let ticket = servico
        .criar_ticket(
            QUADRO,
            "Backlog",
            "Card",
            OpcoesNovoTicket::default(),
            "",
            &agora,
        )
        .unwrap()
        .ticket;

    let erro_nao_log = servico
        .vincular_log(&ticket.file_path, "Notas/Comum.md", "", &agora)
        .unwrap_err();
    assert_eq!(
        erro_nao_log.to_string(),
        "\"Notas/Comum.md\" não é um log do AI Log Manager (nota com a tag log)."
    );
    assert!(servico
        .vincular_log(&ticket.file_path, "Nao/Existe.md", "", &agora)
        .is_err());

    let _ = servico
        .vincular_log(&ticket.file_path, log1, "", &agora)
        .unwrap();
    let t = servico
        .vincular_log(&ticket.file_path, log1, "", &agora)
        .unwrap();
    assert_eq!(t.logs.len(), 1);
    assert_eq!(t.logs[0].link, "Knowledge/Logs/Sessao A");
    assert_eq!(t.logs[0].path.as_deref(), Some(log1));
    assert!(cofre
        .ler(&ticket.file_path)
        .unwrap()
        .contains("- [[Knowledge/Logs/Sessao A]]"));
    assert_eq!(t.activity[0].action, "vinculou o log \"Sessao A\"");

    let _ = servico
        .vincular_log(&ticket.file_path, log2, "", &agora)
        .unwrap();
    let apos = servico
        .desvincular_log(&ticket.file_path, "Knowledge/Logs/Sessao A", "", &agora)
        .unwrap();
    assert_eq!(apos.logs.len(), 1);
    assert_eq!(apos.logs[0].link, "Knowledge/Logs/Sessao B");
    assert_eq!(
        apos.activity[0].action,
        "removeu o vínculo com o log \"Sessao A\""
    );

    let vazio = servico
        .desvincular_log(&ticket.file_path, "Knowledge/Logs/Sessao B", "", &agora)
        .unwrap();
    assert!(vazio.logs.is_empty());
    assert!(!cofre
        .ler(&ticket.file_path)
        .unwrap()
        .contains("Logs vinculados"));
}

#[test]
fn arquivo_arquiva_ticket() {
    let (_dir, cofre, servico) = configurar();
    let agora = agora_fixa();
    let mut ticket = servico
        .criar_ticket(
            QUADRO,
            "Concluído",
            "Entrega",
            OpcoesNovoTicket {
                due: Some("2026-11-20".to_string()),
                ..Default::default()
            },
            "",
            &agora,
        )
        .unwrap()
        .ticket;

    if let Some(ref mut datas) = ticket.dates {
        datas.completed = Some(true);
    }
    servico
        .atualizar_ticket(ticket.clone(), QUADRO, "", &agora)
        .unwrap();

    let res = servico
        .arquivar_ticket(QUADRO, &ticket.file_path, "Claude", &agora)
        .unwrap();
    assert!(res.archived);
    assert_eq!(res.column, "Concluído");

    // AIE-94: o quadro não guarda mais a seção Arquivados nem linha alguma do ticket arquivado.
    let texto_quadro = cofre.ler(QUADRO).unwrap();
    assert!(!texto_quadro.contains("Arquivados"));
    assert!(!texto_quadro.contains("BOAR-1 Entrega"));
    let quadro = analisar_quadro(&texto_quadro, QUADRO);
    assert!(quadro.columns[2].cards.is_empty());
    assert!(quadro.archived.is_empty());

    // Status, datas e conclusão não mudam; histórico ganha registro.
    let texto_nota = cofre.ler(&ticket.file_path).unwrap();
    assert!(texto_nota.contains("arquivado: true"));
    assert!(texto_nota.contains("arquivado_coluna: Concluído"));
    assert!(texto_nota.contains("arquivado_em:"));
    let apos = analisar_ticket(&texto_nota, &ticket.file_path, &agora);
    assert_eq!(apos.archived, Some(true));
    assert_eq!(apos.archived_from.as_deref(), Some("Concluído"));
    assert_eq!(apos.archived_at.as_deref(), Some(agora.iso.as_str()));
    assert!(apos.custom_fields.is_empty());
    assert_eq!(apos.status, "Concluído");
    assert_eq!(apos.dates.as_ref().and_then(|d| d.completed), Some(true));
    assert_eq!(
        apos.dates.as_ref().and_then(|d| d.due.as_deref()),
        Some("2026-11-20")
    );
    assert_eq!(
        apos.activity[0].action,
        "arquivou o ticket (coluna \"Concluído\")"
    );
    assert_eq!(apos.activity[0].author, "Claude");
    assert!(!apos.activity.iter().any(|a| a.action.starts_with("moveu")));

    // Arquivar pela segunda vez não altera nada.
    let antes_quadro = cofre.ler(QUADRO).unwrap();
    let segunda = servico
        .arquivar_ticket(QUADRO, &ticket.file_path, "", &agora)
        .unwrap();
    assert!(!segunda.archived);
    assert_eq!(cofre.ler(QUADRO).unwrap(), antes_quadro);

    // Ticket inexistente no quadro lança erro literal.
    let erro = servico
        .arquivar_ticket(QUADRO, "Projetos/Nada.md", "", &agora)
        .unwrap_err();
    assert_eq!(
        erro.to_string(),
        "O ticket \"Nada\" não está em nenhuma coluna deste quadro."
    );
}

#[test]
fn espelho_archive_restore_and_counter() {
    let (_dir, cofre, servico) = configurar();
    let agora = agora_fixa();
    let a = servico
        .criar_ticket(
            QUADRO,
            "Concluído",
            "A",
            OpcoesNovoTicket::default(),
            "",
            &agora,
        )
        .unwrap()
        .ticket;
    let b = servico
        .criar_ticket(
            QUADRO,
            "Concluído",
            "B",
            OpcoesNovoTicket::default(),
            "",
            &agora,
        )
        .unwrap()
        .ticket;

    servico
        .arquivar_ticket(QUADRO, &a.file_path, "", &agora)
        .unwrap();
    let c = servico
        .criar_ticket(
            QUADRO,
            "Backlog",
            "C",
            OpcoesNovoTicket::default(),
            "",
            &agora,
        )
        .unwrap()
        .ticket;
    // Contador nunca reutiliza chave de arquivado.
    assert_eq!(c.key.as_deref(), Some("BOAR-3"));

    let restaurado = servico
        .restaurar_ticket(QUADRO, &a.file_path, "", &agora)
        .unwrap();
    assert_eq!(restaurado.column, "Concluído");
    assert!(!restaurado.fallback);

    let q = analisar_quadro(&cofre.ler(QUADRO).unwrap(), QUADRO);
    assert!(q.archived.is_empty());
    let paths_concluido: Vec<Option<&str>> = q.columns[2]
        .cards
        .iter()
        .map(|card| card.note_path.as_deref())
        .collect();
    assert_eq!(
        paths_concluido,
        vec![Some(b.file_title.as_str()), Some(a.file_title.as_str())]
    );
    assert!(!cofre.ler(QUADRO).unwrap().contains("Arquivados"));

    let nota_a = cofre.ler(&a.file_path).unwrap();
    assert!(!nota_a.contains("arquivado"));
    let parsed_a = analisar_ticket(&nota_a, &a.file_path, &agora);
    assert_eq!(parsed_a.archived, None);
    assert_eq!(
        parsed_a.activity[0].action,
        "restaurou o ticket em \"Concluído\""
    );

    // Restaurar quando a coluna original foi renomeada segue para o novo nome.
    let v = servico
        .criar_ticket(
            QUADRO,
            "Em Andamento",
            "Voltar",
            OpcoesNovoTicket::default(),
            "",
            &agora,
        )
        .unwrap()
        .ticket;
    servico
        .arquivar_ticket(QUADRO, &v.file_path, "", &agora)
        .unwrap();
    // AIE-94: a coluna de origem mora na nota do arquivado e acompanha a renomeação do serviço.
    servico
        .renomear_coluna_do_quadro(QUADRO, "Em Andamento", "Revisão", "", &agora)
        .unwrap();
    let res_renomeado = servico
        .restaurar_ticket(QUADRO, &v.file_path, "", &agora)
        .unwrap();
    assert_eq!(res_renomeado.column, "Revisão");
    assert!(!res_renomeado.fallback);

    // Fallback para primeira coluna quando a coluna de origem sumiu.
    servico
        .arquivar_ticket(QUADRO, &v.file_path, "", &agora)
        .unwrap();
    let mut q_excluir = analisar_quadro(&cofre.ler(QUADRO).unwrap(), QUADRO);
    excluir_coluna(&mut q_excluir, "Revisão");
    cofre
        .atualizar(QUADRO, |_| Ok(Some(serializar_quadro(&q_excluir))))
        .unwrap();
    let res_fallback = servico
        .restaurar_ticket(QUADRO, &v.file_path, "", &agora)
        .unwrap();
    assert_eq!(res_fallback.column, "Backlog");
    assert!(res_fallback.fallback);
    let t_v = servico
        .obter_ticket_com_agora(&v.file_path, QUADRO, &agora)
        .unwrap()
        .unwrap();
    assert_eq!(t_v.status, "Backlog");
    assert!(t_v.activity[0]
        .action
        .contains("(a coluna \"Revisão\" não existe mais)"));

    // Restaurar não arquivado falha.
    assert!(servico
        .restaurar_ticket(QUADRO, &v.file_path, "", &agora)
        .is_err());
}

#[test]
fn arquivo_marca_coluna_concluida() {
    let (_dir, cofre, servico) = configurar();

    let ligadas = servico
        .definir_coluna_concluida_do_quadro(QUADRO, "Concluído", true)
        .unwrap();
    assert_eq!(ligadas, vec!["Concluído"]);
    assert!(cofre
        .ler(QUADRO)
        .unwrap()
        .contains("kanban-done-columns:\n  - Concluído\n"));

    let _ = servico
        .definir_coluna_concluida_do_quadro(QUADRO, "Backlog", true)
        .unwrap();
    assert_eq!(
        servico
            .definir_coluna_concluida_do_quadro(QUADRO, "backlog", true)
            .unwrap(),
        vec!["Backlog", "Concluído"]
    );

    let desligada = servico
        .definir_coluna_concluida_do_quadro(QUADRO, "Backlog", false)
        .unwrap();
    assert_eq!(desligada, vec!["Concluído"]);

    let todas_desligadas = servico
        .definir_coluna_concluida_do_quadro(QUADRO, "Concluído", false)
        .unwrap();
    assert!(todas_desligadas.is_empty());
    assert!(!cofre.ler(QUADRO).unwrap().contains("kanban-done-columns"));

    let erro = servico
        .definir_coluna_concluida_do_quadro(QUADRO, "Inexistente", true)
        .unwrap_err();
    assert_eq!(erro.to_string(), "Coluna \"Inexistente\" não encontrada.");

    // Outras alterações no quadro mantêm as colunas de conclusão.
    servico
        .definir_coluna_concluida_do_quadro(QUADRO, "Concluído", true)
        .unwrap();
    let mut tk = servico
        .criar_ticket(
            QUADRO,
            "Backlog",
            "Mover",
            OpcoesNovoTicket::default(),
            "",
            &agora_fixa(),
        )
        .unwrap()
        .ticket;
    tk.status = "Concluído".to_string();
    servico
        .atualizar_ticket(tk.clone(), QUADRO, "", &agora_fixa())
        .unwrap();
    let q_apos = servico
        .obter_quadro_com_agora(QUADRO, &agora_fixa())
        .unwrap();
    assert_eq!(q_apos.columns[2].done, Some(true));
    assert_eq!(
        servico
            .obter_ticket_com_agora(&tk.file_path, QUADRO, &agora_fixa())
            .unwrap()
            .unwrap()
            .status,
        "Concluído"
    );
}

#[test]
fn arquivo_converte_card_em_ticket() {
    let dir = tempdir().unwrap();
    escrever_arquivo(
        dir.path(),
        QUADRO,
        "---\nkanban-plugin: board\n---\n\n## Backlog\n- [ ] Card legado texto puro\n  Linha extra 1\n  Linha extra 2\n",
    );
    let cofre = Arc::new(CofreNotas::abrir(dir.path().to_path_buf()));
    let servico = ServicoKanban::novo(Arc::clone(&cofre), ConfiguracaoKanban::default());
    let agora = agora_fixa();

    let ticket = servico
        .converter_card(
            QUADRO,
            "Backlog",
            "Card legado texto puro",
            "Claude",
            &agora,
        )
        .unwrap();

    assert_eq!(ticket.file_title, "BOAR-1 Card legado texto puro");
    assert_eq!(ticket.key.as_deref(), Some("BOAR-1"));
    assert_eq!(ticket.status, "Backlog");
    assert_eq!(ticket.description, "Linha extra 1\n\nLinha extra 2");

    let quadro = servico.obter_quadro_com_agora(QUADRO, &agora).unwrap();
    assert_eq!(quadro.columns[0].cards.len(), 1);
    assert!(quadro.columns[0].cards[0].is_ticket);
    assert_eq!(quadro.columns[0].cards[0].title, "Card legado texto puro");
    assert_eq!(quadro.columns[0].cards[0].key.as_deref(), Some("BOAR-1"));

    // Se a chave do quadro estiver em conflito, falha sem apagar o card legado.
    escrever_arquivo(
        dir.path(),
        "Projetos/ADono.md",
        "---\nkanban-plugin: board\nkanban-key: CONF\n---\n\n## Backlog\n",
    );
    escrever_arquivo(
        dir.path(),
        "Projetos/Conflito.md",
        "---\nkanban-plugin: board\nkanban-key: CONF\n---\n\n## Backlog\n- [ ] Card protegido\n",
    );
    let err = servico
        .converter_card(
            "Projetos/Conflito.md",
            "Backlog",
            "Card protegido",
            "",
            &agora,
        )
        .unwrap_err();
    assert!(matches!(err, ErroKanban::ConflitoDeChave(_)));
    assert!(cofre
        .ler("Projetos/Conflito.md")
        .unwrap()
        .contains("- [ ] Card protegido"));
}

#[test]
fn operacoes_preservam_edicao_do_usuario() {
    let dir = tempdir().unwrap();
    escrever_arquivo(dir.path(), QUADRO, QUADRO_INICIAL);
    let cofre_limpo = Arc::new(CofreNotas::abrir(dir.path().to_path_buf()));
    let servico_limpo =
        ServicoKanban::novo(Arc::clone(&cofre_limpo), ConfiguracaoKanban::default());
    let agora = agora_fixa();

    let ticket = servico_limpo
        .criar_ticket(
            QUADRO,
            "Backlog",
            "Concorrencia",
            OpcoesNovoTicket {
                description: Some("Descrição inicial".to_string()),
                ..Default::default()
            },
            "",
            &agora,
        )
        .unwrap()
        .ticket;

    let ja_disparou = Arc::new(AtomicBool::new(false));
    let flag_clone = Arc::clone(&ja_disparou);
    let caminho_abs = dir
        .path()
        .join(ticket.file_path.replace('/', std::path::MAIN_SEPARATOR_STR));

    let cofre_concorrente = Arc::new(
        CofreNotas::abrir(dir.path().to_path_buf()).com_gancho_de_teste(Arc::new(move || {
            if !flag_clone.swap(true, Ordering::SeqCst) {
                let atual = fs::read_to_string(&caminho_abs).unwrap();
                let editado = atual.replace(
                    "Descrição inicial",
                    "Descrição inicial\nLinha digitada pelo usuário no meio",
                );
                fs::write(&caminho_abs, editado).unwrap();
            }
        })),
    );

    let servico_concorrente = ServicoKanban::novo(cofre_concorrente, ConfiguracaoKanban::default());
    let atualizado = servico_concorrente
        .adicionar_comentario_ao_ticket(&ticket.file_path, "Claude", "Comentário seguro", &agora)
        .unwrap();

    assert!(ja_disparou.load(Ordering::SeqCst));
    assert!(atualizado
        .description
        .contains("Linha digitada pelo usuário no meio"));
    assert_eq!(atualizado.comments.len(), 1);
    assert_eq!(atualizado.comments[0].content, "Comentário seguro");

    let texto_final = cofre_limpo.ler(&ticket.file_path).unwrap();
    assert!(texto_final.contains("Linha digitada pelo usuário no meio"));
    assert!(texto_final.contains("> Comentário seguro"));
}
