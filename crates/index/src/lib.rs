//! Vault Search do AI Ecosystem (marco M2): parser de notas, resolvedor de links, índice BM25
//! gravado em SQLite, observador de arquivos, leitores de docx, pdf, xlsx e csv e as tools de busca.
//! O comportamento de referência é o plugin obsidian-ai-vault-search.

pub mod cabecalho;
pub mod cofre;
pub mod conteudo;
pub mod exclusao;
pub mod exibicao_docx;
pub mod extensoes;
pub mod externas;
pub mod formato;
pub mod indice;
pub mod invalidados;
pub mod leitor_docx;
pub mod leitor_pdf;
pub mod leitor_xlsx;
pub mod links;
pub mod motor;
pub mod navegacao;
pub mod observador;
pub mod parser;
pub mod persistencia;
pub mod protecao;
pub mod servico;
pub mod simbolos;
pub mod tabela;
pub mod tabular;
pub mod texto;
pub mod tools;
pub mod universal;
pub mod xml;
