//! Guardas de validação de argumentos antes de qualquer chamada ao `git`.
//! Todo argumento recusado vira `ErroGit::ArgumentoInvalido` (`argumento_invalido`).

use std::path::Path;
use std::sync::OnceLock;

use ai_ecosystem_core::credenciais::eh_sensivel_texto;
use regex::Regex;

use crate::erros::{ErroGit, ResultadoGit};
use crate::executor::ExecutorGit;

fn regex_chars_proibidos_ref() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    RE.get_or_init(|| Regex::new(r"[\s~^:?*\[\\\x00-\x1f\x7f]").expect("regex ref"))
}

/// Validação sintática de nome de branch, tag ou referência remota.
pub fn validar_nome_ref_sintaxe(nome: &str) -> ResultadoGit<()> {
    if nome.is_empty() {
        return Err(ErroGit::argumento("Nome de referência vazio."));
    }
    if nome.len() > 255 {
        return Err(ErroGit::argumento("Nome de referência longo demais."));
    }
    if nome.starts_with('-') {
        return Err(ErroGit::argumento(format!(
            "Nome de referência não pode começar com \"-\": {nome}"
        )));
    }
    if nome == "@" {
        return Err(ErroGit::argumento("Nome de referência inválido: \"@\"."));
    }
    if nome.contains("..") {
        return Err(ErroGit::argumento(format!(
            "Nome de referência não pode conter \"..\": {nome}"
        )));
    }
    if nome.contains("@{") {
        return Err(ErroGit::argumento(format!(
            "Nome de referência não pode conter \"@{{\": {nome}"
        )));
    }
    if regex_chars_proibidos_ref().is_match(nome) {
        return Err(ErroGit::argumento(format!(
            "Nome de referência com caractere proibido: {nome}"
        )));
    }
    if nome.starts_with('/') || nome.ends_with('/') || nome.contains("//") {
        return Err(ErroGit::argumento(format!(
            "Nome de referência com \"/\" inválida: {nome}"
        )));
    }
    if nome.ends_with('.') || nome.ends_with(".lock") {
        return Err(ErroGit::argumento(format!(
            "Nome de referência não pode terminar com \".\" ou \".lock\": {nome}"
        )));
    }
    if nome
        .split('/')
        .any(|parte| parte.starts_with('.') || parte.ends_with(".lock"))
    {
        return Err(ErroGit::argumento(format!(
            "Nome de referência com componente inválido: {nome}"
        )));
    }
    Ok(())
}

/// Validação sintática + `git check-ref-format --branch`.
pub async fn validar_nome_ref(nome: &str, ctx: Option<(&ExecutorGit, &Path)>) -> ResultadoGit<()> {
    validar_nome_ref_sintaxe(nome)?;
    if let Some((git, cwd)) = ctx {
        git.executar(cwd, &["check-ref-format", "--branch", nome])
            .await
            .map_err(|_| {
                ErroGit::argumento(format!("Nome de referência recusado pelo git: {nome}"))
            })?;
    }
    Ok(())
}

/// Valida uma revisão genérica (hash, branch, tag, `HEAD~1`, `main^`).
pub fn validar_revisao(rev: &str) -> ResultadoGit<String> {
    let limpo = rev.trim();
    if limpo.is_empty() {
        return Err(ErroGit::argumento("Referência vazia."));
    }
    if limpo.starts_with('-') {
        return Err(ErroGit::argumento(format!(
            "Referência não pode começar com \"-\": {limpo}"
        )));
    }
    if limpo
        .chars()
        .any(|c| c.is_whitespace() || c.is_control() || c == '\0')
    {
        return Err(ErroGit::argumento(format!(
            "Referência com caractere inválido: {limpo}"
        )));
    }
    Ok(limpo.to_string())
}

/// Valida um intervalo de commits (`a..b` ou `a...b`).
pub fn validar_intervalo(intervalo: &str) -> ResultadoGit<String> {
    let limpo = intervalo.trim();
    if limpo.is_empty() {
        return Err(ErroGit::argumento("Intervalo vazio."));
    }
    if limpo.starts_with('-') {
        return Err(ErroGit::argumento(format!(
            "Intervalo não pode começar com \"-\": {limpo}"
        )));
    }
    if !limpo.contains("..") {
        return Err(ErroGit::argumento(format!(
            "Intervalo inválido (use a..b ou a...b): {limpo}"
        )));
    }
    if limpo
        .chars()
        .any(|c| c.is_whitespace() || c.is_control() || c == '\0')
    {
        return Err(ErroGit::argumento(format!(
            "Intervalo com caractere inválido: {limpo}"
        )));
    }
    Ok(limpo.to_string())
}

/// Valida refspec (`src`, `src:dst`, `refs/tags/x`), recusando `+` (force) e `:ref` (delete).
pub fn validar_refspec(spec: &str) -> ResultadoGit<()> {
    if spec.is_empty() {
        return Err(ErroGit::argumento("Refspec vazio."));
    }
    if spec.starts_with('+') {
        return Err(ErroGit::argumento(format!(
            "Refspec forçado (+) não é permitido: {spec}"
        )));
    }
    if spec.starts_with(':') {
        return Err(ErroGit::argumento(format!(
            "Refspec que apaga referência remota não é permitido: {spec}"
        )));
    }
    let partes: Vec<&str> = spec.split(':').collect();
    if partes.len() > 2 {
        return Err(ErroGit::argumento(format!("Refspec inválido: {spec}")));
    }
    for parte in partes {
        if parte.is_empty() {
            return Err(ErroGit::argumento(format!(
                "Refspec com lado vazio: {spec}"
            )));
        }
        if parte.starts_with('+') {
            return Err(ErroGit::argumento(format!(
                "Refspec forçado (+) não é permitido: {spec}"
            )));
        }
        validar_nome_ref_sintaxe(parte)?;
    }
    Ok(())
}

/// Valida caminhos para pathspec: relativos, sem `..`, sem começar com `-` nem `:`.
pub fn validar_pathspec(caminhos: &[String]) -> ResultadoGit<()> {
    if caminhos.is_empty() {
        return Err(ErroGit::argumento("Nenhum caminho informado."));
    }
    for p in caminhos {
        if p.trim().is_empty() {
            return Err(ErroGit::argumento("Caminho vazio."));
        }
        if p.contains('\0') {
            return Err(ErroGit::argumento("Caminho com caractere nulo."));
        }
        if p.starts_with('-') {
            return Err(ErroGit::argumento(format!(
                "Caminho não pode começar com \"-\": {p}"
            )));
        }
        if p.starts_with(':') {
            return Err(ErroGit::argumento(format!(
                "Caminho não pode começar com \":\" (magia de pathspec): {p}"
            )));
        }
        if p.starts_with('/')
            || p.starts_with('\\')
            || (p.len() >= 2 && p.as_bytes()[0].is_ascii_alphabetic() && p.as_bytes()[1] == b':')
        {
            return Err(ErroGit::argumento(format!(
                "Caminho tem de ser relativo: {p}"
            )));
        }
        if p.split(['/', '\\']).any(|seg| seg == "..") {
            return Err(ErroGit::argumento(format!(
                "Caminho não pode conter \"..\": {p}"
            )));
        }
    }
    Ok(())
}

/// União das regras de `core::credenciais` com os arquivos extras protegidos pelo plugin
/// (`.deploy-target`, `data.json`, `.env*`, `*.pem`, `*.key`, `*.p12`, `*.pfx`, `id_rsa*`, `segredos.enc`).
pub fn eh_caminho_sensivel(caminho: &str) -> bool {
    if eh_sensivel_texto(caminho) {
        return true;
    }
    let base = caminho
        .replace('\\', "/")
        .rsplit('/')
        .next()
        .unwrap_or("")
        .to_lowercase();
    base == ".deploy-target" || base == "data.json"
}

const FLAGS_LONGAS_PROIBIDAS: &[&str] = &[
    "force",
    "force-with-lease",
    "force-if-includes",
    "delete",
    "hard",
    "mirror",
    "prune",
    "amend",
    "no-verify",
    "rebase",
    "interactive",
];

const FLAGS_CURTAS_PROIBIDAS: &[char] = &['f', 'd', 'D', 'i'];

/// Recusa flags proibidas antes de chamar o `git`. Argumentos após `--` são caminhos.
pub fn rejeitar_flags_proibidas(args: &[&str]) -> ResultadoGit<()> {
    for arg in args {
        if *arg == "--" {
            return Ok(());
        }
        if let Some(resto) = arg.strip_prefix("--") {
            let nome = resto.split('=').next().unwrap_or("").to_lowercase();
            if nome.len() >= 2 && FLAGS_LONGAS_PROIBIDAS.iter().any(|f| f.starts_with(&nome)) {
                return Err(ErroGit::argumento(format!("Flag proibida: {arg}")));
            }
            continue;
        }
        if let Some(curta) = arg.strip_prefix('-') {
            if !curta.is_empty()
                && curta.chars().all(|c| c.is_ascii_alphabetic())
                && curta.chars().any(|c| FLAGS_CURTAS_PROIBIDAS.contains(&c))
            {
                return Err(ErroGit::argumento(format!("Flag proibida: {arg}")));
            }
        }
    }
    Ok(())
}

#[cfg(test)]
mod testes {
    use super::*;

    #[test]
    fn detecta_caminhos_sensiveis() {
        for p in [
            ".env",
            ".env.local",
            "segredos.enc",
            "chave.pem",
            "priv.key",
            "id_rsa",
            ".deploy-target",
            "data.json",
            "sub/.ssh/id_ed25519",
        ] {
            assert!(eh_caminho_sensivel(p), "{p} deveria ser sensível");
        }
        for p in ["src/main.rs", "README.md", "docs/guia.md"] {
            assert!(!eh_caminho_sensivel(p), "{p} não deveria ser sensível");
        }
    }

    #[test]
    fn bloqueia_flags_proibidas_mas_aceita_apos_traco_duplo() {
        assert!(rejeitar_flags_proibidas(&["push", "--force"]).is_err());
        assert!(rejeitar_flags_proibidas(&["push", "--forc"]).is_err());
        assert!(rejeitar_flags_proibidas(&["push", "-fu"]).is_err());
        assert!(rejeitar_flags_proibidas(&["commit", "--no-verify"]).is_err());
        assert!(rejeitar_flags_proibidas(&["add", "--", "--force"]).is_ok());
    }
}
