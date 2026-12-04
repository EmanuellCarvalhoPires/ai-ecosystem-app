//! Localização e leitura de respostas das CLIs de agentes (Claude Code e Antigravity) no Core.

use std::path::{Path, PathBuf};

use serde_json::Value;

/// Variável de ambiente lida pelo Claude Code para o token do `claude setup-token`.
pub const VARIAVEL_TOKEN_CLAUDE: &str = "CLAUDE_CODE_OAUTH_TOKEN";

fn cortar(texto: &str, limite: usize) -> String {
    let mut chars = texto.chars();
    let inicio: String = chars.by_ref().take(limite).collect();
    if chars.next().is_some() {
        format!("{inicio}…")
    } else {
        inicio
    }
}

fn candidatos_no_path(nomes: &[&str]) -> Vec<PathBuf> {
    let mut lista = Vec::new();
    if let Some(path) = std::env::var_os("PATH") {
        for pasta in std::env::split_paths(&path) {
            for nome in nomes {
                lista.push(pasta.join(nome));
            }
        }
    }
    lista
}

/// Procura o executável no PATH e em locais conhecidos do instalador oficial.
pub fn localizar(nomes: &[&str], extras: &[PathBuf]) -> Option<PathBuf> {
    extras
        .iter()
        .cloned()
        .chain(candidatos_no_path(nomes))
        .find(|c| c.is_file())
}

fn pessoal() -> PathBuf {
    std::env::var_os("USERPROFILE")
        .or_else(|| std::env::var_os("HOME"))
        .map(PathBuf::from)
        .unwrap_or_default()
}

/// Caminho do `claude`.
pub fn caminho_claude() -> Option<PathBuf> {
    let extras = vec![
        pessoal().join(".local").join("bin").join("claude.exe"),
        pessoal().join(".claude").join("local").join("claude.exe"),
    ];
    localizar(&["claude.exe", "claude.cmd", "claude"], &extras)
}

/// Caminho do `agy`.
pub fn caminho_agy() -> Option<PathBuf> {
    let mut extras = Vec::new();
    if let Some(local) = std::env::var_os("LOCALAPPDATA") {
        extras.push(PathBuf::from(local).join("agy").join("bin").join("agy.exe"));
    }
    localizar(&["agy.exe", "agy.cmd", "agy"], &extras)
}

/// Lê `chave_claude_ativa` de `<pasta_dados>/busca/config.json`, se existir.
pub fn chave_claude_ativa_salva(pasta_dados: &Path) -> Option<String> {
    let texto = std::fs::read_to_string(pasta_dados.join("busca").join("config.json")).ok()?;
    let json: Value = serde_json::from_str(&texto).ok()?;
    json.get("chave_claude_ativa")
        .and_then(Value::as_str)
        .map(str::to_string)
}

/// Lê o texto da resposta JSON do `claude -p --output-format json`.
pub fn ler_resposta_claude(stdout: &str) -> Result<String, String> {
    let valor: Value = serde_json::from_str(stdout.trim()).map_err(|_| {
        format!(
            "O Claude Code respondeu fora do formato esperado: {}",
            cortar(stdout.trim(), 300)
        )
    })?;
    let texto = valor
        .get("result")
        .and_then(Value::as_str)
        .unwrap_or_default()
        .to_string();
    if valor.get("is_error").and_then(Value::as_bool) == Some(true) {
        return Err(format!(
            "O Claude Code devolveu um erro: {}",
            cortar(&texto, 400)
        ));
    }
    Ok(texto)
}

/// Lê o texto da resposta JSON do `agy -p --output-format json`.
pub fn ler_resposta_agy(stdout: &str) -> Result<String, String> {
    let valor: Value = serde_json::from_str(stdout.trim()).map_err(|_| {
        format!(
            "O Antigravity respondeu fora do formato esperado: {}",
            cortar(stdout.trim(), 300)
        )
    })?;
    let status = valor.get("status").and_then(Value::as_str).unwrap_or("");
    let texto = valor
        .get("response")
        .and_then(Value::as_str)
        .unwrap_or_default()
        .to_string();
    if !status.eq_ignore_ascii_case("success") {
        return Err(format!(
            "O Antigravity não concluiu ({status}): {}",
            cortar(&texto, 400)
        ));
    }
    Ok(texto)
}
