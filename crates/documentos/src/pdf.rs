//! Saída em PDF, gerada localmente: diagramação própria sobre o `pdf-writer`, com fontes TrueType do
//! sistema (embutidas só com os glifos usados). Nada é enviado para fora do computador.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use pdf_writer::types::{
    ActionType, AnnotationType, BorderType, CidFontType, FontFlags, SystemInfo,
};
use pdf_writer::writers::Widths;
use pdf_writer::{Content, Filter, Finish, Name, Pdf, Rect, Ref, Str, TextStr};
use subsetter::GlyphRemapper;
use ttf_parser::Face;

use crate::erros::ErroDocumento;
use crate::modelo::{Bloco, Documento, Inline};

const LARGURA_PAGINA: f32 = 595.28;
const ALTURA_PAGINA: f32 = 841.89;
const MARGEM: f32 = 56.7;
const ENTRELINHA: f32 = 1.38;

const REGULAR: usize = 0;
const NEGRITO: usize = 1;
const ITALICO: usize = 2;
const NEGRITO_ITALICO: usize = 3;
const MONO: usize = 4;

/// Arquivos de fonte candidatos, por família: regular, negrito, itálico e negrito itálico.
const FAMILIAS: [[&str; 4]; 3] = [
    ["arial.ttf", "arialbd.ttf", "ariali.ttf", "arialbi.ttf"],
    [
        "segoeui.ttf",
        "segoeuib.ttf",
        "segoeuii.ttf",
        "segoeuiz.ttf",
    ],
    [
        "calibri.ttf",
        "calibrib.ttf",
        "calibrii.ttf",
        "calibriz.ttf",
    ],
];
const MONOS: [&str; 3] = ["consola.ttf", "lucon.ttf", "cour.ttf"];

/// Conjunto de fontes lidas do disco: regular, negrito, itálico, negrito itálico e monoespaçada.
pub struct Fontes {
    arquivos: [Option<Vec<u8>>; 5],
}

impl Fontes {
    /// Procura as fontes nas pastas indicadas (na ordem) e escolhe a primeira família completa.
    pub fn carregar(pastas: &[PathBuf]) -> Result<Self, ErroDocumento> {
        let ler = |nome: &str| -> Option<Vec<u8>> {
            pastas
                .iter()
                .map(|p| p.join(nome))
                .find_map(|c| std::fs::read(c).ok())
                .filter(|b| Face::parse(b, 0).is_ok())
        };
        for familia in FAMILIAS {
            let Some(regular) = ler(familia[0]) else {
                continue;
            };
            let negrito = ler(familia[1]);
            let italico = ler(familia[2]);
            let negrito_italico = ler(familia[3]);
            let mono = MONOS.iter().find_map(|n| ler(n));
            return Ok(Self {
                arquivos: [Some(regular), negrito, italico, negrito_italico, mono],
            });
        }
        Err(ErroDocumento::SemFonte)
    }

    /// Pastas de fontes do Windows (e do usuário).
    pub fn pastas_do_sistema() -> Vec<PathBuf> {
        let mut pastas = Vec::new();
        for var in ["WINDIR", "SystemRoot"] {
            if let Some(v) = std::env::var_os(var) {
                pastas.push(Path::new(&v).join("Fonts"));
            }
        }
        if let Some(v) = std::env::var_os("LOCALAPPDATA") {
            pastas.push(
                Path::new(&v)
                    .join("Microsoft")
                    .join("Windows")
                    .join("Fonts"),
            );
        }
        pastas.push(PathBuf::from("C:\\Windows\\Fonts"));
        pastas.push(PathBuf::from("/usr/share/fonts/truetype/dejavu"));
        pastas
    }

    fn dados(&self, indice: usize) -> &[u8] {
        let escolhido = match indice {
            NEGRITO_ITALICO => self.arquivos[NEGRITO_ITALICO]
                .as_ref()
                .or(self.arquivos[NEGRITO].as_ref()),
            outro => self.arquivos[outro].as_ref(),
        };
        escolhido
            .or(self.arquivos[REGULAR].as_ref())
            .map_or(&[], |v| v.as_slice())
    }
}

/// Uma fonte em uso: dados, rastreio dos glifos usados e o mapa de caracteres.
struct FonteEmUso<'a> {
    dados: &'a [u8],
    face: Face<'a>,
    mapa: GlyphRemapper,
    /// glifo novo -> caractere (para o ToUnicode).
    caracteres: BTreeMap<u16, char>,
    larguras: BTreeMap<u16, f32>,
    usada: bool,
}

impl<'a> FonteEmUso<'a> {
    fn nova(dados: &'a [u8]) -> Result<Self, ErroDocumento> {
        let face = Face::parse(dados, 0).map_err(|_| ErroDocumento::SemFonte)?;
        Ok(Self {
            dados,
            face,
            mapa: GlyphRemapper::new(),
            caracteres: BTreeMap::new(),
            larguras: BTreeMap::new(),
            usada: false,
        })
    }

    fn glifo(&self, c: char) -> u16 {
        self.face
            .glyph_index(c)
            .or_else(|| self.face.glyph_index('?'))
            .map_or(0, |g| g.0)
    }

    /// Largura do caractere em pontos, no tamanho dado.
    fn largura(&self, c: char, tam: f32) -> f32 {
        let g = self.glifo(c);
        let unidades = f32::from(self.face.units_per_em().max(1));
        f32::from(
            self.face
                .glyph_hor_advance(ttf_parser::GlyphId(g))
                .unwrap_or(0),
        ) * tam
            / unidades
    }

    /// Registra o caractere e devolve o glifo novo, em 2 bytes.
    fn codificar(&mut self, c: char, saida: &mut Vec<u8>) {
        let antigo = self.glifo(c);
        let novo = self.mapa.remap(antigo);
        let unidades = f32::from(self.face.units_per_em().max(1));
        let avanco = f32::from(
            self.face
                .glyph_hor_advance(ttf_parser::GlyphId(antigo))
                .unwrap_or(0),
        ) * 1000.0
            / unidades;
        self.larguras.entry(novo).or_insert(avanco);
        if c != '\u{fffd}' && !c.is_control() {
            self.caracteres.entry(novo).or_insert(c);
        }
        self.usada = true;
        saida.extend_from_slice(&novo.to_be_bytes());
    }
}

#[derive(Clone, Copy, PartialEq)]
struct EstiloTexto {
    fonte: usize,
    tamanho: f32,
    cor: (f32, f32, f32),
    sublinhado: bool,
    riscado: bool,
    fundo: bool,
}

#[derive(Clone)]
struct Pedaco {
    texto: String,
    estilo: EstiloTexto,
    largura: f32,
    espaco: bool,
    link: Option<String>,
}

struct Pagina {
    conteudo: Content,
    links: Vec<(Rect, String)>,
}

struct Diagramador<'a> {
    fontes: Vec<FonteEmUso<'a>>,
    paginas: Vec<Pagina>,
    /// Distância do topo da página até a próxima linha.
    y: f32,
}

const COR_TEXTO: (f32, f32, f32) = (0.12, 0.13, 0.14);
const COR_LINK: (f32, f32, f32) = (0.60, 0.29, 0.12);
const COR_BORDA: (f32, f32, f32) = (0.79, 0.76, 0.71);
const COR_FUNDO: (f32, f32, f32) = (0.95, 0.94, 0.92);

fn estilo_base(tamanho: f32) -> EstiloTexto {
    EstiloTexto {
        fonte: REGULAR,
        tamanho,
        cor: COR_TEXTO,
        sublinhado: false,
        riscado: false,
        fundo: false,
    }
}

impl<'a> Diagramador<'a> {
    fn nova_pagina(&mut self) {
        self.paginas.push(Pagina {
            conteudo: Content::new(),
            links: Vec::new(),
        });
        self.y = MARGEM;
    }

    fn garantir(&mut self, altura: f32) {
        if self.paginas.is_empty() || self.y + altura > ALTURA_PAGINA - MARGEM {
            self.nova_pagina();
        }
    }

    fn largura_de(&self, texto: &str, estilo: EstiloTexto) -> f32 {
        texto
            .chars()
            .map(|c| self.fontes[estilo.fonte].largura(c, estilo.tamanho))
            .sum()
    }

    /// Divide os trechos em pedaços (palavras e espaços) já medidos.
    fn pedacos(
        &self,
        trechos: &[Inline],
        estilo: EstiloTexto,
        link: Option<&str>,
        saida: &mut Vec<Pedaco>,
    ) {
        for t in trechos {
            match t {
                Inline::Texto(s) => self.quebrar_em_pedacos(s, estilo, link, saida),
                Inline::Codigo(s) => {
                    let e = EstiloTexto {
                        fonte: MONO,
                        fundo: true,
                        tamanho: estilo.tamanho * 0.92,
                        ..estilo
                    };
                    self.quebrar_em_pedacos(s, e, link, saida);
                }
                Inline::Negrito(i) => {
                    let fonte = if estilo.fonte == ITALICO || estilo.fonte == NEGRITO_ITALICO {
                        NEGRITO_ITALICO
                    } else {
                        NEGRITO
                    };
                    self.pedacos(i, EstiloTexto { fonte, ..estilo }, link, saida);
                }
                Inline::Italico(i) => {
                    let fonte = if estilo.fonte == NEGRITO || estilo.fonte == NEGRITO_ITALICO {
                        NEGRITO_ITALICO
                    } else {
                        ITALICO
                    };
                    self.pedacos(i, EstiloTexto { fonte, ..estilo }, link, saida);
                }
                Inline::Riscado(i) => {
                    self.pedacos(
                        i,
                        EstiloTexto {
                            riscado: true,
                            ..estilo
                        },
                        link,
                        saida,
                    );
                }
                Inline::Link { texto, url } => {
                    let e = EstiloTexto {
                        cor: COR_LINK,
                        sublinhado: true,
                        ..estilo
                    };
                    let seguro = {
                        let u = url.trim().to_ascii_lowercase();
                        u.starts_with("http://")
                            || u.starts_with("https://")
                            || u.starts_with("mailto:")
                    };
                    self.pedacos(
                        texto,
                        e,
                        if seguro { Some(url.trim()) } else { None },
                        saida,
                    );
                }
                Inline::Quebra => saida.push(Pedaco {
                    texto: "\n".to_string(),
                    estilo,
                    largura: 0.0,
                    espaco: false,
                    link: None,
                }),
            }
        }
    }

    fn quebrar_em_pedacos(
        &self,
        texto: &str,
        estilo: EstiloTexto,
        link: Option<&str>,
        saida: &mut Vec<Pedaco>,
    ) {
        let mut atual = String::new();
        let mut em_espaco = false;
        let descarregar = |atual: &mut String, em_espaco: bool, saida: &mut Vec<Pedaco>| {
            if atual.is_empty() {
                return;
            }
            let texto = if em_espaco {
                " ".to_string()
            } else {
                std::mem::take(atual)
            };
            atual.clear();
            let largura = self.largura_de(&texto, estilo);
            saida.push(Pedaco {
                texto,
                estilo,
                largura,
                espaco: em_espaco,
                link: link.map(str::to_string),
            });
        };
        for c in texto.chars() {
            let c = if c == '\u{a0}' || c == '\t' || c == '\n' || c == '\r' {
                ' '
            } else {
                c
            };
            if c.is_control() {
                continue;
            }
            let e = c == ' ';
            if e != em_espaco {
                descarregar(&mut atual, em_espaco, saida);
                em_espaco = e;
            }
            atual.push(c);
        }
        descarregar(&mut atual, em_espaco, saida);
    }

    /// Quebra os pedaços em linhas de no máximo `largura` pontos.
    fn linhas(&self, pedacos: Vec<Pedaco>, largura: f32) -> Vec<Vec<Pedaco>> {
        let mut linhas: Vec<Vec<Pedaco>> = Vec::new();
        let mut atual: Vec<Pedaco> = Vec::new();
        let mut ocupado = 0.0f32;
        for p in pedacos {
            if p.texto == "\n" {
                linhas.push(std::mem::take(&mut atual));
                ocupado = 0.0;
                continue;
            }
            if p.espaco {
                if atual.is_empty() {
                    continue;
                }
                ocupado += p.largura;
                atual.push(p);
                continue;
            }
            if ocupado + p.largura <= largura || (atual.is_empty() && p.largura <= largura) {
                ocupado += p.largura;
                atual.push(p);
                continue;
            }
            // Não cabe: fecha a linha (sem o espaço final) e recomeça.
            if !atual.is_empty() {
                while atual.last().is_some_and(|u| u.espaco) {
                    atual.pop();
                }
                linhas.push(std::mem::take(&mut atual));
                ocupado = 0.0;
            }
            if p.largura <= largura {
                ocupado = p.largura;
                atual.push(p);
                continue;
            }
            // Palavra maior que a linha: corta por caractere.
            let mut parte = String::new();
            for c in p.texto.chars() {
                let l = self.fontes[p.estilo.fonte].largura(c, p.estilo.tamanho);
                let l_parte = self.largura_de(&parte, p.estilo);
                if l_parte + l > largura && !parte.is_empty() {
                    linhas.push(vec![Pedaco {
                        largura: l_parte,
                        texto: std::mem::take(&mut parte),
                        ..p.clone()
                    }]);
                }
                parte.push(c);
            }
            if !parte.is_empty() {
                let l = self.largura_de(&parte, p.estilo);
                ocupado = l;
                atual.push(Pedaco {
                    largura: l,
                    texto: parte,
                    ..p.clone()
                });
            }
        }
        if !atual.is_empty() {
            while atual.last().is_some_and(|u| u.espaco) {
                atual.pop();
            }
            linhas.push(atual);
        }
        linhas
    }

    /// Escreve uma linha de pedaços com a linha de base em `topo + subida`.
    fn desenhar_linha(&mut self, linha: &[Pedaco], x: f32, topo: f32, altura: f32) {
        let Some(pagina_idx) = self.paginas.len().checked_sub(1) else {
            return;
        };
        let tam_max = linha
            .iter()
            .map(|p| p.estilo.tamanho)
            .fold(0.0f32, f32::max);
        let base_pdf = ALTURA_PAGINA - topo - (altura - (altura - tam_max) / 2.0 - tam_max * 0.22);
        let mut cx = x;
        // Fundos, sublinhados e riscados primeiro (por baixo do texto).
        for p in linha {
            let c = &mut self.paginas[pagina_idx].conteudo;
            if p.estilo.fundo {
                c.set_fill_rgb(COR_FUNDO.0, COR_FUNDO.1, COR_FUNDO.2);
                c.rect(
                    cx,
                    base_pdf - p.estilo.tamanho * 0.28,
                    p.largura,
                    p.estilo.tamanho * 1.15,
                );
                c.fill_nonzero();
            }
            cx += p.largura;
        }
        let mut cx = x;
        for p in linha {
            if p.espaco {
                cx += p.largura;
                continue;
            }
            let mut bytes = Vec::new();
            for ch in p.texto.chars() {
                self.fontes[p.estilo.fonte].codificar(ch, &mut bytes);
            }
            let nome = format!("F{}", p.estilo.fonte);
            let c = &mut self.paginas[pagina_idx].conteudo;
            c.set_fill_rgb(p.estilo.cor.0, p.estilo.cor.1, p.estilo.cor.2);
            c.begin_text();
            c.set_font(Name(nome.as_bytes()), p.estilo.tamanho);
            c.set_text_matrix([1.0, 0.0, 0.0, 1.0, cx, base_pdf]);
            c.show(Str(&bytes));
            c.end_text();
            cx += p.largura;
        }
        // Sublinhado, riscado e links, cobrindo também os espaços entre palavras do mesmo trecho.
        let mut cx = x;
        for p in linha {
            if p.estilo.sublinhado || p.estilo.riscado {
                let c = &mut self.paginas[pagina_idx].conteudo;
                c.set_stroke_rgb(p.estilo.cor.0, p.estilo.cor.1, p.estilo.cor.2);
                c.set_line_width(0.6);
                if p.estilo.sublinhado {
                    c.move_to(cx, base_pdf - 1.5);
                    c.line_to(cx + p.largura, base_pdf - 1.5);
                    c.stroke();
                }
                if p.estilo.riscado {
                    let meio = base_pdf + p.estilo.tamanho * 0.28;
                    c.move_to(cx, meio);
                    c.line_to(cx + p.largura, meio);
                    c.stroke();
                }
            }
            if let Some(url) = &p.link {
                self.paginas[pagina_idx].links.push((
                    Rect::new(
                        cx,
                        base_pdf - 2.0,
                        cx + p.largura,
                        base_pdf + p.estilo.tamanho,
                    ),
                    url.clone(),
                ));
            }
            cx += p.largura;
        }
    }

    /// Escreve um parágrafo; devolve quando terminou. `marcador` sai na primeira linha, à esquerda de `x`.
    #[allow(clippy::too_many_arguments)]
    fn paragrafo(
        &mut self,
        trechos: &[Inline],
        estilo: EstiloTexto,
        x: f32,
        largura: f32,
        depois: f32,
        marcador: Option<&str>,
        barra: Option<f32>,
    ) {
        let mut pedacos = Vec::new();
        self.pedacos(trechos, estilo, None, &mut pedacos);
        let mut linhas = self.linhas(pedacos, largura);
        if linhas.is_empty() {
            linhas.push(Vec::new());
        }
        let altura = estilo.tamanho * ENTRELINHA;
        for (i, linha) in linhas.iter().enumerate() {
            self.garantir(altura);
            if let (0, Some(m)) = (i, marcador) {
                let largura_m = self.largura_de(m, estilo);
                let pedaco = Pedaco {
                    texto: m.to_string(),
                    estilo,
                    largura: largura_m,
                    espaco: false,
                    link: None,
                };
                self.desenhar_linha(&[pedaco], x - largura_m - 4.0, self.y, altura);
            }
            if let Some(bx) = barra {
                if let Some(p) = self.paginas.last_mut() {
                    let c = &mut p.conteudo;
                    c.set_fill_rgb(COR_BORDA.0, COR_BORDA.1, COR_BORDA.2);
                    c.rect(bx, ALTURA_PAGINA - self.y - altura, 2.5, altura);
                    c.fill_nonzero();
                }
            }
            let topo = self.y;
            self.desenhar_linha(linha, x, topo, altura);
            self.y += altura;
        }
        self.y += depois;
    }

    fn blocos(&mut self, lista: &[Bloco], x: f32, largura: f32, barra: Option<f32>) {
        for b in lista {
            match b {
                Bloco::Paragrafo(t) => {
                    self.paragrafo(t, estilo_base(10.5), x, largura, 6.0, None, barra);
                }
                Bloco::Titulo { nivel, texto } => {
                    let tamanhos = [21.0, 17.0, 14.5, 12.5, 11.5, 10.5];
                    let tam = tamanhos[usize::from((*nivel).clamp(1, 6)) - 1];
                    self.garantir(tam * ENTRELINHA * 2.0);
                    self.y += tam * 0.45;
                    let e = EstiloTexto {
                        fonte: NEGRITO,
                        ..estilo_base(tam)
                    };
                    self.paragrafo(texto, e, x, largura, 4.0, None, barra);
                }
                Bloco::Lista {
                    ordenada,
                    inicio,
                    itens,
                } => {
                    for (n, item) in itens.iter().enumerate() {
                        let marcador = if *ordenada {
                            format!("{}.", inicio + n as u64)
                        } else {
                            "\u{2022}".to_string()
                        };
                        self.item(&marcador, item, x + 18.0, largura - 18.0, barra);
                    }
                    self.y += 2.0;
                }
                Bloco::Citacao(internos) => {
                    self.blocos(internos, x + 14.0, largura - 14.0, Some(x));
                }
                Bloco::Codigo(codigo) => self.codigo(codigo, x, largura),
                Bloco::Regua => {
                    self.garantir(14.0);
                    self.y += 6.0;
                    if let Some(p) = self.paginas.last_mut() {
                        let c = &mut p.conteudo;
                        c.set_stroke_rgb(COR_BORDA.0, COR_BORDA.1, COR_BORDA.2);
                        c.set_line_width(0.8);
                        c.move_to(x, ALTURA_PAGINA - self.y);
                        c.line_to(x + largura, ALTURA_PAGINA - self.y);
                        c.stroke();
                    }
                    self.y += 8.0;
                }
                Bloco::Tabela { cabecalho, linhas } => self.tabela(cabecalho, linhas, x, largura),
            }
        }
    }

    fn item(&mut self, marcador: &str, item: &[Bloco], x: f32, largura: f32, barra: Option<f32>) {
        for (i, b) in item.iter().enumerate() {
            match b {
                Bloco::Paragrafo(t) => {
                    let m = if i == 0 { Some(marcador) } else { None };
                    self.paragrafo(t, estilo_base(10.5), x, largura, 2.0, m, barra);
                }
                outro => self.blocos(std::slice::from_ref(outro), x, largura, barra),
            }
        }
    }

    fn codigo(&mut self, codigo: &str, x: f32, largura: f32) {
        let tam = 9.0;
        let estilo = EstiloTexto {
            fonte: MONO,
            ..estilo_base(tam)
        };
        let altura = tam * 1.3;
        self.y += 2.0;
        for linha in codigo.split('\n') {
            // Quebra por caractere para preservar o espaçamento do código.
            let mut partes: Vec<String> = Vec::new();
            let mut parte = String::new();
            for c in linha
                .replace('\t', "    ")
                .chars()
                .filter(|c| !c.is_control())
            {
                if self.largura_de(&parte, estilo) + self.fontes[MONO].largura(c, tam)
                    > largura - 12.0
                    && !parte.is_empty()
                {
                    partes.push(std::mem::take(&mut parte));
                }
                parte.push(c);
            }
            partes.push(parte);
            for p in partes {
                self.garantir(altura);
                if let Some(pg) = self.paginas.last_mut() {
                    let c = &mut pg.conteudo;
                    c.set_fill_rgb(COR_FUNDO.0, COR_FUNDO.1, COR_FUNDO.2);
                    c.rect(x, ALTURA_PAGINA - self.y - altura, largura, altura);
                    c.fill_nonzero();
                }
                let l = self.largura_de(&p, estilo);
                let ped = Pedaco {
                    texto: p,
                    estilo,
                    largura: l,
                    espaco: false,
                    link: None,
                };
                let topo = self.y;
                if !ped.texto.trim().is_empty() {
                    self.desenhar_linha(&[ped], x + 6.0, topo, altura);
                }
                self.y += altura;
            }
        }
        self.y += 8.0;
    }

    fn tabela(
        &mut self,
        cabecalho: &[Vec<Inline>],
        linhas: &[Vec<Vec<Inline>>],
        x: f32,
        largura: f32,
    ) {
        let colunas = cabecalho
            .len()
            .max(linhas.iter().map(Vec::len).max().unwrap_or(0))
            .max(1);
        let larg_col = largura / colunas as f32;
        let tam = 9.5;
        let altura_linha = tam * ENTRELINHA;
        let preencher = 5.0;
        if !cabecalho.is_empty() {
            self.linha_de_tabela(
                cabecalho,
                true,
                colunas,
                x,
                larg_col,
                tam,
                altura_linha,
                preencher,
            );
        }
        for l in linhas {
            self.linha_de_tabela(l, false, colunas, x, larg_col, tam, altura_linha, preencher);
        }
        self.y += 8.0;
    }

    #[allow(clippy::too_many_arguments)]
    fn linha_de_tabela(
        &mut self,
        celulas: &[Vec<Inline>],
        cabecalho: bool,
        colunas: usize,
        x: f32,
        larg_col: f32,
        tam: f32,
        altura_linha: f32,
        preencher: f32,
    ) {
        let estilo = EstiloTexto {
            fonte: if cabecalho { NEGRITO } else { REGULAR },
            ..estilo_base(tam)
        };
        let por_celula: Vec<Vec<Vec<Pedaco>>> = (0..colunas)
            .map(|i| {
                let mut ped = Vec::new();
                if let Some(c) = celulas.get(i) {
                    self.pedacos(c, estilo, None, &mut ped);
                }
                self.linhas(ped, larg_col - preencher * 2.0)
            })
            .collect();
        let n = por_celula.iter().map(Vec::len).max().unwrap_or(1).max(1);
        let altura = n as f32 * altura_linha + preencher * 2.0;
        self.garantir(altura);
        let topo = self.y;
        if let Some(p) = self.paginas.last_mut() {
            let c = &mut p.conteudo;
            if cabecalho {
                c.set_fill_rgb(COR_FUNDO.0, COR_FUNDO.1, COR_FUNDO.2);
                c.rect(
                    x,
                    ALTURA_PAGINA - topo - altura,
                    larg_col * colunas as f32,
                    altura,
                );
                c.fill_nonzero();
            }
            c.set_stroke_rgb(COR_BORDA.0, COR_BORDA.1, COR_BORDA.2);
            c.set_line_width(0.6);
            for i in 0..colunas {
                c.rect(
                    x + larg_col * i as f32,
                    ALTURA_PAGINA - topo - altura,
                    larg_col,
                    altura,
                );
                c.stroke();
            }
        }
        for (i, linhas_celula) in por_celula.iter().enumerate() {
            for (k, linha) in linhas_celula.iter().enumerate() {
                self.desenhar_linha(
                    linha,
                    x + larg_col * i as f32 + preencher,
                    topo + preencher + k as f32 * altura_linha,
                    altura_linha,
                );
            }
        }
        self.y += altura;
    }
}

fn nome_base(indice: usize) -> &'static str {
    match indice {
        REGULAR => "Texto-Regular",
        NEGRITO => "Texto-Negrito",
        ITALICO => "Texto-Italico",
        NEGRITO_ITALICO => "Texto-NegritoItalico",
        _ => "Texto-Mono",
    }
}

/// Gera os bytes do PDF.
pub fn gerar(doc: &Documento, fontes: &Fontes) -> Result<Vec<u8>, ErroDocumento> {
    let mut fontes_em_uso = Vec::new();
    for i in 0..5 {
        fontes_em_uso.push(FonteEmUso::nova(fontes.dados(i))?);
    }
    let mut d = Diagramador {
        fontes: fontes_em_uso,
        paginas: Vec::new(),
        y: MARGEM,
    };
    d.nova_pagina();
    d.blocos(&doc.blocos, MARGEM, LARGURA_PAGINA - MARGEM * 2.0, None);

    let mut pdf = Pdf::new();
    let mut proximo = 1;
    let mut novo_ref = || {
        let r = Ref::new(proximo);
        proximo += 1;
        r
    };
    let catalogo = novo_ref();
    let arvore = novo_ref();
    let info = novo_ref();
    pdf.catalog(catalogo).pages(arvore);
    pdf.document_info(info).title(TextStr(&doc.titulo));

    // Fontes: uma por estilo usado.
    let mut refs_fonte: [Option<Ref>; 5] = [None; 5];
    for (i, f) in d.fontes.iter().enumerate() {
        if !f.usada {
            continue;
        }
        let tipo0 = novo_ref();
        let cid = novo_ref();
        let descritor = novo_ref();
        let arquivo = novo_ref();
        let cmap = novo_ref();
        refs_fonte[i] = Some(tipo0);
        let nome = nome_base(i);
        let nome_pdf = format!("AAAAAA+{nome}");

        let subconjunto = subsetter::subset(f.dados, 0, &f.mapa)
            .map_err(|e| ErroDocumento::Gravacao(format!("fonte: {e}")))?;
        let comprimido = miniz_oxide::deflate::compress_to_vec_zlib(&subconjunto, 6);
        {
            let mut s = pdf.stream(arquivo, &comprimido);
            s.filter(Filter::FlateDecode);
            s.pair(Name(b"Length1"), subconjunto.len() as i32);
        }

        pdf.type0_font(tipo0)
            .base_font(Name(nome_pdf.as_bytes()))
            .encoding_predefined(Name(b"Identity-H"))
            .descendant_font(cid)
            .to_unicode(cmap);

        let unidades = f32::from(f.face.units_per_em().max(1));
        let escala = 1000.0 / unidades;
        let caixa = f.face.global_bounding_box();
        let mut flags = FontFlags::NON_SYMBOLIC;
        if i == MONO {
            flags |= FontFlags::FIXED_PITCH;
        }
        if i == ITALICO || i == NEGRITO_ITALICO {
            flags |= FontFlags::ITALIC;
        }
        {
            let mut c = pdf.cid_font(cid);
            c.subtype(CidFontType::Type2);
            c.base_font(Name(nome_pdf.as_bytes()));
            c.system_info(SystemInfo {
                registry: Str(b"Adobe"),
                ordering: Str(b"Identity"),
                supplement: 0,
            });
            c.font_descriptor(descritor);
            c.default_width(0.0);
            c.cid_to_gid_map_predefined(Name(b"Identity"));
            let mut larguras: Widths = c.widths();
            for (novo, largura) in &f.larguras {
                larguras.consecutive(*novo, [*largura]);
            }
        }
        pdf.font_descriptor(descritor)
            .name(Name(nome_pdf.as_bytes()))
            .flags(flags)
            .bbox(Rect::new(
                f32::from(caixa.x_min) * escala,
                f32::from(caixa.y_min) * escala,
                f32::from(caixa.x_max) * escala,
                f32::from(caixa.y_max) * escala,
            ))
            .italic_angle(f.face.italic_angle())
            .ascent(f32::from(f.face.ascender()) * escala)
            .descent(f32::from(f.face.descender()) * escala)
            .cap_height(f32::from(f.face.capital_height().unwrap_or(700)) * escala)
            .stem_v(80.0)
            .font_file2(arquivo);

        let mut mapa = pdf_writer::types::UnicodeCmap::new(
            Name(b"Adobe-Identity-UCS"),
            SystemInfo {
                registry: Str(b"Adobe"),
                ordering: Str(b"UCS"),
                supplement: 0,
            },
        );
        for (novo, c) in &f.caracteres {
            mapa.pair(*novo, *c);
        }
        pdf.cmap(cmap, &mapa.finish());
    }

    // Páginas.
    let mut ids_paginas = Vec::new();
    for pagina in d.paginas {
        let id_pagina = novo_ref();
        let id_conteudo = novo_ref();
        let ids_links: Vec<Ref> = pagina.links.iter().map(|_| novo_ref()).collect();
        for ((retangulo, url), id) in pagina.links.iter().zip(&ids_links) {
            let mut a = pdf.annotation(*id);
            a.subtype(AnnotationType::Link);
            a.rect(*retangulo);
            a.border_style().width(0.0).style(BorderType::Solid);
            a.action()
                .action_type(ActionType::Uri)
                .uri(Str(url.as_bytes()));
            a.finish();
        }
        let mut p = pdf.page(id_pagina);
        p.media_box(Rect::new(0.0, 0.0, LARGURA_PAGINA, ALTURA_PAGINA));
        p.parent(arvore);
        p.contents(id_conteudo);
        if !ids_links.is_empty() {
            p.annotations(ids_links.iter().copied());
        }
        {
            let mut recursos = p.resources();
            let mut fontes_dict = recursos.fonts();
            for (i, r) in refs_fonte.iter().enumerate() {
                if let Some(r) = r {
                    let nome = format!("F{i}");
                    fontes_dict.pair(Name(nome.as_bytes()), *r);
                }
            }
        }
        p.finish();
        pdf.stream(id_conteudo, &pagina.conteudo.finish());
        ids_paginas.push(id_pagina);
    }
    pdf.pages(arvore)
        .kids(ids_paginas.iter().copied())
        .count(ids_paginas.len() as i32);
    Ok(pdf.finish())
}

#[cfg(test)]
mod testes {
    use super::*;
    use crate::modelo::analisar_markdown;

    #[test]
    fn gera_pdf_valido_quando_ha_fonte_no_sistema() {
        let Ok(fontes) = Fontes::carregar(&Fontes::pastas_do_sistema()) else {
            eprintln!("sem fonte no sistema: teste ignorado");
            return;
        };
        let doc = analisar_markdown(
            "# Proposta de suporte\n\nTexto com **negrito**, *itálico*, `código` e acentuação: ação, coração, é.\n\n- um\n- dois\n  - interno\n\n1. a\n2. b\n\n> citação\n\n| A | B |\n|---|---|\n| 1 | 2 |\n\n```\nlinha de código\n```\n\n---\n\n[site](https://exemplo.com)\n",
        );
        let bytes = gerar(&doc, &fontes).expect("pdf");
        assert!(bytes.starts_with(b"%PDF-"));
        assert!(bytes.len() > 2000);
        let texto = String::from_utf8_lossy(&bytes);
        assert!(texto.contains("/Type /Page"));
        assert!(texto.contains("exemplo.com"));
    }

    #[test]
    fn documento_longo_ocupa_varias_paginas() {
        let Ok(fontes) = Fontes::carregar(&Fontes::pastas_do_sistema()) else {
            return;
        };
        let md = (0..120)
            .map(|i| {
                format!("Parágrafo número {i} com texto suficiente para ocupar espaço na página.")
            })
            .collect::<Vec<_>>()
            .join("\n\n");
        let bytes = gerar(&analisar_markdown(&md), &fontes).expect("pdf");
        let texto = String::from_utf8_lossy(&bytes);
        assert!(
            texto.matches("/Type /Page\n").count() + texto.matches("/Type /Page ").count() >= 2
        );
    }
}
