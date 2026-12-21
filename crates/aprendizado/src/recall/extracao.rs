//! Extração das sessões dos quatro agentes para o Recall episódico, reaproveitando os leitores de
//! transcripts do `crates/logs` (só leitura: nada aqui grava transcripts, checkpoints nem notas).
//!
//! - Claude Code e Antigravity: a lista unificada de `sessoes::listar_sessoes` (com subagentes,
//!   classificação interativa e conversas só no `.db`), os turnos de `transcript` /
//!   `antigravity_transcript` / `antigravity` e as chamadas de ferramenta de `ferramentas_sessao`;
//! - Grok Build: a mesma lista e `grok::ler_transcript_grok`;
//! - Codex: `codex::listar_sessoes`, `codex::ler_meta` e `codex::ler_transcript_codex`.
//!
//! Sem a feature `recall` (binário de hooks), não há fonte nenhuma.

use std::path::PathBuf;

/// Classe da sessão: as interativas (de uma pessoa) vêm antes das automações e dos subagentes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Classe {
    Interativa,
    Automacao,
    Subagente,
}

impl Classe {
    /// Valor gravado no índice e devolvido pela tool.
    pub fn id(self) -> &'static str {
        match self {
            Classe::Interativa => "interactive",
            Classe::Automacao => "automation",
            Classe::Subagente => "subagent",
        }
    }

    /// Posição na ordenação (menor vem antes).
    pub fn peso(self) -> i64 {
        match self {
            Classe::Interativa => 0,
            Classe::Automacao => 1,
            Classe::Subagente => 2,
        }
    }
}

/// Papel de uma mensagem indexada.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Papel {
    Usuario,
    Assistente,
    Ferramenta,
}

impl Papel {
    /// Valor gravado no índice e devolvido pela tool.
    pub fn id(self) -> &'static str {
        match self {
            Papel::Usuario => "user",
            Papel::Assistente => "assistant",
            Papel::Ferramenta => "tool",
        }
    }
}

/// Uma sessão encontrada no disco (sem ler o conteúdo).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FonteRecall {
    /// Id do agente (`claude-code`, `antigravity`, `codex`, `grok-build`).
    pub agente: &'static str,
    pub id: String,
    pub titulo: String,
    pub cwd: Option<String>,
    pub classe: Classe,
    pub pai: Option<String>,
    pub caminho: PathBuf,
    pub mtime_ms: u64,
    pub tamanho: u64,
}

/// Uma mensagem estruturada de uma sessão.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MensagemExtraida {
    pub papel: Papel,
    /// Nome da ferramenta (só em `Papel::Ferramenta`).
    pub ferramenta: Option<String>,
    /// Texto da mensagem; nas ferramentas, o nome e os argumentos.
    pub texto: String,
    /// Saída da ferramenta, já cortada.
    pub saida: Option<String>,
    /// Momento em milissegundos desde a época.
    pub momento_ms: i64,
}

/// Onde procurar as sessões: a pasta pessoal (com `.claude`, `.gemini`, `.cursor` e `.codex`).
/// Sem pasta pessoal, o índice não tem fonte (útil em testes do restante do módulo).
#[derive(Debug, Clone, Default)]
pub struct FontesRecall {
    pub pasta_pessoal: Option<PathBuf>,
}

impl FontesRecall {
    /// Fontes da pasta pessoal informada.
    pub fn da_pasta_pessoal(pasta_pessoal: PathBuf) -> Self {
        Self {
            pasta_pessoal: Some(pasta_pessoal),
        }
    }

    /// Nenhuma fonte.
    pub fn vazias() -> Self {
        Self::default()
    }
}

/// Máximo de caracteres guardados de uma mensagem de usuário ou de assistente.
pub const LIMITE_TEXTO_ARMAZENADO: usize = 20_000;
/// Máximo de caracteres guardados dos argumentos de uma ferramenta.
pub const LIMITE_ARGUMENTOS_ARMAZENADOS: usize = 2_000;
/// Máximo de caracteres guardados da saída de uma ferramenta (o mesmo teto da leitura).
pub const LIMITE_SAIDA_ARMAZENADA: usize = 1_500;
/// Marca no lugar da saída de uma ferramenta que tocou um Arquivo sensível.
pub const SAIDA_SENSIVEL: &str = "[saída omitida: Arquivo sensível]";

/// Corta em `limite` caracteres (sem marca: o corte do armazenamento é silencioso).
pub fn cortar_armazenado(texto: &str, limite: usize) -> String {
    if texto.chars().count() <= limite {
        texto.to_string()
    } else {
        texto.chars().take(limite).collect()
    }
}

#[cfg(feature = "recall")]
mod leitura {
    use std::fs;
    use std::path::Path;
    use std::time::UNIX_EPOCH;

    use ai_ecosystem_core::protecao::eh_sensivel_texto;
    use ai_ecosystem_logs::antigravity::decodificar_passos;
    use ai_ecosystem_logs::antigravity_banco::ler_passos;
    use ai_ecosystem_logs::antigravity_transcript::ler_transcript_full;
    use ai_ecosystem_logs::codex::{self, eh_nao_interativa_codex, ler_meta, ler_transcript_codex};
    use ai_ecosystem_logs::ferramentas_sessao::{
        ler_chamadas_antigravity, ler_chamadas_claude, ChamadaFerramenta,
    };
    use ai_ecosystem_logs::grok::ler_transcript_grok;
    use ai_ecosystem_logs::sessoes::{
        caminho_sessao, listar_sessoes, FontesSessoes, AGENTE_ANTIGRAVITY, AGENTE_CLAUDE,
        AGENTE_GROK, LIMITE_ARQUIVO,
    };
    use ai_ecosystem_logs::transcript::{analisar_texto, OpcoesTranscript, Turno};
    use chrono::{DateTime, Utc};
    use serde_json::Value;

    use super::*;

    // Os ids seguem os de `TipoAgente`.
    const CLAUDE: &str = "claude-code";
    const ANTIGRAVITY: &str = "antigravity";
    const GROK: &str = "grok-build";
    const CODEX: &str = "codex";
    const LIMITE_TITULO: usize = 80;

    fn mtime_e_tamanho(caminho: &Path) -> (u64, u64) {
        match fs::metadata(caminho) {
            Ok(meta) => (
                meta.modified()
                    .ok()
                    .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
                    .map_or(0, |d| d.as_millis() as u64),
                meta.len(),
            ),
            Err(_) => (0, 0),
        }
    }

    fn agente_do_log(agente: &str) -> Option<&'static str> {
        match agente {
            AGENTE_CLAUDE => Some(CLAUDE),
            AGENTE_ANTIGRAVITY => Some(ANTIGRAVITY),
            AGENTE_GROK => Some(GROK),
            _ => None,
        }
    }

    /// Lista as sessões de todos os agentes a partir da pasta pessoal.
    pub fn listar_fontes(fontes: &FontesRecall) -> Vec<FonteRecall> {
        let Some(pessoal) = fontes.pasta_pessoal.as_deref() else {
            return Vec::new();
        };
        let mut saida = Vec::new();
        let sessoes = FontesSessoes::padrao(pessoal, None);
        for resumo in listar_sessoes(&sessoes, 0, usize::MAX) {
            let Some(agente) = agente_do_log(&resumo.agente) else {
                continue;
            };
            let Ok(caminho) = caminho_sessao(&sessoes, &resumo.agente, &resumo.id) else {
                continue;
            };
            let classe = if resumo.tipo_filha.as_deref() == Some("subagente") {
                Classe::Subagente
            } else if resumo.oculta {
                Classe::Automacao
            } else {
                Classe::Interativa
            };
            saida.push(FonteRecall {
                agente,
                id: resumo.id,
                titulo: resumo.titulo,
                cwd: resumo.cwd,
                classe,
                pai: resumo.pai_id,
                caminho: PathBuf::from(caminho),
                mtime_ms: resumo.mtime_ms,
                tamanho: resumo.tamanho,
            });
        }

        let pasta_codex = codex::pasta_sessoes_codex(pessoal);
        for sessao in codex::listar_sessoes(&pasta_codex) {
            let (mtime_ms, tamanho) = mtime_e_tamanho(&sessao.transcript);
            // A classe, a pasta e o título vêm do conteúdo (lidos na indexação).
            saida.push(FonteRecall {
                agente: CODEX,
                id: sessao.id,
                titulo: String::new(),
                cwd: None,
                classe: Classe::Interativa,
                pai: None,
                caminho: sessao.transcript,
                mtime_ms,
                tamanho,
            });
        }
        saida
    }

    fn ler_texto(caminho: &Path) -> Result<String, String> {
        let (_, tamanho) = mtime_e_tamanho(caminho);
        if tamanho > LIMITE_ARQUIVO {
            return Err(format!(
                "transcript grande demais para indexar ({tamanho} bytes)"
            ));
        }
        let bytes = fs::read(caminho).map_err(|e| format!("falha ao ler o transcript: {e}"))?;
        Ok(String::from_utf8_lossy(&bytes).into_owned())
    }

    fn reserva(mtime_ms: u64) -> DateTime<Utc> {
        i64::try_from(mtime_ms)
            .ok()
            .and_then(DateTime::<Utc>::from_timestamp_millis)
            .unwrap_or_else(Utc::now)
    }

    fn titulo_do_primeiro_pedido(turnos: &[Turno]) -> String {
        turnos
            .iter()
            .map(|t| t.texto_usuario.trim())
            .find(|t| !t.is_empty())
            .map(|t| {
                t.lines()
                    .next()
                    .unwrap_or("")
                    .chars()
                    .take(LIMITE_TITULO)
                    .collect()
            })
            .unwrap_or_default()
    }

    /// Metadados que só o conteúdo traz (Codex).
    #[derive(Debug, Default)]
    pub struct MetaLida {
        pub classe: Option<Classe>,
        pub cwd: Option<String>,
        pub titulo: Option<String>,
    }

    /// Lê as mensagens e os metadados que só o conteúdo traz.
    pub fn ler_com_meta(fonte: &FonteRecall) -> Result<(Vec<MensagemExtraida>, MetaLida), String> {
        let mut meta = MetaLida::default();
        let mensagens = match fonte.agente {
            CLAUDE => {
                let texto = ler_texto(&fonte.caminho)?;
                let subagente = fonte.id.contains("::");
                let estado = analisar_texto(
                    &texto,
                    &OpcoesTranscript {
                        incluir_sidechain: subagente,
                    },
                );
                let (chamadas, _) = ler_chamadas_claude(&texto, None);
                montar(&estado.turnos, Some(&chamadas))
            }
            ANTIGRAVITY => {
                let e_banco = fonte
                    .caminho
                    .extension()
                    .is_some_and(|e| e.eq_ignore_ascii_case("db"));
                if e_banco {
                    let passos = ler_passos(&fonte.caminho)
                        .map_err(|e| format!("falha ao ler o banco da conversa: {e}"))?;
                    montar(&decodificar_passos(&passos), None)
                } else {
                    let texto = ler_texto(&fonte.caminho)?;
                    let turnos = ler_transcript_full(&texto);
                    let chamadas = ler_chamadas_antigravity(&texto, &|_| false);
                    montar(&turnos, Some(&chamadas))
                }
            }
            GROK => {
                let texto = ler_texto(&fonte.caminho)?;
                montar(&ler_transcript_grok(&texto, reserva(fonte.mtime_ms)), None)
            }
            CODEX => {
                let texto = ler_texto(&fonte.caminho)?;
                if let Some(m) = ler_meta(&texto) {
                    meta.cwd = m.cwd.clone();
                    let subagente = m
                        .thread_source
                        .as_deref()
                        .is_some_and(|t| t.eq_ignore_ascii_case("subagent"))
                        || m.origem.as_deref() == Some("subagent");
                    meta.classe = Some(if subagente {
                        Classe::Subagente
                    } else if eh_nao_interativa_codex(&m) {
                        Classe::Automacao
                    } else {
                        Classe::Interativa
                    });
                }
                let turnos = ler_transcript_codex(&texto, reserva(fonte.mtime_ms));
                let titulo = titulo_do_primeiro_pedido(&turnos);
                if !titulo.is_empty() {
                    meta.titulo = Some(titulo);
                }
                montar(&turnos, None)
            }
            outro => return Err(format!("agente desconhecido: {outro}")),
        };
        Ok((mensagens, meta))
    }

    /// O argumento aponta para um Arquivo sensível (caminho em `*path*`/`*file*` ou palavra de um
    /// comando)?
    fn toca_arquivo_sensivel(entrada: &Value) -> bool {
        fn palavras_sensiveis(texto: &str) -> bool {
            texto.split_whitespace().any(|p| {
                let limpo = p.trim_matches(|c: char| matches!(c, '"' | '\'' | '`' | ';' | '|'));
                !limpo.is_empty() && eh_sensivel_texto(limpo)
            })
        }
        match entrada {
            Value::Object(mapa) => mapa.iter().any(|(chave, valor)| {
                let chave = chave.to_ascii_lowercase();
                match valor {
                    Value::String(s) if chave.contains("path") || chave.contains("file") => {
                        eh_sensivel_texto(s.trim())
                    }
                    Value::String(s) if chave.contains("command") || chave == "cmd" => {
                        palavras_sensiveis(s)
                    }
                    Value::Array(lista) if chave.contains("command") => lista
                        .iter()
                        .filter_map(Value::as_str)
                        .any(palavras_sensiveis),
                    Value::Object(_) | Value::Array(_) => toca_arquivo_sensivel(valor),
                    _ => false,
                }
            }),
            Value::Array(lista) => lista.iter().any(toca_arquivo_sensivel),
            _ => false,
        }
    }

    fn mensagem_ferramenta(chamada: &ChamadaFerramenta, momento_ms: i64) -> MensagemExtraida {
        let argumentos = serde_json::to_string(&chamada.entrada).unwrap_or_default();
        let texto = cortar_armazenado(
            &format!("{} {argumentos}", chamada.nome),
            LIMITE_ARGUMENTOS_ARMAZENADOS,
        );
        let saida = if toca_arquivo_sensivel(&chamada.entrada) {
            Some(SAIDA_SENSIVEL.to_string())
        } else {
            chamada.resultado.as_deref().map(|r| {
                let r = if chamada.erro {
                    format!("[erro] {r}")
                } else {
                    r.to_string()
                };
                cortar_armazenado(&r, LIMITE_SAIDA_ARMAZENADA)
            })
        };
        MensagemExtraida {
            papel: Papel::Ferramenta,
            ferramenta: Some(chamada.nome.clone()),
            texto,
            saida,
            momento_ms,
        }
    }

    /// Junta os turnos (pedido e respostas) com as chamadas de ferramenta em ordem de momento.
    /// Sem chamadas (Codex, Grok Build, `.db` do Antigravity), os comandos e arquivos do turno
    /// viram um resumo curto.
    pub fn montar(
        turnos: &[Turno],
        chamadas: Option<&[ChamadaFerramenta]>,
    ) -> Vec<MensagemExtraida> {
        let mut saida = Vec::new();
        let lista = chamadas.unwrap_or(&[]);
        let mut cursor = 0;
        for (i, turno) in turnos.iter().enumerate() {
            let inicio_ms = turno.inicio.timestamp_millis();
            let proximo = turnos.get(i + 1).map(|t| t.inicio);
            if !turno.texto_usuario.trim().is_empty() {
                saida.push(MensagemExtraida {
                    papel: Papel::Usuario,
                    ferramenta: None,
                    texto: cortar_armazenado(turno.texto_usuario.trim(), LIMITE_TEXTO_ARMAZENADO),
                    saida: None,
                    momento_ms: inicio_ms,
                });
            }
            let mut ultimo = inicio_ms;
            while cursor < lista.len() {
                let chamada = &lista[cursor];
                if let (Some(m), Some(p)) = (chamada.momento, proximo) {
                    if m >= p {
                        break;
                    }
                }
                ultimo = chamada
                    .momento
                    .map(|m| m.timestamp_millis())
                    .unwrap_or(ultimo)
                    .max(inicio_ms);
                saida.push(mensagem_ferramenta(chamada, ultimo));
                cursor += 1;
            }
            if chamadas.is_none()
                && (!turno.comandos.is_empty() || !turno.arquivos_modificados.is_empty())
            {
                let mut partes = Vec::new();
                if !turno.comandos.is_empty() {
                    partes.push(format!("Comandos: {}", turno.comandos.join("; ")));
                }
                if !turno.arquivos_modificados.is_empty() {
                    partes.push(format!(
                        "Arquivos modificados: {}",
                        turno.arquivos_modificados.join(", ")
                    ));
                }
                saida.push(MensagemExtraida {
                    papel: Papel::Ferramenta,
                    ferramenta: Some("resumo".to_string()),
                    texto: cortar_armazenado(&partes.join("\n"), LIMITE_ARGUMENTOS_ARMAZENADOS),
                    saida: None,
                    momento_ms: ultimo,
                });
            }
            for texto in &turno.textos_assistente {
                let texto = texto.trim();
                if texto.is_empty() {
                    continue;
                }
                saida.push(MensagemExtraida {
                    papel: Papel::Assistente,
                    ferramenta: None,
                    texto: cortar_armazenado(texto, LIMITE_TEXTO_ARMAZENADO),
                    saida: None,
                    momento_ms: ultimo,
                });
            }
        }
        // Chamadas sem turno nenhum (transcript só com ferramentas).
        if turnos.is_empty() {
            for chamada in lista {
                let momento = chamada.momento.map_or(0, |m| m.timestamp_millis());
                saida.push(mensagem_ferramenta(chamada, momento));
            }
        }
        saida
    }
}

#[cfg(feature = "recall")]
pub use leitura::{ler_com_meta, listar_fontes, MetaLida};

#[cfg(not(feature = "recall"))]
/// Sem a feature `recall`, não há fonte nenhuma.
pub fn listar_fontes(_fontes: &FontesRecall) -> Vec<FonteRecall> {
    Vec::new()
}

#[cfg(not(feature = "recall"))]
/// Metadados que só o conteúdo traz (vazio sem a feature `recall`).
#[derive(Debug, Default)]
pub struct MetaLida {
    pub classe: Option<Classe>,
    pub cwd: Option<String>,
    pub titulo: Option<String>,
}

#[cfg(not(feature = "recall"))]
/// Sem a feature `recall`, nada é lido.
pub fn ler_com_meta(_fonte: &FonteRecall) -> Result<(Vec<MensagemExtraida>, MetaLida), String> {
    Ok((Vec::new(), MetaLida::default()))
}
