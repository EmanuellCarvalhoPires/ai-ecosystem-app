//! Operações usadas pela tela Kanban do app.

use crate::quadro::{analisar_quadro, definir_coluna_concluida, mover_card, serializar_quadro};
use crate::servico::{AlteracoesTicket, ErroKanban, ResultadoKanban, ServicoKanban};
use crate::ticket::{registrar_atividade, Agora};
use crate::tipos::{DatasTicket, Quadro};

/// Mensagem devolvida quando o card arrastado já não está no quadro.
pub(crate) const ERRO_CARD_SUMIU: &str = "O card não está mais neste quadro. Recarregue o quadro.";

/// Posição de um card no quadro: nome da coluna e índice dentro dela.
fn posicao_do_card(quadro: &Quadro, id_card: &str) -> Option<(String, usize)> {
    quadro.columns.iter().find_map(|coluna| {
        coluna
            .cards
            .iter()
            .position(|c| c.id == id_card)
            .map(|indice| (coluna.name.clone(), indice))
    })
}

impl ServicoKanban {
    /// Move um card para a coluna e a posição pedidas pela tela, atualizando o status da nota
    /// quando o card é um ticket que troca de coluna. Devolve o quadro relido.
    pub fn mover_card_para(
        &self,
        caminho_quadro: &str,
        id_card: &str,
        coluna_destino: &str,
        indice_destino: usize,
        autor: &str,
        agora: &Agora,
    ) -> ResultadoKanban<Quadro> {
        let conteudo = self.cofre().ler(caminho_quadro)?;
        let quadro = analisar_quadro(&conteudo, caminho_quadro);

        let Some((coluna_atual, card)) = quadro.columns.iter().find_map(|coluna| {
            coluna
                .cards
                .iter()
                .find(|c| c.id == id_card)
                .map(|card| (coluna.name.clone(), card.clone()))
        }) else {
            return Err(ErroKanban::Mensagem(ERRO_CARD_SUMIU.into()));
        };

        let destino_minusculo = coluna_destino.to_lowercase();
        let Some(nome_real_destino) = quadro
            .columns
            .iter()
            .find(|c| c.name.to_lowercase() == destino_minusculo)
            .map(|c| c.name.clone())
        else {
            return Err(ErroKanban::Mensagem(format!(
                "A coluna \"{coluna_destino}\" não existe no quadro."
            )));
        };

        if card.is_ticket {
            if let Some(np) = card.note_path.as_deref() {
                if coluna_atual.to_lowercase() != nome_real_destino.to_lowercase() {
                    self.editar_ticket(
                        np,
                        caminho_quadro,
                        AlteracoesTicket {
                            status: Some(nome_real_destino.clone()),
                            ..Default::default()
                        },
                        autor,
                        agora,
                    )?;
                }
            }
        }

        let mut sumiu = false;
        self.cofre().atualizar(caminho_quadro, |atual| {
            sumiu = false;
            let Some(texto) = atual else {
                return Ok(None);
            };
            let mut q = analisar_quadro(texto, caminho_quadro);
            let Some((coluna_card, indice_card)) = posicao_do_card(&q, id_card) else {
                sumiu = true;
                return Ok(None);
            };

            let destino_atual = nome_real_destino.to_lowercase();
            if coluna_card.to_lowercase() == destino_atual {
                let tamanho_sem_ele = q
                    .columns
                    .iter()
                    .find(|c| c.name.to_lowercase() == destino_atual)
                    .map_or(0, |c| c.cards.len().saturating_sub(1));
                if indice_card == indice_destino.min(tamanho_sem_ele) {
                    return Ok(None);
                }
            }

            if mover_card(
                &mut q,
                &coluna_card,
                indice_card,
                &nome_real_destino,
                indice_destino,
            )
            .is_none()
            {
                return Ok(None);
            }
            Ok(Some(serializar_quadro(&q)))
        })?;

        if sumiu {
            return Err(ErroKanban::Mensagem(ERRO_CARD_SUMIU.into()));
        }

        self.obter_quadro_com_agora(caminho_quadro, agora)
    }
}

/// Mensagem devolvida quando a coluna pedida não existe.
pub(crate) fn erro_coluna(nome: &str) -> ErroKanban {
    ErroKanban::Mensagem(format!("A coluna \"{nome}\" não existe no quadro."))
}

/// Relê o quadro, aplica `alterar` e grava só se a função devolver `Ok(true)`.
/// A leitura e a gravação acontecem juntas (releitura em caso de edição concorrente).
pub(crate) fn modificar_quadro<F>(
    servico: &ServicoKanban,
    caminho_quadro: &str,
    agora: &Agora,
    mut alterar: F,
) -> ResultadoKanban<Quadro>
where
    F: FnMut(&mut Quadro) -> Result<bool, ErroKanban>,
{
    let mut erro: Option<ErroKanban> = None;
    servico.cofre().atualizar(caminho_quadro, |atual| {
        erro = None;
        let Some(texto) = atual else {
            erro = Some(ErroKanban::Mensagem(format!(
                "Arquivo não encontrado: {caminho_quadro}"
            )));
            return Ok(None);
        };
        let mut q = analisar_quadro(texto, caminho_quadro);
        match alterar(&mut q) {
            Ok(true) => Ok(Some(serializar_quadro(&q))),
            Ok(false) => Ok(None),
            Err(e) => {
                erro = Some(e);
                Ok(None)
            }
        }
    })?;
    if let Some(e) = erro {
        return Err(e);
    }
    servico.obter_quadro_com_agora(caminho_quadro, agora)
}

impl ServicoKanban {
    /// Arquiva um card: o ticket vira nota arquivada (`arquivado: true`, coluna de origem e data) e o
    /// card simples vira uma nota de ticket arquivada. Em ambos os casos o card sai do quadro, que
    /// não guarda mais a seção Arquivados (AIE-94).
    pub fn arquivar_card_do_quadro(
        &self,
        caminho_quadro: &str,
        id_card: &str,
        agora: &Agora,
    ) -> ResultadoKanban<Quadro> {
        let conteudo = self.cofre().ler(caminho_quadro)?;
        let quadro = analisar_quadro(&conteudo, caminho_quadro);
        let Some((coluna, card)) = quadro.columns.iter().find_map(|coluna| {
            coluna
                .cards
                .iter()
                .find(|c| c.id == id_card)
                .map(|card| (coluna.name.clone(), card.clone()))
        }) else {
            return Err(ErroKanban::Mensagem(ERRO_CARD_SUMIU.into()));
        };

        if card.is_ticket {
            if let Some(np) = card.note_path.as_deref().filter(|s| !s.is_empty()) {
                self.arquivar_ticket(caminho_quadro, np, "", agora)?;
                return self.obter_quadro_com_agora(caminho_quadro, agora);
            }
        }

        self.migrar_arquivados_do_quadro(caminho_quadro, agora)?;
        self.criar_nota_arquivada(caminho_quadro, None, &card, &coluna, agora)?;
        modificar_quadro(self, caminho_quadro, agora, |q| {
            let Some((coluna, indice)) = posicao_do_card(q, id_card) else {
                return Ok(false);
            };
            let Some(col) = q
                .columns
                .iter_mut()
                .find(|c| c.name.to_lowercase() == coluna.to_lowercase())
            else {
                return Ok(false);
            };
            col.cards.remove(indice);
            Ok(true)
        })
    }

    /// Devolve um card arquivado (pelo índice na lista de `listar_arquivados`) à coluna de origem.
    pub fn restaurar_card_do_quadro(
        &self,
        caminho_quadro: &str,
        indice_arquivado: usize,
        agora: &Agora,
    ) -> ResultadoKanban<Quadro> {
        let arquivados = self.listar_arquivados(caminho_quadro, agora)?;
        let Some(caminho_ticket) = arquivados
            .get(indice_arquivado)
            .and_then(|c| c.ticket_data.as_ref().map(|t| t.file_path.clone()))
        else {
            return Err(ErroKanban::Mensagem(ERRO_CARD_SUMIU.into()));
        };
        self.restaurar_ticket(caminho_quadro, &caminho_ticket, "", agora)?;
        self.obter_quadro_com_agora(caminho_quadro, agora)
    }

    /// Marca ou desmarca a conclusão de um card no quadro (no ticket grava `dates.completed` e histórico;
    /// em card simples alterna `- [ ]` / `- [x]`). Devolve o quadro relido.
    pub fn definir_conclusao_do_card(
        &self,
        caminho_quadro: &str,
        id_card: &str,
        concluido: bool,
        autor: &str,
        agora: &Agora,
    ) -> ResultadoKanban<Quadro> {
        let conteudo = self.cofre().ler(caminho_quadro)?;
        let quadro = analisar_quadro(&conteudo, caminho_quadro);
        let Some((_, card)) = quadro.columns.iter().find_map(|c| {
            c.cards
                .iter()
                .find(|card| card.id == id_card)
                .map(|card| (c.name.clone(), card.clone()))
        }) else {
            return Err(ErroKanban::Mensagem(ERRO_CARD_SUMIU.into()));
        };

        if card.is_ticket {
            if let Some(np) = card.note_path.as_deref().filter(|s| !s.is_empty()) {
                let caminho_ticket = self.cofre().resolver(np, caminho_quadro);
                let autor_efetivo = self.autor_atual(autor);
                self.atualizar_nota_ticket(&caminho_ticket, agora, |ticket| {
                    let dates = ticket.dates.get_or_insert_with(DatasTicket::default);
                    if dates.completed == Some(concluido) {
                        return Ok(false);
                    }
                    dates.completed = Some(concluido);
                    registrar_atividade(
                        ticket,
                        &autor_efetivo,
                        if concluido {
                            "marcou o ticket como concluído"
                        } else {
                            "desmarcou a conclusão do ticket"
                        },
                        agora,
                    );
                    Ok(true)
                })?;
                return self.obter_quadro_com_agora(caminho_quadro, agora);
            }
        }

        modificar_quadro(self, caminho_quadro, agora, |q| {
            let Some((col, idx)) = posicao_do_card(q, id_card) else {
                return Err(ErroKanban::Mensagem(ERRO_CARD_SUMIU.into()));
            };
            let Some(col_mut) = q
                .columns
                .iter_mut()
                .find(|c| c.name.to_lowercase() == col.to_lowercase())
            else {
                return Ok(false);
            };
            let c = &mut col_mut.cards[idx];
            let marca = if concluido { "x" } else { " " };
            let mut linhas = c.raw_text.lines();
            let _primeira = linhas.next().unwrap_or("");
            let resto: Vec<&str> = linhas.collect();
            let mut novo_raw = format!("- [{marca}] {}", c.title);
            if !resto.is_empty() {
                novo_raw.push('\n');
                novo_raw.push_str(&resto.join("\n"));
            }
            if c.raw_text == novo_raw {
                return Ok(false);
            }
            c.raw_text = novo_raw;
            Ok(true)
        })
    }

    /// Liga ou desliga a marca de coluna concluída.
    pub fn definir_coluna_concluida_no_quadro(
        &self,
        caminho_quadro: &str,
        nome: &str,
        concluida: bool,
        agora: &Agora,
    ) -> ResultadoKanban<Quadro> {
        modificar_quadro(self, caminho_quadro, agora, |q| {
            let atual = q
                .columns
                .iter()
                .find(|c| c.name.to_lowercase() == nome.to_lowercase())
                .ok_or_else(|| erro_coluna(nome))?;
            if atual.done.unwrap_or(false) == concluida {
                return Ok(false);
            }
            Ok(definir_coluna_concluida(q, nome, concluida))
        })
    }
}
