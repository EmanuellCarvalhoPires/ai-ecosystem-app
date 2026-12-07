//! Formatação de seções de notas de log: Solicitação e Resposta.

use crate::redator::{redigir_com_redator, Redator};
use crate::titulo::{decodificar_uri, nome_base};
use regex::Regex;
use std::sync::LazyLock;

static RE_QUOTE_LINE: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"^>(\s|$)").expect("regex valida"));

static RE_URL: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"https?://\S+").expect("regex valida"));

static RE_ANEXO: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r#"@"([^"]+)""#).expect("regex valida"));

static RE_OBSIDIAN_LINK: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r#"obsidian://open\?[^\s]+file=([^&\s"'<>)\]]+)"#).expect("regex valida")
});

static RE_OBSIDIAN_QUALQUER: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"obsidian://\S+").expect("regex valida"));

static RE_ESPACOS_MULTIPLOS: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"\s+").expect("regex valida"));

static RE_QUEBRAS_TRIPLAS: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"\n{3,}").expect("regex valida"));

static RE_HEADING_LINHA: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"^(#{1,6})\s+(.*)$").expect("regex valida"));

static RE_PADROES_FECHO: LazyLock<Vec<Regex>> = LazyLock::new(|| {
    vec![
        Regex::new(r"(?i)devo (criar|atualizar) (o|um) log").expect("regex valida"),
        Regex::new(r"(?i)quer que eu (mude|faça|execute|implemente)").expect("regex valida"),
        Regex::new(r"(?i)posso prosseguir").expect("regex valida"),
        Regex::new(r"(?i)como prefere seguir").expect("regex valida"),
        Regex::new(r"(?i)deseja que eu").expect("regex valida"),
    ]
});

/// Dados para formatar a solicitação do usuário.
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct DadosSolicitacao {
    pub texto_usuario: String,
    pub texto_bruto: String,
    pub imagens: usize,
}

/// Dados para formatar a resposta do assistente.
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct DadosResposta {
    pub textos_assistente: Vec<String>,
    pub arquivos_modificados: Vec<String>,
}

/// Formata a seção "Solicitação" da entrada de log.
pub fn formatar_solicitacao(dados: &DadosSolicitacao) -> String {
    formatar_solicitacao_com_imagens(dados, &[])
}

/// Formata a seção "Solicitação" anexando referências `![[...]]` de imagens extraídas.
pub fn formatar_solicitacao_com_imagens(dados: &DadosSolicitacao, imagens_md: &[String]) -> String {
    formatar_solicitacao_com_redator(dados, imagens_md, None)
}

/// Como [`formatar_solicitacao_com_imagens`], aceitando um redator opcional de valores do cofre.
pub fn formatar_solicitacao_com_redator(
    dados: &DadosSolicitacao,
    imagens_md: &[String],
    redator: Option<&Redator>,
) -> String {
    let mut parts: Vec<String> = Vec::new();

    let texto_base = if !dados.texto_bruto.is_empty() {
        &dados.texto_bruto
    } else {
        &dados.texto_usuario
    };
    let mut source = redigir_com_redator(texto_base, redator);

    // Filtra linhas que começam com quote ('>')
    let source_filtrado: Vec<&str> = source
        .lines()
        .filter(|l| !RE_QUOTE_LINE.is_match(l))
        .collect();
    source = source_filtrado.join("\n");

    let urls: Vec<String> = RE_URL
        .find_iter(&source)
        .map(|m| m.as_str().to_string())
        .collect();

    let arquivos: Vec<String> = RE_ANEXO
        .captures_iter(&source)
        .filter_map(|cap| cap.get(1).map(|m| m.as_str().to_string()))
        .collect();

    let obsidian_links: Vec<String> = RE_OBSIDIAN_LINK
        .captures_iter(&source)
        .filter_map(|cap| cap.get(1).map(|m| m.as_str().to_string()))
        .collect();

    if dados.imagens > 0 || !imagens_md.is_empty() {
        parts.push("O usuário enviou print(s)/imagem(ns)".to_string());
    }

    if !arquivos.is_empty() {
        let nomes: Vec<&str> = arquivos.iter().map(|f| nome_base(f)).collect();
        parts.push(format!("anexou arquivo(s) ({})", nomes.join(", ")));
    }

    if !obsidian_links.is_empty() {
        for link in obsidian_links {
            let dec = decodificar_uri(&link);
            let b = nome_base(&dec);
            let nota = b.strip_suffix(".md").unwrap_or(b);
            parts.push(format!("enviou link da nota [[{nota}]]"));
        }
    } else if !urls.is_empty() {
        parts.push(format!("enviou link `{}`", urls[0]));
    }

    let texto_para_limpar = if !dados.texto_usuario.is_empty() {
        &dados.texto_usuario
    } else {
        &source
    };

    let mut clean = redigir_com_redator(texto_para_limpar, redator);
    clean = RE_URL.replace_all(&clean, "").into_owned();
    clean = RE_ANEXO.replace_all(&clean, "").into_owned();
    clean = RE_OBSIDIAN_QUALQUER.replace_all(&clean, "").into_owned();
    clean = RE_ESPACOS_MULTIPLOS.replace_all(&clean, " ").into_owned();
    let clean = clean.trim().to_string();

    let base = if !clean.is_empty() {
        if !parts.is_empty() {
            format!("{} e solicitou: \"{}\"", parts.join("; "), clean)
        } else {
            clean
        }
    } else if !parts.is_empty() {
        format!("{}.", parts.join("; "))
    } else {
        "O usuário não forneceu descrição em texto.".to_string()
    };

    if imagens_md.is_empty() {
        base
    } else {
        format!("{base}\n\n{}", imagens_md.join("\n"))
    }
}

/// Formata a seção "Resposta" da entrada de log.
pub fn formatar_resposta(dados: &DadosResposta) -> String {
    formatar_resposta_com_imagens(dados, &[])
}

/// Formata a seção "Resposta" anexando referências `![[...]]` de imagens geradas/retornadas.
pub fn formatar_resposta_com_imagens(dados: &DadosResposta, imagens_md: &[String]) -> String {
    formatar_resposta_com_redator(dados, imagens_md, None)
}

/// Como [`formatar_resposta_com_imagens`], aceitando um redator opcional de valores do cofre.
pub fn formatar_resposta_com_redator(
    dados: &DadosResposta,
    imagens_md: &[String],
    redator: Option<&Redator>,
) -> String {
    let mut acoes = String::new();
    if !dados.arquivos_modificados.is_empty() {
        let arquivos_formatados: Vec<String> = dados
            .arquivos_modificados
            .iter()
            .map(|f| format!("`{f}`"))
            .collect();
        acoes = format!(
            "Arquivos modificados/criados: {}.",
            arquivos_formatados.join(", ")
        );
    }

    let texto_completo = dados.textos_assistente.join("\n\n");
    let full = redigir_com_redator(texto_completo.trim(), redator);
    let base = if full.is_empty() {
        if !acoes.is_empty() {
            acoes
        } else if !imagens_md.is_empty() {
            String::new()
        } else {
            "Solicitação processada e concluída.".to_string()
        }
    } else {
        let mut limpos: Vec<String> = Vec::new();
        for linha in full.lines() {
            let linha_trim = linha.trim();
            if RE_PADROES_FECHO.iter().any(|re| re.is_match(linha_trim)) {
                continue;
            }

            if let Some(caps) = RE_HEADING_LINHA.captures(linha) {
                let texto = caps.get(2).map_or("", |m| m.as_str()).trim();
                let texto_sem_bold =
                    if texto.starts_with("**") && texto.ends_with("**") && texto.len() >= 4 {
                        &texto[2..texto.len() - 2]
                    } else {
                        texto
                    };
                limpos.push(format!("**{texto_sem_bold}**"));
            } else {
                limpos.push(linha.to_string());
            }
        }

        let resultado_bruto = limpos.join("\n");
        let resultado_trim = resultado_bruto.trim();
        let resultado = RE_QUEBRAS_TRIPLAS
            .replace_all(resultado_trim, "\n\n")
            .into_owned();

        if !acoes.is_empty() && !resultado.is_empty() {
            format!("{acoes}\n\n{resultado}")
        } else if !resultado.is_empty() {
            resultado
        } else if !acoes.is_empty() {
            acoes
        } else if !imagens_md.is_empty() {
            String::new()
        } else {
            "Solicitação processada e concluída.".to_string()
        }
    };

    if imagens_md.is_empty() {
        base
    } else if base.is_empty() {
        imagens_md.join("\n")
    } else {
        format!("{base}\n\n{}", imagens_md.join("\n"))
    }
}

/// Trunca o prompt de subagentes em 1500 caracteres Unicode seguidos por "…".
pub fn truncar_prompt_subagente(prompt: &str) -> String {
    let chars: Vec<char> = prompt.chars().collect();
    if chars.len() > 1500 {
        let cortado: String = chars[..1500].iter().collect();
        format!("{}…", cortado.trim_end())
    } else {
        prompt.to_string()
    }
}
