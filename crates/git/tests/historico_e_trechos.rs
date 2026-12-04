//! Testes de integração de AIE-231 e AIE-232 no crate `ai-ecosystem-git`:
//! - Preparação, despreparação e reversão de trecho único (hunk) sem afetar demais trechos.
//! - Histórico de versão por arquivo (estilo OneDrive): `git log --follow` com renomeação,
//!   numeração decrescente (`N.0`..`1.0`), tamanho via `git cat-file`, restauração preservando
//!   BOM/CRLF sem criar commit, salvar cópia e proteção de credencial.
//! - Marcas e blame para o editor CodeMirror 6.

use std::fs;
use std::path::Path;

use ai_ecosystem_git::cadastro::{EstrategiaPull, ProvedorRepo, RepositorioCadastrado};
use ai_ecosystem_git::executor::ExecutorGit;
use ai_ecosystem_git::trechos::{
    aplicar_trecho, blame_arquivo_editor, diff_completo_ui, iniciais_autor, marcas_arquivo_editor,
    AcaoTrecho, ModoDiffUi, TipoMarcaLinha,
};
use ai_ecosystem_git::versoes::{
    arquivos_do_commit_ui, detectar_bom_e_crlf, ler_versao_arquivo_git, listar_commits_ui,
    listar_versoes_arquivo_git, restaurar_arquivo_preservando_formato, reverter_commit_ui,
    salvar_copia_versao_arquivo,
};
use tempfile::TempDir;

async fn criar_repo_teste(pasta: &Path) -> (ExecutorGit, RepositorioCadastrado) {
    let git = ExecutorGit::padrao(None);
    git.executar(pasta, &["init", "-b", "main"])
        .await
        .expect("git init");
    git.executar(pasta, &["config", "user.name", "Eduardo Mendes"])
        .await
        .expect("user.name");
    git.executar(pasta, &["config", "user.email", "eduardo@teste.local"])
        .await
        .expect("user.email");
    let repo = RepositorioCadastrado {
        id: "repo-teste".to_string(),
        nome: "Teste".to_string(),
        pasta: pasta.to_string_lossy().into_owned(),
        limitar_a_pasta: false,
        remoto: "origin".to_string(),
        provedor: ProvedorRepo::Outro,
        secret: None,
        branch: "main".to_string(),
        estrategia_pull: EstrategiaPull::Merge,
        preparar_tudo_se_vazio: true,
        sync: Default::default(),
        filtros: Default::default(),
        modelo_mensagem: "Backup".to_string(),
        submodulos: false,
        acesso_conferido_em: None,
        blame: Default::default(),
        marcas: Default::default(),
    };
    (git, repo)
}

#[tokio::test]
async fn preparar_e_desfazer_trecho_unico_sem_afetar_demais_trechos() {
    let tmp = TempDir::new().unwrap();
    let (git, repo) = criar_repo_teste(tmp.path()).await;

    // Cria arquivo com 20 linhas para gerar 2 hunks bem separados.
    let mut linhas: Vec<String> = (1..=20).map(|i| format!("linha {i}")).collect();
    let caminho = tmp.path().join("notas.md");
    fs::write(&caminho, linhas.join("\n") + "\n").unwrap();
    git.executar(tmp.path(), &["add", "notas.md"])
        .await
        .unwrap();
    git.executar(tmp.path(), &["commit", "-m", "Commit inicial"])
        .await
        .unwrap();

    // Modifica linha 2 (hunk 0) e linha 19 (hunk 1).
    linhas[1] = "linha 2 alterada".to_string();
    linhas[18] = "linha 19 alterada".to_string();
    fs::write(&caminho, linhas.join("\n") + "\n").unwrap();

    let diff_wt = diff_completo_ui(
        &git,
        &repo,
        "notas.md",
        ModoDiffUi::Worktree,
        None,
        None,
        false,
    )
    .await
    .unwrap();
    assert_eq!(diff_wt.trechos.len(), 2, "deve haver 2 trechos separados");

    // 1) Preparar apenas o primeiro trecho (linha 2).
    aplicar_trecho(&git, &repo, &diff_wt.trechos[0].patch, AcaoTrecho::Preparar)
        .await
        .unwrap();

    let diff_staged = diff_completo_ui(
        &git,
        &repo,
        "notas.md",
        ModoDiffUi::Staged,
        None,
        None,
        false,
    )
    .await
    .unwrap();
    assert_eq!(
        diff_staged.trechos.len(),
        1,
        "só o trecho 1 foi para o stage"
    );
    assert!(diff_staged.texto_depois.contains("linha 2 alterada"));
    assert!(!diff_staged.texto_depois.contains("linha 19 alterada"));

    // Na worktree, deve sobrar apenas o segundo trecho (linha 19).
    let diff_wt_depois = diff_completo_ui(
        &git,
        &repo,
        "notas.md",
        ModoDiffUi::Worktree,
        None,
        None,
        false,
    )
    .await
    .unwrap();
    assert_eq!(diff_wt_depois.trechos.len(), 1);
    assert!(diff_wt_depois.trechos[0]
        .patch
        .contains("linha 19 alterada"));

    // 2) Desfazer apenas o segundo trecho na worktree sem mexer no primeiro (que está no stage).
    aplicar_trecho(
        &git,
        &repo,
        &diff_wt_depois.trechos[0].patch,
        AcaoTrecho::Desfazer,
    )
    .await
    .unwrap();

    let conteudo_final = fs::read_to_string(&caminho).unwrap();
    assert!(
        conteudo_final.lines().any(|l| l == "linha 2 alterada"),
        "trecho 1 deve continuar presente: {conteudo_final:?}"
    );
    assert!(
        conteudo_final.lines().any(|l| l == "linha 19"),
        "trecho 2 deve ter sido revertido: {conteudo_final:?}"
    );
    assert!(!conteudo_final.contains("linha 19 alterada"));
}

#[tokio::test]
async fn historico_versao_follow_renomeacao_restaurar_sem_commit_copia_e_credencial() {
    let tmp = TempDir::new().unwrap();
    let (git, repo) = criar_repo_teste(tmp.path()).await;

    // Versão 1.0: arquivo original.
    let arq_v1 = tmp.path().join("projeto.md");
    let corpo_base = "Linha A\nLinha B\nLinha C\nLinha D\nLinha E\n";
    fs::write(&arq_v1, format!("{corpo_base}Conteudo versao 1\n")).unwrap();
    git.executar(tmp.path(), &["add", "projeto.md"])
        .await
        .unwrap();
    git.executar(tmp.path(), &["commit", "-m", "v1"])
        .await
        .unwrap();

    // Versão 2.0: alteração no mesmo nome.
    fs::write(
        &arq_v1,
        format!("{corpo_base}Conteudo versao 2\nLinha extra\n"),
    )
    .unwrap();
    git.executar(tmp.path(), &["add", "projeto.md"])
        .await
        .unwrap();
    git.executar(tmp.path(), &["commit", "-m", "v2"])
        .await
        .unwrap();

    // Versão 3.0: renomeação (git mv) + alteração leve para --follow seguir o histórico.
    git.executar(tmp.path(), &["mv", "projeto.md", "projeto-novo.md"])
        .await
        .unwrap();
    let arq_novo = tmp.path().join("projeto-novo.md");
    fs::write(
        &arq_novo,
        format!("{corpo_base}Conteudo versao 3\nLinha final\n"),
    )
    .unwrap();
    git.executar(tmp.path(), &["add", "projeto-novo.md"])
        .await
        .unwrap();
    git.executar(tmp.path(), &["commit", "-m", "v3 renomeado"])
        .await
        .unwrap();
    // Grava BOM + CRLF no disco antes de restaurar para testar preservação byte a byte (ADR 0011).
    let mut bytes_v3 = vec![0xEF, 0xBB, 0xBF];
    bytes_v3.extend_from_slice(
        b"Linha A\r\nLinha B\r\nLinha C\r\nLinha D\r\nLinha E\r\nConteudo versao 3\r\nLinha final\r\n",
    );
    fs::write(&arq_novo, &bytes_v3).unwrap();

    let pagina = listar_versoes_arquivo_git(&git, tmp.path(), "projeto-novo.md", 0, 50)
        .await
        .unwrap();
    assert_eq!(pagina.total_versoes, 3);
    assert_eq!(pagina.versoes.len(), 3);
    assert!(!pagina.protegido);
    // Numeração decrescente: 3.0, 2.0, 1.0.
    assert_eq!(pagina.versoes[0].versao, "3.0");
    assert!(pagina.versoes[0].eh_atual);
    assert_eq!(pagina.versoes[0].caminho_na_versao, "projeto-novo.md");
    assert_eq!(pagina.versoes[1].versao, "2.0");
    assert!(!pagina.versoes[1].eh_atual);
    assert_eq!(pagina.versoes[1].caminho_na_versao, "projeto.md");
    assert_eq!(pagina.versoes[2].versao, "1.0");
    assert_eq!(pagina.versoes[2].caminho_na_versao, "projeto.md");
    assert!(pagina.versoes[2].tamanho > 0);

    // Ler conteúdo da versão 1.0 (que tinha o nome antigo!).
    let v1 = &pagina.versoes[2];
    let conteudo_v1 = ler_versao_arquivo_git(&git, tmp.path(), &v1.hash, &v1.caminho_na_versao)
        .await
        .unwrap();
    assert_eq!(conteudo_v1, format!("{corpo_base}Conteudo versao 1\n"));

    // Restaurar versão 1.0: preserva BOM e CRLF do arquivo atual e NÃO cria commit.
    let head_antes = git
        .executar(tmp.path(), &["rev-parse", "HEAD"])
        .await
        .unwrap();
    restaurar_arquivo_preservando_formato(&arq_novo, &conteudo_v1).unwrap();
    let head_depois = git
        .executar(tmp.path(), &["rev-parse", "HEAD"])
        .await
        .unwrap();
    assert_eq!(head_antes, head_depois, "restaurar não pode criar commit");

    let bytes_restaurados = fs::read(&arq_novo).unwrap();
    let (tem_bom, tem_crlf) = detectar_bom_e_crlf(&bytes_restaurados);
    assert!(tem_bom, "deve preservar UTF-8 BOM");
    assert!(tem_crlf, "deve preservar CRLF");

    // Salvar uma cópia da versão 1.0 ao lado do arquivo.
    let copia_path = salvar_copia_versao_arquivo(&arq_novo, &v1.versao, &conteudo_v1).unwrap();
    assert_eq!(
        copia_path.file_name().unwrap().to_string_lossy(),
        "projeto-novo (versão 1.0).md"
    );
    assert!(copia_path.exists());

    // Arquivo de credencial deve ser marcado como protegido.
    let env_path = tmp.path().join(".env");
    fs::write(&env_path, "SEGREDO=123\n").unwrap();
    git.executar(tmp.path(), &["add", ".env"]).await.unwrap();
    git.executar(tmp.path(), &["commit", "-m", "env"])
        .await
        .unwrap();
    let pagina_env = listar_versoes_arquivo_git(&git, tmp.path(), ".env", 0, 50)
        .await
        .unwrap();
    assert!(pagina_env.protegido, ".env deve ser protegido");

    // Histórico de commits paginado e arquivos do commit.
    let commits = listar_commits_ui(&git, &repo, 0, 2, None, None, None)
        .await
        .unwrap();
    assert_eq!(commits.commits.len(), 2);
    assert!(commits.tem_mais);

    let arqs_commit = arquivos_do_commit_ui(&git, &repo, &commits.commits[0].hash)
        .await
        .unwrap();
    assert_eq!(arqs_commit.len(), 1);
    assert_eq!(arqs_commit[0].caminho, ".env");

    // Reverter commit cria um commit novo sem apagar o histórico.
    // Primeiro desfaz a alteração local de projeto-novo.md para ter worktree limpa.
    git.executar(tmp.path(), &["checkout", "--", "projeto-novo.md"])
        .await
        .unwrap();
    let rev = reverter_commit_ui(&git, &repo, &commits.commits[0].hash)
        .await
        .unwrap();
    assert_ne!(rev.novo_hash, commits.commits[0].hash);
}

#[tokio::test]
async fn marcas_e_blame_para_editor() {
    let tmp = TempDir::new().unwrap();
    let (git, repo) = criar_repo_teste(tmp.path()).await;

    let arq = tmp.path().join("doc.md");
    fs::write(&arq, "linha 1\nlinha 2\nlinha 3\n").unwrap();
    git.executar(tmp.path(), &["add", "doc.md"]).await.unwrap();
    git.executar(tmp.path(), &["commit", "-m", "Primeiro commit"])
        .await
        .unwrap();

    // Altera linha 2 e adiciona linha 4.
    fs::write(&arq, "linha 1\nlinha 2 editada\nlinha 3\nlinha 4 nova\n").unwrap();

    let marcas = marcas_arquivo_editor(&git, &repo, "doc.md").await.unwrap();
    assert!(marcas
        .marcas
        .iter()
        .any(|m| m.linha == 2 && m.tipo == TipoMarcaLinha::Alterada));
    assert!(marcas
        .marcas
        .iter()
        .any(|m| m.linha == 4 && m.tipo == TipoMarcaLinha::Adicionada));

    let blame = blame_arquivo_editor(&git, &repo, "doc.md").await.unwrap();
    assert_eq!(blame.linhas.len(), 4);
    assert_eq!(blame.linhas[0].iniciais, "EM");
    assert!(!blame.linhas[0].nao_commitada);
    assert!(blame.linhas[1].nao_commitada);
    assert_eq!(blame.linhas[1].data_curta, "+++");
    assert_eq!(iniciais_autor("Eduardo Mendes"), "EM");
}
