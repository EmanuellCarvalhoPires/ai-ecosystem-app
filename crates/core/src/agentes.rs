//! Detecção dos agentes de IA instalados (Claude Code, Antigravity e Grok Build).

use std::path::Path;

use serde::Serialize;

/// Um agente de IA e se ele está instalado nesta máquina.
#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
pub struct Agente {
    /// Nome do agente, para mostrar ao usuário.
    pub nome: String,
    /// Indica se a pasta do agente existe.
    pub encontrado: bool,
    /// Caminho da pasta do agente, em texto.
    pub caminho: String,
}

/// Verifica os agentes conhecidos dentro da pasta pessoal dada.
/// Devolve Claude Code, Antigravity e Grok Build, nessa ordem.
pub fn detectar_em(pasta_pessoal: &Path) -> Vec<Agente> {
    let claude = pasta_pessoal.join(".claude");
    let antigravity = pasta_pessoal.join(".gemini").join("antigravity");
    // Grok Build instalado como Janela de Agentes (fork do Cursor): pasta de dados `.cursor`.
    let grok = pasta_pessoal.join(".cursor");
    vec![
        Agente {
            nome: "Claude Code".to_string(),
            encontrado: claude.is_dir(),
            caminho: claude.display().to_string(),
        },
        Agente {
            nome: "Antigravity".to_string(),
            encontrado: antigravity.is_dir(),
            caminho: antigravity.display().to_string(),
        },
        Agente {
            nome: "Grok Build".to_string(),
            encontrado: grok.is_dir(),
            caminho: grok.display().to_string(),
        },
    ]
}

/// Verifica os agentes na pasta pessoal do usuário.
/// Se a pasta pessoal não puder ser descoberta, devolve os agentes como não encontrados.
pub fn detectar() -> Vec<Agente> {
    match dirs::home_dir() {
        Some(pasta) => detectar_em(&pasta),
        None => ["Claude Code", "Antigravity", "Grok Build"]
            .into_iter()
            .map(|nome| Agente {
                nome: nome.to_string(),
                encontrado: false,
                caminho: String::new(),
            })
            .collect(),
    }
}

#[cfg(test)]
mod testes {
    use super::*;

    #[test]
    fn pasta_vazia_nao_encontra_nenhum_agente() {
        let pasta = tempfile::tempdir().unwrap();
        let agentes = detectar_em(pasta.path());
        assert_eq!(agentes.len(), 3);
        assert_eq!(agentes[0].nome, "Claude Code");
        assert!(!agentes[0].encontrado);
        assert_eq!(agentes[1].nome, "Antigravity");
        assert!(!agentes[1].encontrado);
        assert_eq!(agentes[2].nome, "Grok Build");
        assert!(!agentes[2].encontrado);
    }

    #[test]
    fn encontra_grok_build_pela_pasta_cursor() {
        let pasta = tempfile::tempdir().unwrap();
        std::fs::create_dir(pasta.path().join(".cursor")).unwrap();
        let agentes = detectar_em(pasta.path());
        assert!(!agentes[0].encontrado && !agentes[1].encontrado);
        assert!(agentes[2].encontrado);
        assert!(agentes[2].caminho.ends_with(".cursor"));
    }

    #[test]
    fn encontra_claude_code_quando_existe_a_pasta() {
        let pasta = tempfile::tempdir().unwrap();
        std::fs::create_dir(pasta.path().join(".claude")).unwrap();
        let agentes = detectar_em(pasta.path());
        assert!(agentes[0].encontrado);
        assert!(!agentes[1].encontrado);
    }

    #[test]
    fn encontra_antigravity_quando_existe_a_pasta() {
        let pasta = tempfile::tempdir().unwrap();
        std::fs::create_dir_all(pasta.path().join(".gemini").join("antigravity")).unwrap();
        let agentes = detectar_em(pasta.path());
        assert!(!agentes[0].encontrado);
        assert!(agentes[1].encontrado);
    }

    #[test]
    fn caminho_de_claude_code_termina_em_claude() {
        let pasta = tempfile::tempdir().unwrap();
        let agentes = detectar_em(pasta.path());
        assert!(agentes[0].caminho.ends_with(".claude"));
    }
}
