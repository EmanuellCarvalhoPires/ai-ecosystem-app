//! Observador recursivo de notas Markdown do cofre para regenerar skills e invalidar cache de scripts declarados.

use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{mpsc, Arc, Mutex};
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant};

use notify::event::{AccessKind, AccessMode};
use notify::{Event, EventKind, RecommendedWatcher, RecursiveMode, Watcher};

const PASTAS_IGNORADAS: &[&str] = &[
    ".obsidian",
    ".trash",
    ".git",
    ".claude",
    ".agents",
    "node_modules",
];

enum EventoInterno {
    Fs(notify::Result<Event>),
    Parar,
}

/// Observador recursivo do cofre com debounce para mudanças em notas `.md`.
pub struct ObservadorScripts {
    ativo: Arc<AtomicBool>,
    parado: Arc<AtomicBool>,
    tx_eventos: Option<mpsc::Sender<EventoInterno>>,
    watcher: Option<Arc<Mutex<Option<RecommendedWatcher>>>>,
    thread_debounce: Option<JoinHandle<()>>,
}

impl ObservadorScripts {
    /// Inicia o observador recursivo na `pasta_cofre` agrupando eventos com atraso de `debounce_segundos` (mínimo 1 s).
    pub fn iniciar(
        pasta_cofre: PathBuf,
        debounce_segundos: u64,
        ao_mudar: Box<dyn Fn() + Send + Sync>,
    ) -> Result<Self, String> {
        let debounce = Duration::from_secs(debounce_segundos.max(1));
        let (tx_eventos, rx_eventos) = mpsc::channel::<EventoInterno>();

        let tx_watcher = tx_eventos.clone();
        let mut watcher = notify::recommended_watcher(move |res| {
            let _ = tx_watcher.send(EventoInterno::Fs(res));
        })
        .map_err(|e| format!("Falha ao criar observador de arquivos do cofre: {e}"))?;

        watcher
            .watch(&pasta_cofre, RecursiveMode::Recursive)
            .map_err(|e| {
                format!(
                    "Falha ao observar a pasta do cofre {}: {e}",
                    pasta_cofre.display()
                )
            })?;

        let ativo = Arc::new(AtomicBool::new(true));
        let parado = Arc::new(AtomicBool::new(false));
        let watcher_arc = Arc::new(Mutex::new(Some(watcher)));

        let thread_debounce = thread::Builder::new()
            .name("ai-scripts-obs".to_string())
            .spawn(move || loop_debounce(rx_eventos, pasta_cofre, debounce, ao_mudar))
            .map_err(|e| format!("Falha ao iniciar thread do observador de scripts: {e}"))?;

        Ok(Self {
            ativo,
            parado,
            tx_eventos: Some(tx_eventos),
            watcher: Some(watcher_arc),
            thread_debounce: Some(thread_debounce),
        })
    }

    /// Indica se o observador está ativo no momento.
    pub fn ativo(&self) -> bool {
        self.ativo.load(Ordering::Relaxed) && !self.parado.load(Ordering::Relaxed)
    }

    /// Encerra a thread de debounce e solta o watcher do sistema operacional.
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
        if let Some(tx) = self.tx_eventos.take() {
            let _ = tx.send(EventoInterno::Parar);
        }
        if let Some(handle) = self.thread_debounce.take() {
            let _ = handle.join();
        }
    }
}

impl Drop for ObservadorScripts {
    fn drop(&mut self) {
        self.encerrar();
    }
}

/// Verifica se um caminho pertence ao cofre, é um arquivo `.md` e não passa por pastas ignoradas.
pub fn caminho_relevante(pasta_cofre: &Path, caminho: &Path) -> bool {
    let Some(partes) = partes_relativas(pasta_cofre, caminho) else {
        return false;
    };
    if partes.is_empty() {
        return false;
    }

    for parte in &partes {
        if PASTAS_IGNORADAS
            .iter()
            .any(|ign| parte.eq_ignore_ascii_case(ign))
        {
            return false;
        }
    }

    let Some(ultimo) = partes.last() else {
        return false;
    };

    Path::new(ultimo)
        .extension()
        .and_then(|e| e.to_str())
        .is_some_and(|e| e.eq_ignore_ascii_case("md"))
}

fn evento_relevante(kind: &EventKind) -> bool {
    match kind {
        EventKind::Access(AccessKind::Close(AccessMode::Write)) => true,
        EventKind::Access(_) => false,
        _ => true,
    }
}

fn evento_afeta_notas(pasta_cofre: &Path, evento: &Event) -> bool {
    if !evento_relevante(&evento.kind) {
        return false;
    }
    evento
        .paths
        .iter()
        .any(|p| caminho_relevante(pasta_cofre, p))
}

fn loop_debounce(
    rx: mpsc::Receiver<EventoInterno>,
    pasta_cofre: PathBuf,
    debounce: Duration,
    ao_mudar: Box<dyn Fn() + Send + Sync>,
) {
    let mut prazo: Option<Instant> = None;

    loop {
        match prazo {
            None => match rx.recv() {
                Ok(EventoInterno::Fs(Ok(ev))) => {
                    if evento_afeta_notas(&pasta_cofre, &ev) {
                        prazo = Some(Instant::now() + debounce);
                    }
                }
                Ok(EventoInterno::Fs(Err(_))) => {}
                Ok(EventoInterno::Parar) | Err(_) => break,
            },
            Some(limite) => {
                let agora = Instant::now();
                if agora >= limite {
                    prazo = None;
                    while let Ok(extra) = rx.try_recv() {
                        match extra {
                            EventoInterno::Fs(_) => {}
                            EventoInterno::Parar => return,
                        }
                    }
                    ao_mudar();
                } else {
                    match rx.recv_timeout(limite.saturating_duration_since(agora)) {
                        Ok(EventoInterno::Fs(Ok(ev))) => {
                            if evento_afeta_notas(&pasta_cofre, &ev) {
                                prazo = Some(Instant::now() + debounce);
                            }
                        }
                        Ok(EventoInterno::Fs(Err(_))) => {}
                        Ok(EventoInterno::Parar) => break,
                        Err(mpsc::RecvTimeoutError::Timeout) => {
                            prazo = None;
                            while let Ok(extra) = rx.try_recv() {
                                match extra {
                                    EventoInterno::Fs(_) => {}
                                    EventoInterno::Parar => return,
                                }
                            }
                            ao_mudar();
                        }
                        Err(mpsc::RecvTimeoutError::Disconnected) => break,
                    }
                }
            }
        }
    }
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
