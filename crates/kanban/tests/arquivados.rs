//! AIE-94: tickets arquivados vivem só na nota; o quadro não guarda `## Arquivados`.

use std::fs;
use std::path::Path;
use std::sync::Arc;

use ai_ecosystem_kanban::cofre::CofreNotas;
use ai_ecosystem_kanban::configuracao::ConfiguracaoKanban;
use ai_ecosystem_kanban::quadro::analisar_quadro;
use ai_ecosystem_kanban::servico::{OpcoesNovoTicket, ServicoKanban};
use ai_ecosystem_kanban::ticket::{analisar_ticket, Agora};

const QUADRO: &str = "Projetos/Quadro.md";

fn agora(iso: &str) -> Agora {
    Agora::fixa(iso, 1_763_208_000_000, "15/11/2026, 09:00:00")
}

fn agora_fixa() -> Agora {
    agora("2026-11-15T12:00:00.000Z")
}

fn escrever(raiz: &Path, rel: &str, conteudo: &str) {
    let destino = raiz.join(rel.replace('/', std::path::MAIN_SEPARATOR_STR));
    if let Some(pai) = destino.parent() {
        fs::create_dir_all(pai).unwrap();
    }
    fs::write(destino, conteudo).unwrap();
}

fn ler(raiz: &Path, rel: &str) -> String {
    fs::read_to_string(raiz.join(rel.replace('/', std::path::MAIN_SEPARATOR_STR))).unwrap()
}

fn servico_em(raiz: &Path) -> ServicoKanban {
    ServicoKanban::novo(
        Arc::new(CofreNotas::abrir(raiz.to_path_buf())),
        ConfiguracaoKanban::default(),
    )
}

/// Quadro no formato antigo: seção `## Arquivados` com quatro entradas de tipos diferentes.
const QUADRO_ANTIGO: &str = "---\nkanban-plugin: board\nkanban-key: QD\n---\n\n## Backlog\n\n- [ ] [[QD-3 Ativo|Ativo]]\n\n## Concluído\n\n***\n\n## Arquivados\n\n- [ ] [[QD-1 Velho|Velho]] (coluna: Concluído)\n- [x] Card simples feito (coluna: Backlog)\n\tdetalhe do card simples\n- [ ] [[QD-2 Sem nota|Sem nota]] (coluna: Backlog)\n- [ ] Card sem origem\n\n%% kanban:settings\n```\n{\"kanban-plugin\":\"board\",\"board-key\":\"QD\",\"card-counter\":3}\n```\n%%\n";

fn montar_quadro_antigo(raiz: &Path) {
    escrever(raiz, QUADRO, QUADRO_ANTIGO);
    escrever(
        raiz,
        "Projetos/Quadro - Cards/QD-1 Velho.md",
        "---\nstatus: Concluído\nkey: QD-1\narquivado: true\n---\n\n## Descrição\nCorpo do velho\n",
    );
    escrever(
        raiz,
        "Projetos/Quadro - Cards/QD-3 Ativo.md",
        "---\nstatus: Backlog\n---\n\n## Descrição\nAtivo\n",
    );
}

fn arquivos_bak(raiz: &Path) -> Vec<String> {
    fs::read_dir(raiz.join("Projetos"))
        .unwrap()
        .flatten()
        .map(|e| e.file_name().to_string_lossy().into_owned())
        .filter(|n| n.ends_with(".bak"))
        .collect()
}

#[test]
fn migracao_leva_cada_arquivado_para_a_nota_e_limpa_o_quadro() {
    let dir = tempfile::tempdir().unwrap();
    montar_quadro_antigo(dir.path());
    let servico = servico_em(dir.path());
    let a = agora_fixa();

    let resultado = servico.migrar_arquivados_do_quadro(QUADRO, &a).unwrap();
    assert_eq!(resultado.migrados, 4);
    assert_eq!(resultado.notas_criadas, 3);

    // Cópia do .md original ao lado, com extensão .bak (não vira outro quadro).
    let copia = resultado.copia.expect("deve gravar a cópia");
    assert!(copia.ends_with(".bak"));
    assert_eq!(ler(dir.path(), &copia), QUADRO_ANTIGO);

    // O quadro perde a seção, mas mantém os cards ativos e as configurações.
    let texto = ler(dir.path(), QUADRO);
    assert!(!texto.contains("Arquivados"));
    assert!(!texto.contains("QD-1 Velho"));
    assert!(texto.contains("[[QD-3 Ativo|Ativo]]"));
    assert!(texto.contains("\"card-counter\":3"));
    let quadro = analisar_quadro(&texto, QUADRO);
    assert!(quadro.archived.is_empty());
    assert_eq!(quadro.columns.len(), 2);
    assert_eq!(quadro.columns[0].cards.len(), 1);

    // Os quatro aparecem como arquivados, vindos das notas.
    let lista = servico.listar_arquivados(QUADRO, &a).unwrap();
    assert_eq!(lista.len(), 4);
    let por_titulo = |t: &str| {
        lista
            .iter()
            .find(|c| c.title == t)
            .unwrap_or_else(|| panic!("sem arquivado {t}"))
    };
    let velho = por_titulo("Velho");
    assert_eq!(velho.archived_from.as_deref(), Some("Concluído"));
    assert_eq!(
        velho.ticket_data.as_ref().unwrap().description,
        "Corpo do velho"
    );
    assert_eq!(velho.key.as_deref(), Some("QD-1"));

    let simples = por_titulo("Card simples feito");
    assert_eq!(simples.archived_from.as_deref(), Some("Backlog"));
    let t = simples.ticket_data.as_ref().unwrap();
    assert_eq!(t.archived, Some(true));
    assert_eq!(t.description, "detalhe do card simples");
    assert_eq!(t.dates.as_ref().and_then(|d| d.completed), Some(true));
    assert!(t.file_path.starts_with("Projetos/Quadro - Cards/"));

    let sem_nota = por_titulo("Sem nota");
    assert_eq!(sem_nota.archived_from.as_deref(), Some("Backlog"));
    // O link sem nota ganhou a nota no lugar apontado pelo link.
    assert!(dir
        .path()
        .join("Projetos")
        .join("Quadro - Cards")
        .join("QD-2 Sem nota.md")
        .exists());

    let sem_origem = por_titulo("Card sem origem");
    assert_eq!(sem_origem.archived_from, None);
}

#[test]
fn migracao_e_idempotente_e_nao_mexe_em_quadro_sem_secao() {
    let dir = tempfile::tempdir().unwrap();
    montar_quadro_antigo(dir.path());
    let servico = servico_em(dir.path());
    let a = agora_fixa();

    servico.migrar_arquivados_do_quadro(QUADRO, &a).unwrap();
    let depois = ler(dir.path(), QUADRO);
    let copias = arquivos_bak(dir.path()).len();
    assert_eq!(copias, 1);

    let segunda = servico.migrar_arquivados_do_quadro(QUADRO, &a).unwrap();
    assert_eq!(segunda.migrados, 0);
    assert_eq!(segunda.copia, None);
    assert_eq!(ler(dir.path(), QUADRO), depois);
    assert_eq!(arquivos_bak(dir.path()).len(), copias);
    assert_eq!(servico.listar_arquivados(QUADRO, &a).unwrap().len(), 4);
}

#[test]
fn quadro_sem_secao_arquivados_continua_legivel_e_sem_copia() {
    let dir = tempfile::tempdir().unwrap();
    escrever(
        dir.path(),
        QUADRO,
        "---\nkanban-plugin: board\n---\n\n## Backlog\n\n- [ ] um\n",
    );
    let servico = servico_em(dir.path());
    let a = agora_fixa();

    let r = servico.migrar_arquivados_do_quadro(QUADRO, &a).unwrap();
    assert_eq!(r.migrados, 0);
    assert!(arquivos_bak(dir.path()).is_empty());
    assert!(servico.listar_arquivados(QUADRO, &a).unwrap().is_empty());
    let quadro = servico.obter_quadro_com_agora(QUADRO, &a).unwrap();
    assert_eq!(quadro.columns[0].cards.len(), 1);
}

#[test]
fn obter_quadro_nao_devolve_arquivados() {
    let dir = tempfile::tempdir().unwrap();
    montar_quadro_antigo(dir.path());
    let servico = servico_em(dir.path());
    let quadro = servico
        .obter_quadro_com_agora(QUADRO, &agora_fixa())
        .unwrap();
    assert!(quadro.archived.is_empty());
    // Sem migrar, a leitura do quadro não perde o que está na seção: a lista ainda traz os tickets
    // (os cards simples só aparecem depois da migração, que cria a nota deles).
    assert_eq!(
        servico
            .listar_arquivados(QUADRO, &agora_fixa())
            .unwrap()
            .len(),
        2
    );
    assert!(ler(dir.path(), QUADRO).contains("## Arquivados"));
}

#[test]
fn restaurar_migrado_volta_para_a_coluna_de_origem() {
    let dir = tempfile::tempdir().unwrap();
    montar_quadro_antigo(dir.path());
    let servico = servico_em(dir.path());
    let a = agora_fixa();

    // Restaurar já migra o que sobrou na seção.
    let r = servico
        .restaurar_ticket(QUADRO, "Projetos/Quadro - Cards/QD-1 Velho.md", "", &a)
        .unwrap();
    assert_eq!(r.column, "Concluído");
    assert!(!r.fallback);
    let texto = ler(dir.path(), QUADRO);
    assert!(!texto.contains("Arquivados"));
    let quadro = analisar_quadro(&texto, QUADRO);
    let concluido = quadro
        .columns
        .iter()
        .find(|c| c.name == "Concluído")
        .unwrap();
    assert_eq!(concluido.cards.len(), 1);
    assert_eq!(concluido.cards[0].note_path.as_deref(), Some("QD-1 Velho"));
    let nota = analisar_ticket(
        &ler(dir.path(), "Projetos/Quadro - Cards/QD-1 Velho.md"),
        "Projetos/Quadro - Cards/QD-1 Velho.md",
        &a,
    );
    assert_eq!(nota.archived, None);
    assert_eq!(nota.archived_from, None);
    assert_eq!(nota.archived_at, None);
    assert_eq!(nota.status, "Concluído");

    // Card simples migrado volta para Backlog; o sem origem cai na primeira coluna.
    let lista = servico.listar_arquivados(QUADRO, &a).unwrap();
    assert_eq!(lista.len(), 3);
    for card in &lista {
        let caminho = card.ticket_data.as_ref().unwrap().file_path.clone();
        let r = servico.restaurar_ticket(QUADRO, &caminho, "", &a).unwrap();
        // O sem origem cai na primeira coluna (sem aviso de coluna apagada).
        assert_eq!(r.column, "Backlog");
        assert!(!r.fallback);
    }
    assert!(servico.listar_arquivados(QUADRO, &a).unwrap().is_empty());
    let q = servico.obter_quadro_com_agora(QUADRO, &a).unwrap();
    assert_eq!(q.columns[0].cards.len(), 4);
}

#[test]
fn arquivar_grava_na_nota_lista_do_mais_antigo_ao_mais_novo_e_restaura() {
    let dir = tempfile::tempdir().unwrap();
    escrever(
        dir.path(),
        QUADRO,
        "---\nkanban-plugin: board\nkanban-key: QD\n---\n\n## Backlog\n\n## Concluído\n",
    );
    let servico = servico_em(dir.path());
    let t1 = agora("2026-11-15T10:00:00.000Z");
    let t2 = agora("2026-11-15T11:00:00.000Z");

    let primeiro = servico
        .criar_ticket(
            QUADRO,
            "Concluído",
            "Primeiro",
            OpcoesNovoTicket::default(),
            "",
            &t1,
        )
        .unwrap()
        .ticket;
    let segundo = servico
        .criar_ticket(
            QUADRO,
            "Concluído",
            "Segundo",
            OpcoesNovoTicket::default(),
            "",
            &t1,
        )
        .unwrap()
        .ticket;

    // Arquiva fora de ordem: o segundo antes do primeiro.
    servico
        .arquivar_ticket(QUADRO, &segundo.file_path, "", &t1)
        .unwrap();
    servico
        .arquivar_ticket(QUADRO, &primeiro.file_path, "", &t2)
        .unwrap();

    let texto = ler(dir.path(), QUADRO);
    assert!(!texto.contains("Arquivados"));
    assert!(!texto.contains("Primeiro"));
    assert!(!texto.contains("Segundo"));

    let nota = ler(dir.path(), &primeiro.file_path);
    assert!(nota.contains("arquivado: true"));
    assert!(nota.contains("arquivado_coluna: Concluído"));
    assert!(
        nota.contains("arquivado_em: '2026-11-15T11:00:00.000Z'")
            || nota.contains("arquivado_em: 2026-11-15T11:00:00.000Z")
    );

    let lista = servico.listar_arquivados(QUADRO, &t2).unwrap();
    let titulos: Vec<&str> = lista.iter().map(|c| c.title.as_str()).collect();
    assert_eq!(titulos, vec!["Segundo", "Primeiro"]);
    assert_eq!(lista[0].archived_from.as_deref(), Some("Concluído"));

    let r = servico
        .restaurar_ticket(QUADRO, &segundo.file_path, "", &t2)
        .unwrap();
    assert_eq!(r.column, "Concluído");
    let q = servico.obter_quadro_com_agora(QUADRO, &t2).unwrap();
    assert_eq!(q.columns[1].cards.len(), 1);
    assert_eq!(q.columns[1].cards[0].title, "Segundo");
    assert_eq!(servico.listar_arquivados(QUADRO, &t2).unwrap().len(), 1);
}

#[test]
fn mover_e_editar_cards_nao_leem_nem_regravam_arquivados() {
    let dir = tempfile::tempdir().unwrap();
    escrever(
        dir.path(),
        QUADRO,
        "---\nkanban-plugin: board\nkanban-key: QD\n---\n\n## Backlog\n\n## Concluído\n",
    );
    let servico = servico_em(dir.path());
    let a = agora_fixa();
    let ativo = servico
        .criar_ticket(
            QUADRO,
            "Backlog",
            "Ativo",
            OpcoesNovoTicket::default(),
            "",
            &a,
        )
        .unwrap()
        .ticket;
    for i in 0..30 {
        let t = servico
            .criar_ticket(
                QUADRO,
                "Concluído",
                &format!("Antigo {i}"),
                OpcoesNovoTicket::default(),
                "",
                &a,
            )
            .unwrap()
            .ticket;
        servico
            .arquivar_ticket(QUADRO, &t.file_path, "", &a)
            .unwrap();
    }

    // Deixa uma nota arquivada ilegível: se o quadro a lesse, a leitura falharia ou a nota mudaria.
    let nota_arquivada = "Projetos/Quadro - Cards/QD-2 Antigo 0.md";
    let antes = ler(dir.path(), nota_arquivada);

    let q = servico
        .mover_card_para(
            QUADRO,
            &format!("ticket_{}", ativo.file_title),
            "Concluído",
            0,
            "",
            &a,
        )
        .unwrap();
    assert_eq!(q.columns[1].cards.len(), 1);
    assert!(q.archived.is_empty());
    assert_eq!(ler(dir.path(), nota_arquivada), antes);
    // O quadro continua magro: só o card ativo (mais configurações), nada dos 30 arquivados.
    let texto = ler(dir.path(), QUADRO);
    assert!(!texto.contains("Antigo"));
    assert_eq!(servico.listar_arquivados(QUADRO, &a).unwrap().len(), 30);
}

#[test]
fn restaurar_ticket_que_nao_esta_arquivado_falha() {
    let dir = tempfile::tempdir().unwrap();
    montar_quadro_antigo(dir.path());
    let servico = servico_em(dir.path());
    let erro = servico
        .restaurar_ticket(
            QUADRO,
            "Projetos/Quadro - Cards/QD-3 Ativo.md",
            "",
            &agora_fixa(),
        )
        .unwrap_err();
    assert_eq!(
        erro.to_string(),
        "O ticket \"QD-3 Ativo\" não está arquivado neste quadro."
    );
}
