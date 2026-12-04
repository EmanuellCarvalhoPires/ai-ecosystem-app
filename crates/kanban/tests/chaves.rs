use std::collections::BTreeMap;
use std::fs;
use std::path::Path;
use std::sync::Arc;

use ai_ecosystem_kanban::chaves::{
    derivar_chave_do_quadro, mensagem_formato_da_chave, normalizar_chave, rotulo_do_quadro,
    verificar_formato_da_chave, ErroConflitoDeChave, FormatoChaveQuadro, MotivoFormatoChave,
};
use ai_ecosystem_kanban::cofre::CofreNotas;
use ai_ecosystem_kanban::configuracao::ConfiguracaoKanban;
use ai_ecosystem_kanban::servico::{ErroKanban, OpcoesNovoTicket, ServicoKanban};
use ai_ecosystem_kanban::ticket::Agora;

const QUADRO_VAZIO: &str = "---\nkanban-plugin: board\n---\n\n## Backlog\n";

fn quadro_com_chave(chave: &str) -> String {
    format!("---\nkanban-plugin: board\nkanban-key: {chave}\n---\n\n## Backlog\n")
}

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
fn chave_derivada_do_titulo() {
    assert_eq!(derivar_chave_do_quadro("Meus Cards"), "MEU");
    assert_eq!(derivar_chave_do_quadro("Board1"), "BOAR");
    assert_eq!(derivar_chave_do_quadro("2024"), "KB");
    assert_eq!(derivar_chave_do_quadro("Q5Z Projeto"), "QZ");
}

#[test]
fn chave_em_conflito_recusa_criar_ticket() {
    let dir = tempfile::tempdir().unwrap();
    escrever_arquivo(dir.path(), "Projetos/Alpha.md", &quadro_com_chave("PROJ"));
    escrever_arquivo(dir.path(), "Projetos/Beta.md", &quadro_com_chave("PROJ"));

    let cofre = Arc::new(CofreNotas::abrir(dir.path().to_path_buf()));
    let servico = ServicoKanban::novo(Arc::clone(&cofre), ConfiguracaoKanban::default());

    let criado = servico
        .criar_ticket(
            "Projetos/Alpha.md",
            "Backlog",
            "Primeiro",
            OpcoesNovoTicket::default(),
            "",
            &agora_fixa(),
        )
        .unwrap();
    assert_eq!(criado.ticket.key.as_deref(), Some("PROJ-1"));

    let arquivos_antes = cofre.listar_markdown();
    let beta_antes = cofre.ler("Projetos/Beta.md").unwrap();

    let erro = servico
        .criar_ticket(
            "Projetos/Beta.md",
            "Backlog",
            "Duplicado",
            OpcoesNovoTicket::default(),
            "",
            &agora_fixa(),
        )
        .unwrap_err();

    match &erro {
        ErroKanban::ConflitoDeChave(ErroConflitoDeChave { chave, dono }) => {
            assert_eq!(chave, "PROJ");
            assert_eq!(dono, "Projetos/Alpha.md");
        }
        outro => panic!("esperava ConflitoDeChave, veio: {outro:?}"),
    }

    let msg = erro.to_string();
    assert!(msg.contains("PROJ"), "mensagem: {msg}");
    assert!(msg.contains("Alpha"), "mensagem: {msg}");
    assert_eq!(
        msg,
        "A chave \"PROJ\" já é usada pelo quadro \"Alpha\". Nenhum ticket foi criado: defina outra chave para este quadro (clique na chave no cabeçalho do quadro) antes de criar tickets."
    );
    assert_eq!(cofre.listar_markdown(), arquivos_antes);
    assert_eq!(cofre.ler("Projetos/Beta.md").unwrap(), beta_antes);
}

#[test]
fn chave_explicita_tem_prioridade_sobre_derivada() {
    let dir = tempfile::tempdir().unwrap();
    // "Alpha.md" vem antes alfabeticamente, não declara chave e só tem o ticket derivado PROJ-1...
    // não, título "Projeto A" -> chave derivada "PRO" (3 letras), com card PRO-1.
    escrever_arquivo(
        dir.path(),
        "A/Projeto A.md",
        "---\nkanban-plugin: board\n---\n\n## Backlog\n- [ ] [[PRO-1 Existente]]\n",
    );
    // "Z/Outro.md" declara explicitamente `kanban-key: PRO`, mesmo vindo depois no caminho e sem dica.
    escrever_arquivo(dir.path(), "Z/Outro.md", &quadro_com_chave("PRO"));

    let mut chaves_registradas = BTreeMap::new();
    chaves_registradas.insert("PRO".to_string(), "A/Projeto A.md".to_string());
    let config = ConfiguracaoKanban {
        chaves_registradas,
        ..ConfiguracaoKanban::default()
    };

    let cofre = Arc::new(CofreNotas::abrir(dir.path().to_path_buf()));
    let servico = ServicoKanban::novo(cofre, config);

    // Quem declara explícita ganha prioridade sobre quem só deriva (inclusive vencendo a dica antiga).
    assert_eq!(
        servico.buscar_dono_da_chave("PRO", "A/Projeto A.md"),
        Some("Z/Outro.md".to_string())
    );
    assert_eq!(servico.buscar_dono_da_chave("PRO", "Z/Outro.md"), None);

    let erro = servico
        .criar_ticket(
            "A/Projeto A.md",
            "Backlog",
            "Bloqueado",
            OpcoesNovoTicket::default(),
            "",
            &agora_fixa(),
        )
        .unwrap_err();
    assert!(erro.to_string().contains("\"Outro\""));

    let ok = servico
        .criar_ticket(
            "Z/Outro.md",
            "Backlog",
            "Permitido",
            OpcoesNovoTicket::default(),
            "",
            &agora_fixa(),
        )
        .unwrap();
    assert_eq!(ok.ticket.key.as_deref(), Some("PRO-1"));
}

#[test]
fn espelho_key_format_accepts_1_to_5_letters_and_upper_cases_them() {
    assert_eq!(
        verificar_formato_da_chave("a"),
        FormatoChaveQuadro::Valida("A".to_string())
    );
    assert_eq!(
        verificar_formato_da_chave("proj"),
        FormatoChaveQuadro::Valida("PROJ".to_string())
    );
    assert_eq!(
        verificar_formato_da_chave("  Devat "),
        FormatoChaveQuadro::Valida("DEVAT".to_string())
    );
    assert_eq!(normalizar_chave("  abc "), "ABC");
    assert_eq!(rotulo_do_quadro("Projetos/Alpha.md"), "Alpha");
}

#[test]
fn espelho_key_format_rejects_empty_longer_than_5_digits_and_symbols() {
    assert_eq!(
        verificar_formato_da_chave(""),
        FormatoChaveQuadro::Invalida(MotivoFormatoChave::Vazia)
    );
    assert_eq!(
        verificar_formato_da_chave("   "),
        FormatoChaveQuadro::Invalida(MotivoFormatoChave::Vazia)
    );
    assert_eq!(
        verificar_formato_da_chave("ABCDEF"),
        FormatoChaveQuadro::Invalida(MotivoFormatoChave::MuitoLonga)
    );
    assert_eq!(
        verificar_formato_da_chave("AB1"),
        FormatoChaveQuadro::Invalida(MotivoFormatoChave::CaracteresInvalidos)
    );
    assert_eq!(
        verificar_formato_da_chave("A-B"),
        FormatoChaveQuadro::Invalida(MotivoFormatoChave::CaracteresInvalidos)
    );
    assert_eq!(
        verificar_formato_da_chave("A B"),
        FormatoChaveQuadro::Invalida(MotivoFormatoChave::CaracteresInvalidos)
    );
    assert_eq!(
        verificar_formato_da_chave("AÇÃO"),
        FormatoChaveQuadro::Invalida(MotivoFormatoChave::CaracteresInvalidos)
    );

    assert_eq!(
        mensagem_formato_da_chave(MotivoFormatoChave::Vazia),
        "Informe uma chave."
    );
    assert_eq!(
        mensagem_formato_da_chave(MotivoFormatoChave::MuitoLonga),
        "A chave pode ter no máximo 5 letras."
    );
    assert_eq!(
        mensagem_formato_da_chave(MotivoFormatoChave::CaracteresInvalidos),
        "Use apenas letras de A a Z, sem números, espaços ou símbolos."
    );
}

#[test]
fn espelho_key_derives_letters_only_max_5_from_board_name() {
    assert_eq!(derivar_chave_do_quadro("Board1"), "BOAR");
    assert_eq!(derivar_chave_do_quadro("2024"), "KB");
    assert_eq!(derivar_chave_do_quadro("Q5Z Projeto"), "QZ");
    let tc = derivar_chave_do_quadro("Initech");
    assert!((1..=5).contains(&tc.len()));
    assert!(tc.chars().all(|c| c.is_ascii_uppercase()));
}

#[test]
fn espelho_key_blocks_board_without_key_when_derived_key_is_taken() {
    let dir = tempfile::tempdir().unwrap();
    escrever_arquivo(dir.path(), "Projetos/Alpha.md", &quadro_com_chave("BETA"));
    escrever_arquivo(dir.path(), "Projetos/Beta.md", QUADRO_VAZIO);

    let cofre = Arc::new(CofreNotas::abrir(dir.path().to_path_buf()));
    let servico = ServicoKanban::novo(cofre, ConfiguracaoKanban::default());

    let erro = servico
        .criar_ticket(
            "Projetos/Beta.md",
            "Backlog",
            "Sem chave",
            OpcoesNovoTicket::default(),
            "",
            &agora_fixa(),
        )
        .unwrap_err();
    assert!(matches!(erro, ErroKanban::ConflitoDeChave(_)));
}

#[test]
fn espelho_key_blocks_default_kb_when_owned_by_another_board() {
    let dir = tempfile::tempdir().unwrap();
    escrever_arquivo(dir.path(), "Projetos/2024.md", QUADRO_VAZIO);
    escrever_arquivo(dir.path(), "Projetos/Alpha.md", &quadro_com_chave("KB"));

    let cofre = Arc::new(CofreNotas::abrir(dir.path().to_path_buf()));
    let servico = ServicoKanban::novo(cofre, ConfiguracaoKanban::default());

    let erro = servico
        .criar_ticket(
            "Projetos/2024.md",
            "Backlog",
            "X",
            OpcoesNovoTicket::default(),
            "",
            &agora_fixa(),
        )
        .unwrap_err();
    assert!(matches!(erro, ErroKanban::ConflitoDeChave(_)));
}

#[test]
fn espelho_key_frees_key_of_deleted_board() {
    let dir = tempfile::tempdir().unwrap();
    escrever_arquivo(dir.path(), "Projetos/Alpha.md", &quadro_com_chave("PROJ"));
    escrever_arquivo(dir.path(), "Projetos/Beta.md", &quadro_com_chave("PROJ"));

    let cofre = Arc::new(CofreNotas::abrir(dir.path().to_path_buf()));
    let servico = ServicoKanban::novo(cofre, ConfiguracaoKanban::default());

    assert!(matches!(
        servico.criar_ticket(
            "Projetos/Beta.md",
            "Backlog",
            "X",
            OpcoesNovoTicket::default(),
            "",
            &agora_fixa()
        ),
        Err(ErroKanban::ConflitoDeChave(_))
    ));

    fs::remove_file(dir.path().join("Projetos").join("Alpha.md")).unwrap();

    let criado = servico
        .criar_ticket(
            "Projetos/Beta.md",
            "Backlog",
            "X",
            OpcoesNovoTicket::default(),
            "",
            &agora_fixa(),
        )
        .unwrap();
    assert_eq!(criado.ticket.key.as_deref(), Some("PROJ-1"));
}

#[test]
fn espelho_key_frees_stale_hint_when_board_no_longer_uses_it() {
    let dir = tempfile::tempdir().unwrap();
    escrever_arquivo(dir.path(), "Projetos/Alpha.md", &quadro_com_chave("PROJ"));
    escrever_arquivo(dir.path(), "Projetos/Beta.md", &quadro_com_chave("OLD"));

    let mut dicas = BTreeMap::new();
    dicas.insert("OLD".to_string(), "Projetos/Alpha.md".to_string());
    let config = ConfiguracaoKanban {
        chaves_registradas: dicas,
        ..ConfiguracaoKanban::default()
    };

    let cofre = Arc::new(CofreNotas::abrir(dir.path().to_path_buf()));
    let servico = ServicoKanban::novo(cofre, config);

    let criado = servico
        .criar_ticket(
            "Projetos/Beta.md",
            "Backlog",
            "X",
            OpcoesNovoTicket::default(),
            "",
            &agora_fixa(),
        )
        .unwrap();
    assert_eq!(criado.ticket.key.as_deref(), Some("OLD-1"));
}

#[test]
fn espelho_key_follows_board_that_was_renamed_or_moved() {
    let dir = tempfile::tempdir().unwrap();
    escrever_arquivo(dir.path(), "Projetos/Alpha.md", &quadro_com_chave("PROJ"));
    escrever_arquivo(dir.path(), "Projetos/Beta.md", &quadro_com_chave("PROJ"));

    let cofre = Arc::new(CofreNotas::abrir(dir.path().to_path_buf()));
    let servico = ServicoKanban::novo(cofre, ConfiguracaoKanban::default());

    servico
        .criar_ticket(
            "Projetos/Alpha.md",
            "Backlog",
            "Primeiro",
            OpcoesNovoTicket::default(),
            "",
            &agora_fixa(),
        )
        .unwrap();

    // Move Alpha.md para outra pasta no cofre; a varredura sem estado detecta o novo dono.
    let conteudo_alpha = fs::read_to_string(dir.path().join("Projetos").join("Alpha.md")).unwrap();
    escrever_arquivo(dir.path(), "Outra pasta/Alpha.md", &conteudo_alpha);
    fs::remove_file(dir.path().join("Projetos").join("Alpha.md")).unwrap();

    let erro = servico
        .criar_ticket(
            "Projetos/Beta.md",
            "Backlog",
            "X",
            OpcoesNovoTicket::default(),
            "",
            &agora_fixa(),
        )
        .unwrap_err();
    match erro {
        ErroKanban::ConflitoDeChave(c) => {
            assert_eq!(c.chave, "PROJ");
            assert_eq!(c.dono, "Outra pasta/Alpha.md");
        }
        outro => panic!("esperava conflito após mover Alpha, veio: {outro:?}"),
    }
}

#[test]
fn espelho_key_board_without_own_key_only_holds_derived_once_it_has_tickets() {
    let dir = tempfile::tempdir().unwrap();
    escrever_arquivo(dir.path(), "Projeto A.md", QUADRO_VAZIO);
    escrever_arquivo(
        dir.path(),
        "Projeto B.md",
        &format!("{QUADRO_VAZIO}- [ ] [[PRO-3 Existente]]\n"),
    );

    let cofre = Arc::new(CofreNotas::abrir(dir.path().to_path_buf()));
    let servico = ServicoKanban::novo(cofre, ConfiguracaoKanban::default());

    let erro = servico
        .criar_ticket(
            "Projeto A.md",
            "Backlog",
            "X",
            OpcoesNovoTicket::default(),
            "",
            &agora_fixa(),
        )
        .unwrap_err();
    match erro {
        ErroKanban::ConflitoDeChave(c) => {
            assert_eq!(c.chave, "PRO");
            assert_eq!(c.dono, "Projeto B.md");
        }
        outro => panic!("esperava conflito com Projeto B, veio: {outro:?}"),
    }

    // E o próprio Projeto B pode continuar criando tickets normalmente.
    let ok = servico
        .criar_ticket(
            "Projeto B.md",
            "Backlog",
            "Novo do B",
            OpcoesNovoTicket::default(),
            "",
            &agora_fixa(),
        )
        .unwrap();
    assert_eq!(ok.ticket.key.as_deref(), Some("PRO-4"));
}

#[test]
fn chave_desempata_entre_iguais_pela_dica_e_ordem_alfabetica() {
    let dir = tempfile::tempdir().unwrap();
    escrever_arquivo(dir.path(), "Alpha.md", &quadro_com_chave("PROJ"));
    escrever_arquivo(dir.path(), "Beta.md", &quadro_com_chave("PROJ"));

    // Sem dica: ordem alfabética escolhe Alpha.md.
    let cofre = Arc::new(CofreNotas::abrir(dir.path().to_path_buf()));
    let sem_dica = ServicoKanban::novo(Arc::clone(&cofre), ConfiguracaoKanban::default());
    assert_eq!(
        sem_dica.buscar_dono_da_chave("PROJ", "Beta.md"),
        Some("Alpha.md".to_string())
    );
    assert_eq!(sem_dica.buscar_dono_da_chave("PROJ", "Alpha.md"), None);

    // Com dica apontando Beta.md: Beta.md vence entre iguais.
    let mut dicas = BTreeMap::new();
    dicas.insert("PROJ".to_string(), "Beta.md".to_string());
    let com_dica = ServicoKanban::novo(
        cofre,
        ConfiguracaoKanban {
            chaves_registradas: dicas,
            ..ConfiguracaoKanban::default()
        },
    );
    assert_eq!(
        com_dica.buscar_dono_da_chave("PROJ", "Alpha.md"),
        Some("Beta.md".to_string())
    );
    assert_eq!(com_dica.buscar_dono_da_chave("PROJ", "Beta.md"), None);
}
