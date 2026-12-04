//! Environment Keys nativo: cofre de segredos, placeholders, http_request e tools de API.

pub mod adf;
pub mod agrupamentos;
pub mod catalogo_api;
pub mod cofre;
pub mod dica;
pub mod erros;
pub mod execucao_api;
pub mod exportacao;
pub mod hosts;
pub mod http;
pub mod importacao;
pub mod instancias;
pub mod modelo;
pub mod modelo_requisicao;
pub mod pacotes;
pub mod paginacao;
pub mod pedidos;
pub mod placeholders;
pub mod preparo;
pub mod rascunho_email;
pub mod redator;
pub mod resposta;
pub mod servico;
pub mod sintaxe;
pub mod substituicao;
pub mod substituicao_office;
pub mod tools;
pub mod transporte;

/// Id do módulo nativo (o mesmo do plugin do Obsidian).
pub const MODULO: &str = "environment-variables";

/// Arquivo do cofre de segredos cifrado, na pasta de dados do app.
pub const ARQUIVO_SEGREDOS: &str = "segredos.enc";

/// Pasta (dentro da pasta de dados) onde ficam as respostas grandes do http_request.
pub const PASTA_RESPOSTAS: &str = "respostas";

/// Caminho, relativo ao cofre do Obsidian, do vault cifrado do plugin Environment Keys.
pub const CAMINHO_VAULT_PLUGIN: &str = ".obsidian/plugins/environment-variables/vault.enc";
