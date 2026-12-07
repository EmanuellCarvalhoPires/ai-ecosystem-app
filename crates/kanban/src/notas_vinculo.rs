//! Extração de trechos/tags e listagem de notas do cofre para vínculos em tickets.

use std::collections::HashSet;
use std::fs::{self, File};
use std::io::Read;
use std::path::Path;
use std::time::UNIX_EPOCH;

use ai_ecosystem_index::parser::analisar_nota;
use ai_ecosystem_index::servico::AlcaBusca;
use serde::Serialize;
use serde_json::Value;

use crate::cofre::CofreNotas;
use crate::servico::{dobrar_texto, eh_conteudo_de_quadro};

/// Quantidade máxima de bytes lidos no cabeçalho para detectar quadros ou extrair trecho.
pub const BYTES_CABECALHO_QUADRO: usize = 4096;
/// Quantidade máxima de bytes lidos para extrair tags e trecho inicial de uma nota.
pub const BYTES_LEITURA_TRECHO: usize = 8192;

/// Resumo de nota do cofre para seletores de vínculos (notas e logs).
#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct NotaResumo {
    pub caminho: String,
    pub titulo: String,
    pub pasta: String,
    pub modificado_ms: i64,
    pub trecho: String,
    pub tags: Vec<String>,
}

/// Lê no máximo `limite` bytes de um arquivo como UTF-8 com substituição de bytes inválidos.
pub fn ler_inicio_arquivo(caminho: &Path, limite: usize) -> std::io::Result<String> {
    let mut arquivo = File::open(caminho)?;
    let mut buf = vec![0u8; limite];
    let mut total = 0usize;
    while total < limite {
        let lidos = arquivo.read(&mut buf[total..])?;
        if lidos == 0 {
            break;
        }
        total += lidos;
    }
    Ok(String::from_utf8_lossy(&buf[..total]).into_owned())
}

/// Informa rapidamente se uma nota `.md` do cofre é um quadro Kanban (`kanban-plugin` no frontmatter).
pub fn caminho_eh_quadro(cofre: &CofreNotas, caminho: &str) -> bool {
    let Ok((_, real)) = cofre.resolver_no_cofre(caminho, false) else {
        return false;
    };
    let Ok(cabecalho) = ler_inicio_arquivo(&real, BYTES_CABECALHO_QUADRO) else {
        return false;
    };
    eh_conteudo_de_quadro(&cabecalho)
}

/// Extrai tags declaradas no frontmatter (`tags` ou `tag`), sem `#`, sem duplicatas.
pub fn tags_do_frontmatter(frontmatter: Option<&serde_json::Map<String, Value>>) -> Vec<String> {
    let Some(fm) = frontmatter else {
        return Vec::new();
    };
    let valor = fm
        .get("tags")
        .filter(|v| !v.is_null())
        .or_else(|| fm.get("tag").filter(|v| !v.is_null()));
    let Some(valor) = valor else {
        return Vec::new();
    };

    let mut brutos: Vec<String> = Vec::new();
    match valor {
        Value::Array(itens) => {
            for item in itens {
                if let Some(s) = item.as_str() {
                    brutos.push(s.to_string());
                }
            }
        }
        Value::String(s) => {
            for parte in s.split(|c: char| c.is_whitespace() || c == ',') {
                if !parte.is_empty() {
                    brutos.push(parte.to_string());
                }
            }
        }
        _ => {}
    }

    let mut vistas = HashSet::new();
    let mut saida = Vec::new();
    for item in brutos {
        let limpa = item.trim().trim_start_matches('#');
        if limpa.is_empty() {
            continue;
        }
        if vistas.insert(limpa.to_lowercase()) {
            saida.push(limpa.to_string());
        }
    }
    saida
}

/// Remove a marcação Markdown de uma linha de texto para compor o trecho de resumo da nota.
pub fn limpar_marcacao_markdown(linha: &str) -> String {
    let mut s = linha.trim_start();
    while let Some(resto) = s.strip_prefix('>') {
        s = resto.strip_prefix(' ').unwrap_or(resto).trim_start();
    }

    // Marcador de lista não ordenada (`- `, `* `, `+ `) ou ordenada (`1. `, `1) `).
    if let Some(resto) = s
        .strip_prefix("- ")
        .or_else(|| s.strip_prefix("* "))
        .or_else(|| s.strip_prefix("+ "))
    {
        s = resto;
    } else {
        let digitos = s.bytes().take_while(|b| b.is_ascii_digit()).count();
        if digitos > 0 {
            let apos = &s[digitos..];
            if let Some(resto) = apos.strip_prefix(". ").or_else(|| apos.strip_prefix(") ")) {
                s = resto;
            }
        }
    }
    if let Some(resto) = s
        .strip_prefix("[ ] ")
        .or_else(|| s.strip_prefix("[x] "))
        .or_else(|| s.strip_prefix("[X] "))
    {
        s = resto;
    }

    // Remove embeds `![[...]]` e imagens `![alt](url)`.
    let mut sem_embeds = String::with_capacity(s.len());
    let mut resto = s;
    while !resto.is_empty() {
        if resto.starts_with("![[") {
            if let Some(fim) = resto.find("]]") {
                resto = &resto[fim + 2..];
                continue;
            }
        }
        if resto.starts_with("![") {
            if let Some(meio) = resto[2..].find("](") {
                let apos_meio = &resto[2 + meio + 2..];
                if let Some(fim) = apos_meio.find(')') {
                    resto = &apos_meio[fim + 1..];
                    continue;
                }
            }
        }
        if resto.starts_with("[[") {
            if let Some(fim) = resto[2..].find("]]") {
                let interno = &resto[2..2 + fim];
                let exibicao = if let Some((_, alias)) = interno.split_once('|') {
                    alias.trim().to_string()
                } else {
                    let sem_ancora = interno.split('#').next().unwrap_or(interno);
                    let base = sem_ancora.rsplit('/').next().unwrap_or(sem_ancora);
                    base.strip_suffix(".md")
                        .or_else(|| base.strip_suffix(".MD"))
                        .unwrap_or(base)
                        .trim()
                        .to_string()
                };
                sem_embeds.push_str(&exibicao);
                resto = &resto[2 + fim + 2..];
                continue;
            }
        }
        if resto.starts_with('[') {
            if let Some(meio) = resto[1..].find("](") {
                let texto_link = &resto[1..1 + meio];
                let apos_meio = &resto[1 + meio + 2..];
                if let Some(fim) = apos_meio.find(')') {
                    sem_embeds.push_str(texto_link);
                    resto = &apos_meio[fim + 1..];
                    continue;
                }
            }
        }
        let Some(ch) = resto.chars().next() else {
            break;
        };
        sem_embeds.push(ch);
        resto = &resto[ch.len_utf8()..];
    }

    // Remove tags HTML simples e marcas de ênfase / código inline.
    let mut limpo = String::with_capacity(sem_embeds.len());
    let mut em_tag = false;
    let chars: Vec<char> = sem_embeds.chars().collect();
    let mut i = 0usize;
    while i < chars.len() {
        let c = chars[i];
        if em_tag {
            if c == '>' {
                em_tag = false;
            }
            i += 1;
            continue;
        }
        if c == '<' && chars[i + 1..].contains(&'>') {
            em_tag = true;
            i += 1;
            continue;
        }
        if i + 1 < chars.len()
            && ((c == '*' && chars[i + 1] == '*')
                || (c == '_' && chars[i + 1] == '_')
                || (c == '~' && chars[i + 1] == '~')
                || (c == '=' && chars[i + 1] == '='))
        {
            i += 2;
            continue;
        }
        if c == '*' || c == '`' {
            i += 1;
            continue;
        }
        limpo.push(c);
        i += 1;
    }

    limpo.split_whitespace().collect::<Vec<_>>().join(" ")
}

fn eh_cabecalho_markdown(linha: &str) -> bool {
    let hashes = linha.bytes().take_while(|b| *b == b'#').count();
    if !(1..=6).contains(&hashes) {
        return false;
    }
    let resto = &linha[hashes..];
    resto.is_empty() || resto.starts_with(char::is_whitespace)
}

fn eh_regra_horizontal(linha: &str) -> bool {
    let sem_espacos: String = linha.chars().filter(|c| !c.is_whitespace()).collect();
    sem_espacos.chars().count() >= 3
        && (sem_espacos.chars().all(|c| c == '-')
            || sem_espacos.chars().all(|c| c == '*')
            || sem_espacos.chars().all(|c| c == '_'))
}

pub fn pular_frontmatter(texto: &str) -> &str {
    let sem_bom = texto.strip_prefix('\u{feff}').unwrap_or(texto);
    let apos_abertura = if let Some(r) = sem_bom.strip_prefix("---\r\n") {
        r
    } else if let Some(r) = sem_bom.strip_prefix("---\n") {
        r
    } else {
        return sem_bom;
    };

    if let Some(r) = apos_abertura
        .strip_prefix("---\r\n")
        .or_else(|| apos_abertura.strip_prefix("---\n"))
        .or_else(|| (apos_abertura == "---").then_some(""))
    {
        return r;
    }

    let mut offset = 0usize;
    for linha in apos_abertura.split_inclusive('\n') {
        let limpa = linha.trim_end_matches(['\r', '\n']);
        offset += linha.len();
        if limpa == "---" {
            return &apos_abertura[offset..];
        }
    }
    sem_bom
}

/// Primeira linha de texto útil de uma nota, ignorando frontmatter, títulos, tabelas,
/// blocos de código e comentários `%%`, limitada a `limite` caracteres e sem marcação Markdown.
pub fn trecho_da_nota(conteudo: &str, limite: usize) -> String {
    let corpo = pular_frontmatter(conteudo);
    let mut em_bloco_codigo = false;
    let mut em_comentario_obsidian = false;
    let mut em_comentario_html = false;

    for bruta in corpo.split('\n') {
        let linha = bruta.strip_suffix('\r').unwrap_or(bruta).trim();
        if linha.starts_with("```") || linha.starts_with("~~~") {
            em_bloco_codigo = !em_bloco_codigo;
            continue;
        }
        if em_bloco_codigo {
            continue;
        }
        if em_comentario_obsidian {
            if linha.contains("%%") {
                em_comentario_obsidian = false;
            }
            continue;
        }
        if let Some(resto) = linha.strip_prefix("%%") {
            if !resto.contains("%%") {
                em_comentario_obsidian = true;
            }
            continue;
        }
        if em_comentario_html {
            if linha.contains("-->") {
                em_comentario_html = false;
            }
            continue;
        }
        if let Some(resto) = linha.strip_prefix("<!--") {
            if !resto.contains("-->") {
                em_comentario_html = true;
            }
            continue;
        }
        if linha.is_empty()
            || eh_cabecalho_markdown(linha)
            || eh_regra_horizontal(linha)
            || linha.starts_with('|')
        {
            continue;
        }

        let limpo = limpar_marcacao_markdown(linha);
        if limpo.is_empty() {
            continue;
        }
        if limpo.chars().count() <= limite {
            return limpo;
        }
        let mut cortado: String = limpo.chars().take(limite.saturating_sub(1)).collect();
        cortado = cortado.trim_end().to_string();
        if limite > 0 {
            cortado.push('…');
        }
        return cortado;
    }

    String::new()
}

struct CandidataNota {
    caminho: String,
    titulo: String,
    pasta: String,
    modificado_ms: i64,
    tags: Vec<String>,
}

/// Lista notas `.md` do cofre, mais novas primeiro, filtrando por consulta sem acento e tag do frontmatter.
/// Quando `alca_busca` tem o índice aberto, evita revarrer o disco; caso contrário lê direto do `CofreNotas`.
pub fn listar_notas_para_vinculo(
    cofre: &CofreNotas,
    alca_busca: Option<&AlcaBusca>,
    consulta: &str,
    tag: Option<&str>,
    limite: usize,
) -> Vec<NotaResumo> {
    let raiz = cofre.raiz();
    let candidatas_indice = alca_busca.and_then(|alca| {
        alca.ler(|indice| {
            indice
                .notas()
                .map(|nota| {
                    let caminho = nota.arquivo.caminho.clone();
                    let pasta = caminho
                        .rsplit_once('/')
                        .map(|(p, _)| p.to_string())
                        .unwrap_or_default();
                    CandidataNota {
                        caminho,
                        titulo: nota.arquivo.nome.clone(),
                        pasta,
                        modificado_ms: nota.arquivo.mtime_ms,
                        tags: tags_do_frontmatter(nota.meta.frontmatter.as_ref()),
                    }
                })
                .collect::<Vec<_>>()
        })
    });

    let mut candidatas: Vec<CandidataNota> = candidatas_indice.unwrap_or_else(|| {
        cofre
            .listar_markdown()
            .into_iter()
            .map(|caminho| {
                let abs = raiz.join(&caminho);
                let modificado_ms = fs::metadata(&abs)
                    .ok()
                    .and_then(|m| m.modified().ok())
                    .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
                    .map_or(0, |d| i64::try_from(d.as_millis()).unwrap_or(i64::MAX));
                let tags = ler_inicio_arquivo(&abs, BYTES_LEITURA_TRECHO)
                    .ok()
                    .map(|txt| tags_do_frontmatter(analisar_nota(&txt).frontmatter.as_ref()))
                    .unwrap_or_default();
                let (pasta, nome_arq) = caminho
                    .rsplit_once('/')
                    .map(|(p, n)| (p.to_string(), n))
                    .unwrap_or((String::new(), caminho.as_str()));
                let titulo = nome_arq
                    .strip_suffix(".md")
                    .or_else(|| nome_arq.strip_suffix(".MD"))
                    .unwrap_or(nome_arq)
                    .to_string();
                CandidataNota {
                    caminho,
                    titulo,
                    pasta,
                    modificado_ms,
                    tags,
                }
            })
            .collect()
    });

    if let Some(tag_filtro) = tag {
        let alvo = tag_filtro.trim().trim_start_matches('#').to_lowercase();
        if !alvo.is_empty() {
            candidatas.retain(|c| c.tags.iter().any(|t| t.to_lowercase() == alvo));
        }
    }

    let consulta_limpa = dobrar_texto(consulta.trim());
    if !consulta_limpa.is_empty() {
        let termos: Vec<&str> = consulta_limpa.split_whitespace().collect();
        candidatas.retain(|c| {
            let alvo = format!(
                "{} {} {}",
                dobrar_texto(&c.titulo),
                dobrar_texto(&c.pasta),
                dobrar_texto(&c.caminho)
            );
            termos.iter().all(|t| alvo.contains(t))
        });
    }

    candidatas.sort_by(|a, b| {
        b.modificado_ms
            .cmp(&a.modificado_ms)
            .then_with(|| a.caminho.cmp(&b.caminho))
    });
    candidatas.truncate(limite);

    candidatas
        .into_iter()
        .map(|cand| {
            let trecho = ler_inicio_arquivo(&raiz.join(&cand.caminho), BYTES_LEITURA_TRECHO)
                .map(|txt| trecho_da_nota(&txt, 100))
                .unwrap_or_default();
            NotaResumo {
                caminho: cand.caminho,
                titulo: cand.titulo,
                pasta: cand.pasta,
                modificado_ms: cand.modificado_ms,
                trecho,
                tags: cand.tags,
            }
        })
        .collect()
}

#[cfg(test)]
mod testes {
    use super::*;

    #[test]
    fn trecho_da_nota_ignora_titulos_tabelas_e_codigo() {
        let nota = "\u{feff}---\ntitle: Exemplo\ntags: [projeto, log]\n---\n\n# Título Principal\n## Seção\n\n| Coluna A | Coluna B |\n| --- | --- |\n| 1 | 2 |\n\n```rust\nfn ignorar() {}\n```\n\n%% comentário simples %%\n%%\ncomentário\nmulti-linha\n%%\n<!-- html -->\n---\n\n> - **Primeiro** parágrafo com [[Pasta/Outra Nota|apelido]] e [link](https://exemplo.com)!\n";
        assert_eq!(
            trecho_da_nota(nota, 100),
            "Primeiro parágrafo com apelido e link!"
        );

        let longa = format!("# Cabeçalho\n\n{}", "a".repeat(120));
        let resumo = trecho_da_nota(&longa, 100);
        assert_eq!(resumo.chars().count(), 100);
        assert!(resumo.ends_with('…'));

        assert_eq!(trecho_da_nota("# Só título\n\n| a | b |\n", 100), "");
    }

    #[test]
    fn listar_notas_para_vinculo_filtra_por_tag_e_consulta_sem_acento() {
        let dir = tempfile::tempdir().unwrap();
        let pasta = dir.path().join("Projetos");
        fs::create_dir_all(&pasta).unwrap();
        fs::write(
            pasta.join("Atenção.md"),
            "---\ntags: [projeto, log]\n---\n# Cabeçalho\n\nResumo de **atenção**.\n",
        )
        .unwrap();
        fs::write(
            pasta.join("Outra.md"),
            "---\ntags: [rascunho]\n---\nConteúdo qualquer.\n",
        )
        .unwrap();

        let cofre = CofreNotas::abrir(dir.path().to_path_buf());
        let por_tag = listar_notas_para_vinculo(&cofre, None, "", Some("#projeto"), 10);
        assert_eq!(por_tag.len(), 1);
        assert_eq!(por_tag[0].titulo, "Atenção");
        assert_eq!(por_tag[0].trecho, "Resumo de atenção.");
        assert_eq!(por_tag[0].tags, vec!["projeto", "log"]);

        let por_consulta = listar_notas_para_vinculo(&cofre, None, "atencao", None, 10);
        assert_eq!(por_consulta.len(), 1);
        assert_eq!(por_consulta[0].caminho, "Projetos/Atenção.md");
    }
}
