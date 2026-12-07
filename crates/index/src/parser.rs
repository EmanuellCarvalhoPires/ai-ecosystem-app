//! Parser de notas Markdown: frontmatter, tags, links, cabeçalhos e blocos.
//! Reproduz o que o MetadataCache do Obsidian guarda de cada nota. As linhas são contadas a partir
//! de 0 no arquivo inteiro, inclusive o frontmatter (como `position.start.line` do Obsidian).

use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};

/// Cabeçalho ATX da nota.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct Cabecalho {
    pub nivel: u8,
    pub titulo: String,
    pub linha: usize,
}

/// Link ou embed do corpo da nota.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct LinkNota {
    /// Destino como o MetadataCache guarda: "Nota#Seção" ou "Pasta/Nota X.md" (já decodificado).
    pub link: String,
    /// Texto inteiro do link, como está na nota.
    pub original: String,
    /// Apelido do wikilink ou texto entre colchetes do link Markdown.
    pub exibicao: Option<String>,
    pub linha: usize,
}

/// Wikilink achado num valor de texto do frontmatter.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct LinkFrontmatter {
    pub link: String,
    /// Chave de topo do frontmatter onde o link está.
    pub chave: String,
}

/// Tag do corpo, com "#" (ex.: "#projeto/x").
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct TagNota {
    pub tag: String,
    pub linha: usize,
}

/// Identificador de bloco ("^id").
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct BlocoNota {
    pub id: String,
    pub linha: usize,
}

/// Metadados de uma nota, equivalentes ao `CachedMetadata` do Obsidian.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct MetadadosNota {
    pub frontmatter: Option<Map<String, Value>>,
    /// Linha do "---" que fecha o frontmatter.
    pub fim_frontmatter: Option<usize>,
    pub tags: Vec<TagNota>,
    pub links: Vec<LinkNota>,
    pub embeds: Vec<LinkNota>,
    pub links_frontmatter: Vec<LinkFrontmatter>,
    pub cabecalhos: Vec<Cabecalho>,
    pub blocos: Vec<BlocoNota>,
}

impl MetadadosNota {
    /// Tags do frontmatter (chave "tags") e do corpo, sem "#" no começo e sem "/" no fim, sem
    /// repetir, na ordem (como `extractTags` do plugin).
    pub fn tags_todas(&self) -> Vec<String> {
        fn limpar(t: &str) -> String {
            let t = t.strip_prefix('#').unwrap_or(t);
            t.strip_suffix('/').unwrap_or(t).to_string()
        }
        let mut saida = Vec::new();
        if let Some(valor) = self.campo("tags").filter(|v| verdadeiro_js(v)) {
            for item in itens_ou_valor(valor) {
                if verdadeiro_js(item) {
                    incluir_sem_repetir(&mut saida, limpar(&string_js(item)));
                }
            }
        }
        for t in &self.tags {
            if !t.tag.is_empty() {
                incluir_sem_repetir(&mut saida, limpar(&t.tag));
            }
        }
        saida
    }

    /// Notas de frontmatter "up": cada "[[Nota" de cada item, com trim (como `extractUp`).
    pub fn up(&self) -> Vec<String> {
        static RE: std::sync::OnceLock<regex::Regex> = std::sync::OnceLock::new();
        let re = RE.get_or_init(|| regex::Regex::new(r"\[\[([^\]|#^]+)").expect("regex do up"));
        let Some(valor) = self.campo("up").filter(|v| verdadeiro_js(v)) else {
            return Vec::new();
        };
        let mut saida = Vec::new();
        for item in itens_ou_valor(valor) {
            let texto = crate::texto::texto_seguro(item);
            for m in re.captures_iter(&texto) {
                saida.push(m[1].trim().to_string());
            }
        }
        saida
    }

    /// Destinos dos links do corpo (sem embeds), sem o que vem a partir do primeiro "#" ou "^",
    /// com trim e sem repetir (como `extractOutlinks`).
    pub fn outlinks(&self) -> Vec<String> {
        let mut saida = Vec::new();
        for l in &self.links {
            let corte = l.link.find(['#', '^']).unwrap_or(l.link.len());
            incluir_sem_repetir(&mut saida, l.link[..corte].trim().to_string());
        }
        saida
    }

    /// Apelidos do frontmatter "aliases" (lista ou texto) ou, se não houver, "alias". Texto é
    /// separado por vírgula, como o `parseFrontMatterAliases` do Obsidian.
    pub fn aliases(&self) -> Vec<String> {
        let Some(valor) = self
            .campo("aliases")
            .filter(|v| !v.is_null())
            .or_else(|| self.campo("alias"))
        else {
            return Vec::new();
        };
        let brutos: Vec<String> = match valor {
            Value::Array(itens) => itens.iter().map(crate::texto::texto_seguro).collect(),
            Value::String(s) => s.split(',').map(str::to_string).collect(),
            outro => vec![crate::texto::texto_seguro(outro)],
        };
        brutos
            .into_iter()
            .map(|s| s.trim().to_string())
            .filter(|s| !s.is_empty())
            .collect()
    }

    fn campo(&self, chave: &str) -> Option<&Value> {
        self.frontmatter.as_ref()?.get(chave)
    }
}

/// Lista vira seus itens; valor único vira lista de um.
fn itens_ou_valor(valor: &Value) -> Vec<&Value> {
    match valor {
        Value::Array(itens) => itens.iter().collect(),
        outro => vec![outro],
    }
}

fn incluir_sem_repetir(lista: &mut Vec<String>, item: String) {
    if !lista.contains(&item) {
        lista.push(item);
    }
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
        outro => crate::texto::texto_seguro(outro),
    }
}

/// Analisa o texto de uma nota e devolve os metadados, como o MetadataCache do Obsidian.
pub fn analisar_nota(texto: &str) -> MetadadosNota {
    let texto = texto.strip_prefix('\u{FEFF}').unwrap_or(texto);
    let linhas: Vec<&str> = texto
        .split('\n')
        .map(|l| l.strip_suffix('\r').unwrap_or(l))
        .collect();
    let mut meta = MetadadosNota::default();
    let mut inicio_corpo = 0;
    if let Some((fim, yaml)) = localizar_frontmatter(&linhas) {
        meta.fim_frontmatter = Some(fim);
        meta.frontmatter = interpretar_yaml(&yaml);
        if let Some(fm) = &meta.frontmatter {
            meta.links_frontmatter = links_do_frontmatter(fm);
        }
        inicio_corpo = fim + 1;
    }
    analisar_corpo(&linhas, inicio_corpo, &mut meta);
    meta
}

/// Linha de fechamento e texto YAML do frontmatter, se a nota tiver um.
fn localizar_frontmatter(linhas: &[&str]) -> Option<(usize, String)> {
    if linhas.first()?.trim_end() != "---" {
        return None;
    }
    let fim = linhas
        .iter()
        .enumerate()
        .skip(1)
        .find(|(_, l)| l.trim_end() == "---")
        .map(|(i, _)| i)?;
    // A quebra de linha final faz parte do YAML: sem ela, o bloco "chave: |" perderia o "\n" que
    // o Obsidian guarda.
    Some((fim, format!("{}\n", linhas[1..fim].join("\n"))))
}

/// Converte o YAML em mapa JSON; YAML inválido ou que não seja um mapa dá None.
fn interpretar_yaml(yaml: &str) -> Option<Map<String, Value>> {
    let valor: serde_yaml::Value = serde_yaml::from_str(yaml).ok()?;
    match yaml_para_json(valor) {
        Value::Object(mapa) => Some(mapa),
        _ => None,
    }
}

fn yaml_para_json(valor: serde_yaml::Value) -> Value {
    use serde_yaml::Value as Y;
    match valor {
        Y::Null => Value::Null,
        Y::Bool(b) => Value::Bool(b),
        Y::Number(n) => {
            if let Some(i) = n.as_i64() {
                Value::from(i)
            } else if let Some(u) = n.as_u64() {
                Value::from(u)
            } else {
                // NaN e infinito não existem em JSON: viram null.
                n.as_f64()
                    .and_then(serde_json::Number::from_f64)
                    .map(Value::Number)
                    .unwrap_or(Value::Null)
            }
        }
        Y::String(s) => Value::String(s),
        Y::Sequence(itens) => Value::Array(itens.into_iter().map(yaml_para_json).collect()),
        Y::Mapping(mapa) => {
            let mut objeto = Map::new();
            for (chave, v) in mapa {
                objeto.insert(chave_como_texto(&chave), yaml_para_json(v));
            }
            Value::Object(objeto)
        }
        Y::Tagged(t) => yaml_para_json(t.value),
    }
}

/// Chave YAML como texto, como o JavaScript faz ao usá-la num objeto.
fn chave_como_texto(chave: &serde_yaml::Value) -> String {
    use serde_yaml::Value as Y;
    match chave {
        Y::String(s) => s.clone(),
        Y::Null => "null".to_string(),
        Y::Bool(b) => b.to_string(),
        Y::Number(_) => crate::texto::texto_seguro(&yaml_para_json(chave.clone())),
        outro => serde_yaml::to_string(outro)
            .unwrap_or_default()
            .trim()
            .to_string(),
    }
}

/// Wikilinks dos valores de texto do frontmatter (também dentro de listas e mapas aninhados).
fn links_do_frontmatter(fm: &Map<String, Value>) -> Vec<LinkFrontmatter> {
    fn coletar(valor: &Value, chave: &str, saida: &mut Vec<LinkFrontmatter>) {
        match valor {
            Value::String(s) => {
                for interno in conteudos_wikilink(s) {
                    let destino = interno.split('|').next().unwrap_or("").trim();
                    if !destino.is_empty() {
                        saida.push(LinkFrontmatter {
                            link: destino.to_string(),
                            chave: chave.to_string(),
                        });
                    }
                }
            }
            Value::Array(itens) => itens.iter().for_each(|v| coletar(v, chave, saida)),
            Value::Object(mapa) => mapa.values().for_each(|v| coletar(v, chave, saida)),
            _ => {}
        }
    }
    let mut saida = Vec::new();
    for (chave, valor) in fm {
        coletar(valor, chave, &mut saida);
    }
    saida
}

/// Conteúdo entre "[[" e "]]" de cada wikilink do texto.
fn conteudos_wikilink(texto: &str) -> Vec<&str> {
    let mut saida = Vec::new();
    let mut resto = texto;
    while let Some(inicio) = resto.find("[[") {
        let depois = &resto[inicio + 2..];
        let Some(fim) = depois.find("]]") else { break };
        let interno = &depois[..fim];
        // "[[a [[b]]": vale o wikilink mais interno.
        if let Some(outro) = interno.rfind("[[") {
            saida.push(&interno[outro + 2..]);
        } else {
            saida.push(interno);
        }
        resto = &depois[fim + 2..];
    }
    saida
}

/// Região inline que continua na linha seguinte.
#[derive(Clone, Copy, PartialEq)]
enum Estado {
    Normal,
    /// Matemática $$...$$.
    Matematica,
}

/// Bloco de várias linhas em que a análise está ao começar uma linha.
#[derive(Clone, Copy, PartialEq)]
enum Bloco {
    Normal,
    /// Bloco cercado aberto com `quantidade` caracteres `caractere`. `base` é a coluna em que
    /// começa o conteúdo do item de lista que contém a cerca (0 fora de lista) e `citacao`,
    /// quantos ">" a envolvem.
    Cerca {
        caractere: char,
        quantidade: usize,
        base: usize,
        citacao: usize,
    },
    /// Bloco HTML. Termina na linha em branco (None) ou na linha que contém um dos textos.
    Html(Option<&'static [&'static str]>),
}

/// Estado do percurso das linhas do corpo.
struct Percurso {
    bloco: Bloco,
    estado: Estado,
    /// Dentro de um bloco de comentário (aberto por linha que começa com "%%"): o Obsidian não
    /// registra cabeçalhos nem blocos ali, mas registra tags e links.
    comentario: bool,
    /// A linha anterior é texto de parágrafo, que pode continuar na linha atual.
    em_paragrafo: bool,
    /// Coluna em que começa o conteúdo de cada item de lista aberto.
    listas: Vec<usize>,
    /// Quantos ">" envolvem as listas abertas.
    citacao_listas: usize,
}

/// Fins do bloco HTML de tipo 1 (CommonMark).
const FIM_HTML_TIPO1: &[&str] = &["</script>", "</pre>", "</style>", "</textarea>"];

/// Nomes de tag que abrem bloco HTML de tipo 6 (CommonMark).
const TAGS_BLOCO_HTML: [&str; 62] = [
    "address",
    "article",
    "aside",
    "base",
    "basefont",
    "blockquote",
    "body",
    "caption",
    "center",
    "col",
    "colgroup",
    "dd",
    "details",
    "dialog",
    "dir",
    "div",
    "dl",
    "dt",
    "fieldset",
    "figcaption",
    "figure",
    "footer",
    "form",
    "frame",
    "frameset",
    "h1",
    "h2",
    "h3",
    "h4",
    "h5",
    "h6",
    "head",
    "header",
    "hr",
    "html",
    "iframe",
    "legend",
    "li",
    "link",
    "main",
    "menu",
    "menuitem",
    "nav",
    "noframes",
    "ol",
    "optgroup",
    "option",
    "p",
    "param",
    "search",
    "section",
    "summary",
    "table",
    "tbody",
    "td",
    "tfoot",
    "th",
    "thead",
    "title",
    "tr",
    "track",
    "ul",
];

impl Percurso {
    fn novo() -> Self {
        Self {
            bloco: Bloco::Normal,
            estado: Estado::Normal,
            comentario: false,
            em_paragrafo: false,
            listas: Vec::new(),
            citacao_listas: 0,
        }
    }

    /// Trata a estrutura da linha (cercas, HTML, código indentado, listas) e diz se ela deve ser
    /// lida como texto (tags, links, cabeçalho e bloco).
    fn linha_de_texto(&mut self, chars: &[char]) -> bool {
        match self.bloco {
            Bloco::Cerca {
                caractere,
                quantidade,
                base,
                citacao,
            } => {
                // O Obsidian só fecha a cerca com a linha de fechamento: linha menos recuada ou
                // sem ">" fica dentro do código.
                let (_, ini) = prefixo_citacao(chars, citacao);
                let conteudo = &chars[ini..];
                let (colunas, i) = recuo_colunas(conteudo);
                if colunas >= base
                    && colunas - base <= 3
                    && fecha_cerca(&conteudo[i..], caractere, quantidade)
                {
                    self.bloco = Bloco::Normal;
                    self.em_paragrafo = false;
                }
                return false;
            }
            Bloco::Html(fim) => {
                let terminou = match fim {
                    None => chars.iter().all(|c| c.is_whitespace()),
                    Some(textos) => contem_algum(chars, textos),
                };
                if terminou {
                    self.bloco = Bloco::Normal;
                    self.em_paragrafo = false;
                }
                return false;
            }
            Bloco::Normal => {}
        }
        if self.estado != Estado::Normal {
            // Dentro de $$...$$ a linha só serve para achar o fechamento.
            return true;
        }
        let (citacao, ini) = prefixo_citacao(chars, usize::MAX);
        let conteudo = &chars[ini..];
        let (colunas, i) = recuo_colunas(conteudo);
        if i == conteudo.len() {
            self.em_paragrafo = false;
            return false;
        }
        let resto = &conteudo[i..];
        if citacao != self.citacao_listas {
            self.listas.clear();
            self.citacao_listas = citacao;
        }
        // Continuação preguiçosa do parágrafo: não fecha itens de lista nem abre blocos.
        if self.em_paragrafo && !inicia_bloco(resto) {
            return true;
        }
        while self.listas.last().is_some_and(|&topo| colunas < topo) {
            self.listas.pop();
        }
        let base = self.listas.last().copied().unwrap_or(0);
        if colunas - base >= 4 {
            // Código indentado, a não ser que continue um parágrafo.
            return self.em_paragrafo;
        }
        if self.abrir_bloco(resto, base, citacao) {
            return false;
        }
        if let Some((largura, inicio_item)) = marcador_lista(resto) {
            let base_item = colunas + largura;
            self.listas.push(base_item);
            // O item pode começar com uma cerca ("- ```").
            if let Some((caractere, quantidade)) = abre_cerca(&resto[inicio_item..]) {
                self.bloco = Bloco::Cerca {
                    caractere,
                    quantidade,
                    base: base_item,
                    citacao,
                };
                self.em_paragrafo = false;
                return false;
            }
        }
        true
    }

    /// Abre cerca ou bloco HTML que começa em `resto` (a linha sem recuo).
    fn abrir_bloco(&mut self, resto: &[char], base: usize, citacao: usize) -> bool {
        if let Some((caractere, quantidade)) = abre_cerca(resto) {
            self.bloco = Bloco::Cerca {
                caractere,
                quantidade,
                base,
                citacao,
            };
            self.em_paragrafo = false;
            return true;
        }
        if let Some(fim) = inicio_html(resto, self.em_paragrafo) {
            // Os tipos que terminam num texto podem terminar na própria linha.
            let terminou = fim.is_some_and(|textos| contem_algum(resto, textos));
            if !terminou {
                self.bloco = Bloco::Html(fim);
            }
            self.em_paragrafo = false;
            return true;
        }
        false
    }

    /// Diz se a linha está num bloco de comentário %% e atualiza esse estado.
    fn comentario_na_linha(&mut self, chars: &[char]) -> bool {
        let texto: String = chars.iter().collect();
        if self.comentario {
            if texto.contains("%%") {
                self.comentario = false;
            }
            return true;
        }
        if let Some(resto) = texto.trim_start().strip_prefix("%%") {
            if !resto.contains("%%") {
                self.comentario = true;
            }
            return true;
        }
        false
    }
}

/// Percorre as linhas do corpo e preenche tags, links, embeds, cabeçalhos e blocos.
fn analisar_corpo(linhas: &[&str], inicio: usize, meta: &mut MetadadosNota) {
    let mut percurso = Percurso::novo();
    for (numero, linha) in linhas.iter().enumerate().skip(inicio) {
        let chars: Vec<char> = linha.chars().collect();
        if !percurso.linha_de_texto(&chars) {
            continue;
        }
        let comentario = percurso.comentario_na_linha(&chars);
        let mascara = mascarar(&chars, &mut percurso.estado);
        let cabecalho = if comentario {
            None
        } else {
            cabecalho_da_linha(&chars, &mascara, numero)
        };
        percurso.em_paragrafo = cabecalho.is_none();
        if let Some(cabecalho) = cabecalho {
            meta.cabecalhos.push(cabecalho);
        }
        let regioes = extrair_links(&chars, &mascara, numero, meta);
        extrair_tags(&chars, &mascara, &regioes, numero, meta);
        if !comentario {
            if let Some(id) = bloco_da_linha(&chars, &mascara) {
                meta.blocos.push(BlocoNota { id, linha: numero });
            }
        }
    }
}

/// A linha (sem recuo) abre um bloco e por isso não continua o parágrafo anterior.
fn inicia_bloco(resto: &[char]) -> bool {
    let hashes = sequencia(resto, 0, '#');
    let cabecalho =
        (1..=6).contains(&hashes) && matches!(resto.get(hashes), None | Some(' ') | Some('\t'));
    cabecalho
        || abre_cerca(resto).is_some()
        || marcador_lista(resto).is_some()
        || inicio_html(resto, true).is_some()
}

/// Até `maximo` marcadores ">" de citação no começo da linha: (quantos, índice do conteúdo).
fn prefixo_citacao(chars: &[char], maximo: usize) -> (usize, usize) {
    let mut nivel = 0;
    let mut i = 0;
    while nivel < maximo {
        let espacos = recuo(&chars[i..]);
        if espacos > 3 || chars.get(i + espacos) != Some(&'>') {
            break;
        }
        i += espacos + 1;
        if matches!(chars.get(i), Some(' ') | Some('\t')) {
            i += 1;
        }
        nivel += 1;
    }
    (nivel, i)
}

/// Recuo da linha em colunas (tab vai até a próxima coluna múltipla de 4) e índice do primeiro
/// caractere que não é espaço nem tab.
fn recuo_colunas(chars: &[char]) -> (usize, usize) {
    let mut colunas = 0;
    let mut i = 0;
    while let Some(c) = chars.get(i) {
        match c {
            ' ' => colunas += 1,
            '\t' => colunas += 4 - colunas % 4,
            _ => break,
        }
        i += 1;
    }
    (colunas, i)
}

/// Marcador de item de lista ("-", "+", "*", "1." ou "1)") no começo de `resto`: (colunas do
/// marcador até o conteúdo, índice do conteúdo).
fn marcador_lista(resto: &[char]) -> Option<(usize, usize)> {
    let marcador = match resto.first()? {
        '-' | '+' | '*' => 1,
        c if c.is_ascii_digit() => {
            let digitos = resto.iter().take_while(|c| c.is_ascii_digit()).count();
            if digitos > 9 || !matches!(resto.get(digitos), Some('.') | Some(')')) {
                return None;
            }
            digitos + 1
        }
        _ => return None,
    };
    let depois = &resto[marcador..];
    let (espacos, i) = recuo_colunas(depois);
    if i == depois.len() {
        // Item vazio: o conteúdo começaria um espaço depois do marcador.
        return Some((marcador + 1, resto.len()));
    }
    if i == 0 {
        return None;
    }
    if espacos > 4 {
        // Com 5 ou mais espaços o conteúdo é código indentado e começa depois de um espaço.
        return Some((marcador + 1, marcador + 1));
    }
    Some((marcador + espacos, marcador + i))
}

/// A linha contém um dos textos, sem diferenciar maiúsculas.
fn contem_algum(chars: &[char], textos: &[&str]) -> bool {
    let texto: String = chars.iter().collect::<String>().to_lowercase();
    textos.iter().any(|t| texto.contains(t))
}

/// Tag HTML completa (abertura, fechamento ou comentário) no começo do texto.
fn regex_tag_html() -> &'static regex::Regex {
    static RE: std::sync::OnceLock<regex::Regex> = std::sync::OnceLock::new();
    RE.get_or_init(|| {
        regex::Regex::new(
            r#"^(?:<[A-Za-z][A-Za-z0-9-]*(?:\s+[A-Za-z_:][A-Za-z0-9_.:-]*(?:\s*=\s*(?:[^\s"'=<>`]+|'[^']*'|"[^"]*"))?)*\s*/?>|</[A-Za-z][A-Za-z0-9-]*\s*>|<!--.*?-->)"#,
        )
        .expect("regex de tag HTML")
    })
}

/// Início de bloco HTML (tipos 1 a 7 do CommonMark) em `resto` (a linha sem recuo). Devolve o
/// fim do bloco: None para linha em branco ou os textos que o fecham. O tipo 7 (tag qualquer
/// sozinha na linha) não interrompe parágrafo.
fn inicio_html(resto: &[char], em_paragrafo: bool) -> Option<Option<&'static [&'static str]>> {
    if resto.first() != Some(&'<') {
        return None;
    }
    let texto: String = resto.iter().collect();
    let minusculo = texto.to_ascii_lowercase();
    for nome in ["script", "pre", "style", "textarea"] {
        if let Some(depois) = minusculo[1..].strip_prefix(nome) {
            if depois.is_empty() || depois.starts_with([' ', '\t', '>']) {
                return Some(Some(FIM_HTML_TIPO1));
            }
        }
    }
    if minusculo.starts_with("<!--") {
        return Some(Some(&["-->"]));
    }
    if minusculo.starts_with("<?") {
        return Some(Some(&["?>"]));
    }
    if minusculo.starts_with("<![cdata[") {
        return Some(Some(&["]]>"]));
    }
    if let Some(depois) = minusculo.strip_prefix("<!") {
        if depois.starts_with(|c: char| c.is_ascii_alphabetic()) {
            return Some(Some(&[">"]));
        }
    }
    let sem_abertura = minusculo.strip_prefix("</").unwrap_or(&minusculo[1..]);
    let nome: String = sem_abertura
        .chars()
        .take_while(|c| c.is_ascii_alphanumeric())
        .collect();
    let depois = &sem_abertura[nome.len()..];
    if TAGS_BLOCO_HTML.contains(&nome.as_str())
        && (depois.is_empty() || depois.starts_with([' ', '\t', '>']) || depois.starts_with("/>"))
    {
        return Some(None);
    }
    if !em_paragrafo && !minusculo.starts_with("<!") {
        if let Some(m) = regex_tag_html().find(&texto) {
            if texto[m.end()..].trim().is_empty() {
                return Some(None);
            }
        }
    }
    None
}

/// Tamanho (em caracteres) da tag HTML inline que começa em `j`.
fn html_inline(chars: &[char], j: usize) -> Option<usize> {
    let resto: String = chars[j..].iter().collect();
    let m = regex_tag_html().find(&resto)?;
    Some(resto[..m.end()].chars().count())
}

/// Espaços no começo da linha (só " ").
fn recuo(chars: &[char]) -> usize {
    chars.iter().take_while(|c| **c == ' ').count()
}

/// Quantos caracteres iguais a `c` seguidos a partir de `inicio`.
fn sequencia(chars: &[char], inicio: usize, c: char) -> usize {
    chars[inicio.min(chars.len())..]
        .iter()
        .take_while(|x| **x == c)
        .count()
}

/// Abertura de bloco cercado: até 3 espaços e ``` ou ~~~ (3 ou mais).
fn abre_cerca(chars: &[char]) -> Option<(char, usize)> {
    let espacos = recuo(chars);
    if espacos > 3 {
        return None;
    }
    let c = *chars.get(espacos)?;
    if c != '`' && c != '~' {
        return None;
    }
    let quantidade = sequencia(chars, espacos, c);
    if quantidade < 3 {
        return None;
    }
    // Na cerca de crases, o texto de informação não pode ter crase (CommonMark).
    if c == '`' && chars[espacos + quantidade..].contains(&'`') {
        return None;
    }
    Some((c, quantidade))
}

/// Fechamento do bloco cercado: até 3 espaços, o mesmo caractere em quantidade igual ou maior e
/// depois só espaços.
fn fecha_cerca(chars: &[char], caractere: char, quantidade: usize) -> bool {
    let espacos = recuo(chars);
    if espacos > 3 {
        return false;
    }
    let n = sequencia(chars, espacos, caractere);
    n >= quantidade && chars[espacos + n..].iter().all(|c| c.is_whitespace())
}

/// Marca os caracteres excluídos da linha (código inline, matemática $$ e $, tags HTML) e
/// atualiza o estado da matemática que continua na linha seguinte. Comentários %% não excluem
/// nada: o Obsidian registra as tags e os links que estão dentro deles. A análise vai da esquerda
/// para a direita: o que começa primeiro vale, e um wikilink que abre antes de uma crase
/// prevalece sobre o código inline.
fn mascarar(chars: &[char], estado: &mut Estado) -> Vec<bool> {
    let n = chars.len();
    let mut mascara = vec![false; n];
    let par = |j: usize, c: char| chars[j] == c && chars.get(j + 1) == Some(&c);
    let achar_par = |de: usize, c: char| (de..n.saturating_sub(1)).find(|&k| par(k, c));
    let mut j = 0;
    while j < n {
        if *estado == Estado::Matematica {
            match achar_par(j, '$') {
                Some(k) => {
                    mascara[j..k + 2].fill(true);
                    j = k + 2;
                    *estado = Estado::Normal;
                }
                None => {
                    mascara[j..].fill(true);
                    j = n;
                }
            }
            continue;
        }
        let c = chars[j];
        if c == '\\' {
            j += 2;
        } else if c == '`' {
            let r = sequencia(chars, j, '`');
            match fechamento_codigo(chars, j + r, r) {
                Some(k) => {
                    mascara[j..k + r].fill(true);
                    j = k + r;
                }
                None => j += r,
            }
        } else if par(j, '[') {
            match wikilink(chars, j) {
                Some((fim, _, _)) => j = fim,
                None => j += 1,
            }
        } else if par(j, '$') {
            *estado = Estado::Matematica;
            mascara[j..j + 2].fill(true);
            j += 2;
        } else if c == '$' {
            match fim_matematica_inline(chars, j) {
                Some(k) => {
                    mascara[j..=k].fill(true);
                    j = k + 1;
                }
                None => j += 1,
            }
        } else if c == '<' {
            match html_inline(chars, j) {
                Some(tamanho) => {
                    mascara[j..j + tamanho].fill(true);
                    j += tamanho;
                }
                None => j += 1,
            }
        } else {
            j += 1;
        }
    }
    mascara
}

/// "$" que fecha a matemática inline aberta em `j`. A abertura vem antes de um caractere que não
/// é espaço; o fechamento vem depois de um que não é espaço e não vem antes de dígito
/// ("$5 e $6" não é matemática).
fn fim_matematica_inline(chars: &[char], j: usize) -> Option<usize> {
    let proximo = *chars.get(j + 1)?;
    if proximo.is_whitespace() || proximo == '$' {
        return None;
    }
    let mut k = j + 1;
    while k < chars.len() {
        if chars[k] == '\\' {
            k += 2;
            continue;
        }
        if chars[k] == '$'
            && !chars[k - 1].is_whitespace()
            && !chars.get(k + 1).is_some_and(|c| c.is_ascii_digit())
        {
            return Some(k);
        }
        k += 1;
    }
    None
}

/// Início da sequência de exatamente `r` crases que fecha o código inline.
fn fechamento_codigo(chars: &[char], de: usize, r: usize) -> Option<usize> {
    let mut k = de;
    while k < chars.len() {
        if chars[k] == '`' {
            let s = sequencia(chars, k, '`');
            if s == r {
                return Some(k);
            }
            k += s;
        } else {
            k += 1;
        }
    }
    None
}

/// Cabeçalho ATX: até 3 espaços, 1 a 6 "#", espaço ou tab e texto.
fn cabecalho_da_linha(chars: &[char], mascara: &[bool], linha: usize) -> Option<Cabecalho> {
    let espacos = recuo(chars);
    if espacos > 3 || chars.get(espacos) != Some(&'#') || mascara[espacos] {
        return None;
    }
    let nivel = sequencia(chars, espacos, '#');
    if nivel > 6 {
        return None;
    }
    let depois = espacos + nivel;
    if !matches!(chars.get(depois), Some(' ') | Some('\t')) {
        return None;
    }
    let texto: String = chars[depois..].iter().collect();
    let texto = texto.trim();
    // Sequência final de "#" só sai quando vem depois de um espaço (ou é o texto inteiro).
    let sem_fecho = texto.trim_end_matches('#');
    let titulo = if sem_fecho.len() == texto.len() {
        texto
    } else if sem_fecho.is_empty() || sem_fecho.ends_with([' ', '\t']) {
        sem_fecho.trim_end()
    } else {
        texto
    };
    if titulo.is_empty() {
        return None;
    }
    Some(Cabecalho {
        nivel: nivel as u8,
        titulo: titulo.to_string(),
        linha,
    })
}

/// Regiões da linha que importam para as tags, achadas ao extrair os links.
#[derive(Default)]
struct Regioes {
    /// Faixas que as tags ignoram: o wikilink inteiro e o destino do link Markdown.
    excluidas: Vec<(usize, usize)>,
    /// Posições logo depois de um wikilink ou link Markdown: uma tag pode começar ali.
    fins: Vec<usize>,
}

/// Extrai wikilinks e links Markdown da linha e devolve as regiões que as tags usam.
fn extrair_links(
    chars: &[char],
    mascara: &[bool],
    linha: usize,
    meta: &mut MetadadosNota,
) -> Regioes {
    let n = chars.len();
    let livre = |a: usize, b: usize| !mascara[a..b].iter().any(|m| *m);
    let mut regioes = Regioes::default();
    let faixas = &mut regioes.excluidas;
    let mut j = 0;
    while j < n {
        if mascara[j] {
            j += 1;
            continue;
        }
        if chars[j] == '\\' {
            j += 2;
            continue;
        }
        if chars[j] != '[' {
            j += 1;
            continue;
        }
        let embed = j > 0 && chars[j - 1] == '!' && !mascara[j - 1];
        let comeco = if embed { j - 1 } else { j };
        if chars.get(j + 1) == Some(&'[') {
            match wikilink(chars, j) {
                Some((fim, destino, apelido)) if livre(j, fim) => {
                    faixas.push((comeco, fim));
                    regioes.fins.push(fim);
                    let item = LinkNota {
                        link: destino,
                        original: chars[comeco..fim].iter().collect(),
                        exibicao: apelido,
                        linha,
                    };
                    if embed {
                        meta.embeds.push(item);
                    } else {
                        meta.links.push(item);
                    }
                    j = fim;
                }
                _ => j += 1,
            }
            continue;
        }
        // O link Markdown vale mesmo que o destino tenha crase ou algo com cara de tag HTML: ele
        // começa antes ("[t](`x`)" e "[t](a-<b>.md)" são links).
        match link_markdown(chars, mascara, j) {
            Some(lido) => {
                faixas.push((lido.destino_inicio, lido.destino_fim));
                regioes.fins.push(lido.fim);
                if let Some(link) = destino_markdown(&lido.destino) {
                    let item = LinkNota {
                        link,
                        original: chars[comeco..lido.fim].iter().collect(),
                        exibicao: Some(chars[j + 1..lido.fim_texto].iter().collect()),
                        linha,
                    };
                    if embed {
                        meta.embeds.push(item);
                    } else {
                        meta.links.push(item);
                    }
                }
                j = lido.fim;
            }
            _ => j += 1,
        }
    }
    regioes
}

/// Wikilink que começa em `inicio` ("[["): fim (exclusivo), destino com trim e apelido. "[[]]" não
/// é wikilink; "[[ ]]" é, com destino vazio.
fn wikilink(chars: &[char], inicio: usize) -> Option<(usize, String, Option<String>)> {
    let mut k = inicio + 2;
    while k + 1 < chars.len() {
        if chars[k] == '[' && chars[k + 1] == '[' {
            // "[[a [[b]]": o primeiro "[[" fica como texto.
            return None;
        }
        if chars[k] == ']' && chars[k + 1] == ']' {
            if k == inicio + 2 {
                return None;
            }
            let interno: String = chars[inicio + 2..k].iter().collect();
            // Sem nada antes do primeiro "|" (só espaços), o Obsidian não separa o apelido:
            // "[[ |x]]" tem destino "|x".
            let (destino, apelido) = match interno.split_once('|') {
                Some((d, a)) if !d.trim().is_empty() => (d, Some(a.to_string())),
                _ => (interno.as_str(), None),
            };
            // Em tabelas o "|" vem escapado: "[[Nota\|apelido]]".
            let destino = destino.strip_suffix('\\').unwrap_or(destino).trim();
            return Some((k + 2, destino.to_string(), apelido));
        }
        k += 1;
    }
    None
}

/// Link Markdown lido: posições e destino ainda sem decodificar.
struct LinkLido {
    fim_texto: usize,
    destino_inicio: usize,
    destino_fim: usize,
    destino: String,
    fim: usize,
}

/// Link Markdown "[texto](destino "título")" que começa em `inicio` ("[").
fn link_markdown(chars: &[char], mascara: &[bool], inicio: usize) -> Option<LinkLido> {
    let n = chars.len();
    // Colchete de fechamento do texto, com aninhamento e escapes; colchetes dentro de código
    // inline não contam.
    let mut profundidade = 0usize;
    let mut k = inicio + 1;
    let fim_texto = loop {
        let c = *chars.get(k)?;
        if mascara[k] {
            k += 1;
            continue;
        }
        match c {
            '\\' => k += 1,
            '[' => profundidade += 1,
            ']' if profundidade == 0 => break k,
            ']' => profundidade -= 1,
            _ => {}
        }
        k += 1;
    };
    if chars.get(fim_texto + 1) != Some(&'(') {
        return None;
    }
    let pular_espacos = |mut p: usize| {
        while p < n && (chars[p] == ' ' || chars[p] == '\t') {
            p += 1;
        }
        p
    };
    let mut p = pular_espacos(fim_texto + 2);
    let (destino_inicio, destino_fim, destino);
    if chars.get(p) == Some(&'<') {
        let q = (p + 1..n).find(|&q| chars[q] == '>' || chars[q] == '<')?;
        if chars[q] != '>' {
            return None;
        }
        destino_inicio = p;
        destino_fim = q + 1;
        destino = chars[p + 1..q].iter().collect::<String>();
        p = q + 1;
    } else {
        let inicio_destino = p;
        let mut parenteses = 0usize;
        while p < n {
            let c = chars[p];
            if c.is_whitespace() || c.is_control() {
                break;
            }
            if c == '\\' && p + 1 < n {
                p += 2;
                continue;
            }
            if c == '(' {
                parenteses += 1;
            } else if c == ')' {
                if parenteses == 0 {
                    break;
                }
                parenteses -= 1;
            }
            p += 1;
        }
        destino_inicio = inicio_destino;
        destino_fim = p;
        destino = desescapar(&chars[inicio_destino..p]);
    }
    p = pular_espacos(p);
    if let Some(&abre) = chars.get(p).filter(|c| matches!(**c, '"' | '\'' | '(')) {
        // Título opcional, só depois de um espaço.
        if p == destino_fim {
            return None;
        }
        let fecha = if abre == '(' { ')' } else { abre };
        let q = (p + 1..n).find(|&q| chars[q] == fecha && chars[q - 1] != '\\')?;
        p = pular_espacos(q + 1);
    }
    if chars.get(p) != Some(&')') {
        return None;
    }
    Some(LinkLido {
        fim_texto,
        destino_inicio,
        destino_fim,
        destino,
        fim: p + 1,
    })
}

/// Tira a barra dos escapes de pontuação ASCII ("\(" vira "(").
fn desescapar(chars: &[char]) -> String {
    let mut saida = String::new();
    let mut i = 0;
    while i < chars.len() {
        if chars[i] == '\\' && chars.get(i + 1).is_some_and(|c| c.is_ascii_punctuation()) {
            i += 1;
        }
        saida.push(chars[i]);
        i += 1;
    }
    saida
}

/// Destino do link Markdown como o MetadataCache guarda. None quando o Obsidian não o registra:
/// vazio, com ":" (ele trata como URL: "https:", "C:\", "arq.ts:20", "nota.md#a:b"), a não ser
/// que comece com "./" ou "../", ou com %XX inválido.
fn destino_markdown(destino: &str) -> Option<String> {
    let destino = destino.trim();
    if destino.is_empty() {
        return None;
    }
    if destino.contains(':') && !destino.starts_with("./") && !destino.starts_with("../") {
        return None;
    }
    decodificar_uri(destino)
}

/// Decodifica %XX como o `decodeURI` do JavaScript: os reservados (;/?:@&=+$,#) ficam como estão
/// e "%" sem dois hexadecimais ou bytes que não formam UTF-8 dão None (o `decodeURI` lança erro).
fn decodificar_uri(texto: &str) -> Option<String> {
    const RESERVADOS: &[u8] = b";/?:@&=+$,#";
    let bytes = texto.as_bytes();
    let hex = |i: usize| -> Option<u8> {
        let par = bytes.get(i..i + 2)?;
        if !par.iter().all(u8::is_ascii_hexdigit) {
            return None;
        }
        u8::from_str_radix(std::str::from_utf8(par).ok()?, 16).ok()
    };
    let mut saida = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] != b'%' {
            saida.push(bytes[i]);
            i += 1;
            continue;
        }
        let primeiro = hex(i + 1)?;
        if primeiro < 0x80 {
            if RESERVADOS.contains(&primeiro) {
                saida.extend_from_slice(&bytes[i..i + 3]);
            } else {
                saida.push(primeiro);
            }
            i += 3;
            continue;
        }
        // Caractere de vários bytes: todos precisam vir como %XX e formar UTF-8 válido.
        let tamanho = match primeiro {
            0xC0..=0xDF => 2,
            0xE0..=0xEF => 3,
            0xF0..=0xF7 => 4,
            _ => return None,
        };
        let mut sequencia = vec![primeiro];
        for k in 1..tamanho {
            let p = i + 3 * k;
            if bytes.get(p) != Some(&b'%') {
                return None;
            }
            sequencia.push(hex(p + 1)?);
        }
        saida.extend_from_slice(std::str::from_utf8(&sequencia).ok()?.as_bytes());
        i += 3 * tamanho;
    }
    String::from_utf8(saida).ok()
}

/// Caractere que pode fazer parte de uma tag. Além da pontuação ASCII, ficam de fora os blocos
/// Unicode de pontuação geral (U+2000–U+206F) e pontuação suplementar (U+2E00–U+2E7F), como no
/// Obsidian.
fn eh_char_tag(c: char) -> bool {
    !(c.is_whitespace()
        || "!\"#$%&'()*+,.:;<=>?@[\\]^`{|}~".contains(c)
        || ('\u{2000}'..='\u{206F}').contains(&c)
        || ('\u{2E00}'..='\u{2E7F}').contains(&c))
}

/// Uma tag pode começar em `j`: no começo da linha, depois de espaço, logo depois de código
/// inline, HTML, comentário ou link, ou depois de um delimitador de ênfase que fecha mais adiante
/// ("**#tag**", "_#tag_", "~~#tag~~", "==#tag==", "[#tag]"), como o Obsidian, que lê a tag no
/// começo de um trecho de texto.
fn comeco_de_tag(chars: &[char], mascara: &[bool], fins: &[usize], j: usize) -> bool {
    if j == 0 {
        return true;
    }
    let barras = |fim: usize| {
        chars[..fim]
            .iter()
            .rev()
            .take_while(|c| **c == '\\')
            .count()
    };
    match barras(j) {
        // "\#tag": o "#" está escapado.
        b if b % 2 == 1 => return false,
        // "\\#tag": a barra escapada termina um trecho de texto.
        b if b > 0 => return true,
        _ => {}
    }
    // "\$#tag": depois de um escape também começa outro trecho.
    if j >= 2 && chars[j - 1].is_ascii_punctuation() && barras(j - 1) % 2 == 1 {
        return true;
    }
    if chars[j - 1].is_whitespace() || mascara[j - 1] || fins.contains(&j) {
        return true;
    }
    let anterior = chars[j - 1];
    let depois = &chars[j + 1..];
    match anterior {
        '*' | '_' => depois.contains(&anterior),
        // "[[#..." é a abertura de um wikilink que não fechou, não um colchete solto.
        '[' => (j < 2 || chars[j - 2] != '[') && depois.contains(&']'),
        '~' | '=' => {
            j >= 2
                && chars[j - 2] == anterior
                && depois
                    .windows(2)
                    .any(|w| w[0] == anterior && w[1] == anterior)
        }
        _ => false,
    }
}

/// Há antes de `j` um "_" que abre ênfase: no começo de palavra e antes de algo que não é espaço.
fn abre_sublinhado_antes(chars: &[char], j: usize) -> bool {
    (0..j).any(|i| {
        chars[i] == '_'
            && (i == 0 || !chars[i - 1].is_alphanumeric())
            && !chars[i + 1].is_whitespace()
    })
}

/// Extrai as tags da linha, fora das regiões excluídas.
fn extrair_tags(
    chars: &[char],
    mascara: &[bool],
    regioes: &Regioes,
    linha: usize,
    meta: &mut MetadadosNota,
) {
    let excluidas = &regioes.excluidas;
    let fora = |k: usize| !mascara[k] && !excluidas.iter().any(|(a, b)| (*a..*b).contains(&k));
    let n = chars.len();
    let mut j = 0;
    while j < n {
        if chars[j] != '#' || !fora(j) || !comeco_de_tag(chars, mascara, &regioes.fins, j) {
            j += 1;
            continue;
        }
        let mut k = j + 1;
        while k < n && fora(k) && eh_char_tag(chars[k]) {
            k += 1;
        }
        // "_texto #tag_": o "_" final fecha a ênfase aberta antes e não faz parte da tag.
        let mut fim = k;
        if chars[k - 1] == '_' && abre_sublinhado_antes(chars, j) {
            while fim > j + 1 && chars[fim - 1] == '_' {
                fim -= 1;
            }
        }
        let corpo = &chars[j + 1..fim];
        // Decisão AIE-115 (paridade com o MetadataCache do Obsidian): só descartamos tags
        // compostas exclusivamente por dígitos ASCII (ex.: "#123"). Códigos com forma de cor
        // hexadecimal que contenham letras (ex.: "#1b1815", "#fff") em texto livre também são
        // indexados como tag pelo Obsidian; filtrá-los quebraria a paridade 0-diferenças com o
        // oráculo `obsidian-ai-vault-search` / `tests/oraculo.rs`. Dentro de código inline,
        // blocos cercados ou atributos HTML eles já ficam mascarados e não entram como tag.
        if !corpo.is_empty() && !corpo.iter().all(|c| c.is_ascii_digit()) {
            meta.tags.push(TagNota {
                tag: chars[j..fim].iter().collect(),
                linha,
            });
        }
        j = k.max(j + 1);
    }
}

/// Identificador de bloco no fim da linha: "^id" sozinho ou depois de espaço.
fn bloco_da_linha(chars: &[char], mascara: &[bool]) -> Option<String> {
    let mut fim = chars.len();
    while fim > 0 && chars[fim - 1].is_whitespace() {
        fim -= 1;
    }
    let circunflexo = chars[..fim].iter().rposition(|c| *c == '^')?;
    if mascara[circunflexo] {
        return None;
    }
    let id = &chars[circunflexo + 1..fim];
    if id.is_empty() || !id.iter().all(|c| c.is_ascii_alphanumeric() || *c == '-') {
        return None;
    }
    if circunflexo > 0 && !chars[circunflexo - 1].is_whitespace() {
        return None;
    }
    Some(id.iter().collect())
}

#[cfg(test)]
mod testes {
    use super::*;
    use serde_json::json;

    #[test]
    fn frontmatter_valido_vira_mapa_na_ordem_do_yaml() {
        let meta = analisar_nota(
            "---\ntitulo: Exemplo\ncriado: 2024-03-05\nvazio:\nup: \"[[Pai|o pai]]\"\n---\nCorpo",
        );
        let fm = meta.frontmatter.expect("frontmatter");
        let chaves: Vec<&String> = fm.keys().collect();
        assert_eq!(chaves, ["titulo", "criado", "vazio", "up"]);
        assert_eq!(fm["titulo"], json!("Exemplo"));
        assert_eq!(fm["criado"], json!("2024-03-05"));
        assert_eq!(fm["vazio"], Value::Null);
        assert_eq!(meta.fim_frontmatter, Some(5));
        assert_eq!(
            meta.links_frontmatter,
            vec![LinkFrontmatter {
                link: "Pai".into(),
                chave: "up".into()
            }]
        );
    }

    #[test]
    fn frontmatter_invalido_da_none_mas_guarda_o_fechamento() {
        let meta = analisar_nota("---\nchave: [sem fechar\n---\nCorpo");
        assert_eq!(meta.frontmatter, None);
        assert_eq!(meta.fim_frontmatter, Some(2));
    }

    #[test]
    fn frontmatter_que_nao_e_mapa_da_none() {
        let meta = analisar_nota("---\n- a\n- b\n---\n");
        assert_eq!(meta.frontmatter, None);
    }

    #[test]
    fn frontmatter_sem_fechamento_nao_existe() {
        let meta = analisar_nota("---\ntitulo: X\nCorpo sem fim");
        assert_eq!(meta.frontmatter, None);
        assert_eq!(meta.fim_frontmatter, None);
    }

    #[test]
    fn frontmatter_so_na_primeira_linha() {
        let meta = analisar_nota("\n---\ntitulo: X\n---\n");
        assert_eq!(meta.frontmatter, None);
        assert_eq!(meta.fim_frontmatter, None);
    }

    #[test]
    fn frontmatter_com_bom_e_espacos_a_direita() {
        let meta = analisar_nota("\u{FEFF}--- \r\ntitulo: X\r\n---  \r\nCorpo");
        assert_eq!(meta.frontmatter.expect("frontmatter")["titulo"], json!("X"));
        assert_eq!(meta.fim_frontmatter, Some(2));
    }

    #[test]
    fn frontmatter_com_lista_de_tags() {
        let meta = analisar_nota("---\ntags:\n  - alfa\n  - beta/gama\n---\n");
        let fm = meta.frontmatter.expect("frontmatter");
        assert_eq!(fm["tags"], json!(["alfa", "beta/gama"]));
    }

    #[test]
    fn frontmatter_com_valores_numericos() {
        let meta = analisar_nota("---\nversao: 3\npeso: 1.5\n42: resposta\n---\n");
        let fm = meta.frontmatter.expect("frontmatter");
        assert_eq!(fm["versao"], json!(3));
        assert!(fm["versao"].is_i64());
        assert_eq!(fm["peso"], json!(1.5));
        assert_eq!(fm["42"], json!("resposta"));
    }

    #[test]
    fn links_do_frontmatter_em_listas() {
        let meta = analisar_nota(
            "---\nrelacionados:\n  - \"[[Um]]\"\n  - \"[[Pasta/Dois#Parte|apelido]]\"\nup: [[Solto]]\n---\n",
        );
        assert_eq!(
            meta.links_frontmatter,
            vec![
                LinkFrontmatter {
                    link: "Um".into(),
                    chave: "relacionados".into()
                },
                LinkFrontmatter {
                    link: "Pasta/Dois#Parte".into(),
                    chave: "relacionados".into()
                },
            ]
        );
        // Sem aspas, o YAML lê [[Solto]] como lista dentro de lista: não é wikilink.
        assert_eq!(
            meta.frontmatter.expect("frontmatter")["up"],
            json!([["Solto"]])
        );
    }

    // ---- Corpo ----

    fn tags(texto: &str) -> Vec<String> {
        analisar_nota(texto)
            .tags
            .into_iter()
            .map(|t| t.tag)
            .collect()
    }

    fn links(texto: &str) -> Vec<String> {
        analisar_nota(texto)
            .links
            .into_iter()
            .map(|l| l.link)
            .collect()
    }

    fn titulos(texto: &str) -> Vec<(u8, String, usize)> {
        analisar_nota(texto)
            .cabecalhos
            .into_iter()
            .map(|c| (c.nivel, c.titulo, c.linha))
            .collect()
    }

    const NOTA_BDD: &str =
        "---\ntags: [a, b/c]\nup: \"[[Pai]]\"\n---\n# Título\nTexto com #tag1 e [[Outra]].\n";

    #[test]
    fn cenario_bdd_corpo_com_linhas_reais() {
        let meta = analisar_nota(NOTA_BDD);
        assert_eq!(meta.fim_frontmatter, Some(3));
        assert_eq!(
            meta.cabecalhos,
            vec![Cabecalho {
                nivel: 1,
                titulo: "Título".into(),
                linha: 4
            }]
        );
        assert_eq!(
            meta.tags,
            vec![TagNota {
                tag: "#tag1".into(),
                linha: 5
            }]
        );
        assert_eq!(
            meta.links,
            vec![LinkNota {
                link: "Outra".into(),
                original: "[[Outra]]".into(),
                exibicao: None,
                linha: 5
            }]
        );
        assert!(meta.embeds.is_empty());
    }

    #[test]
    fn bloco_cercado_exclui_o_conteudo() {
        let texto = "antes #fora\n```js\n# Não\n#dentro [[Nao]]\n```\ndepois #fim";
        assert_eq!(tags(texto), ["#fora", "#fim"]);
        assert!(links(texto).is_empty());
        assert!(titulos(texto).is_empty());
        // Til, recuo de até 3 espaços e fechamento com mais caracteres.
        assert_eq!(tags("   ~~~\n#dentro\n~~~~~\n#fora"), ["#fora"]);
        // Fechamento com menos caracteres não fecha; sem fechamento vai até o fim.
        assert!(tags("````\n#a\n```\n#b").is_empty());
    }

    #[test]
    fn cerca_com_quatro_espacos_ou_duas_crases_nao_abre_bloco() {
        assert_eq!(tags("    ```\n#vale\n    ```"), ["#vale"]);
        assert_eq!(tags("``\n#vale"), ["#vale"]);
    }

    #[test]
    fn codigo_inline_exclui_o_conteudo() {
        assert_eq!(tags("um `#nao [[Nao]]` e #sim"), ["#sim"]);
        assert!(links("``tem ` crase [[Nao]]`` fim").is_empty());
        assert_eq!(links("`aberto sem fechar [[Sim]]"), ["Sim"]);
    }

    #[test]
    fn comentarios_nao_excluem_tags_nem_links() {
        // Como no MetadataCache: o que está entre %% continua contando para tags e links.
        let texto = "a %%#colada\n[[Um]]\n# Titulo%% #sim\n%% #dentro %% [[Dois]]";
        assert_eq!(tags(texto), ["#sim", "#dentro"]);
        assert_eq!(links(texto), ["Um", "Dois"]);
        // Comentário que abre no meio da linha não esconde o cabeçalho seguinte.
        assert_eq!(titulos(texto), [(1, "Titulo%% #sim".to_string(), 2)]);
        assert_eq!(tags("um % #sim %"), ["#sim"]);
    }

    #[test]
    fn bloco_de_comentario_esconde_cabecalhos_e_blocos() {
        let meta = analisar_nota("%%\n# Escondido\n#tag [[Link]] ^bloco\n%%\n# Visivel\nfim ^b2");
        assert_eq!(
            meta.cabecalhos
                .iter()
                .map(|c| c.titulo.as_str())
                .collect::<Vec<_>>(),
            ["Visivel"]
        );
        assert_eq!(meta.tags.len(), 1);
        assert_eq!(meta.links.len(), 1);
        assert_eq!(
            meta.blocos,
            vec![BlocoNota {
                id: "b2".into(),
                linha: 5
            }]
        );
        // Linha que começa com "%%" sem fechar abre o bloco até a linha com o próximo "%%".
        assert!(titulos("%% nota\n# Escondido\n%%").is_empty());
    }

    #[test]
    fn matematica_exclui_o_conteudo() {
        assert_eq!(tags("$$\n#nao\n$$\n#sim $$#nao$$"), ["#sim"]);
        assert_eq!(tags("custa $5 #sim"), ["#sim"]);
    }

    #[test]
    fn cabecalhos_atx() {
        assert_eq!(
            titulos("# Um\n   ## Dois ##\n###### Seis #nao-fecho#\n#\tTab"),
            [
                (1, "Um".to_string(), 0),
                (2, "Dois".to_string(), 1),
                (6, "Seis #nao-fecho#".to_string(), 2),
                (1, "Tab".to_string(), 3),
            ]
        );
    }

    #[test]
    fn linhas_que_nao_sao_cabecalho() {
        assert!(titulos("#\n#Colado\n####### Sete\n    # Recuado\n#   ").is_empty());
        // "#Colado" é tag, não cabeçalho; "# Título" não é tag.
        assert_eq!(tags("#Colado\n# Título"), ["#Colado"]);
    }

    #[test]
    fn tags_validas() {
        assert_eq!(
            tags("#inicio meio #projeto/sub-item_2 #ação\t#2024a #tag, fim #ponto."),
            [
                "#inicio",
                "#projeto/sub-item_2",
                "#ação",
                "#2024a",
                "#tag",
                "#ponto"
            ]
        );
        let meta = analisar_nota("x\n\n  #linha2");
        assert_eq!(
            meta.tags,
            vec![TagNota {
                tag: "#linha2".into(),
                linha: 2
            }]
        );
    }

    #[test]
    fn tags_invalidas() {
        assert!(
            tags("#123 a#colado [[Nota#Seção]] https://x.com/#ancora \\#escapado ## #! #")
                .is_empty()
        );
        assert!(tags("[[Nota #Seção]] [txt](Nota.md#parte)").is_empty());
    }

    #[test]
    fn wikilinks_e_embeds() {
        let meta = analisar_nota(
            "Veja [[ Pasta/Nota#Seção|o apelido ]] e ![[imagem.png]] e [[Nota#^bloco]]",
        );
        assert_eq!(
            meta.links,
            vec![
                LinkNota {
                    link: "Pasta/Nota#Seção".into(),
                    original: "[[ Pasta/Nota#Seção|o apelido ]]".into(),
                    exibicao: Some("o apelido ".into()),
                    linha: 0
                },
                LinkNota {
                    link: "Nota#^bloco".into(),
                    original: "[[Nota#^bloco]]".into(),
                    exibicao: None,
                    linha: 0
                },
            ]
        );
        assert_eq!(
            meta.embeds,
            vec![LinkNota {
                link: "imagem.png".into(),
                original: "![[imagem.png]]".into(),
                exibicao: None,
                linha: 0
            }]
        );
        assert_eq!(links("| [[Nota\\|apelido]] |"), ["Nota"]);
    }

    #[test]
    fn wikilinks_invalidos() {
        assert!(links("[[]] [[sem fechar\n[[quebra\nlinha]] [ [Nao]]").is_empty());
        assert_eq!(links("[[a [[Interno]]"), ["Interno"]);
    }

    #[test]
    fn links_markdown() {
        let meta = analisar_nota(
            "[texto](Pasta/Nota%20X.md) e ![alt](<img com espaço.png>) e [t](Nota%20(1).md \"título\")",
        );
        assert_eq!(
            meta.links,
            vec![
                LinkNota {
                    link: "Pasta/Nota X.md".into(),
                    original: "[texto](Pasta/Nota%20X.md)".into(),
                    exibicao: Some("texto".into()),
                    linha: 0
                },
                LinkNota {
                    link: "Nota (1).md".into(),
                    original: "[t](Nota%20(1).md \"título\")".into(),
                    exibicao: Some("t".into()),
                    linha: 0
                },
            ]
        );
        assert_eq!(
            meta.embeds,
            vec![LinkNota {
                link: "img com espaço.png".into(),
                original: "![alt](<img com espaço.png>)".into(),
                exibicao: Some("alt".into()),
                linha: 0
            }]
        );
        assert_eq!(links("[a](%C3%A1rvore)"), ["árvore"]);
    }

    #[test]
    fn links_markdown_ignorados() {
        let texto = "[a](https://x.com) [b](http://y) [c](mailto:z@w) [d](obsidian://open) \
                     [e](zotero://item) [f]() [g](< >) [h] (Nota) [i](com espaço.md)";
        assert!(links(texto).is_empty());
        assert!(analisar_nota("![x](https://img.png)").embeds.is_empty());
    }

    #[test]
    fn identificadores_de_bloco() {
        let meta = analisar_nota("parágrafo ^abc-1  \n^Solo2\n- item\t^x");
        assert_eq!(
            meta.blocos,
            vec![
                BlocoNota {
                    id: "abc-1".into(),
                    linha: 0
                },
                BlocoNota {
                    id: "Solo2".into(),
                    linha: 1
                },
                BlocoNota {
                    id: "x".into(),
                    linha: 2
                },
            ]
        );
    }

    // ---- Funções derivadas ----

    #[test]
    fn cenario_bdd_funcoes_derivadas() {
        let meta = analisar_nota(NOTA_BDD);
        assert_eq!(meta.tags_todas(), ["a", "b/c", "tag1"]);
        assert_eq!(meta.up(), ["Pai"]);
        assert_eq!(meta.outlinks(), ["Outra"]);
    }

    #[test]
    fn tags_todas_como_o_plugin() {
        let meta = analisar_nota("---\ntags: \"#unica/\"\n---\n#unica #outra/ #Outra");
        assert_eq!(meta.tags_todas(), ["unica", "outra", "Outra"]);
        let meta = analisar_nota("---\ntags: [7, null, \"\", x]\n---\n");
        assert_eq!(meta.tags_todas(), ["7", "x"]);
        assert!(analisar_nota("sem nada").tags_todas().is_empty());
    }

    #[test]
    fn up_como_o_plugin() {
        let meta = analisar_nota(
            "---\nup:\n  - \"[[ Pai A#Seção|x]]\"\n  - \"[[Pai B]] e [[Pai C^b]]\"\n  - sem link\n---\n",
        );
        assert_eq!(meta.up(), ["Pai A", "Pai B", "Pai C"]);
        // Sem aspas o YAML gera lista aninhada, que o plugin ignora.
        assert!(analisar_nota("---\nup: [[Pai]]\n---\n").up().is_empty());
    }

    #[test]
    fn outlinks_ignoram_embeds_e_subcaminhos() {
        let meta = analisar_nota(
            "---\nup: \"[[Pai]]\"\n---\n[[A#x]] [[A^y]] ![[B]] [c](C.md#z) [[A]] [[#Local]]",
        );
        assert_eq!(meta.outlinks(), ["A", "C.md", ""]);
    }

    #[test]
    fn aliases_lista_texto_ou_alias() {
        let meta = analisar_nota("---\naliases: [Um, Dois]\nalias: Tres\n---\n");
        assert_eq!(meta.aliases(), ["Um", "Dois"]);
        let meta = analisar_nota("---\naliases: Um, Dois\n---\n");
        assert_eq!(meta.aliases(), ["Um", "Dois"]);
        let meta = analisar_nota("---\nalias: Tres\n---\n");
        assert_eq!(meta.aliases(), ["Tres"]);
        assert!(analisar_nota("x").aliases().is_empty());
    }

    // ---- Paridade com o MetadataCache (padrões achados pelo teste de oráculo) ----

    #[test]
    fn frontmatter_bloco_literal_guarda_a_quebra_final() {
        let meta = analisar_nota("---\nendereco: |\n  https://exemplo.test/a\n---\n");
        assert_eq!(
            meta.frontmatter.expect("frontmatter")["endereco"],
            json!("https://exemplo.test/a\n")
        );
    }

    #[test]
    fn link_markdown_com_dois_pontos_e_url() {
        let texto = "[a](pasta/arq.ts:20) [b](C:/x/y.ts) [c](C:\\x\\y.ts) [d](nota.md#a:b) \
                     [e](/p/1:2) [f](../p/arq.ts:3) [g](./q:r) [h](arq.md)";
        assert_eq!(links(texto), ["../p/arq.ts:3", "./q:r", "arq.md"]);
        assert!(analisar_nota("![x](img.png:3)").embeds.is_empty());
    }

    #[test]
    fn link_markdown_decodifica_como_decode_uri() {
        assert_eq!(links("[a](x%3Ay%2Fz%23w%25v%20u)"), ["x%3Ay%2Fz%23w%v u"]);
        // %XX inválido: o decodeURI lança erro e o Obsidian não registra o link.
        assert!(links("[a](x%E9y) [b](x%zzy) [c](a%C3%A9%2)").is_empty());
        assert_eq!(links("[a](%C3%A9)"), ["é"]);
    }

    #[test]
    fn wikilink_com_destino_vazio_ou_so_apelido() {
        assert_eq!(links("[[ ]] [[ |x]] [[]] [[  #  ]]"), ["", "|x", "#"]);
        assert_eq!(links("[[ a | b ]]"), ["a"]);
    }

    #[test]
    fn tag_logo_depois_de_delimitador_ou_construcao() {
        assert_eq!(
            tags("**#a** _#b_ ==#c== ~~#d~~ [#e] x**#f** `c`#g [[A]]#h [t](x)#i"),
            ["#a", "#b", "#c", "#d", "#e", "#f", "#g", "#h", "#i"]
        );
        // Delimitador que não fecha na linha não abre trecho.
        for texto in [
            "a **#k", "a *#p", "a ==#m", "a ~~#n", "a [[#z", "a ]#w", "(#c)", "x#h",
        ] {
            assert!(tags(texto).is_empty(), "{texto}");
        }
        assert_eq!(tags("a \\$#x b \\\\#y \\#z"), ["#x", "#y"]);
        // "_" final só sai quando fecha uma ênfase aberta antes.
        assert_eq!(tags("_texto #um_ fim"), ["#um"]);
        assert_eq!(tags("__x #dois__"), ["#dois"]);
        assert_eq!(tags("_x #tres_y_"), ["#tres_y"]);
        assert_eq!(tags("#quatro_ fim"), ["#quatro_"]);
        assert_eq!(tags("*x #cinco_*"), ["#cinco_"]);
        assert_eq!(tags("a #seis_"), ["#seis_"]);
    }

    #[test]
    fn html_exclui_tags_e_links() {
        let texto = "<div style=\"cor #abc\">\n#dentro [[L]]\n</div>\n\n#fora";
        assert_eq!(tags(texto), ["#fora"]);
        assert!(links(texto).is_empty());
        assert_eq!(
            tags("texto <span style=\"a #x\">b #z</span> #y <!-- #w -->"),
            ["#z", "#y"]
        );
        // Tag qualquer sozinha na linha não interrompe parágrafo.
        assert_eq!(tags("texto\n<span>\n#x"), ["#x"]);
        assert_eq!(tags("<custom>\n#x\n\n#y"), ["#y"]);
        assert_eq!(tags("<!--\n#x\n-->\n#y"), ["#y"]);
        assert_eq!(tags("<script>\n#x\n\n#z\n</script>\n#y"), ["#y"]);
    }

    #[test]
    fn cerca_dentro_de_lista_e_citacao() {
        assert_eq!(
            tags("1. a\n   - b\n     ```\n     #x\n     ```\n#y"),
            ["#y"]
        );
        assert_eq!(tags("- ```\n  #x\n  ```\n#y"), ["#y"]);
        assert_eq!(tags("> ```\n> #x\n> ```\n#y"), ["#y"]);
        // Linha menos recuada não fecha a cerca do item de lista.
        assert!(tags("- a\n  ```\n  #x\n```\n#y").is_empty());
        assert_eq!(tags("- a\nb\n    ```\n#x\n    ```\n#y"), ["#y"]);
    }

    #[test]
    fn codigo_indentado_exclui_o_conteudo() {
        let texto = "texto\n\n    #x [[L]]\n#y";
        assert_eq!(tags(texto), ["#y"]);
        assert!(links(texto).is_empty());
        // Continuação de parágrafo e conteúdo de item de lista não são código.
        assert_eq!(tags("texto\n    #x"), ["#x"]);
        assert_eq!(tags("- a\n\n    #x\n#y"), ["#x", "#y"]);
        assert_eq!(tags("- a\n\n      #x\n#y"), ["#y"]);
        assert_eq!(tags("# T\n    #x\n#y"), ["#y"]);
    }

    #[test]
    fn matematica_inline() {
        assert_eq!(tags("a $x #y$ #z"), ["#z"]);
        assert_eq!(tags("a $5 e $6 #x"), ["#x"]);
        assert_eq!(tags("a $ #x $ #y"), ["#x", "#y"]);
        assert_eq!(tags("a $#x$#y"), ["#y"]);
        assert_eq!(tags("a $x$5 #y $z$ #w"), ["#w"]);
    }

    #[test]
    fn o_que_comeca_primeiro_vale() {
        let meta = analisar_nota("[[a `b]] c` #t");
        assert_eq!(meta.links[0].link, "a `b");
        assert_eq!(meta.tags[0].tag, "#t");
        assert!(links("`x [[a` b]]").is_empty());
        assert_eq!(
            links("[[#`codigo`]] [[a $$b$$ c]]"),
            ["#`codigo`", "a $$b$$ c"]
        );
        assert_eq!(links("[t](`x`) [u](a-<b>.md)"), ["`x`", "a-<b>.md"]);
    }

    #[test]
    fn cor_hexadecimal_segue_paridade_com_obsidian() {
        // Texto livre: o MetadataCache do Obsidian trata "#1b1815" como tag (tem letras),
        // enquanto "#123456" (só dígitos) não é tag.
        assert_eq!(tags("Cor #1b1815 e número #123456"), ["#1b1815"]);
        // Em código inline, bloco cercado ou atributo HTML, não vira tag.
        assert!(tags("Cor `#1b1815` e <span style=\"color: #1b1815\">x</span>").is_empty());
        assert!(tags("```css\n--bg: #1b1815;\n```").is_empty());
    }

    #[test]
    fn nao_sao_identificadores_de_bloco() {
        let meta = analisar_nota("colado^abc\n^a_b\n^abc fim\n`^cod`\n^");
        assert!(meta.blocos.is_empty());
    }
}
