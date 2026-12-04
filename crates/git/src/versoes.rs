//! Histórico de commits paginado, arquivos do commit e Histórico de versão por arquivo
//! no estilo OneDrive (`git log --follow` + tamanho via `git cat-file` + restauração preservando
//! BOM/CRLF + salvar cópia ao lado do arquivo) — AIE-231 (Histórias 5 e 8).

use std::fs;
use std::path::{Path, PathBuf};

use ai_ecosystem_core::pastas::gravar_atomico;
use serde::{Deserialize, Serialize};

use crate::cadastro::{resolver_raiz_e_subpasta, RepositorioCadastrado};
use crate::erros::{ErroGit, ResultadoGit};
use crate::executor::{ExecutorGit, OpcoesGit};
use crate::guardas::{eh_caminho_sensivel, validar_pathspec, validar_revisao};
use crate::repositorios::{esta_dentro, limpar_caminho_canonico};

const RS: char = '\x1e';
const US: char = '\x1f';

/// Commit retornado na paginação do histórico da interface.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CommitHistoricoUi {
    pub hash: String,
    pub hash_curto: String,
    pub assunto: String,
    pub corpo: String,
    pub autor: String,
    pub email: String,
    pub data: String,
    pub pais: Vec<String>,
    pub refs: Vec<String>,
}

/// Página de commits do histórico.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PaginaCommitsUi {
    pub commits: Vec<CommitHistoricoUi>,
    pub tem_mais: bool,
    pub skip: usize,
    pub limite: usize,
}

/// Arquivo alterado dentro de um commit.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ArquivoCommitUi {
    pub caminho: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub origem: Option<String>,
    /// M, A, D, R, C, T
    pub status: String,
    pub adicionadas: Option<u64>,
    pub removidas: Option<u64>,
    pub binario: bool,
}

/// Resultado de reverter um commit na interface.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ResultadoReverterCommit {
    pub novo_hash: String,
    pub novo_hash_curto: String,
    pub mensagem: String,
}

/// Uma versão Git de um arquivo no Histórico de versão (estilo OneDrive).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct VersaoArquivoGit {
    /// Numeração decrescente: `N.0`, `(N-1).0`, ..., `1.0`.
    pub versao: String,
    pub numero: usize,
    pub hash: String,
    pub hash_curto: String,
    pub data_iso: String,
    pub timestamp_ms: i64,
    pub tamanho: u64,
    pub autor: String,
    pub assunto: String,
    /// Caminho do arquivo naquele commit (pode diferir do atual em caso de renomeação).
    pub caminho_na_versao: String,
    pub eh_atual: bool,
}

/// Página de versões Git de um arquivo.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PaginaVersoesArquivoGit {
    pub total_versoes: usize,
    pub versoes: Vec<VersaoArquivoGit>,
    pub tem_mais: bool,
    pub ultimo_commit_ms: Option<i64>,
    pub protegido: bool,
}

/// Localiza o repositório cadastrado mais interno que contém `caminho_absoluto`.
/// Devolve o repositório e o caminho relativo (com `/`) do arquivo dentro da raiz Git.
pub async fn encontrar_repositorio_do_arquivo(
    git: &ExecutorGit,
    repositorios: &[RepositorioCadastrado],
    caminho_absoluto: &Path,
) -> Option<(RepositorioCadastrado, String)> {
    let alvo = limpar_caminho_canonico(caminho_absoluto.to_path_buf());
    let mut melhor: Option<(usize, RepositorioCadastrado, String)> = None;

    for repo in repositorios {
        let pasta_repo = limpar_caminho_canonico(PathBuf::from(&repo.pasta));
        if !esta_dentro(&alvo, &pasta_repo) {
            continue;
        }
        let Ok((raiz_git, _)) = resolver_raiz_e_subpasta(git, repo).await else {
            continue;
        };
        let raiz_limpa = limpar_caminho_canonico(raiz_git);
        let Ok(rel) = alvo.strip_prefix(&raiz_limpa) else {
            continue;
        };
        let rel_str = rel.to_string_lossy().replace('\\', "/");
        if rel_str.is_empty() {
            continue;
        }
        let profundidade = pasta_repo.components().count();
        if melhor.as_ref().is_none_or(|(p, _, _)| profundidade > *p) {
            melhor = Some((profundidade, repo.clone(), rel_str));
        }
    }

    melhor.map(|(_, r, rel)| (r, rel))
}

/// Lista commits paginados para a tela de Histórico do módulo Git.
pub async fn listar_commits_ui(
    git: &ExecutorGit,
    repo: &RepositorioCadastrado,
    skip: usize,
    limite: usize,
    busca: Option<&str>,
    autor: Option<&str>,
    caminho: Option<&str>,
) -> ResultadoGit<PaginaCommitsUi> {
    let (raiz, subpasta) = resolver_raiz_e_subpasta(git, repo).await?;
    let lim = limite.clamp(1, 100);
    let pedir = lim + 1;

    let fmt = "%x1e%H%x1f%h%x1f%s%x1f%b%x1f%an%x1f%ae%x1f%aI%x1f%P%x1f%D";
    let mut args = vec![
        "log".to_string(),
        format!("--format={fmt}"),
        format!("--skip={skip}"),
        format!("-n{pedir}"),
    ];

    if let Some(q) = busca.map(str::trim).filter(|s| !s.is_empty()) {
        args.push("--regexp-ignore-case".to_string());
        args.push(format!("--grep={q}"));
    }
    if let Some(a) = autor.map(str::trim).filter(|s| !s.is_empty()) {
        args.push("--regexp-ignore-case".to_string());
        args.push(format!("--author={a}"));
    }

    if let Some(c) = caminho.map(str::trim).filter(|s| !s.is_empty()) {
        validar_pathspec(&[c.to_string()])?;
        args.push("--".to_string());
        args.push(c.to_string());
    } else if let Some(ref sub) = subpasta {
        args.push("--".to_string());
        args.push(sub.clone());
    }

    let saida = match git.executar_owned(&raiz, &args, OpcoesGit::default()).await {
        Ok(s) => s.stdout,
        Err(e)
            if e.to_string().contains("does not have any commits yet")
                || e.to_string().contains("your current branch") =>
        {
            return Ok(PaginaCommitsUi {
                commits: Vec::new(),
                tem_mais: false,
                skip,
                limite: lim,
            });
        }
        Err(e) => return Err(e),
    };

    let mut commits = Vec::new();
    for bloco in saida.split(RS) {
        let limpo = bloco.trim_start_matches(['\r', '\n']);
        if limpo.is_empty() {
            continue;
        }
        let partes: Vec<&str> = limpo.split(US).collect();
        if partes.len() < 9 {
            continue;
        }
        let pais: Vec<String> = partes[7]
            .split_whitespace()
            .filter(|s| !s.is_empty())
            .map(str::to_string)
            .collect();
        let refs: Vec<String> = partes[8]
            .trim()
            .split(',')
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(str::to_string)
            .collect();
        commits.push(CommitHistoricoUi {
            hash: partes[0].to_string(),
            hash_curto: partes[1].to_string(),
            assunto: partes[2].to_string(),
            corpo: partes[3].trim().to_string(),
            autor: partes[4].to_string(),
            email: partes[5].to_string(),
            data: partes[6].to_string(),
            pais,
            refs,
        });
    }

    let tem_mais = commits.len() > lim;
    if tem_mais {
        commits.truncate(lim);
    }

    Ok(PaginaCommitsUi {
        commits,
        tem_mais,
        skip,
        limite: lim,
    })
}

/// Lista os arquivos alterados de um commit específico (com adições, remoções e status).
pub async fn arquivos_do_commit_ui(
    git: &ExecutorGit,
    repo: &RepositorioCadastrado,
    hash: &str,
) -> ResultadoGit<Vec<ArquivoCommitUi>> {
    let hash_ok = validar_revisao(hash)?;
    let (raiz, _) = resolver_raiz_e_subpasta(git, repo).await?;

    let status_out = git
        .executar(
            &raiz,
            &[
                "diff-tree",
                "--no-commit-id",
                "--name-status",
                "-r",
                "--root",
                "-m",
                "--first-parent",
                &hash_ok,
            ],
        )
        .await?;

    let numstat_out = git
        .executar(
            &raiz,
            &[
                "diff-tree",
                "--no-commit-id",
                "--numstat",
                "-r",
                "--root",
                "-m",
                "--first-parent",
                &hash_ok,
            ],
        )
        .await
        .unwrap_or_default();

    let mut stats_por_caminho = std::collections::HashMap::new();
    for linha in numstat_out.lines() {
        let partes: Vec<&str> = linha.split('\t').collect();
        if partes.len() >= 3 {
            let binario = partes[0] == "-" || partes[1] == "-";
            let add = partes[0].parse::<u64>().ok();
            let del = partes[1].parse::<u64>().ok();
            let caminho = partes[partes.len() - 1].to_string();
            stats_por_caminho.insert(caminho, (add, del, binario));
        }
    }

    let mut arquivos = Vec::new();
    for linha in status_out.lines() {
        if linha.trim().is_empty() {
            continue;
        }
        let partes: Vec<&str> = linha.split('\t').collect();
        if partes.len() < 2 {
            continue;
        }
        let codigo = partes[0].chars().next().unwrap_or('M').to_string();
        let (origem, caminho) = if (codigo == "R" || codigo == "C") && partes.len() >= 3 {
            (Some(partes[1].to_string()), partes[2].to_string())
        } else {
            (None, partes[1].to_string())
        };
        let (adicionadas, removidas, binario) = stats_por_caminho
            .get(&caminho)
            .copied()
            .unwrap_or((None, None, false));
        arquivos.push(ArquivoCommitUi {
            caminho,
            origem,
            status: codigo,
            adicionadas,
            removidas,
            binario,
        });
    }

    Ok(arquivos)
}

/// Reverte um commit criando um novo commit (sem apagar o histórico).
pub async fn reverter_commit_ui(
    git: &ExecutorGit,
    repo: &RepositorioCadastrado,
    hash: &str,
) -> ResultadoGit<ResultadoReverterCommit> {
    let hash_ok = validar_revisao(hash)?;
    let (raiz, _) = resolver_raiz_e_subpasta(git, repo).await?;
    git.executar(&raiz, &["revert", "--no-edit", &hash_ok])
        .await?;
    let novo_hash = git
        .executar(&raiz, &["rev-parse", "HEAD"])
        .await?
        .trim()
        .to_string();
    let novo_hash_curto = novo_hash.get(..7).unwrap_or(&novo_hash).to_string();
    let assunto = git
        .executar(&raiz, &["log", "-1", "--format=%s", "HEAD"])
        .await
        .unwrap_or_default()
        .trim()
        .to_string();
    Ok(ResultadoReverterCommit {
        novo_hash,
        novo_hash_curto,
        mensagem: assunto,
    })
}

/// Lista versões Git de um arquivo com `git log --follow`, numeradas decrescentemente
/// (`N.0` até `1.0`) e com tamanho obtido em lote via `git cat-file --batch-check`.
pub async fn listar_versoes_arquivo_git(
    git: &ExecutorGit,
    raiz_git: &Path,
    caminho_relativo: &str,
    skip: usize,
    limite: usize,
) -> ResultadoGit<PaginaVersoesArquivoGit> {
    validar_pathspec(&[caminho_relativo.to_string()])?;
    let lim = limite.clamp(1, 200);
    let protegido = eh_caminho_sensivel(caminho_relativo);

    // Uma única chamada de `git log --follow` coleta todos os commits e o caminho exato em cada um.
    // Mesmo com 200+ commits isso leva poucos milissegundos e dá o total exato para numerar N.0..1.0.
    let fmt = "%x1e%H%x1f%h%x1f%aI%x1f%at%x1f%an%x1f%s%x1f";
    let args = vec![
        "log".to_string(),
        "--follow".to_string(),
        format!("--format={fmt}"),
        "--name-only".to_string(),
        "--".to_string(),
        caminho_relativo.to_string(),
    ];

    let saida = match git
        .executar_owned(raiz_git, &args, OpcoesGit::default())
        .await
    {
        Ok(s) => s.stdout,
        Err(e) if e.to_string().contains("does not have any commits yet") => {
            return Ok(PaginaVersoesArquivoGit {
                total_versoes: 0,
                versoes: Vec::new(),
                tem_mais: false,
                ultimo_commit_ms: None,
                protegido,
            });
        }
        Err(e) => return Err(e),
    };

    struct EntradaLog {
        hash: String,
        hash_curto: String,
        data_iso: String,
        timestamp_ms: i64,
        autor: String,
        assunto: String,
        caminho: String,
    }

    let mut todas: Vec<EntradaLog> = Vec::new();
    for bloco in saida.split(RS) {
        let limpo = bloco.trim_start_matches(['\r', '\n']);
        if limpo.is_empty() {
            continue;
        }
        let partes: Vec<&str> = limpo.split(US).collect();
        if partes.len() < 7 {
            continue;
        }
        let ts_seg = partes[3].trim().parse::<i64>().unwrap_or(0);
        let caminho_commit = partes[6]
            .lines()
            .map(str::trim)
            .find(|l| !l.is_empty())
            .unwrap_or(caminho_relativo)
            .to_string();
        todas.push(EntradaLog {
            hash: partes[0].to_string(),
            hash_curto: partes[1].to_string(),
            data_iso: partes[2].to_string(),
            timestamp_ms: ts_seg.saturating_mul(1000),
            autor: partes[4].to_string(),
            assunto: partes[5].to_string(),
            caminho: caminho_commit,
        });
    }

    let total_versoes = todas.len();
    let ultimo_commit_ms = todas.first().map(|e| e.timestamp_ms);

    if skip >= total_versoes {
        return Ok(PaginaVersoesArquivoGit {
            total_versoes,
            versoes: Vec::new(),
            tem_mais: false,
            ultimo_commit_ms,
            protegido,
        });
    }

    let fim = (skip + lim).min(total_versoes);
    let fatia = &todas[skip..fim];
    let tem_mais = fim < total_versoes;

    // Consulta o tamanho de todos os blobs da página numa única chamada `git cat-file --batch-check`.
    let mut stdin_batch = String::new();
    for item in fatia {
        stdin_batch.push_str(&item.hash);
        stdin_batch.push(':');
        stdin_batch.push_str(&item.caminho);
        stdin_batch.push('\n');
    }

    let tamanhos_out = git
        .executar_com_opcoes(
            raiz_git,
            &["cat-file", "--batch-check=%(objectsize)"],
            OpcoesGit {
                entrada_stdin: Some(stdin_batch),
                ..Default::default()
            },
        )
        .await
        .map(|s| s.stdout)
        .unwrap_or_default();

    let tamanhos: Vec<u64> = tamanhos_out
        .lines()
        .map(|l| l.trim().parse::<u64>().unwrap_or(0))
        .collect();

    let mut versoes = Vec::with_capacity(fatia.len());
    for (idx_local, item) in fatia.iter().enumerate() {
        let idx_global = skip + idx_local;
        let numero = total_versoes - idx_global;
        let tamanho = tamanhos.get(idx_local).copied().unwrap_or(0);
        versoes.push(VersaoArquivoGit {
            versao: format!("{numero}.0"),
            numero,
            hash: item.hash.clone(),
            hash_curto: item.hash_curto.clone(),
            data_iso: item.data_iso.clone(),
            timestamp_ms: item.timestamp_ms,
            tamanho,
            autor: item.autor.clone(),
            assunto: item.assunto.clone(),
            caminho_na_versao: item.caminho.clone(),
            eh_atual: idx_global == 0,
        });
    }

    Ok(PaginaVersoesArquivoGit {
        total_versoes,
        versoes,
        tem_mais,
        ultimo_commit_ms,
        protegido,
    })
}

/// Lê o conteúdo de uma versão Git específica (`git show <hash>:<caminho>`).
pub async fn ler_versao_arquivo_git(
    git: &ExecutorGit,
    raiz_git: &Path,
    hash: &str,
    caminho_na_versao: &str,
) -> ResultadoGit<String> {
    let hash_ok = validar_revisao(hash)?;
    validar_pathspec(&[caminho_na_versao.to_string()])?;
    let spec = format!("{hash_ok}:{caminho_na_versao}");
    git.executar(raiz_git, &["show", &spec]).await
}

/// Detecta se os bytes originais possuem UTF-8 BOM e se usam CRLF (`\r\n`).
pub fn detectar_bom_e_crlf(bytes: &[u8]) -> (bool, bool) {
    let tem_bom = bytes.starts_with(&[0xEF, 0xBB, 0xBF]);
    let corpo = if tem_bom { &bytes[3..] } else { bytes };
    let tem_crlf = corpo.windows(2).any(|w| w == b"\r\n");
    (tem_bom, tem_crlf)
}

/// Aplica preservação de BOM e CRLF/LF (ADR 0011) ao conteúdo a ser gravado.
pub fn aplicar_bom_e_fim_de_linha(conteudo: &str, tem_bom: bool, usar_crlf: bool) -> Vec<u8> {
    let sem_bom = conteudo.strip_prefix('\u{FEFF}').unwrap_or(conteudo);
    let normalizado_lf = sem_bom.replace("\r\n", "\n");
    let final_texto = if usar_crlf {
        normalizado_lf.replace('\n', "\r\n")
    } else {
        normalizado_lf
    };
    let mut saida = Vec::with_capacity(final_texto.len() + if tem_bom { 3 } else { 0 });
    if tem_bom {
        saida.extend_from_slice(&[0xEF, 0xBB, 0xBF]);
    }
    saida.extend_from_slice(final_texto.as_bytes());
    saida
}

/// Restaura um arquivo em disco para `conteudo_versao`, preservando BOM e CRLF originais
/// (ADR 0011) e gravando de forma atômica como alteração nova — sem commit automático.
pub fn restaurar_arquivo_preservando_formato(
    caminho_absoluto: &Path,
    conteudo_versao: &str,
) -> ResultadoGit<()> {
    let (tem_bom, usar_crlf) = match fs::read(caminho_absoluto) {
        Ok(bytes) => detectar_bom_e_crlf(&bytes),
        Err(_) => (false, false),
    };
    let bytes_finais = aplicar_bom_e_fim_de_linha(conteudo_versao, tem_bom, usar_crlf);
    gravar_atomico(caminho_absoluto, &bytes_finais).map_err(|e| {
        ErroGit::git_falhou(format!("Não foi possível gravar o arquivo restaurado: {e}"))
    })
}

/// Monta o caminho da cópia `<nome> (versão N.0).<ext>` ao lado do arquivo original
/// (ou `<nome> (versão N.0)` se não houver extensão). Se já existir, acrescenta sufixo numérico.
pub fn caminho_copia_versao(caminho_original: &Path, rotulo_versao: &str) -> PathBuf {
    let pasta = caminho_original.parent().unwrap_or_else(|| Path::new("."));
    let stem = caminho_original
        .file_stem()
        .map(|s| s.to_string_lossy().into_owned())
        .unwrap_or_else(|| "arquivo".to_string());
    let ext = caminho_original
        .extension()
        .map(|e| format!(".{}", e.to_string_lossy()))
        .unwrap_or_default();

    let candidato = pasta.join(format!("{stem} (versão {rotulo_versao}){ext}"));
    if !candidato.exists() {
        return candidato;
    }
    for n in 2..=999 {
        let alt = pasta.join(format!("{stem} (versão {rotulo_versao} - {n}){ext}"));
        if !alt.exists() {
            return alt;
        }
    }
    candidato
}

/// Salva uma cópia de uma versão ao lado do arquivo original, preservando BOM/CRLF se aplicável.
pub fn salvar_copia_versao_arquivo(
    caminho_original: &Path,
    rotulo_versao: &str,
    conteudo_versao: &str,
) -> ResultadoGit<PathBuf> {
    let destino = caminho_copia_versao(caminho_original, rotulo_versao);
    let (tem_bom, usar_crlf) = match fs::read(caminho_original) {
        Ok(bytes) => detectar_bom_e_crlf(&bytes),
        Err(_) => (false, false),
    };
    let bytes_finais = aplicar_bom_e_fim_de_linha(conteudo_versao, tem_bom, usar_crlf);
    gravar_atomico(&destino, &bytes_finais)
        .map_err(|e| ErroGit::git_falhou(format!("Não foi possível salvar a cópia: {e}")))?;
    Ok(destino)
}
