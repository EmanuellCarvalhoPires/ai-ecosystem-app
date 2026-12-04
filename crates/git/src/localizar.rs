//! Localiza o `git` no computador: pasta de dados (MinGit baixado pelo app), pastas usuais
//! de instalação e o `PATH`. O app gráfico do Windows muitas vezes não herda o `PATH` do
//! instalador do Git, então procurar só por `git` falha mesmo com o Git instalado.

use std::ffi::OsString;
use std::path::{Path, PathBuf};
use std::sync::Mutex;

use ai_ecosystem_core::pastas::pasta_dados;

/// Subpasta da pasta de dados onde o MinGit portátil fica extraído.
pub const PASTA_MINGIT: &str = "git-mingit";
/// Variável opcional com o caminho absoluto do `git` (testes e override).
pub const VARIAVEL_GIT: &str = "AI_ECOSYSTEM_GIT";

static CACHE: Mutex<Option<PathBuf>> = Mutex::new(None);

/// Nome do executável no sistema (`git.exe` no Windows).
pub fn nome_executavel_git() -> &'static str {
    if cfg!(windows) {
        "git.exe"
    } else {
        "git"
    }
}

/// Pasta em que o MinGit portátil é extraído.
pub fn pasta_mingit(pasta_dados: &Path) -> PathBuf {
    pasta_dados.join(PASTA_MINGIT)
}

/// `git.exe` do MinGit extraído na pasta de dados.
pub fn binario_mingit(pasta_dados: &Path) -> PathBuf {
    pasta_mingit(pasta_dados)
        .join("cmd")
        .join(nome_executavel_git())
}

/// Candidatos na ordem de preferência. `variavel` lê o ambiente (injetável nos testes).
pub fn candidatos_git(
    pasta_dados_app: &Path,
    variavel: &dyn Fn(&str) -> Option<OsString>,
) -> Vec<PathBuf> {
    let exe = nome_executavel_git();
    let mut lista = Vec::new();

    if let Some(manual) = variavel(VARIAVEL_GIT) {
        let caminho = PathBuf::from(manual);
        if !caminho.as_os_str().is_empty() {
            lista.push(caminho);
        }
    }

    lista.push(binario_mingit(pasta_dados_app));

    #[cfg(windows)]
    {
        for nome in ["ProgramFiles", "ProgramW6432", "ProgramFiles(x86)"] {
            if let Some(base) = variavel(nome) {
                let git = PathBuf::from(base).join("Git");
                lista.push(git.join("cmd").join(exe));
                lista.push(git.join("bin").join(exe));
            }
        }
        if let Some(local) = variavel("LOCALAPPDATA") {
            let local = PathBuf::from(local);
            lista.push(local.join("Programs").join("Git").join("cmd").join(exe));
        }
        if let Some(home) = variavel("USERPROFILE") {
            lista.push(
                PathBuf::from(home)
                    .join("scoop")
                    .join("apps")
                    .join("git")
                    .join("current")
                    .join("cmd")
                    .join(exe),
            );
        }
        for fixo in [
            r"C:\Program Files\Git\cmd\git.exe",
            r"C:\Program Files\Git\bin\git.exe",
            r"C:\Program Files (x86)\Git\cmd\git.exe",
        ] {
            let p = PathBuf::from(fixo);
            if !lista.contains(&p) {
                lista.push(p);
            }
        }
    }

    if let Some(path_env) = variavel("PATH") {
        for pasta in std::env::split_paths(&path_env) {
            if !pasta.as_os_str().is_empty() {
                lista.push(pasta.join(exe));
            }
        }
    }

    lista
}

/// Primeiro candidato que existe como arquivo.
pub fn localizar_git(candidatos: &[PathBuf], existe: &dyn Fn(&Path) -> bool) -> Option<PathBuf> {
    candidatos.iter().find(|c| existe(c)).cloned()
}

/// Acha o `git` neste computador (cache em memória, invalidado se o arquivo sumir).
pub fn localizar_git_no_sistema() -> Option<PathBuf> {
    if let Ok(cache) = CACHE.lock() {
        if let Some(ref caminho) = *cache {
            if caminho.is_file() {
                return Some(caminho.clone());
            }
        }
    }
    let pasta = pasta_dados();
    let candidatos = candidatos_git(&pasta, &|nome| std::env::var_os(nome));
    let achado = localizar_git(&candidatos, &|c| c.is_file());
    if let Some(ref caminho) = achado {
        if let Ok(mut cache) = CACHE.lock() {
            *cache = Some(caminho.clone());
        }
    }
    achado
}

/// Grava o binário recém-instalado no cache.
pub fn lembrar_binario_git(caminho: PathBuf) {
    if let Ok(mut cache) = CACHE.lock() {
        *cache = Some(caminho);
    }
}

/// Esquece o cache (testes e após falha de spawn).
pub fn esquecer_binario_git() {
    if let Ok(mut cache) = CACHE.lock() {
        *cache = None;
    }
}

/// Acrescenta as pastas do Git (`cmd`, `mingw64/bin`, `usr/bin`) no começo do `PATH` do filho.
pub fn path_enriquecido(binario: &Path) -> Option<OsString> {
    let dir = binario.parent()?;
    let mut prefixo = vec![dir.to_path_buf()];
    if let Some(raiz) = dir.parent() {
        prefixo.push(raiz.join("cmd"));
        prefixo.push(raiz.join("mingw64").join("bin"));
        prefixo.push(raiz.join("usr").join("bin"));
        prefixo.push(raiz.join("bin"));
    }
    let mut dirs: Vec<PathBuf> = prefixo;
    if let Some(atual) = std::env::var_os("PATH") {
        dirs.extend(std::env::split_paths(&atual));
    }
    std::env::join_paths(dirs).ok()
}

#[cfg(test)]
mod testes {
    use super::*;
    use std::ffi::OsString;

    fn ambiente(nome: &str) -> Option<OsString> {
        match nome {
            "LOCALAPPDATA" => Some(OsString::from(r"C:\Users\Ana\AppData\Local")),
            "ProgramFiles" => Some(OsString::from(r"C:\Program Files")),
            "ProgramW6432" => Some(OsString::from(r"C:\Program Files")),
            "USERPROFILE" => Some(OsString::from(r"C:\Users\Ana")),
            "PATH" => Some(OsString::from(r"C:\Ferramentas;C:\Outra")),
            VARIAVEL_GIT => Some(OsString::from(r"D:\Apps\git.exe")),
            _ => None,
        }
    }

    #[test]
    fn candidatos_comecam_pelo_override_e_pelo_mingit() {
        let dados = PathBuf::from(r"C:\DadosApp");
        let c = candidatos_git(&dados, &ambiente);
        assert_eq!(c[0], PathBuf::from(r"D:\Apps\git.exe"));
        assert_eq!(c[1], binario_mingit(&dados));
        assert!(c.iter().any(|p| p.ends_with(Path::new(r"Git\cmd\git.exe"))));
        assert!(c
            .iter()
            .any(|p| p.ends_with(Path::new(r"Ferramentas\git.exe"))
                || p.ends_with("git.exe") && p.starts_with(r"C:\Ferramentas")));
    }

    #[test]
    fn localizar_devolve_o_primeiro_arquivo() {
        let a = PathBuf::from("nao-existe-a");
        let b = PathBuf::from("existe-b");
        let achado = localizar_git(&[a, b.clone()], &|p| p == Path::new("existe-b"));
        assert_eq!(achado, Some(b));
    }

    #[test]
    fn localizar_vazio_quando_ninguem_existe() {
        let lista = vec![PathBuf::from("x"), PathBuf::from("y")];
        assert!(localizar_git(&lista, &|_| false).is_none());
    }
}
