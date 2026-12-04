//! Credenciais seguras para o `git`: canal local de uso único (`GIT_ASKPASS`) e redação de
//! segredos. O valor do token nunca aparece em argumentos, URL, `.git/config`, logs ou respostas.

use std::collections::BTreeMap;
use std::io::{BufRead, BufReader, Write};
use std::net::TcpStream;
use std::path::PathBuf;
use std::sync::{Arc, OnceLock};
use std::time::Duration;

use ai_ecosystem_core::segredos::CofreSegredos;
use regex::Regex;
use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader as TokioBufReader};
use tokio::net::TcpListener;
use tokio::sync::oneshot;
use uuid::Uuid;
use zeroize::Zeroizing;

use crate::erros::{ErroGit, ResultadoGit};
use crate::MODULO;

/// Variável de ambiente com a porta local do servidor askpass efêmero.
pub const VAR_ASKPASS_PORTA: &str = "AIE_ASKPASS_PORTA";
/// Variável de ambiente com o nonce de uso único (nunca o token).
pub const VAR_ASKPASS_NONCE: &str = "AIE_ASKPASS_NONCE";

/// Credencial resolvida na memória, zerada ao sair de escopo.
#[derive(Clone)]
pub struct CredencialGit {
    pub usuario: Zeroizing<String>,
    pub senha: Zeroizing<String>,
}

impl std::fmt::Debug for CredencialGit {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("CredencialGit")
            .field("usuario", &"[oculto]")
            .field("senha", &"[oculto]")
            .finish()
    }
}

/// Resolve uma secret do Environment Keys em [`CredencialGit`] dentro do processo.
/// Para segredos `basic` com formato `usuario:senha`, separa os dois; para tokens, usa
/// `x-access-token` como usuário e o token como senha.
pub fn resolver_credencial_cofre(
    cofre: &dyn CofreSegredos,
    nome_secret: &str,
) -> ResultadoGit<CredencialGit> {
    if cofre.esta_travado() {
        return Err(ErroGit::remoto(
            "cofre_bloqueado",
            "O cofre de segredos está bloqueado. Desbloqueie o app para usar credenciais do Environment Keys.",
            None,
            None,
        ));
    }
    let mut mapa = BTreeMap::new();
    mapa.insert("TOKEN".to_string(), format!("{{{{secret:{nome_secret}}}}}"));
    let resolvido = cofre
        .ambiente_com_segredos(&mapa, MODULO)
        .map_err(|erro| ErroGit::remoto("politica_secret", erro, None, None))?;
    let valor = resolvido.get("TOKEN").cloned().ok_or_else(|| {
        ErroGit::remoto(
            "secret_nao_configurada",
            format!("A secret \"{nome_secret}\" não foi encontrada no cofre de segredos."),
            None,
            None,
        )
    })?;
    Ok(separar_credencial(valor))
}

/// Separa `usuario:senha` se houver, ou usa `x-access-token` como usuário padrão.
pub fn separar_credencial(valor: Zeroizing<String>) -> CredencialGit {
    if let Some((u, s)) = valor.split_once(':') {
        if !u.is_empty() && !s.is_empty() {
            return CredencialGit {
                usuario: Zeroizing::new(u.to_string()),
                senha: Zeroizing::new(s.to_string()),
            };
        }
    }
    CredencialGit {
        usuario: Zeroizing::new("x-access-token".to_string()),
        senha: valor,
    }
}

/// Servidor TCP efêmero em `127.0.0.1:0` que responde ao programa `GIT_ASKPASS` com a credencial
/// mantida apenas em memória. Aceita no máximo 2 consultas (usuário e senha) com nonce válido.
pub struct SessaoAskpass {
    pub porta: u16,
    pub nonce: String,
    pub executavel: PathBuf,
    encerrar: Option<oneshot::Sender<()>>,
}

impl SessaoAskpass {
    /// Sobe o listener local em `127.0.0.1:0` para uma única execução do `git`.
    pub async fn iniciar(credencial: CredencialGit, executavel: PathBuf) -> ResultadoGit<Self> {
        let listener = TcpListener::bind("127.0.0.1:0")
            .await
            .map_err(|e| ErroGit::git_falhou(format!("Falha ao abrir canal askpass local: {e}")))?;
        let porta = listener
            .local_addr()
            .map_err(|e| ErroGit::git_falhou(format!("Falha ao obter porta askpass: {e}")))?
            .port();
        let nonce = Uuid::new_v4().simple().to_string();
        let nonce_esperado = nonce.clone();
        let (tx, mut rx) = oneshot::channel::<()>();

        tokio::spawn(async move {
            let mut restantes: u8 = 4;
            loop {
                if restantes == 0 {
                    break;
                }
                tokio::select! {
                    _ = &mut rx => break,
                    aceita = listener.accept() => {
                        let Ok((stream, _)) = aceita else { break };
                        restantes = restantes.saturating_sub(1);
                        let cred = credencial.clone();
                        let esperado = nonce_esperado.clone();
                        tokio::spawn(async move {
                            let _ = atender_askpass(stream, &esperado, &cred).await;
                        });
                    }
                }
            }
        });

        Ok(Self {
            porta,
            nonce,
            executavel,
            encerrar: Some(tx),
        })
    }
}

impl Drop for SessaoAskpass {
    fn drop(&mut self) {
        if let Some(tx) = self.encerrar.take() {
            let _ = tx.send(());
        }
    }
}

async fn atender_askpass(
    stream: tokio::net::TcpStream,
    nonce_esperado: &str,
    cred: &CredencialGit,
) -> std::io::Result<()> {
    let (leitor, mut escritor) = stream.into_split();
    let mut buf = TokioBufReader::new(leitor);
    let mut linha = String::new();
    buf.read_line(&mut linha).await?;
    let linha = linha.trim_end_matches(['\r', '\n']);
    let Some((nonce, prompt)) = linha.split_once('\t') else {
        return Ok(());
    };
    if nonce != nonce_esperado {
        return Ok(());
    }
    let prompt_min = prompt.to_lowercase();
    let resposta = if prompt_min.contains("username") || prompt_min.contains("user") {
        cred.usuario.as_str()
    } else {
        cred.senha.as_str()
    };
    escritor.write_all(resposta.as_bytes()).await?;
    escritor.write_all(b"\n").await?;
    escritor.flush().await?;
    Ok(())
}

/// Modo cliente do executável `GIT_ASKPASS`: lê `AIE_ASKPASS_PORTA` e `AIE_ASKPASS_NONCE`,
/// consulta o servidor efêmero em `127.0.0.1` e imprime a resposta no stdout.
pub fn executar_modo_askpass() -> i32 {
    let Ok(porta_str) = std::env::var(VAR_ASKPASS_PORTA) else {
        return 1;
    };
    let Ok(porta) = porta_str.parse::<u16>() else {
        return 1;
    };
    let Ok(nonce) = std::env::var(VAR_ASKPASS_NONCE) else {
        return 1;
    };
    let prompt = std::env::args().nth(1).unwrap_or_default();
    let prompt_limpo = prompt.replace(['\r', '\n', '\t'], " ");

    let Ok(mut stream) = TcpStream::connect(("127.0.0.1", porta)) else {
        return 1;
    };
    let _ = stream.set_read_timeout(Some(Duration::from_secs(5)));
    let _ = stream.set_write_timeout(Some(Duration::from_secs(5)));
    if writeln!(stream, "{nonce}\t{prompt_limpo}").is_err() {
        return 1;
    }
    let _ = stream.flush();
    let mut leitor = BufReader::new(stream);
    let mut linha = Zeroizing::new(String::new());
    if leitor.read_line(&mut linha).is_err() {
        return 1;
    }
    let resposta = linha.trim_end_matches(['\r', '\n']);
    let mut out = std::io::stdout().lock();
    if writeln!(out, "{resposta}").is_err() {
        return 1;
    }
    0
}

/// Localiza o executável de askpass: tenta `ai-ecosystem-git-askpass.exe` ao lado do executável
/// atual (ou em `target/debug` durante testes) e, como recuo, o próprio executável atual.
pub fn localizar_executavel_askpass() -> PathBuf {
    let nome = if cfg!(windows) {
        "ai-ecosystem-git-askpass.exe"
    } else {
        "ai-ecosystem-git-askpass"
    };
    if let Ok(atual) = std::env::current_exe() {
        let ao_lado = atual.with_file_name(nome);
        if ao_lado.is_file() {
            return ao_lado;
        }
        // Em testes (`target/debug/deps/teste.exe`), o binário fica na pasta pai (`target/debug/`).
        if let Some(pai) = atual.parent().and_then(|p| p.parent()) {
            let no_pai = pai.join(nome);
            if no_pai.is_file() {
                return no_pai;
            }
        }
        return atual;
    }
    PathBuf::from(nome)
}

fn regex_credencial_url() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    RE.get_or_init(|| {
        Regex::new(r"(?i)(https?://)([^/\s:@]+):([^/\s@]+)@").expect("regex credencial url")
    })
}

fn regex_bearer_ou_token() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    RE.get_or_init(|| {
        Regex::new(r"(?i)(Authorization\s*:\s*(?:Bearer|Basic)\s+)(\S+)")
            .expect("regex authorization")
    })
}

/// Mascara credenciais embutidas em URLs (`https://user:pass@host`) e cabeçalhos `Authorization`.
pub fn mascarar_credenciais(texto: &str) -> String {
    let sem_url = regex_credencial_url().replace_all(texto, "${1}[oculto]@");
    regex_bearer_ou_token()
        .replace_all(&sem_url, "${1}[oculto]")
        .into_owned()
}

/// Redige texto usando tanto o mascaramento de URLs quanto o `CofreSegredos::redigir` (se disponível)
/// e eventuais valores extras conhecidos nesta chamada.
pub fn redigir_texto(
    texto: &str,
    cofre: Option<&Arc<dyn CofreSegredos>>,
    extras: &[&str],
) -> String {
    let mut saida = mascarar_credenciais(texto);
    if let Some(c) = cofre {
        saida = c.redigir(&saida);
    }
    for segredo in extras {
        if segredo.len() >= 4 {
            saida = saida.replace(segredo, "[oculto]");
        }
    }
    saida
}

#[cfg(test)]
mod testes {
    use super::*;

    #[test]
    fn mascara_credenciais_em_url_e_authorization() {
        assert_eq!(
            mascarar_credenciais("fatal: https://user:segredo123@github.com/org/repo.git"),
            "fatal: https://[oculto]@github.com/org/repo.git"
        );
        assert_eq!(
            mascarar_credenciais("Authorization: Bearer ghp_supersecret"),
            "Authorization: Bearer [oculto]"
        );
    }

    #[tokio::test]
    async fn sessao_askpass_entrega_usuario_e_senha_com_nonce_valido() {
        let cred = CredencialGit {
            usuario: Zeroizing::new("bot".to_string()),
            senha: Zeroizing::new("tok_teste_999".to_string()),
        };
        let sessao = SessaoAskpass::iniciar(cred, PathBuf::from("askpass"))
            .await
            .unwrap();

        async fn consultar(porta: u16, linha: &str) -> String {
            let mut s = tokio::net::TcpStream::connect(("127.0.0.1", porta))
                .await
                .unwrap();
            s.write_all(format!("{linha}\n").as_bytes()).await.unwrap();
            s.flush().await.unwrap();
            let mut leitor = TokioBufReader::new(s);
            let mut resp = String::new();
            leitor.read_line(&mut resp).await.unwrap();
            resp
        }

        // Nonce errado não recebe nada
        let buf_ruim = consultar(
            sessao.porta,
            "nonce_errado\tPassword for 'https://github.com':",
        )
        .await;
        assert!(buf_ruim.is_empty());

        // Nonce certo para Username
        let buf_user = consultar(
            sessao.porta,
            &format!("{}\tUsername for 'https://github.com':", sessao.nonce),
        )
        .await;
        assert_eq!(buf_user.trim(), "bot");

        // Nonce certo para Password
        let buf_pass = consultar(
            sessao.porta,
            &format!("{}\tPassword for 'https://github.com':", sessao.nonce),
        )
        .await;
        assert_eq!(buf_pass.trim(), "tok_teste_999");
    }
}
