//! Leitor de .xlsx (porte de xlsx-reader.ts): um zip com partes XML, lidas com expressões regulares.

use std::collections::{BTreeMap, HashMap};
use std::io::{Cursor, Read};
use std::sync::OnceLock;

use regex::Regex;
use serde::{Deserialize, Serialize};

use crate::tabular::indice_da_coluna;
use crate::xml::{atributo, decodificar_xml};

/// Uma aba da planilha. `linhas[0]` é a linha 1 da aba.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Aba {
    pub nome: String,
    pub linhas: Vec<Vec<String>>,
}

/// Mensagem de erro para um arquivo que não é um xlsx válido.
const XLSX_INVALIDO: &str = "XLSX inválido";

/// Limites do Excel (linhas e colunas). Uma referência além deles só aparece em arquivo
/// corrompido ou malicioso e faria a leitura alocar memória sem fim, então a célula é ignorada.
/// O plugin não tem esse limite; para arquivos válidos o resultado é o mesmo.
const MAX_LINHA: u64 = 1_048_576;
const MAX_COLUNA: usize = 1_048_576;

fn regex_t() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    RE.get_or_init(|| Regex::new(r"(?s)<t(?:\s[^>]*?)?(?:/>|>(.*?)</t>)").expect("regex de t"))
}

fn regex_rph() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    RE.get_or_init(|| Regex::new(r"(?s)<rPh\b.*?</rPh>").expect("regex de rPh"))
}

fn regex_si() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    RE.get_or_init(|| Regex::new(r"(?s)<si(?:\s[^>]*?)?(?:/>|>(.*?)</si>)").expect("regex de si"))
}

fn regex_is() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    RE.get_or_init(|| Regex::new(r"(?s)<is\b[^>]*>(.*?)</is>").expect("regex de is"))
}

fn regex_v() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    RE.get_or_init(|| Regex::new(r"(?s)<v\b[^>]*>(.*?)</v>").expect("regex de v"))
}

fn regex_celula() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    RE.get_or_init(|| Regex::new(r"(?s)<c\b([^>]*?)(?:/>|>(.*?)</c>)").expect("regex de celula"))
}

fn regex_referencia() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    RE.get_or_init(|| Regex::new(r"^([A-Za-z]+)([0-9]+)$").expect("regex de referencia"))
}

fn regex_relationship() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    RE.get_or_init(|| Regex::new(r"<Relationship\b[^>]*>").expect("regex de relationship"))
}

fn regex_sheet() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    RE.get_or_init(|| Regex::new(r"<sheet\b[^>]*>").expect("regex de sheet"))
}

/// Texto de todos os elementos <t> dentro de um trecho de XML (decodificado).
fn textos_t(xml: &str) -> String {
    let mut texto = String::new();
    for c in regex_t().captures_iter(xml) {
        texto.push_str(&decodificar_xml(c.get(1).map_or("", |m| m.as_str())));
    }
    texto
}

/// Remove os blocos de guia fonética (<rPh>), para ficar só o texto base.
fn sem_rph(xml: &str) -> String {
    regex_rph().replace_all(xml, "").into_owned()
}

/// `parseInt(texto, 10)` do JavaScript: ignora espaços no início, aceita sinal e lê os dígitos
/// do começo. `None` quando não há número (NaN).
fn parse_int_js(texto: &str) -> Option<i64> {
    let t = texto.trim_start_matches(|c: char| c.is_whitespace() || c == '\u{feff}');
    let (negativo, resto) = match t.chars().next() {
        Some('-') => (true, &t[1..]),
        Some('+') => (false, &t[1..]),
        _ => (false, t),
    };
    let digitos: String = resto.chars().take_while(|c| c.is_ascii_digit()).collect();
    if digitos.is_empty() {
        return None;
    }
    // Número grande demais para i64 nunca é um índice válido; satura.
    let valor = digitos.parse::<i64>().unwrap_or(i64::MAX);
    Some(if negativo { -valor } else { valor })
}

fn ler_shared_strings(xml: Option<&str>) -> Vec<String> {
    let Some(xml) = xml else {
        return Vec::new();
    };
    regex_si()
        .captures_iter(xml)
        .map(|c| textos_t(&sem_rph(c.get(1).map_or("", |m| m.as_str()))))
        .collect()
}

fn valor_celula(tipo: Option<&str>, corpo: &str, shared_strings: &[String]) -> String {
    if tipo == Some("inlineStr") {
        return regex_is()
            .captures(corpo)
            .map(|c| textos_t(&sem_rph(&c[1])))
            .unwrap_or_default();
    }
    let v = regex_v()
        .captures(corpo)
        .map(|c| decodificar_xml(&c[1]))
        .unwrap_or_default();
    if tipo == Some("s") {
        return parse_int_js(&v)
            .and_then(|i| usize::try_from(i).ok())
            .and_then(|i| shared_strings.get(i))
            .cloned()
            .unwrap_or_default();
    }
    if tipo == Some("b") {
        return match v.as_str() {
            "1" => "TRUE".to_string(),
            "0" => "FALSE".to_string(),
            _ => v,
        };
    }
    v
}

/// Transforma o XML de uma planilha em linhas. Buracos dentro da linha viram "" e linhas vazias viram [].
fn ler_linhas(xml: &str, shared_strings: &[String]) -> Vec<Vec<String>> {
    let mut grade: HashMap<u64, BTreeMap<usize, String>> = HashMap::new();
    for m in regex_celula().captures_iter(xml) {
        let atributos = m.get(1).map_or("", |g| g.as_str());
        let tag = format!("<c{atributos}>");
        let Some(referencia) = atributo(&tag, "r") else {
            continue;
        };
        let Some(pos) = regex_referencia().captures(&referencia) else {
            continue;
        };
        let Some(coluna) = indice_da_coluna(&pos[1]) else {
            continue;
        };
        let Ok(linha) = pos[2].parse::<u64>() else {
            continue;
        };
        if !(1..=MAX_LINHA).contains(&linha) || coluna >= MAX_COLUNA {
            continue;
        }
        let valor = valor_celula(
            atributo(&tag, "t").as_deref(),
            m.get(2).map_or("", |g| g.as_str()),
            shared_strings,
        );
        let celulas = grade.entry(linha).or_default();
        // Célula vazia (sem valor) não define a largura da linha: só valores diferentes de "" contam.
        if !valor.is_empty() {
            celulas.insert(coluna, valor);
        }
    }

    let ultima = grade.keys().copied().max().unwrap_or(0);
    let mut linhas: Vec<Vec<String>> = Vec::new();
    for n in 1..=ultima {
        let celulas = match grade.get(&n) {
            Some(c) if !c.is_empty() => c,
            _ => {
                linhas.push(Vec::new());
                continue;
            }
        };
        let max_coluna = celulas.keys().copied().max().unwrap_or(0);
        let linha: Vec<String> = (0..=max_coluna)
            .map(|c| celulas.get(&c).cloned().unwrap_or_default())
            .collect();
        linhas.push(linha);
    }
    linhas
}

/// Lê o arquivo `nome` do zip como texto UTF-8; `None` se não existir ou não puder ser lido.
fn ler_arquivo<R: Read + std::io::Seek>(
    zip: &mut zip::ZipArchive<R>,
    nome: &str,
) -> Option<String> {
    let mut arquivo = zip.by_name(nome).ok()?;
    let mut dados = Vec::new();
    arquivo.read_to_end(&mut dados).ok()?;
    Some(String::from_utf8_lossy(&dados).into_owned())
}

/// Lê todas as abas de um .xlsx, na ordem do workbook.
/// Erro "XLSX inválido" para um arquivo que não é um zip/workbook válido.
pub fn analisar_xlsx(bytes: &[u8]) -> Result<Vec<Aba>, String> {
    let mut zip =
        zip::ZipArchive::new(Cursor::new(bytes)).map_err(|_| XLSX_INVALIDO.to_string())?;
    let workbook_xml =
        ler_arquivo(&mut zip, "xl/workbook.xml").ok_or_else(|| XLSX_INVALIDO.to_string())?;

    let shared_strings =
        ler_shared_strings(ler_arquivo(&mut zip, "xl/sharedStrings.xml").as_deref());

    let rels_xml = ler_arquivo(&mut zip, "xl/_rels/workbook.xml.rels").unwrap_or_default();
    let mut alvos: HashMap<String, String> = HashMap::new();
    for m in regex_relationship().find_iter(&rels_xml) {
        if let (Some(id), Some(target)) =
            (atributo(m.as_str(), "Id"), atributo(m.as_str(), "Target"))
        {
            alvos.insert(id, target);
        }
    }

    let mut abas = Vec::new();
    for m in regex_sheet().find_iter(&workbook_xml) {
        let tag = m.as_str();
        let nome = decodificar_xml(&atributo(tag, "name").unwrap_or_default());
        let alvo = alvos.get(&atributo(tag, "r:id").unwrap_or_default());
        let caminho = alvo.map(|a| match a.strip_prefix('/') {
            Some(resto) => resto.to_string(),
            None => format!("xl/{a}"),
        });
        let conteudo = caminho
            .filter(|c| !c.is_empty())
            .and_then(|c| ler_arquivo(&mut zip, &c));
        let linhas = match conteudo {
            Some(xml) => ler_linhas(&xml, &shared_strings),
            None => Vec::new(),
        };
        abas.push(Aba { nome, linhas });
    }
    Ok(abas)
}

// ---------------------------------------------------------------------------------------------
// Leitura para exibição: valores formatados como o Excel mostra (datas, percentuais, moeda e
// casas decimais), com a lista de células numéricas para a tela alinhar à direita. O leitor
// acima (porte do plugin, usado na busca) continua devolvendo o valor cru.
// ---------------------------------------------------------------------------------------------

/// Aba pronta para a tela.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct AbaExibicao {
    pub nome: String,
    /// Textos já formatados; `linhas[0]` é a linha 1 da aba.
    pub linhas: Vec<Vec<String>>,
    /// Por linha, as colunas (a partir de 0) cujo valor é número, data ou hora.
    pub numericas: Vec<Vec<usize>>,
    /// Linhas fixas no topo da aba (painel congelado), 0 se não houver.
    pub linhas_congeladas: u32,
}

fn regex_num_fmt() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    RE.get_or_init(|| Regex::new(r"<numFmt\b[^>]*>").expect("regex de numFmt"))
}

fn regex_cell_xfs() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    RE.get_or_init(|| Regex::new(r"(?s)<cellXfs\b.*?</cellXfs>").expect("regex de cellXfs"))
}

fn regex_xf() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    RE.get_or_init(|| Regex::new(r"<xf\b[^>]*>").expect("regex de xf"))
}

fn regex_pane() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    RE.get_or_init(|| Regex::new(r"<pane\b[^>]*>").expect("regex de pane"))
}

/// Formatos de número da planilha: o código de cada estilo (`s` da célula).
struct Formatos {
    codigos: HashMap<u32, String>,
    /// `numFmtId` de cada estilo de célula, na ordem de `cellXfs`.
    estilos: Vec<u32>,
}

fn ler_formatos(xml: Option<&str>) -> Formatos {
    let mut formatos = Formatos {
        codigos: HashMap::new(),
        estilos: Vec::new(),
    };
    let Some(xml) = xml else {
        return formatos;
    };
    for m in regex_num_fmt().find_iter(xml) {
        let tag = m.as_str();
        if let (Some(id), Some(codigo)) = (atributo(tag, "numFmtId"), atributo(tag, "formatCode")) {
            if let Ok(id) = id.parse::<u32>() {
                formatos.codigos.insert(id, decodificar_xml(&codigo));
            }
        }
    }
    if let Some(bloco) = regex_cell_xfs().find(xml) {
        for m in regex_xf().find_iter(bloco.as_str()) {
            let id = atributo(m.as_str(), "numFmtId")
                .and_then(|v| v.parse::<u32>().ok())
                .unwrap_or(0);
            formatos.estilos.push(id);
        }
    }
    formatos
}

/// Código dos formatos embutidos do Excel, com datas no padrão brasileiro.
fn codigo_embutido(id: u32) -> Option<&'static str> {
    Some(match id {
        1 => "0",
        2 => "0.00",
        3 | 37 | 38 => "#,##0",
        4 | 39 | 40 => "#,##0.00",
        9 => "0%",
        10 => "0.00%",
        14 => "dd/mm/yyyy",
        15 => "dd/mmm/yy",
        16 => "dd/mmm",
        17 => "mmm/yy",
        18 => "h:mm AM/PM",
        19 => "h:mm:ss AM/PM",
        20 => "h:mm",
        21 => "h:mm:ss",
        22 => "dd/mm/yyyy h:mm",
        45 | 47 => "mm:ss",
        46 => "[h]:mm:ss",
        _ => return None,
    })
}

impl Formatos {
    /// Código de formato do estilo, ou `None` para o formato Geral.
    fn codigo_do_estilo(&self, estilo: usize) -> Option<String> {
        let id = *self.estilos.get(estilo)?;
        if id == 0 {
            return None;
        }
        self.codigos
            .get(&id)
            .cloned()
            .or_else(|| codigo_embutido(id).map(str::to_string))
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
enum Simbolo {
    Literal(String),
    /// Letra de data ou hora (minúscula) repetida `n` vezes.
    Letras(char, usize),
    /// Conteúdo de `[...]` de tempo decorrido (`h`, `mm`, `ss`).
    Colchete(String),
    Ampm,
    /// `0`, `#`, `?`, `,` ou `.` da máscara de número.
    Numero(char),
}

/// Divide o código nas seções separadas por `;` (fora de aspas e colchetes).
fn secoes(codigo: &str) -> Vec<String> {
    let mut partes = vec![String::new()];
    let mut aspas = false;
    let mut colchete = false;
    let mut escapado = false;
    for c in codigo.chars() {
        let atual = partes.last_mut().expect("sempre há uma seção");
        if escapado {
            atual.push(c);
            escapado = false;
            continue;
        }
        match c {
            '\\' if !aspas => {
                atual.push(c);
                escapado = true;
            }
            '"' => {
                aspas = !aspas;
                atual.push(c);
            }
            '[' if !aspas => {
                colchete = true;
                atual.push(c);
            }
            ']' if !aspas => {
                colchete = false;
                atual.push(c);
            }
            ';' if !aspas && !colchete => partes.push(String::new()),
            _ => atual.push(c),
        }
    }
    partes
}

fn simbolos(secao: &str) -> Vec<Simbolo> {
    let chars: Vec<char> = secao.chars().collect();
    let mut saida: Vec<Simbolo> = Vec::new();
    let mut i = 0;
    while i < chars.len() {
        let c = chars[i];
        match c {
            '"' => {
                let mut texto = String::new();
                i += 1;
                while i < chars.len() && chars[i] != '"' {
                    texto.push(chars[i]);
                    i += 1;
                }
                saida.push(Simbolo::Literal(texto));
            }
            '\\' => {
                if let Some(proximo) = chars.get(i + 1) {
                    saida.push(Simbolo::Literal(proximo.to_string()));
                }
                i += 1;
            }
            '_' => {
                saida.push(Simbolo::Literal(" ".to_string()));
                i += 1;
            }
            '*' => i += 1,
            '[' => {
                let mut conteudo = String::new();
                i += 1;
                while i < chars.len() && chars[i] != ']' {
                    conteudo.push(chars[i]);
                    i += 1;
                }
                if let Some(moeda) = conteudo.strip_prefix('$') {
                    let simbolo = moeda.split('-').next().unwrap_or("");
                    if !simbolo.is_empty() {
                        saida.push(Simbolo::Literal(simbolo.to_string()));
                    }
                } else if matches!(
                    conteudo.to_lowercase().as_str(),
                    "h" | "hh" | "m" | "mm" | "s" | "ss"
                ) {
                    saida.push(Simbolo::Colchete(conteudo.to_lowercase()));
                }
            }
            'y' | 'Y' | 'm' | 'M' | 'd' | 'D' | 'h' | 'H' | 's' | 'S' => {
                let letra = c.to_ascii_lowercase();
                let mut n = 0;
                while i < chars.len() && chars[i].to_ascii_lowercase() == letra {
                    n += 1;
                    i += 1;
                }
                saida.push(Simbolo::Letras(letra, n));
                continue;
            }
            'a' | 'A' => {
                let resto: String = chars[i..].iter().take(5).collect::<String>().to_lowercase();
                if resto == "am/pm" {
                    saida.push(Simbolo::Ampm);
                    i += 5;
                    continue;
                }
                if resto.starts_with("a/p") {
                    saida.push(Simbolo::Ampm);
                    i += 3;
                    continue;
                }
                saida.push(Simbolo::Literal(c.to_string()));
            }
            '0' | '#' | '?' | ',' | '.' => saida.push(Simbolo::Numero(c)),
            _ => saida.push(Simbolo::Literal(c.to_string())),
        }
        i += 1;
    }
    saida
}

fn eh_formato_de_data(simbolos: &[Simbolo]) -> bool {
    simbolos.iter().any(|s| match s {
        Simbolo::Letras(c, _) => matches!(c, 'y' | 'm' | 'd' | 'h' | 's'),
        Simbolo::Colchete(_) | Simbolo::Ampm => true,
        _ => false,
    })
}

const MESES_CURTOS: [&str; 12] = [
    "jan", "fev", "mar", "abr", "mai", "jun", "jul", "ago", "set", "out", "nov", "dez",
];
const MESES_LONGOS: [&str; 12] = [
    "janeiro",
    "fevereiro",
    "março",
    "abril",
    "maio",
    "junho",
    "julho",
    "agosto",
    "setembro",
    "outubro",
    "novembro",
    "dezembro",
];
const DIAS_CURTOS: [&str; 7] = ["seg", "ter", "qua", "qui", "sex", "sáb", "dom"];
const DIAS_LONGOS: [&str; 7] = [
    "segunda-feira",
    "terça-feira",
    "quarta-feira",
    "quinta-feira",
    "sexta-feira",
    "sábado",
    "domingo",
];

/// Primeiro símbolo vizinho que não é só o separador ":" de hora.
fn vizinho_de_hora(simbolos: &[Simbolo], indice: usize, para_frente: bool) -> Option<&Simbolo> {
    let mut posicao = indice as isize;
    loop {
        posicao += if para_frente { 1 } else { -1 };
        if posicao < 0 {
            return None;
        }
        let simbolo = simbolos.get(posicao as usize)?;
        match simbolo {
            Simbolo::Literal(t) if t == ":" => continue,
            outro => return Some(outro),
        }
    }
}

/// Data e hora de um número de série do Excel (sistema 1900), no formato do código.
fn formatar_data_serial(serial: f64, simbolos: &[Simbolo]) -> Option<String> {
    use chrono::Datelike;
    if !serial.is_finite() || !(0.0..2_958_466.0).contains(&serial) {
        return None;
    }
    let mut dias = serial.floor() as i64;
    let mut segundos = ((serial - serial.floor()) * 86400.0).round() as i64;
    if segundos >= 86400 {
        dias += 1;
        segundos = 0;
    }
    let data = if dias >= 61 {
        chrono::NaiveDate::from_ymd_opt(1899, 12, 30)?
            .checked_add_signed(chrono::Duration::days(dias))
    } else if dias >= 1 {
        // O Excel conta um 29/02/1900 que não existiu; antes de março a contagem muda em um dia.
        chrono::NaiveDate::from_ymd_opt(1899, 12, 31)?
            .checked_add_signed(chrono::Duration::days(dias.min(59)))
    } else {
        None
    };
    let hora = segundos / 3600;
    let minuto = (segundos % 3600) / 60;
    let segundo = segundos % 60;
    let doze_horas = simbolos.iter().any(|s| matches!(s, Simbolo::Ampm));
    let mut saida = String::new();
    for (i, simbolo) in simbolos.iter().enumerate() {
        match simbolo {
            Simbolo::Literal(t) => saida.push_str(t),
            Simbolo::Ampm => saida.push_str(if hora >= 12 { "PM" } else { "AM" }),
            Simbolo::Numero(',') => saida.push(','),
            Simbolo::Numero('.')
                if !matches!(simbolos.get(i + 1), Some(Simbolo::Numero('0' | '#' | '?'))) =>
            {
                saida.push('.');
            }
            Simbolo::Numero(_) => {}
            Simbolo::Colchete(c) => match c.as_str() {
                "h" | "hh" => saida.push_str(&(dias * 24 + hora).to_string()),
                "m" | "mm" => saida.push_str(&((dias * 24 + hora) * 60 + minuto).to_string()),
                _ => {
                    saida.push_str(&(((dias * 24 + hora) * 60 + minuto) * 60 + segundo).to_string())
                }
            },
            Simbolo::Letras(letra, n) => match letra {
                'y' => {
                    let ano = data?.year();
                    if *n <= 2 {
                        saida.push_str(&format!("{:02}", ano % 100));
                    } else {
                        saida.push_str(&format!("{ano:04}"));
                    }
                }
                'd' => {
                    let d = data?;
                    let dia_da_semana = d.weekday().num_days_from_monday() as usize;
                    match n {
                        1 => saida.push_str(&d.day().to_string()),
                        2 => saida.push_str(&format!("{:02}", d.day())),
                        3 => saida.push_str(DIAS_CURTOS[dia_da_semana]),
                        _ => saida.push_str(DIAS_LONGOS[dia_da_semana]),
                    }
                }
                'h' => {
                    let h = if doze_horas {
                        match hora % 12 {
                            0 => 12,
                            outra => outra,
                        }
                    } else {
                        hora
                    };
                    if *n >= 2 {
                        saida.push_str(&format!("{h:02}"));
                    } else {
                        saida.push_str(&h.to_string());
                    }
                }
                's' => {
                    if *n >= 2 {
                        saida.push_str(&format!("{segundo:02}"));
                    } else {
                        saida.push_str(&segundo.to_string());
                    }
                }
                _ => {
                    // "m": minuto depois de hora ou antes de segundo; senão, mês.
                    let eh_minuto = matches!(
                        vizinho_de_hora(simbolos, i, false),
                        Some(Simbolo::Letras('h', _) | Simbolo::Colchete(_))
                    ) || matches!(
                        vizinho_de_hora(simbolos, i, true),
                        Some(Simbolo::Letras('s', _))
                    );
                    if eh_minuto {
                        if *n >= 2 {
                            saida.push_str(&format!("{minuto:02}"));
                        } else {
                            saida.push_str(&minuto.to_string());
                        }
                    } else {
                        let mes = data?.month0() as usize;
                        match n {
                            1 => saida.push_str(&(mes + 1).to_string()),
                            2 => saida.push_str(&format!("{:02}", mes + 1)),
                            3 => saida.push_str(MESES_CURTOS[mes]),
                            4 => saida.push_str(MESES_LONGOS[mes]),
                            _ => saida.extend(MESES_LONGOS[mes].chars().next()),
                        }
                    }
                }
            },
        }
    }
    Some(saida)
}

/// Agrupa os milhares com ponto e usa vírgula decimal.
fn montar_numero(valor_absoluto: f64, decimais: usize, milhar: bool) -> String {
    let texto = format!("{valor_absoluto:.decimais$}");
    let (inteiro, fracao) = match texto.split_once('.') {
        Some((i, f)) => (i.to_string(), Some(f.to_string())),
        None => (texto, None),
    };
    let inteiro = if milhar {
        let digitos: Vec<char> = inteiro.chars().collect();
        let mut agrupado = String::new();
        for (posicao, d) in digitos.iter().enumerate() {
            if posicao > 0 && (digitos.len() - posicao).is_multiple_of(3) {
                agrupado.push('.');
            }
            agrupado.push(*d);
        }
        agrupado
    } else {
        inteiro
    };
    match fracao {
        Some(f) => format!("{inteiro},{f}"),
        None => inteiro,
    }
}

/// Número no formato Geral: sem zeros à direita e com vírgula decimal.
fn formatar_geral(valor: f64) -> String {
    if !valor.is_finite() {
        return valor.to_string();
    }
    if valor.fract() == 0.0 && valor.abs() < 1e15 {
        return format!("{}", valor as i64);
    }
    let texto = format!("{valor:.10}");
    let aparado = texto.trim_end_matches('0').trim_end_matches('.');
    aparado.replace('.', ",")
}

/// Aplica a máscara numérica (casas decimais, milhar, percentual, prefixo e sufixo).
fn formatar_com_mascara(valor: f64, simbolos: &[Simbolo], com_sinal: bool) -> String {
    let primeiro = simbolos
        .iter()
        .position(|s| matches!(s, Simbolo::Numero(_)));
    let ultimo = simbolos
        .iter()
        .rposition(|s| matches!(s, Simbolo::Numero(_)));
    let (Some(primeiro), Some(ultimo)) = (primeiro, ultimo) else {
        return formatar_geral(valor);
    };
    let texto_de = |trecho: &[Simbolo]| -> String {
        trecho
            .iter()
            .filter_map(|s| match s {
                Simbolo::Literal(t) => Some(t.clone()),
                _ => None,
            })
            .collect()
    };
    let prefixo = texto_de(&simbolos[..primeiro]);
    let sufixo = texto_de(&simbolos[ultimo + 1..]);
    let percentual = prefixo.contains('%') || sufixo.contains('%');
    let mascara = &simbolos[primeiro..=ultimo];
    let posicao_ponto = mascara.iter().position(|s| *s == Simbolo::Numero('.'));
    let decimais = posicao_ponto.map_or(0, |p| {
        mascara[p + 1..]
            .iter()
            .filter(|s| matches!(s, Simbolo::Numero('0' | '#' | '?')))
            .count()
    });
    let parte_inteira = &mascara[..posicao_ponto.unwrap_or(mascara.len())];
    let milhar = parte_inteira.windows(3).any(|j| {
        matches!(
            (&j[0], &j[1], &j[2]),
            (
                Simbolo::Numero('0' | '#' | '?'),
                Simbolo::Numero(','),
                Simbolo::Numero('0' | '#' | '?')
            )
        )
    });
    let base = if percentual { valor * 100.0 } else { valor };
    let numero = montar_numero(base.abs(), decimais, milhar);
    let zero = numero.chars().all(|c| c == '0' || c == ',' || c == '.');
    let sinal = if base < 0.0 && !zero && com_sinal {
        "-"
    } else {
        ""
    };
    format!("{sinal}{prefixo}{numero}{sufixo}")
}

/// Valor numérico no formato do código (ou Geral quando não há código).
fn formatar_numero(valor: f64, codigo: Option<&str>) -> String {
    let Some(codigo) = codigo else {
        return formatar_geral(valor);
    };
    if codigo.to_lowercase().contains("general") {
        return formatar_geral(valor);
    }
    let lista = secoes(codigo);
    let negativo = valor < 0.0 && lista.len() >= 2;
    let escolhida = if negativo {
        &lista[1]
    } else if valor == 0.0 && lista.len() >= 3 {
        &lista[2]
    } else {
        &lista[0]
    };
    let simb = simbolos(escolhida);
    if eh_formato_de_data(&simb) {
        return formatar_data_serial(valor, &simb).unwrap_or_else(|| formatar_geral(valor));
    }
    // Notação científica e frações ficam no formato Geral.
    if escolhida.contains(['E', 'e', '/']) {
        return formatar_geral(valor);
    }
    if !simb.iter().any(|s| matches!(s, Simbolo::Numero(_))) {
        return formatar_geral(valor);
    }
    // Com seção própria para negativos, o sinal já vem no código (por exemplo, parênteses).
    formatar_com_mascara(if negativo { valor.abs() } else { valor }, &simb, !negativo)
}

/// Texto e se a célula é numérica (número, data ou hora), segundo o tipo e o estilo.
fn valor_de_exibicao(
    tipo: Option<&str>,
    corpo: &str,
    estilo: Option<usize>,
    shared_strings: &[String],
    formatos: &Formatos,
) -> (String, bool) {
    match tipo {
        Some("str" | "e") => {
            let texto = regex_v()
                .captures(corpo)
                .map(|c| decodificar_xml(&c[1]))
                .unwrap_or_default();
            (texto, false)
        }
        Some("s" | "inlineStr") => (valor_celula(tipo, corpo, shared_strings), false),
        Some("b") => {
            let cru = valor_celula(tipo, corpo, shared_strings);
            let texto = match cru.as_str() {
                "TRUE" => "VERDADEIRO".to_string(),
                "FALSE" => "FALSO".to_string(),
                _ => cru,
            };
            (texto, false)
        }
        Some("d") => {
            let cru = valor_celula(None, corpo, shared_strings);
            let data = cru.get(..10).unwrap_or("");
            let partes: Vec<&str> = data.split('-').collect();
            if partes.len() == 3 && partes.iter().all(|p| p.chars().all(|c| c.is_ascii_digit())) {
                (format!("{}/{}/{}", partes[2], partes[1], partes[0]), true)
            } else {
                (cru, false)
            }
        }
        _ => {
            let cru = valor_celula(None, corpo, shared_strings);
            let codigo = estilo.and_then(|s| formatos.codigo_do_estilo(s));
            match cru.trim().parse::<f64>() {
                Ok(numero) => (formatar_numero(numero, codigo.as_deref()), true),
                Err(_) => (cru, false),
            }
        }
    }
}

/// Como `ler_linhas`, mas com os valores formatados e as colunas numéricas de cada linha.
fn ler_linhas_exibicao(
    xml: &str,
    shared_strings: &[String],
    formatos: &Formatos,
) -> (Vec<Vec<String>>, Vec<Vec<usize>>) {
    let mut grade: HashMap<u64, BTreeMap<usize, (String, bool)>> = HashMap::new();
    for m in regex_celula().captures_iter(xml) {
        let atributos = m.get(1).map_or("", |g| g.as_str());
        let tag = format!("<c{atributos}>");
        let Some(referencia) = atributo(&tag, "r") else {
            continue;
        };
        let Some(pos) = regex_referencia().captures(&referencia) else {
            continue;
        };
        let Some(coluna) = indice_da_coluna(&pos[1]) else {
            continue;
        };
        let Ok(linha) = pos[2].parse::<u64>() else {
            continue;
        };
        if !(1..=MAX_LINHA).contains(&linha) || coluna >= MAX_COLUNA {
            continue;
        }
        let estilo = atributo(&tag, "s").and_then(|s| s.parse::<usize>().ok());
        let (valor, numerica) = valor_de_exibicao(
            atributo(&tag, "t").as_deref(),
            m.get(2).map_or("", |g| g.as_str()),
            estilo,
            shared_strings,
            formatos,
        );
        let celulas = grade.entry(linha).or_default();
        if !valor.is_empty() {
            celulas.insert(coluna, (valor, numerica));
        }
    }

    let ultima = grade.keys().copied().max().unwrap_or(0);
    let mut linhas: Vec<Vec<String>> = Vec::new();
    let mut numericas: Vec<Vec<usize>> = Vec::new();
    for n in 1..=ultima {
        let celulas = match grade.get(&n) {
            Some(c) if !c.is_empty() => c,
            _ => {
                linhas.push(Vec::new());
                numericas.push(Vec::new());
                continue;
            }
        };
        let max_coluna = celulas.keys().copied().max().unwrap_or(0);
        linhas.push(
            (0..=max_coluna)
                .map(|c| celulas.get(&c).map(|(v, _)| v.clone()).unwrap_or_default())
                .collect(),
        );
        numericas.push(
            celulas
                .iter()
                .filter(|(_, (_, numerica))| *numerica)
                .map(|(coluna, _)| *coluna)
                .collect(),
        );
    }
    (linhas, numericas)
}

/// Linhas congeladas no topo da aba (`<pane ySplit="1" state="frozen"/>`).
fn linhas_congeladas(xml: &str) -> u32 {
    let Some(pane) = regex_pane().find(xml) else {
        return 0;
    };
    let tag = pane.as_str();
    if atributo(tag, "state").as_deref() != Some("frozen") {
        return 0;
    }
    atributo(tag, "ySplit")
        .and_then(|v| v.parse::<f64>().ok())
        .map_or(0, |n| n.clamp(0.0, 50.0) as u32)
}

/// Lê todas as abas de um .xlsx para exibição, na ordem do workbook.
/// Erro "XLSX inválido" para um arquivo que não é um zip/workbook válido.
pub fn analisar_xlsx_exibicao(bytes: &[u8]) -> Result<Vec<AbaExibicao>, String> {
    let mut zip =
        zip::ZipArchive::new(Cursor::new(bytes)).map_err(|_| XLSX_INVALIDO.to_string())?;
    let workbook_xml =
        ler_arquivo(&mut zip, "xl/workbook.xml").ok_or_else(|| XLSX_INVALIDO.to_string())?;
    let shared_strings =
        ler_shared_strings(ler_arquivo(&mut zip, "xl/sharedStrings.xml").as_deref());
    let formatos = ler_formatos(ler_arquivo(&mut zip, "xl/styles.xml").as_deref());

    let rels_xml = ler_arquivo(&mut zip, "xl/_rels/workbook.xml.rels").unwrap_or_default();
    let mut alvos: HashMap<String, String> = HashMap::new();
    for m in regex_relationship().find_iter(&rels_xml) {
        if let (Some(id), Some(target)) =
            (atributo(m.as_str(), "Id"), atributo(m.as_str(), "Target"))
        {
            alvos.insert(id, target);
        }
    }

    let mut abas = Vec::new();
    for m in regex_sheet().find_iter(&workbook_xml) {
        let tag = m.as_str();
        let nome = decodificar_xml(&atributo(tag, "name").unwrap_or_default());
        let alvo = alvos.get(&atributo(tag, "r:id").unwrap_or_default());
        let caminho = alvo.map(|a| match a.strip_prefix('/') {
            Some(resto) => resto.to_string(),
            None => format!("xl/{a}"),
        });
        let conteudo = caminho
            .filter(|c| !c.is_empty())
            .and_then(|c| ler_arquivo(&mut zip, &c));
        let (linhas, numericas, congeladas) = match conteudo {
            Some(xml) => {
                let (linhas, numericas) = ler_linhas_exibicao(&xml, &shared_strings, &formatos);
                (linhas, numericas, linhas_congeladas(&xml))
            }
            None => (Vec::new(), Vec::new(), 0),
        };
        abas.push(AbaExibicao {
            nome,
            linhas,
            numericas,
            linhas_congeladas: congeladas,
        });
    }
    Ok(abas)
}

#[cfg(test)]
mod testes {
    use super::*;
    use std::io::Write;
    use zip::write::SimpleFileOptions;

    const NS: &str = r#"xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main""#;
    const NS_R: &str = "http://schemas.openxmlformats.org/officeDocument/2006/relationships";

    fn montar_zip(arquivos: &[(&str, String)]) -> Vec<u8> {
        let mut buf = Cursor::new(Vec::new());
        {
            let mut zip = zip::ZipWriter::new(&mut buf);
            for (nome, conteudo) in arquivos {
                zip.start_file(*nome, SimpleFileOptions::default()).unwrap();
                zip.write_all(conteudo.as_bytes()).unwrap();
            }
            zip.finish().unwrap();
        }
        buf.into_inner()
    }

    /// Xlsx mínimo: duas abas, shared strings (simples, com entidade e rich text) e inlineStr.
    fn criar_xlsx() -> Vec<u8> {
        montar_zip(&[
            (
                "xl/workbook.xml",
                format!(
                    r#"<workbook {NS} xmlns:r="{NS_R}"><sheets><sheet name="Clientes" sheetId="1" r:id="rId1"/><sheet name="Notas" sheetId="2" r:id="rId2"/></sheets></workbook>"#
                ),
            ),
            (
                "xl/_rels/workbook.xml.rels",
                r#"<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships"><Relationship Id="rId1" Type="worksheet" Target="worksheets/sheet1.xml"/><Relationship Id="rId2" Type="worksheet" Target="/xl/worksheets/sheet2.xml"/></Relationships>"#.to_string(),
            ),
            (
                "xl/sharedStrings.xml",
                format!(
                    "<sst {NS}><si><t>id</t></si><si><t>nome</t></si><si><t>Alfa</t></si><si><t>Tom &amp; Jerry</t></si><si><r><t>Ola </t></r><r><t>mundo</t></r></si></sst>"
                ),
            ),
            (
                "xl/worksheets/sheet1.xml",
                format!(
                    r#"<worksheet {NS}><sheetData><row r="1"><c r="A1" t="s"><v>0</v></c><c r="B1" t="s"><v>1</v></c></row><row r="2"><c r="A2"><v>2</v></c><c r="B2" t="s"><v>2</v></c></row><row r="3"><c r="D3"><v>99</v></c></row></sheetData></worksheet>"#
                ),
            ),
            (
                "xl/worksheets/sheet2.xml",
                format!(
                    r#"<worksheet {NS}><sheetData><row r="1"><c r="A1" t="inlineStr"><is><t>Texto inline</t></is></c><c r="B1" t="s"><v>3</v></c><c r="C1" s="1"/><c r="D1"><v>5</v></c></row><row r="3"><c r="A3" t="s"><v>4</v></c><c r="C3" t="b"><v>1</v></c><c r="D3" t="b"><v>0</v></c></row></sheetData></worksheet>"#
                ),
            ),
        ])
    }

    /// Xlsx de uma aba só, com sharedStrings opcional.
    fn xlsx_de_uma_aba(nome: &str, shared: Option<String>, planilha: String) -> Vec<u8> {
        let mut arquivos = vec![
            (
                "xl/workbook.xml",
                format!(
                    r#"<workbook {NS} xmlns:r="{NS_R}"><sheets><sheet name="{nome}" sheetId="1" r:id="rId1"/></sheets></workbook>"#
                ),
            ),
            (
                "xl/_rels/workbook.xml.rels",
                r#"<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships"><Relationship Id="rId1" Type="worksheet" Target="worksheets/sheet1.xml"/></Relationships>"#.to_string(),
            ),
            ("xl/worksheets/sheet1.xml", planilha),
        ];
        if let Some(s) = shared {
            arquivos.push(("xl/sharedStrings.xml", s));
        }
        montar_zip(&arquivos)
    }

    fn linha(celulas: &[&str]) -> Vec<String> {
        celulas.iter().map(|c| c.to_string()).collect()
    }

    #[test]
    fn devolve_2_abas_com_esses_nomes_na_ordem_do_workbook() {
        let abas = analisar_xlsx(&criar_xlsx()).unwrap();
        assert_eq!(abas.len(), 2);
        let nomes: Vec<&str> = abas.iter().map(|a| a.nome.as_str()).collect();
        assert_eq!(nomes, vec!["Clientes", "Notas"]);
    }

    #[test]
    fn le_shared_strings_e_numeros_da_aba_clientes() {
        let abas = analisar_xlsx(&criar_xlsx()).unwrap();
        assert_eq!(
            abas[0].linhas[..2].to_vec(),
            vec![linha(&["id", "nome"]), linha(&["2", "Alfa"])]
        );
    }

    #[test]
    fn preenche_com_vazio_as_celulas_antes_de_uma_celula_preenchida() {
        let abas = analisar_xlsx(&criar_xlsx()).unwrap();
        assert_eq!(abas[0].linhas[2], linha(&["", "", "", "99"]));
    }

    #[test]
    fn le_celula_inline_str_e_celula_vazia_autofechada() {
        let abas = analisar_xlsx(&criar_xlsx()).unwrap();
        assert_eq!(
            abas[1].linhas[0],
            linha(&["Texto inline", "Tom & Jerry", "", "5"])
        );
    }

    #[test]
    fn decodifica_entidades_nas_shared_strings() {
        let abas = analisar_xlsx(&criar_xlsx()).unwrap();
        assert_eq!(abas[1].linhas[0][1], "Tom & Jerry");
    }

    #[test]
    fn concatena_os_t_de_uma_shared_string_em_rich_text() {
        let abas = analisar_xlsx(&criar_xlsx()).unwrap();
        assert_eq!(abas[1].linhas[2][0], "Ola mundo");
    }

    #[test]
    fn linha_vazia_no_meio_vira_lista_vazia() {
        let abas = analisar_xlsx(&criar_xlsx()).unwrap();
        assert_eq!(abas[1].linhas[1], Vec::<String>::new());
    }

    #[test]
    fn converte_booleanos_em_true_e_false() {
        let abas = analisar_xlsx(&criar_xlsx()).unwrap();
        assert_eq!(
            abas[1].linhas[2],
            linha(&["Ola mundo", "", "TRUE", "FALSE"])
        );
    }

    #[test]
    fn rejeita_bytes_que_nao_sao_um_xlsx() {
        let aleatorio: Vec<u8> = (0..256u32).map(|i| ((i * 73 + 41) % 256) as u8).collect();
        assert_eq!(analisar_xlsx(&aleatorio).unwrap_err(), "XLSX inválido");
    }

    #[test]
    fn zip_sem_workbook_e_invalido() {
        let bytes = montar_zip(&[("qualquer.xml", "<x/>".to_string())]);
        assert_eq!(analisar_xlsx(&bytes).unwrap_err(), "XLSX inválido");
    }

    #[test]
    fn ignora_o_texto_fonetico_rph_de_shared_strings_e_de_inline_str() {
        // Shared string com texto base "東京" e guia fonética "トウキョウ"; a célula traz só o base.
        let shared = format!(
            r#"<sst {NS}><si><r><t>東京</t></r><rPh sb="0" eb="2"><t>トウキョウ</t></rPh><phoneticPr fontId="1" type="noConversion"/></si></sst>"#
        );
        let planilha = format!(
            r#"<worksheet {NS}><sheetData><row r="1"><c r="A1" t="s"><v>0</v></c><c r="B1" t="inlineStr"><is><t>大阪</t><rPh sb="0" eb="2"><t>オオサカ</t></rPh></is></c></row></sheetData></worksheet>"#
        );
        let abas = analisar_xlsx(&xlsx_de_uma_aba("Cidades", Some(shared), planilha)).unwrap();
        assert_eq!(abas[0].linhas[0], linha(&["東京", "大阪"]));
    }

    #[test]
    fn celula_vazia_estilizada_no_fim_da_linha_nao_estende_a_largura() {
        let planilha = format!(
            r#"<worksheet {NS}><sheetData><row r="1"><c r="A1" t="inlineStr"><is><t>x</t></is></c><c r="C1" s="1"/></row></sheetData></worksheet>"#
        );
        let abas = analisar_xlsx(&xlsx_de_uma_aba("Estilo", None, planilha)).unwrap();
        assert_eq!(abas[0].linhas[0], linha(&["x"]));
    }

    #[test]
    fn indice_de_shared_string_invalido_vira_vazio_e_referencia_absurda_e_ignorada() {
        let planilha = format!(
            r#"<worksheet {NS}><sheetData><row r="1"><c r="A1" t="s"><v>9</v></c><c r="B1" t="s"><v>abc</v></c><c r="C1"><v>ok</v></c><c r="ZZZZZZZZZ1"><v>1</v></c></row><row r="99999999999"><c r="A99999999999"><v>1</v></c></row></sheetData></worksheet>"#
        );
        let abas = analisar_xlsx(&xlsx_de_uma_aba("A", None, planilha)).unwrap();
        assert_eq!(abas[0].linhas, vec![linha(&["", "", "ok"])]);
    }

    #[test]
    fn parse_int_js_le_o_prefixo_numerico() {
        assert_eq!(parse_int_js(" 12abc"), Some(12));
        assert_eq!(parse_int_js("-3"), Some(-3));
        assert_eq!(parse_int_js("2.9"), Some(2));
        assert_eq!(parse_int_js("abc"), None);
        assert_eq!(parse_int_js(""), None);
    }

    // ---- exibição ----

    const ESTILOS: &str = r#"<styleSheet xmlns="x"><numFmts count="2"><numFmt numFmtId="164" formatCode="dd/mm/yyyy\ hh:mm"/><numFmt numFmtId="165" formatCode="&quot;R$&quot;\ #,##0.00"/></numFmts><cellXfs count="7"><xf numFmtId="0"/><xf numFmtId="14"/><xf numFmtId="4"/><xf numFmtId="9"/><xf numFmtId="164"/><xf numFmtId="165"/><xf numFmtId="49"/></cellXfs></styleSheet>"#;

    fn xlsx_formatado(planilha: String) -> Vec<u8> {
        montar_zip(&[
            (
                "xl/workbook.xml",
                format!(
                    r#"<workbook {NS} xmlns:r="{NS_R}"><sheets><sheet name="Dados" sheetId="1" r:id="rId1"/></sheets></workbook>"#
                ),
            ),
            (
                "xl/_rels/workbook.xml.rels",
                r#"<Relationships xmlns="x"><Relationship Id="rId1" Type="worksheet" Target="worksheets/sheet1.xml"/></Relationships>"#.to_string(),
            ),
            ("xl/styles.xml", ESTILOS.to_string()),
            ("xl/worksheets/sheet1.xml", planilha),
        ])
    }

    #[test]
    fn exibicao_formata_datas_numeros_percentuais_e_moeda() {
        let planilha = format!(
            r#"<worksheet {NS}><sheetViews><sheetView><pane ySplit="1" state="frozen"/></sheetView></sheetViews><sheetData><row r="1"><c r="A1" t="inlineStr"><is><t>Data</t></is></c><c r="B1" t="inlineStr"><is><t>Valor</t></is></c></row><row r="2"><c r="A2" s="1"><v>46023</v></c><c r="B2" s="2"><v>1234.5</v></c><c r="C2" s="3"><v>0.256</v></c><c r="D2" s="4"><v>46023.75</v></c><c r="E2" s="5"><v>-9876.543</v></c><c r="F2"><v>3.5</v></c><c r="G2"><v>12</v></c><c r="H2" t="b"><v>1</v></c><c r="I2" s="6" t="inlineStr"><is><t>00123</t></is></c></row></sheetData></worksheet>"#
        );
        let abas = analisar_xlsx_exibicao(&xlsx_formatado(planilha)).unwrap();
        assert_eq!(abas.len(), 1);
        let aba = &abas[0];
        assert_eq!(aba.linhas_congeladas, 1);
        assert_eq!(
            aba.linhas[1],
            linha(&[
                "01/01/2026",
                "1.234,50",
                "26%",
                "01/01/2026 18:00",
                "-R$ 9.876,54",
                "3,5",
                "12",
                "VERDADEIRO",
                "00123"
            ])
        );
        // Número, data e hora ficam à direita; texto e booleano, não.
        assert_eq!(aba.numericas[1], vec![0, 1, 2, 3, 4, 5, 6]);
        assert!(aba.numericas[0].is_empty());
    }

    #[test]
    fn exibicao_serial_46023_e_1_de_janeiro_de_2026() {
        let simb = simbolos("dd/mm/yyyy");
        assert_eq!(
            formatar_data_serial(46023.0, &simb).as_deref(),
            Some("01/01/2026")
        );
        // O erro do ano bissexto de 1900 do Excel: 59 = 28/02 e 61 = 01/03.
        assert_eq!(
            formatar_data_serial(59.0, &simb).as_deref(),
            Some("28/02/1900")
        );
        assert_eq!(
            formatar_data_serial(61.0, &simb).as_deref(),
            Some("01/03/1900")
        );
    }

    #[test]
    fn exibicao_distingue_mes_de_minuto_e_usa_nomes_em_portugues() {
        assert_eq!(formatar_numero(46023.5, Some("hh:mm:ss")), "12:00:00");
        assert_eq!(
            formatar_numero(46023.0, Some("d \"de\" mmmm \"de\" yyyy")),
            "1 de janeiro de 2026"
        );
        assert_eq!(formatar_numero(46023.0, Some("ddd, dd/mmm")), "qui, 01/jan");
        assert_eq!(formatar_numero(1.5, Some("[h]:mm")), "36:00");
        assert_eq!(formatar_numero(0.75, Some("h:mm AM/PM")), "6:00 PM");
    }

    #[test]
    fn exibicao_geral_corta_ruido_de_ponto_flutuante() {
        assert_eq!(formatar_geral(0.1 + 0.2), "0,3");
        assert_eq!(formatar_geral(42.0), "42");
        assert_eq!(formatar_geral(-7.25), "-7,25");
    }

    #[test]
    fn exibicao_secao_de_negativos_e_percentual_com_casas() {
        assert_eq!(formatar_numero(-5.0, Some("#,##0.00;(#,##0.00)")), "(5,00)");
        assert_eq!(formatar_numero(0.1234, Some("0.00%")), "12,34%");
        assert_eq!(formatar_numero(1_000_000.0, Some("#,##0")), "1.000.000");
        assert_eq!(formatar_numero(0.000_000_1, Some("0.00")), "0,00");
    }

    #[test]
    fn exibicao_mantem_valores_de_xlsx_sem_styles() {
        let abas = analisar_xlsx_exibicao(&criar_xlsx()).unwrap();
        assert_eq!(abas[0].linhas[1], linha(&["2", "Alfa"]));
        assert_eq!(
            abas[1].linhas[2],
            linha(&["Ola mundo", "", "VERDADEIRO", "FALSO"])
        );
        assert_eq!(
            analisar_xlsx_exibicao(&[1, 2]).unwrap_err(),
            "XLSX inválido"
        );
    }
}
