//! Configuração do app (config.json).

use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use crate::erros::{ErroNucleo, Resultado};
use crate::pastas;

/// Porta padrão do serviço local.
pub const PORTA_PADRAO: u16 = 28457;
/// Dias de retenção padrão do registro de uso.
pub const RETENCAO_PADRAO_DIAS: u32 = 90;
/// Limite padrão, em caracteres, do texto de uma resposta de tool antes de paginar.
pub const LIMITE_RESPOSTA_PADRAO: usize = 40_000;
/// Piso do limite de resposta (AIE-44): abaixo disso a paginação vira ruído para o agente.
pub const LIMITE_RESPOSTA_MINIMO: usize = 1_000;

fn limite_resposta_padrao() -> usize {
    LIMITE_RESPOSTA_PADRAO
}

fn modo_logs_padrao() -> ModoLogs {
    ModoLogs::Ativo
}

fn observar_arquivos_padrao() -> bool {
    true
}

fn debounce_logs_segundos_padrao() -> u64 {
    4
}

fn pastas_acompanhadas_padrao() -> Vec<PathBuf> {
    Vec::new()
}

fn raiz_projetos_padrao() -> String {
    "Projetos".to_string()
}

fn pasta_logs_projeto_padrao() -> String {
    "Logs".to_string()
}

fn pasta_claude_padrao() -> Option<PathBuf> {
    None
}

fn reconciliar_ultimos_dias_padrao() -> u64 {
    7
}

/// Modo de operação do sincronizador de logs.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ModoLogs {
    #[default]
    Ativo,
    Observar,
}

/// Configuração do sincronizador de logs (ai-log-manager).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ConfigLogs {
    /// Modo de operação do sincronizador: ativo ou apenas observar.
    #[serde(default = "modo_logs_padrao")]
    pub modo: ModoLogs,
    /// Se monitora eventos do sistema de arquivos para sincronização contínua.
    #[serde(default = "observar_arquivos_padrao")]
    pub observar_arquivos: bool,
    /// Segundos de espera (debounce) para agrupar alterações de arquivos.
    #[serde(default = "debounce_logs_segundos_padrao")]
    pub debounce_segundos: u64,
    /// Pastas adicionais acompanhadas além das padrões.
    #[serde(default = "pastas_acompanhadas_padrao")]
    pub pastas_acompanhadas: Vec<PathBuf>,
    /// Nome da pasta raiz de projetos no cofre.
    #[serde(default = "raiz_projetos_padrao")]
    pub raiz_projetos: String,
    /// Nome da subpasta de logs dentro de cada pasta de projeto.
    #[serde(default = "pasta_logs_projeto_padrao")]
    pub pasta_logs_projeto: String,
    /// Caminho personalizado da pasta do Claude Code, se não for a padrão do usuário.
    #[serde(default = "pasta_claude_padrao")]
    pub pasta_claude: Option<PathBuf>,
    /// Dias de histórico de transcripts a reconciliar na inicialização.
    #[serde(default = "reconciliar_ultimos_dias_padrao")]
    pub reconciliar_ultimos_dias: u64,
}

impl Default for ConfigLogs {
    fn default() -> Self {
        Self {
            modo: ModoLogs::Ativo,
            observar_arquivos: true,
            debounce_segundos: 4,
            pastas_acompanhadas: Vec::new(),
            raiz_projetos: "Projetos".to_string(),
            pasta_logs_projeto: "Logs".to_string(),
            pasta_claude: None,
            reconciliar_ultimos_dias: 7,
        }
    }
}

fn restricoes_ligadas_padrao() -> bool {
    true
}

fn pastas_permitidas_padrao() -> Vec<String> {
    Vec::new()
}

fn timeout_maximo_segundos_padrao() -> u64 {
    300
}

fn interpretadores_padrao() -> BTreeMap<String, String> {
    BTreeMap::new()
}

fn skills_automaticas_padrao() -> bool {
    true
}

fn perfil_ativo_padrao() -> bool {
    true
}

fn perfil_pasta_padrao() -> String {
    "Sobre mim".to_string()
}

fn perfil_moc_padrao() -> String {
    "MOC - Sobre mim".to_string()
}

fn perfil_excluir_padrao() -> Vec<String> {
    vec![
        "Logins e Senhas".to_string(),
        "Contatos Telefônicos".to_string(),
    ]
}

fn perfil_limite_caracteres_padrao() -> usize {
    30_000
}

fn debounce_segundos_scripts_padrao() -> u64 {
    3
}

fn importou_do_plugin_padrao() -> bool {
    false
}

/// Configuração do módulo de scripts, skills e perfil Sobre mim.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ConfigScripts {
    #[serde(default = "restricoes_ligadas_padrao")]
    pub restricoes_ligadas: bool,
    #[serde(default = "pastas_permitidas_padrao")]
    pub pastas_permitidas: Vec<String>,
    #[serde(default = "timeout_maximo_segundos_padrao")]
    pub timeout_maximo_segundos: u64,
    #[serde(default = "interpretadores_padrao")]
    pub interpretadores: BTreeMap<String, String>,
    #[serde(default = "skills_automaticas_padrao")]
    pub skills_automaticas: bool,
    #[serde(default = "perfil_ativo_padrao")]
    pub perfil_ativo: bool,
    #[serde(default = "perfil_pasta_padrao")]
    pub perfil_pasta: String,
    #[serde(default = "perfil_moc_padrao")]
    pub perfil_moc: String,
    #[serde(default = "perfil_excluir_padrao")]
    pub perfil_excluir: Vec<String>,
    #[serde(default = "perfil_limite_caracteres_padrao")]
    pub perfil_limite_caracteres: usize,
    #[serde(default = "debounce_segundos_scripts_padrao")]
    pub debounce_segundos: u64,
    #[serde(default = "importou_do_plugin_padrao")]
    pub importou_do_plugin: bool,
}

impl Default for ConfigScripts {
    fn default() -> Self {
        Self {
            restricoes_ligadas: true,
            pastas_permitidas: Vec::new(),
            timeout_maximo_segundos: 300,
            interpretadores: BTreeMap::new(),
            skills_automaticas: true,
            perfil_ativo: true,
            perfil_pasta: "Sobre mim".to_string(),
            perfil_moc: "MOC - Sobre mim".to_string(),
            perfil_excluir: vec![
                "Logins e Senhas".to_string(),
                "Contatos Telefônicos".to_string(),
            ],
            perfil_limite_caracteres: 30_000,
            debounce_segundos: 3,
            importou_do_plugin: false,
        }
    }
}

fn pasta_dos_cards_padrao() -> Option<String> {
    None
}

fn usuario_ativo_padrao() -> Option<String> {
    None
}

fn ler_dados_do_plugin_kanban_padrao() -> bool {
    true
}

/// Configuração do módulo Kanban (ai-kanban).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ConfigKanban {
    /// Pasta padrão dos cards, sobrescrevendo o data.json do plugin.
    #[serde(default = "pasta_dos_cards_padrao")]
    pub pasta_dos_cards: Option<String>,
    /// Nome do usuário ativo no histórico e comentários, sobrescrevendo o data.json do plugin.
    #[serde(default = "usuario_ativo_padrao")]
    pub usuario_ativo: Option<String>,
    /// Se o módulo lê o data.json do plugin AI Kanban como configuração base.
    #[serde(default = "ler_dados_do_plugin_kanban_padrao")]
    pub ler_dados_do_plugin: bool,
    /// Texto enviado ao agente pelo botão "Agents" de um ticket; `None` usa o texto padrão do app.
    #[serde(default)]
    pub prompt_agente_ticket: Option<String>,
    /// Texto enviado ao agente pelo botão "Agents" de uma coluna; `None` usa o texto padrão do app.
    #[serde(default)]
    pub prompt_agente_coluna: Option<String>,
    /// Texto enviado ao agente pelo botão "Agents" do board; `None` usa o texto padrão do app.
    #[serde(default)]
    pub prompt_agente_board: Option<String>,
}

impl Default for ConfigKanban {
    fn default() -> Self {
        Self {
            pasta_dos_cards: None,
            usuario_ativo: None,
            ler_dados_do_plugin: true,
            prompt_agente_ticket: None,
            prompt_agente_coluna: None,
            prompt_agente_board: None,
        }
    }
}

fn pasta_dos_moldes_padrao() -> Option<String> {
    None
}

fn regra_de_colisao_padrao() -> Option<String> {
    None
}

fn pastas_de_imagem_padrao() -> Option<Vec<String>> {
    None
}

fn limite_base64_mb_padrao() -> Option<f64> {
    None
}

fn links_markdown_classicos_padrao() -> Option<bool> {
    None
}

fn formato_data_padrao_padrao() -> Option<String> {
    None
}

fn idioma_datas_padrao() -> Option<String> {
    None
}

fn ler_dados_do_plugin_templates_padrao() -> bool {
    true
}

/// Configuração do módulo de moldes (ai-templates).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ConfigTemplates {
    /// Pasta dos moldes no cofre, sobrescrevendo o data.json do plugin.
    #[serde(default = "pasta_dos_moldes_padrao")]
    pub pasta_dos_moldes: Option<String>,
    /// Regra padrão de colisão ao criar nota ("incremental", "overwrite" ou "error").
    #[serde(default = "regra_de_colisao_padrao")]
    pub regra_de_colisao: Option<String>,
    /// Pastas de imagem permitidas para anexos/base64, sobrescrevendo o data.json do plugin.
    #[serde(default = "pastas_de_imagem_padrao")]
    pub pastas_de_imagem: Option<Vec<String>>,
    /// Limite máximo em MiB para embutir imagens em base64.
    #[serde(default = "limite_base64_mb_padrao")]
    pub limite_base64_mb: Option<f64>,
    /// Se usa links Markdown clássicos em vez de wikilinks.
    #[serde(default = "links_markdown_classicos_padrao")]
    pub links_markdown_classicos: Option<bool>,
    /// Formato padrão de `date_fmt` e `{% now %}` sem formato explícito (ausente vale "YYYY-MM-DD").
    #[serde(default = "formato_data_padrao_padrao")]
    pub formato_data_padrao: Option<String>,
    /// Idioma dos nomes de mês e de dia nas datas ("pt-BR" ou "en"; ausente vale "pt-BR").
    #[serde(default = "idioma_datas_padrao")]
    pub idioma_datas: Option<String>,
    /// Se o módulo lê o data.json do plugin AI Templates como configuração base.
    #[serde(default = "ler_dados_do_plugin_templates_padrao")]
    pub ler_dados_do_plugin: bool,
}

impl Default for ConfigTemplates {
    fn default() -> Self {
        Self {
            pasta_dos_moldes: None,
            regra_de_colisao: None,
            pastas_de_imagem: None,
            limite_base64_mb: None,
            links_markdown_classicos: None,
            formato_data_padrao: None,
            idioma_datas: None,
            ler_dados_do_plugin: true,
        }
    }
}

fn animacao_ligada_padrao() -> bool {
    true
}

/// Preferências das animações visuais de atividade de agentes e tools MCP.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ConfigAnimacoes {
    /// Liga ou desliga todas as animações visuais de atividade de agentes.
    #[serde(default = "animacao_ligada_padrao")]
    pub global: bool,
    /// Liga ou desliga as animações no quadro Kanban aberto.
    #[serde(default = "animacao_ligada_padrao")]
    pub kanban: bool,
    /// Pílula flutuante para tools de busca no cofre.
    #[serde(default = "animacao_ligada_padrao")]
    pub busca: bool,
    /// Pílula flutuante para tools de notas e moldes.
    #[serde(default = "animacao_ligada_padrao")]
    pub notas: bool,
    /// Pílula flutuante para tools do módulo Kanban.
    #[serde(default = "animacao_ligada_padrao")]
    pub tool_kanban: bool,
    /// Pílula flutuante para tools de API e segredos (Environment Keys).
    #[serde(default = "animacao_ligada_padrao")]
    pub api: bool,
    /// Pílula flutuante para execução de scripts do cofre.
    #[serde(default = "animacao_ligada_padrao")]
    pub scripts: bool,
    /// Pílula flutuante para as demais tools MCP.
    #[serde(default = "animacao_ligada_padrao")]
    pub outras_tools: bool,
}

impl Default for ConfigAnimacoes {
    fn default() -> Self {
        Self {
            global: true,
            kanban: true,
            busca: true,
            notas: true,
            tool_kanban: true,
            api: true,
            scripts: true,
            outras_tools: true,
        }
    }
}

fn pasta_sticky_padrao() -> String {
    "Sticky Notes".to_string()
}

fn verdadeiro_padrao() -> bool {
    true
}

fn texto_notificacao_padrao() -> String {
    "Tempo esgotado: {tarefa} ({duracao})".to_string()
}

/// Configuração do módulo Sticky Notes e Foco (ADR 0016).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ConfigSticky {
    /// Pasta das notas adesivas e da Fila de Foco, relativa ao cofre.
    #[serde(default = "pasta_sticky_padrao")]
    pub pasta: String,
    /// Se as janelas flutuantes novas abrem fixadas (sempre por cima).
    #[serde(default = "verdadeiro_padrao")]
    pub fixar_padrao: bool,
    /// Se as janelas flutuantes novas ficam fora de gravações e capturas de tela.
    #[serde(default = "verdadeiro_padrao")]
    pub protecao_padrao: bool,
    /// Se as janelas abertas voltam sozinhas quando o app inicia.
    #[serde(default = "verdadeiro_padrao")]
    pub restaurar_janelas: bool,
    /// Se o widget de Foco abre junto com o app, mesmo que na última sessão estivesse fechado.
    #[serde(default = "verdadeiro_padrao")]
    pub abrir_foco_ao_iniciar: bool,
    /// Duração, em minutos, usada quando a tarefa não traz timer próprio.
    #[serde(default)]
    pub duracao_padrao_min: Option<u32>,
    /// Se a interface toca um som quando o tempo esgota.
    #[serde(default)]
    pub som_ao_zerar: bool,
    /// Se o Windows mostra uma notificação quando o tempo esgota.
    #[serde(default = "verdadeiro_padrao")]
    pub notificacao_ao_zerar: bool,
    /// Texto da notificação; `{tarefa}` e `{duracao}` são trocados pelos valores.
    #[serde(default = "texto_notificacao_padrao")]
    pub texto_notificacao: String,
}

impl Default for ConfigSticky {
    fn default() -> Self {
        Self {
            pasta: pasta_sticky_padrao(),
            fixar_padrao: true,
            protecao_padrao: true,
            restaurar_janelas: true,
            abrir_foco_ao_iniciar: true,
            duracao_padrao_min: None,
            som_ao_zerar: false,
            notificacao_ao_zerar: true,
            texto_notificacao: texto_notificacao_padrao(),
        }
    }
}

fn caminho_projetos_padrao() -> String {
    "Projetos".to_string()
}

fn caminho_logs_padrao() -> String {
    "Knowledge/Logs".to_string()
}

fn caminho_anexos_padrao() -> String {
    "Anexos".to_string()
}

fn caminho_prefixos_jira_padrao() -> String {
    "MCP/Jira Instance Access/Prefixos de Projetos Jira.md".to_string()
}

/// Caminhos relativos padrão dentro do cofre (AIE-165 / LANC-6).
/// Todos são relativos à raiz do cofre e criados apenas sob demanda ao gravar o primeiro arquivo.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ConfigCaminhosCofre {
    /// Pasta raiz dos projetos no cofre.
    #[serde(default = "caminho_projetos_padrao")]
    pub projetos: String,
    /// Pasta padrão de logs de conversa no cofre.
    #[serde(default = "caminho_logs_padrao")]
    pub logs: String,
    /// Pasta padrão de anexos (imagens, arquivos gerados).
    #[serde(default = "caminho_anexos_padrao")]
    pub anexos: String,
    /// Pasta com as notas do perfil "Sobre mim".
    #[serde(default = "perfil_pasta_padrao")]
    pub perfil_pasta: String,
    /// Nome do MOC do perfil "Sobre mim".
    #[serde(default = "perfil_moc_padrao")]
    pub perfil_moc: String,
    /// Nota de referência com prefixos de projetos Jira.
    #[serde(default = "caminho_prefixos_jira_padrao")]
    pub prefixos_jira: String,
}

impl Default for ConfigCaminhosCofre {
    fn default() -> Self {
        Self {
            projetos: caminho_projetos_padrao(),
            logs: caminho_logs_padrao(),
            anexos: caminho_anexos_padrao(),
            perfil_pasta: perfil_pasta_padrao(),
            perfil_moc: perfil_moc_padrao(),
            prefixos_jira: caminho_prefixos_jira_padrao(),
        }
    }
}

/// Tamanho máximo, em caracteres, de cada prompt enviado ao agente pelo botão "Agents".
pub const LIMITE_PROMPT_AGENTE: usize = 4000;

fn contem_caracter_proibido_arquivo(valor: &str) -> bool {
    valor.chars().any(char::is_control)
        || valor.contains("..")
        || valor
            .chars()
            .any(|c| matches!(c, '\\' | ':' | '*' | '?' | '"' | '<' | '>' | '|'))
}

/// Valida um nome ou subcaminho relativo ao cofre sem `\\`, `~` inicial ou caracteres inválidos de arquivo.
pub fn validar_nome_pasta_logs(rotulo: &str, valor: &str) -> Result<(), String> {
    let trimado = valor.trim();
    if trimado.starts_with('~') || contem_caracter_proibido_arquivo(trimado) {
        return Err(format!("{rotulo} contém caminho ou caracteres inválidos."));
    }
    validar_caminho_relativo_cofre(rotulo, trimado)?;
    Ok(())
}

/// Valida a configuração do sincronizador de logs antes de salvar no config.json.
pub fn validar_config_logs(config: &ConfigLogs) -> Result<(), String> {
    if config.debounce_segundos > 300 {
        return Err("O debounce precisa ficar entre 0 e 300 segundos.".to_string());
    }
    if !(1..=365).contains(&config.reconciliar_ultimos_dias) {
        return Err("Os dias de reconciliação precisam ficar entre 1 e 365.".to_string());
    }
    validar_nome_pasta_logs("A raiz de projetos", &config.raiz_projetos)?;
    validar_nome_pasta_logs("A pasta de logs do projeto", &config.pasta_logs_projeto)?;
    for pasta in &config.pastas_acompanhadas {
        if !pasta.is_dir() {
            return Err(format!(
                "A pasta acompanhada não existe: {}.",
                pasta.display()
            ));
        }
    }
    if let Some(ref pasta_claude) = config.pasta_claude {
        if !pasta_claude.is_dir() {
            return Err(format!(
                "A pasta do Claude não existe: {}.",
                pasta_claude.display()
            ));
        }
    }
    Ok(())
}

/// Valida a configuração do módulo de scripts antes de salvar no config.json.
pub fn validar_config_scripts(config: &ConfigScripts) -> Result<(), String> {
    if !(1..=3600).contains(&config.timeout_maximo_segundos) {
        return Err("O timeout máximo precisa ficar entre 1 e 3600 segundos.".to_string());
    }
    if config.debounce_segundos > 300 {
        return Err("O debounce precisa ficar entre 0 e 300 segundos.".to_string());
    }
    if !(1_000..=200_000).contains(&config.perfil_limite_caracteres) {
        return Err(
            "O limite de caracteres do perfil precisa ficar entre 1000 e 200000.".to_string(),
        );
    }
    for pasta in &config.pastas_permitidas {
        validar_caminho_relativo_cofre("A pasta permitida", pasta)?;
    }
    validar_nome_pasta_logs("A pasta do perfil", &config.perfil_pasta)?;
    if config.perfil_moc.trim().is_empty() {
        return Err("O MOC do perfil não pode ficar vazio.".to_string());
    }
    if config
        .perfil_excluir
        .iter()
        .any(|item| item.trim().is_empty())
    {
        return Err("A lista de notas excluídas do perfil não pode ter itens vazios.".to_string());
    }
    for (chave, caminho) in &config.interpretadores {
        if !["python", "node", "bash", "powershell"].contains(&chave.as_str()) {
            return Err(format!("Interpretador desconhecido: {chave}."));
        }
        let limpo = caminho.trim();
        if limpo.is_empty() || !Path::new(limpo).is_file() {
            return Err(format!(
                "O arquivo do interpretador {chave} não existe: {caminho}."
            ));
        }
    }
    Ok(())
}

/// Valida as sobreposições de configuração do Kanban antes de salvar no config.json.
pub fn validar_config_kanban(config: &ConfigKanban) -> Result<(), String> {
    if let Some(ref pasta) = config.pasta_dos_cards {
        validar_nome_pasta_logs("A pasta dos cards", pasta)?;
    }
    if let Some(ref usuario) = config.usuario_ativo {
        let limpo = usuario.trim();
        if limpo.is_empty() {
            return Err("O usuário ativo não pode ficar vazio.".to_string());
        }
        if limpo.contains('/') || contem_caracter_proibido_arquivo(limpo) {
            return Err("O usuário ativo contém caracteres inválidos de caminho.".to_string());
        }
    }
    for (nome, prompt) in [
        ("ticket", &config.prompt_agente_ticket),
        ("coluna", &config.prompt_agente_coluna),
        ("board", &config.prompt_agente_board),
    ] {
        if let Some(texto) = prompt {
            if texto.trim().is_empty() {
                return Err(format!(
                    "O prompt do agente para {nome} não pode ficar vazio."
                ));
            }
            if texto.chars().count() > LIMITE_PROMPT_AGENTE {
                return Err(format!(
                    "O prompt do agente para {nome} passa de {LIMITE_PROMPT_AGENTE} caracteres."
                ));
            }
        }
    }
    Ok(())
}

/// Valida as sobreposições e limites da configuração de moldes antes de salvar no config.json.
pub fn validar_config_templates(config: &ConfigTemplates) -> Result<(), String> {
    if let Some(ref pasta) = config.pasta_dos_moldes {
        validar_nome_pasta_logs("A pasta dos moldes", pasta)?;
    }
    if let Some(ref regra) = config.regra_de_colisao {
        if !matches!(regra.as_str(), "incremental" | "overwrite" | "error") {
            return Err(
                "A regra de colisão precisa ser incremental, overwrite ou error.".to_string(),
            );
        }
    }
    if let Some(ref pastas) = config.pastas_de_imagem {
        if pastas
            .iter()
            .any(|pasta| pasta.trim().is_empty() || pasta.chars().any(char::is_control))
        {
            return Err("A lista de pastas de imagem não pode ter itens vazios.".to_string());
        }
    }
    if let Some(limite) = config.limite_base64_mb {
        if !limite.is_finite() || !(0.1..=50.0).contains(&limite) {
            return Err("O limite de base64 precisa ficar entre 0,1 e 50 MB.".to_string());
        }
    }
    if let Some(ref formato) = config.formato_data_padrao {
        if formato.trim().is_empty() {
            return Err("O formato de data padrão não pode ficar vazio.".to_string());
        }
    }
    if let Some(ref idioma) = config.idioma_datas {
        let valido = matches!(
            idioma.trim().to_ascii_lowercase().as_str(),
            "pt-br" | "pt" | "en" | "en-us"
        );
        if !valido {
            return Err("O idioma das datas precisa ser pt-BR ou en.".to_string());
        }
    }
    Ok(())
}

/// Valida e normaliza um caminho relativo ao cofre: sem vazio, sem `..`, sem drive/absoluto.
pub fn validar_caminho_relativo_cofre(rotulo: &str, valor: &str) -> Result<String, String> {
    let normalizado = valor.trim().replace('\\', "/");
    let limpo = normalizado.trim_matches('/').to_string();
    if limpo.is_empty() {
        return Err(format!("{rotulo} não pode ficar vazio."));
    }
    if normalizado.starts_with('/')
        || normalizado.starts_with('\\')
        || limpo.contains(':')
        || limpo
            .split('/')
            .any(|seg| seg.is_empty() || seg == "." || seg == "..")
    {
        return Err(format!(
            "{rotulo} precisa ser um caminho relativo dentro do cofre (sem \"..\", drive ou barra inicial)."
        ));
    }
    Ok(limpo)
}

impl ConfigCaminhosCofre {
    /// Valida e normaliza todos os campos, devolvendo erro amigável no primeiro inválido.
    pub fn validar_e_normalizar(&self) -> Result<Self, String> {
        Ok(Self {
            projetos: validar_caminho_relativo_cofre("Pasta de projetos", &self.projetos)?,
            logs: validar_caminho_relativo_cofre("Pasta de logs", &self.logs)?,
            anexos: validar_caminho_relativo_cofre("Pasta de anexos", &self.anexos)?,
            perfil_pasta: validar_caminho_relativo_cofre("Pasta do perfil", &self.perfil_pasta)?,
            perfil_moc: validar_caminho_relativo_cofre("MOC do perfil", &self.perfil_moc)?,
            prefixos_jira: validar_caminho_relativo_cofre(
                "Nota de prefixos Jira",
                &self.prefixos_jira,
            )?,
        })
    }
}

/// Configuração persistida em config.json.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct Config {
    /// Versão do formato do arquivo.
    pub versao: u32,
    /// Pasta do cofre (vault) do Obsidian.
    pub pasta_cofre: PathBuf,
    /// Porta do serviço local.
    pub porta: u16,
    /// Hash Argon2id da senha de abertura.
    pub senha_hash: String,
    /// Quantos dias o registro de uso fica guardado.
    pub retencao_dias: u32,
    /// Limite, em caracteres, do texto de uma resposta de tool; acima disso a resposta é paginada.
    #[serde(default = "limite_resposta_padrao")]
    pub limite_resposta: usize,
    /// Pastas de projeto para ampliar buscas vazias. None: automático (ver `pastas_projeto_automaticas`).
    #[serde(default)]
    pub pastas_projeto: Option<Vec<PathBuf>>,
    /// Pastas do computador, fora do cofre, indexadas para a busca (AIE-9). Vazia por padrão.
    #[serde(default)]
    pub pastas_indexadas: Vec<PathBuf>,
    /// Configuração do sincronizador de logs.
    #[serde(default)]
    pub logs: ConfigLogs,
    /// Configuração do módulo de scripts.
    #[serde(default)]
    pub scripts: ConfigScripts,
    /// Configuração do módulo Kanban.
    #[serde(default)]
    pub kanban: ConfigKanban,
    /// Configuração do módulo de moldes.
    #[serde(default)]
    pub templates: ConfigTemplates,
    /// Preferências de animações visuais de atividade de agentes.
    #[serde(default)]
    pub animacoes: ConfigAnimacoes,
    /// Configuração do módulo Sticky Notes e Foco.
    #[serde(default)]
    pub sticky: ConfigSticky,
    /// Ordem dos ícones da barra de módulos (AIE-50): ids em sequência, valendo para o app todo.
    /// Vazia: ordem padrão. Ids desconhecidos são ignorados e módulos novos entram no fim,
    /// resolvido pela interface.
    #[serde(default)]
    pub ordem_modulos: Vec<String>,
    /// Caminhos relativos padrão dentro do cofre (AIE-165 / LANC-6).
    #[serde(default)]
    pub caminhos: ConfigCaminhosCofre,
    /// Verifica automaticamente atualizações do app e módulos instalados ao abrir (LANC-10, Emenda v1.5.0).
    #[serde(default = "verdadeiro_padrao")]
    pub verificar_atualizacoes_ao_abrir: bool,
    /// Libera ferramentas de desenvolvimento (ex.: Gerar instalador local) na UI (LANC-11).
    #[serde(default)]
    pub modo_desenvolvedor: bool,
}

/// Preferências globais de atualização e modo desenvolvedor expostas à interface.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PreferenciasSistema {
    pub verificar_atualizacoes_ao_abrir: bool,
    pub modo_desenvolvedor: bool,
    /// `true` quando `AI_ECOSYSTEM_DEV=1` está definida no ambiente.
    pub modo_desenvolvedor_por_env: bool,
}

/// Variável de ambiente que ativa o Modo desenvolvedor sem alterar `config.json`.
pub const VARIAVEL_MODO_DEV: &str = "AI_ECOSYSTEM_DEV";

/// Indica se `AI_ECOSYSTEM_DEV=1` está definida no processo atual.
pub fn modo_desenvolvedor_no_ambiente() -> bool {
    std::env::var(VARIAVEL_MODO_DEV)
        .map(|v| matches!(v.trim().to_ascii_lowercase().as_str(), "1" | "true" | "sim"))
        .unwrap_or(false)
}

/// Número máximo de ids guardados na ordem da barra de módulos.
const ORDEM_MODULOS_MAXIMO: usize = 64;
/// Tamanho máximo de um id na ordem da barra de módulos.
const ORDEM_MODULOS_TAMANHO_ID: usize = 64;

/// Limpa a ordem da barra de módulos antes de gravar: ids em minúsculas com letras, dígitos,
/// "-" ou "_", sem repetição, no máximo 64 ids. O que não serve é descartado.
pub fn normalizar_ordem_modulos(ordem: Vec<String>) -> Vec<String> {
    let mut limpa: Vec<String> = Vec::new();
    for id in ordem {
        let id = id.trim().to_string();
        let valido = !id.is_empty()
            && id.len() <= ORDEM_MODULOS_TAMANHO_ID
            && id
                .chars()
                .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-' || c == '_');
        if valido && !limpa.contains(&id) {
            limpa.push(id);
        }
        if limpa.len() >= ORDEM_MODULOS_MAXIMO {
            break;
        }
    }
    limpa
}

/// Pastas de projeto automáticas: subpastas da pasta-mãe do cofre que têm uma pasta ou arquivo
/// .git, sem a própria pasta do cofre, em ordem alfabética. Uma subpasta sem .git é olhada mais um
/// nível (ex.: `Cliente/repositorio`); nesse nível, pastas ocultas e `node_modules` ficam de fora.
/// Sem pasta-mãe ou com erro de leitura, a lista fica vazia.
pub fn pastas_projeto_automaticas(pasta_cofre: &Path) -> Vec<PathBuf> {
    let Some(mae) = pasta_cofre.parent() else {
        return Vec::new();
    };
    let mut pastas = Vec::new();
    for pasta in subpastas(mae) {
        if pasta == pasta_cofre {
            continue;
        }
        if tem_git(&pasta) {
            pastas.push(pasta);
        } else if !pasta_ignorada(&pasta) {
            pastas.extend(
                subpastas(&pasta)
                    .into_iter()
                    .filter(|interna| !pasta_ignorada(interna) && tem_git(interna)),
            );
        }
    }
    pastas.sort();
    pastas
}

fn subpastas(pasta: &Path) -> Vec<PathBuf> {
    let Ok(entradas) = fs::read_dir(pasta) else {
        return Vec::new();
    };
    entradas
        .filter_map(|entrada| entrada.ok())
        .map(|entrada| entrada.path())
        .filter(|caminho| caminho.is_dir())
        .collect()
}

fn tem_git(pasta: &Path) -> bool {
    pasta.join(".git").exists()
}

fn pasta_ignorada(pasta: &Path) -> bool {
    pasta
        .file_name()
        .and_then(|nome| nome.to_str())
        .is_some_and(|nome| nome.starts_with('.') || nome == "node_modules")
}

impl Config {
    /// Pastas de projeto em vigor: a lista configurada, ou as automáticas se não houver lista.
    pub fn pastas_projeto_efetivas(&self) -> Vec<PathBuf> {
        match &self.pastas_projeto {
            Some(lista) => lista.clone(),
            None => pastas_projeto_automaticas(&self.pasta_cofre),
        }
    }

    /// Lê o config.json da pasta de dados. Devolve Ok(None) se o arquivo não existe.
    pub fn carregar(pasta_dados: &Path) -> Resultado<Option<Config>> {
        let caminho = pasta_dados.join(pastas::ARQUIVO_CONFIG);
        let conteudo = match fs::read(&caminho) {
            Ok(conteudo) => conteudo,
            Err(erro) if erro.kind() == std::io::ErrorKind::NotFound => return Ok(None),
            Err(erro) => return Err(ErroNucleo::arquivo(&caminho)(erro)),
        };
        let config =
            serde_json::from_slice(&conteudo).map_err(|erro| ErroNucleo::ConfigInvalida {
                caminho: caminho.clone(),
                detalhe: erro.to_string(),
            })?;
        Ok(Some(config))
    }

    /// Grava o config.json na pasta de dados, de forma atômica.
    pub fn salvar(&self, pasta_dados: &Path) -> Resultado<()> {
        let caminho = pasta_dados.join(pastas::ARQUIVO_CONFIG);
        let conteudo =
            serde_json::to_vec_pretty(self).map_err(|erro| ErroNucleo::ConfigInvalida {
                caminho: caminho.clone(),
                detalhe: erro.to_string(),
            })?;
        pastas::gravar_atomico(&caminho, &conteudo)
    }
}

/// Valida a porta: aceita de 1024 a 65535 e devolve como u16.
pub fn validar_porta(porta: u32) -> Resultado<u16> {
    match u16::try_from(porta) {
        Ok(valida) if valida >= 1024 => Ok(valida),
        _ => Err(ErroNucleo::PortaInvalida(porta)),
    }
}

/// Valida o limite de resposta (AIE-44): aceita a partir de `LIMITE_RESPOSTA_MINIMO` caracteres.
pub fn validar_limite_resposta(limite: u64) -> Resultado<usize> {
    match usize::try_from(limite) {
        Ok(valido) if valido >= LIMITE_RESPOSTA_MINIMO => Ok(valido),
        _ => Err(ErroNucleo::LimiteRespostaInvalido(limite)),
    }
}

/// Confere se a pasta do cofre existe; senão devolve PastaCofreInexistente.
pub fn validar_pasta_cofre(caminho: &Path) -> Resultado<()> {
    if caminho.is_dir() {
        Ok(())
    } else {
        Err(ErroNucleo::PastaCofreInexistente(caminho.to_path_buf()))
    }
}

/// Resultado da inspeção de uma pasta de cofre escolhida pelo usuário.
#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
pub struct ValidacaoPasta {
    /// Se a pasta existe.
    pub existe: bool,
    /// Se a pasta tem a subpasta .obsidian.
    pub tem_obsidian: bool,
}

/// Inspeciona a pasta do cofre: se existe e se tem a pasta .obsidian.
pub fn inspecionar_pasta_cofre(caminho: &Path) -> ValidacaoPasta {
    ValidacaoPasta {
        existe: caminho.is_dir(),
        tem_obsidian: caminho.join(".obsidian").is_dir(),
    }
}

/// Chave de comparação de caminhos: "/" como separador, sem barra no fim e, no Windows, em
/// minúsculas.
fn chave_de_caminho(caminho: &Path) -> String {
    let mut texto = caminho.to_string_lossy().replace('\\', "/");
    while texto.chars().count() > 1 && texto.ends_with('/') {
        texto.pop();
    }
    if cfg!(windows) {
        texto.to_lowercase()
    } else {
        texto
    }
}

/// `filho` é a própria `pasta` ou fica dentro dela.
fn dentro_de(filho: &Path, pasta: &Path) -> bool {
    let (f, p) = (chave_de_caminho(filho), chave_de_caminho(pasta));
    f == p || f.starts_with(&format!("{}/", p.trim_end_matches('/')))
}

/// Confere uma pasta a indexar (AIE-9) e devolve o caminho a gravar, sem barra no fim. Recusa
/// caminho relativo, pasta inexistente, o próprio cofre (ou uma pasta dentro dele, que já é
/// indexado) e pasta já indexada.
pub fn validar_pasta_indexada(
    caminho: &Path,
    pasta_cofre: &Path,
    existentes: &[PathBuf],
) -> Result<PathBuf, String> {
    let texto = caminho.to_string_lossy().trim().to_string();
    if texto.is_empty() {
        return Err("Escolha uma pasta.".to_string());
    }
    let mut limpo = texto.clone();
    while limpo.len() > 3 && (limpo.ends_with('\\') || limpo.ends_with('/')) {
        limpo.pop();
    }
    let caminho = PathBuf::from(limpo);
    if !caminho.is_absolute() {
        return Err(format!("Use o caminho completo da pasta: {texto}"));
    }
    if !caminho.is_dir() {
        return Err(format!("A pasta não existe: {}", caminho.display()));
    }
    if dentro_de(&caminho, pasta_cofre) {
        return Err(
            "Essa pasta é o cofre ou fica dentro dele, e o cofre já é indexado.".to_string(),
        );
    }
    if existentes.iter().any(|e| dentro_de(&caminho, e)) {
        return Err(format!(
            "A pasta {} já é indexada (ou fica dentro de uma pasta indexada).",
            caminho.display()
        ));
    }
    Ok(caminho)
}

/// Lista sem a pasta (comparação sem diferenciar barra no fim e, no Windows, maiúsculas).
pub fn sem_pasta_indexada(existentes: &[PathBuf], caminho: &Path) -> Vec<PathBuf> {
    let alvo = chave_de_caminho(caminho);
    existentes
        .iter()
        .filter(|p| chave_de_caminho(p) != alvo)
        .cloned()
        .collect()
}

/// Situação de uma pasta de projeto configurada ou encontrada automaticamente.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct SituacaoPastaProjeto {
    /// Caminho inspecionado.
    pub caminho: String,
    /// Se o caminho existe no sistema de arquivos.
    pub existe: bool,
    /// Se o caminho é um diretório.
    pub eh_diretorio: bool,
    /// Se o diretório contém `.git` (pasta ou arquivo de worktree).
    pub tem_git: bool,
}

/// Inspeciona uma pasta de projeto: se existe, se é diretório e se contém `.git`.
pub fn inspecionar_pasta_projeto(caminho: &Path) -> SituacaoPastaProjeto {
    let existe = caminho.exists();
    let eh_diretorio = caminho.is_dir();
    let tem_git = eh_diretorio && caminho.join(".git").exists();
    SituacaoPastaProjeto {
        caminho: caminho.display().to_string(),
        existe,
        eh_diretorio,
        tem_git,
    }
}

#[cfg(test)]
mod testes {
    use super::*;

    fn config_de_teste(pasta_cofre: PathBuf) -> Config {
        Config {
            versao: 1,
            pasta_cofre,
            porta: PORTA_PADRAO,
            senha_hash: "$argon2id$v=19$exemplo".to_string(),
            retencao_dias: RETENCAO_PADRAO_DIAS,
            limite_resposta: LIMITE_RESPOSTA_PADRAO,
            pastas_projeto: None,
            pastas_indexadas: Vec::new(),
            logs: Default::default(),
            scripts: Default::default(),
            kanban: Default::default(),
            templates: Default::default(),
            animacoes: Default::default(),
            sticky: Default::default(),
            ordem_modulos: Vec::new(),
            caminhos: ConfigCaminhosCofre::default(),
            verificar_atualizacoes_ao_abrir: true,
            modo_desenvolvedor: false,
        }
    }

    #[test]
    fn ordem_modulos_grava_e_config_antiga_sem_o_campo_fica_vazia() {
        let pasta = tempfile::tempdir().unwrap();
        let mut config = config_de_teste(PathBuf::from(r"C:\Cofre"));
        config.ordem_modulos = vec!["grafo".to_string(), "status".to_string()];
        config.salvar(pasta.path()).unwrap();
        let lida = Config::carregar(pasta.path()).unwrap().unwrap();
        assert_eq!(lida.ordem_modulos, vec!["grafo", "status"]);

        let mut valor = serde_json::to_value(&config).unwrap();
        valor.as_object_mut().unwrap().remove("ordem_modulos");
        let antiga: Config = serde_json::from_value(valor).unwrap();
        assert!(antiga.ordem_modulos.is_empty());
    }

    #[test]
    fn normalizar_ordem_modulos_descarta_invalidos_e_repetidos() {
        let entrada = vec![
            " grafo ".to_string(),
            "status".to_string(),
            "grafo".to_string(),
            String::new(),
            "Com Espaco".to_string(),
            "../fora".to_string(),
            "x".repeat(65),
            "extra".to_string(),
        ];
        assert_eq!(
            normalizar_ordem_modulos(entrada),
            vec!["grafo", "status", "extra"]
        );

        let muitos: Vec<String> = (0..100).map(|i| format!("m{i}")).collect();
        assert_eq!(normalizar_ordem_modulos(muitos).len(), 64);
        assert!(normalizar_ordem_modulos(Vec::new()).is_empty());
    }

    #[test]
    fn pastas_indexadas_gravam_e_faltando_viram_lista_vazia() {
        let pasta = tempfile::tempdir().unwrap();
        let mut config = config_de_teste(PathBuf::from(r"C:\Cofre"));
        config.pastas_indexadas = vec![PathBuf::from(r"D:\Projetos")];
        config.salvar(pasta.path()).unwrap();
        let lida = Config::carregar(pasta.path()).unwrap().unwrap();
        assert_eq!(lida.pastas_indexadas, vec![PathBuf::from(r"D:\Projetos")]);

        let mut valor = serde_json::to_value(&config).unwrap();
        valor.as_object_mut().unwrap().remove("pastas_indexadas");
        let antiga: Config = serde_json::from_value(valor).unwrap();
        assert!(antiga.pastas_indexadas.is_empty());
    }

    #[test]
    fn validar_pasta_indexada_recusa_relativa_inexistente_cofre_e_repetida() {
        let raiz = tempfile::tempdir().unwrap();
        let cofre = raiz.path().join("Cofre");
        let projeto = raiz.path().join("Projeto");
        fs::create_dir_all(cofre.join("Sub")).unwrap();
        fs::create_dir_all(projeto.join("src")).unwrap();

        assert!(validar_pasta_indexada(Path::new("relativa"), &cofre, &[]).is_err());
        assert!(validar_pasta_indexada(&raiz.path().join("nada"), &cofre, &[]).is_err());
        assert!(validar_pasta_indexada(&cofre, &cofre, &[]).is_err());
        assert!(validar_pasta_indexada(&cofre.join("Sub"), &cofre, &[]).is_err());

        let com_barra = PathBuf::from(format!(
            "{}{}",
            projeto.display(),
            std::path::MAIN_SEPARATOR
        ));
        let aceita = validar_pasta_indexada(&com_barra, &cofre, &[]).unwrap();
        assert_eq!(aceita, projeto);
        let existentes = vec![aceita.clone()];
        assert!(validar_pasta_indexada(&projeto, &cofre, &existentes).is_err());
        assert!(validar_pasta_indexada(&projeto.join("src"), &cofre, &existentes).is_err());

        assert!(sem_pasta_indexada(&existentes, &com_barra).is_empty());
    }

    #[test]
    fn salvar_e_carregar_devolvem_a_mesma_config() {
        let pasta = tempfile::tempdir().unwrap();
        let config = config_de_teste(PathBuf::from("C:\\Users\\exemplo\\Cofre"));

        config.salvar(pasta.path()).unwrap();
        let lida = Config::carregar(pasta.path()).unwrap();

        assert_eq!(lida, Some(config));
    }

    #[test]
    fn config_antiga_sem_o_campo_sticky_usa_os_padroes() {
        let pasta = tempfile::tempdir().unwrap();
        let mut json = serde_json::to_value(config_de_teste(PathBuf::from(r"C:\Cofre"))).unwrap();
        json.as_object_mut().unwrap().remove("sticky");
        fs::write(
            pasta.path().join(pastas::ARQUIVO_CONFIG),
            serde_json::to_vec(&json).unwrap(),
        )
        .unwrap();

        let lida = Config::carregar(pasta.path()).unwrap().unwrap();

        assert_eq!(lida.sticky, ConfigSticky::default());
        assert_eq!(lida.sticky.pasta, "Sticky Notes");
        assert!(lida.sticky.fixar_padrao);
        assert!(lida.sticky.protecao_padrao);
        assert!(lida.sticky.restaurar_janelas);
        assert!(lida.sticky.abrir_foco_ao_iniciar);
        assert_eq!(lida.sticky.duracao_padrao_min, None);
        assert!(!lida.sticky.som_ao_zerar);
        assert!(lida.sticky.notificacao_ao_zerar);
        assert_eq!(
            lida.sticky.texto_notificacao,
            "Tempo esgotado: {tarefa} ({duracao})"
        );
    }

    #[test]
    fn sticky_parcial_completa_os_campos_que_faltam() {
        let sticky: ConfigSticky =
            serde_json::from_str(r#"{"pasta": "Notas Rápidas", "fixar_padrao": false}"#).unwrap();

        assert_eq!(sticky.pasta, "Notas Rápidas");
        assert!(!sticky.fixar_padrao);
        assert!(sticky.protecao_padrao);
        assert!(sticky.notificacao_ao_zerar);
    }

    #[test]
    fn config_sticky_antiga_sem_abrir_foco_ao_iniciar_assume_ligado() {
        // Config gravada antes da opção existir: o campo falta e o padrão é ligado.
        let antiga = r#"{
            "pasta": "Sticky Notes",
            "fixar_padrao": true,
            "protecao_padrao": true,
            "restaurar_janelas": false,
            "duracao_padrao_min": 25,
            "som_ao_zerar": false,
            "notificacao_ao_zerar": true,
            "texto_notificacao": "Acabou: {tarefa}"
        }"#;
        let sticky: ConfigSticky = serde_json::from_str(antiga).unwrap();

        assert!(sticky.abrir_foco_ao_iniciar);
        // O resto da config antiga é respeitado.
        assert!(!sticky.restaurar_janelas);
        assert_eq!(sticky.duracao_padrao_min, Some(25));

        // Desligado explicitamente continua desligado.
        let desligada: ConfigSticky =
            serde_json::from_str(r#"{"abrir_foco_ao_iniciar": false}"#).unwrap();
        assert!(!desligada.abrir_foco_ao_iniciar);
    }

    #[test]
    fn carregar_sem_arquivo_devolve_none() {
        let pasta = tempfile::tempdir().unwrap();

        let lida = Config::carregar(pasta.path()).unwrap();

        assert_eq!(lida, None);
    }

    #[test]
    fn carregar_json_invalido_devolve_config_invalida() {
        let pasta = tempfile::tempdir().unwrap();
        fs::write(pasta.path().join(pastas::ARQUIVO_CONFIG), "não é json").unwrap();

        let resultado = Config::carregar(pasta.path());

        assert!(matches!(resultado, Err(ErroNucleo::ConfigInvalida { .. })));
    }

    #[test]
    fn validar_porta_aceita_so_faixa_de_1024_a_65535() {
        assert!(matches!(
            validar_porta(80),
            Err(ErroNucleo::PortaInvalida(80))
        ));
        assert!(matches!(
            validar_porta(70000),
            Err(ErroNucleo::PortaInvalida(70000))
        ));
        assert!(matches!(
            validar_porta(1023),
            Err(ErroNucleo::PortaInvalida(1023))
        ));
        assert!(matches!(
            validar_porta(65536),
            Err(ErroNucleo::PortaInvalida(65536))
        ));
        assert_eq!(validar_porta(1024).unwrap(), 1024);
        assert_eq!(validar_porta(28457).unwrap(), 28457);
        assert_eq!(validar_porta(65535).unwrap(), 65535);
    }

    #[test]
    fn validar_pasta_cofre_de_pasta_inexistente_falha() {
        let pasta = tempfile::tempdir().unwrap();
        let inexistente = pasta.path().join("nao-existe");

        let resultado = validar_pasta_cofre(&inexistente);

        assert!(matches!(
            resultado,
            Err(ErroNucleo::PastaCofreInexistente(_))
        ));
    }

    #[test]
    fn inspecionar_pasta_sem_e_com_obsidian() {
        let pasta = tempfile::tempdir().unwrap();

        assert_eq!(
            inspecionar_pasta_cofre(pasta.path()),
            ValidacaoPasta {
                existe: true,
                tem_obsidian: false
            }
        );

        fs::create_dir(pasta.path().join(".obsidian")).unwrap();

        assert_eq!(
            inspecionar_pasta_cofre(pasta.path()),
            ValidacaoPasta {
                existe: true,
                tem_obsidian: true
            }
        );
    }

    #[test]
    fn inspecionar_pasta_inexistente() {
        let pasta = tempfile::tempdir().unwrap();
        let inexistente = pasta.path().join("nao-existe");

        assert_eq!(
            inspecionar_pasta_cofre(&inexistente),
            ValidacaoPasta {
                existe: false,
                tem_obsidian: false
            }
        );
    }

    #[test]
    fn inspecionar_pasta_projeto_verifica_existencia_diretorio_e_git() {
        let raiz = tempfile::tempdir().unwrap();
        let inexistente = raiz.path().join("nao-existe");
        assert_eq!(
            inspecionar_pasta_projeto(&inexistente),
            SituacaoPastaProjeto {
                caminho: inexistente.display().to_string(),
                existe: false,
                eh_diretorio: false,
                tem_git: false,
            }
        );

        let arquivo = raiz.path().join("arquivo.txt");
        fs::write(&arquivo, "oi").unwrap();
        assert_eq!(
            inspecionar_pasta_projeto(&arquivo),
            SituacaoPastaProjeto {
                caminho: arquivo.display().to_string(),
                existe: true,
                eh_diretorio: false,
                tem_git: false,
            }
        );

        let pasta_sem_git = raiz.path().join("sem-git");
        fs::create_dir(&pasta_sem_git).unwrap();
        assert_eq!(
            inspecionar_pasta_projeto(&pasta_sem_git),
            SituacaoPastaProjeto {
                caminho: pasta_sem_git.display().to_string(),
                existe: true,
                eh_diretorio: true,
                tem_git: false,
            }
        );

        let pasta_com_git = raiz.path().join("com-git");
        fs::create_dir_all(pasta_com_git.join(".git")).unwrap();
        assert_eq!(
            inspecionar_pasta_projeto(&pasta_com_git),
            SituacaoPastaProjeto {
                caminho: pasta_com_git.display().to_string(),
                existe: true,
                eh_diretorio: true,
                tem_git: true,
            }
        );
    }

    #[test]
    fn limite_resposta_respeita_o_piso() {
        assert_eq!(validar_limite_resposta(1_000).unwrap(), 1_000);
        assert_eq!(validar_limite_resposta(40_000).unwrap(), 40_000);
        for invalido in [0_u64, 1, 999] {
            let erro = validar_limite_resposta(invalido).unwrap_err();
            assert!(matches!(erro, ErroNucleo::LimiteRespostaInvalido(v) if v == invalido));
            assert!(erro.to_string().contains("1000"), "{erro}");
        }
    }

    #[test]
    fn limite_resposta_persiste_no_config() {
        let pasta = tempfile::tempdir().unwrap();
        let mut config = config_de_teste(pasta.path().to_path_buf());
        config.limite_resposta = 12_345;
        config.salvar(pasta.path()).unwrap();
        let lida = Config::carregar(pasta.path()).unwrap().unwrap();
        assert_eq!(lida.limite_resposta, 12_345);
    }

    #[test]
    fn config_antiga_carrega_com_padroes() {
        let pasta = tempfile::tempdir().unwrap();
        let antiga = serde_json::json!({
            "versao": 1,
            "pasta_cofre": pasta.path(),
            "porta": 28457,
            "senha_hash": "x",
            "retencao_dias": 90
        });
        std::fs::write(
            pasta.path().join(crate::pastas::ARQUIVO_CONFIG),
            serde_json::to_vec(&antiga).unwrap(),
        )
        .unwrap();
        let lida = Config::carregar(pasta.path()).unwrap().unwrap();
        assert_eq!(lida.limite_resposta, LIMITE_RESPOSTA_PADRAO);
        assert_eq!(lida.pastas_projeto, None);
        assert_eq!(lida.logs, ConfigLogs::default());
    }

    #[test]
    fn config_antiga_com_porta_plugin_carrega_ignorando_o_campo() {
        let pasta = tempfile::tempdir().unwrap();
        let antiga = serde_json::json!({
            "versao": 1,
            "pasta_cofre": pasta.path(),
            "porta": 28457,
            "senha_hash": "x",
            "retencao_dias": 90,
            "porta_plugin": 27150
        });
        std::fs::write(
            pasta.path().join(crate::pastas::ARQUIVO_CONFIG),
            serde_json::to_vec(&antiga).unwrap(),
        )
        .unwrap();
        let lida = Config::carregar(pasta.path()).unwrap().unwrap();
        assert_eq!(lida.porta, 28457);
        assert_eq!(lida.retencao_dias, 90);
    }

    #[test]
    fn config_logs_padrao_sem_campo() {
        let pasta = tempfile::tempdir().unwrap();
        let sem_logs = serde_json::json!({
            "versao": 1,
            "pasta_cofre": pasta.path(),
            "porta": 28457,
            "senha_hash": "x",
            "retencao_dias": 90
        });
        std::fs::write(
            pasta.path().join(crate::pastas::ARQUIVO_CONFIG),
            serde_json::to_vec(&sem_logs).unwrap(),
        )
        .unwrap();
        let lida = Config::carregar(pasta.path()).unwrap().unwrap();
        assert_eq!(lida.logs, ConfigLogs::default());
        assert_eq!(lida.logs.modo, ModoLogs::Ativo);
        assert!(lida.logs.observar_arquivos);
        assert_eq!(lida.logs.debounce_segundos, 4);
        assert!(lida.logs.pastas_acompanhadas.is_empty());
        assert_eq!(lida.logs.raiz_projetos, "Projetos");
        assert_eq!(lida.logs.pasta_logs_projeto, "Logs");
        assert_eq!(lida.logs.pasta_claude, None);
        assert_eq!(lida.logs.reconciliar_ultimos_dias, 7);
    }

    #[test]
    fn config_logs_ida_e_volta() {
        let pasta = tempfile::tempdir().unwrap();
        let mut config = config_de_teste(PathBuf::from("C:\\Users\\exemplo\\Cofre"));
        config.logs = ConfigLogs {
            modo: ModoLogs::Observar,
            observar_arquivos: false,
            debounce_segundos: 10,
            pastas_acompanhadas: vec![PathBuf::from("C:\\extra\\logs")],
            raiz_projetos: "MeusProjetos".to_string(),
            pasta_logs_projeto: "Sessoes".to_string(),
            pasta_claude: Some(PathBuf::from("C:\\claude")),
            reconciliar_ultimos_dias: 14,
        };

        config.salvar(pasta.path()).unwrap();
        let lida = Config::carregar(pasta.path()).unwrap().unwrap();

        assert_eq!(lida, config);
        assert_eq!(lida.logs.modo, ModoLogs::Observar);
        assert!(!lida.logs.observar_arquivos);
        assert_eq!(lida.logs.debounce_segundos, 10);
        assert_eq!(
            lida.logs.pastas_acompanhadas,
            vec![PathBuf::from("C:\\extra\\logs")]
        );
        assert_eq!(lida.logs.raiz_projetos, "MeusProjetos");
        assert_eq!(lida.logs.pasta_logs_projeto, "Sessoes");
        assert_eq!(lida.logs.pasta_claude, Some(PathBuf::from("C:\\claude")));
        assert_eq!(lida.logs.reconciliar_ultimos_dias, 14);
    }

    #[test]
    fn config_com_a_chave_antiga_plugins_filhos_ainda_carrega() {
        // O config.json de quem usou o M4 ainda traz `plugins_filhos`: a chave é ignorada
        // ao carregar e some do arquivo no próximo salvamento.
        let pasta = tempfile::tempdir().unwrap();
        let com_chave_antiga = serde_json::json!({
            "versao": 1,
            "pasta_cofre": pasta.path(),
            "porta": 28457,
            "senha_hash": "x",
            "retencao_dias": 90,
            "plugins_filhos": {
                "node": "C:\\node\\node.exe",
                "plugins": {
                    "ai-git-tools": { "script": "C:\\plugins\\git\\main.cjs", "ativo": true },
                    "telegram-ai-gateway": { "script": "C:\\plugins\\telegram\\main.cjs", "ativo": false }
                }
            }
        });
        fs::write(
            pasta.path().join(pastas::ARQUIVO_CONFIG),
            serde_json::to_vec(&com_chave_antiga).unwrap(),
        )
        .unwrap();

        let lida = Config::carregar(pasta.path()).unwrap().unwrap();
        assert_eq!(lida.porta, 28457);
        assert_eq!(lida.retencao_dias, 90);

        lida.salvar(pasta.path()).unwrap();
        let gravado = fs::read_to_string(pasta.path().join(pastas::ARQUIVO_CONFIG)).unwrap();
        assert!(!gravado.contains("plugins_filhos"));
        assert_eq!(Config::carregar(pasta.path()).unwrap(), Some(lida));
    }

    #[test]
    fn pastas_automaticas_acham_so_as_com_git_e_ignoram_o_cofre() {
        let mae = tempfile::tempdir().unwrap();
        let cofre = mae.path().join("Cofre");
        fs::create_dir_all(cofre.join(".git")).unwrap();
        let beta = mae.path().join("beta");
        fs::create_dir_all(beta.join(".git")).unwrap();
        // Arquivo .git (worktree) também conta.
        let alfa = mae.path().join("alfa");
        fs::create_dir_all(&alfa).unwrap();
        fs::write(alfa.join(".git"), "gitdir: ../x").unwrap();
        fs::create_dir_all(mae.path().join("sem-git")).unwrap();

        let achadas = pastas_projeto_automaticas(&cofre);

        assert_eq!(achadas, vec![alfa, beta]);
    }

    #[test]
    fn pastas_automaticas_olham_um_nivel_abaixo_das_pastas_sem_git() {
        let mae = tempfile::tempdir().unwrap();
        // O cofre não é varrido por dentro, mesmo sem .git.
        let cofre = mae.path().join("Cofre");
        fs::create_dir_all(cofre.join("equipe").join(".git")).unwrap();
        let aninhado = mae.path().join("Cliente").join("app");
        fs::create_dir_all(aninhado.join(".git")).unwrap();
        // Dentro de um repositório não desce.
        let repo = mae.path().join("repo");
        fs::create_dir_all(repo.join(".git")).unwrap();
        fs::create_dir_all(repo.join("modulo").join(".git")).unwrap();
        // Dois níveis abaixo, ocultas e node_modules ficam de fora.
        for fora in [
            mae.path().join("a").join("b").join("fundo"),
            mae.path().join("Cliente").join(".oculta"),
            mae.path().join("Cliente").join("node_modules"),
            mae.path().join(".config").join("plugin"),
        ] {
            fs::create_dir_all(fora.join(".git")).unwrap();
        }

        let achadas = pastas_projeto_automaticas(&cofre);

        assert_eq!(achadas, vec![aninhado, repo]);
    }

    #[test]
    fn pastas_efetivas_usam_a_lista_ou_as_automaticas() {
        let mae = tempfile::tempdir().unwrap();
        let cofre = mae.path().join("Cofre");
        fs::create_dir_all(&cofre).unwrap();
        let proj = mae.path().join("proj");
        fs::create_dir_all(proj.join(".git")).unwrap();

        let mut config = config_de_teste(cofre);
        assert_eq!(config.pastas_projeto_efetivas(), vec![proj]);

        config.pastas_projeto = Some(vec![PathBuf::from("X:\\outra")]);
        assert_eq!(
            config.pastas_projeto_efetivas(),
            vec![PathBuf::from("X:\\outra")]
        );
    }

    #[test]
    fn config_scripts_padrao_sem_campo() {
        let pasta = tempfile::tempdir().unwrap();
        let config_antigo = serde_json::json!({
            "versao": 1,
            "pasta_cofre": "C:\\Cofre",
            "porta": PORTA_PADRAO,
            "senha_hash": "hash",
            "retencao_dias": 90
        });
        fs::write(
            pasta.path().join(crate::pastas::ARQUIVO_CONFIG),
            serde_json::to_string(&config_antigo).unwrap(),
        )
        .unwrap();

        let lida = Config::carregar(pasta.path()).unwrap().unwrap();
        assert_eq!(lida.scripts, ConfigScripts::default());
        assert!(lida.scripts.restricoes_ligadas);
    }

    #[test]
    fn config_scripts_ida_e_volta() {
        let pasta = tempfile::tempdir().unwrap();
        let mut config = config_de_teste(PathBuf::from("C:\\Users\\exemplo\\Cofre"));
        config.scripts = ConfigScripts {
            restricoes_ligadas: false,
            pastas_permitidas: vec!["scripts".to_string()],
            timeout_maximo_segundos: 60,
            interpretadores: BTreeMap::from([("python".to_string(), "python3".to_string())]),
            skills_automaticas: false,
            perfil_ativo: false,
            perfil_pasta: "Meu Perfil".to_string(),
            perfil_moc: "MOC".to_string(),
            perfil_excluir: vec!["Segredo".to_string()],
            perfil_limite_caracteres: 10_000,
            debounce_segundos: 10,
            importou_do_plugin: true,
        };

        config.salvar(pasta.path()).unwrap();
        let lida = Config::carregar(pasta.path()).unwrap().unwrap();

        assert_eq!(lida, config);
    }

    #[test]
    fn config_kanban_templates_padrao_sem_campo() {
        let pasta = tempfile::tempdir().unwrap();
        let sem_kanban_templates = serde_json::json!({
            "versao": 1,
            "pasta_cofre": "C:\\Cofre",
            "porta": PORTA_PADRAO,
            "senha_hash": "hash",
            "retencao_dias": 90
        });
        fs::write(
            pasta.path().join(crate::pastas::ARQUIVO_CONFIG),
            serde_json::to_string(&sem_kanban_templates).unwrap(),
        )
        .unwrap();

        let lida = Config::carregar(pasta.path()).unwrap().unwrap();
        assert_eq!(lida.kanban, ConfigKanban::default());
        assert_eq!(lida.templates, ConfigTemplates::default());
        assert_eq!(lida.kanban.pasta_dos_cards, None);
        assert_eq!(lida.kanban.usuario_ativo, None);
        assert!(lida.kanban.ler_dados_do_plugin);
        assert_eq!(lida.templates.pasta_dos_moldes, None);
        assert_eq!(lida.templates.regra_de_colisao, None);
        assert_eq!(lida.templates.pastas_de_imagem, None);
        assert_eq!(lida.templates.limite_base64_mb, None);
        assert_eq!(lida.templates.links_markdown_classicos, None);
        assert_eq!(lida.templates.formato_data_padrao, None);
        assert_eq!(lida.templates.idioma_datas, None);
        assert!(lida.templates.ler_dados_do_plugin);
    }

    #[test]
    fn config_templates_antiga_sem_campos_de_data() {
        let pasta = tempfile::tempdir().unwrap();
        let antiga = serde_json::json!({
            "versao": 1,
            "pasta_cofre": "C:\\Cofre",
            "porta": PORTA_PADRAO,
            "senha_hash": "hash",
            "retencao_dias": 90,
            "templates": {
                "pasta_dos_moldes": "Moldes",
                "regra_de_colisao": "error",
                "ler_dados_do_plugin": false
            }
        });
        fs::write(
            pasta.path().join(crate::pastas::ARQUIVO_CONFIG),
            serde_json::to_string(&antiga).unwrap(),
        )
        .unwrap();

        let lida = Config::carregar(pasta.path()).unwrap().unwrap();
        assert_eq!(lida.templates.pasta_dos_moldes.as_deref(), Some("Moldes"));
        assert_eq!(lida.templates.regra_de_colisao.as_deref(), Some("error"));
        assert!(!lida.templates.ler_dados_do_plugin);
        assert_eq!(lida.templates.formato_data_padrao, None);
        assert_eq!(lida.templates.idioma_datas, None);
    }

    #[test]
    fn config_kanban_templates_ida_e_volta() {
        let pasta = tempfile::tempdir().unwrap();
        let mut config = config_de_teste(PathBuf::from("C:\\Users\\exemplo\\Cofre"));
        config.kanban = ConfigKanban {
            pasta_dos_cards: Some("Quadros/{{boardName}}".to_string()),
            usuario_ativo: Some("Matheus".to_string()),
            ler_dados_do_plugin: false,
            prompt_agente_ticket: Some("Faça o ticket {chave}.".to_string()),
            prompt_agente_coluna: None,
            prompt_agente_board: Some("Faça o board {board}.".to_string()),
        };
        config.templates = ConfigTemplates {
            pasta_dos_moldes: Some("Moldes".to_string()),
            regra_de_colisao: Some("overwrite".to_string()),
            pastas_de_imagem: Some(vec!["Anexos".to_string(), "Imagens".to_string()]),
            limite_base64_mb: Some(4.5),
            links_markdown_classicos: Some(true),
            formato_data_padrao: Some("dddd, D [de] MMMM [de] YYYY".to_string()),
            idioma_datas: Some("en".to_string()),
            ler_dados_do_plugin: false,
        };

        config.salvar(pasta.path()).unwrap();
        let lida = Config::carregar(pasta.path()).unwrap().unwrap();

        assert_eq!(lida, config);
        assert_eq!(
            lida.kanban.pasta_dos_cards.as_deref(),
            Some("Quadros/{{boardName}}")
        );
        assert_eq!(lida.kanban.usuario_ativo.as_deref(), Some("Matheus"));
        assert!(!lida.kanban.ler_dados_do_plugin);
        assert_eq!(lida.templates.pasta_dos_moldes.as_deref(), Some("Moldes"));
        assert_eq!(
            lida.templates.regra_de_colisao.as_deref(),
            Some("overwrite")
        );
        assert_eq!(
            lida.templates.pastas_de_imagem,
            Some(vec!["Anexos".to_string(), "Imagens".to_string()])
        );
        assert_eq!(lida.templates.limite_base64_mb, Some(4.5));
        assert_eq!(lida.templates.links_markdown_classicos, Some(true));
        assert_eq!(
            lida.templates.formato_data_padrao.as_deref(),
            Some("dddd, D [de] MMMM [de] YYYY")
        );
        assert_eq!(lida.templates.idioma_datas.as_deref(), Some("en"));
        assert!(!lida.templates.ler_dados_do_plugin);
    }

    #[test]
    fn config_animacoes_padrao_e_ida_e_volta() {
        let pasta = tempfile::tempdir().unwrap();
        let antiga = serde_json::json!({
            "versao": 1,
            "pasta_cofre": pasta.path(),
            "porta": 28457,
            "senha_hash": "x",
            "retencao_dias": 90
        });
        std::fs::write(
            pasta.path().join(crate::pastas::ARQUIVO_CONFIG),
            serde_json::to_vec(&antiga).unwrap(),
        )
        .unwrap();
        let lida = Config::carregar(pasta.path()).unwrap().unwrap();
        assert_eq!(lida.animacoes, ConfigAnimacoes::default());
        assert!(lida.animacoes.global);
        assert!(lida.animacoes.kanban);
        assert!(lida.animacoes.busca);
        assert!(lida.animacoes.notas);
        assert!(lida.animacoes.tool_kanban);
        assert!(lida.animacoes.api);
        assert!(lida.animacoes.scripts);
        assert!(lida.animacoes.outras_tools);

        let mut config = config_de_teste(PathBuf::from("C:\\Users\\exemplo\\Cofre"));
        config.animacoes = ConfigAnimacoes {
            global: true,
            kanban: false,
            busca: true,
            notas: false,
            tool_kanban: true,
            api: false,
            scripts: true,
            outras_tools: false,
        };
        config.salvar(pasta.path()).unwrap();
        let salva = Config::carregar(pasta.path()).unwrap().unwrap();
        assert_eq!(salva.animacoes, config.animacoes);
    }

    #[test]
    fn caminhos_cofre_padrao_e_validacao_customizada() {
        let pasta = tempfile::tempdir().unwrap();
        let padrao = ConfigCaminhosCofre::default();
        assert_eq!(padrao.projetos, "Projetos");
        assert_eq!(padrao.logs, "Knowledge/Logs");
        assert_eq!(padrao.anexos, "Anexos");
        assert_eq!(padrao.perfil_pasta, "Sobre mim");
        assert_eq!(padrao.perfil_moc, "MOC - Sobre mim");
        assert_eq!(
            padrao.prefixos_jira,
            "MCP/Jira Instance Access/Prefixos de Projetos Jira.md"
        );

        // Config antiga sem o campo `caminhos` recebe os padrões intactos.
        let mut config = config_de_teste(pasta.path().join("cofre"));
        let mut valor = serde_json::to_value(&config).unwrap();
        valor.as_object_mut().unwrap().remove("caminhos");
        let antiga: Config = serde_json::from_value(valor).unwrap();
        assert_eq!(antiga.caminhos, padrao);

        // Estrutura customizada com barra invertida normaliza e persiste.
        let custom = ConfigCaminhosCofre {
            projetos: "Trabalho\\Projetos/".to_string(),
            logs: "Diario/Sessoes".to_string(),
            anexos: "Midia/Anexos".to_string(),
            perfil_pasta: "Perfil".to_string(),
            perfil_moc: "Indice Perfil".to_string(),
            prefixos_jira: "Integracoes/Jira.md".to_string(),
        }
        .validar_e_normalizar()
        .unwrap();
        assert_eq!(custom.projetos, "Trabalho/Projetos");
        config.caminhos = custom.clone();
        config.salvar(pasta.path()).unwrap();
        let lida = Config::carregar(pasta.path()).unwrap().unwrap();
        assert_eq!(lida.caminhos, custom);

        // Rejeita `..`, vazio e absoluto.
        assert!(validar_caminho_relativo_cofre("Pasta", "").is_err());
        assert!(validar_caminho_relativo_cofre("Pasta", "../fora").is_err());
        assert!(validar_caminho_relativo_cofre("Pasta", "C:\\Absoluto").is_err());
        assert!(validar_caminho_relativo_cofre("Pasta", "/raiz").is_err());
    }

    #[test]
    fn validar_config_logs_aceita_padrao() {
        let mut cfg = ConfigLogs::default();
        assert!(validar_config_logs(&cfg).is_ok());

        let temp = tempfile::tempdir().unwrap();
        let extra = temp.path().join("extra");
        let claude = temp.path().join("claude");
        std::fs::create_dir_all(&extra).expect("criar pasta extra");
        std::fs::create_dir_all(&claude).expect("criar pasta claude");

        cfg.debounce_segundos = 300;
        cfg.reconciliar_ultimos_dias = 365;
        cfg.pastas_acompanhadas = vec![extra];
        cfg.pasta_claude = Some(claude);
        assert!(validar_config_logs(&cfg).is_ok());
    }

    #[test]
    fn validar_config_logs_recusa_debounce_alto() {
        let mut cfg = ConfigLogs {
            debounce_segundos: 500,
            ..Default::default()
        };
        assert!(validar_config_logs(&cfg).is_err());

        cfg.debounce_segundos = 301;
        assert!(validar_config_logs(&cfg).is_err());

        cfg.debounce_segundos = 4;
        cfg.reconciliar_ultimos_dias = 0;
        assert!(validar_config_logs(&cfg).is_err());

        cfg.reconciliar_ultimos_dias = 366;
        assert!(validar_config_logs(&cfg).is_err());
    }

    #[test]
    fn validar_config_logs_recusa_pasta_inexistente() {
        let temp = tempfile::tempdir().unwrap();
        let inexistente = temp.path().join("nao-existe");

        let cfg = ConfigLogs {
            pastas_acompanhadas: vec![inexistente.clone()],
            ..Default::default()
        };
        assert!(validar_config_logs(&cfg).is_err());

        let cfg_claude = ConfigLogs {
            pasta_claude: Some(inexistente),
            ..Default::default()
        };
        assert!(validar_config_logs(&cfg_claude).is_err());
    }

    #[test]
    fn validar_config_logs_recusa_nome_com_barra() {
        for invalido in ["a\\b", "../fora", "C:pasta", "  "] {
            let cfg_raiz = ConfigLogs {
                raiz_projetos: invalido.to_string(),
                ..Default::default()
            };
            assert!(
                validar_config_logs(&cfg_raiz).is_err(),
                "raiz_projetos deveria falhar para {invalido:?}"
            );

            let cfg_logs = ConfigLogs {
                pasta_logs_projeto: invalido.to_string(),
                ..Default::default()
            };
            assert!(
                validar_config_logs(&cfg_logs).is_err(),
                "pasta_logs_projeto deveria falhar para {invalido:?}"
            );
        }
    }

    #[test]
    fn validar_config_scripts_aceita_padrao() {
        let mut cfg = ConfigScripts::default();
        assert!(validar_config_scripts(&cfg).is_ok());

        let temp = tempfile::tempdir().unwrap();
        let exe = temp.path().join("python-falso.exe");
        std::fs::write(&exe, b"bin").expect("criar exe falso");

        cfg.pastas_permitidas = vec!["scripts".to_string(), "Knowledge/Scripts".to_string()];
        cfg.timeout_maximo_segundos = 3600;
        cfg.debounce_segundos = 300;
        cfg.perfil_limite_caracteres = 200_000;
        cfg.interpretadores
            .insert("python".to_string(), exe.display().to_string());
        assert!(validar_config_scripts(&cfg).is_ok());
    }

    #[test]
    fn validar_config_scripts_recusa_timeout_zero() {
        let cfg_zero = ConfigScripts {
            timeout_maximo_segundos: 0,
            ..Default::default()
        };
        assert!(validar_config_scripts(&cfg_zero).is_err());

        let cfg_alto = ConfigScripts {
            timeout_maximo_segundos: 3601,
            ..Default::default()
        };
        assert!(validar_config_scripts(&cfg_alto).is_err());
    }

    #[test]
    fn validar_config_scripts_recusa_pasta_com_ponto_ponto() {
        for invalida in ["../fora", "scripts/../fora", "a\\..\\b"] {
            let cfg = ConfigScripts {
                pastas_permitidas: vec![invalida.to_string()],
                ..Default::default()
            };
            assert!(
                validar_config_scripts(&cfg).is_err(),
                "pasta_permitida deveria falhar para {invalida:?}"
            );
        }
    }

    #[test]
    fn validar_config_scripts_recusa_pasta_absoluta() {
        for invalida in [
            "C:\\Windows",
            "C:/Windows",
            "/etc",
            "\\servidor\\pasta",
            "C:pasta",
        ] {
            let cfg = ConfigScripts {
                pastas_permitidas: vec![invalida.to_string()],
                ..Default::default()
            };
            assert!(
                validar_config_scripts(&cfg).is_err(),
                "pasta_permitida deveria falhar para {invalida:?}"
            );
        }
    }

    #[test]
    fn validar_config_scripts_recusa_interpretador_inexistente() {
        let temp = tempfile::tempdir().unwrap();
        let inexistente = temp.path().join("nao-existe.exe");

        let mut cfg = ConfigScripts::default();
        cfg.interpretadores
            .insert("python".to_string(), inexistente.display().to_string());
        assert!(validar_config_scripts(&cfg).is_err());
    }

    #[test]
    fn validar_config_scripts_recusa_chave_de_interpretador_invalida() {
        let temp = tempfile::tempdir().unwrap();
        let exe = temp.path().join("ruby.exe");
        std::fs::write(&exe, b"bin").expect("criar exe");

        let mut cfg = ConfigScripts::default();
        cfg.interpretadores
            .insert("ruby".to_string(), exe.display().to_string());
        assert!(validar_config_scripts(&cfg).is_err());
    }

    #[test]
    fn validar_config_templates_recusa_valores_invalidos() {
        assert!(validar_config_templates(&ConfigTemplates::default()).is_ok());

        let valido = ConfigTemplates {
            pasta_dos_moldes: Some("Templates/AI".to_string()),
            regra_de_colisao: Some("incremental".to_string()),
            pastas_de_imagem: Some(vec!["{tmpdir}".to_string(), "{tmpdir}/claude".to_string()]),
            limite_base64_mb: Some(2.0),
            links_markdown_classicos: Some(false),
            formato_data_padrao: Some("DD/MM/YYYY".to_string()),
            idioma_datas: Some("en".to_string()),
            ler_dados_do_plugin: true,
        };
        assert!(validar_config_templates(&valido).is_ok());

        assert!(validar_config_templates(&ConfigTemplates {
            idioma_datas: Some("pt-BR".to_string()),
            ..ConfigTemplates::default()
        })
        .is_ok());
        for formato_invalido in ["", "   ", "\t\n"] {
            assert_eq!(
                validar_config_templates(&ConfigTemplates {
                    formato_data_padrao: Some(formato_invalido.to_string()),
                    ..ConfigTemplates::default()
                }),
                Err("O formato de data padrão não pode ficar vazio.".to_string()),
                "formato_data_padrao={formato_invalido:?} deveria falhar"
            );
        }
        for idioma_invalido in ["", "   ", "es", "fr", "de"] {
            assert_eq!(
                validar_config_templates(&ConfigTemplates {
                    idioma_datas: Some(idioma_invalido.to_string()),
                    ..ConfigTemplates::default()
                }),
                Err("O idioma das datas precisa ser pt-BR ou en.".to_string()),
                "idioma_datas={idioma_invalido:?} deveria falhar"
            );
        }

        for regra in ["overwrite", "error"] {
            assert!(validar_config_templates(&ConfigTemplates {
                regra_de_colisao: Some(regra.to_string()),
                ..ConfigTemplates::default()
            })
            .is_ok());
        }
        for limite in [0.1, 50.0] {
            assert!(validar_config_templates(&ConfigTemplates {
                limite_base64_mb: Some(limite),
                ..ConfigTemplates::default()
            })
            .is_ok());
        }

        for limite_invalido in [0.0, -1.0, 0.09, 50.1, 51.0, f64::NAN, f64::INFINITY] {
            assert!(
                validar_config_templates(&ConfigTemplates {
                    limite_base64_mb: Some(limite_invalido),
                    ..ConfigTemplates::default()
                })
                .is_err(),
                "limite_base64_mb={limite_invalido} deveria falhar"
            );
        }

        for regra_invalida in ["", "append", "invalida"] {
            assert!(
                validar_config_templates(&ConfigTemplates {
                    regra_de_colisao: Some(regra_invalida.to_string()),
                    ..ConfigTemplates::default()
                })
                .is_err(),
                "regra={regra_invalida:?} deveria falhar"
            );
        }

        for pasta_invalida in [
            "",
            "   ",
            "../fora",
            "Moldes/../fora",
            "/Moldes",
            "\\Moldes",
            "C:\\Moldes",
        ] {
            assert!(
                validar_config_templates(&ConfigTemplates {
                    pasta_dos_moldes: Some(pasta_invalida.to_string()),
                    ..ConfigTemplates::default()
                })
                .is_err(),
                "pasta_dos_moldes={pasta_invalida:?} deveria falhar"
            );
        }

        assert!(validar_config_templates(&ConfigTemplates {
            pastas_de_imagem: Some(vec!["{tmpdir}".to_string(), "  ".to_string()]),
            ..ConfigTemplates::default()
        })
        .is_err());
    }

    #[test]
    fn validar_config_kanban_recusa_vazios() {
        assert!(validar_config_kanban(&ConfigKanban::default()).is_ok());
        assert!(validar_config_kanban(&ConfigKanban {
            pasta_dos_cards: Some("Cards/{{boardName}}".to_string()),
            usuario_ativo: Some("João Silva".to_string()),
            ler_dados_do_plugin: false,
            prompt_agente_ticket: Some("Faça o ticket {chave}.".to_string()),
            ..ConfigKanban::default()
        })
        .is_ok());

        for invalido in [
            String::new(),
            "   ".to_string(),
            "x".repeat(LIMITE_PROMPT_AGENTE + 1),
        ] {
            assert!(
                validar_config_kanban(&ConfigKanban {
                    prompt_agente_coluna: Some(invalido.clone()),
                    ..ConfigKanban::default()
                })
                .is_err(),
                "prompt_agente_coluna de {} caracteres deveria falhar",
                invalido.chars().count()
            );
        }

        for invalida in [
            "",
            "   ",
            "../fora",
            "/absoluta",
            "a\\b",
            "C:cards",
            "cards*?",
        ] {
            assert!(
                validar_config_kanban(&ConfigKanban {
                    pasta_dos_cards: Some(invalida.to_string()),
                    ..ConfigKanban::default()
                })
                .is_err(),
                "pasta_dos_cards={invalida:?} deveria falhar"
            );
        }

        for invalido in ["", "   ", "../fora", "a/b", "a\\b", "C:nome", "nome:1"] {
            assert!(
                validar_config_kanban(&ConfigKanban {
                    usuario_ativo: Some(invalido.to_string()),
                    ..ConfigKanban::default()
                })
                .is_err(),
                "usuario_ativo={invalido:?} deveria falhar"
            );
        }
    }
}
