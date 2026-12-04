//! Atualização pelo instalador NSIS (Configurações > Atualização).
//!
//! O app guarda o caminho do instalador (`...-setup.exe`). Ao atualizar, grava um script do
//! PowerShell na pasta de dados e o dispara num processo oculto e independente: ele espera o app
//! fechar, roda o instalador em modo silencioso (`/S`) e reabre o app instalado. Se a instalação
//! falhar, reabre o executável antigo. O resultado fica em `atualizacao-resultado.json`, que a
//! seção mostra na próxima vez que o app abre.

use std::path::{Path, PathBuf};
use std::time::SystemTime;

use ai_ecosystem_core::pastas;
use serde::{Deserialize, Serialize};
use tauri::AppHandle;

use super::texto;

/// Nome do app no registro de desinstalação do Windows (o `productName` do tauri.conf.json).
const NOME_NO_REGISTRO: &str = "AI Ecosystem";
/// Configuração da seção (caminho do instalador), na pasta de dados.
const ARQUIVO_CONFIG: &str = "atualizacao.json";
/// Resultado da última atualização, gravado pelo script.
const ARQUIVO_RESULTADO: &str = "atualizacao-resultado.json";
/// Script gravado a cada atualização.
const ARQUIVO_SCRIPT: &str = "atualizar-app.ps1";

/// Script que espera o app fechar, instala em silêncio e reabre o app.
const SCRIPT: &str = r#"param([int]$IdProcesso, [string]$Instalador, [string]$ExeAtual, [string]$Resultado, [string]$NomeApp)
$ErrorActionPreference = 'Continue'
function Gravar([bool]$Ok, [string]$Mensagem, [string]$Exe) {
  $json = @{ ok = $Ok; mensagem = $Mensagem; quando = (Get-Date).ToString('o'); exe = $Exe } | ConvertTo-Json
  [System.IO.File]::WriteAllText($Resultado, $json)
}
function ExeInstalado {
  $raizes = @('HKCU:\Software\Microsoft\Windows\CurrentVersion\Uninstall',
              'HKLM:\Software\Microsoft\Windows\CurrentVersion\Uninstall',
              'HKLM:\Software\WOW6432Node\Microsoft\Windows\CurrentVersion\Uninstall')
  foreach ($raiz in $raizes) {
    if (-not (Test-Path $raiz)) { continue }
    foreach ($chave in Get-ChildItem $raiz -ErrorAction SilentlyContinue) {
      $p = Get-ItemProperty $chave.PSPath -ErrorAction SilentlyContinue
      if ($p.DisplayName -eq $NomeApp -and $p.DisplayIcon) {
        $exe = ($p.DisplayIcon -split ',')[0].Trim('"')
        if (Test-Path -LiteralPath $exe) { return $exe }
      }
    }
  }
  return $null
}
# 1. Espera o app fechar (ele salva as notas antes).
$fechou = $true
try { Wait-Process -Id $IdProcesso -Timeout 90 -ErrorAction Stop } catch [System.TimeoutException] { $fechou = $false } catch { }
if (-not $fechou -and (Get-Process -Id $IdProcesso -ErrorAction SilentlyContinue)) {
  Gravar $false 'O app não fechou em 90 segundos; a atualização foi cancelada.' $ExeAtual
  exit 1
}
Start-Sleep -Milliseconds 500
# 2. Instala em silêncio.
$codigo = -1
try {
  $proc = Start-Process -FilePath $Instalador -ArgumentList '/S' -Wait -PassThru -ErrorAction Stop
  $codigo = $proc.ExitCode
} catch {
  Gravar $false ("Não foi possível rodar o instalador: " + $_.Exception.Message) $ExeAtual
  Start-Process -FilePath $ExeAtual
  exit 1
}
if ($codigo -ne 0) {
  Gravar $false ("O instalador terminou com o código $codigo.") $ExeAtual
  Start-Process -FilePath $ExeAtual
  exit 1
}
# 3. Reabre o app instalado.
$exe = ExeInstalado
if (-not $exe) {
  Gravar $false 'O instalador terminou, mas o app instalado não foi encontrado no registro do Windows.' $ExeAtual
  Start-Process -FilePath $ExeAtual
  exit 1
}
Gravar $true 'Atualização instalada.' $exe
Start-Process -FilePath $exe
"#;

#[derive(Debug, Default, Serialize, Deserialize)]
struct ConfigAtualizacao {
    #[serde(default)]
    instalador: Option<String>,
}

/// Resultado da última atualização, como o script grava.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub(crate) struct ResultadoAtualizacao {
    ok: bool,
    mensagem: String,
    quando: String,
    #[serde(default)]
    exe: Option<String>,
}

/// O que a seção Atualização mostra.
#[derive(Debug, Serialize)]
pub(crate) struct EstadoAtualizacao {
    /// Versão do app em execução.
    versao: String,
    /// Executável em execução.
    exe_atual: String,
    /// Data de geração (modificação) do executável em execução, RFC 3339.
    exe_atual_gerado: Option<String>,
    /// Executável do app instalado pelo instalador (registro do Windows), se houver.
    exe_instalado: Option<String>,
    /// O app em execução é o instalado.
    rodando_instalado: bool,
    /// Instalador configurado.
    instalador: Option<String>,
    /// O instalador configurado existe no disco.
    instalador_existe: bool,
    /// Data de geração do instalador, RFC 3339.
    instalador_gerado: Option<String>,
    /// O instalador foi gerado depois do executável em execução.
    instalador_mais_novo: bool,
    /// Instalador encontrado ao lado do executável (build local), sugerido quando nada foi escolhido.
    instalador_sugerido: Option<String>,
    /// Resultado da última atualização.
    ultimo_resultado: Option<ResultadoAtualizacao>,
}

fn caminho_dados(nome: &str) -> PathBuf {
    pastas::pasta_dados().join(nome)
}

fn ler_config() -> ConfigAtualizacao {
    std::fs::read_to_string(caminho_dados(ARQUIVO_CONFIG))
        .ok()
        .and_then(|t| serde_json::from_str(&t).ok())
        .unwrap_or_default()
}

fn gravar_config(config: &ConfigAtualizacao) -> Result<(), String> {
    let pasta = pastas::pasta_dados();
    pastas::garantir_pasta(&pasta).map_err(texto)?;
    let json = serde_json::to_vec_pretty(config).map_err(texto)?;
    pastas::gravar_atomico(&pasta.join(ARQUIVO_CONFIG), &json).map_err(texto)
}

fn ler_resultado() -> Option<ResultadoAtualizacao> {
    let bruto = std::fs::read_to_string(caminho_dados(ARQUIVO_RESULTADO)).ok()?;
    serde_json::from_str(bruto.trim_start_matches('\u{feff}')).ok()
}

fn modificado(caminho: &Path) -> Option<SystemTime> {
    std::fs::metadata(caminho).and_then(|m| m.modified()).ok()
}

fn rfc3339(momento: SystemTime) -> String {
    chrono::DateTime::<chrono::Local>::from(momento).to_rfc3339()
}

/// Mesmo arquivo, ignorando maiúsculas e separadores (Windows).
fn mesmo_caminho(a: &Path, b: &Path) -> bool {
    let normalizar = |p: &Path| p.to_string_lossy().replace('/', "\\").to_lowercase();
    normalizar(a) == normalizar(b)
}

/// Primeiro `*-setup.exe` em `<pasta do exe>/bundle/nsis` (build local do `tauri build`).
fn instalador_ao_lado(exe: &Path) -> Option<PathBuf> {
    let pasta = exe.parent()?.join("bundle").join("nsis");
    let mut achados: Vec<PathBuf> = std::fs::read_dir(pasta)
        .ok()?
        .filter_map(|e| e.ok().map(|e| e.path()))
        .filter(|p| {
            p.file_name()
                .map(|n| n.to_string_lossy().to_lowercase().ends_with("-setup.exe"))
                .unwrap_or(false)
        })
        .collect();
    achados.sort_by_key(|p| std::cmp::Reverse(modificado(p)));
    achados.into_iter().next()
}

/// Executável instalado, pelo `DisplayIcon` da chave de desinstalação do Windows.
#[cfg(windows)]
fn exe_instalado() -> Option<PathBuf> {
    use std::os::windows::process::CommandExt;
    const CREATE_NO_WINDOW: u32 = 0x0800_0000;
    for raiz in [
        r"HKCU\Software\Microsoft\Windows\CurrentVersion\Uninstall",
        r"HKLM\Software\Microsoft\Windows\CurrentVersion\Uninstall",
    ] {
        let chave = format!(r"{raiz}\{NOME_NO_REGISTRO}");
        let saida = std::process::Command::new("reg")
            .args(["query", &chave, "/v", "DisplayIcon"])
            .creation_flags(CREATE_NO_WINDOW)
            .output()
            .ok()?;
        if !saida.status.success() {
            continue;
        }
        let texto = String::from_utf8_lossy(&saida.stdout);
        for linha in texto.lines() {
            if let Some(pos) = linha.find("REG_SZ") {
                let valor = linha[pos + "REG_SZ".len()..].trim();
                let exe = valor
                    .split(',')
                    .next()
                    .unwrap_or(valor)
                    .trim_matches('"')
                    .trim();
                let caminho = PathBuf::from(exe);
                if caminho.is_file() {
                    return Some(caminho);
                }
            }
        }
    }
    None
}

#[cfg(not(windows))]
fn exe_instalado() -> Option<PathBuf> {
    None
}

fn montar_estado(app: &AppHandle) -> Result<EstadoAtualizacao, String> {
    let exe_atual = std::env::current_exe().map_err(texto)?;
    let gerado_atual = modificado(&exe_atual);
    let instalado = exe_instalado();
    let rodando_instalado = instalado
        .as_deref()
        .map(|i| mesmo_caminho(i, &exe_atual))
        .unwrap_or(false);
    let instalador = ler_config().instalador.filter(|s| !s.trim().is_empty());
    let caminho_instalador = instalador.as_deref().map(PathBuf::from);
    let instalador_existe = caminho_instalador
        .as_deref()
        .map(Path::is_file)
        .unwrap_or(false);
    let gerado_instalador = caminho_instalador.as_deref().and_then(modificado);
    let instalador_mais_novo = match (gerado_instalador, gerado_atual) {
        (Some(i), Some(a)) => instalador_existe && i > a,
        _ => false,
    };
    let instalador_sugerido = if instalador.is_none() {
        instalador_ao_lado(&exe_atual).map(|p| p.to_string_lossy().into_owned())
    } else {
        None
    };
    Ok(EstadoAtualizacao {
        versao: app.package_info().version.to_string(),
        exe_atual: exe_atual.to_string_lossy().into_owned(),
        exe_atual_gerado: gerado_atual.map(rfc3339),
        exe_instalado: instalado.map(|p| p.to_string_lossy().into_owned()),
        rodando_instalado,
        instalador,
        instalador_existe,
        instalador_gerado: gerado_instalador.map(rfc3339),
        instalador_mais_novo,
        instalador_sugerido,
        ultimo_resultado: ler_resultado(),
    })
}

#[tauri::command]
pub(crate) fn atualizacao_estado(app: AppHandle) -> Result<EstadoAtualizacao, String> {
    montar_estado(&app)
}

#[tauri::command]
pub(crate) fn atualizacao_definir_instalador(
    app: AppHandle,
    caminho: Option<String>,
) -> Result<EstadoAtualizacao, String> {
    let caminho = caminho
        .map(|c| c.trim().to_string())
        .filter(|c| !c.is_empty());
    if let Some(c) = caminho.as_deref() {
        let p = Path::new(c);
        if !p.is_file() {
            return Err("O arquivo escolhido não existe.".into());
        }
        let eh_exe = p
            .extension()
            .map(|e| e.eq_ignore_ascii_case("exe"))
            .unwrap_or(false);
        if !eh_exe {
            return Err("Escolha o instalador (.exe) gerado pela build.".into());
        }
    }
    gravar_config(&ConfigAtualizacao {
        instalador: caminho,
    })?;
    montar_estado(&app)
}

/// Dispara o script de atualização e pede ao app para salvar e fechar.
#[tauri::command]
pub(crate) async fn atualizacao_executar(app: AppHandle) -> Result<(), String> {
    let instalador = ler_config()
        .instalador
        .filter(|s| !s.trim().is_empty())
        .ok_or("Escolha o instalador antes de atualizar.")?;
    if !Path::new(&instalador).is_file() {
        return Err("O instalador escolhido não existe mais. Escolha de novo.".into());
    }
    let exe_atual = std::env::current_exe().map_err(texto)?;
    let pasta = pastas::pasta_dados();
    pastas::garantir_pasta(&pasta).map_err(texto)?;
    let script = pasta.join(ARQUIVO_SCRIPT);
    // BOM para o PowerShell 5.1 ler os acentos do script como UTF-8.
    let mut conteudo = vec![0xEF, 0xBB, 0xBF];
    conteudo.extend_from_slice(SCRIPT.as_bytes());
    pastas::gravar_atomico(&script, &conteudo).map_err(texto)?;
    let _ = std::fs::remove_file(pasta.join(ARQUIVO_RESULTADO));
    disparar(
        &script,
        &instalador,
        &exe_atual,
        &pasta.join(ARQUIVO_RESULTADO),
    )?;
    tauri::async_runtime::spawn(super::sair_pela_bandeja(app));
    Ok(())
}

#[cfg(windows)]
fn disparar(
    script: &Path,
    instalador: &str,
    exe_atual: &Path,
    resultado: &Path,
) -> Result<(), String> {
    use std::os::windows::process::CommandExt;
    const CREATE_NO_WINDOW: u32 = 0x0800_0000;
    const CREATE_NEW_PROCESS_GROUP: u32 = 0x0000_0200;
    std::process::Command::new("powershell.exe")
        .arg("-NoProfile")
        .arg("-ExecutionPolicy")
        .arg("Bypass")
        .arg("-WindowStyle")
        .arg("Hidden")
        .arg("-File")
        .arg(script)
        .arg("-IdProcesso")
        .arg(std::process::id().to_string())
        .arg("-Instalador")
        .arg(instalador)
        .arg("-ExeAtual")
        .arg(exe_atual)
        .arg("-Resultado")
        .arg(resultado)
        .arg("-NomeApp")
        .arg(NOME_NO_REGISTRO)
        .creation_flags(CREATE_NO_WINDOW | CREATE_NEW_PROCESS_GROUP)
        .spawn()
        .map(|_| ())
        .map_err(|e| format!("Não foi possível iniciar a atualização: {e}"))
}

#[cfg(not(windows))]
fn disparar(_: &Path, _: &str, _: &Path, _: &Path) -> Result<(), String> {
    Err("A atualização pelo instalador só existe no Windows.".into())
}

#[cfg(test)]
mod testes {
    use super::*;

    #[test]
    fn mesmo_caminho_ignora_caixa_e_barras() {
        assert!(mesmo_caminho(
            Path::new("C:/Users/X/AppData/Local/AI Ecosystem/app.exe"),
            Path::new(r"c:\users\x\appdata\local\ai ecosystem 2.0\APP.exe"),
        ));
        assert!(!mesmo_caminho(
            Path::new(r"C:\a\app.exe"),
            Path::new(r"C:\b\app.exe")
        ));
    }

    #[test]
    fn resultado_aceita_bom_e_exe_ausente() {
        let json =
            "\u{feff}{\"ok\":false,\"mensagem\":\"x\",\"quando\":\"2026-11-26T15:00:00-03:00\"}";
        let r: ResultadoAtualizacao =
            serde_json::from_str(json.trim_start_matches('\u{feff}')).unwrap();
        assert!(!r.ok);
        assert!(r.exe.is_none());
    }

    #[test]
    fn acha_instalador_ao_lado_do_exe() {
        let dir = tempfile::tempdir().unwrap();
        let nsis = dir.path().join("bundle").join("nsis");
        std::fs::create_dir_all(&nsis).unwrap();
        std::fs::write(nsis.join("App_0.1.0_x64-setup.exe"), b"x").unwrap();
        std::fs::write(nsis.join("leia-me.txt"), b"x").unwrap();
        let exe = dir.path().join("app.exe");
        let achado = instalador_ao_lado(&exe).unwrap();
        assert!(achado.ends_with("App_0.1.0_x64-setup.exe"));
    }
}
