//! Fila por chave de sessão para serializar sincronizações concorrentes.

use std::collections::HashMap;
use std::sync::{Arc, Mutex, PoisonError};

/// Coordena o acesso exclusivo por chave de sessão para evitar escrita simultânea.
#[derive(Debug, Default)]
pub struct FilaSessoes {
    locks: Mutex<HashMap<String, Arc<Mutex<()>>>>,
}

impl FilaSessoes {
    /// Cria uma nova fila vazia de sessões.
    pub fn novo() -> Self {
        Self::default()
    }

    /// Executa `operacao` sob exclusão mútua para `chave`.
    ///
    /// Chaves distintas prosseguem em paralelo; a mesma chave é serializada.
    pub fn executar<T>(&self, chave: &str, operacao: impl FnOnce() -> T) -> T {
        let semaforo = {
            let mut mapa = self.locks.lock().unwrap_or_else(PoisonError::into_inner);
            mapa.entry(chave.to_string())
                .or_insert_with(|| Arc::new(Mutex::new(())))
                .clone()
        };

        // O guarda de limpeza é declarado antes do guarda do mutex para que
        // o desbloqueio ocorra antes da possível remoção da entrada no mapa.
        let limpeza = GuardaLimpeza {
            fila: self,
            chave: chave.to_string(),
            semaforo,
        };
        let _guarda = limpeza
            .semaforo
            .lock()
            .unwrap_or_else(PoisonError::into_inner);
        operacao()
    }

    /// Quantidade de chaves atualmente registradas no mapa (útil para diagnóstico e testes).
    pub fn ativas(&self) -> usize {
        self.locks
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .len()
    }
}

struct GuardaLimpeza<'a> {
    fila: &'a FilaSessoes,
    chave: String,
    semaforo: Arc<Mutex<()>>,
}

impl Drop for GuardaLimpeza<'_> {
    fn drop(&mut self) {
        let mut mapa = self
            .fila
            .locks
            .lock()
            .unwrap_or_else(PoisonError::into_inner);
        let pode_remover = mapa.get(&self.chave).is_some_and(|atual| {
            Arc::ptr_eq(atual, &self.semaforo) && Arc::strong_count(atual) == 2
        });
        if pode_remover {
            mapa.remove(&self.chave);
        }
    }
}

#[cfg(test)]
mod testes {
    use super::FilaSessoes;
    use std::sync::atomic::{AtomicUsize, Ordering};
    use std::sync::{Arc, Barrier};
    use std::thread;
    use std::time::Duration;

    #[test]
    fn serializa_mesma_chave_e_limpa_mapa() {
        let fila = Arc::new(FilaSessoes::novo());
        let em_curso = Arc::new(AtomicUsize::new(0));
        let maximo = Arc::new(AtomicUsize::new(0));
        let barreira = Arc::new(Barrier::new(4));

        let mut handles = Vec::new();
        for _ in 0..4 {
            let f = Arc::clone(&fila);
            let e = Arc::clone(&em_curso);
            let m = Arc::clone(&maximo);
            let b = Arc::clone(&barreira);
            handles.push(thread::spawn(move || {
                b.wait();
                f.executar("sessao-1", || {
                    let atual = e.fetch_add(1, Ordering::SeqCst) + 1;
                    m.fetch_max(atual, Ordering::SeqCst);
                    thread::sleep(Duration::from_millis(15));
                    e.fetch_sub(1, Ordering::SeqCst);
                });
            }));
        }

        for h in handles {
            h.join().expect("thread sem pânico");
        }

        assert_eq!(maximo.load(Ordering::SeqCst), 1);
        assert_eq!(fila.ativas(), 0);
    }

    #[test]
    fn chaves_diferentes_executam_em_paralelo() {
        let fila = Arc::new(FilaSessoes::novo());
        let barreira = Arc::new(Barrier::new(2));

        let f1 = Arc::clone(&fila);
        let b1 = Arc::clone(&barreira);
        let h1 = thread::spawn(move || {
            f1.executar("a", || {
                b1.wait();
            });
        });

        let f2 = Arc::clone(&fila);
        let b2 = Arc::clone(&barreira);
        let h2 = thread::spawn(move || {
            f2.executar("b", || {
                b2.wait();
            });
        });

        h1.join().expect("thread a");
        h2.join().expect("thread b");
        assert_eq!(fila.ativas(), 0);
    }
}
