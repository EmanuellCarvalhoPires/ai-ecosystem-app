//! Definição e handlers das tools do Vault Search (porte de search-tools.ts).
//!
//! As 9 tools têm os mesmos ids, títulos, descrições e schemas do plugin. Os handlers convertem os
//! argumentos como o plugin (mesmas mensagens de erro), chamam o motor de notas ou o leitor
//! universal e formatam a resposta. Tudo é síncrono: quem chama roda em `spawn_blocking`.
//!
//! Duas melhorias além do plugin:
//! - `find` e `search` sem resultado no cofre ampliam a busca para as pastas de projeto;
//! - `get_section` pagina seções longas, cortando na última quebra de linha que cabe na resposta;
//! - `escopo` (exposto como `scope`) em `search`, `find` e `get_section`: `cofre` (padrão),
//!   `indexadas` (as pastas indexadas do app, AIE-9) ou `tudo` (cofre e pastas indexadas). Uma
//!   `pasta` absoluta dentro de uma pasta indexada usa o índice dela sem precisar do escopo.
//!
//! Diferenças que não dá para evitar:
//! - `ToolCatalogo` não tem campos para `annotations` (readOnlyHint, idempotentHint), `tags` e
//!   `aprovacao` do plugin; esses ficam de fora da definição.

use std::path::PathBuf;

use ai_ecosystem_core::catalogo::ToolCatalogo;
use serde_json::{json, Map, Value};

use crate::cofre::IndiceCofre;
use crate::conteudo::ExtratorConteudo;
use crate::exclusao::PASTA_CONFIG;
use crate::extensoes::{
    eh_caminho_absoluto, eh_pedido_universal, parse_extensoes, tipo_do_arquivo, TipoArquivo,
};
use crate::externas::PastasIndexadas;
use crate::formato::{
    enxugar, error_result, json_result, ripgrep_result, section_result, Achado, Payload,
};
use crate::motor::{MotorNotas, ParamsBusca, ParamsLerNota};
use crate::protecao::Redator;
use crate::tabela::{read_table, ParamsTabela};
use crate::texto::{aparar_js, normalizar, normalizar_limite, texto_seguro};
use crate::universal::{
    find_universal, get_section_universal, search_universal, ContextoUniversal,
    ParamsFindUniversal, ParamsLeituraUniversal, ParamsSearchUniversal,
};

/// Id do módulo, igual ao module_id do plugin.
pub const MODULO: &str = "ai-vault-search";

/// Máximo padrão do `limite` (o `normalizarLimite` do plugin).
const LIMITE_MAXIMO: usize = 200;

/// Mínimo, em caracteres, do texto de seção que uma resposta mostra antes de paginar.
const LIMITE_UTIL_MINIMO: usize = 4000;
/// Folga que a resposta reserva para o cabeçalho e as dicas.
const FOLGA_RESPOSTA: usize = 2000;

/// Dados de que os handlers precisam.
pub struct ContextoTools<'a> {
    pub indice: &'a IndiceCofre,
    /// Pastas fora do índice, relativas ao cofre.
    pub excluidas: &'a [String],
    pub extrator: &'a ExtratorConteudo,
    /// Pastas de projeto para ampliar buscas vazias.
    pub pastas_projeto: &'a [PathBuf],
    /// Limite, em caracteres, do texto de uma resposta de tool.
    pub limite_resposta: usize,
    /// Pastas indexadas do app (AIE-9).
    pub indexadas: Option<&'a PastasIndexadas>,
    /// Redator opcional de valores do cofre de segredos.
    pub redator: Option<&'a Redator>,
}

impl ContextoTools<'_> {
    fn motor(&self) -> MotorNotas<'_> {
        MotorNotas::com_redator(self.indice, self.excluidas, self.redator)
    }

    fn universal(&self) -> ContextoUniversal<'_> {
        ContextoUniversal {
            pasta_cofre: self.indice.pasta_cofre(),
            excluidas: self.excluidas,
            extrator: self.extrator,
            config_dir: PASTA_CONFIG,
            indexadas: self.indexadas,
            redator: self.redator,
        }
    }
}

// ---------------------------------------------------------------------------
// Escopo da busca: cofre, pastas indexadas ou tudo (AIE-9)
// ---------------------------------------------------------------------------

/// Onde `search`, `find` e `get_section` procuram quando não há `pasta` absoluta.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Alcance {
    /// Só o cofre (padrão, como antes).
    Cofre,
    /// Só as pastas indexadas.
    Indexadas,
    /// O cofre e as pastas indexadas.
    Tudo,
}

impl Alcance {
    fn como_texto(self) -> &'static str {
        match self {
            Alcance::Cofre => "vault",
            Alcance::Indexadas => "indexed",
            Alcance::Tudo => "all",
        }
    }
}

/// Lê `escopo` (ou `scope`): vault/cofre, indexed/indexadas/external, all/tudo.
fn ler_alcance(args: &Value) -> Result<Alcance, String> {
    let valor = para_texto_opcional(primeiro_presente(args, ["escopo", "scope"]), "escopo")?;
    let Some(valor) = valor else {
        return Ok(Alcance::Cofre);
    };
    match aparar_js(&valor).to_lowercase().as_str() {
        "" | "vault" | "cofre" => Ok(Alcance::Cofre),
        "indexed" | "indexadas" | "external" | "externas" => Ok(Alcance::Indexadas),
        "all" | "tudo" | "todos" => Ok(Alcance::Tudo),
        _ => Err(erro_arg("'escopo' deve ser 'vault', 'indexed' ou 'all'")),
    }
}

/// Dica quando o escopo pede pastas indexadas e não há nenhuma.
const DICA_SEM_INDEXADAS: &str =
    "Nenhuma pasta indexada. Adicione pastas em Configurações > Pastas indexadas no app.";

/// Raízes das pastas indexadas; com `pasta` relativa, a subpasta dela em cada raiz.
fn raizes_indexadas(ctx: &ContextoTools, pasta: Option<&str>) -> Vec<String> {
    let sub = pasta
        .map(|p| {
            aparar_js(p)
                .replace('\\', "/")
                .trim_matches('/')
                .to_string()
        })
        .filter(|p| !p.is_empty() && p != ".");
    ctx.indexadas
        .map(PastasIndexadas::raizes)
        .unwrap_or_default()
        .into_iter()
        .map(|raiz| match &sub {
            Some(sub) => format!("{}/{sub}", raiz.trim_end_matches('/')),
            None => raiz,
        })
        .collect()
}

/// Junta respostas de várias fontes, na ordem, aplica `offset` e `limite` e soma os totais.
/// Com `por_pontos`, ordena pelo campo `pontos` (maior primeiro), mantendo a ordem nos empates.
fn juntar_payloads(
    consulta: Map<String, Value>,
    payloads: Vec<Payload>,
    limite: usize,
    offset: usize,
    por_pontos: bool,
) -> Payload {
    let mut resultados: Vec<Achado> = Vec::new();
    let mut total = 0;
    let mut tempo_ms = 0;
    let mut truncado = false;
    let mut dicas: Vec<String> = Vec::new();
    for p in payloads {
        total += p.total;
        tempo_ms += p.tempo_ms;
        truncado |= p.truncado == Some(true);
        for d in p.dicas {
            if !dicas.contains(&d) {
                dicas.push(d);
            }
        }
        resultados.extend(p.resultados);
    }
    if por_pontos {
        let pontos = |a: &Achado| a.get("pontos").and_then(Value::as_f64).unwrap_or(0.0);
        resultados.sort_by(|a, b| {
            pontos(b)
                .partial_cmp(&pontos(a))
                .unwrap_or(std::cmp::Ordering::Equal)
        });
    }
    let disponiveis = resultados.len();
    let pagina: Vec<Achado> = resultados.into_iter().skip(offset).take(limite).collect();
    let restantes = disponiveis.saturating_sub(offset.saturating_add(pagina.len()));
    Payload {
        consulta,
        total: total.max(pagina.len()),
        tempo_ms,
        resultados: pagina,
        truncado: truncado.then_some(true),
        restantes: (restantes > 0).then_some(restantes),
        dicas,
        estatisticas: None,
    }
}

/// Consulta comum das buscas nas pastas indexadas.
fn consulta_indexadas(acao: &str, alcance: Alcance) -> Map<String, Value> {
    let mut consulta = Map::new();
    consulta.insert("acao".into(), json!(acao));
    consulta.insert("escopo".into(), json!(alcance.como_texto()));
    consulta.insert(
        "indice".into(),
        json!(crate::universal::FONTE_PASTAS_INDEXADAS),
    );
    consulta
}

/// Resposta vazia com uma dica.
fn payload_vazio(consulta: Map<String, Value>, dica: &str) -> Payload {
    Payload {
        consulta,
        dicas: vec![dica.to_string()],
        ..Payload::default()
    }
}

// ---------------------------------------------------------------------------
// Conversão de argumentos
// ---------------------------------------------------------------------------

/// Erro de argumento, no texto que o `String(err)` do JavaScript dá para um `Error`.
fn erro_arg(mensagem: &str) -> String {
    format!("Error: {mensagem}")
}

/// Lista de textos: ausente vale `None`, texto único vira lista de um; números viram texto.
fn para_lista_strings(valor: Option<&Value>, campo: &str) -> Result<Option<Vec<String>>, String> {
    match valor {
        None | Some(Value::Null) => Ok(None),
        Some(Value::String(s)) => Ok(Some(vec![s.clone()])),
        Some(Value::Array(itens)) => {
            let mut saida = Vec::new();
            for item in itens {
                match item {
                    Value::String(s) => saida.push(s.clone()),
                    Value::Number(_) => saida.push(texto_seguro(item)),
                    _ => {
                        return Err(erro_arg(&format!(
                            "Invalid arguments: \"{campo}\" items must be strings."
                        )))
                    }
                }
            }
            Ok(Some(saida))
        }
        Some(_) => Err(erro_arg(&format!(
            "Invalid arguments: \"{campo}\" must be an array of strings or a string."
        ))),
    }
}

/// Texto opcional: ausente vale `None`; outro tipo que não texto é erro.
fn para_texto_opcional(valor: Option<&Value>, campo: &str) -> Result<Option<String>, String> {
    match valor {
        None | Some(Value::Null) => Ok(None),
        Some(Value::String(s)) => Ok(Some(s.clone())),
        Some(_) => Err(erro_arg(&format!(
            "Invalid arguments: \"{campo}\" must be of type string."
        ))),
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum TipoListagem {
    Arquivos,
    Pastas,
    Ambos,
}

impl TipoListagem {
    fn como_texto(self) -> &'static str {
        match self {
            TipoListagem::Arquivos => "arquivos",
            TipoListagem::Pastas => "pastas",
            TipoListagem::Ambos => "ambos",
        }
    }
}

/// 'tipo' de list_files: ausente vale 'arquivos' (comportamento antigo); outro valor é erro.
fn para_tipo_listagem(valor: Option<&Value>) -> Result<TipoListagem, String> {
    match valor {
        None | Some(Value::Null) => Ok(TipoListagem::Arquivos),
        Some(Value::String(s)) if s.is_empty() || s == "arquivos" => Ok(TipoListagem::Arquivos),
        Some(Value::String(s)) if s == "pastas" => Ok(TipoListagem::Pastas),
        Some(Value::String(s)) if s == "ambos" => Ok(TipoListagem::Ambos),
        Some(_) => Err(erro_arg(
            "Invalid arguments: \"tipo\" must be one of \"arquivos\", \"pastas\" or \"ambos\".",
        )),
    }
}

/// Extensão em minúsculas do último segmento do caminho; vazia quando não há.
fn extensao_do(caminho: &str) -> String {
    let nome = caminho.rsplit(['\\', '/']).next().unwrap_or("");
    match nome.rfind('.') {
        Some(i) => nome[i + 1..].to_lowercase(),
        None => String::new(),
    }
}

/// `Number(texto)` do JavaScript: vazio vale 0, aceita hexadecimal, binário, octal e `Infinity`;
/// qualquer outra coisa que não seja um número decimal vale NaN.
fn texto_para_numero(texto: &str) -> f64 {
    let t = aparar_js(texto);
    if t.is_empty() {
        return 0.0;
    }
    let (sinal, sem_sinal) = match t.strip_prefix('-') {
        Some(resto) => (-1.0, resto),
        None => (1.0, t.strip_prefix('+').unwrap_or(t)),
    };
    if sem_sinal == "Infinity" {
        return sinal * f64::INFINITY;
    }
    // Os prefixos 0x, 0b e 0o não aceitam sinal.
    let com_prefixo = |p: [&str; 2], base: u32| -> Option<f64> {
        let digitos = p.iter().find_map(|prefixo| t.strip_prefix(prefixo))?;
        u64::from_str_radix(digitos, base).ok().map(|n| n as f64)
    };
    for (prefixos, base) in [(["0x", "0X"], 16), (["0b", "0B"], 2), (["0o", "0O"], 8)] {
        if t.starts_with(prefixos[0]) || t.starts_with(prefixos[1]) {
            return com_prefixo(prefixos, base).unwrap_or(f64::NAN);
        }
    }
    // O parser do Rust aceita "inf" e "nan"; o JavaScript não.
    if !sem_sinal
        .chars()
        .all(|c| c.is_ascii_digit() || matches!(c, '.' | 'e' | 'E' | '+' | '-'))
    {
        return f64::NAN;
    }
    sem_sinal.parse::<f64>().map_or(f64::NAN, |n| sinal * n)
}

/// `Number(valor)` do JavaScript para o que um argumento numérico recebe: número, texto e
/// booleano. Ausente e `null` valem `None` (o `?? padrão` do plugin); lista e objeto valem NaN.
fn para_numero_js(valor: Option<&Value>) -> Option<f64> {
    match valor? {
        Value::Null => None,
        Value::Number(n) => Some(n.as_f64().unwrap_or(f64::NAN)),
        Value::String(s) => Some(texto_para_numero(s)),
        Value::Bool(b) => Some(f64::from(u8::from(*b))),
        _ => Some(f64::NAN),
    }
}

/// Inteiro de um argumento numérico, como o plugin o usa (`Math.floor`, `Math.max`, `Math.min`
/// e `slice` convertem o texto numérico). Texto não numérico vale `None`, como se faltasse.
/// Fracionário perde a parte decimal: o motor só guarda inteiros, então o 2.5 que o plugin
/// devolve na consulta sai como 2 (o conteúdo lido é o mesmo).
fn numero(valor: Option<&Value>) -> Option<i64> {
    let f = para_numero_js(valor)?;
    if f.is_nan() {
        None
    } else {
        Some(f.floor() as i64)
    }
}

/// `offset`: o plugin faz `Math.max(0, Math.floor(offset ?? 0))`, e com texto não numérico o
/// resultado é NaN, que pula tudo e devolve a página vazia.
fn numero_offset(valor: Option<&Value>) -> Option<i64> {
    match para_numero_js(valor) {
        Some(f) if f.is_nan() => Some(i64::MAX),
        _ => numero(valor),
    }
}

/// Inteiro só quando o argumento é um número JSON (o `typeof x === "number"` do plugin).
fn so_numero(valor: Option<&Value>) -> Option<i64> {
    match valor? {
        Value::Number(_) => numero(valor),
        _ => None,
    }
}

/// O argumento vale `true` (`args.x === true`).
fn eh_true(args: &Value, campo: &str) -> bool {
    args.get(campo) == Some(&Value::Bool(true))
}

/// O argumento não vale `false` (`args.x !== false`).
fn nao_eh_false(args: &Value, campo: &str) -> bool {
    args.get(campo) != Some(&Value::Bool(false))
}

/// Primeiro valor não nulo entre os campos (o `a ?? b` do JavaScript).
fn primeiro_presente<'a>(args: &'a Value, campos: [&str; 2]) -> Option<&'a Value> {
    campos
        .iter()
        .filter_map(|c| args.get(*c))
        .find(|v| !v.is_null())
}

fn limite_i64(limite: usize) -> i64 {
    i64::try_from(limite).unwrap_or(i64::MAX)
}

/// Compacto: padrão ligado, salvo detalhe (ou ler, na busca); `compacto` explícito manda.
fn usar_compacto(args: &Value, padrao: bool) -> bool {
    match args.get("compacto") {
        None => padrao,
        Some(v) => *v == Value::Bool(true),
    }
}

// ---------------------------------------------------------------------------
// Ampliação para as pastas de projeto
// ---------------------------------------------------------------------------

/// Pastas de projeto que existem, na ordem configurada.
fn pastas_existentes(pastas: &[PathBuf]) -> Vec<&PathBuf> {
    pastas.iter().filter(|p| p.is_dir()).collect()
}

/// Nomes das pastas, separados por vírgula.
fn nomes_das_pastas(pastas: &[&PathBuf]) -> String {
    pastas
        .iter()
        .map(|p| {
            p.file_name().map_or_else(
                || p.display().to_string(),
                |n| n.to_string_lossy().to_string(),
            )
        })
        .collect::<Vec<_>>()
        .join(", ")
}

/// Junta os resultados das pastas, na ordem, até o limite. `None` quando nenhuma trouxe resultado.
/// A dica de ampliação vai como primeira dica; as demais dicas das pastas vêm depois, sem repetir.
fn combinar_ampliacao(payloads: Vec<Payload>, limite: usize, dica: String) -> Option<Payload> {
    let consulta = payloads
        .iter()
        .find(|p| !p.resultados.is_empty())?
        .consulta
        .clone();
    let mut resultados: Vec<Achado> = Vec::new();
    let mut total = 0;
    let mut restantes = 0;
    let mut tempo_ms = 0;
    let mut truncado = false;
    let mut dicas = vec![dica];
    for p in payloads {
        total += p.total;
        restantes += p.restantes.unwrap_or(0);
        tempo_ms += p.tempo_ms;
        truncado |= p.truncado == Some(true);
        for d in p.dicas {
            if !dicas.contains(&d) {
                dicas.push(d);
            }
        }
        resultados.extend(p.resultados);
    }
    if resultados.len() > limite {
        restantes += resultados.len() - limite;
        resultados.truncate(limite);
    }
    Some(Payload {
        consulta,
        total,
        tempo_ms,
        resultados,
        truncado: truncado.then_some(true),
        restantes: (restantes > 0).then_some(restantes),
        dicas,
        estatisticas: None,
    })
}

/// Find sem nada no cofre: busca o mesmo nome em cada pasta de projeto.
fn ampliar_find(
    ctx: &ContextoTools,
    query: &str,
    limite: usize,
    offset: Option<i64>,
) -> Option<Payload> {
    let pastas = pastas_existentes(ctx.pastas_projeto);
    if pastas.is_empty() {
        return None;
    }
    let universal = ctx.universal();
    let payloads: Vec<Payload> = pastas
        .iter()
        .map(|pasta| {
            find_universal(
                &ParamsFindUniversal {
                    query: query.to_string(),
                    extensoes: Vec::new(),
                    pasta: Some(pasta.to_string_lossy().to_string()),
                    limite,
                    offset,
                    incluir_ocultas: false,
                    max_arquivos: None,
                },
                &universal,
            )
        })
        .collect();
    let dica = format!(
        "Nada no cofre; ampliei a busca para as pastas de projeto: {}.",
        nomes_das_pastas(&pastas)
    );
    combinar_ampliacao(payloads, limite, dica)
}

/// Search sem nenhuma nota no cofre: busca os termos em cada pasta de projeto.
fn ampliar_search(ctx: &ContextoTools, termos: &[String], limite: usize) -> Option<Payload> {
    let pastas = pastas_existentes(ctx.pastas_projeto);
    if pastas.is_empty() {
        return None;
    }
    let universal = ctx.universal();
    let payloads: Vec<Payload> = pastas
        .iter()
        .map(|pasta| {
            search_universal(
                &ParamsSearchUniversal {
                    termos: termos.to_vec(),
                    extensoes: Vec::new(),
                    pasta: Some(pasta.to_string_lossy().to_string()),
                    recursivo: true,
                    limite,
                    offset: None,
                    incluir_ocultas: false,
                },
                &universal,
            )
        })
        .collect();
    let dica = format!(
        "Nenhuma nota casou no cofre; ampliei a busca para as pastas de projeto: {}.",
        nomes_das_pastas(&pastas)
    );
    combinar_ampliacao(payloads, limite, dica)
}

// ---------------------------------------------------------------------------
// Paginação de seções longas
// ---------------------------------------------------------------------------

/// Quantos caracteres de texto uma leitura mostra antes de paginar.
fn limite_util(limite_resposta: usize) -> usize {
    LIMITE_UTIL_MINIMO.max(limite_resposta.saturating_sub(FOLGA_RESPOSTA))
}

/// Primeiro campo numérico presente entre os dados (linha de início da leitura).
fn primeiro_numero(achado: &Achado, campos: &[&str]) -> Option<u64> {
    campos
        .iter()
        .find_map(|c| achado.get(*c).and_then(Value::as_u64))
}

/// Corta o conteúdo do resultado se passar do limite útil. Devolve a dica de continuação.
/// Resultados sem número de linha (página de PDF) ficam como estão.
fn paginar_resultado(achado: &mut Achado, limite_util: usize) -> Option<String> {
    let conteudo = achado.get("conteudo")?.as_str()?.to_string();
    if conteudo.chars().count() <= limite_util {
        return None;
    }
    let primeira = primeiro_numero(achado, &["linha_inicio", "linha", "secao_linha"])?;

    // Byte onde termina o que cabe no limite; corta na última quebra de linha que cabe. Sem
    // nenhuma quebra (uma linha só maior que o limite), corta no próprio limite.
    let fim_do_limite = conteudo
        .char_indices()
        .nth(limite_util)
        .map_or(conteudo.len(), |(i, _)| i);
    let corte = if conteudo[fim_do_limite..].starts_with('\n') {
        fim_do_limite
    } else {
        conteudo[..fim_do_limite]
            .rfind('\n')
            .unwrap_or(fim_do_limite)
    };
    let mostrado = &conteudo[..corte];

    let linhas_mostradas = mostrado.split('\n').count() as u64;
    let linhas_do_conteudo = conteudo.split('\n').count() as u64;
    let ultima_mostrada = primeira + linhas_mostradas - 1;
    let mut ultima = primeira + linhas_do_conteudo - 1;
    if let Some(fim) = achado.get("linha_fim").and_then(Value::as_u64) {
        ultima = ultima.max(fim);
    }

    achado.insert("conteudo".into(), json!(mostrado));
    if achado.contains_key("linha_fim") {
        achado.insert("linha_fim".into(), json!(ultima_mostrada));
    }
    Some(format!(
        "Seção longa: mostrei as linhas {primeira} a {ultima_mostrada} de {ultima}. Continue com linha_inicio={} para ler o resto.",
        ultima_mostrada + 1
    ))
}

/// Pagina os resultados do payload e acrescenta as dicas de continuação.
fn paginar_secoes(payload: &mut Payload, limite_resposta: usize) {
    let limite = limite_util(limite_resposta);
    let mut novas = Vec::new();
    for achado in &mut payload.resultados {
        if let Some(dica) = paginar_resultado(achado, limite) {
            novas.push(dica);
        }
    }
    payload.dicas.extend(novas);
}

// ---------------------------------------------------------------------------
// Handlers
// ---------------------------------------------------------------------------

/// Busca no cofre (ou na pasta absoluta pedida), como antes do escopo. Devolve a resposta e se
/// os trechos devem ser agrupados por arquivo.
fn buscar_padrao(
    args: &Value,
    ctx: &ContextoTools,
    ampliar: bool,
) -> Result<(Payload, bool), String> {
    let termos = para_lista_strings(args.get("termos"), "termos")?;
    let lista_ext = para_lista_strings(args.get("extensoes"), "extensoes")?;
    let extensao = para_texto_opcional(args.get("extensao"), "extensao")?;
    let exts = parse_extensoes(&lista_ext.unwrap_or_default(), extensao.as_deref());
    let pasta = para_texto_opcional(args.get("pasta"), "pasta")?;
    let detalhe = eh_true(args, "detalhe");
    let limite = normalizar_limite(args.get("limite"), 10, LIMITE_MAXIMO);
    let offset = numero_offset(args.get("offset"));

    let payload;
    // Só a busca universal agrupa os trechos por arquivo.
    let mut agrupar = false;
    if eh_pedido_universal(pasta.as_deref(), &exts) {
        agrupar = true;
        payload = search_universal(
            &ParamsSearchUniversal {
                termos: termos.unwrap_or_default(),
                extensoes: exts,
                pasta,
                recursivo: nao_eh_false(args, "recursivo"),
                limite,
                offset,
                incluir_ocultas: eh_true(args, "incluir_ocultas"),
            },
            &ctx.universal(),
        );
    } else {
        let cabecalho = para_texto_opcional(args.get("cabecalho"), "cabecalho")?;
        let tag = para_texto_opcional(args.get("tag"), "tag")?;
        let filhas = para_texto_opcional(args.get("filhas"), "filhas")?;
        let arvore = para_texto_opcional(args.get("arvore"), "arvore")?;
        let backlinks = para_texto_opcional(args.get("backlinks"), "backlinks")?;
        let prop = para_lista_strings(args.get("prop"), "prop")?;
        let nota = para_texto_opcional(args.get("nota"), "nota")?;
        let titulo = para_texto_opcional(args.get("titulo"), "titulo")?;
        let termos = termos.unwrap_or_default();
        let params = ParamsBusca {
            acao: Some("buscar".to_string()),
            pasta,
            extensao,
            recursivo: eh_true(args, "recursivo"),
            cabecalho,
            termos: termos.clone(),
            tag,
            filhas,
            arvore,
            profundidade: numero(args.get("profundidade")),
            backlinks,
            prop: prop.unwrap_or_default(),
            nota,
            titulo,
            secao: nao_eh_false(args, "secao"),
            detalhe,
            limite: Some(limite_i64(limite)),
            offset,
            sinonimos: eh_true(args, "sinonimos"),
            exato: eh_true(args, "exato"),
            incluir_invalidados: eh_true(args, "incluir_invalidados"),
            ler: eh_true(args, "ler"),
            linha_inicio: numero(args.get("linha_inicio")),
            linha_fim: numero(args.get("linha_fim")),
            ..ParamsBusca::default()
        };
        let do_cofre = ctx.motor().buscar(&params);
        let ampliada = if do_cofre.total == 0 && !termos.is_empty() && ampliar {
            ampliar_search(ctx, &termos, limite)
        } else {
            None
        };
        payload = match ampliada {
            Some(p) => {
                agrupar = true;
                p
            }
            None => do_cofre,
        };
    }
    Ok((payload, agrupar))
}

/// Busca de termos nas pastas indexadas (cada raiz pelo índice dela).
fn buscar_nas_indexadas(
    args: &Value,
    ctx: &ContextoTools,
    alcance: Alcance,
) -> Result<Payload, String> {
    let termos = para_lista_strings(args.get("termos"), "termos")?.unwrap_or_default();
    let lista_ext = para_lista_strings(args.get("extensoes"), "extensoes")?;
    let extensao = para_texto_opcional(args.get("extensao"), "extensao")?;
    let exts = parse_extensoes(&lista_ext.unwrap_or_default(), extensao.as_deref());
    let pasta = para_texto_opcional(args.get("pasta"), "pasta")?;
    let limite = normalizar_limite(args.get("limite"), 10, LIMITE_MAXIMO);
    let offset = usize::try_from(numero_offset(args.get("offset")).unwrap_or(0).max(0))
        .unwrap_or(usize::MAX);
    let mut consulta = consulta_indexadas("buscar", alcance);
    consulta.insert("termos".into(), json!(termos));
    let raizes = raizes_indexadas(ctx, pasta.as_deref());
    if raizes.is_empty() {
        return Ok(payload_vazio(consulta, DICA_SEM_INDEXADAS));
    }
    let universal = ctx.universal();
    let payloads: Vec<Payload> = raizes
        .into_iter()
        .map(|raiz| {
            search_universal(
                &ParamsSearchUniversal {
                    termos: termos.clone(),
                    extensoes: exts.clone(),
                    pasta: Some(raiz),
                    recursivo: nao_eh_false(args, "recursivo"),
                    limite: limite.saturating_add(offset),
                    offset: None,
                    incluir_ocultas: eh_true(args, "incluir_ocultas"),
                },
                &universal,
            )
        })
        .collect();
    Ok(juntar_payloads(consulta, payloads, limite, offset, false))
}

fn buscar_interno(args: &Value, ctx: &ContextoTools) -> Result<Value, String> {
    let alcance = ler_alcance(args)?;
    let detalhe = eh_true(args, "detalhe");
    let pasta = para_texto_opcional(args.get("pasta"), "pasta")?;
    let pasta_absoluta = pasta
        .as_deref()
        .is_some_and(|p| eh_caminho_absoluto(aparar_js(p)));
    let (payload, agrupar) = match alcance {
        Alcance::Cofre => buscar_padrao(args, ctx, true)?,
        _ if pasta_absoluta => buscar_padrao(args, ctx, true)?,
        Alcance::Indexadas => (buscar_nas_indexadas(args, ctx, alcance)?, true),
        Alcance::Tudo => {
            let (do_cofre, _) = buscar_padrao(args, ctx, false)?;
            let externo = buscar_nas_indexadas(args, ctx, alcance)?;
            let limite = normalizar_limite(args.get("limite"), 10, LIMITE_MAXIMO);
            let consulta = externo.consulta.clone();
            (
                juntar_payloads(consulta, vec![do_cofre, externo], limite, 0, false),
                false,
            )
        }
    };

    // Compacto por padrão; detalhe e ler precisam dos campos do JSON, e compacto: false força JSON.
    let compacto = usar_compacto(args, !detalhe && !eh_true(args, "ler"));
    if compacto {
        return Ok(ripgrep_result(&payload, ctx.redator));
    }
    Ok(json_result(
        &enxugar(&payload, detalhe, agrupar, ctx.redator),
        ctx.redator,
    ))
}

/// Busca por nome nas pastas indexadas (cada raiz pelo índice dela), ordenada por pontos.
fn achar_nas_indexadas(
    args: &Value,
    ctx: &ContextoTools,
    alcance: Alcance,
    query: &str,
) -> Result<Payload, String> {
    let exts = parse_extensoes(
        &para_lista_strings(args.get("extensoes"), "extensoes")?.unwrap_or_default(),
        None,
    );
    let pasta = para_texto_opcional(args.get("pasta"), "pasta")?;
    let limite = normalizar_limite(args.get("limite"), 10, LIMITE_MAXIMO);
    let offset = usize::try_from(numero_offset(args.get("offset")).unwrap_or(0).max(0))
        .unwrap_or(usize::MAX);
    let mut consulta = consulta_indexadas("buscar_rapida", alcance);
    consulta.insert("query".into(), json!(query));
    let raizes = raizes_indexadas(ctx, pasta.as_deref());
    if raizes.is_empty() {
        return Ok(payload_vazio(consulta, DICA_SEM_INDEXADAS));
    }
    let universal = ctx.universal();
    let payloads: Vec<Payload> = raizes
        .into_iter()
        .map(|raiz| {
            find_universal(
                &ParamsFindUniversal {
                    query: query.to_string(),
                    extensoes: exts.clone(),
                    pasta: Some(raiz),
                    limite: limite.saturating_add(offset),
                    offset: None,
                    incluir_ocultas: eh_true(args, "incluir_ocultas"),
                    max_arquivos: None,
                },
                &universal,
            )
        })
        .collect();
    let tem_consulta = !aparar_js(query).is_empty();
    Ok(juntar_payloads(
        consulta,
        payloads,
        limite,
        offset,
        tem_consulta,
    ))
}

fn achar_interno(args: &Value, ctx: &ContextoTools) -> Result<Value, String> {
    let alcance = ler_alcance(args)?;
    let query = match para_texto_opcional(args.get("query"), "query")?.filter(|q| !q.is_empty()) {
        Some(q) => q,
        None => para_texto_opcional(args.get("padrao"), "padrao")?.unwrap_or_default(),
    };
    let exts = parse_extensoes(
        &para_lista_strings(args.get("extensoes"), "extensoes")?.unwrap_or_default(),
        None,
    );
    let pasta = para_texto_opcional(args.get("pasta"), "pasta")?;
    let detalhe = eh_true(args, "detalhe");
    let limite = normalizar_limite(args.get("limite"), 10, LIMITE_MAXIMO);
    let offset = numero_offset(args.get("offset"));

    let pasta_absoluta = pasta
        .as_deref()
        .is_some_and(|p| eh_caminho_absoluto(aparar_js(p)));
    let payload = if alcance == Alcance::Indexadas && !pasta_absoluta {
        achar_nas_indexadas(args, ctx, alcance, &query)?
    } else if eh_pedido_universal(pasta.as_deref(), &exts) {
        find_universal(
            &ParamsFindUniversal {
                query: query.clone(),
                extensoes: exts,
                pasta,
                limite,
                offset,
                incluir_ocultas: eh_true(args, "incluir_ocultas"),
                max_arquivos: None,
            },
            &ctx.universal(),
        )
    } else {
        let tag = para_texto_opcional(args.get("tag"), "tag")?;
        let do_cofre = ctx.motor().find_notes(&ParamsBusca {
            query: Some(query.clone()),
            pasta,
            tag,
            limite: Some(limite_i64(limite)),
            offset,
            ..ParamsBusca::default()
        });
        if do_cofre.total == 0 && !aparar_js(&query).is_empty() && alcance == Alcance::Cofre {
            ampliar_find(ctx, &query, limite, offset).unwrap_or(do_cofre)
        } else {
            do_cofre
        }
    };
    let payload = if alcance == Alcance::Tudo && !pasta_absoluta {
        let externo = achar_nas_indexadas(args, ctx, alcance, &query)?;
        let consulta = externo.consulta.clone();
        juntar_payloads(consulta, vec![payload, externo], limite, 0, false)
    } else {
        payload
    };

    // Compacto por padrão; detalhe precisa dos campos do JSON, e compacto: false força JSON.
    if usar_compacto(args, !detalhe) {
        return Ok(ripgrep_result(&payload, ctx.redator));
    }
    Ok(json_result(
        &enxugar(&payload, detalhe, false, ctx.redator),
        ctx.redator,
    ))
}

fn listar_pastas_interno(args: &Value, ctx: &ContextoTools) -> Result<Value, String> {
    let pasta = para_texto_opcional(args.get("pasta"), "pasta")?.unwrap_or_default();
    let payload = ctx.motor().buscar(&ParamsBusca {
        acao: Some("listar_pastas".to_string()),
        pasta: Some(pasta),
        recursivo: eh_true(args, "recursivo"),
        ..ParamsBusca::default()
    });
    Ok(json_result(&payload.para_valor(), ctx.redator))
}

fn listar_arquivos_interno(args: &Value, ctx: &ContextoTools) -> Result<Value, String> {
    let tipo = para_tipo_listagem(args.get("tipo"))?;
    let pasta = para_texto_opcional(args.get("pasta"), "pasta")?.unwrap_or_default();
    let filtro = para_texto_opcional(args.get("filtro"), "filtro")?;
    let recursivo = eh_true(args, "recursivo");
    let limite = normalizar_limite(args.get("limite"), 50, LIMITE_MAXIMO);
    let motor = ctx.motor();

    // `extensao` vazia vale "md".
    let listar_arquivos = |pasta: &str| -> Result<Payload, String> {
        let extensao = para_texto_opcional(args.get("extensao"), "extensao")?
            .filter(|e| !e.is_empty())
            .unwrap_or_else(|| "md".to_string());
        Ok(motor.buscar(&ParamsBusca {
            acao: Some("listar_arquivos".to_string()),
            pasta: Some(pasta.to_string()),
            extensao: Some(extensao),
            filtro: filtro.clone(),
            recursivo,
            limite: Some(limite_i64(limite)),
            ..ParamsBusca::default()
        }))
    };

    if tipo == TipoListagem::Arquivos {
        let payload = listar_arquivos(&pasta)?;
        return Ok(json_result(&payload.para_valor(), ctx.redator));
    }

    // 'pastas' e 'ambos': as pastas vêm da ação listar_pastas, com o filtro por nome e o limite
    // aplicados aqui.
    let pastas_brutas = motor.buscar(&ParamsBusca {
        acao: Some("listar_pastas".to_string()),
        pasta: Some(pasta.clone()),
        recursivo,
        ..ParamsBusca::default()
    });
    let filtro_norm = filtro
        .as_deref()
        .filter(|f| !f.is_empty())
        .map(normalizar)
        .unwrap_or_default();
    let pastas: Vec<Achado> = if filtro_norm.is_empty() {
        pastas_brutas.resultados.clone()
    } else {
        pastas_brutas
            .resultados
            .iter()
            .filter(|p| {
                let nome = p.get("nome").and_then(Value::as_str).unwrap_or("");
                normalizar(nome).contains(&filtro_norm)
            })
            .cloned()
            .collect()
    };
    let como_valores = |lista: &[Achado]| -> Vec<Value> {
        lista.iter().map(|a| Value::Object(a.clone())).collect()
    };

    if tipo == TipoListagem::Pastas {
        let Value::Object(mut saida) = pastas_brutas.para_valor() else {
            return Ok(json_result(&Value::Null, ctx.redator));
        };
        let mut consulta = pastas_brutas.consulta.clone();
        consulta.insert("tipo".into(), json!(tipo.como_texto()));
        saida.insert("consulta".into(), Value::Object(consulta));
        saida.insert("total".into(), json!(pastas.len()));
        let fatia: Vec<Achado> = pastas.iter().take(limite).cloned().collect();
        saida.insert("resultados".into(), Value::Array(como_valores(&fatia)));
        return Ok(json_result(&Value::Object(saida), ctx.redator));
    }

    let arquivos_brutos = listar_arquivos(&pasta)?;
    let mut dicas: Vec<String> = Vec::new();
    for d in pastas_brutas
        .dicas
        .iter()
        .chain(arquivos_brutos.dicas.iter())
    {
        if !dicas.contains(d) {
            dicas.push(d.clone());
        }
    }
    let mut consulta = arquivos_brutos.consulta.clone();
    consulta.insert("tipo".into(), json!(tipo.como_texto()));
    let juntos: Vec<Achado> = pastas
        .iter()
        .chain(arquivos_brutos.resultados.iter())
        .take(limite)
        .cloned()
        .collect();
    let mut saida = Map::new();
    saida.insert("consulta".into(), Value::Object(consulta));
    saida.insert("total".into(), json!(pastas.len() + arquivos_brutos.total));
    saida.insert(
        "tempo_ms".into(),
        json!(pastas_brutas.tempo_ms + arquivos_brutos.tempo_ms),
    );
    saida.insert("resultados".into(), Value::Array(como_valores(&juntos)));
    if !dicas.is_empty() {
        saida.insert("dicas".into(), json!(dicas));
    }
    Ok(json_result(&Value::Object(saida), ctx.redator))
}

fn listar_tags_interno(args: &Value, ctx: &ContextoTools) -> Result<Value, String> {
    let prefixo = para_texto_opcional(args.get("prefixo"), "prefixo")?;
    let limite_arg = args.get("limite");
    let limite = if limite_arg.and_then(Value::as_f64) == Some(0.0) {
        0
    } else {
        normalizar_limite(limite_arg, 50, LIMITE_MAXIMO)
    };
    let resultado = ctx
        .motor()
        .listar_tags(prefixo.as_deref(), Some(limite_i64(limite)));

    let total = resultado.get("total").and_then(Value::as_u64).unwrap_or(0);
    let restantes = resultado
        .get("restantes")
        .and_then(Value::as_u64)
        .unwrap_or(0);
    let mut dicas: Vec<String> = Vec::new();
    if total == 0 {
        dicas.push(match prefixo.as_deref().filter(|p| !p.is_empty()) {
            Some(p) => format!(
                "Nenhuma tag começa com \"{p}\". Use list_tags sem prefixo para ver as existentes."
            ),
            None => "O cofre não tem tags nas notas.".to_string(),
        });
    }
    if restantes > 0 {
        dicas.push(format!(
            "Há mais {restantes} tags. Use limite maior ou 0 para todas."
        ));
    }
    let mut saida = resultado;
    if !dicas.is_empty() {
        if let Value::Object(mapa) = &mut saida {
            mapa.insert("dicas".into(), json!(dicas));
        }
    }
    Ok(json_result(&saida, ctx.redator))
}

fn notas_recentes_interno(args: &Value, ctx: &ContextoTools) -> Result<Value, String> {
    let limite = normalizar_limite(args.get("limite"), 10, LIMITE_MAXIMO);
    let pasta = para_texto_opcional(args.get("pasta"), "pasta")?;
    let tag = para_texto_opcional(args.get("tag"), "tag")?;
    let r = ctx
        .motor()
        .notas_recentes(Some(limite_i64(limite)), pasta.as_deref(), tag.as_deref());
    let resultados: Vec<Value> = r
        .resultados
        .iter()
        .map(|x| {
            json!({
                "caminho": x.get("caminho").cloned().unwrap_or(Value::Null),
                "modificada": x.get("modificada").cloned().unwrap_or(Value::Null),
            })
        })
        .collect();
    let mut saida = Map::new();
    saida.insert("total".into(), json!(r.total));
    saida.insert("resultados".into(), Value::Array(resultados));
    if r.total == 0 {
        saida.insert(
            "dicas".into(),
            json!(["Nenhuma nota encontrada com esses filtros. Confira o nome da pasta com list_folders ou o da tag com list_tags."]),
        );
    }
    Ok(json_result(&Value::Object(saida), ctx.redator))
}

/// Onde um `get_section` relativo deve ser lido.
enum AlvoLeitura {
    /// Caminho (relativo ao cofre ou absoluto) a ler como antes.
    Caminho(String),
    /// Resposta pronta (nada achado ou mais de um arquivo casando).
    Resposta(Box<Payload>),
}

/// Resolve um alvo relativo: com `pasta` absoluta, junta os dois; com escopo `indexadas` ou
/// `tudo`, procura o caminho ou o nome nas pastas indexadas (em `tudo`, o cofre vem primeiro).
fn resolver_alvo(
    alvo: String,
    pasta: Option<&str>,
    alcance: Alcance,
    ctx: &ContextoTools,
) -> AlvoLeitura {
    if eh_caminho_absoluto(aparar_js(&alvo)) {
        return AlvoLeitura::Caminho(alvo);
    }
    if let Some(pasta) = pasta.map(aparar_js).filter(|p| eh_caminho_absoluto(p)) {
        let base = pasta.replace('\\', "/");
        let rel = alvo.replace('\\', "/");
        return AlvoLeitura::Caminho(format!(
            "{}/{}",
            base.trim_end_matches('/'),
            rel.trim_start_matches('/')
        ));
    }
    if alcance == Alcance::Cofre {
        return AlvoLeitura::Caminho(alvo);
    }
    if alcance == Alcance::Tudo {
        let normalizado = alvo.replace('\\', "/");
        let no_cofre = ctx.indice.arquivos().contains_key(&normalizado)
            || ctx.indice.resolvedor().resolver(&normalizado, "").is_some();
        if no_cofre {
            return AlvoLeitura::Caminho(alvo);
        }
    }
    let mut consulta = consulta_indexadas("obter_secao", alcance);
    consulta.insert("arquivo".into(), json!(alvo));
    let Some(indexadas) = ctx.indexadas.filter(|i| !i.raizes().is_empty()) else {
        return match alcance {
            Alcance::Tudo => AlvoLeitura::Caminho(alvo),
            _ => AlvoLeitura::Resposta(Box::new(payload_vazio(consulta, DICA_SEM_INDEXADAS))),
        };
    };
    let mut achados = indexadas.resolver(&alvo);
    match achados.len() {
        1 => AlvoLeitura::Caminho(achados.remove(0)),
        0 if alcance == Alcance::Tudo => AlvoLeitura::Caminho(alvo),
        0 => AlvoLeitura::Resposta(Box::new(payload_vazio(
            consulta,
            &format!(
                "Nenhum arquivo '{alvo}' nas pastas indexadas. Confira o nome com find e scope: \"indexed\"."
            ),
        ))),
        n => {
            let lista: Vec<String> = achados.iter().take(10).cloned().collect();
            let mais = if n > 10 {
                format!(" e mais {}", n - 10)
            } else {
                String::new()
            };
            AlvoLeitura::Resposta(Box::new(payload_vazio(
                consulta,
                &format!(
                    "{n} arquivos casam com '{alvo}' nas pastas indexadas: {}{mais}. Informe o caminho completo.",
                    lista.join(", ")
                ),
            )))
        }
    }
}

/// Lê um pedido de get_section; `None` quando não há arquivo nem nota.
fn ler_um(
    a: &Value,
    ctx: &ContextoTools,
    alcance_padrao: Alcance,
) -> Result<Option<Payload>, String> {
    let arquivo = para_texto_opcional(a.get("arquivo"), "arquivo")?;
    let alvo = match &arquivo {
        Some(s) => s.clone(),
        None => para_texto_opcional(a.get("nota"), "nota")?.unwrap_or_default(),
    };
    if alvo.is_empty() {
        return Ok(None);
    }
    let alcance = if a.get("escopo").is_some() || a.get("scope").is_some() {
        ler_alcance(a)?
    } else {
        alcance_padrao
    };
    let pasta = para_texto_opcional(a.get("pasta"), "pasta")?;
    let alvo = match resolver_alvo(alvo, pasta.as_deref(), alcance, ctx) {
        AlvoLeitura::Caminho(c) => c,
        AlvoLeitura::Resposta(p) => return Ok(Some(*p)),
    };
    // O leitor universal cuida de caminhos absolutos (em `arquivo` ou `nota`) e de `arquivo` com
    // extensão conhecida que não seja markdown. Uma nota relativa com ponto no título (ex.:
    // "Plano v1.2") tem tipo "outro" e fica no motor de notas.
    let ext = extensao_do(&alvo);
    let universal = eh_caminho_absoluto(&alvo)
        || (arquivo.is_some()
            && !ext.is_empty()
            && ext != "md"
            && tipo_do_arquivo(&ext) != TipoArquivo::Outro);

    let mut payload = if universal {
        let secao = para_texto_opcional(primeiro_presente(a, ["secao", "cabecalho"]), "secao")?;
        get_section_universal(
            &ParamsLeituraUniversal {
                arquivo: alvo,
                secao,
                linha_inicio: numero(a.get("linha_inicio")),
                linha_fim: numero(a.get("linha_fim")),
                pagina_inicio: numero(a.get("pagina_inicio")),
                pagina_fim: numero(a.get("pagina_fim")),
            },
            &ctx.universal(),
        )
    } else {
        let cabecalho =
            para_texto_opcional(primeiro_presente(a, ["cabecalho", "secao"]), "cabecalho")?;
        ctx.motor().buscar(&ParamsBusca {
            acao: Some("obter_secao".to_string()),
            nota: Some(alvo),
            cabecalho,
            linha_inicio: numero(a.get("linha_inicio")),
            linha_fim: numero(a.get("linha_fim")),
            ..ParamsBusca::default()
        })
    };
    paginar_secoes(&mut payload, ctx.limite_resposta);
    Ok(Some(payload))
}

fn obter_secao_interno(args: &Value, ctx: &ContextoTools) -> Result<Value, String> {
    let compacto = nao_eh_false(args, "compacto");
    let alcance = ler_alcance(args)?;
    if let Some(Value::Array(pedidos)) = args.get("pedidos") {
        // Vários pedidos numa chamada: lidos em sequência, no máximo 10.
        let mut resultados: Vec<Achado> = Vec::new();
        let mut dicas: Vec<String> = Vec::new();
        for (i, pedido) in pedidos.iter().take(10).enumerate() {
            let n = i + 1;
            let Some(unico) = ler_um(pedido, ctx, alcance)? else {
                dicas.push(format!("Pedido {n}: informe 'arquivo'"));
                continue;
            };
            resultados.extend(unico.resultados);
            dicas.extend(unico.dicas.into_iter().map(|d| format!("Pedido {n}: {d}")));
        }
        if pedidos.len() > 10 {
            dicas.push("Só os 10 primeiros pedidos foram lidos".to_string());
        }
        let mut consulta = Map::new();
        consulta.insert("acao".into(), json!("obter_secao"));
        let payload = Payload {
            consulta,
            total: resultados.len(),
            resultados,
            dicas,
            ..Payload::default()
        };
        return Ok(section_result(&payload, compacto, ctx.redator));
    }

    match ler_um(args, ctx, alcance)? {
        Some(unico) => Ok(section_result(&unico, compacto, ctx.redator)),
        None => Ok(error_result(
            "Erro na execução do get_section",
            "informe 'arquivo'",
        )),
    }
}

fn ler_nota_interno(args: &Value, ctx: &ContextoTools) -> Result<Value, String> {
    let nota = para_texto_opcional(args.get("nota"), "nota")?.unwrap_or_default();
    if nota.is_empty() {
        return Ok(error_result(
            "Erro na execução do get_note",
            "informe 'nota'",
        ));
    }
    let payload = ctx.motor().ler_nota(&ParamsLerNota {
        nota,
        frontmatter: para_lista_strings(args.get("frontmatter"), "frontmatter")?,
        outline: args.get("outline").and_then(Value::as_bool),
        outlinks: args.get("outlinks").and_then(Value::as_bool),
        corpo: so_numero(args.get("corpo")),
    });
    Ok(json_result(
        &enxugar(&payload, false, false, ctx.redator),
        ctx.redator,
    ))
}

fn ler_tabela_interno(args: &Value, ctx: &ContextoTools) -> Result<Value, String> {
    let arquivo = para_texto_opcional(args.get("arquivo"), "arquivo")?.unwrap_or_default();
    if arquivo.is_empty() {
        return Ok(error_result(
            "Erro na execução do read_table",
            "informe 'arquivo'",
        ));
    }
    let params = ParamsTabela {
        arquivo,
        aba: para_texto_opcional(args.get("aba"), "aba")?,
        linha_inicio: numero(args.get("linha_inicio")),
        linha_fim: numero(args.get("linha_fim")),
        colunas: para_lista_strings(args.get("colunas"), "colunas")?,
        formato: args
            .get("formato")
            .and_then(Value::as_str)
            .map(str::to_string),
    };
    Ok(read_table(&params, &ctx.universal()))
}

/// Executa a tool pelo id e devolve o result MCP. Id desconhecido: `error_result("Erro", ...)`.
pub fn executar(tool: &str, args: &Value, ctx: &ContextoTools) -> Value {
    let (prefixo, resultado) = match tool {
        "search" => ("Erro na execução do search", buscar_interno(args, ctx)),
        "find" => ("Erro na execução do find", achar_interno(args, ctx)),
        "list_folders" => (
            "Erro na execução do list_folders",
            listar_pastas_interno(args, ctx),
        ),
        "list_files" => (
            "Erro na execução do list_files",
            listar_arquivos_interno(args, ctx),
        ),
        "list_tags" => (
            "Erro na execução do list_tags",
            listar_tags_interno(args, ctx),
        ),
        "recent_notes" => (
            "Erro na execução do recent_notes",
            notas_recentes_interno(args, ctx),
        ),
        "get_section" => (
            "Erro na execução do get_section",
            obter_secao_interno(args, ctx),
        ),
        "get_note" => ("Erro na execução do get_note", ler_nota_interno(args, ctx)),
        "read_table" => (
            "Erro na execução do read_table",
            ler_tabela_interno(args, ctx),
        ),
        outro => {
            return error_result("Erro", &format!("tool desconhecida: {outro}"));
        }
    };
    match resultado {
        Ok(valor) => valor,
        Err(erro) => error_result(prefixo, &erro),
    }
}

// ---------------------------------------------------------------------------
// Definições (copiadas de search-tools.ts)
// ---------------------------------------------------------------------------

fn inserir(mapa: &mut Map<String, Value>, nome: &str, valor: Value) {
    mapa.insert(nome.to_string(), valor);
}

fn prop_compacto() -> Value {
    json!({
        "type": "boolean",
        "default": true,
        "description": "Retorna linhas compactas estilo ripgrep (caminho:linha:trecho) para economia de tokens. Padrão: ligado; passe false (ou use detalhe) para o JSON completo",
    })
}

fn prop_offset() -> Value {
    json!({
        "type": "integer",
        "default": 0,
        "description": "Quantos resultados pular (paginação); a resposta traz restantes quando há mais",
    })
}

fn prop_extensoes_universais() -> Value {
    json!({
        "type": ["array", "string"],
        "items": { "type": "string" },
        "description": "Extensões a buscar sem ponto (ex.: ['ts', 'csv', 'pdf']). Use \"*\" para todos os tipos de arquivo; isso só busca fora do índice do cofre quando pasta é caminho absoluto ou quando há extensões explícitas.",
    })
}

/// Propriedade `escopo` de search, find e get_section (AIE-9).
fn prop_escopo() -> Value {
    json!({
        "type": "string",
        "enum": ["vault", "indexed", "all"],
        "default": "vault",
        "description": "Onde procurar sem pasta absoluta: vault (só o cofre, padrão), indexed (pastas indexadas nas Configurações do app) ou all (cofre e pastas indexadas). Uma pasta absoluta dentro de uma pasta indexada já usa o índice dela.",
    })
}

fn prop_incluir_ocultas() -> Value {
    json!({
        "type": "boolean",
        "default": false,
        "description": "Se verdadeiro, inclui pastas ocultas (.claude, .github) e de build (dist, build)",
    })
}

/// Propriedades do search para notas do cofre.
fn props_busca() -> Map<String, Value> {
    let mut p = Map::new();
    inserir(
        &mut p,
        "termos",
        json!({
            "type": ["array", "string"],
            "items": { "type": "string" },
            "description": "Palavras-chave a buscar no conteúdo ou título",
        }),
    );
    inserir(
        &mut p,
        "titulo",
        json!({
            "type": "string",
            "description": "Filtro por título/nome da nota (para buscar apenas por nome, prefira find)",
        }),
    );
    inserir(
        &mut p,
        "tag",
        json!({
            "type": "string",
            "description": "Filtro por tag (ex.: 'jira/instance')",
        }),
    );
    inserir(
        &mut p,
        "filhas",
        json!({
            "type": "string",
            "description": "Nome da nota-pai para listar filhas (up:)",
        }),
    );
    inserir(
        &mut p,
        "arvore",
        json!({
            "type": "string",
            "description": "Nome da nota raiz: lista as notas descendentes pelo campo up: (filhas, netas...), até `profundidade` níveis",
        }),
    );
    inserir(
        &mut p,
        "profundidade",
        json!({
            "type": "integer",
            "default": 10,
            "description": "Níveis de descendentes a seguir em arvore (padrão 10)",
        }),
    );
    inserir(
        &mut p,
        "backlinks",
        json!({
            "type": "string",
            "description": "Lista notas que linkam para esta nota",
        }),
    );
    inserir(
        &mut p,
        "prop",
        json!({
            "type": ["string", "array"],
            "items": { "type": "string" },
            "description": "Filtro de frontmatter 'chave=valor' (ex.: 'epico=PROJ-4'); em lista, todas as condições devem valer",
        }),
    );
    inserir(
        &mut p,
        "nota",
        json!({
            "type": "string",
            "description": "Nome ou caminho da nota para inspecionar metadados",
        }),
    );
    inserir(
        &mut p,
        "secao",
        json!({
            "type": "boolean",
            "default": true,
            "description": "Inclui cabeçalho e trecho relevante da seção",
        }),
    );
    inserir(&mut p, "compacto", prop_compacto());
    inserir(
        &mut p,
        "limite",
        json!({
            "type": "integer",
            "default": 10,
            "description": "Máximo de resultados a retornar",
        }),
    );
    inserir(
        &mut p,
        "sinonimos",
        json!({
            "type": "boolean",
            "default": false,
            "description": "Expande os termos por sinônimos (ex.: fluxo = automação = workflow). Padrão: desligado",
        }),
    );
    inserir(
        &mut p,
        "exato",
        json!({
            "type": "boolean",
            "default": false,
            "description": "Casa só palavras inteiras e ignora sinônimos",
        }),
    );
    inserir(
        &mut p,
        "incluir_invalidados",
        json!({
            "type": "boolean",
            "default": false,
            "description": "Inclui linhas marcadas [INVALIDADO em ...] e notas com status substituido (consulta de histórico). Padrão: ignora as linhas e rebaixa as notas",
        }),
    );
    inserir(
        &mut p,
        "detalhe",
        json!({
            "type": "boolean",
            "default": false,
            "description": "Resposta longa: trecho de 200 caracteres, trecho da seção, tags, up, pontos e datas. Padrão: só caminho, linha, trecho curto e seção",
        }),
    );
    inserir(
        &mut p,
        "ler",
        json!({
            "type": "boolean",
            "default": false,
            "description": "Devolve também o texto da seção em que o termo casou, no primeiro resultado (poupa um get_section)",
        }),
    );
    inserir(&mut p, "offset", prop_offset());
    p
}

/// Propriedades do search que valem para a busca universal.
fn props_busca_universais() -> Map<String, Value> {
    let mut p = Map::new();
    inserir(&mut p, "extensoes", prop_extensoes_universais());
    inserir(
        &mut p,
        "extensao",
        json!({
            "type": "string",
            "description": "Atalho com extensões separadas por vírgula (ex.: 'ts,py')",
        }),
    );
    inserir(
        &mut p,
        "pasta",
        json!({
            "type": "string",
            "description": "Pasta: caminho absoluto do computador ou relativo ao cofre",
        }),
    );
    inserir(
        &mut p,
        "recursivo",
        json!({
            "type": "boolean",
            "default": true,
            "description": "Se verdadeiro, pesquisa também nas subpastas (pastas fora do cofre)",
        }),
    );
    inserir(&mut p, "incluir_ocultas", prop_incluir_ocultas());
    p
}

/// Propriedades do find para notas do cofre.
fn props_achar() -> Map<String, Value> {
    let mut p = Map::new();
    inserir(
        &mut p,
        "query",
        json!({
            "type": "string",
            "description": "Termo ou padrão a buscar no título ou caminho da nota (ex.: 'Plano de implementação', 'PROJ')",
        }),
    );
    inserir(
        &mut p,
        "pasta",
        json!({
            "type": "string",
            "description": "Pasta base opcional para restringir a busca",
        }),
    );
    inserir(
        &mut p,
        "tag",
        json!({
            "type": "string",
            "description": "Filtro opcional por tag",
        }),
    );
    inserir(
        &mut p,
        "limite",
        json!({
            "type": "integer",
            "default": 10,
            "description": "Máximo de resultados a retornar",
        }),
    );
    inserir(&mut p, "compacto", prop_compacto());
    inserir(
        &mut p,
        "detalhe",
        json!({
            "type": "boolean",
            "default": false,
            "description": "Resposta longa: inclui tags, up, pontos e datas. Padrão: só caminho, tipo e tamanho",
        }),
    );
    inserir(&mut p, "offset", prop_offset());
    p
}

fn definicao(
    id: &str,
    titulo: &str,
    descricao: &str,
    resumo: &str,
    exposicao: &str,
    schema: Value,
) -> ToolCatalogo {
    ToolCatalogo {
        id: id.to_string(),
        modulo: MODULO.to_string(),
        titulo: Some(titulo.to_string()),
        resumo: resumo.to_string(),
        descricao: descricao.to_string(),
        categoria: "vault".to_string(),
        efeito: "leitura".to_string(),
        exposicao: exposicao.to_string(),
        kind: "tool".to_string(),
        schema: Some(schema),
        substituta: None,
    }
}

fn schema_objeto(propriedades: Map<String, Value>, obrigatorios: &[&str]) -> Value {
    let mut s = Map::new();
    s.insert("type".into(), json!("object"));
    s.insert("properties".into(), Value::Object(propriedades));
    if !obrigatorios.is_empty() {
        s.insert("required".into(), json!(obrigatorios));
    }
    Value::Object(s)
}

fn def_search() -> ToolCatalogo {
    let mut props = props_busca();
    props.extend(props_busca_universais());
    inserir(&mut props, "escopo", prop_escopo());
    definicao(
        "search",
        "Search Files & Notes Content",
        "PRIMARY content search tool for this workspace (the Obsidian vault and any folder on the PC). \
Searches inside notes, tags, sections, links, code, text, CSV/XLSX, DOCX and PDF using an ultra-fast in-memory index. \
ALWAYS use this instead of the built-in Grep, Glob, Bash (grep, rg, find, Select-String) or PowerShell for any content search; \
the built-in search tools are slower, unaudited and blocked inside the vault. \
To find a file by name or path, use find. To read a match, use get_section.",
        "Busca universal de termos em notas, código, planilhas e documentos do cofre ou do PC",
        "fixa",
        schema_objeto(props, &[]),
    )
}

fn def_find() -> ToolCatalogo {
    let mut props = props_achar();
    inserir(
        &mut props,
        "pasta",
        json!({
            "type": "string",
            "description": "Pasta base opcional: caminho absoluto do computador ou relativo ao cofre",
        }),
    );
    inserir(
        &mut props,
        "extensoes",
        json!({
            "type": ["array", "string"],
            "items": { "type": "string" },
            "description": "Extensões a buscar sem ponto (ex.: ['ts', 'pdf']). Use \"*\" para todos os tipos de arquivo; isso só busca fora do índice do cofre quando pasta é caminho absoluto ou quando há extensões explícitas.",
        }),
    );
    inserir(&mut props, "incluir_ocultas", prop_incluir_ocultas());
    inserir(&mut props, "escopo", prop_escopo());
    definicao(
        "find",
        "Quick Find Files by Name",
        "PRIMARY file finder for this workspace: locates notes and files by name or path (Quick Switcher style, under 2 ms, in memory), \
in the vault or in any folder on the PC (absolute path or non-md extension). \
ALWAYS use this instead of the built-in Glob, Bash (find, ls -R) or PowerShell (Get-ChildItem -Recurse) to find, list or count files. \
It does not read file bodies: to search inside files use search, to read one use get_section.",
        "Busca rápida de arquivos por nome no cofre ou em pastas do computador",
        "fixa",
        schema_objeto(props, &["query"]),
    )
}

fn def_list_folders() -> ToolCatalogo {
    let mut props = Map::new();
    inserir(
        &mut props,
        "pasta",
        json!({
            "type": "string",
            "default": "",
            "description": "Pasta base (vazio ou '/' para a raiz)",
        }),
    );
    inserir(
        &mut props,
        "recursivo",
        json!({
            "type": "boolean",
            "default": false,
            "description": "Se verdadeiro, lista recursivamente todas as subpastas",
        }),
    );
    definicao(
        "list_folders",
        "List Vault Folders",
        "Lista as pastas do cofre e contagem de arquivos e subpastas. Equivale a list_files com tipo 'pastas' (que também aceita filtro e limite).",
        "Lista pastas do cofre e contagem de itens",
        "indice",
        schema_objeto(props, &[]),
    )
}

fn def_list_files() -> ToolCatalogo {
    let mut props = Map::new();
    inserir(
        &mut props,
        "tipo",
        json!({
            "type": "string",
            "enum": ["arquivos", "pastas", "ambos"],
            "default": "arquivos",
            "description": "O que listar: 'arquivos' (padrão), 'pastas' (com a contagem de arquivos e subpastas) ou 'ambos' (pastas primeiro, depois arquivos)",
        }),
    );
    inserir(
        &mut props,
        "pasta",
        json!({
            "type": "string",
            "default": "",
            "description": "Pasta base (vazio para todas ou raiz)",
        }),
    );
    inserir(
        &mut props,
        "extensao",
        json!({
            "type": "string",
            "default": "md",
            "description": "Extensão dos arquivos (ex.: 'md', 'png', '*' para todos); não afeta as pastas",
        }),
    );
    inserir(
        &mut props,
        "recursivo",
        json!({
            "type": "boolean",
            "default": false,
            "description": "Se verdadeiro, pesquisa também nas subpastas",
        }),
    );
    inserir(
        &mut props,
        "filtro",
        json!({
            "type": "string",
            "description": "Filtro opcional por nome de arquivo ou de pasta (case-insensitive)",
        }),
    );
    inserir(
        &mut props,
        "limite",
        json!({
            "type": "integer",
            "default": 50,
            "description": "Máximo de itens (arquivos e pastas) a retornar",
        }),
    );
    definicao(
        "list_files",
        "List Vault Files",
        "Lista arquivos, pastas ou ambos do cofre, conforme o parâmetro tipo ('arquivos' por padrão, 'pastas' ou 'ambos'). Arquivos vêm com tamanho e data, filtrados por pasta e extensão; pastas vêm com a contagem de arquivos e subpastas.",
        "Lista arquivos, pastas ou ambos do cofre",
        "indice",
        schema_objeto(props, &[]),
    )
}

fn def_list_tags() -> ToolCatalogo {
    let mut props = Map::new();
    inserir(
        &mut props,
        "prefixo",
        json!({
            "type": "string",
            "description": "Só tags que começam com este prefixo (ex.: 'jira' traz jira, jira/instance)",
        }),
    );
    inserir(
        &mut props,
        "limite",
        json!({
            "type": "integer",
            "default": 50,
            "description": "Máximo de tags a retornar (0 = todas)",
        }),
    );
    definicao(
        "list_tags",
        "List Vault Tags",
        "Lists the tags used in the vault with how many notes use each, optionally filtered by prefix.",
        "Lista as tags do cofre com a contagem de notas",
        "indice",
        schema_objeto(props, &[]),
    )
}

fn def_recent_notes() -> ToolCatalogo {
    let mut props = Map::new();
    inserir(
        &mut props,
        "limite",
        json!({
            "type": "integer",
            "default": 10,
            "description": "Máximo de notas a retornar",
        }),
    );
    inserir(
        &mut props,
        "pasta",
        json!({
            "type": "string",
            "description": "Só notas desta pasta do cofre (inclui subpastas)",
        }),
    );
    inserir(
        &mut props,
        "tag",
        json!({
            "type": "string",
            "description": "Só notas com esta tag (inclui tags filhas, ex.: 'jira' traz 'jira/instance')",
        }),
    );
    definicao(
        "recent_notes",
        "Recently Modified Notes",
        "Lists the most recently modified notes, optionally limited to a folder or a tag.",
        "Lista as notas modificadas mais recentemente",
        "indice",
        schema_objeto(props, &[]),
    )
}

fn def_get_section() -> ToolCatalogo {
    let mut props = Map::new();
    inserir(
        &mut props,
        "arquivo",
        json!({
            "type": "string",
            "description": "Caminho absoluto do computador ou relativo ao cofre (.ts/.py/.md/.docx/.pdf/.txt/.csv)",
        }),
    );
    inserir(
        &mut props,
        "nota",
        json!({
            "type": "string",
            "description": "Alias legado de arquivo (nome ou caminho relativo da nota)",
        }),
    );
    inserir(
        &mut props,
        "secao",
        json!({
            "type": "string",
            "description": "Símbolo, cabeçalho ou título. Omitir para listar os cabeçalhos",
        }),
    );
    inserir(
        &mut props,
        "cabecalho",
        json!({
            "type": "string",
            "description": "Alias legado de secao",
        }),
    );
    inserir(
        &mut props,
        "linha_inicio",
        json!({
            "type": "integer",
            "description": "Linha inicial para leitura por intervalo (1-based)",
        }),
    );
    inserir(
        &mut props,
        "linha_fim",
        json!({
            "type": "integer",
            "description": "Linha final para leitura por intervalo (inclusiva)",
        }),
    );
    inserir(
        &mut props,
        "pagina_inicio",
        json!({
            "type": "integer",
            "description": "Página inicial (PDF e DOCX)",
        }),
    );
    inserir(
        &mut props,
        "pagina_fim",
        json!({
            "type": "integer",
            "description": "Página final (inclusiva)",
        }),
    );
    inserir(
        &mut props,
        "compacto",
        json!({
            "type": "boolean",
            "default": true,
            "description": "Retorna cabeçalho curto e o texto cru (sem escapamento JSON). Passe false para o JSON completo",
        }),
    );
    inserir(
        &mut props,
        "pedidos",
        json!({
            "type": "array",
            "maxItems": 10,
            "description": "Vários pedidos numa chamada (máx. 10); cada item aceita arquivo, secao, linha_inicio, linha_fim, pagina_inicio e pagina_fim",
            "items": {
                "type": "object",
                "properties": {
                    "arquivo": { "type": "string" },
                    "secao": { "type": "string" },
                    "linha_inicio": { "type": "integer" },
                    "linha_fim": { "type": "integer" },
                    "pagina_inicio": { "type": "integer" },
                    "pagina_fim": { "type": "integer" },
                },
            },
        }),
    );
    inserir(
        &mut props,
        "pasta",
        json!({
            "type": "string",
            "description": "Pasta base absoluta para um arquivo relativo (ex.: uma pasta indexada)",
        }),
    );
    inserir(&mut props, "escopo", prop_escopo());
    definicao(
        "get_section",
        "Get Note Section or Headings",
        "PRIMARY reader for notes and files in this workspace: reads one section, symbol, line range or page range, or lists the headings, \
of md, code, txt, csv, docx and pdf files (vault relative path or absolute path). \
ALWAYS prefer this over the built-in Read, Bash (cat, head, tail, sed) or PowerShell (Get-Content) to read only the part you need and save tokens. \
For spreadsheets use read_table.",
        "Lê seção, símbolo, linhas ou páginas de um arquivo do cofre ou do PC (código, md, docx, pdf, txt)",
        "fixa",
        schema_objeto(props, &[]),
    )
}

fn def_get_note() -> ToolCatalogo {
    let mut props = Map::new();
    inserir(
        &mut props,
        "nota",
        json!({
            "type": "string",
            "description": "Nome ou caminho da nota",
        }),
    );
    inserir(
        &mut props,
        "frontmatter",
        json!({
            "type": ["array", "string"],
            "items": { "type": "string" },
            "description": "Chaves do frontmatter a devolver; ['*'] ou omitido = todas; [] = nenhuma",
        }),
    );
    inserir(
        &mut props,
        "outline",
        json!({
            "type": "boolean",
            "default": true,
            "description": "Esboço dos cabeçalhos",
        }),
    );
    inserir(
        &mut props,
        "outlinks",
        json!({
            "type": "boolean",
            "default": true,
            "description": "Links de saída",
        }),
    );
    inserir(
        &mut props,
        "corpo",
        json!({
            "type": "integer",
            "default": 0,
            "description": "Se > 0, devolve os primeiros N caracteres do corpo",
        }),
    );
    definicao(
        "get_note",
        "Get Note Structure",
        "Reads one vault note in a single call: selected frontmatter, heading outline, outgoing links and, optionally, the first N characters of the body. \
Prefer it over get_section when you need structure or metadata, not a specific section.",
        "Lê uma nota: frontmatter, esboço dos cabeçalhos, links de saída e início do corpo",
        "indice",
        schema_objeto(props, &["nota"]),
    )
}

fn def_read_table() -> ToolCatalogo {
    let mut props = Map::new();
    inserir(
        &mut props,
        "arquivo",
        json!({
            "type": "string",
            "description": "Caminho absoluto do computador ou relativo ao cofre (.xlsx, .csv, .tsv)",
        }),
    );
    inserir(
        &mut props,
        "aba",
        json!({
            "type": "string",
            "description": "Nome da aba (planilhas .xlsx)",
        }),
    );
    inserir(
        &mut props,
        "linha_inicio",
        json!({
            "type": "integer",
            "default": 2,
            "description": "Primeira linha a ler (1-based)",
        }),
    );
    inserir(
        &mut props,
        "linha_fim",
        json!({
            "type": "integer",
            "default": 50,
            "description": "Última linha a ler (inclusiva)",
        }),
    );
    inserir(
        &mut props,
        "colunas",
        json!({
            "type": ["array", "string"],
            "items": { "type": "string" },
            "description": "Colunas por letra (ex.: 'A', 'C') ou nome do cabeçalho",
        }),
    );
    inserir(
        &mut props,
        "formato",
        json!({
            "type": "string",
            "enum": ["markdown", "json", "csv"],
            "default": "markdown",
            "description": "Formato da tabela na resposta",
        }),
    );
    definicao(
        "read_table",
        "Read Spreadsheet or CSV Table",
        "Lê planilha (.xlsx) ou CSV/TSV com aba, colunas, paginação e formato",
        "Lê planilha .xlsx ou CSV/TSV por aba, colunas e linhas, em markdown, json ou csv",
        "fixa",
        schema_objeto(props, &["arquivo"]),
    )
}

/// As 9 tools, na ordem do plugin.
pub fn definicoes() -> Vec<ToolCatalogo> {
    vec![
        def_search(),
        def_find(),
        def_list_folders(),
        def_list_files(),
        def_list_tags(),
        def_recent_notes(),
        def_get_section(),
        def_get_note(),
        def_read_table(),
    ]
}

#[cfg(test)]
mod testes {
    use std::path::Path;
    use std::sync::RwLock;

    use tempfile::TempDir;

    use super::*;
    use crate::cofre::reconciliar;

    // -- Conversões de argumento --

    #[test]
    fn lista_de_strings_aceita_texto_lista_e_numero() {
        assert_eq!(para_lista_strings(None, "x"), Ok(None));
        assert_eq!(para_lista_strings(Some(&Value::Null), "x"), Ok(None));
        assert_eq!(
            para_lista_strings(Some(&json!("a")), "x"),
            Ok(Some(vec!["a".to_string()]))
        );
        assert_eq!(
            para_lista_strings(Some(&json!(["a", 2, 1.5])), "x"),
            Ok(Some(vec![
                "a".to_string(),
                "2".to_string(),
                "1.5".to_string()
            ]))
        );
    }

    #[test]
    fn lista_de_strings_recusa_o_resto_com_as_mensagens_do_plugin() {
        assert_eq!(
            para_lista_strings(Some(&json!(["a", true])), "termos"),
            Err("Error: Invalid arguments: \"termos\" items must be strings.".to_string())
        );
        assert_eq!(
            para_lista_strings(Some(&json!(5)), "termos"),
            Err(
                "Error: Invalid arguments: \"termos\" must be an array of strings or a string."
                    .to_string()
            )
        );
    }

    #[test]
    fn texto_opcional_aceita_so_texto() {
        assert_eq!(para_texto_opcional(None, "pasta"), Ok(None));
        assert_eq!(para_texto_opcional(Some(&Value::Null), "pasta"), Ok(None));
        assert_eq!(
            para_texto_opcional(Some(&json!("")), "pasta"),
            Ok(Some(String::new()))
        );
        assert_eq!(
            para_texto_opcional(Some(&json!(3)), "pasta"),
            Err("Error: Invalid arguments: \"pasta\" must be of type string.".to_string())
        );
    }

    #[test]
    fn tipo_de_listagem_tem_padrao_e_recusa_o_desconhecido() {
        assert_eq!(para_tipo_listagem(None), Ok(TipoListagem::Arquivos));
        assert_eq!(
            para_tipo_listagem(Some(&json!(""))),
            Ok(TipoListagem::Arquivos)
        );
        assert_eq!(
            para_tipo_listagem(Some(&json!("pastas"))),
            Ok(TipoListagem::Pastas)
        );
        assert_eq!(
            para_tipo_listagem(Some(&json!("ambos"))),
            Ok(TipoListagem::Ambos)
        );
        assert_eq!(
            para_tipo_listagem(Some(&json!("todos"))),
            Err(
                "Error: Invalid arguments: \"tipo\" must be one of \"arquivos\", \"pastas\" or \"ambos\"."
                    .to_string()
            )
        );
    }

    #[test]
    fn extensao_do_olha_o_ultimo_segmento() {
        assert_eq!(extensao_do("a/b/Relatorio.PDF"), "pdf");
        assert_eq!(extensao_do("C:\\pasta.v1\\arquivo"), "");
        assert_eq!(extensao_do("Plano v1.2"), "2");
        assert_eq!(extensao_do(".env"), "env");
        assert_eq!(extensao_do("sem-extensao"), "");
    }

    #[test]
    fn numeros_seguem_a_coercao_do_plugin() {
        // Número, fracionário e ausente.
        assert_eq!(numero(Some(&json!(5))), Some(5));
        assert_eq!(numero(Some(&json!(5.9))), Some(5));
        assert_eq!(numero(Some(&json!(-0.5))), Some(-1));
        assert_eq!(numero(None), None);
        assert_eq!(numero(Some(&Value::Null)), None);
        // Texto numérico: o `Number()` do JavaScript.
        assert_eq!(numero(Some(&json!("3"))), Some(3));
        assert_eq!(numero(Some(&json!(" 3 "))), Some(3));
        assert_eq!(numero(Some(&json!("2.5"))), Some(2));
        assert_eq!(numero(Some(&json!("1e2"))), Some(100));
        assert_eq!(numero(Some(&json!("0x10"))), Some(16));
        assert_eq!(numero(Some(&json!(""))), Some(0));
        assert_eq!(numero(Some(&json!("-4"))), Some(-4));
        assert_eq!(numero(Some(&json!("Infinity"))), Some(i64::MAX));
        // Booleano: true vale 1 e false vale 0.
        assert_eq!(numero(Some(&json!(true))), Some(1));
        assert_eq!(numero(Some(&json!(false))), Some(0));
        // Texto não numérico, lista e objeto não valem nada.
        for ruim in [
            json!("abc"),
            json!("3 itens"),
            json!("inf"),
            json!("nan"),
            json!("1_0"),
        ] {
            assert_eq!(numero(Some(&ruim)), None, "{ruim}");
        }
        assert_eq!(numero(Some(&json!([3]))), None);
        assert_eq!(numero(Some(&json!({"a": 1}))), None);
    }

    #[test]
    fn offset_nao_numerico_pula_tudo() {
        assert_eq!(numero_offset(Some(&json!("3"))), Some(3));
        assert_eq!(numero_offset(Some(&json!(2.7))), Some(2));
        assert_eq!(numero_offset(None), None);
        assert_eq!(numero_offset(Some(&json!("abc"))), Some(i64::MAX));
    }

    #[test]
    fn so_numero_ignora_texto() {
        assert_eq!(so_numero(Some(&json!(40))), Some(40));
        assert_eq!(so_numero(Some(&json!("40"))), None);
        assert_eq!(so_numero(Some(&json!(true))), None);
        assert_eq!(so_numero(None), None);
    }

    #[test]
    fn compacto_segue_o_padrao_e_o_argumento() {
        assert!(usar_compacto(&json!({}), true));
        assert!(!usar_compacto(&json!({}), false));
        assert!(usar_compacto(&json!({"compacto": true}), false));
        assert!(!usar_compacto(&json!({"compacto": false}), true));
    }

    #[test]
    fn limite_util_tem_piso_de_4000() {
        assert_eq!(limite_util(0), 4000);
        assert_eq!(limite_util(5000), 4000);
        assert_eq!(limite_util(20000), 18000);
    }

    #[test]
    fn definicoes_sao_as_nove_do_plugin() {
        let defs = definicoes();
        let ids: Vec<&str> = defs.iter().map(|d| d.id.as_str()).collect();
        assert_eq!(
            ids,
            [
                "search",
                "find",
                "list_folders",
                "list_files",
                "list_tags",
                "recent_notes",
                "get_section",
                "get_note",
                "read_table"
            ]
        );
        assert!(defs
            .iter()
            .all(|d| d.modulo == MODULO && d.kind == "tool" && d.substituta.is_none()));
        let find = &defs[1];
        assert_eq!(find.schema.as_ref().unwrap()["required"], json!(["query"]));
    }

    // -- Cenário com pastas temporárias --

    struct Cenario {
        cofre: TempDir,
        projeto: TempDir,
        indice: RwLock<IndiceCofre>,
        extrator: ExtratorConteudo,
        pastas: Vec<PathBuf>,
        indexadas: Option<PastasIndexadas>,
        externa: Option<TempDir>,
    }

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

    impl Cenario {
        fn novo() -> Cenario {
            let cofre = pasta_temp("cofre-");
            let projeto = pasta_temp("projeto-");
            escrever(cofre.path(), "outra.md", "# Outra\n\nnada relevante aqui");
            escrever(
                projeto.path(),
                "meu-repo/README.md",
                "# Meu repo\n\npalavra xyzzyplugh unica",
            );
            let indice = RwLock::new(IndiceCofre::novo(cofre.path().to_path_buf()));
            reconciliar(&indice, None);
            let pastas = vec![projeto.path().to_path_buf()];
            Cenario {
                cofre,
                projeto,
                indice,
                extrator: ExtratorConteudo::novo(None),
                pastas,
                indexadas: None,
                externa: None,
            }
        }

        /// Cenário com uma pasta indexada (fora do cofre) já pronta.
        fn com_indexada() -> Cenario {
            let mut c = Cenario::novo();
            let externa = pasta_temp("indexada-");
            escrever(
                externa.path(),
                "src/motor.rs",
                "fn motor() { // termoexterno aqui }",
            );
            escrever(
                externa.path(),
                "docs/Guia.md",
                "# Guia

termoexterno no guia",
            );
            escrever(externa.path(), "gerado/saida.rs", "termoexterno gerado");
            escrever(
                externa.path(),
                "node_modules/pacote/index.js",
                "termoexterno pacote",
            );
            escrever(
                externa.path(),
                ".gitignore",
                "gerado/
",
            );
            escrever(
                c.cofre.path(),
                "nota.md",
                "# Nota

termoexterno no cofre",
            );
            c.reindexar();
            let indexadas = PastasIndexadas::nova();
            indexadas.definir(&[externa.path().to_path_buf()]);
            assert!(indexadas.esperar_prontas(std::time::Duration::from_secs(10)));
            c.indexadas = Some(indexadas);
            c.externa = Some(externa);
            c
        }

        fn raiz_externa(&self) -> String {
            crate::externas::texto_do_caminho(self.externa.as_ref().unwrap().path())
        }

        fn chamar_json(&self, tool: &str, mut args: Value) -> Value {
            args["compacto"] = json!(false);
            let texto = self.chamar(tool, args, 40000);
            serde_json::from_str(&texto).unwrap_or_else(|_| json!({"texto": texto}))
        }

        fn reindexar(&self) {
            reconciliar(&self.indice, None);
        }

        fn chamar(&self, tool: &str, args: Value, limite_resposta: usize) -> String {
            let guarda = self.indice.read().unwrap();
            let ctx = ContextoTools {
                indice: &guarda,
                excluidas: &[],
                extrator: &self.extrator,
                pastas_projeto: &self.pastas,
                limite_resposta,
                indexadas: self.indexadas.as_ref(),
                redator: None,
            };
            let r = executar(tool, &args, &ctx);
            r["content"][0]["text"].as_str().unwrap_or("").to_string()
        }

        fn nome_do_projeto(&self) -> String {
            self.projeto
                .path()
                .file_name()
                .unwrap()
                .to_string_lossy()
                .to_string()
        }
    }

    #[test]
    fn tool_desconhecida_vira_erro() {
        let c = Cenario::novo();
        let guarda = c.indice.read().unwrap();
        let ctx = ContextoTools {
            indice: &guarda,
            excluidas: &[],
            extrator: &c.extrator,
            pastas_projeto: &c.pastas,
            limite_resposta: 20000,
            indexadas: None,
            redator: None,
        };
        let r = executar("inexistente", &json!({}), &ctx);
        assert_eq!(r["isError"], json!(true));
        assert_eq!(
            r["content"][0]["text"],
            json!("Erro: tool desconhecida: inexistente")
        );
    }

    #[test]
    fn argumento_invalido_vira_erro_da_tool() {
        let c = Cenario::novo();
        let texto = c.chamar("search", json!({"termos": 5}), 20000);
        assert_eq!(
            texto,
            "Erro na execução do search: Error: Invalid arguments: \"termos\" must be an array of strings or a string."
        );
    }

    // -- Ampliação para as pastas de projeto --

    #[test]
    fn find_sem_resultado_no_cofre_amplia_para_as_pastas_de_projeto() {
        let c = Cenario::novo();
        let texto = c.chamar("find", json!({"query": "README"}), 20000);
        assert!(texto.contains("README.md"), "{texto}");
        let dica = format!(
            "- Nada no cofre; ampliei a busca para as pastas de projeto: {}.",
            c.nome_do_projeto()
        );
        assert!(texto.contains(&dica), "{texto}");
        // A dica de ampliação vem antes de qualquer outra.
        let dicas: Vec<&str> = texto.lines().filter(|l| l.starts_with("- ")).collect();
        assert_eq!(dicas[0], dica);
    }

    #[test]
    fn find_sem_resultado_em_lugar_nenhum_devolve_a_resposta_do_cofre() {
        let c = Cenario::novo();
        let texto = c.chamar("find", json!({"query": "zzzinexistentezzz"}), 20000);
        assert!(!texto.contains("ampliei"), "{texto}");
        assert!(texto.starts_with("0 resultados"), "{texto}");
    }

    #[test]
    fn find_com_resultado_no_cofre_nao_amplia() {
        let c = Cenario::novo();
        let texto = c.chamar("find", json!({"query": "outra"}), 20000);
        assert!(texto.contains("outra.md"), "{texto}");
        assert!(!texto.contains("ampliei"), "{texto}");
    }

    #[test]
    fn find_com_query_vazia_nao_amplia() {
        let c = Cenario::novo();
        let texto = c.chamar("find", json!({"query": ""}), 20000);
        assert!(!texto.contains("ampliei"), "{texto}");
    }

    #[test]
    fn search_sem_nota_no_cofre_amplia_para_as_pastas_de_projeto() {
        let c = Cenario::novo();
        let texto = c.chamar("search", json!({"termos": ["xyzzyplugh"]}), 20000);
        assert!(texto.contains("README.md"), "{texto}");
        let dica = format!(
            "- Nenhuma nota casou no cofre; ampliei a busca para as pastas de projeto: {}.",
            c.nome_do_projeto()
        );
        assert!(texto.contains(&dica), "{texto}");
    }

    #[test]
    fn search_sem_resultado_em_lugar_nenhum_devolve_a_resposta_do_cofre() {
        let c = Cenario::novo();
        let texto = c.chamar("search", json!({"termos": ["qwertyzxcvb"]}), 20000);
        assert!(!texto.contains("ampliei"), "{texto}");
        assert!(texto.starts_with("0 resultados"), "{texto}");
    }

    // -- Paginação de seções longas --

    /// Nota com um título e 300 linhas de 20 caracteres: o título é a linha 1.
    fn nota_longa(c: &Cenario) {
        let mut texto = String::from("# Longa");
        for i in 1..=300 {
            texto.push_str(&format!("\nlinha {i:03} xxxxxxxxxx"));
        }
        escrever(c.cofre.path(), "longa.md", &texto);
        c.reindexar();
    }

    #[test]
    fn secao_longa_e_cortada_na_ultima_quebra_de_linha() {
        let c = Cenario::novo();
        nota_longa(&c);
        // Limite de resposta 6000: limite útil de 4000 caracteres.
        let texto = c.chamar(
            "get_section",
            json!({"arquivo": "longa", "secao": "Longa"}),
            6000,
        );
        // 7 + 190 * 21 = 3997 caracteres cabem; a linha seguinte passaria de 4000.
        assert!(texto.contains("linha 190 xxxxxxxxxx"), "{texto}");
        assert!(!texto.contains("linha 191"), "{texto}");
        assert!(
            texto.contains(
                "- Seção longa: mostrei as linhas 1 a 191 de 301. Continue com linha_inicio=192 para ler o resto."
            ),
            "{texto}"
        );
        let corpo = texto.split("\n\n- ").next().unwrap();
        assert!(corpo.chars().count() < 4200, "{}", corpo.chars().count());
    }

    #[test]
    fn intervalo_longo_tambem_e_cortado_e_continua_de_onde_parou() {
        let c = Cenario::novo();
        nota_longa(&c);
        let texto = c.chamar(
            "get_section",
            json!({"arquivo": "longa", "linha_inicio": 11, "linha_fim": 301}),
            6000,
        );
        // As linhas 11 a 301 têm 20 caracteres cada: 190 linhas somam 190 * 21 - 1 = 3989
        // caracteres, e a 191ª passaria de 4000.
        assert!(
            texto.contains(
                "- Seção longa: mostrei as linhas 11 a 200 de 301. Continue com linha_inicio=201 para ler o resto."
            ),
            "{texto}"
        );
        // Continuando de B+1, a leitura começa na linha seguinte.
        let resto = c.chamar(
            "get_section",
            json!({"arquivo": "longa", "linha_inicio": 201, "linha_fim": 301}),
            6000,
        );
        assert!(resto.contains("linha 200 xxxxxxxxxx"), "{resto}");
        assert!(!resto.contains("Seção longa"), "{resto}");
    }

    #[test]
    fn secao_curta_nao_e_cortada() {
        let c = Cenario::novo();
        let texto = c.chamar(
            "get_section",
            json!({"arquivo": "outra", "secao": "Outra"}),
            6000,
        );
        assert!(texto.contains("nada relevante aqui"), "{texto}");
        assert!(!texto.contains("Seção longa"), "{texto}");
    }

    #[test]
    fn paginar_resultado_ignora_resultado_sem_linha() {
        let mut achado: Achado = Map::new();
        achado.insert("pagina".into(), json!(1));
        achado.insert("conteudo".into(), json!("x".repeat(9000)));
        assert_eq!(paginar_resultado(&mut achado, 4000), None);
        assert_eq!(achado["conteudo"].as_str().unwrap().len(), 9000);
    }

    #[test]
    fn paginar_resultado_atualiza_linha_fim_e_corta_linha_unica_no_limite() {
        let mut achado: Achado = Map::new();
        achado.insert("linha_inicio".into(), json!(10));
        achado.insert("linha_fim".into(), json!(10));
        achado.insert("conteudo".into(), json!("é".repeat(5000)));
        let dica = paginar_resultado(&mut achado, 4000).unwrap();
        assert_eq!(achado["conteudo"].as_str().unwrap().chars().count(), 4000);
        assert_eq!(achado["linha_fim"], json!(10));
        assert_eq!(
            dica,
            "Seção longa: mostrei as linhas 10 a 10 de 10. Continue com linha_inicio=11 para ler o resto."
        );
    }

    fn caminhos(r: &Value) -> Vec<String> {
        r["resultados"]
            .as_array()
            .map(|lista| {
                lista
                    .iter()
                    .filter_map(|x| x["caminho"].as_str().map(str::to_string))
                    .collect()
            })
            .unwrap_or_default()
    }

    #[test]
    fn search_sem_pasta_continua_so_no_cofre() {
        let c = Cenario::com_indexada();
        let r = c.chamar_json("search", json!({"termos": ["termoexterno"]}));
        let achados = caminhos(&r);
        assert_eq!(achados, ["nota.md"], "{r}");
    }

    #[test]
    fn search_com_pasta_indexada_usa_o_indice() {
        let c = Cenario::com_indexada();
        let raiz = c.raiz_externa();
        let r = c.chamar_json("search", json!({"termos": ["termoexterno"], "pasta": raiz}));
        let achados = caminhos(&r).join("|");
        assert!(achados.contains("src/motor.rs"), "{r}");
        assert!(achados.contains("docs/Guia.md"), "{r}");
        // O .gitignore e as exclusões fixas valem: o índice não tem esses arquivos.
        assert!(!achados.contains("gerado/saida.rs"), "{r}");
        assert!(!achados.contains("node_modules"), "{r}");
    }

    #[test]
    fn search_com_caminho_nao_indexado_varre_o_disco() {
        let c = Cenario::com_indexada();
        let outra = pasta_temp("nao-indexada-");
        escrever(outra.path(), "a.rs", "termoexterno solto");
        escrever(outra.path(), "gerado/b.rs", "termoexterno gerado");
        escrever(
            outra.path(),
            ".gitignore",
            "gerado/
",
        );
        let raiz = crate::externas::texto_do_caminho(outra.path());
        let r = c.chamar_json("search", json!({"termos": ["termoexterno"], "pasta": raiz}));
        // A varredura na hora não lê o .gitignore (comportamento de antes).
        assert_eq!(caminhos(&r).len(), 2, "{r}");
    }

    #[test]
    fn search_e_find_com_escopo_indexed_e_all() {
        let c = Cenario::com_indexada();
        let r = c.chamar_json(
            "search",
            json!({"termos": ["termoexterno"], "escopo": "indexed"}),
        );
        let achados = caminhos(&r).join("|");
        assert!(achados.contains("src/motor.rs"), "{r}");
        assert!(!achados.contains("nota.md"), "{r}");

        let todos = c.chamar_json(
            "search",
            json!({"termos": ["termoexterno"], "scope": "all"}),
        );
        let achados = caminhos(&todos).join("|");
        assert!(achados.contains("nota.md"), "{todos}");
        assert!(achados.contains("src/motor.rs"), "{todos}");

        let f = c.chamar_json("find", json!({"query": "motor", "escopo": "indexed"}));
        assert!(caminhos(&f).join("|").contains("src/motor.rs"), "{f}");
        let sub = c.chamar_json(
            "find",
            json!({"query": "guia", "escopo": "indexed", "pasta": "docs"}),
        );
        assert!(caminhos(&sub).join("|").contains("docs/Guia.md"), "{sub}");
        let f_todos = c.chamar_json("find", json!({"query": "nota", "escopo": "all"}));
        assert!(
            caminhos(&f_todos).join("|").contains("nota.md"),
            "{f_todos}"
        );

        let invalido = c.chamar("search", json!({"termos": ["x"], "escopo": "lua"}), 20000);
        assert!(invalido.contains("escopo"), "{invalido}");
    }

    #[test]
    fn escopo_indexed_sem_pastas_avisa() {
        let c = Cenario::novo();
        let r = c.chamar(
            "search",
            json!({"termos": ["x"], "escopo": "indexed"}),
            20000,
        );
        assert!(r.contains("Nenhuma pasta indexada"), "{r}");
    }

    #[test]
    fn get_section_resolve_nas_pastas_indexadas() {
        let c = Cenario::com_indexada();
        let r = c.chamar(
            "get_section",
            json!({"arquivo": "motor.rs", "escopo": "indexed"}),
            20000,
        );
        assert!(r.contains("src/motor.rs"), "{r}");
        let por_pasta = c.chamar(
            "get_section",
            json!({"arquivo": "docs/Guia.md", "pasta": c.raiz_externa(), "linha_inicio": 1}),
            20000,
        );
        assert!(por_pasta.contains("termoexterno no guia"), "{por_pasta}");
        let nada = c.chamar(
            "get_section",
            json!({"arquivo": "inexistente.rs", "escopo": "indexed"}),
            20000,
        );
        assert!(nada.contains("Nenhum arquivo"), "{nada}");
        // Em "all", o cofre vem primeiro.
        let do_cofre = c.chamar(
            "get_section",
            json!({"arquivo": "nota", "escopo": "all"}),
            20000,
        );
        assert!(do_cofre.contains("\"caminho\":\"nota.md\""), "{do_cofre}");
    }

    #[test]
    fn universal_marca_a_consulta_quando_usa_o_indice() {
        let c = Cenario::com_indexada();
        let guarda = c.indice.read().unwrap();
        let ctx = ContextoTools {
            indice: &guarda,
            excluidas: &[],
            extrator: &c.extrator,
            pastas_projeto: &c.pastas,
            limite_resposta: 20000,
            indexadas: c.indexadas.as_ref(),
            redator: None,
        };
        let params = |pasta: String| ParamsFindUniversal {
            query: "motor".into(),
            pasta: Some(pasta),
            limite: 10,
            ..Default::default()
        };
        let pelo_indice = find_universal(&params(c.raiz_externa()), &ctx.universal());
        assert_eq!(pelo_indice.consulta["indice"], json!("pastas_indexadas"));
        assert_eq!(pelo_indice.total, 1);
        let outra = pasta_temp("nao-indexada-");
        escrever(outra.path(), "motor.rs", "x");
        let na_hora = find_universal(
            &params(crate::externas::texto_do_caminho(outra.path())),
            &ctx.universal(),
        );
        assert!(na_hora.consulta.get("indice").is_none());
        assert_eq!(na_hora.total, 1);
    }
}
