//! Descoberta de skills no disco, validação e instruções por ticket para Claude e Antigravity.

use std::collections::{HashMap, HashSet};
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::OnceLock;

use ai_ecosystem_core::integracao::pasta_pessoal;
use ai_ecosystem_core::yaml;
use regex::Regex;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use unicode_normalization::UnicodeNormalization;

use crate::servico::{ErroKanban, ResultadoKanban};
pub use crate::ticket::{harness_valido, rotulo_do_harness, INSTRUCAO_SKILLS_IA};
pub use crate::tipos::{HarnessSkill, SkillTicket, HARNESSES_SKILL};

/// Origem onde uma skill foi encontrada no disco (`SkillOrigin`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum OrigemSkill {
    User,
    Plugin,
    Project,
    Builtin,
}

/// Metadados extraídos de um arquivo `SKILL.md` (`SkillMeta`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MetadadosSkill {
    pub name: String,
    pub description: String,
}

/// Skill descoberta em uma das pastas monitoradas para um harness (`DiscoveredSkill`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SkillDescoberta {
    pub harness: HarnessSkill,
    pub name: String,
    pub description: String,
    pub origin: OrigemSkill,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub plugin: Option<String>,
    pub path: String,
}

/// Estado de uma skill ativada no ticket em relação ao disco (`TicketSkillStatus`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TicketSkillStatus {
    pub harness: HarnessSkill,
    pub name: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub found: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub path: Option<String>,
}

/// Resultado de `aplicar_mudancas_de_skills` (`SkillChange`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MudancaSkills {
    pub skills: Vec<SkillTicket>,
    pub activated: Vec<SkillTicket>,
    pub deactivated: Vec<SkillTicket>,
}

/// Fonte de skills instaladas na máquina e no cofre (`SkillSource`).
#[derive(Debug, Clone)]
pub enum FonteDeSkills {
    /// Descobre no disco a partir de `home` e `raiz_cofre`.
    Disco {
        home: PathBuf,
        raiz_cofre: Option<PathBuf>,
    },
    /// Lista fixa para testes sem depender do sistema de arquivos real.
    Fixa {
        skills: Vec<SkillDescoberta>,
        suportada: bool,
    },
}

impl FonteDeSkills {
    /// Cria uma fonte apontando para a pasta pessoal do usuário (`pasta_pessoal()`) e raiz do cofre opcional.
    pub fn do_sistema(raiz_cofre: Option<PathBuf>) -> Self {
        Self::Disco {
            home: pasta_pessoal(),
            raiz_cofre,
        }
    }

    /// Cria uma fonte de disco com pasta pessoal explícita (útil para testes).
    pub fn com_raizes(home: PathBuf, raiz_cofre: Option<PathBuf>) -> Self {
        Self::Disco { home, raiz_cofre }
    }

    /// Cria uma fonte fixa em memória (útil para testes unitários do serviço).
    pub fn fixa(skills: Vec<SkillDescoberta>, suportada: bool) -> Self {
        Self::Fixa { skills, suportada }
    }

    /// Informa se a descoberta no disco está disponível.
    pub fn suportada(&self) -> bool {
        match self {
            Self::Disco { home, .. } => !home.as_os_str().is_empty(),
            Self::Fixa { suportada, .. } => *suportada,
        }
    }

    /// Lista todas as skills conhecidas, sem repetir por `(harness, nome)`, ordenadas por nome.
    pub fn listar(&self) -> Vec<SkillDescoberta> {
        match self {
            Self::Disco { home, raiz_cofre } => {
                if home.as_os_str().is_empty() {
                    return Vec::new();
                }
                descobrir_skills(home, raiz_cofre.as_deref())
            }
            Self::Fixa { skills, suportada } => {
                if *suportada {
                    skills.clone()
                } else {
                    Vec::new()
                }
            }
        }
    }
}

fn dobrar_texto(texto: &str) -> String {
    texto
        .nfd()
        .filter(|c| !('\u{0300}'..='\u{036f}').contains(c))
        .collect::<String>()
        .to_lowercase()
}

fn comparar_nomes_base(a: &str, b: &str) -> std::cmp::Ordering {
    dobrar_texto(a)
        .cmp(&dobrar_texto(b))
        .then_with(|| a.to_lowercase().cmp(&b.to_lowercase()))
        .then_with(|| a.cmp(b))
}

fn mesmo_nome(a: &str, b: &str) -> bool {
    a.trim().to_lowercase() == b.trim().to_lowercase()
}

fn validar_harness_texto(valor: &str) -> ResultadoKanban<HarnessSkill> {
    let limpo = valor.trim();
    let norm = limpo.to_lowercase();
    harness_valido(&norm).ok_or_else(|| {
        ErroKanban::Mensagem(format!(
            "Harness inválido: \"{limpo}\". Use \"claude\" ou \"antigravity\"."
        ))
    })
}

fn regex_frontmatter_skill() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    RE.get_or_init(|| {
        Regex::new(r"^(?s)---[ \t]*\r?\n(.*?)\r?\n---[ \t]*(?:\r?\n|$)")
            .expect("regex frontmatter skill válida")
    })
}

fn regex_campo_leniente() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    RE.get_or_init(|| Regex::new(r"^([A-Za-z_][\w-]*):[ \t]*(.*)$").expect("regex campo leniente"))
}

fn regex_versao_ou_hash() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    RE.get_or_init(|| {
        Regex::new(r"(?i)^(?:v?\d[\w.+-]*|[0-9a-f]{8,})$").expect("regex versão ou hash")
    })
}

fn uma_linha(valor: Option<&Value>) -> String {
    match valor {
        Some(Value::String(s)) => s.split_whitespace().collect::<Vec<_>>().join(" "),
        Some(Value::Number(n)) => n.to_string(),
        Some(Value::Bool(b)) => b.to_string(),
        _ => String::new(),
    }
}

fn campos_lenientes(bloco: &str) -> HashMap<String, String> {
    let mut campos: HashMap<String, String> = HashMap::new();
    let mut atual: Option<String> = None;

    for linha in bloco.split('\n').map(|l| l.strip_suffix('\r').unwrap_or(l)) {
        if let Some(cap) = regex_campo_leniente().captures(linha) {
            let chave = cap[1].to_lowercase();
            campos.insert(chave.clone(), cap[2].to_string());
            atual = Some(chave);
        } else if let Some(ref chave) = atual {
            let tem_indent = linha.chars().next().is_some_and(|c| c == ' ' || c == '\t')
                && !linha.trim().is_empty();
            if tem_indent {
                let entry = campos.entry(chave.clone()).or_default();
                entry.push(' ');
                entry.push_str(linha.trim());
            } else if !linha.trim().is_empty() {
                atual = None;
            }
        } else if !linha.trim().is_empty() {
            atual = None;
        }
    }

    for valor in campos.values_mut() {
        let aparado = valor.trim();
        let desaspado =
            if (aparado.starts_with('"') && aparado.ends_with('"') && aparado.len() >= 2)
                || (aparado.starts_with('\'') && aparado.ends_with('\'') && aparado.len() >= 2)
            {
                &aparado[1..aparado.len() - 1]
            } else if aparado == ">" || aparado == "|" {
                ""
            } else {
                aparado
            };
        *valor = desaspado.to_string();
    }

    campos
}

fn primeira_linha_corpo(corpo: &str) -> String {
    for bruta in corpo.split('\n').map(|l| l.strip_suffix('\r').unwrap_or(l)) {
        let linha = bruta.trim();
        if linha.is_empty() || linha.starts_with('#') || linha.starts_with("---") {
            continue;
        }
        return linha
            .split_whitespace()
            .collect::<Vec<_>>()
            .join(" ")
            .chars()
            .take(240)
            .collect();
    }
    String::new()
}

/// Extrai `name` e `description` de um `SKILL.md` (com fallback para YAML leniente e corpo, como `parseSkillMarkdown`).
pub fn analisar_skill_markdown(conteudo: &str, nome_padrao: &str) -> MetadadosSkill {
    let texto = conteudo.strip_prefix('\u{feff}').unwrap_or(conteudo);
    let Some(cap) = regex_frontmatter_skill().captures(texto) else {
        return MetadadosSkill {
            name: nome_padrao.to_string(),
            description: primeira_linha_corpo(texto),
        };
    };

    let bloco = &cap[1];
    let resto_idx = cap.get(0).map(|m| m.end()).unwrap_or(0);
    let resto = &texto[resto_idx..];

    let mut nome = String::new();
    let mut descricao = String::new();

    if let Ok(yaml_val) = yaml::parsear(bloco) {
        if let Value::Object(mapa) = yaml::para_json(&yaml_val) {
            nome = uma_linha(mapa.get("name"));
            descricao = uma_linha(mapa.get("description"));
        }
    } else {
        let campos = campos_lenientes(bloco);
        nome = campos
            .get("name")
            .map(|s| s.split_whitespace().collect::<Vec<_>>().join(" "))
            .unwrap_or_default();
        descricao = campos
            .get("description")
            .map(|s| s.split_whitespace().collect::<Vec<_>>().join(" "))
            .unwrap_or_default();
    }

    MetadadosSkill {
        name: if nome.is_empty() {
            nome_padrao.to_string()
        } else {
            nome
        },
        description: if descricao.is_empty() {
            primeira_linha_corpo(resto)
        } else {
            descricao
        },
    }
}

fn caminho_em_barras(p: &Path) -> String {
    p.to_string_lossy()
        .replace('\\', "/")
        .trim_end_matches('/')
        .to_string()
}

#[derive(Debug, Clone)]
struct EntradaPasta {
    nome: String,
    caminho: PathBuf,
    eh_dir: bool,
}

fn ler_diretorio(dir: &Path) -> Vec<EntradaPasta> {
    let Ok(rd) = fs::read_dir(dir) else {
        return Vec::new();
    };
    let mut entradas = Vec::new();
    for item in rd.flatten() {
        let caminho = item.path();
        let Ok(ft) = item.file_type() else {
            continue;
        };
        let eh_dir = ft.is_dir() || (ft.is_symlink() && caminho.is_dir());
        entradas.push(EntradaPasta {
            nome: item.file_name().to_string_lossy().into_owned(),
            caminho,
            eh_dir,
        });
    }
    entradas
}

struct SkillBruta {
    pasta: PathBuf,
    arquivo: PathBuf,
}

fn coletar_pastas_skill(raiz: &Path, profundidade: usize) -> Vec<SkillBruta> {
    let mut achadas = Vec::new();
    let mut entradas = ler_diretorio(raiz);
    entradas.sort_by(|a, b| comparar_nomes_base(&a.nome, &b.nome));

    for entrada in entradas {
        if !entrada.eh_dir {
            continue;
        }
        let internas = ler_diretorio(&entrada.caminho);
        if let Some(arquivo_skill) = internas
            .into_iter()
            .find(|e| !e.eh_dir && e.nome.eq_ignore_ascii_case("skill.md"))
        {
            achadas.push(SkillBruta {
                pasta: entrada.caminho,
                arquivo: arquivo_skill.caminho,
            });
        } else if profundidade > 1 {
            achadas.extend(coletar_pastas_skill(&entrada.caminho, profundidade - 1));
        }
    }

    achadas
}

fn ler_skills_da_pasta(
    raiz: &Path,
    profundidade: usize,
    harness: HarnessSkill,
    origin: OrigemSkill,
    plugin: Option<&str>,
) -> Vec<SkillDescoberta> {
    let mut saida = Vec::new();
    for bruta in coletar_pastas_skill(raiz, profundidade) {
        let Ok(conteudo) = fs::read_to_string(&bruta.arquivo) else {
            continue;
        };
        let nome_pasta = bruta
            .pasta
            .file_name()
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_default();
        let meta = analisar_skill_markdown(&conteudo, &nome_pasta);
        let nome = match (harness, plugin) {
            (HarnessSkill::Claude, Some(p)) if !p.is_empty() => format!("{p}:{}", meta.name),
            _ => meta.name,
        };
        saida.push(SkillDescoberta {
            harness,
            name: nome,
            description: meta.description,
            origin,
            plugin: plugin.map(ToString::to_string),
            path: caminho_em_barras(&bruta.arquivo),
        });
    }
    saida
}

fn nome_plugin_de_skills_dir(dir: &Path) -> String {
    let norm = caminho_em_barras(dir);
    let mut partes: Vec<&str> = norm.split('/').filter(|p| !p.is_empty()).collect();
    partes.pop(); // "skills"
    let mut nome = partes.pop().unwrap_or("");
    if regex_versao_ou_hash().is_match(nome) {
        if let Some(pai) = partes.pop() {
            nome = pai;
        }
    }
    nome.to_string()
}

fn achar_pastas_skills(raiz: &Path, profundidade: usize) -> Vec<PathBuf> {
    let mut dirs = Vec::new();
    let mut entradas = ler_diretorio(raiz);
    entradas.sort_by(|a, b| comparar_nomes_base(&b.nome, &a.nome));

    for entrada in entradas {
        if !entrada.eh_dir || entrada.nome.starts_with('.') || entrada.nome == "node_modules" {
            continue;
        }
        if entrada.nome == "skills" {
            dirs.push(entrada.caminho);
        } else if profundidade > 1 {
            dirs.extend(achar_pastas_skills(&entrada.caminho, profundidade - 1));
        }
    }

    dirs
}

fn plugins_claude_instalados(home: &Path) -> Option<Vec<(String, PathBuf)>> {
    let caminho = home
        .join(".claude")
        .join("plugins")
        .join("installed_plugins.json");
    let bruto = fs::read_to_string(caminho).ok()?;
    let limpo = bruto.strip_prefix('\u{feff}').unwrap_or(&bruto);
    let json: Value = serde_json::from_str(limpo).ok()?;
    let obj = json.as_object()?;
    let mut resultado = Vec::new();

    if let Some(plugins) = obj.get("plugins").and_then(Value::as_object) {
        for (chave, instalacoes) in plugins {
            let plugin = chave.split('@').next().unwrap_or("").to_string();
            if let Some(lista) = instalacoes.as_array() {
                for item in lista {
                    if let Some(install_path) = item.get("installPath").and_then(Value::as_str) {
                        if !install_path.is_empty() {
                            resultado.push((plugin.clone(), PathBuf::from(install_path)));
                        }
                    }
                }
            }
        }
    }

    Some(resultado)
}

fn descobrir_claude(home: &Path, raiz_cofre: Option<&Path>) -> Vec<SkillDescoberta> {
    let mut saida = Vec::new();

    if let Some(cofre) = raiz_cofre {
        saida.extend(ler_skills_da_pasta(
            &cofre.join(".claude").join("skills"),
            1,
            HarnessSkill::Claude,
            OrigemSkill::Project,
            None,
        ));
    }

    saida.extend(ler_skills_da_pasta(
        &home.join(".claude").join("skills"),
        1,
        HarnessSkill::Claude,
        OrigemSkill::User,
        None,
    ));

    saida.extend(ler_skills_da_pasta(
        &home.join(".claude").join("skills").join("synced"),
        2,
        HarnessSkill::Claude,
        OrigemSkill::Plugin,
        Some("anthropic-skills"),
    ));

    if let Some(instalados) = plugins_claude_instalados(home) {
        for (plugin, install_path) in instalados {
            saida.extend(ler_skills_da_pasta(
                &install_path.join("skills"),
                1,
                HarnessSkill::Claude,
                OrigemSkill::Plugin,
                Some(&plugin),
            ));
        }
    } else {
        for dir in achar_pastas_skills(&home.join(".claude").join("plugins").join("cache"), 6) {
            let plugin = nome_plugin_de_skills_dir(&dir);
            saida.extend(ler_skills_da_pasta(
                &dir,
                1,
                HarnessSkill::Claude,
                OrigemSkill::Plugin,
                Some(&plugin),
            ));
        }
    }

    for dir in achar_pastas_skills(&home.join(".claude").join("plugins").join("synced"), 4) {
        let plugin = nome_plugin_de_skills_dir(&dir);
        saida.extend(ler_skills_da_pasta(
            &dir,
            1,
            HarnessSkill::Claude,
            OrigemSkill::Plugin,
            Some(&plugin),
        ));
    }

    saida
}

fn descobrir_antigravity(home: &Path, raiz_cofre: Option<&Path>) -> Vec<SkillDescoberta> {
    let mut saida = Vec::new();

    if let Some(cofre) = raiz_cofre {
        for pasta in [".agents", ".agent", "_agents", "_agent"] {
            saida.extend(ler_skills_da_pasta(
                &cofre.join(pasta).join("skills"),
                1,
                HarnessSkill::Antigravity,
                OrigemSkill::Project,
                None,
            ));
        }
    }

    for rel in [
        [".gemini", "config", "skills"].as_slice(),
        [".gemini", "antigravity", "skills"].as_slice(),
        [".gemini", "skills"].as_slice(),
        [".agents", "skills"].as_slice(),
    ] {
        let pasta = rel.iter().fold(home.to_path_buf(), |acc, s| acc.join(s));
        saida.extend(ler_skills_da_pasta(
            &pasta,
            1,
            HarnessSkill::Antigravity,
            OrigemSkill::User,
            None,
        ));
    }

    let raiz_plugins = home.join(".gemini").join("config").join("plugins");
    let mut plugins = ler_diretorio(&raiz_plugins);
    plugins.sort_by(|a, b| comparar_nomes_base(&a.nome, &b.nome));
    for entrada in plugins {
        if !entrada.eh_dir {
            continue;
        }
        saida.extend(ler_skills_da_pasta(
            &entrada.caminho.join("skills"),
            1,
            HarnessSkill::Antigravity,
            OrigemSkill::Plugin,
            Some(&entrada.nome),
        ));
    }

    for app in ["antigravity", "antigravity-cli", "antigravity-ide"] {
        saida.extend(ler_skills_da_pasta(
            &home
                .join(".gemini")
                .join(app)
                .join("builtin")
                .join("skills"),
            1,
            HarnessSkill::Antigravity,
            OrigemSkill::Builtin,
            None,
        ));
    }

    saida
}

/// Remove duplicatas mantendo a primeira ocorrência (project > user > plugin > builtin) (`dedupeSkills`).
pub fn dedup_skills(skills: Vec<SkillDescoberta>) -> Vec<SkillDescoberta> {
    let mut vistas: HashSet<(HarnessSkill, String)> = HashSet::new();
    let mut saida = Vec::new();
    for s in skills {
        if vistas.insert((s.harness, s.name.to_lowercase())) {
            saida.push(s);
        }
    }
    saida
}

/// Descobre todas as skills instaladas para Claude e Antigravity sem duplicatas, ordenadas por nome (`discoverSkills`).
pub fn descobrir_skills(home: &Path, raiz_cofre: Option<&Path>) -> Vec<SkillDescoberta> {
    let mut todas = descobrir_claude(home, raiz_cofre);
    todas.extend(descobrir_antigravity(home, raiz_cofre));
    let mut unicas = dedup_skills(todas);
    unicas.sort_by(|a, b| comparar_nomes_base(&a.name, &b.name));
    unicas
}

/// Resolve cada skill ativada do ticket em relação às skills instaladas no disco (`resolveTicketSkills`).
pub fn resolver_skills_do_ticket(
    skills_ticket: &[SkillTicket],
    fonte: Option<&FonteDeSkills>,
) -> Vec<TicketSkillStatus> {
    if skills_ticket.is_empty() {
        return Vec::new();
    }

    let descobertas = match fonte {
        Some(f) if f.suportada() => Some(f.listar()),
        _ => None,
    };

    skills_ticket
        .iter()
        .map(|s| match &descobertas {
            None => TicketSkillStatus {
                harness: s.harness,
                name: s.name.clone(),
                found: None,
                path: None,
            },
            Some(lista) => {
                let hit = lista.iter().find(|d| {
                    d.harness == s.harness && d.name.to_lowercase() == s.name.to_lowercase()
                });
                TicketSkillStatus {
                    harness: s.harness,
                    name: s.name.clone(),
                    found: Some(hit.is_some()),
                    path: hit.map(|h| h.path.clone()),
                }
            }
        })
        .collect()
}

/// Valida o harness e as skills a ativar contra `fonte`, aplicando ativações e desativações sem duplicatas
/// (`setTicketSkills` / `applySkillChanges`).
pub fn aplicar_mudancas_de_skills(
    atuais: &[SkillTicket],
    harness: &str,
    ativar: &[&str],
    desativar: &[&str],
    fonte: Option<&FonteDeSkills>,
) -> ResultadoKanban<MudancaSkills> {
    let h = validar_harness_texto(harness)?;

    let conhecidas: Vec<SkillDescoberta> = match fonte {
        Some(f) => f.listar().into_iter().filter(|s| s.harness == h).collect(),
        None => Vec::new(),
    };

    let mut ativar_canonicas = Vec::new();
    for raw in ativar {
        let procurada = raw.trim();
        if procurada.is_empty() {
            continue;
        }
        if conhecidas.is_empty() {
            ativar_canonicas.push(procurada.to_string());
            continue;
        }
        if let Some(hit) = conhecidas
            .iter()
            .find(|s| s.name.to_lowercase() == procurada.to_lowercase())
        {
            ativar_canonicas.push(hit.name.clone());
        } else {
            let amostra = conhecidas
                .iter()
                .take(12)
                .map(|s| s.name.as_str())
                .collect::<Vec<_>>()
                .join(", ");
            return Err(ErroKanban::Mensagem(format!(
                "A skill \"{procurada}\" não existe para {} neste computador. Skills disponíveis (amostra): {amostra}.",
                rotulo_do_harness(h)
            )));
        }
    }

    let mut skills = atuais.to_vec();
    let mut activated = Vec::new();
    let mut deactivated = Vec::new();

    for raw in desativar {
        let nome = raw.trim();
        if let Some(pos) = skills
            .iter()
            .position(|s| s.harness == h && mesmo_nome(&s.name, nome))
        {
            let removida = skills.remove(pos);
            deactivated.push(removida);
        }
    }

    for nome in ativar_canonicas {
        let ja_ativa = skills
            .iter()
            .any(|s| s.harness == h && mesmo_nome(&s.name, &nome));
        if ja_ativa {
            continue;
        }
        let nova = SkillTicket {
            harness: h,
            name: nome,
        };
        skills.push(nova.clone());
        activated.push(nova);
    }

    Ok(MudancaSkills {
        skills,
        activated,
        deactivated,
    })
}

/// Monta a instrução obrigatória enviada à IA quando o ticket possui skills ativadas (`skillsInstruction`).
pub fn instrucao_de_skills(skills: &[TicketSkillStatus]) -> Option<String> {
    if skills.is_empty() {
        return None;
    }

    let descrever = |s: &TicketSkillStatus| -> String {
        if s.found == Some(false) {
            return format!("{} (NÃO ENCONTRADA no disco: avise o usuário)", s.name);
        }
        match (&s.path, s.harness) {
            (Some(p), HarnessSkill::Antigravity) if !p.is_empty() => format!("{} ({p})", s.name),
            _ => s.name.clone(),
        }
    };

    let claude: Vec<String> = skills
        .iter()
        .filter(|s| s.harness == HarnessSkill::Claude)
        .map(descrever)
        .collect();
    let antigravity: Vec<String> = skills
        .iter()
        .filter(|s| s.harness == HarnessSkill::Antigravity)
        .map(descrever)
        .collect();

    let mut partes = vec![format!(
        "OBRIGATÓRIO: o usuário ativou {} skill(s) para este ticket (campo \"skills\"). Antes de executar a demanda, carregue cada skill do seu harness e siga as instruções dela ao executar o ticket.",
        skills.len()
    )];

    if !claude.is_empty() {
        partes.push(format!(
            "Claude: invoque pela Skill tool, com este nome exato: {}.",
            claude.join("; ")
        ));
    }
    if !antigravity.is_empty() {
        partes.push(format!(
            "Antigravity: carregue a skill pelo nome (leia o SKILL.md indicado): {}.",
            antigravity.join("; ")
        ));
    }
    partes.push(
        "Se você é o Claude, as skills do Antigravity não se aplicam a você, e vice-versa."
            .to_string(),
    );

    Some(partes.join(" "))
}
