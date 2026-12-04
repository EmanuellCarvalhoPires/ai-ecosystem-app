//! Rastreamento de projetos do cofre (`dev/projeto`) e decisão de escopo por `cwd`.

use std::fs;
use std::path::{Path, PathBuf};
use std::sync::{LazyLock, Mutex};
use std::time::{SystemTime, UNIX_EPOCH};

use ai_ecosystem_index::cofre::varrer;
use ai_ecosystem_index::parser::analisar_nota;
use regex::Regex;
use unicode_normalization::char::is_combining_mark;
use unicode_normalization::UnicodeNormalization;

const CACHE_PROJETOS_TTL_MS: u64 = 10_000;

static RE_CLONE_LOCAL: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"\*\*Clone local:\*\*\s*`([^`]+)`").expect("regex valida"));

/// Projeto mapeado a partir de uma nota do cofre com a tag `dev/projeto`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Projeto {
    pub nome: String,
    /// Pasta da nota relativa ao cofre, separada por `/` (`""` quando na raiz).
    pub pasta: String,
    /// Caminho da nota relativo ao cofre, separado por `/`.
    pub caminho_nota: String,
    pub clone_path: Option<PathBuf>,
}

/// Origem do rastreamento quando uma conversa deve gerar log.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum MotivoRastreamento {
    Projeto(String),
    Cofre,
    Pasta,
}

/// Decisão sobre rastrear ou ignorar uma conversa a partir do seu `cwd`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum DecisaoCwd {
    Rastrear(MotivoRastreamento),
    Fora,
}

impl DecisaoCwd {
    /// Verdadeiro quando o `cwd` deve ser rastreado.
    pub fn deve_rastrear(&self) -> bool {
        matches!(self, DecisaoCwd::Rastrear(_))
    }

    /// Nome do projeto associado quando o motivo for `Projeto(nome)`.
    pub fn projeto(&self) -> Option<&str> {
        match self {
            DecisaoCwd::Rastrear(MotivoRastreamento::Projeto(nome)) => Some(nome.as_str()),
            _ => None,
        }
    }
}

struct CacheProjetos {
    em_ms: u64,
    projetos: Vec<Projeto>,
}

/// Rastreador de projetos e caminhos acompanhados no cofre.
pub struct RastreadorProjetos {
    cofre: PathBuf,
    pastas_acompanhadas: Vec<PathBuf>,
    relogio: Box<dyn Fn() -> u64 + Send + Sync>,
    cache: Mutex<Option<CacheProjetos>>,
}

fn relogio_sistema_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| u64::try_from(d.as_millis()).unwrap_or(u64::MAX))
}

impl RastreadorProjetos {
    /// Cria um rastreador usando o relógio do sistema e cache de 10 segundos.
    pub fn novo(cofre: PathBuf, pastas_acompanhadas: Vec<PathBuf>) -> Self {
        Self::com_relogio(cofre, pastas_acompanhadas, relogio_sistema_ms)
    }

    /// Cria um rastreador com relógio injetado (útil para testes sem espera).
    pub fn com_relogio(
        cofre: PathBuf,
        pastas_acompanhadas: Vec<PathBuf>,
        relogio: impl Fn() -> u64 + Send + Sync + 'static,
    ) -> Self {
        Self {
            cofre,
            pastas_acompanhadas,
            relogio: Box::new(relogio),
            cache: Mutex::new(None),
        }
    }

    /// Invalida o cache em memória para forçar nova varredura na próxima consulta.
    pub fn invalidar(&self) {
        if let Ok(mut guarda) = self.cache.lock() {
            *guarda = None;
        }
    }

    /// Lista os projetos com a tag `dev/projeto` no cofre (cache de 10 s).
    pub fn listar(&self) -> Vec<Projeto> {
        let agora = (self.relogio)();
        if let Ok(guarda) = self.cache.lock() {
            if let Some(cache) = guarda.as_ref() {
                if agora.saturating_sub(cache.em_ms) < CACHE_PROJETOS_TTL_MS {
                    return cache.projetos.clone();
                }
            }
        }

        let projetos = self.varrer_projetos();
        if let Ok(mut guarda) = self.cache.lock() {
            *guarda = Some(CacheProjetos {
                em_ms: (self.relogio)(),
                projetos: projetos.clone(),
            });
        }
        projetos
    }

    fn varrer_projetos(&self) -> Vec<Projeto> {
        let varredura = varrer(&self.cofre);
        let mut saida = Vec::new();

        for arquivo in varredura.arquivos.values() {
            if arquivo.extensao != "md" {
                continue;
            }
            let Ok(bytes) = fs::read(self.cofre.join(&arquivo.caminho)) else {
                continue;
            };
            let bruto = String::from_utf8_lossy(&bytes);
            let texto = bruto.strip_prefix('\u{feff}').unwrap_or(&bruto);
            let meta = analisar_nota(texto);
            let eh_projeto = meta
                .tags_todas()
                .iter()
                .any(|t| t.eq_ignore_ascii_case("dev/projeto"));
            if !eh_projeto {
                continue;
            }

            let corpo = corpo_sem_frontmatter(texto, meta.fim_frontmatter);
            let clone_path = RE_CLONE_LOCAL
                .captures(&corpo)
                .and_then(|c| c.get(1))
                .map(|m| m.as_str().trim())
                .filter(|s| !s.is_empty())
                .map(PathBuf::from);

            let pasta = match arquivo.caminho.rsplit_once('/') {
                Some((dir, _)) => dir.to_string(),
                None => String::new(),
            };

            saida.push(Projeto {
                nome: arquivo.nome.clone(),
                pasta,
                caminho_nota: arquivo.caminho.clone(),
                clone_path,
            });
        }

        saida
    }

    /// Decide se e por qual motivo uma conversa com `cwd` deve ser rastreada.
    pub fn resolver_cwd(&self, cwd: &str) -> DecisaoCwd {
        if cwd.trim().is_empty() {
            return DecisaoCwd::Fora;
        }

        let mut com_clone: Vec<Projeto> = self
            .listar()
            .into_iter()
            .filter(|p| p.clone_path.is_some())
            .collect();
        com_clone.sort_by(|a, b| {
            let la = a
                .clone_path
                .as_ref()
                .map_or(0, |p| normalizar_caminho_chave(&p.to_string_lossy()).len());
            let lb = b
                .clone_path
                .as_ref()
                .map_or(0, |p| normalizar_caminho_chave(&p.to_string_lossy()).len());
            lb.cmp(&la)
        });

        for projeto in com_clone {
            if let Some(ref clone) = projeto.clone_path {
                if esta_dentro(clone, cwd) {
                    return DecisaoCwd::Rastrear(MotivoRastreamento::Projeto(projeto.nome));
                }
            }
        }

        if esta_dentro(&self.cofre, cwd) {
            return DecisaoCwd::Rastrear(MotivoRastreamento::Cofre);
        }

        for pasta in &self.pastas_acompanhadas {
            if !pasta.to_string_lossy().trim().is_empty() && esta_dentro(pasta, cwd) {
                return DecisaoCwd::Rastrear(MotivoRastreamento::Pasta);
            }
        }

        DecisaoCwd::Fora
    }

    /// Busca um projeto pelo nome normalizado (sem `[[ ]]`, caminho, `.md`, acentos, espaços duplos e caixa).
    pub fn por_nome(&self, texto: &str) -> Option<Projeto> {
        let chave = normalizar_nome_projeto(texto);
        if chave.is_empty() {
            return None;
        }
        self.listar()
            .into_iter()
            .find(|p| normalizar_nome_projeto(&p.nome) == chave)
    }

    /// Sugere nomes de projetos parecidos com `texto` (contém ou distância de edição <= `max(2, tamanho/4)`).
    pub fn sugerir(&self, texto: &str) -> Vec<String> {
        let chave = normalizar_nome_projeto(texto);
        if chave.is_empty() {
            return Vec::new();
        }
        let chave_len = chave.chars().count();

        let mut candidatos: Vec<(usize, usize, String)> = Vec::new();
        for projeto in self.listar() {
            let outro = normalizar_nome_projeto(&projeto.nome);
            if outro.is_empty() {
                continue;
            }
            let dist = distancia_edicao(&chave, &outro);
            let tamanho = chave_len.max(outro.chars().count());
            let contem = outro.contains(&chave) || chave.contains(&outro);
            if contem || dist <= 2usize.max(tamanho / 4) {
                let score = if contem { dist.min(1) } else { dist };
                candidatos.push((score, dist, projeto.nome));
            }
        }

        candidatos.sort_by(|a, b| {
            a.0.cmp(&b.0)
                .then_with(|| a.1.cmp(&b.1))
                .then_with(|| a.2.cmp(&b.2))
        });
        candidatos.into_iter().map(|c| c.2).collect()
    }

    /// Casa o primeiro projeto cujo nome aparece como palavra inteira em `texto`
    /// (sem acento nem caixa, testando nomes mais longos primeiro).
    pub fn casar_no_texto(&self, texto: &str) -> Option<Projeto> {
        let mut projetos = self.listar();
        projetos.sort_by_key(|p| std::cmp::Reverse(p.nome.chars().count()));
        projetos
            .into_iter()
            .find(|p| contem_palavra_inteira(texto, &p.nome))
    }
}

fn corpo_sem_frontmatter(texto: &str, fim_frontmatter: Option<usize>) -> String {
    match fim_frontmatter {
        Some(fim) => texto
            .split('\n')
            .skip(fim + 1)
            .collect::<Vec<_>>()
            .join("\n"),
        None => texto.to_string(),
    }
}

/// Normaliza caminho para comparação insensível a caixa, barras e barra final.
pub(crate) fn normalizar_caminho_chave(caminho: &str) -> String {
    let mut s = caminho.trim().replace('\\', "/");
    if let Some(sem_unc) = s.strip_prefix("//?/") {
        s = sem_unc.to_string();
    }
    while s.ends_with('/') {
        s.pop();
    }
    s.to_lowercase()
}

/// Verdadeiro quando `filho` é a própria pasta `pai` ou está dentro dela.
pub(crate) fn esta_dentro(pai: &Path, filho: &str) -> bool {
    let p = normalizar_caminho_chave(&pai.to_string_lossy());
    let c = normalizar_caminho_chave(filho);
    if p.is_empty() || c.is_empty() {
        return false;
    }
    c == p || c.starts_with(&format!("{p}/"))
}

/// Remove acentos (NFD sem marcas combinantes) e converte para minúsculas mantendo pontuação e espaços.
pub(crate) fn sem_acento_e_minusculo(texto: &str) -> String {
    texto
        .nfd()
        .filter(|c| !is_combining_mark(*c))
        .collect::<String>()
        .to_lowercase()
}

/// Normaliza referência ou nome de projeto: remove `[[ ]]`, alias/âncora, caminho, `.md`,
/// acentos, espaços extras e caixa.
pub fn normalizar_nome_projeto(bruto: &str) -> String {
    let mut s = bruto.trim();
    s = s.strip_prefix("[[").unwrap_or(s);
    s = s.strip_suffix("]]").unwrap_or(s);
    let s = s.split('|').next().unwrap_or(s);
    let s = s.split('#').next().unwrap_or(s);
    let s = s.replace('\\', "/");
    let s = s.trim_end_matches('/');
    let s = s.rsplit('/').next().unwrap_or(s);
    let s = if s.len() >= 3 && s[s.len() - 3..].eq_ignore_ascii_case(".md") {
        &s[..s.len() - 3]
    } else {
        s
    };
    sem_acento_e_minusculo(s)
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
}

/// Verdadeiro quando `termo` aparece como palavra inteira em `texto`, ignorando acentos e caixa.
pub(crate) fn contem_palavra_inteira(texto: &str, termo: &str) -> bool {
    let termo_norm = sem_acento_e_minusculo(termo);
    let termo_norm = termo_norm.trim();
    if termo_norm.is_empty() {
        return false;
    }
    let texto_norm = sem_acento_e_minusculo(texto);
    let mut inicio = 0;

    while let Some(rel) = texto_norm[inicio..].find(termo_norm) {
        let idx = inicio + rel;
        let fim = idx + termo_norm.len();

        let antes_ok = texto_norm[..idx]
            .chars()
            .next_back()
            .is_none_or(|c| !c.is_alphanumeric());
        let depois_ok = texto_norm[fim..]
            .chars()
            .next()
            .is_none_or(|c| !c.is_alphanumeric());

        if antes_ok && depois_ok {
            return true;
        }

        match texto_norm[idx..].chars().next() {
            Some(ch) => inicio = idx + ch.len_utf8(),
            None => break,
        }
    }

    false
}

/// Distância de edição (Levenshtein) por `char`.
fn distancia_edicao(a: &str, b: &str) -> usize {
    let sa: Vec<char> = a.chars().collect();
    let sb: Vec<char> = b.chars().collect();
    let mut anterior: Vec<usize> = (0..=sb.len()).collect();

    for (i, ca) in sa.iter().enumerate() {
        let mut atual = vec![i + 1];
        for (j, cb) in sb.iter().enumerate() {
            let custo = usize::from(ca != cb);
            let val = (anterior[j + 1] + 1)
                .min(atual[j] + 1)
                .min(anterior[j] + custo);
            atual.push(val);
        }
        anterior = atual;
    }

    anterior[sb.len()]
}

#[cfg(test)]
mod testes {
    use super::*;
    use std::sync::atomic::{AtomicU64, Ordering as AtomicOrdering};
    use std::sync::Arc;

    #[test]
    fn cache_de_projetos_expira_em_10_segundos() {
        let tmp = tempfile::tempdir().unwrap();
        let cofre = tmp.path();
        fs::create_dir_all(cofre.join("Projetos")).unwrap();
        fs::write(
            cofre.join("Projetos/Alfa.md"),
            "---\ntags:\n  - dev/projeto\n---\n# Alfa\n",
        )
        .unwrap();

        let relogio = Arc::new(AtomicU64::new(1_000));
        let relogio_clone = Arc::clone(&relogio);
        let rastreador = RastreadorProjetos::com_relogio(cofre.to_path_buf(), vec![], move || {
            relogio_clone.load(AtomicOrdering::SeqCst)
        });

        assert_eq!(rastreador.listar().len(), 1);

        // Cria segundo projeto enquanto cache ainda é válido (< 10_000 ms).
        fs::write(
            cofre.join("Projetos/Beta.md"),
            "---\ntags:\n  - dev/projeto\n---\n# Beta\n",
        )
        .unwrap();
        relogio.store(10_999, AtomicOrdering::SeqCst);
        assert_eq!(rastreador.listar().len(), 1);

        // Após 10_000 ms o cache expira e encontra o segundo projeto.
        relogio.store(11_000, AtomicOrdering::SeqCst);
        assert_eq!(rastreador.listar().len(), 2);
    }
}
