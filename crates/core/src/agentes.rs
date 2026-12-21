//! Descritor único e detecção dos agentes de IA instalados (Claude Code, Antigravity, Grok Build e
//! Codex).

use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

/// Agentes de IA que o app sabe detectar, integrar e ler.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum TipoAgente {
    ClaudeCode,
    Antigravity,
    GrokBuild,
    /// OpenAI Codex (CLI e app desktop; pasta de dados `~/.codex`, ADR 0033).
    Codex,
}

/// Metadados canônicos de um agente (fonte única para detecção, MCP, hooks, skills e logs).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct DescritorAgente {
    pub tipo: TipoAgente,
    pub id: &'static str,
    pub nome: &'static str,
    pub chave_url: &'static str,
    subpasta_dados: &'static [&'static str],
    subpasta_mcp: &'static [&'static str],
    subpasta_hooks: &'static [&'static str],
    subpasta_projetos: &'static [&'static str],
    /// Pasta global de skills relativa à pasta pessoal; vazia usa `<pasta de dados>/skills`.
    subpasta_skills: &'static [&'static str],
}

/// Tabela canônica dos agentes suportados, na ordem de exibição.
pub const DESCRITORES: [DescritorAgente; 4] = [
    DescritorAgente {
        tipo: TipoAgente::ClaudeCode,
        id: "claude-code",
        nome: "Claude Code",
        chave_url: "url",
        subpasta_dados: &[".claude"],
        subpasta_mcp: &[".claude.json"],
        subpasta_hooks: &[".claude", "settings.json"],
        subpasta_projetos: &[".claude", "projects"],
        subpasta_skills: &[],
    },
    DescritorAgente {
        tipo: TipoAgente::Antigravity,
        id: "antigravity",
        nome: "Antigravity",
        chave_url: "serverUrl",
        subpasta_dados: &[".gemini", "antigravity"],
        subpasta_mcp: &[".gemini", "config", "mcp_config.json"],
        subpasta_hooks: &[".gemini", "config", "hooks.json"],
        subpasta_projetos: &[".gemini", "antigravity", "brain"],
        subpasta_skills: &[],
    },
    DescritorAgente {
        tipo: TipoAgente::GrokBuild,
        id: "grok-build",
        nome: "Grok Build",
        chave_url: "url",
        // Grok Build instalado como Janela de Agentes (fork do Cursor): pasta de dados `.cursor`.
        subpasta_dados: &[".cursor"],
        subpasta_mcp: &[".cursor", "mcp.json"],
        subpasta_hooks: &[".cursor", "hooks.json"],
        subpasta_projetos: &[".cursor", "projects"],
        subpasta_skills: &[],
    },
    DescritorAgente {
        tipo: TipoAgente::Codex,
        id: "codex",
        nome: "Codex",
        chave_url: "url",
        // Conferido no Codex instalado (CLI 0.162): MCP em `config.toml` (`[mcp_servers.<nome>]`,
        // com `url` e `http_headers`), hooks do usuário em `~/.codex/hooks.json`, sessões em
        // `~/.codex/sessions/AAAA/MM/DD/rollout-*.jsonl` e skills do usuário em `~/.agents/skills`.
        subpasta_dados: &[".codex"],
        subpasta_mcp: &[".codex", "config.toml"],
        subpasta_hooks: &[".codex", "hooks.json"],
        subpasta_projetos: &[".codex", "sessions"],
        subpasta_skills: &[".agents", "skills"],
    },
];

/// Variações de pasta do Antigravity sob `~/.gemini`.
const NOMES_HOMES_ANTIGRAVITY: &[&str] = &["antigravity", "antigravity-cli", "antigravity-ide"];

fn juntar(base: &Path, segmentos: &[&str]) -> PathBuf {
    segmentos
        .iter()
        .fold(base.to_path_buf(), |acc, s| acc.join(s))
}

impl DescritorAgente {
    /// Pasta de dados do agente relativa à pasta pessoal do usuário.
    pub fn pasta_dados(&self, pasta_pessoal: &Path) -> PathBuf {
        juntar(pasta_pessoal, self.subpasta_dados)
    }

    /// Arquivo de configuração MCP do agente (Claude Code respeita `CLAUDE_CONFIG_DIR`).
    pub fn caminho_mcp(&self, pasta_pessoal: &Path) -> PathBuf {
        if self.tipo == TipoAgente::ClaudeCode {
            if let Some(pasta) = std::env::var_os("CLAUDE_CONFIG_DIR") {
                if !pasta.is_empty() {
                    return PathBuf::from(pasta).join(".claude.json");
                }
            }
        }
        juntar(pasta_pessoal, self.subpasta_mcp)
    }

    /// Arquivo de configuração de hooks do agente (para Claude Code no cofre, usa `settings.local.json`).
    pub fn caminho_hooks(&self, pasta_pessoal: &Path, pasta_cofre: Option<&Path>) -> PathBuf {
        if self.tipo == TipoAgente::ClaudeCode {
            if let Some(cofre) = pasta_cofre {
                return cofre.join(".claude").join("settings.local.json");
            }
        }
        juntar(pasta_pessoal, self.subpasta_hooks)
    }

    /// Pasta global de skills do agente.
    pub fn pasta_skills(&self, pasta_pessoal: &Path) -> PathBuf {
        if self.subpasta_skills.is_empty() {
            self.pasta_dados(pasta_pessoal).join("skills")
        } else {
            juntar(pasta_pessoal, self.subpasta_skills)
        }
    }

    /// Pasta principal de projetos / transcripts do agente.
    pub fn pasta_projetos(&self, pasta_pessoal: &Path) -> PathBuf {
        juntar(pasta_pessoal, self.subpasta_projetos)
    }
}

impl TipoAgente {
    /// Todos os agentes, o Claude Code primeiro.
    pub const TODOS: [TipoAgente; 4] = [
        TipoAgente::ClaudeCode,
        TipoAgente::Antigravity,
        TipoAgente::GrokBuild,
        TipoAgente::Codex,
    ];

    /// Descritor canônico deste agente.
    pub fn descritor(&self) -> &'static DescritorAgente {
        match self {
            TipoAgente::ClaudeCode => &DESCRITORES[0],
            TipoAgente::Antigravity => &DESCRITORES[1],
            TipoAgente::GrokBuild => &DESCRITORES[2],
            TipoAgente::Codex => &DESCRITORES[3],
        }
    }

    /// Identificador estável usado nos clientes e na interface.
    pub fn id(&self) -> &'static str {
        self.descritor().id
    }

    /// Nome para mostrar ao usuário.
    pub fn nome(&self) -> &'static str {
        self.descritor().nome
    }

    /// Agente a partir do identificador.
    pub fn de_id(id: &str) -> Option<TipoAgente> {
        DESCRITORES.iter().find(|d| d.id == id).map(|d| d.tipo)
    }

    /// Chave que guarda a URL do servidor no arquivo do agente.
    pub fn chave_url(&self) -> &'static str {
        self.descritor().chave_url
    }

    /// O app cria a própria entrada no arquivo do agente (não depende de uma entrada anterior do
    /// plugin do Obsidian, que está descontinuado). Vale para todos os agentes (LANC-4): uma máquina
    /// nova conecta o Claude Code, o Antigravity, o Grok Build e o Codex do zero, e não há token antigo do
    /// plugin a guardar.
    pub fn cria_entrada(&self) -> bool {
        true
    }

    /// Pasta de dados do agente relativa à pasta pessoal.
    pub fn pasta_dados(&self, pasta_pessoal: &Path) -> PathBuf {
        self.descritor().pasta_dados(pasta_pessoal)
    }

    /// Arquivo de configuração MCP do agente.
    pub fn caminho_mcp(&self, pasta_pessoal: &Path) -> PathBuf {
        self.descritor().caminho_mcp(pasta_pessoal)
    }

    /// Arquivo de hooks do agente (para Claude Code com cofre informado, aponta para `settings.local.json`).
    pub fn caminho_hooks(&self, pasta_pessoal: &Path, pasta_cofre: Option<&Path>) -> PathBuf {
        self.descritor().caminho_hooks(pasta_pessoal, pasta_cofre)
    }

    /// Pasta global de skills do agente.
    pub fn pasta_skills(&self, pasta_pessoal: &Path) -> PathBuf {
        self.descritor().pasta_skills(pasta_pessoal)
    }

    /// Pasta de projetos / transcripts do agente.
    pub fn pasta_projetos(&self, pasta_pessoal: &Path) -> PathBuf {
        self.descritor().pasta_projetos(pasta_pessoal)
    }
}

/// Devolve as pastas existentes do Antigravity dentro de `<pasta_pessoal>/.gemini`.
pub fn homes_antigravity(pasta_pessoal: &Path) -> Vec<PathBuf> {
    let gemini = pasta_pessoal.join(".gemini");
    NOMES_HOMES_ANTIGRAVITY
        .iter()
        .map(|nome| gemini.join(nome))
        .filter(|p| p.is_dir())
        .collect()
}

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
/// Devolve Claude Code, Antigravity, Grok Build e Codex, nessa ordem.
pub fn detectar_em(pasta_pessoal: &Path) -> Vec<Agente> {
    DESCRITORES
        .iter()
        .map(|d| {
            let pasta = d.pasta_dados(pasta_pessoal);
            Agente {
                nome: d.nome.to_string(),
                encontrado: pasta.is_dir(),
                caminho: pasta.display().to_string(),
            }
        })
        .collect()
}

/// Verifica os agentes na pasta pessoal do usuário.
/// Se a pasta pessoal não puder ser descoberta, devolve os agentes como não encontrados.
pub fn detectar() -> Vec<Agente> {
    match dirs::home_dir() {
        Some(pasta) => detectar_em(&pasta),
        None => DESCRITORES
            .iter()
            .map(|d| Agente {
                nome: d.nome.to_string(),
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
        assert_eq!(agentes.len(), 4);
        assert_eq!(agentes[0].nome, "Claude Code");
        assert!(!agentes[0].encontrado);
        assert_eq!(agentes[1].nome, "Antigravity");
        assert!(!agentes[1].encontrado);
        assert_eq!(agentes[2].nome, "Grok Build");
        assert!(!agentes[2].encontrado);
        assert_eq!(agentes[3].nome, "Codex");
        assert!(!agentes[3].encontrado);
    }

    #[test]
    fn encontra_codex_pela_pasta_codex() {
        let pasta = tempfile::tempdir().unwrap();
        std::fs::create_dir(pasta.path().join(".codex")).unwrap();
        let agentes = detectar_em(pasta.path());
        assert!(!agentes[0].encontrado && !agentes[1].encontrado && !agentes[2].encontrado);
        assert!(agentes[3].encontrado);
        assert!(agentes[3].caminho.ends_with(".codex"));
    }

    #[test]
    fn codex_tem_caminhos_canonicos_proprios() {
        let home = Path::new("/tmp/home");
        let codex = TipoAgente::Codex;
        assert_eq!(codex.id(), "codex");
        assert_eq!(TipoAgente::de_id("codex"), Some(codex));
        assert_eq!(codex.pasta_dados(home), home.join(".codex"));
        assert_eq!(
            codex.caminho_mcp(home),
            home.join(".codex").join("config.toml")
        );
        assert_eq!(
            codex.caminho_hooks(home, Some(Path::new("/tmp/cofre"))),
            home.join(".codex").join("hooks.json")
        );
        assert_eq!(
            codex.pasta_skills(home),
            home.join(".agents").join("skills")
        );
        assert_eq!(
            codex.pasta_projetos(home),
            home.join(".codex").join("sessions")
        );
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

    #[test]
    fn descritores_expoem_caminhos_canonicos_dos_agentes() {
        let home = Path::new("/tmp/home");
        let cofre = Path::new("/tmp/cofre");
        assert_eq!(
            TipoAgente::ClaudeCode.pasta_skills(home),
            home.join(".claude").join("skills")
        );
        assert_eq!(
            TipoAgente::Antigravity.pasta_skills(home),
            home.join(".gemini").join("antigravity").join("skills")
        );
        assert_eq!(
            TipoAgente::GrokBuild.pasta_skills(home),
            home.join(".cursor").join("skills")
        );
        assert_eq!(
            TipoAgente::ClaudeCode.caminho_hooks(home, Some(cofre)),
            cofre.join(".claude").join("settings.local.json")
        );
        assert_eq!(
            TipoAgente::ClaudeCode.caminho_hooks(home, None),
            home.join(".claude").join("settings.json")
        );
        assert_eq!(
            TipoAgente::Antigravity.caminho_hooks(home, None),
            home.join(".gemini").join("config").join("hooks.json")
        );
        assert_eq!(
            TipoAgente::GrokBuild.caminho_hooks(home, None),
            home.join(".cursor").join("hooks.json")
        );
        assert_eq!(
            TipoAgente::GrokBuild.pasta_projetos(home),
            home.join(".cursor").join("projects")
        );
    }

    #[test]
    fn homes_antigravity_lista_variacoes_existentes() {
        let home = tempfile::tempdir().unwrap();
        assert!(homes_antigravity(home.path()).is_empty());
        std::fs::create_dir_all(home.path().join(".gemini").join("antigravity")).unwrap();
        std::fs::create_dir_all(home.path().join(".gemini").join("antigravity-ide")).unwrap();
        let achadas = homes_antigravity(home.path());
        assert_eq!(achadas.len(), 2);
    }
}
