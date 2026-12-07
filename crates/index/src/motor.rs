//! Motor de busca de notas (porte de search-engine.ts, classe VaultSearchEngine).
//! Lê do índice do cofre em memória no lugar do MetadataCache do Obsidian. Tudo é síncrono: quem
//! chama roda em `spawn_blocking`. As respostas seguem o plugin (campos, textos, dicas e ordem).
//!
//! Diferenças que não dá para evitar:
//! - A ordem "natural" das notas (a do `getMarkdownFiles` do Obsidian) vira a ordem dos caminhos
//!   (a do `BTreeMap` do índice). Ela só aparece quando o plugin não ordena (candidatas ambíguas,
//!   desempate de ordenações estáveis).
//! - `localeCompare` vira `texto::comparar_locale` (compara sem caixa e sem acentos, depois pelos
//!   acentos e pela caixa). Ele não reproduz o ICU: pontuação e símbolos seguem a ordem dos códigos
//!   Unicode, não a do ICU.
//! - O BM25 do índice do cofre também guarda as notas ignoradas e excluídas; elas nunca aparecem
//!   nos resultados (os candidatos as filtram), mas entram no df e no N, então a pontuação bruta
//!   pode diferir um pouco da do plugin quando há notas excluídas.
//! - O índice não conhece pastas ocultas (".trash", ".obsidian"): pedir uma delas em listar_pastas
//!   ou listar_arquivos dá "Pasta não encontrada" em vez de "Pasta excluída".
//! - Na consulta devolvida pela busca, `termos` e `prop` só aparecem quando não estão vazios, e
//!   `prop` sai sempre como lista (o plugin repete o que recebeu: texto único, lista ou lista vazia).
//! - O status conta a pasta raiz em `total_pastas`, como o `getAllLoadedFiles` do Obsidian; empates
//!   em `top_tags` seguem a ordem das notas (a dos caminhos aqui).

use std::collections::{HashMap, HashSet};
use std::sync::OnceLock;
use std::time::Instant;

use regex::Regex;
use serde_json::{json, Map, Value};

use crate::cabecalho::escolher_cabecalho;
use crate::cofre::{ArquivoCofre, IndiceCofre, NotaIndexada};
use crate::exclusao::{esta_excluida, ignorada, PASTA_CONFIG};
use crate::formato::{Achado, Payload};
use crate::indice::{OpcoesPontuacao, TermoConsulta};
use crate::invalidados::{extrair_chaves, linha_invalidada, status_substituido};
use crate::parser::{Cabecalho, MetadadosNota};
use crate::protecao::{redigir_achado, redigir_segredos, Redator};
use crate::texto::{
    aparar_js, comparar_locale, data_local, escapar_regex, mais_parecidos, normalizar,
    normalizar_limite, texto_seguro, tokenizar, MAX_PARECIDOS_PADRAO,
};
use crate::universal::{filtrar_baixa_pontuacao, pontuar_nome_detalhado};

/// Grupos de sinônimos: um termo de um grupo casa também com os outros do mesmo grupo.
pub const SINONIMOS: &[&[&str]] = &[
    &["acesso", "access", "credencial", "token", "auth"],
    &["instancia", "instance", "site", "dominio"],
    &["ferramenta", "tool", "funcao", "skill"],
    &["requisicao", "request", "chamada", "endpoint"],
    &["modelo", "template", "molde", "padrao"],
    &["empresa", "company", "cliente"],
    &["projeto", "project", "epico"],
    &["campo", "field", "customfield"],
    &["fila", "queue", "jsw", "jsm"],
    &["deploy", "pipeline", "release", "publicacao"],
    &["defeito", "bug", "problema", "issue", "falha"],
    &["automacao", "automation", "fluxo", "workflow"],
    &["validar", "auditar", "conferir", "checar", "verificar"],
];

/// Limite do texto de seção que a busca com ler devolve.
const LER_MAX_CARACTERES: usize = 4000;

/// Tamanho dos trechos: curto por padrão, longo só com detalhe.
const TRECHO_PADRAO: usize = 120;
const TRECHO_DETALHE: usize = 200;
const SECAO_TRECHO_DETALHE: usize = 300;
/// Notas com status: substituido continuam na lista, mas abaixo das vigentes.
const PENALIDADE_SUBSTITUIDA: f64 = 0.3;

/// Equivalente ao SearchQueryParams do TS.
#[derive(Debug, Clone, Default)]
pub struct ParamsBusca {
    pub acao: Option<String>,
    pub query: Option<String>,
    pub padrao: Option<String>,
    pub titulo: Option<String>,
    pub filtro: Option<String>,
    pub pasta: Option<String>,
    pub extensao: Option<String>,
    pub recursivo: bool,
    pub cabecalho: Option<String>,
    pub termos: Vec<String>,
    pub tag: Option<String>,
    pub filhas: Option<String>,
    pub arvore: Option<String>,
    pub profundidade: Option<i64>,
    pub backlinks: Option<String>,
    pub prop: Vec<String>,
    pub nota: Option<String>,
    pub limite: Option<i64>,
    pub offset: Option<i64>,
    pub secao: bool,
    pub detalhe: bool,
    pub ler: bool,
    pub sinonimos: bool,
    pub exato: bool,
    pub incluir_invalidados: bool,
    pub linha_inicio: Option<i64>,
    pub linha_fim: Option<i64>,
}

/// Equivalente ao LerNotaParams do TS.
#[derive(Debug, Clone, Default)]
pub struct ParamsLerNota {
    pub nota: String,
    pub frontmatter: Option<Vec<String>>,
    pub outline: Option<bool>,
    pub outlinks: Option<bool>,
    pub corpo: Option<i64>,
}

/// Motor de busca de notas sobre o índice do cofre.
pub struct MotorNotas<'a> {
    pub indice: &'a IndiceCofre,
    /// Pastas fora do índice, relativas ao cofre (já normalizadas).
    pub excluidas: &'a [String],
    pub redator: Option<&'a Redator>,
}

// ---------------------------------------------------------------------------
// Utilidades de texto (semântica do JavaScript)
// ---------------------------------------------------------------------------

fn ms_desde(inicio: Instant) -> u64 {
    u64::try_from(inicio.elapsed().as_millis()).unwrap_or(u64::MAX)
}

/// Tamanho em unidades UTF-16, como o `length` do JavaScript.
fn comprimento_utf16(texto: &str) -> usize {
    texto.encode_utf16().count()
}

/// Começo do texto com até `fim` unidades UTF-16, como o `slice(0, fim)` do JavaScript.
fn fatiar_utf16(texto: &str, fim: usize) -> String {
    let unidades: Vec<u16> = texto.encode_utf16().collect();
    if unidades.len() <= fim {
        return texto.to_string();
    }
    String::from_utf16_lossy(&unidades[..fim])
}

/// Linhas como o `split(/\r?\n/)` do JavaScript.
fn dividir_linhas(texto: &str) -> Vec<&str> {
    texto
        .split('\n')
        .map(|l| l.strip_suffix('\r').unwrap_or(l))
        .collect()
}

/// O texto quando ele é "verdadeiro" no JavaScript (não vazio).
fn nao_vazio(valor: &Option<String>) -> Option<&str> {
    valor.as_deref().filter(|s| !s.is_empty())
}

/// `normalizarLimite(valor, padrao)` do plugin, com o máximo padrão de 200.
fn limite_js(valor: Option<i64>, padrao: usize) -> usize {
    normalizar_limite(valor.map(|n| json!(n)).as_ref(), padrao, 200)
}

/// `Math.max(0, Math.floor(offset ?? 0))`.
fn offset_js(valor: Option<i64>) -> usize {
    usize::try_from(valor.unwrap_or(0).max(0)).unwrap_or(usize::MAX)
}

/// Valor "verdadeiro" no JavaScript (null, false, 0 e "" são falsos).
fn verdadeiro_js(v: &Value) -> bool {
    match v {
        Value::Null => false,
        Value::Bool(b) => *b,
        Value::Number(n) => n.as_f64().is_some_and(|f| f != 0.0),
        Value::String(s) => !s.is_empty(),
        Value::Array(_) | Value::Object(_) => true,
    }
}

/// Texto do valor como o `String()` do JavaScript.
fn string_js(v: &Value) -> String {
    match v {
        Value::Null => "null".to_string(),
        Value::Array(itens) => itens
            .iter()
            .map(|i| {
                if i.is_null() {
                    String::new()
                } else {
                    string_js(i)
                }
            })
            .collect::<Vec<_>>()
            .join(","),
        Value::Object(_) => "[object Object]".to_string(),
        outro => texto_seguro(outro),
    }
}

/// Lista vira seus itens; valor único vira lista de um (`Array.isArray(v) ? v : [v]`).
fn itens_ou_valor(valor: &Value) -> Vec<&Value> {
    match valor {
        Value::Array(itens) => itens.iter().collect(),
        outro => vec![outro],
    }
}

/// Tag sem "#" no começo e sem "/" no fim.
fn limpar_tag(tag: &str) -> &str {
    let t = tag.strip_prefix('#').unwrap_or(tag);
    t.strip_suffix('/').unwrap_or(t)
}

fn re_colchetes_pontas() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    RE.get_or_init(|| Regex::new(r"^\s*\[\[|\]\]\s*$").expect("regex colchetes"))
}

fn re_ancora_final() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    // O `.` do JavaScript não casa quebras de linha (\n, \r, U+2028 e U+2029).
    RE.get_or_init(|| Regex::new(r"[#^][^\n\r\x{2028}\x{2029}]*$").expect("regex ancora"))
}

fn re_md_final() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    RE.get_or_init(|| Regex::new(r"(?i)\.md$").expect("regex md"))
}

fn re_wikilinks() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    RE.get_or_init(|| Regex::new(r"\[\[[^\]]*\]\]").expect("regex wikilinks"))
}

fn re_links_markdown() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    RE.get_or_init(|| Regex::new(r"\[[^\]]*\]\([^)]*\)").expect("regex links"))
}

fn re_sobra_de_links() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    // `\s` do JavaScript inclui o U+FEFF; `\d` é só 0-9.
    RE.get_or_init(|| Regex::new(r"[\s\x{FEFF}\-*+>|,;:.0-9]").expect("regex sobra"))
}

/// Texto de link sem "[[" e "]]" nas pontas, sem apelido e sem âncora ("#" ou "^").
fn limpar_link(texto: &str) -> String {
    let sem_colchetes = re_colchetes_pontas().replace_all(texto, "");
    let antes_da_barra = sem_colchetes.split('|').next().unwrap_or("");
    re_ancora_final().replace(antes_da_barra, "").into_owned()
}

/// `limparValorProp` do plugin.
fn limpar_valor_prop(v: &Value) -> String {
    normalizar(&limpar_link(&texto_seguro(v)))
}

/// Só linhas de links (wikilinks, links Markdown, pontuação e números) não servem de trecho.
pub fn linha_so_links(linha: &str) -> bool {
    let sem_wikilinks = re_wikilinks().replace_all(linha, "");
    let sem_links = re_links_markdown().replace_all(&sem_wikilinks, "");
    if sem_links == linha {
        return false;
    }
    re_sobra_de_links().replace_all(&sem_links, "").is_empty()
}

/// Variantes de um termo: o grupo de sinônimos dele ou só ele.
fn variantes_de(termo: &str) -> Vec<String> {
    let t = normalizar(termo);
    for grupo in SINONIMOS {
        if grupo.contains(&t.as_str()) {
            return grupo.iter().map(|s| s.to_string()).collect();
        }
    }
    vec![t]
}

/// Regex de palavra inteira (limites a-z0-9) para as variantes.
fn regex_palavra_inteira(variantes: &[String]) -> Option<Regex> {
    let alternativas: Vec<String> = variantes.iter().map(|v| escapar_regex(v)).collect();
    Regex::new(&format!(
        "(^|[^a-z0-9])(?:{})([^a-z0-9]|$)",
        alternativas.join("|")
    ))
    .ok()
}

/// Exato: a variante precisa ser palavra inteira (limites a-z0-9), não parte de outra.
fn casa_linha(linha_normalizada: &str, termos: &[TermoConsulta], exato: bool) -> bool {
    for termo in termos {
        if exato {
            if let Some(re) = &termo.regex_exato {
                if re.is_match(linha_normalizada) {
                    return true;
                }
                continue;
            }
        }
        for variante in &termo.variantes {
            if !exato {
                if linha_normalizada.contains(variante.as_str()) {
                    return true;
                }
            } else if regex_palavra_inteira(std::slice::from_ref(variante))
                .is_some_and(|re| re.is_match(linha_normalizada))
            {
                return true;
            }
        }
    }
    false
}

/// Quantos termos distintos a linha casa (cada termo conta no máximo 1).
fn contar_termos(linha_normalizada: &str, termos: &[TermoConsulta], exato: bool) -> usize {
    termos
        .iter()
        .filter(|t| casa_linha(linha_normalizada, std::slice::from_ref(*t), exato))
        .count()
}

/// Termos viram palavras do índice; sinônimos só quando a busca não é exata.
fn montar_termos_consulta(termos: &[String], sinonimos: bool, exato: bool) -> Vec<TermoConsulta> {
    let mut consulta = Vec::new();
    for termo in termos {
        for palavra in tokenizar(termo) {
            let variantes = if sinonimos && !exato {
                variantes_de(&palavra)
            } else {
                vec![palavra]
            };
            let regex_exato = if exato && !variantes.is_empty() {
                regex_palavra_inteira(&variantes)
            } else {
                None
            };
            consulta.push(TermoConsulta {
                variantes,
                regex_exato,
            });
        }
    }
    consulta
}

/// Pasta acima do caminho ("" para a raiz).
fn pai(caminho: &str) -> &str {
    caminho.rfind('/').map_or("", |i| &caminho[..i])
}

/// Último segmento do caminho (o `name` do Obsidian).
fn nome_do_caminho(caminho: &str) -> &str {
    caminho.rsplit('/').next().unwrap_or(caminho)
}

fn mapa(pares: Vec<(&str, Value)>) -> Achado {
    let mut m = Map::new();
    for (chave, valor) in pares {
        m.insert(chave.to_string(), valor);
    }
    m
}

// ---------------------------------------------------------------------------
// Arquivo do cofre com os metadados (o TFile + getFileCache do Obsidian)
// ---------------------------------------------------------------------------

#[derive(Clone, Copy)]
struct Arq<'a> {
    arquivo: &'a ArquivoCofre,
    nota: Option<&'a NotaIndexada>,
}

impl<'a> Arq<'a> {
    fn caminho(&self) -> &'a str {
        &self.arquivo.caminho
    }

    /// Nome sem a extensão (o `basename`).
    fn nome(&self) -> &'a str {
        &self.arquivo.nome
    }

    fn mtime(&self) -> i64 {
        self.arquivo.mtime_ms
    }

    /// Nome do arquivo com a extensão (o `name`).
    fn nome_arquivo(&self) -> &'a str {
        nome_do_caminho(&self.arquivo.caminho)
    }

    /// Extensão com a caixa original (o `extension`).
    fn extensao_original(&self) -> &'a str {
        let nome = self.nome_arquivo();
        match nome.rfind('.') {
            Some(i) if i > 0 => &nome[i + 1..],
            _ => "",
        }
    }

    fn meta(&self) -> Option<&'a MetadadosNota> {
        self.nota.map(|n| &n.meta)
    }

    fn frontmatter(&self) -> Option<&'a Map<String, Value>> {
        self.meta().and_then(|m| m.frontmatter.as_ref())
    }

    fn cabecalhos(&self) -> &'a [Cabecalho] {
        self.meta().map_or(&[], |m| m.cabecalhos.as_slice())
    }

    /// `extractTags`.
    fn tags(&self) -> Vec<String> {
        self.meta()
            .map(MetadadosNota::tags_todas)
            .unwrap_or_default()
    }

    /// `extractUp`.
    fn up(&self) -> Vec<String> {
        self.meta().map(MetadadosNota::up).unwrap_or_default()
    }

    /// `extractOutlinks`.
    fn outlinks(&self) -> Vec<String> {
        self.meta().map(MetadadosNota::outlinks).unwrap_or_default()
    }
}

/// Filtro de tag: a própria tag ou uma filha dela ("dev" casa "dev/api").
fn filtrar_por_tag<'a>(files: Vec<Arq<'a>>, tag: &str) -> Vec<Arq<'a>> {
    let tag_alvo = normalizar(limpar_tag(tag));
    let prefixo = format!("{tag_alvo}/");
    files
        .into_iter()
        .filter(|f| {
            f.tags().iter().any(|t| {
                let t = normalizar(t);
                t == tag_alvo || t.starts_with(&prefixo)
            })
        })
        .collect()
}

/// Pasta relativa ao cofre, sem diferenciar maiúsculas; vazia ou "." não filtra.
fn filtrar_por_pasta<'a>(files: Vec<Arq<'a>>, pasta: Option<&str>) -> Vec<Arq<'a>> {
    let alvo = aparar_js(pasta.unwrap_or(""))
        .replace('\\', "/")
        .trim_matches('/')
        .to_lowercase();
    if alvo.is_empty() || alvo == "." {
        return files;
    }
    let prefixo = format!("{alvo}/");
    files
        .into_iter()
        .filter(|f| {
            let caminho = f.caminho().to_lowercase();
            caminho == alvo || caminho.starts_with(&prefixo)
        })
        .collect()
}

/// Uma condição de prop: chave, valor (sem valor vale só a chave) e se compara por trecho ("~=").
struct CondicaoProp {
    chave: String,
    valor: Option<String>,
    parcial: bool,
}

/// Cada condição é "chave=valor" (separa no primeiro "="); sem "=" vale só a chave. Todas precisam valer.
fn filtrar_por_prop<'a>(files: Vec<Arq<'a>>, prop: &[String]) -> Vec<Arq<'a>> {
    let condicoes: Vec<CondicaoProp> = prop
        .iter()
        .map(|s| aparar_js(s))
        .filter(|s| !s.is_empty())
        .map(|s| match s.find('=') {
            None => CondicaoProp {
                chave: normalizar(s),
                valor: None,
                parcial: false,
            },
            Some(igual) => {
                let antes = &s[..igual];
                let parcial = antes.ends_with('~');
                let chave = if parcial {
                    &antes[..antes.len() - 1]
                } else {
                    antes
                };
                CondicaoProp {
                    chave: normalizar(chave),
                    valor: Some(limpar_valor_prop(&Value::String(
                        s[igual + 1..].to_string(),
                    ))),
                    parcial,
                }
            }
        })
        .collect();

    files
        .into_iter()
        .filter(|f| {
            let Some(fm) = f.frontmatter() else {
                return false;
            };
            condicoes.iter().all(|c| {
                fm.iter().any(|(k, v)| {
                    if normalizar(k) != c.chave {
                        return false;
                    }
                    let Some(valor) = &c.valor else {
                        return true;
                    };
                    // Lista no frontmatter: basta um elemento casar.
                    itens_ou_valor(v).into_iter().any(|x| {
                        let limpo = limpar_valor_prop(x);
                        let bruto = normalizar(&string_js(x));
                        if c.parcial {
                            limpo.contains(valor.as_str()) || bruto.contains(valor.as_str())
                        } else {
                            limpo == *valor || bruto == *valor
                        }
                    })
                })
            })
        })
        .collect()
}

// ---------------------------------------------------------------------------
// Estruturas internas
// ---------------------------------------------------------------------------

/// Nota escolhida para um nome ou caminho, com as dicas que explicam a escolha.
struct Resolucao<'a> {
    arq: Option<Arq<'a>>,
    dicas: Vec<String>,
}

/// Pasta pedida já resolvida: o caminho real, as sugestões e se ela existe mas está excluída.
struct PastaResolvida {
    real: Option<String>,
    sugestoes: Vec<String>,
    excluida: bool,
}

/// Trecho e seção de uma nota para a página devolvida.
#[derive(Debug, Clone, Default)]
struct TrechoNota {
    linha: Option<usize>,
    trecho: Option<String>,
    secao_titulo: Option<String>,
    secao_linha: Option<usize>,
    secao_trecho: Option<String>,
}

struct OpcoesTrecho {
    exato: bool,
    secao: bool,
    detalhe: bool,
    incluir_invalidados: bool,
}

/// Seção lida para o `ler` da busca.
struct SecaoLida {
    titulo: Option<String>,
    linha_inicio: usize,
    conteudo: String,
}

impl<'a> MotorNotas<'a> {
    pub fn novo(indice: &'a IndiceCofre, excluidas: &'a [String]) -> MotorNotas<'a> {
        Self::com_redator(indice, excluidas, None)
    }

    pub fn com_redator(
        indice: &'a IndiceCofre,
        excluidas: &'a [String],
        redator: Option<&'a Redator>,
    ) -> MotorNotas<'a> {
        MotorNotas {
            indice,
            excluidas,
            redator,
        }
    }

    /// Pasta de sistema (ignorada sempre) ou excluída nas configurações.
    fn ignorado(&self, caminho: &str) -> bool {
        ignorada(caminho, PASTA_CONFIG) || esta_excluida(caminho, self.excluidas)
    }

    fn arq(&self, arquivo: &'a ArquivoCofre) -> Arq<'a> {
        Arq {
            arquivo,
            nota: self.indice.nota(&arquivo.caminho),
        }
    }

    /// Notas Markdown visíveis para a busca (o `getMarkdownFiles` do plugin), na ordem dos caminhos.
    fn visiveis(&self) -> Vec<Arq<'a>> {
        self.indice
            .arquivos()
            .values()
            .filter(|a| a.extensao == "md" && !self.ignorado(&a.caminho))
            .map(|a| self.arq(a))
            .collect()
    }

    /// Todos os arquivos visíveis, de qualquer extensão (`getFiles` sem os ignorados).
    fn todos_os_arquivos(&self) -> Vec<Arq<'a>> {
        self.indice
            .arquivos()
            .values()
            .filter(|a| !self.ignorado(&a.caminho))
            .map(|a| self.arq(a))
            .collect()
    }

    /// Texto do arquivo (o `cachedRead`); vazio se a leitura falhar.
    fn ler(&self, caminho: &str) -> String {
        self.indice.ler_texto(caminho).unwrap_or_default()
    }

    /// Dicas de busca de notas sem resultado; nada quando há resultados (quem chama decide).
    fn dicas_sem_resultado(
        &self,
        params: &ParamsBusca,
        universo: &[Arq<'a>],
        pediu_termos: bool,
    ) -> Vec<String> {
        let mut dicas = Vec::new();

        if let Some(tag) = nao_vazio(&params.tag) {
            let tag_sem_hash = limpar_tag(tag);
            let mut tags: Vec<String> = Vec::new();
            let mut vistas: HashSet<String> = HashSet::new();
            for f in universo {
                for t in f.tags() {
                    if vistas.insert(t.clone()) {
                        tags.push(t);
                    }
                }
            }
            let parecidas = mais_parecidos(tag_sem_hash, &tags, MAX_PARECIDOS_PADRAO);
            let mut dica = format!("Nenhuma nota com a tag '{tag}'.");
            if !parecidas.is_empty() {
                dica.push_str(&format!(" Tags parecidas: {}.", parecidas.join(", ")));
            }
            dicas.push(dica);
        }

        if let Some(titulo) = nao_vazio(&params.titulo) {
            let nomes: Vec<String> = universo.iter().map(|f| f.nome().to_string()).collect();
            let parecidos = mais_parecidos(titulo, &nomes, MAX_PARECIDOS_PADRAO);
            let mut dica = format!("Nenhuma nota com '{titulo}' no título.");
            if !parecidos.is_empty() {
                dica.push_str(&format!(" Nomes parecidos: {}.", parecidos.join(", ")));
            }
            dicas.push(dica);
        }

        if pediu_termos {
            // Exato ignora sinônimos, então a dica sugere tirar exato; sem sinônimos, sugere ligá-los.
            let complemento = if params.exato {
                " ou tire exato"
            } else if params.sinonimos {
                ""
            } else {
                ", ou use sinonimos: true"
            };
            dicas.push(format!(
                "Nenhuma nota casou com os termos. Tente menos termos{complemento}."
            ));
        }

        dicas
    }

    /// Acha a nota pelo caminho, depois pelo nome, depois por parte do nome; explica a escolha.
    fn resolver_nota(&self, files: &[Arq<'a>], alvo: &str) -> Resolucao<'a> {
        let limpo = re_md_final()
            .replace(&aparar_js(alvo).replace('\\', "/"), "")
            .into_owned();
        let chave = normalizar(&limpo);
        if chave.is_empty() {
            return Resolucao {
                arq: None,
                dicas: vec![format!("Nota não encontrada: {alvo}")],
            };
        }

        let sem_md = |caminho: &str| re_md_final().replace(caminho, "").into_owned();

        if let Some(f) = files
            .iter()
            .find(|f| normalizar(&sem_md(f.caminho())) == chave)
        {
            return Resolucao {
                arq: Some(*f),
                dicas: Vec::new(),
            };
        }

        let por_nome: Vec<Arq<'a>> = files
            .iter()
            .filter(|f| normalizar(f.nome()) == chave)
            .copied()
            .collect();
        if por_nome.len() == 1 {
            return Resolucao {
                arq: Some(por_nome[0]),
                dicas: Vec::new(),
            };
        }
        if por_nome.len() > 1 {
            let mut ordenadas = por_nome.clone();
            ordenadas.sort_by(|a, b| {
                comprimento_utf16(a.caminho())
                    .cmp(&comprimento_utf16(b.caminho()))
                    .then_with(|| comparar_locale(a.caminho(), b.caminho()))
            });
            let escolhida = ordenadas[0];
            let caminhos: Vec<&str> = ordenadas.iter().take(5).map(|f| f.caminho()).collect();
            return Resolucao {
                arq: Some(escolhida),
                dicas: vec![format!(
                    "Havia {} notas chamadas '{alvo}': {}. Usada: {}. Informe o caminho para escolher outra.",
                    por_nome.len(),
                    caminhos.join(", "),
                    escolhida.caminho()
                )],
            };
        }

        let parciais: Vec<Arq<'a>> = files
            .iter()
            .filter(|f| normalizar(f.nome()).contains(&chave))
            .copied()
            .collect();
        if parciais.len() == 1 {
            return Resolucao {
                arq: Some(parciais[0]),
                dicas: vec![format!(
                    "Nota resolvida por correspondência parcial: {}",
                    parciais[0].caminho()
                )],
            };
        }
        if parciais.len() > 1 {
            let caminhos: Vec<&str> = parciais.iter().take(5).map(|f| f.caminho()).collect();
            return Resolucao {
                arq: None,
                dicas: vec![format!(
                    "Nota ambígua '{alvo}'. Candidatas: {}",
                    caminhos.join(", ")
                )],
            };
        }

        let mut dicas = vec![format!("Nota não encontrada: {alvo}")];
        let nomes: Vec<String> = files.iter().map(|f| f.nome().to_string()).collect();
        let parecidas = mais_parecidos(alvo, &nomes, MAX_PARECIDOS_PADRAO);
        if !parecidas.is_empty() {
            dicas.push(format!("Parecidas: {}", parecidas.join(", ")));
        }
        Resolucao { arq: None, dicas }
    }

    /// Pasta pedida sem diferenciar maiúsculas nem barras; se não existir, sugere as parecidas.
    fn resolver_pasta(&self, pasta: &str) -> PastaResolvida {
        let alvo = aparar_js(pasta)
            .replace('\\', "/")
            .trim_matches('/')
            .to_string();
        if alvo.is_empty() {
            return PastaResolvida {
                real: Some(String::new()),
                sugestoes: Vec::new(),
                excluida: false,
            };
        }

        let todas: Vec<&String> = self.indice.pastas().iter().collect();
        let pastas: Vec<String> = todas
            .iter()
            .filter(|p| !self.ignorado(p))
            .map(|p| p.to_string())
            .collect();

        let alvo_minusculo = alvo.to_lowercase();
        let visivel = pastas
            .iter()
            .find(|p| **p == alvo)
            .or_else(|| pastas.iter().find(|p| p.to_lowercase() == alvo_minusculo));
        if let Some(real) = visivel {
            return PastaResolvida {
                real: Some(real.clone()),
                sugestoes: Vec::new(),
                excluida: false,
            };
        }
        // Pasta que existe mas está excluída nas configurações: diz isso, em vez de "não encontrada".
        if todas.iter().any(|p| p.to_lowercase() == alvo_minusculo) {
            return PastaResolvida {
                real: None,
                sugestoes: Vec::new(),
                excluida: true,
            };
        }
        PastaResolvida {
            real: None,
            sugestoes: mais_parecidos(&alvo, &pastas, 5),
            excluida: false,
        }
    }

    fn dicas_pasta_nao_encontrada(
        pasta: &str,
        sugestoes: &[String],
        excluida: bool,
    ) -> Vec<String> {
        if excluida {
            return vec![format!(
                "Pasta excluída nas configurações do AI Vault Search: {pasta}"
            )];
        }
        let mut dicas = vec![format!("Pasta não encontrada: {pasta}")];
        if !sugestoes.is_empty() {
            dicas.push(format!("Parecidas: {}", sugestoes.join(", ")));
        }
        dicas
    }

    /// Linha que casa mais termos (empate: a primeira) e a seção dela quando pedida.
    /// Só roda para a página devolvida.
    fn localizar_trecho(
        &self,
        arq: Arq<'a>,
        termos: &[TermoConsulta],
        opcoes: &OpcoesTrecho,
    ) -> TrechoNota {
        let texto = self.ler(arq.caminho());
        let linhas = dividir_linhas(&texto);
        let tamanho_trecho = if opcoes.detalhe {
            TRECHO_DETALHE
        } else {
            TRECHO_PADRAO
        };
        let mut achado = TrechoNota::default();

        let mut melhor = 0;
        for (i, linha) in linhas.iter().enumerate() {
            // Linha só de links repete a nota e não ajuda a ler o trecho.
            if linha_so_links(linha) {
                continue;
            }
            // Linhas invalidadas nunca viram trecho, a não ser que a consulta peça o histórico.
            if !opcoes.incluir_invalidados && linha_invalidada(linha) {
                continue;
            }
            let contagem = contar_termos(&normalizar(linha), termos, opcoes.exato);
            if contagem > melhor {
                melhor = contagem;
                achado.linha = Some(i + 1);
                achado.trecho = Some(fatiar_utf16(aparar_js(linha), tamanho_trecho));
            }
        }

        if opcoes.secao {
            let alvo = achado.linha.unwrap_or(1).saturating_sub(1);
            for h in arq.cabecalhos() {
                if h.linha <= alvo {
                    achado.secao_titulo = Some(h.titulo.clone());
                    achado.secao_linha = Some(h.linha + 1);
                    if opcoes.detalhe {
                        let fim = (h.linha + 8).min(linhas.len());
                        let inicio = h.linha.min(fim);
                        let juntas: Vec<&str> = linhas[inicio..fim]
                            .iter()
                            .copied()
                            .filter(|l| opcoes.incluir_invalidados || !linha_invalidada(l))
                            .collect();
                        achado.secao_trecho = Some(fatiar_utf16(
                            aparar_js(&juntas.join(" ")),
                            SECAO_TRECHO_DETALHE,
                        ));
                    }
                }
            }
        }

        // A seção que só repete o nome da nota não acrescenta nada.
        if achado
            .secao_titulo
            .as_deref()
            .is_some_and(|t| normalizar(t) == normalizar(arq.nome()))
        {
            achado.secao_titulo = None;
            achado.secao_linha = None;
            achado.secao_trecho = None;
        }
        achado
    }

    /// Texto da seção que contém a linha; sem cabeçalho antes dela, o trecho inicial da nota.
    fn ler_secao_do_resultado(
        &self,
        arq: Arq<'a>,
        linha: Option<usize>,
        incluir_invalidados: bool,
    ) -> SecaoLida {
        let texto = self.ler(arq.caminho());
        let linhas = dividir_linhas(&texto);
        let cabecalhos = arq.cabecalhos();
        let alvo = linha.unwrap_or(1).saturating_sub(1);

        let idx = cabecalhos.iter().rposition(|h| h.linha <= alvo);

        let (inicio, fim, titulo) = match idx {
            Some(i) => {
                let atual = &cabecalhos[i];
                let proximo = cabecalhos[i + 1..].iter().find(|h| h.nivel <= atual.nivel);
                let fim = proximo.map_or(linhas.len(), |h| h.linha);
                (atual.linha, fim, Some(atual.titulo.clone()))
            }
            None => {
                let fim = cabecalhos.first().map_or(linhas.len(), |h| h.linha);
                (0, fim, None)
            }
        };

        let fim = fim.min(linhas.len());
        let inicio_fatia = inicio.min(fim);
        let juntas: Vec<&str> = linhas[inicio_fatia..fim]
            .iter()
            .copied()
            .filter(|l| incluir_invalidados || !linha_invalidada(l))
            .collect();
        let texto = aparar_js(&juntas.join("\n")).to_string();
        let conteudo = if comprimento_utf16(&texto) > LER_MAX_CARACTERES {
            format!(
                "{}\n[... truncado; use get_section para o restante]",
                fatiar_utf16(&texto, LER_MAX_CARACTERES)
            )
        } else {
            texto
        };
        SecaoLida {
            titulo,
            linha_inicio: inicio + 1,
            conteudo,
        }
    }

    /// Campos do frontmatter que citam uma entidade sem wikilink no corpo.
    fn cita_no_frontmatter(arq: Arq<'a>, alvo: &str) -> bool {
        let Some(fm) = arq.frontmatter() else {
            return false;
        };
        for chave in ["tickets_citados", "projetos_citados", "ticket", "epico"] {
            let Some(bruto) = fm.get(chave) else {
                continue;
            };
            if bruto.is_null() {
                continue;
            }
            for item in itens_ou_valor(bruto) {
                if normalizar(&limpar_link(&texto_seguro(item))) == alvo {
                    return true;
                }
            }
        }
        false
    }

    /// Notas cujo corpo menciona o alvo como texto puro. Chaves de ticket vêm das menções
    /// guardadas no índice; os outros nomes são estreitados pelo BM25 (toda palavra presente,
    /// em modo exato) e confirmados como frase exata, então só poucas notas são lidas.
    fn mencoes_implicitas(&self, alvo_bruto: &str, files: &[Arq<'a>]) -> HashSet<String> {
        let mut achadas = HashSet::new();
        let alvo = normalizar(alvo_bruto);
        if alvo.is_empty() {
            return achadas;
        }

        if extrair_chaves(&aparar_js(alvo_bruto).to_uppercase()).contains(&alvo) {
            for f in files {
                if f.nota.is_some_and(|n| n.mencoes.contains(&alvo)) {
                    achadas.insert(f.caminho().to_string());
                }
            }
            return achadas;
        }

        let palavras = tokenizar(alvo_bruto);
        if palavras.is_empty() {
            return achadas;
        }
        // O BM25 do índice guarda também as notas ignoradas; os candidatos o limitam às visíveis.
        let visiveis: HashSet<String> = files.iter().map(|f| f.caminho().to_string()).collect();
        let mut comum: Option<HashSet<String>> = None;
        for palavra in &palavras {
            let pontos = self.indice.bm25().pontuar(
                &[TermoConsulta {
                    variantes: vec![palavra.clone()],
                    regex_exato: None,
                }],
                &OpcoesPontuacao {
                    exato: true,
                    candidatos: Some(&visiveis),
                    incluir_invalidados: true,
                },
            );
            let proximo: HashSet<String> = match comum {
                Some(c) => c.into_iter().filter(|id| pontos.contains_key(id)).collect(),
                None => pontos.into_keys().collect(),
            };
            if proximo.is_empty() {
                return achadas;
            }
            comum = Some(proximo);
        }

        let por_caminho: HashMap<&str, Arq<'a>> = files.iter().map(|f| (f.caminho(), *f)).collect();
        let escapadas: Vec<String> = palavras.iter().map(|p| escapar_regex(p)).collect();
        let Ok(frase) = Regex::new(&format!(
            "(^|[^a-z0-9]){}([^a-z0-9]|$)",
            escapadas.join("[^a-z0-9]+")
        )) else {
            return achadas;
        };
        for id in comum.unwrap_or_default() {
            let Some(f) = por_caminho.get(id.as_str()) else {
                continue;
            };
            if frase.is_match(&normalizar(&self.ler(f.caminho()))) {
                achadas.insert(id);
            }
        }
        achadas
    }
}

// ---------------------------------------------------------------------------
// Ações públicas: busca rápida, leitura de nota, tags e recentes
// ---------------------------------------------------------------------------

/// `\s` do JavaScript (inclui o U+FEFF).
fn eh_espaco_js(c: char) -> bool {
    c.is_whitespace() || c == '\u{feff}'
}

/// Payload com o tempo desde `inicio`; `restantes` só entra quando é maior que 0.
fn montar_payload(
    consulta: Achado,
    total: usize,
    inicio: Instant,
    resultados: Vec<Achado>,
    restantes: usize,
    dicas: Vec<String>,
) -> Payload {
    Payload {
        consulta,
        total,
        tempo_ms: ms_desde(inicio),
        resultados,
        truncado: None,
        restantes: (restantes > 0).then_some(restantes),
        dicas,
        estatisticas: None,
    }
}

/// Nota pontuada pelo nome na busca rápida.
struct PontuadaNome<'a> {
    arq: Arq<'a>,
    pontos: f64,
    casados: usize,
    tokens: usize,
}

impl<'a> MotorNotas<'a> {
    /// Busca rápida por nome e caminho (o `findNotes` do plugin).
    pub fn find_notes(&self, params: &ParamsBusca) -> Payload {
        let inicio = Instant::now();
        let raw_query = aparar_js(
            nao_vazio(&params.query)
                .or(nao_vazio(&params.padrao))
                .unwrap_or(""),
        )
        .to_string();
        let pasta_aparada = aparar_js(params.pasta.as_deref().unwrap_or(""));
        let pasta = pasta_aparada.strip_suffix('/').unwrap_or(pasta_aparada);
        let limite = limite_js(params.limite, 10);
        let offset = offset_js(params.offset);
        let ext_pedida = aparar_js(params.extensao.as_deref().unwrap_or("")).to_lowercase();
        let ext = if ext_pedida.is_empty() {
            "md".to_string()
        } else {
            ext_pedida
        };

        let files: Vec<Arq<'a>> = if ext == "md" {
            self.visiveis()
        } else {
            self.todos_os_arquivos()
                .into_iter()
                .filter(|f| ext == "*" || f.arquivo.extensao == ext)
                .collect()
        };
        // Antes dos filtros de pasta e tag: as dicas de resultado vazio olham o cofre todo.
        let universo = files.clone();

        let mut files = filtrar_por_pasta(files, params.pasta.as_deref());
        if let Some(tag) = nao_vazio(&params.tag) {
            files = filtrar_por_tag(files, tag);
        }

        let norm_query = normalizar(&raw_query);
        let qtd_tokens = norm_query
            .split(eh_espaco_js)
            .filter(|t| !t.is_empty())
            .count();

        let mut scored: Vec<PontuadaNome<'a>> = Vec::new();
        if qtd_tokens == 0 {
            scored = files
                .into_iter()
                .map(|arq| PontuadaNome {
                    arq,
                    pontos: 0.0,
                    casados: 0,
                    tokens: 0,
                })
                .collect();
            scored.sort_by_key(|s| std::cmp::Reverse(s.arq.mtime()));
        } else {
            // Mesma pontuação e mesmo corte de baixa pontuação do find universal.
            for arq in files {
                let d = pontuar_nome_detalhado(arq.nome(), arq.caminho(), &raw_query);
                if d.pontos == 0.0 {
                    continue;
                }
                scored.push(PontuadaNome {
                    arq,
                    pontos: d.pontos,
                    casados: d.casados,
                    tokens: d.tokens,
                });
            }
            scored = filtrar_baixa_pontuacao(scored, |s| {
                if s.tokens == 0 {
                    1.0
                } else {
                    s.casados as f64 / s.tokens as f64
                }
            });
            scored.sort_by(|a, b| {
                b.pontos
                    .partial_cmp(&a.pontos)
                    .unwrap_or(std::cmp::Ordering::Equal)
                    .then_with(|| b.arq.mtime().cmp(&a.arq.mtime()))
            });
        }

        let total = scored.len();
        let pagina: Vec<&PontuadaNome<'a>> = scored.iter().skip(offset).take(limite).collect();
        let restantes = total.saturating_sub(offset).saturating_sub(pagina.len());

        let resultados: Vec<Achado> = pagina
            .iter()
            .map(|s| {
                let mut r = mapa(vec![
                    ("tipo", json!("nota")),
                    ("caminho", json!(s.arq.caminho())),
                    ("nome", json!(s.arq.nome())),
                    ("tags", json!(s.arq.tags())),
                    ("up", json!(s.arq.up())),
                ]);
                if qtd_tokens > 0 {
                    r.insert("pontos".into(), json!(s.pontos.round() as i64));
                }
                r.insert("modificada".into(), json!(data_local(s.arq.mtime())));
                r
            })
            .collect();

        let mut dicas: Vec<String> = Vec::new();
        if total == 0 {
            if nao_vazio(&params.tag).is_some() {
                let so_tag = ParamsBusca {
                    acao: Some("buscar_rapida".into()),
                    tag: params.tag.clone(),
                    ..ParamsBusca::default()
                };
                dicas.extend(self.dicas_sem_resultado(&so_tag, &universo, false));
            }
            if !raw_query.is_empty() {
                let nomes: Vec<String> = universo.iter().map(|f| f.nome().to_string()).collect();
                let parecidos = mais_parecidos(&raw_query, &nomes, MAX_PARECIDOS_PADRAO);
                let mut dica = format!(
                    "Nenhum arquivo com '{raw_query}' no nome ou no caminho. Tente menos palavras."
                );
                if !parecidos.is_empty() {
                    dica.push_str(&format!(" Nomes parecidos: {}.", parecidos.join(", ")));
                }
                dicas.push(dica);
            }
        }

        let consulta = mapa(vec![
            ("acao", json!("buscar_rapida")),
            ("query", json!(raw_query)),
            ("pasta", json!(if pasta.is_empty() { "/" } else { pasta })),
            ("limite", json!(limite)),
        ]);
        montar_payload(consulta, total, inicio, resultados, restantes, dicas)
    }

    /// Lê uma nota numa chamada: frontmatter escolhido, esboço, links de saída e início do corpo.
    pub fn ler_nota(&self, params: &ParamsLerNota) -> Payload {
        let inicio = Instant::now();
        let resolucao = self.resolver_nota(&self.visiveis(), &params.nota);
        let Some(arq) = resolucao.arq else {
            return montar_payload(
                mapa(vec![
                    ("acao", json!("ler_nota")),
                    ("nota", json!(params.nota)),
                ]),
                0,
                inicio,
                Vec::new(),
                0,
                resolucao.dicas,
            );
        };

        let mut resultado = mapa(vec![
            ("tipo", json!("nota")),
            ("caminho", json!(arq.caminho())),
            ("nome", json!(arq.nome())),
        ]);

        // Sem `frontmatter` ou com "*" vem tudo; lista vazia não vem nada.
        let pedidas = params.frontmatter.as_ref();
        if let Some(fm) = arq.frontmatter() {
            if pedidas.is_none_or(|p| !p.is_empty()) {
                let todas = pedidas.is_none_or(|p| p.iter().any(|x| x == "*"));
                let nomes: HashSet<String> = pedidas
                    .map(|p| p.iter().map(|x| normalizar(x)).collect())
                    .unwrap_or_default();
                let mut escolhidas = Map::new();
                for (chave, valor) in fm {
                    if chave == "position" {
                        continue;
                    }
                    if todas || nomes.contains(&normalizar(chave)) {
                        escolhidas.insert(chave.clone(), valor.clone());
                    }
                }
                resultado.insert("frontmatter".into(), Value::Object(escolhidas));
            }
        }

        if params.outline != Some(false) {
            let esboco: Vec<Value> = arq
                .cabecalhos()
                .iter()
                .map(|h| json!({ "nivel": h.nivel, "titulo": h.titulo, "linha": h.linha + 1 }))
                .collect();
            resultado.insert("outline".into(), Value::Array(esboco));
        }

        if params.outlinks != Some(false) {
            resultado.insert("outlinks".into(), json!(arq.outlinks()));
        }

        // Só lê o corpo quando ele é pedido.
        if let Some(limite_corpo) = params.corpo.filter(|n| *n > 0) {
            let texto = self.ler(arq.caminho());
            let linhas = dividir_linhas(&texto);
            let mut inicio_corpo = 0;
            if linhas.first().is_some_and(|l| aparar_js(l) == "---") {
                if let Some(fecha) = linhas
                    .iter()
                    .enumerate()
                    .position(|(i, l)| i > 0 && aparar_js(l) == "---")
                {
                    inicio_corpo = fecha + 1;
                }
            }
            let corpo = aparar_js(&linhas[inicio_corpo.min(linhas.len())..].join("\n")).to_string();
            let maximo = usize::try_from(limite_corpo).unwrap_or(usize::MAX);
            if comprimento_utf16(&corpo) > maximo {
                resultado.insert("corpo".into(), json!(fatiar_utf16(&corpo, maximo)));
                resultado.insert("corpo_truncado".into(), json!(true));
            } else {
                resultado.insert("corpo".into(), json!(corpo));
            }
        }

        montar_payload(
            mapa(vec![
                ("acao", json!("ler_nota")),
                ("nota", json!(arq.nome())),
            ]),
            1,
            inicio,
            vec![redigir_achado(&resultado, self.redator)],
            0,
            resolucao.dicas,
        )
    }

    /// Tags das notas visíveis com quantas notas usam cada uma; mais usadas primeiro.
    /// Devolve o objeto `{ total, restantes?, tags: [{ tag, contagem }] }` do plugin.
    pub fn listar_tags(&self, prefixo: Option<&str>, limite: Option<i64>) -> Value {
        let mut ordem: Vec<String> = Vec::new();
        let mut contagens: HashMap<String, usize> = HashMap::new();
        for f in self.visiveis() {
            for tag in f.tags() {
                let contagem = contagens.entry(tag.clone()).or_insert(0);
                if *contagem == 0 {
                    ordem.push(tag);
                }
                *contagem += 1;
            }
        }

        let bruto = prefixo.unwrap_or("");
        let prefixo = normalizar(bruto.strip_prefix('#').unwrap_or(bruto));
        let mut lista: Vec<(String, usize)> = ordem
            .into_iter()
            .filter(|tag| normalizar(tag).starts_with(&prefixo))
            .map(|tag| {
                let c = contagens[&tag];
                (tag, c)
            })
            .collect();
        lista.sort_by(|a, b| b.1.cmp(&a.1).then_with(|| comparar_locale(&a.0, &b.0)));

        let total = lista.len();
        let limite = if limite == Some(0) {
            0
        } else {
            limite_js(limite, 50)
        };
        let tags: Vec<&(String, usize)> = if limite > 0 {
            lista.iter().take(limite).collect()
        } else {
            lista.iter().collect()
        };
        let restantes = total - tags.len();

        let mut saida = Map::new();
        saida.insert("total".into(), json!(total));
        if restantes > 0 {
            saida.insert("restantes".into(), json!(restantes));
        }
        saida.insert(
            "tags".into(),
            Value::Array(
                tags.iter()
                    .map(|(tag, contagem)| json!({ "tag": tag, "contagem": contagem }))
                    .collect(),
            ),
        );
        Value::Object(saida)
    }

    /// Notas visíveis mais recentemente modificadas, com filtro opcional de pasta e tag.
    pub fn notas_recentes(
        &self,
        limite: Option<i64>,
        pasta: Option<&str>,
        tag: Option<&str>,
    ) -> Payload {
        let inicio = Instant::now();
        let mut files = filtrar_por_pasta(self.visiveis(), pasta);
        if let Some(tag) = tag.filter(|t| !t.is_empty()) {
            files = filtrar_por_tag(files, tag);
        }

        files.sort_by_key(|f| std::cmp::Reverse(f.mtime()));
        let limite = limite_js(limite, 10);
        let resultados: Vec<Achado> = files
            .iter()
            .take(limite)
            .map(|f| {
                mapa(vec![
                    ("tipo", json!("nota")),
                    ("caminho", json!(f.caminho())),
                    ("nome", json!(f.nome())),
                    ("modificada", json!(data_local(f.mtime()))),
                ])
            })
            .collect();

        montar_payload(
            mapa(vec![("acao", json!("recentes"))]),
            files.len(),
            inicio,
            resultados,
            0,
            Vec::new(),
        )
    }
}

// ---------------------------------------------------------------------------
// Ações do search: listar pastas, listar arquivos, obter seção e status
// ---------------------------------------------------------------------------

/// Filhos diretos de cada pasta ("" é a raiz): arquivos e subpastas, como o `children` do TFolder.
#[derive(Default)]
struct FilhosPasta<'a> {
    arquivos: Vec<&'a str>,
    pastas: Vec<&'a str>,
}

/// Chave de array do JavaScript ("0", "15", ...): o `Object.entries` a põe antes das outras.
fn chave_de_indice_js(chave: &str) -> Option<u32> {
    if chave.is_empty() || !chave.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    if chave.len() > 1 && chave.starts_with('0') {
        return None;
    }
    chave.parse::<u32>().ok().filter(|n| *n < u32::MAX)
}

/// Ordem do `Object.entries` de um objeto montado na ordem de inserção: chaves de índice
/// primeiro (em ordem numérica), depois as outras na ordem em que entraram.
fn ordem_de_objeto_js(entradas: Vec<(String, usize)>) -> Vec<(String, usize)> {
    let (mut indices, outras): (Vec<_>, Vec<_>) = entradas
        .into_iter()
        .partition(|(k, _)| chave_de_indice_js(k).is_some());
    indices.sort_by_key(|(k, _)| chave_de_indice_js(k));
    indices.extend(outras);
    indices
}

impl<'a> MotorNotas<'a> {
    /// Árvore de pastas visível: filhos diretos de cada pasta, sem os ignorados.
    fn filhos_das_pastas(&self) -> HashMap<&'a str, FilhosPasta<'a>> {
        let mut filhos: HashMap<&'a str, FilhosPasta<'a>> = HashMap::new();
        filhos.entry("").or_default();
        for p in self.indice.pastas() {
            filhos.entry(p.as_str()).or_default();
            filhos.entry(pai(p)).or_default().pastas.push(p.as_str());
        }
        for caminho in self.indice.arquivos().keys() {
            filhos
                .entry(pai(caminho))
                .or_default()
                .arquivos
                .push(caminho.as_str());
        }
        filhos
    }

    /// Item de pasta com a contagem dos filhos visíveis.
    fn achado_pasta(
        &self,
        filhos: &HashMap<&'a str, FilhosPasta<'a>>,
        chave: &str,
        caminho: &str,
        nome: &str,
    ) -> Achado {
        let (arquivos, subpastas) = filhos.get(chave).map_or((0, 0), |f| {
            (
                f.arquivos.iter().filter(|c| !self.ignorado(c)).count(),
                f.pastas.iter().filter(|c| !self.ignorado(c)).count(),
            )
        });
        mapa(vec![
            ("tipo", json!("pasta")),
            ("caminho", json!(caminho)),
            ("nome", json!(nome)),
            ("total_arquivos", json!(arquivos)),
            ("total_subpastas", json!(subpastas)),
        ])
    }

    /// Busca de notas: despacha pela ação (sem ação = "buscar", a busca híbrida).
    pub fn buscar(&self, params: &ParamsBusca) -> Payload {
        let inicio = Instant::now();
        let acao = nao_vazio(&params.acao).unwrap_or("buscar");
        match acao {
            "buscar_rapida" => self.find_notes(params),
            "listar_pastas" => self.listar_pastas(params, inicio),
            "listar_arquivos" => self.listar_arquivos(params, inicio),
            "obter_secao" => self.obter_secao(params, inicio),
            "status" => self.status(inicio),
            _ => self.busca_hibrida(params, acao, inicio),
        }
    }

    /// Ação listar_pastas: subpastas da pasta pedida (ou todas abaixo dela, com recursivo).
    fn listar_pastas(&self, params: &ParamsBusca, inicio: Instant) -> Payload {
        let acao = "listar_pastas";
        let pasta_base = params.pasta.as_deref().unwrap_or("");
        let recursivo = params.recursivo;
        let resolvida = self.resolver_pasta(pasta_base);
        if !pasta_base.is_empty() && resolvida.real.is_none() {
            return montar_payload(
                mapa(vec![
                    ("acao", json!(acao)),
                    ("pasta", json!(pasta_base)),
                    ("recursivo", json!(recursivo)),
                ]),
                0,
                inicio,
                Vec::new(),
                0,
                Self::dicas_pasta_nao_encontrada(
                    pasta_base,
                    &resolvida.sugestoes,
                    resolvida.excluida,
                ),
            );
        }
        let alvo = resolvida.real.unwrap_or_default();
        let filhos = self.filhos_das_pastas();
        let mut pastas: Vec<Achado> = Vec::new();

        if recursivo {
            // A própria pasta pedida entra (a raiz como "/" e "raiz"), depois as de baixo.
            let mut pilha: Vec<String> = vec![alvo];
            while let Some(atual) = pilha.pop() {
                let caminho = if atual.is_empty() {
                    "/"
                } else {
                    atual.as_str()
                };
                if self.ignorado(caminho) {
                    continue;
                }
                let nome = if atual.is_empty() {
                    "raiz"
                } else {
                    nome_do_caminho(&atual)
                };
                pastas.push(self.achado_pasta(&filhos, &atual, caminho, nome));
                if let Some(f) = filhos.get(atual.as_str()) {
                    pilha.extend(f.pastas.iter().rev().map(|p| p.to_string()));
                }
            }
        } else if let Some(f) = filhos.get(alvo.as_str()) {
            for filha in &f.pastas {
                if self.ignorado(filha) {
                    continue;
                }
                pastas.push(self.achado_pasta(&filhos, filha, filha, nome_do_caminho(filha)));
            }
        }

        pastas.sort_by(|a, b| {
            comparar_locale(
                a["caminho"].as_str().unwrap_or(""),
                b["caminho"].as_str().unwrap_or(""),
            )
        });
        let total = pastas.len();
        montar_payload(
            mapa(vec![
                ("acao", json!(acao)),
                (
                    "pasta",
                    json!(if pasta_base.is_empty() {
                        "/"
                    } else {
                        pasta_base
                    }),
                ),
                ("recursivo", json!(recursivo)),
            ]),
            total,
            inicio,
            pastas,
            0,
            Vec::new(),
        )
    }

    /// Ação listar_arquivos: arquivos da pasta (todo o cofre sem pasta), mais recentes primeiro.
    fn listar_arquivos(&self, params: &ParamsBusca, inicio: Instant) -> Payload {
        let acao = "listar_arquivos";
        let pasta = params.pasta.as_deref().unwrap_or("");
        let ext_pedida = aparar_js(params.extensao.as_deref().unwrap_or("")).to_lowercase();
        let ext = if ext_pedida.is_empty() {
            "md".to_string()
        } else {
            ext_pedida
        };
        let recursivo = params.recursivo;
        let limite = limite_js(params.limite, 50);

        let mut todos = self.todos_os_arquivos();
        let mut pasta_existe = false;
        if !pasta.is_empty() {
            let resolvida = self.resolver_pasta(pasta);
            let Some(norm_pasta) = resolvida.real else {
                return montar_payload(
                    mapa(vec![
                        ("acao", json!(acao)),
                        ("pasta", json!(pasta)),
                        ("extensao", json!(ext)),
                        ("recursivo", json!(recursivo)),
                    ]),
                    0,
                    inicio,
                    Vec::new(),
                    0,
                    Self::dicas_pasta_nao_encontrada(
                        pasta,
                        &resolvida.sugestoes,
                        resolvida.excluida,
                    ),
                );
            };
            pasta_existe = true;
            if norm_pasta.is_empty() {
                // Raiz: sem recursivo, só os arquivos que estão direto nela.
                if !recursivo {
                    todos.retain(|f| pai(f.caminho()).is_empty());
                }
            } else if recursivo {
                let prefixo = format!("{norm_pasta}/");
                todos.retain(|f| f.caminho().starts_with(&prefixo));
            } else {
                todos.retain(|f| pai(f.caminho()) == norm_pasta);
            }
        }
        if ext != "*" {
            todos.retain(|f| f.arquivo.extensao == ext);
        }
        if let Some(filtro) = nao_vazio(&params.filtro) {
            let norm_filtro = normalizar(filtro);
            todos.retain(|f| normalizar(f.nome_arquivo()).contains(&norm_filtro));
        }

        todos.sort_by_key(|f| std::cmp::Reverse(f.mtime()));
        let total = todos.len();

        let mut dicas = Vec::new();
        if pasta_existe && total == 0 && ext != "*" {
            dicas.push(format!(
                "A pasta existe, mas não tem arquivos .{ext}. Use extensao: \"*\"{}.",
                if recursivo { "" } else { " ou recursivo: true" }
            ));
        }

        let resultados: Vec<Achado> = todos
            .iter()
            .take(limite)
            .map(|f| {
                mapa(vec![
                    ("tipo", json!("arquivo")),
                    ("caminho", json!(f.caminho())),
                    ("nome", json!(f.nome_arquivo())),
                    ("extensao", json!(f.extensao_original())),
                    ("tamanho_bytes", json!(f.arquivo.tamanho)),
                    ("modificada", json!(data_local(f.mtime()))),
                    ("tags", json!(Self::tags_da_listagem(*f))),
                ])
            })
            .collect();

        montar_payload(
            mapa(vec![
                ("acao", json!(acao)),
                ("pasta", json!(if pasta.is_empty() { "/" } else { pasta })),
                ("extensao", json!(ext)),
                ("recursivo", json!(recursivo)),
            ]),
            total,
            inicio,
            resultados,
            0,
            dicas,
        )
    }

    /// Tags da listagem de arquivos: as do frontmatter, se houver; senão as do corpo (com "#").
    fn tags_da_listagem(arq: Arq<'a>) -> Vec<String> {
        let Some(meta) = arq.meta() else {
            return Vec::new();
        };
        let do_frontmatter = meta
            .frontmatter
            .as_ref()
            .and_then(|fm| fm.get("tags"))
            .filter(|v| verdadeiro_js(v));
        let valores: Vec<Value> = match do_frontmatter {
            Some(v) => itens_ou_valor(v).into_iter().cloned().collect(),
            None => meta.tags.iter().map(|t| json!(t.tag)).collect(),
        };
        valores
            .iter()
            .map(texto_seguro)
            .filter(|t| !t.is_empty())
            .collect()
    }

    /// Ação obter_secao: intervalo de linhas, lista de cabeçalhos ou o texto de uma seção.
    fn obter_secao(&self, params: &ParamsBusca, inicio: Instant) -> Payload {
        let acao = "obter_secao";
        let nota_alvo = aparar_js(params.nota.as_deref().unwrap_or("")).to_string();
        let cabecalho_alvo: Option<String> = nao_vazio(&params.cabecalho)
            .map(|c| aparar_js(&c.to_lowercase()).to_string())
            .filter(|c| !c.is_empty());

        // Aqui valem só as pastas excluídas, como no plugin (as de sistema não saem).
        let files: Vec<Arq<'a>> = self
            .indice
            .arquivos()
            .values()
            .filter(|a| a.extensao == "md" && !esta_excluida(&a.caminho, self.excluidas))
            .map(|a| self.arq(a))
            .collect();
        let resolucao = self.resolver_nota(&files, &nota_alvo);
        let Some(arq) = resolucao.arq else {
            return montar_payload(
                mapa(vec![("acao", json!(acao)), ("nota", json!(nota_alvo))]),
                0,
                inicio,
                Vec::new(),
                0,
                resolucao.dicas,
            );
        };

        let texto = self.ler(arq.caminho());
        let linhas = dividir_linhas(&texto);

        // Intervalo de linhas (linha_inicio / linha_fim).
        if params.linha_inicio.is_some() || params.linha_fim.is_some() {
            let qtd = i64::try_from(linhas.len()).unwrap_or(i64::MAX);
            let comeco = params.linha_inicio.unwrap_or(1).max(1) - 1;
            let fim = qtd.min(params.linha_fim.unwrap_or(qtd));
            let fatia: &[&str] = if comeco < fim {
                &linhas[usize::try_from(comeco).unwrap_or(0)..usize::try_from(fim).unwrap_or(0)]
            } else {
                &[]
            };
            return montar_payload(
                mapa(vec![
                    ("acao", json!(acao)),
                    ("nota", json!(arq.nome())),
                    ("linha_inicio", json!(comeco + 1)),
                    ("linha_fim", json!(fim)),
                ]),
                1,
                inicio,
                vec![mapa(vec![
                    ("tipo", json!("nota")),
                    ("caminho", json!(arq.caminho())),
                    ("nome", json!(arq.nome())),
                    ("linha", json!(comeco + 1)),
                    (
                        "conteudo",
                        json!(redigir_segredos(&fatia.join("\n"), self.redator)),
                    ),
                ])],
                0,
                resolucao.dicas,
            );
        }

        let cabecalhos = arq.cabecalhos();
        let Some(cabecalho_alvo) = cabecalho_alvo else {
            let disponiveis: Vec<Value> = cabecalhos
                .iter()
                .map(|h| json!({ "nivel": h.nivel, "titulo": h.titulo, "linha": h.linha + 1 }))
                .collect();
            return montar_payload(
                mapa(vec![("acao", json!(acao)), ("nota", json!(arq.nome()))]),
                disponiveis.len(),
                inicio,
                vec![mapa(vec![
                    ("tipo", json!("nota")),
                    ("caminho", json!(arq.caminho())),
                    ("nome", json!(arq.nome())),
                    ("cabecalhos_disponiveis", Value::Array(disponiveis)),
                ])],
                0,
                resolucao.dicas,
            );
        };

        let Some(i) = escolher_cabecalho(cabecalhos, |h| h.titulo.as_str(), &cabecalho_alvo) else {
            let titulos: Vec<&str> = cabecalhos.iter().map(|h| h.titulo.as_str()).collect();
            let mut dicas = resolucao.dicas;
            dicas.push(format!(
                "Cabeçalho '{cabecalho_alvo}' não encontrado. Disponíveis: {}",
                titulos.join(", ")
            ));
            return montar_payload(
                mapa(vec![
                    ("acao", json!(acao)),
                    ("nota", json!(arq.nome())),
                    ("cabecalho", json!(cabecalho_alvo)),
                ]),
                0,
                inicio,
                Vec::new(),
                0,
                dicas,
            );
        };

        let h = &cabecalhos[i];
        let fim = cabecalhos[i + 1..]
            .iter()
            .find(|p| p.nivel <= h.nivel)
            .map_or(linhas.len(), |p| p.linha)
            .min(linhas.len());
        let comeco = h.linha.min(fim);
        montar_payload(
            mapa(vec![
                ("acao", json!(acao)),
                ("nota", json!(arq.nome())),
                ("cabecalho", json!(h.titulo)),
            ]),
            1,
            inicio,
            vec![mapa(vec![
                ("tipo", json!("nota")),
                ("caminho", json!(arq.caminho())),
                ("nome", json!(arq.nome())),
                ("secao_titulo", json!(h.titulo)),
                ("secao_linha", json!(h.linha + 1)),
                (
                    "conteudo",
                    json!(redigir_segredos(
                        &linhas[comeco..fim].join("\n"),
                        self.redator
                    )),
                ),
            ])],
            0,
            resolucao.dicas,
        )
    }

    /// Ação status: contagens do cofre, tags mais usadas e as notas mais recentes.
    fn status(&self, inicio: Instant) -> Payload {
        let md = self.visiveis();
        let todos = self.todos_os_arquivos();
        // O Obsidian conta a pasta raiz entre as pastas carregadas.
        let raiz = usize::from(!self.ignorado("/"));
        let total_pastas = self
            .indice
            .pastas()
            .iter()
            .filter(|p| !self.ignorado(p))
            .count()
            + raiz;

        let mut entradas: Vec<(String, usize)> = Vec::new();
        let mut posicao: HashMap<String, usize> = HashMap::new();
        for f in &md {
            for t in f.tags() {
                match posicao.get(&t) {
                    Some(&i) => entradas[i].1 += 1,
                    None => {
                        posicao.insert(t.clone(), entradas.len());
                        entradas.push((t, 1));
                    }
                }
            }
        }
        let mut top = ordem_de_objeto_js(entradas);
        top.sort_by_key(|t| std::cmp::Reverse(t.1));
        let top_tags: Vec<Value> = top
            .iter()
            .take(15)
            .map(|(tag, contagem)| json!({ "tag": tag, "contagem": contagem }))
            .collect();

        let mut recentes = md.clone();
        recentes.sort_by_key(|f| std::cmp::Reverse(f.mtime()));
        let resultados: Vec<Achado> = recentes
            .iter()
            .take(5)
            .map(|f| {
                mapa(vec![
                    ("tipo", json!("nota")),
                    ("nome", json!(f.nome())),
                    ("caminho", json!(f.caminho())),
                    ("modificada", json!(data_local(f.mtime()))),
                ])
            })
            .collect();

        let mut payload = montar_payload(
            mapa(vec![("acao", json!("status"))]),
            md.len(),
            inicio,
            resultados,
            0,
            Vec::new(),
        );
        payload.estatisticas = Some(json!({
            "total_notas": md.len(),
            "total_arquivos_geral": todos.len(),
            "total_pastas": total_pastas,
            "top_tags": top_tags,
        }));
        payload
    }

    /// Busca híbrida de notas (ação "buscar"): critérios de metadados, termos pelo índice BM25,
    /// ordenação pela pontuação bruta e trechos só da página devolvida.
    fn busca_hibrida(&self, params: &ParamsBusca, acao: &str, inicio: Instant) -> Payload {
        // Sem nenhum critério a busca não devolve o cofre inteiro; pede um critério.
        // prop vazio ([] ou [""]) não conta como critério nem filtra.
        let props_validas: Vec<String> = params
            .prop
            .iter()
            .map(|s| aparar_js(s).to_string())
            .filter(|s| !s.is_empty())
            .collect();
        let pediu_termos = params.termos.iter().any(|t| !normalizar(t).is_empty());
        let tem_criterio = pediu_termos
            || nao_vazio(&params.titulo).is_some()
            || nao_vazio(&params.nota).is_some()
            || nao_vazio(&params.filhas).is_some()
            || nao_vazio(&params.arvore).is_some()
            || nao_vazio(&params.tag).is_some()
            || nao_vazio(&params.backlinks).is_some()
            || !props_validas.is_empty();
        if !tem_criterio {
            return montar_payload(
                mapa(vec![("acao", json!(acao))]),
                0,
                inicio,
                Vec::new(),
                0,
                vec![
                    "Informe ao menos um critério: termos, tag, filhas, arvore, backlinks, prop, titulo ou nota. Para listar arquivos de uma pasta use list_files; para achar por nome use find.".to_string(),
                ],
            );
        }

        let files = self.visiveis();
        // Pasta e extensão só restringem os candidatos; as demais etapas seguem com todas as notas.
        let mut candidatos = filtrar_por_pasta(files.clone(), params.pasta.as_deref());
        let ext_bruta = aparar_js(nao_vazio(&params.extensao).unwrap_or("md"));
        let ext = ext_bruta
            .strip_prefix('.')
            .unwrap_or(ext_bruta)
            .to_lowercase();
        if ext != "*" {
            candidatos.retain(|f| f.arquivo.extensao == ext);
        }

        if let Some(titulo) = nao_vazio(&params.titulo) {
            let titulo_alvo = normalizar(titulo);
            candidatos.retain(|f| normalizar(f.nome()).contains(&titulo_alvo));
        }

        if let Some(nota) = nao_vazio(&params.nota) {
            let alvo = normalizar(nota);
            let achadas: Vec<Achado> = files
                .iter()
                .filter(|f| normalizar(f.nome()) == alvo)
                .map(|f| {
                    mapa(vec![
                        ("tipo", json!("nota")),
                        ("caminho", json!(f.caminho())),
                        ("nome", json!(f.nome())),
                        ("tags", json!(f.tags())),
                        ("up", json!(f.up())),
                        ("modificada", json!(data_local(f.mtime()))),
                    ])
                })
                .collect();
            let total = achadas.len();
            return montar_payload(
                mapa(vec![("nota", json!(nota))]),
                total,
                inicio,
                achadas,
                0,
                Vec::new(),
            );
        }

        if let Some(filhas) = nao_vazio(&params.filhas) {
            let alvo = normalizar(filhas);
            candidatos.retain(|f| f.up().iter().any(|u| normalizar(u) == alvo));
        }

        if let Some(arvore) = nao_vazio(&params.arvore) {
            let raiz_norm = normalizar(arvore);
            let raizes: Vec<&Arq<'a>> = files
                .iter()
                .filter(|f| normalizar(f.nome()) == raiz_norm)
                .collect();
            if raizes.is_empty() {
                return montar_payload(
                    mapa(vec![("acao", json!(acao)), ("arvore", json!(arvore))]),
                    0,
                    inicio,
                    Vec::new(),
                    0,
                    vec![format!("Nota raiz não encontrada: {arvore}")],
                );
            }

            // Notas filhas indexadas pelo nome do pai (up:).
            let mut filhos_de: HashMap<String, Vec<Arq<'a>>> = HashMap::new();
            for f in &files {
                for p in f.up() {
                    filhos_de.entry(normalizar(&p)).or_default().push(*f);
                }
            }

            // Busca em largura. Os caminhos já vistos (raízes incluídas) não entram de novo: ciclos param aqui.
            let max_prof = params.profundidade.filter(|p| *p > 0).unwrap_or(10);
            let mut visitados: HashSet<&str> = raizes.iter().map(|f| f.caminho()).collect();
            let mut descendentes: HashSet<&str> = HashSet::new();
            let mut nomes_nivel = vec![raiz_norm];
            let mut nivel = 1;
            while nivel <= max_prof && !nomes_nivel.is_empty() {
                let mut proximos = Vec::new();
                for nome in &nomes_nivel {
                    for filha in filhos_de.get(nome).map_or(&[][..], Vec::as_slice) {
                        if !visitados.insert(filha.caminho()) {
                            continue;
                        }
                        descendentes.insert(filha.caminho());
                        proximos.push(normalizar(filha.nome()));
                    }
                }
                nomes_nivel = proximos;
                nivel += 1;
            }

            candidatos.retain(|f| descendentes.contains(f.caminho()));
        }

        if let Some(tag) = nao_vazio(&params.tag) {
            candidatos = filtrar_por_tag(candidatos, tag);
        }

        if let Some(backlinks) = nao_vazio(&params.backlinks) {
            let alvo = normalizar(backlinks);
            let implicitas = self.mencoes_implicitas(backlinks, &files);
            candidatos.retain(|f| {
                f.outlinks().iter().any(|l| normalizar(l) == alvo)
                    || f.up().iter().any(|u| normalizar(u) == alvo)
                    || implicitas.contains(f.caminho())
                    || Self::cita_no_frontmatter(*f, &alvo)
            });
        }

        if !props_validas.is_empty() {
            candidatos = filtrar_por_prop(candidatos, &props_validas);
        }

        // Termos viram palavras do índice; sinônimos só quando a busca não é exata.
        let incluir_invalidados = params.incluir_invalidados;
        let termos_consulta =
            montar_termos_consulta(&params.termos, params.sinonimos, params.exato);
        let mut pontuacao: Option<HashMap<String, f64>> = None;

        if !termos_consulta.is_empty() {
            let conjunto: HashSet<String> =
                candidatos.iter().map(|f| f.caminho().to_string()).collect();
            let pontuados = self.indice.bm25().pontuar(
                &termos_consulta,
                &OpcoesPontuacao {
                    exato: params.exato,
                    candidatos: Some(&conjunto),
                    incluir_invalidados,
                },
            );
            candidatos.retain(|f| pontuados.contains_key(f.caminho()));
            pontuacao = Some(pontuados);
        } else if pediu_termos {
            // Termos sem nenhuma palavra buscável (só pontuação) não casam com nada.
            candidatos.clear();
        }

        // Ordena pela pontuação bruta; o campo pontos é só a versão arredondada para exibir.
        // Notas substituídas ficam abaixo das vigentes, a não ser que a consulta peça o histórico.
        let mut ranqueados: Vec<Ranqueado<'a>> = candidatos
            .into_iter()
            .map(|arq| {
                let substituida = !incluir_invalidados
                    && status_substituido(arq.frontmatter().and_then(|fm| fm.get("status")));
                let base = pontuacao
                    .as_ref()
                    .and_then(|p| p.get(arq.caminho()))
                    .copied()
                    .unwrap_or(0.0);
                let bruto = base
                    * if substituida {
                        PENALIDADE_SUBSTITUIDA
                    } else {
                        1.0
                    };
                let pontos = pontuacao
                    .as_ref()
                    .map(|_| arredondar_js(bruto * 10.0).max(1));
                Ranqueado {
                    arq,
                    bruto,
                    substituida,
                    pontos,
                }
            })
            .collect();
        ranqueados.sort_by(|a, b| {
            b.bruto
                .partial_cmp(&a.bruto)
                .unwrap_or(std::cmp::Ordering::Equal)
                .then_with(|| a.substituida.cmp(&b.substituida))
                .then_with(|| comparar_locale(a.arq.nome(), b.arq.nome()))
        });

        let total = ranqueados.len();
        let limite = limite_js(params.limite, 10);
        let offset = offset_js(params.offset);
        let pagina: Vec<&Ranqueado<'a>> = ranqueados.iter().skip(offset).take(limite).collect();
        let restantes = total.saturating_sub(offset).saturating_sub(pagina.len());

        // Trecho e seção são lidos só para a página devolvida. Campos ausentes ficam como null
        // até o fim, para guardar a posição da chave (como o undefined do objeto no plugin).
        let opcoes_trecho = OpcoesTrecho {
            exato: params.exato,
            secao: params.secao,
            detalhe: params.detalhe,
            incluir_invalidados,
        };
        let opcional = |v: Option<Value>| v.unwrap_or(Value::Null);
        let mut paginados: Vec<(Arq<'a>, Achado)> = Vec::new();
        for r in &pagina {
            let arq = r.arq;
            let achado = if termos_consulta.is_empty() {
                TrechoNota::default()
            } else {
                self.localizar_trecho(arq, &termos_consulta, &opcoes_trecho)
            };
            let fm = arq.frontmatter();
            let skill = fm
                .and_then(|m| m.get("skill"))
                .filter(|v| v.is_boolean())
                .cloned();
            let efeito = fm
                .and_then(|m| m.get("efeito"))
                .filter(|v| v.is_string())
                .cloned();
            let item = mapa(vec![
                ("tipo", json!("nota")),
                ("caminho", json!(arq.caminho())),
                ("nome", json!(arq.nome())),
                ("tags", json!(arq.tags())),
                ("up", json!(arq.up())),
                ("modificada", json!(data_local(arq.mtime()))),
                ("pontos", opcional(r.pontos.map(|p| json!(p)))),
                ("linha", opcional(achado.linha.map(|l| json!(l)))),
                ("trecho", opcional(achado.trecho.map(Value::String))),
                (
                    "secao_titulo",
                    opcional(achado.secao_titulo.map(Value::String)),
                ),
                (
                    "secao_linha",
                    opcional(achado.secao_linha.map(|l| json!(l))),
                ),
                (
                    "secao_trecho",
                    opcional(achado.secao_trecho.map(Value::String)),
                ),
                ("skill", opcional(skill)),
                ("efeito", opcional(efeito)),
            ]);
            paginados.push((arq, item));
        }

        // Com ler, só o primeiro resultado da página traz a seção em que o termo casou.
        if params.ler {
            if let Some((arq, primeiro)) = paginados.first_mut() {
                let linha = primeiro
                    .get("linha")
                    .and_then(Value::as_u64)
                    .and_then(|l| usize::try_from(l).ok());
                let sec = self.ler_secao_do_resultado(*arq, linha, incluir_invalidados);
                primeiro.insert("conteudo".into(), json!(sec.conteudo));
                if let Some(titulo) = sec.titulo {
                    primeiro.insert("secao_titulo".into(), json!(titulo));
                    primeiro.insert("secao_linha".into(), json!(sec.linha_inicio));
                }
            }
        }

        let resultados: Vec<Achado> = paginados
            .into_iter()
            .map(|(_, mut item)| {
                item.retain(|_, v| !v.is_null());
                redigir_achado(&item, self.redator)
            })
            .collect();

        let dicas = if total == 0 {
            self.dicas_sem_resultado(params, &files, pediu_termos)
        } else {
            Vec::new()
        };

        let mut consulta = mapa(vec![("acao", json!(acao))]);
        if !params.termos.is_empty() {
            consulta.insert("termos".into(), json!(params.termos));
        }
        for (chave, valor) in [
            ("tag", &params.tag),
            ("filhas", &params.filhas),
            ("arvore", &params.arvore),
            ("backlinks", &params.backlinks),
        ] {
            if let Some(v) = valor {
                consulta.insert(chave.into(), json!(v));
            }
        }
        if !params.prop.is_empty() {
            consulta.insert("prop".into(), json!(params.prop));
        }
        if incluir_invalidados {
            consulta.insert("incluir_invalidados".into(), json!(true));
        }

        montar_payload(consulta, total, inicio, resultados, restantes, dicas)
    }
}

/// Nota candidata com a pontuação bruta (para ordenar) e a arredondada (para exibir).
struct Ranqueado<'a> {
    arq: Arq<'a>,
    bruto: f64,
    substituida: bool,
    pontos: Option<i64>,
}

/// `Math.round` do JavaScript (metade sobe, em direção ao +infinito).
fn arredondar_js(x: f64) -> i64 {
    (x + 0.5).floor() as i64
}

#[cfg(test)]
mod testes {
    use super::*;
    use std::fs;
    use std::path::Path;
    use std::sync::RwLock;
    use std::time::{Duration, UNIX_EPOCH};

    use crate::cofre::reconciliar;

    const BASE_MTIME: i64 = 1_700_000_000_000;

    /// Cofre temporário com o índice já reconciliado.
    struct Cofre {
        dir: tempfile::TempDir,
        indice: IndiceCofre,
    }

    impl Cofre {
        fn motor(&self) -> MotorNotas<'_> {
            MotorNotas::novo(&self.indice, &[])
        }

        fn motor_com<'b>(&'b self, excluidas: &'b [String]) -> MotorNotas<'b> {
            MotorNotas::novo(&self.indice, excluidas)
        }

        fn escrever(&self, caminho: &str, texto: &str, mtime: i64) {
            escrever(self.dir.path(), caminho, texto, mtime);
        }

        /// Reconcilia de novo depois de mudar arquivos (o que o observador faria).
        fn recarregar(&mut self) {
            let antigo = std::mem::replace(
                &mut self.indice,
                IndiceCofre::novo(self.dir.path().to_path_buf()),
            );
            let trava = RwLock::new(antigo);
            reconciliar(&trava, None);
            self.indice = trava.into_inner().unwrap();
        }
    }

    fn escrever(pasta: &Path, caminho: &str, texto: &str, mtime: i64) {
        let abs = pasta.join(caminho);
        fs::create_dir_all(abs.parent().unwrap()).unwrap();
        fs::write(&abs, texto).unwrap();
        let arquivo = fs::File::options().write(true).open(&abs).unwrap();
        arquivo
            .set_modified(UNIX_EPOCH + Duration::from_millis(u64::try_from(mtime).unwrap()))
            .unwrap();
    }

    /// Notas com mtime opcional (padrão: como o fakeVault, base + i minutos) e arquivos extras vazios.
    fn montar(notas: &[(&str, &str, Option<i64>)], extras: &[&str]) -> Cofre {
        let dir = tempfile::Builder::new().prefix("motor").tempdir().unwrap();
        for (i, (caminho, texto, mtime)) in notas.iter().enumerate() {
            let m = mtime.unwrap_or(BASE_MTIME + i as i64 * 60_000);
            escrever(dir.path(), caminho, texto, m);
        }
        for (i, caminho) in extras.iter().enumerate() {
            escrever(dir.path(), caminho, "", BASE_MTIME + i as i64);
        }
        let trava = RwLock::new(IndiceCofre::novo(dir.path().to_path_buf()));
        reconciliar(&trava, None);
        Cofre {
            dir,
            indice: trava.into_inner().unwrap(),
        }
    }

    fn cofre(notas: &[(&str, &str)]) -> Cofre {
        let com_mtime: Vec<(&str, &str, Option<i64>)> =
            notas.iter().map(|(c, t)| (*c, *t, None)).collect();
        montar(&com_mtime, &[])
    }

    fn v(itens: &[&str]) -> Vec<String> {
        itens.iter().map(|s| s.to_string()).collect()
    }

    fn caminhos_arq(lista: &[Arq]) -> Vec<String> {
        let mut c: Vec<String> = lista.iter().map(|a| a.caminho().to_string()).collect();
        c.sort();
        c
    }

    // --- Utilidades ---

    #[test]
    fn linha_so_links_reconhece_linhas_de_links() {
        assert!(linha_so_links("- [[A]] | [[B]]"));
        assert!(!linha_so_links("veja [[A]] agora"));
        assert!(!linha_so_links("sem links"));
        assert!(linha_so_links("- [x](http://a)"));
    }

    #[test]
    fn limpar_link_tira_colchetes_apelido_e_ancora() {
        assert_eq!(limpar_link(" [[Nota|Apelido]] "), "Nota");
        assert_eq!(limpar_link("[[Nota#Seção]]"), "Nota");
        assert_eq!(limpar_link("DEVAT-45"), "DEVAT-45");
    }

    #[test]
    fn termos_com_sinonimos_e_exato() {
        let t = montar_termos_consulta(&v(&["Fluxo"]), true, false);
        assert_eq!(t.len(), 1);
        assert!(t[0].variantes.contains(&"workflow".to_string()));
        assert!(t[0].regex_exato.is_none());

        let e = montar_termos_consulta(&v(&["fluxo"]), true, true);
        assert_eq!(e[0].variantes, v(&["fluxo"]));
        assert!(casa_linha("o fluxo principal", &e, true));
        assert!(!casa_linha("varios fluxos", &e, true));
        assert!(casa_linha(
            "varios fluxos",
            &montar_termos_consulta(&v(&["flux"]), false, false),
            false
        ));
        assert_eq!(
            contar_termos(
                "acesso ao projeto",
                &montar_termos_consulta(&v(&["acesso", "projeto", "x1"]), false, false),
                false
            ),
            2
        );
    }

    // --- search-pasta.test.ts (filtro de pasta) ---

    fn cofre_pasta() -> Cofre {
        cofre(&[
            (
                "Knowledge/Referências do Cofre/X.md",
                "Anotação sobre o plano.",
            ),
            ("Knowledge/Logs/L.md", "Anotação sobre o plano."),
            ("Arquivo/Y.md", "Anotação sobre o plano."),
            ("Projetos/Z.md", "Anotação sobre o plano."),
        ])
    }

    #[test]
    fn pasta_com_acento_devolve_so_a_nota_dessa_pasta() {
        let c = cofre_pasta();
        let m = c.motor();
        let r = filtrar_por_pasta(m.visiveis(), Some("Knowledge/Referências do Cofre"));
        assert_eq!(
            caminhos_arq(&r),
            v(&["Knowledge/Referências do Cofre/X.md"])
        );
    }

    #[test]
    fn pasta_em_minusculas_e_com_barra_final_devolve_o_mesmo() {
        let c = cofre_pasta();
        let m = c.motor();
        let r = filtrar_por_pasta(m.visiveis(), Some("knowledge/referências do cofre/"));
        assert_eq!(
            caminhos_arq(&r),
            v(&["Knowledge/Referências do Cofre/X.md"])
        );
    }

    #[test]
    fn pasta_pai_devolve_as_notas_das_subpastas() {
        let c = cofre_pasta();
        let m = c.motor();
        let r = filtrar_por_pasta(m.visiveis(), Some("Knowledge"));
        assert_eq!(
            caminhos_arq(&r),
            v(&["Knowledge/Logs/L.md", "Knowledge/Referências do Cofre/X.md"])
        );
    }

    #[test]
    fn sem_pasta_ou_ponto_nao_filtra() {
        let c = cofre_pasta();
        let m = c.motor();
        assert_eq!(filtrar_por_pasta(m.visiveis(), None).len(), 4);
        assert_eq!(filtrar_por_pasta(m.visiveis(), Some(" . ")).len(), 4);
    }

    // --- search-resolver-nota.test.ts ---

    fn cofre_resolver() -> Cofre {
        cofre(&[
            (
                "Knowledge/Referência - Notificações no Telegram.md",
                "# Ref\n## Passos\ntexto\n",
            ),
            ("A/Duplicada.md", "# A\n"),
            ("B/Pasta Longa/Duplicada.md", "# B\n"),
            ("Guia Um.md", "# Um\n"),
            ("Guia Dois.md", "# Dois\n"),
        ])
    }

    const REF: &str = "Knowledge/Referência - Notificações no Telegram.md";

    #[test]
    fn resolve_com_md_no_fim() {
        let c = cofre_resolver();
        let m = c.motor();
        let r = m.resolver_nota(&m.visiveis(), "Referência - Notificações no Telegram.md");
        assert_eq!(r.arq.unwrap().caminho(), REF);
        assert!(r.dicas.is_empty());
    }

    #[test]
    fn resolve_sem_acento_e_em_minusculas() {
        let c = cofre_resolver();
        let m = c.motor();
        let r = m.resolver_nota(&m.visiveis(), "referencia - notificacoes no telegram");
        assert_eq!(r.arq.unwrap().caminho(), REF);
    }

    #[test]
    fn resolve_por_correspondencia_parcial_e_avisa() {
        let c = cofre_resolver();
        let m = c.motor();
        let r = m.resolver_nota(&m.visiveis(), "notificacoes");
        assert_eq!(r.arq.unwrap().caminho(), REF);
        assert!(r
            .dicas
            .iter()
            .any(|d| d.contains("correspondência parcial")));
    }

    #[test]
    fn nomes_repetidos_escolhem_o_caminho_mais_curto() {
        let c = cofre_resolver();
        let m = c.motor();
        let r = m.resolver_nota(&m.visiveis(), "Duplicada");
        assert_eq!(r.arq.unwrap().caminho(), "A/Duplicada.md");
        assert_eq!(
            r.dicas[0],
            "Havia 2 notas chamadas 'Duplicada': A/Duplicada.md, B/Pasta Longa/Duplicada.md. Usada: A/Duplicada.md. Informe o caminho para escolher outra."
        );
    }

    #[test]
    fn dois_parciais_nao_escolhem_nenhum() {
        let c = cofre_resolver();
        let m = c.motor();
        let r = m.resolver_nota(&m.visiveis(), "Guia");
        assert!(r.arq.is_none());
        assert!(r.dicas[0].contains("Nota ambígua"));
        assert!(r.dicas[0].contains("Guia Um.md"));
        assert!(r.dicas[0].contains("Guia Dois.md"));
    }

    #[test]
    fn erro_de_digitacao_sugere_a_parecida() {
        let c = cofre_resolver();
        let m = c.motor();
        let r = m.resolver_nota(&m.visiveis(), "Guia Ums");
        assert!(r.arq.is_none());
        assert_eq!(r.dicas[0], "Nota não encontrada: Guia Ums");
        assert!(r
            .dicas
            .iter()
            .any(|d| d.contains("Parecidas:") && d.contains("Guia Um")));
    }

    #[test]
    fn resolve_pelo_caminho_sem_md() {
        let c = cofre_resolver();
        let m = c.motor();
        let r = m.resolver_nota(
            &m.visiveis(),
            "Knowledge/Referência - Notificações no Telegram",
        );
        assert_eq!(r.arq.unwrap().caminho(), REF);
    }

    // --- search-exclusoes.test.ts ---

    fn cofre_exclusoes() -> Cofre {
        cofre(&[
            ("MCP/Tools/t.md", "# T\nalvo\n"),
            ("Notas/n.md", "# N\nalvo\n"),
            (".obsidian/x.md", "# X\nalvo\n"),
            ("scratch/s.md", "# S\nalvo\n"),
        ])
    }

    #[test]
    fn sem_configuracao_mcp_tools_entra_e_pastas_de_sistema_ficam_fora() {
        let c = cofre_exclusoes();
        assert_eq!(
            caminhos_arq(&c.motor().visiveis()),
            v(&["MCP/Tools/t.md", "Notas/n.md"])
        );
    }

    #[test]
    fn pasta_configurada_sai_das_visiveis() {
        let c = cofre_exclusoes();
        let excluidas = v(&["MCP/Tools"]);
        assert_eq!(
            caminhos_arq(&c.motor_com(&excluidas).visiveis()),
            v(&["Notas/n.md"])
        );
    }

    #[test]
    fn mencoes_implicitas_de_chave_e_de_frase() {
        let c = cofre(&[
            ("Log2.md", "# Log\nfalamos do DEVAT-45 no texto puro\n"),
            ("Log3.md", "# Log\nfalamos do DEVAT-450 só\n"),
            ("Log5.md", "# Log\no Clonador de Projetos evoluiu\n"),
            ("Log8.md", "# Log\nclonador sem a frase de projetos\n"),
        ]);
        let m = c.motor();
        let files = m.visiveis();
        let chave: Vec<String> = m
            .mencoes_implicitas("DEVAT-45", &files)
            .into_iter()
            .collect();
        assert_eq!(chave, v(&["Log2.md"]));
        let frase: Vec<String> = m
            .mencoes_implicitas("Clonador de Projetos", &files)
            .into_iter()
            .collect();
        assert_eq!(frase, v(&["Log5.md"]));
    }

    #[test]
    fn prop_separa_no_primeiro_igual_e_aceita_parcial() {
        let c = cofre(&[
            (
                "A.md",
                "---\nprojeto: \"[[Clonador|Clonador]]\"\nurl: a=b\n---\n# A\n",
            ),
            (
                "B.md",
                "---\nprojeto: \"[[Clonador de Projetos]]\"\n---\n# B\n",
            ),
        ]);
        let m = c.motor();
        assert_eq!(
            caminhos_arq(&filtrar_por_prop(m.visiveis(), &v(&["projeto=Clonador"]))),
            v(&["A.md"])
        );
        assert_eq!(
            caminhos_arq(&filtrar_por_prop(m.visiveis(), &v(&["projeto~=Clonador"]))),
            v(&["A.md", "B.md"])
        );
        assert_eq!(
            caminhos_arq(&filtrar_por_prop(m.visiveis(), &v(&["url=a=b"]))),
            v(&["A.md"])
        );
    }

    // --- Utilidades dos testes de payload ---

    fn campo<'p>(p: &'p Payload, i: usize, chave: &str) -> Option<&'p Value> {
        p.resultados.get(i).and_then(|r| r.get(chave))
    }

    fn texto_de(p: &Payload, i: usize, chave: &str) -> Option<String> {
        campo(p, i, chave)
            .and_then(|x| x.as_str())
            .map(str::to_string)
    }

    fn nomes(p: &Payload) -> Vec<String> {
        p.resultados
            .iter()
            .map(|r| r["nome"].as_str().unwrap_or("").to_string())
            .collect()
    }

    fn nomes_ordenados(p: &Payload) -> Vec<String> {
        let mut n = nomes(p);
        n.sort();
        n
    }

    fn caminhos(p: &Payload) -> Vec<String> {
        p.resultados
            .iter()
            .map(|r| r["caminho"].as_str().unwrap_or("").to_string())
            .collect()
    }

    fn caminhos_ordenados(p: &Payload) -> Vec<String> {
        let mut c = caminhos(p);
        c.sort();
        c
    }

    // --- search-find-notes.test.ts ---

    fn cofre_vazias(caminhos: &[&str]) -> Cofre {
        let notas: Vec<(&str, &str)> = caminhos.iter().map(|c| (*c, "")).collect();
        cofre(&notas)
    }

    const COMPARATIVOS: [&str; 4] = [
        "Comparativo de Eficiencia.md",
        "Eficiencia Comparativo.md",
        "relatorio de vendas.md",
        "Comparativo vendas.md",
    ];

    fn rapida(query: &str) -> ParamsBusca {
        ParamsBusca {
            query: Some(query.into()),
            ..ParamsBusca::default()
        }
    }

    #[test]
    fn find_notes_com_3_termos_corta_quem_casou_1() {
        let c = cofre_vazias(&COMPARATIVOS);
        let r = c.motor().find_notes(&rapida("Comparativo de Eficiencia"));
        assert_eq!(
            nomes_ordenados(&r),
            v(&["Comparativo de Eficiencia", "Eficiencia Comparativo"])
        );
        assert_eq!(r.total, 2);
    }

    #[test]
    fn find_notes_vendas_devolve_as_duas_com_a_palavra() {
        let c = cofre_vazias(&COMPARATIVOS);
        let r = c.motor().find_notes(&rapida("vendas"));
        assert_eq!(
            nomes_ordenados(&r),
            v(&["Comparativo vendas", "relatorio de vendas"])
        );
        assert_eq!(r.total, 2);
    }

    #[test]
    fn find_notes_sem_casamento_completo_mantem_os_parciais() {
        let c = cofre_vazias(&COMPARATIVOS);
        let r = c.motor().find_notes(&rapida("zzz vendas"));
        assert_eq!(
            nomes_ordenados(&r),
            v(&["Comparativo vendas", "relatorio de vendas"])
        );
        assert_eq!(r.total, 2);
    }

    #[test]
    fn find_notes_nome_mais_curto_primeiro() {
        let c = cofre_vazias(&["Fluxo A.md", "Outro Fluxo Longo.md"]);
        let r = c.motor().find_notes(&rapida("Fluxo"));
        assert_eq!(r.total, 2);
        assert_eq!(nomes(&r)[0], "Fluxo A");
        assert!(campo(&r, 0, "pontos").unwrap().is_i64());
    }

    #[test]
    fn find_notes_sem_consulta_lista_pela_data_mais_recente() {
        let c = cofre_vazias(&COMPARATIVOS);
        let mut p = rapida("");
        p.limite = Some(10);
        let r = c.motor().find_notes(&p);
        assert_eq!(r.total, 4);
        assert_eq!(nomes(&r)[0], "Comparativo vendas");
        assert!(campo(&r, 0, "pontos").is_none());
        assert_eq!(r.consulta["pasta"], json!("/"));
        assert_eq!(r.consulta["acao"], json!("buscar_rapida"));
    }

    // --- search-get-note.test.ts (parte do motor) ---

    const PLANO: &str = "---\nstatus: ativo\nresponsavel: Ana\ntags: [dev]\n---\n# Plano\n## Passos\nveja [[Outra Nota]] e [[Mais Uma]]\n## Fim\ntexto final longo\n";

    fn cofre_plano() -> Cofre {
        cofre(&[("Projetos/Plano.md", PLANO)])
    }

    fn ler(nota: &str) -> ParamsLerNota {
        ParamsLerNota {
            nota: nota.into(),
            ..ParamsLerNota::default()
        }
    }

    #[test]
    fn ler_nota_devolve_frontmatter_esboco_e_links() {
        let c = cofre_plano();
        let r = c.motor().ler_nota(&ler("Plano"));
        assert_eq!(r.total, 1);
        let fm = campo(&r, 0, "frontmatter").unwrap();
        assert_eq!(fm["status"], json!("ativo"));
        assert_eq!(fm["responsavel"], json!("Ana"));
        assert!(fm.get("position").is_none());
        let esboco = campo(&r, 0, "outline").unwrap().as_array().unwrap();
        assert_eq!(esboco.len(), 3);
        let niveis: Vec<i64> = esboco
            .iter()
            .map(|h| h["nivel"].as_i64().unwrap())
            .collect();
        assert_eq!(niveis, vec![1, 2, 2]);
        assert_eq!(esboco[0]["linha"], json!(6));
        assert_eq!(
            campo(&r, 0, "outlinks").unwrap(),
            &json!(["Outra Nota", "Mais Uma"])
        );
        assert!(campo(&r, 0, "corpo").is_none());
        assert_eq!(r.consulta["nota"], json!("Plano"));
    }

    #[test]
    fn ler_nota_frontmatter_com_uma_chave_sem_caixa() {
        let c = cofre_plano();
        let mut p = ler("Plano");
        p.frontmatter = Some(v(&["STATUS"]));
        let r = c.motor().ler_nota(&p);
        assert_eq!(
            campo(&r, 0, "frontmatter").unwrap(),
            &json!({ "status": "ativo" })
        );
    }

    #[test]
    fn ler_nota_lista_vazia_e_false_tiram_os_campos() {
        let c = cofre_plano();
        let p = ParamsLerNota {
            nota: "Plano".into(),
            frontmatter: Some(Vec::new()),
            outline: Some(false),
            outlinks: Some(false),
            corpo: None,
        };
        let r = c.motor().ler_nota(&p);
        assert!(campo(&r, 0, "frontmatter").is_none());
        assert!(campo(&r, 0, "outline").is_none());
        assert!(campo(&r, 0, "outlinks").is_none());
    }

    #[test]
    fn ler_nota_corpo_corta_e_marca_truncado() {
        let c = cofre_plano();
        let mut p = ler("Plano");
        p.corpo = Some(20);
        let r = c.motor().ler_nota(&p);
        let corpo = texto_de(&r, 0, "corpo").unwrap();
        assert_eq!(corpo.chars().count(), 20);
        assert!(corpo.starts_with("# Plano"));
        assert_eq!(campo(&r, 0, "corpo_truncado"), Some(&json!(true)));
    }

    #[test]
    fn ler_nota_inexistente_da_total_0_com_dica() {
        let c = cofre_plano();
        let r = c.motor().ler_nota(&ler("Inexistente"));
        assert_eq!(r.total, 0);
        assert!(r.resultados.is_empty());
        assert!(r.dicas[0].contains("Nota não encontrada"));
        assert_eq!(r.consulta["nota"], json!("Inexistente"));
    }

    // --- search-tags-recentes.test.ts e list-tags-recent.test.ts (parte do motor) ---

    fn cofre_tags() -> Cofre {
        montar(
            &[
                (
                    "Projetos/P1.md",
                    "---\nstatus: ativo\nepico: PROJ-4\ntags: [dev, dev/api]\n---\n# P1\n",
                    Some(1_700_000_003_000),
                ),
                (
                    "Projetos/P2.md",
                    "---\nstatus: ativo\ntags: [dev]\n---\n# P2\n",
                    Some(1_700_000_002_000),
                ),
                (
                    "Notas/N1.md",
                    "---\nstatus: parado\nepico: PROJ-4\nurl: a=b\ntags: [ops]\n---\n# N1\n",
                    Some(1_700_000_001_000),
                ),
            ],
            &[],
        )
    }

    #[test]
    fn listar_tags_conta_e_ordena_por_contagem_e_nome() {
        let c = cofre_tags();
        let r = c.motor().listar_tags(None, None);
        assert_eq!(
            r,
            json!({ "total": 3, "tags": [
                { "tag": "dev", "contagem": 2 },
                { "tag": "dev/api", "contagem": 1 },
                { "tag": "ops", "contagem": 1 },
            ]})
        );
    }

    #[test]
    fn listar_tags_filtra_pelo_prefixo() {
        let c = cofre_tags();
        let r = c.motor().listar_tags(Some("#dev"), None);
        assert_eq!(
            r["tags"],
            json!([{ "tag": "dev", "contagem": 2 }, { "tag": "dev/api", "contagem": 1 }])
        );
    }

    #[test]
    fn listar_tags_corta_pelo_limite_e_informa_restantes() {
        let c = cofre_tags();
        let r = c.motor().listar_tags(None, Some(1));
        assert_eq!(r["tags"], json!([{ "tag": "dev", "contagem": 2 }]));
        assert_eq!(r["total"], json!(3));
        assert_eq!(r["restantes"], json!(2));
    }

    #[test]
    fn listar_tags_prefixo_sem_tag_da_total_0() {
        let c = cofre_tags();
        let r = c.motor().listar_tags(Some("zzz"), None);
        assert_eq!(r, json!({ "total": 0, "tags": [] }));
    }

    #[test]
    fn listar_tags_limite_0_devolve_todas_acima_de_50() {
        let textos: Vec<(String, String)> = (0..55)
            .map(|i| {
                (
                    format!("Lote/n{i}.md"),
                    format!("---\ntags: [t{i}]\n---\n# n{i}\n"),
                )
            })
            .collect();
        let notas: Vec<(&str, &str, Option<i64>)> = textos
            .iter()
            .enumerate()
            .map(|(i, (c, t))| (c.as_str(), t.as_str(), Some(BASE_MTIME + i as i64)))
            .collect();
        let c = montar(&notas, &[]);
        let r = c.motor().listar_tags(None, Some(0));
        assert_eq!(r["tags"].as_array().unwrap().len(), 55);
        assert!(r.get("restantes").is_none());
        let padrao = c.motor().listar_tags(None, None);
        assert_eq!(padrao["tags"].as_array().unwrap().len(), 50);
        assert_eq!(padrao["restantes"], json!(5));
    }

    #[test]
    fn notas_recentes_em_ordem_decrescente() {
        let c = cofre_tags();
        let r = c.motor().notas_recentes(Some(2), None, None);
        assert_eq!(r.total, 3);
        assert_eq!(caminhos(&r), v(&["Projetos/P1.md", "Projetos/P2.md"]));
        assert_eq!(r.consulta, mapa(vec![("acao", json!("recentes"))]));
        assert_eq!(
            r.resultados[0].keys().cloned().collect::<Vec<_>>(),
            v(&["tipo", "caminho", "nome", "modificada"])
        );
    }

    #[test]
    fn notas_recentes_filtra_por_pasta() {
        let c = cofre_tags();
        let r = c.motor().notas_recentes(None, Some("Notas"), None);
        assert_eq!(caminhos(&r), v(&["Notas/N1.md"]));
    }

    #[test]
    fn notas_recentes_filtra_por_tag() {
        let c = cofre_tags();
        let r = c.motor().notas_recentes(None, None, Some("ops"));
        assert_eq!(caminhos(&r), v(&["Notas/N1.md"]));
        let nada = c.motor().notas_recentes(None, None, Some("zzz"));
        assert_eq!(nada.total, 0);
    }

    // --- search-listagens.test.ts ---

    fn acao(acao: &str) -> ParamsBusca {
        ParamsBusca {
            acao: Some(acao.into()),
            ..ParamsBusca::default()
        }
    }

    fn com_pasta(mut p: ParamsBusca, pasta: &str) -> ParamsBusca {
        p.pasta = Some(pasta.into());
        p
    }

    fn cofre_listagens() -> Cofre {
        cofre(&[
            ("MCP/Tools/a.md", "# A\n"),
            ("Projetos/Teste/b.md", "# B\n"),
            ("Knowledge/Logs/c.md", "# C\n"),
        ])
    }

    #[test]
    fn listar_pastas_mcp_com_barra_lista_as_subpastas() {
        let c = cofre_listagens();
        let r = c.motor().buscar(&com_pasta(acao("listar_pastas"), "mcp/"));
        assert!(r.total > 0);
        assert!(caminhos(&r).contains(&"MCP/Tools".to_string()));
    }

    #[test]
    fn listar_pastas_inexistente_sugere_a_parecida() {
        let c = cofre_listagens();
        let r = c
            .motor()
            .buscar(&com_pasta(acao("listar_pastas"), "Projeto"));
        assert_eq!(r.total, 0);
        assert!(r.resultados.is_empty());
        let dica = r.dicas.join("\n");
        assert!(dica.contains("Pasta não encontrada"));
        assert!(dica.contains("Parecidas:"));
        assert!(dica.contains("Projetos"));
    }

    #[test]
    fn listar_pastas_vazia_lista_as_da_raiz() {
        let c = cofre_listagens();
        let r = c.motor().buscar(&com_pasta(acao("listar_pastas"), ""));
        assert_eq!(caminhos_ordenados(&r), v(&["Knowledge", "MCP", "Projetos"]));
        assert!(r.dicas.is_empty());
        assert_eq!(r.consulta["pasta"], json!("/"));
    }

    #[test]
    fn listar_arquivos_acha_a_pasta_sem_caixa() {
        let c = cofre_listagens();
        let r = c
            .motor()
            .buscar(&com_pasta(acao("listar_arquivos"), "projetos/teste"));
        assert!(caminhos(&r).contains(&"Projetos/Teste/b.md".to_string()));
        assert!(r.dicas.is_empty());
    }

    #[test]
    fn listar_arquivos_pasta_inexistente_da_dica() {
        let c = cofre_listagens();
        let r = c.motor().buscar(&com_pasta(acao("listar_arquivos"), "Zzz"));
        assert_eq!(r.total, 0);
        assert!(r.resultados.is_empty());
        assert!(r.dicas.join("\n").contains("Pasta não encontrada: Zzz"));
    }

    #[test]
    fn listar_arquivos_pasta_sem_a_extensao_explica() {
        let c = cofre_listagens();
        let mut p = com_pasta(acao("listar_arquivos"), "Projetos");
        p.extensao = Some("md".into());
        let r = c.motor().buscar(&p);
        assert_eq!(r.total, 0);
        assert_eq!(
            r.dicas,
            v(&[
                "A pasta existe, mas não tem arquivos .md. Use extensao: \"*\" ou recursivo: true."
            ])
        );
    }

    #[test]
    fn listar_arquivos_pasta_vazia_lista_como_antes() {
        let c = cofre_listagens();
        let mut p = com_pasta(acao("listar_arquivos"), "");
        p.extensao = Some("md".into());
        let r = c.motor().buscar(&p);
        assert_eq!(r.total, 3);
        assert!(r.dicas.is_empty());
    }

    fn cofre_raiz() -> Cofre {
        cofre(&[
            ("r1.md", "# R1\n"),
            ("r2.md", "# R2\n"),
            ("Sub/s1.md", "# S1\n"),
        ])
    }

    #[test]
    fn listar_arquivos_raiz_sem_recursivo_so_a_raiz() {
        let c = cofre_raiz();
        let r = c.motor().buscar(&com_pasta(acao("listar_arquivos"), "/"));
        assert_eq!(caminhos_ordenados(&r), v(&["r1.md", "r2.md"]));
    }

    #[test]
    fn listar_arquivos_raiz_com_recursivo_lista_tudo() {
        let c = cofre_raiz();
        let mut p = com_pasta(acao("listar_arquivos"), "/");
        p.recursivo = true;
        let r = c.motor().buscar(&p);
        assert_eq!(caminhos_ordenados(&r), v(&["Sub/s1.md", "r1.md", "r2.md"]));
    }

    // --- list-files-tipo.test.ts (parte do motor) ---

    fn cofre_tipo() -> Cofre {
        let notas: Vec<(&str, &str, Option<i64>)> = vec![
            ("raiz.md", "# Raiz\n", None),
            ("MCP/Tools/a.md", "# A\n", None),
            ("MCP/b.md", "# B\n", None),
            ("Projetos/Teste/c.md", "# C\n", None),
        ];
        montar(&notas, &["Anexos/foto.png"])
    }

    #[test]
    fn listar_arquivos_recursivo_lista_so_arquivos_md() {
        let c = cofre_tipo();
        let mut p = acao("listar_arquivos");
        p.recursivo = true;
        let r = c.motor().buscar(&p);
        assert!(r.resultados.iter().all(|x| x["tipo"] == json!("arquivo")));
        assert_eq!(
            caminhos_ordenados(&r),
            v(&[
                "MCP/Tools/a.md",
                "MCP/b.md",
                "Projetos/Teste/c.md",
                "raiz.md"
            ])
        );
        let a = r
            .resultados
            .iter()
            .find(|x| x["caminho"] == json!("MCP/b.md"))
            .unwrap();
        assert_eq!(a["nome"], json!("b.md"));
        assert_eq!(a["extensao"], json!("md"));
        assert_eq!(a["tamanho_bytes"], json!(4));
    }

    #[test]
    fn listar_pastas_conta_arquivos_e_subpastas() {
        let c = cofre_tipo();
        let r = c.motor().buscar(&acao("listar_pastas"));
        assert!(r.resultados.iter().all(|x| x["tipo"] == json!("pasta")));
        assert_eq!(caminhos(&r), v(&["Anexos", "MCP", "Projetos"]));
        assert_eq!(r.total, 3);
        let mcp = r
            .resultados
            .iter()
            .find(|x| x["caminho"] == json!("MCP"))
            .unwrap();
        assert_eq!(mcp["total_arquivos"], json!(1));
        assert_eq!(mcp["total_subpastas"], json!(1));
    }

    #[test]
    fn listar_pastas_respeita_pasta_e_recursivo() {
        let c = cofre_tipo();
        let mut p = com_pasta(acao("listar_pastas"), "mcp");
        p.recursivo = true;
        let r = c.motor().buscar(&p);
        assert_eq!(caminhos(&r), v(&["MCP", "MCP/Tools"]));
    }

    #[test]
    fn listar_pastas_recursivo_na_raiz_inclui_a_raiz() {
        let c = cofre_tipo();
        let mut p = acao("listar_pastas");
        p.recursivo = true;
        let r = c.motor().buscar(&p);
        assert_eq!(
            caminhos(&r),
            v(&[
                "/",
                "Anexos",
                "MCP",
                "MCP/Tools",
                "Projetos",
                "Projetos/Teste"
            ])
        );
        assert_eq!(r.resultados[0]["nome"], json!("raiz"));
        assert_eq!(r.resultados[0]["total_arquivos"], json!(1));
        assert_eq!(r.resultados[0]["total_subpastas"], json!(3));
    }

    #[test]
    fn listar_arquivos_raiz_com_asterisco_traz_so_o_da_raiz() {
        let c = cofre_tipo();
        let mut p = com_pasta(acao("listar_arquivos"), "/");
        p.extensao = Some("*".into());
        let r = c.motor().buscar(&p);
        assert_eq!(caminhos(&r), v(&["raiz.md"]));
        let mut todos = acao("listar_arquivos");
        todos.extensao = Some("*".into());
        todos.recursivo = true;
        assert_eq!(c.motor().buscar(&todos).total, 5);
    }

    #[test]
    fn listar_arquivos_filtro_e_limite() {
        let c = cofre_tipo();
        let mut p = acao("listar_arquivos");
        p.recursivo = true;
        p.filtro = Some("B.MD".into());
        let r = c.motor().buscar(&p);
        assert_eq!(caminhos(&r), v(&["MCP/b.md"]));
        let mut l = acao("listar_arquivos");
        l.limite = Some(1);
        let r = c.motor().buscar(&l);
        assert_eq!(r.resultados.len(), 1);
        assert_eq!(r.total, 4);
        assert!(r.restantes.is_none());
    }

    // --- obter_secao e status ---

    #[test]
    fn obter_secao_intervalo_sem_cr() {
        let c = cofre(&[(
            "Log.md",
            "# Log\r\n## Sumario\r\n- [[Log A]] | [[Log B]]\r\n## Corpo\r\nlinha real com acesso\r\n",
        )]);
        let mut p = acao("obter_secao");
        p.nota = Some("Log".into());
        p.linha_inicio = Some(1);
        p.linha_fim = Some(3);
        let r = c.motor().buscar(&p);
        let conteudo = texto_de(&r, 0, "conteudo").unwrap();
        assert!(conteudo.contains("## Sumario"));
        assert!(!conteudo.contains('\r'));
        assert_eq!(r.consulta["linha_inicio"], json!(1));
        assert_eq!(r.consulta["linha_fim"], json!(3));
    }

    #[test]
    fn obter_secao_com_ponto_no_nome() {
        let c = cofre(&[(
            "Plano v1.2.md",
            "# Plano\n## Escopo\nDetalhe do escopo v1.2\n",
        )]);
        let mut p = acao("obter_secao");
        p.nota = Some("Plano v1.2".into());
        p.cabecalho = Some("Escopo".into());
        let r = c.motor().buscar(&p);
        assert_eq!(r.total, 1);
        assert_eq!(
            texto_de(&r, 0, "conteudo").unwrap(),
            // A última seção vai até o fim do arquivo, inclusive a linha vazia final (como no plugin).
            "## Escopo\nDetalhe do escopo v1.2\n"
        );
        assert_eq!(campo(&r, 0, "secao_linha"), Some(&json!(2)));
        assert_eq!(r.consulta["cabecalho"], json!("Escopo"));
    }

    #[test]
    fn obter_secao_cabecalho_inexistente_lista_os_disponiveis() {
        let c = cofre_plano();
        let mut p = acao("obter_secao");
        p.nota = Some("Plano".into());
        p.cabecalho = Some(" ZZZ ".into());
        let r = c.motor().buscar(&p);
        assert_eq!(r.total, 0);
        assert_eq!(
            r.dicas,
            v(&["Cabeçalho 'zzz' não encontrado. Disponíveis: Plano, Passos, Fim"])
        );
    }

    #[test]
    fn obter_secao_sem_cabecalho_lista_os_cabecalhos_e_secao_vai_ate_o_mesmo_nivel() {
        let c = cofre_plano();
        let mut p = acao("obter_secao");
        p.nota = Some("plano".into());
        let r = c.motor().buscar(&p);
        assert_eq!(r.total, 3);
        assert_eq!(
            campo(&r, 0, "cabecalhos_disponiveis").unwrap()[1],
            json!({ "nivel": 2, "titulo": "Passos", "linha": 7 })
        );
        p.cabecalho = Some("passos".into());
        let r = c.motor().buscar(&p);
        assert_eq!(
            texto_de(&r, 0, "conteudo").unwrap(),
            "## Passos\nveja [[Outra Nota]] e [[Mais Uma]]"
        );
    }

    #[test]
    fn obter_secao_nota_parcial_e_redige_segredos() {
        let token = format!("ghp_{}", "A1b2C3d4E5f6G7h8I9j0K1l2M3n4O5p6Q7r8");
        let texto = format!(
            "# Segredo\nMeu token é {token} e o placeholder {{{{secret:MEU_TOKEN}}}} fica.\n"
        );
        let c = cofre(&[("Pasta/Segredo Grande.md", texto.as_str())]);
        let mut p = acao("obter_secao");
        p.nota = Some("Segredo".into());
        p.cabecalho = Some("Segredo".into());
        let r = c.motor().buscar(&p);
        let conteudo = texto_de(&r, 0, "conteudo").unwrap();
        assert!(!conteudo.contains(&token));
        assert!(conteudo.contains("[REDIGIDO]"));
        assert!(conteudo.contains("{{secret:MEU_TOKEN}}"));
        assert_eq!(
            r.dicas,
            v(&["Nota resolvida por correspondência parcial: Pasta/Segredo Grande.md"])
        );
    }

    #[test]
    fn obter_secao_nota_inexistente() {
        let c = cofre_plano();
        let mut p = acao("obter_secao");
        p.nota = Some(" Nada ".into());
        let r = c.motor().buscar(&p);
        assert_eq!(r.total, 0);
        assert_eq!(r.dicas[0], "Nota não encontrada: Nada");
        assert_eq!(r.consulta["nota"], json!("Nada"));
    }

    #[test]
    fn listar_pastas_excluida_avisa() {
        let c = cofre(&[("MCP/tool.md", "# Tool\n")]);
        let excluidas = v(&["MCP"]);
        let r = c
            .motor_com(&excluidas)
            .buscar(&com_pasta(acao("listar_pastas"), "MCP"));
        assert_eq!(
            r.dicas,
            v(&["Pasta excluída nas configurações do AI Vault Search: MCP"])
        );
    }

    #[test]
    fn status_conta_notas_arquivos_pastas_e_tags() {
        let c = cofre_tags();
        let r = c.motor().buscar(&acao("status"));
        assert_eq!(r.total, 3);
        let e = r.estatisticas.clone().unwrap();
        assert_eq!(e["total_notas"], json!(3));
        assert_eq!(e["total_arquivos_geral"], json!(3));
        assert_eq!(e["total_pastas"], json!(3));
        // Empate fica na ordem em que a tag apareceu (Notas/N1.md vem antes de Projetos/ no cofre).
        assert_eq!(
            e["top_tags"],
            json!([
                { "tag": "dev", "contagem": 2 },
                { "tag": "ops", "contagem": 1 },
                { "tag": "dev/api", "contagem": 1 },
            ])
        );
        assert_eq!(
            r.resultados[0].keys().cloned().collect::<Vec<_>>(),
            v(&["tipo", "nome", "caminho", "modificada"])
        );
        assert_eq!(caminhos(&r)[0], "Projetos/P1.md");
    }

    #[test]
    fn ordem_de_objeto_js_poe_chaves_numericas_primeiro() {
        let r = ordem_de_objeto_js(vec![
            ("b".into(), 1),
            ("10".into(), 1),
            ("2".into(), 1),
            ("02".into(), 1),
        ]);
        let chaves: Vec<&str> = r.iter().map(|(k, _)| k.as_str()).collect();
        assert_eq!(chaves, vec!["2", "10", "b", "02"]);
    }

    // --- search-paginacao.test.ts (busca rápida) ---

    fn cofre_paginacao() -> Cofre {
        let textos: Vec<String> = (1..=25).map(|i| format!("N{i:02}.md")).collect();
        let notas: Vec<(&str, &str)> = textos
            .iter()
            .map(|c| (c.as_str(), "---\ntags: [automacao]\n---\nTexto com alvo.\n"))
            .collect();
        cofre(&notas)
    }

    #[test]
    fn find_notes_offset_5_limite_5() {
        let c = cofre_paginacao();
        let mut p = rapida("N");
        p.limite = Some(5);
        p.offset = Some(5);
        let r = c.motor().find_notes(&p);
        assert_eq!(r.resultados.len(), 5);
        assert_eq!(r.restantes, Some(15));
    }

    #[test]
    fn find_notes_sem_casamento_da_dica_de_nome() {
        let c = cofre_paginacao();
        let r = c.motor().buscar(&ParamsBusca {
            acao: Some("buscar_rapida".into()),
            query: Some("zzzz".into()),
            ..ParamsBusca::default()
        });
        assert_eq!(r.total, 0);
        assert!(r.dicas[0].contains("Nenhum arquivo com 'zzzz'"));
    }

    // --- Busca híbrida: utilidades ---

    fn termos(t: &[&str]) -> ParamsBusca {
        ParamsBusca {
            termos: v(t),
            ..ParamsBusca::default()
        }
    }

    fn busca_props(prop: &[&str]) -> ParamsBusca {
        ParamsBusca {
            prop: v(prop),
            ..ParamsBusca::default()
        }
    }

    // --- search-paginacao.test.ts (busca de notas) ---

    #[test]
    fn busca_primeira_pagina_de_10_de_25() {
        let c = cofre_paginacao();
        let mut p = termos(&["alvo"]);
        p.limite = Some(10);
        let r = c.motor().buscar(&p);
        assert_eq!(r.total, 25);
        assert_eq!(r.resultados.len(), 10);
        assert_eq!(r.restantes, Some(15));
    }

    #[test]
    fn busca_offset_10_traz_os_seguintes() {
        let c = cofre_paginacao();
        let mut p = termos(&["alvo"]);
        p.limite = Some(10);
        let primeira = c.motor().buscar(&p);
        p.offset = Some(10);
        let segunda = c.motor().buscar(&p);
        assert_eq!(segunda.resultados.len(), 10);
        let nomes_primeira: HashSet<String> = nomes(&primeira).into_iter().collect();
        assert!(!nomes(&segunda).iter().any(|n| nomes_primeira.contains(n)));
        assert_eq!(segunda.restantes, Some(5));
    }

    #[test]
    fn busca_offset_20_traz_as_5_ultimas_sem_restantes() {
        let c = cofre_paginacao();
        let mut p = termos(&["alvo"]);
        p.limite = Some(10);
        p.offset = Some(20);
        let r = c.motor().buscar(&p);
        assert_eq!(r.resultados.len(), 5);
        assert!(r.restantes.is_none());
    }

    #[test]
    fn busca_offset_alem_do_total_nao_devolve_nada() {
        let c = cofre_paginacao();
        let mut p = termos(&["alvo"]);
        p.limite = Some(10);
        p.offset = Some(30);
        let r = c.motor().buscar(&p);
        assert!(r.resultados.is_empty());
        assert_eq!(r.total, 25);
    }

    #[test]
    fn busca_tag_errada_sugere_a_parecida() {
        let c = cofre_paginacao();
        let r = c.motor().buscar(&ParamsBusca {
            tag: Some("autmacao".into()),
            ..ParamsBusca::default()
        });
        assert_eq!(r.total, 0);
        assert_eq!(
            r.dicas[0],
            "Nenhuma nota com a tag 'autmacao'. Tags parecidas: automacao."
        );
    }

    #[test]
    fn busca_termos_sem_resultado_sugerem_sinonimos() {
        let c = cofre_paginacao();
        let r = c.motor().buscar(&termos(&["inexistentezzz"]));
        assert_eq!(
            r.dicas,
            v(&["Nenhuma nota casou com os termos. Tente menos termos, ou use sinonimos: true."])
        );
        let mut exato = termos(&["inexistentezzz"]);
        exato.exato = true;
        assert_eq!(
            c.motor().buscar(&exato).dicas,
            v(&["Nenhuma nota casou com os termos. Tente menos termos ou tire exato."])
        );
    }

    #[test]
    fn busca_sem_dicas_quando_ha_resultados() {
        let c = cofre_paginacao();
        let r = c.motor().buscar(&termos(&["alvo"]));
        assert_eq!(r.total, 25);
        assert!(r.dicas.is_empty());
        assert!(campo(&r, 0, "pontos").unwrap().as_i64().unwrap() >= 1);
        assert_eq!(r.consulta["acao"], json!("buscar"));
        assert_eq!(r.consulta["termos"], json!(["alvo"]));
        assert!(r.consulta.get("incluir_invalidados").is_none());
    }

    // --- search-tags-recentes.test.ts e list-tags-recent.test.ts (prop pela busca) ---

    #[test]
    fn busca_prop_com_tag() {
        let c = cofre_tags();
        let mut p = busca_props(&["status=ativo"]);
        p.tag = Some("dev".into());
        let r = c.motor().buscar(&p);
        assert_eq!(
            caminhos_ordenados(&r),
            v(&["Projetos/P1.md", "Projetos/P2.md"])
        );
    }

    #[test]
    fn busca_prop_em_lista_vale_a_conjuncao() {
        let c = cofre_tags();
        let r = c
            .motor()
            .buscar(&busca_props(&["status=ativo", "epico=PROJ-4"]));
        assert_eq!(caminhos(&r), v(&["Projetos/P1.md"]));
        assert_eq!(r.consulta["prop"], json!(["status=ativo", "epico=PROJ-4"]));
    }

    #[test]
    fn busca_prop_so_com_a_chave() {
        let c = cofre_tags();
        let r = c.motor().buscar(&busca_props(&["epico"]));
        assert_eq!(
            caminhos_ordenados(&r),
            v(&["Notas/N1.md", "Projetos/P1.md"])
        );
        assert!(campo(&r, 0, "pontos").is_none());
    }

    #[test]
    fn busca_prop_separa_no_primeiro_igual() {
        let c = cofre_tags();
        let r = c.motor().buscar(&busca_props(&["url=a=b"]));
        assert_eq!(caminhos(&r), v(&["Notas/N1.md"]));
    }

    #[test]
    fn busca_prop_vazio_sozinho_pede_criterio() {
        let c = cofre(&[("Soltas/Sem.md", "# Sem\nTexto com palavra zebra aqui.\n")]);
        let r = c.motor().buscar(&busca_props(&[]));
        assert_eq!(r.total, 0);
        assert!(r.dicas[0].starts_with("Informe ao menos um critério"));
        let branco = c.motor().buscar(&busca_props(&["  "]));
        assert!(branco.dicas[0].starts_with("Informe ao menos um critério"));
    }

    #[test]
    fn busca_prop_vazio_com_termos_nao_tira_nota_sem_frontmatter() {
        let c = cofre(&[("Soltas/Sem.md", "# Sem\nTexto com palavra zebra aqui.\n")]);
        let r = c.motor().buscar(&termos(&["zebra"]));
        assert_eq!(caminhos(&r), v(&["Soltas/Sem.md"]));
    }

    // --- search-indice.test.ts ---

    #[test]
    fn indice_termo_no_titulo_vem_antes_do_corpo() {
        let c = cofre(&[
            ("Corpo.md", "# Outra\nlinha alvo\n"),
            ("Alvo.md", "# Título\nlinha neutra\n"),
        ]);
        let r = c.motor().buscar(&termos(&["alvo"]));
        assert_eq!(nomes(&r), v(&["Alvo", "Corpo"]));
    }

    #[test]
    fn indice_nota_alterada_e_achada_pelo_termo_novo() {
        let mut c = cofre(&[
            ("Notas/Mut.md", "# Mut\nlinha velha antigo\n"),
            ("Notas/Outra.md", "# Outra\nlinha outra\n"),
        ]);
        assert_eq!(
            caminhos(&c.motor().buscar(&termos(&["antigo"]))),
            v(&["Notas/Mut.md"])
        );
        c.escrever("Notas/Mut.md", "texto novo zzz\n", BASE_MTIME + 999_000);
        c.recarregar();
        assert_eq!(
            caminhos(&c.motor().buscar(&termos(&["zzz"]))),
            v(&["Notas/Mut.md"])
        );
        assert!(caminhos(&c.motor().buscar(&termos(&["antigo"]))).is_empty());
    }

    #[test]
    fn indice_nota_excluida_sai_dos_resultados() {
        let c = cofre(&[
            ("Publica/a.md", "# A\nalvo\n"),
            ("Privada/b.md", "# B\nalvo\n"),
        ]);
        assert_eq!(
            caminhos_ordenados(&c.motor().buscar(&termos(&["alvo"]))),
            v(&["Privada/b.md", "Publica/a.md"])
        );
        let excluidas = v(&["Privada"]);
        assert_eq!(
            caminhos(&c.motor_com(&excluidas).buscar(&termos(&["alvo"]))),
            v(&["Publica/a.md"])
        );
    }

    #[test]
    fn indice_total_reflete_tudo_e_limite_corta_a_pagina() {
        let textos: Vec<(String, String)> = (0..25)
            .map(|i| (format!("Lote/n{i}.md"), format!("# N{i}\nalvo\n")))
            .collect();
        let notas: Vec<(&str, &str)> = textos
            .iter()
            .map(|(c, t)| (c.as_str(), t.as_str()))
            .collect();
        let c = cofre(&notas);
        let mut p = termos(&["alvo"]);
        p.limite = Some(10);
        let r = c.motor().buscar(&p);
        assert_eq!(r.total, 25);
        assert_eq!(r.resultados.len(), 10);
    }

    // --- search-sinonimos.test.ts (motor) ---

    fn cofre_sinonimos() -> Cofre {
        cofre(&[
            ("A.md", "tratamos a automacao do processo"),
            ("B.md", "o fluxo principal"),
            ("C.md", "vários fluxos paralelos"),
        ])
    }

    #[test]
    fn sinonimos_desligados_por_padrao() {
        let c = cofre_sinonimos();
        let r = c.motor().buscar(&termos(&["fluxo"]));
        assert_eq!(nomes_ordenados(&r), v(&["B", "C"]));
        assert_eq!(r.total, 2);
    }

    #[test]
    fn sinonimos_ligados_acham_automacao() {
        let c = cofre_sinonimos();
        let mut p = termos(&["fluxo"]);
        p.sinonimos = true;
        let r = c.motor().buscar(&p);
        assert_eq!(nomes_ordenados(&r), v(&["A", "B", "C"]));
        assert_eq!(r.total, 3);
    }

    #[test]
    fn exato_nao_casa_parte_da_palavra() {
        let c = cofre_sinonimos();
        let mut p = termos(&["fluxo"]);
        p.exato = true;
        let r = c.motor().buscar(&p);
        assert_eq!(nomes(&r), v(&["B"]));
        assert_eq!(r.total, 1);
    }

    #[test]
    fn exato_desliga_os_sinonimos() {
        let c = cofre_sinonimos();
        let mut p = termos(&["fluxo"]);
        p.exato = true;
        p.sinonimos = true;
        assert_eq!(nomes(&c.motor().buscar(&p)), v(&["B"]));
    }

    #[test]
    fn sem_exato_flux_casa_trecho_de_palavra() {
        let c = cofre_sinonimos();
        let r = c.motor().buscar(&termos(&["flux"]));
        assert_eq!(nomes_ordenados(&r), v(&["B", "C"]));
    }

    #[test]
    fn sinonimo_fluxo_acha_workflow() {
        let c = cofre(&[
            ("W.md", "# W\nnovo workflow de entrega\n"),
            ("X.md", "# X\nnada a ver\n"),
        ]);
        assert_eq!(c.motor().buscar(&termos(&["fluxo"])).total, 0);
        let mut p = termos(&["fluxo"]);
        p.sinonimos = true;
        let r = c.motor().buscar(&p);
        assert_eq!(nomes(&r), v(&["W"]));
        assert_eq!(
            texto_de(&r, 0, "trecho").as_deref(),
            Some("novo workflow de entrega")
        );
    }

    // --- search-trechos.test.ts ---

    fn conteudo_longo() -> String {
        format!("# A\n## Passos\nacesso {}\n", "x".repeat(250))
    }

    #[test]
    fn trecho_padrao_de_120_sem_trecho_de_secao() {
        let texto = conteudo_longo();
        let c = cofre(&[("Notas/A.md", texto.as_str())]);
        let mut p = termos(&["acesso"]);
        p.secao = true;
        let r = c.motor().buscar(&p);
        assert_eq!(texto_de(&r, 0, "trecho").unwrap().len(), 120);
        assert!(campo(&r, 0, "secao_trecho").is_none());
        assert_eq!(texto_de(&r, 0, "secao_titulo").as_deref(), Some("Passos"));
        assert_eq!(campo(&r, 0, "secao_linha"), Some(&json!(2)));
    }

    #[test]
    fn trecho_detalhe_de_200_e_secao_de_ate_300() {
        let texto = conteudo_longo();
        let c = cofre(&[("Notas/A.md", texto.as_str())]);
        let mut p = termos(&["acesso"]);
        p.secao = true;
        p.detalhe = true;
        let r = c.motor().buscar(&p);
        assert_eq!(texto_de(&r, 0, "trecho").unwrap().len(), 200);
        assert!(texto_de(&r, 0, "secao_trecho").unwrap().len() <= 300);
    }

    #[test]
    fn trecho_sem_cr_de_quebras_crlf() {
        let c = cofre(&[(
            "Log.md",
            "# Log\r\n## Sumario\r\n- [[Log A]] | [[Log B]]\r\n## Corpo\r\nlinha real com acesso\r\n",
        )]);
        let r = c.motor().buscar(&termos(&["acesso"]));
        assert_eq!(
            texto_de(&r, 0, "trecho").as_deref(),
            Some("linha real com acesso")
        );
    }

    #[test]
    fn trecho_pula_linha_so_de_wikilinks() {
        let c = cofre(&[(
            "Doc.md",
            "# Doc\n- [[Guia de acesso]] | [[Outro acesso]]\ntexto real sobre acesso\n",
        )]);
        let r = c.motor().buscar(&termos(&["acesso"]));
        assert_eq!(
            texto_de(&r, 0, "trecho").as_deref(),
            Some("texto real sobre acesso")
        );
    }

    #[test]
    fn trecho_omite_secao_com_o_nome_da_nota() {
        let c = cofre(&[
            ("Projeto X.md", "# Projeto X\nacesso aqui\n"),
            (
                "Outra/Projeto Y.md",
                "# Projeto Y\n## Detalhe\nacesso aqui\n",
            ),
        ]);
        let mut p = termos(&["acesso"]);
        p.secao = true;
        let r = c.motor().buscar(&p);
        let por_nome: HashMap<String, &Achado> = r
            .resultados
            .iter()
            .map(|x| (x["nome"].as_str().unwrap().to_string(), x))
            .collect();
        assert!(por_nome["Projeto X"].get("secao_titulo").is_none());
        assert_eq!(por_nome["Projeto Y"]["secao_titulo"], json!("Detalhe"));
    }

    #[test]
    fn trecho_linha_com_mais_termos_e_empate_na_primeira() {
        let c = cofre(&[(
            "Notas/T.md",
            "# Nota\nacesso solto\nacesso ao projeto novo\nprojeto sozinho\n",
        )]);
        let dois = c.motor().buscar(&termos(&["acesso", "projeto"]));
        assert_eq!(
            texto_de(&dois, 0, "trecho").as_deref(),
            Some("acesso ao projeto novo")
        );
        assert_eq!(campo(&dois, 0, "linha"), Some(&json!(3)));

        let empate = c.motor().buscar(&termos(&["acesso"]));
        assert_eq!(
            texto_de(&empate, 0, "trecho").as_deref(),
            Some("acesso solto")
        );
        assert_eq!(campo(&empate, 0, "linha"), Some(&json!(2)));

        let mut exato = termos(&["acesso", "proj"]);
        exato.exato = true;
        let r = c.motor().buscar(&exato);
        assert_eq!(texto_de(&r, 0, "trecho").as_deref(), Some("acesso solto"));
    }

    #[test]
    fn trecho_na_ultima_linha_antes_de_cabecalho_fica_na_secao_anterior() {
        let c = cofre(&[(
            "Nota.md",
            "# Intro\nlinha 2\npalavraAlvo na ultima linha da intro\n## Outra Secao\nconteudo da outra\n",
        )]);
        let mut p = termos(&["palavraAlvo"]);
        p.secao = true;
        let r = c.motor().buscar(&p);
        assert_eq!(r.resultados.len(), 1);
        assert_eq!(campo(&r, 0, "linha"), Some(&json!(3)));
        assert_eq!(texto_de(&r, 0, "secao_titulo").as_deref(), Some("Intro"));
    }

    // --- search-ler.test.ts ---

    fn cofre_ler() -> Cofre {
        cofre(&[
            (
                "Notas/Acesso Fluxo.md",
                "# Fluxo\n## Passos\nfaca o acesso ao jira\ndepois confira\n## Outra\ntexto de outra secao\n",
            ),
            ("Notas/Outra.md", "# Outra\nacesso no corpo\n"),
        ])
    }

    #[test]
    fn ler_traz_a_secao_so_do_primeiro_resultado() {
        let c = cofre_ler();
        let mut p = termos(&["acesso"]);
        p.ler = true;
        let r = c.motor().buscar(&p);
        assert_eq!(nomes(&r)[0], "Acesso Fluxo");
        let conteudo = texto_de(&r, 0, "conteudo").unwrap();
        assert!(conteudo.contains("faca o acesso ao jira"));
        assert!(conteudo.contains("depois confira"));
        assert!(!conteudo.contains("texto de outra secao"));
        assert_eq!(texto_de(&r, 0, "secao_titulo").as_deref(), Some("Passos"));
        assert_eq!(campo(&r, 0, "secao_linha"), Some(&json!(2)));
        assert!(campo(&r, 1, "conteudo").is_none());
        // conteudo entra por último, como a chave nova no objeto do plugin.
        assert_eq!(
            r.resultados[0].keys().next_back().map(String::as_str),
            Some("conteudo")
        );
    }

    #[test]
    fn sem_ler_nao_ha_conteudo() {
        let c = cofre_ler();
        let r = c.motor().buscar(&termos(&["acesso"]));
        assert!(!r.resultados.is_empty());
        assert!(r.resultados.iter().all(|x| x.get("conteudo").is_none()));
    }

    #[test]
    fn ler_trunca_secao_grande() {
        let texto = format!("# Big\n## Grande\nacesso {}\n", "x".repeat(6000));
        let c = cofre(&[("Notas/Big.md", texto.as_str())]);
        let mut p = termos(&["acesso"]);
        p.ler = true;
        let r = c.motor().buscar(&p);
        let conteudo = texto_de(&r, 0, "conteudo").unwrap();
        assert!(conteudo.ends_with("use get_section para o restante]"));
        assert!(conteudo.chars().count() <= 4100);
    }

    // --- search-arvore.test.ts ---

    fn cofre_arvore() -> Cofre {
        cofre(&[
            ("Raiz.md", "---\nup: \"[[B]]\"\n---\n# Raiz\n"),
            ("Cat.md", "---\nup: \"[[Raiz]]\"\n---\n# Cat\n"),
            ("A.md", "---\nup: \"[[Cat]]\"\n---\n# A\n"),
            ("C.md", "---\nup: \"[[Cat]]\"\n---\n# C\n"),
            ("B.md", "---\nup: \"[[A]]\"\n---\n# B\n"),
            ("Solta.md", "# Solta\n"),
        ])
    }

    fn arvore(raiz: &str, profundidade: Option<i64>) -> ParamsBusca {
        ParamsBusca {
            arvore: Some(raiz.into()),
            profundidade,
            ..ParamsBusca::default()
        }
    }

    #[test]
    fn arvore_lista_os_descendentes_sem_laco() {
        let c = cofre_arvore();
        let r = c.motor().buscar(&arvore("Raiz", None));
        assert_eq!(nomes(&r), v(&["A", "B", "C", "Cat"]));
        assert_eq!(r.total, 4);
    }

    #[test]
    fn arvore_profundidade_1_so_filhas_diretas() {
        let c = cofre_arvore();
        let r = c.motor().buscar(&arvore("Raiz", Some(1)));
        assert_eq!(nomes(&r), v(&["Cat"]));
        assert_eq!(r.total, 1);
        assert!(caminhos(&r)[0].ends_with("Cat.md"));
    }

    #[test]
    fn arvore_profundidade_2_filhas_e_netas() {
        let c = cofre_arvore();
        let r = c.motor().buscar(&arvore("Raiz", Some(2)));
        assert_eq!(nomes(&r), v(&["A", "C", "Cat"]));
        assert_eq!(r.total, 3);
    }

    #[test]
    fn arvore_raiz_inexistente_da_dica() {
        let c = cofre_arvore();
        let r = c.motor().buscar(&arvore("Inexistente", None));
        assert_eq!(r.total, 0);
        assert!(r.resultados.is_empty());
        assert_eq!(r.dicas, v(&["Nota raiz não encontrada: Inexistente"]));
        assert_eq!(
            r.consulta,
            mapa(vec![
                ("acao", json!("buscar")),
                ("arvore", json!("Inexistente"))
            ])
        );
    }

    #[test]
    fn sem_criterio_pede_um_criterio() {
        let c = cofre_arvore();
        let r = c.motor().buscar(&ParamsBusca::default());
        assert_eq!(r.total, 0);
        assert!(r.resultados.is_empty());
        assert_eq!(
            r.dicas,
            v(&["Informe ao menos um critério: termos, tag, filhas, arvore, backlinks, prop, titulo ou nota. Para listar arquivos de uma pasta use list_files; para achar por nome use find."])
        );
        assert_eq!(r.consulta, mapa(vec![("acao", json!("buscar"))]));
    }

    #[test]
    fn arvore_com_termo_que_nao_casa_da_total_0() {
        let c = cofre_arvore();
        let mut p = arvore("Raiz", None);
        p.termos = v(&["zzz"]);
        assert_eq!(c.motor().buscar(&p).total, 0);
    }

    #[test]
    fn filhas_titulo_e_nota() {
        let c = cofre_arvore();
        let filhas = c.motor().buscar(&ParamsBusca {
            filhas: Some("cat".into()),
            ..ParamsBusca::default()
        });
        assert_eq!(nomes(&filhas), v(&["A", "C"]));
        let titulo = c.motor().buscar(&ParamsBusca {
            titulo: Some("sol".into()),
            ..ParamsBusca::default()
        });
        assert_eq!(nomes(&titulo), v(&["Solta"]));
        let nota = c.motor().buscar(&ParamsBusca {
            nota: Some("raiz".into()),
            ..ParamsBusca::default()
        });
        assert_eq!(nota.total, 1);
        assert_eq!(nota.consulta, mapa(vec![("nota", json!("raiz"))]));
        assert_eq!(nota.resultados[0]["up"], json!(["B"]));
    }

    // --- memoria-temporal.test.ts (parte do motor) ---

    const LOG_INVALIDADO: &str = "# Projeto\n## Estado Atual / Decisões Vigentes\n- [01/11/2026] viva\n- ~~[01/11/2026] usar endpoint_legado_v1~~ [INVALIDADO em 05/11/2026: trocado]\n";

    #[test]
    fn invalidada_some_por_padrao_e_volta_com_incluir_invalidados() {
        let c = cofre(&[("P.md", LOG_INVALIDADO)]);
        assert_eq!(c.motor().buscar(&termos(&["endpoint_legado_v1"])).total, 0);
        let mut p = termos(&["endpoint_legado_v1"]);
        p.incluir_invalidados = true;
        let hist = c.motor().buscar(&p);
        assert_eq!(hist.total, 1);
        assert!(texto_de(&hist, 0, "trecho").unwrap().contains("INVALIDADO"));
        assert_eq!(hist.consulta["incluir_invalidados"], json!(true));
    }

    #[test]
    fn trecho_nao_usa_a_linha_invalidada() {
        let c = cofre(&[(
            "N.md",
            "# N\nresultado vigente do acesso\n- acesso antigo acesso [INVALIDADO em 01/01/2026: x]\n",
        )]);
        let r = c.motor().buscar(&termos(&["acesso"]));
        assert_eq!(
            texto_de(&r, 0, "trecho").as_deref(),
            Some("resultado vigente do acesso")
        );
    }

    #[test]
    fn ler_omite_as_linhas_invalidadas() {
        let c = cofre(&[(
            "N.md",
            "# N\n## Estado Atual / Decisões Vigentes\nvigente acesso\n- velho [INVALIDADO em 01/01/2026: x]\n",
        )]);
        let mut p = termos(&["acesso"]);
        p.ler = true;
        let r = c.motor().buscar(&p);
        let conteudo = texto_de(&r, 0, "conteudo").unwrap();
        assert!(conteudo.contains("vigente acesso"));
        assert!(!conteudo.contains("velho"));
        p.incluir_invalidados = true;
        let h = c.motor().buscar(&p);
        assert!(texto_de(&h, 0, "conteudo").unwrap().contains("velho"));
    }

    #[test]
    fn substituida_fica_abaixo_da_vigente() {
        let c = cofre(&[
            (
                "A Velha.md",
                "---\nstatus: Substituída\n---\n# A\nacesso acesso acesso\n",
            ),
            ("B Nova.md", "---\nstatus: vigente\n---\n# B\nacesso\n"),
        ]);
        let padrao = c.motor().buscar(&termos(&["acesso"]));
        assert_eq!(nomes(&padrao), v(&["B Nova", "A Velha"]));
        let mut p = termos(&["acesso"]);
        p.incluir_invalidados = true;
        assert_eq!(nomes(&c.motor().buscar(&p))[0], "A Velha");
    }

    #[test]
    fn secao_de_decisoes_vigentes_pesa_mais() {
        let c = cofre(&[
            (
                "Z Com Secao.md",
                "# N\n## Estado Atual / Decisões Vigentes\nusar rrf\n",
            ),
            ("Sem Secao.md", "# N\n## Conversa\nusar rrf\n"),
            ("Outra.md", "# N\nnada\n"),
        ]);
        assert_eq!(
            nomes(&c.motor().buscar(&termos(&["rrf"])))[0],
            "Z Com Secao"
        );
    }

    #[test]
    fn secao_de_decisoes_e_fatos_tambem_pesa_mais() {
        let c = cofre(&[
            ("Log A.md", "# L\n## Conversa\nfusao rrf\n"),
            (
                "Log Z.md",
                "# L\n## Decisões e Fatos da Sessão\n- fusao rrf\n",
            ),
        ]);
        assert_eq!(nomes(&c.motor().buscar(&termos(&["rrf"])))[0], "Log Z");
    }

    fn cofre_backlinks() -> Cofre {
        cofre(&[
            (
                "Log1.md",
                "---\ntickets_citados:\n  - DEVAT-45\n---\n# Log\nsem link\n",
            ),
            ("Log2.md", "# Log\nfalamos do DEVAT-45 no texto puro\n"),
            ("Log3.md", "# Log\nfalamos do DEVAT-450 só\n"),
            (
                "Log4.md",
                "---\nprojetos_citados:\n  - \"[[Clonador de Projetos]]\"\n---\n# Log\nx\n",
            ),
            ("Log5.md", "# Log\no Clonador de Projetos evoluiu\n"),
            ("Log6.md", "---\nticket: DEVAT-45\n---\n# T\nx\n"),
            ("Log7.md", "# Log\n[[DEVAT-45]] explícito\n"),
            ("Nada.md", "# Nada\nnenhuma menção\n"),
        ])
    }

    fn backlinks(alvo: &str) -> ParamsBusca {
        ParamsBusca {
            backlinks: Some(alvo.into()),
            limite: Some(20),
            ..ParamsBusca::default()
        }
    }

    #[test]
    fn backlinks_de_ticket_por_frontmatter_texto_e_wikilink() {
        let c = cofre_backlinks();
        let r = c.motor().buscar(&backlinks("DEVAT-45"));
        assert_eq!(nomes_ordenados(&r), v(&["Log1", "Log2", "Log6", "Log7"]));
    }

    #[test]
    fn backlinks_de_projeto_por_frontmatter_e_mencao_exata() {
        let c = cofre_backlinks();
        let r = c.motor().buscar(&backlinks("Clonador de Projetos"));
        assert_eq!(nomes_ordenados(&r), v(&["Log4", "Log5"]));
    }

    #[test]
    fn backlinks_por_mencao_implicita_de_atl_437() {
        let c = cofre(&[
            ("Sessao.md", "# Sessao\nrevisamos o ATL-437 hoje\n"),
            ("Outra.md", "# Outra\nfalamos do ATL-4370\n"),
            ("Filha.md", "---\nup: \"[[ATL-437]]\"\n---\n# Filha\n"),
            ("Nada.md", "# Nada\nATL 437 separado\n"),
        ]);
        let r = c.motor().buscar(&backlinks("atl-437"));
        assert_eq!(nomes_ordenados(&r), v(&["Filha", "Sessao"]));
    }

    // --- search-logs-ai-log-manager.test.ts ---

    fn cofre_logs() -> Cofre {
        cofre(&[
            (
                "Knowledge/Logs/10-11-2026 - 10h00 - Sessao de teste.md",
                "---\ntags:\n  - log\n---\n# Sessao\nconteudo-unico-do-log aqui\n",
            ),
            (
                "Knowledge/Logs/Subagentes/10-11-2026 - 10h05 - Subagente - Etapa.md",
                "# Subagente\nconteudo-unico-do-log no subagente\n",
            ),
        ])
    }

    #[test]
    fn logs_acha_texto_no_corpo_inclusive_em_subagentes() {
        let c = cofre_logs();
        let r = c.motor().buscar(&termos(&["conteudo-unico-do-log"]));
        assert_eq!(
            caminhos_ordenados(&r),
            v(&[
                "Knowledge/Logs/10-11-2026 - 10h00 - Sessao de teste.md",
                "Knowledge/Logs/Subagentes/10-11-2026 - 10h05 - Subagente - Etapa.md",
            ])
        );
    }

    #[test]
    fn logs_filtro_de_pasta_continua_achando() {
        let c = cofre_logs();
        let mut p = termos(&["conteudo-unico-do-log"]);
        p.pasta = Some("Knowledge/Logs".into());
        assert_eq!(c.motor().buscar(&p).resultados.len(), 2);
    }

    // --- revisao-fable-vs.test.ts (parte do motor) ---

    #[test]
    fn vs01_busca_e_ler_nota_redigem_segredos() {
        let token = format!("ghp_{}", "A1b2C3d4E5f6G7h8I9j0K1l2M3n4O5p6Q7r8");
        let texto = format!(
            "---\napi_key: \"{token}\"\n---\n# Segredo\nMeu token é {token} e o placeholder {{{{secret:MEU_TOKEN}}}} fica.\n"
        );
        let c = cofre(&[("Segredo.md", texto.as_str())]);
        let r = c.motor().buscar(&termos(&["token"]));
        let trecho = texto_de(&r, 0, "trecho").unwrap();
        assert!(!trecho.contains(&token));
        assert!(trecho.contains("[REDIGIDO]"));
        assert!(trecho.contains("{{secret:MEU_TOKEN}}"));

        let nota = c.motor().ler_nota(&ParamsLerNota {
            nota: "Segredo".into(),
            corpo: Some(200),
            ..ParamsLerNota::default()
        });
        let saida = Value::Object(nota.resultados[0].clone()).to_string();
        assert!(!saida.contains(&token));
        assert!(saida.contains("[REDIGIDO]"));
    }

    #[test]
    fn vs09_prop_igualdade_exata_e_parcial() {
        let c = cofre(&[
            (
                "A.md",
                "---\nprojeto: \"[[Clonador|Clonador]]\"\n---\n# A\n",
            ),
            (
                "B.md",
                "---\nprojeto: \"[[Clonador de Projetos]]\"\n---\n# B\n",
            ),
        ]);
        assert_eq!(
            caminhos(&c.motor().buscar(&busca_props(&["projeto=Clonador"]))),
            v(&["A.md"])
        );
        assert_eq!(
            caminhos_ordenados(&c.motor().buscar(&busca_props(&["projeto~=Clonador"]))),
            v(&["A.md", "B.md"])
        );
    }

    #[test]
    fn vs10_exclusao_respeita_fronteira_de_segmento() {
        let c = cofre(&[
            ("scratch/oculta.md", "# Oculta\ntermoX\n"),
            ("scratch-ideias.md", "# Ideias\ntermoX\n"),
            ("scratchpad/nota.md", "# Pad\ntermoX\n"),
        ]);
        let excluidas = v(&["scratch"]);
        let r = c.motor_com(&excluidas).buscar(&termos(&["termoX"]));
        assert_eq!(
            caminhos_ordenados(&r),
            v(&["scratch-ideias.md", "scratchpad/nota.md"])
        );
    }

    #[test]
    fn vs11_limite_negativo_vira_1() {
        let c = cofre(&[
            ("1.md", "# 1\nitem\n"),
            ("2.md", "# 2\nitem\n"),
            ("3.md", "# 3\nitem\n"),
        ]);
        let mut p = termos(&["item"]);
        p.limite = Some(-5);
        let r = c.motor().buscar(&p);
        assert_eq!(r.resultados.len(), 1);
        assert_eq!(r.restantes, Some(2));
    }

    // --- search-pasta.test.ts e search-exclusoes.test.ts pela busca completa ---

    fn plano_na_pasta(pasta: Option<&str>) -> ParamsBusca {
        let mut p = termos(&["plano"]);
        p.pasta = pasta.map(str::to_string);
        p
    }

    #[test]
    fn busca_respeita_a_pasta() {
        let c = cofre_pasta();
        let m = c.motor();
        let x = "Knowledge/Referências do Cofre/X.md";
        assert_eq!(
            caminhos(&m.buscar(&plano_na_pasta(Some("Knowledge/Referências do Cofre")))),
            v(&[x])
        );
        assert_eq!(
            caminhos(&m.buscar(&plano_na_pasta(Some("knowledge/referências do cofre/")))),
            v(&[x])
        );
        assert_eq!(
            caminhos_ordenados(&m.buscar(&plano_na_pasta(Some("Knowledge")))),
            v(&["Knowledge/Logs/L.md", x])
        );
        assert_eq!(m.buscar(&plano_na_pasta(None)).total, 4);
    }

    #[test]
    fn find_notes_com_pasta_e_busca_com_extensao_pdf() {
        let c = cofre_pasta();
        let mut p = rapida("X");
        p.pasta = Some("Knowledge".into());
        assert_eq!(
            caminhos(&c.motor().find_notes(&p)),
            v(&["Knowledge/Referências do Cofre/X.md"])
        );
        let mut pdf = plano_na_pasta(None);
        pdf.extensao = Some("pdf".into());
        let r = c.motor().buscar(&pdf);
        assert_eq!(r.total, 0);
        assert!(r.resultados.is_empty());
    }

    #[test]
    fn busca_respeita_as_exclusoes() {
        let c = cofre_exclusoes();
        assert_eq!(
            caminhos_ordenados(&c.motor().buscar(&termos(&["alvo"]))),
            v(&["MCP/Tools/t.md", "Notas/n.md"])
        );
        let excluidas = v(&["MCP/Tools"]);
        assert_eq!(
            caminhos(&c.motor_com(&excluidas).buscar(&termos(&["alvo"]))),
            v(&["Notas/n.md"])
        );
    }

    #[test]
    fn skill_e_efeito_do_frontmatter_e_extensao() {
        let c = cofre(&[(
            "Tools/T.md",
            "---\nskill: true\nefeito: leitura\n---\n# T\nalvo\n",
        )]);
        let r = c.motor().buscar(&termos(&["alvo"]));
        assert_eq!(campo(&r, 0, "skill"), Some(&json!(true)));
        assert_eq!(campo(&r, 0, "efeito"), Some(&json!("leitura")));
        assert_eq!(
            r.resultados[0].keys().cloned().collect::<Vec<_>>(),
            v(&[
                "tipo",
                "caminho",
                "nome",
                "tags",
                "up",
                "modificada",
                "pontos",
                "linha",
                "trecho",
                "skill",
                "efeito"
            ])
        );
        let mut p = termos(&["alvo"]);
        p.extensao = Some(".PDF".into());
        assert_eq!(c.motor().buscar(&p).total, 0);
    }
}
