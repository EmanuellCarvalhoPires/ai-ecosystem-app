//! Vínculos de tickets com outros tickets, notas comuns, quadros Kanban e logs do AI Log Manager.

use crate::servico::{eh_conteudo_de_quadro, ErroKanban, ResultadoKanban, ServicoKanban};
use crate::ticket::{
    analisar_ticket, eh_conteudo_de_log, registrar_atividade, rotulo_tipo_vinculo_pt, Agora,
};
use crate::tipos::{Ticket, TipoVinculo, VinculoNota, VinculoTicket};

fn nome_base(caminho: &str) -> &str {
    caminho.rsplit(['/', '\\']).next().unwrap_or(caminho)
}

fn sem_extensao_md(texto: &str) -> &str {
    texto.strip_suffix(".md").unwrap_or(texto)
}

fn rotulo_ticket_para_atividade(ticket: &Ticket) -> &str {
    ticket
        .key
        .as_deref()
        .filter(|s| !s.is_empty())
        .or_else(|| ticket.title.as_deref().filter(|s| !s.is_empty()))
        .unwrap_or(&ticket.file_title)
}

impl ServicoKanban {
    /// Vincula dois tickets gravando o tipo na origem e o tipo inverso no destino, um arquivo de cada vez (`linkTickets`).
    pub fn vincular_tickets(
        &self,
        caminho_origem: &str,
        caminho_destino: &str,
        tipo: TipoVinculo,
        autor: &str,
        agora: &Agora,
    ) -> ResultadoKanban<Ticket> {
        if caminho_origem == caminho_destino {
            return Err(ErroKanban::Mensagem(
                "Um ticket não pode ser vinculado a ele mesmo.".to_string(),
            ));
        }

        let origem_inicial_txt = self.cofre().ler(caminho_origem)?;
        let destino_inicial_txt = self.cofre().ler(caminho_destino)?;
        let origem_inicial = analisar_ticket(&origem_inicial_txt, caminho_origem, agora);
        let destino_inicial = analisar_ticket(&destino_inicial_txt, caminho_destino, agora);

        if origem_inicial.file_path == destino_inicial.file_path {
            return Err(ErroKanban::Mensagem(
                "Um ticket não pode ser vinculado a ele mesmo.".to_string(),
            ));
        }

        let autor_efetivo = self.autor_atual(autor);
        let alvo_file_title = destino_inicial.file_title.clone();
        let alvo_rotulo = rotulo_ticket_para_atividade(&destino_inicial).to_string();

        let mut origem_salva = self.atualizar_nota_ticket(caminho_origem, agora, |source| {
            source.links.retain(|l| l.target != alvo_file_title);
            source.links.push(VinculoTicket {
                tipo,
                target: alvo_file_title.clone(),
                target_path: None,
                target_key: None,
                target_title: None,
                target_status: None,
                target_completed: None,
            });
            registrar_atividade(
                source,
                &autor_efetivo,
                &format!("vinculou: {} {}", rotulo_tipo_vinculo_pt(tipo), alvo_rotulo),
                agora,
            );
            Ok(true)
        })?;

        let origem_file_title = origem_salva.file_title.clone();
        let origem_rotulo = rotulo_ticket_para_atividade(&origem_salva).to_string();
        let tipo_inverso = tipo.inverso();

        self.atualizar_nota_ticket(caminho_destino, agora, |target| {
            target.links.retain(|l| l.target != origem_file_title);
            target.links.push(VinculoTicket {
                tipo: tipo_inverso,
                target: origem_file_title.clone(),
                target_path: None,
                target_key: None,
                target_title: None,
                target_status: None,
                target_completed: None,
            });
            registrar_atividade(
                target,
                &autor_efetivo,
                &format!(
                    "vinculou: {} {}",
                    rotulo_tipo_vinculo_pt(tipo_inverso),
                    origem_rotulo
                ),
                agora,
            );
            Ok(true)
        })?;

        self.resolver_referencias_com_agora(&mut origem_salva, agora);
        Ok(origem_salva)
    }

    /// Remove o vínculo entre dois tickets nos dois lados (`unlinkTickets`).
    pub fn desvincular_tickets(
        &self,
        caminho_origem: &str,
        caminho_destino: &str,
        autor: &str,
        agora: &Agora,
    ) -> ResultadoKanban<Ticket> {
        let resolvido = self.cofre().resolver(caminho_destino, caminho_origem);
        let titulo_destino = sem_extensao_md(nome_base(&resolvido)).to_string();
        let autor_efetivo = self.autor_atual(autor);

        let mut origem_salva = self.atualizar_nota_ticket(caminho_origem, agora, |source| {
            let antes = source.links.len();
            source.links.retain(|l| l.target != titulo_destino);
            if source.links.len() != antes {
                registrar_atividade(
                    source,
                    &autor_efetivo,
                    &format!("removeu o vínculo com {titulo_destino}"),
                    agora,
                );
                Ok(true)
            } else {
                Ok(false)
            }
        })?;

        let origem_file_title = origem_salva.file_title.clone();
        if self.cofre().existe(caminho_destino) {
            let _ = self.atualizar_nota_ticket(caminho_destino, agora, |target| {
                let antes = target.links.len();
                target.links.retain(|l| l.target != origem_file_title);
                if target.links.len() != antes {
                    registrar_atividade(
                        target,
                        &autor_efetivo,
                        &format!("removeu o vínculo com {origem_file_title}"),
                        agora,
                    );
                    Ok(true)
                } else {
                    Ok(false)
                }
            });
        }

        self.resolver_referencias_com_agora(&mut origem_salva, agora);
        Ok(origem_salva)
    }

    /// Vincula uma nota comum do cofre ao ticket (armazena o caminho sem `.md`, evitando duplicatas) (`linkNote`).
    pub fn vincular_nota(
        &self,
        caminho_ticket: &str,
        caminho_nota: &str,
        autor: &str,
        agora: &Agora,
    ) -> ResultadoKanban<Ticket> {
        let link = sem_extensao_md(caminho_nota).to_string();
        let autor_efetivo = self.autor_atual(autor);

        self.atualizar_nota_ticket(caminho_ticket, agora, |ticket| {
            if !link.is_empty() && !ticket.notes.iter().any(|n| n.link == link) {
                ticket.notes.push(VinculoNota {
                    link: link.clone(),
                    path: None,
                });
                registrar_atividade(
                    ticket,
                    &autor_efetivo,
                    &format!("vinculou a nota \"{}\"", nome_base(&link)),
                    agora,
                );
                Ok(true)
            } else {
                Ok(false)
            }
        })
    }

    /// Remove o vínculo de uma nota comum de um ticket (`unlinkNote`).
    pub fn desvincular_nota(
        &self,
        caminho_ticket: &str,
        link: &str,
        autor: &str,
        agora: &Agora,
    ) -> ResultadoKanban<Ticket> {
        let limpo = sem_extensao_md(link).to_string();
        let autor_efetivo = self.autor_atual(autor);

        self.atualizar_nota_ticket(caminho_ticket, agora, |ticket| {
            let antes = ticket.notes.len();
            ticket.notes.retain(|n| n.link != limpo && n.link != link);
            if ticket.notes.len() != antes {
                registrar_atividade(
                    ticket,
                    &autor_efetivo,
                    &format!("removeu o vínculo com a nota \"{}\"", nome_base(&limpo)),
                    agora,
                );
                Ok(true)
            } else {
                Ok(false)
            }
        })
    }

    /// Vincula um quadro Kanban ao ticket após validar que a nota é um quadro (`linkKanban`).
    pub fn vincular_kanban(
        &self,
        caminho_ticket: &str,
        caminho_quadro: &str,
        autor: &str,
        agora: &Agora,
    ) -> ResultadoKanban<Ticket> {
        let resolvido = if caminho_quadro.ends_with(".md") {
            caminho_quadro.to_string()
        } else {
            format!("{caminho_quadro}.md")
        };

        let eh_quadro = self.cofre().existe(&resolvido)
            && self
                .cofre()
                .ler(&resolvido)
                .is_ok_and(|c| eh_conteudo_de_quadro(&c));
        if !eh_quadro {
            return Err(ErroKanban::Mensagem(format!(
                "\"{caminho_quadro}\" não é um quadro Kanban."
            )));
        }

        let link = sem_extensao_md(&resolvido).to_string();
        let autor_efetivo = self.autor_atual(autor);

        self.atualizar_nota_ticket(caminho_ticket, agora, |ticket| {
            if !ticket.kanbans.iter().any(|k| k.link == link) {
                ticket.kanbans.push(VinculoNota {
                    link: link.clone(),
                    path: None,
                });
                registrar_atividade(
                    ticket,
                    &autor_efetivo,
                    &format!("vinculou o Kanban \"{}\"", nome_base(&link)),
                    agora,
                );
                Ok(true)
            } else {
                Ok(false)
            }
        })
    }

    /// Remove o vínculo de um quadro Kanban de um ticket (`unlinkKanban`).
    pub fn desvincular_kanban(
        &self,
        caminho_ticket: &str,
        link: &str,
        autor: &str,
        agora: &Agora,
    ) -> ResultadoKanban<Ticket> {
        let limpo = sem_extensao_md(link).to_string();
        let autor_efetivo = self.autor_atual(autor);

        self.atualizar_nota_ticket(caminho_ticket, agora, |ticket| {
            let antes = ticket.kanbans.len();
            ticket.kanbans.retain(|k| k.link != limpo && k.link != link);
            if ticket.kanbans.len() != antes {
                registrar_atividade(
                    ticket,
                    &autor_efetivo,
                    &format!("removeu o vínculo com o Kanban \"{}\"", nome_base(&limpo)),
                    agora,
                );
                Ok(true)
            } else {
                Ok(false)
            }
        })
    }

    /// Vincula um log do AI Log Manager ao ticket após validar que a nota possui a tag `log` (`linkLog`).
    pub fn vincular_log(
        &self,
        caminho_ticket: &str,
        caminho_log: &str,
        autor: &str,
        agora: &Agora,
    ) -> ResultadoKanban<Ticket> {
        let resolvido = if caminho_log.ends_with(".md") {
            caminho_log.to_string()
        } else {
            format!("{caminho_log}.md")
        };

        let eh_log = self.cofre().existe(&resolvido)
            && self
                .cofre()
                .ler(&resolvido)
                .is_ok_and(|c| eh_conteudo_de_log(&c));
        if !eh_log {
            return Err(ErroKanban::Mensagem(format!(
                "\"{caminho_log}\" não é um log do AI Log Manager (nota com a tag log)."
            )));
        }

        let link = sem_extensao_md(&resolvido).to_string();
        let autor_efetivo = self.autor_atual(autor);

        self.atualizar_nota_ticket(caminho_ticket, agora, |ticket| {
            if !ticket.logs.iter().any(|l| l.link == link) {
                ticket.logs.push(VinculoNota {
                    link: link.clone(),
                    path: None,
                });
                registrar_atividade(
                    ticket,
                    &autor_efetivo,
                    &format!("vinculou o log \"{}\"", nome_base(&link)),
                    agora,
                );
                Ok(true)
            } else {
                Ok(false)
            }
        })
    }

    /// Remove o vínculo de um log de conversa de um ticket (`unlinkLog`).
    pub fn desvincular_log(
        &self,
        caminho_ticket: &str,
        link: &str,
        autor: &str,
        agora: &Agora,
    ) -> ResultadoKanban<Ticket> {
        let limpo = sem_extensao_md(link).to_string();
        let autor_efetivo = self.autor_atual(autor);

        self.atualizar_nota_ticket(caminho_ticket, agora, |ticket| {
            let antes = ticket.logs.len();
            ticket.logs.retain(|l| l.link != limpo && l.link != link);
            if ticket.logs.len() != antes {
                registrar_atividade(
                    ticket,
                    &autor_efetivo,
                    &format!("removeu o vínculo com o log \"{}\"", nome_base(&limpo)),
                    agora,
                );
                Ok(true)
            } else {
                Ok(false)
            }
        })
    }
}
