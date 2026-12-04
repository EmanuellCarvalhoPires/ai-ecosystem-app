//! Operações de escrita em comentários e checklists de tickets do Kanban.

use crate::servico::{ErroKanban, ResultadoKanban, ServicoKanban};
use crate::ticket::{adicionar_comentario, registrar_atividade, Agora};
use crate::tipos::{ItemChecklist, Ticket};

/// Ações aceitas ao manipular itens do checklist de um ticket (`manageChecklist`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AcaoChecklist {
    Add,
    Toggle,
    Remove,
    Clear,
}

impl AcaoChecklist {
    /// Converte o texto da ação (`"add"`, `"toggle"`, `"remove"`, `"clear"`) para `AcaoChecklist`.
    pub fn parse(acao: &str) -> ResultadoKanban<Self> {
        match acao.trim().to_ascii_lowercase().as_str() {
            "add" => Ok(Self::Add),
            "toggle" => Ok(Self::Toggle),
            "remove" => Ok(Self::Remove),
            "clear" => Ok(Self::Clear),
            _ => Err(ErroKanban::Mensagem(format!(
                "Ação de checklist inválida: \"{acao}\". Use: add, toggle, remove, clear."
            ))),
        }
    }
}

/// Referência ao item alvo de uma operação de checklist: texto ou índice numérico (0-based).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AlvoChecklist<'a> {
    Texto(&'a str),
    Indice(usize),
    IndiceInvalido,
}

impl<'a> AlvoChecklist<'a> {
    /// Decide entre índice numérico ou texto seguindo exatamente a regra de `kanban-module.ts`:
    /// `isNaN(Number(item)) ? String(item) : Number(item)`.
    pub fn de_entrada_mcp(raw: &'a str) -> Self {
        let limpo = raw.trim();
        if limpo.is_empty() {
            return Self::Indice(0);
        }
        if let Ok(num) = limpo.parse::<f64>() {
            if num.is_nan() {
                return Self::Texto(raw);
            }
            if num.is_finite() && num >= 0.0 && num.fract() == 0.0 && num <= usize::MAX as f64 {
                return Self::Indice(num as usize);
            }
            return Self::IndiceInvalido;
        }
        Self::Texto(raw)
    }
}

impl ServicoKanban {
    /// Adiciona um comentário ao ticket e registra a atividade no início do histórico (`addComment`).
    pub fn adicionar_comentario_ao_ticket(
        &self,
        caminho_ticket: &str,
        autor: &str,
        conteudo: &str,
        agora: &Agora,
    ) -> ResultadoKanban<Ticket> {
        let autor_efetivo = self.autor_atual(autor);
        self.atualizar_nota_ticket(caminho_ticket, agora, |ticket| {
            adicionar_comentario(ticket, &autor_efetivo, conteudo, agora);
            Ok(true)
        })
    }

    /// Adiciona, alterna ou remove um item do checklist de um ticket e registra atividade (`manageChecklist`).
    pub fn gerenciar_checklist(
        &self,
        caminho_ticket: &str,
        acao: AcaoChecklist,
        item: AlvoChecklist<'_>,
        autor: &str,
        agora: &Agora,
    ) -> ResultadoKanban<Ticket> {
        let autor_efetivo = self.autor_atual(autor);
        self.atualizar_nota_ticket(caminho_ticket, agora, |ticket| {
            let alterado = match acao {
                AcaoChecklist::Add => {
                    if let AlvoChecklist::Texto(texto) = item {
                        let limpo = texto.trim();
                        ticket.checklists.push(ItemChecklist {
                            id: format!("chk_{}", agora.ms),
                            text: limpo.to_string(),
                            completed: false,
                        });
                        registrar_atividade(
                            ticket,
                            &autor_efetivo,
                            &format!("adicionou tarefa ao checklist: \"{limpo}\""),
                            agora,
                        );
                        true
                    } else {
                        false
                    }
                }
                AcaoChecklist::Toggle => {
                    let indice = resolver_indice_checklist(&ticket.checklists, item);
                    if let Some(idx) = indice {
                        ticket.checklists[idx].completed = !ticket.checklists[idx].completed;
                        let estado = if ticket.checklists[idx].completed {
                            "marcou como concluída"
                        } else {
                            "desmarcou"
                        };
                        let texto_item = ticket.checklists[idx].text.clone();
                        registrar_atividade(
                            ticket,
                            &autor_efetivo,
                            &format!("{estado}: \"{texto_item}\""),
                            agora,
                        );
                        true
                    } else {
                        false
                    }
                }
                AcaoChecklist::Remove => {
                    let indice = resolver_indice_checklist(&ticket.checklists, item);
                    if let Some(idx) = indice {
                        let removido = ticket.checklists.remove(idx);
                        registrar_atividade(
                            ticket,
                            &autor_efetivo,
                            &format!("removeu tarefa do checklist: \"{}\"", removido.text),
                            agora,
                        );
                        true
                    } else {
                        false
                    }
                }
                AcaoChecklist::Clear => {
                    ticket.checklists.clear();
                    registrar_atividade(ticket, &autor_efetivo, "removeu o checklist", agora);
                    true
                }
            };
            Ok(alterado)
        })
    }

    /// Renomeia um item do checklist pelo índice (0-based) e registra no histórico (`renameChecklistItem`).
    pub fn renomear_item_do_checklist(
        &self,
        caminho_ticket: &str,
        indice: usize,
        texto: &str,
        autor: &str,
        agora: &Agora,
    ) -> ResultadoKanban<Ticket> {
        let novo_texto = texto.trim();
        if novo_texto.is_empty() {
            return Err(ErroKanban::Mensagem("Informe o texto do item.".into()));
        }
        let autor_efetivo = self.autor_atual(autor);
        self.atualizar_nota_ticket(caminho_ticket, agora, |ticket| {
            let Some(item) = ticket.checklists.get_mut(indice) else {
                return Ok(false);
            };
            if item.text == novo_texto {
                return Ok(false);
            }
            let antigo = item.text.clone();
            item.text = novo_texto.to_string();
            registrar_atividade(
                ticket,
                &autor_efetivo,
                &format!("renomeou tarefa do checklist: \"{antigo}\" para \"{novo_texto}\""),
                agora,
            );
            Ok(true)
        })
    }
}

fn resolver_indice_checklist(
    checklist: &[ItemChecklist],
    alvo: AlvoChecklist<'_>,
) -> Option<usize> {
    match alvo {
        AlvoChecklist::Indice(idx) => (idx < checklist.len()).then_some(idx),
        AlvoChecklist::Texto(texto) => checklist.iter().position(|c| c.text == texto),
        AlvoChecklist::IndiceInvalido => None,
    }
}
