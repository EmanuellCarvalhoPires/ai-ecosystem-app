//! Extração e mesclagem de entidades citadas em conversas (tickets Jira, PRs e projetos).

use std::collections::{BTreeSet, HashMap, HashSet};
use std::fs;
use std::path::Path;
use std::sync::{LazyLock, Mutex};
use std::time::{SystemTime, UNIX_EPOCH};

use ai_ecosystem_index::cofre::varrer;
use regex::Regex;

use crate::projetos::{contem_palavra_inteira, normalizar_caminho_chave, Projeto};

/// Nome base da nota do cofre que lista os prefixos reais de projetos Jira.
pub const NOTA_PREFIXOS_JIRA: &str = "Prefixos de Projetos Jira";

const CACHE_PREFIXOS_TTL_MS: u64 = 60_000;

/// Falsos positivos comuns da regex de tickets, usados apenas quando a nota de prefixos não está disponível.
pub const TICKET_STOPWORDS: &[&str] = &[
    "UTF", "SHA", "ISO", "GPT", "TLS", "SSL", "AES", "RSA", "RFC", "CVE", "MD", "PS", "UTC",
    "HTTP", "HTTPS", "TCP", "UDP", "IPV", "WIN", "LLM", "GMT", "BOM", "CRLF", "ES", "TS", "PDF",
    "USB", "PNG", "JPEG", "MP", "ECMA", "NFC", "NFD", "GBK", "CP", "WCAG", "OAUTH", "ARM", "AMD",
    "RTX", "GTX", "DDR", "IEEE", "ANSI", "ASCII",
];

static RE_TICKET: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"\b([A-Z][A-Z0-9]{1,9})-[0-9]+\b").expect("regex valida"));

static RE_PR: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"\bPR\s*#([0-9]+)\b").expect("regex valida"));

static RE_PREFIXO_TABELA: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"(?m)^\|\s*`([A-Z][A-Z0-9]*)`\s*\|").expect("regex valida"));

/// Entidades citadas extraídas dos turnos de uma conversa.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Entidades {
    pub tickets: Vec<String>,
    pub prs: Vec<String>,
    pub projetos: Vec<String>,
}

/// Conjunto de prefixos válidos de projetos Jira lidos da nota do cofre.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct PrefixosJira {
    prefixos: BTreeSet<String>,
}

struct EntradaCachePrefixos {
    em_ms: u64,
    prefixos: PrefixosJira,
}

static CACHE_PREFIXOS: LazyLock<Mutex<HashMap<String, EntradaCachePrefixos>>> =
    LazyLock::new(|| Mutex::new(HashMap::new()));

fn relogio_sistema_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| u64::try_from(d.as_millis()).unwrap_or(u64::MAX))
}

impl PrefixosJira {
    /// Cria um conjunto vazio de prefixos (ativa o fallback por `TICKET_STOPWORDS`).
    pub fn vazio() -> Self {
        Self::default()
    }

    /// Constrói a partir de um iterador de prefixos.
    pub fn de_conjunto<I, S>(prefixos: I) -> Self
    where
        I: IntoIterator<Item = S>,
        S: Into<String>,
    {
        let prefixos = prefixos
            .into_iter()
            .map(Into::into)
            .filter(|s| !s.is_empty())
            .collect();
        Self { prefixos }
    }

    /// Extrai os prefixos (`ATL`, `DEVAT`, etc.) das linhas de tabela Markdown (`| `ATL` | ...`).
    pub fn de_texto(conteudo: &str) -> Self {
        let mut prefixos = BTreeSet::new();
        for cap in RE_PREFIXO_TABELA.captures_iter(conteudo) {
            if let Some(m) = cap.get(1) {
                let p = m.as_str().trim();
                if !p.is_empty() {
                    prefixos.insert(p.to_string());
                }
            }
        }
        Self { prefixos }
    }

    /// Localiza `"Prefixos de Projetos Jira.md"` em qualquer pasta do cofre e lê seus prefixos (cache de 60 s).
    ///
    /// Devolve `PrefixosJira::vazio()` quando a nota não existe.
    pub fn carregar(cofre: &Path) -> Self {
        Self::carregar_com_relogio(cofre, relogio_sistema_ms())
    }

    /// Versão de `carregar` com instante explícito em milissegundos (para testes sem espera).
    pub fn carregar_com_relogio(cofre: &Path, agora_ms: u64) -> Self {
        let chave = normalizar_caminho_chave(&cofre.to_string_lossy());
        if let Ok(guarda) = CACHE_PREFIXOS.lock() {
            if let Some(entrada) = guarda.get(&chave) {
                if agora_ms.saturating_sub(entrada.em_ms) < CACHE_PREFIXOS_TTL_MS {
                    return entrada.prefixos.clone();
                }
            }
        }

        let carregado = ler_prefixos_do_cofre(cofre);
        if let Ok(mut guarda) = CACHE_PREFIXOS.lock() {
            guarda.insert(
                chave,
                EntradaCachePrefixos {
                    em_ms: agora_ms,
                    prefixos: carregado.clone(),
                },
            );
        }
        carregado
    }

    /// Invalida o cache de prefixos para um cofre específico.
    pub fn invalidar_cache(cofre: &Path) {
        let chave = normalizar_caminho_chave(&cofre.to_string_lossy());
        if let Ok(mut guarda) = CACHE_PREFIXOS.lock() {
            guarda.remove(&chave);
        }
    }

    /// Verdadeiro quando não há prefixos conhecidos carregados.
    pub fn esta_vazio(&self) -> bool {
        self.prefixos.is_empty()
    }

    /// Verdadeiro quando `prefixo` consta na tabela carregada.
    pub fn contem(&self, prefixo: &str) -> bool {
        self.prefixos.contains(prefixo)
    }

    /// Conjunto dos prefixos carregados.
    pub fn itens(&self) -> &BTreeSet<String> {
        &self.prefixos
    }
}

fn ler_prefixos_do_cofre(cofre: &Path) -> PrefixosJira {
    let varredura = varrer(cofre);
    let Some(arquivo) = varredura
        .arquivos
        .values()
        .find(|a| a.extensao == "md" && a.nome == NOTA_PREFIXOS_JIRA)
    else {
        return PrefixosJira::vazio();
    };

    let Ok(bytes) = fs::read(cofre.join(&arquivo.caminho)) else {
        return PrefixosJira::vazio();
    };
    let bruto = String::from_utf8_lossy(&bytes);
    let texto = bruto.strip_prefix('\u{feff}').unwrap_or(&bruto);
    PrefixosJira::de_texto(texto)
}

fn inserir_unico(lista: &mut Vec<String>, vistos: &mut HashSet<String>, valor: String) {
    if vistos.insert(valor.clone()) {
        lista.push(valor);
    }
}

/// Extrai tickets Jira, pull requests e nomes de projetos citados nos `textos`.
pub fn extrair(textos: &[&str], prefixos: &PrefixosJira, projetos: &[Projeto]) -> Entidades {
    let mut tickets = Vec::new();
    let mut vistos_tickets = HashSet::new();

    let mut prs = Vec::new();
    let mut vistos_prs = HashSet::new();

    let mut projetos_citados = Vec::new();
    let mut vistos_projetos = HashSet::new();

    let mut projetos_ordenados: Vec<&Projeto> = projetos.iter().collect();
    projetos_ordenados.sort_by_key(|p| std::cmp::Reverse(p.nome.chars().count()));

    let usar_tabela = !prefixos.esta_vazio();

    for &texto in textos {
        for cap in RE_TICKET.captures_iter(texto) {
            let completo = cap.get(0).map_or("", |m| m.as_str());
            let prefixo = cap.get(1).map_or("", |m| m.as_str());
            let valido = if usar_tabela {
                prefixos.contem(prefixo)
            } else {
                !TICKET_STOPWORDS.contains(&prefixo)
            };
            if valido && !completo.is_empty() {
                inserir_unico(&mut tickets, &mut vistos_tickets, completo.to_string());
            }
        }

        for cap in RE_PR.captures_iter(texto) {
            if let Some(num) = cap.get(1) {
                inserir_unico(&mut prs, &mut vistos_prs, format!("PR #{}", num.as_str()));
            }
        }

        for projeto in &projetos_ordenados {
            if vistos_projetos.contains(&projeto.nome) {
                continue;
            }
            if contem_palavra_inteira(texto, &projeto.nome) {
                inserir_unico(
                    &mut projetos_citados,
                    &mut vistos_projetos,
                    projeto.nome.clone(),
                );
            }
        }
    }

    Entidades {
        tickets,
        prs,
        projetos: projetos_citados,
    }
}

fn mesclar_lista(existentes: &[String], novas: &[String]) -> Vec<String> {
    let mut saida = Vec::with_capacity(existentes.len() + novas.len());
    let mut vistos = HashSet::new();
    for item in existentes.iter().chain(novas.iter()) {
        inserir_unico(&mut saida, &mut vistos, item.clone());
    }
    saida
}

/// Mescla novas entidades às existentes sem duplicar e preservando a ordem do que já existia.
pub fn mesclar(existentes: &Entidades, novas: &Entidades) -> Entidades {
    Entidades {
        tickets: mesclar_lista(&existentes.tickets, &novas.tickets),
        prs: mesclar_lista(&existentes.prs, &novas.prs),
        projetos: mesclar_lista(&existentes.projetos, &novas.projetos),
    }
}

#[cfg(test)]
mod testes {
    use super::*;

    #[test]
    fn cache_de_prefixos_expira_em_60_segundos() {
        let tmp = tempfile::tempdir().unwrap();
        let cofre = tmp.path();
        fs::write(
            cofre.join("Prefixos de Projetos Jira.md"),
            "| `ATL` | Agile |\n",
        )
        .unwrap();

        let p1 = PrefixosJira::carregar_com_relogio(cofre, 1_000);
        assert!(p1.contem("ATL"));
        assert!(!p1.contem("DEVAT"));

        fs::write(
            cofre.join("Prefixos de Projetos Jira.md"),
            "| `ATL` | Agile |\n| `DEVAT` | Dev |\n",
        )
        .unwrap();

        // Ainda dentro da janela de 60 s: usa cache.
        let p2 = PrefixosJira::carregar_com_relogio(cofre, 60_999);
        assert!(!p2.contem("DEVAT"));

        // Atingiu 60_000 ms: recarrega do disco.
        let p3 = PrefixosJira::carregar_com_relogio(cofre, 61_000);
        assert!(p3.contem("DEVAT"));
    }
}
