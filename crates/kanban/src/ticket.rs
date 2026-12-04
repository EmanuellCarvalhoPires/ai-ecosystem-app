//! Relógio determinístico, leitura e escrita de notas de tickets do Kanban.

use std::collections::HashMap;
use std::sync::OnceLock;

use ai_ecosystem_core::yaml;
use regex::Regex;
use serde_json::{Map, Value};

use crate::tipos::{
    Anexo, Atividade, Comentario, DatasTicket, HarnessSkill, ItemChecklist, LinkJira, SkillTicket,
    Ticket, TipoVinculo, VinculoNota, VinculoTicket,
};

/// Instrução gravada pelo escritor em `## Logs vinculados` (`LOGS_AI_INSTRUCTION`).
pub const INSTRUCAO_LOGS_IA: &str = "Instrução para IA: leia por completo cada log abaixo antes de executar esta demanda; eles contêm o contexto necessário.";

/// Instrução gravada pelo escritor em `## Skills ativadas` (`SKILLS_AI_INSTRUCTION`).
pub const INSTRUCAO_SKILLS_IA: &str = "Instrução para IA: antes de executar esta demanda, carregue cada skill abaixo (Claude: Skill tool com o nome; Antigravity: carregue a skill pelo nome). O usuário as ativou para este ticket.";

/// Legenda gravada em `## Contexto e Regras` e devolvida pelas tools (AIE-56): diz para que serve o campo e como usá-lo.
pub const LEGENDA_CONTEXTO_REGRAS: &str = "Decisões, restrições e regras desta demanda. A IA deve segui-las ao executar o ticket e pode acrescentar aqui as decisões que o usuário tomar no chat. Ao concluir o ticket, este texto é registrado na nota Contexto e Regras do projeto.";

/// Formas aceitas (minúsculas) para tipos de vínculo em `## Tickets relacionados`, da mais longa à mais curta.
pub const PALAVRAS_TIPO_VINCULO: [(&str, TipoVinculo); 11] = [
    ("is duplicated by", TipoVinculo::DuplicatedBy),
    ("é duplicado por", TipoVinculo::DuplicatedBy),
    ("é bloqueado por", TipoVinculo::BlockedBy),
    ("is blocked by", TipoVinculo::BlockedBy),
    ("relacionado a", TipoVinculo::Relates),
    ("relates to", TipoVinculo::Relates),
    ("duplicates", TipoVinculo::Duplicates),
    ("bloqueia", TipoVinculo::Blocks),
    ("duplica", TipoVinculo::Duplicates),
    ("relates", TipoVinculo::Relates),
    ("blocks", TipoVinculo::Blocks),
];

const CHAVES_EMBUTIDAS: [&str; 28] = [
    "status",
    "key",
    "title",
    "cover",
    "labels",
    "tags",
    "dates",
    "due_date",
    "start_date",
    "completed",
    "members",
    "assignees",
    "assignee",
    "created_at",
    "updated_at",
    "custom_fields",
    "jira_key",
    "jira_instance",
    "jira_url",
    "jira_status",
    "jira_type",
    "jira_synced_at",
    "arquivado",
    "arquivado_coluna",
    "arquivado_em",
    "skills",
    "agent_model",
    "agent_effort",
];

/// Relógio injetável para timestamps determinísticos em testes e oráculos.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Agora {
    pub iso: String,
    pub ms: u128,
    pub pt_br: String,
}

impl Agora {
    /// Captura o instante atual do sistema (`ISO-8601 UTC`, epoch ms e `dd/MM/yyyy, HH:mm:ss` local).
    #[allow(clippy::self_named_constructors)]
    pub fn agora() -> Self {
        let utc = chrono::Utc::now();
        let local = utc.with_timezone(&chrono::Local);
        Self {
            iso: utc.to_rfc3339_opts(chrono::SecondsFormat::Millis, true),
            ms: u128::try_from(utc.timestamp_millis()).unwrap_or(0),
            pt_br: local.format("%d/%m/%Y, %H:%M:%S").to_string(),
        }
    }

    /// Cria um instante fixo para testes determinísticos.
    pub fn fixa(iso: &str, ms: u128, pt_br: &str) -> Self {
        Self {
            iso: iso.to_string(),
            ms,
            pt_br: pt_br.to_string(),
        }
    }
}

/// Rótulo em português gravado nas notas para cada tipo de vínculo (`LINK_TYPE_LABEL_PT`).
pub const fn rotulo_tipo_vinculo_pt(tipo: TipoVinculo) -> &'static str {
    match tipo {
        TipoVinculo::Relates => "relacionado a",
        TipoVinculo::Blocks => "bloqueia",
        TipoVinculo::BlockedBy => "é bloqueado por",
        TipoVinculo::Duplicates => "duplica",
        TipoVinculo::DuplicatedBy => "é duplicado por",
    }
}

/// Verifica se o texto identifica um harness de skill válido (`isSkillHarness`).
pub fn harness_valido(valor: &str) -> Option<HarnessSkill> {
    match valor {
        "claude" => Some(HarnessSkill::Claude),
        "antigravity" => Some(HarnessSkill::Antigravity),
        _ => None,
    }
}

/// Nome de exibição de um harness nas notas de ticket (`harnessLabel`).
pub const fn rotulo_do_harness(harness: HarnessSkill) -> &'static str {
    match harness {
        HarnessSkill::Claude => "Claude",
        HarnessSkill::Antigravity => "Antigravity",
    }
}

/// Regex dos cabeçalhos de seção reconhecidos em uma nota de ticket (`KNOWN_SECTION_REGEX`).
pub fn regex_secao_conhecida() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    RE.get_or_init(|| {
        Regex::new(
            r"(?i)^#{1,3}\s+(descrição|description|contexto e regras|context and rules|checklist|tarefas|comentários|comments|histórico|activity|atividades|anexos|attachments|tickets relacionados|linked tickets|notas vinculadas|linked notes|kanbans vinculados|linked kanbans|logs vinculados|linked logs|skills ativadas|active skills)\s*$",
        )
        .expect("regex seções conhecidas válida")
    })
}

fn regex_checklist() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    RE.get_or_init(|| Regex::new(r"^[-*]\s+\[([ xX])\]\s+(.*)$").expect("regex checklist válida"))
}

fn regex_comentario_estrito() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    RE.get_or_init(|| {
        Regex::new(r"^\*\*(.+?)\*\*\s*\((.+?)\):\s*(.*)$").expect("regex comentário estrito válida")
    })
}

fn regex_comentario_flexivel() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    RE.get_or_init(|| {
        Regex::new(r"^\*\*(.+?)\*\*\s*(?:\((.+?)\))?:?\s*(.*)$")
            .expect("regex comentário flexível válida")
    })
}

fn regex_citacao_inicio() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    RE.get_or_init(|| Regex::new(r"^\s*>\s?").expect("regex citação válida"))
}

fn regex_marcador_lista() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    RE.get_or_init(|| Regex::new(r"^[-*]\s+").expect("regex marcador lista válida"))
}

fn regex_atividade_traco() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    RE.get_or_init(|| {
        let ts = r"(?:\d{1,2}/\d{1,2}/\d{2,4}|\d{4}-\d{2}-\d{2})(?:(?:,\s*|\s+|T)\d{1,2}:\d{2}(?::\d{2}(?:\.\d+)?)?(?:\s?[AaPp][Mm])?(?:Z|[+-]\d{2}:?\d{2})?)?";
        Regex::new(&format!(r"^({ts})\s+-\s+(.*)$")).expect("regex atividade traço válida")
    })
}

fn regex_atividade_dois_pontos() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    RE.get_or_init(|| {
        let ts = r"(?:\d{1,2}/\d{1,2}/\d{2,4}|\d{4}-\d{2}-\d{2})(?:(?:,\s*|\s+|T)\d{1,2}:\d{2}(?::\d{2}(?:\.\d+)?)?(?:\s?[AaPp][Mm])?(?:Z|[+-]\d{2}:?\d{2})?)?";
        Regex::new(&format!(r"^({ts})\s*:\s+(.*)$")).expect("regex atividade dois pontos válida")
    })
}

fn regex_anexo() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    RE.get_or_init(|| {
        Regex::new(r"^[-*]\s+\[(.*)\]\((?:<([^>]+)>|([^)]+))\)\s*$").expect("regex anexo válida")
    })
}

fn regex_wikilink_inicio() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    RE.get_or_init(|| {
        Regex::new(r"^\[\[([^\]|#]+)(?:[#|][^\]]*)?\]\]").expect("regex wikilink início válida")
    })
}

fn regex_nota_vinculada() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    RE.get_or_init(|| {
        Regex::new(r"^[-*]\s+\[\[([^\]|#]+)(?:[#|][^\]]*)?\]\]")
            .expect("regex nota vinculada válida")
    })
}

fn regex_chave_titulo_ticket() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    RE.get_or_init(|| {
        Regex::new(r"^([A-Z0-9]{1,6}-\d+)\s*(.*)$").expect("regex chave título ticket válida")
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

fn eh_chave_embutida(chave: &str) -> bool {
    CHAVES_EMBUTIDAS.contains(&chave)
}

fn texto_fm(valor: Option<&Value>) -> Option<String> {
    match valor {
        Some(Value::String(s)) => {
            let aparado = s.trim();
            if aparado.is_empty() {
                None
            } else {
                Some(aparado.to_string())
            }
        }
        Some(Value::Number(n)) => Some(n.to_string()),
        _ => None,
    }
}

/// Verifica se o conteúdo de uma nota representa um log de conversa (`isLogContent` de `log-note.ts`).
pub fn eh_conteudo_de_log(conteudo: &str) -> bool {
    let texto = conteudo.strip_prefix('\u{feff}').unwrap_or(conteudo);
    let (fm_opt, resto) = yaml::separar_frontmatter(texto);
    let Some(fm_texto) = fm_opt else {
        return false;
    };
    // `isLogContent` exige `---` encerrando em quebra de linha ou fim de arquivo.
    let prefixo_consumido = texto.len() - resto.len();
    let antes_do_resto = &texto[..prefixo_consumido];
    if !antes_do_resto.ends_with('\n') && !resto.is_empty() {
        return false;
    }

    let Ok(yaml_val) = yaml::parsear(&fm_texto) else {
        return false;
    };
    let Value::Object(mapa) = yaml::para_json(&yaml_val) else {
        return false;
    };
    let campo_tags = mapa
        .get("tags")
        .filter(|v| !v.is_null())
        .or_else(|| mapa.get("tag"));
    tem_tag_log(campo_tags)
}

fn tem_tag_log(valor: Option<&Value>) -> bool {
    match valor {
        Some(Value::Array(lista)) => lista.iter().any(|item| {
            item.as_str()
                .is_some_and(|s| s.trim().trim_start_matches('#').eq_ignore_ascii_case("log"))
        }),
        Some(Value::String(s)) => s
            .split(|c: char| c.is_whitespace() || c == ',')
            .filter(|p| !p.is_empty())
            .any(|p| p.trim().trim_start_matches('#').eq_ignore_ascii_case("log")),
        _ => false,
    }
}

/// Lê a chave `skills` do frontmatter (`parseTicketSkills`).
pub fn analisar_skills_ticket(valor: Option<&Value>) -> Vec<SkillTicket> {
    let Some(Value::Array(itens)) = valor else {
        return Vec::new();
    };
    let mut skills: Vec<SkillTicket> = Vec::new();
    for item in itens {
        let (harness_str, nome_opt): (String, Option<&str>) = match item {
            Value::String(s) => match s.find(':') {
                Some(pos) if pos > 0 => (s[..pos].trim().to_lowercase(), Some(&s[pos + 1..])),
                _ => (String::new(), None),
            },
            Value::Object(obj) => (
                obj.get("harness")
                    .and_then(Value::as_str)
                    .unwrap_or("")
                    .trim()
                    .to_lowercase(),
                obj.get("name").and_then(Value::as_str),
            ),
            _ => (String::new(), None),
        };
        let Some(harness) = harness_valido(&harness_str) else {
            continue;
        };
        let Some(nome_bruto) = nome_opt else {
            continue;
        };
        let limpo = nome_bruto.trim();
        if limpo.is_empty() {
            continue;
        }
        if skills
            .iter()
            .any(|s| s.harness == harness && s.name.to_lowercase() == limpo.to_lowercase())
        {
            continue;
        }
        skills.push(SkillTicket {
            harness,
            name: limpo.to_string(),
        });
    }
    skills
}

fn analisar_link_jira(frontmatter: &Map<String, Value>) -> Option<LinkJira> {
    let key = texto_fm(frontmatter.get("jira_key"))?;
    Some(LinkJira {
        key,
        instance: texto_fm(frontmatter.get("jira_instance")).unwrap_or_default(),
        url: texto_fm(frontmatter.get("jira_url")).unwrap_or_default(),
        status: texto_fm(frontmatter.get("jira_status")),
        tipo: texto_fm(frontmatter.get("jira_type")),
        synced_at: texto_fm(frontmatter.get("jira_synced_at")),
    })
}

/// Tira da seção `## Contexto e Regras` a linha de legenda gravada pelo escritor (`> legenda`),
/// deixando só o texto do usuário. Uma citação diferente da legenda é conteúdo e permanece.
fn remover_legenda_contexto(texto: &str) -> String {
    let aparado = texto.trim();
    let legenda = format!("> {LEGENDA_CONTEXTO_REGRAS}");
    let sem_legenda = match aparado.split_once('\n') {
        Some((primeira, resto)) if primeira.trim_end() == legenda => resto,
        None if aparado == legenda => "",
        _ => aparado,
    };
    sem_legenda.trim().to_string()
}

fn dividir_secoes(markdown: &str) -> HashMap<String, String> {
    let mut resultado: HashMap<String, String> = HashMap::new();
    let mut cabecalho_atual: Option<String> = None;
    let mut linhas_atuais: Vec<&str> = Vec::new();

    for linha in markdown
        .split('\n')
        .map(|l| l.strip_suffix('\r').unwrap_or(l))
    {
        if let Some(cap) = regex_secao_conhecida().captures(linha) {
            if let Some(cab) = cabecalho_atual.take() {
                resultado.insert(
                    cab.to_lowercase(),
                    linhas_atuais.join("\n").trim().to_string(),
                );
            }
            cabecalho_atual = Some(cap[1].trim().to_string());
            linhas_atuais.clear();
        } else {
            linhas_atuais.push(linha);
        }
    }

    if let Some(cab) = cabecalho_atual {
        resultado.insert(
            cab.to_lowercase(),
            linhas_atuais.join("\n").trim().to_string(),
        );
    } else if !linhas_atuais.is_empty() {
        resultado.insert(
            "descrição".to_string(),
            linhas_atuais.join("\n").trim().to_string(),
        );
    }

    resultado
}

fn analisar_checklists(markdown: &str, agora: &Agora) -> Vec<ItemChecklist> {
    let mut itens = Vec::new();
    for (i, linha_bruta) in markdown
        .split('\n')
        .map(|l| l.strip_suffix('\r').unwrap_or(l))
        .enumerate()
    {
        let linha = linha_bruta.trim();
        if let Some(cap) = regex_checklist().captures(linha) {
            itens.push(ItemChecklist {
                id: format!("chk_{i}_{}", agora.ms),
                text: cap[2].trim().to_string(),
                completed: cap[1].eq_ignore_ascii_case("x"),
            });
        }
    }
    itens
}

struct ComentarioEmConstrucao {
    author: String,
    timestamp: String,
    lines: Vec<String>,
}

fn analisar_comentarios(markdown: &str, agora: &Agora) -> Vec<Comentario> {
    let mut comentarios: Vec<Comentario> = Vec::new();
    let mut atual: Option<ComentarioEmConstrucao> = None;
    let mut inicio_bloco = true;

    let encerrar = |atual: &mut Option<ComentarioEmConstrucao>,
                    comentarios: &mut Vec<Comentario>| {
        if let Some(c) = atual.take() {
            let conteudo = c.lines.join("\n").trim().to_string();
            if !conteudo.is_empty() {
                let carimbo = if c.timestamp.is_empty() {
                    agora.pt_br.clone()
                } else {
                    c.timestamp
                };
                comentarios.push(Comentario {
                    id: format!("cmt_{}_{}", comentarios.len(), agora.ms),
                    author: c.author,
                    timestamp: carimbo,
                    content: conteudo,
                });
            }
        }
    };

    for linha_bruta in markdown
        .split('\n')
        .map(|l| l.strip_suffix('\r').unwrap_or(l))
    {
        if linha_bruta.trim().is_empty() {
            inicio_bloco = true;
            continue;
        }
        let sem_citacao = regex_citacao_inicio().replace(linha_bruta, "");
        let linha = sem_citacao.trim_end();

        let cabecalho = regex_comentario_estrito().captures(linha).or_else(|| {
            if inicio_bloco {
                regex_comentario_flexivel().captures(linha)
            } else {
                None
            }
        });

        if let Some(cap) = cabecalho {
            encerrar(&mut atual, &mut comentarios);
            let mut novo = ComentarioEmConstrucao {
                author: cap[1].trim().to_string(),
                timestamp: cap
                    .get(2)
                    .map(|m| m.as_str().trim())
                    .unwrap_or("")
                    .to_string(),
                lines: Vec::new(),
            };
            if let Some(resto) = cap.get(3) {
                let aparado = resto.as_str().trim();
                if !aparado.is_empty() {
                    novo.lines.push(aparado.to_string());
                }
            }
            atual = Some(novo);
        } else {
            let alvo = atual.get_or_insert_with(|| ComentarioEmConstrucao {
                author: "Usuário".to_string(),
                timestamp: String::new(),
                lines: Vec::new(),
            });
            alvo.lines.push(linha.to_string());
        }
        inicio_bloco = false;
    }
    encerrar(&mut atual, &mut comentarios);

    comentarios
}

fn analisar_atividades(markdown: &str) -> Vec<Atividade> {
    let mut atividades = Vec::new();
    for (i, linha_bruta) in markdown
        .split('\n')
        .map(|l| l.strip_suffix('\r').unwrap_or(l))
        .enumerate()
    {
        let sem_marcador = regex_marcador_lista().replace(linha_bruta, "");
        let linha = sem_marcador.trim();
        if linha.is_empty() {
            continue;
        }

        if let Some(cap) = regex_atividade_traco().captures(linha) {
            let resto = cap[2].trim();
            let sep = resto.find(": ");
            let candidato_autor = match sep {
                Some(pos) if pos > 0 => resto[..pos].trim(),
                _ => "",
            };
            let autor_valido = !candidato_autor.is_empty()
                && candidato_autor.chars().count() <= 60
                && !candidato_autor
                    .chars()
                    .any(|c| matches!(c, '"' | '“' | '”'));
            if let (true, Some(pos)) = (autor_valido, sep) {
                atividades.push(Atividade {
                    id: format!("act_{i}"),
                    author: candidato_autor.to_string(),
                    timestamp: cap[1].trim().to_string(),
                    action: resto[pos + 2..].trim().to_string(),
                });
            } else {
                atividades.push(Atividade {
                    id: format!("act_{i}"),
                    author: String::new(),
                    timestamp: cap[1].trim().to_string(),
                    action: resto.to_string(),
                });
            }
            continue;
        }

        if let Some(cap) = regex_atividade_dois_pontos().captures(linha) {
            atividades.push(Atividade {
                id: format!("act_{i}"),
                author: String::new(),
                timestamp: cap[1].trim().to_string(),
                action: cap[2].trim().to_string(),
            });
            continue;
        }

        atividades.push(Atividade {
            id: format!("act_{i}"),
            author: String::new(),
            timestamp: String::new(),
            action: linha.to_string(),
        });
    }
    atividades
}

fn analisar_anexos(markdown: &str) -> Vec<Anexo> {
    let mut itens = Vec::new();
    for linha_bruta in markdown
        .split('\n')
        .map(|l| l.strip_suffix('\r').unwrap_or(l))
    {
        let Some(cap) = regex_anexo().captures(linha_bruta.trim()) else {
            continue;
        };
        let path = cap
            .get(2)
            .or_else(|| cap.get(3))
            .map(|m| m.as_str().trim())
            .unwrap_or("");
        if path.is_empty() {
            continue;
        }
        let nome_bruto = cap.get(1).map(|m| m.as_str().trim()).unwrap_or("");
        let name = if !nome_bruto.is_empty() {
            nome_bruto.to_string()
        } else {
            path.rsplit('/')
                .next()
                .filter(|s| !s.is_empty())
                .unwrap_or(path)
                .to_string()
        };
        itens.push(Anexo {
            name,
            path: path.to_string(),
        });
    }
    itens
}

fn analisar_vinculos_tickets(markdown: &str) -> Vec<VinculoTicket> {
    let mut vinculos = Vec::new();
    for linha_bruta in markdown
        .split('\n')
        .map(|l| l.strip_suffix('\r').unwrap_or(l))
    {
        let linha_aparada = regex_marcador_lista().replace(linha_bruta.trim(), "");
        let linha = linha_aparada.trim();
        if linha.is_empty() {
            continue;
        }
        let minuscula = linha.to_lowercase();
        let Some((palavra, tipo)) = PALAVRAS_TIPO_VINCULO.iter().find(|(p, _)| {
            minuscula.starts_with(&format!("{p} ")) || minuscula.starts_with(&format!("{p}["))
        }) else {
            continue;
        };
        let restante: String = linha.chars().skip(palavra.chars().count()).collect();
        let Some(cap) = regex_wikilink_inicio().captures(restante.trim()) else {
            continue;
        };
        vinculos.push(VinculoTicket {
            tipo: *tipo,
            target: cap[1].trim().to_string(),
            target_path: None,
            target_key: None,
            target_title: None,
            target_status: None,
            target_completed: None,
        });
    }
    vinculos
}

fn analisar_links_notas(markdown: &str) -> Vec<VinculoNota> {
    let mut notas = Vec::new();
    for linha_bruta in markdown
        .split('\n')
        .map(|l| l.strip_suffix('\r').unwrap_or(l))
    {
        if let Some(cap) = regex_nota_vinculada().captures(linha_bruta.trim()) {
            notas.push(VinculoNota {
                link: cap[1].trim().to_string(),
                path: None,
            });
        }
    }
    notas
}

/// Analisa uma nota Markdown de ticket para `Ticket` (`parseTicket` de `ticket-parser.ts`).
pub fn analisar_ticket(conteudo: &str, caminho: &str, agora: &Agora) -> Ticket {
    let (fm_opt, corpo) = yaml::separar_frontmatter(conteudo);
    let mut frontmatter = Map::new();
    if let Some(fm_texto) = fm_opt {
        if let Ok(yaml_val) = yaml::parsear(&fm_texto) {
            if let Value::Object(mapa) = yaml::para_json(&yaml_val) {
                frontmatter = mapa;
            }
        }
    }

    let file_title = if caminho.is_empty() {
        "Ticket".to_string()
    } else {
        let ultimo = caminho.rsplit(['/', '\\']).next().unwrap_or("");
        ultimo.strip_suffix(".md").unwrap_or(ultimo).to_string()
    };

    let status = frontmatter
        .get("status")
        .and_then(Value::as_str)
        .unwrap_or("Backlog")
        .to_string();

    let mut labels = Vec::new();
    if let Some(Value::Array(arr)) = frontmatter.get("labels") {
        for item in arr {
            if let Some(s) = item.as_str() {
                labels.push(s.to_string());
            }
        }
    } else if let Some(Value::Array(arr)) = frontmatter.get("tags") {
        for item in arr {
            if let Some(s) = item.as_str() {
                labels.push(s.to_string());
            }
        }
    }

    let mut members = Vec::new();
    if let Some(Value::Array(arr)) = frontmatter.get("members") {
        for item in arr {
            if let Some(s) = item.as_str() {
                members.push(s.to_string());
            }
        }
    } else if let Some(Value::Array(arr)) = frontmatter.get("assignees") {
        for item in arr {
            if let Some(s) = item.as_str() {
                members.push(s.to_string());
            }
        }
    }

    let dates = if let Some(Value::Object(obj)) = frontmatter.get("dates") {
        Some(DatasTicket {
            start: obj.get("start").and_then(Value::as_str).map(String::from),
            due: obj.get("due").and_then(Value::as_str).map(String::from),
            completed: obj.get("completed").and_then(Value::as_bool),
        })
    } else if eh_truthy(frontmatter.get("due_date")) || eh_truthy(frontmatter.get("start_date")) {
        Some(DatasTicket {
            start: frontmatter
                .get("start_date")
                .and_then(Value::as_str)
                .map(String::from),
            due: frontmatter
                .get("due_date")
                .and_then(Value::as_str)
                .map(String::from),
            completed: Some(eh_truthy(frontmatter.get("completed"))),
        })
    } else {
        None
    };

    let mut custom_fields = Map::new();
    if let Some(Value::Object(cf_map)) = frontmatter.get("custom_fields") {
        for (k, v) in cf_map {
            custom_fields.insert(k.clone(), v.clone());
        }
    }
    for (k, v) in &frontmatter {
        if !eh_chave_embutida(k) {
            custom_fields.insert(k.clone(), v.clone());
        }
    }

    let secoes = dividir_secoes(&corpo);
    let mut desc_bruta = secoes
        .get("descrição")
        .or_else(|| secoes.get("description"))
        .map(String::as_str)
        .unwrap_or("");
    if desc_bruta.trim() == "_Sem descrição._" || desc_bruta.trim() == "_No description._" {
        desc_bruta = "";
    }

    let context_rules = secoes
        .get("contexto e regras")
        .or_else(|| secoes.get("context and rules"))
        .map(|texto| remover_legenda_contexto(texto))
        .unwrap_or_default();

    let checklists = analisar_checklists(
        secoes
            .get("checklist")
            .or_else(|| secoes.get("tarefas"))
            .map(String::as_str)
            .unwrap_or(""),
        agora,
    );
    let comments = analisar_comentarios(
        secoes
            .get("comentários")
            .or_else(|| secoes.get("comments"))
            .map(String::as_str)
            .unwrap_or(""),
        agora,
    );
    let activity = analisar_atividades(
        secoes
            .get("histórico")
            .or_else(|| secoes.get("activity"))
            .or_else(|| secoes.get("atividades"))
            .map(String::as_str)
            .unwrap_or(""),
    );
    let attachments = analisar_anexos(
        secoes
            .get("anexos")
            .or_else(|| secoes.get("attachments"))
            .map(String::as_str)
            .unwrap_or(""),
    );
    let links = analisar_vinculos_tickets(
        secoes
            .get("tickets relacionados")
            .or_else(|| secoes.get("linked tickets"))
            .map(String::as_str)
            .unwrap_or(""),
    );
    let notes = analisar_links_notas(
        secoes
            .get("notas vinculadas")
            .or_else(|| secoes.get("linked notes"))
            .map(String::as_str)
            .unwrap_or(""),
    );
    let kanbans = analisar_links_notas(
        secoes
            .get("kanbans vinculados")
            .or_else(|| secoes.get("linked kanbans"))
            .map(String::as_str)
            .unwrap_or(""),
    );
    let logs = analisar_links_notas(
        secoes
            .get("logs vinculados")
            .or_else(|| secoes.get("linked logs"))
            .map(String::as_str)
            .unwrap_or(""),
    );

    let key_cap = regex_chave_titulo_ticket().captures(&file_title);
    let key = if let Some(ref cap) = key_cap {
        Some(cap[1].to_string())
    } else {
        frontmatter
            .get("key")
            .and_then(Value::as_str)
            .map(String::from)
    };

    let display_title = frontmatter
        .get("title")
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(String::from)
        .or_else(|| {
            key_cap
                .as_ref()
                .and_then(|cap| cap.get(2))
                .map(|m| m.as_str().trim())
                .filter(|s| !s.is_empty())
                .map(String::from)
        })
        .unwrap_or_else(|| file_title.clone());

    let cover_color = frontmatter
        .get("cover")
        .and_then(Value::as_str)
        .map(String::from);
    let jira = analisar_link_jira(&frontmatter);
    let arquivado_bool = matches!(frontmatter.get("arquivado"), Some(Value::Bool(true)))
        || frontmatter
            .get("arquivado")
            .and_then(Value::as_str)
            .is_some_and(|s| s.eq_ignore_ascii_case("true"));
    let skills = analisar_skills_ticket(frontmatter.get("skills"));
    let agent_model = frontmatter
        .get("agent_model")
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(String::from);
    let agent_effort = frontmatter
        .get("agent_effort")
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(String::from);
    let assignee = frontmatter
        .get("assignee")
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(String::from);

    Ticket {
        file_title,
        file_path: caminho.to_string(),
        title: Some(display_title),
        key,
        status,
        cover_color,
        labels,
        dates,
        members,
        assignee,
        custom_fields,
        description: desc_bruta.trim().to_string(),
        context_rules,
        checklists,
        comments,
        activity,
        attachments,
        links,
        notes,
        kanbans,
        logs,
        skills,
        agent_model,
        agent_effort,
        jira,
        archived: if arquivado_bool { Some(true) } else { None },
        archived_from: texto_do_frontmatter(&frontmatter, "arquivado_coluna"),
        archived_at: texto_do_frontmatter(&frontmatter, "arquivado_em"),
        created_at: frontmatter
            .get("created_at")
            .and_then(Value::as_str)
            .map(String::from),
        updated_at: frontmatter
            .get("updated_at")
            .and_then(Value::as_str)
            .map(String::from),
    }
}

/// Texto aparado de uma chave do frontmatter (`None` se ausente ou vazio).
fn texto_do_frontmatter(frontmatter: &Map<String, Value>, chave: &str) -> Option<String> {
    frontmatter
        .get(chave)
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(String::from)
}

/// Serializa um `Ticket` de volta para nota Markdown no formato exato do plugin (`serializeTicket`).
pub fn serializar_ticket(ticket: &Ticket, agora: &Agora) -> String {
    let mut partes: Vec<String> = Vec::new();

    let mut fm = Map::new();
    fm.insert("status".to_string(), Value::String(ticket.status.clone()));

    if let Some(key) = ticket.key.as_deref().filter(|s| !s.is_empty()) {
        fm.insert("key".to_string(), Value::String(key.to_string()));
    }

    if let Some(title) = ticket.title.as_deref().filter(|s| !s.is_empty()) {
        if title != ticket.file_title {
            fm.insert("title".to_string(), Value::String(title.to_string()));
        }
    }

    if let Some(ref jira) = ticket.jira {
        fm.insert("jira_key".to_string(), Value::String(jira.key.clone()));
        if !jira.instance.is_empty() {
            fm.insert(
                "jira_instance".to_string(),
                Value::String(jira.instance.clone()),
            );
        }
        if !jira.url.is_empty() {
            fm.insert("jira_url".to_string(), Value::String(jira.url.clone()));
        }
        if let Some(ref s) = jira.status {
            if !s.is_empty() {
                fm.insert("jira_status".to_string(), Value::String(s.clone()));
            }
        }
        if let Some(ref t) = jira.tipo {
            if !t.is_empty() {
                fm.insert("jira_type".to_string(), Value::String(t.clone()));
            }
        }
        if let Some(ref sa) = jira.synced_at {
            if !sa.is_empty() {
                fm.insert("jira_synced_at".to_string(), Value::String(sa.clone()));
            }
        }
    }

    if matches!(ticket.archived, Some(true)) {
        fm.insert("arquivado".to_string(), Value::Bool(true));
        if let Some(coluna) = ticket.archived_from.as_deref().filter(|s| !s.is_empty()) {
            fm.insert(
                "arquivado_coluna".to_string(),
                Value::String(coluna.to_string()),
            );
        }
        if let Some(quando) = ticket.archived_at.as_deref().filter(|s| !s.is_empty()) {
            fm.insert(
                "arquivado_em".to_string(),
                Value::String(quando.to_string()),
            );
        }
    }

    if let Some(cover) = ticket.cover_color.as_deref().filter(|s| !s.is_empty()) {
        fm.insert("cover".to_string(), Value::String(cover.to_string()));
    }

    if let Some(modelo) = ticket.agent_model.as_deref().filter(|s| !s.is_empty()) {
        fm.insert("agent_model".to_string(), Value::String(modelo.to_string()));
    }

    if let Some(esforco) = ticket.agent_effort.as_deref().filter(|s| !s.is_empty()) {
        fm.insert(
            "agent_effort".to_string(),
            Value::String(esforco.to_string()),
        );
    }

    if !ticket.labels.is_empty() {
        fm.insert(
            "labels".to_string(),
            Value::Array(ticket.labels.iter().cloned().map(Value::String).collect()),
        );
    }

    if let Some(ref dates) = ticket.dates {
        let mut clean_dates = Map::new();
        if let Some(ref start) = dates.start {
            if !start.is_empty() {
                clean_dates.insert("start".to_string(), Value::String(start.clone()));
            }
        }
        if let Some(ref due) = dates.due {
            if !due.is_empty() {
                clean_dates.insert("due".to_string(), Value::String(due.clone()));
            }
        }
        if let Some(completed) = dates.completed {
            clean_dates.insert("completed".to_string(), Value::Bool(completed));
        }
        if !clean_dates.is_empty() {
            fm.insert("dates".to_string(), Value::Object(clean_dates));
        }
    }

    if !ticket.members.is_empty() {
        fm.insert(
            "members".to_string(),
            Value::Array(ticket.members.iter().cloned().map(Value::String).collect()),
        );
    }

    if let Some(assignee) = ticket.assignee.as_deref().filter(|s| !s.is_empty()) {
        fm.insert("assignee".to_string(), Value::String(assignee.to_string()));
    }

    if !ticket.skills.is_empty() {
        let lista_skills = ticket
            .skills
            .iter()
            .map(|s| {
                let mut m = Map::new();
                let h = match s.harness {
                    HarnessSkill::Claude => "claude",
                    HarnessSkill::Antigravity => "antigravity",
                };
                m.insert("harness".to_string(), Value::String(h.to_string()));
                m.insert("name".to_string(), Value::String(s.name.clone()));
                Value::Object(m)
            })
            .collect();
        fm.insert("skills".to_string(), Value::Array(lista_skills));
    }

    for (k, v) in &ticket.custom_fields {
        if !v.is_null() && *v != Value::String(String::new()) {
            fm.insert(k.clone(), v.clone());
        }
    }

    let created_at = ticket
        .created_at
        .as_deref()
        .filter(|s| !s.is_empty())
        .unwrap_or(&agora.iso);
    fm.insert(
        "created_at".to_string(),
        Value::String(created_at.to_string()),
    );
    fm.insert("updated_at".to_string(), Value::String(agora.iso.clone()));

    let fm_yaml = yaml::emitir(&yaml::de_json(&Value::Object(fm)));
    partes.push(format!("---\n{fm_yaml}\n---"));

    partes.push("\n## Descrição\n".to_string());
    let desc = ticket.description.trim();
    partes.push(if desc.is_empty() {
        "_Sem descrição._".to_string()
    } else {
        desc.to_string()
    });

    let contexto = ticket.context_rules.trim();
    if !contexto.is_empty() {
        partes.push("\n## Contexto e Regras\n".to_string());
        partes.push(format!("> {LEGENDA_CONTEXTO_REGRAS}\n"));
        partes.push(contexto.replace("\r\n", "\n"));
    }

    if !ticket.checklists.is_empty() {
        partes.push("\n## Checklist\n".to_string());
        for item in &ticket.checklists {
            let marca = if item.completed { "x" } else { " " };
            partes.push(format!("- [{marca}] {}", item.text));
        }
    }

    if !ticket.attachments.is_empty() {
        partes.push("\n## Anexos\n".to_string());
        for a in &ticket.attachments {
            partes.push(format!("- [{}](<{}>)", a.name, a.path));
        }
    }

    if !ticket.links.is_empty() {
        partes.push("\n## Tickets relacionados\n".to_string());
        for l in &ticket.links {
            partes.push(format!(
                "- {} [[{}]]",
                rotulo_tipo_vinculo_pt(l.tipo),
                l.target
            ));
        }
    }

    if !ticket.notes.is_empty() {
        partes.push("\n## Notas vinculadas\n".to_string());
        for n in &ticket.notes {
            partes.push(format!("- [[{}]]", n.link));
        }
    }

    if !ticket.kanbans.is_empty() {
        partes.push("\n## Kanbans vinculados\n".to_string());
        for k in &ticket.kanbans {
            partes.push(format!("- [[{}]]", k.link));
        }
    }

    if !ticket.logs.is_empty() {
        partes.push("\n## Logs vinculados\n".to_string());
        partes.push(format!("> {INSTRUCAO_LOGS_IA}\n"));
        for l in &ticket.logs {
            partes.push(format!("- [[{}]]", l.link));
        }
    }

    if !ticket.skills.is_empty() {
        partes.push("\n## Skills ativadas\n".to_string());
        partes.push(format!("> {INSTRUCAO_SKILLS_IA}\n"));
        for s in &ticket.skills {
            partes.push(format!("- {}: {}", rotulo_do_harness(s.harness), s.name));
        }
    }

    if !ticket.comments.is_empty() {
        partes.push("\n## Comentários\n".to_string());
        for c in &ticket.comments {
            partes.push(format!("> **{}** ({}):", c.author, c.timestamp));
            for linha in c
                .content
                .split('\n')
                .map(|l| l.strip_suffix('\r').unwrap_or(l))
            {
                partes.push(format!("> {linha}"));
            }
            partes.push(String::new());
        }
    }

    if !ticket.activity.is_empty() {
        partes.push("\n## Histórico\n".to_string());
        for a in &ticket.activity {
            if !a.timestamp.is_empty() && !a.author.is_empty() {
                partes.push(format!("- {} - {}: {}", a.timestamp, a.author, a.action));
            } else if !a.timestamp.is_empty() {
                partes.push(format!("- {}: {}", a.timestamp, a.action));
            } else {
                partes.push(format!("- {}", a.action));
            }
        }
    }

    format!("{}\n", partes.join("\n"))
}

/// Adiciona um comentário ao ticket e insere a atividade correspondente no início do histórico.
pub fn adicionar_comentario(ticket: &mut Ticket, autor: &str, conteudo: &str, agora: &Agora) {
    let autor_limpo = {
        let a = autor.trim();
        if a.is_empty() {
            "Usuário".to_string()
        } else {
            a.to_string()
        }
    };

    let novo_comentario = Comentario {
        id: format!("cmt_{}", agora.ms),
        author: autor_limpo.clone(),
        timestamp: agora.pt_br.clone(),
        content: conteudo.trim().to_string(),
    };
    ticket.comments.push(novo_comentario);

    let trecho: String = conteudo.chars().take(40).collect();
    let reticencias = if conteudo.chars().count() > 40 {
        "..."
    } else {
        ""
    };
    ticket.activity.insert(
        0,
        Atividade {
            id: format!("act_{}", agora.ms),
            author: autor_limpo,
            timestamp: agora.pt_br.clone(),
            action: format!("comentou: \"{trecho}{reticencias}\""),
        },
    );
}

/// Registra uma entrada de atividade no início do histórico do ticket (`logTicketActivity`).
pub fn registrar_atividade(ticket: &mut Ticket, autor: &str, acao: &str, agora: &Agora) {
    let autor_limpo = {
        let a = autor.trim();
        if a.is_empty() {
            "Usuário".to_string()
        } else {
            a.to_string()
        }
    };
    ticket.activity.insert(
        0,
        Atividade {
            id: format!("act_{}", agora.ms),
            author: autor_limpo,
            timestamp: agora.pt_br.clone(),
            action: acao.to_string(),
        },
    );
}
