//! Testes de integração de AIE-229 (cadastro e painel) e AIE-230 (sync automático)
//! contra repositórios bare locais via `file://` (sem rede real).

use std::fs;
use std::path::Path;

use ai_ecosystem_git::cadastro::{
    carregar_cadastro, clonar_repositorio, conferir_acesso, iniciar_repositorio, obter_repositorio,
    salvar_repositorio, EstrategiaPull, FiltrosSyncRepo, ModoFiltro, ModoSync, PausadoPor,
    PedidoClonarRepositorio, PedidoInitRepositorio, RepositorioCadastrado,
};
use ai_ecosystem_git::executor::ExecutorGit;
use ai_ecosystem_git::painel::{commit_painel, status_painel};
use ai_ecosystem_git::sync::{
    desligar_sync, executar_rodada_sync, gerar_texto_confirmacao_sync, ligar_sync,
    ligar_sync_validado, listar_rodadas, precisa_rodada_atrasada, retomar_sync, GatilhoSync,
    ResultadoSync,
};
use chrono::{Duration, Utc};
use tempfile::TempDir;

async fn configurar_usuario_git(git: &ExecutorGit, dir: &Path) {
    git.executar(dir, &["config", "user.name", "Teste Sync"])
        .await
        .unwrap();
    git.executar(dir, &["config", "user.email", "sync@example.com"])
        .await
        .unwrap();
}

async fn criar_bare_e_clone(
    tmp: &TempDir,
    dados: &Path,
    nome_clone: &str,
) -> (
    ExecutorGit,
    std::path::PathBuf,
    String,
    RepositorioCadastrado,
) {
    let git = ExecutorGit::padrao(None);
    let bare = tmp.path().join("remoto.git");
    let seed = tmp.path().join("seed");
    fs::create_dir_all(&bare).unwrap();
    fs::create_dir_all(&seed).unwrap();

    git.executar(&bare, &["init", "--bare", "-b", "main"])
        .await
        .unwrap();
    git.executar(&seed, &["init", "-b", "main"]).await.unwrap();
    configurar_usuario_git(&git, &seed).await;
    fs::write(seed.join("README.md"), "inicial\n").unwrap();
    git.executar(&seed, &["add", "README.md"]).await.unwrap();
    git.executar(&seed, &["commit", "-m", "commit inicial"])
        .await
        .unwrap();

    let url = format!("file:///{}", bare.to_string_lossy().replace('\\', "/"));
    git.executar(&seed, &["remote", "add", "origin", &url])
        .await
        .unwrap();
    git.executar(&seed, &["push", "-u", "origin", "main"])
        .await
        .unwrap();

    let destino = tmp.path().join(nome_clone);
    let repo = clonar_repositorio(
        &git,
        None,
        dados,
        PedidoClonarRepositorio {
            url: url.clone(),
            pasta_destino: destino.to_string_lossy().to_string(),
            nome: Some("Cofre Teste".to_string()),
            secret: None,
            branch: Some("main".to_string()),
        },
    )
    .await
    .unwrap();
    configurar_usuario_git(&git, &destino).await;

    (git, bare, url, repo)
}

#[tokio::test]
async fn sync_rodada_completa_com_filtros_e_exclusao_de_credenciais() {
    let tmp = TempDir::new().unwrap();
    let dados = tmp.path().join("dados");
    let (git, bare, _url, mut repo) = criar_bare_e_clone(&tmp, &dados, "local").await;

    // Configura filtro para excluir *.tmp e modelo de mensagem com placeholders
    repo.filtros = FiltrosSyncRepo {
        modo: ModoFiltro::Excluir,
        globs: vec!["*.tmp".to_string(), "rascunhos/**".to_string()],
    };
    repo.modelo_mensagem = "Auto {{repositorio}} ({{arquivos}})".to_string();
    repo = salvar_repositorio(&dados, repo).unwrap();

    // Ativa sync com confirmação única
    let texto_conf = gerar_texto_confirmacao_sync(&repo);
    assert!(texto_conf.contains("Cofre Teste"));
    assert!(texto_conf.contains("origin"));
    assert!(texto_conf.contains("main"));
    let repo = ligar_sync(&dados, &repo.id, Some(texto_conf.clone())).unwrap();
    assert!(repo.sync.ativo);
    assert!(repo.sync.ativado_em.is_some());
    assert_eq!(repo.sync.confirmacao.as_deref(), Some(texto_conf.as_str()));

    let pasta = Path::new(&repo.pasta);
    fs::write(pasta.join("nota.md"), "# Nota importante\n").unwrap();
    fs::write(pasta.join("lixo.tmp"), "nao deve ir\n").unwrap();
    fs::create_dir_all(pasta.join("rascunhos")).unwrap();
    fs::write(pasta.join("rascunhos/x.md"), "tambem excluido\n").unwrap();
    fs::write(pasta.join(".env"), "API_KEY=super_secreto_123\n").unwrap();
    fs::write(pasta.join("segredos.enc"), "criptografado").unwrap();

    let resp = executar_rodada_sync(&git, None, &dados, &repo, GatilhoSync::Intervalo)
        .await
        .unwrap();

    assert_eq!(resp.rodada.resultado, ResultadoSync::Ok);
    assert_eq!(resp.rodada.arquivos, 1);
    assert!(resp.rodada.commit.is_some());
    assert!(!resp.pausado_por_conflito);
    assert!(resp.protegidos_ignorados.contains(&".env".to_string()));
    assert!(resp
        .protegidos_ignorados
        .contains(&"segredos.enc".to_string()));

    // Verifica no remoto bare que apenas nota.md foi enviada (nunca .env, segredos.enc ou *.tmp)
    let arquivos_remoto = git
        .executar(&bare, &["ls-tree", "-r", "--name-only", "main"])
        .await
        .unwrap();
    assert!(arquivos_remoto.contains("nota.md"), "{arquivos_remoto}");
    assert!(!arquivos_remoto.contains(".env"), "{arquivos_remoto}");
    assert!(
        !arquivos_remoto.contains("segredos.enc"),
        "{arquivos_remoto}"
    );
    assert!(!arquivos_remoto.contains("lixo.tmp"), "{arquivos_remoto}");
    assert!(
        !arquivos_remoto.contains("rascunhos/x.md"),
        "{arquivos_remoto}"
    );

    // Verifica registro no SQLite
    let rodadas = listar_rodadas(&dados, &repo.id, 10).unwrap();
    assert_eq!(rodadas.len(), 1);
    assert_eq!(rodadas[0].resultado, ResultadoSync::Ok);
    assert_eq!(rodadas[0].gatilho, GatilhoSync::Intervalo);

    // Segunda rodada sem mudanças retorna SemMudancas
    let resp2 = executar_rodada_sync(&git, None, &dados, &repo, GatilhoSync::Manual)
        .await
        .unwrap();
    assert_eq!(resp2.rodada.resultado, ResultadoSync::SemMudancas);

    // Desligar sync revoga a confirmação
    let desligado = desligar_sync(&dados, &repo.id).unwrap();
    assert!(!desligado.sync.ativo);
    assert!(desligado.sync.ativado_em.is_none());
    assert!(desligado.sync.confirmacao.is_none());
}

#[tokio::test]
async fn sync_filtro_incluir_nunca_inclui_credenciais() {
    let tmp = TempDir::new().unwrap();
    let dados = tmp.path().join("dados");
    let (git, bare, _url, mut repo) = criar_bare_e_clone(&tmp, &dados, "local-inc").await;

    repo.filtros = FiltrosSyncRepo {
        modo: ModoFiltro::Incluir,
        globs: vec!["**/*".to_string()],
    };
    repo = salvar_repositorio(&dados, repo).unwrap();

    let pasta = Path::new(&repo.pasta);
    fs::write(pasta.join("ok.md"), "sim\n").unwrap();
    fs::write(pasta.join(".env"), "SEGREDO=xyz\n").unwrap();
    fs::write(pasta.join("chave.pem"), "-----BEGIN KEY-----").unwrap();

    let resp = executar_rodada_sync(&git, None, &dados, &repo, GatilhoSync::Manual)
        .await
        .unwrap();
    assert_eq!(resp.rodada.resultado, ResultadoSync::Ok);
    assert_eq!(resp.rodada.arquivos, 1);

    let arquivos_remoto = git
        .executar(&bare, &["ls-tree", "-r", "--name-only", "main"])
        .await
        .unwrap();
    assert!(arquivos_remoto.contains("ok.md"));
    assert!(!arquivos_remoto.contains(".env"));
    assert!(!arquivos_remoto.contains("chave.pem"));
}

#[tokio::test]
async fn sync_conflito_no_pull_pausa_e_nao_resolve_sozinho() {
    let tmp = TempDir::new().unwrap();
    let dados = tmp.path().join("dados");
    let (git, _bare, url, mut repo) = criar_bare_e_clone(&tmp, &dados, "clone-a").await;
    repo.estrategia_pull = EstrategiaPull::Merge;
    repo = salvar_repositorio(&dados, repo).unwrap();
    let repo = ligar_sync(&dados, &repo.id, None).unwrap();

    // Outro clone envia alteração conflitante na mesma linha de README.md
    let outro = tmp.path().join("clone-b");
    git.executar(tmp.path(), &["clone", &url, &outro.to_string_lossy()])
        .await
        .unwrap();
    configurar_usuario_git(&git, &outro).await;
    fs::write(outro.join("README.md"), "versao do outro PC\n").unwrap();
    git.executar(&outro, &["add", "README.md"]).await.unwrap();
    git.executar(&outro, &["commit", "-m", "alteracao remota"])
        .await
        .unwrap();
    git.executar(&outro, &["push", "origin", "main"])
        .await
        .unwrap();

    // Alteração local conflitante
    let pasta_a = Path::new(&repo.pasta);
    fs::write(pasta_a.join("README.md"), "versao local conflitante\n").unwrap();

    let resp = executar_rodada_sync(&git, None, &dados, &repo, GatilhoSync::Intervalo)
        .await
        .unwrap();
    assert_eq!(resp.rodada.resultado, ResultadoSync::Conflito);
    assert!(resp.pausado_por_conflito);
    assert!(resp.conflitos.contains(&"README.md".to_string()));

    // Cadastro deve estar marcado como pausado por conflito
    let salvo = obter_repositorio(&dados, &repo.id).unwrap();
    assert_eq!(salvo.sync.pausado_por, Some(PausadoPor::Conflito));

    // Arquivo local ainda contém marcadores de conflito (não foi resolvido sozinho)
    let conteudo = fs::read_to_string(pasta_a.join("README.md")).unwrap();
    assert!(conteudo.contains("<<<<<<<"), "{conteudo}");

    // Tentar retomar antes de resolver falha
    assert!(retomar_sync(&git, &dados, &repo.id).await.is_err());

    // Depois que o usuário resolve e commita, retomar funciona
    fs::write(pasta_a.join("README.md"), "versao resolvida pelo usuario\n").unwrap();
    git.executar(pasta_a, &["add", "README.md"]).await.unwrap();
    git.executar(pasta_a, &["commit", "-m", "resolve conflito"])
        .await
        .unwrap();
    let retomado = retomar_sync(&git, &dados, &repo.id).await.unwrap();
    assert_eq!(retomado.sync.pausado_por, None);
}

#[tokio::test]
async fn sync_falha_de_rede_ou_credencial_mantem_commit_local_e_nao_pausa() {
    let tmp = TempDir::new().unwrap();
    let dados = tmp.path().join("dados");
    let (git, _bare, _url, mut repo) = criar_bare_e_clone(&tmp, &dados, "local-falha").await;

    // Simula secret configurada mas cofre indisponível/travado (falha de credencial)
    repo.secret = Some("GITHUB_TOKEN_TESTE".to_string());
    repo = salvar_repositorio(&dados, repo).unwrap();
    let repo = ligar_sync(&dados, &repo.id, None).unwrap();

    let pasta = Path::new(&repo.pasta);
    fs::write(pasta.join("local.md"), "meu trabalho\n").unwrap();

    let resp = executar_rodada_sync(&git, None, &dados, &repo, GatilhoSync::Intervalo)
        .await
        .unwrap();
    assert_eq!(resp.rodada.resultado, ResultadoSync::Falhou);
    assert!(!resp.pausado_por_conflito);
    assert!(
        resp.rodada.commit.is_some(),
        "commit local deve ser mantido"
    );
    let erro = resp.rodada.erro.unwrap_or_default();
    assert!(erro.contains("GITHUB_TOKEN_TESTE"), "{erro}");

    // Commit local continua lá (status limpo e ahead == 1)
    let st = status_painel(&git, &repo).await.unwrap();
    assert!(st.limpo);
    assert_eq!(st.ahead, 1);

    // Sync não foi pausado
    let salvo = obter_repositorio(&dados, &repo.id).unwrap();
    assert_eq!(salvo.sync.pausado_por, None);
}

#[tokio::test]
async fn rodada_atrasada_detectada_corretamente_e_painel_commita() {
    let tmp = TempDir::new().unwrap();
    let dados = tmp.path().join("dados");
    let (git, _bare, _url, mut repo) = criar_bare_e_clone(&tmp, &dados, "local-atraso").await;
    repo.sync.ativo = true;
    repo.sync.modo = ModoSync::Intervalo;
    repo.sync.minutos = 10;
    repo.sync.ultima_rodada_em = Some((Utc::now() - Duration::minutes(15)).to_rfc3339());
    repo = salvar_repositorio(&dados, repo).unwrap();

    assert!(precisa_rodada_atrasada(&repo, Utc::now()));

    repo.sync.ultima_rodada_em = Some((Utc::now() - Duration::minutes(2)).to_rfc3339());
    assert!(!precisa_rodada_atrasada(&repo, Utc::now()));

    // Conferência de acesso e commit pelo painel
    let acesso = conferir_acesso(&git, None, Some(&dados), &repo)
        .await
        .unwrap();
    assert!(acesso.ok);

    let pasta = Path::new(&repo.pasta);
    fs::write(pasta.join("manual.md"), "teste manual\n").unwrap();
    let commit = commit_painel(&git, &repo, "").await.unwrap();
    assert_eq!(commit.arquivos, 1);
    assert!(!commit.hash_curto.is_empty());

    let lista = carregar_cadastro(&dados).unwrap();
    assert_eq!(lista.len(), 1);
}

#[tokio::test]
async fn ligar_sync_validado_exige_remoto_valido_e_acessivel() {
    let tmp = TempDir::new().unwrap();
    let dados = tmp.path().join("dados");
    let git = ExecutorGit::padrao(None);

    // 1. Repositório sem remoto origin não pode ligar sync
    let sem_remoto_pasta = tmp.path().join("sem-remoto");
    let sem_remoto = iniciar_repositorio(
        &git,
        None,
        &dados,
        PedidoInitRepositorio {
            pasta: sem_remoto_pasta.to_string_lossy().to_string(),
            nome: Some("Sem Remoto".to_string()),
            branch_inicial: Some("main".to_string()),
            url_remoto: None,
            secret: None,
        },
    )
    .await
    .unwrap();
    let err_sem = ligar_sync_validado(&git, None, &dados, &sem_remoto.id, None)
        .await
        .unwrap_err();
    assert!(
        err_sem.to_string().contains("Nenhum remoto"),
        "esperava erro de remoto ausente, veio: {err_sem}"
    );
    assert!(
        !obter_repositorio(&dados, &sem_remoto.id)
            .unwrap()
            .sync
            .ativo
    );

    // 2. Repositório com remoto apontando para URL inexistente não pode ligar sync
    let url_quebrada = format!(
        "file:///{}",
        tmp.path()
            .join("nao-existe.git")
            .to_string_lossy()
            .replace('\\', "/")
    );
    git.executar(
        &sem_remoto_pasta,
        &["remote", "add", "origin", &url_quebrada],
    )
    .await
    .unwrap();
    let err_inex = ligar_sync_validado(&git, None, &dados, &sem_remoto.id, None)
        .await
        .unwrap_err();
    assert!(
        err_inex
            .to_string()
            .contains("Não foi possível ligar o sync"),
        "{err_inex}"
    );
    assert!(
        !obter_repositorio(&dados, &sem_remoto.id)
            .unwrap()
            .sync
            .ativo
    );

    // 3. Repositório com remoto bare válido confirma acesso e liga o sync
    let bare = tmp.path().join("valido.git");
    fs::create_dir_all(&bare).unwrap();
    git.executar(&bare, &["init", "--bare", "-b", "main"])
        .await
        .unwrap();
    let url_valida = format!("file:///{}", bare.to_string_lossy().replace('\\', "/"));
    git.executar(
        &sem_remoto_pasta,
        &["remote", "set-url", "origin", &url_valida],
    )
    .await
    .unwrap();

    let ligado = ligar_sync_validado(&git, None, &dados, &sem_remoto.id, None)
        .await
        .unwrap();
    assert!(ligado.sync.ativo);
    assert!(ligado.acesso_conferido_em.is_some());
}
