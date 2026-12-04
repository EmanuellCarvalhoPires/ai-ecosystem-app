//! Consultas do AI Ecosystem: subconjunto do DQL do Dataview e Bases do Obsidian, avaliados sobre o índice do cofre.

pub mod analisador;
pub mod avaliador;
pub mod bases;
pub mod erros;
pub mod funcoes;
pub mod lexico;
pub mod sintaxe;
pub mod valores;

pub use analisador::{analisar_consulta, analisar_expressao};
pub use avaliador::{
    ctime_do_disco, executar_consulta, ItemLista, OpcoesExecucao, ResultadoConsulta,
};
pub use bases::{executar_base, ResultadoBase};
pub use erros::{ErroConsulta, Posicao};
pub use valores::{ParSaida, ValorSaida};
