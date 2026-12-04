//! Testes de integração de AIE-233 (Gerenciar repositório: branches, stashes, remotos,
//! .gitignore, links do provedor e apagar repositório preservando arquivos).

use std::fs;
use std::path::Path;

use ai_ecosystem_git::cadastro::{
    carregar_cadastro, salvar_repositorio, ConfigSyncRepo, EstrategiaPull, FiltrosSyncRepo,
    ModoFiltro, ModoSync, ProvedorRepo, RepositorioCadastrado,
};
use ai_ecosystem_git::executor::ExecutorGit;
use ai_ecosystem_git::gerenciar::{
    adicionar_ao_gitignore_gerenciar, adicionar_remoto_gerenciar, apagar_branch_local_gerenciar,
    apagar_repositorio_git, aplicar_stash_gerenciar, calcular_pr_apagar_remota,
    criar_branch_gerenciar, descartar_stash_gerenciar, destino_gitflow_padrao,
    editar_remoto_gerenciar, gerar_links_provedor, ler_gitignore_gerenciar,
    listar_branches_gerenciar, listar_remotos_gerenciar, listar_stashes_gerenciar,
    remover_remoto_gerenciar, salvar_gitignore_gerenciar, trocar_branch_gerenciar,
};
use tempfile::TempDir;

async fn criar_repo_com_commit(dir: &Path) -> ExecutorGit {
    let git = ExecutorGit::padrao(None);
    git.executar(dir, &["init", "-b", "main"]).await.unwrap();
    git.executar(dir, &["config", "user.name", "Teste"])
        .await
        .unwrap();
    git.executar(dir, &["config", "user.email", "teste@exemplo.local"])
        .await
        .unwrap();
    fs::write(dir.join("README.md"), "# Projeto teste\n").unwrap();
    git.executar(dir, &["add", "README.md"]).await.unwrap();
    git.executar(dir, &["commit", "-m", "Commit inicial"])
        .await
        .unwrap();
    git
}

fn repo_cadastrado(id: &str, pasta: &Path) -> RepositorioCadastrado {
    RepositorioCadastrado {
        id: id.to_string(),
        nome: "Projeto Teste".to_string(),
        pasta: pasta.to_string_lossy().into_owned(),
        limitar_a_pasta: false,
        remoto: "origin".to_string(),
        provedor: ProvedorRepo::Github,
        secret: None,
        branch: "main".to_string(),
        estrategia_pull: EstrategiaPull::Merge,
        preparar_tudo_se_vazio: true,
        sync: ConfigSyncRepo {
            ativo: false,
            modo: ModoSync::Intervalo,
            minutos: 10,
            pull_ao_abrir: false,
            fazer_pull: true,
            fazer_push: true,
            ativado_em: None,
            confirmacao: None,
            pausado_por: None,
            ultima_rodada_em: None,
        },
        filtros: FiltrosSyncRepo {
            modo: ModoFiltro::Excluir,
            globs: Vec::new(),
        },
        modelo_mensagem: "backup: {{data}}".to_string(),
        submodulos: false,
        acesso_conferido_em: None,
        marcas: Default::default(),
        blame: Default::default(),
    }
}

#[tokio::test]
async fn branches_listar_criar_trocar_com_stash_e_apagar_local() {
    let tmp = TempDir::new().unwrap();
    let git = criar_repo_com_commit(tmp.path()).await;
    let repo = repo_cadastrado("r1", tmp.path());

    // Cria branch develop e feature/teste
    criar_branch_gerenciar(&git, &repo, "develop", Some("main"), false)
        .await
        .unwrap();
    criar_branch_gerenciar(&git, &repo, "feature/teste", Some("develop"), true)
        .await
        .unwrap();

    let lista = listar_branches_gerenciar(&git, &repo, None).await.unwrap();
    assert_eq!(lista.atual.as_deref(), Some("feature/teste"));
    assert_eq!(lista.locais.len(), 3);
    assert!(lista.locais[0].atual);
    assert!(!lista.eh_projeto_jira);

    // Modifica arquivo e troca para main guardando em stash
    fs::write(tmp.path().join("README.md"), "# Alterado\n").unwrap();
    let troca = trocar_branch_gerenciar(&git, &repo, "main", false, true)
        .await
        .unwrap();
    assert_eq!(troca.branch, "main");
    assert!(troca.stash_criado);

    // Não permite apagar a branch atual
    assert!(apagar_branch_local_gerenciar(&git, &repo, "main", false)
        .await
        .is_err());

    // Apaga branch local feature/teste
    apagar_branch_local_gerenciar(&git, &repo, "feature/teste", false)
        .await
        .unwrap();
    let apos = listar_branches_gerenciar(&git, &repo, None).await.unwrap();
    assert!(!apos.locais.iter().any(|b| b.nome == "feature/teste"));
}

#[tokio::test]
async fn branches_detecta_projeto_jira_e_calcula_destino_gitflow() {
    let tmp_repo = TempDir::new().unwrap();
    let tmp_cofre = TempDir::new().unwrap();
    let git = criar_repo_com_commit(tmp_repo.path()).await;
    let repo = repo_cadastrado("r-jira", tmp_repo.path());

    // Cria nota #dev/projeto no cofre apontando para tmp_repo
    let pasta_proj = tmp_cofre.path().join("Projetos").join("MeuApp");
    fs::create_dir_all(&pasta_proj).unwrap();
    fs::write(
        pasta_proj.join("MeuApp.md"),
        format!(
            "---\ntags:\n  - dev/projeto\n---\n\n# MeuApp\n\n- **Clone local:** `{}`\n",
            tmp_repo.path().display()
        ),
    )
    .unwrap();

    let lista = listar_branches_gerenciar(&git, &repo, Some(tmp_cofre.path()))
        .await
        .unwrap();
    assert!(lista.eh_projeto_jira);
    assert_eq!(lista.nome_projeto_jira.as_deref(), Some("MeuApp"));

    // Gitflow
    let disp = vec!["main".to_string(), "develop".to_string()];
    assert_eq!(destino_gitflow_padrao("feature/AIE-233", &disp), "develop");
    assert_eq!(destino_gitflow_padrao("bugfix/corrigir", &disp), "develop");
    assert_eq!(destino_gitflow_padrao("chore/limpeza", &disp), "develop");
    assert_eq!(destino_gitflow_padrao("hotfix/urgente", &disp), "develop");
    assert_eq!(destino_gitflow_padrao("develop", &disp), "main");

    // Calcula PR para apagar remota com remoto Bitbucket
    adicionar_remoto_gerenciar(
        &git,
        &repo,
        "origin",
        "https://bitbucket.org/equipe/meu-app.git",
    )
    .await
    .unwrap();
    criar_branch_gerenciar(&git, &repo, "develop", None, false)
        .await
        .unwrap();
    let pr = calcular_pr_apagar_remota(&git, &repo, "origin/feature/AIE-233")
        .await
        .unwrap();
    assert_eq!(pr.origem, "feature/AIE-233");
    assert_eq!(pr.destino, "develop");
    assert_eq!(pr.provedor.as_deref(), Some("bitbucket"));
    assert!(pr.pode_abrir_pr);
}

#[tokio::test]
async fn stashes_listar_origem_aplicar_pop_e_descartar() {
    let tmp = TempDir::new().unwrap();
    let git = criar_repo_com_commit(tmp.path()).await;
    let repo = repo_cadastrado("r-stash", tmp.path());

    // Cria stash manual
    fs::write(tmp.path().join("README.md"), "# Stash manual\n").unwrap();
    git.executar(tmp.path(), &["stash", "push", "-m", "rascunho manual"])
        .await
        .unwrap();

    // Cria stash de sync automático
    fs::write(tmp.path().join("README.md"), "# Stash sync\n").unwrap();
    git.executar(tmp.path(), &["stash", "push", "-m", "aie-sync-auto"])
        .await
        .unwrap();

    let lista = listar_stashes_gerenciar(&git, &repo).await.unwrap();
    assert_eq!(lista.stashes.len(), 2);
    assert!(lista.tem_stash_sync_pendente);
    assert!(lista.stashes[0].eh_sync_auto);
    assert_eq!(lista.stashes[0].origem, "Sync automático");
    assert!(lista.stashes[0].arquivos.contains(&"README.md".to_string()));
    assert!(!lista.stashes[1].eh_sync_auto);
    assert_eq!(lista.stashes[1].origem, "Manual");

    // Aplica sem remover (apply) o stash@{0}
    aplicar_stash_gerenciar(&git, &repo, "stash@{0}", false)
        .await
        .unwrap();
    assert_eq!(
        fs::read_to_string(tmp.path().join("README.md"))
            .unwrap()
            .trim(),
        "# Stash sync"
    );
    assert_eq!(
        listar_stashes_gerenciar(&git, &repo)
            .await
            .unwrap()
            .stashes
            .len(),
        2
    );

    // Reverte worktree e descarta stash@{0}
    git.executar(tmp.path(), &["checkout", "--", "README.md"])
        .await
        .unwrap();
    descartar_stash_gerenciar(&git, &repo, "stash@{0}")
        .await
        .unwrap();
    let apos_drop = listar_stashes_gerenciar(&git, &repo).await.unwrap();
    assert_eq!(apos_drop.stashes.len(), 1);
    assert!(!apos_drop.tem_stash_sync_pendente);

    // Pop do último stash (manual)
    aplicar_stash_gerenciar(&git, &repo, "stash@{0}", true)
        .await
        .unwrap();
    assert_eq!(
        fs::read_to_string(tmp.path().join("README.md"))
            .unwrap()
            .trim(),
        "# Stash manual"
    );
    assert!(listar_stashes_gerenciar(&git, &repo)
        .await
        .unwrap()
        .stashes
        .is_empty());
}

#[tokio::test]
async fn remotos_crud_e_links_provedor() {
    let tmp = TempDir::new().unwrap();
    let git = criar_repo_com_commit(tmp.path()).await;
    let repo = repo_cadastrado("r-rem", tmp.path());

    adicionar_remoto_gerenciar(
        &git,
        &repo,
        "origin",
        "https://github.com/dono-teste/repo-teste.git",
    )
    .await
    .unwrap();
    let lista = listar_remotos_gerenciar(&git, &repo).await.unwrap();
    assert_eq!(lista.len(), 1);
    assert!(lista[0].eh_padrao_sync);

    let links_gh = gerar_links_provedor(&git, &repo, Some("docs/guia.md"))
        .await
        .unwrap();
    assert_eq!(links_gh.provedor.as_deref(), Some("github"));
    assert_eq!(
        links_gh.url_arquivo.as_deref(),
        Some("https://github.com/dono-teste/repo-teste/blob/main/docs/guia.md")
    );
    assert_eq!(
        links_gh.url_historico_arquivo.as_deref(),
        Some("https://github.com/dono-teste/repo-teste/commits/main/docs/guia.md")
    );

    editar_remoto_gerenciar(&git, &repo, "origin", "https://bitbucket.org/ws/slug.git")
        .await
        .unwrap();
    let links_bb = gerar_links_provedor(&git, &repo, Some("README.md"))
        .await
        .unwrap();
    assert_eq!(links_bb.provedor.as_deref(), Some("bitbucket"));
    assert_eq!(
        links_bb.url_arquivo.as_deref(),
        Some("https://bitbucket.org/ws/slug/src/main/README.md")
    );

    remover_remoto_gerenciar(&git, &repo, "origin")
        .await
        .unwrap();
    assert!(listar_remotos_gerenciar(&git, &repo)
        .await
        .unwrap()
        .is_empty());
}

#[tokio::test]
async fn gitignore_ler_salvar_preservando_crlf_e_avisar_rastreado() {
    let tmp = TempDir::new().unwrap();
    let git = criar_repo_com_commit(tmp.path()).await;
    let repo = repo_cadastrado("r-gi", tmp.path());

    fs::write(tmp.path().join(".gitignore"), "*.log\r\ntemp/\r\n").unwrap();
    let estado = ler_gitignore_gerenciar(&git, &repo).await.unwrap();
    assert!(estado.existe);

    salvar_gitignore_gerenciar(&git, &repo, "*.log\nnode_modules/\n")
        .await
        .unwrap();
    let bruto = fs::read_to_string(tmp.path().join(".gitignore")).unwrap();
    assert!(bruto.contains("\r\n"), "deve preservar CRLF existente");

    // Arquivo já rastreado (README.md) retorna ja_rastreado = true
    let add_rastr = adicionar_ao_gitignore_gerenciar(&git, &repo, "README.md")
        .await
        .unwrap();
    assert!(add_rastr.adicionado);
    assert!(add_rastr.ja_rastreado);

    // Arquivo não rastreado
    let add_novo = adicionar_ao_gitignore_gerenciar(&git, &repo, "rascunho.tmp")
        .await
        .unwrap();
    assert!(add_novo.adicionado);
    assert!(!add_novo.ja_rastreado);
}

#[tokio::test]
async fn apagar_repositorio_remove_so_ponto_git_preserva_arquivos_e_descadastra() {
    let tmp_dados = TempDir::new().unwrap();
    let tmp_pai = TempDir::new().unwrap();
    let pasta_repo = tmp_pai.path().join("minha-pasta-segura");
    fs::create_dir_all(&pasta_repo).unwrap();
    let _git = criar_repo_com_commit(&pasta_repo).await;
    fs::write(pasta_repo.join("nota-importante.md"), "Conteúdo precioso").unwrap();

    let repo = repo_cadastrado("r-apagar", &pasta_repo);
    salvar_repositorio(tmp_dados.path(), repo).unwrap();

    // Confirmação errada falha e não toca no .git
    assert!(apagar_repositorio_git(tmp_dados.path(), "r-apagar", "nome-errado", false).is_err());
    assert!(pasta_repo.join(".git").exists());

    // Confirmação exata remove só .git, mantém arquivos e descadastra
    let res =
        apagar_repositorio_git(tmp_dados.path(), "r-apagar", "minha-pasta-segura", false).unwrap();
    assert!(res.descadastrado);
    assert!(!pasta_repo.join(".git").exists(), ".git deve ser removido");
    assert_eq!(
        fs::read_to_string(pasta_repo.join("README.md")).unwrap(),
        "# Projeto teste\n"
    );
    assert_eq!(
        fs::read_to_string(pasta_repo.join("nota-importante.md")).unwrap(),
        "Conteúdo precioso"
    );
    assert!(carregar_cadastro(tmp_dados.path()).unwrap().is_empty());
}
