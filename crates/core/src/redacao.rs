//! Redator externo: uma função de mascaramento que um módulo nativo registra para que o núcleo
//! esconda segredos nas respostas e nos registros do Inspector.

use std::sync::{Arc, RwLock};

/// Função que recebe um texto e devolve o texto com os segredos mascarados.
pub type Redator = Arc<dyn Fn(&str) -> String + Send + Sync>;

static REDATOR: RwLock<Option<Redator>> = RwLock::new(None);

/// Define (ou remove, com None) o redator externo.
pub fn definir_redator_externo(redator: Option<Redator>) {
    if let Ok(mut atual) = REDATOR.write() {
        *atual = redator;
    }
}

/// Passa o texto pelo redator externo. Sem redator, devolve o texto como veio.
pub fn redigir_externo(texto: &str) -> String {
    // Clona o Arc e solta o lock antes de chamar, para o redator não segurar a trava.
    let redator = REDATOR.read().ok().and_then(|r| r.clone());
    match redator {
        Some(redator) => redator(texto),
        None => texto.to_string(),
    }
}

#[cfg(test)]
mod testes {
    use super::*;
    use std::sync::Mutex;

    /// Os testes mexem num estado global: este trinco os impede de correr em paralelo.
    static TRINCO: Mutex<()> = Mutex::new(());

    #[test]
    fn sem_redator_devolve_igual() {
        let _g = TRINCO.lock().unwrap_or_else(|e| e.into_inner());
        definir_redator_externo(None);
        assert_eq!(redigir_externo("abc"), "abc");
    }

    #[test]
    fn com_redator_troca_e_voltar_a_none_normaliza() {
        let _g = TRINCO.lock().unwrap_or_else(|e| e.into_inner());
        definir_redator_externo(Some(Arc::new(|t: &str| t.replace("abc", "***"))));
        assert_eq!(redigir_externo("x abc y"), "x *** y");
        definir_redator_externo(None);
        assert_eq!(redigir_externo("x abc y"), "x abc y");
    }
}
