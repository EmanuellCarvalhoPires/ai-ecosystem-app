//! Testes de integração do cofre de segredos (segredos.enc).

use std::fs;
use tempfile::tempdir;

use ai_ecosystem_core::cripto::Chave;
use ai_ecosystem_vault::cofre::{recuperar_com_codigo, CofreArquivo};
use ai_ecosystem_vault::erros::ErroSegredos;
use ai_ecosystem_vault::modelo::{
    Aprovacao, NovoSegredo, NovoValor, TipoSegredo, TipoValor, ValorSecreto,
};

#[test]
fn ciclo_completo_do_cofre_de_segredos() {
    let dir = tempdir().unwrap();
    let chave_a = Chave::de_bytes([7u8; 32]);
    let chave_b = Chave::de_bytes([8u8; 32]);

    // 1. Criar cofre
    let (mut cofre, codigo_c) = CofreArquivo::criar(dir.path(), &chave_a).unwrap();
    assert!(CofreArquivo::existe(dir.path()));

    // 2. Adicionar segredo e value de teste
    let segredo = cofre
        .adicionar_segredo(NovoSegredo {
            nome: "SEGREDO_TESTE".to_string(),
            tipo: TipoSegredo::Token,
            usuario: None,
            valor: ValorSecreto::novo("valor-de-teste-0000000000000001"),
            descricao: "segredo para checagem".to_string(),
            hosts_permitidos: vec!["api.teste.com".to_string()],
            qualquer_host: false,
            acesso_total: false,
            http_localhost: false,
            posicao_url: false,
            posicao_corpo: false,
            aprovacao: Aprovacao::Never,
        })
        .unwrap();

    let valor = cofre
        .adicionar_valor(
            NovoValor {
                nome: "VALOR_TESTE".to_string(),
                tipo: TipoValor::Texto,
                valor: ValorSecreto::novo("texto-de-configuracao"),
                descricao: "config geral".to_string(),
                hosts_permitidos: vec![],
            },
            Some("agente-teste".to_string()),
        )
        .unwrap();

    assert_eq!(segredo.nome, "SEGREDO_TESTE");
    assert_eq!(valor.nome, "VALOR_TESTE");

    // 3. Reabrir com chave A e ler mesmo conteúdo
    let cofre_aberto = CofreArquivo::abrir(dir.path(), &chave_a).unwrap();
    assert_eq!(cofre_aberto.segredos().len(), 1);
    assert_eq!(cofre_aberto.valores().len(), 1);
    assert_eq!(
        cofre_aberto.segredo("SEGREDO_TESTE").unwrap().valor.expor(),
        "valor-de-teste-0000000000000001"
    );
    assert_eq!(
        cofre_aberto.valor("VALOR_TESTE").unwrap().valor.expor(),
        "texto-de-configuracao"
    );

    // 4. Abrir com chave B devolve SenhaNaoAbre e nada é alterado no arquivo
    let bytes_antes = fs::read(CofreArquivo::caminho_padrao(dir.path())).unwrap();
    let err_b = CofreArquivo::abrir(dir.path(), &chave_b).unwrap_err();
    assert!(matches!(err_b, ErroSegredos::SenhaNaoAbre));
    let bytes_depois = fs::read(CofreArquivo::caminho_padrao(dir.path())).unwrap();
    assert_eq!(bytes_antes, bytes_depois);

    // 5. Abrir com código C devolve os mesmos segredos
    let cofre_cod = CofreArquivo::abrir_com_codigo(dir.path(), &codigo_c).unwrap();
    assert_eq!(
        cofre_cod.segredo("SEGREDO_TESTE").unwrap().valor.expor(),
        "valor-de-teste-0000000000000001"
    );

    // 6. Código incorreto devolve CodigoInvalido
    let err_cod_invalido =
        CofreArquivo::abrir_com_codigo(dir.path(), "AAAA-BBBB-CCCC-DDDD-EEEE-FFFF-0000-1111")
            .unwrap_err();
    assert!(matches!(err_cod_invalido, ErroSegredos::CodigoInvalido));

    // Código malformado (comprimento errado) também devolve CodigoInvalido
    let err_cod_curto = CofreArquivo::abrir_com_codigo(dir.path(), "ABCD-1234").unwrap_err();
    assert!(matches!(err_cod_curto, ErroSegredos::CodigoInvalido));

    // 7. Recifrar para chave B: abre com B, falha com A, código C continua abrindo
    cofre.recifrar_para(&chave_b).unwrap();
    assert!(CofreArquivo::abrir(dir.path(), &chave_b).is_ok());
    assert!(matches!(
        CofreArquivo::abrir(dir.path(), &chave_a).unwrap_err(),
        ErroSegredos::SenhaNaoAbre
    ));
    assert!(CofreArquivo::abrir_com_codigo(dir.path(), &codigo_c).is_ok());

    // 8. novo_codigo gera novo código e invalida o anterior
    let novo_codigo = cofre.novo_codigo().unwrap();
    assert!(CofreArquivo::abrir_com_codigo(dir.path(), &novo_codigo).is_ok());
    assert!(matches!(
        CofreArquivo::abrir_com_codigo(dir.path(), &codigo_c).unwrap_err(),
        ErroSegredos::CodigoInvalido
    ));

    // 9. Os bytes do arquivo segredos.enc não contêm o valor nem os nomes em texto claro
    let arquivo_bytes = fs::read(CofreArquivo::caminho_padrao(dir.path())).unwrap();
    let arquivo_texto = String::from_utf8_lossy(&arquivo_bytes);
    assert!(!arquivo_texto.contains("valor-de-teste-0000000000000001"));
    assert!(!arquivo_texto.contains("SEGREDO_TESTE"));
    assert!(!arquivo_texto.contains("VALOR_TESTE"));
    assert!(!arquivo_texto.contains("texto-de-configuracao"));
}

#[test]
fn validacoes_de_nome_repetido_e_namespace_compartilhado() {
    let dir = tempdir().unwrap();
    let chave = Chave::de_bytes([7u8; 32]);
    let (mut cofre, _) = CofreArquivo::criar(dir.path(), &chave).unwrap();

    cofre
        .adicionar_segredo(NovoSegredo {
            nome: "VARIAVEL_COMPARTILHADA".to_string(),
            tipo: TipoSegredo::Token,
            usuario: None,
            valor: ValorSecreto::novo("segredo-1"),
            descricao: "desc".to_string(),
            hosts_permitidos: vec![],
            qualquer_host: false,
            acesso_total: false,
            http_localhost: false,
            posicao_url: false,
            posicao_corpo: false,
            aprovacao: Aprovacao::Never,
        })
        .unwrap();

    // Tentar adicionar outro segredo com o mesmo nome falha
    let err_segredo = cofre
        .adicionar_segredo(NovoSegredo {
            nome: "VARIAVEL_COMPARTILHADA".to_string(),
            tipo: TipoSegredo::Bearer,
            usuario: None,
            valor: ValorSecreto::novo("outro-valor"),
            descricao: "desc".to_string(),
            hosts_permitidos: vec![],
            qualquer_host: false,
            acesso_total: false,
            http_localhost: false,
            posicao_url: false,
            posicao_corpo: false,
            aprovacao: Aprovacao::Never,
        })
        .unwrap_err();
    assert!(matches!(err_segredo, ErroSegredos::NomeRepetido(_)));

    // Tentar adicionar um Value com o mesmo nome de um segredo existente falha
    let err_valor = cofre
        .adicionar_valor(
            NovoValor {
                nome: "VARIAVEL_COMPARTILHADA".to_string(),
                tipo: TipoValor::Texto,
                valor: ValorSecreto::novo("valor-conflitante"),
                descricao: "desc".to_string(),
                hosts_permitidos: vec![],
            },
            None,
        )
        .unwrap_err();
    assert!(matches!(err_valor, ErroSegredos::NomeRepetido(_)));
}

#[test]
fn tipo_basic_sem_usuario_falha() {
    let dir = tempdir().unwrap();
    let chave = Chave::de_bytes([7u8; 32]);
    let (mut cofre, _) = CofreArquivo::criar(dir.path(), &chave).unwrap();

    // Sem usuário
    let err_sem_usuario = cofre
        .adicionar_segredo(NovoSegredo {
            nome: "MEU_BASIC".to_string(),
            tipo: TipoSegredo::Basic,
            usuario: None,
            valor: ValorSecreto::novo("senha123"),
            descricao: "desc".to_string(),
            hosts_permitidos: vec![],
            qualquer_host: false,
            acesso_total: false,
            http_localhost: false,
            posicao_url: false,
            posicao_corpo: false,
            aprovacao: Aprovacao::Never,
        })
        .unwrap_err();
    assert!(matches!(
        err_sem_usuario,
        ErroSegredos::UsuarioObrigatorio(_)
    ));

    // Com usuário em branco
    let err_usuario_vazio = cofre
        .adicionar_segredo(NovoSegredo {
            nome: "MEU_BASIC".to_string(),
            tipo: TipoSegredo::Basic,
            usuario: Some("   ".to_string()),
            valor: ValorSecreto::novo("senha123"),
            descricao: "desc".to_string(),
            hosts_permitidos: vec![],
            qualquer_host: false,
            acesso_total: false,
            http_localhost: false,
            posicao_url: false,
            posicao_corpo: false,
            aprovacao: Aprovacao::Never,
        })
        .unwrap_err();
    assert!(matches!(
        err_usuario_vazio,
        ErroSegredos::UsuarioObrigatorio(_)
    ));
}

#[test]
fn importar_ignora_existentes_e_grava_uma_vez() {
    let dir = tempdir().unwrap();
    let chave = Chave::de_bytes([7u8; 32]);
    let (mut cofre, _) = CofreArquivo::criar(dir.path(), &chave).unwrap();

    cofre
        .adicionar_segredo(NovoSegredo {
            nome: "EXISTENTE".to_string(),
            tipo: TipoSegredo::Token,
            usuario: None,
            valor: ValorSecreto::novo("valor-original"),
            descricao: "original".to_string(),
            hosts_permitidos: vec![],
            qualquer_host: false,
            acesso_total: false,
            http_localhost: false,
            posicao_url: false,
            posicao_corpo: false,
            aprovacao: Aprovacao::Never,
        })
        .unwrap();

    let segredos_para_importar = vec![
        ai_ecosystem_vault::modelo::Segredo {
            id: "id-1".to_string(),
            nome: "EXISTENTE".to_string(),
            tipo: TipoSegredo::Token,
            usuario: None,
            valor: ValorSecreto::novo("valor-novo-ignorado"),
            descricao: "".to_string(),
            hosts_permitidos: vec![],
            qualquer_host: false,
            acesso_total: false,
            http_localhost: false,
            posicao_url: false,
            posicao_corpo: false,
            aprovacao: Aprovacao::Never,
            criado_em: "2026-11-13T00:00:00.000Z".to_string(),
            atualizado_em: "2026-11-13T00:00:00.000Z".to_string(),
            usado_em: None,
        },
        ai_ecosystem_vault::modelo::Segredo {
            id: "id-2".to_string(),
            nome: "NOVO_SEGREDO".to_string(),
            tipo: TipoSegredo::Bearer,
            usuario: None,
            valor: ValorSecreto::novo("token-novo"),
            descricao: "".to_string(),
            hosts_permitidos: vec![],
            qualquer_host: false,
            acesso_total: false,
            http_localhost: false,
            posicao_url: false,
            posicao_corpo: false,
            aprovacao: Aprovacao::Never,
            criado_em: "2026-11-13T00:00:00.000Z".to_string(),
            atualizado_em: "2026-11-13T00:00:00.000Z".to_string(),
            usado_em: None,
        },
    ];

    let valores_para_importar = vec![ai_ecosystem_vault::modelo::Valor {
        id: "id-3".to_string(),
        nome: "NOVO_VALOR".to_string(),
        tipo: TipoValor::Texto,
        valor: ValorSecreto::novo("conteudo"),
        descricao: "".to_string(),
        hosts_permitidos: vec![],
        criado_por: None,
        criado_em: "2026-11-13T00:00:00.000Z".to_string(),
        atualizado_em: "2026-11-13T00:00:00.000Z".to_string(),
        usado_em: None,
    }];

    let (seg_count, val_count, ignorados) = cofre
        .importar(segredos_para_importar, valores_para_importar)
        .unwrap();

    assert_eq!(seg_count, 1);
    assert_eq!(val_count, 1);
    assert_eq!(ignorados, vec!["EXISTENTE"]);

    // Confere que o original não foi sobrescrito
    let s = cofre.segredo("EXISTENTE").unwrap();
    assert_eq!(s.valor.expor(), "valor-original");

    // E os novos foram adicionados
    assert!(cofre.segredo("NOVO_SEGREDO").is_some());
    assert!(cofre.valor("NOVO_VALOR").is_some());
}

#[test]
fn marcar_uso_e_remover() {
    let dir = tempdir().unwrap();
    let chave = Chave::de_bytes([7u8; 32]);
    let (mut cofre, _) = CofreArquivo::criar(dir.path(), &chave).unwrap();

    cofre
        .adicionar_segredo(NovoSegredo {
            nome: "S1".to_string(),
            tipo: TipoSegredo::Token,
            usuario: None,
            valor: ValorSecreto::novo("v1"),
            descricao: "".to_string(),
            hosts_permitidos: vec![],
            qualquer_host: false,
            acesso_total: false,
            http_localhost: false,
            posicao_url: false,
            posicao_corpo: false,
            aprovacao: Aprovacao::Never,
        })
        .unwrap();

    assert!(cofre.segredo("S1").unwrap().usado_em.is_none());

    cofre.marcar_uso(&["S1".to_string()]).unwrap();
    assert!(cofre.segredo("S1").unwrap().usado_em.is_some());

    assert!(cofre.remover_segredo("S1").unwrap());
    assert!(!cofre.remover_segredo("S1").unwrap());
    assert!(!cofre.nome_existe("S1"));
}

#[test]
fn recuperar_com_codigo_troca_a_chave_de_abertura() {
    let dir = tempdir().unwrap();
    let chave_a = Chave::de_bytes([11u8; 32]);
    let chave_b = Chave::de_bytes([22u8; 32]);

    let (mut cofre, codigo) = CofreArquivo::criar(dir.path(), &chave_a).unwrap();
    cofre
        .adicionar_segredo(NovoSegredo {
            nome: "CHAVE_API".to_string(),
            tipo: TipoSegredo::Token,
            usuario: None,
            valor: ValorSecreto::novo("valor-de-teste-recuperacao"),
            descricao: "".to_string(),
            hosts_permitidos: vec![],
            qualquer_host: false,
            acesso_total: false,
            http_localhost: false,
            posicao_url: false,
            posicao_corpo: false,
            aprovacao: Aprovacao::Never,
        })
        .unwrap();
    drop(cofre);

    // Código inválido não altera a chave.
    let err = recuperar_com_codigo(
        dir.path(),
        "0000-0000-0000-0000-0000-0000-0000-0000",
        &chave_b,
    )
    .unwrap_err();
    assert!(matches!(err, ErroSegredos::CodigoInvalido));
    assert!(CofreArquivo::abrir(dir.path(), &chave_a).is_ok());

    // Código certo recifra para Chave B: abre com B e falha com A.
    recuperar_com_codigo(dir.path(), &codigo, &chave_b).unwrap();
    assert!(matches!(
        CofreArquivo::abrir(dir.path(), &chave_a).unwrap_err(),
        ErroSegredos::SenhaNaoAbre
    ));
    let reaberto = CofreArquivo::abrir(dir.path(), &chave_b).unwrap();
    assert_eq!(
        reaberto.segredo("CHAVE_API").unwrap().valor.expor(),
        "valor-de-teste-recuperacao"
    );
}

#[tokio::test]
async fn editar_basic_preserva_usuario_e_gera_cabecalho_http_correto() {
    use std::net::SocketAddr;
    use std::sync::{Arc, Mutex};

    use ai_ecosystem_core::mcp::Futuro;
    use ai_ecosystem_vault::http::{executar_http_request, Aprovador};
    use ai_ecosystem_vault::modelo::{AlteracaoSegredo, SegredoResumo};
    use ai_ecosystem_vault::placeholders::{resolver, Placeholder, TipoPlaceholder};
    use axum::extract::State;
    use axum::http::{header, HeaderMap};
    use axum::response::IntoResponse;
    use axum::routing::get;
    use axum::Router;
    use base64::engine::general_purpose::STANDARD as BASE64;
    use base64::Engine;
    use serde_json::json;

    struct SemAprovacao;
    impl Aprovador for SemAprovacao {
        fn pedir<'a>(&'a self, _resumo: String) -> Futuro<'a, bool> {
            Box::pin(async { false })
        }
    }

    async fn capturar_auth(
        State(ultimo_auth): State<Arc<Mutex<Option<String>>>>,
        headers: HeaderMap,
    ) -> impl IntoResponse {
        let auth = headers
            .get(header::AUTHORIZATION)
            .and_then(|v| v.to_str().ok())
            .unwrap_or("")
            .to_string();
        *ultimo_auth.lock().unwrap() = Some(auth.clone());
        (
            [(header::CONTENT_TYPE, "application/json")],
            json!({ "auth": auth }).to_string(),
        )
    }

    let ultimo_auth: Arc<Mutex<Option<String>>> = Arc::new(Mutex::new(None));
    let app = Router::new()
        .route("/eco", get(capturar_auth))
        .with_state(ultimo_auth.clone());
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

    let host_local = format!("127.0.0.1:{porta}");
    let url_local = format!("http://{host_local}/eco");

    let dir = tempdir().unwrap();
    let chave = Chave::de_bytes([33u8; 32]);
    let (mut cofre, _) = CofreArquivo::criar(dir.path(), &chave).unwrap();

    let criado = cofre
        .adicionar_segredo(NovoSegredo {
            nome: "CREDENCIAL_BASIC".to_string(),
            tipo: TipoSegredo::Basic,
            usuario: Some("robo-integracao".to_string()),
            valor: ValorSecreto::novo("chave-sintetica-inicial-001"),
            descricao: "Conta sintética inicial".to_string(),
            hosts_permitidos: vec![host_local.clone()],
            qualquer_host: false,
            acesso_total: false,
            http_localhost: true,
            posicao_url: false,
            posicao_corpo: false,
            aprovacao: Aprovacao::Never,
        })
        .unwrap();

    let bytes_antes = fs::read(CofreArquivo::caminho_padrao(dir.path())).unwrap();

    // Salvar sem alterações não atualiza nem regrava segredos.enc.
    let sem_mudanca = cofre
        .atualizar_segredo(
            "CREDENCIAL_BASIC",
            AlteracaoSegredo {
                tipo: Some(TipoSegredo::Basic),
                usuario: None,
                valor: None,
                descricao: Some("Conta sintética inicial".to_string()),
                hosts_permitidos: Some(vec![host_local.clone()]),
                qualquer_host: Some(false),
                acesso_total: Some(false),
                http_localhost: Some(true),
                posicao_url: Some(false),
                posicao_corpo: Some(false),
                aprovacao: Some(Aprovacao::Never),
            },
        )
        .unwrap();
    assert_eq!(sem_mudanca.atualizado_em, criado.atualizado_em);
    assert_eq!(
        fs::read(CofreArquivo::caminho_padrao(dir.path())).unwrap(),
        bytes_antes
    );

    // Editar valor, descrição e hosts mantendo o usuário (campo usuario ausente).
    let alteracao_edicao: AlteracaoSegredo = serde_json::from_value(json!({
        "valor": "chave-sintetica-editada-002",
        "descricao": "Conta sintética editada",
        "hosts_permitidos": [host_local.clone(), "extra.exemplo.invalid"]
    }))
    .unwrap();
    cofre
        .atualizar_segredo("CREDENCIAL_BASIC", alteracao_edicao)
        .unwrap();

    let reaberto = CofreArquivo::abrir(dir.path(), &chave).unwrap();
    let editado = reaberto.segredo("CREDENCIAL_BASIC").unwrap().clone();
    assert_eq!(
        editado.usuario.as_ref().map(|u| u.expor()),
        Some("robo-integracao")
    );
    assert_eq!(editado.valor.expor(), "chave-sintetica-editada-002");
    assert_eq!(editado.descricao, "Conta sintética editada");
    assert!(SegredoResumo::from(&editado).tem_usuario);

    // Resolução direta do placeholder gera Basic base64(usuario:valor).
    let esperado_1 = format!(
        "Basic {}",
        BASE64.encode("robo-integracao:chave-sintetica-editada-002")
    );
    let resolvido = resolver(
        &Placeholder {
            tipo: TipoPlaceholder::Basic,
            nome: "CREDENCIAL_BASIC".to_string(),
            campo: None,
            inicio: 0,
            fim: 25,
        },
        &editado,
    )
    .unwrap();
    assert_eq!(&*resolvido, &esperado_1);

    // Chamada HTTP local envia Basic base64(usuario:valor) correto e mascara a resposta.
    let pasta_sem_uso = dir.path().join("respostas");
    let (res1, usados1) = executar_http_request(
        json!({
            "url": url_local,
            "headers": { "Authorization": "{{basic:CREDENCIAL_BASIC}}" }
        }),
        vec![editado],
        vec![],
        &SemAprovacao,
        &pasta_sem_uso,
        None,
        None,
        "teste",
    )
    .await;
    assert_eq!(res1["isError"], json!(false));
    assert_eq!(usados1, vec!["CREDENCIAL_BASIC".to_string()]);
    assert_eq!(
        ultimo_auth.lock().unwrap().as_deref(),
        Some(esperado_1.as_str())
    );
    let texto_resp_1 = res1["content"][0]["text"].as_str().unwrap();
    assert!(!texto_resp_1.contains("robo-integracao"));
    assert!(!texto_resp_1.contains("chave-sintetica-editada-002"));
    assert!(!texto_resp_1.contains(&esperado_1));

    // Trocar explicitamente o usuário atualiza a credencial e o header enviado.
    cofre
        .atualizar_segredo(
            "CREDENCIAL_BASIC",
            AlteracaoSegredo {
                usuario: Some(ValorSecreto::novo("robo-integracao-v2")),
                ..AlteracaoSegredo::default()
            },
        )
        .unwrap();
    let trocado = CofreArquivo::abrir(dir.path(), &chave)
        .unwrap()
        .segredo("CREDENCIAL_BASIC")
        .unwrap()
        .clone();
    let esperado_2 = format!(
        "Basic {}",
        BASE64.encode("robo-integracao-v2:chave-sintetica-editada-002")
    );
    let (res2, _) = executar_http_request(
        json!({
            "url": url_local,
            "headers": { "Authorization": "{{basic:CREDENCIAL_BASIC}}" }
        }),
        vec![trocado],
        vec![],
        &SemAprovacao,
        &pasta_sem_uso,
        None,
        None,
        "teste",
    )
    .await;
    assert_eq!(res2["isError"], json!(false));
    assert_eq!(
        ultimo_auth.lock().unwrap().as_deref(),
        Some(esperado_2.as_str())
    );
}
