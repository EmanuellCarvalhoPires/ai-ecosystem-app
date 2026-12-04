//! Testes de integração de AIE-227: motor do Git, askpass sem vazamento, aliases, arquivos
//! sensíveis e as 16 tools de git local com repositórios temporários e remoto bare `file://`.

use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::Arc;
use std::time::Duration;

use ai_ecosystem_core::compartilhado::ServicosCompartilhados;
use ai_ecosystem_core::mcp::Futuro;
use ai_ecosystem_core::nativos::{ContextoModulo, ModuloNativo};
use ai_ecosystem_core::segredos::{
    CofreSegredos, MetadadosSegredo, PedidoHttpInterno, RespostaHttpInterna,
};
use ai_ecosystem_core::unificacao::EXPOSTAS_PADRAO;
use ai_ecosystem_git::credencial::{
    CredencialGit, SessaoAskpass, VAR_ASKPASS_NONCE, VAR_ASKPASS_PORTA,
};
use ai_ecosystem_git::{ConfigModuloGit, ModuloGit};
use serde_json::{json, Value};
use tempfile::TempDir;
use zeroize::Zeroizing;

fn rodar_git(cwd: &Path, args: &[&str]) -> String {
    let out = Command::new("git")
        .args(args)
        .current_dir(cwd)
        .env("GIT_TERMINAL_PROMPT", "0")
        .output()
        .expect("git deve estar instalado para os testes");
    assert!(
        out.status.success(),
        "git {:?} falhou: {}",
        args,
        String::from_utf8_lossy(&out.stderr)
    );
    String::from_utf8_lossy(&out.stdout).to_string()
}

fn criar_repo_com_commit(pasta: &Path) {
    fs::create_dir_all(pasta).unwrap();
    rodar_git(pasta, &["init", "-b", "main"]);
    rodar_git(pasta, &["config", "user.name", "Teste"]);
    rodar_git(pasta, &["config", "user.email", "teste@exemplo.com"]);
    fs::write(pasta.join("README.md"), "# Projeto\nLinha 2\n").unwrap();
    rodar_git(pasta, &["add", "README.md"]);
    rodar_git(pasta, &["commit", "-m", "commit inicial"]);
}

fn criar_modulo(cofre: &Path, dados: &Path, config: ConfigModuloGit) -> Arc<ModuloGit> {
    let ctx = ContextoModulo {
        pasta_cofre: cofre.to_path_buf(),
        pasta_dados: dados.to_path_buf(),
        pastas_projeto: vec![],
        limite_resposta: 100_000,
        chave: None,
        aprovacoes: None,
        espera_aprovacao: Duration::from_secs(30),
        servicos: ServicosCompartilhados::novo(),
    };
    ModuloGit::abrir_com_config(&ctx, config)
}

#[tokio::test]
async fn catalogo_expoe_29_tools_e_padrao_tem_status_diff_log() {
    let temp = TempDir::new().unwrap();
    let modulo = criar_modulo(temp.path(), temp.path(), ConfigModuloGit::default());
    let tools = modulo.tools();
    assert_eq!(tools.len(), 29);
    assert_eq!(modulo.modulo(), "ai-git-tools");
    assert!(EXPOSTAS_PADRAO.contains(&"git_status"));
    assert!(EXPOSTAS_PADRAO.contains(&"git_diff"));
    assert!(EXPOSTAS_PADRAO.contains(&"git_log"));
}

#[tokio::test]
async fn ciclo_completo_16_tools_locais_e_aliases() {
    let temp = TempDir::new().unwrap();
    let cofre = temp.path().join("cofre");
    let dados = temp.path().join("dados");
    let bare = temp.path().join("remoto.git");
    let repo = temp.path().join("trabalho");
    let clone_dest = temp.path().join("clonado");
    fs::create_dir_all(&cofre).unwrap();
    fs::create_dir_all(&dados).unwrap();
    fs::create_dir_all(&bare).unwrap();

    rodar_git(&bare, &["init", "--bare", "-b", "main"]);
    criar_repo_com_commit(&repo);
    let url_bare = format!("file:///{}", bare.to_string_lossy().replace('\\', "/"));
    rodar_git(&repo, &["remote", "add", "origin", &url_bare]);

    // Cria nota de projeto #dev/projeto para testar resolução por nome de projeto
    let pasta_proj = cofre.join("Projetos").join("MeuApp");
    fs::create_dir_all(&pasta_proj).unwrap();
    fs::write(
        pasta_proj.join("MeuApp.md"),
        format!(
            "---\ntags:\n  - dev/projeto\n---\n# MeuApp\n\n**Clone local:** `{}`\n",
            repo.display()
        ),
    )
    .unwrap();

    let modulo = criar_modulo(
        &cofre,
        &dados,
        ConfigModuloGit {
            permitir_qualquer_pasta: true,
            permitir_url_local_clone: true,
            ..Default::default()
        },
    );

    // 1. git_status usando alias `projeto` em vez de `repo`
    let r = modulo
        .chamar("git_status", json!({ "projeto": "MeuApp", "remoto": true }))
        .await;
    assert_ne!(r.get("isError").and_then(Value::as_bool), Some(true), "{r}");
    assert_eq!(r["structuredContent"]["branch"], "main");
    assert_eq!(r["structuredContent"]["limpo"], true);
    assert_eq!(r["structuredContent"]["principal"], "origin");

    // 2. git_push inicial para remoto bare com definir_upstream
    let r = modulo
        .chamar(
            "git_push",
            json!({ "repo": "MeuApp", "definir_upstream": true }),
        )
        .await;
    assert_ne!(r.get("isError").and_then(Value::as_bool), Some(true), "{r}");
    assert_eq!(r["structuredContent"]["branch"], "main");
    assert_eq!(r["structuredContent"]["upstream_definido"], true);

    // 3. git_clone do remoto bare para pasta nova
    let r = modulo
        .chamar(
            "git_clone",
            json!({ "url": url_bare, "destino": clone_dest.to_string_lossy() }),
        )
        .await;
    assert_ne!(r.get("isError").and_then(Value::as_bool), Some(true), "{r}");
    assert!(clone_dest.join("README.md").is_file());

    // 4. git_checkout criando branch feature/nova
    let r = modulo
        .chamar(
            "git_checkout",
            json!({ "repo": "MeuApp", "branch": "feature/nova", "criar": true, "base": "main" }),
        )
        .await;
    assert_ne!(r.get("isError").and_then(Value::as_bool), Some(true), "{r}");
    assert_eq!(r["structuredContent"]["criada"], true);

    // 5. git_add com arquivo sensível (.env e segredos.enc) bloqueado sem confirmar_sensivel
    fs::write(repo.join(".env"), "API_KEY=123\n").unwrap();
    fs::write(repo.join("segredos.enc"), "cifrado").unwrap();
    fs::write(repo.join("app.txt"), "ola mundo\n").unwrap();
    let r = modulo
        .chamar("git_add", json!({ "repo": "MeuApp", "todos": true }))
        .await;
    assert_eq!(r.get("isError").and_then(Value::as_bool), Some(true), "{r}");
    assert_eq!(r["structuredContent"]["codigo"], "argumento_invalido");
    let sensiveis = r["structuredContent"]["arquivos_sensiveis"]
        .as_array()
        .unwrap();
    assert!(sensiveis.iter().any(|v| v == ".env"));
    assert!(sensiveis.iter().any(|v| v == "segredos.enc"));

    // Remove os arquivos sensíveis e adiciona app.txt usando alias `path`
    fs::remove_file(repo.join(".env")).unwrap();
    fs::remove_file(repo.join("segredos.enc")).unwrap();
    let r = modulo
        .chamar("git_add", json!({ "repo": "MeuApp", "path": "app.txt" }))
        .await;
    assert_ne!(r.get("isError").and_then(Value::as_bool), Some(true), "{r}");

    // 6. git_diff usando sinônimo `cached` para staged
    let r = modulo
        .chamar("git_diff", json!({ "repo": "MeuApp", "alvo": "cached" }))
        .await;
    assert_ne!(r.get("isError").and_then(Value::as_bool), Some(true), "{r}");
    assert_eq!(r["structuredContent"]["alvo"], "staged");
    assert!(r["structuredContent"]["diff"]
        .as_str()
        .unwrap()
        .contains("ola mundo"));

    // 7. git_commit
    let r = modulo
        .chamar(
            "git_commit",
            json!({ "repo": "MeuApp", "mensagem": "feat: adiciona app.txt" }),
        )
        .await;
    assert_ne!(r.get("isError").and_then(Value::as_bool), Some(true), "{r}");
    let hash_feat = r["structuredContent"]["hash"].as_str().unwrap().to_string();

    // 8. git_log + git_blame
    let r = modulo
        .chamar("git_log", json!({ "repo": "MeuApp", "limite": 5 }))
        .await;
    assert_ne!(r.get("isError").and_then(Value::as_bool), Some(true), "{r}");
    assert_eq!(r["structuredContent"]["total"], 2);

    let r = modulo
        .chamar(
            "git_blame",
            json!({ "repo": "MeuApp", "caminho": "app.txt" }),
        )
        .await;
    assert_ne!(r.get("isError").and_then(Value::as_bool), Some(true), "{r}");
    assert_eq!(r["structuredContent"]["linhas"][0]["conteudo"], "ola mundo");

    // 9. git_stash (salvar, listar, mostrar, pop)
    fs::write(repo.join("app.txt"), "alteracao temporaria\n").unwrap();
    let r = modulo
        .chamar(
            "git_stash",
            json!({ "repo": "MeuApp", "acao": "salvar", "mensagem": "wip" }),
        )
        .await;
    assert_eq!(r["structuredContent"]["salvo"], true);
    let r = modulo
        .chamar("git_stash", json!({ "repo": "MeuApp", "acao": "listar" }))
        .await;
    assert_eq!(r["structuredContent"]["total"], 1);
    let r = modulo
        .chamar("git_stash", json!({ "repo": "MeuApp", "acao": "mostrar" }))
        .await;
    assert!(r["structuredContent"]["diff"]
        .as_str()
        .unwrap()
        .contains("alteracao temporaria"));
    let r = modulo
        .chamar("git_stash", json!({ "repo": "MeuApp", "acao": "pop" }))
        .await;
    assert_eq!(r["structuredContent"]["total"], 0);
    // Restaura app.txt para merge limpo
    fs::write(repo.join("app.txt"), "ola mundo\n").unwrap();

    // 10. git_checkout main + git_merge feature/nova
    let r = modulo
        .chamar(
            "git_checkout",
            json!({ "repo": "MeuApp", "branch": "main" }),
        )
        .await;
    assert_ne!(r.get("isError").and_then(Value::as_bool), Some(true), "{r}");
    let r = modulo
        .chamar(
            "git_merge",
            json!({ "repo": "MeuApp", "origem": "feature/nova", "sem_ff": true }),
        )
        .await;
    assert_ne!(r.get("isError").and_then(Value::as_bool), Some(true), "{r}");

    // 11. git_revert do commit da feature
    let r = modulo
        .chamar(
            "git_revert",
            json!({ "repo": "MeuApp", "commit": hash_feat }),
        )
        .await;
    assert_ne!(r.get("isError").and_then(Value::as_bool), Some(true), "{r}");

    // 12. git_tag criar e listar
    let r = modulo
        .chamar(
            "git_tag",
            json!({ "repo": "MeuApp", "acao": "criar", "nome": "v1.0.0", "mensagem": "Release 1.0.0" }),
        )
        .await;
    assert_ne!(r.get("isError").and_then(Value::as_bool), Some(true), "{r}");
    let r = modulo
        .chamar("git_tag", json!({ "repo": "MeuApp", "acao": "listar" }))
        .await;
    assert_eq!(r["structuredContent"]["total"], 1);

    // 13. git_push + git_fetch + git_pull no clone secundário
    let r = modulo.chamar("git_push", json!({ "repo": "MeuApp" })).await;
    assert_ne!(r.get("isError").and_then(Value::as_bool), Some(true), "{r}");
    let r = modulo
        .chamar("git_fetch", json!({ "repo": clone_dest.to_string_lossy() }))
        .await;
    assert_ne!(r.get("isError").and_then(Value::as_bool), Some(true), "{r}");
    let r = modulo
        .chamar("git_pull", json!({ "repo": clone_dest.to_string_lossy() }))
        .await;
    assert_ne!(r.get("isError").and_then(Value::as_bool), Some(true), "{r}");
    assert_eq!(r["structuredContent"]["atualizado"], true);

    // 14. git_branches com remotas=true
    let r = modulo
        .chamar("git_branches", json!({ "repo": "MeuApp", "remotas": true }))
        .await;
    assert_ne!(r.get("isError").and_then(Value::as_bool), Some(true), "{r}");
    assert_eq!(r["structuredContent"]["remoto_vivo"]["ok"], true);
}

#[tokio::test]
async fn git_ausente_retorna_erro_claro_em_portugues() {
    let temp = TempDir::new().unwrap();
    let repo = temp.path().join("repo");
    criar_repo_com_commit(&repo);

    let modulo = criar_modulo(
        temp.path(),
        temp.path(),
        ConfigModuloGit {
            binario_git: Some(PathBuf::from("git-que-nao-existe-9999")),
            permitir_qualquer_pasta: true,
            ..Default::default()
        },
    );

    let r = modulo
        .chamar("git_status", json!({ "repo": repo.to_string_lossy() }))
        .await;
    assert_eq!(r.get("isError").and_then(Value::as_bool), Some(true));
    let txt = r["content"][0]["text"].as_str().unwrap();
    assert!(txt.contains("Git não foi encontrado"), "{txt}");
    assert!(txt.contains("git-scm.com"), "{txt}");
}

struct CofreComTokenFalso {
    token: String,
}

impl CofreSegredos for CofreComTokenFalso {
    fn esta_travado(&self) -> bool {
        false
    }
    fn requisicao<'a>(
        &'a self,
        _pedido: PedidoHttpInterno,
        _modulo_chamador: &'a str,
    ) -> Futuro<'a, Result<RespostaHttpInterna, String>> {
        Box::pin(async { Err("nao usado".to_string()) })
    }
    fn redigir(&self, texto: &str) -> String {
        texto.replace(&self.token, "[oculto]")
    }
    fn listar_metadados(&self) -> Vec<MetadadosSegredo> {
        vec![MetadadosSegredo {
            nome: "GITHUB_TOKEN".to_string(),
            tipo: "token".to_string(),
            hosts: vec!["api.github.com".to_string()],
            descricao: "Token teste".to_string(),
        }]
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
        let mut out = BTreeMap::new();
        for (k, v) in mapa {
            let resolvido = v.replace("{{secret:GITHUB_TOKEN}}", &self.token);
            out.insert(k.clone(), Zeroizing::new(resolvido));
        }
        Ok(out)
    }
    fn adotar_segredo(
        &self,
        _dono: &str,
        _campo: &str,
        _nome_sugerido: &str,
        _hosts: Vec<String>,
        _valor: Zeroizing<String>,
    ) -> Result<String, String> {
        Err("nao usado".to_string())
    }
}

#[tokio::test]
async fn token_do_askpass_nunca_aparece_em_url_config_resposta_ou_erro() {
    let segredo = "ghp_SEGREDO_SUPER_CONFIDENCIAL_XYZ987";
    let temp = TempDir::new().unwrap();
    let repo = temp.path().join("repo");
    criar_repo_com_commit(&repo);
    rodar_git(
        &repo,
        &[
            "remote",
            "add",
            "origin",
            "https://github.com/org/repo-inexistente.git",
        ],
    );

    // 1. Verifica o canal askpass usando o executável `ai-ecosystem-git-askpass` real
    let exe_askpass = PathBuf::from(env!("CARGO_BIN_EXE_ai-ecosystem-git-askpass"));
    let sessao = SessaoAskpass::iniciar(
        CredencialGit {
            usuario: Zeroizing::new("x-access-token".to_string()),
            senha: Zeroizing::new(segredo.to_string()),
        },
        exe_askpass.clone(),
    )
    .await
    .unwrap();

    let saida_askpass = tokio::process::Command::new(&exe_askpass)
        .arg("Password for 'https://github.com':")
        .env(VAR_ASKPASS_PORTA, sessao.porta.to_string())
        .env(VAR_ASKPASS_NONCE, &sessao.nonce)
        .output()
        .await
        .expect("executar ai-ecosystem-git-askpass");
    assert!(saida_askpass.status.success());
    assert_eq!(
        String::from_utf8_lossy(&saida_askpass.stdout).trim(),
        segredo
    );
    drop(sessao);

    // 2. Executa git_status (remoto=true) e uma falha com token injetado no texto, provando
    // que o segredo nunca vaza no .git/config, na resposta nem nos erros.
    let servicos = ServicosCompartilhados::novo();
    servicos.definir_cofre(Some(Arc::new(CofreComTokenFalso {
        token: segredo.to_string(),
    })));
    let ctx = ContextoModulo {
        pasta_cofre: temp.path().to_path_buf(),
        pasta_dados: temp.path().to_path_buf(),
        pastas_projeto: vec![],
        limite_resposta: 100_000,
        chave: None,
        aprovacoes: None,
        espera_aprovacao: Duration::from_secs(30),
        servicos,
    };
    let modulo = ModuloGit::abrir_com_config(
        &ctx,
        ConfigModuloGit {
            permitir_qualquer_pasta: true,
            askpass_exe: Some(exe_askpass),
            ..Default::default()
        },
    );

    let st = modulo
        .chamar(
            "git_status",
            json!({ "repo": repo.to_string_lossy(), "remoto": true }),
        )
        .await;
    let st_texto = st.to_string();
    assert!(!st_texto.contains(segredo), "token vazou em git_status");
    assert_eq!(st["structuredContent"]["secret_configurada"], true);

    let git_config = fs::read_to_string(repo.join(".git").join("config")).unwrap();
    assert!(!git_config.contains(segredo), "token vazou em .git/config");

    // Erro contendo o segredo no argumento/mensagem também é redigido
    let err = modulo
        .chamar(
            "git_log",
            json!({ "repo": repo.to_string_lossy(), "ref": segredo }),
        )
        .await;
    assert!(
        !err.to_string().contains(segredo),
        "token vazou em erro: {err}"
    );
}
