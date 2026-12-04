//! Reescrita dos links de uma nota quando arquivos mudam de nome ou de pasta. Só o texto de cada
//! link afetado muda: BOM, `\r\n` e todo o resto da nota ficam byte a byte como estavam.

use std::collections::BTreeMap;

use ai_ecosystem_index::links::ResolvedorLinks;
use ai_ecosystem_index::parser::analisar_nota;

/// O que a reescrita precisa saber sobre a mudança.
pub struct ContextoReescrita<'a> {
    /// Resolvedor com os arquivos do cofre antes da mudança.
    pub antes: &'a ResolvedorLinks,
    /// Resolvedor com os arquivos do cofre depois da mudança.
    pub depois: &'a ResolvedorLinks,
    /// Caminho antigo → caminho novo de cada arquivo movido.
    pub mapa: &'a BTreeMap<String, String>,
}

/// Texto da nota com os links reescritos e quantos links mudaram.
#[derive(Debug, Clone, PartialEq)]
pub struct TextoReescrito {
    pub texto: String,
    pub links: usize,
}

/// Tira o ".md" final, sem diferenciar maiúsculas.
fn sem_md(caminho: &str) -> Option<&str> {
    let corte = caminho.len().checked_sub(3)?;
    caminho
        .get(corte..)
        .filter(|fim| fim.eq_ignore_ascii_case(".md"))
        .and_then(|_| caminho.get(..corte))
}

/// Novo alvo de um wikilink cujo destino passou a ser `novo`. `caminho_link` é o alvo antigo antes
/// do "#", sem espaços nas pontas. Quem escreveu só o nome continua com só o nome (ou com o menor
/// sufixo de caminho que ainda resolve para `novo`); quem escreveu um caminho recebe o caminho
/// novo inteiro. A extensão ".md" só aparece se já aparecia.
pub fn novo_alvo_wikilink(
    caminho_link: &str,
    novo: &str,
    origem_depois: &str,
    depois: &ResolvedorLinks,
) -> String {
    let tinha_md = sem_md(caminho_link).is_some();
    let base = match sem_md(novo) {
        Some(sem) if !tinha_md => sem,
        _ => novo,
    };
    if caminho_link.contains('/') {
        return base.to_string();
    }
    let segmentos: Vec<&str> = base.split('/').collect();
    for quantos in 1..=segmentos.len() {
        let candidato = segmentos[segmentos.len() - quantos..].join("/");
        if depois.resolver(&candidato, origem_depois).as_deref() == Some(novo) {
            return candidato;
        }
    }
    base.to_string()
}

/// Espaços do começo do texto.
fn espacos_iniciais(texto: &str) -> &str {
    &texto[..texto.len() - texto.trim_start().len()]
}

/// Espaços do fim do texto.
fn espacos_finais(texto: &str) -> &str {
    &texto[texto.trim_end().len()..]
}

/// Reescreve um wikilink ou embed ("[[...]]" ou "![[...]]").
fn reescrever_wikilink(
    original: &str,
    prefixo: &str,
    novo: &str,
    origem_depois: &str,
    depois: &ResolvedorLinks,
) -> String {
    let Some(miolo) = original
        .get(prefixo.len()..)
        .and_then(|resto| resto.strip_suffix("]]"))
    else {
        return original.to_string();
    };
    let (alvo_bruto, resto) = match miolo.find('|') {
        Some(i) if miolo[..i].ends_with('\\') => (&miolo[..i - 1], &miolo[i - 1..]),
        Some(i) => (&miolo[..i], &miolo[i..]),
        None => (miolo, ""),
    };
    let ws_ini = espacos_iniciais(alvo_bruto);
    let ws_fim = espacos_finais(alvo_bruto);
    let nucleo = alvo_bruto.trim();
    let (caminho_bruto, sufixo) = match nucleo.find('#') {
        Some(i) => (&nucleo[..i], &nucleo[i..]),
        None => (nucleo, ""),
    };
    // Espaços entre o caminho e o "#" ficam como estavam.
    let ws_antes_sufixo = espacos_finais(caminho_bruto);
    let caminho_link = caminho_bruto.trim();
    if caminho_link.is_empty() {
        return original.to_string();
    }
    let alvo = novo_alvo_wikilink(caminho_link, novo, origem_depois, depois);
    format!("{prefixo}{ws_ini}{alvo}{ws_antes_sufixo}{sufixo}{ws_fim}{resto}]]")
}

/// Caminho novo para um link Markdown: sem ".md" se o caminho antigo não tinha.
fn caminho_markdown(antigo_codificado: &str, novo: &str) -> String {
    let antigo = antigo_codificado.replace("%20", " ");
    match sem_md(novo) {
        Some(sem) if sem_md(&antigo).is_none() => sem.to_string(),
        _ => novo.to_string(),
    }
}

/// Reescreve um link Markdown ("[texto](destino)" ou "![texto](destino)").
fn reescrever_markdown(original: &str, novo: &str) -> String {
    let Some(abre) = original.find("](") else {
        return original.to_string();
    };
    if !original.ends_with(')') {
        return original.to_string();
    }
    let inicio_destino = abre + 2;
    let fim_destino = original.len() - 1;
    if inicio_destino > fim_destino {
        return original.to_string();
    }
    let destino = &original[inicio_destino..fim_destino];

    let (inicio, fim, trocado) = if let Some(dentro) = destino.strip_prefix('<') {
        // "<caminho com espaços#âncora>": o caminho vai até o ">" (ou até o "#" antes dele).
        let Some(fecha) = dentro.find('>') else {
            return original.to_string();
        };
        let entre = &dentro[..fecha];
        let caminho = entre.find('#').map_or(entre, |i| &entre[..i]);
        if caminho.is_empty() {
            return original.to_string();
        }
        let inicio = inicio_destino + 1;
        (
            inicio,
            inicio + caminho.len(),
            caminho_markdown(caminho, novo),
        )
    } else {
        // O caminho codificado vai até o primeiro espaço (o resto é título) e até o "#".
        let pulo = espacos_iniciais(destino).len();
        let sem_espacos = &destino[pulo..];
        let ate_espaco = sem_espacos
            .find(char::is_whitespace)
            .map_or(sem_espacos, |i| &sem_espacos[..i]);
        let caminho = ate_espaco
            .find('#')
            .map_or(ate_espaco, |i| &ate_espaco[..i]);
        if caminho.is_empty() {
            return original.to_string();
        }
        let inicio = inicio_destino + pulo;
        (
            inicio,
            inicio + caminho.len(),
            caminho_markdown(caminho, novo).replace(' ', "%20"),
        )
    };
    format!("{}{}{}", &original[..inicio], trocado, &original[fim..])
}

/// Reescreve o texto inteiro de um link (wikilink, embed ou link Markdown) para apontar para
/// `novo`, mantendo apelido, seção, bloco, título e espaços. Outros formatos voltam como estão.
pub fn reescrever_original(
    original: &str,
    novo: &str,
    origem_depois: &str,
    depois: &ResolvedorLinks,
) -> String {
    if original.ends_with("]]") {
        if original.starts_with("![[") {
            return reescrever_wikilink(original, "![[", novo, origem_depois, depois);
        }
        if original.starts_with("[[") {
            return reescrever_wikilink(original, "[[", novo, origem_depois, depois);
        }
    }
    if !original.starts_with("[[")
        && (original.starts_with('[') || original.starts_with("!["))
        && original.ends_with(')')
    {
        return reescrever_markdown(original, novo);
    }
    original.to_string()
}

/// Troca de um trecho de uma linha: posição inicial, posição final e texto novo.
type Troca = (usize, usize, String);

/// Diz se a faixa cruza alguma das trocas já marcadas.
fn cruza(trocas: &[Troca], inicio: usize, fim: usize) -> bool {
    trocas.iter().any(|(a, b, _)| inicio < *b && *a < fim)
}

/// Wikilinks do frontmatter: "[[...]]" sem "[" nem "]" no meio, achados à mão.
fn trocas_do_frontmatter(
    linha: &str,
    origem_antes: &str,
    origem_depois: &str,
    ctx: &ContextoReescrita,
) -> Vec<Troca> {
    let mut trocas = Vec::new();
    let mut busca = 0;
    while let Some(relativo) = linha.get(busca..).and_then(|resto| resto.find("[[")) {
        let inicio = busca + relativo;
        let depois_abre = inicio + 2;
        let Some(rel_fecha) = linha[depois_abre..].find("]]") else {
            break;
        };
        let fim_miolo = depois_abre + rel_fecha;
        let miolo = &linha[depois_abre..fim_miolo];
        if miolo.is_empty() || miolo.contains('[') || miolo.contains(']') {
            busca = inicio + 1;
            continue;
        }
        let fim = fim_miolo + 2;
        let antes_barra = miolo.split('|').next().unwrap_or("");
        let alvo = antes_barra.strip_suffix('\\').unwrap_or(antes_barra).trim();
        if !alvo.is_empty() {
            if let Some(novo) = ctx
                .antes
                .resolver(alvo, origem_antes)
                .and_then(|destino| ctx.mapa.get(&destino))
            {
                let original = &linha[inicio..fim];
                let reescrito = reescrever_original(original, novo, origem_depois, ctx.depois);
                if reescrito != original {
                    trocas.push((inicio, fim, reescrito));
                }
            }
        }
        busca = fim;
    }
    trocas
}

/// Reescreve os links da nota (corpo e frontmatter) que apontam para arquivos do mapa. Devolve
/// `None` se nenhum link mudou.
pub fn reescrever_links(
    texto: &str,
    origem_antes: &str,
    origem_depois: &str,
    ctx: &ContextoReescrita,
) -> Option<TextoReescrito> {
    let (bom, corpo) = match texto.strip_prefix('\u{feff}') {
        Some(resto) => (true, resto),
        None => (false, texto),
    };
    if !corpo.contains("[[") && !corpo.contains("](") {
        return None;
    }
    let meta = analisar_nota(corpo);
    let linhas: Vec<&str> = corpo.split('\n').collect();
    let mut trocas_por_linha: BTreeMap<usize, Vec<Troca>> = BTreeMap::new();
    let mut links = 0usize;

    // Corpo. Os embeds vêm antes para que "[[X]]" não seja achado dentro de "![[X]]".
    for link in meta.embeds.iter().chain(meta.links.iter()) {
        let Some(linha) = linhas.get(link.linha) else {
            continue;
        };
        let Some(novo) = ctx
            .antes
            .resolver(&link.link, origem_antes)
            .and_then(|destino| ctx.mapa.get(&destino))
        else {
            continue;
        };
        let reescrito = reescrever_original(&link.original, novo, origem_depois, ctx.depois);
        if reescrito == link.original {
            continue;
        }
        let trocas = trocas_por_linha.entry(link.linha).or_default();
        let posicao = linha
            .match_indices(link.original.as_str())
            .map(|(inicio, _)| inicio)
            .find(|inicio| !cruza(trocas, *inicio, inicio + link.original.len()));
        if let Some(inicio) = posicao {
            trocas.push((inicio, inicio + link.original.len(), reescrito));
            links += 1;
        }
    }

    // Frontmatter: as linhas entre os dois "---".
    if let Some(fim) = meta.fim_frontmatter {
        for (indice, linha) in linhas.iter().enumerate().take(fim).skip(1) {
            let achadas = trocas_do_frontmatter(linha, origem_antes, origem_depois, ctx);
            if achadas.is_empty() {
                continue;
            }
            let trocas = trocas_por_linha.entry(indice).or_default();
            for troca in achadas {
                if !cruza(trocas, troca.0, troca.1) {
                    trocas.push(troca);
                    links += 1;
                }
            }
        }
    }

    if links == 0 {
        return None;
    }

    let mut novas: Vec<String> = linhas.iter().map(|linha| linha.to_string()).collect();
    for (indice, mut trocas) in trocas_por_linha {
        let Some(linha) = novas.get_mut(indice) else {
            continue;
        };
        // Da direita para a esquerda, para as posições das outras trocas não mudarem.
        trocas.sort_by_key(|troca| std::cmp::Reverse(troca.0));
        for (inicio, fim, reescrito) in trocas {
            linha.replace_range(inicio..fim, &reescrito);
        }
    }

    let mut saida = String::with_capacity(texto.len() + 64);
    if bom {
        saida.push('\u{feff}');
    }
    saida.push_str(&novas.join("\n"));
    Some(TextoReescrito {
        texto: saida,
        links,
    })
}
