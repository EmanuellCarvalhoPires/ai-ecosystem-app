//! Índice leve de nomes de notas do cofre: sugestões, resolução de links e títulos.
//!
//! Diferente do índice de busca, aqui só se guarda caminho, nome, aliases, data e tamanho de cada
//! nota `.md`. Os aliases vêm só do começo do arquivo (os primeiros 8192 bytes).

use std::collections::BTreeMap;
use std::fs::File;
use std::io::Read;
use std::path::PathBuf;
use std::sync::Mutex;
use std::time::{Duration, Instant};

use ai_ecosystem_index::cofre::varrer;
use ai_ecosystem_index::links::ResolvedorLinks;
use ai_ecosystem_index::parser::analisar_nota;
use serde::Serialize;
use unicode_normalization::UnicodeNormalization;

use crate::caminho;
use crate::erros::ResultadoNota;
use crate::nota::ler_nota;
use crate::propriedades::{ler_propriedades, ValorPropriedade};

/// Quantos bytes do começo de cada nota são lidos para achar os aliases.
const BYTES_CABECALHO: u64 = 8192;
/// Idade máxima do índice nas consultas comuns.
const IDADE_PADRAO: Duration = Duration::from_secs(3);
/// Máximo de sugestões devolvidas.
const LIMITE_MAXIMO: usize = 100;

/// Dados leves de uma nota `.md`.
#[derive(Debug, Clone)]
pub struct EntradaNota {
    pub caminho: String,
    pub nome: String,
    pub aliases: Vec<String>,
    /// Propriedades do frontmatter: (nome, tipo no formato da interface).
    pub propriedades: Vec<(String, String)>,
    pub mtime_ms: i64,
    pub tamanho: u64,
}

struct Interno {
    entradas: BTreeMap<String, EntradaNota>,
    /// Arquivos não-Markdown abertos pelo seletor rápido (`.canvas` e `.base`).
    arquivos_extras: BTreeMap<String, EntradaNota>,
    resolvedor: ResolvedorLinks,
    atualizado_em: Option<Instant>,
}

/// Índice de nomes de notas de um cofre.
pub struct IndiceNomes {
    cofre: PathBuf,
    interno: Mutex<Interno>,
}

/// Sugestão de nota para o seletor de notas.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct SugestaoNota {
    pub caminho: String,
    pub nome: String,
    /// Pasta da nota ("" na raiz).
    pub pasta: String,
    pub alias: Option<String>,
}

/// Sugestão de link para o autocompletar de `[[`.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct SugestaoLink {
    pub texto_link: String,
    pub exibicao: String,
    pub caminho: String,
    pub pasta: String,
    pub alias: Option<String>,
}

/// Propriedade conhecida do cofre, para sugerir ao criar uma propriedade nova.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct PropriedadeConhecida {
    pub chave: String,
    /// "texto", "lista", "numero", "booleano", "data" ou "data_hora".
    pub tipo: String,
    /// Em quantas notas a propriedade aparece.
    pub usos: usize,
}

/// Título (cabeçalho Markdown) de uma nota.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct TituloNota {
    pub nivel: u8,
    pub texto: String,
}

/// Minúsculas, sem acentos.
fn normalizar(texto: &str) -> String {
    texto
        .nfd()
        .filter(|c| !('\u{0300}'..='\u{036F}').contains(c))
        .flat_map(|c| c.to_lowercase())
        .collect()
}

fn separador_de_palavra(c: char) -> bool {
    matches!(c, ' ' | '-' | '_' | '/' | '.')
}

/// Pontuação de um texto já normalizado contra a consulta normalizada (menor é melhor).
fn pontuar(texto: &str, consulta: &str) -> Option<u32> {
    if texto == consulta {
        return Some(0);
    }
    if texto.starts_with(consulta) {
        return Some(1);
    }
    let mut anterior_separador = true;
    for (i, c) in texto.char_indices() {
        if anterior_separador && texto[i..].starts_with(consulta) {
            return Some(2);
        }
        anterior_separador = separador_de_palavra(c);
    }
    if texto.contains(consulta) {
        return Some(3);
    }
    let mut letras = consulta.chars();
    let mut procurada = letras.next();
    for c in texto.chars() {
        match procurada {
            Some(p) if p == c => procurada = letras.next(),
            Some(_) => {}
            None => break,
        }
    }
    if procurada.is_none() {
        return Some(20);
    }
    None
}

fn pasta_de(caminho: &str) -> String {
    match caminho.rfind('/') {
        Some(i) => caminho[..i].to_string(),
        None => String::new(),
    }
}

/// Candidato já pontuado.
struct Candidato<'a> {
    entrada: &'a EntradaNota,
    pontos: u32,
    alias: Option<String>,
    mesma_pasta: bool,
}

/// Tipo de uma propriedade no formato da interface; `None` para valores que não se sugerem.
fn nome_do_tipo(valor: &ValorPropriedade) -> Option<&'static str> {
    match valor {
        ValorPropriedade::Texto(_) | ValorPropriedade::Nulo => Some("texto"),
        ValorPropriedade::Numero(_) => Some("numero"),
        ValorPropriedade::Booleano(_) => Some("booleano"),
        ValorPropriedade::Lista(_) => Some("lista"),
        ValorPropriedade::Data(_) => Some("data"),
        ValorPropriedade::DataHora(_) => Some("data_hora"),
        ValorPropriedade::Complexo(_) => None,
    }
}

/// Lê o começo da nota e devolve os aliases e as propriedades do frontmatter.
fn cabecalho_do_arquivo(
    caminho_absoluto: &std::path::Path,
) -> (Vec<String>, Vec<(String, String)>) {
    let vazio = (Vec::new(), Vec::new());
    let Ok(arquivo) = File::open(caminho_absoluto) else {
        return vazio;
    };
    let mut bytes = Vec::new();
    if arquivo
        .take(BYTES_CABECALHO)
        .read_to_end(&mut bytes)
        .is_err()
    {
        return vazio;
    }
    let texto = String::from_utf8_lossy(&bytes);
    if !texto.starts_with("---") {
        return vazio;
    }
    let Some(posicao) = texto[3..].find("\n---") else {
        return vazio;
    };
    let fim = 3 + posicao + 4;
    let bloco = &texto[..fim];
    let propriedades = ler_propriedades(bloco)
        .itens
        .into_iter()
        .filter_map(|p| nome_do_tipo(&p.valor).map(|t| (p.chave, t.to_string())))
        .collect();
    (analisar_nota(bloco).aliases(), propriedades)
}

/// Tipo declarado em `.obsidian/types.json` no formato da interface.
fn tipo_declarado(tipo: &str) -> &'static str {
    match tipo {
        "multitext" | "tags" | "aliases" => "lista",
        "number" => "numero",
        "checkbox" => "booleano",
        "date" => "data",
        "datetime" => "data_hora",
        _ => "texto",
    }
}

/// Propriedades com tipo declarado pelo Obsidian (`.obsidian/types.json`), se o arquivo existir.
fn tipos_declarados(cofre: &std::path::Path) -> Vec<(String, String)> {
    let Ok(texto) = std::fs::read_to_string(cofre.join(".obsidian").join("types.json")) else {
        return Vec::new();
    };
    let Ok(valor) = serde_json::from_str::<serde_json::Value>(&texto) else {
        return Vec::new();
    };
    valor
        .get("types")
        .and_then(|t| t.as_object())
        .map(|mapa| {
            mapa.iter()
                .filter_map(|(chave, tipo)| {
                    tipo.as_str()
                        .map(|t| (chave.clone(), tipo_declarado(t).to_string()))
                })
                .collect()
        })
        .unwrap_or_default()
}

impl IndiceNomes {
    /// Cria o índice sem varrer o cofre ainda.
    pub fn novo(cofre: PathBuf) -> IndiceNomes {
        IndiceNomes {
            cofre,
            interno: Mutex::new(Interno {
                entradas: BTreeMap::new(),
                arquivos_extras: BTreeMap::new(),
                resolvedor: ResolvedorLinks::novo(Vec::<String>::new()),
                atualizado_em: None,
            }),
        }
    }

    fn travar(&self) -> std::sync::MutexGuard<'_, Interno> {
        self.interno.lock().unwrap_or_else(|e| e.into_inner())
    }

    /// Varre o cofre e atualiza só as notas novas ou alteradas.
    pub fn atualizar(&self) {
        // Varredura e leitura de disco ficam fora do Mutex.
        let varredura = varrer(&self.cofre);
        let anteriores = self.travar().entradas.clone();

        let mut entradas = BTreeMap::new();
        let mut arquivos_extras = BTreeMap::new();
        for arquivo in varredura.arquivos.values() {
            if arquivo.extensao == "canvas" || arquivo.extensao == "base" {
                arquivos_extras.insert(
                    arquivo.caminho.clone(),
                    EntradaNota {
                        caminho: arquivo.caminho.clone(),
                        nome: arquivo.nome.clone(),
                        aliases: Vec::new(),
                        propriedades: Vec::new(),
                        mtime_ms: arquivo.mtime_ms,
                        tamanho: arquivo.tamanho,
                    },
                );
                continue;
            }
            if arquivo.extensao != "md" {
                continue;
            }
            if let Some(antiga) = anteriores.get(&arquivo.caminho) {
                if antiga.mtime_ms == arquivo.mtime_ms && antiga.tamanho == arquivo.tamanho {
                    entradas.insert(arquivo.caminho.clone(), antiga.clone());
                    continue;
                }
            }
            let (aliases, propriedades) = cabecalho_do_arquivo(&self.cofre.join(&arquivo.caminho));
            entradas.insert(
                arquivo.caminho.clone(),
                EntradaNota {
                    caminho: arquivo.caminho.clone(),
                    nome: arquivo.nome.clone(),
                    aliases,
                    propriedades,
                    mtime_ms: arquivo.mtime_ms,
                    tamanho: arquivo.tamanho,
                },
            );
        }
        let resolvedor = ResolvedorLinks::novo(varredura.arquivos.keys().cloned());

        let mut interno = self.travar();
        interno.entradas = entradas;
        interno.arquivos_extras = arquivos_extras;
        interno.resolvedor = resolvedor;
        interno.atualizado_em = Some(Instant::now());
    }

    /// Atualiza se nunca atualizou ou se o índice passou da idade máxima.
    pub fn atualizar_se_velho(&self, idade_maxima: Duration) {
        let velho = match self.travar().atualizado_em {
            None => true,
            Some(quando) => idade_maxima.is_zero() || quando.elapsed() >= idade_maxima,
        };
        if velho {
            self.atualizar();
        }
    }

    /// Força a próxima consulta a atualizar o índice.
    pub fn invalidar(&self) {
        self.travar().atualizado_em = None;
    }

    /// Resolve um link `[[...]]` para o caminho do arquivo, como o Obsidian faz.
    pub fn resolver(&self, link: &str, origem: &str) -> Option<String> {
        self.atualizar_se_velho(IDADE_PADRAO);
        self.travar().resolvedor.resolver(link, origem)
    }

    /// Todas as propriedades do cofre: as das notas e as declaradas em `.obsidian/types.json`,
    /// em ordem alfabética. O tipo declarado vale; senão, o mais usado nas notas.
    pub fn propriedades_conhecidas(&self) -> Vec<PropriedadeConhecida> {
        self.atualizar_se_velho(IDADE_PADRAO);
        // chave -> (usos, tipo -> usos desse tipo)
        let mut achadas: BTreeMap<String, (usize, BTreeMap<String, usize>)> = BTreeMap::new();
        {
            let interno = self.travar();
            for entrada in interno.entradas.values() {
                for (chave, tipo) in &entrada.propriedades {
                    let (usos, tipos) = achadas.entry(chave.clone()).or_default();
                    *usos += 1;
                    *tipos.entry(tipo.clone()).or_insert(0) += 1;
                }
            }
        }
        let declarados = tipos_declarados(&self.cofre);
        let mut lista: Vec<PropriedadeConhecida> = achadas
            .into_iter()
            .map(|(chave, (usos, tipos))| {
                let tipo = declarados
                    .iter()
                    .find(|(c, _)| *c == chave)
                    .map(|(_, t)| t.clone())
                    .or_else(|| {
                        tipos
                            .into_iter()
                            .max_by(|a, b| a.1.cmp(&b.1).then_with(|| b.0.cmp(&a.0)))
                            .map(|(t, _)| t)
                    })
                    .unwrap_or_else(|| "texto".to_string());
                PropriedadeConhecida { chave, tipo, usos }
            })
            .collect();
        for (chave, tipo) in declarados {
            if !lista.iter().any(|p| p.chave == chave) {
                lista.push(PropriedadeConhecida {
                    chave,
                    tipo,
                    usos: 0,
                });
            }
        }
        lista.sort_by(|a, b| {
            a.chave
                .to_lowercase()
                .cmp(&b.chave.to_lowercase())
                .then_with(|| a.chave.cmp(&b.chave))
        });
        lista
    }

    /// Quantidade de notas `.md` no índice.
    pub fn total_notas(&self) -> usize {
        self.travar().entradas.len()
    }

    /// Ordena as notas pela consulta e devolve até `limite` candidatos.
    fn ranquear(
        &self,
        consulta: &str,
        origem: Option<&str>,
        limite: usize,
        incluir_extras: bool,
    ) -> Vec<(EntradaNota, Option<String>)> {
        self.atualizar_se_velho(IDADE_PADRAO);
        let limite = limite.min(LIMITE_MAXIMO);
        let consulta = normalizar(consulta.trim());
        let pasta_origem = origem.map(pasta_de);
        let interno = self.travar();

        let iterador_entradas = || {
            let extras = if incluir_extras {
                Some(interno.arquivos_extras.values())
            } else {
                None
            };
            interno
                .entradas
                .values()
                .chain(extras.into_iter().flatten())
        };

        if consulta.is_empty() {
            let mut todas: Vec<&EntradaNota> = iterador_entradas().collect();
            todas.sort_by(|a, b| {
                b.mtime_ms
                    .cmp(&a.mtime_ms)
                    .then_with(|| a.caminho.cmp(&b.caminho))
            });
            return todas
                .into_iter()
                .take(limite)
                .map(|e| (e.clone(), None))
                .collect();
        }

        let consulta_com_ponto = consulta.contains('.');
        let mut candidatos: Vec<Candidato> = Vec::new();
        for entrada in iterador_entradas() {
            let mut melhor: Option<(u32, Option<String>)> =
                pontuar(&normalizar(&entrada.nome), &consulta).map(|p| (p, None));
            if incluir_extras {
                let nome_arquivo = entrada
                    .caminho
                    .rsplit('/')
                    .next()
                    .unwrap_or(&entrada.caminho);
                if let Some(p) = pontuar(&normalizar(nome_arquivo), &consulta) {
                    let pontos_arquivo = if consulta_com_ponto { p } else { p + 5 };
                    if melhor.as_ref().is_none_or(|(m, _)| pontos_arquivo < *m) {
                        melhor = Some((pontos_arquivo, None));
                    }
                }
            }
            for alias in &entrada.aliases {
                if let Some(p) = pontuar(&normalizar(alias), &consulta) {
                    let p = p + 10;
                    if melhor.as_ref().is_none_or(|(m, _)| p < *m) {
                        melhor = Some((p, Some(alias.clone())));
                    }
                }
            }
            if let Some((pontos, alias)) = melhor {
                candidatos.push(Candidato {
                    entrada,
                    pontos,
                    alias,
                    mesma_pasta: pasta_origem
                        .as_deref()
                        .is_some_and(|p| p == pasta_de(&entrada.caminho)),
                });
            }
        }
        candidatos.sort_by(|a, b| {
            a.pontos
                .cmp(&b.pontos)
                .then_with(|| b.mesma_pasta.cmp(&a.mesma_pasta))
                .then_with(|| {
                    a.entrada
                        .nome
                        .chars()
                        .count()
                        .cmp(&b.entrada.nome.chars().count())
                })
                .then_with(|| b.entrada.mtime_ms.cmp(&a.entrada.mtime_ms))
                .then_with(|| a.entrada.caminho.cmp(&b.entrada.caminho))
        });
        candidatos
            .into_iter()
            .take(limite)
            .map(|c| (c.entrada.clone(), c.alias))
            .collect()
    }

    /// Sugere notas `.md` pelo nome ou alias.
    pub fn sugerir_notas(&self, consulta: &str, limite: usize) -> Vec<SugestaoNota> {
        self.ranquear(consulta, None, limite, false)
            .into_iter()
            .map(|(e, alias)| SugestaoNota {
                pasta: pasta_de(&e.caminho),
                caminho: e.caminho,
                nome: e.nome,
                alias,
            })
            .collect()
    }

    /// Sugere notas `.md` e arquivos `.canvas` / `.base` pelo nome ou alias para abertura rápida.
    pub fn sugerir_abertura(&self, consulta: &str, limite: usize) -> Vec<SugestaoNota> {
        self.ranquear(consulta, None, limite, true)
            .into_iter()
            .map(|(e, alias)| SugestaoNota {
                pasta: pasta_de(&e.caminho),
                caminho: e.caminho,
                nome: e.nome,
                alias,
            })
            .collect()
    }

    /// Sugere links para o autocompletar. `origem` só desempata (a mesma pasta vem antes).
    pub fn sugerir_links(&self, consulta: &str, origem: &str, limite: usize) -> Vec<SugestaoLink> {
        let ranque = self.ranquear(consulta, Some(origem), limite, false);
        let interno = self.travar();
        let mut contagem: BTreeMap<String, usize> = BTreeMap::new();
        for entrada in interno.entradas.values() {
            *contagem.entry(entrada.nome.to_lowercase()).or_insert(0) += 1;
        }
        ranque
            .into_iter()
            .map(|(e, alias)| {
                let ambiguo = contagem.get(&e.nome.to_lowercase()).copied().unwrap_or(0) > 1;
                let base = if ambiguo {
                    e.caminho
                        .strip_suffix(".md")
                        .unwrap_or(&e.caminho)
                        .to_string()
                } else {
                    e.nome.clone()
                };
                let (texto_link, exibicao) = match &alias {
                    Some(a) => (format!("{base}|{a}"), a.clone()),
                    None => (base, e.nome.clone()),
                };
                SugestaoLink {
                    texto_link,
                    exibicao,
                    pasta: pasta_de(&e.caminho),
                    caminho: e.caminho,
                    alias,
                }
            })
            .collect()
    }

    /// Títulos (cabeçalhos) da nota, na ordem em que aparecem.
    pub fn titulos(&self, relativo: &str) -> ResultadoNota<Vec<TituloNota>> {
        let normalizado = caminho::normalizar_relativo(relativo)?;
        caminho::resolver_no_cofre(&self.cofre, &normalizado)?;
        let nota = ler_nota(&self.cofre, &normalizado)?;
        Ok(analisar_nota(&nota.texto)
            .cabecalhos
            .into_iter()
            .map(|c| TituloNota {
                nivel: c.nivel,
                texto: c.titulo,
            })
            .collect())
    }
}
