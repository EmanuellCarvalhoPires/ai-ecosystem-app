//! Localização, execução e leitura de respostas das CLIs de agentes (Claude Code e Antigravity) no Core.

use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::Duration;

use serde_json::Value;

use crate::processo::rodar;

/// Variável de ambiente lida pelo Claude Code para o token do `claude setup-token`.
pub const VARIAVEL_TOKEN_CLAUDE: &str = "CLAUDE_CODE_OAUTH_TOKEN";
/// Identificador exato do modelo Hydrogen (médio) aceito pela CLI `agy`.
pub const MODELO_AGY_HYDROGEN: &str = "gemini-4-hydrogen-medium";
/// Modelo padrão usado na CLI `claude -p` pelo chat lateral.
pub const MODELO_CLAUDE_HAIKU: &str = "haiku";
/// Esforço padrão usado na CLI `claude -p`.
pub const ESFORCO_CLAUDE: &str = "high";
/// Esforço padrão usado na CLI `agy -p`.
pub const ESFORCO_AGY: &str = "medium";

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

/// Parâmetros para executar uma CLI (`claude -p` ou `agy -p`) em modo não interativo.
#[derive(Debug, Clone)]
pub struct OpcoesExecucaoCli<'a> {
    pub modelo: &'a str,
    pub esforco: &'a str,
    pub prompt: &'a str,
    pub pasta_trabalho: &'a Path,
    pub token_claude: Option<&'a str>,
    pub somente_leitura_com_tools: bool,
    pub timeout: Duration,
    pub cancelar: Option<Arc<AtomicBool>>,
}

/// Resolve o identificador completo de modelo aceito pela CLI `agy` a partir de nome curto + esforço.
pub fn resolver_id_modelo_agy(modelo: &str, esforco: &str) -> String {
    let esf_valido = match esforco {
        "low" | "medium" | "high" | "xhigh" => esforco,
        "max" => "xhigh",
        _ => "medium",
    };
    let esf_sem_xhigh = if esf_valido == "xhigh" {
        "high"
    } else {
        esf_valido
    };
    match modelo {
        "hydrogen" => format!("gemini-4-hydrogen-{esf_valido}"),
        "neon" => format!("gemini-4-neon-{esf_valido}"),
        "carbon" => format!("gemini-4-carbon-{esf_sem_xhigh}"),
        "argon" => format!("gemini-4-argon-{esf_sem_xhigh}"),
        "flash" => format!("gemini-3.8-flash-{esf_sem_xhigh}"),
        outro if outro.starts_with("gemini-") => outro.to_string(),
        _ => MODELO_AGY_HYDROGEN.to_string(),
    }
}

/// Executa `claude -p` em modo somente-leitura (com ou sem tools de leitura) e devolve a resposta textual.
pub fn executar_claude(op: &OpcoesExecucaoCli<'_>) -> Result<String, String> {
    let caminho =
        caminho_claude().ok_or_else(|| "Claude Code não encontrado na máquina.".to_string())?;
    let modelo_cli = match op.modelo {
        "opus" | "sonnet" | "haiku" => op.modelo,
        _ => MODELO_CLAUDE_HAIKU,
    };
    let esforco_cli = match op.esforco {
        "low" | "medium" | "high" | "xhigh" | "max" => op.esforco,
        _ => ESFORCO_CLAUDE,
    };
    let mut cmd = Command::new(&caminho);
    cmd.arg("-p")
        .args(["--model", modelo_cli])
        .args(["--effort", esforco_cli])
        .args(["--output-format", "json"])
        .arg("--no-session-persistence")
        .current_dir(op.pasta_trabalho);
    if op.somente_leitura_com_tools {
        cmd.args(["--permission-mode", "plan"])
            .args(["--allowedTools", "Read,Grep,Glob"]);
    } else {
        cmd.args(["--tools", ""])
            .args(["--permission-mode", "dontAsk"]);
    }
    if let Some(tok) = op.token_claude {
        cmd.env(VARIAVEL_TOKEN_CLAUDE, tok)
            .env_remove("ANTHROPIC_API_KEY");
    }
    let saida = rodar(&mut cmd, Some(op.prompt), op.timeout, op.cancelar.clone())?;
    if op
        .cancelar
        .as_ref()
        .is_some_and(|c| c.load(Ordering::Relaxed))
    {
        return Err("Pergunta cancelada.".to_string());
    }
    if saida.estourou_tempo {
        return Err("O Claude demorou além do limite e foi encerrado.".to_string());
    }
    if !saida.sucesso() && saida.stdout.trim().is_empty() {
        return Err(format!(
            "O Claude Code falhou: {}",
            cortar(saida.stderr.trim(), 320)
        ));
    }
    ler_resposta_claude(&saida.stdout)
}

/// Executa `agy -p` em modo `plan` (somente leitura) e devolve a resposta textual.
pub fn executar_agy(op: &OpcoesExecucaoCli<'_>) -> Result<String, String> {
    let caminho = caminho_agy()
        .ok_or_else(|| "CLI do Antigravity (agy) não encontrada na máquina.".to_string())?;
    let prompt_arg = cortar(op.prompt, 24_000);
    let timeout_arg = format!("{}s", op.timeout.as_secs().saturating_sub(5).max(15));
    let id_modelo = resolver_id_modelo_agy(op.modelo, op.esforco);
    let esforco_cli = match op.esforco {
        "low" | "medium" | "high" | "xhigh" => op.esforco,
        "max" => "xhigh",
        _ => ESFORCO_AGY,
    };
    let mut cmd = Command::new(&caminho);
    cmd.args(["-p", &prompt_arg])
        .args(["--model", &id_modelo])
        .args(["--effort", esforco_cli])
        .args(["--output-format", "json"])
        .args(["--mode", "plan"])
        .args(["--print-timeout", &timeout_arg])
        .current_dir(op.pasta_trabalho);
    let saida = rodar(&mut cmd, None, op.timeout, op.cancelar.clone())?;
    if op
        .cancelar
        .as_ref()
        .is_some_and(|c| c.load(Ordering::Relaxed))
    {
        return Err("Pergunta cancelada.".to_string());
    }
    if saida.estourou_tempo {
        return Err("O Antigravity demorou além do limite e foi encerrado.".to_string());
    }
    if saida.stdout.trim().is_empty() {
        return Err(format!(
            "O Antigravity falhou: {}",
            cortar(saida.stderr.trim(), 320)
        ));
    }
    ler_resposta_agy(&saida.stdout)
}

#[cfg(test)]
mod testes {
    use super::*;

    #[test]
    fn resolve_ids_modelo_agy_por_familia_e_esforco() {
        assert_eq!(
            resolver_id_modelo_agy("hydrogen", "medium"),
            "gemini-4-hydrogen-medium"
        );
        assert_eq!(resolver_id_modelo_agy("neon", "max"), "gemini-4-neon-xhigh");
        assert_eq!(
            resolver_id_modelo_agy("carbon", "xhigh"),
            "gemini-4-carbon-high"
        );
        assert_eq!(
            resolver_id_modelo_agy("flash", "xhigh"),
            "gemini-3.8-flash-high"
        );
        assert_eq!(
            resolver_id_modelo_agy("gemini-custom-id", "low"),
            "gemini-custom-id"
        );
        assert_eq!(
            resolver_id_modelo_agy("desconhecido", "invalid"),
            MODELO_AGY_HYDROGEN
        );
    }

    #[test]
    fn le_respostas_claude_e_agy_e_reporta_erros() {
        assert_eq!(
            ler_resposta_claude(r#"{"result":"ok","is_error":false}"#).unwrap(),
            "ok"
        );
        assert!(ler_resposta_claude(r#"{"result":"falhou","is_error":true}"#).is_err());
        assert_eq!(
            ler_resposta_agy(r#"{"status":"success","response":"pronto"}"#).unwrap(),
            "pronto"
        );
        assert!(ler_resposta_agy(r#"{"status":"error","response":"boom"}"#).is_err());
    }
}
