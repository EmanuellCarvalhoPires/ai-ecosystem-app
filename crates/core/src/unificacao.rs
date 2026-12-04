//! Tools expostas no `tools/list` (nomes e parâmetros em inglês) e tradução das chamadas para as
//! tools internas do catálogo (nomes e parâmetros em português, como no plugin do Obsidian).
//!
//! Só `search`, `find`, `get_section` e `tools_run` (mais as tools de outros módulos que a fonte
//! expõe e as de `EXPOSTAS_PADRAO`, AIE-54) aparecem no `tools/list`. As
//! outras tools do catálogo seguem indexadas, acessíveis por `tools_run`. As tools unificadas continuam aceitas
//! como alias oculto, e os parâmetros antigos em português também:
//!
//! - `tools_find` → `search` com `tools: true`;
//! - `tools_describe` → `search` ou `get_section` com `tool: "<id>"`;
//! - `list_files` e `list_folders` → `find` com `list`;
//! - `read_table` → `get_section` numa planilha (xlsx, csv, tsv);
//! - `list_tags` → `search` com `tags: true`;
//! - `recent_notes` → `search` com `recent: true`.
//!
//! AIE-9: `scope` (catálogo: `escopo`) em `search`, `find` e `get_section` escolhe onde procurar
//! sem pasta absoluta: `vault` (padrão, só o cofre), `indexed` (as pastas indexadas nas
//! Configurações do app) ou `all` (os dois). Um `folder` absoluto dentro de uma pasta indexada usa
//! o índice dela; fora das pastas indexadas, a varredura na hora de sempre. No `get_section`,
//! `folder` é a pasta base de um `file` relativo.

use serde_json::{json, Map, Value};

use crate::catalogo::ToolCatalogo;

/// Tools que ficam fora do `tools/list`, mas seguem aceitas pelo porteiro (alias oculto).
pub const ALIASES_OCULTOS: [&str; 7] = [
    "tools_find",
    "tools_describe",
    "list_files",
    "list_folders",
    "read_table",
    "list_tags",
    "recent_notes",
];

/// Tools expostas definidas pelo app, na ordem do `tools/list`.
pub const EXPOSTAS: [&str; 4] = ["search", "find", "get_section", "tools_run"];

/// AIE-54: tools do catálogo expostas por padrão no `tools/list`, além das quatro de `EXPOSTAS`
/// (lista fixa no código, sem tela de configuração). Cada tool exposta custa contexto em toda
/// sessão: só entram as de uso frequente; o resto segue indexado, acessível por `tools_run`.
/// A tool só aparece se estiver no catálogo (módulo ativo ou banco do plugin) e a ordem é esta.
///
/// AIE-222 (ADR 0027, decisão 5): `code_search`, `code_node` e `code_path` entram aqui por exceção
/// deliberada à regra de lista curta. O agente só as usa se as vir na lista (a `code_search` tem de
/// ser a primeira chamada de quem vai implementar algo), e a descrição delas no `tools/list` é uma
/// versão curta em inglês (`definicao_exposta_codigo`); o catálogo, o Inspector e o `search` com
/// `tools: true` seguem com a descrição longa em português, e o `tools_run` continua aceitando os nomes.
pub const EXPOSTAS_PADRAO: [&str; 40] = [
    // Notificações e aprovações nativas no app (AIE-235).
    "app_notificar",
    "app_pedir_aprovacao",
    // Kanban: leitura e escrita mais usadas.
    "kanban_list_boards",
    "kanban_get_board",
    "kanban_get_column",
    "kanban_get_ticket",
    "kanban_create_ticket",
    "kanban_update_ticket",
    "kanban_add_comment",
    "kanban_manage_checklist",
    "kanban_link_log",
    "kanban_link_note",
    // Jira (API do Environment Keys): ler, buscar por JQL, comentar, transitar, criar e editar.
    "jira_get_issue",
    "jira_search_for_issues_using_jql_enhanced_search_get",
    "jira_get_comments",
    "jira_add_comment",
    "jira_get_transitions",
    "jira_transition_issue",
    "jira_create_issue",
    "jira_edit_issue",
    // Notas: propor edição para o usuário aceitar no editor do app.
    "propor_edicao_nota",
    // Sticky Notes e Fila de Foco.
    "sticky_create",
    "sticky_list",
    "focus_task_create",
    "focus_task_list",
    "focus_task_update",
    // Notas a partir de moldes (AI Templates).
    "create_note_from_template",
    "list_templates",
    "get_template_schema",
    "preview_template",
    // AIE-83: documentos (PDF, DOCX etc.) preenchidos com os agrupamentos do cofre, entregues em
    // .7z com senha que só o app mostra.
    "fill_document",
    // AIE-92: rascunho de e-mail no Outlook com as variáveis do cofre (nunca envia).
    "create_email_draft",
    // Sugeridas: estado do git e scripts do cofre, usados em quase todo fluxo de desenvolvimento.
    "git_status",
    "git_diff",
    "git_log",
    "ecosystem_run_script",
    "ecosystem_list_scripts",
    // AIE-222: arquivos candidatos para uma implementação e consultas do grafo de código (o app é a
    // porta única do grafo; o MCP `graphify` sai no AIE-223).
    "code_search",
    "code_node",
    "code_path",
];

/// Parâmetros do `search` (inglês → português do catálogo).
const PARAMS_SEARCH: &[(&str, &str)] = &[
    ("terms", "termos"),
    ("title", "titulo"),
    ("children", "filhas"),
    ("tree", "arvore"),
    ("depth", "profundidade"),
    ("note", "nota"),
    ("section", "secao"),
    ("compact", "compacto"),
    ("limit", "limite"),
    ("synonyms", "sinonimos"),
    ("exact", "exato"),
    ("invalidated", "incluir_invalidados"),
    ("detail", "detalhe"),
    ("read", "ler"),
    ("ext", "extensoes"),
    ("folder", "pasta"),
    ("recursive", "recursivo"),
    ("hidden", "incluir_ocultas"),
    ("scope", "escopo"),
];

/// Parâmetros do `find` no modo de busca por nome.
const PARAMS_FIND: &[(&str, &str)] = &[
    ("folder", "pasta"),
    ("limit", "limite"),
    ("compact", "compacto"),
    ("detail", "detalhe"),
    ("ext", "extensoes"),
    ("hidden", "incluir_ocultas"),
    ("scope", "escopo"),
];

/// Parâmetros do `find` no modo de listagem (`list_files`).
const PARAMS_LISTAGEM: &[(&str, &str)] = &[
    ("folder", "pasta"),
    ("recursive", "recursivo"),
    ("query", "filtro"),
    ("filter", "filtro"),
    ("limit", "limite"),
];

/// Parâmetros do `get_section` (e de cada item de `batch`).
const PARAMS_SECAO: &[(&str, &str)] = &[
    ("file", "arquivo"),
    ("section", "secao"),
    ("line_start", "linha_inicio"),
    ("line_end", "linha_fim"),
    ("page_start", "pagina_inicio"),
    ("page_end", "pagina_fim"),
    ("compact", "compacto"),
    ("batch", "pedidos"),
    ("folder", "pasta"),
    ("scope", "escopo"),
];

/// Parâmetros do `get_section` numa planilha (`read_table`).
const PARAMS_TABELA: &[(&str, &str)] = &[
    ("file", "arquivo"),
    ("sheet", "aba"),
    ("line_start", "linha_inicio"),
    ("line_end", "linha_fim"),
    ("columns", "colunas"),
    ("format", "formato"),
];

/// Parâmetros do `search` com `recent: true` (`recent_notes`).
const PARAMS_RECENTES: &[(&str, &str)] = &[("limit", "limite"), ("folder", "pasta")];

/// Parâmetros do `search` com `tags: true` (`list_tags`).
const PARAMS_TAGS: &[(&str, &str)] = &[
    ("tag", "prefixo"),
    ("prefix", "prefixo"),
    ("limit", "limite"),
];

/// Extensões lidas pelo `read_table` mesmo sem `sheet`, `columns` ou `format`.
const EXTENSOES_PLANILHA: [&str; 4] = ["xlsx", "xlsm", "xls", "ods"];
/// Extensões de texto tabular: vão ao `read_table` só com `sheet`, `columns` ou `format`.
const EXTENSOES_TABULARES: [&str; 2] = ["csv", "tsv"];

/// Troca as chaves em inglês pelas do catálogo. Se a chave antiga já veio, ela vale.
fn renomear(args: &mut Map<String, Value>, mapa: &[(&str, &str)]) {
    for (ingles, portugues) in mapa {
        if let Some(valor) = args.remove(*ingles) {
            args.entry(portugues.to_string()).or_insert(valor);
        }
    }
}

/// Verdadeiro se o argumento veio como `true` (ou texto "true").
fn ligado(args: &Map<String, Value>, chave: &str) -> bool {
    match args.get(chave) {
        Some(Value::Bool(b)) => *b,
        Some(Value::String(s)) => s.eq_ignore_ascii_case("true"),
        _ => false,
    }
}

/// Primeiro valor presente entre as chaves, removendo todas.
fn tirar(args: &mut Map<String, Value>, chaves: &[&str]) -> Option<Value> {
    let mut achado = None;
    for chave in chaves {
        if let Some(valor) = args.remove(*chave) {
            if achado.is_none() && !valor.is_null() {
                achado = Some(valor);
            }
        }
    }
    achado
}

/// Extensão (minúscula, sem ponto) do caminho.
fn extensao(caminho: &str) -> String {
    let nome = caminho.rsplit(['/', '\\']).next().unwrap_or(caminho);
    match nome.rsplit_once('.') {
        Some((_, ext)) => ext.to_ascii_lowercase(),
        None => String::new(),
    }
}

/// Argumentos do `tools_describe` a partir de `tool` (id ou lista de ids).
fn args_descrever(tool: Value) -> Value {
    match tool {
        Value::Array(ids) => json!({"ids": ids, "full": true}),
        outro => json!({"id": outro, "full": true}),
    }
}

/// `search` com `tools: true` vira `tools_find`.
fn args_busca_tools(mut args: Map<String, Value>) -> Value {
    let mut saida = Map::new();
    if let Some(termos) = tirar(&mut args, &["terms", "termos", "q"]) {
        let q = match termos {
            Value::Array(itens) => itens
                .iter()
                .filter_map(|i| i.as_str().map(str::to_string))
                .collect::<Vec<_>>()
                .join(" "),
            Value::String(s) => s,
            outro => outro.to_string(),
        };
        saida.insert("q".into(), Value::String(q));
    }
    for (destino, origens) in [
        ("categoria", &["category", "categoria"][..]),
        ("modulo", &["module", "modulo"][..]),
        ("efeito", &["effect", "efeito"][..]),
        ("kind", &["kind"][..]),
        ("tag", &["tag"][..]),
        ("limit", &["limit", "limite"][..]),
    ] {
        if let Some(valor) = tirar(&mut args, origens) {
            saida.insert(destino.into(), valor);
        }
    }
    Value::Object(saida)
}

/// Converte uma chamada feita com os nomes expostos (inglês) para a tool interna do catálogo.
/// Devolve o nome interno e os argumentos com as chaves em português. Nomes e chaves antigos
/// passam sem mudança; argumentos que não são objeto também.
pub fn traduzir(nome: &str, args: Value) -> (String, Value) {
    let args = match args {
        Value::String(texto) => match serde_json::from_str::<Value>(&texto) {
            Ok(Value::Object(mapa)) => Value::Object(mapa),
            _ => return (nome.to_string(), Value::String(texto)),
        },
        outro => outro,
    };
    let mut mapa = match args {
        Value::Object(mapa) => mapa,
        Value::Null if EXPOSTAS.contains(&nome) => Map::new(),
        outro => return (nome.to_string(), outro),
    };
    match nome {
        "search" => {
            if let Some(tool) = tirar(&mut mapa, &["tool", "tool_id", "tool_ids"]) {
                return ("tools_describe".into(), args_descrever(tool));
            }
            let modo_tools = ligado(&mapa, "tools");
            let modo_tags = ligado(&mapa, "tags");
            let modo_recentes = ligado(&mapa, "recent");
            for chave in ["tools", "tags", "recent"] {
                mapa.remove(chave);
            }
            if modo_tools {
                return ("tools_find".into(), args_busca_tools(mapa));
            }
            if modo_tags {
                renomear(&mut mapa, PARAMS_TAGS);
                return ("list_tags".into(), Value::Object(mapa));
            }
            if modo_recentes {
                renomear(&mut mapa, PARAMS_RECENTES);
                return ("recent_notes".into(), Value::Object(mapa));
            }
            renomear(&mut mapa, PARAMS_SEARCH);
            ("search".into(), Value::Object(mapa))
        }
        "find" => {
            let lista = tirar(&mut mapa, &["list"]).filter(|l| *l != Value::Bool(false));
            let Some(lista) = lista else {
                renomear(&mut mapa, PARAMS_FIND);
                return ("find".into(), Value::Object(mapa));
            };
            // Valor desconhecido segue cru para o list_files responder o erro de "tipo".
            let tipo = match lista.as_str().map(str::to_ascii_lowercase) {
                Some(t) if t == "folders" || t == "pastas" => "pastas".to_string(),
                Some(t) if t == "both" || t == "ambos" => "ambos".to_string(),
                Some(t) if t == "files" || t == "arquivos" || t == "true" || t.is_empty() => {
                    "arquivos".to_string()
                }
                Some(t) => t,
                None => "arquivos".to_string(),
            };
            if let Some(ext) = tirar(&mut mapa, &["ext", "extensoes"]) {
                let texto = match ext {
                    Value::Array(itens) => itens
                        .first()
                        .and_then(Value::as_str)
                        .unwrap_or("*")
                        .to_string(),
                    Value::String(s) => s,
                    outro => outro.to_string(),
                };
                mapa.entry("extensao").or_insert(Value::String(texto));
            }
            renomear(&mut mapa, PARAMS_LISTAGEM);
            mapa.insert("tipo".into(), json!(tipo));
            ("list_files".into(), Value::Object(mapa))
        }
        "get_section" => {
            if let Some(tool) = tirar(&mut mapa, &["tool", "tool_id", "tool_ids"]) {
                return ("tools_describe".into(), args_descrever(tool));
            }
            let arquivo = ["file", "arquivo", "nota"]
                .iter()
                .find_map(|c| mapa.get(*c).and_then(Value::as_str))
                .map(extensao)
                .unwrap_or_default();
            let pede_tabela = ["sheet", "columns", "format", "aba", "colunas", "formato"]
                .iter()
                .any(|c| mapa.contains_key(*c));
            let planilha = EXTENSOES_PLANILHA.contains(&arquivo.as_str())
                || (pede_tabela && EXTENSOES_TABULARES.contains(&arquivo.as_str()));
            if planilha {
                if !mapa.contains_key("sheet") && !mapa.contains_key("aba") {
                    if let Some(secao) = tirar(&mut mapa, &["section", "secao"]) {
                        mapa.insert("aba".into(), secao);
                    }
                }
                if !mapa.contains_key("file") && !mapa.contains_key("arquivo") {
                    if let Some(nota) = mapa.remove("nota") {
                        mapa.insert("arquivo".into(), nota);
                    }
                }
                renomear(&mut mapa, PARAMS_TABELA);
                for chave in ["compact", "compacto"] {
                    mapa.remove(chave);
                }
                return ("read_table".into(), Value::Object(mapa));
            }
            renomear(&mut mapa, PARAMS_SECAO);
            if let Some(Value::Array(itens)) = mapa.get_mut("pedidos") {
                for item in itens.iter_mut() {
                    if let Value::Object(pedido) = item {
                        renomear(pedido, PARAMS_SECAO);
                    }
                }
            }
            ("get_section".into(), Value::Object(mapa))
        }
        outro => (outro.to_string(), Value::Object(mapa)),
    }
}

/// Texto da propriedade de um schema exposto.
fn prop(tipo: Value, descricao: &str) -> Value {
    json!({"type": tipo, "description": descricao})
}

/// Propriedade `scope` exposta em search, find e get_section (AIE-9).
fn prop_scope() -> Value {
    json!({
        "type": "string",
        "enum": ["vault", "indexed", "all"],
        "description": "Where to look without an absolute folder: vault (default), indexed (folders indexed in the app settings) or all"
    })
}

fn schema_search() -> Value {
    let lista = json!(["array", "string"]);
    json!({
        "type": "object",
        "properties": {
            "terms": {"type": lista.clone(), "items": {"type": "string"}, "description": "Keywords (content) or words to match tools (tools=true)"},
            "folder": prop(json!("string"), "Folder: vault-relative or absolute path"),
            "tag": prop(json!("string"), "Tag filter; with tags=true, tag prefix"),
            "title": prop(json!("string"), "Filter by note title"),
            "prop": {"type": lista.clone(), "items": {"type": "string"}, "description": "Frontmatter filter 'key=value' (all must match)"},
            "children": prop(json!("string"), "Parent note: list its children (up:)"),
            "tree": prop(json!("string"), "Root note: list descendants (up:) to depth"),
            "depth": prop(json!("integer"), "Levels for tree (default 10)"),
            "backlinks": prop(json!("string"), "List notes that link to this note"),
            "note": prop(json!("string"), "Note to inspect (metadata)"),
            "ext": {"type": lista, "items": {"type": "string"}, "description": "Extensions without dot; '*' = all file types"},
            "limit": prop(json!("integer"), "Max results (default 10)"),
            "offset": prop(json!("integer"), "Results to skip (paging)"),
            "compact": prop(json!("boolean"), "Compact path:line:snippet lines (default true)"),
            "detail": prop(json!("boolean"), "Long results: tags, up, scores, dates"),
            "read": prop(json!("boolean"), "Also return the matched section text"),
            "section": prop(json!("boolean"), "Include heading and snippet (default true)"),
            "exact": prop(json!("boolean"), "Whole words only, no synonyms"),
            "synonyms": prop(json!("boolean"), "Expand terms with synonyms"),
            "recursive": prop(json!("boolean"), "Include subfolders (default true)"),
            "hidden": prop(json!("boolean"), "Include hidden and build folders"),
            "invalidated": prop(json!("boolean"), "Include lines marked [INVALIDADO]"),
            "tools": prop(json!("boolean"), "Search the tool catalog (terms, category, module, kind, effect, tag, limit)"),
            "tool": {"type": json!(["array", "string"]), "items": {"type": "string"}, "description": "Tool id(s): return the full schema"},
            "category": prop(json!("string"), "tools=true: category"),
            "module": prop(json!("string"), "tools=true: module id"),
            "kind": {"type": "string", "enum": ["tool", "script", "template", "api"], "description": "tools=true: kind"},
            "effect": {"type": "string", "enum": ["leitura", "cofre", "externo"], "description": "tools=true: effect"},
            "tags": prop(json!("boolean"), "List vault tags with note counts"),
            "recent": prop(json!("boolean"), "List recently modified notes (folder, tag, limit)"),
            "scope": prop_scope()
        }
    })
}

fn schema_find() -> Value {
    json!({
        "type": "object",
        "properties": {
            "query": prop(json!("string"), "Name or path pattern; with list, name filter"),
            "folder": prop(json!("string"), "Base folder: vault-relative or absolute path"),
            "scope": prop_scope(),
            "tag": prop(json!("string"), "Tag filter"),
            "ext": {"type": ["array", "string"], "items": {"type": "string"}, "description": "Extensions without dot; '*' = all file types"},
            "limit": prop(json!("integer"), "Max results (default 10; list: 50)"),
            "offset": prop(json!("integer"), "Results to skip (paging)"),
            "compact": prop(json!("boolean"), "Compact lines (default true)"),
            "detail": prop(json!("boolean"), "Long results: tags, up, scores, dates"),
            "hidden": prop(json!("boolean"), "Include hidden and build folders"),
            "list": {"type": "string", "enum": ["files", "folders", "both"], "description": "List a folder's files, folders (with counts) or both"},
            "recursive": prop(json!("boolean"), "list: include subfolders")
        }
    })
}

fn schema_get_section() -> Value {
    let item = json!({
        "type": "object",
        "properties": {
            "file": {"type": "string"},
            "section": {"type": "string"},
            "line_start": {"type": "integer"},
            "line_end": {"type": "integer"},
            "page_start": {"type": "integer"},
            "page_end": {"type": "integer"}
        }
    });
    json!({
        "type": "object",
        "properties": {
            "file": prop(json!("string"), "Vault-relative or absolute path; with scope, a path or name inside the indexed folders"),
            "folder": prop(json!("string"), "Absolute base folder for a relative file"),
            "scope": prop_scope(),
            "section": prop(json!("string"), "Heading, symbol or title; omit to list headings"),
            "line_start": prop(json!("integer"), "First line (1-based)"),
            "line_end": prop(json!("integer"), "Last line (inclusive)"),
            "page_start": prop(json!("integer"), "First page (PDF, DOCX)"),
            "page_end": prop(json!("integer"), "Last page (inclusive)"),
            "compact": prop(json!("boolean"), "Short header and raw text (default true)"),
            "batch": {"type": "array", "maxItems": 10, "items": item, "description": "Up to 10 reads in one call"},
            "sheet": prop(json!("string"), "Spreadsheet sheet (xlsx)"),
            "columns": {"type": ["array", "string"], "items": {"type": "string"}, "description": "Spreadsheet columns: letters or header names"},
            "format": {"type": "string", "enum": ["markdown", "json", "csv"], "description": "Spreadsheet output format"},
            "tool": {"type": ["array", "string"], "items": {"type": "string"}, "description": "Tool id(s): return the full schema"}
        }
    })
}

fn schema_tools_run() -> Value {
    json!({
        "type": "object",
        "properties": {
            "id": prop(json!("string"), "Tool id (find it with search tools=true)"),
            "args": {"type": "object", "description": "Tool arguments"},
            "calls": {"type": "array", "maxItems": 10, "items": {"type": "object", "properties": {"id": {"type": "string"}, "args": {"type": "object"}}, "required": ["id"]}, "description": "Up to 10 calls in one request"}
        }
    })
}

/// Definição (nome, descrição, schema) de uma tool exposta pelo app, se for uma delas.
pub fn definicao_exposta(nome: &str) -> Option<(&'static str, &'static str, Value)> {
    match nome {
        "search" => Some((
            "search",
            "Search inside notes and files of the vault or any PC folder (md, code, docx, pdf, xlsx, csv). Use instead of Grep/rg. Also: tools=true searches the tool catalog, tool=<id> returns a tool schema, tags=true lists tags, recent=true lists recent notes.",
            schema_search(),
        )),
        "find" => Some((
            "find",
            "Find files and notes by name or path in the vault or any PC folder. Use instead of Glob/ls/find. list=files|folders|both lists a folder.",
            schema_find(),
        )),
        "get_section" => Some((
            "get_section",
            "Read only the part you need of a file: a section, symbol, line or page range, or the headings list (md, code, txt, docx, pdf). Spreadsheets (xlsx, csv, tsv): sheet, columns, format. tool=<id> returns a tool schema. Use instead of Read/cat.",
            schema_get_section(),
        )),
        "tools_run" => Some((
            "tools_run",
            "Run an indexed tool by id, or up to 10 with calls. Find ids with search tools=true.",
            schema_tools_run(),
        )),
        _ => None,
    }
}

/// Entrada do `tools/list` de uma tool exposta.
fn entrada(nome: &str) -> Option<Value> {
    definicao_exposta(nome).map(|(nome, descricao, schema)| {
        json!({"name": nome, "description": descricao, "inputSchema": schema})
    })
}

/// AIE-222: descrição curta e schema, em inglês, com que `code_search`, `code_node` e `code_path`
/// aparecem no `tools/list`. Cada tool exposta custa contexto em toda sessão, e a descrição longa
/// do catálogo (em português, com todos os avisos) tem de 1.000 a 2.800 caracteres; aqui vai só quando
/// usar, o que devolve e o aviso de que a lista é de candidatos. Os nomes dos parâmetros são os do
/// catálogo (o teste de contrato em `crates/codigo/tests/tools.rs` confere), só os textos mudam.
pub fn definicao_exposta_codigo(id: &str) -> Option<(&'static str, Value)> {
    match id {
        "code_search" => Some((
            "Find the files to change BEFORE opening any file to implement or alter something. Pass the request in natural language (the ticket text) and `terms`: up to 12 likely names and identifiers of the code, in English and Portuguese (e.g. `capacity`, `groupBy`). Returns candidate files to edit (the first 8 are the most likely, each with the reason, up to 3 line ranges and a confidence), doubtful ones, test files, files to read as reference (neighbors in the code graph) and pointers to the Speckit docs. Ranked text search over the CURRENT code, so it works without a graph or with an old one. The list is CANDIDATES and never complete: read only the indicated line ranges (get_section) and run `code_impact` on each file before editing it; search further only for what the request mentions and no candidate covers. Warnings in the answer say what is missing (no_terms, no_graph, stale_graph, truncated...).",
            json!({
                "type": "object",
                "properties": {
                    "request": {"type": "string", "description": "The request in natural language (the ticket or task text)."},
                    "terms": {"type": "array", "items": {"type": "string"}, "description": "Likely names and identifiers, in English and Portuguese (`capacity`, `groupBy`). Up to 12; without them the search uses only the request and is less accurate."},
                    "path": {"type": "string", "description": "Repository: any folder or file inside it, the project name or the .graphify path (optional when only one repository is known; works without a graph)."},
                    "folder": {"type": "string", "description": "Limits the search to a subfolder of the repository (e.g. `ui/src/screens`)."},
                    "extensions": {"type": "array", "items": {"type": "string"}, "description": "Limits to file types (e.g. `.tsx`, `.rs`). Indexed: .rs .ts .tsx .js .jsx .css .py .html."},
                    "limit": {"type": "integer", "minimum": 1, "description": "Size of the edit group (default 12, maximum 30)."}
                },
                "required": ["request"]
            }),
        )),
        "code_node" => Some((
            "Details of one symbol, file or node of the code graph: file and line, kind, community, degree and its incoming and outgoing edges (relation, confidence and `file:line` of the use). Use it to understand what a symbol depends on and what depends on it. `target` is a symbol name, `file::Symbol`, a node id or a file path; a name that exists in more than one file is refused with the rivals listed. Noise (external libraries, references without a file, `.specify/`) is left out unless `include_noise`. For what breaks if it changes use `code_impact`; for how two points connect use `code_path`. The graph only locates: read the real file.",
            json!({
                "type": "object",
                "properties": {
                    "target": {"type": "string", "description": "Symbol, `file::Symbol`, node id or file path (relative to the repository root or absolute)."},
                    "path": {"type": "string", "description": "Repository: any folder or file inside it, the project name or the .graphify path (optional when only one repository is known)."},
                    "relation": {"type": "string", "description": "Keeps the edges whose relation contains this text (e.g. `calls`, `import`), case-insensitive."},
                    "limit": {"type": "integer", "minimum": 1, "description": "Maximum edges listed per direction, incoming and outgoing (default 40)."},
                    "include_noise": {"type": "boolean", "description": "Includes external libraries, references without a file and .specify/ (default false)."}
                },
                "required": ["target"]
            }),
        )),
        "code_path" => Some((
            "Shortest path between two symbols or files of the code graph, hop by hop, with the relation and the confidence of each hop (at most 8 hops; follows the direction the edges were recorded in, `undirected: true` ignores it). Use it to learn HOW two points of the code connect (screen to command, module to module). `from` and `to` accept what `code_node` accepts as `target`; an ambiguous name is refused with the rivals listed. No path is not an error. Noise (external libraries, references without a file, `.specify/`) is not used as a stepping stone unless `include_noise`.",
            json!({
                "type": "object",
                "properties": {
                    "from": {"type": "string", "description": "Start: symbol, `file::Symbol`, node id or file path."},
                    "to": {"type": "string", "description": "End: symbol, `file::Symbol`, node id or file path."},
                    "path": {"type": "string", "description": "Repository: any folder or file inside it, the project name or the .graphify path (optional when only one repository is known)."},
                    "undirected": {"type": "boolean", "description": "Ignores the edge direction (default false: follows who calls whom)."},
                    "include_noise": {"type": "boolean", "description": "Allows passing through external libraries, references without a file and .specify/ (default false)."}
                },
                "required": ["from", "to"]
            }),
        )),
        _ => None,
    }
}

/// Entrada do `tools/list` de uma tool do catálogo (descrição completa, ou o resumo se faltar, e
/// o schema do catálogo). AIE-222: `code_search`, `code_node` e `code_path` usam a versão curta em
/// inglês de `definicao_exposta_codigo`.
pub fn entrada_do_catalogo(tool: &ToolCatalogo) -> Value {
    if let Some((descricao, schema)) = definicao_exposta_codigo(&tool.id) {
        return json!({"name": tool.id, "description": descricao, "inputSchema": schema});
    }
    let descricao = if tool.descricao.trim().is_empty() {
        &tool.resumo
    } else {
        &tool.descricao
    };
    json!({
        "name": tool.id,
        "description": descricao,
        "inputSchema": tool.schema.clone().unwrap_or_else(|| json!({"type": "object"})),
    })
}

/// Monta o `tools/list` exposto a partir da lista da fonte (plugin ou catálogo): as quatro tools
/// do app primeiro, depois as outras da fonte, sem os aliases ocultos.
pub fn lista_exposta(fonte: &Value) -> Value {
    lista_exposta_com(fonte, &[])
}

/// Igual a `lista_exposta`, mas acrescenta no fim as tools de `padrao` (AIE-54: as do catálogo em
/// `EXPOSTAS_PADRAO`) que a fonte ainda não lista, com a descrição e o schema do catálogo.
pub fn lista_exposta_com(fonte: &Value, padrao: &[ToolCatalogo]) -> Value {
    let mut tools: Vec<Value> = EXPOSTAS.iter().filter_map(|n| entrada(n)).collect();
    let outras = fonte
        .get("tools")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .filter(|t| {
            let nome = t.get("name").and_then(Value::as_str).unwrap_or_default();
            !EXPOSTAS.contains(&nome) && !ALIASES_OCULTOS.contains(&nome)
        })
        .cloned();
    tools.extend(outras);
    for tool in padrao {
        let ja_listada = tools
            .iter()
            .any(|t| t.get("name").and_then(Value::as_str) == Some(tool.id.as_str()));
        if !ja_listada && !EXPOSTAS.contains(&tool.id.as_str()) {
            tools.push(entrada_do_catalogo(tool));
        }
    }
    let mut saida = match fonte {
        Value::Object(mapa) => mapa.clone(),
        _ => Map::new(),
    };
    saida.insert("tools".into(), Value::Array(tools));
    Value::Object(saida)
}

/// Ids expostos no `tools/list` a partir dos ids das tools fixas do catálogo.
pub fn ids_expostos<'a>(fixas: impl IntoIterator<Item = &'a str>) -> Vec<String> {
    let mut ids: Vec<String> = EXPOSTAS.iter().map(|n| n.to_string()).collect();
    for id in fixas {
        if !EXPOSTAS.contains(&id) && !ALIASES_OCULTOS.contains(&id) && !ids.iter().any(|i| i == id)
        {
            ids.push(id.to_string());
        }
    }
    ids
}

#[cfg(test)]
mod testes {
    use super::*;

    fn t(nome: &str, args: Value) -> (String, Value) {
        traduzir(nome, args)
    }

    #[test]
    fn search_traduz_parametros_em_ingles() {
        let (nome, args) = t(
            "search",
            json!({"terms": ["a"], "folder": "X", "limit": 3, "compact": false, "hidden": true, "ext": "ts"}),
        );
        assert_eq!(nome, "search");
        assert_eq!(
            args,
            json!({"termos": ["a"], "pasta": "X", "limite": 3, "compacto": false, "incluir_ocultas": true, "extensoes": "ts"})
        );
    }

    #[test]
    fn scope_e_folder_viram_escopo_e_pasta() {
        let (_, args) = t("search", json!({"terms": ["x"], "scope": "indexed"}));
        assert_eq!(args, json!({"termos": ["x"], "escopo": "indexed"}));
        let (_, args) = t("find", json!({"query": "x", "scope": "all"}));
        assert_eq!(args, json!({"query": "x", "escopo": "all"}));
        let (nome, args) = t(
            "get_section",
            json!({"file": "main.rs", "folder": "C:/p", "scope": "indexed"}),
        );
        assert_eq!(nome, "get_section");
        assert_eq!(
            args,
            json!({"arquivo": "main.rs", "pasta": "C:/p", "escopo": "indexed"})
        );
        let (_, args) = t(
            "get_section",
            json!({"batch": [{"file": "a.rs", "scope": "indexed"}]}),
        );
        assert_eq!(
            args,
            json!({"pedidos": [{"arquivo": "a.rs", "escopo": "indexed"}]})
        );
    }

    #[test]
    fn search_aceita_parametros_antigos_e_o_antigo_vence() {
        let (nome, args) = t("search", json!({"termos": "x", "terms": "y", "pasta": "P"}));
        assert_eq!(nome, "search");
        assert_eq!(args, json!({"termos": "x", "pasta": "P"}));
    }

    #[test]
    fn search_modo_tools_vira_tools_find() {
        let (nome, args) = t(
            "search",
            json!({"tools": true, "terms": ["kanban", "board"], "category": "c", "module": "m", "effect": "leitura", "kind": "tool", "tag": "g", "limit": 5}),
        );
        assert_eq!(nome, "tools_find");
        assert_eq!(
            args,
            json!({"q": "kanban board", "categoria": "c", "modulo": "m", "efeito": "leitura", "kind": "tool", "tag": "g", "limit": 5})
        );
        let (_, args) = t(
            "search",
            json!({"tools": "true", "termos": "x", "limite": 2}),
        );
        assert_eq!(args, json!({"q": "x", "limit": 2}));
    }

    #[test]
    fn search_e_get_section_com_tool_viram_tools_describe() {
        assert_eq!(
            t("search", json!({"tool": "git_status"})),
            (
                "tools_describe".into(),
                json!({"id": "git_status", "full": true})
            )
        );
        assert_eq!(
            t("get_section", json!({"tool": ["a", "b"]})),
            (
                "tools_describe".into(),
                json!({"ids": ["a", "b"], "full": true})
            )
        );
    }

    #[test]
    fn search_tags_e_recent() {
        assert_eq!(
            t("search", json!({"tags": true, "tag": "jira", "limit": 0})),
            ("list_tags".into(), json!({"prefixo": "jira", "limite": 0}))
        );
        assert_eq!(
            t(
                "search",
                json!({"recent": true, "folder": "P", "tag": "dev", "limit": 4})
            ),
            (
                "recent_notes".into(),
                json!({"pasta": "P", "tag": "dev", "limite": 4})
            )
        );
        // Modo desligado não vaza para a tool.
        assert_eq!(
            t(
                "search",
                json!({"tools": false, "tags": false, "terms": "a"})
            ),
            ("search".into(), json!({"termos": "a"}))
        );
    }

    #[test]
    fn find_por_nome_e_listagem() {
        assert_eq!(
            t(
                "find",
                json!({"query": "x", "folder": "P", "limit": 2, "detail": true})
            ),
            (
                "find".into(),
                json!({"query": "x", "pasta": "P", "limite": 2, "detalhe": true})
            )
        );
        assert_eq!(
            t(
                "find",
                json!({"list": "folders", "folder": "P", "recursive": true})
            ),
            (
                "list_files".into(),
                json!({"pasta": "P", "recursivo": true, "tipo": "pastas"})
            )
        );
        assert_eq!(
            t(
                "find",
                json!({"list": "files", "ext": ["png"], "query": "img", "limit": 5})
            ),
            (
                "list_files".into(),
                json!({"extensao": "png", "filtro": "img", "limite": 5, "tipo": "arquivos"})
            )
        );
        assert_eq!(t("find", json!({"list": "both"})).1["tipo"], json!("ambos"));
    }

    #[test]
    fn get_section_le_texto_e_planilha() {
        assert_eq!(
            t(
                "get_section",
                json!({"file": "a.md", "section": "S", "line_start": 1, "line_end": 2, "page_start": 1, "page_end": 3, "compact": false})
            ),
            (
                "get_section".into(),
                json!({"arquivo": "a.md", "secao": "S", "linha_inicio": 1, "linha_fim": 2, "pagina_inicio": 1, "pagina_fim": 3, "compacto": false})
            )
        );
        assert_eq!(
            t(
                "get_section",
                json!({"batch": [{"file": "a.md", "section": "S"}]})
            ),
            (
                "get_section".into(),
                json!({"pedidos": [{"arquivo": "a.md", "secao": "S"}]})
            )
        );
        assert_eq!(
            t(
                "get_section",
                json!({"file": "d/p.XLSX", "sheet": "A", "columns": ["A"], "line_start": 2, "line_end": 9, "format": "json", "compact": true})
            ),
            (
                "read_table".into(),
                json!({"arquivo": "d/p.XLSX", "aba": "A", "colunas": ["A"], "linha_inicio": 2, "linha_fim": 9, "formato": "json"})
            )
        );
        // xlsx com section: a seção é a aba.
        assert_eq!(
            t("get_section", json!({"file": "p.xlsx", "section": "Plan1"})),
            (
                "read_table".into(),
                json!({"arquivo": "p.xlsx", "aba": "Plan1"})
            )
        );
        // CSV sem opções de tabela continua no get_section; com format vai ao read_table.
        assert_eq!(t("get_section", json!({"file": "t.csv"})).0, "get_section");
        assert_eq!(
            t("get_section", json!({"file": "t.csv", "format": "csv"})).0,
            "read_table"
        );
        assert_eq!(
            t("get_section", json!({"arquivo": "t.tsv", "colunas": "A"})).0,
            "read_table"
        );
    }

    #[test]
    fn aliases_e_outras_tools_passam_sem_mudanca() {
        for nome in ALIASES_OCULTOS {
            let args = json!({"pasta": "x", "limit": 1});
            assert_eq!(t(nome, args.clone()), (nome.to_string(), args));
        }
        assert_eq!(
            t("kanban_get_ticket", json!({"folder": 1})),
            ("kanban_get_ticket".into(), json!({"folder": 1}))
        );
        assert_eq!(t("search", Value::Null), ("search".into(), json!({})));
        assert_eq!(
            t("search", json!("{\"terms\":\"a\"}")),
            ("search".into(), json!({"termos": "a"}))
        );
        assert_eq!(
            t("search", json!("nao-json")),
            ("search".into(), json!("nao-json"))
        );
    }

    #[test]
    fn lista_exposta_tira_aliases_e_poe_as_do_app_primeiro() {
        let fonte = json!({"tools": [
            {"name": "search", "inputSchema": {"type": "object", "properties": {"termos": {}}}},
            {"name": "read_table"}, {"name": "tools_find"}, {"name": "tools_describe"},
            {"name": "list_files"}, {"name": "list_folders"}, {"name": "list_tags"}, {"name": "recent_notes"},
            {"name": "telegram_send_message"}
        ], "nextCursor": null});
        let lista = lista_exposta(&fonte);
        let nomes: Vec<&str> = lista["tools"]
            .as_array()
            .unwrap()
            .iter()
            .map(|t| t["name"].as_str().unwrap())
            .collect();
        assert_eq!(
            nomes,
            [
                "search",
                "find",
                "get_section",
                "tools_run",
                "telegram_send_message"
            ]
        );
        assert!(lista["tools"][0]["inputSchema"]["properties"]["terms"].is_object());
        assert!(lista.get("nextCursor").is_some());
    }

    #[test]
    fn schemas_expostos_so_tem_nomes_em_ingles() {
        let portugueses = [
            "termos",
            "pasta",
            "limite",
            "compacto",
            "secao",
            "arquivo",
            "linha_inicio",
            "linha_fim",
            "pagina_inicio",
            "pagina_fim",
            "detalhe",
            "extensoes",
            "incluir_ocultas",
            "aba",
            "colunas",
            "formato",
            "pedidos",
            "categoria",
            "modulo",
            "efeito",
        ];
        for nome in EXPOSTAS {
            let (_, _, schema) = definicao_exposta(nome).unwrap();
            for chave in schema["properties"].as_object().unwrap().keys() {
                assert!(!portugueses.contains(&chave.as_str()), "{nome}.{chave}");
                assert!(chave.is_ascii(), "{nome}.{chave}");
            }
        }
    }

    #[test]
    fn todo_parametro_exposto_e_traduzido_ou_e_igual_no_catalogo() {
        // Chaves que valem igual nos dois lados ou são tratadas por modo.
        let iguais = [
            "tag",
            "prop",
            "backlinks",
            "offset",
            "query",
            "tools",
            "tool",
            "category",
            "module",
            "kind",
            "effect",
            "tags",
            "recent",
            "list",
            "sheet",
            "columns",
            "format",
            "id",
            "args",
            "calls",
        ];
        let mapas: [&[(&str, &str)]; 3] = [PARAMS_SEARCH, PARAMS_FIND, PARAMS_SECAO];
        for (indice, nome) in ["search", "find", "get_section"].iter().enumerate() {
            let (_, _, schema) = definicao_exposta(nome).unwrap();
            for chave in schema["properties"].as_object().unwrap().keys() {
                let traduzida = mapas[indice].iter().any(|(en, _)| en == chave);
                let recursiva = *nome == "find" && chave == "recursive";
                assert!(
                    traduzida || iguais.contains(&chave.as_str()) || recursiva,
                    "{nome}.{chave} sem tradução"
                );
            }
        }
    }

    #[test]
    fn toda_chamada_unificada_cai_na_categoria_busca() {
        use crate::porteiro::{classificar_tool_mcp, CategoriaToolMcp};
        let chamadas = [
            ("search", json!({"tools": true})),
            ("search", json!({"tool": "x"})),
            ("search", json!({"tags": true})),
            ("search", json!({"recent": true})),
            ("find", json!({"list": "files"})),
            ("get_section", json!({"file": "a.xlsx"})),
            ("get_section", json!({"file": "a.md"})),
        ];
        for (nome, args) in chamadas {
            let (interno, _) = traduzir(nome, args);
            assert_eq!(
                classificar_tool_mcp(&interno, None),
                CategoriaToolMcp::Busca,
                "{interno}"
            );
        }
        for alias in ALIASES_OCULTOS {
            assert_eq!(classificar_tool_mcp(alias, None), CategoriaToolMcp::Busca);
        }
    }

    fn tool_do_catalogo(id: &str, descricao: &str, schema: Option<Value>) -> ToolCatalogo {
        ToolCatalogo {
            id: id.to_string(),
            modulo: "ai-kanban".to_string(),
            titulo: None,
            resumo: format!("Resumo de {id}"),
            descricao: descricao.to_string(),
            categoria: "kanban".to_string(),
            efeito: "leitura".to_string(),
            exposicao: "indice".to_string(),
            kind: "tool".to_string(),
            schema,
            substituta: None,
        }
    }

    #[test]
    fn lista_exposta_com_acrescenta_as_do_padrao_depois_das_da_fonte() {
        let fonte = json!({"tools": [
            {"name": "app_notificar"},
            {"name": "kanban_get_ticket", "description": "da fonte", "inputSchema": {"type": "object"}}
        ]});
        let padrao = [
            tool_do_catalogo(
                "kanban_get_ticket",
                "do catálogo",
                Some(json!({"type": "object"})),
            ),
            tool_do_catalogo(
                "kanban_get_board",
                "Lê o quadro",
                Some(json!({"type": "object", "properties": {"board_path": {"type": "string"}}})),
            ),
            tool_do_catalogo("kanban_list_boards", "", None),
            tool_do_catalogo("search", "não duplica as do app", None),
        ];
        let lista = lista_exposta_com(&fonte, &padrao);
        let tools = lista["tools"].as_array().unwrap();
        let nomes: Vec<&str> = tools.iter().map(|t| t["name"].as_str().unwrap()).collect();
        assert_eq!(
            nomes,
            [
                "search",
                "find",
                "get_section",
                "tools_run",
                "app_notificar",
                "kanban_get_ticket",
                "kanban_get_board",
                "kanban_list_boards"
            ]
        );
        // A definição da fonte vence quando a tool já estava lá.
        assert_eq!(tools[5]["description"], "da fonte");
        // As acrescentadas trazem descrição e schema do catálogo.
        assert_eq!(tools[6]["description"], "Lê o quadro");
        assert!(tools[6]["inputSchema"]["properties"]["board_path"].is_object());
        // Sem descrição vale o resumo; sem schema vale um objeto vazio.
        assert_eq!(tools[7]["description"], "Resumo de kanban_list_boards");
        assert_eq!(tools[7]["inputSchema"], json!({"type": "object"}));
    }

    #[test]
    fn padrao_expoe_as_tools_de_codigo_do_aie_222() {
        for id in ["code_search", "code_node", "code_path"] {
            assert!(EXPOSTAS_PADRAO.contains(&id), "{id} fora do padrão");
            assert!(definicao_exposta_codigo(id).is_some(), "{id} sem definição");
        }
        // As outras tools `code_*` seguem indexadas, só pelo `tools_run`.
        for id in ["code_impact", "code_graph_status", "code_graph_update"] {
            assert!(
                !EXPOSTAS_PADRAO.contains(&id),
                "{id} não devia estar exposta"
            );
            assert!(definicao_exposta_codigo(id).is_none());
        }
        // `tools_run` continua aceitando os nomes: a tradução não mexe neles.
        for id in ["code_search", "code_node", "code_path"] {
            let args =
                json!({"request": "x", "terms": ["a"], "target": "t", "from": "a", "to": "b"});
            assert_eq!(traduzir(id, args.clone()), (id.to_string(), args));
        }
    }

    #[test]
    fn tools_de_codigo_saem_no_tools_list_com_descricao_curta_em_ingles() {
        let longa = "Descrição longa em português ".repeat(200);
        let padrao: Vec<ToolCatalogo> = ["code_search", "code_node", "code_path"]
            .iter()
            .map(|id| {
                let mut t = tool_do_catalogo(
                    id,
                    "resumo",
                    Some(json!({"type": "object", "properties": {"x": {"type": "string"}}})),
                );
                t.descricao = longa.clone();
                t
            })
            .collect();
        let lista = lista_exposta_com(&json!({"tools": []}), &padrao);
        let tools = lista["tools"].as_array().unwrap();
        assert_eq!(tools.len(), 7);
        for tool in &tools[4..] {
            let nome = tool["name"].as_str().unwrap();
            let descricao = tool["description"].as_str().unwrap();
            assert!(descricao.is_ascii(), "{nome}: descrição não está em inglês");
            assert!(
                descricao.len() < 1_600,
                "{nome}: descrição com {} caracteres",
                descricao.len()
            );
            assert!(
                !descricao.contains("Descrição longa"),
                "{nome}: usou a do catálogo"
            );
            let schema = &tool["inputSchema"];
            assert_eq!(schema["type"], "object");
            for (campo, definicao) in schema["properties"].as_object().unwrap() {
                let texto = definicao["description"].as_str().unwrap();
                assert!(texto.is_ascii(), "{nome}.{campo} não está em inglês");
            }
            assert!(schema["required"].as_array().is_some_and(|r| !r.is_empty()));
        }
        assert!(tools[4]["description"].as_str().unwrap().contains("BEFORE"));
        assert!(tools[4]["description"]
            .as_str()
            .unwrap()
            .contains("CANDIDATES"));
        assert_eq!(tools[4]["inputSchema"]["required"], json!(["request"]));
        assert_eq!(tools[5]["inputSchema"]["required"], json!(["target"]));
        assert_eq!(tools[6]["inputSchema"]["required"], json!(["from", "to"]));
    }

    #[test]
    fn lista_exposta_e_igual_a_lista_com_padrao_vazio() {
        let fonte = json!({"tools": [{"name": "app_notificar"}], "nextCursor": null});
        assert_eq!(lista_exposta(&fonte), lista_exposta_com(&fonte, &[]));
    }

    #[test]
    fn padrao_nao_repete_nem_inclui_alias_ou_exposta_do_app() {
        let mut vistos = std::collections::BTreeSet::new();
        for id in EXPOSTAS_PADRAO {
            assert!(vistos.insert(id), "{id} repetido");
            assert!(!EXPOSTAS.contains(&id), "{id} já é do app");
            assert!(!ALIASES_OCULTOS.contains(&id), "{id} é alias oculto");
            assert!(
                id.chars()
                    .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '_'),
                "{id} com caracteres estranhos"
            );
        }
    }

    #[test]
    fn padrao_cobre_o_que_foi_pedido_no_aie_54() {
        for id in [
            "kanban_get_board",
            "kanban_get_column",
            "kanban_get_ticket",
            "kanban_update_ticket",
            "kanban_add_comment",
            "kanban_create_ticket",
            "kanban_manage_checklist",
            "kanban_link_log",
            "jira_get_issue",
            "jira_add_comment",
            "jira_transition_issue",
            "propor_edicao_nota",
            "sticky_create",
            "focus_task_create",
            "create_note_from_template",
            "fill_document",
            "create_email_draft",
        ] {
            assert!(EXPOSTAS_PADRAO.contains(&id), "{id} fora do padrão");
        }
    }

    #[test]
    fn ids_expostos_sem_aliases_e_sem_repetir() {
        assert_eq!(
            ids_expostos(["search", "read_table", "app_notificar"]),
            [
                "search",
                "find",
                "get_section",
                "tools_run",
                "app_notificar"
            ]
        );
    }
}
