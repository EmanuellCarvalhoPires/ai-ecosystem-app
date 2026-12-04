//! Sync automático por repositório (AIE-230): ativação com confirmação única,
//! filtros glob com exclusão absoluta de credenciais, execução da rodada (stage, commit,
//! pull com estratégia configurada, push e submódulos), tratamento de conflitos e falhas,
//! e registro de rodadas em `git-sync.sqlite` (retenção de 500 por repositório).

use std::path::{Path, PathBuf};
use std::sync::Arc;

use ai_ecosystem_core::segredos::CofreSegredos;
use chrono::{DateTime, Local, Utc};
use globset::{Glob, GlobSet, GlobSetBuilder};
use rusqlite::{params, Connection};
use serde::{Deserialize, Serialize};
use uuid::Uuid;

use crate::cadastro::{
    carregar_cadastro, conferir_acesso, obter_repositorio, resolver_raiz_e_subpasta,
    salvar_cadastro, EstrategiaPull, FiltrosSyncRepo, ModoFiltro, ModoSync, PausadoPor,
    RepositorioCadastrado, ResultadoConferenciaAcesso,
};
use crate::erros::{ErroGit, ResultadoGit};
use crate::executor::{ExecutorGit, OpcoesGit};
use crate::guardas::eh_caminho_sensivel;
use crate::painel::{
    formatar_erro_remoto, renderizar_modelo_mensagem, resolver_credencial_opcional, status_painel,
};

/// Nome do banco SQLite de rodadas do sync na pasta de dados.
pub const ARQUIVO_SYNC_SQLITE: &str = "git-sync.sqlite";
/// Retenção máxima de rodadas por repositório (seção 6.2).
pub const RETENCAO_RODADAS_POR_REPO: usize = 500;

/// Origem do disparo de uma rodada de sync.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum GatilhoSync {
    Intervalo,
    AposEdicao,
    Abertura,
    Manual,
}

impl GatilhoSync {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Intervalo => "intervalo",
            Self::AposEdicao => "apos_edicao",
            Self::Abertura => "abertura",
            Self::Manual => "manual",
        }
    }

    pub fn parse(texto: &str) -> Self {
        match texto {
            "apos_edicao" => Self::AposEdicao,
            "abertura" => Self::Abertura,
            "manual" => Self::Manual,
            _ => Self::Intervalo,
        }
    }
}

/// Resultado final de uma rodada de sync.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ResultadoSync {
    Ok,
    SemMudancas,
    Conflito,
    Falhou,
}

impl ResultadoSync {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Ok => "ok",
            Self::SemMudancas => "sem_mudancas",
            Self::Conflito => "conflito",
            Self::Falhou => "falhou",
        }
    }

    pub fn parse(texto: &str) -> Self {
        match texto {
            "ok" => Self::Ok,
            "sem_mudancas" => Self::SemMudancas,
            "conflito" => Self::Conflito,
            _ => Self::Falhou,
        }
    }
}

/// Registro persistido de uma rodada de sync (seção 6.2).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RodadaSync {
    pub id: String,
    pub repositorio_id: String,
    pub inicio: String,
    pub fim: String,
    pub gatilho: GatilhoSync,
    pub resultado: ResultadoSync,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub commit: Option<String>,
    pub arquivos: usize,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub erro: Option<String>,
    #[serde(default)]
    pub stash_mantido: bool,
}

/// Retorno detalhado da execução de uma rodada de sync.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RespostaRodadaSync {
    pub rodada: RodadaSync,
    pub conflitos: Vec<String>,
    pub protegidos_ignorados: Vec<String>,
    pub pausado_por_conflito: bool,
}

/// Gera o texto padronizado da confirmação única para ligar o sync de um repositório.
pub fn gerar_texto_confirmacao_sync(repo: &RepositorioCadastrado) -> String {
    let quando = match repo.sync.modo {
        ModoSync::Intervalo => format!("a cada {} minuto(s)", repo.sync.minutos),
        ModoSync::AposEdicao => format!("{} minuto(s) após a última edição", repo.sync.minutos),
    };
    let mut etapas = vec!["Preparar alterações (sem credenciais)", "Criar commit"];
    if repo.sync.fazer_pull {
        etapas.push("Trazer do remoto (pull)");
    }
    if repo.sync.fazer_push {
        etapas.push("Enviar para o remoto (push)");
    }
    format!(
        "Autorizo o sync automático do repositório \"{}\" ({}) para o remoto \"{}\" na branch \"{}\", {}, executando: {}.",
        repo.nome,
        repo.pasta,
        repo.remoto,
        repo.branch,
        quando,
        etapas.join(" -> ")
    )
}

/// Valida que o repositório tem um remoto configurado com URL válida e acessível (`git ls-remote`)
/// antes de ligar ou salvar o sync automático.
pub async fn validar_remoto_para_sync(
    git: &ExecutorGit,
    cofre: Option<&Arc<dyn CofreSegredos>>,
    pasta_dados: &Path,
    repo: &RepositorioCadastrado,
) -> ResultadoGit<ResultadoConferenciaAcesso> {
    conferir_acesso(git, cofre, Some(pasta_dados), repo).await
}

/// Valida a URL e confirma o repositório remoto antes de ligar o sync automático.
pub async fn ligar_sync_validado(
    git: &ExecutorGit,
    cofre: Option<&Arc<dyn CofreSegredos>>,
    pasta_dados: &Path,
    repositorio_id: &str,
    confirmacao: Option<String>,
) -> ResultadoGit<RepositorioCadastrado> {
    let repo = obter_repositorio(pasta_dados, repositorio_id)?;
    let conferencia = validar_remoto_para_sync(git, cofre, pasta_dados, &repo).await?;
    if !conferencia.ok {
        return Err(ErroGit::argumento(format!(
            "Não foi possível ligar o sync automático: {}",
            conferencia.mensagem
        )));
    }
    ligar_sync(pasta_dados, repositorio_id, confirmacao)
}

/// Liga o sync automático de um repositório registrando data e texto confirmado (Constituição 1.3.0, princípio II).
pub fn ligar_sync(
    pasta_dados: &Path,
    repositorio_id: &str,
    confirmacao: Option<String>,
) -> ResultadoGit<RepositorioCadastrado> {
    let mut lista = carregar_cadastro(pasta_dados)?;
    let Some(repo) = lista.iter_mut().find(|r| r.id == repositorio_id) else {
        return Err(ErroGit::argumento(format!(
            "Repositório não encontrado: {repositorio_id}"
        )));
    };
    let texto_confirmado = confirmacao
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(ToString::to_string)
        .unwrap_or_else(|| gerar_texto_confirmacao_sync(repo));

    repo.sync.ativo = true;
    repo.sync.ativado_em = Some(Utc::now().to_rfc3339());
    repo.sync.confirmacao = Some(texto_confirmado);
    repo.sync.pausado_por = None;

    let atualizado = repo.clone();
    salvar_cadastro(pasta_dados, &lista)?;
    Ok(atualizado)
}

/// Desliga o sync automático e revoga a confirmação registrada.
pub fn desligar_sync(
    pasta_dados: &Path,
    repositorio_id: &str,
) -> ResultadoGit<RepositorioCadastrado> {
    let mut lista = carregar_cadastro(pasta_dados)?;
    let Some(repo) = lista.iter_mut().find(|r| r.id == repositorio_id) else {
        return Err(ErroGit::argumento(format!(
            "Repositório não encontrado: {repositorio_id}"
        )));
    };
    repo.sync.ativo = false;
    repo.sync.ativado_em = None;
    repo.sync.confirmacao = None;
    repo.sync.pausado_por = None;

    let atualizado = repo.clone();
    salvar_cadastro(pasta_dados, &lista)?;
    Ok(atualizado)
}

/// Retoma o sync de um repositório pausado por conflito, somente se não houver mais conflitos.
pub async fn retomar_sync(
    git: &ExecutorGit,
    pasta_dados: &Path,
    repositorio_id: &str,
) -> ResultadoGit<RepositorioCadastrado> {
    let repo = obter_repositorio(pasta_dados, repositorio_id)?;
    let st = status_painel(git, &repo).await?;
    if !st.em_conflito.is_empty() {
        return Err(ErroGit::git_falhou(format!(
            "Ainda existem {} arquivo(s) em conflito. Resolva os conflitos antes de retomar o sync.",
            st.em_conflito.len()
        )));
    }
    let mut lista = carregar_cadastro(pasta_dados)?;
    let Some(item) = lista.iter_mut().find(|r| r.id == repositorio_id) else {
        return Err(ErroGit::argumento(format!(
            "Repositório não encontrado: {repositorio_id}"
        )));
    };
    item.sync.pausado_por = None;
    let atualizado = item.clone();
    salvar_cadastro(pasta_dados, &lista)?;
    Ok(atualizado)
}

/// Indica se um repositório tem rodada atrasada para executar ao abrir o app.
pub fn precisa_rodada_atrasada(repo: &RepositorioCadastrado, agora: DateTime<Utc>) -> bool {
    if !repo.sync.ativo || repo.sync.pausado_por.is_some() {
        return false;
    }
    if repo.sync.modo != ModoSync::Intervalo {
        return false;
    }
    let Some(ultima) = repo
        .sync
        .ultima_rodada_em
        .as_deref()
        .and_then(|s| DateTime::parse_from_rfc3339(s).ok())
        .map(|d| d.with_timezone(&Utc))
    else {
        return true;
    };
    let decorrido = agora.signed_duration_since(ultima);
    decorrido.num_seconds() >= (repo.sync.minutos as i64) * 60
}

/// Compila os globs de filtro do sync.
pub fn compilar_filtros(filtros: &FiltrosSyncRepo) -> ResultadoGit<GlobSet> {
    let mut builder = GlobSetBuilder::new();
    for padrao in &filtros.globs {
        let limpo = padrao.trim();
        if limpo.is_empty() {
            continue;
        }
        let glob = Glob::new(limpo)
            .map_err(|e| ErroGit::argumento(format!("Padrão glob inválido \"{limpo}\": {e}")))?;
        builder.add(glob);
    }
    builder
        .build()
        .map_err(|e| ErroGit::argumento(format!("Falha ao compilar filtros glob: {e}")))
}

/// Verifica se um caminho relativo pode entrar no stage do sync automático.
/// Arquivos de credenciais retornam `false` SEMPRE, independentemente dos globs.
pub fn arquivo_permitido_no_sync(
    caminho: &str,
    filtros: &FiltrosSyncRepo,
    globset: &GlobSet,
) -> bool {
    if eh_caminho_sensivel(caminho) {
        return false;
    }
    let tem_globs = filtros.globs.iter().any(|g| !g.trim().is_empty());
    if !tem_globs {
        return true;
    }
    let normalizado = caminho.replace('\\', "/");
    let casou = globset.is_match(&normalizado);
    match filtros.modo {
        ModoFiltro::Excluir => !casou,
        ModoFiltro::Incluir => casou,
    }
}

/// Caminho do banco SQLite de rodadas.
pub fn caminho_banco_sync(pasta_dados: &Path) -> PathBuf {
    pasta_dados.join(ARQUIVO_SYNC_SQLITE)
}

fn abrir_banco_sync(pasta_dados: &Path) -> ResultadoGit<Connection> {
    if let Some(pai) = caminho_banco_sync(pasta_dados).parent() {
        std::fs::create_dir_all(pai).map_err(|e| {
            ErroGit::git_falhou(format!("Falha ao criar pasta de dados do sync: {e}"))
        })?;
    }
    let conn = Connection::open(caminho_banco_sync(pasta_dados)).map_err(|e| {
        ErroGit::git_falhou(format!("Falha ao abrir banco de rodadas do sync: {e}"))
    })?;
    conn.execute_batch(
        "
        PRAGMA journal_mode = WAL;
        CREATE TABLE IF NOT EXISTS rodadas_sync (
            id TEXT PRIMARY KEY,
            repositorio_id TEXT NOT NULL,
            inicio TEXT NOT NULL,
            fim TEXT NOT NULL,
            gatilho TEXT NOT NULL,
            resultado TEXT NOT NULL,
            commit_hash TEXT,
            arquivos INTEGER NOT NULL,
            erro TEXT,
            stash_mantido INTEGER NOT NULL DEFAULT 0
        );
        CREATE INDEX IF NOT EXISTS idx_rodadas_repo_inicio
            ON rodadas_sync(repositorio_id, inicio DESC);
        ",
    )
    .map_err(|e| ErroGit::git_falhou(format!("Falha ao preparar tabela de rodadas: {e}")))?;
    Ok(conn)
}

/// Persiste uma rodada de sync e aplica a retenção de 500 rodadas por repositório.
pub fn registrar_rodada(pasta_dados: &Path, rodada: &RodadaSync) -> ResultadoGit<()> {
    let conn = abrir_banco_sync(pasta_dados)?;
    conn.execute(
        "INSERT INTO rodadas_sync
            (id, repositorio_id, inicio, fim, gatilho, resultado, commit_hash, arquivos, erro, stash_mantido)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10)",
        params![
            rodada.id,
            rodada.repositorio_id,
            rodada.inicio,
            rodada.fim,
            rodada.gatilho.as_str(),
            rodada.resultado.as_str(),
            rodada.commit,
            rodada.arquivos as i64,
            rodada.erro,
            if rodada.stash_mantido { 1 } else { 0 },
        ],
    )
    .map_err(|e| ErroGit::git_falhou(format!("Falha ao gravar rodada de sync: {e}")))?;

    conn.execute(
        "DELETE FROM rodadas_sync
         WHERE repositorio_id = ?1
           AND id NOT IN (
             SELECT id FROM rodadas_sync
             WHERE repositorio_id = ?1
             ORDER BY inicio DESC
             LIMIT ?2
           )",
        params![rodada.repositorio_id, RETENCAO_RODADAS_POR_REPO as i64],
    )
    .map_err(|e| ErroGit::git_falhou(format!("Falha ao aplicar retenção de rodadas: {e}")))?;

    Ok(())
}

/// Lista as rodadas mais recentes de um repositório.
pub fn listar_rodadas(
    pasta_dados: &Path,
    repositorio_id: &str,
    limite: usize,
) -> ResultadoGit<Vec<RodadaSync>> {
    let caminho = caminho_banco_sync(pasta_dados);
    if !caminho.exists() {
        return Ok(Vec::new());
    }
    let conn = abrir_banco_sync(pasta_dados)?;
    let lim = limite.clamp(1, RETENCAO_RODADAS_POR_REPO) as i64;
    let mut stmt = conn
        .prepare(
            "SELECT id, repositorio_id, inicio, fim, gatilho, resultado, commit_hash, arquivos, erro, stash_mantido
             FROM rodadas_sync
             WHERE repositorio_id = ?1
             ORDER BY inicio DESC
             LIMIT ?2",
        )
        .map_err(|e| ErroGit::git_falhou(format!("Falha ao consultar rodadas: {e}")))?;

    let rows = stmt
        .query_map(params![repositorio_id, lim], |row| {
            let gatilho_str: String = row.get(4)?;
            let resultado_str: String = row.get(5)?;
            let arquivos_i64: i64 = row.get(7)?;
            let stash_int: i64 = row.get(9)?;
            Ok(RodadaSync {
                id: row.get(0)?,
                repositorio_id: row.get(1)?,
                inicio: row.get(2)?,
                fim: row.get(3)?,
                gatilho: GatilhoSync::parse(&gatilho_str),
                resultado: ResultadoSync::parse(&resultado_str),
                commit: row.get(6)?,
                arquivos: arquivos_i64.max(0) as usize,
                erro: row.get(8)?,
                stash_mantido: stash_int != 0,
            })
        })
        .map_err(|e| ErroGit::git_falhou(format!("Falha ao ler rodadas: {e}")))?;

    let mut saida = Vec::new();
    for r in rows.flatten() {
        saida.push(r);
    }
    Ok(saida)
}

/// Executa uma rodada completa de sync para o repositório informado:
/// stage (com filtros + exclusão de credenciais) -> commit -> pull (estratégia) -> push -> submódulos.
pub async fn executar_rodada_sync(
    git: &ExecutorGit,
    cofre: Option<&Arc<dyn CofreSegredos>>,
    pasta_dados: &Path,
    repo: &RepositorioCadastrado,
    gatilho: GatilhoSync,
) -> ResultadoGit<RespostaRodadaSync> {
    let inicio = Utc::now().to_rfc3339();
    let id_rodada = Uuid::new_v4().to_string();
    let (raiz, _) = resolver_raiz_e_subpasta(git, repo).await?;
    let globset = compilar_filtros(&repo.filtros)?;

    let mut protegidos_ignorados = Vec::new();
    let mut commit_criado: Option<String> = None;
    let mut qtd_arquivos_commitados: usize = 0;
    let mut stash_criado = false;
    let mut stash_mantido = false;
    let mut aviso_stash: Option<String> = None;

    // 0. Verifica conflitos já existentes
    let st_inicial = status_painel(git, repo).await?;
    if !st_inicial.em_conflito.is_empty() {
        let conflitos: Vec<String> = st_inicial
            .em_conflito
            .into_iter()
            .map(|i| i.caminho)
            .collect();
        marcar_pausado_conflito(pasta_dados, &repo.id)?;
        let rodada = RodadaSync {
            id: id_rodada,
            repositorio_id: repo.id.clone(),
            inicio,
            fim: Utc::now().to_rfc3339(),
            gatilho,
            resultado: ResultadoSync::Conflito,
            commit: None,
            arquivos: 0,
            erro: Some(format!(
                "Sync pausado: existem {} arquivo(s) em conflito aguardando resolução.",
                conflitos.len()
            )),
            stash_mantido: false,
        };
        registrar_rodada(pasta_dados, &rodada)?;
        return Ok(RespostaRodadaSync {
            rodada,
            conflitos,
            protegidos_ignorados,
            pausado_por_conflito: true,
        });
    }

    // 1. Stage + Commit (exceto no gatilho `abertura`, que só faz pull ao abrir o app)
    if gatilho != GatilhoSync::Abertura {
        let mut elegiveis = Vec::new();
        for item in &st_inicial.alteracoes {
            if item.protegido {
                protegidos_ignorados.push(item.caminho.clone());
                continue;
            }
            if arquivo_permitido_no_sync(&item.caminho, &repo.filtros, &globset) {
                elegiveis.push(item.caminho.clone());
            }
        }

        if !elegiveis.is_empty() {
            let mut args = vec!["add".to_string(), "--".to_string()];
            args.extend(elegiveis.iter().cloned());
            git.executar_owned(&raiz, &args, OpcoesGit::default())
                .await?;
        }

        let st_apos_add = status_painel(git, repo).await?;
        // Garante que nenhum arquivo sensível já no stage seja commitado automaticamente se não foi pedido
        let staged_seguros: Vec<String> = st_apos_add
            .preparados
            .iter()
            .filter(|i| !i.protegido)
            .map(|i| i.caminho.clone())
            .collect();

        if !staged_seguros.is_empty() {
            qtd_arquivos_commitados = staged_seguros.len();
            let msg = renderizar_modelo_mensagem(
                &repo.modelo_mensagem,
                &repo.nome,
                qtd_arquivos_commitados,
                Local::now(),
            );
            let mut args_commit = vec![
                "commit".to_string(),
                "-m".to_string(),
                msg,
                "--".to_string(),
            ];
            args_commit.extend(staged_seguros);
            git.executar_owned(&raiz, &args_commit, OpcoesGit::default())
                .await?;
            let hash = git
                .executar(&raiz, &["rev-parse", "--short", "HEAD"])
                .await
                .unwrap_or_default()
                .trim()
                .to_string();
            if !hash.is_empty() {
                commit_criado = Some(hash);
            }
        }
    }

    let head_antes_pull = git
        .executar(&raiz, &["rev-parse", "HEAD"])
        .await
        .ok()
        .map(|s| s.trim().to_string());

    // 2. Se for fazer pull com rebase e sobraram alterações rastreadas na worktree, guarda em stash
    let deve_fazer_pull = gatilho == GatilhoSync::Abertura || repo.sync.fazer_pull;
    if deve_fazer_pull && repo.estrategia_pull == EstrategiaPull::Rebase {
        let st_pre_pull = status_painel(git, repo).await?;
        let tem_rastreado_sujo = st_pre_pull.alteracoes.iter().any(|a| a.rastreado)
            || !st_pre_pull.preparados.is_empty();
        if tem_rastreado_sujo {
            let res_stash = git
                .executar(&raiz, &["stash", "push", "-m", "aie-sync-auto"])
                .await;
            if let Ok(out) = res_stash {
                if !out.contains("No local changes to save") {
                    stash_criado = true;
                }
            }
        }
    }

    // 3. Pull com a estratégia configurada
    let remoto = if repo.remoto.trim().is_empty() {
        "origin"
    } else {
        repo.remoto.trim()
    };

    if deve_fazer_pull {
        let credencial = match resolver_credencial_opcional(cofre, repo.secret.as_deref()) {
            Ok(c) => c,
            Err(erro) => {
                if stash_criado {
                    (stash_mantido, aviso_stash) = tentar_devolver_stash(git, &raiz).await;
                }
                let msg = git.redigir(&erro.to_string());
                let rodada = finalizar_rodada_falha(
                    pasta_dados,
                    &repo.id,
                    id_rodada,
                    inicio,
                    gatilho,
                    commit_criado,
                    qtd_arquivos_commitados,
                    anexar_aviso_stash(msg, aviso_stash),
                    stash_mantido,
                )?;
                return Ok(RespostaRodadaSync {
                    rodada,
                    conflitos: Vec::new(),
                    protegidos_ignorados,
                    pausado_por_conflito: false,
                });
            }
        };

        let mut args_pull = vec![
            "pull".to_string(),
            repo.estrategia_pull.flag_git().to_string(),
            remoto.to_string(),
        ];
        if !repo.branch.trim().is_empty() {
            args_pull.push(repo.branch.trim().to_string());
        }

        let res_pull = git
            .executar_owned(
                &raiz,
                &args_pull,
                OpcoesGit {
                    credencial,
                    permitir_flags_internas: true,
                    ..OpcoesGit::default()
                },
            )
            .await;

        if let Err(erro) = res_pull {
            if let ErroGit::GitAusente(m) = erro {
                return Err(ErroGit::GitAusente(m));
            }
            let st_erro = status_painel(git, repo).await.ok();
            let conflitos: Vec<String> = st_erro
                .map(|s| s.em_conflito.into_iter().map(|i| i.caminho).collect())
                .unwrap_or_default();
            let msg = git.redigir(&erro.to_string());

            if !conflitos.is_empty() {
                // Em conflito, nunca devolve o stash por cima dos marcadores; mantém o stash se criado
                if stash_criado {
                    stash_mantido = true;
                    aviso_stash = Some(
                        "Alterações guardadas em stash foram mantidas para evitar perda durante o conflito."
                            .to_string(),
                    );
                }
                marcar_pausado_conflito(pasta_dados, &repo.id)?;
                let detalhe = anexar_aviso_stash(
                    format!(
                        "Conflito no pull em {} arquivo(s). O sync deste repositório foi pausado.",
                        conflitos.len()
                    ),
                    aviso_stash,
                );
                let rodada = RodadaSync {
                    id: id_rodada,
                    repositorio_id: repo.id.clone(),
                    inicio,
                    fim: Utc::now().to_rfc3339(),
                    gatilho,
                    resultado: ResultadoSync::Conflito,
                    commit: commit_criado,
                    arquivos: qtd_arquivos_commitados,
                    erro: Some(detalhe),
                    stash_mantido,
                };
                registrar_rodada(pasta_dados, &rodada)?;
                return Ok(RespostaRodadaSync {
                    rodada,
                    conflitos,
                    protegidos_ignorados,
                    pausado_por_conflito: true,
                });
            }

            if stash_criado {
                (stash_mantido, aviso_stash) = tentar_devolver_stash(git, &raiz).await;
            }
            let erro_fmt = formatar_erro_remoto(repo.secret.as_deref(), &msg);
            let rodada = finalizar_rodada_falha(
                pasta_dados,
                &repo.id,
                id_rodada,
                inicio,
                gatilho,
                commit_criado,
                qtd_arquivos_commitados,
                anexar_aviso_stash(erro_fmt, aviso_stash),
                stash_mantido,
            )?;
            return Ok(RespostaRodadaSync {
                rodada,
                conflitos: Vec::new(),
                protegidos_ignorados,
                pausado_por_conflito: false,
            });
        }
    }

    // Devolve o stash se criado antes do pull
    if stash_criado {
        (stash_mantido, aviso_stash) = tentar_devolver_stash(git, &raiz).await;
    }

    let head_depois_pull = git
        .executar(&raiz, &["rev-parse", "HEAD"])
        .await
        .ok()
        .map(|s| s.trim().to_string());
    let pull_trouxe_algo = head_antes_pull != head_depois_pull;

    // 4. Push (exceto no gatilho `abertura`)
    let mut fez_push = false;
    if gatilho != GatilhoSync::Abertura && repo.sync.fazer_push {
        let st_push = status_painel(git, repo).await?;
        let precisa_enviar = commit_criado.is_some() || st_push.ahead > 0;
        if precisa_enviar {
            if st_push.upstream.is_none() {
                let rodada = finalizar_rodada_falha(
                    pasta_dados,
                    &repo.id,
                    id_rodada,
                    inicio,
                    gatilho,
                    commit_criado,
                    qtd_arquivos_commitados,
                    anexar_aviso_stash(
                        "A branch atual não tem upstream configurado. Faça o primeiro envio pelo painel de controle de versão para ligar a branch ao remoto."
                            .to_string(),
                        aviso_stash,
                    ),
                    stash_mantido,
                )?;
                return Ok(RespostaRodadaSync {
                    rodada,
                    conflitos: Vec::new(),
                    protegidos_ignorados,
                    pausado_por_conflito: false,
                });
            }

            let credencial = match resolver_credencial_opcional(cofre, repo.secret.as_deref()) {
                Ok(c) => c,
                Err(erro) => {
                    let msg = git.redigir(&erro.to_string());
                    let rodada = finalizar_rodada_falha(
                        pasta_dados,
                        &repo.id,
                        id_rodada,
                        inicio,
                        gatilho,
                        commit_criado,
                        qtd_arquivos_commitados,
                        anexar_aviso_stash(msg, aviso_stash),
                        stash_mantido,
                    )?;
                    return Ok(RespostaRodadaSync {
                        rodada,
                        conflitos: Vec::new(),
                        protegidos_ignorados,
                        pausado_por_conflito: false,
                    });
                }
            };

            let branch = st_push
                .branch
                .filter(|b| !b.is_empty())
                .unwrap_or_else(|| repo.branch.clone());
            let mut args_push = vec!["push".to_string(), remoto.to_string()];
            if !branch.is_empty() {
                args_push.push(branch);
            }

            if let Err(erro) = git
                .executar_owned(
                    &raiz,
                    &args_push,
                    OpcoesGit {
                        credencial,
                        ..OpcoesGit::default()
                    },
                )
                .await
            {
                if let ErroGit::GitAusente(m) = erro {
                    return Err(ErroGit::GitAusente(m));
                }
                let msg = git.redigir(&erro.to_string());
                let erro_fmt = formatar_erro_remoto(repo.secret.as_deref(), &msg);
                let rodada = finalizar_rodada_falha(
                    pasta_dados,
                    &repo.id,
                    id_rodada,
                    inicio,
                    gatilho,
                    commit_criado,
                    qtd_arquivos_commitados,
                    anexar_aviso_stash(erro_fmt, aviso_stash),
                    stash_mantido,
                )?;
                return Ok(RespostaRodadaSync {
                    rodada,
                    conflitos: Vec::new(),
                    protegidos_ignorados,
                    pausado_por_conflito: false,
                });
            }
            fez_push = true;
        }
    }

    // 5. Submódulos (se habilitado no repositório)
    if repo.submodulos {
        let credencial = resolver_credencial_opcional(cofre, repo.secret.as_deref())
            .ok()
            .flatten();
        let _ = git
            .executar_com_opcoes(
                &raiz,
                &["submodule", "update", "--init", "--recursive"],
                OpcoesGit {
                    credencial,
                    ..OpcoesGit::default()
                },
            )
            .await;
    }

    let resultado = if commit_criado.is_some() || pull_trouxe_algo || fez_push {
        ResultadoSync::Ok
    } else {
        ResultadoSync::SemMudancas
    };

    let fim = Utc::now().to_rfc3339();
    atualizar_ultima_rodada(pasta_dados, &repo.id, &fim)?;

    let rodada = RodadaSync {
        id: id_rodada,
        repositorio_id: repo.id.clone(),
        inicio,
        fim,
        gatilho,
        resultado,
        commit: commit_criado,
        arquivos: qtd_arquivos_commitados,
        erro: aviso_stash,
        stash_mantido,
    };
    registrar_rodada(pasta_dados, &rodada)?;

    Ok(RespostaRodadaSync {
        rodada,
        conflitos: Vec::new(),
        protegidos_ignorados,
        pausado_por_conflito: false,
    })
}

async fn tentar_devolver_stash(git: &ExecutorGit, raiz: &Path) -> (bool, Option<String>) {
    match git.executar(raiz, &["stash", "pop"]).await {
        Ok(_) => (false, None),
        Err(_) => (
            true,
            Some(
                "O stash criado durante o sync não pôde ser devolvido automaticamente e foi mantido na lista de stashes."
                    .to_string(),
            ),
        ),
    }
}

fn anexar_aviso_stash(principal: String, aviso: Option<String>) -> String {
    match aviso {
        Some(a) => format!("{principal} {a}"),
        None => principal,
    }
}

#[allow(clippy::too_many_arguments)]
fn finalizar_rodada_falha(
    pasta_dados: &Path,
    repositorio_id: &str,
    id_rodada: String,
    inicio: String,
    gatilho: GatilhoSync,
    commit: Option<String>,
    arquivos: usize,
    erro: String,
    stash_mantido: bool,
) -> ResultadoGit<RodadaSync> {
    let fim = Utc::now().to_rfc3339();
    let _ = atualizar_ultima_rodada(pasta_dados, repositorio_id, &fim);
    let rodada = RodadaSync {
        id: id_rodada,
        repositorio_id: repositorio_id.to_string(),
        inicio,
        fim,
        gatilho,
        resultado: ResultadoSync::Falhou,
        commit,
        arquivos,
        erro: Some(erro),
        stash_mantido,
    };
    registrar_rodada(pasta_dados, &rodada)?;
    Ok(rodada)
}

fn marcar_pausado_conflito(pasta_dados: &Path, repositorio_id: &str) -> ResultadoGit<()> {
    let mut lista = carregar_cadastro(pasta_dados)?;
    if let Some(item) = lista.iter_mut().find(|r| r.id == repositorio_id) {
        item.sync.pausado_por = Some(PausadoPor::Conflito);
        item.sync.ultima_rodada_em = Some(Utc::now().to_rfc3339());
        salvar_cadastro(pasta_dados, &lista)?;
    }
    Ok(())
}

fn atualizar_ultima_rodada(
    pasta_dados: &Path,
    repositorio_id: &str,
    instante: &str,
) -> ResultadoGit<()> {
    let mut lista = carregar_cadastro(pasta_dados)?;
    if let Some(item) = lista.iter_mut().find(|r| r.id == repositorio_id) {
        item.sync.ultima_rodada_em = Some(instante.to_string());
        salvar_cadastro(pasta_dados, &lista)?;
    }
    Ok(())
}
