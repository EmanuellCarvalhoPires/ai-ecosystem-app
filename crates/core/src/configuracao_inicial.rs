//! Configuração inicial do cofre (AIE-55): hook bloqueador do Claude Code e do Antigravity.
//!
//! Enquanto o cofre não tem o marcador de "configurado", o hook barra todo pedido até a IA
//! conduzir o questionário da skill `configurar-ai-ecosystem` (arquivo `configuracao-inicial.md`
//! ao lado do `SKILL.md`). Ao terminar, a IA roda `ai-ecosystem-hook configuracao concluir`, que
//! grava o marcador e remove os hooks. É a única exceção à regra "hooks só avisam" (ADR 0018).
//!
//! Aqui ficam os arquivos (marcador, andamento, questionário) e a instalação dos hooks; a decisão
//! de barrar ou liberar fica no binário `ai-ecosystem-hook`.

use std::fs;
use std::path::{Path, PathBuf};

use chrono::Local;
use serde::Serialize;
use serde_json::{json, Map, Value};

use crate::erros::{ErroNucleo, Resultado};
use crate::integracao::{
    comando_do_hook, comandos_do_evento, eh_nosso, erro_agente, fazer_backup, gravar_json,
    hooks_do_settings, ler_json, tirar_hooks,
};
use crate::pastas::gravar_atomico;

/// Pasta do app dentro de `<cofre>/.claude`, onde ficam o marcador e o andamento.
pub const PASTA_ESTADO: &str = "ai-ecosystem-app";
/// Marcador de cofre configurado: com ele, o hook libera tudo.
pub const ARQUIVO_MARCADOR: &str = "configurado.json";
/// Questionário iniciado: os pedidos seguintes passam (são as respostas), com o lembrete.
pub const ARQUIVO_ANDAMENTO: &str = "configuracao-em-andamento.json";
/// Skill estendida pelo questionário.
pub const NOME_SKILL: &str = "configurar-ai-ecosystem";
/// Arquivo do questionário, ao lado do `SKILL.md` da skill.
pub const ARQUIVO_QUESTIONARIO: &str = "configuracao-inicial.md";
/// Texto do questionário, embutido no app.
pub const QUESTIONARIO: &str = include_str!("../recursos/configuracao-inicial.md");
/// Chave do hook de configuração no hooks.json do Antigravity (separada da chave `ai-ecosystem`,
/// que o instalador do hook de dicas regrava inteira).
pub const CHAVE_ANTIGRAVITY: &str = "ai-ecosystem-configuracao-inicial";

/// Evento do Claude Code que recebe o prompt antes de a IA ver.
const EVENTO_PROMPT: &str = "UserPromptSubmit";
/// Evento do Antigravity que roda antes de cada chamada ao modelo.
const EVENTO_INVOCACAO: &str = "PreInvocation";
/// Sufixo do comando do hook de configuração do Claude Code.
const SUFIXO_CLAUDE: &str = " claude configuracao";
/// Sufixo do comando do hook de configuração do Antigravity.
const SUFIXO_ANTIGRAVITY: &str = " antigravity configuracao";

fn pasta_estado(pasta_cofre: &Path) -> PathBuf {
    pasta_cofre.join(".claude").join(PASTA_ESTADO)
}

/// `<cofre>/.claude/ai-ecosystem-app/configurado.json`.
pub fn caminho_marcador(pasta_cofre: &Path) -> PathBuf {
    pasta_estado(pasta_cofre).join(ARQUIVO_MARCADOR)
}

/// `<cofre>/.claude/ai-ecosystem-app/configuracao-em-andamento.json`.
pub fn caminho_andamento(pasta_cofre: &Path) -> PathBuf {
    pasta_estado(pasta_cofre).join(ARQUIVO_ANDAMENTO)
}

/// `<cofre>/.claude/skills/configurar-ai-ecosystem/configuracao-inicial.md`.
pub fn caminho_questionario(pasta_cofre: &Path) -> PathBuf {
    pasta_cofre
        .join(".claude")
        .join("skills")
        .join(NOME_SKILL)
        .join(ARQUIVO_QUESTIONARIO)
}

/// O cofre já foi configurado (tem o marcador)?
pub fn esta_configurado(pasta_cofre: &Path) -> bool {
    caminho_marcador(pasta_cofre).is_file()
}

/// O questionário já começou (tem o arquivo de andamento)?
pub fn em_andamento(pasta_cofre: &Path) -> bool {
    caminho_andamento(pasta_cofre).is_file()
}

fn agora() -> String {
    Local::now().to_rfc3339()
}

fn gravar_estado(caminho: &Path, valor: &Value) -> Resultado<()> {
    let bytes = serde_json::to_vec_pretty(valor)
        .map_err(|e| erro_agente(caminho, format!("não consegui montar o JSON: {e}")))?;
    gravar_atomico(caminho, &bytes)
}

fn apagar_se_existir(caminho: &Path) -> Resultado<()> {
    match fs::remove_file(caminho) {
        Ok(()) => Ok(()),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(()),
        Err(e) => Err(ErroNucleo::arquivo(caminho)(e)),
    }
}

/// Grava o marcador de "configurado" e apaga o andamento.
pub fn marcar_configurado(pasta_cofre: &Path, origem: &str) -> Resultado<()> {
    gravar_estado(
        &caminho_marcador(pasta_cofre),
        &json!({ "configurado_em": agora(), "origem": origem }),
    )?;
    apagar_se_existir(&caminho_andamento(pasta_cofre))
}

/// Pedido de instalação da IA local de busca (AIE-61), relativo à pasta de dados do app. O app
/// aberto confere esse arquivo a cada poucos segundos, apaga e começa a instalação.
pub const ARQUIVO_PEDIDO_BUSCA: &str = "busca/pedido-instalacao.json";

/// Grava o pedido de instalação da IA local de busca. `modelo` é o id do catálogo ou
/// `sugerido` (o app escolhe pelo hardware). Usado por `ai-ecosystem-hook configuracao instalar-busca`.
pub fn pedir_instalacao_busca(pasta_dados: &Path, modelo: &str) -> Resultado<PathBuf> {
    let modelo = modelo.trim();
    let valido = !modelo.is_empty()
        && modelo.len() <= 40
        && modelo
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '.' | '_'));
    if !valido {
        return Err(erro_agente(
            Path::new(ARQUIVO_PEDIDO_BUSCA),
            format!("modelo inválido: {modelo:?}"),
        ));
    }
    let caminho = pasta_dados.join(ARQUIVO_PEDIDO_BUSCA);
    if let Some(pai) = caminho.parent() {
        fs::create_dir_all(pai).map_err(ErroNucleo::arquivo(pai))?;
    }
    gravar_estado(&caminho, &json!({ "modelo": modelo, "pedido_em": agora() }))?;
    Ok(caminho)
}

/// Registra que o questionário começou (os pedidos seguintes são as respostas).
pub fn iniciar_andamento(pasta_cofre: &Path) -> Resultado<()> {
    gravar_estado(
        &caminho_andamento(pasta_cofre),
        &json!({ "iniciado_em": agora() }),
    )
}

/// Grava o questionário e o `SKILL.md` de `configurar-ai-ecosystem` no cofre.
/// O `SKILL.md` usa o marcador `.versao-ai-ecosystem-app` para não sobrescrever skill customizada
/// pelo usuário; o `configuracao-inicial.md` é gravado só se o texto mudou. Devolve se gravou.
pub fn instalar_questionario(pasta_cofre: &Path) -> Resultado<bool> {
    let pasta_skills = pasta_cofre.join(".claude").join("skills");
    let acao_skill = crate::skills_embutidas::instalar_em(
        &pasta_skills,
        &crate::skills_embutidas::SKILL_CONFIGURACAO,
    )?;
    let skill_gravada = matches!(
        acao_skill,
        crate::skills_embutidas::AcaoSkill::Instalada
            | crate::skills_embutidas::AcaoSkill::Atualizada
    );
    let caminho = caminho_questionario(pasta_cofre);
    if fs::read_to_string(&caminho).is_ok_and(|atual| atual == QUESTIONARIO) {
        return Ok(skill_gravada);
    }
    gravar_atomico(&caminho, QUESTIONARIO.as_bytes())?;
    Ok(true)
}

/// Tira acentos comuns do português e passa para minúsculas.
fn normalizar(texto: &str) -> String {
    texto
        .to_lowercase()
        .chars()
        .map(|c| match c {
            'á' | 'à' | 'â' | 'ã' => 'a',
            'é' | 'ê' => 'e',
            'í' => 'i',
            'ó' | 'ô' | 'õ' => 'o',
            'ú' => 'u',
            'ç' => 'c',
            outro => outro,
        })
        .collect()
}

/// O prompt pede a configuração (e por isso passa pelo bloqueio)?
///
/// Aceita `/configurar-ai-ecosystem`, "configurar", "configuração" e "setup" em qualquer posição.
pub fn pedido_de_configuracao(prompt: &str) -> bool {
    let texto = normalizar(prompt);
    ["configurar", "configuracao", "setup"]
        .iter()
        .any(|termo| texto.contains(termo))
}

/// Mensagem mostrada ao usuário quando o pedido é barrado.
pub fn texto_bloqueio() -> String {
    "O AI Ecosystem ainda não foi configurado neste cofre, por isso este pedido foi barrado pelo \
     hook de configuração inicial do app. Para liberar, envie \"configurar o AI Ecosystem\" (ou \
     /configurar-ai-ecosystem): a IA vai fazer algumas perguntas, uma por vez e com uma \
     recomendação em cada, e depois gravar o CLAUDE.md e o GEMINI.md do cofre. Ao terminar, o \
     hook é desativado e os pedidos voltam a funcionar normalmente."
        .to_string()
}

/// Contexto para a IA enquanto o questionário está liberado.
pub fn texto_conduzir(pasta_cofre: &Path, exe_hook: &Path) -> String {
    format!(
        "CONFIGURAÇÃO INICIAL DO AI ECOSYSTEM EM ANDAMENTO (hook de configuração do app). Este \
         cofre ainda não foi configurado: antes de qualquer outra coisa, siga a skill \
         `{NOME_SKILL}` e o questionário em `{questionario}`. Faça uma pergunta por vez, sempre com \
         a opção recomendada e o motivo. Não atenda outros pedidos até terminar: se o usuário pedir \
         outra coisa, explique em uma linha que a configuração precisa ser concluída antes e volte \
         à pergunta em que parou. Ao terminar, depois de gravar o CLAUDE.md e o GEMINI.md conforme \
         as respostas, rode uma única vez o comando `\"{exe}\" configuracao concluir`: ele grava o \
         marcador de configurado e desativa este hook.",
        questionario = caminho_questionario(pasta_cofre).display(),
        exe = exe_hook.display(),
    )
}

// ---------------------------------------------------------------------------------------------
// Hook do Claude Code (UserPromptSubmit no settings do cofre)
// ---------------------------------------------------------------------------------------------

fn eh_nosso_claude(comando: &str) -> bool {
    eh_nosso(comando) && comando.ends_with(SUFIXO_CLAUDE)
}

fn eh_nosso_antigravity(comando: &str) -> bool {
    eh_nosso(comando) && comando.ends_with(SUFIXO_ANTIGRAVITY)
}

/// Registra o hook de configuração no `UserPromptSubmit` do settings, sem duplicar.
pub fn instalar_hook_claude(settings: &Path, exe: &Path, pasta_backups: &Path) -> Resultado<()> {
    let mut raiz = ler_json(settings)?.unwrap_or_else(|| json!({}));
    {
        let hooks = hooks_do_settings(&mut raiz, settings)?;
        tirar_hooks(hooks, EVENTO_PROMPT, settings, &eh_nosso_claude)?;
        let lista = hooks
            .entry(EVENTO_PROMPT)
            .or_insert_with(|| Value::Array(Vec::new()))
            .as_array_mut()
            .ok_or_else(|| {
                erro_agente(settings, format!("hooks.{EVENTO_PROMPT} não é uma lista"))
            })?;
        lista.push(json!({
            "hooks": [{
                "type": "command",
                "command": format!("\"{}\"{SUFIXO_CLAUDE}", exe.display()),
                "timeout": 10
            }]
        }));
    }
    fazer_backup(settings, pasta_backups)?;
    gravar_json(settings, &raiz, pasta_backups)
}

/// Remove só o hook de configuração do settings (apaga o evento se ficar vazio).
pub fn remover_hook_claude(settings: &Path, pasta_backups: &Path) -> Resultado<bool> {
    let Some(mut raiz) = ler_json(settings)? else {
        return Ok(false);
    };
    if raiz.get("hooks").is_none() {
        return Ok(false);
    }
    {
        let hooks = hooks_do_settings(&mut raiz, settings)?;
        if !tirar_hooks(hooks, EVENTO_PROMPT, settings, &eh_nosso_claude)? {
            return Ok(false);
        }
        let vazio = hooks
            .get(EVENTO_PROMPT)
            .and_then(Value::as_array)
            .is_some_and(|l| l.is_empty());
        if vazio {
            hooks.shift_remove(EVENTO_PROMPT);
        }
    }
    fazer_backup(settings, pasta_backups)?;
    gravar_json(settings, &raiz, pasta_backups)?;
    Ok(true)
}

/// O hook de configuração está no settings? Nunca falha.
pub fn hook_claude_instalado(settings: &Path) -> bool {
    matches!(ler_json(settings), Ok(Some(raiz))
        if comandos_do_evento(&raiz, EVENTO_PROMPT).iter().any(|c| eh_nosso_claude(c)))
}

// ---------------------------------------------------------------------------------------------
// Hook do Antigravity (PreInvocation numa chave própria do hooks.json)
// ---------------------------------------------------------------------------------------------

/// Registra o hook de configuração no hooks.json do Antigravity, numa chave própria.
pub fn instalar_hook_antigravity(
    arquivo: &Path,
    exe: &Path,
    pasta_backups: &Path,
) -> Resultado<()> {
    let mut raiz = ler_json(arquivo)?.unwrap_or_else(|| json!({}));
    let Some(topo) = raiz.as_object_mut() else {
        return Err(erro_agente(arquivo, "o conteúdo não é um objeto JSON"));
    };
    let mut entrada = Map::new();
    entrada.insert(
        EVENTO_INVOCACAO.to_string(),
        json!([{
            "type": "command",
            "command": format!("\"{}\"{SUFIXO_ANTIGRAVITY}", exe.display()),
            "timeout": 10
        }]),
    );
    topo.insert(CHAVE_ANTIGRAVITY.to_string(), Value::Object(entrada));
    fazer_backup(arquivo, pasta_backups)?;
    gravar_json(arquivo, &raiz, pasta_backups)
}

/// Remove a chave do hook de configuração, só se ela cita o executável do app.
pub fn remover_hook_antigravity(arquivo: &Path, pasta_backups: &Path) -> Resultado<bool> {
    let Some(mut raiz) = ler_json(arquivo)? else {
        return Ok(false);
    };
    if !hook_antigravity_em(&raiz) {
        return Ok(false);
    }
    if let Some(objeto) = raiz.as_object_mut() {
        objeto.shift_remove(CHAVE_ANTIGRAVITY);
    }
    fazer_backup(arquivo, pasta_backups)?;
    gravar_json(arquivo, &raiz, pasta_backups)?;
    Ok(true)
}

fn hook_antigravity_em(raiz: &Value) -> bool {
    raiz.get(CHAVE_ANTIGRAVITY)
        .and_then(|v| v.get(EVENTO_INVOCACAO))
        .and_then(Value::as_array)
        .is_some_and(|lista| {
            lista
                .iter()
                .filter_map(comando_do_hook)
                .any(eh_nosso_antigravity)
        })
}

/// O hook de configuração está no hooks.json do Antigravity? Nunca falha.
pub fn hook_antigravity_instalado(arquivo: &Path) -> bool {
    matches!(ler_json(arquivo), Ok(Some(raiz)) if hook_antigravity_em(&raiz))
}

// ---------------------------------------------------------------------------------------------
// Ciclo: preparar (início do app), ativar e concluir
// ---------------------------------------------------------------------------------------------

/// Onde ficam os arquivos dos dois agentes.
#[derive(Debug, Clone)]
pub struct AlvosConfiguracao {
    /// Pasta do cofre.
    pub pasta_cofre: PathBuf,
    /// Settings do Claude Code no cofre (`.claude/settings.local.json`).
    pub settings_claude: PathBuf,
    /// hooks.json do Antigravity (`~/.gemini/config/hooks.json`).
    pub hooks_antigravity: PathBuf,
    /// Executável do hook.
    pub exe_hook: PathBuf,
    /// Pasta de backups do app.
    pub pasta_backups: PathBuf,
}

impl AlvosConfiguracao {
    /// Caminhos padrão a partir do cofre e da pasta pessoal.
    pub fn padrao(
        pasta_cofre: &Path,
        pasta_pessoal: &Path,
        exe_hook: &Path,
        pasta_backups: &Path,
    ) -> Self {
        Self {
            pasta_cofre: pasta_cofre.to_path_buf(),
            settings_claude: crate::integracao::caminho_settings_cofre(pasta_cofre),
            hooks_antigravity: crate::integracao::caminho_hooks_antigravity(pasta_pessoal),
            exe_hook: exe_hook.to_path_buf(),
            pasta_backups: pasta_backups.to_path_buf(),
        }
    }

    /// O Antigravity está instalado (a pasta `.gemini` existe)?
    fn tem_antigravity(&self) -> bool {
        self.hooks_antigravity
            .parent()
            .and_then(Path::parent)
            .is_some_and(Path::is_dir)
    }
}

/// Situação da configuração inicial num cofre.
#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
pub struct SituacaoConfiguracao {
    pub configurado: bool,
    pub em_andamento: bool,
    pub hook_claude: bool,
    pub hook_antigravity: bool,
    pub questionario: String,
    pub marcador: String,
}

/// Situação atual. Nunca falha.
pub fn situacao(alvos: &AlvosConfiguracao) -> SituacaoConfiguracao {
    SituacaoConfiguracao {
        configurado: esta_configurado(&alvos.pasta_cofre),
        em_andamento: em_andamento(&alvos.pasta_cofre),
        hook_claude: hook_claude_instalado(&alvos.settings_claude),
        hook_antigravity: hook_antigravity_instalado(&alvos.hooks_antigravity),
        questionario: caminho_questionario(&alvos.pasta_cofre)
            .display()
            .to_string(),
        marcador: caminho_marcador(&alvos.pasta_cofre).display().to_string(),
    }
}

/// Início do app num cofre: sem marcador, instala o questionário e os hooks; com marcador,
/// garante que os hooks saíram. Pode rodar a cada início: não duplica nada.
pub fn preparar(alvos: &AlvosConfiguracao) -> Resultado<SituacaoConfiguracao> {
    if esta_configurado(&alvos.pasta_cofre) {
        remover_hooks(alvos)?;
        return Ok(situacao(alvos));
    }
    instalar_questionario(&alvos.pasta_cofre)?;
    if !hook_claude_instalado(&alvos.settings_claude) {
        instalar_hook_claude(
            &alvos.settings_claude,
            &alvos.exe_hook,
            &alvos.pasta_backups,
        )?;
    }
    if alvos.tem_antigravity() && !hook_antigravity_instalado(&alvos.hooks_antigravity) {
        instalar_hook_antigravity(
            &alvos.hooks_antigravity,
            &alvos.exe_hook,
            &alvos.pasta_backups,
        )?;
    }
    Ok(situacao(alvos))
}

/// Liga o bloqueio de novo: apaga o marcador e o andamento e instala os hooks.
pub fn ativar(alvos: &AlvosConfiguracao) -> Resultado<SituacaoConfiguracao> {
    apagar_se_existir(&caminho_marcador(&alvos.pasta_cofre))?;
    apagar_se_existir(&caminho_andamento(&alvos.pasta_cofre))?;
    preparar(alvos)
}

/// Fim do questionário: grava o marcador e remove os hooks dos dois agentes.
pub fn concluir(alvos: &AlvosConfiguracao) -> Resultado<SituacaoConfiguracao> {
    marcar_configurado(&alvos.pasta_cofre, "questionario")?;
    remover_hooks(alvos)?;
    Ok(situacao(alvos))
}

fn remover_hooks(alvos: &AlvosConfiguracao) -> Resultado<()> {
    remover_hook_claude(&alvos.settings_claude, &alvos.pasta_backups)?;
    remover_hook_antigravity(&alvos.hooks_antigravity, &alvos.pasta_backups)?;
    Ok(())
}

#[cfg(test)]
mod testes {
    use super::*;

    #[test]
    fn pedido_de_instalacao_da_busca() {
        let tmp = tempfile::tempdir().unwrap();
        let caminho = pedir_instalacao_busca(tmp.path(), "sugerido").unwrap();
        let v: Value = serde_json::from_slice(&fs::read(&caminho).unwrap()).unwrap();
        assert_eq!(v["modelo"], "sugerido");
        assert!(caminho.ends_with("pedido-instalacao.json"));
        assert!(pedir_instalacao_busca(tmp.path(), "../x").is_err());
        assert!(pedir_instalacao_busca(tmp.path(), "").is_err());
        assert!(QUESTIONARIO.contains("instalar-busca"));
    }

    fn alvos(raiz: &Path) -> AlvosConfiguracao {
        let cofre = raiz.join("cofre");
        let pessoal = raiz.join("pessoal");
        fs::create_dir_all(&cofre).unwrap();
        fs::create_dir_all(pessoal.join(".gemini")).unwrap();
        AlvosConfiguracao::padrao(
            &cofre,
            &pessoal,
            Path::new(r"C:\app\ai-ecosystem-hook.exe"),
            &raiz.join("backups"),
        )
    }

    #[test]
    fn reconhece_pedido_de_configuracao() {
        assert!(pedido_de_configuracao("/configurar-ai-ecosystem"));
        assert!(pedido_de_configuracao("Quero CONFIGURAR o AI Ecosystem"));
        assert!(pedido_de_configuracao("começa a configuração"));
        assert!(!pedido_de_configuracao("resume o ATL-437"));
        assert!(!pedido_de_configuracao(""));
    }

    #[test]
    fn preparar_instala_e_nao_duplica() {
        let tmp = tempfile::tempdir().unwrap();
        let a = alvos(tmp.path());
        // Settings com outro hook do usuário no mesmo evento.
        fs::create_dir_all(a.settings_claude.parent().unwrap()).unwrap();
        fs::write(
            &a.settings_claude,
            r#"{"hooks":{"UserPromptSubmit":[{"hooks":[{"type":"command","command":"outro.exe"}]}]}}"#,
        )
        .unwrap();
        let s = preparar(&a).unwrap();
        assert!(!s.configurado);
        assert!(s.hook_claude && s.hook_antigravity);
        assert_eq!(
            fs::read_to_string(caminho_questionario(&a.pasta_cofre)).unwrap(),
            QUESTIONARIO
        );
        preparar(&a).unwrap();
        let raiz = ler_json(&a.settings_claude).unwrap().unwrap();
        let comandos = comandos_do_evento(&raiz, EVENTO_PROMPT);
        assert_eq!(comandos.len(), 2, "{comandos:?}");
        assert!(comandos.contains(&"outro.exe".to_string()));
    }

    #[test]
    fn concluir_grava_marcador_e_remove_so_o_nosso() {
        let tmp = tempfile::tempdir().unwrap();
        let a = alvos(tmp.path());
        fs::create_dir_all(a.hooks_antigravity.parent().unwrap()).unwrap();
        fs::write(
            &a.hooks_antigravity,
            r#"{"outro":{"PreInvocation":[{"command":"x"}]}}"#,
        )
        .unwrap();
        preparar(&a).unwrap();
        iniciar_andamento(&a.pasta_cofre).unwrap();
        let s = concluir(&a).unwrap();
        assert!(s.configurado && !s.em_andamento);
        assert!(!s.hook_claude && !s.hook_antigravity);
        let raiz = ler_json(&a.hooks_antigravity).unwrap().unwrap();
        assert!(raiz.get("outro").is_some());
        assert!(raiz.get(CHAVE_ANTIGRAVITY).is_none());
        let settings = ler_json(&a.settings_claude).unwrap().unwrap();
        assert!(settings["hooks"].get(EVENTO_PROMPT).is_none());
        // Com o marcador, preparar não reinstala.
        let s = preparar(&a).unwrap();
        assert!(!s.hook_claude && !s.hook_antigravity);
    }

    #[test]
    fn ativar_apaga_marcador_e_reinstala() {
        let tmp = tempfile::tempdir().unwrap();
        let a = alvos(tmp.path());
        marcar_configurado(&a.pasta_cofre, "teste").unwrap();
        assert!(!preparar(&a).unwrap().hook_claude);
        let s = ativar(&a).unwrap();
        assert!(!s.configurado && s.hook_claude && s.hook_antigravity);
    }

    #[test]
    fn sem_gemini_nao_instala_no_antigravity() {
        let tmp = tempfile::tempdir().unwrap();
        let a = AlvosConfiguracao::padrao(
            &tmp.path().join("cofre"),
            &tmp.path().join("sem-pessoal"),
            Path::new("ai-ecosystem-hook.exe"),
            &tmp.path().join("backups"),
        );
        let s = preparar(&a).unwrap();
        assert!(s.hook_claude && !s.hook_antigravity);
        assert!(!a.hooks_antigravity.exists());
    }

    #[test]
    fn instalar_questionario_grava_skill_no_cofre_e_respeita_customizada() {
        let tmp = tempfile::tempdir().unwrap();
        let cofre = tmp.path().join("cofre");
        assert!(instalar_questionario(&cofre).unwrap());
        let pasta = cofre.join(".claude").join("skills").join(NOME_SKILL);
        assert!(pasta.join("SKILL.md").is_file());
        assert!(pasta
            .join(crate::skills_embutidas::ARQUIVO_VERSAO)
            .is_file());
        assert!(caminho_questionario(&cofre).is_file());
        // Segunda chamada é no-op.
        assert!(!instalar_questionario(&cofre).unwrap());

        // Skill customizada (sem marcador) não é sobrescrita.
        let cofre2 = tmp.path().join("cofre2");
        let skill_custom = cofre2
            .join(".claude")
            .join("skills")
            .join(NOME_SKILL)
            .join("SKILL.md");
        fs::create_dir_all(skill_custom.parent().unwrap()).unwrap();
        fs::write(&skill_custom, "minha skill customizada").unwrap();
        assert!(instalar_questionario(&cofre2).unwrap());
        assert_eq!(
            fs::read_to_string(&skill_custom).unwrap(),
            "minha skill customizada"
        );
        assert!(caminho_questionario(&cofre2).is_file());
    }
}
