//! Módulo nativo `ai-ecosystem-aprendizado` (`ModuloNativo`): as tools `memory_mutate` e
//! `memory_status` sobre a Memória curada, `session_search`, `skill_manage`,
//! `skill_usage_status` e `session_refine` (Revisor em segundo plano), e as funções que os
//! comandos do app usam (estado, configuração, registro, desfazer e desfazer por rodada).
//! AIE-251: o Curador (Fase 1 automática e Fase 2 sob demanda, tool `skill_curate`) e as ações
//! de ciclo de vida das Skills aprendidas para a aba Skills & Curador.

use std::path::{Path, PathBuf};
use std::sync::Arc;

use ai_ecosystem_core::catalogo::ToolCatalogo;
use ai_ecosystem_core::contrato::resultado_texto;
use ai_ecosystem_core::mcp::Futuro;
use ai_ecosystem_core::nativos::{ContextoChamadaNativa, ContextoModulo, ModuloNativo};
use ai_ecosystem_core::notificacoes::AlcaNotificacoes;
use serde::Deserialize;
use serde_json::{json, Value};

use crate::config::{
    carregar_config, pasta_aprendizado, pasta_registro, salvar_config, ConfigAprendizado,
};
use crate::curador::{Curador, DependenciasCurador};
use crate::erros::Resultado;
use crate::escopo::{alvo_global, alvo_projeto, alvo_usuario, AlvoMemoria, Escopo};
use crate::memoria::{estado, EstadoEscopo, Memoria, Operacao, ResultadoMutacao, MENSAGEM_REPLACE};
use crate::migracao::{self, PreviaMigracao};
use crate::recall::extracao::FontesRecall;
use crate::recall::{EstadoRecall, Recall, RelatorioIndexacao};
use crate::registro::{EntradaMutacao, RegistroMutacoes, ResultadoDesfazer};
use crate::revisor::executor::{ExecutorCli, ExecutorReal};
use crate::revisor::{DependenciasRevisor, Revisor};
use crate::skills::espelho::SituacaoEspelho;
use crate::skills::telemetria::Telemetria;
use crate::skills::{EscopoSkill, PedidoSkill, Skills, StatusSkill, TIPO_ALVO_SKILL};
use crate::ssot::{self, RelatorioSsot, SituacaoSsot};
use crate::MODULO;

const TOOLS_JSON: &str = include_str!("tools.json");

/// Tool que altera a Memória curada.
pub const TOOL_MEMORY_MUTATE: &str = "memory_mutate";
/// Tool que mostra a situação da Memória curada.
pub const TOOL_MEMORY_STATUS: &str = "memory_status";
/// Tool do Recall episódico.
pub const TOOL_SESSION_SEARCH: &str = "session_search";
/// Tool que cria e altera Skills aprendidas.
pub const TOOL_SKILL_MANAGE: &str = "skill_manage";
/// Tool que mostra as Skills aprendidas, a telemetria e os espelhos.
pub const TOOL_SKILL_USAGE_STATUS: &str = "skill_usage_status";
/// Tool `/refine`: põe uma sessão na fila do Revisor em segundo plano.
pub const TOOL_SESSION_REFINE: &str = "session_refine";
/// Tool `/curate`: prévia (dry-run) da consolidação da Fase 2 do Curador.
pub const TOOL_SKILL_CURATE: &str = "skill_curate";

const EXEMPLO_MUTATE: &str = r#"{"scope": "project", "repo": "C:/Repos/app", "action": "add", "content": "Testes rodam com cargo test -p app."}"#;

#[derive(Deserialize)]
struct ToolExportada {
    id: String,
    modulo: String,
    titulo: Option<String>,
    resumo: String,
    descricao: String,
    categoria: String,
    efeito: String,
    exposicao: String,
    kind: String,
    schema: Option<Value>,
}

/// Catálogo das tools do módulo (`tools.json`).
pub fn catalogo() -> Vec<ToolCatalogo> {
    let exportadas: Vec<ToolExportada> =
        serde_json::from_str(TOOLS_JSON).expect("tools.json embutido deve ser um JSON válido");
    exportadas
        .into_iter()
        .map(|item| ToolCatalogo {
            id: item.id,
            modulo: item.modulo,
            titulo: item.titulo,
            resumo: item.resumo,
            descricao: item.descricao,
            categoria: item.categoria,
            efeito: item.efeito,
            exposicao: item.exposicao,
            kind: item.kind,
            schema: item.schema,
            substituta: None,
        })
        .collect()
}

/// Como abrir o módulo.
#[derive(Clone, Default)]
pub struct OpcoesAbertura {
    /// Pasta pessoal com as pastas dos agentes (`.claude`, `.gemini`, `.cursor`, `.codex`,
    /// `.agents`). `None`: o Recall episódico fica sem fonte (testes de outras partes).
    pub pasta_pessoal: Option<PathBuf>,
    /// Liga a varredura incremental do Recall e a thread do Revisor em segundo plano (produção).
    pub segundo_plano: bool,
    /// Sino do app, para os avisos do Revisor em segundo plano. `None`: sem avisos (testes).
    pub notificacoes: Option<Arc<AlcaNotificacoes>>,
    /// Executor das CLIs do Revisor. `None`: o executor real (`claude -p` / `agy -p`); os testes
    /// injetam um falso e nunca acionam binários reais.
    pub executor: Option<Arc<dyn ExecutorCli>>,
}

impl std::fmt::Debug for OpcoesAbertura {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("OpcoesAbertura")
            .field("pasta_pessoal", &self.pasta_pessoal)
            .field("segundo_plano", &self.segundo_plano)
            .field("notificacoes", &self.notificacoes.is_some())
            .field("executor", &self.executor.is_some())
            .finish()
    }
}

/// Módulo nativo Aprendizado. Clonar é barato (contexto e `Arc` da memória e do Recall).
#[derive(Clone)]
pub struct ModuloAprendizado {
    ctx: ContextoModulo,
    memoria: Arc<Memoria>,
    recall: Arc<Recall>,
    skills: Arc<Skills>,
    revisor: Arc<Revisor>,
    curador: Arc<Curador>,
    pasta_pessoal: Option<PathBuf>,
}

fn texto(args: &Value, nome: &str) -> Option<String> {
    args.get(nome)
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_string)
}

fn erro(msg: impl std::fmt::Display) -> Value {
    resultado_texto(format!("Error: {msg}"), true)
}

fn json_texto(valor: &impl serde::Serialize, e_erro: bool) -> Value {
    let texto = serde_json::to_string_pretty(valor).unwrap_or_else(|_| "{}".to_string());
    resultado_texto(texto, e_erro)
}

impl ModuloAprendizado {
    /// Abre o módulo com o contexto do núcleo, sem pasta pessoal (o Recall fica sem fonte). O
    /// registro fica em `<pasta_dados>\aprendizado\registro`.
    pub fn abrir(ctx: &ContextoModulo) -> Arc<ModuloAprendizado> {
        Self::abrir_com(ctx, OpcoesAbertura::default())
    }

    /// Abre o módulo com as opções (pasta pessoal dos agentes e varredura em segundo plano).
    pub fn abrir_com(ctx: &ContextoModulo, opcoes: OpcoesAbertura) -> Arc<ModuloAprendizado> {
        let registro = Arc::new(RegistroMutacoes::abrir(pasta_registro(&ctx.pasta_dados)));
        let fontes = match &opcoes.pasta_pessoal {
            Some(p) => FontesRecall::da_pasta_pessoal(p.clone()),
            None => FontesRecall::vazias(),
        };
        let recall = Recall::novo(
            &pasta_aprendizado(&ctx.pasta_dados),
            fontes,
            ctx.pasta_cofre.clone(),
            ctx.servicos.clone(),
        );
        let skills = Skills::novo(
            ctx.pasta_cofre.clone(),
            opcoes.pasta_pessoal.clone(),
            Arc::clone(&registro),
            ctx.servicos.clone(),
        );
        // Uso observado nos transcripts alimenta a telemetria das Skills aprendidas globais.
        let fraco = Arc::downgrade(&skills);
        recall.ao_varrer(Box::new(move |usos| {
            if let Some(skills) = fraco.upgrade() {
                skills.aplicar_uso_observado(&EscopoSkill::Global, usos);
            }
        }));
        if opcoes.segundo_plano && opcoes.pasta_pessoal.is_some() {
            recall.iniciar_segundo_plano(crate::recall::ATRASO_INICIAL, crate::recall::INTERVALO);
            // Espelhos globais conferidos uma vez ao abrir (fonte no cofre -> pastas dos agentes).
            let fraco = Arc::downgrade(&skills);
            let _ = std::thread::Builder::new()
                .name("aprendizado-skills".to_string())
                .spawn(move || {
                    if let Some(skills) = fraco.upgrade() {
                        let _ = skills.sincronizar(&EscopoSkill::Global);
                    }
                });
        }
        let memoria = Arc::new(Memoria::nova(Arc::clone(&registro)));
        let executor: Arc<dyn ExecutorCli> = match opcoes.executor {
            Some(e) => e,
            None => Arc::new(ExecutorReal::novo(ctx.servicos.clone())),
        };
        let curador = Curador::novo(DependenciasCurador {
            pasta_dados: ctx.pasta_dados.clone(),
            skills: Arc::clone(&skills),
            registro,
            servicos: ctx.servicos.clone(),
            executor: Arc::clone(&executor),
            notificacoes: opcoes.notificacoes.clone(),
        });
        let revisor = Revisor::novo(DependenciasRevisor {
            pasta_dados: ctx.pasta_dados.clone(),
            cofre: ctx.pasta_cofre.clone(),
            memoria: Arc::clone(&memoria),
            skills: Arc::clone(&skills),
            recall: Arc::clone(&recall),
            servicos: ctx.servicos.clone(),
            executor,
            notificacoes: opcoes.notificacoes,
            aprovacoes: ctx.aprovacoes.clone(),
        });
        if opcoes.segundo_plano && opcoes.pasta_pessoal.is_some() {
            revisor.iniciar_segundo_plano();
            curador.iniciar_segundo_plano();
        }
        Arc::new(ModuloAprendizado {
            ctx: ctx.clone(),
            memoria,
            recall,
            skills,
            revisor,
            curador,
            pasta_pessoal: opcoes.pasta_pessoal,
        })
    }

    /// Pasta pessoal dos agentes, quando o módulo foi aberto com ela.
    pub fn pasta_pessoal(&self) -> Option<&Path> {
        self.pasta_pessoal.as_deref()
    }

    /// Índice do Recall episódico.
    pub fn recall(&self) -> Arc<Recall> {
        Arc::clone(&self.recall)
    }

    /// Varredura incremental do Recall episódico agora (espera outra em andamento).
    pub fn indexar_sessoes(&self) -> Result<RelatorioIndexacao, String> {
        self.recall.indexar()
    }

    /// Situação do índice do Recall episódico.
    pub fn estado_recall(&self) -> EstadoRecall {
        self.recall.estado()
    }

    /// Pasta do cofre em uso.
    pub fn pasta_cofre(&self) -> &Path {
        &self.ctx.pasta_cofre
    }

    /// Configuração atual (orçamentos), lida do disco a cada chamada.
    pub fn config(&self) -> ConfigAprendizado {
        carregar_config(&self.ctx.pasta_dados)
    }

    /// Grava a configuração (orçamentos).
    pub fn salvar_config(&self, config: &ConfigAprendizado) -> Resultado<()> {
        salvar_config(&self.ctx.pasta_dados, config)
    }

    /// Registro de mutações do módulo.
    pub fn registro(&self) -> Arc<RegistroMutacoes> {
        Arc::clone(self.memoria.registro())
    }

    /// Serviço da Memória curada.
    pub fn memoria(&self) -> Arc<Memoria> {
        Arc::clone(&self.memoria)
    }

    /// Entradas do Registro de mutações, da mais nova para a mais antiga.
    pub fn historico(&self) -> Resultado<Vec<EntradaMutacao>> {
        let mut lista = self.memoria.registro().listar()?;
        lista.reverse();
        Ok(lista)
    }

    /// Desfaz uma entrada do Registro de mutações (rollback cirúrgico em 1 clique). Mutações de
    /// skill ressincronizam os espelhos da skill.
    pub fn desfazer(&self, id: &str, origem: &str) -> Resultado<ResultadoDesfazer> {
        if let Some(entrada) = self.memoria.registro().obter(id)? {
            if entrada.tipo_alvo == TIPO_ALVO_SKILL
                || entrada.tipo_alvo == crate::skills::pacote::TIPO_ALVO_PACOTE
                || entrada.tipo_alvo == crate::skills::pacote::TIPO_ALVO_TELEMETRIA
            {
                return self.skills.desfazer(&entrada, origem);
            }
        }
        self.memoria.desfazer(&self.ctx.pasta_cofre, id, origem)
    }

    /// Serviço das Skills aprendidas.
    pub fn skills(&self) -> Arc<Skills> {
        Arc::clone(&self.skills)
    }

    /// AIE-250: memórias de Projeto e de Repositório que já existem no cofre.
    pub fn memorias_de_projetos(&self) -> Vec<crate::interface::MemoriaProjeto> {
        crate::interface::memorias_de_projetos(
            &self.ctx.pasta_cofre,
            self.config().orcamentos.projeto,
        )
    }

    /// AIE-250: estado (com as entradas) de um arquivo da Memória curada pelo caminho relativo.
    pub fn estado_de_relativo(&self, relativo: &str) -> Resultado<EstadoEscopo> {
        let alvo = crate::interface::alvo_de_relativo(&self.ctx.pasta_cofre, relativo)?;
        let orcamento = self.config().orcamentos.de(alvo.escopo);
        estado(&alvo, orcamento, true)
    }

    /// AIE-250: edição da Memória curada pela interface (origem `usuario`), com as mesmas
    /// regras da tool `memory_mutate` (orçamento, varredura e Registro de mutações).
    pub fn mutar_pela_interface(
        &self,
        relativo: &str,
        operacoes: &[Value],
    ) -> Resultado<ResultadoMutacao> {
        let alvo = crate::interface::alvo_de_relativo(&self.ctx.pasta_cofre, relativo)?;
        let mut ops = Vec::with_capacity(operacoes.len());
        for (i, v) in operacoes.iter().enumerate() {
            ops.push(Operacao::de_json(v).map_err(|m| {
                crate::erros::ErroAprendizado::Invalido(format!("operação {}: {m}", i + 1))
            })?);
        }
        let acao = match ops.as_slice() {
            [Operacao::Adicionar { .. }] => "add",
            [Operacao::Corrigir { .. }] => "patch",
            [Operacao::Remover { .. }] => "remove",
            _ => "operations",
        };
        let orcamento = self.config().orcamentos.de(alvo.escopo);
        let redator = self.ctx.servicos.redator();
        self.memoria
            .mutar(&alvo, orcamento, &ops, "usuario", acao, redator.as_ref())
    }

    /// AIE-250: antes e depois de uma entrada do Registro de mutações.
    pub fn detalhe_mutacao(&self, id: &str) -> Resultado<crate::interface::DetalheMutacao> {
        crate::interface::detalhe_mutacao(self.memoria.registro(), id)
    }

    /// Revisor em segundo plano (AIE-249).
    pub fn revisor(&self) -> Arc<Revisor> {
        Arc::clone(&self.revisor)
    }

    /// Curador das Skills aprendidas (AIE-251).
    pub fn curador(&self) -> Arc<Curador> {
        Arc::clone(&self.curador)
    }

    fn escopo_skill(repo: Option<&Path>) -> Result<EscopoSkill, String> {
        match repo {
            Some(r) => EscopoSkill::de_args(Some("repo"), Some(&r.display().to_string())),
            None => Ok(EscopoSkill::Global),
        }
    }

    /// AIE-251: skills manuais (sem a marca do app) que podem ser adotadas, globais e do
    /// Repositório dado.
    pub fn skills_manuais(&self, repo: Option<&Path>) -> Result<Vec<StatusSkill>, String> {
        let mut lista = self.skills.listar_manuais(&EscopoSkill::Global);
        if repo.is_some() {
            lista.extend(self.skills.listar_manuais(&Self::escopo_skill(repo)?));
        }
        Ok(lista)
    }

    /// AIE-251: adota uma skill manual (ou `learn`) para a curadoria.
    pub fn adotar_skill(
        &self,
        nome: &str,
        repo: Option<&Path>,
        origem: &str,
    ) -> Result<Value, String> {
        self.skills.adotar(origem, &Self::escopo_skill(repo)?, nome)
    }

    /// AIE-251: arquiva uma Skill aprendida em `.archive/` (recuperável).
    pub fn arquivar_skill(
        &self,
        nome: &str,
        repo: Option<&Path>,
        origem: &str,
    ) -> Result<Value, String> {
        self.skills
            .arquivar_skill(origem, &Self::escopo_skill(repo)?, nome, None)
    }

    /// AIE-251: restaura uma skill do arquivo morto (`pasta` = nome da pasta em `.archive/`).
    pub fn restaurar_skill(
        &self,
        pasta: &str,
        repo: Option<&Path>,
        origem: &str,
    ) -> Result<Value, String> {
        self.skills
            .restaurar(origem, &Self::escopo_skill(repo)?, pasta)
    }

    /// A tool `skill_curate` (`/curate`): prévia da consolidação numa thread própria; aplicar é
    /// só pelo app.
    fn skill_curate(&self, args: &Value) -> Value {
        if crate::revisor::subprocesso_do_revisor() {
            return erro("o Curador não roda dentro de um subprocesso do Revisor");
        }
        let repo = texto(args, "repo");
        if let Some(r) = &repo {
            if !Path::new(r).is_absolute() {
                return erro("`repo` precisa ser um caminho absoluto");
            }
        }
        match self.curador.previa_em_segundo_plano(repo.clone()) {
            Ok(()) => json_texto(
                &json!({
                    "queued": true,
                    "dry_run": true,
                    "scope": if repo.is_some() { "repo" } else { "global" },
                    "message": "Prévia da consolidação na fila do Curador; o resultado chega pelo sino do app e a aplicação é feita pelo usuário em Aprendizado > Skills & Curador.",
                }),
                false,
            ),
            Err(e) => erro(e),
        }
    }

    /// CLIs instaladas e nomes dos tokens do Claude Code para a fila de contas (sem valores).
    pub fn contas_disponiveis(&self) -> crate::revisor::executor::ContasDisponiveis {
        crate::revisor::executor::contas_disponiveis(&self.ctx.servicos)
    }

    /// Desfaz uma rodada inteira do Registro de mutações (todas as entradas com o mesmo `rodada`,
    /// da mais nova para a mais antiga), pulando as já desfeitas. Para no primeiro erro e devolve
    /// o que foi desfeito até ali junto com o erro.
    pub fn desfazer_rodada(
        &self,
        rodada: &str,
        origem: &str,
    ) -> Result<Vec<ResultadoDesfazer>, String> {
        let entradas = self
            .memoria
            .registro()
            .pendentes_da_rodada(rodada)
            .map_err(|e| e.to_string())?;
        if entradas.is_empty() {
            return Err(format!(
                "a rodada {rodada} não tem mutações para desfazer (ou já foi desfeita)"
            ));
        }
        let mut feitos = Vec::new();
        for entrada in entradas {
            match self.desfazer(&entrada.id, origem) {
                Ok(r) => feitos.push(r),
                Err(e) => {
                    return Err(format!(
                        "{} de {} mutação(ões) desfeita(s); parou em {}: {e}",
                        feitos.len(),
                        feitos.len() + 1,
                        entrada.id
                    ))
                }
            }
        }
        Ok(feitos)
    }

    /// A tool `session_refine`: põe a sessão na fila do Revisor e acorda a thread (ou roda um
    /// ciclo numa thread própria quando o segundo plano está desligado). Não espera a CLI.
    fn session_refine(&self, agente: &str, args: &Value) -> Value {
        if crate::revisor::subprocesso_do_revisor() {
            return erro("o Revisor em segundo plano não revisa a própria sessão");
        }
        let agente_arg = texto(args, "agent");
        let agente_alvo = agente_arg
            .as_deref()
            .or_else(|| (!agente.trim().is_empty()).then_some(agente));
        let sessao = texto(args, "session_id");
        match self
            .revisor
            .enfileirar_manual(agente_alvo, sessao.as_deref())
        {
            Ok(alvo) => {
                if self.revisor.estado().segundo_plano {
                    self.revisor.acordar();
                } else {
                    let revisor = Arc::clone(&self.revisor);
                    let _ = std::thread::Builder::new()
                        .name("aprendizado-revisor-manual".to_string())
                        .spawn(move || {
                            revisor.ciclo(chrono::Utc::now());
                        });
                }
                json_texto(
                    &json!({
                        "queued": true,
                        "agent": alvo.agente,
                        "session": alvo.sessao,
                        "message": "Sessão na fila do Revisor em segundo plano; o resultado chega pelo sino do app.",
                    }),
                    false,
                )
            }
            Err(e) => erro(e),
        }
    }

    /// Skills aprendidas globais e, com `repo`, as do Repositório, com a telemetria atualizada
    /// pelo uso observado nos transcripts.
    pub fn estado_skills(
        &self,
        repo: Option<&Path>,
        com_arquivadas: bool,
    ) -> Result<Vec<StatusSkill>, String> {
        let mut escopos = vec![EscopoSkill::Global];
        if let Some(repo) = repo {
            escopos.push(EscopoSkill::de_args(
                Some("repo"),
                Some(&repo.display().to_string()),
            )?);
        }
        let usos = self.recall.usos_de_skills();
        let mut lista = Vec::new();
        for escopo in &escopos {
            self.skills.aplicar_uso_observado(escopo, &usos);
            lista.extend(self.skills.listar(escopo, com_arquivadas));
        }
        Ok(lista)
    }

    /// Ressincroniza os espelhos das Skills aprendidas globais (e de um Repositório, se dado).
    pub fn sincronizar_skills(&self, repo: Option<&Path>) -> Result<Vec<SituacaoEspelho>, String> {
        let mut saida = self.skills.sincronizar(&EscopoSkill::Global);
        if let Some(repo) = repo {
            let escopo = EscopoSkill::de_args(Some("repo"), Some(&repo.display().to_string()))?;
            saida.extend(self.skills.sincronizar(&escopo));
        }
        Ok(saida)
    }

    /// Fixa (`pinned`) ou trava (`locked`) uma Skill aprendida.
    pub fn marcar_skill(
        &self,
        nome: &str,
        repo: Option<&Path>,
        fixada: Option<bool>,
        travada: Option<bool>,
    ) -> Result<Telemetria, String> {
        let escopo = match repo {
            Some(r) => EscopoSkill::de_args(Some("repo"), Some(&r.display().to_string()))?,
            None => EscopoSkill::Global,
        };
        self.skills
            .definir_marcacoes(&escopo, nome, fixada, travada)
    }

    fn skill_manage(&self, agente: &str, sessao: &str, args: &Value) -> Value {
        let escopo = match EscopoSkill::de_args(
            texto(args, "scope").as_deref(),
            texto(args, "repo").as_deref(),
        ) {
            Ok(e) => e,
            Err(e) => return erro(e),
        };
        let Some(acao) = texto(args, "action").map(|a| a.to_lowercase()) else {
            return erro(
                "falta `action` (read, create, patch, write_file, remove_file ou archive)",
            );
        };
        let Some(nome) = texto(args, "name") else {
            return erro("falta `name` (nome da skill, ex.: publicar-release)");
        };
        let chave_sessao = format!("{agente}|{sessao}");
        let origem = if agente.trim().is_empty() {
            "IA".to_string()
        } else {
            agente.trim().to_string()
        };
        let resultado = if acao == "read" {
            self.skills.ler(
                &chave_sessao,
                &escopo,
                &nome,
                texto(args, "path").as_deref(),
            )
        } else {
            let pedido = PedidoSkill {
                acao,
                nome,
                descricao: args
                    .get("description")
                    .and_then(Value::as_str)
                    .map(str::to_string),
                conteudo: args
                    .get("content")
                    .and_then(Value::as_str)
                    .map(str::to_string),
                arquivo: texto(args, "path"),
                texto_antigo: args
                    .get("old_text")
                    .and_then(Value::as_str)
                    .map(str::to_string),
                texto_novo: args
                    .get("new_text")
                    .and_then(Value::as_str)
                    .map(str::to_string),
                rodada: None,
                proveniencia: texto(args, "provenance"),
            };
            self.skills.mutar(&origem, &chave_sessao, &escopo, &pedido)
        };
        match resultado {
            Ok(valor) => json_texto(&valor, false),
            Err(e) => erro(e),
        }
    }

    fn skill_usage_status(&self, args: &Value) -> Value {
        let repo = texto(args, "repo").map(PathBuf::from);
        if let Some(r) = &repo {
            if !r.is_absolute() {
                return erro("`repo` precisa ser um caminho absoluto");
            }
        }
        let com_arquivadas = args
            .get("include_archived")
            .and_then(Value::as_bool)
            .unwrap_or(false);
        let com_manuais = args
            .get("include_manual")
            .and_then(Value::as_bool)
            .unwrap_or(false);
        match self.estado_skills(repo.as_deref(), com_arquivadas) {
            Ok(mut lista) => {
                if com_manuais {
                    lista.extend(self.skills_manuais(repo.as_deref()).unwrap_or_default());
                }
                if let Some(nome) = texto(args, "name") {
                    lista.retain(|s| s.name == nome);
                }
                json_texto(&json!({ "skills": lista }), false)
            }
            Err(e) => erro(e),
        }
    }

    /// Prévia da migração do perfil Sobre mim para `USER.md` (só leitura).
    pub fn previa_migracao(&self, pasta_perfil: &str) -> Resultado<PreviaMigracao> {
        let redator = self.ctx.servicos.redator();
        migracao::previa(
            &self.ctx.pasta_cofre,
            &self.ctx.pasta_dados,
            pasta_perfil,
            redator.as_ref(),
        )
    }

    /// Aplica a migração do perfil (entradas escolhidas ou as selecionadas pela prévia).
    pub fn aplicar_migracao(
        &self,
        pasta_perfil: &str,
        selecao: Option<Vec<String>>,
    ) -> Resultado<ResultadoMutacao> {
        let redator = self.ctx.servicos.redator();
        migracao::aplicar(
            &self.memoria,
            &self.ctx.pasta_cofre,
            &self.ctx.pasta_dados,
            pasta_perfil,
            selecao,
            redator.as_ref(),
        )
    }

    /// Situação da Fonte Única da Verdade no Claude Code e no Codex.
    pub fn situacao_ssot(&self, pasta_pessoal: &Path) -> SituacaoSsot {
        ssot::situacao(pasta_pessoal)
    }

    /// Liga ou desliga a Fonte Única da Verdade (ação explícita, com backup prévio).
    pub fn definir_ssot(&self, pasta_pessoal: &Path, ligar: bool) -> Resultado<RelatorioSsot> {
        ssot::definir(pasta_pessoal, &self.ctx.pasta_dados, ligar)
    }

    /// Resolve o arquivo de um escopo.
    pub fn alvo(
        &self,
        escopo: Escopo,
        projeto: Option<&str>,
        repo: Option<&Path>,
    ) -> Resultado<AlvoMemoria> {
        let cofre = &self.ctx.pasta_cofre;
        match escopo {
            Escopo::Usuario => Ok(alvo_usuario(cofre)),
            Escopo::Global => Ok(alvo_global(cofre)),
            Escopo::Projeto => alvo_projeto(cofre, projeto, repo),
        }
    }

    /// Estado dos escopos (o de Projeto só com `projeto` ou `repo`).
    pub fn estado_memoria(
        &self,
        projeto: Option<&str>,
        repo: Option<&Path>,
        com_entradas: bool,
    ) -> Resultado<Vec<EstadoEscopo>> {
        let orcamentos = self.config().orcamentos;
        let mut saida = Vec::new();
        for escopo in Escopo::TODOS {
            if escopo == Escopo::Projeto && projeto.is_none() && repo.is_none() {
                continue;
            }
            let alvo = self.alvo(escopo, projeto, repo)?;
            saida.push(estado(&alvo, orcamentos.de(escopo), com_entradas)?);
        }
        Ok(saida)
    }

    fn alvo_dos_args(&self, escopo: Escopo, args: &Value) -> Resultado<AlvoMemoria> {
        let projeto = texto(args, "project").or_else(|| texto(args, "projeto"));
        let repo = texto(args, "repo")
            .or_else(|| texto(args, "cwd"))
            .map(PathBuf::from);
        self.alvo(escopo, projeto.as_deref(), repo.as_deref())
    }

    fn memory_mutate(&self, agente: &str, args: &Value) -> Value {
        let Some(escopo) = texto(args, "scope").as_deref().and_then(Escopo::de_texto) else {
            return erro(format!(
                "`scope` precisa ser user, memory ou project. Exemplo: {EXEMPLO_MUTATE}"
            ));
        };
        let Some(acao) = texto(args, "action").map(|a| a.to_lowercase()) else {
            return erro(format!(
                "falta `action` (add, patch, remove ou operations). Exemplo: {EXEMPLO_MUTATE}"
            ));
        };
        let operacoes: Vec<Operacao> = match acao.as_str() {
            "replace" => return erro(MENSAGEM_REPLACE),
            "operations" => {
                let Some(lista) = args.get("operations").and_then(Value::as_array) else {
                    return erro("`operations` precisa ser uma lista de {action, content, old_text, new_text}");
                };
                let mut ops = Vec::new();
                for (i, item) in lista.iter().enumerate() {
                    match Operacao::de_json(item) {
                        Ok(op) => ops.push(op),
                        Err(msg) => return erro(format!("operação {}: {msg}", i + 1)),
                    }
                }
                ops
            }
            _ => match Operacao::de_json(args) {
                Ok(op) => vec![op],
                Err(msg) => return erro(msg),
            },
        };
        let alvo = match self.alvo_dos_args(escopo, args) {
            Ok(alvo) => alvo,
            Err(e) => return erro(e),
        };
        let orcamento = self.config().orcamentos.de(escopo);
        let redator = self.ctx.servicos.redator();
        let origem = if agente.trim().is_empty() {
            "IA".to_string()
        } else {
            agente.trim().to_string()
        };
        match self.memoria.mutar(
            &alvo,
            orcamento,
            &operacoes,
            &origem,
            &acao,
            redator.as_ref(),
        ) {
            Ok(resultado @ ResultadoMutacao::Estouro { .. }) => {
                let mut valor = serde_json::to_value(&resultado).unwrap_or_default();
                if let Some(obj) = valor.as_object_mut() {
                    obj.insert(
                        "erro".to_string(),
                        json!("Orçamento estourado: nada foi gravado. Compacte num único `operations` (patch/remove das entradas antigas + o add novo) até caber."),
                    );
                }
                json_texto(&valor, true)
            }
            Ok(resultado) => json_texto(&resultado, false),
            Err(e) => erro(e),
        }
    }

    fn memory_status(&self, args: &Value) -> Value {
        let com_entradas = args
            .get("entries")
            .and_then(Value::as_bool)
            .unwrap_or(false);
        let orcamentos = self.config().orcamentos;
        let escopos: Vec<Escopo> = match texto(args, "scope") {
            Some(t) => match Escopo::de_texto(&t) {
                Some(e) => vec![e],
                None => return erro("`scope` precisa ser user, memory ou project"),
            },
            None => {
                let tem_projeto = ["project", "projeto", "repo", "cwd"]
                    .iter()
                    .any(|n| texto(args, n).is_some());
                Escopo::TODOS
                    .into_iter()
                    .filter(|e| *e != Escopo::Projeto || tem_projeto)
                    .collect()
            }
        };
        let mut lista = Vec::new();
        for escopo in escopos {
            let alvo = match self.alvo_dos_args(escopo, args) {
                Ok(alvo) => alvo,
                Err(e) => return erro(e),
            };
            match estado(&alvo, orcamentos.de(escopo), com_entradas) {
                Ok(e) => lista.push(e),
                Err(e) => return erro(e),
            }
        }
        json_texto(&json!({ "escopos": lista }), false)
    }

    async fn executar(&self, agente: &str, sessao: &str, tool: &str, args: Value) -> Value {
        let modulo = self.clone();
        let agente = agente.to_string();
        let sessao = sessao.to_string();
        let tool = tool.to_string();
        tokio::task::spawn_blocking(move || match tool.as_str() {
            TOOL_MEMORY_MUTATE => modulo.memory_mutate(&agente, &args),
            TOOL_MEMORY_STATUS => modulo.memory_status(&args),
            TOOL_SESSION_SEARCH => match modulo.recall.buscar(&args) {
                Ok(valor) => json_texto(&valor, false),
                Err(e) => erro(e),
            },
            TOOL_SKILL_MANAGE => modulo.skill_manage(&agente, &sessao, &args),
            TOOL_SKILL_USAGE_STATUS => modulo.skill_usage_status(&args),
            TOOL_SESSION_REFINE => modulo.session_refine(&agente, &args),
            TOOL_SKILL_CURATE => modulo.skill_curate(&args),
            outra => erro(format!("tool desconhecida no módulo Aprendizado: {outra}")),
        })
        .await
        .unwrap_or_else(|e| erro(format!("falha interna no módulo Aprendizado: {e}")))
    }
}

impl ModuloNativo for ModuloAprendizado {
    fn modulo(&self) -> &str {
        MODULO
    }

    fn tools(&self) -> Vec<ToolCatalogo> {
        catalogo()
    }

    fn chamar<'a>(&'a self, tool: &'a str, args: Value) -> Futuro<'a, Value> {
        Box::pin(async move { self.executar("", "", tool, args).await })
    }

    fn chamar_com_contexto<'a>(
        &'a self,
        ctx: &'a ContextoChamadaNativa,
        tool: &'a str,
        args: Value,
    ) -> Futuro<'a, Value> {
        Box::pin(async move { self.executar(&ctx.agente, &ctx.sessao, tool, args).await })
    }

    fn estado(&self) -> Value {
        json!({
            "tools": catalogo().len(),
            "orcamentos": self.config().orcamentos,
            "mutacoes": self.registro().listar().map(|l| l.len()).unwrap_or(0),
            "recall": self.recall.estado(),
            "skills_globais": self.skills.listar(&EscopoSkill::Global, false).len(),
            "revisor": {
                "ligado": self.config().revisor.ligado,
                "pendentes": self.revisor.pendentes().len(),
            },
            "curador": {
                "automatico": self.config().curador.automatico,
                "ultima_fase1_em": self.curador.ler_estado().ultima_fase1_em,
            },
        })
    }
}
