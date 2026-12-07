//! Leitura de tabelas (porte de read-table.ts): planilhas .xlsx e arquivos CSV/TSV paginados, com
//! escolha de aba, colunas e saída em markdown, json ou csv.
//! Código síncrono: quem chama roda em `spawn_blocking`.

use std::path::Path;

use serde_json::{json, Map, Value};

use crate::conteudo::arquivo_ref;
use crate::exclusao::esta_excluida;
use crate::extensoes::{caminho_de_exibicao, eh_caminho_absoluto, para_absoluto, Escopo};
use crate::formato::json_result;
use crate::leitor_xlsx::Aba;
use crate::protecao::{eh_caminho_bloqueado, redigir_segredos, Redator};
use crate::tabular::{indice_da_coluna, letra_da_coluna};
use crate::texto::aparar_js;
use crate::universal::ContextoUniversal;

/// Parâmetros da leitura de tabela (`LerTabelaParams`).
#[derive(Debug, Clone, Default)]
pub struct ParamsTabela {
    pub arquivo: String,
    pub aba: Option<String>,
    pub linha_inicio: Option<i64>,
    pub linha_fim: Option<i64>,
    pub colunas: Option<Vec<String>>,
    /// "markdown" (padrão), "json" ou "csv"; qualquer outro valor sai em markdown.
    pub formato: Option<String>,
}

const EXTENSOES_TABELA: [&str; 3] = ["csv", "tsv", "xlsx"];
const LINHA_INICIAL_PADRAO: i64 = 2;
const LINHAS_PADRAO: i64 = 50;

/// Escapa um valor para a célula de uma tabela markdown: barras verticais e quebras de linha
/// quebrariam a linha.
fn celula_markdown(valor: &str) -> String {
    valor
        .replace('|', "\\|")
        .replace("\r\n", " ")
        .replace(['\r', '\n'], " ")
}

/// Põe aspas no valor do CSV quando tem vírgula, aspas ou quebra de linha.
fn celula_csv(valor: &str) -> String {
    if valor.contains(['"', ',', '\r', '\n']) {
        format!("\"{}\"", valor.replace('"', "\"\""))
    } else {
        valor.to_string()
    }
}

/// Resolve as colunas pedidas (letras ou nomes do cabeçalho) para índices a partir de 0.
fn resolver_colunas(
    pedidas: &[String],
    cabecalho: &[String],
    dicas: &mut Vec<String>,
) -> Vec<usize> {
    let mut indices: Vec<usize> = Vec::new();
    for bruto in pedidas {
        let item = aparar_js(bruto);
        if item.is_empty() {
            continue;
        }
        // O nome do cabeçalho vale mais que a letra: um cabeçalho "id" não pode virar a coluna I.
        let alvo = item.to_lowercase();
        let mut indice = cabecalho
            .iter()
            .position(|nome| aparar_js(nome).to_lowercase() == alvo);
        let parece_letra = (1..=3).contains(&item.chars().count())
            && item.chars().all(|c| c.is_ascii_alphabetic());
        if indice.is_none() && parece_letra {
            indice = indice_da_coluna(item);
        }
        let Some(indice) = indice else {
            dicas.push(format!("Coluna '{item}' não encontrada e ignorada"));
            continue;
        };
        if !indices.contains(&indice) {
            indices.push(indice);
        }
    }
    indices
}

/// Índice de array canônico do JavaScript (as chaves assim vêm primeiro e em ordem crescente).
fn indice_de_chave_js(chave: &str) -> Option<u32> {
    if chave.is_empty() || !chave.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    if chave.len() > 1 && chave.starts_with('0') {
        return None;
    }
    chave.parse::<u32>().ok().filter(|n| *n != u32::MAX)
}

/// Monta a tabela de saída no formato pedido.
fn montar_tabela(
    formato: &str,
    nomes: &[String],
    indices: &[usize],
    linhas: &[Vec<String>],
    inicio: i64,
    fim: i64,
) -> Value {
    let mut registros: Vec<(i64, Vec<String>)> = Vec::new();
    let mut n = inicio;
    while n <= fim {
        let linha = usize::try_from(n - 1)
            .ok()
            .and_then(|i| linhas.get(i))
            .map_or(&[][..], |l| l.as_slice());
        registros.push((
            n,
            indices
                .iter()
                .map(|j| linha.get(*j).cloned().unwrap_or_default())
                .collect(),
        ));
        n += 1;
    }

    if formato == "json" {
        let lista: Vec<Value> = registros
            .iter()
            .map(|(numero, valores)| {
                // Nomes repetidos sobrescrevem, e as chaves numéricas vão primeiro, como em um objeto JS.
                let mut pares: Vec<(String, Value)> = vec![("_linha".to_string(), json!(numero))];
                for (k, nome) in nomes.iter().enumerate() {
                    let valor = json!(valores.get(k).cloned().unwrap_or_default());
                    match pares.iter_mut().find(|(c, _)| c == nome) {
                        Some(par) => par.1 = valor,
                        None => pares.push((nome.clone(), valor)),
                    }
                }
                let mut numericas: Vec<(u32, (String, Value))> = Vec::new();
                let mut demais: Vec<(String, Value)> = Vec::new();
                for par in pares {
                    match indice_de_chave_js(&par.0) {
                        Some(i) => numericas.push((i, par)),
                        None => demais.push(par),
                    }
                }
                numericas.sort_by_key(|(i, _)| *i);
                let mut obj = Map::new();
                for (_, (chave, valor)) in numericas {
                    obj.insert(chave, valor);
                }
                for (chave, valor) in demais {
                    obj.insert(chave, valor);
                }
                Value::Object(obj)
            })
            .collect();
        return Value::Array(lista);
    }

    if formato == "csv" {
        let cabecalho = nomes
            .iter()
            .map(|n| celula_csv(n))
            .collect::<Vec<_>>()
            .join(",");
        let mut partes = vec![cabecalho];
        for (_, valores) in &registros {
            partes.push(
                valores
                    .iter()
                    .map(|v| celula_csv(v))
                    .collect::<Vec<_>>()
                    .join(","),
            );
        }
        return Value::String(partes.join("\n"));
    }

    let cabecalho = format!(
        "| # | {} |",
        nomes
            .iter()
            .map(|n| celula_markdown(n))
            .collect::<Vec<_>>()
            .join(" | ")
    );
    let separador = format!(
        "| --- | {} |",
        nomes.iter().map(|_| "---").collect::<Vec<_>>().join(" | ")
    );
    let mut partes = vec![cabecalho, separador];
    for (numero, valores) in &registros {
        partes.push(format!(
            "| {numero} | {} |",
            valores
                .iter()
                .map(|v| celula_markdown(v))
                .collect::<Vec<_>>()
                .join(" | ")
        ));
    }
    Value::String(partes.join("\n"))
}

/// Redige os segredos dos valores da tabela, qualquer que seja o formato.
fn redigir_tabela(tabela: Value, redator: Option<&Redator>) -> Value {
    match tabela {
        Value::String(s) => Value::String(redigir_segredos(&s, redator)),
        Value::Array(registros) => Value::Array(
            registros
                .into_iter()
                .map(|registro| match registro {
                    Value::Object(obj) => Value::Object(
                        obj.into_iter()
                            .map(|(chave, valor)| match valor {
                                Value::String(s) => {
                                    (chave, Value::String(redigir_segredos(&s, redator)))
                                }
                                outro => (chave, outro),
                            })
                            .collect(),
                    ),
                    outro => outro,
                })
                .collect(),
        ),
        outro => outro,
    }
}

fn erro(dica: &str) -> Map<String, Value> {
    let mut m = Map::new();
    m.insert("total_linhas".into(), json!(0));
    m.insert("dicas".into(), json!([dica]));
    m
}

/// Lê uma página de uma planilha ou de um CSV/TSV e devolve o registro de resultado (o objeto
/// que o plugin entrega ao `jsonResult`). Caminhos relativos partem da pasta do cofre.
pub fn ler_tabela(params: &ParamsTabela, ctx: &ContextoUniversal) -> Map<String, Value> {
    let arquivo = aparar_js(&params.arquivo);
    let absoluto = eh_caminho_absoluto(arquivo);
    let nao_encontrado = || erro(&format!("Arquivo não encontrado: {arquivo}"));
    let base = ctx.pasta_cofre.to_string_lossy().to_string();
    if !absoluto && base.is_empty() {
        return nao_encontrado();
    }

    let abs = if absoluto {
        arquivo.to_string()
    } else {
        para_absoluto(
            &Escopo::Cofre {
                rel: arquivo.to_string(),
            },
            &base,
        )
    };
    // Arquivos do cofre são comparados pelo caminho relativo; caminhos do computador nunca são excluídos.
    let caminho = if base.is_empty() {
        abs.replace('\\', "/")
    } else {
        caminho_de_exibicao(&abs, &base)
    };
    if esta_excluida(&caminho, ctx.excluidas) {
        return nao_encontrado();
    }
    let config_dir = ctx.config_dir;
    if eh_caminho_bloqueado(&abs, config_dir) || eh_caminho_bloqueado(&caminho, config_dir) {
        return erro("Acesso bloqueado: arquivo de credenciais ou de configuração sensível");
    }

    if !std::fs::metadata(&abs).is_ok_and(|i| i.is_file()) {
        return nao_encontrado();
    }

    let nome = Path::new(&abs)
        .file_name()
        .map(|n| n.to_string_lossy().to_string())
        .unwrap_or_default();
    let ext = match nome.rfind('.') {
        Some(i) => nome[i + 1..].to_lowercase(),
        None => String::new(),
    };
    if !EXTENSOES_TABELA.contains(&ext.as_str()) {
        return erro("Use arquivo .csv, .tsv ou .xlsx");
    }

    let Some(mut referencia) = arquivo_ref(Path::new(&abs)) else {
        return nao_encontrado();
    };
    referencia.extensao = ext;
    let conteudo = ctx.extrator.carregar(&referencia);
    let Some(abas) = conteudo.as_ref().and_then(|c| c.abas.as_ref()) else {
        return erro("Não foi possível ler a planilha");
    };

    let nomes_abas: Vec<String> = abas.iter().map(|a| a.nome.clone()).collect();
    let mut dicas: Vec<String> = Vec::new();

    let aba: Option<&Aba> = match params.aba.as_deref().map(aparar_js) {
        Some(pedida) if !pedida.is_empty() => {
            let alvo = pedida.to_lowercase();
            let achada = abas
                .iter()
                .find(|a| aparar_js(&a.nome).to_lowercase() == alvo);
            if achada.is_none() {
                let mut m = Map::new();
                m.insert("abas".into(), json!(nomes_abas));
                m.insert("dicas".into(), json!(["Aba não encontrada"]));
                return m;
            }
            achada
        }
        _ => abas.first(),
    };
    let vazias: Vec<Vec<String>> = Vec::new();
    let linhas: &[Vec<String>] = aba.map_or(&vazias, |a| &a.linhas);
    let vazio: Vec<String> = Vec::new();
    let cabecalho: &[String] = linhas.first().unwrap_or(&vazio);
    let total_linhas = linhas.len().saturating_sub(1);
    let tamanho = i64::try_from(linhas.len()).unwrap_or(i64::MAX);

    // Os números de linha são linhas da planilha (a partir de 1); a linha 1 é o cabeçalho.
    let inicio = params
        .linha_inicio
        .unwrap_or(LINHA_INICIAL_PADRAO)
        .max(LINHA_INICIAL_PADRAO);
    let fim_pedido = params.linha_fim.unwrap_or(inicio + LINHAS_PADRAO - 1);
    let fim = fim_pedido.min(tamanho);
    if inicio > tamanho {
        dicas.push(format!(
            "Intervalo fora da planilha ({total_linhas} linhas de dados)"
        ));
    }

    // Sem lista de colunas válida, aparecem todas as colunas da linha mais larga.
    let mut indices: Vec<usize> = match &params.colunas {
        Some(pedidas) if !pedidas.is_empty() => resolver_colunas(pedidas, cabecalho, &mut dicas),
        _ => Vec::new(),
    };
    if indices.is_empty() {
        let largura = linhas.iter().map(Vec::len).max().unwrap_or(0);
        indices = (0..largura).collect();
    }

    let nomes: Vec<String> = indices
        .iter()
        .map(|j| {
            let titulo = cabecalho.get(*j).map_or("", |s| aparar_js(s));
            if titulo.is_empty() {
                letra_da_coluna(*j)
            } else {
                titulo.to_string()
            }
        })
        .collect();

    let formato = params
        .formato
        .clone()
        .unwrap_or_else(|| "markdown".to_string());
    let tabela = redigir_tabela(
        montar_tabela(&formato, &nomes, &indices, linhas, inicio, fim),
        ctx.redator,
    );

    let mut resultado = Map::new();
    resultado.insert("arquivo".into(), json!(caminho));
    resultado.insert("aba".into(), json!(aba.map_or("", |a| a.nome.as_str())));
    resultado.insert("total_linhas".into(), json!(total_linhas));
    resultado.insert("linha_inicio".into(), json!(inicio));
    resultado.insert("linha_fim".into(), json!(fim));
    resultado.insert("colunas".into(), json!(nomes));
    resultado.insert("formato".into(), json!(formato));
    resultado.insert("tabela".into(), tabela);
    if abas.len() > 1 {
        resultado.insert("abas".into(), json!(nomes_abas));
    }
    if !dicas.is_empty() {
        resultado.insert("dicas".into(), json!(dicas));
    }
    resultado
}

/// Lê uma página de uma planilha ou de um CSV/TSV e devolve o resultado MCP da tool `read_table`
/// (JSON compacto e redigido, como o `jsonResult` do plugin).
pub fn read_table(params: &ParamsTabela, ctx: &ContextoUniversal) -> Value {
    json_result(&Value::Object(ler_tabela(params, ctx)), ctx.redator)
}

#[cfg(test)]
mod testes {
    use super::*;
    use crate::conteudo::ExtratorConteudo;
    use crate::universal::apoio_testes::{celula, criar_xlsx, escrever, pasta_temp};

    /// Corpo JSON do resultado MCP de `read_table`.
    fn corpo(r: &Value) -> Value {
        assert!(r.get("isError").is_none());
        let texto = r["content"][0]["text"].as_str().expect("texto");
        serde_json::from_str(texto).expect("json")
    }

    fn ler(base: &Path, params: ParamsTabela) -> Value {
        let extrator = ExtratorConteudo::novo(None);
        let ctx = ContextoUniversal {
            pasta_cofre: base,
            excluidas: &[],
            extrator: &extrator,
            config_dir: ".obsidian",
            indexadas: None,
            redator: None,
        };
        corpo(&read_table(&params, &ctx))
    }

    fn arq(arquivo: &str) -> ParamsTabela {
        ParamsTabela {
            arquivo: arquivo.to_string(),
            ..Default::default()
        }
    }

    fn texto_tabela(r: &Value) -> Vec<String> {
        r["tabela"]
            .as_str()
            .expect("tabela em texto")
            .split('\n')
            .map(|s| s.to_string())
            .collect()
    }

    fn lista(itens: &[&str]) -> Vec<String> {
        itens.iter().map(|s| s.to_string()).collect()
    }

    fn arvore() -> tempfile::TempDir {
        let t = pasta_temp();
        escrever(
            t.path(),
            "dados.csv",
            b"id,cliente,valor\n1,Alfa,10\n2,Beta,20\n3,Gama,30\n",
        );
        escrever(t.path(), "anotacao.txt", b"texto simples");
        let cabecalho = format!(
            r#"<row r="1">{}{}{}</row>"#,
            celula("A1", "id"),
            celula("B1", "cliente"),
            celula("C1", "valor")
        );
        let linha2 = format!(
            r#"<row r="2"><c r="A2"><v>1</v></c>{}<c r="C2"><v>10</v></c></row>"#,
            celula("B2", "Alfa")
        );
        let notas = format!(r#"<row r="1">{}</row>"#, celula("A1", "Texto da nota"));
        escrever(
            t.path(),
            "planilha.xlsx",
            &criar_xlsx(&[
                ("Clientes", &format!("{cabecalho}{linha2}")),
                ("Notas", &notas),
            ]),
        );
        t
    }

    fn abs(t: &tempfile::TempDir, nome: &str) -> String {
        t.path().join(nome).to_string_lossy().to_string()
    }

    // ---- read-table.test.ts ----

    #[test]
    fn csv_sem_opcoes_markdown_com_cabecalho_e_3_linhas() {
        let t = arvore();
        let r = ler(t.path(), arq(&abs(&t, "dados.csv")));
        assert_eq!(r["formato"], "markdown");
        assert_eq!(r["total_linhas"], 3);
        let linhas = texto_tabela(&r);
        assert_eq!(linhas[0], "| # | id | cliente | valor |");
        assert_eq!(linhas.len(), 2 + 3);
    }

    #[test]
    fn colunas_cliente_e_c_so_cliente_e_valor_aparecem() {
        let t = arvore();
        let r = ler(
            t.path(),
            ParamsTabela {
                colunas: Some(lista(&["cliente", "C"])),
                ..arq("dados.csv")
            },
        );
        assert_eq!(r["colunas"], json!(["cliente", "valor"]));
        let cabecalho = &texto_tabela(&r)[0];
        assert_eq!(cabecalho, "| # | cliente | valor |");
        assert!(!cabecalho.contains("id"));
    }

    #[test]
    fn cabecalho_id_com_colunas_id_devolve_a_coluna_id_nao_a_coluna_i() {
        let t = arvore();
        escrever(
            t.path(),
            "ponto-e-virgula.csv",
            b"id;cliente;valor\n7;Alfa;70\n",
        );
        let r = ler(
            t.path(),
            ParamsTabela {
                colunas: Some(lista(&["id"])),
                ..arq("ponto-e-virgula.csv")
            },
        );
        assert_eq!(r["colunas"], json!(["id"]));
        let linhas = texto_tabela(&r);
        assert_eq!(linhas[0], "| # | id |");
        assert_eq!(linhas[2], "| 2 | 7 |");
        assert!(r.get("dicas").is_none());
    }

    #[test]
    fn colunas_b_sem_cabecalho_b_continua_valendo_como_letra() {
        let t = arvore();
        escrever(
            t.path(),
            "ponto-e-virgula.csv",
            b"id;cliente;valor\n7;Alfa;70\n",
        );
        let r = ler(
            t.path(),
            ParamsTabela {
                colunas: Some(lista(&["B"])),
                ..arq("ponto-e-virgula.csv")
            },
        );
        assert_eq!(r["colunas"], json!(["cliente"]));
        assert_eq!(texto_tabela(&r)[2], "| 2 | Alfa |");
    }

    #[test]
    fn linha_inicio_3_e_linha_fim_3_so_a_linha_3_da_planilha_com_o_cabecalho() {
        let t = arvore();
        let r = ler(
            t.path(),
            ParamsTabela {
                linha_inicio: Some(3),
                linha_fim: Some(3),
                ..arq(&abs(&t, "dados.csv"))
            },
        );
        let linhas = texto_tabela(&r);
        assert_eq!(linhas[0], "| # | id | cliente | valor |");
        assert_eq!(linhas.len(), 3);
        assert_eq!(linhas[2], "| 3 | 2 | Beta | 20 |");
        assert_eq!(r["linha_inicio"], 3);
        assert_eq!(r["linha_fim"], 3);
    }

    #[test]
    fn formato_json_array_com_linha_2_e_cliente_alfa_no_primeiro_item() {
        let t = arvore();
        let r = ler(
            t.path(),
            ParamsTabela {
                formato: Some("json".to_string()),
                ..arq(&abs(&t, "dados.csv"))
            },
        );
        let tabela = r["tabela"].as_array().expect("array");
        assert_eq!(tabela[0]["_linha"], 2);
        assert_eq!(tabela[0]["cliente"], "Alfa");
    }

    #[test]
    fn formato_csv_cabecalho_e_linhas_com_valores_entre_aspas_quando_preciso() {
        let t = arvore();
        let r = ler(
            t.path(),
            ParamsTabela {
                formato: Some("csv".to_string()),
                ..arq(&abs(&t, "dados.csv"))
            },
        );
        assert_eq!(texto_tabela(&r)[0], "id,cliente,valor");
        assert_eq!(celula_csv("a,b"), "\"a,b\"");
        assert_eq!(celula_csv("diz \"oi\""), "\"diz \"\"oi\"\"\"");
    }

    #[test]
    fn xlsx_de_duas_abas_sem_aba_usa_a_primeira_e_lista_as_duas() {
        let t = arvore();
        let r = ler(t.path(), arq(&abs(&t, "planilha.xlsx")));
        assert_eq!(r["aba"], "Clientes");
        assert_eq!(r["abas"], json!(["Clientes", "Notas"]));
        assert_eq!(r["total_linhas"], 1);
    }

    #[test]
    fn aba_inexistente_dica_aba_nao_encontrada() {
        let t = arvore();
        let r = ler(
            t.path(),
            ParamsTabela {
                aba: Some("inexistente".to_string()),
                ..arq("planilha.xlsx")
            },
        );
        assert_eq!(r["dicas"], json!(["Aba não encontrada"]));
        assert_eq!(r["abas"], json!(["Clientes", "Notas"]));
    }

    #[test]
    fn arquivo_txt_dica_use_arquivo_csv_tsv_ou_xlsx() {
        let t = arvore();
        let r = ler(t.path(), arq("anotacao.txt"));
        assert_eq!(r["total_linhas"], 0);
        assert_eq!(r["dicas"], json!(["Use arquivo .csv, .tsv ou .xlsx"]));
    }

    #[test]
    fn arquivo_inexistente_dica_arquivo_nao_encontrado() {
        let t = arvore();
        let r = ler(t.path(), arq("nao-existe.csv"));
        assert_eq!(r["total_linhas"], 0);
        assert_eq!(
            r["dicas"],
            json!(["Arquivo não encontrado: nao-existe.csv"])
        );
    }

    // ---- protecao-leitura.test.ts: read_table ----

    fn falso() -> String {
        format!("sk-ant-{}", "A".repeat(30))
    }

    fn arvore_protecao() -> tempfile::TempDir {
        let t = pasta_temp();
        escrever(t.path(), ".env.csv", b"a,b\n1,2\n");
        escrever(
            t.path(),
            "ok.csv",
            format!("id,segredo\n1,{}\n", falso()).as_bytes(),
        );
        t
    }

    #[test]
    fn protecao_recusa_um_csv_cujo_nome_comeca_com_env() {
        let t = arvore_protecao();
        let r = ler(t.path(), arq(".env.csv"));
        assert_eq!(r["total_linhas"], 0);
        assert!(r.get("tabela").is_none());
        assert!(r["dicas"][0]
            .as_str()
            .unwrap()
            .starts_with("Acesso bloqueado"));
    }

    #[test]
    fn protecao_redige_o_token_falso_numa_celula_da_tabela_em_markdown() {
        let t = arvore_protecao();
        let r = ler(t.path(), arq("ok.csv"));
        let tabela = r["tabela"].as_str().unwrap();
        assert!(tabela.contains("[REDIGIDO]"));
        assert!(!tabela.contains(&falso()));
    }

    #[test]
    fn protecao_redige_o_token_falso_nos_registros_do_formato_json() {
        let t = arvore_protecao();
        let r = ler(
            t.path(),
            ParamsTabela {
                formato: Some("json".to_string()),
                ..arq("ok.csv")
            },
        );
        let registros = r["tabela"].as_array().unwrap();
        assert_eq!(registros[0]["segredo"], "[REDIGIDO]");
        assert!(!r["tabela"].to_string().contains(&falso()));
    }

    // ---- além do plugin: escape de markdown e ordem das chaves do json ----

    #[test]
    fn markdown_escapa_barras_verticais_e_quebras_de_linha() {
        assert_eq!(celula_markdown("a|b\r\nc\nd\re"), "a\\|b c d e");
    }

    #[test]
    fn json_poe_as_chaves_numericas_antes_das_demais_como_um_objeto_js() {
        let nomes = lista(&["nome", "2024"]);
        let linhas = vec![lista(&["nome", "2024"]), lista(&["x", "y"])];
        let v = montar_tabela("json", &nomes, &[0, 1], &linhas, 2, 2);
        let chaves: Vec<&String> = v[0].as_object().unwrap().keys().collect();
        assert_eq!(chaves, vec!["2024", "_linha", "nome"]);
    }
}
