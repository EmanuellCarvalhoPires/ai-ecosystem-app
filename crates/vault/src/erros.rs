//! Erros do cofre de segredos.

use ai_ecosystem_core::ErroNucleo;

/// Erros específicos do cofre de segredos do app.
#[derive(Debug, thiserror::Error)]
pub enum ErroSegredos {
    #[error("O nome {0} não é válido: use letras, números e _, começando por letra ou _, até 64 caracteres.")]
    NomeInvalido(String),

    #[error("Já existe um segredo ou Value chamado {0}.")]
    NomeRepetido(String),

    #[error("Não existe segredo ou Value chamado {0}.")]
    NaoEncontrado(String),

    #[error("O segredo {0} é do tipo basic e precisa de usuário.")]
    UsuarioObrigatorio(String),

    #[error("Já existe um agrupamento chamado {0}.")]
    AgrupamentoRepetido(String),

    #[error("Não existe agrupamento {0}.")]
    AgrupamentoNaoEncontrado(String),

    #[error("Já existe um tipo de agrupamento chamado {0}.")]
    TipoRepetido(String),

    #[error("Não existe tipo de agrupamento {0}.")]
    TipoNaoEncontrado(String),

    #[error(
        "O tipo de agrupamento predefinido {0} é protegido e não pode ser alterado nem removido."
    )]
    TipoPredefinidoProtegido(String),

    #[error(
        "Não é possível remover o tipo de agrupamento {id}: ele está em uso por {em_uso} {}. Mude o tipo ou remova esses agrupamentos antes de excluir o tipo.",
        if *em_uso == 1 { "agrupamento" } else { "agrupamentos" }
    )]
    TipoEmUso { id: String, em_uso: usize },

    #[error("Campo repetido no agrupamento ou tipo: {0}.")]
    CampoRepetido(String),

    #[error("JSON inválido no campo {campo}: {detalhe}")]
    JsonInvalido { campo: String, detalhe: String },

    #[error("A senha não abre o cofre de segredos.")]
    SenhaNaoAbre,

    #[error("A senha do Environment Keys não abre o vault.enc (ou o arquivo está corrompido).")]
    SenhaPluginNaoAbre,

    #[error("Não achei o cofre do Environment Keys em {0}.")]
    PluginSemCofre(String),

    #[error("O vault.enc usa um KDF que o app não conhece: {0}.")]
    KdfNaoSuportado(String),

    #[error("O código de recuperação não confere.")]
    CodigoInvalido,

    #[error("Erro de arquivo: {0}")]
    Arquivo(String),

    #[error("Arquivo de segredos inválido: {0}")]
    Formato(String),

    #[error(transparent)]
    Nucleo(#[from] ErroNucleo),
}

/// Resultado padrão das operações com segredos.
pub type ResultadoSegredos<T> = Result<T, ErroSegredos>;
