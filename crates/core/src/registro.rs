//! Registro de uso em segundo plano: uma thread dona do BancoUso grava as chamadas que chegam por um canal.

use std::path::Path;
use std::sync::mpsc::{self, Sender};
use std::thread::JoinHandle;

use crate::erros::{ErroNucleo, Resultado};
use crate::uso::{BancoUso, Chamada, Diferenca};

enum Mensagem {
    Chamada(Box<Chamada>),
    ChamadaComArgs(Box<Chamada>, Option<String>),
    Diferenca(Box<Diferenca>),
    Parar,
}

/// Envia chamadas para a thread de registro. Pode ser clonado e usado de qualquer tarefa.
#[derive(Clone)]
pub struct RegistradorUso {
    canal: Sender<Mensagem>,
}

impl RegistradorUso {
    /// Registra a chamada sem bloquear. Se a thread já parou, a chamada é descartada.
    pub fn registrar(&self, chamada: Chamada) {
        let _ = self.canal.send(Mensagem::Chamada(Box::new(chamada)));
    }

    /// Registra a chamada com o resumo dos argumentos (já mascarado e cortado) sem bloquear.
    pub fn registrar_com_args(&self, chamada: Chamada, args: Option<String>) {
        let _ = self
            .canal
            .send(Mensagem::ChamadaComArgs(Box::new(chamada), args));
    }

    /// Registra uma diferença do modo sombra sem bloquear. Se a thread já parou, ela é descartada.
    pub fn registrar_diferenca(&self, diferenca: Diferenca) {
        let _ = self.canal.send(Mensagem::Diferenca(Box::new(diferenca)));
    }

    /// Registrador que descarta tudo (para testes de outros módulos).
    pub fn descartar() -> Self {
        let (canal, _) = mpsc::channel();
        Self { canal }
    }
}

/// Dono da thread de registro. Ao parar (ou ao ser solto), grava o que está na fila e encerra a thread.
pub struct RegistroUso {
    canal: Sender<Mensagem>,
    thread: Option<JoinHandle<()>>,
}

impl RegistroUso {
    /// Abre o banco no caminho dado e inicia a thread de registro.
    pub fn iniciar(caminho: &Path) -> Resultado<Self> {
        let banco = BancoUso::abrir(caminho)?;
        let (canal, receptor) = mpsc::channel::<Mensagem>();
        let thread = std::thread::Builder::new()
            .name("registro-uso".to_string())
            .spawn(move || {
                for mensagem in receptor {
                    match mensagem {
                        Mensagem::Chamada(chamada) => {
                            let _ = banco.registrar(&chamada);
                        }
                        Mensagem::ChamadaComArgs(chamada, args) => {
                            let _ = banco.registrar_com_args(&chamada, args.as_deref());
                        }
                        Mensagem::Diferenca(diferenca) => {
                            let _ = banco.registrar_diferenca(&diferenca);
                        }
                        Mensagem::Parar => break,
                    }
                }
            })
            .map_err(|erro| ErroNucleo::Banco(erro.to_string()))?;
        Ok(Self {
            canal,
            thread: Some(thread),
        })
    }

    /// Um registrador ligado a esta thread.
    pub fn registrador(&self) -> RegistradorUso {
        RegistradorUso {
            canal: self.canal.clone(),
        }
    }

    /// Grava o que estiver na fila e encerra a thread.
    pub fn parar(mut self) {
        self.encerrar();
    }

    fn encerrar(&mut self) {
        let _ = self.canal.send(Mensagem::Parar);
        if let Some(thread) = self.thread.take() {
            let _ = thread.join();
        }
    }
}

impl Drop for RegistroUso {
    fn drop(&mut self) {
        self.encerrar();
    }
}

#[cfg(test)]
mod testes {
    use super::*;
    use chrono::Utc;

    fn chamada() -> Chamada {
        Chamada {
            momento: Utc::now(),
            agente: Some("claude".to_string()),
            sessao: None,
            tool: "buscar_notas".to_string(),
            destino: "cofre".to_string(),
            duracao_ms: 5,
            erro: None,
            bytes_resposta: 100,
        }
    }

    #[test]
    fn registra_tres_e_para() {
        let pasta = tempfile::tempdir().unwrap();
        let caminho = pasta.path().join("uso.sqlite");
        let registro = RegistroUso::iniciar(&caminho).unwrap();
        let registrador = registro.registrador();
        for _ in 0..3 {
            registrador.registrar(chamada());
        }
        registro.parar();
        let banco = BancoUso::abrir(&caminho).unwrap();
        assert_eq!(banco.contar().unwrap(), 3);
    }

    #[test]
    fn registra_diferenca_pela_thread() {
        let pasta = tempfile::tempdir().unwrap();
        let caminho = pasta.path().join("uso.sqlite");
        let registro = RegistroUso::iniciar(&caminho).unwrap();
        registro.registrador().registrar_diferenca(Diferenca {
            momento: Utc::now(),
            agente: None,
            sessao: None,
            tool: "search".to_string(),
            args: "{}".to_string(),
            resumo: "linha 1".to_string(),
            plugin: "a".to_string(),
            servico: "b".to_string(),
        });
        registro.parar();
        let banco = BancoUso::abrir(&caminho).unwrap();
        let linhas = banco
            .listar_diferencas(&crate::uso::FiltroDiferencas::default())
            .unwrap();
        assert_eq!(linhas.len(), 1);
        assert_eq!(linhas[0].tool, "search");
        assert_eq!(banco.contar().unwrap(), 0);
    }

    #[test]
    fn registra_chamada_com_args_pela_thread() {
        let pasta = tempfile::tempdir().unwrap();
        let caminho = pasta.path().join("uso.sqlite");
        let registro = RegistroUso::iniciar(&caminho).unwrap();
        registro
            .registrador()
            .registrar_com_args(chamada(), Some("{\"a\":1}".to_string()));
        registro.parar();
        let banco = BancoUso::abrir(&caminho).unwrap();
        let linhas = banco
            .listar(&crate::uso::FiltroChamadas::default())
            .unwrap();
        assert_eq!(linhas.len(), 1);
        assert_eq!(linhas[0].args.as_deref(), Some("{\"a\":1}"));
    }

    #[test]
    fn descartar_nao_entra_em_panico() {
        let registrador = RegistradorUso::descartar();
        registrador.registrar(chamada());
    }

    #[test]
    fn registrador_clonado_em_outra_thread() {
        let pasta = tempfile::tempdir().unwrap();
        let caminho = pasta.path().join("uso.sqlite");
        let registro = RegistroUso::iniciar(&caminho).unwrap();
        let clone = registro.registrador();
        std::thread::spawn(move || clone.registrar(chamada()))
            .join()
            .unwrap();
        registro.parar();
        let banco = BancoUso::abrir(&caminho).unwrap();
        assert_eq!(banco.contar().unwrap(), 1);
    }
}
