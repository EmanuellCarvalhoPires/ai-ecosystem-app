//! Serviço de busca: o módulo nativo ai-vault-search.
//!
//! O serviço abre o banco do índice, carrega as notas gravadas (a primeira resposta já sai delas),
//! reconcilia com o disco numa thread, observa o cofre e aquece o cache de documentos. As tools
//! rodam em `spawn_blocking`; nenhuma trava de índice ou de banco atravessa um `.await`.

use std::panic::{catch_unwind, AssertUnwindSafe};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, PoisonError, RwLock};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

use ai_ecosystem_core::catalogo::ToolCatalogo;
use ai_ecosystem_core::erros::{ErroNucleo, Resultado};
use ai_ecosystem_core::mcp::Futuro;
use ai_ecosystem_core::nativos::{ContextoModulo, FabricaModulo, ModuloNativo};
use serde_json::{json, Value};

use crate::cofre::{reconciliar, IndiceCofre};
use crate::conteudo::{arquivo_ref, ArquivoRef, ExtratorConteudo};
use crate::exclusao::{esta_excluida, normalizar_pastas, PASTA_CONFIG};
use crate::externas::{EstadoPastaIndexada, PastasIndexadas, ARQUIVO_INDICE_PASTAS};
use crate::formato::error_result;
use crate::observador::Observador;
use crate::persistencia::{BancoIndice, ARQUIVO_INDICE};
use crate::tools::{self, ContextoTools};

pub use crate::observador::{AvisoCofre, MudancaCofre};
pub use crate::tools::MODULO;

/// Tempo máximo que uma chamada espera a primeira reconciliação quando o índice começou vazio.
pub const ESPERA_PRIMEIRA_CARGA: Duration = Duration::from_secs(30);

/// Intervalo entre as conferências de "pronto" enquanto uma chamada espera a primeira carga.
const PASSO_DA_ESPERA: Duration = Duration::from_millis(10);

/// Extensões de documentos que a thread de aquecimento carrega no extrator.
const EXTENSOES_AQUECIDAS: [&str; 3] = ["docx", "pdf", "xlsx"];

/// Estado compartilhado entre o serviço, as threads de fundo e as chamadas das tools.
struct EstadoBusca {
    pasta_cofre: PathBuf,
    indice: Arc<RwLock<IndiceCofre>>,
    banco: Arc<Mutex<BancoIndice>>,
    extrator: Arc<ExtratorConteudo>,
    excluidas: Vec<String>,
    pastas_projeto: Vec<PathBuf>,
    limite_resposta: usize,
    /// Serviços do núcleo; trazem o limite de resposta trocado em execução (AIE-44).
    servicos: Arc<ai_ecosystem_core::compartilhado::ServicosCompartilhados>,
    /// Pastas do computador indexadas para a busca (AIE-9).
    indexadas: Arc<PastasIndexadas>,
    /// A primeira reconciliação terminou.
    pronto: AtomicBool,
    /// As notas gravadas já foram carregadas do banco (a carga roda em segundo plano, para o
    /// desbloqueio do app não esperar por ela).
    carregado: AtomicBool,
    /// O banco não tinha nenhuma nota: as primeiras chamadas esperam a reconciliação. Só vale
    /// depois de `carregado`.
    comecou_vazio: AtomicBool,
    ultima_atualizacao: Mutex<Option<String>>,
    ultima_duracao_ms: Mutex<Option<u64>>,
    erro: Mutex<Option<String>>,
}

fn travar<T>(m: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    m.lock().unwrap_or_else(PoisonError::into_inner)
}

impl EstadoBusca {
    fn guardar_erro(&self, texto: String) {
        *travar(&self.erro) = Some(texto);
    }

    /// Espera a carga das notas gravadas e, se o índice começou vazio, a primeira reconciliação;
    /// no total, até `ESPERA_PRIMEIRA_CARGA`.
    fn esperar_primeira_carga(&self) {
        if self.pronto.load(Ordering::Acquire) {
            return;
        }
        let limite = Instant::now() + ESPERA_PRIMEIRA_CARGA;
        while !self.carregado.load(Ordering::Acquire) && Instant::now() < limite {
            std::thread::sleep(PASSO_DA_ESPERA);
        }
        if !self.comecou_vazio.load(Ordering::Acquire) {
            return;
        }
        while !self.pronto.load(Ordering::Acquire) && Instant::now() < limite {
            std::thread::sleep(PASSO_DA_ESPERA);
        }
    }

    /// Executa a tool com a trava de leitura do índice (solta ao fim da chamada).
    fn executar(&self, tool: &str, args: &Value) -> Value {
        self.esperar_primeira_carga();
        let guarda = self.indice.read().unwrap_or_else(PoisonError::into_inner);
        let redator = self.servicos.redator();
        let pastas_projeto_dinamicas = self.servicos.pastas_projeto();
        let pastas_projeto = pastas_projeto_dinamicas
            .as_deref()
            .unwrap_or(&self.pastas_projeto);
        let ctx = ContextoTools {
            indice: &guarda,
            excluidas: &self.excluidas,
            extrator: &self.extrator,
            pastas_projeto,
            limite_resposta: self
                .servicos
                .limite_resposta()
                .unwrap_or(self.limite_resposta),
            indexadas: Some(&self.indexadas),
            redator: redator.as_ref(),
        };
        tools::executar(tool, args, &ctx)
    }

    /// Reconciliação inicial; marca pronto ao terminar, mesmo se falhar.
    fn reconciliar_inicial(&self) {
        let inicio = Instant::now();
        let resultado = catch_unwind(AssertUnwindSafe(|| {
            reconciliar(&self.indice, Some(&self.banco));
        }));
        match resultado {
            Ok(()) => {
                *travar(&self.ultima_atualizacao) = Some(chrono::Utc::now().to_rfc3339());
                *travar(&self.ultima_duracao_ms) =
                    Some(u64::try_from(inicio.elapsed().as_millis()).unwrap_or(u64::MAX));
            }
            Err(_) => self.guardar_erro("a reconciliação inicial falhou".to_string()),
        }
        self.pronto.store(true, Ordering::Release);
    }

    /// Reconstrói o índice do zero: limpa o banco persistido, zera o índice em memória e relê todo o cofre.
    fn reconstruir(&self) -> Result<(), String> {
        let inicio = Instant::now();
        self.pronto.store(false, Ordering::Release);
        let resultado = catch_unwind(AssertUnwindSafe(|| -> Result<(), String> {
            {
                let mut banco = travar(&self.banco);
                banco.limpar(&self.pasta_cofre)?;
            }
            {
                let mut guarda = self.indice.write().unwrap_or_else(PoisonError::into_inner);
                *guarda = IndiceCofre::novo(self.pasta_cofre.clone());
            }
            reconciliar(&self.indice, Some(&self.banco));
            Ok(())
        }));
        self.pronto.store(true, Ordering::Release);
        match resultado {
            Ok(Ok(())) => {
                *travar(&self.ultima_atualizacao) = Some(chrono::Utc::now().to_rfc3339());
                *travar(&self.ultima_duracao_ms) =
                    Some(u64::try_from(inicio.elapsed().as_millis()).unwrap_or(u64::MAX));
                *travar(&self.erro) = None;
                Ok(())
            }
            Ok(Err(e)) => {
                self.guardar_erro(e.clone());
                Err(e)
            }
            Err(_) => {
                let msg = "a reconstrução do índice falhou".to_string();
                self.guardar_erro(msg.clone());
                Err(msg)
            }
        }
    }

    /// Carrega no extrator os docx, pdf e xlsx do cofre; para quando `parar` vira true.
    fn aquecer(&self, parar: &AtomicBool) {
        let arquivos: Vec<ArquivoRef> = {
            let guarda = self.indice.read().unwrap_or_else(PoisonError::into_inner);
            guarda
                .arquivos()
                .values()
                .filter(|a| EXTENSOES_AQUECIDAS.contains(&a.extensao.as_str()))
                .filter(|a| !esta_excluida(&a.caminho, &self.excluidas))
                .filter_map(|a| arquivo_ref(&self.pasta_cofre.join(&a.caminho)))
                .collect()
        };
        self.extrator.aquecer(&arquivos, parar);
    }
}

/// Pastas fora do índice, do data.json do plugin (chave `pastasForaDoIndice`). Arquivo ausente ou
/// inválido vale lista vazia.
fn ler_excluidas(pasta_cofre: &Path) -> Vec<String> {
    let arquivo = pasta_cofre
        .join(PASTA_CONFIG)
        .join("plugins")
        .join("ai-vault-search")
        .join("data.json");
    let Ok(texto) = std::fs::read_to_string(arquivo) else {
        return Vec::new();
    };
    let Ok(dados) = serde_json::from_str::<Value>(texto.trim_start_matches('\u{feff}')) else {
        return Vec::new();
    };
    normalizar_pastas(dados.get("pastasForaDoIndice").unwrap_or(&Value::Null))
}

/// Pastas indexadas do config.json da pasta de dados (vazio sem config ou com erro de leitura).
fn ler_pastas_indexadas(pasta_dados: &Path) -> Vec<PathBuf> {
    ai_ecosystem_core::config::Config::carregar(pasta_dados)
        .ok()
        .flatten()
        .map(|c| c.pastas_indexadas)
        .unwrap_or_default()
}

/// O módulo nativo ai-vault-search.
pub struct ServicoBusca {
    estado: Arc<EstadoBusca>,
    observador: Arc<Mutex<Option<Observador>>>,
    thread: Mutex<Option<JoinHandle<()>>>,
    parar: Arc<AtomicBool>,
}

impl ServicoBusca {
    /// Abre <pasta_dados>\indice-cofre.sqlite e devolve na hora. Uma thread carrega as notas
    /// gravadas (abre rápido nas chamadas seguintes, que esperam a carga), inicia o observador,
    /// faz a reconciliação inicial e, depois dela, o aquecimento do cache de documentos. As
    /// pastas excluídas vêm do plugin.
    pub fn abrir(ctx: &ContextoModulo) -> Result<ServicoBusca, String> {
        ServicoBusca::abrir_com_aviso(ctx, None)
    }

    /// Como `abrir`, e o observador chama `aviso` depois de cada mudança aplicada ao índice.
    pub fn abrir_com_aviso(
        ctx: &ContextoModulo,
        aviso: Option<AvisoCofre>,
    ) -> Result<ServicoBusca, String> {
        let caminho_banco = ctx.pasta_dados.join(ARQUIVO_INDICE);
        let banco = Arc::new(Mutex::new(BancoIndice::abrir(
            &caminho_banco,
            &ctx.pasta_cofre,
        )?));

        let indice = Arc::new(RwLock::new(IndiceCofre::novo(ctx.pasta_cofre.clone())));
        // As pastas indexadas começam a indexar em segundo plano, cada uma na sua thread,
        // persistindo metadados e texto no banco SQLite FTS5.
        let caminho_pastas = ctx.pasta_dados.join(ARQUIVO_INDICE_PASTAS);
        let indexadas = Arc::new(PastasIndexadas::com_banco(&caminho_pastas)?);
        indexadas.definir(&ler_pastas_indexadas(&ctx.pasta_dados));

        let estado = Arc::new(EstadoBusca {
            pasta_cofre: ctx.pasta_cofre.clone(),
            indice: Arc::clone(&indice),
            banco: Arc::clone(&banco),
            extrator: Arc::new(ExtratorConteudo::novo(Some(Arc::clone(&banco)))),
            excluidas: ler_excluidas(&ctx.pasta_cofre),
            pastas_projeto: ctx.pastas_projeto.clone(),
            limite_resposta: ctx.limite_resposta,
            servicos: Arc::clone(&ctx.servicos),
            indexadas,
            pronto: AtomicBool::new(false),
            carregado: AtomicBool::new(false),
            comecou_vazio: AtomicBool::new(false),
            ultima_atualizacao: Mutex::new(None),
            ultima_duracao_ms: Mutex::new(None),
            erro: Mutex::new(None),
        });
        let parar = Arc::new(AtomicBool::new(false));
        let observador: Arc<Mutex<Option<Observador>>> = Arc::new(Mutex::new(None));

        let para_a_thread = Arc::clone(&estado);
        let parar_da_thread = Arc::clone(&parar);
        let observador_da_thread = Arc::clone(&observador);
        let thread = std::thread::Builder::new()
            .name("busca-reconciliacao".to_string())
            .spawn(move || {
                // Carrega fora da trava do índice (o estado do módulo continua legível) e troca
                // de uma vez. Se as notas gravadas não carregarem, o índice começa vazio e a
                // reconciliação refaz tudo.
                let mut carregado = IndiceCofre::novo(para_a_thread.pasta_cofre.clone());
                let notas = carregado
                    .carregar_do_banco(&travar(&para_a_thread.banco))
                    .unwrap_or(0);
                *para_a_thread
                    .indice
                    .write()
                    .unwrap_or_else(PoisonError::into_inner) = carregado;
                para_a_thread
                    .comecou_vazio
                    .store(notas == 0, Ordering::Release);
                para_a_thread.carregado.store(true, Ordering::Release);

                if parar_da_thread.load(Ordering::Relaxed) {
                    return;
                }
                // O observador entra antes da reconciliação: nenhuma mudança fica sem ser vista.
                let aviso_inicial = aviso.clone();
                match Observador::iniciar_com_aviso(
                    Arc::clone(&para_a_thread.indice),
                    Some(Arc::clone(&para_a_thread.banco)),
                    aviso,
                ) {
                    Ok(o) => {
                        *travar(&observador_da_thread) = Some(o);
                        if parar_da_thread.load(Ordering::Relaxed) {
                            drop(travar(&observador_da_thread).take());
                        }
                    }
                    Err(e) => para_a_thread.guardar_erro(e),
                }

                para_a_thread.reconciliar_inicial();
                if let Some(ref avisar_fim) = aviso_inicial {
                    let _ = catch_unwind(AssertUnwindSafe(|| {
                        avisar_fim(&MudancaCofre {
                            caminhos: vec![],
                            tudo: true,
                        });
                    }));
                }
                if !parar_da_thread.load(Ordering::Relaxed) {
                    para_a_thread.aquecer(&parar_da_thread);
                }
            })
            .map_err(|e| format!("iniciar a thread de reconciliação: {e}"))?;

        Ok(ServicoBusca {
            estado,
            observador,
            thread: Mutex::new(Some(thread)),
            parar,
        })
    }

    /// Executa a tool no thread atual (usado por `chamar` e pelos testes). Se o índice começou
    /// vazio e ainda não está pronto, espera até `ESPERA_PRIMEIRA_CARGA`.
    pub fn chamar_sincrono(&self, tool: &str, args: &Value) -> Value {
        self.estado.executar(tool, args)
    }
}

impl ModuloNativo for ServicoBusca {
    fn modulo(&self) -> &str {
        MODULO
    }

    fn tools(&self) -> Vec<ToolCatalogo> {
        tools::definicoes()
    }

    fn chamar<'a>(&'a self, tool: &'a str, args: Value) -> Futuro<'a, Value> {
        let estado = Arc::clone(&self.estado);
        let tool = tool.to_string();
        Box::pin(async move {
            match tokio::task::spawn_blocking(move || estado.executar(&tool, &args)).await {
                Ok(resultado) => resultado,
                Err(e) => error_result("Erro", &format!("a tool não terminou: {e}")),
            }
        })
    }

    fn estado(&self) -> Value {
        let (notas, arquivos) = {
            let guarda = self
                .estado
                .indice
                .read()
                .unwrap_or_else(PoisonError::into_inner);
            (guarda.notas().count(), guarda.arquivos().len())
        };
        json!({
            "notas": notas,
            "arquivos": arquivos,
            "pronto": self.estado.pronto.load(Ordering::Acquire),
            "ultima_atualizacao": travar(&self.estado.ultima_atualizacao).clone(),
            "ultima_duracao_ms": *travar(&self.estado.ultima_duracao_ms),
            "excluidas": self.estado.excluidas,
            "erro": travar(&self.estado.erro).clone(),
            "pastas_indexadas": self.estado.indexadas.estados(),
        })
    }
}

impl Drop for ServicoBusca {
    fn drop(&mut self) {
        self.parar.store(true, Ordering::Relaxed);
        self.estado.indexadas.parar_todas();
        // Soltar o observador encerra a thread dele e espera ela terminar.
        drop(travar(&self.observador).take());
        if let Some(thread) = travar(&self.thread).take() {
            let _ = thread.join();
        }
    }
}

/// Referência compartilhada ao estado do [`ServicoBusca`] aberto, para o app consultar o índice do
/// cofre fora das tools MCP, e aviso de mudanças no cofre.
#[derive(Default)]
pub struct AlcaBusca {
    atual: RwLock<Option<Arc<EstadoBusca>>>,
    aviso: RwLock<Option<AvisoCofre>>,
}

impl AlcaBusca {
    /// Cria uma nova alça vazia.
    pub fn nova() -> Arc<AlcaBusca> {
        Arc::new(AlcaBusca::default())
    }

    /// Guarda o estado do serviço aberto.
    fn guardar(&self, estado: Arc<EstadoBusca>) {
        *self.atual.write().unwrap_or_else(PoisonError::into_inner) = Some(estado);
    }

    /// Solta o estado do serviço (ao travar ou fechar o app).
    pub fn limpar(&self) {
        *self.atual.write().unwrap_or_else(PoisonError::into_inner) = None;
    }

    /// Há um serviço aberto.
    pub fn aberta(&self) -> bool {
        self.atual
            .read()
            .unwrap_or_else(PoisonError::into_inner)
            .is_some()
    }

    /// Cópia do Arc do estado; a trava da alça é solta ao sair.
    fn estado(&self) -> Option<Arc<EstadoBusca>> {
        self.atual
            .read()
            .unwrap_or_else(PoisonError::into_inner)
            .clone()
    }

    /// Pasta do cofre do serviço aberto.
    pub fn pasta_cofre(&self) -> Option<PathBuf> {
        self.estado().map(|e| e.pasta_cofre.clone())
    }

    /// A primeira reconciliação terminou (falso com a alça fechada).
    pub fn pronto(&self) -> bool {
        self.estado()
            .is_some_and(|e| e.pronto.load(Ordering::Acquire))
    }

    /// Chama `f` com o índice travado para leitura. Espera a primeira carga se o índice começou
    /// vazio. `None` com a alça fechada.
    pub fn ler<T>(&self, f: impl FnOnce(&IndiceCofre) -> T) -> Option<T> {
        let estado = self.estado()?;
        estado.esperar_primeira_carga();
        let guarda = estado.indice.read().unwrap_or_else(PoisonError::into_inner);
        Some(f(&guarda))
    }

    /// Executa uma tool do Vault Search como o MCP faria. `None` com a alça fechada.
    pub fn executar_tool(&self, tool: &str, args: &Value) -> Option<Value> {
        let estado = self.estado()?;
        Some(estado.executar(tool, args))
    }

    /// Busca de notas para a interface (veja [`crate::navegacao::buscar`]). `None` com a alça
    /// fechada.
    pub fn buscar(
        &self,
        consulta: &str,
        limite: usize,
    ) -> Option<Vec<crate::navegacao::ResultadoBusca>> {
        let estado = self.estado()?;
        estado.esperar_primeira_carga();
        let guarda = estado.indice.read().unwrap_or_else(PoisonError::into_inner);
        Some(crate::navegacao::buscar(
            &guarda,
            &estado.excluidas,
            consulta,
            limite,
        ))
    }

    /// Troca as pastas indexadas do índice aberto (as novas indexam em segundo plano). Falso com
    /// a alça fechada: a lista vale no próximo destravar, lida do config.json.
    pub fn definir_pastas_indexadas(&self, pastas: &[PathBuf]) -> bool {
        match self.estado() {
            Some(estado) => {
                estado.indexadas.definir(pastas);
                true
            }
            None => false,
        }
    }

    /// Pede a reindexação de uma pasta indexada. Falso com a alça fechada ou pasta desconhecida.
    pub fn reindexar_pasta_indexada(&self, caminho: &Path) -> bool {
        self.estado()
            .is_some_and(|e| e.indexadas.reindexar(caminho))
    }

    /// Estado das pastas indexadas do índice aberto; `None` com a alça fechada.
    pub fn estado_pastas_indexadas(&self) -> Option<Vec<EstadoPastaIndexada>> {
        self.estado().map(|e| e.indexadas.estados())
    }

    /// Define o aviso chamado a cada mudança no cofre.
    pub fn definir_aviso(&self, aviso: AvisoCofre) {
        *self.aviso.write().unwrap_or_else(PoisonError::into_inner) = Some(aviso);
    }

    /// Reconstrói o índice do cofre do zero (limpa o banco persistido, relê todas as notas e arquivos do disco e atualiza o carimbo).
    pub fn reconstruir(&self) -> Result<(), String> {
        let estado = self
            .estado()
            .ok_or_else(|| "O índice do cofre não está aberto. Destrave o app.".to_string())?;
        estado.reconstruir()?;
        self.avisar(&MudancaCofre {
            caminhos: vec![],
            tudo: true,
        });
        Ok(())
    }

    /// Repassa a mudança ao aviso definido (fora da trava da alça) e atualiza o carimbo de atualização.
    fn avisar(&self, mudanca: &MudancaCofre) {
        if let Some(estado) = self.estado() {
            *travar(&estado.ultima_atualizacao) = Some(chrono::Utc::now().to_rfc3339());
        }
        let aviso = self
            .aviso
            .read()
            .unwrap_or_else(PoisonError::into_inner)
            .clone();
        if let Some(aviso) = aviso {
            aviso(mudanca);
        }
    }

    /// Atualiza imediatamente no índice e no banco os caminhos informados (após renomear, criar
    /// ou excluir pela interface), sem esperar o debounce do observador.
    pub fn atualizar_caminhos(&self, caminhos: &[String]) {
        if caminhos.is_empty() {
            return;
        }
        let Some(estado) = self.estado() else {
            return;
        };
        estado.esperar_primeira_carga();
        let _ =
            crate::cofre::atualizar_caminhos(&estado.indice, Some(estado.banco.as_ref()), caminhos);
        self.avisar(&MudancaCofre {
            caminhos: caminhos.to_vec(),
            tudo: false,
        });
    }
}

/// Fábrica do módulo ai-vault-search; guarda o estado do serviço aberto na alça.
pub struct FabricaBusca {
    pub alca: Arc<AlcaBusca>,
}

impl FabricaModulo for FabricaBusca {
    fn modulo(&self) -> &str {
        MODULO
    }

    fn abrir(&self, ctx: &ContextoModulo) -> Resultado<Arc<dyn ModuloNativo>> {
        let alca = Arc::clone(&self.alca);
        let aviso: AvisoCofre = Arc::new(move |m| alca.avisar(m));
        let servico =
            ServicoBusca::abrir_com_aviso(ctx, Some(aviso)).map_err(ErroNucleo::Modulo)?;
        self.alca.guardar(Arc::clone(&servico.estado));
        Ok(Arc::new(servico))
    }

    fn fechar(&self) {
        self.alca.limpar();
    }
}

#[cfg(test)]
mod testes {
    use super::*;

    fn cofre_com_data_json(conteudo: Option<&str>) -> tempfile::TempDir {
        let cofre = tempfile::Builder::new().prefix("cofre-").tempdir().unwrap();
        if let Some(c) = conteudo {
            let pasta = cofre.path().join(".obsidian/plugins/ai-vault-search");
            std::fs::create_dir_all(&pasta).unwrap();
            std::fs::write(pasta.join("data.json"), c).unwrap();
        }
        cofre
    }

    #[test]
    fn excluidas_vem_do_data_json_do_plugin() {
        let cofre = cofre_com_data_json(Some(
            r#"{"pastasForaDoIndice": ["Arquivo\\Velho", "/Lixo/", "Arquivo/Velho"]}"#,
        ));
        assert_eq!(
            ler_excluidas(cofre.path()),
            vec!["Arquivo/Velho".to_string(), "Lixo".to_string()]
        );
    }

    #[test]
    fn excluidas_ausentes_ou_invalidas_viram_lista_vazia() {
        assert!(ler_excluidas(cofre_com_data_json(None).path()).is_empty());
        assert!(ler_excluidas(cofre_com_data_json(Some("{ não é json")).path()).is_empty());
        assert!(ler_excluidas(cofre_com_data_json(Some(r#"{"outra": 1}"#)).path()).is_empty());
    }

    #[test]
    fn reconstruir_rele_o_cofre_e_atualiza_carimbo() {
        use ai_ecosystem_core::compartilhado::ServicosCompartilhados;

        let cofre = cofre_com_data_json(None);
        std::fs::write(cofre.path().join("Nota1.md"), "# Nota 1\nConteudo inicial").unwrap();
        let dados = tempfile::Builder::new().prefix("dados-").tempdir().unwrap();
        let alca = AlcaBusca::nova();
        assert!(alca.reconstruir().is_err());

        let fabrica = FabricaBusca {
            alca: Arc::clone(&alca),
        };
        let ctx = ContextoModulo {
            pasta_cofre: cofre.path().to_path_buf(),
            pasta_dados: dados.path().to_path_buf(),
            pastas_projeto: vec![],
            limite_resposta: 40_000,
            chave: None,
            aprovacoes: None,
            espera_aprovacao: Duration::from_secs(120),
            servicos: ServicosCompartilhados::novo(),
        };
        let modulo = fabrica.abrir(&ctx).unwrap();
        let limite = Instant::now() + Duration::from_secs(5);
        while !alca.pronto() && Instant::now() < limite {
            std::thread::sleep(Duration::from_millis(20));
        }
        assert!(alca.pronto());
        assert_eq!(modulo.estado()["notas"], json!(1));

        std::fs::write(cofre.path().join("Nota2.md"), "# Nota 2\nOutra nota").unwrap();
        alca.reconstruir().unwrap();

        let estado = modulo.estado();
        assert_eq!(estado["notas"], json!(2));
        assert_eq!(estado["pronto"], json!(true));
        assert!(estado["ultima_atualizacao"].as_str().is_some());
        assert!(estado["ultima_duracao_ms"].as_u64().is_some());
        assert_eq!(estado["excluidas"], json!([]));
    }

    #[test]
    fn estado_expoe_pastas_excluidas_do_cofre() {
        use ai_ecosystem_core::compartilhado::ServicosCompartilhados;

        let cofre = cofre_com_data_json(Some(r#"{"pastasForaDoIndice": ["Anexos", "Arquivo"]}"#));
        let dados = tempfile::Builder::new().prefix("dados-").tempdir().unwrap();
        let alca = AlcaBusca::nova();
        let fabrica = FabricaBusca {
            alca: Arc::clone(&alca),
        };
        let ctx = ContextoModulo {
            pasta_cofre: cofre.path().to_path_buf(),
            pasta_dados: dados.path().to_path_buf(),
            pastas_projeto: vec![],
            limite_resposta: 40_000,
            chave: None,
            aprovacoes: None,
            espera_aprovacao: Duration::from_secs(120),
            servicos: ServicosCompartilhados::novo(),
        };
        let modulo = fabrica.abrir(&ctx).unwrap();
        let limite = Instant::now() + Duration::from_secs(5);
        while !alca.pronto() && Instant::now() < limite {
            std::thread::sleep(Duration::from_millis(20));
        }
        assert_eq!(modulo.estado()["excluidas"], json!(["Anexos", "Arquivo"]));
        fabrica.fechar();
    }

    #[test]
    fn pastas_projeto_trocadas_em_execucao_valem_na_proxima_busca() {
        use ai_ecosystem_core::compartilhado::ServicosCompartilhados;

        let cofre = cofre_com_data_json(None);
        let projeto = tempfile::Builder::new()
            .prefix("projeto-aie111-")
            .tempdir()
            .unwrap();
        std::fs::write(
            projeto.path().join("marcador_unico.rs"),
            "fn marcador_unico_aie111() {}",
        )
        .unwrap();
        let dados = tempfile::Builder::new().prefix("dados-").tempdir().unwrap();
        let alca = AlcaBusca::nova();
        let fabrica = FabricaBusca {
            alca: Arc::clone(&alca),
        };
        let servicos = ServicosCompartilhados::novo();
        let ctx = ContextoModulo {
            pasta_cofre: cofre.path().to_path_buf(),
            pasta_dados: dados.path().to_path_buf(),
            pastas_projeto: vec![],
            limite_resposta: 40_000,
            chave: None,
            aprovacoes: None,
            espera_aprovacao: Duration::from_secs(120),
            servicos: Arc::clone(&servicos),
        };
        let _modulo = fabrica.abrir(&ctx).unwrap();
        let limite = Instant::now() + Duration::from_secs(5);
        while !alca.pronto() && Instant::now() < limite {
            std::thread::sleep(Duration::from_millis(20));
        }
        let args = json!({"termos": ["marcador_unico_aie111"]});
        let antes = alca.executar_tool("search", &args).unwrap().to_string();
        assert!(!antes.contains("marcador_unico.rs"), "{antes}");

        servicos.definir_pastas_projeto(vec![projeto.path().to_path_buf()]);
        let depois = alca.executar_tool("search", &args).unwrap().to_string();
        assert!(depois.contains("marcador_unico.rs"), "{depois}");
        fabrica.fechar();
    }

    #[test]
    fn limite_trocado_em_execucao_vale_na_proxima_leitura() {
        use ai_ecosystem_core::compartilhado::ServicosCompartilhados;

        let cofre = cofre_com_data_json(None);
        let linhas: Vec<String> = (0..20)
            .map(|i| format!("{i} {}", "a".repeat(500)))
            .collect();
        std::fs::write(
            cofre.path().join("Longa.md"),
            format!("# Longa\n{}", linhas.join("\n")),
        )
        .unwrap();
        let dados = tempfile::Builder::new().prefix("dados-").tempdir().unwrap();
        let alca = AlcaBusca::nova();
        let fabrica = FabricaBusca {
            alca: Arc::clone(&alca),
        };
        let servicos = ServicosCompartilhados::novo();
        let ctx = ContextoModulo {
            pasta_cofre: cofre.path().to_path_buf(),
            pasta_dados: dados.path().to_path_buf(),
            pastas_projeto: vec![],
            limite_resposta: 40_000,
            chave: None,
            aprovacoes: None,
            espera_aprovacao: Duration::from_secs(120),
            servicos: Arc::clone(&servicos),
        };
        let _modulo = fabrica.abrir(&ctx).unwrap();
        let limite = Instant::now() + Duration::from_secs(5);
        while !alca.pronto() && Instant::now() < limite {
            std::thread::sleep(Duration::from_millis(20));
        }
        let args = json!({"nota": "Longa", "linha_inicio": 1, "linha_fim": 21});
        let antes = alca
            .executar_tool("get_section", &args)
            .unwrap()
            .to_string();
        assert!(!antes.contains("Seção longa"), "{antes}");

        // 5.000 caracteres: o limite útil cai para o mínimo de 4.000 e a leitura pagina.
        servicos.definir_limite_resposta(5_000);
        let depois = alca
            .executar_tool("get_section", &args)
            .unwrap()
            .to_string();
        assert!(depois.contains("Seção longa"), "{depois}");
        fabrica.fechar();
    }

    #[test]
    fn pastas_indexadas_vem_do_config_e_mudam_pela_alca() {
        use ai_ecosystem_core::compartilhado::ServicosCompartilhados;

        let cofre = cofre_com_data_json(None);
        let externa = tempfile::Builder::new()
            .prefix("externa-")
            .tempdir()
            .unwrap();
        std::fs::write(externa.path().join("a.rs"), "fn a() {}").unwrap();
        let outra = tempfile::Builder::new().prefix("outra-").tempdir().unwrap();
        std::fs::write(outra.path().join("b.py"), "print(1)").unwrap();
        let dados = tempfile::Builder::new().prefix("dados-").tempdir().unwrap();
        let config = json!({
            "versao": 1,
            "pasta_cofre": cofre.path(),
            "porta": 28457,
            "senha_hash": "x",
            "retencao_dias": 90,
            "pastas_indexadas": [externa.path()],
        });
        std::fs::write(dados.path().join("config.json"), config.to_string()).unwrap();
        assert_eq!(
            ler_pastas_indexadas(dados.path()),
            vec![externa.path().to_path_buf()]
        );

        let alca = AlcaBusca::nova();
        assert!(alca.estado_pastas_indexadas().is_none());
        assert!(!alca.definir_pastas_indexadas(&[]));
        let fabrica = FabricaBusca {
            alca: Arc::clone(&alca),
        };
        let ctx = ContextoModulo {
            pasta_cofre: cofre.path().to_path_buf(),
            pasta_dados: dados.path().to_path_buf(),
            pastas_projeto: vec![],
            limite_resposta: 40_000,
            chave: None,
            aprovacoes: None,
            espera_aprovacao: Duration::from_secs(120),
            servicos: ServicosCompartilhados::novo(),
        };
        let modulo = fabrica.abrir(&ctx).unwrap();
        let esperar = |n: usize| {
            let limite = Instant::now() + Duration::from_secs(10);
            while Instant::now() < limite {
                let estados = alca.estado_pastas_indexadas().unwrap();
                if estados.len() == n
                    && estados
                        .iter()
                        .all(|e| e.status == crate::externas::StatusPasta::Pronto)
                {
                    return estados;
                }
                std::thread::sleep(Duration::from_millis(20));
            }
            panic!("as pastas indexadas não ficaram prontas");
        };
        let estados = esperar(1);
        assert_eq!(estados[0].arquivos, 1);
        assert_eq!(
            modulo.estado()["pastas_indexadas"][0]["status"],
            json!("pronto")
        );

        assert!(alca
            .definir_pastas_indexadas(&[externa.path().to_path_buf(), outra.path().to_path_buf()]));
        let estados = esperar(2);
        assert_eq!(estados[1].arquivos, 1);
        assert!(alca.reindexar_pasta_indexada(outra.path()));
        drop(modulo);
        fabrica.fechar();
        assert!(alca.estado_pastas_indexadas().is_none());
    }
}
