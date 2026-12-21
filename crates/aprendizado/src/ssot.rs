//! Fonte Única da Verdade (ADR 0032): ação explícita, com backup prévio, que liga ou desliga a
//! política de usar só a Memória curada do AI Ecosystem.
//!
//! - Claude Code: `autoMemoryEnabled: false` no `~/.claude/settings.json` (desligar devolve o
//!   valor que havia antes, ou tira a chave).
//! - Codex: bloco marcado no `~/.codex/AGENTS.md` global orientando o uso da Memória curada no
//!   lugar das memórias próprias do Codex (desligar tira só o bloco).
//!
//! Nada muda sem chamada explícita. Antes de gravar, o arquivo vai para `<pasta_dados>\backups`.
//! As funções recebem a pasta pessoal para os testes usarem pastas temporárias.

use std::fs;
use std::io::ErrorKind;
use std::path::{Path, PathBuf};

use ai_ecosystem_core::integracao::{fazer_backup, gravar_json, ler_json};
use ai_ecosystem_core::pastas::{gravar_atomico, PASTA_BACKUPS};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};

use crate::config::pasta_aprendizado;
use crate::erros::{ErroAprendizado, Resultado};

/// Chave do Claude Code que liga a Auto Memory nativa.
pub const CHAVE_AUTO_MEMORY: &str = "autoMemoryEnabled";
/// Começo do bloco do app no `AGENTS.md` do Codex.
pub const MARCA_INICIO: &str = "<!-- ai-ecosystem:memoria-curada:inicio -->";
/// Fim do bloco do app no `AGENTS.md` do Codex.
pub const MARCA_FIM: &str = "<!-- ai-ecosystem:memoria-curada:fim -->";
/// Estado guardado para desfazer a política (`<pasta_dados>\aprendizado\ssot.json`).
const ARQUIVO_ESTADO: &str = "ssot.json";

/// Texto do bloco gravado no `AGENTS.md` global do Codex.
pub const DIRETRIZ_CODEX: &str = "## Memória (AI Ecosystem)\n\nA Memória curada do AI Ecosystem é a fonte única da verdade para fatos duráveis sobre o usuário, o ambiente e cada Projeto, compartilhada com Claude Code, Antigravity e Grok Build, e chega no início de cada sessão (Snapshot congelado). Não guarde esses fatos nas memórias próprias do Codex: grave-os com a tool `memory_mutate` do servidor MCP `ai-ecosystem` (pelo `tools_run`), com `scope` `user`, `memory` ou `project` (e `repo` com a pasta do Repositório). Nunca guarde segredos.";

/// Situação da política num agente.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct SituacaoAgenteSsot {
    /// O agente existe na máquina (pasta `~/.claude` ou `~/.codex`).
    pub instalado: bool,
    /// A política está aplicada.
    pub ligado: bool,
    /// Arquivo que a política altera.
    pub arquivo: String,
}

/// Situação da Fonte Única da Verdade nos agentes.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct SituacaoSsot {
    pub claude: SituacaoAgenteSsot,
    pub codex: SituacaoAgenteSsot,
}

/// O que a ação fez em cada agente.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct RelatorioSsot {
    pub claude: String,
    pub codex: String,
    pub situacao: SituacaoSsot,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
struct EstadoSsot {
    /// Valor de `autoMemoryEnabled` antes de ligar (`None` = a chave não existia).
    claude_valor_anterior: Option<Value>,
    /// O `AGENTS.md` do Codex foi criado pelo app ao ligar.
    codex_criou_arquivo: bool,
}

/// `~/.claude/settings.json`.
pub fn settings_claude(pasta_pessoal: &Path) -> PathBuf {
    pasta_pessoal.join(".claude").join("settings.json")
}

/// `~/.codex/AGENTS.md`.
pub fn agents_codex(pasta_pessoal: &Path) -> PathBuf {
    pasta_pessoal.join(".codex").join("AGENTS.md")
}

fn erro_nucleo(
    caminho: &Path,
) -> impl FnOnce(ai_ecosystem_core::ErroNucleo) -> ErroAprendizado + '_ {
    move |e| ErroAprendizado::do_nucleo(caminho, e)
}

fn ler_texto(caminho: &Path) -> Resultado<Option<String>> {
    match fs::read(caminho) {
        Ok(bytes) => Ok(Some(String::from_utf8_lossy(&bytes).into_owned())),
        Err(e) if e.kind() == ErrorKind::NotFound => Ok(None),
        Err(e) => Err(ErroAprendizado::arquivo(caminho)(e)),
    }
}

/// Situação atual nos dois agentes (só leitura; nunca falha).
pub fn situacao(pasta_pessoal: &Path) -> SituacaoSsot {
    let settings = settings_claude(pasta_pessoal);
    let claude_ligado = matches!(
        ler_json(&settings),
        Ok(Some(v)) if v.get(CHAVE_AUTO_MEMORY) == Some(&Value::Bool(false))
    );
    let agents = agents_codex(pasta_pessoal);
    let codex_ligado = ler_texto(&agents)
        .ok()
        .flatten()
        .is_some_and(|t| t.contains(MARCA_INICIO));
    SituacaoSsot {
        claude: SituacaoAgenteSsot {
            instalado: pasta_pessoal.join(".claude").is_dir(),
            ligado: claude_ligado,
            arquivo: settings.display().to_string(),
        },
        codex: SituacaoAgenteSsot {
            instalado: pasta_pessoal.join(".codex").is_dir(),
            ligado: codex_ligado,
            arquivo: agents.display().to_string(),
        },
    }
}

fn caminho_estado(pasta_dados: &Path) -> PathBuf {
    pasta_aprendizado(pasta_dados).join(ARQUIVO_ESTADO)
}

fn ler_estado(pasta_dados: &Path) -> EstadoSsot {
    fs::read_to_string(caminho_estado(pasta_dados))
        .ok()
        .and_then(|t| serde_json::from_str(&t).ok())
        .unwrap_or_default()
}

fn gravar_estado(pasta_dados: &Path, estado: &EstadoSsot) -> Resultado<()> {
    let caminho = caminho_estado(pasta_dados);
    let bytes = serde_json::to_vec_pretty(estado)
        .map_err(|e| ErroAprendizado::Invalido(format!("estado inválido: {e}")))?;
    gravar_atomico(&caminho, &bytes).map_err(erro_nucleo(&caminho))
}

/// Liga (`true`) ou desliga (`false`) a Fonte Única da Verdade no Claude Code e no Codex
/// instalados, com backup de cada arquivo antes de gravar.
pub fn definir(pasta_pessoal: &Path, pasta_dados: &Path, ligar: bool) -> Resultado<RelatorioSsot> {
    let backups = pasta_dados.join(PASTA_BACKUPS);
    let mut estado = ler_estado(pasta_dados);
    let claude = definir_claude(pasta_pessoal, &backups, &mut estado, ligar)?;
    let codex = definir_codex(pasta_pessoal, &backups, &mut estado, ligar)?;
    gravar_estado(pasta_dados, &estado)?;
    Ok(RelatorioSsot {
        claude,
        codex,
        situacao: situacao(pasta_pessoal),
    })
}

fn definir_claude(
    pasta_pessoal: &Path,
    backups: &Path,
    estado: &mut EstadoSsot,
    ligar: bool,
) -> Resultado<String> {
    if !pasta_pessoal.join(".claude").is_dir() {
        return Ok("Claude Code não encontrado; nada mudou".to_string());
    }
    let settings = settings_claude(pasta_pessoal);
    let mut raiz = ler_json(&settings)
        .map_err(erro_nucleo(&settings))?
        .unwrap_or_else(|| json!({}));
    let Some(objeto) = raiz.as_object_mut() else {
        return Err(ErroAprendizado::Invalido(format!(
            "{} não é um objeto JSON; nada mudou",
            settings.display()
        )));
    };
    let atual = objeto.get(CHAVE_AUTO_MEMORY).cloned();
    let ligado = atual == Some(Value::Bool(false));
    if ligar == ligado {
        return Ok(if ligar {
            "Auto Memory do Claude Code já estava desligada".to_string()
        } else {
            "a política não estava aplicada no Claude Code; nada mudou".to_string()
        });
    }
    if ligar {
        estado.claude_valor_anterior = atual;
        objeto.insert(CHAVE_AUTO_MEMORY.to_string(), Value::Bool(false));
    } else {
        match estado.claude_valor_anterior.take() {
            Some(valor) => {
                objeto.insert(CHAVE_AUTO_MEMORY.to_string(), valor);
            }
            None => {
                objeto.shift_remove(CHAVE_AUTO_MEMORY);
            }
        }
    }
    fazer_backup(&settings, backups).map_err(erro_nucleo(&settings))?;
    gravar_json(&settings, &raiz, backups).map_err(erro_nucleo(&settings))?;
    Ok(if ligar {
        "autoMemoryEnabled: false gravado no settings.json do Claude Code (backup feito)"
            .to_string()
    } else {
        "Auto Memory do Claude Code devolvida ao valor anterior (backup feito)".to_string()
    })
}

/// Bloco do app com as quebras de linha do arquivo.
fn bloco_codex(quebra: &str) -> String {
    format!("{MARCA_INICIO}\n{DIRETRIZ_CODEX}\n{MARCA_FIM}").replace('\n', quebra)
}

/// Tira o bloco do app (marcas inclusive) e as linhas vazias que sobram em volta.
fn sem_bloco(texto: &str) -> String {
    let (Some(ini), Some(fim)) = (texto.find(MARCA_INICIO), texto.find(MARCA_FIM)) else {
        return texto.to_string();
    };
    if fim < ini {
        return texto.to_string();
    }
    let antes = texto[..ini].trim_end();
    let depois = texto[fim + MARCA_FIM.len()..].trim_start();
    let quebra = if texto.contains("\r\n") { "\r\n" } else { "\n" };
    match (antes.is_empty(), depois.is_empty()) {
        (true, true) => String::new(),
        (true, false) => depois.to_string(),
        (false, true) => format!("{antes}{quebra}"),
        (false, false) => format!("{antes}{quebra}{quebra}{depois}"),
    }
}

fn definir_codex(
    pasta_pessoal: &Path,
    backups: &Path,
    estado: &mut EstadoSsot,
    ligar: bool,
) -> Resultado<String> {
    if !pasta_pessoal.join(".codex").is_dir() {
        return Ok("Codex não encontrado; nada mudou".to_string());
    }
    let arquivo = agents_codex(pasta_pessoal);
    let atual = ler_texto(&arquivo)?;
    let ligado = atual.as_deref().is_some_and(|t| t.contains(MARCA_INICIO));
    if ligar == ligado {
        return Ok(if ligar {
            "a diretriz já estava no AGENTS.md do Codex".to_string()
        } else {
            "a diretriz não estava no AGENTS.md do Codex; nada mudou".to_string()
        });
    }
    fazer_backup(&arquivo, backups).map_err(erro_nucleo(&arquivo))?;
    if ligar {
        let texto = atual.clone().unwrap_or_default();
        let quebra = if texto.contains("\r\n") { "\r\n" } else { "\n" };
        let base = texto.trim_end();
        let novo = if base.is_empty() {
            format!("{}{quebra}", bloco_codex(quebra))
        } else {
            format!("{base}{quebra}{quebra}{}{quebra}", bloco_codex(quebra))
        };
        estado.codex_criou_arquivo = atual.is_none();
        gravar_atomico(&arquivo, novo.as_bytes()).map_err(erro_nucleo(&arquivo))?;
        return Ok(
            "diretriz da Memória curada gravada no AGENTS.md do Codex (backup feito)".to_string(),
        );
    }
    let restante = sem_bloco(atual.as_deref().unwrap_or_default());
    if restante.trim().is_empty() && estado.codex_criou_arquivo {
        fs::remove_file(&arquivo).map_err(ErroAprendizado::arquivo(&arquivo))?;
    } else {
        gravar_atomico(&arquivo, restante.as_bytes()).map_err(erro_nucleo(&arquivo))?;
    }
    estado.codex_criou_arquivo = false;
    Ok("diretriz da Memória curada retirada do AGENTS.md do Codex (backup feito)".to_string())
}
