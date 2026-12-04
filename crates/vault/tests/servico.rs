//! Testes integrados do módulo nativo `ServicoSegredos` e `FabricaSegredos`.

use std::collections::BTreeMap;
use std::net::SocketAddr;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use ai_ecosystem_core::compartilhado::ServicosCompartilhados;
use ai_ecosystem_core::cripto::Chave;
use ai_ecosystem_core::erros::ErroNucleo;
use ai_ecosystem_core::nativos::{ContextoChamadaNativa, ContextoModulo, FabricaModulo};
use ai_ecosystem_core::porteiro::Aprovacoes;
use ai_ecosystem_core::segredos::PedidoHttpInterno;
use ai_ecosystem_vault::cofre::{recuperar_com_codigo, CofreArquivo};
use ai_ecosystem_vault::erros::ErroSegredos;
use ai_ecosystem_vault::modelo::{
    Aprovacao, NovoSegredo, NovoValor, TipoSegredo, TipoValor, ValorSecreto,
};
use ai_ecosystem_vault::servico::{AlcaSegredos, EstadoSegredos, FabricaSegredos};
use ai_ecosystem_vault::MODULO;
use axum::extract::State;
use axum::http::{header, HeaderMap};
use axum::response::IntoResponse;
use axum::routing::any;
use axum::Router;
use serde_json::json;
use tempfile::TempDir;
use zeroize::Zeroizing;

#[derive(Default)]
struct EstadoServidor {
    requisicoes: AtomicUsize,
}

struct ServidorLocal {
    porta: u16,
    estado: Arc<EstadoServidor>,
}

impl ServidorLocal {
    async fn subir() -> Self {
        async fn eco(
            State(estado): State<Arc<EstadoServidor>>,
            headers: HeaderMap,
        ) -> impl IntoResponse {
            estado.requisicoes.fetch_add(1, Ordering::SeqCst);
            let auth = headers
                .get(header::AUTHORIZATION)
                .and_then(|v| v.to_str().ok())
                .unwrap_or("")
                .to_string();
            (
                [(header::CONTENT_TYPE, "application/json")],
                json!({ "auth_eco": auth }).to_string(),
            )
        }

        let estado = Arc::new(EstadoServidor::default());
        let app = Router::new()
            .route("/eco", any(eco))
            .with_state(estado.clone());
        let ouvinte = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let porta = ouvinte.local_addr().unwrap().port();
        tokio::spawn(async move {
            axum::serve(
                ouvinte,
                app.into_make_service_with_connect_info::<SocketAddr>(),
            )
            .await
            .unwrap();
        });
        Self { porta, estado }
    }

    fn url(&self, caminho: &str) -> String {
        format!("http://127.0.0.1:{}{}", self.porta, caminho)
    }

    fn host(&self) -> String {
        format!("127.0.0.1:{}", self.porta)
    }

    fn contagem(&self) -> usize {
        self.estado.requisicoes.load(Ordering::SeqCst)
    }
}

fn contexto_teste(
    cofre: &TempDir,
    dados: &TempDir,
    chave: Option<Chave>,
    aprovacoes: Option<Arc<Aprovacoes>>,
) -> ContextoModulo {
    ContextoModulo {
        pasta_cofre: cofre.path().to_path_buf(),
        pasta_dados: dados.path().to_path_buf(),
        pastas_projeto: vec![],
        limite_resposta: 50_000,
        chave,
        aprovacoes,
        espera_aprovacao: Duration::from_secs(5),
        servicos: ServicosCompartilhados::novo(),
    }
}

fn novo_segredo_inventado(
    nome: &str,
    host: &str,
    aprovacao: Aprovacao,
    valor: &str,
) -> NovoSegredo {
    NovoSegredo {
        nome: nome.to_string(),
        tipo: TipoSegredo::Bearer,
        usuario: None,
        valor: ValorSecreto::novo(valor),
        descricao: "Segredo inventado para teste".to_string(),
        hosts_permitidos: vec![host.to_string()],
        qualquer_host: false,
        acesso_total: false,
        http_localhost: true,
        posicao_url: false,
        posicao_corpo: false,
        aprovacao,
    }
}

#[test]
fn abrir_sem_chave_devolve_erro_do_modulo() {
    let cofre = TempDir::new().unwrap();
    let dados = TempDir::new().unwrap();
    let alca = AlcaSegredos::nova();
    let fabrica = FabricaSegredos { alca: alca.clone() };

    let ctx = contexto_teste(&cofre, &dados, None, None);
    let err = match fabrica.abrir(&ctx) {
        Ok(_) => panic!("esperava erro ao abrir sem chave"),
        Err(e) => e,
    };
    match err {
        ErroNucleo::Modulo(msg) => assert!(msg.contains("chave do app"), "msg={msg}"),
        outro => panic!("erro inesperado: {outro:?}"),
    }
    assert!(alca.servico().is_none());
    assert!(!CofreArquivo::existe(dados.path()));
}

#[test]
fn abrir_cria_cofre_e_tirar_codigo_pendente_sai_uma_unica_vez() {
    let cofre = TempDir::new().unwrap();
    let dados = TempDir::new().unwrap();
    let alca = AlcaSegredos::nova();
    let fabrica = FabricaSegredos { alca: alca.clone() };
    assert_eq!(fabrica.modulo(), MODULO);

    let ctx = contexto_teste(&cofre, &dados, Some(Chave::de_bytes([7; 32])), None);
    let modulo = fabrica.abrir(&ctx).unwrap();
    assert!(CofreArquivo::existe(dados.path()));
    assert!(modulo.tools_assumidas());

    let estado_antes: EstadoSegredos = {
        let serv = alca.servico().unwrap();
        serv.estado_segredos()
    };
    assert!(estado_antes.aberto);
    assert!(estado_antes.codigo_pendente);

    let primeiro = alca.tirar_codigo_pendente();
    assert!(primeiro.is_some());
    assert!(alca.tirar_codigo_pendente().is_none());

    let estado_depois = modulo.estado();
    assert_eq!(estado_depois["codigo_pendente"], json!(false));

    // Reabrir um cofre já existente não gera nem expõe código pendente.
    alca.limpar();
    assert!(alca.servico().is_none());
    let _modulo2 = fabrica.abrir(&ctx).unwrap();
    assert!(alca.tirar_codigo_pendente().is_none());
}

#[test]
fn tools_traz_as_quatro_nativas() {
    let cofre = TempDir::new().unwrap();
    let dados = TempDir::new().unwrap();
    let alca = AlcaSegredos::nova();
    let fabrica = FabricaSegredos { alca };

    let ctx = contexto_teste(&cofre, &dados, Some(Chave::de_bytes([7; 32])), None);
    let modulo = fabrica.abrir(&ctx).unwrap();
    let ids: Vec<String> = modulo.tools().into_iter().map(|t| t.id).collect();
    assert!(ids.contains(&"list_secrets".to_string()));
    assert!(ids.contains(&"http_request".to_string()));
    assert!(ids.contains(&"get_tool_authoring_guide".to_string()));
    assert!(ids.contains(&"env_criar_secret".to_string()));
}

#[tokio::test]
async fn list_secrets_compacto_e_detalhado_nunca_expoem_value_id_ou_username() {
    let cofre = TempDir::new().unwrap();
    let dados = TempDir::new().unwrap();
    let alca = AlcaSegredos::nova();
    let fabrica = FabricaSegredos { alca: alca.clone() };
    let ctx = contexto_teste(&cofre, &dados, Some(Chave::de_bytes([7; 32])), None);
    let modulo = fabrica.abrir(&ctx).unwrap();

    let servico = alca.servico().unwrap();
    servico
        .criar_segredo(NovoSegredo {
            nome: "JIRA_ACME".to_string(),
            tipo: TipoSegredo::Basic,
            usuario: Some("usuario-privado-nao-expor".to_string()),
            valor: ValorSecreto::novo("segredo-inventado-nao-expor-999999"),
            descricao: "Conta Jira".to_string(),
            hosts_permitidos: vec!["acme.atlassian.net".to_string()],
            qualquer_host: false,
            acesso_total: false,
            http_localhost: false,
            posicao_url: true,
            posicao_corpo: false,
            aprovacao: Aprovacao::Writes,
        })
        .unwrap();
    servico
        .criar_valor(NovoValor {
            nome: "DOMINIO_PADRAO".to_string(),
            tipo: TipoValor::Texto,
            valor: ValorSecreto::novo("valor-de-config-inventado-123"),
            descricao: "Domínio".to_string(),
            hosts_permitidos: vec![],
        })
        .unwrap();

    let compacto = modulo.chamar("list_secrets", json!({})).await;
    assert_eq!(compacto["isError"], json!(false));
    let txt_c = compacto["content"][0]["text"].as_str().unwrap();
    assert!(!txt_c.contains("segredo-inventado-nao-expor"));
    assert!(!txt_c.contains("usuario-privado-nao-expor"));
    assert!(!txt_c.contains("DOMINIO_PADRAO"));
    let item_c = compacto["structuredContent"]["secrets"][0]
        .as_object()
        .unwrap();
    assert_eq!(item_c.get("name"), Some(&json!("JIRA_ACME")));
    assert_eq!(item_c.get("type"), Some(&json!("basic")));
    assert!(!item_c.contains_key("value"));
    assert!(!item_c.contains_key("id"));
    assert!(!item_c.contains_key("username"));

    let detalhado = modulo
        .chamar("list_secrets", json!({ "detail": true }))
        .await;
    assert_eq!(detalhado["isError"], json!(false));
    let txt_d = detalhado["content"][0]["text"].as_str().unwrap();
    assert!(!txt_d.contains("segredo-inventado-nao-expor"));
    assert!(!txt_d.contains("usuario-privado-nao-expor"));
    assert!(!txt_d.contains("DOMINIO_PADRAO"));
    let item_d = detalhado["structuredContent"]["secrets"][0]
        .as_object()
        .unwrap();
    assert!(!item_d.contains_key("value"));
    assert!(!item_d.contains_key("id"));
    assert!(!item_d.contains_key("username"));
    assert_eq!(item_d.get("approval"), Some(&json!("writes")));
}

#[tokio::test]
async fn env_criar_secret_recusa_value_sem_abrir_pedido_e_aceita_criacao_ou_expira() {
    let cofre = TempDir::new().unwrap();
    let dados = TempDir::new().unwrap();
    let alca = AlcaSegredos::nova();
    let fabrica = FabricaSegredos { alca: alca.clone() };
    let ctx = contexto_teste(&cofre, &dados, Some(Chave::de_bytes([7; 32])), None);
    let modulo = fabrica.abrir(&ctx).unwrap();

    // 1) Com `value`, recusa sem sequer chamar o aviso nem enfileirar pedido.
    let chamadas_aviso = Arc::new(AtomicUsize::new(0));
    let chamadas_clone = chamadas_aviso.clone();
    alca.pedidos().definir_aviso(Arc::new(move |_| {
        chamadas_clone.fetch_add(1, Ordering::SeqCst);
    }));

    let recusado = modulo
        .chamar(
            "env_criar_secret",
            json!({ "nome_sugerido": "MINHA_CHAVE", "value": "segredo-proibido" }),
        )
        .await;
    assert_eq!(recusado["isError"], json!(true));
    assert!(recusado["content"][0]["text"]
        .as_str()
        .unwrap()
        .contains("never receives the value"));
    assert_eq!(chamadas_aviso.load(Ordering::SeqCst), 0);
    assert!(alca.pedidos().pendentes().is_empty());

    // 2) Respondido pela alça com NovoSegredo: grava no cofre e devolve "Secret NOME criada".
    let pedidos = alca.pedidos();
    let pedidos_aviso = pedidos.clone();
    pedidos.definir_aviso(Arc::new(move |pedido| {
        assert_eq!(pedido.nome_sugerido.as_deref(), Some("MINHA_CHAVE"));
        let ok = pedidos_aviso.responder(
            &pedido.id,
            Some(novo_segredo_inventado(
                "MINHA_CHAVE",
                "api.exemplo.com",
                Aprovacao::Never,
                "valor-digitado-pelo-usuario-12345",
            )),
        );
        assert!(ok);
    }));

    let criado = modulo
        .chamar_com_contexto(
            &ContextoChamadaNativa {
                agente: "claude".to_string(),
                sessao: "s1".to_string(),
                projeto: None,
            },
            "env_criar_secret",
            json!({ "nome_sugerido": "minha chave", "dominios_sugeridos": ["api.exemplo.com"] }),
        )
        .await;
    assert_eq!(criado["isError"], json!(false));
    assert_eq!(
        criado["content"][0]["text"],
        json!("Secret MINHA_CHAVE criada")
    );

    let resumos = alca.servico().unwrap().resumo_segredos();
    assert!(resumos.iter().any(|s| s.nome == "MINHA_CHAVE"));

    // 3) Sem resposta em espera curta: devolve "expirado".
    pedidos.definir_aviso(Arc::new(|_| {}));
    let expirado = alca
        .servico()
        .unwrap()
        .chamar_criar_secret_com_espera(
            "claude",
            json!({ "nome_sugerido": "VAI_EXPIRAR" }),
            Duration::from_millis(25),
        )
        .await;
    assert_eq!(expirado["isError"], json!(false));
    assert_eq!(expirado["content"][0]["text"], json!("expirado"));
    assert!(pedidos.pendentes().is_empty());
}

#[tokio::test]
async fn http_request_com_approval_always_respeita_decisao_da_janela() {
    let servidor = ServidorLocal::subir().await;
    let valor_secreto = "token-teste-unico-abcdef-987654321";

    // Caso 1: janela aprova -> chega no servidor local e mascara a resposta.
    let cofre1 = TempDir::new().unwrap();
    let dados1 = TempDir::new().unwrap();
    let aprovacoes1 = Aprovacoes::nova();
    let ap1_aviso = aprovacoes1.clone();
    let pedidos_vistos: Arc<Mutex<Vec<(String, String, String)>>> =
        Arc::new(Mutex::new(Vec::new()));
    let pedidos_vistos_cb = pedidos_vistos.clone();
    aprovacoes1.definir_aviso(Arc::new(move |pedido| {
        pedidos_vistos_cb.lock().unwrap().push((
            pedido.id.clone(),
            pedido.tool.clone(),
            pedido.resumo_args.clone(),
        ));
        assert!(ap1_aviso.decidir(&pedido.id, true));
    }));

    let alca1 = AlcaSegredos::nova();
    let fabrica1 = FabricaSegredos {
        alca: alca1.clone(),
    };
    let ctx1 = contexto_teste(
        &cofre1,
        &dados1,
        Some(Chave::de_bytes([7; 32])),
        Some(aprovacoes1),
    );
    let modulo1 = fabrica1.abrir(&ctx1).unwrap();
    alca1
        .servico()
        .unwrap()
        .criar_segredo(novo_segredo_inventado(
            "SEGREDO_ALWAYS",
            &servidor.host(),
            Aprovacao::Always,
            valor_secreto,
        ))
        .unwrap();

    let resp_ok = modulo1
        .chamar_com_contexto(
            &ContextoChamadaNativa {
                agente: "claude".to_string(),
                sessao: "sessao-1".to_string(),
                projeto: Some("proj".to_string()),
            },
            "http_request",
            json!({
                "method": "GET",
                "url": servidor.url("/eco"),
                "headers": { "Authorization": "{{bearer:SEGREDO_ALWAYS}}" }
            }),
        )
        .await;
    assert_eq!(resp_ok["isError"], json!(false));
    assert_eq!(servidor.contagem(), 1);
    let auth_eco = resp_ok["structuredContent"]["body"]["auth_eco"]
        .as_str()
        .unwrap();
    assert!(!auth_eco.contains(valor_secreto));
    assert_eq!(auth_eco, "Bearer ***");
    assert!(!resp_ok["content"][0]["text"]
        .as_str()
        .unwrap()
        .contains(valor_secreto));

    // O segredo usado passa a ter usado_em preenchido (marcar_uso em spawn_blocking).
    let resumos = alca1.servico().unwrap().resumo_segredos();
    assert!(resumos
        .iter()
        .find(|s| s.nome == "SEGREDO_ALWAYS")
        .and_then(|s| s.usado_em.as_ref())
        .is_some());

    {
        let vistos = pedidos_vistos.lock().unwrap();
        assert_eq!(vistos.len(), 1);
        assert_eq!(vistos[0].0.len(), 8);
        assert!(vistos[0].0.chars().all(|c| c.is_ascii_hexdigit()));
        assert_eq!(vistos[0].1, "http_request");
        assert!(!vistos[0].2.contains(valor_secreto));
    }

    // Caso 2: janela recusa -> retorna code = "denied" sem enviar requisição.
    let cofre2 = TempDir::new().unwrap();
    let dados2 = TempDir::new().unwrap();
    let aprovacoes2 = Aprovacoes::nova();
    let ap2_aviso = aprovacoes2.clone();
    aprovacoes2.definir_aviso(Arc::new(move |pedido| {
        assert!(ap2_aviso.decidir(&pedido.id, false));
    }));

    let alca2 = AlcaSegredos::nova();
    let fabrica2 = FabricaSegredos {
        alca: alca2.clone(),
    };
    let ctx2 = contexto_teste(
        &cofre2,
        &dados2,
        Some(Chave::de_bytes([7; 32])),
        Some(aprovacoes2),
    );
    let modulo2 = fabrica2.abrir(&ctx2).unwrap();
    alca2
        .servico()
        .unwrap()
        .criar_segredo(novo_segredo_inventado(
            "SEGREDO_ALWAYS",
            &servidor.host(),
            Aprovacao::Always,
            valor_secreto,
        ))
        .unwrap();

    let resp_negado = modulo2
        .chamar(
            "http_request",
            json!({
                "method": "GET",
                "url": servidor.url("/eco"),
                "headers": { "Authorization": "{{bearer:SEGREDO_ALWAYS}}" }
            }),
        )
        .await;
    assert_eq!(resp_negado["isError"], json!(true));
    assert_eq!(
        resp_negado["structuredContent"]["error"]["code"],
        json!("denied")
    );
    assert_eq!(servidor.contagem(), 1);
}

#[tokio::test]
async fn redator_e_adaptador_cofre_segredos_mascaram_e_operam_valores() {
    let servidor = ServidorLocal::subir().await;
    let cofre_dir = TempDir::new().unwrap();
    let dados_dir = TempDir::new().unwrap();
    let alca = AlcaSegredos::nova();
    let fabrica = FabricaSegredos { alca: alca.clone() };
    let ctx = contexto_teste(&cofre_dir, &dados_dir, Some(Chave::de_bytes([7; 32])), None);
    let modulo = fabrica.abrir(&ctx).unwrap();

    let segredo_valor = "chave-inventada-super-longa-123456";
    let config_valor = "valor-config-inventado-778899";

    let servico = alca.servico().unwrap();
    servico
        .criar_segredo(novo_segredo_inventado(
            "CHAVE_TESTE",
            &servidor.host(),
            Aprovacao::Never,
            segredo_valor,
        ))
        .unwrap();
    servico
        .criar_valor(NovoValor {
            nome: "CFG_TESTE".to_string(),
            tipo: TipoValor::Texto,
            valor: ValorSecreto::novo(config_valor),
            descricao: "Config de teste".to_string(),
            hosts_permitidos: vec![],
        })
        .unwrap();

    let redator = modulo.redator().unwrap();
    let saida_red = redator(&format!(
        "Authorization: Bearer {segredo_valor} / {config_valor}"
    ));
    assert!(!saida_red.contains(segredo_valor));
    assert!(!saida_red.contains(config_valor));
    assert!(saida_red.contains("***"));

    let adaptador = modulo.cofre_segredos().unwrap();
    assert!(!adaptador.esta_travado());

    let saida_adaptador = adaptador.redigir(&format!("token={segredo_valor}"));
    assert!(!saida_adaptador.contains(segredo_valor));
    assert!(saida_adaptador.contains("[REDACTED]"));

    let metas = adaptador.listar_metadados();
    assert_eq!(metas.len(), 1);
    assert_eq!(metas[0].nome, "CHAVE_TESTE");

    let valores_resolvidos = adaptador
        .resolver_valores(&["CFG_TESTE".to_string()])
        .unwrap();
    assert_eq!(valores_resolvidos["CFG_TESTE"].as_str(), config_valor);
    assert!(adaptador
        .resolver_valores(&["CHAVE_TESTE".to_string()])
        .is_err());

    let mut mapa_env = BTreeMap::new();
    mapa_env.insert(
        "API_TOKEN".to_string(),
        "{{secret:CHAVE_TESTE}}".to_string(),
    );
    mapa_env.insert(
        "API_CFG".to_string(),
        "prefix-{{secret:CFG_TESTE}}".to_string(),
    );
    let env_resolvido = adaptador
        .ambiente_com_segredos(&mapa_env, "scripts")
        .unwrap();
    assert_eq!(env_resolvido["API_TOKEN"].as_str(), segredo_valor);
    assert_eq!(
        env_resolvido["API_CFG"].as_str(),
        format!("prefix-{config_valor}")
    );

    let placeholder = adaptador
        .adotar_segredo(
            "ai-git-tools",
            "token",
            "github-token",
            vec!["api.github.com".to_string()],
            Zeroizing::new("valor-adotado-inventado-000111".to_string()),
        )
        .unwrap();
    assert_eq!(placeholder, "{{secret:GITHUB_TOKEN}}");
    // Redator já existente passa a mascarar o segredo recém-adotado.
    let apos_adocao = redator("vazou=valor-adotado-inventado-000111");
    assert!(!apos_adocao.contains("valor-adotado-inventado-000111"));
    assert!(apos_adocao.contains("***"));

    // Requisição interna pelo adaptador CofreSegredos mascara a resposta com "[REDACTED]".
    let resp_interna = adaptador
        .requisicao(
            PedidoHttpInterno {
                metodo: "GET".to_string(),
                url: servidor.url("/eco"),
                cabecalhos: vec![(
                    "Authorization".to_string(),
                    "Bearer {{secret:CHAVE_TESTE}}".to_string(),
                )],
                corpo: None,
                tempo_limite_ms: Some(2000),
                corpo_cru: false,
            },
            "modulo-teste",
        )
        .await
        .unwrap();
    assert_eq!(resp_interna.status, 200);
    assert!(!resp_interna.corpo.contains(segredo_valor));
    assert!(resp_interna.corpo.contains("[REDACTED]"));

    // Guia e tool desconhecida pelo ModuloNativo.
    let guia_resp = modulo.chamar("get_tool_authoring_guide", json!({})).await;
    assert_eq!(guia_resp["isError"], json!(false));
    let desconhecida = modulo.chamar("nao_existe", json!({})).await;
    assert_eq!(desconhecida["isError"], json!(true));
    assert_eq!(
        desconhecida["content"][0]["text"],
        json!("Tool desconhecida: nao_existe")
    );

    // Suporte extra para check de estado JSON.
    let estado_json = modulo.estado();
    assert_eq!(estado_json["aberto"], json!(true));
    assert!(estado_json["segredos"].as_u64().unwrap() >= 2);
}

#[test]
fn trocar_chave_e_fechar_fabrica_atualizam_cofre_e_limpam_alca() {
    let cofre = TempDir::new().unwrap();
    let dados = TempDir::new().unwrap();
    let chave_a = Chave::de_bytes([3; 32]);
    let chave_b = Chave::de_bytes([4; 32]);

    let alca = AlcaSegredos::nova();
    let fabrica = FabricaSegredos { alca: alca.clone() };
    let ctx_a = contexto_teste(&cofre, &dados, Some(chave_a.clone()), None);
    let modulo = fabrica.abrir(&ctx_a).unwrap();

    alca.servico()
        .unwrap()
        .criar_segredo(novo_segredo_inventado(
            "SEGREDO_TROCA",
            "api.exemplo.com",
            Aprovacao::Never,
            "valor-inventado-troca",
        ))
        .unwrap();

    modulo.trocar_chave(&chave_b).unwrap();
    fabrica.fechar();
    assert!(alca.servico().is_none());

    // Chave antiga falha; chave nova abre e preserva o segredo.
    assert!(CofreArquivo::abrir(dados.path(), &chave_a).is_err());
    let ctx_b = contexto_teste(&cofre, &dados, Some(chave_b), None);
    let _modulo_b = fabrica.abrir(&ctx_b).unwrap();
    let resumos = alca.servico().unwrap().resumo_segredos();
    assert!(resumos.iter().any(|s| s.nome == "SEGREDO_TROCA"));
}

#[test]
fn resumo_do_catalogo_fica_em_cache_invalida_e_recarrega() {
    let cofre = TempDir::new().unwrap();
    let dados = TempDir::new().unwrap();
    let alca = AlcaSegredos::nova();
    let fabrica = FabricaSegredos { alca: alca.clone() };
    let ctx = contexto_teste(&cofre, &dados, Some(Chave::de_bytes([7; 32])), None);
    let _modulo = fabrica.abrir(&ctx).unwrap();
    let serv = alca.servico().unwrap();

    // A primeira leitura monta o JSON; a segunda devolve o mesmo cache.
    let primeiro = serv.resumo_catalogo_api_json();
    let resumo: serde_json::Value = serde_json::from_str(&primeiro).unwrap();
    for chave in ["pacotes", "instancias", "tools", "requests", "avisos"] {
        assert!(resumo[chave].is_array(), "faltou {chave}: {resumo}");
    }
    let segundo = serv.resumo_catalogo_api_json();
    assert!(Arc::ptr_eq(&primeiro, &segundo));

    // Mudar o cofre de segredos troca o redator e invalida o cache.
    serv.criar_segredo(novo_segredo_inventado(
        "CACHE_FICTICIO",
        "api.exemplo.invalid",
        Aprovacao::Never,
        "valor-ficticio-do-cache",
    ))
    .unwrap();
    let terceiro = serv.resumo_catalogo_api_json();
    assert!(!Arc::ptr_eq(&segundo, &terceiro));
    assert!(!terceiro.contains("valor-ficticio-do-cache"));

    // O observador marca o catálogo como desatualizado; recarregar limpa a marca e refaz o cache.
    assert!(!serv.catalogo_desatualizado());
    serv.marcar_catalogo_desatualizado();
    assert!(serv.catalogo_desatualizado());
    let recarregado = serv.recarregar_catalogo_api();
    assert!(!serv.catalogo_desatualizado());
    assert!(!Arc::ptr_eq(&terceiro, &recarregado));
    assert!(Arc::ptr_eq(&recarregado, &serv.resumo_catalogo_api_json()));
}

#[tokio::test]
async fn servico_editar_basic_preserva_usuario_e_nao_grava_sem_mudancas() {
    use ai_ecosystem_vault::modelo::AlteracaoSegredo;
    use base64::engine::general_purpose::STANDARD as BASE64;
    use base64::Engine;

    let servidor = ServidorLocal::subir().await;
    let cofre = TempDir::new().unwrap();
    let dados = TempDir::new().unwrap();
    let alca = AlcaSegredos::nova();
    let fabrica = FabricaSegredos { alca: alca.clone() };
    let ctx = contexto_teste(&cofre, &dados, Some(Chave::de_bytes([9; 32])), None);
    let modulo = fabrica.abrir(&ctx).unwrap();
    let serv = alca.servico().unwrap();

    let criado = serv
        .criar_segredo(NovoSegredo {
            nome: "JIRA_SINTETICO".to_string(),
            tipo: TipoSegredo::Basic,
            usuario: Some("servico-usuario".to_string()),
            valor: ValorSecreto::novo("segredo-servico-inicial-001"),
            descricao: "Inicial".to_string(),
            hosts_permitidos: vec![servidor.host()],
            qualquer_host: false,
            acesso_total: false,
            http_localhost: true,
            posicao_url: false,
            posicao_corpo: false,
            aprovacao: Aprovacao::Never,
        })
        .unwrap();
    assert!(criado.tem_usuario);

    let cache_antes = serv.resumo_catalogo_api_json();

    // Sem mudanças: não atualiza carimbo e não invalida o cache.
    let sem_mudanca = serv
        .editar_segredo(
            "JIRA_SINTETICO",
            AlteracaoSegredo {
                descricao: Some("Inicial".to_string()),
                hosts_permitidos: Some(vec![servidor.host()]),
                ..AlteracaoSegredo::default()
            },
        )
        .unwrap();
    assert_eq!(sem_mudanca.atualizado_em, criado.atualizado_em);
    assert!(Arc::ptr_eq(&cache_antes, &serv.resumo_catalogo_api_json()));

    // Editar valor, descrição e hosts mantendo o usuário (usuario ausente).
    let apos_edicao = serv
        .editar_segredo(
            "JIRA_SINTETICO",
            AlteracaoSegredo {
                valor: Some(ValorSecreto::novo("segredo-servico-editado-002")),
                descricao: Some("Editada".to_string()),
                hosts_permitidos: Some(vec![servidor.host(), "extra.exemplo.invalid".to_string()]),
                ..AlteracaoSegredo::default()
            },
        )
        .unwrap();
    assert!(apos_edicao.tem_usuario);
    assert_eq!(apos_edicao.descricao, "Editada");
    assert_ne!(apos_edicao.atualizado_em, criado.atualizado_em);

    // O adaptador interno envia Basic base64(usuario:valor) correto após a edição.
    let adaptador = modulo.cofre_segredos().unwrap();
    let resp = adaptador
        .requisicao(
            PedidoHttpInterno {
                metodo: "GET".to_string(),
                url: servidor.url("/eco"),
                cabecalhos: vec![(
                    "Authorization".to_string(),
                    "{{basic:JIRA_SINTETICO}}".to_string(),
                )],
                corpo: None,
                tempo_limite_ms: Some(2000),
                corpo_cru: false,
            },
            "teste",
        )
        .await
        .unwrap();
    assert_eq!(resp.status, 200);
    assert!(!resp.corpo.contains("servico-usuario"));
    assert!(!resp.corpo.contains("segredo-servico-editado-002"));
    let esperado_b64 = BASE64.encode("servico-usuario:segredo-servico-editado-002");
    assert!(!resp.corpo.contains(&esperado_b64));
    assert!(resp.corpo.contains("[REDACTED]"));
}

#[test]
fn codigo_pendente_eh_idempotente_ate_confirmacao_explicita() {
    let cofre = TempDir::new().unwrap();
    let dados = TempDir::new().unwrap();
    let alca = AlcaSegredos::nova();
    let fabrica = FabricaSegredos { alca: alca.clone() };

    let ctx = contexto_teste(&cofre, &dados, Some(Chave::de_bytes([13; 32])), None);
    let modulo = fabrica.abrir(&ctx).unwrap();

    // Leituras repetidas (ex.: dupla montagem em StrictMode ou reabertura do assistente) não consomem o código.
    let primeira = alca.codigo_pendente().expect("código gerado na criação");
    let segunda = alca
        .codigo_pendente()
        .expect("código preservado na 2ª leitura");
    let terceira = alca
        .codigo_pendente()
        .expect("código preservado na 3ª leitura");
    assert_eq!(primeira.as_str(), segunda.as_str());
    assert_eq!(segunda.as_str(), terceira.as_str());
    assert!(modulo.codigo_pendente());
    assert!(alca.servico().unwrap().estado_segredos().codigo_pendente);

    // Só a confirmação explícita remove o código pendente da memória.
    assert!(alca.confirmar_codigo_pendente());
    assert!(alca.codigo_pendente().is_none());
    assert!(!alca.confirmar_codigo_pendente());
    assert!(!modulo.codigo_pendente());
    assert!(!alca.servico().unwrap().estado_segredos().codigo_pendente);
}

#[tokio::test]
async fn fluxo_completo_recuperacao_e_regeneracao_de_codigo_no_servico() {
    use ai_ecosystem_core::servico::Servico;

    let ouvinte = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let porta = u32::from(ouvinte.local_addr().unwrap().port());
    drop(ouvinte);

    let cofre = TempDir::new().unwrap();
    let dados = TempDir::new().unwrap();
    let alca = AlcaSegredos::nova();
    let fabrica: Arc<dyn FabricaModulo> = Arc::new(FabricaSegredos { alca: alca.clone() });

    let mut servico =
        Servico::com_fabricas(dados.path().to_path_buf(), vec![Arc::clone(&fabrica)]).unwrap();
    servico.definir_recuperador(Arc::new(|pasta_dados, codigo, nova_chave| {
        recuperar_com_codigo(pasta_dados, codigo, nova_chave)
            .map_err(|e| ErroNucleo::Modulo(e.to_string()))
    }));

    // 1. Configuração inicial gera o código e mantém estado.codigo_pendente até confirmação.
    servico
        .configurar(
            cofre.path().to_path_buf(),
            porta,
            "senha-inicial-sintetica-1",
        )
        .await
        .unwrap();
    assert!(servico.estado().codigo_pendente);
    let codigo_inicial = alca.codigo_pendente().expect("código inicial disponível");
    assert_eq!(
        alca.codigo_pendente().unwrap().as_str(),
        codigo_inicial.as_str()
    );
    assert!(alca.confirmar_codigo_pendente());
    assert!(!servico.estado().codigo_pendente);

    // 2. Grava segredo, value e token com plugin associado.
    {
        let serv = alca.servico().unwrap();
        serv.criar_segredo(novo_segredo_inventado(
            "TOKEN_TESTE",
            "exemplo.invalid",
            Aprovacao::Never,
            "segredo-sintetico-teste",
        ))
        .unwrap();
        serv.criar_valor(NovoValor {
            nome: "BASE_URL_TESTE".to_string(),
            tipo: TipoValor::Url,
            valor: ValorSecreto::novo("https://exemplo.invalid"),
            descricao: "URL sintética".to_string(),
            hosts_permitidos: vec!["exemplo.invalid".to_string()],
        })
        .unwrap();
    }
    let mut tokens_plugin = BTreeMap::new();
    tokens_plugin.insert(
        "AI-Ecosystem".to_string(),
        "token-plugin-sintetico".to_string(),
    );
    servico
        .emitir_token("Claude Code", "claude-code", &tokens_plugin)
        .unwrap();
    servico.travar().await.unwrap();

    // 3. Reabre como no início normal (iniciar_aberto -> segredos travados).
    let ouvinte2 = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let _porta_atual = ouvinte2.local_addr().unwrap().port();
    drop(ouvinte2);

    let alca2 = AlcaSegredos::nova();
    let fabrica2: Arc<dyn FabricaModulo> = Arc::new(FabricaSegredos {
        alca: alca2.clone(),
    });
    let mut servico2 =
        Servico::com_fabricas(dados.path().to_path_buf(), vec![Arc::clone(&fabrica2)]).unwrap();
    servico2.definir_recuperador(Arc::new(|pasta_dados, codigo, nova_chave| {
        recuperar_com_codigo(pasta_dados, codigo, nova_chave)
            .map_err(|e| ErroNucleo::Modulo(e.to_string()))
    }));
    servico2.iniciar_aberto().await.unwrap();
    assert!(!servico2.segredos_destravados());
    assert!(!servico2.estado().codigo_pendente);

    // Código errado falha com a mensagem esperada e preserva tokens do plugin.
    let erro_codigo = servico2
        .recuperar_senha(
            "0000-0000-0000-0000-0000-0000-0000-0000",
            "senha-recuperada-sintetica-2",
        )
        .await
        .unwrap_err();
    assert!(erro_codigo.to_string().contains("não confere"));
    assert!(servico2.clientes_resumo().unwrap()[0].tem_token_plugin);

    // Recuperação com o código inicial descarta tokens do plugin e recifra o cofre.
    let descartados = servico2
        .recuperar_senha(&codigo_inicial, "senha-recuperada-sintetica-2")
        .await
        .unwrap();
    assert_eq!(descartados, 1);
    assert!(!servico2.clientes_resumo().unwrap()[0].tem_token_plugin);

    // Senha antiga falha; nova senha libera segredos e preserva dados.
    assert!(matches!(
        servico2
            .destravar_segredos("senha-inicial-sintetica-1")
            .await,
        Err(ErroNucleo::SenhaIncorreta)
    ));
    servico2
        .destravar_segredos("senha-recuperada-sintetica-2")
        .await
        .unwrap();
    {
        let serv2 = alca2.servico().unwrap();
        assert_eq!(serv2.resumo_segredos().len(), 1);
        assert_eq!(serv2.resumo_segredos()[0].nome, "TOKEN_TESTE");
        assert_eq!(serv2.resumo_valores().len(), 1);
        assert_eq!(serv2.resumo_valores()[0].nome, "BASE_URL_TESTE");
    }

    // 4. Gerar novo código invalida o anterior e o novo código continua recuperando.
    let novo_codigo = {
        let serv2 = alca2.servico().unwrap();
        serv2.novo_codigo().unwrap()
    };
    assert_ne!(novo_codigo.as_str(), codigo_inicial.as_str());
    assert!(matches!(
        CofreArquivo::abrir_com_codigo(dados.path(), &codigo_inicial),
        Err(ErroSegredos::CodigoInvalido)
    ));

    servico2.travar_segredos().await.unwrap();
    assert!(servico2
        .recuperar_senha(&codigo_inicial, "senha-nao-deve-valer-3")
        .await
        .is_err());
    let descartados_pos = servico2
        .recuperar_senha(&novo_codigo, "senha-final-sintetica-3")
        .await
        .unwrap();
    assert_eq!(descartados_pos, 0);
    servico2
        .destravar_segredos("senha-final-sintetica-3")
        .await
        .unwrap();
    assert_eq!(alca2.servico().unwrap().resumo_segredos().len(), 1);

    servico2.travar().await.unwrap();
}
