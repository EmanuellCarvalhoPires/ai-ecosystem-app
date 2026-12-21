//! **Skills aprendidas** (ADR 0033, AIE-248): biblioteca de skills mantida pelo app, com escopo
//! duplo e espelhamento atômico.
//!
//! - **Global**: fonte em `<cofre>/Knowledge/Skills Aprendidas/<nome>/` (`SKILL.md` e as subpastas
//!   `references/`, `templates/`, `scripts/` e `assets/`), espelhada com a marca de propriedade
//!   para as pastas globais dos agentes instalados: `~/.claude/skills` (Claude Code),
//!   `~/.gemini/antigravity/skills` (Antigravity) e `~/.agents/skills` (Codex; o Grok Build também
//!   lê essa pasta).
//! - **Repositório**: fonte em `<repo>/.agents/skills/<nome>/` (com a marca, `papel: canonica`),
//!   espelhada em `<repo>/.claude/skills/<nome>/`.
//!
//! Uma pasta sem a marca é manual (ou de outra origem do app, como as skills do cofre com
//! `.gerado-pelo-cofre` e as embutidas com `.versao-ai-ecosystem-app`) e nunca é sobrescrita nem
//! removida. Toda mutação passa pela varredura de segurança, vai para o Registro de mutações
//! (`tipo_alvo: skill`) e atualiza a telemetria sidecar `.usage.json`.

pub mod ciclo;
pub mod espelho;
pub mod linter;
pub mod pacote;
pub mod telemetria;

use std::collections::HashMap;
use std::fs;
use std::io::ErrorKind;
use std::path::{Component, Path, PathBuf};
use std::sync::{Arc, Mutex, PoisonError};

use ai_ecosystem_core::agentes::TipoAgente;
use ai_ecosystem_core::compartilhado::ServicosCompartilhados;
use ai_ecosystem_core::pastas::gravar_atomico;
use serde::Serialize;
use serde_json::{json, Value};

use crate::erros::{ErroAprendizado, Resultado};
use crate::escopo::raiz_repositorio;
use crate::memoria::caminho_no_cofre;
use crate::registro::{
    hash_de, EntradaMutacao, NovaMutacao, RegistroMutacoes, ResultadoDesfazer,
    ReversorArquivoInteiro,
};
use crate::seguranca::varrer;
use espelho::SituacaoEspelho;
use telemetria::{Telemetria, ESTADO_ARQUIVADA, ESTADO_ATIVA, ESTADO_OBSOLETA};

/// Pasta da biblioteca global no cofre.
pub const PASTA_BIBLIOTECA: &str = "Knowledge/Skills Aprendidas";
/// Subpasta das skills arquivadas (na biblioteca e em `.agents/skills`).
pub const PASTA_ARQUIVADAS: &str = ".archive";
/// Arquivo principal da skill.
pub const ARQUIVO_SKILL: &str = "SKILL.md";
/// Subpastas aceitas no pacote.
pub const SUBPASTAS: &[&str] = &["references", "templates", "scripts", "assets"];
/// `tipo_alvo` das mutações de skill no Registro.
pub const TIPO_ALVO_SKILL: &str = "skill";
/// Maior arquivo aceito no pacote (bytes).
pub const LIMITE_ARQUIVO: usize = 256 * 1024;
/// Leituras guardadas para o read-before-write.
const LIMITE_LEITURAS: usize = 4_096;

/// Escopo de uma Skill aprendida.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum EscopoSkill {
    Global,
    /// Raiz do Repositório.
    Repositorio(PathBuf),
}

impl EscopoSkill {
    pub fn id(&self) -> &'static str {
        match self {
            EscopoSkill::Global => "global",
            EscopoSkill::Repositorio(_) => "repo",
        }
    }

    /// Escopo pelos argumentos `scope` (`global` padrão, ou `repo`) e `repo`.
    pub fn de_args(scope: Option<&str>, repo: Option<&str>) -> Result<EscopoSkill, String> {
        match scope.map(|s| s.trim().to_ascii_lowercase()).as_deref() {
            None | Some("") | Some("global") => {
                if repo.is_some() && scope.is_none() {
                    return EscopoSkill::de_args(Some("repo"), repo);
                }
                Ok(EscopoSkill::Global)
            }
            Some("repo") | Some("repository") | Some("project") => {
                let Some(repo) = repo.map(str::trim).filter(|r| !r.is_empty()) else {
                    return Err(
                        "o escopo `repo` precisa de `repo` (caminho absoluto do Repositório)"
                            .into(),
                    );
                };
                let caminho = Path::new(repo);
                if !caminho.is_absolute() {
                    return Err(format!(
                        "`repo` precisa ser um caminho absoluto (recebido {repo})"
                    ));
                }
                Ok(EscopoSkill::Repositorio(raiz_repositorio(caminho)))
            }
            Some(outro) => Err(format!(
                "`scope` desconhecido \"{outro}\": use global ou repo"
            )),
        }
    }
}

/// Situação de uma skill para a tool `skill_usage_status` e a tela.
#[derive(Debug, Clone, Serialize)]
pub struct StatusSkill {
    pub name: String,
    /// Nome da pasta (no arquivo morto pode ter sufixo de data; é o que `restore` recebe).
    pub folder: String,
    pub scope: String,
    /// Proveniência efetiva: `agent`, `learn` ou `manual` (AIE-251).
    pub provenance: String,
    /// Sob a curadoria automática do Curador (criada pelo agente ou adotada).
    pub curated: bool,
    /// Está no arquivo morto (`.archive/`).
    pub archived: bool,
    /// Skill manual (fora da biblioteca do app), só listada para adoção.
    pub manual: bool,
    /// Agente (ou "Repositório") onde a skill manual foi achada.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub origin_agent: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub repo: Option<String>,
    pub description: Option<String>,
    pub path: String,
    pub files: usize,
    pub telemetry: Telemetria,
    pub mirrors: Vec<SituacaoEspelho>,
    pub warnings: Vec<String>,
}

/// Pedido de mutação da tool `skill_manage`.
#[derive(Debug, Clone, Default)]
pub struct PedidoSkill {
    pub acao: String,
    pub nome: String,
    pub descricao: Option<String>,
    pub conteudo: Option<String>,
    pub arquivo: Option<String>,
    pub texto_antigo: Option<String>,
    pub texto_novo: Option<String>,
    /// Rodada do Registro de mutações (AIE-249: o Revisor agrupa memória e skills numa rodada
    /// para o desfazer por rodada). `None`: uma rodada nova por chamada.
    pub rodada: Option<String>,
    /// Proveniência pedida no `create` (`learn` pela skill `/learn`); ausente = `agent`.
    pub proveniencia: Option<String>,
}

fn invalido(msg: impl Into<String>) -> ErroAprendizado {
    ErroAprendizado::Invalido(msg.into())
}

/// Valida o nome da skill: minúsculas, números e hífens, até 64 caracteres.
pub fn validar_nome(nome: &str) -> Result<(), String> {
    let ok = !nome.is_empty()
        && nome.len() <= 64
        && nome
            .bytes()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-')
        && !nome.starts_with('-');
    if ok {
        Ok(())
    } else {
        Err(format!(
            "nome de skill inválido \"{nome}\": use minúsculas, números e hífens (ex.: publicar-release)"
        ))
    }
}

/// Valida o caminho de um arquivo dentro do pacote: `SKILL.md` ou `<subpasta permitida>/...`.
pub fn validar_arquivo(relativo: &str) -> Result<String, String> {
    let normal = relativo.trim().replace('\\', "/");
    let partes: Vec<&str> = normal.split('/').collect();
    let seguro = !normal.is_empty()
        && !normal.contains(':')
        && !normal.starts_with('/')
        && partes
            .iter()
            .all(|p| !p.is_empty() && *p != "." && *p != ".." && !p.starts_with('.'));
    if !seguro {
        return Err(format!("`path` inválido \"{relativo}\""));
    }
    if normal == ARQUIVO_SKILL {
        return Ok(normal);
    }
    if partes.len() < 2 || !SUBPASTAS.contains(&partes[0]) {
        return Err(format!(
            "`path` \"{relativo}\" fora do pacote: use SKILL.md ou um arquivo em references/, templates/, scripts/ ou assets/"
        ));
    }
    Ok(normal)
}

fn ler_opcional(caminho: &Path) -> Resultado<Option<Vec<u8>>> {
    match fs::read(caminho) {
        Ok(b) => Ok(Some(b)),
        Err(e) if e.kind() == ErrorKind::NotFound => Ok(None),
        Err(e) => Err(ErroAprendizado::arquivo(caminho)(e)),
    }
}

pub(crate) fn caminho_texto(caminho: &Path) -> String {
    caminho.display().to_string().replace('\\', "/")
}

/// Serviço das Skills aprendidas.
pub struct Skills {
    cofre: PathBuf,
    pasta_pessoal: Option<PathBuf>,
    registro: Arc<RegistroMutacoes>,
    servicos: Arc<ServicosCompartilhados>,
    trava: Mutex<()>,
    /// (sessão, arquivo) -> hash do conteúdo lido.
    leituras: Mutex<HashMap<(String, String), String>>,
}

impl Skills {
    pub fn novo(
        cofre: PathBuf,
        pasta_pessoal: Option<PathBuf>,
        registro: Arc<RegistroMutacoes>,
        servicos: Arc<ServicosCompartilhados>,
    ) -> Arc<Skills> {
        Arc::new(Skills {
            cofre,
            pasta_pessoal,
            registro,
            servicos,
            trava: Mutex::new(()),
            leituras: Mutex::new(HashMap::new()),
        })
    }

    /// Pasta onde ficam as skills canônicas do escopo.
    pub fn pasta_canonica(&self, escopo: &EscopoSkill) -> PathBuf {
        match escopo {
            EscopoSkill::Global => PASTA_BIBLIOTECA
                .split('/')
                .fold(self.cofre.clone(), |p, s| p.join(s)),
            EscopoSkill::Repositorio(raiz) => raiz.join(".agents").join("skills"),
        }
    }

    /// Pastas de skills que recebem os espelhos: (agente, pasta).
    pub fn destinos(&self, escopo: &EscopoSkill) -> Vec<(String, PathBuf)> {
        match escopo {
            EscopoSkill::Global => {
                let Some(pessoal) = self.pasta_pessoal.as_deref() else {
                    return Vec::new();
                };
                [
                    TipoAgente::ClaudeCode,
                    TipoAgente::Antigravity,
                    TipoAgente::Codex,
                ]
                .into_iter()
                .filter(|t| t.pasta_dados(pessoal).is_dir())
                .map(|t| (t.nome().to_string(), t.pasta_skills(pessoal)))
                .collect()
            }
            EscopoSkill::Repositorio(raiz) => {
                vec![(
                    "Claude Code".to_string(),
                    raiz.join(".claude").join("skills"),
                )]
            }
        }
    }

    fn alvo(&self, escopo: &EscopoSkill, nome: &str, arquivo: &str) -> String {
        match escopo {
            EscopoSkill::Global => format!("{PASTA_BIBLIOTECA}/{nome}/{arquivo}"),
            EscopoSkill::Repositorio(_) => {
                caminho_texto(&self.pasta_canonica(escopo).join(nome)) + "/" + arquivo
            }
        }
    }

    /// A skill canônica é do app? (Global: qualquer pasta da biblioteca; Repositório: com a marca.)
    fn eh_aprendida(&self, escopo: &EscopoSkill, pasta: &Path) -> bool {
        match escopo {
            EscopoSkill::Global => true,
            EscopoSkill::Repositorio(_) => espelho::eh_do_app(pasta),
        }
    }

    fn redator(&self) -> Option<ai_ecosystem_core::protecao::Redator> {
        self.servicos.redator()
    }

    fn registrar_leitura(&self, sessao: &str, caminho: &Path, bytes: &[u8]) {
        let mut mapa = self.leituras.lock().unwrap_or_else(PoisonError::into_inner);
        if mapa.len() >= LIMITE_LEITURAS {
            mapa.clear();
        }
        mapa.insert((sessao.to_string(), caminho_texto(caminho)), hash_de(bytes));
    }

    fn exigir_leitura(&self, sessao: &str, caminho: &Path, atual: &[u8]) -> Result<(), String> {
        let mapa = self.leituras.lock().unwrap_or_else(PoisonError::into_inner);
        match mapa.get(&(sessao.to_string(), caminho_texto(caminho))) {
            None => Err(format!(
                "leia antes de alterar: chame skill_manage com action \"read\" e path \"{}\" nesta sessão",
                caminho.file_name().map(|n| n.to_string_lossy()).unwrap_or_default()
            )),
            Some(h) if *h != hash_de(atual) => Err(
                "o arquivo mudou desde a sua leitura: leia de novo (action \"read\") antes de alterar"
                    .to_string(),
            ),
            Some(_) => Ok(()),
        }
    }

    /// Lê o `SKILL.md` (ou `path`) de uma skill, registra a leitura para o read-before-write e
    /// conta a visualização.
    pub fn ler(
        &self,
        sessao: &str,
        escopo: &EscopoSkill,
        nome: &str,
        arquivo: Option<&str>,
    ) -> Result<Value, String> {
        validar_nome(nome)?;
        let relativo = validar_arquivo(arquivo.unwrap_or(ARQUIVO_SKILL))?;
        let pasta = self.pasta_canonica(escopo).join(nome);
        if !pasta.join(ARQUIVO_SKILL).is_file() || !self.eh_aprendida(escopo, &pasta) {
            return Err(format!(
                "a Skill aprendida \"{nome}\" não existe no escopo {}; use skill_usage_status para ver as skills",
                escopo.id()
            ));
        }
        let caminho = pasta.join(&relativo);
        let bytes = fs::read(&caminho)
            .map_err(|_| format!("o arquivo \"{relativo}\" não existe na skill \"{nome}\""))?;
        self.registrar_leitura(sessao, &caminho, &bytes);
        let mut tel = telemetria::ler(&pasta);
        if relativo == ARQUIVO_SKILL {
            let _guarda = self.trava.lock().unwrap_or_else(PoisonError::into_inner);
            tel.view_count += 1;
            tel.tocar();
            let _ = telemetria::gravar(&pasta, &tel);
        }
        let arquivos: Vec<String> = espelho::arquivos_da_skill(&pasta)
            .into_iter()
            .map(|(r, _)| r)
            .collect();
        Ok(json!({
            "skill": nome,
            "scope": escopo.id(),
            "path": relativo,
            "content": String::from_utf8_lossy(&bytes),
            "files": arquivos,
            "telemetry": tel,
        }))
    }

    /// Registra a leitura de um arquivo da skill para o read-before-write sem contar visualização
    /// na telemetria (o Revisor em segundo plano não é uso da skill). Arquivo ausente não falha.
    pub(crate) fn registrar_leitura_interna(
        &self,
        sessao: &str,
        escopo: &EscopoSkill,
        nome: &str,
        arquivo: Option<&str>,
    ) -> Result<(), String> {
        validar_nome(nome)?;
        let relativo = validar_arquivo(arquivo.unwrap_or(ARQUIVO_SKILL))?;
        let caminho = self.pasta_canonica(escopo).join(nome).join(&relativo);
        if let Ok(bytes) = fs::read(&caminho) {
            self.registrar_leitura(sessao, &caminho, &bytes);
        }
        Ok(())
    }

    /// Aplica `create`, `patch`, `write_file`, `remove_file` ou `archive`.
    pub fn mutar(
        &self,
        origem: &str,
        sessao: &str,
        escopo: &EscopoSkill,
        pedido: &PedidoSkill,
    ) -> Result<Value, String> {
        validar_nome(&pedido.nome)?;
        let _guarda = self.trava.lock().unwrap_or_else(PoisonError::into_inner);
        let pasta = self.pasta_canonica(escopo).join(&pedido.nome);
        if pedido.acao != "create" {
            if !pasta.join(ARQUIVO_SKILL).is_file() || !self.eh_aprendida(escopo, &pasta) {
                return Err(format!(
                    "a Skill aprendida \"{}\" não existe no escopo {} (skills manuais não são alteradas pelo app)",
                    pedido.nome,
                    escopo.id()
                ));
            }
            if telemetria::ler(&pasta).locked {
                return Err(format!(
                    "a skill \"{}\" está travada (locked): destrave no app antes de alterar",
                    pedido.nome
                ));
            }
        }
        let rodada = pedido
            .rodada
            .clone()
            .unwrap_or_else(|| uuid::Uuid::new_v4().to_string());
        let (arquivo, mutacoes, avisos) = match pedido.acao.as_str() {
            "create" => self.criar(origem, escopo, &pasta, pedido, &rodada)?,
            "patch" => self.corrigir(origem, sessao, escopo, &pasta, pedido, &rodada)?,
            "write_file" => self.gravar_arquivo(origem, sessao, escopo, &pasta, pedido, &rodada)?,
            "remove_file" => self.remover_arquivo(origem, sessao, escopo, &pasta, pedido, &rodada)?,
            "archive" => {
                let skill_md = pasta.join(ARQUIVO_SKILL);
                let atual = fs::read(&skill_md).map_err(|e| e.to_string())?;
                self.exigir_leitura(sessao, &skill_md, &atual)?;
                let (id, destino, espelhos) =
                    self.arquivar_sem_trava(origem, escopo, &pedido.nome, &rodada, None)?;
                let mutacoes = vec![id];
                return Ok(json!({
                    "ok": true,
                    "action": "archive",
                    "skill": pedido.nome,
                    "scope": escopo.id(),
                    "archived_to": caminho_texto(&destino),
                    "mutations": mutacoes,
                    "mirrors": espelhos,
                }));
            }
            outra => {
                return Err(format!(
                    "`action` desconhecida \"{outra}\": use read, create, patch, write_file, remove_file ou archive"
                ))
            }
        };
        // Telemetria (nunca no frontmatter).
        let mut tel = telemetria::ler(&pasta);
        if pedido.acao == "create" {
            tel.created_by = Some(origem.to_string());
            tel.created_at = Some(telemetria::agora());
            let pedida = pedido
                .proveniencia
                .as_deref()
                .and_then(telemetria::normalizar_proveniencia)
                .filter(|p| *p == telemetria::PROVENIENCIA_LEARN);
            tel.provenance = Some(
                pedida
                    .unwrap_or(telemetria::PROVENIENCIA_AGENTE)
                    .to_string(),
            );
        } else {
            tel.patch_count += 1;
        }
        tel.tocar();
        telemetria::gravar(&pasta, &tel).map_err(|e| e.to_string())?;
        let espelhos = self.espelhar_skill(escopo, &pedido.nome);
        Ok(json!({
            "ok": true,
            "action": pedido.acao,
            "skill": pedido.nome,
            "scope": escopo.id(),
            "path": arquivo,
            "mutations": mutacoes,
            "warnings": avisos,
            "mirrors": espelhos,
        }))
    }

    fn varrer_texto(&self, texto: &str) -> Result<String, String> {
        let redator = self.redator();
        varrer(texto, redator.as_ref()).map(|v| v.texto)
    }

    fn numero_references(pasta: &Path) -> usize {
        espelho::arquivos_da_skill(pasta)
            .iter()
            .filter(|(r, _)| r.starts_with("references/"))
            .count()
    }

    #[allow(clippy::too_many_arguments)]
    fn gravar_registrado(
        &self,
        origem: &str,
        escopo: &EscopoSkill,
        nome: &str,
        relativo: &str,
        acao: &str,
        rodada: &str,
        antes: Option<&[u8]>,
        depois: Option<&[u8]>,
        caminho: &Path,
    ) -> Result<String, String> {
        match depois {
            Some(bytes) => gravar_atomico(caminho, bytes).map_err(|e| e.to_string())?,
            None => fs::remove_file(caminho).map_err(|e| e.to_string())?,
        }
        let entrada = self
            .registro
            .registrar(
                NovaMutacao {
                    origem: origem.to_string(),
                    tipo_alvo: TIPO_ALVO_SKILL.to_string(),
                    alvo: self.alvo(escopo, nome, relativo),
                    acao: acao.to_string(),
                    resumo: format!("skill {nome} ({}): {acao} {relativo}", escopo.id()),
                    rodada: Some(rodada.to_string()),
                },
                antes,
                depois,
            )
            .map_err(|e| e.to_string())?;
        Ok(entrada.id)
    }

    fn criar(
        &self,
        origem: &str,
        escopo: &EscopoSkill,
        pasta: &Path,
        pedido: &PedidoSkill,
        rodada: &str,
    ) -> Result<(String, Vec<String>, Vec<String>), String> {
        if pasta.exists() {
            return Err(
                if self.eh_aprendida(escopo, pasta) && pasta.join(ARQUIVO_SKILL).is_file() {
                    format!(
                        "a skill \"{}\" já existe: use read e depois patch",
                        pedido.nome
                    )
                } else {
                    format!(
                    "já existe uma pasta \"{}\" que não é uma Skill aprendida (skill manual): escolha outro nome",
                    pedido.nome
                )
                },
            );
        }
        // Nunca sombrear uma skill manual com o mesmo nome nas pastas dos agentes.
        for (agente, destino) in self.destinos(escopo) {
            let alvo = destino.join(&pedido.nome);
            if alvo.exists() && !espelho::eh_do_app(&alvo) {
                return Err(format!(
                    "já existe uma skill manual \"{}\" em {} ({agente}): escolha outro nome",
                    pedido.nome,
                    caminho_texto(&destino)
                ));
            }
        }
        let corpo = pedido
            .conteudo
            .as_deref()
            .map(str::trim)
            .filter(|c| !c.is_empty())
            .ok_or("create precisa de `content` (corpo do SKILL.md em Markdown)")?;
        let texto = if corpo.starts_with("---") {
            let nome = linter::campo_frontmatter(corpo, "name");
            if nome.as_deref() != Some(pedido.nome.as_str()) {
                return Err(format!(
                    "o `name` do frontmatter precisa ser \"{}\"",
                    pedido.nome
                ));
            }
            let descricao = linter::campo_frontmatter(corpo, "description").unwrap_or_default();
            linter::validar_descricao(&descricao)?;
            format!("{corpo}\n")
        } else {
            let descricao = pedido.descricao.as_deref().unwrap_or("").trim().to_string();
            linter::validar_descricao(&descricao)?;
            format!(
                "---\nname: {}\ndescription: {}\n---\n\n{corpo}\n",
                pedido.nome,
                serde_json::to_string(&descricao).unwrap_or_default()
            )
        };
        let texto = self.varrer_texto(&texto)?;
        if texto.len() > LIMITE_ARQUIVO {
            return Err(format!(
                "SKILL.md grande demais (máximo {LIMITE_ARQUIVO} bytes)"
            ));
        }
        let caminho = pasta.join(ARQUIVO_SKILL);
        let id = self.gravar_registrado(
            origem,
            escopo,
            &pedido.nome,
            ARQUIVO_SKILL,
            "create",
            rodada,
            None,
            Some(texto.as_bytes()),
            &caminho,
        )?;
        if let EscopoSkill::Repositorio(_) = escopo {
            espelho::gravar_marca(
                pasta,
                &espelho::Marca {
                    origem: espelho::ORIGEM_MARCA.to_string(),
                    escopo: "repo".to_string(),
                    skill: pedido.nome.clone(),
                    papel: "canonica".to_string(),
                    hash: None,
                },
            )?;
        }
        Ok((
            ARQUIVO_SKILL.to_string(),
            vec![id],
            linter::avisos(&texto, 0),
        ))
    }

    fn corrigir(
        &self,
        origem: &str,
        sessao: &str,
        escopo: &EscopoSkill,
        pasta: &Path,
        pedido: &PedidoSkill,
        rodada: &str,
    ) -> Result<(String, Vec<String>, Vec<String>), String> {
        let relativo = validar_arquivo(pedido.arquivo.as_deref().unwrap_or(ARQUIVO_SKILL))?;
        let caminho = pasta.join(&relativo);
        let atual = fs::read(&caminho)
            .map_err(|_| format!("o arquivo \"{relativo}\" não existe na skill"))?;
        self.exigir_leitura(sessao, &caminho, &atual)?;
        let antes = String::from_utf8_lossy(&atual).into_owned();
        let mut novo = antes.clone();
        if let Some(velho) = pedido.texto_antigo.as_deref().filter(|t| !t.is_empty()) {
            match novo.matches(velho).count() {
                0 => return Err("`old_text` não aparece no arquivo".to_string()),
                1 => novo = novo.replacen(velho, pedido.texto_novo.as_deref().unwrap_or(""), 1),
                n => {
                    return Err(format!(
                        "`old_text` aparece {n} vezes: inclua mais contexto para ficar único"
                    ))
                }
            }
        }
        if let Some(descricao) = pedido.descricao.as_deref() {
            if relativo != ARQUIVO_SKILL {
                return Err("`description` só vale no SKILL.md".to_string());
            }
            linter::validar_descricao(descricao)?;
            novo = trocar_descricao(&novo, descricao.trim())?;
        }
        if novo == antes {
            return Err("nada a mudar: envie `old_text` + `new_text` ou `description`".to_string());
        }
        if relativo == ARQUIVO_SKILL {
            if linter::campo_frontmatter(&novo, "name").as_deref() != Some(pedido.nome.as_str()) {
                return Err(
                    "o `name` do frontmatter não pode mudar (renomear = criar outra skill)"
                        .to_string(),
                );
            }
            let desc_antes = linter::campo_frontmatter(&antes, "description");
            let desc_depois = linter::campo_frontmatter(&novo, "description").unwrap_or_default();
            if desc_antes.as_deref() != Some(desc_depois.as_str()) {
                linter::validar_descricao(&desc_depois)?;
            }
        }
        let novo = self.varrer_texto(&novo)?;
        if novo.len() > LIMITE_ARQUIVO {
            return Err(format!(
                "arquivo grande demais (máximo {LIMITE_ARQUIVO} bytes)"
            ));
        }
        let id = self.gravar_registrado(
            origem,
            escopo,
            &pedido.nome,
            &relativo,
            "patch",
            rodada,
            Some(&atual),
            Some(novo.as_bytes()),
            &caminho,
        )?;
        self.registrar_leitura(sessao, &caminho, novo.as_bytes());
        let avisos = if relativo == ARQUIVO_SKILL {
            linter::avisos(&novo, Self::numero_references(pasta))
        } else {
            linter::avisos_texto(&novo)
        };
        Ok((relativo, vec![id], avisos))
    }

    fn gravar_arquivo(
        &self,
        origem: &str,
        sessao: &str,
        escopo: &EscopoSkill,
        pasta: &Path,
        pedido: &PedidoSkill,
        rodada: &str,
    ) -> Result<(String, Vec<String>, Vec<String>), String> {
        let relativo = validar_arquivo(pedido.arquivo.as_deref().unwrap_or(""))?;
        if relativo == ARQUIVO_SKILL {
            return Err("para o SKILL.md use `patch` (com read antes)".to_string());
        }
        let conteudo = pedido
            .conteudo
            .as_deref()
            .ok_or("write_file precisa de `content`")?;
        let caminho = pasta.join(&relativo);
        let atual = ler_opcional(&caminho).map_err(|e| e.to_string())?;
        if let Some(bytes) = &atual {
            self.exigir_leitura(sessao, &caminho, bytes)?;
        }
        let texto = self.varrer_texto(conteudo)?;
        if texto.len() > LIMITE_ARQUIVO {
            return Err(format!(
                "arquivo grande demais (máximo {LIMITE_ARQUIVO} bytes)"
            ));
        }
        let id = self.gravar_registrado(
            origem,
            escopo,
            &pedido.nome,
            &relativo,
            "write_file",
            rodada,
            atual.as_deref(),
            Some(texto.as_bytes()),
            &caminho,
        )?;
        self.registrar_leitura(sessao, &caminho, texto.as_bytes());
        let mut avisos = linter::avisos_texto(&texto);
        if relativo.starts_with("references/") {
            let skill_md = fs::read_to_string(pasta.join(ARQUIVO_SKILL)).unwrap_or_default();
            avisos.extend(
                linter::avisos(&skill_md, Self::numero_references(pasta))
                    .into_iter()
                    .filter(|a| a.starts_with("references/")),
            );
        }
        Ok((relativo, vec![id], avisos))
    }

    fn remover_arquivo(
        &self,
        origem: &str,
        sessao: &str,
        escopo: &EscopoSkill,
        pasta: &Path,
        pedido: &PedidoSkill,
        rodada: &str,
    ) -> Result<(String, Vec<String>, Vec<String>), String> {
        let relativo = validar_arquivo(pedido.arquivo.as_deref().unwrap_or(""))?;
        if relativo == ARQUIVO_SKILL {
            return Err("o SKILL.md não pode ser removido: use `archive`".to_string());
        }
        let caminho = pasta.join(&relativo);
        let atual = fs::read(&caminho)
            .map_err(|_| format!("o arquivo \"{relativo}\" não existe na skill"))?;
        self.exigir_leitura(sessao, &caminho, &atual)?;
        let id = self.gravar_registrado(
            origem,
            escopo,
            &pedido.nome,
            &relativo,
            "remove_file",
            rodada,
            Some(&atual),
            None,
            &caminho,
        )?;
        // Subpasta vazia sai junto.
        if let Some(pai) = caminho.parent() {
            if pai != pasta && fs::read_dir(pai).is_ok_and(|mut d| d.next().is_none()) {
                let _ = fs::remove_dir(pai);
            }
        }
        Ok((relativo, vec![id], Vec::new()))
    }

    /// Espelha uma skill nos destinos do escopo (ou remove os espelhos do app se ela não existe
    /// mais).
    pub fn espelhar_skill(&self, escopo: &EscopoSkill, nome: &str) -> Vec<SituacaoEspelho> {
        let origem = self.pasta_canonica(escopo).join(nome);
        if !origem.join(ARQUIVO_SKILL).is_file() || !self.eh_aprendida(escopo, &origem) {
            return self.remover_espelhos(escopo, nome);
        }
        self.destinos(escopo)
            .into_iter()
            .map(|(agente, pasta)| espelho::espelhar(&agente, &origem, &pasta, nome, escopo.id()))
            .collect()
    }

    fn remover_espelhos(&self, escopo: &EscopoSkill, nome: &str) -> Vec<SituacaoEspelho> {
        self.destinos(escopo)
            .into_iter()
            .map(|(agente, pasta)| espelho::remover(&agente, &pasta, nome))
            .collect()
    }

    fn nomes_ativos(&self, escopo: &EscopoSkill) -> Vec<String> {
        let base = self.pasta_canonica(escopo);
        let Ok(entradas) = fs::read_dir(&base) else {
            return Vec::new();
        };
        let mut nomes: Vec<String> = entradas
            .flatten()
            .filter(|e| e.path().join(ARQUIVO_SKILL).is_file())
            .map(|e| e.file_name().to_string_lossy().into_owned())
            .filter(|n| !n.starts_with('.') && validar_nome(n).is_ok())
            .filter(|n| self.eh_aprendida(escopo, &base.join(n)))
            .collect();
        nomes.sort();
        nomes
    }

    /// Sincroniza todas as skills de um escopo e remove os espelhos do app cuja fonte sumiu.
    pub fn sincronizar(&self, escopo: &EscopoSkill) -> Vec<SituacaoEspelho> {
        let _guarda = self.trava.lock().unwrap_or_else(PoisonError::into_inner);
        let nomes = self.nomes_ativos(escopo);
        let mut saida = Vec::new();
        for nome in &nomes {
            saida.extend(self.espelhar_skill(escopo, nome));
        }
        for (agente, pasta) in self.destinos(escopo) {
            let Ok(entradas) = fs::read_dir(&pasta) else {
                continue;
            };
            for entrada in entradas.flatten() {
                let nome = entrada.file_name().to_string_lossy().into_owned();
                if nome.starts_with('.') || nomes.contains(&nome) {
                    continue;
                }
                let pertence = espelho::ler_marca(&entrada.path())
                    .is_some_and(|m| m.papel == "espelho" && m.escopo == escopo.id());
                if pertence {
                    saida.push(espelho::remover(&agente, &pasta, &nome));
                }
            }
        }
        saida
    }

    /// Situação das skills de um escopo (com as arquivadas, se pedido).
    pub fn listar(&self, escopo: &EscopoSkill, com_arquivadas: bool) -> Vec<StatusSkill> {
        let base = self.pasta_canonica(escopo);
        let mut pastas: Vec<(String, PathBuf)> = self
            .nomes_ativos(escopo)
            .into_iter()
            .map(|n| (n.clone(), base.join(n)))
            .collect();
        if com_arquivadas {
            if let Ok(entradas) = fs::read_dir(base.join(PASTA_ARQUIVADAS)) {
                let mut arquivadas: Vec<(String, PathBuf)> = entradas
                    .flatten()
                    .filter(|e| e.path().join(ARQUIVO_SKILL).is_file())
                    .map(|e| (e.file_name().to_string_lossy().into_owned(), e.path()))
                    .collect();
                arquivadas.sort();
                pastas.extend(arquivadas);
            }
        }
        pastas
            .into_iter()
            .map(|(pasta_nome, pasta)| {
                let skill_md = fs::read_to_string(pasta.join(ARQUIVO_SKILL)).unwrap_or_default();
                let mut tel = telemetria::ler(&pasta);
                let arquivada = pasta.parent().and_then(Path::file_name)
                    == Some(std::ffi::OsStr::new(PASTA_ARQUIVADAS));
                if arquivada {
                    tel.state = ESTADO_ARQUIVADA.to_string();
                } else if tel.state == ESTADO_ARQUIVADA {
                    tel.state = ESTADO_ATIVA.to_string();
                }
                let nome = if arquivada {
                    linter::campo_frontmatter(&skill_md, "name")
                        .filter(|n| validar_nome(n).is_ok())
                        .unwrap_or_else(|| pasta_nome.clone())
                } else {
                    pasta_nome.clone()
                };
                let espelhos = if arquivada {
                    Vec::new()
                } else {
                    self.destinos(escopo)
                        .into_iter()
                        .map(|(agente, destino)| {
                            espelho::conferir(&agente, &pasta, &destino, &nome)
                        })
                        .collect()
                };
                StatusSkill {
                    description: linter::campo_frontmatter(&skill_md, "description"),
                    warnings: linter::avisos(&skill_md, Self::numero_references(&pasta)),
                    files: espelho::arquivos_da_skill(&pasta).len(),
                    path: caminho_texto(&pasta),
                    repo: match escopo {
                        EscopoSkill::Repositorio(r) => Some(caminho_texto(r)),
                        EscopoSkill::Global => None,
                    },
                    scope: escopo.id().to_string(),
                    name: nome,
                    folder: pasta_nome,
                    provenance: tel.proveniencia().to_string(),
                    curated: tel.curada(),
                    archived: arquivada,
                    manual: false,
                    origin_agent: None,
                    telemetry: tel,
                    mirrors: espelhos,
                }
            })
            .collect()
    }

    /// Aplica o uso observado nos transcripts (`skill` -> (usos, último momento em ms)) à
    /// telemetria das skills ativas do escopo.
    pub fn aplicar_uso_observado(&self, escopo: &EscopoSkill, usos: &HashMap<String, (i64, i64)>) {
        let _guarda = self.trava.lock().unwrap_or_else(PoisonError::into_inner);
        let base = self.pasta_canonica(escopo);
        for nome in self.nomes_ativos(escopo) {
            let Some((quantidade, ultimo_ms)) = usos.get(&nome) else {
                continue;
            };
            let pasta = base.join(&nome);
            let mut tel = telemetria::ler(&pasta);
            let mut mudou = false;
            let quantidade = u64::try_from(*quantidade).unwrap_or(0);
            if quantidade > tel.use_count {
                tel.use_count = quantidade;
                mudou = true;
                // Uso novo reativa uma skill obsoleta (a Fase 1 do Curador também reativaria).
                if tel.state == ESTADO_OBSOLETA {
                    tel.state = ESTADO_ATIVA.to_string();
                    tel.stale_since = None;
                }
            }
            if let Some(momento) =
                chrono::DateTime::<chrono::Utc>::from_timestamp_millis(*ultimo_ms)
            {
                mudou |= tel.considerar_atividade(
                    &momento.to_rfc3339_opts(chrono::SecondsFormat::Secs, true),
                );
            }
            if mudou {
                let _ = telemetria::gravar(&pasta, &tel);
            }
        }
    }

    /// Desfaz uma mutação de skill do Registro e ressincroniza os espelhos da skill.
    pub fn desfazer(&self, entrada: &EntradaMutacao, origem: &str) -> Resultado<ResultadoDesfazer> {
        let _guarda = self.trava.lock().unwrap_or_else(PoisonError::into_inner);
        let (caminho, escopo, nome) = self.resolver_alvo(&entrada.alvo)?;
        let pasta = self.pasta_canonica(&escopo).join(&nome);
        let pacote_inteiro = entrada.tipo_alvo == pacote::TIPO_ALVO_PACOTE;
        if !pacote_inteiro
            && pasta.join(ARQUIVO_SKILL).is_file()
            && !self.eh_aprendida(&escopo, &pasta)
        {
            return Err(invalido(format!(
                "a pasta \"{nome}\" agora é uma skill manual: o desfazer não mexe nela"
            )));
        }
        let resultado = if entrada.tipo_alvo == TIPO_ALVO_SKILL {
            self.registro
                .desfazer(&entrada.id, &caminho, &ReversorArquivoInteiro, origem)?
        } else {
            self.desfazer_ciclo(entrada, origem, &escopo, &nome, &caminho)?
        };
        // Pasta que ficou sem SKILL.md e só com arquivos ocultos (telemetria, marca) sai.
        if pasta.is_dir()
            && !pasta.join(ARQUIVO_SKILL).is_file()
            && self.eh_aprendida(&escopo, &pasta)
            && espelho::arquivos_da_skill(&pasta).is_empty()
        {
            let _ = fs::remove_dir_all(&pasta);
        }
        // Skill de Repositório restaurada volta a ter a marca de fonte canônica.
        if let EscopoSkill::Repositorio(_) = &escopo {
            if pasta.join(ARQUIVO_SKILL).is_file() && !espelho::eh_do_app(&pasta) {
                let _ = espelho::gravar_marca(
                    &pasta,
                    &espelho::Marca {
                        origem: espelho::ORIGEM_MARCA.to_string(),
                        escopo: "repo".to_string(),
                        skill: nome.clone(),
                        papel: "canonica".to_string(),
                        hash: None,
                    },
                );
            }
        }
        drop(_guarda);
        let _ = self.espelhar_skill(&escopo, &nome);
        Ok(resultado)
    }

    /// Caminho, escopo e nome da skill de um alvo do Registro.
    fn resolver_alvo(&self, alvo: &str) -> Resultado<(PathBuf, EscopoSkill, String)> {
        let prefixo = format!("{PASTA_BIBLIOTECA}/");
        if let Some(resto) = alvo.strip_prefix(&prefixo) {
            let caminho = caminho_no_cofre(&self.cofre, alvo)?;
            let nome = resto.split('/').next().unwrap_or("").to_string();
            validar_nome(&nome).map_err(invalido)?;
            return Ok((caminho, EscopoSkill::Global, nome));
        }
        let marcador = "/.agents/skills/";
        let Some(posicao) = alvo.find(marcador) else {
            return Err(invalido(format!("alvo de skill inválido: {alvo}")));
        };
        let raiz = PathBuf::from(&alvo[..posicao]);
        let resto = &alvo[posicao + marcador.len()..];
        let ok = raiz.is_absolute()
            && Path::new(resto)
                .components()
                .all(|c| matches!(c, Component::Normal(_)));
        if !ok {
            return Err(invalido(format!("alvo de skill inválido: {alvo}")));
        }
        let nome = resto.split('/').next().unwrap_or("").to_string();
        validar_nome(&nome).map_err(invalido)?;
        Ok((PathBuf::from(alvo), EscopoSkill::Repositorio(raiz), nome))
    }
}

/// Troca o valor de `description` no frontmatter (ou acrescenta).
fn trocar_descricao(texto: &str, descricao: &str) -> Result<String, String> {
    let (frontmatter, corpo) = linter::separar_frontmatter(texto);
    let Some(frontmatter) = frontmatter else {
        return Err("o SKILL.md não tem frontmatter".to_string());
    };
    let valor = serde_json::to_string(descricao).unwrap_or_default();
    let mut linhas: Vec<String> = Vec::new();
    let mut trocou = false;
    let mut pulando = false;
    for linha in frontmatter.lines() {
        if pulando {
            if linha.starts_with(' ') || linha.starts_with('\t') {
                continue;
            }
            pulando = false;
        }
        if let Some(resto) = linha.strip_prefix("description:") {
            linhas.push(format!("description: {valor}"));
            trocou = true;
            pulando = matches!(resto.trim(), ">" | "|" | ">-" | "|-");
            continue;
        }
        linhas.push(linha.to_string());
    }
    if !trocou {
        linhas.push(format!("description: {valor}"));
    }
    Ok(format!("---\n{}\n---\n{corpo}", linhas.join("\n")))
}

#[cfg(test)]
mod testes {
    use super::*;

    #[test]
    fn valida_nome_e_arquivo() {
        assert!(validar_nome("publicar-release").is_ok());
        assert!(validar_nome("Publicar").is_err());
        assert!(validar_nome("../x").is_err());
        assert_eq!(validar_arquivo("SKILL.md").unwrap(), "SKILL.md");
        assert_eq!(
            validar_arquivo("references\\api.md").unwrap(),
            "references/api.md"
        );
        assert!(validar_arquivo("references").is_err());
        assert!(validar_arquivo("outra/x.md").is_err());
        assert!(validar_arquivo("references/../SKILL.md").is_err());
        assert!(validar_arquivo("references/.usage.json").is_err());
        assert!(validar_arquivo("C:/x").is_err());
    }

    #[test]
    fn troca_a_descricao_no_frontmatter() {
        let t = "---\nname: a\ndescription: >\n  velha\n  longa\nextra: 1\n---\ncorpo\n";
        let novo = trocar_descricao(t, "Nova curta").unwrap();
        assert_eq!(
            linter::campo_frontmatter(&novo, "description").unwrap(),
            "Nova curta"
        );
        assert_eq!(linter::campo_frontmatter(&novo, "extra").unwrap(), "1");
        assert!(novo.ends_with("---\ncorpo\n"));
    }
}
