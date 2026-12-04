//! Contrato do cofre de segredos, para os módulos nativos. Sem implementação aqui:
//! quem implementa é o crate ai-ecosystem-vault.

use std::collections::BTreeMap;

use zeroize::Zeroizing;

use crate::mcp::Futuro;

/// Pedido HTTP feito por dentro do app (placeholders em URL, cabeçalhos e corpo).
#[derive(Debug, Clone)]
pub struct PedidoHttpInterno {
    pub metodo: String,
    pub url: String,
    pub cabecalhos: Vec<(String, String)>,
    pub corpo: Option<String>,
    pub tempo_limite_ms: Option<u64>,
    pub corpo_cru: bool,
}

/// Resposta HTTP já com os segredos mascarados.
#[derive(Debug, Clone)]
pub struct RespostaHttpInterna {
    pub status: u16,
    pub cabecalhos: Vec<(String, String)>,
    pub corpo: String,
    pub truncado: bool,
}

/// O que se pode mostrar de um segredo sem revelar o valor.
#[derive(Debug, Clone, serde::Serialize)]
pub struct MetadadosSegredo {
    pub nome: String,
    pub tipo: String,
    pub hosts: Vec<String>,
    pub descricao: String,
}

/// Cofre de segredos visto pelo resto do app.
pub trait CofreSegredos: Send + Sync {
    /// Diz se o cofre está travado (sem a chave na memória).
    fn esta_travado(&self) -> bool;
    /// Igual ao serviço secrets.request do plugin: placeholders em URL e corpo permitidos, resposta mascarada.
    fn requisicao<'a>(
        &'a self,
        pedido: PedidoHttpInterno,
        modulo_chamador: &'a str,
    ) -> Futuro<'a, Result<RespostaHttpInterna, String>>;
    /// Mascara no texto todos os valores de segredos conhecidos.
    fn redigir(&self, texto: &str) -> String;
    /// Lista nome, tipo, hosts e descrição dos segredos, sem os valores.
    fn listar_metadados(&self) -> Vec<MetadadosSegredo>;
    /// Devolve só os Values dos nomes pedidos, para o Templates do M7.
    fn resolver_valores(
        &self,
        nomes: &[String],
    ) -> Result<BTreeMap<String, Zeroizing<String>>, String>;
    /// Devolve o mapa VARIAVEL -> "{{secret:NOME}}" resolvido, para processos filhos.
    fn ambiente_com_segredos(
        &self,
        mapa: &BTreeMap<String, String>,
        modulo_chamador: &str,
    ) -> Result<BTreeMap<String, Zeroizing<String>>, String>;
    /// Cria um segredo tipo token e devolve "{{secret:NOME}}".
    fn adotar_segredo(
        &self,
        dono: &str,
        campo: &str,
        nome_sugerido: &str,
        hosts: Vec<String>,
        valor: Zeroizing<String>,
    ) -> Result<String, String>;
}
