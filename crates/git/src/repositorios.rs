//! Resolução de repositórios (nome de projeto `#dev/projeto` no cofre ou caminho absoluto),
//! análise de URLs remotas (GitHub/Bitbucket) e leitura de remotos.

use std::fs;
use std::path::{Path, PathBuf};
use std::sync::OnceLock;

use regex::Regex;
use serde::{Deserialize, Serialize};
use url::Url;

use crate::aliases::normalizar_chave;
use crate::credencial::mascarar_credenciais;
use crate::erros::{ErroGit, ResultadoGit};
use crate::executor::ExecutorGit;

/// Provedor de hospedagem reconhecido.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum IdProvedor {
    Github,
    Bitbucket,
}

impl IdProvedor {
    pub fn as_str(&self) -> &'static str {
        match self {
            Self::Github => "github",
            Self::Bitbucket => "bitbucket",
        }
    }

    pub fn nome_exibicao(&self) -> &'static str {
        match self {
            Self::Github => "GitHub",
            Self::Bitbucket => "Bitbucket",
        }
    }
}

/// Referência normalizada de um repositório no GitHub ou Bitbucket.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ReferenciaRemota {
    pub provedor: IdProvedor,
    pub dono: String,
    pub slug: String,
    pub repo: String,
}

/// Remoto resolvido de um repositório local.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RemotoResolvido {
    pub nome: String,
    /// URL sem credenciais.
    pub url: String,
    pub referencia: Option<ReferenciaRemota>,
}

/// Repositório local resolvido a partir de nome de projeto ou caminho absoluto.
#[derive(Debug, Clone)]
pub struct RepositorioResolvido {
    pub raiz: PathBuf,
    pub raiz_texto: String,
    pub projeto: Option<String>,
    pub remoto: Option<RemotoResolvido>,
}

/// Metadados de um projeto de desenvolvimento encontrado no cofre (`#dev/projeto`).
#[derive(Debug, Clone)]
pub struct InfoProjeto {
    pub nome: String,
    /// Pasta relativa ao cofre (separador `/`).
    pub pasta: String,
    /// Caminho absoluto do clone local, se informado na nota.
    pub caminho_clone: Option<String>,
}

fn regex_scp() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    RE.get_or_init(|| Regex::new(r"^(?:[^@\s/]+@)?([^:/\s]+):(\S+)$").expect("regex scp"))
}

fn ref_de(host: &str, caminho: &str) -> Option<ReferenciaRemota> {
    let provedor = match host.to_lowercase().as_str() {
        "github.com" | "www.github.com" => IdProvedor::Github,
        "bitbucket.org" | "www.bitbucket.org" => IdProvedor::Bitbucket,
        _ => return None,
    };
    let segmentos: Vec<&str> = caminho.split('/').filter(|s| !s.is_empty()).collect();
    if segmentos.len() != 2 {
        return None;
    }
    let dono = segmentos[0];
    let slug = segmentos[1]
        .strip_suffix(".git")
        .or_else(|| segmentos[1].strip_suffix(".GIT"))
        .unwrap_or(segmentos[1]);
    if dono.is_empty() || slug.is_empty() {
        return None;
    }
    Some(ReferenciaRemota {
        provedor,
        dono: dono.to_string(),
        slug: slug.to_string(),
        repo: format!("{dono}/{slug}"),
    })
}

/// Analisa URLs de GitHub e Bitbucket (`git@github.com:o/r.git`, `https://...`, `ssh://...`).
pub fn analisar_url_remota(url: &str) -> Option<ReferenciaRemota> {
    let texto = url.trim();
    if texto.is_empty() {
        return None;
    }
    let bytes = texto.as_bytes();
    let caminho_windows = bytes.len() >= 3
        && bytes[0].is_ascii_alphabetic()
        && bytes[1] == b':'
        && (bytes[2] == b'\\' || bytes[2] == b'/');
    if !caminho_windows && !texto.contains("://") {
        if let Some(cap) = regex_scp().captures(texto) {
            let host = cap.get(1)?.as_str();
            let caminho = cap.get(2)?.as_str();
            return ref_de(host, caminho);
        }
    }
    let parsed = Url::parse(texto).ok()?;
    let host = parsed.host_str()?;
    ref_de(host, parsed.path())
}

/// Normaliza um caminho para comparação case-insensitive (Windows).
pub fn chave_caminho(caminho: &Path) -> String {
    let s = caminho.to_string_lossy().replace('\\', "/");
    let sem_prefixo = s.strip_prefix("//?/").unwrap_or(&s);
    sem_prefixo.trim_end_matches('/').to_lowercase()
}

/// True se `filho` é igual a `pai` ou está dentro dele.
pub fn esta_dentro(pai: &Path, filho: &Path) -> bool {
    let p = chave_caminho(pai);
    let f = chave_caminho(filho);
    f == p || f.starts_with(&format!("{p}/"))
}

/// Remove prefixo `\\?\` do `canonicalize` no Windows para manter caminhos legíveis.
pub fn limpar_caminho_canonico(caminho: PathBuf) -> PathBuf {
    let s = caminho.to_string_lossy();
    if let Some(sem) = s.strip_prefix(r"\\?\") {
        PathBuf::from(sem)
    } else {
        caminho
    }
}

fn regex_clone_local() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    RE.get_or_init(|| Regex::new(r"\*\*Clone local:\*\*\s*`([^`]+)`").expect("regex clone"))
}

fn extrair_frontmatter(conteudo: &str) -> Option<&str> {
    let resto = conteudo
        .strip_prefix("---\r\n")
        .or_else(|| conteudo.strip_prefix("---\n"))?;
    let fim = resto.find("\n---").or_else(|| resto.find("\r\n---"))?;
    Some(&resto[..fim])
}

fn nota_tem_tag_dev_projeto(conteudo: &str) -> bool {
    let lower = conteudo.to_lowercase();
    if lower.contains("#dev/projeto") {
        return true;
    }
    if let Some(fm) = extrair_frontmatter(conteudo) {
        for linha in fm.lines() {
            let l = linha
                .trim()
                .trim_start_matches('-')
                .trim()
                .trim_matches(['"', '\'']);
            if l.eq_ignore_ascii_case("dev/projeto") || l.eq_ignore_ascii_case("#dev/projeto") {
                return true;
            }
        }
    }
    false
}

fn extrair_clone_local(conteudo: &str) -> Option<String> {
    if let Some(cap) = regex_clone_local().captures(conteudo) {
        let v = cap.get(1)?.as_str().trim();
        if !v.is_empty() {
            return Some(v.to_string());
        }
    }
    if let Some(fm) = extrair_frontmatter(conteudo) {
        for linha in fm.lines() {
            if let Some(resto) = linha.trim().strip_prefix("clone_local:") {
                let v = resto.trim().trim_matches(['"', '\'']);
                if !v.is_empty() {
                    return Some(v.to_string());
                }
            }
        }
    }
    None
}

const SUBPASTAS_NAO_PROJETO: &[&str] = &[
    "branches",
    "eventos",
    "logs",
    "changelogs",
    "arquivo",
    "legado",
    "anexos",
    "docs",
];

/// Varre o cofre atrás de notas com tag `dev/projeto` e extrai o caminho de `Clone local`.
pub fn listar_projetos_cofre(pasta_cofre: &Path) -> Vec<InfoProjeto> {
    let mut saida = Vec::new();
    let projetos_dir = pasta_cofre.join("Projetos");
    let raiz_busca = if projetos_dir.is_dir() {
        projetos_dir
    } else if pasta_cofre.is_dir() {
        pasta_cofre.to_path_buf()
    } else {
        return saida;
    };
    varrer_projetos(pasta_cofre, &raiz_busca, 0, &mut saida);
    saida.sort_by_key(|a| a.nome.to_lowercase());
    saida
}

fn varrer_projetos(cofre: &Path, atual: &Path, prof: usize, saida: &mut Vec<InfoProjeto>) {
    if prof > 4 {
        return;
    }
    let Ok(entradas) = fs::read_dir(atual) else {
        return;
    };
    for entrada in entradas.flatten() {
        let caminho = entrada.path();
        let nome_arq = entrada.file_name().to_string_lossy().to_string();
        if nome_arq.starts_with('.') {
            continue;
        }
        if caminho.is_dir() {
            if SUBPASTAS_NAO_PROJETO.contains(&nome_arq.to_lowercase().as_str()) {
                continue;
            }
            varrer_projetos(cofre, &caminho, prof + 1, saida);
            continue;
        }
        if caminho.extension().and_then(|e| e.to_str()) != Some("md") {
            continue;
        }
        let Ok(conteudo) = fs::read_to_string(&caminho) else {
            continue;
        };
        if !nota_tem_tag_dev_projeto(&conteudo) {
            continue;
        }
        let base = caminho
            .file_stem()
            .and_then(|s| s.to_str())
            .unwrap_or("")
            .trim()
            .to_string();
        let pasta_pai = caminho.parent().unwrap_or(cofre);
        let nome_pai = pasta_pai
            .file_name()
            .and_then(|s| s.to_str())
            .unwrap_or("")
            .to_lowercase();
        let clone = extrair_clone_local(&conteudo);
        let eh_candidata =
            base.to_lowercase() == nome_pai || clone.is_some() || nome_pai == "projetos";
        if !eh_candidata {
            continue;
        }
        let pasta_rel = pasta_pai
            .strip_prefix(cofre)
            .unwrap_or(Path::new(""))
            .to_string_lossy()
            .replace('\\', "/");
        saida.push(InfoProjeto {
            nome: base,
            pasta: pasta_rel,
            caminho_clone: clone,
        });
    }
}

/// Casa um nome informado pelo agente com a lista de projetos (aceita `[[...]]`, sem acento,
/// sem maiúsculas, ou prefixo único).
pub fn casar_projeto<'a>(
    projetos: &'a [InfoProjeto],
    entrada: &str,
) -> (Option<&'a InfoProjeto>, Vec<String>) {
    let limpo = entrada
        .trim()
        .strip_prefix("[[")
        .and_then(|s| s.strip_suffix("]]"))
        .unwrap_or(entrada.trim())
        .trim();
    let alvo = normalizar_chave(limpo);
    if alvo.is_empty() {
        return (None, Vec::new());
    }
    if let Some(p) = projetos.iter().find(|p| normalizar_chave(&p.nome) == alvo) {
        return (Some(p), Vec::new());
    }
    let prefixos: Vec<&InfoProjeto> = projetos
        .iter()
        .filter(|p| normalizar_chave(&p.nome).starts_with(&alvo))
        .collect();
    if prefixos.len() == 1 {
        return (Some(prefixos[0]), Vec::new());
    }
    let sugestoes: Vec<String> = projetos
        .iter()
        .filter(|p| {
            let n = normalizar_chave(&p.nome);
            n.contains(&alvo) || alvo.contains(&n)
        })
        .map(|p| p.nome.clone())
        .take(5)
        .collect();
    (None, sugestoes)
}

fn parece_caminho(entrada: &str) -> bool {
    let p = Path::new(entrada);
    p.is_absolute()
        || entrada.contains('/')
        || entrada.contains('\\')
        || (entrada.len() >= 2
            && entrada.as_bytes()[0].is_ascii_alphabetic()
            && entrada.as_bytes()[1] == b':')
}

/// Lê o remoto principal (`origin`, ou o primeiro configurado) de um repositório.
pub async fn ler_remoto(git: &ExecutorGit, raiz: &Path) -> Option<RemotoResolvido> {
    let saida = git.executar(raiz, &["remote"]).await.ok()?;
    let remotos: Vec<&str> = saida
        .lines()
        .map(str::trim)
        .filter(|l| !l.is_empty())
        .collect();
    let nome = if remotos.contains(&"origin") {
        "origin"
    } else {
        *remotos.first()?
    };
    let url_bruta = git
        .executar(raiz, &["remote", "get-url", nome])
        .await
        .ok()?
        .trim()
        .to_string();
    let url = mascarar_credenciais(&url_bruta);
    let referencia = analisar_url_remota(&url_bruta);
    Some(RemotoResolvido {
        nome: nome.to_string(),
        url,
        referencia,
    })
}

/// Contexto para resolução de repositórios.
pub struct OpcoesResolucao<'a> {
    pub pasta_cofre: &'a Path,
    pub pastas_permitidas: &'a [PathBuf],
    pub permitir_qualquer_pasta: bool,
    pub somente_leitura: bool,
}

/// Resolve `entrada` (nome de projeto ou caminho absoluto) em um [`RepositorioResolvido`].
pub async fn resolver_repositorio(
    git: &ExecutorGit,
    entrada: &str,
    opcoes: &OpcoesResolucao<'_>,
) -> ResultadoGit<RepositorioResolvido> {
    let texto = entrada.trim();
    if texto.is_empty() {
        return Err(ErroGit::argumento(
            "Informe o projeto ou o caminho do repositório.",
        ));
    }

    let projetos = listar_projetos_cofre(opcoes.pasta_cofre);
    let eh_wikilink = texto.starts_with("[[") && texto.ends_with("]]");

    let (candidato, nome_projeto) = if !eh_wikilink && parece_caminho(texto) {
        let p = Path::new(texto);
        if !p.is_absolute() {
            return Err(ErroGit::repo(format!(
                "O caminho tem de ser absoluto: {texto}"
            )));
        }
        if texto.split(['/', '\\']).any(|seg| seg == "..") {
            return Err(ErroGit::repo(format!(
                "O caminho não pode conter \"..\": {texto}"
            )));
        }
        (p.to_path_buf(), None)
    } else {
        let (achado, sugestoes) = casar_projeto(&projetos, texto);
        let Some(proj) = achado else {
            let sug = if sugestoes.is_empty() {
                String::new()
            } else {
                format!(" Você quis dizer: {}?", sugestoes.join(", "))
            };
            return Err(ErroGit::repo(format!(
                "Projeto não encontrado: {texto}.{sug}"
            )));
        };
        let Some(clone) = proj.caminho_clone.as_deref() else {
            return Err(ErroGit::repo(format!(
                "O projeto {} não tem clone local na nota.",
                proj.nome
            )));
        };
        (PathBuf::from(clone), Some(proj.nome.clone()))
    };

    let real_candidato = fs::canonicalize(&candidato)
        .map(limpar_caminho_canonico)
        .map_err(|_| ErroGit::repo(format!("O caminho não existe: {}", candidato.display())))?;

    let mut raizes_permitidas: Vec<(PathBuf, Option<String>)> = Vec::new();
    for proj in &projetos {
        if let Some(ref c) = proj.caminho_clone {
            if let Ok(r) = fs::canonicalize(c).map(limpar_caminho_canonico) {
                raizes_permitidas.push((r, Some(proj.nome.clone())));
            }
        }
    }
    if let Ok(r) = fs::canonicalize(opcoes.pasta_cofre).map(limpar_caminho_canonico) {
        raizes_permitidas.push((r, None));
    }
    for pasta in opcoes.pastas_permitidas {
        if let Ok(r) = fs::canonicalize(pasta).map(limpar_caminho_canonico) {
            raizes_permitidas.push((r, None));
        }
    }

    let qualquer = opcoes.permitir_qualquer_pasta || opcoes.somente_leitura;
    if !qualquer
        && !raizes_permitidas
            .iter()
            .any(|(r, _)| esta_dentro(r, &real_candidato))
    {
        return Err(ErroGit::repo(format!(
            "O caminho está fora dos projetos e das pastas permitidas: {}",
            candidato.display()
        )));
    }

    let topo = git
        .executar(&real_candidato, &["rev-parse", "--show-toplevel"])
        .await
        .map_err(|e| match e {
            ErroGit::GitAusente(_) => e,
            _ => ErroGit::repo(format!("Não é um repositório git: {}", candidato.display())),
        })?
        .trim()
        .to_string();

    if topo.is_empty() {
        return Err(ErroGit::repo(format!(
            "Não é um repositório git: {}",
            candidato.display()
        )));
    }

    let raiz = fs::canonicalize(&topo)
        .map(limpar_caminho_canonico)
        .map_err(|_| ErroGit::repo(format!("Repositório inacessível: {topo}")))?;

    let donos: Vec<&(PathBuf, Option<String>)> = raizes_permitidas
        .iter()
        .filter(|(r, _)| esta_dentro(r, &raiz))
        .collect();
    if !qualquer && donos.is_empty() {
        return Err(ErroGit::repo(format!(
            "A raiz do repositório está fora das pastas permitidas: {}",
            raiz.display()
        )));
    }

    let projeto = nome_projeto.or_else(|| donos.iter().find_map(|(_, p)| p.clone()));
    let remoto = ler_remoto(git, &raiz).await;
    let raiz_texto = raiz.to_string_lossy().to_string();

    Ok(RepositorioResolvido {
        raiz,
        raiz_texto,
        projeto,
        remoto,
    })
}

#[cfg(test)]
mod testes {
    use super::*;

    #[test]
    fn analisa_urls_github_e_bitbucket() {
        let gh = analisar_url_remota("git@github.com:org/app.git").unwrap();
        assert_eq!(gh.provedor, IdProvedor::Github);
        assert_eq!(gh.dono, "org");
        assert_eq!(gh.slug, "app");

        let bb = analisar_url_remota("https://user@bitbucket.org/ws/proj.git").unwrap();
        assert_eq!(bb.provedor, IdProvedor::Bitbucket);
        assert_eq!(bb.dono, "ws");
        assert_eq!(bb.slug, "proj");

        assert!(analisar_url_remota("file:///C:/repos/bare.git").is_none());
    }
}
