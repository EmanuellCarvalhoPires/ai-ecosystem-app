//! Ditado por voz (AIE-67): preferências (`ditado.json` na pasta de dados) e integração com o
//! Handy, o app de código aberto de fala para texto (https://github.com/cjpais/Handy).
//!
//! O Handy não tem servidor nem API: ele é controlado pela linha de comando de uma instância
//! que já esteja rodando (`--toggle-transcription` inicia ou para a gravação, `--cancel`
//! descarta; se o Handy estiver fechado, `--toggle-transcription` abre e já grava) e cola o
//! texto transcrito no campo que estiver com o foco. Tudo roda local, no computador da pessoa.
//! O app só localiza o `handy.exe` e dispara esses comandos; o áudio nunca passa por aqui.

use std::ffi::OsString;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

use serde::{Deserialize, Serialize};

use crate::pastas::gravar_atomico;

/// Arquivo das preferências do ditado dentro da pasta de dados.
pub const ARQUIVO_DITADO: &str = "ditado.json";

/// Nome do executável do Handy no Windows.
pub const EXECUTAVEL_HANDY: &str = "handy.exe";

/// Preferências do ditado por voz.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct ConfigDitado {
    /// Mostra os botões de ditado nos campos de texto (padrão: sim).
    #[serde(default = "verdadeiro")]
    pub botoes_visiveis: bool,
    /// Caminho do `handy.exe` escolhido pela pessoa; vazio: o app procura nos lugares usuais.
    #[serde(default)]
    pub handy_caminho: Option<String>,
}

fn verdadeiro() -> bool {
    true
}

impl Default for ConfigDitado {
    fn default() -> Self {
        Self {
            botoes_visiveis: true,
            handy_caminho: None,
        }
    }
}

impl ConfigDitado {
    /// Lê as preferências; sem arquivo (ou com arquivo ilegível), devolve as padrão.
    pub fn carregar(pasta_dados: &Path) -> Self {
        std::fs::read(pasta_dados.join(ARQUIVO_DITADO))
            .ok()
            .and_then(|bytes| serde_json::from_slice(&bytes).ok())
            .unwrap_or_default()
    }

    /// Grava as preferências de forma atômica.
    pub fn salvar(&self, pasta_dados: &Path) -> Result<(), String> {
        let json = serde_json::to_vec_pretty(self).map_err(|e| e.to_string())?;
        gravar_atomico(&pasta_dados.join(ARQUIVO_DITADO), &json).map_err(|e| e.to_string())
    }
}

/// Comando enviado ao Handy que já esteja rodando (ou que será aberto por ele).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AcaoHandy {
    /// Inicia a gravação; chamado de novo, para e transcreve (`--toggle-transcription`).
    Alternar,
    /// Descarta a gravação em andamento, sem transcrever (`--cancel`).
    Cancelar,
}

impl AcaoHandy {
    /// Argumento de linha de comando documentado no README do Handy.
    pub fn argumento(self) -> &'static str {
        match self {
            Self::Alternar => "--toggle-transcription",
            Self::Cancelar => "--cancel",
        }
    }

    /// Lê a ação enviada pela interface (`alternar` ou `cancelar`).
    pub fn do_texto(texto: &str) -> Option<Self> {
        match texto {
            "alternar" => Some(Self::Alternar),
            "cancelar" => Some(Self::Cancelar),
            _ => None,
        }
    }
}

/// Lugares usuais do `handy.exe` no Windows, na ordem de preferência: a instalação por usuário
/// (padrão do instalador do Tauri), a por máquina e as pastas do `PATH`. `variavel` lê uma
/// variável de ambiente (injetável nos testes).
pub fn candidatos_handy(variavel: &dyn Fn(&str) -> Option<OsString>) -> Vec<PathBuf> {
    let mut lista = Vec::new();
    if let Some(local) = variavel("LOCALAPPDATA") {
        let local = PathBuf::from(local);
        lista.push(local.join("Handy").join(EXECUTAVEL_HANDY));
        lista.push(local.join("Programs").join("Handy").join(EXECUTAVEL_HANDY));
    }
    for nome in ["ProgramFiles", "ProgramFiles(x86)"] {
        if let Some(pasta) = variavel(nome) {
            lista.push(PathBuf::from(pasta).join("Handy").join(EXECUTAVEL_HANDY));
        }
    }
    if let Some(caminho) = variavel("PATH") {
        for pasta in std::env::split_paths(&caminho) {
            if !pasta.as_os_str().is_empty() {
                lista.push(pasta.join(EXECUTAVEL_HANDY));
            }
        }
    }
    lista
}

/// Acha o `handy.exe`: primeiro o caminho escolhido pela pessoa; depois os candidatos usuais.
/// `existe` diz se um caminho é um arquivo (injetável nos testes).
pub fn localizar_handy(
    manual: Option<&str>,
    candidatos: &[PathBuf],
    existe: &dyn Fn(&Path) -> bool,
) -> Option<PathBuf> {
    if let Some(texto) = manual.map(str::trim).filter(|t| !t.is_empty()) {
        let caminho = PathBuf::from(texto);
        if existe(&caminho) {
            return Some(caminho);
        }
    }
    candidatos.iter().find(|c| existe(c)).cloned()
}

/// Localiza o Handy neste computador com o ambiente real.
pub fn localizar_handy_no_sistema(manual: Option<&str>) -> Option<PathBuf> {
    let candidatos = candidatos_handy(&|nome| std::env::var_os(nome));
    localizar_handy(manual, &candidatos, &|c| c.is_file())
}

/// Linha de comando do Handy para uma ação: o executável e o argumento.
pub fn comando_handy(executavel: &Path, acao: AcaoHandy) -> Command {
    let mut comando = Command::new(executavel);
    comando
        .arg(acao.argumento())
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null());
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        // CREATE_NO_WINDOW: o Handy é um app de janela, mas isto evita qualquer console avulso.
        comando.creation_flags(0x0800_0000);
    }
    comando
}

/// Envia a ação ao Handy sem esperar: com o Handy já aberto, a segunda instância repassa o
/// argumento à primeira e sai; com o Handy fechado, `Alternar` o abre e já grava.
pub fn acionar_handy(executavel: &Path, acao: AcaoHandy) -> Result<(), String> {
    comando_handy(executavel, acao)
        .spawn()
        .map(drop)
        .map_err(|e| {
            format!(
                "Não foi possível executar o Handy ({}): {e}",
                executavel.display()
            )
        })
}

/// Abre o Handy (sem argumentos) para a pessoa configurar o atalho e baixar um modelo.
pub fn abrir_handy(executavel: &Path) -> Result<(), String> {
    let mut comando = Command::new(executavel);
    comando
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null());
    comando.spawn().map(drop).map_err(|e| {
        format!(
            "Não foi possível abrir o Handy ({}): {e}",
            executavel.display()
        )
    })
}

#[cfg(test)]
mod testes {
    use super::*;

    fn ambiente(nome: &str) -> Option<OsString> {
        match nome {
            "LOCALAPPDATA" => Some(OsString::from(r"C:\Users\Ana\AppData\Local")),
            "ProgramFiles" => Some(OsString::from(r"C:\Program Files")),
            "PATH" => Some(OsString::from(r"C:\Ferramentas;C:\Outra")),
            _ => None,
        }
    }

    #[test]
    fn config_padrao_mostra_botoes_e_nao_fixa_caminho() {
        let c = ConfigDitado::default();
        assert!(c.botoes_visiveis);
        assert!(c.handy_caminho.is_none());
    }

    #[test]
    fn config_ilegivel_volta_ao_padrao_e_salva_e_le() {
        let pasta = tempfile::tempdir().unwrap();
        std::fs::write(pasta.path().join(ARQUIVO_DITADO), b"nao e json").unwrap();
        assert_eq!(
            ConfigDitado::carregar(pasta.path()),
            ConfigDitado::default()
        );

        let nova = ConfigDitado {
            botoes_visiveis: false,
            handy_caminho: Some(r"D:\Apps\Handy\handy.exe".into()),
        };
        nova.salvar(pasta.path()).unwrap();
        assert_eq!(ConfigDitado::carregar(pasta.path()), nova);
    }

    #[test]
    fn config_com_campos_faltando_usa_padroes() {
        let pasta = tempfile::tempdir().unwrap();
        std::fs::write(pasta.path().join(ARQUIVO_DITADO), b"{}").unwrap();
        let c = ConfigDitado::carregar(pasta.path());
        assert!(c.botoes_visiveis);
    }

    #[test]
    fn argumentos_sao_os_do_readme_do_handy() {
        assert_eq!(AcaoHandy::Alternar.argumento(), "--toggle-transcription");
        assert_eq!(AcaoHandy::Cancelar.argumento(), "--cancel");
        assert_eq!(AcaoHandy::do_texto("alternar"), Some(AcaoHandy::Alternar));
        assert_eq!(AcaoHandy::do_texto("cancelar"), Some(AcaoHandy::Cancelar));
        assert_eq!(AcaoHandy::do_texto("rm -rf"), None);
    }

    #[test]
    fn candidatos_seguem_a_ordem_de_preferencia() {
        let c = candidatos_handy(&ambiente);
        assert_eq!(
            c[0],
            PathBuf::from(r"C:\Users\Ana\AppData\Local")
                .join("Handy")
                .join("handy.exe")
        );
        assert_eq!(
            c[1],
            PathBuf::from(r"C:\Users\Ana\AppData\Local")
                .join("Programs")
                .join("Handy")
                .join("handy.exe")
        );
        assert_eq!(
            c[2],
            PathBuf::from(r"C:\Program Files")
                .join("Handy")
                .join("handy.exe")
        );
        assert!(c
            .iter()
            .any(|p| p.ends_with("handy.exe") && p.starts_with(r"C:\Ferramentas")));
    }

    #[test]
    fn sem_variaveis_nao_ha_candidatos() {
        assert!(candidatos_handy(&|_| None).is_empty());
    }

    #[test]
    fn caminho_manual_vence_os_candidatos() {
        let manual = PathBuf::from(r"D:\Handy\handy.exe");
        let candidatos = candidatos_handy(&ambiente);
        let achado = localizar_handy(Some(r"D:\Handy\handy.exe"), &candidatos, &|_| true);
        assert_eq!(achado, Some(manual));
    }

    #[test]
    fn caminho_manual_inexistente_cai_nos_candidatos() {
        let candidatos = candidatos_handy(&ambiente);
        let esperado = candidatos[1].clone();
        let achado = localizar_handy(Some(r"D:\Sumiu\handy.exe"), &candidatos, &|c| c == esperado);
        assert_eq!(achado, Some(esperado));
    }

    #[test]
    fn manual_vazio_e_ignorado_e_nada_encontrado_devolve_none() {
        let candidatos = candidatos_handy(&ambiente);
        assert_eq!(localizar_handy(Some("   "), &candidatos, &|_| false), None);
        assert_eq!(localizar_handy(None, &[], &|_| true), None);
    }

    #[test]
    fn comando_leva_o_argumento_da_acao() {
        let comando = comando_handy(Path::new("handy.exe"), AcaoHandy::Cancelar);
        let args: Vec<_> = comando.get_args().collect();
        assert_eq!(args, vec!["--cancel"]);
    }

    #[test]
    fn executavel_inexistente_da_erro_claro() {
        let erro =
            acionar_handy(Path::new("Z:\\nao-existe\\handy.exe"), AcaoHandy::Alternar).unwrap_err();
        assert!(erro.contains("Não foi possível executar o Handy"));
    }
}
