//! Testes de integração da tool `create_email_draft` (AIE-92): substituição das variáveis do
//! cofre no assunto, nos destinatários e no corpo; recusas sem abrir nada; resposta sem valores.
//!
//! Nenhum teste abre o Outlook: a abertura é injetada (`criar_rascunho_email_com`) ou a chamada
//! é recusada/`dry_run` antes de chegar a ela.

use std::cell::{Cell, RefCell};
use std::path::PathBuf;
use std::sync::Arc;
use std::time::Duration;

use ai_ecosystem_core::compartilhado::ServicosCompartilhados;
use ai_ecosystem_core::cripto::Chave;
use ai_ecosystem_core::nativos::{ContextoModulo, FabricaModulo, ModuloNativo};
use ai_ecosystem_documentos::email::{ErroEmail, MetodoAbertura};
use ai_ecosystem_vault::agrupamentos::{NovoAgrupamento, NovoCampoAgrupamento, Sensibilidade};
use ai_ecosystem_vault::modelo::{TipoValor, ValorSecreto};
use ai_ecosystem_vault::rascunho_email::{ErroRascunho, FormatoCorpo, PedidoRascunho};
use ai_ecosystem_vault::servico::{AlcaSegredos, FabricaSegredos, ServicoSegredos};
use serde_json::{json, Value};
use tempfile::TempDir;
use zeroize::Zeroizing;

const VALORES_SENSIVEIS: &[&str] = &[
    "Acme Tecnologia",
    "contato@acme.invalid",
    "tok_email_proibido_777",
    "senha_email_proibida_888",
];

fn campo(
    chave: &str,
    tipo: TipoValor,
    sensibilidade: Sensibilidade,
    valor: &str,
) -> NovoCampoAgrupamento {
    NovoCampoAgrupamento {
        chave: chave.to_string(),
        rotulo: chave.to_string(),
        tipo_valor: tipo,
        sensibilidade,
        valor: ValorSecreto::novo(valor),
        descricao: chave.to_string(),
    }
}

fn configurar() -> (
    TempDir,
    TempDir,
    Arc<dyn ModuloNativo>,
    Arc<ServicoSegredos>,
) {
    let cofre = TempDir::new().expect("cofre");
    let dados = TempDir::new().expect("dados");
    let alca = AlcaSegredos::nova();
    let fabrica = FabricaSegredos { alca: alca.clone() };
    let ctx = ContextoModulo {
        pasta_cofre: cofre.path().to_path_buf(),
        pasta_dados: dados.path().to_path_buf(),
        pastas_projeto: vec![],
        limite_resposta: 50_000,
        chave: Some(Chave::de_bytes([23u8; 32])),
        aprovacoes: None,
        espera_aprovacao: Duration::from_secs(5),
        servicos: ServicosCompartilhados::novo(),
    };
    let modulo = fabrica.abrir(&ctx).expect("abrir módulo");
    let servico = alca.servico().expect("serviço ativo");
    servico
        .criar_agrupamento(NovoAgrupamento {
            nome: "Cliente_A".to_string(),
            tipo_id: "empresa".to_string(),
            descricao: "Cliente A".to_string(),
            campos: vec![
                campo(
                    "razao_social",
                    TipoValor::Texto,
                    Sensibilidade::Visivel,
                    "Acme Tecnologia",
                ),
                campo(
                    "email",
                    TipoValor::Email,
                    Sensibilidade::DadoPessoal,
                    "contato@acme.invalid",
                ),
                campo(
                    "token_api",
                    TipoValor::Texto,
                    Sensibilidade::Token,
                    "tok_email_proibido_777",
                ),
                campo(
                    "senha_painel",
                    TipoValor::Senha,
                    Sensibilidade::DadoPessoal,
                    "senha_email_proibida_888",
                ),
            ],
        })
        .expect("criar agrupamento");
    (cofre, dados, modulo, servico)
}

fn pedido(corpo: &str) -> PedidoRascunho {
    PedidoRascunho {
        para: vec!["{{Cliente_A.email}}".to_string()],
        cc: vec!["copia@exemplo.invalid".to_string()],
        cco: vec![],
        assunto: "Proposta para {{Cliente_A.razao_social}}".to_string(),
        corpo: Zeroizing::new(corpo.to_string()),
        formato: FormatoCorpo::Html,
        anexos: vec![],
        dry_run: false,
    }
}

fn sem_valores(resposta: &Value) {
    let texto = resposta.to_string();
    for v in VALORES_SENSIVEIS {
        assert!(!texto.contains(v), "a resposta vazou {v}: {texto}");
    }
}

#[test]
fn bdd_substitui_tudo_anexa_o_7z_e_a_resposta_nao_traz_valores() {
    let (_cofre, dados, _modulo, servico) = configurar();
    let anexo_dir = TempDir::new().unwrap();
    let anexo = anexo_dir.path().join("contrato.7z");
    std::fs::write(&anexo, b"7z-fake").unwrap();

    let chamadas = Cell::new(0);
    let assunto = RefCell::new(String::new());
    let para = RefCell::new(Vec::<String>::new());
    let corpo = RefCell::new(String::new());
    let cc = RefCell::new(Vec::<String>::new());
    let anexos = RefCell::new(Vec::<PathBuf>::new());
    let pasta_usada = RefCell::new(PathBuf::new());
    let mut ped = pedido("<p>Olá, {{Cliente_A.razao_social}}.</p>");
    ped.anexos = vec![anexo.clone()];
    let res = servico
        .criar_rascunho_email_com(&ped, |r, pasta| {
            chamadas.set(chamadas.get() + 1);
            *assunto.borrow_mut() = r.assunto.clone();
            *para.borrow_mut() = r.para.clone();
            *corpo.borrow_mut() = r.corpo_html.to_string();
            *cc.borrow_mut() = r.cc.clone();
            *anexos.borrow_mut() = r.anexos.clone();
            *pasta_usada.borrow_mut() = pasta.to_path_buf();
            Ok(MetodoAbertura::Eml)
        })
        .expect("rascunho");

    assert_eq!(chamadas.get(), 1);
    assert_eq!(*assunto.borrow(), "Proposta para Acme Tecnologia");
    assert_eq!(*para.borrow(), ["contato@acme.invalid"]);
    assert_eq!(*corpo.borrow(), "<p>Olá, Acme Tecnologia.</p>");
    assert_eq!(*cc.borrow(), ["copia@exemplo.invalid"]);
    assert_eq!(*anexos.borrow(), [anexo]);
    assert_eq!(*pasta_usada.borrow(), dados.path().join("rascunhos-email"));
    assert_eq!(res.metodo, Some("eml"));
    assert_eq!(
        res.chaves_usadas,
        ["Cliente_A.razao_social", "Cliente_A.email"]
    );
    // O que a tool devolve ao agente só tem ok, método e chaves.
    let mcp = ai_ecosystem_vault::tools::resultado_rascunho_mcp(Ok(res));
    sem_valores(&mcp);
    assert_eq!(mcp["structuredContent"]["ok"], json!(true));
    assert_eq!(mcp["structuredContent"]["metodo"], json!("eml"));
    assert_eq!(
        mcp["structuredContent"].as_object().unwrap().len(),
        3,
        "só ok, metodo e chaves_usadas: {mcp}"
    );
}

#[test]
fn bdd_modelo_invalido_nao_abre_nada() {
    let (_cofre, _dados, _modulo, servico) = configurar();
    let env_dir = TempDir::new().unwrap();
    let env = env_dir.path().join(".env");
    std::fs::write(&env, b"X=1").unwrap();

    let casos: Vec<(PedidoRascunho, &str)> = vec![
        (pedido("{{Cliente_A.nao_existe}}"), "referência inexistente"),
        (pedido("{{Outro.campo}}"), "grupo inexistente"),
        (
            pedido("{{secret:TOKEN}} {{Cliente_A.email}}"),
            "placeholder proibido",
        ),
        (pedido("sobrou {{ sem fechar"), "marcador sem fechar"),
        (pedido("{{Cliente_A.token_api}}"), "campo token"),
        (pedido("{{group:Cliente_A:senha_painel}}"), "campo senha"),
        (
            {
                let mut p = pedido("ok");
                p.assunto = "{{Cliente_A.token_api}}".to_string();
                p
            },
            "token no assunto",
        ),
        (
            {
                let mut p = pedido("ok");
                p.para = vec!["{{Cliente_A.razao_social}}".to_string()];
                p
            },
            "destinatário que não é e-mail",
        ),
        (
            {
                let mut p = pedido("ok");
                p.anexos = vec![env.clone()];
                p
            },
            "anexo de credencial",
        ),
        (
            {
                let mut p = pedido("ok");
                p.anexos = vec![env_dir.path().join("nao-existe.pdf")];
                p
            },
            "anexo inexistente",
        ),
    ];
    for (ped, nome) in casos {
        let chamadas = Cell::new(0);
        let erro = servico
            .criar_rascunho_email_com(&ped, |_, _| {
                chamadas.set(chamadas.get() + 1);
                Ok(MetodoAbertura::Com)
            })
            .expect_err(nome);
        assert_eq!(chamadas.get(), 0, "{nome}: abriu o Outlook");
        let mcp = ai_ecosystem_vault::tools::resultado_rascunho_mcp(Err(erro));
        assert_eq!(mcp["isError"], json!(true), "{nome}");
        sem_valores(&mcp);
    }
}

#[test]
fn bdd_falha_do_outlook_vira_erro_sem_valores() {
    let (_cofre, _dados, _modulo, servico) = configurar();
    let erro = servico
        .criar_rascunho_email_com(&pedido("<p>{{Cliente_A.razao_social}}</p>"), |_, _| {
            Err(ErroEmail::Abertura("Outlook indisponível".to_string()))
        })
        .expect_err("falha");
    assert!(matches!(erro, ErroRascunho::Email(ErroEmail::Abertura(_))));
    let mcp = ai_ecosystem_vault::tools::resultado_rascunho_mcp(Err(erro));
    assert_eq!(
        mcp["structuredContent"]["error"]["code"],
        json!("outlook_error")
    );
    sem_valores(&mcp);
}

#[tokio::test]
async fn bdd_tool_mcp_dry_run_valida_sem_abrir_e_recusa_chamada_ruim() {
    let (_cofre, _dados, modulo, _servico) = configurar();

    let resp = modulo
        .chamar(
            "create_email_draft",
            json!({
                "para": "{{Cliente_A.email}}",
                "assunto": "Oi {{Cliente_A.razao_social}}",
                "corpo": "# Olá\n\n{{Cliente_A.razao_social}}",
                "formato_corpo": "md",
                "dry_run": true
            }),
        )
        .await;
    assert_eq!(resp["isError"], json!(false), "{resp}");
    assert_eq!(resp["structuredContent"]["dry_run"], json!(true));
    assert_eq!(
        resp["structuredContent"]["chaves_usadas"],
        json!(["Cliente_A.razao_social", "Cliente_A.email"])
    );
    sem_valores(&resp);

    for args in [
        // referência inválida
        json!({"assunto": "x", "corpo": "{{Cliente_A.nao_existe}}"}),
        // token no corpo
        json!({"assunto": "x", "corpo": "{{Cliente_A.token_api}}"}),
        // anexo de credencial
        json!({"assunto": "x", "corpo": "ok", "anexos": ["C:\\proj\\.env"]}),
        // anexo relativo a ~/.ssh
        json!({"assunto": "x", "corpo": "ok", "anexos": "C:\\Users\\x\\.ssh\\id_rsa"}),
        // argumento desconhecido e faltando
        json!({"assunto": "x", "corpo": "ok", "extra": 1}),
        json!({"corpo": "ok"}),
        json!({"assunto": "x"}),
        json!({"assunto": "x", "corpo": "ok", "formato_corpo": "pdf"}),
        json!({"assunto": "x", "corpo": "ok", "para": 5}),
    ] {
        let resp = modulo.chamar("create_email_draft", args.clone()).await;
        assert_eq!(resp["isError"], json!(true), "{args} -> {resp}");
        sem_valores(&resp);
    }
}

#[test]
fn catalogo_traz_a_tool_com_o_schema_esperado() {
    let (_cofre, _dados, modulo, _servico) = configurar();
    let tool = modulo
        .tools()
        .into_iter()
        .find(|t| t.id == "create_email_draft")
        .expect("create_email_draft no catálogo");
    let schema = tool.schema.expect("schema");
    for p in ["para", "cc", "cco", "assunto", "corpo", "anexos"] {
        assert!(schema["properties"].get(p).is_some(), "{p}");
    }
    assert_eq!(schema["required"], json!(["assunto", "corpo"]));
    assert_eq!(tool.efeito, "cofre");
}
