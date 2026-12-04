//! Leitura somente leitura dos bancos SQLite (*.db) de pacotes MCP no cofre.

use std::collections::{BTreeMap, HashSet};
use std::path::{Path, PathBuf};
use std::time::Duration;

use ai_ecosystem_index::cofre::{varrer, Varredura};
use rusqlite::{Connection, OpenFlags, Row};
use serde_json::{Map, Value};

/// Identidade e metadados de um pacote MCP lido de um arquivo `.db`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Pacote {
    pub id: String,
    pub nome: String,
    pub versao: String,
    pub app: String,
    pub tag: String,
    pub service_tag: Option<String>,
    pub service_param: Option<String>,
    pub caminho_db: PathBuf,
    pub pasta: Option<String>,
    pub tool_ids: Vec<String>,
}

/// Linha da tabela `requests` de um pacote MCP.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RequisicaoDb {
    pub id: String,
    pub titulo: String,
    pub metodo: String,
    pub path: String,
    pub categoria: Option<String>,
    pub grava: bool,
    pub descricao: String,
}

/// Linha da tabela `tools` de um pacote MCP.
#[derive(Debug, Clone, PartialEq)]
pub struct ToolDb {
    pub id: String,
    pub titulo: String,
    pub kind: String,
    pub request_id: Option<String>,
    pub descricao: String,
    pub service_tag: Option<String>,
    pub service_param: Option<String>,
    pub service_exclude_tag: Option<String>,
    pub params_schema: Value,
    pub tags: Vec<String>,
    pub response_fields: Option<Value>,
}

/// Conteúdo bruto lido de um único arquivo `.db`.
struct BancoLido {
    pacote: Pacote,
    tools: Vec<ToolDb>,
    requisicoes: Vec<RequisicaoDb>,
}

/// Descobre todos os arquivos `.db` do cofre a partir de uma varredura já concluída.
pub(crate) fn descobrir_bancos_na_varredura(
    pasta_cofre: &Path,
    varredura: &Varredura,
) -> Vec<PathBuf> {
    varredura
        .arquivos
        .values()
        .filter(|arquivo| arquivo.extensao == "db")
        .map(|arquivo| {
            arquivo
                .caminho
                .split('/')
                .fold(pasta_cofre.to_path_buf(), |acc, seg| acc.join(seg))
        })
        .collect()
}

/// Descobre todos os arquivos `.db` do cofre, ignorando arquivos e pastas ocultos (`.*`),
/// em ordem determinística por caminho relativo (como o Obsidian).
pub fn descobrir_bancos(pasta_cofre: &Path) -> Vec<PathBuf> {
    let varredura = varrer(pasta_cofre);
    descobrir_bancos_na_varredura(pasta_cofre, &varredura)
}

/// Carrega e desduplica pacotes, tools e requisições usando uma varredura já feita do cofre.
pub(crate) fn carregar_pacotes_com_varredura(
    pasta_cofre: &Path,
    varredura: &Varredura,
) -> (
    Vec<Pacote>,
    Vec<ToolDb>,
    BTreeMap<String, RequisicaoDb>,
    Vec<String>,
) {
    let bancos = descobrir_bancos_na_varredura(pasta_cofre, varredura);
    let mut pacotes = Vec::new();
    let mut tools = Vec::new();
    let mut requisicoes: BTreeMap<String, RequisicaoDb> = BTreeMap::new();
    let mut avisos = Vec::new();
    let mut tools_vistas: HashSet<String> = HashSet::new();

    for caminho in bancos {
        let rel = caminho
            .strip_prefix(pasta_cofre)
            .unwrap_or(&caminho)
            .to_string_lossy()
            .replace('\\', "/");

        match ler_banco(pasta_cofre, &caminho) {
            Ok(mut lido) => {
                let mut aceitas = Vec::new();
                for tool in lido.tools {
                    if tools_vistas.insert(tool.id.clone()) {
                        aceitas.push(tool.id.clone());
                        tools.push(tool);
                    }
                }
                for req in lido.requisicoes {
                    requisicoes.entry(req.id.clone()).or_insert(req);
                }
                lido.pacote.tool_ids = aceitas;
                pacotes.push(lido.pacote);
            }
            Err(erro) => {
                avisos.push(format!(
                    "Environment Keys: could not open database {rel}: {erro}"
                ));
            }
        }
    }

    (pacotes, tools, requisicoes, avisos)
}

/// Carrega e desduplica pacotes, tools e requisições de todos os bancos `.db` do cofre.
/// Bancos ilegíveis ou sem tabela `tools` não interrompem o carregamento: viram avisos.
pub fn carregar_pacotes(
    pasta_cofre: &Path,
) -> (
    Vec<Pacote>,
    Vec<ToolDb>,
    BTreeMap<String, RequisicaoDb>,
    Vec<String>,
) {
    let varredura = varrer(pasta_cofre);
    carregar_pacotes_com_varredura(pasta_cofre, &varredura)
}

/// Tenta ler o banco em modo somente leitura normal; se falhar (ex.: WAL travado), tenta `immutable=1`.
fn ler_banco(pasta_cofre: &Path, caminho: &Path) -> Result<BancoLido, String> {
    ler_com_flags(pasta_cofre, caminho, false)
        .or_else(|_| ler_com_flags(pasta_cofre, caminho, true))
}

fn abrir_conexao(caminho: &Path, imutavel: bool) -> rusqlite::Result<Connection> {
    let flags = OpenFlags::SQLITE_OPEN_READ_ONLY | OpenFlags::SQLITE_OPEN_URI;
    let conexao = if imutavel {
        let texto = caminho
            .to_string_lossy()
            .replace('\\', "/")
            .replace('%', "%25")
            .replace('?', "%3f")
            .replace('#', "%23")
            .replace(' ', "%20");
        let uri = format!("file:{texto}?immutable=1");
        Connection::open_with_flags(uri, flags)?
    } else {
        Connection::open_with_flags(caminho, flags)?
    };
    conexao.busy_timeout(Duration::from_secs(3))?;
    Ok(conexao)
}

fn ler_com_flags(pasta_cofre: &Path, caminho: &Path, imutavel: bool) -> Result<BancoLido, String> {
    let conexao = abrir_conexao(caminho, imutavel).map_err(|e| e.to_string())?;
    let tools = consultar_tools(&conexao).map_err(|e| e.to_string())?;
    let requisicoes = consultar_requisicoes(&conexao).unwrap_or_default();
    let pacote = consultar_pacote(&conexao, pasta_cofre, caminho);

    Ok(BancoLido {
        pacote,
        tools,
        requisicoes,
    })
}

/// Descobre as colunas existentes numa tabela (whitelist estrita para evitar injeção em PRAGMA).
fn colunas_tabela(conexao: &Connection, tabela: &str) -> HashSet<String> {
    let pragma = match tabela {
        "mcp_package" => "PRAGMA table_info(mcp_package)",
        "tools" => "PRAGMA table_info(tools)",
        "requests" => "PRAGMA table_info(requests)",
        _ => return HashSet::new(),
    };

    let Ok(mut stmt) = conexao.prepare(pragma) else {
        return HashSet::new();
    };
    let Ok(linhas) = stmt.query_map([], |row| row.get::<_, String>(1)) else {
        return HashSet::new();
    };
    linhas.flatten().map(|c| c.to_lowercase()).collect()
}

fn texto_opcional(row: &Row<'_>, idx: Option<usize>) -> Option<String> {
    let i = idx?;
    row.get::<_, Option<String>>(i)
        .ok()
        .flatten()
        .filter(|s| !s.is_empty())
}

fn texto_obrigatorio(row: &Row<'_>, idx: Option<usize>) -> String {
    idx.and_then(|i| row.get::<_, Option<String>>(i).ok().flatten())
        .unwrap_or_default()
}

/// Extrai a pasta do pacote (ex.: "Jira Cloud") do caminho relativo no cofre.
fn pasta_do_banco(pasta_cofre: &Path, caminho: &Path) -> Option<String> {
    let rel = caminho
        .strip_prefix(pasta_cofre)
        .ok()
        .map(|p| p.to_string_lossy().replace('\\', "/"))?;

    let segmentos: Vec<&str> = rel.split('/').filter(|s| !s.is_empty()).collect();
    if segmentos.len() >= 2 {
        // Caso padrão ".../MCP/<Pasta>/<arquivo>.db" ou ".../MCPs/<Pasta>/<arquivo>.db",
        // ou o diretório pai imediato caso o pacote não esteja sob MCP/MCPs.
        for janela in segmentos.windows(2) {
            if janela[0].eq_ignore_ascii_case("MCP") || janela[0].eq_ignore_ascii_case("MCPs") {
                return Some(janela[1].to_string());
            }
        }
        return Some(segmentos[segmentos.len() - 2].to_string());
    }
    None
}

fn consultar_pacote(conexao: &Connection, pasta_cofre: &Path, caminho: &Path) -> Pacote {
    let pasta = pasta_do_banco(pasta_cofre, caminho);
    let cols = colunas_tabela(conexao, "mcp_package");
    let candidatos = [
        "id",
        "name",
        "version",
        "app",
        "tag",
        "service_tag",
        "service_param",
    ];
    let presentes: Vec<&str> = candidatos
        .iter()
        .copied()
        .filter(|c| cols.contains(*c))
        .collect();

    if !presentes.is_empty() {
        let sql = format!("SELECT {} FROM mcp_package LIMIT 1", presentes.join(", "));
        if let Ok(mut stmt) = conexao.prepare(&sql) {
            let idx = |nome: &str| presentes.iter().position(|c| *c == nome);
            if let Ok(mut linhas) = stmt.query([]) {
                if let Ok(Some(row)) = linhas.next() {
                    return Pacote {
                        id: texto_obrigatorio(row, idx("id")),
                        nome: texto_obrigatorio(row, idx("name")),
                        versao: texto_obrigatorio(row, idx("version")),
                        app: texto_obrigatorio(row, idx("app")),
                        tag: texto_obrigatorio(row, idx("tag")),
                        service_tag: texto_opcional(row, idx("service_tag")),
                        service_param: texto_opcional(row, idx("service_param")),
                        caminho_db: caminho.to_path_buf(),
                        pasta,
                        tool_ids: Vec::new(),
                    };
                }
            }
        }
    }

    Pacote {
        id: String::new(),
        nome: String::new(),
        versao: String::new(),
        app: String::new(),
        tag: String::new(),
        service_tag: None,
        service_param: None,
        caminho_db: caminho.to_path_buf(),
        pasta,
        tool_ids: Vec::new(),
    }
}

fn consultar_tools(conexao: &Connection) -> Result<Vec<ToolDb>, rusqlite::Error> {
    let cols = colunas_tabela(conexao, "tools");
    if cols.is_empty() || !cols.contains("id") {
        // Dispara erro real do SQLite caso a tabela `tools` não exista (como em scripts.db).
        let _ = conexao.prepare("SELECT id FROM tools LIMIT 1")?;
        return Ok(Vec::new());
    }

    let candidatos = [
        "id",
        "title",
        "kind",
        "request_id",
        "description",
        "service_tag",
        "service_param",
        "service_exclude_tag",
        "response_fields",
        "params_schema",
        "tags",
    ];
    let presentes: Vec<&str> = candidatos
        .iter()
        .copied()
        .filter(|c| cols.contains(*c))
        .collect();

    let sql = format!("SELECT {} FROM tools", presentes.join(", "));
    let mut stmt = conexao.prepare(&sql)?;
    let idx = |nome: &str| presentes.iter().position(|c| *c == nome);

    let linhas = stmt.query_map([], |row| {
        let id = texto_obrigatorio(row, idx("id"));
        let titulo = texto_obrigatorio(row, idx("title"));
        let kind_bruto = texto_obrigatorio(row, idx("kind"));
        let kind = if kind_bruto == "script" {
            "script".to_string()
        } else {
            "request".to_string()
        };
        let request_id = texto_opcional(row, idx("request_id"));
        let descricao = texto_obrigatorio(row, idx("description"));
        let service_tag = texto_opcional(row, idx("service_tag"));
        let service_param = texto_opcional(row, idx("service_param"));
        let service_exclude_tag = texto_opcional(row, idx("service_exclude_tag"));
        let params_schema = analisar_params_schema(texto_opcional(row, idx("params_schema")));
        let tags = analisar_tags(texto_opcional(row, idx("tags")));
        let response_fields = analisar_response_fields(texto_opcional(row, idx("response_fields")));

        Ok(ToolDb {
            id,
            titulo,
            kind,
            request_id,
            descricao,
            service_tag,
            service_param,
            service_exclude_tag,
            params_schema,
            tags,
            response_fields,
        })
    })?;

    linhas.collect()
}

fn consultar_requisicoes(conexao: &Connection) -> Result<Vec<RequisicaoDb>, rusqlite::Error> {
    let cols = colunas_tabela(conexao, "requests");
    if cols.is_empty() || !cols.contains("id") {
        return Ok(Vec::new());
    }

    let candidatos = [
        "id",
        "title",
        "method",
        "path",
        "category",
        "writes_data",
        "description",
    ];
    let presentes: Vec<&str> = candidatos
        .iter()
        .copied()
        .filter(|c| cols.contains(*c))
        .collect();

    let sql = format!("SELECT {} FROM requests", presentes.join(", "));
    let mut stmt = conexao.prepare(&sql)?;
    let idx = |nome: &str| presentes.iter().position(|c| *c == nome);

    let linhas = stmt.query_map([], |row| {
        let grava = idx("writes_data")
            .and_then(|i| row.get::<_, Option<i64>>(i).ok().flatten())
            .is_some_and(|n| n != 0);

        Ok(RequisicaoDb {
            id: texto_obrigatorio(row, idx("id")),
            titulo: texto_obrigatorio(row, idx("title")),
            metodo: texto_obrigatorio(row, idx("method")),
            path: texto_obrigatorio(row, idx("path")),
            categoria: texto_opcional(row, idx("category")),
            grava,
            descricao: texto_obrigatorio(row, idx("description")),
        })
    })?;

    linhas.collect()
}

fn analisar_params_schema(bruto: Option<String>) -> Value {
    let Some(texto) = bruto else {
        return Value::Object(Map::new());
    };
    let aparado = texto.trim();
    if aparado.is_empty() {
        return Value::Object(Map::new());
    }
    match serde_json::from_str::<Value>(aparado) {
        Ok(Value::Object(mapa)) => Value::Object(mapa),
        _ => Value::Object(Map::new()),
    }
}

fn analisar_tags(bruto: Option<String>) -> Vec<String> {
    let Some(texto) = bruto else {
        return Vec::new();
    };
    let aparado = texto.trim();
    if aparado.is_empty() {
        return Vec::new();
    }
    match serde_json::from_str::<Value>(aparado) {
        Ok(Value::Array(itens)) => itens
            .into_iter()
            .filter_map(|v| match v {
                Value::String(s) => Some(s),
                _ => None,
            })
            .collect(),
        _ => Vec::new(),
    }
}

/// Port de `parseResponseFields` do `mcpDb.ts`: aceita array JSON ou texto separado por vírgula.
fn analisar_response_fields(bruto: Option<String>) -> Option<Value> {
    let texto = bruto?;
    let aparado = texto.trim();
    if aparado.is_empty() {
        return None;
    }

    if aparado.starts_with('[') {
        if let Ok(Value::Array(itens)) = serde_json::from_str::<Value>(aparado) {
            let campos: Vec<Value> = itens
                .into_iter()
                .filter_map(|v| valor_para_texto_simples(&v))
                .map(|s| s.trim().to_string())
                .filter(|s| !s.is_empty())
                .map(Value::String)
                .collect();
            return if campos.is_empty() {
                None
            } else {
                Some(Value::Array(campos))
            };
        }
    }

    let campos: Vec<Value> = aparado
        .split(',')
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
        .map(Value::String)
        .collect();

    if campos.is_empty() {
        None
    } else {
        Some(Value::Array(campos))
    }
}

fn valor_para_texto_simples(valor: &Value) -> Option<String> {
    match valor {
        Value::String(s) => Some(s.clone()),
        Value::Number(n) => Some(n.to_string()),
        Value::Bool(b) => Some(b.to_string()),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;
    use tempfile::TempDir;

    fn criar_db_pacote(caminho: &Path, pkg_sql: Option<&str>, tools_sql: &str, reqs_sql: &str) {
        if let Some(pai) = caminho.parent() {
            fs::create_dir_all(pai).expect("criar pasta");
        }
        let conn = Connection::open(caminho).expect("abrir sqlite");
        if let Some(sql) = pkg_sql {
            conn.execute_batch(sql).expect("criar mcp_package");
        }
        conn.execute_batch(tools_sql).expect("criar tools");
        conn.execute_batch(reqs_sql).expect("criar requests");
    }

    #[test]
    fn descobrir_ignora_ocultos_e_carrega_com_desduplicacao() {
        let dir = TempDir::new().expect("tempdir");
        let raiz = dir.path();

        // Banco oculto deve ser ignorado.
        criar_db_pacote(
            &raiz.join(".obsidian/plugins/ai-ecosystem/tools.db"),
            None,
            "CREATE TABLE tools(id TEXT);",
            "CREATE TABLE requests(id TEXT);",
        );

        // Banco sem tabela tools gera aviso, mas não falha.
        fs::create_dir_all(raiz.join("scripts")).expect("scripts dir");
        let sem_tools = Connection::open(raiz.join("scripts/scripts.db")).expect("scripts db");
        sem_tools
            .execute_batch("CREATE TABLE scripts(id TEXT);")
            .expect("tabela scripts");
        drop(sem_tools);

        // Primeiro pacote (sem response_fields nem spec_url) deve prevalecer na desduplicação.
        criar_db_pacote(
            &raiz.join("MCP/Confluence/confluence-v2.db"),
            Some(
                "CREATE TABLE mcp_package(id TEXT, name TEXT, version TEXT, app TEXT, tag TEXT, service_tag TEXT, service_param TEXT);
                 INSERT INTO mcp_package VALUES('conf','Confluence','2.0','Confluence','mcp/confluence','atlassian/instance','instance');",
            ),
            "CREATE TABLE tools(id TEXT, title TEXT, kind TEXT, request_id TEXT, description TEXT, service_tag TEXT, service_param TEXT, service_exclude_tag TEXT, params_schema TEXT, tags TEXT);
             INSERT INTO tools VALUES('conf_get','Get Page','request','req_1','Desc 1','atlassian/instance','instance','template','{\"id\":{\"type\":\"string\",\"required\":true}}','[\"read\"]');",
            "CREATE TABLE requests(id TEXT, title TEXT, method TEXT, path TEXT, category TEXT, writes_data INTEGER, description TEXT);
             INSERT INTO requests VALUES('req_1','Get Page','GET','/wiki/api/v2/pages/{{param:id}}','Pages',0,'```http\nGET {{service.url}}/wiki/api/v2/pages/{{param:id}}\n```');",
        );

        // Duplicata em mcp.db não deve sobrescrever conf_get.
        criar_db_pacote(
            &raiz.join("MCP/Confluence/mcp.db"),
            Some(
                "CREATE TABLE mcp_package(id TEXT, name TEXT, app TEXT, tag TEXT);
                 INSERT INTO mcp_package VALUES('conf-dup','Confluence Dup','Confluence','mcp/confluence');",
            ),
            "CREATE TABLE tools(id TEXT, title TEXT, kind TEXT, request_id TEXT, description TEXT, service_tag TEXT, service_param TEXT, service_exclude_tag TEXT, params_schema TEXT, tags TEXT, response_fields TEXT);
             INSERT INTO tools VALUES('conf_get','Get Page DUP','request','req_1','DUP',NULL,NULL,NULL,'{}','[]','id, title');
             INSERT INTO tools VALUES('conf_del','Delete Page','request','req_2','Del',NULL,NULL,NULL,'{}','[\"write\"]','[\"id\"]');",
            "CREATE TABLE requests(id TEXT, title TEXT, method TEXT, path TEXT, category TEXT, writes_data INTEGER, description TEXT);
             INSERT INTO requests VALUES('req_1','DUP','POST','/dup',NULL,1,'');
             INSERT INTO requests VALUES('req_2','Del','DELETE','/wiki/api/v2/pages/{{param:id}}',NULL,1,'');",
        );

        let descobertos = descobrir_bancos(raiz);
        assert_eq!(descobertos.len(), 3);
        assert!(descobertos
            .iter()
            .all(|p| !p.to_string_lossy().contains(".obsidian")));

        let (pacotes, tools, reqs, avisos) = carregar_pacotes(raiz);
        assert_eq!(avisos.len(), 1);
        assert!(avisos[0].contains("scripts/scripts.db"));
        assert_eq!(pacotes.len(), 2);
        assert_eq!(tools.len(), 2);

        let get = tools.iter().find(|t| t.id == "conf_get").expect("conf_get");
        assert_eq!(get.titulo, "Get Page");
        assert_eq!(get.response_fields, None);
        assert_eq!(reqs.get("req_1").expect("req_1").metodo, "GET");

        let del = tools.iter().find(|t| t.id == "conf_del").expect("conf_del");
        assert_eq!(del.response_fields, Some(serde_json::json!(["id"])));
        assert!(reqs.get("req_2").expect("req_2").grava);
    }

    #[test]
    fn parse_response_fields_aceita_csv_e_json() {
        assert_eq!(
            analisar_response_fields(Some(" a , b , ".into())),
            Some(serde_json::json!(["a", "b"]))
        );
        assert_eq!(
            analisar_response_fields(Some("[\"x\", \" y \"]".into())),
            Some(serde_json::json!(["x", "y"]))
        );
        assert_eq!(analisar_response_fields(Some("   ".into())), None);
    }
}
