use std::collections::BTreeMap;
use std::fs;
use std::path::Path;
use std::time::Duration;

use ai_ecosystem_vault::catalogo_api::CatalogoApi;
use ai_ecosystem_vault::instancias::resolver_escolha;
use ai_ecosystem_vault::modelo_requisicao::{extrair_bloco_http, resolver, ModeloRequisicao};
use rusqlite::{Connection, OpenFlags};
use serde_json::{json, Map, Value};
use tempfile::TempDir;

fn criar_fixture_teste(raiz: &Path) {
    let pasta_db = raiz.join("MCP").join("Teste");
    fs::create_dir_all(&pasta_db).expect("criar pasta MCP/Teste");

    let db_path = pasta_db.join("teste.db");
    let conn = Connection::open(&db_path).expect("criar teste.db");
    conn.execute_batch(
        "
        CREATE TABLE mcp_package (
            id TEXT,
            name TEXT,
            version TEXT,
            app TEXT,
            tag TEXT,
            logo TEXT,
            service_tag TEXT,
            service_param TEXT,
            service_template TEXT,
            group_id TEXT,
            tool_count INTEGER,
            request_count INTEGER,
            updated_at TEXT,
            spec_url TEXT,
            spec_version TEXT,
            spec_fingerprint TEXT,
            synced_at TEXT
        );
        INSERT INTO mcp_package VALUES (
            'teste-pkg', 'Teste', '1.0.0', 'TesteApp', 'mcp/teste', NULL,
            'teste/instance', 'instance', NULL, NULL, 2, 2, '2026-01-01T00:00:00Z',
            NULL, '1.0', NULL, '2026-01-01T00:00:00Z'
        );

        CREATE TABLE requests (
            id TEXT,
            title TEXT,
            method TEXT,
            path TEXT,
            category TEXT,
            writes_data INTEGER,
            doc_url TEXT,
            description TEXT,
            parameters_schema TEXT,
            body_schema TEXT,
            tags TEXT
        );
        INSERT INTO requests VALUES (
            'req_get', 'Get item', 'GET', '/items/{{param:itemId}}', 'Items', 0, NULL,
            '```http\nGET {{service.url}}/items/{{param:itemId}}?fields={{param:fields}}\nAuthorization: {{service.auth_token}}\nAccept: application/json\n```',
            NULL, NULL, '[]'
        );
        INSERT INTO requests VALUES (
            'req_post', 'Create item', 'POST', '/items', 'Items', 1, NULL,
            '```http\nPOST {{service.url}}/items\nAuthorization: {{service.auth_token}}\nContent-Type: application/json\n\n{\"name\": \"{{param:name}}\"}\n```',
            NULL, NULL, '[\"write\"]'
        );

        CREATE TABLE tools (
            id TEXT,
            title TEXT,
            kind TEXT,
            request_id TEXT,
            description TEXT,
            service_tag TEXT,
            service_param TEXT,
            service_exclude_tag TEXT,
            params_schema TEXT,
            tags TEXT
        );
        INSERT INTO tools VALUES (
            'teste_get', 'Get item', 'request', 'req_get', 'Busca um item por id.',
            'teste/instance', 'instance', 'template',
            '{\"itemId\":{\"type\":\"string\",\"required\":true,\"description\":\"Item id\"},\"fields\":{\"type\":\"string\",\"required\":false}}',
            '[\"read\"]'
        );
        INSERT INTO tools VALUES (
            'teste_post', 'Create item', 'request', 'req_post', 'Cria um novo item.',
            'teste/instance', 'instance', 'template',
            '{\"name\":{\"type\":\"string\",\"required\":true}}',
            '[\"write\"]'
        );
        ",
    )
    .expect("popular teste.db");
    drop(conn);

    let pasta_instancias = raiz.join("Instancias");
    fs::create_dir_all(&pasta_instancias).expect("criar pasta Instancias");

    fs::write(
        pasta_instancias.join("Teste - Producao.md"),
        "---\ntags:\n  - teste/instance\nurl: https://api.teste.local\nauth_token: \"{{basic:TESTE_BASIC}}\"\n---\n",
    )
    .expect("gravar nota de instancia");

    fs::write(
        pasta_instancias.join("Teste - Modelo.md"),
        "---\ntags:\n  - teste/instance\n  - template\nurl: https://template.invalid\nauth_token: \"{{basic:TEMPLATE}}\"\n---\n",
    )
    .expect("gravar nota template");
}

#[test]
fn catalogo_fixture_confere_catalogo_e_resolucao_http() {
    let dir = TempDir::new().expect("tempdir");
    criar_fixture_teste(dir.path());

    let catalogo_api = CatalogoApi::carregar(dir.path());
    assert!(
        catalogo_api.avisos.is_empty(),
        "avisos inesperados: {:?}",
        catalogo_api.avisos
    );

    let lista = catalogo_api.para_catalogo();
    let ids: Vec<&str> = lista.iter().map(|t| t.id.as_str()).collect();
    assert_eq!(ids, vec!["teste_get", "teste_post"]);

    let get_cat = lista
        .iter()
        .find(|t| t.id == "teste_get")
        .expect("teste_get no catalogo");
    assert_eq!(get_cat.modulo, "environment-variables");
    assert_eq!(get_cat.kind, "api");
    assert_eq!(get_cat.exposicao, "indice");
    assert_eq!(get_cat.categoria, "Teste");
    assert_eq!(get_cat.efeito, "leitura");

    let post_cat = lista
        .iter()
        .find(|t| t.id == "teste_post")
        .expect("teste_post no catalogo");
    assert_eq!(post_cat.efeito, "externo");
    assert_eq!(post_cat.categoria, "Teste");

    // Confirma enum de `instance` sem a nota template e presença de `max_chars`.
    let schema = get_cat.schema.as_ref().expect("schema em teste_get");
    let props = schema["properties"].as_object().expect("properties");
    assert_eq!(props["instance"]["enum"], json!(["Teste - Producao"]));
    assert_eq!(props["max_chars"]["type"], json!("integer"));

    // Resolução de escolha, bloco http, URL (path codificado + query opcional removida) e cabeçalho Authorization.
    let tool_get = catalogo_api.tools.get("teste_get").expect("tool_get");
    let req_get = catalogo_api
        .requisicoes
        .get(tool_get.request_id.as_deref().expect("request_id"))
        .expect("req_get");
    let instancias = catalogo_api
        .instancias_por_tag
        .get("teste/instance")
        .expect("instancias teste/instance");
    let instancia = resolver_escolha(instancias, "Teste - Producao").expect("instancia escolhida");

    let bloco = extrair_bloco_http(&req_get.descricao).expect("bloco http");
    let modelo = ModeloRequisicao::analisar(&bloco).expect("analisar modelo");

    let mut args = Map::new();
    args.insert("itemId".into(), json!("abc 1/2"));
    let entrada = resolver(&modelo, instancia, &args).expect("resolver requisicao");
    assert_eq!(entrada.url, "https://api.teste.local/items/abc%201%2F2");
    assert!(entrada
        .cabecalhos
        .iter()
        .any(|(k, v)| k == "Authorization" && v == "{{basic:TESTE_BASIC}}"));

    // Argumento contendo {{secret:X}} deve ser recusado.
    let mut args_secret = Map::new();
    args_secret.insert("itemId".into(), json!("{{secret:X}}"));
    let erro =
        resolver(&modelo, instancia, &args_secret).expect_err("recusar placeholder em argumento");
    assert!(erro.contains("secret placeholder"));
}

fn abrir_tools_db_somente_leitura(caminho: &Path) -> rusqlite::Result<Connection> {
    let flags = OpenFlags::SQLITE_OPEN_READ_ONLY | OpenFlags::SQLITE_OPEN_URI;
    match Connection::open_with_flags(caminho, flags) {
        Ok(c) => {
            c.busy_timeout(Duration::from_secs(3))?;
            Ok(c)
        }
        Err(_) => {
            let texto = caminho
                .to_string_lossy()
                .replace('\\', "/")
                .replace('%', "%25")
                .replace('?', "%3f")
                .replace('#', "%23")
                .replace(' ', "%20");
            let uri = format!("file:{texto}?immutable=1");
            let c = Connection::open_with_flags(uri, flags)?;
            c.busy_timeout(Duration::from_secs(3))?;
            Ok(c)
        }
    }
}

struct LinhaPlugin {
    efeito: String,
    categoria: String,
    schema: Option<Value>,
}

#[test]
#[ignore]
fn paridade_catalogo_real() {
    let cofre_real =
        std::env::var("AIE_COFRE_REAL").expect("defina a variável de ambiente AIE_COFRE_REAL");
    let cofre = Path::new(&cofre_real);
    let tools_db = cofre.join(r".obsidian\plugins\ai-ecosystem\tools.db");

    let catalogo_app = CatalogoApi::carregar(cofre);
    let itens_app = catalogo_app.para_catalogo();
    let mapa_app: BTreeMap<String, _> = itens_app.into_iter().map(|t| (t.id.clone(), t)).collect();

    let conn = abrir_tools_db_somente_leitura(&tools_db).expect("abrir tools.db somente leitura");
    let mut stmt = conn
        .prepare("SELECT name, efeito, categoria, input_schema FROM tools WHERE kind = 'api'")
        .expect("preparar consulta tools.db");
    let rows = stmt
        .query_map([], |row| {
            let name: String = row.get(0)?;
            let efeito: String = row.get(1)?;
            let categoria: String = row.get(2)?;
            let schema_txt: Option<String> = row.get(3)?;
            Ok((
                name,
                LinhaPlugin {
                    efeito,
                    categoria,
                    schema: schema_txt.and_then(|s| serde_json::from_str(&s).ok()),
                },
            ))
        })
        .expect("executar consulta");

    let mut mapa_plugin: BTreeMap<String, LinhaPlugin> = BTreeMap::new();
    for row in rows {
        let (name, linha) = row.expect("linha tools.db");
        mapa_plugin.insert(name, linha);
    }

    let ids_so_app = mapa_app
        .keys()
        .filter(|id| !mapa_plugin.contains_key(*id))
        .count();
    let ids_so_plugin = mapa_plugin
        .keys()
        .filter(|id| !mapa_app.contains_key(*id))
        .count();

    let mut efeito_diferente = 0usize;
    let mut categoria_diferente = 0usize;
    let mut schema_diferente = 0usize;
    let mut schema_diferente_fora_service_param = 0usize;

    for (id, app_t) in &mapa_app {
        let Some(plug_t) = mapa_plugin.get(id) else {
            continue;
        };
        if app_t.efeito != plug_t.efeito {
            efeito_diferente += 1;
        }
        if app_t.categoria != plug_t.categoria {
            categoria_diferente += 1;
        }
        if app_t.schema != plug_t.schema {
            schema_diferente += 1;
            let service_param = catalogo_app
                .tools
                .get(id)
                .and_then(|t| t.service_param.as_deref());
            if !diferenca_apenas_service_param(&app_t.schema, &plug_t.schema, service_param) {
                schema_diferente_fora_service_param += 1;
            }
        }
    }

    println!("app_total: {}", mapa_app.len());
    println!("plugin_total: {}", mapa_plugin.len());
    println!("avisos_app: {}", catalogo_app.avisos.len());
    println!("ids só no app: {ids_so_app}");
    println!("ids só no plugin: {ids_so_plugin}");
    println!("efeito diferente: {efeito_diferente}");
    println!("categoria diferente: {categoria_diferente}");
    println!("schema diferente: {schema_diferente}");
    println!("schema diferente fora de service_param: {schema_diferente_fora_service_param}");
}

fn diferenca_apenas_service_param(
    a: &Option<Value>,
    b: &Option<Value>,
    service_param: Option<&str>,
) -> bool {
    let (Some(va), Some(vb), Some(param)) = (a, b, service_param) else {
        return false;
    };
    let (Some(oa), Some(ob)) = (va.as_object(), vb.as_object()) else {
        return false;
    };
    let (mut ca, mut cb) = (oa.clone(), ob.clone());
    if let (Some(Value::Object(pa)), Some(Value::Object(pb))) =
        (ca.get_mut("properties"), cb.get_mut("properties"))
    {
        pa.remove(param);
        pb.remove(param);
    }
    ca == cb
}
