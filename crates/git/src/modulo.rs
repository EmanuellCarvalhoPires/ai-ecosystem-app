//! Módulo nativo `ai-git-tools` (`ModuloNativo` + `FabricaModulo`): catálogo e despacho das 29
//! tools `git_*` (16 locais, 9 de provedores GitHub/Bitbucket e 4 de histórico do projeto).

use std::collections::{HashMap, HashSet};
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::{Duration, Instant};

use ai_ecosystem_core::catalogo::ToolCatalogo;
use ai_ecosystem_core::compartilhado::ServicosCompartilhados;
use ai_ecosystem_core::erros::Resultado;
use ai_ecosystem_core::mcp::Futuro;
use ai_ecosystem_core::nativos::{ContextoModulo, FabricaModulo, ModuloNativo};
use ai_ecosystem_core::segredos::CofreSegredos;
use chrono::{DateTime, Utc};
use serde_json::{json, Map, Value};

use crate::aliases::normalizar_args;
use crate::credencial::{redigir_texto, resolver_credencial_cofre, CredencialGit};
use crate::erros::{de_erro, falha, falha_com_dados, ok, ok_com_extras, ErroGit, ResultadoGit};
use crate::executor::{ExecutorGit, OpcoesGit, SinalCancelamento};
use crate::guardas::{validar_nome_ref, validar_nome_ref_sintaxe, validar_revisao};
use crate::historico::{
    gerar_changelog, gerar_grafo, id_branch, id_commit, id_pr, registrar_evento, salvar_svg_grafo,
    sincronizar_projeto_local, EventoDev, LIMITE_GRAFO_PADRAO, TIPOS_EVENTO,
};
use crate::local::escrita::{
    git_add, git_checkout, git_clone, git_commit, git_fetch, git_merge, git_pull, git_push,
    git_revert, git_stash, git_tag, ResultadoMergeLocal, ResultadoRevert, ResultadoStash,
    ResultadoTag,
};
use crate::local::leitura::{
    analisar_alvo_diff, analisar_ls_remote, branch_atual, git_blame, git_branches, git_diff,
    git_log, InfoBranch, InfoCommit, OpcoesBlame, OpcoesDiff, OpcoesLog,
};
use crate::local::status::{git_info_remoto, git_status, EntradaStatus};
use crate::provedores::bitbucket::ClienteBitbucket;
use crate::provedores::github::{criar_repo_github, ClienteGithub};
use crate::provedores::http::{dica_fora_da_lista, localizar_secret_provedor, ContextoHttp};
use crate::provedores::tipos::{
    AtivoRelease, EstadoPr, EstrategiaMerge, InfoPipeline, InfoPr, UrlsProvedores,
};
use crate::repositorios::{
    casar_projeto, esta_dentro, ler_remoto, listar_projetos_cofre, resolver_repositorio,
    IdProvedor, InfoProjeto, OpcoesResolucao, ReferenciaRemota, RepositorioResolvido,
};
use crate::schemas;
use crate::MODULO;

const UNTRACKED_TEXTO_MAX: usize = 30;
const UNTRACKED_DADOS_MAX: usize = 100;
const MAX_DIFF_PR_PADRAO: usize = 200_000;
const MAX_DIFF_PR_LIMITE: usize = 5_000_000;
const MAX_ATIVO_BYTES: usize = 10 * 1024 * 1024;
const MAX_FALHAS_ESPERA: u32 = 3;

/// Opções configuráveis do módulo (usadas em testes e na inicialização do app).
#[derive(Clone, Default)]
pub struct ConfigModuloGit {
    pub urls_provedores: UrlsProvedores,
    pub secret_github: Option<String>,
    pub secret_bitbucket: Option<String>,
    pub permitir_qualquer_pasta: bool,
    pub permitir_url_local_clone: bool,
    pub binario_git: Option<PathBuf>,
    pub askpass_exe: Option<PathBuf>,
    pub intervalo_espera_min_ms: Option<u64>,
}

/// Módulo nativo `ai-git-tools`.
pub struct ModuloGit {
    pasta_cofre: PathBuf,
    pasta_dados: PathBuf,
    pastas_projeto: Vec<PathBuf>,
    servicos: Arc<ServicosCompartilhados>,
    config: ConfigModuloGit,
    catalogo: Vec<ToolCatalogo>,
    schemas_por_id: HashMap<String, Value>,
}

impl ModuloGit {
    /// Abre o módulo a partir do [`ContextoModulo`] do núcleo.
    pub fn abrir(ctx: &ContextoModulo) -> Arc<Self> {
        Self::abrir_com_config(ctx, ConfigModuloGit::default())
    }

    /// Abre o módulo com configuração customizada (útil em testes).
    pub fn abrir_com_config(ctx: &ContextoModulo, config: ConfigModuloGit) -> Arc<Self> {
        let catalogo = schemas::catalogo();
        let schemas_por_id = catalogo
            .iter()
            .filter_map(|t| t.schema.as_ref().map(|s| (t.id.clone(), s.clone())))
            .collect();
        Arc::new(Self {
            pasta_cofre: ctx.pasta_cofre.clone(),
            pasta_dados: ctx.pasta_dados.clone(),
            pastas_projeto: ctx.pastas_projeto.clone(),
            servicos: Arc::clone(&ctx.servicos),
            config,
            catalogo,
            schemas_por_id,
        })
    }

    fn cofre(&self) -> Option<Arc<dyn CofreSegredos>> {
        self.servicos.cofre()
    }

    fn executor(&self) -> ExecutorGit {
        let cofre = self.cofre();
        let mut exec = match &self.config.binario_git {
            Some(bin) => ExecutorGit::com_binario(bin, cofre),
            None => ExecutorGit::padrao(cofre),
        };
        if let Some(ref ask) = self.config.askpass_exe {
            exec = exec.com_askpass(ask);
        }
        exec
    }

    fn redigir(&self, texto: &str) -> String {
        let cofre = self.cofre();
        redigir_texto(texto, cofre.as_ref(), &[])
    }

    fn opcoes_resolucao(&self, somente_leitura: bool) -> OpcoesResolucao<'_> {
        OpcoesResolucao {
            pasta_cofre: &self.pasta_cofre,
            pastas_permitidas: &self.pastas_projeto,
            permitir_qualquer_pasta: self.config.permitir_qualquer_pasta,
            somente_leitura,
        }
    }

    /// Resolve credencial para operações git remotas (fetch/pull/push/clone) se o provedor tiver secret.
    fn credencial_para_provedor(&self, provedor: Option<IdProvedor>) -> Option<CredencialGit> {
        let prov = provedor?;
        let cofre = self.cofre()?;
        if cofre.esta_travado() {
            return None;
        }
        let cfg = match prov {
            IdProvedor::Github => self.config.secret_github.as_deref(),
            IdProvedor::Bitbucket => self.config.secret_bitbucket.as_deref(),
        };
        let meta = localizar_secret_provedor(&cofre, prov, cfg).ok()?;
        resolver_credencial_cofre(cofre.as_ref(), &meta.nome).ok()
    }

    /// Executa uma tool com suporte opcional a cancelamento externo (usado em `git_pipeline_aguardar`).
    pub async fn executar_tool(
        &self,
        tool: &str,
        args: Value,
        cancelamento: Option<SinalCancelamento>,
    ) -> Value {
        let Some(schema) = self.schemas_por_id.get(tool) else {
            return falha(
                "argumento_invalido",
                format!("Tool desconhecida no módulo {MODULO}: {tool}"),
                None,
            );
        };
        let norm = match normalizar_args(&args, schema) {
            Ok(m) => m,
            Err(e) => return de_erro(&e, &|t| self.redigir(t)),
        };

        let resultado = match tool {
            // 16 tools locais (AIE-227)
            "git_status" => self.tool_status(&norm).await,
            "git_diff" => self.tool_diff(&norm).await,
            "git_log" => self.tool_log(&norm).await,
            "git_blame" => self.tool_blame(&norm).await,
            "git_branches" => self.tool_branches(&norm).await,
            "git_add" => self.tool_add(&norm).await,
            "git_commit" => self.tool_commit(&norm).await,
            "git_checkout" => self.tool_checkout(&norm).await,
            "git_fetch" => self.tool_fetch(&norm).await,
            "git_pull" => self.tool_pull(&norm).await,
            "git_push" => self.tool_push(&norm).await,
            "git_merge" => self.tool_merge(&norm).await,
            "git_revert" => self.tool_revert(&norm).await,
            "git_stash" => self.tool_stash(&norm).await,
            "git_tag" => self.tool_tag(&norm).await,
            "git_clone" => self.tool_clone(&norm).await,
            // 9 tools de provedor (AIE-228)
            "git_pr_criar" => self.tool_pr_criar(&norm).await,
            "git_pr_listar" => self.tool_pr_listar(&norm).await,
            "git_pr_obter" => self.tool_pr_obter(&norm).await,
            "git_pr_comentar" => self.tool_pr_comentar(&norm).await,
            "git_pr_merge" => self.tool_pr_merge(&norm).await,
            "git_pipeline_status" => self.tool_pipeline_status(&norm).await,
            "git_pipeline_aguardar" => self.tool_pipeline_aguardar(&norm, cancelamento).await,
            "git_release_criar" => self.tool_release_criar(&norm).await,
            "git_repo_criar" => self.tool_repo_criar(&norm).await,
            // 4 tools de histórico (AIE-228)
            "git_registrar_evento" => self.tool_registrar_evento(&norm).await,
            "git_changelog" => self.tool_changelog(&norm).await,
            "git_graph" => self.tool_graph(&norm).await,
            "git_sync" => self.tool_sync(&norm).await,
            _ => Err(ErroGit::argumento(format!("Tool desconhecida: {tool}"))),
        };

        match resultado {
            Ok(v) => v,
            Err(e) => de_erro(&e, &|t| self.redigir(t)),
        }
    }

    // -----------------------------------------------------------------------
    // Helpers de extração de argumentos
    // -----------------------------------------------------------------------

    fn opt_str(args: &Map<String, Value>, chave: &str) -> ResultadoGit<Option<String>> {
        match args.get(chave) {
            None | Some(Value::Null) => Ok(None),
            Some(Value::String(s)) => {
                if s.trim().is_empty() {
                    Ok(None)
                } else {
                    Ok(Some(s.clone()))
                }
            }
            _ => Err(ErroGit::argumento(format!("\"{chave}\" tem de ser texto."))),
        }
    }

    fn req_str(args: &Map<String, Value>, chave: &str) -> ResultadoGit<String> {
        Self::opt_str(args, chave)?
            .ok_or_else(|| ErroGit::argumento(format!("\"{chave}\" é obrigatório.")))
    }

    fn opt_bool(args: &Map<String, Value>, chave: &str) -> ResultadoGit<Option<bool>> {
        match args.get(chave) {
            None | Some(Value::Null) => Ok(None),
            Some(Value::Bool(b)) => Ok(Some(*b)),
            _ => Err(ErroGit::argumento(format!(
                "\"{chave}\" tem de ser verdadeiro ou falso."
            ))),
        }
    }

    fn opt_i64(args: &Map<String, Value>, chave: &str) -> ResultadoGit<Option<i64>> {
        match args.get(chave) {
            None | Some(Value::Null) => Ok(None),
            Some(Value::Number(n)) => n.as_i64().map(Some).ok_or_else(|| {
                ErroGit::argumento(format!("\"{chave}\" tem de ser um número inteiro."))
            }),
            _ => Err(ErroGit::argumento(format!(
                "\"{chave}\" tem de ser um número inteiro."
            ))),
        }
    }

    fn req_u64_pos(args: &Map<String, Value>, chave: &str) -> ResultadoGit<u64> {
        let n = Self::opt_i64(args, chave)?
            .ok_or_else(|| ErroGit::argumento(format!("\"{chave}\" é obrigatório.")))?;
        if n < 1 {
            return Err(ErroGit::argumento(format!(
                "\"{chave}\" tem de ser maior que zero."
            )));
        }
        Ok(n as u64)
    }

    fn opt_str_list(args: &Map<String, Value>, chave: &str) -> ResultadoGit<Option<Vec<String>>> {
        match args.get(chave) {
            None | Some(Value::Null) => Ok(None),
            Some(Value::Array(arr)) => {
                let mut out = Vec::with_capacity(arr.len());
                for item in arr {
                    let s = item.as_str().ok_or_else(|| {
                        ErroGit::argumento(format!("\"{chave}\" tem de ser uma lista de textos."))
                    })?;
                    out.push(s.to_string());
                }
                Ok(Some(out))
            }
            _ => Err(ErroGit::argumento(format!(
                "\"{chave}\" tem de ser uma lista de textos."
            ))),
        }
    }

    async fn resolver_repo(
        &self,
        git: &ExecutorGit,
        args: &Map<String, Value>,
        somente_leitura: bool,
    ) -> ResultadoGit<RepositorioResolvido> {
        let entrada = Self::req_str(args, "repo")?;
        resolver_repositorio(git, &entrada, &self.opcoes_resolucao(somente_leitura)).await
    }

    async fn resolver_projeto_historico(
        &self,
        git: &ExecutorGit,
        nome: &str,
    ) -> ResultadoGit<(InfoProjeto, PathBuf)> {
        let todos = listar_projetos_cofre(&self.pasta_cofre);
        let (achado, sugestoes) = casar_projeto(&todos, nome);
        let Some(proj) = achado else {
            let sug = if sugestoes.is_empty() {
                String::new()
            } else {
                format!(" Você quis dizer: {}?", sugestoes.join(", "))
            };
            let nomes = if todos.is_empty() {
                "nenhum".to_string()
            } else {
                todos
                    .iter()
                    .map(|p| p.nome.as_str())
                    .collect::<Vec<_>>()
                    .join(", ")
            };
            return Err(ErroGit::argumento(format!(
                "Projeto \"{nome}\" não encontrado.{sug} Projetos com a tag dev/projeto: {nomes}. Use o nome do projeto, não um caminho."
            )));
        };
        let Some(ref clone) = proj.caminho_clone else {
            return Err(ErroGit::argumento(format!(
                "O projeto \"{}\" não tem clone local: a nota do projeto precisa da linha \"Clone local\" com a pasta do repositório.",
                proj.nome
            )));
        };
        let cwd = PathBuf::from(clone);
        if git
            .executar(&cwd, &["rev-parse", "--git-dir"])
            .await
            .is_err()
        {
            return Err(ErroGit::argumento(format!(
                "A pasta do clone do projeto \"{}\" ({clone}) não é um repositório git.",
                proj.nome
            )));
        }
        Ok((proj.clone(), cwd))
    }

    // -----------------------------------------------------------------------
    // 16 tools locais
    // -----------------------------------------------------------------------

    async fn tool_status(&self, args: &Map<String, Value>) -> ResultadoGit<Value> {
        let git = self.executor();
        let repo = self.resolver_repo(&git, args, true).await?;
        let com_remoto = Self::opt_bool(args, "remoto")? == Some(true);
        let st = git_status(&git, &repo.raiz).await?;

        let head = st.branch.as_deref().unwrap_or("(HEAD solto)");
        let track = match &st.upstream {
            Some(u) => format!(" -> {u} ({} à frente, {} atrás)", st.ahead, st.behind),
            None => " (sem upstream)".to_string(),
        };
        let mut linhas = vec![format!("Branch {head}{track}.")];
        if st.limpo {
            linhas.push("Árvore de trabalho limpa.".to_string());
        } else {
            linhas.extend(formatar_entradas_status("No stage", &st.staged));
            linhas.extend(formatar_entradas_status("Fora do stage", &st.unstaged));
            if !st.untracked.is_empty() {
                linhas.push(format!("Não rastreados ({}):", st.untracked.len()));
                for p in st.untracked.iter().take(UNTRACKED_TEXTO_MAX) {
                    linhas.push(format!("  {p}"));
                }
                if st.untracked.len() > UNTRACKED_TEXTO_MAX {
                    linhas.push(format!(
                        "  ... e mais {} (veja o .gitignore ou use git_add com caminhos)",
                        st.untracked.len() - UNTRACKED_TEXTO_MAX
                    ));
                }
            }
            if !st.conflitos.is_empty() {
                linhas.push(format!("Em conflito ({}):", st.conflitos.len()));
                for p in &st.conflitos {
                    linhas.push(format!("  {p}"));
                }
            }
        }

        let mut dados = Map::new();
        dados.insert("repo".to_string(), json!(repo.raiz_texto));
        if let Some(ref proj) = repo.projeto {
            dados.insert("projeto".to_string(), json!(proj));
        }
        dados.insert("branch".to_string(), json!(st.branch));
        dados.insert("oid".to_string(), json!(st.oid));
        dados.insert("upstream".to_string(), json!(st.upstream));
        dados.insert("ahead".to_string(), json!(st.ahead));
        dados.insert("behind".to_string(), json!(st.behind));
        dados.insert("staged".to_string(), json!(st.staged));
        dados.insert("unstaged".to_string(), json!(st.unstaged));
        let untracked_cortado: Vec<&String> =
            st.untracked.iter().take(UNTRACKED_DADOS_MAX).collect();
        dados.insert("untracked".to_string(), json!(untracked_cortado));
        dados.insert("untracked_total".to_string(), json!(st.untracked.len()));
        dados.insert(
            "untracked_truncado".to_string(),
            json!(st.untracked.len() > UNTRACKED_DADOS_MAX),
        );
        dados.insert("conflitos".to_string(), json!(st.conflitos));
        dados.insert("limpo".to_string(), json!(st.limpo));

        if com_remoto {
            let cofre = self.cofre();
            let tem_gh = cofre.as_ref().is_some_and(|c| {
                localizar_secret_provedor(
                    c,
                    IdProvedor::Github,
                    self.config.secret_github.as_deref(),
                )
                .is_ok()
            });
            let tem_bb = cofre.as_ref().is_some_and(|c| {
                localizar_secret_provedor(
                    c,
                    IdProvedor::Bitbucket,
                    self.config.secret_bitbucket.as_deref(),
                )
                .is_ok()
            });
            let info = git_info_remoto(&git, &repo.raiz, tem_gh, tem_bb).await?;
            if let Some(ref principal) = info.principal {
                let onde = match info.provedor {
                    Some(p) => format!(
                        "{} {}/{}",
                        p.as_str(),
                        info.dono.as_deref().unwrap_or(""),
                        info.slug.as_deref().unwrap_or("")
                    ),
                    None => "provedor não reconhecido".to_string(),
                };
                linhas.push(format!("Remoto principal: {principal} ({onde})."));
                linhas.push(format!(
                    "Branch padrão: {}.",
                    info.branch_padrao.as_deref().unwrap_or("desconhecida")
                ));
                if let Some(p) = info.provedor {
                    linhas.push(format!(
                        "Secret do {}: {}.",
                        p.as_str(),
                        if info.secret_configurada {
                            "configurada"
                        } else {
                            "não configurada"
                        }
                    ));
                }
                for r in &info.remotos {
                    linhas.push(format!("  {}: {}", r.nome, r.url_fetch));
                }
            } else {
                linhas.push("O repositório não tem remoto configurado.".to_string());
            }
            dados.insert("remotos".to_string(), json!(info.remotos));
            dados.insert("principal".to_string(), json!(info.principal));
            dados.insert("provedor".to_string(), json!(info.provedor));
            dados.insert("dono".to_string(), json!(info.dono));
            dados.insert("slug".to_string(), json!(info.slug));
            dados.insert("branch_padrao".to_string(), json!(info.branch_padrao));
            dados.insert(
                "secret_configurada".to_string(),
                json!(info.secret_configurada),
            );
        }

        Ok(ok(linhas.join("\n"), dados))
    }

    async fn tool_diff(&self, args: &Map<String, Value>) -> ResultadoGit<Value> {
        let git = self.executor();
        let repo = self.resolver_repo(&git, args, true).await?;
        let base = Self::opt_str(args, "base")?;
        let head = Self::opt_str(args, "head")?;
        let alvo_raw = Self::opt_str(args, "alvo")?;
        let alvo = analisar_alvo_diff(alvo_raw.as_deref(), base.is_some() || head.is_some())?;
        let max_bytes = Self::opt_i64(args, "max_bytes")?.and_then(|n| {
            if n <= 0 {
                None
            } else {
                Some(n as usize)
            }
        });
        let contexto = Self::opt_i64(args, "contexto")?
            .map(|n| {
                if !(0..=1000).contains(&n) {
                    Err(ErroGit::argumento(
                        "\"contexto\" tem de estar entre 0 e 1000.",
                    ))
                } else {
                    Ok(n as u32)
                }
            })
            .transpose()?;

        let res = git_diff(
            &git,
            &repo.raiz,
            OpcoesDiff {
                alvo: Some(alvo),
                base,
                head,
                caminhos: Self::opt_str_list(args, "caminhos")?,
                stat: Self::opt_bool(args, "stat")? == Some(true),
                contexto,
                max_bytes,
            },
        )
        .await?;

        let onde = match (&res.base, &res.head) {
            (Some(b), Some(h)) => format!("{b}..{h}"),
            _ => res.alvo.as_str().to_string(),
        };
        let resumo = if res.vazio {
            format!("Sem diferenças ({onde}).")
        } else if res.truncado {
            format!(
                "Diff ({onde}): {} bytes de {}, truncado em max_bytes.",
                res.bytes, res.bytes_total
            )
        } else {
            format!("Diff ({onde}): {} bytes.", res.bytes)
        };
        let mut texto = if res.vazio {
            resumo
        } else {
            format!("{resumo}\n\n{}", res.diff)
        };
        if !res.omitidos.is_empty() {
            let mut omit_lines = vec![format!(
                "Arquivos que ficaram de fora ({}): use caminhos para pedir só um deles ou aumente max_bytes:",
                res.omitidos.len()
            )];
            for o in &res.omitidos {
                let add = o
                    .adicionadas
                    .map(|n| n.to_string())
                    .unwrap_or_else(|| "?".to_string());
                let rem = o
                    .removidas
                    .map(|n| n.to_string())
                    .unwrap_or_else(|| "?".to_string());
                omit_lines.push(format!("  +{add} -{rem} {}", o.caminho));
            }
            texto.push_str("\n\n");
            texto.push_str(&omit_lines.join("\n"));
        }

        let mut dados = Map::new();
        dados.insert("repo".to_string(), json!(repo.raiz_texto));
        dados.insert("alvo".to_string(), json!(res.alvo.as_str()));
        if let Some(b) = res.base {
            dados.insert("base".to_string(), json!(b));
        }
        if let Some(h) = res.head {
            dados.insert("head".to_string(), json!(h));
        }
        dados.insert("diff".to_string(), json!(res.diff));
        dados.insert("truncado".to_string(), json!(res.truncado));
        dados.insert("bytes".to_string(), json!(res.bytes));
        dados.insert("bytes_total".to_string(), json!(res.bytes_total));
        dados.insert("vazio".to_string(), json!(res.vazio));
        dados.insert("omitidos".to_string(), json!(res.omitidos));
        Ok(ok(texto, dados))
    }

    async fn tool_log(&self, args: &Map<String, Value>) -> ResultadoGit<Value> {
        let git = self.executor();
        let repo = self.resolver_repo(&git, args, true).await?;
        let completo = Self::opt_bool(args, "completo")? == Some(true);
        let limite = Self::opt_i64(args, "limite")?
            .map(|n| {
                if !(1..=200).contains(&n) {
                    Err(ErroGit::argumento("\"limite\" tem de estar entre 1 e 200."))
                } else {
                    Ok(n as usize)
                }
            })
            .transpose()?;

        let res = git_log(
            &git,
            &repo.raiz,
            OpcoesLog {
                ref_alvo: Self::opt_str(args, "ref")?,
                limite,
                desde: Self::opt_str(args, "desde")?,
                ate: Self::opt_str(args, "ate")?,
                autor: Self::opt_str(args, "autor")?,
                caminho: Self::opt_str(args, "caminho")?,
                intervalo: Self::opt_str(args, "intervalo")?,
                hash: Self::opt_str(args, "hash")?,
            },
        )
        .await?;

        let eh_completo = completo || res.estatistica.is_some();
        let commits_json: Vec<Value> = res
            .commits
            .iter()
            .map(|c| {
                if eh_completo {
                    let mut m = Map::new();
                    m.insert("hash".to_string(), json!(c.hash));
                    m.insert("hash_curto".to_string(), json!(c.hash_curto));
                    m.insert("autor".to_string(), json!(c.autor));
                    m.insert("email".to_string(), json!(c.email));
                    m.insert("data".to_string(), json!(c.data));
                    m.insert("assunto".to_string(), json!(c.assunto));
                    m.insert("pais".to_string(), json!(c.pais));
                    if let Some(ref corpo) = c.corpo {
                        m.insert("corpo".to_string(), json!(corpo));
                    }
                    Value::Object(m)
                } else {
                    json!({
                        "hash_curto": c.hash_curto,
                        "data": c.data.chars().take(10).collect::<String>(),
                        "autor": c.autor,
                        "assunto": c.assunto,
                    })
                }
            })
            .collect();

        let texto =
            if let (Some(ref stat), Some(primeiro)) = (&res.estatistica, res.commits.first()) {
                let mut partes = vec![linha_commit(primeiro)];
                if let Some(ref corpo) = primeiro.corpo {
                    partes.push(String::new());
                    partes.push(corpo.clone());
                }
                partes.push(String::new());
                partes.push(stat.clone());
                partes.join("\n")
            } else if res.commits.is_empty() {
                "Nenhum commit encontrado.".to_string()
            } else {
                let sufixo = if res.pode_haver_mais {
                    format!(" (limite de {}; pode haver mais)", res.limite)
                } else {
                    String::new()
                };
                let lista: Vec<String> = res.commits.iter().map(linha_commit).collect();
                format!(
                    "{} commit(s){sufixo}:\n{}",
                    res.commits.len(),
                    lista.join("\n")
                )
            };

        let mut dados = Map::new();
        dados.insert("repo".to_string(), json!(repo.raiz_texto));
        dados.insert("commits".to_string(), Value::Array(commits_json));
        dados.insert("total".to_string(), json!(res.commits.len()));
        dados.insert("limite".to_string(), json!(res.limite));
        dados.insert("pode_haver_mais".to_string(), json!(res.pode_haver_mais));
        if let Some(stat) = res.estatistica {
            dados.insert("estatistica".to_string(), json!(stat));
        }
        Ok(ok(texto, dados))
    }

    async fn tool_blame(&self, args: &Map<String, Value>) -> ResultadoGit<Value> {
        let git = self.executor();
        let repo = self.resolver_repo(&git, args, true).await?;
        let caminho = Self::req_str(args, "caminho")?;
        let linha_inicio = Self::opt_i64(args, "linha_inicio")?
            .map(|n| {
                if n < 1 {
                    Err(ErroGit::argumento("\"linha_inicio\" tem de ser >= 1."))
                } else {
                    Ok(n as usize)
                }
            })
            .transpose()?;
        let linha_fim = Self::opt_i64(args, "linha_fim")?
            .map(|n| {
                if n < 1 {
                    Err(ErroGit::argumento("\"linha_fim\" tem de ser >= 1."))
                } else {
                    Ok(n as usize)
                }
            })
            .transpose()?;

        let res = git_blame(
            &git,
            &repo.raiz,
            OpcoesBlame {
                caminho,
                linha_inicio,
                linha_fim,
                ref_alvo: Self::opt_str(args, "ref")?,
            },
        )
        .await?;

        let texto = if res.linhas.is_empty() {
            format!("Nenhuma linha em {}.", res.caminho)
        } else {
            let mut linhas = vec![format!(
                "{} linha(s) de {}{}:",
                res.linhas.len(),
                res.caminho,
                if res.truncado {
                    " (truncado em 2000)"
                } else {
                    ""
                }
            )];
            let mut prev_hash = String::new();
            for l in &res.linhas {
                if l.hash != prev_hash {
                    let h7: String = l.hash.chars().take(7).collect();
                    let d10: String = l.data.chars().take(10).collect();
                    linhas.push(format!("@ {h7} {} {d10} - {}", l.autor, l.resumo));
                    prev_hash = l.hash.clone();
                }
                linhas.push(format!("{:>4} {}", l.linha, l.conteudo));
            }
            linhas.join("\n")
        };

        let mut vistos = HashSet::new();
        let mut commits = Vec::new();
        for l in &res.linhas {
            if vistos.insert(l.hash.clone()) {
                commits.push(json!({
                    "hash": l.hash,
                    "hash_curto": l.hash.chars().take(7).collect::<String>(),
                    "autor": l.autor,
                    "email": l.email,
                    "data": l.data,
                    "resumo": l.resumo,
                }));
            }
        }
        let linhas_json: Vec<Value> = res
            .linhas
            .iter()
            .map(|l| {
                json!({
                    "linha": l.linha,
                    "commit": l.hash.chars().take(7).collect::<String>(),
                    "conteudo": l.conteudo,
                })
            })
            .collect();

        let mut dados = Map::new();
        dados.insert("repo".to_string(), json!(repo.raiz_texto));
        dados.insert("caminho".to_string(), json!(res.caminho));
        dados.insert("commits".to_string(), Value::Array(commits));
        dados.insert("linhas".to_string(), Value::Array(linhas_json));
        dados.insert("truncado".to_string(), json!(res.truncado));
        Ok(ok(texto, dados))
    }

    async fn tool_branches(&self, args: &Map<String, Value>) -> ResultadoGit<Value> {
        let git = self.executor();
        let repo = self.resolver_repo(&git, args, true).await?;
        let remotas = Self::opt_bool(args, "remotas")? == Some(true);
        let mescladas_em = Self::opt_str(args, "mescladas_em")?;

        let res = git_branches(&git, &repo.raiz, remotas, mescladas_em.as_deref()).await?;

        let mut avisos = Vec::new();
        if let Some(ref rv) = res.remoto_vivo {
            if !rv.ok {
                avisos.push(format!(
                    "Não foi possível consultar o remoto {}: {}",
                    rv.remoto,
                    rv.erro.as_deref().unwrap_or("erro desconhecido")
                ));
            }
        }

        let somente_no_remoto: Vec<String> = match (&res.remoto_vivo, &res.remotas) {
            (Some(rv), Some(rems)) if rv.ok => rv
                .branches
                .iter()
                .map(|b| b.nome.clone())
                .filter(|nome| {
                    !rems
                        .iter()
                        .any(|r| r.nome == format!("{}/{nome}", rv.remoto))
                })
                .collect(),
            _ => Vec::new(),
        };

        let mut linhas = vec![format!(
            "{} branch(es) local(is); atual: {}.",
            res.locais.len(),
            res.atual.as_deref().unwrap_or("(HEAD solto)")
        )];
        for b in &res.locais {
            linhas.push(linha_branch(b));
        }
        if let Some(ref rems) = res.remotas {
            linhas.push(format!("{} branch(es) remota(s) conhecida(s):", rems.len()));
            for b in rems {
                linhas.push(linha_branch(b));
            }
        }
        if let Some(ref rv) = res.remoto_vivo {
            if rv.ok {
                let extra = if somente_no_remoto.is_empty() {
                    String::new()
                } else {
                    format!(
                        "; ainda não buscadas (git_fetch): {}",
                        somente_no_remoto.join(", ")
                    )
                };
                linhas.push(format!(
                    "No remoto {}: {} branch(es){extra}.",
                    rv.remoto,
                    rv.branches.len()
                ));
            }
        }

        let mut dados = Map::new();
        dados.insert("repo".to_string(), json!(repo.raiz_texto));
        dados.insert("atual".to_string(), json!(res.atual));
        dados.insert("locais".to_string(), json!(res.locais));
        if let Some(ref rems) = res.remotas {
            let compactas: Vec<Value> = rems
                .iter()
                .map(|b| {
                    let mut m = Map::new();
                    m.insert("nome".to_string(), json!(b.nome));
                    m.insert("hash".to_string(), json!(b.hash));
                    m.insert("data".to_string(), json!(b.data));
                    m.insert("assunto".to_string(), json!(b.assunto));
                    if b.sumiu_do_remoto == Some(true) {
                        m.insert("sumiu_do_remoto".to_string(), json!(true));
                    }
                    Value::Object(m)
                })
                .collect();
            dados.insert("remotas".to_string(), Value::Array(compactas));
        }
        if let Some(ref rv) = res.remoto_vivo {
            let mut m = Map::new();
            m.insert("remoto".to_string(), json!(rv.remoto));
            m.insert("ok".to_string(), json!(rv.ok));
            if let Some(ref e) = rv.erro {
                m.insert("erro".to_string(), json!(e));
            }
            m.insert(
                "total".to_string(),
                json!(if rv.ok { rv.branches.len() } else { 0 }),
            );
            m.insert("somente_no_remoto".to_string(), json!(somente_no_remoto));
            dados.insert("remoto_vivo".to_string(), Value::Object(m));
        }

        Ok(ok_com_extras(linhas.join("\n"), dados, None, &avisos))
    }

    async fn tool_add(&self, args: &Map<String, Value>) -> ResultadoGit<Value> {
        let git = self.executor();
        let repo = self.resolver_repo(&git, args, false).await?;
        let caminhos = Self::opt_str_list(args, "caminhos")?;
        let todos = Self::opt_bool(args, "todos")? == Some(true);
        let confirmar = Self::opt_bool(args, "confirmar_sensivel")? == Some(true);

        let res = git_add(&git, &repo.raiz, caminhos, todos, confirmar).await?;
        if res.recusado {
            let mut linhas = vec![
                "Nada foi para o stage: há arquivos sensíveis (podem conter segredos).".to_string(),
            ];
            for f in &res.sensiveis {
                linhas.push(format!("  {f}"));
            }
            linhas.push("Se for mesmo intencional, chame de novo com confirmar_sensivel=true. Caso contrário, informe só os outros caminhos (ou ponha o arquivo no .gitignore).".to_string());
            let mut extras = Map::new();
            extras.insert("arquivos_sensiveis".to_string(), json!(res.sensiveis));
            return Ok(falha_com_dados(
                "argumento_invalido",
                self.redigir(&linhas.join("\n")),
                Some(Value::String(
                    "Use confirmar_sensivel=true, ou informe caminhos sem os arquivos sensíveis."
                        .to_string(),
                )),
                extras,
            ));
        }

        let mut linhas = vec![if res.adicionados.is_empty() {
            "Nada novo foi para o stage.".to_string()
        } else {
            format!("{} arquivo(s) novo(s) no stage.", res.adicionados.len())
        }];
        linhas.extend(formatar_entradas_status("No stage", &res.staged));

        let mut avisos = res.avisos;
        if !res.sensiveis_confirmados.is_empty() {
            avisos.push(format!(
                "Arquivos sensíveis adicionados com confirmação: {}.",
                res.sensiveis_confirmados.join(", ")
            ));
        }

        let mut dados = Map::new();
        dados.insert("repo".to_string(), json!(repo.raiz_texto));
        dados.insert("adicionados".to_string(), json!(res.adicionados));
        dados.insert("staged".to_string(), json!(res.staged));
        dados.insert(
            "sensiveis_confirmados".to_string(),
            json!(res.sensiveis_confirmados),
        );
        Ok(ok_com_extras(linhas.join("\n"), dados, None, &avisos))
    }

    async fn tool_commit(&self, args: &Map<String, Value>) -> ResultadoGit<Value> {
        let git = self.executor();
        let repo = self.resolver_repo(&git, args, false).await?;
        let mensagem = Self::req_str(args, "mensagem")?;
        let descricao = Self::opt_str(args, "descricao")?;
        let permitir_vazio = Self::opt_bool(args, "permitir_vazio")? == Some(true);

        let res = git_commit(
            &git,
            &repo.raiz,
            &mensagem,
            descricao.as_deref(),
            permitir_vazio,
        )
        .await?;
        if !res.criado {
            return Ok(falha(
                "nada_a_commitar",
                "Não há nada no stage para commitar.",
                Some(Value::String(
                    "Use git_add antes, ou permitir_vazio=true para um commit vazio.".to_string(),
                )),
            ));
        }

        let hash_curto: String = res.hash.chars().take(7).collect();
        let em = res
            .branch
            .as_deref()
            .map(|b| format!(" em {b}"))
            .unwrap_or_default();
        let mut texto = format!("Commit {hash_curto} criado{em}: {}", res.titulo);
        if !res.estatistica.is_empty() {
            texto.push('\n');
            texto.push_str(&res.estatistica);
        }

        let mut dados = Map::new();
        dados.insert("repo".to_string(), json!(repo.raiz_texto));
        dados.insert("hash".to_string(), json!(res.hash));
        dados.insert("hash_curto".to_string(), json!(hash_curto));
        dados.insert("branch".to_string(), json!(res.branch));
        dados.insert("titulo".to_string(), json!(res.titulo));
        dados.insert("mensagem".to_string(), json!(res.mensagem));
        dados.insert("arquivos".to_string(), json!(res.arquivos));
        dados.insert("estatistica".to_string(), json!(res.estatistica));
        Ok(ok(texto, dados))
    }

    async fn tool_checkout(&self, args: &Map<String, Value>) -> ResultadoGit<Value> {
        let git = self.executor();
        let repo = self.resolver_repo(&git, args, false).await?;
        let branch = Self::req_str(args, "branch")?;
        let criar = Self::opt_bool(args, "criar")? == Some(true);
        let base = Self::opt_str(args, "base")?;

        let res = git_checkout(&git, &repo.raiz, &branch, criar, base.as_deref()).await?;
        let cabecalho = if res.criada {
            format!(
                "Branch {} criada a partir de {} e ativada.",
                res.branch,
                res.base.as_deref().unwrap_or("HEAD")
            )
        } else {
            let ant = res
                .anterior
                .as_deref()
                .map(|a| format!(" (antes: {a})"))
                .unwrap_or_default();
            format!("Agora na branch {}{ant}.", res.branch)
        };
        let mut partes = vec![cabecalho];
        partes.extend(res.avisos.iter().cloned());

        let mut dados = Map::new();
        dados.insert("repo".to_string(), json!(repo.raiz_texto));
        dados.insert("branch".to_string(), json!(res.branch));
        dados.insert("anterior".to_string(), json!(res.anterior));
        dados.insert("hash".to_string(), json!(res.hash));
        dados.insert("criada".to_string(), json!(res.criada));
        dados.insert("base".to_string(), json!(res.base));
        Ok(ok_com_extras(partes.join("\n"), dados, None, &res.avisos))
    }

    async fn tool_fetch(&self, args: &Map<String, Value>) -> ResultadoGit<Value> {
        let git = self.executor();
        let repo = self.resolver_repo(&git, args, false).await?;
        let remoto = Self::opt_str(args, "remoto")?;
        let cred = self.credencial_para_provedor(
            repo.remoto
                .as_ref()
                .and_then(|r| r.referencia.as_ref())
                .map(|r| r.provedor),
        );

        let res = git_fetch(&git, &repo.raiz, remoto.as_deref(), cred).await?;
        let mut linhas = vec![format!("Fetch de {} concluído.", res.remoto)];
        if res.novas.is_empty() && res.atualizadas.is_empty() {
            linhas.push("Nada novo no remoto.".to_string());
        }
        if !res.novas.is_empty() {
            linhas.push(format!("Novas ({}):", res.novas.len()));
            for item in &res.novas {
                linhas.push(format!("  {item}"));
            }
        }
        if !res.atualizadas.is_empty() {
            linhas.push(format!("Atualizadas ({}):", res.atualizadas.len()));
            for item in &res.atualizadas {
                linhas.push(format!("  {item}"));
            }
        }

        let mut dados = Map::new();
        dados.insert("repo".to_string(), json!(repo.raiz_texto));
        dados.insert("remoto".to_string(), json!(res.remoto));
        dados.insert("novas".to_string(), json!(res.novas));
        dados.insert("atualizadas".to_string(), json!(res.atualizadas));
        Ok(ok(linhas.join("\n"), dados))
    }

    async fn tool_pull(&self, args: &Map<String, Value>) -> ResultadoGit<Value> {
        let git = self.executor();
        let repo = self.resolver_repo(&git, args, false).await?;
        let remoto = Self::opt_str(args, "remoto")?;
        let branch = Self::opt_str(args, "branch")?;
        let modo = Self::opt_str(args, "modo")?;
        let cred = self.credencial_para_provedor(
            repo.remoto
                .as_ref()
                .and_then(|r| r.referencia.as_ref())
                .map(|r| r.provedor),
        );

        let res = git_pull(
            &git,
            &repo.raiz,
            remoto.as_deref(),
            branch.as_deref(),
            modo.as_deref(),
            cred,
        )
        .await?;

        if res.conflito {
            let mut linhas = vec![format!(
                "O merge teve conflito em {} arquivo(s):",
                res.arquivos_conflito.len()
            )];
            for f in &res.arquivos_conflito {
                linhas.push(format!("  {f}"));
            }
            linhas.push("O merge continua em andamento: resolva os arquivos, coloque-os no stage (git_add) e conclua com git_commit.".to_string());
            let mut extras = Map::new();
            extras.insert("repo".to_string(), json!(repo.raiz_texto));
            extras.insert("conflitos".to_string(), json!(res.arquivos_conflito));
            extras.insert("modo".to_string(), json!(res.modo));
            return Ok(falha_com_dados(
                "conflito",
                self.redigir(&linhas.join("\n")),
                Some(Value::String(
                    "Resolva os conflitos nos arquivos listados, depois git_add e git_commit."
                        .to_string(),
                )),
                extras,
            ));
        }

        let texto = if res.atualizado {
            let a7: String = res.antes.as_deref().unwrap_or("").chars().take(7).collect();
            let d7: String = res
                .depois
                .as_deref()
                .unwrap_or("")
                .chars()
                .take(7)
                .collect();
            format!(
                "Pull ({}) trouxe {} commit(s): {a7} -> {d7}.",
                res.modo, res.commits_novos
            )
        } else {
            "Já estava em dia: nada a trazer.".to_string()
        };

        let mut dados = Map::new();
        dados.insert("repo".to_string(), json!(repo.raiz_texto));
        dados.insert("modo".to_string(), json!(res.modo));
        dados.insert("remoto".to_string(), json!(res.remoto));
        dados.insert("branch".to_string(), json!(res.branch));
        dados.insert("antes".to_string(), json!(res.antes));
        dados.insert("depois".to_string(), json!(res.depois));
        dados.insert("atualizado".to_string(), json!(res.atualizado));
        dados.insert("commits_novos".to_string(), json!(res.commits_novos));
        Ok(ok(texto, dados))
    }

    async fn tool_push(&self, args: &Map<String, Value>) -> ResultadoGit<Value> {
        let git = self.executor();
        let repo = self.resolver_repo(&git, args, false).await?;
        let remoto = Self::opt_str(args, "remoto")?;
        let branch = Self::opt_str(args, "branch")?;
        let definir_upstream = Self::opt_bool(args, "definir_upstream")? == Some(true);
        let tag = Self::opt_str(args, "tag")?;
        let cred = self.credencial_para_provedor(
            repo.remoto
                .as_ref()
                .and_then(|r| r.referencia.as_ref())
                .map(|r| r.provedor),
        );

        let res = git_push(
            &git,
            &repo.raiz,
            remoto.as_deref(),
            branch.as_deref(),
            definir_upstream,
            tag.as_deref(),
            cred,
        )
        .await?;

        let o_que = match (&res.tag, &res.branch) {
            (Some(t), _) => format!("Tag {t}"),
            (_, Some(b)) => format!("Branch {b}"),
            _ => "Referência".to_string(),
        };
        let estado = if res.em_dia {
            "já estava em dia no remoto"
        } else if res.branch_nova {
            "enviada (branch nova no remoto)"
        } else if res.tag_nova {
            "enviada (tag nova no remoto)"
        } else {
            "enviada"
        };
        let h7: String = res.hash.chars().take(7).collect();
        let mut linhas = vec![format!("{o_que} {estado} em {} ({h7}).", res.remoto)];
        if res.upstream_definido {
            linhas.push(format!(
                "Upstream definido: {}/{}.",
                res.remoto,
                res.branch.as_deref().unwrap_or("")
            ));
        }

        let mut dados = Map::new();
        dados.insert("repo".to_string(), json!(repo.raiz_texto));
        dados.insert("remoto".to_string(), json!(res.remoto));
        dados.insert("branch".to_string(), json!(res.branch));
        dados.insert("tag".to_string(), json!(res.tag));
        dados.insert("hash".to_string(), json!(res.hash));
        dados.insert("branch_nova".to_string(), json!(res.branch_nova));
        dados.insert("tag_nova".to_string(), json!(res.tag_nova));
        dados.insert("em_dia".to_string(), json!(res.em_dia));
        dados.insert(
            "upstream_definido".to_string(),
            json!(res.upstream_definido),
        );
        Ok(ok(linhas.join("\n"), dados))
    }

    async fn tool_merge(&self, args: &Map<String, Value>) -> ResultadoGit<Value> {
        let git = self.executor();
        let repo = self.resolver_repo(&git, args, false).await?;
        let origem = Self::opt_str(args, "origem")?;
        let mensagem = Self::opt_str(args, "mensagem")?;
        let sem_ff = Self::opt_bool(args, "sem_ff")? == Some(true);
        let abortar = Self::opt_bool(args, "abortar")? == Some(true);

        match git_merge(
            &git,
            &repo.raiz,
            origem.as_deref(),
            mensagem.as_deref(),
            sem_ff,
            abortar,
        )
        .await?
        {
            ResultadoMergeLocal::Abortado { branch, hash } => {
                let em = branch
                    .as_deref()
                    .map(|b| format!(" em {b}"))
                    .unwrap_or_default();
                let mut dados = Map::new();
                dados.insert("repo".to_string(), json!(repo.raiz_texto));
                dados.insert("abortado".to_string(), json!(true));
                dados.insert("branch".to_string(), json!(branch));
                dados.insert("hash".to_string(), json!(hash));
                Ok(ok(
                    format!("Merge abortado{em}: a branch voltou ao estado de antes do merge."),
                    dados,
                ))
            }
            ResultadoMergeLocal::Conflito { origem, arquivos } => {
                let mut linhas = vec![format!(
                    "O merge de {origem} teve conflito em {} arquivo(s):",
                    arquivos.len()
                )];
                for f in &arquivos {
                    linhas.push(format!("  {f}"));
                }
                linhas.push("O merge continua em andamento: resolva os arquivos, coloque-os no stage (git_add) e conclua com git_commit, ou desfaça com git_merge abortar=true.".to_string());
                let mut extras = Map::new();
                extras.insert("repo".to_string(), json!(repo.raiz_texto));
                extras.insert("conflitos".to_string(), json!(arquivos));
                extras.insert("origem".to_string(), json!(origem));
                Ok(falha_com_dados(
                    "conflito",
                    self.redigir(&linhas.join("\n")),
                    Some(Value::String(
                        "Resolva os conflitos nos arquivos listados, depois git_add e git_commit; ou git_merge com abortar=true."
                            .to_string(),
                    )),
                    extras,
                ))
            }
            ResultadoMergeLocal::Concluido {
                origem,
                branch,
                hash,
                hash_curto,
                fast_forward,
                ja_atualizado,
            } => {
                let em = branch
                    .as_deref()
                    .map(|b| format!(" em {b}"))
                    .unwrap_or_default();
                let texto = if ja_atualizado {
                    format!("Já estava em dia: {origem} já faz parte da branch.")
                } else if fast_forward {
                    format!("Avanço simples (fast-forward) de {origem}{em}: {hash_curto}.")
                } else {
                    format!("Merge de {origem}{em}: {hash_curto}.")
                };
                let mut dados = Map::new();
                dados.insert("repo".to_string(), json!(repo.raiz_texto));
                dados.insert("hash".to_string(), json!(hash));
                dados.insert("hash_curto".to_string(), json!(hash_curto));
                dados.insert("branch".to_string(), json!(branch));
                dados.insert("fast_forward".to_string(), json!(fast_forward));
                dados.insert("origem".to_string(), json!(origem));
                dados.insert("ja_atualizado".to_string(), json!(ja_atualizado));
                Ok(ok(texto, dados))
            }
        }
    }

    async fn tool_revert(&self, args: &Map<String, Value>) -> ResultadoGit<Value> {
        let git = self.executor();
        let repo = self.resolver_repo(&git, args, false).await?;
        let commit = Self::opt_str(args, "commit")?;
        let merge_pai = Self::opt_i64(args, "merge_pai")?
            .map(|n| {
                if n < 1 {
                    Err(ErroGit::argumento("\"merge_pai\" tem de ser >= 1."))
                } else {
                    Ok(n as u32)
                }
            })
            .transpose()?;
        let abortar = Self::opt_bool(args, "abortar")? == Some(true);

        match git_revert(&git, &repo.raiz, commit.as_deref(), merge_pai, abortar).await? {
            ResultadoRevert::Abortado { branch, hash } => {
                let em = branch
                    .as_deref()
                    .map(|b| format!(" em {b}"))
                    .unwrap_or_default();
                let mut dados = Map::new();
                dados.insert("repo".to_string(), json!(repo.raiz_texto));
                dados.insert("abortado".to_string(), json!(true));
                dados.insert("branch".to_string(), json!(branch));
                dados.insert("hash".to_string(), json!(hash));
                Ok(ok(format!("Revert abortado{em}."), dados))
            }
            ResultadoRevert::Conflito { commit, arquivos } => {
                let mut linhas = vec![format!(
                    "O revert de {commit} teve conflito em {} arquivo(s):",
                    arquivos.len()
                )];
                for f in &arquivos {
                    linhas.push(format!("  {f}"));
                }
                let mut extras = Map::new();
                extras.insert("repo".to_string(), json!(repo.raiz_texto));
                extras.insert("conflitos".to_string(), json!(arquivos));
                extras.insert("commit".to_string(), json!(commit));
                Ok(falha_com_dados(
                    "conflito",
                    self.redigir(&linhas.join("\n")),
                    Some(Value::String(
                        "Resolva os conflitos nos arquivos listados, depois git_add e git_commit; ou git_revert com abortar=true."
                            .to_string(),
                    )),
                    extras,
                ))
            }
            ResultadoRevert::Concluido {
                commit,
                branch,
                hash,
                hash_curto,
                titulo,
            } => {
                let em = branch
                    .as_deref()
                    .map(|b| format!(" em {b}"))
                    .unwrap_or_default();
                let mut dados = Map::new();
                dados.insert("repo".to_string(), json!(repo.raiz_texto));
                dados.insert("hash".to_string(), json!(hash));
                dados.insert("hash_curto".to_string(), json!(hash_curto));
                dados.insert("branch".to_string(), json!(branch));
                dados.insert("revertido".to_string(), json!(commit));
                dados.insert("titulo".to_string(), json!(titulo));
                Ok(ok(
                    format!("Commit {hash_curto} criado{em}, revertendo {commit}: {titulo}"),
                    dados,
                ))
            }
        }
    }

    async fn tool_stash(&self, args: &Map<String, Value>) -> ResultadoGit<Value> {
        let git = self.executor();
        let repo = self.resolver_repo(&git, args, false).await?;
        let acao = Self::req_str(args, "acao")?;
        let mensagem = Self::opt_str(args, "mensagem")?;
        let incluir_nao_rastreados = Self::opt_bool(args, "incluir_nao_rastreados")? == Some(true);
        let indice = Self::opt_i64(args, "indice")?
            .map(|n| {
                if n < 0 {
                    Err(ErroGit::argumento("\"indice\" tem de ser >= 0."))
                } else {
                    Ok(n as usize)
                }
            })
            .transpose()?;

        match git_stash(
            &git,
            &repo.raiz,
            &acao,
            mensagem.as_deref(),
            incluir_nao_rastreados,
            indice,
        )
        .await?
        {
            ResultadoStash::Salvo {
                salvo,
                entrada,
                total,
            } => {
                let mut dados = Map::new();
                dados.insert("repo".to_string(), json!(repo.raiz_texto));
                dados.insert("acao".to_string(), json!("salvar"));
                dados.insert("salvo".to_string(), json!(salvo));
                dados.insert("total".to_string(), json!(total));
                if !salvo {
                    return Ok(ok("Nada a guardar: não há alterações locais.", dados));
                }
                let ref_s = entrada
                    .as_ref()
                    .map(|e| e.ref_stash.clone())
                    .unwrap_or_else(|| "stash@{0}".to_string());
                let desc = entrada.as_ref().map(|e| e.descricao.clone());
                dados.insert(
                    "indice".to_string(),
                    json!(entrada.as_ref().map(|e| e.indice).unwrap_or(0)),
                );
                dados.insert("ref".to_string(), json!(ref_s));
                dados.insert("hash".to_string(), json!(entrada.as_ref().map(|e| &e.hash)));
                dados.insert("descricao".to_string(), json!(desc));
                let sufixo = desc.map(|d| format!(": {d}")).unwrap_or_default();
                Ok(ok(
                    format!("Alterações guardadas em {ref_s}{sufixo}."),
                    dados,
                ))
            }
            ResultadoStash::Listado { entradas, total } => {
                let texto = if total == 0 {
                    "Nenhum stash.".to_string()
                } else {
                    let mut linhas = vec![format!("{total} stash(es):")];
                    for e in &entradas {
                        let d10: String = e.data.chars().take(10).collect();
                        linhas.push(format!("  {} {d10} {}", e.ref_stash, e.descricao));
                    }
                    linhas.join("\n")
                };
                let mut dados = Map::new();
                dados.insert("repo".to_string(), json!(repo.raiz_texto));
                dados.insert("acao".to_string(), json!("listar"));
                dados.insert("stashes".to_string(), json!(entradas));
                dados.insert("total".to_string(), json!(total));
                Ok(ok(texto, dados))
            }
            ResultadoStash::Mostrado {
                indice,
                ref_stash,
                diff,
                truncado,
                bytes,
                bytes_total,
                vazio,
            } => {
                let head = if vazio {
                    format!("O stash {ref_stash} não tem diferenças.")
                } else {
                    format!(
                        "Diff de {ref_stash}: {bytes} bytes{}.",
                        if truncado {
                            format!(" de {bytes_total}, truncado")
                        } else {
                            String::new()
                        }
                    )
                };
                let texto = if vazio {
                    head
                } else {
                    format!("{head}\n\n{diff}")
                };
                let mut dados = Map::new();
                dados.insert("repo".to_string(), json!(repo.raiz_texto));
                dados.insert("acao".to_string(), json!("mostrar"));
                dados.insert("indice".to_string(), json!(indice));
                dados.insert("ref".to_string(), json!(ref_stash));
                dados.insert("diff".to_string(), json!(diff));
                dados.insert("truncado".to_string(), json!(truncado));
                dados.insert("bytes".to_string(), json!(bytes));
                dados.insert("bytes_total".to_string(), json!(bytes_total));
                dados.insert("vazio".to_string(), json!(vazio));
                Ok(ok(texto, dados))
            }
            ResultadoStash::Aplicado {
                acao,
                indice,
                ref_stash,
                mantido,
                total,
            } => {
                let texto = format!(
                    "{ref_stash} {}. Restam {total} stash(es).",
                    if acao == "pop" {
                        "aplicado e removido"
                    } else {
                        "aplicado (mantido na lista)"
                    }
                );
                let mut dados = Map::new();
                dados.insert("repo".to_string(), json!(repo.raiz_texto));
                dados.insert("acao".to_string(), json!(acao));
                dados.insert("indice".to_string(), json!(indice));
                dados.insert("ref".to_string(), json!(ref_stash));
                dados.insert("mantido".to_string(), json!(mantido));
                dados.insert("total".to_string(), json!(total));
                Ok(ok(texto, dados))
            }
            ResultadoStash::Conflito {
                acao,
                ref_stash,
                arquivos,
            } => {
                let mut linhas = vec![format!(
                    "{} de {ref_stash} teve conflito em {} arquivo(s):",
                    if acao == "pop" {
                        "O pop"
                    } else {
                        "A aplicação"
                    },
                    arquivos.len()
                )];
                for f in &arquivos {
                    linhas.push(format!("  {f}"));
                }
                let mut extras = Map::new();
                extras.insert("repo".to_string(), json!(repo.raiz_texto));
                extras.insert("acao".to_string(), json!(acao));
                extras.insert("ref".to_string(), json!(ref_stash));
                extras.insert("conflitos".to_string(), json!(arquivos));
                extras.insert("stash_mantido".to_string(), json!(true));
                Ok(falha_com_dados(
                    "conflito",
                    self.redigir(&linhas.join("\n")),
                    Some(Value::String(
                        "Resolva os conflitos nos arquivos listados e use git_add. O stash continua guardado."
                            .to_string(),
                    )),
                    extras,
                ))
            }
        }
    }

    async fn tool_tag(&self, args: &Map<String, Value>) -> ResultadoGit<Value> {
        let git = self.executor();
        let repo = self.resolver_repo(&git, args, false).await?;
        let acao = Self::req_str(args, "acao")?;
        let nome = Self::opt_str(args, "nome")?;
        let commit = Self::opt_str(args, "commit")?;
        let mensagem = Self::opt_str(args, "mensagem")?;

        match git_tag(
            &git,
            &repo.raiz,
            &acao,
            nome.as_deref(),
            commit.as_deref(),
            mensagem.as_deref(),
        )
        .await?
        {
            ResultadoTag::Listado {
                tags,
                total,
                truncado,
            } => {
                let texto = if tags.is_empty() {
                    "Nenhuma tag.".to_string()
                } else {
                    let mut linhas = vec![format!(
                        "{total} tag(s){}:",
                        if truncado {
                            format!(" (mostrando {})", tags.len())
                        } else {
                            String::new()
                        }
                    )];
                    for t in &tags {
                        let h7: String = t.hash.chars().take(7).collect();
                        let d10: String = t.data.chars().take(10).collect();
                        linhas.push(format!("  {} {h7} {d10} {}", t.nome, t.assunto));
                    }
                    linhas.join("\n")
                };
                let mut dados = Map::new();
                dados.insert("repo".to_string(), json!(repo.raiz_texto));
                dados.insert("acao".to_string(), json!("listar"));
                dados.insert("tags".to_string(), json!(tags));
                dados.insert("total".to_string(), json!(total));
                dados.insert("truncado".to_string(), json!(truncado));
                Ok(ok(texto, dados))
            }
            ResultadoTag::Criado {
                nome,
                hash,
                mensagem,
            } => {
                let h7: String = hash.chars().take(7).collect();
                let mut dados = Map::new();
                dados.insert("repo".to_string(), json!(repo.raiz_texto));
                dados.insert("acao".to_string(), json!("criar"));
                dados.insert("nome".to_string(), json!(nome));
                dados.insert("hash".to_string(), json!(hash));
                dados.insert("mensagem".to_string(), json!(mensagem));
                Ok(ok(format!("Tag {nome} criada em {h7}."), dados))
            }
        }
    }

    async fn tool_clone(&self, args: &Map<String, Value>) -> ResultadoGit<Value> {
        let git = self.executor();
        let url = Self::req_str(args, "url")?;
        let destino = Self::req_str(args, "destino")?;
        let branch = Self::opt_str(args, "branch")?;
        let profundidade = Self::opt_i64(args, "profundidade")?
            .map(|n| {
                if !(1..=100_000).contains(&n) {
                    Err(ErroGit::argumento(
                        "\"profundidade\" tem de estar entre 1 e 100000.",
                    ))
                } else {
                    Ok(n as u32)
                }
            })
            .transpose()?;

        let prov = crate::repositorios::analisar_url_remota(&url).map(|r| r.provedor);
        let cred = self.credencial_para_provedor(prov);
        let mut raizes = self.pastas_projeto.clone();
        raizes.push(self.pasta_cofre.clone());
        for p in listar_projetos_cofre(&self.pasta_cofre) {
            if let Some(c) = p.caminho_clone {
                if let Some(pai) = Path::new(&c).parent() {
                    raizes.push(pai.to_path_buf());
                }
            }
        }

        let res = git_clone(
            &git,
            &url,
            &destino,
            branch.as_deref(),
            profundidade,
            &raizes,
            self.config.permitir_qualquer_pasta,
            self.config.permitir_url_local_clone,
            cred,
        )
        .await?;

        let mut detalhe = Vec::new();
        if let Some(ref b) = res.branch {
            detalhe.push(format!("branch {b}"));
        }
        if let Some(ref h) = res.hash {
            detalhe.push(h.chars().take(7).collect());
        }
        let sufixo = if detalhe.is_empty() {
            String::new()
        } else {
            format!(" ({})", detalhe.join(", "))
        };

        let mut dados = Map::new();
        dados.insert("destino".to_string(), json!(res.destino));
        dados.insert("url".to_string(), json!(res.url));
        dados.insert("branch".to_string(), json!(res.branch));
        dados.insert("hash".to_string(), json!(res.hash));
        dados.insert("profundidade".to_string(), json!(res.profundidade));
        Ok(ok(
            format!("Repositório clonado em {}{sufixo}.", res.destino),
            dados,
        ))
    }

    // -----------------------------------------------------------------------
    // 9 tools de provedor (GitHub e Bitbucket)
    // -----------------------------------------------------------------------

    #[allow(clippy::type_complexity)]
    fn preparar_provedor(
        &self,
        repo: &RepositorioResolvido,
    ) -> ResultadoGit<(
        Arc<dyn CofreSegredos>,
        ReferenciaRemota,
        String,
        String,
        String,
    )> {
        let Some(ref rem) = repo.remoto else {
            return Err(ErroGit::remoto(
                "argumento_invalido",
                "Não dá para falar com um provedor: o repositório não tem remoto configurado.",
                None,
                Some(Value::String(
                    "Confira os remotos com git_status (remoto=true).".to_string(),
                )),
            ));
        };
        let Some(ref ref_r) = rem.referencia else {
            return Err(ErroGit::remoto(
                "argumento_invalido",
                format!(
                    "Não dá para falar com um provedor: o remoto {} ({}) não é do GitHub nem do Bitbucket.",
                    rem.nome, rem.url
                ),
                None,
                Some(Value::String(
                    "Confira os remotos com git_status (remoto=true).".to_string(),
                )),
            ));
        };
        let cofre = self.cofre().ok_or_else(|| {
            ErroGit::remoto(
                "servico_secrets_ausente",
                "O cofre de segredos (Environment Keys) não está ativo.",
                None,
                None,
            )
        })?;
        let cfg = match ref_r.provedor {
            IdProvedor::Github => self.config.secret_github.as_deref(),
            IdProvedor::Bitbucket => self.config.secret_bitbucket.as_deref(),
        };
        let meta = localizar_secret_provedor(&cofre, ref_r.provedor, cfg)?;
        Ok((cofre, ref_r.clone(), meta.nome, meta.tipo, rem.nome.clone()))
    }

    fn enriquecer_erro_provedor(
        &self,
        erro: ErroGit,
        provedor: IdProvedor,
        nome_secret: &str,
    ) -> ErroGit {
        match erro {
            ErroGit::Remoto {
                codigo,
                mensagem,
                status: Some(s @ (404 | 405)),
                ..
            } => ErroGit::Remoto {
                codigo,
                mensagem,
                status: Some(s),
                dica: Some(dica_fora_da_lista(provedor, nome_secret)),
            },
            outro => outro,
        }
    }

    async fn tool_pr_criar(&self, args: &Map<String, Value>) -> ResultadoGit<Value> {
        let git = self.executor();
        let repo = self.resolver_repo(&git, args, false).await?;
        let origem = Self::req_str(args, "origem")?.trim().to_string();
        let destino = Self::req_str(args, "destino")?.trim().to_string();
        let titulo = Self::req_str(args, "titulo")?.trim().to_string();
        let descricao = Self::opt_str(args, "descricao")?;
        let rascunho = Self::opt_bool(args, "rascunho")? == Some(true);

        validar_nome_ref(&origem, Some((&git, &repo.raiz))).await?;
        validar_nome_ref(&destino, Some((&git, &repo.raiz))).await?;
        if origem == destino {
            return Err(ErroGit::argumento(
                "A origem e o destino do PR são a mesma branch.",
            ));
        }

        let (cofre, ref_r, nome_secret, tipo_secret, nome_remoto) =
            self.preparar_provedor(&repo)?;
        let mut avisos = Vec::new();
        let cred = resolver_credencial_cofre(cofre.as_ref(), &nome_secret).ok();
        match git
            .executar_com_opcoes(
                &repo.raiz,
                &[
                    "ls-remote",
                    "--heads",
                    &nome_remoto,
                    &format!("refs/heads/{origem}"),
                ],
                OpcoesGit {
                    tempo_limite: Some(Duration::from_secs(30)),
                    credencial: cred,
                    ..Default::default()
                },
            )
            .await
        {
            Ok(out) => {
                let heads = analisar_ls_remote(&out.stdout);
                if !heads.iter().any(|h| h.nome == origem) {
                    return Ok(falha(
                        "argumento_invalido",
                        format!("A branch de origem \"{origem}\" não existe no remoto {nome_remoto}: o PR não foi aberto."),
                        Some(Value::String(
                            "Envie a branch antes com git_push (definir_upstream=true) e chame git_pr_criar de novo."
                                .to_string(),
                        )),
                    ));
                }
            }
            Err(e) => {
                avisos.push(format!(
                    "Não foi possível confirmar no remoto {nome_remoto} que a branch {origem} existe: {}",
                    self.redigir(&e.to_string())
                ));
            }
        }
        avisos.extend(avisos_gitflow(&origem, &destino));

        let http = ContextoHttp {
            cofre: &cofre,
            nome_secret: nome_secret.clone(),
            tipo_secret,
        };
        let pr = match ref_r.provedor {
            IdProvedor::Github => {
                ClienteGithub::novo(&http, &ref_r, &self.config.urls_provedores)
                    .criar_pr(&origem, &destino, &titulo, descricao.as_deref(), rascunho)
                    .await
            }
            IdProvedor::Bitbucket => {
                ClienteBitbucket::novo(&http, &ref_r, &self.config.urls_provedores)
                    .criar_pr(&origem, &destino, &titulo, descricao.as_deref(), rascunho)
                    .await
            }
        }
        .map_err(|e| self.enriquecer_erro_provedor(e, ref_r.provedor, &nome_secret))?;

        let mut texto = format!(
            "PR #{} aberto ({} -> {}){}: {}",
            pr.numero,
            pr.origem,
            pr.destino,
            if rascunho { " como rascunho" } else { "" },
            pr.titulo
        );
        if !pr.url.is_empty() {
            texto.push('\n');
            texto.push_str(&pr.url);
        }
        let mut partes = vec![texto];
        partes.extend(avisos.iter().cloned());

        let mut dados = pr_dados(&pr, false);
        dados.insert("repo".to_string(), json!(repo.raiz_texto));
        dados.insert("provedor".to_string(), json!(ref_r.provedor.as_str()));
        dados.insert("rascunho".to_string(), json!(rascunho));
        Ok(ok_com_extras(partes.join("\n"), dados, None, &avisos))
    }

    async fn tool_pr_listar(&self, args: &Map<String, Value>) -> ResultadoGit<Value> {
        let git = self.executor();
        let repo = self.resolver_repo(&git, args, true).await?;
        let estado = Self::opt_str(args, "estado")?.unwrap_or_else(|| "aberto".to_string());
        if !matches!(estado.as_str(), "aberto" | "mesclado" | "fechado" | "todos") {
            return Err(ErroGit::argumento(format!(
                "estado inválido: {estado} (use aberto, mesclado, fechado ou todos)."
            )));
        }
        let limite = Self::opt_i64(args, "limite")?.unwrap_or(20);
        if !(1..=100).contains(&limite) {
            return Err(ErroGit::argumento("\"limite\" tem de estar entre 1 e 100."));
        }
        let origem = Self::opt_str(args, "origem")?;
        let destino = Self::opt_str(args, "destino")?;

        let (cofre, ref_r, nome_secret, tipo_secret, _) = self.preparar_provedor(&repo)?;
        let http = ContextoHttp {
            cofre: &cofre,
            nome_secret: nome_secret.clone(),
            tipo_secret,
        };
        let lista = match ref_r.provedor {
            IdProvedor::Github => {
                ClienteGithub::novo(&http, &ref_r, &self.config.urls_provedores)
                    .listar_prs(
                        &estado,
                        origem.as_deref(),
                        destino.as_deref(),
                        limite as usize,
                    )
                    .await
            }
            IdProvedor::Bitbucket => {
                ClienteBitbucket::novo(&http, &ref_r, &self.config.urls_provedores)
                    .listar_prs(
                        &estado,
                        origem.as_deref(),
                        destino.as_deref(),
                        limite as usize,
                    )
                    .await
            }
        }
        .map_err(|e| self.enriquecer_erro_provedor(e, ref_r.provedor, &nome_secret))?;

        let texto = if lista.itens.is_empty() {
            format!(
                "Nenhum PR {}encontrado.",
                if estado == "todos" {
                    String::new()
                } else {
                    format!("{estado} ")
                }
            )
        } else {
            let mut linhas = vec![format!(
                "{} PR(s) ({estado}){}:",
                lista.itens.len(),
                if lista.truncado {
                    format!(", limite de {limite}: pode haver mais")
                } else {
                    String::new()
                }
            )];
            for pr in &lista.itens {
                linhas.push(linha_pr(pr));
            }
            linhas.join("\n")
        };

        let prs_json: Vec<Value> = lista
            .itens
            .iter()
            .map(|p| Value::Object(pr_dados(p, true)))
            .collect();
        let mut dados = Map::new();
        dados.insert("repo".to_string(), json!(repo.raiz_texto));
        dados.insert("provedor".to_string(), json!(ref_r.provedor.as_str()));
        dados.insert("estado".to_string(), json!(estado));
        dados.insert("prs".to_string(), Value::Array(prs_json));
        dados.insert("total".to_string(), json!(lista.itens.len()));
        dados.insert("truncado".to_string(), json!(lista.truncado));
        Ok(ok(texto, dados))
    }

    async fn tool_pr_obter(&self, args: &Map<String, Value>) -> ResultadoGit<Value> {
        let git = self.executor();
        let repo = self.resolver_repo(&git, args, true).await?;
        let numero = Self::req_u64_pos(args, "numero")?;
        let incluir = Self::opt_str_list(args, "incluir")?.unwrap_or_default();
        for item in &incluir {
            if !matches!(item.as_str(), "commits" | "diff" | "comentarios") {
                return Err(ErroGit::argumento(format!(
                    "incluir inválido: {item} (use commits, diff ou comentarios)."
                )));
            }
        }
        let max_bytes = match Self::opt_i64(args, "max_bytes_diff")? {
            None | Some(..=0) => MAX_DIFF_PR_PADRAO,
            Some(n) => (n as usize).min(MAX_DIFF_PR_LIMITE),
        };

        let (cofre, ref_r, nome_secret, tipo_secret, _) = self.preparar_provedor(&repo)?;
        let http = ContextoHttp {
            cofre: &cofre,
            nome_secret: nome_secret.clone(),
            tipo_secret,
        };
        let det = match ref_r.provedor {
            IdProvedor::Github => {
                ClienteGithub::novo(&http, &ref_r, &self.config.urls_provedores)
                    .obter_pr(numero, &incluir, max_bytes)
                    .await
            }
            IdProvedor::Bitbucket => {
                ClienteBitbucket::novo(&http, &ref_r, &self.config.urls_provedores)
                    .obter_pr(numero, &incluir, max_bytes)
                    .await
            }
        }
        .map_err(|e| self.enriquecer_erro_provedor(e, ref_r.provedor, &nome_secret))?;

        let mut linhas = vec![linha_pr(&det.pr)];
        if let Some(ref desc) = det.pr.descricao {
            if !desc.trim().is_empty() {
                linhas.push(String::new());
                linhas.push(desc.trim().to_string());
            }
        }
        if let Some(ref commits) = det.commits {
            linhas.push(String::new());
            linhas.push(format!("Commits ({}):", commits.len()));
            for c in commits {
                let h7: String = c.hash.chars().take(7).collect();
                let prim = c.mensagem.lines().next().unwrap_or("");
                linhas.push(format!("  {h7} {}: {prim}", c.autor));
            }
        }
        if let Some(ref comentarios) = det.comentarios {
            linhas.push(String::new());
            linhas.push(format!("Comentários ({}):", comentarios.len()));
            for c in comentarios {
                let prim = c.texto.trim().lines().next().unwrap_or("");
                linhas.push(format!("  {}: {prim}", c.autor));
            }
        }
        if let Some(ref diff) = det.diff {
            linhas.push(String::new());
            if diff.is_empty() {
                linhas.push("Diff vazio.".to_string());
            } else {
                linhas.push(format!(
                    "Diff{}:",
                    if det.diff_truncado == Some(true) {
                        " (truncado)"
                    } else {
                        ""
                    }
                ));
                linhas.push(diff.clone());
            }
        }

        let mut dados = pr_dados(&det.pr, false);
        dados.insert("repo".to_string(), json!(repo.raiz_texto));
        dados.insert("provedor".to_string(), json!(ref_r.provedor.as_str()));
        if let Some(commits) = det.commits {
            dados.insert("commits".to_string(), json!(commits));
        }
        if let Some(comentarios) = det.comentarios {
            dados.insert("comentarios".to_string(), json!(comentarios));
        }
        if let Some(diff) = det.diff {
            dados.insert("diff".to_string(), json!(diff));
            dados.insert(
                "diff_truncado".to_string(),
                json!(det.diff_truncado == Some(true)),
            );
        }
        Ok(ok(linhas.join("\n"), dados))
    }

    async fn tool_pr_comentar(&self, args: &Map<String, Value>) -> ResultadoGit<Value> {
        let git = self.executor();
        let repo = self.resolver_repo(&git, args, false).await?;
        let numero = Self::req_u64_pos(args, "numero")?;
        let texto = Self::req_str(args, "texto")?;

        let (cofre, ref_r, nome_secret, tipo_secret, _) = self.preparar_provedor(&repo)?;
        let http = ContextoHttp {
            cofre: &cofre,
            nome_secret: nome_secret.clone(),
            tipo_secret,
        };
        let c = match ref_r.provedor {
            IdProvedor::Github => {
                ClienteGithub::novo(&http, &ref_r, &self.config.urls_provedores)
                    .comentar_pr(numero, &texto)
                    .await
            }
            IdProvedor::Bitbucket => {
                ClienteBitbucket::novo(&http, &ref_r, &self.config.urls_provedores)
                    .comentar_pr(numero, &texto)
                    .await
            }
        }
        .map_err(|e| self.enriquecer_erro_provedor(e, ref_r.provedor, &nome_secret))?;

        let msg = match &c.url {
            Some(u) => format!("Comentário publicado no PR #{numero}: {u}"),
            None => format!("Comentário publicado no PR #{numero}."),
        };
        let mut dados = Map::new();
        dados.insert("repo".to_string(), json!(repo.raiz_texto));
        dados.insert("provedor".to_string(), json!(ref_r.provedor.as_str()));
        dados.insert("numero".to_string(), json!(numero));
        dados.insert(
            "comentario".to_string(),
            json!({
                "id": c.id,
                "autor": c.autor,
                "criado_em": c.criado_em,
                "url": c.url,
            }),
        );
        Ok(ok(msg, dados))
    }

    async fn tool_pr_merge(&self, args: &Map<String, Value>) -> ResultadoGit<Value> {
        let git = self.executor();
        let repo = self.resolver_repo(&git, args, false).await?;
        let numero = Self::req_u64_pos(args, "numero")?;
        let destino = Self::req_str(args, "destino")?.trim().to_string();
        let titulo = Self::req_str(args, "titulo")?.trim().to_string();
        let estrategia = analisar_estrategia_merge(&Self::req_str(args, "estrategia")?)?;
        let mensagem = Self::opt_str(args, "mensagem")?;

        let (cofre, ref_r, nome_secret, tipo_secret, _) = self.preparar_provedor(&repo)?;
        let http = ContextoHttp {
            cofre: &cofre,
            nome_secret: nome_secret.clone(),
            tipo_secret,
        };

        let det = match ref_r.provedor {
            IdProvedor::Github => {
                ClienteGithub::novo(&http, &ref_r, &self.config.urls_provedores)
                    .obter_pr(numero, &[], 0)
                    .await
            }
            IdProvedor::Bitbucket => {
                ClienteBitbucket::novo(&http, &ref_r, &self.config.urls_provedores)
                    .obter_pr(numero, &[], 0)
                    .await
            }
        }
        .map_err(|e| self.enriquecer_erro_provedor(e, ref_r.provedor, &nome_secret))?;

        let pr = det.pr;
        if pr.estado != EstadoPr::Aberto {
            return Ok(falha(
                "argumento_invalido",
                format!(
                    "O PR #{numero} está {}: só um PR aberto pode ser mesclado. Nada foi mesclado.",
                    pr.estado.as_str()
                ),
                Some(Value::String(format!(
                    "Confira o PR com git_pr_obter (número {numero})."
                ))),
            ));
        }
        let mut diverge = Vec::new();
        if destino != pr.destino.trim() {
            diverge.push(format!(
                "o destino real é \"{}\" (informado \"{destino}\")",
                pr.destino
            ));
        }
        if titulo != pr.titulo.trim() {
            diverge.push(format!(
                "o título real é \"{}\" (informado \"{titulo}\")",
                pr.titulo
            ));
        }
        if !diverge.is_empty() {
            let mut extras = Map::new();
            extras.insert("numero".to_string(), json!(numero));
            extras.insert("destino_informado".to_string(), json!(destino));
            extras.insert("destino_real".to_string(), json!(pr.destino));
            extras.insert("titulo_informado".to_string(), json!(titulo));
            extras.insert("titulo_real".to_string(), json!(pr.titulo));
            return Ok(falha_com_dados(
                "aprovacao_divergente",
                format!(
                    "O PR #{numero} não é o que foi aprovado: {}. Nada foi mesclado.",
                    diverge.join("; ")
                ),
                Some(Value::String(
                    "Leia o PR com git_pr_obter, confirme com o usuário e chame git_pr_merge de novo com o destino e o título reais."
                        .to_string(),
                )),
                extras,
            ));
        }

        let res = match ref_r.provedor {
            IdProvedor::Github => {
                ClienteGithub::novo(&http, &ref_r, &self.config.urls_provedores)
                    .mesclar_pr(
                        numero,
                        estrategia,
                        &pr.titulo,
                        mensagem.as_deref(),
                        pr.head_sha.as_deref(),
                    )
                    .await
            }
            IdProvedor::Bitbucket => {
                ClienteBitbucket::novo(&http, &ref_r, &self.config.urls_provedores)
                    .mesclar_pr(numero, estrategia, mensagem.as_deref())
                    .await
            }
        }
        .map_err(|e| self.enriquecer_erro_provedor(e, ref_r.provedor, &nome_secret))?;

        if !res.mesclado {
            return Ok(falha(
                "resposta_invalida",
                format!(
                    "O {} não confirmou o merge do PR #{numero} (estado {}).",
                    ref_r.provedor.nome_exibicao(),
                    res.estado.as_str()
                ),
                Some(Value::String(format!(
                    "Confira o PR com git_pr_obter (número {numero})."
                ))),
            ));
        }

        let url = res.url.unwrap_or_else(|| pr.url.clone());
        let commit_curto = res
            .commit
            .as_deref()
            .map(|c| format!(": {}", c.chars().take(7).collect::<String>()))
            .unwrap_or_default();
        let texto = format!(
            "PR #{numero} mesclado em {} ({}){commit_curto}. A branch {} foi mantida.",
            pr.destino,
            estrategia.as_str(),
            pr.origem
        );

        let mut dados = Map::new();
        dados.insert("repo".to_string(), json!(repo.raiz_texto));
        dados.insert("provedor".to_string(), json!(ref_r.provedor.as_str()));
        dados.insert("numero".to_string(), json!(numero));
        dados.insert("mesclado".to_string(), json!(true));
        dados.insert("commit".to_string(), json!(res.commit));
        dados.insert("url".to_string(), json!(url));
        dados.insert("destino".to_string(), json!(pr.destino));
        dados.insert("origem".to_string(), json!(pr.origem));
        dados.insert("titulo".to_string(), json!(pr.titulo));
        Ok(ok(texto, dados))
    }

    async fn tool_pipeline_status(&self, args: &Map<String, Value>) -> ResultadoGit<Value> {
        let git = self.executor();
        let repo = self.resolver_repo(&git, args, true).await?;
        let limite = Self::opt_i64(args, "limite")?.unwrap_or(5);
        if !(1..=20).contains(&limite) {
            return Err(ErroGit::argumento("\"limite\" tem de estar entre 1 e 20."));
        }
        let commit = Self::opt_str(args, "commit")?;
        let numero_pr = Self::opt_i64(args, "numero_pr")?
            .map(|n| {
                if n < 1 {
                    Err(ErroGit::argumento(
                        "\"numero_pr\" tem de ser maior que zero.",
                    ))
                } else {
                    Ok(n as u64)
                }
            })
            .transpose()?;
        let mut branch = Self::opt_str(args, "branch")?;
        if branch.is_none() && commit.is_none() && numero_pr.is_none() {
            branch = branch_atual(&git, &repo.raiz).await;
            if branch.is_none() {
                return Err(ErroGit::argumento(
                    "O repositório está com o HEAD solto: informe branch, commit ou numero_pr.",
                ));
            }
        }

        let (cofre, ref_r, nome_secret, tipo_secret, _) = self.preparar_provedor(&repo)?;
        let http = ContextoHttp {
            cofre: &cofre,
            nome_secret: nome_secret.clone(),
            tipo_secret,
        };
        let lista = match ref_r.provedor {
            IdProvedor::Github => {
                ClienteGithub::novo(&http, &ref_r, &self.config.urls_provedores)
                    .status_pipelines(
                        branch.as_deref(),
                        commit.as_deref(),
                        numero_pr,
                        limite as usize,
                        true,
                    )
                    .await
            }
            IdProvedor::Bitbucket => {
                ClienteBitbucket::novo(&http, &ref_r, &self.config.urls_provedores)
                    .status_pipelines(
                        branch.as_deref(),
                        commit.as_deref(),
                        numero_pr,
                        limite as usize,
                        true,
                    )
                    .await
            }
        }
        .map_err(|e| self.enriquecer_erro_provedor(e, ref_r.provedor, &nome_secret))?;

        let texto = if lista.itens.is_empty() {
            "Nenhum pipeline encontrado.".to_string()
        } else {
            let mut linhas = vec![format!(
                "{} pipeline(s){}:",
                lista.itens.len(),
                if lista.truncado {
                    format!(", limite de {limite}: pode haver mais")
                } else {
                    String::new()
                }
            )];
            for p in &lista.itens {
                linhas.extend(linhas_pipeline(p));
            }
            linhas.join("\n")
        };

        let mut dados = Map::new();
        dados.insert("repo".to_string(), json!(repo.raiz_texto));
        dados.insert("provedor".to_string(), json!(ref_r.provedor.as_str()));
        if let Some(ref b) = branch {
            dados.insert("branch".to_string(), json!(b));
        }
        dados.insert("pipelines".to_string(), json!(lista.itens));
        dados.insert("total".to_string(), json!(lista.itens.len()));
        dados.insert("truncado".to_string(), json!(lista.truncado));
        Ok(ok(texto, dados))
    }

    async fn tool_pipeline_aguardar(
        &self,
        args: &Map<String, Value>,
        cancelamento: Option<SinalCancelamento>,
    ) -> ResultadoGit<Value> {
        let git = self.executor();
        let repo = self.resolver_repo(&git, args, true).await?;
        let timeout_s = Self::opt_i64(args, "timeout_segundos")?.unwrap_or(600);
        if !(1..=1800).contains(&timeout_s) {
            return Err(ErroGit::argumento(
                "\"timeout_segundos\" tem de estar entre 1 e 1800.",
            ));
        }
        let intervalo_s = Self::opt_i64(args, "intervalo_segundos")?.unwrap_or(15);
        if !(1..=120).contains(&intervalo_s) {
            return Err(ErroGit::argumento(
                "\"intervalo_segundos\" tem de estar entre 1 e 120.",
            ));
        }
        let commit = Self::opt_str(args, "commit")?;
        let numero_pr = Self::opt_i64(args, "numero_pr")?
            .map(|n| {
                if n < 1 {
                    Err(ErroGit::argumento(
                        "\"numero_pr\" tem de ser maior que zero.",
                    ))
                } else {
                    Ok(n as u64)
                }
            })
            .transpose()?;
        let pipeline_id = match args.get("pipeline") {
            None | Some(Value::Null) => None,
            Some(Value::String(s)) => {
                let limpo = s.trim().trim_start_matches('#');
                if limpo.is_empty() {
                    None
                } else {
                    Some(limpo.to_string())
                }
            }
            Some(Value::Number(n)) => Some(n.to_string()),
            _ => {
                return Err(ErroGit::argumento(
                    "\"pipeline\" tem de ser o número ou o id do pipeline.",
                ));
            }
        };

        let mut branch = Self::opt_str(args, "branch")?;
        if branch.is_none() && commit.is_none() && numero_pr.is_none() && pipeline_id.is_none() {
            branch = branch_atual(&git, &repo.raiz).await;
            if branch.is_none() {
                return Err(ErroGit::argumento(
                    "O repositório está com o HEAD solto: informe branch, commit, numero_pr ou pipeline.",
                ));
            }
        }

        let (cofre, ref_r, nome_secret, tipo_secret, _) = self.preparar_provedor(&repo)?;
        let http = ContextoHttp {
            cofre: &cofre,
            nome_secret: nome_secret.clone(),
            tipo_secret,
        };

        let limite_consulta = if pipeline_id.is_some() { 20 } else { 5 };
        let escolher = |itens: &[InfoPipeline]| -> Option<InfoPipeline> {
            match &pipeline_id {
                None => itens.first().cloned(),
                Some(pid) => itens
                    .iter()
                    .find(|p| {
                        p.id == *pid || p.url.trim_end_matches('/').ends_with(&format!("/{pid}"))
                    })
                    .cloned(),
            }
        };

        let inicio = Instant::now();
        let prazo = Duration::from_secs(timeout_s as u64);
        let passo_espera = match self.config.intervalo_espera_min_ms {
            Some(ms) => Duration::from_millis(ms),
            None => Duration::from_secs(intervalo_s as u64),
        };
        let mut consultas: u32 = 0;
        let mut falhas_seguidas: u32 = 0;
        let mut atual: Option<InfoPipeline> = None;
        let mut cancelado = false;

        loop {
            if cancelamento
                .as_ref()
                .is_some_and(SinalCancelamento::esta_cancelado)
            {
                cancelado = true;
                break;
            }
            consultas += 1;
            let resp = match ref_r.provedor {
                IdProvedor::Github => {
                    ClienteGithub::novo(&http, &ref_r, &self.config.urls_provedores)
                        .status_pipelines(
                            branch.as_deref(),
                            commit.as_deref(),
                            numero_pr,
                            limite_consulta,
                            false,
                        )
                        .await
                }
                IdProvedor::Bitbucket => {
                    ClienteBitbucket::novo(&http, &ref_r, &self.config.urls_provedores)
                        .status_pipelines(
                            branch.as_deref(),
                            commit.as_deref(),
                            numero_pr,
                            limite_consulta,
                            false,
                        )
                        .await
                }
            };

            match resp {
                Ok(lista) => {
                    atual = escolher(&lista.itens);
                    falhas_seguidas = 0;
                }
                Err(err) => {
                    falhas_seguidas += 1;
                    if falhas_seguidas > MAX_FALHAS_ESPERA {
                        return Err(self.enriquecer_erro_provedor(
                            err,
                            ref_r.provedor,
                            &nome_secret,
                        ));
                    }
                }
            }

            if atual.as_ref().is_some_and(|p| p.estado.eh_final()) {
                break;
            }
            if cancelamento
                .as_ref()
                .is_some_and(SinalCancelamento::esta_cancelado)
            {
                cancelado = true;
                break;
            }
            let decorrido = inicio.elapsed();
            if decorrido >= prazo {
                break;
            }
            let esperar = passo_espera.min(prazo - decorrido);
            tokio::select! {
                _ = tokio::time::sleep(esperar) => {}
                _ = async {
                    match cancelamento {
                        Some(ref c) => c.aguardar().await,
                        None => std::future::pending::<()>().await,
                    }
                } => {
                    cancelado = true;
                    break;
                }
            }
        }

        // Busca steps uma única vez no fim
        if atual.is_some() {
            let completo = match ref_r.provedor {
                IdProvedor::Github => {
                    ClienteGithub::novo(&http, &ref_r, &self.config.urls_provedores)
                        .status_pipelines(
                            branch.as_deref(),
                            commit.as_deref(),
                            numero_pr,
                            limite_consulta,
                            true,
                        )
                        .await
                }
                IdProvedor::Bitbucket => {
                    ClienteBitbucket::novo(&http, &ref_r, &self.config.urls_provedores)
                        .status_pipelines(
                            branch.as_deref(),
                            commit.as_deref(),
                            numero_pr,
                            limite_consulta,
                            true,
                        )
                        .await
                }
            };
            if let Ok(lista) = completo {
                if let Some(p) = escolher(&lista.itens) {
                    atual = Some(p);
                }
            }
        }

        let espera_s = inicio.elapsed().as_secs();
        let terminou = atual.as_ref().is_some_and(|p| p.estado.eh_final());
        let duracao_s: Option<i64> = if terminou {
            atual.as_ref().and_then(|p| {
                DateTime::parse_from_rfc3339(&p.criado_em)
                    .ok()
                    .map(|dt| (Utc::now() - dt.with_timezone(&Utc)).num_seconds().max(0))
            })
        } else {
            None
        };
        let falhos: Vec<Value> = atual
            .as_ref()
            .map(|p| {
                p.steps
                    .iter()
                    .filter(|s| {
                        matches!(
                            s.estado,
                            crate::provedores::tipos::EstadoPipeline::Falha
                                | crate::provedores::tipos::EstadoPipeline::Parado
                        )
                    })
                    .map(|s| json!({ "nome": s.nome, "estado": s.estado.as_str() }))
                    .collect()
            })
            .unwrap_or_default();

        let motivo = if cancelado {
            "cancelado"
        } else if terminou {
            "terminou"
        } else if atual.is_none() {
            "sem_pipeline"
        } else {
            "timeout"
        };

        let texto = match &atual {
            None => format!(
                "Nenhum pipeline apareceu em {espera_s}s ({consultas} consulta(s)). Confira se o push chegou ao remoto ou chame de novo."
            ),
            Some(p) => {
                let mut linhas = vec![if terminou {
                    let dur = duracao_s
                        .map(|d| format!(" em {d}s"))
                        .unwrap_or_default();
                    format!("Pipeline terminou: {}{dur}.", p.estado.as_str())
                } else {
                    format!(
                        "O pipeline ainda não terminou ({}) depois de {espera_s}s{}: chame git_pipeline_aguardar de novo.",
                        p.estado.as_str(),
                        if cancelado { " (chamada cancelada)" } else { "" }
                    )
                }];
                linhas.extend(linhas_pipeline(p));
                if !falhos.is_empty() {
                    let nomes: Vec<String> = falhos
                        .iter()
                        .map(|f| {
                            format!(
                                "{} ({})",
                                f["nome"].as_str().unwrap_or(""),
                                f["estado"].as_str().unwrap_or("")
                            )
                        })
                        .collect();
                    linhas.push(format!("Steps com problema: {}.", nomes.join(", ")));
                }
                linhas.join("\n")
            }
        };

        let mut dados = Map::new();
        dados.insert("repo".to_string(), json!(repo.raiz_texto));
        dados.insert("provedor".to_string(), json!(ref_r.provedor.as_str()));
        dados.insert("terminou".to_string(), json!(terminou));
        dados.insert("motivo".to_string(), json!(motivo));
        dados.insert(
            "estado".to_string(),
            json!(atual.as_ref().map(|p| p.estado.as_str())),
        );
        if let Some(ref p) = atual {
            dados.insert("id".to_string(), json!(p.id));
            dados.insert("branch".to_string(), json!(p.branch));
            dados.insert("commit".to_string(), json!(p.commit));
            dados.insert("url".to_string(), json!(p.url));
            dados.insert("criado_em".to_string(), json!(p.criado_em));
            dados.insert("steps".to_string(), json!(p.steps));
        }
        dados.insert("duracao_segundos".to_string(), json!(duracao_s));
        dados.insert("espera_segundos".to_string(), json!(espera_s));
        dados.insert("consultas".to_string(), json!(consultas));
        dados.insert("steps_com_falha".to_string(), Value::Array(falhos));
        Ok(ok(texto, dados))
    }

    async fn tool_release_criar(&self, args: &Map<String, Value>) -> ResultadoGit<Value> {
        let git = self.executor();
        let repo = self.resolver_repo(&git, args, false).await?;
        let tag = Self::req_str(args, "tag")?.trim().to_string();
        validar_nome_ref(&tag, Some((&git, &repo.raiz))).await?;

        let anexar_apenas = Self::opt_bool(args, "anexar_apenas")? == Some(true);
        let arquivos = Self::opt_str_list(args, "arquivos")?.unwrap_or_default();
        let ativos = ler_ativos_release(&repo.raiz, &arquivos)?;

        let (cofre, ref_r, nome_secret, tipo_secret, _) = self.preparar_provedor(&repo)?;
        if ref_r.provedor != IdProvedor::Github {
            return Ok(falha(
                "argumento_invalido",
                "Só o GitHub tem releases pela API. No Bitbucket a versão é a tag.",
                Some(Value::String(
                    "Crie a tag com git_tag e envie com git_push (tag).".to_string(),
                )),
            ));
        }

        let http = ContextoHttp {
            cofre: &cofre,
            nome_secret: nome_secret.clone(),
            tipo_secret,
        };
        let gh = ClienteGithub::novo(&http, &ref_r, &self.config.urls_provedores);

        if anexar_apenas {
            let extras: Vec<&str> = [
                "titulo",
                "notas",
                "alvo",
                "gerar_notas",
                "rascunho",
                "prerelease",
            ]
            .into_iter()
            .filter(|k| args.get(*k).is_some_and(|v| !v.is_null()))
            .collect();
            if !extras.is_empty() {
                return Err(ErroGit::argumento(format!(
                    "Com anexar_apenas=true não use {}: a release já existe e só ganha arquivos.",
                    extras.join(", ")
                )));
            }
            if ativos.is_empty() {
                return Err(ErroGit::argumento(
                    "\"arquivos\" tem de ter pelo menos um arquivo com anexar_apenas=true.",
                ));
            }
            let rel = gh
                .anexar_release(&tag, &ativos)
                .await
                .map_err(|e| self.enriquecer_erro_provedor(e, ref_r.provedor, &nome_secret))?;
            let mut dados = Map::new();
            dados.insert("repo".to_string(), json!(repo.raiz_texto));
            dados.insert("provedor".to_string(), json!("github"));
            dados.insert("id".to_string(), json!(rel.id));
            dados.insert("tag".to_string(), json!(rel.tag));
            dados.insert("url".to_string(), json!(rel.url));
            dados.insert("arquivos".to_string(), json!(rel.ativos));
            return Ok(ok(
                format!(
                    "{} arquivo(s) anexado(s) à release {}: {}",
                    rel.ativos.len(),
                    rel.tag,
                    rel.ativos.join(", ")
                ),
                dados,
            ));
        }

        let titulo = Self::opt_str(args, "titulo")?;
        let notas = Self::opt_str(args, "notas")?;
        let alvo = Self::opt_str(args, "alvo")?;
        if let Some(ref a) = alvo {
            validar_nome_ref(a, Some((&git, &repo.raiz))).await?;
        }
        let gerar_notas = Self::opt_bool(args, "gerar_notas")?.unwrap_or(true);
        let rascunho = Self::opt_bool(args, "rascunho")? == Some(true);
        let prerelease = Self::opt_bool(args, "prerelease")? == Some(true);

        let rel = gh
            .criar_release(
                &tag,
                titulo.as_deref(),
                notas.as_deref(),
                gerar_notas,
                alvo.as_deref(),
                rascunho,
                prerelease,
                &ativos,
            )
            .await
            .map_err(|e| self.enriquecer_erro_provedor(e, ref_r.provedor, &nome_secret))?;

        let anexos = if rel.ativos.is_empty() {
            String::new()
        } else {
            format!(
                " com {} arquivo(s): {}",
                rel.ativos.len(),
                rel.ativos.join(", ")
            )
        };
        let mut texto = format!(
            "Release {} {}{anexos}",
            rel.tag,
            if rel.rascunho {
                "criada como rascunho"
            } else {
                "publicada"
            }
        );
        if !rel.url.is_empty() {
            texto.push('\n');
            texto.push_str(&rel.url);
        }

        let mut dados = Map::new();
        dados.insert("repo".to_string(), json!(repo.raiz_texto));
        dados.insert("provedor".to_string(), json!("github"));
        dados.insert("id".to_string(), json!(rel.id));
        dados.insert("tag".to_string(), json!(rel.tag));
        dados.insert("titulo".to_string(), json!(rel.titulo));
        dados.insert("url".to_string(), json!(rel.url));
        dados.insert("rascunho".to_string(), json!(rel.rascunho));
        dados.insert("prerelease".to_string(), json!(rel.prerelease));
        dados.insert("arquivos".to_string(), json!(rel.ativos));
        Ok(ok(texto, dados))
    }

    async fn tool_repo_criar(&self, args: &Map<String, Value>) -> ResultadoGit<Value> {
        let git = self.executor();
        let nome = Self::req_str(args, "nome")?.trim().to_string();
        let privado = Self::opt_bool(args, "privado")?.ok_or_else(|| {
            ErroGit::argumento("\"privado\" é obrigatório (true ou false): decida com o usuário.")
        })?;
        let descricao = Self::opt_str(args, "descricao")?;
        let dono = Self::opt_str(args, "dono")?;
        let repo_input = Self::opt_str(args, "repo")?;
        let nome_remoto =
            Self::opt_str(args, "nome_remoto")?.unwrap_or_else(|| "origin".to_string());
        if args.get("nome_remoto").is_some_and(|v| !v.is_null()) && repo_input.is_none() {
            return Err(ErroGit::argumento(
                "\"nome_remoto\" só vale junto com \"repo\".",
            ));
        }

        let local = match repo_input {
            Some(ref inp) => {
                let r = resolver_repositorio(&git, inp, &self.opcoes_resolucao(false)).await?;
                let remotos = git.executar(&r.raiz, &["remote"]).await?;
                if remotos.lines().any(|l| l.trim() == nome_remoto) {
                    return Ok(falha(
                        "argumento_invalido",
                        format!("O repositório local já tem o remoto \"{nome_remoto}\": nada foi criado no GitHub."),
                        Some(Value::String(
                            "Use outro nome_remoto ou confira com git_status (remoto=true)."
                                .to_string(),
                        )),
                    ));
                }
                Some(r)
            }
            None => None,
        };

        let cofre = self.cofre().ok_or_else(|| {
            ErroGit::remoto(
                "servico_secrets_ausente",
                "O cofre de segredos (Environment Keys) não está ativo.",
                None,
                None,
            )
        })?;
        let meta = localizar_secret_provedor(
            &cofre,
            IdProvedor::Github,
            self.config.secret_github.as_deref(),
        )?;
        let http = ContextoHttp {
            cofre: &cofre,
            nome_secret: meta.nome.clone(),
            tipo_secret: meta.tipo,
        };

        let criado = criar_repo_github(
            &http,
            &self.config.urls_provedores,
            &nome,
            privado,
            descricao.as_deref(),
            dono.as_deref(),
        )
        .await?;

        let mut avisos = Vec::new();
        let mut remoto_adicionado = false;
        if let Some(ref loc) = local {
            match git
                .executar(&loc.raiz, &["remote", "add", &nome_remoto, &criado.clone_url])
                .await
            {
                Ok(_) => remoto_adicionado = true,
                Err(e) => avisos.push(format!(
                    "O repositório foi criado, mas o remoto {nome_remoto} não foi adicionado ao clone local: {}",
                    self.redigir(&e.to_string())
                )),
            }
        }

        let mut partes = vec![format!(
            "Repositório {}/{} criado no GitHub ({}): {}",
            criado.dono,
            criado.slug,
            if criado.privado {
                "privado"
            } else {
                "público"
            },
            criado.url
        )];
        if remoto_adicionado {
            if let Some(ref loc) = local {
                partes.push(format!(
                    "Remoto {nome_remoto} adicionado a {}. Envie o código com git_push (definir_upstream=true).",
                    loc.raiz_texto
                ));
            }
        }
        partes.extend(avisos.iter().cloned());

        let mut dados = Map::new();
        dados.insert("provedor".to_string(), json!("github"));
        dados.insert("dono".to_string(), json!(criado.dono));
        dados.insert("slug".to_string(), json!(criado.slug));
        dados.insert(
            "repo".to_string(),
            json!(format!("{}/{}", criado.dono, criado.slug)),
        );
        dados.insert("privado".to_string(), json!(criado.privado));
        dados.insert("url".to_string(), json!(criado.url));
        dados.insert("clone_url".to_string(), json!(criado.clone_url));
        dados.insert("branch_padrao".to_string(), json!(criado.branch_padrao));
        if let Some(ref loc) = local {
            dados.insert("repo_local".to_string(), json!(loc.raiz_texto));
            dados.insert("remoto".to_string(), json!(nome_remoto));
            dados.insert("remoto_adicionado".to_string(), json!(remoto_adicionado));
        }
        Ok(ok_com_extras(partes.join("\n"), dados, None, &avisos))
    }

    // -----------------------------------------------------------------------
    // 4 tools de histórico do projeto
    // -----------------------------------------------------------------------

    async fn tool_registrar_evento(&self, args: &Map<String, Value>) -> ResultadoGit<Value> {
        let git = self.executor();
        let (projeto, cwd) = self
            .resolver_projeto_historico(&git, &Self::req_str(args, "projeto")?)
            .await?;
        let tipo = Self::req_str(args, "tipo")?;
        if !TIPOS_EVENTO.contains(&tipo.as_str()) {
            return Err(ErroGit::argumento(format!(
                "tipo inválido: {tipo} (use {}).",
                TIPOS_EVENTO.join(", ")
            )));
        }
        let titulo = Self::req_str(args, "titulo")?
            .split_whitespace()
            .collect::<Vec<_>>()
            .join(" ");
        let branch = Self::opt_str(args, "branch")?;
        let hash_dado = Self::opt_str(args, "hash")?;
        let url = Self::opt_str(args, "url")?;
        let numero = Self::opt_i64(args, "numero")?;
        if let Some(n) = numero {
            if tipo != "pr" {
                return Err(ErroGit::argumento("\"numero\" só vale com tipo pr."));
            }
            if n < 1 {
                return Err(ErroGit::argumento("\"numero\" tem de ser maior que zero."));
            }
        }
        if let Some(ref b) = branch {
            validar_nome_ref_sintaxe(b)?;
        }
        if let Some(ref h) = hash_dado {
            validar_revisao(h)?;
        }
        if let Some(ref u) = url {
            if !u.starts_with("http://") && !u.starts_with("https://") {
                return Err(ErroGit::argumento(
                    "\"url\" tem de começar com http:// ou https://.",
                ));
            }
        }

        let hash_resolvido = match &hash_dado {
            Some(h) => git
                .executar(
                    &cwd,
                    &["rev-parse", "--verify", "-q", &format!("{h}^{{commit}}")],
                )
                .await
                .ok()
                .map(|s| s.trim().to_string())
                .filter(|s| !s.is_empty()),
            None => None,
        };
        let hash = hash_resolvido.or_else(|| hash_dado.clone());

        let id = if let (true, Some(num)) = (tipo == "pr", numero) {
            let rem = ler_remoto(&git, &cwd).await;
            let Some(ref_r) = rem.and_then(|r| r.referencia) else {
                return Err(ErroGit::argumento(format!(
                    "O remoto do clone de \"{}\" não é do GitHub nem do Bitbucket: não dá para montar o id do PR. Registre sem \"numero\".",
                    projeto.nome
                )));
            };
            id_pr(ref_r.provedor, &ref_r.repo, num as u64)
        } else if let (true, Some(h)) = (tipo == "commit", hash.as_deref()) {
            id_commit(h)
        } else if let (true, Some(b), Some(h)) =
            (tipo == "branch", branch.as_deref(), hash.as_deref())
        {
            id_branch(b, h)
        } else {
            let mut partes = Vec::new();
            if let Some(ref b) = branch {
                partes.push(b.as_str());
            }
            if let Some(ref h) = hash_dado {
                partes.push(h.as_str());
            }
            partes.push(titulo.as_str());
            format!("{tipo}-{}", partes.join("-"))
        };

        let ev = EventoDev {
            tipo,
            projeto: projeto.nome.clone(),
            id: id.clone(),
            titulo,
            data: Utc::now(),
            branch,
            hash,
            url,
            autor: None,
            detalhes: Self::opt_str(args, "detalhes")?,
            estado: Self::opt_str(args, "estado")?,
            ambiente: Self::opt_str(args, "ambiente")?,
        };

        let (caminho, criado) =
            registrar_evento(&self.pasta_cofre, &self.pasta_dados, &projeto, &ev)?;
        let texto = if criado {
            format!("Evento {id} gravado em {caminho}.")
        } else {
            format!("O evento {id} já estava gravado em {caminho}; nada foi criado.")
        };

        let mut dados = Map::new();
        dados.insert("projeto".to_string(), json!(projeto.nome));
        dados.insert("id".to_string(), json!(id));
        dados.insert("criado".to_string(), json!(criado));
        dados.insert("caminho".to_string(), json!(caminho));
        Ok(ok_com_extras(texto, dados, Some(&caminho), &[]))
    }

    async fn tool_changelog(&self, args: &Map<String, Value>) -> ResultadoGit<Value> {
        let git = self.executor();
        let (projeto, cwd) = self
            .resolver_projeto_historico(&git, &Self::req_str(args, "projeto")?)
            .await?;
        let desde = Self::opt_str(args, "desde")?;
        let ate = Self::opt_str(args, "ate")?;
        let versao = Self::opt_str(args, "versao")?;

        let res = gerar_changelog(
            &git,
            &self.pasta_cofre,
            self.cofre(),
            &projeto,
            &cwd,
            desde.as_deref(),
            ate.as_deref(),
            versao.as_deref(),
        )
        .await?;

        let quando = if res.criada { "criada" } else { "atualizada" };
        let faixa = match &res.desde {
            Some(d) => format!("de {d} até {}", res.ate),
            None => format!("desde o primeiro commit até {}", res.ate),
        };
        let mut avisos = Vec::new();
        if res.truncado {
            avisos.push(
                "O intervalo tem mais de 500 commits: os mais antigos não entraram na nota."
                    .to_string(),
            );
        }
        if res.commits == 0 {
            avisos.push("Nenhum commit no intervalo.".to_string());
        }

        let itens_json: Vec<Value> = res
            .itens
            .iter()
            .map(|i| {
                let mut m = Map::new();
                m.insert("tipo".to_string(), json!(i.tipo));
                if let Some(n) = i.numero {
                    m.insert("numero".to_string(), json!(n));
                }
                m.insert("titulo".to_string(), json!(i.titulo));
                m.insert("hash".to_string(), json!(i.hash));
                m.insert("autor".to_string(), json!(i.autor));
                m.insert("commits".to_string(), json!(i.commits.len()));
                Value::Object(m)
            })
            .collect();

        let resumo: Vec<String> = res
            .itens
            .iter()
            .map(|i| {
                if i.tipo == "pr" {
                    format!("- #{} {}", i.numero.unwrap_or(0), i.titulo)
                } else {
                    let h7: String = i.hash.chars().take(7).collect();
                    format!("- {h7} {}", i.titulo)
                }
            })
            .collect();

        let mut texto = format!(
            "Nota de changelog {quando}: {}\nVersão {}, {faixa}: {} commit{}{}.",
            res.caminho,
            res.versao,
            res.commits,
            if res.commits == 1 { "" } else { "s" },
            if res.prs > 0 {
                format!(
                    ", {} pull request{}",
                    res.prs,
                    if res.prs == 1 { "" } else { "s" }
                )
            } else {
                String::new()
            }
        );
        if !resumo.is_empty() {
            texto.push('\n');
            texto.push_str(&resumo.join("\n"));
        }

        let mut dados = Map::new();
        dados.insert("projeto".to_string(), json!(projeto.nome));
        dados.insert("caminho".to_string(), json!(res.caminho));
        dados.insert("criada".to_string(), json!(res.criada));
        dados.insert("atualizada".to_string(), json!(res.atualizada));
        dados.insert("indice_criado".to_string(), json!(res.indice_criado));
        dados.insert("versao".to_string(), json!(res.versao));
        dados.insert("desde".to_string(), json!(res.desde));
        dados.insert("ate".to_string(), json!(res.ate));
        dados.insert("commits".to_string(), json!(res.commits));
        dados.insert("prs".to_string(), json!(res.prs));
        dados.insert("truncado".to_string(), json!(res.truncado));
        dados.insert("itens".to_string(), Value::Array(itens_json));
        Ok(ok_com_extras(texto, dados, Some(&res.caminho), &avisos))
    }

    async fn tool_graph(&self, args: &Map<String, Value>) -> ResultadoGit<Value> {
        let git = self.executor();
        let (projeto, cwd) = self
            .resolver_projeto_historico(&git, &Self::req_str(args, "projeto")?)
            .await?;
        let branch = Self::opt_str(args, "branch")?;
        let hash = Self::opt_str(args, "hash")?;
        let limite = Self::opt_i64(args, "limite")?
            .map(|n| {
                if !(1..=500).contains(&n) {
                    Err(ErroGit::argumento("\"limite\" tem de estar entre 1 e 500."))
                } else {
                    Ok(n as usize)
                }
            })
            .transpose()?
            .unwrap_or(LIMITE_GRAFO_PADRAO);
        let formato = Self::opt_str(args, "formato")?.unwrap_or_else(|| "texto".to_string());
        if !matches!(formato.as_str(), "texto" | "arquivo" | "svg") {
            return Err(ErroGit::argumento(format!(
                "formato inválido: {formato} (use texto, arquivo ou svg)."
            )));
        }
        if let Some(ref b) = branch {
            validar_nome_ref_sintaxe(b)?;
        }
        if let Some(ref h) = hash {
            validar_revisao(h)?;
        }

        let g = gerar_grafo(&git, &cwd, limite, branch.as_deref(), hash.as_deref()).await?;
        let cab = format!(
            "Grafo de {}: {} commit{} em {} faixa{}.",
            projeto.nome,
            g.linhas.len(),
            if g.linhas.len() == 1 { "" } else { "s" },
            g.faixas,
            if g.faixas == 1 { "" } else { "s" }
        );
        if g.linhas.is_empty() {
            let mut dados = Map::new();
            dados.insert("projeto".to_string(), json!(projeto.nome));
            dados.insert("commits".to_string(), json!(0));
            dados.insert("faixas".to_string(), json!(g.faixas));
            dados.insert("formato".to_string(), json!(formato));
            return Ok(ok(
                format!("{cab}\nO repositório ainda não tem commits."),
                dados,
            ));
        }

        let linhas_txt: Vec<String> = g
            .linhas
            .iter()
            .map(|r| {
                let h7: String = r.hash.chars().take(7).collect();
                let refs = if r.refs.is_empty() {
                    String::new()
                } else {
                    format!(" ({})", r.refs.join(", "))
                };
                format!(
                    "{}* {h7}{refs} {} - {}",
                    "| ".repeat(r.faixa),
                    r.assunto,
                    r.autor
                )
            })
            .collect();
        let corpo = format!("{cab}\n{}", linhas_txt.join("\n"));

        let mut dados = Map::new();
        dados.insert("projeto".to_string(), json!(projeto.nome));
        dados.insert("commits".to_string(), json!(g.linhas.len()));
        dados.insert("faixas".to_string(), json!(g.faixas));
        dados.insert("formato".to_string(), json!(formato));

        if formato == "arquivo" {
            let caminho = salvar_svg_grafo(&self.pasta_cofre, &projeto, &g.svg)?;
            dados.insert("caminho".to_string(), json!(caminho));
            return Ok(ok(format!("{corpo}\n\nSVG gravado em {caminho}"), dados));
        }
        if formato == "svg" {
            let linhas_json: Vec<Value> = g
                .linhas
                .iter()
                .map(|r| {
                    let iso = DateTime::<Utc>::from_timestamp(r.tempo, 0)
                        .map(|d| d.to_rfc3339())
                        .unwrap_or_default();
                    json!({
                        "hash": r.hash,
                        "hash_curto": r.hash.chars().take(7).collect::<String>(),
                        "assunto": r.assunto,
                        "autor": r.autor,
                        "data": iso,
                        "refs": r.refs,
                        "faixa": r.faixa,
                        "head": r.eh_head,
                    })
                })
                .collect();
            dados.insert("linhas".to_string(), Value::Array(linhas_json));
            dados.insert("svg".to_string(), json!(g.svg));
            return Ok(ok(format!("{corpo}\n\nSVG:\n{}", g.svg), dados));
        }

        Ok(ok(corpo, dados))
    }

    async fn tool_sync(&self, args: &Map<String, Value>) -> ResultadoGit<Value> {
        let git = self.executor();
        let nome = Self::opt_str(args, "projeto")?;
        let remoto = Self::opt_bool(args, "remoto")? == Some(true);

        let mut avisos = Vec::new();
        let mut ignorados = Vec::new();
        let projetos: Vec<(InfoProjeto, PathBuf)> = match nome {
            Some(ref n) => vec![self.resolver_projeto_historico(&git, n).await?],
            None => {
                let mut lista = Vec::new();
                for p in listar_projetos_cofre(&self.pasta_cofre) {
                    let Some(ref clone) = p.caminho_clone else {
                        ignorados.push(json!({ "projeto": p.nome, "motivo": "sem clone local" }));
                        avisos.push(format!("Projeto {} ignorado: sem clone local.", p.nome));
                        continue;
                    };
                    let cwd = PathBuf::from(clone);
                    if git
                        .executar(&cwd, &["rev-parse", "--git-dir"])
                        .await
                        .is_err()
                    {
                        ignorados.push(json!({ "projeto": p.nome, "motivo": "a pasta do clone não é um repositório git" }));
                        avisos.push(format!(
                            "Projeto {} ignorado: a pasta do clone não é um repositório git.",
                            p.nome
                        ));
                        continue;
                    }
                    lista.push((p, cwd));
                }
                lista
            }
        };

        let mut relatorios = Vec::new();
        let mut todas_criadas = Vec::new();
        for (proj, cwd) in &projetos {
            let rel =
                sincronizar_projeto_local(&git, &self.pasta_cofre, &self.pasta_dados, proj, cwd)
                    .await;
            todas_criadas.extend(rel.criadas.iter().cloned());
            for e in &rel.erros {
                avisos.push(format!("{}: {e}", proj.nome));
            }
            if remoto {
                if let Some(rem) = ler_remoto(&git, cwd).await.and_then(|r| r.referencia) {
                    if let Some(cofre) = self.cofre() {
                        let cfg = match rem.provedor {
                            IdProvedor::Github => self.config.secret_github.as_deref(),
                            IdProvedor::Bitbucket => self.config.secret_bitbucket.as_deref(),
                        };
                        match localizar_secret_provedor(&cofre, rem.provedor, cfg) {
                            Ok(meta) => {
                                let http = ContextoHttp {
                                    cofre: &cofre,
                                    nome_secret: meta.nome,
                                    tipo_secret: meta.tipo,
                                };
                                let prs_res = match rem.provedor {
                                    IdProvedor::Github => {
                                        ClienteGithub::novo(
                                            &http,
                                            &rem,
                                            &self.config.urls_provedores,
                                        )
                                        .listar_prs("todos", None, None, 20)
                                        .await
                                    }
                                    IdProvedor::Bitbucket => {
                                        ClienteBitbucket::novo(
                                            &http,
                                            &rem,
                                            &self.config.urls_provedores,
                                        )
                                        .listar_prs("todos", None, None, 20)
                                        .await
                                    }
                                };
                                match prs_res {
                                    Ok(lista_prs) => {
                                        for pr in lista_prs.itens {
                                            let ev = EventoDev {
                                                tipo: "pr".to_string(),
                                                projeto: proj.nome.clone(),
                                                id: id_pr(rem.provedor, &rem.repo, pr.numero),
                                                titulo: pr.titulo,
                                                data: Utc::now(),
                                                branch: Some(pr.origem),
                                                hash: pr.head_sha,
                                                url: if pr.url.is_empty() {
                                                    None
                                                } else {
                                                    Some(pr.url)
                                                },
                                                autor: if pr.autor.is_empty() {
                                                    None
                                                } else {
                                                    Some(pr.autor)
                                                },
                                                detalhes: None,
                                                estado: Some(pr.estado.estado_nota().to_string()),
                                                ambiente: None,
                                            };
                                            if let Ok((caminho, criada)) = registrar_evento(
                                                &self.pasta_cofre,
                                                &self.pasta_dados,
                                                proj,
                                                &ev,
                                            ) {
                                                if criada {
                                                    todas_criadas.push(caminho);
                                                }
                                            }
                                        }
                                    }
                                    Err(e) => {
                                        avisos.push(format!(
                                            "{} (remoto): {}",
                                            proj.nome,
                                            self.redigir(&e.to_string())
                                        ));
                                    }
                                }
                            }
                            Err(_) => {
                                avisos.push(format!(
                                    "Remoto de {} não lido: sem secret para o {}.",
                                    proj.nome,
                                    rem.provedor.as_str()
                                ));
                            }
                        }
                    } else {
                        avisos.push(format!(
                            "Remoto de {} não lido: cofre de segredos indisponível.",
                            proj.nome
                        ));
                    }
                } else {
                    avisos.push(format!(
                        "Remoto de {} não lido: sem remoto do GitHub ou do Bitbucket.",
                        proj.nome
                    ));
                }
            }
            relatorios.push(rel);
        }

        let baselines: Vec<&str> = relatorios
            .iter()
            .filter(|r| r.linha_de_base)
            .map(|r| r.projeto.as_str())
            .collect();
        let mut partes = vec![
            if projetos.is_empty() {
                "Nenhum projeto com clone para sincronizar.".to_string()
            } else {
                format!(
                    "Sincronizado: {} projeto{}.",
                    projetos.len(),
                    if projetos.len() == 1 { "" } else { "s" }
                )
            },
            format!(
                "{} nota{} criada{}.",
                todas_criadas.len(),
                if todas_criadas.len() == 1 { "" } else { "s" },
                if todas_criadas.len() == 1 { "" } else { "s" }
            ),
        ];
        if !baselines.is_empty() {
            partes.push(format!(
                "Primeira leitura (só a linha de base, sem notas): {}.",
                baselines.join(", ")
            ));
        }
        for c in &todas_criadas {
            partes.push(format!("- {c}"));
        }

        let mut dados = Map::new();
        dados.insert("projetos".to_string(), json!(relatorios));
        dados.insert("criadas".to_string(), json!(todas_criadas));
        dados.insert("atualizadas".to_string(), json!(Vec::<String>::new()));
        dados.insert("total_criadas".to_string(), json!(todas_criadas.len()));
        dados.insert("ignorados".to_string(), Value::Array(ignorados));
        dados.insert("remoto".to_string(), json!(remoto));
        Ok(ok_com_extras(partes.join("\n"), dados, None, &avisos))
    }
}

impl ModuloNativo for ModuloGit {
    fn modulo(&self) -> &str {
        MODULO
    }

    fn tools(&self) -> Vec<ToolCatalogo> {
        self.catalogo.clone()
    }

    fn chamar<'a>(&'a self, tool: &'a str, args: Value) -> Futuro<'a, Value> {
        Box::pin(async move { self.executar_tool(tool, args, None).await })
    }

    fn estado(&self) -> Value {
        json!({
            "pronto": true,
            "tools": self.catalogo.len(),
        })
    }

    fn tools_assumidas(&self) -> bool {
        true
    }
}

/// Fábrica padrão para registrar o módulo `ai-git-tools` no [`ai_ecosystem_core::servico::Servico`].
#[derive(Default)]
pub struct FabricaGit {
    pub config: ConfigModuloGit,
}

impl FabricaModulo for FabricaGit {
    fn modulo(&self) -> &str {
        MODULO
    }

    fn abrir(&self, ctx: &ContextoModulo) -> Resultado<Arc<dyn ModuloNativo>> {
        Ok(ModuloGit::abrir_com_config(ctx, self.config.clone()))
    }
}

// ---------------------------------------------------------------------------
// Helpers de formatação
// ---------------------------------------------------------------------------

fn formatar_entradas_status(rotulo: &str, lista: &[EntradaStatus]) -> Vec<String> {
    if lista.is_empty() {
        return Vec::new();
    }
    let mut linhas = vec![format!("{rotulo} ({}):", lista.len())];
    for e in lista {
        let orig = e
            .origem
            .as_deref()
            .map(|o| format!("{o} -> "))
            .unwrap_or_default();
        linhas.push(format!("  {} {orig}{}", e.status, e.caminho));
    }
    linhas
}

fn linha_commit(c: &InfoCommit) -> String {
    let d10: String = c.data.chars().take(10).collect();
    format!("{} {d10} {}: {}", c.hash_curto, c.autor, c.assunto)
}

fn linha_branch(b: &InfoBranch) -> String {
    let track = match &b.upstream {
        Some(u) => {
            if b.upstream_sumiu {
                format!(" -> {u} (sumiu do remoto)")
            } else {
                format!(" -> {u} (+{}/-{})", b.ahead, b.behind)
            }
        }
        None if b.sumiu_do_remoto == Some(true) => " (sumiu do remoto)".to_string(),
        None => String::new(),
    };
    let h7: String = b.hash.chars().take(7).collect();
    format!(
        "{}{} {h7}{track}",
        if b.atual { "* " } else { "  " },
        b.nome
    )
}

fn linha_pr(pr: &InfoPr) -> String {
    let autor = if pr.autor.is_empty() {
        String::new()
    } else {
        format!(" por {}", pr.autor)
    };
    let url = if pr.url.is_empty() {
        String::new()
    } else {
        format!(" {}", pr.url)
    };
    format!(
        "#{} [{}] {} ({} -> {}){autor}{url}",
        pr.numero,
        pr.estado.as_str(),
        pr.titulo,
        pr.origem,
        pr.destino
    )
}

fn pr_dados(pr: &InfoPr, resumido: bool) -> Map<String, Value> {
    let mut m = Map::new();
    m.insert("numero".to_string(), json!(pr.numero));
    m.insert("titulo".to_string(), json!(pr.titulo));
    m.insert("estado".to_string(), json!(pr.estado.as_str()));
    m.insert("origem".to_string(), json!(pr.origem));
    m.insert("destino".to_string(), json!(pr.destino));
    m.insert("url".to_string(), json!(pr.url));
    m.insert("autor".to_string(), json!(pr.autor));
    m.insert("criado_em".to_string(), json!(pr.criado_em));
    if !resumido {
        if let Some(ref d) = pr.descricao {
            m.insert("descricao".to_string(), json!(d));
        }
        if let Some(ref s) = pr.head_sha {
            m.insert("head_sha".to_string(), json!(s));
        }
    }
    m
}

fn linhas_pipeline(p: &InfoPipeline) -> Vec<String> {
    let branch = if p.branch.is_empty() {
        "(sem branch)"
    } else {
        p.branch.as_str()
    };
    let c7: String = p.commit.chars().take(7).collect();
    let url = if p.url.is_empty() {
        String::new()
    } else {
        format!(" {}", p.url)
    };
    let mut out = vec![format!("{} {branch} {c7}{url}", p.estado.as_str())];
    for s in &p.steps {
        out.push(format!("    {} {}", s.estado.as_str(), s.nome));
    }
    out
}

fn avisos_gitflow(origem: &str, destino: &str) -> Vec<String> {
    let esperado: Option<&[&str]> = if origem.starts_with("feature/")
        || origem.starts_with("bugfix/")
        || origem.starts_with("chore/")
    {
        Some(&["develop"])
    } else if origem == "develop" {
        Some(&["main"])
    } else if origem.starts_with("hotfix/") {
        Some(&["main", "develop"])
    } else {
        None
    };
    let Some(esp) = esperado else {
        return Vec::new();
    };
    if esp.contains(&destino) {
        return Vec::new();
    }
    vec![format!(
        "Pelo gitflow, \"{origem}\" costuma ir para {}, não para \"{destino}\". O PR foi aberto assim mesmo; se o repositório não segue o gitflow (por exemplo, não tem develop), ignore este aviso.",
        esp.join(" ou ")
    )]
}

fn analisar_estrategia_merge(raw: &str) -> ResultadoGit<EstrategiaMerge> {
    let chave = raw.trim().to_lowercase().replace([' ', '-'], "_");
    match chave.as_str() {
        "merge" | "merge_commit" | "mergecommit" => Ok(EstrategiaMerge::Merge),
        "squash" | "squash_merge" => Ok(EstrategiaMerge::Squash),
        "fast_forward" | "fastforward" | "ff" => Ok(EstrategiaMerge::FastForward),
        _ => Err(ErroGit::argumento(format!(
            "estrategia inválida: {raw} (use merge, squash ou fast_forward; merge_commit também vale como merge)."
        ))),
    }
}

fn ler_ativos_release(raiz: &Path, arquivos: &[String]) -> ResultadoGit<Vec<AtivoRelease>> {
    let mut ativos = Vec::new();
    for rel in arquivos {
        if rel.trim().is_empty()
            || Path::new(rel).is_absolute()
            || rel.split(['/', '\\']).any(|s| s == "..")
        {
            return Err(ErroGit::argumento(format!(
                "Arquivo inválido em \"arquivos\": {rel} (use caminho relativo à raiz do repositório, sem \"..\")."
            )));
        }
        let cheio = raiz.join(rel);
        if !esta_dentro(raiz, &cheio) {
            return Err(ErroGit::argumento(format!(
                "O arquivo {rel} fica fora do repositório."
            )));
        }
        let meta = fs::metadata(&cheio).map_err(|_| {
            ErroGit::argumento(format!(
                "O arquivo {rel} não existe no repositório (rode o build antes, se ele é gerado)."
            ))
        })?;
        if meta.len() as usize > MAX_ATIVO_BYTES {
            return Err(ErroGit::argumento(format!(
                "O arquivo {rel} passa de {} MB.",
                MAX_ATIVO_BYTES / (1024 * 1024)
            )));
        }
        let conteudo = fs::read_to_string(&cheio).map_err(|_| {
            ErroGit::argumento(format!(
                "O arquivo {rel} não é de texto UTF-8: só dá para anexar arquivos de texto."
            ))
        })?;
        if conteudo.contains('\0') {
            return Err(ErroGit::argumento(format!(
                "O arquivo {rel} não é de texto: só dá para anexar arquivos de texto."
            )));
        }
        let nome = cheio
            .file_name()
            .and_then(|n| n.to_str())
            .unwrap_or(rel)
            .to_string();
        let ext = cheio
            .extension()
            .and_then(|e| e.to_str())
            .unwrap_or("")
            .to_lowercase();
        let content_type = match ext.as_str() {
            "js" => "application/javascript",
            "json" => "application/json",
            "css" => "text/css",
            "md" => "text/markdown",
            "txt" => "text/plain",
            "html" => "text/html",
            "svg" => "image/svg+xml",
            _ => "application/octet-stream",
        }
        .to_string();
        ativos.push(AtivoRelease {
            nome,
            conteudo,
            content_type,
        });
    }
    Ok(ativos)
}
