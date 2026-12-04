//! Leitura somente leitura dos bancos SQLite do Antigravity (`<id>.db` e `conversation_summaries.db`).

use std::fs;
use std::path::{Path, PathBuf};

use chrono::{DateTime, Utc};
use rusqlite::types::ValueRef;
use rusqlite::{Connection, OpenFlags};

use crate::antigravity::{workspace_da_uri, workspace_do_metadado};
use crate::subnotas::ler_carimbo_arquivo;

/// Resumo de uma conversa lido de `conversation_summaries.db`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ResumoConversa {
    pub id: String,
    pub titulo: Option<String>,
    pub workspaces: Vec<String>,
    pub aninhada: bool,
    pub pai_id: Option<String>,
    pub modificada: Option<DateTime<Utc>>,
}

fn caminho_wal(caminho: &Path) -> PathBuf {
    let mut os = caminho.as_os_str().to_owned();
    os.push("-wal");
    PathBuf::from(os)
}

/// Sinal de mudança do banco em modo WAL: soma dos tamanhos (`.db` + `.db-wal`) e maior `mtime_ms`.
pub fn carimbo_banco(caminho: &Path) -> Option<(u64, u64)> {
    let principal = ler_carimbo_arquivo(caminho).ok()?;
    let wal = caminho_wal(caminho);
    match ler_carimbo_arquivo(&wal) {
        Ok(c_wal) => Some((
            principal.tamanho.saturating_add(c_wal.tamanho),
            principal.mtime_ms.max(c_wal.mtime_ms),
        )),
        Err(_) => Some((principal.tamanho, principal.mtime_ms)),
    }
}

fn uri_sqlite_somente_leitura(caminho: &Path) -> String {
    let absoluto = if caminho.is_absolute() {
        caminho.to_path_buf()
    } else if let Ok(atual) = std::env::current_dir() {
        atual.join(caminho)
    } else {
        caminho.to_path_buf()
    };

    let bruto = absoluto.to_string_lossy();
    let sem_unc = if let Some(rest) = bruto.strip_prefix(r"\\?\UNC\") {
        format!(r"\\{rest}")
    } else if let Some(rest) = bruto.strip_prefix(r"\\?\") {
        rest.to_string()
    } else {
        bruto.into_owned()
    };

    let com_barras = sem_unc.replace('\\', "/");
    let mut codificado = String::with_capacity(com_barras.len());
    for ch in com_barras.chars() {
        match ch {
            '%' => codificado.push_str("%25"),
            '?' => codificado.push_str("%3F"),
            '#' => codificado.push_str("%23"),
            ' ' => codificado.push_str("%20"),
            _ => codificado.push(ch),
        }
    }

    if codificado.starts_with("//") {
        format!("file:{codificado}?mode=ro&immutable=1")
    } else if codificado.starts_with('/') {
        format!("file://{codificado}?mode=ro&immutable=1")
    } else if codificado.as_bytes().get(1) == Some(&b':') {
        format!("file:///{codificado}?mode=ro&immutable=1")
    } else {
        format!("file:{codificado}?mode=ro&immutable=1")
    }
}

/// Abre um banco SQLite em modo estritamente somente leitura.
///
/// Sem `-wal` pendente (ausente ou vazio), abre como `immutable=1` para não criar `-wal` nem `-shm`.
/// Quando há `-wal` não vazio, abre em modo somente leitura normal para enxergar as gravações pendentes.
pub fn abrir_somente_leitura(caminho: &Path) -> rusqlite::Result<Connection> {
    let wal = caminho_wal(caminho);
    let wal_pendente = fs::metadata(&wal).is_ok_and(|m| m.len() > 0);
    if wal_pendente {
        Connection::open_with_flags(caminho, OpenFlags::SQLITE_OPEN_READ_ONLY)
    } else {
        let uri = uri_sqlite_somente_leitura(caminho);
        Connection::open_with_flags(
            uri,
            OpenFlags::SQLITE_OPEN_READ_ONLY | OpenFlags::SQLITE_OPEN_URI,
        )
    }
}

/// Lê os passos `(step_type, step_payload)` de usuário (`14`) e modelo (`15`) em ordem de `idx`.
pub fn ler_passos(caminho: &Path) -> rusqlite::Result<Vec<(i64, Vec<u8>)>> {
    ler_passos_filtrados(
        caminho,
        "SELECT step_type, step_payload FROM steps WHERE step_type IN (14,15) ORDER BY idx",
    )
}

/// Lê os passos `(step_type, step_payload)` incluindo chamadas de ferramenta (`132`) para extração de imagens.
pub fn ler_passos_com_midia(caminho: &Path) -> rusqlite::Result<Vec<(i64, Vec<u8>)>> {
    ler_passos_filtrados(
        caminho,
        "SELECT step_type, step_payload FROM steps WHERE step_type IN (14,15,132) ORDER BY idx",
    )
}

fn ler_passos_filtrados(caminho: &Path, sql: &str) -> rusqlite::Result<Vec<(i64, Vec<u8>)>> {
    let conn = abrir_somente_leitura(caminho)?;
    let mut stmt = conn.prepare(sql)?;
    let mut rows = stmt.query([])?;
    let mut saida = Vec::new();

    while let Some(row) = rows.next()? {
        let tipo_opt: Option<i64> = row.get(0).ok().flatten();
        let payload_opt: Option<Vec<u8>> = row.get(1).ok().flatten();
        if let (Some(tipo), Some(payload)) = (tipo_opt, payload_opt) {
            saida.push((tipo, payload));
        }
    }

    Ok(saida)
}

/// Lê o workspace armazenado no campo 7 da tabela `trajectory_metadata_blob` (`data`).
pub fn ler_workspace_do_blob(caminho: &Path) -> Option<String> {
    let conn = abrir_somente_leitura(caminho).ok()?;
    let mut stmt = conn
        .prepare("SELECT data FROM trajectory_metadata_blob LIMIT 1")
        .ok()?;
    let blob: Option<Vec<u8>> = stmt.query_row([], |row| row.get(0)).ok().flatten();
    let bytes = blob?;
    workspace_do_metadado(&bytes)
}

fn valor_texto(val: ValueRef<'_>) -> String {
    match val {
        ValueRef::Text(bytes) => String::from_utf8_lossy(bytes).into_owned(),
        _ => String::new(),
    }
}

fn valor_i64(val: ValueRef<'_>) -> Option<i64> {
    match val {
        ValueRef::Integer(n) => Some(n),
        ValueRef::Real(f) => Some(f as i64),
        _ => None,
    }
}

fn parsear_uris_workspace(json: &str) -> Vec<String> {
    let Ok(serde_json::Value::Array(itens)) = serde_json::from_str::<serde_json::Value>(json)
    else {
        return Vec::new();
    };
    itens
        .into_iter()
        .filter_map(|v| v.as_str().and_then(workspace_da_uri))
        .collect()
}

fn parsear_data_resumo(texto: &str) -> Option<DateTime<Utc>> {
    let aparado = texto.trim();
    if aparado.is_empty() {
        return None;
    }
    let iso = if let Some((data, hora)) = aparado.split_once(' ') {
        format!("{data}T{hora}")
    } else {
        aparado.to_string()
    };
    DateTime::parse_from_rfc3339(&iso)
        .ok()
        .map(|dt| dt.with_timezone(&Utc))
}

/// Lê todos os resumos válidos de `conversation_summaries.db` (lista vazia se ausente ou ilegível).
pub fn ler_resumos(caminho_resumos: &Path) -> Vec<ResumoConversa> {
    if !caminho_resumos.is_file() {
        return Vec::new();
    }
    let Ok(conn) = abrir_somente_leitura(caminho_resumos) else {
        return Vec::new();
    };
    let Ok(mut stmt) = conn.prepare(
        "SELECT conversation_id, title, workspace_uris, last_modified_time, nesting_depth, parent_conversation_id FROM conversation_summaries",
    ) else {
        return Vec::new();
    };
    let Ok(mut rows) = stmt.query([]) else {
        return Vec::new();
    };

    let mut saida = Vec::new();
    while let Ok(Some(row)) = rows.next() {
        let id = row.get_ref(0).map(valor_texto).unwrap_or_default();
        if id.trim().is_empty() {
            continue;
        }
        let titulo_bruto = row.get_ref(1).map(valor_texto).unwrap_or_default();
        let titulo = if titulo_bruto.trim().is_empty() {
            None
        } else {
            Some(titulo_bruto.trim().to_string())
        };
        let uris_json = row.get_ref(2).map(valor_texto).unwrap_or_default();
        let workspaces = parsear_uris_workspace(&uris_json);
        let modificada_txt = row.get_ref(3).map(valor_texto).unwrap_or_default();
        let modificada = parsear_data_resumo(&modificada_txt);
        let profundidade = row.get_ref(4).ok().and_then(valor_i64).unwrap_or(0);
        let pai = row.get_ref(5).map(valor_texto).unwrap_or_default();
        let pai_limpo = pai.trim();
        let pai_id = if pai_limpo.is_empty() {
            None
        } else {
            Some(pai_limpo.to_string())
        };
        let aninhada = profundidade > 0 || pai_id.is_some();

        saida.push(ResumoConversa {
            id,
            titulo,
            workspaces,
            aninhada,
            pai_id,
            modificada,
        });
    }

    saida
}
