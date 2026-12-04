//! Diff estruturado, operações por trecho (hunk), marcas e blame para o editor (AIE-231 e AIE-232).

use std::fs;
use std::path::Path;

use chrono::{DateTime, Local, Utc};
use serde::{Deserialize, Serialize};

use crate::cadastro::{resolver_raiz_e_subpasta, RepositorioCadastrado};
use crate::erros::{ErroGit, ResultadoGit};
use crate::executor::{ExecutorGit, OpcoesGit};
use crate::guardas::{eh_caminho_sensivel, validar_pathspec, validar_revisao};
use crate::local::leitura::{git_blame, OpcoesBlame};

const MAX_BYTES_TEXTO_UI: usize = 2 * 1024 * 1024;

/// Tipo de uma linha dentro de um trecho (hunk) de diff.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TipoLinhaDiff {
    Contexto,
    Adicionada,
    Removida,
    Info,
}

/// Linha individual de um trecho de diff.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct LinhaDiff {
    pub tipo: TipoLinhaDiff,
    /// Conteúdo da linha sem o prefixo (`+`, `-`, ` `), preservando texto.
    pub texto: String,
    pub linha_antiga: Option<usize>,
    pub linha_nova: Option<usize>,
}

/// Um trecho (hunk) extraído de um diff unificado.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TrechoDiff {
    pub indice: usize,
    pub cabecalho: String,
    pub inicio_antigo: usize,
    pub qtd_antigo: usize,
    pub inicio_novo: usize,
    pub qtd_novo: usize,
    pub linhas: Vec<LinhaDiff>,
    /// Patch completo pronto para `git apply` (cabeçalho do arquivo + este hunk).
    pub patch: String,
}

/// Alvo do diff lado a lado na interface.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ModoDiffUi {
    Worktree,
    Staged,
    EntreCommits,
}

/// Dados completos para renderizar o diff lado a lado e unificado na interface.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DiffCompletoUi {
    pub caminho: String,
    pub modo: ModoDiffUi,
    pub rotulo_antes: String,
    pub rotulo_depois: String,
    pub texto_antes: String,
    pub texto_depois: String,
    pub trechos: Vec<TrechoDiff>,
    pub eh_binario: bool,
    pub eh_novo: bool,
    pub eh_apagado: bool,
    pub protegido: bool,
    pub truncado: bool,
    pub sem_diferencas: bool,
}

/// Ação aplicada a um único trecho (hunk).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AcaoTrecho {
    Preparar,
    Despreparar,
    Desfazer,
}

/// Tipo de marca exibida na margem esquerda do editor CodeMirror.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TipoMarcaLinha {
    Adicionada,
    Alterada,
    Removida,
}

/// Marca de uma linha no editor, ligada ao índice do trecho correspondente.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MarcaLinhaEditor {
    pub linha: usize,
    pub tipo: TipoMarcaLinha,
    pub indice_trecho: usize,
}

/// Resultado de marcas e hunks para um arquivo aberto no editor.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MarcasArquivoEditor {
    pub caminho: String,
    pub marcas: Vec<MarcaLinhaEditor>,
    pub trechos: Vec<TrechoDiff>,
}

/// Linha de blame enriquecida para a margem compacta e popover do editor (v2).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct LinhaBlameEditor {
    pub linha: usize,
    pub hash: String,
    pub hash_curto: String,
    pub autor: String,
    pub iniciais: String,
    pub data_iso: String,
    pub data_curta: String,
    pub idade_dias: i64,
    pub resumo: String,
    pub nao_commitada: bool,
}

/// Resultado do blame de um arquivo para o editor.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BlameArquivoEditor {
    pub caminho: String,
    pub linhas: Vec<LinhaBlameEditor>,
    pub truncado: bool,
}

/// Analisa cabeçalho `@@ -a,b +c,d @@` de um hunk.
fn analisar_cabecalho_hunk(cabecalho: &str) -> Option<(usize, usize, usize, usize)> {
    let resto = cabecalho.strip_prefix("@@ ")?;
    let fim = resto.find(" @@")?;
    let intervalos = &resto[..fim];
    let mut partes = intervalos.split_whitespace();
    let antigo = partes.next()?.strip_prefix('-')?;
    let novo = partes.next()?.strip_prefix('+')?;

    let (ini_a, qtd_a) = match antigo.split_once(',') {
        Some((i, q)) => (i.parse().ok()?, q.parse().ok()?),
        None => (antigo.parse().ok()?, 1),
    };
    let (ini_n, qtd_n) = match novo.split_once(',') {
        Some((i, q)) => (i.parse().ok()?, q.parse().ok()?),
        None => (novo.parse().ok()?, 1),
    };
    Some((ini_a, qtd_a, ini_n, qtd_n))
}

/// Analisa um diff unificado de um único arquivo em lista de trechos (hunks),
/// preservando os cabeçalhos originais para `git apply` (inclusive `\r` em CRLF).
pub fn analisar_diff_unificado(diff_bruto: &str) -> (Vec<TrechoDiff>, bool) {
    if diff_bruto.trim().is_empty() {
        return (Vec::new(), false);
    }

    // Divide por '\n' preservando eventual '\r' no fim das linhas de conteúdo.
    let mut linhas_brutas: Vec<&str> = diff_bruto.split('\n').collect();
    if matches!(linhas_brutas.last(), Some(&"")) {
        linhas_brutas.pop();
    }

    let mut cabecalho_arquivo: Vec<&str> = Vec::new();
    let mut eh_binario = false;
    let mut pos = 0;

    while pos < linhas_brutas.len() {
        let l = linhas_brutas[pos];
        let l_limpa = l.trim_end_matches('\r');
        if l_limpa.starts_with("@@ ") {
            break;
        }
        if l_limpa.starts_with("Binary files ") || l_limpa == "GIT binary patch" {
            eh_binario = true;
        }
        cabecalho_arquivo.push(l);
        pos += 1;
    }

    if eh_binario {
        return (Vec::new(), true);
    }

    let mut trechos = Vec::new();
    let mut indice = 0usize;

    while pos < linhas_brutas.len() {
        let cab_bruto = linhas_brutas[pos];
        let cab_limpo = cab_bruto.trim_end_matches('\r');
        let Some((ini_a, qtd_a, ini_n, qtd_n)) = analisar_cabecalho_hunk(cab_limpo) else {
            pos += 1;
            continue;
        };
        pos += 1;

        let mut linhas_hunk_brutas: Vec<&str> = vec![cab_bruto];
        let mut linhas_estruturadas: Vec<LinhaDiff> = Vec::new();
        let mut cur_a = ini_a;
        let mut cur_n = ini_n;

        while pos < linhas_brutas.len() {
            let l = linhas_brutas[pos];
            let l_limpa = l.trim_end_matches('\r');
            if l_limpa.starts_with("@@ ") || l_limpa.starts_with("diff --git ") {
                break;
            }
            linhas_hunk_brutas.push(l);
            if let Some(texto) = l_limpa.strip_prefix('+') {
                linhas_estruturadas.push(LinhaDiff {
                    tipo: TipoLinhaDiff::Adicionada,
                    texto: texto.to_string(),
                    linha_antiga: None,
                    linha_nova: Some(cur_n),
                });
                cur_n += 1;
            } else if let Some(texto) = l_limpa.strip_prefix('-') {
                linhas_estruturadas.push(LinhaDiff {
                    tipo: TipoLinhaDiff::Removida,
                    texto: texto.to_string(),
                    linha_antiga: Some(cur_a),
                    linha_nova: None,
                });
                cur_a += 1;
            } else if let Some(texto) = l_limpa.strip_prefix(' ') {
                linhas_estruturadas.push(LinhaDiff {
                    tipo: TipoLinhaDiff::Contexto,
                    texto: texto.to_string(),
                    linha_antiga: Some(cur_a),
                    linha_nova: Some(cur_n),
                });
                cur_a += 1;
                cur_n += 1;
            } else if l_limpa.starts_with('\\') {
                linhas_estruturadas.push(LinhaDiff {
                    tipo: TipoLinhaDiff::Info,
                    texto: l_limpa.to_string(),
                    linha_antiga: None,
                    linha_nova: None,
                });
            }
            pos += 1;
        }

        let mut patch = String::new();
        for c in &cabecalho_arquivo {
            patch.push_str(c);
            patch.push('\n');
        }
        for h in &linhas_hunk_brutas {
            patch.push_str(h);
            patch.push('\n');
        }

        trechos.push(TrechoDiff {
            indice,
            cabecalho: cab_limpo.to_string(),
            inicio_antigo: ini_a,
            qtd_antigo: qtd_a,
            inicio_novo: ini_n,
            qtd_novo: qtd_n,
            linhas: linhas_estruturadas,
            patch,
        });
        indice += 1;
    }

    (trechos, false)
}

/// Aplica um único trecho (hunk) ao stage (`Preparar`), remove do stage (`Despreparar`) ou reverte
/// na cópia de trabalho (`Desfazer`), sem afetar os demais trechos do arquivo.
pub async fn aplicar_trecho(
    git: &ExecutorGit,
    repo: &RepositorioCadastrado,
    patch: &str,
    acao: AcaoTrecho,
) -> ResultadoGit<()> {
    if patch.trim().is_empty() {
        return Err(ErroGit::argumento("O patch do trecho está vazio."));
    }
    let (raiz, _) = resolver_raiz_e_subpasta(git, repo).await?;
    let args: Vec<&str> = match acao {
        AcaoTrecho::Preparar => vec![
            "apply",
            "--cached",
            "--unidiff-zero",
            "--whitespace=nowarn",
            "-",
        ],
        AcaoTrecho::Despreparar => vec![
            "apply",
            "--cached",
            "-R",
            "--unidiff-zero",
            "--whitespace=nowarn",
            "-",
        ],
        AcaoTrecho::Desfazer => vec!["apply", "-R", "--unidiff-zero", "--whitespace=nowarn", "-"],
    };

    let opcoes = OpcoesGit {
        entrada_stdin: Some(patch.to_string()),
        ..Default::default()
    };
    git.executar_com_opcoes(&raiz, &args, opcoes).await?;
    Ok(())
}

async fn ler_objeto_git(git: &ExecutorGit, raiz: &Path, spec: &str) -> Option<(String, bool)> {
    let out = git.executar(raiz, &["show", spec]).await.ok()?;
    let bytes = out.as_bytes();
    if bytes.iter().take(8000).any(|&b| b == 0) {
        return Some((String::new(), true));
    }
    if out.len() > MAX_BYTES_TEXTO_UI {
        return Some((out[..MAX_BYTES_TEXTO_UI].to_string(), false));
    }
    Some((out, false))
}

fn ler_arquivo_worktree(raiz: &Path, caminho: &str) -> Option<(String, bool, bool)> {
    let caminho_abs = raiz.join(caminho);
    let bytes = fs::read(&caminho_abs).ok()?;
    if bytes.iter().take(8000).any(|&b| b == 0) {
        return Some((String::new(), true, false));
    }
    let truncado = bytes.len() > MAX_BYTES_TEXTO_UI;
    let fatia = if truncado {
        &bytes[..MAX_BYTES_TEXTO_UI]
    } else {
        &bytes[..]
    };
    let texto = String::from_utf8_lossy(fatia).into_owned();
    Some((texto, false, truncado))
}

/// Obtém o diff lado a lado e os trechos estruturados de um arquivo.
pub async fn diff_completo_ui(
    git: &ExecutorGit,
    repo: &RepositorioCadastrado,
    caminho: &str,
    modo: ModoDiffUi,
    base: Option<&str>,
    head: Option<&str>,
    ignorar_espacos: bool,
) -> ResultadoGit<DiffCompletoUi> {
    validar_pathspec(&[caminho.to_string()])?;
    let (raiz, _) = resolver_raiz_e_subpasta(git, repo).await?;
    let protegido = eh_caminho_sensivel(caminho);

    let mut args = vec!["diff".to_string(), "--no-color".to_string()];
    if ignorar_espacos {
        args.push("-w".to_string());
    }

    let (rotulo_antes, rotulo_depois, antes_opt, depois_opt) = match modo {
        ModoDiffUi::Worktree => {
            let antes = ler_objeto_git(git, &raiz, &format!(":0:{caminho}")).await;
            let depois = ler_arquivo_worktree(&raiz, caminho);
            (
                "Antes · índice (stage)".to_string(),
                "Agora · cópia de trabalho".to_string(),
                antes.map(|(t, b)| (t, b, false)),
                depois,
            )
        }
        ModoDiffUi::Staged => {
            args.push("--cached".to_string());
            let antes = ler_objeto_git(git, &raiz, &format!("HEAD:{caminho}")).await;
            let depois = ler_objeto_git(git, &raiz, &format!(":0:{caminho}")).await;
            (
                "Antes · HEAD".to_string(),
                "Agora · preparados (stage)".to_string(),
                antes.map(|(t, b)| (t, b, false)),
                depois.map(|(t, b)| (t, b, false)),
            )
        }
        ModoDiffUi::EntreCommits => {
            let b_ref = validar_revisao(base.unwrap_or("HEAD~1"))?;
            let h_ref = validar_revisao(head.unwrap_or("HEAD"))?;
            args.push(b_ref.clone());
            args.push(h_ref.clone());
            let antes = ler_objeto_git(git, &raiz, &format!("{b_ref}:{caminho}")).await;
            let depois = ler_objeto_git(git, &raiz, &format!("{h_ref}:{caminho}")).await;
            let b_curto = b_ref.get(..7).unwrap_or(&b_ref);
            let h_curto = h_ref.get(..7).unwrap_or(&h_ref);
            (
                format!("Antes · {b_curto}"),
                format!("Depois · {h_curto}"),
                antes.map(|(t, b)| (t, b, false)),
                depois.map(|(t, b)| (t, b, false)),
            )
        }
    };

    args.push("--".to_string());
    args.push(caminho.to_string());

    let saida_diff = git
        .executar_owned(&raiz, &args, OpcoesGit::default())
        .await
        .map(|s| s.stdout)
        .unwrap_or_default();

    let (trechos, binario_diff) = analisar_diff_unificado(&saida_diff);
    let eh_novo = antes_opt.is_none() && depois_opt.is_some();
    let eh_apagado = antes_opt.is_some() && depois_opt.is_none();

    let (texto_antes, bin_a, trunc_a) = antes_opt.unwrap_or((String::new(), false, false));
    let (texto_depois, bin_d, trunc_d) = depois_opt.unwrap_or((String::new(), false, false));

    let eh_binario = binario_diff || bin_a || bin_d;
    let truncado = trunc_a || trunc_d;
    let sem_diferencas = !eh_binario && trechos.is_empty() && texto_antes == texto_depois;

    Ok(DiffCompletoUi {
        caminho: caminho.to_string(),
        modo,
        rotulo_antes,
        rotulo_depois,
        texto_antes: if eh_binario {
            String::new()
        } else {
            texto_antes
        },
        texto_depois: if eh_binario {
            String::new()
        } else {
            texto_depois
        },
        trechos,
        eh_binario,
        eh_novo,
        eh_apagado,
        protegido,
        truncado,
        sem_diferencas,
    })
}

/// Calcula marcas por linha (adicionada, alterada, removida) e os hunks de um arquivo aberto
/// no editor em relação ao `HEAD` (ou ao índice caso ainda não haja `HEAD`).
pub async fn marcas_arquivo_editor(
    git: &ExecutorGit,
    repo: &RepositorioCadastrado,
    caminho_relativo: &str,
) -> ResultadoGit<MarcasArquivoEditor> {
    validar_pathspec(&[caminho_relativo.to_string()])?;
    let (raiz, _) = resolver_raiz_e_subpasta(git, repo).await?;

    // Usa -U0 para saber com exatidão quais linhas mudaram sem contexto misturado.
    let diff_u0 = git
        .executar(
            &raiz,
            &["diff", "--no-color", "-U0", "--", caminho_relativo],
        )
        .await
        .unwrap_or_default();

    // Se não houver diff na worktree, verifica se há algo no stage contra HEAD.
    let bruto = if diff_u0.trim().is_empty() {
        git.executar(
            &raiz,
            &["diff", "--no-color", "-U0", "HEAD", "--", caminho_relativo],
        )
        .await
        .unwrap_or_default()
    } else {
        diff_u0
    };

    let (trechos, eh_binario) = analisar_diff_unificado(&bruto);
    if eh_binario {
        return Ok(MarcasArquivoEditor {
            caminho: caminho_relativo.to_string(),
            marcas: Vec::new(),
            trechos: Vec::new(),
        });
    }

    let mut marcas = Vec::new();
    for trecho in &trechos {
        if trecho.qtd_novo == 0 {
            // Remoção pura: marca na linha imediatamente anterior (ou linha 1 se no topo).
            let linha = trecho.inicio_novo.max(1);
            marcas.push(MarcaLinhaEditor {
                linha,
                tipo: TipoMarcaLinha::Removida,
                indice_trecho: trecho.indice,
            });
        } else if trecho.qtd_antigo == 0 {
            // Adição pura.
            for offset in 0..trecho.qtd_novo {
                marcas.push(MarcaLinhaEditor {
                    linha: trecho.inicio_novo + offset,
                    tipo: TipoMarcaLinha::Adicionada,
                    indice_trecho: trecho.indice,
                });
            }
        } else {
            // Alteração (linhas removidas e adicionadas no mesmo bloco).
            for offset in 0..trecho.qtd_novo {
                marcas.push(MarcaLinhaEditor {
                    linha: trecho.inicio_novo + offset,
                    tipo: TipoMarcaLinha::Alterada,
                    indice_trecho: trecho.indice,
                });
            }
        }
    }

    Ok(MarcasArquivoEditor {
        caminho: caminho_relativo.to_string(),
        marcas,
        trechos,
    })
}

/// Extrai iniciais de até 2 letras do nome do autor (ex.: "Eduardo Mendes" -> "EM").
pub fn iniciais_autor(autor: &str) -> String {
    let palavras: Vec<&str> = autor.split_whitespace().filter(|p| !p.is_empty()).collect();
    if palavras.is_empty() {
        return "??".to_string();
    }
    if palavras.len() == 1 {
        return palavras[0]
            .chars()
            .take(2)
            .collect::<String>()
            .to_uppercase();
    }
    let primeira = palavras[0].chars().next().unwrap_or('?');
    let ultima = palavras[palavras.len() - 1].chars().next().unwrap_or('?');
    format!("{primeira}{ultima}").to_uppercase()
}

/// Executa `git blame` para o editor, retornando iniciais, data curta e idade em dias
/// para a margem compacta v2 e os detalhes completos para o popover.
pub async fn blame_arquivo_editor(
    git: &ExecutorGit,
    repo: &RepositorioCadastrado,
    caminho_relativo: &str,
) -> ResultadoGit<BlameArquivoEditor> {
    validar_pathspec(&[caminho_relativo.to_string()])?;
    let (raiz, _) = resolver_raiz_e_subpasta(git, repo).await?;
    let res = git_blame(
        git,
        &raiz,
        OpcoesBlame {
            caminho: caminho_relativo.to_string(),
            linha_inicio: None,
            linha_fim: None,
            ref_alvo: None,
        },
    )
    .await?;

    let agora = Utc::now();
    let linhas = res
        .linhas
        .into_iter()
        .map(|l| {
            let nao_commitada = l.hash.chars().all(|c| c == '0');
            let hash_curto = if nao_commitada {
                "+++".to_string()
            } else {
                l.hash.get(..7).unwrap_or(&l.hash).to_string()
            };
            let (data_curta, idade_dias) = if nao_commitada {
                ("+++".to_string(), 0)
            } else if let Ok(dt) = DateTime::parse_from_rfc3339(&l.data) {
                let local = dt.with_timezone(&Local);
                let dias = (agora - dt.with_timezone(&Utc)).num_days().max(0);
                (local.format("%d/%m").to_string(), dias)
            } else {
                ("--/--".to_string(), 0)
            };
            let autor = if nao_commitada {
                "Não commitado".to_string()
            } else {
                l.autor
            };
            let iniciais = if nao_commitada {
                "++".to_string()
            } else {
                iniciais_autor(&autor)
            };
            LinhaBlameEditor {
                linha: l.linha,
                hash: l.hash,
                hash_curto,
                autor,
                iniciais,
                data_iso: l.data,
                data_curta,
                idade_dias,
                resumo: if nao_commitada {
                    "Alteração local ainda sem commit".to_string()
                } else {
                    l.resumo
                },
                nao_commitada,
            }
        })
        .collect();

    Ok(BlameArquivoEditor {
        caminho: caminho_relativo.to_string(),
        linhas,
        truncado: res.truncado,
    })
}
