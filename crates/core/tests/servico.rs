//! Testes de integração do ciclo de vida do serviço.

use std::collections::BTreeMap;
use std::path::PathBuf;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Weak};
use std::time::Duration;

use ai_ecosystem_core::catalogo::ToolCatalogo;
use ai_ecosystem_core::clientes::{Chave, Clientes};
use ai_ecosystem_core::compartilhado::ServicosCompartilhados;
use ai_ecosystem_core::config::Config;
use ai_ecosystem_core::mcp::Futuro;
use ai_ecosystem_core::nativos::{ContextoModulo, FabricaModulo, ModuloNativo};
use ai_ecosystem_core::segredos::{
    CofreSegredos, MetadadosSegredo, PedidoHttpInterno, RespostaHttpInterna,
};
use ai_ecosystem_core::servico::Servico;
use ai_ecosystem_core::uso::{BancoUso, Chamada};
use ai_ecosystem_core::{descoberta, pastas, ErroNucleo, Resultado};
use chrono::Utc;
use serde_json::{json, Value};
use zeroize::Zeroizing;

const SENHA: &str = "senha-de-teste-1";

/// Pede uma porta livre ao sistema e a solta em seguida.
fn porta_livre() -> u16 {
    let ouvinte = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    ouvinte.local_addr().unwrap().port()
}

/// Diz se alguém aceita conexão na porta em 127.0.0.1.
async fn porta_aceita(porta: u16) -> bool {
    matches!(
        tokio::time::timeout(
            Duration::from_secs(3),
            tokio::net::TcpStream::connect(("127.0.0.1", porta)),
        )
        .await,
        Ok(Ok(_))
    )
}

/// Cria uma pasta de dados e uma pasta de cofre temporárias.
fn pastas_de_teste() -> (tempfile::TempDir, tempfile::TempDir) {
    (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap())
}

fn caminho_config(dados: &tempfile::TempDir) -> PathBuf {
    dados.path().join(pastas::ARQUIVO_CONFIG)
}

#[tokio::test]
async fn primeira_configuracao_abre_porta_e_grava_arquivos() {
    let (dados, cofre) = pastas_de_teste();
    let porta = porta_livre();
    let mut servico = Servico::novo(dados.path().to_path_buf()).unwrap();
    assert!(!servico.estado().configurado);

    servico
        .configurar(cofre.path().to_path_buf(), u32::from(porta), SENHA)
        .await
        .unwrap();

    let estado = servico.estado();
    assert!(estado.configurado);
    assert!(estado.destravado);
    assert_eq!(estado.porta, Some(porta));

    let texto = std::fs::read_to_string(caminho_config(&dados)).unwrap();
    let json: serde_json::Value = serde_json::from_str(&texto).unwrap();
    assert!(json["senha_hash"]
        .as_str()
        .unwrap()
        .starts_with("$argon2id$"));
    assert!(!texto.contains(SENHA));

    let descoberto = descoberta::ler(dados.path()).unwrap().unwrap();
    assert_eq!(descoberto.porta, porta);
    assert_eq!(descoberto.pid, std::process::id());

    let corpo: serde_json::Value = reqwest::get(format!("http://127.0.0.1:{porta}/saude"))
        .await
        .unwrap()
        .json()
        .await
        .unwrap();
    assert_eq!(corpo["status"], "ok");

    servico.travar().await.unwrap();
}

#[tokio::test]
async fn senha_errada_nao_abre_porta() {
    let (dados, cofre) = pastas_de_teste();
    let porta = porta_livre();
    let mut servico = Servico::novo(dados.path().to_path_buf()).unwrap();
    servico
        .configurar(cofre.path().to_path_buf(), u32::from(porta), SENHA)
        .await
        .unwrap();
    servico.travar().await.unwrap();

    let resultado = servico.destravar("senha-errada-1").await;

    let erro = resultado.unwrap_err();
    assert!(matches!(erro, ErroNucleo::SenhaIncorreta));
    assert_eq!(erro.to_string(), "Senha incorreta. Tente de novo.");
    assert!(!descoberta::caminho(dados.path()).exists());
    assert!(!porta_aceita(porta).await);
}

#[tokio::test]
async fn travar_apaga_descoberta_e_fecha_porta() {
    let (dados, cofre) = pastas_de_teste();
    let porta = porta_livre();
    let mut servico = Servico::novo(dados.path().to_path_buf()).unwrap();
    servico
        .configurar(cofre.path().to_path_buf(), u32::from(porta), SENHA)
        .await
        .unwrap();

    servico.travar().await.unwrap();

    assert!(!descoberta::caminho(dados.path()).exists());
    assert!(!porta_aceita(porta).await);
    let estado = servico.estado();
    assert!(!estado.destravado);
    assert!(estado.configurado);
}

#[tokio::test]
async fn destravar_com_senha_certa_reabre() {
    let (dados, cofre) = pastas_de_teste();
    let porta = porta_livre();
    let mut servico = Servico::novo(dados.path().to_path_buf()).unwrap();
    servico
        .configurar(cofre.path().to_path_buf(), u32::from(porta), SENHA)
        .await
        .unwrap();
    servico.travar().await.unwrap();

    servico.destravar(SENHA).await.unwrap();

    assert!(porta_aceita(porta).await);
    assert!(descoberta::caminho(dados.path()).exists());
    servico.travar().await.unwrap();
}

#[tokio::test]
async fn reabrir_o_app_le_a_configuracao() {
    let (dados, cofre) = pastas_de_teste();
    let porta = porta_livre();
    let mut servico = Servico::novo(dados.path().to_path_buf()).unwrap();
    servico
        .configurar(cofre.path().to_path_buf(), u32::from(porta), SENHA)
        .await
        .unwrap();
    servico.travar().await.unwrap();
    drop(servico);

    let mut reaberto = Servico::novo(dados.path().to_path_buf()).unwrap();

    let estado = reaberto.estado();
    assert!(estado.configurado);
    assert!(!estado.destravado);
    assert_eq!(estado.porta, Some(porta));
    reaberto.destravar(SENHA).await.unwrap();
    assert!(reaberto.esta_destravado());
    reaberto.travar().await.unwrap();
}

#[tokio::test]
async fn porta_em_uso_nao_salva_configuracao() {
    let (dados, cofre) = pastas_de_teste();
    let ocupado = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let porta = ocupado.local_addr().unwrap().port();
    let mut servico = Servico::novo(dados.path().to_path_buf()).unwrap();

    let resultado = servico
        .configurar(cofre.path().to_path_buf(), u32::from(porta), SENHA)
        .await;

    assert!(matches!(resultado, Err(ErroNucleo::PortaEmUso(_))));
    assert!(!caminho_config(&dados).exists());
}

#[tokio::test]
async fn senha_curta_nao_configura() {
    let (dados, cofre) = pastas_de_teste();
    let porta = porta_livre();
    let mut servico = Servico::novo(dados.path().to_path_buf()).unwrap();

    let resultado = servico
        .configurar(cofre.path().to_path_buf(), u32::from(porta), "1234567")
        .await;

    assert!(matches!(resultado, Err(ErroNucleo::SenhaCurta)));
    assert!(!caminho_config(&dados).exists());
    assert!(!porta_aceita(porta).await);
}

#[tokio::test]
async fn pasta_do_cofre_inexistente_nao_configura() {
    let (dados, cofre) = pastas_de_teste();
    let porta = porta_livre();
    let mut servico = Servico::novo(dados.path().to_path_buf()).unwrap();

    let resultado = servico
        .configurar(cofre.path().join("nao-existe"), u32::from(porta), SENHA)
        .await;

    assert!(matches!(
        resultado,
        Err(ErroNucleo::PastaCofreInexistente(_))
    ));
    assert!(!caminho_config(&dados).exists());
}

#[tokio::test]
async fn configurar_duas_vezes_da_erro() {
    let (dados, cofre) = pastas_de_teste();
    let porta = porta_livre();
    let mut servico = Servico::novo(dados.path().to_path_buf()).unwrap();
    servico
        .configurar(cofre.path().to_path_buf(), u32::from(porta), SENHA)
        .await
        .unwrap();

    let resultado = servico
        .configurar(cofre.path().to_path_buf(), u32::from(porta), SENHA)
        .await;

    assert!(matches!(resultado, Err(ErroNucleo::JaConfigurado)));
    servico.travar().await.unwrap();
}

#[test]
fn descoberta_que_sobrou_e_apagada() {
    let (dados, _cofre) = pastas_de_teste();
    descoberta::gravar(dados.path(), &descoberta::ArquivoDescoberta::novo(12345)).unwrap();
    assert!(descoberta::caminho(dados.path()).exists());

    let _servico = Servico::novo(dados.path().to_path_buf()).unwrap();

    assert!(!descoberta::caminho(dados.path()).exists());
}

#[tokio::test]
async fn destravar_limpa_uso_antigo() {
    let (dados, cofre) = pastas_de_teste();
    let porta = porta_livre();
    let mut servico = Servico::novo(dados.path().to_path_buf()).unwrap();
    servico
        .configurar(cofre.path().to_path_buf(), u32::from(porta), SENHA)
        .await
        .unwrap();
    servico.travar().await.unwrap();

    {
        let banco = BancoUso::abrir(&dados.path().join(pastas::ARQUIVO_USO)).unwrap();
        for dias in [100, 1] {
            banco
                .registrar(&Chamada {
                    momento: Utc::now() - chrono::Duration::days(dias),
                    agente: None,
                    sessao: None,
                    tool: "teste".to_string(),
                    destino: "servico".to_string(),
                    duracao_ms: 0,
                    erro: None,
                    bytes_resposta: 0,
                })
                .unwrap();
        }
    }

    servico.destravar(SENHA).await.unwrap();

    assert_eq!(
        BancoUso::abrir(&servico.caminho_banco())
            .unwrap()
            .contar()
            .unwrap(),
        1
    );
    servico.travar().await.unwrap();
}

/// Módulo nativo falso, que só responde o estado.
struct NativoFalso;

impl ModuloNativo for NativoFalso {
    fn modulo(&self) -> &str {
        "ai-vault-search"
    }

    fn tools(&self) -> Vec<ToolCatalogo> {
        Vec::new()
    }

    fn chamar<'a>(&'a self, _tool: &'a str, _args: Value) -> Futuro<'a, Value> {
        Box::pin(async { json!({"content": [], "isError": false}) })
    }

    fn estado(&self) -> Value {
        json!({"pronto": true})
    }
}

/// Fábrica falsa que abre o NativoFalso e guarda uma referência fraca a ele.
struct FabricaQueAbre {
    aberto: std::sync::Mutex<Option<Weak<dyn ModuloNativo>>>,
    contextos: std::sync::Mutex<Vec<ContextoModulo>>,
}

impl FabricaModulo for FabricaQueAbre {
    fn modulo(&self) -> &str {
        "ai-vault-search"
    }

    fn abrir(&self, ctx: &ContextoModulo) -> Resultado<Arc<dyn ModuloNativo>> {
        let nativo: Arc<dyn ModuloNativo> = Arc::new(NativoFalso);
        *self.aberto.lock().unwrap() = Some(Arc::downgrade(&nativo));
        self.contextos.lock().unwrap().push(ctx.clone());
        Ok(nativo)
    }
}

/// Fábrica falsa que sempre falha ao abrir.
struct FabricaQueFalha;

impl FabricaModulo for FabricaQueFalha {
    fn modulo(&self) -> &str {
        "ai-kanban"
    }

    fn abrir(&self, _ctx: &ContextoModulo) -> Resultado<Arc<dyn ModuloNativo>> {
        Err(ErroNucleo::Modulo("banco corrompido".to_string()))
    }
}

#[tokio::test]
async fn fabricas_abrem_ao_destravar_e_soltam_ao_travar() {
    let (dados, cofre) = pastas_de_teste();
    let porta = porta_livre();
    let boa = Arc::new(FabricaQueAbre {
        aberto: std::sync::Mutex::new(None),
        contextos: std::sync::Mutex::new(Vec::new()),
    });
    let fabricas: Vec<Arc<dyn FabricaModulo>> = vec![boa.clone(), Arc::new(FabricaQueFalha)];
    let mut servico = Servico::com_fabricas(dados.path().to_path_buf(), fabricas).unwrap();

    // Travado: uma linha por fábrica, nenhuma aberta.
    servico
        .configurar(cofre.path().to_path_buf(), u32::from(porta), SENHA)
        .await
        .unwrap();
    servico.travar().await.unwrap();
    let travado = servico.estado_nativos();
    assert_eq!(travado.len(), 2);
    assert!(travado.iter().all(|e| !e.aberto && e.erro.is_none()));

    servico.destravar(SENHA).await.unwrap();

    let estados = servico.estado_nativos();
    assert_eq!(estados.len(), 2);
    assert_eq!(estados[0].modulo, "ai-vault-search");
    assert_eq!(estados[0].nome, "AI Vault Search");
    assert!(estados[0].aberto);
    assert_eq!(estados[0].erro, None);
    assert_eq!(estados[0].detalhe, json!({"pronto": true}));
    assert_eq!(estados[1].modulo, "ai-kanban");
    assert!(!estados[1].aberto);
    assert!(estados[1]
        .erro
        .as_deref()
        .unwrap()
        .contains("banco corrompido"));
    assert_eq!(estados[1].detalhe, json!({}));
    assert!(servico
        .porteiro()
        .unwrap()
        .nativo("ai-vault-search")
        .is_some());

    // O contexto levou a pasta do cofre e a pasta de dados.
    let contexto = boa.contextos.lock().unwrap().last().unwrap().clone();
    assert_eq!(contexto.pasta_cofre, cofre.path());
    assert_eq!(contexto.pasta_dados, dados.path());

    let fraco = boa.aberto.lock().unwrap().clone().unwrap();
    assert!(fraco.upgrade().is_some());

    servico.travar().await.unwrap();

    assert!(fraco.upgrade().is_none());
    assert!(servico.estado_nativos().iter().all(|e| !e.aberto));
}

#[tokio::test]
async fn definir_pastas_projeto_grava_e_rele() {
    let (dados, cofre) = pastas_de_teste();
    let porta = porta_livre();
    let mut servico = Servico::novo(dados.path().to_path_buf()).unwrap();
    assert!(matches!(
        servico.pastas_projeto(),
        Err(ErroNucleo::NaoConfigurado)
    ));
    servico
        .configurar(cofre.path().to_path_buf(), u32::from(porta), SENHA)
        .await
        .unwrap();
    assert!(servico.pastas_projeto().unwrap().automatico);

    let definidas = vec![
        dados.path().join("projeto-a"),
        dados.path().join("projeto-b"),
    ];
    let estado = servico
        .definir_pastas_projeto(Some(definidas.clone()))
        .unwrap();

    assert!(!estado.automatico);
    assert_eq!(
        estado.pastas,
        definidas
            .iter()
            .map(|p| p.display().to_string())
            .collect::<Vec<_>>()
    );
    let lida = Config::carregar(dados.path()).unwrap().unwrap();
    assert_eq!(lida.pastas_projeto, Some(definidas));
    assert_eq!(servico.pastas_projeto().unwrap(), estado);

    let voltou = servico.definir_pastas_projeto(None).unwrap();
    assert!(voltou.automatico);
    let lida = Config::carregar(dados.path()).unwrap().unwrap();
    assert_eq!(lida.pastas_projeto, None);
    servico.travar().await.unwrap();
}

#[test]
fn futuros_do_servico_sao_send() {
    fn exige_send<T: Send>(_: &T) {}

    let (dados, cofre) = pastas_de_teste();
    let mut servico = Servico::novo(dados.path().to_path_buf()).unwrap();
    {
        let futuro = servico.destravar("x");
        exige_send(&futuro);
    }
    {
        let futuro = servico.travar();
        exige_send(&futuro);
    }
    {
        let futuro = servico.configurar(cofre.path().to_path_buf(), 28457, SENHA);
        exige_send(&futuro);
    }
    {
        let futuro = servico.trocar_senha(SENHA, "nova-senha-1");
        exige_send(&futuro);
    }
    {
        let futuro = servico.recuperar_senha("AAAA-BBBB", "nova-senha-1");
        exige_send(&futuro);
    }
}

struct NativoComTroca {
    trocas: Arc<AtomicUsize>,
    falhar: bool,
}

impl ModuloNativo for NativoComTroca {
    fn modulo(&self) -> &str {
        "environment-variables"
    }

    fn tools(&self) -> Vec<ToolCatalogo> {
        Vec::new()
    }

    fn chamar<'a>(&'a self, _tool: &'a str, _args: Value) -> Futuro<'a, Value> {
        Box::pin(async { json!({"content": [], "isError": false}) })
    }

    fn estado(&self) -> Value {
        json!({"aberto": true})
    }

    fn trocar_chave(&self, _nova: &Chave) -> Resultado<()> {
        self.trocas.fetch_add(1, Ordering::SeqCst);
        if self.falhar {
            return Err(ErroNucleo::Modulo(
                "falha simulada na troca de chave".into(),
            ));
        }
        Ok(())
    }
}

struct FabricaComFechar {
    trocas: Arc<AtomicUsize>,
    fechamentos: Arc<AtomicUsize>,
    falhar_troca: bool,
}

impl FabricaModulo for FabricaComFechar {
    fn modulo(&self) -> &str {
        "environment-variables"
    }

    fn abrir(&self, _ctx: &ContextoModulo) -> Resultado<Arc<dyn ModuloNativo>> {
        Ok(Arc::new(NativoComTroca {
            trocas: Arc::clone(&self.trocas),
            falhar: self.falhar_troca,
        }))
    }

    fn fechar(&self) {
        self.fechamentos.fetch_add(1, Ordering::SeqCst);
    }
}

#[tokio::test]
async fn trocar_senha_atualiza_autenticacao_tokens_e_nativos() {
    let (dados, cofre) = pastas_de_teste();
    let porta = porta_livre();
    let trocas = Arc::new(AtomicUsize::new(0));
    let fechamentos = Arc::new(AtomicUsize::new(0));
    let fabrica = Arc::new(FabricaComFechar {
        trocas: Arc::clone(&trocas),
        fechamentos: Arc::clone(&fechamentos),
        falhar_troca: false,
    });
    let mut servico = Servico::com_fabricas(dados.path().to_path_buf(), vec![fabrica]).unwrap();
    servico
        .configurar(cofre.path().to_path_buf(), u32::from(porta), SENHA)
        .await
        .unwrap();

    let mut tokens_plugin = BTreeMap::new();
    tokens_plugin.insert("AI-Ecosystem".to_string(), "aie_plugin_123".to_string());
    let token_app = servico
        .emitir_token("Claude Code", "claude-code", &tokens_plugin)
        .unwrap();

    // Valida erros de entrada antes da troca.
    assert!(matches!(
        servico.trocar_senha(SENHA, "curta").await,
        Err(ErroNucleo::SenhaCurta)
    ));
    assert!(matches!(
        servico
            .trocar_senha("senha-errada-1", "nova-senha-valida")
            .await,
        Err(ErroNucleo::SenhaIncorreta)
    ));
    assert_eq!(trocas.load(Ordering::SeqCst), 0);

    // Troca com sucesso.
    let nova_senha = "nova-senha-valida-2";
    servico.trocar_senha(SENHA, nova_senha).await.unwrap();
    assert_eq!(trocas.load(Ordering::SeqCst), 1);

    // Token do plugin continua decifrável na mesma sessão (chave em memória atualizada).
    assert_eq!(
        servico.tokens_plugin_do_agente("claude-code").unwrap(),
        tokens_plugin
    );

    // Ao travar, fechar() da fábrica é chamado.
    servico.travar().await.unwrap();
    assert_eq!(fechamentos.load(Ordering::SeqCst), 1);

    // Trocar senha travado falha.
    assert!(matches!(
        servico.trocar_senha(nova_senha, "outra-senha-123").await,
        Err(ErroNucleo::Travado)
    ));

    // Antiga não destrava; nova destrava.
    assert!(matches!(
        servico.destravar(SENHA).await,
        Err(ErroNucleo::SenhaIncorreta)
    ));
    servico.destravar(nova_senha).await.unwrap();

    // Token do app emitido antes continua autenticando e token do plugin continua abrindo.
    let clientes = Clientes::carregar(dados.path()).unwrap();
    let contexto = clientes
        .autenticar(Some(&format!("Bearer {token_app}")))
        .unwrap();
    assert_eq!(contexto.agente, "claude-code");
    assert_eq!(
        servico.tokens_plugin_do_agente("claude-code").unwrap(),
        tokens_plugin
    );

    servico.travar().await.unwrap();
    assert_eq!(fechamentos.load(Ordering::SeqCst), 2);
}

#[tokio::test]
async fn falha_em_trocar_chave_no_nativo_nao_altera_senha_nem_tokens() {
    let (dados, cofre) = pastas_de_teste();
    let porta = porta_livre();
    let trocas = Arc::new(AtomicUsize::new(0));
    let fechamentos = Arc::new(AtomicUsize::new(0));
    let fabrica = Arc::new(FabricaComFechar {
        trocas: Arc::clone(&trocas),
        fechamentos: Arc::clone(&fechamentos),
        falhar_troca: true,
    });
    let mut servico = Servico::com_fabricas(dados.path().to_path_buf(), vec![fabrica]).unwrap();
    servico
        .configurar(cofre.path().to_path_buf(), u32::from(porta), SENHA)
        .await
        .unwrap();

    let mut tokens_plugin = BTreeMap::new();
    tokens_plugin.insert("AI-Ecosystem".to_string(), "aie_plugin_abc".to_string());
    servico
        .emitir_token("Claude Code", "claude-code", &tokens_plugin)
        .unwrap();

    let err = servico
        .trocar_senha(SENHA, "nova-senha-valida-2")
        .await
        .unwrap_err();
    assert!(matches!(err, ErroNucleo::Modulo(_)));
    assert_eq!(trocas.load(Ordering::SeqCst), 1);

    servico.travar().await.unwrap();
    assert!(matches!(
        servico.destravar("nova-senha-valida-2").await,
        Err(ErroNucleo::SenhaIncorreta)
    ));
    servico.destravar(SENHA).await.unwrap();
    assert_eq!(
        servico.tokens_plugin_do_agente("claude-code").unwrap(),
        tokens_plugin
    );
    servico.travar().await.unwrap();
}

#[tokio::test]
async fn recuperar_senha_exige_travado_descarta_tokens_plugin_e_troca_senha() {
    let (dados, cofre) = pastas_de_teste();
    let porta = porta_livre();
    let mut servico = Servico::novo(dados.path().to_path_buf()).unwrap();
    servico
        .configurar(cofre.path().to_path_buf(), u32::from(porta), SENHA)
        .await
        .unwrap();

    let mut tokens_plugin = BTreeMap::new();
    tokens_plugin.insert("AI-Ecosystem".to_string(), "aie_plugin_1".to_string());
    tokens_plugin.insert("Outro".to_string(), "aie_plugin_2".to_string());
    let token_app = servico
        .emitir_token("Claude Code", "claude-code", &tokens_plugin)
        .unwrap();

    // Destravado dá erro.
    assert!(matches!(
        servico
            .recuperar_senha("CODE-1234", "nova-senha-recuperada")
            .await,
        Err(ErroNucleo::Modulo(_))
    ));

    servico.travar().await.unwrap();

    // Sem recuperador dá erro específico.
    let err_sem = servico
        .recuperar_senha("CODE-1234", "nova-senha-recuperada")
        .await
        .unwrap_err();
    assert!(matches!(err_sem, ErroNucleo::Modulo(ref msg) if msg == "recuperação indisponível"));

    // Define recuperador falso que só aceita código "CODE-CERT".
    let chamadas = Arc::new(AtomicUsize::new(0));
    let chamadas_c = Arc::clone(&chamadas);
    servico.definir_recuperador(Arc::new(move |_pasta, codigo, _nova_chave| {
        chamadas_c.fetch_add(1, Ordering::SeqCst);
        if codigo != "CODE-CERT" {
            return Err(ErroNucleo::Modulo("código inválido".into()));
        }
        Ok(())
    }));

    // Senha curta falha antes de chamar recuperador.
    assert!(matches!(
        servico.recuperar_senha("CODE-CERT", "curta").await,
        Err(ErroNucleo::SenhaCurta)
    ));
    assert_eq!(chamadas.load(Ordering::SeqCst), 0);

    // Código errado falha e não descarta tokens.
    assert!(matches!(
        servico
            .recuperar_senha("CODE-ERRADO", "nova-senha-recuperada")
            .await,
        Err(ErroNucleo::Modulo(_))
    ));
    assert_eq!(chamadas.load(Ordering::SeqCst), 1);

    // Código certo descarta os 2 tokens do plugin e grava a nova senha.
    let descartados = servico
        .recuperar_senha("CODE-CERT", "nova-senha-recuperada")
        .await
        .unwrap();
    assert_eq!(descartados, 2);
    assert_eq!(chamadas.load(Ordering::SeqCst), 2);

    // Senha antiga não funciona; nova destrava.
    assert!(matches!(
        servico.destravar(SENHA).await,
        Err(ErroNucleo::SenhaIncorreta)
    ));
    servico.destravar("nova-senha-recuperada").await.unwrap();

    // Token do app continua válido e tokens do plugin foram descartados.
    let clientes = Clientes::carregar(dados.path()).unwrap();
    assert!(clientes
        .autenticar(Some(&format!("Bearer {token_app}")))
        .is_some());
    assert!(servico
        .tokens_plugin_do_agente("claude-code")
        .unwrap()
        .is_empty());

    servico.travar().await.unwrap();
}

/// Cofre de segredos falso e mínimo, oferecido por um módulo.
struct CofreFalso;

impl CofreSegredos for CofreFalso {
    fn esta_travado(&self) -> bool {
        false
    }
    fn requisicao<'a>(
        &'a self,
        _pedido: PedidoHttpInterno,
        _modulo_chamador: &'a str,
    ) -> Futuro<'a, Result<RespostaHttpInterna, String>> {
        Box::pin(async { Err("sem rede no teste".to_string()) })
    }
    fn redigir(&self, texto: &str) -> String {
        texto.to_string()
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
        _mapa: &BTreeMap<String, String>,
        _modulo_chamador: &str,
    ) -> Result<BTreeMap<String, Zeroizing<String>>, String> {
        Ok(BTreeMap::new())
    }
    fn adotar_segredo(
        &self,
        _dono: &str,
        _campo: &str,
        _nome_sugerido: &str,
        _hosts: Vec<String>,
        _valor: Zeroizing<String>,
    ) -> Result<String, String> {
        Ok("{{secret:FALSO}}".to_string())
    }
}

/// Módulo nativo falso que pode oferecer cofre.
struct NativoQueOferece {
    modulo: &'static str,
    cofre: bool,
}

impl ModuloNativo for NativoQueOferece {
    fn modulo(&self) -> &str {
        self.modulo
    }

    fn tools(&self) -> Vec<ToolCatalogo> {
        Vec::new()
    }

    fn chamar<'a>(&'a self, _tool: &'a str, _args: Value) -> Futuro<'a, Value> {
        Box::pin(async { json!({"content": [], "isError": false}) })
    }

    fn estado(&self) -> Value {
        json!({"pronto": true})
    }

    fn cofre_segredos(&self) -> Option<Arc<dyn CofreSegredos>> {
        self.cofre
            .then(|| Arc::new(CofreFalso) as Arc<dyn CofreSegredos>)
    }
}

/// Fábrica falsa que guarda os serviços compartilhados recebidos no contexto.
struct FabricaGuardaServicos {
    modulo: &'static str,
    cofre: bool,
    servicos: std::sync::Mutex<Option<Arc<ServicosCompartilhados>>>,
}

impl FabricaGuardaServicos {
    fn nova(modulo: &'static str, cofre: bool) -> Arc<Self> {
        Arc::new(FabricaGuardaServicos {
            modulo,
            cofre,
            servicos: std::sync::Mutex::new(None),
        })
    }

    fn servicos(&self) -> Arc<ServicosCompartilhados> {
        self.servicos.lock().unwrap().clone().unwrap()
    }
}

impl FabricaModulo for FabricaGuardaServicos {
    fn modulo(&self) -> &str {
        self.modulo
    }

    fn abrir(&self, ctx: &ContextoModulo) -> Resultado<Arc<dyn ModuloNativo>> {
        *self.servicos.lock().unwrap() = Some(ctx.servicos.clone());
        Ok(Arc::new(NativoQueOferece {
            modulo: self.modulo,
            cofre: self.cofre,
        }))
    }
}

#[tokio::test]
async fn servicos_compartilhados_preenchidos_ao_destravar_e_zerados_ao_travar() {
    let (dados, cofre) = pastas_de_teste();
    let porta = porta_livre();
    let kanban = FabricaGuardaServicos::nova("ai-kanban", false);
    let env = FabricaGuardaServicos::nova("environment-variables", true);
    let fabricas: Vec<Arc<dyn FabricaModulo>> = vec![kanban.clone(), env.clone()];
    let mut servico = Servico::com_fabricas(dados.path().to_path_buf(), fabricas).unwrap();
    servico
        .configurar(cofre.path().to_path_buf(), u32::from(porta), SENHA)
        .await
        .unwrap();

    let servicos = kanban.servicos();
    // Todos os módulos recebem os mesmos serviços.
    assert!(Arc::ptr_eq(&servicos, &env.servicos()));
    assert!(servicos.registro().is_some());
    let cofre_compartilhado = servicos.cofre().expect("cofre do environment-variables");
    assert!(!cofre_compartilhado.esta_travado());
    drop(cofre_compartilhado);

    servico.travar().await.unwrap();

    assert!(servicos.registro().is_none());
    assert!(servicos.cofre().is_none());

    // Ao destravar de novo, os módulos recebem serviços novos, já preenchidos.
    servico.destravar(SENHA).await.unwrap();
    let novos = kanban.servicos();
    assert!(!Arc::ptr_eq(&servicos, &novos));
    assert!(novos.registro().is_some());
    assert!(novos.cofre().is_some());
    servico.travar().await.unwrap();
    assert!(novos.registro().is_none());
}

#[tokio::test]
async fn sem_modulo_que_ofereca_cofre_fica_none() {
    let (dados, cofre) = pastas_de_teste();
    let porta = porta_livre();
    let kanban = FabricaGuardaServicos::nova("ai-kanban", false);
    let mut servico =
        Servico::com_fabricas(dados.path().to_path_buf(), vec![kanban.clone()]).unwrap();
    servico
        .configurar(cofre.path().to_path_buf(), u32::from(porta), SENHA)
        .await
        .unwrap();

    let servicos = kanban.servicos();
    assert!(servicos.registro().is_some());
    assert!(servicos.cofre().is_none());

    servico.travar().await.unwrap();
    assert!(servicos.registro().is_none());
}

#[tokio::test]
async fn recuperar_senha_com_servico_aberto_e_segredos_travados_sincroniza_clientes_em_memoria() {
    let (dados, cofre) = pastas_de_teste();
    let porta = porta_livre();
    let mut servico = Servico::novo(dados.path().to_path_buf()).unwrap();
    servico
        .configurar(cofre.path().to_path_buf(), u32::from(porta), SENHA)
        .await
        .unwrap();

    let mut tokens_plugin = BTreeMap::new();
    tokens_plugin.insert(
        "AI-Ecosystem".to_string(),
        "aie_plugin_sintetico_1".to_string(),
    );
    let token_app = servico
        .emitir_token("Claude Code", "claude-code", &tokens_plugin)
        .unwrap();
    servico.travar().await.unwrap();

    // Simula a abertura real do app após configurado: serviço aberto, segredos travados.
    let mut servico = Servico::novo(dados.path().to_path_buf()).unwrap();
    servico.definir_recuperador(Arc::new(|_pasta, codigo, _chave| {
        if codigo != "CODE-VALIDO" {
            return Err(ErroNucleo::Modulo(
                "O código de recuperação não confere.".into(),
            ));
        }
        Ok(())
    }));
    servico.iniciar_aberto().await.unwrap();
    assert!(servico.esta_destravado());
    assert!(!servico.segredos_destravados());
    assert!(servico.clientes_resumo().unwrap()[0].tem_token_plugin);

    let descartados = servico
        .recuperar_senha("CODE-VALIDO", "nova-senha-sintetica-1")
        .await
        .unwrap();
    assert_eq!(descartados, 1);

    // Em memória, o cliente já reflete que o token do plugin foi descartado, sem precisar reiniciar.
    let resumos = servico.clientes_resumo().unwrap();
    assert_eq!(resumos.len(), 1);
    assert!(!resumos[0].tem_token_plugin);

    // A nova senha libera os segredos e preserva o token do app no disco.
    servico
        .destravar_segredos("nova-senha-sintetica-1")
        .await
        .unwrap();
    let clientes = Clientes::carregar(dados.path()).unwrap();
    assert!(clientes
        .autenticar(Some(&format!("Bearer {token_app}")))
        .is_some());

    servico.travar().await.unwrap();
}
