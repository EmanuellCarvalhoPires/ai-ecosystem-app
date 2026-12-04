//! AIE-56: campo "Contexto e Regras" dos tickets e nota de registro por quadro.

use std::fs;
use std::path::PathBuf;
use std::sync::Arc;
use std::time::Duration;

use ai_ecosystem_core::compartilhado::ServicosCompartilhados;
use ai_ecosystem_core::contrato::texto_do_resultado;
use ai_ecosystem_core::nativos::{ContextoModulo, FabricaModulo, ModuloNativo};
use ai_ecosystem_kanban::cofre::CofreNotas;
use ai_ecosystem_kanban::configuracao::ConfiguracaoKanban;
use ai_ecosystem_kanban::contexto_regras::{
    caminho_nota_contexto, registrar_na_nota, sanear_texto, EntradaContexto, NOME_NOTA_CONTEXTO,
};
use ai_ecosystem_kanban::edicoes::CamposTicket;
use ai_ecosystem_kanban::servico::{AlteracoesTicket, ServicoKanban};
use ai_ecosystem_kanban::ticket::{
    analisar_ticket, serializar_ticket, Agora, LEGENDA_CONTEXTO_REGRAS,
};
use ai_ecosystem_kanban::{AlcaKanban, FabricaKanban};
use serde_json::{json, Value};
use tempfile::TempDir;

const QUADRO: &str = "Projetos/Quadro.md";
const NOTA: &str = "Projetos/Contexto e Regras do projeto.md";
const TICKET_1: &str = "Projetos/Quadro - Cards/QDR-1 Primeiro ticket.md";

fn agora(dia: &str) -> Agora {
    Agora::fixa(
        &format!("2026-11-{dia}T12:00:00.000Z"),
        u128::from(dia.parse::<u32>().unwrap_or(1)),
        &format!("{dia}/11/2026, 09:00:00"),
    )
}

struct Ambiente {
    _dir: TempDir,
    cofre: PathBuf,
    servico: ServicoKanban,
}

impl Ambiente {
    fn novo() -> Self {
        let dir = TempDir::new().expect("tempdir");
        let cofre = dir.path().join("cofre");
        fs::create_dir_all(&cofre).expect("criar cofre");
        let ambiente = Self {
            servico: ServicoKanban::novo(
                Arc::new(CofreNotas::abrir(cofre.clone())),
                ConfiguracaoKanban::default(),
            ),
            _dir: dir,
            cofre,
        };
        ambiente.escrever(
            QUADRO,
            "---\nkanban-plugin: board\nkanban-key: QDR\nkanban-counter: 2\nkanban-done-columns:\n  - Feito\n---\n\n## Backlog\n\n- [ ] [[QDR-1 Primeiro ticket|Primeiro ticket]]\n\n## Em Andamento\n\n- [ ] [[QDR-2 Segundo ticket|Segundo ticket]]\n\n## Feito\n",
        );
        ambiente.escrever(
            TICKET_1,
            "---\nkey: QDR-1\ntitle: \"Primeiro ticket\"\nstatus: \"Backlog\"\n---\n\n## Descrição\n\nPrimeira demanda.\n",
        );
        ambiente.escrever(
            "Projetos/Quadro - Cards/QDR-2 Segundo ticket.md",
            "---\nkey: QDR-2\ntitle: \"Segundo ticket\"\nstatus: \"Em Andamento\"\n---\n\n## Descrição\n\nSegunda demanda.\n",
        );
        ambiente
    }

    fn escrever(&self, relativo: &str, conteudo: &str) {
        let destino = self.cofre.join(relativo);
        fs::create_dir_all(destino.parent().unwrap()).expect("criar pasta");
        fs::write(destino, conteudo).expect("escrever");
    }

    fn ler(&self, relativo: &str) -> String {
        fs::read_to_string(self.cofre.join(relativo)).expect("ler nota")
    }

    fn existe(&self, relativo: &str) -> bool {
        self.cofre.join(relativo).exists()
    }

    fn definir_contexto(&self, texto: &str) {
        self.servico
            .atualizar_campos_do_ticket(
                TICKET_1,
                QUADRO,
                CamposTicket {
                    contexto_regras: Some(texto.to_string()),
                    ..Default::default()
                },
                "Usuário",
                &agora("20"),
            )
            .expect("definir contexto");
    }

    fn mover(&self, status: &str, dia: &str) {
        self.servico
            .editar_ticket(
                TICKET_1,
                QUADRO,
                AlteracoesTicket {
                    status: Some(status.to_string()),
                    ..Default::default()
                },
                "Usuário",
                &agora(dia),
            )
            .expect("mover ticket");
    }
}

// --- Markdown do ticket -------------------------------------------------------------------------

#[test]
fn ticket_grava_e_le_o_contexto_e_regras_com_a_legenda() {
    let env = Ambiente::novo();
    let mut ticket = analisar_ticket(&env.ler(TICKET_1), TICKET_1, &agora("20"));
    assert_eq!(ticket.context_rules, "");

    ticket.context_rules = "Usar só variáveis CSS.\n\n- Sem emojis".to_string();
    let md = serializar_ticket(&ticket, &agora("20"));

    assert!(md.contains(&format!(
        "## Contexto e Regras\n\n> {LEGENDA_CONTEXTO_REGRAS}\n"
    )));
    let desc = md.find("## Descrição").unwrap();
    let ctx = md.find("## Contexto e Regras").unwrap();
    assert!(desc < ctx, "a seção vem logo após a Descrição");

    let relido = analisar_ticket(&md, TICKET_1, &agora("21"));
    assert_eq!(
        relido.context_rules,
        "Usar só variáveis CSS.\n\n- Sem emojis"
    );
    assert_eq!(relido.description, "Primeira demanda.");
    assert!(!relido.context_rules.contains(LEGENDA_CONTEXTO_REGRAS));
}

#[test]
fn ticket_sem_contexto_nao_ganha_secao_e_citacao_do_usuario_permanece() {
    let env = Ambiente::novo();
    let mut ticket = analisar_ticket(&env.ler(TICKET_1), TICKET_1, &agora("20"));
    let md = serializar_ticket(&ticket, &agora("20"));
    assert!(!md.contains("Contexto e Regras"));
    assert!(serde_json::to_value(&ticket)
        .unwrap()
        .get("contextRules")
        .is_none());

    ticket.context_rules = "> Uma citação do usuário".to_string();
    let relido = analisar_ticket(
        &serializar_ticket(&ticket, &agora("20")),
        TICKET_1,
        &agora("20"),
    );
    assert_eq!(relido.context_rules, "> Uma citação do usuário");
    assert_eq!(
        serde_json::to_value(&relido).unwrap()["contextRules"],
        "> Uma citação do usuário"
    );
}

#[test]
fn campos_do_modal_salvam_e_limpam_o_contexto_na_nota() {
    let env = Ambiente::novo();
    env.definir_contexto("  Regra A  ");
    let md = env.ler(TICKET_1);
    assert!(md.contains("## Contexto e Regras"));
    assert!(md.contains("Regra A"));

    env.definir_contexto("");
    assert!(!env.ler(TICKET_1).contains("Contexto e Regras"));
}

// --- Nota de registro (funções puras) -----------------------------------------------------------

fn entrada<'a>(
    chave: &'a str,
    titulo: &'a str,
    texto: &'a str,
    data: &'a str,
) -> EntradaContexto<'a> {
    EntradaContexto {
        nome_quadro: "Quadro",
        chave: Some(chave),
        titulo,
        texto,
        data,
    }
}

#[test]
fn nota_nova_traz_frontmatter_up_tags_e_uma_secao_por_ticket() {
    assert_eq!(
        caminho_nota_contexto("Projetos/X/Quadro.md"),
        "Projetos/X/Contexto e Regras do projeto.md"
    );
    assert_eq!(
        caminho_nota_contexto("Quadro.md"),
        "Contexto e Regras do projeto.md"
    );

    let nota =
        registrar_na_nota(None, &entrada("QDR-1", "Primeiro", "Regra 1", "20/11/2026")).unwrap();
    assert!(
        nota.starts_with("---\ntags:\n  - contexto-regras\n  - kanban\nup: \"[[Quadro]]\"\n---\n")
    );
    assert!(nota.contains(&format!("# {NOME_NOTA_CONTEXTO}")));
    assert!(nota.contains("\n## QDR-1 Primeiro\n\nRegra 1\n"));

    let nota2 = registrar_na_nota(
        Some(&nota),
        &entrada("QDR-2", "Segundo", "Regra 2", "21/11/2026"),
    )
    .unwrap();
    assert!(nota2.contains("## QDR-1 Primeiro\n\nRegra 1\n\n## QDR-2 Segundo\n\nRegra 2\n"));
}

#[test]
fn registro_vazio_ou_repetido_nao_grava_e_alterado_vira_adendo_datado() {
    assert!(registrar_na_nota(None, &entrada("QDR-1", "P", "   \n ", "20/11/2026")).is_none());

    let nota = registrar_na_nota(None, &entrada("QDR-1", "P", "Regra 1", "20/11/2026")).unwrap();
    assert!(registrar_na_nota(
        Some(&nota),
        &entrada("QDR-1", "P", "Regra 1\n", "21/11/2026")
    )
    .is_none());

    let com_adendo = registrar_na_nota(
        Some(&nota),
        &entrada("QDR-1", "P", "Regra 1 e 2", "22/11/2026"),
    )
    .unwrap();
    assert!(com_adendo.contains("## QDR-1 P\n\nRegra 1\n\n### Adendo 22/11/2026\n\nRegra 1 e 2\n"));

    // Comparação é com o último registro: repetir o texto do adendo não duplica; voltar ao original, sim.
    assert!(registrar_na_nota(
        Some(&com_adendo),
        &entrada("QDR-1", "P", "Regra 1 e 2", "23/11/2026")
    )
    .is_none());
    let terceiro = registrar_na_nota(
        Some(&com_adendo),
        &entrada("QDR-1", "P", "Regra 1", "24/11/2026"),
    )
    .unwrap();
    assert!(terceiro.contains("### Adendo 24/11/2026\n\nRegra 1\n"));
}

#[test]
fn adendo_fica_na_secao_do_ticket_mesmo_com_outras_secoes_depois() {
    let n = registrar_na_nota(None, &entrada("QDR-1", "P", "A", "20/11/2026")).unwrap();
    let n = registrar_na_nota(Some(&n), &entrada("QDR-2", "S", "B", "20/11/2026")).unwrap();
    let n = registrar_na_nota(Some(&n), &entrada("QDR-1", "P", "A2", "21/11/2026")).unwrap();
    let pos_adendo = n.find("### Adendo 21/11/2026").unwrap();
    assert!(pos_adendo < n.find("## QDR-2 S").unwrap());
}

#[test]
fn titulos_do_texto_viram_negrito_fora_de_codigo() {
    let limpo = sanear_texto("# Título\r\ntexto\n```sh\n# comentário\n```\n### Adendo 01/01/2026");
    assert_eq!(
        limpo,
        "**Título**\ntexto\n```sh\n# comentário\n```\n**Adendo 01/01/2026**"
    );
    // O texto saneado não cria seções nem adendos falsos na nota.
    let nota = registrar_na_nota(
        None,
        &entrada("QDR-1", "P", "## Falsa seção\nok", "20/11/2026"),
    )
    .unwrap();
    assert_eq!(nota.matches("\n## ").count(), 1);
    assert!(registrar_na_nota(
        Some(&nota),
        &entrada("QDR-1", "P", "## Falsa seção\nok", "21/11/2026")
    )
    .is_none());
}

// --- Gravação na conclusão ----------------------------------------------------------------------

#[test]
fn so_grava_ao_entrar_na_coluna_de_conclusao() {
    let env = Ambiente::novo();
    env.definir_contexto("Regra A");

    env.mover("Em Andamento", "21");
    assert!(!env.existe(NOTA), "coluna comum não registra");

    env.mover("Feito", "22");
    let nota = env.ler(NOTA);
    assert!(nota.contains("up: \"[[Quadro]]\""));
    assert!(nota.contains("## QDR-1 Primeiro ticket\n\nRegra A\n"));
}

#[test]
fn campo_vazio_nao_grava_nem_cria_a_nota() {
    let env = Ambiente::novo();
    env.mover("Feito", "22");
    assert!(!env.existe(NOTA));
}

#[test]
fn reabrir_e_concluir_sem_alteracao_nao_duplica_e_com_alteracao_acrescenta_adendo() {
    let env = Ambiente::novo();
    env.definir_contexto("Regra A");
    env.mover("Feito", "22");
    let primeira = env.ler(NOTA);

    env.mover("Em Andamento", "23");
    env.mover("Feito", "24");
    assert_eq!(env.ler(NOTA), primeira, "sem alteração, a nota não muda");

    env.mover("Em Andamento", "25");
    env.definir_contexto("Regra A\n\nRegra B");
    env.mover("Feito", "26");
    let nota = env.ler(NOTA);
    assert!(nota.contains(
        "## QDR-1 Primeiro ticket\n\nRegra A\n\n### Adendo 26/11/2026\n\nRegra A\n\nRegra B\n"
    ));
    assert_eq!(nota.matches("## QDR-1").count(), 1);
}

#[test]
fn mover_e_atualizar_juntos_registra_o_texto_novo() {
    let env = Ambiente::novo();
    env.servico
        .editar_ticket(
            TICKET_1,
            QUADRO,
            AlteracoesTicket {
                status: Some("Feito".to_string()),
                context_rules: Some("Decisão tomada no chat".to_string()),
                ..Default::default()
            },
            "Claude",
            &agora("22"),
        )
        .unwrap();
    assert!(env.ler(NOTA).contains("Decisão tomada no chat"));
}

#[test]
fn arrastar_o_card_no_quadro_tambem_registra() {
    let env = Ambiente::novo();
    env.definir_contexto("Regra do arrasto");
    let quadro = env.servico.obter_quadro(QUADRO).unwrap();
    let card = quadro
        .columns
        .iter()
        .flat_map(|c| c.cards.iter())
        .find(|c| c.key.as_deref() == Some("QDR-1"))
        .unwrap();

    env.servico
        .mover_card_para(QUADRO, &card.id, "Feito", 0, "Usuário", &agora("22"))
        .unwrap();
    assert!(env.ler(NOTA).contains("Regra do arrasto"));
}

// --- Tools MCP ----------------------------------------------------------------------------------

fn modulo_do(env: &Ambiente) -> Arc<ai_ecosystem_kanban::ModuloKanban> {
    let pasta_dados = env.cofre.parent().unwrap().join("dados");
    fs::create_dir_all(&pasta_dados).unwrap();
    let ctx = ContextoModulo {
        pasta_cofre: env.cofre.clone(),
        pasta_dados,
        pastas_projeto: Vec::new(),
        limite_resposta: 50_000,
        chave: None,
        aprovacoes: None,
        espera_aprovacao: Duration::from_secs(5),
        servicos: ServicosCompartilhados::novo(),
    };
    let alca = AlcaKanban::nova();
    let fabrica = FabricaKanban {
        alca: Arc::clone(&alca),
    };
    let _ = fabrica.abrir(&ctx).expect("abrir módulo");
    alca.obter().expect("módulo aberto")
}

fn json_da_tool(resultado: &Value) -> Value {
    assert!(
        !resultado["isError"].as_bool().unwrap_or(false),
        "{resultado}"
    );
    serde_json::from_str(&texto_do_resultado(resultado)).expect("JSON")
}

#[tokio::test]
async fn tools_gravam_e_devolvem_o_campo_com_a_legenda() {
    let env = Ambiente::novo();
    let modulo = modulo_do(&env);

    let atualizado = json_da_tool(
        &modulo
            .chamar(
                "kanban_update_ticket",
                json!({ "ticket_path": TICKET_1, "board_path": QUADRO, "context_rules": "Nunca usar emojis", "detalhe": true }),
            )
            .await,
    );
    assert_eq!(atualizado["ticket"]["contextRules"], "Nunca usar emojis");
    assert!(env
        .ler(TICKET_1)
        .contains(&format!("> {LEGENDA_CONTEXTO_REGRAS}")));

    let lido = json_da_tool(
        &modulo
            .chamar("kanban_get_ticket", json!({ "ticket_path": TICKET_1 }))
            .await,
    );
    assert_eq!(lido["contextRules"], "Nunca usar emojis");
    let instrucao = lido["instrucao_contexto_regras"].as_str().unwrap();
    assert!(instrucao.contains(LEGENDA_CONTEXTO_REGRAS));
    assert!(instrucao.contains("context_rules"));
    assert!(
        lido.get("contexto_regras_nota").is_none(),
        "sem a nota, sem caminho"
    );

    // Texto vazio limpa o campo.
    modulo
        .chamar(
            "kanban_update_ticket",
            json!({ "ticket_path": TICKET_1, "context_rules": "" }),
        )
        .await;
    let limpo = json_da_tool(
        &modulo
            .chamar("kanban_get_ticket", json!({ "ticket_path": TICKET_1 }))
            .await,
    );
    assert!(limpo.get("contextRules").is_none());
}

#[tokio::test]
async fn criar_ticket_aceita_o_campo() {
    let env = Ambiente::novo();
    let modulo = modulo_do(&env);
    let criado = json_da_tool(
        &modulo
            .chamar(
                "kanban_create_ticket",
                json!({ "board_path": QUADRO, "column": "Backlog", "title": "Novo", "context_rules": "Regra inicial", "detalhe": true }),
            )
            .await,
    );
    assert_eq!(criado["ticket"]["contextRules"], "Regra inicial");
}

#[tokio::test]
async fn concluir_pela_tool_registra_e_as_leituras_apontam_a_nota_sem_o_conteudo() {
    let env = Ambiente::novo();
    let modulo = modulo_do(&env);

    json_da_tool(
        &modulo
            .chamar(
                "kanban_update_ticket",
                json!({ "ticket_path": TICKET_1, "board_path": QUADRO, "context_rules": "Regra secreta do projeto", "status": "Feito" }),
            )
            .await,
    );
    assert!(env.ler(NOTA).contains("Regra secreta do projeto"));

    let ticket = json_da_tool(
        &modulo
            .chamar(
                "kanban_get_ticket",
                json!({ "ticket_path": "Projetos/Quadro - Cards/QDR-2 Segundo ticket.md" }),
            )
            .await,
    );
    assert_eq!(ticket["contexto_regras_nota"], NOTA);
    let instrucao = ticket["instrucao_contexto_regras_nota"].as_str().unwrap();
    assert!(instrucao.contains(NOTA) && instrucao.contains("get_section"));

    let coluna = json_da_tool(
        &modulo
            .chamar(
                "kanban_get_column",
                json!({ "board_path": QUADRO, "column": "Em Andamento" }),
            )
            .await,
    );
    assert_eq!(coluna["contexto_regras_nota"], NOTA);
    assert!(coluna["instrucao_contexto_regras_nota"]
        .as_str()
        .unwrap()
        .contains("get_section"));

    // Só o caminho e a instrução: o conteúdo da nota não vai na resposta.
    assert!(!ticket.to_string().contains("Regra secreta do projeto"));
    assert!(!coluna.to_string().contains("Regra secreta do projeto"));
}

#[test]
fn catalogo_declara_o_parametro_context_rules() {
    let catalogo = ai_ecosystem_kanban::ferramentas::catalogo();
    for id in ["kanban_update_ticket", "kanban_create_ticket"] {
        let tool = catalogo.iter().find(|t| t.id == id).expect("tool");
        let schema = tool.schema.as_ref().expect("schema");
        assert_eq!(
            schema["properties"]["context_rules"]["type"], "string",
            "{id}"
        );
    }
}
