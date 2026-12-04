//! Sincronização das conversas do Antigravity (Gemini) com o motor de logs.

use std::collections::{BTreeMap, HashMap};
use std::fs;
use std::path::{Path, PathBuf};

use crate::antigravity::decodificar_passos_com_imagens;
use crate::antigravity_banco::{
    carimbo_banco, ler_passos_com_midia, ler_resumos, ler_workspace_do_blob, ResumoConversa,
};
use crate::antigravity_transcript::{eh_chamada_do_app, ler_transcript_full_com_imagens};
use crate::motor::{Motor, OpcoesSync, ResultadoSync, SessaoExterna, StatusSync};
use crate::nota::Agente;
use crate::subnotas::ler_carimbo_arquivo;

const NOMES_HOMES: &[&str] = &["antigravity", "antigravity-cli", "antigravity-ide"];

#[derive(Default)]
struct FontesConversa {
    transcript: Option<PathBuf>,
    banco: Option<PathBuf>,
}

/// Devolve as pastas existentes do Antigravity dentro de `<pasta_pessoal>/.gemini`.
pub fn homes_antigravity(pasta_pessoal: &Path) -> Vec<PathBuf> {
    let gemini = pasta_pessoal.join(".gemini");
    NOMES_HOMES
        .iter()
        .map(|nome| gemini.join(nome))
        .filter(|p| p.is_dir())
        .collect()
}

fn caminho_transcript_conversa(home: &Path, id: &str) -> PathBuf {
    home.join("brain")
        .join(id)
        .join(".system_generated")
        .join("logs")
        .join("transcript_full.jsonl")
}

fn id_valido(id: &str) -> bool {
    !id.is_empty() && id != "." && id != ".." && !id.contains(['/', '\\'])
}

fn coletar_fontes_home(home: &Path, so_id: Option<&str>) -> BTreeMap<String, FontesConversa> {
    let mut mapa: BTreeMap<String, FontesConversa> = BTreeMap::new();

    if let Some(alvo) = so_id {
        let id = alvo.trim();
        if !id_valido(id) {
            return mapa;
        }
        let mut fontes = FontesConversa::default();
        let t = caminho_transcript_conversa(home, id);
        if t.is_file() {
            fontes.transcript = Some(t);
        }
        let db = home.join("conversations").join(format!("{id}.db"));
        if db.is_file() {
            fontes.banco = Some(db);
        }
        if fontes.transcript.is_some() || fontes.banco.is_some() {
            mapa.insert(id.to_string(), fontes);
        }
        return mapa;
    }

    if let Ok(entradas) = fs::read_dir(home.join("brain")) {
        for entrada in entradas.flatten() {
            let dir = entrada.path();
            if !dir.is_dir() {
                continue;
            }
            let Some(id) = dir.file_name().and_then(|n| n.to_str()) else {
                continue;
            };
            if !id_valido(id) {
                continue;
            }
            let t = dir
                .join(".system_generated")
                .join("logs")
                .join("transcript_full.jsonl");
            if t.is_file() {
                mapa.entry(id.to_string()).or_default().transcript = Some(t);
            }
        }
    }

    if let Ok(entradas) = fs::read_dir(home.join("conversations")) {
        for entrada in entradas.flatten() {
            let arq = entrada.path();
            if !arq.is_file() {
                continue;
            }
            let Some(nome) = arq.file_name().and_then(|n| n.to_str()) else {
                continue;
            };
            let Some(id) = nome.strip_suffix(".db") else {
                continue;
            };
            if id_valido(id) {
                let id_str = id.to_string();
                mapa.entry(id_str).or_default().banco = Some(arq);
            }
        }
    }

    mapa
}

fn erro_sync(id: String, detalhe: String) -> ResultadoSync {
    ResultadoSync {
        sessao: id,
        status: StatusSync::Erro,
        entradas_adicionadas: 0,
        nota: None,
        detalhe: Some(detalhe),
    }
}

fn ignorada_sync(id: String, motivo: &str) -> ResultadoSync {
    ResultadoSync {
        sessao: id,
        status: StatusSync::Ignorada,
        entradas_adicionadas: 0,
        nota: None,
        detalhe: Some(motivo.to_string()),
    }
}

/// Enumera e sincroniza as conversas do Antigravity presentes nas pastas `homes`.
///
/// Prefere `transcript_full.jsonl` quando existe e usa `<id>.db` como reserva.
/// Quando `so_id` é informado, restringe a sincronização à conversa correspondente.
pub fn sincronizar_antigravity(
    motor: &Motor,
    homes: &[PathBuf],
    op: OpcoesSync,
    so_id: Option<&str>,
) -> Vec<ResultadoSync> {
    let mut resultados = Vec::new();

    for home in homes {
        let fontes_por_id = coletar_fontes_home(home, so_id);
        if fontes_por_id.is_empty() {
            continue;
        }

        let resumos: HashMap<String, ResumoConversa> =
            ler_resumos(&home.join("conversation_summaries.db"))
                .into_iter()
                .map(|r| (r.id.clone(), r))
                .collect();

        for (id, fontes) in fontes_por_id {
            if fontes.transcript.is_none() && fontes.banco.is_none() {
                continue;
            }

            let resumo = resumos.get(&id);
            if resumo.is_some_and(|r| r.aninhada) {
                if so_id.is_some() {
                    resultados.push(ignorada_sync(id, "conversa_aninhada"));
                }
                continue;
            }

            let workspace = resumo
                .and_then(|r| r.workspaces.first().cloned())
                .or_else(|| fontes.banco.as_deref().and_then(ler_workspace_do_blob));

            let Some(cwd) = workspace else {
                resultados.push(ignorada_sync(id, "sem_workspace"));
                continue;
            };

            let (turnos, imagens_por_turno, caminho_fonte, tamanho, mtime_ms) =
                if let Some(ref caminho_t) = fontes.transcript {
                    let carimbo = match ler_carimbo_arquivo(caminho_t) {
                        Ok(c) => c,
                        Err(err) => {
                            resultados.push(erro_sync(
                                id,
                                format!("Falha ao ler metadados de {}: {err}", caminho_t.display()),
                            ));
                            continue;
                        }
                    };
                    let bytes = match fs::read(caminho_t) {
                        Ok(b) => b,
                        Err(err) => {
                            resultados.push(erro_sync(
                                id,
                                format!("Falha ao ler transcript {}: {err}", caminho_t.display()),
                            ));
                            continue;
                        }
                    };
                    let texto = String::from_utf8_lossy(&bytes);
                    let (turnos, imagens) = ler_transcript_full_com_imagens(&texto);
                    (
                        turnos,
                        imagens,
                        caminho_t.clone(),
                        carimbo.tamanho,
                        carimbo.mtime_ms,
                    )
                } else if let Some(ref caminho_db) = fontes.banco {
                    let Some((tam, mtime)) = carimbo_banco(caminho_db) else {
                        resultados.push(erro_sync(
                            id,
                            format!("Falha ao ler metadados de {}", caminho_db.display()),
                        ));
                        continue;
                    };
                    let passos = match ler_passos_com_midia(caminho_db) {
                        Ok(p) => p,
                        Err(err) => {
                            resultados.push(erro_sync(
                                id,
                                format!("Falha ao ler banco {}: {err}", caminho_db.display()),
                            ));
                            continue;
                        }
                    };
                    let (turnos, imagens) = decodificar_passos_com_imagens(&passos);
                    (turnos, imagens, caminho_db.clone(), tam, mtime)
                } else {
                    continue;
                };

            if eh_chamada_do_app(&turnos) {
                if so_id.is_some() {
                    resultados.push(ignorada_sync(id, "chamada_do_app"));
                }
                continue;
            }

            let sessao = SessaoExterna {
                agente: Agente::Gemini,
                id,
                id_host: None,
                turnos,
                cwd: Some(cwd),
                titulo: resumo.and_then(|r| r.titulo.clone()),
                caminho_fonte,
                tamanho,
                mtime_ms,
            };
            resultados.push(motor.sincronizar_externa_com_imagens(sessao, imagens_por_turno, op));
        }
    }

    resultados
}
