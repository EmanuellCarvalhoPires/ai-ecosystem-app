//! Comandos da tela Kanban: quadros, tickets, movimento de cards, anexos, vínculos e edição.

use std::collections::BTreeMap;
use std::sync::{Arc, PoisonError};

use ai_ecosystem_core::config::ConfigKanban;
use ai_ecosystem_kanban::anexos::{
    ler_anexo_no_disco, resolver_anexo_no_disco, LIMITE_ANEXO_BYTES,
};
use ai_ecosystem_kanban::chaves::rotulo_do_quadro;
use ai_ecosystem_kanban::colunas::ColunaNova;
use ai_ecosystem_kanban::dados_plugin::DadosPlugin;
use ai_ecosystem_kanban::edicoes::CamposTicket;
use ai_ecosystem_kanban::jira::{
    carregar_instancias_jira, carregar_prefixos_jira, resolver_linhas_jira, LinhaReferenciaJira,
    ResultadoAtualizacaoJira, TicketJiraImportado,
};
use ai_ecosystem_kanban::modulo::ModuloKanban;
use ai_ecosystem_kanban::notas_vinculo::{
    caminho_eh_quadro, listar_notas_para_vinculo, NotaResumo,
};
use ai_ecosystem_kanban::operacoes::{AcaoChecklist, AlvoChecklist};
use ai_ecosystem_kanban::quadro::montar_link_de_coluna;
use ai_ecosystem_kanban::servico::{
    AlteracoesTicket, OpcoesNovoTicket, ResultadoBuscaTicket, ResumoQuadro, ServicoKanban,
    TicketCriado,
};
use ai_ecosystem_kanban::skills::SkillDescoberta;
use ai_ecosystem_kanban::ticket::Agora;
use ai_ecosystem_kanban::tipos::{
    CampoPersonalizado, Card, Quadro, SkillsFavoritas, Ticket, TipoVinculo,
};
use ai_ecosystem_logs::atividade::{
    agora_ms as atividade_agora_ms, avaliar_log, AtividadeLog, LimitesAtividade,
};
use serde::{Deserialize, Serialize};
use tauri::State;

use super::notas::{em_segundo_plano, pasta_do_cofre};
use super::{texto, EstadoApp};

/// Erro devolvido quando o módulo Kanban não está aberto.
const ERRO_MODULO_FECHADO: &str = "O módulo Kanban não está aberto. Destrave o app.";

/// Módulo Kanban aberto no momento.
fn modulo(estado: &EstadoApp) -> Result<Arc<ModuloKanban>, String> {
    estado
        .alcas
        .kanban
        .obter()
        .ok_or_else(|| ERRO_MODULO_FECHADO.to_string())
}

/// Estado atual do módulo `ai-kanban` exposto para a interface.
#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
pub struct EstadoKanban {
    pub quadros: usize,
    pub tools: usize,
    pub ultimo_erro: Option<String>,
}

pub(crate) fn montar_estado_kanban(alca_kanban: &ai_ecosystem_kanban::AlcaKanban) -> EstadoKanban {
    let Some(valor) = alca_kanban.estado() else {
        return EstadoKanban {
            quadros: 0,
            tools: 0,
            ultimo_erro: None,
        };
    };
    let usize_campo = |chave: &str| -> usize {
        valor
            .get(chave)
            .and_then(serde_json::Value::as_u64)
            .and_then(|n| usize::try_from(n).ok())
            .unwrap_or(0)
    };
    EstadoKanban {
        quadros: usize_campo("quadros"),
        tools: usize_campo("tools"),
        ultimo_erro: valor
            .get("ultimo_erro")
            .and_then(serde_json::Value::as_str)
            .map(str::to_string),
    }
}

#[tauri::command]
pub async fn estado_kanban(estado: State<'_, EstadoApp>) -> Result<EstadoKanban, String> {
    let alca = Arc::clone(&estado.alcas.kanban);
    em_segundo_plano(move || Ok(montar_estado_kanban(&alca))).await
}

#[tauri::command]
pub async fn config_kanban(estado: State<'_, EstadoApp>) -> Result<ConfigKanban, String> {
    estado.servico.lock().await.kanban().map_err(texto)
}

#[tauri::command]
pub async fn definir_config_kanban(
    estado: State<'_, EstadoApp>,
    config: ConfigKanban,
) -> Result<ConfigKanban, String> {
    estado
        .servico
        .lock()
        .await
        .definir_kanban(config)
        .map_err(texto)
}

/// Serviço do módulo, para leitura.
fn servico_leitura(estado: &EstadoApp) -> Result<Arc<ServicoKanban>, String> {
    let m = modulo(estado)?;
    Ok(m.servico_para_interface().0)
}

/// Serviço do Kanban para a busca com IA (AIE-72: abrir quadro, ticket e coluna na tela); `None`
/// com o módulo fechado.
#[allow(dead_code)]
pub(crate) fn servico_para_busca(estado: &EstadoApp) -> Option<Arc<ServicoKanban>> {
    servico_leitura(estado).ok()
}

/// Serviço do módulo, para gravação.
fn servico_gravacao(estado: &EstadoApp) -> Result<Arc<ServicoKanban>, String> {
    servico_leitura(estado)
}

/// Decodifica texto percent-encoded (UTF-8) vindo de cabeçalhos HTTP do IPC.
fn decodificar_cabecalho(bruto: &str) -> Result<String, String> {
    let bytes = bruto.as_bytes();
    let mut saida = Vec::with_capacity(bytes.len());
    let mut i = 0usize;
    while i < bytes.len() {
        if bytes[i] == b'%' {
            if i + 2 >= bytes.len() {
                return Err("Cabeçalho com codificação percentual inválida.".to_string());
            }
            let h1 = (bytes[i + 1] as char)
                .to_digit(16)
                .ok_or_else(|| "Cabeçalho com codificação percentual inválida.".to_string())?;
            let h2 = (bytes[i + 2] as char)
                .to_digit(16)
                .ok_or_else(|| "Cabeçalho com codificação percentual inválida.".to_string())?;
            saida.push(((h1 << 4) | h2) as u8);
            i += 3;
        } else {
            saida.push(bytes[i]);
            i += 1;
        }
    }
    String::from_utf8(saida).map_err(|_| "Cabeçalho com sequência UTF-8 inválida.".to_string())
}

/// Lista de quadros do cofre.
#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ListaQuadros {
    pub quadros: Vec<ResumoQuadro>,
    pub aviso: Option<String>,
}

/// Configuração efetiva da tela Kanban: usuário, etiquetas, campos e favoritas.
#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ConfigKanbanTela {
    pub aviso: Option<String>,
    pub usuario_ativo: String,
    pub cores_etiquetas: BTreeMap<String, String>,
    pub campos_personalizados: Vec<CampoPersonalizado>,
    pub favoritas: SkillsFavoritas,
    pub exibir_badge_descricao: bool,
}

/// Alterações que a gaveta do ticket pode pedir.
#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct EdicaoTicket {
    #[serde(default)]
    pub titulo: Option<String>,
    #[serde(default)]
    pub status: Option<String>,
    #[serde(default)]
    pub descricao: Option<String>,
    #[serde(default)]
    pub etiquetas: Option<Vec<String>>,
    #[serde(default)]
    pub membros: Option<Vec<String>>,
    #[serde(default)]
    pub prazo: Option<String>,
    #[serde(default)]
    pub concluido: Option<bool>,
    #[serde(default)]
    pub cor_capa: Option<String>,
}

/// Informa rapidamente se uma nota `.md` do cofre é um quadro Kanban (`kanban-plugin` no frontmatter).
#[tauri::command]
pub async fn kanban_eh_quadro(
    estado: State<'_, EstadoApp>,
    caminho: String,
) -> Result<bool, String> {
    let Ok(servico) = servico_leitura(&estado) else {
        return Ok(false);
    };
    let resultado = em_segundo_plano(move || Ok(caminho_eh_quadro(servico.cofre(), &caminho)))
        .await
        .unwrap_or(false);
    Ok(resultado)
}

/// Configuração efetiva da tela Kanban (usuário ativo, cores, campos e skills favoritas).
#[tauri::command]
pub async fn kanban_config(estado: State<'_, EstadoApp>) -> Result<ConfigKanbanTela, String> {
    let m = modulo(&estado)?;
    em_segundo_plano(move || {
        let (servico, aviso) = m.servico_para_interface();
        let dados = DadosPlugin::carregar(&servico);
        Ok(ConfigKanbanTela {
            aviso,
            usuario_ativo: servico.config().usuario_ativo.clone(),
            cores_etiquetas: dados.cores_etiquetas,
            campos_personalizados: dados.campos_personalizados,
            favoritas: dados.favoritas,
            exibir_badge_descricao: dados.exibir_badge_descricao,
        })
    })
    .await
}

/// Quadros Kanban do cofre.
#[tauri::command]
pub async fn kanban_quadros(estado: State<'_, EstadoApp>) -> Result<ListaQuadros, String> {
    let m = modulo(&estado)?;
    em_segundo_plano(move || {
        let (servico, aviso) = m.servico_para_interface();
        Ok(ListaQuadros {
            quadros: servico.listar_quadros(),
            aviso,
        })
    })
    .await
}

/// Quadro completo, com os dados dos tickets.
#[tauri::command]
pub async fn kanban_quadro(
    estado: State<'_, EstadoApp>,
    caminho: String,
) -> Result<Quadro, String> {
    let m = modulo(&estado)?;
    // AIE-94: ao abrir o quadro, o que ainda estiver na seção `## Arquivados` vai para as notas
    // dos tickets e o `.md` fica sem ela.
    let servico = m.servico_para_interface().0;
    em_segundo_plano(move || {
        let agora = Agora::agora();
        if let Err(erro) = servico.migrar_arquivados_do_quadro(&caminho, &agora) {
            // O quadro abre mesmo assim: a seção antiga continua intacta e a migração é refeita.
            eprintln!("Não foi possível migrar os arquivados de \"{caminho}\": {erro}");
        }
        servico
            .obter_quadro_com_agora(&caminho, &agora)
            .map_err(texto)
    })
    .await
}

/// Tickets arquivados do quadro (AIE-94): as notas da pasta dos cards com `arquivado: true`, do mais
/// antigo para o mais novo, com `archivedFrom` (coluna de origem) e os dados completos do ticket.
#[tauri::command]
pub async fn kanban_listar_arquivados(
    estado: State<'_, EstadoApp>,
    quadro: String,
) -> Result<Vec<Card>, String> {
    let servico = servico_leitura(&estado)?;
    em_segundo_plano(move || {
        servico
            .listar_arquivados(&quadro, &Agora::agora())
            .map_err(texto)
    })
    .await
}

/// Ticket pelo caminho ou título, resolvido a partir do quadro.
#[tauri::command]
pub async fn kanban_ticket(
    estado: State<'_, EstadoApp>,
    caminho: String,
    quadro: String,
) -> Result<Option<Ticket>, String> {
    let servico = servico_leitura(&estado)?;
    em_segundo_plano(move || {
        servico
            .obter_ticket_com_agora(&caminho, &quadro, &Agora::agora())
            .map_err(texto)
    })
    .await
}

/// Busca tickets em todos os quadros por chave ou título, sem diferenciar caixa ou acentos.
#[tauri::command]
pub async fn kanban_buscar_tickets(
    estado: State<'_, EstadoApp>,
    consulta: String,
    limite: usize,
) -> Result<Vec<ResultadoBuscaTicket>, String> {
    let servico = servico_leitura(&estado)?;
    em_segundo_plano(move || Ok(servico.buscar_tickets(&consulta, limite))).await
}

/// Lista notas `.md` do cofre, mais novas primeiro, filtrando por consulta sem acento e tag do frontmatter.
#[tauri::command]
pub async fn kanban_listar_notas(
    estado: State<'_, EstadoApp>,
    consulta: String,
    tag: Option<String>,
    limite: usize,
) -> Result<Vec<NotaResumo>, String> {
    let servico = servico_leitura(&estado)?;
    let alca_busca = Arc::clone(&estado.alcas.busca);
    em_segundo_plano(move || {
        Ok(listar_notas_para_vinculo(
            servico.cofre(),
            Some(&alca_busca),
            &consulta,
            tag.as_deref(),
            limite,
        ))
    })
    .await
}

/// Monta a URI `obsidian://open` apontando para uma coluna do quadro.
#[tauri::command]
pub async fn kanban_link_da_coluna(
    estado: State<'_, EstadoApp>,
    quadro: String,
    coluna: String,
) -> Result<String, String> {
    let servico = servico_leitura(&estado)?;
    let vault = servico
        .cofre()
        .raiz()
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or("")
        .to_string();
    Ok(montar_link_de_coluna(&vault, &quadro, &coluna))
}

/// Lê os bytes de um anexo dentro de `.ai-kanban/anexos` (até 50 MB).
#[tauri::command]
pub async fn kanban_ler_anexo(
    estado: State<'_, EstadoApp>,
    caminho: String,
) -> Result<tauri::ipc::Response, String> {
    let servico = servico_leitura(&estado)?;
    let raiz = servico.cofre().raiz().to_path_buf();
    em_segundo_plano(move || {
        let bytes = ler_anexo_no_disco(&raiz, &caminho)?;
        Ok(tauri::ipc::Response::new(bytes))
    })
    .await
}

/// Maior quantidade de logs avaliados numa chamada de atividade.
const LIMITE_LOGS_ATIVIDADE: usize = 64;

/// Estado de atividade dos logs vinculados a tickets (AIE-48): diz à tela se o agente ainda
/// escreve no transcript de cada log, para manter o realce do card até o trabalho terminar.
#[tauri::command]
pub async fn kanban_atividade_logs(
    estado: State<'_, EstadoApp>,
    logs: Vec<String>,
) -> Result<Vec<AtividadeLog>, String> {
    let servico = servico_leitura(&estado)?;
    let raiz = servico.cofre().raiz().to_path_buf();
    em_segundo_plano(move || {
        let agora = atividade_agora_ms();
        Ok(logs
            .iter()
            .take(LIMITE_LOGS_ATIVIDADE)
            .map(|nota| avaliar_log(&raiz, nota, agora, LimitesAtividade::default()))
            .collect())
    })
    .await
}

/// Cria um quadro novo (colunas padrão) na pasta indicada e devolve o quadro.
#[tauri::command]
pub async fn kanban_criar_quadro(
    estado: State<'_, EstadoApp>,
    pasta: String,
    titulo: String,
    chave: Option<String>,
    colunas: Option<Vec<ColunaNova>>,
) -> Result<Quadro, String> {
    let servico = servico_gravacao(&estado)?;
    em_segundo_plano(move || {
        servico
            .criar_quadro_com_colunas(
                &pasta,
                &titulo,
                chave.as_deref(),
                colunas.as_deref(),
                &Agora::agora(),
            )
            .map_err(texto)
    })
    .await
}

/// Diz se a chave já pertence a outro quadro do cofre (AIE-60): devolve o nome do quadro dono, ou
/// nada quando a chave está livre. O formato da chave é conferido por quem chama.
#[tauri::command]
pub async fn kanban_dono_da_chave(
    estado: State<'_, EstadoApp>,
    chave: String,
) -> Result<Option<String>, String> {
    let servico = servico_leitura(&estado)?;
    em_segundo_plano(move || {
        Ok(servico
            .buscar_dono_da_chave(&chave, "")
            .map(|dono| rotulo_do_quadro(&dono)))
    })
    .await
}

/// Define a chave única do quadro (prefixo dos tickets).
#[tauri::command]
pub async fn kanban_definir_chave(
    estado: State<'_, EstadoApp>,
    quadro: String,
    chave: String,
) -> Result<Quadro, String> {
    let servico = servico_gravacao(&estado)?;
    em_segundo_plano(move || {
        servico
            .definir_chave_do_quadro(&quadro, &chave)
            .map_err(texto)
    })
    .await
}

/// Cria uma nova coluna no fim do quadro.
#[tauri::command]
pub async fn kanban_criar_coluna(
    estado: State<'_, EstadoApp>,
    quadro: String,
    nome: String,
) -> Result<Quadro, String> {
    let servico = servico_gravacao(&estado)?;
    em_segundo_plano(move || {
        servico
            .criar_coluna(&quadro, &nome, &Agora::agora())
            .map_err(texto)
    })
    .await
}

/// Renomeia uma coluna do quadro e sincroniza o status dos tickets dela.
#[tauri::command]
pub async fn kanban_renomear_coluna(
    estado: State<'_, EstadoApp>,
    quadro: String,
    antigo: String,
    novo: String,
) -> Result<Quadro, String> {
    let servico = servico_gravacao(&estado)?;
    em_segundo_plano(move || {
        servico
            .renomear_coluna_do_quadro(&quadro, &antigo, &novo, "", &Agora::agora())
            .map_err(texto)
    })
    .await
}

/// Reordena uma coluna pelo nome para o índice informado.
#[tauri::command]
pub async fn kanban_mover_coluna(
    estado: State<'_, EstadoApp>,
    quadro: String,
    nome: String,
    indice_destino: usize,
) -> Result<Quadro, String> {
    let servico = servico_gravacao(&estado)?;
    em_segundo_plano(move || {
        servico
            .mover_coluna_do_quadro(&quadro, &nome, indice_destino)
            .map_err(texto)
    })
    .await
}

/// Exclui uma coluna do quadro sem apagar as notas dos tickets.
#[tauri::command]
pub async fn kanban_excluir_coluna(
    estado: State<'_, EstadoApp>,
    quadro: String,
    nome: String,
) -> Result<Quadro, String> {
    let servico = servico_gravacao(&estado)?;
    em_segundo_plano(move || {
        servico
            .excluir_coluna_do_quadro(&quadro, &nome, &Agora::agora())
            .map_err(texto)
    })
    .await
}

/// Marca ou desmarca uma coluna como coluna de conclusão.
#[tauri::command]
pub async fn kanban_coluna_concluida(
    estado: State<'_, EstadoApp>,
    quadro: String,
    coluna: String,
    concluida: bool,
) -> Result<Quadro, String> {
    let servico = servico_gravacao(&estado)?;
    em_segundo_plano(move || {
        servico
            .definir_coluna_concluida_no_quadro(&quadro, &coluna, concluida, &Agora::agora())
            .map_err(texto)
    })
    .await
}

/// Move um card para a coluna e a posição indicadas e devolve o quadro relido.
#[tauri::command]
pub async fn kanban_mover_card(
    estado: State<'_, EstadoApp>,
    quadro: String,
    id_card: String,
    coluna_destino: String,
    indice_destino: usize,
) -> Result<Quadro, String> {
    let servico = servico_gravacao(&estado)?;
    em_segundo_plano(move || {
        servico
            .mover_card_para(
                &quadro,
                &id_card,
                &coluna_destino,
                indice_destino,
                "",
                &Agora::agora(),
            )
            .map_err(texto)
    })
    .await
}

/// Cria um ticket na coluna indicada e devolve o ticket e o quadro.
#[tauri::command]
pub async fn kanban_criar_ticket(
    estado: State<'_, EstadoApp>,
    quadro: String,
    coluna: String,
    titulo: String,
    descricao: Option<String>,
) -> Result<TicketCriado, String> {
    let servico = servico_gravacao(&estado)?;
    let titulo = titulo.trim().to_string();
    if titulo.is_empty() {
        return Err("Informe o título do ticket.".to_string());
    }
    em_segundo_plano(move || {
        let opcoes = OpcoesNovoTicket {
            description: descricao,
            kanban: None,
            ..Default::default()
        };
        servico
            .criar_ticket(&quadro, &coluna, &titulo, opcoes, "", &Agora::agora())
            .map_err(texto)
    })
    .await
}

/// Converte um card de texto simples em uma nota completa de ticket.
#[tauri::command]
pub async fn kanban_converter_card(
    estado: State<'_, EstadoApp>,
    quadro: String,
    coluna: String,
    titulo: String,
) -> Result<Ticket, String> {
    let servico = servico_gravacao(&estado)?;
    em_segundo_plano(move || {
        servico
            .converter_card(&quadro, &coluna, &titulo, "", &Agora::agora())
            .map_err(texto)
    })
    .await
}

/// Arquiva um ticket do quadro (marca a nota e tira o card da coluna) e devolve o quadro relido.
#[tauri::command]
pub async fn kanban_arquivar_ticket(
    estado: State<'_, EstadoApp>,
    quadro: String,
    ticket: String,
) -> Result<Quadro, String> {
    let servico = servico_gravacao(&estado)?;
    em_segundo_plano(move || {
        let agora = Agora::agora();
        servico
            .arquivar_ticket(&quadro, &ticket, "", &agora)
            .map_err(texto)?;
        servico
            .obter_quadro_com_agora(&quadro, &agora)
            .map_err(texto)
    })
    .await
}

/// Restaura um ticket arquivado para a coluna de origem e devolve o quadro relido.
#[tauri::command]
pub async fn kanban_restaurar_ticket(
    estado: State<'_, EstadoApp>,
    quadro: String,
    ticket: String,
) -> Result<Quadro, String> {
    let servico = servico_gravacao(&estado)?;
    em_segundo_plano(move || {
        let agora = Agora::agora();
        servico
            .restaurar_ticket(&quadro, &ticket, "", &agora)
            .map_err(texto)?;
        servico
            .obter_quadro_com_agora(&quadro, &agora)
            .map_err(texto)
    })
    .await
}

/// Edita status, descrição, etiquetas, prazo ou conclusão de um ticket.
#[tauri::command]
pub async fn kanban_editar_ticket(
    estado: State<'_, EstadoApp>,
    ticket: String,
    quadro: String,
    edicao: EdicaoTicket,
) -> Result<Ticket, String> {
    let servico = servico_gravacao(&estado)?;
    em_segundo_plano(move || {
        let alteracoes = AlteracoesTicket {
            title: edicao.titulo,
            status: edicao.status,
            description: edicao.descricao,
            labels: edicao.etiquetas,
            members: edicao.membros,
            due: edicao.prazo,
            completed: edicao.concluido,
            cover_color: edicao.cor_capa,
            ..Default::default()
        };
        servico
            .editar_ticket(&ticket, &quadro, alteracoes, "", &Agora::agora())
            .map_err(texto)
    })
    .await
}

/// Atualiza os metadados editáveis no modal do ticket (título, etiquetas, membros, datas, capa, campos).
#[tauri::command]
pub async fn kanban_campos_ticket(
    estado: State<'_, EstadoApp>,
    ticket: String,
    quadro: String,
    campos: CamposTicket,
) -> Result<Ticket, String> {
    let servico = servico_gravacao(&estado)?;
    em_segundo_plano(move || {
        servico
            .atualizar_campos_do_ticket(&ticket, &quadro, campos, "", &Agora::agora())
            .map_err(texto)
    })
    .await
}

/// Adiciona, alterna, remove, renomeia ou limpa itens do checklist do ticket.
#[tauri::command]
pub async fn kanban_checklist(
    estado: State<'_, EstadoApp>,
    ticket: String,
    acao: String,
    item: String,
    texto: Option<String>,
) -> Result<Ticket, String> {
    let servico = servico_gravacao(&estado)?;
    em_segundo_plano(move || {
        let agora = Agora::agora();
        match acao.as_str() {
            "adicionar" => {
                if item.trim().is_empty() {
                    return Err("Informe o texto do item.".to_string());
                }
                servico.gerenciar_checklist(
                    &ticket,
                    AcaoChecklist::Add,
                    AlvoChecklist::Texto(&item),
                    "",
                    &agora,
                )
            }
            "alternar" | "remover" => {
                let indice = item
                    .trim()
                    .parse::<usize>()
                    .map_err(|_| "Índice de item inválido.".to_string())?;
                let acao_chk = if acao == "alternar" {
                    AcaoChecklist::Toggle
                } else {
                    AcaoChecklist::Remove
                };
                servico.gerenciar_checklist(
                    &ticket,
                    acao_chk,
                    AlvoChecklist::Indice(indice),
                    "",
                    &agora,
                )
            }
            "renomear" => {
                let indice = item
                    .trim()
                    .parse::<usize>()
                    .map_err(|_| "Índice de item inválido.".to_string())?;
                let novo_texto = texto.unwrap_or_default();
                servico.renomear_item_do_checklist(&ticket, indice, &novo_texto, "", &agora)
            }
            "limpar" => servico.gerenciar_checklist(
                &ticket,
                AcaoChecklist::Clear,
                AlvoChecklist::Indice(0),
                "",
                &agora,
            ),
            _ => return Err("Ação de checklist inválida.".to_string()),
        }
        .map_err(super::texto)
    })
    .await
}

/// Adiciona um comentário ao ticket.
#[tauri::command]
pub async fn kanban_comentar(
    estado: State<'_, EstadoApp>,
    ticket: String,
    texto: String,
) -> Result<Ticket, String> {
    let servico = servico_gravacao(&estado)?;
    if texto.trim().is_empty() {
        return Err("Escreva o comentário.".to_string());
    }
    em_segundo_plano(move || {
        servico
            .adicionar_comentario_ao_ticket(&ticket, "", &texto, &Agora::agora())
            .map_err(super::texto)
    })
    .await
}

/// Edita o texto de um comentário existente (por índice 0-based).
#[tauri::command]
pub async fn kanban_editar_comentario(
    estado: State<'_, EstadoApp>,
    ticket: String,
    indice: usize,
    texto: String,
) -> Result<Ticket, String> {
    let servico = servico_gravacao(&estado)?;
    em_segundo_plano(move || {
        servico
            .editar_comentario(&ticket, indice, &texto, "", &Agora::agora())
            .map_err(super::texto)
    })
    .await
}

/// Remove um comentário pelo índice (0-based).
#[tauri::command]
pub async fn kanban_excluir_comentario(
    estado: State<'_, EstadoApp>,
    ticket: String,
    indice: usize,
) -> Result<Ticket, String> {
    let servico = servico_gravacao(&estado)?;
    em_segundo_plano(move || {
        servico
            .excluir_comentario(&ticket, indice, "", &Agora::agora())
            .map_err(texto)
    })
    .await
}

/// Anexa um arquivo binário enviado no corpo bruto do IPC ao ticket (limite 50 MB).
#[tauri::command]
pub async fn kanban_anexar(
    request: tauri::ipc::Request<'_>,
    estado: State<'_, EstadoApp>,
) -> Result<Ticket, String> {
    let servico = servico_gravacao(&estado)?;

    let cabecalho = |nome: &str| -> Result<Option<String>, String> {
        let Some(valor) = request.headers().get(nome) else {
            return Ok(None);
        };
        let bruto = valor
            .to_str()
            .map_err(|_| format!("Cabeçalho {nome} inválido."))?;
        decodificar_cabecalho(bruto).map(Some)
    };

    let ticket = cabecalho("x-ticket")?
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
        .ok_or_else(|| "Cabeçalho x-ticket ausente.".to_string())?;
    let quadro = cabecalho("x-quadro")?.unwrap_or_default();
    let nome = cabecalho("x-nome")?
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
        .ok_or_else(|| "Cabeçalho x-nome ausente.".to_string())?;

    let tauri::ipc::InvokeBody::Raw(bytes) = request.body() else {
        return Err("Corpo binário esperado ao anexar arquivo.".to_string());
    };
    if bytes.len() > LIMITE_ANEXO_BYTES {
        return Err("O arquivo tem mais de 50 MB e não pode ser anexado.".to_string());
    }
    let dados = bytes.clone();

    em_segundo_plano(move || {
        servico
            .anexar_bytes(&ticket, &quadro, &nome, &dados, "", &Agora::agora())
            .map_err(texto)
    })
    .await
}

/// Remove um anexo do ticket e apaga o arquivo se estiver em `.ai-kanban/anexos`.
#[tauri::command]
pub async fn kanban_remover_anexo(
    estado: State<'_, EstadoApp>,
    ticket: String,
    caminho_anexo: String,
) -> Result<Ticket, String> {
    let servico = servico_gravacao(&estado)?;
    em_segundo_plano(move || {
        servico
            .remover_anexo(&ticket, &caminho_anexo, "", &Agora::agora())
            .map_err(texto)
    })
    .await
}

/// Abre um anexo no aplicativo padrão do sistema, restrito a `.ai-kanban/anexos`.
#[tauri::command]
pub async fn kanban_abrir_anexo(
    estado: State<'_, EstadoApp>,
    caminho: String,
) -> Result<(), String> {
    let servico = servico_leitura(&estado)?;
    let raiz = servico.cofre().raiz().to_path_buf();
    em_segundo_plano(move || {
        let real = resolver_anexo_no_disco(&raiz, &caminho)?;
        let bruto = real.to_string_lossy();
        let alvo = bruto.strip_prefix(r"\\?\").unwrap_or(&bruto);

        #[cfg(target_os = "windows")]
        {
            std::process::Command::new("cmd")
                .args(["/C", "start", "", alvo])
                .spawn()
                .map(|_| ())
                .map_err(texto)
        }
        #[cfg(target_os = "macos")]
        {
            std::process::Command::new("open")
                .arg(alvo)
                .spawn()
                .map(|_| ())
                .map_err(texto)
        }
        #[cfg(all(unix, not(target_os = "macos")))]
        {
            std::process::Command::new("xdg-open")
                .arg(alvo)
                .spawn()
                .map(|_| ())
                .map_err(texto)
        }
    })
    .await
}

/// Vincula dois tickets com o tipo de relação informado (grava os dois lados).
#[tauri::command]
pub async fn kanban_vincular_ticket(
    estado: State<'_, EstadoApp>,
    origem: String,
    destino: String,
    tipo: TipoVinculo,
) -> Result<Ticket, String> {
    let servico = servico_gravacao(&estado)?;
    em_segundo_plano(move || {
        let orig = servico
            .achar_caminho_do_ticket(&origem, "")
            .unwrap_or(origem);
        let dest = servico
            .achar_caminho_do_ticket(&destino, &orig)
            .ok_or_else(|| format!("Ticket \"{destino}\" não encontrado."))?;
        servico
            .vincular_tickets(&orig, &dest, tipo, "", &Agora::agora())
            .map_err(texto)
    })
    .await
}

/// Remove o vínculo entre dois tickets nos dois lados.
#[tauri::command]
pub async fn kanban_desvincular_ticket(
    estado: State<'_, EstadoApp>,
    origem: String,
    destino: String,
) -> Result<Ticket, String> {
    let servico = servico_gravacao(&estado)?;
    em_segundo_plano(move || {
        let orig = servico
            .achar_caminho_do_ticket(&origem, "")
            .unwrap_or(origem);
        let dest = servico
            .achar_caminho_do_ticket(&destino, &orig)
            .unwrap_or(destino);
        servico
            .desvincular_tickets(&orig, &dest, "", &Agora::agora())
            .map_err(texto)
    })
    .await
}

/// Vincula ou desvincula uma nota, quadro, log ou ticket de um ticket.
#[tauri::command]
pub async fn kanban_vincular_nota(
    estado: State<'_, EstadoApp>,
    ticket: String,
    nota: String,
    categoria: Option<String>,
    tipo: Option<String>,
    remover: Option<bool>,
) -> Result<Ticket, String> {
    let servico = servico_gravacao(&estado)?;
    em_segundo_plano(move || {
        let agora = Agora::agora();
        let cat = categoria.as_deref().unwrap_or("nota");
        let rm = remover.unwrap_or(false);
        let resultado = match cat {
            "nota" => {
                if rm {
                    let mut t = servico
                        .desvincular_nota(&ticket, &nota, "", &agora)
                        .map_err(texto)?;
                    if let Some(ref np) = servico.achar_caminho_da_nota(&nota, &ticket) {
                        t = servico
                            .desvincular_nota(&ticket, np, "", &agora)
                            .map_err(texto)?;
                    }
                    Ok(t)
                } else {
                    let caminho = servico
                        .achar_caminho_da_nota(&nota, &ticket)
                        .ok_or_else(|| format!("Nota \"{nota}\" não encontrada."))?;
                    servico.vincular_nota(&ticket, &caminho, "", &agora)
                }
            }
            "kanban" => {
                if rm {
                    let mut t = servico
                        .desvincular_kanban(&ticket, &nota, "", &agora)
                        .map_err(texto)?;
                    if let Some(ref bp) = servico.achar_caminho_do_quadro(&nota, &ticket) {
                        t = servico
                            .desvincular_kanban(&ticket, bp, "", &agora)
                            .map_err(texto)?;
                    }
                    Ok(t)
                } else {
                    let caminho = servico
                        .achar_caminho_do_quadro(&nota, &ticket)
                        .ok_or_else(|| format!("Quadro Kanban \"{nota}\" não encontrado."))?;
                    servico.vincular_kanban(&ticket, &caminho, "", &agora)
                }
            }
            "log" => {
                if rm {
                    let mut t = servico
                        .desvincular_log(&ticket, &nota, "", &agora)
                        .map_err(texto)?;
                    if let Some(ref lp) = servico.achar_caminho_do_log(&nota, &ticket) {
                        t = servico
                            .desvincular_log(&ticket, lp, "", &agora)
                            .map_err(texto)?;
                    }
                    Ok(t)
                } else {
                    let caminho = servico
                        .achar_caminho_do_log(&nota, &ticket)
                        .ok_or_else(|| format!("Log \"{nota}\" não encontrado."))?;
                    servico.vincular_log(&ticket, &caminho, "", &agora)
                }
            }
            "ticket" => {
                let origem = servico
                    .achar_caminho_do_ticket(&ticket, "")
                    .unwrap_or(ticket);
                let destino = servico
                    .achar_caminho_do_ticket(&nota, &origem)
                    .ok_or_else(|| format!("Ticket \"{nota}\" não encontrado."))?;
                if rm {
                    servico.desvincular_tickets(&origem, &destino, "", &agora)
                } else {
                    let tv = match tipo.as_deref().unwrap_or("relates") {
                        "blocks" => TipoVinculo::Blocks,
                        "blocked_by" => TipoVinculo::BlockedBy,
                        "duplicates" => TipoVinculo::Duplicates,
                        "duplicated_by" => TipoVinculo::DuplicatedBy,
                        _ => TipoVinculo::Relates,
                    };
                    servico.vincular_tickets(&origem, &destino, tv, "", &agora)
                }
            }
            _ => return Err("Categoria de vínculo inválida.".to_string()),
        };
        resultado.map_err(texto)
    })
    .await
}

/// Desvincula uma nota comum do ticket.
#[tauri::command]
pub async fn kanban_desvincular_nota(
    estado: State<'_, EstadoApp>,
    ticket: String,
    link: String,
) -> Result<Ticket, String> {
    let servico = servico_gravacao(&estado)?;
    em_segundo_plano(move || {
        let agora = Agora::agora();
        let mut t = servico
            .desvincular_nota(&ticket, &link, "", &agora)
            .map_err(texto)?;
        if let Some(ref np) = servico.achar_caminho_da_nota(&link, &ticket) {
            if np != &link {
                t = servico
                    .desvincular_nota(&ticket, np, "", &agora)
                    .map_err(texto)?;
            }
        }
        Ok(t)
    })
    .await
}

/// Vincula um quadro Kanban ao ticket.
#[tauri::command]
pub async fn kanban_vincular_kanban(
    estado: State<'_, EstadoApp>,
    ticket: String,
    quadro: String,
) -> Result<Ticket, String> {
    let servico = servico_gravacao(&estado)?;
    em_segundo_plano(move || {
        let caminho = servico
            .achar_caminho_do_quadro(&quadro, &ticket)
            .unwrap_or(quadro);
        servico
            .vincular_kanban(&ticket, &caminho, "", &Agora::agora())
            .map_err(texto)
    })
    .await
}

/// Desvincula um quadro Kanban do ticket.
#[tauri::command]
pub async fn kanban_desvincular_kanban(
    estado: State<'_, EstadoApp>,
    ticket: String,
    link: String,
) -> Result<Ticket, String> {
    let servico = servico_gravacao(&estado)?;
    em_segundo_plano(move || {
        let agora = Agora::agora();
        let mut t = servico
            .desvincular_kanban(&ticket, &link, "", &agora)
            .map_err(texto)?;
        if let Some(ref bp) = servico.achar_caminho_do_quadro(&link, &ticket) {
            if bp != &link {
                t = servico
                    .desvincular_kanban(&ticket, bp, "", &agora)
                    .map_err(texto)?;
            }
        }
        Ok(t)
    })
    .await
}

/// Vincula um log do AI Log Manager ao ticket.
#[tauri::command]
pub async fn kanban_vincular_log(
    estado: State<'_, EstadoApp>,
    ticket: String,
    log: String,
) -> Result<Ticket, String> {
    let servico = servico_gravacao(&estado)?;
    em_segundo_plano(move || {
        let caminho = servico.achar_caminho_do_log(&log, &ticket).unwrap_or(log);
        servico
            .vincular_log(&ticket, &caminho, "", &Agora::agora())
            .map_err(texto)
    })
    .await
}

/// Desvincula um log de conversa do ticket.
#[tauri::command]
pub async fn kanban_desvincular_log(
    estado: State<'_, EstadoApp>,
    ticket: String,
    link: String,
) -> Result<Ticket, String> {
    let servico = servico_gravacao(&estado)?;
    em_segundo_plano(move || {
        let agora = Agora::agora();
        let mut t = servico
            .desvincular_log(&ticket, &link, "", &agora)
            .map_err(texto)?;
        if let Some(ref lp) = servico.achar_caminho_do_log(&link, &ticket) {
            if lp != &link {
                t = servico
                    .desvincular_log(&ticket, lp, "", &agora)
                    .map_err(texto)?;
            }
        }
        Ok(t)
    })
    .await
}

/// Arquiva um card (vira nota arquivada e sai da coluna) e devolve o quadro relido.
#[tauri::command]
pub async fn kanban_arquivar_card(
    estado: State<'_, EstadoApp>,
    quadro: String,
    id_card: String,
) -> Result<Quadro, String> {
    let servico = servico_gravacao(&estado)?;
    em_segundo_plano(move || {
        servico
            .arquivar_card_do_quadro(&quadro, &id_card, &Agora::agora())
            .map_err(texto)
    })
    .await
}

/// Tira um card do quadro (a nota do ticket continua no cofre).
#[tauri::command]
pub async fn kanban_excluir_card(
    estado: State<'_, EstadoApp>,
    quadro: String,
    coluna: Option<String>,
    id_card: String,
) -> Result<Quadro, String> {
    let servico = servico_gravacao(&estado)?;
    em_segundo_plano(move || {
        let col = match coluna {
            Some(c) if !c.trim().is_empty() => c,
            _ => {
                let q = servico.obter_quadro(&quadro).map_err(texto)?;
                q.columns
                    .iter()
                    .find(|c| c.cards.iter().any(|card| card.id == id_card))
                    .map(|c| c.name.clone())
                    .unwrap_or_default()
            }
        };
        servico
            .excluir_card_do_quadro(&quadro, &col, &id_card)
            .map_err(texto)
    })
    .await
}

/// Restaura um card arquivado (pelo índice em `kanban_listar_arquivados`) para a coluna de origem.
#[tauri::command]
pub async fn kanban_restaurar_card(
    estado: State<'_, EstadoApp>,
    quadro: String,
    indice: usize,
) -> Result<Quadro, String> {
    let servico = servico_gravacao(&estado)?;
    em_segundo_plano(move || {
        servico
            .restaurar_card_do_quadro(&quadro, indice, &Agora::agora())
            .map_err(texto)
    })
    .await
}

/// Tira um ticket da lista de arquivados sem devolvê-lo ao quadro (o arquivo do ticket continua).
#[tauri::command]
pub async fn kanban_excluir_arquivado(
    estado: State<'_, EstadoApp>,
    quadro: String,
    ticket: String,
) -> Result<Quadro, String> {
    let servico = servico_gravacao(&estado)?;
    em_segundo_plano(move || {
        servico
            .excluir_card_arquivado(&quadro, &ticket, "", &Agora::agora())
            .map_err(texto)
    })
    .await
}

/// Gerencia as colunas: `adicionar`, `renomear`, `excluir`, `concluida` (`valor` = "sim"/"nao")
/// e `mover` (`valor` = índice de destino; `coluna` = índice de origem ou nome da coluna).
#[tauri::command]
pub async fn kanban_coluna(
    estado: State<'_, EstadoApp>,
    quadro: String,
    acao: String,
    coluna: String,
    valor: Option<String>,
) -> Result<Quadro, String> {
    let servico = servico_gravacao(&estado)?;
    em_segundo_plano(move || {
        let agora = Agora::agora();
        let valor = valor.unwrap_or_default();
        match acao.as_str() {
            "adicionar" => servico.criar_coluna(&quadro, &coluna, &agora),
            "renomear" => servico.renomear_coluna_do_quadro(&quadro, &coluna, &valor, "", &agora),
            "excluir" => servico.excluir_coluna_do_quadro(&quadro, &coluna, &agora),
            "concluida" => {
                servico.definir_coluna_concluida_no_quadro(&quadro, &coluna, valor == "sim", &agora)
            }
            "concluir_card" => {
                servico.definir_conclusao_do_card(&quadro, &coluna, valor == "sim", "", &agora)
            }
            "mover" => {
                let para = valor
                    .parse::<usize>()
                    .map_err(|_| "Posição de coluna inválida.".to_string())?;
                let nome_col = if let Ok(de) = coluna.parse::<usize>() {
                    let q = servico.obter_quadro(&quadro).map_err(texto)?;
                    q.columns
                        .get(de)
                        .map(|c| c.name.clone())
                        .ok_or_else(|| "Posição de coluna inválida.".to_string())?
                } else {
                    coluna
                };
                servico.mover_coluna_do_quadro(&quadro, &nome_col, para)
            }
            _ => return Err("Ação de coluna inválida.".to_string()),
        }
        .map_err(texto)
    })
    .await
}

/// Lista as skills do Claude e do Antigravity descobertas no disco (com cache em memória; leitura em qualquer rota).
#[tauri::command]
pub async fn kanban_skills_listar(
    estado: State<'_, EstadoApp>,
    atualizar: bool,
) -> Result<Vec<SkillDescoberta>, String> {
    let servico = servico_leitura(&estado)?;
    let cache = Arc::clone(&estado.skills_kanban);
    em_segundo_plano(move || {
        let raiz = servico.cofre().raiz().to_path_buf();
        if !atualizar {
            let guarda = cache.lock().unwrap_or_else(PoisonError::into_inner);
            if let Some((cached_raiz, lista)) = guarda.as_ref() {
                if cached_raiz == &raiz {
                    return Ok(lista.clone());
                }
            }
        }
        let lista = match servico.fonte_de_skills() {
            Some(fonte) if fonte.suportada() => fonte.listar(),
            _ => Vec::new(),
        };
        let mut guarda = cache.lock().unwrap_or_else(PoisonError::into_inner);
        *guarda = Some((raiz, lista.clone()));
        Ok(lista)
    })
    .await
}

/// Ativa ou desativa skills de um agente no ticket e devolve o ticket atualizado (só na rota Serviço).
#[tauri::command]
pub async fn kanban_skills_definir(
    estado: State<'_, EstadoApp>,
    ticket: String,
    harness: String,
    ativar: Vec<String>,
    desativar: Vec<String>,
) -> Result<Ticket, String> {
    let servico = servico_gravacao(&estado)?;
    em_segundo_plano(move || {
        let ativar_refs: Vec<&str> = ativar.iter().map(String::as_str).collect();
        let desativar_refs: Vec<&str> = desativar.iter().map(String::as_str).collect();
        servico
            .definir_skills_do_ticket(
                &ticket,
                &harness,
                &ativar_refs,
                &desativar_refs,
                "",
                &Agora::agora(),
            )
            .map_err(texto)
    })
    .await
}

/// Marca ou desmarca uma skill favorita no `data.json` do plugin (só na rota Serviço).
#[tauri::command]
pub async fn kanban_skills_favoritar(
    estado: State<'_, EstadoApp>,
    harness: String,
    nome: String,
    favorita: bool,
) -> Result<SkillsFavoritas, String> {
    let servico = servico_gravacao(&estado)?;
    em_segundo_plano(move || {
        servico
            .definir_favorita(&harness, &nome, favorita)
            .map_err(texto)
    })
    .await
}

/// Analisa texto livre (URLs e chaves Jira) e resolve a instância de cada referência (leitura em qualquer rota).
#[tauri::command]
pub async fn kanban_jira_resolver(
    estado: State<'_, EstadoApp>,
    texto: String,
) -> Result<Vec<LinhaReferenciaJira>, String> {
    let servico = servico_leitura(&estado)?;
    em_segundo_plano(move || {
        let instancias = carregar_instancias_jira(servico.cofre());
        let prefixos = carregar_prefixos_jira(servico.cofre());
        Ok(resolver_linhas_jira(&texto, &instancias, &prefixos))
    })
    .await
}

/// Importa um ticket do Jira para uma coluna do quadro (somente leitura no Jira; grava só no cofre na rota Serviço).
#[tauri::command]
pub async fn kanban_jira_importar(
    estado: State<'_, EstadoApp>,
    quadro: String,
    coluna: String,
    referencia: String,
    instancia: Option<String>,
) -> Result<TicketJiraImportado, String> {
    let servico = servico_gravacao(&estado)?;
    let agora = Agora::agora();
    servico
        .adicionar_ticket_do_jira(
            &quadro,
            &coluna,
            &referencia,
            instancia.as_deref(),
            "",
            &agora,
        )
        .await
        .map_err(texto)
}

/// Re-lê uma issue do Jira e atualiza somente os campos oriundos do Jira no ticket (só na rota Serviço).
#[tauri::command]
pub async fn kanban_jira_atualizar(
    estado: State<'_, EstadoApp>,
    ticket: String,
    quadro: String,
) -> Result<Ticket, String> {
    let servico = servico_gravacao(&estado)?;
    let agora = Agora::agora();
    servico
        .atualizar_ticket_do_jira(&ticket, &quadro, "", &agora)
        .await
        .map_err(texto)
}

/// Atualiza todos os tickets do Jira presentes nas colunas do quadro (só na rota Serviço).
#[tauri::command]
pub async fn kanban_jira_atualizar_todos(
    estado: State<'_, EstadoApp>,
    quadro: String,
) -> Result<ResultadoAtualizacaoJira, String> {
    let servico = servico_gravacao(&estado)?;
    servico
        .atualizar_todos_jira(&quadro, "", &Agora::agora())
        .await
        .map_err(texto)
}

/// Esquemas de deep link permitidos para abertura externa de agentes.
const ESQUEMAS_URI_AGENTE: [&str; 2] = ["claude://", "codex://"];

/// Valida estritamente que a URI usa um esquema de agente permitido (`claude://` ou `codex://`).
fn validar_uri_agente(uri: &str) -> Result<String, String> {
    let limpa = uri.trim();
    if limpa.is_empty() || limpa.chars().any(char::is_control) {
        return Err("URI de agente inválida.".to_string());
    }
    let resto = ESQUEMAS_URI_AGENTE
        .iter()
        .find_map(|esquema| limpa.strip_prefix(esquema));
    match resto {
        Some(corpo) if !corpo.is_empty() => Ok(limpa.to_string()),
        _ => Err("Esquema de URI de agente não permitido. Use claude:// ou codex://.".to_string()),
    }
}

/// Devolve o caminho da pasta do cofre configurado (somente leitura, funciona em qualquer rota).
#[tauri::command]
pub async fn kanban_pasta_cofre(estado: State<'_, EstadoApp>) -> Result<String, String> {
    let pasta = pasta_do_cofre(&estado).await?;
    let texto_pasta = pasta.to_string_lossy();
    Ok(texto_pasta
        .strip_prefix(r"\\?\")
        .unwrap_or(&texto_pasta)
        .to_string())
}

/// Abre um deep link de agente no sistema operacional.
#[tauri::command]
pub async fn kanban_abrir_uri_agente(uri: String) -> Result<(), String> {
    let alvo = validar_uri_agente(&uri)?;
    em_segundo_plano(move || {
        #[cfg(target_os = "windows")]
        {
            use windows::core::PCWSTR;
            use windows::Win32::UI::Shell::ShellExecuteW;
            use windows::Win32::UI::WindowsAndMessaging::SW_SHOWNORMAL;

            let op_utf16: Vec<u16> = "open\0".encode_utf16().collect();
            let alvo_utf16: Vec<u16> = alvo.encode_utf16().chain(std::iter::once(0)).collect();
            // SAFETY: os ponteiros UTF-16 terminam em NUL e permanecem válidos durante toda a chamada.
            let resultado = unsafe {
                ShellExecuteW(
                    None,
                    PCWSTR(op_utf16.as_ptr()),
                    PCWSTR(alvo_utf16.as_ptr()),
                    PCWSTR::null(),
                    PCWSTR::null(),
                    SW_SHOWNORMAL,
                )
            };
            if (resultado.0 as isize) <= 32 {
                return Err(format!(
                    "Não foi possível abrir o agente no sistema (código {}).",
                    resultado.0 as isize
                ));
            }
            Ok(())
        }
        #[cfg(target_os = "macos")]
        {
            std::process::Command::new("open")
                .arg(&alvo)
                .spawn()
                .map(|_| ())
                .map_err(texto)
        }
        #[cfg(all(unix, not(target_os = "macos")))]
        {
            std::process::Command::new("xdg-open")
                .arg(&alvo)
                .spawn()
                .map(|_| ())
                .map_err(texto)
        }
    })
    .await
}

#[cfg(test)]
mod testes {
    use super::*;

    #[test]
    fn edicao_aceita_campos_ausentes() {
        let edicao: EdicaoTicket = serde_json::from_str(r#"{"prazo":"2026-12-01"}"#).unwrap();
        assert_eq!(edicao.prazo.as_deref(), Some("2026-12-01"));
        assert!(edicao.status.is_none());
        assert!(edicao.etiquetas.is_none());
    }

    #[test]
    fn validar_uri_agente_aceita_esquemas_permitidos() {
        assert_eq!(
            validar_uri_agente("claude://code/new?q=teste&folder=C%3A%5Ccofre"),
            Ok("claude://code/new?q=teste&folder=C%3A%5Ccofre".to_string())
        );
        assert_eq!(
            validar_uri_agente("  codex://new?q=demanda  "),
            Ok("codex://new?q=demanda".to_string())
        );

        for invalida in [
            "",
            "   ",
            "claude://",
            "codex://",
            "http://exemplo.com",
            "https://claude.ai",
            "file:///C:/Windows/System32/cmd.exe",
            "javascript:alert(1)",
            "cmd://calc",
            "CLAUDE://code/new",
            "claude://code/new\ncalc.exe",
        ] {
            assert!(
                validar_uri_agente(invalida).is_err(),
                "URI deveria ser recusada: {invalida:?}"
            );
        }
    }
}
