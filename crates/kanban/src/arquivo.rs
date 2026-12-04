//! Arquivamento e restauração de tickets, colunas de conclusão e conversão de card legado em ticket.
//!
//! AIE-94: o ticket arquivado vive só na própria nota (`arquivado: true`, `arquivado_coluna` e
//! `arquivado_em`); o quadro não guarda mais a seção `## Arquivados`. A leitura dos arquivados
//! (varredura da pasta dos cards) e a migração do formato antigo ficam em `arquivados.rs`.

use ai_ecosystem_index::links::ResolvedorLinks;

use crate::cofre::CofreNotas;
use crate::quadro::{
    adicionar_card, alias_do_card, analisar_quadro, definir_coluna_concluida, serializar_quadro,
    Posicao,
};
use crate::servico::{ErroKanban, OpcoesNovoTicket, ResultadoKanban, ServicoKanban};
use crate::ticket::{analisar_ticket, registrar_atividade, Agora};
use crate::tipos::{Card, Quadro, Ticket};

/// Resultado do arquivamento de um ticket no quadro (`archiveTicket`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ResultadoArquivamento {
    pub archived: bool,
    pub column: String,
}

/// Resultado da restauração de um ticket arquivado no quadro (`restoreTicket`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ResultadoRestauracao {
    pub column: String,
    pub fallback: bool,
}

pub(crate) fn nome_base_sem_md(caminho: &str) -> &str {
    let base = caminho.rsplit(['/', '\\']).next().unwrap_or(caminho);
    base.strip_suffix(".md").unwrap_or(base)
}

pub(crate) fn card_eh_ticket(
    card: &Card,
    resolvedor: &ResolvedorLinks,
    caminho_quadro: &str,
    caminho_alvo: &str,
) -> bool {
    if !card.is_ticket {
        return false;
    }
    let Some(ref note_path) = card.note_path else {
        return false;
    };
    if note_path.is_empty() {
        return false;
    }
    let resolvido = CofreNotas::resolver_com_indice(resolvedor, note_path, caminho_quadro);
    resolvido == caminho_alvo || nome_base_sem_md(&resolvido) == nome_base_sem_md(caminho_alvo)
}

/// Card de quadro (ou item da lista de arquivados) que representa a nota de um ticket.
pub(crate) fn card_de_ticket(ticket: Ticket, origem: Option<String>) -> Card {
    let nome_nota = nome_base_sem_md(&ticket.file_path).to_string();
    let titulo = ticket
        .title
        .clone()
        .filter(|t| !t.is_empty())
        .unwrap_or_else(|| ticket.file_title.clone());
    Card {
        id: format!("ticket_{nome_nota}"),
        raw_text: format!("- [ ] [[{nome_nota}|{}]]", alias_do_card(&titulo)),
        title: titulo,
        key: ticket.key.clone(),
        description_lines: None,
        is_ticket: true,
        note_path: Some(nome_nota),
        ticket_data: Some(ticket),
        archived_from: origem,
    }
}

/// Coluna de destino da restauração: a de origem se ainda existir, senão a primeira do quadro
/// (`true` quando a origem foi apagada), e o nome de origem ou `Backlog` se o quadro não tem colunas.
fn coluna_de_restauracao(quadro: &Quadro, origem: Option<&str>) -> (String, bool) {
    if let Some(origem) = origem {
        let procurada = origem.to_lowercase();
        if let Some(coluna) = quadro
            .columns
            .iter()
            .find(|c| c.name.to_lowercase() == procurada)
        {
            return (coluna.name.clone(), false);
        }
        return match quadro.columns.first() {
            Some(primeira) => (primeira.name.clone(), true),
            None => (origem.to_string(), false),
        };
    }
    (
        quadro
            .columns
            .first()
            .map_or_else(|| "Backlog".to_string(), |c| c.name.clone()),
        false,
    )
}

pub(crate) fn erro_nao_arquivado(caminho_ticket: &str) -> ErroKanban {
    ErroKanban::Mensagem(format!(
        "O ticket \"{}\" não está arquivado neste quadro.",
        nome_base_sem_md(caminho_ticket)
    ))
}

impl ServicoKanban {
    /// Tira da coluna o card do ticket `alvo` (sem mexer na nota). Não faz nada se ele já saiu.
    pub(crate) fn tirar_ticket_das_colunas(
        &self,
        caminho_quadro: &str,
        alvo: &str,
    ) -> ResultadoKanban<()> {
        self.cofre().atualizar(caminho_quadro, |atual| {
            let Some(conteudo) = atual else {
                return Ok(None);
            };
            let mut quadro = analisar_quadro(conteudo, caminho_quadro);
            let resolvedor = self.cofre().resolvedor();
            let mut removido = false;
            for coluna in &mut quadro.columns {
                if let Some(pos) = coluna
                    .cards
                    .iter()
                    .position(|c| card_eh_ticket(c, &resolvedor, caminho_quadro, alvo))
                {
                    coluna.cards.remove(pos);
                    removido = true;
                    break;
                }
            }
            if removido {
                Ok(Some(serializar_quadro(&quadro)))
            } else {
                Ok(None)
            }
        })?;
        Ok(())
    }

    /// Arquiva um ticket: grava `arquivado: true`, a coluna de origem e a data na nota, registra no
    /// histórico e tira o card da coluna. O quadro não guarda o arquivado (`archiveTicket`, AIE-94).
    pub fn arquivar_ticket(
        &self,
        caminho_quadro: &str,
        caminho_ticket: &str,
        autor: &str,
        agora: &Agora,
    ) -> ResultadoKanban<ResultadoArquivamento> {
        self.migrar_arquivados_do_quadro(caminho_quadro, agora)?;
        let autor_efetivo = self.autor_atual(autor);
        let resolvedor = self.cofre().resolvedor();
        let alvo = CofreNotas::resolver_com_indice(&resolvedor, caminho_ticket, caminho_quadro);

        let conteudo = self.cofre().ler(caminho_quadro)?;
        let quadro = analisar_quadro(&conteudo, caminho_quadro);
        let encontrado = quadro.columns.iter().find_map(|coluna| {
            coluna
                .cards
                .iter()
                .find(|c| card_eh_ticket(c, &resolvedor, caminho_quadro, &alvo))
                .map(|card| (coluna.name.clone(), card.clone()))
        });

        let Some((coluna_inicial, card)) = encontrado else {
            if self.cofre().existe(&alvo) {
                let nota = analisar_ticket(&self.cofre().ler(&alvo)?, &alvo, agora);
                if nota.archived == Some(true) {
                    return Ok(ResultadoArquivamento {
                        archived: false,
                        column: nota.archived_from.unwrap_or_default(),
                    });
                }
            }
            return Err(ErroKanban::Mensagem(format!(
                "O ticket \"{}\" não está em nenhuma coluna deste quadro.",
                nome_base_sem_md(caminho_ticket)
            )));
        };

        let note_ref = card.note_path.as_deref().unwrap_or(caminho_ticket);
        let note_file = CofreNotas::resolver_com_indice(&resolvedor, note_ref, caminho_quadro);

        // Nota do ticket primeiro: se falhar ao gravar, o quadro permanece como estava.
        if self.cofre().existe(&note_file) {
            self.atualizar_nota_ticket(&note_file, agora, |ticket| {
                ticket.archived = Some(true);
                ticket.archived_from = Some(coluna_inicial.clone());
                ticket.archived_at = Some(agora.iso.clone());
                registrar_atividade(
                    ticket,
                    &autor_efetivo,
                    &format!("arquivou o ticket (coluna \"{coluna_inicial}\")"),
                    agora,
                );
                Ok(true)
            })?;
        } else {
            // Link sem nota: cria a nota para que nada se perca ao tirar o card do quadro.
            self.criar_nota_arquivada(
                caminho_quadro,
                Some(&note_file),
                &card,
                &coluna_inicial,
                agora,
            )?;
        }

        self.tirar_ticket_das_colunas(caminho_quadro, &alvo)?;
        Ok(ResultadoArquivamento {
            archived: true,
            column: coluna_inicial,
        })
    }

    /// Restaura um ticket arquivado para a coluna de origem (ou a primeira coluna), limpa os campos de
    /// arquivamento da nota, ajusta o status e devolve o card ao fim da coluna (`restoreTicket`).
    pub fn restaurar_ticket(
        &self,
        caminho_quadro: &str,
        caminho_ticket: &str,
        autor: &str,
        agora: &Agora,
    ) -> ResultadoKanban<ResultadoRestauracao> {
        self.migrar_arquivados_do_quadro(caminho_quadro, agora)?;
        let autor_efetivo = self.autor_atual(autor);
        let resolvedor = self.cofre().resolvedor();
        let alvo = CofreNotas::resolver_com_indice(&resolvedor, caminho_ticket, caminho_quadro);

        if !self.cofre().existe(&alvo) {
            return Err(erro_nao_arquivado(caminho_ticket));
        }
        let nota = analisar_ticket(&self.cofre().ler(&alvo)?, &alvo, agora);
        if nota.archived != Some(true) {
            return Err(erro_nao_arquivado(caminho_ticket));
        }
        let origem = nota.archived_from.clone().filter(|o| !o.trim().is_empty());

        let quadro = analisar_quadro(&self.cofre().ler(caminho_quadro)?, caminho_quadro);
        let (destino, fallback) = coluna_de_restauracao(&quadro, origem.as_deref());

        let restaurado = self.atualizar_nota_ticket(&alvo, agora, |ticket| {
            ticket.archived = None;
            ticket.archived_from = None;
            ticket.archived_at = None;
            if ticket.status.to_lowercase() != destino.to_lowercase() {
                ticket.status = destino.clone();
            }
            let acao = if fallback {
                format!(
                    "restaurou o ticket para \"{destino}\" (a coluna \"{}\" não existe mais)",
                    origem.as_deref().unwrap_or("")
                )
            } else {
                format!("restaurou o ticket em \"{destino}\"")
            };
            registrar_atividade(ticket, &autor_efetivo, &acao, agora);
            Ok(true)
        })?;

        self.cofre().atualizar(caminho_quadro, |atual| {
            let Some(conteudo) = atual else {
                return Ok(None);
            };
            let mut quadro = analisar_quadro(conteudo, caminho_quadro);
            let resolvedor = self.cofre().resolvedor();
            let ja_esta = quadro.columns.iter().any(|coluna| {
                coluna
                    .cards
                    .iter()
                    .any(|c| card_eh_ticket(c, &resolvedor, caminho_quadro, &alvo))
            });
            if ja_esta {
                return Ok(None);
            }
            adicionar_card(
                &mut quadro,
                &destino,
                card_de_ticket(restaurado.clone(), None),
                Posicao::Fim,
            );
            Ok(Some(quadro.raw_content))
        })?;

        Ok(ResultadoRestauracao {
            column: destino,
            fallback,
        })
    }

    /// Liga ou desliga a marca de coluna de conclusão (`kanban-done-columns`) e retorna as colunas de conclusão (`setDoneColumn`).
    pub fn definir_coluna_concluida_do_quadro(
        &self,
        caminho_quadro: &str,
        coluna: &str,
        concluida: bool,
    ) -> ResultadoKanban<Vec<String>> {
        let mut erro_interno: Option<ErroKanban> = None;
        let mut colunas_concluidas: Option<Vec<String>> = None;

        self.cofre().atualizar(caminho_quadro, |atual| {
            erro_interno = None;
            colunas_concluidas = None;

            let Some(conteudo) = atual else {
                erro_interno = Some(ErroKanban::Mensagem(format!(
                    "Arquivo não encontrado: {caminho_quadro}"
                )));
                return Ok(None);
            };
            let mut quadro = analisar_quadro(conteudo, caminho_quadro);
            let alvo = coluna.trim().to_lowercase();
            let Some(col) = quadro
                .columns
                .iter()
                .find(|c| c.name.to_lowercase() == alvo)
            else {
                erro_interno = Some(ErroKanban::Mensagem(format!(
                    "Coluna \"{coluna}\" não encontrada."
                )));
                return Ok(None);
            };

            let nome_real = col.name.clone();
            let ja_concluida = col.done.unwrap_or(false);
            let alterou = if ja_concluida != concluida {
                definir_coluna_concluida(&mut quadro, &nome_real, concluida);
                true
            } else {
                false
            };

            colunas_concluidas = Some(
                quadro
                    .columns
                    .iter()
                    .filter(|c| c.done.unwrap_or(false))
                    .map(|c| c.name.clone())
                    .collect(),
            );

            if alterou {
                Ok(Some(quadro.raw_content))
            } else {
                Ok(None)
            }
        })?;

        if let Some(erro) = erro_interno {
            return Err(erro);
        }

        colunas_concluidas.ok_or_else(|| {
            ErroKanban::Mensagem(format!("Arquivo não encontrado: {caminho_quadro}"))
        })
    }

    /// Converte um card legado de texto simples em uma nota completa de ticket (`convertCard`).
    pub fn converter_card(
        &self,
        caminho_quadro: &str,
        coluna: &str,
        titulo_card: &str,
        autor: &str,
        agora: &Agora,
    ) -> ResultadoKanban<Ticket> {
        let mut erro_interno: Option<ErroKanban> = None;
        let mut descricao_inicial = String::new();

        self.cofre().atualizar(caminho_quadro, |atual| {
            erro_interno = None;

            let Some(conteudo) = atual else {
                erro_interno = Some(ErroKanban::Mensagem(format!(
                    "Arquivo não encontrado: {caminho_quadro}"
                )));
                return Ok(None);
            };
            let mut quadro = analisar_quadro(conteudo, caminho_quadro);

            let Some(col_idx) = quadro
                .columns
                .iter()
                .position(|c| c.name.to_lowercase() == coluna.to_lowercase())
            else {
                erro_interno = Some(ErroKanban::Mensagem(format!(
                    "Coluna \"{coluna}\" não encontrada."
                )));
                return Ok(None);
            };

            let Some(card_idx) = quadro.columns[col_idx]
                .cards
                .iter()
                .position(|c| c.title == titulo_card || c.raw_text.contains(titulo_card))
            else {
                erro_interno = Some(ErroKanban::Mensagem(format!(
                    "Card \"{titulo_card}\" não encontrado na coluna \"{coluna}\"."
                )));
                return Ok(None);
            };

            // Falha antes de remover o card legado: chave em conflito não pode perder o card.
            if let Err(erro) = self.reivindicar_chave_do_quadro(&quadro) {
                erro_interno = Some(erro);
                return Ok(None);
            }

            let card_removido = quadro.columns[col_idx].cards.remove(card_idx);
            descricao_inicial = card_removido
                .description_lines
                .as_ref()
                .map(|linhas| {
                    linhas
                        .iter()
                        .map(|l| l.trim())
                        .filter(|l| !l.is_empty())
                        .collect::<Vec<_>>()
                        .join("\n\n")
                })
                .unwrap_or_default();

            Ok(Some(serializar_quadro(&quadro)))
        })?;

        if let Some(erro) = erro_interno {
            return Err(erro);
        }

        let criado = self.criar_ticket(
            caminho_quadro,
            coluna,
            titulo_card,
            OpcoesNovoTicket {
                description: Some(descricao_inicial),
                ..Default::default()
            },
            autor,
            agora,
        )?;
        Ok(criado.ticket)
    }
}
