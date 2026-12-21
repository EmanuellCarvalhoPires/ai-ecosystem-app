//! Skills embutidas no app (AIE-59), instaladas em segundo plano de forma global.
//!
//! O app traz skills no próprio binário (`crates/core/recursos/skills/<nome>/SKILL.md`) e as grava
//! nas pastas globais de skills dos agentes detectados: `~/.claude/skills` (Claude Code),
//! `~/.gemini/antigravity/skills` (Antigravity) e `~/.cursor/skills` (Grok Build, só sem o Claude
//! Code, porque ele já lê `~/.claude/skills`). A cada início do app, a skill é regravada só se a
//! versão embutida for mais nova que a instalada. A versão fica no marcador `.versao-ai-ecosystem-app`
//! dentro da pasta da skill; uma pasta com `SKILL.md` e sem esse marcador não é do app e nunca é
//! tocada.

use std::fs;
use std::path::{Path, PathBuf};

use crate::agentes::TipoAgente;
use crate::erros::Resultado;
use crate::pastas::gravar_atomico;

/// Marcador de versão gravado dentro da pasta da skill instalada pelo app.
pub const ARQUIVO_VERSAO: &str = ".versao-ai-ecosystem-app";

/// Uma skill embutida no app.
#[derive(Debug, Clone, Copy)]
pub struct SkillEmbutida {
    /// Nome da skill (nome da pasta e do campo `name` do `SKILL.md`).
    pub nome: &'static str,
    /// Versão da skill embutida. Aumente a cada mudança no `SKILL.md`.
    pub versao: u32,
    /// Conteúdo do `SKILL.md`.
    pub conteudo: &'static str,
}

/// Skill de trabalhar com o Kanban: o botão "Agents" do Kanban pede para executá-la.
pub const NOME_SKILL_KANBAN: &str = "trabalhar-com-kanban";
/// Skill de configuração inicial do cofre (AIE-189 / LANC-4), independente de plugin do Obsidian.
pub const NOME_SKILL_CONFIGURACAO: &str = "configurar-ai-ecosystem";
/// Skill `/learn` (AIE-248): captura conversa, pasta, URL ou anotações como Skill aprendida pela
/// tool `skill_manage` do módulo Aprendizado.
pub const NOME_SKILL_LEARN: &str = "learn";
/// Skill `/refine` (AIE-249): pede ao Revisor em segundo plano do módulo Aprendizado que revise a
/// sessão agora, pela tool `session_refine`.
pub const NOME_SKILL_REFINE: &str = "refine";
/// Skill `/curate` (AIE-251): pede ao Curador do módulo Aprendizado a prévia (dry-run) da
/// consolidação das Skills aprendidas, pela tool `skill_curate`.
pub const NOME_SKILL_CURATE: &str = "curate";

/// Definição embutida da skill `configurar-ai-ecosystem`.
pub const SKILL_CONFIGURACAO: SkillEmbutida = SkillEmbutida {
    nome: NOME_SKILL_CONFIGURACAO,
    versao: 1,
    conteudo: include_str!("../recursos/skills/configurar-ai-ecosystem/SKILL.md"),
};

/// Skills embutidas, na ordem de instalação.
pub const SKILLS_EMBUTIDAS: &[SkillEmbutida] = &[
    SkillEmbutida {
        nome: NOME_SKILL_KANBAN,
        versao: 1,
        conteudo: include_str!("../recursos/skills/trabalhar-com-kanban/SKILL.md"),
    },
    SKILL_CONFIGURACAO,
    SkillEmbutida {
        nome: NOME_SKILL_LEARN,
        versao: 2,
        conteudo: include_str!("../recursos/skills/learn/SKILL.md"),
    },
    SkillEmbutida {
        nome: NOME_SKILL_REFINE,
        versao: 1,
        conteudo: include_str!("../recursos/skills/refine/SKILL.md"),
    },
    SkillEmbutida {
        nome: NOME_SKILL_CURATE,
        versao: 1,
        conteudo: include_str!("../recursos/skills/curate/SKILL.md"),
    },
];

/// Resultado da instalação de uma skill numa pasta de agente.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum AcaoSkill {
    /// A skill não existia e foi gravada.
    Instalada,
    /// Existia uma versão mais antiga do app, que foi substituída.
    Atualizada,
    /// Já estava na versão embutida (ou numa mais nova): nada a fazer.
    EmDia,
    /// A pasta tem uma skill que não é do app: não foi tocada.
    Ignorada,
}

/// Relatório de uma skill num agente.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RelatorioSkillEmbutida {
    /// Agente de destino (nome do agente, como "Claude Code" ou "Codex").
    pub agente: &'static str,
    /// Nome da skill.
    pub skill: &'static str,
    /// O que foi feito.
    pub acao: AcaoSkill,
}

/// Pasta global de skills de um agente, se o agente estiver instalado.
fn pasta_skills_se_instalado(tipo: TipoAgente, pasta_pessoal: &Path) -> Option<PathBuf> {
    let base = tipo.pasta_dados(pasta_pessoal);
    base.is_dir().then(|| tipo.pasta_skills(pasta_pessoal))
}

/// Pasta global de skills do Claude Code, se o agente estiver instalado.
pub fn pasta_skills_claude(pasta_pessoal: &Path) -> Option<PathBuf> {
    pasta_skills_se_instalado(TipoAgente::ClaudeCode, pasta_pessoal)
}

/// Pasta global de skills do Antigravity, se o agente estiver instalado.
pub fn pasta_skills_antigravity(pasta_pessoal: &Path) -> Option<PathBuf> {
    pasta_skills_se_instalado(TipoAgente::Antigravity, pasta_pessoal)
}

/// Pasta global de skills do Grok Build (Janela de Agentes, pasta de dados `.cursor`), se ele
/// estiver instalado e o Claude Code não. O Grok Build também lê `~/.claude/skills` (conferido no
/// código da versão 3.32.25), e gravar nas duas pastas deixaria a mesma skill duas vezes.
/// Também lê `~/.agents/skills`, a pasta do Codex: com o Codex instalado, a skill já chega por lá.
pub fn pasta_skills_grok(pasta_pessoal: &Path) -> Option<PathBuf> {
    if pasta_skills_claude(pasta_pessoal).is_some() || pasta_skills_codex(pasta_pessoal).is_some() {
        return None;
    }
    pasta_skills_se_instalado(TipoAgente::GrokBuild, pasta_pessoal)
}

/// Pasta global de skills do Codex (`~/.agents/skills`, ADR 0033), se o Codex estiver instalado
/// (pasta de dados `~/.codex`).
pub fn pasta_skills_codex(pasta_pessoal: &Path) -> Option<PathBuf> {
    pasta_skills_se_instalado(TipoAgente::Codex, pasta_pessoal)
}

fn ler_versao(marcador: &Path) -> Option<u32> {
    fs::read_to_string(marcador).ok()?.trim().parse().ok()
}

/// Instala ou atualiza uma skill dentro de uma pasta de skills (`.../skills`).
pub fn instalar_em(pasta_skills: &Path, skill: &SkillEmbutida) -> Resultado<AcaoSkill> {
    let pasta = pasta_skills.join(skill.nome);
    let arquivo = pasta.join("SKILL.md");
    let marcador = pasta.join(ARQUIVO_VERSAO);

    let versao_instalada = ler_versao(&marcador);
    let existe = arquivo.is_file();
    if existe && versao_instalada.is_none() {
        return Ok(AcaoSkill::Ignorada);
    }
    if existe && versao_instalada.is_some_and(|v| v >= skill.versao) {
        return Ok(AcaoSkill::EmDia);
    }

    gravar_atomico(&arquivo, skill.conteudo.as_bytes())?;
    gravar_atomico(&marcador, format!("{}\n", skill.versao).as_bytes())?;
    Ok(if existe {
        AcaoSkill::Atualizada
    } else {
        AcaoSkill::Instalada
    })
}

/// Instala as skills embutidas nos agentes detectados na pasta pessoal. Uma falha numa pasta não
/// impede as demais: cada resultado vem à parte. Pode rodar a cada início do app.
pub fn instalar_todas(pasta_pessoal: &Path) -> Vec<(RelatorioSkillEmbutida, Option<String>)> {
    let destinos = TipoAgente::TODOS.into_iter().map(|tipo| {
        let pasta = match tipo {
            TipoAgente::ClaudeCode => pasta_skills_claude(pasta_pessoal),
            TipoAgente::Antigravity => pasta_skills_antigravity(pasta_pessoal),
            TipoAgente::GrokBuild => pasta_skills_grok(pasta_pessoal),
            TipoAgente::Codex => pasta_skills_codex(pasta_pessoal),
        };
        (tipo.nome(), pasta)
    });
    let mut saida = Vec::new();
    for (agente, pasta) in destinos {
        let Some(pasta) = pasta else { continue };
        for skill in SKILLS_EMBUTIDAS {
            let (acao, erro) = match instalar_em(&pasta, skill) {
                Ok(acao) => (acao, None),
                Err(e) => (AcaoSkill::Ignorada, Some(e.to_string())),
            };
            saida.push((
                RelatorioSkillEmbutida {
                    agente,
                    skill: skill.nome,
                    acao,
                },
                erro,
            ));
        }
    }
    saida
}

#[cfg(test)]
mod testes {
    use super::*;

    fn skill(versao: u32, conteudo: &'static str) -> SkillEmbutida {
        SkillEmbutida {
            nome: "teste-skill",
            versao,
            conteudo,
        }
    }

    #[test]
    fn skill_kanban_embutida_tem_nome_e_conteudo_coerentes() {
        let kanban = SKILLS_EMBUTIDAS
            .iter()
            .find(|s| s.nome == NOME_SKILL_KANBAN)
            .unwrap();
        assert!(kanban
            .conteudo
            .replace("\r\n", "\n")
            .starts_with("---\nname: trabalhar-com-kanban\n"));
        for trecho in [
            "Em Andamento",
            "Concluído",
            "Contexto e Regras",
            "O que foi implementado:",
            "instalador",
        ] {
            assert!(kanban.conteudo.contains(trecho), "falta: {trecho}");
        }
        assert!(kanban.versao >= 1);
    }

    #[test]
    fn skill_configuracao_embutida_tem_nome_e_conteudo_coerentes() {
        let setup = SKILLS_EMBUTIDAS
            .iter()
            .find(|s| s.nome == NOME_SKILL_CONFIGURACAO)
            .unwrap();
        assert!(setup
            .conteudo
            .replace("\r\n", "\n")
            .starts_with("---\nname: configurar-ai-ecosystem\n"));
        for trecho in [
            "configuracao-inicial.md",
            "ai-ecosystem-hook.exe",
            "configuracao concluir",
            "CLAUDE.md",
            "GEMINI.md",
            "AGENTS.md",
        ] {
            assert!(setup.conteudo.contains(trecho), "falta: {trecho}");
        }
        assert!(setup.versao >= 1);
    }

    #[test]
    fn skill_learn_embutida_tem_nome_e_conteudo_coerentes() {
        let learn = SKILLS_EMBUTIDAS
            .iter()
            .find(|s| s.nome == NOME_SKILL_LEARN)
            .unwrap();
        assert!(learn
            .conteudo
            .replace("\r\n", "\n")
            .starts_with("---\nname: learn\n"));
        for trecho in [
            "skill_manage",
            "skill_usage_status",
            "60 caracteres",
            "references/",
        ] {
            assert!(learn.conteudo.contains(trecho), "falta: {trecho}");
        }
    }

    #[test]
    fn skill_refine_embutida_aponta_a_tool_do_revisor() {
        let refine = SKILLS_EMBUTIDAS
            .iter()
            .find(|s| s.nome == NOME_SKILL_REFINE)
            .unwrap();
        assert!(refine
            .conteudo
            .replace("\r\n", "\n")
            .starts_with("---\nname: refine\n"));
        for trecho in ["session_refine", "tools_run", "Aprovações"] {
            assert!(refine.conteudo.contains(trecho), "falta: {trecho}");
        }
    }

    #[test]
    fn skill_curate_embutida_aponta_a_tool_do_curador() {
        let curate = SKILLS_EMBUTIDAS
            .iter()
            .find(|s| s.nome == NOME_SKILL_CURATE)
            .unwrap();
        assert!(curate
            .conteudo
            .replace("\r\n", "\n")
            .starts_with("---\nname: curate\n"));
        for trecho in ["skill_curate", "tools_run", "absorbed_into", "dry-run"] {
            assert!(curate.conteudo.contains(trecho), "falta: {trecho}");
        }
        let learn = SKILLS_EMBUTIDAS
            .iter()
            .find(|s| s.nome == NOME_SKILL_LEARN)
            .unwrap();
        assert!(learn.conteudo.contains("\"provenance\": \"learn\""));
    }

    #[test]
    fn instala_atualiza_e_nao_regrava_quando_em_dia() {
        let tmp = tempfile::tempdir().unwrap();
        let pasta = tmp.path().join("skills");
        assert_eq!(
            instalar_em(&pasta, &skill(1, "v1")).unwrap(),
            AcaoSkill::Instalada
        );
        let arq = pasta.join("teste-skill").join("SKILL.md");
        assert_eq!(fs::read_to_string(&arq).unwrap(), "v1");
        assert_eq!(
            instalar_em(&pasta, &skill(1, "v1 editado no código")).unwrap(),
            AcaoSkill::EmDia
        );
        assert_eq!(fs::read_to_string(&arq).unwrap(), "v1");
        assert_eq!(
            instalar_em(&pasta, &skill(2, "v2")).unwrap(),
            AcaoSkill::Atualizada
        );
        assert_eq!(fs::read_to_string(&arq).unwrap(), "v2");
        let marcador = pasta.join("teste-skill").join(ARQUIVO_VERSAO);
        assert_eq!(ler_versao(&marcador), Some(2));
    }

    #[test]
    fn versao_instalada_mais_nova_nao_e_rebaixada() {
        let tmp = tempfile::tempdir().unwrap();
        let pasta = tmp.path().join("skills");
        instalar_em(&pasta, &skill(5, "v5")).unwrap();
        assert_eq!(
            instalar_em(&pasta, &skill(3, "v3")).unwrap(),
            AcaoSkill::EmDia
        );
        let arq = pasta.join("teste-skill").join("SKILL.md");
        assert_eq!(fs::read_to_string(&arq).unwrap(), "v5");
    }

    #[test]
    fn nao_toca_em_skill_de_outra_origem() {
        let tmp = tempfile::tempdir().unwrap();
        let pasta = tmp.path().join("skills");
        let arq = pasta.join("teste-skill").join("SKILL.md");
        fs::create_dir_all(arq.parent().unwrap()).unwrap();
        fs::write(&arq, "do usuário").unwrap();
        assert_eq!(
            instalar_em(&pasta, &skill(9, "do app")).unwrap(),
            AcaoSkill::Ignorada
        );
        assert_eq!(fs::read_to_string(&arq).unwrap(), "do usuário");
    }

    #[test]
    fn reinstala_quando_o_skill_md_some() {
        let tmp = tempfile::tempdir().unwrap();
        let pasta = tmp.path().join("skills");
        instalar_em(&pasta, &skill(1, "v1")).unwrap();
        let arq = pasta.join("teste-skill").join("SKILL.md");
        fs::remove_file(&arq).unwrap();
        assert_eq!(
            instalar_em(&pasta, &skill(1, "v1")).unwrap(),
            AcaoSkill::Instalada
        );
        assert_eq!(fs::read_to_string(&arq).unwrap(), "v1");
    }

    #[test]
    fn instalar_todas_respeita_os_agentes_detectados() {
        let tmp = tempfile::tempdir().unwrap();
        // Sem nenhum agente: nada é criado.
        assert!(instalar_todas(tmp.path()).is_empty());
        assert!(!tmp.path().join(".claude").exists());

        // Só o Claude Code.
        fs::create_dir_all(tmp.path().join(".claude")).unwrap();
        let rel = instalar_todas(tmp.path());
        assert_eq!(rel.len(), SKILLS_EMBUTIDAS.len());
        assert!(rel.iter().all(|(r, e)| r.agente == "Claude Code"
            && r.acao == AcaoSkill::Instalada
            && e.is_none()));
        assert!(tmp
            .path()
            .join(".claude/skills/trabalhar-com-kanban/SKILL.md")
            .is_file());
        assert!(!tmp.path().join(".gemini").exists());

        // Os dois: o Claude fica em dia e o Antigravity recebe a skill.
        fs::create_dir_all(tmp.path().join(".gemini").join("antigravity")).unwrap();
        let rel = instalar_todas(tmp.path());
        assert!(rel
            .iter()
            .any(|(r, _)| r.agente == "Claude Code" && r.acao == AcaoSkill::EmDia));
        assert!(rel
            .iter()
            .any(|(r, _)| r.agente == "Antigravity" && r.acao == AcaoSkill::Instalada));
        assert!(tmp
            .path()
            .join(".gemini/antigravity/skills/trabalhar-com-kanban/SKILL.md")
            .is_file());
    }

    #[test]
    fn grok_recebe_a_skill_so_sem_o_claude_code() {
        let tmp = tempfile::tempdir().unwrap();
        fs::create_dir_all(tmp.path().join(".cursor")).unwrap();
        let rel = instalar_todas(tmp.path());
        assert!(rel.iter().all(|(r, e)| r.agente == "Grok Build"
            && r.acao == AcaoSkill::Instalada
            && e.is_none()));
        assert!(tmp
            .path()
            .join(".cursor/skills/trabalhar-com-kanban/SKILL.md")
            .is_file());

        // Com o Claude Code, o Grok já lê `~/.claude/skills`: nada vai para `.cursor`.
        let outro = tempfile::tempdir().unwrap();
        fs::create_dir_all(outro.path().join(".cursor")).unwrap();
        fs::create_dir_all(outro.path().join(".claude")).unwrap();
        let rel = instalar_todas(outro.path());
        assert!(rel.iter().all(|(r, _)| r.agente == "Claude Code"));
        assert!(!outro.path().join(".cursor/skills").exists());
    }

    #[test]
    fn codex_recebe_a_skill_em_agents_skills_e_o_grok_nao_duplica() {
        let tmp = tempfile::tempdir().unwrap();
        fs::create_dir_all(tmp.path().join(".codex")).unwrap();
        fs::create_dir_all(tmp.path().join(".cursor")).unwrap();
        let rel = instalar_todas(tmp.path());
        assert!(rel
            .iter()
            .all(|(r, e)| r.agente == "Codex" && r.acao == AcaoSkill::Instalada && e.is_none()));
        assert!(tmp
            .path()
            .join(".agents/skills/trabalhar-com-kanban/SKILL.md")
            .is_file());
        assert!(!tmp.path().join(".codex/skills").exists());
        assert!(!tmp.path().join(".cursor/skills").exists());
    }
}
