//! Conversor de Atlassian Document Format (ADF, JSON do Jira Cloud) para Markdown.

use std::collections::BTreeMap;
use std::sync::OnceLock;

use chrono::DateTime;
use regex::Regex;
use serde_json::{Map, Value};

/// Texto padrão exibido onde a descrição do Jira possui uma imagem ou arquivo (`DEFAULT_MEDIA_PLACEHOLDER`).
pub const MARCADOR_MIDIA_PADRAO: &str = "[anexo no Jira]";

/// Opções de renderização para conversão ADF -> Markdown (`AdfOptions`).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct OpcoesAdf {
    pub media_placeholder: Option<String>,
    pub panel_titles: BTreeMap<String, String>,
}

struct Contexto<'a> {
    midia: &'a str,
    titulos_painel: BTreeMap<&'a str, &'a str>,
}

impl<'a> Contexto<'a> {
    fn novo(opcoes: &'a OpcoesAdf) -> Self {
        let mut titulos_painel: BTreeMap<&'a str, &'a str> = BTreeMap::from([
            ("info", "Info"),
            ("note", "Nota"),
            ("warning", "Atenção"),
            ("success", "Sucesso"),
            ("error", "Erro"),
            ("tip", "Dica"),
        ]);
        for (k, v) in &opcoes.panel_titles {
            titulos_painel.insert(k.as_str(), v.as_str());
        }
        let midia = opcoes
            .media_placeholder
            .as_deref()
            .unwrap_or(MARCADOR_MIDIA_PADRAO);
        Self {
            midia,
            titulos_painel,
        }
    }
}

fn eh_tipo_bloco(tipo: &str) -> bool {
    matches!(
        tipo,
        "paragraph"
            | "heading"
            | "bulletList"
            | "orderedList"
            | "taskList"
            | "decisionList"
            | "codeBlock"
            | "blockquote"
            | "rule"
            | "panel"
            | "table"
            | "mediaSingle"
            | "mediaGroup"
            | "blockCard"
            | "expand"
            | "nestedExpand"
            | "layoutSection"
            | "layoutColumn"
            | "listItem"
            | "taskItem"
            | "decisionItem"
    )
}

fn texto_de_valor(valor: Option<&Value>) -> String {
    match valor {
        Some(Value::String(s)) => s.clone(),
        Some(Value::Number(n)) => n.to_string(),
        _ => String::new(),
    }
}

fn tipo_no(no: &Map<String, Value>) -> Option<&str> {
    no.get("type").and_then(Value::as_str)
}

fn conteudo_no(no: &Map<String, Value>) -> &[Value] {
    no.get("content")
        .and_then(Value::as_array)
        .map(Vec::as_slice)
        .unwrap_or(&[])
}

fn attrs_no(no: &Map<String, Value>) -> Option<&Map<String, Value>> {
    no.get("attrs").and_then(Value::as_object)
}

fn regex_multiplas_quebras() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    RE.get_or_init(|| Regex::new(r"\n{3,}").expect("regex multiplas quebras válida"))
}

fn regex_quebra_linha_em_titulo() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    RE.get_or_init(|| Regex::new(r"\n+").expect("regex quebra em título válida"))
}

/// Converte um documento ADF (objeto JSON ou string JSON; texto simples volta intacto) em Markdown usando opções padrão.
pub fn adf_para_markdown_padrao(doc: &Value) -> String {
    adf_para_markdown(doc, &OpcoesAdf::default())
}

/// Converte um documento ADF (objeto JSON ou string JSON; texto simples volta intacto) em Markdown (`adfToMarkdown`).
pub fn adf_para_markdown(doc: &Value, opcoes: &OpcoesAdf) -> String {
    let convertido: Value;
    let alvo = match doc {
        Value::String(s) => {
            let aparado = s.trim();
            if !aparado.starts_with('{') {
                return aparado.to_string();
            }
            match serde_json::from_str::<Value>(aparado) {
                Ok(v) => {
                    convertido = v;
                    &convertido
                }
                Err(_) => return aparado.to_string(),
            }
        }
        outro => outro,
    };

    let Some(mapa) = alvo.as_object() else {
        return String::new();
    };
    let Some(tipo) = tipo_no(mapa) else {
        return String::new();
    };

    let ctx = Contexto::novo(opcoes);
    let blocos = if tipo == "doc" {
        renderizar_blocos(conteudo_no(mapa), &ctx)
    } else {
        renderizar_blocos(std::slice::from_ref(alvo), &ctx)
    };

    let unido = blocos.join("\n\n");
    regex_multiplas_quebras()
        .replace_all(&unido, "\n\n")
        .trim()
        .to_string()
}

fn renderizar_blocos(nos: &[Value], ctx: &Contexto<'_>) -> Vec<String> {
    let mut saida = Vec::new();
    for valor in nos {
        let Some(no) = valor.as_object() else {
            continue;
        };
        if tipo_no(no).is_none() {
            continue;
        }
        let texto = renderizar_bloco(no, ctx);
        if !texto.is_empty() {
            saida.push(texto);
        }
    }
    saida
}

fn renderizar_bloco(no: &Map<String, Value>, ctx: &Contexto<'_>) -> String {
    let tipo = tipo_no(no).unwrap_or("");
    let filhos = conteudo_no(no);

    match tipo {
        "paragraph" => escapar_inicio_linha(&renderizar_inline(filhos, ctx)),
        "heading" => {
            let nivel_raw = attrs_no(no)
                .and_then(|a| a.get("level"))
                .and_then(|v| {
                    v.as_i64()
                        .or_else(|| v.as_f64().filter(|f| f.is_finite()).map(|f| f as i64))
                })
                .unwrap_or(1);
            let nivel = nivel_raw.clamp(1, 6) as usize;
            let texto_bruto = renderizar_inline(filhos, ctx);
            let texto_limpo = regex_quebra_linha_em_titulo()
                .replace_all(&texto_bruto, " ")
                .trim()
                .to_string();
            let sem_negrito = texto_limpo
                .strip_prefix("**")
                .and_then(|s| s.strip_suffix("**"))
                .filter(|s| !s.is_empty())
                .unwrap_or(&texto_limpo);
            format!("{} {sem_negrito}", "#".repeat(nivel))
                .trim_end()
                .to_string()
        }
        "bulletList" => renderizar_lista(no, false, ctx),
        "orderedList" => renderizar_lista(no, true, ctx),
        "taskList" => renderizar_lista_tarefas(no, ctx),
        "decisionList" => filhos
            .iter()
            .map(|item| {
                let f = item.as_object().map(conteudo_no).unwrap_or(&[]);
                format!("- {}", juntar_blocos_item(f, ctx))
            })
            .collect::<Vec<_>>()
            .join("\n"),
        "codeBlock" => renderizar_bloco_codigo(no),
        "blockquote" => citar(&renderizar_blocos(filhos, ctx).join("\n\n")),
        "rule" => "---".to_string(),
        "panel" => renderizar_painel(no, ctx),
        "table" => renderizar_tabela(no, ctx),
        "mediaSingle" | "mediaGroup" => {
            if filhos.is_empty() {
                ctx.midia.to_string()
            } else {
                vec![ctx.midia; filhos.len()].join("\n\n")
            }
        }
        "media" | "mediaInline" => ctx.midia.to_string(),
        "blockCard" | "inlineCard" => renderizar_card(no),
        "expand" | "nestedExpand" => {
            let titulo = texto_de_valor(attrs_no(no).and_then(|a| a.get("title")));
            let corpo = renderizar_blocos(filhos, ctx).join("\n\n");
            if titulo.is_empty() {
                corpo
            } else {
                format!("**{titulo}**\n\n{corpo}").trim().to_string()
            }
        }
        "layoutSection" | "layoutColumn" => renderizar_blocos(filhos, ctx).join("\n\n"),
        "listItem" | "taskItem" | "decisionItem" => juntar_blocos_item(filhos, ctx),
        _ => renderizar_desconhecido(no, ctx),
    }
}

fn renderizar_desconhecido(no: &Map<String, Value>, ctx: &Contexto<'_>) -> String {
    let filhos = conteudo_no(no);
    if filhos.is_empty() {
        return texto_inline(no, ctx);
    }
    let tem_bloco = filhos
        .iter()
        .any(|c| c.as_object().and_then(tipo_no).is_some_and(eh_tipo_bloco));
    if tem_bloco {
        renderizar_blocos(filhos, ctx).join("\n\n")
    } else {
        renderizar_inline(filhos, ctx)
    }
}

fn juntar_blocos_item(filhos: &[Value], ctx: &Contexto<'_>) -> String {
    let mut saida = String::new();
    for valor in filhos {
        let Some(no) = valor.as_object() else {
            continue;
        };
        let tipo = tipo_no(no).unwrap_or("");
        let texto = renderizar_bloco(no, ctx);
        if texto.is_empty() {
            continue;
        }
        let eh_lista = matches!(tipo, "bulletList" | "orderedList" | "taskList");
        if saida.is_empty() {
            saida = texto;
        } else {
            saida.push_str(if eh_lista { "\n" } else { "\n\n" });
            saida.push_str(&texto);
        }
    }
    saida
}

fn indentar_restante(texto: &str, espacos: usize) -> String {
    let pad = " ".repeat(espacos);
    texto
        .split('\n')
        .enumerate()
        .map(|(i, linha)| {
            if i == 0 || linha.is_empty() {
                linha.to_string()
            } else {
                format!("{pad}{linha}")
            }
        })
        .collect::<Vec<_>>()
        .join("\n")
}

fn renderizar_lista(no: &Map<String, Value>, ordenada: bool, ctx: &Contexto<'_>) -> String {
    let inicio = attrs_no(no)
        .and_then(|a| a.get("order"))
        .and_then(|v| {
            v.as_i64()
                .or_else(|| v.as_f64().filter(|f| f.is_finite()).map(|f| f as i64))
        })
        .filter(|&n| n > 0)
        .unwrap_or(1);

    let mut n = inicio;
    let mut linhas = Vec::new();
    for item in conteudo_no(no) {
        let marcador = if ordenada {
            let m = format!("{n}. ");
            n += 1;
            m
        } else {
            "- ".to_string()
        };
        let filhos_item = item.as_object().map(conteudo_no).unwrap_or(&[]);
        let corpo = juntar_blocos_item(filhos_item, ctx);
        linhas.push(format!(
            "{marcador}{}",
            indentar_restante(&corpo, marcador.chars().count())
        ));
    }
    linhas.join("\n")
}

fn renderizar_lista_tarefas(no: &Map<String, Value>, ctx: &Contexto<'_>) -> String {
    let mut linhas = Vec::new();
    for item_val in conteudo_no(no) {
        let Some(item) = item_val.as_object() else {
            continue;
        };
        if tipo_no(item) == Some("taskList") {
            let sub = renderizar_lista_tarefas(item, ctx)
                .split('\n')
                .map(|l| format!("  {l}"))
                .collect::<Vec<_>>()
                .join("\n");
            linhas.push(sub);
            continue;
        }
        let state = texto_de_valor(attrs_no(item).and_then(|a| a.get("state")));
        let concluida = state.eq_ignore_ascii_case("DONE");
        let marcador = if concluida { "- [x] " } else { "- [ ] " };
        let corpo = juntar_blocos_item(conteudo_no(item), ctx);
        linhas.push(format!(
            "{marcador}{}",
            indentar_restante(&corpo, marcador.chars().count())
        ));
    }
    linhas.join("\n")
}

fn renderizar_bloco_codigo(no: &Map<String, Value>) -> String {
    let texto = coletar_texto(no);
    let lang = texto_de_valor(attrs_no(no).and_then(|a| a.get("language")));
    let mut cerca = "```".to_string();
    while texto.contains(&cerca) {
        cerca.push('`');
    }
    format!("{cerca}{lang}\n{texto}\n{cerca}")
}

fn citar(texto: &str) -> String {
    texto
        .split('\n')
        .map(|linha| {
            if linha.is_empty() {
                ">".to_string()
            } else {
                format!("> {linha}")
            }
        })
        .collect::<Vec<_>>()
        .join("\n")
}

fn capitalizar_primeira(texto: &str) -> String {
    let mut chars = texto.chars();
    match chars.next() {
        None => String::new(),
        Some(c) => c.to_uppercase().collect::<String>() + chars.as_str(),
    }
}

fn renderizar_painel(no: &Map<String, Value>, ctx: &Contexto<'_>) -> String {
    let tipo_bruto = texto_de_valor(attrs_no(no).and_then(|a| a.get("panelType")));
    let tipo = if tipo_bruto.is_empty() {
        "info"
    } else {
        tipo_bruto.as_str()
    };
    let titulo = ctx
        .titulos_painel
        .get(tipo)
        .map(|s| (*s).to_string())
        .unwrap_or_else(|| capitalizar_primeira(tipo));
    let corpo = renderizar_blocos(conteudo_no(no), ctx).join("\n\n");
    if corpo.is_empty() {
        citar(&format!("**{titulo}**"))
    } else {
        citar(&format!("**{titulo}**\n\n{corpo}"))
    }
}

fn texto_celula(celula: &Value, ctx: &Contexto<'_>) -> String {
    let filhos = celula.as_object().map(conteudo_no).unwrap_or(&[]);
    let unido = renderizar_blocos(filhos, ctx).join("\n");
    regex_quebra_linha_em_titulo()
        .replace_all(&unido, "<br>")
        .replace('|', "\\|")
        .trim()
        .to_string()
}

fn renderizar_tabela(no: &Map<String, Value>, ctx: &Contexto<'_>) -> String {
    let linhas: Vec<&Map<String, Value>> = conteudo_no(no)
        .iter()
        .filter_map(Value::as_object)
        .filter(|r| tipo_no(r) == Some("tableRow"))
        .collect();
    if linhas.is_empty() {
        return String::new();
    }

    let grade: Vec<Vec<String>> = linhas
        .iter()
        .map(|r| {
            conteudo_no(r)
                .iter()
                .map(|c| texto_celula(c, ctx))
                .collect()
        })
        .collect();

    let cols = grade.iter().map(Vec::len).max().unwrap_or(0).max(1);
    let formatar_linha = |linha: &[String]| -> String {
        let celulas: Vec<&str> = (0..cols)
            .map(|i| linha.get(i).map(String::as_str).unwrap_or(""))
            .collect();
        format!("| {} |", celulas.join(" | "))
    };

    let separador = format!("| {} |", vec!["---"; cols].join(" | "));
    let mut saida = vec![formatar_linha(&grade[0]), separador];
    for r in &grade[1..] {
        saida.push(formatar_linha(r));
    }
    saida.join("\n")
}

fn renderizar_card(no: &Map<String, Value>) -> String {
    let attrs = attrs_no(no);
    let url_direta = texto_de_valor(attrs.and_then(|a| a.get("url")));
    let url = if !url_direta.is_empty() {
        url_direta
    } else {
        texto_de_valor(
            attrs
                .and_then(|a| a.get("data"))
                .and_then(Value::as_object)
                .and_then(|d| d.get("url")),
        )
    };
    if url.is_empty() {
        String::new()
    } else {
        format!("<{url}>")
    }
}

fn renderizar_inline(nos: &[Value], ctx: &Contexto<'_>) -> String {
    let mut saida = String::new();
    for valor in nos {
        if let Some(no) = valor.as_object() {
            if tipo_no(no).is_some() {
                saida.push_str(&texto_inline(no, ctx));
            }
        }
    }
    saida
}

fn texto_inline(no: &Map<String, Value>, ctx: &Contexto<'_>) -> String {
    let tipo = tipo_no(no).unwrap_or("");
    let attrs = attrs_no(no);

    match tipo {
        "text" => {
            let texto = no.get("text").and_then(Value::as_str).unwrap_or("");
            let marcas = no
                .get("marks")
                .and_then(Value::as_array)
                .map(Vec::as_slice)
                .unwrap_or(&[]);
            aplicar_marcas(texto, marcas)
        }
        "hardBreak" => "  \n".to_string(),
        "mention" => {
            let txt = texto_de_valor(attrs.and_then(|a| a.get("text")));
            let limpo = txt.strip_prefix('@').unwrap_or(&txt);
            let nome = if !limpo.is_empty() {
                limpo.to_string()
            } else {
                texto_de_valor(attrs.and_then(|a| a.get("id")))
            };
            if nome.is_empty() {
                String::new()
            } else {
                format!("@{nome}")
            }
        }
        "emoji" => {
            let curto = texto_de_valor(attrs.and_then(|a| a.get("shortName")));
            if !curto.is_empty() {
                curto
            } else {
                texto_de_valor(attrs.and_then(|a| a.get("text")))
            }
        }
        "inlineCard" | "blockCard" => renderizar_card(no),
        "status" => {
            let texto = texto_de_valor(attrs.and_then(|a| a.get("text")));
            if texto.is_empty() {
                String::new()
            } else {
                format!("`{texto}`")
            }
        }
        "date" => {
            let ts = attrs.and_then(|a| a.get("timestamp")).and_then(|v| {
                v.as_i64()
                    .or_else(|| v.as_f64().filter(|f| f.is_finite()).map(|f| f as i64))
                    .or_else(|| v.as_str().and_then(|s| s.trim().parse::<i64>().ok()))
            });
            ts.and_then(DateTime::from_timestamp_millis)
                .map(|dt| dt.format("%Y-%m-%d").to_string())
                .unwrap_or_default()
        }
        "media" | "mediaInline" => ctx.midia.to_string(),
        "placeholder" => texto_de_valor(attrs.and_then(|a| a.get("text"))),
        _ => {
            let filhos = conteudo_no(no);
            if !filhos.is_empty() {
                let tem_bloco = filhos
                    .iter()
                    .any(|c| c.as_object().and_then(tipo_no).is_some_and(eh_tipo_bloco));
                if tem_bloco {
                    renderizar_blocos(filhos, ctx).join("\n\n")
                } else {
                    renderizar_inline(filhos, ctx)
                }
            } else if let Some(t) = no.get("text").and_then(Value::as_str) {
                escapar_texto(t)
            } else {
                String::new()
            }
        }
    }
}

fn coletar_texto(no: &Map<String, Value>) -> String {
    if let Some(t) = no.get("text").and_then(Value::as_str) {
        return t.to_string();
    }
    if tipo_no(no) == Some("hardBreak") {
        return "\n".to_string();
    }
    let mut saida = String::new();
    for filho in conteudo_no(no) {
        if let Some(m) = filho.as_object() {
            saida.push_str(&coletar_texto(m));
        }
    }
    saida
}

fn eh_pontuacao_ascii_escape(c: char) -> bool {
    matches!(
        c,
        '!'..='/' | ':'..='@' | '['..='`' | '{'..='~'
    )
}

fn escapar_texto(texto: &str) -> String {
    let chars: Vec<char> = texto.chars().collect();
    let mut saida = String::with_capacity(texto.len());

    for (i, &c) in chars.iter().enumerate() {
        match c {
            '\\' => {
                if chars
                    .get(i + 1)
                    .is_some_and(|n| eh_pontuacao_ascii_escape(*n))
                {
                    saida.push_str("\\\\");
                } else {
                    saida.push('\\');
                }
            }
            '*' | '`' | '<' => {
                saida.push('\\');
                saida.push(c);
            }
            '_' => {
                let ant_alnum = i > 0 && chars[i - 1].is_ascii_alphanumeric();
                let prox_alnum = chars.get(i + 1).is_some_and(|n| n.is_ascii_alphanumeric());
                if ant_alnum && prox_alnum {
                    saida.push('_');
                } else {
                    saida.push_str("\\_");
                }
            }
            _ => saida.push(c),
        }
    }

    saida
}

fn escapar_inicio_linha(texto: &str) -> String {
    let lead_bytes = texto
        .char_indices()
        .find(|(_, c)| !c.is_whitespace())
        .map(|(idx, _)| idx)
        .unwrap_or(texto.len());
    let lead = &texto[..lead_bytes];
    let resto = &texto[lead_bytes..];

    // 1..=6 '#' seguido de whitespace
    let hashes = resto.chars().take_while(|&c| c == '#').count();
    if (1..=6).contains(&hashes)
        && resto[hashes..]
            .chars()
            .next()
            .is_some_and(char::is_whitespace)
    {
        return format!("{lead}\\{}{}", &resto[..hashes], &resto[hashes..]);
    }

    // '-' ou '+' seguido de whitespace
    if (resto.starts_with('-') || resto.starts_with('+'))
        && resto[1..].chars().next().is_some_and(char::is_whitespace)
    {
        return format!("{lead}\\{}{}", &resto[..1], &resto[1..]);
    }

    // '>'
    if resto.starts_with('>') {
        return format!("{lead}\\{resto}");
    }

    // dígitos + '.' ou ')' seguido de whitespace
    let digitos = resto.chars().take_while(|c| c.is_ascii_digit()).count();
    if digitos > 0 {
        let apos_dig = &resto[digitos..];
        if (apos_dig.starts_with('.') || apos_dig.starts_with(')'))
            && apos_dig[1..]
                .chars()
                .next()
                .is_some_and(char::is_whitespace)
        {
            return format!(
                "{lead}{}\\{}{}",
                &resto[..digitos],
                &apos_dig[..1],
                &apos_dig[1..]
            );
        }
    }

    texto.to_string()
}

fn aplicar_marcas(texto: &str, marcas: &[Value]) -> String {
    if texto.is_empty() {
        return String::new();
    }

    let tem = |tipo: &str| -> bool {
        marcas
            .iter()
            .filter_map(Value::as_object)
            .any(|m| tipo_no(m) == Some(tipo))
    };

    let lead_len = texto
        .char_indices()
        .find(|(_, c)| !c.is_whitespace())
        .map(|(i, _)| i)
        .unwrap_or(texto.len());
    let sem_lead = &texto[lead_len..];
    if sem_lead.is_empty() {
        return texto.to_string();
    }

    let trail_start = sem_lead
        .char_indices()
        .rfind(|(_, c)| !c.is_whitespace())
        .map(|(i, c)| i + c.len_utf8())
        .unwrap_or(0);
    let lead = &texto[..lead_len];
    let core = &sem_lead[..trail_start];
    let trail = &sem_lead[trail_start..];
    if core.is_empty() {
        return texto.to_string();
    }

    let mut out = if tem("code") {
        format!("`{}`", core.replace('`', "'"))
    } else {
        escapar_texto(core)
    };
    if tem("strong") {
        out = format!("**{out}**");
    }
    if tem("em") {
        out = format!("*{out}*");
    }
    if tem("strike") {
        out = format!("~~{out}~~");
    }

    if let Some(link) = marcas
        .iter()
        .filter_map(Value::as_object)
        .find(|m| tipo_no(m) == Some("link"))
    {
        let href = texto_de_valor(attrs_no(link).and_then(|a| a.get("href")));
        if !href.is_empty() {
            let href_escapado = href.replace(')', "%29").replace(' ', "%20");
            out = format!("[{out}]({href_escapado})");
        }
    }

    format!("{lead}{out}{trail}")
}
