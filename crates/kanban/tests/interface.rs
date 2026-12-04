use std::fs;
use std::path::Path;
use std::sync::Arc;

use ai_ecosystem_kanban::cofre::CofreNotas;
use ai_ecosystem_kanban::configuracao::ConfiguracaoKanban;
use ai_ecosystem_kanban::servico::{AlteracoesTicket, OpcoesNovoTicket, ServicoKanban};
use ai_ecosystem_kanban::ticket::Agora;
use ai_ecosystem_kanban::tipos::Quadro;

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

fn titulos_da_coluna(quadro: &Quadro, coluna: &str) -> Vec<String> {
    quadro
        .columns
        .iter()
        .find(|c| c.name == coluna)
        .map(|c| c.cards.iter().map(|card| card.title.clone()).collect())
        .unwrap_or_default()
}

fn id_do_card(quadro: &Quadro, titulo: &str) -> String {
    quadro
        .columns
        .iter()
        .flat_map(|c| c.cards.iter())
        .find(|c| c.title == titulo)
        .map(|c| c.id.clone())
        .unwrap()
}

fn bytes_do_quadro(raiz: &Path) -> Vec<u8> {
    fs::read(raiz.join("Projetos").join("Quadro.md")).unwrap()
}

#[test]
fn mover_card_simples_entre_colunas() {
    let dir = tempfile::tempdir().unwrap();
    escrever_arquivo(
        dir.path(),
        CAMINHO_QUADRO,
        "---\nkanban-plugin: board\n---\n\n## A Fazer\n\n- [ ] um\n- [ ] dois\n\n## Feito\n\n- [ ] tres\n",
    );
    let servico = servico_em(dir.path());
    let quadro = servico.obter_quadro(CAMINHO_QUADRO).unwrap();
    let id = id_do_card(&quadro, "um");

    let movido = servico
        .mover_card_para(CAMINHO_QUADRO, &id, "feito", 1, "", &agora_fixa())
        .unwrap();

    assert_eq!(titulos_da_coluna(&movido, "A Fazer"), vec!["dois"]);
    assert_eq!(titulos_da_coluna(&movido, "Feito"), vec!["tres", "um"]);

    let relido = servico.obter_quadro(CAMINHO_QUADRO).unwrap();
    assert_eq!(titulos_da_coluna(&relido, "Feito"), vec!["tres", "um"]);
}

#[test]
fn mover_ticket_entre_colunas_atualiza_o_status_da_nota() {
    let dir = tempfile::tempdir().unwrap();
    escrever_arquivo(
        dir.path(),
        CAMINHO_QUADRO,
        "---\nkanban-plugin: board\n---\n\n## A Fazer\n\n## Feito\n\n- [ ] antigo\n",
    );
    let servico = servico_em(dir.path());
    let criado = servico
        .criar_ticket(
            CAMINHO_QUADRO,
            "A Fazer",
            "Primeiro ticket",
            OpcoesNovoTicket::default(),
            "",
            &agora_fixa(),
        )
        .unwrap();
    let id = criado
        .quadro
        .columns
        .iter()
        .flat_map(|c| c.cards.iter())
        .find(|c| c.is_ticket)
        .map(|c| c.id.clone())
        .unwrap();

    let movido = servico
        .mover_card_para(CAMINHO_QUADRO, &id, "Feito", 0, "", &agora_fixa())
        .unwrap();

    let feito = movido.columns.iter().find(|c| c.name == "Feito").unwrap();
    assert_eq!(feito.cards.len(), 2);
    assert_eq!(feito.cards[0].id, id);
    let a_fazer = movido.columns.iter().find(|c| c.name == "A Fazer").unwrap();
    assert!(a_fazer.cards.is_empty());

    let ticket = servico
        .obter_ticket(&criado.ticket.file_path, CAMINHO_QUADRO)
        .unwrap()
        .unwrap();
    assert_eq!(ticket.status, "Feito");
    assert!(ticket
        .activity
        .iter()
        .any(|a| a.action.contains("moveu de")));
}

#[test]
fn mover_card_na_mesma_coluna_reordena() {
    let dir = tempfile::tempdir().unwrap();
    escrever_arquivo(
        dir.path(),
        CAMINHO_QUADRO,
        "---\nkanban-plugin: board\n---\n\n## Lista\n\n- [ ] c0\n- [ ] c1\n- [ ] c2\n",
    );
    let servico = servico_em(dir.path());
    let quadro = servico.obter_quadro(CAMINHO_QUADRO).unwrap();
    let id = id_do_card(&quadro, "c0");

    let movido = servico
        .mover_card_para(CAMINHO_QUADRO, &id, "Lista", 2, "", &agora_fixa())
        .unwrap();

    assert_eq!(titulos_da_coluna(&movido, "Lista"), vec!["c1", "c2", "c0"]);
}

#[test]
fn mover_card_inexistente_da_erro_e_nao_grava() {
    let dir = tempfile::tempdir().unwrap();
    escrever_arquivo(
        dir.path(),
        CAMINHO_QUADRO,
        "---\nkanban-plugin: board\n---\n\n## A Fazer\n\n- [ ] um\n\n## Feito\n",
    );
    let servico = servico_em(dir.path());
    let antes = bytes_do_quadro(dir.path());

    let erro = servico
        .mover_card_para(
            CAMINHO_QUADRO,
            "legacy_nao_existe",
            "Feito",
            0,
            "",
            &agora_fixa(),
        )
        .unwrap_err();

    assert_eq!(
        erro.to_string(),
        "O card não está mais neste quadro. Recarregue o quadro."
    );
    assert_eq!(bytes_do_quadro(dir.path()), antes);
}

#[test]
fn mover_para_coluna_inexistente_da_erro_e_nao_grava() {
    let dir = tempfile::tempdir().unwrap();
    escrever_arquivo(
        dir.path(),
        CAMINHO_QUADRO,
        "---\nkanban-plugin: board\n---\n\n## A Fazer\n\n- [ ] um\n\n## Feito\n",
    );
    let servico = servico_em(dir.path());
    let quadro = servico.obter_quadro(CAMINHO_QUADRO).unwrap();
    let id = id_do_card(&quadro, "um");
    let antes = bytes_do_quadro(dir.path());

    let erro = servico
        .mover_card_para(CAMINHO_QUADRO, &id, "Revisão", 0, "", &agora_fixa())
        .unwrap_err();

    assert_eq!(
        erro.to_string(),
        "A coluna \"Revisão\" não existe no quadro."
    );
    assert_eq!(bytes_do_quadro(dir.path()), antes);
}

const BASE: &str = "---\nkanban-plugin: board\n---\n\n## A Fazer\n\n- [ ] um\n- [ ] dois\n\n## Feito\n\n- [ ] tres\n";

fn quadro_base(dir: &Path) -> ServicoKanban {
    escrever_arquivo(dir, CAMINHO_QUADRO, BASE);
    servico_em(dir)
}

#[test]
fn arquivar_e_restaurar_card_volta_para_a_coluna_de_origem() {
    let dir = tempfile::tempdir().unwrap();
    let servico = quadro_base(dir.path());
    let id = id_do_card(&servico.obter_quadro(CAMINHO_QUADRO).unwrap(), "um");

    let q = servico
        .arquivar_card_do_quadro(CAMINHO_QUADRO, &id, &agora_fixa())
        .unwrap();
    assert_eq!(titulos_da_coluna(&q, "A Fazer"), vec!["dois"]);
    // AIE-94: o quadro não guarda mais a seção Arquivados; o card simples virou nota arquivada.
    assert!(q.archived.is_empty());
    let texto = fs::read_to_string(dir.path().join("Projetos").join("Quadro.md")).unwrap();
    assert!(!texto.contains("Arquivados"));
    let arquivados = servico
        .listar_arquivados(CAMINHO_QUADRO, &agora_fixa())
        .unwrap();
    assert_eq!(arquivados.len(), 1);
    assert_eq!(arquivados[0].archived_from.as_deref(), Some("A Fazer"));
    assert_eq!(arquivados[0].title, "um");

    let q = servico
        .restaurar_card_do_quadro(CAMINHO_QUADRO, 0, &agora_fixa())
        .unwrap();
    assert!(q.archived.is_empty());
    assert!(titulos_da_coluna(&q, "A Fazer").contains(&"um".to_string()));
    assert!(servico
        .listar_arquivados(CAMINHO_QUADRO, &agora_fixa())
        .unwrap()
        .is_empty());
}

#[test]
fn excluir_card_tira_so_o_card() {
    let dir = tempfile::tempdir().unwrap();
    let servico = quadro_base(dir.path());
    let id = id_do_card(&servico.obter_quadro(CAMINHO_QUADRO).unwrap(), "tres");
    let q = servico
        .excluir_card_do_quadro(CAMINHO_QUADRO, "Feito", &id)
        .unwrap();
    assert!(titulos_da_coluna(&q, "Feito").is_empty());
    assert_eq!(titulos_da_coluna(&q, "A Fazer"), vec!["um", "dois"]);
    assert!(servico
        .excluir_card_do_quadro(CAMINHO_QUADRO, "Feito", &id)
        .is_err());
}

#[test]
fn excluir_card_arquivado_tira_da_lista_sem_apagar_a_nota() {
    let dir = tempfile::tempdir().unwrap();
    let servico = quadro_base(dir.path());
    let id = id_do_card(&servico.obter_quadro(CAMINHO_QUADRO).unwrap(), "um");
    servico
        .arquivar_card_do_quadro(CAMINHO_QUADRO, &id, &agora_fixa())
        .unwrap();
    let nota = servico
        .listar_arquivados(CAMINHO_QUADRO, &agora_fixa())
        .unwrap()[0]
        .ticket_data
        .clone()
        .unwrap()
        .file_path;
    let q = servico
        .excluir_card_arquivado(CAMINHO_QUADRO, &nota, "", &agora_fixa())
        .unwrap();
    assert!(q.archived.is_empty());
    assert!(!titulos_da_coluna(&q, "A Fazer").contains(&"um".to_string()));
    assert!(dir.path().join(&nota).exists());
    assert!(servico
        .listar_arquivados(CAMINHO_QUADRO, &agora_fixa())
        .unwrap()
        .is_empty());
}

#[test]
fn colunas_adicionar_renomear_concluir_mover_e_excluir() {
    let dir = tempfile::tempdir().unwrap();
    let servico = quadro_base(dir.path());
    let a = agora_fixa();

    let q = servico.criar_coluna(CAMINHO_QUADRO, "Revisão", &a).unwrap();
    assert_eq!(q.columns.len(), 3);
    assert!(servico.criar_coluna(CAMINHO_QUADRO, "revisão", &a).is_err());

    let q = servico
        .renomear_coluna_do_quadro(CAMINHO_QUADRO, "Revisão", "Em revisão", "", &a)
        .unwrap();
    assert_eq!(q.columns[2].name, "Em revisão");
    assert!(servico
        .renomear_coluna_do_quadro(CAMINHO_QUADRO, "Em revisão", "Feito", "", &a)
        .is_err());

    let q = servico
        .definir_coluna_concluida_no_quadro(CAMINHO_QUADRO, "Feito", true, &a)
        .unwrap();
    assert_eq!(q.columns[1].done, Some(true));
    let q = servico
        .definir_coluna_concluida_no_quadro(CAMINHO_QUADRO, "Feito", false, &a)
        .unwrap();
    assert_eq!(q.columns[1].done, None);

    let q = servico
        .mover_coluna_do_quadro(CAMINHO_QUADRO, "Em revisão", 0)
        .unwrap();
    assert_eq!(q.columns[0].name, "Em revisão");

    // Comportamento do plugin (deleteColumn): permite excluir mesmo quando a coluna tem cards.
    let q = servico
        .excluir_coluna_do_quadro(CAMINHO_QUADRO, "Feito", &a)
        .unwrap();
    assert_eq!(q.columns.len(), 2);
    assert!(!q.columns.iter().any(|c| c.name == "Feito"));

    let q = servico
        .excluir_coluna_do_quadro(CAMINHO_QUADRO, "Em revisão", &a)
        .unwrap();
    assert_eq!(q.columns.len(), 1);
}

#[test]
fn criar_quadro_novo_nao_sobrescreve_existente() {
    let dir = tempfile::tempdir().unwrap();
    let servico = quadro_base(dir.path());
    let a = agora_fixa();

    let q = servico
        .criar_quadro("Projetos/Novo", "Meu quadro", None, &a)
        .unwrap();
    assert_eq!(q.file_path, "Projetos/Novo/Meu quadro.md");
    assert_eq!(q.columns.len(), 3);
    assert_eq!(q.columns[0].name, "Backlog");
    assert_eq!(q.columns[1].name, "Em Andamento");
    assert_eq!(q.columns[2].name, "Concluído");
    assert_eq!(q.key.as_deref(), Some("MEU"));
    assert!(servico
        .listar_quadros()
        .iter()
        .any(|r| r.file_path == q.file_path));

    let antes = bytes_do_quadro(dir.path());
    assert!(servico
        .criar_quadro("Projetos", "Quadro", None, &a)
        .is_err());
    assert_eq!(bytes_do_quadro(dir.path()), antes);
    assert!(servico.criar_quadro("", "  ", None, &a).is_err());
    assert!(servico.criar_quadro("../fora", "x", None, &a).is_err());
}

#[test]
fn arquivar_e_restaurar_ticket_sincroniza_nota_do_ticket() {
    let dir = tempfile::tempdir().unwrap();
    let servico = quadro_base(dir.path());
    let a = agora_fixa();
    let criado = servico
        .criar_ticket(
            CAMINHO_QUADRO,
            "A Fazer",
            "Ticket arquivável",
            OpcoesNovoTicket::default(),
            "",
            &a,
        )
        .unwrap();
    let id = format!("ticket_{}", criado.ticket.file_title);

    let q = servico
        .arquivar_card_do_quadro(CAMINHO_QUADRO, &id, &a)
        .unwrap();
    assert!(q.archived.is_empty());
    assert_eq!(
        servico.listar_arquivados(CAMINHO_QUADRO, &a).unwrap().len(),
        1
    );
    let tk_arq = servico
        .obter_ticket(&criado.ticket.file_path, CAMINHO_QUADRO)
        .unwrap()
        .unwrap();
    assert_eq!(tk_arq.archived, Some(true));
    assert_eq!(tk_arq.archived_from.as_deref(), Some("A Fazer"));
    assert_eq!(tk_arq.archived_at.as_deref(), Some(a.iso.as_str()));

    let q_rest = servico
        .restaurar_card_do_quadro(CAMINHO_QUADRO, 0, &a)
        .unwrap();
    assert!(q_rest.archived.is_empty());
    let tk_rest = servico
        .obter_ticket(&criado.ticket.file_path, CAMINHO_QUADRO)
        .unwrap()
        .unwrap();
    assert_ne!(tk_rest.archived, Some(true));
    assert_eq!(tk_rest.status, "A Fazer");
}

#[test]
fn concluir_card_ticket_e_simples_e_editar_titulo_na_gaveta() {
    let dir = tempfile::tempdir().unwrap();
    let servico = quadro_base(dir.path());
    let a = agora_fixa();

    let id_simples = id_do_card(&servico.obter_quadro(CAMINHO_QUADRO).unwrap(), "um");
    let q = servico
        .definir_conclusao_do_card(CAMINHO_QUADRO, &id_simples, true, "", &a)
        .unwrap();
    let card_um = q
        .columns
        .iter()
        .flat_map(|c| c.cards.iter())
        .find(|c| c.title == "um")
        .unwrap();
    assert!(card_um.raw_text.starts_with("- [x] "));

    let criado = servico
        .criar_ticket(
            CAMINHO_QUADRO,
            "A Fazer",
            "Título original",
            OpcoesNovoTicket::default(),
            "",
            &a,
        )
        .unwrap();
    let id_ticket = format!("ticket_{}", criado.ticket.file_title);
    let q = servico
        .definir_conclusao_do_card(CAMINHO_QUADRO, &id_ticket, true, "", &a)
        .unwrap();
    let tk_card = q
        .columns
        .iter()
        .flat_map(|c| c.cards.iter())
        .find(|c| c.id == id_ticket)
        .unwrap();
    assert_eq!(
        tk_card
            .ticket_data
            .as_ref()
            .and_then(|t| t.dates.as_ref())
            .and_then(|d| d.completed),
        Some(true)
    );

    let atualizado = servico
        .editar_ticket(
            &criado.ticket.file_path,
            CAMINHO_QUADRO,
            AlteracoesTicket {
                title: Some("Título renomeado".to_string()),
                labels: Some(vec!["alta".to_string()]),
                members: Some(vec!["Alice".to_string()]),
                ..Default::default()
            },
            "",
            &a,
        )
        .unwrap();
    assert_eq!(atualizado.title.as_deref(), Some("Título renomeado"));
    assert_eq!(atualizado.labels, vec!["alta"]);
    assert_eq!(atualizado.members, vec!["Alice"]);

    let q_relido = servico.obter_quadro(CAMINHO_QUADRO).unwrap();
    let card_renomeado = q_relido
        .columns
        .iter()
        .flat_map(|c| c.cards.iter())
        .find(|c| c.id == id_ticket)
        .unwrap();
    assert_eq!(card_renomeado.title, "Título renomeado");
}
