//! Banco SQLite do índice (indice-cofre.sqlite).
//! Guarda as notas já analisadas (metadados, campos do BM25 e menções) para abrir o app sem
//! reler o cofre, e um cache de extrações de anexos (docx, pdf, xlsx) validado por mtime e tamanho.

use std::path::Path;
use std::time::Duration;

use rusqlite::{params, Connection, OptionalExtension};

pub const ARQUIVO_INDICE: &str = "indice-cofre.sqlite";
pub const VERSAO_ESQUEMA: i64 = 1;

/// Uma nota como fica gravada no banco (meta, campos e menções em JSON).
#[derive(Debug, Clone, PartialEq)]
pub struct NotaGravada {
    pub caminho: String,
    pub mtime_ms: i64,
    pub tamanho: u64,
    pub meta_json: String,
    pub campos_json: String,
    pub mencoes_json: String,
}

/// Banco do índice. A conexão não é Sync: quem compartilha o banco o põe atrás de um Mutex.
pub struct BancoIndice {
    conexao: Connection,
}

const ESQUEMA: &str = "
CREATE TABLE IF NOT EXISTS meta (
    chave TEXT PRIMARY KEY,
    valor TEXT NOT NULL
);
CREATE TABLE IF NOT EXISTS notas (
    caminho TEXT PRIMARY KEY,
    mtime_ms INTEGER NOT NULL,
    tamanho INTEGER NOT NULL,
    meta TEXT NOT NULL,
    campos TEXT NOT NULL,
    mencoes TEXT NOT NULL
);
CREATE TABLE IF NOT EXISTS extracoes (
    caminho TEXT PRIMARY KEY,
    mtime_ms INTEGER NOT NULL,
    tamanho INTEGER NOT NULL,
    conteudo TEXT NOT NULL,
    usado_em INTEGER NOT NULL
);
";

fn erro(contexto: &str, e: rusqlite::Error) -> String {
    format!("{contexto}: {e}")
}

/// O SQLite guarda inteiros com sinal; tamanhos acima de i64::MAX não existem na prática.
fn tamanho_sql(tamanho: u64) -> i64 {
    i64::try_from(tamanho).unwrap_or(i64::MAX)
}

fn agora_ms() -> i64 {
    chrono::Utc::now().timestamp_millis()
}

impl BancoIndice {
    /// Abre (ou cria) o banco; se a pasta do cofre gravada ou a versão do esquema forem outras, apaga as linhas e grava as novas.
    pub fn abrir(caminho: &Path, pasta_cofre: &Path) -> Result<BancoIndice, String> {
        if let Some(pai) = caminho.parent().filter(|p| !p.as_os_str().is_empty()) {
            std::fs::create_dir_all(pai)
                .map_err(|e| format!("criar a pasta do banco {}: {e}", pai.display()))?;
        }
        let conexao = Connection::open(caminho)
            .map_err(|e| erro(&format!("abrir o banco {}", caminho.display()), e))?;
        conexao
            .busy_timeout(Duration::from_secs(5))
            .map_err(|e| erro("definir o busy_timeout", e))?;
        conexao
            .query_row("PRAGMA journal_mode=WAL", [], |linha| {
                linha.get::<_, String>(0)
            })
            .map_err(|e| erro("ativar o WAL", e))?;
        conexao
            .execute_batch(ESQUEMA)
            .map_err(|e| erro("criar o esquema", e))?;

        let mut banco = BancoIndice { conexao };
        let pasta = pasta_cofre.to_string_lossy().to_string();
        let versao = banco.ler_meta("versao_esquema")?;
        let pasta_gravada = banco.ler_meta("pasta_cofre")?;
        if versao.as_deref() != Some(VERSAO_ESQUEMA.to_string().as_str())
            || pasta_gravada.as_deref() != Some(pasta.as_str())
        {
            banco.zerar(&pasta)?;
        }
        Ok(banco)
    }

    fn ler_meta(&self, chave: &str) -> Result<Option<String>, String> {
        self.conexao
            .query_row(
                "SELECT valor FROM meta WHERE chave = ?1",
                params![chave],
                |linha| linha.get::<_, String>(0),
            )
            .optional()
            .map_err(|e| erro("ler a tabela meta", e))
    }

    /// Apaga notas e extrações e grava a versão do esquema e a pasta do cofre.
    fn zerar(&mut self, pasta: &str) -> Result<(), String> {
        let tx = self
            .conexao
            .transaction()
            .map_err(|e| erro("abrir a transação", e))?;
        tx.execute("DELETE FROM notas", [])
            .map_err(|e| erro("apagar as notas", e))?;
        tx.execute("DELETE FROM extracoes", [])
            .map_err(|e| erro("apagar as extrações", e))?;
        tx.execute(
            "INSERT OR REPLACE INTO meta (chave, valor) VALUES ('versao_esquema', ?1)",
            params![VERSAO_ESQUEMA.to_string()],
        )
        .map_err(|e| erro("gravar a versão do esquema", e))?;
        tx.execute(
            "INSERT OR REPLACE INTO meta (chave, valor) VALUES ('pasta_cofre', ?1)",
            params![pasta],
        )
        .map_err(|e| erro("gravar a pasta do cofre", e))?;
        tx.commit().map_err(|e| erro("confirmar a transação", e))
    }

    /// Apaga todas as notas e extrações persistidas para forçar uma reconstrução completa.
    pub fn limpar(&mut self, pasta_cofre: &Path) -> Result<(), String> {
        let pasta = pasta_cofre.to_string_lossy().to_string();
        self.zerar(&pasta)
    }

    pub fn carregar_notas(&self) -> Result<Vec<NotaGravada>, String> {
        let mut consulta = self
            .conexao
            .prepare(
                "SELECT caminho, mtime_ms, tamanho, meta, campos, mencoes FROM notas ORDER BY caminho",
            )
            .map_err(|e| erro("preparar a leitura das notas", e))?;
        let linhas = consulta
            .query_map([], |linha| {
                Ok(NotaGravada {
                    caminho: linha.get(0)?,
                    mtime_ms: linha.get(1)?,
                    tamanho: u64::try_from(linha.get::<_, i64>(2)?).unwrap_or(0),
                    meta_json: linha.get(3)?,
                    campos_json: linha.get(4)?,
                    mencoes_json: linha.get(5)?,
                })
            })
            .map_err(|e| erro("ler as notas", e))?;
        linhas
            .collect::<Result<Vec<_>, _>>()
            .map_err(|e| erro("ler as notas", e))
    }

    /// Grava e remove numa transação só.
    pub fn gravar_lote(
        &mut self,
        gravar: &[NotaGravada],
        remover: &[String],
    ) -> Result<(), String> {
        let tx = self
            .conexao
            .transaction()
            .map_err(|e| erro("abrir a transação", e))?;
        {
            let mut inserir = tx
                .prepare(
                    "INSERT OR REPLACE INTO notas (caminho, mtime_ms, tamanho, meta, campos, mencoes)
                     VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
                )
                .map_err(|e| erro("preparar a gravação das notas", e))?;
            for nota in gravar {
                inserir
                    .execute(params![
                        nota.caminho,
                        nota.mtime_ms,
                        tamanho_sql(nota.tamanho),
                        nota.meta_json,
                        nota.campos_json,
                        nota.mencoes_json
                    ])
                    .map_err(|e| erro(&format!("gravar a nota {}", nota.caminho), e))?;
            }
            let mut apagar = tx
                .prepare("DELETE FROM notas WHERE caminho = ?1")
                .map_err(|e| erro("preparar a remoção das notas", e))?;
            for caminho in remover {
                apagar
                    .execute(params![caminho])
                    .map_err(|e| erro(&format!("remover a nota {caminho}"), e))?;
            }
        }
        tx.commit().map_err(|e| erro("confirmar a transação", e))
    }

    /// Próximo valor de usado_em: o relógio em ms, mas sempre maior que o último gravado
    /// (dois usos no mesmo milissegundo continuam ordenados).
    fn proximo_uso(&self) -> Result<i64, String> {
        let ultimo: i64 = self
            .conexao
            .query_row(
                "SELECT COALESCE(MAX(usado_em), 0) FROM extracoes",
                [],
                |linha| linha.get(0),
            )
            .map_err(|e| erro("ler o último uso", e))?;
        Ok(agora_ms().max(ultimo + 1))
    }

    /// Conteúdo extraído do anexo, se a extração gravada for da mesma versão (mtime e tamanho).
    pub fn ler_extracao(
        &self,
        caminho_abs: &str,
        mtime_ms: i64,
        tamanho: u64,
    ) -> Result<Option<String>, String> {
        let conteudo: Option<String> = self
            .conexao
            .query_row(
                "SELECT conteudo FROM extracoes WHERE caminho = ?1 AND mtime_ms = ?2 AND tamanho = ?3",
                params![caminho_abs, mtime_ms, tamanho_sql(tamanho)],
                |linha| linha.get(0),
            )
            .optional()
            .map_err(|e| erro("ler a extração", e))?;
        if conteudo.is_some() {
            let uso = self.proximo_uso()?;
            self.conexao
                .execute(
                    "UPDATE extracoes SET usado_em = ?1 WHERE caminho = ?2",
                    params![uso, caminho_abs],
                )
                .map_err(|e| erro("marcar o uso da extração", e))?;
        }
        Ok(conteudo)
    }

    pub fn gravar_extracao(
        &mut self,
        caminho_abs: &str,
        mtime_ms: i64,
        tamanho: u64,
        conteudo_json: &str,
    ) -> Result<(), String> {
        let uso = self.proximo_uso()?;
        self.conexao
            .execute(
                "INSERT OR REPLACE INTO extracoes (caminho, mtime_ms, tamanho, conteudo, usado_em)
                 VALUES (?1, ?2, ?3, ?4, ?5)",
                params![
                    caminho_abs,
                    mtime_ms,
                    tamanho_sql(tamanho),
                    conteudo_json,
                    uso
                ],
            )
            .map_err(|e| erro("gravar a extração", e))?;
        Ok(())
    }

    /// Mantém só as `maximo` extrações usadas mais recentemente.
    pub fn podar_extracoes(&mut self, maximo: usize) -> Result<usize, String> {
        let limite = i64::try_from(maximo).unwrap_or(i64::MAX);
        self.conexao
            .execute(
                "DELETE FROM extracoes WHERE caminho NOT IN (
                     SELECT caminho FROM extracoes ORDER BY usado_em DESC LIMIT ?1
                 )",
                params![limite],
            )
            .map_err(|e| erro("podar as extrações", e))
    }
}

#[cfg(test)]
mod testes {
    use super::*;

    fn nota(caminho: &str, mtime_ms: i64) -> NotaGravada {
        NotaGravada {
            caminho: caminho.to_string(),
            mtime_ms,
            tamanho: 42,
            meta_json: "{}".to_string(),
            campos_json: r#"{"titulo":"x"}"#.to_string(),
            mencoes_json: r#"["proj-1"]"#.to_string(),
        }
    }

    #[test]
    fn grava_e_reabre() {
        let pasta = tempfile::tempdir().unwrap();
        let arquivo = pasta.path().join(ARQUIVO_INDICE);
        let cofre = pasta.path().join("cofre");
        {
            let mut banco = BancoIndice::abrir(&arquivo, &cofre).unwrap();
            banco
                .gravar_lote(&[nota("a.md", 1), nota("b/c.md", 2)], &[])
                .unwrap();
            banco
                .gravar_lote(&[nota("d.md", 3)], &["a.md".to_string()])
                .unwrap();
        }
        let banco = BancoIndice::abrir(&arquivo, &cofre).unwrap();
        let notas = banco.carregar_notas().unwrap();
        assert_eq!(notas, vec![nota("b/c.md", 2), nota("d.md", 3)]);
    }

    #[test]
    fn trocar_a_pasta_do_cofre_zera() {
        let pasta = tempfile::tempdir().unwrap();
        let arquivo = pasta.path().join(ARQUIVO_INDICE);
        {
            let mut banco = BancoIndice::abrir(&arquivo, &pasta.path().join("um")).unwrap();
            banco.gravar_lote(&[nota("a.md", 1)], &[]).unwrap();
            banco.gravar_extracao("C:/x.pdf", 1, 2, "[]").unwrap();
        }
        let banco = BancoIndice::abrir(&arquivo, &pasta.path().join("outro")).unwrap();
        assert!(banco.carregar_notas().unwrap().is_empty());
        assert_eq!(banco.ler_extracao("C:/x.pdf", 1, 2).unwrap(), None);
    }

    #[test]
    fn extracao_so_vale_com_a_mesma_marca() {
        let pasta = tempfile::tempdir().unwrap();
        let mut banco =
            BancoIndice::abrir(&pasta.path().join(ARQUIVO_INDICE), pasta.path()).unwrap();
        banco
            .gravar_extracao("C:/a.docx", 100, 10, r#"{"texto":"oi"}"#)
            .unwrap();

        assert_eq!(
            banco.ler_extracao("C:/a.docx", 100, 10).unwrap().as_deref(),
            Some(r#"{"texto":"oi"}"#)
        );
        assert_eq!(banco.ler_extracao("C:/a.docx", 101, 10).unwrap(), None);
        assert_eq!(banco.ler_extracao("C:/a.docx", 100, 11).unwrap(), None);
        assert_eq!(banco.ler_extracao("C:/b.docx", 100, 10).unwrap(), None);
    }

    #[test]
    fn podar_mantem_as_mais_recentes() {
        let pasta = tempfile::tempdir().unwrap();
        let mut banco =
            BancoIndice::abrir(&pasta.path().join(ARQUIVO_INDICE), pasta.path()).unwrap();
        for nome in ["a", "b", "c", "d"] {
            banco.gravar_extracao(nome, 1, 1, "{}").unwrap();
        }
        // "a" passa a ser a usada mais recentemente.
        assert!(banco.ler_extracao("a", 1, 1).unwrap().is_some());

        assert_eq!(banco.podar_extracoes(2).unwrap(), 2);

        assert!(banco.ler_extracao("a", 1, 1).unwrap().is_some());
        assert!(banco.ler_extracao("d", 1, 1).unwrap().is_some());
        assert!(banco.ler_extracao("b", 1, 1).unwrap().is_none());
        assert!(banco.ler_extracao("c", 1, 1).unwrap().is_none());
        assert_eq!(banco.podar_extracoes(2).unwrap(), 0);
    }
}
