//! Operações de criação de quadro, colunas, chaves de quadro e exclusão de cards.

use std::collections::BTreeSet;

use serde_json::{Map, Value};

use crate::chaves::{
    derivar_chave_do_quadro, mensagem_formato_da_chave, verificar_formato_da_chave,
    ErroConflitoDeChave, FormatoChaveQuadro,
};
use crate::interface::{erro_coluna, modificar_quadro, ERRO_CARD_SUMIU};
use crate::quadro::{
    adicionar_coluna, analisar_quadro, excluir_coluna, mover_coluna, remover_card, renomear_coluna,
    serializar_quadro,
};
use crate::servico::{ErroKanban, ResultadoKanban, ServicoKanban};
use crate::ticket::{registrar_atividade, Agora};
use crate::tipos::{Card, Coluna, Quadro, TITULO_SECAO_ARQUIVADOS};

/// Colunas iniciais de um quadro novo conforme o modelo do plugin (`core.colBacklog`, `core.colInProgress`, `core.colDone`).
const COLUNAS_PADRAO_PLUGIN: [&str; 3] = ["Backlog", "Em Andamento", "Concluído"];

/// Coluna pedida na criação de um quadro: nome e marca de coluna de conclusão (AIE-60).
#[derive(Debug, Clone, PartialEq, Eq, serde::Deserialize)]
pub struct ColunaNova {
    pub nome: String,
    #[serde(default)]
    pub concluida: bool,
}

/// Valida as colunas pedidas na criação do quadro; sem lista, devolve as colunas padrão.
fn validar_colunas_novas(colunas: Option<&[ColunaNova]>) -> ResultadoKanban<Vec<ColunaNova>> {
    let Some(lista) = colunas else {
        return Ok(COLUNAS_PADRAO_PLUGIN
            .iter()
            .map(|c| ColunaNova {
                nome: (*c).to_string(),
                concluida: false,
            })
            .collect());
    };
    if lista.is_empty() {
        return Err(ErroKanban::Mensagem(
            "O quadro precisa de pelo menos uma coluna.".into(),
        ));
    }
    let mut vistos: BTreeSet<String> = BTreeSet::new();
    let mut saida = Vec::with_capacity(lista.len());
    for coluna in lista {
        let nome = coluna.nome.trim();
        if nome.is_empty() {
            return Err(ErroKanban::Mensagem("Informe o nome da coluna.".into()));
        }
        if nome.contains(['\n', '\r']) {
            return Err(ErroKanban::Mensagem(
                "O nome da coluna não pode ter quebra de linha.".into(),
            ));
        }
        if nome.eq_ignore_ascii_case(TITULO_SECAO_ARQUIVADOS) {
            return Err(ErroKanban::Mensagem(format!(
                "\"{nome}\" é um nome reservado do quadro. Escolha outro nome para a coluna."
            )));
        }
        if !vistos.insert(nome.to_lowercase()) {
            return Err(ErroKanban::Mensagem(
                "Já existe uma coluna com esse nome.".into(),
            ));
        }
        saida.push(ColunaNova {
            nome: nome.to_string(),
            concluida: coluna.concluida,
        });
    }
    Ok(saida)
}

/// Mensagem devolvida quando a nota do ticket não pode ser gravada ao renomear uma coluna.
fn erro_atualizar_ticket_coluna(rotulo: &str, caminho: &str, erro: &ErroKanban) -> ErroKanban {
    ErroKanban::Mensagem(format!(
        "Não foi possível atualizar o ticket \"{rotulo}\" ({caminho}): {erro}"
    ))
}

fn maior_numero_da_chave(quadro: &Quadro, arquivados: &[Card], chave: &str) -> u64 {
    let prefixo = format!("{}-", chave.to_uppercase());
    let mut maior = 0u64;
    for card in quadro
        .columns
        .iter()
        .flat_map(|c| c.cards.iter())
        .chain(quadro.archived.iter())
        .chain(arquivados.iter())
    {
        if let Some(ref card_key) = card.key {
            let upper = card_key.to_uppercase();
            if let Some(resto) = upper.strip_prefix(&prefixo) {
                if let Ok(n) = resto.parse::<u64>() {
                    if n > maior {
                        maior = n;
                    }
                }
            }
        }
    }
    maior
}

impl ServicoKanban {
    /// Cria um quadro novo na pasta indicada (vazia = raiz do cofre), com colunas padrão do plugin,
    /// chave derivada ou informada (reivindicada e gravada em `kanban-key`), recusando colisões (`createBoardInFolder`).
    pub fn criar_quadro(
        &self,
        pasta: &str,
        titulo: &str,
        chave: Option<&str>,
        agora: &Agora,
    ) -> ResultadoKanban<Quadro> {
        self.criar_quadro_com_colunas(pasta, titulo, chave, None, agora)
    }

    /// Como `criar_quadro`, mas com as colunas escolhidas pelo usuário (AIE-60): nomes sem repetição
    /// (sem diferenciar maiúsculas) e, em cada uma, a marca de coluna de conclusão. `None` usa as
    /// colunas padrão (sem coluna de conclusão marcada); uma lista vazia é recusada.
    pub fn criar_quadro_com_colunas(
        &self,
        pasta: &str,
        titulo: &str,
        chave: Option<&str>,
        colunas: Option<&[ColunaNova]>,
        agora: &Agora,
    ) -> ResultadoKanban<Quadro> {
        let nome = self.sanitizar_titulo(titulo);
        if nome.is_empty() {
            return Err(ErroKanban::Mensagem("Informe o nome do quadro.".into()));
        }

        let chave_escolhida = match chave {
            Some(bruta) => match verificar_formato_da_chave(bruta) {
                FormatoChaveQuadro::Valida(k) => k,
                FormatoChaveQuadro::Invalida(motivo) => {
                    return Err(ErroKanban::Mensagem(mensagem_formato_da_chave(motivo)));
                }
            },
            None => derivar_chave_do_quadro(&nome),
        };

        let colunas_validas = validar_colunas_novas(colunas)?;

        let pasta_limpa = pasta.trim().trim_matches(['/', '\\']);
        let caminho = if pasta_limpa.is_empty() {
            format!("{nome}.md")
        } else {
            format!("{}/{nome}.md", pasta_limpa.replace('\\', "/"))
        };

        if self.cofre().existe(&caminho) {
            return Err(ErroKanban::Mensagem(
                "Já existe um quadro com esse nome nesta pasta.".into(),
            ));
        }

        let mut frontmatter = Map::new();
        frontmatter.insert(
            "kanban-plugin".to_string(),
            Value::String("board".to_string()),
        );
        frontmatter.insert(
            "kanban-key".to_string(),
            Value::String(chave_escolhida.clone()),
        );

        let mut settings = Map::new();
        settings.insert(
            "kanban-plugin".to_string(),
            Value::String("board".to_string()),
        );
        settings.insert(
            "list-collapse".to_string(),
            Value::Array(vec![Value::Bool(false); colunas_validas.len()]),
        );

        let columns = colunas_validas
            .into_iter()
            .map(|c| Coluna {
                id: c.nome.clone(),
                name: c.nome,
                cards: Vec::new(),
                done: if c.concluida { Some(true) } else { None },
            })
            .collect();

        let quadro_modelo = Quadro {
            file_path: caminho.clone(),
            title: nome,
            key: Some(chave_escolhida),
            card_counter: None,
            columns,
            archived: Vec::new(),
            settings_block: Some(settings),
            frontmatter,
            raw_content: String::new(),
        };

        self.reivindicar_chave_do_quadro(&quadro_modelo)?;

        let texto = serializar_quadro(&quadro_modelo);
        let mut existia = false;
        self.cofre().atualizar(&caminho, |atual| {
            existia = atual.is_some();
            if existia {
                Ok(None)
            } else {
                Ok(Some(texto.clone()))
            }
        })?;

        if existia {
            return Err(ErroKanban::Mensagem(
                "Já existe um quadro com esse nome nesta pasta.".into(),
            ));
        }

        self.obter_quadro_com_agora(&caminho, agora)
    }

    /// Acrescenta uma nova coluna ao fim do quadro (`addColumn`).
    pub fn criar_coluna(
        &self,
        caminho_quadro: &str,
        nome: &str,
        agora: &Agora,
    ) -> ResultadoKanban<Quadro> {
        let nome = nome.trim();
        if nome.is_empty() {
            return Err(ErroKanban::Mensagem("Informe o nome da coluna.".into()));
        }
        modificar_quadro(self, caminho_quadro, agora, |q| {
            if q.columns
                .iter()
                .any(|c| c.name.to_lowercase() == nome.to_lowercase())
            {
                return Err(ErroKanban::Mensagem(
                    "Já existe uma coluna com esse nome.".into(),
                ));
            }
            adicionar_coluna(q, nome);
            Ok(true)
        })
    }

    /// Renomeia uma coluna do quadro, atualizando `archived_from`, `kanban-done-columns` e o `status`
    /// da nota de cada ticket dessa coluna (`renameColumn` + sincronização das notas).
    pub fn renomear_coluna_do_quadro(
        &self,
        caminho_quadro: &str,
        antigo: &str,
        novo: &str,
        autor: &str,
        agora: &Agora,
    ) -> ResultadoKanban<Quadro> {
        let novo = novo.trim();
        if novo.is_empty() {
            return Err(ErroKanban::Mensagem("Informe o nome da coluna.".into()));
        }

        let conteudo_inicial = self.cofre().ler(caminho_quadro)?;
        let quadro_inicial = analisar_quadro(&conteudo_inicial, caminho_quadro);

        let coluna_atual = quadro_inicial
            .columns
            .iter()
            .find(|c| c.name.to_lowercase() == antigo.trim().to_lowercase())
            .ok_or_else(|| erro_coluna(antigo))?;

        let nome_atual = coluna_atual.name.clone();
        if nome_atual == novo {
            return self.obter_quadro_com_agora(caminho_quadro, agora);
        }

        if quadro_inicial
            .columns
            .iter()
            .any(|c| c.name != nome_atual && c.name.to_lowercase() == novo.to_lowercase())
        {
            return Err(ErroKanban::Mensagem(
                "Já existe uma coluna com esse nome.".into(),
            ));
        }

        // Pré-lê e valida todas as notas dos tickets da coluna antes de alterar qualquer arquivo.
        let resolvedor = self.cofre().resolvedor();
        let mut originais: Vec<(String, String, String)> = Vec::new();
        let mut vistos: BTreeSet<String> = BTreeSet::new();

        for card in &coluna_atual.cards {
            if !card.is_ticket {
                continue;
            }
            let Some(ref np) = card.note_path else {
                continue;
            };
            if np.is_empty() {
                continue;
            }
            let caminho_ticket =
                crate::cofre::CofreNotas::resolver_com_indice(&resolvedor, np, caminho_quadro);
            if !vistos.insert(caminho_ticket.clone()) {
                continue;
            }
            let rotulo = match card.key.as_deref() {
                Some(k) if !k.is_empty() && k != card.title => format!("{k} ({})", card.title),
                _ => card.title.clone(),
            };
            let conteudo_nota = self
                .cofre()
                .ler(&caminho_ticket)
                .map_err(|e| erro_atualizar_ticket_coluna(&rotulo, &caminho_ticket, &e.into()))?;
            originais.push((caminho_ticket, rotulo, conteudo_nota));
        }

        let autor_efetivo = self.autor_atual(autor);
        let mut gravados: Vec<(String, String)> = Vec::new();

        for (caminho_ticket, rotulo, conteudo_orig) in originais {
            let res = self.atualizar_nota_ticket(&caminho_ticket, agora, |ticket| {
                ticket.status = novo.to_string();
                registrar_atividade(
                    ticket,
                    &autor_efetivo,
                    &format!("moveu de \"{nome_atual}\" para \"{novo}\""),
                    agora,
                );
                Ok(true)
            });

            match res {
                Ok(_) => gravados.push((caminho_ticket, conteudo_orig)),
                Err(erro) => {
                    for (caminho_antigo, texto_orig) in gravados.into_iter().rev() {
                        let _ = self
                            .cofre()
                            .atualizar(&caminho_antigo, |_| Ok(Some(texto_orig.clone())));
                    }
                    return Err(erro_atualizar_ticket_coluna(
                        &rotulo,
                        &caminho_ticket,
                        &erro,
                    ));
                }
            }
        }

        let res_quadro = modificar_quadro(self, caminho_quadro, agora, |q| {
            let atual_na_releitura = q
                .columns
                .iter()
                .find(|c| c.name.to_lowercase() == nome_atual.to_lowercase())
                .map(|c| c.name.clone())
                .ok_or_else(|| erro_coluna(antigo))?;
            if q.columns.iter().any(|c| {
                c.name != atual_na_releitura && c.name.to_lowercase() == novo.to_lowercase()
            }) {
                return Err(ErroKanban::Mensagem(
                    "Já existe uma coluna com esse nome.".into(),
                ));
            }
            renomear_coluna(q, &atual_na_releitura, novo);
            Ok(true)
        });

        if let Err(erro) = res_quadro {
            for (caminho_antigo, texto_orig) in gravados.into_iter().rev() {
                let _ = self
                    .cofre()
                    .atualizar(&caminho_antigo, |_| Ok(Some(texto_orig.clone())));
            }
            return Err(erro);
        }

        self.renomear_coluna_de_origem_dos_arquivados(caminho_quadro, &nome_atual, novo, agora);
        res_quadro
    }

    /// AIE-94: os arquivados guardam a coluna de origem na própria nota (`arquivado_coluna`); ao
    /// renomear a coluna, as notas que apontavam para o nome antigo passam a apontar para o novo.
    /// Falha numa nota não desfaz a renomeação (a restauração cai na primeira coluna).
    fn renomear_coluna_de_origem_dos_arquivados(
        &self,
        caminho_quadro: &str,
        antigo: &str,
        novo: &str,
        agora: &Agora,
    ) {
        let Ok(arquivados) = self.listar_arquivados(caminho_quadro, agora) else {
            return;
        };
        for card in arquivados {
            let Some(ticket) = card.ticket_data else {
                continue;
            };
            let aponta_para_a_antiga = ticket
                .archived_from
                .as_deref()
                .is_some_and(|o| o.to_lowercase() == antigo.to_lowercase());
            if !aponta_para_a_antiga {
                continue;
            }
            let _ = self.atualizar_nota_ticket(&ticket.file_path, agora, |t| {
                t.archived_from = Some(novo.to_string());
                Ok(true)
            });
        }
    }

    /// Reordena uma coluna pelo nome para `indice_destino` (`moveColumn`).
    pub fn mover_coluna_do_quadro(
        &self,
        caminho_quadro: &str,
        nome: &str,
        indice_destino: usize,
    ) -> ResultadoKanban<Quadro> {
        let agora = Agora::agora();
        modificar_quadro(self, caminho_quadro, &agora, |q| {
            let alvo = nome.trim().to_lowercase();
            let de = q
                .columns
                .iter()
                .position(|c| c.name.to_lowercase() == alvo)
                .ok_or_else(|| erro_coluna(nome))?;
            let antes: Vec<String> = q.columns.iter().map(|c| c.name.clone()).collect();
            mover_coluna(q, de, indice_destino);
            let depois: Vec<String> = q.columns.iter().map(|c| c.name.clone()).collect();
            Ok(antes != depois)
        })
    }

    /// Exclui uma coluna do quadro (mesmo quando contém cards), seguindo o `deleteColumn` do plugin:
    /// os cards saem do quadro sem apagar as notas dos tickets; `archived` é preservado e
    /// `kanban-done-columns` perde apenas a coluna excluída.
    pub fn excluir_coluna_do_quadro(
        &self,
        caminho_quadro: &str,
        nome: &str,
        agora: &Agora,
    ) -> ResultadoKanban<Quadro> {
        modificar_quadro(self, caminho_quadro, agora, |q| {
            let alvo = nome.trim().to_lowercase();
            let nome_real = q
                .columns
                .iter()
                .find(|c| c.name.to_lowercase() == alvo)
                .map(|c| c.name.clone())
                .ok_or_else(|| erro_coluna(nome))?;
            excluir_coluna(q, &nome_real);
            Ok(true)
        })
    }

    /// Remove apenas a linha do card na coluna informada do arquivo do quadro (`deleteCardFromBoard`).
    /// A nota do ticket no cofre não é apagada.
    pub fn excluir_card_do_quadro(
        &self,
        caminho_quadro: &str,
        coluna: &str,
        id_card: &str,
    ) -> ResultadoKanban<Quadro> {
        let agora = Agora::agora();
        modificar_quadro(self, caminho_quadro, &agora, |q| {
            if !remover_card(q, coluna, id_card) {
                return Err(ErroKanban::Mensagem(ERRO_CARD_SUMIU.into()));
            }
            Ok(true)
        })
    }

    /// Define a chave única do quadro (`setBoardKey`), validando o formato (1 a 5 letras A-Z),
    /// recusando conflito com outro quadro e gravando `kanban-key` e `card-counter` atualizado.
    pub fn definir_chave_do_quadro(
        &self,
        caminho_quadro: &str,
        chave: &str,
    ) -> ResultadoKanban<Quadro> {
        let chave_validada = match verificar_formato_da_chave(chave) {
            FormatoChaveQuadro::Valida(k) => k,
            FormatoChaveQuadro::Invalida(motivo) => {
                return Err(ErroKanban::Mensagem(mensagem_formato_da_chave(motivo)));
            }
        };

        if let Some(dono) = self.buscar_dono_da_chave(&chave_validada, caminho_quadro) {
            return Err(ErroKanban::ConflitoDeChave(ErroConflitoDeChave {
                chave: chave_validada,
                dono,
            }));
        }

        let agora = Agora::agora();
        // Os arquivados moram nas notas (AIE-94): suas chaves também entram no contador.
        let arquivados = self.listar_arquivados(caminho_quadro, &agora)?;
        modificar_quadro(self, caminho_quadro, &agora, |q| {
            q.key = Some(chave_validada.clone());
            q.frontmatter.insert(
                "kanban-key".to_string(),
                Value::String(chave_validada.clone()),
            );
            q.card_counter = Some(maior_numero_da_chave(q, &arquivados, &chave_validada));
            Ok(true)
        })
    }
}
