//! Definições no catálogo das tools de scripts: `ecosystem_list_scripts` e `ecosystem_run_script`.

use ai_ecosystem_core::catalogo::ToolCatalogo;
use serde_json::json;

use crate::{MODULO, TOOL_EXECUTAR, TOOL_LISTAR};

/// Constante de exposição copiada de `crates/vault/src/tools.rs` (EXPOSICAO_PADRAO).
pub const EXPOSICAO_PADRAO: &str = "indice";

/// Retorna as duas definições de tools do módulo de scripts para o catálogo federado.
pub fn definicoes() -> Vec<ToolCatalogo> {
    vec![
        ToolCatalogo {
            id: TOOL_LISTAR.to_string(),
            modulo: MODULO.to_string(),
            titulo: Some("List runnable scripts".to_string()),
            resumo: "Lista os scripts do cofre que podem rodar (pastas permitidas e notas #mcp/script)"
                .to_string(),
            descricao: "Lists the vault scripts that ecosystem_run_script can run (one path per line, relative to the vault root; the language comes from the extension). Includes files in the allowed script folders and scripts declared by #mcp/script notes."
                .to_string(),
            categoria: "scripts".to_string(),
            efeito: "leitura".to_string(),
            exposicao: EXPOSICAO_PADRAO.to_string(),
            kind: "tool".to_string(),
            schema: Some(json!({
                "type": "object",
                "properties": {},
                "additionalProperties": false
            })),
            substituta: None,
        },
        ToolCatalogo {
            id: TOOL_EXECUTAR.to_string(),
            modulo: MODULO.to_string(),
            titulo: Some("Run a vault script".to_string()),
            resumo: "Executa um script do cofre e devolve código de saída, stdout e stderr".to_string(),
            descricao: "Runs a vault script (Python, Node.js, Bash or PowerShell) and returns its exit code, stdout and stderr. Pass a path from ecosystem_list_scripts, or a script_id registered in AI Scripts."
                .to_string(),
            categoria: "scripts".to_string(),
            efeito: "externo".to_string(),
            exposicao: EXPOSICAO_PADRAO.to_string(),
            kind: "tool".to_string(),
            schema: Some(json!({
                "type": "object",
                "properties": {
                    "path": {
                        "type": "string",
                        "description": "Script path relative to the vault root, e.g. \"Scripts/report.py\". Required unless script_id or code is given."
                    },
                    "script_id": {
                        "type": "string",
                        "description": "Id of a script registered in AI Scripts that is a script file; resolved to its path. Alternative to path."
                    },
                    "args": {
                        "type": "array",
                        "items": { "type": "string" },
                        "description": "Command-line arguments passed to the script."
                    },
                    "cwd": {
                        "type": "string",
                        "description": "Working directory relative to the vault root. Default: the vault root."
                    },
                    "timeoutSeconds": {
                        "type": "number",
                        "minimum": 1,
                        "description": "Timeout in seconds, capped by the maximum in the settings. The process is killed when it expires."
                    },
                    "env": {
                        "type": "object",
                        "additionalProperties": { "type": "string" },
                        "description": "Extra environment variables. Values may be {{secret:NAME}} placeholders, resolved by Environment Keys straight into the process and never returned."
                    },
                    "language": {
                        "type": "string",
                        "enum": ["python", "node", "bash", "powershell"],
                        "description": "Inferred from the file extension (.py, .js/.mjs/.cjs, .sh, .ps1) when omitted. Required with code."
                    },
                    "code": {
                        "type": "string",
                        "description": "Inline source code to run instead of a file. Refused unless the user turned off the Script Engine restrictions."
                    },
                    "max_chars": {
                        "type": "integer",
                        "minimum": 1,
                        "maximum": 100000,
                        "description": "Max characters of stdout and of stderr returned (default 4000; the start and the end are kept and the full output is saved to a file)."
                    }
                },
                "additionalProperties": false
            })),
            substituta: None,
        },
    ]
}
