//! Leitura de .docx para exibição: devolve os blocos do documento (parágrafos com trechos
//! formatados, títulos, listas, tabelas e imagens) na ordem original.
//!
//! É um leitor separado de `leitor_docx` (que só extrai texto para a busca e é porte do plugin):
//! este lê também `word/styles.xml`, `word/numbering.xml` e as relações do documento, e nunca
//! altera o arquivo. O XML é percorrido com um tokenizador simples, sem DOM, no mesmo estilo
//! dos outros leitores do índice.

use std::collections::HashMap;
use std::io::{Cursor, Read, Seek};
use std::sync::OnceLock;

use regex::Regex;
use serde::Serialize;

use crate::xml::{atributo, decodificar_xml};

/// Mensagem de erro para um arquivo que não é um docx válido (a mesma do leitor de busca).
const DOCX_INVALIDO: &str = "DOCX inválido";
/// Maior parte XML lida do zip (protege de arquivos que se expandem demais).
const LIMITE_PARTE_XML: u64 = 64 * 1024 * 1024;
/// Maior imagem embutida mostrada.
const LIMITE_IMAGEM: u64 = 5 * 1024 * 1024;
/// Soma máxima dos bytes das imagens mostradas.
const LIMITE_TOTAL_IMAGENS: usize = 12 * 1024 * 1024;
/// EMU (unidade do Word) por pixel.
const EMU_POR_PIXEL: u64 = 9525;

/// Imagem embutida no documento, já em base64.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct ImagemDocx {
    pub tipo_mime: String,
    pub dados: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub largura: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub altura: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub descricao: Option<String>,
}

fn falso(valor: &bool) -> bool {
    !*valor
}

/// Pedaço de um parágrafo com a mesma formatação: texto ou uma imagem.
#[derive(Debug, Clone, PartialEq, Default, Serialize)]
pub struct Trecho {
    pub texto: String,
    #[serde(skip_serializing_if = "falso")]
    pub negrito: bool,
    #[serde(skip_serializing_if = "falso")]
    pub italico: bool,
    #[serde(skip_serializing_if = "falso")]
    pub codigo: bool,
    #[serde(skip_serializing_if = "falso")]
    pub sublinhado: bool,
    #[serde(skip_serializing_if = "falso")]
    pub tachado: bool,
    #[serde(skip_serializing_if = "falso")]
    pub sobrescrito: bool,
    #[serde(skip_serializing_if = "falso")]
    pub subscrito: bool,
    /// Destino de um link externo.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub link: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub imagem: Option<ImagemDocx>,
}

/// Posição do parágrafo numa lista.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct ItemLista {
    pub ordenada: bool,
    /// Nível de recuo, a partir de 0.
    pub nivel: u8,
}

/// Parágrafo do documento.
#[derive(Debug, Clone, PartialEq, Default, Serialize)]
pub struct ParagrafoDocx {
    pub trechos: Vec<Trecho>,
    /// Nível de título de 1 a 6.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub titulo: Option<u8>,
    /// "titulo", "subtitulo" ou "citacao".
    #[serde(skip_serializing_if = "Option::is_none")]
    pub variante: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub lista: Option<ItemLista>,
    /// "centro", "direita" ou "justificado".
    #[serde(skip_serializing_if = "Option::is_none")]
    pub alinhamento: Option<String>,
}

/// Célula de tabela; `oculta` marca a continuação de uma mesclagem vertical.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct CelulaDocx {
    pub paragrafos: Vec<ParagrafoDocx>,
    pub colspan: u32,
    pub rowspan: u32,
    pub oculta: bool,
}

/// Linha de tabela.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct LinhaDocx {
    pub cabecalho: bool,
    pub celulas: Vec<CelulaDocx>,
}

/// Bloco do corpo do documento.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(tag = "tipo", rename_all = "snake_case")]
pub enum BlocoDocx {
    Paragrafo(ParagrafoDocx),
    Tabela { linhas: Vec<LinhaDocx> },
}

/// Documento pronto para a tela.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct DocumentoExibicao {
    pub blocos: Vec<BlocoDocx>,
    /// Avisos em português sobre o que não foi mostrado (por exemplo, imagens).
    pub avisos: Vec<String>,
}

// ---------------------------------------------------------------------------------------------
// Tokenizador
// ---------------------------------------------------------------------------------------------

enum Evento<'a> {
    Abre {
        nome: &'a str,
        atributos: &'a str,
        vazio: bool,
    },
    Fecha(&'a str),
    Texto(&'a str),
}

fn regex_evento() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    RE.get_or_init(|| {
        Regex::new(r"(?s)<\?.*?\?>|<!--.*?-->|<(/?)([A-Za-z_][^\s/>]*)([^>]*?)(/?)>|([^<]+)")
            .expect("regex de evento")
    })
}

fn eventos(xml: &str) -> Vec<Evento<'_>> {
    regex_evento()
        .captures_iter(xml)
        .filter_map(|c| {
            if let Some(texto) = c.get(5) {
                return Some(Evento::Texto(texto.as_str()));
            }
            let nome = c.get(2)?.as_str();
            if c.get(1).is_some_and(|m| !m.as_str().is_empty()) {
                return Some(Evento::Fecha(nome));
            }
            Some(Evento::Abre {
                nome,
                atributos: c.get(3).map_or("", |m| m.as_str()),
                vazio: c.get(4).is_some_and(|m| !m.as_str().is_empty()),
            })
        })
        .collect()
}

/// Valor do atributo `w:val` (ou outro) já decodificado.
fn valor(atributos: &str, nome: &str) -> Option<String> {
    atributo(atributos, nome).map(|v| decodificar_xml(&v))
}

/// Interpretação de um elemento liga/desliga do Word (`<w:b/>`, `<w:b w:val="0"/>`).
fn ligado(atributos: &str) -> bool {
    !matches!(
        valor(atributos, "w:val").as_deref(),
        Some("0" | "false" | "off" | "none")
    )
}

// ---------------------------------------------------------------------------------------------
// Estilos, numeração e relações
// ---------------------------------------------------------------------------------------------

#[derive(Debug, Clone, Default)]
struct EstiloBruto {
    nome: String,
    base: Option<String>,
    negrito: Option<bool>,
    italico: Option<bool>,
    codigo: Option<bool>,
    outline: Option<u8>,
    num: Option<(String, u8)>,
}

#[derive(Debug, Clone, Default)]
struct EstiloResolvido {
    nome: String,
    negrito: Option<bool>,
    italico: Option<bool>,
    codigo: Option<bool>,
    outline: Option<u8>,
    num: Option<(String, u8)>,
}

fn fonte_monoespacada(atributos: &str) -> bool {
    for chave in ["w:ascii", "w:hAnsi", "w:cs"] {
        if let Some(fonte) = valor(atributos, chave) {
            let f = fonte.trim().to_lowercase();
            if matches!(
                f.as_str(),
                "consolas"
                    | "courier"
                    | "courier new"
                    | "jetbrains mono"
                    | "fira code"
                    | "lucida console"
                    | "menlo"
                    | "monaco"
                    | "monospace"
                    | "dejavu sans mono"
                    | "source code pro"
            ) {
                return true;
            }
        }
    }
    false
}

fn nome_estilo_codigo(nome: &str) -> bool {
    let compacto = nome.trim().to_lowercase().replace(' ', "");
    matches!(
        compacto.as_str(),
        "code"
            | "htmlcode"
            | "código"
            | "codigo"
            | "verbatim"
            | "sourcetext"
            | "macrotext"
            | "codechar"
            | "códigochar"
            | "codigochar"
    )
}

fn ler_estilos(xml: &str) -> HashMap<String, EstiloBruto> {
    let mut estilos = HashMap::new();
    let mut atual: Option<(String, EstiloBruto)> = None;
    let mut em_ppr = false;
    let mut em_rpr = false;
    let mut em_num = false;
    for evento in eventos(xml) {
        match evento {
            Evento::Abre {
                nome,
                atributos,
                vazio,
            } => match nome {
                "w:style" => {
                    if let Some(id) = valor(atributos, "w:styleId") {
                        atual = Some((id, EstiloBruto::default()));
                    }
                    if vazio {
                        if let Some((id, estilo)) = atual.take() {
                            estilos.insert(id, estilo);
                        }
                    }
                }
                "w:pPr" if !vazio => em_ppr = true,
                "w:rPr" if !vazio => em_rpr = true,
                "w:numPr" if !vazio => em_num = true,
                _ => {
                    let Some((_, estilo)) = atual.as_mut() else {
                        continue;
                    };
                    match nome {
                        "w:name" => estilo.nome = valor(atributos, "w:val").unwrap_or_default(),
                        "w:basedOn" => estilo.base = valor(atributos, "w:val"),
                        "w:b" if em_rpr => estilo.negrito = Some(ligado(atributos)),
                        "w:i" if em_rpr => estilo.italico = Some(ligado(atributos)),
                        "w:rFonts" if em_rpr && fonte_monoespacada(atributos) => {
                            estilo.codigo = Some(true);
                        }
                        "w:outlineLvl" if em_ppr => {
                            estilo.outline = valor(atributos, "w:val")
                                .and_then(|v| v.parse::<u8>().ok())
                                .filter(|n| *n < 9)
                                .map(|n| n + 1);
                        }
                        "w:numId" if em_num => {
                            let ilvl = estilo.num.as_ref().map_or(0, |(_, l)| *l);
                            estilo.num =
                                Some((valor(atributos, "w:val").unwrap_or_default(), ilvl));
                        }
                        "w:ilvl" if em_num => {
                            let id = estilo
                                .num
                                .as_ref()
                                .map(|(i, _)| i.clone())
                                .unwrap_or_default();
                            let nivel = valor(atributos, "w:val")
                                .and_then(|v| v.parse::<u8>().ok())
                                .unwrap_or(0);
                            estilo.num = Some((id, nivel));
                        }
                        _ => {}
                    }
                }
            },
            Evento::Fecha(nome) => match nome {
                "w:style" => {
                    if let Some((id, estilo)) = atual.take() {
                        estilos.insert(id, estilo);
                    }
                    em_ppr = false;
                    em_rpr = false;
                    em_num = false;
                }
                "w:pPr" => em_ppr = false,
                "w:rPr" => em_rpr = false,
                "w:numPr" => em_num = false,
                _ => {}
            },
            Evento::Texto(_) => {}
        }
    }
    estilos
}

/// Herda os valores pelo `basedOn` (o estilo derivado vence), até 10 níveis.
fn resolver_estilo(estilos: &HashMap<String, EstiloBruto>, id: &str) -> EstiloResolvido {
    let mut resolvido = EstiloResolvido {
        nome: id.to_string(),
        ..EstiloResolvido::default()
    };
    let mut atual = Some(id.to_string());
    let mut primeiro = true;
    for _ in 0..10 {
        let Some(chave) = atual.take() else { break };
        let Some(estilo) = estilos.get(&chave) else {
            break;
        };
        if primeiro {
            if !estilo.nome.is_empty() {
                resolvido.nome = estilo.nome.clone();
            }
            primeiro = false;
        }
        if resolvido.negrito.is_none() {
            resolvido.negrito = estilo.negrito;
        }
        if resolvido.italico.is_none() {
            resolvido.italico = estilo.italico;
        }
        if resolvido.codigo.is_none() {
            resolvido.codigo = estilo
                .codigo
                .or_else(|| nome_estilo_codigo(&estilo.nome).then_some(true));
        }
        if resolvido.outline.is_none() {
            resolvido.outline = estilo.outline;
        }
        if resolvido.num.is_none() {
            resolvido.num = estilo.num.clone();
        }
        atual = estilo.base.clone();
    }
    resolvido
}

/// Numeração: `(numId, nível)` para "é lista ordenada".
type Numeracao = HashMap<(String, u8), bool>;

fn ler_numeracao(xml: &str) -> Numeracao {
    let mut niveis: HashMap<(String, u8), bool> = HashMap::new();
    let mut ligacao: HashMap<String, String> = HashMap::new();
    let mut abstrata: Option<String> = None;
    let mut nivel: Option<u8> = None;
    let mut num: Option<String> = None;
    for evento in eventos(xml) {
        match evento {
            Evento::Abre {
                nome, atributos, ..
            } => match nome {
                "w:abstractNum" => abstrata = valor(atributos, "w:abstractNumId"),
                "w:lvl" => {
                    nivel = valor(atributos, "w:ilvl").and_then(|v| v.parse::<u8>().ok());
                }
                "w:numFmt" => {
                    if let (Some(abs), Some(n), Some(formato)) =
                        (abstrata.as_ref(), nivel, valor(atributos, "w:val"))
                    {
                        niveis.insert((abs.clone(), n), formato != "bullet" && formato != "none");
                    }
                }
                "w:num" => num = valor(atributos, "w:numId"),
                "w:abstractNumId" => {
                    if let (Some(n), Some(abs)) = (num.as_ref(), valor(atributos, "w:val")) {
                        ligacao.insert(n.clone(), abs);
                    }
                }
                _ => {}
            },
            Evento::Fecha(nome) => match nome {
                "w:abstractNum" => {
                    abstrata = None;
                    nivel = None;
                }
                "w:lvl" => nivel = None,
                "w:num" => num = None,
                _ => {}
            },
            Evento::Texto(_) => {}
        }
    }
    let mut resultado = Numeracao::new();
    for (num_id, abs) in ligacao {
        for ((a, n), ordenada) in &niveis {
            if *a == abs {
                resultado.insert((num_id.clone(), *n), *ordenada);
            }
        }
    }
    resultado
}

/// Relações do documento: id para (destino, externo).
fn ler_relacoes(xml: &str) -> HashMap<String, (String, bool)> {
    let mut mapa = HashMap::new();
    for evento in eventos(xml) {
        if let Evento::Abre {
            nome: "Relationship",
            atributos,
            ..
        } = evento
        {
            if let (Some(id), Some(alvo)) = (valor(atributos, "Id"), valor(atributos, "Target")) {
                let externo = valor(atributos, "TargetMode").as_deref() == Some("External");
                mapa.insert(id, (alvo, externo));
            }
        }
    }
    mapa
}

// ---------------------------------------------------------------------------------------------
// Utilitários
// ---------------------------------------------------------------------------------------------

fn ler_bytes<R: Read + Seek>(
    zip: &mut zip::ZipArchive<R>,
    nome: &str,
    limite: u64,
) -> Option<Vec<u8>> {
    let arquivo = zip.by_name(nome).ok()?;
    let mut dados = Vec::new();
    arquivo.take(limite + 1).read_to_end(&mut dados).ok()?;
    if dados.len() as u64 > limite {
        return None;
    }
    Some(dados)
}

fn ler_texto<R: Read + Seek>(zip: &mut zip::ZipArchive<R>, nome: &str) -> Option<String> {
    let dados = ler_bytes(zip, nome, LIMITE_PARTE_XML)?;
    Some(String::from_utf8_lossy(&dados).into_owned())
}

const ALFABETO: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";

/// Codifica em base64 padrão, com preenchimento.
pub fn base64(bytes: &[u8]) -> String {
    let mut saida = String::with_capacity(bytes.len().div_ceil(3) * 4);
    for bloco in bytes.chunks(3) {
        let b0 = u32::from(bloco[0]);
        let b1 = u32::from(*bloco.get(1).unwrap_or(&0));
        let b2 = u32::from(*bloco.get(2).unwrap_or(&0));
        let n = (b0 << 16) | (b1 << 8) | b2;
        saida.push(ALFABETO[((n >> 18) & 63) as usize] as char);
        saida.push(ALFABETO[((n >> 12) & 63) as usize] as char);
        saida.push(if bloco.len() > 1 {
            ALFABETO[((n >> 6) & 63) as usize] as char
        } else {
            '='
        });
        saida.push(if bloco.len() > 2 {
            ALFABETO[(n & 63) as usize] as char
        } else {
            '='
        });
    }
    saida
}

fn tipo_mime_da_imagem(caminho: &str) -> Option<&'static str> {
    let extensao = caminho.rsplit('.').next()?.to_lowercase();
    match extensao.as_str() {
        "png" => Some("image/png"),
        "jpg" | "jpeg" => Some("image/jpeg"),
        "gif" => Some("image/gif"),
        "bmp" => Some("image/bmp"),
        "webp" => Some("image/webp"),
        _ => None,
    }
}

/// Caminho do arquivo dentro do zip a partir do destino de uma relação de `word/`.
fn caminho_da_parte(alvo: &str) -> String {
    match alvo.strip_prefix('/') {
        Some(resto) => resto.to_string(),
        None => {
            let mut partes: Vec<&str> = vec!["word"];
            for segmento in alvo.split('/') {
                match segmento {
                    "" | "." => {}
                    ".." => {
                        partes.pop();
                    }
                    outro => partes.push(outro),
                }
            }
            partes.join("/")
        }
    }
}

fn nivel_do_nome(nome: &str) -> Option<u8> {
    let n = nome.trim().to_lowercase();
    for prefixo in ["heading ", "título ", "titulo ", "ttulo "] {
        if let Some(resto) = n.strip_prefix(prefixo) {
            return resto
                .trim()
                .parse::<u8>()
                .ok()
                .filter(|v| (1..=9).contains(v))
                .map(|v| v.min(6));
        }
    }
    None
}

fn variante_do_nome(nome: &str) -> Option<&'static str> {
    let n = nome.trim().to_lowercase();
    // O id do estilo no Word costuma vir sem espaços ("Heading1", "IntenseQuote").
    let compacto: String = n.chars().filter(|c| !c.is_whitespace()).collect();
    match compacto.as_str() {
        "title" | "título" | "titulo" => Some("titulo"),
        "subtitle" | "subtítulo" | "subtitulo" => Some("subtitulo"),
        "quote" | "intensequote" | "citação" | "citacao" | "citaçãointensa" | "citacaointensa" => {
            Some("citacao")
        }
        _ => None,
    }
}

/// Nome do estilo sem espaços entre o texto e o número final: "Heading1" vira "heading 1".
fn nome_com_nivel(nome: &str) -> String {
    let n = nome.trim().to_string();
    let corte = n
        .char_indices()
        .rev()
        .take_while(|(_, c)| c.is_ascii_digit())
        .last()
        .map(|(i, _)| i);
    match corte {
        Some(i) if i > 0 && !n[..i].ends_with(' ') => format!("{} {}", &n[..i], &n[i..]),
        _ => n,
    }
}

// ---------------------------------------------------------------------------------------------
// Construção dos blocos
// ---------------------------------------------------------------------------------------------

#[derive(Default, Clone)]
struct PropriedadesTrecho {
    negrito: Option<bool>,
    italico: Option<bool>,
    codigo: Option<bool>,
    sublinhado: bool,
    tachado: bool,
    sobrescrito: bool,
    subscrito: bool,
}

#[derive(Default)]
struct ParagrafoEmConstrucao {
    estilo: Option<String>,
    num_id: Option<String>,
    nivel_lista: u8,
    alinhamento: Option<String>,
    outline: Option<u8>,
    trechos: Vec<Trecho>,
}

struct CelulaEmConstrucao {
    celula: CelulaDocx,
    vmerge: Option<bool>,
    coluna: u32,
}

#[derive(Default)]
struct LinhaEmConstrucao {
    cabecalho: bool,
    celulas: Vec<CelulaEmConstrucao>,
}

/// Elementos cujo conteúdo não entra no texto (alternativas duplicadas, caixas de texto e
/// históricos de alteração).
const IGNORADOS: &[&str] = &[
    "mc:Fallback",
    "w:txbxContent",
    "w:rPrChange",
    "w:pPrChange",
    "w:sectPrChange",
    "w:tblPrChange",
    "w:tcPrChange",
    "w:trPrChange",
    "w:tblGridChange",
    "w:numberingChange",
];

struct Construtor<'a> {
    estilos: HashMap<String, EstiloBruto>,
    numeracao: Numeracao,
    relacoes: HashMap<String, (String, bool)>,
    zip: zip::ZipArchive<Cursor<&'a [u8]>>,
    blocos: Vec<BlocoDocx>,
    // Imagens.
    bytes_imagens: usize,
    imagens_omitidas: usize,
    // Tabela.
    profundidade_tabela: u32,
    linhas: Vec<LinhaEmConstrucao>,
    linha: Option<LinhaEmConstrucao>,
    celula: Option<CelulaEmConstrucao>,
    // Parágrafo e trecho.
    par: Option<ParagrafoEmConstrucao>,
    em_ppr: bool,
    em_num: bool,
    em_run: bool,
    em_rpr: bool,
    em_texto: bool,
    props: PropriedadesTrecho,
    negrito_base: bool,
    italico_base: bool,
    codigo_base: bool,
    link: Option<String>,
    // Imagens em desenho: tamanho e descrição vistos antes do `a:blip`.
    largura_pendente: Option<u32>,
    altura_pendente: Option<u32>,
    descricao_pendente: Option<String>,
    // Ignorados.
    ignorando: Option<(&'static str, u32)>,
}

impl<'a> Construtor<'a> {
    fn estilo(&self, id: &str) -> EstiloResolvido {
        resolver_estilo(&self.estilos, id)
    }

    fn adicionar_trecho(&mut self, novo: Trecho) {
        let Some(par) = self.par.as_mut() else {
            return;
        };
        if novo.imagem.is_none() {
            if let Some(ultimo) = par.trechos.last_mut() {
                let mesmo = ultimo.imagem.is_none()
                    && ultimo.negrito == novo.negrito
                    && ultimo.italico == novo.italico
                    && ultimo.codigo == novo.codigo
                    && ultimo.sublinhado == novo.sublinhado
                    && ultimo.tachado == novo.tachado
                    && ultimo.sobrescrito == novo.sobrescrito
                    && ultimo.subscrito == novo.subscrito
                    && ultimo.link == novo.link;
                if mesmo {
                    ultimo.texto.push_str(&novo.texto);
                    return;
                }
            }
        }
        par.trechos.push(novo);
    }

    fn trecho_de_texto(&self, texto: String) -> Trecho {
        Trecho {
            texto,
            negrito: self.props.negrito.unwrap_or(self.negrito_base),
            italico: self.props.italico.unwrap_or(self.italico_base),
            codigo: self.props.codigo.unwrap_or(self.codigo_base),
            sublinhado: self.props.sublinhado,
            tachado: self.props.tachado,
            sobrescrito: self.props.sobrescrito,
            subscrito: self.props.subscrito,
            link: self.link.clone(),
            imagem: None,
        }
    }

    fn adicionar_texto(&mut self, texto: &str) {
        if texto.is_empty() || self.par.is_none() {
            return;
        }
        let trecho = self.trecho_de_texto(texto.to_string());
        self.adicionar_trecho(trecho);
    }

    /// Lê a imagem da relação e a acrescenta ao parágrafo; sem como mostrar, só conta.
    fn adicionar_imagem(&mut self, id_relacao: &str) {
        if self.par.is_none() {
            return;
        }
        let Some((alvo, externo)) = self.relacoes.get(id_relacao).cloned() else {
            self.imagens_omitidas += 1;
            return;
        };
        if externo {
            self.imagens_omitidas += 1;
            return;
        }
        let caminho = caminho_da_parte(&alvo);
        let Some(tipo) = tipo_mime_da_imagem(&caminho) else {
            self.imagens_omitidas += 1;
            return;
        };
        let Some(bytes) = ler_bytes(&mut self.zip, &caminho, LIMITE_IMAGEM) else {
            self.imagens_omitidas += 1;
            return;
        };
        if self.bytes_imagens + bytes.len() > LIMITE_TOTAL_IMAGENS {
            self.imagens_omitidas += 1;
            return;
        }
        self.bytes_imagens += bytes.len();
        let imagem = ImagemDocx {
            tipo_mime: tipo.to_string(),
            dados: base64(&bytes),
            largura: self.largura_pendente,
            altura: self.altura_pendente,
            descricao: self.descricao_pendente.clone().filter(|d| !d.is_empty()),
        };
        self.adicionar_trecho(Trecho {
            imagem: Some(imagem),
            ..Trecho::default()
        });
    }

    fn abrir(&mut self, nome: &str, atributos: &str, vazio: bool) {
        match nome {
            "w:tbl" => {
                self.profundidade_tabela += 1;
                if self.profundidade_tabela == 1 {
                    self.linhas.clear();
                }
            }
            "w:tr" if self.profundidade_tabela == 1 => {
                self.linha = Some(LinhaEmConstrucao::default());
            }
            "w:tblHeader" if self.profundidade_tabela == 1 => {
                if let Some(linha) = self.linha.as_mut() {
                    linha.cabecalho = ligado(atributos);
                }
            }
            "w:tc" if self.profundidade_tabela == 1 => {
                self.celula = Some(CelulaEmConstrucao {
                    celula: CelulaDocx {
                        paragrafos: Vec::new(),
                        colspan: 1,
                        rowspan: 1,
                        oculta: false,
                    },
                    vmerge: None,
                    coluna: 0,
                });
            }
            "w:gridSpan" if self.profundidade_tabela == 1 && !self.em_paragrafo() => {
                if let (Some(celula), Some(n)) = (
                    self.celula.as_mut(),
                    valor(atributos, "w:val").and_then(|v| v.parse::<u32>().ok()),
                ) {
                    celula.celula.colspan = n.clamp(1, 200);
                }
            }
            "w:vMerge" if self.profundidade_tabela == 1 && !self.em_paragrafo() => {
                if let Some(celula) = self.celula.as_mut() {
                    celula.vmerge = Some(valor(atributos, "w:val").as_deref() == Some("restart"));
                }
            }
            "w:p" if !vazio => {
                self.par = Some(ParagrafoEmConstrucao::default());
            }
            "w:pPr" if !vazio => self.em_ppr = true,
            "w:pStyle" if self.em_ppr => {
                if let Some(par) = self.par.as_mut() {
                    par.estilo = valor(atributos, "w:val");
                }
            }
            "w:jc" if self.em_ppr => {
                if let Some(par) = self.par.as_mut() {
                    par.alinhamento = match valor(atributos, "w:val").as_deref() {
                        Some("center") => Some("centro".to_string()),
                        Some("right" | "end") => Some("direita".to_string()),
                        Some("both" | "distribute") => Some("justificado".to_string()),
                        _ => None,
                    };
                }
            }
            "w:outlineLvl" if self.em_ppr => {
                if let Some(par) = self.par.as_mut() {
                    par.outline = valor(atributos, "w:val")
                        .and_then(|v| v.parse::<u8>().ok())
                        .filter(|n| *n < 9)
                        .map(|n| n + 1);
                }
            }
            "w:numPr" if self.em_ppr && !vazio => self.em_num = true,
            "w:numId" if self.em_num => {
                if let Some(par) = self.par.as_mut() {
                    par.num_id = valor(atributos, "w:val");
                }
            }
            "w:ilvl" if self.em_num => {
                if let Some(par) = self.par.as_mut() {
                    par.nivel_lista = valor(atributos, "w:val")
                        .and_then(|v| v.parse::<u8>().ok())
                        .unwrap_or(0)
                        .min(8);
                }
            }
            // O `rPr` dentro de `pPr` é a marca do parágrafo, não a formatação de um trecho.
            "w:rPr" if !vazio && !self.em_ppr => self.em_rpr = true,
            "w:r" if !vazio => {
                self.em_run = true;
                self.props = PropriedadesTrecho::default();
                let (negrito, italico, codigo) = self.base_do_estilo();
                self.negrito_base = negrito;
                self.italico_base = italico;
                self.codigo_base = codigo;
            }
            "w:b" if self.em_rpr => self.props.negrito = Some(ligado(atributos)),
            "w:i" if self.em_rpr => self.props.italico = Some(ligado(atributos)),
            "w:rFonts" if self.em_rpr && fonte_monoespacada(atributos) => {
                self.props.codigo = Some(true);
            }
            "w:u" if self.em_rpr => self.props.sublinhado = ligado(atributos),
            "w:strike" | "w:dstrike" if self.em_rpr => self.props.tachado = ligado(atributos),
            "w:vertAlign" if self.em_rpr => match valor(atributos, "w:val").as_deref() {
                Some("superscript") => self.props.sobrescrito = true,
                Some("subscript") => self.props.subscrito = true,
                _ => {}
            },
            "w:rStyle" if self.em_rpr => {
                if let Some(id) = valor(atributos, "w:val") {
                    let estilo = self.estilo(&id);
                    let compacto = estilo.nome.to_lowercase().replace(' ', "");
                    if estilo.negrito.is_some() || matches!(compacto.as_str(), "strong" | "forte") {
                        self.props.negrito = Some(estilo.negrito.unwrap_or(true));
                    }
                    if estilo.italico.is_some()
                        || matches!(compacto.as_str(), "emphasis" | "ênfase" | "enfase")
                    {
                        self.props.italico = Some(estilo.italico.unwrap_or(true));
                    }
                    if estilo.codigo == Some(true)
                        || nome_estilo_codigo(&estilo.nome)
                        || nome_estilo_codigo(&id)
                    {
                        self.props.codigo = Some(true);
                    }
                }
            }
            "w:hyperlink" if !vazio => {
                self.link = valor(atributos, "r:id")
                    .and_then(|id| self.relacoes.get(&id).cloned())
                    .and_then(|(alvo, externo)| externo.then_some(alvo));
            }
            "w:t" if !vazio && self.em_run => self.em_texto = true,
            "w:tab" if self.em_run && !self.em_ppr => self.adicionar_texto("\t"),
            "w:br" | "w:cr" if self.em_run => {
                let tipo = valor(atributos, "w:type");
                if !matches!(tipo.as_deref(), Some("page" | "column")) {
                    self.adicionar_texto("\n");
                }
            }
            "w:noBreakHyphen" if self.em_run => self.adicionar_texto("-"),
            "w:drawing" | "w:pict" if !vazio => {
                self.largura_pendente = None;
                self.altura_pendente = None;
                self.descricao_pendente = None;
            }
            "wp:extent" => {
                let px = |nome: &str| {
                    valor(atributos, nome)
                        .and_then(|v| v.parse::<u64>().ok())
                        .map(|emu| u32::try_from(emu / EMU_POR_PIXEL).unwrap_or(u32::MAX))
                };
                self.largura_pendente = px("cx");
                self.altura_pendente = px("cy");
            }
            "wp:docPr" => self.descricao_pendente = valor(atributos, "descr"),
            "a:blip" => {
                if let Some(id) = valor(atributos, "r:embed") {
                    self.adicionar_imagem(&id);
                }
            }
            "v:imagedata" => {
                if let Some(id) = valor(atributos, "r:id") {
                    self.adicionar_imagem(&id);
                }
            }
            _ => {}
        }
    }

    fn em_paragrafo(&self) -> bool {
        self.par.is_some()
    }

    /// Negrito, itálico e código herdados do estilo do parágrafo (títulos já saem em negrito pelo
    /// estilo da tela, então não marcam cada trecho).
    fn base_do_estilo(&self) -> (bool, bool, bool) {
        let Some(id) = self.par.as_ref().and_then(|p| p.estilo.as_deref()) else {
            return (false, false, false);
        };
        let estilo = self.estilo(id);
        let titulo = nivel_do_nome(&nome_com_nivel(&estilo.nome)).is_some()
            || estilo.outline.is_some()
            || variante_do_nome(&estilo.nome).is_some();
        let codigo = estilo.codigo.unwrap_or(false)
            || nome_estilo_codigo(&estilo.nome)
            || nome_estilo_codigo(id);
        (
            !titulo && estilo.negrito.unwrap_or(false),
            !titulo && estilo.italico.unwrap_or(false),
            !titulo && codigo,
        )
    }

    fn fechar(&mut self, nome: &str) {
        match nome {
            "w:tbl" => {
                self.profundidade_tabela = self.profundidade_tabela.saturating_sub(1);
                if self.profundidade_tabela == 0 {
                    self.concluir_tabela();
                }
            }
            "w:tr" if self.profundidade_tabela == 1 => {
                if let Some(linha) = self.linha.take() {
                    self.linhas.push(linha);
                }
            }
            "w:tc" if self.profundidade_tabela == 1 => {
                if let (Some(celula), Some(linha)) = (self.celula.take(), self.linha.as_mut()) {
                    linha.celulas.push(celula);
                }
            }
            "w:p" => self.concluir_paragrafo(),
            "w:pPr" => {
                self.em_ppr = false;
                self.em_num = false;
            }
            "w:numPr" => self.em_num = false,
            "w:rPr" => self.em_rpr = false,
            "w:r" => {
                self.em_run = false;
                self.em_rpr = false;
                self.em_texto = false;
            }
            "w:t" => self.em_texto = false,
            "w:hyperlink" => self.link = None,
            _ => {}
        }
    }

    fn concluir_paragrafo(&mut self) {
        let Some(par) = self.par.take() else {
            return;
        };
        self.em_texto = false;
        self.em_run = false;
        let estilo = par.estilo.as_deref().map(|id| self.estilo(id));
        let nome_estilo = estilo.as_ref().map(|e| e.nome.clone()).unwrap_or_default();
        let nome_normal = nome_com_nivel(&nome_estilo);

        let titulo = nivel_do_nome(&nome_normal)
            .or(par.outline)
            .or(estilo.as_ref().and_then(|e| e.outline))
            .map(|n| n.min(6));
        let variante = variante_do_nome(&nome_estilo).map(str::to_string);

        // Lista: numeração do parágrafo, depois a do estilo, depois os estilos clássicos.
        let mut lista = None;
        if titulo.is_none() && variante.is_none() {
            let num = par
                .num_id
                .clone()
                .map(|id| (id, par.nivel_lista))
                .or_else(|| estilo.as_ref().and_then(|e| e.num.clone()));
            if let Some((id, nivel)) = num {
                if id != "0" {
                    let ordenada = self.numeracao.get(&(id, nivel)).copied().unwrap_or(false);
                    lista = Some(ItemLista { ordenada, nivel });
                }
            } else {
                let minusculo = nome_normal.to_lowercase();
                if minusculo.starts_with("list bullet") || minusculo.starts_with("marcador") {
                    lista = Some(ItemLista {
                        ordenada: false,
                        nivel: 0,
                    });
                } else if minusculo.starts_with("list number") || minusculo.starts_with("numerada")
                {
                    lista = Some(ItemLista {
                        ordenada: true,
                        nivel: 0,
                    });
                }
            }
        }

        let vazio = par
            .trechos
            .iter()
            .all(|t| t.imagem.is_none() && t.texto.trim().is_empty());
        if vazio {
            return;
        }
        let paragrafo = ParagrafoDocx {
            trechos: par.trechos,
            titulo: if variante.is_some() { None } else { titulo },
            variante,
            lista,
            alinhamento: par.alinhamento,
        };
        if self.profundidade_tabela >= 1 {
            if let Some(celula) = self.celula.as_mut() {
                celula.celula.paragrafos.push(paragrafo);
                return;
            }
        }
        self.blocos.push(BlocoDocx::Paragrafo(paragrafo));
    }

    fn concluir_tabela(&mut self) {
        let mut linhas = std::mem::take(&mut self.linhas);
        // Coluna inicial de cada célula, contando as mesclagens horizontais.
        for linha in &mut linhas {
            let mut coluna = 0;
            for celula in &mut linha.celulas {
                celula.coluna = coluna;
                coluna += celula.celula.colspan;
            }
        }
        // Mesclagem vertical: a célula "restart" ganha o rowspan e as continuações somem.
        for i in 0..linhas.len() {
            for j in 0..linhas[i].celulas.len() {
                if linhas[i].celulas[j].vmerge != Some(true) {
                    continue;
                }
                let coluna = linhas[i].celulas[j].coluna;
                let mut extra = 0;
                for abaixo in linhas.iter_mut().skip(i + 1) {
                    let Some(continuacao) = abaixo
                        .celulas
                        .iter_mut()
                        .find(|c| c.coluna == coluna && c.vmerge == Some(false))
                    else {
                        break;
                    };
                    continuacao.celula.oculta = true;
                    extra += 1;
                }
                linhas[i].celulas[j].celula.rowspan = 1 + extra;
            }
        }
        if linhas.is_empty() {
            return;
        }
        let primeira_marcada = linhas[0].cabecalho;
        let primeira_em_negrito = {
            let mut achou = false;
            let mut todos = true;
            for celula in &linhas[0].celulas {
                for par in &celula.celula.paragrafos {
                    for trecho in &par.trechos {
                        if trecho.imagem.is_none() && !trecho.texto.trim().is_empty() {
                            achou = true;
                            todos &= trecho.negrito;
                        }
                    }
                }
            }
            achou && todos
        };
        let total = linhas.len();
        let linhas_finais: Vec<LinhaDocx> = linhas
            .into_iter()
            .enumerate()
            .map(|(indice, linha)| LinhaDocx {
                cabecalho: if indice == 0 {
                    primeira_marcada || (primeira_em_negrito && total > 1)
                } else {
                    linha.cabecalho
                },
                celulas: linha.celulas.into_iter().map(|c| c.celula).collect(),
            })
            .collect();
        self.blocos.push(BlocoDocx::Tabela {
            linhas: linhas_finais,
        });
    }

    fn processar(&mut self, xml: &str) {
        for evento in eventos(xml) {
            // Dentro de um elemento ignorado, só acompanha a profundidade dele.
            if let Some((ignorado, profundidade)) = self.ignorando {
                match evento {
                    Evento::Abre { nome, vazio, .. } if nome == ignorado && !vazio => {
                        self.ignorando = Some((ignorado, profundidade + 1));
                    }
                    Evento::Fecha(nome) if nome == ignorado => {
                        self.ignorando = if profundidade <= 1 {
                            None
                        } else {
                            Some((ignorado, profundidade - 1))
                        };
                    }
                    _ => {}
                }
                continue;
            }
            match evento {
                Evento::Abre {
                    nome,
                    atributos,
                    vazio,
                } => {
                    if let Some(ignorado) = IGNORADOS.iter().copied().find(|i| *i == nome) {
                        if !vazio {
                            self.ignorando = Some((ignorado, 1));
                        }
                        continue;
                    }
                    self.abrir(nome, atributos, vazio);
                    if vazio {
                        self.fechar(nome);
                    }
                }
                Evento::Fecha(nome) => self.fechar(nome),
                Evento::Texto(texto) => {
                    if self.em_texto {
                        let decodificado = decodificar_xml(texto);
                        self.adicionar_texto(&decodificado);
                    }
                }
            }
        }
    }
}

/// Lê um .docx para exibição. Erro "DOCX inválido" para um arquivo que não é um docx válido.
pub fn analisar_docx_exibicao(bytes: &[u8]) -> Result<DocumentoExibicao, String> {
    let mut zip =
        zip::ZipArchive::new(Cursor::new(bytes)).map_err(|_| DOCX_INVALIDO.to_string())?;
    let documento =
        ler_texto(&mut zip, "word/document.xml").ok_or_else(|| DOCX_INVALIDO.to_string())?;
    let estilos = ler_texto(&mut zip, "word/styles.xml")
        .map(|x| ler_estilos(&x))
        .unwrap_or_default();
    let numeracao = ler_texto(&mut zip, "word/numbering.xml")
        .map(|x| ler_numeracao(&x))
        .unwrap_or_default();
    let relacoes = ler_texto(&mut zip, "word/_rels/document.xml.rels")
        .map(|x| ler_relacoes(&x))
        .unwrap_or_default();

    let mut construtor = Construtor {
        estilos,
        numeracao,
        relacoes,
        zip,
        blocos: Vec::new(),
        bytes_imagens: 0,
        imagens_omitidas: 0,
        profundidade_tabela: 0,
        linhas: Vec::new(),
        linha: None,
        celula: None,
        par: None,
        em_ppr: false,
        em_num: false,
        em_run: false,
        em_rpr: false,
        em_texto: false,
        props: PropriedadesTrecho::default(),
        negrito_base: false,
        italico_base: false,
        codigo_base: false,
        link: None,
        largura_pendente: None,
        altura_pendente: None,
        descricao_pendente: None,
        ignorando: None,
    };
    construtor.processar(&documento);

    let mut avisos = Vec::new();
    if construtor.imagens_omitidas > 0 {
        avisos.push(if construtor.imagens_omitidas == 1 {
            "1 imagem do documento não pôde ser mostrada (formato não suportado ou grande demais)."
                .to_string()
        } else {
            format!(
                "{} imagens do documento não puderam ser mostradas (formato não suportado ou grandes demais).",
                construtor.imagens_omitidas
            )
        });
    }
    Ok(DocumentoExibicao {
        blocos: construtor.blocos,
        avisos,
    })
}

#[cfg(test)]
mod testes {
    use super::*;
    use std::io::Write;
    use zip::write::SimpleFileOptions;

    const NS: &str = r#"xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main" xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships" xmlns:wp="http://schemas.openxmlformats.org/drawingml/2006/wordprocessingDrawing" xmlns:a="http://schemas.openxmlformats.org/drawingml/2006/main" xmlns:mc="x""#;

    /// PNG de 1x1 pixel.
    const PNG: [u8; 70] = [
        0x89, 0x50, 0x4e, 0x47, 0x0d, 0x0a, 0x1a, 0x0a, 0x00, 0x00, 0x00, 0x0d, 0x49, 0x48, 0x44,
        0x52, 0x00, 0x00, 0x00, 0x01, 0x00, 0x00, 0x00, 0x01, 0x08, 0x06, 0x00, 0x00, 0x00, 0x1f,
        0x15, 0xc4, 0x89, 0x00, 0x00, 0x00, 0x0d, 0x49, 0x44, 0x41, 0x54, 0x78, 0x9c, 0x63, 0xf8,
        0xcf, 0xc0, 0xf0, 0x1f, 0x00, 0x05, 0x00, 0x01, 0xff, 0x89, 0x99, 0x3d, 0x1d, 0x00, 0x00,
        0x00, 0x00, 0x49, 0x45, 0x4e, 0x44, 0xae, 0x42, 0x60, 0x82,
    ];

    fn montar(partes: &[(&str, &[u8])]) -> Vec<u8> {
        let mut buf = Cursor::new(Vec::new());
        {
            let mut zip = zip::ZipWriter::new(&mut buf);
            for (nome, conteudo) in partes {
                zip.start_file(*nome, SimpleFileOptions::default()).unwrap();
                zip.write_all(conteudo).unwrap();
            }
            zip.finish().unwrap();
        }
        buf.into_inner()
    }

    fn corpo(xml: &str) -> String {
        format!(r#"<w:document {NS}><w:body>{xml}</w:body></w:document>"#)
    }

    fn so_documento(xml: &str) -> DocumentoExibicao {
        let doc = corpo(xml);
        analisar_docx_exibicao(&montar(&[("word/document.xml", doc.as_bytes())])).unwrap()
    }

    fn paragrafo(bloco: &BlocoDocx) -> &ParagrafoDocx {
        match bloco {
            BlocoDocx::Paragrafo(p) => p,
            outro => panic!("esperava parágrafo: {outro:?}"),
        }
    }

    #[test]
    fn negrito_italico_e_texto_comum_viram_trechos() {
        let doc = so_documento(
            r#"<w:p><w:r><w:t xml:space="preserve">Olá </w:t></w:r><w:r><w:rPr><w:b/></w:rPr><w:t>forte</w:t></w:r><w:r><w:rPr><w:i/><w:u w:val="single"/></w:rPr><w:t xml:space="preserve"> torto</w:t></w:r><w:r><w:rPr><w:b w:val="0"/></w:rPr><w:t>.</w:t></w:r></w:p>"#,
        );
        let p = paragrafo(&doc.blocos[0]);
        assert_eq!(p.trechos.len(), 4);
        assert_eq!(p.trechos[0].texto, "Olá ");
        assert!(!p.trechos[0].negrito);
        assert!(p.trechos[1].negrito);
        assert!(p.trechos[2].italico && p.trechos[2].sublinhado);
        assert!(!p.trechos[3].negrito);
    }

    #[test]
    fn titulos_vem_do_estilo_pelo_nome_e_pelo_id() {
        let estilos = format!(
            r#"<w:styles {NS}><w:style w:type="paragraph" w:styleId="Titulo1"><w:name w:val="heading 1"/><w:pPr><w:outlineLvl w:val="0"/></w:pPr><w:rPr><w:b/></w:rPr></w:style><w:style w:type="paragraph" w:styleId="Title"><w:name w:val="Title"/></w:style></w:styles>"#
        );
        let doc = corpo(
            r#"<w:p><w:pPr><w:pStyle w:val="Titulo1"/></w:pPr><w:r><w:t>Capítulo</w:t></w:r></w:p><w:p><w:pPr><w:pStyle w:val="Title"/></w:pPr><w:r><w:t>Nome</w:t></w:r></w:p><w:p><w:pPr><w:pStyle w:val="Heading2"/></w:pPr><w:r><w:t>Seção</w:t></w:r></w:p>"#,
        );
        let bytes = montar(&[
            ("word/document.xml", doc.as_bytes()),
            ("word/styles.xml", estilos.as_bytes()),
        ]);
        let resultado = analisar_docx_exibicao(&bytes).unwrap();
        let primeiro = paragrafo(&resultado.blocos[0]);
        assert_eq!(primeiro.titulo, Some(1));
        // O negrito do estilo de título não marca cada trecho.
        assert!(!primeiro.trechos[0].negrito);
        assert_eq!(
            paragrafo(&resultado.blocos[1]).variante.as_deref(),
            Some("titulo")
        );
        // Sem styles.xml para o id "Heading2", o próprio id vale como nome.
        assert_eq!(paragrafo(&resultado.blocos[2]).titulo, Some(2));
    }

    #[test]
    fn listas_distinguem_marcadores_de_numeracao_e_niveis() {
        let numeracao = format!(
            r#"<w:numbering {NS}><w:abstractNum w:abstractNumId="0"><w:lvl w:ilvl="0"><w:numFmt w:val="bullet"/></w:lvl></w:abstractNum><w:abstractNum w:abstractNumId="1"><w:lvl w:ilvl="0"><w:numFmt w:val="decimal"/></w:lvl><w:lvl w:ilvl="1"><w:numFmt w:val="lowerLetter"/></w:lvl></w:abstractNum><w:num w:numId="1"><w:abstractNumId w:val="0"/></w:num><w:num w:numId="2"><w:abstractNumId w:val="1"/></w:num></w:numbering>"#
        );
        let doc = corpo(
            r#"<w:p><w:pPr><w:numPr><w:ilvl w:val="0"/><w:numId w:val="1"/></w:numPr></w:pPr><w:r><w:t>Ponto</w:t></w:r></w:p><w:p><w:pPr><w:numPr><w:ilvl w:val="0"/><w:numId w:val="2"/></w:numPr></w:pPr><w:r><w:t>Passo um</w:t></w:r></w:p><w:p><w:pPr><w:numPr><w:ilvl w:val="1"/><w:numId w:val="2"/></w:numPr></w:pPr><w:r><w:t>Sub</w:t></w:r></w:p><w:p><w:pPr><w:numPr><w:ilvl w:val="0"/><w:numId w:val="0"/></w:numPr></w:pPr><w:r><w:t>Fora</w:t></w:r></w:p>"#,
        );
        let bytes = montar(&[
            ("word/document.xml", doc.as_bytes()),
            ("word/numbering.xml", numeracao.as_bytes()),
        ]);
        let r = analisar_docx_exibicao(&bytes).unwrap();
        assert_eq!(
            paragrafo(&r.blocos[0]).lista,
            Some(ItemLista {
                ordenada: false,
                nivel: 0
            })
        );
        assert_eq!(
            paragrafo(&r.blocos[1]).lista,
            Some(ItemLista {
                ordenada: true,
                nivel: 0
            })
        );
        assert_eq!(paragrafo(&r.blocos[2]).lista.as_ref().unwrap().nivel, 1);
        assert_eq!(paragrafo(&r.blocos[3]).lista, None);
    }

    #[test]
    fn tabela_vira_tabela_com_mesclagens_e_cabecalho() {
        let doc = so_documento(
            r#"<w:tbl><w:tr><w:tc><w:p><w:r><w:rPr><w:b/></w:rPr><w:t>Nome</w:t></w:r></w:p></w:tc><w:tc><w:tcPr><w:gridSpan w:val="2"/></w:tcPr><w:p><w:r><w:rPr><w:b/></w:rPr><w:t>Dados</w:t></w:r></w:p></w:tc></w:tr><w:tr><w:tc><w:tcPr><w:vMerge w:val="restart"/></w:tcPr><w:p><w:r><w:t>Ana</w:t></w:r></w:p></w:tc><w:tc><w:p><w:r><w:t>10</w:t></w:r></w:p></w:tc><w:tc><w:p><w:r><w:t>20</w:t></w:r></w:p></w:tc></w:tr><w:tr><w:tc><w:tcPr><w:vMerge/></w:tcPr><w:p/></w:tc><w:tc><w:p><w:r><w:t>30</w:t></w:r></w:p></w:tc><w:tc><w:p><w:r><w:t>40</w:t></w:r></w:p></w:tc></w:tr></w:tbl><w:p><w:r><w:t>Depois</w:t></w:r></w:p>"#,
        );
        assert_eq!(doc.blocos.len(), 2);
        let BlocoDocx::Tabela { linhas } = &doc.blocos[0] else {
            panic!("esperava tabela");
        };
        assert_eq!(linhas.len(), 3);
        assert!(linhas[0].cabecalho);
        assert!(!linhas[1].cabecalho);
        assert_eq!(linhas[0].celulas[1].colspan, 2);
        assert_eq!(linhas[1].celulas[0].rowspan, 2);
        assert!(linhas[2].celulas[0].oculta);
        assert_eq!(linhas[1].celulas[1].paragrafos[0].trechos[0].texto, "10");
        // O parágrafo depois da tabela não entra na última célula.
        assert_eq!(paragrafo(&doc.blocos[1]).trechos[0].texto, "Depois");
    }

    #[test]
    fn tabela_aninhada_nao_quebra_a_celula_externa() {
        let doc = so_documento(
            r#"<w:tbl><w:tr><w:tc><w:p><w:r><w:t>Fora</w:t></w:r></w:p><w:tbl><w:tr><w:tc><w:p><w:r><w:t>Dentro</w:t></w:r></w:p></w:tc></w:tr></w:tbl></w:tc></w:tr></w:tbl>"#,
        );
        let BlocoDocx::Tabela { linhas } = &doc.blocos[0] else {
            panic!("esperava tabela");
        };
        assert_eq!(linhas.len(), 1);
        assert_eq!(linhas[0].celulas.len(), 1);
        assert_eq!(linhas[0].celulas[0].paragrafos.len(), 2);
    }

    #[test]
    fn hyperlink_externo_guarda_o_destino_e_o_interno_so_o_texto() {
        let rels = r#"<Relationships xmlns="x"><Relationship Id="rId5" Type="hyperlink" Target="https://exemplo.com/a?b=1&amp;c=2" TargetMode="External"/></Relationships>"#;
        let doc = corpo(
            r#"<w:p><w:hyperlink r:id="rId5"><w:r><w:t>site</w:t></w:r></w:hyperlink><w:hyperlink w:anchor="marca"><w:r><w:t> interno</w:t></w:r></w:hyperlink></w:p>"#,
        );
        let bytes = montar(&[
            ("word/document.xml", doc.as_bytes()),
            ("word/_rels/document.xml.rels", rels.as_bytes()),
        ]);
        let r = analisar_docx_exibicao(&bytes).unwrap();
        let p = paragrafo(&r.blocos[0]);
        assert_eq!(
            p.trechos[0].link.as_deref(),
            Some("https://exemplo.com/a?b=1&c=2")
        );
        assert_eq!(p.trechos[1].link, None);
    }

    #[test]
    fn imagem_embutida_vira_base64_com_tamanho() {
        let rels = r#"<Relationships xmlns="x"><Relationship Id="rId9" Type="image" Target="media/figura.png"/><Relationship Id="rId10" Type="image" Target="media/desenho.emf"/></Relationships>"#;
        let doc = corpo(
            r#"<w:p><w:r><w:drawing><wp:inline><wp:extent cx="952500" cy="476250"/><wp:docPr id="1" name="Figura 1" descr="Um pixel"/><a:graphic><a:graphicData><a:pic><a:blipFill><a:blip r:embed="rId9"/></a:blipFill></a:pic></a:graphicData></a:graphic></wp:inline></w:drawing></w:r></w:p><w:p><w:r><w:drawing><a:blip r:embed="rId10"/></w:drawing></w:r></w:p>"#,
        );
        let bytes = montar(&[
            ("word/document.xml", doc.as_bytes()),
            ("word/_rels/document.xml.rels", rels.as_bytes()),
            ("word/media/figura.png", &PNG),
            ("word/media/desenho.emf", b"emf"),
        ]);
        let r = analisar_docx_exibicao(&bytes).unwrap();
        assert_eq!(r.blocos.len(), 1);
        let imagem = paragrafo(&r.blocos[0]).trechos[0].imagem.as_ref().unwrap();
        assert_eq!(imagem.tipo_mime, "image/png");
        assert_eq!(imagem.largura, Some(100));
        assert_eq!(imagem.altura, Some(50));
        assert_eq!(imagem.descricao.as_deref(), Some("Um pixel"));
        assert_eq!(imagem.dados, base64(&PNG));
        assert_eq!(r.avisos.len(), 1);
        assert!(r.avisos[0].contains("1 imagem"));
    }

    #[test]
    fn caixa_de_texto_e_alternativa_duplicada_nao_entram() {
        let doc = so_documento(
            r#"<w:p><w:r><w:t>Antes</w:t></w:r><mc:AlternateContent><mc:Choice><w:r><w:drawing><wps:txbx><w:txbxContent><w:p><w:r><w:t>Caixa</w:t></w:r></w:p></w:txbxContent></wps:txbx></w:drawing></w:r></mc:Choice><mc:Fallback><w:r><w:t>Duplicado</w:t></w:r></mc:Fallback></mc:AlternateContent><w:r><w:t> depois</w:t></w:r></w:p>"#,
        );
        assert_eq!(doc.blocos.len(), 1);
        let p = paragrafo(&doc.blocos[0]);
        let texto: String = p.trechos.iter().map(|t| t.texto.as_str()).collect();
        assert_eq!(texto, "Antes depois");
    }

    #[test]
    fn marca_do_paragrafo_e_historico_de_alteracao_nao_viram_formatacao() {
        let doc = so_documento(
            r#"<w:p><w:pPr><w:rPr><w:b/></w:rPr></w:pPr><w:r><w:rPr><w:rPrChange w:id="1"><w:rPr><w:b/></w:rPr></w:rPrChange></w:rPr><w:t>Normal</w:t></w:r></w:p>"#,
        );
        let p = paragrafo(&doc.blocos[0]);
        assert!(!p.trechos[0].negrito);
    }

    #[test]
    fn tabulacao_quebra_e_alinhamento() {
        let doc = so_documento(
            r#"<w:p><w:pPr><w:jc w:val="center"/></w:pPr><w:r><w:t>a</w:t><w:tab/><w:t>b</w:t><w:br/><w:t>c</w:t><w:br w:type="page"/></w:r></w:p><w:p/><w:p><w:r><w:t>   </w:t></w:r></w:p>"#,
        );
        assert_eq!(doc.blocos.len(), 1);
        let p = paragrafo(&doc.blocos[0]);
        assert_eq!(p.trechos[0].texto, "a\tb\nc");
        assert_eq!(p.alinhamento.as_deref(), Some("centro"));
    }

    #[test]
    fn estilo_de_caractere_forte_e_estilo_do_paragrafo_em_italico() {
        let estilos = format!(
            r#"<w:styles {NS}><w:style w:styleId="Forte"><w:name w:val="Strong"/></w:style><w:style w:styleId="Corpo"><w:name w:val="Normal"/><w:rPr><w:i/></w:rPr></w:style></w:styles>"#
        );
        let doc = corpo(
            r#"<w:p><w:pPr><w:pStyle w:val="Corpo"/></w:pPr><w:r><w:t>a</w:t></w:r><w:r><w:rPr><w:rStyle w:val="Forte"/></w:rPr><w:t>b</w:t></w:r></w:p>"#,
        );
        let bytes = montar(&[
            ("word/document.xml", doc.as_bytes()),
            ("word/styles.xml", estilos.as_bytes()),
        ]);
        let r = analisar_docx_exibicao(&bytes).unwrap();
        let p = paragrafo(&r.blocos[0]);
        assert!(p.trechos[0].italico && !p.trechos[0].negrito);
        assert!(p.trechos[1].italico && p.trechos[1].negrito);
    }

    #[test]
    fn fonte_monoespacada_e_estilo_de_codigo_viram_trecho_de_codigo() {
        let doc = so_documento(
            r#"<w:p><w:r><w:t>texto </w:t></w:r><w:r><w:rPr><w:rFonts w:ascii="Consolas"/></w:rPr><w:t>fn()</w:t></w:r><w:r><w:rPr><w:rStyle w:val="Code"/></w:rPr><w:t> x</w:t></w:r></w:p>"#,
        );
        let p = paragrafo(&doc.blocos[0]);
        assert_eq!(p.trechos.len(), 2);
        assert!(!p.trechos[0].codigo);
        assert!(p.trechos[1].codigo);
        assert_eq!(p.trechos[1].texto, "fn() x");
    }

    #[test]
    fn serializa_sem_campos_vazios() {
        let doc = so_documento(r#"<w:p><w:r><w:t>x</w:t></w:r></w:p>"#);
        let json = serde_json::to_string(&doc).unwrap();
        assert_eq!(
            json,
            r#"{"blocos":[{"tipo":"paragrafo","trechos":[{"texto":"x"}]}],"avisos":[]}"#
        );
    }

    #[test]
    fn rejeita_arquivo_que_nao_e_docx() {
        assert_eq!(
            analisar_docx_exibicao(&[1, 2, 3]).unwrap_err(),
            "DOCX inválido"
        );
        let sem_documento = montar(&[("outro.xml", b"<x/>")]);
        assert_eq!(
            analisar_docx_exibicao(&sem_documento).unwrap_err(),
            "DOCX inválido"
        );
    }

    #[test]
    fn base64_confere_com_os_vetores_padrao() {
        assert_eq!(base64(b""), "");
        assert_eq!(base64(b"f"), "Zg==");
        assert_eq!(base64(b"fo"), "Zm8=");
        assert_eq!(base64(b"foo"), "Zm9v");
        assert_eq!(base64(b"foobar"), "Zm9vYmFy");
    }
}
