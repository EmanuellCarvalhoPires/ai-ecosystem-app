//! Espelhamento atômico de uma Skill aprendida para uma pasta de skills de agente.
//!
//! A cópia é montada numa pasta temporária irmã (`.<nome>.tmp-<uuid>`, cada arquivo por
//! `gravar_atomico`), com o arquivo-marca de propriedade do app, e trocada pela pasta de destino
//! com `rename` (a antiga vai para `.<nome>.old-<uuid>` e só é apagada depois da troca). Uma pasta
//! de destino sem a marca é de outra origem (skill manual, skill do cofre `.gerado-pelo-cofre`,
//! skill embutida `.versao-ai-ecosystem-app`) e nunca é sobrescrita nem removida.

use std::fs;
use std::path::{Path, PathBuf};

use ai_ecosystem_core::pastas::gravar_atomico;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

/// Arquivo-marca de propriedade do app numa pasta de skill (espelho ou canônica de Repositório).
pub const ARQUIVO_MARCA: &str = ".aprendizado-ai-ecosystem.json";
/// Valor de `origem` na marca.
pub const ORIGEM_MARCA: &str = "ai-ecosystem-aprendizado";

/// Conteúdo do arquivo-marca.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Marca {
    pub origem: String,
    /// `global` ou `repo`.
    pub escopo: String,
    pub skill: String,
    /// `canonica` (fonte da skill de Repositório) ou `espelho`.
    pub papel: String,
    /// Hash do conteúdo copiado (só nos espelhos).
    #[serde(default)]
    pub hash: Option<String>,
}

/// Situação de um espelho depois de uma sincronização.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct SituacaoEspelho {
    pub agent: String,
    pub path: String,
    /// `created`, `updated`, `up_to_date`, `removed`, `absent`, `manual_conflict` ou `error`.
    pub status: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub detail: Option<String>,
}

/// Lê a marca de uma pasta (só se for do app).
pub fn ler_marca(pasta: &Path) -> Option<Marca> {
    let texto = fs::read_to_string(pasta.join(ARQUIVO_MARCA)).ok()?;
    let marca: Marca = serde_json::from_str(&texto).ok()?;
    (marca.origem == ORIGEM_MARCA).then_some(marca)
}

/// A pasta é do app (tem a marca)?
pub fn eh_do_app(pasta: &Path) -> bool {
    ler_marca(pasta).is_some()
}

/// Grava a marca numa pasta.
pub fn gravar_marca(pasta: &Path, marca: &Marca) -> Result<(), String> {
    let json = serde_json::to_vec_pretty(marca).map_err(|e| e.to_string())?;
    gravar_atomico(&pasta.join(ARQUIVO_MARCA), &json).map_err(|e| e.to_string())
}

fn coletar(base: &Path, pasta: &Path, saida: &mut Vec<(String, PathBuf)>) {
    let Ok(entradas) = fs::read_dir(pasta) else {
        return;
    };
    for entrada in entradas.flatten() {
        let nome = entrada.file_name().to_string_lossy().into_owned();
        if nome.starts_with('.') {
            continue;
        }
        let caminho = entrada.path();
        if caminho.is_dir() {
            coletar(base, &caminho, saida);
        } else if caminho.is_file() {
            let relativo = caminho
                .strip_prefix(base)
                .map(|r| r.to_string_lossy().replace('\\', "/"))
                .unwrap_or(nome);
            saida.push((relativo, caminho));
        }
    }
}

/// Arquivos do pacote da skill (relativo com `/`, caminho), sem arquivos e pastas ocultos
/// (marca, `.usage.json`), em ordem.
pub fn arquivos_da_skill(pasta: &Path) -> Vec<(String, PathBuf)> {
    let mut lista = Vec::new();
    coletar(pasta, pasta, &mut lista);
    lista.sort();
    lista
}

/// Hash do conteúdo do pacote.
pub fn hash_da_skill(pasta: &Path) -> String {
    let mut h = Sha256::new();
    for (relativo, caminho) in arquivos_da_skill(pasta) {
        h.update(relativo.as_bytes());
        h.update([0]);
        h.update(fs::read(&caminho).unwrap_or_default());
        h.update([0]);
    }
    hex::encode(h.finalize())
}

fn situacao(
    agente: &str,
    destino: &Path,
    status: &str,
    detalhe: Option<String>,
) -> SituacaoEspelho {
    SituacaoEspelho {
        agent: agente.to_string(),
        path: destino.display().to_string(),
        status: status.to_string(),
        detail: detalhe,
    }
}

/// Copia a skill `origem` para `<pasta_skills>/<nome>` com a marca, de forma atômica.
pub fn espelhar(
    agente: &str,
    origem: &Path,
    pasta_skills: &Path,
    nome: &str,
    escopo: &str,
) -> SituacaoEspelho {
    let destino = pasta_skills.join(nome);
    if destino.exists() && !eh_do_app(&destino) {
        return situacao(
            agente,
            &destino,
            "manual_conflict",
            Some("já existe uma skill com este nome que não é do app; ela não foi tocada".into()),
        );
    }
    let hash = hash_da_skill(origem);
    if ler_marca(&destino).and_then(|m| m.hash).as_deref() == Some(hash.as_str()) {
        return situacao(agente, &destino, "up_to_date", None);
    }
    let sufixo = uuid::Uuid::new_v4().simple().to_string();
    let temporaria = pasta_skills.join(format!(".{nome}.tmp-{sufixo}"));
    let montar = || -> Result<(), String> {
        for (relativo, caminho) in arquivos_da_skill(origem) {
            let bytes = fs::read(&caminho).map_err(|e| format!("{}: {e}", caminho.display()))?;
            gravar_atomico(&temporaria.join(&relativo), &bytes).map_err(|e| e.to_string())?;
        }
        gravar_marca(
            &temporaria,
            &Marca {
                origem: ORIGEM_MARCA.to_string(),
                escopo: escopo.to_string(),
                skill: nome.to_string(),
                papel: "espelho".to_string(),
                hash: Some(hash.clone()),
            },
        )
    };
    if let Err(e) = montar() {
        let _ = fs::remove_dir_all(&temporaria);
        return situacao(agente, &destino, "error", Some(e));
    }
    let existia = destino.exists();
    if existia {
        let antiga = pasta_skills.join(format!(".{nome}.old-{sufixo}"));
        if let Err(e) = fs::rename(&destino, &antiga) {
            let _ = fs::remove_dir_all(&temporaria);
            return situacao(agente, &destino, "error", Some(e.to_string()));
        }
        if let Err(e) = fs::rename(&temporaria, &destino) {
            let _ = fs::rename(&antiga, &destino);
            let _ = fs::remove_dir_all(&temporaria);
            return situacao(agente, &destino, "error", Some(e.to_string()));
        }
        let _ = fs::remove_dir_all(&antiga);
        situacao(agente, &destino, "updated", None)
    } else {
        if let Err(e) = fs::rename(&temporaria, &destino) {
            let _ = fs::remove_dir_all(&temporaria);
            return situacao(agente, &destino, "error", Some(e.to_string()));
        }
        situacao(agente, &destino, "created", None)
    }
}

/// Remove o espelho `<pasta_skills>/<nome>` só se for do app.
pub fn remover(agente: &str, pasta_skills: &Path, nome: &str) -> SituacaoEspelho {
    let destino = pasta_skills.join(nome);
    if !destino.exists() {
        return situacao(agente, &destino, "absent", None);
    }
    if !eh_do_app(&destino) {
        return situacao(
            agente,
            &destino,
            "manual_conflict",
            Some("skill que não é do app: não foi removida".into()),
        );
    }
    match fs::remove_dir_all(&destino) {
        Ok(()) => situacao(agente, &destino, "removed", None),
        Err(e) => situacao(agente, &destino, "error", Some(e.to_string())),
    }
}

/// Situação de um espelho sem mudar nada.
pub fn conferir(agente: &str, origem: &Path, pasta_skills: &Path, nome: &str) -> SituacaoEspelho {
    let destino = pasta_skills.join(nome);
    if !destino.exists() {
        return situacao(agente, &destino, "absent", None);
    }
    match ler_marca(&destino) {
        None => situacao(agente, &destino, "manual_conflict", None),
        Some(m) if m.hash.as_deref() == Some(hash_da_skill(origem).as_str()) => {
            situacao(agente, &destino, "up_to_date", None)
        }
        Some(_) => situacao(agente, &destino, "outdated", None),
    }
}

#[cfg(test)]
mod testes {
    use super::*;

    #[test]
    fn espelha_atualiza_e_respeita_skill_manual() {
        let dir = tempfile::tempdir().unwrap();
        let origem = dir.path().join("origem").join("a");
        fs::create_dir_all(origem.join("references")).unwrap();
        fs::write(origem.join("SKILL.md"), "v1").unwrap();
        fs::write(origem.join("references").join("r.md"), "ref").unwrap();
        fs::write(origem.join(".usage.json"), "{}").unwrap();
        let skills = dir.path().join("skills");
        fs::create_dir_all(&skills).unwrap();

        assert_eq!(
            espelhar("X", &origem, &skills, "a", "global").status,
            "created"
        );
        assert_eq!(fs::read_to_string(skills.join("a/SKILL.md")).unwrap(), "v1");
        assert!(skills.join("a/references/r.md").is_file());
        assert!(!skills.join("a/.usage.json").exists());
        assert!(eh_do_app(&skills.join("a")));
        assert_eq!(
            espelhar("X", &origem, &skills, "a", "global").status,
            "up_to_date"
        );
        fs::write(origem.join("SKILL.md"), "v2").unwrap();
        assert_eq!(conferir("X", &origem, &skills, "a").status, "outdated");
        assert_eq!(
            espelhar("X", &origem, &skills, "a", "global").status,
            "updated"
        );
        assert_eq!(fs::read_to_string(skills.join("a/SKILL.md")).unwrap(), "v2");
        // Nada de pastas temporárias sobrando.
        assert_eq!(fs::read_dir(&skills).unwrap().count(), 1);

        // Skill manual com o mesmo nome: nunca é tocada.
        let manual = skills.join("m");
        fs::create_dir_all(&manual).unwrap();
        fs::write(manual.join("SKILL.md"), "minha").unwrap();
        assert_eq!(
            espelhar("X", &origem, &skills, "m", "global").status,
            "manual_conflict"
        );
        assert_eq!(remover("X", &skills, "m").status, "manual_conflict");
        assert_eq!(
            fs::read_to_string(manual.join("SKILL.md")).unwrap(),
            "minha"
        );

        assert_eq!(remover("X", &skills, "a").status, "removed");
        assert_eq!(remover("X", &skills, "a").status, "absent");
    }
}
