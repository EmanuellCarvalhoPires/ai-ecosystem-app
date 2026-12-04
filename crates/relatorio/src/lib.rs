//! Relatório de uso do AI Ecosystem (AIE-64): coleta local de métricas, conversas mascaradas e
//! bugs reportados, e exportação num zip para uma IA consolidar os relatórios do time.
//!
//! Tudo fica na pasta de dados do app (`relatorio\`) até a pessoa exportar. Nada é enviado pela
//! rede. Ver `docs\adr\0019-relatorio-de-uso.md`.

pub mod armazem;
pub mod bugs;
pub mod coleta;
pub mod config;
pub mod exportar;
pub mod mascaramento;

/// Versão do formato dos arquivos do zip.
pub const VERSAO_ESQUEMA: u32 = 1;
/// Subpasta do relatório dentro da pasta de dados.
pub const PASTA_RELATORIO: &str = "relatorio";
/// Configuração do relatório.
pub const ARQUIVO_CONFIG: &str = "relatorio.json";
/// Banco dos pedidos e eventos.
pub const ARQUIVO_BANCO: &str = "relatorio.sqlite";
/// Subpasta dos bugs.
pub const PASTA_BUGS: &str = "bugs";

/// Liga ou desliga, no processo, tudo o que a coleta grava: os agregados das chamadas de tools
/// (no banco de uso) acompanham o interruptor.
pub fn aplicar_coleta(ligada: bool) {
    ai_ecosystem_core::uso::definir_agregacao(ligada);
}

/// Soma um evento de uso do app no dia de hoje, se a coleta estiver ligada.
pub fn registrar_evento(
    pasta_dados: &std::path::Path,
    config: &config::ConfigRelatorio,
    tipo: &str,
    chave: &str,
    quantidade: i64,
) -> Result<(), String> {
    if !config.coleta_ligada {
        return Ok(());
    }
    let dia = ai_ecosystem_core::uso::dia_local(&chrono::Utc::now());
    armazem::Armazem::abrir(&config::pasta_relatorio(pasta_dados).join(ARQUIVO_BANCO))?
        .somar_evento(&dia, tipo, chave, quantidade)
}
