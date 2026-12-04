//! Testes de integração para as tools de scripts do cofre (`ecosystem_list_scripts` e `ecosystem_run_script`).
#![allow(clippy::field_reassign_with_default)]

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use ai_ecosystem_core::config::ConfigScripts;
use ai_ecosystem_core::mcp::Futuro;
use ai_ecosystem_core::segredos::{
    CofreSegredos, MetadadosSegredo, PedidoHttpInterno, RespostaHttpInterna,
};
use ai_ecosystem_scripts::declarados::ScriptListado;
use ai_ecosystem_scripts::interpretador::{self, AmbienteBusca};
use ai_ecosystem_scripts::servico::ServicoScripts;
use ai_ecosystem_scripts::tools;
use serde_json::json;
use zeroize::Zeroizing;

#[cfg(windows)]
fn powershell_exe() -> PathBuf {
    let amb = AmbienteBusca::do_processo();
    interpretador::procurar_no_path("powershell.exe", &amb, &|p| p.exists())
        .or_else(|| interpretador::procurar_no_path("pwsh.exe", &amb, &|p| p.exists()))
        .or_else(|| interpretador::procurar_no_path("powershell", &amb, &|p| p.exists()))
        .expect("powershell.exe deve existir no PATH do sistema")
}

#[cfg(windows)]
fn config_teste() -> ConfigScripts {
    let mut config = ConfigScripts::default();
    config.pastas_permitidas = vec!["scripts".to_string()];
    config.restricoes_ligadas = true;
    let ps = powershell_exe();
    config
        .interpretadores
        .insert("powershell".to_string(), ps.to_string_lossy().to_string());
    config
}

/// Cofre falso: resolve `{{secret:TESTE}}` para um valor inventado e o redige na saída.
struct MockCofreSegredos;

const VALOR_TESTE: &str = "valor-inventado-xyz123";

impl CofreSegredos for MockCofreSegredos {
    fn esta_travado(&self) -> bool {
        false
    }

    fn requisicao<'a>(
        &'a self,
        _pedido: PedidoHttpInterno,
        _modulo_chamador: &'a str,
    ) -> Futuro<'a, Result<RespostaHttpInterna, String>> {
        Box::pin(async { Err("não usado".to_string()) })
    }

    fn redigir(&self, texto: &str) -> String {
        texto.replace(VALOR_TESTE, "[REDIGIDO]")
    }

    fn listar_metadados(&self) -> Vec<MetadadosSegredo> {
        Vec::new()
    }

    fn resolver_valores(
        &self,
        _nomes: &[String],
    ) -> Result<BTreeMap<String, Zeroizing<String>>, String> {
        Ok(BTreeMap::new())
    }

    fn ambiente_com_segredos(
        &self,
        mapa: &BTreeMap<String, String>,
        _modulo_chamador: &str,
    ) -> Result<BTreeMap<String, Zeroizing<String>>, String> {
        Ok(mapa
            .iter()
            .map(|(k, v)| {
                (
                    k.clone(),
                    Zeroizing::new(v.replace("{{secret:TESTE}}", VALOR_TESTE)),
                )
            })
            .collect())
    }

    fn adotar_segredo(
        &self,
        _dono: &str,
        _campo: &str,
        _nome_sugerido: &str,
        _hosts: Vec<String>,
        _valor: Zeroizing<String>,
    ) -> Result<String, String> {
        Err("não usado".to_string())
    }
}

#[test]
fn definicoes_tem_as_duas_tools_com_ids_do_plugin() {
    let defs = tools::definicoes();
    assert_eq!(defs.len(), 2);
    let ids: Vec<&str> = defs.iter().map(|t| t.id.as_str()).collect();
    assert_eq!(ids, vec!["ecosystem_list_scripts", "ecosystem_run_script"]);

    let list = &defs[0];
    assert_eq!(list.modulo, "ai-ecosystem-scripts");
    assert_eq!(list.categoria, "scripts");
    assert_eq!(list.kind, "tool");
    assert_eq!(list.exposicao, "indice");
    assert_eq!(list.efeito, "leitura");
    assert_eq!(list.titulo.as_deref(), Some("List runnable scripts"));
    assert_eq!(
        list.resumo,
        "Lista os scripts do cofre que podem rodar (pastas permitidas e notas #mcp/script)"
    );
    assert!(list
        .descricao
        .contains("Lists the vault scripts that ecosystem_run_script can run"));
    assert_eq!(
        list.schema,
        Some(json!({"type": "object", "properties": {}, "additionalProperties": false}))
    );
    assert!(list.substituta.is_none());

    let run = &defs[1];
    assert_eq!(run.modulo, "ai-ecosystem-scripts");
    assert_eq!(run.categoria, "scripts");
    assert_eq!(run.kind, "tool");
    assert_eq!(run.exposicao, "indice");
    assert_eq!(run.efeito, "externo");
    assert_eq!(run.titulo.as_deref(), Some("Run a vault script"));
    assert_eq!(
        run.resumo,
        "Executa um script do cofre e devolve código de saída, stdout e stderr"
    );
    assert!(run
        .descricao
        .contains("Runs a vault script (Python, Node.js, Bash or PowerShell)"));
    assert!(run.schema.is_some());
    assert!(run.substituta.is_none());
}

#[test]
fn definicoes_run_exige_estrutura_do_schema() {
    let defs = tools::definicoes();
    let run = defs
        .iter()
        .find(|t| t.id == "ecosystem_run_script")
        .unwrap();
    let schema = run.schema.as_ref().unwrap();

    assert_eq!(schema["type"], "object");
    assert_eq!(schema["additionalProperties"], false);

    let props = schema["properties"].as_object().unwrap();
    let chaves_esperadas = [
        "path",
        "script_id",
        "args",
        "cwd",
        "timeoutSeconds",
        "env",
        "language",
        "code",
        "max_chars",
    ];
    for chave in &chaves_esperadas {
        assert!(
            props.contains_key(*chave),
            "Propriedade {} esperada no schema",
            chave
        );
    }
}

#[tokio::test]
async fn list_devolve_caminhos_e_restricoes() {
    let dir = tempfile::tempdir().unwrap();
    let scripts_dir = dir.path().join("scripts");
    std::fs::create_dir_all(&scripts_dir).unwrap();
    std::fs::write(scripts_dir.join("meu_script.ps1"), "Write-Output 1").unwrap();

    let mut config = ConfigScripts::default();
    config.pastas_permitidas = vec!["scripts".to_string()];
    config.restricoes_ligadas = true;

    let servico = ServicoScripts::novo(dir.path().to_path_buf(), config, Arc::new(|| None));
    let resp = servico.chamar("ecosystem_list_scripts", json!({})).await;

    assert_eq!(resp["isError"], false);
    assert_eq!(resp["structuredContent"]["restrictionsOn"], true);
    let scripts = resp["structuredContent"]["scripts"].as_array().unwrap();
    assert_eq!(scripts.len(), 1);
    assert_eq!(scripts[0], "scripts/meu_script.ps1");
    let texto = resp["content"][0]["text"].as_str().unwrap();
    assert_eq!(texto, "scripts/meu_script.ps1");
}

#[tokio::test]
async fn list_sem_scripts_orienta() {
    let dir = tempfile::tempdir().unwrap();
    let mut config = ConfigScripts::default();
    config.pastas_permitidas = vec!["scripts".to_string()];
    config.restricoes_ligadas = true;

    let servico = ServicoScripts::novo(dir.path().to_path_buf(), config, Arc::new(|| None));
    let resp = servico.chamar("ecosystem_list_scripts", json!({})).await;

    assert_eq!(resp["isError"], false);
    assert_eq!(resp["structuredContent"]["restrictionsOn"], true);
    assert_eq!(
        resp["structuredContent"]["scripts"]
            .as_array()
            .unwrap()
            .len(),
        0
    );
    let texto = resp["content"][0]["text"].as_str().unwrap();
    assert_eq!(
        texto,
        "Nenhum script disponível. Acrescente uma pasta em Configurações > Scripts > Pastas permitidas."
    );
}

#[tokio::test]
#[cfg(windows)]
async fn run_script_permitido_devolve_formato_do_plugin() {
    let dir = tempfile::tempdir().unwrap();
    let scripts_dir = dir.path().join("scripts");
    std::fs::create_dir_all(&scripts_dir).unwrap();
    std::fs::write(scripts_dir.join("ola.ps1"), "Write-Output 'Ola mundo'").unwrap();

    let config = config_teste();
    let servico = ServicoScripts::novo(dir.path().to_path_buf(), config, Arc::new(|| None));
    let resp = servico
        .chamar("ecosystem_run_script", json!({"path": "scripts/ola.ps1"}))
        .await;

    assert_eq!(resp["isError"], false);
    assert_eq!(resp["structuredContent"]["exitCode"], 0);
    assert_eq!(resp["structuredContent"]["killed"], false);
    assert_eq!(resp["structuredContent"]["truncated"], false);

    let texto = resp["content"][0]["text"].as_str().unwrap();
    assert!(texto.starts_with("Exit code: 0\nKilled: no\nDuration: "));
    assert!(texto.contains("\n\nstdout:\nOla mundo"));
    assert!(texto.contains("\n\nstderr:\n(empty)"));
}

#[tokio::test]
#[cfg(windows)]
async fn run_script_com_codigo_diferente_de_zero_marca_erro() {
    let dir = tempfile::tempdir().unwrap();
    let scripts_dir = dir.path().join("scripts");
    std::fs::create_dir_all(&scripts_dir).unwrap();
    std::fs::write(
        scripts_dir.join("falha.ps1"),
        "[Console]::Error.WriteLine('falhou feio')\nexit 42",
    )
    .unwrap();

    let config = config_teste();
    let servico = ServicoScripts::novo(dir.path().to_path_buf(), config, Arc::new(|| None));
    let resp = servico
        .chamar("ecosystem_run_script", json!({"path": "scripts/falha.ps1"}))
        .await;

    assert_eq!(resp["isError"], true);
    assert_eq!(resp["structuredContent"]["exitCode"], 42);
    let texto = resp["content"][0]["text"].as_str().unwrap();
    assert!(texto.starts_with("Exit code: 42\nKilled: no"));
    assert!(texto.contains("falhou feio"));
}

#[tokio::test]
async fn run_fora_das_pastas_e_recusado_com_motivo() {
    let dir = tempfile::tempdir().unwrap();
    let proibida = dir.path().join("proibida");
    std::fs::create_dir_all(&proibida).unwrap();
    std::fs::write(proibida.join("teste.ps1"), "Write-Output 1").unwrap();

    let mut config = ConfigScripts::default();
    config.pastas_permitidas = vec!["scripts".to_string()];
    config.restricoes_ligadas = true;

    let servico = ServicoScripts::novo(dir.path().to_path_buf(), config, Arc::new(|| None));
    let resp = servico
        .chamar(
            "ecosystem_run_script",
            json!({"path": "proibida/teste.ps1"}),
        )
        .await;

    assert_eq!(resp["isError"], true);
    assert_eq!(resp["structuredContent"]["refused"], "path-not-allowed");
    let texto = resp["content"][0]["text"].as_str().unwrap();
    assert!(texto.contains("Script recusado (path-not-allowed):"));
    assert!(texto.contains(
        "Só rodam scripts das pastas permitidas ou declarados por notas #mcp/script (veja ecosystem_list_scripts);"
    ));
}

#[tokio::test]
async fn run_inline_recusado_com_restricoes() {
    let dir = tempfile::tempdir().unwrap();
    let mut config = ConfigScripts::default();
    config.restricoes_ligadas = true;

    let servico = ServicoScripts::novo(dir.path().to_path_buf(), config, Arc::new(|| None));
    let resp = servico
        .chamar(
            "ecosystem_run_script",
            json!({"code": "Write-Output 1", "language": "powershell"}),
        )
        .await;

    assert_eq!(resp["isError"], true);
    assert_eq!(resp["structuredContent"]["refused"], "inline-refused");
    let texto = resp["content"][0]["text"].as_str().unwrap();
    assert!(texto.contains("Script recusado (inline-refused):"));
    assert!(texto.contains("Código inline é recusado"));
}

#[tokio::test]
#[cfg(windows)]
async fn run_aceita_sinonimo_caminho() {
    let dir = tempfile::tempdir().unwrap();
    let scripts_dir = dir.path().join("scripts");
    std::fs::create_dir_all(&scripts_dir).unwrap();
    std::fs::write(scripts_dir.join("ola.ps1"), "Write-Output 'sinonimo ok'").unwrap();

    let config = config_teste();
    let servico = ServicoScripts::novo(dir.path().to_path_buf(), config, Arc::new(|| None));
    let resp = servico
        .chamar(
            "ecosystem_run_script",
            json!({"caminho": "scripts/ola.ps1"}),
        )
        .await;

    assert_eq!(resp["isError"], false);
    assert_eq!(resp["structuredContent"]["exitCode"], 0);
    let texto = resp["content"][0]["text"].as_str().unwrap();
    assert!(texto.contains("sinonimo ok"));
}

#[tokio::test]
async fn run_argumentos_invalidos_listam_o_motivo() {
    let dir = tempfile::tempdir().unwrap();
    let config = ConfigScripts::default();
    let servico = ServicoScripts::novo(dir.path().to_path_buf(), config, Arc::new(|| None));

    let resp1 = servico
        .chamar("ecosystem_run_script", json!({"path": 12345}))
        .await;
    assert_eq!(resp1["isError"], true);
    let texto1 = resp1["content"][0]["text"].as_str().unwrap();
    assert!(texto1.starts_with("Argumentos inválidos: "));

    let resp2 = servico
        .chamar(
            "ecosystem_run_script",
            json!({"path": "scripts/a.ps1", "args": "texto"}),
        )
        .await;
    assert_eq!(resp2["isError"], true);
    let texto2 = resp2["content"][0]["text"].as_str().unwrap();
    assert!(texto2.starts_with("Argumentos inválidos: "));
}

#[tokio::test]
async fn run_script_id_nao_existe_mais() {
    let dir = tempfile::tempdir().unwrap();
    let config = ConfigScripts::default();
    let servico = ServicoScripts::novo(dir.path().to_path_buf(), config, Arc::new(|| None));

    let resp = servico
        .chamar("ecosystem_run_script", json!({"script_id": "qualquer_id"}))
        .await;
    assert_eq!(resp["isError"], true);
    let texto = resp["content"][0]["text"].as_str().unwrap();
    assert_eq!(
        texto,
        "Argumentos inválidos: script_id não existe mais (o AI Scripts saiu da suíte); passe path."
    );
}

#[tokio::test]
async fn run_secret_sem_cofre_recusa() {
    let dir = tempfile::tempdir().unwrap();
    let scripts_dir = dir.path().join("scripts");
    std::fs::create_dir_all(&scripts_dir).unwrap();
    std::fs::write(scripts_dir.join("ola.ps1"), "Write-Output 1").unwrap();

    let mut config = ConfigScripts::default();
    config.pastas_permitidas = vec!["scripts".to_string()];
    config.restricoes_ligadas = true;

    let servico = ServicoScripts::novo(dir.path().to_path_buf(), config, Arc::new(|| None));
    let resp = servico
        .chamar(
            "ecosystem_run_script",
            json!({
                "path": "scripts/ola.ps1",
                "env": {"CHAVE": "{{secret:MINHA_CHAVE}}"}
            }),
        )
        .await;

    assert_eq!(resp["isError"], true);
    assert_eq!(resp["structuredContent"]["refused"], "secrets-unavailable");
    let texto = resp["content"][0]["text"].as_str().unwrap();
    assert!(texto.contains("Script recusado (secrets-unavailable):"));
}

#[tokio::test]
#[cfg(windows)]
async fn run_secret_no_env_chega_ao_processo_e_nao_vaza_na_saida() {
    let dir = tempfile::tempdir().unwrap();
    let scripts_dir = dir.path().join("scripts");
    std::fs::create_dir_all(&scripts_dir).unwrap();
    std::fs::write(
        scripts_dir.join("segredo.ps1"),
        "Write-Output \"tamanho=$($env:MINHA_VAR.Length) valor=$env:MINHA_VAR\"",
    )
    .unwrap();

    let servico = ServicoScripts::novo(
        dir.path().to_path_buf(),
        config_teste(),
        Arc::new(|| Some(Arc::new(MockCofreSegredos) as Arc<dyn CofreSegredos>)),
    );
    let resp = servico
        .chamar(
            "ecosystem_run_script",
            json!({
                "path": "scripts/segredo.ps1",
                "env": {"MINHA_VAR": "{{secret:TESTE}}"}
            }),
        )
        .await;

    assert_eq!(resp["isError"], false, "{resp}");
    let texto = resp["content"][0]["text"].as_str().unwrap();
    assert!(
        texto.contains(&format!("tamanho={}", VALOR_TESTE.len())),
        "{texto}"
    );
    assert!(!texto.contains(VALOR_TESTE), "{texto}");
    assert!(texto.contains("[REDIGIDO]"), "{texto}");
}

#[tokio::test]
#[cfg(windows)]
async fn run_saida_longa_e_cortada_e_guarda_arquivo() {
    let dir = tempfile::tempdir().unwrap();
    let scripts_dir = dir.path().join("scripts");
    std::fs::create_dir_all(&scripts_dir).unwrap();
    std::fs::write(
        scripts_dir.join("longo.ps1"),
        "1..200 | ForEach-Object { Write-Output \"Linha $_ de texto longo para estourar o limite max_chars\" }",
    )
    .unwrap();

    let config = config_teste();
    let servico = ServicoScripts::novo(dir.path().to_path_buf(), config, Arc::new(|| None));
    let resp = servico
        .chamar(
            "ecosystem_run_script",
            json!({
                "path": "scripts/longo.ps1",
                "max_chars": 200
            }),
        )
        .await;

    assert_eq!(resp["isError"], false);
    assert_eq!(resp["structuredContent"]["truncated"], true);
    assert!(resp["structuredContent"]["stdout_file"].is_string());

    let arquivo_path = resp["structuredContent"]["stdout_file"].as_str().unwrap();
    assert!(Path::new(arquivo_path).is_file());

    let texto = resp["content"][0]["text"].as_str().unwrap();
    assert!(texto.contains("characters omitted; full output in "));
}

#[test]
fn declarados_cache_e_invalidacao() {
    let dir = tempfile::tempdir().unwrap();
    let nota1 = dir.path().join("Nota 1.md");
    std::fs::write(
        &nota1,
        "---\ntags:\n  - mcp/script\nscript: scripts/um.ps1\n---\nCorpo",
    )
    .unwrap();

    let config = ConfigScripts::default();
    let servico = ServicoScripts::novo(dir.path().to_path_buf(), config, Arc::new(|| None));

    let decl1 = servico.declarados();
    assert_eq!(decl1, vec!["scripts/um.ps1".to_string()]);

    let nota2 = dir.path().join("Nota 2.md");
    std::fs::write(
        &nota2,
        "---\ntags:\n  - mcp/script\nscript: scripts/dois.ps1\n---\nCorpo",
    )
    .unwrap();

    let decl2 = servico.declarados();
    assert_eq!(decl2, vec!["scripts/um.ps1".to_string()]);

    servico.invalidar_declarados();

    let decl3 = servico.declarados();
    assert_eq!(
        decl3,
        vec!["scripts/dois.ps1".to_string(), "scripts/um.ps1".to_string()]
    );

    let listados: Vec<ScriptListado> = servico.listar();
    assert_eq!(listados.len(), 0);
}
