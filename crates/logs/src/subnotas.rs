//! Sincronização de subnotas de subagentes e utilitários atômicos de escrita de notas.

use std::collections::BTreeMap;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Mutex, PoisonError};
use std::time::{SystemTime, UNIX_EPOCH};

use ai_ecosystem_core::pastas::{garantir_pasta, gravar_atomico};
use chrono::SecondsFormat;

use crate::adocao;
use crate::checkpoints::{Checkpoint, Checkpoints};
use crate::formato::{
    formatar_resposta_com_redator, formatar_solicitacao_com_redator, truncar_prompt_subagente,
    DadosResposta, DadosSolicitacao,
};
use crate::imagens::{gravar_imagens_pendentes, preparar_imagens_turno, ImagensTurnoMd};
use crate::localizador::Localizador;
use crate::nota::{
    acrescentar_entradas, adicionar_a_lista, caminho_unico, montar_nota_com_redator, nome_arquivo,
    Agente, CabecalhoNota, EntradaNota,
};
use crate::redator::{redigir_com_redator, Redator};
use crate::tempo::carimbo_entrada;
use crate::titulo::{
    gerar_titulo_entrada_com_redator, limpar_titulo_cabecalho, normalizar_nome_sessao,
    DadosTurnoTitulo,
};
use crate::transcript::{analisar_texto_completo, nome_base, OpcoesTranscript, Turno};

static CONTADOR_TMP: AtomicU64 = AtomicU64::new(0);

/// Carimbo físico completo de um arquivo para detectar alterações concorrentes entre leitura e gravação.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct CarimboArquivo {
    pub tamanho: u64,
    pub mtime: Option<SystemTime>,
    pub mtime_ms: u64,
}

pub(crate) fn ler_carimbo_arquivo(caminho: &Path) -> io::Result<CarimboArquivo> {
    let meta = fs::metadata(caminho)?;
    let mtime = meta.modified().ok();
    let mtime_ms = mtime
        .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
        .map_or(0, |d| u64::try_from(d.as_millis()).unwrap_or(u64::MAX));
    Ok(CarimboArquivo {
        tamanho: meta.len(),
        mtime,
        mtime_ms,
    })
}

/// Grava uma nota nova criando pastas ausentes por arquivo temporário único na mesma pasta + rename.
pub(crate) fn gravar_nota_nova(caminho: &Path, conteudo: &str) -> io::Result<()> {
    if let Some(pai) = caminho.parent() {
        garantir_pasta(pai).map_err(io::Error::other)?;
    }
    let seq = CONTADOR_TMP.fetch_add(1, Ordering::Relaxed);
    let pid = std::process::id();
    let mut os = caminho.as_os_str().to_os_string();
    os.push(format!(".tmp-{pid}-{seq}"));
    let temporario = PathBuf::from(os);
    if let Err(err) = fs::write(&temporario, conteudo.as_bytes()) {
        let _ = fs::remove_file(&temporario);
        return Err(err);
    }
    if let Err(err) = fs::rename(&temporario, caminho) {
        let _ = fs::remove_file(&temporario);
        return Err(err);
    }
    Ok(())
}

/// Re-lê uma nota existente logo antes de escrever, aplica `transformar` e grava com `gravar_atomico`.
///
/// Se tamanho ou mtime mudar entre a leitura e a escrita, relê e refaz a transformação uma vez.
pub(crate) fn atualizar_nota_atomico<T, F>(
    caminho: &Path,
    mut transformar: F,
) -> io::Result<(T, bool)>
where
    F: FnMut(&str) -> (String, T),
{
    for tentativa in 0..2 {
        let antes = ler_carimbo_arquivo(caminho)?;
        let bruto = fs::read_to_string(caminho)?;
        let sem_bom = bruto.strip_prefix('\u{feff}').unwrap_or(&bruto);
        let (novo, resultado) = transformar(sem_bom);
        if novo == sem_bom {
            return Ok((resultado, false));
        }

        let agora = ler_carimbo_arquivo(caminho)?;
        if tentativa == 0 && (agora.tamanho != antes.tamanho || agora.mtime != antes.mtime) {
            continue;
        }

        gravar_atomico(caminho, novo.as_bytes()).map_err(io::Error::other)?;
        return Ok((resultado, true));
    }

    unreachable!("o laço executa no máximo duas tentativas")
}

/// Monta uma `EntradaNota` formatada e redigida para um turno, incluindo embeds `![[...]]` de imagens.
pub(crate) fn montar_entrada_com_imagens(
    turno: &Turno,
    contexto_titulo: &str,
    deslocamento_min: Option<i32>,
    imagens_md: &ImagensTurnoMd,
    redator: Option<&Redator>,
) -> EntradaNota {
    let carimbo = carimbo_entrada(turno.inicio, deslocamento_min);
    let dados_titulo = DadosTurnoTitulo::from(turno);
    let bruto_titulo = gerar_titulo_entrada_com_redator(&dados_titulo, contexto_titulo, redator);
    let limpo = redigir_com_redator(&limpar_titulo_cabecalho(&bruto_titulo), redator);
    let titulo = if limpo.trim().is_empty() {
        "Solicitação do usuário".to_string()
    } else {
        limpo
    };

    let solicitacao = redigir_com_redator(
        &formatar_solicitacao_com_redator(
            &DadosSolicitacao {
                texto_usuario: turno.texto_usuario.clone(),
                texto_bruto: turno.texto_usuario.clone(),
                imagens: turno.imagens,
            },
            &imagens_md.usuario,
            redator,
        ),
        redator,
    );
    let resposta = redigir_com_redator(
        &formatar_resposta_com_redator(
            &DadosResposta {
                textos_assistente: turno.textos_assistente.clone(),
                arquivos_modificados: turno.arquivos_modificados.clone(),
            },
            &imagens_md.assistente,
            redator,
        ),
        redator,
    );

    EntradaNota {
        carimbo,
        titulo,
        solicitacao,
        resposta,
    }
}

pub(crate) fn normalizar_barra_str(caminho: &Path) -> String {
    caminho.to_string_lossy().replace('\\', "/")
}

pub(crate) fn caminho_relativo_com_barra(base: &Path, alvo: &Path) -> Option<String> {
    alvo.strip_prefix(base)
        .ok()
        .map(|rel| rel.to_string_lossy().replace('\\', "/"))
}

pub(crate) fn nome_nota_sem_ext(caminho_relativo: &str) -> String {
    let base = caminho_relativo
        .rsplit_once('/')
        .map_or(caminho_relativo, |(_, arq)| arq);
    base.strip_suffix(".md").unwrap_or(base).to_string()
}

/// Dados de entrada para sincronização das subnotas de subagentes de uma sessão pai.
pub struct ContextoSubagentes<'a> {
    pub saida: &'a Path,
    pub sessao_id: &'a str,
    pub caminho_transcript_pai: &'a Path,
    pub nota_pai_rel: &'a str,
    pub projeto: Option<&'a str>,
    pub localizador: &'a Localizador,
    pub checkpoints: &'a Mutex<Checkpoints>,
    pub deslocamento_min: Option<i32>,
    pub pastas_busca: &'a [PathBuf],
    pub redator: Option<&'a Redator>,
}

/// Sincroniza as subnotas de todos os subagentes concluídos vinculados à sessão pai.
pub fn sincronizar_subagentes(ctx: &ContextoSubagentes<'_>) {
    let nome_pai = nome_nota_sem_ext(ctx.nota_pai_rel);
    let pasta_subagentes = match ctx.nota_pai_rel.rsplit_once('/') {
        Some((dir, _)) if !dir.is_empty() => format!("{dir}/Subagentes"),
        _ => "Subagentes".to_string(),
    };

    let mut vinculados: Vec<String> = Vec::new();

    for sub in ctx
        .localizador
        .listar_subagentes(ctx.caminho_transcript_pai)
    {
        if !sub.concluido {
            continue;
        }
        let Ok(carimbo) = ler_carimbo_arquivo(&sub.caminho) else {
            continue;
        };

        let chave = Checkpoints::chave_subagente(ctx.sessao_id, &sub.id_agente);
        let host_sub = format!("agent-{}", sub.id_agente);

        let conhecido = {
            let guarda = ctx
                .checkpoints
                .lock()
                .unwrap_or_else(PoisonError::into_inner);
            guarda.obter(&chave).cloned()
        };

        let mut nota_existente = conhecido
            .as_ref()
            .and_then(|cp| cp.nota_log.as_ref())
            .filter(|rel| ctx.saida.join(rel).is_file())
            .cloned();

        if nota_existente.is_none() {
            if let Some(achada) = adocao::procurar_por_sessao(
                ctx.saida,
                ctx.pastas_busca,
                std::slice::from_ref(&host_sub),
            ) {
                nota_existente = caminho_relativo_com_barra(ctx.saida, &achada);
            }
        }

        if let Some(ref rel) = nota_existente {
            if conhecido
                .as_ref()
                .is_some_and(|cp| cp.offset == carimbo.tamanho)
            {
                vinculados.push(nome_nota_sem_ext(rel));
                continue;
            }
        }

        let Ok(texto) = fs::read_to_string(&sub.caminho) else {
            continue;
        };
        let (estado, imagens_por_turno) = analisar_texto_completo(
            &texto,
            &OpcoesTranscript {
                incluir_sidechain: true,
            },
        );
        if estado.turnos.is_empty() {
            continue;
        }

        let turnos: Vec<Turno> = estado
            .turnos
            .into_iter()
            .map(|mut t| {
                t.texto_usuario = truncar_prompt_subagente(&t.texto_usuario);
                t
            })
            .collect();

        let titulo_bruto = sub
            .descricao
            .as_deref()
            .filter(|s| !s.trim().is_empty())
            .or(sub.tipo.as_deref())
            .filter(|s| !s.trim().is_empty())
            .unwrap_or("Subagente");
        let titulo_base_norm =
            normalizar_nome_sessao(&redigir_com_redator(titulo_bruto, ctx.redator));
        let titulo_curto = if titulo_base_norm.trim().is_empty() {
            "Subagente".to_string()
        } else {
            titulo_base_norm
        };
        let titulo_nota = format!("Subagente - {titulo_curto}");

        let mut caminhos_planejados = std::collections::HashSet::new();
        let mut entradas: Vec<EntradaNota> = Vec::with_capacity(turnos.len());
        let mut gravacoes = Vec::new();
        for (idx, t) in turnos.iter().enumerate() {
            let imgs = imagens_por_turno.get(idx).map(Vec::as_slice).unwrap_or(&[]);
            let (refs, gravs) =
                preparar_imagens_turno(ctx.saida, &host_sub, imgs, &mut caminhos_planejados);
            gravacoes.extend(gravs);
            entradas.push(montar_entrada_com_imagens(
                t,
                &titulo_curto,
                ctx.deslocamento_min,
                &refs,
                ctx.redator,
            ));
        }
        let ultimo = &turnos[turnos.len() - 1];
        let hash_ultimo = entradas.last().map_or_default(EntradaNota::cabecalho);
        let ultimo_utc = ultimo.inicio.to_rfc3339_opts(SecondsFormat::Millis, true);
        let caminho_jsonl = normalizar_barra_str(&sub.caminho);

        let nota_final_rel = match nota_existente {
            Some(rel) => {
                let alvo = ctx.saida.join(&rel);
                let Ok(((adicionadas, pendentes), gravou)) =
                    atualizar_nota_atomico(&alvo, |conteudo| {
                        let (novo, qtd) = acrescentar_entradas(conteudo, &entradas);
                        let pendentes = if qtd > 0 {
                            gravacoes
                                .iter()
                                .filter(|g| {
                                    let embed = format!("![[{}]]", g.caminho_relativo);
                                    novo.contains(&embed) && !conteudo.contains(&embed)
                                })
                                .cloned()
                                .collect()
                        } else {
                            Vec::new()
                        };
                        (novo, (qtd, pendentes))
                    })
                else {
                    continue;
                };
                if gravou && adicionadas > 0 && gravar_imagens_pendentes(&pendentes).is_err() {
                    continue;
                }
                rel
            }
            None => {
                let primeiro_instante = turnos[0].inicio;
                let nome_arq = nome_arquivo(primeiro_instante, &titulo_nota, ctx.deslocamento_min);
                let pasta_abs = ctx.saida.join(&pasta_subagentes);
                let caminho_alvo =
                    caminho_unico(&pasta_abs, &nome_arq, &sub.id_agente, &|p| p.exists());

                let mut props_extras = vec![("sessao_pai".to_string(), ctx.sessao_id.to_string())];
                if let Some(ref tipo) = sub.tipo {
                    if !tipo.trim().is_empty() {
                        props_extras.push(("subagente_tipo".to_string(), tipo.clone()));
                    }
                }
                if let Some(ref modelo) = sub.modelo {
                    if !modelo.trim().is_empty() {
                        props_extras.push(("modelo".to_string(), modelo.clone()));
                    }
                }

                let cab = CabecalhoNota {
                    agente: Agente::Claude,
                    tags_extras: vec!["subagente".to_string()],
                    up: vec![nome_pai.clone()],
                    sessao: host_sub.clone(),
                    props_extras,
                    jsonl: Some(nome_base(&caminho_jsonl)),
                    jsonl_caminho: Some(caminho_jsonl.clone()),
                    projeto: ctx.projeto.map(str::to_string),
                    branches: Vec::new(),
                    tickets: Vec::new(),
                    prs: Vec::new(),
                    projetos_citados: Vec::new(),
                    subagentes: Vec::new(),
                    forks: Vec::new(),
                };
                if gravar_imagens_pendentes(&gravacoes).is_err() {
                    continue;
                }
                let conteudo =
                    montar_nota_com_redator(&titulo_nota, &cab, &[], &entradas, ctx.redator);
                if gravar_nota_nova(&caminho_alvo, &conteudo).is_err() {
                    continue;
                }
                adocao::registrar(ctx.saida, &host_sub, &caminho_alvo);
                let Some(rel) = caminho_relativo_com_barra(ctx.saida, &caminho_alvo) else {
                    continue;
                };
                rel
            }
        };

        let novo_cp = Checkpoint {
            sessao: chave.clone(),
            host_session_id: host_sub,
            caminho_transcript: caminho_jsonl.clone(),
            offset: carimbo.tamanho,
            mtime_ms: carimbo.mtime_ms as f64,
            hash_ultimo_registro: hash_ultimo,
            ultimo_registro_utc: Some(ultimo_utc),
            tem_turno_pendente: None,
            nota_log: Some(nota_final_rel.clone()),
            projeto: ctx.projeto.map(str::to_string),
            ignorada: None,
            apagada_pelo_usuario: None,
            titulo_pendente: None,
            branches_pendentes: Vec::new(),
            jsonl_registrado: Some(caminho_jsonl),
            fork_registrado: None,
            motivo_ignorada: None,
            extras: conhecido.map_or_else(BTreeMap::new, |c| c.extras),
        };
        {
            let mut guarda = ctx
                .checkpoints
                .lock()
                .unwrap_or_else(PoisonError::into_inner);
            guarda.definir(chave, novo_cp);
        }

        vinculados.push(nome_nota_sem_ext(&nota_final_rel));
    }

    if !vinculados.is_empty() {
        let caminho_pai = ctx.saida.join(ctx.nota_pai_rel);
        let _ = atualizar_nota_atomico(&caminho_pai, |conteudo| {
            let mut texto = conteudo.to_string();
            for item in &vinculados {
                texto = adicionar_a_lista(&texto, "subagentes", item);
            }
            (texto, ())
        });
    }
}
