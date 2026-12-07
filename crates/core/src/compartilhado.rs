//! Serviços que o núcleo empresta aos módulos nativos: cofre de segredos, registro no Inspector
//! e executor de tools entre módulos.

use std::path::PathBuf;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, RwLock, RwLockReadGuard, RwLockWriteGuard};

use serde_json::Value;

use crate::mcp::Futuro;
use crate::protecao::Redator;
use crate::registro::RegistradorUso;
use crate::segredos::CofreSegredos;

/// Ponte para um módulo nativo executar uma tool de outro módulo (por exemplo, `jira_get_issue` no cofre de segredos).
pub trait ExecutorTools: Send + Sync {
    /// Executa `tool_id` com `args` em nome de `modulo_chamador` e devolve o resultado MCP
    /// (`{"content":[...],"structuredContent":...,"isError":...}`).
    fn executar<'a>(
        &'a self,
        tool_id: &'a str,
        args: Value,
        modulo_chamador: &'a str,
    ) -> Futuro<'a, Value>;
}

fn ler<T>(trava: &RwLock<T>) -> RwLockReadGuard<'_, T> {
    trava.read().unwrap_or_else(|e| e.into_inner())
}

fn escrever<T>(trava: &RwLock<T>) -> RwLockWriteGuard<'_, T> {
    trava.write().unwrap_or_else(|e| e.into_inner())
}

/// Serviços compartilhados entre os módulos, preenchidos depois que todos abrem e zerados ao travar.
#[derive(Default)]
pub struct ServicosCompartilhados {
    cofre: RwLock<Option<Arc<dyn CofreSegredos>>>,
    registro: RwLock<Option<RegistradorUso>>,
    executor: RwLock<Option<Arc<dyn ExecutorTools>>>,
    redator: RwLock<Option<Redator>>,
    /// Limite de resposta trocado em execução (AIE-44). Zero: vale o do contexto de abertura.
    limite_resposta: AtomicUsize,
    /// Pastas de projeto trocadas em execução (AIE-111). None: vale o do contexto de abertura.
    pastas_projeto: RwLock<Option<Vec<PathBuf>>>,
}

impl ServicosCompartilhados {
    /// Cria os serviços vazios.
    pub fn novo() -> Arc<Self> {
        Arc::new(Self::default())
    }

    /// Define (ou tira) o cofre de segredos.
    pub fn definir_cofre(&self, cofre: Option<Arc<dyn CofreSegredos>>) {
        *escrever(&self.cofre) = cofre;
    }

    /// Cofre de segredos, se algum módulo o oferece.
    pub fn cofre(&self) -> Option<Arc<dyn CofreSegredos>> {
        ler(&self.cofre).clone()
    }

    /// Define (ou tira) o registrador do Inspector.
    pub fn definir_registro(&self, registro: Option<RegistradorUso>) {
        *escrever(&self.registro) = registro;
    }

    /// Registrador do Inspector, se o app está destravado.
    pub fn registro(&self) -> Option<RegistradorUso> {
        ler(&self.registro).clone()
    }

    /// Define (ou tira) o executor de tools entre módulos.
    pub fn definir_executor(&self, executor: Option<Arc<dyn ExecutorTools>>) {
        *escrever(&self.executor) = executor;
    }

    /// Executor de tools entre módulos, se algum módulo o oferece.
    pub fn executor(&self) -> Option<Arc<dyn ExecutorTools>> {
        ler(&self.executor).clone()
    }

    /// Define (ou tira) o redator de valores do cofre de segredos.
    pub fn definir_redator(&self, redator: Option<Redator>) {
        *escrever(&self.redator) = redator;
    }

    /// Redator de valores do cofre de segredos, se algum módulo o oferece.
    pub fn redator(&self) -> Option<Redator> {
        ler(&self.redator).clone()
    }

    /// Troca o limite de resposta dos módulos em execução (AIE-44).
    pub fn definir_limite_resposta(&self, limite: usize) {
        self.limite_resposta.store(limite, Ordering::Relaxed);
    }

    /// Limite de resposta trocado em execução, se houver; senão vale o do `ContextoModulo`.
    pub fn limite_resposta(&self) -> Option<usize> {
        match self.limite_resposta.load(Ordering::Relaxed) {
            0 => None,
            limite => Some(limite),
        }
    }

    /// Troca as pastas de projeto dos módulos em execução (AIE-111).
    pub fn definir_pastas_projeto(&self, pastas: Vec<PathBuf>) {
        *escrever(&self.pastas_projeto) = Some(pastas);
    }

    /// Pastas de projeto trocadas em execução, se houver; senão valem as do `ContextoModulo`.
    pub fn pastas_projeto(&self) -> Option<Vec<PathBuf>> {
        ler(&self.pastas_projeto).clone()
    }

    /// Zera os serviços (por exemplo, ao travar o app).
    pub fn limpar(&self) {
        self.definir_cofre(None);
        self.definir_registro(None);
        self.definir_executor(None);
        self.definir_redator(None);
        *escrever(&self.pastas_projeto) = None;
    }
}

impl std::fmt::Debug for ServicosCompartilhados {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("ServicosCompartilhados")
            .field("cofre", &ler(&self.cofre).is_some())
            .field("registro", &ler(&self.registro).is_some())
            .field("executor", &ler(&self.executor).is_some())
            .field("redator", &ler(&self.redator).is_some())
            .finish()
    }
}

#[cfg(test)]
mod testes {
    use std::collections::BTreeMap;

    use zeroize::Zeroizing;

    use super::*;
    use crate::segredos::{MetadadosSegredo, PedidoHttpInterno, RespostaHttpInterna};

    struct CofreFalso;

    impl CofreSegredos for CofreFalso {
        fn esta_travado(&self) -> bool {
            false
        }
        fn requisicao<'a>(
            &'a self,
            _pedido: PedidoHttpInterno,
            _modulo_chamador: &'a str,
        ) -> Futuro<'a, Result<RespostaHttpInterna, String>> {
            Box::pin(async { Err("sem rede no teste".to_string()) })
        }
        fn redigir(&self, texto: &str) -> String {
            texto.to_string()
        }
        fn listar_metadados(&self) -> Vec<MetadadosSegredo> {
            Vec::new()
        }
        fn resolver_valores(
            &self,
            _nomes: &[String],
        ) -> Result<BTreeMap<String, Zeroizing<String>>, String> {
            Ok(BTreeMap::new())
        }
        fn ambiente_com_segredos(
            &self,
            _mapa: &BTreeMap<String, String>,
            _modulo_chamador: &str,
        ) -> Result<BTreeMap<String, Zeroizing<String>>, String> {
            Ok(BTreeMap::new())
        }
        fn adotar_segredo(
            &self,
            _dono: &str,
            _campo: &str,
            _nome_sugerido: &str,
            _hosts: Vec<String>,
            _valor: Zeroizing<String>,
        ) -> Result<String, String> {
            Ok("{{secret:FALSO}}".to_string())
        }
    }

    struct ExecutorFalso;

    impl ExecutorTools for ExecutorFalso {
        fn executar<'a>(
            &'a self,
            tool_id: &'a str,
            args: Value,
            modulo_chamador: &'a str,
        ) -> Futuro<'a, Value> {
            Box::pin(async move {
                serde_json::json!({
                    "content": [{"type": "text", "text": "{\"ok\":true}"}],
                    "structuredContent": {
                        "ok": true,
                        "tool": tool_id,
                        "modulo": modulo_chamador,
                        "args": args
                    },
                    "isError": false
                })
            })
        }
    }

    #[test]
    fn novo_comeca_vazio() {
        let servicos = ServicosCompartilhados::novo();
        assert!(servicos.cofre().is_none());
        assert!(servicos.registro().is_none());
        assert!(servicos.executor().is_none());
    }

    #[test]
    fn limite_resposta_comeca_sem_troca_e_pode_ser_trocado() {
        let servicos = ServicosCompartilhados::novo();
        assert_eq!(servicos.limite_resposta(), None);
        servicos.definir_limite_resposta(5_000);
        assert_eq!(servicos.limite_resposta(), Some(5_000));
    }

    #[test]
    fn pastas_projeto_comecam_sem_troca_e_podem_ser_trocadas_e_limpas() {
        let servicos = ServicosCompartilhados::novo();
        assert_eq!(servicos.pastas_projeto(), None);
        let novas = vec![PathBuf::from("C:/Projetos/app-a")];
        servicos.definir_pastas_projeto(novas.clone());
        assert_eq!(servicos.pastas_projeto(), Some(novas));
        servicos.limpar();
        assert_eq!(servicos.pastas_projeto(), None);
    }

    #[test]
    fn definir_e_ler_cada_servico() {
        let servicos = ServicosCompartilhados::novo();
        servicos.definir_cofre(Some(Arc::new(CofreFalso)));
        servicos.definir_registro(Some(RegistradorUso::descartar()));
        servicos.definir_executor(Some(Arc::new(ExecutorFalso)));
        let cofre = servicos.cofre().expect("cofre definido");
        assert!(!cofre.esta_travado());
        assert!(servicos.registro().is_some());
        assert!(servicos.executor().is_some());
    }

    #[tokio::test]
    async fn executor_definido_executa() {
        let servicos = ServicosCompartilhados::novo();
        servicos.definir_executor(Some(Arc::new(ExecutorFalso)));
        let executor = servicos.executor().expect("executor definido");
        let resposta = executor
            .executar(
                "jira_get_issue",
                serde_json::json!({"issueIdOrKey": "DEVAT-1"}),
                "ai-kanban",
            )
            .await;
        assert_eq!(resposta["isError"], serde_json::json!(false));
        assert_eq!(
            resposta["structuredContent"]["tool"],
            serde_json::json!("jira_get_issue")
        );
        assert_eq!(
            resposta["structuredContent"]["modulo"],
            serde_json::json!("ai-kanban")
        );
    }

    #[test]
    fn limpar_zera_os_servicos() {
        let servicos = ServicosCompartilhados::novo();
        servicos.definir_cofre(Some(Arc::new(CofreFalso)));
        servicos.definir_registro(Some(RegistradorUso::descartar()));
        servicos.definir_executor(Some(Arc::new(ExecutorFalso)));
        servicos.definir_redator(Some(Arc::new(|t: &str| t.to_string())));
        servicos.limpar();
        assert!(servicos.cofre().is_none());
        assert!(servicos.registro().is_none());
        assert!(servicos.executor().is_none());
        assert!(servicos.redator().is_none());
    }

    #[test]
    fn debug_mostra_so_presenca() {
        let servicos = ServicosCompartilhados::novo();
        assert_eq!(
            format!("{servicos:?}"),
            "ServicosCompartilhados { cofre: false, registro: false, executor: false, redator: false }"
        );
        servicos.definir_registro(Some(RegistradorUso::descartar()));
        assert!(format!("{servicos:?}").contains("registro: true"));
    }
}
