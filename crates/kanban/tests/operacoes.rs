use std::fs;
use std::path::Path;
use std::sync::Arc;

use ai_ecosystem_kanban::cofre::CofreNotas;
use ai_ecosystem_kanban::configuracao::ConfiguracaoKanban;
use ai_ecosystem_kanban::operacoes::{AcaoChecklist, AlvoChecklist};
use ai_ecosystem_kanban::servico::{OpcoesNovoTicket, ServicoKanban};
use ai_ecosystem_kanban::ticket::{analisar_ticket, Agora};
use tempfile::tempdir;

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

fn criar_servico_com_quadro() -> (tempfile::TempDir, Arc<CofreNotas>, ServicoKanban) {
    let dir = tempdir().unwrap();
    escrever_arquivo(
        dir.path(),
        "Projetos/Board1.md",
        "---\nkanban-plugin: board\n---\n\n## Backlog\n\n## Em Andamento\n\n## Concluído\n",
    );
    let cofre = Arc::new(CofreNotas::abrir(dir.path().to_path_buf()));
    let config = ConfiguracaoKanban {
        usuario_ativo: "Mel".to_string(),
        ..Default::default()
    };
    let servico = ServicoKanban::novo(Arc::clone(&cofre), config);
    (dir, cofre, servico)
}

#[test]
fn cofre_binario_ida_e_volta() {
    let dir = tempdir().unwrap();
    let cofre = CofreNotas::abrir(dir.path().to_path_buf());
    let bytes = vec![0u8, 1, 2, 127, 128, 255];

    cofre
        .gravar_binario(".ai-kanban/anexos/Board1/BOAR-1/dados.bin", &bytes)
        .unwrap();
    assert!(cofre.existe(".ai-kanban/anexos/Board1/BOAR-1/dados.bin"));
    assert_eq!(
        cofre
            .ler_binario(".ai-kanban/anexos/Board1/BOAR-1/dados.bin")
            .unwrap(),
        bytes
    );

    assert!(cofre
        .mover(
            ".ai-kanban/anexos/Board1/BOAR-1/dados.bin",
            ".ai-kanban/arquivados/Board1/anexos/dados.bin"
        )
        .unwrap());
    assert!(!cofre.existe(".ai-kanban/anexos/Board1/BOAR-1/dados.bin"));
    assert_eq!(
        cofre
            .ler_binario(".ai-kanban/arquivados/Board1/anexos/dados.bin")
            .unwrap(),
        bytes
    );

    // Mover origem ausente retorna false sem erro.
    assert!(!cofre
        .mover(".ai-kanban/nao-existe.bin", ".ai-kanban/destino.bin")
        .unwrap());

    // Remover existente apaga; remover ausente é idempotente.
    cofre
        .remover(".ai-kanban/arquivados/Board1/anexos/dados.bin")
        .unwrap();
    assert!(!cofre.existe(".ai-kanban/arquivados/Board1/anexos/dados.bin"));
    cofre
        .remover(".ai-kanban/arquivados/Board1/anexos/dados.bin")
        .unwrap();

    // Caminhos fora da raiz são recusados.
    assert!(cofre.ler_binario("/etc/passwd").is_err());
    assert!(cofre.gravar_binario("../fora.bin", b"x").is_err());
    assert!(cofre.remover("../fora.bin").is_err());
    assert!(cofre.mover("../a.bin", "b.bin").is_err());
    assert!(cofre.mover("a.bin", "../b.bin").is_err());
}

#[test]
fn operacoes_comentario_assinado_e_historico() {
    let (_dir, cofre, servico) = criar_servico_com_quadro();
    let agora = agora_fixa();
    let ticket = servico
        .criar_ticket(
            "Projetos/Board1.md",
            "Backlog",
            "Comentar",
            OpcoesNovoTicket::default(),
            "",
            &agora,
        )
        .unwrap()
        .ticket;

    // Mais de 40 caracteres Unicode com acentuação para validar corte por chars().
    let texto_longo = "Avaliação concluída com sucesso pela revisão técnica final!";
    let atualizado = servico
        .adicionar_comentario_ao_ticket(&ticket.file_path, "Claude", texto_longo, &agora)
        .unwrap();

    assert_eq!(atualizado.comments.len(), 1);
    assert_eq!(atualizado.comments[0].author, "Claude");
    assert_eq!(atualizado.comments[0].timestamp, "15/11/2026, 09:00:00");
    assert_eq!(atualizado.comments[0].content, texto_longo);

    let esperado_trecho: String = texto_longo.chars().take(40).collect();
    assert_eq!(
        atualizado.activity[0].action,
        format!("comentou: \"{esperado_trecho}...\"")
    );
    assert_eq!(atualizado.activity[0].author, "Claude");

    let disco = cofre.ler(&ticket.file_path).unwrap();
    let relido = analisar_ticket(&disco, &ticket.file_path, &agora);
    assert_eq!(relido.comments.len(), 1);
    assert_eq!(relido.comments[0].author, "Claude");
    assert_eq!(relido.comments[0].timestamp, "15/11/2026, 09:00:00");
    assert_eq!(relido.comments[0].content, texto_longo);
}

#[test]
fn espelho_service_comment_default_active_user() {
    let (_dir, _cofre, servico) = criar_servico_com_quadro();
    let agora = agora_fixa();
    let ticket = servico
        .criar_ticket(
            "Projetos/Board1.md",
            "Backlog",
            "Comentado",
            OpcoesNovoTicket::default(),
            "",
            &agora,
        )
        .unwrap()
        .ticket;

    let t = servico
        .adicionar_comentario_ao_ticket(&ticket.file_path, "", "Olá", &agora)
        .unwrap();
    assert_eq!(t.comments[0].author, "Mel");
    assert_eq!(t.activity[0].action, "comentou: \"Olá\"");
}

#[test]
fn operacoes_checklist_add_toggle_remove() {
    let (_dir, cofre, servico) = criar_servico_com_quadro();
    let agora = agora_fixa();
    let ticket = servico
        .criar_ticket(
            "Projetos/Board1.md",
            "Backlog",
            "Checklist",
            OpcoesNovoTicket::default(),
            "",
            &agora,
        )
        .unwrap()
        .ticket;

    let t = servico
        .gerenciar_checklist(
            &ticket.file_path,
            AcaoChecklist::Add,
            AlvoChecklist::Texto("  Primeiro passo  "),
            "Claude",
            &agora,
        )
        .unwrap();
    assert_eq!(t.checklists.len(), 1);
    assert_eq!(t.checklists[0].text, "Primeiro passo");
    assert!(!t.checklists[0].completed);
    assert_eq!(
        t.activity[0].action,
        "adicionou tarefa ao checklist: \"Primeiro passo\""
    );
    assert_eq!(t.activity[0].author, "Claude");

    let t = servico
        .gerenciar_checklist(
            &ticket.file_path,
            AcaoChecklist::Add,
            AlvoChecklist::Texto("Segundo passo"),
            "Claude",
            &agora,
        )
        .unwrap();
    assert_eq!(t.checklists.len(), 2);

    // Toggle por texto
    let t = servico
        .gerenciar_checklist(
            &ticket.file_path,
            AcaoChecklist::Toggle,
            AlvoChecklist::Texto("Primeiro passo"),
            "Claude",
            &agora,
        )
        .unwrap();
    assert!(t.checklists[0].completed);
    assert_eq!(
        t.activity[0].action,
        "marcou como concluída: \"Primeiro passo\""
    );

    // Toggle por índice (decidido no mesmo padrão do MCP)
    let t = servico
        .gerenciar_checklist(
            &ticket.file_path,
            AcaoChecklist::Toggle,
            AlvoChecklist::de_entrada_mcp("0"),
            "Claude",
            &agora,
        )
        .unwrap();
    assert!(!t.checklists[0].completed);
    assert_eq!(t.activity[0].action, "desmarcou: \"Primeiro passo\"");

    let t = servico
        .gerenciar_checklist(
            &ticket.file_path,
            AcaoChecklist::Toggle,
            AlvoChecklist::Indice(1),
            "Claude",
            &agora,
        )
        .unwrap();
    assert!(t.checklists[1].completed);

    // Remove por texto
    let t = servico
        .gerenciar_checklist(
            &ticket.file_path,
            AcaoChecklist::Remove,
            AlvoChecklist::Texto("Primeiro passo"),
            "Claude",
            &agora,
        )
        .unwrap();
    assert_eq!(t.checklists.len(), 1);
    assert_eq!(t.checklists[0].text, "Segundo passo");
    assert_eq!(
        t.activity[0].action,
        "removeu tarefa do checklist: \"Primeiro passo\""
    );

    // Remove por índice
    let t = servico
        .gerenciar_checklist(
            &ticket.file_path,
            AcaoChecklist::Remove,
            AlvoChecklist::de_entrada_mcp("0"),
            "Claude",
            &agora,
        )
        .unwrap();
    assert!(t.checklists.is_empty());

    let disco = cofre.ler(&ticket.file_path).unwrap();
    assert!(!disco.contains("## Checklist"));
}

#[test]
fn anexos_grava_na_pasta_oculta() {
    let (_dir, cofre, servico) = criar_servico_com_quadro();
    let pasta_externa = tempdir().unwrap();
    let caminho_externo = pasta_externa.path().join("evidencia.txt");
    fs::write(&caminho_externo, b"dados da evidencia").unwrap();

    let agora = agora_fixa();
    let ticket = servico
        .criar_ticket(
            "Projetos/Board1.md",
            "Backlog",
            "Ticket com Anexo",
            OpcoesNovoTicket::default(),
            "",
            &agora,
        )
        .unwrap()
        .ticket;

    let t = servico
        .anexar_arquivo(
            &ticket.file_path,
            "Projetos/Board1.md",
            &caminho_externo.to_string_lossy(),
            "Claude",
            &agora,
        )
        .unwrap();

    let pasta_esperada = ".ai-kanban/anexos/Board1/BOAR-1";
    let caminho_esperado = format!("{pasta_esperada}/evidencia.txt");
    assert_eq!(t.attachments.len(), 1);
    assert_eq!(t.attachments[0].name, "evidencia.txt");
    assert_eq!(t.attachments[0].path, caminho_esperado);
    assert_eq!(
        cofre.ler_binario(&caminho_esperado).unwrap(),
        b"dados da evidencia"
    );

    // Anexa também um arquivo já existente dentro do cofre (caminho relativo).
    cofre
        .gravar_binario("Anexos/interno.bin", &[9u8, 8, 7])
        .unwrap();
    let t_interno = servico
        .anexar_arquivo(
            &ticket.file_path,
            "Projetos/Board1.md",
            "Anexos/interno.bin",
            "Claude",
            &agora,
        )
        .unwrap();
    assert_eq!(t_interno.attachments.len(), 2);
    assert_eq!(
        cofre.ler_binario(&t_interno.attachments[1].path).unwrap(),
        vec![9u8, 8, 7]
    );

    let md = cofre.ler(&ticket.file_path).unwrap();
    assert!(md.contains(&format!("- [evidencia.txt](<{caminho_esperado}>)")));
    assert_eq!(t.activity[0].action, "anexou \"evidencia.txt\"");
    assert_eq!(t.activity[0].author, "Claude");
}

#[test]
fn espelho_service_attach_file_deduplication_and_folder() {
    let (_dir, cofre, servico) = criar_servico_com_quadro();
    let agora = agora_fixa();
    let ticket = servico
        .criar_ticket(
            "Projetos/Board1.md",
            "Backlog",
            "Anexos",
            OpcoesNovoTicket::default(),
            "",
            &agora,
        )
        .unwrap()
        .ticket;

    servico
        .anexar_bytes(
            &ticket.file_path,
            "Projetos/Board1.md",
            "relatório final.pdf",
            &[1u8; 3],
            "",
            &agora,
        )
        .unwrap();
    servico
        .anexar_bytes(
            &ticket.file_path,
            "Projetos/Board1.md",
            "relatório final.pdf",
            &[1u8; 4],
            "",
            &agora,
        )
        .unwrap();
    servico
        .anexar_bytes(
            &ticket.file_path,
            "Projetos/Board1.md",
            "relatório final.pdf",
            &[1u8; 5],
            "",
            &agora,
        )
        .unwrap();
    servico
        .anexar_bytes(
            &ticket.file_path,
            "Projetos/Board1.md",
            "LEIAME",
            &[1u8; 1],
            "",
            &agora,
        )
        .unwrap();
    let t = servico
        .anexar_bytes(
            &ticket.file_path,
            "Projetos/Board1.md",
            "LEIAME",
            &[1u8; 1],
            "",
            &agora,
        )
        .unwrap();

    let pasta = ".ai-kanban/anexos/Board1/BOAR-1";
    let nomes: Vec<&str> = t.attachments.iter().map(|a| a.name.as_str()).collect();
    assert_eq!(
        nomes,
        vec![
            "relatório final.pdf",
            "relatório final (2).pdf",
            "relatório final (3).pdf",
            "LEIAME",
            "LEIAME (2)",
        ]
    );
    assert_eq!(
        t.attachments[1].path,
        format!("{pasta}/relatório final (2).pdf")
    );
    assert!(cofre.existe(pasta));
    assert_eq!(
        cofre
            .ler_binario(&format!("{pasta}/relatório final.pdf"))
            .unwrap()
            .len(),
        3
    );
    assert_eq!(
        cofre
            .ler_binario(&format!("{pasta}/relatório final (3).pdf"))
            .unwrap()
            .len(),
        5
    );

    let md = cofre.ler(&ticket.file_path).unwrap();
    assert!(md.contains(&format!(
        "- [relatório final (2).pdf](<{pasta}/relatório final (2).pdf>)"
    )));
    assert_eq!(t.activity[0].action, "anexou \"LEIAME (2)\"");

    let relido = servico
        .obter_ticket_com_agora(&ticket.file_path, "", &agora)
        .unwrap()
        .unwrap();
    assert_eq!(relido.attachments.len(), 5);
}
