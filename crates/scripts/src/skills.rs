//! Sincronizador de skills do Claude Code e Antigravity geradas a partir de notas do cofre.

use std::collections::HashSet;
use std::fs;
use std::path::{Path, PathBuf};

use regex::Regex;
use serde::Serialize;
use unicode_normalization::UnicodeNormalization;

use crate::frontmatter::{corpo_da_nota, ler_props, Props, Valor};
use crate::notas::{ler_texto, listar_notas};
use crate::MARCA_SKILL;

/// Representação de uma skill gerada a partir de uma nota de fluxo.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SkillGerada {
    /// Nome canônico em formato slug da skill.
    pub nome: String,
    /// Conteúdo completo do arquivo SKILL.md.
    pub conteudo: String,
    /// Nome da nota (stem) que originou a skill.
    pub nota: String,
}

/// Planejamento de geração de skills do cofre.
#[derive(Debug, Clone, Default)]
pub struct Planejamento {
    /// Skills válidas planejadas.
    pub skills: Vec<SkillGerada>,
    /// Erros encontrados durante a varredura e validação.
    pub erros: Vec<String>,
}

/// Relatório com o resultado da sincronização de skills.
#[derive(Debug, Clone, Default, Serialize)]
pub struct RelatorioSkills {
    /// Alterações realizadas ou simuladas (criação, atualização, remoção).
    pub mudancas: Vec<String>,
    /// Erros de validação ou de escrita ocorridos durante o processo.
    pub erros: Vec<String>,
    /// Quantidade de skills ativas válidas no cofre.
    pub ativas: usize,
}

/// Converte um texto para formato slug: normalização NFKD, somente caracteres ASCII,
/// minúsculas, sequências não alfanuméricas substituídas por hífen único, hífens das pontas removidos
/// e limitado a 64 caracteres.
pub fn slug(texto: &str) -> String {
    let ascii: String = texto
        .nfkd()
        .filter(|c| c.is_ascii())
        .collect::<String>()
        .to_ascii_lowercase();

    let re = Regex::new(r"[^a-z0-9]+").unwrap();
    let substituido = re.replace_all(&ascii, "-");
    let aparado = substituido.trim_matches('-');
    aparado.chars().take(64).collect()
}

/// Gera o nome canônico e o conteúdo de uma skill a partir das propriedades e corpo da nota.
pub fn gerar(nota_stem: &str, props: &Props, corpo: &str) -> Result<(String, String), String> {
    let descricao = match props.get("skill_descricao") {
        None => {
            return Err(format!(
                "a nota '{nota_stem}' tem skill: true, mas não tem skill_descricao"
            ))
        }
        Some(Valor::Lista(l)) => {
            if l.is_empty() {
                return Err(format!(
                    "a nota '{nota_stem}' tem skill: true, mas não tem skill_descricao"
                ));
            }
            return Err(format!(
                "a nota '{nota_stem}' tem skill: true, mas skill_descricao não pode ser uma lista"
            ));
        }
        Some(Valor::Texto(s)) => {
            let re_espacos = Regex::new(r"\s+").unwrap();
            let d = re_espacos.replace_all(s.trim(), " ").trim().to_string();
            if d.is_empty() {
                return Err(format!(
                    "a nota '{nota_stem}' tem skill: true, mas não tem skill_descricao"
                ));
            }
            d
        }
    };

    let nome_base = props
        .get("skill_nome")
        .and_then(|v| v.como_texto())
        .map(|s| s.trim())
        .filter(|s| !s.is_empty())
        .unwrap_or(nota_stem);

    let nome = slug(nome_base);

    let efeito = props
        .get("efeito")
        .and_then(|v| v.como_texto())
        .map(|s| s.trim())
        .filter(|s| !s.is_empty())
        .unwrap_or("(sem efeito definido: confirme antes de executar)");

    let desc_json = serde_json::to_string(&descricao).map_err(|e| e.to_string())?;

    let conteudo = format!(
        "---\n\
        name: {nome}\n\
        description: {desc_json}\n\
        ---\n\n\
        > Skill gerada da nota [[{nota_stem}]] do cofre por `scripts/sincronizar_skills.py`.\n\
        > Não edite aqui: edite a nota e rode o script (ele também roda ao abrir uma sessão).\n\
        > Efeito do fluxo: `{efeito}` (regras de confirmação no CLAUDE.md do cofre).\n\n\
        # {nota_stem}\n\n\
        {corpo}"
    );

    Ok((nome, conteudo))
}

/// Varre o cofre e planeja as skills a serem geradas a partir das notas com `skill: true`.
pub fn planejar(cofre: &Path) -> Planejamento {
    let mut skills = Vec::new();
    let mut erros = Vec::new();
    let mut nomes_vistos = HashSet::new();

    for nota in listar_notas(cofre) {
        let Some(texto) = ler_texto(&nota) else {
            continue;
        };
        let props = ler_props(&texto);
        let eh_skill = props
            .get("skill")
            .and_then(|v| v.como_texto())
            .map(|s| s.eq_ignore_ascii_case("true"))
            .unwrap_or(false);

        if !eh_skill {
            continue;
        }

        let stem = nota
            .file_stem()
            .and_then(|s| s.to_str())
            .unwrap_or("")
            .to_string();

        let corpo = corpo_da_nota(&texto);

        match gerar(&stem, &props, &corpo) {
            Ok((nome, conteudo)) => {
                if nomes_vistos.contains(&nome) {
                    erros.push(format!(
                        "duas notas geram o mesmo nome de skill '{nome}': ignorando nota '{stem}'"
                    ));
                } else {
                    nomes_vistos.insert(nome.clone());
                    skills.push(SkillGerada {
                        nome,
                        conteudo,
                        nota: stem,
                    });
                }
            }
            Err(e) => {
                erros.push(e);
            }
        }
    }

    Planejamento { skills, erros }
}

/// Sincroniza as skills planejadas nas pastas `.claude/skills` e `.agents/skills` do cofre.
pub fn sincronizar(cofre: &Path, simular: bool) -> RelatorioSkills {
    let plan = planejar(cofre);
    let mut mudancas = Vec::new();
    let mut erros = plan.erros;
    let ativas = plan.skills.len();
    let nomes_ativas: HashSet<String> = plan.skills.iter().map(|s| s.nome.clone()).collect();

    let destinos = vec![
        cofre.join(".claude").join("skills"),
        cofre.join(".agents").join("skills"),
    ];

    for dest in &destinos {
        let dest_nome = dest
            .parent()
            .and_then(|p| p.file_name())
            .and_then(|n| n.to_str())
            .unwrap_or("");

        for skill in &plan.skills {
            let pasta_skill = dest.join(&skill.nome);
            let arq = pasta_skill.join("SKILL.md");
            let marca = pasta_skill.join(MARCA_SKILL);

            if arq.exists() {
                if let Ok(conteudo_atual) = fs::read_to_string(&arq) {
                    if conteudo_atual == skill.conteudo {
                        continue;
                    }
                }
            }

            if pasta_skill.exists() && !marca.exists() {
                erros.push(format!(
                    "pasta de skill já existe sem a marca .gerado-pelo-cofre: {}",
                    pasta_skill.display()
                ));
                continue;
            }

            let acao = if arq.exists() { "atualizada" } else { "criada" };
            mudancas.push(format!(
                "{acao} ({dest_nome}): {}  <- [[{}]]",
                skill.nome, skill.nota
            ));

            if !simular {
                if let Err(e) =
                    ai_ecosystem_core::pastas::gravar_atomico(&arq, skill.conteudo.as_bytes())
                {
                    erros.push(format!("erro ao gravar {}: {e}", arq.display()));
                    continue;
                }
                if let Err(e) = ai_ecosystem_core::pastas::gravar_atomico(
                    &marca,
                    b"Gerada por scripts/sincronizar_skills.py\n",
                ) {
                    erros.push(format!("erro ao gravar {}: {e}", marca.display()));
                }
            }
        }

        if dest.is_dir() {
            if let Ok(entradas) = fs::read_dir(dest) {
                let mut pastas_ordenadas: Vec<PathBuf> = entradas
                    .flatten()
                    .map(|e| e.path())
                    .filter(|p| p.is_dir())
                    .collect();
                pastas_ordenadas.sort();

                for pasta in pastas_ordenadas {
                    let marca = pasta.join(MARCA_SKILL);
                    let nome_pasta = pasta
                        .file_name()
                        .and_then(|n| n.to_str())
                        .unwrap_or("")
                        .to_string();

                    if marca.exists() && !nomes_ativas.contains(&nome_pasta) {
                        mudancas.push(format!(
                            "removida ({dest_nome}): {nome_pasta} (a nota não tem mais skill: true)"
                        ));

                        if !simular {
                            if let Err(e) = remover_pasta_recursiva(&pasta) {
                                erros.push(format!(
                                    "erro ao remover pasta '{}': {e}",
                                    pasta.display()
                                ));
                            }
                        }
                    }
                }
            }
        }
    }

    RelatorioSkills {
        mudancas,
        erros,
        ativas,
    }
}

fn remover_pasta_recursiva(pasta: &Path) -> std::io::Result<()> {
    if let Err(e) = fs::remove_dir_all(pasta) {
        limpar_somente_leitura(pasta);
        fs::remove_dir_all(pasta).map_err(|_| e)
    } else {
        Ok(())
    }
}

#[allow(clippy::permissions_set_readonly_false)]
fn limpar_somente_leitura(caminho: &Path) {
    if let Ok(meta) = caminho.metadata() {
        let mut perm = meta.permissions();
        if perm.readonly() {
            perm.set_readonly(false);
            let _ = fs::set_permissions(caminho, perm);
        }
    }
    if caminho.is_dir() {
        if let Ok(entradas) = fs::read_dir(caminho) {
            for entrada in entradas.flatten() {
                limpar_somente_leitura(&entrada.path());
            }
        }
    }
}
