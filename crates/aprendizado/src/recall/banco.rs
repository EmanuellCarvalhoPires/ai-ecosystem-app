//! Banco SQLite FTS5 do Recall episódico (`<pasta_dados>\aprendizado\recall.sqlite`).
//!
//! - `sessoes`: uma linha por sessão (agente, id, título, pasta, Projeto, classe, período,
//!   assinatura `tamanho`/`mtime` do transcript para a indexação incremental);
//! - `mensagens`: uma linha por mensagem (ordem na sessão, papel, ferramenta, texto, saída,
//!   momento);
//! - `mensagens_fts`: índice FTS5 de conteúdo externo sobre `texto` e `saida`, mantido por gatilhos.
//!
//! O banco é derivado dos transcripts: se o esquema mudar, ele é refeito do zero.

use std::path::Path;

use ai_ecosystem_core::pastas::garantir_pasta;
use rusqlite::{params, Connection, OptionalExtension};

/// Versão do esquema; outra versão no disco apaga e refaz as tabelas.
pub const VERSAO_ESQUEMA: i64 = 2;

const ESQUEMA: &str = "
CREATE TABLE IF NOT EXISTS meta (
    chave TEXT PRIMARY KEY,
    valor TEXT NOT NULL
);
CREATE TABLE IF NOT EXISTS sessoes (
    chave TEXT PRIMARY KEY,
    agente TEXT NOT NULL,
    id TEXT NOT NULL,
    titulo TEXT NOT NULL,
    cwd TEXT,
    projeto TEXT,
    classe TEXT NOT NULL,
    peso INTEGER NOT NULL,
    pai TEXT,
    inicio INTEGER NOT NULL,
    fim INTEGER NOT NULL,
    mensagens INTEGER NOT NULL,
    caminho TEXT NOT NULL,
    tamanho INTEGER NOT NULL,
    mtime INTEGER NOT NULL
);
CREATE INDEX IF NOT EXISTS sessoes_id ON sessoes(id);
CREATE INDEX IF NOT EXISTS sessoes_fim ON sessoes(fim);
CREATE TABLE IF NOT EXISTS mensagens (
    rid INTEGER PRIMARY KEY,
    sessao TEXT NOT NULL,
    ordem INTEGER NOT NULL,
    papel TEXT NOT NULL,
    ferramenta TEXT,
    texto TEXT NOT NULL,
    saida TEXT,
    momento INTEGER NOT NULL
);
CREATE INDEX IF NOT EXISTS mensagens_sessao ON mensagens(sessao, ordem);
CREATE TABLE IF NOT EXISTS usos_skill (
    sessao TEXT NOT NULL,
    ordem INTEGER NOT NULL,
    skill TEXT NOT NULL,
    momento INTEGER NOT NULL,
    PRIMARY KEY (sessao, ordem)
);
CREATE INDEX IF NOT EXISTS usos_skill_nome ON usos_skill(skill);
CREATE VIRTUAL TABLE IF NOT EXISTS mensagens_fts USING fts5(
    texto, saida,
    content='mensagens', content_rowid='rid',
    tokenize='unicode61 remove_diacritics 2'
);
CREATE TRIGGER IF NOT EXISTS mensagens_ai AFTER INSERT ON mensagens BEGIN
    INSERT INTO mensagens_fts(rowid, texto, saida) VALUES (new.rid, new.texto, coalesce(new.saida, ''));
END;
CREATE TRIGGER IF NOT EXISTS mensagens_ad AFTER DELETE ON mensagens BEGIN
    INSERT INTO mensagens_fts(mensagens_fts, rowid, texto, saida)
        VALUES ('delete', old.rid, old.texto, coalesce(old.saida, ''));
END;
";

const APAGAR: &str = "
DROP TRIGGER IF EXISTS mensagens_ai;
DROP TRIGGER IF EXISTS mensagens_ad;
DROP TABLE IF EXISTS mensagens_fts;
DROP TABLE IF EXISTS mensagens;
DROP TABLE IF EXISTS usos_skill;
DROP TABLE IF EXISTS sessoes;
DROP TABLE IF EXISTS meta;
";

/// Chave da última varredura completa na tabela `meta` (milissegundos).
pub const META_ULTIMA_VARREDURA: &str = "ultima_varredura";

/// Uma sessão pronta para gravar.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SessaoIndexada {
    pub chave: String,
    pub agente: String,
    pub id: String,
    pub titulo: String,
    pub cwd: Option<String>,
    pub projeto: Option<String>,
    pub classe: &'static str,
    pub peso: i64,
    pub pai: Option<String>,
    pub inicio_ms: i64,
    pub fim_ms: i64,
    pub caminho: String,
    pub tamanho: u64,
    pub mtime_ms: u64,
}

/// Uso de uma skill observado numa mensagem (ordem na sessão, nome, momento).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UsoSkill {
    pub ordem: i64,
    pub skill: String,
    pub momento_ms: i64,
}

/// Uma mensagem pronta para gravar.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MensagemIndexada {
    pub papel: &'static str,
    pub ferramenta: Option<String>,
    pub texto: String,
    pub saida: Option<String>,
    pub momento_ms: i64,
}

/// Abre (criando se preciso) o banco, em WAL, com o esquema atual.
pub fn abrir(caminho: &Path) -> rusqlite::Result<Connection> {
    if let Some(pasta) = caminho.parent() {
        let _ = garantir_pasta(pasta);
    }
    let conn = Connection::open(caminho)?;
    conn.busy_timeout(std::time::Duration::from_secs(5))?;
    conn.pragma_update(None, "journal_mode", "WAL")?;
    conn.pragma_update(None, "synchronous", "NORMAL")?;
    conn.execute_batch(ESQUEMA)?;
    let versao: Option<String> = conn
        .query_row("SELECT valor FROM meta WHERE chave = 'versao'", [], |l| {
            l.get(0)
        })
        .optional()?;
    if versao.as_deref() != Some(&VERSAO_ESQUEMA.to_string()) {
        if versao.is_some() {
            conn.execute_batch(APAGAR)?;
            conn.execute_batch(ESQUEMA)?;
        }
        conn.execute(
            "INSERT OR REPLACE INTO meta(chave, valor) VALUES ('versao', ?1)",
            params![VERSAO_ESQUEMA.to_string()],
        )?;
    }
    Ok(conn)
}

/// Valor da tabela `meta`.
pub fn ler_meta(conn: &Connection, chave: &str) -> Option<String> {
    conn.query_row("SELECT valor FROM meta WHERE chave = ?1", [chave], |l| {
        l.get(0)
    })
    .optional()
    .ok()
    .flatten()
}

/// Grava um valor na tabela `meta`.
pub fn gravar_meta(conn: &Connection, chave: &str, valor: &str) -> rusqlite::Result<()> {
    conn.execute(
        "INSERT OR REPLACE INTO meta(chave, valor) VALUES (?1, ?2)",
        params![chave, valor],
    )
    .map(|_| ())
}

/// Assinatura (`tamanho`, `mtime`) gravada de uma sessão.
pub fn assinatura(conn: &Connection, chave: &str) -> Option<(u64, u64)> {
    conn.query_row(
        "SELECT tamanho, mtime FROM sessoes WHERE chave = ?1",
        [chave],
        |l| Ok((l.get::<_, i64>(0)? as u64, l.get::<_, i64>(1)? as u64)),
    )
    .optional()
    .ok()
    .flatten()
}

/// Troca a sessão e todas as mensagens dela numa transação.
pub fn substituir_sessao(
    conn: &mut Connection,
    sessao: &SessaoIndexada,
    mensagens: &[MensagemIndexada],
    usos: &[UsoSkill],
) -> rusqlite::Result<()> {
    let tx = conn.transaction()?;
    tx.execute("DELETE FROM mensagens WHERE sessao = ?1", [&sessao.chave])?;
    tx.execute("DELETE FROM usos_skill WHERE sessao = ?1", [&sessao.chave])?;
    tx.execute(
        "INSERT OR REPLACE INTO sessoes(chave, agente, id, titulo, cwd, projeto, classe, peso, pai,
            inicio, fim, mensagens, caminho, tamanho, mtime)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14, ?15)",
        params![
            sessao.chave,
            sessao.agente,
            sessao.id,
            sessao.titulo,
            sessao.cwd,
            sessao.projeto,
            sessao.classe,
            sessao.peso,
            sessao.pai,
            sessao.inicio_ms,
            sessao.fim_ms,
            mensagens.len() as i64,
            sessao.caminho,
            sessao.tamanho as i64,
            sessao.mtime_ms as i64,
        ],
    )?;
    {
        let mut inserir = tx.prepare(
            "INSERT INTO mensagens(sessao, ordem, papel, ferramenta, texto, saida, momento)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)",
        )?;
        for (ordem, m) in mensagens.iter().enumerate() {
            inserir.execute(params![
                sessao.chave,
                ordem as i64 + 1,
                m.papel,
                m.ferramenta,
                m.texto,
                m.saida,
                m.momento_ms,
            ])?;
        }
        let mut uso = tx.prepare(
            "INSERT OR IGNORE INTO usos_skill(sessao, ordem, skill, momento) VALUES (?1, ?2, ?3, ?4)",
        )?;
        for u in usos {
            uso.execute(params![sessao.chave, u.ordem, u.skill, u.momento_ms])?;
        }
    }
    tx.commit()
}

/// Usos observados por skill: nome -> (quantidade, último momento em ms).
pub fn usos_por_skill(
    conn: &Connection,
) -> rusqlite::Result<std::collections::HashMap<String, (i64, i64)>> {
    let mut stmt =
        conn.prepare("SELECT skill, count(*), max(momento) FROM usos_skill GROUP BY skill")?;
    let linhas = stmt.query_map([], |l| Ok((l.get(0)?, (l.get(1)?, l.get(2)?))))?;
    linhas.collect()
}

/// Totais do índice: sessões e mensagens.
pub fn totais(conn: &Connection) -> (i64, i64) {
    let sessoes = conn
        .query_row("SELECT count(*) FROM sessoes", [], |l| l.get(0))
        .unwrap_or(0);
    let mensagens = conn
        .query_row("SELECT count(*) FROM mensagens", [], |l| l.get(0))
        .unwrap_or(0);
    (sessoes, mensagens)
}
