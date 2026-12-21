//! Montagem, atualização e higienização de notas de log no Obsidian.

use crate::redator::{redigir_com_redator, Redator};
use crate::tempo::carimbo_arquivo;
use crate::titulo::sanitizar_nome_arquivo;
use chrono::{DateTime, Utc};
use regex::Regex;
use std::path::{Path, PathBuf};
use std::sync::LazyLock;

/// Agente gerador da nota de log.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Agente {
    Claude,
    Gemini,
    /// Grok Build (janela de agentes).
    Grok,
    /// OpenAI Codex (ADR 0033).
    Codex,
}

impl Agente {
    pub fn as_str(&self) -> &'static str {
        match self {
            Agente::Claude => "claude",
            Agente::Gemini => "gemini",
            Agente::Grok => "grok",
            Agente::Codex => "codex",
        }
    }
}

/// Dados de uma entrada individual (turno de conversa) na nota de log.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EntradaNota {
    pub carimbo: String,
    pub titulo: String,
    pub solicitacao: String,
    pub resposta: String,
}

impl EntradaNota {
    pub fn cabecalho(&self) -> String {
        format!("{} - {}", self.carimbo, self.titulo)
    }

    pub fn link_sumario(&self) -> String {
        let h = self.cabecalho();
        format!("- [[#{h}|{h}]]")
    }

    pub fn markdown(&self) -> String {
        format!(
            "## {}\n\n**Solicitação:** {}\n\n**Resposta:** {}\n",
            self.cabecalho(),
            self.solicitacao,
            self.resposta
        )
    }
}

/// Cabeçalho e metadados de frontmatter para a criação de uma nota de log.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CabecalhoNota {
    pub agente: Agente,
    pub tags_extras: Vec<String>,
    /// Nomes de notas vinculadas no campo `up`, sem colchetes.
    pub up: Vec<String>,
    pub sessao: String,
    pub props_extras: Vec<(String, String)>,
    pub jsonl: Option<String>,
    pub jsonl_caminho: Option<String>,
    pub projeto: Option<String>,
    pub branches: Vec<String>,
    pub tickets: Vec<String>,
    pub prs: Vec<String>,
    pub projetos_citados: Vec<String>,
    pub subagentes: Vec<String>,
    pub forks: Vec<String>,
}

/// Cria o conteúdo completo de uma nova nota de log Markdown com frontmatter, sumário e entradas.
pub fn montar_nota(
    titulo: &str,
    cab: &CabecalhoNota,
    fatos: &[String],
    entradas: &[EntradaNota],
) -> String {
    montar_nota_com_redator(titulo, cab, fatos, entradas, None)
}

/// Como [`montar_nota`], aceitando um redator opcional de valores do cofre.
pub fn montar_nota_com_redator(
    titulo: &str,
    cab: &CabecalhoNota,
    fatos: &[String],
    entradas: &[EntradaNota],
    redator: Option<&Redator>,
) -> String {
    let mut fm = vec![
        "---".to_string(),
        "tags:".to_string(),
        "  - log".to_string(),
        format!("  - {}", cab.agente.as_str()),
    ];
    for tag in &cab.tags_extras {
        fm.push(format!("  - {tag}"));
    }
    fm.push("  - sessao/ativo".to_string());

    if cab.up.len() == 1 {
        fm.push(format!("up: \"[[{}]]\"", cab.up[0]));
    } else if cab.up.len() > 1 {
        fm.push("up:".to_string());
        for u in &cab.up {
            fm.push(format!("  - \"[[{u}]]\""));
        }
    }

    fm.push(format!("sessao: {}", cab.sessao));
    fm.push("Status da Sessão: Ativo".to_string());

    for (k, v) in &cab.props_extras {
        let json_val = serde_json::to_string(v).unwrap_or_else(|_| format!("\"{v}\""));
        fm.push(format!("{k}: {json_val}"));
    }

    if let Some(jsonl) = &cab.jsonl {
        let json_val = serde_json::to_string(jsonl).unwrap_or_else(|_| format!("\"{jsonl}\""));
        fm.push(format!("jsonl: {json_val}"));
    }
    if let Some(jsonl_caminho) = &cab.jsonl_caminho {
        let json_val =
            serde_json::to_string(jsonl_caminho).unwrap_or_else(|_| format!("\"{jsonl_caminho}\""));
        fm.push(format!("jsonl_caminho: {json_val}"));
    }

    if let Some(proj) = &cab.projeto {
        fm.push(format!("projeto: \"[[{proj}]]\""));
    }

    if !cab.branches.is_empty() {
        fm.push("branches:".to_string());
        for b in &cab.branches {
            fm.push(format!("  - \"[[{b}]]\""));
        }
    }

    if !cab.tickets.is_empty() {
        fm.push("tickets_citados:".to_string());
        for t in &cab.tickets {
            fm.push(format!("  - {t}"));
        }
    }

    if !cab.prs.is_empty() {
        fm.push("prs_citados:".to_string());
        for pr in &cab.prs {
            fm.push(format!("  - \"{pr}\""));
        }
    }

    if !cab.projetos_citados.is_empty() {
        fm.push("projetos_citados:".to_string());
        for p in &cab.projetos_citados {
            fm.push(format!("  - \"[[{p}]]\""));
        }
    }

    if !cab.subagentes.is_empty() {
        fm.push("subagentes:".to_string());
        for s in &cab.subagentes {
            fm.push(format!("  - \"[[{s}]]\""));
        }
    }

    if !cab.forks.is_empty() {
        fm.push("forks:".to_string());
        for f in &cab.forks {
            fm.push(format!("  - \"[[{f}]]\""));
        }
    }

    fm.push("---".to_string());

    let summary = entradas
        .iter()
        .map(|e| e.link_sumario())
        .collect::<Vec<_>>()
        .join("\n");
    let body = entradas
        .iter()
        .map(|e| e.markdown())
        .collect::<Vec<_>>()
        .join("\n");

    let base = format!(
        "{}\n# {}\n\n## Sumário\n{}\n\n---\n\n{}",
        fm.join("\n"),
        redigir_com_redator(titulo, redator),
        summary,
        body
    );

    let fatos_filtrados: Vec<String> = fatos
        .iter()
        .map(|f| f.trim().to_string())
        .filter(|f| !f.is_empty())
        .collect();

    if fatos_filtrados.is_empty() {
        base
    } else {
        let (com_fatos, _) = adicionar_fatos_com_redator(&base, &fatos_filtrados, redator);
        com_fatos
    }
}

static RE_SECAO_ENTRADA: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(?m)^##\s+.*?(\d{2}/\d{2}/\d{4}\s*-\s*\d{2}:\d{2}).*$").expect("regex valida")
});

static RE_HIFEN_CARIMBO: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"\s*-\s*").expect("regex valida"));

struct SecaoEntrada<'a> {
    carimbo: String,
    fim: usize,
    texto: &'a str,
}

fn extrair_secoes(content: &str) -> Vec<SecaoEntrada<'_>> {
    let mut matches = Vec::new();
    for cap in RE_SECAO_ENTRADA.captures_iter(content) {
        let m = cap.get(0).unwrap();
        let carimbo_raw = cap.get(1).map_or("", |c| c.as_str());
        let carimbo = RE_HIFEN_CARIMBO
            .replace_all(carimbo_raw.trim(), " - ")
            .into_owned();
        matches.push((m.start(), carimbo));
    }
    let mut secoes = Vec::new();
    for i in 0..matches.len() {
        let (inicio, ref carimbo) = matches[i];
        let fim = if i + 1 < matches.len() {
            matches[i + 1].0
        } else {
            content.len()
        };
        secoes.push(SecaoEntrada {
            carimbo: carimbo.clone(),
            fim,
            texto: &content[inicio..fim],
        });
    }
    secoes
}

const MARCADOR_RESPOSTA: &str = "\n\n**Resposta:** ";
const MARCADOR_CONTINUACAO: &str = "\n\n**Resposta (continuação):** ";

static RE_LINHA_ARQUIVOS: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(?m)^Arquivos modificados/criados: [^\n]+(?:\n\n|$)").expect("regex valida")
});

fn calcular_continuacao(texto_secao: &str, novo_markdown: &str) -> Option<String> {
    let new_resp_idx = novo_markdown.find(MARCADOR_RESPOSTA)?;
    let old_resp_idx = texto_secao.find(MARCADOR_RESPOSTA)?;

    let full_resp = novo_markdown[new_resp_idx + MARCADOR_RESPOSTA.len()..].trim();
    let written_raw = texto_secao[old_resp_idx + MARCADOR_RESPOSTA.len()..].trim();
    let combined_existing = written_raw
        .split(MARCADOR_CONTINUACAO)
        .map(|s| s.trim())
        .collect::<Vec<_>>()
        .join("\n\n");

    if full_resp.is_empty()
        || full_resp == combined_existing
        || combined_existing.contains(full_resp)
    {
        return None;
    }

    if full_resp.starts_with(&combined_existing) {
        let tail = full_resp[combined_existing.len()..].trim();
        if !tail.is_empty() {
            return Some(tail.to_string());
        }
        return None;
    }

    // Caso onde arquivos modificados mudaram a linha inicial
    let full_files = RE_LINHA_ARQUIVOS.find(full_resp).map(|m| m.as_str().trim());
    let old_files = RE_LINHA_ARQUIVOS
        .find(&combined_existing)
        .map(|m| m.as_str().trim());
    let full_body = RE_LINHA_ARQUIVOS.replace(full_resp, "").trim().to_string();
    let old_body = RE_LINHA_ARQUIVOS
        .replace(&combined_existing, "")
        .trim()
        .to_string();

    if !old_body.is_empty() && full_body.starts_with(&old_body) {
        let tail = full_body[old_body.len()..].trim();
        let mut parts = Vec::new();
        if let Some(ff) = full_files {
            if Some(ff) != old_files && !written_raw.contains(ff) {
                parts.push(ff);
            }
        }
        if !tail.is_empty() {
            parts.push(tail);
        }
        if !parts.is_empty() {
            return Some(parts.join("\n\n"));
        }
    }

    None
}

/// Adiciona novas entradas a uma nota existente de forma idempotente e estritamente append-only.
///
/// Casa por posição quando há pelo menos tantos turnos quanto seções gravadas;
/// caso contrário, casa por carimbo (tratando repetidos como lista).
pub fn acrescentar_entradas(texto: &str, novas: &[EntradaNota]) -> (String, usize) {
    let secoes = extrair_secoes(texto);
    let mut links: Vec<String> = Vec::new();
    let mut records: Vec<String> = Vec::new();
    let mut continuations: Vec<(usize, String)> = Vec::new();

    if novas.len() >= secoes.len() {
        for (i, secao) in secoes.iter().enumerate() {
            if i >= novas.len() {
                continue;
            }
            let nova = &novas[i];
            if let Some(cont) = calcular_continuacao(secao.texto, &nova.markdown()) {
                continuations.push((i, cont));
            }
        }
        for nova in novas.iter().skip(secoes.len()) {
            links.push(nova.link_sumario());
            records.push(nova.markdown());
        }
    } else {
        let mut vistos: Vec<String> = secoes.iter().map(|s| s.carimbo.clone()).collect();
        for nova in novas {
            if let Some(pos) = vistos.iter().position(|c| c == &nova.carimbo) {
                vistos.remove(pos);
            } else {
                links.push(nova.link_sumario());
                records.push(nova.markdown());
            }
        }
    }

    if records.is_empty() && continuations.is_empty() {
        return (texto.to_string(), 0);
    }

    let mut next = texto.to_string();
    // Aplica continuações da última seção para a primeira para preservar offsets
    for (sec_idx, cont_text) in continuations.iter().rev() {
        let sec = &secoes[*sec_idx];
        let head = next[..sec.fim].trim_end();
        let tail = &next[sec.fim..];
        let tail_formatado = if tail.starts_with('\n') {
            tail.to_string()
        } else if !tail.is_empty() {
            format!("\n{tail}")
        } else {
            String::new()
        };
        next = format!("{head}\n\n**Resposta (continuação):** {cont_text}\n{tail_formatado}");
    }

    if !records.is_empty() {
        static RE_SUMARIO: LazyLock<Regex> = LazyLock::new(|| {
            Regex::new(r"(?s)(## Sumário\s*\n)(.*?)(\n---|\n## )").expect("regex valida")
        });

        if let Some(caps) = RE_SUMARIO.captures(&next) {
            let m = caps.get(0).unwrap();
            let header = caps.get(1).map_or("", |c| c.as_str());
            let body = caps.get(2).map_or("", |c| c.as_str()).trim_end();
            let tail = caps.get(3).map_or("", |c| c.as_str());
            let rebuilt = format!("{header}{body}\n{}\n", links.join("\n"));
            next = format!(
                "{}{}{}{}",
                &next[..m.start()],
                rebuilt,
                tail,
                &next[m.start() + m.len()..]
            );
        }

        if !next.ends_with("\n\n") {
            next = format!("{}\n\n", next.trim_end());
        }
        next.push_str(&records.join("\n"));
    }

    let total_adicionado = records.len() + continuations.len();
    (next, total_adicionado)
}

static RE_CABECALHO_FATOS: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"## Decisões e Fatos da Sessão[ \t]*\r?\n").expect("regex valida")
});

static RE_FIM_SECAO_FATOS: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"\r?\n(?:---|## )").expect("regex valida"));

fn extrair_texto_fato(linha: &str) -> String {
    static RE_FATO_LIMPO: LazyLock<Regex> =
        LazyLock::new(|| Regex::new(r"^(?:-\s*)?(?:\[[^\]]*\]\s*)?").expect("regex valida"));
    RE_FATO_LIMPO.replace(linha.trim(), "").trim().to_string()
}

/// Adiciona decisões e fatos da sessão, pulando duplicatas exatas.
pub fn adicionar_fatos<S: AsRef<str>>(texto: &str, fatos: &[S]) -> (String, usize) {
    adicionar_fatos_com_redator(texto, fatos, None)
}

/// Como [`adicionar_fatos`], aceitando um redator opcional de valores do cofre.
pub fn adicionar_fatos_com_redator<S: AsRef<str>>(
    texto: &str,
    fatos: &[S],
    redator: Option<&Redator>,
) -> (String, usize) {
    let mut limpos: Vec<String> = Vec::new();
    for f in fatos {
        let t = f.as_ref().trim();
        if !t.is_empty() {
            let redigido = redigir_com_redator(t, redator);
            if !limpos.contains(&redigido) {
                limpos.push(redigido);
            }
        }
    }

    if limpos.is_empty() {
        return (texto.to_string(), 0);
    }

    if let Some(cab) = RE_CABECALHO_FATOS.find(texto) {
        let inicio_corpo = cab.end();
        let at = RE_FIM_SECAO_FATOS
            .find(&texto[inicio_corpo..])
            .map(|fim| inicio_corpo + fim.start())
            .unwrap_or(texto.len());
        let corpo = &texto[inicio_corpo..at];
        let presentes: Vec<String> = corpo
            .lines()
            .map(extrair_texto_fato)
            .filter(|s| !s.is_empty())
            .collect();

        let novos: Vec<&String> = limpos
            .iter()
            .filter(|f| {
                let texto_fato = extrair_texto_fato(f.as_str());
                !presentes.contains(&texto_fato)
            })
            .collect();

        if novos.is_empty() {
            return (texto.to_string(), 0);
        }

        let head = texto[..at].trim_end();
        let mut linhas = Vec::new();
        for f in &novos {
            if f.starts_with("- ") {
                linhas.push(f.to_string());
            } else {
                linhas.push(format!("- {f}"));
            }
        }
        let resultado = format!("{head}\n{}{}", linhas.join("\n"), &texto[at..]);
        return (resultado, novos.len());
    }

    // Seção ainda não existe: criar entre o Sumário e o '---'
    let idx_sumario = match texto.find("## Sumário") {
        Some(i) => i,
        None => return (texto.to_string(), 0),
    };
    let idx_separador = match texto[idx_sumario..].find("\n---") {
        Some(i) => idx_sumario + i,
        None => return (texto.to_string(), 0),
    };

    let head = texto[..idx_separador].trim_end();
    let mut linhas = Vec::new();
    for f in &limpos {
        if f.starts_with("- ") {
            linhas.push(f.to_string());
        } else {
            linhas.push(format!("- {f}"));
        }
    }
    let resultado = format!(
        "{head}\n\n## Decisões e Fatos da Sessão\n{}\n{}",
        linhas.join("\n"),
        &texto[idx_separador..]
    );
    (resultado, limpos.len())
}

/// Divide o texto entre as linhas do frontmatter (sem os `---` delimitadores) e o restante do corpo.
fn dissecar_frontmatter(texto: &str) -> Option<(Vec<String>, String)> {
    if !texto.starts_with("---") {
        return None;
    }
    let linhas = texto.lines().map(|l| l.to_string()).collect::<Vec<_>>();
    if linhas.is_empty() || linhas[0] != "---" {
        return None;
    }
    // Procura o fechamento do frontmatter
    let mut idx_fechamento = None;
    for (i, linha) in linhas.iter().enumerate().skip(1) {
        if linha == "---" {
            idx_fechamento = Some(i);
            break;
        }
    }
    let idx_fechamento = idx_fechamento?;
    let fm_linhas = linhas[1..idx_fechamento].to_vec();
    let corpo_linhas = linhas[idx_fechamento..].join("\n");
    Some((fm_linhas, corpo_linhas))
}

/// Mescla tickets citados, pull requests citados e projetos citados no frontmatter da nota sem duplicatas.
pub fn mesclar_entidades(
    texto: &str,
    tickets: &[String],
    prs: &[String],
    projetos: &[String],
) -> String {
    let (mut fm, corpo) = match dissecar_frontmatter(texto) {
        Some(res) => res,
        None => return texto.to_string(),
    };

    let mut modificado = false;

    // Tickets citados: lista sem aspas
    if !tickets.is_empty() {
        modificado |= mesclar_lista_fm(&mut fm, "tickets_citados", tickets, false, false);
    }

    // PRs citados: lista com aspas
    if !prs.is_empty() {
        modificado |= mesclar_lista_fm(&mut fm, "prs_citados", prs, true, false);
    }

    // Projetos citados: lista com aspas e wikilink
    if !projetos.is_empty() {
        modificado |= mesclar_lista_fm(&mut fm, "projetos_citados", projetos, true, true);
    }

    if !modificado {
        return texto.to_string();
    }

    format!("---\n{}\n{}", fm.join("\n"), corpo)
}

fn mesclar_lista_fm(
    fm: &mut Vec<String>,
    chave: &str,
    novos: &[String],
    com_aspas: bool,
    com_wikilink: bool,
) -> bool {
    let mut idx_chave = None;
    for (i, linha) in fm.iter().enumerate() {
        if linha.trim_end() == format!("{chave}:") {
            idx_chave = Some(i);
            break;
        }
    }

    let mut itens_para_adicionar = Vec::new();
    for item in novos {
        let formatado = if com_wikilink {
            if item.starts_with("[[") && item.ends_with("]]") {
                item.to_string()
            } else {
                format!("[[{item}]]")
            }
        } else {
            item.to_string()
        };
        let linha = if com_aspas {
            format!("  - \"{formatado}\"")
        } else {
            format!("  - {formatado}")
        };
        itens_para_adicionar.push(linha);
    }

    match idx_chave {
        Some(idx) => {
            // Coleta itens já existentes
            let mut itens_existentes = Vec::new();
            let mut ultimo_idx = idx;
            for (i, linha) in fm.iter().enumerate().skip(idx + 1) {
                if linha.starts_with("  - ") {
                    itens_existentes.push(linha.trim().to_string());
                    ultimo_idx = i;
                } else {
                    break;
                }
            }

            let mut inseridos = 0;
            for linha in itens_para_adicionar {
                if !itens_existentes.contains(&linha.trim().to_string()) {
                    fm.insert(ultimo_idx + 1 + inseridos, linha);
                    inseridos += 1;
                }
            }
            inseridos > 0
        }
        None => {
            fm.push(format!("{chave}:"));
            for linha in itens_para_adicionar {
                fm.push(linha);
            }
            true
        }
    }
}

/// Define ou atualiza uma propriedade escalar no frontmatter da nota.
pub fn definir_propriedade(texto: &str, chave: &str, valor: &str) -> String {
    let (mut fm, corpo) = match dissecar_frontmatter(texto) {
        Some(res) => res,
        None => return texto.to_string(),
    };

    let prefixo = format!("{chave}:");
    let mut substituido = false;
    for linha in &mut fm {
        if linha.starts_with(&prefixo) {
            *linha = format!("{chave}: {valor}");
            substituido = true;
            break;
        }
    }
    if !substituido {
        fm.push(format!("{chave}: {valor}"));
    }

    format!("---\n{}\n{}", fm.join("\n"), corpo)
}

/// Adiciona um item a uma lista no frontmatter (como subagentes ou forks), sem duplicar.
pub fn adicionar_a_lista(texto: &str, chave: &str, item: &str) -> String {
    let (mut fm, corpo) = match dissecar_frontmatter(texto) {
        Some(res) => res,
        None => return texto.to_string(),
    };

    let item_formatado = if item.starts_with("[[") && item.ends_with("]]") {
        item.to_string()
    } else {
        format!("[[{item}]]")
    };
    let linha_item = format!("  - \"{item_formatado}\"");

    let mut idx_chave = None;
    for (i, linha) in fm.iter().enumerate() {
        if linha.trim_end() == format!("{chave}:") {
            idx_chave = Some(i);
            break;
        }
    }

    let modificado = match idx_chave {
        Some(idx) => {
            let mut existe = false;
            let mut ultimo_idx = idx;
            for (i, linha) in fm.iter().enumerate().skip(idx + 1) {
                if linha.starts_with("  - ") {
                    if linha.trim() == linha_item.trim() {
                        existe = true;
                        break;
                    }
                    ultimo_idx = i;
                } else {
                    break;
                }
            }
            if !existe {
                fm.insert(ultimo_idx + 1, linha_item);
                true
            } else {
                false
            }
        }
        None => {
            fm.push(format!("{chave}:"));
            fm.push(linha_item);
            true
        }
    };

    if !modificado {
        return texto.to_string();
    }

    format!("---\n{}\n{}", fm.join("\n"), corpo)
}

/// Gera o nome de arquivo padrão de uma nota de log: `"dd-MM-yyyy - HHhmm - <título sanitizado>.md"`.
pub fn nome_arquivo(
    primeiro_instante: DateTime<Utc>,
    titulo: &str,
    deslocamento_min: Option<i32>,
) -> String {
    let carimbo = carimbo_arquivo(primeiro_instante, deslocamento_min);
    let sanitizado = sanitizar_nome_arquivo(titulo);
    format!("{carimbo} - {sanitizado}.md")
}

/// Determina um caminho único evitando colisões de nomes de arquivos na mesma pasta.
pub fn caminho_unico(
    pasta: &Path,
    nome: &str,
    id_sessao: &str,
    existe: &dyn Fn(&Path) -> bool,
) -> PathBuf {
    let base_nome = nome.strip_suffix(".md").unwrap_or(nome);
    let desejado = pasta.join(format!("{base_nome}.md"));
    if !existe(&desejado) {
        return desejado;
    }

    let id_curto: String = id_sessao.chars().take(6).collect();
    let sufixo_curto = pasta.join(format!("{base_nome} ({id_curto}).md"));
    if !existe(&sufixo_curto) {
        return sufixo_curto;
    }

    let sufixo_completo = pasta.join(format!("{base_nome} ({id_sessao}).md"));
    if !existe(&sufixo_completo) {
        return sufixo_completo;
    }

    let mut contador = 2;
    loop {
        let candidato = pasta.join(format!("{base_nome} ({id_curto}-{contador}).md"));
        if !existe(&candidato) {
            return candidato;
        }
        contador += 1;
    }
}

/// Renomeia o título da nota trocando apenas a linha `# ` do cabeçalho principal,
/// preservando intactos caracteres especiais como `$1` e `$&`.
pub fn renomear_titulo(texto: &str, novo_titulo: &str) -> String {
    for line in texto.lines() {
        if line.starts_with("# ") {
            if let Some(pos) = texto.find(line) {
                let mut out = String::with_capacity(texto.len() + novo_titulo.len());
                out.push_str(&texto[..pos]);
                out.push_str("# ");
                out.push_str(novo_titulo);
                out.push_str(&texto[pos + line.len()..]);
                return out;
            }
        }
    }
    texto.to_string()
}
