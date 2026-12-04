//! Observador de sistema de arquivos para transcripts, Antigravity e spool dos hooks.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{mpsc, Arc, Mutex};
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant};

use ai_ecosystem_core::pastas::garantir_pasta;
use notify::event::{AccessKind, AccessMode};
use notify::{Event, EventKind, RecommendedWatcher, RecursiveMode, Watcher};

const INTERVALO_RETENTATIVA: Duration = Duration::from_secs(10);

/// Mensagens enfileiradas na thread de trabalho do módulo de logs.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Mensagem {
    Reconciliar {
        forcar: bool,
    },
    Spool,
    Transcript(PathBuf),
    Antigravity(Option<String>),
    /// Sincroniza todas as conversas do Grok Build.
    Grok,
    Parar,
}

/// Pastas monitoradas pelo observador de logs.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AlvosObservador {
    pub projetos_claude: PathBuf,
    pub homes_antigravity: Vec<PathBuf>,
    pub spool: PathBuf,
}

enum EventoInterno {
    Fs(notify::Result<Event>),
    Parar,
}

/// Observador de arquivos com coalescência por chave e retentativa para pastas ausentes.
pub struct ObservadorLogs {
    ativo: Arc<AtomicBool>,
    parado: Arc<AtomicBool>,
    tx_eventos: Option<mpsc::Sender<EventoInterno>>,
    tx_retentativa: Option<mpsc::Sender<()>>,
    watcher: Option<Arc<Mutex<Option<RecommendedWatcher>>>>,
    thread_debounce: Option<JoinHandle<()>>,
    thread_retentativa: Option<JoinHandle<()>>,
}

impl ObservadorLogs {
    /// Inicia os observadores de arquivos para Claude, Antigravity e spool, coalescendo eventos pelo `debounce`.
    pub fn iniciar(
        alvos: AlvosObservador,
        debounce: Duration,
        enviar: Box<dyn Fn(Mensagem) + Send + Sync>,
    ) -> Self {
        let _ = garantir_pasta(&alvos.spool);

        let ativo = Arc::new(AtomicBool::new(false));
        let parado = Arc::new(AtomicBool::new(false));
        let (tx_eventos, rx_eventos) = mpsc::channel::<EventoInterno>();

        let tx_watcher = tx_eventos.clone();
        let watcher_res = notify::recommended_watcher(move |res| {
            let _ = tx_watcher.send(EventoInterno::Fs(res));
        });

        let watcher_arc = match watcher_res {
            Ok(w) => Arc::new(Mutex::new(Some(w))),
            Err(_) => {
                return Self {
                    ativo,
                    parado,
                    tx_eventos: None,
                    tx_retentativa: None,
                    watcher: None,
                    thread_debounce: None,
                    thread_retentativa: None,
                };
            }
        };

        let mut destinos = Vec::new();
        destinos.push((alvos.projetos_claude.clone(), RecursiveMode::Recursive));
        for home in &alvos.homes_antigravity {
            destinos.push((home.join("brain"), RecursiveMode::Recursive));
            destinos.push((home.join("conversations"), RecursiveMode::NonRecursive));
        }
        destinos.push((alvos.spool.clone(), RecursiveMode::NonRecursive));

        let mut pendentes = Vec::new();
        let mut algum_ativo = false;
        {
            if let Ok(mut guarda) = watcher_arc.lock() {
                if let Some(ref mut watcher) = *guarda {
                    for (pasta, modo) in destinos {
                        if pasta.exists() && watcher.watch(&pasta, modo).is_ok() {
                            algum_ativo = true;
                        } else {
                            pendentes.push((pasta, modo));
                        }
                    }
                }
            }
        }
        ativo.store(algum_ativo, Ordering::Relaxed);

        let pendentes_arc = Arc::new(Mutex::new(pendentes));
        let (tx_retentativa, rx_retentativa) = mpsc::channel::<()>();

        let watcher_ret = Arc::clone(&watcher_arc);
        let pendentes_ret = Arc::clone(&pendentes_arc);
        let ativo_ret = Arc::clone(&ativo);
        let parado_ret = Arc::clone(&parado);
        let thread_retentativa = thread::Builder::new()
            .name("ai-logs-obs-retentativa".to_string())
            .spawn(move || loop {
                match rx_retentativa.recv_timeout(INTERVALO_RETENTATIVA) {
                    Ok(()) | Err(mpsc::RecvTimeoutError::Disconnected) => break,
                    Err(mpsc::RecvTimeoutError::Timeout) => {}
                }
                if parado_ret.load(Ordering::Relaxed) {
                    break;
                }

                let lista = match pendentes_ret.lock() {
                    Ok(mut g) => std::mem::take(&mut *g),
                    Err(_) => break,
                };
                if lista.is_empty() {
                    continue;
                }

                let mut restantes = Vec::new();
                if let Ok(mut guarda) = watcher_ret.lock() {
                    if let Some(ref mut watcher) = *guarda {
                        for (pasta, modo) in lista {
                            if pasta.exists() && watcher.watch(&pasta, modo).is_ok() {
                                ativo_ret.store(true, Ordering::Relaxed);
                            } else {
                                restantes.push((pasta, modo));
                            }
                        }
                    }
                }
                if !restantes.is_empty() {
                    if let Ok(mut g) = pendentes_ret.lock() {
                        g.extend(restantes);
                    }
                }
            })
            .ok();

        let thread_debounce = thread::Builder::new()
            .name("ai-logs-obs-debounce".to_string())
            .spawn(move || loop_debounce(rx_eventos, alvos, debounce, enviar))
            .ok();

        Self {
            ativo,
            parado,
            tx_eventos: Some(tx_eventos),
            tx_retentativa: Some(tx_retentativa),
            watcher: Some(watcher_arc),
            thread_debounce,
            thread_retentativa,
        }
    }

    /// Indica se pelo menos uma pasta alvo está sendo observada no momento.
    pub fn ativo(&self) -> bool {
        self.ativo.load(Ordering::Relaxed) && !self.parado.load(Ordering::Relaxed)
    }

    /// Devolve a flag compartilhada que sinaliza se o observador está ativo.
    pub fn flag_ativo(&self) -> Arc<AtomicBool> {
        Arc::clone(&self.ativo)
    }

    /// Encerra as threads e libera o observador do sistema operacional.
    pub fn parar(mut self) {
        self.encerrar();
    }

    fn encerrar(&mut self) {
        if self.parado.swap(true, Ordering::SeqCst) {
            return;
        }
        self.ativo.store(false, Ordering::Relaxed);

        if let Some(ref watcher_arc) = self.watcher {
            if let Ok(mut guarda) = watcher_arc.lock() {
                let _ = guarda.take();
            }
        }
        if let Some(tx) = self.tx_retentativa.take() {
            let _ = tx.send(());
        }
        if let Some(tx) = self.tx_eventos.take() {
            let _ = tx.send(EventoInterno::Parar);
        }
        if let Some(handle) = self.thread_retentativa.take() {
            let _ = handle.join();
        }
        if let Some(handle) = self.thread_debounce.take() {
            let _ = handle.join();
        }
    }
}

impl Drop for ObservadorLogs {
    fn drop(&mut self) {
        self.encerrar();
    }
}

/// Classifica um caminho alterado em uma mensagem para o motor, ou `None` se estiver fora dos alvos.
pub fn classificar_caminho(alvos: &AlvosObservador, caminho: &Path) -> Option<Mensagem> {
    if let Some(partes_spool) = partes_relativas(&alvos.spool, caminho) {
        if partes_spool.len() == 1 {
            let nome = &partes_spool[0];
            if eh_arquivo_json(nome) {
                return Some(Mensagem::Spool);
            }
        }
        return None;
    }

    if let Some(partes_claude) = partes_relativas(&alvos.projetos_claude, caminho) {
        if partes_claude.len() == 2 {
            let arquivo = &partes_claude[1];
            if eh_jsonl_valido(arquivo) {
                return Some(Mensagem::Transcript(
                    alvos.projetos_claude.join(&partes_claude[0]).join(arquivo),
                ));
            }
            return None;
        }
        if partes_claude.len() == 4
            && partes_claude[2] == "subagents"
            && partes_claude[3].starts_with("agent-")
            && eh_jsonl_valido(&partes_claude[3])
            && !partes_claude[1].is_empty()
        {
            let pai = alvos
                .projetos_claude
                .join(&partes_claude[0])
                .join(format!("{}.jsonl", partes_claude[1]));
            return Some(Mensagem::Transcript(pai));
        }
        return None;
    }

    for home in &alvos.homes_antigravity {
        if let Some(partes) = partes_relativas(home, caminho) {
            if partes.len() >= 3
                && partes[0] == "brain"
                && !partes[1].is_empty()
                && partes.last().map(String::as_str) == Some("transcript_full.jsonl")
            {
                return Some(Mensagem::Antigravity(Some(partes[1].clone())));
            }
            if partes.len() == 2 && partes[0] == "conversations" {
                if let Some(id) = extrair_id_conversa_antigravity(&partes[1]) {
                    return Some(Mensagem::Antigravity(Some(id)));
                }
            }
        }
    }

    None
}

fn eh_arquivo_json(nome: &str) -> bool {
    nome.len() > ".json".len() && nome.to_ascii_lowercase().ends_with(".json")
}

fn eh_jsonl_valido(nome: &str) -> bool {
    nome.len() > ".jsonl".len() && nome.to_ascii_lowercase().ends_with(".jsonl")
}

fn extrair_id_conversa_antigravity(nome: &str) -> Option<String> {
    let minusculo = nome.to_ascii_lowercase();
    if minusculo.ends_with(".db-wal") && nome.len() > ".db-wal".len() {
        let base = &nome[..nome.len() - ".db-wal".len()];
        return (!base.is_empty()).then(|| base.to_string());
    }
    if minusculo.ends_with(".db") && nome.len() > ".db".len() {
        let base = &nome[..nome.len() - ".db".len()];
        return (!base.is_empty()).then(|| base.to_string());
    }
    None
}

fn partes_relativas(base: &Path, alvo: &Path) -> Option<Vec<String>> {
    let base_norm = normalizar_barra(&base.to_string_lossy());
    let alvo_norm = normalizar_barra(&alvo.to_string_lossy());

    let resto = if cfg!(windows) {
        let base_low = base_norm.to_ascii_lowercase();
        let alvo_low = alvo_norm.to_ascii_lowercase();
        if !alvo_low.starts_with(&base_low) {
            return None;
        }
        &alvo_norm[base_norm.len()..]
    } else {
        alvo_norm.strip_prefix(&base_norm)?
    };

    if resto.is_empty() {
        return None;
    }
    if !base_norm.ends_with('/') && !resto.starts_with('/') {
        return None;
    }

    let partes: Vec<String> = resto
        .trim_start_matches('/')
        .split('/')
        .filter(|p| !p.is_empty())
        .map(str::to_string)
        .collect();
    if partes.is_empty() {
        None
    } else {
        Some(partes)
    }
}

fn normalizar_barra(texto: &str) -> String {
    let sem_unc = texto
        .strip_prefix(r"\\?\")
        .or_else(|| texto.strip_prefix("//?/"))
        .unwrap_or(texto);
    let barras = sem_unc.replace('\\', "/");
    barras.trim_end_matches('/').to_string()
}

fn evento_relevante(kind: &EventKind) -> bool {
    match kind {
        EventKind::Access(AccessKind::Close(AccessMode::Write)) => true,
        EventKind::Access(_) => false,
        _ => true,
    }
}

fn loop_debounce(
    rx: mpsc::Receiver<EventoInterno>,
    alvos: AlvosObservador,
    debounce: Duration,
    enviar: Box<dyn Fn(Mensagem) + Send + Sync>,
) {
    let mut pendentes: BTreeMap<Mensagem, Instant> = BTreeMap::new();

    loop {
        if pendentes.is_empty() {
            match rx.recv() {
                Ok(EventoInterno::Fs(Ok(ev))) => {
                    registrar_evento(&alvos, ev, debounce, &mut pendentes);
                    while let Ok(extra) = rx.try_recv() {
                        match extra {
                            EventoInterno::Fs(Ok(ev2)) => {
                                registrar_evento(&alvos, ev2, debounce, &mut pendentes);
                            }
                            EventoInterno::Fs(Err(_)) => {}
                            EventoInterno::Parar => return,
                        }
                    }
                }
                Ok(EventoInterno::Fs(Err(_))) => {}
                Ok(EventoInterno::Parar) | Err(_) => break,
            }
        } else {
            let agora = Instant::now();
            let proximo = pendentes.values().copied().min().unwrap_or(agora);
            if proximo > agora {
                match rx.recv_timeout(proximo.saturating_duration_since(agora)) {
                    Ok(EventoInterno::Fs(Ok(ev))) => {
                        registrar_evento(&alvos, ev, debounce, &mut pendentes);
                    }
                    Ok(EventoInterno::Fs(Err(_))) => {}
                    Ok(EventoInterno::Parar) => break,
                    Err(mpsc::RecvTimeoutError::Timeout) => {}
                    Err(mpsc::RecvTimeoutError::Disconnected) => break,
                }
            }
        }

        let agora = Instant::now();
        let prontas: Vec<Mensagem> = pendentes
            .iter()
            .filter(|(_, prazo)| **prazo <= agora)
            .map(|(msg, _)| msg.clone())
            .collect();
        for msg in prontas {
            pendentes.remove(&msg);
            enviar(msg);
        }
    }
}

fn registrar_evento(
    alvos: &AlvosObservador,
    evento: Event,
    debounce: Duration,
    pendentes: &mut BTreeMap<Mensagem, Instant>,
) {
    if !evento_relevante(&evento.kind) {
        return;
    }
    let prazo = Instant::now() + debounce;
    for caminho in evento.paths {
        if let Some(msg) = classificar_caminho(alvos, &caminho) {
            pendentes.insert(msg, prazo);
        }
    }
}
