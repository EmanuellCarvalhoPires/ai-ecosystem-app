//! Executor único do programa `git` do sistema: sem shell, argumentos em lista, ambiente
//! controlado (`GIT_TERMINAL_PROMPT=0`, `LC_ALL=C`), tempo limite, cancelamento e credencial via
//! askpass interno.

use std::io::ErrorKind;
use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::sync::Arc;
use std::time::Duration;

use ai_ecosystem_core::segredos::CofreSegredos;
use tokio::io::AsyncWriteExt;
use tokio::process::Command;
use tokio::sync::watch;

use crate::credencial::{
    localizar_executavel_askpass, redigir_texto, CredencialGit, SessaoAskpass, VAR_ASKPASS_NONCE,
    VAR_ASKPASS_PORTA,
};
use crate::erros::{ErroGit, ResultadoGit};
use crate::guardas::rejeitar_flags_proibidas;

#[cfg(windows)]
const CREATE_NO_WINDOW: u32 = 0x0800_0000;

/// Tempo limite padrão para comandos git locais.
pub const TEMPO_LIMITE_PADRAO: Duration = Duration::from_secs(60);
/// Tempo limite para `git clone` e operações de rede demoradas.
pub const TEMPO_LIMITE_CLONE: Duration = Duration::from_secs(300);
/// Limite de saída retida em memória (10 MiB).
pub const LIMITE_SAIDA_BYTES: usize = 10 * 1024 * 1024;

/// Sinal simples de cancelamento compartilhável entre tarefas.
#[derive(Clone, Debug)]
pub struct SinalCancelamento {
    tx: Arc<watch::Sender<bool>>,
    rx: watch::Receiver<bool>,
}

impl Default for SinalCancelamento {
    fn default() -> Self {
        Self::novo()
    }
}

impl SinalCancelamento {
    pub fn novo() -> Self {
        let (tx, rx) = watch::channel(false);
        Self {
            tx: Arc::new(tx),
            rx,
        }
    }

    pub fn cancelar(&self) {
        let _ = self.tx.send(true);
    }

    pub fn esta_cancelado(&self) -> bool {
        *self.rx.borrow()
    }

    pub async fn aguardar(&self) {
        let mut rx = self.rx.clone();
        if *rx.borrow() {
            return;
        }
        while rx.changed().await.is_ok() {
            if *rx.borrow() {
                return;
            }
        }
    }
}

/// Opções para uma chamada ao `git`.
#[derive(Default)]
pub struct OpcoesGit {
    pub entrada_stdin: Option<String>,
    pub tempo_limite: Option<Duration>,
    pub cancelamento: Option<SinalCancelamento>,
    pub credencial: Option<CredencialGit>,
    /// Quando true, não valida flags proibidas (ex.: chamadas internas controladas).
    pub permitir_flags_internas: bool,
}

/// Resultado bruto de uma execução do `git`.
#[derive(Debug, Clone)]
pub struct SaidaGit {
    pub stdout: String,
    pub stderr: String,
    pub codigo: i32,
}

/// Executor do `git` instalado no sistema.
#[derive(Clone)]
pub struct ExecutorGit {
    binario: PathBuf,
    askpass_exe: PathBuf,
    cofre: Option<Arc<dyn CofreSegredos>>,
}

impl std::fmt::Debug for ExecutorGit {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("ExecutorGit")
            .field("binario", &self.binario)
            .field("askpass_exe", &self.askpass_exe)
            .field("cofre", &self.cofre.is_some())
            .finish()
    }
}

impl ExecutorGit {
    /// Cria o executor usando o `git` achado no computador (pastas usuais, MinGit da pasta de dados ou `PATH`).
    pub fn padrao(cofre: Option<Arc<dyn CofreSegredos>>) -> Self {
        let binario = crate::localizar::localizar_git_no_sistema()
            .unwrap_or_else(|| PathBuf::from(crate::localizar::nome_executavel_git()));
        Self {
            binario,
            askpass_exe: localizar_executavel_askpass(),
            cofre,
        }
    }

    /// Cria o executor apontando para um binário específico (útil em testes de `git` ausente).
    pub fn com_binario(binario: impl Into<PathBuf>, cofre: Option<Arc<dyn CofreSegredos>>) -> Self {
        Self {
            binario: binario.into(),
            askpass_exe: localizar_executavel_askpass(),
            cofre,
        }
    }

    /// Define o executável usado em `GIT_ASKPASS` (útil em testes).
    pub fn com_askpass(mut self, executavel: impl Into<PathBuf>) -> Self {
        self.askpass_exe = executavel.into();
        self
    }

    /// Atualiza o cofre usado para redação.
    pub fn com_cofre(mut self, cofre: Option<Arc<dyn CofreSegredos>>) -> Self {
        self.cofre = cofre;
        self
    }

    /// Caminho do executável `git` configurado neste executor.
    pub fn binario(&self) -> &Path {
        &self.binario
    }

    /// Caminho do executável askpass configurado neste executor.
    pub fn askpass_exe(&self) -> &Path {
        &self.askpass_exe
    }

    /// Redige um texto com as regras do executor (URLs + cofre de segredos).
    pub fn redigir(&self, texto: &str) -> String {
        redigir_texto(texto, self.cofre.as_ref(), &[])
    }

    /// Executa `git` na pasta `cwd` e devolve o `stdout` em caso de saída 0.
    pub async fn executar(&self, cwd: &Path, args: &[&str]) -> ResultadoGit<String> {
        self.executar_com_opcoes(cwd, args, OpcoesGit::default())
            .await
            .map(|s| s.stdout)
    }

    /// Executa `git` aceitando `Vec<String>` de argumentos.
    pub async fn executar_owned(
        &self,
        cwd: &Path,
        args: &[String],
        opcoes: OpcoesGit,
    ) -> ResultadoGit<SaidaGit> {
        let refs: Vec<&str> = args.iter().map(String::as_str).collect();
        self.executar_com_opcoes(cwd, &refs, opcoes).await
    }

    /// Executa `git` com controle completo de stdin, tempo limite, cancelamento e credencial.
    pub async fn executar_com_opcoes(
        &self,
        cwd: &Path,
        args: &[&str],
        opcoes: OpcoesGit,
    ) -> ResultadoGit<SaidaGit> {
        if !opcoes.permitir_flags_internas {
            rejeitar_flags_proibidas(args)?;
        }

        let extras_redacao: Vec<String> = opcoes
            .credencial
            .as_ref()
            .map(|c| vec![c.senha.as_str().to_string()])
            .unwrap_or_default();
        let extras_refs: Vec<&str> = extras_redacao.iter().map(String::as_str).collect();

        let sessao_askpass = match opcoes.credencial {
            Some(cred) => Some(SessaoAskpass::iniciar(cred, self.askpass_exe.clone()).await?),
            None => None,
        };

        let mut cmd = Command::new(&self.binario);
        cmd.args(args)
            .current_dir(cwd)
            .env("GIT_TERMINAL_PROMPT", "0")
            .env("LC_ALL", "C")
            .env("GIT_PAGER", "cat")
            .stdin(if opcoes.entrada_stdin.is_some() {
                Stdio::piped()
            } else {
                Stdio::null()
            })
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .kill_on_drop(true);

        if let Some(ref askpass) = sessao_askpass {
            cmd.env("GIT_ASKPASS", &askpass.executavel)
                .env(VAR_ASKPASS_PORTA, askpass.porta.to_string())
                .env(VAR_ASKPASS_NONCE, &askpass.nonce);
        }

        if let Some(path) = crate::localizar::path_enriquecido(&self.binario) {
            cmd.env("PATH", path);
        }

        #[cfg(windows)]
        cmd.creation_flags(CREATE_NO_WINDOW);

        let mut filho = cmd.spawn().map_err(|erro| {
            if erro.kind() == ErrorKind::NotFound {
                crate::localizar::esquecer_binario_git();
                ErroGit::GitAusente(
                    "O Git não foi encontrado neste computador. Instale o Git para Windows em https://git-scm.com/download/win e reinicie o aplicativo."
                        .to_string(),
                )
            } else {
                ErroGit::git_falhou(redigir_texto(
                    &format!("Não foi possível iniciar o git: {erro}"),
                    self.cofre.as_ref(),
                    &extras_refs,
                ))
            }
        })?;

        if let Some(entrada) = opcoes.entrada_stdin {
            if let Some(mut stdin) = filho.stdin.take() {
                let _ = stdin.write_all(entrada.as_bytes()).await;
                let _ = stdin.shutdown().await;
            }
        }

        let tempo_limite = opcoes.tempo_limite.unwrap_or(TEMPO_LIMITE_PADRAO);
        let cancelamento = opcoes.cancelamento;

        let resultado = tokio::select! {
            res = tokio::time::timeout(tempo_limite, filho.wait_with_output()) => {
                match res {
                    Ok(Ok(out)) => Ok(out),
                    Ok(Err(e)) => Err(ErroGit::git_falhou(redigir_texto(
                        &format!("Erro ao aguardar o git: {e}"),
                        self.cofre.as_ref(),
                        &extras_refs,
                    ))),
                    Err(_) => Err(ErroGit::TempoLimite(format!(
                        "O comando git excedeu o tempo limite de {}s e foi encerrado.",
                        tempo_limite.as_secs()
                    ))),
                }
            }
            _ = async {
                match cancelamento {
                    Some(ref c) => c.aguardar().await,
                    None => std::future::pending::<()>().await,
                }
            } => {
                Err(ErroGit::Cancelado("A execução do git foi cancelada.".to_string()))
            }
        };

        drop(sessao_askpass);

        let saida = resultado?;
        let stdout_bytes = if saida.stdout.len() > LIMITE_SAIDA_BYTES {
            &saida.stdout[..LIMITE_SAIDA_BYTES]
        } else {
            &saida.stdout
        };
        let stderr_bytes = if saida.stderr.len() > LIMITE_SAIDA_BYTES {
            &saida.stderr[..LIMITE_SAIDA_BYTES]
        } else {
            &saida.stderr
        };

        let stdout = redigir_texto(
            &String::from_utf8_lossy(stdout_bytes),
            self.cofre.as_ref(),
            &extras_refs,
        );
        let stderr = redigir_texto(
            &String::from_utf8_lossy(stderr_bytes),
            self.cofre.as_ref(),
            &extras_refs,
        );
        let codigo = saida.status.code().unwrap_or(-1);

        if !saida.status.success() {
            let msg = if !stderr.trim().is_empty() {
                stderr.trim().to_string()
            } else if !stdout.trim().is_empty() {
                stdout.trim().to_string()
            } else {
                format!("git falhou com código de saída {codigo}.")
            };
            return Err(ErroGit::GitFalhou {
                mensagem: msg,
                dica: None,
                codigo_saida: Some(codigo),
            });
        }

        Ok(SaidaGit {
            stdout,
            stderr,
            codigo,
        })
    }

    /// Executa `git` devolvendo `SaidaGit` mesmo quando o código de saída é diferente de zero
    /// (útil para comandos onde o exit code != 0 indica conflito ou estado esperado).
    pub async fn executar_bruto(
        &self,
        cwd: &Path,
        args: &[&str],
        opcoes: OpcoesGit,
    ) -> ResultadoGit<SaidaGit> {
        match self.executar_com_opcoes(cwd, args, opcoes).await {
            Ok(s) => Ok(s),
            Err(ErroGit::GitFalhou {
                mensagem,
                codigo_saida,
                ..
            }) => Ok(SaidaGit {
                stdout: String::new(),
                stderr: mensagem,
                codigo: codigo_saida.unwrap_or(1),
            }),
            Err(outro) => Err(outro),
        }
    }

    /// Confere se o `git` está disponível e devolve a versão (ex.: `"git version 2.45.0"`).
    pub async fn versao(&self) -> ResultadoGit<String> {
        let cwd = std::env::temp_dir();
        let saida = self.executar(&cwd, &["--version"]).await?;
        Ok(saida.trim().to_string())
    }
}

#[cfg(test)]
mod testes {
    use super::*;

    #[tokio::test]
    async fn git_ausente_devolve_erro_claro_em_portugues() {
        let exec = ExecutorGit::com_binario("git-inexistente-xyz-12345", None);
        let err = exec
            .executar(&std::env::temp_dir(), &["--version"])
            .await
            .unwrap_err();
        match err {
            ErroGit::GitAusente(msg) => {
                assert!(msg.contains("Git não foi encontrado"), "{msg}");
                assert!(msg.contains("git-scm.com"), "{msg}");
            }
            outro => panic!("esperado GitAusente, veio: {outro:?}"),
        }
    }
}
