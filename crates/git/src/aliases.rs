//! Normalização de aliases de argumentos (paridade com `src/tools/arg-aliases.ts` do plugin).
//! Mapeia nomes que agentes costumam adivinhar (`projeto` -> `repo`, `path` -> `caminho` ou `repo`,
//! `pr` -> `numero`, `timeout` -> `timeout_segundos`, etc.) para o nome declarado no schema.

use serde_json::{Map, Value};

use crate::erros::{ErroGit, ResultadoGit};

/// Minúsculas, sem acentos básicos, `camelCase` e `-`/espaços convertidos em `_`.
pub fn normalizar_chave(chave: &str) -> String {
    let mut sem_acento = String::with_capacity(chave.len());
    for c in chave.chars() {
        let mapped = match c {
            'á' | 'à' | 'â' | 'ã' | 'ä' | 'Á' | 'À' | 'Â' | 'Ã' | 'Ä' => 'a',
            'é' | 'è' | 'ê' | 'ë' | 'É' | 'È' | 'Ê' | 'Ë' => 'e',
            'í' | 'ì' | 'î' | 'ï' | 'Í' | 'Ì' | 'Î' | 'Ï' => 'i',
            'ó' | 'ò' | 'ô' | 'õ' | 'ö' | 'Ó' | 'Ò' | 'Ô' | 'Õ' | 'Ö' => 'o',
            'ú' | 'ù' | 'û' | 'ü' | 'Ú' | 'Ù' | 'Û' | 'Ü' => 'u',
            'ç' | 'Ç' => 'c',
            'ñ' | 'Ñ' => 'n',
            outro => outro,
        };
        sem_acento.push(mapped);
    }

    let mut snake = String::with_capacity(sem_acento.len() + 4);
    let chars: Vec<char> = sem_acento.chars().collect();
    for (i, &c) in chars.iter().enumerate() {
        if c.is_ascii_uppercase() && i > 0 {
            let prev = chars[i - 1];
            if prev.is_ascii_lowercase() || prev.is_ascii_digit() {
                snake.push('_');
            }
        }
        if c == '-' || c.is_whitespace() {
            if !snake.ends_with('_') {
                snake.push('_');
            }
        } else {
            snake.push(c.to_ascii_lowercase());
        }
    }
    snake
}

const ARQUIVO_UM: &[&str] = &[
    "caminho",
    "caminhos",
    "path",
    "paths",
    "arquivo",
    "arquivos",
    "file",
    "files",
    "filepath",
    "file_path",
];

const REPO_GRUPO: &[&str] = &[
    "repo",
    "repositorio",
    "repository",
    "projeto",
    "project",
    "pasta",
    "folder",
    "diretorio",
    "directory",
    "dir",
    "cwd",
    "path",
    "caminho",
    "local",
];

const GRUPOS: &[&[&str]] = &[
    ARQUIVO_UM,
    REPO_GRUPO,
    &["branch", "ramo", "branch_name", "nome_branch"],
    &["ref", "referencia", "reference", "revisao", "rev"],
    &["commit", "sha", "hash", "commit_hash", "commit_sha"],
    &[
        "numero",
        "number",
        "num",
        "pr",
        "pr_number",
        "pr_id",
        "numero_pr",
        "pr_numero",
    ],
    &["mensagem", "message", "msg"],
    &["titulo", "title"],
    &["descricao", "description", "desc"],
    &["texto", "text", "comentario", "comment", "body"],
    &["origem", "source", "from", "head", "source_branch"],
    &[
        "destino",
        "destination",
        "dest",
        "base",
        "target_branch",
        "destination_branch",
    ],
    &["alvo", "target"],
    &["remoto", "remote"],
    &["limite", "limit"],
    &["estrategia", "strategy", "merge_strategy"],
    &["max_bytes", "maxbytes", "max_bytes_diff"],
    &["incluir", "include"],
    &["contexto", "context"],
    &["nome", "name"],
    &["estado", "state"],
    &["definir_upstream", "set_upstream"],
    &[
        "pipeline",
        "pipeline_id",
        "pipeline_numero",
        "numero_pipeline",
        "build",
        "build_number",
        "run",
        "run_id",
    ],
    &[
        "timeout_segundos",
        "timeout",
        "timeout_s",
        "timeout_seconds",
        "tempo_limite",
    ],
    &[
        "intervalo_segundos",
        "intervalo",
        "interval",
        "intervalo_s",
        "interval_seconds",
        "poll_interval",
    ],
];

fn eh_alvo_plural(nome: &str) -> bool {
    matches!(nome, "caminhos" | "arquivos")
}

fn eh_alvo_singular(nome: &str) -> bool {
    matches!(nome, "caminho" | "arquivo")
}

fn eh_so_repo(nome: &str) -> bool {
    REPO_GRUPO.contains(&nome) && !ARQUIVO_UM.contains(&nome)
}

fn parece_caminho_absoluto(valor: &Value) -> bool {
    let Some(texto) = valor.as_str() else {
        return false;
    };
    let bytes = texto.as_bytes();
    let drive = bytes.len() >= 3
        && bytes[0].is_ascii_alphabetic()
        && bytes[1] == b':'
        && (bytes[2] == b'\\' || bytes[2] == b'/');
    drive || texto.starts_with('/') || texto.starts_with("\\\\")
}

fn nomes_conhecidos(schema: &Value) -> Vec<String> {
    schema
        .get("properties")
        .and_then(Value::as_object)
        .map(|obj| obj.keys().cloned().collect())
        .unwrap_or_default()
}

fn candidatos(chave: &str, conhecidos: &[String]) -> Vec<String> {
    let n = normalizar_chave(chave);
    let diretos: Vec<String> = conhecidos
        .iter()
        .filter(|k| normalizar_chave(k) == n)
        .cloned()
        .collect();
    if !diretos.is_empty() {
        return diretos;
    }
    let mut saida = Vec::new();
    for grupo in GRUPOS {
        if !grupo.iter().any(|m| normalizar_chave(m) == n) {
            continue;
        }
        for membro in *grupo {
            if conhecidos.iter().any(|k| k == membro) && !saida.iter().any(|s| s == membro) {
                saida.push((*membro).to_string());
            }
        }
    }
    saida
}

/// Normaliza os argumentos recebidos contra o schema da tool.
/// Nomes declarados no schema vencem sinônimos; chaves desconhecidas geram `argumento_invalido`.
pub fn normalizar_args(args: &Value, schema: &Value) -> ResultadoGit<Map<String, Value>> {
    let mapa = match args {
        Value::Object(m) => m,
        Value::Null => {
            return Ok(Map::new());
        }
        _ => {
            return Err(ErroGit::argumento(
                "Os argumentos da tool devem ser um objeto JSON.",
            ));
        }
    };

    let conhecidos = nomes_conhecidos(schema);
    let mut saida = Map::new();
    let mut resto: Vec<(&String, &Value)> = Vec::new();

    for (k, v) in mapa {
        if conhecidos.iter().any(|c| c == k) {
            saida.insert(k.clone(), v.clone());
        } else {
            resto.push((k, v));
        }
    }

    let mut desconhecidos = Vec::new();
    for (chave, valor) in resto {
        let mut opcoes = candidatos(chave, &conhecidos);
        if opcoes.is_empty() {
            desconhecidos.push(chave.clone());
            continue;
        }
        let livres: Vec<String> = opcoes
            .iter()
            .filter(|o| matches!(saida.get(*o), None | Some(Value::Null)))
            .cloned()
            .collect();
        if !livres.is_empty() {
            opcoes = livres;
        }
        let mut alvo = opcoes[0].clone();
        if opcoes.len() > 1 {
            let alvo_repo = opcoes.iter().find(|o| eh_so_repo(o));
            let outro = opcoes.iter().find(|o| Some(*o) != alvo_repo);
            if let (Some(r), Some(o)) = (alvo_repo, outro) {
                alvo = if parece_caminho_absoluto(valor) {
                    r.clone()
                } else {
                    o.clone()
                };
            }
        }
        let valor_final = if eh_alvo_plural(&alvo) {
            match valor {
                Value::String(_) => Value::Array(vec![valor.clone()]),
                _ => valor.clone(),
            }
        } else if eh_alvo_singular(&alvo) {
            match valor {
                Value::Array(itens) if itens.len() == 1 => itens[0].clone(),
                _ => valor.clone(),
            }
        } else {
            valor.clone()
        };

        if let Some(existente) = saida.get(&alvo) {
            if !existente.is_null() && *existente != valor_final {
                return Err(ErroGit::argumento(format!(
                    "Os argumentos \"{chave}\" e \"{alvo}\" são o mesmo parâmetro, com valores diferentes. Use só \"{alvo}\"."
                )));
            }
        }
        saida.insert(alvo, valor_final);
    }

    if !desconhecidos.is_empty() {
        return Err(ErroGit::argumento(format!(
            "Argumento desconhecido: {}. Argumentos aceitos: {}.",
            desconhecidos.join(", "),
            conhecidos.join(", ")
        )));
    }

    Ok(saida)
}

#[cfg(test)]
mod testes {
    use serde_json::json;

    use super::*;

    #[test]
    fn mapeia_projeto_e_caminho_para_repo_e_caminhos() {
        let schema = json!({
            "type": "object",
            "properties": {
                "repo": { "type": "string" },
                "caminhos": { "type": "array" }
            }
        });
        let args = json!({ "projeto": "meu-proj", "path": "src/lib.rs" });
        let norm = normalizar_args(&args, &schema).unwrap();
        assert_eq!(norm["repo"], "meu-proj");
        assert_eq!(norm["caminhos"], json!(["src/lib.rs"]));
    }

    #[test]
    fn recusa_argumento_desconhecido() {
        let schema = json!({
            "type": "object",
            "properties": { "repo": { "type": "string" } }
        });
        let err = normalizar_args(&json!({ "repo": "x", "foo": 1 }), &schema).unwrap_err();
        assert!(err.to_string().contains("Argumento desconhecido: foo"));
    }
}
