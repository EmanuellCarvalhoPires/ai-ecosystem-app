//! Descoberta e resolução de interpretadores para as linguagens de script suportadas.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use crate::linguagem::Linguagem;

/// Informações do interpretador resolvido para execução de um script.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Interpretador {
    pub comando: PathBuf,
    pub args_prefixo: Vec<String>,
}

/// Ambiente de busca no sistema de arquivos e variáveis de processo.
#[derive(Debug, Clone)]
pub struct AmbienteBusca {
    pub path: Vec<PathBuf>,
    pub pathext: Vec<String>,
    pub variaveis: BTreeMap<String, String>,
}

impl AmbienteBusca {
    /// Captura o ambiente atual do processo do sistema operacional.
    pub fn do_processo() -> Self {
        let mut variaveis = BTreeMap::new();
        for (k, v) in std::env::vars() {
            variaveis.insert(k, v);
        }

        let path = std::env::var_os("PATH")
            .map(|val| std::env::split_paths(&val).collect())
            .unwrap_or_default();

        let pathext = if let Some(val) = std::env::var_os("PATHEXT") {
            val.to_string_lossy()
                .split(';')
                .filter(|s| !s.is_empty())
                .map(|s| s.to_string())
                .collect()
        } else {
            vec![
                ".COM".to_string(),
                ".EXE".to_string(),
                ".BAT".to_string(),
                ".CMD".to_string(),
            ]
        };

        Self {
            path,
            pathext,
            variaveis,
        }
    }

    /// Cria uma instância isolada para testes sem depender do ambiente global.
    pub fn novo(
        path: Vec<PathBuf>,
        pathext: Vec<String>,
        variaveis: BTreeMap<String, String>,
    ) -> Self {
        Self {
            path,
            pathext,
            variaveis,
        }
    }
}

/// Identifica se um determinado caminho aponta para um stub de aplicativo do WindowsApps.
fn eh_windows_apps(path: &Path) -> bool {
    path.components().any(|c| {
        c.as_os_str()
            .to_string_lossy()
            .eq_ignore_ascii_case("WindowsApps")
    })
}

/// Busca o executável correspondente ao longo das pastas do PATH informado no ambiente.
pub fn procurar_no_path(
    nome: &str,
    amb: &AmbienteBusca,
    existe: &dyn Fn(&Path) -> bool,
) -> Option<PathBuf> {
    let tem_extensao = Path::new(nome).extension().is_some();
    let pathext_padrao = [".COM", ".EXE", ".BAT", ".CMD"];
    let extensoes: Vec<&str> = if amb.pathext.is_empty() {
        pathext_padrao.to_vec()
    } else {
        amb.pathext.iter().map(|s| s.as_str()).collect()
    };

    let mut reserva_windows_apps: Option<PathBuf> = None;

    for pasta in &amb.path {
        let mut candidatos = Vec::new();
        candidatos.push(pasta.join(nome));

        if !tem_extensao {
            for ext in &extensoes {
                let com_ext = if ext.starts_with('.') {
                    format!("{}{}", nome, ext)
                } else {
                    format!("{}.{}", nome, ext)
                };
                candidatos.push(pasta.join(com_ext));
            }
        }

        for cand in candidatos {
            if existe(&cand) {
                if eh_windows_apps(&cand) {
                    if reserva_windows_apps.is_none() {
                        reserva_windows_apps = Some(cand);
                    }
                } else {
                    return Some(cand);
                }
            }
        }
    }

    reserva_windows_apps
}

/// Obtém uma variável do mapa de variáveis de ambiente ignorando maiúsculas e minúsculas na chave.
fn obter_var_insensivel<'a>(mapa: &'a BTreeMap<String, String>, chave: &str) -> Option<&'a str> {
    for (k, v) in mapa {
        if k.eq_ignore_ascii_case(chave) {
            return Some(v.as_str());
        }
    }
    None
}

/// Resolve o executável do interpretador para a linguagem indicada de acordo com a prioridade e regras de descoberta.
pub fn resolver(
    linguagem: Linguagem,
    cwd_abs: &Path,
    pasta_cofre: &Path,
    sobrescrita: Option<&str>,
    amb: &AmbienteBusca,
    existe: &dyn Fn(&Path) -> bool,
) -> Result<Interpretador, String> {
    if let Some(sob) = sobrescrita.map(|s| s.trim()).filter(|s| !s.is_empty()) {
        let sob_path = Path::new(sob);
        if existe(sob_path) {
            return Ok(Interpretador {
                comando: sob_path.to_path_buf(),
                args_prefixo: Vec::new(),
            });
        }
        let tem_separador = sob.contains('/') || sob.contains('\\');
        if !tem_separador {
            if let Some(achado) = procurar_no_path(sob, amb, existe) {
                return Ok(Interpretador {
                    comando: achado,
                    args_prefixo: Vec::new(),
                });
            }
        }
        return Err(format!(
            "O interpretador de {} configurado não foi encontrado: {}",
            linguagem.id(),
            sob
        ));
    }

    match linguagem {
        Linguagem::Python => {
            let subpastas_venv = [
                [".venv", "Scripts", "python.exe"],
                ["venv", "Scripts", "python.exe"],
            ];
            for raiz in [cwd_abs, pasta_cofre] {
                for partes in &subpastas_venv {
                    let cand = raiz.join(partes[0]).join(partes[1]).join(partes[2]);
                    if existe(&cand) {
                        return Ok(Interpretador {
                            comando: cand,
                            args_prefixo: Vec::new(),
                        });
                    }
                }
            }

            let mut stub_windows_apps = None;
            if let Some(cand) = procurar_no_path("python", amb, existe) {
                if eh_windows_apps(&cand) {
                    stub_windows_apps = Some(cand);
                } else {
                    return Ok(Interpretador {
                        comando: cand,
                        args_prefixo: Vec::new(),
                    });
                }
            }

            if let Some(py) = procurar_no_path("py", amb, existe) {
                return Ok(Interpretador {
                    comando: py,
                    args_prefixo: vec!["-3".to_string()],
                });
            }

            if let Some(stub) = stub_windows_apps {
                return Ok(Interpretador {
                    comando: stub,
                    args_prefixo: Vec::new(),
                });
            }
        }
        Linguagem::Node => {
            if let Some(achado) = procurar_no_path("node", amb, existe) {
                return Ok(Interpretador {
                    comando: achado,
                    args_prefixo: Vec::new(),
                });
            }
        }
        Linguagem::Bash => {
            let chaves_program_files = ["ProgramFiles", "ProgramFiles(x86)", "ProgramW6432"];
            for chave in &chaves_program_files {
                if let Some(val) = obter_var_insensivel(&amb.variaveis, chave) {
                    let cand = Path::new(val).join("Git").join("bin").join("bash.exe");
                    if existe(&cand) {
                        return Ok(Interpretador {
                            comando: cand,
                            args_prefixo: Vec::new(),
                        });
                    }
                }
            }

            if let Some(val) = obter_var_insensivel(&amb.variaveis, "LOCALAPPDATA") {
                let cand = Path::new(val)
                    .join("Programs")
                    .join("Git")
                    .join("bin")
                    .join("bash.exe");
                if existe(&cand) {
                    return Ok(Interpretador {
                        comando: cand,
                        args_prefixo: Vec::new(),
                    });
                }
            }

            if let Some(achado) = procurar_no_path("bash", amb, existe) {
                return Ok(Interpretador {
                    comando: achado,
                    args_prefixo: Vec::new(),
                });
            }
        }
        Linguagem::Powershell => {
            if let Some(achado) = procurar_no_path("pwsh", amb, existe) {
                return Ok(Interpretador {
                    comando: achado,
                    args_prefixo: Vec::new(),
                });
            }
            if let Some(achado) = procurar_no_path("powershell.exe", amb, existe) {
                return Ok(Interpretador {
                    comando: achado,
                    args_prefixo: Vec::new(),
                });
            }
        }
    }

    Err(format!(
        "Interpretador de {} não encontrado. Informe o caminho na tela Configurações > Scripts.",
        linguagem.id()
    ))
}

/// Monta a lista completa de argumentos de linha de comando para invocar o interpretador com o script.
pub fn montar_args(
    linguagem: Linguagem,
    script_abs: &Path,
    args: &[String],
    prefixo: &[String],
) -> Vec<String> {
    let script_str = script_abs.to_string_lossy();
    let mut resultado = Vec::new();
    resultado.extend(prefixo.iter().cloned());

    match linguagem {
        Linguagem::Python | Linguagem::Node => {
            resultado.push(script_str.into_owned());
            resultado.extend(args.iter().cloned());
        }
        Linguagem::Bash => {
            let script_posix = script_str.replace('\\', "/");
            resultado.push(script_posix);
            resultado.extend(args.iter().cloned());
        }
        Linguagem::Powershell => {
            resultado.push("-NoProfile".to_string());
            resultado.push("-NonInteractive".to_string());
            resultado.push("-ExecutionPolicy".to_string());
            resultado.push("Bypass".to_string());
            resultado.push("-File".to_string());
            resultado.push(script_str.into_owned());
            resultado.extend(args.iter().cloned());
        }
    }

    resultado
}
