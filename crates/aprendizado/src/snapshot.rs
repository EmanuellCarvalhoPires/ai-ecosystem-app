//! Snapshot congelado (ADR 0032): a Memória curada lida uma única vez no `SessionStart` e
//! injetada como contexto nos quatro agentes. Traz `USER.md`, o `MEMORY.md` global e a memória
//! do Projeto ou Repositório da pasta de trabalho, cada um com caracteres e percentual do
//! orçamento. Entradas editadas à mão que não passam na varredura de segurança ficam de fora.

use std::path::Path;

use serde::Serialize;

use crate::config::carregar_config;
use crate::entradas::DocumentoMemoria;
use crate::escopo::{
    alvo_global, alvo_projeto, alvo_usuario, raiz_repositorio, AlvoMemoria, Escopo,
};
use crate::memoria::{ler_documento, percentual};
use crate::seguranca::varrer;

/// Título do bloco do Snapshot congelado no contexto.
pub const TITULO_SNAPSHOT: &str = "# Memória curada (Snapshot congelado)";

/// Uma seção do Snapshot congelado (um escopo com memória gravada).
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct SecaoSnapshot {
    pub escopo: &'static str,
    pub rotulo: String,
    pub relativo: String,
    pub caracteres: usize,
    pub orcamento: usize,
    pub percentual: usize,
    pub entradas: Vec<String>,
    /// Entradas omitidas porque a varredura de segurança as recusou.
    pub omitidas: usize,
}

/// Snapshot congelado de uma sessão.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Snapshot {
    pub secoes: Vec<SecaoSnapshot>,
    /// Raiz do Repositório da pasta de trabalho, quando houver.
    pub repositorio: Option<String>,
}

fn rotulo(alvo: &AlvoMemoria) -> String {
    match alvo.escopo {
        Escopo::Usuario => "Perfil do usuário".to_string(),
        Escopo::Global => "Memória global".to_string(),
        Escopo::Projeto => match &alvo.projeto {
            Some(nome) => format!("Memória do Projeto {nome}"),
            None => "Memória do Repositório".to_string(),
        },
    }
}

fn secao(alvo: &AlvoMemoria, orcamento: usize) -> Option<SecaoSnapshot> {
    let (doc, bytes): (DocumentoMemoria, _) = ler_documento(alvo).ok()?;
    bytes?;
    if doc.entradas.is_empty() {
        return None;
    }
    let mut entradas = Vec::new();
    let mut omitidas = 0;
    for entrada in &doc.entradas {
        match varrer(entrada, None) {
            Ok(varrido) => entradas.push(varrido.texto),
            Err(_) => omitidas += 1,
        }
    }
    let caracteres = doc.caracteres();
    Some(SecaoSnapshot {
        escopo: alvo.escopo.id(),
        rotulo: rotulo(alvo),
        relativo: alvo.relativo.clone(),
        caracteres,
        orcamento,
        percentual: percentual(caracteres, orcamento),
        entradas,
        omitidas,
    })
}

/// Monta o Snapshot congelado. `None` quando nenhum escopo tem memória gravada.
pub fn montar(cofre: &Path, pasta_dados: &Path, diretorio: Option<&Path>) -> Option<Snapshot> {
    let orcamentos = carregar_config(pasta_dados).orcamentos;
    let mut alvos = vec![alvo_usuario(cofre), alvo_global(cofre)];
    let diretorio = diretorio.filter(|d| d.is_absolute());
    if let Some(dir) = diretorio {
        if let Ok(alvo) = alvo_projeto(cofre, None, Some(dir)) {
            alvos.push(alvo);
        }
    }
    let secoes: Vec<SecaoSnapshot> = alvos
        .iter()
        .filter_map(|alvo| secao(alvo, orcamentos.de(alvo.escopo)))
        .collect();
    if secoes.is_empty() {
        return None;
    }
    Some(Snapshot {
        secoes,
        repositorio: diretorio.map(|d| raiz_repositorio(d).display().to_string()),
    })
}

impl Snapshot {
    /// Texto injetado no contexto da sessão.
    pub fn texto(&self) -> String {
        let repo = match &self.repositorio {
            Some(r) => format!(" (no escopo project, envie repo = \"{r}\")"),
            None => String::new(),
        };
        let mut partes = vec![
            TITULO_SNAPSHOT.to_string(),
            format!(
                "Fixada no início desta sessão: o que mudar agora só aparece na próxima. Para guardar um fato durável, use a tool memory_mutate do AI Ecosystem (pelo tools_run) com scope user, memory ou project{repo}; nunca guarde segredos nem ordens. Entradas separadas por §."
            ),
        ];
        for s in &self.secoes {
            let mut cabecalho = format!(
                "\n## {} ({}): {}/{} caracteres ({}%)",
                s.rotulo, s.relativo, s.caracteres, s.orcamento, s.percentual
            );
            if s.omitidas > 0 {
                cabecalho.push_str(&format!(
                    "\n({} entrada(s) omitida(s) pela varredura de segurança)",
                    s.omitidas
                ));
            }
            partes.push(format!("{cabecalho}\n{}", s.entradas.join("\n§\n")));
        }
        partes.join("\n")
    }
}

/// Atalho para o hook: texto do Snapshot congelado, se houver memória.
pub fn texto_snapshot(
    cofre: &Path,
    pasta_dados: &Path,
    diretorio: Option<&Path>,
) -> Option<String> {
    montar(cofre, pasta_dados, diretorio).map(|s| s.texto())
}
