//! Linter consultivo das Skills aprendidas: lê o frontmatter (`name`, `description`) e devolve
//! avisos de qualidade que não bloqueiam a gravação (formato de registro de incidente, excesso de
//! arquivos em `references/`, corpo grande demais). O único limite que recusa é o da descrição.

use std::sync::LazyLock;

use regex::Regex;

/// Máximo de caracteres da descrição (acima disso a criação ou a mudança é recusada).
pub const LIMITE_DESCRICAO: usize = 60;
/// Corpo do `SKILL.md` acima disto gera aviso.
pub const LIMITE_CORPO: usize = 24_000;
/// Arquivos em `references/` acima disto geram aviso.
pub const LIMITE_REFERENCES: usize = 10;

static RE_INCIDENTE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(
        r"(?i)\b(?:19|20)\d{2}-\d{2}-\d{2}\b|\b\d{1,2}/\d{1,2}/\d{2,4}\b|\bPR\s*#?\d+\b|\bpull request\s*#?\d+|(?:^|\s)#\d{2,}\b|\b(?:ontem|anteontem|hoje de manh[aã]|yesterday|postmortem|post-mortem|incidente|incident report)\b",
    )
    .expect("regex do linter válida")
});

/// Frontmatter (`---` ... `---`) no começo do texto: (conteúdo do frontmatter, corpo).
pub fn separar_frontmatter(texto: &str) -> (Option<&str>, &str) {
    let sem_bom = texto.strip_prefix('\u{feff}').unwrap_or(texto);
    let Some(resto) = sem_bom
        .strip_prefix("---\n")
        .or_else(|| sem_bom.strip_prefix("---\r\n"))
    else {
        return (None, sem_bom);
    };
    let mut posicao = 0;
    for linha in resto.split_inclusive('\n') {
        if linha.trim_end() == "---" {
            let fim = posicao + linha.len();
            return (Some(&resto[..posicao]), &resto[fim..]);
        }
        posicao += linha.len();
    }
    (None, sem_bom)
}

fn sem_aspas(valor: &str) -> String {
    let v = valor.trim();
    if v.len() >= 2
        && ((v.starts_with('"') && v.ends_with('"')) || (v.starts_with('\'') && v.ends_with('\'')))
    {
        v[1..v.len() - 1].replace("\\\"", "\"")
    } else {
        v.to_string()
    }
}

/// Valor de um campo de primeiro nível do frontmatter (aceita `>`/`|` com linhas recuadas).
pub fn campo_frontmatter(texto: &str, campo: &str) -> Option<String> {
    let (frontmatter, _) = separar_frontmatter(texto);
    let linhas: Vec<&str> = frontmatter?.lines().collect();
    let prefixo = format!("{campo}:");
    let indice = linhas.iter().position(|l| l.starts_with(&prefixo))?;
    let valor = linhas[indice][prefixo.len()..].trim();
    if matches!(valor, ">" | "|" | ">-" | "|-") {
        let partes: Vec<&str> = linhas[indice + 1..]
            .iter()
            .take_while(|l| l.starts_with(' ') || l.starts_with('\t') || l.is_empty())
            .map(|l| l.trim())
            .filter(|l| !l.is_empty())
            .collect();
        return Some(partes.join(" "));
    }
    Some(sem_aspas(valor))
}

/// Valida a descrição: presente e com no máximo [`LIMITE_DESCRICAO`] caracteres.
pub fn validar_descricao(descricao: &str) -> Result<(), String> {
    let total = descricao.trim().chars().count();
    if total == 0 {
        return Err(
            "a skill precisa de `description` (até 60 caracteres, dizendo quando usar)".to_string(),
        );
    }
    if total > LIMITE_DESCRICAO {
        return Err(format!(
            "`description` com {total} caracteres: o máximo é {LIMITE_DESCRICAO}. Resuma em uma frase curta que diga quando usar a skill."
        ));
    }
    Ok(())
}

/// Avisos sobre formato de registro de incidente num texto.
pub fn avisos_texto(texto: &str) -> Vec<String> {
    let achados: Vec<&str> = RE_INCIDENTE
        .find_iter(texto)
        .map(|m| m.as_str().trim())
        .take(3)
        .collect();
    if achados.is_empty() {
        Vec::new()
    } else {
        vec![format!(
            "parece registro de incidente (datas, PRs ou narrativa: {}): guarde lições e passos no imperativo, sem datas nem números de PR",
            achados.join(", ")
        )]
    }
}

/// Avisos do `SKILL.md` e do pacote.
pub fn avisos(skill_md: &str, arquivos_references: usize) -> Vec<String> {
    let (_, corpo) = separar_frontmatter(skill_md);
    let mut lista = avisos_texto(corpo);
    let tamanho = corpo.chars().count();
    if tamanho > LIMITE_CORPO {
        lista.push(format!(
            "corpo do SKILL.md com {tamanho} caracteres (acima de {LIMITE_CORPO}): mova o detalhe para references/"
        ));
    }
    if arquivos_references > LIMITE_REFERENCES {
        lista.push(format!(
            "references/ com {arquivos_references} arquivos (acima de {LIMITE_REFERENCES}): consolide em menos arquivos"
        ));
    }
    lista
}

#[cfg(test)]
mod testes {
    use super::*;

    #[test]
    fn le_campos_do_frontmatter() {
        let t = "---\nname: minha-skill\ndescription: \"Faz X quando Y\"\n---\n\n# Corpo\n";
        assert_eq!(campo_frontmatter(t, "name").unwrap(), "minha-skill");
        assert_eq!(
            campo_frontmatter(t, "description").unwrap(),
            "Faz X quando Y"
        );
        assert_eq!(separar_frontmatter(t).1, "\n# Corpo\n");
        let dobrada = "---\nname: a\ndescription: >\n  linha um\n  linha dois\n---\n";
        assert_eq!(
            campo_frontmatter(dobrada, "description").unwrap(),
            "linha um linha dois"
        );
        assert!(campo_frontmatter("sem frontmatter", "name").is_none());
    }

    #[test]
    fn descricao_acima_de_60_e_recusada() {
        assert!(validar_descricao("Publica a release do app com tag").is_ok());
        assert!(validar_descricao(&"x".repeat(61)).is_err());
        assert!(validar_descricao(&"é".repeat(60)).is_ok());
        assert!(validar_descricao("  ").is_err());
    }

    #[test]
    fn avisa_incidente_corpo_e_references() {
        assert!(avisos("---\nname: a\n---\nRode cargo test antes do push.", 0).is_empty());
        let incidente = "Em 2026-12-01 o PR #45 quebrou a build ontem.";
        assert_eq!(avisos(incidente, 0).len(), 1);
        let grande = format!("---\nname: a\n---\n{}", "a".repeat(LIMITE_CORPO + 1));
        assert!(avisos(&grande, 0)[0].contains("corpo"));
        assert!(avisos("ok", 11)[0].contains("references/"));
    }
}
