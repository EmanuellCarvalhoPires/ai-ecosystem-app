//! Fila de ociosidade do Revisor em segundo plano (AIE-249): lê o spool sem apagar, junta os
//! eventos da mesma sessão (coalescing: o retrato mais recente dos contadores, com o momento do
//! primeiro evento guardado para o teto de espera) e decide, por regras puras, quando revisar.

use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};

use chrono::{DateTime, Duration, Utc};
use serde::{Deserialize, Serialize};

use crate::config::ConfigRevisor;
use crate::revisor::captura::{
    chave_sessao, gravar_evento, ler_momento, momento, EventoRevisor, EVENTO_MANUAL,
};

/// Dias sem atividade nova depois dos quais um item que nunca atingiu o limiar é descartado.
pub const DIAS_DESCARTE: i64 = 3;

/// Sessões acumuladas na fila.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct ItemFila {
    pub agente: String,
    pub sessao: String,
    pub cwd: Option<String>,
    pub transcript_path: Option<String>,
    /// Momento do primeiro evento acumulado (base do teto de espera).
    pub primeiro_em: String,
    /// Momento do evento mais recente (base da janela de ociosidade).
    pub ultimo_em: String,
    pub turnos: u64,
    pub ferramentas: u64,
    pub fim_sessao: bool,
    pub manual: bool,
    /// Arquivos do spool que compõem o item.
    #[serde(skip)]
    pub arquivos: Vec<PathBuf>,
}

impl ItemFila {
    /// Chave `agente/sessão`.
    pub fn chave(&self) -> String {
        chave_sessao(&self.agente, &self.sessao)
    }
}

/// Situação da última revisão de uma sessão (base dos limiares).
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct EstadoSessao {
    pub turnos: u64,
    pub ferramentas: u64,
    pub revisado_em: String,
}

/// Por que um item foi revisado.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Motivo {
    /// `/refine` ou "Revisar agora".
    Manual,
    /// Limiar de turnos ou ferramentas atingido e sessão ociosa.
    Limiar,
    /// Sessão encerrada com atividade relevante, depois da janela de ociosidade.
    FimSessao,
    /// Limiar atingido e o teto de espera estourou sem ociosidade.
    TetoEspera,
}

/// O que fazer com um item.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Decisao {
    Disparar(Motivo),
    Esperar,
    /// Sessão encerrada sem atividade relevante ou parada há dias abaixo do limiar.
    Descartar,
}

/// Lê os eventos do spool (sem apagar), na ordem dos nomes. Arquivos ilegíveis são apagados.
pub fn ler_spool(pasta: &Path) -> Vec<(PathBuf, EventoRevisor)> {
    let Ok(entradas) = fs::read_dir(pasta) else {
        return Vec::new();
    };
    let mut arquivos: Vec<(String, PathBuf)> = entradas
        .filter_map(|e| e.ok())
        .filter(|e| e.file_type().is_ok_and(|t| t.is_file()))
        .filter_map(|e| {
            let nome = e.file_name().to_string_lossy().into_owned();
            nome.ends_with(".json").then(|| (nome, e.path()))
        })
        .collect();
    arquivos.sort_by(|a, b| a.0.cmp(&b.0));
    let mut saida = Vec::new();
    for (_, caminho) in arquivos {
        let lido = fs::read(&caminho)
            .ok()
            .and_then(|b| serde_json::from_slice::<EventoRevisor>(&b).ok())
            .filter(|e| !e.sessao.trim().is_empty() && ler_momento(&e.recebido_em).is_some());
        match lido {
            Some(evento) => saida.push((caminho, evento)),
            None => {
                let _ = fs::remove_file(&caminho);
            }
        }
    }
    saida
}

/// Junta os eventos por sessão: contadores e caminhos do evento mais recente, o momento do
/// primeiro evento e as marcas de fim de sessão e disparo manual de qualquer um deles.
pub fn coalescer(eventos: Vec<(PathBuf, EventoRevisor)>) -> Vec<ItemFila> {
    let mut mapa: BTreeMap<String, ItemFila> = BTreeMap::new();
    for (caminho, ev) in eventos {
        let primeiro = ev
            .primeiro_em
            .clone()
            .unwrap_or_else(|| ev.recebido_em.clone());
        let chave = chave_sessao(&ev.agente, &ev.sessao);
        match mapa.get_mut(&chave) {
            None => {
                mapa.insert(
                    chave,
                    ItemFila {
                        agente: ev.agente.clone(),
                        sessao: ev.sessao.clone(),
                        cwd: ev.cwd.clone(),
                        transcript_path: ev.transcript_path.clone(),
                        primeiro_em: primeiro,
                        ultimo_em: ev.recebido_em.clone(),
                        turnos: ev.turnos,
                        ferramentas: ev.ferramentas,
                        fim_sessao: ev.fim_sessao,
                        manual: ev.manual || ev.evento == EVENTO_MANUAL,
                        arquivos: vec![caminho],
                    },
                );
            }
            Some(item) => {
                if antes(&primeiro, &item.primeiro_em) {
                    item.primeiro_em = primeiro;
                }
                if !antes(&ev.recebido_em, &item.ultimo_em) {
                    item.ultimo_em = ev.recebido_em.clone();
                    // Manual não traz contadores próprios: não rebaixa o retrato da sessão.
                    if ev.evento != EVENTO_MANUAL {
                        item.turnos = item.turnos.max(ev.turnos);
                        item.ferramentas = item.ferramentas.max(ev.ferramentas);
                    }
                    if ev.cwd.is_some() {
                        item.cwd = ev.cwd.clone();
                    }
                    if ev.transcript_path.is_some() {
                        item.transcript_path = ev.transcript_path.clone();
                    }
                } else if ev.evento != EVENTO_MANUAL {
                    item.turnos = item.turnos.max(ev.turnos);
                    item.ferramentas = item.ferramentas.max(ev.ferramentas);
                }
                item.fim_sessao |= ev.fim_sessao;
                item.manual |= ev.manual || ev.evento == EVENTO_MANUAL;
                item.arquivos.push(caminho);
            }
        }
    }
    mapa.into_values().collect()
}

fn antes(a: &str, b: &str) -> bool {
    match (ler_momento(a), ler_momento(b)) {
        (Some(x), Some(y)) => x < y,
        _ => a < b,
    }
}

/// Decide o que fazer com um item, pela configuração e pela última revisão da sessão.
pub fn decidir(
    item: &ItemFila,
    revisado: Option<&EstadoSessao>,
    agora: DateTime<Utc>,
    config: &ConfigRevisor,
) -> Decisao {
    if item.manual {
        return Decisao::Disparar(Motivo::Manual);
    }
    let base = revisado.cloned().unwrap_or_default();
    let novos_turnos = item.turnos.saturating_sub(base.turnos);
    let novas_ferramentas = item.ferramentas.saturating_sub(base.ferramentas);
    let atingiu =
        novos_turnos >= config.limiar_turnos || novas_ferramentas >= config.limiar_ferramentas;
    let ultimo = ler_momento(&item.ultimo_em).unwrap_or(agora);
    let primeiro = ler_momento(&item.primeiro_em).unwrap_or(ultimo);
    let ocioso = agora - ultimo >= Duration::seconds(config.janela_ociosidade_seg as i64);
    if item.fim_sessao {
        let relevante = atingiu || novos_turnos >= config.minimo_turnos_fim_sessao;
        return match (relevante, ocioso) {
            (false, _) => Decisao::Descartar,
            (true, true) => Decisao::Disparar(Motivo::FimSessao),
            (true, false) => Decisao::Esperar,
        };
    }
    if atingiu && ocioso {
        return Decisao::Disparar(Motivo::Limiar);
    }
    if atingiu && agora - primeiro >= Duration::seconds(config.teto_espera_seg as i64) {
        return Decisao::Disparar(Motivo::TetoEspera);
    }
    if !atingiu && agora - ultimo >= Duration::days(DIAS_DESCARTE) {
        return Decisao::Descartar;
    }
    Decisao::Esperar
}

/// Troca os vários arquivos de um item por um único evento coalescido (com `primeiro_em`), para
/// o spool não crescer numa sessão longa. Só mexe quando há mais de um arquivo.
pub fn compactar(pasta_spool: &Path, item: &mut ItemFila) {
    if item.arquivos.len() < 2 {
        return;
    }
    let evento = EventoRevisor {
        evento: if item.fim_sessao {
            crate::revisor::captura::EVENTO_FIM_SESSAO.to_string()
        } else {
            crate::revisor::captura::EVENTO_STOP.to_string()
        },
        agente: item.agente.clone(),
        sessao: item.sessao.clone(),
        cwd: item.cwd.clone(),
        transcript_path: item.transcript_path.clone(),
        recebido_em: item.ultimo_em.clone(),
        primeiro_em: Some(item.primeiro_em.clone()),
        turnos: item.turnos,
        ferramentas: item.ferramentas,
        fim_sessao: item.fim_sessao,
        manual: item.manual,
    };
    if let Some(novo) = gravar_evento(pasta_spool, &evento) {
        for antigo in item.arquivos.drain(..) {
            if antigo != novo {
                let _ = fs::remove_file(antigo);
            }
        }
        item.arquivos.push(novo);
    }
}

/// Grava um evento manual (`/refine` ou "Revisar agora") no spool.
pub fn enfileirar_manual(
    pasta_spool: &Path,
    agente: &str,
    sessao: &str,
    cwd: Option<String>,
    transcript_path: Option<String>,
    agora: DateTime<Utc>,
) -> Option<PathBuf> {
    gravar_evento(
        pasta_spool,
        &EventoRevisor {
            evento: EVENTO_MANUAL.to_string(),
            agente: agente.to_string(),
            sessao: sessao.to_string(),
            cwd,
            transcript_path,
            recebido_em: momento(agora),
            primeiro_em: None,
            turnos: 0,
            ferramentas: 0,
            fim_sessao: false,
            manual: true,
        },
    )
}

#[cfg(test)]
mod testes {
    use super::*;
    use chrono::TimeZone;

    fn ev(sessao: &str, em: DateTime<Utc>, turnos: u64, ferramentas: u64) -> EventoRevisor {
        EventoRevisor {
            evento: "Stop".into(),
            agente: "claude".into(),
            sessao: sessao.into(),
            cwd: None,
            transcript_path: Some(format!("C:/t/{sessao}.jsonl")),
            recebido_em: momento(em),
            primeiro_em: None,
            turnos,
            ferramentas,
            fim_sessao: false,
            manual: false,
        }
    }

    fn t0() -> DateTime<Utc> {
        Utc.with_ymd_and_hms(2026, 12, 21, 10, 0, 0).unwrap()
    }

    fn config() -> ConfigRevisor {
        ConfigRevisor {
            janela_ociosidade_seg: 300,
            teto_espera_seg: 3_600,
            limiar_turnos: 5,
            limiar_ferramentas: 20,
            minimo_turnos_fim_sessao: 2,
            ..Default::default()
        }
    }

    #[test]
    fn coalesce_guarda_o_primeiro_momento_e_o_retrato_mais_novo() {
        let a = ev("s1", t0(), 1, 2);
        let b = ev("s1", t0() + Duration::minutes(10), 4, 9);
        let c = ev("s2", t0(), 1, 0);
        let itens = coalescer(vec![
            (PathBuf::from("b"), b),
            (PathBuf::from("a"), a),
            (PathBuf::from("c"), c),
        ]);
        assert_eq!(itens.len(), 2);
        let s1 = &itens[0];
        assert_eq!(s1.primeiro_em, momento(t0()));
        assert_eq!(s1.ultimo_em, momento(t0() + Duration::minutes(10)));
        assert_eq!((s1.turnos, s1.ferramentas), (4, 9));
        assert_eq!(s1.arquivos.len(), 2);
    }

    #[test]
    fn decide_por_limiar_ociosidade_teto_e_fim_de_sessao() {
        let cfg = config();
        let mut item = coalescer(vec![(PathBuf::from("a"), ev("s", t0(), 6, 0))]).remove(0);
        // Limiar atingido, mas ainda ativa.
        assert_eq!(
            decidir(&item, None, t0() + Duration::seconds(60), &cfg),
            Decisao::Esperar
        );
        // Ociosa: dispara.
        assert_eq!(
            decidir(&item, None, t0() + Duration::seconds(301), &cfg),
            Decisao::Disparar(Motivo::Limiar)
        );
        // Já revisada com esses contadores: espera atividade nova.
        let revisado = EstadoSessao {
            turnos: 6,
            ferramentas: 0,
            revisado_em: momento(t0()),
        };
        assert_eq!(
            decidir(&item, Some(&revisado), t0() + Duration::seconds(301), &cfg),
            Decisao::Esperar
        );
        // Sem ociosidade, mas o primeiro evento passou do teto: dispara.
        item.ultimo_em = momento(t0() + Duration::minutes(59));
        assert_eq!(
            decidir(&item, None, t0() + Duration::minutes(61), &cfg),
            Decisao::Disparar(Motivo::TetoEspera)
        );
        // Fim de sessão relevante depois da janela; irrelevante é descartado.
        item.fim_sessao = true;
        assert_eq!(
            decidir(&item, None, t0() + Duration::minutes(59), &cfg),
            Decisao::Esperar
        );
        assert_eq!(
            decidir(&item, None, t0() + Duration::minutes(65), &cfg),
            Decisao::Disparar(Motivo::FimSessao)
        );
        item.turnos = 1;
        assert_eq!(
            decidir(&item, None, t0() + Duration::minutes(65), &cfg),
            Decisao::Descartar
        );
    }

    #[test]
    fn manual_dispara_sem_esperar_ociosidade() {
        let cfg = config();
        let dir = tempfile::tempdir().unwrap();
        enfileirar_manual(dir.path(), "claude", "s9", None, None, t0()).unwrap();
        let itens = coalescer(ler_spool(dir.path()));
        assert_eq!(
            decidir(&itens[0], None, t0(), &cfg),
            Decisao::Disparar(Motivo::Manual)
        );
    }

    #[test]
    fn compactar_deixa_um_arquivo_com_o_primeiro_momento() {
        let dir = tempfile::tempdir().unwrap();
        gravar_evento(dir.path(), &ev("s1", t0(), 1, 1)).unwrap();
        gravar_evento(dir.path(), &ev("s1", t0() + Duration::minutes(5), 2, 3)).unwrap();
        fs::write(dir.path().join("000000000000001-zzzzzz.json"), b"{ruim").unwrap();
        let mut item = coalescer(ler_spool(dir.path())).remove(0);
        compactar(dir.path(), &mut item);
        let restantes = ler_spool(dir.path());
        assert_eq!(restantes.len(), 1);
        assert_eq!(restantes[0].1.primeiro_em, Some(momento(t0())));
        assert_eq!(restantes[0].1.turnos, 2);
    }
}
