//! Serviço principal do Kanban: leitura de quadros e tickets, chaves sem estado, criação e atualização.

use std::collections::HashSet;
use std::fmt;
use std::sync::{Arc, OnceLock};

use ai_ecosystem_core::compartilhado::ExecutorTools;
use ai_ecosystem_core::erros::ErroNucleo;
use regex::Regex;
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};
use unicode_normalization::UnicodeNormalization;

use crate::chaves::{derivar_chave_do_quadro, normalizar_chave, ErroConflitoDeChave};
use crate::cofre::CofreNotas;
use crate::configuracao::ConfiguracaoKanban;
use crate::jira::{
    aplicar_issue, buscar_duplicado, buscar_issue, campos_personalizados_do_cofre,
    carregar_instancias_jira, carregar_prefixos_jira, montar_nome_nota_jira,
    registrar_atividade_importacao_jira, resolver_instancia_jira, TicketJiraImportado,
};
use crate::quadro::{adicionar_card, analisar_quadro, mover_card, serializar_quadro, Posicao};
use crate::skills::{
    aplicar_mudancas_de_skills, resolver_skills_do_ticket, rotulo_do_harness, FonteDeSkills,
    TicketSkillStatus,
};
use crate::ticket::{
    analisar_ticket, eh_conteudo_de_log, registrar_atividade, serializar_ticket, Agora,
};
use crate::tipos::{Atividade, Card, DatasTicket, Quadro, Ticket, VinculoNota};

/// Erros devolvidos pelas operações do serviço Kanban.
#[derive(Debug, thiserror::Error)]
pub enum ErroKanban {
    #[error("{0}")]
    Mensagem(String),
    #[error(transparent)]
    ConflitoDeChave(#[from] ErroConflitoDeChave),
    #[error(transparent)]
    Nucleo(ErroNucleo),
}

impl From<ErroNucleo> for ErroKanban {
    fn from(erro: ErroNucleo) -> Self {
        match erro {
            ErroNucleo::Modulo(msg) => Self::Mensagem(msg),
            outro => Self::Nucleo(outro),
        }
    }
}

/// Resultado padrão das operações do serviço Kanban.
pub type ResultadoKanban<T> = Result<T, ErroKanban>;

/// Resumo de um quadro listado em `listar_quadros` (`BoardSummary`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ResumoQuadro {
    pub file_path: String,
    pub title: String,
    pub columns_count: usize,
    pub cards_count: usize,
    pub columns: Vec<String>,
    pub archived_count: usize,
}

/// Opções opcionais aceitas ao criar um ticket (`createTicket`).
#[derive(Debug, Clone, Default, PartialEq)]
pub struct OpcoesNovoTicket {
    pub description: Option<String>,
    pub labels: Option<Vec<String>>,
    pub due: Option<String>,
    pub members: Option<Vec<String>>,
    pub assignee: Option<String>,
    pub custom_fields: Option<Map<String, Value>>,
    pub kanban: Option<String>,
    /// Contexto e Regras do ticket (AIE-56).
    pub context_rules: Option<String>,
}

/// Alterações parciais aplicadas sobre a nota relida de um ticket (`kanban_update_ticket`).
#[derive(Debug, Clone, Default, PartialEq)]
pub struct AlteracoesTicket {
    pub title: Option<String>,
    pub status: Option<String>,
    pub description: Option<String>,
    pub labels: Option<Vec<String>>,
    pub members: Option<Vec<String>>,
    pub assignee: Option<String>,
    pub due: Option<String>,
    pub completed: Option<bool>,
    pub cover_color: Option<String>,
    pub custom_fields: Option<Map<String, Value>>,
    /// Contexto e Regras do ticket (AIE-56); texto vazio limpa o campo.
    pub context_rules: Option<String>,
}

/// Retorno consolidado da criação de um ticket (`{ ticket, board }`).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TicketCriado {
    pub ticket: Ticket,
    #[serde(rename = "board")]
    pub quadro: Quadro,
}

/// Resultado da busca de tickets em todos os quadros (`TicketSearchResult`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ResultadoBuscaTicket {
    pub file_path: String,
    pub file_title: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub key: Option<String>,
    pub title: String,
    pub status: String,
    pub board_title: String,
    pub board_path: String,
}

fn regex_frontmatter_quadro() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    RE.get_or_init(|| {
        Regex::new(r"^(?s)---\r?\n(.*?)\r?\n---(?:\r?\n|$)")
            .expect("regex frontmatter quadro válida")
    })
}

fn regex_chave_plugin_kanban() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    RE.get_or_init(|| Regex::new(r"(?m)^kanban-plugin[^\S\r\n]*:").expect("regex kanban-plugin"))
}

/// Indica se o conteúdo Markdown pertence a um quadro Kanban (`isBoardContent`):
/// apenas notas cujo frontmatter declara a chave `kanban-plugin` são quadros.
pub fn eh_conteudo_de_quadro(conteudo: &str) -> bool {
    let texto = conteudo.strip_prefix('\u{feff}').unwrap_or(conteudo);
    let Some(cap) = regex_frontmatter_quadro().captures(texto) else {
        return false;
    };
    regex_chave_plugin_kanban().is_match(&cap[1])
}

/// Converte para minúsculas e remove marcas combinantes (`fold`).
pub fn dobrar_texto(texto: &str) -> String {
    texto
        .nfd()
        .filter(|c| !('\u{0300}'..='\u{036f}').contains(c))
        .collect::<String>()
        .to_lowercase()
}

/// Chave explicitamente declarada no frontmatter (`kanban-key`) ou no bloco `kanban:settings` (`board-key`), aparada.
pub fn chave_explicita_do_quadro(quadro: &Quadro) -> Option<String> {
    if let Some(fm) = quadro.frontmatter.get("kanban-key").and_then(Value::as_str) {
        let aparada = fm.trim();
        if !aparada.is_empty() {
            return Some(aparada.to_string());
        }
    }
    if let Some(ref sb) = quadro.settings_block {
        if let Some(sk) = sb.get("board-key").and_then(Value::as_str) {
            let aparada = sk.trim();
            if !aparada.is_empty() {
                return Some(aparada.to_string());
            }
        }
    }
    None
}

/// Chave efetiva usada pelo quadro para novos tickets: a explícita ou a derivada do título (`effectiveBoardKey`).
pub fn chave_efetiva_do_quadro(quadro: &Quadro) -> String {
    chave_explicita_do_quadro(quadro).unwrap_or_else(|| derivar_chave_do_quadro(&quadro.title))
}

/// Verifica se algum card do quadro (em colunas ou arquivados) possui chave com prefixo `<CHAVE>-` (`boardHoldsKeyTickets`).
pub fn quadro_tem_tickets_da_chave(quadro: &Quadro, chave: &str) -> bool {
    let prefixo = format!("{}-", normalizar_chave(chave));
    quadro
        .columns
        .iter()
        .flat_map(|c| c.cards.iter())
        .chain(quadro.archived.iter())
        .any(|card| {
            card.key
                .as_deref()
                .is_some_and(|k| k.to_uppercase().starts_with(&prefixo))
        })
}

/// Verifica se o quadro continua usando `chave` como chave efetiva ou em seus cards (`ownerStillUsesKey`).
pub fn dono_ainda_usa_a_chave(quadro: &Quadro, chave: &str) -> bool {
    let chave_norm = normalizar_chave(chave);
    normalizar_chave(&chave_efetiva_do_quadro(quadro)) == chave_norm
        || quadro_tem_tickets_da_chave(quadro, &chave_norm)
}

/// Coordenador central de quadros e tickets do Kanban sobre o cofre em disco.
#[derive(Clone)]
pub struct ServicoKanban {
    cofre: Arc<CofreNotas>,
    config: ConfiguracaoKanban,
    fonte_de_skills: Option<FonteDeSkills>,
    executor: Option<Arc<dyn ExecutorTools>>,
}

impl fmt::Debug for ServicoKanban {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("ServicoKanban")
            .field("cofre", &self.cofre)
            .field("config", &self.config)
            .field("fonte_de_skills", &self.fonte_de_skills)
            .field("executor", &self.executor.is_some())
            .finish()
    }
}

impl ServicoKanban {
    /// Cria o serviço usando o acesso ao cofre `cofre` e a configuração efetiva `config`.
    pub fn novo(cofre: Arc<CofreNotas>, config: ConfiguracaoKanban) -> Self {
        Self {
            cofre,
            config,
            fonte_de_skills: None,
            executor: None,
        }
    }

    /// Anexa uma fonte de skills para descoberta e validação no disco (`SkillSource`).
    pub fn com_fonte_de_skills(mut self, fonte: FonteDeSkills) -> Self {
        self.fonte_de_skills = Some(fonte);
        self
    }

    /// Anexa o executor de tools compartilhado para consultas ao Jira (`ExecutorTools`).
    pub fn com_executor(mut self, executor: Arc<dyn ExecutorTools>) -> Self {
        self.executor = Some(executor);
        self
    }

    /// Fonte de skills configurada no serviço (se houver).
    pub fn fonte_de_skills(&self) -> Option<&FonteDeSkills> {
        self.fonte_de_skills.as_ref()
    }

    /// Executor de tools configurado no serviço (se houver).
    pub fn executor(&self) -> Option<&Arc<dyn ExecutorTools>> {
        self.executor.as_ref()
    }

    /// Acesso ao cofre subjacente.
    pub fn cofre(&self) -> &CofreNotas {
        &self.cofre
    }

    /// Acesso à configuração efetiva carregada no serviço.
    pub fn config(&self) -> &ConfiguracaoKanban {
        &self.config
    }

    /// Autor efetivo da operação: `autor` (se não vazio) ou `config.usuario_ativo` (`currentAuthor`).
    pub fn autor_atual(&self, autor: &str) -> String {
        let informado = autor.trim();
        if !informado.is_empty() {
            return informado.to_string();
        }
        let configurado = self.config.usuario_ativo.trim();
        if !configurado.is_empty() {
            return configurado.to_string();
        }
        "Usuário".to_string()
    }

    /// Determina qual outro quadro é dono de `chave` no cofre por varredura sem estado (`findKeyOwner`).
    /// Retorna `None` quando nenhum outro quadro detém a chave (o próprio quadro nunca é conflito).
    pub fn buscar_dono_da_chave(&self, chave: &str, caminho_proprio: &str) -> Option<String> {
        let chave_norm = normalizar_chave(chave);
        if chave_norm.is_empty() {
            return None;
        }
        let dica = self
            .config
            .chaves_registradas
            .get(&chave_norm)
            .map(String::as_str);

        let mut melhor: Option<(u8, u8, String)> = None;

        for caminho in self.cofre.listar_markdown() {
            let Ok(conteudo) = self.cofre.ler(&caminho) else {
                continue;
            };
            if !eh_conteudo_de_quadro(&conteudo) {
                continue;
            }
            let quadro = analisar_quadro(&conteudo, &caminho);
            let explicita = chave_explicita_do_quadro(&quadro).map(|s| normalizar_chave(&s));

            let nivel = if explicita.as_deref() == Some(chave_norm.as_str()) {
                0u8
            } else if explicita.is_none()
                && normalizar_chave(&derivar_chave_do_quadro(&quadro.title)) == chave_norm
                && quadro_tem_tickets_da_chave(&quadro, &chave_norm)
            {
                1u8
            } else {
                continue;
            };

            let desempate_dica = if dica == Some(caminho.as_str()) {
                0u8
            } else {
                1u8
            };
            let candidato = (nivel, desempate_dica, caminho);

            let substituir = match &melhor {
                None => true,
                Some(atual) => {
                    (candidato.0, candidato.1, &candidato.2) < (atual.0, atual.1, &atual.2)
                }
            };
            if substituir {
                melhor = Some(candidato);
            }
        }

        match melhor {
            Some((_, _, dono)) if dono != caminho_proprio => Some(dono),
            _ => None,
        }
    }

    /// Garante que o quadro pode emitir tickets com sua chave efetiva; falha se outro quadro for o dono (`claimBoardKey`).
    pub fn reivindicar_chave_do_quadro(&self, quadro: &Quadro) -> ResultadoKanban<String> {
        let chave = chave_efetiva_do_quadro(quadro);
        if let Some(dono) = self.buscar_dono_da_chave(&chave, &quadro.file_path) {
            return Err(ErroKanban::ConflitoDeChave(ErroConflitoDeChave {
                chave,
                dono,
            }));
        }
        Ok(chave)
    }

    /// Lista todos os quadros Kanban do cofre na ordem alfabética dos caminhos (`listBoards`).
    pub fn listar_quadros(&self) -> Vec<ResumoQuadro> {
        let mut quadros = Vec::new();
        for caminho in self.cofre.listar_markdown() {
            let Ok(conteudo) = self.cofre.ler(&caminho) else {
                continue;
            };
            if !eh_conteudo_de_quadro(&conteudo) {
                continue;
            }
            let analisado = analisar_quadro(&conteudo, &caminho);
            let cards_count: usize = analisado.columns.iter().map(|c| c.cards.len()).sum();
            let columns: Vec<String> = analisado.columns.iter().map(|c| c.name.clone()).collect();
            quadros.push(ResumoQuadro {
                file_path: caminho,
                title: analisado.title,
                columns_count: columns.len(),
                cards_count,
                columns,
                archived_count: analisado.archived.len(),
            });
        }
        quadros
    }

    /// Lê um quadro e resolve os dados dos tickets de todas as colunas (`getBoard`). Os arquivados
    /// ficam de fora (`archived` vazio): use `listar_arquivados`.
    pub fn obter_quadro(&self, caminho: &str) -> ResultadoKanban<Quadro> {
        self.obter_quadro_com_agora(caminho, &Agora::agora())
    }

    /// Variante determinística de `obter_quadro` com relógio explícito.
    pub fn obter_quadro_com_agora(&self, caminho: &str, agora: &Agora) -> ResultadoKanban<Quadro> {
        let conteudo = self.cofre.ler(caminho)?;
        let mut quadro = analisar_quadro(&conteudo, caminho);
        let mut resolvedor = self.cofre.resolvedor();
        let mut indice_renovado = false;

        // AIE-94: os arquivados não são lidos aqui (cada um custava a leitura da nota). A tela os pede
        // por `listar_arquivados`; o que a seção `## Arquivados` de um quadro antigo ainda tiver é
        // migrado para as notas e some do quadro devolvido.
        quadro.archived.clear();

        for card in quadro.columns.iter_mut().flat_map(|c| c.cards.iter_mut()) {
            if card.is_ticket {
                if let Some(ref note_path) = card.note_path {
                    if note_path.is_empty() {
                        continue;
                    }
                    let mut caminho_resolvido =
                        CofreNotas::resolver_com_indice(&resolvedor, note_path, caminho);
                    // AIE-208: o índice de arquivos é reaproveitado entre ações; se um ticket não aparece
                    // nele, ele pode ter sido criado depois. Refaz o índice uma única vez.
                    if !indice_renovado && !self.cofre.existe(&caminho_resolvido) {
                        indice_renovado = true;
                        resolvedor = self
                            .cofre
                            .resolvedor_renovado(std::time::Duration::from_secs(3));
                        caminho_resolvido =
                            CofreNotas::resolver_com_indice(&resolvedor, note_path, caminho);
                    }
                    if self.cofre.existe(&caminho_resolvido) {
                        if let Ok(ticket_txt) = self.cofre.ler(&caminho_resolvido) {
                            let ticket = analisar_ticket(&ticket_txt, &caminho_resolvido, agora);
                            if card.key.is_none() {
                                if let Some(ref tk_key) = ticket.key {
                                    card.key = Some(tk_key.clone());
                                }
                            }
                            if card.title.is_empty() || card.title == *note_path {
                                if let Some(ref tk_title) = ticket.title {
                                    if !tk_title.is_empty() {
                                        card.title = tk_title.clone();
                                    }
                                }
                            }
                            card.ticket_data = Some(ticket);
                        }
                    }
                }
            }
        }

        Ok(quadro)
    }

    /// Preenche campos resolvidos de exibição de vínculos, notas, kanbans e logs sem recursão (`resolveReferences`).
    pub fn resolver_referencias(&self, mut ticket: Ticket) -> Ticket {
        self.resolver_referencias_com_agora(&mut ticket, &Agora::agora());
        ticket
    }

    pub(crate) fn atualizar_nota_ticket<F>(
        &self,
        caminho_ticket: &str,
        agora: &Agora,
        mut f: F,
    ) -> ResultadoKanban<Ticket>
    where
        F: FnMut(&mut Ticket) -> ResultadoKanban<bool>,
    {
        let mut erro_interno: Option<ErroKanban> = None;
        let mut ticket_final: Option<Ticket> = None;

        self.cofre.atualizar(caminho_ticket, |atual| {
            erro_interno = None;
            ticket_final = None;
            let Some(conteudo) = atual else {
                erro_interno = Some(ErroKanban::Mensagem(format!(
                    "Arquivo não encontrado: {caminho_ticket}"
                )));
                return Ok(None);
            };
            let mut ticket = analisar_ticket(conteudo, caminho_ticket, agora);
            match f(&mut ticket) {
                Ok(true) => {
                    let md = serializar_ticket(&ticket, agora);
                    ticket.updated_at = Some(agora.iso.clone());
                    ticket_final = Some(ticket);
                    Ok(Some(md))
                }
                Ok(false) => {
                    ticket_final = Some(ticket);
                    Ok(None)
                }
                Err(erro) => {
                    erro_interno = Some(erro);
                    Ok(None)
                }
            }
        })?;

        if let Some(erro) = erro_interno {
            return Err(erro);
        }

        let mut ticket = ticket_final.ok_or_else(|| {
            ErroKanban::Mensagem(format!("Arquivo não encontrado: {caminho_ticket}"))
        })?;
        self.resolver_referencias_com_agora(&mut ticket, agora);
        Ok(ticket)
    }

    pub(crate) fn resolver_referencias_com_agora(&self, ticket: &mut Ticket, agora: &Agora) {
        let resolvedor = self.cofre.resolvedor();

        for vinculo in &mut ticket.links {
            let destino =
                CofreNotas::resolver_com_indice(&resolvedor, &vinculo.target, &ticket.file_path);
            if !self.cofre.existe(&destino) {
                continue;
            }
            if let Ok(conteudo) = self.cofre.ler(&destino) {
                let alvo = analisar_ticket(&conteudo, &destino, agora);
                vinculo.target_path = Some(destino);
                vinculo.target_key = alvo.key;
                vinculo.target_title = alvo.title;
                vinculo.target_status = Some(alvo.status);
                vinculo.target_completed = Some(
                    alvo.dates
                        .as_ref()
                        .and_then(|d| d.completed)
                        .unwrap_or(false),
                );
            }
        }

        for nota in &mut ticket.notes {
            let caminho =
                CofreNotas::resolver_com_indice(&resolvedor, &nota.link, &ticket.file_path);
            if self.cofre.existe(&caminho) {
                nota.path = Some(caminho);
            }
        }

        for kanban in &mut ticket.kanbans {
            let caminho =
                CofreNotas::resolver_com_indice(&resolvedor, &kanban.link, &ticket.file_path);
            if self.cofre.existe(&caminho) {
                kanban.path = Some(caminho);
            }
        }

        for log in &mut ticket.logs {
            let caminho =
                CofreNotas::resolver_com_indice(&resolvedor, &log.link, &ticket.file_path);
            if self.cofre.existe(&caminho) {
                log.path = Some(caminho);
            }
        }
    }

    /// Lê um ticket por caminho ou nome de arquivo e resolve suas referências (`getTicket`).
    pub fn obter_ticket(
        &self,
        caminho_ou_titulo: &str,
        quadro_origem: &str,
    ) -> ResultadoKanban<Option<Ticket>> {
        self.obter_ticket_com_agora(caminho_ou_titulo, quadro_origem, &Agora::agora())
    }

    /// Variante determinística de `obter_ticket` com relógio explícito.
    pub fn obter_ticket_com_agora(
        &self,
        caminho_ou_titulo: &str,
        quadro_origem: &str,
        agora: &Agora,
    ) -> ResultadoKanban<Option<Ticket>> {
        let resolvido = self.cofre.resolver(caminho_ou_titulo, quadro_origem);
        if !self.cofre.existe(&resolvido) {
            return Ok(None);
        }
        let conteudo = self.cofre.ler(&resolvido)?;
        let mut ticket = analisar_ticket(&conteudo, &resolvido, agora);
        self.resolver_referencias_com_agora(&mut ticket, agora);
        Ok(Some(ticket))
    }

    /// Busca tickets em todos os quadros por chave ou título, sem diferenciar caixa ou acentos (`searchTickets`).
    pub fn buscar_tickets(&self, consulta: &str, limite: usize) -> Vec<ResultadoBuscaTicket> {
        let q = dobrar_texto(consulta.trim());
        let mut classificados: Vec<(u8, ResultadoBuscaTicket)> = Vec::new();
        let mut vistos: HashSet<String> = HashSet::new();

        for resumo in self.listar_quadros() {
            let Ok(mut quadro) = self.obter_quadro(&resumo.file_path) else {
                continue;
            };
            if let Ok(arquivados) = self.listar_arquivados(&resumo.file_path, &Agora::agora()) {
                quadro.archived = arquivados;
            }
            for card in quadro
                .columns
                .iter()
                .flat_map(|c| c.cards.iter())
                .chain(quadro.archived.iter())
            {
                let Some(ref tk) = card.ticket_data else {
                    continue;
                };
                if !card.is_ticket || !vistos.insert(tk.file_path.clone()) {
                    continue;
                }
                let chave = dobrar_texto(tk.key.as_deref().unwrap_or(""));
                let titulo = dobrar_texto(tk.title.as_deref().unwrap_or(&tk.file_title));
                let titulo_arquivo = dobrar_texto(&tk.file_title);

                let pontuacao = if !q.is_empty() {
                    if chave == q {
                        4
                    } else if chave.starts_with(&q) {
                        3
                    } else if titulo.starts_with(&q) {
                        2
                    } else if chave.contains(&q)
                        || titulo.contains(&q)
                        || titulo_arquivo.contains(&q)
                    {
                        1
                    } else {
                        continue;
                    }
                } else {
                    0
                };

                classificados.push((
                    pontuacao,
                    ResultadoBuscaTicket {
                        file_path: tk.file_path.clone(),
                        file_title: tk.file_title.clone(),
                        key: tk.key.clone(),
                        title: tk.title.clone().unwrap_or_else(|| tk.file_title.clone()),
                        status: tk.status.clone(),
                        board_title: quadro.title.clone(),
                        board_path: quadro.file_path.clone(),
                    },
                ));
            }
        }

        classificados.sort_by_key(|a| std::cmp::Reverse(a.0));
        classificados
            .into_iter()
            .take(limite)
            .map(|(_, item)| item)
            .collect()
    }

    /// Resolve referência a uma nota comum (caminho ou nome) para seu caminho completo com `.md` (`findNotePath`).
    pub fn achar_caminho_da_nota(&self, referencia: &str, origem: &str) -> Option<String> {
        let texto = referencia.trim();
        if texto.is_empty() {
            return None;
        }
        let resolvido = self.cofre.resolver(texto, origem);
        self.cofre.existe(&resolvido).then_some(resolvido)
    }

    /// Resolve referência a um quadro Kanban; retorna `None` se não existir ou não for quadro (`findBoardPath`).
    pub fn achar_caminho_do_quadro(&self, referencia: &str, origem: &str) -> Option<String> {
        let caminho = self.achar_caminho_da_nota(referencia, origem)?;
        let conteudo = self.cofre.ler(&caminho).ok()?;
        eh_conteudo_de_quadro(&conteudo).then_some(caminho)
    }

    /// Resolve referência a uma nota de log; retorna `None` se não existir ou não tiver tag `log` (`findLogPath`).
    pub fn achar_caminho_do_log(&self, referencia: &str, origem: &str) -> Option<String> {
        let caminho = self.achar_caminho_da_nota(referencia, origem)?;
        let conteudo = self.cofre.ler(&caminho).ok()?;
        eh_conteudo_de_log(&conteudo).then_some(caminho)
    }

    /// Resolve referência a um ticket (caminho, nome do arquivo, chave ou título) para o caminho no cofre (`findTicketPath`).
    pub fn achar_caminho_do_ticket(&self, referencia: &str, origem: &str) -> Option<String> {
        let texto = referencia.trim();
        if texto.is_empty() {
            return None;
        }
        let direto = self.cofre.resolver(texto, origem);
        if self.cofre.existe(&direto) {
            return Some(direto);
        }

        let q = dobrar_texto(texto);
        let resultados = self.buscar_tickets(texto, 50);
        if let Some(exato) = resultados
            .iter()
            .find(|r| dobrar_texto(r.key.as_deref().unwrap_or("")) == q)
            .or_else(|| {
                resultados
                    .iter()
                    .find(|r| dobrar_texto(&r.title) == q || dobrar_texto(&r.file_title) == q)
            })
        {
            return Some(exato.file_path.clone());
        }

        if resultados.len() == 1 {
            Some(resultados[0].file_path.clone())
        } else {
            None
        }
    }

    /// Determina a pasta de destino dos cards de um quadro (`getCardsFolder`).
    pub fn pasta_dos_cards(&self, caminho_quadro: &str) -> String {
        let mut partes: Vec<&str> = caminho_quadro.split(['/', '\\']).collect();
        let ultimo = partes.pop().unwrap_or("");
        let sem_ext = ultimo.strip_suffix(".md").unwrap_or(ultimo);
        let nome_quadro = if sem_ext.is_empty() { "Board" } else { sem_ext };
        let pasta_pai = partes.join("/");
        let nome_pasta =
            self.config
                .pasta_dos_cards_modelo
                .replacen("{{boardName}}", nome_quadro, 1);

        if pasta_pai.is_empty() {
            nome_pasta
        } else {
            format!("{pasta_pai}/{nome_pasta}")
        }
    }

    /// Sanitiza o título para uso seguro como nome de arquivo no sistema de arquivos (`sanitizeTitle`).
    pub fn sanitizar_titulo(&self, titulo: &str) -> String {
        let limpo: String = titulo
            .chars()
            .map(|c| match c {
                '/' | '\\' | ':' | '*' | '?' | '"' | '<' | '>' | '|' => ' ',
                _ => c,
            })
            .collect();
        limpo.trim().to_string()
    }

    /// Remove extensão `.md` final (e pontos/espaços soltos) para evitar nomes `.md.md` no cofre.
    pub(crate) fn nome_arquivo_sem_extensao_md(&self, titulo_sanitizado: &str) -> String {
        let mut s = titulo_sanitizado.trim().to_string();
        loop {
            let trimmed = s.trim_end();
            let bytes = trimmed.as_bytes();
            if bytes.len() >= 3 && bytes[bytes.len() - 3..].eq_ignore_ascii_case(b".md") {
                s = trimmed[..bytes.len() - 3]
                    .trim_end_matches([' ', '.'])
                    .to_string();
            } else {
                break;
            }
        }
        let limpo = s.trim_end_matches([' ', '.']).trim().to_string();
        if limpo.is_empty() {
            "Novo Ticket".to_string()
        } else {
            limpo
        }
    }

    /// Cria a nota do ticket na pasta dos cards do quadro e insere o card no fim da coluna (`createTicket`).
    /// Usa `CofreNotas::atualizar` para todas as gravações, recalculando a partir do texto relido.
    pub fn criar_ticket(
        &self,
        caminho_quadro: &str,
        coluna: &str,
        titulo: &str,
        opcoes: OpcoesNovoTicket,
        autor: &str,
        agora: &Agora,
    ) -> ResultadoKanban<TicketCriado> {
        let autor_efetivo = self.autor_atual(autor);
        let safe_title = {
            let limpo = self.sanitizar_titulo(titulo);
            if limpo.is_empty() {
                "Novo Ticket".to_string()
            } else {
                limpo
            }
        };
        let pasta_cards = self.pasta_dos_cards(caminho_quadro);

        let mut erro_interno: Option<ErroKanban> = None;
        let mut criado: Option<TicketCriado> = None;

        self.cofre.atualizar(caminho_quadro, |atual| {
            erro_interno = None;
            criado = None;

            let Some(conteudo_quadro) = atual else {
                erro_interno = Some(ErroKanban::Mensagem(format!(
                    "Arquivo não encontrado: {caminho_quadro}"
                )));
                return Ok(None);
            };

            let mut quadro = analisar_quadro(conteudo_quadro, caminho_quadro);
            let chave_quadro = match self.reivindicar_chave_do_quadro(&quadro) {
                Ok(chave) => chave,
                Err(erro) => {
                    erro_interno = Some(erro);
                    return Ok(None);
                }
            };

            quadro.key = Some(chave_quadro.clone());
            let proximo = quadro.card_counter.unwrap_or(0) + 1;
            quadro.card_counter = Some(proximo);
            let chave_ticket = format!("{chave_quadro}-{proximo}");

            let nome_base = self.nome_arquivo_sem_extensao_md(&safe_title);
            let nome_arquivo = format!("{chave_ticket} {nome_base}");
            let mut caminho_candidato = format!("{pasta_cards}/{nome_arquivo}.md");
            let mut sufixo = 1usize;
            while self.cofre.existe(&caminho_candidato) {
                caminho_candidato = format!("{pasta_cards}/{nome_arquivo} ({sufixo}).md");
                sufixo += 1;
            }

            let dates = opcoes
                .due
                .as_ref()
                .filter(|d| !d.is_empty())
                .map(|due| DatasTicket {
                    start: None,
                    due: Some(due.clone()),
                    completed: Some(false),
                });

            let kanbans = match opcoes.kanban.as_deref().filter(|k| !k.is_empty()) {
                Some(k) => vec![VinculoNota {
                    link: k.strip_suffix(".md").unwrap_or(k).to_string(),
                    path: None,
                }],
                None => Vec::new(),
            };

            let ticket = Ticket {
                file_title: nome_arquivo.clone(),
                file_path: caminho_candidato,
                title: Some(safe_title.clone()),
                key: Some(chave_ticket.clone()),
                status: coluna.to_string(),
                cover_color: None,
                labels: opcoes.labels.clone().unwrap_or_default(),
                dates,
                members: opcoes.members.clone().unwrap_or_default(),
                assignee: opcoes
                    .assignee
                    .as_deref()
                    .map(str::trim)
                    .filter(|s| !s.is_empty())
                    .map(str::to_string),
                custom_fields: opcoes.custom_fields.clone().unwrap_or_default(),
                description: opcoes.description.clone().unwrap_or_default(),
                context_rules: opcoes
                    .context_rules
                    .as_deref()
                    .map(|t| t.trim().to_string())
                    .unwrap_or_default(),
                checklists: Vec::new(),
                comments: Vec::new(),
                activity: vec![Atividade {
                    id: format!("act_{}", agora.ms),
                    author: autor_efetivo.clone(),
                    timestamp: agora.pt_br.clone(),
                    action: format!("criou este ticket em \"{coluna}\""),
                }],
                attachments: Vec::new(),
                links: Vec::new(),
                notes: Vec::new(),
                kanbans,
                logs: Vec::new(),
                skills: Vec::new(),
                agent_model: None,
                agent_effort: None,
                jira: None,
                archived: None,
                archived_from: None,
                archived_at: None,
                created_at: Some(agora.iso.clone()),
                updated_at: Some(agora.iso.clone()),
            };

            let card = Card {
                id: format!("ticket_{nome_arquivo}"),
                raw_text: format!("- [ ] [[{nome_arquivo}|{safe_title}]]"),
                title: safe_title.clone(),
                key: Some(chave_ticket),
                description_lines: None,
                is_ticket: true,
                note_path: Some(nome_arquivo),
                ticket_data: Some(ticket.clone()),
                archived_from: None,
            };

            adicionar_card(&mut quadro, coluna, card, Posicao::Fim);
            let novo_conteudo_quadro = quadro.raw_content.clone();
            criado = Some(TicketCriado { ticket, quadro });
            Ok(Some(novo_conteudo_quadro))
        })?;

        if let Some(erro) = erro_interno {
            return Err(erro);
        }

        let resultado = criado.ok_or_else(|| {
            ErroKanban::Mensagem(format!(
                "Não foi possível criar o ticket no quadro: {caminho_quadro}"
            ))
        })?;

        self.cofre.criar_pasta(&pasta_cards)?;
        let markdown_ticket = serializar_ticket(&resultado.ticket, agora);
        self.cofre.atualizar(&resultado.ticket.file_path, |_| {
            Ok(Some(markdown_ticket.clone()))
        })?;

        // Etiquetas novas entram no catálogo global do cofre (best effort: o ticket já existe).
        let _ = self.registrar_etiquetas_no_catalogo(&resultado.ticket.labels);
        self.registrar_contexto_ao_concluir(
            caminho_quadro,
            &resultado.ticket,
            &resultado.ticket.status,
            agora,
        );

        Ok(resultado)
    }

    fn sincronizar_card_no_quadro(
        &self,
        quadro_origem: &str,
        file_title: &str,
        key: Option<&str>,
        titulo: Option<&str>,
        status_destino: &str,
    ) -> ResultadoKanban<Option<(String, String)>> {
        if quadro_origem.is_empty() || !self.cofre.existe(quadro_origem) {
            return Ok(None);
        }

        let mut movido_entre: Option<(String, String)> = None;

        self.cofre.atualizar(quadro_origem, |atual| {
            movido_entre = None;
            let Some(conteudo_quadro) = atual else {
                return Ok(None);
            };
            let mut quadro = analisar_quadro(conteudo_quadro, quadro_origem);

            let mut encontrado: Option<(usize, usize)> = None;
            for (col_idx, col) in quadro.columns.iter().enumerate() {
                if let Some(card_idx) = col.cards.iter().position(|c| {
                    c.title == file_title
                        || c.note_path.as_deref() == Some(file_title)
                        || key.is_some_and(|k| !k.is_empty() && c.key.as_deref() == Some(k))
                }) {
                    encontrado = Some((col_idx, card_idx));
                    break;
                }
            }

            if encontrado.is_none() {
                if let Some(arquivado) = quadro.archived.iter_mut().find(|c| {
                    c.is_ticket
                        && (c.note_path.as_deref() == Some(file_title)
                            || key.is_some_and(|k| !k.is_empty() && c.key.as_deref() == Some(k)))
                }) {
                    if let Some(novo_titulo) = titulo {
                        if !novo_titulo.is_empty() && arquivado.title != novo_titulo {
                            arquivado.title = novo_titulo.to_string();
                            return Ok(Some(serializar_quadro(&quadro)));
                        }
                    }
                }
                return Ok(None);
            }

            let (col_idx, card_idx) = encontrado.expect("posição validada acima");
            let coluna_atual = quadro.columns[col_idx].name.clone();
            let mut quadro_alterado = false;

            if let Some(novo_titulo) = titulo {
                let card_ref = &mut quadro.columns[col_idx].cards[card_idx];
                if !novo_titulo.is_empty() && card_ref.title != novo_titulo {
                    card_ref.title = novo_titulo.to_string();
                    quadro_alterado = true;
                }
            }

            if coluna_atual.to_lowercase() != status_destino.to_lowercase() {
                mover_card(
                    &mut quadro,
                    &coluna_atual,
                    card_idx,
                    status_destino,
                    usize::MAX,
                );
                quadro_alterado = true;
                movido_entre = Some((coluna_atual, status_destino.to_string()));
            }

            if quadro_alterado {
                Ok(Some(serializar_quadro(&quadro)))
            } else {
                Ok(None)
            }
        })?;

        Ok(movido_entre)
    }

    /// Atualiza os dados do ticket e sincroniza mudança de título ou status (movendo o card) no quadro (`updateTicket`).
    /// Usa `CofreNotas::atualizar` na gravação do quadro e da nota.
    pub fn atualizar_ticket(
        &self,
        mut ticket: Ticket,
        quadro_origem: &str,
        autor: &str,
        agora: &Agora,
    ) -> ResultadoKanban<Ticket> {
        let autor_efetivo = self.autor_atual(autor);
        ticket.updated_at = Some(agora.iso.clone());
        let mut movido_para: Option<String> = None;

        if let Some((de, para)) = self.sincronizar_card_no_quadro(
            quadro_origem,
            &ticket.file_title,
            ticket.key.as_deref(),
            ticket.title.as_deref(),
            &ticket.status,
        )? {
            registrar_atividade(
                &mut ticket,
                &autor_efetivo,
                &format!("moveu de \"{de}\" para \"{para}\""),
                agora,
            );
            movido_para = Some(para);
        }

        let markdown = serializar_ticket(&ticket, agora);
        self.cofre
            .atualizar(&ticket.file_path, |_| Ok(Some(markdown.clone())))?;
        if let Some(coluna) = movido_para {
            self.registrar_contexto_ao_concluir(quadro_origem, &ticket, &coluna, agora);
        }
        Ok(ticket)
    }

    /// Aplica alterações parciais sobre a nota relida do ticket (`atualizar_nota_ticket`), sincronizando
    /// eventual mudança de status no quadro sem sobrescrever edições concorrentes na nota do ticket.
    pub fn editar_ticket(
        &self,
        caminho_ou_titulo: &str,
        quadro_origem: &str,
        alteracoes: AlteracoesTicket,
        autor: &str,
        agora: &Agora,
    ) -> ResultadoKanban<Ticket> {
        let autor_efetivo = self.autor_atual(autor);
        let caminho_ticket = self.cofre.resolver(caminho_ou_titulo, quadro_origem);
        if !self.cofre.existe(&caminho_ticket) {
            return Err(ErroKanban::Mensagem(format!(
                "Ticket \"{caminho_ou_titulo}\" não encontrado."
            )));
        }

        let inicial_txt = self.cofre.ler(&caminho_ticket)?;
        let inicial = analisar_ticket(&inicial_txt, &caminho_ticket, agora);

        let titulo_novo = alteracoes
            .title
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty());
        let status_alvo = alteracoes.status.as_deref().unwrap_or(&inicial.status);

        let movido_entre = if alteracoes.status.is_some() || titulo_novo.is_some() {
            self.sincronizar_card_no_quadro(
                quadro_origem,
                &inicial.file_title,
                inicial.key.as_deref(),
                titulo_novo.or(inicial.title.as_deref()),
                status_alvo,
            )?
        } else {
            None
        };

        let salvo = self.atualizar_nota_ticket(&caminho_ticket, agora, |ticket| {
            if let Some(novo_titulo) = titulo_novo {
                ticket.title = Some(novo_titulo.to_string());
            }
            if let Some(ref status) = alteracoes.status {
                ticket.status = status.clone();
            }
            if let Some(ref description) = alteracoes.description {
                ticket.description = description.clone();
            }
            if let Some(ref contexto) = alteracoes.context_rules {
                ticket.context_rules = contexto.trim().to_string();
            }
            if let Some(ref labels) = alteracoes.labels {
                ticket.labels = labels.clone();
            }
            if let Some(ref members) = alteracoes.members {
                ticket.members = members.clone();
            }
            if let Some(ref assignee) = alteracoes.assignee {
                let limpo = assignee.trim();
                ticket.assignee = if limpo.is_empty() {
                    None
                } else {
                    Some(limpo.to_string())
                };
            }
            if let Some(ref cover) = alteracoes.cover_color {
                ticket.cover_color = if cover.trim().is_empty() {
                    None
                } else {
                    Some(cover.trim().to_string())
                };
            }
            if alteracoes.due.is_some() || alteracoes.completed.is_some() {
                let dates = ticket.dates.get_or_insert_with(DatasTicket::default);
                if let Some(ref due) = alteracoes.due {
                    dates.due = if due.trim().is_empty() {
                        None
                    } else {
                        Some(due.trim().to_string())
                    };
                }
                if let Some(completed) = alteracoes.completed {
                    let anterior = dates.completed.unwrap_or(false);
                    dates.completed = Some(completed);
                    if anterior != completed {
                        registrar_atividade(
                            ticket,
                            &autor_efetivo,
                            if completed {
                                "marcou o ticket como concluído"
                            } else {
                                "desmarcou a conclusão do ticket"
                            },
                            agora,
                        );
                    }
                }
            }
            if let Some(ref extras) = alteracoes.custom_fields {
                for (chave, valor) in extras {
                    ticket.custom_fields.insert(chave.clone(), valor.clone());
                }
            }
            if let Some((ref de, ref para)) = movido_entre {
                registrar_atividade(
                    ticket,
                    &autor_efetivo,
                    &format!("moveu de \"{de}\" para \"{para}\""),
                    agora,
                );
            }
            Ok(true)
        })?;

        if let Some((_, ref para)) = movido_entre {
            self.registrar_contexto_ao_concluir(quadro_origem, &salvo, para, agora);
        }
        Ok(salvo)
    }

    /// Atualiza apenas o campo `assignee` (agente responsável) do ticket sem alterar `members` humanos.
    pub fn definir_assignee(
        &self,
        caminho_ticket: &str,
        assignee: Option<&str>,
        agora: &Agora,
    ) -> ResultadoKanban<Ticket> {
        let novo = assignee
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(str::to_string);
        self.atualizar_nota_ticket(caminho_ticket, agora, |ticket| {
            if ticket.assignee == novo {
                return Ok(false);
            }
            ticket.assignee = novo.clone();
            Ok(true)
        })
    }

    /// Resolve cada skill ativada do ticket indicando se existe no disco (`resolveTicketSkills`).
    pub fn resolver_skills(&self, ticket: &Ticket) -> Vec<TicketSkillStatus> {
        resolver_skills_do_ticket(&ticket.skills, self.fonte_de_skills.as_ref())
    }

    /// Ativa ou desativa skills de um harness para o ticket, gravando e registrando no histórico (`setTicketSkills`).
    pub fn definir_skills_do_ticket(
        &self,
        caminho_ticket: &str,
        harness: &str,
        ativar: &[&str],
        desativar: &[&str],
        autor: &str,
        agora: &Agora,
    ) -> ResultadoKanban<Ticket> {
        let autor_efetivo = self.autor_atual(autor);
        self.atualizar_nota_ticket(caminho_ticket, agora, |ticket| {
            let mudanca = aplicar_mudancas_de_skills(
                &ticket.skills,
                harness,
                ativar,
                desativar,
                self.fonte_de_skills.as_ref(),
            )?;

            if mudanca.activated.is_empty() && mudanca.deactivated.is_empty() {
                return Ok(false);
            }

            ticket.skills = mudanca.skills;
            for s in &mudanca.deactivated {
                registrar_atividade(
                    ticket,
                    &autor_efetivo,
                    &format!(
                        "desativou a skill \"{}\" ({})",
                        s.name,
                        rotulo_do_harness(s.harness)
                    ),
                    agora,
                );
            }
            for s in &mudanca.activated {
                registrar_atividade(
                    ticket,
                    &autor_efetivo,
                    &format!(
                        "ativou a skill \"{}\" ({})",
                        s.name,
                        rotulo_do_harness(s.harness)
                    ),
                    agora,
                );
            }
            Ok(true)
        })
    }

    /// Resolve a instância Jira pela URL ou prefixo, consulta a issue via `ExecutorTools`, cria a nota
    /// (evitando duplicados) e adiciona o card no fim da coluna (`kanban_add_jira_ticket` + `addJiraTicket`).
    pub async fn adicionar_ticket_do_jira(
        &self,
        caminho_quadro: &str,
        coluna: &str,
        referencia: &str,
        instancia_explicita: Option<&str>,
        autor: &str,
        agora: &Agora,
    ) -> ResultadoKanban<TicketJiraImportado> {
        let instancias = carregar_instancias_jira(&self.cofre);
        let prefixos = carregar_prefixos_jira(&self.cofre);
        let (chave, nome_instancia) =
            resolver_instancia_jira(&instancias, &prefixos, referencia, instancia_explicita)?;

        self.importar_issue_do_jira_no_quadro(
            caminho_quadro,
            coluna,
            &chave,
            &nome_instancia,
            autor,
            agora,
        )
        .await
    }

    /// Importa uma issue Jira já com `(chave, nome_instancia)` conhecidos para uma coluna do quadro (`addJiraTicket`).
    pub async fn importar_issue_do_jira_no_quadro(
        &self,
        caminho_quadro: &str,
        coluna: &str,
        chave: &str,
        nome_instancia: &str,
        autor: &str,
        agora: &Agora,
    ) -> ResultadoKanban<TicketJiraImportado> {
        let mut quadro_atual = self.obter_quadro_com_agora(caminho_quadro, agora)?;
        quadro_atual.archived = self.listar_arquivados(caminho_quadro, agora)?;
        if let Some(duplicado) = buscar_duplicado(&quadro_atual, chave, nome_instancia) {
            return Ok(TicketJiraImportado {
                ticket: duplicado.clone(),
                created: false,
            });
        }

        let instancias = carregar_instancias_jira(&self.cofre);
        let issue =
            buscar_issue(self.executor.as_deref(), &instancias, nome_instancia, chave).await?;

        let autor_efetivo = self.autor_atual(autor);
        let pasta_cards = self.pasta_dos_cards(caminho_quadro);
        let campos = campos_personalizados_do_cofre(&self.cofre);

        let key = if issue.key.is_empty() {
            chave.to_uppercase()
        } else {
            issue.key.clone()
        };
        let base_name = montar_nome_nota_jira(self, &key, &issue.summary);

        let mut erro_interno: Option<ErroKanban> = None;
        let mut ticket_criado: Option<Ticket> = None;

        self.cofre.atualizar(caminho_quadro, |atual| {
            erro_interno = None;
            ticket_criado = None;

            let Some(conteudo) = atual else {
                erro_interno = Some(ErroKanban::Mensagem(format!(
                    "Arquivo não encontrado: {caminho_quadro}"
                )));
                return Ok(None);
            };
            let mut quadro = analisar_quadro(conteudo, caminho_quadro);
            let Some(col) = quadro
                .columns
                .iter()
                .find(|c| c.name.to_lowercase() == coluna.to_lowercase())
            else {
                erro_interno = Some(ErroKanban::Mensagem(format!(
                    "Coluna \"{coluna}\" não encontrada."
                )));
                return Ok(None);
            };
            let col_nome = col.name.clone();

            let mut nome_arquivo = base_name.clone();
            let mut caminho_candidato = format!("{pasta_cards}/{nome_arquivo}.md");
            let mut sufixo = 1usize;
            while self.cofre.existe(&caminho_candidato) {
                nome_arquivo = format!("{base_name} ({sufixo})");
                caminho_candidato = format!("{pasta_cards}/{nome_arquivo}.md");
                sufixo += 1;
            }

            let mut ticket = Ticket {
                file_title: nome_arquivo.clone(),
                file_path: caminho_candidato,
                title: Some(key.clone()),
                key: Some(key.clone()),
                status: col_nome.clone(),
                cover_color: None,
                labels: Vec::new(),
                dates: None,
                members: Vec::new(),
                assignee: None,
                custom_fields: Default::default(),
                description: String::new(),
                context_rules: String::new(),
                checklists: Vec::new(),
                comments: Vec::new(),
                activity: Vec::new(),
                attachments: Vec::new(),
                links: Vec::new(),
                notes: Vec::new(),
                kanbans: Vec::new(),
                logs: Vec::new(),
                skills: Vec::new(),
                agent_model: None,
                agent_effort: None,
                jira: None,
                archived: None,
                archived_from: None,
                archived_at: None,
                created_at: Some(agora.iso.clone()),
                updated_at: Some(agora.iso.clone()),
            };
            registrar_atividade_importacao_jira(
                &mut ticket,
                &autor_efetivo,
                &key,
                &col_nome,
                agora,
            );
            aplicar_issue(&mut ticket, &issue, &agora.iso, &campos);

            let card = Card {
                id: format!("ticket_{nome_arquivo}"),
                raw_text: format!("- [ ] [[{nome_arquivo}]]"),
                title: ticket.title.clone().unwrap_or_else(|| key.clone()),
                key: Some(key.clone()),
                description_lines: None,
                is_ticket: true,
                note_path: Some(nome_arquivo),
                ticket_data: Some(ticket.clone()),
                archived_from: None,
            };

            adicionar_card(&mut quadro, &col_nome, card, Posicao::Fim);
            ticket_criado = Some(ticket);
            Ok(Some(quadro.raw_content))
        })?;

        if let Some(erro) = erro_interno {
            return Err(erro);
        }

        let ticket = ticket_criado.ok_or_else(|| {
            ErroKanban::Mensagem(format!(
                "Não foi possível importar o ticket Jira no quadro: {caminho_quadro}"
            ))
        })?;

        self.cofre.criar_pasta(&pasta_cards)?;
        let markdown_ticket = serializar_ticket(&ticket, agora);
        self.cofre
            .atualizar(&ticket.file_path, |_| Ok(Some(markdown_ticket.clone())))?;

        Ok(TicketJiraImportado {
            ticket,
            created: true,
        })
    }

    /// Re-lê a issue do Jira e atualiza somente os campos oriundos do Jira, preservando coluna,
    /// comentários, checklist, anexos, vínculos, capa e campos personalizados locais (`refreshJiraTicket`).
    pub async fn atualizar_ticket_do_jira(
        &self,
        caminho_ticket: &str,
        caminho_quadro: &str,
        autor: &str,
        agora: &Agora,
    ) -> ResultadoKanban<Ticket> {
        let inicial_txt = self.cofre.ler(caminho_ticket)?;
        let inicial = analisar_ticket(&inicial_txt, caminho_ticket, agora);
        let jira_link = inicial
            .jira
            .ok_or_else(|| ErroKanban::Mensagem("Este ticket não veio do Jira.".to_string()))?;
        if jira_link.instance.trim().is_empty() {
            return Err(ErroKanban::Mensagem(format!(
                "O ticket {} não guarda a instância do Jira de onde veio.",
                jira_link.key
            )));
        }

        let instancias = carregar_instancias_jira(&self.cofre);
        let issue = buscar_issue(
            self.executor.as_deref(),
            &instancias,
            &jira_link.instance,
            &jira_link.key,
        )
        .await?;

        let autor_efetivo = self.autor_atual(autor);
        let campos = campos_personalizados_do_cofre(&self.cofre);

        let atualizado = self.atualizar_nota_ticket(caminho_ticket, agora, |ticket| {
            let Some(ref jira_atual) = ticket.jira else {
                return Err(ErroKanban::Mensagem(
                    "Este ticket não veio do Jira.".to_string(),
                ));
            };
            let mut issue_eff = issue.clone();
            if issue_eff.instance.is_empty() {
                issue_eff.instance = jira_atual.instance.clone();
            }
            aplicar_issue(ticket, &issue_eff, &agora.iso, &campos);
            registrar_atividade(ticket, &autor_efetivo, "atualizou do Jira", agora);
            Ok(true)
        })?;

        if !caminho_quadro.is_empty() {
            self.sincronizar_titulos_dos_cards(caminho_quadro, std::slice::from_ref(&atualizado))?;
        }

        Ok(atualizado)
    }
}
