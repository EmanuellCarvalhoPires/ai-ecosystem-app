//! ai-ecosystem-hook: hook do Claude Code, do Antigravity e do Grok Build que só avisa ou injeta
//! contexto.
//! Uso: ai-ecosystem-hook claude pretool | claude falha | claude log | claude inicio
//! | claude configuracao | antigravity pretool | antigravity invocacao | antigravity inicio
//! | antigravity configuracao | antigravity log | grok pretool | grok falha | grok log | grok inicio
//! | grok configuracao | codex inicio | codex log (JSON do agente no stdin)
//! | configuracao concluir | configuracao ativar | configuracao situacao
//! | modulo situacao|concluir|ativar <id> (linha de comando).
//! O evento `pretool` (AIE-222) também sugere a `code_search` quando a busca está num repositório
//! com grafo de código, uma vez por sessão e repositório (`codigo`); só avisa.
//! O evento `inicio` (SessionStart) injeta o Snapshot congelado da Memória curada e, no cofre, sincroniza as skills.
//! Exceção única ao "nunca bloqueia": o evento `configuracao` (AIE-55, ADR 0018) barra os pedidos
//! num cofre ainda não configurado até a IA conduzir o questionário de configuração inicial.
//! O Grok Build (Janela de Agentes, fork do Cursor) também roda os hooks do Claude Code dos
//! settings; os subcomandos `claude` saem calados quando quem dispara é o Grok, que tem os seus
//! em `~/.cursor/hooks.json`.

mod codigo;
mod configuracao;
mod dicas;
mod inicio;
mod log;
mod modulos;
mod protocolo;

use std::io::{Read, Write};
use std::net::{Ipv4Addr, SocketAddr, TcpStream};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use ai_ecosystem_core::config::Config;
use ai_ecosystem_core::configuracao_inicial::{self as ci, AlvosConfiguracao};
use ai_ecosystem_core::{descoberta, integracao, pastas};
use serde_json::json;

use dicas::Contexto;
use protocolo::{formatar_decisao, trim_bom, AgenteHook, DecisaoHook, EntradaHook, EventoHook};

/// Monta o contexto real lendo a configuração, o servico.json e testando a porta.
fn montar_contexto() -> Contexto {
    let pasta_dados = pastas::pasta_dados_leitura();
    let pasta_cofre = Config::carregar(&pasta_dados)
        .ok()
        .flatten()
        .map(|c| c.pasta_cofre);
    let porta = descoberta::ler(&pasta_dados)
        .ok()
        .flatten()
        .map(|d| d.porta);
    let servico_no_ar = porta.is_some_and(|p| {
        let endereco = SocketAddr::from((Ipv4Addr::LOCALHOST, p));
        TcpStream::connect_timeout(&endereco, Duration::from_millis(300)).is_ok()
    });
    let nome_servidor =
        porta.and_then(|p| integracao::nome_servidor_claude(&integracao::pasta_pessoal(), p));
    Contexto {
        pasta_cofre,
        servico_no_ar,
        porta,
        nome_servidor,
    }
}

/// Segundos desde 1970 (0 se o relógio estiver antes disso).
fn agora_unix() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

/// Avisa (no máximo uma vez a cada 10 min por conversa) que o app está fechado; melhor esforço no registro.
fn aviso_invocacao(entrada: &EntradaHook, ctx: &Contexto) -> Option<String> {
    let arquivo = pastas::pasta_dados_leitura().join(dicas::NOME_ARQUIVO_AVISOS);
    let mut registro: serde_json::Map<String, serde_json::Value> = std::fs::read(&arquivo)
        .ok()
        .and_then(|b| serde_json::from_slice::<serde_json::Value>(trim_bom(&b)).ok())
        .and_then(|v| match v {
            serde_json::Value::Object(m) => Some(m),
            _ => None,
        })
        .unwrap_or_default();
    let agora = agora_unix();
    let conversa = entrada.sessao.as_deref().unwrap_or("");
    dicas::podar_avisos(&mut registro, agora);
    if !dicas::deve_avisar(&registro, conversa, agora) {
        return None;
    }
    registro.insert(conversa.to_string(), json!(agora));
    if arquivo.parent().is_some_and(|p| p.is_dir()) {
        let _ = pastas::gravar_atomico(
            &arquivo,
            serde_json::Value::Object(registro).to_string().as_bytes(),
        );
    }
    Some(dicas::texto_invocacao(ctx))
}

fn emitir_saida(agente: AgenteHook, evento: EventoHook, decisao: DecisaoHook) {
    if let Some(texto) = formatar_decisao(agente, evento, decisao) {
        // Erro ao escrever (saída fechada) é ignorado: o hook termina sempre com código 0.
        let _ = writeln!(std::io::stdout(), "{texto}");
    }
}

/// Hook de início de sessão: só injeta contexto e nunca falha (qualquer erro termina sem saída).
fn executar_inicio(agente: AgenteHook, bruto: &[u8]) {
    let decisao = std::panic::catch_unwind(|| {
        let pasta_dados = pastas::pasta_dados_leitura();
        let entrada = EntradaHook::de_bytes(agente, bruto);
        // O Claude não exige JSON válido no stdin; Antigravity e Grok exigem.
        if agente != AgenteHook::Claude && entrada.is_none() {
            return None;
        }
        Some(inicio::executar(entrada.as_ref(), agente, &pasta_dados))
    })
    .ok()
    .flatten();
    // O Codex espera JSON válido mesmo quando o hook não injeta nada (falha aberta: `{}`).
    let decisao = decisao.or((agente == AgenteHook::Codex).then_some(DecisaoHook::Liberar));
    if let Some(decisao) = decisao {
        emitir_saida(agente, EventoHook::Inicio, decisao);
    }
}

/// Caminho deste executável (para o comando de concluir que vai no contexto da IA).
fn exe_atual() -> std::path::PathBuf {
    std::env::current_exe().unwrap_or_else(|_| integracao::NOME_EXE_HOOK.into())
}

/// Pasta do cofre configurada no app, se houver.
fn pasta_cofre_configurada() -> Option<std::path::PathBuf> {
    Config::carregar(&pastas::pasta_dados_leitura())
        .ok()
        .flatten()
        .map(|c| c.pasta_cofre)
}

/// Hook de configuração inicial: falha aberta (qualquer erro ou pânico libera o pedido).
fn executar_configuracao(agente: AgenteHook, bruto: &[u8]) {
    let decisao = std::panic::catch_unwind(|| {
        let entrada = EntradaHook::de_bytes(agente, bruto)?;
        let cofre = pasta_cofre_configurada()?;
        let exe = exe_atual();
        Some(configuracao::decidir(&entrada, &cofre, &exe))
    })
    .ok()
    .flatten()
    .unwrap_or(DecisaoHook::Liberar);
    emitir_saida(agente, EventoHook::Configuracao, decisao);
}

/// `modulo situacao|concluir|ativar <id>`.
fn comando_modulo(acao: &str, id: Option<&str>) -> i32 {
    let Some(cofre) = pasta_cofre_configurada() else {
        eprintln!("O app AI Ecosystem ainda não tem um cofre configurado.");
        return 1;
    };
    let pasta_dados = pastas::pasta_dados_leitura();
    if acao == "situacao" || id.is_none() {
        let pendencias = ai_ecosystem_core::configuracao_modulos::pendencias(&pasta_dados, &cofre);
        println!(
            "{}",
            serde_json::json!({ "mensagem": "Situação dos módulos opcionais.", "pendencias": pendencias })
        );
        return 0;
    }
    let Some(id) = id else { return 1 };
    if acao == "concluir" {
        match ai_ecosystem_core::configuracao_modulos::concluir(&cofre, id) {
            Ok(()) => {
                println!(
                    "{}",
                    serde_json::json!({ "mensagem": format!("Entrevista do módulo {id} concluída.") })
                );
                0
            }
            Err(erro) => {
                eprintln!("Não consegui concluir a entrevista do módulo {id}: {erro}");
                1
            }
        }
    } else {
        match ai_ecosystem_core::configuracao_modulos::iniciar_andamento(&cofre, id) {
            Ok(()) => {
                println!(
                    "{}",
                    serde_json::json!({ "mensagem": format!("Entrevista do módulo {id} em andamento.") })
                );
                0
            }
            Err(erro) => {
                eprintln!("Não consegui iniciar a entrevista do módulo {id}: {erro}");
                1
            }
        }
    }
}

/// Subcomandos de linha de comando da configuração inicial (`concluir`, `ativar`, `situacao`).
fn comando_configuracao(acao: &str) -> i32 {
    let Some(cofre) = pasta_cofre_configurada() else {
        eprintln!("O app AI Ecosystem ainda não tem um cofre configurado.");
        return 1;
    };
    let alvos = AlvosConfiguracao::padrao(
        &cofre,
        &integracao::pasta_pessoal(),
        &exe_atual(),
        &pastas::pasta_dados_leitura().join(pastas::PASTA_BACKUPS),
    );
    let resultado = match acao {
        "concluir" => ci::concluir(&alvos),
        "ativar" => ci::ativar(&alvos),
        _ => Ok(ci::situacao(&alvos)),
    };
    match resultado {
        Ok(situacao) => {
            let mensagem = match acao {
                "concluir" => "Configuração inicial concluída: marcador gravado e hook de configuração desativado.",
                "ativar" => "Hook de configuração inicial ativado: o próximo pedido no cofre será barrado até a configuração.",
                _ => "Situação da configuração inicial.",
            };
            println!("{}", json!({ "mensagem": mensagem, "situacao": situacao }));
            0
        }
        Err(erro) => {
            eprintln!("Não consegui {acao} a configuração inicial: {erro}");
            1
        }
    }
}

/// `configuracao instalar-busca [modelo]` (AIE-61): pede ao app aberto que instale a IA local de
/// busca. O app confere o pedido a cada poucos segundos e mostra o progresso na tela da busca.
fn comando_instalar_busca(modelo: &str) -> i32 {
    match ci::pedir_instalacao_busca(&pastas::pasta_dados_leitura(), modelo) {
        Ok(_) => {
            println!(
                "{}",
                json!({ "mensagem": "Pedido de instalação da IA local de busca enviado ao app. O download começa em alguns segundos e o progresso aparece no botão de Busca com IA." })
            );
            0
        }
        Err(erro) => {
            eprintln!("Não consegui pedir a instalação da IA local de busca: {erro}");
            1
        }
    }
}

/// Consome mensagens confirmadas do chat lateral do Kanban (AIE-74) destinadas à sessão atual.
fn consumir_inbox_chat_lateral(entrada: &EntradaHook) -> Option<String> {
    let entregues = ai_ecosystem_core::chat_lateral::consumir_mensagens_para_sessao(
        &pastas::pasta_dados_leitura(),
        entrada.agente.id_chat_lateral(),
        entrada.sessao.as_deref(),
    );
    if entregues.is_empty() {
        None
    } else {
        Some(ai_ecosystem_core::chat_lateral::formatar_contexto_adicional_inbox(&entregues))
    }
}

/// A variável de ambiente existe e não está vazia.
fn variavel_definida(nome: &str) -> bool {
    std::env::var_os(nome).is_some_and(|v| !v.is_empty())
}

/// O hook do Claude foi disparado pelo Grok Build (pela entrada já parseada ou pelo ambiente)?
fn claude_pelo_grok_entrada(entrada: Option<&EntradaHook>) -> bool {
    let na_entrada = entrada.is_some_and(|e| e.cursor_version.is_some());
    na_entrada || (variavel_definida("CURSOR_VERSION") && variavel_definida("CURSOR_PROJECT_DIR"))
}

fn juntar_mensagens(partes: impl IntoIterator<Item = Option<String>>) -> Option<String> {
    let lista: Vec<String> = partes
        .into_iter()
        .flatten()
        .filter(|s| !s.trim().is_empty())
        .collect();
    (!lista.is_empty()).then(|| lista.join("\n\n"))
}

fn executar_evento_contexto(evento: EventoHook, entrada: &EntradaHook) {
    let ctx = montar_contexto();
    let inbox = consumir_inbox_chat_lateral(entrada);

    if evento == EventoHook::Invocacao {
        let aviso = if !ctx.servico_no_ar {
            aviso_invocacao(entrada, &ctx)
        } else {
            None
        };
        let decisao = match juntar_mensagens([inbox, aviso]) {
            Some(texto) => DecisaoHook::InjetarContexto(texto),
            None => DecisaoHook::Liberar,
        };
        emitir_saida(entrada.agente, evento, decisao);
        return;
    }

    let aviso = dicas::decidir(evento, entrada, &ctx);
    let dica_codigo = if evento == EventoHook::PreTool && ctx.servico_no_ar {
        let pode_dicar = entrada.agente != AgenteHook::Antigravity || aviso.is_some();
        if pode_dicar {
            dicas::alvo_busca(entrada)
                .filter(|alvo| {
                    codigo::consumir_dica(
                        &pastas::pasta_dados_leitura(),
                        alvo,
                        entrada.sessao.as_deref(),
                        agora_unix(),
                    )
                })
                .map(|_| dicas::dica_code_search(entrada.agente, ctx.nome_servidor.as_deref()))
        } else {
            None
        }
    } else {
        None
    };

    let decisao = match juntar_mensagens([inbox, dica_codigo, aviso]) {
        Some(texto) if evento == EventoHook::PreTool => DecisaoHook::DicaPretool(texto),
        Some(texto) => DecisaoHook::InjetarContexto(texto),
        None => DecisaoHook::Liberar,
    };
    emitir_saida(entrada.agente, evento, decisao);
}

fn main() {
    let argumentos: Vec<String> = std::env::args().skip(1).collect();
    let (agente_arg, evento_arg) = match (argumentos.first(), argumentos.get(1)) {
        (Some(a), Some(e)) => (a.as_str(), e.as_str()),
        _ => return,
    };
    if agente_arg == "modulo" {
        std::process::exit(comando_modulo(
            evento_arg,
            argumentos.get(2).map(String::as_str),
        ));
    }
    if agente_arg == "configuracao" {
        if matches!(evento_arg, "concluir" | "ativar" | "situacao") {
            std::process::exit(comando_configuracao(evento_arg));
        }
        if evento_arg == "instalar-busca" {
            let modelo = argumentos.get(2).map(String::as_str).unwrap_or("sugerido");
            std::process::exit(comando_instalar_busca(modelo));
        }
        return;
    }
    let Some(agente) = AgenteHook::de_arg(agente_arg) else {
        return;
    };
    let Some(evento) = EventoHook::de_arg(agente, evento_arg) else {
        return;
    };
    // Hook do Claude disparado pelo Grok Build (pelo ambiente): sai calado antes de ler a entrada.
    if agente == AgenteHook::Claude && dicas::disparado_pelo_grok(None, &variavel_definida) {
        return;
    }
    if evento == EventoHook::Configuracao {
        // Nunca trava o agente: em 5 s sem decisão, sai liberando.
        std::thread::spawn(|| {
            std::thread::sleep(Duration::from_secs(5));
            std::process::exit(0);
        });
        let mut bruto = Vec::new();
        let _ = std::io::stdin().read_to_end(&mut bruto);
        if agente == AgenteHook::Claude {
            let entrada = EntradaHook::de_bytes(agente, &bruto);
            if claude_pelo_grok_entrada(entrada.as_ref()) {
                return;
            }
        }
        executar_configuracao(agente, &bruto);
        return;
    }
    if matches!(evento, EventoHook::Log | EventoHook::Inicio) {
        // Garante que o hook de log ou de início nunca trave ou atrase o agente.
        let limite = Duration::from_secs(if evento == EventoHook::Inicio { 8 } else { 2 });
        std::thread::spawn(move || {
            std::thread::sleep(limite);
            std::process::exit(0);
        });
    }
    let mut bruto = Vec::new();
    if std::io::stdin().read_to_end(&mut bruto).is_err() && evento != EventoHook::Inicio {
        return;
    }
    if evento == EventoHook::Inicio {
        if agente == AgenteHook::Claude {
            let entrada = EntradaHook::de_bytes(agente, &bruto);
            if claude_pelo_grok_entrada(entrada.as_ref()) {
                return;
            }
        }
        executar_inicio(agente, &bruto);
        return;
    }
    let Some(entrada) = EntradaHook::de_bytes(agente, &bruto) else {
        if agente == AgenteHook::Codex {
            emitir_saida(agente, evento, DecisaoHook::Liberar);
        }
        return;
    };
    if agente == AgenteHook::Claude && claude_pelo_grok_entrada(Some(&entrada)) {
        return;
    }
    if evento == EventoHook::Log {
        log::executar(&entrada, &pastas::pasta_dados_leitura());
        if matches!(agente, AgenteHook::Codex | AgenteHook::Antigravity) {
            // O `Stop` do Codex exige JSON no stdout quando o hook termina com código 0; no
            // Antigravity, `{}` (sem `decision: "continue"`) deixa o agente parar.
            emitir_saida(agente, evento, DecisaoHook::Liberar);
        }
        return;
    }
    executar_evento_contexto(evento, &entrada);
}
