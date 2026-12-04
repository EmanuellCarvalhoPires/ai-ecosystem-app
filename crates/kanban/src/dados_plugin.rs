//! Leitura dos dados salvos pelo plugin Obsidian AI Kanban (`data.json`) e gravação de skills favoritas.

use std::collections::{BTreeMap, HashSet};
use std::fs;
use std::io::ErrorKind;

use ai_ecosystem_core::erros::ErroNucleo;
use ai_ecosystem_core::pastas::gravar_atomico;
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};

use crate::configuracao::{caminho_dados_plugin, ler_dados_plugin_json};
use crate::jira::{campos_personalizados_do_cofre, campos_personalizados_padrao};
use crate::servico::{ErroKanban, ResultadoKanban, ServicoKanban};
use crate::ticket::harness_valido;
use crate::tipos::{CampoPersonalizado, HarnessSkill, SkillsFavoritas};

/// Dados de aparência e preferências do usuário carregados de `.obsidian/plugins/ai-kanban/data.json`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DadosPlugin {
    pub cores_etiquetas: BTreeMap<String, String>,
    pub favoritas: SkillsFavoritas,
    pub campos_personalizados: Vec<CampoPersonalizado>,
    pub exibir_badge_descricao: bool,
}

impl Default for DadosPlugin {
    fn default() -> Self {
        let mut cores_etiquetas = BTreeMap::new();
        cores_etiquetas.insert("Bug".to_string(), "#eb5a46".to_string());
        cores_etiquetas.insert("Feature".to_string(), "#0079bf".to_string());
        cores_etiquetas.insert("Melhoria".to_string(), "#61bd4f".to_string());
        cores_etiquetas.insert("Urgente".to_string(), "#ff9f1a".to_string());

        Self {
            cores_etiquetas,
            favoritas: SkillsFavoritas::default(),
            campos_personalizados: campos_personalizados_padrao(),
            exibir_badge_descricao: true,
        }
    }
}

fn normalizar_lista_nomes(valor: Option<&Value>) -> Vec<String> {
    let Some(itens) = valor.and_then(Value::as_array) else {
        return Vec::new();
    };
    let mut vistas: HashSet<String> = HashSet::new();
    let mut saida = Vec::new();
    for item in itens {
        let Some(bruto) = item.as_str() else {
            continue;
        };
        let limpo = bruto.trim();
        if limpo.is_empty() {
            continue;
        }
        if vistas.insert(limpo.to_lowercase()) {
            saida.push(limpo.to_string());
        }
    }
    saida
}

fn normalizar_favoritas_de_mapa(mapa: Option<&Map<String, Value>>) -> SkillsFavoritas {
    let Some(obj) = mapa else {
        return SkillsFavoritas::default();
    };
    SkillsFavoritas {
        claude: normalizar_lista_nomes(obj.get("claude")),
        antigravity: normalizar_lista_nomes(obj.get("antigravity")),
    }
}

impl DadosPlugin {
    /// Carrega cores de etiquetas, skills favoritas, campos personalizados e exibição de badge de descrição
    /// do `data.json` do plugin; arquivo ausente ou ilegível retorna valores padrão sem erro.
    pub fn carregar(servico: &ServicoKanban) -> Self {
        let mut dados = Self {
            campos_personalizados: campos_personalizados_do_cofre(servico.cofre()),
            ..Self::default()
        };

        let Some(mapa) = ler_dados_plugin_json(servico.cofre().raiz()) else {
            return dados;
        };

        if let Some(cores) = mapa.get("labelColors").and_then(Value::as_object) {
            let mut lidas = BTreeMap::new();
            for (etiqueta, val) in cores {
                if let Some(cor) = val.as_str() {
                    if !cor.trim().is_empty() {
                        lidas.insert(etiqueta.clone(), cor.to_string());
                    }
                }
            }
            dados.cores_etiquetas = lidas;
        }

        if let Some(favs) = mapa.get("favoriteSkills").and_then(Value::as_object) {
            dados.favoritas = normalizar_favoritas_de_mapa(Some(favs));
        }

        if let Some(exibir) = mapa.get("showDescriptionBadge").and_then(Value::as_bool) {
            dados.exibir_badge_descricao = exibir;
        }

        dados
    }
}

/// Paleta usada para colorir etiquetas novas do catálogo (mesma das capas de ticket na interface).
const PALETA_ETIQUETAS_NOVAS: [&str; 10] = [
    "#2abb7f", "#e2b203", "#faa53d", "#f87168", "#9f8fef", "#579dff", "#6cc3e0", "#94c748",
    "#e774bb", "#8590a2",
];

/// Cor estável para uma etiqueta nova, escolhida pelo nome.
fn cor_para_etiqueta_nova(nome: &str) -> &'static str {
    let mut hash: u32 = 0;
    for byte in nome.to_lowercase().bytes() {
        hash = hash.wrapping_mul(31).wrapping_add(u32::from(byte));
    }
    PALETA_ETIQUETAS_NOVAS[(hash as usize) % PALETA_ETIQUETAS_NOVAS.len()]
}

/// Lê o `data.json` do plugin como objeto JSON; ausente ou vazio vira objeto vazio.
fn ler_objeto_dados_plugin(caminho: &std::path::Path) -> ResultadoKanban<Map<String, Value>> {
    match fs::read_to_string(caminho) {
        Ok(bruto) => {
            let limpo = bruto.strip_prefix('\u{feff}').unwrap_or(&bruto);
            if limpo.trim().is_empty() {
                return Ok(Map::new());
            }
            match serde_json::from_str::<Value>(limpo) {
                Ok(Value::Object(m)) => Ok(m),
                Ok(_) => Err(ErroKanban::Mensagem(
                    "O arquivo data.json do plugin não contém um objeto JSON.".into(),
                )),
                Err(e) => Err(ErroKanban::Mensagem(format!(
                    "Não foi possível ler data.json do plugin: {e}"
                ))),
            }
        }
        Err(erro) if erro.kind() == ErrorKind::NotFound => Ok(Map::new()),
        Err(erro) => Err(ErroKanban::Nucleo(ErroNucleo::arquivo(caminho)(erro))),
    }
}

fn gravar_objeto_dados_plugin(
    caminho: &std::path::Path,
    raiz_obj: Map<String, Value>,
) -> ResultadoKanban<()> {
    let mut bytes = serde_json::to_vec_pretty(&Value::Object(raiz_obj))
        .map_err(|e| ErroKanban::Mensagem(format!("Erro ao serializar data.json: {e}")))?;
    bytes.push(b'\n');
    gravar_atomico(caminho, &bytes)?;
    Ok(())
}

impl ServicoKanban {
    /// Registra no catálogo global de etiquetas do cofre (`labelColors` do `data.json`) as etiquetas
    /// que ainda não existem nele, com uma cor da paleta. O catálogo vale para todos os quadros, então
    /// uma etiqueta criada num ticket passa a ser oferecida no seletor de qualquer ticket. Comparação
    /// sem diferenciar maiúsculas; só grava quando há etiqueta nova. Devolve as etiquetas acrescentadas.
    pub fn registrar_etiquetas_no_catalogo(
        &self,
        etiquetas: &[String],
    ) -> ResultadoKanban<Vec<String>> {
        let candidatas: Vec<&str> = etiquetas
            .iter()
            .map(|e| e.trim())
            .filter(|e| !e.is_empty())
            .collect();
        if candidatas.is_empty() {
            return Ok(Vec::new());
        }

        let caminho = caminho_dados_plugin(self.cofre().raiz());
        let mut raiz_obj = ler_objeto_dados_plugin(&caminho)?;

        // Sem `labelColors` gravado, o catálogo efetivo é o padrão: ele é semeado antes de acrescentar.
        let mut cores: Map<String, Value> =
            match raiz_obj.get("labelColors").and_then(Value::as_object) {
                Some(existentes) => existentes.clone(),
                None => DadosPlugin::default()
                    .cores_etiquetas
                    .into_iter()
                    .map(|(k, v)| (k, Value::String(v)))
                    .collect(),
            };

        let mut conhecidas: HashSet<String> = cores.keys().map(|k| k.to_lowercase()).collect();
        let mut novas = Vec::new();
        for nome in candidatas {
            if conhecidas.insert(nome.to_lowercase()) {
                cores.insert(
                    nome.to_string(),
                    Value::String(cor_para_etiqueta_nova(nome).to_string()),
                );
                novas.push(nome.to_string());
            }
        }

        if novas.is_empty() {
            return Ok(novas);
        }
        raiz_obj.insert("labelColors".to_string(), Value::Object(cores));
        gravar_objeto_dados_plugin(&caminho, raiz_obj)?;
        Ok(novas)
    }

    /// Marca ou desmarca uma skill favorita para `harness` (`"claude"` ou `"antigravity"`) em
    /// `data.json`, gravando atomicamente e preservando todas as demais chaves.
    pub fn definir_favorita(
        &self,
        harness: &str,
        nome: &str,
        favorita: bool,
    ) -> ResultadoKanban<SkillsFavoritas> {
        let harness_norm = harness.trim().to_ascii_lowercase();
        let Some(h) = harness_valido(&harness_norm) else {
            return Err(ErroKanban::Mensagem("Agente inválido.".into()));
        };
        let chave_harness = match h {
            HarnessSkill::Claude => "claude",
            HarnessSkill::Antigravity => "antigravity",
        };

        let caminho = caminho_dados_plugin(self.cofre().raiz());
        let mut raiz_obj = match fs::read_to_string(&caminho) {
            Ok(bruto) => {
                let limpo = bruto.strip_prefix('\u{feff}').unwrap_or(&bruto);
                if limpo.trim().is_empty() {
                    Map::new()
                } else {
                    match serde_json::from_str::<Value>(limpo) {
                        Ok(Value::Object(m)) => m,
                        Ok(_) => {
                            return Err(ErroKanban::Mensagem(
                                "O arquivo data.json do plugin não contém um objeto JSON.".into(),
                            ));
                        }
                        Err(e) => {
                            return Err(ErroKanban::Mensagem(format!(
                                "Não foi possível ler data.json do plugin: {e}"
                            )));
                        }
                    }
                }
            }
            Err(erro) if erro.kind() == ErrorKind::NotFound => Map::new(),
            Err(erro) => return Err(ErroKanban::Nucleo(ErroNucleo::arquivo(&caminho)(erro))),
        };

        let mut fav_obj = raiz_obj
            .get("favoriteSkills")
            .and_then(Value::as_object)
            .cloned()
            .unwrap_or_default();

        let mut lista = normalizar_lista_nomes(fav_obj.get(chave_harness));
        let nome_limpo = nome.trim();
        let alvo_min = nome_limpo.to_lowercase();

        if favorita {
            if !nome_limpo.is_empty() && !lista.iter().any(|item| item.to_lowercase() == alvo_min) {
                lista.push(nome_limpo.to_string());
            }
        } else {
            lista.retain(|item| item.to_lowercase() != alvo_min);
        }

        fav_obj.insert(
            chave_harness.to_string(),
            Value::Array(lista.into_iter().map(Value::String).collect()),
        );
        let resultado = normalizar_favoritas_de_mapa(Some(&fav_obj));
        raiz_obj.insert("favoriteSkills".to_string(), Value::Object(fav_obj));

        let mut bytes = serde_json::to_vec_pretty(&Value::Object(raiz_obj))
            .map_err(|e| ErroKanban::Mensagem(format!("Erro ao serializar data.json: {e}")))?;
        bytes.push(b'\n');
        gravar_atomico(&caminho, &bytes)?;

        Ok(resultado)
    }
}
