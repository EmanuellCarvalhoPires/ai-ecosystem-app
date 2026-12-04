use std::fs;
use std::path::Path;
use std::sync::Arc;

use ai_ecosystem_kanban::cofre::CofreNotas;
use ai_ecosystem_kanban::configuracao::ConfiguracaoKanban;
use ai_ecosystem_kanban::servico::{ErroKanban, OpcoesNovoTicket, ServicoKanban};
use ai_ecosystem_kanban::ticket::Agora;
use serde_json::json;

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

fn servico_em(raiz: &Path) -> ServicoKanban {
    ServicoKanban::novo(
        Arc::new(CofreNotas::abrir(raiz.to_path_buf())),
        ConfiguracaoKanban::default(),
    )
}

#[test]
fn criar_coluna_recusa_nome_vazio_ou_repetido() {
    let dir = tempfile::tempdir().unwrap();
    escrever_arquivo(
        dir.path(),
        CAMINHO_QUADRO,
        "---\nkanban-plugin: board\n---\n\n## Backlog\n\n## Feito\n",
    );
    let servico = servico_em(dir.path());
    let agora = agora_fixa();

    let err_vazio = servico
        .criar_coluna(CAMINHO_QUADRO, "   ", &agora)
        .unwrap_err();
    assert_eq!(err_vazio.to_string(), "Informe o nome da coluna.");

    let err_rep = servico
        .criar_coluna(CAMINHO_QUADRO, "backlog", &agora)
        .unwrap_err();
    assert_eq!(err_rep.to_string(), "Já existe uma coluna com esse nome.");

    let q = servico
        .criar_coluna(CAMINHO_QUADRO, "  Em Revisão  ", &agora)
        .unwrap();
    let nomes: Vec<&str> = q.columns.iter().map(|c| c.name.as_str()).collect();
    assert_eq!(nomes, vec!["Backlog", "Feito", "Em Revisão"]);
}

#[test]
fn renomear_coluna_atualiza_status_das_notas_e_done_columns() {
    let dir = tempfile::tempdir().unwrap();
    escrever_arquivo(
        dir.path(),
        CAMINHO_QUADRO,
        "---\nkanban-plugin: board\nkanban-key: QDR\nkanban-done-columns:\n  - Concluído\n---\n\n## Backlog\n\n## Concluído\n",
    );
    let servico = servico_em(dir.path());
    let agora = agora_fixa();

    let t1 = servico
        .criar_ticket(
            CAMINHO_QUADRO,
            "Concluído",
            "Primeiro",
            OpcoesNovoTicket::default(),
            "Alice",
            &agora,
        )
        .unwrap()
        .ticket;
    let t2 = servico
        .criar_ticket(
            CAMINHO_QUADRO,
            "Concluído",
            "Segundo",
            OpcoesNovoTicket::default(),
            "Alice",
            &agora,
        )
        .unwrap()
        .ticket;
    let t_arq = servico
        .criar_ticket(
            CAMINHO_QUADRO,
            "Concluído",
            "Arquivado",
            OpcoesNovoTicket::default(),
            "Alice",
            &agora,
        )
        .unwrap()
        .ticket;
    servico
        .arquivar_ticket(CAMINHO_QUADRO, &t_arq.file_path, "Alice", &agora)
        .unwrap();

    // Validações de nome vazio e repetido
    assert_eq!(
        servico
            .renomear_coluna_do_quadro(CAMINHO_QUADRO, "Concluído", "   ", "Alice", &agora)
            .unwrap_err()
            .to_string(),
        "Informe o nome da coluna."
    );
    assert_eq!(
        servico
            .renomear_coluna_do_quadro(CAMINHO_QUADRO, "Concluído", "backlog", "Alice", &agora)
            .unwrap_err()
            .to_string(),
        "Já existe uma coluna com esse nome."
    );

    // Renomeia e verifica atualização do quadro, archived_from, kanban-done-columns e status das notas
    let renomeado = servico
        .renomear_coluna_do_quadro(CAMINHO_QUADRO, "Concluído", "Finalizado", "Alice", &agora)
        .unwrap();
    assert_eq!(renomeado.columns[1].name, "Finalizado");
    assert_eq!(renomeado.columns[1].done, Some(true));
    assert_eq!(
        renomeado.frontmatter.get("kanban-done-columns"),
        Some(&json!(["Finalizado"]))
    );
    // AIE-94: a coluna de origem do arquivado mora na nota e acompanha a renomeação.
    let arquivados = servico.listar_arquivados(CAMINHO_QUADRO, &agora).unwrap();
    assert_eq!(arquivados.len(), 1);
    assert_eq!(arquivados[0].archived_from.as_deref(), Some("Finalizado"));

    let r1 = servico
        .obter_ticket(&t1.file_path, CAMINHO_QUADRO)
        .unwrap()
        .unwrap();
    let r2 = servico
        .obter_ticket(&t2.file_path, CAMINHO_QUADRO)
        .unwrap()
        .unwrap();
    assert_eq!(r1.status, "Finalizado");
    assert_eq!(r2.status, "Finalizado");

    // Se uma nota falhar ao atualizar (ex.: nota removida do disco), devolve erro citando o ticket e não toca nas demais
    let t1_bytes_antes = fs::read(dir.path().join(&t1.file_path)).unwrap();
    let quadro_antes = fs::read(dir.path().join(CAMINHO_QUADRO)).unwrap();
    fs::remove_file(dir.path().join(&t2.file_path)).unwrap();

    let erro = servico
        .renomear_coluna_do_quadro(CAMINHO_QUADRO, "Finalizado", "Entregue", "Alice", &agora)
        .unwrap_err();
    let msg = erro.to_string();
    assert!(
        msg.contains("QDR-2") || msg.contains("Segundo"),
        "erro deve citar o ticket que falhou, veio: {msg}"
    );
    assert_eq!(
        fs::read(dir.path().join(&t1.file_path)).unwrap(),
        t1_bytes_antes
    );
    assert_eq!(
        fs::read(dir.path().join(CAMINHO_QUADRO)).unwrap(),
        quadro_antes
    );
}

#[test]
fn mover_coluna_reordena_e_preserva_cards() {
    let dir = tempfile::tempdir().unwrap();
    escrever_arquivo(
        dir.path(),
        CAMINHO_QUADRO,
        "---\nkanban-plugin: board\n---\n\n## Backlog\n\n- [ ] card A\n\n## Em Andamento\n\n- [ ] card B\n\n## Concluído\n\n- [ ] card C\n",
    );
    let servico = servico_em(dir.path());

    let q1 = servico
        .mover_coluna_do_quadro(CAMINHO_QUADRO, "concluído", 0)
        .unwrap();
    let nomes1: Vec<&str> = q1.columns.iter().map(|c| c.name.as_str()).collect();
    assert_eq!(nomes1, vec!["Concluído", "Backlog", "Em Andamento"]);
    assert_eq!(q1.columns[0].cards[0].title, "card C");
    assert_eq!(q1.columns[1].cards[0].title, "card A");
    assert_eq!(q1.columns[2].cards[0].title, "card B");

    let q2 = servico
        .mover_coluna_do_quadro(CAMINHO_QUADRO, "Concluído", 99)
        .unwrap();
    let nomes2: Vec<&str> = q2.columns.iter().map(|c| c.name.as_str()).collect();
    assert_eq!(nomes2, vec!["Backlog", "Em Andamento", "Concluído"]);
}

#[test]
fn excluir_coluna_segue_o_plugin() {
    let dir = tempfile::tempdir().unwrap();
    escrever_arquivo(
        dir.path(),
        CAMINHO_QUADRO,
        "---\nkanban-plugin: board\nkanban-key: QDR\nkanban-done-columns:\n  - Feito\n---\n\n## Backlog\n\n## Fazendo\n\n- [ ] simples\n\n## Feito\n",
    );
    let servico = servico_em(dir.path());
    let agora = agora_fixa();

    let tk_fazendo = servico
        .criar_ticket(
            CAMINHO_QUADRO,
            "Fazendo",
            "Em curso",
            OpcoesNovoTicket::default(),
            "",
            &agora,
        )
        .unwrap()
        .ticket;
    let tk_arq = servico
        .criar_ticket(
            CAMINHO_QUADRO,
            "Fazendo",
            "Arquivado antes",
            OpcoesNovoTicket::default(),
            "",
            &agora,
        )
        .unwrap()
        .ticket;
    servico
        .arquivar_ticket(CAMINHO_QUADRO, &tk_arq.file_path, "", &agora)
        .unwrap();
    let tk_feito = servico
        .criar_ticket(
            CAMINHO_QUADRO,
            "Feito",
            "Concluído",
            OpcoesNovoTicket::default(),
            "",
            &agora,
        )
        .unwrap()
        .ticket;

    // Excluir coluna com cards funciona (comportamento deleteColumn do plugin):
    // cards saem do quadro, notas continuam no cofre e arquivados ficam intactos.
    let q = servico
        .excluir_coluna_do_quadro(CAMINHO_QUADRO, "Fazendo", &agora)
        .unwrap();
    let nomes: Vec<&str> = q.columns.iter().map(|c| c.name.as_str()).collect();
    assert_eq!(nomes, vec!["Backlog", "Feito"]);
    assert!(dir.path().join(&tk_fazendo.file_path).exists());
    let arquivados = servico.listar_arquivados(CAMINHO_QUADRO, &agora).unwrap();
    assert_eq!(arquivados.len(), 1);
    assert_eq!(arquivados[0].archived_from.as_deref(), Some("Fazendo"));

    // Excluir coluna de conclusão limpa sua entrada de kanban-done-columns
    let q2 = servico
        .excluir_coluna_do_quadro(CAMINHO_QUADRO, "Feito", &agora)
        .unwrap();
    assert_eq!(q2.columns.len(), 1);
    assert!(q2.frontmatter.get("kanban-done-columns").is_none());
    assert!(dir.path().join(&tk_feito.file_path).exists());
}

#[test]
fn excluir_card_remove_so_a_linha_do_quadro() {
    let dir = tempfile::tempdir().unwrap();
    escrever_arquivo(
        dir.path(),
        CAMINHO_QUADRO,
        "---\nkanban-plugin: board\nkanban-key: QDR\n---\n\n## Backlog\n\n- [ ] simples\n",
    );
    let servico = servico_em(dir.path());
    let agora = agora_fixa();

    let criado = servico
        .criar_ticket(
            CAMINHO_QUADRO,
            "Backlog",
            "Ticket preservado",
            OpcoesNovoTicket::default(),
            "",
            &agora,
        )
        .unwrap();
    let id_ticket = format!("ticket_{}", criado.ticket.file_title);

    let q = servico
        .excluir_card_do_quadro(CAMINHO_QUADRO, "Backlog", &id_ticket)
        .unwrap();
    assert_eq!(q.columns[0].cards.len(), 1);
    assert_eq!(q.columns[0].cards[0].title, "simples");
    assert!(dir.path().join(&criado.ticket.file_path).exists());

    let err = servico
        .excluir_card_do_quadro(CAMINHO_QUADRO, "Backlog", &id_ticket)
        .unwrap_err();
    assert_eq!(
        err.to_string(),
        "O card não está mais neste quadro. Recarregue o quadro."
    );

    // Arquivar e depois excluir dos arquivados também não apaga a nota
    let tk2 = servico
        .criar_ticket(
            CAMINHO_QUADRO,
            "Backlog",
            "Arquivado e excluído",
            OpcoesNovoTicket::default(),
            "",
            &agora,
        )
        .unwrap()
        .ticket;
    let id_tk2 = format!("ticket_{}", tk2.file_title);
    servico
        .arquivar_card_do_quadro(CAMINHO_QUADRO, &id_tk2, &agora)
        .unwrap();
    let q_arq = servico
        .excluir_card_arquivado(CAMINHO_QUADRO, &tk2.file_path, "", &agora)
        .unwrap();
    assert!(q_arq.archived.is_empty());
    assert!(dir.path().join(&tk2.file_path).exists());
    assert_eq!(
        servico
            .excluir_card_arquivado(CAMINHO_QUADRO, &tk2.file_path, "", &agora)
            .unwrap_err()
            .to_string(),
        format!(
            "O ticket \"{}\" não está arquivado neste quadro.",
            tk2.file_title
        )
    );
}

#[test]
fn definir_chave_valida_e_recusa_conflito() {
    let dir = tempfile::tempdir().unwrap();
    escrever_arquivo(
        dir.path(),
        "Projetos/Alpha.md",
        "---\nkanban-plugin: board\nkanban-key: ALPH\n---\n\n## Backlog\n",
    );
    escrever_arquivo(
        dir.path(),
        "Projetos/Beta.md",
        "---\nkanban-plugin: board\n---\n\n## Backlog\n- [ ] [[LIS-4 Anterior]]\n",
    );
    let servico = servico_em(dir.path());

    // 6 letras recusada
    let err_longa = servico
        .definir_chave_do_quadro("Projetos/Beta.md", "ABCDEF")
        .unwrap_err();
    assert_eq!(
        err_longa.to_string(),
        "A chave pode ter no máximo 5 letras."
    );

    // Chave de outro quadro recusada
    let err_conflito = servico
        .definir_chave_do_quadro("Projetos/Beta.md", "alph")
        .unwrap_err();
    assert!(matches!(err_conflito, ErroKanban::ConflitoDeChave(_)));

    // Chave válida grava em maiúsculas no frontmatter e atualiza card_counter
    let atualizado = servico
        .definir_chave_do_quadro("Projetos/Beta.md", "lis")
        .unwrap();
    assert_eq!(atualizado.key.as_deref(), Some("LIS"));
    assert_eq!(
        atualizado
            .frontmatter
            .get("kanban-key")
            .and_then(|v| v.as_str()),
        Some("LIS")
    );
    assert_eq!(atualizado.card_counter, Some(4));
}

#[test]
fn criar_quadro_cria_nota_com_frontmatter_e_recusa_colisao() {
    let dir = tempfile::tempdir().unwrap();
    let servico = servico_em(dir.path());
    let agora = agora_fixa();

    let q1 = servico
        .criar_quadro("Projetos", "Lista Nova", None, &agora)
        .unwrap();
    assert_eq!(q1.file_path, "Projetos/Lista Nova.md");
    assert_eq!(q1.key.as_deref(), Some("LIS"));
    assert_eq!(
        q1.frontmatter.get("kanban-plugin").and_then(|v| v.as_str()),
        Some("board")
    );
    assert_eq!(
        q1.frontmatter.get("kanban-key").and_then(|v| v.as_str()),
        Some("LIS")
    );
    let nomes: Vec<&str> = q1.columns.iter().map(|c| c.name.as_str()).collect();
    assert_eq!(nomes, vec!["Backlog", "Em Andamento", "Concluído"]);
    assert_eq!(
        q1.settings_block
            .as_ref()
            .and_then(|sb| sb.get("list-collapse")),
        Some(&json!([false, false, false]))
    );

    // Colisão de arquivo na mesma pasta recusa com mensagem exata
    let bytes_antes = fs::read(dir.path().join("Projetos/Lista Nova.md")).unwrap();
    let err_colisao = servico
        .criar_quadro("Projetos", "Lista Nova", Some("OUTRA"), &agora)
        .unwrap_err();
    assert_eq!(
        err_colisao.to_string(),
        "Já existe um quadro com esse nome nesta pasta."
    );
    assert_eq!(
        fs::read(dir.path().join("Projetos/Lista Nova.md")).unwrap(),
        bytes_antes
    );

    // Chave informada conflitante é recusada sem criar o arquivo
    let err_chave = servico
        .criar_quadro("Projetos", "Outro Quadro", Some("LIS"), &agora)
        .unwrap_err();
    assert!(matches!(err_chave, ErroKanban::ConflitoDeChave(_)));
    assert!(!dir.path().join("Projetos/Outro Quadro.md").exists());

    // Chave explícita válida é gravada
    let q2 = servico
        .criar_quadro("", "Meu Painel", Some("pain"), &agora)
        .unwrap();
    assert_eq!(q2.file_path, "Meu Painel.md");
    assert_eq!(q2.key.as_deref(), Some("PAIN"));
}

#[test]
fn criar_quadro_com_colunas_personalizadas_marca_conclusao_e_valida() {
    use ai_ecosystem_kanban::colunas::ColunaNova;

    let dir = tempfile::tempdir().unwrap();
    let servico = servico_em(dir.path());
    let agora = agora_fixa();
    let coluna = |nome: &str, concluida: bool| ColunaNova {
        nome: nome.to_string(),
        concluida,
    };

    let colunas = vec![
        coluna("  A fazer ", false),
        coluna("Revisão", false),
        coluna("Entregue", true),
        coluna("Cancelado", true),
    ];
    let q = servico
        .criar_quadro_com_colunas("Projetos", "Painel X", Some("pxx"), Some(&colunas), &agora)
        .unwrap();
    let nomes: Vec<&str> = q.columns.iter().map(|c| c.name.as_str()).collect();
    assert_eq!(nomes, vec!["A fazer", "Revisão", "Entregue", "Cancelado"]);
    assert_eq!(
        q.columns.iter().map(|c| c.done).collect::<Vec<_>>(),
        vec![None, None, Some(true), Some(true)]
    );
    assert_eq!(q.key.as_deref(), Some("PXX"));
    assert_eq!(
        q.settings_block
            .as_ref()
            .and_then(|sb| sb.get("list-collapse")),
        Some(&json!([false, false, false, false]))
    );
    // Relê do disco: a marca de conclusão foi gravada no frontmatter.
    let relido = servico.obter_quadro("Projetos/Painel X.md").unwrap();
    assert_eq!(
        relido.columns.iter().map(|c| c.done).collect::<Vec<_>>(),
        vec![None, None, Some(true), Some(true)]
    );

    // Lista vazia, nome vazio, repetido (sem diferenciar maiúsculas) e reservado são recusados.
    for ruins in [
        vec![],
        vec![coluna("  ", false)],
        vec![coluna("Feito", false), coluna("feito", true)],
        vec![coluna("arquivados", false)],
    ] {
        let erro = servico
            .criar_quadro_com_colunas("Projetos", "Painel Y", Some("PYY"), Some(&ruins), &agora)
            .unwrap_err();
        assert!(matches!(erro, ErroKanban::Mensagem(_)), "{erro:?}");
    }
    assert!(!dir.path().join("Projetos/Painel Y.md").exists());

    // A chave de outro quadro continua bloqueando a criação.
    let conflito = servico
        .criar_quadro_com_colunas("Projetos", "Painel Z", Some("PXX"), Some(&colunas), &agora)
        .unwrap_err();
    assert!(matches!(conflito, ErroKanban::ConflitoDeChave(_)));
    assert!(!dir.path().join("Projetos/Painel Z.md").exists());
}
