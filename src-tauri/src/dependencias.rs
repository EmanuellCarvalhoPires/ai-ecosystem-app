//! Central de dependências portáteis e avisos acionáveis no sino (AIE-236 / LANC-9).
//!
//! - Git (Core): usa `ai_ecosystem_git::instalar::garantir_git` (MinGit portátil, SHA-256 fixo).
//! - Graphify (condicional): só entra na lista quando o módulo `grafo-codigo` está instalado ou
//!   quando o usuário abre um `.graphify`; instala `uv` portátil (zip com SHA-256 fixo) e
//!   `graphifyy` em `<pasta_dados>/ferramentas/` sem abrir console (`CREATE_NO_WINDOW`).

use std::collections::{HashMap, HashSet};
use std::fs::{self, File};
use std::io::{Cursor, Write};
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::{Mutex, OnceLock};
use std::time::Duration;

use ai_ecosystem_core::modulos_opcionais;
use ai_ecosystem_core::pastas::pasta_dados;
use ai_ecosystem_core::processo::sem_janela;
use serde::Serialize;
use sha2::{Digest, Sha256};
use tauri::{AppHandle, Emitter};
use zip::ZipArchive;

/// Evento emitido durante a instalação portátil de uma dependência.
pub(crate) const EVENTO_PROGRESSO: &str = "dependencia-progresso";

/// Pacote oficial do `uv` portátil (Windows x86_64) com SHA-256 fixo.
const UV_VERSAO: &str = "0.7.12";
const UV_URL_WIN_X64: &str =
    "https://github.com/astral-sh/uv/releases/download/0.7.12/uv-x86_64-pc-windows-msvc.zip";
const UV_SHA256_WIN_X64: &str = "2cf29c8ffaa2549aa0f86927b2510008e8ca3dcd2100277d86faf437382a371b";

/// Estado de uma dependência externa para o sino e telas do app.
#[derive(Debug, Clone, Serialize, PartialEq)]
pub(crate) struct EstadoDependencia {
    pub id: String,
    pub nome: String,
    pub motivo: String,
    pub obrigatoria_para: String,
    pub disponivel: bool,
    pub versao: Option<String>,
    pub caminho: Option<String>,
    pub instalavel_no_app: bool,
    pub instalando: bool,
    pub progresso: Option<f32>,
    pub etapa: Option<String>,
    pub erro: Option<String>,
}

/// Evento de progresso enviado ao frontend durante `dependencias_instalar`.
#[derive(Debug, Clone, Serialize)]
pub(crate) struct EventoProgressoDependencia {
    pub id: String,
    pub etapa: String,
    pub progresso: Option<f32>,
    pub concluido: bool,
    pub erro: Option<String>,
}

fn em_andamento() -> &'static Mutex<HashSet<String>> {
    static SET: OnceLock<Mutex<HashSet<String>>> = OnceLock::new();
    SET.get_or_init(|| Mutex::new(HashSet::new()))
}

fn ultimos_erros() -> &'static Mutex<HashMap<String, String>> {
    static MAP: OnceLock<Mutex<HashMap<String, String>>> = OnceLock::new();
    MAP.get_or_init(|| Mutex::new(HashMap::new()))
}

/// Adquire a trava de instalação para `id`. Devolve `false` se já houver uma em andamento.
pub(crate) fn adquirir_trava(id: &str) -> bool {
    let mut set = em_andamento().lock().unwrap_or_else(|e| e.into_inner());
    set.insert(id.to_string())
}

pub(crate) fn soltar_trava(id: &str) {
    let mut set = em_andamento().lock().unwrap_or_else(|e| e.into_inner());
    set.remove(id);
}

fn esta_instalando(id: &str) -> bool {
    em_andamento()
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .contains(id)
}

/// Pasta raiz de ferramentas portáteis dentro da pasta de dados (`<pasta_dados>/ferramentas`).
pub(crate) fn pasta_ferramentas(dados: &Path) -> PathBuf {
    dados.join("ferramentas")
}

/// Caminho do `graphify.exe` portátil instalado pelo app.
pub(crate) fn binario_graphify_portatil(dados: &Path) -> PathBuf {
    let nome = if cfg!(windows) {
        "graphify.exe"
    } else {
        "graphify"
    };
    pasta_ferramentas(dados)
        .join("graphify")
        .join("bin")
        .join(nome)
}

/// Caminho do `uv.exe` portátil instalado pelo app.
pub(crate) fn binario_uv_portatil(dados: &Path) -> PathBuf {
    let nome = if cfg!(windows) { "uv.exe" } else { "uv" };
    pasta_ferramentas(dados).join("uv").join(nome)
}

/// Localiza o binário do Graphify: primeiro o portátil do app, depois o `PATH`.
pub(crate) fn localizar_graphify(dados: &Path) -> Option<PathBuf> {
    let portatil = binario_graphify_portatil(dados);
    if portatil.is_file() {
        return Some(portatil);
    }
    let nomes: &[&str] = if cfg!(windows) {
        &["graphify.exe", "graphify.cmd"]
    } else {
        &["graphify"]
    };
    ai_ecosystem_core::clis::localizar(nomes, &[])
}

/// Verifica se o SHA-256 de `bytes` bate com o hash hexadecimal esperado.
pub(crate) fn conferir_sha256(bytes: &[u8], esperado_hex: &str) -> Result<(), String> {
    let calculado = hex::encode(Sha256::digest(bytes));
    if !calculado.eq_ignore_ascii_case(esperado_hex.trim()) {
        return Err(format!(
            "A verificação de integridade (SHA-256) falhou. Esperado {esperado_hex}, recebido {calculado}."
        ));
    }
    Ok(())
}

/// Extrai um arquivo `.zip` de forma segura (sem path traversal) para `destino`.
pub(crate) fn extrair_zip_seguro(bytes: &[u8], destino: &Path) -> Result<(), String> {
    let mut arquivo =
        ZipArchive::new(Cursor::new(bytes)).map_err(|e| format!("Arquivo zip inválido: {e}"))?;
    fs::create_dir_all(destino).map_err(|e| format!("Não consegui criar pasta de destino: {e}"))?;
    for i in 0..arquivo.len() {
        let mut entrada = arquivo
            .by_index(i)
            .map_err(|e| format!("Erro ao ler entrada do zip: {e}"))?;
        let Some(rel) = entrada.enclosed_name() else {
            return Err("O zip contém um caminho inválido.".to_string());
        };
        let saida = destino.join(rel);
        if entrada.is_dir() {
            fs::create_dir_all(&saida).map_err(|e| e.to_string())?;
        } else {
            if let Some(pai) = saida.parent() {
                fs::create_dir_all(pai).map_err(|e| e.to_string())?;
            }
            let mut f = File::create(&saida).map_err(|e| e.to_string())?;
            std::io::copy(&mut entrada, &mut f).map_err(|e| e.to_string())?;
            f.flush().map_err(|e| e.to_string())?;
        }
    }
    Ok(())
}

/// Lista as dependências relevantes para os recursos ativos (sem tráfego de rede).
pub(crate) fn listar_em(dados: &Path, incluir_graphify: bool) -> Vec<EstadoDependencia> {
    let erros = ultimos_erros().lock().unwrap_or_else(|e| e.into_inner());
    let mut lista = Vec::new();

    // 1. Git (Core): sistema ou MinGit portátil
    let git_caminho = ai_ecosystem_git::localizar::localizar_git_no_sistema().or_else(|| {
        let portatil = ai_ecosystem_git::localizar::binario_mingit(dados);
        portatil.is_file().then_some(portatil)
    });
    lista.push(EstadoDependencia {
        id: "git".to_string(),
        nome: "Git".to_string(),
        motivo: "Necessário para versionar pastas, ver histórico e sincronizar repositórios."
            .to_string(),
        obrigatoria_para: "Módulo Git".to_string(),
        disponivel: git_caminho.is_some(),
        versao: None,
        caminho: git_caminho.map(|p| p.display().to_string()),
        instalavel_no_app: true,
        instalando: esta_instalando("git"),
        progresso: None,
        etapa: None,
        erro: erros.get("git").cloned(),
    });

    // 2. Graphify (condicional: só quando `grafo-codigo` está instalado ou `.graphify` foi aberto)
    let grafo_instalado = modulos_opcionais::listar(dados, None)
        .map(|m| m.iter().any(|item| item.id == "grafo-codigo"))
        .unwrap_or(false);
    if grafo_instalado || incluir_graphify {
        let graphify_caminho = localizar_graphify(dados);
        lista.push(EstadoDependencia {
            id: "graphify".to_string(),
            nome: "Graphify".to_string(),
            motivo: "Necessário para atualizar grafos de código (.graphify) direto do app."
                .to_string(),
            obrigatoria_para: "Grafo de Código".to_string(),
            disponivel: graphify_caminho.is_some(),
            versao: None,
            caminho: graphify_caminho.map(|p| p.display().to_string()),
            instalavel_no_app: true,
            instalando: esta_instalando("graphify"),
            progresso: None,
            etapa: None,
            erro: erros.get("graphify").cloned(),
        });
    }

    lista
}

fn emitir_progresso(
    app: &AppHandle,
    id: &str,
    etapa: impl Into<String>,
    progresso: Option<f32>,
    concluido: bool,
    erro: Option<String>,
) {
    let _ = app.emit(
        EVENTO_PROGRESSO,
        EventoProgressoDependencia {
            id: id.to_string(),
            etapa: etapa.into(),
            progresso,
            concluido,
            erro,
        },
    );
}

async fn instalar_graphify_portatil(app: &AppHandle, dados: &Path) -> Result<PathBuf, String> {
    if let Some(ja) = localizar_graphify(dados) {
        return Ok(ja);
    }
    let uv_exe = binario_uv_portatil(dados);
    if !uv_exe.is_file() {
        emitir_progresso(
            app,
            "graphify",
            format!("Baixando uv {UV_VERSAO} portátil..."),
            Some(0.15),
            false,
            None,
        );
        let cliente = reqwest::Client::builder()
            .timeout(Duration::from_secs(120))
            .build()
            .map_err(|e| e.to_string())?;
        let bytes = cliente
            .get(UV_URL_WIN_X64)
            .send()
            .await
            .map_err(|e| format!("Falha ao baixar o uv portátil: {e}"))?
            .error_for_status()
            .map_err(|e| format!("O servidor de download respondeu com erro: {e}"))?
            .bytes()
            .await
            .map_err(|e| format!("Falha ao ler o arquivo baixado: {e}"))?;

        emitir_progresso(
            app,
            "graphify",
            "Conferindo integridade (SHA-256)...",
            Some(0.45),
            false,
            None,
        );
        conferir_sha256(&bytes, UV_SHA256_WIN_X64)?;

        let destino_uv = pasta_ferramentas(dados).join("uv");
        let temp_uv = pasta_ferramentas(dados).join("uv.tmp");
        let _ = fs::remove_dir_all(&temp_uv);
        extrair_zip_seguro(&bytes, &temp_uv)?;
        let _ = fs::remove_dir_all(&destino_uv);
        fs::rename(&temp_uv, &destino_uv)
            .map_err(|e| format!("Não consegui finalizar a instalação do uv: {e}"))?;
    }

    emitir_progresso(
        app,
        "graphify",
        "Instalando Graphify em pasta isolada...",
        Some(0.75),
        false,
        None,
    );
    let pasta_graphify = pasta_ferramentas(dados).join("graphify");
    let pasta_bin = pasta_graphify.join("bin");
    fs::create_dir_all(&pasta_bin).map_err(|e| e.to_string())?;

    let mut cmd = Command::new(&uv_exe);
    cmd.args(["tool", "install", "--force", "graphifyy"])
        .env("UV_TOOL_DIR", &pasta_graphify)
        .env("UV_TOOL_BIN_DIR", &pasta_bin);
    sem_janela(&mut cmd);

    let saida = tokio::task::spawn_blocking(move || cmd.output())
        .await
        .map_err(|e| e.to_string())?
        .map_err(|e| format!("Não consegui executar o uv portátil: {e}"))?;
    if !saida.status.success() {
        let err = String::from_utf8_lossy(&saida.stderr).trim().to_string();
        return Err(format!("A instalação do Graphify falhou: {err}"));
    }

    let bin = binario_graphify_portatil(dados);
    if !bin.is_file() {
        return Err(
            "O Graphify foi instalado mas o executável não apareceu na pasta esperada.".into(),
        );
    }
    Ok(bin)
}

#[tauri::command]
pub(crate) async fn dependencias_listar(
    incluir_graphify: Option<bool>,
) -> Result<Vec<EstadoDependencia>, String> {
    let dados = pasta_dados();
    let incluir = incluir_graphify.unwrap_or(false);
    tokio::task::spawn_blocking(move || listar_em(&dados, incluir))
        .await
        .map_err(|e| e.to_string())
}

#[tauri::command]
pub(crate) async fn dependencias_instalar(
    app: AppHandle,
    id: String,
) -> Result<EstadoDependencia, String> {
    if !adquirir_trava(&id) {
        return Err(format!("A instalação de {id} já está em andamento."));
    }
    ultimos_erros()
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .remove(&id);

    let dados = pasta_dados();
    let resultado = match id.as_str() {
        "git" => {
            let app_cb = app.clone();
            ai_ecosystem_git::instalar::garantir_git(&dados, move |p| {
                let frac = p
                    .total
                    .filter(|&t| t > 0)
                    .map(|t| p.bytes as f32 / t as f32);
                emitir_progresso(&app_cb, "git", p.etapa, frac, false, None);
            })
            .await
            .map_err(|e| e.to_string())
        }
        "graphify" => instalar_graphify_portatil(&app, &dados).await,
        outro => Err(format!(
            "Dependência não suportada para instalação automática: {outro}"
        )),
    };

    soltar_trava(&id);

    match resultado {
        Ok(_) => {
            emitir_progresso(&app, &id, "Pronto.", Some(1.0), true, None);
            let lista = listar_em(&dados, id == "graphify");
            lista
                .into_iter()
                .find(|d| d.id == id)
                .ok_or_else(|| "Dependência instalada, mas não encontrada na lista.".to_string())
        }
        Err(erro) => {
            ultimos_erros()
                .lock()
                .unwrap_or_else(|e| e.into_inner())
                .insert(id.clone(), erro.clone());
            emitir_progresso(&app, &id, "Falhou.", None, true, Some(erro.clone()));
            Err(erro)
        }
    }
}

#[cfg(test)]
mod testes {
    use super::*;

    #[test]
    fn graphify_so_aparece_quando_modulo_ou_flag_esta_ativo() {
        let tmp = tempfile::tempdir().unwrap();
        let sem = listar_em(tmp.path(), false);
        assert!(sem.iter().any(|d| d.id == "git"));
        assert!(!sem.iter().any(|d| d.id == "graphify"));

        let com_flag = listar_em(tmp.path(), true);
        assert!(com_flag.iter().any(|d| d.id == "graphify"));
    }

    #[test]
    fn resolve_graphify_portatil_antes_do_path() {
        let tmp = tempfile::tempdir().unwrap();
        let bin = binario_graphify_portatil(tmp.path());
        fs::create_dir_all(bin.parent().unwrap()).unwrap();
        fs::write(&bin, b"fake-exe").unwrap();

        assert_eq!(localizar_graphify(tmp.path()), Some(bin));
    }

    #[test]
    fn sha256_valida_correto_e_rejeita_corrompido() {
        let dados = b"conteudo-portatil";
        let esperado = hex::encode(Sha256::digest(dados));
        assert!(conferir_sha256(dados, &esperado).is_ok());
        assert!(conferir_sha256(b"corrompido", &esperado).is_err());
    }

    #[test]
    fn trava_impede_duas_instalacoes_simultaneas_do_mesmo_id() {
        assert!(adquirir_trava("teste-concorrencia"));
        assert!(!adquirir_trava("teste-concorrencia"));
        soltar_trava("teste-concorrencia");
        assert!(adquirir_trava("teste-concorrencia"));
        soltar_trava("teste-concorrencia");
    }
}
