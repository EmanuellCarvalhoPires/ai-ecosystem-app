//! Catálogo e despacho das 19 tools MCP do módulo nativo `ai-kanban`.

use std::sync::Arc;

use ai_ecosystem_core::catalogo::ToolCatalogo;
use serde::Deserialize;
use serde_json::{json, Map, Value};

use crate::contexto_regras::instrucao_nota_contexto;
use crate::operacoes::{AcaoChecklist, AlvoChecklist};
use crate::quadro::analisar_link_de_coluna;
use crate::servico::{AlteracoesTicket, OpcoesNovoTicket, ServicoKanban};
use crate::skills::{harness_valido, instrucao_de_skills, TicketSkillStatus};
use crate::ticket::{Agora, LEGENDA_CONTEXTO_REGRAS};
use crate::tipos::{Card, Coluna, HarnessSkill, Quadro, Ticket, TipoVinculo};

const TOOLS_JSON: &str = include_str!("tools.json");

const TIPOS_VINCULO_VALIDOS: [&str; 5] = [
    "relates",
    "blocks",
    "blocked_by",
    "duplicates",
    "duplicated_by",
];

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

/// Carrega o catálogo completo das 19 tools do `ai-kanban` a partir de `tools.json`.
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

/// Nome que assina histórico e comentários quando a chamada vem de uma IA via MCP (`aiAuthorFor`).
pub fn autor_da_ia(agente: &str, explicito: Option<&str>) -> String {
    if let Some(exp) = explicito.map(str::trim).filter(|s| !s.is_empty()) {
        return exp.to_string();
    }

    let limpo = agente.trim();
    if limpo.is_empty() {
        return "IA".to_string();
    }

    let minusculo = limpo.to_ascii_lowercase();
    if minusculo == "claude-code" || minusculo.contains("claude") {
        return "Claude".to_string();
    }
    if minusculo == "antigravity"
        || minusculo.contains("gemini")
        || minusculo.contains("antigravity")
    {
        return "Gemini".to_string();
    }

    limpo.to_string()
}

/// Nome canônico do agente gravado em `assignee` (sem sobrescrever `members` humanos).
pub fn assignee_da_ia(agente: &str, explicito: Option<&str>) -> Option<String> {
    if let Some(exp) = explicito.map(str::trim).filter(|s| !s.is_empty()) {
        return Some(exp.to_string());
    }
    let limpo = agente.trim();
    if limpo.is_empty() {
        return None;
    }
    let minusculo = limpo.to_ascii_lowercase();
    if minusculo.contains("antigravity") {
        return Some("Antigravity".to_string());
    }
    if minusculo.contains("claude") {
        return Some("Claude".to_string());
    }
    if minusculo.contains("gemini") {
        return Some("Gemini".to_string());
    }
    Some(limpo.to_string())
}

fn aplicar_assignee_se_ia(
    servico: &ServicoKanban,
    ticket: Ticket,
    assignee_ia: Option<&str>,
    agora: &Agora,
) -> Result<Ticket, String> {
    let Some(nome) = assignee_ia.map(str::trim).filter(|s| !s.is_empty()) else {
        return Ok(ticket);
    };
    if ticket.assignee.as_deref() == Some(nome) {
        return Ok(ticket);
    }
    servico
        .definir_assignee(&ticket.file_path, Some(nome), agora)
        .map_err(|e| e.to_string())
}

/// Determina o harness alvo de skills a partir do argumento explícito ou do agente chamador (`skillHarnessFor`).
pub fn harness_da_ia(agente: &str, explicito: Option<&str>) -> Result<HarnessSkill, String> {
    if let Some(exp) = explicito.map(str::trim).filter(|s| !s.is_empty()) {
        let minusculo = exp.to_ascii_lowercase();
        return harness_valido(&minusculo).ok_or_else(|| {
            format!("Harness inválido: \"{exp}\". Use \"claude\" ou \"antigravity\".")
        });
    }

    let minusculo = agente.trim().to_ascii_lowercase();
    if minusculo == "claude-code" || minusculo.contains("claude") {
        return Ok(HarnessSkill::Claude);
    }
    if minusculo == "antigravity"
        || minusculo.contains("gemini")
        || minusculo.contains("antigravity")
    {
        return Ok(HarnessSkill::Antigravity);
    }

    Err("Informe o parâmetro \"harness\" (\"claude\" ou \"antigravity\").".to_string())
}

/// Monta a instrução obrigatória quando o ticket possui logs vinculados (`logsInstruction`).
pub fn instrucao_de_logs(ticket: &Ticket) -> Option<String> {
    if ticket.logs.is_empty() {
        return None;
    }

    let lista = ticket
        .logs
        .iter()
        .map(|l| l.path.clone().unwrap_or_else(|| format!("{}.md", l.link)))
        .collect::<Vec<_>>()
        .join("; ");

    Some(format!(
        "OBRIGATÓRIO: este ticket tem {} log(s) vinculado(s) (campo \"logs\"): {lista}. Antes de executar a demanda, leia o conteúdo COMPLETO de cada log (get_section/read sem recortar, sem pular trechos; se for longo, leia em intervalos de linhas até o fim). Eles contêm o contexto necessário e a demanda não deve ser executada sem lê-los.",
        ticket.logs.len()
    ))
}

fn formatar_json(valor: &Value) -> Result<String, String> {
    serde_json::to_string(valor).map_err(|e| e.to_string())
}

fn valor_para_texto_js(val: &Value) -> String {
    match val {
        Value::Null => "null".to_string(),
        Value::Bool(b) => b.to_string(),
        Value::Number(n) => n.to_string(),
        Value::String(s) => s.clone(),
        Value::Array(arr) => arr
            .iter()
            .map(valor_para_texto_js)
            .collect::<Vec<_>>()
            .join(","),
        Value::Object(_) => "[object Object]".to_string(),
    }
}

fn texto_arg(val: Option<&Value>) -> String {
    match val {
        Some(Value::String(s)) => s.trim().to_string(),
        Some(Value::Number(n)) => n.to_string(),
        _ => String::new(),
    }
}

fn string_arg(args: &Value, campo: &str) -> String {
    match args.get(campo) {
        None => "undefined".to_string(),
        Some(val) => valor_para_texto_js(val),
    }
}

fn string_opcional_truthy(args: &Value, campo: &str) -> Option<String> {
    match args.get(campo) {
        None | Some(Value::Null) | Some(Value::Bool(false)) => None,
        Some(Value::String(s)) if s.is_empty() => None,
        Some(Value::Number(n)) if n.as_f64() == Some(0.0) => None,
        Some(val) => Some(valor_para_texto_js(val)),
    }
}

fn eh_truthy(val: Option<&Value>) -> bool {
    match val {
        None | Some(Value::Null) => false,
        Some(Value::Bool(b)) => *b,
        Some(Value::String(s)) => !s.is_empty(),
        Some(Value::Number(n)) => n.as_f64().is_some_and(|x| x != 0.0 && !x.is_nan()),
        Some(Value::Array(_)) | Some(Value::Object(_)) => true,
    }
}

fn lista_strings(args: &Value, campo: &str) -> Option<Vec<String>> {
    let arr = args.get(campo)?.as_array()?;
    Some(arr.iter().map(valor_para_texto_js).collect())
}

fn chave_harness(harness: HarnessSkill) -> &'static str {
    match harness {
        HarnessSkill::Claude => "claude",
        HarnessSkill::Antigravity => "antigravity",
    }
}

fn ticket_para_ia(
    ticket: &Ticket,
    skills_resolvidas: Option<&[TicketSkillStatus]>,
    nota_contexto: Option<&str>,
) -> Result<Value, String> {
    let logs = instrucao_de_logs(ticket);
    let arquivado = ticket.archived.unwrap_or(false);

    let (instrucao_skills, skills_val) = match skills_resolvidas {
        Some(status) if !status.is_empty() => (
            instrucao_de_skills(status),
            serde_json::to_value(status).map_err(|e| e.to_string())?,
        ),
        _ => {
            let temporarias: Vec<TicketSkillStatus> = ticket
                .skills
                .iter()
                .map(|s| TicketSkillStatus {
                    harness: s.harness,
                    name: s.name.clone(),
                    found: None,
                    path: None,
                })
                .collect();
            (
                instrucao_de_skills(&temporarias),
                serde_json::to_value(&ticket.skills).map_err(|e| e.to_string())?,
            )
        }
    };

    let mut rest = match serde_json::to_value(ticket).map_err(|e| e.to_string())? {
        Value::Object(mapa) => mapa,
        _ => Map::new(),
    };
    rest.shift_remove("archived");
    // Atualiza `skills` na mesma posição preservando a ordem do objeto espalhado do JS.
    rest.insert("skills".to_string(), skills_val);

    let mut saida = Map::new();
    if let Some(inst) = instrucao_skills {
        saida.insert("instrucao_skills".to_string(), Value::String(inst));
    }
    if let Some(inst_logs) = logs {
        saida.insert("instrucao_logs".to_string(), Value::String(inst_logs));
    }
    saida.insert(
        "instrucao_contexto_regras".to_string(),
        Value::String(format!(
            "Campo \"context_rules\" (Contexto e Regras): {LEGENDA_CONTEXTO_REGRAS} Para registrar uma decisão, use kanban_update_ticket com o parâmetro context_rules contendo o texto completo (substitui o atual)."
        )),
    );
    if let Some(caminho) = nota_contexto {
        saida.insert(
            "instrucao_contexto_regras_nota".to_string(),
            Value::String(instrucao_nota_contexto(caminho)),
        );
        saida.insert(
            "contexto_regras_nota".to_string(),
            Value::String(caminho.to_string()),
        );
    }
    saida.insert("arquivado".to_string(), Value::Bool(arquivado));
    for (chave, valor) in rest {
        saida.insert(chave, valor);
    }

    Ok(Value::Object(saida))
}

/// Resumo mínimo devolvido pelas tools de escrita: identifica o ticket sem ecoar o corpo inteiro.
fn resumo_escrita(ticket: &Ticket) -> Map<String, Value> {
    let mut obj = Map::new();
    obj.insert("sucesso".to_string(), Value::Bool(true));
    if let Some(key) = ticket.key.as_ref() {
        obj.insert("key".to_string(), Value::String(key.clone()));
    }
    let titulo = ticket
        .title
        .clone()
        .unwrap_or_else(|| ticket.file_title.clone());
    obj.insert("title".to_string(), Value::String(titulo));
    obj.insert("status".to_string(), Value::String(ticket.status.clone()));
    obj.insert(
        "filePath".to_string(),
        Value::String(ticket.file_path.clone()),
    );
    obj
}

/// Com `detalhe: true`, acrescenta o ticket completo ao retorno (campo `ticket`).
fn acrescentar_detalhe(
    obj: &mut Map<String, Value>,
    args: &Value,
    ticket: &Ticket,
    skills_resolvidas: Option<&[TicketSkillStatus]>,
) -> Result<(), String> {
    if eh_truthy(args.get("detalhe")) {
        let valor = match skills_resolvidas {
            Some(status) => ticket_para_ia(ticket, Some(status), None)?,
            None => serde_json::to_value(ticket).map_err(|e| e.to_string())?,
        };
        obj.insert("ticket".to_string(), valor);
    }
    Ok(())
}

fn nota_skills_para_cards(cards: &[Card], escopo: &str) -> Option<String> {
    let qtd = cards
        .iter()
        .filter(|card| {
            card.ticket_data
                .as_ref()
                .is_some_and(|t| !t.skills.is_empty())
        })
        .count();
    if qtd == 0 {
        return None;
    }

    Some(format!(
        "OBRIGATÓRIO: {qtd} card(s) {escopo} têm skills de IA ativadas pelo usuário (campo \"skillsAtivas\"). Antes de executar a demanda de um desses tickets, leia-o com kanban_get_ticket e carregue as skills indicadas em 'instrucao_skills' (Claude: Skill tool com o nome; Antigravity: carregue a skill pelo nome)."
    ))
}

fn nota_skills_do_quadro(quadro: &Quadro, arquivados: &[Card]) -> Option<String> {
    let mut todos: Vec<Card> = quadro
        .columns
        .iter()
        .flat_map(|c| c.cards.iter().cloned())
        .collect();
    todos.extend(arquivados.iter().cloned());
    nota_skills_para_cards(&todos, "deste quadro")
}

fn nota_ordem_da_coluna(qtd_cards: usize) -> Option<String> {
    if qtd_cards == 0 {
        return None;
    }
    Some(
        "OBRIGATÓRIO: os cards desta coluna estão ordenados pela posição definida pelo usuário no quadro (campo \"position\", começando em 1, do topo para a base). Execute as demandas rigorosamente nessa ordem (1, 2, 3...), sem reordenar."
            .to_string(),
    )
}

fn nota_ordem_do_quadro(quadro: &Quadro) -> Option<String> {
    let tem_cards = quadro.columns.iter().any(|c| !c.cards.is_empty());
    if !tem_cards {
        return None;
    }
    Some(
        "OBRIGATÓRIO: dentro de cada coluna, os cards estão ordenados pela posição definida pelo usuário no quadro (campo \"position\", começando em 1, do topo para a base). Ao executar demandas de uma coluna ou do quadro, siga rigorosamente essa ordem (1, 2, 3...), sem reordenar."
            .to_string(),
    )
}

fn resumo_card(card: &Card, posicao: usize) -> Value {
    let mut obj = Map::new();
    obj.insert("position".to_string(), Value::from(posicao));
    obj.insert("title".to_string(), Value::String(card.title.clone()));
    obj.insert("isTicket".to_string(), Value::Bool(card.is_ticket));

    if let Some(ref note_path) = card.note_path {
        obj.insert("notePath".to_string(), Value::String(note_path.clone()));
    }

    if let Some(ref td) = card.ticket_data {
        obj.insert("status".to_string(), Value::String(td.status.clone()));
        obj.insert(
            "labels".to_string(),
            Value::Array(td.labels.iter().cloned().map(Value::String).collect()),
        );
        if let Some(ref dates) = td.dates {
            if let Some(ref due) = dates.due {
                obj.insert("due".to_string(), Value::String(due.clone()));
            }
            if let Some(completed) = dates.completed {
                obj.insert("completed".to_string(), Value::Bool(completed));
            }
        }
        obj.insert(
            "members".to_string(),
            Value::Array(td.members.iter().cloned().map(Value::String).collect()),
        );
        if let Some(ref assignee) = td.assignee {
            if !assignee.is_empty() {
                obj.insert("assignee".to_string(), Value::String(assignee.clone()));
            }
        }
        obj.insert(
            "checklistsCount".to_string(),
            Value::from(td.checklists.len()),
        );
        obj.insert("commentsCount".to_string(), Value::from(td.comments.len()));
        if !td.skills.is_empty() {
            let ativas = td
                .skills
                .iter()
                .map(|s| Value::String(format!("{}:{}", chave_harness(s.harness), s.name)))
                .collect();
            obj.insert("skillsAtivas".to_string(), Value::Array(ativas));
        }
        if let Some(ref modelo) = td.agent_model {
            if !modelo.is_empty() {
                obj.insert("agentModel".to_string(), Value::String(modelo.clone()));
            }
        }
        if let Some(ref esforco) = td.agent_effort {
            if !esforco.is_empty() {
                obj.insert("agentEffort".to_string(), Value::String(esforco.clone()));
            }
        }
    }

    Value::Object(obj)
}

fn encontrar_coluna<'a>(quadro: &'a Quadro, nome: &str) -> Option<&'a Coluna> {
    if let Some(exata) = quadro.columns.iter().find(|c| c.name == nome) {
        return Some(exata);
    }
    let procurada = nome.trim().to_lowercase();
    quadro
        .columns
        .iter()
        .find(|c| c.name.trim().to_lowercase() == procurada)
}

fn parse_tipo_vinculo(tipo: &str) -> Result<TipoVinculo, String> {
    match tipo {
        "relates" => Ok(TipoVinculo::Relates),
        "blocks" => Ok(TipoVinculo::Blocks),
        "blocked_by" => Ok(TipoVinculo::BlockedBy),
        "duplicates" => Ok(TipoVinculo::Duplicates),
        "duplicated_by" => Ok(TipoVinculo::DuplicatedBy),
        _ => Err(format!(
            "Tipo de vínculo inválido: \"{tipo}\". Use: {}.",
            TIPOS_VINCULO_VALIDOS.join(", ")
        )),
    }
}

/// Acrescenta o caminho da nota de Contexto e Regras do quadro e a instrução para lê-la, se a nota existir.
fn inserir_nota_contexto(
    obj: &mut Map<String, Value>,
    servico: &ServicoKanban,
    caminho_quadro: &str,
) {
    if let Some(caminho) = servico.nota_contexto_do_quadro(caminho_quadro) {
        obj.insert(
            "instrucao_contexto_regras_nota".to_string(),
            Value::String(instrucao_nota_contexto(&caminho)),
        );
        obj.insert("contexto_regras_nota".to_string(), Value::String(caminho));
    }
}

fn executar_list_boards(servico: &ServicoKanban) -> Result<String, String> {
    let boards = servico.listar_quadros();
    formatar_json(&json!({
        "total": boards.len(),
        "boards": boards,
    }))
}

fn executar_get_board(
    servico: &ServicoKanban,
    args: &Value,
    agora: &Agora,
) -> Result<String, String> {
    let board_path = string_arg(args, "board_path");
    let board = servico
        .obter_quadro_com_agora(&board_path, agora)
        .map_err(|e| e.to_string())?;
    // AIE-94: os arquivados vêm das notas dos tickets, não mais do `.md` do quadro.
    let arquivados = servico
        .listar_arquivados(&board_path, agora)
        .map_err(|e| e.to_string())?;
    let skills_note = nota_skills_do_quadro(&board, &arquivados);

    let archived: Vec<Value> = arquivados
        .iter()
        .map(|card| {
            let mut item = Map::new();
            let title = card
                .ticket_data
                .as_ref()
                .and_then(|t| t.title.clone())
                .unwrap_or_else(|| card.title.clone());
            item.insert("title".to_string(), Value::String(title));
            if let Some(key) = card
                .ticket_data
                .as_ref()
                .and_then(|t| t.key.clone())
                .or_else(|| card.key.clone())
            {
                item.insert("key".to_string(), Value::String(key));
            }
            if let Some(ref np) = card.note_path {
                item.insert("notePath".to_string(), Value::String(np.clone()));
            }
            if let Some(ref col) = card.archived_from {
                item.insert("fromColumn".to_string(), Value::String(col.clone()));
            }
            Value::Object(item)
        })
        .collect();

    let columns: Vec<Value> = board
        .columns
        .iter()
        .map(|c| {
            let cards: Vec<Value> = c
                .cards
                .iter()
                .enumerate()
                .map(|(idx, card)| resumo_card(card, idx + 1))
                .collect();
            json!({
                "name": c.name,
                "done": c.done.unwrap_or(false),
                "cardsCount": c.cards.len(),
                "cards": cards,
            })
        })
        .collect();

    let ordem_note = nota_ordem_do_quadro(&board);
    let mut obj = Map::new();
    obj.insert("title".to_string(), Value::String(board.title));
    obj.insert("filePath".to_string(), Value::String(board.file_path));
    obj.insert("archivedCount".to_string(), Value::from(arquivados.len()));
    obj.insert("archived".to_string(), Value::Array(archived));
    obj.insert("columns".to_string(), Value::Array(columns));
    if let Some(nota) = ordem_note {
        obj.insert("instrucao_ordem".to_string(), Value::String(nota));
    }
    if let Some(nota) = skills_note {
        obj.insert("instrucao_skills".to_string(), Value::String(nota));
    }

    formatar_json(&Value::Object(obj))
}

fn executar_get_column(
    servico: &ServicoKanban,
    args: &Value,
    agora: &Agora,
) -> Result<String, String> {
    let link = texto_arg(args.get("link"));
    let mut board_path = texto_arg(args.get("board_path"));
    let mut column_name = texto_arg(args.get("column"));

    if !link.is_empty() {
        let parsed = analisar_link_de_coluna(&link).map_err(|e| e.to_string())?;
        board_path = parsed.board_path;
        column_name = parsed.column;
    }

    if board_path.is_empty() {
        return Err("Informe o 'link' da coluna ou 'board_path' + 'column'.".to_string());
    }
    if column_name.is_empty() {
        return Err(
            "O link não aponta para uma coluna (falta o '#<coluna>'); informe também 'column'."
                .to_string(),
        );
    }

    let board = servico
        .obter_quadro_com_agora(&board_path, agora)
        .map_err(|e| e.to_string())?;
    let Some(column) = encontrar_coluna(&board, &column_name) else {
        let disponiveis: Vec<String> = board
            .columns
            .iter()
            .map(|c| format!("\"{}\"", c.name))
            .collect();
        let lista = if disponiveis.is_empty() {
            "(nenhuma)".to_string()
        } else {
            disponiveis.join(", ")
        };
        return Err(format!(
            "Coluna \"{column_name}\" não encontrada no quadro \"{}\". Colunas disponíveis: {lista}.",
            board.file_path
        ));
    };

    let skills_note = nota_skills_para_cards(&column.cards, "desta coluna");
    let ordem_note = nota_ordem_da_coluna(column.cards.len());
    let cards: Vec<Value> = column
        .cards
        .iter()
        .enumerate()
        .map(|(idx, card)| resumo_card(card, idx + 1))
        .collect();
    let board_path_resolvido = board.file_path.clone();
    let col_name = column.name.clone();
    let col_done = column.done.unwrap_or(false);
    let cards_count = column.cards.len();

    let mut obj = Map::new();
    obj.insert("board".to_string(), Value::String(board.title));
    obj.insert("filePath".to_string(), Value::String(board.file_path));
    obj.insert("name".to_string(), Value::String(col_name));
    obj.insert("done".to_string(), Value::Bool(col_done));
    obj.insert("cardsCount".to_string(), Value::from(cards_count));
    obj.insert("cards".to_string(), Value::Array(cards));
    if let Some(nota) = ordem_note {
        obj.insert("instrucao_ordem".to_string(), Value::String(nota));
    }
    if let Some(nota) = skills_note {
        obj.insert("instrucao_skills".to_string(), Value::String(nota));
    }
    inserir_nota_contexto(&mut obj, servico, &board_path_resolvido);

    formatar_json(&Value::Object(obj))
}

fn executar_get_ticket(
    servico: &ServicoKanban,
    args: &Value,
    agora: &Agora,
) -> Result<String, String> {
    let ticket_path = string_arg(args, "ticket_path");
    let board_path = string_opcional_truthy(args, "board_path").unwrap_or_default();
    let ticket = servico
        .obter_ticket_com_agora(&ticket_path, &board_path, agora)
        .map_err(|e| e.to_string())?
        .ok_or_else(|| format!("Ticket \"{ticket_path}\" não encontrado."))?;

    let status_skills = servico.resolver_skills(&ticket);
    let nota_contexto = servico.nota_contexto_do_ticket(&ticket.file_path, &board_path);
    let corpo = ticket_para_ia(&ticket, Some(&status_skills), nota_contexto.as_deref())?;
    formatar_json(&corpo)
}

fn executar_create_ticket(
    servico: &ServicoKanban,
    args: &Value,
    autor_efetivo: &str,
    assignee_ia: Option<&str>,
    agora: &Agora,
) -> Result<String, String> {
    let board_path = string_arg(args, "board_path");
    let column = string_arg(args, "column");
    let title = string_arg(args, "title");

    let kanban = if let Some(ref_kanban) = string_opcional_truthy(args, "kanban") {
        let encontrado = servico
            .achar_caminho_do_quadro(&ref_kanban, &board_path)
            .ok_or_else(|| format!("Quadro Kanban \"{ref_kanban}\" não encontrado."))?;
        Some(encontrado)
    } else {
        None
    };

    let custom_fields = args
        .get("custom_fields")
        .and_then(Value::as_object)
        .cloned();

    let opcoes = OpcoesNovoTicket {
        description: string_opcional_truthy(args, "description"),
        labels: lista_strings(args, "labels"),
        due: string_opcional_truthy(args, "due"),
        members: lista_strings(args, "members"),
        assignee: assignee_ia.map(str::to_string),
        custom_fields,
        kanban,
        context_rules: string_opcional_truthy(args, "context_rules"),
    };

    let resultado = servico
        .criar_ticket(&board_path, &column, &title, opcoes, autor_efetivo, agora)
        .map_err(|e| e.to_string())?;

    let mut obj = resumo_escrita(&resultado.ticket);
    obj.insert(
        "boardPath".to_string(),
        Value::String(resultado.quadro.file_path.clone()),
    );
    acrescentar_detalhe(&mut obj, args, &resultado.ticket, None)?;
    formatar_json(&Value::Object(obj))
}

fn executar_update_ticket(
    servico: &ServicoKanban,
    args: &Value,
    autor_efetivo: &str,
    assignee_ia: Option<&str>,
    agora: &Agora,
) -> Result<String, String> {
    let ticket_path = string_arg(args, "ticket_path");
    let board_path = string_opcional_truthy(args, "board_path").unwrap_or_default();

    let alteracoes = AlteracoesTicket {
        status: args
            .get("status")
            .filter(|v| !v.is_null())
            .map(valor_para_texto_js),
        description: args
            .get("description")
            .filter(|v| !v.is_null())
            .map(valor_para_texto_js),
        labels: lista_strings(args, "labels"),
        members: lista_strings(args, "members"),
        assignee: assignee_ia.map(str::to_string),
        due: args
            .get("due")
            .filter(|v| !v.is_null())
            .map(valor_para_texto_js),
        completed: args
            .get("completed")
            .filter(|v| !v.is_null())
            .map(|v| eh_truthy(Some(v))),
        custom_fields: args
            .get("custom_fields")
            .and_then(Value::as_object)
            .cloned(),
        // Texto vazio é válido aqui: limpa o campo.
        context_rules: args
            .get("context_rules")
            .filter(|v| !v.is_null())
            .map(valor_para_texto_js),
        ..Default::default()
    };

    let atualizado = servico
        .editar_ticket(&ticket_path, &board_path, alteracoes, autor_efetivo, agora)
        .map_err(|e| e.to_string())?;

    let mut obj = resumo_escrita(&atualizado);
    acrescentar_detalhe(&mut obj, args, &atualizado, None)?;
    formatar_json(&Value::Object(obj))
}

fn executar_add_comment(
    servico: &ServicoKanban,
    args: &Value,
    autor_efetivo: &str,
    assignee_ia: Option<&str>,
    agora: &Agora,
) -> Result<String, String> {
    let ticket_path = string_arg(args, "ticket_path");
    let content = string_arg(args, "content");

    let ticket = servico
        .adicionar_comentario_ao_ticket(&ticket_path, autor_efetivo, &content, agora)
        .map_err(|e| e.to_string())?;
    let ticket = aplicar_assignee_se_ia(servico, ticket, assignee_ia, agora)?;

    let mut obj = resumo_escrita(&ticket);
    if let Some(comentario) = ticket.comments.last() {
        obj.insert(
            "comment_added".to_string(),
            json!({ "id": comentario.id, "author": comentario.author }),
        );
    }
    acrescentar_detalhe(&mut obj, args, &ticket, None)?;
    formatar_json(&Value::Object(obj))
}

fn executar_manage_checklist(
    servico: &ServicoKanban,
    args: &Value,
    autor_efetivo: &str,
    assignee_ia: Option<&str>,
    agora: &Agora,
) -> Result<String, String> {
    let ticket_path = string_arg(args, "ticket_path");
    let action_str = string_arg(args, "action");
    let acao = AcaoChecklist::parse(&action_str).map_err(|e| e.to_string())?;
    let item_str = string_arg(args, "item");
    let alvo = AlvoChecklist::de_entrada_mcp(&item_str);

    let ticket = servico
        .gerenciar_checklist(&ticket_path, acao, alvo, autor_efetivo, agora)
        .map_err(|e| e.to_string())?;
    let ticket = aplicar_assignee_se_ia(servico, ticket, assignee_ia, agora)?;

    let mut obj = resumo_escrita(&ticket);
    obj.insert("action".to_string(), Value::String(action_str.clone()));
    obj.insert(
        "checklist_total".to_string(),
        Value::from(ticket.checklists.len()),
    );
    obj.insert(
        "checklist_done".to_string(),
        Value::from(ticket.checklists.iter().filter(|i| i.completed).count()),
    );
    if matches!(acao, AcaoChecklist::Add) {
        if let Some(item) = ticket.checklists.last() {
            obj.insert(
                "checklist_item".to_string(),
                json!({ "id": item.id, "text": item.text, "completed": item.completed }),
            );
        }
    }
    acrescentar_detalhe(&mut obj, args, &ticket, None)?;
    formatar_json(&Value::Object(obj))
}

fn executar_attach_file(
    servico: &ServicoKanban,
    args: &Value,
    autor_efetivo: &str,
    assignee_ia: Option<&str>,
    agora: &Agora,
) -> Result<String, String> {
    let ticket_path = string_arg(args, "ticket_path");
    let board_path = string_arg(args, "board_path");
    let source_path = string_arg(args, "source_path");

    let ticket = servico
        .anexar_arquivo(
            &ticket_path,
            &board_path,
            &source_path,
            autor_efetivo,
            agora,
        )
        .map_err(|e| e.to_string())?;
    let ticket = aplicar_assignee_se_ia(servico, ticket, assignee_ia, agora)?;

    formatar_json(&json!({
        "sucesso": true,
        "anexos": ticket.attachments,
    }))
}

fn executar_link_tickets(
    servico: &ServicoKanban,
    args: &Value,
    autor_efetivo: &str,
    assignee_ia: Option<&str>,
    agora: &Agora,
) -> Result<String, String> {
    let source_ref = string_arg(args, "source_path");
    let target_ref = string_arg(args, "target");

    let source_path = servico
        .achar_caminho_do_ticket(&source_ref, "")
        .ok_or_else(|| format!("Ticket de origem \"{source_ref}\" não encontrado."))?;
    let target_path = servico
        .achar_caminho_do_ticket(&target_ref, &source_path)
        .ok_or_else(|| format!("Ticket de destino \"{target_ref}\" não encontrado."))?;

    let ticket = if eh_truthy(args.get("remove")) {
        servico
            .desvincular_tickets(&source_path, &target_path, autor_efetivo, agora)
            .map_err(|e| e.to_string())?
    } else {
        let tipo_str = match args.get("type") {
            Some(Value::String(s)) => s.as_str(),
            _ => "relates",
        };
        let tipo = parse_tipo_vinculo(tipo_str)?;
        servico
            .vincular_tickets(&source_path, &target_path, tipo, autor_efetivo, agora)
            .map_err(|e| e.to_string())?
    };
    let ticket = aplicar_assignee_se_ia(servico, ticket, assignee_ia, agora)?;

    formatar_json(&json!({
        "sucesso": true,
        "vinculos": ticket.links,
    }))
}

fn executar_link_note(
    servico: &ServicoKanban,
    args: &Value,
    autor_efetivo: &str,
    assignee_ia: Option<&str>,
    agora: &Agora,
) -> Result<String, String> {
    let ticket_path = string_arg(args, "ticket_path");
    let note = string_arg(args, "note");
    let note_path = servico.achar_caminho_da_nota(&note, &ticket_path);

    let ticket = if eh_truthy(args.get("remove")) {
        let mut t = servico
            .desvincular_nota(&ticket_path, &note, autor_efetivo, agora)
            .map_err(|e| e.to_string())?;
        if let Some(ref np) = note_path {
            t = servico
                .desvincular_nota(&ticket_path, np, autor_efetivo, agora)
                .map_err(|e| e.to_string())?;
        }
        t
    } else {
        let np = note_path.ok_or_else(|| format!("Nota \"{note}\" não encontrada."))?;
        servico
            .vincular_nota(&ticket_path, &np, autor_efetivo, agora)
            .map_err(|e| e.to_string())?
    };
    let ticket = aplicar_assignee_se_ia(servico, ticket, assignee_ia, agora)?;

    formatar_json(&json!({
        "sucesso": true,
        "notas": ticket.notes,
    }))
}

fn executar_link_kanban(
    servico: &ServicoKanban,
    args: &Value,
    autor_efetivo: &str,
    assignee_ia: Option<&str>,
    agora: &Agora,
) -> Result<String, String> {
    let ticket_path = string_arg(args, "ticket_path");
    let kanban = string_arg(args, "kanban");
    let board_path = servico.achar_caminho_do_quadro(&kanban, &ticket_path);

    let ticket = if eh_truthy(args.get("remove")) {
        let mut t = servico
            .desvincular_kanban(&ticket_path, &kanban, autor_efetivo, agora)
            .map_err(|e| e.to_string())?;
        if let Some(ref bp) = board_path {
            t = servico
                .desvincular_kanban(&ticket_path, bp, autor_efetivo, agora)
                .map_err(|e| e.to_string())?;
        }
        t
    } else {
        let bp = board_path.ok_or_else(|| format!("Quadro Kanban \"{kanban}\" não encontrado."))?;
        servico
            .vincular_kanban(&ticket_path, &bp, autor_efetivo, agora)
            .map_err(|e| e.to_string())?
    };
    let ticket = aplicar_assignee_se_ia(servico, ticket, assignee_ia, agora)?;

    formatar_json(&json!({
        "sucesso": true,
        "kanbans": ticket.kanbans,
    }))
}

fn executar_link_log(
    servico: &ServicoKanban,
    args: &Value,
    autor_efetivo: &str,
    assignee_ia: Option<&str>,
    agora: &Agora,
) -> Result<String, String> {
    let ticket_path = string_arg(args, "ticket_path");
    let log = string_arg(args, "log");
    let log_path = servico.achar_caminho_do_log(&log, &ticket_path);

    let ticket = if eh_truthy(args.get("remove")) {
        let mut t = servico
            .desvincular_log(&ticket_path, &log, autor_efetivo, agora)
            .map_err(|e| e.to_string())?;
        if let Some(ref lp) = log_path {
            t = servico
                .desvincular_log(&ticket_path, lp, autor_efetivo, agora)
                .map_err(|e| e.to_string())?;
        }
        t
    } else {
        let lp = log_path.ok_or_else(|| {
            format!("Log \"{log}\" não encontrado (ou a nota não tem a tag log).")
        })?;
        servico
            .vincular_log(&ticket_path, &lp, autor_efetivo, agora)
            .map_err(|e| e.to_string())?
    };
    let ticket = aplicar_assignee_se_ia(servico, ticket, assignee_ia, agora)?;

    formatar_json(&json!({
        "sucesso": true,
        "logs": ticket.logs,
    }))
}

fn executar_set_ticket_skills(
    servico: &ServicoKanban,
    args: &Value,
    agente: &str,
    autor_efetivo: &str,
    assignee_ia: Option<&str>,
    agora: &Agora,
) -> Result<String, String> {
    let ref_ticket = texto_arg(args.get("ticket_path"));
    let caminho = servico
        .achar_caminho_do_ticket(&ref_ticket, "")
        .ok_or_else(|| format!("Ticket \"{ref_ticket}\" não encontrado."))?;

    let ativar = lista_strings(args, "activate").unwrap_or_default();
    let desativar = lista_strings(args, "deactivate").unwrap_or_default();
    if ativar.is_empty() && desativar.is_empty() {
        return Err("Informe pelo menos uma skill em \"activate\" ou \"deactivate\".".to_string());
    }

    let harness = harness_da_ia(agente, args.get("harness").and_then(Value::as_str))?;
    let ativar_refs: Vec<&str> = ativar.iter().map(String::as_str).collect();
    let desativar_refs: Vec<&str> = desativar.iter().map(String::as_str).collect();

    let ticket = servico
        .definir_skills_do_ticket(
            &caminho,
            chave_harness(harness),
            &ativar_refs,
            &desativar_refs,
            autor_efetivo,
            agora,
        )
        .map_err(|e| e.to_string())?;
    let ticket = aplicar_assignee_se_ia(servico, ticket, assignee_ia, agora)?;

    let status_skills = servico.resolver_skills(&ticket);

    let mut obj = resumo_escrita(&ticket);
    obj.insert(
        "harness".to_string(),
        serde_json::to_value(harness).map_err(|e| e.to_string())?,
    );
    let ativas: Vec<Value> = ticket
        .skills
        .iter()
        .map(|s| Value::String(format!("{}:{}", chave_harness(s.harness), s.name)))
        .collect();
    obj.insert("skillsAtivas".to_string(), Value::Array(ativas));
    if let Some(inst) = instrucao_de_skills(&status_skills) {
        obj.insert("instrucao_skills".to_string(), Value::String(inst));
    }
    acrescentar_detalhe(&mut obj, args, &ticket, Some(&status_skills))?;
    formatar_json(&Value::Object(obj))
}

fn executar_archive_ticket(
    servico: &ServicoKanban,
    args: &Value,
    autor_efetivo: &str,
    assignee_ia: Option<&str>,
    agora: &Agora,
) -> Result<String, String> {
    let board_path = texto_arg(args.get("board_path"));
    let ref_ticket = texto_arg(args.get("ticket_path"));
    let ticket_path = servico
        .achar_caminho_do_ticket(&ref_ticket, &board_path)
        .ok_or_else(|| format!("Ticket \"{ref_ticket}\" não encontrado."))?;

    let mut obj = Map::new();
    obj.insert("sucesso".to_string(), Value::Bool(true));

    if eh_truthy(args.get("restore")) {
        let restaurado = servico
            .restaurar_ticket(&board_path, &ticket_path, autor_efetivo, agora)
            .map_err(|e| e.to_string())?;
        obj.insert("restaurado".to_string(), Value::Bool(true));
        obj.insert("coluna".to_string(), Value::String(restaurado.column));
        obj.insert(
            "colunaOrigemAusente".to_string(),
            Value::Bool(restaurado.fallback),
        );
    } else {
        let arquivado = servico
            .arquivar_ticket(&board_path, &ticket_path, autor_efetivo, agora)
            .map_err(|e| e.to_string())?;
        obj.insert("arquivado".to_string(), Value::Bool(true));
        obj.insert(
            "jaEstavaArquivado".to_string(),
            Value::Bool(!arquivado.archived),
        );
        obj.insert("colunaOrigem".to_string(), Value::String(arquivado.column));
    }

    if let Some(ticket) = servico
        .obter_ticket_com_agora(&ticket_path, &board_path, agora)
        .map_err(|e| e.to_string())?
    {
        let ticket = aplicar_assignee_se_ia(servico, ticket, assignee_ia, agora)?;
        for (chave, valor) in resumo_escrita(&ticket) {
            if chave != "sucesso" {
                obj.insert(chave, valor);
            }
        }
        obj.insert(
            "arquivado".to_string(),
            Value::Bool(ticket.archived.unwrap_or(false)),
        );
        if eh_truthy(args.get("detalhe")) {
            obj.insert("ticket".to_string(), ticket_para_ia(&ticket, None, None)?);
        }
    }

    formatar_json(&Value::Object(obj))
}

fn executar_set_done_column(servico: &ServicoKanban, args: &Value) -> Result<String, String> {
    let board_path = texto_arg(args.get("board_path"));
    let column = texto_arg(args.get("column"));
    let done = eh_truthy(args.get("done"));

    let columns = servico
        .definir_coluna_concluida_do_quadro(&board_path, &column, done)
        .map_err(|e| e.to_string())?;

    formatar_json(&json!({
        "sucesso": true,
        "coluna": column,
        "conclusao": done,
        "colunasDeConclusao": columns,
    }))
}

fn executar_convert_card(
    servico: &ServicoKanban,
    args: &Value,
    autor_efetivo: &str,
    assignee_ia: Option<&str>,
    agora: &Agora,
) -> Result<String, String> {
    let board_path = string_arg(args, "board_path");
    let column = string_arg(args, "column");
    let card_title = string_arg(args, "card_title");

    let ticket = servico
        .converter_card(&board_path, &column, &card_title, autor_efetivo, agora)
        .map_err(|e| e.to_string())?;
    let ticket = aplicar_assignee_se_ia(servico, ticket, assignee_ia, agora)?;

    let mut obj = resumo_escrita(&ticket);
    acrescentar_detalhe(&mut obj, args, &ticket, None)?;
    formatar_json(&Value::Object(obj))
}

fn executar_sincrona(
    servico: &ServicoKanban,
    tool: &str,
    args: &Value,
    agente: &str,
    autor_efetivo: &str,
    assignee_ia: Option<&str>,
    agora: &Agora,
) -> Result<String, String> {
    match tool {
        "kanban_list_boards" => executar_list_boards(servico),
        "kanban_get_board" => executar_get_board(servico, args, agora),
        "kanban_get_column" => executar_get_column(servico, args, agora),
        "kanban_get_ticket" => executar_get_ticket(servico, args, agora),
        "kanban_create_ticket" => {
            executar_create_ticket(servico, args, autor_efetivo, assignee_ia, agora)
        }
        "kanban_update_ticket" => {
            executar_update_ticket(servico, args, autor_efetivo, assignee_ia, agora)
        }
        "kanban_add_comment" => {
            executar_add_comment(servico, args, autor_efetivo, assignee_ia, agora)
        }
        "kanban_manage_checklist" => {
            executar_manage_checklist(servico, args, autor_efetivo, assignee_ia, agora)
        }
        "kanban_attach_file" => {
            executar_attach_file(servico, args, autor_efetivo, assignee_ia, agora)
        }
        "kanban_link_tickets" => {
            executar_link_tickets(servico, args, autor_efetivo, assignee_ia, agora)
        }
        "kanban_link_note" => executar_link_note(servico, args, autor_efetivo, assignee_ia, agora),
        "kanban_link_kanban" => {
            executar_link_kanban(servico, args, autor_efetivo, assignee_ia, agora)
        }
        "kanban_link_log" => executar_link_log(servico, args, autor_efetivo, assignee_ia, agora),
        "kanban_set_ticket_skills" => {
            executar_set_ticket_skills(servico, args, agente, autor_efetivo, assignee_ia, agora)
        }
        "kanban_archive_ticket" => {
            executar_archive_ticket(servico, args, autor_efetivo, assignee_ia, agora)
        }
        "kanban_set_done_column" => executar_set_done_column(servico, args),
        "kanban_convert_card" => {
            executar_convert_card(servico, args, autor_efetivo, assignee_ia, agora)
        }
        _ => Err(format!(
            "Tool desconhecida no módulo ai-kanban: \"{tool}\"."
        )),
    }
}

async fn executar_add_jira_ticket(
    servico: Arc<ServicoKanban>,
    args: Value,
    autor_efetivo: String,
    assignee_ia: Option<String>,
    agora: Agora,
) -> Result<String, String> {
    if servico.executor().is_none() {
        return Err("A integração com o Jira não está disponível.".to_string());
    }

    let ref_jira = texto_arg(args.get("ref"));
    let instancia_txt = texto_arg(args.get("instance"));
    let instancia_explicita = (!instancia_txt.is_empty()).then_some(instancia_txt.as_str());
    let board_path = texto_arg(args.get("board_path"));
    let column = texto_arg(args.get("column"));

    let res = servico
        .adicionar_ticket_do_jira(
            &board_path,
            &column,
            &ref_jira,
            instancia_explicita,
            &autor_efetivo,
            &agora,
        )
        .await
        .map_err(|e| e.to_string())?;
    let ticket = if res.created {
        aplicar_assignee_se_ia(&servico, res.ticket, assignee_ia.as_deref(), &agora)?
    } else {
        res.ticket
    };

    let mut obj = resumo_escrita(&ticket);
    obj.insert("criado".to_string(), Value::Bool(res.created));
    if !res.created {
        obj.insert(
            "mensagem".to_string(),
            Value::String("O ticket já está no quadro; nenhum card novo foi criado.".to_string()),
        );
    }
    acrescentar_detalhe(&mut obj, &args, &ticket, None)?;
    formatar_json(&Value::Object(obj))
}

async fn executar_refresh_jira_ticket(
    servico: Arc<ServicoKanban>,
    args: Value,
    autor_efetivo: String,
    assignee_ia: Option<String>,
    agora: Agora,
) -> Result<String, String> {
    if servico.executor().is_none() {
        return Err("A integração com o Jira não está disponível.".to_string());
    }

    let ref_ticket = texto_arg(args.get("ticket_path"));
    let servico_busca = Arc::clone(&servico);
    let ref_busca = ref_ticket.clone();
    let caminho =
        tokio::task::spawn_blocking(move || servico_busca.achar_caminho_do_ticket(&ref_busca, ""))
            .await
            .map_err(|e| format!("Falha interna ao localizar ticket: {e}"))?
            .ok_or_else(|| format!("Ticket \"{ref_ticket}\" não encontrado."))?;

    let ticket = servico
        .atualizar_ticket_do_jira(&caminho, "", &autor_efetivo, &agora)
        .await
        .map_err(|e| e.to_string())?;
    let ticket = aplicar_assignee_se_ia(&servico, ticket, assignee_ia.as_deref(), &agora)?;

    let mut obj = resumo_escrita(&ticket);
    acrescentar_detalhe(&mut obj, &args, &ticket, None)?;
    formatar_json(&Value::Object(obj))
}

/// Despacha uma das 19 tools do `ai-kanban` e devolve o texto JSON em sucesso ou a mensagem de erro.
pub async fn executar(
    servico: Arc<ServicoKanban>,
    tool: &str,
    args: Value,
    agente: &str,
    agora: &Agora,
) -> Result<String, String> {
    let autor_explicito = args.get("author").and_then(Value::as_str);
    let autor_efetivo = autor_da_ia(agente, autor_explicito);
    let assignee_ia = assignee_da_ia(agente, autor_explicito);

    match tool {
        "kanban_add_jira_ticket" => {
            executar_add_jira_ticket(servico, args, autor_efetivo, assignee_ia, agora.clone()).await
        }
        "kanban_refresh_jira_ticket" => {
            executar_refresh_jira_ticket(servico, args, autor_efetivo, assignee_ia, agora.clone())
                .await
        }
        _ => {
            let tool_owned = tool.to_string();
            let agente_owned = agente.to_string();
            let agora_owned = agora.clone();
            tokio::task::spawn_blocking(move || {
                executar_sincrona(
                    &servico,
                    &tool_owned,
                    &args,
                    &agente_owned,
                    &autor_efetivo,
                    assignee_ia.as_deref(),
                    &agora_owned,
                )
            })
            .await
            .map_err(|e| format!("Falha interna ao executar tool: {e}"))?
        }
    }
}
