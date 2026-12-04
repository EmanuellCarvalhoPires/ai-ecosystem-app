//! Varredura do cofre e índice das notas em memória.
//! O índice guarda todos os arquivos e pastas visíveis do cofre, as notas (.md) já analisadas,
//! o BM25 e o resolvedor de links. A leitura e a análise dos arquivos acontecem sempre fora da
//! trava de escrita; sob ela só se troca os dados.

use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};
use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, PoisonError, RwLock, RwLockReadGuard, RwLockWriteGuard};
use std::time::UNIX_EPOCH;

use serde::{Deserialize, Serialize};

use crate::indice::{CamposDocumento, IndiceBm25};
use crate::invalidados::{dividir_corpo, extrair_chaves};
use crate::links::ResolvedorLinks;
use crate::parser::{analisar_nota, MetadadosNota};
use crate::persistencia::{BancoIndice, NotaGravada};

/// Um arquivo do cofre. `caminho` é relativo ao cofre, com "/"; `nome` é o nome do arquivo sem a
/// última extensão; `extensao` vem em minúsculas, sem ponto ("" se não houver).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ArquivoCofre {
    pub caminho: String,
    pub nome: String,
    pub extensao: String,
    pub tamanho: u64,
    pub mtime_ms: i64,
}

/// Resultado de uma varredura do disco.
#[derive(Debug, Clone, Default)]
pub struct Varredura {
    pub arquivos: BTreeMap<String, ArquivoCofre>,
    /// Pastas relativas ao cofre (a raiz não entra).
    pub pastas: BTreeSet<String>,
}

/// Nota indexada: arquivo (com a marca de mtime e tamanho), metadados e menções a chaves.
#[derive(Debug, Clone, PartialEq)]
pub struct NotaIndexada {
    pub arquivo: ArquivoCofre,
    pub meta: MetadadosNota,
    pub mencoes: BTreeSet<String>,
}

/// Quantas notas (.md), arquivos ou pastas entraram, mudaram ou saíram do índice.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Mudancas {
    pub novas: usize,
    pub alteradas: usize,
    pub removidas: usize,
    pub arquivos_alterados: usize,
    pub pastas_alteradas: usize,
}

impl Mudancas {
    /// Verdadeiro se qualquer nota, arquivo (mesmo não-.md) ou pasta mudou no índice.
    pub fn houve_mudanca(&self) -> bool {
        self.novas > 0
            || self.alteradas > 0
            || self.removidas > 0
            || self.arquivos_alterados > 0
            || self.pastas_alteradas > 0
    }
}

/// Nome sem a última extensão e extensão em minúsculas. Um "." no começo do nome não conta.
fn nome_e_extensao(caminho: &str) -> (String, String) {
    let arquivo = caminho.rsplit('/').next().unwrap_or(caminho);
    match arquivo.rfind('.') {
        Some(i) if i > 0 => (arquivo[..i].to_string(), arquivo[i + 1..].to_lowercase()),
        _ => (arquivo.to_string(), String::new()),
    }
}

fn mtime_ms(meta: &fs::Metadata) -> i64 {
    meta.modified()
        .ok()
        .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
        .map_or(0, |d| i64::try_from(d.as_millis()).unwrap_or(i64::MAX))
}

fn novo_arquivo(caminho: String, tamanho: u64, mtime_ms: i64) -> ArquivoCofre {
    let (nome, extensao) = nome_e_extensao(&caminho);
    ArquivoCofre {
        caminho,
        nome,
        extensao,
        tamanho,
        mtime_ms,
    }
}

fn arquivo_do_disco(caminho: String, meta: &fs::Metadata) -> ArquivoCofre {
    novo_arquivo(caminho, meta.len(), mtime_ms(meta))
}

fn e_nota(arquivo: &ArquivoCofre) -> bool {
    arquivo.extensao == "md"
}

fn mesma_marca(a: &ArquivoCofre, b: &ArquivoCofre) -> bool {
    a.mtime_ms == b.mtime_ms && a.tamanho == b.tamanho
}

/// Pastas acima do caminho ("a/b/c.md" → "a" e "a/b").
fn ancestrais(caminho: &str) -> impl Iterator<Item = String> + '_ {
    caminho
        .match_indices('/')
        .map(move |(i, _)| caminho[..i].to_string())
}

/// Algum segmento do caminho começa com "." (oculto para o Obsidian).
pub(crate) fn oculto(caminho: &str) -> bool {
    caminho.split('/').any(|s| s.starts_with('.'))
}

/// Percorre `dir_abs` (que corresponde a `rel` no cofre) e acumula arquivos e pastas.
fn percorrer(dir_abs: &Path, rel: &str, saida: &mut Varredura, visitadas: &mut HashSet<PathBuf>) {
    // Evita ciclos de links simbólicos.
    if let Ok(canonico) = fs::canonicalize(dir_abs) {
        if !visitadas.insert(canonico) {
            return;
        }
    }
    let Ok(entradas) = fs::read_dir(dir_abs) else {
        return;
    };
    for entrada in entradas.flatten() {
        let nome = entrada.file_name().to_string_lossy().to_string();
        if nome.starts_with('.') {
            continue;
        }
        let caminho = if rel.is_empty() {
            nome
        } else {
            format!("{rel}/{nome}")
        };
        let abs = entrada.path();
        // Links simbólicos são seguidos; para o resto os metadados da entrada bastam.
        let meta = match entrada.file_type() {
            Ok(tipo) if tipo.is_symlink() => fs::metadata(&abs),
            _ => entrada.metadata(),
        };
        let Ok(meta) = meta else {
            continue;
        };
        if meta.is_dir() {
            saida.pastas.insert(caminho.clone());
            percorrer(&abs, &caminho, saida, visitadas);
        } else if meta.is_file() {
            saida
                .arquivos
                .insert(caminho.clone(), arquivo_do_disco(caminho, &meta));
        }
    }
}

/// Percorre o cofre ignorando arquivos e pastas cujo nome começa com "." (como o Obsidian). Erros de leitura de uma pasta são pulados.
pub fn varrer(pasta_cofre: &Path) -> Varredura {
    let mut saida = Varredura::default();
    percorrer(pasta_cofre, "", &mut saida, &mut HashSet::new());
    saida
}

/// Texto do arquivo em UTF-8 (com perdas) e sem BOM.
fn ler_texto_em(pasta_cofre: &Path, caminho: &str) -> io::Result<String> {
    let bytes = fs::read(pasta_cofre.join(caminho))?;
    let texto = String::from_utf8_lossy(&bytes);
    Ok(texto.strip_prefix('\u{feff}').unwrap_or(&texto).to_string())
}

/// Nota lida e analisada fora da trava, pronta para entrar no índice.
struct NotaLida {
    nota: NotaIndexada,
    campos: CamposDocumento,
}

/// Lê e analisa a nota como o sincronizarIndice do plugin.
fn analisar(pasta_cofre: &Path, arquivo: &ArquivoCofre) -> io::Result<NotaLida> {
    let texto = ler_texto_em(pasta_cofre, &arquivo.caminho)?;
    let meta = analisar_nota(&texto);
    let dividido = dividir_corpo(&texto);
    let campos = CamposDocumento {
        titulo: arquivo.nome.clone(),
        tags: meta.tags_todas().join(" "),
        up: meta.up().join(" "),
        corpo: dividido.corpo,
        prioritario: dividido.prioritario,
        invalidado: dividido.invalidado,
    };
    let mencoes = extrair_chaves(&texto);
    Ok(NotaLida {
        nota: NotaIndexada {
            arquivo: arquivo.clone(),
            meta,
            mencoes,
        },
        campos,
    })
}

fn para_gravar(lida: &NotaLida) -> Option<NotaGravada> {
    let arquivo = &lida.nota.arquivo;
    Some(NotaGravada {
        caminho: arquivo.caminho.clone(),
        mtime_ms: arquivo.mtime_ms,
        tamanho: arquivo.tamanho,
        meta_json: serde_json::to_string(&lida.nota.meta).ok()?,
        campos_json: serde_json::to_string(&lida.campos).ok()?,
        mencoes_json: serde_json::to_string(&lida.nota.mencoes).ok()?,
    })
}

/// Índice do cofre em memória.
pub struct IndiceCofre {
    pasta_cofre: PathBuf,
    /// Todos os arquivos visíveis, de qualquer extensão.
    arquivos: BTreeMap<String, ArquivoCofre>,
    pastas: BTreeSet<String>,
    /// Só as notas (.md).
    notas: HashMap<String, NotaIndexada>,
    bm25: IndiceBm25,
    resolvedor: ResolvedorLinks,
}

impl IndiceCofre {
    pub fn novo(pasta_cofre: PathBuf) -> IndiceCofre {
        IndiceCofre {
            pasta_cofre,
            arquivos: BTreeMap::new(),
            pastas: BTreeSet::new(),
            notas: HashMap::new(),
            bm25: IndiceBm25::new(),
            resolvedor: ResolvedorLinks::default(),
        }
    }

    pub fn pasta_cofre(&self) -> &Path {
        &self.pasta_cofre
    }

    /// Carrega as notas gravadas (sem ler arquivos .md): meta, campos (refaz o BM25) e menções. Devolve quantas.
    /// Linhas com JSON inválido são puladas (a próxima reconciliação relê essas notas).
    pub fn carregar_do_banco(&mut self, banco: &BancoIndice) -> Result<usize, String> {
        let gravadas = banco.carregar_notas()?;
        let mut total = 0;
        for gravada in gravadas {
            let meta = serde_json::from_str::<MetadadosNota>(&gravada.meta_json);
            let campos = serde_json::from_str::<CamposDocumento>(&gravada.campos_json);
            let mencoes = serde_json::from_str::<BTreeSet<String>>(&gravada.mencoes_json);
            let (Ok(meta), Ok(campos), Ok(mencoes)) = (meta, campos, mencoes) else {
                continue;
            };
            let arquivo = novo_arquivo(gravada.caminho, gravada.tamanho, gravada.mtime_ms);
            self.incluir_arquivo(arquivo.clone());
            self.incluir_nota(NotaLida {
                nota: NotaIndexada {
                    arquivo,
                    meta,
                    mencoes,
                },
                campos,
            });
            total += 1;
        }
        Ok(total)
    }

    pub fn arquivos(&self) -> &BTreeMap<String, ArquivoCofre> {
        &self.arquivos
    }

    pub fn pastas(&self) -> &BTreeSet<String> {
        &self.pastas
    }

    pub fn notas(&self) -> impl Iterator<Item = &NotaIndexada> {
        self.notas.values()
    }

    pub fn nota(&self, caminho: &str) -> Option<&NotaIndexada> {
        self.notas.get(caminho)
    }

    pub fn bm25(&self) -> &IndiceBm25 {
        &self.bm25
    }

    pub fn resolvedor(&self) -> &ResolvedorLinks {
        &self.resolvedor
    }

    /// Texto do arquivo (UTF-8 com perdas, sem BOM), lido do disco.
    pub fn ler_texto(&self, caminho: &str) -> io::Result<String> {
        ler_texto_em(&self.pasta_cofre, caminho)
    }

    /// Põe (ou troca) o arquivo e cria as pastas acima dele.
    fn incluir_arquivo(&mut self, arquivo: ArquivoCofre) {
        self.pastas.extend(ancestrais(&arquivo.caminho));
        let caminho = arquivo.caminho.clone();
        if self.arquivos.insert(caminho.clone(), arquivo).is_none() {
            self.resolvedor.adicionar(&caminho);
        }
    }

    fn tirar_arquivo(&mut self, caminho: &str) {
        if self.arquivos.remove(caminho).is_some() {
            self.resolvedor.remover(caminho);
        }
    }

    /// Indexa a nota. Devolve se ela já estava no índice.
    fn incluir_nota(&mut self, lida: NotaLida) -> bool {
        let caminho = lida.nota.arquivo.caminho.clone();
        self.bm25.atualizar(&caminho, &lida.campos);
        self.notas.insert(caminho, lida.nota).is_some()
    }

    fn tirar_nota(&mut self, caminho: &str) -> bool {
        self.bm25.remover(caminho);
        self.notas.remove(caminho).is_some()
    }
}

fn ler_trava(indice: &RwLock<IndiceCofre>) -> RwLockReadGuard<'_, IndiceCofre> {
    indice.read().unwrap_or_else(PoisonError::into_inner)
}

fn escrever_trava(indice: &RwLock<IndiceCofre>) -> RwLockWriteGuard<'_, IndiceCofre> {
    indice.write().unwrap_or_else(PoisonError::into_inner)
}

/// Parte do cofre que uma sincronização cobre: o que estiver nela e não for achado no disco sai.
enum Escopo {
    Tudo,
    /// Cada caminho e tudo que estiver abaixo dele.
    Caminhos(Vec<String>),
}

impl Escopo {
    fn contem(&self, caminho: &str) -> bool {
        match self {
            Escopo::Tudo => true,
            Escopo::Caminhos(lista) => lista.iter().any(|c| {
                caminho == c
                    || (caminho.len() > c.len()
                        && caminho.starts_with(c.as_str())
                        && caminho.as_bytes()[c.len()] == b'/')
            }),
        }
    }
}

/// Deixa o escopo do índice igual ao achado no disco: relê só as notas novas ou com outra marca.
fn sincronizar(
    indice: &RwLock<IndiceCofre>,
    banco: Option<&Mutex<BancoIndice>>,
    pasta_cofre: &Path,
    escopo: &Escopo,
    achados: Varredura,
) -> Mudancas {
    // 1. Compara as marcas sob a trava de leitura.
    let a_ler: Vec<ArquivoCofre> = {
        let guarda = ler_trava(indice);
        achados
            .arquivos
            .values()
            .filter(|a| e_nota(a))
            .filter(|a| {
                !guarda
                    .notas
                    .get(&a.caminho)
                    .is_some_and(|n| mesma_marca(&n.arquivo, a))
            })
            .cloned()
            .collect()
    };

    // 2. Lê e analisa fora da trava. Uma nota que falhar fica como está e é tentada de novo depois.
    let lidas: Vec<NotaLida> = a_ler
        .iter()
        .filter_map(|a| analisar(pasta_cofre, a).ok())
        .collect();
    let gravar: Vec<NotaGravada> = lidas.iter().filter_map(para_gravar).collect();

    // 3. Aplica sob a trava de escrita.
    let mut mudancas = Mudancas::default();
    let removidas: Vec<String> = {
        let mut guarda = escrever_trava(indice);
        let g = &mut *guarda;

        let removidas: Vec<String> = g
            .notas
            .keys()
            .filter(|c| escopo.contem(c) && !achados.arquivos.contains_key(*c))
            .cloned()
            .collect();
        for caminho in &removidas {
            g.tirar_nota(caminho);
        }
        mudancas.removidas = removidas.len();

        let sumidos: Vec<String> = g
            .arquivos
            .keys()
            .filter(|c| escopo.contem(c) && !achados.arquivos.contains_key(*c))
            .cloned()
            .collect();
        mudancas.arquivos_alterados += sumidos.len();
        for caminho in &sumidos {
            g.tirar_arquivo(caminho);
        }
        let pastas_antes = g.pastas.len();
        g.pastas
            .retain(|p| !escopo.contem(p) || achados.pastas.contains(p));
        let pastas_removidas = pastas_antes.saturating_sub(g.pastas.len());
        let mut pastas_adicionadas = 0usize;
        for pasta in achados.pastas {
            if g.pastas.insert(pasta) {
                pastas_adicionadas += 1;
            }
        }
        mudancas.pastas_alteradas += pastas_removidas + pastas_adicionadas;
        for arquivo in achados.arquivos.into_values() {
            let mudou = g
                .arquivos
                .get(&arquivo.caminho)
                .is_none_or(|atual| !mesma_marca(atual, &arquivo));
            if mudou {
                mudancas.arquivos_alterados += 1;
            }
            g.incluir_arquivo(arquivo);
        }

        for lida in lidas {
            if g.incluir_nota(lida) {
                mudancas.alteradas += 1;
            } else {
                mudancas.novas += 1;
            }
        }
        removidas
    };

    // 4. Grava no banco, já sem a trava do índice.
    if let Some(banco) = banco {
        if !gravar.is_empty() || !removidas.is_empty() {
            let mut banco = banco.lock().unwrap_or_else(PoisonError::into_inner);
            if let Err(e) = banco.gravar_lote(&gravar, &removidas) {
                eprintln!("ai-ecosystem-index: falha ao gravar o índice no banco: {e}");
            }
        }
    }
    mudancas
}

/// Varre o disco e acerta o índice: relê só notas novas ou com mtime ou tamanho diferentes, remove as que sumiram, atualiza arquivos, pastas e o resolvedor, e grava no banco (se houver).
pub fn reconciliar(indice: &RwLock<IndiceCofre>, banco: Option<&Mutex<BancoIndice>>) -> Mudancas {
    let pasta = ler_trava(indice).pasta_cofre.clone();
    let achados = varrer(&pasta);
    sincronizar(indice, banco, &pasta, &Escopo::Tudo, achados)
}

/// Acerta só os caminhos dados (criados, alterados ou apagados). Uma pasta apagada remove tudo que estava nela.
/// Caminhos ocultos (algum segmento começando com ".") são ignorados; a raiz ("") vira uma reconciliação completa.
pub fn atualizar_caminhos(
    indice: &RwLock<IndiceCofre>,
    banco: Option<&Mutex<BancoIndice>>,
    caminhos: &[String],
) -> Mudancas {
    let mut alvos: Vec<String> = caminhos
        .iter()
        .map(|c| c.replace('\\', "/").trim_matches('/').to_string())
        .collect();
    if alvos.iter().any(String::is_empty) {
        return reconciliar(indice, banco);
    }
    alvos.retain(|c| !oculto(c));
    alvos.sort();
    alvos.dedup();
    if alvos.is_empty() {
        return Mudancas::default();
    }

    let pasta = ler_trava(indice).pasta_cofre.clone();
    let mut achados = Varredura::default();
    let mut escopo = Vec::new();
    for caminho in alvos {
        let abs = pasta.join(&caminho);
        match fs::metadata(&abs) {
            Ok(meta) => {
                achados.pastas.extend(ancestrais(&caminho));
                if meta.is_dir() {
                    achados.pastas.insert(caminho.clone());
                    percorrer(&abs, &caminho, &mut achados, &mut HashSet::new());
                } else if meta.is_file() {
                    achados
                        .arquivos
                        .insert(caminho.clone(), arquivo_do_disco(caminho.clone(), &meta));
                }
                escopo.push(caminho);
            }
            // Apagado: entra no escopo sem nada achado, então sai do índice com o que houver abaixo.
            Err(e) if e.kind() == io::ErrorKind::NotFound => escopo.push(caminho),
            // Outro erro (acesso negado, por exemplo): não dá para saber o estado; fica como está.
            Err(_) => {}
        }
    }
    if escopo.is_empty() {
        return Mudancas::default();
    }
    sincronizar(indice, banco, &pasta, &Escopo::Caminhos(escopo), achados)
}

#[cfg(test)]
mod testes {
    use super::*;
    use crate::indice::{OpcoesPontuacao, TermoConsulta};
    use crate::persistencia::ARQUIVO_INDICE;

    fn cofre_temporario() -> tempfile::TempDir {
        tempfile::Builder::new().prefix("cofre").tempdir().unwrap()
    }

    fn escrever(pasta: &Path, caminho: &str, texto: &str) {
        let abs = pasta.join(caminho);
        fs::create_dir_all(abs.parent().unwrap()).unwrap();
        fs::write(abs, texto).unwrap();
    }

    fn pontuar(indice: &IndiceCofre, palavra: &str) -> Vec<(String, f64)> {
        let termos = [TermoConsulta {
            variantes: vec![palavra.to_string()],
            regex_exato: None,
        }];
        let opcoes = OpcoesPontuacao {
            exato: false,
            candidatos: None,
            incluir_invalidados: false,
        };
        let mut pontos: Vec<(String, f64)> = indice
            .bm25()
            .pontuar(&termos, &opcoes)
            .into_iter()
            .collect();
        pontos.sort_by(|a, b| a.0.cmp(&b.0));
        pontos
    }

    fn criar_tres_notas(pasta: &Path) {
        escrever(
            pasta,
            "alfa.md",
            "---\ntags: [projeto]\nup: \"[[Beta]]\"\n---\n# Alfa\nTexto sobre deploy. PROJ-12\n",
        );
        escrever(pasta, "Beta.md", "# Beta\nOutro texto, sem a palavra.\n");
        escrever(pasta, "sub/gama.md", "Gama fala de deploy e de [[alfa]].\n");
        escrever(pasta, "sub/anexo.png", "png");
        escrever(pasta, ".oculta/escondida.md", "deploy escondido");
        escrever(pasta, "sub/.rascunho.md", "deploy oculto");
    }

    #[test]
    fn nome_e_extensao_do_caminho() {
        assert_eq!(
            nome_e_extensao("a/b/Nota.Final.MD"),
            ("Nota.Final".to_string(), "md".to_string())
        );
        assert_eq!(
            nome_e_extensao("LEIAME"),
            ("LEIAME".to_string(), String::new())
        );
    }

    #[test]
    fn varrer_ignora_ocultos() {
        let pasta = cofre_temporario();
        criar_tres_notas(pasta.path());

        let v = varrer(pasta.path());

        let caminhos: Vec<&str> = v.arquivos.keys().map(String::as_str).collect();
        assert_eq!(
            caminhos,
            vec!["Beta.md", "alfa.md", "sub/anexo.png", "sub/gama.md"]
        );
        assert_eq!(v.pastas.iter().collect::<Vec<_>>(), vec!["sub"]);
        let gama = &v.arquivos["sub/gama.md"];
        assert_eq!(gama.nome, "gama");
        assert_eq!(gama.extensao, "md");
        assert!(gama.tamanho > 0);
        assert!(gama.mtime_ms > 0);
    }

    #[test]
    fn reconciliar_acha_novas_alteradas_e_removidas() {
        let pasta = cofre_temporario();
        criar_tres_notas(pasta.path());
        let indice = RwLock::new(IndiceCofre::novo(pasta.path().to_path_buf()));

        let m = reconciliar(&indice, None);
        assert_eq!((m.novas, m.alteradas, m.removidas), (3, 0, 0));
        assert!(m.arquivos_alterados >= 4);
        assert!(m.pastas_alteradas >= 1);
        {
            let g = indice.read().unwrap();
            assert_eq!(g.notas().count(), 3);
            assert!(g.nota(".oculta/escondida.md").is_none());
            assert!(g.arquivos().contains_key("sub/anexo.png"));
            assert!(!g.pastas().contains(".oculta"));
            assert_eq!(
                g.resolvedor().resolver("alfa", "sub/gama.md").as_deref(),
                Some("alfa.md")
            );
            let alfa = g.nota("alfa.md").unwrap();
            assert!(alfa.mencoes.contains("proj-12"));
            assert_eq!(alfa.meta.tags_todas(), vec!["projeto"]);
            let achados: Vec<String> = pontuar(&g, "deploy").into_iter().map(|p| p.0).collect();
            assert_eq!(achados, vec!["alfa.md", "sub/gama.md"]);
        }

        // Nada mudou: nada é relido.
        assert_eq!(reconciliar(&indice, None), Mudancas::default());

        escrever(
            pasta.path(),
            "Beta.md",
            "# Beta\nAgora fala de deploy também.\n",
        );
        let m = reconciliar(&indice, None);
        assert_eq!((m.novas, m.alteradas, m.removidas), (0, 1, 0));
        assert_eq!(pontuar(&indice.read().unwrap(), "deploy").len(), 3);

        fs::remove_file(pasta.path().join("alfa.md")).unwrap();
        let m = reconciliar(&indice, None);
        assert_eq!((m.novas, m.alteradas, m.removidas), (0, 0, 1));
        let g = indice.read().unwrap();
        assert!(g.nota("alfa.md").is_none());
        assert!(!g.arquivos().contains_key("alfa.md"));
        assert!(!g.bm25().tem("alfa.md"));
        assert_eq!(g.resolvedor().resolver("alfa", "sub/gama.md"), None);
    }

    #[test]
    fn atualizar_caminhos_acerta_arquivos_e_pastas() {
        let pasta = cofre_temporario();
        criar_tres_notas(pasta.path());
        let indice = RwLock::new(IndiceCofre::novo(pasta.path().to_path_buf()));
        reconciliar(&indice, None);

        escrever(pasta.path(), "nova/delta.md", "delta");
        let m = atualizar_caminhos(&indice, None, &["nova\\delta.md".to_string()]);
        assert_eq!(m.novas, 1);
        assert!(indice.read().unwrap().pastas().contains("nova"));

        // Pasta apagada: tudo que estava nela sai.
        fs::remove_dir_all(pasta.path().join("sub")).unwrap();
        let m = atualizar_caminhos(&indice, None, &["sub".to_string()]);
        assert_eq!(m.removidas, 1);
        let g = indice.read().unwrap();
        assert!(g.nota("sub/gama.md").is_none());
        assert!(!g.arquivos().contains_key("sub/anexo.png"));
        assert!(!g.pastas().contains("sub"));
        assert!(g.nota("alfa.md").is_some());
        drop(g);

        // Caminho oculto é ignorado.
        let m = atualizar_caminhos(&indice, None, &[".oculta/escondida.md".to_string()]);
        assert_eq!(m, Mudancas::default());
    }

    #[test]
    fn carregar_do_banco_refaz_o_indice_sem_ler_arquivos() {
        let pasta = cofre_temporario();
        let cofre = pasta.path().join("cofre");
        criar_tres_notas(&cofre);
        let arquivo_banco = pasta.path().join(ARQUIVO_INDICE);

        let (notas_antes, pontos_antes) = {
            let banco = Mutex::new(BancoIndice::abrir(&arquivo_banco, &cofre).unwrap());
            let indice = RwLock::new(IndiceCofre::novo(cofre.clone()));
            assert_eq!(reconciliar(&indice, Some(&banco)).novas, 3);
            let g = indice.read().unwrap();
            let mut notas: Vec<NotaIndexada> = g.notas().cloned().collect();
            notas.sort_by(|a, b| a.arquivo.caminho.cmp(&b.arquivo.caminho));
            (notas, pontuar(&g, "deploy"))
        };

        // Sem os .md no disco, só o banco pode refazer o índice.
        for caminho in ["alfa.md", "Beta.md", "sub/gama.md"] {
            fs::remove_file(cofre.join(caminho)).unwrap();
        }

        let banco = BancoIndice::abrir(&arquivo_banco, &cofre).unwrap();
        let mut novo = IndiceCofre::novo(cofre.clone());
        assert_eq!(novo.carregar_do_banco(&banco).unwrap(), 3);

        let mut notas: Vec<NotaIndexada> = novo.notas().cloned().collect();
        notas.sort_by(|a, b| a.arquivo.caminho.cmp(&b.arquivo.caminho));
        assert_eq!(notas, notas_antes);
        assert_eq!(pontuar(&novo, "deploy"), pontos_antes);
        assert_eq!(
            novo.resolvedor().resolver("alfa", "sub/gama.md").as_deref(),
            Some("alfa.md")
        );
        assert!(novo.pastas().contains("sub"));
    }
}
