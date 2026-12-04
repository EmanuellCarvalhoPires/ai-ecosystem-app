//! Importação somente leitura da seção `scripts` do `data.json` do plugin AI Ecosystem.

use std::fs;
use std::path::Path;

use ai_ecosystem_core::config::ConfigScripts;
use serde_json::Value;

use crate::declarados;
use crate::CAMINHO_DATA_JSON_PLUGIN;

const CHAVES_INTERPRETADORES: &[&str] = &["python", "node", "bash", "powershell"];
const TIMEOUT_PADRAO_SEGUNDOS: u64 = 300;
const TIMEOUT_MINIMO_SEGUNDOS: u64 = 1;
const TIMEOUT_MAXIMO_SEGUNDOS: u64 = 3600;

/// Devolve a configuração efetiva de scripts e se aplicou importação do `data.json` do plugin.
///
/// A importação é somente leitura (nunca grava em `data.json` nem em `config.json`), só ocorre
/// quando `!config.importou_do_plugin` e existe `<cofre>/.obsidian/plugins/ai-ecosystem/data.json`
/// com um objeto na chave `"scripts"`, e preenche apenas os campos que ainda estão no valor padrão.
/// `restrictionsDisabled` nunca é importado: `restricoes_ligadas` mantém o valor do app.
pub fn efetiva(config: &ConfigScripts, pasta_cofre: &Path) -> (ConfigScripts, bool) {
    if config.importou_do_plugin {
        return (config.clone(), false);
    }

    let caminho = pasta_cofre.join(CAMINHO_DATA_JSON_PLUGIN);
    let Ok(bytes) = fs::read(&caminho) else {
        return (config.clone(), false);
    };
    let Ok(raiz) = serde_json::from_slice::<Value>(&bytes) else {
        return (config.clone(), false);
    };
    let Some(scripts) = raiz.get("scripts").and_then(Value::as_object) else {
        return (config.clone(), false);
    };

    let mut resultado = config.clone();

    if resultado.pastas_permitidas.is_empty() {
        if let Some(arr) = scripts.get("allowedFolders").and_then(Value::as_array) {
            let mut pastas = Vec::new();
            for item in arr {
                if let Some(texto) = item.as_str() {
                    if let Some(norm) = declarados::caminho_do_cofre(texto) {
                        if !pastas.contains(&norm) {
                            pastas.push(norm);
                        }
                    }
                }
            }
            resultado.pastas_permitidas = pastas;
        }
    }

    if resultado.timeout_maximo_segundos == TIMEOUT_PADRAO_SEGUNDOS {
        if let Some(val) = scripts.get("maxTimeoutSeconds") {
            if let Some(segundos) = extrair_timeout_limitado(val) {
                resultado.timeout_maximo_segundos = segundos;
            }
        }
    }

    if resultado.interpretadores.is_empty() {
        if let Some(mapa) = scripts.get("interpreterPaths").and_then(Value::as_object) {
            for chave in CHAVES_INTERPRETADORES {
                if let Some(caminho_interp) = mapa.get(*chave).and_then(Value::as_str) {
                    let limpo = caminho_interp.trim();
                    if !limpo.is_empty() {
                        resultado
                            .interpretadores
                            .insert((*chave).to_string(), limpo.to_string());
                    }
                }
            }
        }
    }

    (resultado, true)
}

fn extrair_timeout_limitado(val: &Value) -> Option<u64> {
    if let Some(u) = val.as_u64() {
        Some(u.clamp(TIMEOUT_MINIMO_SEGUNDOS, TIMEOUT_MAXIMO_SEGUNDOS))
    } else if let Some(i) = val.as_i64() {
        let limitado = i.clamp(
            TIMEOUT_MINIMO_SEGUNDOS as i64,
            TIMEOUT_MAXIMO_SEGUNDOS as i64,
        );
        Some(limitado as u64)
    } else if let Some(f) = val.as_f64() {
        if f.is_finite() {
            let limitado = (f as i64).clamp(
                TIMEOUT_MINIMO_SEGUNDOS as i64,
                TIMEOUT_MAXIMO_SEGUNDOS as i64,
            );
            Some(limitado as u64)
        } else {
            None
        }
    } else {
        None
    }
}
