//! Módulos nativos: módulos da suíte já portados para o app, que respondem às próprias tools sem o
//! plugin do Obsidian.

use std::path::PathBuf;
use std::sync::Arc;
use std::time::Duration;

use serde::Serialize;
use serde_json::Value;

use crate::catalogo::ToolCatalogo;
use crate::compartilhado::{ExecutorTools, ServicosCompartilhados};
use crate::config::SituacaoPastaProjeto;
use crate::cripto::Chave;
use crate::erros::Resultado;
use crate::mcp::Futuro;
use crate::porteiro::Aprovacoes;
use crate::redacao::Redator;
use crate::rotas::Destino;
use crate::segredos::CofreSegredos;

/// O que um módulo nativo recebe ao abrir, a cada destravar do app.
#[derive(Clone)]
pub struct ContextoModulo {
    /// Pasta do cofre do Obsidian.
    pub pasta_cofre: PathBuf,
    /// Pasta de dados do app (onde o módulo grava os próprios arquivos).
    pub pasta_dados: PathBuf,
    /// Pastas de projeto para ampliar buscas vazias.
    pub pastas_projeto: Vec<PathBuf>,
    /// Limite, em caracteres, do texto de uma resposta de tool.
    pub limite_resposta: usize,
    /// Chave derivada da senha do app, para módulos que guardam dados cifrados.
    pub chave: Option<Chave>,
    /// Aprovações do porteiro, para módulos que pedem confirmação ao usuário.
    pub aprovacoes: Option<Arc<Aprovacoes>>,
    /// Quanto tempo uma aprovação espera pela resposta do usuário.
    pub espera_aprovacao: Duration,
    /// Serviços compartilhados (cofre, registro, executor), preenchidos depois que todos os módulos abrem.
    pub servicos: Arc<ServicosCompartilhados>,
}

impl std::fmt::Debug for ContextoModulo {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("ContextoModulo")
            .field("pasta_cofre", &self.pasta_cofre)
            .field("pasta_dados", &self.pasta_dados)
            .field("pastas_projeto", &self.pastas_projeto)
            .field("limite_resposta", &self.limite_resposta)
            .field("espera_aprovacao", &self.espera_aprovacao)
            .field(
                "chave",
                &format_args!(
                    "{}",
                    if self.chave.is_some() {
                        "Some(Chave(...))"
                    } else {
                        "None"
                    }
                ),
            )
            .field(
                "aprovacoes",
                &format_args!(
                    "{}",
                    if self.aprovacoes.is_some() {
                        "Some(..)"
                    } else {
                        "None"
                    }
                ),
            )
            .field("servicos", &self.servicos)
            .finish()
    }
}

/// Quem fez a chamada de uma tool nativa.
#[derive(Debug, Clone, Default)]
pub struct ContextoChamadaNativa {
    pub agente: String,
    pub sessao: String,
    pub projeto: Option<String>,
}

/// Um módulo portado, já aberto, que responde às próprias tools.
pub trait ModuloNativo: Send + Sync {
    /// Id do módulo, igual ao module_id do plugin (ex.: "ai-vault-search").
    fn modulo(&self) -> &str;
    /// Tools que o módulo responde, com os mesmos ids e schemas do plugin.
    fn tools(&self) -> Vec<ToolCatalogo>;
    /// Executa a tool e devolve o result MCP ({"content": [...], "isError": ...}).
    fn chamar<'a>(&'a self, tool: &'a str, args: Value) -> Futuro<'a, Value>;
    /// Estado do módulo para a interface (contagens, pronto, erro...).
    fn estado(&self) -> Value;
    /// Como `chamar`, mas sabendo quem chamou (agente, sessão e projeto).
    fn chamar_com_contexto<'a>(
        &'a self,
        ctx: &'a ContextoChamadaNativa,
        tool: &'a str,
        args: Value,
    ) -> Futuro<'a, Value> {
        let _ = ctx;
        self.chamar(tool, args)
    }
    /// True: as tools do módulo substituem no catálogo as entradas do plugin com o mesmo id.
    fn tools_assumidas(&self) -> bool {
        false
    }
    /// True: enquanto a rota for `Servico`, oculta do catálogo as tools que o plugin deste módulo oferece.
    fn oculta_tools_do_plugin(&self) -> bool {
        false
    }
    /// Ids de outros módulos do plugin cujas tools ficam ocultas do catálogo enquanto a rota deste módulo for `Servico`.
    fn modulos_do_plugin_ocultos(&self) -> Vec<String> {
        Vec::new()
    }
    /// Redator de segredos que o módulo oferece ao núcleo.
    fn redator(&self) -> Option<Redator> {
        None
    }
    /// Cofre de segredos que o módulo oferece a outros módulos.
    fn cofre_segredos(&self) -> Option<Arc<dyn CofreSegredos>> {
        None
    }
    /// Atualiza a chave derivada da senha do app (por exemplo, na troca de senha).
    fn trocar_chave(&self, nova: &Chave) -> Resultado<()> {
        let _ = nova;
        Ok(())
    }
    /// Avisa o módulo da rota atual (ao abrir) e de cada troca de rota.
    fn rota_mudou(&self, destino: Destino) {
        let _ = destino;
    }
    /// Avisa o módulo que um agente encerrou a sessão MCP (id exibido da sessão).
    fn sessao_encerrada(&self, sessao: &str) {
        let _ = sessao;
    }
    /// False: a tool não é comparada na sombra e vai só ao plugin.
    fn comparar_na_sombra(&self, tool: &str) -> bool {
        let _ = tool;
        true
    }
    /// Executor de tools que o módulo oferece a outros módulos (ex.: execução de tools de API).
    fn executor_tools(&self) -> Option<Arc<dyn ExecutorTools>> {
        None
    }
    /// True quando o módulo gerou um código de recuperação inicial ainda não confirmado pelo usuário.
    fn codigo_pendente(&self) -> bool {
        false
    }
}

/// Abre um módulo nativo ao iniciar o serviço ou ao liberar os segredos.
pub trait FabricaModulo: Send + Sync {
    /// Id do módulo que a fábrica abre.
    fn modulo(&self) -> &str;
    /// True quando o módulo precisa da chave derivada da senha (ex.: Environment Keys).
    /// Módulos que não precisam de chave abrem direto na inicialização do app.
    fn requer_chave(&self) -> bool {
        false
    }
    /// Abre o módulo. Em erro, o módulo fica só no plugin até a próxima abertura.
    fn abrir(&self, ctx: &ContextoModulo) -> Resultado<Arc<dyn ModuloNativo>>;
    /// Limpa referências mantidas pela fábrica ao travar ou encerrar.
    fn fechar(&self) {}
}

/// Estado de um módulo nativo, como a interface mostra.
#[derive(Debug, Clone, Serialize, PartialEq)]
pub struct EstadoModuloNativo {
    pub modulo: String,
    pub nome: String,
    pub aberto: bool,
    pub erro: Option<String>,
    pub detalhe: Value,
}

/// Pastas de projeto em vigor, se vieram do modo automático, a pasta-mãe inspecionada e a situação de cada pasta.
#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
pub struct PastasProjeto {
    pub automatico: bool,
    pub pastas: Vec<String>,
    pub pasta_mae: Option<String>,
    pub situacoes: Vec<SituacaoPastaProjeto>,
}

#[cfg(test)]
mod testes {
    use super::*;

    #[test]
    fn debug_do_contexto_modulo_nao_mostra_chave() {
        let ctx_sem = ContextoModulo {
            pasta_cofre: PathBuf::from("cofre"),
            pasta_dados: PathBuf::from("dados"),
            pastas_projeto: vec![],
            limite_resposta: 1000,
            chave: None,
            aprovacoes: None,
            espera_aprovacao: Duration::from_secs(120),
            servicos: ServicosCompartilhados::novo(),
        };
        let texto_sem = format!("{ctx_sem:?}");
        assert!(texto_sem.contains("chave: None"));
        assert!(texto_sem.contains("aprovacoes: None"));

        let ctx_com = ContextoModulo {
            pasta_cofre: PathBuf::from("cofre"),
            pasta_dados: PathBuf::from("dados"),
            pastas_projeto: vec![],
            limite_resposta: 1000,
            chave: Some(Chave::aleatoria()),
            aprovacoes: Some(Aprovacoes::nova()),
            espera_aprovacao: Duration::from_secs(120),
            servicos: ServicosCompartilhados::novo(),
        };
        let texto_com = format!("{ctx_com:?}");
        assert!(texto_com.contains("chave: Some(Chave(...))"));
        assert!(texto_com.contains("aprovacoes: Some(..)"));
    }
}
