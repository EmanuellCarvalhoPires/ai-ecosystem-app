//! Temas, trechos CSS e escolha de aparência do app (M10).

use std::collections::BTreeMap;
use std::fs;
use std::io::ErrorKind;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use crate::erros::{ErroNucleo, Resultado};
use crate::pastas::{
    garantir_pasta, gravar_atomico, ARQUIVO_APARENCIA, PASTA_TEMAS, PASTA_TRECHOS,
};

/// Id do tema padrão.
pub const TEMA_PADRAO: &str = "areia";
/// Tamanho máximo do theme.css de um tema.
pub const LIMITE_TEMA_BYTES: usize = 512 * 1024;
/// Tamanho máximo de um trecho CSS.
pub const LIMITE_TRECHO_BYTES: usize = 128 * 1024;
/// Ids dos temas incluídos no app, na ordem em que aparecem na lista.
pub const IDS_INCLUIDOS: [&str; 4] = ["areia", "salvia", "azul-suave", "lavanda"];

fn tema_padrao() -> String {
    TEMA_PADRAO.to_string()
}

/// Modo de cores escolhido pelo usuário.
#[derive(Debug, Clone, PartialEq, Eq, Copy, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ModoTema {
    /// Segue o modo do Windows.
    #[default]
    Sistema,
    Claro,
    Escuro,
}

/// Escolha de aparência guardada em `aparencia.json`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Aparencia {
    #[serde(default = "tema_padrao")]
    pub tema: String,
    #[serde(default)]
    pub modo: ModoTema,
    /// Nomes dos arquivos dos trechos CSS ligados, na ordem de aplicação.
    #[serde(default)]
    pub trechos_ativos: Vec<String>,
}

impl Default for Aparencia {
    fn default() -> Self {
        Self {
            tema: tema_padrao(),
            modo: ModoTema::Sistema,
            trechos_ativos: Vec::new(),
        }
    }
}

/// Conteúdo do manifest.json de um tema.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ManifestoTema {
    pub nome: String,
    #[serde(default)]
    pub autor: String,
    #[serde(default)]
    pub versao: String,
    /// Modos que o tema define: "claro" e/ou "escuro".
    pub modos: Vec<String>,
    #[serde(default)]
    pub descricao: String,
}

/// De onde vem o tema.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum OrigemTema {
    /// Tema padrão do app (Areia).
    Padrao,
    /// Tema embutido no app.
    Incluido,
    /// Tema instalado na pasta de dados.
    Instalado,
}

/// Tema da lista, com as três cores da amostra de cada modo (fundo, destaque suave e destaque).
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct TemaListado {
    pub id: String,
    pub manifesto: ManifestoTema,
    pub origem: OrigemTema,
    pub amostra_claro: Vec<String>,
    pub amostra_escuro: Vec<String>,
}

/// Pasta de tema que não pôde ser usada, com o motivo.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct TemaIgnorado {
    pub pasta: String,
    pub motivo: String,
}

/// Temas disponíveis e pastas ignoradas.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct ListaTemas {
    pub temas: Vec<TemaListado>,
    pub ignorados: Vec<TemaIgnorado>,
}

/// Variáveis CSS de um tema, sem o prefixo `--` nas chaves (por exemplo, `bg`).
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct VariaveisTema {
    pub comuns: BTreeMap<String, String>,
    pub claro: BTreeMap<String, String>,
    pub escuro: BTreeMap<String, String>,
}

/// Tema criado no editor visual.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct NovoTema {
    pub nome: String,
    #[serde(default)]
    pub autor: String,
    #[serde(default)]
    pub comuns: BTreeMap<String, String>,
    #[serde(default)]
    pub claro: BTreeMap<String, String>,
    #[serde(default)]
    pub escuro: BTreeMap<String, String>,
}

/// Trecho CSS ligado, pronto para a interface aplicar.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct TrechoCss {
    pub nome: String,
    pub css: String,
}

/// Trecho CSS da pasta de trechos, com o estado de uso.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Trecho {
    pub nome: String,
    pub ativo: bool,
    pub tamanho_bytes: u64,
    pub erro: Option<String>,
}

/// Tudo o que a interface precisa para aplicar a aparência.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct AparenciaAtiva {
    pub aparencia: Aparencia,
    pub css_tema: String,
    pub trechos: Vec<TrechoCss>,
}

/// Troca cada comentário `/* ... */` por um espaço. Comentário sem fim descarta o resto do texto.
fn remover_comentarios(css: &str) -> String {
    let mut saida = String::with_capacity(css.len());
    let mut resto = css;
    while let Some(inicio) = resto.find("/*") {
        saida.push_str(&resto[..inicio]);
        saida.push(' ');
        let depois = &resto[inicio + 2..];
        match depois.find("*/") {
            Some(fim) => resto = &depois[fim + 2..],
            None => return saida,
        }
    }
    saida.push_str(resto);
    saida
}

/// Divide o corpo de um bloco em declarações, separando só nos `;` fora de parênteses e aspas.
fn dividir_declaracoes(corpo: &str) -> Vec<&str> {
    let mut partes = Vec::new();
    let mut inicio = 0;
    let mut parenteses = 0usize;
    let mut aspas: Option<char> = None;
    for (i, c) in corpo.char_indices() {
        match aspas {
            Some(abertura) => {
                if c == abertura {
                    aspas = None;
                }
            }
            None => match c {
                '"' | '\'' => aspas = Some(c),
                '(' => parenteses += 1,
                ')' => parenteses = parenteses.saturating_sub(1),
                ';' if parenteses == 0 => {
                    partes.push(&corpo[inicio..i]);
                    inicio = i + 1;
                }
                _ => {}
            },
        }
    }
    partes.push(&corpo[inicio..]);
    partes
}

/// Lê as variáveis CSS (`--nome: valor;`) dos blocos `:root`, `[data-theme="light"]` e
/// `[data-theme="dark"]` de um CSS. Ignora comentários, blocos `@...` e outros seletores.
/// Se a mesma variável aparecer duas vezes no mesmo grupo, vale a última.
pub fn ler_variaveis(css: &str) -> VariaveisTema {
    let limpo = remover_comentarios(css);
    let mut variaveis = VariaveisTema::default();
    let mut resto = limpo.as_str();
    while let Some(abre) = resto.find('{') {
        // Uma regra `@charset "x";` antes do seletor não faz parte dele.
        let seletor = resto[..abre].rsplit(';').next().unwrap_or("").trim();
        let apos = &resto[abre + 1..];
        let mut profundidade = 1usize;
        let mut fecha = None;
        for (i, c) in apos.char_indices() {
            match c {
                '{' => profundidade += 1,
                '}' => {
                    profundidade -= 1;
                    if profundidade == 0 {
                        fecha = Some(i);
                        break;
                    }
                }
                _ => {}
            }
        }
        let (corpo, proximo) = match fecha {
            Some(i) => (&apos[..i], &apos[i + 1..]),
            None => (apos, ""),
        };
        resto = proximo;
        if seletor.starts_with('@') {
            continue;
        }
        let claro =
            seletor.contains("data-theme=\"light\"") || seletor.contains("data-theme='light'");
        let escuro =
            seletor.contains("data-theme=\"dark\"") || seletor.contains("data-theme='dark'");
        let destino = if claro {
            &mut variaveis.claro
        } else if escuro {
            &mut variaveis.escuro
        } else if seletor == ":root" {
            &mut variaveis.comuns
        } else {
            continue;
        };
        for declaracao in dividir_declaracoes(corpo) {
            let Some(sem_prefixo) = declaracao.trim().strip_prefix("--") else {
                continue;
            };
            let Some((nome, valor)) = sem_prefixo.split_once(':') else {
                continue;
            };
            let (nome, valor) = (nome.trim(), valor.trim());
            if nome.is_empty() || valor.is_empty() {
                continue;
            }
            destino.insert(nome.to_string(), valor.to_string());
        }
    }
    variaveis
}

/// Confere se o CSS é seguro para o app: dentro do limite, sem `@import`, sem `</style` e sem
/// `url(...)` que aponte para a internet. `url(data:...)` e `url(caminho-local)` são aceitos.
pub fn validar_css(css: &str, limite: usize) -> Result<(), String> {
    if css.len() > limite {
        return Err(format!(
            "O arquivo passa do limite de {} KB.",
            limite / 1024
        ));
    }
    // Só letras ASCII mudam, então as posições continuam iguais às do texto original.
    let minusculo = css.to_ascii_lowercase();
    if minusculo.contains("@import") {
        return Err("Temas e trechos não podem usar @import.".to_string());
    }
    if minusculo.contains("</style") {
        return Err("O CSS não pode conter </style>.".to_string());
    }
    let mut resto = minusculo.as_str();
    while let Some(posicao) = resto.find("url(") {
        let conteudo = resto[posicao + 4..]
            .trim_start_matches(|c: char| c.is_whitespace() || c == '"' || c == '\'');
        let remota = ["http:", "https:", "ftp:", "//"]
            .iter()
            .any(|prefixo| conteudo.starts_with(prefixo));
        if remota {
            return Err("Temas e trechos não podem carregar arquivos da internet.".to_string());
        }
        resto = &resto[posicao + 4..];
    }
    Ok(())
}

/// Gera o id de um tema a partir do nome: minúsculas, sem acentos, só `a-z`, `0-9` e `-`.
pub fn slug_tema(nome: &str) -> String {
    let mut slug = String::new();
    for c in nome.to_lowercase().chars() {
        let c = match c {
            'á' | 'à' | 'â' | 'ã' | 'ä' => 'a',
            'é' | 'è' | 'ê' | 'ë' => 'e',
            'í' | 'ì' | 'î' | 'ï' => 'i',
            'ó' | 'ò' | 'ô' | 'õ' | 'ö' => 'o',
            'ú' | 'ù' | 'û' | 'ü' => 'u',
            'ç' => 'c',
            'ñ' => 'n',
            outro => outro,
        };
        if c.is_ascii_lowercase() || c.is_ascii_digit() {
            slug.push(c);
        } else if !slug.ends_with('-') {
            slug.push('-');
        }
    }
    slug.trim_matches('-').to_string()
}

/// Variáveis de cor editáveis em cada modo (valor hexadecimal).
const CORES_DO_MODO: [&str; 15] = [
    "bg",
    "sidebar",
    "surface",
    "border",
    "text",
    "text-muted",
    "accent",
    "accent-hover",
    "on-accent",
    "accent-soft",
    "hover",
    "success",
    "warning",
    "danger",
    "info",
];

/// `#rgb` ou `#rrggbb`.
fn eh_hexadecimal(valor: &str) -> bool {
    match valor.strip_prefix('#') {
        Some(digitos) => {
            (digitos.len() == 3 || digitos.len() == 6)
                && digitos.chars().all(|c| c.is_ascii_hexdigit())
        }
        None => false,
    }
}

fn sombra_valida(valor: &str) -> bool {
    (1..=120).contains(&valor.len())
        && valor.chars().all(|c| {
            c.is_ascii_alphanumeric() || matches!(c, ' ' | '#' | '(' | ')' | ',' | '.' | '%' | '-')
        })
}

fn fonte_valida(valor: &str) -> bool {
    valor == "var(--font-sans)"
        || ((1..=200).contains(&valor.len())
            && valor
                .chars()
                .all(|c| c.is_ascii_alphanumeric() || matches!(c, ' ' | '"' | ',' | '-')))
}

/// `<n>px` com n inteiro de 0 até `maximo`.
fn pixels_validos(valor: &str, maximo: u32) -> bool {
    let Some(numero) = valor.strip_suffix("px") else {
        return false;
    };
    !numero.is_empty()
        && numero.chars().all(|c| c.is_ascii_digit())
        && numero.parse::<u32>().is_ok_and(|n| n <= maximo)
}

/// Número decimal com ponto, entre 0,5 e 3,0.
fn traco_valido(valor: &str) -> bool {
    !valor.is_empty()
        && !valor.ends_with('.')
        && valor.chars().all(|c| c.is_ascii_digit() || c == '.')
        && valor.parse::<f64>().is_ok_and(|n| (0.5..=3.0).contains(&n))
}

/// Confere o valor de uma variável do editor. `escopo` é "modo" (claro ou escuro) ou "comum".
fn validar_variavel(escopo: &str, nome: &str, valor: &str) -> Result<(), String> {
    let valido = match (escopo, nome) {
        ("modo", n) if CORES_DO_MODO.contains(&n) => eh_hexadecimal(valor),
        ("modo", "focus-ring") => eh_hexadecimal(valor) || valor == "var(--accent)",
        ("modo", "shadow-sm" | "shadow-pop") => sombra_valida(valor),
        ("comum", "font-sans" | "font-mono" | "font-note") => fonte_valida(valor),
        ("comum", "radius-sm" | "radius-md" | "radius-lg") => pixels_validos(valor, 32),
        ("comum", "radius-pill") => pixels_validos(valor, 9999),
        ("comum", "icon-stroke") => traco_valido(valor),
        _ => return Err(format!("Variável não editável: --{nome}")),
    };
    if valido {
        Ok(())
    } else {
        Err(format!("Valor inválido para --{nome}: {valor}"))
    }
}

/// Pasta dos trechos CSS (`<pasta_dados>\trechos`); o app a abre no Explorer.
pub fn pasta_trechos(pasta_dados: &Path) -> PathBuf {
    pasta_dados.join(PASTA_TRECHOS)
}

fn pasta_temas(pasta_dados: &Path) -> PathBuf {
    pasta_dados.join(PASTA_TEMAS)
}

/// O arquivo tem extensão `.css`, sem diferenciar maiúsculas.
fn eh_css(nome: &str) -> bool {
    Path::new(nome)
        .extension()
        .is_some_and(|extensao| extensao.eq_ignore_ascii_case("css"))
}

/// Nome de arquivo de trecho: termina em `.css` e não tem separador de pasta nem `:`.
fn nome_de_trecho_valido(nome: &str) -> bool {
    eh_css(nome) && !nome.contains(['/', '\\', ':'])
}

// ---------------------------------------------------------------------------
// Escolha e aparência ativa
// ---------------------------------------------------------------------------

/// Lê a escolha de aparência. Arquivo ausente ou com JSON inválido dá a aparência padrão,
/// sem mexer no arquivo.
pub fn ler_aparencia(pasta_dados: &Path) -> Resultado<Aparencia> {
    let caminho = pasta_dados.join(ARQUIVO_APARENCIA);
    match fs::read(&caminho) {
        Ok(bytes) => Ok(serde_json::from_slice(&bytes).unwrap_or_default()),
        Err(erro) if erro.kind() == ErrorKind::NotFound => Ok(Aparencia::default()),
        Err(erro) => Err(ErroNucleo::arquivo(&caminho)(erro)),
    }
}

/// Grava a escolha de aparência. O tema precisa existir; os trechos ficam só com arquivos `.css`
/// que existem na pasta de trechos, sem repetição. Devolve o que foi gravado.
pub fn gravar_aparencia(pasta_dados: &Path, aparencia: &Aparencia) -> Resultado<Aparencia> {
    let lista = listar_temas(pasta_dados)?;
    if !lista.temas.iter().any(|tema| tema.id == aparencia.tema) {
        return Err(ErroNucleo::Tema(format!(
            "Tema não encontrado: {}",
            aparencia.tema
        )));
    }
    let pasta_dos_trechos = pasta_trechos(pasta_dados);
    let mut trechos_ativos: Vec<String> = Vec::new();
    for nome in &aparencia.trechos_ativos {
        if nome_de_trecho_valido(nome)
            && pasta_dos_trechos.join(nome).is_file()
            && !trechos_ativos.contains(nome)
        {
            trechos_ativos.push(nome.clone());
        }
    }
    let gravada = Aparencia {
        tema: aparencia.tema.clone(),
        modo: aparencia.modo,
        trechos_ativos,
    };
    let json = serde_json::to_vec_pretty(&gravada).map_err(|erro| {
        ErroNucleo::Tema(format!("Não consegui montar o aparencia.json: {erro}"))
    })?;
    garantir_pasta(pasta_dados)?;
    gravar_atomico(&pasta_dados.join(ARQUIVO_APARENCIA), &json)?;
    Ok(gravada)
}

/// Aparência pronta para a interface aplicar: a escolha, o CSS do tema e os trechos ligados que
/// existem e passam na validação. Se o tema escolhido sumiu, usa a Areia (sem gravar).
pub fn aparencia_ativa(pasta_dados: &Path) -> Resultado<AparenciaAtiva> {
    let mut aparencia = ler_aparencia(pasta_dados)?;
    let css_tema = match css_do_tema(pasta_dados, &aparencia.tema) {
        Ok(css) => css,
        Err(ErroNucleo::Tema(_)) => {
            aparencia.tema = tema_padrao();
            css_do_tema(pasta_dados, TEMA_PADRAO)?
        }
        Err(erro) => return Err(erro),
    };
    let pasta_dos_trechos = pasta_trechos(pasta_dados);
    let mut trechos = Vec::new();
    for nome in &aparencia.trechos_ativos {
        if !nome_de_trecho_valido(nome) {
            continue;
        }
        let Ok(css) = fs::read_to_string(pasta_dos_trechos.join(nome)) else {
            continue;
        };
        if validar_css(&css, LIMITE_TRECHO_BYTES).is_ok() {
            trechos.push(TrechoCss {
                nome: nome.clone(),
                css,
            });
        }
    }
    Ok(AparenciaAtiva {
        aparencia,
        css_tema,
        trechos,
    })
}

// ---------------------------------------------------------------------------
// Temas
// ---------------------------------------------------------------------------

/// Manifesto e CSS embutidos de um tema incluído.
fn tema_incluido(id: &str) -> Option<(&'static str, &'static str)> {
    match id {
        "areia" => Some((
            include_str!("../temas/areia/manifest.json"),
            include_str!("../temas/areia/theme.css"),
        )),
        "salvia" => Some((
            include_str!("../temas/salvia/manifest.json"),
            include_str!("../temas/salvia/theme.css"),
        )),
        "azul-suave" => Some((
            include_str!("../temas/azul-suave/manifest.json"),
            include_str!("../temas/azul-suave/theme.css"),
        )),
        "lavanda" => Some((
            include_str!("../temas/lavanda/manifest.json"),
            include_str!("../temas/lavanda/theme.css"),
        )),
        _ => None,
    }
}

/// O id só tem letras minúsculas, números e hífens (impede `..` e barras no caminho da pasta).
fn id_seguro(id: &str) -> bool {
    !id.is_empty() && id == slug_tema(id)
}

/// Confere o conteúdo do manifesto: nome preenchido e modos "claro" e/ou "escuro".
fn validar_manifesto(manifesto: &ManifestoTema) -> Result<(), String> {
    if manifesto.nome.trim().is_empty() {
        return Err("o nome não pode ficar vazio".to_string());
    }
    if manifesto.modos.is_empty() {
        return Err("modos não pode ficar vazio".to_string());
    }
    if let Some(modo) = manifesto
        .modos
        .iter()
        .find(|modo| !matches!(modo.as_str(), "claro" | "escuro"))
    {
        return Err(format!("modo desconhecido: {modo}"));
    }
    Ok(())
}

/// Lê e confere o texto de um manifest.json (aceita BOM UTF-8 no começo).
fn ler_manifesto(texto: &str) -> Result<ManifestoTema, String> {
    let manifesto: ManifestoTema = serde_json::from_str(texto.trim_start_matches('\u{feff}'))
        .map_err(|erro| format!("manifest.json inválido: {erro}"))?;
    validar_manifesto(&manifesto).map_err(|motivo| format!("manifest.json inválido: {motivo}"))?;
    Ok(manifesto)
}

/// Lê o manifesto e o CSS de uma pasta de tema instalado, já validados. O erro é o motivo em português.
fn carregar_pasta_tema(pasta: &Path) -> Result<(ManifestoTema, String), String> {
    let ler = |arquivo: &str| -> Result<String, String> {
        fs::read_to_string(pasta.join(arquivo)).map_err(|erro| {
            if erro.kind() == ErrorKind::NotFound {
                format!("Falta o {arquivo}.")
            } else {
                format!("Não consegui ler o {arquivo}: {erro}")
            }
        })
    };
    let manifesto = ler_manifesto(&ler("manifest.json")?)?;
    let css = ler("theme.css")?;
    validar_css(&css, LIMITE_TEMA_BYTES)?;
    Ok((manifesto, css))
}

/// Manifesto, CSS e origem de um tema (incluído ou instalado).
fn carregar_tema(pasta_dados: &Path, id: &str) -> Resultado<(ManifestoTema, String, OrigemTema)> {
    if let Some((texto_manifesto, css)) = tema_incluido(id) {
        let manifesto = ler_manifesto(texto_manifesto).map_err(ErroNucleo::Tema)?;
        let origem = if id == TEMA_PADRAO {
            OrigemTema::Padrao
        } else {
            OrigemTema::Incluido
        };
        return Ok((manifesto, css.to_string(), origem));
    }
    let nao_encontrado = || ErroNucleo::Tema(format!("Tema não encontrado: {id}"));
    if !id_seguro(id) {
        return Err(nao_encontrado());
    }
    let pasta = pasta_temas(pasta_dados).join(id);
    if !pasta.is_dir() {
        return Err(nao_encontrado());
    }
    let (manifesto, css) = carregar_pasta_tema(&pasta).map_err(ErroNucleo::Tema)?;
    Ok((manifesto, css, OrigemTema::Instalado))
}

/// As três cores da amostra de um modo: fundo, destaque suave e destaque.
fn amostra(cores: &BTreeMap<String, String>) -> Vec<String> {
    ["bg", "accent-soft", "accent"]
        .iter()
        .map(|chave| cores.get(*chave).cloned().unwrap_or_default())
        .collect()
}

fn montar_listado(
    id: &str,
    manifesto: ManifestoTema,
    origem: OrigemTema,
    css: &str,
) -> TemaListado {
    let variaveis = ler_variaveis(css);
    TemaListado {
        id: id.to_string(),
        manifesto,
        origem,
        amostra_claro: amostra(&variaveis.claro),
        amostra_escuro: amostra(&variaveis.escuro),
    }
}

/// Lista os temas incluídos (na ordem fixa) e os instalados (por nome). Pastas de tema que não
/// servem vão para `ignorados`, com o motivo.
pub fn listar_temas(pasta_dados: &Path) -> Resultado<ListaTemas> {
    let mut temas = Vec::new();
    for id in IDS_INCLUIDOS {
        let (manifesto, css, origem) = carregar_tema(pasta_dados, id)?;
        temas.push(montar_listado(id, manifesto, origem, &css));
    }
    let mut instalados = Vec::new();
    let mut ignorados = Vec::new();
    let pasta = pasta_temas(pasta_dados);
    let entradas = match fs::read_dir(&pasta) {
        Ok(entradas) => entradas,
        Err(erro) if erro.kind() == ErrorKind::NotFound => {
            return Ok(ListaTemas { temas, ignorados });
        }
        Err(erro) => return Err(ErroNucleo::arquivo(&pasta)(erro)),
    };
    for entrada in entradas {
        let entrada = entrada.map_err(ErroNucleo::arquivo(&pasta))?;
        let caminho = entrada.path();
        if !caminho.is_dir() {
            continue;
        }
        let nome = entrada.file_name().to_string_lossy().into_owned();
        if IDS_INCLUIDOS.contains(&nome.as_str()) {
            continue;
        }
        if !id_seguro(&nome) {
            ignorados.push(TemaIgnorado {
                pasta: nome,
                motivo: "O nome da pasta só pode ter letras minúsculas, números e hífens."
                    .to_string(),
            });
            continue;
        }
        match carregar_pasta_tema(&caminho) {
            Ok((manifesto, css)) => {
                instalados.push(montar_listado(
                    &nome,
                    manifesto,
                    OrigemTema::Instalado,
                    &css,
                ));
            }
            Err(motivo) => ignorados.push(TemaIgnorado {
                pasta: nome,
                motivo,
            }),
        }
    }
    instalados.sort_by_key(|tema| tema.manifesto.nome.to_lowercase());
    ignorados.sort_by(|a, b| a.pasta.cmp(&b.pasta));
    temas.extend(instalados);
    Ok(ListaTemas { temas, ignorados })
}

/// CSS de um tema: o texto embutido (incluído) ou o theme.css da pasta (instalado).
pub fn css_do_tema(pasta_dados: &Path, id: &str) -> Resultado<String> {
    carregar_tema(pasta_dados, id).map(|(_, css, _)| css)
}

/// Variáveis CSS de um tema, para o editor visual.
pub fn variaveis_do_tema(pasta_dados: &Path, id: &str) -> Resultado<VariaveisTema> {
    Ok(ler_variaveis(&css_do_tema(pasta_dados, id)?))
}

fn erro_nome_sem_letras() -> ErroNucleo {
    ErroNucleo::Tema("O nome do tema precisa ter letras ou números.".to_string())
}

/// Grava theme.css e depois manifest.json (assim, uma falha no meio não deixa um tema pela metade
/// que pareça válido).
fn gravar_arquivos_do_tema(pasta: &Path, manifesto: &[u8], css: &[u8]) -> Resultado<()> {
    garantir_pasta(pasta)?;
    gravar_atomico(&pasta.join("theme.css"), css)?;
    gravar_atomico(&pasta.join("manifest.json"), manifesto)
}

/// Instala um tema a partir de uma pasta com manifest.json e theme.css. Só esses dois arquivos
/// são copiados. Nada é gravado se alguma validação falhar.
pub fn instalar_tema_de_pasta(pasta_dados: &Path, origem: &Path) -> Resultado<TemaListado> {
    let ler = |arquivo: &str| -> Resultado<String> {
        let caminho = origem.join(arquivo);
        match fs::read_to_string(&caminho) {
            Ok(texto) => Ok(texto),
            Err(erro) if erro.kind() == ErrorKind::NotFound => Err(ErroNucleo::Tema(
                "A pasta precisa ter manifest.json e theme.css.".to_string(),
            )),
            Err(erro) => Err(ErroNucleo::arquivo(&caminho)(erro)),
        }
    };
    let texto_manifesto = ler("manifest.json")?;
    let css = ler("theme.css")?;

    let manifesto = ler_manifesto(&texto_manifesto).map_err(ErroNucleo::Tema)?;
    let tamanho_nome = manifesto.nome.trim().chars().count();
    if tamanho_nome > 60 {
        return Err(ErroNucleo::Tema(
            "manifest.json inválido: o nome pode ter no máximo 60 caracteres".to_string(),
        ));
    }
    validar_css(&css, LIMITE_TEMA_BYTES).map_err(ErroNucleo::Tema)?;

    let nome = manifesto.nome.trim();
    let id = slug_tema(nome);
    if id.is_empty() {
        return Err(erro_nome_sem_letras());
    }
    if IDS_INCLUIDOS.contains(&id.as_str()) {
        return Err(ErroNucleo::Tema(format!(
            "O nome \"{nome}\" é de um tema incluído. Renomeie o tema no manifest.json."
        )));
    }
    let pasta = pasta_temas(pasta_dados).join(&id);
    if pasta.exists() {
        return Err(ErroNucleo::Tema(format!(
            "Já existe um tema instalado com o id {id}. Remova-o antes de instalar de novo."
        )));
    }
    if let Err(erro) = gravar_arquivos_do_tema(&pasta, texto_manifesto.as_bytes(), css.as_bytes()) {
        let _ = fs::remove_dir_all(&pasta);
        return Err(erro);
    }
    Ok(montar_listado(&id, manifesto, OrigemTema::Instalado, &css))
}

/// Remove um tema instalado. Se ele era o tema ativo, a escolha volta para a Areia.
pub fn remover_tema(pasta_dados: &Path, id: &str) -> Resultado<()> {
    if tema_incluido(id).is_some() {
        return Err(ErroNucleo::Tema(
            "Temas incluídos não podem ser removidos.".to_string(),
        ));
    }
    let pasta = pasta_temas(pasta_dados).join(id);
    if !pasta.is_dir() {
        return Err(ErroNucleo::Tema(format!("Tema não encontrado: {id}")));
    }
    // Esta conferência vem antes de apagar: impede `..`, barras e o id vazio (que apontaria
    // para a própria pasta de temas).
    if !id_seguro(id) {
        return Err(ErroNucleo::Tema("Id de tema inválido.".to_string()));
    }
    fs::remove_dir_all(&pasta).map_err(ErroNucleo::arquivo(&pasta))?;
    let aparencia = ler_aparencia(pasta_dados)?;
    if aparencia.tema == id {
        gravar_aparencia(
            pasta_dados,
            &Aparencia {
                tema: tema_padrao(),
                ..aparencia
            },
        )?;
    }
    Ok(())
}

/// Monta um bloco de CSS com as variáveis de um mapa (ordem do `BTreeMap`).
fn bloco_css(abertura: &str, mapa: &BTreeMap<String, String>) -> String {
    let mut bloco = String::from(abertura);
    for (chave, valor) in mapa {
        bloco.push_str(&format!("  --{chave}: {valor};\n"));
    }
    bloco.push_str("}\n");
    bloco
}

/// Salva um tema criado no editor visual em `temas\<id>`. Com `sobrescrever`, troca um tema
/// instalado de mesmo nome.
pub fn salvar_tema(
    pasta_dados: &Path,
    tema: &NovoTema,
    sobrescrever: bool,
) -> Resultado<TemaListado> {
    let nome = tema.nome.trim();
    if !(1..=60).contains(&nome.chars().count()) {
        return Err(ErroNucleo::Tema(
            "O nome do tema precisa ter de 1 a 60 caracteres.".to_string(),
        ));
    }
    let id = slug_tema(nome);
    if id.is_empty() {
        return Err(erro_nome_sem_letras());
    }
    if IDS_INCLUIDOS.contains(&id.as_str()) {
        return Err(ErroNucleo::Tema(format!(
            "O nome \"{nome}\" é de um tema incluído. Escolha outro nome."
        )));
    }
    let pasta = pasta_temas(pasta_dados).join(&id);
    if pasta.exists() && !sobrescrever {
        return Err(ErroNucleo::Tema(format!(
            "Já existe um tema chamado {nome}."
        )));
    }
    if tema.claro.is_empty() && tema.escuro.is_empty() {
        return Err(ErroNucleo::Tema(
            "Defina as cores de pelo menos um modo.".to_string(),
        ));
    }
    for (escopo, mapa) in [
        ("comum", &tema.comuns),
        ("modo", &tema.claro),
        ("modo", &tema.escuro),
    ] {
        for (chave, valor) in mapa {
            validar_variavel(escopo, chave, valor).map_err(ErroNucleo::Tema)?;
        }
    }

    // O nome vai para um comentário: tira `*` e `/` para ele não conseguir fechá-lo.
    let nome_no_comentario: String = nome
        .chars()
        .map(|c| {
            if matches!(c, '*' | '/') || c.is_control() {
                ' '
            } else {
                c
            }
        })
        .collect();
    let mut css =
        format!("/* Tema {nome_no_comentario}, criado no editor de tema do AI Ecosystem. */\n");
    if !tema.comuns.is_empty() {
        css.push_str(&bloco_css(":root {\n", &tema.comuns));
    }
    if !tema.claro.is_empty() {
        css.push_str(&bloco_css(
            "\n[data-theme=\"light\"] {\n  color-scheme: light;\n",
            &tema.claro,
        ));
    }
    if !tema.escuro.is_empty() {
        css.push_str(&bloco_css(
            "\n[data-theme=\"dark\"] {\n  color-scheme: dark;\n",
            &tema.escuro,
        ));
    }
    validar_css(&css, LIMITE_TEMA_BYTES).map_err(ErroNucleo::Tema)?;

    let mut modos = Vec::new();
    if !tema.claro.is_empty() {
        modos.push("claro".to_string());
    }
    if !tema.escuro.is_empty() {
        modos.push("escuro".to_string());
    }
    let autor = tema.autor.trim();
    let manifesto = ManifestoTema {
        nome: nome.to_string(),
        autor: if autor.is_empty() {
            "Usuário".to_string()
        } else {
            autor.to_string()
        },
        versao: "1.0.0".to_string(),
        modos,
        descricao: "Criado no editor de tema.".to_string(),
    };
    let json = serde_json::to_vec_pretty(&manifesto)
        .map_err(|erro| ErroNucleo::Tema(format!("Não consegui montar o manifest.json: {erro}")))?;
    gravar_arquivos_do_tema(&pasta, &json, css.as_bytes())?;
    Ok(montar_listado(&id, manifesto, OrigemTema::Instalado, &css))
}

/// Exporta um tema (incluído ou instalado) para `<destino>\<id>`, com manifest.json e theme.css.
pub fn exportar_tema(pasta_dados: &Path, id: &str, destino: &Path) -> Resultado<PathBuf> {
    if !destino.is_dir() {
        return Err(ErroNucleo::Tema(
            "A pasta de destino não existe.".to_string(),
        ));
    }
    let (manifesto, css, _) = carregar_tema(pasta_dados, id)?;
    let alvo = destino.join(id);
    if alvo.exists() {
        return Err(ErroNucleo::Tema(format!(
            "A pasta {} já existe.",
            alvo.display()
        )));
    }
    let json = serde_json::to_vec_pretty(&manifesto)
        .map_err(|erro| ErroNucleo::Tema(format!("Não consegui montar o manifest.json: {erro}")))?;
    gravar_arquivos_do_tema(&alvo, &json, css.as_bytes())?;
    Ok(alvo)
}

// ---------------------------------------------------------------------------
// Trechos
// ---------------------------------------------------------------------------

/// Lista os trechos CSS da pasta de trechos (que é criada se faltar), por nome. Cada trecho traz o
/// erro de leitura ou de validação, se houver.
pub fn listar_trechos(pasta_dados: &Path) -> Resultado<Vec<Trecho>> {
    let pasta = pasta_trechos(pasta_dados);
    garantir_pasta(&pasta)?;
    let ativos = ler_aparencia(pasta_dados)?.trechos_ativos;
    let mut trechos = Vec::new();
    for entrada in fs::read_dir(&pasta).map_err(ErroNucleo::arquivo(&pasta))? {
        let entrada = entrada.map_err(ErroNucleo::arquivo(&pasta))?;
        let caminho = entrada.path();
        let nome = entrada.file_name().to_string_lossy().into_owned();
        if !caminho.is_file() || !eh_css(&nome) {
            continue;
        }
        let metadados = entrada.metadata().map_err(ErroNucleo::arquivo(&caminho))?;
        let erro = if metadados.len() > LIMITE_TRECHO_BYTES as u64 {
            Some(format!(
                "O arquivo passa do limite de {} KB.",
                LIMITE_TRECHO_BYTES / 1024
            ))
        } else {
            match fs::read_to_string(&caminho) {
                Ok(css) => validar_css(&css, LIMITE_TRECHO_BYTES).err(),
                Err(erro) => Some(format!("Não consegui ler o arquivo: {erro}")),
            }
        };
        trechos.push(Trecho {
            ativo: ativos.contains(&nome),
            nome,
            tamanho_bytes: metadados.len(),
            erro,
        });
    }
    trechos.sort_by(|a, b| a.nome.cmp(&b.nome));
    Ok(trechos)
}
