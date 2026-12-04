//! LANC-1: a versão do produto vive em três arquivos que precisam andar juntos. Se divergirem, o
//! updater e o instalador deixam de concordar sobre qual versão é a atual; este teste derruba o CI.

use std::path::{Path, PathBuf};

fn raiz() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .expect("src-tauri fica dentro da raiz do repositório")
        .to_path_buf()
}

/// Lê `version = "x.y.z"` da seção `[workspace.package]` do Cargo.toml da raiz.
fn versao_do_cargo(conteudo: &str) -> Option<String> {
    let mut na_secao = false;
    for linha in conteudo.lines() {
        let linha = linha.trim();
        if linha.starts_with('[') {
            na_secao = linha == "[workspace.package]";
            continue;
        }
        if na_secao {
            if let Some(resto) = linha.strip_prefix("version") {
                let valor = resto.trim_start().strip_prefix('=')?.trim();
                return Some(valor.trim_matches('"').to_string());
            }
        }
    }
    None
}

fn versao_do_json(conteudo: &str) -> Option<String> {
    let json: serde_json::Value = serde_json::from_str(conteudo).ok()?;
    json.get("version")?.as_str().map(str::to_string)
}

/// Devolve os arquivos que divergem da versão do `Cargo.toml` (vazio quando todos concordam).
fn divergencias(cargo: &str, package: &str, tauri: &str) -> Vec<String> {
    let referencia = versao_do_cargo(cargo);
    let mut ruins = Vec::new();
    if referencia.is_none() {
        ruins.push("Cargo.toml (sem [workspace.package] version)".to_string());
    }
    for (nome, versao) in [
        ("package.json", versao_do_json(package)),
        ("src-tauri/tauri.conf.json", versao_do_json(tauri)),
    ] {
        if versao.is_none() || versao != referencia {
            ruins.push(format!(
                "{nome} ({})",
                versao.unwrap_or_else(|| "sem version".into())
            ));
        }
    }
    ruins
}

#[test]
fn divergencia_de_versao_aponta_os_arquivos_errados() {
    let cargo = "[workspace.package]\nversion = \"0.2.0\"\nedition = \"2021\"\n";
    let package_igual = "{\"version\": \"0.2.0\"}";
    let package_velho = "{\"version\": \"0.1.0\"}";
    let tauri_igual = "{\"version\": \"0.2.0\"}";

    assert!(divergencias(cargo, package_igual, tauri_igual).is_empty());
    assert_eq!(
        divergencias(cargo, package_velho, tauri_igual),
        vec!["package.json (0.1.0)".to_string()]
    );
    assert_eq!(
        divergencias(cargo, package_velho, "{}"),
        vec![
            "package.json (0.1.0)".to_string(),
            "src-tauri/tauri.conf.json (sem version)".to_string()
        ]
    );
}

#[test]
fn versao_do_cargo_ignora_version_de_outras_secoes() {
    let cargo = "[workspace.dependencies]\nserde = { version = \"1\" }\n\n[workspace.package]\nversion = \"0.2.0\"\n";
    assert_eq!(versao_do_cargo(cargo).as_deref(), Some("0.2.0"));
}

#[test]
fn cargo_package_json_e_tauri_conf_tem_a_mesma_versao() {
    let raiz = raiz();
    let ler = |relativo: &str| {
        std::fs::read_to_string(raiz.join(relativo)).unwrap_or_else(|e| panic!("{relativo}: {e}"))
    };
    let ruins = divergencias(
        &ler("Cargo.toml"),
        &ler("package.json"),
        &ler("src-tauri/tauri.conf.json"),
    );
    assert!(
        ruins.is_empty(),
        "versão diferente da do Cargo.toml ([workspace.package]): {}",
        ruins.join(", ")
    );
}
