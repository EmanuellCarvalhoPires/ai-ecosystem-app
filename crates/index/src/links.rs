//! Resolvedor de links, como o Obsidian (`getFirstLinkpathDest`, `resolvedLinks` e
//! `unresolvedLinks`). Os caminhos são relativos ao cofre, com "/".

use std::collections::{BTreeMap, HashMap};

use crate::parser::MetadadosNota;

/// Índice dos arquivos do cofre para resolver links sem varrer a lista inteira.
#[derive(Debug, Clone, Default)]
pub struct ResolvedorLinks {
    /// Caminho em minúsculas → caminho original.
    por_caminho: HashMap<String, String>,
    /// Nome do arquivo (último segmento, com extensão) em minúsculas → caminhos originais.
    por_nome: HashMap<String, Vec<String>>,
}

/// Último segmento do caminho.
fn nome_do_arquivo(caminho: &str) -> &str {
    caminho.rsplit('/').next().unwrap_or(caminho)
}

/// Pasta do caminho ("" na raiz).
fn pasta(caminho: &str) -> &str {
    caminho.rfind('/').map_or("", |i| &caminho[..i])
}

/// O nome tem extensão: um "." que não é o primeiro nem o último caractere.
fn tem_extensao(nome: &str) -> bool {
    nome.rfind('.').is_some_and(|i| i > 0 && i + 1 < nome.len())
}

/// Tira o ".md" final, sem diferenciar maiúsculas.
fn sem_md(caminho: &str) -> Option<&str> {
    let corte = caminho.len().checked_sub(3)?;
    caminho
        .get(corte..)
        .filter(|fim| fim.eq_ignore_ascii_case(".md"))
        .map(|_| &caminho[..corte])
}

/// Junta o caminho relativo ("./" ou "../") à pasta da origem. Como no Obsidian, ".." acima da
/// raiz é ignorado.
fn juntar_relativo(origem: &str, relativo: &str) -> String {
    let mut partes: Vec<&str> = pasta(origem).split('/').filter(|p| !p.is_empty()).collect();
    for parte in relativo.split('/') {
        match parte {
            "" | "." => {}
            ".." => {
                partes.pop();
            }
            outra => partes.push(outra),
        }
    }
    partes.join("/")
}

impl ResolvedorLinks {
    pub fn novo(caminhos: impl IntoIterator<Item = String>) -> Self {
        let mut resolvedor = Self::default();
        for caminho in caminhos {
            resolvedor.adicionar(&caminho);
        }
        resolvedor
    }

    pub fn adicionar(&mut self, caminho: &str) {
        let anterior = self
            .por_caminho
            .insert(caminho.to_lowercase(), caminho.to_string());
        if let Some(anterior) = anterior {
            self.tirar_do_nome(&anterior);
        }
        self.por_nome
            .entry(nome_do_arquivo(caminho).to_lowercase())
            .or_default()
            .push(caminho.to_string());
    }

    pub fn remover(&mut self, caminho: &str) {
        let chave = caminho.to_lowercase();
        if self.por_caminho.get(&chave).is_some_and(|c| c == caminho) {
            self.por_caminho.remove(&chave);
            self.tirar_do_nome(caminho);
        }
    }

    fn tirar_do_nome(&mut self, caminho: &str) {
        let nome = nome_do_arquivo(caminho).to_lowercase();
        if let Some(lista) = self.por_nome.get_mut(&nome) {
            lista.retain(|c| c != caminho);
            if lista.is_empty() {
                self.por_nome.remove(&nome);
            }
        }
    }

    /// Arquivo com o caminho exato (sem diferenciar maiúsculas), com ou sem ".md".
    fn exato(&self, caminho: &str) -> Option<String> {
        let chave = caminho.to_lowercase();
        self.por_caminho
            .get(&chave)
            .or_else(|| self.por_caminho.get(&format!("{chave}.md")))
            .cloned()
    }

    /// Destino do link (texto do link, como LinkNota::link) a partir da nota de origem, como o getFirstLinkpathDest do Obsidian.
    pub fn resolver(&self, link: &str, origem: &str) -> Option<String> {
        let mut linkpath = caminho_do_link(link);
        if linkpath.is_empty() {
            return Some(origem.to_string());
        }
        // Caminho relativo vira caminho a partir da raiz e segue a busca normal (exato ou pelo
        // fim do caminho): "../../../Nota" acima da raiz vira "Nota" e acha a nota em qualquer
        // pasta. "/" no começo é a raiz.
        let normalizado;
        if linkpath.starts_with("./") || linkpath.starts_with("../") {
            normalizado = juntar_relativo(origem, linkpath);
            linkpath = &normalizado;
        } else {
            linkpath = linkpath.trim_start_matches('/');
        }
        if let Some(achado) = self.exato(linkpath) {
            return Some(achado);
        }
        let alvo = linkpath.to_lowercase();
        let nome = nome_do_arquivo(&alvo);
        let sufixo = format!("/{alvo}");
        let mut candidatos: Vec<&String> = Vec::new();
        if tem_extensao(nome) {
            candidatos = self
                .por_nome
                .get(nome)
                .into_iter()
                .flatten()
                .filter(|c| {
                    let c = c.to_lowercase();
                    c == alvo || c.ends_with(&sufixo)
                })
                .collect();
        }
        // Sem extensão (ou com um "." que não achou anexo, como "[[Versão 2.0]]"): procura notas.
        if candidatos.is_empty() {
            candidatos = self
                .por_nome
                .get(&format!("{nome}.md"))
                .into_iter()
                .flatten()
                .filter(|c| {
                    let c = c.to_lowercase();
                    sem_md(&c).is_some_and(|s| s == alvo || s.ends_with(&sufixo))
                })
                .collect();
        }
        candidatos.sort_by(|a, b| {
            a.chars()
                .count()
                .cmp(&b.chars().count())
                .then_with(|| a.cmp(b))
        });
        let pasta_origem = pasta(origem).to_lowercase();
        candidatos
            .iter()
            .find(|c| pasta(c).to_lowercase() == pasta_origem)
            .or_else(|| candidatos.first())
            .map(|c| c.to_string())
    }

    /// Como resolvedLinks e unresolvedLinks do Obsidian para uma nota: (destino → vezes, link não resolvido → vezes), contando links, embeds e links do frontmatter.
    pub fn resolvidos(
        &self,
        meta: &MetadadosNota,
        origem: &str,
    ) -> (BTreeMap<String, u32>, BTreeMap<String, u32>) {
        let mut resolvidos = BTreeMap::new();
        let mut nao_resolvidos = BTreeMap::new();
        let todos = meta
            .links
            .iter()
            .chain(&meta.embeds)
            .map(|l| l.link.as_str())
            .chain(meta.links_frontmatter.iter().map(|l| l.link.as_str()));
        for link in todos {
            match self.resolver(link, origem) {
                Some(destino) => *resolvidos.entry(destino).or_insert(0) += 1,
                None => {
                    // O Obsidian guarda o não resolvido sem o ".md" final.
                    let caminho = caminho_do_link(link);
                    let chave = sem_md(caminho).unwrap_or(caminho);
                    *nao_resolvidos.entry(chave.to_string()).or_insert(0) += 1
                }
            }
        }
        (resolvidos, nao_resolvidos)
    }
}

/// Parte do link antes do primeiro "#", com trim.
fn caminho_do_link(link: &str) -> &str {
    link.split('#').next().unwrap_or("").trim()
}

#[cfg(test)]
mod testes {
    use super::*;
    use crate::parser::analisar_nota;

    fn resolvedor(caminhos: &[&str]) -> ResolvedorLinks {
        ResolvedorLinks::novo(caminhos.iter().map(|c| c.to_string()))
    }

    #[test]
    fn dois_readme_prefere_a_mesma_pasta_e_depois_o_mais_curto() {
        let r = resolvedor(&["A/README.md", "BB/README.md", "A/x.md", "C/y.md"]);
        assert_eq!(
            r.resolver("README", "A/x.md").as_deref(),
            Some("A/README.md")
        );
        assert_eq!(
            r.resolver("README", "C/y.md").as_deref(),
            Some("A/README.md")
        );
        let r = resolvedor(&["Longa/README.md", "B/README.md", "C/y.md"]);
        assert_eq!(
            r.resolver("README", "C/y.md").as_deref(),
            Some("B/README.md")
        );
        // Empate no tamanho: ordem alfabética.
        let r = resolvedor(&["Z/README.md", "B/README.md"]);
        assert_eq!(
            r.resolver("README", "C/y.md").as_deref(),
            Some("B/README.md")
        );
    }

    #[test]
    fn caminho_parcial_e_exato() {
        let r = resolvedor(&["Raiz/Pasta/Nota.md", "Outra/Nota.md", "Nota.md"]);
        assert_eq!(
            r.resolver("Pasta/Nota", "x.md").as_deref(),
            Some("Raiz/Pasta/Nota.md")
        );
        assert_eq!(
            r.resolver("Outra/Nota.md#Seção", "x.md").as_deref(),
            Some("Outra/Nota.md")
        );
        assert_eq!(r.resolver("Nota", "Raiz/z.md").as_deref(), Some("Nota.md"));
        assert_eq!(r.resolver("asta/Nota", "x.md"), None);
    }

    #[test]
    fn sem_diferenciar_maiusculas() {
        let r = resolvedor(&["Projetos/Minha Nota.md"]);
        assert_eq!(
            r.resolver("minha nota", "x.md").as_deref(),
            Some("Projetos/Minha Nota.md")
        );
        assert_eq!(
            r.resolver("PROJETOS/MINHA NOTA.MD", "x.md").as_deref(),
            Some("Projetos/Minha Nota.md")
        );
    }

    #[test]
    fn caminho_relativo() {
        let r = resolvedor(&["A/B/Nota.md", "A/C/origem.md", "A/C/Irma.md", "Nota.md"]);
        assert_eq!(
            r.resolver("../B/Nota", "A/C/origem.md").as_deref(),
            Some("A/B/Nota.md")
        );
        assert_eq!(
            r.resolver("./Irma.md", "A/C/origem.md").as_deref(),
            Some("A/C/Irma.md")
        );
        assert_eq!(r.resolver("./Nota", "A/C/origem.md"), None);
    }

    #[test]
    fn caminho_relativo_acima_da_raiz_e_raiz_absoluta() {
        let r = resolvedor(&["Docs/Guias/Passo.md", "A/B/origem.md"]);
        // ".." a mais é ignorado; o caminho que sobra segue a busca normal.
        assert_eq!(
            r.resolver("../../../../Docs/Guias/Passo", "A/B/origem.md")
                .as_deref(),
            Some("Docs/Guias/Passo.md")
        );
        assert_eq!(
            r.resolver("../../../Passo", "A/B/origem.md").as_deref(),
            Some("Docs/Guias/Passo.md")
        );
        // Depois de normalizado, o caminho precisa bater pelo fim.
        assert_eq!(r.resolver("../Passo", "A/B/origem.md"), None);
        assert_eq!(
            r.resolver("/Docs/Guias/Passo", "x.md").as_deref(),
            Some("Docs/Guias/Passo.md")
        );
        // ".." no meio de caminho que não começa com "./" ou "../" não é resolvido.
        assert_eq!(r.resolver("Docs/x/../Guias/Passo", "y.md"), None);
    }

    #[test]
    fn nao_resolvido_sem_md_no_fim() {
        let r = resolvedor(&[]);
        let meta = analisar_nota("[a](Pasta/Falta.md) [[Falta.md#Parte]] [[Outra]]");
        let (_, nao_resolvidos) = r.resolvidos(&meta, "x.md");
        let esperado: BTreeMap<String, u32> = [
            ("Pasta/Falta".to_string(), 1),
            ("Falta".to_string(), 1),
            ("Outra".to_string(), 1),
        ]
        .into();
        assert_eq!(nao_resolvidos, esperado);
    }

    #[test]
    fn anexos_com_extensao() {
        let r = resolvedor(&["Anexos/imagem.png", "Notas/Versão 2.0.md"]);
        assert_eq!(
            r.resolver("imagem.png", "x.md").as_deref(),
            Some("Anexos/imagem.png")
        );
        assert_eq!(
            r.resolver("Versão 2.0", "x.md").as_deref(),
            Some("Notas/Versão 2.0.md")
        );
        assert_eq!(r.resolver("foto.jpg", "x.md"), None);
    }

    #[test]
    fn link_so_com_secao_resolve_para_a_propria_nota() {
        let r = resolvedor(&["A/x.md"]);
        assert_eq!(r.resolver("#Seção", "A/x.md").as_deref(), Some("A/x.md"));
    }

    #[test]
    fn adicionar_e_remover() {
        let mut r = resolvedor(&[]);
        assert_eq!(r.resolver("Nova", "x.md"), None);
        r.adicionar("P/Nova.md");
        assert_eq!(r.resolver("Nova", "x.md").as_deref(), Some("P/Nova.md"));
        r.remover("P/Nova.md");
        assert_eq!(r.resolver("Nova", "x.md"), None);
    }

    #[test]
    fn resolvidos_e_nao_resolvidos() {
        let r = resolvedor(&["A/x.md", "Outra.md", "img.png"]);
        let meta = analisar_nota(
            "---\nup: \"[[Outra]]\"\n---\n[[Outra#Parte]] ![[img.png]] [[Inexistente]] [[#Aqui]]",
        );
        let (resolvidos, nao_resolvidos) = r.resolvidos(&meta, "A/x.md");
        let esperado: BTreeMap<String, u32> = [
            ("A/x.md".to_string(), 1),
            ("Outra.md".to_string(), 2),
            ("img.png".to_string(), 1),
        ]
        .into();
        assert_eq!(resolvidos, esperado);
        let esperado: BTreeMap<String, u32> = [("Inexistente".to_string(), 1)].into();
        assert_eq!(nao_resolvidos, esperado);
    }

    #[test]
    fn nao_resolvido_usa_o_caminho_sem_subcaminho() {
        let r = resolvedor(&[]);
        let meta = analisar_nota("[[Falta#Seção]] [[Falta]]");
        let (_, nao_resolvidos) = r.resolvidos(&meta, "x.md");
        let esperado: BTreeMap<String, u32> = [("Falta".to_string(), 2)].into();
        assert_eq!(nao_resolvidos, esperado);
    }
}
