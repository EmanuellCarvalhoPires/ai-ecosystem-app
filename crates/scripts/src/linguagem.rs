//! Identificação e propriedades das linguagens de script suportadas.

use serde::{Deserialize, Serialize};
use std::path::Path;

/// Linguagens suportadas pelo executor de scripts do cofre.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Linguagem {
    Python,
    Node,
    Bash,
    Powershell,
}

impl Linguagem {
    /// Identificador textual da linguagem em minúsculas.
    pub fn id(&self) -> &'static str {
        match self {
            Linguagem::Python => "python",
            Linguagem::Node => "node",
            Linguagem::Bash => "bash",
            Linguagem::Powershell => "powershell",
        }
    }

    /// Reconhece a linguagem a partir de um nome ou identificador em texto.
    pub fn de_texto(texto: &str) -> Option<Linguagem> {
        match texto.trim().to_ascii_lowercase().as_str() {
            "python" | "py" => Some(Linguagem::Python),
            "node" | "javascript" | "js" => Some(Linguagem::Node),
            "bash" | "sh" => Some(Linguagem::Bash),
            "powershell" | "pwsh" | "ps1" => Some(Linguagem::Powershell),
            _ => None,
        }
    }

    /// Extensões de arquivo válidas para esta linguagem (incluindo o ponto inicial).
    pub fn extensoes(&self) -> &'static [&'static str] {
        match self {
            Linguagem::Python => &[".py"],
            Linguagem::Node => &[".js", ".mjs", ".cjs"],
            Linguagem::Bash => &[".sh"],
            Linguagem::Powershell => &[".ps1"],
        }
    }

    /// Infere a linguagem de script a partir da extensão do arquivo.
    pub fn inferir_do_caminho(caminho: &str) -> Option<Linguagem> {
        let p = Path::new(caminho);
        let ext = p.extension()?.to_str()?.to_ascii_lowercase();
        let com_ponto = format!(".{}", ext);
        if Linguagem::Python.extensoes().contains(&com_ponto.as_str()) {
            Some(Linguagem::Python)
        } else if Linguagem::Node.extensoes().contains(&com_ponto.as_str()) {
            Some(Linguagem::Node)
        } else if Linguagem::Bash.extensoes().contains(&com_ponto.as_str()) {
            Some(Linguagem::Bash)
        } else if Linguagem::Powershell
            .extensoes()
            .contains(&com_ponto.as_str())
        {
            Some(Linguagem::Powershell)
        } else {
            None
        }
    }
}
