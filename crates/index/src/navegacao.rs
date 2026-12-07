//! Navegação do cofre para a interface do app: árvore de arquivos, tags, menções, links de saída,
//! cabeçalhos, grafo de ligações e busca. Funções puras sobre o [`IndiceCofre`]; quem chama cuida
//! da trava do índice.

use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet, VecDeque};

use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::cofre::{IndiceCofre, NotaIndexada};
use crate::formato::Achado;
use crate::motor::{MotorNotas, ParamsBusca};
use crate::parser::Cabecalho;

/// Tamanho máximo do texto de uma ocorrência de menção, em caracteres.
const MAXIMO_TEXTO_OCORRENCIA: usize = 300;

/// Limite máximo de resultados da busca.
const MAXIMO_RESULTADOS_BUSCA: usize = 200;

/// Profundidade máxima do grafo local.
const MAXIMA_PROFUNDIDADE_GRAFO: u32 = 5;

/// Número máximo de nós devolvidos pelo grafo.
pub const MAXIMO_NOS_GRAFO: usize = 5000;

/// Notas do índice em ordem de caminho.
fn notas_ordenadas(indice: &IndiceCofre) -> Vec<&NotaIndexada> {
    let mut notas: Vec<&NotaIndexada> = indice.notas().collect();
    notas.sort_by(|a, b| a.arquivo.caminho.cmp(&b.arquivo.caminho));
    notas
}

/// Último segmento do caminho.
fn ultimo_segmento(caminho: &str) -> &str {
    caminho.rsplit('/').next().unwrap_or(caminho)
}

// ---------------------------------------------------------------------------
// Árvore
// ---------------------------------------------------------------------------

/// Pasta ou arquivo do cofre.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct EntradaArvore {
    pub caminho: String,
    pub nome: String,
    pub extensao: String,
    pub eh_pasta: bool,
    pub tamanho: u64,
    pub mtime_ms: i64,
}

/// Mudanças incrementais na árvore do cofre para um conjunto de caminhos.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct DeltaArvore {
    pub atualizadas: Vec<EntradaArvore>,
    pub removidas: Vec<String>,
}

fn entrada_pasta(caminho: &str) -> EntradaArvore {
    EntradaArvore {
        caminho: caminho.to_string(),
        nome: ultimo_segmento(caminho).to_string(),
        extensao: String::new(),
        eh_pasta: true,
        tamanho: 0,
        mtime_ms: 0,
    }
}

fn entrada_arquivo(arquivo: &crate::cofre::ArquivoCofre) -> EntradaArvore {
    EntradaArvore {
        caminho: arquivo.caminho.clone(),
        nome: arquivo.nome.clone(),
        extensao: arquivo.extensao.clone(),
        eh_pasta: false,
        tamanho: arquivo.tamanho,
        mtime_ms: arquivo.mtime_ms,
    }
}

fn normalizar_caminho_delta(caminho: &str) -> String {
    caminho.replace('\\', "/").trim_matches('/').to_string()
}

fn incluir_ancestrais(
    indice: &IndiceCofre,
    caminho: &str,
    atualizadas: &mut BTreeMap<String, EntradaArvore>,
) {
    for (i, _) in caminho.match_indices('/') {
        let ancestral = &caminho[..i];
        if !ancestral.is_empty()
            && !atualizadas.contains_key(ancestral)
            && indice.pastas().contains(ancestral)
        {
            atualizadas.insert(ancestral.to_string(), entrada_pasta(ancestral));
        }
    }
}

/// Todas as pastas e depois todos os arquivos visíveis do cofre, cada grupo em ordem de caminho.
pub fn arvore(indice: &IndiceCofre) -> Vec<EntradaArvore> {
    let pastas = indice.pastas().iter().map(|p| entrada_pasta(p));
    let arquivos = indice.arquivos().values().map(entrada_arquivo);
    pastas.chain(arquivos).collect()
}

/// Calcula o delta incremental da árvore para os caminhos informados: entradas presentes no índice
/// (incluindo pastas ancestrais) vão em `atualizadas`; caminhos ausentes vão em `removidas`.
pub fn arvore_delta(indice: &IndiceCofre, caminhos: &[String]) -> DeltaArvore {
    let mut atualizadas: BTreeMap<String, EntradaArvore> = BTreeMap::new();
    let mut removidas: BTreeSet<String> = BTreeSet::new();

    for bruto in caminhos {
        let caminho = normalizar_caminho_delta(bruto);
        if caminho.is_empty() {
            continue;
        }
        if let Some(arquivo) = indice.arquivos().get(&caminho) {
            incluir_ancestrais(indice, &caminho, &mut atualizadas);
            atualizadas.insert(caminho, entrada_arquivo(arquivo));
        } else if indice.pastas().contains(&caminho) {
            incluir_ancestrais(indice, &caminho, &mut atualizadas);
            atualizadas.insert(caminho.clone(), entrada_pasta(&caminho));
        } else {
            removidas.insert(caminho);
        }
    }

    removidas.retain(|c| !atualizadas.contains_key(c));

    DeltaArvore {
        atualizadas: atualizadas.into_values().collect(),
        removidas: removidas.into_iter().collect(),
    }
}

// ---------------------------------------------------------------------------
// Tags
// ---------------------------------------------------------------------------

/// Tag e quantas notas a usam (ela ou uma subtag).
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct TagContagem {
    pub tag: String,
    pub total: usize,
}

/// A tag e cada prefixo dela ("a/b/c" → "a", "a/b" e "a/b/c"), sem partes vazias.
fn tag_e_pais(tag: &str) -> Vec<&str> {
    let mut saida: Vec<&str> = tag
        .match_indices('/')
        .map(|(i, _)| &tag[..i])
        .filter(|p| !p.is_empty())
        .collect();
    saida.push(tag);
    saida
}

/// Indica se o texto parece ruído e não uma tag de verdade: só dígitos ("#2024"), uma única letra
/// ("#a") ou um código de cor hexadecimal ("#1b1815", "#F3F4F6", "#23645A") que veio de CSS ou de
/// exemplos de cor nas notas. Só vale para a lista de tags da interface; a análise das notas não muda.
fn tag_ruidosa(tag: &str) -> bool {
    if tag.contains('/') {
        return false;
    }
    let tamanho = tag.chars().count();
    if tamanho <= 1 || tag.chars().all(|c| c.is_ascii_digit()) {
        return true;
    }
    let hexadecimal = tag.chars().all(|c| c.is_ascii_hexdigit());
    let tem_digito = tag.chars().any(|c| c.is_ascii_digit());
    hexadecimal && tem_digito && matches!(tamanho, 3 | 4 | 6 | 8)
}

/// Tags do cofre com o número de notas de cada uma; uma subtag conta também nas tags acima dela.
/// Tags que são só ruído (números, uma letra, cores hexadecimais) ficam de fora.
/// Maiúsculas e minúsculas se juntam; o texto exibido é a primeira forma vista.
pub fn tags(indice: &IndiceCofre) -> Vec<TagContagem> {
    let mut contagem: BTreeMap<String, (String, HashSet<&str>)> = BTreeMap::new();
    for nota in notas_ordenadas(indice) {
        let caminho = nota.arquivo.caminho.as_str();
        for tag in nota.meta.tags_todas() {
            if tag.is_empty() || tag_ruidosa(&tag) {
                continue;
            }
            for parte in tag_e_pais(&tag) {
                contagem
                    .entry(parte.to_lowercase())
                    .or_insert_with(|| (parte.to_string(), HashSet::new()))
                    .1
                    .insert(caminho);
            }
        }
    }
    contagem
        .into_values()
        .map(|(tag, notas)| TagContagem {
            tag,
            total: notas.len(),
        })
        .collect()
}

/// Notas com a tag ou com uma subtag dela, sem diferenciar maiúsculas; caminhos ordenados.
pub fn notas_com_tag(indice: &IndiceCofre, tag: &str) -> Vec<String> {
    let alvo = tag.strip_prefix('#').unwrap_or(tag).to_lowercase();
    if alvo.is_empty() {
        return Vec::new();
    }
    let prefixo = format!("{alvo}/");
    notas_ordenadas(indice)
        .into_iter()
        .filter(|nota| {
            nota.meta.tags_todas().iter().any(|t| {
                let t = t.to_lowercase();
                t == alvo || t.starts_with(&prefixo)
            })
        })
        .map(|nota| nota.arquivo.caminho.clone())
        .collect()
}

// ---------------------------------------------------------------------------
// Menções, links de saída e cabeçalhos
// ---------------------------------------------------------------------------

/// Um ponto da nota de origem que aponta para a nota. `linha` conta a partir de 1; `None` para
/// links do frontmatter.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Ocorrencia {
    pub linha: Option<usize>,
    pub texto: String,
}

/// Nota que menciona outra, com as ocorrências.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Mencao {
    pub origem: String,
    pub ocorrencias: Vec<Ocorrencia>,
}

/// Texto da linha (a partir de 0), sem "\r" final e com trim, cortado em 300 caracteres.
fn texto_da_linha(texto: &str, linha: usize) -> Option<String> {
    let bruta = texto.split('\n').nth(linha)?;
    let limpa = bruta.strip_suffix('\r').unwrap_or(bruta).trim();
    if limpa.chars().count() > MAXIMO_TEXTO_OCORRENCIA {
        let cortada: String = limpa.chars().take(MAXIMO_TEXTO_OCORRENCIA).collect();
        Some(format!("{cortada}..."))
    } else {
        Some(limpa.to_string())
    }
}

/// Notas que apontam para `caminho` (links, embeds e links do frontmatter), em ordem de caminho.
pub fn mencoes(indice: &IndiceCofre, caminho: &str) -> Vec<Mencao> {
    let resolvedor = indice.resolvedor();
    let mut saida = Vec::new();
    for nota in notas_ordenadas(indice) {
        let origem = nota.arquivo.caminho.as_str();
        if origem == caminho {
            continue;
        }
        let mut ocorrencias = Vec::new();
        // O texto da origem só é lido se houver alguma ocorrência no corpo.
        let mut texto: Option<Option<String>> = None;
        for l in nota.meta.links.iter().chain(nota.meta.embeds.iter()) {
            if resolvedor.resolver(&l.link, origem).as_deref() != Some(caminho) {
                continue;
            }
            let lido = texto.get_or_insert_with(|| indice.ler_texto(origem).ok());
            let linha_texto = lido
                .as_deref()
                .and_then(|t| texto_da_linha(t, l.linha))
                .unwrap_or_else(|| l.original.clone());
            ocorrencias.push(Ocorrencia {
                linha: Some(l.linha + 1),
                texto: linha_texto,
            });
        }
        for lf in &nota.meta.links_frontmatter {
            if resolvedor.resolver(&lf.link, origem).as_deref() == Some(caminho) {
                ocorrencias.push(Ocorrencia {
                    linha: None,
                    texto: format!("{}: [[{}]]", lf.chave, lf.link),
                });
            }
        }
        if !ocorrencias.is_empty() {
            saida.push(Mencao {
                origem: origem.to_string(),
                ocorrencias,
            });
        }
    }
    saida
}

/// Link que sai da nota. `destino` é `None` quando não resolve; `linha` conta a partir de 1 e é
/// `None` para links do frontmatter.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct LinkSaida {
    pub link: String,
    pub destino: Option<String>,
    pub linha: Option<usize>,
}

/// Links, embeds e links do frontmatter da nota, nessa ordem; nota inexistente devolve vazio.
pub fn links_saida(indice: &IndiceCofre, caminho: &str) -> Vec<LinkSaida> {
    let Some(nota) = indice.nota(caminho) else {
        return Vec::new();
    };
    let resolvedor = indice.resolvedor();
    let corpo = nota
        .meta
        .links
        .iter()
        .chain(nota.meta.embeds.iter())
        .map(|l| LinkSaida {
            link: l.link.clone(),
            destino: resolvedor.resolver(&l.link, caminho),
            linha: Some(l.linha + 1),
        });
    let frontmatter = nota.meta.links_frontmatter.iter().map(|lf| LinkSaida {
        link: lf.link.clone(),
        destino: resolvedor.resolver(&lf.link, caminho),
        linha: None,
    });
    corpo.chain(frontmatter).collect()
}

/// Cabeçalhos da nota (linha a partir de 0); nota inexistente devolve vazio.
pub fn cabecalhos(indice: &IndiceCofre, caminho: &str) -> Vec<Cabecalho> {
    indice
        .nota(caminho)
        .map(|n| n.meta.cabecalhos.clone())
        .unwrap_or_default()
}

// ---------------------------------------------------------------------------
// Grafo
// ---------------------------------------------------------------------------

/// Opções do grafo. `centro` com `profundidade` (1 a 5) monta o grafo local.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Default)]
#[serde(default)]
pub struct OpcoesGrafo {
    pub incluir_anexos: bool,
    pub incluir_tags: bool,
    pub incluir_orfas: bool,
    pub incluir_nao_resolvidos: bool,
    pub filtro_caminho: Option<String>,
    pub centro: Option<String>,
    pub profundidade: u32,
}

/// Nó do grafo. `tipo` é "nota", "anexo", "tag" ou "nao-resolvido"; `grau` é o número de vizinhos
/// distintos.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct NoGrafo {
    pub id: String,
    pub rotulo: String,
    pub tipo: String,
    pub grau: usize,
}

/// Ligação de `de` para `para` (ids de nós).
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct ArestaGrafo {
    pub de: String,
    pub para: String,
}

/// Grafo de ligações do cofre. `truncado` indica que passou de [`MAXIMO_NOS_GRAFO`] nós.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Grafo {
    pub nos: Vec<NoGrafo>,
    pub arestas: Vec<ArestaGrafo>,
    pub truncado: bool,
}

fn novo_no(id: String, rotulo: String, tipo: &str) -> NoGrafo {
    NoGrafo {
        id,
        rotulo,
        tipo: tipo.to_string(),
        grau: 0,
    }
}

/// Vizinhos distintos de cada nó (ligação em qualquer sentido).
fn vizinhos(arestas: &BTreeSet<(String, String)>) -> HashMap<&str, HashSet<&str>> {
    let mut mapa: HashMap<&str, HashSet<&str>> = HashMap::new();
    for (de, para) in arestas {
        mapa.entry(de.as_str()).or_default().insert(para.as_str());
        mapa.entry(para.as_str()).or_default().insert(de.as_str());
    }
    mapa
}

/// Acerta o grau de cada nó pelas arestas atuais.
fn recalcular_grau(nos: &mut BTreeMap<String, NoGrafo>, arestas: &BTreeSet<(String, String)>) {
    let mapa = vizinhos(arestas);
    for (id, no) in nos.iter_mut() {
        no.grau = mapa.get(id.as_str()).map_or(0, HashSet::len);
    }
}

/// Grafo de notas, anexos, tags e links não resolvidos, conforme as opções.
pub fn grafo(indice: &IndiceCofre, opcoes: &OpcoesGrafo) -> Grafo {
    let resolvedor = indice.resolvedor();
    let filtro = opcoes
        .filtro_caminho
        .as_deref()
        .filter(|f| !f.is_empty())
        .map(str::to_lowercase);

    // 1. Nós de nota.
    let mantidas: Vec<&NotaIndexada> = notas_ordenadas(indice)
        .into_iter()
        .filter(|n| {
            filtro
                .as_deref()
                .is_none_or(|f| n.arquivo.caminho.to_lowercase().contains(f))
        })
        .collect();
    let mut nos: BTreeMap<String, NoGrafo> = mantidas
        .iter()
        .map(|n| {
            let id = n.arquivo.caminho.clone();
            (id.clone(), novo_no(id, n.arquivo.nome.clone(), "nota"))
        })
        .collect();
    let mut arestas: BTreeSet<(String, String)> = BTreeSet::new();

    // 2. Links, embeds e links do frontmatter.
    for nota in &mantidas {
        let origem = nota.arquivo.caminho.as_str();
        let links = nota
            .meta
            .links
            .iter()
            .chain(nota.meta.embeds.iter())
            .map(|l| l.link.as_str())
            .chain(nota.meta.links_frontmatter.iter().map(|l| l.link.as_str()));
        for link in links {
            match resolvedor.resolver(link, origem) {
                Some(destino) if destino == origem => {}
                Some(destino) if nos.get(&destino).is_some_and(|n| n.tipo == "nota") => {
                    arestas.insert((origem.to_string(), destino));
                }
                Some(destino) => {
                    let eh_nota = indice
                        .arquivos()
                        .get(&destino)
                        .map_or(destino.to_lowercase().ends_with(".md"), |a| {
                            a.extensao == "md"
                        });
                    if eh_nota || !opcoes.incluir_anexos {
                        continue;
                    }
                    nos.entry(destino.clone()).or_insert_with(|| {
                        novo_no(
                            destino.clone(),
                            ultimo_segmento(&destino).to_string(),
                            "anexo",
                        )
                    });
                    arestas.insert((origem.to_string(), destino));
                }
                None => {
                    if !opcoes.incluir_nao_resolvidos {
                        continue;
                    }
                    let alvo = link.split('#').next().unwrap_or(link);
                    if alvo.is_empty() {
                        continue;
                    }
                    let id = format!("?{alvo}");
                    nos.entry(id.clone())
                        .or_insert_with(|| novo_no(id.clone(), alvo.to_string(), "nao-resolvido"));
                    arestas.insert((origem.to_string(), id));
                }
            }
        }
    }

    // 3. Tags.
    if opcoes.incluir_tags {
        for nota in &mantidas {
            for tag in nota.meta.tags_todas() {
                if tag.is_empty() {
                    continue;
                }
                let id = format!("#{}", tag.to_lowercase());
                nos.entry(id.clone())
                    .or_insert_with(|| novo_no(id.clone(), format!("#{tag}"), "tag"));
                arestas.insert((nota.arquivo.caminho.clone(), id));
            }
        }
    }

    // 5. Grafo local: só os nós alcançados a partir do centro.
    let centro = opcoes
        .centro
        .as_deref()
        .filter(|c| nos.contains_key(*c))
        .map(str::to_string);
    if let Some(centro) = &centro {
        let limite = opcoes.profundidade.clamp(1, MAXIMA_PROFUNDIDADE_GRAFO);
        let alcancados: HashSet<String> = {
            let mapa = vizinhos(&arestas);
            let mut vistos: HashSet<&str> = HashSet::from([centro.as_str()]);
            let mut fila: VecDeque<(&str, u32)> = VecDeque::from([(centro.as_str(), 0)]);
            while let Some((atual, distancia)) = fila.pop_front() {
                if distancia >= limite {
                    continue;
                }
                for vizinho in mapa.get(atual).into_iter().flatten() {
                    if vistos.insert(vizinho) {
                        fila.push_back((vizinho, distancia + 1));
                    }
                }
            }
            vistos.into_iter().map(str::to_string).collect()
        };
        nos.retain(|id, _| alcancados.contains(id));
        arestas.retain(|(de, para)| alcancados.contains(de) && alcancados.contains(para));
    }

    // 4 e 6. Grau e notas órfãs.
    recalcular_grau(&mut nos, &arestas);
    if !opcoes.incluir_orfas {
        nos.retain(|id, no| no.tipo != "nota" || no.grau > 0 || centro.as_ref() == Some(id));
    }

    // 7. Corte pelo máximo de nós.
    let mut truncado = false;
    if nos.len() > MAXIMO_NOS_GRAFO {
        let mut ordem: Vec<(usize, String)> =
            nos.values().map(|n| (n.grau, n.id.clone())).collect();
        ordem.sort_by(|a, b| b.0.cmp(&a.0).then_with(|| a.1.cmp(&b.1)));
        let ficam: HashSet<String> = ordem
            .into_iter()
            .take(MAXIMO_NOS_GRAFO)
            .map(|(_, id)| id)
            .collect();
        nos.retain(|id, _| ficam.contains(id));
        arestas.retain(|(de, para)| ficam.contains(de) && ficam.contains(para));
        truncado = true;
    }

    // 8. Ordem final e grau depois dos cortes.
    recalcular_grau(&mut nos, &arestas);
    Grafo {
        nos: nos.into_values().collect(),
        arestas: arestas
            .into_iter()
            .map(|(de, para)| ArestaGrafo { de, para })
            .collect(),
        truncado,
    }
}

// ---------------------------------------------------------------------------
// Busca
// ---------------------------------------------------------------------------

/// Resultado da busca de notas. `linha` conta a partir de 1.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct ResultadoBusca {
    pub caminho: String,
    pub nome: String,
    pub linha: Option<usize>,
    pub trecho: Option<String>,
    pub secao_titulo: Option<String>,
}

fn texto_do_achado(achado: &Achado, chave: &str) -> Option<String> {
    achado
        .get(chave)
        .and_then(Value::as_str)
        .map(str::to_string)
}

/// Busca de notas com o motor do Vault Search (ação "buscar", com seção). Consulta vazia devolve
/// vazio; `limite` fica entre 1 e 200.
pub fn buscar(
    indice: &IndiceCofre,
    excluidas: &[String],
    consulta: &str,
    limite: usize,
) -> Vec<ResultadoBusca> {
    let consulta = consulta.trim();
    if consulta.is_empty() {
        return Vec::new();
    }
    let limite = limite.clamp(1, MAXIMO_RESULTADOS_BUSCA);
    let params = ParamsBusca {
        acao: Some("buscar".to_string()),
        termos: vec![consulta.to_string()],
        limite: Some(i64::try_from(limite).unwrap_or(i64::MAX)),
        secao: true,
        ..ParamsBusca::default()
    };
    MotorNotas::novo(indice, excluidas)
        .buscar(&params)
        .resultados
        .iter()
        .map(|achado| ResultadoBusca {
            caminho: texto_do_achado(achado, "caminho").unwrap_or_default(),
            nome: texto_do_achado(achado, "nome").unwrap_or_default(),
            linha: achado
                .get("linha")
                .and_then(Value::as_u64)
                .and_then(|l| usize::try_from(l).ok()),
            trecho: texto_do_achado(achado, "trecho"),
            secao_titulo: texto_do_achado(achado, "secao_titulo"),
        })
        .collect()
}

#[cfg(test)]
mod testes {
    use super::*;
    use crate::cofre::{atualizar_caminhos, reconciliar};
    use std::fs;
    use std::sync::RwLock;

    fn preparar_indice(cofre: &std::path::Path) -> RwLock<IndiceCofre> {
        let indice = RwLock::new(IndiceCofre::novo(cofre.to_path_buf()));
        reconciliar(&indice, None);
        indice
    }

    #[test]
    fn arvore_delta_arquivo_criado_inclui_ancestrais() {
        let dir = tempfile::tempdir().unwrap();
        fs::create_dir_all(dir.path().join("Projetos/App")).unwrap();
        fs::write(dir.path().join("Projetos/App/Nota.md"), "# Ola").unwrap();

        let indice = preparar_indice(dir.path());
        let guarda = indice.read().unwrap();
        let delta = arvore_delta(&guarda, &["Projetos/App/Nota.md".to_string()]);

        assert!(delta.removidas.is_empty());
        let caminhos: Vec<&str> = delta
            .atualizadas
            .iter()
            .map(|e| e.caminho.as_str())
            .collect();
        assert_eq!(
            caminhos,
            vec!["Projetos", "Projetos/App", "Projetos/App/Nota.md"]
        );
        assert!(delta.atualizadas[0].eh_pasta);
        assert!(delta.atualizadas[1].eh_pasta);
        assert!(!delta.atualizadas[2].eh_pasta);
        assert_eq!(delta.atualizadas[2].extensao, "md");
    }

    #[test]
    fn arvore_delta_arquivo_editado_e_removido() {
        let dir = tempfile::tempdir().unwrap();
        let caminho_abs = dir.path().join("A.md");
        fs::write(&caminho_abs, "abc").unwrap();

        let indice = preparar_indice(dir.path());

        // Edição atualiza tamanho
        fs::write(&caminho_abs, "conteudo maior atualizado").unwrap();
        atualizar_caminhos(&indice, None, &["A.md".to_string()]);
        {
            let guarda = indice.read().unwrap();
            let delta = arvore_delta(&guarda, &["A.md".to_string()]);
            assert!(delta.removidas.is_empty());
            assert_eq!(delta.atualizadas.len(), 1);
            assert_eq!(
                delta.atualizadas[0].tamanho,
                "conteudo maior atualizado".len() as u64
            );
        }

        // Remoção vai para removidas
        fs::remove_file(&caminho_abs).unwrap();
        atualizar_caminhos(&indice, None, &["A.md".to_string()]);
        {
            let guarda = indice.read().unwrap();
            let delta = arvore_delta(&guarda, &["A.md".to_string()]);
            assert!(delta.atualizadas.is_empty());
            assert_eq!(delta.removidas, vec!["A.md".to_string()]);
        }
    }

    #[test]
    fn arvore_delta_pasta_criada_removida_e_duplicados() {
        let dir = tempfile::tempdir().unwrap();
        fs::create_dir_all(dir.path().join("Pasta/Sub")).unwrap();
        let indice = preparar_indice(dir.path());

        {
            let guarda = indice.read().unwrap();
            let delta = arvore_delta(
                &guarda,
                &[
                    "/Pasta\\Sub/".to_string(),
                    "Pasta/Sub".to_string(),
                    "".to_string(),
                    "///".to_string(),
                    "Inexistente\\x.md".to_string(),
                    "Inexistente/x.md".to_string(),
                ],
            );
            let caminhos: Vec<&str> = delta
                .atualizadas
                .iter()
                .map(|e| e.caminho.as_str())
                .collect();
            assert_eq!(caminhos, vec!["Pasta", "Pasta/Sub"]);
            assert_eq!(delta.removidas, vec!["Inexistente/x.md".to_string()]);
        }

        fs::remove_dir_all(dir.path().join("Pasta/Sub")).unwrap();
        atualizar_caminhos(&indice, None, &["Pasta/Sub".to_string()]);
        {
            let guarda = indice.read().unwrap();
            let delta = arvore_delta(&guarda, &["Pasta/Sub".to_string()]);
            assert!(delta.atualizadas.is_empty());
            assert_eq!(delta.removidas, vec!["Pasta/Sub".to_string()]);
        }
    }
}
