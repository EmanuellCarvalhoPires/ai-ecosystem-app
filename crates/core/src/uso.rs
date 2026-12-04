//! Banco SQLite de uso: uma linha por chamada de tool, com retenção.

use std::path::Path;

use chrono::{DateTime, Duration, SecondsFormat, Utc};
use rusqlite::{params, Connection};
use serde::{Deserialize, Serialize};

use crate::erros::{ErroNucleo, Resultado};

/// Uma chamada de tool registrada no banco de uso.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Chamada {
    /// Momento em que a chamada aconteceu (UTC).
    pub momento: DateTime<Utc>,
    /// Agente que fez a chamada, se for conhecido.
    pub agente: Option<String>,
    /// Sessão do agente, se for conhecida.
    pub sessao: Option<String>,
    /// Nome da tool chamada.
    pub tool: String,
    /// Alvo da chamada (por exemplo, a nota ou a pasta acessada).
    pub destino: String,
    /// Duração da chamada em milissegundos.
    pub duracao_ms: u64,
    /// Mensagem de erro, se a chamada falhou.
    pub erro: Option<String>,
    /// Tamanho da resposta em bytes.
    pub bytes_resposta: u64,
}

/// Banco SQLite de uso. A conexão não é Sync: não guarde referência a ele através de um .await.
pub struct BancoUso {
    conexao: Connection,
}

const ESQUEMA: &str = "
CREATE TABLE IF NOT EXISTS chamadas (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    momento TEXT NOT NULL,
    agente TEXT,
    sessao TEXT,
    tool TEXT NOT NULL,
    destino TEXT NOT NULL,
    duracao_ms INTEGER NOT NULL,
    erro TEXT,
    bytes_resposta INTEGER NOT NULL,
    args TEXT
);
CREATE INDEX IF NOT EXISTS idx_chamadas_momento ON chamadas (momento);
CREATE TABLE IF NOT EXISTS diferencas (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    momento TEXT NOT NULL,
    agente TEXT,
    sessao TEXT,
    tool TEXT NOT NULL,
    args TEXT NOT NULL,
    resumo TEXT NOT NULL,
    plugin TEXT NOT NULL,
    servico TEXT NOT NULL
);
CREATE INDEX IF NOT EXISTS idx_diferencas_momento ON diferencas (momento);
CREATE TABLE IF NOT EXISTS uso_diario (
    dia TEXT NOT NULL,
    agente TEXT NOT NULL,
    tool TEXT NOT NULL,
    destino TEXT NOT NULL,
    chamadas INTEGER NOT NULL,
    erros INTEGER NOT NULL,
    duracao_total_ms INTEGER NOT NULL,
    duracao_max_ms INTEGER NOT NULL,
    bytes_total INTEGER NOT NULL,
    PRIMARY KEY (dia, agente, tool, destino)
);
CREATE TABLE IF NOT EXISTS erros_diarios (
    dia TEXT NOT NULL,
    agente TEXT NOT NULL,
    tool TEXT NOT NULL,
    mensagem TEXT NOT NULL,
    total INTEGER NOT NULL,
    PRIMARY KEY (dia, agente, tool, mensagem)
);
CREATE TABLE IF NOT EXISTS relatorio_meta (
    chave TEXT PRIMARY KEY,
    valor TEXT NOT NULL
);
";

/// Formato único das datas no banco (RFC 3339 UTC com milissegundos e Z), para comparar como texto.
fn formatar_momento(momento: &DateTime<Utc>) -> String {
    momento.to_rfc3339_opts(SecondsFormat::Millis, true)
}

fn erro_banco(erro: rusqlite::Error) -> ErroNucleo {
    ErroNucleo::Banco(erro.to_string())
}

impl BancoUso {
    /// Abre (ou cria) o banco no caminho dado, criando a pasta pai se preciso.
    pub fn abrir(caminho: &Path) -> Resultado<Self> {
        if let Some(pai) = caminho.parent() {
            if !pai.as_os_str().is_empty() {
                std::fs::create_dir_all(pai).map_err(ErroNucleo::arquivo(pai))?;
            }
        }
        let conexao = Connection::open(caminho).map_err(erro_banco)?;
        conexao.execute_batch(ESQUEMA).map_err(erro_banco)?;
        // Bancos criados antes dos argumentos registrados não têm a coluna `args`.
        let tem_args: bool = conexao
            .query_row(
                "SELECT COUNT(*) > 0 FROM pragma_table_info('chamadas') WHERE name = 'args'",
                [],
                |linha| linha.get(0),
            )
            .map_err(erro_banco)?;
        if !tem_args {
            conexao
                .execute("ALTER TABLE chamadas ADD COLUMN args TEXT", [])
                .map_err(erro_banco)?;
        }
        Ok(Self { conexao })
    }

    /// Registra uma chamada, sem argumentos, e devolve o id da linha gravada.
    pub fn registrar(&self, chamada: &Chamada) -> Resultado<i64> {
        self.registrar_com_args(chamada, None)
    }

    /// Registra uma chamada com o resumo dos argumentos (já mascarado e cortado por quem chama)
    /// e devolve o id da linha gravada.
    pub fn registrar_com_args(&self, chamada: &Chamada, args: Option<&str>) -> Resultado<i64> {
        self.conexao
            .execute(
                "INSERT INTO chamadas (momento, agente, sessao, tool, destino, duracao_ms, erro, bytes_resposta, args) \
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9)",
                params![
                    formatar_momento(&chamada.momento),
                    chamada.agente,
                    chamada.sessao,
                    chamada.tool,
                    chamada.destino,
                    chamada.duracao_ms as i64,
                    chamada.erro,
                    chamada.bytes_resposta as i64,
                    args
                ],
            )
            .map_err(erro_banco)?;
        let id = self.conexao.last_insert_rowid();
        // AIE-64: com a coleta do relatório ligada, a chamada também soma nos agregados diários,
        // que não seguem a retenção de 90 dias. Falha aqui não perde a chamada já gravada.
        if agregacao_ligada() {
            let _ = self.agregar(chamada);
        }
        Ok(id)
    }

    /// Apaga todas as chamadas registradas (as diferenças do modo sombra ficam). Devolve quantas.
    pub fn limpar_chamadas(&self) -> Resultado<usize> {
        self.conexao
            .execute("DELETE FROM chamadas", [])
            .map_err(erro_banco)
    }

    /// Quantas chamadas estão gravadas no banco.
    pub fn contar(&self) -> Resultado<i64> {
        self.conexao
            .query_row("SELECT COUNT(*) FROM chamadas", [], |linha| linha.get(0))
            .map_err(erro_banco)
    }

    /// Remove as chamadas e as diferenças mais antigas que `retencao_dias` a partir de `agora`.
    /// Devolve quantas linhas foram removidas, somando as duas tabelas.
    pub fn limpar_antigas(&self, retencao_dias: u32, agora: DateTime<Utc>) -> Resultado<usize> {
        let limite = formatar_momento(&(agora - Duration::days(i64::from(retencao_dias))));
        let chamadas = self
            .conexao
            .execute("DELETE FROM chamadas WHERE momento < ?1", params![limite])
            .map_err(erro_banco)?;
        let diferencas = self
            .conexao
            .execute("DELETE FROM diferencas WHERE momento < ?1", params![limite])
            .map_err(erro_banco)?;
        Ok(chamadas + diferencas)
    }
}

/// Uma diferença entre a resposta do plugin e a do módulo nativo (modo sombra).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Diferenca {
    /// Momento em que a diferença foi vista (UTC).
    pub momento: DateTime<Utc>,
    /// Agente que fez a chamada, se for conhecido.
    pub agente: Option<String>,
    /// Sessão do agente, se for conhecida.
    pub sessao: Option<String>,
    /// Tool chamada.
    pub tool: String,
    /// Argumentos da chamada, em JSON (cortados).
    pub args: String,
    /// Resumo da diferença.
    pub resumo: String,
    /// Texto da resposta do plugin (cortado).
    pub plugin: String,
    /// Texto da resposta do serviço (cortado).
    pub servico: String,
}

/// Limite de diferenças de uma consulta quando o filtro não pede um número.
pub const LIMITE_DIFERENCAS_PADRAO: usize = 50;
/// Limite máximo de diferenças de uma consulta, mesmo que o filtro peça mais.
pub const LIMITE_DIFERENCAS_MAXIMO: usize = 200;

/// Filtros da consulta de diferenças. Campos ausentes não filtram nada.
#[derive(Debug, Clone, Default, Deserialize)]
pub struct FiltroDiferencas {
    /// Trecho do nome da tool (busca por contém).
    #[serde(default)]
    pub tool: Option<String>,
    /// Paginação: só traz diferenças com id menor que este.
    #[serde(default)]
    pub antes_de: Option<i64>,
    /// Quantas linhas trazer (padrão 50, máximo 200).
    #[serde(default)]
    pub limite: Option<usize>,
}

/// Uma linha da tabela de diferenças, como a interface mostra.
#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
pub struct DiferencaRegistrada {
    pub id: i64,
    pub momento: String,
    pub agente: Option<String>,
    pub sessao: Option<String>,
    pub tool: String,
    pub args: String,
    pub resumo: String,
    pub plugin: String,
    pub servico: String,
}

/// Total de diferenças de uma tool e o momento da mais recente.
#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
pub struct ResumoDiferencaTool {
    pub tool: String,
    pub total: i64,
    pub ultima: String,
}

impl BancoUso {
    /// Registra uma diferença e devolve o id da linha gravada.
    pub fn registrar_diferenca(&self, diferenca: &Diferenca) -> Resultado<i64> {
        self.conexao
            .execute(
                "INSERT INTO diferencas (momento, agente, sessao, tool, args, resumo, plugin, servico) \
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)",
                params![
                    formatar_momento(&diferenca.momento),
                    diferenca.agente,
                    diferenca.sessao,
                    diferenca.tool,
                    diferenca.args,
                    diferenca.resumo,
                    diferenca.plugin,
                    diferenca.servico
                ],
            )
            .map_err(erro_banco)?;
        Ok(self.conexao.last_insert_rowid())
    }

    /// Mais recentes primeiro; tool por contém; antes_de = id menor que; limite padrão 50, máximo 200.
    pub fn listar_diferencas(
        &self,
        filtro: &FiltroDiferencas,
    ) -> Resultado<Vec<DiferencaRegistrada>> {
        let mut sql = String::from(
            "SELECT id, momento, agente, sessao, tool, args, resumo, plugin, servico \
             FROM diferencas WHERE 1=1",
        );
        let mut valores: Vec<rusqlite::types::Value> = Vec::new();

        if let Some(tool) = filtro.tool.as_deref().filter(|v| !v.is_empty()) {
            sql.push_str(" AND tool LIKE '%' || ? || '%'");
            valores.push(rusqlite::types::Value::Text(tool.to_string()));
        }
        if let Some(antes) = filtro.antes_de {
            sql.push_str(" AND id < ?");
            valores.push(rusqlite::types::Value::Integer(antes));
        }
        let limite = match filtro.limite {
            None | Some(0) => LIMITE_DIFERENCAS_PADRAO,
            Some(n) => n.min(LIMITE_DIFERENCAS_MAXIMO),
        };
        sql.push_str(" ORDER BY id DESC LIMIT ?");
        valores.push(rusqlite::types::Value::Integer(limite as i64));

        let mut consulta = self.conexao.prepare(&sql).map_err(erro_banco)?;
        let linhas = consulta
            .query_map(rusqlite::params_from_iter(valores.iter()), |linha| {
                Ok(DiferencaRegistrada {
                    id: linha.get(0)?,
                    momento: linha.get(1)?,
                    agente: linha.get(2)?,
                    sessao: linha.get(3)?,
                    tool: linha.get(4)?,
                    args: linha.get(5)?,
                    resumo: linha.get(6)?,
                    plugin: linha.get(7)?,
                    servico: linha.get(8)?,
                })
            })
            .map_err(erro_banco)?;
        linhas
            .collect::<rusqlite::Result<Vec<_>>>()
            .map_err(erro_banco)
    }

    /// Uma linha por tool, com o total e o momento da mais recente, por total decrescente.
    pub fn resumir_diferencas(&self) -> Resultado<Vec<ResumoDiferencaTool>> {
        let mut consulta = self
            .conexao
            .prepare(
                "SELECT tool, COUNT(*) AS total, MAX(momento) FROM diferencas \
                 GROUP BY tool ORDER BY total DESC, tool ASC",
            )
            .map_err(erro_banco)?;
        let linhas = consulta
            .query_map([], |linha| {
                Ok(ResumoDiferencaTool {
                    tool: linha.get(0)?,
                    total: linha.get(1)?,
                    ultima: linha.get(2)?,
                })
            })
            .map_err(erro_banco)?;
        linhas
            .collect::<rusqlite::Result<Vec<_>>>()
            .map_err(erro_banco)
    }
}

/// Limite de linhas de uma consulta quando o filtro não pede um número.
pub const LIMITE_LISTA_PADRAO: u32 = 200;
/// Limite máximo de linhas de uma consulta, mesmo que o filtro peça mais.
pub const LIMITE_LISTA_MAXIMO: u32 = 500;

/// Filtros da consulta de chamadas. Campos vazios ou ausentes não filtram nada.
#[derive(Debug, Clone, Default, Deserialize)]
pub struct FiltroChamadas {
    #[serde(default)]
    pub agente: Option<String>,
    #[serde(default)]
    pub sessao: Option<String>,
    /// Trecho do nome da tool (busca por contém).
    #[serde(default)]
    pub tool: Option<String>,
    /// Busca em texto livre (sem diferenciar maiúsculas de ASCII): tool, agente, erro e argumentos.
    #[serde(default, alias = "texto")]
    pub busca: Option<String>,
    #[serde(default)]
    pub destino: Option<String>,
    /// Quando verdadeiro, só traz chamadas com erro.
    #[serde(default)]
    pub so_erros: bool,
    /// Quantas linhas trazer. Zero usa LIMITE_LISTA_PADRAO.
    #[serde(default)]
    pub limite: u32,
    /// Paginação: só traz chamadas com id menor que este.
    #[serde(default)]
    pub antes_de_id: Option<i64>,
}

/// Uma linha da tabela de chamadas, como a tela Inspector mostra.
#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
pub struct ChamadaRegistrada {
    pub id: i64,
    pub momento: String,
    pub agente: Option<String>,
    pub sessao: Option<String>,
    pub tool: String,
    pub destino: String,
    pub duracao_ms: u64,
    pub erro: Option<String>,
    pub bytes_resposta: u64,
    /// Estimativa aproximada de tokens da resposta (veja [`estimar_tokens`]).
    pub tokens_estimados: u64,
    /// Resumo dos argumentos da chamada: mascarado e cortado antes de gravar. Vazio nas chamadas
    /// antigas e nas que o próprio app registra sem argumentos.
    pub args: Option<String>,
}

/// Resumo do banco para os seletores e os totais da tela Inspector.
#[derive(Debug, Clone, Serialize, PartialEq, Eq, Default)]
pub struct ResumoUso {
    pub total: i64,
    pub erros: i64,
    pub agentes: Vec<String>,
    pub sessoes: Vec<String>,
    pub destinos: Vec<String>,
}

/// Bytes por token na estimativa (AIE-44). Heurística usual para texto e JSON em UTF-8 com os
/// tokenizadores BPE dos modelos (cerca de 4 caracteres por token em inglês; em português com
/// acentos cada letra acentuada ocupa 2 bytes, então a conta tende a sobrar um pouco). É só uma
/// ordem de grandeza: o tokenizador real de cada modelo não está disponível no app.
pub const BYTES_POR_TOKEN: u64 = 4;

/// Estimativa aproximada de tokens de uma resposta de `bytes` bytes: bytes / 4, arredondado para
/// cima (uma resposta não vazia conta pelo menos 1 token).
pub fn estimar_tokens(bytes: u64) -> u64 {
    bytes.div_ceil(BYTES_POR_TOKEN)
}

/// Uso de uma tool num período: total de chamadas, erros, duração média e tamanho das respostas.
#[derive(Debug, Clone, Serialize, PartialEq)]
pub struct UsoTool {
    pub tool: String,
    pub chamadas: i64,
    pub erros: i64,
    pub duracao_media_ms: f64,
    /// Soma de `bytes_resposta` das chamadas do período.
    pub bytes_total: u64,
    /// Média de `bytes_resposta` por chamada.
    pub bytes_media: f64,
    /// Estimativa de tokens da soma das respostas (`estimar_tokens(bytes_total)`).
    pub tokens_estimados_total: u64,
    /// Estimativa de tokens por chamada (`bytes_media / BYTES_POR_TOKEN`).
    pub tokens_estimados_media: f64,
}

impl BancoUso {
    /// Uso por tool nos últimos `dias` a partir de `agora`, por chamadas decrescente e nome crescente.
    pub fn uso_por_tool(&self, dias: u32, agora: DateTime<Utc>) -> Resultado<Vec<UsoTool>> {
        let limite = formatar_momento(&(agora - Duration::days(i64::from(dias))));
        let mut consulta = self
            .conexao
            .prepare(
                "SELECT tool, COUNT(*), SUM(CASE WHEN erro IS NOT NULL THEN 1 ELSE 0 END), \
                 AVG(duracao_ms), COALESCE(SUM(bytes_resposta), 0), \
                 COALESCE(AVG(bytes_resposta), 0.0) FROM chamadas WHERE momento >= ?1 \
                 GROUP BY tool ORDER BY 2 DESC, tool ASC",
            )
            .map_err(erro_banco)?;
        let linhas = consulta
            .query_map(params![limite], |linha| {
                let bytes_total = linha.get::<_, i64>(4)?.max(0) as u64;
                let bytes_media: f64 = linha.get(5)?;
                Ok(UsoTool {
                    tool: linha.get(0)?,
                    chamadas: linha.get(1)?,
                    erros: linha.get(2)?,
                    duracao_media_ms: linha.get(3)?,
                    bytes_total,
                    bytes_media,
                    tokens_estimados_total: estimar_tokens(bytes_total),
                    tokens_estimados_media: bytes_media / BYTES_POR_TOKEN as f64,
                })
            })
            .map_err(erro_banco)?;
        linhas
            .collect::<rusqlite::Result<Vec<_>>>()
            .map_err(erro_banco)
    }

    /// Lista chamadas pelo filtro, da mais recente para a mais antiga.
    pub fn listar(&self, filtro: &FiltroChamadas) -> Resultado<Vec<ChamadaRegistrada>> {
        let mut sql = String::from(
            "SELECT id, momento, agente, sessao, tool, destino, duracao_ms, erro, bytes_resposta, args \
             FROM chamadas WHERE 1=1",
        );
        let mut valores: Vec<rusqlite::types::Value> = Vec::new();

        if let Some(agente) = filtro.agente.as_deref().filter(|v| !v.is_empty()) {
            sql.push_str(" AND agente = ?");
            valores.push(rusqlite::types::Value::Text(agente.to_string()));
        }
        if let Some(sessao) = filtro.sessao.as_deref().filter(|v| !v.is_empty()) {
            sql.push_str(" AND sessao = ?");
            valores.push(rusqlite::types::Value::Text(sessao.to_string()));
        }
        if let Some(destino) = filtro.destino.as_deref().filter(|v| !v.is_empty()) {
            sql.push_str(" AND destino = ?");
            valores.push(rusqlite::types::Value::Text(destino.to_string()));
        }
        if let Some(tool) = filtro.tool.as_deref().filter(|v| !v.is_empty()) {
            sql.push_str(" AND tool LIKE '%' || ? || '%'");
            valores.push(rusqlite::types::Value::Text(tool.to_string()));
        }
        if let Some(busca) = filtro
            .busca
            .as_deref()
            .map(str::trim)
            .filter(|v| !v.is_empty())
        {
            sql.push_str(
                " AND (instr(lower(tool), lower(?)) > 0 \
                 OR instr(lower(COALESCE(agente, '')), lower(?)) > 0 \
                 OR instr(lower(COALESCE(erro, '')), lower(?)) > 0 \
                 OR instr(lower(COALESCE(args, '')), lower(?)) > 0)",
            );
            for _ in 0..4 {
                valores.push(rusqlite::types::Value::Text(busca.to_string()));
            }
        }
        if filtro.so_erros {
            sql.push_str(" AND erro IS NOT NULL");
        }
        if let Some(antes) = filtro.antes_de_id {
            sql.push_str(" AND id < ?");
            valores.push(rusqlite::types::Value::Integer(antes));
        }

        let limite = if filtro.limite == 0 {
            LIMITE_LISTA_PADRAO
        } else {
            filtro.limite.min(LIMITE_LISTA_MAXIMO)
        };
        sql.push_str(" ORDER BY id DESC LIMIT ?");
        valores.push(rusqlite::types::Value::Integer(i64::from(limite)));

        let mut consulta = self.conexao.prepare(&sql).map_err(erro_banco)?;
        let linhas = consulta
            .query_map(rusqlite::params_from_iter(valores.iter()), |linha| {
                Ok(ChamadaRegistrada {
                    id: linha.get(0)?,
                    momento: linha.get(1)?,
                    agente: linha.get(2)?,
                    sessao: linha.get(3)?,
                    tool: linha.get(4)?,
                    destino: linha.get(5)?,
                    duracao_ms: linha.get::<_, i64>(6)? as u64,
                    erro: linha.get(7)?,
                    bytes_resposta: linha.get::<_, i64>(8)? as u64,
                    tokens_estimados: estimar_tokens(linha.get::<_, i64>(8)?.max(0) as u64),
                    args: linha.get(9)?,
                })
            })
            .map_err(erro_banco)?;
        linhas
            .collect::<rusqlite::Result<Vec<_>>>()
            .map_err(erro_banco)
    }

    /// Totais e valores distintos do banco.
    pub fn resumo(&self) -> Resultado<ResumoUso> {
        let total = self
            .conexao
            .query_row("SELECT COUNT(*) FROM chamadas", [], |linha| linha.get(0))
            .map_err(erro_banco)?;
        let erros = self
            .conexao
            .query_row(
                "SELECT COUNT(*) FROM chamadas WHERE erro IS NOT NULL",
                [],
                |linha| linha.get(0),
            )
            .map_err(erro_banco)?;
        let agentes = self.coletar_textos(
            "SELECT DISTINCT agente FROM chamadas WHERE agente IS NOT NULL ORDER BY agente",
        )?;
        let sessoes = self.coletar_textos(
            "SELECT sessao FROM chamadas WHERE sessao IS NOT NULL \
             GROUP BY sessao ORDER BY MAX(id) DESC LIMIT 50",
        )?;
        let destinos =
            self.coletar_textos("SELECT DISTINCT destino FROM chamadas ORDER BY destino")?;
        Ok(ResumoUso {
            total,
            erros,
            agentes,
            sessoes,
            destinos,
        })
    }

    /// Lê uma coluna de texto de uma consulta que devolve só essa coluna.
    fn coletar_textos(&self, sql: &str) -> Resultado<Vec<String>> {
        let mut consulta = self.conexao.prepare(sql).map_err(erro_banco)?;
        let linhas = consulta
            .query_map([], |linha| linha.get::<_, String>(0))
            .map_err(erro_banco)?;
        linhas
            .collect::<rusqlite::Result<Vec<_>>>()
            .map_err(erro_banco)
    }
}

/// Lista chamadas de um banco no caminho dado. Se o arquivo não existe, devolve lista vazia sem criá-lo.
pub fn consultar(caminho: &Path, filtro: &FiltroChamadas) -> Resultado<Vec<ChamadaRegistrada>> {
    if !caminho.exists() {
        return Ok(Vec::new());
    }
    BancoUso::abrir(caminho)?.listar(filtro)
}

/// Apaga o histórico de chamadas de um banco no caminho dado. Se o arquivo não existe, devolve 0 sem criá-lo.
pub fn limpar_historico_em(caminho: &Path) -> Resultado<usize> {
    if !caminho.exists() {
        return Ok(0);
    }
    BancoUso::abrir(caminho)?.limpar_chamadas()
}

/// Resume um banco no caminho dado. Se o arquivo não existe, devolve o resumo vazio sem criá-lo.
pub fn resumir(caminho: &Path) -> Resultado<ResumoUso> {
    if !caminho.exists() {
        return Ok(ResumoUso::default());
    }
    BancoUso::abrir(caminho)?.resumo()
}

/// Uso por tool nos últimos `dias` de um banco no caminho dado. Se o arquivo não existe, devolve lista vazia sem criá-lo.
pub fn uso_por_tool_em(caminho: &Path, dias: u32) -> Resultado<Vec<UsoTool>> {
    if !caminho.exists() {
        return Ok(Vec::new());
    }
    BancoUso::abrir(caminho)?.uso_por_tool(dias, Utc::now())
}

/// Lista diferenças de um banco no caminho dado. Se o arquivo não existe, devolve lista vazia sem criá-lo.
pub fn consultar_diferencas(
    caminho: &Path,
    filtro: &FiltroDiferencas,
) -> Resultado<Vec<DiferencaRegistrada>> {
    if !caminho.exists() {
        return Ok(Vec::new());
    }
    BancoUso::abrir(caminho)?.listar_diferencas(filtro)
}

/// Resume as diferenças de um banco no caminho dado. Se o arquivo não existe, devolve lista vazia sem criá-lo.
pub fn resumir_diferencas_em(caminho: &Path) -> Resultado<Vec<ResumoDiferencaTool>> {
    if !caminho.exists() {
        return Ok(Vec::new());
    }
    BancoUso::abrir(caminho)?.resumir_diferencas()
}

// ---------------------------------------------------------------------------------------------
// Agregados do relatório de uso (AIE-64)
// ---------------------------------------------------------------------------------------------

/// Liga a soma das chamadas nos agregados diários do relatório. O app liga ou desliga conforme o
/// interruptor "Coletar dados para o relatório"; desligado, nada novo entra nos agregados.
static AGREGACAO: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

/// Tamanho máximo da mensagem de erro guardada nos agregados (já mascarada por quem registra).
pub const LIMITE_MENSAGEM_ERRO_AGREGADA: usize = 300;

/// Chave em `relatorio_meta` que marca a cópia única das chamadas antigas para os agregados.
const META_AGREGADOS_INICIADOS: &str = "agregados_iniciados_em";

/// Liga ou desliga a soma nos agregados diários.
pub fn definir_agregacao(ligada: bool) {
    AGREGACAO.store(ligada, std::sync::atomic::Ordering::Relaxed);
}

/// Indica se a soma nos agregados diários está ligada.
pub fn agregacao_ligada() -> bool {
    AGREGACAO.load(std::sync::atomic::Ordering::Relaxed)
}

/// Dia (no fuso do computador) de um momento UTC, no formato `aaaa-mm-dd`.
pub fn dia_local(momento: &DateTime<Utc>) -> String {
    momento
        .with_timezone(&chrono::Local)
        .format("%Y-%m-%d")
        .to_string()
}

/// Uma linha dos agregados diários: uso de uma tool por um agente num dia.
#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
pub struct UsoDiario {
    pub dia: String,
    pub agente: String,
    pub tool: String,
    pub destino: String,
    pub chamadas: i64,
    pub erros: i64,
    pub duracao_total_ms: i64,
    pub duracao_max_ms: i64,
    pub bytes_total: i64,
}

/// Mensagens de erro de uma tool num dia, agrupadas pelo texto (já mascarado).
#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
pub struct ErroDiario {
    pub dia: String,
    pub agente: String,
    pub tool: String,
    pub mensagem: String,
    pub total: i64,
}

impl BancoUso {
    /// Soma uma chamada nos agregados diários (uso por dia, agente, tool e destino; e o erro, se
    /// houver). Os agregados não são apagados por `limpar_antigas` nem por `limpar_chamadas`.
    pub fn agregar(&self, chamada: &Chamada) -> Resultado<()> {
        let dia = dia_local(&chamada.momento);
        let agente = chamada.agente.clone().unwrap_or_default();
        let duracao = i64::try_from(chamada.duracao_ms).unwrap_or(i64::MAX);
        let bytes = i64::try_from(chamada.bytes_resposta).unwrap_or(i64::MAX);
        let erro = i64::from(chamada.erro.is_some());
        self.conexao
            .execute(
                "INSERT INTO uso_diario (dia, agente, tool, destino, chamadas, erros, \
                 duracao_total_ms, duracao_max_ms, bytes_total) \
                 VALUES (?1, ?2, ?3, ?4, 1, ?5, ?6, ?6, ?7) \
                 ON CONFLICT (dia, agente, tool, destino) DO UPDATE SET \
                 chamadas = chamadas + 1, erros = erros + excluded.erros, \
                 duracao_total_ms = duracao_total_ms + excluded.duracao_total_ms, \
                 duracao_max_ms = MAX(duracao_max_ms, excluded.duracao_max_ms), \
                 bytes_total = bytes_total + excluded.bytes_total",
                params![
                    dia,
                    agente,
                    chamada.tool,
                    chamada.destino,
                    erro,
                    duracao,
                    bytes
                ],
            )
            .map_err(erro_banco)?;
        if let Some(mensagem) = &chamada.erro {
            let mensagem: String = mensagem
                .chars()
                .take(LIMITE_MENSAGEM_ERRO_AGREGADA)
                .collect();
            self.conexao
                .execute(
                    "INSERT INTO erros_diarios (dia, agente, tool, mensagem, total) \
                     VALUES (?1, ?2, ?3, ?4, 1) \
                     ON CONFLICT (dia, agente, tool, mensagem) DO UPDATE SET total = total + 1",
                    params![dia, agente, chamada.tool, mensagem],
                )
                .map_err(erro_banco)?;
        }
        Ok(())
    }

    /// Na primeira vez em que a coleta é ligada, copia para os agregados as chamadas que já estão
    /// no banco (as dos últimos 90 dias). Nas vezes seguintes não faz nada. Devolve quantas copiou.
    pub fn iniciar_agregados(&self, agora: DateTime<Utc>) -> Resultado<usize> {
        let ja_iniciados: bool = self
            .conexao
            .query_row(
                "SELECT COUNT(*) > 0 FROM relatorio_meta WHERE chave = ?1",
                params![META_AGREGADOS_INICIADOS],
                |linha| linha.get(0),
            )
            .map_err(erro_banco)?;
        if ja_iniciados {
            return Ok(0);
        }
        let mut consulta = self
            .conexao
            .prepare(
                "SELECT momento, agente, sessao, tool, destino, duracao_ms, erro, bytes_resposta \
                 FROM chamadas ORDER BY id",
            )
            .map_err(erro_banco)?;
        let chamadas = consulta
            .query_map([], |linha| {
                let momento: String = linha.get(0)?;
                Ok((
                    momento,
                    Chamada {
                        momento: Utc::now(),
                        agente: linha.get(1)?,
                        sessao: linha.get(2)?,
                        tool: linha.get(3)?,
                        destino: linha.get(4)?,
                        duracao_ms: linha.get::<_, i64>(5)?.max(0) as u64,
                        erro: linha.get(6)?,
                        bytes_resposta: linha.get::<_, i64>(7)?.max(0) as u64,
                    },
                ))
            })
            .map_err(erro_banco)?
            .collect::<rusqlite::Result<Vec<_>>>()
            .map_err(erro_banco)?;
        drop(consulta);
        // Uma transação só: uma por chamada (com fsync) deixava a abertura do app parada por minutos.
        self.conexao
            .execute_batch("BEGIN IMMEDIATE")
            .map_err(erro_banco)?;
        let copiar = || -> Resultado<usize> {
            let mut copiadas = 0;
            for (momento, mut chamada) in chamadas {
                let Ok(data) = DateTime::parse_from_rfc3339(&momento) else {
                    continue;
                };
                chamada.momento = data.with_timezone(&Utc);
                self.agregar(&chamada)?;
                copiadas += 1;
            }
            self.conexao
                .execute(
                    "INSERT OR REPLACE INTO relatorio_meta (chave, valor) VALUES (?1, ?2)",
                    params![META_AGREGADOS_INICIADOS, formatar_momento(&agora)],
                )
                .map_err(erro_banco)?;
            Ok(copiadas)
        };
        match copiar() {
            Ok(copiadas) => {
                self.conexao.execute_batch("COMMIT").map_err(erro_banco)?;
                Ok(copiadas)
            }
            Err(e) => {
                let _ = self.conexao.execute_batch("ROLLBACK");
                Err(e)
            }
        }
    }

    /// Todos os agregados diários, do dia mais antigo ao mais novo.
    pub fn listar_uso_diario(&self) -> Resultado<Vec<UsoDiario>> {
        let mut consulta = self
            .conexao
            .prepare(
                "SELECT dia, agente, tool, destino, chamadas, erros, duracao_total_ms, \
                 duracao_max_ms, bytes_total FROM uso_diario ORDER BY dia, agente, tool, destino",
            )
            .map_err(erro_banco)?;
        let linhas = consulta
            .query_map([], |linha| {
                Ok(UsoDiario {
                    dia: linha.get(0)?,
                    agente: linha.get(1)?,
                    tool: linha.get(2)?,
                    destino: linha.get(3)?,
                    chamadas: linha.get(4)?,
                    erros: linha.get(5)?,
                    duracao_total_ms: linha.get(6)?,
                    duracao_max_ms: linha.get(7)?,
                    bytes_total: linha.get(8)?,
                })
            })
            .map_err(erro_banco)?;
        linhas
            .collect::<rusqlite::Result<Vec<_>>>()
            .map_err(erro_banco)
    }

    /// Todas as mensagens de erro agregadas, do dia mais antigo ao mais novo.
    pub fn listar_erros_diarios(&self) -> Resultado<Vec<ErroDiario>> {
        let mut consulta = self
            .conexao
            .prepare(
                "SELECT dia, agente, tool, mensagem, total FROM erros_diarios \
                 ORDER BY dia, agente, tool, total DESC",
            )
            .map_err(erro_banco)?;
        let linhas = consulta
            .query_map([], |linha| {
                Ok(ErroDiario {
                    dia: linha.get(0)?,
                    agente: linha.get(1)?,
                    tool: linha.get(2)?,
                    mensagem: linha.get(3)?,
                    total: linha.get(4)?,
                })
            })
            .map_err(erro_banco)?;
        linhas
            .collect::<rusqlite::Result<Vec<_>>>()
            .map_err(erro_banco)
    }
}

#[cfg(test)]
mod testes {
    use super::*;

    fn chamada_em(momento: DateTime<Utc>) -> Chamada {
        Chamada {
            momento,
            agente: None,
            sessao: None,
            tool: "buscar_notas".to_string(),
            destino: "cofre".to_string(),
            duracao_ms: 12,
            erro: None,
            bytes_resposta: 340,
        }
    }

    #[test]
    fn abrir_cria_arquivo_e_conta_zero() {
        let pasta = tempfile::tempdir().unwrap();
        let caminho = pasta.path().join("uso.sqlite");
        let banco = BancoUso::abrir(&caminho).unwrap();
        assert!(caminho.exists());
        assert_eq!(banco.contar().unwrap(), 0);
    }

    #[test]
    fn registrar_devolve_id_e_conta_um() {
        let pasta = tempfile::tempdir().unwrap();
        let banco = BancoUso::abrir(&pasta.path().join("uso.sqlite")).unwrap();
        let id = banco.registrar(&chamada_em(Utc::now())).unwrap();
        assert!(id > 0);
        assert_eq!(banco.contar().unwrap(), 1);
    }

    #[test]
    fn registra_com_campos_opcionais_vazios_sem_erro() {
        let pasta = tempfile::tempdir().unwrap();
        let banco = BancoUso::abrir(&pasta.path().join("uso.sqlite")).unwrap();
        let chamada = Chamada {
            agente: None,
            sessao: None,
            erro: None,
            ..chamada_em(Utc::now())
        };
        assert!(banco.registrar(&chamada).is_ok());
        assert_eq!(banco.contar().unwrap(), 1);
    }

    #[test]
    fn reabrir_mantem_as_linhas() {
        let pasta = tempfile::tempdir().unwrap();
        let caminho = pasta.path().join("uso.sqlite");
        let banco = BancoUso::abrir(&caminho).unwrap();
        banco.registrar(&chamada_em(Utc::now())).unwrap();
        drop(banco);
        let reaberto = BancoUso::abrir(&caminho).unwrap();
        assert_eq!(reaberto.contar().unwrap(), 1);
    }

    #[test]
    fn limpar_antigas_remove_so_as_de_mais_de_noventa_dias() {
        let pasta = tempfile::tempdir().unwrap();
        let banco = BancoUso::abrir(&pasta.path().join("uso.sqlite")).unwrap();
        let agora = Utc::now();
        banco
            .registrar(&chamada_em(agora - Duration::days(100)))
            .unwrap();
        banco
            .registrar(&chamada_em(agora - Duration::days(1)))
            .unwrap();
        assert_eq!(banco.limpar_antigas(90, agora).unwrap(), 1);
        assert_eq!(banco.contar().unwrap(), 1);
    }

    #[test]
    fn abrir_cria_subpasta_inexistente() {
        let pasta = tempfile::tempdir().unwrap();
        let caminho = pasta.path().join("a").join("b").join("uso.sqlite");
        let banco = BancoUso::abrir(&caminho);
        assert!(banco.is_ok());
        assert!(caminho.exists());
    }

    fn banco_temporario() -> (tempfile::TempDir, BancoUso) {
        let pasta = tempfile::tempdir().unwrap();
        let banco = BancoUso::abrir(&pasta.path().join("uso.sqlite")).unwrap();
        (pasta, banco)
    }

    #[test]
    fn filtra_por_agente_em_ordem_decrescente() {
        let (_pasta, banco) = banco_temporario();
        let agora = Utc::now();
        banco
            .registrar(&Chamada {
                agente: Some("claude".to_string()),
                ..chamada_em(agora)
            })
            .unwrap();
        banco
            .registrar(&Chamada {
                agente: Some("codex".to_string()),
                ..chamada_em(agora)
            })
            .unwrap();
        let id_mais_recente = banco
            .registrar(&Chamada {
                agente: Some("claude".to_string()),
                ..chamada_em(agora)
            })
            .unwrap();
        let filtro = FiltroChamadas {
            agente: Some("claude".to_string()),
            ..Default::default()
        };
        let linhas = banco.listar(&filtro).unwrap();
        assert_eq!(linhas.len(), 2);
        assert_eq!(linhas[0].id, id_mais_recente);
        assert!(linhas[0].id > linhas[1].id);
        assert!(linhas
            .iter()
            .all(|linha| linha.agente.as_deref() == Some("claude")));
    }

    #[test]
    fn so_erros() {
        let (_pasta, banco) = banco_temporario();
        let agora = Utc::now();
        banco.registrar(&chamada_em(agora)).unwrap();
        banco
            .registrar(&Chamada {
                erro: Some("nota não encontrada".to_string()),
                ..chamada_em(agora)
            })
            .unwrap();
        let filtro = FiltroChamadas {
            so_erros: true,
            ..Default::default()
        };
        let linhas = banco.listar(&filtro).unwrap();
        assert_eq!(linhas.len(), 1);
        assert_eq!(linhas[0].erro.as_deref(), Some("nota não encontrada"));
    }

    #[test]
    fn filtra_tool_por_trecho() {
        let (_pasta, banco) = banco_temporario();
        let agora = Utc::now();
        for tool in ["buscar_notas", "ler_pasta", "ler_nota"] {
            banco
                .registrar(&Chamada {
                    tool: tool.to_string(),
                    ..chamada_em(agora)
                })
                .unwrap();
        }
        let filtro = FiltroChamadas {
            tool: Some("nota".to_string()),
            ..Default::default()
        };
        let linhas = banco.listar(&filtro).unwrap();
        assert_eq!(linhas.len(), 2);
        assert!(linhas.iter().all(|linha| linha.tool.contains("nota")));
    }

    #[test]
    fn limite_zero_usa_padrao_e_alto_usa_maximo() {
        let (_pasta, banco) = banco_temporario();
        let agora = Utc::now();
        for _ in 0..3 {
            banco.registrar(&chamada_em(agora)).unwrap();
        }
        let padrao = banco.listar(&FiltroChamadas::default()).unwrap();
        assert_eq!(padrao.len(), 3);
        let alto = FiltroChamadas {
            limite: LIMITE_LISTA_MAXIMO + 1000,
            ..Default::default()
        };
        assert_eq!(banco.listar(&alto).unwrap().len(), 3);
        let pequeno = FiltroChamadas {
            limite: 2,
            ..Default::default()
        };
        assert_eq!(banco.listar(&pequeno).unwrap().len(), 2);
    }

    #[test]
    fn antes_de_id_pagina() {
        let (_pasta, banco) = banco_temporario();
        let agora = Utc::now();
        let ids: Vec<i64> = (0..5)
            .map(|_| banco.registrar(&chamada_em(agora)).unwrap())
            .collect();
        let filtro = FiltroChamadas {
            antes_de_id: Some(ids[3]),
            ..Default::default()
        };
        let linhas = banco.listar(&filtro).unwrap();
        let obtidos: Vec<i64> = linhas.iter().map(|linha| linha.id).collect();
        assert_eq!(obtidos, vec![ids[2], ids[1], ids[0]]);

        let pagina = FiltroChamadas {
            antes_de_id: Some(ids[3]),
            limite: 2,
            ..Default::default()
        };
        let obtidos: Vec<i64> = banco
            .listar(&pagina)
            .unwrap()
            .iter()
            .map(|linha| linha.id)
            .collect();
        assert_eq!(obtidos, vec![ids[2], ids[1]]);
    }

    #[test]
    fn resumo_conta_e_lista_distintos() {
        let (_pasta, banco) = banco_temporario();
        let agora = Utc::now();
        banco
            .registrar(&Chamada {
                agente: Some("claude".to_string()),
                sessao: Some("s1".to_string()),
                destino: "cofre".to_string(),
                ..chamada_em(agora)
            })
            .unwrap();
        banco
            .registrar(&Chamada {
                agente: Some("codex".to_string()),
                sessao: Some("s2".to_string()),
                destino: "plugin".to_string(),
                erro: Some("falhou".to_string()),
                ..chamada_em(agora)
            })
            .unwrap();
        banco
            .registrar(&Chamada {
                agente: Some("claude".to_string()),
                sessao: Some("s1".to_string()),
                destino: "cofre".to_string(),
                ..chamada_em(agora)
            })
            .unwrap();
        let resumo = banco.resumo().unwrap();
        assert_eq!(resumo.total, 3);
        assert_eq!(resumo.erros, 1);
        assert_eq!(resumo.agentes, vec!["claude", "codex"]);
        assert_eq!(resumo.sessoes, vec!["s1", "s2"]);
        assert_eq!(resumo.destinos, vec!["cofre", "plugin"]);
    }

    #[test]
    fn consultar_banco_inexistente_nao_cria_arquivo() {
        let pasta = tempfile::tempdir().unwrap();
        let caminho = pasta.path().join("nao_existe.sqlite");
        let linhas = consultar(&caminho, &FiltroChamadas::default()).unwrap();
        assert!(linhas.is_empty());
        assert_eq!(resumir(&caminho).unwrap(), ResumoUso::default());
        assert!(consultar_diferencas(&caminho, &FiltroDiferencas::default())
            .unwrap()
            .is_empty());
        assert!(resumir_diferencas_em(&caminho).unwrap().is_empty());
        assert!(!caminho.exists());
    }

    fn diferenca_em(tool: &str, momento: DateTime<Utc>) -> Diferenca {
        Diferenca {
            momento,
            agente: Some("Claude Code".to_string()),
            sessao: Some("s1".to_string()),
            tool: tool.to_string(),
            args: r#"{"q":"x"}"#.to_string(),
            resumo: "linha 1: plugin «a» / serviço «b»".to_string(),
            plugin: "a".to_string(),
            servico: "b".to_string(),
        }
    }

    #[test]
    fn registra_e_lista_diferencas() {
        let (_pasta, banco) = banco_temporario();
        let agora = Utc::now();
        let id = banco
            .registrar_diferenca(&diferenca_em("search", agora))
            .unwrap();
        assert!(id > 0);
        let linhas = banco
            .listar_diferencas(&FiltroDiferencas::default())
            .unwrap();
        assert_eq!(linhas.len(), 1);
        assert_eq!(linhas[0].id, id);
        assert_eq!(linhas[0].tool, "search");
        assert_eq!(linhas[0].agente.as_deref(), Some("Claude Code"));
        assert_eq!(linhas[0].plugin, "a");
        assert_eq!(linhas[0].servico, "b");
        assert_eq!(linhas[0].momento, formatar_momento(&agora));
    }

    #[test]
    fn lista_diferencas_com_filtro() {
        let (_pasta, banco) = banco_temporario();
        let agora = Utc::now();
        let mut ids = Vec::new();
        for tool in ["search", "find", "get_section", "search", "search"] {
            ids.push(
                banco
                    .registrar_diferenca(&diferenca_em(tool, agora))
                    .unwrap(),
            );
        }
        let filtro = FiltroDiferencas {
            tool: Some("sea".to_string()),
            ..Default::default()
        };
        let linhas = banco.listar_diferencas(&filtro).unwrap();
        let obtidos: Vec<i64> = linhas.iter().map(|l| l.id).collect();
        assert_eq!(obtidos, vec![ids[4], ids[3], ids[0]]);

        let pagina = FiltroDiferencas {
            antes_de: Some(ids[3]),
            limite: Some(2),
            ..Default::default()
        };
        let obtidos: Vec<i64> = banco
            .listar_diferencas(&pagina)
            .unwrap()
            .iter()
            .map(|l| l.id)
            .collect();
        assert_eq!(obtidos, vec![ids[2], ids[1]]);

        let alto = FiltroDiferencas {
            limite: Some(10_000),
            ..Default::default()
        };
        assert_eq!(banco.listar_diferencas(&alto).unwrap().len(), 5);
    }

    #[test]
    fn resume_diferencas_por_tool() {
        let (_pasta, banco) = banco_temporario();
        let agora = Utc::now();
        banco
            .registrar_diferenca(&diferenca_em("find", agora - Duration::hours(1)))
            .unwrap();
        banco
            .registrar_diferenca(&diferenca_em("search", agora - Duration::hours(2)))
            .unwrap();
        banco
            .registrar_diferenca(&diferenca_em("search", agora))
            .unwrap();
        let resumo = banco.resumir_diferencas().unwrap();
        assert_eq!(
            resumo,
            vec![
                ResumoDiferencaTool {
                    tool: "search".to_string(),
                    total: 2,
                    ultima: formatar_momento(&agora),
                },
                ResumoDiferencaTool {
                    tool: "find".to_string(),
                    total: 1,
                    ultima: formatar_momento(&(agora - Duration::hours(1))),
                },
            ]
        );
    }

    #[test]
    fn uso_por_tool_conta_so_os_ultimos_dias_e_ordena() {
        let (_pasta, banco) = banco_temporario();
        let agora = Utc::now();
        for (duracao, erro, bytes) in [
            (10, None, 100),
            (20, Some("falhou".to_string()), 200),
            (30, None, 301),
        ] {
            banco
                .registrar(&Chamada {
                    tool: "search".to_string(),
                    duracao_ms: duracao,
                    erro,
                    bytes_resposta: bytes,
                    ..chamada_em(agora - Duration::days(2))
                })
                .unwrap();
        }
        banco
            .registrar(&Chamada {
                tool: "find".to_string(),
                ..chamada_em(agora - Duration::days(40))
            })
            .unwrap();
        let uso = banco.uso_por_tool(30, agora).unwrap();
        assert_eq!(
            uso,
            vec![UsoTool {
                tool: "search".to_string(),
                chamadas: 3,
                erros: 1,
                duracao_media_ms: 20.0,
                bytes_total: 601,
                bytes_media: 601.0 / 3.0,
                tokens_estimados_total: 151,
                tokens_estimados_media: 601.0 / 3.0 / 4.0,
            }]
        );
    }

    #[test]
    fn estimar_tokens_arredonda_para_cima() {
        assert_eq!(estimar_tokens(0), 0);
        assert_eq!(estimar_tokens(1), 1);
        assert_eq!(estimar_tokens(4), 1);
        assert_eq!(estimar_tokens(5), 2);
        assert_eq!(estimar_tokens(40_000), 10_000);
    }

    #[test]
    fn listar_traz_a_estimativa_de_tokens_da_chamada() {
        let (_pasta, banco) = banco_temporario();
        banco
            .registrar(&Chamada {
                bytes_resposta: 1_001,
                ..chamada_em(Utc::now())
            })
            .unwrap();
        let linhas = banco.listar(&FiltroChamadas::default()).unwrap();
        assert_eq!(linhas[0].bytes_resposta, 1_001);
        assert_eq!(linhas[0].tokens_estimados, 251);
    }

    #[test]
    fn uso_por_tool_separa_tamanho_por_tool() {
        let (_pasta, banco) = banco_temporario();
        let agora = Utc::now();
        for (tool, bytes) in [("find", 40), ("find", 0), ("get_section", 8_000)] {
            banco
                .registrar(&Chamada {
                    tool: tool.to_string(),
                    bytes_resposta: bytes,
                    ..chamada_em(agora - Duration::hours(1))
                })
                .unwrap();
        }
        let uso = banco.uso_por_tool(30, agora).unwrap();
        let find = uso.iter().find(|u| u.tool == "find").unwrap();
        assert_eq!(find.bytes_total, 40);
        assert_eq!(find.bytes_media, 20.0);
        assert_eq!(find.tokens_estimados_total, 10);
        assert_eq!(find.tokens_estimados_media, 5.0);
        let secao = uso.iter().find(|u| u.tool == "get_section").unwrap();
        assert_eq!(secao.bytes_total, 8_000);
        assert_eq!(secao.tokens_estimados_total, 2_000);
    }

    #[test]
    fn limpar_antigas_apaga_diferencas_tambem() {
        let (_pasta, banco) = banco_temporario();
        let agora = Utc::now();
        banco
            .registrar(&chamada_em(agora - Duration::days(100)))
            .unwrap();
        banco
            .registrar_diferenca(&diferenca_em("search", agora - Duration::days(100)))
            .unwrap();
        banco
            .registrar_diferenca(&diferenca_em("search", agora - Duration::days(1)))
            .unwrap();
        assert_eq!(banco.limpar_antigas(90, agora).unwrap(), 2);
        assert_eq!(banco.contar().unwrap(), 0);
        assert_eq!(
            banco
                .listar_diferencas(&FiltroDiferencas::default())
                .unwrap()
                .len(),
            1
        );
    }

    #[test]
    fn registrar_com_args_guarda_o_resumo_e_a_busca_acha() {
        let (_pasta, banco) = banco_temporario();
        let agora = Utc::now();
        banco
            .registrar_com_args(
                &Chamada {
                    tool: "search".to_string(),
                    ..chamada_em(agora)
                },
                Some("{\"termos\":[\"Reunião Semanal\"]}"),
            )
            .unwrap();
        banco.registrar(&chamada_em(agora)).unwrap();
        let todas = banco.listar(&FiltroChamadas::default()).unwrap();
        assert_eq!(todas.len(), 2);
        // A mais nova (sem argumentos) vem primeiro.
        assert_eq!(todas[0].args, None);
        assert_eq!(
            todas[1].args.as_deref(),
            Some("{\"termos\":[\"Reunião Semanal\"]}")
        );
        let achadas = banco
            .listar(&FiltroChamadas {
                busca: Some("  semanal ".to_string()),
                ..Default::default()
            })
            .unwrap();
        assert_eq!(achadas.len(), 1);
        assert_eq!(achadas[0].tool, "search");
    }

    #[test]
    fn busca_livre_olha_tool_agente_e_erro() {
        let (_pasta, banco) = banco_temporario();
        let agora = Utc::now();
        banco
            .registrar(&Chamada {
                agente: Some("claude".to_string()),
                erro: Some("Obsidian fechado".to_string()),
                ..chamada_em(agora)
            })
            .unwrap();
        banco
            .registrar(&Chamada {
                tool: "git_status".to_string(),
                ..chamada_em(agora)
            })
            .unwrap();
        let contar = |busca: &str| {
            banco
                .listar(&FiltroChamadas {
                    busca: Some(busca.to_string()),
                    ..Default::default()
                })
                .unwrap()
                .len()
        };
        assert_eq!(contar("CLAUDE"), 1);
        assert_eq!(contar("fechado"), 1);
        assert_eq!(contar("git_"), 1);
        assert_eq!(contar("inexistente"), 0);
        // Curingas do LIKE não têm efeito: a busca é por trecho literal.
        assert_eq!(contar("%"), 0);
    }

    #[test]
    fn abrir_banco_antigo_sem_coluna_args_acrescenta_a_coluna() {
        let pasta = tempfile::tempdir().unwrap();
        let caminho = pasta.path().join("uso.sqlite");
        {
            let conexao = Connection::open(&caminho).unwrap();
            conexao
                .execute_batch(
                    "CREATE TABLE chamadas (
                        id INTEGER PRIMARY KEY AUTOINCREMENT,
                        momento TEXT NOT NULL,
                        agente TEXT,
                        sessao TEXT,
                        tool TEXT NOT NULL,
                        destino TEXT NOT NULL,
                        duracao_ms INTEGER NOT NULL,
                        erro TEXT,
                        bytes_resposta INTEGER NOT NULL
                    );
                    INSERT INTO chamadas (momento, tool, destino, duracao_ms, bytes_resposta)
                    VALUES ('2026-01-01T00:00:00.000Z', 'velha', 'servico', 1, 1);",
                )
                .unwrap();
        }
        let banco = BancoUso::abrir(&caminho).unwrap();
        let linhas = banco.listar(&FiltroChamadas::default()).unwrap();
        assert_eq!(linhas.len(), 1);
        assert_eq!(linhas[0].tool, "velha");
        assert_eq!(linhas[0].args, None);
        banco
            .registrar_com_args(&chamada_em(Utc::now()), Some("{}"))
            .unwrap();
        assert_eq!(banco.contar().unwrap(), 2);
    }

    #[test]
    fn limpar_chamadas_apaga_so_as_chamadas() {
        let (pasta, banco) = banco_temporario();
        banco.registrar(&chamada_em(Utc::now())).unwrap();
        banco.registrar(&chamada_em(Utc::now())).unwrap();
        banco
            .registrar_diferenca(&Diferenca {
                momento: Utc::now(),
                agente: None,
                sessao: None,
                tool: "search".to_string(),
                args: "{}".to_string(),
                resumo: "linha 1".to_string(),
                plugin: "a".to_string(),
                servico: "b".to_string(),
            })
            .unwrap();
        assert_eq!(banco.limpar_chamadas().unwrap(), 2);
        assert_eq!(banco.contar().unwrap(), 0);
        assert_eq!(
            banco
                .listar_diferencas(&FiltroDiferencas::default())
                .unwrap()
                .len(),
            1
        );
        // Sem arquivo, não cria nada.
        assert_eq!(
            limpar_historico_em(&pasta.path().join("outro.sqlite")).unwrap(),
            0
        );
        assert!(!pasta.path().join("outro.sqlite").exists());
    }

    #[test]
    fn agregados_somam_por_dia_e_sobrevivem_a_retencao() {
        let (_pasta, banco) = banco_temporario();
        let agora = Utc::now();
        let antiga = Chamada {
            agente: Some("claude".to_string()),
            duracao_ms: 40,
            erro: Some("nota não encontrada".to_string()),
            ..chamada_em(agora - Duration::days(120))
        };
        banco.registrar(&antiga).unwrap();
        banco.agregar(&antiga).unwrap();
        banco.agregar(&antiga).unwrap();
        let nova = Chamada {
            agente: Some("claude".to_string()),
            duracao_ms: 10,
            ..chamada_em(agora)
        };
        banco.agregar(&nova).unwrap();
        banco.limpar_antigas(90, agora).unwrap();
        banco.limpar_chamadas().unwrap();

        let uso = banco.listar_uso_diario().unwrap();
        assert_eq!(uso.len(), 2);
        let velho = &uso[0];
        assert_eq!(velho.dia, dia_local(&antiga.momento));
        assert_eq!(velho.chamadas, 2);
        assert_eq!(velho.erros, 2);
        assert_eq!(velho.duracao_total_ms, 80);
        assert_eq!(velho.duracao_max_ms, 40);
        assert_eq!(velho.bytes_total, 680);
        let erros = banco.listar_erros_diarios().unwrap();
        assert_eq!(erros.len(), 1);
        assert_eq!(erros[0].total, 2);
        assert_eq!(erros[0].mensagem, "nota não encontrada");
    }

    #[test]
    fn iniciar_agregados_copia_uma_vez_so() {
        let (_pasta, banco) = banco_temporario();
        let agora = Utc::now();
        banco.registrar(&chamada_em(agora)).unwrap();
        banco.registrar(&chamada_em(agora)).unwrap();
        assert_eq!(banco.iniciar_agregados(agora).unwrap(), 2);
        assert_eq!(banco.iniciar_agregados(agora).unwrap(), 0);
        let uso = banco.listar_uso_diario().unwrap();
        assert_eq!(uso.len(), 1);
        assert_eq!(uso[0].chamadas, 2);
        assert_eq!(uso[0].agente, "");
    }
}
