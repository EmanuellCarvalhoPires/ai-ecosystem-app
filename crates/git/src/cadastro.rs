//! Cadastro de repositórios Git do app (AIE-229): persistência atômica em
//! `repositorios-git.json`, inicialização com `.gitignore` de credenciais, clone com askpass,
//! inspeção de pasta existente e verificação de acesso por `git ls-remote`.

use std::fs;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use ai_ecosystem_core::pastas::gravar_atomico;
use ai_ecosystem_core::segredos::CofreSegredos;
use chrono::Utc;
use serde::{Deserialize, Serialize};
use uuid::Uuid;

use crate::credencial::{mascarar_credenciais, resolver_credencial_cofre};
use crate::erros::{ErroGit, ResultadoGit};
use crate::executor::{ExecutorGit, OpcoesGit, TEMPO_LIMITE_CLONE};
use crate::guardas::validar_nome_ref_sintaxe;
use crate::repositorios::{
    analisar_url_remota, chave_caminho, esta_dentro, ler_remoto, limpar_caminho_canonico,
    IdProvedor,
};
use url::Url;

/// Nome do arquivo de cadastro dentro da pasta de dados do app.
pub const ARQUIVO_REPOSITORIOS_GIT: &str = "repositorios-git.json";

/// Modelo padrão de mensagem de commit para repositórios cadastrados.
pub const MODELO_MENSAGEM_PADRAO: &str = "Sync {{repositorio}} — {{data}} ({{arquivos}})";

/// Bloco de exclusões de credenciais gravado no `.gitignore` ao iniciar um repositório.
pub const GITIGNORE_CREDENCIAIS: &str = "\
# Credenciais e segredos (nunca versionar)
segredos.enc
.env
.env.*
*.pem
*.key
*.p12
*.pfx
id_rsa
id_rsa.*
id_ed25519
id_ed25519.*
.npmrc
.ssh/
.deploy-target
";

/// Provedor configurado no cadastro de um repositório.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "lowercase")]
pub enum ProvedorRepo {
    Github,
    Bitbucket,
    #[default]
    Outro,
}

impl From<IdProvedor> for ProvedorRepo {
    fn from(value: IdProvedor) -> Self {
        match value {
            IdProvedor::Github => Self::Github,
            IdProvedor::Bitbucket => Self::Bitbucket,
        }
    }
}

/// Estratégia de pull por repositório (ADR 0009).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
pub enum EstrategiaPull {
    #[default]
    #[serde(rename = "merge")]
    Merge,
    #[serde(rename = "rebase")]
    Rebase,
    #[serde(rename = "ff-only")]
    FfOnly,
}

impl EstrategiaPull {
    pub fn flag_git(self) -> &'static str {
        match self {
            Self::Merge => "--no-rebase",
            Self::Rebase => "--rebase",
            Self::FfOnly => "--ff-only",
        }
    }

    pub fn rotulo(self) -> &'static str {
        match self {
            Self::Merge => "Juntar (merge)",
            Self::Rebase => "Reaplicar por cima (rebase)",
            Self::FfOnly => "Só avançar (ff-only)",
        }
    }
}

/// Modo de disparo do sync automático.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum ModoSync {
    #[default]
    Intervalo,
    AposEdicao,
}

/// Motivo de pausa do sync automático.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PausadoPor {
    Conflito,
}

fn verdadeiro() -> bool {
    true
}

fn minutos_padrao() -> u32 {
    5
}

fn remoto_padrao() -> String {
    "origin".to_string()
}

fn modelo_mensagem_padrao() -> String {
    MODELO_MENSAGEM_PADRAO.to_string()
}

/// Configuração do sync automático de um repositório (seção 6.1).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ConfigSyncRepo {
    #[serde(default)]
    pub ativo: bool,
    #[serde(default)]
    pub modo: ModoSync,
    #[serde(default = "minutos_padrao")]
    pub minutos: u32,
    #[serde(default)]
    pub pull_ao_abrir: bool,
    #[serde(default = "verdadeiro")]
    pub fazer_pull: bool,
    #[serde(default = "verdadeiro")]
    pub fazer_push: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ativado_em: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub confirmacao: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub pausado_por: Option<PausadoPor>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ultima_rodada_em: Option<String>,
}

impl Default for ConfigSyncRepo {
    fn default() -> Self {
        Self {
            ativo: false,
            modo: ModoSync::Intervalo,
            minutos: minutos_padrao(),
            pull_ao_abrir: false,
            fazer_pull: true,
            fazer_push: true,
            ativado_em: None,
            confirmacao: None,
            pausado_por: None,
            ultima_rodada_em: None,
        }
    }
}

/// Modo de filtro de caminhos do sync automático.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "lowercase")]
pub enum ModoFiltro {
    #[default]
    Excluir,
    Incluir,
}

/// Filtros glob de inclusão/exclusão do sync automático.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
pub struct FiltrosSyncRepo {
    #[serde(default)]
    pub modo: ModoFiltro,
    #[serde(default)]
    pub globs: Vec<String>,
}

/// Opções de exibição do editor para blame (compatibilidade com seção 6.1 / fatia 6).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct OpcoesBlameEditor {
    #[serde(default)]
    pub ativo: bool,
    #[serde(default = "verdadeiro")]
    pub mostrar_autor: bool,
    #[serde(default = "verdadeiro")]
    pub mostrar_data: bool,
    #[serde(default)]
    pub mostrar_hash: bool,
    #[serde(default = "verdadeiro")]
    pub cores_por_idade: bool,
    #[serde(default = "idade_maxima_padrao")]
    pub idade_maxima_dias: u32,
}

fn idade_maxima_padrao() -> u32 {
    365
}

impl Default for OpcoesBlameEditor {
    fn default() -> Self {
        Self {
            ativo: false,
            mostrar_autor: true,
            mostrar_data: true,
            mostrar_hash: false,
            cores_por_idade: true,
            idade_maxima_dias: idade_maxima_padrao(),
        }
    }
}

/// Opções de marcas na margem do editor (compatibilidade com seção 6.1 / fatia 6).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct OpcoesMarcasEditor {
    #[serde(default = "verdadeiro")]
    pub ativo: bool,
}

impl Default for OpcoesMarcasEditor {
    fn default() -> Self {
        Self { ativo: true }
    }
}

/// Repositório cadastrado pelo usuário no app (seção 6.1 de Dados e Contratos).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RepositorioCadastrado {
    pub id: String,
    pub nome: String,
    pub pasta: String,
    #[serde(default)]
    pub limitar_a_pasta: bool,
    #[serde(default = "remoto_padrao")]
    pub remoto: String,
    #[serde(default)]
    pub provedor: ProvedorRepo,
    /// Nome da secret no Environment Keys (nunca o valor); `None` = credenciais do `git` do PC.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub secret: Option<String>,
    #[serde(default)]
    pub branch: String,
    #[serde(default)]
    pub estrategia_pull: EstrategiaPull,
    #[serde(default = "verdadeiro")]
    pub preparar_tudo_se_vazio: bool,
    #[serde(default)]
    pub sync: ConfigSyncRepo,
    #[serde(default)]
    pub filtros: FiltrosSyncRepo,
    #[serde(default = "modelo_mensagem_padrao")]
    pub modelo_mensagem: String,
    #[serde(default)]
    pub submodulos: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub acesso_conferido_em: Option<String>,
    #[serde(default)]
    pub blame: OpcoesBlameEditor,
    #[serde(default)]
    pub marcas: OpcoesMarcasEditor,
}

impl RepositorioCadastrado {
    /// Cria um novo cadastro com padrões seguros (sync desligado).
    pub fn novo(nome: String, pasta: String) -> Self {
        Self {
            id: Uuid::new_v4().to_string(),
            nome,
            pasta,
            limitar_a_pasta: false,
            remoto: remoto_padrao(),
            provedor: ProvedorRepo::Outro,
            secret: None,
            branch: "main".to_string(),
            estrategia_pull: EstrategiaPull::Merge,
            preparar_tudo_se_vazio: true,
            sync: ConfigSyncRepo::default(),
            filtros: FiltrosSyncRepo::default(),
            modelo_mensagem: modelo_mensagem_padrao(),
            submodulos: false,
            acesso_conferido_em: None,
            blame: OpcoesBlameEditor::default(),
            marcas: OpcoesMarcasEditor::default(),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
struct ArquivoCadastro {
    #[serde(default = "versao_cadastro")]
    versao: u32,
    #[serde(default)]
    repositorios: Vec<RepositorioCadastrado>,
}

fn versao_cadastro() -> u32 {
    1
}

/// Caminho completo do arquivo `repositorios-git.json` na pasta de dados.
pub fn caminho_cadastro(pasta_dados: &Path) -> PathBuf {
    pasta_dados.join(ARQUIVO_REPOSITORIOS_GIT)
}

/// Lê a lista de repositórios cadastrados. Se o arquivo não existir, devolve lista vazia.
pub fn carregar_cadastro(pasta_dados: &Path) -> ResultadoGit<Vec<RepositorioCadastrado>> {
    let caminho = caminho_cadastro(pasta_dados);
    if !caminho.exists() {
        return Ok(Vec::new());
    }
    let texto = fs::read_to_string(&caminho).map_err(|e| {
        ErroGit::git_falhou(format!("Falha ao ler o cadastro de repositórios: {e}"))
    })?;
    if texto.trim().is_empty() {
        return Ok(Vec::new());
    }
    let arquivo: ArquivoCadastro = serde_json::from_str(&texto).map_err(|e| {
        ErroGit::git_falhou(format!("O cadastro de repositórios está corrompido: {e}"))
    })?;
    Ok(arquivo.repositorios)
}

/// Grava a lista de repositórios de forma atômica (`gravar_atomico`).
pub fn salvar_cadastro(
    pasta_dados: &Path,
    repositorios: &[RepositorioCadastrado],
) -> ResultadoGit<()> {
    let arquivo = ArquivoCadastro {
        versao: versao_cadastro(),
        repositorios: repositorios.to_vec(),
    };
    let json = serde_json::to_string_pretty(&arquivo)
        .map_err(|e| ErroGit::git_falhou(format!("Falha ao serializar cadastro: {e}")))?;
    gravar_atomico(&caminho_cadastro(pasta_dados), json.as_bytes()).map_err(|e| {
        ErroGit::git_falhou(format!("Falha ao gravar o cadastro de repositórios: {e}"))
    })?;
    Ok(())
}

/// Busca um repositório cadastrado pelo id.
pub fn obter_repositorio(pasta_dados: &Path, id: &str) -> ResultadoGit<RepositorioCadastrado> {
    let lista = carregar_cadastro(pasta_dados)?;
    lista
        .into_iter()
        .find(|r| r.id == id)
        .ok_or_else(|| ErroGit::argumento(format!("Repositório não encontrado: {id}")))
}

/// Valida os campos de um repositório antes de salvar.
pub fn validar_repositorio_cadastro(repo: &mut RepositorioCadastrado) -> ResultadoGit<()> {
    repo.nome = repo.nome.trim().to_string();
    repo.pasta = repo.pasta.trim().to_string();
    repo.remoto = repo.remoto.trim().to_string();
    repo.branch = repo.branch.trim().to_string();
    repo.secret = repo
        .secret
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(ToString::to_string);

    if repo.pasta.is_empty() {
        return Err(ErroGit::argumento("Informe a pasta do repositório."));
    }
    let caminho = Path::new(&repo.pasta);
    if !caminho.is_absolute() {
        return Err(ErroGit::argumento(
            "A pasta do repositório precisa ser um caminho absoluto.",
        ));
    }
    if !caminho.is_dir() {
        return Err(ErroGit::argumento(format!(
            "A pasta não existe: {}",
            repo.pasta
        )));
    }
    if repo.nome.is_empty() {
        repo.nome = nome_da_pasta(caminho);
    }
    if repo.remoto.is_empty() {
        repo.remoto = remoto_padrao();
    }
    if !repo.branch.is_empty() {
        validar_nome_ref_sintaxe(&repo.branch)?;
    }
    if repo.sync.minutos == 0 || repo.sync.minutos > 1440 {
        return Err(ErroGit::argumento(
            "O intervalo do sync deve ficar entre 1 e 1440 minutos.",
        ));
    }
    if repo.modelo_mensagem.trim().is_empty() {
        repo.modelo_mensagem = modelo_mensagem_padrao();
    }
    if repo.id.trim().is_empty() {
        repo.id = Uuid::new_v4().to_string();
    }
    Ok(())
}

/// Insere ou atualiza um repositório no cadastro, impedindo duplicata pela mesma pasta.
pub fn salvar_repositorio(
    pasta_dados: &Path,
    mut repo: RepositorioCadastrado,
) -> ResultadoGit<RepositorioCadastrado> {
    validar_repositorio_cadastro(&mut repo)?;
    let canon = fs::canonicalize(&repo.pasta)
        .map(limpar_caminho_canonico)
        .unwrap_or_else(|_| PathBuf::from(&repo.pasta));
    repo.pasta = canon.to_string_lossy().to_string();
    let chave_nova = chave_caminho(&canon);

    let mut lista = carregar_cadastro(pasta_dados)?;
    let duplicado = lista
        .iter()
        .any(|item| item.id != repo.id && chave_caminho(Path::new(&item.pasta)) == chave_nova);
    if duplicado {
        return Err(ErroGit::argumento(format!(
            "Esta pasta já está cadastrada: {}",
            repo.pasta
        )));
    }

    if let Some(pos) = lista.iter().position(|r| r.id == repo.id) {
        // Preserva metadados de ativação do sync caso o usuário esteja só editando configurações.
        let anterior = &lista[pos];
        if repo.sync.ativo && repo.sync.ativado_em.is_none() {
            repo.sync.ativado_em = anterior.sync.ativado_em.clone();
            repo.sync.confirmacao = anterior.sync.confirmacao.clone();
        }
        if repo.sync.ultima_rodada_em.is_none() {
            repo.sync.ultima_rodada_em = anterior.sync.ultima_rodada_em.clone();
        }
        if repo.acesso_conferido_em.is_none()
            && repo.remoto == anterior.remoto
            && repo.secret == anterior.secret
        {
            repo.acesso_conferido_em = anterior.acesso_conferido_em.clone();
        }
        lista[pos] = repo.clone();
    } else {
        lista.push(repo.clone());
    }
    salvar_cadastro(pasta_dados, &lista)?;
    Ok(repo)
}

/// Remove um repositório do cadastro (nunca apaga arquivos do disco).
pub fn remover_repositorio(pasta_dados: &Path, id: &str) -> ResultadoGit<bool> {
    let mut lista = carregar_cadastro(pasta_dados)?;
    let antes = lista.len();
    lista.retain(|r| r.id != id);
    if lista.len() == antes {
        return Ok(false);
    }
    salvar_cadastro(pasta_dados, &lista)?;
    Ok(true)
}

/// Resultado da inspeção de uma pasta existente antes de cadastrá-la.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct InspecaoPasta {
    pub pasta: String,
    pub eh_repositorio: bool,
    pub raiz_repositorio: Option<String>,
    pub eh_subpasta: bool,
    pub nome_sugerido: String,
    pub branch: Option<String>,
    pub remoto: Option<String>,
    pub url_remoto: Option<String>,
    pub provedor: ProvedorRepo,
}

/// Inspeciona uma pasta existente para pré-preencher o formulário de "Apontar pasta existente".
pub async fn inspecionar_pasta(git: &ExecutorGit, pasta: &Path) -> ResultadoGit<InspecaoPasta> {
    if !pasta.is_absolute() {
        return Err(ErroGit::argumento("Informe o caminho absoluto da pasta."));
    }
    if !pasta.is_dir() {
        return Err(ErroGit::argumento(format!(
            "A pasta não existe: {}",
            pasta.display()
        )));
    }
    let canon = fs::canonicalize(pasta)
        .map(limpar_caminho_canonico)
        .unwrap_or_else(|_| pasta.to_path_buf());
    let nome_sugerido = nome_da_pasta(&canon);

    let topo = match git
        .executar(&canon, &["rev-parse", "--show-toplevel"])
        .await
    {
        Ok(s) => s.trim().to_string(),
        Err(ErroGit::GitAusente(m)) => return Err(ErroGit::GitAusente(m)),
        Err(_) => {
            return Ok(InspecaoPasta {
                pasta: canon.to_string_lossy().to_string(),
                eh_repositorio: false,
                raiz_repositorio: None,
                eh_subpasta: false,
                nome_sugerido,
                branch: None,
                remoto: None,
                url_remoto: None,
                provedor: ProvedorRepo::Outro,
            });
        }
    };

    let raiz = fs::canonicalize(&topo)
        .map(limpar_caminho_canonico)
        .unwrap_or_else(|_| PathBuf::from(&topo));
    let eh_subpasta = chave_caminho(&canon) != chave_caminho(&raiz) && esta_dentro(&raiz, &canon);

    let branch = git
        .executar(&raiz, &["symbolic-ref", "--short", "HEAD"])
        .await
        .ok()
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty());

    let remoto_info = ler_remoto(git, &raiz).await;
    let (remoto, url_remoto, provedor) = match remoto_info {
        Some(r) => {
            let prov = r
                .referencia
                .as_ref()
                .map(|rf| ProvedorRepo::from(rf.provedor))
                .unwrap_or(ProvedorRepo::Outro);
            (Some(r.nome), Some(r.url), prov)
        }
        None => (None, None, ProvedorRepo::Outro),
    };

    Ok(InspecaoPasta {
        pasta: canon.to_string_lossy().to_string(),
        eh_repositorio: true,
        raiz_repositorio: Some(raiz.to_string_lossy().to_string()),
        eh_subpasta,
        nome_sugerido,
        branch,
        remoto,
        url_remoto,
        provedor,
    })
}

/// Parâmetros para iniciar um novo repositório (`git init`).
#[derive(Debug, Clone, Deserialize)]
pub struct PedidoInitRepositorio {
    pub pasta: String,
    #[serde(default)]
    pub nome: Option<String>,
    #[serde(default)]
    pub branch_inicial: Option<String>,
    #[serde(default)]
    pub url_remoto: Option<String>,
    #[serde(default)]
    pub secret: Option<String>,
}

/// Valida a sintaxe e a segurança de uma URL de remoto Git (HTTPS, SSH `ssh://`, SSH `git@host:dono/repo` ou `file://`).
/// Rejeita URLs malformadas, páginas internas de navegador (`/tree/`, `/blob/`, `/pull/`) e senhas/tokens embutidos.
pub fn validar_url_remota_sintaxe(url: &str) -> ResultadoGit<String> {
    let limpo = url.trim();
    if limpo.is_empty() {
        return Err(ErroGit::argumento("Informe a URL do repositório remoto."));
    }
    if limpo.starts_with('-') {
        return Err(ErroGit::argumento(
            "URL do remoto inválida (não pode começar com \"-\").",
        ));
    }
    if limpo.chars().any(|c| c.is_whitespace() || c.is_control()) {
        return Err(ErroGit::argumento(
            "URL do remoto inválida: não pode conter espaços nem quebras de linha.",
        ));
    }

    // Formato SCP SSH: `git@github.com:dono/repositorio.git` (evita confundir com drive Windows `C:\...`)
    let bytes = limpo.as_bytes();
    let caminho_windows = bytes.len() >= 3
        && bytes[0].is_ascii_alphabetic()
        && bytes[1] == b':'
        && (bytes[2] == b'\\' || bytes[2] == b'/');
    if !caminho_windows && !limpo.contains("://") {
        let Some((esquerda, caminho)) = limpo.split_once(':') else {
            return Err(ErroGit::argumento(
                "URL inválida. Use HTTPS (ex.: https://github.com/dono/repositorio.git) ou SSH (ex.: git@github.com:dono/repositorio.git).",
            ));
        };
        let host = match esquerda.split_once('@') {
            Some((usuario, h)) => {
                if usuario.is_empty() || usuario.contains('/') {
                    return Err(ErroGit::argumento(
                        "URL SSH inválida. Use o formato git@servidor:dono/repositorio.git.",
                    ));
                }
                h
            }
            None => esquerda,
        };
        if host.is_empty()
            || host.contains('/')
            || (!host.contains('.') && !host.eq_ignore_ascii_case("localhost"))
        {
            return Err(ErroGit::argumento(
                "Servidor inválido na URL SSH. Use o formato git@github.com:dono/repositorio.git.",
            ));
        }
        validar_caminho_remoto(host, caminho)?;
        return Ok(limpo.to_string());
    }

    let parsed = Url::parse(limpo).map_err(|_| {
        ErroGit::argumento(
            "URL inválida. Use HTTPS (ex.: https://github.com/dono/repositorio.git) ou SSH (ex.: git@github.com:dono/repositorio.git).",
        )
    })?;

    match parsed.scheme() {
        "https" => {
            if parsed.password().is_some() {
                return Err(ErroGit::argumento(
                    "Não coloque senha ou token na URL. Selecione uma secret do Environment Keys.",
                ));
            }
            let host = parsed.host_str().unwrap_or_default();
            if host.is_empty()
                || (!host.contains('.') && !host.eq_ignore_ascii_case("localhost"))
            {
                return Err(ErroGit::argumento(
                    "Endereço do servidor inválido na URL HTTPS.",
                ));
            }
            validar_caminho_remoto(host, parsed.path())?;
            Ok(limpo.to_string())
        }
        "http" => {
            let host = parsed.host_str().unwrap_or_default();
            if host.eq_ignore_ascii_case("localhost") || host == "127.0.0.1" {
                if parsed.password().is_some() {
                    return Err(ErroGit::argumento(
                        "Não coloque senha ou token na URL. Selecione uma secret do Environment Keys.",
                    ));
                }
                validar_caminho_remoto(host, parsed.path())?;
                Ok(limpo.to_string())
            } else {
                Err(ErroGit::argumento(
                    "Use HTTPS em vez de HTTP na URL do repositório remoto (ex.: https://...).",
                ))
            }
        }
        "ssh" => {
            if parsed.password().is_some() {
                return Err(ErroGit::argumento(
                    "Não coloque senha na URL SSH. Use chaves SSH ou credencial do sistema.",
                ));
            }
            let host = parsed.host_str().unwrap_or_default();
            if host.is_empty()
                || (!host.contains('.') && !host.eq_ignore_ascii_case("localhost"))
            {
                return Err(ErroGit::argumento("Servidor inválido na URL SSH."));
            }
            validar_caminho_remoto(host, parsed.path())?;
            Ok(limpo.to_string())
        }
        "file" => {
            if parsed.path().trim_matches('/').is_empty() {
                return Err(ErroGit::argumento("Caminho local inválido na URL file://."));
            }
            Ok(limpo.to_string())
        }
        outro => Err(ErroGit::argumento(format!(
            "Protocolo \"{outro}://\" não suportado. Use https:// ou ssh (git@servidor:dono/repositorio.git)."
        ))),
    }
}

fn validar_caminho_remoto(host: &str, caminho: &str) -> ResultadoGit<()> {
    let segmentos: Vec<&str> = caminho.split('/').filter(|s| !s.is_empty()).collect();
    if segmentos.is_empty() {
        return Err(ErroGit::argumento(
            "A URL precisa incluir o caminho do repositório (ex.: https://github.com/dono/repositorio.git).",
        ));
    }
    let host_min = host.to_lowercase();
    if matches!(
        host_min.as_str(),
        "github.com" | "www.github.com" | "bitbucket.org" | "www.bitbucket.org"
    ) {
        if segmentos.len() > 2
            && matches!(
                segmentos[2].to_lowercase().as_str(),
                "tree"
                    | "blob"
                    | "pull"
                    | "pulls"
                    | "issues"
                    | "commits"
                    | "commit"
                    | "settings"
                    | "src"
                    | "branch"
                    | "branches"
                    | "pull-requests"
            )
        {
            return Err(ErroGit::argumento(format!(
                "Use a URL da raiz do repositório (ex.: https://{host}/{}/{}.git), não um link de página interna.",
                segmentos[0],
                segmentos[1].trim_end_matches(".git")
            )));
        }
        if segmentos.len() != 2 {
            return Err(ErroGit::argumento(format!(
                "A URL do {} precisa ter dono e repositório (ex.: https://{host}/dono/repositorio.git).",
                if host_min.contains("github") { "GitHub" } else { "Bitbucket" }
            )));
        }
        let slug = segmentos[1]
            .strip_suffix(".git")
            .or_else(|| segmentos[1].strip_suffix(".GIT"))
            .unwrap_or(segmentos[1]);
        if segmentos[0].is_empty() || slug.is_empty() {
            return Err(ErroGit::argumento(
                "Informe dono e nome do repositório na URL.",
            ));
        }
    }
    Ok(())
}

/// Valida sintaxe da URL e confirma que o repositório remoto existe e está acessível com `git ls-remote --heads`.
/// Não cria nem altera nada na pasta local; nunca expõe valores de segredos.
pub async fn validar_url_remota_acesso(
    git: &ExecutorGit,
    cofre: Option<&Arc<dyn CofreSegredos>>,
    url: &str,
    secret: Option<&str>,
) -> ResultadoGit<ResultadoConferenciaAcesso> {
    let url_validada = match validar_url_remota_sintaxe(url) {
        Ok(u) => u,
        Err(erro) => {
            return Ok(ResultadoConferenciaAcesso {
                ok: false,
                credencial_usada: String::new(),
                mensagem: erro.to_string(),
                branches_remotas: Vec::new(),
                secret_falhou: None,
                url_remoto: Some(mascarar_credenciais(url.trim())),
            });
        }
    };

    let url_mascarada = Some(mascarar_credenciais(&url_validada));
    let secret_limpa = secret.map(str::trim).filter(|s| !s.is_empty());

    let (credencial, credencial_usada) = match secret_limpa {
        Some(nome) => {
            let Some(c) = cofre else {
                return Ok(ResultadoConferenciaAcesso {
                    ok: false,
                    credencial_usada: format!("Secret \"{nome}\" (Environment Keys)"),
                    mensagem: format!(
                        "Não foi possível ler a secret \"{nome}\" porque os segredos estão travados. Libere os segredos e tente de novo."
                    ),
                    branches_remotas: Vec::new(),
                    secret_falhou: Some(nome.to_string()),
                    url_remoto: url_mascarada,
                });
            };
            match resolver_credencial_cofre(c.as_ref(), nome) {
                Ok(cred) => (Some(cred), format!("Secret \"{nome}\" (Environment Keys)")),
                Err(erro) => {
                    return Ok(ResultadoConferenciaAcesso {
                        ok: false,
                        credencial_usada: format!("Secret \"{nome}\" (Environment Keys)"),
                        mensagem: erro.to_string(),
                        branches_remotas: Vec::new(),
                        secret_falhou: Some(nome.to_string()),
                        url_remoto: url_mascarada,
                    });
                }
            }
        }
        None => (
            None,
            "Credenciais do Git deste computador (GCM / SSH)".to_string(),
        ),
    };

    let dir_neutro = std::env::temp_dir();
    let saida = git
        .executar_com_opcoes(
            &dir_neutro,
            &["ls-remote", "--heads", "--", &url_validada],
            OpcoesGit {
                credencial,
                ..OpcoesGit::default()
            },
        )
        .await;

    match saida {
        Ok(res) => {
            let branches: Vec<String> = res
                .stdout
                .lines()
                .filter_map(|linha| {
                    let ref_name = linha.split_whitespace().nth(1)?;
                    ref_name
                        .strip_prefix("refs/heads/")
                        .map(ToString::to_string)
                })
                .collect();
            let mensagem = if branches.is_empty() {
                "Repositório remoto confirmado (vazio e pronto para receber o primeiro envio)."
                    .to_string()
            } else {
                format!(
                    "Repositório remoto confirmado ({} branch(es) encontrada(s)).",
                    branches.len()
                )
            };
            Ok(ResultadoConferenciaAcesso {
                ok: true,
                credencial_usada,
                mensagem,
                branches_remotas: branches,
                secret_falhou: None,
                url_remoto: url_mascarada,
            })
        }
        Err(ErroGit::GitAusente(m)) => Err(ErroGit::GitAusente(m)),
        Err(erro) => {
            let msg = git.redigir(&erro.to_string());
            let mensagem = match secret_limpa {
                Some(s) => format!(
                    "Não foi possível confirmar o repositório remoto com a secret \"{s}\". Confira se a URL existe e se o token tem permissão. Detalhe: {msg}"
                ),
                None => format!(
                    "Não foi possível confirmar o repositório remoto. Confira se a URL existe e se você tem acesso. Detalhe: {msg}"
                ),
            };
            Ok(ResultadoConferenciaAcesso {
                ok: false,
                credencial_usada,
                mensagem,
                branches_remotas: Vec::new(),
                secret_falhou: secret_limpa.map(ToString::to_string),
                url_remoto: url_mascarada,
            })
        }
    }
}

/// Executa `git init`, cria ou complementa `.gitignore` com exclusões de credenciais e cadastra o repositório.
/// Quando `url_remoto` é informada, valida a sintaxe e confirma o repositório remoto antes de iniciar.
pub async fn iniciar_repositorio(
    git: &ExecutorGit,
    cofre: Option<&Arc<dyn CofreSegredos>>,
    pasta_dados: &Path,
    pedido: PedidoInitRepositorio,
) -> ResultadoGit<RepositorioCadastrado> {
    let pasta = Path::new(pedido.pasta.trim());
    if !pasta.is_absolute() {
        return Err(ErroGit::argumento(
            "A pasta precisa ser um caminho absoluto.",
        ));
    }

    let branch = pedido
        .branch_inicial
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .unwrap_or("main");
    validar_nome_ref_sintaxe(branch)?;

    let secret_limpa = pedido
        .secret
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(ToString::to_string);

    let url_remoto_limpa = pedido
        .url_remoto
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty());

    // Se informou URL do remoto origin, valida e confirma o repositório ANTES de criar .git na pasta.
    let mut acesso_conferido_em = None;
    if let Some(url) = url_remoto_limpa {
        let validacao = validar_url_remota_acesso(git, cofre, url, secret_limpa.as_deref()).await?;
        if !validacao.ok {
            return Err(ErroGit::argumento(validacao.mensagem));
        }
        acesso_conferido_em = Some(Utc::now().to_rfc3339());
    }

    if !pasta.exists() {
        fs::create_dir_all(pasta)
            .map_err(|e| ErroGit::git_falhou(format!("Não foi possível criar a pasta: {e}")))?;
    }
    if !pasta.is_dir() {
        return Err(ErroGit::argumento("O caminho informado não é uma pasta."));
    }
    let canon = fs::canonicalize(pasta)
        .map(limpar_caminho_canonico)
        .unwrap_or_else(|_| pasta.to_path_buf());

    // Tenta `git init -b <branch>`; se versão antiga não aceitar, cai em `git init`.
    if git.executar(&canon, &["init", "-b", branch]).await.is_err() {
        git.executar(&canon, &["init"]).await?;
        let _ = git
            .executar(
                &canon,
                &["symbolic-ref", "HEAD", &format!("refs/heads/{branch}")],
            )
            .await;
    }

    garantir_gitignore_credenciais(&canon)?;

    let mut provedor = ProvedorRepo::Outro;
    if let Some(url) = url_remoto_limpa {
        let _ = git.executar(&canon, &["remote", "remove", "origin"]).await;
        git.executar(&canon, &["remote", "add", "origin", url])
            .await?;
        if let Some(ref_remota) = analisar_url_remota(url) {
            provedor = ProvedorRepo::from(ref_remota.provedor);
        }
    }

    let nome = pedido
        .nome
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(ToString::to_string)
        .unwrap_or_else(|| nome_da_pasta(&canon));

    let mut repo = RepositorioCadastrado::novo(nome, canon.to_string_lossy().to_string());
    repo.branch = branch.to_string();
    repo.provedor = provedor;
    repo.secret = secret_limpa;
    repo.acesso_conferido_em = acesso_conferido_em;

    salvar_repositorio(pasta_dados, repo)
}

/// Cria ou complementa `.gitignore` na raiz com as regras de proteção de credenciais.
pub fn garantir_gitignore_credenciais(raiz: &Path) -> ResultadoGit<()> {
    let caminho = raiz.join(".gitignore");
    let existente = if caminho.is_file() {
        fs::read_to_string(&caminho).unwrap_or_default()
    } else {
        String::new()
    };

    let mut faltando = Vec::new();
    for linha in GITIGNORE_CREDENCIAIS.lines() {
        let limpa = linha.trim();
        if limpa.is_empty() || limpa.starts_with('#') {
            continue;
        }
        let ja_existe = existente.lines().any(|l| l.trim() == limpa);
        if !ja_existe {
            faltando.push(limpa);
        }
    }

    if faltando.is_empty() && caminho.is_file() {
        return Ok(());
    }

    let novo_conteudo = if existente.trim().is_empty() {
        GITIGNORE_CREDENCIAIS.to_string()
    } else {
        let mut s = existente;
        if !s.ends_with('\n') {
            s.push('\n');
        }
        s.push_str("\n# Credenciais e segredos (nunca versionar)\n");
        for item in faltando {
            s.push_str(item);
            s.push('\n');
        }
        s
    };

    gravar_atomico(&caminho, novo_conteudo.as_bytes())
        .map_err(|e| ErroGit::git_falhou(format!("Falha ao gravar .gitignore: {e}")))?;
    Ok(())
}

/// Parâmetros para clonar um repositório e cadastrá-lo.
#[derive(Debug, Clone, Deserialize)]
pub struct PedidoClonarRepositorio {
    pub url: String,
    pub pasta_destino: String,
    #[serde(default)]
    pub nome: Option<String>,
    #[serde(default)]
    pub secret: Option<String>,
    #[serde(default)]
    pub branch: Option<String>,
}

/// Clona um repositório para uma pasta vazia usando askpass (quando há secret) e cadastra no app.
pub async fn clonar_repositorio(
    git: &ExecutorGit,
    cofre: Option<&Arc<dyn CofreSegredos>>,
    pasta_dados: &Path,
    pedido: PedidoClonarRepositorio,
) -> ResultadoGit<RepositorioCadastrado> {
    let url = validar_url_remota_sintaxe(&pedido.url)?;

    let destino = Path::new(pedido.pasta_destino.trim());
    if !destino.is_absolute() {
        return Err(ErroGit::argumento(
            "A pasta de destino precisa ser um caminho absoluto.",
        ));
    }

    if destino.exists() {
        if !destino.is_dir() {
            return Err(ErroGit::argumento(
                "O caminho de destino existe e não é uma pasta.",
            ));
        }
        let tem_itens = fs::read_dir(destino)
            .map_err(|e| ErroGit::git_falhou(format!("Não foi possível ler a pasta: {e}")))?
            .next()
            .is_some();
        if tem_itens {
            return Err(ErroGit::argumento(
                "A pasta escolhida não está vazia. Escolha uma pasta vazia para clonar.",
            ));
        }
    } else {
        fs::create_dir_all(destino).map_err(|e| {
            ErroGit::git_falhou(format!("Não foi possível criar a pasta de destino: {e}"))
        })?;
    }

    let secret = pedido
        .secret
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(ToString::to_string);

    let credencial = match secret.as_deref() {
        Some(nome_secret) => {
            let c = cofre.ok_or_else(|| {
                ErroGit::remoto(
                    "cofre_bloqueado",
                    "O cofre de segredos está indisponível. Desbloqueie os segredos para usar esta credencial.",
                    None,
                    None,
                )
            })?;
            Some(resolver_credencial_cofre(c.as_ref(), nome_secret)?)
        }
        None => None,
    };

    let mut args = vec!["clone".to_string()];
    if let Some(branch) = pedido
        .branch
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
    {
        validar_nome_ref_sintaxe(branch)?;
        args.push("--branch".to_string());
        args.push(branch.to_string());
    }
    args.push("--".to_string());
    args.push(url.to_string());
    args.push(destino.to_string_lossy().to_string());

    let pai = destino.parent().unwrap_or(destino);
    git.executar_owned(
        pai,
        &args,
        OpcoesGit {
            credencial,
            tempo_limite: Some(TEMPO_LIMITE_CLONE),
            ..OpcoesGit::default()
        },
    )
    .await?;

    let inspecao = inspecionar_pasta(git, destino).await?;
    let nome = pedido
        .nome
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(ToString::to_string)
        .unwrap_or_else(|| inspecao.nome_sugerido.clone());

    let mut repo = RepositorioCadastrado::novo(nome, inspecao.pasta);
    repo.remoto = inspecao.remoto.unwrap_or_else(remoto_padrao);
    repo.provedor = inspecao.provedor;
    repo.secret = secret;
    repo.branch = inspecao
        .branch
        .or(pedido.branch)
        .unwrap_or_else(|| "main".to_string());
    repo.acesso_conferido_em = Some(Utc::now().to_rfc3339());

    salvar_repositorio(pasta_dados, repo)
}

/// Resultado da conferência de acesso via `git ls-remote`.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ResultadoConferenciaAcesso {
    pub ok: bool,
    pub credencial_usada: String,
    pub mensagem: String,
    pub branches_remotas: Vec<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub secret_falhou: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub url_remoto: Option<String>,
}

/// Confere o acesso de leitura ao remoto do repositório usando `git ls-remote --heads`.
/// Nunca expõe o valor da secret.
pub async fn conferir_acesso(
    git: &ExecutorGit,
    cofre: Option<&Arc<dyn CofreSegredos>>,
    pasta_dados: Option<&Path>,
    repo: &RepositorioCadastrado,
) -> ResultadoGit<ResultadoConferenciaAcesso> {
    let pasta = Path::new(&repo.pasta);
    if !pasta.is_dir() {
        return Err(ErroGit::argumento(format!(
            "A pasta do repositório não existe: {}",
            repo.pasta
        )));
    }
    let remoto = if repo.remoto.trim().is_empty() {
        "origin"
    } else {
        repo.remoto.trim()
    };

    let url_bruta = git
        .executar(pasta, &["remote", "get-url", remoto])
        .await
        .ok()
        .map(|u| u.trim().to_string())
        .filter(|u| !u.is_empty());

    let Some(url_configurada) = url_bruta else {
        return Ok(ResultadoConferenciaAcesso {
            ok: false,
            credencial_usada: String::new(),
            mensagem: format!(
                "Nenhum remoto \"{remoto}\" configurado neste repositório. Adicione uma URL de remoto válida em Gerenciar > Remotos."
            ),
            branches_remotas: Vec::new(),
            secret_falhou: None,
            url_remoto: None,
        });
    };

    let url_remoto = Some(mascarar_credenciais(&url_configurada));
    if let Err(erro) = validar_url_remota_sintaxe(&url_configurada) {
        return Ok(ResultadoConferenciaAcesso {
            ok: false,
            credencial_usada: String::new(),
            mensagem: format!("A URL configurada no remoto \"{remoto}\" não é válida: {erro}"),
            branches_remotas: Vec::new(),
            secret_falhou: None,
            url_remoto,
        });
    }

    let (credencial, credencial_usada) = match repo.secret.as_deref() {
        Some(nome_secret) if !nome_secret.trim().is_empty() => {
            let nome = nome_secret.trim();
            let Some(c) = cofre else {
                return Ok(ResultadoConferenciaAcesso {
                    ok: false,
                    credencial_usada: format!("Secret \"{nome}\" (Environment Keys)"),
                    mensagem: format!(
                        "Não foi possível ler a secret \"{nome}\" porque os segredos estão travados. Libere os segredos e tente de novo."
                    ),
                    branches_remotas: Vec::new(),
                    secret_falhou: Some(nome.to_string()),
                    url_remoto,
                });
            };
            match resolver_credencial_cofre(c.as_ref(), nome) {
                Ok(cred) => (Some(cred), format!("Secret \"{nome}\" (Environment Keys)")),
                Err(erro) => {
                    return Ok(ResultadoConferenciaAcesso {
                        ok: false,
                        credencial_usada: format!("Secret \"{nome}\" (Environment Keys)"),
                        mensagem: erro.to_string(),
                        branches_remotas: Vec::new(),
                        secret_falhou: Some(nome.to_string()),
                        url_remoto,
                    });
                }
            }
        }
        _ => (
            None,
            "Credenciais do Git deste computador (GCM / SSH)".to_string(),
        ),
    };

    let saida = git
        .executar_com_opcoes(
            pasta,
            &["ls-remote", "--heads", remoto],
            OpcoesGit {
                credencial,
                ..OpcoesGit::default()
            },
        )
        .await;

    match saida {
        Ok(res) => {
            let branches: Vec<String> = res
                .stdout
                .lines()
                .filter_map(|linha| {
                    let ref_name = linha.split_whitespace().nth(1)?;
                    ref_name
                        .strip_prefix("refs/heads/")
                        .map(ToString::to_string)
                })
                .collect();

            // Atualiza `acesso_conferido_em` no cadastro se o repositório já estiver salvo.
            if let Some(dados) = pasta_dados {
                if let Ok(mut lista) = carregar_cadastro(dados) {
                    if let Some(item) = lista.iter_mut().find(|r| r.id == repo.id) {
                        item.acesso_conferido_em = Some(Utc::now().to_rfc3339());
                        let _ = salvar_cadastro(dados, &lista);
                    }
                }
            }

            let resumo = if branches.is_empty() {
                "Acesso conferido (repositório remoto vazio).".to_string()
            } else {
                format!(
                    "Acesso conferido ({} branch(es) encontrada(s) no remoto).",
                    branches.len()
                )
            };

            Ok(ResultadoConferenciaAcesso {
                ok: true,
                credencial_usada,
                mensagem: resumo,
                branches_remotas: branches,
                secret_falhou: None,
                url_remoto,
            })
        }
        Err(ErroGit::GitAusente(m)) => Err(ErroGit::GitAusente(m)),
        Err(erro) => {
            let msg = git.redigir(&erro.to_string());
            let dica_secret = repo.secret.as_deref().map(|s| {
                format!(
                    "Falha ao autenticar com a secret \"{s}\". Confira se o token expirou ou tem permissão no remoto. Detalhe: {msg}"
                )
            });
            Ok(ResultadoConferenciaAcesso {
                ok: false,
                credencial_usada,
                mensagem: dica_secret.unwrap_or(msg),
                branches_remotas: Vec::new(),
                secret_falhou: repo.secret.clone(),
                url_remoto,
            })
        }
    }
}

/// Resolve a raiz real do repositório Git e o prefixo relativo se `limitar_a_pasta` estiver ativo.
pub async fn resolver_raiz_e_subpasta(
    git: &ExecutorGit,
    repo: &RepositorioCadastrado,
) -> ResultadoGit<(PathBuf, Option<String>)> {
    let pasta = Path::new(&repo.pasta);
    let canon_pasta = fs::canonicalize(pasta)
        .map(limpar_caminho_canonico)
        .map_err(|_| ErroGit::repo(format!("A pasta do repositório não existe: {}", repo.pasta)))?;

    let topo = git
        .executar(&canon_pasta, &["rev-parse", "--show-toplevel"])
        .await?
        .trim()
        .to_string();
    let raiz = fs::canonicalize(&topo)
        .map(limpar_caminho_canonico)
        .unwrap_or_else(|_| PathBuf::from(&topo));

    if repo.limitar_a_pasta && chave_caminho(&canon_pasta) != chave_caminho(&raiz) {
        if let Ok(rel) = canon_pasta.strip_prefix(&raiz) {
            let rel_str = rel.to_string_lossy().replace('\\', "/");
            if !rel_str.is_empty() {
                return Ok((raiz, Some(rel_str)));
            }
        }
    }

    Ok((raiz, None))
}

fn nome_da_pasta(caminho: &Path) -> String {
    caminho
        .file_name()
        .and_then(|n| n.to_str())
        .filter(|s| !s.is_empty())
        .unwrap_or("Repositório")
        .to_string()
}

#[cfg(test)]
mod testes {
    use super::*;
    use tempfile::TempDir;

    #[tokio::test]
    async fn init_cria_gitignore_com_credenciais_e_persiste_cadastro() {
        let tmp = TempDir::new().unwrap();
        let dados = tmp.path().join("dados");
        let pasta_repo = tmp.path().join("meu-cofre");
        let git = ExecutorGit::padrao(None);

        let cadastrado = iniciar_repositorio(
            &git,
            None,
            &dados,
            PedidoInitRepositorio {
                pasta: pasta_repo.to_string_lossy().to_string(),
                nome: None,
                branch_inicial: Some("main".to_string()),
                url_remoto: None,
                secret: None,
            },
        )
        .await
        .unwrap();

        assert_eq!(cadastrado.nome, "meu-cofre");
        assert!(!cadastrado.sync.ativo);
        let gitignore = fs::read_to_string(pasta_repo.join(".gitignore")).unwrap();
        assert!(gitignore.contains("segredos.enc"));
        assert!(gitignore.contains(".env.*"));

        let carregados = carregar_cadastro(&dados).unwrap();
        assert_eq!(carregados.len(), 1);
        assert_eq!(carregados[0].id, cadastrado.id);
    }

    #[tokio::test]
    async fn clonar_recusa_pasta_nao_vazia_e_clona_bare_local() {
        let tmp = TempDir::new().unwrap();
        let dados = tmp.path().join("dados");
        let bare = tmp.path().join("remoto.git");
        let origem = tmp.path().join("origem");
        let git = ExecutorGit::padrao(None);

        fs::create_dir_all(&bare).unwrap();
        fs::create_dir_all(&origem).unwrap();
        git.executar(&bare, &["init", "--bare", "-b", "main"])
            .await
            .unwrap();
        git.executar(&origem, &["init", "-b", "main"])
            .await
            .unwrap();
        git.executar(&origem, &["config", "user.name", "Teste"])
            .await
            .unwrap();
        git.executar(&origem, &["config", "user.email", "t@example.com"])
            .await
            .unwrap();
        fs::write(origem.join("nota.md"), "ola\n").unwrap();
        git.executar(&origem, &["add", "nota.md"]).await.unwrap();
        git.executar(&origem, &["commit", "-m", "inicial"])
            .await
            .unwrap();
        let url = format!("file:///{}", bare.to_string_lossy().replace('\\', "/"));
        git.executar(&origem, &["remote", "add", "origin", &url])
            .await
            .unwrap();
        git.executar(&origem, &["push", "-u", "origin", "main"])
            .await
            .unwrap();

        // Pasta não vazia deve ser recusada
        let nao_vazia = tmp.path().join("nao-vazia");
        fs::create_dir_all(&nao_vazia).unwrap();
        fs::write(nao_vazia.join("a.txt"), "x").unwrap();
        let erro = clonar_repositorio(
            &git,
            None,
            &dados,
            PedidoClonarRepositorio {
                url: url.clone(),
                pasta_destino: nao_vazia.to_string_lossy().to_string(),
                nome: None,
                secret: None,
                branch: None,
            },
        )
        .await
        .unwrap_err();
        assert!(erro.to_string().contains("não está vazia"));

        // Pasta vazia clona e confere acesso
        let destino = tmp.path().join("clone-ok");
        let repo = clonar_repositorio(
            &git,
            None,
            &dados,
            PedidoClonarRepositorio {
                url,
                pasta_destino: destino.to_string_lossy().to_string(),
                nome: Some("Clone Teste".to_string()),
                secret: None,
                branch: None,
            },
        )
        .await
        .unwrap();
        assert_eq!(repo.nome, "Clone Teste");
        assert!(destino.join("nota.md").is_file());

        let acesso = conferir_acesso(&git, None, Some(&dados), &repo)
            .await
            .unwrap();
        assert!(acesso.ok);
        assert!(acesso.branches_remotas.contains(&"main".to_string()));
        assert!(acesso.credencial_usada.contains("Credenciais do Git"));
    }

    #[test]
    fn validar_url_remota_sintaxe_aceita_formatos_validos_e_rejeita_invalidos() {
        assert!(validar_url_remota_sintaxe("https://github.com/acme/cofre.git").is_ok());
        assert!(validar_url_remota_sintaxe("https://github.com/acme/cofre").is_ok());
        assert!(validar_url_remota_sintaxe("https://bitbucket.org/acme/projeto.git").is_ok());
        assert!(validar_url_remota_sintaxe("git@github.com:acme/cofre.git").is_ok());
        assert!(validar_url_remota_sintaxe("ssh://git@gitlab.acme.com:2222/time/app.git").is_ok());
        assert!(validar_url_remota_sintaxe("file:///C:/repos/remoto.git").is_ok());

        // Inválidas / inseguras
        assert!(validar_url_remota_sintaxe("").is_err());
        assert!(validar_url_remota_sintaxe("-u=malicioso").is_err());
        assert!(validar_url_remota_sintaxe("nao-e-uma-url").is_err());
        assert!(validar_url_remota_sintaxe("http://github.com/acme/cofre.git").is_err());
        assert!(
            validar_url_remota_sintaxe("https://usuario:senha123@github.com/acme/cofre.git")
                .is_err()
        );
        assert!(validar_url_remota_sintaxe("https://github.com/acme").is_err());
        let err_tree =
            validar_url_remota_sintaxe("https://github.com/acme/cofre/tree/main").unwrap_err();
        assert!(
            err_tree.to_string().contains("raiz do repositório"),
            "{err_tree}"
        );
    }

    #[tokio::test]
    async fn init_valida_e_confirma_repositorio_remoto_antes_de_criar_git() {
        let tmp = TempDir::new().unwrap();
        let dados = tmp.path().join("dados");
        let git = ExecutorGit::padrao(None);

        // 1. URL inexistente falha ANTES de criar `.git` na pasta
        let pasta_falha = tmp.path().join("nao-deve-iniciar");
        let url_inexistente = format!(
            "file:///{}",
            tmp.path()
                .join("remoto-inexistente.git")
                .to_string_lossy()
                .replace('\\', "/")
        );
        let err = iniciar_repositorio(
            &git,
            None,
            &dados,
            PedidoInitRepositorio {
                pasta: pasta_falha.to_string_lossy().to_string(),
                nome: None,
                branch_inicial: Some("main".to_string()),
                url_remoto: Some(url_inexistente),
                secret: None,
            },
        )
        .await
        .unwrap_err();
        assert!(
            err.to_string().contains("Não foi possível confirmar"),
            "{err}"
        );
        assert!(
            !pasta_falha.join(".git").exists(),
            "não deve inicializar .git quando a URL remota falha"
        );

        // 2. Repositório remoto bare vazio é confirmado e inicia normalmente
        let bare_vazio = tmp.path().join("remoto-vazio.git");
        fs::create_dir_all(&bare_vazio).unwrap();
        git.executar(&bare_vazio, &["init", "--bare", "-b", "main"])
            .await
            .unwrap();
        let url_ok = format!(
            "file:///{}",
            bare_vazio.to_string_lossy().replace('\\', "/")
        );

        let validacao = validar_url_remota_acesso(&git, None, &url_ok, None)
            .await
            .unwrap();
        assert!(validacao.ok, "{}", validacao.mensagem);

        let pasta_ok = tmp.path().join("iniciado-ok");
        let repo = iniciar_repositorio(
            &git,
            None,
            &dados,
            PedidoInitRepositorio {
                pasta: pasta_ok.to_string_lossy().to_string(),
                nome: Some("Cofre Novo".to_string()),
                branch_inicial: Some("main".to_string()),
                url_remoto: Some(url_ok),
                secret: None,
            },
        )
        .await
        .unwrap();
        assert!(repo.acesso_conferido_em.is_some());
        assert!(pasta_ok.join(".git").exists());
    }
}
