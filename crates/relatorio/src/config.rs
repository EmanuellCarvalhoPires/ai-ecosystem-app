//! Configuração do relatório de uso (`relatorio\relatorio.json` na pasta de dados): se a coleta
//! está ligada, se o aviso da primeira abertura já foi visto, o nome da pessoa e os períodos em
//! que a coleta ficou desligada (para nada desses períodos entrar no relatório).

use std::path::{Path, PathBuf};

use ai_ecosystem_core::pastas::gravar_atomico;
use chrono::{DateTime, SecondsFormat, Utc};
use serde::{Deserialize, Serialize};

use crate::{ARQUIVO_CONFIG, PASTA_RELATORIO};

/// Um intervalo em que a coleta ficou desligada. `ate` vazio: continua desligada.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct PeriodoDesligado {
    pub de: String,
    #[serde(default)]
    pub ate: Option<String>,
}

/// Configuração do relatório.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct ConfigRelatorio {
    /// Coleta ligada (padrão: ligada, com o aviso na primeira abertura).
    #[serde(default = "verdadeiro")]
    pub coleta_ligada: bool,
    /// O aviso da primeira abertura já foi visto e confirmado.
    #[serde(default)]
    pub aviso_visto: bool,
    /// Nome da pessoa, usado no nome do zip e no manifesto.
    #[serde(default)]
    pub nome_pessoa: String,
    /// Momento (RFC 3339) a partir do qual as conversas entram no relatório.
    #[serde(default)]
    pub coleta_desde: Option<String>,
    /// Intervalos com a coleta desligada.
    #[serde(default)]
    pub periodos_desligada: Vec<PeriodoDesligado>,
    /// Momento da última coleta das conversas.
    #[serde(default)]
    pub ultima_coleta: Option<String>,
}

fn verdadeiro() -> bool {
    true
}

impl Default for ConfigRelatorio {
    fn default() -> Self {
        Self {
            coleta_ligada: true,
            aviso_visto: false,
            nome_pessoa: String::new(),
            coleta_desde: None,
            periodos_desligada: Vec::new(),
            ultima_coleta: None,
        }
    }
}

/// Momento em RFC 3339 UTC com segundos e `Z`.
pub fn formatar(momento: &DateTime<Utc>) -> String {
    momento.to_rfc3339_opts(SecondsFormat::Secs, true)
}

/// Lê um momento em RFC 3339.
pub fn ler_momento(texto: &str) -> Option<DateTime<Utc>> {
    DateTime::parse_from_rfc3339(texto.trim())
        .ok()
        .map(|d| d.with_timezone(&Utc))
}

/// Pasta do relatório dentro da pasta de dados.
pub fn pasta_relatorio(pasta_dados: &Path) -> PathBuf {
    pasta_dados.join(PASTA_RELATORIO)
}

impl ConfigRelatorio {
    /// Lê a configuração; sem arquivo (ou com arquivo ilegível), devolve a padrão.
    pub fn carregar(pasta_dados: &Path) -> Self {
        let caminho = pasta_relatorio(pasta_dados).join(ARQUIVO_CONFIG);
        std::fs::read(&caminho)
            .ok()
            .and_then(|bytes| serde_json::from_slice(&bytes).ok())
            .unwrap_or_default()
    }

    /// Grava a configuração de forma atômica.
    pub fn salvar(&self, pasta_dados: &Path) -> Result<(), String> {
        let caminho = pasta_relatorio(pasta_dados).join(ARQUIVO_CONFIG);
        let json = serde_json::to_vec_pretty(self).map_err(|e| e.to_string())?;
        gravar_atomico(&caminho, &json).map_err(|e| e.to_string())
    }

    /// Liga ou desliga a coleta, fechando ou abrindo o período desligado. A primeira vez que a
    /// coleta fica ligada marca `coleta_desde`.
    pub fn definir_coleta(&mut self, ligada: bool, agora: &DateTime<Utc>) {
        let momento = formatar(agora);
        if ligada {
            if let Some(aberto) = self.periodos_desligada.iter_mut().find(|p| p.ate.is_none()) {
                aberto.ate = Some(momento.clone());
            }
            if self.coleta_desde.is_none() {
                self.coleta_desde = Some(momento);
            }
        } else if self.coleta_ligada || !self.periodos_desligada.iter().any(|p| p.ate.is_none()) {
            self.periodos_desligada.push(PeriodoDesligado {
                de: momento,
                ate: None,
            });
        }
        self.coleta_ligada = ligada;
    }

    /// Garante `coleta_desde` quando a coleta está ligada (primeira abertura).
    pub fn garantir_inicio(&mut self, agora: &DateTime<Utc>) -> bool {
        if self.coleta_ligada && self.coleta_desde.is_none() {
            self.coleta_desde = Some(formatar(agora));
            return true;
        }
        false
    }

    /// Indica se um momento pode entrar no relatório: depois do início da coleta e fora dos
    /// períodos desligados.
    pub fn momento_coletavel(&self, momento: &DateTime<Utc>) -> bool {
        let Some(desde) = self.coleta_desde.as_deref().and_then(ler_momento) else {
            return false;
        };
        if *momento < desde {
            return false;
        }
        !self.periodos_desligada.iter().any(|p| {
            let de = ler_momento(&p.de);
            let ate = p.ate.as_deref().and_then(ler_momento);
            match (de, ate) {
                (Some(de), Some(ate)) => *momento >= de && *momento < ate,
                (Some(de), None) => *momento >= de,
                _ => false,
            }
        })
    }
}

#[cfg(test)]
mod testes {
    use super::*;
    use chrono::Duration;

    #[test]
    fn padrao_tem_coleta_ligada_e_aviso_pendente() {
        let pasta = tempfile::tempdir().unwrap();
        let config = ConfigRelatorio::carregar(pasta.path());
        assert!(config.coleta_ligada);
        assert!(!config.aviso_visto);
    }

    #[test]
    fn salvar_e_carregar_ida_e_volta() {
        let pasta = tempfile::tempdir().unwrap();
        let mut config = ConfigRelatorio {
            nome_pessoa: "Pessoa Teste".to_string(),
            ..Default::default()
        };
        config.garantir_inicio(&Utc::now());
        config.salvar(pasta.path()).unwrap();
        assert_eq!(ConfigRelatorio::carregar(pasta.path()), config);
    }

    #[test]
    fn periodo_desligado_fica_fora_do_relatorio() {
        let inicio = Utc::now() - Duration::days(10);
        let mut config = ConfigRelatorio::default();
        config.garantir_inicio(&inicio);
        let desliga = inicio + Duration::days(2);
        let religa = inicio + Duration::days(4);
        config.definir_coleta(false, &desliga);
        config.definir_coleta(false, &(desliga + Duration::hours(1)));
        assert_eq!(config.periodos_desligada.len(), 1);
        config.definir_coleta(true, &religa);
        assert!(config.momento_coletavel(&(inicio + Duration::days(1))));
        assert!(!config.momento_coletavel(&(inicio + Duration::days(3))));
        assert!(config.momento_coletavel(&(inicio + Duration::days(5))));
        assert!(!config.momento_coletavel(&(inicio - Duration::days(1))));
    }
}
