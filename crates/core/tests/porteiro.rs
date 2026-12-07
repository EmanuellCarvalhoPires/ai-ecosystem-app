//! Testes de integração das aprovações do porteiro.

use std::sync::Arc;
use std::time::{Duration, Instant};

use ai_ecosystem_core::porteiro::{
    Aprovacoes, DecisaoAprovacao, PedidoAprovacao, LIMITE_DECIDIDAS,
};

fn pedido_de_teste(id: &str) -> PedidoAprovacao {
    PedidoAprovacao {
        id: id.to_string(),
        tool: "git_push".to_string(),
        agente: "Claude Code".to_string(),
        sessao: "sessao-1".to_string(),
        projeto: None,
        resumo_args: "{}".to_string(),
        criado_em: chrono::Utc::now().to_rfc3339(),
    }
}

async fn esperar_pendentes(aprovacoes: &Aprovacoes, quantidade: usize) {
    let limite = Instant::now() + Duration::from_secs(5);
    while aprovacoes.pendentes().len() < quantidade {
        assert!(Instant::now() < limite, "os pedidos não apareceram");
        tokio::time::sleep(Duration::from_millis(5)).await;
    }
}

#[tokio::test]
async fn decidida_aprovada_fica_registrada() {
    let aprovacoes = Aprovacoes::nova();
    let espera = Duration::from_secs(30);
    let tarefa = tokio::spawn({
        let aprovacoes = aprovacoes.clone();
        async move { aprovacoes.pedir(pedido_de_teste("ap1"), espera).await }
    });
    esperar_pendentes(&aprovacoes, 1).await;

    assert!(aprovacoes.decidir("ap1", true));

    assert_eq!(tarefa.await.unwrap(), DecisaoAprovacao::Aprovado);
    let decididas = aprovacoes.decididas_hoje();
    assert_eq!(decididas.len(), 1);
    assert_eq!(decididas[0].decisao, "aprovado");
    assert_eq!(decididas[0].pedido.id, "ap1");
    assert!(chrono::DateTime::parse_from_rfc3339(&decididas[0].decidido_em).is_ok());
}

#[tokio::test]
async fn decidida_recusada_fica_registrada() {
    let aprovacoes = Aprovacoes::nova();
    let espera = Duration::from_secs(30);
    let tarefa = tokio::spawn({
        let aprovacoes = aprovacoes.clone();
        async move { aprovacoes.pedir(pedido_de_teste("rc1"), espera).await }
    });
    esperar_pendentes(&aprovacoes, 1).await;

    assert!(aprovacoes.decidir("rc1", false));

    assert_eq!(tarefa.await.unwrap(), DecisaoAprovacao::Recusado);
    let decididas = aprovacoes.decididas_hoje();
    assert_eq!(decididas.len(), 1);
    assert_eq!(decididas[0].decisao, "recusado");
    assert_eq!(decididas[0].pedido.id, "rc1");
}

#[tokio::test]
async fn pedido_expirado_fica_registrado() {
    let aprovacoes = Aprovacoes::nova();

    let decisao = aprovacoes
        .pedir(pedido_de_teste("ex1"), Duration::from_millis(50))
        .await;

    assert_eq!(decisao, DecisaoAprovacao::Expirado);
    let decididas = aprovacoes.decididas_hoje();
    assert_eq!(decididas.len(), 1);
    assert_eq!(decididas[0].decisao, "expirado");
    assert_eq!(decididas[0].pedido.id, "ex1");
}

#[tokio::test]
async fn recusar_todas_registra_recusado() {
    let aprovacoes = Aprovacoes::nova();
    let espera = Duration::from_secs(30);
    let primeiro = tokio::spawn({
        let aprovacoes = aprovacoes.clone();
        async move { aprovacoes.pedir(pedido_de_teste("rt1"), espera).await }
    });
    let segundo = tokio::spawn({
        let aprovacoes = aprovacoes.clone();
        async move { aprovacoes.pedir(pedido_de_teste("rt2"), espera).await }
    });
    esperar_pendentes(&aprovacoes, 2).await;

    assert_eq!(aprovacoes.recusar_todas(), 2);

    assert_eq!(primeiro.await.unwrap(), DecisaoAprovacao::Recusado);
    assert_eq!(segundo.await.unwrap(), DecisaoAprovacao::Recusado);
    let decididas = aprovacoes.decididas_hoje();
    assert_eq!(decididas.len(), 2);
    assert!(decididas.iter().all(|d| d.decisao == "recusado"));
}

#[tokio::test]
async fn decididas_limitadas_a_200_mais_recente_primeiro() {
    let aprovacoes = Aprovacoes::nova();
    let copia = aprovacoes.clone();
    // O aviso aprova na hora, para decidir os pedidos em sequência.
    aprovacoes.definir_aviso(Arc::new(move |pedido: PedidoAprovacao| {
        assert!(copia.decidir(&pedido.id, true));
    }));
    for indice in 0..205 {
        let decisao = aprovacoes
            .pedir(
                pedido_de_teste(&format!("p{indice}")),
                Duration::from_secs(5),
            )
            .await;
        assert_eq!(decisao, DecisaoAprovacao::Aprovado);
    }

    let decididas = aprovacoes.decididas_hoje();

    assert_eq!(decididas.len(), LIMITE_DECIDIDAS);
    assert_eq!(decididas[0].pedido.id, "p204");
    assert_eq!(decididas[199].pedido.id, "p5");
}
