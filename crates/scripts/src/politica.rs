//! Barreira de segurança e política de execução de scripts do cofre.

use regex::Regex;
use serde::Serialize;
use std::collections::BTreeMap;
use std::path::{Component, Path, PathBuf};
use std::time::Duration;

use crate::linguagem::Linguagem;

/// Chaves de variáveis de ambiente que permitem injeção ou carregamento arbitrário de código.
const DANGEROUS_ENV_KEYS: &[&str] = &[
    "PATH",
    "PATHEXT",
    "NODE_OPTIONS",
    "NODE_PATH",
    "LD_PRELOAD",
    "LD_LIBRARY_PATH",
    "DYLD_INSERT_LIBRARIES",
    "DYLD_LIBRARY_PATH",
    "PYTHONSTARTUP",
    "PYTHONPATH",
    "PYTHONHOME",
    "BASH_ENV",
    "ENV",
    "PSMODULEPATH",
    "COMSPEC",
];

/// Solicitação de execução de script submetida à política de segurança.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PedidoExecucao {
    pub linguagem: Linguagem,
    pub caminho_script: Option<String>,
    pub codigo: Option<String>,
    pub args: Vec<String>,
    pub cwd: Option<String>,
    pub timeout_segundos: Option<u64>,
    pub env: BTreeMap<String, String>,
}

/// Parâmetros e contexto de configuração da política de segurança.
pub struct ParametrosPolitica<'a> {
    pub pasta_cofre: &'a Path,
    pub restricoes_ligadas: bool,
    pub pastas_permitidas: &'a [String],
    pub declarados: &'a [String],
    pub timeout_maximo_segundos: u64,
    pub segredos_disponiveis: bool,
    pub segredos_travados: bool,
}

/// Plano de execução aprovado pela política de segurança.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PlanoExecucao {
    pub linguagem: Linguagem,
    pub script_abs: Option<PathBuf>,
    pub codigo: Option<String>,
    pub cwd_abs: PathBuf,
    pub args: Vec<String>,
    pub timeout: Duration,
    pub env: BTreeMap<String, String>,
    pub precisa_segredos: bool,
    pub sem_restricoes: bool,
    pub alvo_exibicao: String,
}

/// Erro de recusa emitido quando uma solicitação viola a política de segurança.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Recusa {
    pub codigo: String,
    pub motivo: String,
}

fn recusar(codigo: &str, motivo: impl Into<String>) -> Result<PlanoExecucao, Recusa> {
    Err(Recusa {
        codigo: codigo.to_string(),
        motivo: motivo.into(),
    })
}

/// Verifica se uma cadeia de caracteres se parece com caminho absoluto do sistema operacional ou home.
fn parece_absoluto(caminho: &str) -> bool {
    let s = caminho.trim();
    if s.starts_with('/') || s.starts_with('\\') || s.starts_with('~') {
        return true;
    }
    let bytes = s.as_bytes();
    bytes.len() >= 2 && bytes[0].is_ascii_alphabetic() && bytes[1] == b':'
}

/// Normaliza um caminho relativo eliminando redundâncias e detectando fuga de diretório pai.
fn normalizar_caminho_relativo(valor: &str) -> Option<String> {
    let v = valor.trim().replace('\\', "/");
    let mut partes: Vec<&str> = Vec::new();
    for parte in v.split('/') {
        let p = parte.trim();
        if p.is_empty() || p == "." {
            continue;
        }
        if p == ".." {
            if partes.is_empty() {
                return None;
            }
            partes.pop();
        } else if p.len() == 2 && p.as_bytes()[0].is_ascii_alphabetic() && p.as_bytes()[1] == b':' {
            return None;
        } else {
            partes.push(p);
        }
    }
    if partes.is_empty() {
        return None;
    }
    Some(partes.join("/"))
}

/// Remove prefixos verbatim (ex.: \\?\) adicionados pelo canonicalize do Windows.
fn tirar_prefixo_verbatim(path: &Path) -> PathBuf {
    let s = path.to_string_lossy();
    if let Some(stripped) = s.strip_prefix(r"\\?\UNC\") {
        PathBuf::from(format!(r"\\{}", stripped))
    } else if let Some(stripped) = s.strip_prefix(r"\\?\") {
        PathBuf::from(stripped)
    } else {
        path.to_path_buf()
    }
}

/// Resolve e normaliza um caminho via canonicalize, removendo prefixo verbatim do Windows.
fn canonicalizar_seguro(path: &Path) -> std::io::Result<PathBuf> {
    let real = std::fs::canonicalize(path)?;
    Ok(tirar_prefixo_verbatim(&real))
}

/// Extrai a parte relativa de `alvo` em relação a `base`, respeitando maiúsculas/minúsculas de acordo com a plataforma.
fn obter_relativo_seguro(base: &Path, alvo: &Path) -> Option<PathBuf> {
    let comps_base: Vec<Component> = base.components().collect();
    let comps_alvo: Vec<Component> = alvo.components().collect();

    if comps_alvo.len() < comps_base.len() {
        return None;
    }

    for (cb, ca) in comps_base.iter().zip(comps_alvo.iter()) {
        let bate = if cfg!(windows) {
            cb.as_os_str()
                .to_string_lossy()
                .eq_ignore_ascii_case(&ca.as_os_str().to_string_lossy())
        } else {
            cb == ca
        };
        if !bate {
            return None;
        }
    }

    let mut rel = PathBuf::new();
    for c in &comps_alvo[comps_base.len()..] {
        rel.push(c.as_os_str());
    }
    Some(rel)
}

/// Verifica se um caminho relativo normalizado está contido em uma pasta permitida ou é igual a um script declarado.
fn esta_em_pasta_permitida_ou_declarado(
    rel_posix: &str,
    pastas_permitidas: &[String],
    declarados: &[String],
) -> bool {
    let partes_script: Vec<&str> = rel_posix.split('/').filter(|p| !p.is_empty()).collect();

    for decl in declarados {
        if let Some(decl_norm) = normalizar_caminho_relativo(decl) {
            let partes_decl: Vec<&str> = decl_norm.split('/').filter(|p| !p.is_empty()).collect();
            if partes_script.len() == partes_decl.len() {
                let bate = if cfg!(windows) {
                    partes_script
                        .iter()
                        .zip(partes_decl.iter())
                        .all(|(a, b)| a.eq_ignore_ascii_case(b))
                } else {
                    partes_script == partes_decl
                };
                if bate {
                    return true;
                }
            }
        }
    }

    for pasta in pastas_permitidas {
        if let Some(pasta_norm) = normalizar_caminho_relativo(pasta) {
            let partes_pasta: Vec<&str> = pasta_norm.split('/').filter(|p| !p.is_empty()).collect();
            if partes_script.len() > partes_pasta.len() {
                let prefixo = &partes_script[..partes_pasta.len()];
                let bate = if cfg!(windows) {
                    prefixo
                        .iter()
                        .zip(partes_pasta.iter())
                        .all(|(a, b)| a.eq_ignore_ascii_case(b))
                } else {
                    prefixo == partes_pasta.as_slice()
                };
                if bate {
                    return true;
                }
            }
        }
    }

    false
}

/// Valida a solicitação de execução em conformidade com as restrições e políticas de segurança configuradas.
pub fn validar(pedido: &PedidoExecucao, p: &ParametrosPolitica) -> Result<PlanoExecucao, Recusa> {
    let re_env_key = Regex::new(r"^[A-Za-z_][A-Za-z0-9_]*$").unwrap();

    // 1. Validação de formato das variáveis de ambiente
    for chave in pedido.env.keys() {
        if !re_env_key.is_match(chave) {
            return recusar(
                "invalid-env",
                format!("Nome inválido de variável de ambiente \"{}\".", chave),
            );
        }
    }

    // 2. Código inline com restrições ligadas
    if p.restricoes_ligadas && pedido.codigo.is_some() {
        return recusar(
            "inline-refused",
            "Código inline é recusado enquanto as restrições do executor de scripts estiverem ativas. Desative-as em Configurações > Scripts.",
        );
    }

    // 3. Variáveis de ambiente perigosas com restrições ligadas
    if p.restricoes_ligadas {
        for chave in pedido.env.keys() {
            if DANGEROUS_ENV_KEYS.contains(&chave.to_ascii_uppercase().as_str()) {
                return recusar(
                    "env-key-refused",
                    format!(
                        "A variável de ambiente {} não pode ser definida enquanto as restrições do executor de scripts estiverem ativas. Desative-as em Configurações > Scripts.",
                        chave
                    ),
                );
            }
        }
    }

    // 4. Marcadores de segredos
    let precisa_segredos = pedido
        .env
        .values()
        .any(|v| v.contains("{{secret:") || v.contains("{{basic:") || v.contains("{{bearer:"))
        || pedido
            .args
            .iter()
            .any(|a| a.contains("{{secret:") || a.contains("{{basic:") || a.contains("{{bearer:"));

    if precisa_segredos {
        if !p.segredos_disponiveis {
            return recusar(
                "secrets-unavailable",
                "Variáveis de ambiente e argumentos com marcadores de segredo {{secret:...}} necessitam do cofre de segredos disponível.",
            );
        }
        if p.segredos_travados {
            return recusar(
                "secrets-locked",
                "O cofre de segredos está travado. Destrave-o antes de executar scripts com segredos.",
            );
        }
    }

    // 5. Timeout
    let max_segundos = if p.timeout_maximo_segundos == 0 {
        300
    } else {
        p.timeout_maximo_segundos
    };
    let segundos = match pedido.timeout_segundos {
        Some(s) => s.clamp(1, max_segundos),
        None => max_segundos,
    };
    let timeout = Duration::from_secs(segundos);

    // 6. Diretório de trabalho (cwd)
    let cwd_abs: PathBuf;
    let raw_cwd = pedido
        .cwd
        .as_deref()
        .map(|s| s.trim())
        .filter(|s| !s.is_empty());

    if let Some(raw) = raw_cwd {
        if raw.contains('\0') {
            return recusar(
                "cwd-not-allowed",
                "O diretório de trabalho contém caracteres inválidos.",
            );
        }

        if p.restricoes_ligadas {
            if parece_absoluto(raw) {
                return recusar(
                    "cwd-not-allowed",
                    format!(
                        "O diretório de trabalho deve ser relativo ao cofre enquanto as restrições estiverem ativas (recebido \"{}\"). Desative-as em Configurações > Scripts.",
                        raw
                    ),
                );
            }

            let Some(cwd_rel) = normalizar_caminho_relativo(raw) else {
                return recusar(
                    "cwd-not-allowed",
                    format!("O diretório de trabalho \"{}\" está fora do cofre.", raw),
                );
            };

            let cwd_candidato = p.pasta_cofre.join(&cwd_rel);
            if !cwd_candidato.is_dir() {
                return recusar(
                    "cwd-not-found",
                    format!("O diretório de trabalho \"{}\" não existe.", raw),
                );
            }

            if let (Ok(real_base), Ok(real_cwd)) = (
                canonicalizar_seguro(p.pasta_cofre),
                canonicalizar_seguro(&cwd_candidato),
            ) {
                if obter_relativo_seguro(&real_base, &real_cwd).is_none() {
                    return recusar(
                        "cwd-not-allowed",
                        format!("O diretório de trabalho \"{}\" resolve fora do cofre.", raw),
                    );
                }
            }

            cwd_abs = cwd_candidato;
        } else {
            let cwd_candidato = if Path::new(raw).is_absolute() {
                PathBuf::from(raw)
            } else {
                p.pasta_cofre.join(raw)
            };
            if !cwd_candidato.is_dir() {
                return recusar(
                    "cwd-not-found",
                    format!("O diretório de trabalho \"{}\" não existe.", raw),
                );
            }
            cwd_abs = cwd_candidato;
        }
    } else {
        let cwd_candidato = p.pasta_cofre.to_path_buf();
        if !cwd_candidato.is_dir() {
            return recusar("cwd-not-found", "O diretório do cofre não existe.");
        }
        cwd_abs = cwd_candidato;
    }

    // 7. Código inline
    if let Some(ref cod) = pedido.codigo {
        if cod.trim().is_empty() {
            return recusar(
                "invalid-code",
                "O código inline deve ser um texto não vazio.",
            );
        }
        return Ok(PlanoExecucao {
            linguagem: pedido.linguagem,
            script_abs: None,
            codigo: Some(cod.clone()),
            cwd_abs,
            args: pedido.args.clone(),
            timeout,
            env: pedido.env.clone(),
            precisa_segredos,
            sem_restricoes: !p.restricoes_ligadas,
            alvo_exibicao: format!("inline ({})", pedido.linguagem.id()),
        });
    }

    // 8. Arquivo de script
    let raw_path = pedido
        .caminho_script
        .as_deref()
        .map(|s| s.trim())
        .unwrap_or("");
    if raw_path.is_empty() {
        return recusar("invalid-path", "O caminho do script é obrigatório.");
    }
    if raw_path.contains('\0') {
        return recusar(
            "path-not-allowed",
            "O caminho do script contém caracteres inválidos.",
        );
    }

    if !p.restricoes_ligadas {
        let abs = if Path::new(raw_path).is_absolute() {
            PathBuf::from(raw_path)
        } else {
            p.pasta_cofre.join(raw_path)
        };
        if !abs.is_file() {
            return recusar(
                "script-not-found",
                format!("Script não encontrado: {}", raw_path),
            );
        }
        let alvo_exibicao = match abs.strip_prefix(p.pasta_cofre) {
            Ok(rel) if !rel.as_os_str().is_empty() => rel.to_string_lossy().replace('\\', "/"),
            _ => abs.to_string_lossy().into_owned(),
        };
        return Ok(PlanoExecucao {
            linguagem: pedido.linguagem,
            script_abs: Some(abs),
            codigo: None,
            cwd_abs,
            args: pedido.args.clone(),
            timeout,
            env: pedido.env.clone(),
            precisa_segredos,
            sem_restricoes: true,
            alvo_exibicao,
        });
    }

    // Com restrições ligadas
    if parece_absoluto(raw_path) {
        return recusar(
            "path-not-allowed",
            format!(
                "O caminho do script deve ser relativo ao cofre enquanto as restrições estiverem ativas (recebido \"{}\"). Desative-as em Configurações > Scripts.",
                raw_path
            ),
        );
    }

    let Some(rel_normalizado) = normalizar_caminho_relativo(raw_path) else {
        return recusar(
            "path-not-allowed",
            format!("O caminho do script \"{}\" está fora do cofre.", raw_path),
        );
    };

    if !esta_em_pasta_permitida_ou_declarado(&rel_normalizado, p.pastas_permitidas, p.declarados) {
        return recusar(
            "path-not-allowed",
            format!(
                "O script \"{}\" não está em uma pasta de scripts permitida e não é uma nota #mcp/script declarada.",
                rel_normalizado
            ),
        );
    }

    let ext = Path::new(&rel_normalizado)
        .extension()
        .and_then(|e| e.to_str())
        .map(|e| format!(".{}", e.to_ascii_lowercase()))
        .unwrap_or_default();

    if !pedido.linguagem.extensoes().contains(&ext.as_str()) {
        return recusar(
            "extension-mismatch",
            format!(
                "Um script de {} deve ter a extensão {} (recebido \"{}\").",
                pedido.linguagem.id(),
                pedido.linguagem.extensoes().join(", "),
                if ext.is_empty() { "nenhuma" } else { &ext }
            ),
        );
    }

    let abs = p.pasta_cofre.join(&rel_normalizado);
    if !abs.is_file() {
        return recusar(
            "script-not-found",
            format!("Script não encontrado: {}", rel_normalizado),
        );
    }

    let real_cofre = canonicalizar_seguro(p.pasta_cofre).map_err(|_| Recusa {
        codigo: "script-not-found".to_string(),
        motivo: "Não foi possível resolver o caminho do cofre.".to_string(),
    })?;
    let real_abs = canonicalizar_seguro(&abs).map_err(|_| Recusa {
        codigo: "script-not-found".to_string(),
        motivo: format!("Script não encontrado: {}", rel_normalizado),
    })?;

    let Some(real_rel) = obter_relativo_seguro(&real_cofre, &real_abs) else {
        return recusar(
            "path-not-allowed",
            format!(
                "O script \"{}\" resolve fora do cofre (link simbólico).",
                rel_normalizado
            ),
        );
    };

    let real_rel_posix = real_rel.to_string_lossy().replace('\\', "/");
    if !esta_em_pasta_permitida_ou_declarado(&real_rel_posix, p.pastas_permitidas, p.declarados) {
        return recusar(
            "path-not-allowed",
            format!(
                "O script \"{}\" resolve para um caminho fora das pastas permitidas.",
                rel_normalizado
            ),
        );
    }

    Ok(PlanoExecucao {
        linguagem: pedido.linguagem,
        script_abs: Some(abs),
        codigo: None,
        cwd_abs,
        args: pedido.args.clone(),
        timeout,
        env: pedido.env.clone(),
        precisa_segredos,
        sem_restricoes: false,
        alvo_exibicao: rel_normalizado,
    })
}
