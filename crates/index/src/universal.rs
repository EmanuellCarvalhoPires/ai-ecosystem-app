//! Busca e leitura fora do índice do cofre (porte de universal-*.ts e fs-walker.ts): pastas
//! absolutas do computador e arquivos de código, texto, tabela e documento.
//! Tudo é síncrono: quem chama roda em `spawn_blocking`.

use std::cell::RefCell;
use std::collections::{HashMap, HashSet};
use std::path::Path;
use std::sync::OnceLock;
use std::time::{Instant, UNIX_EPOCH};

use regex::Regex;
use serde_json::{json, Map, Value};

use crate::cabecalho::escolher_cabecalho;
use crate::conteudo::{
    arquivo_ref, dividir_linhas, excede_limite_de_tamanho, ArquivoRef, Conteudo, ExtratorConteudo,
};
use crate::exclusao::esta_excluida;
use crate::extensoes::{
    caminho_de_exibicao, eh_caminho_absoluto, para_absoluto, relativo_ao_cofre, resolver_escopo,
    tipo_do_arquivo, Escopo, TipoArquivo,
};
use crate::externas::PastasIndexadas;
use crate::formato::{Achado, Payload};
use crate::leitor_docx::Paragrafo;
use crate::protecao::{eh_caminho_bloqueado, redigir_achado, Redator};
use crate::simbolos::{extrair_bloco_simbolo, listar_simbolos, simbolo_envolvente};
use crate::tabular::{letra_da_coluna, referencia_celula};
use crate::texto::{aparar_js, data_local, normalizar};

/// Contexto de uma busca ou leitura universal (o `UniversalContext` do plugin).
#[derive(Clone, Copy)]
pub struct ContextoUniversal<'a> {
    /// Pasta do cofre (vazia quando o cofre não está disponível).
    pub pasta_cofre: &'a Path,
    /// Pastas fora do índice, relativas ao cofre.
    pub excluidas: &'a [String],
    /// Leitor e cache de conteúdo (inclui o leitor de PDF).
    pub extrator: &'a ExtratorConteudo,
    /// Nome da pasta de configuração (".obsidian").
    pub config_dir: &'a str,
    /// Pastas indexadas (AIE-9): quando a raiz da busca está numa delas, o percurso usa o índice
    /// em vez de varrer o disco.
    pub indexadas: Option<&'a PastasIndexadas>,
    /// Redator opcional de valores do cofre de segredos.
    pub redator: Option<&'a Redator>,
}

impl ContextoUniversal<'_> {
    /// Pasta do cofre como texto; vazio quando indisponível.
    fn base(&self) -> String {
        self.pasta_cofre.to_string_lossy().to_string()
    }
}

// ---------------------------------------------------------------------------
// Utilidades
// ---------------------------------------------------------------------------

fn ms_desde(inicio: Instant) -> u64 {
    u64::try_from(inicio.elapsed().as_millis()).unwrap_or(u64::MAX)
}

fn mapa(pares: Vec<(&str, Value)>) -> Achado {
    let mut m = Map::new();
    for (chave, valor) in pares {
        m.insert(chave.to_string(), valor);
    }
    m
}

/// Cópia da base com os pares acrescentados no fim, como o `{ ...base, campo }` do JavaScript.
fn estender(base: &Achado, pares: Vec<(&str, Value)>) -> Achado {
    let mut m = base.clone();
    for (chave, valor) in pares {
        m.insert(chave.to_string(), valor);
    }
    m
}

/// Trecho de um texto em unidades UTF-16, como o `slice` do JavaScript.
fn fatiar_utf16(texto: &str, inicio: usize, fim: usize) -> String {
    let unidades: Vec<u16> = texto.encode_utf16().collect();
    let fim = fim.min(unidades.len());
    let inicio = inicio.min(fim);
    String::from_utf16_lossy(&unidades[inicio..fim])
}

fn comprimento_utf16(texto: &str) -> usize {
    texto.encode_utf16().count()
}

/// Extensão (sem ponto, em minúsculas) como o `path.extname` do Node: o ponto no início do nome
/// não separa extensão.
fn extensao_do_nome(nome: &str) -> String {
    match nome.rfind('.') {
        Some(i) if i > 0 => nome[i + 1..].to_lowercase(),
        _ => String::new(),
    }
}

// ---------------------------------------------------------------------------
// Percurso de pastas (fs-walker.ts)
// ---------------------------------------------------------------------------

/// Pastas pesadas ou de sistema que o percurso não entra por padrão (nomes em minúsculas).
pub const DIRS_IGNORADOS: &[&str] = &[
    "node_modules",
    "dist",
    "build",
    ".next",
    ".nuget",
    ".cargo",
    "__pycache__",
    ".venv",
    "venv",
    ".git",
    ".svn",
    ".hg",
    "appdata",
    "$recycle.bin",
    "system volume information",
    "windows",
    "program files",
    "program files (x86)",
];

/// Pastas puladas mesmo com `incluir_ocultas`.
const DIRS_SEMPRE_IGNORADOS: &[&str] = &[
    "node_modules",
    ".next",
    ".nuget",
    ".cargo",
    "__pycache__",
    ".venv",
    "venv",
    ".git",
    ".svn",
    ".hg",
    "appdata",
    "$recycle.bin",
    "system volume information",
    "windows",
    "program files",
    "program files (x86)",
];

/// Quantidade máxima de arquivos que um percurso devolve.
pub const MAX_ARQUIVOS_PADRAO: usize = 20000;

/// Um arquivo achado pelo percurso.
#[derive(Debug, Clone, PartialEq)]
pub struct ArquivoVarrido {
    /// Caminho absoluto com "/".
    pub abs: String,
    pub nome: String,
    /// Extensão em minúsculas, sem ponto.
    pub extensao: String,
    pub tamanho: u64,
    /// Data de modificação em milissegundos (inteiros, como o `ArquivoRef` do cache).
    pub mtime_ms: i64,
    /// Data de modificação com fração de milissegundo (o `mtimeMs` do Node), usada para ordenar.
    pub mtime_preciso: f64,
}

/// Filtro de entrada do percurso: recebe o nome e o caminho absoluto do arquivo.
pub type FiltroEntrada<'a> = &'a dyn Fn(&str, &str) -> bool;

/// Opções do percurso.
pub struct OpcoesVarredura<'a> {
    /// Extensões aceitas (vazio: todas).
    pub extensoes: &'a [String],
    pub recursivo: bool,
    pub max_arquivos: usize,
    /// Devolve true para pular a pasta (caminho relativo à raiz do percurso, com "/").
    pub ignorar_rel: Option<&'a dyn Fn(&str) -> bool>,
    pub incluir_ocultas: bool,
    /// Filtro antes do `stat`: quando devolve false o arquivo ainda conta para `max_arquivos`.
    pub filtrar_entrada: Option<FiltroEntrada<'a>>,
}

impl<'a> OpcoesVarredura<'a> {
    pub fn nova(extensoes: &'a [String], recursivo: bool) -> OpcoesVarredura<'a> {
        OpcoesVarredura {
            extensoes,
            recursivo,
            max_arquivos: MAX_ARQUIVOS_PADRAO,
            ignorar_rel: None,
            incluir_ocultas: false,
            filtrar_entrada: None,
        }
    }
}

/// Lista as entradas de uma pasta; `None` quando não é pasta ou não dá para ler.
fn ler_diretorio(abs: &str) -> Option<Vec<std::fs::DirEntry>> {
    let info = std::fs::metadata(abs).ok()?;
    if !info.is_dir() {
        return None;
    }
    let entradas = std::fs::read_dir(abs).ok()?;
    Some(entradas.filter_map(Result::ok).collect())
}

/// Une a pasta e o nome como o `path.join` do Node (já com "/").
fn unir(pasta: &str, nome: &str) -> String {
    para_absoluto(
        &Escopo::Cofre {
            rel: nome.to_string(),
        },
        pasta,
    )
}

/// Percorre uma pasta real do disco e entrega ao `visitante` os arquivos que casam com as opções;
/// o visitante devolve false para parar. Erros de leitura são engolidos: a entrada é pulada.
/// Devolve true quando o percurso parou por ter passado de `max_arquivos` (só um arquivo que
/// casa além do limite conta como corte: exatamente um aviso).
pub fn percorrer_arquivos(
    raiz: &str,
    opcoes: &OpcoesVarredura,
    visitante: &mut dyn FnMut(ArquivoVarrido) -> bool,
) -> bool {
    let extensoes: HashSet<String> = opcoes
        .extensoes
        .iter()
        .map(|e| {
            let minusculo = aparar_js(e).to_lowercase();
            minusculo
                .strip_prefix('.')
                .unwrap_or(&minusculo)
                .to_string()
        })
        .collect();
    let mut pilha: Vec<(String, String)> = vec![(raiz.to_string(), String::new())];
    let mut devolvidos = 0usize;

    while let Some((dir_abs, dir_rel)) = pilha.pop() {
        let Some(entradas) = ler_diretorio(&dir_abs) else {
            continue;
        };
        let mut subpastas: Vec<(String, String)> = Vec::new();
        for entrada in entradas {
            let nome = entrada.file_name().to_string_lossy().to_string();
            let abs = unir(&dir_abs, &nome);
            let rel = if dir_rel.is_empty() {
                nome.clone()
            } else {
                format!("{dir_rel}/{nome}")
            };
            let tipo = entrada.file_type().ok();
            let eh_pasta = tipo.is_some_and(|t| t.is_dir());
            let eh_arquivo = tipo.is_some_and(|t| t.is_file());

            if eh_pasta {
                if !opcoes.recursivo {
                    continue;
                }
                let minusculo = nome.to_lowercase();
                if opcoes.incluir_ocultas {
                    if DIRS_SEMPRE_IGNORADOS.contains(&minusculo.as_str()) {
                        continue;
                    }
                } else if DIRS_IGNORADOS.contains(&minusculo.as_str()) || nome.starts_with('.') {
                    continue;
                }
                if opcoes.ignorar_rel.is_some_and(|f| f(&rel)) {
                    continue;
                }
                subpastas.push((abs, rel));
                continue;
            }

            let extensao = extensao_do_nome(&nome);
            if !extensoes.is_empty() && !extensoes.contains(&extensao) {
                continue;
            }

            if eh_arquivo {
                if let Some(filtro) = opcoes.filtrar_entrada {
                    if !filtro(&nome, &abs) {
                        if devolvidos >= opcoes.max_arquivos {
                            return true;
                        }
                        devolvidos += 1;
                        continue;
                    }
                }
            }

            let Ok(info) = std::fs::metadata(&abs) else {
                continue;
            };
            if !info.is_file() {
                continue;
            }

            if devolvidos >= opcoes.max_arquivos {
                return true;
            }
            devolvidos += 1;
            let desde_epoca = info
                .modified()
                .ok()
                .and_then(|t| t.duration_since(UNIX_EPOCH).ok());
            let mtime_ms =
                desde_epoca.map_or(0, |d| i64::try_from(d.as_millis()).unwrap_or(i64::MAX));
            let mtime_preciso = desde_epoca.map_or(0.0, |d| d.as_secs_f64() * 1000.0);
            let continuar = visitante(ArquivoVarrido {
                abs,
                nome,
                extensao,
                tamanho: info.len(),
                mtime_ms,
                mtime_preciso,
            });
            if !continuar {
                return false;
            }
        }
        // Empilha ao contrário para visitar as subpastas na ordem da listagem.
        while let Some(sub) = subpastas.pop() {
            pilha.push(sub);
        }
    }
    false
}

/// Valor de `consulta.indice` quando a busca usou o índice das pastas indexadas.
pub const FONTE_PASTAS_INDEXADAS: &str = "pastas_indexadas";

/// Percorre a raiz pelo índice das pastas indexadas, se ela estiver numa pasta indexada pronta;
/// senão varre o disco com `percorrer_arquivos`. Devolve se o percurso foi cortado e, quando usou
/// o índice, o aviso da pasta (se houver).
fn percorrer_escopo(
    raiz: &str,
    opcoes: &OpcoesVarredura,
    ctx: &ContextoUniversal,
    visitante: &mut dyn FnMut(ArquivoVarrido) -> bool,
) -> (bool, Option<Option<String>>) {
    if let Some(indexadas) = ctx.indexadas {
        if let Some(uso) = indexadas.percorrer(raiz, opcoes, visitante) {
            return (uso.cortado, Some(uso.aviso));
        }
    }
    (percorrer_arquivos(raiz, opcoes, visitante), None)
}

// ---------------------------------------------------------------------------
// Escopo comum à busca por nome e à busca de termos
// ---------------------------------------------------------------------------

/// Escopo resolvido de uma busca: onde começa o percurso e como mostrar os caminhos.
struct EscopoPreparado {
    escopo: Escopo,
    raiz: String,
    /// Caminho da raiz relativo ao cofre, quando está dentro dele.
    rel_base: Option<String>,
}

impl EscopoPreparado {
    /// Caminho mostrado: completo com "/" no escopo do computador; relativo ao cofre no do cofre.
    fn caminho_de(&self, abs: &str, base: &str) -> String {
        match self.escopo {
            Escopo::Fs { .. } => abs.replace('\\', "/"),
            Escopo::Cofre { .. } => caminho_de_exibicao(abs, base),
        }
    }
}

/// Resolve o escopo. `Err` traz as dicas da resposta vazia (pode ser lista vazia).
fn preparar_escopo(
    pasta: Option<&str>,
    ctx: &ContextoUniversal,
) -> Result<EscopoPreparado, Vec<String>> {
    let base = ctx.base();
    let escopo = resolver_escopo(pasta);
    if matches!(escopo, Escopo::Cofre { .. }) && base.is_empty() {
        return Err(vec!["Caminho do cofre indisponível".to_string()]);
    }
    // Pastas dentro do cofre são excluídas tanto por caminho relativo quanto por absoluto.
    let rel_base = match &escopo {
        Escopo::Cofre { rel } => Some(rel.clone()),
        Escopo::Fs { abs } => relativo_ao_cofre(abs, &base),
    };
    if let Some(rel) = &rel_base {
        if esta_excluida(rel, ctx.excluidas) {
            return Err(Vec::new());
        }
    }
    let raiz = para_absoluto(&escopo, &base);
    if eh_caminho_bloqueado(&raiz, ctx.config_dir) {
        return Err(Vec::new());
    }
    Ok(EscopoPreparado {
        escopo,
        raiz,
        rel_base,
    })
}

/// Verdadeiro quando a pasta (relativa à raiz do percurso) está fora do índice.
fn pasta_excluida(rel_base: &Option<String>, rel_dir: &str, excluidas: &[String]) -> bool {
    match rel_base {
        None => false,
        Some(base) if base.is_empty() => esta_excluida(rel_dir, excluidas),
        Some(base) => esta_excluida(&format!("{base}/{rel_dir}"), excluidas),
    }
}

const DICA_OCULTAS: &str = "Pastas ocultas (ex.: .claude, .github) e de build (dist, build) foram ignoradas; use incluir_ocultas: true para incluí-las.";

// ---------------------------------------------------------------------------
// Busca por nome (universal-find.ts)
// ---------------------------------------------------------------------------

/// Parâmetros da busca por nome (`BuscaNomeParams`).
#[derive(Debug, Clone, Default)]
pub struct ParamsFindUniversal {
    pub query: String,
    pub extensoes: Vec<String>,
    pub pasta: Option<String>,
    pub limite: usize,
    pub offset: Option<i64>,
    pub incluir_ocultas: bool,
    /// Máximo de arquivos do percurso (padrão: `MAX_ARQUIVOS_PADRAO`).
    pub max_arquivos: Option<usize>,
}

/// Pontuação de um arquivo pelo nome e pelo caminho.
#[derive(Debug, Clone, PartialEq)]
pub struct PontuacaoNome {
    /// 0 quando nenhum termo casa.
    pub pontos: f64,
    /// Termos da consulta que casaram com o nome ou o caminho.
    pub casados: usize,
    pub tokens: usize,
}

fn eh_espaco_js(c: char) -> bool {
    c.is_whitespace() || c == '\u{feff}'
}

/// Pontua um arquivo pelo nome (sem extensão) e pelo caminho. `pontos` é 0 sem nenhum termo casado.
pub fn pontuar_nome_detalhado(nome: &str, caminho: &str, consulta: &str) -> PontuacaoNome {
    let norm_consulta = normalizar(consulta);
    let tokens: Vec<&str> = norm_consulta
        .split(eh_espaco_js)
        .filter(|t| !t.is_empty())
        .collect();
    if tokens.is_empty() {
        return PontuacaoNome {
            pontos: 0.0,
            casados: 0,
            tokens: 0,
        };
    }
    let norm_base = normalizar(nome);
    let norm_caminho = normalizar(caminho);

    let mut casados_no_nome = 0usize;
    let mut casados_total = 0usize;
    for token in &tokens {
        let no_nome = norm_base.contains(token);
        if no_nome {
            casados_no_nome += 1;
        }
        if no_nome || norm_caminho.contains(token) {
            casados_total += 1;
        }
    }
    if casados_total == 0 {
        return PontuacaoNome {
            pontos: 0.0,
            casados: 0,
            tokens: tokens.len(),
        };
    }

    let pontos: i64 = if casados_no_nome == tokens.len() {
        let mut p = 100i64;
        if norm_base == norm_consulta {
            p += 50;
        } else if norm_base.contains(&norm_consulta) {
            p += 30;
        }
        p - i64::try_from(comprimento_utf16(&norm_base).min(25)).unwrap_or(25)
    } else if casados_total == tokens.len() {
        let mut p = 60i64;
        if norm_caminho.contains(&norm_consulta) {
            p += 15;
        }
        p
    } else {
        ((casados_total as f64 / tokens.len() as f64) * 40.0).round() as i64
    };
    PontuacaoNome {
        pontos: pontos.max(1) as f64,
        casados: casados_total,
        tokens: tokens.len(),
    }
}

/// Com um casamento completo, descarta quem casou menos da metade dos termos; sem casamento
/// completo, não filtra. O closure devolve a fração de termos casados do item (casados / tokens,
/// de 0 a 1; 1 é o casamento completo).
pub fn filtrar_baixa_pontuacao<T>(itens: Vec<T>, pontos: impl Fn(&T) -> f64) -> Vec<T> {
    let tem_completo = itens.iter().any(|i| pontos(i) >= 1.0);
    if !tem_completo {
        return itens;
    }
    itens.into_iter().filter(|i| pontos(i) >= 0.5).collect()
}

struct AchadoNome {
    resultado: Achado,
    pontos: f64,
    mtime: f64,
    casados: usize,
    tokens: usize,
}

/// Nome do arquivo sem a extensão, como o `path.parse(nome).name` do Node.
fn nome_sem_extensao(nome: &str) -> &str {
    match nome.rfind('.') {
        Some(i) if i > 0 => &nome[..i],
        _ => nome,
    }
}

/// Acha arquivos pelo nome ou pelo caminho em todas as pastas do escopo.
pub fn find_universal(params: &ParamsFindUniversal, ctx: &ContextoUniversal) -> Payload {
    let inicio = Instant::now();
    let config_dir = ctx.config_dir;
    let base = ctx.base();

    let mut consulta = Map::new();
    consulta.insert("acao".into(), json!("buscar_rapida"));
    consulta.insert("query".into(), json!(params.query));
    consulta.insert("extensoes".into(), json!(params.extensoes));
    if let Some(p) = &params.pasta {
        consulta.insert("pasta".into(), json!(p));
    }
    consulta.insert("limite".into(), json!(params.limite));
    consulta.insert("modo".into(), json!("universal"));
    let vazio = |dicas: Vec<String>| Payload {
        consulta: consulta.clone(),
        total: 0,
        tempo_ms: ms_desde(inicio),
        dicas,
        ..Default::default()
    };

    let preparado = match preparar_escopo(params.pasta.as_deref(), ctx) {
        Ok(p) => p,
        Err(dicas) => return vazio(dicas),
    };
    let ignorar = |rel_dir: &str| pasta_excluida(&preparado.rel_base, rel_dir, ctx.excluidas);
    let ignorar_rel: Option<&dyn Fn(&str) -> bool> = if preparado.rel_base.is_some() {
        Some(&ignorar)
    } else {
        None
    };

    let tem_consulta = !normalizar(&params.query).is_empty();
    let pontuacoes: RefCell<HashMap<String, PontuacaoNome>> = RefCell::new(HashMap::new());
    let avaliar = |nome: &str, abs: &str| -> PontuacaoNome {
        if let Some(ja) = pontuacoes.borrow().get(abs) {
            return ja.clone();
        }
        let detalhe = if tem_consulta {
            pontuar_nome_detalhado(
                nome_sem_extensao(nome),
                &caminho_de_exibicao(abs, &base),
                &params.query,
            )
        } else {
            PontuacaoNome {
                pontos: 0.0,
                casados: 0,
                tokens: 0,
            }
        };
        pontuacoes
            .borrow_mut()
            .insert(abs.to_string(), detalhe.clone());
        detalhe
    };
    let filtrar = |nome: &str, abs: &str| -> bool {
        if eh_caminho_bloqueado(abs, config_dir) {
            return false;
        }
        if !tem_consulta {
            return true;
        }
        avaliar(nome, abs).pontos > 0.0
    };

    let max_arquivos = params.max_arquivos.unwrap_or(MAX_ARQUIVOS_PADRAO);
    let mut opcoes = OpcoesVarredura::nova(&params.extensoes, true);
    opcoes.ignorar_rel = ignorar_rel;
    opcoes.incluir_ocultas = params.incluir_ocultas;
    opcoes.max_arquivos = max_arquivos;
    opcoes.filtrar_entrada = Some(&filtrar);

    let mut achados: Vec<AchadoNome> = Vec::new();
    let (cortado, uso_indice) = percorrer_escopo(&preparado.raiz, &opcoes, ctx, &mut |arq| {
        if eh_caminho_bloqueado(&arq.abs, config_dir) {
            return true;
        }
        let detalhe = avaliar(&arq.nome, &arq.abs);
        if tem_consulta && detalhe.pontos == 0.0 {
            return true;
        }
        let mut resultado = mapa(vec![
            ("tipo", json!("arquivo")),
            ("caminho", json!(preparado.caminho_de(&arq.abs, &base))),
            ("nome", json!(arq.nome)),
            ("extensao", json!(arq.extensao)),
            ("tamanho_bytes", json!(arq.tamanho)),
            ("modificada", json!(data_local(arq.mtime_ms))),
        ]);
        if tem_consulta {
            resultado.insert("pontos".into(), json!(detalhe.pontos as i64));
        }
        achados.push(AchadoNome {
            resultado,
            pontos: detalhe.pontos,
            mtime: arq.mtime_preciso,
            casados: detalhe.casados,
            tokens: detalhe.tokens,
        });
        true
    });

    // Sem consulta não há pontuação para filtrar.
    if tem_consulta {
        achados = filtrar_baixa_pontuacao(achados, |a| {
            if a.tokens == 0 {
                1.0
            } else {
                a.casados as f64 / a.tokens as f64
            }
        });
    }
    achados.sort_by(|a, b| {
        b.pontos
            .partial_cmp(&a.pontos)
            .unwrap_or(std::cmp::Ordering::Equal)
            .then_with(|| {
                b.mtime
                    .partial_cmp(&a.mtime)
                    .unwrap_or(std::cmp::Ordering::Equal)
            })
    });
    let total = achados.len();
    let offset = usize::try_from(params.offset.unwrap_or(0).max(0)).unwrap_or(usize::MAX);
    let resultados: Vec<Achado> = achados
        .into_iter()
        .skip(offset)
        .take(params.limite)
        .map(|a| a.resultado)
        .collect();
    let restantes = total.saturating_sub(offset.saturating_add(resultados.len()));

    let mut dicas: Vec<String> = Vec::new();
    if cortado {
        dicas.push(format!(
            "A varredura parou em {max_arquivos} arquivos; restrinja pasta ou extensoes."
        ));
    }
    if let Some(aviso) = uso_indice {
        consulta.insert("indice".into(), json!(FONTE_PASTAS_INDEXADAS));
        dicas.extend(aviso);
    }
    if total == 0 && !params.incluir_ocultas {
        dicas.push(DICA_OCULTAS.to_string());
    }

    Payload {
        consulta,
        total,
        tempo_ms: ms_desde(inicio),
        resultados,
        restantes: if restantes > 0 { Some(restantes) } else { None },
        dicas,
        ..Default::default()
    }
}

// ---------------------------------------------------------------------------
// Busca de termos em um texto (text-search.ts)
// ---------------------------------------------------------------------------

const TAMANHO_MAX_TRECHO: usize = 200;
const ANTES_DO_TERMO: usize = 80;

/// Uma linha que contém algum dos termos.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TrechoEncontrado {
    /// Número da linha, a partir de 1.
    pub linha: usize,
    pub trecho: String,
    /// Símbolo que envolve a linha (só em arquivos de código).
    pub simbolo_envolvente: Option<String>,
}

/// Trecho de uma linha que casa: os primeiros caracteres ou, quando o termo está além deles
/// (linhas longas, como um registro JSONL), uma janela em volta do primeiro termo, com "…".
/// As posições são em unidades UTF-16, como no JavaScript.
fn montar_trecho(linha: &str, normalizada: &str, alvos: &[String]) -> String {
    let base = aparar_js(linha);
    let tamanho_base = comprimento_utf16(base);
    if tamanho_base <= TAMANHO_MAX_TRECHO {
        return base.to_string();
    }
    let mut posicao: Option<usize> = None;
    for alvo in alvos {
        if let Some(byte) = normalizada.find(alvo.as_str()) {
            let p = comprimento_utf16(&normalizada[..byte]);
            if posicao.is_none_or(|atual| p < atual) {
                posicao = Some(p);
            }
        }
    }
    // A normalização pode mudar o tamanho (acentos): então o índice não é confiável e fica o início.
    let Some(posicao) = posicao else {
        return fatiar_utf16(base, 0, TAMANHO_MAX_TRECHO);
    };
    if posicao < TAMANHO_MAX_TRECHO - ANTES_DO_TERMO
        || comprimento_utf16(normalizada) != tamanho_base
    {
        return fatiar_utf16(base, 0, TAMANHO_MAX_TRECHO);
    }
    let inicio = posicao - ANTES_DO_TERMO;
    format!(
        "…{}",
        fatiar_utf16(base, inicio, inicio + TAMANHO_MAX_TRECHO - 1)
    )
}

/// As linhas que contêm algum dos termos, na ordem do arquivo, no máximo `max`.
pub fn buscar_texto(
    linhas: &[String],
    termos: &[String],
    extensao: &str,
    max: usize,
) -> Vec<TrechoEncontrado> {
    let alvos: Vec<String> = termos
        .iter()
        .map(|t| normalizar(t))
        .filter(|t| !t.is_empty())
        .collect();
    if alvos.is_empty() {
        return Vec::new();
    }
    let eh_codigo = tipo_do_arquivo(extensao) == TipoArquivo::Codigo;
    let mut resultado: Vec<TrechoEncontrado> = Vec::new();
    for (i, linha) in linhas.iter().enumerate() {
        if resultado.len() >= max {
            break;
        }
        let normalizada = normalizar(linha);
        if !alvos.iter().any(|t| normalizada.contains(t.as_str())) {
            continue;
        }
        let simbolo = if eh_codigo {
            simbolo_envolvente(linhas, i, extensao)
        } else {
            None
        };
        resultado.push(TrechoEncontrado {
            linha: i + 1,
            trecho: montar_trecho(linha, &normalizada, &alvos),
            simbolo_envolvente: simbolo,
        });
    }
    resultado
}

// ---------------------------------------------------------------------------
// Busca de termos nos arquivos (universal-search.ts)
// ---------------------------------------------------------------------------

/// Parâmetros da busca de termos (`BuscaUniversalParams`).
#[derive(Debug, Clone, Default)]
pub struct ParamsSearchUniversal {
    pub termos: Vec<String>,
    pub extensoes: Vec<String>,
    pub pasta: Option<String>,
    pub recursivo: bool,
    pub limite: usize,
    pub offset: Option<i64>,
    pub incluir_ocultas: bool,
}

const TAMANHO_TRECHO: usize = 200;
const TRECHOS_POR_ARQUIVO: usize = 3;
const CONCORRENCIA_LEITURA: usize = 8;

/// Dados do arquivo repetidos em cada resultado.
struct DadosArquivo {
    caminho: String,
    nome: String,
    extensao: String,
    modificada: String,
}

impl DadosArquivo {
    fn como_mapa(&self) -> Achado {
        mapa(vec![
            ("caminho", json!(self.caminho)),
            ("nome", json!(self.nome)),
            ("extensao", json!(self.extensao)),
            ("modificada", json!(self.modificada)),
        ])
    }
}

fn cortar(texto: &str) -> String {
    fatiar_utf16(aparar_js(texto), 0, TAMANHO_TRECHO)
}

/// Linha inteira da planilha como "Linha N: [cabecalho: valor | ...]", com a letra da coluna quando
/// não há cabeçalho. Células vazias e colunas do cabeçalho que faltam na linha também aparecem.
fn montar_trecho_linha(linha: &[String], cabecalho: &[String], numero: usize) -> String {
    let total = linha.len().max(cabecalho.len());
    let partes: Vec<String> = (0..total)
        .map(|k| {
            let nome = match cabecalho.get(k) {
                Some(n) if !n.is_empty() => n.clone(),
                _ => letra_da_coluna(k),
            };
            let valor = linha.get(k).map_or("", |s| s.as_str());
            format!("{nome}: {valor}")
        })
        .collect();
    format!("Linha {numero}: [{}]", partes.join(" | "))
}

/// Junta em `saida` os achados de um arquivo carregado, sem passar de `limite` no total.
fn coletar(
    saida: &mut Vec<Achado>,
    dados: &DadosArquivo,
    conteudo: &Conteudo,
    termos: &[String],
    limite: usize,
) {
    let alvos: Vec<String> = termos.iter().map(|t| normalizar(t)).collect();
    let casa = |texto: &str| -> bool {
        let normalizado = normalizar(texto);
        alvos.iter().any(|a| normalizado.contains(a.as_str()))
    };
    let cheio = |saida: &Vec<Achado>| saida.len() >= limite;
    let tipo = conteudo.tipo.as_str();

    if tipo == "codigo" || tipo == "texto" || tipo == "nota" {
        let vazio: Vec<String> = Vec::new();
        let linhas = conteudo.linhas.as_ref().unwrap_or(&vazio);
        let trechos = buscar_texto(linhas, termos, &dados.extensao, TRECHOS_POR_ARQUIVO);
        for achado in trechos {
            if cheio(saida) {
                return;
            }
            let mut resultado = estender(
                &dados.como_mapa(),
                vec![
                    (
                        "tipo",
                        json!(if tipo == "codigo" { "codigo" } else { "texto" }),
                    ),
                    ("linha", json!(achado.linha)),
                    ("trecho", json!(achado.trecho)),
                ],
            );
            if let Some(simbolo) = achado.simbolo_envolvente {
                resultado.insert("simbolo_envolvente".into(), json!(simbolo));
            }
            saida.push(resultado);
        }
        return;
    }

    if tipo == "tabela" {
        for aba in conteudo.abas.iter().flatten() {
            let vazia: Vec<String> = Vec::new();
            let cabecalho = aba.linhas.first().unwrap_or(&vazia);
            for (i, linha) in aba.linhas.iter().enumerate() {
                for (j, valor) in linha.iter().enumerate() {
                    if cheio(saida) {
                        return;
                    }
                    if !casa(valor) {
                        continue;
                    }
                    let mut resultado = estender(
                        &dados.como_mapa(),
                        vec![
                            ("tipo", json!("tabela")),
                            ("celula", json!(referencia_celula(j, i + 1))),
                            ("linha", json!(i + 1)),
                            ("coluna", json!(letra_da_coluna(j))),
                            ("valor", json!(valor)),
                            (
                                "trecho",
                                json!(montar_trecho_linha(linha, cabecalho, i + 1)),
                            ),
                        ],
                    );
                    if !aba.nome.is_empty() {
                        resultado.insert("aba".into(), json!(aba.nome));
                    }
                    if let Some(nome_coluna) = cabecalho.get(j) {
                        if !nome_coluna.is_empty() && nome_coluna != valor {
                            resultado.insert("coluna_nome".into(), json!(nome_coluna));
                        }
                    }
                    saida.push(resultado);
                }
            }
        }
        return;
    }

    if let Some(paragrafos) = &conteudo.paragrafos {
        let mut secao_titulo: Option<String> = None;
        for paragrafo in paragrafos {
            if cheio(saida) {
                return;
            }
            if casa(&paragrafo.texto) {
                let mut resultado = estender(
                    &dados.como_mapa(),
                    vec![
                        ("tipo", json!("documento")),
                        ("paragrafo", json!(paragrafo.indice)),
                        ("trecho", json!(cortar(&paragrafo.texto))),
                    ],
                );
                if let Some(titulo) = &secao_titulo {
                    resultado.insert("secao_titulo".into(), json!(titulo));
                }
                saida.push(resultado);
            }
            if paragrafo.nivel.is_some() {
                secao_titulo = Some(aparar_js(&paragrafo.texto).to_string());
            }
        }
        return;
    }

    if let Some(paginas) = &conteudo.paginas {
        for (n, pagina) in paginas.iter().enumerate() {
            if cheio(saida) {
                return;
            }
            let Some(linha_casa) = dividir_linhas(pagina).into_iter().find(|l| casa(l)) else {
                continue;
            };
            saida.push(estender(
                &dados.como_mapa(),
                vec![
                    ("tipo", json!("documento")),
                    ("pagina", json!(n + 1)),
                    ("trecho", json!(cortar(&linha_casa))),
                ],
            ));
        }
    }
}

/// Dados de uma busca de termos em andamento.
struct EstadoBusca<'a, 'b> {
    ctx: &'a ContextoUniversal<'b>,
    preparado: &'a EscopoPreparado,
    base: &'a str,
    termos: &'a [String],
    teto_coleta: usize,
    resultados: Vec<Achado>,
}

impl EstadoBusca<'_, '_> {
    /// Carrega os arquivos do lote e junta os achados, na ordem do lote.
    fn processar_lote(&mut self, lote: &[ArquivoVarrido]) {
        for arq in lote {
            if self.resultados.len() >= self.teto_coleta {
                break;
            }
            let referencia = ArquivoRef {
                abs: std::path::PathBuf::from(&arq.abs),
                extensao: arq.extensao.clone(),
                tamanho: arq.tamanho,
                mtime_ms: arq.mtime_ms,
            };
            let Some(conteudo) = self.ctx.extrator.carregar(&referencia) else {
                continue;
            };
            let dados = DadosArquivo {
                caminho: self.preparado.caminho_de(&arq.abs, self.base),
                nome: arq.nome.clone(),
                extensao: arq.extensao.clone(),
                modificada: data_local(arq.mtime_ms),
            };
            coletar(
                &mut self.resultados,
                &dados,
                &conteudo,
                self.termos,
                self.teto_coleta,
            );
        }
    }
}

/// Busca os termos em todos os arquivos suportados do escopo. Para em `offset + limite` resultados.
pub fn search_universal(params: &ParamsSearchUniversal, ctx: &ContextoUniversal) -> Payload {
    let inicio = Instant::now();
    let config_dir = ctx.config_dir;
    let base = ctx.base();

    let mut consulta = Map::new();
    consulta.insert("acao".into(), json!("buscar"));
    consulta.insert("termos".into(), json!(params.termos));
    consulta.insert("extensoes".into(), json!(params.extensoes));
    if let Some(p) = &params.pasta {
        consulta.insert("pasta".into(), json!(p));
    }
    consulta.insert("recursivo".into(), json!(params.recursivo));
    consulta.insert("modo".into(), json!("universal"));
    let vazio = |dicas: Vec<String>| Payload {
        consulta: consulta.clone(),
        total: 0,
        tempo_ms: ms_desde(inicio),
        dicas,
        ..Default::default()
    };

    let termos: Vec<String> = params
        .termos
        .iter()
        .filter(|t| !normalizar(t).is_empty())
        .cloned()
        .collect();
    if termos.is_empty() {
        return vazio(vec!["Informe ao menos um termo".to_string()]);
    }
    let preparado = match preparar_escopo(params.pasta.as_deref(), ctx) {
        Ok(p) => p,
        Err(dicas) => return vazio(dicas),
    };
    let ignorar = |rel_dir: &str| pasta_excluida(&preparado.rel_base, rel_dir, ctx.excluidas);
    let ignorar_rel: Option<&dyn Fn(&str) -> bool> = if preparado.rel_base.is_some() {
        Some(&ignorar)
    } else {
        None
    };

    let offset = usize::try_from(params.offset.unwrap_or(0).max(0)).unwrap_or(usize::MAX);
    // Coleta um resultado a mais que offset + limite, para saber se a resposta foi cortada.
    let teto_coleta = offset.saturating_add(params.limite).saturating_add(1);
    let mut ignorados_por_tamanho = 0usize;

    let mut opcoes = OpcoesVarredura::nova(&params.extensoes, params.recursivo);
    opcoes.ignorar_rel = ignorar_rel;
    opcoes.incluir_ocultas = params.incluir_ocultas;

    let mut estado = EstadoBusca {
        ctx,
        preparado: &preparado,
        base: &base,
        termos: &termos,
        teto_coleta,
        resultados: Vec::new(),
    };
    let mut lote: Vec<ArquivoVarrido> = Vec::new();
    let candidatos_fts = ctx
        .indexadas
        .and_then(|idx| idx.buscar_fts(&preparado.raiz, &termos, &opcoes));
    let (cortado, uso_indice) = if let Some((candidatos, uso)) = candidatos_fts {
        let cortado_fts = uso.cortado;
        let aviso_fts = uso.aviso;
        for arq in candidatos {
            if eh_caminho_bloqueado(&arq.abs, config_dir) {
                continue;
            }
            if estado.resultados.len() >= teto_coleta {
                break;
            }
            if tipo_do_arquivo(&arq.extensao) == TipoArquivo::Outro {
                continue;
            }
            if excede_limite_de_tamanho(&arq.extensao, arq.tamanho) {
                ignorados_por_tamanho += 1;
                continue;
            }
            lote.push(arq);
            if lote.len() >= CONCORRENCIA_LEITURA {
                estado.processar_lote(&lote);
                lote.clear();
            }
        }
        (cortado_fts, Some(aviso_fts))
    } else {
        percorrer_escopo(&preparado.raiz, &opcoes, ctx, &mut |arq| {
            if eh_caminho_bloqueado(&arq.abs, config_dir) {
                return true;
            }
            if estado.resultados.len() >= teto_coleta {
                return false;
            }
            if tipo_do_arquivo(&arq.extensao) == TipoArquivo::Outro {
                return true;
            }
            if excede_limite_de_tamanho(&arq.extensao, arq.tamanho) {
                ignorados_por_tamanho += 1;
                return true;
            }
            lote.push(arq);
            if lote.len() >= CONCORRENCIA_LEITURA {
                estado.processar_lote(&lote);
                lote.clear();
            }
            true
        })
    };
    if !lote.is_empty() && estado.resultados.len() < teto_coleta {
        estado.processar_lote(&lote);
    }

    let resultados = estado.resultados;
    let truncado = resultados.len() > offset.saturating_add(params.limite);
    let paginados: Vec<Achado> = resultados
        .into_iter()
        .skip(offset)
        .take(params.limite)
        .collect();

    let mut dicas: Vec<String> = Vec::new();
    if truncado {
        dicas.push(format!(
            "Resultados limitados a {}; há mais. Refine os termos ou aumente limite.",
            params.limite
        ));
    }
    if ignorados_por_tamanho > 0 {
        dicas.push(format!(
            "{ignorados_por_tamanho} arquivo(s) acima do limite de tamanho (5 MB texto, 50 MB binário) não foram lidos."
        ));
    }
    if cortado {
        dicas.push(format!(
            "A varredura parou em {MAX_ARQUIVOS_PADRAO} arquivos; restrinja pasta ou extensoes."
        ));
    }
    let usou_indice = uso_indice.is_some();
    if let Some(aviso) = uso_indice {
        consulta.insert("indice".into(), json!(FONTE_PASTAS_INDEXADAS));
        dicas.extend(aviso);
    }
    if paginados.is_empty()
        && !params.incluir_ocultas
        && ignorados_por_tamanho == 0
        && !cortado
        && !usou_indice
    {
        dicas.push(DICA_OCULTAS.to_string());
    }

    Payload {
        consulta,
        total: paginados.len(),
        tempo_ms: ms_desde(inicio),
        resultados: paginados
            .iter()
            .map(|a| redigir_achado(a, ctx.redator))
            .collect(),
        truncado: if truncado { Some(true) } else { None },
        dicas,
        ..Default::default()
    }
}

// ---------------------------------------------------------------------------
// Leitura de um arquivo (universal-read.ts)
// ---------------------------------------------------------------------------

/// Parâmetros da leitura (`LeituraParams`).
#[derive(Debug, Clone, Default)]
pub struct ParamsLeituraUniversal {
    pub arquivo: String,
    pub secao: Option<String>,
    pub linha_inicio: Option<i64>,
    pub linha_fim: Option<i64>,
    pub pagina_inicio: Option<i64>,
    pub pagina_fim: Option<i64>,
}

/// Resultado da leitura de um arquivo: um achado ou as dicas que explicam por que não há.
#[derive(Default)]
struct Saida {
    achado: Option<Achado>,
    dicas: Option<Vec<String>>,
}

impl Saida {
    fn so_dicas(dicas: Vec<String>) -> Saida {
        Saida {
            achado: None,
            dicas: Some(dicas),
        }
    }

    fn so_achado(achado: Achado) -> Saida {
        Saida {
            achado: Some(achado),
            dicas: None,
        }
    }
}

/// Um cabeçalho de nota ou de documento.
struct Cabecalho {
    nivel: usize,
    titulo: String,
    linha: usize,
}

impl Cabecalho {
    fn como_valor(&self) -> Value {
        json!({"nivel": self.nivel, "titulo": self.titulo, "linha": self.linha})
    }
}

const LINHAS_PADRAO: usize = 200;

fn re_cabecalho_md() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    // O `.` do JavaScript não casa quebras de linha nem separadores de linha.
    RE.get_or_init(|| {
        Regex::new(r"^(#{1,6})[\s\x{feff}]+([^\n\r\x{2028}\x{2029}]*)$").expect("regex cabecalho")
    })
}

/// Cerca de código aberta ou fechada: três ou mais crases ou til.
fn re_cerca_md() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    RE.get_or_init(|| Regex::new(r"^[\s\x{feff}]{0,3}(`{3,}|~{3,})").expect("regex cerca"))
}

/// Número de linhas, sem contar a linha vazia que sobra depois da quebra final.
fn contar_linhas(linhas: &[String]) -> usize {
    match linhas.last() {
        Some(ultima) if ultima.is_empty() => linhas.len() - 1,
        _ => linhas.len(),
    }
}

/// Recorta um intervalo 1-based inclusivo em 1..=total. Início ausente é 1 e fim ausente é o total.
fn intervalo(total: usize, inicio: Option<i64>, fim: Option<i64>) -> Option<(usize, usize)> {
    let t = i64::try_from(total).unwrap_or(i64::MAX);
    let a = inicio.unwrap_or(1).max(1);
    let b = fim.unwrap_or(t).min(t);
    if a > t || b < a {
        return None;
    }
    Some((a as usize, b as usize))
}

fn tem_intervalo(p: &ParamsLeituraUniversal) -> bool {
    p.linha_inicio.is_some() || p.linha_fim.is_some()
}

/// Cabeçalhos de uma nota markdown. O frontmatter e as linhas dentro de cercas de código não contam.
fn cabecalhos_md(linhas: &[String]) -> Vec<Cabecalho> {
    let mut saida: Vec<Cabecalho> = Vec::new();

    let mut inicio = 0usize;
    if linhas.first().is_some_and(|l| aparar_js(l) == "---") {
        let fecha = linhas
            .iter()
            .enumerate()
            .position(|(i, l)| i > 0 && aparar_js(l) == "---");
        if let Some(f) = fecha {
            inicio = f + 1;
        }
    }

    // Cerca aberta: o caractere e o tamanho de quem abriu.
    let mut cerca: Option<(char, usize)> = None;
    for (i, texto) in linhas.iter().enumerate().skip(inicio) {
        let marca = re_cerca_md().captures(texto);

        if let Some((caractere, tamanho)) = cerca {
            // A cerca de fechamento usa o mesmo caractere, é ao menos tão longa e não tem mais nada na linha.
            let fecha = marca.as_ref().is_some_and(|m| {
                let cerca_achada = m.get(1).map_or("", |g| g.as_str());
                let fim_da_marca = m.get(0).map_or(0, |g| g.end());
                cerca_achada.starts_with(caractere)
                    && cerca_achada.len() >= tamanho
                    && aparar_js(&texto[fim_da_marca..]).is_empty()
            });
            if fecha {
                cerca = None;
            }
            continue;
        }

        if let Some(m) = marca {
            let cerca_achada = m.get(1).map_or("", |g| g.as_str());
            if let Some(c) = cerca_achada.chars().next() {
                cerca = Some((c, cerca_achada.len()));
            }
            continue;
        }

        if let Some(m) = re_cabecalho_md().captures(texto) {
            saida.push(Cabecalho {
                nivel: m.get(1).map_or(0, |g| g.as_str().len()),
                titulo: aparar_js(m.get(2).map_or("", |g| g.as_str())).to_string(),
                linha: i + 1,
            });
        }
    }
    saida
}

fn cabecalhos_docx(paragrafos: &[Paragrafo]) -> Vec<Cabecalho> {
    paragrafos
        .iter()
        .filter_map(|q| {
            q.nivel.map(|nivel| Cabecalho {
                nivel: nivel as usize,
                titulo: q.texto.clone(),
                linha: q.indice,
            })
        })
        .collect()
}

fn cabecalhos_como_valor(cabecalhos: &[Cabecalho]) -> Value {
    Value::Array(cabecalhos.iter().map(Cabecalho::como_valor).collect())
}

fn titulos_ou_nenhum(cabecalhos: &[Cabecalho]) -> String {
    let titulos = cabecalhos
        .iter()
        .map(|c| c.titulo.as_str())
        .collect::<Vec<_>>()
        .join(", ");
    if titulos.is_empty() {
        "nenhum".to_string()
    } else {
        titulos
    }
}

fn ler_intervalo(
    linhas: &[String],
    total: usize,
    base: &Achado,
    p: &ParamsLeituraUniversal,
) -> Saida {
    let Some((inicio, fim)) = intervalo(total, p.linha_inicio, p.linha_fim) else {
        return Saida::so_dicas(vec![format!("Intervalo fora do arquivo ({total} linhas)")]);
    };
    Saida::so_achado(estender(
        base,
        vec![
            ("linha", json!(inicio)),
            ("linha_inicio", json!(inicio)),
            ("linha_fim", json!(fim)),
            ("conteudo", json!(linhas[inicio - 1..fim].join("\n"))),
        ],
    ))
}

/// Código: o bloco de um símbolo, um intervalo de linhas ou a lista de símbolos quando nada é pedido.
fn ler_codigo(linhas: &[String], ext: &str, base: &Achado, p: &ParamsLeituraUniversal) -> Saida {
    let texto = linhas.join("\n");
    if let Some(secao) = &p.secao {
        let Some(bloco) = extrair_bloco_simbolo(&texto, ext, secao) else {
            let nomes: Vec<String> = listar_simbolos(&texto, ext)
                .into_iter()
                .map(|s| s.nome)
                .collect();
            return Saida::so_dicas(vec![format!(
                "Símbolo '{secao}' não encontrado. Disponíveis: {}",
                nomes.join(", ")
            )]);
        };
        return Saida::so_achado(estender(
            base,
            vec![
                ("secao_titulo", json!(bloco.nome)),
                ("secao_linha", json!(bloco.linha_inicio)),
                ("linha_inicio", json!(bloco.linha_inicio)),
                ("linha_fim", json!(bloco.linha_fim)),
                ("conteudo", json!(bloco.conteudo)),
            ],
        ));
    }
    if tem_intervalo(p) {
        return ler_intervalo(linhas, contar_linhas(linhas), base, p);
    }

    let simbolos: Vec<Value> = listar_simbolos(&texto, ext)
        .into_iter()
        .map(|s| json!({"nome": s.nome, "tipo": s.tipo.como_texto(), "linha": s.linha}))
        .collect();
    Saida {
        achado: Some(estender(
            base,
            vec![("simbolos_disponiveis", Value::Array(simbolos))],
        )),
        dicas: Some(vec![
            "Use 'secao' ou linha_inicio/linha_fim para ler o trecho".to_string(),
        ]),
    }
}

/// Seção de markdown: do primeiro cabeçalho que contém `secao` até o próximo de mesmo nível ou acima.
fn ler_secao_markdown(linhas: &[String], secao: &str, base: &Achado) -> Saida {
    let cabecalhos = cabecalhos_md(linhas);
    let Some(posicao) = escolher_cabecalho(&cabecalhos, |c| c.titulo.as_str(), secao) else {
        return Saida::so_dicas(vec![format!(
            "Seção '{secao}' não encontrada. Cabeçalhos: {}",
            titulos_ou_nenhum(&cabecalhos)
        )]);
    };
    let achado = &cabecalhos[posicao];

    let proximo = cabecalhos
        .iter()
        .find(|c| c.linha > achado.linha && c.nivel <= achado.nivel);
    let mut fim = proximo.map_or(linhas.len(), |c| c.linha - 1);
    let inicio = achado.linha - 1;
    while fim > inicio + 1 && aparar_js(&linhas[fim - 1]).is_empty() {
        fim -= 1;
    }

    Saida::so_achado(estender(
        base,
        vec![
            ("secao_titulo", json!(achado.titulo)),
            ("secao_linha", json!(achado.linha)),
            ("linha_inicio", json!(achado.linha)),
            ("linha_fim", json!(fim)),
            ("conteudo", json!(linhas[inicio..fim].join("\n"))),
        ],
    ))
}

/// Texto simples, notas markdown e csv/tsv: intervalos, a lista de cabeçalhos do markdown ou as
/// primeiras 200 linhas.
fn ler_texto(linhas: &[String], ext: &str, base: &Achado, p: &ParamsLeituraUniversal) -> Saida {
    if let Some(secao) = &p.secao {
        if ext == "md" {
            return ler_secao_markdown(linhas, secao, base);
        }
        return Saida::so_dicas(vec![
            "Seção só existe em código, markdown e docx; use linha_inicio/linha_fim".to_string(),
        ]);
    }
    let total = contar_linhas(linhas);
    if tem_intervalo(p) {
        return ler_intervalo(linhas, total, base, p);
    }
    if ext == "md" {
        return Saida::so_achado(estender(
            base,
            vec![(
                "cabecalhos_disponiveis",
                cabecalhos_como_valor(&cabecalhos_md(linhas)),
            )],
        ));
    }

    let fim = total.min(LINHAS_PADRAO);
    Saida {
        achado: Some(estender(
            base,
            vec![
                ("linha", json!(1)),
                ("linha_inicio", json!(1)),
                ("linha_fim", json!(fim)),
                ("conteudo", json!(linhas[..fim].join("\n"))),
            ],
        )),
        dicas: if total > LINHAS_PADRAO {
            Some(vec![format!(
                "Arquivo com {total} linhas; use linha_inicio/linha_fim"
            )])
        } else {
            None
        },
    }
}

/// Documento Word: uma seção por cabeçalho, um intervalo de parágrafos ou a lista de cabeçalhos.
fn ler_docx(paragrafos: &[Paragrafo], base: &Achado, p: &ParamsLeituraUniversal) -> Saida {
    if let Some(secao) = &p.secao {
        let candidatos: Vec<(usize, &Paragrafo)> = paragrafos
            .iter()
            .enumerate()
            .filter(|(_, q)| q.nivel.is_some())
            .collect();
        let escolhido = escolher_cabecalho(
            &candidatos,
            |c: &(usize, &Paragrafo)| -> &str { c.1.texto.as_str() },
            secao,
        )
        .map(|pos| candidatos[pos].0);
        let Some(idx) = escolhido else {
            return Saida::so_dicas(vec![format!(
                "Seção '{secao}' não encontrada. Cabeçalhos: {}",
                titulos_ou_nenhum(&cabecalhos_docx(paragrafos))
            )]);
        };
        let cabeca = &paragrafos[idx];
        let nivel = cabeca.nivel.unwrap_or(0);
        let fim_idx = paragrafos
            .iter()
            .enumerate()
            .skip(idx + 1)
            .find(|(_, q)| q.nivel.is_some_and(|n| n <= nivel))
            .map_or(paragrafos.len(), |(j, _)| j);
        let seguintes = &paragrafos[idx + 1..fim_idx];
        let ultimo = seguintes.last().map_or(cabeca.indice, |q| q.indice);
        return Saida::so_achado(estender(
            base,
            vec![
                ("secao_titulo", json!(cabeca.texto)),
                ("secao_linha", json!(cabeca.indice)),
                ("linha_inicio", json!(cabeca.indice)),
                ("linha_fim", json!(ultimo)),
                (
                    "conteudo",
                    json!(seguintes
                        .iter()
                        .map(|q| q.texto.as_str())
                        .collect::<Vec<_>>()
                        .join("\n")),
                ),
            ],
        ));
    }

    if tem_intervalo(p) {
        let ultimo = paragrafos.last().map_or(0, |q| q.indice);
        let Some((inicio, fim)) = intervalo(ultimo, p.linha_inicio, p.linha_fim) else {
            return Saida::so_dicas(vec![format!(
                "Intervalo fora do documento ({ultimo} parágrafos)"
            )]);
        };
        let conteudo = paragrafos
            .iter()
            .filter(|q| q.indice >= inicio && q.indice <= fim)
            .map(|q| q.texto.as_str())
            .collect::<Vec<_>>()
            .join("\n");
        let limitado = p
            .linha_fim
            .is_some_and(|f| f > i64::try_from(ultimo).unwrap_or(i64::MAX));
        return Saida {
            achado: Some(estender(
                base,
                vec![
                    ("linha", json!(inicio)),
                    ("linha_inicio", json!(inicio)),
                    ("linha_fim", json!(fim)),
                    ("conteudo", json!(conteudo)),
                ],
            )),
            dicas: if limitado {
                Some(vec![format!(
                    "Intervalo limitado ao último parágrafo com texto ({ultimo})."
                )])
            } else {
                None
            },
        };
    }

    Saida::so_achado(estender(
        base,
        vec![(
            "cabecalhos_disponiveis",
            cabecalhos_como_valor(&cabecalhos_docx(paragrafos)),
        )],
    ))
}

/// PDF: uma página por padrão, ou um intervalo de páginas separadas por "--- página N ---".
fn ler_pdf(paginas: &[String], base: &Achado, p: &ParamsLeituraUniversal) -> Saida {
    if p.secao.is_some() {
        return Saida::so_dicas(vec![
            "PDF não tem seções; use pagina_inicio/pagina_fim".to_string()
        ]);
    }
    let total = paginas.len();

    if p.pagina_inicio.is_none() && p.pagina_fim.is_none() {
        return Saida {
            achado: Some(estender(
                base,
                vec![
                    ("pagina", json!(1)),
                    (
                        "conteudo",
                        json!(paginas.first().map_or("", |s| s.as_str())),
                    ),
                ],
            )),
            dicas: Some(vec![format!(
                "PDF com {total} páginas; use pagina_inicio/pagina_fim"
            )]),
        };
    }

    let ini = p.pagina_inicio.or(p.pagina_fim).unwrap_or(1);
    let fim = p.pagina_fim.or(p.pagina_inicio).unwrap_or(1);
    let total_i = i64::try_from(total).unwrap_or(i64::MAX);
    if ini < 1 || ini > total_i || fim < ini {
        return Saida::so_dicas(vec![format!(
            "Página fora do intervalo. O PDF tem {total} páginas"
        )]);
    }

    let ultima = fim.min(total_i);
    let mut conteudo = paginas[(ini - 1) as usize].clone();
    for n in (ini + 1)..=ultima {
        conteudo.push_str(&format!(
            "\n\n--- página {n} ---\n\n{}",
            paginas[(n - 1) as usize]
        ));
    }
    Saida::so_achado(estender(
        base,
        vec![("pagina", json!(ini)), ("conteudo", json!(conteudo))],
    ))
}

/// Lê uma seção ou um intervalo de um arquivo. Caminhos relativos partem da pasta do cofre.
pub fn get_section_universal(params: &ParamsLeituraUniversal, ctx: &ContextoUniversal) -> Payload {
    let inicio = Instant::now();
    let secao: Option<String> = params
        .secao
        .as_deref()
        .map(|s| aparar_js(s).to_string())
        .filter(|s| !s.is_empty());
    let pedido = ParamsLeituraUniversal {
        secao: secao.clone(),
        ..params.clone()
    };

    let mut consulta = Map::new();
    consulta.insert("acao".into(), json!("obter_secao"));
    consulta.insert("arquivo".into(), json!(params.arquivo));
    if let Some(s) = &secao {
        consulta.insert("secao".into(), json!(s));
    }
    for (chave, valor) in [
        ("linha_inicio", params.linha_inicio),
        ("linha_fim", params.linha_fim),
        ("pagina_inicio", params.pagina_inicio),
        ("pagina_fim", params.pagina_fim),
    ] {
        if let Some(n) = valor {
            consulta.insert(chave.into(), json!(n));
        }
    }
    consulta.insert("modo".into(), json!("universal"));
    let vazio = |dicas: Vec<String>| Payload {
        consulta: consulta.clone(),
        total: 0,
        tempo_ms: ms_desde(inicio),
        dicas,
        ..Default::default()
    };

    let arquivo = aparar_js(&params.arquivo);
    let absoluto = eh_caminho_absoluto(arquivo);
    let base = ctx.base();
    if !absoluto && base.is_empty() {
        return vazio(vec!["Caminho do cofre indisponível".to_string()]);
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
    let caminho_de = |alvo: &str| -> String {
        if base.is_empty() {
            alvo.replace('\\', "/")
        } else {
            caminho_de_exibicao(alvo, &base)
        }
    };
    let nao_encontrado = || vazio(vec![format!("Arquivo não encontrado: {arquivo}")]);
    if esta_excluida(&caminho_de(&abs), ctx.excluidas) {
        return nao_encontrado();
    }
    let config_dir = ctx.config_dir;
    if eh_caminho_bloqueado(&abs, config_dir) || eh_caminho_bloqueado(&caminho_de(&abs), config_dir)
    {
        return vazio(vec![
            "Acesso bloqueado: arquivo de credenciais ou de configuração sensível".to_string(),
        ]);
    }

    let info = std::fs::metadata(&abs).ok();
    if info.as_ref().is_some_and(|i| i.is_dir()) {
        return vazio(vec![
            "O caminho aponta para uma pasta; informe um arquivo (use list_files para listar o conteúdo da pasta)."
                .to_string(),
        ]);
    }
    if !info.is_some_and(|i| i.is_file()) {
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
    let tipo = tipo_do_arquivo(&ext);
    if tipo == TipoArquivo::Outro {
        return vazio(vec!["Tipo de arquivo não suportado".to_string()]);
    }
    if ext == "xlsx" {
        return vazio(vec!["Para planilhas use a tool read_table".to_string()]);
    }

    let Some(mut referencia) = arquivo_ref(Path::new(&abs)) else {
        return nao_encontrado();
    };
    referencia.extensao = ext.clone();
    let Some(conteudo) = ctx.extrator.carregar(&referencia) else {
        return vazio(vec!["Tipo de arquivo não suportado".to_string()]);
    };

    let base_achado = mapa(vec![
        ("tipo", json!(tipo.como_texto())),
        ("caminho", json!(caminho_de(&abs))),
        ("nome", json!(nome)),
        ("extensao", json!(ext)),
    ]);

    let saida = if let (true, Some(paginas)) = (ext == "pdf", &conteudo.paginas) {
        ler_pdf(paginas, &base_achado, &pedido)
    } else if let Some(paragrafos) = &conteudo.paragrafos {
        ler_docx(paragrafos, &base_achado, &pedido)
    } else if let Some(linhas) = &conteudo.linhas {
        if tipo == TipoArquivo::Codigo {
            ler_codigo(linhas, &ext, &base_achado, &pedido)
        } else {
            ler_texto(linhas, &ext, &base_achado, &pedido)
        }
    } else {
        Saida::so_dicas(vec!["Tipo de arquivo não suportado".to_string()])
    };

    let Some(achado) = saida.achado else {
        return vazio(saida.dicas.unwrap_or_default());
    };
    Payload {
        consulta,
        total: 1,
        tempo_ms: ms_desde(inicio),
        resultados: vec![redigir_achado(&achado, ctx.redator)],
        dicas: saida.dicas.unwrap_or_default(),
        ..Default::default()
    }
}

// ==== FIM DO CODIGO ====

#[cfg(test)]
pub(crate) mod apoio_testes {
    //! Ajudantes dos testes: pasta temporária, arquivos e documentos mínimos (xlsx, docx, pdf).

    use std::io::{Cursor, Write};
    use std::path::{Path, PathBuf};

    use tempfile::TempDir;
    use zip::write::SimpleFileOptions;

    pub fn pasta_temp() -> TempDir {
        tempfile::Builder::new()
            .prefix("avs-")
            .tempdir()
            .expect("pasta temporária")
    }

    pub fn escrever(raiz: &Path, rel: &str, conteudo: &[u8]) -> PathBuf {
        let abs = raiz.join(rel);
        std::fs::create_dir_all(abs.parent().expect("pai")).expect("criar pastas");
        std::fs::write(&abs, conteudo).expect("gravar arquivo");
        abs
    }

    pub fn montar_zip(arquivos: &[(&str, String)]) -> Vec<u8> {
        let mut buf = Cursor::new(Vec::new());
        {
            let mut zip = zip::ZipWriter::new(&mut buf);
            for (nome, conteudo) in arquivos {
                zip.start_file(*nome, SimpleFileOptions::default())
                    .expect("entrada do zip");
                zip.write_all(conteudo.as_bytes()).expect("gravar entrada");
            }
            zip.finish().expect("fechar zip");
        }
        buf.into_inner()
    }

    pub const NS: &str = r#"xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main""#;
    pub const NS_R: &str = "http://schemas.openxmlformats.org/officeDocument/2006/relationships";

    /// Planilha de abas (nome, xml das linhas), com células de texto embutido.
    pub fn criar_xlsx(abas: &[(&str, &str)]) -> Vec<u8> {
        let mut planilhas = String::new();
        let mut relacoes = String::new();
        let mut arquivos: Vec<(String, String)> = Vec::new();
        for (i, (nome, linhas)) in abas.iter().enumerate() {
            let n = i + 1;
            planilhas.push_str(&format!(
                r#"<sheet name="{nome}" sheetId="{n}" r:id="rId{n}"/>"#
            ));
            relacoes.push_str(&format!(
                r#"<Relationship Id="rId{n}" Type="worksheet" Target="worksheets/sheet{n}.xml"/>"#
            ));
            arquivos.push((
                format!("xl/worksheets/sheet{n}.xml"),
                format!("<worksheet {NS}><sheetData>{linhas}</sheetData></worksheet>"),
            ));
        }
        let mut todos: Vec<(String, String)> = vec![
            (
                "xl/workbook.xml".to_string(),
                format!(
                    r#"<workbook {NS} xmlns:r="{NS_R}"><sheets>{planilhas}</sheets></workbook>"#
                ),
            ),
            (
                "xl/_rels/workbook.xml.rels".to_string(),
                format!(
                    r#"<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships">{relacoes}</Relationships>"#
                ),
            ),
        ];
        todos.extend(arquivos);
        let refs: Vec<(&str, String)> =
            todos.iter().map(|(n, c)| (n.as_str(), c.clone())).collect();
        montar_zip(&refs)
    }

    /// Célula de texto embutido.
    pub fn celula(ref_: &str, texto: &str) -> String {
        format!(r#"<c r="{ref_}" t="inlineStr"><is><t>{texto}</t></is></c>"#)
    }

    /// Documento de parágrafos (estilo opcional, texto).
    pub fn criar_docx(paragrafos: &[(Option<&str>, &str)]) -> Vec<u8> {
        let mut corpo = String::new();
        for (estilo, texto) in paragrafos {
            match estilo {
                Some(e) => corpo.push_str(&format!(
                    r#"<w:p><w:pPr><w:pStyle w:val="{e}"/></w:pPr><w:r><w:t>{texto}</w:t></w:r></w:p>"#
                )),
                None => corpo.push_str(&format!(r#"<w:p><w:r><w:t>{texto}</w:t></w:r></w:p>"#)),
            }
        }
        montar_zip(&[(
            "word/document.xml",
            format!(
                r#"<w:document xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main"><w:body>{corpo}</w:body></w:document>"#
            ),
        )])
    }

    /// PDF simples com uma página por texto recebido.
    pub fn criar_pdf(textos: &[&str]) -> Vec<u8> {
        use lopdf::content::{Content, Operation};
        use lopdf::{dictionary, Document, Object, Stream};
        let mut doc = Document::with_version("1.5");
        let pages_id = doc.new_object_id();
        let font_id = doc.add_object(dictionary! {
            "Type" => "Font",
            "Subtype" => "Type1",
            "BaseFont" => "Courier",
            "Encoding" => "WinAnsiEncoding",
        });
        let resources_id = doc.add_object(dictionary! {
            "Font" => dictionary! { "F1" => font_id },
        });
        let mut kids: Vec<Object> = Vec::new();
        for texto in textos {
            let content = Content {
                operations: vec![
                    Operation::new("BT", vec![]),
                    Operation::new("Tf", vec!["F1".into(), 24.into()]),
                    Operation::new("Td", vec![50.into(), 700.into()]),
                    Operation::new("Tj", vec![Object::string_literal(*texto)]),
                    Operation::new("ET", vec![]),
                ],
            };
            let content_id = doc.add_object(Stream::new(
                dictionary! {},
                content.encode().expect("conteúdo"),
            ));
            let page_id = doc.add_object(dictionary! {
                "Type" => "Page",
                "Parent" => pages_id,
                "Contents" => content_id,
            });
            kids.push(page_id.into());
        }
        let contagem = kids.len() as i64;
        let pages = dictionary! {
            "Type" => "Pages",
            "Kids" => kids,
            "Count" => contagem,
            "Resources" => resources_id,
            "MediaBox" => vec![0.into(), 0.into(), 595.into(), 842.into()],
        };
        doc.objects.insert(pages_id, Object::Dictionary(pages));
        let catalog_id = doc.add_object(dictionary! {
            "Type" => "Catalog",
            "Pages" => pages_id,
        });
        doc.trailer.set("Root", catalog_id);
        let mut bytes = Vec::new();
        doc.save_to(&mut bytes).expect("salvar pdf");
        bytes
    }
}

#[cfg(test)]
mod testes {
    use super::apoio_testes::*;
    use super::*;

    fn caminho_texto(p: &Path) -> String {
        p.to_string_lossy().to_string()
    }

    // ---- fs-walker.test.ts ----

    fn criar_arvore() -> tempfile::TempDir {
        let t = pasta_temp();
        for rel in [
            "a.ts",
            "b.py",
            "sub/c.ts",
            "node_modules/d.ts",
            ".git/e.ts",
            "sub2/deep/f.ts",
        ] {
            escrever(t.path(), rel, b"x");
        }
        t
    }

    /// Caminhos relativos à raiz, com "/", ordenados.
    fn coletar(pasta: &str, opcoes: &OpcoesVarredura) -> Vec<String> {
        let raiz = pasta.replace('\\', "/");
        let mut achados: Vec<String> = Vec::new();
        percorrer_arquivos(pasta, opcoes, &mut |a| {
            achados.push(
                a.abs
                    .strip_prefix(&format!("{raiz}/"))
                    .unwrap_or(&a.abs)
                    .to_string(),
            );
            true
        });
        achados.sort();
        achados
    }

    fn v(itens: &[&str]) -> Vec<String> {
        itens.iter().map(|s| s.to_string()).collect()
    }

    #[test]
    fn walker_filtra_por_extensao_recursivo_e_ignora_node_modules_e_git() {
        let t = criar_arvore();
        let exts = v(&["ts"]);
        let achados = coletar(
            &caminho_texto(t.path()),
            &OpcoesVarredura::nova(&exts, true),
        );
        assert_eq!(achados, v(&["a.ts", "sub/c.ts", "sub2/deep/f.ts"]));
        assert!(!achados.contains(&"node_modules/d.ts".to_string()));
        assert!(!achados.contains(&".git/e.ts".to_string()));
    }

    #[test]
    fn walker_extensoes_vazio_devolve_tambem_b_py() {
        let t = criar_arvore();
        let achados = coletar(&caminho_texto(t.path()), &OpcoesVarredura::nova(&[], true));
        assert!(achados.contains(&"b.py".to_string()));
        assert!(achados.contains(&"a.ts".to_string()));
    }

    #[test]
    fn walker_recursivo_false_so_devolve_arquivos_da_raiz() {
        let t = criar_arvore();
        let achados = coletar(&caminho_texto(t.path()), &OpcoesVarredura::nova(&[], false));
        assert_eq!(achados, v(&["a.ts", "b.py"]));
    }

    #[test]
    fn walker_ignorar_rel_que_devolve_true_para_sub_esconde_c_ts() {
        let t = criar_arvore();
        let exts = v(&["ts"]);
        let ignorar = |rel: &str| rel == "sub";
        let mut opcoes = OpcoesVarredura::nova(&exts, true);
        opcoes.ignorar_rel = Some(&ignorar);
        let achados = coletar(&caminho_texto(t.path()), &opcoes);
        assert!(!achados.contains(&"sub/c.ts".to_string()));
        assert!(achados.contains(&"sub2/deep/f.ts".to_string()));
    }

    #[test]
    fn walker_max_arquivos_1_devolve_exatamente_1_arquivo() {
        let t = criar_arvore();
        let mut opcoes = OpcoesVarredura::nova(&[], true);
        opcoes.max_arquivos = 1;
        assert_eq!(coletar(&caminho_texto(t.path()), &opcoes).len(), 1);
    }

    #[test]
    fn walker_raiz_inexistente_termina_sem_falhar_e_sem_resultados() {
        let t = criar_arvore();
        let inexistente = caminho_texto(&t.path().join("nao-existe"));
        let achados = coletar(&inexistente, &OpcoesVarredura::nova(&[], true));
        assert!(achados.is_empty());
    }

    #[test]
    fn walker_preenche_abs_com_barra_extensao_minuscula_tamanho_e_mtime() {
        let t = criar_arvore();
        escrever(t.path(), "Maiusc.TXT", b"abc");
        let exts = v(&["txt"]);
        let mut achados: Vec<ArquivoVarrido> = Vec::new();
        percorrer_arquivos(
            &caminho_texto(t.path()),
            &OpcoesVarredura::nova(&exts, false),
            &mut |a| {
                achados.push(a);
                true
            },
        );
        assert_eq!(achados.len(), 1);
        assert_eq!(achados[0].nome, "Maiusc.TXT");
        assert_eq!(achados[0].extensao, "txt");
        assert_eq!(achados[0].tamanho, 3);
        assert!(!achados[0].abs.contains('\\'));
        assert!(achados[0].mtime_ms > 0);
    }

    // ---- busca-universal-limites.test.ts: aviso de corte do percurso ----

    fn arvore_de_corte() -> tempfile::TempDir {
        let t = pasta_temp();
        for i in 1..=5 {
            escrever(
                t.path(),
                &format!("corte/sub/t{i}.txt"),
                format!("arquivo {i}\n").as_bytes(),
            );
        }
        for i in 1..=3 {
            escrever(
                t.path(),
                &format!("completa/sub/t{i}.txt"),
                format!("arquivo {i}\n").as_bytes(),
            );
        }
        for i in 1..=2 {
            escrever(
                t.path(),
                &format!("limexato/a{i}.txt"),
                format!("arquivo {i}\n").as_bytes(),
            );
        }
        std::fs::create_dir_all(t.path().join("limexato").join("vazia")).unwrap();
        for i in 1..=2 {
            escrever(
                t.path(),
                &format!("limmisto/a{i}.txt"),
                format!("arquivo {i}\n").as_bytes(),
            );
        }
        escrever(t.path(), "limmisto/outro.md", b"outro\n");
        t
    }

    fn contar(pasta: &Path, recursivo: bool, max: usize) -> (usize, bool) {
        let exts = v(&["txt"]);
        let mut opcoes = OpcoesVarredura::nova(&exts, recursivo);
        opcoes.max_arquivos = max;
        let mut nomes = 0usize;
        let cortado = percorrer_arquivos(&caminho_texto(pasta), &opcoes, &mut |_| {
            nomes += 1;
            true
        });
        (nomes, cortado)
    }

    #[test]
    fn corte_avisa_uma_vez_quando_ha_mais_arquivos_que_max_arquivos() {
        let t = arvore_de_corte();
        assert_eq!(contar(&t.path().join("corte"), true, 2), (2, true));
    }

    #[test]
    fn corte_nao_avisa_quando_ha_menos_arquivos_que_o_maximo() {
        let t = arvore_de_corte();
        assert_eq!(contar(&t.path().join("completa"), true, 100), (3, false));
    }

    #[test]
    fn corte_nao_avisa_no_limite_exato_com_uma_subpasta_vazia() {
        let t = arvore_de_corte();
        assert_eq!(contar(&t.path().join("limexato"), true, 2), (2, false));
    }

    #[test]
    fn corte_nao_avisa_no_limite_exato_quando_o_arquivo_extra_tem_outra_extensao() {
        let t = arvore_de_corte();
        assert_eq!(contar(&t.path().join("limmisto"), false, 2), (2, false));
    }

    #[test]
    fn excede_limite_de_tamanho_usa_5_mb_para_texto_e_50_mb_para_binarios() {
        const MB: u64 = 1024 * 1024;
        assert!(!excede_limite_de_tamanho("txt", 5 * MB));
        assert!(excede_limite_de_tamanho("txt", 5 * MB + 1));
        assert!(!excede_limite_de_tamanho("pdf", 6 * MB));
        assert!(excede_limite_de_tamanho("pdf", 50 * MB + 1));
    }

    // ---- universal-find.test.ts ----

    fn nomes_de(p: &Payload) -> Vec<String> {
        p.resultados
            .iter()
            .map(|r| r["nome"].as_str().unwrap().to_string())
            .collect()
    }

    fn caminhos_de(p: &Payload) -> Vec<String> {
        p.resultados
            .iter()
            .map(|r| r["caminho"].as_str().unwrap().to_string())
            .collect()
    }

    fn buscar_nome(
        pasta: &Path,
        base: &Path,
        query: &str,
        exts: &[&str],
        limite: usize,
    ) -> Payload {
        buscar_nome_excl(pasta, base, query, exts, limite, &[])
    }

    fn buscar_nome_excl(
        pasta: &Path,
        base: &Path,
        query: &str,
        exts: &[&str],
        limite: usize,
        excluidas: &[String],
    ) -> Payload {
        let extrator = ExtratorConteudo::novo(None);
        let ctx = ContextoUniversal {
            pasta_cofre: base,
            excluidas,
            extrator: &extrator,
            config_dir: ".obsidian",
            indexadas: None,
            redator: None,
        };
        find_universal(
            &ParamsFindUniversal {
                query: query.to_string(),
                extensoes: v(exts),
                pasta: Some(caminho_texto(pasta)),
                limite,
                ..Default::default()
            },
            &ctx,
        )
    }

    fn arvore_find() -> tempfile::TempDir {
        let t = pasta_temp();
        escrever(t.path(), "src/main.ts", b"export const a = 1;\n");
        escrever(t.path(), "src/main.js", b"exports.a = 1;\n");
        escrever(t.path(), "lib/domain.py", b"a = 1\n");
        escrever(t.path(), "docs/Manual Main.pdf", b"%PDF");
        escrever(t.path(), "node_modules/main.ts", b"export const b = 2;\n");
        t
    }

    #[test]
    fn find_acha_main_ts_e_main_js_pelo_nome_e_ignora_node_modules_py_e_pdf() {
        let t = arvore_find();
        let r = buscar_nome(t.path(), t.path(), "main", &["ts", "js"], 50);
        let caminhos = caminhos_de(&r);
        assert_eq!(r.total, 2);
        assert!(caminhos.iter().any(|c| c.ends_with("src/main.ts")));
        assert!(caminhos.iter().any(|c| c.ends_with("src/main.js")));
        assert!(!caminhos
            .iter()
            .any(|c| c.ends_with(".py") || c.ends_with(".pdf")));
        assert!(!caminhos.iter().any(|c| c.contains("node_modules")));
    }

    #[test]
    fn find_sem_filtro_de_extensao_inclui_manual_main_pdf() {
        let t = arvore_find();
        let r = buscar_nome(t.path(), t.path(), "main", &[], 50);
        assert!(nomes_de(&r).contains(&"Manual Main.pdf".to_string()));
    }

    #[test]
    fn find_pontua_o_nome_exato_com_100_mais_50_menos_4_igual_146() {
        assert_eq!(
            pontuar_nome_detalhado("main", "src/main.ts", "main").pontos,
            146.0
        );
    }

    #[test]
    fn find_com_limite_1_devolve_um_resultado_mas_o_total_conta_todos_os_casados() {
        let t = arvore_find();
        let r = buscar_nome(t.path(), t.path(), "main", &[], 1);
        assert_eq!(r.resultados.len(), 1);
        assert_eq!(r.total, 4);
        assert_eq!(r.restantes, Some(3));
    }

    #[test]
    fn find_query_sem_nenhum_casamento_devolve_total_0() {
        let t = arvore_find();
        let r = buscar_nome(t.path(), t.path(), "zzz-inexistente", &[], 50);
        assert_eq!(r.total, 0);
        assert!(r.resultados.is_empty());
        assert_eq!(r.dicas, vec![DICA_OCULTAS.to_string()]);
    }

    fn arvore_excl() -> (tempfile::TempDir, tempfile::TempDir) {
        let t = arvore_find();
        escrever(t.path(), "Arquivo/excl-velho.ts", b"export const v = 1;\n");
        escrever(t.path(), "Vivo/excl-novo.ts", b"export const n = 1;\n");
        let fora = pasta_temp();
        escrever(
            fora.path(),
            "Arquivo/excl-fora.ts",
            b"export const f = 1;\n",
        );
        (t, fora)
    }

    #[test]
    fn find_caminho_absoluto_do_cofre_nao_devolve_arquivo_de_pasta_excluida() {
        let (t, _fora) = arvore_excl();
        let excl = v(&["Arquivo"]);
        let r = buscar_nome_excl(t.path(), t.path(), "excl", &["ts"], 50, &excl);
        let caminhos = caminhos_de(&r);
        assert!(caminhos.iter().any(|c| c.ends_with("Vivo/excl-novo.ts")));
        assert!(!caminhos.iter().any(|c| c.contains("Arquivo/")));
    }

    #[test]
    fn find_caminho_absoluto_de_uma_pasta_excluida_devolve_total_0() {
        let (t, _fora) = arvore_excl();
        let excl = v(&["Arquivo"]);
        let r = buscar_nome_excl(
            &t.path().join("Arquivo"),
            t.path(),
            "excl",
            &["ts"],
            50,
            &excl,
        );
        assert_eq!(r.total, 0);
    }

    #[test]
    fn find_caminho_absoluto_fora_do_cofre_nao_sofre_as_exclusoes() {
        let (t, fora) = arvore_excl();
        let excl = v(&["Arquivo"]);
        let r = buscar_nome_excl(fora.path(), t.path(), "excl", &["ts"], 50, &excl);
        assert!(caminhos_de(&r)
            .iter()
            .any(|c| c.ends_with("Arquivo/excl-fora.ts")));
    }

    fn arvore_baixa() -> tempfile::TempDir {
        let t = pasta_temp();
        for nome in [
            "Comparativo de Eficiencia.txt",
            "Eficiencia Comparativo.txt",
            "Comparativo Eficiencia x.txt",
            "relatorio de vendas.txt",
            "Comparativo vendas.txt",
        ] {
            escrever(t.path(), nome, b"x");
        }
        t
    }

    fn ordenados(mut nomes: Vec<String>) -> Vec<String> {
        nomes.sort();
        nomes
    }

    #[test]
    fn find_com_casamento_completo_mantem_quem_casou_metade_dos_termos_e_corta_o_resto() {
        let t = arvore_baixa();
        let r = buscar_nome(
            t.path(),
            t.path(),
            "Comparativo de Eficiencia",
            &["txt"],
            50,
        );
        assert_eq!(
            ordenados(nomes_de(&r)),
            v(&[
                "Comparativo Eficiencia x.txt",
                "Comparativo de Eficiencia.txt",
                "Eficiencia Comparativo.txt",
            ])
        );
        assert_eq!(r.total, 3);
    }

    #[test]
    fn find_sem_casamento_completo_os_parciais_continuam_aparecendo() {
        let t = arvore_baixa();
        let r = buscar_nome(t.path(), t.path(), "zzz vendas", &["txt"], 50);
        assert_eq!(
            ordenados(nomes_de(&r)),
            v(&["Comparativo vendas.txt", "relatorio de vendas.txt"])
        );
        assert_eq!(r.total, 2);
    }

    #[test]
    fn find_sem_consulta_nao_filtra_nada() {
        let t = arvore_baixa();
        let r = buscar_nome(t.path(), t.path(), "", &["txt"], 50);
        assert_eq!(r.total, 5);
        assert!(!r.resultados[0].contains_key("pontos"));
    }

    #[test]
    fn pontuar_nome_detalhado_devolve_casados_e_tokens_do_casamento_completo() {
        let d = pontuar_nome_detalhado(
            "Comparativo de Eficiencia",
            "Comparativo de Eficiencia.txt",
            "Comparativo de Eficiencia",
        );
        assert_eq!(d.casados, 3);
        assert_eq!(d.tokens, 3);
        assert_eq!(d.pontos, 100.0 + 50.0 - 25.0);
    }

    #[test]
    fn filtrar_baixa_pontuacao_remove_quem_casou_1_de_3_quando_ha_um_completo() {
        let entrada = vec![("completo", 3usize, 3usize), ("parcial", 1, 3)];
        let r = filtrar_baixa_pontuacao(entrada, |i| i.1 as f64 / i.2 as f64);
        assert_eq!(r.iter().map(|i| i.0).collect::<Vec<_>>(), vec!["completo"]);
    }

    #[test]
    fn filtrar_baixa_pontuacao_nao_filtra_quando_nao_ha_casamento_completo() {
        let entrada = vec![("a", 1usize, 3usize), ("b", 2, 3)];
        let r = filtrar_baixa_pontuacao(entrada, |i| i.1 as f64 / i.2 as f64);
        assert_eq!(r.len(), 2);
    }

    // ---- text-search.test.ts ----

    fn linhas_de(texto: &str) -> Vec<String> {
        dividir_linhas(texto)
    }

    #[test]
    fn normalizar_remove_acentos_poe_em_minusculas_e_apara_espacos() {
        assert_eq!(normalizar("  Olá MUNDO "), "ola mundo");
    }

    #[test]
    fn search_text_devolve_as_linhas_que_contem_o_termo_sem_diferenciar_maiusculas() {
        let linhas = linhas_de("Olá Mundo\nsegunda linha\nMUNDO de novo");
        let r = buscar_texto(&linhas, &v(&["mundo"]), "txt", 10);
        assert_eq!(r.iter().map(|t| t.linha).collect::<Vec<_>>(), vec![1, 3]);
        assert_eq!(r[0].trecho, "Olá Mundo");
        assert!(r[0].simbolo_envolvente.is_none());
    }

    #[test]
    fn search_text_ignora_acento_no_termo_e_no_texto() {
        let r = buscar_texto(&linhas_de("Olá Mundo"), &v(&["ola"]), "txt", 10);
        assert_eq!(r.len(), 1);
        assert_eq!(r[0].linha, 1);
    }

    #[test]
    fn search_text_respeita_o_maximo_de_trechos() {
        let r = buscar_texto(&linhas_de("a\na\na"), &v(&["a"]), "txt", 1);
        assert_eq!(r.len(), 1);
        assert_eq!(r[0].linha, 1);
    }

    #[test]
    fn search_text_informa_o_simbolo_envolvente_so_em_arquivos_de_codigo() {
        let ts = linhas_de("function soma(a: number, b: number) {\n  return retorno;\n}\n");
        let com_codigo = buscar_texto(&ts, &v(&["retorno"]), "ts", 10);
        assert_eq!(com_codigo.len(), 1);
        assert_eq!(com_codigo[0].simbolo_envolvente.as_deref(), Some("soma"));
        let com_texto = buscar_texto(&ts, &v(&["retorno"]), "txt", 10);
        assert_eq!(com_texto.len(), 1);
        assert!(com_texto[0].simbolo_envolvente.is_none());
    }

    #[test]
    fn search_text_devolve_lista_vazia_para_termos_vazios_ou_ausentes() {
        let linhas = linhas_de("qualquer coisa");
        assert!(buscar_texto(&linhas, &v(&[""]), "txt", 10).is_empty());
        assert!(buscar_texto(&linhas, &[], "txt", 10).is_empty());
    }

    #[test]
    fn search_text_corta_o_trecho_em_200_caracteres() {
        let longa = "x".repeat(300);
        let r = buscar_texto(&linhas_de(&longa), &v(&["x"]), "txt", 1);
        assert_eq!(comprimento_utf16(&r[0].trecho), 200);
    }

    #[test]
    fn search_text_aceita_o_texto_inteiro_ou_a_lista_de_linhas_com_resultado_igual() {
        let texto = "primeira\nalvo aqui\nterceira\nalvo de novo";
        let por_dividir = buscar_texto(&linhas_de(texto), &v(&["alvo"]), "txt", 5);
        let por_split: Vec<String> = texto.split('\n').map(|s| s.to_string()).collect();
        let com_linhas = buscar_texto(&por_split, &v(&["alvo"]), "txt", 5);
        assert_eq!(por_dividir.len(), 2);
        assert_eq!(com_linhas, por_dividir);
    }

    #[test]
    fn search_text_aceita_lista_de_linhas_em_codigo_e_mantem_o_simbolo_envolvente() {
        let ts = "function soma(a: number, b: number) {\n  return retorno;\n}\n";
        let por_dividir = buscar_texto(&linhas_de(ts), &v(&["retorno"]), "ts", 5);
        let por_split: Vec<String> = ts.split('\n').map(|s| s.to_string()).collect();
        let com_linhas = buscar_texto(&por_split, &v(&["retorno"]), "ts", 5);
        assert_eq!(por_dividir[0].simbolo_envolvente.as_deref(), Some("soma"));
        assert_eq!(com_linhas, por_dividir);
    }

    // ---- universal-search-jsonl.test.ts: searchText com linha longa ----

    #[test]
    fn search_text_linha_curta_mantem_o_inicio_da_linha() {
        let t = buscar_texto(&v(&["abc zebrafish def"]), &v(&["zebrafish"]), "txt", 3);
        assert_eq!(t[0].trecho, "abc zebrafish def");
    }

    #[test]
    fn search_text_termo_dentro_dos_primeiros_caracteres_mantem_o_inicio_da_linha() {
        let linha = format!("inicio zebrafish {}", "x".repeat(400));
        let t = buscar_texto(std::slice::from_ref(&linha), &v(&["zebrafish"]), "txt", 3);
        assert_eq!(t[0].trecho, linha[..200]);
    }

    #[test]
    fn search_text_termo_depois_do_limite_centra_o_trecho_nele_com_reticencias() {
        let linha = format!("{} zebrafish {}", "a".repeat(500), "b".repeat(500));
        let t = buscar_texto(&[linha], &v(&["zebrafish"]), "txt", 3);
        assert!(t[0].trecho.starts_with('…'));
        assert!(t[0].trecho.contains("zebrafish"));
        assert!(comprimento_utf16(&t[0].trecho) <= 200);
    }

    // ---- universal-search.test.ts ----

    fn buscar_com(
        base: &Path,
        onde: &Path,
        termos: &[&str],
        exts: &[&str],
        limite: usize,
        ocultas: bool,
        excluidas: &[String],
    ) -> Payload {
        let extrator = ExtratorConteudo::novo(None);
        let ctx = ContextoUniversal {
            pasta_cofre: base,
            excluidas,
            extrator: &extrator,
            config_dir: ".obsidian",
            indexadas: None,
            redator: None,
        };
        search_universal(
            &ParamsSearchUniversal {
                termos: v(termos),
                extensoes: v(exts),
                pasta: Some(caminho_texto(onde)),
                recursivo: true,
                limite,
                incluir_ocultas: ocultas,
                ..Default::default()
            },
            &ctx,
        )
    }

    fn buscar(pasta: &Path, termos: &[&str], exts: &[&str]) -> Payload {
        buscar_com(pasta, pasta, termos, exts, 50, false, &[])
    }

    fn texto_de(achado: &Achado, campo: &str) -> String {
        achado[campo].as_str().unwrap().to_string()
    }

    fn arvore_busca() -> tempfile::TempDir {
        let t = pasta_temp();
        escrever(
            t.path(),
            "src/a.ts",
            b"export function soma(a: number, b: number): number {\n  const imposto = a * 0.1;\n  return a + b;\n}\n",
        );
        escrever(t.path(), "node_modules/x.ts", b"const imposto = 1;\n");
        escrever(t.path(), "notas.txt", b"Anotacao geral sobre o projeto.\n");
        escrever(t.path(), "dados.csv", b"id;cliente\n1;Alfa\n2;Outra");
        let xlsx = criar_xlsx(&[(
            "Resumo",
            &format!(r#"<row r="15">{}</row>"#, celula("C15", "Alfa")),
        )]);
        escrever(t.path(), "planilha.xlsx", &xlsx);
        let docx = criar_docx(&[
            (Some("Heading1"), "Condicoes gerais"),
            (None, "O contrato vale por um ano."),
        ]);
        escrever(t.path(), "contrato.docx", &docx);
        escrever(
            t.path(),
            "r.pdf",
            &criar_pdf(&["primeira pagina", "segunda pagina com garantia"]),
        );
        t
    }

    #[test]
    fn search_acha_o_termo_no_codigo_com_o_simbolo_envolvente() {
        let t = arvore_busca();
        let r = buscar(t.path(), &["imposto"], &["ts"]);
        assert_eq!(r.total, 1);
        assert_eq!(r.resultados.len(), 1);
        let achado = &r.resultados[0];
        let caminho = texto_de(achado, "caminho");
        assert!(Path::new(&caminho).is_absolute());
        assert!(caminho.ends_with("src/a.ts"));
        assert_eq!(achado["tipo"], "codigo");
        assert_eq!(achado["linha"], 2);
        assert_eq!(achado["simbolo_envolvente"], "soma");
    }

    #[test]
    fn search_acha_a_celula_b2_de_um_csv_com_o_nome_do_cabecalho_da_coluna() {
        let t = arvore_busca();
        let r = buscar(t.path(), &["Alfa"], &["csv"]);
        assert_eq!(r.resultados.len(), 1);
        let a = &r.resultados[0];
        assert_eq!(a["tipo"], "tabela");
        assert_eq!(a["celula"], "B2");
        assert_eq!(a["linha"], 2);
        assert_eq!(a["coluna"], "B");
        assert_eq!(a["coluna_nome"], "cliente");
        assert_eq!(a["valor"], "Alfa");
        assert!(!a.contains_key("aba"));
    }

    #[test]
    fn search_acha_a_celula_c15_de_um_xlsx_com_o_nome_da_aba() {
        let t = arvore_busca();
        let r = buscar(t.path(), &["Alfa"], &["xlsx"]);
        assert_eq!(r.resultados.len(), 1);
        let a = &r.resultados[0];
        assert_eq!(a["celula"], "C15");
        assert_eq!(a["linha"], 15);
        assert_eq!(a["coluna"], "C");
        assert_eq!(a["aba"], "Resumo");
    }

    #[test]
    fn search_o_trecho_da_linha_inclui_as_celulas_vazias_com_o_nome_da_coluna() {
        let t = arvore_busca();
        escrever(t.path(), "celulas-vazias.csv", b"id;cliente;cidade\n1;;SP");
        let r = buscar(t.path(), &["SP"], &["csv"]);
        let achado = r
            .resultados
            .iter()
            .find(|x| x["nome"] == "celulas-vazias.csv")
            .expect("achado");
        let trecho = texto_de(achado, "trecho");
        assert!(trecho.contains("cliente: "));
        assert!(trecho.contains("cidade: SP"));
    }

    #[test]
    fn search_o_trecho_da_linha_curta_inclui_as_colunas_que_faltam_do_cabecalho() {
        let t = arvore_busca();
        escrever(t.path(), "linha-curta.csv", b"id;cliente;cidade\n1;");
        let r = buscar(t.path(), &["1"], &["csv"]);
        let achado = r
            .resultados
            .iter()
            .find(|x| x["nome"] == "linha-curta.csv")
            .expect("achado");
        let trecho = texto_de(achado, "trecho");
        assert!(trecho.contains("cliente: "));
        assert!(trecho.contains("cidade: "));
    }

    #[test]
    fn search_acha_o_paragrafo_de_um_docx_com_a_secao_do_titulo_anterior() {
        let t = arvore_busca();
        let r = buscar(t.path(), &["contrato"], &["docx"]);
        assert_eq!(r.resultados.len(), 1);
        assert_eq!(r.resultados[0]["tipo"], "documento");
        assert_eq!(r.resultados[0]["secao_titulo"], "Condicoes gerais");
    }

    #[test]
    fn search_acha_o_termo_na_pagina_2_de_um_pdf() {
        let t = arvore_busca();
        let r = buscar(t.path(), &["garantia"], &["pdf"]);
        assert_eq!(r.resultados.len(), 1);
        assert_eq!(r.resultados[0]["pagina"], 2);
    }

    #[test]
    fn search_respeita_o_limite_de_resultados_no_total() {
        let t = arvore_busca();
        let r = buscar_com(
            t.path(),
            t.path(),
            &["Alfa"],
            &["csv", "xlsx"],
            1,
            false,
            &[],
        );
        assert_eq!(r.resultados.len(), 1);
    }

    #[test]
    fn search_nao_devolve_arquivos_dentro_de_node_modules() {
        let t = arvore_busca();
        let r = buscar(t.path(), &["imposto"], &["ts"]);
        assert!(!r
            .resultados
            .iter()
            .any(|x| texto_de(x, "caminho").contains("node_modules")));
    }

    #[test]
    fn search_sem_extensoes_devolve_arquivos_de_tipos_diferentes_juntos() {
        let t = arvore_busca();
        let r = buscar(t.path(), &["Alfa", "contrato", "garantia"], &[]);
        let extensoes: HashSet<String> = r
            .resultados
            .iter()
            .map(|x| texto_de(x, "extensao"))
            .collect();
        assert!(extensoes.len() >= 2);
    }

    #[test]
    fn search_sem_termos_validos_devolve_total_0_com_dica() {
        let t = arvore_busca();
        let r = buscar(t.path(), &["  "], &["ts"]);
        assert_eq!(r.total, 0);
        assert_eq!(r.dicas, v(&["Informe ao menos um termo"]));
    }

    fn arvore_excl_busca() -> (tempfile::TempDir, tempfile::TempDir) {
        let t = arvore_busca();
        escrever(t.path(), "Arquivo/velho.txt", b"marcador-excl antigo\n");
        escrever(t.path(), "Vivo/novo.txt", b"marcador-excl atual\n");
        let fora = pasta_temp();
        escrever(fora.path(), "Arquivo.txt", b"marcador-excl fora\n");
        escrever(fora.path(), "Arquivo/f.txt", b"marcador-excl fora2\n");
        (t, fora)
    }

    fn caminhos_achados(p: &Payload) -> Vec<String> {
        p.resultados
            .iter()
            .map(|x| texto_de(x, "caminho"))
            .collect()
    }

    #[test]
    fn search_caminho_absoluto_do_cofre_nao_devolve_arquivo_de_pasta_excluida() {
        let (t, _fora) = arvore_excl_busca();
        let excl = v(&["Arquivo"]);
        let r = buscar_com(
            t.path(),
            t.path(),
            &["marcador-excl"],
            &["txt"],
            50,
            false,
            &excl,
        );
        let caminhos = caminhos_achados(&r);
        assert!(caminhos.iter().any(|c| c.ends_with("Vivo/novo.txt")));
        assert!(!caminhos.iter().any(|c| c.contains("Arquivo/")));
    }

    #[test]
    fn search_caminho_absoluto_de_uma_pasta_excluida_devolve_total_0() {
        let (t, _fora) = arvore_excl_busca();
        let excl = v(&["Arquivo"]);
        let onde = t.path().join("Arquivo");
        let r = buscar_com(
            t.path(),
            &onde,
            &["marcador-excl"],
            &["txt"],
            50,
            false,
            &excl,
        );
        assert_eq!(r.total, 0);
    }

    #[test]
    fn search_caminho_absoluto_fora_do_cofre_nao_sofre_as_exclusoes() {
        let (t, fora) = arvore_excl_busca();
        let excl = v(&["Arquivo"]);
        let r = buscar_com(
            t.path(),
            fora.path(),
            &["marcador-excl"],
            &["txt"],
            50,
            false,
            &excl,
        );
        let caminhos = caminhos_achados(&r);
        assert!(caminhos.iter().any(|c| c.ends_with("Arquivo/f.txt")));
        assert!(caminhos.iter().any(|c| c.ends_with("Arquivo.txt")));
    }

    // ---- universal-search-jsonl.test.ts ----

    fn linha_curta() -> String {
        json!({"type": "user", "message": {"role": "user", "content": "pergunta sintetica sobre zebrafish"}})
            .to_string()
    }

    fn linha_longa() -> String {
        json!({"type": "assistant", "message": {"role": "assistant", "content": format!(
            "{}marcador-profundo-xyz e o resto {}",
            "preenchimento ".repeat(40),
            "fim ".repeat(30)
        )}})
        .to_string()
    }

    fn arvore_jsonl() -> tempfile::TempDir {
        let t = pasta_temp();
        escrever(
            t.path(),
            "conversas/sessao-1.jsonl",
            format!("{}\n{}\n", linha_curta(), linha_longa()).as_bytes(),
        );
        escrever(
            t.path(),
            "conversas/sessao-2.ndjson",
            format!("{}\n", linha_curta()).as_bytes(),
        );
        escrever(
            t.path(),
            ".claude/projects/p/sessao-3.jsonl",
            format!("{}\n", linha_curta()).as_bytes(),
        );
        t
    }

    #[test]
    fn jsonl_e_ndjson_contam_como_texto() {
        assert_eq!(tipo_do_arquivo("jsonl"), TipoArquivo::Texto);
        assert_eq!(tipo_do_arquivo("NDJSON"), TipoArquivo::Texto);
    }

    #[test]
    fn jsonl_acha_texto_dentro_de_um_jsonl_pedindo_a_extensao() {
        let t = arvore_jsonl();
        let r = buscar(t.path(), &["zebrafish"], &["jsonl"]);
        assert_eq!(r.resultados.len(), 1);
        assert!(texto_de(&r.resultados[0], "caminho").ends_with("conversas/sessao-1.jsonl"));
        assert_eq!(r.resultados[0]["tipo"], "texto");
        assert_eq!(r.resultados[0]["linha"], 1);
    }

    #[test]
    fn jsonl_acha_o_jsonl_tambem_com_extensoes_vazias_todas() {
        let t = arvore_jsonl();
        let r = buscar(t.path(), &["zebrafish"], &[]);
        let mut nomes: Vec<String> = r.resultados.iter().map(|x| texto_de(x, "nome")).collect();
        nomes.sort();
        assert_eq!(nomes, v(&["sessao-1.jsonl", "sessao-2.ndjson"]));
    }

    #[test]
    fn jsonl_o_trecho_de_uma_linha_longa_mostra_o_termo_depois_do_200o_caractere() {
        let t = arvore_jsonl();
        let r = buscar(t.path(), &["marcador-profundo-xyz"], &["jsonl"]);
        assert_eq!(r.resultados.len(), 1);
        assert_eq!(r.resultados[0]["linha"], 2);
        let trecho = texto_de(&r.resultados[0], "trecho");
        assert!(trecho.contains("marcador-profundo-xyz"));
        assert!(comprimento_utf16(&trecho) <= 200);
    }

    #[test]
    fn jsonl_pasta_oculta_claude_so_entra_com_incluir_ocultas() {
        let t = arvore_jsonl();
        let sem = buscar_com(
            t.path(),
            t.path(),
            &["zebrafish"],
            &["jsonl"],
            50,
            false,
            &[],
        );
        assert!(!caminhos_achados(&sem)
            .iter()
            .any(|c| c.contains(".claude/")));
        let com = buscar_com(
            t.path(),
            t.path(),
            &["zebrafish"],
            &["jsonl"],
            50,
            true,
            &[],
        );
        assert!(caminhos_achados(&com)
            .iter()
            .any(|c| c.contains(".claude/")));
    }

    #[test]
    fn jsonl_a_exclusao_de_pasta_continua_valendo() {
        let t = arvore_jsonl();
        let excl = v(&["conversas"]);
        let r = buscar_com(
            t.path(),
            t.path(),
            &["zebrafish"],
            &["jsonl"],
            50,
            false,
            &excl,
        );
        assert!(!caminhos_achados(&r)
            .iter()
            .any(|c| c.contains("conversas/")));
    }

    // ---- busca-universal-limites.test.ts: truncado e dicas ----

    fn arvore_limites() -> tempfile::TempDir {
        let t = pasta_temp();
        for i in 1..=5 {
            escrever(
                t.path(),
                &format!("achados/a{i}.txt"),
                format!("linha com alvo {i}\n").as_bytes(),
            );
        }
        escrever(
            t.path(),
            "grande/grande.txt",
            &vec![b'a'; 5 * 1024 * 1024 + 1],
        );
        for i in 1..=12 {
            escrever(
                t.path(),
                &format!("doze/arq{i:02}.txt"),
                b"linha com alvo\n",
            );
        }
        t
    }

    fn buscar_achados(t: &tempfile::TempDir, limite: usize, sub: &str) -> Payload {
        let onde = t.path().join(sub);
        buscar_com(t.path(), &onde, &["alvo"], &["txt"], limite, false, &[])
    }

    #[test]
    fn limites_marca_truncado_e_avisa_do_limite_quando_ha_mais_achados() {
        let t = arvore_limites();
        let r = buscar_achados(&t, 3, "achados");
        assert_eq!(r.total, 3);
        assert_eq!(r.resultados.len(), 3);
        assert_eq!(r.truncado, Some(true));
        assert!(r
            .dicas
            .iter()
            .any(|d| d.contains("Resultados limitados a 3")));
    }

    #[test]
    fn limites_nao_marca_truncado_quando_os_achados_cabem_exatamente_no_limite() {
        let t = arvore_limites();
        let r = buscar_achados(&t, 5, "achados");
        assert_eq!(r.total, 5);
        assert_eq!(r.truncado, None);
        assert!(r.dicas.is_empty());
    }

    #[test]
    fn limites_nao_marca_truncado_quando_o_limite_sobra() {
        let t = arvore_limites();
        let r = buscar_achados(&t, 10, "achados");
        assert_eq!(r.total, 5);
        assert_eq!(r.truncado, None);
    }

    #[test]
    fn limites_avisa_que_arquivo_acima_de_5_mb_nao_foi_lido() {
        let t = arvore_limites();
        let r = buscar_achados(&t, 10, "grande");
        assert_eq!(r.total, 0);
        assert!(r
            .dicas
            .iter()
            .any(|d| d.contains("acima do limite de tamanho")));
    }

    #[test]
    fn limites_com_o_limite_padrao_de_10_a_busca_devolve_10_e_marca_truncado() {
        // Adaptação de "limite padrao das tools universais": o padrão 10 é aplicado por tools.rs.
        let t = arvore_limites();
        let r = buscar_achados(&t, 10, "doze");
        assert_eq!(r.total, 10);
        assert_eq!(r.truncado, Some(true));
    }

    #[test]
    fn limites_com_o_limite_padrao_de_10_o_find_devolve_10_resultados() {
        let t = arvore_limites();
        let r = buscar_nome(&t.path().join("doze"), t.path(), "arq", &["txt"], 10);
        assert_eq!(r.resultados.len(), 10);
    }

    // ---- universal-read.test.ts ----

    fn ler_em(base: &Path, excluidas: &[String], params: ParamsLeituraUniversal) -> Payload {
        let extrator = ExtratorConteudo::novo(None);
        let ctx = ContextoUniversal {
            pasta_cofre: base,
            excluidas,
            extrator: &extrator,
            config_dir: ".obsidian",
            indexadas: None,
            redator: None,
        };
        get_section_universal(&params, &ctx)
    }

    fn ler(base: &Path, arquivo: &str) -> Payload {
        ler_em(
            base,
            &[],
            ParamsLeituraUniversal {
                arquivo: arquivo.to_string(),
                ..Default::default()
            },
        )
    }

    fn ler_secao(base: &Path, arquivo: &str, secao: &str) -> Payload {
        ler_em(
            base,
            &[],
            ParamsLeituraUniversal {
                arquivo: arquivo.to_string(),
                secao: Some(secao.to_string()),
                ..Default::default()
            },
        )
    }

    fn ler_linhas(base: &Path, arquivo: &str, ini: Option<i64>, fim: Option<i64>) -> Payload {
        ler_em(
            base,
            &[],
            ParamsLeituraUniversal {
                arquivo: arquivo.to_string(),
                linha_inicio: ini,
                linha_fim: fim,
                ..Default::default()
            },
        )
    }

    fn arvore_leitura() -> tempfile::TempDir {
        let t = pasta_temp();
        escrever(
            t.path(),
            "src/a.ts",
            concat!(
                "export function soma(a: number, b: number): number {\n",
                "  return a + b;\n",
                "}\n",
                "\n",
                "export function subtrai(a: number, b: number): number {\n",
                "  return a - b;\n",
                "}\n",
                "\n",
                "export function multiplica(a: number, b: number): number {\n",
                "  return a * b;\n",
                "}\n",
            )
            .as_bytes(),
        );
        escrever(
            t.path(),
            "doc.md",
            b"# Titulo geral\nIntroducao.\n\n## Um\nTexto um.\n\n## Dois\nTexto dois.\nSegunda linha de dois.\n\n### Subsecao de dois\nDetalhe.\n\n## Tres\nFim.\n",
        );
        escrever(
            t.path(),
            "notas.txt",
            b"linha 1\nlinha 2\nlinha 3\nlinha 4\nlinha 5\n",
        );
        escrever(
            t.path(),
            "intro.docx",
            &criar_docx(&[
                (Some("Heading1"), "Intro"),
                (None, "Primeiro paragrafo."),
                (None, "Segundo paragrafo."),
            ]),
        );
        escrever(
            t.path(),
            "r.pdf",
            &criar_pdf(&["pagina um", "pagina dois", "pagina tres"]),
        );
        escrever(t.path(), "planilha.xlsx", &[80, 75, 3, 4]);
        escrever(
            t.path(),
            "anexos/segredo.txt",
            b"conteudo fora do alcance\n",
        );
        let grande: Vec<String> = (1..=250).map(|i| format!("linha {i}")).collect();
        escrever(
            t.path(),
            "grande.txt",
            format!("{}\n", grande.join("\n")).as_bytes(),
        );
        t
    }

    #[test]
    fn leitura_devolve_o_bloco_completo_da_funcao_pelo_nome_do_simbolo() {
        let t = arvore_leitura();
        let r = ler_secao(t.path(), "src/a.ts", "soma");
        assert_eq!(r.total, 1);
        let a = &r.resultados[0];
        assert_eq!(a["tipo"], "codigo");
        assert_eq!(a["caminho"], "src/a.ts");
        assert_eq!(a["nome"], "a.ts");
        assert_eq!(a["extensao"], "ts");
        assert_eq!(a["secao_titulo"], "soma");
        assert_eq!(a["secao_linha"], 1);
        assert_eq!(a["linha_inicio"], 1);
        assert_eq!(a["linha_fim"], 3);
        assert_eq!(
            a["conteudo"],
            "export function soma(a: number, b: number): number {\n  return a + b;\n}"
        );
    }

    #[test]
    fn leitura_sem_secao_lista_os_simbolos_do_arquivo_de_codigo() {
        let t = arvore_leitura();
        let r = ler(t.path(), "src/a.ts");
        assert_eq!(r.total, 1);
        let nomes: Vec<&str> = r.resultados[0]["simbolos_disponiveis"]
            .as_array()
            .unwrap()
            .iter()
            .map(|s| s["nome"].as_str().unwrap())
            .collect();
        assert_eq!(nomes, vec!["soma", "subtrai", "multiplica"]);
        assert_eq!(
            r.dicas,
            v(&["Use 'secao' ou linha_inicio/linha_fim para ler o trecho"])
        );
    }

    #[test]
    fn leitura_simbolo_inexistente_devolve_total_0_e_cita_os_simbolos_disponiveis() {
        let t = arvore_leitura();
        let r = ler_secao(t.path(), "src/a.ts", "inexistente");
        assert_eq!(r.total, 0);
        assert!(r.resultados.is_empty());
        assert!(r.dicas[0].contains("Disponíveis: soma, subtrai, multiplica"));
    }

    #[test]
    fn leitura_linha_inicio_e_linha_fim_devolvem_exatamente_as_linhas_pedidas() {
        let t = arvore_leitura();
        let r = ler_linhas(t.path(), "notas.txt", Some(2), Some(3));
        assert_eq!(r.total, 1);
        assert_eq!(r.resultados[0]["tipo"], "texto");
        assert_eq!(r.resultados[0]["linha"], 2);
        assert_eq!(r.resultados[0]["conteudo"], "linha 2\nlinha 3");
    }

    #[test]
    fn leitura_markdown_com_secao_comeca_no_cabecalho_e_vai_ate_o_proximo_de_mesmo_nivel() {
        let t = arvore_leitura();
        let r = ler_secao(t.path(), "doc.md", "dois");
        assert_eq!(r.total, 1);
        let conteudo = texto_de(&r.resultados[0], "conteudo");
        assert!(conteudo.starts_with("## Dois"));
        assert!(conteudo.contains("### Subsecao de dois"));
        assert!(!conteudo.contains("## Tres"));
    }

    fn titulos_de(a: &Achado) -> Vec<String> {
        a["cabecalhos_disponiveis"]
            .as_array()
            .unwrap()
            .iter()
            .map(|c| c["titulo"].as_str().unwrap().to_string())
            .collect()
    }

    #[test]
    fn leitura_markdown_sem_secao_lista_os_cabecalhos() {
        let t = arvore_leitura();
        let r = ler(t.path(), "doc.md");
        assert_eq!(r.total, 1);
        assert_eq!(
            titulos_de(&r.resultados[0]),
            v(&["Titulo geral", "Um", "Dois", "Subsecao de dois", "Tres"])
        );
    }

    #[test]
    fn leitura_markdown_com_secao_inexistente_lista_os_cabecalhos_na_dica() {
        let t = arvore_leitura();
        let r = ler_secao(t.path(), "doc.md", "nada");
        assert_eq!(r.total, 0);
        assert!(r.dicas[0].contains("Cabeçalhos: Titulo geral, Um, Dois"));
    }

    #[test]
    fn leitura_docx_com_secao_devolve_os_paragrafos_seguintes_ao_cabecalho() {
        let t = arvore_leitura();
        let r = ler_secao(t.path(), "intro.docx", "intro");
        assert_eq!(r.total, 1);
        let a = &r.resultados[0];
        assert_eq!(a["tipo"], "documento");
        assert_eq!(a["secao_titulo"], "Intro");
        assert_eq!(a["conteudo"], "Primeiro paragrafo.\nSegundo paragrafo.");
    }

    #[test]
    fn leitura_pdf_com_intervalo_de_paginas_junta_as_paginas_com_o_separador() {
        let t = arvore_leitura();
        let r = ler_em(
            t.path(),
            &[],
            ParamsLeituraUniversal {
                arquivo: "r.pdf".to_string(),
                pagina_inicio: Some(2),
                pagina_fim: Some(3),
                ..Default::default()
            },
        );
        assert_eq!(r.total, 1);
        assert_eq!(r.resultados[0]["pagina"], 2);
        assert_eq!(
            r.resultados[0]["conteudo"],
            "pagina dois\n\n--- página 3 ---\n\npagina tres"
        );
    }

    #[test]
    fn leitura_pdf_sem_paginas_le_a_pagina_1_e_informa_o_total_de_paginas() {
        let t = arvore_leitura();
        let r = ler(t.path(), "r.pdf");
        assert_eq!(r.resultados[0]["pagina"], 1);
        assert_eq!(r.resultados[0]["conteudo"], "pagina um");
        assert_eq!(
            r.dicas,
            v(&["PDF com 3 páginas; use pagina_inicio/pagina_fim"])
        );
    }

    #[test]
    fn leitura_caminho_inexistente_devolve_total_0_e_dica_de_arquivo_nao_encontrado() {
        let t = arvore_leitura();
        let r = ler(t.path(), "nao-existe.ts");
        assert_eq!(r.total, 0);
        assert_eq!(r.dicas, v(&["Arquivo não encontrado: nao-existe.ts"]));
    }

    #[test]
    fn leitura_alvo_que_e_pasta_devolve_a_dica_de_pasta_e_inexistente_continua_nao_encontrado() {
        let t = arvore_leitura();
        let r = ler(t.path(), "src");
        assert_eq!(r.total, 0);
        assert_eq!(
            r.dicas,
            v(&["O caminho aponta para uma pasta; informe um arquivo (use list_files para listar o conteúdo da pasta)."])
        );
        let n = ler(t.path(), "src/nao-existe");
        assert_eq!(n.dicas, v(&["Arquivo não encontrado: src/nao-existe"]));
    }

    #[test]
    fn leitura_pasta_excluida_nao_revela_que_e_pasta() {
        let t = arvore_leitura();
        let r = ler_em(
            t.path(),
            &v(&["anexos"]),
            ParamsLeituraUniversal {
                arquivo: "anexos".to_string(),
                ..Default::default()
            },
        );
        assert_eq!(r.dicas, v(&["Arquivo não encontrado: anexos"]));
    }

    #[test]
    fn leitura_docx_com_intervalo_maior_que_o_ultimo_paragrafo_devolve_a_dica_com_o_numero() {
        let t = arvore_leitura();
        let r = ler_linhas(t.path(), "intro.docx", Some(1), Some(99));
        assert_eq!(r.total, 1);
        let ultimo = r.resultados[0]["linha_fim"].as_i64().unwrap();
        assert_eq!(
            r.dicas,
            vec![format!(
                "Intervalo limitado ao último parágrafo com texto ({ultimo})."
            )]
        );
    }

    #[test]
    fn leitura_docx_com_intervalo_dentro_do_teto_nao_tem_a_dica() {
        let t = arvore_leitura();
        let r = ler_linhas(t.path(), "intro.docx", Some(1), Some(2));
        assert_eq!(r.total, 1);
        assert!(r.dicas.is_empty());
    }

    #[test]
    fn leitura_xlsx_devolve_total_0_e_manda_usar_read_table() {
        let t = arvore_leitura();
        let r = ler(t.path(), "planilha.xlsx");
        assert_eq!(r.total, 0);
        assert_eq!(r.dicas, v(&["Para planilhas use a tool read_table"]));
    }

    #[test]
    fn leitura_arquivo_dentro_de_pasta_excluida_e_tratado_como_nao_encontrado() {
        let t = arvore_leitura();
        let r = ler_em(
            t.path(),
            &v(&["anexos"]),
            ParamsLeituraUniversal {
                arquivo: "anexos/segredo.txt".to_string(),
                ..Default::default()
            },
        );
        assert_eq!(r.total, 0);
        assert_eq!(r.dicas, v(&["Arquivo não encontrado: anexos/segredo.txt"]));
    }

    #[test]
    fn leitura_caminho_relativo_sem_pasta_do_cofre_devolve_total_0_com_a_dica_do_cofre() {
        let t = arvore_leitura();
        let r = ler(Path::new(""), "src/a.ts");
        assert_eq!(r.total, 0);
        assert_eq!(r.dicas, v(&["Caminho do cofre indisponível"]));
        drop(t);
    }

    #[test]
    fn leitura_caminho_absoluto_funciona_sem_pasta_do_cofre() {
        let t = arvore_leitura();
        let absoluto = caminho_texto(&t.path().join("notas.txt"));
        let r = ler_linhas(Path::new(""), &absoluto, Some(1), Some(1));
        assert_eq!(r.total, 1);
        assert_eq!(r.resultados[0]["conteudo"], "linha 1");
    }

    #[test]
    fn leitura_texto_sem_intervalo_devolve_as_primeiras_200_linhas_com_dica_de_paginacao() {
        let t = arvore_leitura();
        let r = ler(t.path(), "grande.txt");
        assert_eq!(r.total, 1);
        assert_eq!(r.resultados[0]["linha_fim"], 200);
        assert_eq!(
            r.resultados[0]["conteudo"]
                .as_str()
                .unwrap()
                .split('\n')
                .count(),
            200
        );
        assert_eq!(
            r.dicas,
            v(&["Arquivo com 250 linhas; use linha_inicio/linha_fim"])
        );
    }

    // ---- universal-read-cercas.test.ts ----

    fn arvore_cercas() -> tempfile::TempDir {
        let t = pasta_temp();
        let cerca = "`".repeat(3);
        let linhas = [
            "---",
            "titulo: x",
            "# comentario yaml",
            "---",
            "# Titulo",
            "## Instalar",
            cerca.as_str(),
            "# comentario de shell",
            "npm i",
            cerca.as_str(),
            "depois da cerca",
            "~~~~",
            "# outro comentario",
            "~~~~",
            "## Uso",
            "texto de uso",
        ];
        escrever(t.path(), "doc.md", linhas.join("\n").as_bytes());
        t
    }

    #[test]
    fn cercas_listar_sem_secao_mostra_so_os_cabecalhos_reais() {
        let t = arvore_cercas();
        let r = ler(t.path(), "doc.md");
        assert_eq!(r.total, 1);
        assert_eq!(
            titulos_de(&r.resultados[0]),
            v(&["Titulo", "Instalar", "Uso"])
        );
    }

    #[test]
    fn cercas_a_secao_anterior_ao_bloco_inclui_o_bloco_de_codigo_inteiro() {
        let t = arvore_cercas();
        let r = ler_secao(t.path(), "doc.md", "Instalar");
        assert_eq!(r.total, 1);
        let conteudo = texto_de(&r.resultados[0], "conteudo");
        assert!(conteudo.contains("# comentario de shell"));
        assert!(conteudo.contains("npm i"));
        assert!(conteudo.contains("depois da cerca"));
        assert!(!conteudo.contains("texto de uso"));
    }

    #[test]
    fn cercas_a_linha_de_uso_e_o_numero_real_da_linha_contando_o_frontmatter() {
        let t = arvore_cercas();
        let r = ler_secao(t.path(), "doc.md", "Uso");
        assert_eq!(r.total, 1);
        assert_eq!(r.resultados[0]["secao_linha"], 15);
    }

    // ---- protecao-leitura.test.ts: get_section ----

    fn falso() -> String {
        format!("sk-ant-{}", "A".repeat(30))
    }

    fn arvore_protecao() -> tempfile::TempDir {
        let t = pasta_temp();
        escrever(t.path(), ".env", b"TOKEN=abc\n");
        escrever(
            t.path(),
            ".claude/.credentials.json",
            b"{\"token\": \"abc\"}\n",
        );
        escrever(
            t.path(),
            "notas.txt",
            format!("chave {}\n", falso()).as_bytes(),
        );
        escrever(t.path(), "livre.txt", b"texto livre");
        t
    }

    #[test]
    fn protecao_recusa_o_env_pelo_caminho_absoluto_sem_revelar_o_conteudo() {
        let t = arvore_protecao();
        let r = ler(t.path(), &caminho_texto(&t.path().join(".env")));
        assert_eq!(r.total, 0);
        assert!(r.resultados.is_empty());
        assert!(r.dicas[0].starts_with("Acesso bloqueado"));
    }

    #[test]
    fn protecao_recusa_o_credentials_json_pelo_caminho_relativo() {
        let t = arvore_protecao();
        let r = ler(t.path(), ".claude/.credentials.json");
        assert_eq!(r.total, 0);
        assert!(r.dicas[0].starts_with("Acesso bloqueado"));
    }

    #[test]
    fn protecao_redige_o_token_falso_no_conteudo_de_um_txt_comum() {
        let t = arvore_protecao();
        let r = ler(t.path(), "notas.txt");
        assert_eq!(r.total, 1);
        let conteudo = texto_de(&r.resultados[0], "conteudo");
        assert!(conteudo.contains("[REDIGIDO]"));
        assert!(!conteudo.contains(&falso()));
    }

    #[test]
    fn protecao_le_um_arquivo_comum_sem_alterar_o_conteudo() {
        let t = arvore_protecao();
        let r = ler(t.path(), "livre.txt");
        assert_eq!(r.total, 1);
        assert_eq!(r.resultados[0]["conteudo"], "texto livre");
    }

    // ==== FIM DOS TESTES ====
}
