//! Integração com os agentes: hook e registro do MCP.
//!
//! Tudo aqui mexe em arquivos dos agentes (Claude Code e Antigravity). Por isso toda escrita passa
//! por backup antes, gravação atômica e releitura para conferir. Nenhum token vai para erro ou log.

use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};

use chrono::Local;
use serde::{Deserialize, Serialize};
use serde_json::{json, Map, Value};

use crate::clientes::ClienteResumo;
use crate::erros::{ErroNucleo, Resultado};
use crate::pastas::gravar_atomico;

/// Nome do executável do hook nativo.
pub const NOME_EXE_HOOK: &str = "ai-ecosystem-hook.exe";

/// Quantos backups de cada arquivo ficam guardados.
const BACKUPS_GUARDADOS: usize = 5;
/// Tamanho do carimbo AAAAMMDD-HHMMSS-mmm no nome do backup.
const TAMANHO_CARIMBO: usize = 19;
/// Eventos do Claude Code que o hook do app ocupa.
const EVENTO_PRE: &str = "PreToolUse";
const EVENTO_FALHA: &str = "PostToolUseFailure";
/// Eventos do Claude Code usados pelos hooks de log.
const EVENTO_STOP: &str = "Stop";
const EVENTO_FIM_SESSAO: &str = "SessionEnd";
const EVENTOS_LOGS: [&str; 2] = [EVENTO_STOP, EVENTO_FIM_SESSAO];
/// Sufixo esperado nos comandos do hook de log do app.
const SUFIXO_HOOK_LOG: &str = " claude log";
/// Marca do script legado do plugin AI Log Manager.
const MARCA_PLUGIN_LOG: &str = "ai-log-manager-hook.mjs";
/// Evento de início de sessão (Claude Code e Antigravity usam o mesmo nome).
const EVENTO_INICIO: &str = "SessionStart";
/// Sufixo esperado nos comandos do hook de início do Claude Code.
const SUFIXO_HOOK_INICIO: &str = " claude inicio";
/// Sufixo esperado nos comandos do hook de início do Antigravity.
const SUFIXO_HOOK_INICIO_ANTIGRAVITY: &str = " antigravity inicio";
/// Marcas dos scripts Python que o hook de início substitui (skills e perfil "Sobre mim").
const MARCAS_SCRIPTS_ANTIGOS: [&str; 2] = ["sincronizar_skills.py", "hook_perfil_sobre_mim.py"];

// ---------------------------------------------------------------------------------------------
// Tipos, caminhos e backup
// ---------------------------------------------------------------------------------------------

/// Agentes de IA que o app sabe integrar.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum TipoAgente {
    ClaudeCode,
    Antigravity,
    GrokBuild,
}

impl TipoAgente {
    /// Todos os agentes, o Claude Code primeiro.
    pub const TODOS: [TipoAgente; 3] = [
        TipoAgente::ClaudeCode,
        TipoAgente::Antigravity,
        TipoAgente::GrokBuild,
    ];

    /// Identificador estável usado nos clientes e na interface.
    pub fn id(&self) -> &'static str {
        match self {
            TipoAgente::ClaudeCode => "claude-code",
            TipoAgente::Antigravity => "antigravity",
            TipoAgente::GrokBuild => "grok-build",
        }
    }

    /// Nome para mostrar ao usuário.
    pub fn nome(&self) -> &'static str {
        match self {
            TipoAgente::ClaudeCode => "Claude Code",
            TipoAgente::Antigravity => "Antigravity",
            TipoAgente::GrokBuild => "Grok Build",
        }
    }

    /// Agente a partir do identificador.
    pub fn de_id(id: &str) -> Option<TipoAgente> {
        match id {
            "claude-code" => Some(TipoAgente::ClaudeCode),
            "antigravity" => Some(TipoAgente::Antigravity),
            "grok-build" => Some(TipoAgente::GrokBuild),
            _ => None,
        }
    }

    /// Chave que guarda a URL do servidor no arquivo do agente.
    pub fn chave_url(&self) -> &'static str {
        match self {
            TipoAgente::ClaudeCode | TipoAgente::GrokBuild => "url",
            TipoAgente::Antigravity => "serverUrl",
        }
    }

    /// O app cria a própria entrada no arquivo do agente (não depende de uma entrada anterior do
    /// plugin do Obsidian, que está descontinuado). Vale para todos os agentes (LANC-4): uma máquina
    /// nova conecta o Claude Code, o Antigravity e o Grok Build do zero, e não há token antigo do
    /// plugin a guardar.
    pub fn cria_entrada(&self) -> bool {
        true
    }
}

/// Pasta pessoal do usuário (vazia se o sistema não informar).
pub fn pasta_pessoal() -> PathBuf {
    dirs::home_dir().unwrap_or_default()
}

/// Arquivo de configuração do agente. Claude Code: respeita CLAUDE_CONFIG_DIR, se definida e não vazia.
pub fn caminho_config(tipo: TipoAgente, pasta_pessoal: &Path) -> PathBuf {
    match tipo {
        TipoAgente::ClaudeCode => {
            if let Some(pasta) = std::env::var_os("CLAUDE_CONFIG_DIR") {
                if !pasta.is_empty() {
                    return PathBuf::from(pasta).join(".claude.json");
                }
            }
            pasta_pessoal.join(".claude.json")
        }
        TipoAgente::Antigravity => pasta_pessoal
            .join(".gemini")
            .join("config")
            .join("mcp_config.json"),
        // Grok Build instalado como Janela de Agentes (fork do Cursor, pasta de dados `.cursor`):
        // MCP global em `~/.cursor/mcp.json`, com `mcpServers`. O CLI de terminal (`grok`, com
        // `~/.grok/config.toml`) não é o produto usado; o registro em TOML fica disponível em
        // `registrar_grok` para quando for.
        TipoAgente::GrokBuild => pasta_pessoal.join(".cursor").join("mcp.json"),
    }
}

/// Settings do Claude Code dentro do cofre, onde ficam os hooks.
pub fn caminho_settings_cofre(pasta_cofre: &Path) -> PathBuf {
    pasta_cofre.join(".claude").join("settings.local.json")
}

/// Settings pessoal do Claude Code (`~/.claude/settings.json`), onde ficam os hooks de log.
pub fn caminho_settings_pessoal(pasta_pessoal: &Path) -> PathBuf {
    pasta_pessoal.join(".claude").join("settings.json")
}

pub(crate) fn erro_agente(caminho: &Path, detalhe: impl Into<String>) -> ErroNucleo {
    ErroNucleo::ArquivoAgente {
        caminho: caminho.to_path_buf(),
        detalhe: detalhe.into(),
    }
}

/// Lê um JSON. Ausente: None. Ilegível ou inválido: erro, sem tocar no arquivo.
pub(crate) fn ler_json(caminho: &Path) -> Resultado<Option<Value>> {
    let bytes = match fs::read(caminho) {
        Ok(bytes) => bytes,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(None),
        Err(e) => return Err(erro_agente(caminho, format!("não consegui ler: {e}"))),
    };
    let texto = String::from_utf8(bytes)
        .map_err(|_| erro_agente(caminho, "o arquivo não está em UTF-8"))?;
    let texto = texto.strip_prefix('\u{feff}').unwrap_or(&texto);
    serde_json::from_str(texto)
        .map(Some)
        .map_err(|e| erro_agente(caminho, format!("o JSON é inválido ({e})")))
}

/// Backups existentes de um arquivo, do mais antigo para o mais recente (ordem pelo nome).
fn backups_do_arquivo(caminho: &Path, pasta_backups: &Path) -> Vec<PathBuf> {
    let Some(nome) = caminho
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
    else {
        return Vec::new();
    };
    let prefixo = format!("{nome}.");
    let Ok(lista) = fs::read_dir(pasta_backups) else {
        return Vec::new();
    };
    let mut achados: Vec<PathBuf> = lista
        .filter_map(|e| e.ok())
        .map(|e| e.path())
        .filter(|p| {
            let Some(n) = p.file_name().map(|n| n.to_string_lossy().into_owned()) else {
                return false;
            };
            match n
                .strip_prefix(&prefixo)
                .and_then(|resto| resto.strip_suffix(".bak"))
            {
                Some(carimbo) => carimbo.len() == TAMANHO_CARIMBO,
                None => false,
            }
        })
        .collect();
    achados.sort();
    achados
}

/// Copia o arquivo para a pasta de backups e mantém só os 5 mais recentes. Arquivo ausente: não faz nada.
pub(crate) fn fazer_backup(caminho: &Path, pasta_backups: &Path) -> Resultado<()> {
    if !caminho.is_file() {
        return Ok(());
    }
    let Some(nome) = caminho
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
    else {
        return Ok(());
    };
    fs::create_dir_all(pasta_backups).map_err(ErroNucleo::arquivo(pasta_backups))?;
    let destino = loop {
        let carimbo = Local::now().format("%Y%m%d-%H%M%S-%3f");
        let candidato = pasta_backups.join(format!("{nome}.{carimbo}.bak"));
        if !candidato.exists() {
            break candidato;
        }
        // Dois backups no mesmo milissegundo: espera o relógio andar para não sobrescrever.
        std::thread::sleep(std::time::Duration::from_millis(2));
    };
    fs::copy(caminho, &destino)
        .map_err(|e| erro_agente(caminho, format!("não consegui fazer o backup: {e}")))?;
    let existentes = backups_do_arquivo(caminho, pasta_backups);
    if existentes.len() > BACKUPS_GUARDADOS {
        for antigo in &existentes[..existentes.len() - BACKUPS_GUARDADOS] {
            let _ = fs::remove_file(antigo);
        }
    }
    Ok(())
}

/// Grava o JSON de forma atômica, relê e confere. Se não bater, restaura o backup mais recente.
pub(crate) fn gravar_json(caminho: &Path, valor: &Value, pasta_backups: &Path) -> Resultado<()> {
    let bytes = serde_json::to_vec_pretty(valor)
        .map_err(|e| erro_agente(caminho, format!("não consegui montar o JSON: {e}")))?;
    gravar_atomico(caminho, &bytes)?;
    let conferiu = matches!(ler_json(caminho), Ok(Some(lido)) if &lido == valor);
    if conferiu {
        return Ok(());
    }
    match backups_do_arquivo(caminho, pasta_backups).last() {
        Some(backup) => {
            let _ = fs::copy(backup, caminho);
        }
        None => {
            let _ = fs::remove_file(caminho);
        }
    }
    Err(erro_agente(
        caminho,
        "a conferência depois de gravar falhou; o arquivo anterior foi restaurado",
    ))
}

// ---------------------------------------------------------------------------------------------
// Hook do Claude Code
// ---------------------------------------------------------------------------------------------

/// Situação do hook nativo no settings do Claude Code.
#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
pub struct SituacaoHook {
    pub settings: String,
    pub instalado: bool,
    pub exe: String,
    pub exe_existe: bool,
    pub nucleo_antigo: bool,
}

/// Hook do núcleo antigo (script .mjs) que o app substitui. O ` resumo` fica, pois migra depois.
fn eh_do_nucleo_antigo(comando: &str) -> bool {
    comando.contains("ai-ecosystem-hook.mjs")
        && (comando.ends_with(" ai-ecosystem despacho") || comando.ends_with(" ai-ecosystem falha"))
}

/// Hook do app (o executável nativo).
pub(crate) fn eh_nosso(comando: &str) -> bool {
    comando.contains(NOME_EXE_HOOK)
}

pub(crate) fn comando_do_hook(hook: &Value) -> Option<&str> {
    hook.get("command").and_then(Value::as_str)
}

/// Remove dos grupos do evento os hooks que `tirar` aceita e apaga os grupos que ficaram vazios.
/// Devolve se algo mudou.
pub(crate) fn tirar_hooks(
    hooks: &mut Map<String, Value>,
    evento: &str,
    settings: &Path,
    tirar: &dyn Fn(&str) -> bool,
) -> Resultado<bool> {
    let Some(valor) = hooks.get_mut(evento) else {
        return Ok(false);
    };
    let Some(grupos) = valor.as_array_mut() else {
        return Err(erro_agente(
            settings,
            format!("hooks.{evento} não é uma lista"),
        ));
    };
    let mut mudou = false;
    for grupo in grupos.iter_mut() {
        if let Some(lista) = grupo.get_mut("hooks").and_then(Value::as_array_mut) {
            let antes = lista.len();
            lista.retain(|h| !comando_do_hook(h).is_some_and(tirar));
            if lista.len() != antes {
                mudou = true;
            }
        }
    }
    if mudou {
        grupos.retain(|g| match g.get("hooks").and_then(Value::as_array) {
            Some(lista) => !lista.is_empty(),
            None => true,
        });
    }
    Ok(mudou)
}

/// Objeto "hooks" do settings, criado se faltar.
pub(crate) fn hooks_do_settings<'a>(
    raiz: &'a mut Value,
    settings: &Path,
) -> Resultado<&'a mut Map<String, Value>> {
    let Some(objeto) = raiz.as_object_mut() else {
        return Err(erro_agente(settings, "o conteúdo não é um objeto JSON"));
    };
    objeto
        .entry("hooks")
        .or_insert_with(|| Value::Object(Map::new()))
        .as_object_mut()
        .ok_or_else(|| erro_agente(settings, "\"hooks\" não é um objeto"))
}

/// Instala o hook nativo no settings: troca os hooks de despacho e falha do núcleo antigo pelos do app.
pub fn instalar_hook_claude(settings: &Path, exe: &Path, pasta_backups: &Path) -> Resultado<()> {
    let mut raiz = ler_json(settings)?.unwrap_or_else(|| json!({}));
    fazer_backup(settings, pasta_backups)?;
    let exe_texto = exe.display().to_string();
    let novos = [
        (
            EVENTO_PRE,
            json!({
                "matcher": "Grep|Glob|Bash|PowerShell",
                "hooks": [{
                    "type": "command",
                    "command": format!("\"{exe_texto}\" claude pretool"),
                    "timeout": 5
                }]
            }),
        ),
        (
            EVENTO_FALHA,
            json!({
                "matcher": "mcp__.*",
                "hooks": [{
                    "type": "command",
                    "command": format!("\"{exe_texto}\" claude falha"),
                    "timeout": 5
                }]
            }),
        ),
    ];
    let hooks = hooks_do_settings(&mut raiz, settings)?;
    for (evento, entrada) in novos {
        tirar_hooks(hooks, evento, settings, &|c| {
            eh_do_nucleo_antigo(c) || eh_nosso(c)
        })?;
        let lista = hooks
            .entry(evento)
            .or_insert_with(|| Value::Array(Vec::new()))
            .as_array_mut()
            .ok_or_else(|| erro_agente(settings, format!("hooks.{evento} não é uma lista")))?;
        lista.push(entrada);
    }
    gravar_json(settings, &raiz, pasta_backups)
}

/// Remove só os hooks do app. Não recoloca os do núcleo antigo.
pub fn remover_hook_claude(settings: &Path, pasta_backups: &Path) -> Resultado<()> {
    let Some(mut raiz) = ler_json(settings)? else {
        return Ok(());
    };
    let mut mudou = false;
    if raiz.get("hooks").is_some() {
        let hooks = hooks_do_settings(&mut raiz, settings)?;
        for evento in [EVENTO_PRE, EVENTO_FALHA] {
            if tirar_hooks(hooks, evento, settings, &eh_nosso)? {
                mudou = true;
                let vazio = hooks
                    .get(evento)
                    .and_then(Value::as_array)
                    .is_some_and(|l| l.is_empty());
                if vazio {
                    hooks.remove(evento);
                }
            }
        }
    }
    if !mudou {
        return Ok(());
    }
    fazer_backup(settings, pasta_backups)?;
    gravar_json(settings, &raiz, pasta_backups)
}

pub(crate) fn comandos_do_evento(raiz: &Value, evento: &str) -> Vec<String> {
    raiz.get("hooks")
        .and_then(|h| h.get(evento))
        .and_then(Value::as_array)
        .map(|grupos| {
            grupos
                .iter()
                .filter_map(|g| g.get("hooks").and_then(Value::as_array))
                .flatten()
                .filter_map(|h| comando_do_hook(h).map(str::to_string))
                .collect()
        })
        .unwrap_or_default()
}

/// Situação do hook. Nunca falha: arquivo ausente ou inválido conta como não instalado.
pub fn situacao_hook_claude(settings: &Path, exe: &Path) -> SituacaoHook {
    let mut tem_pre = false;
    let mut tem_falha = false;
    let mut antigo = false;
    if let Ok(Some(raiz)) = ler_json(settings) {
        let pre = comandos_do_evento(&raiz, EVENTO_PRE);
        let falha = comandos_do_evento(&raiz, EVENTO_FALHA);
        tem_pre = pre.iter().any(|c| eh_nosso(c));
        tem_falha = falha.iter().any(|c| eh_nosso(c));
        antigo = pre
            .iter()
            .chain(falha.iter())
            .any(|c| eh_do_nucleo_antigo(c));
    }
    SituacaoHook {
        settings: settings.display().to_string(),
        instalado: tem_pre && tem_falha,
        exe: exe.display().to_string(),
        exe_existe: exe.is_file(),
        nucleo_antigo: antigo,
    }
}

// ---------------------------------------------------------------------------------------------
// Hooks de log do Claude Code
// ---------------------------------------------------------------------------------------------

/// Situação dos hooks de log do app no settings pessoal do Claude Code.
#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
pub struct SituacaoHooksLogs {
    pub settings: String,
    pub instalado: bool,
    pub exe: String,
    pub exe_existe: bool,
    pub plugin_antigo: bool,
}

/// Hook de log do app (executável nativo terminado em `" claude log"`).
fn eh_nosso_de_log(comando: &str) -> bool {
    eh_nosso(comando) && comando.ends_with(SUFIXO_HOOK_LOG)
}

/// Hook de log do plugin antigo do AI Log Manager.
fn eh_do_plugin_de_log(comando: &str) -> bool {
    comando.contains(MARCA_PLUGIN_LOG)
}

/// Instala os hooks de log (`Stop` e `SessionEnd`) no settings pessoal do Claude Code.
///
/// Remove entradas do plugin antigo e entradas antigas do próprio hook de log nos dois eventos,
/// preservando os hooks de pretool/falha e de qualquer outra ferramenta.
pub fn instalar_hooks_logs_claude(
    settings: &Path,
    exe: &Path,
    pasta_backups: &Path,
) -> Resultado<()> {
    let mut raiz = ler_json(settings)?.unwrap_or_else(|| json!({}));
    let exe_texto = exe.display().to_string();
    {
        let hooks = hooks_do_settings(&mut raiz, settings)?;
        for evento in EVENTOS_LOGS {
            tirar_hooks(hooks, evento, settings, &|c| {
                eh_do_plugin_de_log(c) || eh_nosso_de_log(c)
            })?;
            let entrada = json!({
                "hooks": [{
                    "type": "command",
                    "command": format!("\"{exe_texto}\" claude log"),
                    "timeout": 10
                }]
            });
            let lista = hooks
                .entry(evento)
                .or_insert_with(|| Value::Array(Vec::new()))
                .as_array_mut()
                .ok_or_else(|| erro_agente(settings, format!("hooks.{evento} não é uma lista")))?;
            lista.push(entrada);
        }
    }
    fazer_backup(settings, pasta_backups)?;
    gravar_json(settings, &raiz, pasta_backups)
}

/// Remove só os hooks de log do app (`Stop` e `SessionEnd`), apagando o evento se ficar vazio.
///
/// Não recoloca os hooks do plugin antigo nem mexe em pretool/falha ou hooks de outras ferramentas.
pub fn remover_hooks_logs_claude(settings: &Path, pasta_backups: &Path) -> Resultado<()> {
    let Some(mut raiz) = ler_json(settings)? else {
        return Ok(());
    };
    if !raiz.is_object() {
        return Err(erro_agente(settings, "o conteúdo não é um objeto JSON"));
    }
    let mut mudou = false;
    if raiz.get("hooks").is_some() {
        let hooks = hooks_do_settings(&mut raiz, settings)?;
        for evento in EVENTOS_LOGS {
            if tirar_hooks(hooks, evento, settings, &eh_nosso_de_log)? {
                mudou = true;
                let vazio = hooks
                    .get(evento)
                    .and_then(Value::as_array)
                    .is_some_and(|l| l.is_empty());
                if vazio {
                    hooks.shift_remove(evento);
                }
            }
        }
    }
    if !mudou {
        return Ok(());
    }
    fazer_backup(settings, pasta_backups)?;
    gravar_json(settings, &raiz, pasta_backups)
}

/// Situação dos hooks de log do Claude Code. Nunca falha: arquivo ausente ou inválido conta como não instalado.
pub fn situacao_hooks_logs_claude(settings: &Path, exe: &Path) -> SituacaoHooksLogs {
    let mut tem_stop = false;
    let mut tem_fim = false;
    let mut plugin_antigo = false;
    if let Ok(Some(raiz)) = ler_json(settings) {
        let stop = comandos_do_evento(&raiz, EVENTO_STOP);
        let fim = comandos_do_evento(&raiz, EVENTO_FIM_SESSAO);
        tem_stop = stop.iter().any(|c| eh_nosso_de_log(c));
        tem_fim = fim.iter().any(|c| eh_nosso_de_log(c));
        plugin_antigo = stop
            .iter()
            .chain(fim.iter())
            .any(|c| eh_do_plugin_de_log(c));
    }
    SituacaoHooksLogs {
        settings: settings.display().to_string(),
        instalado: tem_stop && tem_fim,
        exe: exe.display().to_string(),
        exe_existe: exe.is_file(),
        plugin_antigo,
    }
}

// ---------------------------------------------------------------------------------------------
// Hook de início de sessão (Claude Code e Antigravity)
// ---------------------------------------------------------------------------------------------

/// Situação do hook de início de sessão (skills e perfil "Sobre mim").
#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
pub struct SituacaoHookInicio {
    pub settings: String,
    pub instalado: bool,
    pub exe: String,
    pub exe_existe: bool,
    pub scripts_antigos: bool,
}

/// Hook de início do Claude Code do app (executável nativo terminado em `" claude inicio"`).
fn eh_nosso_de_inicio(comando: &str) -> bool {
    eh_nosso(comando) && comando.ends_with(SUFIXO_HOOK_INICIO)
}

/// Hook de início do Antigravity do app (executável nativo terminado em `" antigravity inicio"`).
fn eh_nosso_de_inicio_antigravity(comando: &str) -> bool {
    eh_nosso(comando) && comando.ends_with(SUFIXO_HOOK_INICIO_ANTIGRAVITY)
}

/// Comando dos scripts Python que o hook de início substitui.
fn eh_script_antigo(comando: &str) -> bool {
    MARCAS_SCRIPTS_ANTIGOS
        .iter()
        .any(|marca| comando.contains(marca))
}

/// Instala o hook de início no settings do Claude Code (`settings.local.json` do cofre).
///
/// Troca os dois scripts Python do SessionStart e entradas antigas do próprio hook pelo comando
/// nativo. Preserva o grupo `ai-ecosystem-hook.mjs ai-ecosystem resumo` e os outros eventos.
pub fn instalar_hook_inicio_claude(
    settings: &Path,
    exe: &Path,
    pasta_backups: &Path,
) -> Resultado<()> {
    let mut raiz = ler_json(settings)?.unwrap_or_else(|| json!({}));
    let exe_texto = exe.display().to_string();
    {
        let hooks = hooks_do_settings(&mut raiz, settings)?;
        tirar_hooks(hooks, EVENTO_INICIO, settings, &|c| {
            eh_script_antigo(c) || eh_nosso_de_inicio(c)
        })?;
        let entrada = json!({
            "hooks": [{
                "type": "command",
                "command": format!("\"{exe_texto}\"{SUFIXO_HOOK_INICIO}"),
                "timeout": 20
            }]
        });
        let lista = hooks
            .entry(EVENTO_INICIO)
            .or_insert_with(|| Value::Array(Vec::new()))
            .as_array_mut()
            .ok_or_else(|| {
                erro_agente(settings, format!("hooks.{EVENTO_INICIO} não é uma lista"))
            })?;
        lista.push(entrada);
    }
    fazer_backup(settings, pasta_backups)?;
    gravar_json(settings, &raiz, pasta_backups)
}

/// Remove só o hook de início do app (não recoloca os scripts Python nem mexe no `resumo`).
pub fn remover_hook_inicio_claude(settings: &Path, pasta_backups: &Path) -> Resultado<()> {
    let Some(mut raiz) = ler_json(settings)? else {
        return Ok(());
    };
    if !raiz.is_object() {
        return Err(erro_agente(settings, "o conteúdo não é um objeto JSON"));
    }
    let mut mudou = false;
    if raiz.get("hooks").is_some() {
        let hooks = hooks_do_settings(&mut raiz, settings)?;
        if tirar_hooks(hooks, EVENTO_INICIO, settings, &eh_nosso_de_inicio)? {
            mudou = true;
            let vazio = hooks
                .get(EVENTO_INICIO)
                .and_then(Value::as_array)
                .is_some_and(|l| l.is_empty());
            if vazio {
                hooks.shift_remove(EVENTO_INICIO);
            }
        }
    }
    if !mudou {
        return Ok(());
    }
    fazer_backup(settings, pasta_backups)?;
    gravar_json(settings, &raiz, pasta_backups)
}

/// Situação do hook de início do Claude Code. Nunca falha: ausente ou inválido conta como não instalado.
pub fn situacao_hook_inicio_claude(settings: &Path, exe: &Path) -> SituacaoHookInicio {
    let mut instalado = false;
    let mut scripts_antigos = false;
    if let Ok(Some(raiz)) = ler_json(settings) {
        let comandos = comandos_do_evento(&raiz, EVENTO_INICIO);
        instalado = comandos.iter().any(|c| eh_nosso_de_inicio(c));
        scripts_antigos = comandos.iter().any(|c| eh_script_antigo(c));
    }
    SituacaoHookInicio {
        settings: settings.display().to_string(),
        instalado,
        exe: exe.display().to_string(),
        exe_existe: exe.is_file(),
        scripts_antigos,
    }
}

// ---------------------------------------------------------------------------------------------
// Hook do Antigravity
// ---------------------------------------------------------------------------------------------

/// Chave do app dentro do hooks.json do Antigravity.
pub const CHAVE_HOOK_ANTIGRAVITY: &str = "ai-ecosystem";
/// Tools do Antigravity que o hook acompanha.
pub const MATCHER_ANTIGRAVITY: &str = "grep_search|find_by_name";

/// Arquivo hooks.json do Antigravity.
pub fn caminho_hooks_antigravity(pasta_pessoal: &Path) -> PathBuf {
    pasta_pessoal
        .join(".gemini")
        .join("config")
        .join("hooks.json")
}

/// Instala o hook do app no hooks.json do Antigravity, sem mexer nas outras chaves.
///
/// Um `SessionStart` que já esteja na chave do app (hook de início) é preservado.
pub fn instalar_hook_antigravity(
    arquivo: &Path,
    exe: &Path,
    pasta_backups: &Path,
) -> Resultado<()> {
    let mut raiz = ler_json(arquivo)?.unwrap_or_else(|| json!({}));
    if !raiz.is_object() {
        return Err(erro_agente(arquivo, "o conteúdo não é um objeto JSON"));
    }
    fazer_backup(arquivo, pasta_backups)?;
    let exe_texto = exe.display().to_string();
    let mut valor = json!({
        "PreToolUse": [{
            "matcher": MATCHER_ANTIGRAVITY,
            "hooks": [{
                "type": "command",
                "command": format!("\"{exe_texto}\" antigravity pretool"),
                "timeout": 5
            }]
        }],
        "PreInvocation": [{
            "type": "command",
            "command": format!("\"{exe_texto}\" antigravity invocacao"),
            "timeout": 5
        }]
    });
    let inicio_existente = raiz
        .get(CHAVE_HOOK_ANTIGRAVITY)
        .and_then(|v| v.get(EVENTO_INICIO))
        .cloned();
    if let (Some(inicio), Some(objeto)) = (inicio_existente, valor.as_object_mut()) {
        objeto.insert(EVENTO_INICIO.to_string(), inicio);
    }
    if let Some(objeto) = raiz.as_object_mut() {
        objeto.insert(CHAVE_HOOK_ANTIGRAVITY.to_string(), valor);
    }
    gravar_json(arquivo, &raiz, pasta_backups)
}

/// Remove a chave do app do hooks.json, só se ela cita o executável do app.
pub fn remover_hook_antigravity(arquivo: &Path, pasta_backups: &Path) -> Resultado<()> {
    let Some(mut raiz) = ler_json(arquivo)? else {
        return Ok(());
    };
    let nosso = raiz
        .get(CHAVE_HOOK_ANTIGRAVITY)
        .and_then(|v| serde_json::to_string(v).ok())
        .is_some_and(|t| t.contains(NOME_EXE_HOOK));
    if !nosso {
        return Ok(());
    }
    fazer_backup(arquivo, pasta_backups)?;
    if let Some(objeto) = raiz.as_object_mut() {
        objeto.shift_remove(CHAVE_HOOK_ANTIGRAVITY);
    }
    gravar_json(arquivo, &raiz, pasta_backups)
}

/// Situação do hook do Antigravity. Nunca falha: ausente ou inválido conta como não instalado.
pub fn situacao_hook_antigravity(arquivo: &Path, exe: &Path) -> SituacaoHook {
    let mut instalado = false;
    if let Ok(Some(raiz)) = ler_json(arquivo) {
        if let Some(entrada) = raiz.get(CHAVE_HOOK_ANTIGRAVITY) {
            let tem_pre = entrada
                .get(EVENTO_PRE)
                .and_then(Value::as_array)
                .is_some_and(|grupos| {
                    grupos
                        .iter()
                        .filter_map(|g| g.get("hooks").and_then(Value::as_array))
                        .flatten()
                        .filter_map(comando_do_hook)
                        .any(eh_nosso)
                });
            let tem_invocacao = entrada
                .get("PreInvocation")
                .and_then(Value::as_array)
                .is_some_and(|lista| lista.iter().filter_map(comando_do_hook).any(eh_nosso));
            instalado = tem_pre && tem_invocacao;
        }
    }
    SituacaoHook {
        settings: arquivo.display().to_string(),
        instalado,
        exe: exe.display().to_string(),
        exe_existe: exe.is_file(),
        nucleo_antigo: false,
    }
}

/// Handlers do `SessionStart` da chave do app, se existir e for uma lista.
fn handlers_de_inicio_antigravity(raiz: &Value) -> Vec<String> {
    raiz.get(CHAVE_HOOK_ANTIGRAVITY)
        .and_then(|v| v.get(EVENTO_INICIO))
        .and_then(Value::as_array)
        .map(|lista| {
            lista
                .iter()
                .filter_map(|h| comando_do_hook(h).map(str::to_string))
                .collect()
        })
        .unwrap_or_default()
}

/// Instala o hook de início no hooks.json do Antigravity, dentro da chave `ai-ecosystem`.
///
/// Cria o objeto da chave se faltar (erro se existir e não for objeto) e preserva `PreToolUse`,
/// `PreInvocation` e handlers de `SessionStart` que não sejam do app.
pub fn instalar_hook_inicio_antigravity(
    arquivo: &Path,
    exe: &Path,
    pasta_backups: &Path,
) -> Resultado<()> {
    let mut raiz = ler_json(arquivo)?.unwrap_or_else(|| json!({}));
    let Some(topo) = raiz.as_object_mut() else {
        return Err(erro_agente(arquivo, "o conteúdo não é um objeto JSON"));
    };
    let exe_texto = exe.display().to_string();
    {
        let entrada = topo
            .entry(CHAVE_HOOK_ANTIGRAVITY)
            .or_insert_with(|| Value::Object(Map::new()))
            .as_object_mut()
            .ok_or_else(|| {
                erro_agente(
                    arquivo,
                    format!("\"{CHAVE_HOOK_ANTIGRAVITY}\" não é um objeto"),
                )
            })?;
        let lista = entrada
            .entry(EVENTO_INICIO)
            .or_insert_with(|| Value::Array(Vec::new()))
            .as_array_mut()
            .ok_or_else(|| {
                erro_agente(
                    arquivo,
                    format!("{CHAVE_HOOK_ANTIGRAVITY}.{EVENTO_INICIO} não é uma lista"),
                )
            })?;
        lista.retain(|h| !comando_do_hook(h).is_some_and(eh_nosso_de_inicio_antigravity));
        lista.push(json!({
            "type": "command",
            "command": format!("\"{exe_texto}\"{SUFIXO_HOOK_INICIO_ANTIGRAVITY}"),
            "timeout": 20
        }));
    }
    fazer_backup(arquivo, pasta_backups)?;
    gravar_json(arquivo, &raiz, pasta_backups)
}

/// Remove só o `SessionStart` do app do hooks.json do Antigravity (apaga a chave se ficar vazia).
pub fn remover_hook_inicio_antigravity(arquivo: &Path, pasta_backups: &Path) -> Resultado<()> {
    let Some(mut raiz) = ler_json(arquivo)? else {
        return Ok(());
    };
    let Some(entrada) = raiz
        .get_mut(CHAVE_HOOK_ANTIGRAVITY)
        .and_then(Value::as_object_mut)
    else {
        return Ok(());
    };
    let Some(lista) = entrada.get_mut(EVENTO_INICIO).and_then(Value::as_array_mut) else {
        return Ok(());
    };
    let antes = lista.len();
    lista.retain(|h| !comando_do_hook(h).is_some_and(eh_nosso_de_inicio_antigravity));
    if lista.len() == antes {
        return Ok(());
    }
    if lista.is_empty() {
        entrada.shift_remove(EVENTO_INICIO);
    }
    fazer_backup(arquivo, pasta_backups)?;
    gravar_json(arquivo, &raiz, pasta_backups)
}

/// Situação do hook de início do Antigravity. Nunca falha: ausente ou inválido conta como não instalado.
pub fn situacao_hook_inicio_antigravity(arquivo: &Path, exe: &Path) -> SituacaoHookInicio {
    let mut instalado = false;
    if let Ok(Some(raiz)) = ler_json(arquivo) {
        instalado = handlers_de_inicio_antigravity(&raiz)
            .iter()
            .any(|c| eh_nosso_de_inicio_antigravity(c));
    }
    SituacaoHookInicio {
        settings: arquivo.display().to_string(),
        instalado,
        exe: exe.display().to_string(),
        exe_existe: exe.is_file(),
        scripts_antigos: false,
    }
}

// ---------------------------------------------------------------------------------------------
// Hooks do Grok Build, Janela de Agentes (`~/.cursor/hooks.json`)
// ---------------------------------------------------------------------------------------------
//
// Formato conferido no código do Grok Build 3.32.25 instalado (fork do Cursor): `{"version": 1,
// "hooks": {"<evento>": [{"command": "...", "matcher"?: "...", "timeout"?: s}]}}`, eventos em
// camelCase, entrada JSON com `hook_event_name`, `conversation_id`, `cursor_version`,
// `workspace_roots` e `transcript_path`, e resposta com `additional_context`.

/// Eventos do Grok Build e o subcomando do hook que cada um chama, com matcher e prazo (s).
const HOOKS_GROK: [(&str, &str, Option<&str>, u64); 6] = [
    ("sessionStart", "inicio", None, 20),
    ("preToolUse", "pretool", Some("Shell|Grep|Glob"), 5),
    ("postToolUseFailure", "falha", None, 5),
    ("beforeSubmitPrompt", "configuracao", None, 5),
    ("stop", "log", None, 10),
    ("sessionEnd", "log", None, 10),
];

/// Arquivo de hooks do usuário na Janela de Agentes do Grok Build.
pub fn caminho_hooks_grok(pasta_pessoal: &Path) -> PathBuf {
    pasta_pessoal.join(".cursor").join("hooks.json")
}

/// Comando do hook do app para o Grok (`"<exe>" grok <subcomando>`).
fn eh_nosso_do_grok(comando: &str) -> bool {
    eh_nosso(comando) && comando.contains(" grok ")
}

/// Lista de um evento no `hooks` do Grok, criada se faltar.
fn lista_do_evento_grok<'a>(
    hooks: &'a mut Map<String, Value>,
    evento: &str,
    arquivo: &Path,
) -> Resultado<&'a mut Vec<Value>> {
    hooks
        .entry(evento)
        .or_insert_with(|| Value::Array(Vec::new()))
        .as_array_mut()
        .ok_or_else(|| erro_agente(arquivo, format!("hooks.{evento} não é uma lista")))
}

/// Instala os hooks do app no `~/.cursor/hooks.json`: início de sessão, dicas antes das buscas,
/// aviso de falha das tools do app, configuração inicial e log. Troca só as entradas do app e
/// preserva as dos outros. Backup antes, gravação atômica e releitura de conferência.
pub fn instalar_hooks_grok(arquivo: &Path, exe: &Path, pasta_backups: &Path) -> Resultado<()> {
    let mut raiz = ler_json(arquivo)?.unwrap_or_else(|| json!({}));
    let Some(topo) = raiz.as_object_mut() else {
        return Err(erro_agente(arquivo, "o conteúdo não é um objeto JSON"));
    };
    topo.entry("version").or_insert_with(|| json!(1));
    let exe_texto = exe.display().to_string();
    {
        let hooks = topo
            .entry("hooks")
            .or_insert_with(|| Value::Object(Map::new()))
            .as_object_mut()
            .ok_or_else(|| erro_agente(arquivo, "\"hooks\" não é um objeto"))?;
        for (evento, _, _, _) in HOOKS_GROK {
            lista_do_evento_grok(hooks, evento, arquivo)?
                .retain(|h| !comando_do_hook(h).is_some_and(eh_nosso_do_grok));
        }
        for (evento, subcomando, matcher, prazo) in HOOKS_GROK {
            // O Grok Build roda o `command` dentro do PowerShell 5.1 no Windows (`... | & {
            // $input | <command> }`, capturado em 02/12/2026): sem o `&`, um caminho entre aspas
            // seguido de argumentos é erro de sintaxe.
            let mut entrada = json!({
                "command": format!("& \"{exe_texto}\" grok {subcomando}"),
                "timeout": prazo,
            });
            if let (Some(m), Some(obj)) = (matcher, entrada.as_object_mut()) {
                obj.insert("matcher".to_string(), json!(m));
            }
            lista_do_evento_grok(hooks, evento, arquivo)?.push(entrada);
        }
    }
    if let Some(pasta) = arquivo.parent() {
        fs::create_dir_all(pasta).map_err(ErroNucleo::arquivo(pasta))?;
    }
    fazer_backup(arquivo, pasta_backups)?;
    gravar_json(arquivo, &raiz, pasta_backups)
}

/// Remove só as entradas do app do `~/.cursor/hooks.json` (eventos que ficam vazios saem).
pub fn remover_hooks_grok(arquivo: &Path, pasta_backups: &Path) -> Resultado<()> {
    let Some(mut raiz) = ler_json(arquivo)? else {
        return Ok(());
    };
    let Some(hooks) = raiz.get_mut("hooks").and_then(Value::as_object_mut) else {
        return Ok(());
    };
    let mut mudou = false;
    for (evento, _, _, _) in HOOKS_GROK {
        let Some(lista) = hooks.get_mut(evento).and_then(Value::as_array_mut) else {
            continue;
        };
        let antes = lista.len();
        lista.retain(|h| !comando_do_hook(h).is_some_and(eh_nosso_do_grok));
        if lista.len() != antes {
            mudou = true;
            if lista.is_empty() {
                hooks.shift_remove(evento);
            }
        }
    }
    if !mudou {
        return Ok(());
    }
    fazer_backup(arquivo, pasta_backups)?;
    gravar_json(arquivo, &raiz, pasta_backups)
}

/// Situação dos hooks do Grok. Instalado só com todos os eventos do app presentes. Nunca falha.
pub fn situacao_hooks_grok(arquivo: &Path, exe: &Path) -> SituacaoHook {
    let mut instalado = false;
    if let Ok(Some(raiz)) = ler_json(arquivo) {
        instalado = HOOKS_GROK.iter().all(|(evento, subcomando, _, _)| {
            raiz.get("hooks")
                .and_then(|h| h.get(*evento))
                .and_then(Value::as_array)
                .is_some_and(|lista| {
                    lista
                        .iter()
                        .filter_map(comando_do_hook)
                        .any(|c| eh_nosso_do_grok(c) && c.ends_with(&format!(" grok {subcomando}")))
                })
        });
    }
    SituacaoHook {
        settings: arquivo.display().to_string(),
        instalado,
        exe: exe.display().to_string(),
        exe_existe: exe.is_file(),
        nucleo_antigo: false,
    }
}

// ---------------------------------------------------------------------------------------------
// Registro do MCP
// ---------------------------------------------------------------------------------------------

/// Para onde uma entrada do MCP aponta.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum AlvoMcp {
    App,
    Obsidian,
    Outro,
}

/// Uma entrada de servidor MCP (só as que têm URL).
#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
pub struct EntradaMcp {
    pub nome: String,
    pub url: String,
    pub aponta_para: AlvoMcp,
}

fn url_do_servico(porta: u16) -> String {
    format!("http://127.0.0.1:{porta}/mcp")
}

/// Compara a URL com as do app e do plugin, sem diferenciar maiúsculas nem a barra final.
fn alvo_da_url(url: &str, porta_app: u16, porta_plugin: u16) -> AlvoMcp {
    let normalizada = url.trim().trim_end_matches('/').to_lowercase();
    let confere = |porta: u16| {
        normalizada == format!("http://127.0.0.1:{porta}/mcp")
            || normalizada == format!("http://localhost:{porta}/mcp")
    };
    if confere(porta_app) {
        AlvoMcp::App
    } else if confere(porta_plugin) {
        AlvoMcp::Obsidian
    } else {
        AlvoMcp::Outro
    }
}

/// Mapa mcpServers do JSON, se existir.
fn servidores(raiz: &Value) -> Option<&Map<String, Value>> {
    raiz.get("mcpServers").and_then(Value::as_object)
}

/// Lista as entradas com URL do arquivo do agente. Arquivo ausente: lista vazia.
pub fn listar_entradas(
    tipo: TipoAgente,
    arquivo: &Path,
    porta_app: u16,
    porta_plugin: u16,
) -> Resultado<Vec<EntradaMcp>> {
    let Some(raiz) = ler_json(arquivo)? else {
        return Ok(Vec::new());
    };
    Ok(entradas_do_json(&raiz, tipo, porta_app, porta_plugin))
}

// ---------------------------------------------------------------------------------------------
// Registro do MCP no Grok Build (TOML)
// ---------------------------------------------------------------------------------------------

/// Nome da entrada que o app cria em `[mcp_servers]` do Grok Build.
pub const NOME_ENTRADA_GROK: &str = "ai-ecosystem";

/// Lê um TOML preservando comentários e formatação. Ausente: None. Inválido: erro, sem tocar no arquivo.
pub(crate) fn ler_toml(caminho: &Path) -> Resultado<Option<toml_edit::DocumentMut>> {
    let bytes = match fs::read(caminho) {
        Ok(bytes) => bytes,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(None),
        Err(e) => return Err(erro_agente(caminho, format!("não consegui ler: {e}"))),
    };
    let texto = String::from_utf8(bytes)
        .map_err(|_| erro_agente(caminho, "o arquivo não está em UTF-8"))?;
    let texto = texto.strip_prefix('\u{feff}').unwrap_or(&texto);
    texto
        .parse::<toml_edit::DocumentMut>()
        .map(Some)
        .map_err(|e| erro_agente(caminho, format!("o TOML é inválido ({e})")))
}

fn entradas_do_toml(
    doc: &toml_edit::DocumentMut,
    porta_app: u16,
    porta_plugin: u16,
) -> Vec<EntradaMcp> {
    let Some(mapa) = doc.get("mcp_servers").and_then(|i| i.as_table_like()) else {
        return Vec::new();
    };
    mapa.iter()
        .filter_map(|(nome, entrada)| {
            let url = entrada.as_table_like()?.get("url")?.as_str()?;
            Some(EntradaMcp {
                nome: nome.to_string(),
                url: url.to_string(),
                aponta_para: alvo_da_url(url, porta_app, porta_plugin),
            })
        })
        .collect()
}

/// Grava o TOML de forma atômica, relê e confere o texto. Se não bater, restaura o backup.
fn gravar_toml(
    caminho: &Path,
    doc: &toml_edit::DocumentMut,
    pasta_backups: &Path,
) -> Resultado<()> {
    if let Some(pasta) = caminho.parent() {
        fs::create_dir_all(pasta).map_err(ErroNucleo::arquivo(pasta))?;
    }
    let texto = doc.to_string();
    gravar_atomico(caminho, texto.as_bytes())?;
    let conferiu = matches!(fs::read_to_string(caminho), Ok(lido) if lido == texto);
    if conferiu {
        return Ok(());
    }
    match backups_do_arquivo(caminho, pasta_backups).last() {
        Some(backup) => {
            let _ = fs::copy(backup, caminho);
        }
        None => {
            let _ = fs::remove_file(caminho);
        }
    }
    Err(erro_agente(
        caminho,
        "a conferência depois de gravar falhou; o arquivo anterior foi restaurado",
    ))
}

/// Registra o servidor do app no Grok Build. Atualiza as entradas que já apontam para o app ou
/// para o Obsidian; sem nenhuma, cria `[mcp_servers.ai-ecosystem]`. Devolve os nomes gravados.
pub fn registrar_grok(
    arquivo: &Path,
    porta_app: u16,
    porta_plugin: u16,
    token_app: &str,
    pasta_backups: &Path,
) -> Resultado<Vec<String>> {
    use toml_edit::{value, DocumentMut, InlineTable, Item, Table, Value as ValorToml};

    let mut doc: DocumentMut = ler_toml(arquivo)?.unwrap_or_default();
    let mut nomes: Vec<String> = entradas_do_toml(&doc, porta_app, porta_plugin)
        .into_iter()
        .filter(|e| matches!(e.aponta_para, AlvoMcp::App | AlvoMcp::Obsidian))
        .map(|e| e.nome)
        .collect();
    if nomes.is_empty() {
        nomes.push(NOME_ENTRADA_GROK.to_string());
    }
    let url = url_do_servico(porta_app);
    let cabecalho = format!("Bearer {token_app}");

    if doc.get("mcp_servers").is_none() {
        let mut tabela = Table::new();
        tabela.set_implicit(true);
        doc.insert("mcp_servers", Item::Table(tabela));
    }
    let servidores = doc
        .get_mut("mcp_servers")
        .and_then(Item::as_table_like_mut)
        .ok_or_else(|| erro_agente(arquivo, "\"mcp_servers\" não é uma tabela"))?;
    for nome in &nomes {
        let mut headers = InlineTable::new();
        headers.insert("Authorization", ValorToml::from(cabecalho.clone()));
        match servidores.get_mut(nome).and_then(Item::as_table_like_mut) {
            Some(entrada) => {
                entrada.insert("url", value(url.clone()));
                entrada.insert("headers", Item::Value(ValorToml::InlineTable(headers)));
            }
            None => {
                let mut entrada = Table::new();
                entrada.insert("url", value(url.clone()));
                entrada.insert("headers", Item::Value(ValorToml::InlineTable(headers)));
                servidores.insert(nome, Item::Table(entrada));
            }
        }
    }
    fazer_backup(arquivo, pasta_backups)?;
    gravar_toml(arquivo, &doc, pasta_backups)?;
    Ok(nomes)
}

/// Tira do Grok Build as entradas que apontam para o app. Nenhuma: NadaParaTrocar.
pub fn remover_registro_grok(
    arquivo: &Path,
    porta_app: u16,
    porta_plugin: u16,
    pasta_backups: &Path,
) -> Resultado<Vec<String>> {
    let mut doc =
        ler_toml(arquivo)?.ok_or_else(|| ErroNucleo::NadaParaTrocar(arquivo.to_path_buf()))?;
    let nomes: Vec<String> = entradas_do_toml(&doc, porta_app, porta_plugin)
        .into_iter()
        .filter(|e| e.aponta_para == AlvoMcp::App)
        .map(|e| e.nome)
        .collect();
    if nomes.is_empty() {
        return Err(ErroNucleo::NadaParaTrocar(arquivo.to_path_buf()));
    }
    if let Some(servidores) = doc
        .get_mut("mcp_servers")
        .and_then(toml_edit::Item::as_table_like_mut)
    {
        for nome in &nomes {
            servidores.remove(nome);
        }
    }
    fazer_backup(arquivo, pasta_backups)?;
    gravar_toml(arquivo, &doc, pasta_backups)?;
    Ok(nomes)
}

// ---------------------------------------------------------------------------------------------
// Registro do MCP no Grok Build, Janela de Agentes (`~/.cursor/mcp.json`)
// ---------------------------------------------------------------------------------------------

/// Registra o servidor do app no `mcp.json` da Janela de Agentes do Grok Build (`~/.cursor/mcp.json`).
/// Ver `registrar_json`.
pub fn registrar_cursor(
    arquivo: &Path,
    porta_app: u16,
    porta_plugin: u16,
    token_app: &str,
    pasta_backups: &Path,
) -> Resultado<Vec<String>> {
    registrar_json(
        TipoAgente::GrokBuild,
        arquivo,
        porta_app,
        porta_plugin,
        token_app,
        pasta_backups,
    )
}

/// Registra o servidor do app no arquivo JSON do agente (`mcpServers`). Atualiza as entradas que já
/// apontam para o app ou para o Obsidian; sem nenhuma, cria `ai-ecosystem`, com a chave de URL do
/// agente e o cabeçalho `Authorization` (e `type: "http"` no Claude Code). Arquivo ausente: cria um
/// JSON mínimo; existente: guarda backup antes e preserva as outras entradas e chaves.
pub fn registrar_json(
    tipo: TipoAgente,
    arquivo: &Path,
    porta_app: u16,
    porta_plugin: u16,
    token_app: &str,
    pasta_backups: &Path,
) -> Resultado<Vec<String>> {
    let mut raiz = ler_json(arquivo)?.unwrap_or_else(|| json!({}));
    if !raiz.is_object() {
        return Err(erro_agente(arquivo, "o conteúdo não é um objeto JSON"));
    }
    let mut nomes: Vec<String> = entradas_do_json(&raiz, tipo, porta_app, porta_plugin)
        .into_iter()
        .filter(|e| matches!(e.aponta_para, AlvoMcp::App | AlvoMcp::Obsidian))
        .map(|e| e.nome)
        .collect();
    let criar = nomes.is_empty();
    if criar {
        nomes.push(NOME_ENTRADA_GROK.to_string());
    }
    {
        let objeto = raiz
            .as_object_mut()
            .ok_or_else(|| erro_agente(arquivo, "o conteúdo não é um objeto JSON"))?;
        let mapa = objeto
            .entry("mcpServers")
            .or_insert_with(|| Value::Object(Map::new()))
            .as_object_mut()
            .ok_or_else(|| erro_agente(arquivo, "\"mcpServers\" não é um objeto"))?;
        if criar {
            let nova = match tipo {
                // O Claude Code exige o tipo de transporte explícito para servidores por URL.
                TipoAgente::ClaudeCode => json!({ "type": "http" }),
                TipoAgente::Antigravity | TipoAgente::GrokBuild => json!({}),
            };
            mapa.insert(NOME_ENTRADA_GROK.to_string(), nova);
        }
    }
    let url = url_do_servico(porta_app);
    aplicar_troca(&mut raiz, tipo, &nomes, &url, &|_| token_app.to_string());
    if let Some(pasta) = arquivo.parent() {
        fs::create_dir_all(pasta).map_err(ErroNucleo::arquivo(pasta))?;
    }
    fazer_backup(arquivo, pasta_backups)?;
    gravar_json(arquivo, &raiz, pasta_backups)?;
    Ok(nomes)
}

/// Tira do `mcp.json` da Janela de Agentes as entradas que apontam para o app. Ver
/// `remover_registro_json`.
pub fn remover_registro_cursor(
    arquivo: &Path,
    porta_app: u16,
    porta_plugin: u16,
    pasta_backups: &Path,
) -> Resultado<Vec<String>> {
    remover_registro_json(
        TipoAgente::GrokBuild,
        arquivo,
        porta_app,
        porta_plugin,
        pasta_backups,
    )
}

/// Tira do arquivo JSON do agente as entradas que apontam para o app. Nenhuma: NadaParaTrocar. As
/// outras entradas ficam como estão.
pub fn remover_registro_json(
    tipo: TipoAgente,
    arquivo: &Path,
    porta_app: u16,
    porta_plugin: u16,
    pasta_backups: &Path,
) -> Resultado<Vec<String>> {
    let (mut raiz, nomes) =
        carregar_para_troca(tipo, arquivo, porta_app, porta_plugin, &[AlvoMcp::App])?;
    if let Some(mapa) = raiz.get_mut("mcpServers").and_then(Value::as_object_mut) {
        for nome in &nomes {
            mapa.shift_remove(nome);
        }
    }
    fazer_backup(arquivo, pasta_backups)?;
    gravar_json(arquivo, &raiz, pasta_backups)?;
    Ok(nomes)
}

fn entradas_do_json(
    raiz: &Value,
    tipo: TipoAgente,
    porta_app: u16,
    porta_plugin: u16,
) -> Vec<EntradaMcp> {
    let Some(mapa) = servidores(raiz) else {
        return Vec::new();
    };
    mapa.iter()
        .filter_map(|(nome, entrada)| {
            let url = entrada.get(tipo.chave_url())?.as_str()?;
            Some(EntradaMcp {
                nome: nome.clone(),
                url: url.to_string(),
                aponta_para: alvo_da_url(url, porta_app, porta_plugin),
            })
        })
        .collect()
}

/// Chave do cabeçalho de autorização dentro de "headers", sem diferenciar maiúsculas.
fn chave_autorizacao(headers: &Map<String, Value>) -> Option<String> {
    headers
        .keys()
        .find(|k| k.eq_ignore_ascii_case("authorization"))
        .cloned()
}

/// Token de um "Bearer <token>".
fn token_do_cabecalho(valor: &str) -> Option<&str> {
    let valor = valor.trim();
    let (esquema, token) = valor.split_once(' ')?;
    if esquema.eq_ignore_ascii_case("bearer") && !token.trim().is_empty() {
        Some(token.trim())
    } else {
        None
    }
}

/// Tokens do plugin nas entradas que apontam para o Obsidian: nome da entrada para token.
pub fn ler_tokens_plugin(
    tipo: TipoAgente,
    arquivo: &Path,
    porta_plugin: u16,
) -> Resultado<BTreeMap<String, String>> {
    let mut tokens = BTreeMap::new();
    let Some(raiz) = ler_json(arquivo)? else {
        return Ok(tokens);
    };
    let Some(mapa) = servidores(&raiz) else {
        return Ok(tokens);
    };
    for (nome, entrada) in mapa {
        let Some(url) = entrada.get(tipo.chave_url()).and_then(Value::as_str) else {
            continue;
        };
        // A porta do app não entra na comparação: só interessa o que já aponta para o plugin.
        if alvo_da_url(url, 0, porta_plugin) != AlvoMcp::Obsidian {
            continue;
        }
        let Some(headers) = entrada.get("headers").and_then(Value::as_object) else {
            continue;
        };
        let Some(chave) = chave_autorizacao(headers) else {
            continue;
        };
        if let Some(token) = headers[&chave].as_str().and_then(token_do_cabecalho) {
            tokens.insert(nome.clone(), token.to_string());
        }
    }
    Ok(tokens)
}

/// Lê o arquivo e separa as entradas que apontam para um dos alvos. Nenhuma: NadaParaTrocar.
fn carregar_para_troca(
    tipo: TipoAgente,
    arquivo: &Path,
    porta_app: u16,
    porta_plugin: u16,
    alvos: &[AlvoMcp],
) -> Resultado<(Value, Vec<String>)> {
    let raiz =
        ler_json(arquivo)?.ok_or_else(|| ErroNucleo::NadaParaTrocar(arquivo.to_path_buf()))?;
    let nomes: Vec<String> = entradas_do_json(&raiz, tipo, porta_app, porta_plugin)
        .into_iter()
        .filter(|e| alvos.contains(&e.aponta_para))
        .map(|e| e.nome)
        .collect();
    if nomes.is_empty() {
        return Err(ErroNucleo::NadaParaTrocar(arquivo.to_path_buf()));
    }
    Ok((raiz, nomes))
}

/// Troca a URL e o token das entradas indicadas.
fn aplicar_troca(
    raiz: &mut Value,
    tipo: TipoAgente,
    nomes: &[String],
    url: &str,
    token_de: &dyn Fn(&str) -> String,
) {
    let Some(mapa) = raiz.get_mut("mcpServers").and_then(Value::as_object_mut) else {
        return;
    };
    for nome in nomes {
        let Some(entrada) = mapa.get_mut(nome).and_then(Value::as_object_mut) else {
            continue;
        };
        entrada.insert(tipo.chave_url().to_string(), Value::String(url.to_string()));
        let headers = entrada
            .entry("headers")
            .or_insert_with(|| Value::Object(Map::new()));
        if !headers.is_object() {
            *headers = Value::Object(Map::new());
        }
        if let Some(headers) = headers.as_object_mut() {
            let chave = chave_autorizacao(headers).unwrap_or_else(|| "Authorization".to_string());
            headers.insert(chave, Value::String(format!("Bearer {}", token_de(nome))));
        }
    }
}

/// Conecta o agente ao app com o token do app: atualiza as entradas que estão no Obsidian (ou já no
/// app) e, sem nenhuma, cria a entrada `ai-ecosystem` do zero (e o arquivo, se não existir).
pub fn apontar_para_app(
    tipo: TipoAgente,
    arquivo: &Path,
    porta_app: u16,
    porta_plugin: u16,
    token_app: &str,
    pasta_backups: &Path,
) -> Resultado<Vec<String>> {
    registrar_json(
        tipo,
        arquivo,
        porta_app,
        porta_plugin,
        token_app,
        pasta_backups,
    )
}

/// Remove do arquivo do agente as entradas que apontam para o app.
/// Não devolve o registro ao plugin do Obsidian.
pub fn apontar_para_obsidian(
    tipo: TipoAgente,
    arquivo: &Path,
    porta_app: u16,
    porta_plugin: u16,
    tokens: &BTreeMap<String, String>,
    pasta_backups: &Path,
) -> Resultado<Vec<String>> {
    let _ = tokens;
    remover_registro_json(tipo, arquivo, porta_app, porta_plugin, pasta_backups)
}

/// Nome da entrada do Claude Code que aponta para o app; senão a que aponta para o Obsidian.
pub fn nome_servidor_claude(
    pasta_pessoal: &Path,
    porta_app: u16,
    porta_plugin: u16,
) -> Option<String> {
    let arquivo = caminho_config(TipoAgente::ClaudeCode, pasta_pessoal);
    let entradas =
        listar_entradas(TipoAgente::ClaudeCode, &arquivo, porta_app, porta_plugin).ok()?;
    let escolhida = entradas
        .iter()
        .find(|e| e.aponta_para == AlvoMcp::App)
        .or_else(|| entradas.iter().find(|e| e.aponta_para == AlvoMcp::Obsidian))?;
    Some(escolhida.nome.clone())
}

// ---------------------------------------------------------------------------------------------
// Saúde
// ---------------------------------------------------------------------------------------------

/// Situação da integração de um agente, para a interface.
#[derive(Debug, Clone, Serialize)]
pub struct SaudeAgente {
    pub agente: TipoAgente,
    pub nome: String,
    pub config: String,
    pub config_existe: bool,
    pub entradas: Vec<EntradaMcp>,
    pub hook: Option<SituacaoHook>,
    pub cliente: Option<ClienteResumo>,
    pub erro: Option<String>,
}

#[cfg(test)]
mod testes {
    use super::*;

    #[test]
    fn grok_janela_registra_em_mcp_json_preserva_o_resto_e_remove() {
        let pasta = tempfile::tempdir().unwrap();
        let arquivo = caminho_config(TipoAgente::GrokBuild, pasta.path());
        assert!(arquivo.ends_with(Path::new(".cursor").join("mcp.json")));
        let backups = pasta.path().join("backups");
        fs::create_dir_all(arquivo.parent().unwrap()).unwrap();
        fs::write(
            &arquivo,
            r#"{"mcpServers":{"outro":{"command":"npx","args":["x"]}},"extra":1}"#,
        )
        .unwrap();

        let nomes = apontar_para_app(
            TipoAgente::GrokBuild,
            &arquivo,
            28457,
            27150,
            "tok123",
            &backups,
        )
        .unwrap();
        assert_eq!(nomes, vec![NOME_ENTRADA_GROK.to_string()]);
        let raiz = ler_json(&arquivo).unwrap().unwrap();
        assert_eq!(raiz["extra"], 1);
        assert_eq!(raiz["mcpServers"]["outro"]["command"], "npx");
        let nossa = &raiz["mcpServers"][NOME_ENTRADA_GROK];
        assert_eq!(nossa["url"], "http://127.0.0.1:28457/mcp");
        assert_eq!(nossa["headers"]["Authorization"], "Bearer tok123");
        let entradas = listar_entradas(TipoAgente::GrokBuild, &arquivo, 28457, 27150).unwrap();
        assert!(entradas
            .iter()
            .any(|e| e.nome == NOME_ENTRADA_GROK && e.aponta_para == AlvoMcp::App));

        // Repetir troca só o token, sem duplicar a entrada.
        registrar_cursor(&arquivo, 28457, 27150, "tok456", &backups).unwrap();
        let raiz = ler_json(&arquivo).unwrap().unwrap();
        assert_eq!(raiz["mcpServers"].as_object().unwrap().len(), 2);
        assert_eq!(
            raiz["mcpServers"][NOME_ENTRADA_GROK]["headers"]["Authorization"],
            "Bearer tok456"
        );

        let tirados = apontar_para_obsidian(
            TipoAgente::GrokBuild,
            &arquivo,
            28457,
            27150,
            &BTreeMap::new(),
            &backups,
        )
        .unwrap();
        assert_eq!(tirados, vec![NOME_ENTRADA_GROK.to_string()]);
        let raiz = ler_json(&arquivo).unwrap().unwrap();
        assert!(raiz["mcpServers"].get(NOME_ENTRADA_GROK).is_none());
        assert_eq!(raiz["mcpServers"]["outro"]["command"], "npx");
        assert!(matches!(
            remover_registro_cursor(&arquivo, 28457, 27150, &backups),
            Err(ErroNucleo::NadaParaTrocar(_))
        ));
    }

    #[test]
    fn grok_hooks_instala_preserva_alheios_e_remove() {
        let pasta = tempfile::tempdir().unwrap();
        let arquivo = caminho_hooks_grok(pasta.path());
        let backups = pasta.path().join("backups");
        let exe = pasta.path().join(NOME_EXE_HOOK);
        fs::create_dir_all(arquivo.parent().unwrap()).unwrap();
        fs::write(
            &arquivo,
            r#"{"version":1,"hooks":{"stop":[{"command":"outro.exe"}],"afterFileEdit":[{"command":"fmt"}]}}"#,
        )
        .unwrap();
        assert!(!situacao_hooks_grok(&arquivo, &exe).instalado);

        instalar_hooks_grok(&arquivo, &exe, &backups).unwrap();
        // Repetir não duplica.
        instalar_hooks_grok(&arquivo, &exe, &backups).unwrap();
        assert!(situacao_hooks_grok(&arquivo, &exe).instalado);
        let raiz = ler_json(&arquivo).unwrap().unwrap();
        assert_eq!(raiz["version"], 1);
        assert_eq!(raiz["hooks"]["afterFileEdit"][0]["command"], "fmt");
        let stop = raiz["hooks"]["stop"].as_array().unwrap();
        assert_eq!(stop.len(), 2);
        assert_eq!(stop[0]["command"], "outro.exe");
        assert!(stop[1]["command"].as_str().unwrap().ends_with(" grok log"));
        let pre = &raiz["hooks"]["preToolUse"][0];
        assert_eq!(pre["matcher"], "Shell|Grep|Glob");
        assert!(pre["command"]
            .as_str()
            .unwrap()
            .starts_with(&format!("& \"{}\"", exe.display())));
        assert_eq!(raiz["hooks"]["sessionEnd"][0]["timeout"], 10);

        remover_hooks_grok(&arquivo, &backups).unwrap();
        let raiz = ler_json(&arquivo).unwrap().unwrap();
        assert_eq!(raiz["hooks"]["stop"].as_array().unwrap().len(), 1);
        assert!(raiz["hooks"].get("preToolUse").is_none());
        assert_eq!(raiz["hooks"]["afterFileEdit"][0]["command"], "fmt");
        assert!(!situacao_hooks_grok(&arquivo, &exe).instalado);
    }

    #[test]
    fn grok_janela_cria_o_arquivo_e_recusa_json_que_nao_e_objeto() {
        let pasta = tempfile::tempdir().unwrap();
        let arquivo = caminho_config(TipoAgente::GrokBuild, pasta.path());
        let backups = pasta.path().join("backups");
        registrar_cursor(&arquivo, 28457, 27150, "tok", &backups).unwrap();
        assert!(arquivo.is_file());
        fs::write(&arquivo, "[1]").unwrap();
        assert!(registrar_cursor(&arquivo, 28457, 27150, "tok", &backups).is_err());
        assert_eq!(fs::read_to_string(&arquivo).unwrap(), "[1]");
    }

    #[test]
    fn grok_registra_preserva_o_resto_e_remove() {
        let pasta = tempfile::tempdir().unwrap();
        let arquivo = pasta.path().join(".grok").join("config.toml");
        let backups = pasta.path().join("backups");
        fs::create_dir_all(arquivo.parent().unwrap()).unwrap();
        fs::write(
            &arquivo,
            "# meu comentário\nmodel = \"grok-4\"\n\n[mcp_servers.outro]\nurl = \"https://x.example/mcp\"\n",
        )
        .unwrap();

        let nomes = registrar_grok(&arquivo, 28457, 27150, "tok123", &backups).unwrap();
        assert_eq!(nomes, vec![NOME_ENTRADA_GROK.to_string()]);
        let texto = fs::read_to_string(&arquivo).unwrap();
        assert!(texto.contains("# meu comentário") && texto.contains("model = \"grok-4\""));
        assert!(texto.contains("[mcp_servers.outro]"));
        assert!(texto.contains("[mcp_servers.ai-ecosystem]"));
        let doc = ler_toml(&arquivo).unwrap().unwrap();
        let entradas = entradas_do_toml(&doc, 28457, 27150);
        let nossa = entradas
            .iter()
            .find(|e| e.nome == NOME_ENTRADA_GROK)
            .unwrap();
        assert_eq!(nossa.url, "http://127.0.0.1:28457/mcp");
        assert_eq!(nossa.aponta_para, AlvoMcp::App);

        // Repetir não duplica nem troca o nome.
        registrar_grok(&arquivo, 28457, 27150, "tok456", &backups).unwrap();
        let texto = fs::read_to_string(&arquivo).unwrap();
        assert_eq!(texto.matches("[mcp_servers.ai-ecosystem]").count(), 1);
        assert!(texto.contains("tok456") && !texto.contains("tok123"));

        let tirados = remover_registro_grok(&arquivo, 28457, 27150, &backups).unwrap();
        assert_eq!(tirados, vec![NOME_ENTRADA_GROK.to_string()]);
        let texto = fs::read_to_string(&arquivo).unwrap();
        assert!(!texto.contains("ai-ecosystem") && texto.contains("[mcp_servers.outro]"));
        assert!(matches!(
            remover_registro_grok(&arquivo, 28457, 27150, &backups),
            Err(ErroNucleo::NadaParaTrocar(_))
        ));
    }

    #[test]
    fn alvo_da_url_ignora_maiusculas_e_barra_final() {
        assert_eq!(
            alvo_da_url("HTTP://127.0.0.1:28457/MCP/", 28457, 27150),
            AlvoMcp::App
        );
        assert_eq!(
            alvo_da_url("http://localhost:27150/mcp", 28457, 27150),
            AlvoMcp::Obsidian
        );
        assert_eq!(
            alvo_da_url("http://127.0.0.1:9999/mcp", 28457, 27150),
            AlvoMcp::Outro
        );
    }

    #[test]
    fn ids_dos_agentes_vao_e_voltam() {
        for tipo in TipoAgente::TODOS {
            assert_eq!(TipoAgente::de_id(tipo.id()), Some(tipo));
        }
        assert_eq!(TipoAgente::de_id("outro"), None);
    }

    fn cenario_logs() -> (tempfile::TempDir, PathBuf, PathBuf, PathBuf) {
        let pasta = tempfile::tempdir().unwrap();
        let settings = caminho_settings_pessoal(pasta.path());
        let exe = pasta.path().join(NOME_EXE_HOOK);
        fs::write(&exe, b"exe").unwrap();
        let backups = pasta.path().join("backups");
        (pasta, settings, exe, backups)
    }

    fn gravar_settings_teste(settings: &Path, valor: &Value) {
        fs::create_dir_all(settings.parent().unwrap()).unwrap();
        fs::write(settings, serde_json::to_string_pretty(valor).unwrap()).unwrap();
    }

    fn ler_settings_teste(settings: &Path) -> Value {
        serde_json::from_str(&fs::read_to_string(settings).unwrap()).unwrap()
    }

    #[test]
    fn instala_hooks_de_logs_mantendo_alheios() {
        let (_pasta, settings, exe, backups) = cenario_logs();
        let inicial = json!({
            "model": "sonnet",
            "hooks": {
                "PreToolUse": [{
                    "matcher": "Grep|Glob|Bash|PowerShell",
                    "hooks": [{ "type": "command", "command": format!("\"{}\" claude pretool", exe.display()), "timeout": 5 }]
                }],
                "Stop": [{
                    "hooks": [{ "type": "command", "command": "python outro.py", "timeout": 10 }]
                }]
            }
        });
        gravar_settings_teste(&settings, &inicial);

        instalar_hooks_logs_claude(&settings, &exe, &backups).unwrap();

        let depois = ler_settings_teste(&settings);
        assert_eq!(depois["model"], "sonnet");
        assert_eq!(
            depois["hooks"]["PreToolUse"],
            inicial["hooks"]["PreToolUse"]
        );
        let stop = depois["hooks"]["Stop"].as_array().unwrap();
        assert_eq!(stop.len(), 2);
        assert_eq!(stop[0]["hooks"][0]["command"], "python outro.py");
        assert!(stop[1].get("matcher").is_none());
        assert_eq!(
            stop[1]["hooks"][0],
            json!({
                "type": "command",
                "command": format!("\"{}\" claude log", exe.display()),
                "timeout": 10
            })
        );
        let fim = depois["hooks"]["SessionEnd"].as_array().unwrap();
        assert_eq!(fim.len(), 1);
        assert!(fim[0].get("matcher").is_none());
        assert_eq!(
            fim[0]["hooks"][0],
            json!({
                "type": "command",
                "command": format!("\"{}\" claude log", exe.display()),
                "timeout": 10
            })
        );
    }

    #[test]
    fn instala_e_idempotente() {
        let (_pasta, settings, exe, backups) = cenario_logs();
        gravar_settings_teste(
            &settings,
            &json!({
                "hooks": {
                    "Stop": [{ "hooks": [{ "type": "command", "command": "python outro.py" }] }]
                }
            }),
        );

        instalar_hooks_logs_claude(&settings, &exe, &backups).unwrap();
        let primeira = fs::read_to_string(&settings).unwrap();
        instalar_hooks_logs_claude(&settings, &exe, &backups).unwrap();
        let segunda = fs::read_to_string(&settings).unwrap();

        assert_eq!(segunda, primeira);
        let json = ler_settings_teste(&settings);
        assert_eq!(json["hooks"]["Stop"].as_array().unwrap().len(), 2);
        assert_eq!(json["hooks"]["SessionEnd"].as_array().unwrap().len(), 1);
    }

    #[test]
    fn remove_hook_antigo_do_plugin() {
        let (_pasta, settings, exe, backups) = cenario_logs();
        let cmd_plugin =
            "node \"C:/cofre/.obsidian/plugins/ai-log-manager/hook/ai-log-manager-hook.mjs\"";
        gravar_settings_teste(
            &settings,
            &json!({
                "hooks": {
                    "Stop": [
                        { "hooks": [{ "type": "command", "command": "python outro.py" }] },
                        { "hooks": [{ "type": "command", "command": cmd_plugin, "timeout": 10 }] }
                    ],
                    "SessionEnd": [
                        { "hooks": [{ "type": "command", "command": cmd_plugin, "timeout": 10 }] }
                    ]
                }
            }),
        );
        assert!(situacao_hooks_logs_claude(&settings, &exe).plugin_antigo);

        instalar_hooks_logs_claude(&settings, &exe, &backups).unwrap();

        let texto = fs::read_to_string(&settings).unwrap();
        assert!(!texto.contains(MARCA_PLUGIN_LOG));
        let json = ler_settings_teste(&settings);
        assert_eq!(
            comandos_do_evento(&json, EVENTO_STOP),
            vec![
                "python outro.py".to_string(),
                format!("\"{}\" claude log", exe.display()),
            ]
        );
        assert_eq!(
            comandos_do_evento(&json, EVENTO_FIM_SESSAO),
            vec![format!("\"{}\" claude log", exe.display()),]
        );
        let situacao = situacao_hooks_logs_claude(&settings, &exe);
        assert!(situacao.instalado);
        assert!(!situacao.plugin_antigo);
    }

    #[test]
    fn recusa_json_invalido() {
        let (_pasta, settings, exe, backups) = cenario_logs();
        fs::create_dir_all(settings.parent().unwrap()).unwrap();
        fs::write(&settings, "{ quebrado").unwrap();

        let err_instalar = instalar_hooks_logs_claude(&settings, &exe, &backups).unwrap_err();
        assert!(matches!(err_instalar, ErroNucleo::ArquivoAgente { .. }));
        assert_eq!(fs::read_to_string(&settings).unwrap(), "{ quebrado");
        assert!(!backups.exists());

        let err_remover = remover_hooks_logs_claude(&settings, &backups).unwrap_err();
        assert!(matches!(err_remover, ErroNucleo::ArquivoAgente { .. }));
        assert_eq!(fs::read_to_string(&settings).unwrap(), "{ quebrado");
        assert!(!backups.exists());
    }

    #[test]
    fn faz_backup_ao_instalar() {
        let (_pasta, settings, exe, backups) = cenario_logs();
        let original = json!({ "model": "haiku" });
        gravar_settings_teste(&settings, &original);

        for _ in 0..7 {
            instalar_hooks_logs_claude(&settings, &exe, &backups).unwrap();
        }

        let baks: Vec<_> = fs::read_dir(&backups)
            .unwrap()
            .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
            .filter(|n| n.starts_with("settings.json.") && n.ends_with(".bak"))
            .collect();
        assert_eq!(baks.len(), 5, "{baks:?}");
    }

    #[test]
    fn remove_so_os_nossos() {
        let (_pasta, settings, exe, backups) = cenario_logs();
        let cmd_pretool = format!("\"{}\" claude pretool", exe.display());
        let cmd_falha = format!("\"{}\" claude falha", exe.display());
        gravar_settings_teste(
            &settings,
            &json!({
                "hooks": {
                    "PreToolUse": [{ "matcher": "Grep", "hooks": [{ "type": "command", "command": cmd_pretool }] }],
                    "PostToolUseFailure": [{ "matcher": "mcp__.*", "hooks": [{ "type": "command", "command": cmd_falha }] }],
                    "Stop": [
                        { "hooks": [{ "type": "command", "command": "python outro.py" }] },
                        { "hooks": [{ "type": "command", "command": cmd_pretool }] }
                    ]
                }
            }),
        );
        instalar_hooks_logs_claude(&settings, &exe, &backups).unwrap();

        remover_hooks_logs_claude(&settings, &backups).unwrap();

        let json = ler_settings_teste(&settings);
        assert!(json["hooks"].get(EVENTO_FIM_SESSAO).is_none());
        assert_eq!(
            comandos_do_evento(&json, EVENTO_STOP),
            vec!["python outro.py".to_string(), cmd_pretool.clone()]
        );
        assert_eq!(comandos_do_evento(&json, EVENTO_PRE), vec![cmd_pretool]);
        assert_eq!(comandos_do_evento(&json, EVENTO_FALHA), vec![cmd_falha]);
        assert!(!json.to_string().contains(MARCA_PLUGIN_LOG));
    }

    #[test]
    fn situacao_hooks_logs() {
        let (pasta, settings, exe, backups) = cenario_logs();
        assert_eq!(settings, pasta.path().join(".claude").join("settings.json"));

        fs::remove_file(&exe).unwrap();
        let ausente = situacao_hooks_logs_claude(&settings, &exe);
        assert_eq!(ausente.settings, settings.display().to_string());
        assert_eq!(ausente.exe, exe.display().to_string());
        assert!(!ausente.instalado);
        assert!(!ausente.exe_existe);
        assert!(!ausente.plugin_antigo);

        fs::write(&exe, b"exe").unwrap();
        gravar_settings_teste(
            &settings,
            &json!({
                "hooks": {
                    "Stop": [{ "hooks": [{ "type": "command", "command": format!("\"{}\" claude log", exe.display()) }] }],
                    "SessionEnd": [{ "hooks": [{ "type": "command", "command": "node \"C:/p/ai-log-manager-hook.mjs\"" }] }]
                }
            }),
        );
        let parcial = situacao_hooks_logs_claude(&settings, &exe);
        assert!(!parcial.instalado);
        assert!(parcial.exe_existe);
        assert!(parcial.plugin_antigo);

        instalar_hooks_logs_claude(&settings, &exe, &backups).unwrap();
        let instalado = situacao_hooks_logs_claude(&settings, &exe);
        assert!(instalado.instalado);
        assert!(instalado.exe_existe);
        assert!(!instalado.plugin_antigo);

        fs::write(&settings, "{ invalido").unwrap();
        let invalido = situacao_hooks_logs_claude(&settings, &exe);
        assert!(!invalido.instalado);
        assert!(!invalido.plugin_antigo);
    }

    // -----------------------------------------------------------------------------------------
    // Hook de início de sessão
    // -----------------------------------------------------------------------------------------

    const CMD_SKILLS: &str = "python C:/Cofre/scripts/sincronizar_skills.py --quiet";
    const CMD_PERFIL: &str = "python C:/Cofre/scripts/hook_perfil_sobre_mim.py";
    const CMD_RESUMO: &str =
        "node \"C:/Cofre/.claude/ai-ecosystem/hooks/ai-ecosystem-hook.mjs\" ai-ecosystem resumo";

    fn settings_com_scripts_antigos() -> Value {
        json!({
            "permissions": { "allow": ["Edit(**)"] },
            "hooks": {
                "SessionStart": [
                    { "hooks": [
                        { "type": "command", "command": CMD_SKILLS, "timeout": 20 },
                        { "type": "command", "command": CMD_PERFIL, "timeout": 20 }
                    ] },
                    { "hooks": [
                        { "type": "command", "command": CMD_RESUMO, "timeout": 10 }
                    ] }
                ],
                "PreToolUse": [{
                    "matcher": "Grep|Glob",
                    "hooks": [{ "type": "command", "command": "node outro.mjs", "timeout": 10 }]
                }]
            }
        })
    }

    fn comando_inicio_claude(exe: &Path) -> String {
        format!("\"{}\" claude inicio", exe.display())
    }

    #[test]
    fn instala_hook_inicio_troca_scripts_python() {
        let (_pasta, settings, exe, backups) = cenario_logs();
        gravar_settings_teste(&settings, &settings_com_scripts_antigos());
        assert!(situacao_hook_inicio_claude(&settings, &exe).scripts_antigos);

        instalar_hook_inicio_claude(&settings, &exe, &backups).unwrap();

        let texto = fs::read_to_string(&settings).unwrap();
        assert!(!texto.contains("sincronizar_skills.py"));
        assert!(!texto.contains("hook_perfil_sobre_mim.py"));
        let json = ler_settings_teste(&settings);
        assert_eq!(
            comandos_do_evento(&json, EVENTO_INICIO),
            vec![CMD_RESUMO.to_string(), comando_inicio_claude(&exe)]
        );
        let grupos = json["hooks"][EVENTO_INICIO].as_array().unwrap();
        assert_eq!(
            grupos[1]["hooks"][0],
            json!({
                "type": "command",
                "command": comando_inicio_claude(&exe),
                "timeout": 20
            })
        );
        assert!(grupos[1].get("matcher").is_none());
        let situacao = situacao_hook_inicio_claude(&settings, &exe);
        assert!(situacao.instalado);
        assert!(!situacao.scripts_antigos);
        assert!(situacao.exe_existe);
        assert_eq!(situacao.exe, exe.display().to_string());
    }

    #[test]
    fn instala_hook_inicio_preserva_resumo_e_alheios() {
        let (_pasta, settings, exe, backups) = cenario_logs();
        let inicial = settings_com_scripts_antigos();
        gravar_settings_teste(&settings, &inicial);

        instalar_hook_inicio_claude(&settings, &exe, &backups).unwrap();

        let depois = ler_settings_teste(&settings);
        assert_eq!(depois["permissions"], inicial["permissions"]);
        assert_eq!(
            depois["hooks"]["PreToolUse"],
            inicial["hooks"]["PreToolUse"]
        );
        assert_eq!(
            depois["hooks"][EVENTO_INICIO][0],
            inicial["hooks"][EVENTO_INICIO][1]
        );
        assert!(comandos_do_evento(&depois, EVENTO_INICIO).contains(&CMD_RESUMO.to_string()));
    }

    #[test]
    fn instala_hook_inicio_e_idempotente() {
        let (_pasta, settings, exe, backups) = cenario_logs();
        gravar_settings_teste(&settings, &settings_com_scripts_antigos());

        instalar_hook_inicio_claude(&settings, &exe, &backups).unwrap();
        let primeira = fs::read_to_string(&settings).unwrap();
        instalar_hook_inicio_claude(&settings, &exe, &backups).unwrap();
        let segunda = fs::read_to_string(&settings).unwrap();

        assert_eq!(segunda, primeira);
        let json = ler_settings_teste(&settings);
        assert_eq!(comandos_do_evento(&json, EVENTO_INICIO).len(), 2);
    }

    #[test]
    fn remove_hook_inicio_so_o_nosso() {
        let (_pasta, settings, exe, backups) = cenario_logs();
        let cmd_pretool = format!("\"{}\" claude pretool", exe.display());
        gravar_settings_teste(
            &settings,
            &json!({
                "hooks": {
                    "SessionStart": [
                        { "hooks": [{ "type": "command", "command": CMD_RESUMO }] },
                        { "hooks": [{ "type": "command", "command": cmd_pretool }] }
                    ],
                    "PreToolUse": [{ "matcher": "Grep", "hooks": [{ "type": "command", "command": cmd_pretool }] }]
                }
            }),
        );
        instalar_hook_inicio_claude(&settings, &exe, &backups).unwrap();

        remover_hook_inicio_claude(&settings, &backups).unwrap();

        let json = ler_settings_teste(&settings);
        assert_eq!(
            comandos_do_evento(&json, EVENTO_INICIO),
            vec![CMD_RESUMO.to_string(), cmd_pretool.clone()]
        );
        assert_eq!(comandos_do_evento(&json, EVENTO_PRE), vec![cmd_pretool]);
        assert!(!json.to_string().contains("claude inicio"));
        assert!(!json.to_string().contains("sincronizar_skills.py"));
        let situacao = situacao_hook_inicio_claude(&settings, &exe);
        assert!(!situacao.instalado);

        // Sem mais nada no SessionStart, o evento some; sem hook nosso, nada muda.
        gravar_settings_teste(&settings, &json!({ "hooks": {} }));
        instalar_hook_inicio_claude(&settings, &exe, &backups).unwrap();
        remover_hook_inicio_claude(&settings, &backups).unwrap();
        assert!(ler_settings_teste(&settings)["hooks"]
            .get(EVENTO_INICIO)
            .is_none());
        let antes = fs::read_to_string(&settings).unwrap();
        remover_hook_inicio_claude(&settings, &backups).unwrap();
        assert_eq!(fs::read_to_string(&settings).unwrap(), antes);
    }

    #[test]
    fn situacao_hook_inicio_detecta_scripts_antigos() {
        let (_pasta, settings, exe, backups) = cenario_logs();

        let ausente = situacao_hook_inicio_claude(&settings, &exe);
        assert_eq!(ausente.settings, settings.display().to_string());
        assert!(!ausente.instalado);
        assert!(!ausente.scripts_antigos);

        gravar_settings_teste(&settings, &settings_com_scripts_antigos());
        let antigos = situacao_hook_inicio_claude(&settings, &exe);
        assert!(!antigos.instalado);
        assert!(antigos.scripts_antigos);
        assert!(antigos.exe_existe);

        // Só um dos dois scripts já conta como script antigo.
        gravar_settings_teste(
            &settings,
            &json!({ "hooks": { "SessionStart": [
                { "hooks": [{ "type": "command", "command": CMD_PERFIL }] }
            ] } }),
        );
        assert!(situacao_hook_inicio_claude(&settings, &exe).scripts_antigos);

        instalar_hook_inicio_claude(&settings, &exe, &backups).unwrap();
        let nova = situacao_hook_inicio_claude(&settings, &exe);
        assert!(nova.instalado);
        assert!(!nova.scripts_antigos);

        fs::write(&settings, "{ invalido").unwrap();
        let invalida = situacao_hook_inicio_claude(&settings, &exe);
        assert!(!invalida.instalado);
        assert!(!invalida.scripts_antigos);
    }

    fn cenario_antigravity() -> (tempfile::TempDir, PathBuf, PathBuf, PathBuf) {
        let pasta = tempfile::tempdir().unwrap();
        let arquivo = caminho_hooks_antigravity(pasta.path());
        let exe = pasta.path().join(NOME_EXE_HOOK);
        fs::write(&exe, b"exe").unwrap();
        let backups = pasta.path().join("backups");
        (pasta, arquivo, exe, backups)
    }

    #[test]
    fn instala_hook_inicio_antigravity_preserva_pre_tool() {
        let (_pasta, arquivo, exe, backups) = cenario_antigravity();
        instalar_hook_antigravity(&arquivo, &exe, &backups).unwrap();
        let mut inicial = ler_settings_teste(&arquivo);
        inicial["outro-hook"] = json!({ "PreToolUse": [{ "hooks": [] }] });
        gravar_settings_teste(&arquivo, &inicial);

        instalar_hook_inicio_antigravity(&arquivo, &exe, &backups).unwrap();

        let depois = ler_settings_teste(&arquivo);
        let nosso = &depois[CHAVE_HOOK_ANTIGRAVITY];
        assert_eq!(
            nosso["PreToolUse"],
            inicial[CHAVE_HOOK_ANTIGRAVITY]["PreToolUse"]
        );
        assert_eq!(
            nosso["PreInvocation"],
            inicial[CHAVE_HOOK_ANTIGRAVITY]["PreInvocation"]
        );
        assert_eq!(
            nosso["SessionStart"],
            json!([{
                "type": "command",
                "command": format!("\"{}\" antigravity inicio", exe.display()),
                "timeout": 20
            }])
        );
        assert_eq!(depois["outro-hook"], inicial["outro-hook"]);
        assert!(situacao_hook_antigravity(&arquivo, &exe).instalado);
        let situacao = situacao_hook_inicio_antigravity(&arquivo, &exe);
        assert!(situacao.instalado);
        assert!(!situacao.scripts_antigos);

        // Idempotente.
        let primeira = fs::read_to_string(&arquivo).unwrap();
        instalar_hook_inicio_antigravity(&arquivo, &exe, &backups).unwrap();
        assert_eq!(fs::read_to_string(&arquivo).unwrap(), primeira);

        // Cria a chave e o arquivo se faltarem; recusa chave que não é objeto.
        fs::remove_file(&arquivo).unwrap();
        instalar_hook_inicio_antigravity(&arquivo, &exe, &backups).unwrap();
        assert!(situacao_hook_inicio_antigravity(&arquivo, &exe).instalado);
        gravar_settings_teste(&arquivo, &json!({ "ai-ecosystem": [1] }));
        let erro = instalar_hook_inicio_antigravity(&arquivo, &exe, &backups).unwrap_err();
        assert!(matches!(erro, ErroNucleo::ArquivoAgente { .. }));
    }

    #[test]
    fn instalar_hook_antigravity_preserva_session_start() {
        let (_pasta, arquivo, exe, backups) = cenario_antigravity();
        instalar_hook_antigravity(&arquivo, &exe, &backups).unwrap();
        instalar_hook_inicio_antigravity(&arquivo, &exe, &backups).unwrap();
        let com_inicio = ler_settings_teste(&arquivo);

        instalar_hook_antigravity(&arquivo, &exe, &backups).unwrap();

        let depois = ler_settings_teste(&arquivo);
        assert_eq!(depois, com_inicio);
        assert!(situacao_hook_antigravity(&arquivo, &exe).instalado);
        assert!(situacao_hook_inicio_antigravity(&arquivo, &exe).instalado);
    }

    #[test]
    fn remove_hook_inicio_antigravity_so_o_session_start() {
        let (_pasta, arquivo, exe, backups) = cenario_antigravity();
        instalar_hook_antigravity(&arquivo, &exe, &backups).unwrap();
        let sem_inicio = ler_settings_teste(&arquivo);
        instalar_hook_inicio_antigravity(&arquivo, &exe, &backups).unwrap();

        remover_hook_inicio_antigravity(&arquivo, &backups).unwrap();

        assert_eq!(ler_settings_teste(&arquivo), sem_inicio);
        assert!(!situacao_hook_inicio_antigravity(&arquivo, &exe).instalado);
        assert!(situacao_hook_antigravity(&arquivo, &exe).instalado);

        // Sem SessionStart nosso, nada muda; arquivo ausente também não falha.
        let antes = fs::read_to_string(&arquivo).unwrap();
        remover_hook_inicio_antigravity(&arquivo, &backups).unwrap();
        assert_eq!(fs::read_to_string(&arquivo).unwrap(), antes);
        fs::remove_file(&arquivo).unwrap();
        remover_hook_inicio_antigravity(&arquivo, &backups).unwrap();
    }
}
