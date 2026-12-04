//! Integração do Graphify com o cofre e pastas de projeto: arquivo-ponte `.graphify`,
//! sincronização automática a partir de `graphify-out/`, leitura de artefatos e atualização via CLI.

use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::fs;
use std::io::ErrorKind;
use std::path::{Component, Path, PathBuf};
use std::time::{Duration, UNIX_EPOCH};

use ai_ecosystem_core::pastas::gravar_atomico;
use ai_ecosystem_notas::caminho::{normalizar_relativo_arquivo, resolver_arquivo_no_cofre};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use tauri::{AppHandle, Emitter, Manager, State};

use super::arquivos::{abrir_caminho_no_sistema, abrir_no_explorer_caminho};
use super::notas::{em_segundo_plano, pasta_do_cofre};
use super::{texto, EstadoApp};

/// Extensão do arquivo-ponte salvo dentro de `Projetos/<Projeto>/`.
pub const EXTENSAO_GRAPHIFY: &str = "graphify";
/// Pasta gerada pelo Graphify na raiz da base de código.
pub const PASTA_SAIDA_GRAPHIFY: &str = "graphify-out";
/// Versão atual do schema do arquivo-ponte `.graphify`.
pub const VERSAO_FORMATO_GRAPHIFY: u32 = 1;
/// Evento emitido quando algum `.graphify` é criado ou atualizado pela sincronização.
pub const EVENTO_GRAPHIFY_MUDOU: &str = "graphify-mudou";
/// Intervalo da varredura leve nas pastas de projeto configuradas.
const INTERVALO_SINCRONIZACAO: Duration = Duration::from_secs(5);
/// Nomes de pasta de clone que não identificam o projeto.
const NOMES_GENERICOS: &[&str] = &["main", "master", "develop", "trunk"];
/// Limite de bytes lidos no preview inline de artefatos textuais.
const LIMITE_PREVIEW_BYTES: usize = 512 * 1024;
/// Limite de bytes lidos para embutir `graph.html` no iframe.
const LIMITE_HTML_BYTES: usize = 16 * 1024 * 1024;

/// Situação de um artefato comparado ao snapshot anterior da execução do Graphify.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum SituacaoArtefato {
    Novo,
    Atualizado,
    Inalterado,
}

/// Registro persistido de um artefato dentro de `graphify-out/`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ArtefatoGraphify {
    pub caminho_relativo: String,
    pub nome: String,
    pub extensao: String,
    pub tamanho: u64,
    pub mtime_ms: i64,
    pub eh_pasta: bool,
    pub situacao: SituacaoArtefato,
}

/// Estrutura JSON persistida no arquivo `<Nome>.graphify` dentro do cofre.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ArquivoGraphify {
    pub versao: u32,
    pub projeto_caminho: String,
    pub graphify_out: String,
    pub ultima_execucao: Option<String>,
    pub graphify_versao: Option<String>,
    pub nos: usize,
    pub arestas: usize,
    pub comunidades: usize,
    pub tokens_entrada: u64,
    pub tokens_saida: u64,
    pub desatualizado: bool,
    pub arquivos: Vec<ArtefatoGraphify>,
}

/// Resumo leve enviado à árvore de arquivos para exibir indicador e tooltip acessível.
#[derive(Debug, Clone, Serialize)]
pub struct ResumoGraphifyArvore {
    pub caminho: String,
    pub projeto_caminho: String,
    pub desatualizado: bool,
    pub desconectado: bool,
    pub nos: usize,
    pub arestas: usize,
    pub comunidades: usize,
    pub ultima_execucao: Option<String>,
}

/// Nó central (God Node) extraído de `GRAPH_REPORT.md`.
#[derive(Debug, Clone, Serialize, Default)]
pub struct GodNodeDto {
    pub nome: String,
    pub detalhe: String,
}

/// Conexão surpreendente extraída de `GRAPH_REPORT.md`.
#[derive(Debug, Clone, Serialize, Default)]
pub struct ConexaoSurpreendenteDto {
    pub titulo: String,
    pub confianca: String,
    pub detalhe: String,
}

/// Entrada da Wiki gerada por `graphify --wiki`.
#[derive(Debug, Clone, Serialize)]
pub struct ArtigoWikiDto {
    pub caminho_relativo: String,
    pub titulo: String,
}

/// Estado completo retornado ao abrir um arquivo `.graphify` na aba unificada.
#[derive(Debug, Clone, Serialize)]
pub struct EstadoGraphifyDto {
    pub caminho: String,
    pub nome_arquivo: String,
    pub projeto_caminho: String,
    pub graphify_out_caminho: String,
    pub ultima_execucao: Option<String>,
    pub graphify_versao: Option<String>,
    pub nos: usize,
    pub arestas: usize,
    pub comunidades: usize,
    pub tokens_entrada: u64,
    pub tokens_saida: u64,
    pub desatualizado: bool,
    pub desconectado: bool,
    pub vazio: bool,
    pub tem_graph_html: bool,
    pub tem_wiki: bool,
    pub relatorio_markdown: String,
    pub god_nodes: Vec<GodNodeDto>,
    pub conexoes_surpreendentes: Vec<ConexaoSurpreendenteDto>,
    pub perguntas_sugeridas: Vec<String>,
    pub wiki_artigos: Vec<ArtigoWikiDto>,
    pub arquivos: Vec<ArtefatoGraphify>,
    pub nota_projeto: Option<String>,
    pub erro_mensagem: Option<String>,
}

/// Conteúdo de preview ou HTML de um artefato dentro de `graphify-out/`.
#[derive(Debug, Clone, Serialize)]
pub struct ConteudoArtefatoGraphify {
    pub caminho_relativo: String,
    pub nome: String,
    pub extensao: String,
    pub tamanho: u64,
    pub conteudo: String,
    pub truncado: bool,
}

#[derive(Debug, Default)]
struct MetricasGraph {
    nos: usize,
    arestas: usize,
    comunidades: usize,
    versao: Option<String>,
}

#[derive(Debug, Default)]
struct MetricasCusto {
    tokens_entrada: u64,
    tokens_saida: u64,
    ultima_execucao: Option<String>,
}

fn mtime_ms(meta: &fs::Metadata) -> i64 {
    meta.modified()
        .ok()
        .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
        .map_or(0, |d| i64::try_from(d.as_millis()).unwrap_or(i64::MAX))
}

fn normalizar_chave_nome(texto_bruto: &str) -> String {
    texto_bruto
        .chars()
        .filter(|c| c.is_ascii_alphanumeric() || c.is_alphanumeric())
        .flat_map(|c| c.to_lowercase())
        .collect()
}

fn normalizar_caminho_comparacao(caminho: &Path) -> String {
    let canon = fs::canonicalize(caminho).unwrap_or_else(|_| caminho.to_path_buf());
    let bruto = canon.to_string_lossy().replace('\\', "/");
    let sem_prefixo = bruto.strip_prefix("//?/").unwrap_or(&bruto);
    sem_prefixo.trim_end_matches('/').to_lowercase()
}

fn caminho_relativo_seguro(rel: &str) -> Result<PathBuf, String> {
    if rel.trim().is_empty() || rel.contains('\0') {
        return Err("Caminho de artefato inválido.".to_string());
    }
    let limpo = rel.replace('\\', "/");
    let path = Path::new(&limpo);
    let mut saida = PathBuf::new();
    for comp in path.components() {
        match comp {
            Component::Normal(parte) => saida.push(parte),
            Component::CurDir => {}
            _ => return Err(format!("Caminho fora de graphify-out não permitido: {rel}")),
        }
    }
    if saida.as_os_str().is_empty() {
        return Err("Caminho de artefato vazio.".to_string());
    }
    Ok(saida)
}

fn ler_metricas_graph(pasta_out: &Path) -> MetricasGraph {
    let caminho = pasta_out.join("graph.json");
    let Ok(texto_json) = fs::read_to_string(&caminho) else {
        return MetricasGraph::default();
    };
    let Ok(val) = serde_json::from_str::<Value>(&texto_json) else {
        return MetricasGraph::default();
    };
    let nos_arr = val.get("nodes").and_then(Value::as_array);
    let links_arr = val
        .get("links")
        .or_else(|| val.get("edges"))
        .and_then(Value::as_array);
    let mut comunidades = BTreeSet::new();
    if let Some(nos) = nos_arr {
        for n in nos {
            if let Some(c) = n.get("community") {
                comunidades.insert(c.to_string());
            }
        }
    }
    let versao = val
        .get("graph")
        .and_then(|g| g.get("graphify_version"))
        .or_else(|| val.get("graphify_version"))
        .and_then(Value::as_str)
        .map(ToString::to_string);

    MetricasGraph {
        nos: nos_arr.map_or(0, Vec::len),
        arestas: links_arr.map_or(0, Vec::len),
        comunidades: comunidades.len(),
        versao,
    }
}

fn ler_metricas_custo(pasta_out: &Path) -> MetricasCusto {
    let caminho = pasta_out.join("cost.json");
    let Ok(texto_json) = fs::read_to_string(&caminho) else {
        return MetricasCusto::default();
    };
    let Ok(val) = serde_json::from_str::<Value>(&texto_json) else {
        return MetricasCusto::default();
    };
    let tokens_entrada = val
        .get("total_input_tokens")
        .and_then(Value::as_u64)
        .unwrap_or(0);
    let tokens_saida = val
        .get("total_output_tokens")
        .and_then(Value::as_u64)
        .unwrap_or(0);
    let ultima_execucao = val
        .get("runs")
        .and_then(Value::as_array)
        .and_then(|runs| runs.last())
        .and_then(|r| r.get("date"))
        .and_then(Value::as_str)
        .map(ToString::to_string);

    MetricasCusto {
        tokens_entrada,
        tokens_saida,
        ultima_execucao,
    }
}

fn coletar_artefatos(
    pasta_out: &Path,
    anteriores: Option<&[ArtefatoGraphify]>,
) -> Vec<ArtefatoGraphify> {
    let mapa_anterior: HashMap<&str, &ArtefatoGraphify> = anteriores
        .unwrap_or(&[])
        .iter()
        .map(|item| (item.caminho_relativo.as_str(), item))
        .collect();

    let mut saida = Vec::new();
    let Ok(entradas) = fs::read_dir(pasta_out) else {
        return saida;
    };

    for entrada in entradas.flatten() {
        let nome = entrada.file_name().to_string_lossy().to_string();
        if nome.starts_with('.') {
            continue;
        }
        let Ok(meta) = entrada.metadata() else {
            continue;
        };
        if meta.is_dir() {
            if nome == "wiki" {
                let index_wiki = entrada.path().join("index.md");
                if let Ok(meta_wiki) = fs::metadata(&index_wiki) {
                    let rel = "wiki/index.md".to_string();
                    let t_ms = mtime_ms(&meta_wiki);
                    let tam = meta_wiki.len();
                    let sit =
                        classificar_situacao(mapa_anterior.get(rel.as_str()).copied(), t_ms, tam);
                    saida.push(ArtefatoGraphify {
                        caminho_relativo: rel,
                        nome: "wiki/index.md".to_string(),
                        extensao: "md".to_string(),
                        tamanho: tam,
                        mtime_ms: t_ms,
                        eh_pasta: false,
                        situacao: sit,
                    });
                }
            }
            let rel_pasta = format!("{nome}/");
            let t_ms = mtime_ms(&meta);
            let sit = classificar_situacao(mapa_anterior.get(rel_pasta.as_str()).copied(), t_ms, 0);
            saida.push(ArtefatoGraphify {
                caminho_relativo: rel_pasta.clone(),
                nome: rel_pasta,
                extensao: String::new(),
                tamanho: 0,
                mtime_ms: t_ms,
                eh_pasta: true,
                situacao: sit,
            });
            continue;
        }
        let extensao = Path::new(&nome)
            .extension()
            .and_then(|e| e.to_str())
            .map(|e| e.to_lowercase())
            .unwrap_or_default();
        let t_ms = mtime_ms(&meta);
        let tam = meta.len();
        let sit = classificar_situacao(mapa_anterior.get(nome.as_str()).copied(), t_ms, tam);
        saida.push(ArtefatoGraphify {
            caminho_relativo: nome.clone(),
            nome,
            extensao,
            tamanho: tam,
            mtime_ms: t_ms,
            eh_pasta: false,
            situacao: sit,
        });
    }

    saida.sort_by(|a, b| {
        let ordem_sit = |s: &SituacaoArtefato| match s {
            SituacaoArtefato::Novo => 0,
            SituacaoArtefato::Atualizado => 1,
            SituacaoArtefato::Inalterado => 2,
        };
        ordem_sit(&a.situacao)
            .cmp(&ordem_sit(&b.situacao))
            .then_with(|| a.eh_pasta.cmp(&b.eh_pasta))
            .then_with(|| a.nome.to_lowercase().cmp(&b.nome.to_lowercase()))
    });
    saida
}

fn classificar_situacao(
    anterior: Option<&ArtefatoGraphify>,
    mtime: i64,
    tamanho: u64,
) -> SituacaoArtefato {
    let Some(prev) = anterior else {
        return SituacaoArtefato::Novo;
    };
    if prev.mtime_ms != mtime || prev.tamanho != tamanho {
        SituacaoArtefato::Atualizado
    } else {
        SituacaoArtefato::Inalterado
    }
}

fn construir_snapshot_graphify(
    repo: &Path,
    anterior: Option<&ArquivoGraphify>,
) -> Option<ArquivoGraphify> {
    let pasta_out = repo.join(PASTA_SAIDA_GRAPHIFY);
    if !pasta_out.is_dir() {
        return None;
    }
    let tem_principal =
        pasta_out.join("graph.json").is_file() || pasta_out.join("GRAPH_REPORT.md").is_file();
    if !tem_principal {
        return None;
    }

    let graph = ler_metricas_graph(&pasta_out);
    let custo = ler_metricas_custo(&pasta_out);
    let desatualizado = pasta_out.join(".needs_update").exists();
    let arquivos = coletar_artefatos(&pasta_out, anterior.map(|a| a.arquivos.as_slice()));
    let ultima_execucao = custo.ultima_execucao.or_else(|| {
        fs::metadata(pasta_out.join("graph.json"))
            .or_else(|_| fs::metadata(pasta_out.join("GRAPH_REPORT.md")))
            .ok()
            .map(|m| mtime_ms(&m).to_string())
    });

    Some(ArquivoGraphify {
        versao: VERSAO_FORMATO_GRAPHIFY,
        projeto_caminho: repo.to_string_lossy().to_string(),
        graphify_out: PASTA_SAIDA_GRAPHIFY.to_string(),
        ultima_execucao,
        graphify_versao: graph.versao,
        nos: graph.nos,
        arestas: graph.arestas,
        comunidades: graph.comunidades,
        tokens_entrada: custo.tokens_entrada,
        tokens_saida: custo.tokens_saida,
        desatualizado,
        arquivos,
    })
}

fn snapshot_mudou(atual: &ArquivoGraphify, novo: &ArquivoGraphify) -> bool {
    if atual.versao != novo.versao
        || normalizar_caminho_comparacao(Path::new(&atual.projeto_caminho))
            != normalizar_caminho_comparacao(Path::new(&novo.projeto_caminho))
        || atual.ultima_execucao != novo.ultima_execucao
        || atual.graphify_versao != novo.graphify_versao
        || atual.nos != novo.nos
        || atual.arestas != novo.arestas
        || atual.comunidades != novo.comunidades
        || atual.tokens_entrada != novo.tokens_entrada
        || atual.tokens_saida != novo.tokens_saida
        || atual.desatualizado != novo.desatualizado
        || atual.arquivos.len() != novo.arquivos.len()
    {
        return true;
    }
    atual
        .arquivos
        .iter()
        .zip(novo.arquivos.iter())
        .any(|(a, b)| {
            a.caminho_relativo != b.caminho_relativo
                || a.tamanho != b.tamanho
                || a.mtime_ms != b.mtime_ms
        })
}

/// Lista todos os arquivos `.graphify` dentro de `<cofre>/Projetos`.
fn listar_arquivos_graphify_no_cofre(cofre: &Path) -> Vec<(String, PathBuf)> {
    let pasta_projetos = cofre.join("Projetos");
    let mut encontrados = Vec::new();
    let mut pilha = vec![(String::from("Projetos"), pasta_projetos)];
    while let Some((rel, abs)) = pilha.pop() {
        let Ok(entradas) = fs::read_dir(&abs) else {
            continue;
        };
        for entrada in entradas.flatten() {
            let nome = entrada.file_name().to_string_lossy().to_string();
            if nome.starts_with('.') {
                continue;
            }
            let caminho_rel = format!("{rel}/{nome}");
            let caminho_abs = entrada.path();
            if caminho_abs.is_dir() {
                pilha.push((caminho_rel, caminho_abs));
            } else if Path::new(&nome)
                .extension()
                .and_then(|e| e.to_str())
                .is_some_and(|e| e.eq_ignore_ascii_case(EXTENSAO_GRAPHIFY))
            {
                encontrados.push((caminho_rel, caminho_abs));
            }
        }
    }
    encontrados.sort_by(|a, b| a.0.cmp(&b.0));
    encontrados
}

fn escolher_pasta_projeto_no_cofre(cofre: &Path, repo: &Path) -> (PathBuf, String) {
    let nome_repo = repo
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or("Projeto");
    let agrupadora = pasta_agrupadora(cofre, repo);
    // Um clone chamado `main` dentro de `Projeto/` é identificado pelo nome de `Projeto`.
    let generico =
        agrupadora.is_some() && NOMES_GENERICOS.contains(&nome_repo.to_lowercase().as_str());
    let candidatos: Vec<&str> = (!generico)
        .then_some(nome_repo)
        .into_iter()
        .chain(agrupadora)
        .collect();
    let pasta_projetos = cofre.join("Projetos");
    // Achado pela pasta agrupadora, o arquivo leva o nome do repositório: ela pode ter vários.
    let nome_do_arquivo = |candidato: &str, pasta: &str| {
        let base = if candidato == nome_repo {
            pasta
        } else {
            nome_repo
        };
        format!("{base}.{EXTENSAO_GRAPHIFY}")
    };

    if let Ok(entradas) = fs::read_dir(&pasta_projetos) {
        let mut pastas: Vec<(String, PathBuf)> = entradas
            .flatten()
            .map(|e| e.path())
            .filter(|p| p.is_dir())
            .filter_map(|p| Some((p.file_name()?.to_str()?.to_string(), p)))
            .collect();
        pastas.sort();

        for candidato in &candidatos {
            let chave = normalizar_chave_nome(candidato);
            for (nome, pasta) in &pastas {
                if normalizar_chave_nome(nome) == chave {
                    return (pasta.clone(), nome_do_arquivo(candidato, nome));
                }
            }
        }
        // Fallback: casa quando o nome do diretório do projeto contém a chave (ex.: "AI Ecosystem - App" vs "ai-ecosystem-app").
        for candidato in &candidatos {
            let chave = normalizar_chave_nome(candidato);
            for (nome, pasta) in &pastas {
                let chave_pasta = normalizar_chave_nome(nome);
                if (!chave.is_empty() && chave_pasta.contains(&chave))
                    || (!chave_pasta.is_empty() && chave.contains(&chave_pasta))
                {
                    return (pasta.clone(), nome_do_arquivo(candidato, nome));
                }
            }
        }
    }

    let pasta_nova = candidatos.first().copied().unwrap_or(nome_repo);
    (
        pasta_projetos.join(pasta_nova),
        nome_do_arquivo(pasta_nova, pasta_nova),
    )
}

/// Nome da pasta sem `.git`, ao lado do cofre, que guarda o repositório (o segundo nível do modo
/// Automático das Pastas de Projeto).
fn pasta_agrupadora<'a>(cofre: &Path, repo: &'a Path) -> Option<&'a str> {
    let agrupadora = repo.parent()?;
    if agrupadora.parent()? != cofre.parent()? || agrupadora.join(".git").exists() {
        return None;
    }
    agrupadora.file_name()?.to_str()
}

/// Nome de arquivo que não sobrescreve o `.graphify` de outro repositório que ainda existe no
/// disco. O de um repositório que sumiu (movido ou renomeado) é reaproveitado.
fn nome_de_arquivo_livre(pasta: &Path, nome: String) -> String {
    let ocupado = |nome: &str| {
        fs::read_to_string(pasta.join(nome))
            .ok()
            .and_then(|bruto| serde_json::from_str::<ArquivoGraphify>(&bruto).ok())
            .is_some_and(|outro| Path::new(&outro.projeto_caminho).is_dir())
    };
    if !ocupado(&nome) {
        return nome;
    }
    let base = nome.trim_end_matches(&format!(".{EXTENSAO_GRAPHIFY}"));
    let mut numero = 2;
    loop {
        let tentativa = format!("{base} ({numero}).{EXTENSAO_GRAPHIFY}");
        if !ocupado(&tentativa) {
            return tentativa;
        }
        numero += 1;
    }
}

/// Sincroniza as pastas de projeto configuradas com os arquivos `.graphify` dentro de `Projetos/`.
/// Devolve os caminhos relativos que foram criados ou atualizados.
pub fn sincronizar_pastas_graphify(cofre: &Path, pastas_projeto: &[PathBuf]) -> Vec<String> {
    let mut alterados = Vec::new();
    let existentes = listar_arquivos_graphify_no_cofre(cofre);
    let mut por_repo: BTreeMap<String, (String, PathBuf, ArquivoGraphify)> = BTreeMap::new();

    for (rel, abs) in existentes {
        if let Ok(bruto) = fs::read_to_string(&abs) {
            if let Ok(arq) = serde_json::from_str::<ArquivoGraphify>(&bruto) {
                let chave = normalizar_caminho_comparacao(Path::new(&arq.projeto_caminho));
                por_repo.insert(chave, (rel, abs, arq));
            }
        }
    }

    for repo in pastas_projeto {
        let chave = normalizar_caminho_comparacao(repo);
        let existente = por_repo.get(&chave);
        let anterior = existente.map(|(_, _, a)| a);
        let Some(novo) = construir_snapshot_graphify(repo, anterior) else {
            continue;
        };

        let (rel_destino, abs_destino) = match existente {
            Some((rel, abs, atual)) => {
                if !snapshot_mudou(atual, &novo) {
                    continue;
                }
                (rel.clone(), abs.clone())
            }
            None => {
                let (pasta_destino, nome_arquivo) = escolher_pasta_projeto_no_cofre(cofre, repo);
                let nome_arquivo = nome_de_arquivo_livre(&pasta_destino, nome_arquivo);
                let pasta_rel = pasta_destino
                    .strip_prefix(cofre)
                    .map(|p| p.to_string_lossy().replace('\\', "/"))
                    .unwrap_or_else(|_| "Projetos".to_string());
                (
                    format!("{pasta_rel}/{nome_arquivo}"),
                    pasta_destino.join(nome_arquivo),
                )
            }
        };

        if let Ok(json) = serde_json::to_string_pretty(&novo) {
            if gravar_atomico(&abs_destino, json.as_bytes()).is_ok() {
                alterados.push(rel_destino);
            }
        }
    }

    alterados
}

/// Inicia o observador periódico em segundo plano para manter os `.graphify` em dia.
pub fn iniciar(app: AppHandle) {
    tauri::async_runtime::spawn(async move {
        loop {
            let dados_sinc: Option<(PathBuf, Vec<PathBuf>)> = {
                let estado = app.state::<EstadoApp>();
                let servico = estado.servico.lock().await;
                servico
                    .config()
                    .map(|cfg| (cfg.pasta_cofre.clone(), cfg.pastas_projeto_efetivas()))
            };

            if let Some((cofre, pastas)) = dados_sinc {
                let alterados = tokio::task::spawn_blocking(move || {
                    sincronizar_pastas_graphify(&cofre, &pastas)
                })
                .await
                .unwrap_or_default();
                if !alterados.is_empty() {
                    let _ = app.emit(EVENTO_GRAPHIFY_MUDOU, alterados);
                }
            }

            tokio::time::sleep(INTERVALO_SINCRONIZACAO).await;
        }
    });
}

fn limpar_codigo_e_negrito(texto: &str) -> String {
    texto
        .replace('`', "")
        .trim()
        .trim_matches('*')
        .trim()
        .to_string()
}

fn analisar_conexao_surpreendente(texto_bruto: &str) -> (String, String, String) {
    let confianca = if texto_bruto.contains("[INFERRED]") {
        "INFERRED".to_string()
    } else if texto_bruto.contains("[AMBIGUOUS]") {
        "AMBIGUOUS".to_string()
    } else {
        "EXTRACTED".to_string()
    };

    let mut linha = texto_bruto
        .replace("[EXTRACTED]", "")
        .replace("[INFERRED]", "")
        .replace("[AMBIGUOUS]", "")
        .replace("[semantically similar]", "")
        .trim()
        .to_string();

    if let Some((esq, resto)) = linha.split_once(" --") {
        if let Some((rel, dir)) = resto.split_once("--> ") {
            let origem = limpar_codigo_e_negrito(esq);
            let destino = limpar_codigo_e_negrito(dir);
            let rel_limpa = rel.trim().replace('_', " ");
            return (format!("{origem} ↔ {destino}"), confianca, rel_limpa);
        }
    }

    linha = linha.replace('`', "");
    let (titulo, detalhe) = dividir_em_separador(&linha);
    (titulo, confianca, detalhe)
}

fn analisar_relatorio(
    markdown: &str,
) -> (Vec<GodNodeDto>, Vec<ConexaoSurpreendenteDto>, Vec<String>) {
    let mut secao = "";
    let mut god_nodes = Vec::new();
    let mut conexoes: Vec<ConexaoSurpreendenteDto> = Vec::new();
    let mut perguntas = Vec::new();

    for linha_bruta in markdown.lines() {
        let linha = linha_bruta.trim();
        if linha.starts_with("## ") {
            let titulo = linha.trim_start_matches('#').trim().to_lowercase();
            if titulo.contains("god node") {
                secao = "god";
            } else if titulo.contains("surprising") || titulo.contains("surpreendente") {
                secao = "surpresa";
            } else if titulo.contains("suggested question") || titulo.contains("perguntas") {
                secao = "pergunta";
            } else {
                secao = "";
            }
            continue;
        }
        if linha.is_empty() {
            continue;
        }

        let eh_continuacao = linha_bruta.starts_with("  ") || linha_bruta.starts_with('\t');
        if eh_continuacao && secao == "surpresa" {
            if let Some(ultima) = conexoes.last_mut() {
                if ultima.detalhe.is_empty() {
                    ultima.detalhe = linha.to_string();
                } else {
                    ultima.detalhe = format!("{} · {}", ultima.detalhe, linha);
                }
            }
            continue;
        }

        if !linha.starts_with('-') && !linha.chars().next().is_some_and(|c| c.is_ascii_digit()) {
            continue;
        }
        let limpa = linha
            .trim_start_matches(|c: char| c == '-' || c == '*' || c.is_ascii_digit() || c == '.')
            .trim();
        if limpa.is_empty() {
            continue;
        }
        match secao {
            "god" => {
                let (nome, detalhe) = dividir_em_separador(limpa);
                god_nodes.push(GodNodeDto {
                    nome: limpar_codigo_e_negrito(&nome),
                    detalhe,
                });
            }
            "surpresa" => {
                let (titulo, confianca, detalhe) = analisar_conexao_surpreendente(limpa);
                conexoes.push(ConexaoSurpreendenteDto {
                    titulo,
                    confianca,
                    detalhe,
                });
            }
            "pergunta" => {
                let sem_asteriscos = limpa.trim_matches('*').trim().to_string();
                perguntas.push(sem_asteriscos);
            }
            _ => {}
        }
    }

    (god_nodes, conexoes, perguntas)
}

fn dividir_em_separador(texto_bruto: &str) -> (String, String) {
    for sep in [" — ", " - ", ": "] {
        if let Some((esq, dir)) = texto_bruto.split_once(sep) {
            return (
                esq.trim().trim_matches('`').trim_matches('*').to_string(),
                dir.trim().to_string(),
            );
        }
    }
    (texto_bruto.trim_matches('*').to_string(), String::new())
}

fn listar_wiki_artigos(pasta_out: &Path) -> Vec<ArtigoWikiDto> {
    let pasta_wiki = pasta_out.join("wiki");
    let mut artigos = Vec::new();
    let Ok(entradas) = fs::read_dir(&pasta_wiki) else {
        return artigos;
    };
    for entrada in entradas.flatten() {
        let caminho = entrada.path();
        if !caminho.is_file() {
            continue;
        }
        let nome = entrada.file_name().to_string_lossy().to_string();
        if !nome.to_lowercase().ends_with(".md") {
            continue;
        }
        let titulo = fs::read_to_string(&caminho)
            .ok()
            .and_then(|conteudo| {
                conteudo
                    .lines()
                    .find(|l| l.trim_start().starts_with("# "))
                    .map(|l| l.trim_start().trim_start_matches('#').trim().to_string())
            })
            .unwrap_or_else(|| nome.trim_end_matches(".md").to_string());
        artigos.push(ArtigoWikiDto {
            caminho_relativo: nome,
            titulo,
        });
    }
    artigos.sort_by(|a, b| {
        let a_idx = a.caminho_relativo.eq_ignore_ascii_case("index.md");
        let b_idx = b.caminho_relativo.eq_ignore_ascii_case("index.md");
        b_idx
            .cmp(&a_idx)
            .then_with(|| a.caminho_relativo.cmp(&b.caminho_relativo))
    });
    artigos
}

fn localizar_nota_projeto_na_pasta(cofre: &Path, caminho_graphify_rel: &str) -> Option<String> {
    let rel_norm = normalizar_relativo_arquivo(caminho_graphify_rel).ok()?;
    let pasta_rel = rel_norm.rsplit_once('/').map(|(p, _)| p).unwrap_or("");
    let pasta_abs = if pasta_rel.is_empty() {
        cofre.to_path_buf()
    } else {
        cofre.join(pasta_rel.replace('/', std::path::MAIN_SEPARATOR_STR))
    };
    let nome_pasta = pasta_abs.file_name().and_then(|n| n.to_str()).unwrap_or("");
    let esperado = format!("{nome_pasta}.md");
    if pasta_abs.join(&esperado).is_file() {
        return Some(if pasta_rel.is_empty() {
            esperado
        } else {
            format!("{pasta_rel}/{esperado}")
        });
    }
    let entradas = fs::read_dir(&pasta_abs).ok()?;
    let mut candidatas: Vec<String> = entradas
        .flatten()
        .filter(|e| e.path().is_file())
        .filter_map(|e| {
            let n = e.file_name().to_string_lossy().to_string();
            if n.to_lowercase().ends_with(".md") && !n.to_lowercase().contains("kanban") {
                Some(n)
            } else {
                None
            }
        })
        .collect();
    candidatas.sort();
    candidatas.into_iter().next().map(|n| {
        if pasta_rel.is_empty() {
            n
        } else {
            format!("{pasta_rel}/{n}")
        }
    })
}

fn ler_arquivo_graphify_do_cofre(
    cofre: &Path,
    caminho: &str,
) -> Result<(PathBuf, ArquivoGraphify), String> {
    let normalizado = normalizar_relativo_arquivo(caminho).map_err(texto)?;
    let abs = resolver_arquivo_no_cofre(cofre, &normalizado).map_err(texto)?;
    let bruto = fs::read_to_string(&abs).map_err(texto)?;
    let dados = serde_json::from_str::<ArquivoGraphify>(&bruto)
        .map_err(|e| format!("O arquivo .graphify está inválido ({e})."))?;
    Ok((abs, dados))
}

fn montar_estado_dto(
    cofre: &Path,
    caminho_rel: &str,
    abs_graphify: &Path,
    dados: &ArquivoGraphify,
) -> EstadoGraphifyDto {
    let nome_arquivo = abs_graphify
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or(caminho_rel)
        .to_string();
    let repo = PathBuf::from(&dados.projeto_caminho);
    let pasta_out = repo.join(&dados.graphify_out);
    let desconectado = !repo.is_dir();
    let vazio = !desconectado && !pasta_out.is_dir();

    let (atualizado, arquivos) = if !desconectado && pasta_out.is_dir() {
        if let Some(novo) = construir_snapshot_graphify(&repo, Some(dados)) {
            if snapshot_mudou(dados, &novo) {
                if let Ok(json) = serde_json::to_string_pretty(&novo) {
                    let _ = gravar_atomico(abs_graphify, json.as_bytes());
                }
            }
            let arqs = novo.arquivos.clone();
            (novo, arqs)
        } else {
            (dados.clone(), dados.arquivos.clone())
        }
    } else {
        (dados.clone(), dados.arquivos.clone())
    };

    let relatorio_markdown =
        fs::read_to_string(pasta_out.join("GRAPH_REPORT.md")).unwrap_or_default();
    let (god_nodes, conexoes_surpreendentes, perguntas_sugeridas) =
        analisar_relatorio(&relatorio_markdown);
    let tem_graph_html = pasta_out.join("graph.html").is_file();
    let wiki_artigos = listar_wiki_artigos(&pasta_out);
    let tem_wiki = !wiki_artigos.is_empty();
    let nota_projeto = localizar_nota_projeto_na_pasta(cofre, caminho_rel);
    let erro_mensagem = if desconectado {
        Some(format!(
            "A pasta do repositório não foi encontrada em {}. Reaponte para uma pasta válida.",
            dados.projeto_caminho
        ))
    } else {
        None
    };

    EstadoGraphifyDto {
        caminho: caminho_rel.to_string(),
        nome_arquivo,
        projeto_caminho: atualizado.projeto_caminho,
        graphify_out_caminho: pasta_out.to_string_lossy().to_string(),
        ultima_execucao: atualizado.ultima_execucao,
        graphify_versao: atualizado.graphify_versao,
        nos: atualizado.nos,
        arestas: atualizado.arestas,
        comunidades: atualizado.comunidades,
        tokens_entrada: atualizado.tokens_entrada,
        tokens_saida: atualizado.tokens_saida,
        desatualizado: atualizado.desatualizado,
        desconectado,
        vazio,
        tem_graph_html,
        tem_wiki,
        relatorio_markdown,
        god_nodes,
        conexoes_surpreendentes,
        perguntas_sugeridas,
        wiki_artigos,
        arquivos,
        nota_projeto,
        erro_mensagem,
    }
}

/// Lista todos os `.graphify` da pasta `Projetos/` com o resumo de status para a árvore.
#[tauri::command]
pub(crate) async fn graphify_status_arvore(
    estado: State<'_, EstadoApp>,
) -> Result<Vec<ResumoGraphifyArvore>, String> {
    let cofre = pasta_do_cofre(&estado).await?;
    em_segundo_plano(move || {
        let arquivos = listar_arquivos_graphify_no_cofre(&cofre);
        let mut saida = Vec::with_capacity(arquivos.len());
        for (rel, abs) in arquivos {
            let Ok(bruto) = fs::read_to_string(&abs) else {
                continue;
            };
            let Ok(dados) = serde_json::from_str::<ArquivoGraphify>(&bruto) else {
                continue;
            };
            let repo = Path::new(&dados.projeto_caminho);
            let pasta_out = repo.join(&dados.graphify_out);
            let desconectado = !repo.is_dir();
            let desatualizado = dados.desatualizado || pasta_out.join(".needs_update").exists();
            saida.push(ResumoGraphifyArvore {
                caminho: rel,
                projeto_caminho: dados.projeto_caminho,
                desatualizado,
                desconectado,
                nos: dados.nos,
                arestas: dados.arestas,
                comunidades: dados.comunidades,
                ultima_execucao: dados.ultima_execucao,
            });
        }
        Ok(saida)
    })
    .await
}

/// Lê o estado completo do arquivo `.graphify` para a tela unificada.
#[tauri::command]
pub(crate) async fn graphify_ler(
    estado: State<'_, EstadoApp>,
    caminho: String,
) -> Result<EstadoGraphifyDto, String> {
    let cofre = pasta_do_cofre(&estado).await?;
    em_segundo_plano(move || {
        let (abs, dados) = ler_arquivo_graphify_do_cofre(&cofre, &caminho)?;
        Ok(montar_estado_dto(&cofre, &caminho, &abs, &dados))
    })
    .await
}

/// Executa `graphify update` (ou `graphify extract` se ainda não existir grafo) e atualiza o `.graphify`.
#[tauri::command]
pub(crate) async fn graphify_atualizar(
    estado: State<'_, EstadoApp>,
    caminho: String,
    com_wiki: Option<bool>,
) -> Result<EstadoGraphifyDto, String> {
    let cofre = pasta_do_cofre(&estado).await?;
    em_segundo_plano(move || {
        let (abs, dados) = ler_arquivo_graphify_do_cofre(&cofre, &caminho)?;
        let repo = PathBuf::from(&dados.projeto_caminho);
        if !repo.is_dir() {
            return Err(format!(
                "O repositório vinculado não existe: {}. Reaponte a pasta antes de atualizar.",
                dados.projeto_caminho
            ));
        }

        let tem_grafo = repo.join(&dados.graphify_out).join("graph.json").is_file();
        let bin_graphify = crate::dependencias::localizar_graphify(&ai_ecosystem_core::pastas::pasta_dados())
            .unwrap_or_else(|| PathBuf::from("graphify"));
        let mut cmd = std::process::Command::new(&bin_graphify);
        ai_ecosystem_core::processo::sem_janela(&mut cmd);
        if tem_grafo {
            cmd.arg("update").arg(".");
        } else {
            cmd.arg("extract").arg(".");
        }
        if com_wiki == Some(true) {
            cmd.arg("--wiki");
        }
        cmd.current_dir(&repo);

        let saida = cmd.output().map_err(|e| {
            if e.kind() == ErrorKind::NotFound {
                "O Graphify não está instalado nesta máquina. Clique em \"Instalar Graphify\" no sino de notificações para instalar automaticamente."
                    .to_string()
            } else {
                format!("Não foi possível executar o Graphify: {e}")
            }
        })?;

        if !saida.status.success() {
            let err = String::from_utf8_lossy(&saida.stderr).trim().to_string();
            let out = String::from_utf8_lossy(&saida.stdout).trim().to_string();
            let detalhe = if !err.is_empty() { err } else { out };
            return Err(format!(
                "O Graphify encerrou com erro ao atualizar o grafo: {detalhe}"
            ));
        }

        let novo = construir_snapshot_graphify(&repo, Some(&dados)).unwrap_or(dados);
        let json = serde_json::to_string_pretty(&novo).map_err(texto)?;
        gravar_atomico(&abs, json.as_bytes()).map_err(texto)?;
        Ok(montar_estado_dto(&cofre, &caminho, &abs, &novo))
    })
    .await
}

/// Lê o conteúdo de um artefato dentro de `graphify-out/` para preview inline ou iframe `graph.html`.
#[tauri::command]
pub(crate) async fn graphify_ler_artefato(
    estado: State<'_, EstadoApp>,
    caminho: String,
    artefato_rel: String,
) -> Result<ConteudoArtefatoGraphify, String> {
    let cofre = pasta_do_cofre(&estado).await?;
    em_segundo_plano(move || {
        let (_, dados) = ler_arquivo_graphify_do_cofre(&cofre, &caminho)?;
        let rel_seguro = caminho_relativo_seguro(&artefato_rel)?;
        let pasta_out = PathBuf::from(&dados.projeto_caminho).join(&dados.graphify_out);
        let alvo = pasta_out.join(&rel_seguro);
        let meta =
            fs::metadata(&alvo).map_err(|_| format!("Artefato não encontrado: {artefato_rel}"))?;
        if !meta.is_file() {
            return Err(format!("{artefato_rel} é uma pasta, não um arquivo."));
        }

        let extensao = alvo
            .extension()
            .and_then(|e| e.to_str())
            .map(|e| e.to_lowercase())
            .unwrap_or_default();
        let limite = if extensao == "html" || extensao == "htm" {
            LIMITE_HTML_BYTES
        } else {
            LIMITE_PREVIEW_BYTES
        };

        let bytes = fs::read(&alvo).map_err(texto)?;
        let truncado = bytes.len() > limite;
        let fatia = if truncado { &bytes[..limite] } else { &bytes };
        let conteudo = String::from_utf8_lossy(fatia).to_string();
        let nome = alvo
            .file_name()
            .and_then(|n| n.to_str())
            .unwrap_or(&artefato_rel)
            .to_string();

        Ok(ConteudoArtefatoGraphify {
            caminho_relativo: artefato_rel,
            nome,
            extensao,
            tamanho: meta.len(),
            conteudo,
            truncado,
        })
    })
    .await
}

/// Lê um artigo Markdown de `graphify-out/wiki/<artigo_rel>`.
#[tauri::command]
pub(crate) async fn graphify_ler_wiki_artigo(
    estado: State<'_, EstadoApp>,
    caminho: String,
    artigo_rel: String,
) -> Result<String, String> {
    let cofre = pasta_do_cofre(&estado).await?;
    em_segundo_plano(move || {
        let (_, dados) = ler_arquivo_graphify_do_cofre(&cofre, &caminho)?;
        let rel_seguro = caminho_relativo_seguro(&artigo_rel)?;
        let alvo = PathBuf::from(&dados.projeto_caminho)
            .join(&dados.graphify_out)
            .join("wiki")
            .join(rel_seguro);
        fs::read_to_string(&alvo).map_err(|_| format!("Artigo não encontrado: {artigo_rel}"))
    })
    .await
}

/// Abre um artefato de `graphify-out/` no aplicativo padrão do sistema (ex.: `graph.html` no navegador).
#[tauri::command]
pub(crate) async fn graphify_abrir_artefato_sistema(
    estado: State<'_, EstadoApp>,
    caminho: String,
    artefato_rel: String,
) -> Result<(), String> {
    let cofre = pasta_do_cofre(&estado).await?;
    em_segundo_plano(move || {
        let (_, dados) = ler_arquivo_graphify_do_cofre(&cofre, &caminho)?;
        let rel_seguro = caminho_relativo_seguro(&artefato_rel)?;
        let alvo = PathBuf::from(&dados.projeto_caminho)
            .join(&dados.graphify_out)
            .join(rel_seguro);
        if !alvo.exists() {
            return Err(format!("Artefato não encontrado: {artefato_rel}"));
        }
        abrir_caminho_no_sistema(&alvo)
    })
    .await
}

/// Abre `graphify-out/` (ou seleciona um arquivo dele) no Explorer / gerenciador do sistema.
#[tauri::command]
pub(crate) async fn graphify_abrir_pasta_saida(
    estado: State<'_, EstadoApp>,
    caminho: String,
) -> Result<(), String> {
    let cofre = pasta_do_cofre(&estado).await?;
    em_segundo_plano(move || {
        let (_, dados) = ler_arquivo_graphify_do_cofre(&cofre, &caminho)?;
        let pasta_out = PathBuf::from(&dados.projeto_caminho).join(&dados.graphify_out);
        if !pasta_out.exists() {
            return Err("A pasta graphify-out não existe neste repositório.".to_string());
        }
        let alvo = if pasta_out.join("graph.json").exists() {
            pasta_out.join("graph.json")
        } else {
            pasta_out
        };
        abrir_no_explorer_caminho(&alvo)
    })
    .await
}

/// Reaponta o caminho do repositório vinculado em um arquivo `.graphify`.
#[tauri::command]
pub(crate) async fn graphify_reapontar(
    estado: State<'_, EstadoApp>,
    caminho: String,
    novo_repo: String,
) -> Result<EstadoGraphifyDto, String> {
    let cofre = pasta_do_cofre(&estado).await?;
    em_segundo_plano(move || {
        let (abs, mut dados) = ler_arquivo_graphify_do_cofre(&cofre, &caminho)?;
        let repo = PathBuf::from(novo_repo.trim());
        if !repo.is_dir() {
            return Err("A pasta informada não existe.".to_string());
        }
        dados.projeto_caminho = repo.to_string_lossy().to_string();
        let atualizado = construir_snapshot_graphify(&repo, Some(&dados)).unwrap_or(dados);
        let json = serde_json::to_string_pretty(&atualizado).map_err(texto)?;
        gravar_atomico(&abs, json.as_bytes()).map_err(texto)?;
        Ok(montar_estado_dto(&cofre, &caminho, &abs, &atualizado))
    })
    .await
}

#[cfg(test)]
mod testes {
    use super::*;
    use tempfile::TempDir;

    #[test]
    fn caminho_relativo_seguro_bloqueia_traversal() {
        assert!(caminho_relativo_seguro("../segredo.txt").is_err());
        assert!(caminho_relativo_seguro("wiki/../../a.md").is_err());
        assert!(caminho_relativo_seguro("/abs/path").is_err());
        assert!(caminho_relativo_seguro("graph.json").is_ok());
        assert!(caminho_relativo_seguro("wiki/index.md").is_ok());
    }

    #[test]
    fn sincronizar_cria_e_detecta_novos_e_atualizados() {
        let tmp = TempDir::new().unwrap();
        let cofre = tmp.path().join("Cofre");
        let projeto_cofre = cofre.join("Projetos").join("AI Ecosystem - App");
        fs::create_dir_all(&projeto_cofre).unwrap();

        let repo = tmp.path().join("ai-ecosystem-app");
        let out = repo.join("graphify-out");
        fs::create_dir_all(&out).unwrap();
        fs::write(
            out.join("graph.json"),
            r#"{"nodes":[{"id":"1","community":0},{"id":"2","community":1}],"links":[{"source":"1","target":"2"}],"graph":{"graphify_version":"0.9.124"}}"#,
        )
        .unwrap();
        fs::write(
            out.join("GRAPH_REPORT.md"),
            "## God Nodes\n- `AppShell` — 12 links\n",
        )
        .unwrap();

        let alterados = sincronizar_pastas_graphify(&cofre, std::slice::from_ref(&repo));
        assert_eq!(
            alterados,
            vec!["Projetos/AI Ecosystem - App/AI Ecosystem - App.graphify"]
        );

        let gravado = projeto_cofre.join("AI Ecosystem - App.graphify");
        let parsed: ArquivoGraphify =
            serde_json::from_str(&fs::read_to_string(&gravado).unwrap()).unwrap();
        assert_eq!(parsed.nos, 2);
        assert_eq!(parsed.arestas, 1);
        assert_eq!(parsed.comunidades, 2);
        assert!(parsed
            .arquivos
            .iter()
            .all(|a| a.situacao == SituacaoArtefato::Novo));

        // Sem mudanças, não regrava.
        let sem_mudanca = sincronizar_pastas_graphify(&cofre, std::slice::from_ref(&repo));
        assert!(sem_mudanca.is_empty());

        // Adiciona um arquivo novo e altera o relatório.
        fs::write(out.join("graph.svg"), "<svg/>").unwrap();
        fs::write(
            out.join("GRAPH_REPORT.md"),
            "## God Nodes\n- `AppShell` — 15 links (atualizado)\n",
        )
        .unwrap();
        let alterados2 = sincronizar_pastas_graphify(&cofre, &[repo]);
        assert_eq!(alterados2.len(), 1);
        let parsed2: ArquivoGraphify =
            serde_json::from_str(&fs::read_to_string(&gravado).unwrap()).unwrap();
        let svg = parsed2
            .arquivos
            .iter()
            .find(|a| a.nome == "graph.svg")
            .unwrap();
        let rep = parsed2
            .arquivos
            .iter()
            .find(|a| a.nome == "GRAPH_REPORT.md")
            .unwrap();
        assert_eq!(svg.situacao, SituacaoArtefato::Novo);
        assert_eq!(rep.situacao, SituacaoArtefato::Atualizado);
    }

    #[test]
    fn repositorios_aninhados_vao_para_a_pasta_do_projeto_sem_sobrescrever() {
        let tmp = TempDir::new().unwrap();
        let cofre = tmp.path().join("Cofre");
        for pasta in ["Timesheet Reports App", "Clonador de Projetos", "Domain"] {
            fs::create_dir_all(cofre.join("Projetos").join(pasta)).unwrap();
        }
        let repos: Vec<PathBuf> = [
            "Clonador de Projetos/main",
            "Timesheet Reports App/DEVAT-110",
            "Timesheet Reports App/Timesheet Reports App",
            "Outro/Timesheet Reports App",
        ]
        .iter()
        .map(|caminho| {
            let repo = tmp.path().join(caminho);
            fs::create_dir_all(repo.join("graphify-out")).unwrap();
            fs::write(repo.join("graphify-out/graph.json"), r#"{"nodes":[]}"#).unwrap();
            repo
        })
        .collect();

        let alterados = sincronizar_pastas_graphify(&cofre, &repos);

        assert_eq!(
            alterados,
            vec![
                "Projetos/Clonador de Projetos/main.graphify",
                "Projetos/Timesheet Reports App/DEVAT-110.graphify",
                "Projetos/Timesheet Reports App/Timesheet Reports App.graphify",
                "Projetos/Timesheet Reports App/Timesheet Reports App (2).graphify",
            ]
        );
        // A segunda volta não regrava nada: cada repositório acha o próprio arquivo.
        assert!(sincronizar_pastas_graphify(&cofre, &repos).is_empty());
    }

    #[test]
    fn analisar_relatorio_extrai_secoes() {
        let md = "## God Nodes\n1. `EstadoApp` - 305 edges\n- `AppShell` — centro da casca\n## Surprising Connections\n- `Spec A` --semantically_similar_to--> `Spec B`  [INFERRED] [semantically similar]\n  .claude/a.md → .agents/b.md\n## Suggested Questions\n- **Como o Bus chama o Vault?**\n  _Alta centralidade._\n";
        let (gods, surpresas, perguntas) = analisar_relatorio(md);
        assert_eq!(gods.len(), 2);
        assert_eq!(gods[0].nome, "EstadoApp");
        assert_eq!(gods[0].detalhe, "305 edges");
        assert_eq!(surpresas.len(), 1);
        assert_eq!(surpresas[0].titulo, "Spec A ↔ Spec B");
        assert_eq!(surpresas[0].confianca, "INFERRED");
        assert!(surpresas[0].detalhe.contains(".claude/a.md → .agents/b.md"));
        assert_eq!(perguntas, vec!["Como o Bus chama o Vault?"]);
    }
}
