//! Erros do núcleo. As mensagens aparecem para o usuário, então ficam em português.

use std::path::PathBuf;

use thiserror::Error;

/// Erros que o núcleo devolve.
#[derive(Debug, Error)]
pub enum ErroNucleo {
    #[error("Senha incorreta. Tente de novo.")]
    SenhaIncorreta,
    #[error("A senha precisa ter pelo menos 8 caracteres.")]
    SenhaCurta,
    #[error("A porta {0} não é válida. Use um número entre 1024 e 65535.")]
    PortaInvalida(u32),
    #[error("A porta {0} já está em uso. Escolha outra na configuração.")]
    PortaEmUso(u16),
    #[error("A pasta do cofre não existe: {}", .0.display())]
    PastaCofreInexistente(PathBuf),
    #[error("O app ainda não foi configurado.")]
    NaoConfigurado,
    #[error("O app já foi configurado.")]
    JaConfigurado,
    #[error("Configuração inválida em {}: {detalhe}", .caminho.display())]
    ConfigInvalida { caminho: PathBuf, detalhe: String },
    #[error("Erro de arquivo em {}: {origem}", .caminho.display())]
    Arquivo {
        caminho: PathBuf,
        #[source]
        origem: std::io::Error,
    },
    #[error("Erro no banco de uso: {0}")]
    Banco(String),
    #[error("Erro ao gerar o hash da senha: {0}")]
    Hash(String),
    #[error("O app está travado. Destrave para continuar.")]
    Travado,
    #[error("Não consegui usar {}: {detalhe}. Nada foi alterado.", .caminho.display())]
    ArquivoAgente { caminho: PathBuf, detalhe: String },
    #[error("Nenhuma entrada do MCP para trocar em {}.", .0.display())]
    NadaParaTrocar(PathBuf),
    #[error(
        "O módulo {0} ainda não foi portado: por enquanto só o destino plugin está disponível."
    )]
    DestinoIndisponivel(String),
    #[error("O módulo {0} só existe no app: o destino dele é sempre serviço.")]
    SoNoApp(String),
    #[error("Regra de política inválida: {0}")]
    RegraInvalida(String),
    #[error("Erro ao cifrar ou decifrar: {0}")]
    Cifra(String),
    #[error("Não consegui abrir o módulo: {0}")]
    Modulo(String),
    #[error("{0}")]
    Tema(String),
    #[error("{0}")]
    PastaIndexada(String),
    #[error(
        "O limite de resposta {0} é pequeno demais. Use pelo menos {min} caracteres.",
        min = crate::config::LIMITE_RESPOSTA_MINIMO
    )]
    LimiteRespostaInvalido(u64),
}

/// Resultado padrão do núcleo.
pub type Resultado<T> = Result<T, ErroNucleo>;

impl ErroNucleo {
    /// Monta um erro de arquivo com o caminho, para usar em map_err.
    pub fn arquivo(caminho: impl Into<PathBuf>) -> impl FnOnce(std::io::Error) -> ErroNucleo {
        let caminho = caminho.into();
        move |origem| ErroNucleo::Arquivo { caminho, origem }
    }
}

#[cfg(test)]
mod testes {
    use super::*;

    #[test]
    fn mensagem_da_senha_incorreta() {
        assert_eq!(
            ErroNucleo::SenhaIncorreta.to_string(),
            "Senha incorreta. Tente de novo."
        );
    }
}
