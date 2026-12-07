//! Motor de execução assíncrona de scripts com vigilância de tempo, encerramento de árvore e mascaramento.

use std::collections::BTreeMap;
use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use ai_ecosystem_core::protecao::Redator;
use serde::Serialize;
use tokio::io::AsyncReadExt;

use crate::interpretador::{self, Interpretador};
use crate::politica::{PlanoExecucao, Recusa};
use crate::saida::gerar_hex;

const LIMITE_BYTES_CANAL: usize = 2 * 1024 * 1024; // 2 MiB
const CAUDA_BYTES_CANAL: usize = 1024 * 1024; // 1 MiB mantido ao descartar o início
const LIMITE_CHARS_FINAL: usize = 1_048_576;
const PREFIXO_TRUNCADO: &str = "[output truncated]\n";

/// Parâmetros de entrada necessários para executar um script.
#[derive(Clone)]
pub struct EntradaExecucao {
    pub plano: PlanoExecucao,
    pub interpretador: Interpretador,
    pub env_extra: BTreeMap<String, String>,
    pub args: Vec<String>,
    pub redator: Redator,
}

/// Resultado detalhado da execução de um script.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct ResultadoExecucao {
    pub exit_code: i32,
    pub stdout: String,
    pub stderr: String,
    pub duracao_ms: u64,
    pub morto: bool,
}

/// Encerra um processo e toda a sua árvore de subprocessos de forma forçada.
#[cfg(windows)]
fn matar_arvore(pid: u32) {
    use std::os::windows::process::CommandExt;
    const CREATE_NO_WINDOW: u32 = 0x08000000;
    let _ = std::process::Command::new("taskkill")
        .args(["/PID", &pid.to_string(), "/T", "/F"])
        .creation_flags(CREATE_NO_WINDOW)
        .stdin(std::process::Stdio::null())
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .spawn();
}

#[cfg(not(windows))]
fn matar_arvore(pid: u32) {
    let _ = std::process::Command::new("kill")
        .args(["-9", &pid.to_string()])
        .spawn();
}

/// Guarda RAII que mata a árvore de processos se a execução for cancelada ou abandonada.
struct GuardaProcesso {
    pid: Option<u32>,
    ativo: bool,
}

impl GuardaProcesso {
    fn desarmar(&mut self) {
        self.ativo = false;
    }
}

impl Drop for GuardaProcesso {
    fn drop(&mut self) {
        if self.ativo {
            if let Some(pid) = self.pid {
                matar_arvore(pid);
            }
        }
    }
}

/// Guarda RAII para remover arquivo temporário de código inline.
struct GuardaArquivoTemp {
    caminho: Option<PathBuf>,
}

impl Drop for GuardaArquivoTemp {
    fn drop(&mut self) {
        if let Some(ref p) = self.caminho {
            let _ = std::fs::remove_file(p);
        }
    }
}

/// Acumulador de saída em memória limitado a 2 MiB por canal.
#[derive(Default)]
struct BufferCanal {
    bytes: Vec<u8>,
    truncado: bool,
}

impl BufferCanal {
    fn adicionar(&mut self, chunk: &[u8]) {
        if chunk.len() >= LIMITE_BYTES_CANAL {
            self.truncado = true;
            self.bytes.clear();
            self.bytes
                .extend_from_slice(&chunk[chunk.len() - CAUDA_BYTES_CANAL..]);
            return;
        }

        self.bytes.extend_from_slice(chunk);
        if self.bytes.len() > LIMITE_BYTES_CANAL {
            self.truncado = true;
            let excesso = self.bytes.len() - CAUDA_BYTES_CANAL;
            self.bytes.drain(0..excesso);
        }
    }
}

/// Processa os bytes acumulados, aplicando UTF-8 lossy, redator e limite de caracteres.
fn processar_saida(canal: BufferCanal, redator: &Redator) -> String {
    let texto_utf8 = String::from_utf8_lossy(&canal.bytes);
    let redigido = redator(&texto_utf8);
    let total_chars = redigido.chars().count();

    if canal.truncado || total_chars > LIMITE_CHARS_FINAL {
        let cauda: String = if total_chars > LIMITE_CHARS_FINAL {
            redigido
                .chars()
                .skip(total_chars - LIMITE_CHARS_FINAL)
                .collect()
        } else {
            redigido
        };
        format!("{}{}", PREFIXO_TRUNCADO, cauda)
    } else {
        redigido
    }
}

/// Executa um script conforme a política e interpretador fornecidos, monitorando tempo e saída.
pub async fn executar(entrada: EntradaExecucao) -> Result<ResultadoExecucao, Recusa> {
    // 1. Resolução do caminho do script (código inline cria arquivo temporário)
    let (script_abs, _guarda_temp) = if let Some(ref codigo) = entrada.plano.codigo {
        let ext = entrada
            .plano
            .linguagem
            .extensoes()
            .first()
            .copied()
            .unwrap_or(".txt");
        let nome_temp = format!("aie-{}{}", gerar_hex(8), ext);
        let caminho_temp = std::env::temp_dir().join(nome_temp);

        if let Err(e) = std::fs::write(&caminho_temp, codigo) {
            return Err(Recusa {
                codigo: "interpreter-not-found".to_string(),
                motivo: format!("Não foi possível gravar o script inline temporário: {}", e),
            });
        }

        let guarda = GuardaArquivoTemp {
            caminho: Some(caminho_temp.clone()),
        };
        (caminho_temp, guarda)
    } else if let Some(ref abs) = entrada.plano.script_abs {
        (abs.clone(), GuardaArquivoTemp { caminho: None })
    } else {
        return Err(Recusa {
            codigo: "invalid-path".to_string(),
            motivo: "Nenhum script foi especificado para execução.".to_string(),
        });
    };

    // 2. Montagem dos argumentos da linha de comando
    let args_finais = interpretador::montar_args(
        entrada.plano.linguagem,
        &script_abs,
        &entrada.args,
        &entrada.interpretador.args_prefixo,
    );

    // 3. Montagem do comando sem shell e sem janela no Windows
    let mut cmd = tokio::process::Command::new(&entrada.interpretador.comando);
    cmd.args(&args_finais);
    cmd.current_dir(&entrada.plano.cwd_abs);
    cmd.stdin(std::process::Stdio::null());
    cmd.stdout(std::process::Stdio::piped());
    cmd.stderr(std::process::Stdio::piped());
    cmd.kill_on_drop(true);

    #[cfg(windows)]
    {
        const CREATE_NO_WINDOW: u32 = 0x08000000;
        cmd.creation_flags(CREATE_NO_WINDOW);
    }

    // Herda ambiente do processo mais plano.env mais env_extra
    cmd.envs(&entrada.plano.env);
    cmd.envs(&entrada.env_extra);

    // 4. Início do processo
    let mut child = match cmd.spawn() {
        Ok(c) => c,
        Err(e) => {
            return Err(Recusa {
                codigo: "interpreter-not-found".to_string(),
                motivo: format!(
                    "Não foi possível iniciar o interpretador {}: {}",
                    entrada.interpretador.comando.display(),
                    e
                ),
            });
        }
    };

    let pid = child.id();
    let mut guarda_processo = GuardaProcesso { pid, ativo: true };

    // 5. Tarefas separadas de leitura de stdout e stderr
    let buf_stdout = Arc::new(Mutex::new(BufferCanal::default()));
    let buf_stderr = Arc::new(Mutex::new(BufferCanal::default()));

    let mut stdout_handle = if let Some(mut stream) = child.stdout.take() {
        let buf = Arc::clone(&buf_stdout);
        tokio::spawn(async move {
            let mut temp = [0u8; 8192];
            while let Ok(n) = stream.read(&mut temp).await {
                if n == 0 {
                    break;
                }
                if let Ok(mut g) = buf.lock() {
                    g.adicionar(&temp[..n]);
                }
            }
        })
    } else {
        tokio::spawn(async {})
    };

    let mut stderr_handle = if let Some(mut stream) = child.stderr.take() {
        let buf = Arc::clone(&buf_stderr);
        tokio::spawn(async move {
            let mut temp = [0u8; 8192];
            while let Ok(n) = stream.read(&mut temp).await {
                if n == 0 {
                    break;
                }
                if let Ok(mut g) = buf.lock() {
                    g.adicionar(&temp[..n]);
                }
            }
        })
    } else {
        tokio::spawn(async {})
    };

    // 6. Espera com timeout
    let inicio = Instant::now();
    let mut morto = false;
    let mut exit_code = -1;

    match tokio::time::timeout(entrada.plano.timeout, child.wait()).await {
        Ok(resultado_wait) => match resultado_wait {
            Ok(status) => {
                exit_code = status.code().unwrap_or(-1);
                guarda_processo.desarmar();

                // Tolera até 1 s para netos que segurarem os canais
                let esperar_canais = async {
                    let _ = (&mut stdout_handle).await;
                    let _ = (&mut stderr_handle).await;
                };
                if tokio::time::timeout(Duration::from_millis(1000), esperar_canais)
                    .await
                    .is_err()
                {
                    stdout_handle.abort();
                    stderr_handle.abort();
                }
            }
            Err(_) => {
                if let Some(p) = pid {
                    matar_arvore(p);
                }
                guarda_processo.desarmar();
                morto = true;
                stdout_handle.abort();
                stderr_handle.abort();
            }
        },
        Err(_) => {
            morto = true;
            exit_code = -1;
            if let Some(p) = pid {
                matar_arvore(p);
            }
            guarda_processo.desarmar();

            // Breve intervalo para ler dados já emitidos nos canais
            let esperar_canais = async {
                let _ = (&mut stdout_handle).await;
                let _ = (&mut stderr_handle).await;
            };
            let _ = tokio::time::timeout(Duration::from_millis(100), esperar_canais).await;
            stdout_handle.abort();
            stderr_handle.abort();
        }
    }

    let duracao_ms = inicio.elapsed().as_millis() as u64;

    let canal_out = buf_stdout
        .lock()
        .map(|mut g| std::mem::take(&mut *g))
        .unwrap_or_default();
    let canal_err = buf_stderr
        .lock()
        .map(|mut g| std::mem::take(&mut *g))
        .unwrap_or_default();

    let stdout = processar_saida(canal_out, &entrada.redator);
    let stderr = processar_saida(canal_err, &entrada.redator);

    Ok(ResultadoExecucao {
        exit_code,
        stdout,
        stderr,
        duracao_ms,
        morto,
    })
}
