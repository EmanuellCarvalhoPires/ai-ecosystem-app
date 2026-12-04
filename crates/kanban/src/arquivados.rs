//! Tickets arquivados (AIE-94): leitura pela pasta dos cards e migração da seção `## Arquivados`.
//!
//! A fonte dos arquivados é só a nota do ticket (`arquivado: true`, `arquivado_coluna` e
//! `arquivado_em`). O quadro não guarda mais a seção `## Arquivados` nem linhas de arquivados:
//! assim mover cards e qualquer outra mudança no quadro não pagam o custo dos arquivados. Quadros
//! antigos (ou gravados pelo plugin do Obsidian) que ainda têm a seção são migrados por
//! `migrar_arquivados_do_quadro`, que guarda uma cópia do `.md` original ao lado antes de gravar.

use std::collections::HashSet;

use serde_json::Map;

use crate::arquivo::{card_de_ticket, card_eh_ticket, erro_nao_arquivado, nome_base_sem_md};
use crate::cofre::CofreNotas;
use crate::quadro::{analisar_quadro, serializar_quadro};
use crate::servico::{ErroKanban, ResultadoKanban, ServicoKanban};
use crate::ticket::{analisar_ticket, registrar_atividade, serializar_ticket, Agora};
use crate::tipos::{Card, DatasTicket, Quadro, Ticket};

/// Resultado da migração dos arquivados de um quadro para as notas dos tickets.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ResultadoMigracaoArquivados {
    /// Cards que saíram da seção `## Arquivados` do quadro.
    pub migrados: usize,
    /// Notas de ticket criadas (card simples sem nota ou link sem nota).
    pub notas_criadas: usize,
    /// Cópia do `.md` original gravada ao lado do quadro antes de alterá-lo.
    pub copia: Option<String>,
}

/// Instante do `Agora` em texto seguro para nome de arquivo (`2026-12-01T12-36-56`).
fn instante_para_nome(agora: &Agora) -> String {
    agora
        .iso
        .split('.')
        .next()
        .unwrap_or(&agora.iso)
        .trim_end_matches('Z')
        .replace(':', "-")
}

/// Texto da descrição de um card simples (linhas recuadas), no mesmo formato da conversão em ticket.
fn descricao_do_card(card: &Card) -> String {
    card.description_lines
        .as_ref()
        .map(|linhas| {
            linhas
                .iter()
                .map(|l| l.trim())
                .filter(|l| !l.is_empty())
                .collect::<Vec<_>>()
                .join("\n\n")
        })
        .unwrap_or_default()
}

impl ServicoKanban {
    /// Cria a nota de um ticket já arquivado a partir de um card (simples ou com link sem nota).
    /// Com `caminho_nota` grava nesse caminho; sem ele, cria na pasta dos cards a partir do título.
    /// Devolve o caminho da nota gravada.
    pub(crate) fn criar_nota_arquivada(
        &self,
        caminho_quadro: &str,
        caminho_nota: Option<&str>,
        card: &Card,
        coluna: &str,
        agora: &Agora,
    ) -> ResultadoKanban<String> {
        let titulo = {
            let limpo = self.sanitizar_titulo(&card.title);
            if limpo.is_empty() {
                "Novo Ticket".to_string()
            } else {
                limpo
            }
        };
        let (caminho, nome_arquivo) = match caminho_nota {
            Some(caminho) => {
                // Link sem nota resolve para a raiz do cofre: a nota nasce na pasta dos cards.
                let caminho = if caminho.contains('/') {
                    caminho.to_string()
                } else {
                    format!("{}/{caminho}", self.pasta_dos_cards(caminho_quadro))
                };
                let nome = nome_base_sem_md(&caminho).to_string();
                (caminho, nome)
            }
            None => {
                let pasta_cards = self.pasta_dos_cards(caminho_quadro);
                let base = self.nome_arquivo_sem_extensao_md(&titulo);
                let mut nome = base.clone();
                let mut caminho = format!("{pasta_cards}/{nome}.md");
                let mut sufixo = 1usize;
                while self.cofre().existe(&caminho) {
                    nome = format!("{base} ({sufixo})");
                    caminho = format!("{pasta_cards}/{nome}.md");
                    sufixo += 1;
                }
                (caminho, nome)
            }
        };

        let concluido = !card.is_ticket
            && card
                .raw_text
                .lines()
                .next()
                .is_some_and(|l| l.contains("[x]") || l.contains("[X]"));
        let status = if coluna.trim().is_empty() {
            "Backlog".to_string()
        } else {
            coluna.to_string()
        };

        let mut ticket = Ticket {
            file_title: nome_arquivo,
            file_path: caminho.clone(),
            title: Some(titulo),
            key: None,
            status,
            cover_color: None,
            labels: Vec::new(),
            dates: concluido.then_some(DatasTicket {
                start: None,
                due: None,
                completed: Some(true),
            }),
            members: Vec::new(),
            assignee: None,
            custom_fields: Map::new(),
            description: descricao_do_card(card),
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
            archived: Some(true),
            archived_from: (!coluna.trim().is_empty()).then(|| coluna.to_string()),
            archived_at: Some(agora.iso.clone()),
            created_at: Some(agora.iso.clone()),
            updated_at: Some(agora.iso.clone()),
        };
        let autor = self.autor_atual("");
        let acao = format!("arquivou o ticket (coluna \"{}\")", ticket.status);
        registrar_atividade(&mut ticket, &autor, &acao, agora);

        self.cofre().criar_pasta(
            caminho
                .rsplit_once('/')
                .map(|(pasta, _)| pasta)
                .unwrap_or(""),
        )?;
        let markdown = serializar_ticket(&ticket, agora);
        self.cofre()
            .atualizar(&caminho, |_| Ok(Some(markdown.clone())))?;
        Ok(caminho)
    }

    /// Lista os tickets arquivados de um quadro: as notas da pasta dos cards com `arquivado: true`
    /// (a fonte dos arquivados) e, se o quadro ainda tiver a seção `## Arquivados` do formato antigo
    /// (por exemplo numa rota em que o app não grava), os cards dela. Do mais antigo para o mais novo.
    pub fn listar_arquivados(
        &self,
        caminho_quadro: &str,
        agora: &Agora,
    ) -> ResultadoKanban<Vec<Card>> {
        let conteudo = self.cofre().ler(caminho_quadro)?;
        let quadro = analisar_quadro(&conteudo, caminho_quadro);
        let pasta_cards = self.pasta_dos_cards(caminho_quadro);

        let mut vistos: HashSet<String> = HashSet::new();
        let mut itens: Vec<(String, Card)> = Vec::new();

        let resolvedor = self.cofre().resolvedor();
        for card in &quadro.archived {
            let (Some(nota), true) = (card.note_path.as_deref(), card.is_ticket) else {
                continue;
            };
            let caminho = CofreNotas::resolver_com_indice(&resolvedor, nota, caminho_quadro);
            if !vistos.insert(caminho.clone()) {
                continue;
            }
            let mut legado = card.clone();
            if self.cofre().existe(&caminho) {
                if let Ok(texto) = self.cofre().ler(&caminho) {
                    let ticket = analisar_ticket(&texto, &caminho, agora);
                    if legado.key.is_none() {
                        legado.key = ticket.key.clone();
                    }
                    if legado.title.is_empty() || legado.title == nota {
                        if let Some(titulo) = ticket.title.clone().filter(|t| !t.is_empty()) {
                            legado.title = titulo;
                        }
                    }
                    legado.ticket_data = Some(ticket);
                }
            }
            itens.push((String::new(), legado));
        }

        for caminho in self.cofre().listar_markdown_na_pasta(&pasta_cards) {
            if caminho == caminho_quadro || vistos.contains(&caminho) {
                continue;
            }
            let Ok(texto) = self.cofre().ler(&caminho) else {
                continue;
            };
            // Filtro barato: só interpreta a nota inteira quando ela menciona a propriedade.
            if !texto.contains("arquivado") {
                continue;
            }
            let ticket = analisar_ticket(&texto, &caminho, agora);
            if ticket.archived != Some(true) {
                continue;
            }
            vistos.insert(caminho);
            let quando = ticket.archived_at.clone().unwrap_or_default();
            let origem = ticket.archived_from.clone();
            itens.push((quando, card_de_ticket(ticket, origem)));
        }

        itens.sort_by(|a, b| a.0.cmp(&b.0));
        Ok(itens.into_iter().map(|(_, card)| card).collect())
    }

    /// Migra para as notas dos tickets tudo o que está na seção `## Arquivados` do quadro: cada card
    /// vira nota-fonte (`arquivado: true`, coluna de origem lida de `(coluna: X)` e data), a linha sai
    /// do `.md` e a seção some. Card simples sem nota (ou link sem nota) vira nota de ticket arquivada.
    /// Antes de gravar, o `.md` original é copiado para um `.bak` ao lado. Sem a seção, não faz nada.
    pub fn migrar_arquivados_do_quadro(
        &self,
        caminho_quadro: &str,
        agora: &Agora,
    ) -> ResultadoKanban<ResultadoMigracaoArquivados> {
        let mut resultado = ResultadoMigracaoArquivados::default();
        if !self.cofre().existe(caminho_quadro) {
            return Ok(resultado);
        }
        let conteudo = self.cofre().ler(caminho_quadro)?;
        let quadro = analisar_quadro(&conteudo, caminho_quadro);
        if quadro.archived.is_empty() {
            return Ok(resultado);
        }

        // Cópia do `.md` original: com extensão `.bak` para não ser tomada por outro quadro.
        let copia = format!(
            "{caminho_quadro}.antes-da-migracao-dos-arquivados-{}.bak",
            instante_para_nome(agora)
        );
        self.cofre().gravar_binario(&copia, conteudo.as_bytes())?;
        resultado.copia = Some(copia);

        let resolvedor = self.cofre().resolvedor();
        let autor = self.autor_atual("");
        let mut migrados: HashSet<String> = HashSet::new();

        for card in &quadro.archived {
            let origem = card.archived_from.clone().filter(|o| !o.trim().is_empty());
            let com_nota = card
                .note_path
                .as_deref()
                .filter(|n| card.is_ticket && !n.is_empty());

            if let Some(nota) = com_nota {
                let caminho = CofreNotas::resolver_com_indice(&resolvedor, nota, caminho_quadro);
                if self.cofre().existe(&caminho) {
                    self.atualizar_nota_ticket(&caminho, agora, |ticket| {
                        let ja_arquivado = ticket.archived == Some(true);
                        ticket.archived = Some(true);
                        if let Some(ref coluna) = origem {
                            ticket.archived_from = Some(coluna.clone());
                        } else if ticket.archived_from.is_none() && !ticket.status.is_empty() {
                            ticket.archived_from = Some(ticket.status.clone());
                        }
                        if ticket.archived_at.is_none() {
                            ticket.archived_at = Some(agora.iso.clone());
                        }
                        if !ja_arquivado {
                            let coluna = ticket.archived_from.clone().unwrap_or_default();
                            registrar_atividade(
                                ticket,
                                &autor,
                                &format!("arquivou o ticket (coluna \"{coluna}\")"),
                                agora,
                            );
                        }
                        Ok(true)
                    })?;
                } else {
                    self.criar_nota_arquivada(
                        caminho_quadro,
                        Some(&caminho),
                        card,
                        origem.as_deref().unwrap_or(""),
                        agora,
                    )?;
                    resultado.notas_criadas += 1;
                }
            } else {
                self.criar_nota_arquivada(
                    caminho_quadro,
                    None,
                    card,
                    origem.as_deref().unwrap_or(""),
                    agora,
                )?;
                resultado.notas_criadas += 1;
            }
            migrados.insert(card.raw_text.clone());
        }

        // Só agora tira a seção do quadro; o que chegou depois da leitura (e não foi migrado) fica.
        self.cofre().atualizar(caminho_quadro, |atual| {
            let Some(texto) = atual else {
                return Ok(None);
            };
            let mut atual_quadro = analisar_quadro(texto, caminho_quadro);
            let total = atual_quadro.archived.len();
            atual_quadro
                .archived
                .retain(|c| !migrados.contains(&c.raw_text));
            if atual_quadro.archived.len() == total {
                return Ok(None);
            }
            Ok(Some(serializar_quadro(&atual_quadro)))
        })?;
        resultado.migrados = migrados.len();
        Ok(resultado)
    }

    /// Tira um ticket arquivado da lista de arquivados sem devolvê-lo ao quadro: limpa os campos de
    /// arquivamento da nota (o arquivo do ticket continua na pasta).
    pub fn excluir_card_arquivado(
        &self,
        caminho_quadro: &str,
        caminho_ticket: &str,
        autor: &str,
        agora: &Agora,
    ) -> ResultadoKanban<Quadro> {
        self.migrar_arquivados_do_quadro(caminho_quadro, agora)?;
        let autor_efetivo = self.autor_atual(autor);
        let resolvedor = self.cofre().resolvedor();
        let alvo = CofreNotas::resolver_com_indice(&resolvedor, caminho_ticket, caminho_quadro);
        if !self.cofre().existe(&alvo) {
            return Err(erro_nao_arquivado(caminho_ticket));
        }
        let quadro = analisar_quadro(&self.cofre().ler(caminho_quadro)?, caminho_quadro);
        if quadro
            .columns
            .iter()
            .flat_map(|c| c.cards.iter())
            .any(|c| card_eh_ticket(c, &resolvedor, caminho_quadro, &alvo))
        {
            return Err(erro_nao_arquivado(caminho_ticket));
        }
        let mut estava_arquivado = false;
        self.atualizar_nota_ticket(&alvo, agora, |ticket| {
            estava_arquivado = ticket.archived == Some(true);
            if !estava_arquivado {
                return Ok(false);
            }
            ticket.archived = None;
            ticket.archived_from = None;
            ticket.archived_at = None;
            registrar_atividade(
                ticket,
                &autor_efetivo,
                "tirou o ticket dos arquivados do quadro",
                agora,
            );
            Ok(true)
        })?;
        if !estava_arquivado {
            return Err(ErroKanban::Mensagem(format!(
                "O ticket \"{}\" não está arquivado neste quadro.",
                nome_base_sem_md(caminho_ticket)
            )));
        }
        self.obter_quadro_com_agora(caminho_quadro, agora)
    }
}
