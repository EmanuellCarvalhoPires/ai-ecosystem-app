//! Arquivo de descoberta (servico.json) com a porta do serviço.

use std::fs;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use crate::erros::{ErroNucleo, Resultado};
use crate::pastas;

/// Conteúdo do servico.json, lido por hooks, scripts e plugins para achar o serviço.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct ArquivoDescoberta {
    /// Porta em que o serviço está escutando.
    pub porta: u16,
    /// Id do processo do serviço.
    pub pid: u32,
    /// Versão do núcleo que gravou o arquivo.
    pub versao: String,
    /// Momento de início do serviço, em RFC 3339 (UTC).
    pub iniciado_em: String,
}

impl ArquivoDescoberta {
    /// Monta o arquivo para o processo atual, com a porta dada e o horário de agora.
    pub fn novo(porta: u16) -> Self {
        ArquivoDescoberta {
            porta,
            pid: std::process::id(),
            versao: crate::VERSAO.to_string(),
            iniciado_em: chrono::Utc::now().to_rfc3339_opts(chrono::SecondsFormat::Secs, true),
        }
    }
}

/// Caminho do servico.json dentro da pasta de dados.
pub fn caminho(pasta_dados: &Path) -> PathBuf {
    pasta_dados.join(pastas::ARQUIVO_DESCOBERTA)
}

/// Grava o servico.json de forma atômica.
pub fn gravar(pasta_dados: &Path, arquivo: &ArquivoDescoberta) -> Resultado<()> {
    let destino = caminho(pasta_dados);
    let conteudo =
        serde_json::to_vec_pretty(arquivo).map_err(|erro| ErroNucleo::ConfigInvalida {
            caminho: destino.clone(),
            detalhe: erro.to_string(),
        })?;
    pastas::gravar_atomico(&destino, &conteudo)
}

/// Lê o servico.json. Devolve Ok(None) se o arquivo não existe; JSON inválido vira ConfigInvalida.
pub fn ler(pasta_dados: &Path) -> Resultado<Option<ArquivoDescoberta>> {
    let origem = caminho(pasta_dados);
    let conteudo = match fs::read(&origem) {
        Ok(conteudo) => conteudo,
        Err(erro) if erro.kind() == std::io::ErrorKind::NotFound => return Ok(None),
        Err(erro) => return Err(ErroNucleo::arquivo(&origem)(erro)),
    };
    let arquivo = serde_json::from_slice(&conteudo).map_err(|erro| ErroNucleo::ConfigInvalida {
        caminho: origem.clone(),
        detalhe: erro.to_string(),
    })?;
    Ok(Some(arquivo))
}

/// Apaga o servico.json. Se ele não existe, não é erro.
pub fn apagar(pasta_dados: &Path) -> Resultado<()> {
    let alvo = caminho(pasta_dados);
    match fs::remove_file(&alvo) {
        Ok(()) => Ok(()),
        Err(erro) if erro.kind() == std::io::ErrorKind::NotFound => Ok(()),
        Err(erro) => Err(ErroNucleo::arquivo(&alvo)(erro)),
    }
}

#[cfg(test)]
mod testes {
    use super::*;

    #[test]
    fn novo_usa_pid_e_versao_do_processo() {
        let arquivo = ArquivoDescoberta::novo(28457);

        assert_eq!(arquivo.porta, 28457);
        assert_eq!(arquivo.pid, std::process::id());
        assert_eq!(arquivo.versao, crate::VERSAO);
        assert!(arquivo.iniciado_em.ends_with('Z'));
    }

    #[test]
    fn gravar_e_ler_devolvem_o_mesmo_valor() {
        let pasta = tempfile::tempdir().unwrap();
        let arquivo = ArquivoDescoberta::novo(28457);

        gravar(pasta.path(), &arquivo).unwrap();
        let lido = ler(pasta.path()).unwrap();

        assert_eq!(lido, Some(arquivo));
    }

    #[test]
    fn ler_sem_arquivo_devolve_none() {
        let pasta = tempfile::tempdir().unwrap();

        assert_eq!(ler(pasta.path()).unwrap(), None);
    }

    #[test]
    fn apagar_sem_arquivo_devolve_ok() {
        let pasta = tempfile::tempdir().unwrap();

        assert!(apagar(pasta.path()).is_ok());
    }

    #[test]
    fn apagar_remove_o_arquivo_gravado() {
        let pasta = tempfile::tempdir().unwrap();
        gravar(pasta.path(), &ArquivoDescoberta::novo(28457)).unwrap();
        assert!(caminho(pasta.path()).exists());

        apagar(pasta.path()).unwrap();

        assert!(!caminho(pasta.path()).exists());
    }

    #[test]
    fn json_gravado_tem_as_quatro_chaves() {
        let pasta = tempfile::tempdir().unwrap();
        gravar(pasta.path(), &ArquivoDescoberta::novo(28457)).unwrap();

        let conteudo = fs::read(caminho(pasta.path())).unwrap();
        let valor: serde_json::Value = serde_json::from_slice(&conteudo).unwrap();

        let objeto = valor.as_object().unwrap();
        assert_eq!(objeto.len(), 4);
        for chave in ["porta", "pid", "versao", "iniciado_em"] {
            assert!(objeto.contains_key(chave), "falta a chave {chave}");
        }
    }
}
