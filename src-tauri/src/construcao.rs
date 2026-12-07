//! Gerar o instalador de dentro do app (AIE-76, Configurações > Atualização).
//!
//! A pessoa escolhe a pasta do repositório do app (validada por `Cargo.toml` e
//! `src-tauri/tauri.conf.json`) e clica em "Gerar instalador": o app roda o comando de build
//! documentado no `CLAUDE.md` do repositório (`npm run tauri build`), mostra a saída ao vivo
//! (mascarada) e, no fim, aponta o `...-setup.exe` novo. Só um build por vez. O build roda preso a
//! um Job Object do Windows: cancelar, ou fechar o app, encerra `npm`, `cargo` e todos os filhos.
//! O resultado fica em `construcao-resultado.json` e reaparece se o app fechar no meio (vira
//! "interrompido"). O app nunca fecha nem se atualiza sozinho: a instalação continua sendo o fluxo
//! de `atualizacao.rs`, por clique.

use std::collections::VecDeque;
use std::ffi::OsString;
use std::io::{BufRead, BufReader, Read};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{self, RecvTimeoutError, Sender};
use std::sync::{Arc, LazyLock, Mutex, MutexGuard};
use std::time::{Duration, Instant, SystemTime};

use ai_ecosystem_core::compartilhado::ServicosCompartilhados;
use ai_ecosystem_core::pastas;
use ai_ecosystem_core::processo::sem_janela;
use ai_ecosystem_core::protecao::{mascarar, Redator};
use serde::{Deserialize, Serialize};
use tauri::{AppHandle, Emitter, State};

use super::{texto, EstadoApp};

/// Repositório escolhido, na pasta de dados.
const ARQUIVO_CONFIG: &str = "construcao.json";
/// Resultado do último build, na pasta de dados.
const ARQUIVO_RESULTADO: &str = "construcao-resultado.json";
/// Lotes de linhas novas da saída (payload `{ total, linhas }`).
const EVENTO_LINHAS: &str = "construcao-linhas";
/// O estado mudou (começou, terminou, foi cancelado): a interface lê de novo.
const EVENTO_MUDOU: &str = "construcao-mudou";

/// Comando de build documentado no CLAUDE.md do repositório (seção Comandos).
#[cfg(windows)]
const PROGRAMA_BUILD: &str = "npm.cmd";
#[cfg(not(windows))]
const PROGRAMA_BUILD: &str = "npm";
const ARGUMENTOS_BUILD: [&str; 3] = ["run", "tauri", "build"];
/// O mesmo comando, como a pessoa o digitaria.
const COMANDO_EXIBIDO: &str = "npm run tauri build";

/// Linhas da saída guardadas na memória para a tela.
const LIMITE_LINHAS_VIVAS: usize = 1000;
/// Linhas da saída guardadas no registro do disco.
const LIMITE_LINHAS_REGISTRO: usize = 40;
/// Tamanho máximo de uma linha da saída (o resto é cortado).
const LIMITE_CARACTERES_LINHA: usize = 2000;
/// Intervalo mínimo entre dois lotes enviados à tela.
const INTERVALO_LOTE: Duration = Duration::from_millis(150);
/// Intervalo entre duas gravações do registro enquanto o build roda.
const INTERVALO_GRAVACAO: Duration = Duration::from_secs(2);
/// Depois que o processo principal sai, espera isto para esvaziar os canos (um filho que fique
/// vivo segurando o cano não pode prender o resultado para sempre).
const ESPERA_CANOS: Duration = Duration::from_millis(1500);
/// Tolerância na comparação da data do instalador com o início do build.
const TOLERANCIA_DATA: Duration = Duration::from_secs(2);

/// Como o build terminou (ou se ainda roda).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub(crate) enum SituacaoBuild {
    Rodando,
    Concluido,
    Erro,
    Cancelado,
    /// O app fechou no meio do build.
    Interrompido,
}

/// Registro do último build, gravado no disco.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub(crate) struct RegistroConstrucao {
    pub situacao: SituacaoBuild,
    pub repositorio: String,
    pub iniciado_em: String,
    #[serde(default)]
    pub terminado_em: Option<String>,
    #[serde(default)]
    pub mensagem: Option<String>,
    #[serde(default)]
    pub ultimas_linhas: Vec<String>,
    #[serde(default)]
    pub instalador: Option<String>,
    #[serde(default)]
    pub versao: Option<String>,
}

#[derive(Debug, Default, Serialize, Deserialize)]
struct ConfigConstrucao {
    #[serde(default)]
    repositorio: Option<String>,
}

/// O que a tela mostra.
#[derive(Debug, Serialize)]
pub(crate) struct EstadoConstrucao {
    comando: String,
    repositorio: Option<String>,
    repositorio_valido: bool,
    motivo_invalido: Option<String>,
    sugestao: Option<String>,
    rodando: bool,
    registro: Option<RegistroConstrucao>,
    linhas: Vec<String>,
    linhas_total: usize,
}

#[derive(Debug, Clone, Serialize)]
struct LoteLinhas {
    total: usize,
    linhas: Vec<String>,
}

/// Aviso à interface; quem monta o emissor decide como entregar.
pub(crate) enum Evento {
    Linhas(usize, Vec<String>),
    Mudou,
}

pub(crate) type Emissor = Arc<dyn Fn(Evento) + Send + Sync>;

// ---------------------------------------------------------------------------------------------
// Validação do repositório, versão e instalador
// ---------------------------------------------------------------------------------------------

/// A pasta é o repositório do app: tem `Cargo.toml` e `src-tauri/tauri.conf.json`.
pub(crate) fn validar_repositorio(pasta: &Path) -> Result<(), String> {
    if !pasta.is_dir() {
        return Err("A pasta escolhida não existe.".into());
    }
    if !pasta.join("Cargo.toml").is_file() {
        return Err("Não parece o repositório do app: falta o Cargo.toml na raiz.".into());
    }
    if !pasta.join("src-tauri").join("tauri.conf.json").is_file() {
        return Err("Não parece o repositório do app: falta src-tauri/tauri.conf.json.".into());
    }
    Ok(())
}

/// Versão do app, do `tauri.conf.json` do repositório.
pub(crate) fn ler_versao(repositorio: &Path) -> Option<String> {
    let bruto =
        std::fs::read_to_string(repositorio.join("src-tauri").join("tauri.conf.json")).ok()?;
    let json: serde_json::Value =
        serde_json::from_str(bruto.trim_start_matches('\u{feff}')).ok()?;
    json.get("version")?.as_str().map(str::to_string)
}

/// Pasta onde o `tauri build` deixa o instalador NSIS.
fn pasta_nsis(repositorio: &Path) -> PathBuf {
    repositorio
        .join("target")
        .join("release")
        .join("bundle")
        .join("nsis")
}

/// O `*-setup.exe` mais novo da pasta do NSIS gerado a partir de `desde` (o início do build).
/// Um instalador antigo não conta: o build que "passou" sem gerar nada é erro.
pub(crate) fn localizar_instalador(
    repositorio: &Path,
    desde: SystemTime,
) -> Result<PathBuf, String> {
    let pasta = pasta_nsis(repositorio);
    let limite = desde.checked_sub(TOLERANCIA_DATA).unwrap_or(desde);
    let mut achados: Vec<(SystemTime, PathBuf)> = std::fs::read_dir(&pasta)
        .map_err(|_| {
            format!(
                "O build terminou, mas a pasta do instalador não existe: {}.",
                pasta.display()
            )
        })?
        .filter_map(|e| e.ok().map(|e| e.path()))
        .filter(|p| {
            p.file_name()
                .map(|n| n.to_string_lossy().to_lowercase().ends_with("-setup.exe"))
                .unwrap_or(false)
        })
        .filter_map(|p| {
            let quando = std::fs::metadata(&p).and_then(|m| m.modified()).ok()?;
            (quando >= limite).then_some((quando, p))
        })
        .collect();
    achados.sort_by_key(|(quando, _)| std::cmp::Reverse(*quando));
    achados.into_iter().next().map(|(_, p)| p).ok_or_else(|| {
        format!(
            "O build terminou, mas nenhum instalador novo apareceu em {}.",
            pasta.display()
        )
    })
}

/// Sugestão de repositório: o primeiro ancestral do executável (build local em `target\...`) ou a
/// primeira pasta de projeto que passa na validação.
pub(crate) fn sugerir_repositorio(exe: &Path, projetos: &[String]) -> Option<PathBuf> {
    exe.ancestors()
        .skip(1)
        .map(Path::to_path_buf)
        .chain(projetos.iter().map(PathBuf::from))
        .find(|p| validar_repositorio(p).is_ok())
}

// ---------------------------------------------------------------------------------------------
// Saída do build
// ---------------------------------------------------------------------------------------------

/// Tira as sequências ANSI (cores e movimentos de cursor) de uma linha.
fn tirar_ansi(texto: &str) -> String {
    let mut saida = String::with_capacity(texto.len());
    let mut chars = texto.chars().peekable();
    while let Some(c) = chars.next() {
        if c != '\u{1b}' {
            saida.push(c);
            continue;
        }
        match chars.peek() {
            Some('[') => {
                chars.next();
                // Parâmetros e depois um byte final entre `@` e `~`.
                for f in chars.by_ref() {
                    if ('@'..='~').contains(&f) {
                        break;
                    }
                }
            }
            Some(']') => {
                chars.next();
                // Comando do sistema operacional (título da janela), até BEL ou ESC \.
                while let Some(f) = chars.next() {
                    if f == '\u{7}' {
                        break;
                    }
                    if f == '\u{1b}' {
                        chars.next();
                        break;
                    }
                }
            }
            Some(_) => {
                chars.next();
            }
            None => {}
        }
    }
    saida
}

/// Prepara uma linha da saída: sem ANSI, só o que vem depois do último `\r` (barras de progresso),
/// sem espaços no fim, cortada no limite e mascarada. Linha vazia vira texto vazio.
pub(crate) fn limpar_linha(bruta: &str, redator: Option<&Redator>) -> String {
    let sem_ansi = tirar_ansi(bruta);
    let corpo = sem_ansi
        .trim_end_matches(['\r', '\n'])
        .rsplit('\r')
        .next()
        .unwrap_or("")
        .trim_end();
    let cortada: String = corpo.chars().take(LIMITE_CARACTERES_LINHA).collect();
    if cortada.trim().is_empty() {
        return String::new();
    }
    mascarar(&cortada, redator)
}

/// A frase do erro mais útil das últimas linhas (a última que começa com `error` ou `npm ERR!`).
pub(crate) fn resumo_do_erro(linhas: &[String]) -> Option<String> {
    linhas
        .iter()
        .rev()
        .find(|l| {
            let t = l.trim_start().to_lowercase();
            t.starts_with("error") || t.starts_with("npm err!") || t.starts_with("failed")
        })
        .map(|l| l.trim().to_string())
}

/// Acrescenta `extra` ao PATH quando ainda não está nele (o cargo instalado pelo rustup pode não
/// estar no PATH de um app aberto pelo menu Iniciar).
pub(crate) fn completar_path(path: &str, extra: &Path) -> Option<OsString> {
    let alvo = extra.to_string_lossy().to_lowercase();
    let ja_tem = std::env::split_paths(path).any(|p| {
        p.to_string_lossy()
            .trim_end_matches(['\\', '/'])
            .to_lowercase()
            == alvo
    });
    if ja_tem {
        return None;
    }
    let mut partes: Vec<PathBuf> = std::env::split_paths(path).collect();
    partes.push(extra.to_path_buf());
    std::env::join_paths(partes).ok()
}

/// Últimas `n` linhas de uma lista.
fn cauda(linhas: &VecDeque<String>, n: usize) -> Vec<String> {
    let pular = linhas.len().saturating_sub(n);
    linhas.iter().skip(pular).cloned().collect()
}

/// Linhas vivas da saída, com a contagem absoluta (para a tela não duplicar linhas).
#[derive(Debug, Default)]
struct Acumulador {
    linhas: VecDeque<String>,
    total: usize,
}

impl Acumulador {
    fn acrescentar(&mut self, novas: &[String]) {
        for l in novas {
            self.linhas.push_back(l.clone());
            if self.linhas.len() > LIMITE_LINHAS_VIVAS {
                self.linhas.pop_front();
            }
        }
        self.total += novas.len();
    }
}

// ---------------------------------------------------------------------------------------------
// Job Object: encerra o build inteiro (npm, cargo, rustc, filhos)
// ---------------------------------------------------------------------------------------------

#[cfg(windows)]
mod job {
    use std::process::Child;

    use windows::Win32::Foundation::{CloseHandle, HANDLE};
    use windows::Win32::System::JobObjects::{
        AssignProcessToJobObject, CreateJobObjectW, JobObjectExtendedLimitInformation,
        SetInformationJobObject, TerminateJobObject, JOBOBJECT_EXTENDED_LIMIT_INFORMATION,
        JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE,
    };

    /// Job Object de um build: quando o app fecha (ou o objeto é solto), tudo nele é encerrado.
    pub(super) struct Job(HANDLE);

    // SAFETY: o handle de um Job Object pode ser usado de qualquer thread.
    unsafe impl Send for Job {}
    unsafe impl Sync for Job {}

    impl Job {
        pub(super) fn novo() -> Option<Job> {
            // SAFETY: cria um Job Object anônimo; o handle é fechado no `Drop`.
            let handle = unsafe { CreateJobObjectW(None, windows::core::PCWSTR::null()) }.ok()?;
            let mut info = JOBOBJECT_EXTENDED_LIMIT_INFORMATION::default();
            info.BasicLimitInformation.LimitFlags = JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE;
            // SAFETY: a estrutura e o tamanho correspondem à classe de informação pedida.
            let ok = unsafe {
                SetInformationJobObject(
                    handle,
                    JobObjectExtendedLimitInformation,
                    &info as *const _ as *const std::ffi::c_void,
                    std::mem::size_of::<JOBOBJECT_EXTENDED_LIMIT_INFORMATION>() as u32,
                )
            };
            if ok.is_err() {
                // SAFETY: o handle acabou de ser criado aqui.
                let _ = unsafe { CloseHandle(handle) };
                return None;
            }
            Some(Job(handle))
        }

        pub(super) fn prender(&self, filho: &Child) {
            use std::os::windows::io::AsRawHandle;
            let processo = HANDLE(filho.as_raw_handle());
            // SAFETY: o handle do filho é válido enquanto `filho` existe.
            let _ = unsafe { AssignProcessToJobObject(self.0, processo) };
        }

        pub(super) fn encerrar(&self) {
            // SAFETY: o handle do Job Object é válido até o `Drop`.
            let _ = unsafe { TerminateJobObject(self.0, 1) };
        }
    }

    impl Drop for Job {
        fn drop(&mut self) {
            // SAFETY: o handle é nosso e só é fechado aqui.
            let _ = unsafe { CloseHandle(self.0) };
        }
    }
}

#[cfg(not(windows))]
mod job {
    use std::process::Child;

    pub(super) struct Job;

    impl Job {
        pub(super) fn novo() -> Option<Job> {
            Some(Job)
        }
        pub(super) fn prender(&self, _filho: &Child) {}
        pub(super) fn encerrar(&self) {}
    }
}

/// Encerra o processo e todos os seus filhos pelo PID (reforço do Job Object: um neto criado antes
/// de o filho entrar no Job escaparia dele).
fn encerrar_arvore(pid: u32) {
    #[cfg(windows)]
    {
        let mut c = Command::new("taskkill");
        c.args(["/PID", &pid.to_string(), "/T", "/F"])
            .stdout(Stdio::null())
            .stderr(Stdio::null());
        let _ = sem_janela(&mut c).status();
    }
    #[cfg(not(windows))]
    {
        let _ = Command::new("kill").args(["-9", &pid.to_string()]).status();
    }
}

// ---------------------------------------------------------------------------------------------
// O construtor: um build por vez
// ---------------------------------------------------------------------------------------------

/// O que rodar e onde.
pub(crate) struct Pedido {
    pub programa: String,
    pub argumentos: Vec<String>,
    pub repositorio: PathBuf,
    pub ambiente: Vec<(String, OsString)>,
    pub servicos: Option<Arc<ServicosCompartilhados>>,
}

struct Ativa {
    cancelar: Arc<AtomicBool>,
    parar: Arc<dyn Fn() + Send + Sync>,
}

#[derive(Default)]
struct Interno {
    ativa: Option<Ativa>,
    vivas: Acumulador,
    registro: Option<RegistroConstrucao>,
}

#[derive(Default)]
pub(crate) struct Construtor {
    interno: Mutex<Interno>,
}

fn agora() -> String {
    chrono::Local::now().to_rfc3339()
}

fn gravar_registro(arquivo: &Path, registro: &RegistroConstrucao) {
    if let (Some(pasta), Ok(json)) = (arquivo.parent(), serde_json::to_vec_pretty(registro)) {
        let _ = pastas::garantir_pasta(pasta);
        let _ = pastas::gravar_atomico(arquivo, &json);
    }
}

fn ler_registro(arquivo: &Path) -> Option<RegistroConstrucao> {
    let bruto = std::fs::read_to_string(arquivo).ok()?;
    serde_json::from_str(bruto.trim_start_matches('\u{feff}')).ok()
}

fn mensagem_de_spawn(programa: &str, erro: &std::io::Error) -> String {
    if erro.kind() == std::io::ErrorKind::NotFound {
        format!("Não encontrei o {programa} no PATH. Instale o Node e abra o app de novo.")
    } else {
        format!("Não foi possível iniciar o build: {erro}")
    }
}

fn ler_linhas(
    fonte: impl Read,
    saida: Sender<String>,
    servicos: Option<Arc<ServicosCompartilhados>>,
) {
    let mut leitor = BufReader::new(fonte);
    let mut buffer = Vec::new();
    loop {
        buffer.clear();
        match leitor.read_until(b'\n', &mut buffer) {
            Ok(0) | Err(_) => break,
            Ok(_) => {
                let redator = servicos.as_ref().and_then(|s| s.redator());
                let linha = limpar_linha(&String::from_utf8_lossy(&buffer), redator.as_ref());
                if !linha.is_empty() && saida.send(linha).is_err() {
                    break;
                }
            }
        }
    }
}

impl Construtor {
    fn travar(&self) -> MutexGuard<'_, Interno> {
        self.interno.lock().unwrap_or_else(|e| e.into_inner())
    }

    pub(crate) fn rodando(&self) -> bool {
        self.travar().ativa.is_some()
    }

    /// Começa o build. Falha se já há um rodando ou se o processo não sobe.
    pub(crate) fn iniciar(
        self: &Arc<Self>,
        pedido: Pedido,
        arquivo: PathBuf,
        emissor: Emissor,
    ) -> Result<(), String> {
        let mut interno = self.travar();
        if interno.ativa.is_some() {
            return Err("Já há um build em andamento. Espere terminar ou cancele.".into());
        }
        let inicio = SystemTime::now();
        let mut comando = Command::new(&pedido.programa);
        comando
            .args(&pedido.argumentos)
            .current_dir(&pedido.repositorio)
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped());
        for (nome, valor) in &pedido.ambiente {
            comando.env(nome, valor);
        }
        sem_janela(&mut comando);
        let mut filho = comando
            .spawn()
            .map_err(|e| mensagem_de_spawn(&pedido.programa, &e))?;
        let pid = filho.id();
        let job = job::Job::novo().map(Arc::new);
        if let Some(job) = &job {
            job.prender(&filho);
        }
        let cancelar = Arc::new(AtomicBool::new(false));
        let parar: Arc<dyn Fn() + Send + Sync> = {
            let job = job.clone();
            Arc::new(move || {
                if let Some(job) = &job {
                    job.encerrar();
                }
                encerrar_arvore(pid);
            })
        };
        let registro = RegistroConstrucao {
            situacao: SituacaoBuild::Rodando,
            repositorio: pedido.repositorio.to_string_lossy().into_owned(),
            iniciado_em: agora(),
            terminado_em: None,
            mensagem: None,
            ultimas_linhas: Vec::new(),
            instalador: None,
            versao: None,
        };
        gravar_registro(&arquivo, &registro);
        interno.vivas = Acumulador::default();
        interno.registro = Some(registro);
        interno.ativa = Some(Ativa {
            cancelar: cancelar.clone(),
            parar,
        });
        drop(interno);

        let (envio, recebimento) = mpsc::channel::<String>();
        let servicos_out = pedido.servicos.clone();
        if let Some(saida) = filho.stdout.take() {
            let envio = envio.clone();
            std::thread::spawn(move || ler_linhas(saida, envio, servicos_out));
        }
        let servicos_err = pedido.servicos.clone();
        if let Some(saida) = filho.stderr.take() {
            let envio = envio.clone();
            std::thread::spawn(move || ler_linhas(saida, envio, servicos_err));
        }
        drop(envio);

        emissor(Evento::Mudou);
        let este = Arc::clone(self);
        let repositorio = pedido.repositorio;
        std::thread::spawn(move || {
            este.supervisionar(
                filho,
                recebimento,
                Contexto {
                    arquivo,
                    repositorio,
                    inicio,
                    cancelar,
                    emissor,
                    _job: job,
                },
            );
        });
        Ok(())
    }

    /// Pede para encerrar o build em andamento (npm, cargo e todos os filhos).
    pub(crate) fn cancelar(&self) -> Result<(), String> {
        let interno = self.travar();
        let ativa = interno
            .ativa
            .as_ref()
            .ok_or("Não há build em andamento para cancelar.")?;
        ativa.cancelar.store(true, Ordering::SeqCst);
        let parar = ativa.parar.clone();
        drop(interno);
        parar();
        Ok(())
    }

    /// Recebe as linhas, repassa à tela em lotes e, quando o processo sai, grava o resultado.
    fn supervisionar(
        self: Arc<Self>,
        mut filho: Child,
        recebimento: mpsc::Receiver<String>,
        ctx: Contexto,
    ) {
        let mut lote: Vec<String> = Vec::new();
        let mut ultimo_lote = Instant::now();
        let mut ultima_gravacao = Instant::now();
        let mut saiu: Option<(Instant, std::process::ExitStatus)> = None;
        loop {
            match recebimento.recv_timeout(INTERVALO_LOTE) {
                Ok(l) => lote.push(l),
                Err(RecvTimeoutError::Timeout) => {}
                Err(RecvTimeoutError::Disconnected) => break,
            }
            while let Ok(l) = recebimento.try_recv() {
                lote.push(l);
                if lote.len() >= 500 {
                    break;
                }
            }
            if !lote.is_empty() && ultimo_lote.elapsed() >= INTERVALO_LOTE {
                self.publicar(&mut lote, &ctx.emissor);
                ultimo_lote = Instant::now();
            }
            if ultima_gravacao.elapsed() >= INTERVALO_GRAVACAO {
                self.gravar_parcial(&ctx.arquivo);
                ultima_gravacao = Instant::now();
            }
            if saiu.is_none() {
                if let Ok(Some(status)) = filho.try_wait() {
                    saiu = Some((Instant::now(), status));
                }
            }
            if let Some((quando, _)) = &saiu {
                if quando.elapsed() >= ESPERA_CANOS {
                    break;
                }
            }
        }
        while let Ok(l) = recebimento.try_recv() {
            lote.push(l);
        }
        self.publicar(&mut lote, &ctx.emissor);
        let status = match saiu {
            Some((_, status)) => status.code(),
            None => filho.wait().ok().and_then(|s| s.code()),
        };
        self.concluir(status, &ctx);
    }

    fn publicar(&self, lote: &mut Vec<String>, emissor: &Emissor) {
        if lote.is_empty() {
            return;
        }
        let linhas = std::mem::take(lote);
        let total = {
            let mut interno = self.travar();
            interno.vivas.acrescentar(&linhas);
            let total = interno.vivas.total;
            let ultimas = cauda(&interno.vivas.linhas, LIMITE_LINHAS_REGISTRO);
            if let Some(registro) = interno.registro.as_mut() {
                registro.ultimas_linhas = ultimas;
            }
            total
        };
        emissor(Evento::Linhas(total, linhas));
    }

    fn gravar_parcial(&self, arquivo: &Path) {
        let registro = self.travar().registro.clone();
        if let Some(registro) = registro {
            if registro.situacao == SituacaoBuild::Rodando {
                gravar_registro(arquivo, &registro);
            }
        }
    }

    fn concluir(&self, codigo: Option<i32>, ctx: &Contexto) {
        let cancelado = ctx.cancelar.load(Ordering::SeqCst);
        let ultimas = {
            let interno = self.travar();
            cauda(&interno.vivas.linhas, LIMITE_LINHAS_REGISTRO)
        };
        let mut versao = None;
        let mut instalador = None;
        let (situacao, mensagem) = if cancelado {
            (
                SituacaoBuild::Cancelado,
                "Build cancelado. O instalador anterior continua valendo.".to_string(),
            )
        } else if codigo == Some(0) {
            match localizar_instalador(&ctx.repositorio, ctx.inicio) {
                Ok(caminho) => {
                    versao = ler_versao(&ctx.repositorio);
                    instalador = Some(caminho.to_string_lossy().into_owned());
                    (SituacaoBuild::Concluido, "Instalador pronto.".to_string())
                }
                Err(motivo) => (SituacaoBuild::Erro, motivo),
            }
        } else {
            let base = match codigo {
                Some(c) => format!("O build falhou (código {c}). O instalador anterior continua valendo."),
                None => "O build foi encerrado sem código de saída. O instalador anterior continua valendo."
                    .to_string(),
            };
            let mensagem = match resumo_do_erro(&ultimas) {
                Some(erro) => format!("{base} {erro}"),
                None => base,
            };
            (SituacaoBuild::Erro, mensagem)
        };
        let iniciado_em = self
            .travar()
            .registro
            .as_ref()
            .map(|r| r.iniciado_em.clone())
            .unwrap_or_else(agora);
        let registro = RegistroConstrucao {
            situacao,
            repositorio: ctx.repositorio.to_string_lossy().into_owned(),
            iniciado_em,
            terminado_em: Some(agora()),
            mensagem: Some(mensagem),
            ultimas_linhas: ultimas,
            instalador,
            versao,
        };
        gravar_registro(&ctx.arquivo, &registro);
        {
            let mut interno = self.travar();
            interno.registro = Some(registro);
            interno.ativa = None;
        }
        (ctx.emissor)(Evento::Mudou);
    }

    /// O registro mais recente: o da memória ou o do disco. Um "rodando" do disco sem build vivo é
    /// de um app que fechou no meio: vira "interrompido" (e é regravado assim).
    fn registro(&self, arquivo: &Path) -> Option<RegistroConstrucao> {
        if let Some(registro) = self.travar().registro.clone() {
            return Some(registro);
        }
        let mut registro = ler_registro(arquivo)?;
        if registro.situacao == SituacaoBuild::Rodando {
            registro.situacao = SituacaoBuild::Interrompido;
            registro.terminado_em = Some(agora());
            registro.mensagem = Some(
                "O app fechou durante o build, então ele foi interrompido. O instalador anterior continua valendo."
                    .to_string(),
            );
            gravar_registro(arquivo, &registro);
        }
        Some(registro)
    }

    /// Linhas e contagem absoluta para a tela.
    fn linhas(&self, registro: Option<&RegistroConstrucao>) -> (Vec<String>, usize) {
        let interno = self.travar();
        if interno.vivas.total > 0 {
            return (
                cauda(&interno.vivas.linhas, LIMITE_LINHAS_VIVAS),
                interno.vivas.total,
            );
        }
        let linhas = registro
            .map(|r| r.ultimas_linhas.clone())
            .unwrap_or_default();
        let total = linhas.len();
        (linhas, total)
    }
}

struct Contexto {
    arquivo: PathBuf,
    repositorio: PathBuf,
    inicio: SystemTime,
    cancelar: Arc<AtomicBool>,
    emissor: Emissor,
    /// Mantém o Job Object vivo até o fim; soltá-lo encerra o que restar do build.
    _job: Option<Arc<job::Job>>,
}

// ---------------------------------------------------------------------------------------------
// Comandos
// ---------------------------------------------------------------------------------------------

static CONSTRUTOR: LazyLock<Arc<Construtor>> = LazyLock::new(|| Arc::new(Construtor::default()));

fn caminho_dados(nome: &str) -> PathBuf {
    pastas::pasta_dados().join(nome)
}

fn ler_config() -> ConfigConstrucao {
    std::fs::read_to_string(caminho_dados(ARQUIVO_CONFIG))
        .ok()
        .and_then(|t| serde_json::from_str(t.trim_start_matches('\u{feff}')).ok())
        .unwrap_or_default()
}

fn gravar_config(config: &ConfigConstrucao) -> Result<(), String> {
    let pasta = pastas::pasta_dados();
    pastas::garantir_pasta(&pasta).map_err(texto)?;
    let json = serde_json::to_vec_pretty(config).map_err(texto)?;
    pastas::gravar_atomico(&pasta.join(ARQUIVO_CONFIG), &json).map_err(texto)
}

fn montar_estado(construtor: &Construtor, sugestao: Option<String>) -> EstadoConstrucao {
    let repositorio = ler_config().repositorio.filter(|r| !r.trim().is_empty());
    let validacao = repositorio
        .as_deref()
        .map(|r| validar_repositorio(Path::new(r)));
    let registro = construtor.registro(&caminho_dados(ARQUIVO_RESULTADO));
    let (linhas, linhas_total) = construtor.linhas(registro.as_ref());
    EstadoConstrucao {
        comando: COMANDO_EXIBIDO.to_string(),
        repositorio_valido: matches!(validacao, Some(Ok(()))),
        motivo_invalido: validacao.and_then(|v| v.err()),
        repositorio,
        sugestao,
        rodando: construtor.rodando(),
        registro,
        linhas,
        linhas_total,
    }
}

/// Sugestão da pasta do repositório (só quando nada foi escolhido).
async fn sugestao(estado: &EstadoApp) -> Option<String> {
    if ler_config().repositorio.is_some() {
        return None;
    }
    let projetos = estado
        .servico
        .lock()
        .await
        .pastas_projeto()
        .map(|p| p.pastas)
        .unwrap_or_default();
    let exe = std::env::current_exe().ok()?;
    sugerir_repositorio(&exe, &projetos).map(|p| p.to_string_lossy().into_owned())
}

#[tauri::command]
pub(crate) async fn construcao_estado(
    estado: State<'_, EstadoApp>,
) -> Result<EstadoConstrucao, String> {
    let sugerida = sugestao(&estado).await;
    Ok(montar_estado(&CONSTRUTOR, sugerida))
}

#[tauri::command]
pub(crate) async fn construcao_definir_repositorio(
    estado: State<'_, EstadoApp>,
    caminho: Option<String>,
) -> Result<EstadoConstrucao, String> {
    if CONSTRUTOR.rodando() {
        return Err("Há um build em andamento. Cancele-o antes de trocar a pasta.".into());
    }
    let caminho = caminho
        .map(|c| c.trim().to_string())
        .filter(|c| !c.is_empty());
    if let Some(c) = caminho.as_deref() {
        validar_repositorio(Path::new(c))?;
    }
    gravar_config(&ConfigConstrucao {
        repositorio: caminho,
    })?;
    let sugerida = sugestao(&estado).await;
    Ok(montar_estado(&CONSTRUTOR, sugerida))
}

/// Ambiente do build: sem cores nem barras de progresso na saída e com o cargo no PATH.
fn ambiente_do_build() -> Vec<(String, OsString)> {
    let mut ambiente: Vec<(String, OsString)> = vec![
        ("NO_COLOR".into(), "1".into()),
        ("FORCE_COLOR".into(), "0".into()),
        ("CARGO_TERM_COLOR".into(), "never".into()),
        ("CARGO_TERM_PROGRESS_WHEN".into(), "never".into()),
    ];
    if let (Some(home), Some(path)) = (std::env::var_os("USERPROFILE"), std::env::var_os("PATH")) {
        let cargo_bin = PathBuf::from(home).join(".cargo").join("bin");
        if cargo_bin.is_dir() {
            if let Some(novo) = completar_path(&path.to_string_lossy(), &cargo_bin) {
                ambiente.push(("PATH".into(), novo));
            }
        }
    }
    ambiente
}

#[tauri::command]
pub(crate) async fn construcao_iniciar(
    app: AppHandle,
    estado: State<'_, EstadoApp>,
) -> Result<EstadoConstrucao, String> {
    let repositorio = ler_config()
        .repositorio
        .filter(|r| !r.trim().is_empty())
        .ok_or("Escolha a pasta do repositório do app antes de gerar o instalador.")?;
    let pasta = PathBuf::from(&repositorio);
    validar_repositorio(&pasta)?;
    let emissor: Emissor = {
        let app = app.clone();
        Arc::new(move |evento| match evento {
            Evento::Linhas(total, linhas) => {
                let _ = app.emit(EVENTO_LINHAS, LoteLinhas { total, linhas });
            }
            Evento::Mudou => {
                let _ = app.emit(EVENTO_MUDOU, ());
            }
        })
    };
    let servicos = estado.servico.lock().await.servicos();
    CONSTRUTOR.iniciar(
        Pedido {
            programa: PROGRAMA_BUILD.to_string(),
            argumentos: ARGUMENTOS_BUILD.iter().map(|a| a.to_string()).collect(),
            repositorio: pasta,
            ambiente: ambiente_do_build(),
            servicos,
        },
        caminho_dados(ARQUIVO_RESULTADO),
        emissor,
    )?;
    let sugerida = sugestao(&estado).await;
    Ok(montar_estado(&CONSTRUTOR, sugerida))
}

#[tauri::command]
pub(crate) async fn construcao_cancelar(
    estado: State<'_, EstadoApp>,
) -> Result<EstadoConstrucao, String> {
    CONSTRUTOR.cancelar()?;
    let sugerida = sugestao(&estado).await;
    Ok(montar_estado(&CONSTRUTOR, sugerida))
}

#[cfg(test)]
mod testes {
    use super::*;

    fn repo_falso(dir: &Path) -> PathBuf {
        let repo = dir.join("repo");
        std::fs::create_dir_all(repo.join("src-tauri")).unwrap();
        std::fs::write(repo.join("Cargo.toml"), "[workspace]\n").unwrap();
        std::fs::write(
            repo.join("src-tauri").join("tauri.conf.json"),
            "\u{feff}{\"productName\":\"X\",\"version\":\"1.2.3\"}",
        )
        .unwrap();
        repo
    }

    #[test]
    fn valida_o_repositorio_pelos_dois_arquivos() {
        let dir = tempfile::tempdir().unwrap();
        let repo = repo_falso(dir.path());
        assert!(validar_repositorio(&repo).is_ok());
        assert_eq!(ler_versao(&repo).as_deref(), Some("1.2.3"));

        std::fs::remove_file(repo.join("src-tauri").join("tauri.conf.json")).unwrap();
        assert!(validar_repositorio(&repo)
            .unwrap_err()
            .contains("tauri.conf.json"));
        std::fs::remove_file(repo.join("Cargo.toml")).unwrap();
        assert!(validar_repositorio(&repo)
            .unwrap_err()
            .contains("Cargo.toml"));
        assert!(validar_repositorio(&dir.path().join("nao-existe"))
            .unwrap_err()
            .contains("não existe"));
    }

    #[test]
    fn sugere_o_repositorio_acima_do_executavel_ou_da_lista_de_projetos() {
        let dir = tempfile::tempdir().unwrap();
        let repo = repo_falso(dir.path());
        let exe = repo.join("target").join("debug").join("app.exe");
        assert_eq!(sugerir_repositorio(&exe, &[]), Some(repo.clone()));
        // Instalado em outro lugar: cai na lista de projetos.
        let instalado = dir.path().join("Programas").join("app.exe");
        let projetos = vec![
            dir.path().join("outro").to_string_lossy().into_owned(),
            repo.to_string_lossy().into_owned(),
        ];
        assert_eq!(sugerir_repositorio(&instalado, &projetos), Some(repo));
        assert_eq!(sugerir_repositorio(&instalado, &[]), None);
    }

    #[test]
    fn instalador_antigo_nao_conta_como_novo() {
        let dir = tempfile::tempdir().unwrap();
        let repo = repo_falso(dir.path());
        let nsis = pasta_nsis(&repo);
        std::fs::create_dir_all(&nsis).unwrap();
        let antigo = nsis.join("App_0.1.0_x64-setup.exe");
        std::fs::write(&antigo, b"x").unwrap();
        // O build começou depois de o instalador existir (mais de 2 s depois).
        let desde = SystemTime::now() + Duration::from_secs(60);
        assert!(localizar_instalador(&repo, desde)
            .unwrap_err()
            .contains("nenhum instalador novo"));
        // Começou antes: vale.
        let desde = SystemTime::now() - Duration::from_secs(60);
        assert_eq!(localizar_instalador(&repo, desde).unwrap(), antigo);
    }

    #[test]
    fn sem_pasta_do_instalador_e_erro_claro() {
        let dir = tempfile::tempdir().unwrap();
        let repo = repo_falso(dir.path());
        assert!(localizar_instalador(&repo, SystemTime::now())
            .unwrap_err()
            .contains("pasta do instalador não existe"));
    }

    #[test]
    fn limpa_ansi_retorno_de_carro_e_mascara_segredos() {
        assert_eq!(
            limpar_linha(
                "\u{1b}[1m\u{1b}[32m   Compiling\u{1b}[0m serde v1.0\r\n",
                None
            ),
            "   Compiling serde v1.0"
        );
        assert_eq!(
            limpar_linha("baixando 10%\rbaixando 90%\r\n", None),
            "baixando 90%"
        );
        assert_eq!(limpar_linha("   \r\n", None), "");
        let mascarada = limpar_linha("usando SENHA=hunter2 no build", None);
        assert!(!mascarada.contains("hunter2"), "{mascarada}");
        let redator: Redator = Arc::new(|t: &str| t.replace("segredo-cofre-build", "***"));
        assert_eq!(
            limpar_linha("usando segredo-cofre-build", Some(&redator)),
            "usando ***"
        );
        let longa = "a".repeat(LIMITE_CARACTERES_LINHA + 500);
        assert!(limpar_linha(&longa, None).chars().count() <= LIMITE_CARACTERES_LINHA);
    }

    #[test]
    fn resume_o_erro_pela_ultima_linha_de_erro() {
        let linhas = vec![
            "Compiling a".to_string(),
            "error[E0432]: unresolved import".to_string(),
            "  --> src/lib.rs:1".to_string(),
            "error: could not compile `app`".to_string(),
            "npm ERR! code 1".to_string(),
            "tail".to_string(),
        ];
        assert_eq!(resumo_do_erro(&linhas).as_deref(), Some("npm ERR! code 1"));
        assert_eq!(resumo_do_erro(&["ok".to_string()]), None);
    }

    #[test]
    fn completa_o_path_so_quando_falta() {
        let extra = Path::new(r"C:\Users\x\.cargo\bin");
        let sem = std::env::join_paths([r"C:\a", r"C:\b"]).unwrap();
        let novo = completar_path(&sem.to_string_lossy(), extra).unwrap();
        assert!(novo.to_string_lossy().to_lowercase().contains(".cargo"));
        let com = std::env::join_paths([r"C:\a", r"c:\users\x\.CARGO\bin\"]).unwrap();
        assert!(completar_path(&com.to_string_lossy(), extra).is_none());
    }

    #[test]
    fn acumulador_limita_e_conta() {
        let mut a = Acumulador::default();
        let novas: Vec<String> = (0..LIMITE_LINHAS_VIVAS + 10)
            .map(|i| i.to_string())
            .collect();
        a.acrescentar(&novas);
        assert_eq!(a.total, LIMITE_LINHAS_VIVAS + 10);
        assert_eq!(a.linhas.len(), LIMITE_LINHAS_VIVAS);
        assert_eq!(a.linhas.front().map(String::as_str), Some("10"));
        assert_eq!(
            cauda(&a.linhas, 2),
            vec![
                (LIMITE_LINHAS_VIVAS + 8).to_string(),
                (LIMITE_LINHAS_VIVAS + 9).to_string()
            ]
        );
    }

    #[test]
    fn registro_rodando_do_disco_vira_interrompido() {
        let dir = tempfile::tempdir().unwrap();
        let arquivo = dir.path().join(ARQUIVO_RESULTADO);
        gravar_registro(
            &arquivo,
            &RegistroConstrucao {
                situacao: SituacaoBuild::Rodando,
                repositorio: "C:\\repo".into(),
                iniciado_em: agora(),
                terminado_em: None,
                mensagem: None,
                ultimas_linhas: vec!["Compiling x".into()],
                instalador: None,
                versao: None,
            },
        );
        let construtor = Construtor::default();
        let registro = construtor.registro(&arquivo).unwrap();
        assert_eq!(registro.situacao, SituacaoBuild::Interrompido);
        assert!(registro
            .mensagem
            .unwrap()
            .contains("fechou durante o build"));
        assert_eq!(registro.ultimas_linhas, vec!["Compiling x".to_string()]);
        // O que ficou no disco também mudou.
        assert_eq!(
            ler_registro(&arquivo).unwrap().situacao,
            SituacaoBuild::Interrompido
        );
    }

    #[test]
    fn cancelar_sem_build_e_erro() {
        assert!(Construtor::default().cancelar().is_err());
    }

    /// Coleta os eventos do construtor para os testes.
    fn coletor() -> (Emissor, Arc<Mutex<Vec<String>>>) {
        let linhas = Arc::new(Mutex::new(Vec::new()));
        let destino = linhas.clone();
        let emissor: Emissor = Arc::new(move |e| {
            if let Evento::Linhas(_, novas) = e {
                destino.lock().unwrap().extend(novas);
            }
        });
        (emissor, linhas)
    }

    #[cfg(windows)]
    fn esperar_fim(construtor: &Construtor, limite: Duration) {
        let inicio = Instant::now();
        while construtor.rodando() {
            assert!(inicio.elapsed() < limite, "o build não terminou a tempo");
            std::thread::sleep(Duration::from_millis(50));
        }
    }

    #[cfg(windows)]
    fn pedido_cmd(repo: &Path, script: &str) -> Pedido {
        std::fs::write(repo.join("build.cmd"), script).unwrap();
        Pedido {
            programa: "cmd".into(),
            argumentos: vec!["/C".into(), r".\build.cmd".into()],
            repositorio: repo.to_path_buf(),
            ambiente: Vec::new(),
            servicos: None,
        }
    }

    #[cfg(windows)]
    #[test]
    fn build_que_gera_instalador_conclui_com_versao_e_saida_mascarada() {
        let dir = tempfile::tempdir().unwrap();
        let repo = repo_falso(dir.path());
        std::fs::create_dir_all(pasta_nsis(&repo)).unwrap();
        let arquivo = dir.path().join(ARQUIVO_RESULTADO);
        let construtor = Arc::new(Construtor::default());
        let (emissor, linhas) = coletor();
        let pedido = pedido_cmd(
            &repo,
            "@echo off\r\necho Compiling app\r\necho usando SENHA=hunter2\r\necho x> target\\release\\bundle\\nsis\\App_1.2.3_x64-setup.exe\r\n",
        );
        construtor
            .iniciar(pedido, arquivo.clone(), emissor)
            .unwrap();
        esperar_fim(&construtor, Duration::from_secs(30));
        let registro = construtor.registro(&arquivo).unwrap();
        assert_eq!(registro.situacao, SituacaoBuild::Concluido, "{registro:?}");
        assert_eq!(registro.versao.as_deref(), Some("1.2.3"));
        assert!(registro
            .instalador
            .unwrap()
            .ends_with("App_1.2.3_x64-setup.exe"));
        let vistas = linhas.lock().unwrap().join("\n");
        assert!(vistas.contains("Compiling app"));
        assert!(!vistas.contains("hunter2"), "{vistas}");
        // O resultado ficou no disco.
        assert_eq!(
            ler_registro(&arquivo).unwrap().situacao,
            SituacaoBuild::Concluido
        );
    }

    #[cfg(windows)]
    #[test]
    fn build_que_falha_mostra_o_erro_e_nao_gera_instalador() {
        let dir = tempfile::tempdir().unwrap();
        let repo = repo_falso(dir.path());
        let arquivo = dir.path().join(ARQUIVO_RESULTADO);
        let construtor = Arc::new(Construtor::default());
        let (emissor, _) = coletor();
        let pedido = pedido_cmd(
            &repo,
            "@echo off\r\necho Compiling app\r\necho error: could not compile app 1>&2\r\nexit /b 3\r\n",
        );
        construtor
            .iniciar(pedido, arquivo.clone(), emissor)
            .unwrap();
        esperar_fim(&construtor, Duration::from_secs(30));
        let registro = construtor.registro(&arquivo).unwrap();
        assert_eq!(registro.situacao, SituacaoBuild::Erro);
        let mensagem = registro.mensagem.unwrap();
        assert!(mensagem.contains("código 3"), "{mensagem}");
        assert!(mensagem.contains("could not compile"), "{mensagem}");
        assert!(
            mensagem.contains("instalador anterior continua"),
            "{mensagem}"
        );
        assert!(registro.instalador.is_none());
        assert!(registro
            .ultimas_linhas
            .iter()
            .any(|l| l.contains("Compiling app")));
    }

    #[cfg(windows)]
    #[test]
    fn so_um_build_por_vez_e_cancelar_encerra_a_arvore() {
        let dir = tempfile::tempdir().unwrap();
        let repo = repo_falso(dir.path());
        let arquivo = dir.path().join(ARQUIVO_RESULTADO);
        let construtor = Arc::new(Construtor::default());
        let (emissor, _) = coletor();
        // Um filho (ping) que levaria 60 s: o cancelamento tem que matar a árvore.
        let pedido = pedido_cmd(
            &repo,
            "@echo off\r\necho comecou\r\nping -n 60 127.0.0.1 > nul\r\n",
        );
        construtor
            .iniciar(pedido, arquivo.clone(), emissor.clone())
            .unwrap();
        assert!(construtor.rodando());
        let segundo = pedido_cmd(&repo, "@echo off\r\necho outro\r\n");
        let erro = construtor
            .iniciar(segundo, arquivo.clone(), emissor)
            .unwrap_err();
        assert!(erro.contains("Já há um build"), "{erro}");
        let inicio = Instant::now();
        construtor.cancelar().unwrap();
        esperar_fim(&construtor, Duration::from_secs(20));
        assert!(inicio.elapsed() < Duration::from_secs(20));
        let registro = construtor.registro(&arquivo).unwrap();
        assert_eq!(registro.situacao, SituacaoBuild::Cancelado);
        assert!(registro.instalador.is_none());
    }

    #[cfg(windows)]
    #[test]
    fn programa_inexistente_da_mensagem_clara_e_nao_deixa_build_preso() {
        let dir = tempfile::tempdir().unwrap();
        let repo = repo_falso(dir.path());
        let arquivo = dir.path().join(ARQUIVO_RESULTADO);
        let construtor = Arc::new(Construtor::default());
        let (emissor, _) = coletor();
        let pedido = Pedido {
            programa: "programa-que-nao-existe-aie76".into(),
            argumentos: Vec::new(),
            repositorio: repo,
            ambiente: Vec::new(),
            servicos: None,
        };
        let erro = construtor.iniciar(pedido, arquivo, emissor).unwrap_err();
        assert!(erro.contains("PATH"), "{erro}");
        assert!(!construtor.rodando());
    }
}
