//! Comandos da tela Kanban: quadros, tickets, movimento de cards, anexos, vínculos e edição.
//!
//! Leitura funciona em qualquer rota; gravação só quando o módulo Kanban está na rota
//! Serviço (o app é o dono dos arquivos).

use std::collections::{BTreeMap, HashSet};
use std::fs::{self, File};
use std::io::Read;
use std::path::{Path, PathBuf};
use std::sync::{Arc, PoisonError};
use std::time::UNIX_EPOCH;

use ai_ecosystem_core::rotas::Destino;
use ai_ecosystem_index::parser::analisar_nota;
use ai_ecosystem_kanban::chaves::rotulo_do_quadro;
use ai_ecosystem_kanban::colunas::ColunaNova;
use ai_ecosystem_kanban::dados_plugin::DadosPlugin;
use ai_ecosystem_kanban::edicoes::CamposTicket;
use ai_ecosystem_kanban::jira::{
    analisar_referencias_jira, carregar_instancias_jira, carregar_prefixos_jira,
    resolver_referencia_jira, ErroResolucaoJira, InstanciaJira, MapaPrefixos, MotivoEscolhaJira,
    OrigemResolucaoJira, ResolucaoReferenciaJira,
};
use ai_ecosystem_kanban::modulo::ModuloKanban;
use ai_ecosystem_kanban::operacoes::{AcaoChecklist, AlvoChecklist};
use ai_ecosystem_kanban::quadro::montar_link_de_coluna;
use ai_ecosystem_kanban::servico::{
    dobrar_texto, eh_conteudo_de_quadro, AlteracoesTicket, OpcoesNovoTicket, ResultadoBuscaTicket,
    ResumoQuadro, ServicoKanban, TicketCriado,
};
use ai_ecosystem_kanban::skills::SkillDescoberta;
use ai_ecosystem_kanban::ticket::Agora;
use ai_ecosystem_kanban::tipos::{
    CampoPersonalizado, Card, Quadro, SkillsFavoritas, Ticket, TipoVinculo, PASTA_ANEXOS,
};
use ai_ecosystem_logs::atividade::{
    agora_ms as atividade_agora_ms, avaliar_log, AtividadeLog, LimitesAtividade,
};
use ai_ecosystem_notas::caminho::resolver_no_cofre;
use serde::Serialize;
use serde_json::Value;
use tauri::State;

use super::notas::{em_segundo_plano, pasta_do_cofre};
use super::{texto, EstadoApp};

/// Erro devolvido quando o módulo Kanban não está aberto.
const ERRO_MODULO_FECHADO: &str = "O módulo Kanban não está aberto. Destrave o app.";

/// Limite máximo de bytes por anexo lido ou enviado pela interface (50 MB).
const LIMITE_ANEXO_BYTES: usize = 50 * 1024 * 1024;

/// Quantidade máxima de bytes lidos no cabeçalho para detectar quadros ou extrair trecho.
const BYTES_CABECALHO_QUADRO: usize = 4096;
const BYTES_LEITURA_TRECHO: usize = 8192;

/// Módulo Kanban aberto no momento.
fn modulo(estado: &EstadoApp) -> Result<Arc<ModuloKanban>, String> {
    estado
        .alca_kanban
        .obter()
        .ok_or_else(|| ERRO_MODULO_FECHADO.to_string())
}

/// O app é o único escritor dos quadros.
fn verificar_rota(rota: Destino) -> Result<(), String> {
    let _ = rota;
    Ok(())
}

/// Recusa a gravação quando o módulo não está na rota Serviço.
fn exigir_servico(m: &ModuloKanban) -> Result<(), String> {
    verificar_rota(m.rota_atual())
}

/// Nome da rota como a interface o recebe.
fn nome_rota(destino: Destino) -> &'static str {
    match destino {
        Destino::Plugin => "plugin",
        Destino::Sombra => "sombra",
        Destino::Servico => "servico",
    }
}

/// Serviço do módulo, para leitura (qualquer rota).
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

/// Serviço do módulo, para gravação (só na rota Serviço).
fn servico_gravacao(estado: &EstadoApp) -> Result<Arc<ServicoKanban>, String> {
    let m = modulo(estado)?;
    exigir_servico(&m)?;
    Ok(m.servico_para_interface().0)
}

/// Lê no máximo `limite` bytes de um arquivo como UTF-8 com substituição de bytes inválidos.
fn ler_inicio_arquivo(caminho: &Path, limite: usize) -> Result<String, String> {
    let mut arquivo = File::open(caminho).map_err(texto)?;
    let mut buf = vec![0u8; limite];
    let mut total = 0usize;
    while total < limite {
        let lidos = arquivo.read(&mut buf[total..]).map_err(texto)?;
        if lidos == 0 {
            break;
        }
        total += lidos;
    }
    Ok(String::from_utf8_lossy(&buf[..total]).into_owned())
}

/// Valida que o caminho relativo fica estritamente dentro de `.ai-kanban/anexos/`.
fn validar_caminho_anexo(caminho: &str) -> Result<String, String> {
    let bruto = caminho.trim();
    if bruto.is_empty() || bruto.starts_with('/') || bruto.starts_with('\\') {
        return Err("Caminho de anexo fora da pasta de anexos.".to_string());
    }
    let bytes = bruto.as_bytes();
    if bytes.len() >= 2 && bytes[0].is_ascii_alphabetic() && bytes[1] == b':' {
        return Err("Caminho de anexo fora da pasta de anexos.".to_string());
    }

    let mut segmentos: Vec<&str> = Vec::new();
    for seg in bruto.split(['/', '\\']) {
        match seg {
            "" | "." => {}
            ".." => return Err("Caminho de anexo fora da pasta de anexos.".to_string()),
            s => segmentos.push(s),
        }
    }

    let mut esperado = PASTA_ANEXOS.split('/');
    let p0 = esperado.next().unwrap_or(".ai-kanban");
    let p1 = esperado.next().unwrap_or("anexos");
    if segmentos.len() > 2 && segmentos[0] == p0 && segmentos[1] == p1 {
        Ok(segmentos.join("/"))
    } else {
        Err("Caminho de anexo fora da pasta de anexos.".to_string())
    }
}

/// Resolve um anexo já existente no disco e confirma por caminho canônico que está dentro de `.ai-kanban/anexos`.
fn resolver_anexo_no_disco(raiz_cofre: &Path, caminho: &str) -> Result<PathBuf, String> {
    let rel = validar_caminho_anexo(caminho)?;
    let pasta_anexos = raiz_cofre.join(".ai-kanban").join("anexos");
    let raiz_canonica =
        fs::canonicalize(&pasta_anexos).map_err(|_| format!("Anexo não encontrado: {caminho}"))?;
    let mut candidato = raiz_cofre.to_path_buf();
    for seg in rel.split('/') {
        candidato.push(seg);
    }
    let real =
        fs::canonicalize(&candidato).map_err(|_| format!("Anexo não encontrado: {caminho}"))?;
    if !real.starts_with(&raiz_canonica) || !real.is_file() {
        return Err("Caminho de anexo fora da pasta de anexos.".to_string());
    }
    Ok(real)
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

/// Extrai tags declaradas no frontmatter (`tags` ou `tag`), sem `#`, sem duplicatas.
fn tags_do_frontmatter(frontmatter: Option<&serde_json::Map<String, Value>>) -> Vec<String> {
    let Some(fm) = frontmatter else {
        return Vec::new();
    };
    let valor = fm
        .get("tags")
        .filter(|v| !v.is_null())
        .or_else(|| fm.get("tag").filter(|v| !v.is_null()));
    let Some(valor) = valor else {
        return Vec::new();
    };

    let mut brutos: Vec<String> = Vec::new();
    match valor {
        Value::Array(itens) => {
            for item in itens {
                if let Some(s) = item.as_str() {
                    brutos.push(s.to_string());
                }
            }
        }
        Value::String(s) => {
            for parte in s.split(|c: char| c.is_whitespace() || c == ',') {
                if !parte.is_empty() {
                    brutos.push(parte.to_string());
                }
            }
        }
        _ => {}
    }

    let mut vistas = HashSet::new();
    let mut saida = Vec::new();
    for item in brutos {
        let limpa = item.trim().trim_start_matches('#');
        if limpa.is_empty() {
            continue;
        }
        if vistas.insert(limpa.to_lowercase()) {
            saida.push(limpa.to_string());
        }
    }
    saida
}

/// Remove a marcação Markdown de uma linha de texto para compor o trecho de resumo da nota.
fn limpar_marcacao_markdown(linha: &str) -> String {
    let mut s = linha.trim_start();
    while let Some(resto) = s.strip_prefix('>') {
        s = resto.strip_prefix(' ').unwrap_or(resto).trim_start();
    }

    // Marcador de lista não ordenada (`- `, `* `, `+ `) ou ordenada (`1. `, `1) `).
    if let Some(resto) = s
        .strip_prefix("- ")
        .or_else(|| s.strip_prefix("* "))
        .or_else(|| s.strip_prefix("+ "))
    {
        s = resto;
    } else {
        let digitos = s.bytes().take_while(|b| b.is_ascii_digit()).count();
        if digitos > 0 {
            let apos = &s[digitos..];
            if let Some(resto) = apos.strip_prefix(". ").or_else(|| apos.strip_prefix(") ")) {
                s = resto;
            }
        }
    }
    if let Some(resto) = s
        .strip_prefix("[ ] ")
        .or_else(|| s.strip_prefix("[x] "))
        .or_else(|| s.strip_prefix("[X] "))
    {
        s = resto;
    }

    // Remove embeds `![[...]]` e imagens `![alt](url)`.
    let mut sem_embeds = String::with_capacity(s.len());
    let mut resto = s;
    while !resto.is_empty() {
        if resto.starts_with("![[") {
            if let Some(fim) = resto.find("]]") {
                resto = &resto[fim + 2..];
                continue;
            }
        }
        if resto.starts_with("![") {
            if let Some(meio) = resto[2..].find("](") {
                let apos_meio = &resto[2 + meio + 2..];
                if let Some(fim) = apos_meio.find(')') {
                    resto = &apos_meio[fim + 1..];
                    continue;
                }
            }
        }
        if resto.starts_with("[[") {
            if let Some(fim) = resto[2..].find("]]") {
                let interno = &resto[2..2 + fim];
                let exibicao = if let Some((_, alias)) = interno.split_once('|') {
                    alias.trim().to_string()
                } else {
                    let sem_ancora = interno.split('#').next().unwrap_or(interno);
                    let base = sem_ancora.rsplit('/').next().unwrap_or(sem_ancora);
                    base.strip_suffix(".md")
                        .or_else(|| base.strip_suffix(".MD"))
                        .unwrap_or(base)
                        .trim()
                        .to_string()
                };
                sem_embeds.push_str(&exibicao);
                resto = &resto[2 + fim + 2..];
                continue;
            }
        }
        if resto.starts_with('[') {
            if let Some(meio) = resto[1..].find("](") {
                let texto_link = &resto[1..1 + meio];
                let apos_meio = &resto[1 + meio + 2..];
                if let Some(fim) = apos_meio.find(')') {
                    sem_embeds.push_str(texto_link);
                    resto = &apos_meio[fim + 1..];
                    continue;
                }
            }
        }
        let Some(ch) = resto.chars().next() else {
            break;
        };
        sem_embeds.push(ch);
        resto = &resto[ch.len_utf8()..];
    }

    // Remove tags HTML simples e marcas de ênfase / código inline.
    let mut limpo = String::with_capacity(sem_embeds.len());
    let mut em_tag = false;
    let chars: Vec<char> = sem_embeds.chars().collect();
    let mut i = 0usize;
    while i < chars.len() {
        let c = chars[i];
        if em_tag {
            if c == '>' {
                em_tag = false;
            }
            i += 1;
            continue;
        }
        if c == '<' && chars[i + 1..].contains(&'>') {
            em_tag = true;
            i += 1;
            continue;
        }
        if i + 1 < chars.len()
            && ((c == '*' && chars[i + 1] == '*')
                || (c == '_' && chars[i + 1] == '_')
                || (c == '~' && chars[i + 1] == '~')
                || (c == '=' && chars[i + 1] == '='))
        {
            i += 2;
            continue;
        }
        if c == '*' || c == '`' {
            i += 1;
            continue;
        }
        limpo.push(c);
        i += 1;
    }

    limpo.split_whitespace().collect::<Vec<_>>().join(" ")
}

fn eh_cabecalho_markdown(linha: &str) -> bool {
    let hashes = linha.bytes().take_while(|b| *b == b'#').count();
    if !(1..=6).contains(&hashes) {
        return false;
    }
    let resto = &linha[hashes..];
    resto.is_empty() || resto.starts_with(char::is_whitespace)
}

fn eh_regra_horizontal(linha: &str) -> bool {
    let sem_espacos: String = linha.chars().filter(|c| !c.is_whitespace()).collect();
    sem_espacos.chars().count() >= 3
        && (sem_espacos.chars().all(|c| c == '-')
            || sem_espacos.chars().all(|c| c == '*')
            || sem_espacos.chars().all(|c| c == '_'))
}

fn pular_frontmatter(texto: &str) -> &str {
    let sem_bom = texto.strip_prefix('\u{feff}').unwrap_or(texto);
    let apos_abertura = if let Some(r) = sem_bom.strip_prefix("---\r\n") {
        r
    } else if let Some(r) = sem_bom.strip_prefix("---\n") {
        r
    } else {
        return sem_bom;
    };

    if let Some(r) = apos_abertura
        .strip_prefix("---\r\n")
        .or_else(|| apos_abertura.strip_prefix("---\n"))
        .or_else(|| (apos_abertura == "---").then_some(""))
    {
        return r;
    }

    let mut offset = 0usize;
    for linha in apos_abertura.split_inclusive('\n') {
        let limpa = linha.trim_end_matches(['\r', '\n']);
        offset += linha.len();
        if limpa == "---" {
            return &apos_abertura[offset..];
        }
    }
    sem_bom
}

/// Primeira linha de texto útil de uma nota, ignorando frontmatter, títulos, tabelas,
/// blocos de código e comentários `%%`, limitada a `limite` caracteres e sem marcação Markdown.
fn trecho_da_nota(conteudo: &str, limite: usize) -> String {
    let corpo = pular_frontmatter(conteudo);
    let mut em_bloco_codigo = false;
    let mut em_comentario_obsidian = false;
    let mut em_comentario_html = false;

    for bruta in corpo.split('\n') {
        let linha = bruta.strip_suffix('\r').unwrap_or(bruta).trim();
        if linha.starts_with("```") || linha.starts_with("~~~") {
            em_bloco_codigo = !em_bloco_codigo;
            continue;
        }
        if em_bloco_codigo {
            continue;
        }
        if em_comentario_obsidian {
            if linha.contains("%%") {
                em_comentario_obsidian = false;
            }
            continue;
        }
        if let Some(resto) = linha.strip_prefix("%%") {
            if !resto.contains("%%") {
                em_comentario_obsidian = true;
            }
            continue;
        }
        if em_comentario_html {
            if linha.contains("-->") {
                em_comentario_html = false;
            }
            continue;
        }
        if let Some(resto) = linha.strip_prefix("<!--") {
            if !resto.contains("-->") {
                em_comentario_html = true;
            }
            continue;
        }
        if linha.is_empty()
            || eh_cabecalho_markdown(linha)
            || eh_regra_horizontal(linha)
            || linha.starts_with('|')
        {
            continue;
        }

        let limpo = limpar_marcacao_markdown(linha);
        if limpo.is_empty() {
            continue;
        }
        if limpo.chars().count() <= limite {
            return limpo;
        }
        let mut cortado: String = limpo.chars().take(limite.saturating_sub(1)).collect();
        cortado = cortado.trim_end().to_string();
        if limite > 0 {
            cortado.push('…');
        }
        return cortado;
    }

    String::new()
}

/// Lista de quadros com a rota do módulo e se a tela pode editar.
#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ListaQuadros {
    pub rota: String,
    pub editavel: bool,
    pub quadros: Vec<ResumoQuadro>,
    pub aviso: Option<String>,
}

/// Configuração efetiva da tela Kanban: rota, edição, usuário, etiquetas, campos e favoritas.
#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ConfigKanbanTela {
    pub rota: String,
    pub editavel: bool,
    pub aviso: Option<String>,
    pub usuario_ativo: String,
    pub cores_etiquetas: BTreeMap<String, String>,
    pub campos_personalizados: Vec<CampoPersonalizado>,
    pub favoritas: SkillsFavoritas,
    pub exibir_badge_descricao: bool,
}

/// Resumo de nota do cofre para seletores de vínculos (notas e logs).
#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct NotaResumo {
    pub caminho: String,
    pub titulo: String,
    pub pasta: String,
    pub modificado_ms: i64,
    pub trecho: String,
    pub tags: Vec<String>,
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

use serde::Deserialize;

/// Informa rapidamente se uma nota `.md` do cofre é um quadro Kanban (`kanban-plugin` no frontmatter).
#[tauri::command]
pub async fn kanban_eh_quadro(
    estado: State<'_, EstadoApp>,
    caminho: String,
) -> Result<bool, String> {
    let Ok(servico) = servico_leitura(&estado) else {
        return Ok(false);
    };
    let raiz = servico.cofre().raiz().to_path_buf();
    let resultado = em_segundo_plano(move || {
        let Ok(real) = resolver_no_cofre(&raiz, &caminho) else {
            return Ok(false);
        };
        let Ok(cabecalho) = ler_inicio_arquivo(&real, BYTES_CABECALHO_QUADRO) else {
            return Ok(false);
        };
        Ok(eh_conteudo_de_quadro(&cabecalho))
    })
    .await
    .unwrap_or(false);
    Ok(resultado)
}

/// Configuração efetiva da tela Kanban (rota, usuário ativo, cores, campos e skills favoritas).
#[tauri::command]
pub async fn kanban_config(estado: State<'_, EstadoApp>) -> Result<ConfigKanbanTela, String> {
    let m = modulo(&estado)?;
    em_segundo_plano(move || {
        let (servico, aviso) = m.servico_para_interface();
        let rota = m.rota_atual();
        let dados = DadosPlugin::carregar(&servico);
        Ok(ConfigKanbanTela {
            rota: nome_rota(rota).to_string(),
            editavel: rota == Destino::Servico,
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

/// Quadros Kanban do cofre, com a rota atual do módulo.
#[tauri::command]
pub async fn kanban_quadros(estado: State<'_, EstadoApp>) -> Result<ListaQuadros, String> {
    let m = modulo(&estado)?;
    em_segundo_plano(move || {
        let (servico, aviso) = m.servico_para_interface();
        let rota = m.rota_atual();
        Ok(ListaQuadros {
            rota: nome_rota(rota).to_string(),
            editavel: rota == Destino::Servico,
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
    // AIE-94: ao abrir o quadro (só na rota Serviço, em que o app é o dono do arquivo), o que ainda
    // estiver na seção `## Arquivados` vai para as notas dos tickets e o `.md` fica sem ela.
    let pode_migrar = m.rota_atual() == Destino::Servico;
    let servico = m.servico_para_interface().0;
    em_segundo_plano(move || {
        let agora = Agora::agora();
        if pode_migrar {
            if let Err(erro) = servico.migrar_arquivados_do_quadro(&caminho, &agora) {
                // O quadro abre mesmo assim: a seção antiga continua intacta e a migração é refeita.
                eprintln!("Não foi possível migrar os arquivados de \"{caminho}\": {erro}");
            }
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

struct CandidataNota {
    caminho: String,
    titulo: String,
    pasta: String,
    modificado_ms: i64,
    tags: Vec<String>,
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
    let alca_busca = Arc::clone(&estado.alca_busca);
    em_segundo_plano(move || {
        let raiz = servico.cofre().raiz().to_path_buf();
        let mut candidatas: Vec<CandidataNota> = if let Some(lista) = alca_busca.ler(|indice| {
            indice
                .notas()
                .map(|nota| {
                    let caminho = nota.arquivo.caminho.clone();
                    let pasta = caminho
                        .rsplit_once('/')
                        .map(|(p, _)| p.to_string())
                        .unwrap_or_default();
                    CandidataNota {
                        caminho,
                        titulo: nota.arquivo.nome.clone(),
                        pasta,
                        modificado_ms: nota.arquivo.mtime_ms,
                        tags: tags_do_frontmatter(nota.meta.frontmatter.as_ref()),
                    }
                })
                .collect::<Vec<_>>()
        }) {
            lista
        } else {
            servico
                .cofre()
                .listar_markdown()
                .into_iter()
                .map(|caminho| {
                    let abs = raiz.join(&caminho);
                    let modificado_ms = fs::metadata(&abs)
                        .ok()
                        .and_then(|m| m.modified().ok())
                        .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
                        .map_or(0, |d| i64::try_from(d.as_millis()).unwrap_or(i64::MAX));
                    let tags = ler_inicio_arquivo(&abs, BYTES_LEITURA_TRECHO)
                        .ok()
                        .map(|txt| tags_do_frontmatter(analisar_nota(&txt).frontmatter.as_ref()))
                        .unwrap_or_default();
                    let (pasta, nome_arq) = caminho
                        .rsplit_once('/')
                        .map(|(p, n)| (p.to_string(), n))
                        .unwrap_or((String::new(), caminho.as_str()));
                    let titulo = nome_arq
                        .strip_suffix(".md")
                        .or_else(|| nome_arq.strip_suffix(".MD"))
                        .unwrap_or(nome_arq)
                        .to_string();
                    CandidataNota {
                        caminho,
                        titulo,
                        pasta,
                        modificado_ms,
                        tags,
                    }
                })
                .collect()
        };

        if let Some(ref tag_filtro) = tag {
            let alvo = tag_filtro.trim().trim_start_matches('#').to_lowercase();
            if !alvo.is_empty() {
                candidatas.retain(|c| c.tags.iter().any(|t| t.to_lowercase() == alvo));
            }
        }

        let consulta_limpa = dobrar_texto(consulta.trim());
        if !consulta_limpa.is_empty() {
            let termos: Vec<&str> = consulta_limpa.split_whitespace().collect();
            candidatas.retain(|c| {
                let alvo = format!(
                    "{} {} {}",
                    dobrar_texto(&c.titulo),
                    dobrar_texto(&c.pasta),
                    dobrar_texto(&c.caminho)
                );
                termos.iter().all(|t| alvo.contains(t))
            });
        }

        candidatas.sort_by(|a, b| {
            b.modificado_ms
                .cmp(&a.modificado_ms)
                .then_with(|| a.caminho.cmp(&b.caminho))
        });
        candidatas.truncate(limite);

        let mut saida = Vec::with_capacity(candidatas.len());
        for cand in candidatas {
            let trecho = ler_inicio_arquivo(&raiz.join(&cand.caminho), BYTES_LEITURA_TRECHO)
                .map(|txt| trecho_da_nota(&txt, 100))
                .unwrap_or_default();
            saida.push(NotaResumo {
                caminho: cand.caminho,
                titulo: cand.titulo,
                pasta: cand.pasta,
                modificado_ms: cand.modificado_ms,
                trecho,
                tags: cand.tags,
            });
        }
        Ok(saida)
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
        let real = resolver_anexo_no_disco(&raiz, &caminho)?;
        let metadados = fs::metadata(&real).map_err(texto)?;
        if metadados.len() > LIMITE_ANEXO_BYTES as u64 {
            return Err("O arquivo tem mais de 50 MB e não pode ser lido.".to_string());
        }
        let bytes = fs::read(&real).map_err(texto)?;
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

/// Linha de referência Jira analisada e resolvida para o diálogo de importação.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct LinhaReferenciaJira {
    pub chave: String,
    pub instancia: Option<String>,
    pub origem: Option<String>,
    pub status: String,
    pub candidatas: Vec<String>,
    pub erro: Option<String>,
}

/// Resultado da importação de uma issue Jira para o quadro.
#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct TicketJiraImportado {
    pub ticket: Ticket,
    pub created: bool,
}

/// Falha individual ao atualizar tickets do Jira no quadro.
#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct FalhaAtualizacaoJira {
    pub key: String,
    pub error: String,
}

/// Resumo da atualização em lote dos tickets do Jira de um quadro.
#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ResultadoAtualizacaoJira {
    pub updated: usize,
    pub failed: Vec<FalhaAtualizacaoJira>,
}

fn resolver_linhas_jira(
    texto: &str,
    instancias: &[InstanciaJira],
    prefixos: &MapaPrefixos,
) -> Vec<LinhaReferenciaJira> {
    analisar_referencias_jira(texto)
        .into_iter()
        .map(
            |referencia| match resolver_referencia_jira(&referencia, instancias, prefixos) {
                ResolucaoReferenciaJira::Resolved {
                    ref_jira,
                    instance,
                    source,
                } => LinhaReferenciaJira {
                    chave: ref_jira.key.unwrap_or(ref_jira.raw),
                    instancia: Some(instance.name),
                    origem: Some(
                        match source {
                            OrigemResolucaoJira::Url => "url",
                            OrigemResolucaoJira::Prefix => "prefixo",
                        }
                        .to_string(),
                    ),
                    status: "resolvida".to_string(),
                    candidatas: Vec::new(),
                    erro: None,
                },
                ResolucaoReferenciaJira::Choose {
                    ref_jira,
                    reason,
                    candidates,
                } => LinhaReferenciaJira {
                    chave: ref_jira.key.unwrap_or(ref_jira.raw),
                    instancia: None,
                    origem: Some(
                        match reason {
                            MotivoEscolhaJira::Ambiguous => "ambigua",
                            MotivoEscolhaJira::Unknown => "desconhecida",
                        }
                        .to_string(),
                    ),
                    status: "escolher".to_string(),
                    candidatas: candidates.into_iter().map(|c| c.name).collect(),
                    erro: None,
                },
                ResolucaoReferenciaJira::Error { ref_jira, error } => {
                    let msg = match error {
                    ErroResolucaoJira::UrlWithoutKey => {
                        "A URL não traz a chave de um ticket.".to_string()
                    }
                    ErroResolucaoJira::UnknownHost => format!(
                        "Nenhuma instância do cofre usa o endereço {}.",
                        ref_jira.host.as_deref().unwrap_or("")
                    ),
                    ErroResolucaoJira::NoInstances => {
                        "Nenhuma instância do Jira no cofre (notas com a tag atlassian/instance)."
                            .to_string()
                    }
                    ErroResolucaoJira::InvalidToken => {
                        format!("\"{}\" não parece um ticket do Jira.", ref_jira.raw)
                    }
                };
                    LinhaReferenciaJira {
                        chave: ref_jira.key.unwrap_or(ref_jira.raw),
                        instancia: None,
                        origem: None,
                        status: "erro".to_string(),
                        candidatas: Vec::new(),
                        erro: Some(msg),
                    }
                }
            },
        )
        .collect()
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
    let importado = servico
        .adicionar_ticket_do_jira(
            &quadro,
            &coluna,
            &referencia,
            instancia.as_deref(),
            "",
            &agora,
        )
        .await
        .map_err(texto)?;
    Ok(TicketJiraImportado {
        ticket: importado.ticket,
        created: importado.created,
    })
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
    let servico_leitura = Arc::clone(&servico);
    let caminho_leitura = quadro.clone();
    let alvos: Vec<(String, String)> = em_segundo_plano(move || {
        let board = servico_leitura
            .obter_quadro_com_agora(&caminho_leitura, &Agora::agora())
            .map_err(texto)?;
        let mut lista = Vec::new();
        for col in board.columns {
            for card in col.cards {
                if let Some(ticket) = card.ticket_data {
                    if let Some(jira) = ticket.jira {
                        lista.push((ticket.file_path, jira.key));
                    }
                }
            }
        }
        Ok(lista)
    })
    .await?;

    let agora = Agora::agora();
    let mut updated = 0usize;
    let mut failed: Vec<FalhaAtualizacaoJira> = Vec::new();
    let mut atualizados: Vec<Ticket> = Vec::new();

    for (caminho_ticket, chave) in alvos {
        match servico
            .atualizar_ticket_do_jira(&caminho_ticket, "", "", &agora)
            .await
        {
            Ok(ticket) => {
                atualizados.push(ticket);
                updated += 1;
            }
            Err(err) => {
                failed.push(FalhaAtualizacaoJira {
                    key: chave,
                    error: err.to_string(),
                });
            }
        }
    }

    if !atualizados.is_empty() {
        let servico_sync = Arc::clone(&servico);
        let caminho_sync = quadro.clone();
        em_segundo_plano(move || {
            servico_sync
                .sincronizar_titulos_dos_cards(&caminho_sync, &atualizados)
                .map_err(texto)
        })
        .await?;
    }

    Ok(ResultadoAtualizacaoJira { updated, failed })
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

/// Abre um deep link de agente no sistema operacional (somente leitura/lançamento externo, não bloqueia nas rotas plugin ou sombra).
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
    fn nomes_das_rotas() {
        assert_eq!(nome_rota(Destino::Plugin), "plugin");
        assert_eq!(nome_rota(Destino::Sombra), "sombra");
        assert_eq!(nome_rota(Destino::Servico), "servico");
    }

    #[test]
    fn verificar_rota_recusa_plugin_e_sombra() {
        assert!(verificar_rota(Destino::Plugin).is_err());
        assert!(verificar_rota(Destino::Sombra).is_err());
    }

    #[test]
    fn verificar_rota_aceita_servico() {
        assert_eq!(verificar_rota(Destino::Servico), Ok(()));
    }

    #[test]
    fn anexo_recusa_caminho_fora_da_pasta_de_anexos() {
        assert!(validar_caminho_anexo("").is_err());
        assert!(validar_caminho_anexo("Notas/nota.md").is_err());
        assert!(validar_caminho_anexo(".ai-kanban/anexos").is_err());
        assert!(validar_caminho_anexo(".ai-kanban/anexos/").is_err());
        assert!(validar_caminho_anexo("../.ai-kanban/anexos/a.png").is_err());
        assert!(validar_caminho_anexo(".ai-kanban/anexos/../segredo.txt").is_err());
        assert!(validar_caminho_anexo("/etc/passwd").is_err());
        assert!(validar_caminho_anexo(r"\Windows\win.ini").is_err());
        assert!(validar_caminho_anexo(r"C:\temp\a.png").is_err());
        assert!(validar_caminho_anexo(".ai-kanban/arquivados/ticket.md").is_err());

        assert_eq!(
            validar_caminho_anexo(r".ai-kanban\anexos\Quadro\PRJ-1\foto.png"),
            Ok(".ai-kanban/anexos/Quadro/PRJ-1/foto.png".to_string())
        );
    }

    #[test]
    fn trecho_da_nota_ignora_titulos_tabelas_e_codigo() {
        let nota = "\u{feff}---\ntitle: Exemplo\ntags: [projeto, log]\n---\n\n# Título Principal\n## Seção\n\n| Coluna A | Coluna B |\n| --- | --- |\n| 1 | 2 |\n\n```rust\nfn ignorar() {}\n```\n\n%% comentário simples %%\n%%\ncomentário\nmulti-linha\n%%\n<!-- html -->\n---\n\n> - **Primeiro** parágrafo com [[Pasta/Outra Nota|apelido]] e [link](https://exemplo.com)!\n";
        assert_eq!(
            trecho_da_nota(nota, 100),
            "Primeiro parágrafo com apelido e link!"
        );

        let longa = format!("# Cabeçalho\n\n{}", "a".repeat(120));
        let resumo = trecho_da_nota(&longa, 100);
        assert_eq!(resumo.chars().count(), 100);
        assert!(resumo.ends_with('…'));

        assert_eq!(trecho_da_nota("# Só título\n\n| a | b |\n", 100), "");
    }

    #[test]
    fn resolve_linhas_jira_por_url_prefixo_ambiguidade_e_erro() {
        let instancias = vec![
            InstanciaJira {
                name: "Globex".to_string(),
                url: "https://globex.atlassian.net".to_string(),
            },
            InstanciaJira {
                name: "Empresa B".to_string(),
                url: "https://empresab.atlassian.net".to_string(),
            },
        ];
        let mut prefixos = MapaPrefixos::new();
        prefixos.insert("ATL".to_string(), vec!["Globex".to_string()]);
        prefixos.insert(
            "DUP".to_string(),
            vec!["Globex".to_string(), "Empresa B".to_string()],
        );

        let linhas = resolver_linhas_jira(
            "atl-10, https://empresab.atlassian.net/browse/EB-2 DUP-3 XYZ-4 lixo",
            &instancias,
            &prefixos,
        );
        assert_eq!(linhas.len(), 5);

        assert_eq!(linhas[0].chave, "ATL-10");
        assert_eq!(linhas[0].status, "resolvida");
        assert_eq!(linhas[0].instancia.as_deref(), Some("Globex"));
        assert_eq!(linhas[0].origem.as_deref(), Some("prefixo"));

        assert_eq!(linhas[1].chave, "EB-2");
        assert_eq!(linhas[1].status, "resolvida");
        assert_eq!(linhas[1].instancia.as_deref(), Some("Empresa B"));
        assert_eq!(linhas[1].origem.as_deref(), Some("url"));

        assert_eq!(linhas[2].chave, "DUP-3");
        assert_eq!(linhas[2].status, "escolher");
        assert_eq!(linhas[2].origem.as_deref(), Some("ambigua"));
        assert_eq!(linhas[2].candidatas, vec!["Globex", "Empresa B"]);

        assert_eq!(linhas[3].chave, "XYZ-4");
        assert_eq!(linhas[3].status, "escolher");
        assert_eq!(linhas[3].origem.as_deref(), Some("desconhecida"));
        assert_eq!(linhas[3].candidatas, vec!["Globex", "Empresa B"]);

        assert_eq!(linhas[4].chave, "lixo");
        assert_eq!(linhas[4].status, "erro");
        assert!(linhas[4].erro.as_deref().unwrap_or("").contains("lixo"));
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
