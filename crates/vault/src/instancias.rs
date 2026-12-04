//! Descoberta, seleção e resolução de notas de instância (service notes) no cofre.

use std::collections::{BTreeMap, HashSet};
use std::fs;
use std::path::Path;

use ai_ecosystem_index::cofre::{varrer, Varredura};
use ai_ecosystem_index::parser::{analisar_nota, MetadadosNota};
use ai_ecosystem_index::texto::comparar_locale;
use serde_json::{Map, Value};

/// Uma nota de instância (ex.: conta Jira ou workspace Bitbucket) com seus campos de frontmatter.
#[derive(Debug, Clone, PartialEq)]
pub struct Instancia {
    pub id: String,
    pub nome_nota: String,
    pub caminho: String,
    pub campos: Map<String, Value>,
}

/// Normaliza uma tag para comparação: remove espaços externos, `#` inicial, `/` externas e passa para minúsculas.
pub fn normalizar_tag(tag: &str) -> String {
    let mut s = tag.trim();
    if let Some(sem_hash) = s.strip_prefix('#') {
        s = sem_hash;
    }
    s = s.trim_matches('/');
    s.to_lowercase()
}

/// Verifica se a lista de tags contém `procurada` ou alguma subtag dela (ex.: `a/b` casa `a`).
pub fn tem_tag(tags: &[String], procurada: &str) -> bool {
    let alvo = normalizar_tag(procurada);
    if alvo.is_empty() {
        return false;
    }
    let prefixo = format!("{alvo}/");
    tags.iter().any(|bruta| {
        let normalizada = normalizar_tag(bruta);
        normalizada == alvo || normalizada.starts_with(&prefixo)
    })
}

/// Nota markdown pré-analisada para reaproveitamento ao carregar múltiplas tags de serviço.
pub(crate) struct NotaAnalisada {
    pub nome_nota: String,
    pub caminho: String,
    pub tags: Vec<String>,
    pub frontmatter: Map<String, Value>,
}

/// Busca rápida sem diferenciar caixa (sem alocar quando a agulha é ASCII).
fn contem_sem_caixa(texto: &str, agulha_minuscula: &str) -> bool {
    if agulha_minuscula.is_empty() {
        return true;
    }
    if agulha_minuscula.is_ascii() {
        let nb = agulha_minuscula.as_bytes();
        return texto
            .as_bytes()
            .windows(nb.len())
            .any(|janela| janela.eq_ignore_ascii_case(nb));
    }
    texto.to_lowercase().contains(agulha_minuscula)
}

fn analisar_notas_cofre_filtradas(
    pasta_cofre: &Path,
    varredura: &Varredura,
    tags_alvo: Option<&[String]>,
) -> Vec<NotaAnalisada> {
    if let Some(tags) = tags_alvo {
        if tags.is_empty() {
            return Vec::new();
        }
    }
    let mut notas = Vec::new();
    for arquivo in varredura.arquivos.values() {
        if arquivo.extensao != "md" {
            continue;
        }
        let caminho_disco = arquivo
            .caminho
            .split('/')
            .fold(pasta_cofre.to_path_buf(), |acc, seg| acc.join(seg));
        let Ok(bytes) = fs::read(&caminho_disco) else {
            continue;
        };
        let texto_bruto = String::from_utf8_lossy(&bytes);
        let texto = texto_bruto.strip_prefix('\u{feff}').unwrap_or(&texto_bruto);
        if let Some(tags) = tags_alvo {
            if !tags.iter().any(|t| contem_sem_caixa(texto, t)) {
                continue;
            }
        }
        let meta = analisar_nota(texto);
        let tags = extrair_tags_nota(&meta);
        let frontmatter = meta.frontmatter.unwrap_or_default();
        notas.push(NotaAnalisada {
            nome_nota: arquivo.nome.clone(),
            caminho: arquivo.caminho.clone(),
            tags,
            frontmatter,
        });
    }
    notas
}

fn extrair_tags_nota(meta: &MetadadosNota) -> Vec<String> {
    let mut tags = meta.tags_todas();
    if let Some(fm) = &meta.frontmatter {
        if let Some(valor_tag) = fm.get("tag") {
            coletar_tags_frontmatter(valor_tag, &mut tags);
        }
    }
    tags
}

fn coletar_tags_frontmatter(valor: &Value, saida: &mut Vec<String>) {
    match valor {
        Value::Array(itens) => {
            for item in itens {
                match item {
                    Value::String(s) => saida.push(s.clone()),
                    Value::Number(n) => saida.push(n.to_string()),
                    Value::Bool(b) => saida.push(b.to_string()),
                    _ => {}
                }
            }
        }
        Value::String(s) => {
            for parte in s.split(|c: char| c.is_whitespace() || c == ',') {
                if !parte.is_empty() {
                    saida.push(parte.to_string());
                }
            }
        }
        _ => {}
    }
}

/// Seleciona e ordena instâncias de um conjunto pré-carregado de notas.
pub(crate) fn selecionar_instancias(
    notas: &[NotaAnalisada],
    service_tag: &str,
    exclude_tag: Option<&str>,
) -> Vec<Instancia> {
    let mut selecionadas: Vec<&NotaAnalisada> = notas
        .iter()
        .filter(|nota| {
            if tem_tag(&nota.tags, "log") {
                return false;
            }
            tem_tag(&nota.tags, service_tag)
                && exclude_tag.is_none_or(|ex| !tem_tag(&nota.tags, ex))
        })
        .collect();

    selecionadas.sort_by(|a, b| {
        comparar_locale(&a.nome_nota, &b.nome_nota).then_with(|| a.caminho.cmp(&b.caminho))
    });

    let nomes: Vec<String> = selecionadas.iter().map(|n| n.nome_nota.clone()).collect();
    let ids = ids_de_escolha(&nomes);

    selecionadas
        .into_iter()
        .zip(ids)
        .map(|(nota, id)| Instancia {
            id,
            nome_nota: nota.nome_nota.clone(),
            caminho: nota.caminho.clone(),
            campos: nota.frontmatter.clone(),
        })
        .collect()
}

/// Carrega do cofre todas as notas de instância que possuem `service_tag` (ou subtag)
/// e não possuem `exclude_tag`, usando o scanner e parser de `ai-ecosystem-index`.
pub fn carregar_instancias(
    pasta_cofre: &Path,
    service_tag: &str,
    exclude_tag: Option<&str>,
) -> Vec<Instancia> {
    let tag_norm = normalizar_tag(service_tag);
    if tag_norm.is_empty() {
        return Vec::new();
    }
    let varredura = varrer(pasta_cofre);
    let filtro = [tag_norm];
    let notas = analisar_notas_cofre_filtradas(pasta_cofre, &varredura, Some(&filtro));
    selecionar_instancias(&notas, service_tag, exclude_tag)
}

/// Como [`carregar_instancias`], mas para múltiplos pares `(service_tag, exclude_tag)` numa única
/// varredura já concluída, filtrando antes de rodar o parser completo das notas.
pub(crate) fn carregar_instancias_em_lote_com_varredura<'a>(
    pasta_cofre: &Path,
    varredura: &Varredura,
    pares: impl IntoIterator<Item = (&'a str, Option<&'a str>)>,
) -> BTreeMap<(String, Option<String>), Vec<Instancia>> {
    let lista_pares: Vec<(String, Option<String>)> = pares
        .into_iter()
        .map(|(tag, ex)| (tag.to_string(), ex.map(ToString::to_string)))
        .collect();
    let mut tags_alvo: Vec<String> = lista_pares
        .iter()
        .map(|(tag, _)| normalizar_tag(tag))
        .filter(|t| !t.is_empty())
        .collect();
    tags_alvo.sort();
    tags_alvo.dedup();

    let notas = analisar_notas_cofre_filtradas(pasta_cofre, varredura, Some(&tags_alvo));
    let mut mapa = BTreeMap::new();
    for (tag, ex) in lista_pares {
        let chave = (tag.clone(), ex.clone());
        if mapa.contains_key(&chave) {
            continue;
        }
        let instancias = if normalizar_tag(&tag).is_empty() {
            Vec::new()
        } else {
            selecionar_instancias(&notas, &tag, ex.as_deref())
        };
        mapa.insert(chave, instancias);
    }
    mapa
}

/// Port de `serviceChoices` do `registry.ts`:
/// remove o maior prefixo comum cortado após o último separador (`' '`, `'-'`, `'_'`),
/// desde que haja ao menos 2 nomes e todos os sufixos resultantes sejam únicos.
pub fn ids_de_escolha(nomes: &[String]) -> Vec<String> {
    if nomes.is_empty() {
        return Vec::new();
    }

    let mut prefixo = String::new();
    if nomes.len() >= 2 {
        prefixo = nomes[0].clone();
        for nome in &nomes[1..] {
            let bytes_comuns: usize = prefixo
                .chars()
                .zip(nome.chars())
                .take_while(|(a, b)| a == b)
                .map(|(c, _)| c.len_utf8())
                .sum();
            prefixo.truncate(bytes_comuns);
        }
        // Corta após o último separador: "Jira - A" (de Acme e Assets) vira "Jira - ".
        let corte = prefixo
            .rfind([' ', '-', '_'])
            .map_or("", |idx| &prefixo[..=idx]);
        prefixo = corte.to_string();
    }

    let ids: Vec<String> = nomes
        .iter()
        .map(|nome| {
            let restante = nome[prefixo.len()..].trim();
            if restante.is_empty() {
                nome.clone()
            } else {
                restante.to_string()
            }
        })
        .collect();

    let unicos: HashSet<&str> = ids.iter().map(String::as_str).collect();
    if unicos.len() == ids.len() {
        ids
    } else {
        nomes.to_vec()
    }
}

/// Port de `resolveServiceChoice` do `registry.ts`:
/// 1) `id` exato (antes de trim/lowercase);
/// 2) `id` ou `nome_nota` igual sem diferenciar maiúsculas (após trim);
/// 3) `id` ou `nome_nota` terminando com o texto sem diferenciar maiúsculas (após trim).
///
/// Retorna `Err` apenas quando uma camada encontra mais de uma instância (ambiguidade).
pub fn resolver_escolha_estrito<'a>(
    instancias: &'a [Instancia],
    texto: &str,
) -> Result<Option<&'a Instancia>, String> {
    let procurado = texto.trim().to_lowercase();
    if procurado.is_empty() {
        return Ok(None);
    }

    for camada in 0..3u8 {
        let encontradas: Vec<&Instancia> = instancias
            .iter()
            .filter(|i| match camada {
                0 => i.id == texto,
                1 => i.id.to_lowercase() == procurado || i.nome_nota.to_lowercase() == procurado,
                _ => {
                    i.id.to_lowercase().ends_with(&procurado)
                        || i.nome_nota.to_lowercase().ends_with(&procurado)
                }
            })
            .collect();
        if encontradas.len() == 1 {
            return Ok(Some(encontradas[0]));
        }
        if encontradas.len() > 1 {
            let ids = encontradas
                .iter()
                .map(|i| i.id.as_str())
                .collect::<Vec<_>>()
                .join(", ");
            return Err(format!(
                "\"{texto}\" matches more than one instance: {ids}. Use the full name."
            ));
        }
    }

    Ok(None)
}

/// Resolve uma escolha de instância segundo a regra do `resolveServiceChoice`,
/// retornando `None` caso não encontre ou seja ambígua.
pub fn resolver_escolha<'a>(instancias: &'a [Instancia], texto: &str) -> Option<&'a Instancia> {
    resolver_escolha_estrito(instancias, texto).ok().flatten()
}

#[cfg(test)]
mod tests {
    use super::*;
    use tempfile::TempDir;

    fn inst(id: &str, nome_nota: &str) -> Instancia {
        Instancia {
            id: id.to_string(),
            nome_nota: nome_nota.to_string(),
            caminho: format!("{nome_nota}.md"),
            campos: Map::new(),
        }
    }

    #[test]
    fn ids_de_escolha_remove_prefixo_comum_ate_separador() {
        let nomes = vec![
            "Jira - Acme".to_string(),
            "Jira - Assets".to_string(),
            "Jira - Globex".to_string(),
        ];
        assert_eq!(ids_de_escolha(&nomes), vec!["Acme", "Assets", "Globex"]);

        // Apenas um item não remove nada.
        assert_eq!(ids_de_escolha(&["Jira - Acme".into()]), vec!["Jira - Acme"]);

        // Prefixo em caractere acentuado sem separador no corte: mantém tudo.
        assert_eq!(
            ids_de_escolha(&["Água".into(), "Águia".into()]),
            vec!["Água", "Águia"]
        );

        // Quando sobra string vazia após cortar prefixo, mantém o nome completo daquela nota.
        assert_eq!(
            ids_de_escolha(&["Jira - ".into(), "Jira - Acme".into()]),
            vec!["Jira - ", "Acme"]
        );
    }

    #[test]
    fn ids_de_escolha_volta_ao_nome_completo_em_colisao() {
        let nomes = vec!["Jira - Dev".to_string(), "Jira - Dev".to_string()];
        assert_eq!(ids_de_escolha(&nomes), vec!["Jira - Dev", "Jira - Dev"]);
    }

    #[test]
    fn resolver_escolha_segue_as_tres_camadas_e_ambiguidade() {
        let lista = vec![
            inst("Acme", "Jira - Acme"),
            inst("Globex", "Jira Access - Globex"),
            inst("Globex Cloud", "Jira - Globex Cloud"),
            inst("Initech Cloud", "Jira - Initech Cloud"),
        ];

        assert_eq!(
            resolver_escolha(&lista, "Acme").map(|i| &*i.id),
            Some("Acme")
        );
        assert_eq!(
            resolver_escolha(&lista, "  jira - acme  ").map(|i| &*i.id),
            Some("Acme")
        );
        assert_eq!(
            resolver_escolha(&lista, "globex").map(|i| &*i.id),
            Some("Globex")
        );
        // Ambíguo ("cloud" casa com Globex Cloud e Initech Cloud)
        assert_eq!(resolver_escolha(&lista, "cloud"), None);
        let erro = resolver_escolha_estrito(&lista, "cloud").expect_err("ambiguidade");
        assert!(erro.contains("Globex Cloud, Initech Cloud"));
        assert_eq!(resolver_escolha(&lista, ""), None);
    }

    #[test]
    fn carregar_instancias_filtra_subtag_exclui_template_e_le_frontmatter() {
        let dir = TempDir::new().expect("tempdir");
        let raiz = dir.path();

        fs::write(
            raiz.join("Jira - Globex.md"),
            "---\ntags:\n  - atlassian/instance/prod\nurl: https://globex.atlassian.net\nauth_token: \"{{basic:GLOBEX}}\"\n---\nCorpo\n",
        )
        .expect("globex");
        fs::write(
            raiz.join("Jira - Acme.md"),
            "---\ntags: [\"#Atlassian/Instance\"]\nurl: https://acme.atlassian.net\n---\n",
        )
        .expect("acme");
        fs::write(
            raiz.join("Jira - Template.md"),
            "---\ntags: [atlassian/instance, template]\nurl: https://example.atlassian.net\n---\n",
        )
        .expect("template");

        let instancias = carregar_instancias(raiz, "atlassian/instance", Some("template"));
        assert_eq!(instancias.len(), 2);
        // Ordenado por locale ("Acme" antes de "Globex").
        assert_eq!(instancias[0].id, "Acme");
        assert_eq!(instancias[0].nome_nota, "Jira - Acme");
        assert_eq!(
            instancias[0].campos.get("url"),
            Some(&Value::String("https://acme.atlassian.net".into()))
        );
        assert_eq!(instancias[1].id, "Globex");
        assert_eq!(
            instancias[1].campos.get("auth_token"),
            Some(&Value::String("{{basic:GLOBEX}}".into()))
        );
    }

    #[test]
    fn carregar_instancias_exclui_notas_com_tag_log() {
        let dir = TempDir::new().expect("tempdir");
        let raiz = dir.path();

        fs::write(
            raiz.join("Jira - Acme.md"),
            "---\ntags: [atlassian/instance]\nurl: https://acme.atlassian.net\n---\n",
        )
        .expect("acme");
        fs::write(
            raiz.join("Jira - Globex.md"),
            "---\ntags: [atlassian/instance]\nurl: https://globex.atlassian.net\n---\n",
        )
        .expect("globex");

        // Nota de log que cita #atlassian/instance no corpo não pode vazar como instância.
        fs::write(
            raiz.join("03-11-2026 - 15h27 - Conversa lateral.md"),
            "---\ntags:\n  - log\n  - claude\n  - sessao/ativo\nsessao: abc\n---\nBuscando notas com #atlassian/instance no cofre.\n",
        )
        .expect("log conversa");

        // Subtag de log também deve ser excluída.
        fs::write(
            raiz.join("Log subtag.md"),
            "---\ntag: \"#log/gemini\"\n---\nMenção a #atlassian/instance.\n",
        )
        .expect("log subtag");

        let instancias = carregar_instancias(raiz, "atlassian/instance", Some("template"));
        assert_eq!(instancias.len(), 2);
        assert_eq!(instancias[0].id, "Acme");
        assert_eq!(instancias[0].nome_nota, "Jira - Acme");
        assert_eq!(instancias[1].id, "Globex");
        assert_eq!(instancias[1].nome_nota, "Jira - Globex");
    }
}
