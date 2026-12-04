//! Contrato entre o Core e um módulo opcional (ADR 0028).
//!
//! O módulo roda num processo filho. A conversa é JSON-RPC 2.0, uma mensagem por linha.
//! O módulo só pede ao Core o que declarou em `capacidades`.

use serde::{Deserialize, Serialize};
use serde_json::Value;

/// Versão do protocolo que este crate fala.
pub const PROTOCOLO: u32 = 1;

/// Capacidades que um módulo pode pedir. O texto é o que vai no `modulo.json`.
pub const CAPACIDADES: &[&str] = &[
    "cofre.leitura",
    "cofre.escrita",
    "busca.consultar",
    "logs.leitura",
    "logs.escrita_ia_local",
    "mcp.chamar_tool",
    "janelas.flutuante",
    "hook.dica_pretool",
    "ui.slot",
];

/// Catálogo publicado (baixado só quando a pessoa pede).
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct CatalogoRemoto {
    pub versao_catalogo: u32,
    pub modulos: Vec<EntradaCatalogo>,
}

/// Um módulo anunciado no catálogo.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct EntradaCatalogo {
    pub id: String,
    pub nome: String,
    pub descricao: String,
    pub versao: String,
    pub core_minimo: String,
    #[serde(default)]
    pub tem_tools_ia: bool,
    #[serde(default)]
    pub capacidades: Vec<String>,
    pub url_zip: String,
    pub tamanho_bytes: u64,
    pub sha256: String,
    #[serde(default)]
    pub notas_versao: String,
}

/// Tool declarada no manifesto.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct ToolManifesto {
    pub id: String,
    #[serde(default)]
    pub resumo: String,
    #[serde(default)]
    pub schema: Option<Value>,
    /// Entra no `tools/list` quando o módulo está instalado.
    #[serde(default = "expor_padrao")]
    pub expor: bool,
}

fn expor_padrao() -> bool {
    true
}

/// Entrevista obrigatória quando o módulo tem tools de IA.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct EntrevistaManifesto {
    pub skill_id: String,
    pub arquivo_skill: String,
    pub arquivo_questionario: String,
    #[serde(default)]
    pub palavras_destrave: Vec<String>,
}

/// Onde a interface do módulo aparece.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Default)]
pub struct UiManifesto {
    #[serde(default)]
    pub entry: Option<String>,
    #[serde(default)]
    pub css: Option<String>,
    #[serde(default)]
    pub item_barra_lateral: Option<String>,
    #[serde(default)]
    pub slots: Vec<String>,
}

/// `modulo.json` dentro do pacote instalado.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct Manifesto {
    pub id: String,
    pub nome: String,
    pub versao: String,
    #[serde(default)]
    pub descricao: String,
    pub protocolo: u32,
    /// Caminho do executável relativo à pasta do módulo.
    pub executavel: String,
    /// `demanda` (padrão) ou `abertura`.
    #[serde(default = "inicio_padrao")]
    pub inicio: String,
    #[serde(default)]
    pub tem_tools_ia: bool,
    #[serde(default)]
    pub capacidades: Vec<String>,
    #[serde(default)]
    pub tools: Vec<ToolManifesto>,
    #[serde(default)]
    pub entrevista: Option<EntrevistaManifesto>,
    #[serde(default)]
    pub ui: UiManifesto,
}

fn inicio_padrao() -> String {
    "demanda".to_string()
}

/// Erro de contrato, antes de qualquer processo subir.
#[derive(Debug, thiserror::Error, PartialEq, Eq)]
pub enum ErroContrato {
    #[error("O id do módulo só pode ter letras minúsculas, dígitos e hífen.")]
    IdInvalido,
    #[error("O protocolo {0} não é o protocolo {esperado} deste app.", esperado = PROTOCOLO)]
    Protocolo(u32),
    #[error("A capacidade \"{0}\" não existe.")]
    CapacidadeDesconhecida(String),
    #[error("O executável precisa ser um caminho dentro da pasta do módulo.")]
    ExecutavelInvalido,
    #[error("Módulo com tools de IA precisa da entrevista no manifesto.")]
    EntrevistaObrigatoria,
    #[error("O início do módulo precisa ser \"demanda\" ou \"abertura\".")]
    InicioInvalido,
}

/// O id serve como nome de pasta.
pub fn id_valido(id: &str) -> bool {
    let mut chars = id.chars();
    match chars.next() {
        Some(c) if c.is_ascii_lowercase() || c.is_ascii_digit() => {}
        _ => return false,
    }
    id.len() <= 64 && chars.all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-')
}

/// Confere o manifesto antes de gravar ou de subir o processo.
pub fn validar_manifesto(manifesto: &Manifesto) -> Result<(), ErroContrato> {
    if !id_valido(&manifesto.id) {
        return Err(ErroContrato::IdInvalido);
    }
    if manifesto.protocolo != PROTOCOLO {
        return Err(ErroContrato::Protocolo(manifesto.protocolo));
    }
    if manifesto.inicio != "demanda" && manifesto.inicio != "abertura" {
        return Err(ErroContrato::InicioInvalido);
    }
    if !caminho_relativo_seguro(&manifesto.executavel) {
        return Err(ErroContrato::ExecutavelInvalido);
    }
    for capacidade in &manifesto.capacidades {
        if !CAPACIDADES.contains(&capacidade.as_str()) {
            return Err(ErroContrato::CapacidadeDesconhecida(capacidade.clone()));
        }
    }
    if manifesto.tem_tools_ia && manifesto.entrevista.is_none() {
        return Err(ErroContrato::EntrevistaObrigatoria);
    }
    Ok(())
}

/// Caminho relativo, sem `..` e sem raiz. Vale para executável, skill e entradas do zip.
pub fn caminho_relativo_seguro(caminho: &str) -> bool {
    if caminho.is_empty() || caminho.contains('\\') {
        return false;
    }
    let mut partes = caminho.split('/');
    partes.clone().next().is_some_and(|p| !p.is_empty())
        && partes.all(|parte| !parte.is_empty() && parte != "." && parte != "..")
}

#[cfg(test)]
mod testes {
    use super::*;

    fn manifesto() -> Manifesto {
        Manifesto {
            id: "eco".into(),
            nome: "Eco".into(),
            versao: "0.1.0".into(),
            descricao: String::new(),
            protocolo: PROTOCOLO,
            executavel: "eco.exe".into(),
            inicio: "demanda".into(),
            tem_tools_ia: false,
            capacidades: vec!["cofre.leitura".into()],
            tools: Vec::new(),
            entrevista: None,
            ui: UiManifesto::default(),
        }
    }

    #[test]
    fn aceita_manifesto_minimo() {
        assert!(validar_manifesto(&manifesto()).is_ok());
    }

    #[test]
    fn recusa_caminho_que_escapa_da_pasta() {
        let mut m = manifesto();
        m.executavel = "../eco.exe".into();
        assert_eq!(validar_manifesto(&m), Err(ErroContrato::ExecutavelInvalido));
        assert!(!caminho_relativo_seguro("/abs/eco.exe"));
    }

    #[test]
    fn tools_de_ia_exigem_entrevista() {
        let mut m = manifesto();
        m.tem_tools_ia = true;
        assert_eq!(
            validar_manifesto(&m),
            Err(ErroContrato::EntrevistaObrigatoria)
        );
    }
}
