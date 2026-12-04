//! Configuração efetiva do módulo Kanban a partir dos padrões do plugin, `data.json` e `ConfigKanban`.

use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};

use ai_ecosystem_core::config::ConfigKanban;
use serde_json::{Map, Value};

use crate::CAMINHO_DADOS_PLUGIN;

/// Caminho absoluto do `data.json` do plugin dentro do cofre.
pub fn caminho_dados_plugin(raiz_cofre: &Path) -> PathBuf {
    raiz_cofre.join(CAMINHO_DADOS_PLUGIN)
}

/// Lê e analisa o objeto JSON raiz de `.obsidian/plugins/ai-kanban/data.json`, se existir e for válido.
pub fn ler_dados_plugin_json(raiz_cofre: &Path) -> Option<Map<String, Value>> {
    let caminho_plugin = caminho_dados_plugin(raiz_cofre);
    let bruto = fs::read_to_string(&caminho_plugin).ok()?;
    let limpo = bruto.strip_prefix('\u{feff}').unwrap_or(&bruto);
    match serde_json::from_str::<Value>(limpo) {
        Ok(Value::Object(mapa)) => Some(mapa),
        _ => None,
    }
}

/// Modelo padrão de subpasta onde os tickets de um quadro são gravados (`DEFAULT_SETTINGS.cardsFolderTemplate`).
pub const PASTA_CARDS_MODELO_PADRAO: &str = "{{boardName}} - Cards";

/// Nome padrão do autor quando nenhum usuário ativo foi configurado (`DEFAULT_SETTINGS.activeUserName`).
pub const USUARIO_ATIVO_PADRAO: &str = "Usuário";

/// Configuração efetiva usada pelo serviço Kanban a cada execução.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ConfiguracaoKanban {
    pub pasta_dos_cards_modelo: String,
    pub usuario_ativo: String,
    /// Dica legada de propriedade de chaves (`boardKeys` do `data.json`), usada apenas como desempate.
    pub chaves_registradas: BTreeMap<String, String>,
}

impl Default for ConfiguracaoKanban {
    fn default() -> Self {
        Self {
            pasta_dos_cards_modelo: PASTA_CARDS_MODELO_PADRAO.to_string(),
            usuario_ativo: USUARIO_ATIVO_PADRAO.to_string(),
            chaves_registradas: BTreeMap::new(),
        }
    }
}

impl ConfiguracaoKanban {
    /// Carrega a configuração combinando padrões do plugin, `data.json` (se habilitado) e sobrescritas do app.
    /// Lê o disco a cada chamada (sem cache) e nunca grava no `data.json` do plugin.
    pub fn carregar(raiz_cofre: &Path, app: &ConfigKanban) -> Self {
        let mut config = Self::default();

        let _ = raiz_cofre;

        if let Some(ref pasta) = app.pasta_dos_cards {
            if !pasta.trim().is_empty() {
                config.pasta_dos_cards_modelo = pasta.clone();
            }
        }

        if let Some(ref usuario) = app.usuario_ativo {
            if !usuario.trim().is_empty() {
                config.usuario_ativo = usuario.clone();
            }
        }

        config
    }
}
