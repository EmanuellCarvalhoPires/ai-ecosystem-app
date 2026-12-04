//! Arquivos de credenciais: ficam fora de toda busca, de todo índice e de toda ação da IA.

use std::path::{Component, Path};

/// Pastas cujo conteúdo inteiro é tratado como credencial.
const PASTAS: &[&str] = &[
    ".ssh",
    ".gnupg",
    ".aws",
    ".azure",
    ".kube",
    ".docker",
    ".password-store",
];

/// Nomes exatos (sem diferenciar maiúsculas).
const NOMES: &[&str] = &[
    ".env",
    "segredos.enc",
    "credentials",
    "credentials.json",
    "credentials.xml",
    ".netrc",
    "_netrc",
    ".npmrc",
    ".pypirc",
    ".git-credentials",
    ".pgpass",
    "id_rsa",
    "id_dsa",
    "id_ecdsa",
    "id_ed25519",
    "known_hosts",
    "authorized_keys",
    "auth.conf",
    "secrets.json",
    "secrets.yaml",
    "secrets.yml",
    "token.json",
    "keystore.jks",
    "wallet.dat",
    "login data",
    "cookies",
];

/// Extensões de chaves e cofres de senha.
const EXTENSOES: &[&str] = &[
    "pem", "key", "pfx", "p12", "ppk", "kdbx", "kdb", "keystore", "jks", "asc", "gpg", "pgp",
    "ovpn", "p8", "der", "crt", "cer", "enc",
];

/// O caminho é (ou está dentro de) um arquivo de credenciais.
pub fn eh_sensivel(caminho: &Path) -> bool {
    for parte in caminho.components() {
        if let Component::Normal(nome) = parte {
            let nome = nome.to_string_lossy().to_lowercase();
            if PASTAS.contains(&nome.as_str()) {
                return true;
            }
        }
    }
    let Some(nome) = caminho
        .file_name()
        .map(|n| n.to_string_lossy().to_lowercase())
    else {
        return false;
    };
    if NOMES.contains(&nome.as_str()) {
        return true;
    }
    // .env.local, .env.production, id_rsa.pub, etc.
    if nome.starts_with(".env.")
        || nome.starts_with("id_rsa")
        || nome.starts_with("id_ed25519")
        || nome.starts_with("id_ecdsa")
    {
        return true;
    }
    if let Some(ext) = caminho.extension() {
        let ext = ext.to_string_lossy().to_lowercase();
        if EXTENSOES.contains(&ext.as_str()) {
            return true;
        }
    }
    false
}

/// Versão para texto (caminho relativo do cofre ou absoluto).
pub fn eh_sensivel_texto(caminho: &str) -> bool {
    eh_sensivel(Path::new(&caminho.replace('\\', "/")))
}

#[cfg(test)]
mod testes {
    use super::*;

    #[test]
    fn reconhece_credenciais() {
        for c in [
            "C:/proj/.env",
            "C:/proj/.env.local",
            "C:/Users/x/.ssh/config",
            "C:/Users/x/AppData/Roaming/AI Ecosystem/segredos.enc",
            "chave.pem",
            "certs/cliente.pfx",
            "Senhas.kdbx",
            "C:/Users/x/.aws/credentials",
            "id_rsa.pub",
        ] {
            assert!(eh_sensivel_texto(c), "{c}");
        }
        for c in [
            "Notas/env.md",
            "src/main.rs",
            "Projetos/chaves e fechaduras.md",
            "README.md",
        ] {
            assert!(!eh_sensivel_texto(c), "{c}");
        }
    }
}
