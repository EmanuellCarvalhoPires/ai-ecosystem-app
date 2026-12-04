//! Comandos da tela Sessões de IA: lista, leitura de uma sessão e nota de log dela.
//!
//! Só leitura: nada aqui grava transcripts, checkpoints nem notas.

use std::path::PathBuf;
use std::sync::Arc;
use std::time::{SystemTime, UNIX_EPOCH};

use ai_ecosystem_core::config::Config;
use ai_ecosystem_core::integracao::pasta_pessoal;
use ai_ecosystem_core::pastas::pasta_dados;
use ai_ecosystem_logs::antigravity_sync::homes_antigravity;
use ai_ecosystem_logs::grok::pasta_projetos_grok;
use ai_ecosystem_logs::sessoes::{self, BrutoSessao, DetalheSessao, ResumoSessao};
use serde_json::{Map, Value};
use tauri::State;

use super::notas::em_segundo_plano;
use super::EstadoApp;

/// Janela da lista de sessões, em milissegundos (30 dias).
const JANELA_LISTA_MS: u64 = 30 * 24 * 60 * 60 * 1000;
/// Máximo de sessões na lista quando a interface não pede um número.
const LIMITE_LISTA: usize = 300;
/// Teto do que a interface pode pedir com "Carregar mais".
const LIMITE_LISTA_MAXIMO: usize = 1500;

/// Pasta do Claude (pela configuração ou `<pasta pessoal>\.claude`) e homes do Antigravity.
fn pastas_das_sessoes() -> (PathBuf, Vec<PathBuf>) {
    let pessoal = pasta_pessoal();
    let configurada = Config::carregar(&pasta_dados())
        .ok()
        .flatten()
        .and_then(|config| config.logs.pasta_claude);
    let pasta_claude = configurada.unwrap_or_else(|| pessoal.join(".claude"));
    (pasta_claude, homes_antigravity(&pessoal))
}

/// Pasta dos projetos do Grok Build (`<pasta pessoal>\.cursor\projects`).
fn pasta_grok() -> PathBuf {
    pasta_projetos_grok(&pasta_pessoal())
}

/// A sessão é do Grok Build?
fn eh_grok(agente: &str) -> bool {
    agente == sessoes::AGENTE_GROK
}

/// Caminho do log de qualquer agente: Claude Code, Antigravity ou Grok Build.
fn caminho_do_log(agente: &str, id: &str) -> Result<String, String> {
    if eh_grok(agente) {
        return sessoes::caminho_sessao_grok(&pasta_grok(), id);
    }
    let (pasta_claude, homes) = pastas_das_sessoes();
    sessoes::caminho_sessao(&pasta_claude, &homes, agente, id)
}

fn agora_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| u64::try_from(d.as_millis()).unwrap_or(u64::MAX))
        .unwrap_or(0)
}

/// Valor de `sessao` no frontmatter, como texto.
fn sessao_do_frontmatter(frontmatter: &Map<String, Value>) -> Option<String> {
    match frontmatter.get("sessao")? {
        Value::String(texto) => Some(texto.trim().to_string()),
        Value::Number(numero) => Some(numero.to_string()),
        _ => None,
    }
}

/// Nome do arquivo sem a extensão de um caminho em texto (aceita `/`, `\` e wikilink `[[...]]`).
fn nome_sem_extensao(caminho: &str) -> &str {
    let limpo = caminho
        .trim()
        .trim_matches(|c| c == '[' || c == ']' || c == '"' || c == '\'');
    let sem_alias = limpo.split('|').next().unwrap_or(limpo).trim();
    let nome = sem_alias
        .rsplit(['/', '\\'])
        .next()
        .unwrap_or(sem_alias)
        .trim();
    nome.strip_suffix(".jsonl").unwrap_or(nome)
}

/// Quão bem o frontmatter de uma nota de log aponta para a sessão `id` (ou `host_id`, como
/// `local_...` do Claude Desktop): 0 quando `sessao` é o próprio id ou `host_id`; 1 quando o
/// transcript do log (`jsonl` ou `jsonl_caminho`) tem o id ou `host_id` como nome. Sem relação, `None`.
fn afinidade_da_nota(
    frontmatter: &Map<String, Value>,
    id: &str,
    host_id: Option<&str>,
) -> Option<u8> {
    if let Some(sessao) = sessao_do_frontmatter(frontmatter) {
        if sessao == id || host_id.is_some_and(|h| sessao == h) {
            return Some(0);
        }
    }
    let aponta = |chave: &str| match frontmatter.get(chave) {
        Some(Value::String(texto)) => {
            let nome = nome_sem_extensao(texto);
            nome == id || host_id.is_some_and(|h| nome == h)
        }
        _ => false,
    };
    (aponta("jsonl") || aponta("jsonl_caminho")).then_some(1)
}

/// Lista as sessões dos últimos 30 dias, das mais novas às mais antigas: até 300, ou até
/// `limite` (no máximo 1.500) quando a interface pede mais.
#[tauri::command]
pub async fn sessoes_listar(limite: Option<usize>) -> Result<Vec<ResumoSessao>, String> {
    let limite = limite.unwrap_or(LIMITE_LISTA).clamp(1, LIMITE_LISTA_MAXIMO);
    em_segundo_plano(move || {
        let (pasta_claude, homes) = pastas_das_sessoes();
        let desde = agora_ms().saturating_sub(JANELA_LISTA_MS);
        let mut lista = sessoes::listar_sessoes(&pasta_claude, &homes, desde, limite);
        lista.extend(sessoes::listar_sessoes_grok(&pasta_grok(), desde));
        lista.sort_by_key(|s| std::cmp::Reverse(s.mtime_ms));
        lista.truncate(limite);
        Ok(lista)
    })
    .await
}

/// Lê uma sessão por inteiro: resumo e linha do tempo.
#[tauri::command]
pub async fn sessao_ler(agente: String, id: String) -> Result<DetalheSessao, String> {
    em_segundo_plano(move || {
        if eh_grok(&agente) {
            return sessoes::ler_sessao_grok(&pasta_grok(), &id);
        }
        let (pasta_claude, homes) = pastas_das_sessoes();
        sessoes::ler_sessao(&pasta_claude, &homes, &agente, &id)
    })
    .await
}

/// Lê o conteúdo bruto da sessão (JSONL do Claude Code ou do Grok Build, ou JSONL/.db do Antigravity).
#[tauri::command]
pub async fn sessao_bruto(agente: String, id: String) -> Result<BrutoSessao, String> {
    em_segundo_plano(move || {
        if eh_grok(&agente) {
            return sessoes::ler_sessao_bruto_grok(&pasta_grok(), &id);
        }
        let (pasta_claude, homes) = pastas_das_sessoes();
        sessoes::ler_sessao_bruto(&pasta_claude, &homes, &agente, &id)
    })
    .await
}

/// Caminho absoluto do arquivo de log da sessão (JSONL ou `.db`), sem ler o conteúdo.
#[tauri::command]
pub async fn sessao_caminho(agente: String, id: String) -> Result<String, String> {
    em_segundo_plano(move || caminho_do_log(&agente, &id)).await
}

/// Dados do painel "Resumo da execução" que a leitura da sessão não traz.
#[derive(Debug, Clone, serde::Serialize)]
pub struct ExtraResumoSessao {
    /// Modelo que o log registra, quando o formato guarda isso.
    pub modelo: Option<String>,
    pub tamanho: u64,
    pub caminho: String,
}

/// Primeiro nome de modelo (`"model": "..."`) de um texto de log; ignora marcadores como
/// `<synthetic>`.
fn modelo_no_texto(texto: &str) -> Option<String> {
    let mut resto = texto;
    while let Some(i) = resto.find("\"model\"") {
        let depois = resto[i + 7..].trim_start();
        resto = &resto[i + 7..];
        let Some(valor) = depois.strip_prefix(':') else {
            continue;
        };
        let Some(valor) = valor.trim_start().strip_prefix('"') else {
            continue;
        };
        let nome: String = valor.chars().take_while(|c| *c != '"').collect();
        if !nome.is_empty() && !nome.starts_with('<') && nome.len() < 80 {
            return Some(nome);
        }
    }
    None
}

/// Modelo, tamanho e caminho do arquivo de log de uma sessão do Claude Code ou do Antigravity.
#[tauri::command]
pub async fn sessao_resumo_extra(agente: String, id: String) -> Result<ExtraResumoSessao, String> {
    em_segundo_plano(move || {
        let caminho = caminho_do_log(&agente, &id)?;
        let tamanho = std::fs::metadata(&caminho).map(|m| m.len()).unwrap_or(0);
        let modelo = if caminho.ends_with(".jsonl") {
            sessoes::ler_prefixo(std::path::Path::new(&caminho), 512 * 1024)
                .ok()
                .and_then(|t| modelo_no_texto(&t))
        } else {
            None
        };
        Ok(ExtraResumoSessao {
            modelo,
            tamanho,
            caminho,
        })
    })
    .await
}

const ORIGEM_IA_LOCAL: &str = "ia-local";

fn caminho_log_ia_local(id: &str) -> Result<String, String> {
    if id.is_empty() || id.contains('/') || id.contains('\\') || id.contains("..") {
        return Err("Identificador de log da IA local inválido.".to_string());
    }
    Ok(pasta_dados()
        .join("busca")
        .join("logs")
        .join(format!("{id}.jsonl"))
        .display()
        .to_string())
}

/// Abre o Explorer com o arquivo de log da sessão selecionado (Claude Code, Antigravity ou IA local).
#[tauri::command]
pub async fn sessao_abrir_pasta(agente: String, id: String) -> Result<(), String> {
    em_segundo_plano(move || {
        let caminho = if agente == ORIGEM_IA_LOCAL {
            caminho_log_ia_local(&id)?
        } else {
            caminho_do_log(&agente, &id)?
        };
        super::arquivos::abrir_no_explorer_caminho(std::path::Path::new(&caminho))
    })
    .await
}

/// Caminho da nota de log da sessão (frontmatter `sessao` igual ao id/host_id ou transcript `jsonl`
/// com o id no nome), se o índice a achar. A correspondência por `sessao` vence a por `jsonl`.
#[tauri::command]
pub async fn sessao_nota_log(
    estado: State<'_, EstadoApp>,
    id: String,
) -> Result<Option<String>, String> {
    sessoes::validar_id(&id)?;
    let alca = Arc::clone(&estado.alca_busca);
    em_segundo_plano(move || {
        let (pasta_claude, _) = pastas_das_sessoes();
        let host_id = ai_ecosystem_logs::localizador::Localizador::novo(pasta_claude)
            .ler_sessao_json(&id)
            .and_then(|s| s.host_session_id);
        Ok(alca
            .ler(|indice| {
                indice
                    .notas()
                    .filter_map(|nota| {
                        let afinidade = afinidade_da_nota(
                            nota.meta.frontmatter.as_ref()?,
                            &id,
                            host_id.as_deref(),
                        )?;
                        Some((afinidade, nota.arquivo.caminho.clone()))
                    })
                    .min_by(|a, b| a.0.cmp(&b.0).then_with(|| a.1.cmp(&b.1)))
                    .map(|(_, caminho)| caminho)
            })
            .flatten())
    })
    .await
}

#[cfg(test)]
mod testes {
    use super::*;
    use serde_json::json;

    fn mapa(valor: Value) -> Map<String, Value> {
        valor.as_object().cloned().unwrap_or_default()
    }

    #[test]
    fn modelo_vem_do_primeiro_nome_valido() {
        let log = r#"{"message":{"model":"<synthetic>"}}
{"message":{"model": "claude-opus-5-5","role":"assistant"}}"#;
        assert_eq!(modelo_no_texto(log).as_deref(), Some("claude-opus-5-5"));
        assert_eq!(modelo_no_texto("{\"x\": 1}"), None);
        assert_eq!(modelo_no_texto("\"model\" sem valor"), None);
    }

    #[test]
    fn sessao_do_frontmatter_le_texto_e_numero() {
        assert_eq!(
            sessao_do_frontmatter(&mapa(json!({ "sessao": " abc " }))),
            Some("abc".to_string())
        );
        assert_eq!(
            sessao_do_frontmatter(&mapa(json!({ "sessao": 42 }))),
            Some("42".to_string())
        );
        assert_eq!(sessao_do_frontmatter(&mapa(json!({ "sessao": [1] }))), None);
        assert_eq!(sessao_do_frontmatter(&mapa(json!({}))), None);
    }

    #[test]
    fn afinidade_prefere_sessao_e_aceita_jsonl_e_host_id_do_desktop() {
        let id = "abc-123";
        assert_eq!(
            afinidade_da_nota(&mapa(json!({ "sessao": "abc-123" })), id, None),
            Some(0)
        );
        // Log do Claude Desktop com host_id `local_...` no sessions/*.json: casa direto em `sessao`.
        assert_eq!(
            afinidade_da_nota(&mapa(json!({ "sessao": "local_9f" })), id, Some("local_9f")),
            Some(0)
        );
        // Log do Claude Desktop: `sessao` é `local_...`, o transcript carrega o id.
        let desktop = mapa(json!({ "sessao": "local_9f", "jsonl": "abc-123.jsonl" }));
        assert_eq!(afinidade_da_nota(&desktop, id, None), Some(1));
        let por_caminho = mapa(json!({
            "sessao": "local_9f",
            "jsonl_caminho": "C:\\Users\\x\\.claude\\projects\\p\\abc-123.jsonl"
        }));
        assert_eq!(afinidade_da_nota(&por_caminho, id, None), Some(1));
        let posix = mapa(json!({ "jsonl_caminho": "/home/x/abc-123.jsonl" }));
        assert_eq!(afinidade_da_nota(&posix, id, None), Some(1));
        // Outro id, ou id que só contém o procurado, não casa.
        assert_eq!(
            afinidade_da_nota(&mapa(json!({ "jsonl": "abc-1234.jsonl" })), id, None),
            None
        );
        assert_eq!(
            afinidade_da_nota(&mapa(json!({ "sessao": "outra" })), id, None),
            None
        );
        assert_eq!(afinidade_da_nota(&mapa(json!({})), id, None), None);
    }
}
