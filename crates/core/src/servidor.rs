//! Servidor HTTP do app, só em 127.0.0.1: GET /saude e, quando pedido, o MCP em /mcp.

use std::net::Ipv4Addr;
use std::sync::Arc;
use std::time::Duration;

use axum::routing::get;
use axum::{Json, Router};
use tokio::net::TcpListener;
use tokio::sync::oneshot;
use tokio::task::JoinHandle;

use crate::clientes::Autenticador;
use crate::erros::{ErroNucleo, Resultado};
use crate::mcp::{rotas_mcp, Despachante};

/// Servidor HTTP, só em 127.0.0.1, com GET /saude e, opcionalmente, o MCP.
pub struct Servidor {
    porta: u16,
    desligar: Option<oneshot::Sender<()>>,
    tarefa: Option<JoinHandle<()>>,
}

/// Nome antigo, mantido para quem ainda usa só a rota de saúde.
pub type ServidorSaude = Servidor;

/// Abre a porta em 127.0.0.1 e devolve o ouvinte com a porta real.
async fn abrir(porta: u16) -> Resultado<(TcpListener, u16)> {
    let ouvinte = TcpListener::bind((Ipv4Addr::LOCALHOST, porta))
        .await
        .map_err(|_| ErroNucleo::PortaEmUso(porta))?;
    let porta_real = ouvinte
        .local_addr()
        .map_err(|_| ErroNucleo::PortaEmUso(porta))?
        .port();
    Ok((ouvinte, porta_real))
}

impl Servidor {
    /// Abre a porta e começa a responder só /saude. Porta 0 deixa o sistema escolher.
    pub async fn iniciar(porta: u16) -> Resultado<Self> {
        let (ouvinte, porta_real) = abrir(porta).await?;
        let rotas = Router::new().route("/saude", get(saude));
        Ok(Self::servir(ouvinte, porta_real, rotas))
    }

    /// Abre a porta e responde /saude e o MCP em /mcp. Porta 0 deixa o sistema escolher.
    pub async fn iniciar_com_mcp(
        porta: u16,
        autenticador: Arc<dyn Autenticador>,
        despachante: Arc<dyn Despachante>,
    ) -> Resultado<Self> {
        let (ouvinte, porta_real) = abrir(porta).await?;
        let rotas = Router::new().route("/saude", get(saude)).merge(rotas_mcp(
            porta_real,
            autenticador,
            despachante,
        ));
        Ok(Self::servir(ouvinte, porta_real, rotas))
    }

    /// Serve as rotas numa tarefa, com desligamento gracioso pelo sinal.
    fn servir(ouvinte: TcpListener, porta_real: u16, rotas: Router) -> Self {
        let (desligar, sinal) = oneshot::channel::<()>();
        let tarefa = tokio::spawn(async move {
            let _ = axum::serve(ouvinte, rotas)
                .with_graceful_shutdown(async move {
                    let _ = sinal.await;
                })
                .await;
        });
        Self {
            porta: porta_real,
            desligar: Some(desligar),
            tarefa: Some(tarefa),
        }
    }

    /// Porta em que o servidor está escutando.
    pub fn porta(&self) -> u16 {
        self.porta
    }

    /// Para o servidor e espera até 3 s; depois disso, aborta a tarefa.
    pub async fn parar(mut self) {
        if let Some(desligar) = self.desligar.take() {
            let _ = desligar.send(());
        }
        if let Some(mut tarefa) = self.tarefa.take() {
            if tokio::time::timeout(Duration::from_secs(3), &mut tarefa)
                .await
                .is_err()
            {
                tarefa.abort();
            }
        }
    }
}

impl Drop for Servidor {
    fn drop(&mut self) {
        if let Some(desligar) = self.desligar.take() {
            let _ = desligar.send(());
        }
    }
}

async fn saude() -> Json<serde_json::Value> {
    Json(serde_json::json!({ "status": "ok", "versao": crate::VERSAO }))
}

#[cfg(test)]
mod testes {
    use super::*;

    #[tokio::test]
    async fn saude_responde_200_com_status_e_versao() {
        let servidor = ServidorSaude::iniciar(0).await.unwrap();
        let porta = servidor.porta();
        assert!(porta > 0);
        let resposta = reqwest::get(format!("http://127.0.0.1:{porta}/saude"))
            .await
            .unwrap();
        assert_eq!(resposta.status(), 200);
        let corpo: serde_json::Value = resposta.json().await.unwrap();
        assert_eq!(
            corpo,
            serde_json::json!({"status": "ok", "versao": crate::VERSAO})
        );
        servidor.parar().await;
    }

    #[tokio::test]
    async fn depois_de_parar_a_porta_fecha() {
        let servidor = ServidorSaude::iniciar(0).await.unwrap();
        let porta = servidor.porta();
        servidor.parar().await;
        let conexao = tokio::time::timeout(
            Duration::from_secs(3),
            tokio::net::TcpStream::connect(("127.0.0.1", porta)),
        )
        .await;
        assert!(!matches!(conexao, Ok(Ok(_))));
    }

    #[tokio::test]
    async fn porta_ocupada_devolve_porta_em_uso() {
        let ocupado = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let porta = ocupado.local_addr().unwrap().port();
        let resultado = ServidorSaude::iniciar(porta).await;
        assert!(matches!(resultado, Err(ErroNucleo::PortaEmUso(p)) if p == porta));
    }
}
