//! Fila de pedidos de criação de segredos enviados para a janela do app.
//!
//! O agente sugere apenas nome, tipo, domínios e descrição via `env_criar_secret`; o valor é
//! digitado pelo usuário na tela do app, respondido por [`PedidosSegredo::responder`].

use std::sync::{Arc, Mutex, MutexGuard};
use std::time::Duration;

use serde::Serialize;
use tokio::sync::oneshot;

use crate::modelo::NovoSegredo;

/// Tempo máximo que a tool `env_criar_secret` aguarda o usuário responder na tela do app.
pub const ESPERA_PEDIDO_SEGREDO: Duration = Duration::from_secs(5 * 60);

/// Pedido de criação de segredo mostrado na janela do app.
#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
pub struct PedidoSegredo {
    pub id: String,
    pub nome_sugerido: Option<String>,
    pub tipo_sugerido: Option<String>,
    pub dominios_sugeridos: Vec<String>,
    pub descricao: Option<String>,
    pub agente: String,
    pub criado_em: String,
}

/// Desfecho da espera por um pedido de criação de segredo.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RespostaPedido {
    Criar(NovoSegredo),
    Cancelado,
    Expirado,
}

type Aviso = Arc<dyn Fn(PedidoSegredo) + Send + Sync>;

/// Pedidos de criação pendentes e o aviso que notifica a janela do app.
pub struct PedidosSegredo {
    pendentes: Mutex<Vec<(PedidoSegredo, oneshot::Sender<Option<NovoSegredo>>)>>,
    aviso: Mutex<Option<Aviso>>,
}

/// Remove o pedido da fila ao sair de `pedir`, inclusive se o futuro for cancelado.
struct RemoverAoSair<'a> {
    pedidos: &'a PedidosSegredo,
    id: String,
}

impl Drop for RemoverAoSair<'_> {
    fn drop(&mut self) {
        travar(&self.pedidos.pendentes).retain(|(pedido, _)| pedido.id != self.id);
    }
}

fn travar<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(|e| e.into_inner())
}

impl PedidosSegredo {
    /// Cria uma nova fila de pedidos vazia.
    pub fn nova() -> Arc<Self> {
        Arc::new(Self {
            pendentes: Mutex::new(Vec::new()),
            aviso: Mutex::new(None),
        })
    }

    /// Define o retorno chamado sempre que um pedido novo entra na fila.
    pub fn definir_aviso(&self, aviso: Arc<dyn Fn(PedidoSegredo) + Send + Sync>) {
        *travar(&self.aviso) = Some(aviso);
    }

    /// Registra o pedido, avisa o app fora do lock e aguarda a resposta por até `espera`.
    pub async fn pedir(&self, pedido: PedidoSegredo, espera: Duration) -> RespostaPedido {
        let (emissor, receptor) = oneshot::channel();
        let _remover = RemoverAoSair {
            pedidos: self,
            id: pedido.id.clone(),
        };
        travar(&self.pendentes).push((pedido.clone(), emissor));

        // Chama o aviso fora do lock para permitir resposta síncrona imediata.
        let aviso = travar(&self.aviso).clone();
        if let Some(aviso) = aviso {
            aviso(pedido);
        }

        match tokio::time::timeout(espera, receptor).await {
            Ok(Ok(Some(novo))) => RespostaPedido::Criar(novo),
            Ok(Ok(None)) | Ok(Err(_)) => RespostaPedido::Cancelado,
            Err(_) => RespostaPedido::Expirado,
        }
    }

    /// Responde um pedido pendente. `None` significa que o usuário cancelou.
    pub fn responder(&self, id: &str, resposta: Option<NovoSegredo>) -> bool {
        let achado = {
            let mut pendentes = travar(&self.pendentes);
            pendentes
                .iter()
                .position(|(pedido, _)| pedido.id == id)
                .map(|posicao| pendentes.remove(posicao))
        };
        match achado {
            Some((_, emissor)) => {
                let _ = emissor.send(resposta);
                true
            }
            None => false,
        }
    }

    /// Cópia dos pedidos pendentes, na ordem de chegada.
    pub fn pendentes(&self) -> Vec<PedidoSegredo> {
        travar(&self.pendentes)
            .iter()
            .map(|(pedido, _)| pedido.clone())
            .collect()
    }

    /// Cancela todos os pedidos pendentes (ex.: ao travar ou limpar o módulo) e devolve o total.
    pub fn cancelar_todos(&self) -> usize {
        let todos = std::mem::take(&mut *travar(&self.pendentes));
        let quantidade = todos.len();
        for (_, emissor) in todos {
            let _ = emissor.send(None);
        }
        quantidade
    }
}

#[cfg(test)]
mod testes {
    use super::*;
    use crate::modelo::{Aprovacao, TipoSegredo, ValorSecreto};

    fn pedido_exemplo(id: &str) -> PedidoSegredo {
        PedidoSegredo {
            id: id.to_string(),
            nome_sugerido: Some("JIRA_ACME".to_string()),
            tipo_sugerido: Some("token".to_string()),
            dominios_sugeridos: vec!["acme.atlassian.net".to_string()],
            descricao: Some("Token para Jira".to_string()),
            agente: "claude".to_string(),
            criado_em: "2026-11-13T00:00:00Z".to_string(),
        }
    }

    fn novo_segredo_exemplo(nome: &str) -> NovoSegredo {
        NovoSegredo {
            nome: nome.to_string(),
            tipo: TipoSegredo::Token,
            usuario: None,
            valor: ValorSecreto::novo("valor-de-teste-nao-real-123"),
            descricao: "Criado no teste".to_string(),
            hosts_permitidos: vec!["api.exemplo.com".to_string()],
            qualquer_host: false,
            acesso_total: false,
            http_localhost: false,
            posicao_url: false,
            posicao_corpo: false,
            aprovacao: Aprovacao::Never,
        }
    }

    #[tokio::test]
    async fn responde_sincronamente_no_aviso_com_criar() {
        let fila = PedidosSegredo::nova();
        let fila_aviso = Arc::clone(&fila);
        fila.definir_aviso(Arc::new(move |pedido| {
            let ok = fila_aviso.responder(&pedido.id, Some(novo_segredo_exemplo("API_EXEMPLO")));
            assert!(ok);
        }));

        let resp = fila
            .pedir(pedido_exemplo("p1"), Duration::from_secs(5))
            .await;
        match resp {
            RespostaPedido::Criar(novo) => assert_eq!(novo.nome, "API_EXEMPLO"),
            outro => panic!("esperava Criar, veio {outro:?}"),
        }
        assert!(fila.pendentes().is_empty());
    }

    #[tokio::test]
    async fn responder_none_devolve_cancelado() {
        let fila = PedidosSegredo::nova();
        let fila_aviso = Arc::clone(&fila);
        fila.definir_aviso(Arc::new(move |pedido| {
            assert!(fila_aviso.responder(&pedido.id, None));
        }));

        let resp = fila
            .pedir(pedido_exemplo("p2"), Duration::from_secs(5))
            .await;
        assert_eq!(resp, RespostaPedido::Cancelado);
        assert!(fila.pendentes().is_empty());
        assert!(!fila.responder("p2", None));
    }

    #[tokio::test]
    async fn expira_quando_ninguem_responde_e_remove_da_lista() {
        let fila = PedidosSegredo::nova();
        let resp = fila
            .pedir(pedido_exemplo("p3"), Duration::from_millis(20))
            .await;
        assert_eq!(resp, RespostaPedido::Expirado);
        assert!(fila.pendentes().is_empty());
    }

    #[tokio::test]
    async fn cancelar_todos_desbloqueia_esperas_e_lista_pendentes() {
        let fila = PedidosSegredo::nova();
        let fila_t = Arc::clone(&fila);
        let tarefa = tokio::spawn(async move {
            fila_t
                .pedir(pedido_exemplo("p4"), Duration::from_secs(5))
                .await
        });

        tokio::time::sleep(Duration::from_millis(15)).await;
        let pendentes = fila.pendentes();
        assert_eq!(pendentes.len(), 1);
        assert_eq!(pendentes[0].id, "p4");

        assert_eq!(fila.cancelar_todos(), 1);
        assert!(fila.pendentes().is_empty());
        assert_eq!(tarefa.await.unwrap(), RespostaPedido::Cancelado);
    }

    #[tokio::test]
    async fn drop_do_futuro_tira_pedido_da_fila() {
        let fila = PedidosSegredo::nova();
        {
            let fut = fila.pedir(pedido_exemplo("p5"), Duration::from_secs(5));
            tokio::select! {
                _ = fut => panic!("não deveria resolver"),
                _ = tokio::time::sleep(Duration::from_millis(15)) => {}
            }
        }
        assert!(fila.pendentes().is_empty());
    }
}
