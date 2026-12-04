//! Observador de arquivos do cofre.
//! Uma thread recebe os eventos do sistema de arquivos, junta os que chegam em sequência e, quando
//! o cofre fica 250 ms quieto, acerta o índice: só os caminhos tocados ou, se o evento não disser
//! o bastante (pasta, renomeação, tipo desconhecido, perda de eventos), uma reconciliação completa.
//! A cada 60 s roda uma reconciliação como rede de segurança.

use std::collections::BTreeSet;
use std::panic::{catch_unwind, AssertUnwindSafe};
use std::path::{Path, PathBuf};
use std::sync::mpsc::{self, Receiver, RecvTimeoutError, Sender};
use std::sync::{Arc, Mutex, PoisonError, RwLock};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

use notify::event::{AccessKind, AccessMode, CreateKind, ModifyKind, RemoveKind};
use notify::{Event, EventKind, RecursiveMode, Watcher};

use crate::cofre::{atualizar_caminhos, oculto, reconciliar, IndiceCofre};
use crate::persistencia::BancoIndice;

/// Tempo sem eventos novos antes de aplicar o lote.
const ESPERA_QUIETA: Duration = Duration::from_millis(250);
/// Limite máximo entre o primeiro evento de uma rajada e a aplicação do lote (evita inanição).
const ESPERA_MAXIMA: Duration = Duration::from_secs(2);
/// Intervalo da reconciliação de segurança.
const REDE_DE_SEGURANCA: Duration = Duration::from_secs(30);

/// O que mudou no cofre. `tudo` é verdadeiro quando houve reconciliação completa e os caminhos não
/// são conhecidos.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize)]
pub struct MudancaCofre {
    pub caminhos: Vec<String>,
    pub tudo: bool,
}

/// Aviso chamado depois que o índice foi acertado, já sem nenhuma trava.
pub type AvisoCofre = Arc<dyn Fn(&MudancaCofre) + Send + Sync>;

/// Chama o aviso, se houver; um pânico dentro dele é ignorado.
fn avisar(aviso: &Option<AvisoCofre>, mudanca: MudancaCofre) {
    if let Some(aviso) = aviso {
        let _ = catch_unwind(AssertUnwindSafe(|| aviso(&mudanca)));
    }
}

enum Mensagem {
    Evento(notify::Result<Event>),
    Parar,
}

/// O que um evento pede.
#[derive(Debug, PartialEq, Eq)]
enum Acao {
    Ignorar,
    Caminhos(Vec<String>),
    Reconciliar,
}

/// Observador do cofre. Parar (ou soltar) encerra a thread e espera ela terminar.
pub struct Observador {
    canal: Sender<Mensagem>,
    thread: Option<JoinHandle<()>>,
}

/// Remove o prefixo estendido do Windows (`\\?\`) e normaliza separadores para `/`.
fn normalizar_absoluto(caminho: &Path) -> String {
    let bruto = caminho.to_string_lossy();
    let sem_unc = if let Some(resto) = bruto.strip_prefix(r"\\?\UNC\") {
        format!(r"\\{resto}")
    } else if let Some(resto) = bruto.strip_prefix(r"\\?\") {
        resto.to_string()
    } else {
        bruto.into_owned()
    };
    sem_unc.replace('\\', "/").trim_end_matches('/').to_string()
}

/// Caminho relativo ao cofre, com "/" ("" para a própria pasta do cofre).
/// No Windows compara o prefixo sem diferenciar maiúsculas/minúsculas (ex.: `c:\` vs `C:\`).
fn relativo(pasta: &Path, caminho: &Path) -> Option<String> {
    if let Ok(rel) = caminho.strip_prefix(pasta) {
        return Some(
            rel.to_string_lossy()
                .replace('\\', "/")
                .trim_matches('/')
                .to_string(),
        );
    }
    let base = normalizar_absoluto(pasta);
    let alvo = normalizar_absoluto(caminho);
    #[cfg(windows)]
    {
        let base_low = base.to_lowercase();
        let alvo_low = alvo.to_lowercase();
        if alvo_low == base_low {
            return Some(String::new());
        }
        if alvo_low.starts_with(&base_low) && alvo.as_bytes().get(base.len()) == Some(&b'/') {
            return Some(alvo[base.len() + 1..].trim_matches('/').to_string());
        }
        None
    }
    #[cfg(not(windows))]
    {
        if alvo == base {
            return Some(String::new());
        }
        alvo.strip_prefix(&format!("{base}/"))
            .map(|r| r.trim_matches('/').to_string())
    }
}

fn classificar(evento: &Event, pasta: &Path) -> Acao {
    if evento.need_rescan() {
        return Acao::Reconciliar;
    }
    let mut visiveis = Vec::new();
    for caminho in &evento.paths {
        match relativo(pasta, caminho) {
            Some(rel) if oculto(&rel) => {}
            Some(rel) => visiveis.push(rel),
            // Caminho em formato inesperado: não dá para saber o que mudou.
            None => return Acao::Reconciliar,
        }
    }
    // Todos os caminhos são ocultos (por exemplo, .obsidian ou .git).
    if visiveis.is_empty() && !evento.paths.is_empty() {
        return Acao::Ignorar;
    }
    match evento.kind {
        // Fim de uma escrita (Linux): o conteúdo mudou.
        EventKind::Access(AccessKind::Close(AccessMode::Write)) => Acao::Caminhos(visiveis),
        // Leituras não mudam nada.
        EventKind::Access(_) => Acao::Ignorar,
        EventKind::Create(CreateKind::Folder)
        | EventKind::Remove(RemoveKind::Folder)
        | EventKind::Modify(ModifyKind::Name(_))
        | EventKind::Any
        | EventKind::Other => Acao::Reconciliar,
        // Criação, alteração ou remoção (no Windows o tipo vem como Any; atualizar_caminhos
        // também trata pastas).
        EventKind::Create(_) | EventKind::Remove(_) | EventKind::Modify(_) => {
            if visiveis.is_empty() || visiveis.iter().any(String::is_empty) {
                Acao::Reconciliar
            } else {
                Acao::Caminhos(visiveis)
            }
        }
    }
}

fn laco(
    rx: Receiver<Mensagem>,
    indice: Arc<RwLock<IndiceCofre>>,
    banco: Option<Arc<Mutex<BancoIndice>>>,
    pasta: PathBuf,
    aviso: Option<AvisoCofre>,
) {
    let banco = banco.as_deref();
    let mut pendentes: BTreeSet<String> = BTreeSet::new();
    let mut tudo = false;
    let mut primeiro_evento: Option<Instant> = None;
    let mut ultimo_evento: Option<Instant> = None;
    let mut proxima_rede = Instant::now() + REDE_DE_SEGURANCA;

    loop {
        let prazo = match (primeiro_evento, ultimo_evento) {
            (Some(primeiro), Some(ultimo)) => (ultimo + ESPERA_QUIETA)
                .min(primeiro + ESPERA_MAXIMA)
                .min(proxima_rede),
            _ => proxima_rede,
        };
        let espera = prazo.saturating_duration_since(Instant::now());
        match rx.recv_timeout(espera) {
            Ok(Mensagem::Parar) | Err(RecvTimeoutError::Disconnected) => break,
            Ok(Mensagem::Evento(Ok(evento))) => match classificar(&evento, &pasta) {
                Acao::Ignorar => {}
                Acao::Caminhos(caminhos) => {
                    pendentes.extend(caminhos);
                    let agora = Instant::now();
                    primeiro_evento.get_or_insert(agora);
                    ultimo_evento = Some(agora);
                }
                Acao::Reconciliar => {
                    tudo = true;
                    let agora = Instant::now();
                    primeiro_evento.get_or_insert(agora);
                    ultimo_evento = Some(agora);
                }
            },
            // Erro do observador (fila estourada, por exemplo): pode ter perdido eventos.
            Ok(Mensagem::Evento(Err(_))) => {
                tudo = true;
                let agora = Instant::now();
                primeiro_evento.get_or_insert(agora);
                ultimo_evento = Some(agora);
            }
            Err(RecvTimeoutError::Timeout) => {}
        }

        let agora = Instant::now();
        let quieto = ultimo_evento.is_some_and(|ultimo| agora >= ultimo + ESPERA_QUIETA)
            || primeiro_evento.is_some_and(|primeiro| agora >= primeiro + ESPERA_MAXIMA);
        if (quieto && tudo) || agora >= proxima_rede {
            // A reconciliação cobre também os caminhos pendentes.
            let havia_eventos = tudo || !pendentes.is_empty();
            let mudancas = reconciliar(&indice, banco);
            pendentes.clear();
            tudo = false;
            primeiro_evento = None;
            ultimo_evento = None;
            proxima_rede = Instant::now() + REDE_DE_SEGURANCA;
            // A rede de segurança sem nenhuma mudança (nota, arquivo ou pasta) não avisa.
            if havia_eventos || mudancas.houve_mudanca() {
                avisar(
                    &aviso,
                    MudancaCofre {
                        caminhos: vec![],
                        tudo: true,
                    },
                );
            }
        } else if quieto {
            let caminhos: Vec<String> = std::mem::take(&mut pendentes).into_iter().collect();
            atualizar_caminhos(&indice, banco, &caminhos);
            primeiro_evento = None;
            ultimo_evento = None;
            avisar(
                &aviso,
                MudancaCofre {
                    caminhos,
                    tudo: false,
                },
            );
        }
    }
}

impl Observador {
    /// Observa a pasta do cofre (recursivo). Junta os eventos e, depois de 250 ms sem eventos novos, aplica: caminhos de arquivo → atualizar_caminhos; evento de pasta, renomeação ou tipo desconhecido → reconciliar. A cada 60 s roda reconciliar como rede de segurança. Ignora caminhos com algum segmento que comece com ".".
    pub fn iniciar(
        indice: Arc<RwLock<IndiceCofre>>,
        banco: Option<Arc<Mutex<BancoIndice>>>,
    ) -> Result<Observador, String> {
        Observador::iniciar_com_aviso(indice, banco, None)
    }

    /// Como `iniciar`, e chama `aviso` (sem travas, protegido contra pânico) depois de cada lote
    /// aplicado ao índice.
    pub fn iniciar_com_aviso(
        indice: Arc<RwLock<IndiceCofre>>,
        banco: Option<Arc<Mutex<BancoIndice>>>,
        aviso: Option<AvisoCofre>,
    ) -> Result<Observador, String> {
        let pasta = indice
            .read()
            .unwrap_or_else(PoisonError::into_inner)
            .pasta_cofre()
            .to_path_buf();
        // Os eventos chegam com caminho absoluto.
        let pasta = if pasta.is_absolute() {
            pasta
        } else {
            std::env::current_dir()
                .map_err(|e| format!("ler a pasta atual: {e}"))?
                .join(pasta)
        };

        let (tx, rx) = mpsc::channel();
        let tx_eventos = tx.clone();
        let mut vigia = notify::recommended_watcher(move |resultado| {
            let _ = tx_eventos.send(Mensagem::Evento(resultado));
        })
        .map_err(|e| format!("criar o observador de arquivos: {e}"))?;
        vigia
            .watch(&pasta, RecursiveMode::Recursive)
            .map_err(|e| format!("observar {}: {e}", pasta.display()))?;

        let thread = std::thread::Builder::new()
            .name("observador-cofre".to_string())
            .spawn(move || {
                // O vigia vive enquanto a thread viver.
                let _vigia = vigia;
                laco(rx, indice, banco, pasta, aviso);
            })
            .map_err(|e| format!("iniciar a thread do observador: {e}"))?;

        Ok(Observador {
            canal: tx,
            thread: Some(thread),
        })
    }

    pub fn parar(self) {
        // O Drop faz o trabalho.
    }

    fn encerrar(&mut self) {
        if let Some(thread) = self.thread.take() {
            let _ = self.canal.send(Mensagem::Parar);
            let _ = thread.join();
        }
    }
}

impl Drop for Observador {
    fn drop(&mut self) {
        self.encerrar();
    }
}

#[cfg(test)]
mod testes {
    use super::*;
    use crate::indice::{OpcoesPontuacao, TermoConsulta};
    use std::fs;

    /// Espera ativa: até 3 s, olhando a cada 50 ms.
    fn esperar(condicao: impl Fn() -> bool) -> bool {
        let fim = Instant::now() + Duration::from_secs(3);
        while Instant::now() < fim {
            if condicao() {
                return true;
            }
            std::thread::sleep(Duration::from_millis(50));
        }
        condicao()
    }

    fn acha(indice: &RwLock<IndiceCofre>, palavra: &str, caminho: &str) -> bool {
        let termos = [TermoConsulta {
            variantes: vec![palavra.to_string()],
            regex_exato: None,
        }];
        let opcoes = OpcoesPontuacao {
            exato: true,
            candidatos: None,
            incluir_invalidados: false,
        };
        indice
            .read()
            .unwrap()
            .bm25()
            .pontuar(&termos, &opcoes)
            .contains_key(caminho)
    }

    fn evento(kind: EventKind, caminhos: &[&Path]) -> Event {
        let mut e = Event::new(kind);
        for c in caminhos {
            e = e.add_path(c.to_path_buf());
        }
        e
    }

    #[test]
    fn classifica_eventos() {
        let pasta = Path::new("C:/cofre");
        let nota = pasta.join("a").join("b.md");
        let oculta = pasta.join(".obsidian").join("workspace.json");

        assert_eq!(
            classificar(&evento(EventKind::Create(CreateKind::Any), &[&nota]), pasta),
            Acao::Caminhos(vec!["a/b.md".to_string()])
        );
        assert_eq!(
            classificar(
                &evento(EventKind::Modify(ModifyKind::Any), &[&oculta]),
                pasta
            ),
            Acao::Ignorar
        );
        assert_eq!(
            classificar(
                &evento(EventKind::Create(CreateKind::Folder), &[&nota]),
                pasta
            ),
            Acao::Reconciliar
        );
        assert_eq!(
            classificar(
                &evento(
                    EventKind::Modify(ModifyKind::Name(notify::event::RenameMode::Both)),
                    &[&nota, &pasta.join("c.md")]
                ),
                pasta
            ),
            Acao::Reconciliar
        );
        assert_eq!(
            classificar(&evento(EventKind::Any, &[]), pasta),
            Acao::Reconciliar
        );
        assert_eq!(
            classificar(&evento(EventKind::Access(AccessKind::Any), &[&nota]), pasta),
            Acao::Ignorar
        );
    }

    #[test]
    fn acompanha_criar_editar_e_apagar() {
        let pasta = tempfile::Builder::new().prefix("cofre").tempdir().unwrap();
        fs::write(pasta.path().join("velha.md"), "conteudo antigo").unwrap();
        let indice = Arc::new(RwLock::new(IndiceCofre::novo(pasta.path().to_path_buf())));
        reconciliar(&indice, None);
        assert!(indice.read().unwrap().nota("velha.md").is_some());

        let observador = Observador::iniciar(Arc::clone(&indice), None).unwrap();

        let nova = pasta.path().join("nova.md");
        fs::write(&nova, "primeira versao").unwrap();
        assert!(
            esperar(|| indice.read().unwrap().nota("nova.md").is_some()),
            "a nota criada não entrou no índice"
        );

        fs::write(&nova, "segunda versao com palavra zebra").unwrap();
        assert!(
            esperar(|| acha(&indice, "zebra", "nova.md")),
            "a edição não chegou ao BM25"
        );

        fs::remove_file(&nova).unwrap();
        assert!(
            esperar(|| indice.read().unwrap().nota("nova.md").is_none()),
            "a nota apagada continuou no índice"
        );
        assert!(!acha(&indice, "zebra", "nova.md"));
        assert!(indice.read().unwrap().nota("velha.md").is_some());

        let inicio = Instant::now();
        observador.parar();
        assert!(inicio.elapsed() < Duration::from_secs(3));
    }

    #[test]
    fn aviso_recebe_os_caminhos_alterados() {
        let pasta = tempfile::Builder::new().prefix("cofre").tempdir().unwrap();
        fs::write(pasta.path().join("velha.md"), "conteudo antigo").unwrap();
        let indice = Arc::new(RwLock::new(IndiceCofre::novo(pasta.path().to_path_buf())));
        reconciliar(&indice, None);

        let recebidas: Arc<Mutex<Vec<MudancaCofre>>> = Arc::new(Mutex::new(Vec::new()));
        let destino = Arc::clone(&recebidas);
        let aviso: AvisoCofre = Arc::new(move |m: &MudancaCofre| {
            destino.lock().unwrap().push(m.clone());
        });
        let observador =
            Observador::iniciar_com_aviso(Arc::clone(&indice), None, Some(aviso)).unwrap();

        fs::write(pasta.path().join("nova.md"), "nota nova").unwrap();
        assert!(
            esperar(|| recebidas
                .lock()
                .unwrap()
                .iter()
                .any(|m| !m.tudo && m.caminhos.iter().any(|c| c == "nova.md"))),
            "o aviso não recebeu nova.md: {:?}",
            recebidas.lock().unwrap()
        );
        observador.parar();
    }

    #[test]
    fn ignora_pastas_ocultas_e_para_ao_soltar() {
        let pasta = tempfile::Builder::new().prefix("cofre").tempdir().unwrap();
        let indice = Arc::new(RwLock::new(IndiceCofre::novo(pasta.path().to_path_buf())));
        let banco = Arc::new(Mutex::new(
            BancoIndice::abrir(
                &pasta.path().join(".dados").join("indice.sqlite"),
                pasta.path(),
            )
            .unwrap(),
        ));
        let observador =
            Observador::iniciar(Arc::clone(&indice), Some(Arc::clone(&banco))).unwrap();

        fs::create_dir_all(pasta.path().join(".oculta")).unwrap();
        fs::write(pasta.path().join(".oculta").join("x.md"), "oculto").unwrap();
        fs::write(pasta.path().join("visivel.md"), "visivel").unwrap();
        assert!(esperar(|| indice
            .read()
            .unwrap()
            .nota("visivel.md")
            .is_some()));
        assert!(indice.read().unwrap().nota(".oculta/x.md").is_none());
        // A nota também foi gravada no banco.
        assert!(esperar(|| banco
            .lock()
            .unwrap()
            .carregar_notas()
            .unwrap()
            .iter()
            .any(|n| n.caminho == "visivel.md")));

        let inicio = Instant::now();
        drop(observador);
        assert!(inicio.elapsed() < Duration::from_secs(3));
    }
}
