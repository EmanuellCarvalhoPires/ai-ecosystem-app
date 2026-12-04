//! ai-ecosystem-hook: hook do Claude Code, do Antigravity e do Grok Build que só avisa ou injeta
//! contexto.
//! Uso: ai-ecosystem-hook claude pretool | claude falha | claude log | claude inicio
//! | claude configuracao | antigravity pretool | antigravity invocacao | antigravity inicio
//! | antigravity configuracao | grok pretool | grok falha | grok log | grok inicio
//! | grok configuracao (JSON do agente no stdin)
//! | configuracao concluir | configuracao ativar | configuracao situacao
//! | modulo situacao|concluir|ativar <id> (linha de comando).
//! O evento `pretool` (AIE-222) também sugere a `code_search` quando a busca está num repositório
//! com grafo de código, uma vez por sessão e repositório (`codigo`); só avisa.
//! O evento `inicio` (SessionStart) sincroniza as skills do cofre e injeta o perfil "Sobre mim".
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

use std::io::{Read, Write};
use std::net::{Ipv4Addr, SocketAddr, TcpStream};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use ai_ecosystem_core::config::{Config, PORTA_PLUGIN_PADRAO};
use ai_ecosystem_core::configuracao_inicial::{self as ci, AlvosConfiguracao};
use ai_ecosystem_core::{descoberta, integracao, pastas};
use serde_json::json;

use dicas::Contexto;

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
    let nome_servidor = porta.and_then(|p| {
        integracao::nome_servidor_claude(&integracao::pasta_pessoal(), p, PORTA_PLUGIN_PADRAO)
    });
    Contexto {
        pasta_cofre,
        servico_no_ar,
        porta,
        nome_servidor,
    }
}

/// Avisa (no máximo uma vez a cada 10 min por conversa) que o app está fechado; melhor esforço no registro.
fn aviso_invocacao(entrada: &serde_json::Value, ctx: &Contexto) {
    let arquivo = pastas::pasta_dados_leitura().join(dicas::NOME_ARQUIVO_AVISOS);
    let mut registro: serde_json::Map<String, serde_json::Value> = std::fs::read(&arquivo)
        .ok()
        .and_then(|b| serde_json::from_slice::<serde_json::Value>(trim_bom(&b)).ok())
        .and_then(|v| match v {
            serde_json::Value::Object(m) => Some(m),
            _ => None,
        })
        .unwrap_or_default();
    let agora = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0);
    let conversa = entrada
        .get("conversationId")
        .and_then(serde_json::Value::as_str)
        .unwrap_or("");
    dicas::podar_avisos(&mut registro, agora);
    if !dicas::deve_avisar(&registro, conversa, agora) {
        println!("{{}}");
        return;
    }
    registro.insert(conversa.to_string(), json!(agora));
    if arquivo.parent().is_some_and(|p| p.is_dir()) {
        let _ = pastas::gravar_atomico(
            &arquivo,
            serde_json::Value::Object(registro).to_string().as_bytes(),
        );
    }
    let saida = json!({
        "injectSteps": [{"systemMessage": {"systemMessage": dicas::texto_invocacao(ctx)}}]
    });
    println!("{saida}");
}

/// Tira o BOM UTF-8 do começo, se houver.
fn trim_bom(bruto: &[u8]) -> &[u8] {
    bruto.strip_prefix(&[0xEF, 0xBB, 0xBF]).unwrap_or(bruto)
}

/// Hook de início de sessão: só injeta contexto e nunca falha (qualquer erro termina sem saída).
fn executar_inicio(agente: &str, bruto: &[u8]) {
    let saida = std::panic::catch_unwind(|| {
        let pasta_dados = pastas::pasta_dados_leitura();
        if agente == "claude" {
            // O Claude não exige JSON válido no stdin: o hook não usa a entrada.
            inicio::executar_claude(&pasta_dados)
        } else if agente == "grok" {
            serde_json::from_slice::<serde_json::Value>(trim_bom(bruto))
                .ok()
                .and_then(|entrada| inicio::executar_grok(&entrada, &pasta_dados))
        } else {
            serde_json::from_slice::<serde_json::Value>(trim_bom(bruto))
                .ok()
                .map(|entrada| inicio::executar_antigravity(&entrada, &pasta_dados))
        }
    })
    .ok()
    .flatten();
    if let Some(texto) = saida {
        // Erro ao escrever (saída fechada) é ignorado: o hook termina sempre com código 0.
        let _ = writeln!(std::io::stdout(), "{texto}");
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
fn executar_configuracao(agente: &str, bruto: &[u8]) {
    let saida = std::panic::catch_unwind(|| {
        let entrada = serde_json::from_slice::<serde_json::Value>(trim_bom(bruto)).ok()?;
        let cofre = pasta_cofre_configurada()?;
        let exe = exe_atual();
        if agente == "claude" {
            configuracao::decidir_claude(&entrada, &cofre, &exe)
        } else if agente == "grok" {
            configuracao::decidir_grok(&entrada, &cofre, &exe)
        } else {
            Some(configuracao::decidir_antigravity(&entrada, &cofre, &exe))
        }
    })
    .ok()
    .flatten();
    match saida {
        Some(valor) => {
            let _ = writeln!(std::io::stdout(), "{valor}");
        }
        // O Antigravity espera um JSON mesmo quando o hook não age.
        None if agente == "antigravity" => {
            let _ = writeln!(std::io::stdout(), "{{}}");
        }
        None => {}
    }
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

/// Extrai o identificador da sessão/conversa da entrada JSON do hook.
fn sessao_da_entrada(entrada: &serde_json::Value) -> Option<&str> {
    entrada
        .get("session_id")
        .or_else(|| entrada.get("conversation_id"))
        .or_else(|| entrada.get("conversationId"))
        .and_then(serde_json::Value::as_str)
        .map(str::trim)
        .filter(|s| !s.is_empty())
}

/// Segundos desde 1970 (0 se o relógio estiver antes disso).
fn agora_unix() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

/// AIE-222: dica da `code_search` para uma busca do Claude Code (`Grep`, `Glob` ou busca no shell)
/// num repositório com grafo, uma vez por sessão e repositório. Sem dica com o app fechado (a tool
/// não responderia) nem em chamadas que não são busca.
fn dica_de_codigo_claude(entrada: &serde_json::Value, ctx: &Contexto) -> Option<String> {
    if !ctx.servico_no_ar {
        return None;
    }
    let alvo = dicas::alvo_de_busca_claude(entrada)?;
    codigo::consumir_dica(
        &pastas::pasta_dados_leitura(),
        &alvo,
        sessao_da_entrada(entrada),
        agora_unix(),
    )
    .then(|| dicas::dica_code_search(ctx.nome_servidor.as_deref(), true))
}

/// AIE-222: o mesmo para o `grep_search` e o `find_by_name` do Antigravity. `dica` é a decisão de
/// dicas já tomada para a chamada (só existe nas tools de leitura): a dica da `code_search` vai à
/// frente do motivo, e o `decision` segue "allow".
fn acrescentar_dica_de_codigo_antigravity(
    dica: &mut Option<serde_json::Value>,
    entrada: &serde_json::Value,
    ctx: &Contexto,
) {
    if !ctx.servico_no_ar || dica.is_none() {
        return;
    }
    let Some(alvo) = dicas::alvo_antigravity(entrada) else {
        return;
    };
    if !codigo::consumir_dica(
        &pastas::pasta_dados_leitura(),
        &alvo,
        sessao_da_entrada(entrada),
        agora_unix(),
    ) {
        return;
    }
    let texto = dicas::dica_code_search(None, false);
    if let Some(obj) = dica.as_mut().and_then(serde_json::Value::as_object_mut) {
        let anterior = obj
            .get("reason")
            .and_then(serde_json::Value::as_str)
            .unwrap_or_default();
        let combinado = if anterior.is_empty() {
            texto
        } else {
            format!("{texto}\n\n{anterior}")
        };
        obj.insert("reason".to_string(), json!(combinado));
    }
}

/// Consome mensagens confirmadas do chat lateral do Kanban (AIE-74) destinadas à sessão atual.
fn consumir_inbox_chat_lateral(agente: &str, entrada: &serde_json::Value) -> Option<String> {
    let entregues = ai_ecosystem_core::chat_lateral::consumir_mensagens_para_sessao(
        &pastas::pasta_dados_leitura(),
        agente,
        sessao_da_entrada(entrada),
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

/// O hook do Claude foi disparado pelo Grok Build (pela entrada ou pelo ambiente)?
fn claude_pelo_grok(bruto: &[u8]) -> bool {
    let entrada = serde_json::from_slice::<serde_json::Value>(trim_bom(bruto)).ok();
    dicas::disparado_pelo_grok(entrada.as_ref(), &variavel_definida)
}

/// `grok pretool` e `grok falha`: dica em `additional_context`, nunca `permission` (só avisa).
/// No `preToolUse` do Grok o contexto chega depois da chamada; vale para as próximas.
fn executar_dica_grok(evento: &str, entrada: &serde_json::Value) {
    let ctx = montar_contexto();
    let mut aviso = dicas::decidir_grok(evento, entrada, &ctx);
    if evento == "pretool" && ctx.servico_no_ar {
        let dica_codigo = dicas::alvo_de_busca_grok(entrada).filter(|alvo| {
            codigo::consumir_dica(
                &pastas::pasta_dados_leitura(),
                alvo,
                sessao_da_entrada(entrada),
                agora_unix(),
            )
        });
        if dica_codigo.is_some() {
            let dica = dicas::dica_code_search_grok();
            aviso = Some(match aviso {
                Some(anterior) => format!("{dica}\n\n{anterior}"),
                None => dica,
            });
        }
    }
    let inbox = consumir_inbox_chat_lateral("grok", entrada);
    let combinado = match (inbox, aviso) {
        (Some(i), Some(a)) => format!("{i}\n\n{a}"),
        (Some(i), None) => i,
        (None, Some(a)) => a,
        (None, None) => return,
    };
    println!("{}", inicio::json_grok(&combinado));
}

fn main() {
    let argumentos: Vec<String> = std::env::args().skip(1).collect();
    let (agente, evento) = match (argumentos.first(), argumentos.get(1)) {
        (Some(a), Some(e)) => (a.as_str(), e.as_str()),
        _ => return,
    };
    if agente == "modulo" {
        std::process::exit(comando_modulo(
            evento,
            argumentos.get(2).map(String::as_str),
        ));
    }
    if agente == "configuracao" {
        if matches!(evento, "concluir" | "ativar" | "situacao") {
            std::process::exit(comando_configuracao(evento));
        }
        if evento == "instalar-busca" {
            let modelo = argumentos.get(2).map(String::as_str).unwrap_or("sugerido");
            std::process::exit(comando_instalar_busca(modelo));
        }
        return;
    }
    if !matches!(
        (agente, evento),
        (
            "claude",
            "pretool" | "falha" | "log" | "inicio" | "configuracao"
        ) | (
            "antigravity",
            "pretool" | "invocacao" | "inicio" | "configuracao"
        ) | (
            "grok",
            "pretool" | "falha" | "log" | "inicio" | "configuracao"
        )
    ) {
        return;
    }
    // Hook do Claude disparado pelo Grok Build (pelo ambiente): sai calado antes de ler a entrada.
    if agente == "claude" && dicas::disparado_pelo_grok(None, &variavel_definida) {
        return;
    }
    if evento == "configuracao" {
        // Nunca trava o agente: em 5 s sem decisão, sai liberando.
        std::thread::spawn(|| {
            std::thread::sleep(Duration::from_secs(5));
            std::process::exit(0);
        });
        let mut bruto = Vec::new();
        let _ = std::io::stdin().read_to_end(&mut bruto);
        if agente == "claude" && claude_pelo_grok(&bruto) {
            return;
        }
        executar_configuracao(agente, &bruto);
        return;
    }
    let eh_log = evento == "log";
    let eh_inicio = evento == "inicio";
    if eh_log || eh_inicio {
        // Garante que o hook de log ou de início nunca trave ou atrase o agente.
        let limite = Duration::from_secs(if eh_inicio { 8 } else { 2 });
        std::thread::spawn(move || {
            std::thread::sleep(limite);
            std::process::exit(0);
        });
    }
    let mut bruto = Vec::new();
    if std::io::stdin().read_to_end(&mut bruto).is_err() && !eh_inicio {
        return;
    }
    if agente == "claude" && claude_pelo_grok(&bruto) {
        return;
    }
    if eh_inicio {
        executar_inicio(agente, &bruto);
        return;
    }
    let Ok(entrada) = serde_json::from_slice::<serde_json::Value>(trim_bom(&bruto)) else {
        return;
    };
    if eh_log {
        if agente == "grok" {
            log::executar_grok(&entrada, &pastas::pasta_dados_leitura());
        } else {
            log::executar(&entrada, &pastas::pasta_dados_leitura());
        }
        return;
    }
    if agente == "grok" {
        executar_dica_grok(evento, &entrada);
        return;
    }
    if agente == "antigravity" {
        let ctx = montar_contexto();
        let inbox = consumir_inbox_chat_lateral("antigravity", &entrada);
        if evento == "pretool" {
            let mut dica = dicas::decidir_antigravity_pretool(&entrada, &ctx);
            acrescentar_dica_de_codigo_antigravity(&mut dica, &entrada, &ctx);
            if let Some(texto_inbox) = inbox {
                if let Some(obj) = dica.as_mut().and_then(serde_json::Value::as_object_mut) {
                    let anterior = obj
                        .get("reason")
                        .and_then(serde_json::Value::as_str)
                        .unwrap_or_default();
                    let combinado = if anterior.is_empty() {
                        texto_inbox
                    } else {
                        format!("{texto_inbox}\n\n{anterior}")
                    };
                    obj.insert("reason".to_string(), json!(combinado));
                } else {
                    dica = Some(json!({ "decision": "allow", "reason": texto_inbox }));
                }
            }
            if let Some(valor) = dica {
                println!("{valor}");
            }
        } else if ctx.servico_no_ar {
            if let Some(texto_inbox) = inbox {
                println!("{}", json!({ "additionalContext": texto_inbox }));
            } else {
                println!("{{}}");
            }
        } else {
            aviso_invocacao(&entrada, &ctx);
        }
        return;
    }
    let ctx = montar_contexto();
    let mut aviso = dicas::decidir(evento, &entrada, &ctx);
    if evento == "pretool" {
        if let Some(dica) = dica_de_codigo_claude(&entrada, &ctx) {
            aviso = Some(match aviso {
                Some(anterior) => format!("{dica}\n\n{anterior}"),
                None => dica,
            });
        }
    }
    let inbox = consumir_inbox_chat_lateral("claude", &entrada);
    let combinado = match (inbox, aviso) {
        (Some(i), Some(a)) => format!("{i}\n\n{a}"),
        (Some(i), None) => i,
        (None, Some(a)) => a,
        (None, None) => return,
    };
    let nome_evento = if evento == "pretool" {
        "PreToolUse"
    } else {
        "PostToolUseFailure"
    };
    let saida = json!({
        "hookSpecificOutput": {
            "hookEventName": nome_evento,
            "additionalContext": combinado,
        }
    });
    println!("{saida}");
}
