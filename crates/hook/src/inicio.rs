//! Hook de início de sessão (Claude Code e Antigravity): sincroniza as skills do cofre e injeta o
//! perfil "Sobre mim" e a instrução de consultar os logs como contexto. Só injeta contexto: qualquer erro termina sem saída.

use std::path::{Path, PathBuf};

use ai_ecosystem_core::config::Config;
use ai_ecosystem_scripts::{perfil, skills};
use serde_json::Value;

/// Saída do Antigravity quando o hook não age.
const SAIDA_VAZIA: &str = "{}";

/// Instrução acrescentada ao contexto de toda sessão (AIE-58), igual no Claude Code e no Antigravity.
pub const INSTRUCAO_LOGS: &str = "Antes de responder, consulte os logs de conversa do cofre (`search` com a tag `log`, ou `Knowledge/Logs/`) e veja se há contexto útil sobre este assunto, projeto ou demanda. Use só o que for relevante e não repita o que já está no pedido.";

/// Junta o perfil (se houver) e a instrução dos logs, que entra sempre.
fn compor_contexto(perfil: Option<String>) -> String {
    match perfil {
        Some(texto) => format!("{}\n\n{INSTRUCAO_LOGS}", texto.trim_end()),
        None => INSTRUCAO_LOGS.to_string(),
    }
}

/// Lê a configuração, sincroniza as skills (se ligado) e monta o contexto: perfil (se ligado) mais a instrução dos logs.
///
/// Devolve `None` sem configuração.
fn preparar(pasta_dados: &Path) -> Option<String> {
    let config = Config::carregar(pasta_dados).ok().flatten()?;
    if config.scripts.skills_automaticas {
        // O resultado só interessa ao app; no início da sessão ele é ignorado.
        let _ = skills::sincronizar(&config.pasta_cofre, false);
    }
    let texto_perfil = if config.scripts.perfil_ativo {
        let texto = perfil::montar_perfil(
            &config.pasta_cofre,
            &perfil::ConfigPerfil::from(&config.scripts),
        );
        Some(texto).filter(|t| !t.trim().is_empty())
    } else {
        None
    };
    Some(compor_contexto(texto_perfil))
}

/// Início de sessão do Claude Code: devolve o JSON de contexto em uma linha, ou `None` se não há o que injetar.
pub fn executar_claude(pasta_dados: &Path) -> Option<String> {
    let texto = preparar(pasta_dados)?;
    Some(perfil::json_claude(&texto).to_string())
}

/// Início de sessão do Antigravity: só age se algum `workspacePaths` for o cofre ou uma subpasta dele.
///
/// Devolve `"{}"` quando não age.
pub fn executar_antigravity(entrada: &Value, pasta_dados: &Path) -> String {
    let Some(config) = Config::carregar(pasta_dados).ok().flatten() else {
        return SAIDA_VAZIA.to_string();
    };
    let no_cofre = entrada
        .get("workspacePaths")
        .and_then(Value::as_array)
        .is_some_and(|lista| {
            lista
                .iter()
                .filter_map(Value::as_str)
                .any(|c| workspace_e_do_cofre(c, &config.pasta_cofre))
        });
    if !no_cofre {
        return SAIDA_VAZIA.to_string();
    }
    match preparar(pasta_dados) {
        Some(texto) => perfil::json_antigravity(&texto).to_string(),
        None => SAIDA_VAZIA.to_string(),
    }
}

/// Como o Grok Build chama as tools do app (vai junto do contexto do início de sessão).
pub const INSTRUCAO_GROK: &str = "No Grok Build, as tools do AI Ecosystem (search, find, get_section, tools_run, code_search, kanban_* e as demais) são chamadas pela tool CallMcpTool, com server igual ao identificador do servidor ai-ecosystem (veja a pasta mcps do projeto) e tool_name igual ao nome da tool. Onde as instruções do cofre falam em ToolSearch ou em mcp__<servidor>__<tool>, use o CallMcpTool.";

/// Início de sessão do Grok Build: só age se alguma pasta de `workspace_roots` (ou o `cwd`) for o
/// cofre ou uma subpasta dele. Devolve o JSON `{"additional_context": ...}` em uma linha, ou `None`.
pub fn executar_grok(entrada: &Value, pasta_dados: &Path) -> Option<String> {
    let config = Config::carregar(pasta_dados).ok().flatten()?;
    let mut pastas: Vec<&str> = entrada
        .get("workspace_roots")
        .and_then(Value::as_array)
        .map(|lista| lista.iter().filter_map(Value::as_str).collect())
        .unwrap_or_default();
    if let Some(cwd) = entrada.get("cwd").and_then(Value::as_str) {
        pastas.push(cwd);
    }
    if !pastas
        .iter()
        .any(|c| workspace_e_do_cofre(c, &config.pasta_cofre))
    {
        return None;
    }
    let texto = preparar(pasta_dados)?;
    Some(json_grok(&format!("{texto}\n\n{INSTRUCAO_GROK}")))
}

/// Resposta de contexto do Grok Build (`additional_context`, aceito no `sessionStart`,
/// `beforeSubmitPrompt`, `preToolUse` e `postToolUseFailure`).
pub fn json_grok(texto: &str) -> String {
    serde_json::json!({ "additional_context": texto }).to_string()
}

/// Decodifica sequências `%XX` (UTF-8); sequências inválidas ficam como estão.
fn decodificar_percentual(texto: &str) -> String {
    let bytes = texto.as_bytes();
    let mut saida = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'%' && i + 2 < bytes.len() {
            let par = std::str::from_utf8(&bytes[i + 1..i + 3])
                .ok()
                .and_then(|h| u8::from_str_radix(h, 16).ok());
            if let Some(byte) = par {
                saida.push(byte);
                i += 3;
                continue;
            }
        }
        saida.push(bytes[i]);
        i += 1;
    }
    String::from_utf8_lossy(&saida).into_owned()
}

/// Forma comparável de um caminho: sem `file:///`, decodificado, com `\`, sem barra final e em minúsculas.
fn normalizar_caminho(caminho: &str) -> String {
    let texto = caminho.trim();
    let sem_prefixo = match texto.get(..8) {
        Some(inicio) if inicio.eq_ignore_ascii_case("file:///") => &texto[8..],
        _ => texto,
    };
    let decodificado = decodificar_percentual(sem_prefixo);
    let sem_verbatim = decodificado
        .strip_prefix("\\\\?\\")
        .unwrap_or(&decodificado);
    // Caminho de URI do Windows (`/c:/Users/...`, como o `workspace_roots` do Grok Build).
    let bytes = sem_verbatim.as_bytes();
    let sem_verbatim = if bytes.len() >= 3
        && bytes[0] == b'/'
        && bytes[1].is_ascii_alphabetic()
        && bytes[2] == b':'
    {
        &sem_verbatim[1..]
    } else {
        sem_verbatim
    };
    sem_verbatim
        .replace('/', "\\")
        .trim_end_matches('\\')
        .to_lowercase()
}

/// O caminho do workspace é o cofre ou uma subpasta dele?
///
/// Aceita caminho simples e URI (`file:///c%3A/Users/...`); ignora caixa e barra final.
pub fn workspace_e_do_cofre(caminho: &str, pasta_cofre: &Path) -> bool {
    let workspace = normalizar_caminho(caminho);
    let cofre = normalizar_caminho(&PathBuf::from(pasta_cofre).to_string_lossy());
    if workspace.is_empty() || cofre.is_empty() {
        return false;
    }
    workspace == cofre || workspace.starts_with(&format!("{cofre}\\"))
}

#[cfg(test)]
mod testes {
    use super::*;

    #[test]
    fn reconhece_caminho_simples_e_subpasta() {
        let cofre = Path::new(r"C:\Users\Pessoa\Documents\Cofre");
        assert!(workspace_e_do_cofre(
            r"C:\Users\Pessoa\Documents\Cofre",
            cofre
        ));
        assert!(workspace_e_do_cofre(
            "c:/users/pessoa/documents/cofre/",
            cofre
        ));
        assert!(workspace_e_do_cofre(
            r"C:\Users\Pessoa\Documents\Cofre\Projetos",
            cofre
        ));
        assert!(!workspace_e_do_cofre(
            r"C:\Users\Pessoa\Documents\Cofre2",
            cofre
        ));
        assert!(!workspace_e_do_cofre(r"C:\Users\Pessoa\Documents", cofre));
        assert!(!workspace_e_do_cofre("", cofre));
    }

    #[test]
    fn reconhece_uri_com_percentuais() {
        let cofre = Path::new(r"C:\Users\Pessoa\Documents\Cofre");
        assert!(workspace_e_do_cofre(
            "file:///c%3A/Users/Pessoa/Documents/Cofre",
            cofre
        ));
        assert!(workspace_e_do_cofre(
            "FILE:///C%3a/Users/Pessoa/Documents/Cofre/scripts/",
            cofre
        ));
        let com_espaco = Path::new(r"C:\Meu Cofre");
        assert!(workspace_e_do_cofre("file:///c%3A/Meu%20Cofre", com_espaco));
        assert!(!workspace_e_do_cofre("file:///c%3A/Outro", com_espaco));
    }

    #[test]
    fn reconhece_caminho_de_uri_do_grok() {
        let cofre = Path::new(r"C:\Users\Pessoa\Documents\Cofre");
        assert!(workspace_e_do_cofre(
            "/c:/Users/Pessoa/Documents/Cofre",
            cofre
        ));
        assert!(workspace_e_do_cofre(
            "/C:/Users/Pessoa/Documents/Cofre/Projetos",
            cofre
        ));
        assert!(!workspace_e_do_cofre("/c:/Users/Pessoa/Documents", cofre));
    }

    #[test]
    fn percentual_invalido_fica_como_esta() {
        assert_eq!(decodificar_percentual("a%zzb%2"), "a%zzb%2");
        assert_eq!(decodificar_percentual("%41%"), "A%");
    }
}
