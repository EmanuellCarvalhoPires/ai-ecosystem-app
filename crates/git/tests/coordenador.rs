//! Testes do módulo profundo `CoordenadorGit` (ADR 0030 #6):
//! travas por repositório, debounce de mudanças no cofre, adiamento por `edicao_pendente`,
//! modos `Intervalo` e `AposEdicao`, `pull_ao_abrir`, eventos via `OuvinteEventosGit` e
//! fábrica cacheada de `ExecutorGit`.

use std::fs;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use ai_ecosystem_core::mcp::Futuro;
use ai_ecosystem_core::segredos::{
    CofreSegredos, MetadadosSegredo, PedidoHttpInterno, RespostaHttpInterna,
};
use ai_ecosystem_git::cadastro::{
    clonar_repositorio, salvar_repositorio, ModoSync, PedidoClonarRepositorio,
    RepositorioCadastrado,
};
use ai_ecosystem_git::coordenador::{
    AmbienteGit, ConfigAgendador, CoordenadorGit, OuvinteEventosGit,
};
use ai_ecosystem_git::executor::{ExecutorGit, SinalCancelamento};
use ai_ecosystem_git::sync::{GatilhoSync, RespostaRodadaSync, ResultadoSync};
use tempfile::TempDir;
use zeroize::Zeroizing;

#[derive(Default)]
struct EventosCapturados {
    status_mudou: Vec<String>,
    syncs: Vec<(String, GatilhoSync, ResultadoSync)>,
    conflitos: Vec<(String, Vec<String>)>,
    ambientes: Vec<AmbienteGit>,
    notificacoes: Vec<(String, String)>,
}

#[derive(Default)]
struct OuvinteFake {
    eventos: Mutex<EventosCapturados>,
}

impl OuvinteFake {
    fn snapshot(&self) -> EventosCapturados {
        let g = self.eventos.lock().unwrap();
        EventosCapturados {
            status_mudou: g.status_mudou.clone(),
            syncs: g.syncs.clone(),
            conflitos: g.conflitos.clone(),
            ambientes: g.ambientes.clone(),
            notificacoes: g.notificacoes.clone(),
        }
    }
}

impl OuvinteEventosGit for OuvinteFake {
    fn ao_status_mudou(&self, repositorio_id: &str) {
        self.eventos
            .lock()
            .unwrap()
            .status_mudou
            .push(repositorio_id.to_string());
    }

    fn ao_sync_concluido(&self, repo: &RepositorioCadastrado, resposta: &RespostaRodadaSync) {
        self.eventos.lock().unwrap().syncs.push((
            repo.id.clone(),
            resposta.rodada.gatilho,
            resposta.rodada.resultado,
        ));
    }

    fn ao_conflito_detectado(&self, repo: &RepositorioCadastrado, arquivos: &[String]) {
        self.eventos
            .lock()
            .unwrap()
            .conflitos
            .push((repo.id.clone(), arquivos.to_vec()));
    }

    fn ao_ambiente_atualizado(&self, ambiente: &AmbienteGit) {
        self.eventos
            .lock()
            .unwrap()
            .ambientes
            .push(ambiente.clone());
    }

    fn ao_notificar(&self, titulo: &str, mensagem: &str) {
        self.eventos
            .lock()
            .unwrap()
            .notificacoes
            .push((titulo.to_string(), mensagem.to_string()));
    }
}

struct CofreFake {
    segredo: &'static str,
}

impl CofreSegredos for CofreFake {
    fn esta_travado(&self) -> bool {
        false
    }

    fn requisicao<'a>(
        &'a self,
        _pedido: PedidoHttpInterno,
        _modulo_chamador: &'a str,
    ) -> Futuro<'a, Result<RespostaHttpInterna, String>> {
        Box::pin(async { Err("nao suportado".to_string()) })
    }

    fn redigir(&self, texto: &str) -> String {
        texto.replace(self.segredo, "[REDIGIDO]")
    }

    fn listar_metadados(&self) -> Vec<MetadadosSegredo> {
        Vec::new()
    }

    fn resolver_valores(
        &self,
        _nomes: &[String],
    ) -> Result<std::collections::BTreeMap<String, Zeroizing<String>>, String> {
        Ok(std::collections::BTreeMap::new())
    }

    fn ambiente_com_segredos(
        &self,
        _variaveis: &std::collections::BTreeMap<String, String>,
        _modulo: &str,
    ) -> Result<std::collections::BTreeMap<String, Zeroizing<String>>, String> {
        Ok(std::collections::BTreeMap::new())
    }

    fn adotar_segredo(
        &self,
        _dono: &str,
        _campo: &str,
        _nome_sugerido: &str,
        _hosts: Vec<String>,
        _valor: Zeroizing<String>,
    ) -> Result<String, String> {
        Err("nao suportado".to_string())
    }
}

async fn configurar_usuario_git(git: &ExecutorGit, dir: &Path) {
    git.executar(dir, &["config", "user.name", "Teste Coord"])
        .await
        .unwrap();
    git.executar(dir, &["config", "user.email", "coord@example.com"])
        .await
        .unwrap();
}

async fn criar_bare_e_clone(
    tmp: &TempDir,
    dados: &Path,
    nome_clone: &str,
) -> (ExecutorGit, PathBuf, String, RepositorioCadastrado) {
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
            nome: Some("Cofre Coord".to_string()),
            secret: None,
            branch: Some("main".to_string()),
        },
    )
    .await
    .unwrap();
    configurar_usuario_git(&git, &destino).await;

    (git, seed, url, repo)
}

#[tokio::test]
async fn lock_repo_serializa_mesmo_repo_e_permite_repos_distintos_em_paralelo() {
    let tmp = TempDir::new().unwrap();
    let coord = Arc::new(CoordenadorGit::novo(tmp.path().join("dados")));

    let lock_a1 = coord.lock_repo("repo-a").await;
    let lock_a2 = coord.lock_repo("repo-a").await;
    let lock_b = coord.lock_repo("repo-b").await;

    assert!(Arc::ptr_eq(&lock_a1, &lock_a2));
    assert!(!Arc::ptr_eq(&lock_a1, &lock_b));

    let guarda_a = lock_a1.lock().await;
    assert!(lock_a2.try_lock().is_err());
    // Outro repositório permanece livre enquanto repo-a está travado.
    let guarda_b = lock_b.try_lock();
    assert!(guarda_b.is_ok());
    drop(guarda_b);
    drop(guarda_a);

    assert!(lock_a2.try_lock().is_ok());
}

#[tokio::test]
async fn notificar_mudanca_cofre_aplica_debounce_e_notifica_ouvinte() {
    let tmp = TempDir::new().unwrap();
    let dados = tmp.path().join("dados");
    let (_git, _seed, _url, repo) = criar_bare_e_clone(&tmp, &dados, "cofre").await;

    let coord = CoordenadorGit::com_config(
        dados.clone(),
        ConfigAgendador {
            debounce_cofre: Duration::from_millis(80),
            ..ConfigAgendador::default()
        },
    );
    let ouvinte = OuvinteFake::default();
    let pasta_cofre = Path::new(&repo.pasta);

    let primeiro = coord.notificar_mudanca_cofre(pasta_cofre, &ouvinte).await;
    assert_eq!(primeiro, vec![repo.id.clone()]);

    // Dentro da janela de debounce: deve ser suprimido.
    let suprimido = coord.notificar_mudanca_cofre(pasta_cofre, &ouvinte).await;
    assert!(suprimido.is_empty());

    // Após a janela de debounce: deve disparar novamente.
    tokio::time::sleep(Duration::from_millis(100)).await;
    let terceiro = coord.notificar_mudanca_cofre(pasta_cofre, &ouvinte).await;
    assert_eq!(terceiro, vec![repo.id.clone()]);

    let snap = ouvinte.snapshot();
    assert_eq!(snap.status_mudou, vec![repo.id.clone(), repo.id]);
}

#[tokio::test]
async fn edicao_pendente_adia_ciclo_e_apos_edicao_dispara_apos_janela() {
    let tmp = TempDir::new().unwrap();
    let dados = tmp.path().join("dados");
    let (_git, _seed, _url, mut repo) = criar_bare_e_clone(&tmp, &dados, "cofre").await;

    repo.sync.ativo = true;
    repo.sync.modo = ModoSync::AposEdicao;
    repo.sync.minutos = 1;
    repo = salvar_repositorio(&dados, repo).unwrap();

    let coord = CoordenadorGit::com_config(
        dados.clone(),
        ConfigAgendador {
            debounce_cofre: Duration::from_millis(10),
            unidade_minuto: Duration::from_millis(60),
            ..ConfigAgendador::default()
        },
    );
    let ouvinte = OuvinteFake::default();
    let pasta_cofre = PathBuf::from(&repo.pasta);

    fs::write(pasta_cofre.join("nota.md"), "conteudo novo\n").unwrap();
    let afetados = coord.notificar_mudanca_cofre(&pasta_cofre, &ouvinte).await;
    assert_eq!(afetados, vec![repo.id.clone()]);

    // Antes da janela de silêncio: não sincroniza.
    coord.executar_ciclo_agendador(None, &ouvinte).await;
    assert!(ouvinte.snapshot().syncs.is_empty());

    // Aguarda janela de silêncio, mas marca edição pendente no editor: deve adiar!
    tokio::time::sleep(Duration::from_millis(80)).await;
    coord
        .definir_edicao_pendente("nota.md".to_string(), true)
        .await;
    assert!(coord.tem_edicao_pendente().await);

    coord.executar_ciclo_agendador(None, &ouvinte).await;
    assert!(ouvinte.snapshot().syncs.is_empty());

    // Editor salva e limpa a pendência: próximo ciclo sincroniza com gatilho AposEdicao.
    coord
        .definir_edicao_pendente("nota.md".to_string(), false)
        .await;
    assert!(!coord.tem_edicao_pendente().await);

    coord.executar_ciclo_agendador(None, &ouvinte).await;
    let snap = ouvinte.snapshot();
    assert_eq!(snap.syncs.len(), 1);
    assert_eq!(
        snap.syncs[0],
        (repo.id, GatilhoSync::AposEdicao, ResultadoSync::Ok)
    );
}

#[tokio::test]
async fn pull_ao_abrir_e_agendador_atrasado_e_conflito_emitem_eventos() {
    let tmp = TempDir::new().unwrap();
    let dados = tmp.path().join("dados");
    let (git, seed, _url, mut repo) = criar_bare_e_clone(&tmp, &dados, "local").await;

    // Empurra um commit pelo seed para haver novidade no pull_ao_abrir.
    fs::write(seed.join("remoto.md"), "do remoto\n").unwrap();
    git.executar(&seed, &["add", "remoto.md"]).await.unwrap();
    git.executar(&seed, &["commit", "-m", "commit remoto"])
        .await
        .unwrap();
    git.executar(&seed, &["push", "origin", "main"])
        .await
        .unwrap();

    repo.sync.ativo = true;
    repo.sync.modo = ModoSync::Intervalo;
    repo.sync.minutos = 5;
    repo.sync.pull_ao_abrir = true;
    repo.sync.ultima_rodada_em = None;
    repo = salvar_repositorio(&dados, repo).unwrap();

    let coord = CoordenadorGit::com_config(
        dados.clone(),
        ConfigAgendador {
            atraso_inicial: Duration::from_millis(10),
            intervalo_ciclo: Duration::from_millis(25),
            ..ConfigAgendador::default()
        },
    );
    let ouvinte = OuvinteFake::default();
    let cancelar = SinalCancelamento::novo();

    let c_clone = cancelar.clone();
    let handle = tokio::spawn({
        let coord = Arc::new(coord);
        let ouv = Arc::new(ouvinte);
        let coord_ref = Arc::clone(&coord);
        let ouv_ref = Arc::clone(&ouv);
        async move {
            tokio::select! {
                _ = coord_ref.iniciar_agendador_ate(|| None, ouv_ref.as_ref(), c_clone) => {}
                _ = tokio::time::sleep(Duration::from_secs(5)) => {}
            }
            ouv
        }
    });

    tokio::time::sleep(Duration::from_millis(350)).await;
    cancelar.cancelar();
    let ouvinte = handle.await.unwrap();

    let snap = ouvinte.snapshot();
    assert!(
        snap.syncs.iter().any(|(id, g, r)| id == &repo.id
            && *g == GatilhoSync::Abertura
            && *r == ResultadoSync::Ok),
        "esperado pull_ao_abrir concluído; syncs={:?}",
        snap.syncs
    );
    assert!(
        snap.syncs
            .iter()
            .any(|(id, g, _)| id == &repo.id && *g == GatilhoSync::Intervalo),
        "esperado captura de rodada atrasada em Intervalo; syncs={:?}",
        snap.syncs
    );
    assert!(Path::new(&repo.pasta).join("remoto.md").is_file());

    // Agora provoca conflito no README.md para validar ao_conflito_detectado + ao_notificar.
    fs::write(seed.join("README.md"), "linha remota conflitante\n").unwrap();
    git.executar(&seed, &["add", "README.md"]).await.unwrap();
    git.executar(&seed, &["commit", "-m", "edicao remota"])
        .await
        .unwrap();
    git.executar(&seed, &["push", "origin", "main"])
        .await
        .unwrap();

    fs::write(
        Path::new(&repo.pasta).join("README.md"),
        "linha local conflitante\n",
    )
    .unwrap();

    let coord2 = CoordenadorGit::novo(dados);
    let ouv2 = OuvinteFake::default();
    let resp = coord2
        .rodar_sync_protegido(None, &repo.id, GatilhoSync::Manual, &ouv2)
        .await
        .unwrap();
    assert!(resp.pausado_por_conflito);
    let snap2 = ouv2.snapshot();
    assert_eq!(snap2.conflitos.len(), 1);
    assert_eq!(snap2.conflitos[0].0, repo.id);
    assert!(snap2.conflitos[0].1.contains(&"README.md".to_string()));
    assert_eq!(snap2.notificacoes.len(), 1);
}

#[test]
fn fabrica_executor_cacheia_binario_askpass_e_injeta_cofre() {
    let tmp = TempDir::new().unwrap();
    let base = ExecutorGit::com_binario("/bin/git-custom", None).com_askpass("/bin/askpass-custom");
    let coord = CoordenadorGit::novo(tmp.path().to_path_buf()).com_executor_base(base);

    let ex1 = coord.executor(None);
    let cofre: Arc<dyn CofreSegredos> = Arc::new(CofreFake {
        segredo: "SEGREDO_ULTRA_123",
    });
    let ex2 = coord.executor(Some(cofre));

    assert_eq!(ex1.binario(), Path::new("/bin/git-custom"));
    assert_eq!(ex1.askpass_exe(), Path::new("/bin/askpass-custom"));
    assert_eq!(ex2.binario(), Path::new("/bin/git-custom"));
    assert_eq!(ex2.askpass_exe(), Path::new("/bin/askpass-custom"));

    // Cofre injetado na chamada específica redige segredos no executor devolvido.
    assert_eq!(
        ex1.redigir("tok=SEGREDO_ULTRA_123"),
        "tok=SEGREDO_ULTRA_123"
    );
    assert_eq!(ex2.redigir("tok=SEGREDO_ULTRA_123"), "tok=[REDIGIDO]");

    // Atualização do binário preserva o askpass configurado.
    coord.atualizar_binario_executor(PathBuf::from("/bin/git-novo"));
    let ex3 = coord.executor(None);
    assert_eq!(ex3.binario(), Path::new("/bin/git-novo"));
    assert_eq!(ex3.askpass_exe(), Path::new("/bin/askpass-custom"));
}
