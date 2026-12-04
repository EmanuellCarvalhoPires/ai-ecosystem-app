//! Testes de ponta a ponta das tools do Vault Search: abrem o `ServicoBusca` sobre um cofre
//! temporário (nunca o cofre real) e chamam as tools como o núcleo faz.

use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use ai_ecosystem_core::compartilhado::ServicosCompartilhados;
use ai_ecosystem_core::nativos::{ContextoModulo, FabricaModulo, ModuloNativo};
use ai_ecosystem_index::servico::{AlcaBusca, FabricaBusca, ServicoBusca, MODULO};
use ai_ecosystem_index::tools::definicoes;
use serde_json::{json, Value};
use tempfile::TempDir;

/// Segredo do .env do cofre de teste: nenhuma resposta pode trazê-lo.
const SEGREDO: &str = "abc123supersecreto";

fn pasta_temp(prefixo: &str) -> TempDir {
    tempfile::Builder::new()
        .prefix(prefixo)
        .tempdir()
        .expect("pasta temporária")
}

fn escrever(raiz: &Path, rel: &str, conteudo: &str) {
    let destino = raiz.join(rel);
    std::fs::create_dir_all(destino.parent().unwrap()).unwrap();
    std::fs::write(destino, conteudo).unwrap();
}

/// Cofre de teste: notas com frontmatter, up, tags e cabeçalhos, um csv, um .env e a pasta
/// .obsidian vazia.
fn criar_cofre() -> TempDir {
    let cofre = pasta_temp("cofre-");
    escrever(
        cofre.path(),
        "Raiz.md",
        "---\ntags: [projeto]\n---\n# Raiz\n\nNota raiz com a palavra zumbalafuta.\n\n## Detalhes\n\nTexto dos detalhes.\n",
    );
    escrever(
        cofre.path(),
        "Projetos/Sub/Filha.md",
        "---\nup: \"[[Raiz]]\"\ntags: [projeto/filha]\nstatus: ativo\n---\n# Filha\n\nConteudo da filha, ligada a [[Raiz]].\n\n## Passos\n\nPasso um.\n",
    );
    escrever(
        cofre.path(),
        "Projetos/Outra.md",
        "# Outra\n\nUma nota qualquer.\n",
    );
    escrever(
        cofre.path(),
        "dados/tabela.csv",
        "nome,valor\nalfa,1\nbeta,2\n",
    );
    escrever(cofre.path(), ".env", &format!("SEGREDO={SEGREDO}\n"));
    std::fs::create_dir_all(cofre.path().join(".obsidian")).unwrap();
    cofre
}

fn contexto(cofre: &Path, dados: &Path, projetos: Vec<PathBuf>) -> ContextoModulo {
    ContextoModulo {
        pasta_cofre: cofre.to_path_buf(),
        pasta_dados: dados.to_path_buf(),
        pastas_projeto: projetos,
        limite_resposta: 20000,
        chave: None,
        aprovacoes: None,
        espera_aprovacao: Duration::from_secs(120),
        servicos: ServicosCompartilhados::novo(),
    }
}

/// Texto da resposta MCP.
fn texto(r: &Value) -> String {
    r["content"][0]["text"].as_str().unwrap_or("").to_string()
}

fn esperar_pronto(servico: &dyn ModuloNativo) {
    let limite = Instant::now() + Duration::from_secs(20);
    while servico.estado()["pronto"] != json!(true) {
        assert!(Instant::now() < limite, "o serviço não ficou pronto");
        std::thread::sleep(Duration::from_millis(50));
    }
}

/// Cofre, pasta de dados e serviço aberto, prontos para uso.
struct Ambiente {
    cofre: TempDir,
    _dados: TempDir,
    servico: ServicoBusca,
}

impl Ambiente {
    fn novo() -> Ambiente {
        Ambiente::com_projetos(Vec::new())
    }

    fn com_projetos(projetos: Vec<PathBuf>) -> Ambiente {
        let cofre = criar_cofre();
        let dados = pasta_temp("dados-");
        let servico =
            ServicoBusca::abrir(&contexto(cofre.path(), dados.path(), projetos)).expect("abrir");
        Ambiente {
            cofre,
            _dados: dados,
            servico,
        }
    }

    fn chamar(&self, tool: &str, args: Value) -> String {
        texto(&self.servico.chamar_sincrono(tool, &args))
    }
}

#[test]
fn definicoes_tem_nove_tools_do_modulo() {
    let defs = definicoes();
    assert_eq!(defs.len(), 9);
    assert!(defs.iter().all(|d| d.modulo == "ai-vault-search"));
    assert_eq!(MODULO, "ai-vault-search");
    let find = defs.iter().find(|d| d.id == "find").expect("find");
    assert_eq!(find.schema.as_ref().unwrap()["required"], json!(["query"]));
}

#[test]
fn search_por_termo_por_tag_e_por_filhas() {
    let a = Ambiente::novo();

    let por_termo = a.chamar("search", json!({"termos": ["zumbalafuta"]}));
    assert!(por_termo.contains("Raiz.md"), "{por_termo}");

    let por_tag = a.chamar("search", json!({"tag": "projeto/filha"}));
    assert!(por_tag.contains("Filha.md"), "{por_tag}");

    let por_filhas = a.chamar("search", json!({"filhas": "Raiz"}));
    assert!(por_filhas.contains("Filha.md"), "{por_filhas}");
    assert!(!por_filhas.contains("Outra.md"), "{por_filhas}");
}

#[test]
fn find_por_nome() {
    let a = Ambiente::novo();
    let r = a.chamar("find", json!({"query": "Filha"}));
    assert!(r.contains("Projetos/Sub/Filha.md"), "{r}");
}

#[test]
fn get_section_com_e_sem_secao() {
    let a = Ambiente::novo();

    let com = a.chamar(
        "get_section",
        json!({"arquivo": "Raiz", "secao": "Detalhes"}),
    );
    assert!(com.contains("Texto dos detalhes."), "{com}");
    assert!(!com.contains("zumbalafuta"), "{com}");

    let sem = a.chamar("get_section", json!({"arquivo": "Raiz"}));
    assert!(sem.contains("Detalhes"), "{sem}");
    assert!(!sem.contains("Texto dos detalhes."), "{sem}");
}

#[test]
fn argumentos_numericos_em_texto_valem_como_numero() {
    let a = Ambiente::novo();

    // offset: "1" pula o primeiro resultado, como o número 1.
    let com_numero = a.chamar("find", json!({"query": "md", "offset": 1, "limite": 1}));
    let com_texto = a.chamar("find", json!({"query": "md", "offset": "1", "limite": 1}));
    let sem_offset = a.chamar("find", json!({"query": "md", "limite": 1}));
    assert_eq!(com_texto, com_numero);
    assert_ne!(com_texto, sem_offset);

    // linha_inicio e linha_fim: o texto numérico lê o mesmo intervalo que o número.
    let intervalo_numero = a.chamar(
        "get_section",
        json!({"nota": "Raiz", "linha_inicio": 6, "linha_fim": 8}),
    );
    let intervalo_texto = a.chamar(
        "get_section",
        json!({"nota": "Raiz", "linha_inicio": "6", "linha_fim": "8"}),
    );
    assert!(intervalo_numero.contains("Detalhes"), "{intervalo_numero}");
    assert_eq!(intervalo_texto, intervalo_numero);
    // Fracionário perde a parte decimal.
    let fracionario = a.chamar(
        "get_section",
        json!({"nota": "Raiz", "linha_inicio": 6.5, "linha_fim": 8.5}),
    );
    assert_eq!(fracionario, intervalo_numero);

    // O mesmo no leitor universal.
    let csv_numero = a.chamar(
        "get_section",
        json!({"arquivo": "dados/tabela.csv", "linha_inicio": 2}),
    );
    let csv_texto = a.chamar(
        "get_section",
        json!({"arquivo": "dados/tabela.csv", "linha_inicio": "2"}),
    );
    assert!(csv_numero.contains("alfa"), "{csv_numero}");
    assert_eq!(csv_texto, csv_numero);
}

#[test]
fn get_section_com_pedidos() {
    let a = Ambiente::novo();
    let r = a.chamar(
        "get_section",
        json!({"pedidos": [
            {"arquivo": "Raiz", "secao": "Detalhes"},
            {"arquivo": "Filha", "secao": "Passos"},
            {}
        ]}),
    );
    assert!(r.contains("Texto dos detalhes."), "{r}");
    assert!(r.contains("Passo um."), "{r}");
    assert!(r.contains("Pedido 3: informe 'arquivo'"), "{r}");
}

#[test]
fn get_note_devolve_frontmatter_esboco_e_links() {
    let a = Ambiente::novo();
    let r = a.chamar("get_note", json!({"nota": "Filha"}));
    let corpo: Value = serde_json::from_str(&r).expect("JSON");
    let nota = &corpo["resultados"][0];
    assert_eq!(nota["frontmatter"]["status"], json!("ativo"), "{r}");
    assert_eq!(nota["outlinks"], json!(["Raiz"]), "{r}");
    assert!(r.contains("Passos"), "{r}");
    assert!(r.contains("Raiz"), "{r}");
}

#[test]
fn list_files_com_tipo_ambos() {
    let a = Ambiente::novo();
    let r = a.chamar("list_files", json!({"tipo": "ambos"}));
    let corpo: Value = serde_json::from_str(&r).expect("JSON");
    assert_eq!(corpo["consulta"]["tipo"], json!("ambos"), "{r}");
    let caminhos: Vec<&str> = corpo["resultados"]
        .as_array()
        .unwrap()
        .iter()
        .filter_map(|x| x["caminho"].as_str())
        .collect();
    assert!(caminhos.contains(&"Projetos"), "{r}");
    assert!(caminhos.contains(&"Raiz.md"), "{r}");
    // Pastas primeiro, depois arquivos.
    let pos_pasta = caminhos.iter().position(|c| *c == "Projetos").unwrap();
    let pos_arquivo = caminhos.iter().position(|c| *c == "Raiz.md").unwrap();
    assert!(pos_pasta < pos_arquivo, "{r}");

    let invalido = a.chamar("list_files", json!({"tipo": "todos"}));
    assert!(
        invalido.starts_with("Erro na execução do list_files: Error:"),
        "{invalido}"
    );
}

#[test]
fn list_folders_lista_as_pastas() {
    let a = Ambiente::novo();
    let r = a.chamar("list_folders", json!({"recursivo": true}));
    assert!(r.contains("Projetos/Sub"), "{r}");
    assert!(r.contains("dados"), "{r}");
    assert!(!r.contains(".obsidian"), "{r}");
}

#[test]
fn list_tags_conta_as_tags() {
    let a = Ambiente::novo();
    let r = a.chamar("list_tags", json!({}));
    assert!(r.contains("projeto"), "{r}");
    assert!(r.contains("projeto/filha"), "{r}");

    let vazio = a.chamar("list_tags", json!({"prefixo": "inexistente"}));
    assert!(
        vazio.contains("Nenhuma tag começa com \\\"inexistente\\\"."),
        "{vazio}"
    );
}

#[test]
fn recent_notes_lista_as_notas() {
    let a = Ambiente::novo();
    let r = a.chamar("recent_notes", json!({"limite": 5}));
    assert!(r.contains("Raiz.md"), "{r}");
    assert!(r.contains("Projetos/Sub/Filha.md"), "{r}");
}

#[test]
fn read_table_le_um_csv_do_cofre() {
    let a = Ambiente::novo();
    let r = a.chamar("read_table", json!({"arquivo": "dados/tabela.csv"}));
    assert!(r.contains("alfa"), "{r}");
    assert!(r.contains("beta"), "{r}");

    let sem_arquivo = a.chamar("read_table", json!({}));
    assert_eq!(
        sem_arquivo,
        "Erro na execução do read_table: informe 'arquivo'"
    );
}

#[test]
fn nota_criada_depois_de_abrir_aparece_no_find() {
    let a = Ambiente::novo();
    esperar_pronto(&a.servico);
    escrever(
        a.cofre.path(),
        "Novissima.md",
        "# Novissima\n\nrecem criada\n",
    );

    let limite = Instant::now() + Duration::from_secs(2);
    loop {
        let r = a.chamar("find", json!({"query": "Novissima"}));
        if r.contains("Novissima.md") {
            break;
        }
        assert!(Instant::now() < limite, "a nota não apareceu em 2 s: {r}");
        std::thread::sleep(Duration::from_millis(50));
    }
}

#[test]
fn pasta_com_barras_invertidas_e_aceita() {
    let a = Ambiente::novo();

    let arquivos = a.chamar("list_files", json!({"pasta": "Projetos\\Sub"}));
    assert!(arquivos.contains("Projetos/Sub/Filha.md"), "{arquivos}");
    assert!(!arquivos.contains("Pasta não encontrada"), "{arquivos}");

    let busca = a.chamar(
        "search",
        json!({"termos": ["Passo"], "pasta": "Projetos\\Sub"}),
    );
    assert!(busca.contains("Filha.md"), "{busca}");
    assert!(!busca.contains("Outra.md"), "{busca}");

    let achado = a.chamar("find", json!({"query": "Filha", "pasta": "Projetos\\Sub"}));
    assert!(achado.contains("Filha.md"), "{achado}");

    let pastas = a.chamar("list_folders", json!({"pasta": "Projetos\\Sub"}));
    assert!(!pastas.contains("Pasta não encontrada"), "{pastas}");
}

#[test]
fn busca_vazia_amplia_para_a_pasta_de_projeto() {
    let projeto = pasta_temp("projeto-");
    escrever(
        projeto.path(),
        "meu-repo/README.md",
        "# Meu repo\n\nlinha com xyzzyplugh unico\n",
    );
    let a = Ambiente::com_projetos(vec![projeto.path().to_path_buf()]);
    let nome = projeto
        .path()
        .file_name()
        .unwrap()
        .to_string_lossy()
        .to_string();

    let achado = a.chamar("find", json!({"query": "README"}));
    assert!(achado.contains("README.md"), "{achado}");
    assert!(
        achado.contains(&format!(
            "Nada no cofre; ampliei a busca para as pastas de projeto: {nome}."
        )),
        "{achado}"
    );

    let busca = a.chamar("search", json!({"termos": ["xyzzyplugh"]}));
    assert!(busca.contains("README.md"), "{busca}");
    assert!(
        busca.contains(&format!(
            "Nenhuma nota casou no cofre; ampliei a busca para as pastas de projeto: {nome}."
        )),
        "{busca}"
    );

    // O que o cofre tem não amplia.
    let no_cofre = a.chamar("find", json!({"query": "Raiz"}));
    assert!(no_cofre.contains("Raiz.md"), "{no_cofre}");
    assert!(!no_cofre.contains("ampliei"), "{no_cofre}");
}

#[test]
fn get_section_de_env_nao_le_o_arquivo() {
    let a = Ambiente::novo();
    let absoluto = a.cofre.path().join(".env").to_string_lossy().to_string();
    for args in [
        json!({"arquivo": ".env"}),
        json!({"nota": ".env"}),
        json!({"arquivo": absoluto}),
        json!({"arquivo": absoluto, "linha_inicio": 1, "linha_fim": 5}),
        json!({"arquivo": absoluto, "compacto": false}),
    ] {
        let r = a.servico.chamar_sincrono("get_section", &args);
        let t = texto(&r);
        assert!(!t.contains(SEGREDO), "{args}: {t}");
    }
    // Nem a busca nem o find entregam o conteúdo.
    let busca = a.chamar("search", json!({"termos": ["SEGREDO"], "extensoes": ["*"]}));
    assert!(!busca.contains(SEGREDO), "{busca}");
}

#[test]
fn reabrir_responde_com_as_notas_do_banco() {
    let cofre = criar_cofre();
    let dados = pasta_temp("dados-");
    let ctx = contexto(cofre.path(), dados.path(), Vec::new());

    let primeiro = ServicoBusca::abrir(&ctx).expect("abrir");
    esperar_pronto(&primeiro);
    drop(primeiro);

    let segundo = ServicoBusca::abrir(&ctx).expect("reabrir");
    // O abrir volta sem esperar a carga do banco; a primeira chamada espera a carga (não a
    // reconciliação) e já responde com as notas gravadas.
    let r = texto(&segundo.chamar_sincrono("find", &json!({"query": "Filha"})));
    assert!(r.contains("Projetos/Sub/Filha.md"), "{r}");
    assert!(segundo.estado()["notas"].as_u64().unwrap() >= 3);
    esperar_pronto(&segundo);
}

#[test]
fn fabrica_abre_o_modulo_e_o_estado_traz_as_contagens() {
    let cofre = criar_cofre();
    let dados = pasta_temp("dados-");
    let ctx = contexto(cofre.path(), dados.path(), Vec::new());

    let fabrica = FabricaBusca {
        alca: AlcaBusca::nova(),
    };
    let modulo = fabrica.abrir(&ctx).expect("abrir");
    assert_eq!(modulo.modulo(), "ai-vault-search");
    assert_eq!(fabrica.modulo(), "ai-vault-search");
    assert_eq!(modulo.tools().len(), 9);
    esperar_pronto(modulo.as_ref());
    let estado = modulo.estado();
    assert!(estado["notas"].as_u64().unwrap() > 0, "{estado}");
    assert!(estado["arquivos"].as_u64().unwrap() >= estado["notas"].as_u64().unwrap());
    assert!(estado["ultima_atualizacao"].is_string(), "{estado}");
    assert!(estado["erro"].is_null(), "{estado}");
}

#[tokio::test]
async fn chamar_pelo_trait_roda_a_tool() {
    let cofre = criar_cofre();
    let dados = pasta_temp("dados-");
    let ctx = contexto(cofre.path(), dados.path(), Vec::new());
    let servico = ServicoBusca::abrir(&ctx).expect("abrir");

    let r = ModuloNativo::chamar(&servico, "find", json!({"query": "Raiz"})).await;
    assert!(texto(&r).contains("Raiz.md"), "{r}");

    let desconhecida = ModuloNativo::chamar(&servico, "nao_existe", json!({})).await;
    assert_eq!(desconhecida["isError"], json!(true));
    assert_eq!(texto(&desconhecida), "Erro: tool desconhecida: nao_existe");
}

// ---------------------------------------------------------------------------------------------
// AIE-43: nomes e parâmetros expostos em inglês, traduzidos pelo porteiro para as tools do índice
// ---------------------------------------------------------------------------------------------

/// Chama como o porteiro: traduz o nome exposto e os parâmetros em inglês antes do módulo.
fn chamar_exposto(a: &Ambiente, nome: &str, args: Value) -> String {
    let (interno, traduzidos) = ai_ecosystem_core::unificacao::traduzir(nome, args);
    a.chamar(&interno, traduzidos)
}

#[test]
fn parametros_em_ingles_dao_o_mesmo_resultado_dos_antigos() {
    let a = Ambiente::novo();
    let pares = [
        (
            "search",
            json!({"terms": "zumbalafuta", "limit": 5, "compact": true}),
            "search",
            json!({"termos": "zumbalafuta", "limite": 5, "compacto": true}),
        ),
        (
            "search",
            json!({"children": "Raiz"}),
            "search",
            json!({"filhas": "Raiz"}),
        ),
        (
            "find",
            json!({"query": "Filha", "folder": "Projetos"}),
            "find",
            json!({"query": "Filha", "pasta": "Projetos"}),
        ),
        (
            "find",
            json!({"list": "folders", "recursive": true}),
            "list_folders",
            json!({"recursivo": true}),
        ),
        (
            "find",
            json!({"list": "files", "folder": "Projetos", "recursive": true}),
            "list_files",
            json!({"pasta": "Projetos", "recursivo": true}),
        ),
        (
            "get_section",
            json!({"file": "Raiz.md", "section": "Detalhes"}),
            "get_section",
            json!({"arquivo": "Raiz.md", "secao": "Detalhes"}),
        ),
        (
            "get_section",
            json!({"file": "dados/tabela.csv", "format": "markdown"}),
            "read_table",
            json!({"arquivo": "dados/tabela.csv", "formato": "markdown"}),
        ),
        (
            "search",
            json!({"tags": true, "tag": "projeto"}),
            "list_tags",
            json!({"prefixo": "projeto"}),
        ),
        (
            "search",
            json!({"recent": true, "limit": 5}),
            "recent_notes",
            json!({"limite": 5}),
        ),
    ];
    for (nome, args, antigo, args_antigos) in pares {
        let novo = chamar_exposto(&a, nome, args.clone());
        let velho = a.chamar(antigo, args_antigos);
        assert!(!novo.starts_with("Erro"), "{nome} {args}: {novo}");
        // list_folders e list_files(tipo pastas) listam as mesmas pastas.
        if antigo == "list_folders" {
            assert!(novo.contains("Projetos/Sub"), "{novo}");
            assert!(velho.contains("Projetos/Sub"), "{velho}");
            continue;
        }
        assert_eq!(novo, velho, "{nome} {args}");
    }
}

#[test]
fn tools_list_exposto_fica_menor_que_o_antigo() {
    use ai_ecosystem_core::catalogo::schemas_descoberta;
    use ai_ecosystem_core::unificacao::lista_exposta;

    // Lista antiga: as de descoberta mais as fixas do Vault Search, como o catálogo montava.
    let antigas: Vec<Value> = schemas_descoberta()
        .into_iter()
        .chain(definicoes().into_iter().filter(|d| d.exposicao == "fixa"))
        .map(|t| {
            json!({
                "name": t.id,
                "description": if t.descricao.is_empty() { t.resumo } else { t.descricao },
                "inputSchema": t.schema.unwrap_or_else(|| json!({"type": "object"})),
            })
        })
        .collect();
    let antiga = json!({ "tools": antigas });
    let nova = lista_exposta(&antiga);

    let nomes: Vec<&str> = nova["tools"]
        .as_array()
        .unwrap()
        .iter()
        .filter_map(|t| t["name"].as_str())
        .collect();
    assert_eq!(nomes, ["search", "find", "get_section", "tools_run"]);
    let tamanho_antigo = antiga.to_string().len();
    let tamanho_novo = nova.to_string().len();
    assert!(
        tamanho_novo < tamanho_antigo,
        "novo {tamanho_novo} >= antigo {tamanho_antigo}"
    );
}
