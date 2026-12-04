//! Leitura, serialização e operações estruturais sobre quadros Kanban e links de coluna.

use std::collections::HashMap;
use std::sync::OnceLock;

use ai_ecosystem_core::yaml;
use regex::Regex;
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};
use unicode_normalization::UnicodeNormalization;

use crate::tipos::{Card, Coluna, Quadro, CHAVE_COLUNAS_CONCLUIDAS, TITULO_SECAO_ARQUIVADOS};

/// Posição em que um card é inserido em uma coluna.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Posicao {
    Topo,
    Fim,
}

/// Componentes extraídos de um URI `obsidian://open` apontando para uma coluna do quadro.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LinkDeColuna {
    pub vault: String,
    pub board_path: String,
    pub column: String,
}

/// Erro retornado ao validar ou analisar um link de coluna inválido.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
#[error("{0}")]
pub struct ErroLinkDeColuna(pub String);

fn regex_settings() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    RE.get_or_init(|| Regex::new(r"(?is)%%\s*kanban:settings.*?%%").expect("regex settings válida"))
}

fn regex_json_bloco() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    RE.get_or_init(|| {
        Regex::new(r"(?is)```(?:json)?\s*(.*?)\s*```").expect("regex json bloco válida")
    })
}

fn regex_cabecalho_coluna() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    RE.get_or_init(|| Regex::new(r"^##\s+(.+)$").expect("regex cabeçalho coluna válida"))
}

fn regex_linha_card() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    RE.get_or_init(|| {
        Regex::new(r"^[-*]\s+(?:\[[ xX]\]\s+)?(.*)$").expect("regex linha card válida")
    })
}

fn regex_origem_arquivo() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    RE.get_or_init(|| Regex::new(r"(?i)\s*\(coluna:\s*(.+?)\)\s*$").expect("regex origem válida"))
}

fn regex_wikilink() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    RE.get_or_init(|| {
        Regex::new(r"\[\[([^\]|]+)(?:\|([^\]]+))?\]\]").expect("regex wikilink válida")
    })
}

fn regex_chave_card() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    RE.get_or_init(|| {
        Regex::new(r"^([A-Z0-9]{1,6})-(\d+)(?:\s+(.*))?$").expect("regex chave card válida")
    })
}

fn eh_truthy(valor: Option<&Value>) -> bool {
    match valor {
        None | Some(Value::Null) => false,
        Some(Value::Bool(b)) => *b,
        Some(Value::Number(n)) => n.as_f64().is_some_and(|f| f != 0.0 && !f.is_nan()),
        Some(Value::String(s)) => !s.is_empty(),
        Some(Value::Array(_)) | Some(Value::Object(_)) => true,
    }
}

fn valor_numero_u64(valor: &Value) -> Option<u64> {
    if let Some(u) = valor.as_u64() {
        return Some(u);
    }
    valor
        .as_f64()
        .filter(|f| f.is_finite() && *f >= 0.0)
        .map(|f| f as u64)
}

fn remover_diacriticos(texto: &str) -> String {
    texto
        .nfd()
        .filter(|c| !('\u{0300}'..='\u{036f}').contains(c))
        .collect()
}

/// Gera a chave padrão de um quadro a partir do título (`generateBoardKey` do `board-parser.ts`).
pub fn gerar_chave_do_quadro(titulo: &str) -> String {
    let limpo = remover_diacriticos(titulo);
    let palavras: Vec<&str> = limpo
        .split(|c: char| c.is_whitespace() || c == '-' || c == '_')
        .filter(|p| !p.is_empty())
        .collect();

    if palavras.is_empty() {
        return "KB".to_string();
    }

    if palavras.len() == 1 {
        let w: String = palavras[0]
            .to_uppercase()
            .chars()
            .filter(|c| c.is_ascii_uppercase() || c.is_ascii_digit())
            .take(4)
            .collect();
        return if w.is_empty() { "KB".to_string() } else { w };
    }

    let w1: String = palavras[0]
        .to_uppercase()
        .chars()
        .filter(|c| c.is_ascii_uppercase() || c.is_ascii_digit())
        .collect();
    if w1.chars().count() >= 3 {
        return w1.chars().take(3).collect();
    }

    let iniciais: String = palavras
        .iter()
        .filter_map(|p| p.chars().next())
        .collect::<String>()
        .to_uppercase()
        .chars()
        .take(4)
        .collect();
    if iniciais.is_empty() {
        "KB".to_string()
    } else {
        iniciais
    }
}

enum UltimoCard {
    Coluna(usize, usize),
    Arquivado(usize),
}

fn construir_card(
    linha_bruta: &str,
    texto_card: &str,
    escopo: &str,
    indice: usize,
    chave_quadro: &str,
    max_numero_card: &mut u64,
    origem_arquivo: Option<String>,
) -> Card {
    if let Some(cap) = regex_wikilink().captures(texto_card) {
        let destino_nota = cap.get(1).map(|m| m.as_str().trim()).unwrap_or_default();
        let alias = cap.get(2).map(|m| m.as_str().trim());
        let ultimo_seg = destino_nota
            .rsplit(['/', '\\'])
            .next()
            .unwrap_or(destino_nota);
        let alvo_limpo = ultimo_seg.strip_suffix(".md").unwrap_or(ultimo_seg);

        let chave_card = if let Some(kcap) = regex_chave_card().captures(alvo_limpo) {
            let prefixo = &kcap[1];
            let num_str = &kcap[2];
            if let Ok(num) = num_str.parse::<u64>() {
                if prefixo == chave_quadro && num > *max_numero_card {
                    *max_numero_card = num;
                }
            }
            Some(format!("{prefixo}-{num_str}"))
        } else {
            None
        };

        let titulo_exibicao = alias
            .filter(|a| !a.is_empty())
            .unwrap_or(alvo_limpo)
            .to_string();

        return Card {
            id: format!("ticket_{alvo_limpo}"),
            raw_text: linha_bruta.to_string(),
            title: titulo_exibicao,
            key: chave_card,
            description_lines: None,
            is_ticket: true,
            note_path: Some(destino_nota.to_string()),
            ticket_data: None,
            archived_from: origem_arquivo,
        };
    }

    let prefixo_legado: String = texto_card.chars().take(20).collect();
    Card {
        id: format!("legacy_{escopo}_{indice}_{prefixo_legado}"),
        raw_text: linha_bruta.to_string(),
        title: texto_card.to_string(),
        key: None,
        description_lines: Some(Vec::new()),
        is_ticket: false,
        note_path: None,
        ticket_data: None,
        archived_from: origem_arquivo,
    }
}

/// Analisa o Markdown de um quadro Kanban para `Quadro` (`parseBoard` do `board-parser.ts`).
pub fn analisar_quadro(conteudo: &str, caminho: &str) -> Quadro {
    let (fm_opt, corpo) = yaml::separar_frontmatter(conteudo);
    let mut frontmatter = Map::new();
    if let Some(fm_texto) = fm_opt {
        if let Ok(yaml_val) = yaml::parsear(&fm_texto) {
            if let Value::Object(mapa) = yaml::para_json(&yaml_val) {
                frontmatter = mapa;
            }
        }
    }

    let mut settings_block: Option<Map<String, Value>> = None;
    if let Some(m_settings) = regex_settings().find(&corpo) {
        if let Some(cap_json) = regex_json_bloco().captures(m_settings.as_str()) {
            if let Some(trecho) = cap_json.get(1) {
                if let Ok(Value::Object(mapa)) = serde_json::from_str::<Value>(trecho.as_str()) {
                    settings_block = Some(mapa);
                }
            }
        }
    }

    let titulo = if caminho.is_empty() {
        "Kanban Board".to_string()
    } else {
        let ultimo = caminho.rsplit(['/', '\\']).next().unwrap_or("");
        ultimo.strip_suffix(".md").unwrap_or(ultimo).to_string()
    };

    let chave_quadro = frontmatter
        .get("kanban-key")
        .and_then(Value::as_str)
        .map(String::from)
        .or_else(|| {
            settings_block
                .as_ref()
                .and_then(|sb| sb.get("board-key"))
                .and_then(Value::as_str)
                .map(String::from)
        })
        .unwrap_or_else(|| gerar_chave_do_quadro(&titulo));

    let mut max_numero_card = settings_block
        .as_ref()
        .and_then(|sb| sb.get("card-counter"))
        .and_then(valor_numero_u64)
        .unwrap_or(0);

    let mut columns: Vec<Coluna> = Vec::new();
    let mut archived: Vec<Card> = Vec::new();
    let mut coluna_atual: Option<usize> = None;
    let mut em_arquivo = false;
    let mut ultimo_card: Option<UltimoCard> = None;

    for linha_bruta in corpo.split('\n').map(|l| l.strip_suffix('\r').unwrap_or(l)) {
        let aparada = linha_bruta.trim();

        if aparada.starts_with("%% kanban:settings") || aparada.starts_with("%%kanban:settings") {
            break;
        }

        if aparada == "***" || aparada == "---" || aparada == "___" {
            continue;
        }

        if let Some(cap_col) = regex_cabecalho_coluna().captures(aparada) {
            let cabecalho = cap_col[1].trim();
            ultimo_card = None;
            if cabecalho.eq_ignore_ascii_case(TITULO_SECAO_ARQUIVADOS) {
                em_arquivo = true;
                coluna_atual = None;
                continue;
            }
            em_arquivo = false;
            columns.push(Coluna {
                id: cabecalho.to_string(),
                name: cabecalho.to_string(),
                cards: Vec::new(),
                done: None,
            });
            coluna_atual = Some(columns.len() - 1);
            continue;
        }

        if (coluna_atual.is_some() || em_arquivo) && !aparada.is_empty() {
            if let Some(cap_card) = regex_linha_card().captures(aparada) {
                let mut texto_card = cap_card[1].trim().to_string();
                let mut origem: Option<String> = None;
                if em_arquivo {
                    if let Some(cap_orig) = regex_origem_arquivo().captures(&texto_card) {
                        if let Some(m_full) = cap_orig.get(0) {
                            let orig_limpo = cap_orig[1].trim();
                            if !orig_limpo.is_empty() {
                                origem = Some(orig_limpo.to_string());
                            }
                            texto_card = texto_card[..m_full.start()].trim().to_string();
                        }
                    }
                }

                let escopo = if em_arquivo {
                    TITULO_SECAO_ARQUIVADOS
                } else {
                    coluna_atual
                        .map(|idx| columns[idx].name.as_str())
                        .unwrap_or("")
                };
                let indice = if em_arquivo {
                    archived.len()
                } else {
                    coluna_atual
                        .map(|idx| columns[idx].cards.len())
                        .unwrap_or(0)
                };

                let card = construir_card(
                    linha_bruta,
                    &texto_card,
                    escopo,
                    indice,
                    &chave_quadro,
                    &mut max_numero_card,
                    origem,
                );
                if em_arquivo {
                    archived.push(card);
                    ultimo_card = Some(UltimoCard::Arquivado(archived.len() - 1));
                } else if let Some(col_idx) = coluna_atual {
                    columns[col_idx].cards.push(card);
                    ultimo_card = Some(UltimoCard::Coluna(
                        col_idx,
                        columns[col_idx].cards.len() - 1,
                    ));
                }
            } else if let Some(ref uc) = ultimo_card {
                if linha_bruta.starts_with('\t') || linha_bruta.starts_with("  ") {
                    let alvo = match *uc {
                        UltimoCard::Coluna(ci, ki) => Some(&mut columns[ci].cards[ki]),
                        UltimoCard::Arquivado(ai) => Some(&mut archived[ai]),
                    };
                    if let Some(card) = alvo {
                        card.description_lines
                            .get_or_insert_with(Vec::new)
                            .push(linha_bruta.to_string());
                        card.raw_text.push('\n');
                        card.raw_text.push_str(linha_bruta);
                    }
                }
            }
        }
    }

    let nomes_concluidos: Vec<String> = match frontmatter.get(CHAVE_COLUNAS_CONCLUIDAS) {
        Some(Value::Array(lista)) => lista
            .iter()
            .filter_map(Value::as_str)
            .map(|s| s.trim().to_lowercase())
            .collect(),
        Some(Value::String(s)) => vec![s.trim().to_lowercase()],
        _ => Vec::new(),
    };
    for col in &mut columns {
        if nomes_concluidos.contains(&col.name.to_lowercase()) {
            col.done = Some(true);
        }
    }

    Quadro {
        file_path: caminho.to_string(),
        title: titulo,
        key: Some(chave_quadro),
        card_counter: Some(max_numero_card),
        columns,
        archived,
        settings_block,
        frontmatter,
        raw_content: conteudo.to_string(),
    }
}

/// Sanitiza o título de um card para uso seguro como alias em `[[nota|alias]]` (`cardAlias`).
pub fn alias_do_card(titulo: &str) -> String {
    let mut limpo = String::with_capacity(titulo.len());
    for c in titulo.chars() {
        match c {
            '[' => limpo.push('('),
            ']' => limpo.push(')'),
            '|' => limpo.push('/'),
            _ => limpo.push(c),
        }
    }
    limpo.split_whitespace().collect::<Vec<_>>().join(" ")
}

fn linha_do_card(card: &Card, arquivado: bool) -> String {
    let origem = if arquivado {
        card.archived_from
            .as_deref()
            .filter(|s| !s.is_empty())
            .map(|s| format!(" (coluna: {s})"))
            .unwrap_or_default()
    } else {
        String::new()
    };

    if card.is_ticket {
        if let Some(note_path) = card.note_path.as_deref().filter(|s| !s.is_empty()) {
            let alias = if card.title.is_empty() {
                String::new()
            } else {
                alias_do_card(&card.title)
            };
            if !alias.is_empty() && alias != note_path {
                return format!("- [ ] [[{note_path}|{alias}]]{origem}");
            }
            return format!("- [ ] [[{note_path}]]{origem}");
        }
    }

    if !card.raw_text.is_empty() {
        if card.raw_text.starts_with('-') || card.raw_text.starts_with('*') {
            return card.raw_text.clone();
        }
        return format!("- [ ] {}", card.title);
    }

    format!("- [ ] {}", card.title)
}

/// Serializa um `Quadro` de volta para Markdown no formato exato do plugin (`serializeBoard`).
pub fn serializar_quadro(quadro: &Quadro) -> String {
    let mut partes: Vec<String> = Vec::new();

    let mut fm = quadro.frontmatter.clone();
    if !eh_truthy(fm.get("kanban-plugin")) {
        fm.insert(
            "kanban-plugin".to_string(),
            Value::String("board".to_string()),
        );
    }
    if let Some(key) = quadro.key.as_deref().filter(|s| !s.is_empty()) {
        if !eh_truthy(fm.get("kanban-key")) {
            fm.insert("kanban-key".to_string(), Value::String(key.to_string()));
        }
    }

    let nomes_concluidos: Vec<Value> = quadro
        .columns
        .iter()
        .filter(|c| matches!(c.done, Some(true)))
        .map(|c| Value::String(c.name.clone()))
        .collect();
    if !nomes_concluidos.is_empty() {
        fm.insert(
            CHAVE_COLUNAS_CONCLUIDAS.to_string(),
            Value::Array(nomes_concluidos),
        );
    } else {
        fm.shift_remove(CHAVE_COLUNAS_CONCLUIDAS);
    }

    let fm_yaml = yaml::emitir(&yaml::de_json(&Value::Object(fm)));
    partes.push(format!("---\n{fm_yaml}\n---"));

    for col in &quadro.columns {
        partes.push(format!("\n## {}\n", col.name));
        for card in &col.cards {
            partes.push(linha_do_card(card, false));
        }
    }

    if !quadro.archived.is_empty() {
        partes.push("\n***".to_string());
        partes.push(format!("\n## {TITULO_SECAO_ARQUIVADOS}\n"));
        for card in &quadro.archived {
            partes.push(linha_do_card(card, true));
        }
    }

    let mut settings_obj = quadro.settings_block.clone().unwrap_or_default();
    settings_obj.insert(
        "kanban-plugin".to_string(),
        Value::String("board".to_string()),
    );
    if let Some(key) = quadro.key.as_deref().filter(|s| !s.is_empty()) {
        settings_obj.insert("board-key".to_string(), Value::String(key.to_string()));
    }
    if let Some(counter) = quadro.card_counter {
        settings_obj.insert("card-counter".to_string(), Value::from(counter));
    }
    let mut ordem_colunas = Map::new();
    for col in &quadro.columns {
        if col.cards.is_empty() {
            continue;
        }
        let lista: Vec<Value> = col
            .cards
            .iter()
            .enumerate()
            .map(|(idx, card)| {
                let identificador = card
                    .key
                    .as_deref()
                    .filter(|s| !s.is_empty())
                    .or_else(|| card.note_path.as_deref().filter(|s| !s.is_empty()))
                    .unwrap_or(&card.title);
                let mut item = Map::new();
                item.insert("position".to_string(), Value::from(idx + 1));
                item.insert("card".to_string(), Value::String(identificador.to_string()));
                Value::Object(item)
            })
            .collect();
        ordem_colunas.insert(col.name.clone(), Value::Array(lista));
    }
    if ordem_colunas.is_empty() {
        settings_obj.shift_remove("card-order");
    } else {
        settings_obj.insert("card-order".to_string(), Value::Object(ordem_colunas));
    }
    let json_settings =
        serde_json::to_string(&Value::Object(settings_obj)).unwrap_or_else(|_| "{}".to_string());
    partes.push(format!(
        "\n%% kanban:settings\n```\n{json_settings}\n```\n%%"
    ));

    format!("{}\n", partes.join("\n"))
}

fn encontrar_coluna_idx(quadro: &Quadro, nome: &str) -> Option<usize> {
    let alvo = nome.to_lowercase();
    quadro
        .columns
        .iter()
        .position(|c| c.name.to_lowercase() == alvo)
}

/// Adiciona um card à coluna informada (criando a coluna se não existir) e atualiza `raw_content`.
pub fn adicionar_card(quadro: &mut Quadro, coluna: &str, card: Card, posicao: Posicao) {
    let idx = match encontrar_coluna_idx(quadro, coluna) {
        Some(i) => i,
        None => {
            quadro.columns.push(Coluna {
                id: coluna.to_string(),
                name: coluna.to_string(),
                cards: Vec::new(),
                done: None,
            });
            quadro.columns.len() - 1
        }
    };

    match posicao {
        Posicao::Topo => quadro.columns[idx].cards.insert(0, card),
        Posicao::Fim => quadro.columns[idx].cards.push(card),
    }

    quadro.raw_content = serializar_quadro(quadro);
}

/// Move um card de uma coluna/índice de origem para outra coluna/índice e atualiza `raw_content`.
pub fn mover_card(
    quadro: &mut Quadro,
    coluna_origem: &str,
    indice_origem: usize,
    coluna_destino: &str,
    indice_destino: usize,
) -> Option<Card> {
    let src_idx = encontrar_coluna_idx(quadro, coluna_origem)?;
    let dst_idx = encontrar_coluna_idx(quadro, coluna_destino)?;
    if indice_origem >= quadro.columns[src_idx].cards.len() {
        return None;
    }

    let card = quadro.columns[src_idx].cards.remove(indice_origem);
    let clamped = indice_destino.min(quadro.columns[dst_idx].cards.len());
    quadro.columns[dst_idx].cards.insert(clamped, card.clone());
    quadro.raw_content = serializar_quadro(quadro);
    Some(card)
}

/// Remove um card de uma coluna por id, título ou `note_path` e atualiza `raw_content`.
pub fn remover_card(quadro: &mut Quadro, coluna: &str, id_ou_titulo: &str) -> bool {
    let Some(col_idx) = encontrar_coluna_idx(quadro, coluna) else {
        return false;
    };
    let Some(card_idx) = quadro.columns[col_idx].cards.iter().position(|c| {
        c.id == id_ou_titulo
            || c.title == id_ou_titulo
            || c.note_path.as_deref() == Some(id_ou_titulo)
    }) else {
        return false;
    };

    quadro.columns[col_idx].cards.remove(card_idx);
    quadro.raw_content = serializar_quadro(quadro);
    true
}

/// Adiciona uma nova coluna ao fim do quadro caso ainda não exista e atualiza `raw_content`.
pub fn adicionar_coluna(quadro: &mut Quadro, nome: &str) {
    if encontrar_coluna_idx(quadro, nome).is_some() {
        return;
    }
    quadro.columns.push(Coluna {
        id: nome.to_string(),
        name: nome.to_string(),
        cards: Vec::new(),
        done: None,
    });
    quadro.raw_content = serializar_quadro(quadro);
}

/// Renomeia uma coluna e atualiza referências `archived_from` nos cards arquivados.
pub fn renomear_coluna(quadro: &mut Quadro, nome_antigo: &str, nome_novo: &str) {
    let novo_limpo = nome_novo.trim();
    if novo_limpo.is_empty() {
        return;
    }
    let Some(col_idx) = encontrar_coluna_idx(quadro, nome_antigo) else {
        return;
    };
    let anterior = quadro.columns[col_idx].name.clone();
    quadro.columns[col_idx].name = novo_limpo.to_string();
    quadro.columns[col_idx].id = novo_limpo.to_string();

    for card in &mut quadro.archived {
        if let Some(ref mut origem) = card.archived_from {
            if origem.to_lowercase() == anterior.to_lowercase() {
                *origem = novo_limpo.to_string();
            }
        }
    }
    quadro.raw_content = serializar_quadro(quadro);
}

/// Move um card da coluna para a seção `## Arquivados`, preservando a coluna de origem.
pub fn arquivar_card(quadro: &mut Quadro, coluna: &str, indice: usize) -> Option<Card> {
    let col_idx = encontrar_coluna_idx(quadro, coluna)?;
    if indice >= quadro.columns[col_idx].cards.len() {
        return None;
    }
    let nome_col = quadro.columns[col_idx].name.clone();
    let mut card = quadro.columns[col_idx].cards.remove(indice);
    card.archived_from = Some(nome_col);
    quadro.archived.push(card.clone());
    quadro.raw_content = serializar_quadro(quadro);
    Some(card)
}

/// Restaura um card arquivado pelo índice para a coluna de origem (ou primeira/padrão com fallback).
pub fn restaurar_card_arquivado(
    quadro: &mut Quadro,
    indice: usize,
    coluna_padrao: &str,
) -> Option<(Card, String, bool)> {
    if indice >= quadro.archived.len() {
        return None;
    }
    let mut card = quadro.archived.remove(indice);
    let origem = card.archived_from.take();

    let mut fallback = false;
    let alvo_idx = if let Some(ref orig) = origem {
        if let Some(idx) = encontrar_coluna_idx(quadro, orig) {
            Some(idx)
        } else {
            fallback = !orig.is_empty();
            if quadro.columns.is_empty() {
                None
            } else {
                Some(0)
            }
        }
    } else if quadro.columns.is_empty() {
        None
    } else {
        Some(0)
    };

    let destino_idx = match alvo_idx {
        Some(i) => i,
        None => {
            let nome = origem.filter(|s| !s.is_empty()).unwrap_or_else(|| {
                if coluna_padrao.is_empty() {
                    "Backlog".to_string()
                } else {
                    coluna_padrao.to_string()
                }
            });
            quadro.columns.push(Coluna {
                id: nome.clone(),
                name: nome,
                cards: Vec::new(),
                done: None,
            });
            fallback = false;
            quadro.columns.len() - 1
        }
    };

    let nome_destino = quadro.columns[destino_idx].name.clone();
    quadro.columns[destino_idx].cards.push(card.clone());
    quadro.raw_content = serializar_quadro(quadro);
    Some((card, nome_destino, fallback))
}

/// Remove um card arquivado pelo índice na seção `## Arquivados`.
pub fn remover_card_arquivado(quadro: &mut Quadro, indice: usize) -> Option<Card> {
    if indice >= quadro.archived.len() {
        return None;
    }
    let card = quadro.archived.remove(indice);
    quadro.raw_content = serializar_quadro(quadro);
    Some(card)
}

/// Liga ou desliga a marcação de coluna concluída (`kanban-done-columns`).
pub fn definir_coluna_concluida(quadro: &mut Quadro, coluna: &str, concluida: bool) -> bool {
    let Some(col_idx) = encontrar_coluna_idx(quadro, coluna) else {
        return false;
    };
    quadro.columns[col_idx].done = if concluida { Some(true) } else { None };
    quadro.raw_content = serializar_quadro(quadro);
    true
}

/// Exclui uma coluna do quadro pelo nome (sem diferenciar maiúsculas/minúsculas).
pub fn excluir_coluna(quadro: &mut Quadro, nome: &str) {
    if let Some(idx) = encontrar_coluna_idx(quadro, nome) {
        quadro.columns.remove(idx);
        quadro.raw_content = serializar_quadro(quadro);
    }
}

/// Reordena uma coluna movendo-a de `de` para `para` (índices limitados ao tamanho atual).
pub fn mover_coluna(quadro: &mut Quadro, de: usize, para: usize) {
    if de >= quadro.columns.len() {
        return;
    }
    let clamped = para.min(quadro.columns.len() - 1);
    if clamped == de {
        return;
    }
    let col = quadro.columns.remove(de);
    quadro.columns.insert(clamped, col);
    quadro.raw_content = serializar_quadro(quadro);
}

fn eh_nao_reservado_uri(b: u8) -> bool {
    b.is_ascii_alphanumeric()
        || matches!(
            b,
            b'-' | b'_' | b'.' | b'!' | b'~' | b'*' | b'\'' | b'(' | b')'
        )
}

/// Codifica texto no mesmo formato que `encodeURIComponent` do JavaScript.
pub fn codificar_componente_uri(texto: &str) -> String {
    const HEX: &[u8; 16] = b"0123456789ABCDEF";
    let mut saida = String::with_capacity(texto.len());
    for &b in texto.as_bytes() {
        if eh_nao_reservado_uri(b) {
            saida.push(b as char);
        } else {
            saida.push('%');
            saida.push(HEX[(b >> 4) as usize] as char);
            saida.push(HEX[(b & 0x0f) as usize] as char);
        }
    }
    saida
}

fn decodificar_componente_uri(texto: &str) -> Result<String, ()> {
    let bytes = texto.as_bytes();
    let mut buf = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'%' {
            if i + 2 >= bytes.len() {
                return Err(());
            }
            let h1 = (bytes[i + 1] as char).to_digit(16).ok_or(())?;
            let h2 = (bytes[i + 2] as char).to_digit(16).ok_or(())?;
            buf.push(((h1 << 4) | h2) as u8);
            i += 3;
        } else {
            buf.push(bytes[i]);
            i += 1;
        }
    }
    String::from_utf8(buf).map_err(|_| ())
}

fn termina_com_md(caminho: &str) -> bool {
    let bytes = caminho.as_bytes();
    bytes.len() >= 3 && bytes[bytes.len() - 3..].eq_ignore_ascii_case(b".md")
}

/// Monta a URI padrão do Obsidian apontando para uma coluna do quadro (`buildColumnLink`).
pub fn montar_link_de_coluna(vault: &str, caminho_quadro: &str, coluna: &str) -> String {
    let sem_ext = if termina_com_md(caminho_quadro) {
        &caminho_quadro[..caminho_quadro.len() - 3]
    } else {
        caminho_quadro
    };
    format!(
        "obsidian://open?vault={}&file={}%23{}",
        codificar_componente_uri(vault),
        codificar_componente_uri(sem_ext),
        codificar_componente_uri(coluna)
    )
}

/// Analisa uma URI `obsidian://open` de coluna de quadro (`parseColumnLink` do `column-link.ts`).
pub fn analisar_link_de_coluna(url: &str) -> Result<LinkDeColuna, ErroLinkDeColuna> {
    let raw = url.trim();
    if raw.is_empty() {
        return Err(ErroLinkDeColuna(
            "Link vazio: informe o link da coluna (obsidian://open?vault=...&file=...)."
                .to_string(),
        ));
    }

    let prefixo_valido = raw
        .as_bytes()
        .get(..16)
        .is_some_and(|b| b.eq_ignore_ascii_case(b"obsidian://open?"));
    if !prefixo_valido {
        return Err(ErroLinkDeColuna(format!(
            "Link inválido: \"{raw}\". Esperado o formato obsidian://open?vault=<cofre>&file=<quadro>%23<coluna>."
        )));
    }

    let (_, query) = raw.split_once('?').unwrap_or(("", ""));
    let mut params: HashMap<String, String> = HashMap::new();

    for parte in query.split('&') {
        if parte.is_empty() {
            continue;
        }
        let (chave, valor) = match parte.find('=') {
            Some(eq) => (&parte[..eq], &parte[eq + 1..]),
            None => (parte, ""),
        };
        let decodificado = decodificar_componente_uri(valor).map_err(|()| {
            ErroLinkDeColuna(format!(
                "Link inválido: o parâmetro \"{chave}\" tem codificação de URL incorreta."
            ))
        })?;
        params.insert(chave.to_lowercase(), decodificado);
    }

    let file = params.get("file").map(String::as_str).unwrap_or("");
    if file.is_empty() {
        return Err(ErroLinkDeColuna(
            "Link inválido: falta o parâmetro \"file\" (quadro e coluna).".to_string(),
        ));
    }

    let (caminho, coluna) = match file.find('#') {
        Some(pos) => (file[..pos].trim(), file[pos + 1..].trim()),
        None => (file.trim(), ""),
    };
    if caminho.is_empty() {
        return Err(ErroLinkDeColuna(
            "Link inválido: o caminho do quadro está vazio.".to_string(),
        ));
    }

    let board_path = if termina_com_md(caminho) {
        caminho.to_string()
    } else {
        format!("{caminho}.md")
    };

    let column = coluna.to_string();
    Ok(LinkDeColuna {
        vault: params.remove("vault").unwrap_or_default(),
        board_path,
        column,
    })
}
