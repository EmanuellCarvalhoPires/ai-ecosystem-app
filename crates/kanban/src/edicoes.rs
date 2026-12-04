//! Edições finas em tickets: comentários (editar/excluir), remoção de anexos e campos do ticket.

use std::collections::BTreeMap;

use serde::Deserialize;
use serde_json::{Map, Value};

use crate::servico::{ErroKanban, ResultadoKanban, ServicoKanban};
use crate::ticket::{analisar_ticket, registrar_atividade, Agora};
use crate::tipos::{DatasTicket, Ticket, PASTA_ANEXOS};

/// Conjunto parcial de campos editáveis diretamente no modal do ticket (`updateTicket`).
#[derive(Debug, Clone, Default, PartialEq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CamposTicket {
    pub titulo: Option<String>,
    pub etiquetas: Option<Vec<String>>,
    pub membros: Option<Vec<String>>,
    pub assignee: Option<String>,
    pub datas: Option<DatasTicket>,
    pub capa: Option<String>,
    pub agent_model: Option<String>,
    pub agent_effort: Option<String>,
    pub contexto_regras: Option<String>,
    pub campos_personalizados: Option<BTreeMap<String, Value>>,
}

/// Normaliza o caminho relativo e só retorna `Some(caminho)` se estiver estritamente dentro de `.ai-kanban/anexos/`.
fn caminho_dentro_da_pasta_anexos(caminho: &str) -> Option<String> {
    if caminho.starts_with('/') || caminho.starts_with('\\') {
        return None;
    }
    let bytes = caminho.as_bytes();
    if bytes.len() >= 2 && bytes[0].is_ascii_alphabetic() && bytes[1] == b':' {
        return None;
    }

    let mut segmentos: Vec<&str> = Vec::new();
    for seg in caminho.split(['/', '\\']) {
        match seg {
            "" | "." => {}
            ".." => return None,
            s => segmentos.push(s),
        }
    }

    let mut esperado = PASTA_ANEXOS.split('/');
    let p0 = esperado.next()?;
    let p1 = esperado.next()?;
    if segmentos.len() > 2 && segmentos[0] == p0 && segmentos[1] == p1 {
        Some(segmentos.join("/"))
    } else {
        None
    }
}

fn normalizar_datas_ticket(datas: DatasTicket) -> Option<DatasTicket> {
    let start = datas
        .start
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_string);
    let due = datas
        .due
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_string);
    let completed = datas.completed;

    if start.is_none() && due.is_none() && completed != Some(true) {
        None
    } else {
        Some(DatasTicket {
            start,
            due,
            completed,
        })
    }
}

impl ServicoKanban {
    /// Edita o texto de um comentário existente (por índice 0-based) e registra `"editou um comentário"` (`updateComment`).
    pub fn editar_comentario(
        &self,
        caminho_ticket: &str,
        indice: usize,
        texto: &str,
        autor: &str,
        agora: &Agora,
    ) -> ResultadoKanban<Ticket> {
        let texto_limpo = texto.trim();
        if texto_limpo.is_empty() {
            return Err(ErroKanban::Mensagem("Escreva o comentário.".into()));
        }
        let autor_efetivo = self.autor_atual(autor);
        self.atualizar_nota_ticket(caminho_ticket, agora, |ticket| {
            let Some(comentario) = ticket.comments.get_mut(indice) else {
                return Ok(false);
            };
            if comentario.content == texto_limpo {
                return Ok(false);
            }
            comentario.content = texto_limpo.to_string();
            registrar_atividade(ticket, &autor_efetivo, "editou um comentário", agora);
            Ok(true)
        })
    }

    /// Remove um comentário pelo índice (0-based), sem registrar nova atividade (`removeComment`).
    pub fn excluir_comentario(
        &self,
        caminho_ticket: &str,
        indice: usize,
        _autor: &str,
        agora: &Agora,
    ) -> ResultadoKanban<Ticket> {
        self.atualizar_nota_ticket(caminho_ticket, agora, |ticket| {
            if indice >= ticket.comments.len() {
                return Ok(false);
            }
            ticket.comments.remove(indice);
            Ok(true)
        })
    }

    /// Remove um anexo do ticket e apaga o arquivo físico somente se estiver dentro de `.ai-kanban/anexos` (`removeAttachment`).
    pub fn remover_anexo(
        &self,
        caminho_ticket: &str,
        caminho_anexo: &str,
        autor: &str,
        agora: &Agora,
    ) -> ResultadoKanban<Ticket> {
        let autor_efetivo = self.autor_atual(autor);
        let mut caminho_para_apagar: Option<String> = None;

        let ticket = self.atualizar_nota_ticket(caminho_ticket, agora, |ticket| {
            caminho_para_apagar = None;
            let Some(idx) = ticket
                .attachments
                .iter()
                .position(|a| a.path == caminho_anexo)
            else {
                return Ok(false);
            };
            let removido = ticket.attachments.remove(idx);
            caminho_para_apagar = caminho_dentro_da_pasta_anexos(&removido.path);
            registrar_atividade(
                ticket,
                &autor_efetivo,
                &format!("removeu o anexo \"{}\"", removido.name),
                agora,
            );
            Ok(true)
        })?;

        if let Some(caminho_interno) = caminho_para_apagar {
            let _ = self.cofre().remover(&caminho_interno);
        }

        Ok(ticket)
    }

    /// Atualiza apenas os campos informados do ticket por `atualizar_ticket`, sincronizando o título no card
    /// do quadro quando alterado e sem registrar atividade (`updateTicket` para metadados do modal).
    pub fn atualizar_campos_do_ticket(
        &self,
        caminho_ticket: &str,
        caminho_quadro: &str,
        campos: CamposTicket,
        autor: &str,
        agora: &Agora,
    ) -> ResultadoKanban<Ticket> {
        let resolvido = self.cofre().resolver(caminho_ticket, caminho_quadro);
        let conteudo = self.cofre().ler(&resolvido)?;
        let mut ticket = analisar_ticket(&conteudo, &resolvido, agora);

        if let Some(titulo) = campos.titulo {
            let limpo = titulo.replace(['\r', '\n'], " ");
            let limpo = limpo.trim();
            if !limpo.is_empty() {
                ticket.title = Some(limpo.to_string());
            }
        }
        let mut etiquetas_para_catalogo: Option<Vec<String>> = None;
        if let Some(etiquetas) = campos.etiquetas {
            etiquetas_para_catalogo = Some(etiquetas.clone());
            ticket.labels = etiquetas;
        }
        if let Some(membros) = campos.membros {
            ticket.members = membros;
        }
        if let Some(assignee) = campos.assignee {
            let limpo = assignee.trim();
            ticket.assignee = if limpo.is_empty() {
                None
            } else {
                Some(limpo.to_string())
            };
        }
        if let Some(datas) = campos.datas {
            ticket.dates = normalizar_datas_ticket(datas);
        }
        if let Some(capa) = campos.capa {
            let limpa = capa.trim();
            ticket.cover_color = if limpa.is_empty() {
                None
            } else {
                Some(limpa.to_string())
            };
        }
        if let Some(modelo) = campos.agent_model {
            let limpo = modelo.trim();
            ticket.agent_model = if limpo.is_empty() {
                None
            } else {
                Some(limpo.to_string())
            };
        }
        if let Some(esforco) = campos.agent_effort {
            let limpo = esforco.trim();
            ticket.agent_effort = if limpo.is_empty() {
                None
            } else {
                Some(limpo.to_string())
            };
        }
        if let Some(contexto) = campos.contexto_regras {
            ticket.context_rules = contexto.trim().to_string();
        }
        if let Some(personalizados) = campos.campos_personalizados {
            let mut novo_mapa = Map::new();
            for (chave, valor) in personalizados {
                let omitir = match &valor {
                    Value::Null => true,
                    Value::Bool(false) => true,
                    Value::String(s) => s.is_empty(),
                    _ => false,
                };
                if !omitir {
                    novo_mapa.insert(chave, valor);
                }
            }
            ticket.custom_fields = novo_mapa;
        }

        let mut salvo = self.atualizar_ticket(ticket, caminho_quadro, autor, agora)?;
        if let Some(etiquetas) = etiquetas_para_catalogo {
            // O ticket já foi salvo: falha no catálogo global não desfaz a edição.
            let _ = self.registrar_etiquetas_no_catalogo(&etiquetas);
        }
        self.resolver_referencias_com_agora(&mut salvo, agora);
        Ok(salvo)
    }
}
