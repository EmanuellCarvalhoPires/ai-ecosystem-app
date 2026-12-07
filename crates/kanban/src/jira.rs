//! Integração somente leitura com o Jira via notas do cofre e `ExecutorTools` (`jira_get_issue`).

use std::collections::{BTreeMap, HashSet};
use std::sync::{Arc, OnceLock};

use ai_ecosystem_core::compartilhado::ExecutorTools;
use ai_ecosystem_index::parser::analisar_nota;
use regex::Regex;
use serde::Serialize;
use serde_json::{Map, Value};
use unicode_normalization::UnicodeNormalization;

use crate::adf_markdown::adf_para_markdown_padrao;
use crate::cofre::CofreNotas;
use crate::quadro::{alias_do_card, analisar_quadro, serializar_quadro};
use crate::servico::{ErroKanban, ResultadoKanban, ServicoKanban};
use crate::ticket::{regex_secao_conhecida, registrar_atividade, Agora};
use crate::tipos::{
    CampoPersonalizado, DatasTicket, LinkJira, Quadro, Ticket, TipoCampoPersonalizado,
};
use crate::{CAMINHO_DADOS_PLUGIN, MODULO};

/// Nome da tool do módulo Environment Keys invocada para ler uma issue no Jira.
pub const TOOL_JIRA_GET_ISSUE: &str = "jira_get_issue";
/// Campos pedidos ao Jira em `jira_get_issue` (`JIRA_FIELDS`).
pub const CAMPOS_JIRA: &str =
    "summary,status,issuetype,assignee,duedate,labels,priority,description";
/// Caminho padrão da nota de prefixos de projetos Jira no cofre.
pub const CAMINHO_NOTA_PREFIXOS: &str = "MCP/Jira Instance Access/Prefixos de Projetos Jira.md";
const NOME_NOTA_PREFIXOS: &str = "Prefixos de Projetos Jira";

/// Código de erro categorizado da integração Jira (`JiraErrorCode`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CodigoErroJira {
    RunnerMissing,
    NotFound,
    Auth,
    Http,
    BadResponse,
    Unavailable,
}

/// Erro retornado ao consultar o Jira via `ExecutorTools` (`JiraError`).
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
#[error("{mensagem}")]
pub struct ErroJira {
    pub codigo: CodigoErroJira,
    pub mensagem: String,
}

impl ErroJira {
    pub fn new(codigo: CodigoErroJira, mensagem: impl Into<String>) -> Self {
        Self {
            codigo,
            mensagem: mensagem.into(),
        }
    }
}

impl From<ErroJira> for ErroKanban {
    fn from(erro: ErroJira) -> Self {
        Self::Mensagem(erro.mensagem)
    }
}

/// Site Jira Cloud configurado em uma nota do cofre (`JiraInstance`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct InstanciaJira {
    pub name: String,
    pub url: String,
}

/// Issue do Jira reduzida aos campos importados pelo Kanban (`JiraIssue`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct IssueJira {
    pub key: String,
    pub instance: String,
    pub url: String,
    pub summary: String,
    pub description: String,
    pub issue_type: Option<String>,
    pub status: Option<String>,
    pub assignee: Option<String>,
    pub due_date: Option<String>,
    pub labels: Vec<String>,
    pub priority: Option<String>,
}

/// Referência colada ou digitada pelo usuário (`ParsedJiraRef`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ReferenciaJira {
    pub raw: String,
    pub key: Option<String>,
    pub host: Option<String>,
    pub error: Option<ErroReferenciaJira>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ErroReferenciaJira {
    InvalidToken,
    UrlWithoutKey,
}

/// Mapa `PREFIXO -> lista de nomes de instância` lido da nota de prefixos (`PrefixMap`).
pub type MapaPrefixos = BTreeMap<String, Vec<String>>;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum OrigemResolucaoJira {
    Url,
    Prefix,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MotivoEscolhaJira {
    Ambiguous,
    Unknown,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ErroResolucaoJira {
    InvalidToken,
    UrlWithoutKey,
    UnknownHost,
    NoInstances,
}

/// Resultado da resolução de uma referência Jira para uma instância (`RefResolution`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ResolucaoReferenciaJira {
    Resolved {
        ref_jira: ReferenciaJira,
        instance: InstanciaJira,
        source: OrigemResolucaoJira,
    },
    Choose {
        ref_jira: ReferenciaJira,
        reason: MotivoEscolhaJira,
        candidates: Vec<InstanciaJira>,
    },
    Error {
        ref_jira: ReferenciaJira,
        error: ErroResolucaoJira,
    },
}

/// Retorno de `adicionar_ticket_do_jira`.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct TicketJiraImportado {
    pub ticket: Ticket,
    pub created: bool,
}

/// Linha de referência Jira analisada e resolvida para o diálogo de importação.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct LinhaReferenciaJira {
    pub chave: String,
    pub instancia: Option<String>,
    pub origem: Option<String>,
    pub status: String,
    pub candidatas: Vec<String>,
    pub erro: Option<String>,
}

/// Falha individual ao atualizar tickets do Jira no quadro.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct FalhaAtualizacaoJira {
    pub key: String,
    pub error: String,
}

/// Resumo da atualização em lote dos tickets do Jira de um quadro.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ResultadoAtualizacaoJira {
    pub updated: usize,
    pub failed: Vec<FalhaAtualizacaoJira>,
}

/// Analisa texto livre (URLs e chaves Jira) e resolve a instância de cada referência contra instâncias e prefixos.
pub fn resolver_linhas_jira(
    texto: &str,
    instancias: &[InstanciaJira],
    prefixos: &MapaPrefixos,
) -> Vec<LinhaReferenciaJira> {
    analisar_referencias_jira(texto)
        .into_iter()
        .map(
            |referencia| match resolver_referencia_jira(&referencia, instancias, prefixos) {
                ResolucaoReferenciaJira::Resolved {
                    ref_jira,
                    instance,
                    source,
                } => LinhaReferenciaJira {
                    chave: ref_jira.key.unwrap_or(ref_jira.raw),
                    instancia: Some(instance.name),
                    origem: Some(
                        match source {
                            OrigemResolucaoJira::Url => "url",
                            OrigemResolucaoJira::Prefix => "prefixo",
                        }
                        .to_string(),
                    ),
                    status: "resolvida".to_string(),
                    candidatas: Vec::new(),
                    erro: None,
                },
                ResolucaoReferenciaJira::Choose {
                    ref_jira,
                    reason,
                    candidates,
                } => LinhaReferenciaJira {
                    chave: ref_jira.key.unwrap_or(ref_jira.raw),
                    instancia: None,
                    origem: Some(
                        match reason {
                            MotivoEscolhaJira::Ambiguous => "ambigua",
                            MotivoEscolhaJira::Unknown => "desconhecida",
                        }
                        .to_string(),
                    ),
                    status: "escolher".to_string(),
                    candidatas: candidates.into_iter().map(|c| c.name).collect(),
                    erro: None,
                },
                ResolucaoReferenciaJira::Error { ref_jira, error } => {
                    let msg = match error {
                        ErroResolucaoJira::UrlWithoutKey => {
                            "A URL não traz a chave de um ticket.".to_string()
                        }
                        ErroResolucaoJira::UnknownHost => format!(
                            "Nenhuma instância do cofre usa o endereço {}.",
                            ref_jira.host.as_deref().unwrap_or("")
                        ),
                        ErroResolucaoJira::NoInstances => {
                            "Nenhuma instância do Jira no cofre (notas com a tag atlassian/instance)."
                                .to_string()
                        }
                        ErroResolucaoJira::InvalidToken => {
                            format!("\"{}\" não parece um ticket do Jira.", ref_jira.raw)
                        }
                    };
                    LinhaReferenciaJira {
                        chave: ref_jira.key.unwrap_or(ref_jira.raw),
                        instancia: None,
                        origem: None,
                        status: "erro".to_string(),
                        candidatas: Vec::new(),
                        erro: Some(msg),
                    }
                }
            },
        )
        .collect()
}

fn regex_prefixo_nome_instancia() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    RE.get_or_init(|| {
        Regex::new(r"(?i)^Jira Access\s*[-–—]\s*").expect("regex prefixo instância válida")
    })
}

fn regex_sufixo_projetos() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    RE.get_or_init(|| {
        Regex::new(r"(?i)\s*\(\s*\d+\s+projetos?\s*\)\s*$").expect("regex sufixo projetos válida")
    })
}

fn regex_linha_prefixo() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    RE.get_or_init(|| {
        Regex::new(r"^\|\s*`([A-Za-z0-9_]+)`\s*\|(.*)$").expect("regex linha prefixo válida")
    })
}

fn regex_chave_exata() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    RE.get_or_init(|| Regex::new(r"^[A-Za-z][A-Za-z0-9_]*-\d+$").expect("regex chave exata válida"))
}

fn regex_chave_no_texto() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    RE.get_or_init(|| {
        Regex::new(r"(?:^|[^A-Za-z0-9_])([A-Za-z][A-Za-z0-9_]*-\d+)(?:[^A-Za-z0-9_-]|$)")
            .expect("regex chave no texto válida")
    })
}

fn regex_browse_url() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    RE.get_or_init(|| {
        Regex::new(r"(?i)/browse/([A-Za-z][A-Za-z0-9_]*-\d+)(?:[^A-Za-z0-9_-]|$)")
            .expect("regex browse url válida")
    })
}

fn regex_data_iso_curta() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    RE.get_or_init(|| Regex::new(r"^\d{4}-\d{2}-\d{2}$").expect("regex data iso válida"))
}

fn regex_espacos_continuos() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    RE.get_or_init(|| Regex::new(r"\s+").expect("regex espaços contínuos válida"))
}

/// Normaliza texto removendo acentos, espaços externos e convertendo para minúsculas (`foldName`).
pub fn dobrar_nome(texto: &str) -> String {
    texto
        .nfd()
        .filter(|c| !('\u{0300}'..='\u{036f}').contains(c))
        .collect::<String>()
        .trim()
        .to_lowercase()
}

/// Remove o prefixo `"Jira Access - "` do nome da nota de instância (`instanceNameFromBasename`).
pub fn nome_instancia_do_basename(basename: &str) -> String {
    regex_prefixo_nome_instancia()
        .replace(basename, "")
        .trim()
        .to_string()
}

/// Extrai uma `InstanciaJira` a partir do nome-base, frontmatter e tags de uma nota (`instanceFromNote`).
pub fn instancia_da_nota(
    basename: &str,
    frontmatter: &Map<String, Value>,
    tags: &[String],
) -> Option<InstanciaJira> {
    let tags_norm: HashSet<String> = tags
        .iter()
        .map(|t| t.trim().trim_start_matches('#').to_lowercase())
        .collect();
    let eh_instancia =
        tags_norm.contains("atlassian/instance") || tags_norm.contains("jira/instance");
    if !eh_instancia || tags_norm.contains("template") {
        return None;
    }

    let name = nome_instancia_do_basename(basename);
    if name.is_empty() || dobrar_nome(&name) == "template" {
        return None;
    }

    let raw_url = frontmatter.get("url").and_then(Value::as_str)?;
    let aparada = raw_url.trim().trim_end_matches('/');
    if aparada.is_empty() {
        return None;
    }

    Some(InstanciaJira {
        name,
        url: aparada.to_string(),
    })
}

/// Extrai o `host` (em minúsculas, incluindo porta se houver) de uma URL (`instanceHost`).
pub fn host_da_instancia(url: &str) -> String {
    let sem_esquema = if let Some(pos) = url.find("://") {
        &url[pos + 3..]
    } else {
        url
    };
    let fim = sem_esquema
        .find(['/', '?', '#'])
        .unwrap_or(sem_esquema.len());
    sem_esquema[..fim].to_lowercase()
}

/// Localiza uma instância pelo nome sem diferenciar caixa ou acentos (`findInstance`).
pub fn encontrar_instancia<'a>(
    instancias: &'a [InstanciaJira],
    nome: &str,
) -> Option<&'a InstanciaJira> {
    let alvo = dobrar_nome(nome);
    instancias.iter().find(|i| dobrar_nome(&i.name) == alvo)
}

/// Monta a URL de visualização da issue na instância (`browseUrl`).
pub fn url_navegador(instance_url: &str, key: &str) -> String {
    format!("{}/browse/{key}", instance_url.trim_end_matches('/'))
}

/// Extrai o prefixo do projeto a partir de uma chave (`"ATL-437" -> "ATL"`) (`keyPrefix`).
pub fn prefixo_da_chave(key: &str) -> String {
    match key.rfind('-') {
        Some(pos) => key[..pos].to_uppercase(),
        None => key.to_uppercase(),
    }
}

fn extrair_tags_completas(conteudo: &str) -> (Map<String, Value>, Vec<String>) {
    let texto = conteudo.strip_prefix('\u{feff}').unwrap_or(conteudo);
    let meta = analisar_nota(texto);
    let mut tags = meta.tags_todas();
    if let Some(ref fm) = meta.frontmatter {
        if let Some(valor_tag) = fm.get("tag") {
            match valor_tag {
                Value::Array(itens) => {
                    for item in itens {
                        if let Some(s) = item.as_str() {
                            tags.push(s.to_string());
                        }
                    }
                }
                Value::String(s) => {
                    for parte in s.split(|c: char| c.is_whitespace() || c == ',') {
                        if !parte.is_empty() {
                            tags.push(parte.to_string());
                        }
                    }
                }
                _ => {}
            }
        }
    }
    (meta.frontmatter.unwrap_or_default(), tags)
}

/// Carrega do cofre todas as instâncias Jira válidas, ordenadas por nome (`ObsidianJiraHost.getInstances`).
pub fn carregar_instancias_jira(cofre: &CofreNotas) -> Vec<InstanciaJira> {
    let mut instancias = Vec::new();
    for caminho in cofre.listar_markdown() {
        let Ok(conteudo) = cofre.ler(&caminho) else {
            continue;
        };
        let (fm, tags) = extrair_tags_completas(&conteudo);
        if !fm.get("url").is_some_and(Value::is_string) {
            continue;
        }
        let base = caminho.rsplit(['/', '\\']).next().unwrap_or(&caminho);
        let basename = base.strip_suffix(".md").unwrap_or(base);
        if let Some(inst) = instancia_da_nota(basename, &fm, &tags) {
            instancias.push(inst);
        }
    }
    instancias.sort_by(|a, b| a.name.cmp(&b.name));
    instancias
}

fn adicionar_prefixo(mapa: &mut MapaPrefixos, prefixo: &str, instancia: &str) {
    let chave = prefixo.to_uppercase();
    let lista = mapa.entry(chave).or_default();
    if !lista
        .iter()
        .any(|n| dobrar_nome(n) == dobrar_nome(instancia))
    {
        lista.push(instancia.to_string());
    }
}

/// Lê a nota `"Prefixos de Projetos Jira"` para mapear prefixo -> instâncias (`parsePrefixNote`).
pub fn analisar_nota_de_prefixos(conteudo: &str) -> MapaPrefixos {
    let mut mapa: MapaPrefixos = BTreeMap::new();
    enum Secao {
        Instancia(String),
        Ambiguo,
    }
    let mut secao: Option<Secao> = None;

    for raw in conteudo
        .split('\n')
        .map(|l| l.strip_suffix('\r').unwrap_or(l))
    {
        let linha = raw.trim();
        if let Some(resto) = linha.strip_prefix("##") {
            if resto.chars().next().is_some_and(char::is_whitespace) {
                let titulo_bruto = resto.trim();
                let titulo = regex_sufixo_projetos()
                    .replace(titulo_bruto, "")
                    .trim()
                    .to_string();
                let dobrado = dobrar_nome(&titulo);
                if dobrado.starts_with("prefixos que existem em mais de uma instancia") {
                    secao = Some(Secao::Ambiguo);
                } else {
                    secao = Some(Secao::Instancia(titulo));
                }
                continue;
            }
        }
        let Some(ref sec) = secao else {
            continue;
        };
        let Some(cap) = regex_linha_prefixo().captures(linha) else {
            continue;
        };
        let prefixo = &cap[1];
        let resto = &cap[2];
        match sec {
            Secao::Instancia(nome) => adicionar_prefixo(&mut mapa, prefixo, nome),
            Secao::Ambiguo => {
                let celula = resto.split('|').next().unwrap_or("");
                for parte in celula.split(',') {
                    let limpo = parte.trim();
                    if !limpo.is_empty() {
                        adicionar_prefixo(&mut mapa, prefixo, limpo);
                    }
                }
            }
        }
    }

    mapa
}

/// Carrega o mapa de prefixos Jira do cofre (`loadPrefixes`).
pub fn carregar_prefixos_jira(cofre: &CofreNotas) -> MapaPrefixos {
    let caminho = if cofre.existe(CAMINHO_NOTA_PREFIXOS) {
        Some(CAMINHO_NOTA_PREFIXOS.to_string())
    } else {
        cofre.listar_markdown().into_iter().find(|p| {
            let base = p.rsplit(['/', '\\']).next().unwrap_or(p);
            base.strip_suffix(".md").unwrap_or(base) == NOME_NOTA_PREFIXOS
        })
    };

    let Some(c) = caminho else {
        return BTreeMap::new();
    };
    let Ok(conteudo) = cofre.ler(&c) else {
        return BTreeMap::new();
    };
    analisar_nota_de_prefixos(&conteudo)
}

fn decodificar_percentual(texto: &str, mais_vira_espaco: bool) -> String {
    let bytes = texto.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'%' && i + 2 < bytes.len() {
            if let (Some(h1), Some(h2)) = (
                (bytes[i + 1] as char).to_digit(16),
                (bytes[i + 2] as char).to_digit(16),
            ) {
                out.push(((h1 << 4) | h2) as u8);
                i += 3;
                continue;
            }
        }
        if mais_vira_espaco && bytes[i] == b'+' {
            out.push(b' ');
        } else {
            out.push(bytes[i]);
        }
        i += 1;
    }
    String::from_utf8_lossy(&out).into_owned()
}

struct UrlAnalisada {
    host: String,
    path: String,
    params: Vec<(String, String)>,
}

fn analisar_url_jira(token: &str) -> Option<UrlAnalisada> {
    let pos_esq = token.find("://")?;
    let esquema = &token[..pos_esq];
    if !esquema.eq_ignore_ascii_case("http") && !esquema.eq_ignore_ascii_case("https") {
        return None;
    }
    let depois = &token[pos_esq + 3..];
    let sem_frag = depois.split('#').next().unwrap_or(depois);
    let (sem_query, query_str) = match sem_frag.find('?') {
        Some(q) => (&sem_frag[..q], &sem_frag[q + 1..]),
        None => (sem_frag, ""),
    };
    let (authority, path_raw) = match sem_query.find('/') {
        Some(s) => (&sem_query[..s], &sem_query[s..]),
        None => (sem_query, "/"),
    };
    if authority.is_empty() || authority.contains(char::is_whitespace) {
        return None;
    }
    let host = authority
        .rsplit('@')
        .next()
        .unwrap_or(authority)
        .to_lowercase();
    if host.is_empty() {
        return None;
    }

    let path = decodificar_percentual(path_raw, false);
    let params = query_str
        .split('&')
        .filter(|p| !p.is_empty())
        .map(|par| match par.find('=') {
            Some(eq) => (
                decodificar_percentual(&par[..eq], true),
                decodificar_percentual(&par[eq + 1..], true),
            ),
            None => (decodificar_percentual(par, true), String::new()),
        })
        .collect();

    Some(UrlAnalisada { host, path, params })
}

fn chave_da_url(path: &str, params: &[(String, String)]) -> Option<String> {
    if let Some(cap) = regex_browse_url().captures(path) {
        return Some(cap[1].to_uppercase());
    }
    for chave_param in ["selectedIssue", "issueKey", "issue", "key"] {
        if let Some((_, valor)) = params.iter().find(|(k, _)| k == chave_param) {
            let v = valor.trim();
            if regex_chave_exata().is_match(v) {
                return Some(v.to_uppercase());
            }
        }
    }

    let mut ultima: Option<String> = None;
    let mut inicio = 0usize;
    while inicio < path.len() {
        let Some(cap) = regex_chave_no_texto().captures(&path[inicio..]) else {
            break;
        };
        let m = cap.get(1)?;
        ultima = Some(m.as_str().to_uppercase());
        inicio += m.end();
    }
    ultima
}

fn aparar_pontuacao_url(token: &str) -> &str {
    token.trim_end_matches(['.', ',', ';', ':', ')', ']'])
}

fn aparar_pontuacao_chave(token: &str) -> &str {
    let s = token.trim_start_matches(['(', '[', '<', '"', '\'', '`']);
    s.trim_end_matches([')', ']', '>', '"', '\'', '`', '.', ':'])
}

/// Separa texto livre em referências Jira (URLs e chaves avulsas), sem repetição (`parseJiraRefs`).
pub fn analisar_referencias_jira(texto: &str) -> Vec<ReferenciaJira> {
    let mut refs = Vec::new();
    let mut vistas: HashSet<String> = HashSet::new();

    let mut empurrar = |r: ReferenciaJira| {
        let id = match &r.key {
            Some(k) => format!("{}|{k}", r.host.as_deref().unwrap_or("")),
            None => format!("raw|{}", r.raw),
        };
        if vistas.insert(id) {
            refs.push(r);
        }
    };

    for parte in texto.split(|c: char| c.is_whitespace() || c == ',' || c == ';') {
        if parte.is_empty() {
            continue;
        }
        let lower = parte.to_ascii_lowercase();
        if lower.starts_with("http://") || lower.starts_with("https://") {
            let token = aparar_pontuacao_url(parte);
            let Some(url) = analisar_url_jira(token) else {
                empurrar(ReferenciaJira {
                    raw: token.to_string(),
                    key: None,
                    host: None,
                    error: Some(ErroReferenciaJira::InvalidToken),
                });
                continue;
            };
            if let Some(key) = chave_da_url(&url.path, &url.params) {
                empurrar(ReferenciaJira {
                    raw: token.to_string(),
                    key: Some(key),
                    host: Some(url.host),
                    error: None,
                });
            } else {
                empurrar(ReferenciaJira {
                    raw: token.to_string(),
                    key: None,
                    host: None,
                    error: Some(ErroReferenciaJira::UrlWithoutKey),
                });
            }
            continue;
        }

        let limpo = aparar_pontuacao_chave(parte);
        if regex_chave_exata().is_match(limpo) {
            empurrar(ReferenciaJira {
                raw: parte.to_string(),
                key: Some(limpo.to_uppercase()),
                host: None,
                error: None,
            });
        } else {
            empurrar(ReferenciaJira {
                raw: parte.to_string(),
                key: None,
                host: None,
                error: Some(ErroReferenciaJira::InvalidToken),
            });
        }
    }

    refs
}

/// Resolve uma referência Jira analisada para uma instância do cofre (`resolveRef`).
pub fn resolver_referencia_jira(
    referencia: &ReferenciaJira,
    instancias: &[InstanciaJira],
    prefixos: &MapaPrefixos,
) -> ResolucaoReferenciaJira {
    let (Some(ref key), None) = (&referencia.key, referencia.error) else {
        let err = match referencia.error {
            Some(ErroReferenciaJira::UrlWithoutKey) => ErroResolucaoJira::UrlWithoutKey,
            _ => ErroResolucaoJira::InvalidToken,
        };
        return ResolucaoReferenciaJira::Error {
            ref_jira: referencia.clone(),
            error: err,
        };
    };

    if instancias.is_empty() {
        return ResolucaoReferenciaJira::Error {
            ref_jira: referencia.clone(),
            error: ErroResolucaoJira::NoInstances,
        };
    }

    if let Some(ref host) = referencia.host {
        if let Some(inst) = instancias
            .iter()
            .find(|i| host_da_instancia(&i.url) == *host)
        {
            return ResolucaoReferenciaJira::Resolved {
                ref_jira: referencia.clone(),
                instance: inst.clone(),
                source: OrigemResolucaoJira::Url,
            };
        }
        return ResolucaoReferenciaJira::Error {
            ref_jira: referencia.clone(),
            error: ErroResolucaoJira::UnknownHost,
        };
    }

    let prefixo = prefixo_da_chave(key);
    let nomes = prefixos.get(&prefixo).map(Vec::as_slice).unwrap_or(&[]);
    let candidatos: Vec<InstanciaJira> = instancias
        .iter()
        .filter(|i| nomes.iter().any(|n| dobrar_nome(n) == dobrar_nome(&i.name)))
        .cloned()
        .collect();

    if nomes.len() > 1 {
        return ResolucaoReferenciaJira::Choose {
            ref_jira: referencia.clone(),
            reason: MotivoEscolhaJira::Ambiguous,
            candidates: if candidatos.is_empty() {
                instancias.to_vec()
            } else {
                candidatos
            },
        };
    }

    if candidatos.len() == 1 {
        return ResolucaoReferenciaJira::Resolved {
            ref_jira: referencia.clone(),
            instance: candidatos[0].clone(),
            source: OrigemResolucaoJira::Prefix,
        };
    }

    ResolucaoReferenciaJira::Choose {
        ref_jira: referencia.clone(),
        reason: MotivoEscolhaJira::Unknown,
        candidates: instancias.to_vec(),
    }
}

/// Resolve uma referência (URL ou chave) para `(chave, nome_instancia)` com as mensagens exatas de `resolveJiraInstance`.
pub fn resolver_instancia_jira(
    instancias: &[InstanciaJira],
    prefixos: &MapaPrefixos,
    referencia: &str,
    nome_instancia: Option<&str>,
) -> ResultadoKanban<(String, String)> {
    let analisadas = analisar_referencias_jira(referencia);
    if analisadas.len() != 1
        || analisadas[0].error.is_some()
        || analisadas[0].key.as_ref().is_none_or(String::is_empty)
    {
        return Err(ErroKanban::Mensagem(
            "Referência inválida: informe a URL ou a chave de um único ticket do Jira (ex.: 'ATL-437').".to_string(),
        ));
    }

    let ref_item = &analisadas[0];
    let key = ref_item.key.clone().expect("chave validada");

    if instancias.is_empty() {
        return Err(ErroKanban::Mensagem(
            "Nenhuma instância do Jira encontrada no cofre (notas com a tag atlassian/instance)."
                .to_string(),
        ));
    }

    let disponiveis = instancias
        .iter()
        .map(|i| i.name.as_str())
        .collect::<Vec<_>>()
        .join(", ");

    let explicito_limpo = nome_instancia.map(str::trim).unwrap_or("");
    let explicita = if explicito_limpo.is_empty() {
        None
    } else {
        let achada = encontrar_instancia(instancias, explicito_limpo).ok_or_else(|| {
            ErroKanban::Mensagem(format!(
                "Instância \"{explicito_limpo}\" não encontrada. Instâncias disponíveis: {disponiveis}."
            ))
        })?;
        Some(achada)
    };

    if let Some(ref host) = ref_item.host {
        let resolucao = resolver_referencia_jira(ref_item, instancias, &BTreeMap::new());
        let ResolucaoReferenciaJira::Resolved { instance, .. } = resolucao else {
            return Err(ErroKanban::Mensagem(format!(
                "Nenhuma instância do cofre usa o endereço {host}. Instâncias disponíveis: {disponiveis}."
            )));
        };
        if let Some(exp) = explicita {
            if exp.name != instance.name {
                return Err(ErroKanban::Mensagem(format!(
                    "A URL pertence à instância \"{}\", mas foi pedida a instância \"{}\".",
                    instance.name, exp.name
                )));
            }
        }
        return Ok((key, instance.name));
    }

    if let Some(exp) = explicita {
        return Ok((key, exp.name.clone()));
    }

    match resolver_referencia_jira(ref_item, instancias, prefixos) {
        ResolucaoReferenciaJira::Resolved { instance, .. } => Ok((key, instance.name)),
        ResolucaoReferenciaJira::Choose {
            reason: MotivoEscolhaJira::Ambiguous,
            candidates,
            ..
        } => {
            let prefixo = prefixo_da_chave(&key);
            let nomes = candidates
                .iter()
                .map(|c| c.name.as_str())
                .collect::<Vec<_>>()
                .join(", ");
            Err(ErroKanban::Mensagem(format!(
                "O prefixo {prefixo} existe em mais de uma instância ({nomes}). Informe o parâmetro \"instance\"."
            )))
        }
        _ => {
            let prefixo = prefixo_da_chave(&key);
            Err(ErroKanban::Mensagem(format!(
                "Prefixo {prefixo} não encontrado. Informe o parâmetro \"instance\". Instâncias disponíveis: {disponiveis}."
            )))
        }
    }
}

fn nome_do_objeto(valor: Option<&Value>) -> Option<String> {
    valor
        .and_then(Value::as_object)
        .and_then(|m| m.get("name"))
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(ToString::to_string)
}

/// Converte o JSON bruto de uma issue do Jira para `IssueJira` (`issueFromJson`).
pub fn issue_da_json(
    raw: &Value,
    instancia: Option<&InstanciaJira>,
    nome_instancia: &str,
    chave_pedida: &str,
) -> Result<IssueJira, ErroJira> {
    let Some(issue) = raw.as_object() else {
        return Err(ErroJira::new(
            CodigoErroJira::BadResponse,
            format!("Resposta inesperada do Jira ao ler {chave_pedida}."),
        ));
    };
    let Some(fields) = issue.get("fields").and_then(Value::as_object) else {
        return Err(ErroJira::new(
            CodigoErroJira::BadResponse,
            format!("Resposta inesperada do Jira ao ler {chave_pedida}."),
        ));
    };

    let key = issue
        .get("key")
        .and_then(Value::as_str)
        .filter(|s| !s.is_empty())
        .unwrap_or(chave_pedida)
        .to_string();

    let assignee = fields
        .get("assignee")
        .and_then(Value::as_object)
        .and_then(|a| a.get("displayName"))
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(ToString::to_string);

    let due_date = fields
        .get("duedate")
        .and_then(Value::as_str)
        .map(|s| s.chars().take(10).collect::<String>())
        .filter(|s| regex_data_iso_curta().is_match(s));

    let labels = fields
        .get("labels")
        .and_then(Value::as_array)
        .map(|arr| {
            arr.iter()
                .filter_map(Value::as_str)
                .map(ToString::to_string)
                .collect()
        })
        .unwrap_or_default();

    let summary = fields
        .get("summary")
        .and_then(Value::as_str)
        .unwrap_or("")
        .trim()
        .to_string();

    let description = fields
        .get("description")
        .map(adf_para_markdown_padrao)
        .unwrap_or_default();

    Ok(IssueJira {
        url: instancia
            .map(|i| url_navegador(&i.url, &key))
            .unwrap_or_default(),
        key,
        instance: nome_instancia.to_string(),
        summary,
        description,
        issue_type: nome_do_objeto(fields.get("issuetype")),
        status: nome_do_objeto(fields.get("status")),
        assignee,
        due_date,
        labels,
        priority: nome_do_objeto(fields.get("priority")),
    })
}

fn primeiro_texto_mcp(resultado: &Value) -> &str {
    resultado
        .get("content")
        .and_then(Value::as_array)
        .and_then(|partes| {
            partes.iter().find_map(|p| {
                let obj = p.as_object()?;
                if obj.get("type").and_then(Value::as_str) == Some("text") {
                    obj.get("text").and_then(Value::as_str)
                } else {
                    None
                }
            })
        })
        .unwrap_or("")
}

fn numero_status(valor: Option<&Value>) -> Option<f64> {
    match valor {
        Some(Value::Number(n)) => n.as_f64(),
        Some(Value::String(s)) => s.trim().parse::<f64>().ok(),
        _ => None,
    }
}

/// Busca uma issue no Jira invocando `"jira_get_issue"` pelo `ExecutorTools` e tratando o envelope MCP (`JiraClient.fetchIssue`).
pub async fn buscar_issue(
    executor: Option<&dyn ExecutorTools>,
    instancias: &[InstanciaJira],
    nome_instancia: &str,
    chave: &str,
) -> Result<IssueJira, ErroJira> {
    let Some(exec) = executor else {
        return Err(ErroJira::new(
            CodigoErroJira::RunnerMissing,
            "Ative o AI Ecosystem e o Environment Keys para consultar o Jira.",
        ));
    };

    let args = serde_json::json!({
        "instance": nome_instancia,
        "issueIdOrKey": chave,
        "fields": CAMPOS_JIRA,
    });
    let resultado = exec.executar(TOOL_JIRA_GET_ISSUE, args, MODULO).await;

    let texto = primeiro_texto_mcp(&resultado);
    let mut envelope_parseado: Option<Value> = None;
    let env_opt: Option<&Map<String, Value>> = resultado
        .get("structuredContent")
        .and_then(Value::as_object)
        .or_else(|| {
            if !texto.is_empty() {
                if let Ok(v) = serde_json::from_str::<Value>(texto) {
                    envelope_parseado = Some(v);
                }
            }
            envelope_parseado.as_ref().and_then(Value::as_object)
        });

    let is_error = resultado
        .get("isError")
        .and_then(Value::as_bool)
        .unwrap_or(false);

    if is_error && env_opt.is_none() {
        let msg = if texto.is_empty() { chave } else { texto };
        return Err(ErroJira::new(
            CodigoErroJira::Unavailable,
            format!("Não foi possível consultar o Jira: {msg}"),
        ));
    }

    let Some(env) = env_opt else {
        return Err(ErroJira::new(
            CodigoErroJira::BadResponse,
            format!("Resposta inesperada do Jira ao ler {chave}."),
        ));
    };

    let eh_envelope =
        env.contains_key("status") || env.contains_key("body") || env.contains_key("json");
    if eh_envelope {
        let status = numero_status(env.get("status"));
        if status == Some(404.0) {
            return Err(ErroJira::new(
                CodigoErroJira::NotFound,
                format!("Ticket {chave} não encontrado na instância {nome_instancia}."),
            ));
        }
        if status == Some(401.0) || status == Some(403.0) {
            return Err(ErroJira::new(
                CodigoErroJira::Auth,
                format!(
                    "Sem permissão para ler {chave} na instância {nome_instancia} (HTTP {}). Confira o token no Environment Keys.",
                    status.unwrap_or(401.0) as i64
                ),
            ));
        }
        let falhou_ok = env.get("ok").and_then(Value::as_bool) == Some(false);
        let status_ruim = status.is_some_and(|s| s.is_finite() && !(200.0..300.0).contains(&s));
        if falhou_ok || status_ruim {
            let status_txt = status
                .filter(|s| s.is_finite())
                .map(|s| (s as i64).to_string())
                .unwrap_or_else(|| "?".to_string());
            return Err(ErroJira::new(
                CodigoErroJira::Http,
                format!(
                    "O Jira respondeu com erro {status_txt} ao ler {chave} ({nome_instancia})."
                ),
            ));
        }
        if env.get("truncated").and_then(Value::as_bool) == Some(true) {
            return Err(ErroJira::new(
                CodigoErroJira::BadResponse,
                format!("A resposta do Jira para {chave} veio cortada."),
            ));
        }
    } else if is_error {
        return Err(ErroJira::new(
            CodigoErroJira::Unavailable,
            format!("Não foi possível consultar o Jira: {texto}"),
        ));
    }

    let issue_sem_envelope: Option<Value>;
    let issue_bruta: &Value = if eh_envelope {
        env.get("json")
            .filter(|v| !v.is_null())
            .or_else(|| env.get("body"))
            .unwrap_or(&Value::Null)
    } else {
        // Quando o executor devolve a própria issue sem envelope.
        issue_sem_envelope = Some(Value::Object(env.clone()));
        issue_sem_envelope.as_ref().unwrap_or(&Value::Null)
    };

    let issue_parseada: Value;
    let issue_final: &Value = if let Some(texto_issue) = issue_bruta.as_str() {
        issue_parseada = serde_json::from_str::<Value>(texto_issue).map_err(|_| {
            ErroJira::new(
                CodigoErroJira::BadResponse,
                format!("Resposta inesperada do Jira ao ler {chave}."),
            )
        })?;
        &issue_parseada
    } else {
        issue_bruta
    };

    let inst = encontrar_instancia(instancias, nome_instancia);
    issue_da_json(issue_final, inst, nome_instancia, chave)
}

/// Rebaixa cabeçalhos (`#`, `##`, `###`) que coincidem com seções do ticket para `####` (`neutralizeSectionHeadings`).
pub fn neutralizar_titulos_de_secao(markdown: &str) -> String {
    markdown
        .split('\n')
        .map(|linha| {
            let sem_cr = linha.strip_suffix('\r').unwrap_or(linha);
            if regex_secao_conhecida().is_match(sem_cr) {
                let hashes = sem_cr.chars().take_while(|&c| c == '#').count();
                let novo = if hashes <= 3 {
                    format!("####{}", &sem_cr[hashes..])
                } else {
                    sem_cr.to_string()
                };
                if linha.ends_with('\r') {
                    format!("{novo}\r")
                } else {
                    novo
                }
            } else {
                linha.to_string()
            }
        })
        .collect::<Vec<_>>()
        .join("\n")
}

/// Procura no quadro um card que já represente a issue Jira informada (`findJiraDuplicate`).
pub fn buscar_duplicado<'a>(
    quadro: &'a Quadro,
    chave: &str,
    instancia: &str,
) -> Option<&'a Ticket> {
    let procurada = chave.to_uppercase();
    for card in quadro
        .columns
        .iter()
        .flat_map(|c| c.cards.iter())
        .chain(quadro.archived.iter())
    {
        let Some(ref ticket) = card.ticket_data else {
            continue;
        };
        if let Some(ref jira) = ticket.jira {
            let mesma_instancia =
                jira.instance.is_empty() || dobrar_nome(&jira.instance) == dobrar_nome(instancia);
            if jira.key.to_uppercase() == procurada && mesma_instancia {
                return Some(ticket);
            }
            continue;
        }
        let chave_ticket = ticket.key.as_deref().or(card.key.as_deref()).unwrap_or("");
        if chave_ticket.to_uppercase() == procurada {
            return Some(ticket);
        }
    }
    None
}

/// Campos personalizados padrão do plugin (`DEFAULT_SETTINGS.customFields`).
pub fn campos_personalizados_padrao() -> Vec<CampoPersonalizado> {
    vec![CampoPersonalizado {
        id: "priority".to_string(),
        name: "Prioridade".to_string(),
        tipo: TipoCampoPersonalizado::Select,
        options: Some(vec![
            "Baixa".to_string(),
            "Média".to_string(),
            "Alta".to_string(),
            "Urgente".to_string(),
        ]),
        show_badge: true,
    }]
}

/// Carrega `customFields` do `data.json` do plugin quando válido; caso contrário, usa os padrões (`mapJiraPriority`).
pub fn campos_personalizados_do_cofre(cofre: &CofreNotas) -> Vec<CampoPersonalizado> {
    if let Ok(bruto) = cofre.ler(CAMINHO_DADOS_PLUGIN) {
        let limpo = bruto.strip_prefix('\u{feff}').unwrap_or(&bruto);
        if let Ok(Value::Object(mapa)) = serde_json::from_str::<Value>(limpo) {
            if let Some(campos_val) = mapa.get("customFields") {
                if let Ok(campos) =
                    serde_json::from_value::<Vec<CampoPersonalizado>>(campos_val.clone())
                {
                    if !campos.is_empty() {
                        return campos;
                    }
                }
            }
        }
    }
    campos_personalizados_padrao()
}

/// Mapeia o nome da prioridade do Jira para a opção equivalente do campo `priority` (`mapJiraPriority`).
pub fn prioridade_do_jira(nome: &str, campos: &[CampoPersonalizado]) -> String {
    let opcoes = campos
        .iter()
        .find(|f| f.id == "priority" && f.tipo == TipoCampoPersonalizado::Select)
        .and_then(|f| f.options.as_deref())
        .unwrap_or(&[]);
    let alvo = dobrar_nome(nome);
    opcoes
        .iter()
        .find(|o| dobrar_nome(o) == alvo)
        .cloned()
        .unwrap_or_else(|| nome.to_string())
}

/// Sobrescreve somente os campos oriundos do Jira no ticket, preservando dados locais (`applyJiraIssue`).
pub fn aplicar_issue(
    ticket: &mut Ticket,
    issue: &IssueJira,
    synced_at: &str,
    campos: &[CampoPersonalizado],
) {
    let summary = regex_espacos_continuos()
        .replace_all(&issue.summary, " ")
        .trim()
        .to_string();
    if !summary.is_empty() {
        ticket.title = Some(summary);
    }

    ticket.description = neutralizar_titulos_de_secao(&issue.description);
    ticket.members = match &issue.assignee {
        Some(a) if !a.is_empty() => vec![a.clone()],
        _ => Vec::new(),
    };
    ticket.labels = issue.labels.clone();

    if let Some(ref due) = issue.due_date {
        let mut datas = ticket.dates.clone().unwrap_or(DatasTicket {
            start: None,
            due: None,
            completed: Some(false),
        });
        datas.due = Some(due.clone());
        ticket.dates = Some(datas);
    } else if let Some(ref mut datas) = ticket.dates {
        datas.due = None;
    }

    if let Some(ref prio) = issue.priority {
        ticket.custom_fields.insert(
            "priority".to_string(),
            Value::String(prioridade_do_jira(prio, campos)),
        );
    } else {
        ticket.custom_fields.shift_remove("priority");
    }

    let prev = ticket.jira.as_ref();
    ticket.jira = Some(LinkJira {
        key: if !issue.key.is_empty() {
            issue.key.clone()
        } else {
            prev.map(|j| j.key.clone()).unwrap_or_default()
        },
        instance: if !issue.instance.is_empty() {
            issue.instance.clone()
        } else {
            prev.map(|j| j.instance.clone()).unwrap_or_default()
        },
        url: if !issue.url.is_empty() {
            issue.url.clone()
        } else {
            prev.map(|j| j.url.clone()).unwrap_or_default()
        },
        status: issue.status.clone(),
        tipo: issue.issue_type.clone(),
        synced_at: Some(synced_at.to_string()),
    });
}

impl ServicoKanban {
    /// Mantém os títulos exibidos nos cards do quadro sincronizados com os títulos dos tickets (`syncCardTitles`).
    pub fn sincronizar_titulos_dos_cards(
        &self,
        caminho_quadro: &str,
        tickets: &[Ticket],
    ) -> ResultadoKanban<()> {
        if tickets.is_empty() || !self.cofre().existe(caminho_quadro) {
            return Ok(());
        }

        self.cofre().atualizar(caminho_quadro, |atual| {
            let Some(conteudo) = atual else {
                return Ok(None);
            };
            let mut quadro = analisar_quadro(conteudo, caminho_quadro);
            let mut alterou = false;

            for ticket in tickets {
                let Some(ref titulo) = ticket.title else {
                    continue;
                };
                if titulo.is_empty() {
                    continue;
                }
                for card in quadro
                    .columns
                    .iter_mut()
                    .flat_map(|c| c.cards.iter_mut())
                    .chain(quadro.archived.iter_mut())
                {
                    if card.is_ticket
                        && card.note_path.as_deref() == Some(ticket.file_title.as_str())
                        && card.title != alias_do_card(titulo)
                    {
                        card.title = titulo.clone();
                        alterou = true;
                    }
                }
            }

            if alterou {
                Ok(Some(serializar_quadro(&quadro)))
            } else {
                Ok(None)
            }
        })?;

        Ok(())
    }

    /// Atualiza todos os tickets do Jira presentes nas colunas de `caminho_quadro` e sincroniza títulos dos cards.
    pub async fn atualizar_todos_jira(
        self: &Arc<Self>,
        caminho_quadro: &str,
        autor: &str,
        agora: &Agora,
    ) -> ResultadoKanban<ResultadoAtualizacaoJira> {
        let servico_leitura = Arc::clone(self);
        let quadro_leitura = caminho_quadro.to_string();
        let agora_leitura = agora.clone();
        let alvos: Vec<(String, String)> = tokio::task::spawn_blocking(move || {
            let board = servico_leitura.obter_quadro_com_agora(&quadro_leitura, &agora_leitura)?;
            let mut lista = Vec::new();
            for col in board.columns {
                for card in col.cards {
                    if let Some(ticket) = card.ticket_data {
                        if let Some(jira) = ticket.jira {
                            lista.push((ticket.file_path, jira.key));
                        }
                    }
                }
            }
            Ok::<_, ErroKanban>(lista)
        })
        .await
        .map_err(|e| ErroKanban::Mensagem(e.to_string()))??;

        let mut updated = 0usize;
        let mut failed: Vec<FalhaAtualizacaoJira> = Vec::new();
        let mut atualizados: Vec<Ticket> = Vec::new();

        for (caminho_ticket, chave) in alvos {
            match self
                .atualizar_ticket_do_jira(&caminho_ticket, "", autor, agora)
                .await
            {
                Ok(ticket) => {
                    atualizados.push(ticket);
                    updated += 1;
                }
                Err(err) => {
                    failed.push(FalhaAtualizacaoJira {
                        key: chave,
                        error: err.to_string(),
                    });
                }
            }
        }

        if !atualizados.is_empty() {
            let servico_sync = Arc::clone(self);
            let quadro_sync = caminho_quadro.to_string();
            tokio::task::spawn_blocking(move || {
                servico_sync.sincronizar_titulos_dos_cards(&quadro_sync, &atualizados)
            })
            .await
            .map_err(|e| ErroKanban::Mensagem(e.to_string()))??;
        }

        Ok(ResultadoAtualizacaoJira { updated, failed })
    }
}

pub(crate) fn montar_nome_nota_jira(servico: &ServicoKanban, chave: &str, summary: &str) -> String {
    let limpo = servico.sanitizar_titulo(summary);
    let sem_simbolos: String = limpo
        .chars()
        .map(|c| {
            if matches!(c, '#' | '^' | '[' | ']') {
                ' '
            } else {
                c
            }
        })
        .collect();
    let resumido: String = sem_simbolos
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
        .chars()
        .take(80)
        .collect::<String>()
        .trim()
        .trim_end_matches('.')
        .to_string();

    if resumido.is_empty() {
        chave.to_string()
    } else {
        format!("{chave} - {resumido}")
    }
}

pub(crate) fn registrar_atividade_importacao_jira(
    ticket: &mut Ticket,
    autor: &str,
    chave: &str,
    coluna: &str,
    agora: &Agora,
) {
    registrar_atividade(
        ticket,
        autor,
        &format!("importou do Jira {chave} para \"{coluna}\""),
        agora,
    );
}

#[cfg(test)]
mod testes {
    use super::*;

    #[test]
    fn resolve_linhas_jira_por_url_prefixo_ambiguidade_e_erro() {
        let instancias = vec![
            InstanciaJira {
                name: "Globex".to_string(),
                url: "https://globex.atlassian.net".to_string(),
            },
            InstanciaJira {
                name: "Empresa B".to_string(),
                url: "https://empresab.atlassian.net".to_string(),
            },
        ];
        let mut prefixos = MapaPrefixos::new();
        prefixos.insert("ATL".to_string(), vec!["Globex".to_string()]);
        prefixos.insert(
            "DUP".to_string(),
            vec!["Globex".to_string(), "Empresa B".to_string()],
        );

        let linhas = resolver_linhas_jira(
            "atl-10, https://empresab.atlassian.net/browse/EB-2 DUP-3 XYZ-4 lixo",
            &instancias,
            &prefixos,
        );
        assert_eq!(linhas.len(), 5);

        assert_eq!(linhas[0].chave, "ATL-10");
        assert_eq!(linhas[0].status, "resolvida");
        assert_eq!(linhas[0].instancia.as_deref(), Some("Globex"));
        assert_eq!(linhas[0].origem.as_deref(), Some("prefixo"));

        assert_eq!(linhas[1].chave, "EB-2");
        assert_eq!(linhas[1].status, "resolvida");
        assert_eq!(linhas[1].instancia.as_deref(), Some("Empresa B"));
        assert_eq!(linhas[1].origem.as_deref(), Some("url"));

        assert_eq!(linhas[2].chave, "DUP-3");
        assert_eq!(linhas[2].status, "escolher");
        assert_eq!(linhas[2].origem.as_deref(), Some("ambigua"));
        assert_eq!(linhas[2].candidatas, vec!["Globex", "Empresa B"]);

        assert_eq!(linhas[3].chave, "XYZ-4");
        assert_eq!(linhas[3].status, "escolher");
        assert_eq!(linhas[3].origem.as_deref(), Some("desconhecida"));
        assert_eq!(linhas[3].candidatas, vec!["Globex", "Empresa B"]);

        assert_eq!(linhas[4].chave, "lixo");
        assert_eq!(linhas[4].status, "erro");
        assert!(linhas[4].erro.as_deref().unwrap_or("").contains("lixo"));
    }
}
