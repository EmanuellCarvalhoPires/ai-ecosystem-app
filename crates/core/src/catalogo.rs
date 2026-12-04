//! Catálogo federado de tools, lido dos tools.db dos plugins do Obsidian.
//! Sugestão do id certo quando o agente chama uma tool que não existe.

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime};

use rusqlite::{Connection, OpenFlags};
use serde_json::{json, Value};

/// Ids das tools de descoberta do plugin, que não estão em nenhum tools.db.
pub const TOOLS_DESCOBERTA: [&str; 3] = ["tools_find", "tools_describe", "tools_run"];

/// Uma tool do catálogo federado.
#[derive(Debug, Clone, PartialEq, serde::Serialize)]
pub struct ToolCatalogo {
    /// Id da tool (coluna name).
    pub id: String,
    /// Id do módulo dono da tool.
    pub modulo: String,
    /// Título amigável, se houver.
    pub titulo: Option<String>,
    /// Resumo de uma linha.
    pub resumo: String,
    /// Descrição completa.
    pub descricao: String,
    /// Categoria da tool.
    pub categoria: String,
    /// Efeito: leitura, cofre ou externo.
    pub efeito: String,
    /// Exposição: indice, fixa ou descoberta.
    pub exposicao: String,
    /// Tipo: tool, api, script ou template.
    pub kind: String,
    /// JSON Schema dos argumentos; None se ausente ou inválido.
    pub schema: Option<Value>,
    /// Id da tool que substitui esta, quando ela é obsoleta.
    pub substituta: Option<String>,
}

/// Extrai o id da substituta de um resumo do tipo "Obsoleta: use <id> (...)".
fn extrair_substituta(resumo: &str) -> Option<String> {
    const PREFIXO: &str = "obsoleta: use ";
    let minusculo = resumo.to_ascii_lowercase();
    if !minusculo.starts_with(PREFIXO) {
        return None;
    }
    let id: String = resumo[PREFIXO.len()..]
        .chars()
        .take_while(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || *c == '_')
        .collect();
    if id.is_empty() {
        None
    } else {
        Some(id)
    }
}

/// As três tools de descoberta, sempre presentes no catálogo.
pub fn schemas_descoberta() -> Vec<ToolCatalogo> {
    let item = |id: &str, resumo: &str, efeito: &str, schema: Value| ToolCatalogo {
        id: id.to_string(),
        modulo: "ai-ecosystem".to_string(),
        titulo: None,
        resumo: resumo.to_string(),
        descricao: resumo.to_string(),
        categoria: "descoberta".to_string(),
        efeito: efeito.to_string(),
        exposicao: "descoberta".to_string(),
        kind: "tool".to_string(),
        schema: Some(schema),
        substituta: None,
    };
    vec![
        item(
            "tools_find",
            "Busca tools no índice federado",
            "leitura",
            json!({"type":"object","properties":{"q":{"type":"string"},"tag":{"type":"string"},"categoria":{"type":"string"},"modulo":{"type":"string"},"kind":{"type":"string","enum":["tool","script","template","api"]},"efeito":{"type":"string","enum":["leitura","cofre","externo"]},"limit":{"type":"integer","minimum":1,"maximum":50,"default":10}}}),
        ),
        item(
            "tools_describe",
            "Schema e documentação de tools",
            "leitura",
            json!({"type":"object","properties":{"id":{"type":"string"},"ids":{"type":"array","items":{"type":"string"},"maxItems":20},"full":{"type":"boolean","default":false}}}),
        ),
        item(
            "tools_run",
            "Executa uma tool do índice pelo id",
            "externo",
            json!({"type":"object","properties":{"id":{"type":"string"},"args":{"type":"object"},"calls":{"type":"array","maxItems":10,"items":{"type":"object","properties":{"id":{"type":"string"},"args":{"type":"object"}},"required":["id"]}}}}),
        ),
    ]
}

/// Nome amigável de um módulo; módulos desconhecidos devolvem o próprio id.
pub fn nome_do_modulo(modulo: &str) -> String {
    match modulo {
        "ai-ecosystem" => "AI Ecosystem",
        "ai-ecosystem-scripts" => "AI Ecosystem Scripts",
        "ai-ecosystem-notas" => "AI Ecosystem Notas",
        "ai-ecosystem-notificacoes" => "Notificações do app",
        "ai-ecosystem-sticky" => "Sticky Notes e Foco",
        "ai-ecosystem-codigo" => "Grafo de código",
        "ai-git-tools" => "AI Git Tools",
        "ai-kanban" => "AI Kanban",
        "ai-log-manager" => "AI Log Manager",
        "ai-scripts" => "AI Scripts",
        "ai-templates" => "AI Templates",
        "ai-vault-search" => "AI Vault Search",
        "environment-variables" => "Environment Keys",
        outro => outro,
    }
    .to_string()
}

type Carimbo = (Option<SystemTime>, Option<SystemTime>);

/// Catálogo federado em memória.
pub struct Catalogo {
    tools: BTreeMap<String, ToolCatalogo>,
    /// Tools dos módulos nativos; valem onde o plugin não tem a mesma tool ou onde assumiram posse.
    nativas: BTreeMap<String, ToolCatalogo>,
    /// Ids de tools nativas que substituem entradas do plugin com o mesmo id.
    assumidas: BTreeSet<String>,
    /// Módulos cujas tools ficam ocultas do catálogo enquanto rodam sem tools no serviço.
    ocultos: BTreeSet<String>,
    /// Ids de tools pertencentes aos módulos atualmente ocultos.
    ids_ocultos: BTreeSet<String>,
    carimbos: BTreeMap<PathBuf, Carimbo>,
    pasta_plugins: Option<PathBuf>,
    avisos: Vec<String>,
}

fn mtime(caminho: &Path) -> Option<SystemTime> {
    std::fs::metadata(caminho).and_then(|m| m.modified()).ok()
}

/// Lista os tools.db (ordem alfabética das subpastas) com seus carimbos.
fn listar_bancos(pasta_plugins: &Path) -> BTreeMap<PathBuf, Carimbo> {
    let mut mapa = BTreeMap::new();
    let Ok(entradas) = std::fs::read_dir(pasta_plugins) else {
        return mapa;
    };
    for entrada in entradas.flatten() {
        let banco = entrada.path().join("tools.db");
        if banco.is_file() {
            let mut wal = banco.clone().into_os_string();
            wal.push("-wal");
            let wal = PathBuf::from(wal);
            mapa.insert(banco.clone(), (mtime(&banco), mtime(&wal)));
        }
    }
    mapa
}

const CONSULTA: &str = "SELECT name, module_id, title, description, categoria, resumo, efeito, exposicao, kind, input_schema FROM tools";

fn consultar(conexao: &Connection) -> rusqlite::Result<Vec<ToolCatalogo>> {
    let mut stmt = conexao.prepare(CONSULTA)?;
    let linhas = stmt.query_map([], |l| {
        let resumo: String = l.get(5)?;
        let schema_texto: Option<String> = l.get(9)?;
        Ok(ToolCatalogo {
            id: l.get(0)?,
            modulo: l.get(1)?,
            titulo: l.get(2)?,
            descricao: l.get(3)?,
            categoria: l.get(4)?,
            substituta: extrair_substituta(&resumo),
            resumo,
            efeito: l.get(6)?,
            exposicao: l.get(7)?,
            kind: l.get(8)?,
            schema: schema_texto.and_then(|t| serde_json::from_str(&t).ok()),
        })
    })?;
    linhas.collect()
}

fn ler_normal(caminho: &Path) -> rusqlite::Result<Vec<ToolCatalogo>> {
    let conexao = Connection::open_with_flags(
        caminho,
        OpenFlags::SQLITE_OPEN_READ_ONLY | OpenFlags::SQLITE_OPEN_NO_MUTEX,
    )?;
    conexao.busy_timeout(Duration::from_secs(3))?;
    consultar(&conexao)
}

fn ler_imutavel(caminho: &Path) -> rusqlite::Result<Vec<ToolCatalogo>> {
    let texto = caminho
        .to_string_lossy()
        .replace('\\', "/")
        .replace('%', "%25")
        .replace('?', "%3f")
        .replace('#', "%23")
        .replace(' ', "%20");
    let uri = format!("file:{texto}?immutable=1");
    let conexao = Connection::open_with_flags(
        uri,
        OpenFlags::SQLITE_OPEN_READ_ONLY
            | OpenFlags::SQLITE_OPEN_URI
            | OpenFlags::SQLITE_OPEN_NO_MUTEX,
    )?;
    conexao.busy_timeout(Duration::from_secs(3))?;
    consultar(&conexao)
}

impl Catalogo {
    /// Catálogo do app: só as tools de descoberta e, depois, as dos módulos nativos.
    /// Não lê `tools.db` dos plugins do Obsidian.
    pub fn carregar(_pasta_cofre: &Path) -> Catalogo {
        let mut tools = BTreeMap::new();
        for t in schemas_descoberta() {
            tools.insert(t.id.clone(), t);
        }
        Catalogo {
            tools,
            nativas: BTreeMap::new(),
            assumidas: BTreeSet::new(),
            ocultos: BTreeSet::new(),
            ids_ocultos: BTreeSet::new(),
            carimbos: BTreeMap::new(),
            pasta_plugins: None,
            avisos: Vec::new(),
        }
    }

    /// Catálogo em memória (sem pasta de plugins), útil em testes. Inclui as de descoberta.
    pub fn a_partir_de(tools: Vec<ToolCatalogo>) -> Catalogo {
        let mut mapa = BTreeMap::new();
        for t in tools.into_iter().chain(schemas_descoberta()) {
            mapa.insert(t.id.clone(), t);
        }
        Catalogo {
            tools: mapa,
            nativas: BTreeMap::new(),
            assumidas: BTreeSet::new(),
            ocultos: BTreeSet::new(),
            ids_ocultos: BTreeSet::new(),
            carimbos: BTreeMap::new(),
            pasta_plugins: None,
            avisos: Vec::new(),
        }
    }

    /// Recalcula a lista de ids ocultos a partir das tools carregadas e dos módulos ocultos.
    fn atualizar_ids_ocultos(&mut self) {
        self.ids_ocultos = self
            .tools
            .values()
            .filter(|t| self.ocultos.contains(&t.modulo))
            .map(|t| t.id.clone())
            .collect();
    }

    /// Oculta do catálogo todas as tools de `modulo`.
    pub fn ocultar_modulo(&mut self, modulo: &str) {
        if self.ocultos.insert(modulo.to_string()) {
            self.atualizar_ids_ocultos();
        }
    }

    /// Volta a exibir no catálogo as tools de `modulo`.
    pub fn mostrar_modulo(&mut self, modulo: &str) {
        if self.ocultos.remove(modulo) {
            self.atualizar_ids_ocultos();
        }
    }

    /// Indica se `id` pertence a um módulo atualmente oculto do catálogo.
    pub fn esta_oculta(&self, id: &str) -> bool {
        self.ids_ocultos.contains(id)
    }

    /// Guarda as tools dos módulos nativos e as insere onde o id ainda não existe
    /// (a tool do plugin, quando existe, continua valendo).
    pub fn registrar_nativas(&mut self, tools: Vec<ToolCatalogo>) {
        for t in tools {
            self.nativas.insert(t.id.clone(), t);
        }
        self.inserir_nativas();
    }

    /// Guarda as tools dos módulos nativos com posse assumida e sobrescreve as entradas do
    /// plugin que tenham o mesmo id.
    pub fn registrar_nativas_assumidas(&mut self, tools: Vec<ToolCatalogo>) {
        for t in tools {
            self.assumidas.insert(t.id.clone());
            self.nativas.insert(t.id.clone(), t);
        }
        self.inserir_nativas();
    }

    /// Insere no mapa de tools as nativas que faltam, ou sobrescreve as assumidas.
    fn inserir_nativas(&mut self) {
        for (id, t) in &self.nativas {
            if self.assumidas.contains(id) || !self.tools.contains_key(id) {
                self.tools.insert(id.clone(), t.clone());
            }
        }
        self.atualizar_ids_ocultos();
    }

    fn ler_tudo(&mut self) {
        self.tools.clear();
        self.avisos.clear();
        let Some(pasta) = self.pasta_plugins.clone() else {
            self.inserir_nativas();
            return;
        };
        self.carimbos = listar_bancos(&pasta);
        for banco in self.carimbos.keys() {
            let lidas = match ler_normal(banco).or_else(|_| ler_imutavel(banco)) {
                Ok(l) => l,
                Err(e) => {
                    self.avisos
                        .push(format!("Não consegui ler {}: {e}", banco.display()));
                    continue;
                }
            };
            for t in lidas {
                self.tools.insert(t.id.clone(), t);
            }
        }
        for t in schemas_descoberta() {
            self.tools.insert(t.id.clone(), t);
        }
        self.inserir_nativas();
    }

    /// Recarrega se a lista de bancos ou algum carimbo mudou. Devolve true se recarregou.
    pub fn recarregar_se_mudou(&mut self) -> bool {
        let Some(pasta) = self.pasta_plugins.clone() else {
            return false;
        };
        if listar_bancos(&pasta) == self.carimbos {
            return false;
        }
        self.ler_tudo();
        true
    }

    /// Busca uma tool pelo id.
    pub fn obter(&self, id: &str) -> Option<&ToolCatalogo> {
        self.tools
            .get(id)
            .filter(|t| !self.ocultos.contains(&t.modulo))
    }

    /// Todas as tools, ordenadas por id.
    pub fn todas(&self) -> impl Iterator<Item = &ToolCatalogo> {
        self.tools
            .values()
            .filter(|t| !self.ocultos.contains(&t.modulo))
    }

    /// Tools de exposição "fixa", ordenadas por id.
    pub fn fixas(&self) -> Vec<&ToolCatalogo> {
        self.todas().filter(|t| t.exposicao == "fixa").collect()
    }

    /// AIE-54: tools de `EXPOSTAS_PADRAO` presentes no catálogo (e não ocultas), na ordem da lista.
    pub fn padrao(&self) -> Vec<&ToolCatalogo> {
        crate::unificacao::EXPOSTAS_PADRAO
            .iter()
            .filter_map(|id| self.obter(id))
            .collect()
    }

    /// Módulos distintos, ordenados.
    pub fn modulos(&self) -> Vec<String> {
        let mut m: Vec<String> = self.todas().map(|t| t.modulo.clone()).collect();
        m.sort();
        m.dedup();
        m
    }

    /// Quantidade de tools do módulo, sem contar as de descoberta.
    pub fn contar_do_modulo(&self, modulo: &str) -> usize {
        self.todas()
            .filter(|t| t.modulo == modulo && !TOOLS_DESCOBERTA.contains(&t.id.as_str()))
            .count()
    }

    /// Avisos de bancos que não puderam ser lidos.
    pub fn avisos(&self) -> &[String] {
        &self.avisos
    }
}

#[cfg(test)]
mod testes {
    use super::*;

    const CRIAR: &str = "CREATE TABLE tools (name TEXT PRIMARY KEY, module_id TEXT NOT NULL, title TEXT, description TEXT NOT NULL DEFAULT '', categoria TEXT NOT NULL DEFAULT '', resumo TEXT NOT NULL DEFAULT '', efeito TEXT NOT NULL DEFAULT 'externo', exposicao TEXT NOT NULL DEFAULT 'indice', aprovacao TEXT, input_schema TEXT, hash TEXT NOT NULL, updated_at INTEGER NOT NULL, kind TEXT NOT NULL DEFAULT 'tool', exemplo_json TEXT)";

    fn pasta_modulo(cofre: &Path, modulo: &str) -> PathBuf {
        let p = cofre
            .join(".obsidian")
            .join("plugins")
            .join(modulo)
            .join("tools.db");
        std::fs::create_dir_all(p.parent().unwrap()).unwrap();
        p
    }

    fn inserir(
        cofre: &Path,
        modulo: &str,
        nome: &str,
        resumo: &str,
        exposicao: &str,
        schema: Option<&str>,
    ) {
        let p = pasta_modulo(cofre, modulo);
        let c = Connection::open(&p).unwrap();
        c.execute_batch(CRIAR).ok();
        c.execute(
            "INSERT INTO tools (name, module_id, resumo, exposicao, input_schema, hash, updated_at) VALUES (?1, ?2, ?3, ?4, ?5, 'h', 0)",
            rusqlite::params![nome, modulo, resumo, exposicao, schema],
        )
        .unwrap();
    }

    #[test]
    fn carrega_tool_com_modulo_e_schema() {
        let d = tempfile::tempdir().unwrap();
        inserir(
            d.path(),
            "ai-kanban",
            "kanban_list_boards",
            "Lista quadros",
            "indice",
            Some(r#"{"type":"object","properties":{"board":{"type":"string"}}}"#),
        );
        let cat = Catalogo::carregar(d.path());
        let t = cat.obter("kanban_list_boards").unwrap();
        assert_eq!(t.modulo, "ai-kanban");
        assert_eq!(
            t.schema,
            Some(json!({"type":"object","properties":{"board":{"type":"string"}}}))
        );
        assert!(cat.avisos().is_empty());
        assert_eq!(cat.contar_do_modulo("ai-kanban"), 1);
    }

    #[test]
    fn cofre_sem_plugins_tem_so_descoberta() {
        let d = tempfile::tempdir().unwrap();
        let cat = Catalogo::carregar(d.path());
        assert_eq!(cat.todas().count(), 3);
        assert!(cat.avisos().is_empty());
    }

    #[test]
    fn banco_sem_tabela_e_pulado_com_aviso() {
        let d = tempfile::tempdir().unwrap();
        let p = pasta_modulo(d.path(), "ai-vazio");
        Connection::open(&p).unwrap();
        let cat = Catalogo::carregar(d.path());
        assert_eq!(cat.todas().count(), 3);
        assert_eq!(cat.avisos().len(), 1);
        assert!(cat.avisos()[0].starts_with("Não consegui ler "));
    }

    #[test]
    fn obsoleta_aponta_substituta() {
        let d = tempfile::tempdir().unwrap();
        inserir(
            d.path(),
            "ai-log-manager",
            "logs_create",
            "Obsoleta: use logs_set (mesmos argumentos)",
            "indice",
            None,
        );
        let cat = Catalogo::carregar(d.path());
        assert_eq!(
            cat.obter("logs_create").unwrap().substituta,
            Some("logs_set".to_string())
        );
        assert_eq!(cat.obter("logs_create").unwrap().schema, None);
    }

    #[test]
    fn recarrega_quando_o_banco_muda() {
        let d = tempfile::tempdir().unwrap();
        inserir(d.path(), "ai-kanban", "kanban_a", "A", "indice", None);
        let mut cat = Catalogo::carregar(d.path());
        assert!(!cat.recarregar_se_mudou());
        std::thread::sleep(Duration::from_millis(1100));
        inserir(d.path(), "ai-kanban", "kanban_b", "B", "indice", None);
        assert!(cat.recarregar_se_mudou());
        assert!(cat.obter("kanban_b").is_some());
        assert!(!cat.recarregar_se_mudou());
    }

    fn nativa(id: &str) -> ToolCatalogo {
        ToolCatalogo {
            id: id.to_string(),
            modulo: "ai-vault-search".to_string(),
            titulo: None,
            resumo: "Nativa".to_string(),
            descricao: "Tool nativa".to_string(),
            categoria: "busca".to_string(),
            efeito: "leitura".to_string(),
            exposicao: "fixa".to_string(),
            kind: "tool".to_string(),
            schema: None,
            substituta: None,
        }
    }

    #[test]
    fn nativa_entra_so_onde_falta_e_sobrevive_ao_recarregar() {
        // Sem a tool search no plugin: a nativa entra.
        let d = tempfile::tempdir().unwrap();
        inserir(d.path(), "ai-kanban", "kanban_a", "A", "indice", None);
        let mut cat = Catalogo::carregar(d.path());
        assert!(cat.obter("search").is_none());
        cat.registrar_nativas(vec![nativa("search")]);
        assert_eq!(cat.obter("search").unwrap().resumo, "Nativa");
        assert_eq!(cat.contar_do_modulo("ai-vault-search"), 1);

        // Depois de ler os bancos de novo, a nativa continua.
        cat.ler_tudo();
        assert_eq!(cat.obter("search").unwrap().resumo, "Nativa");
        assert!(cat.obter("kanban_a").is_some());

        // Com a tool do plugin: mantém a do plugin.
        let d2 = tempfile::tempdir().unwrap();
        inserir(
            d2.path(),
            "ai-vault-search",
            "search",
            "Do plugin",
            "fixa",
            None,
        );
        let mut cat2 = Catalogo::carregar(d2.path());
        cat2.registrar_nativas(vec![nativa("search"), nativa("find")]);
        assert_eq!(cat2.obter("search").unwrap().resumo, "Do plugin");
        assert_eq!(cat2.obter("find").unwrap().resumo, "Nativa");
        cat2.ler_tudo();
        assert_eq!(cat2.obter("search").unwrap().resumo, "Do plugin");
        assert_eq!(cat2.obter("find").unwrap().resumo, "Nativa");
    }

    #[test]
    fn nativa_assumida_substitui_entrada_do_plugin_e_sobrevive_a_ler_tudo() {
        let d = tempfile::tempdir().unwrap();
        inserir(
            d.path(),
            "ai-ecosystem",
            "jira_get_issue",
            "Do plugin",
            "indice",
            None,
        );
        let mut cat = Catalogo::carregar(d.path());
        assert_eq!(cat.obter("jira_get_issue").unwrap().modulo, "ai-ecosystem");

        let mut assumida = nativa("jira_get_issue");
        assumida.modulo = "environment-variables".to_string();
        assumida.resumo = "Do nativo".to_string();
        cat.registrar_nativas_assumidas(vec![assumida]);

        let entrada = cat.obter("jira_get_issue").unwrap();
        assert_eq!(entrada.modulo, "environment-variables");
        assert_eq!(entrada.resumo, "Do nativo");

        // Depois de ler os bancos de novo, a nativa assumida continua substituindo a do plugin.
        cat.ler_tudo();
        let entrada = cat.obter("jira_get_issue").unwrap();
        assert_eq!(entrada.modulo, "environment-variables");
        assert_eq!(entrada.resumo, "Do nativo");
    }

    #[test]
    fn fixas_e_modulos_ordenados() {
        let d = tempfile::tempdir().unwrap();
        inserir(d.path(), "ai-kanban", "kanban_z", "Z", "fixa", None);
        inserir(d.path(), "ai-kanban", "kanban_a", "A", "fixa", None);
        inserir(d.path(), "ai-git-tools", "git_x", "X", "indice", None);
        let cat = Catalogo::carregar(d.path());
        let ids: Vec<&str> = cat.fixas().iter().map(|t| t.id.as_str()).collect();
        assert_eq!(ids, vec!["kanban_a", "kanban_z"]);
        assert_eq!(
            cat.modulos(),
            vec!["ai-ecosystem", "ai-git-tools", "ai-kanban"]
        );
        assert_eq!(nome_do_modulo("ai-kanban"), "AI Kanban");
        assert_eq!(
            nome_do_modulo("ai-ecosystem-scripts"),
            "AI Ecosystem Scripts"
        );
        assert_eq!(nome_do_modulo("outro"), "outro");
    }

    #[test]
    fn nome_do_modulo_scripts() {
        assert_eq!(
            nome_do_modulo("ai-ecosystem-scripts"),
            "AI Ecosystem Scripts"
        );
    }

    #[test]
    fn ocultar_e_mostrar_modulo_filtra_consultas_e_marca_ids_ocultos() {
        let d = tempfile::tempdir().unwrap();
        inserir(
            d.path(),
            "ai-log-manager",
            "logs_set",
            "Grava",
            "fixa",
            None,
        );
        inserir(
            d.path(),
            "ai-log-manager",
            "logs_status",
            "Estado",
            "indice",
            None,
        );
        inserir(d.path(), "ai-kanban", "kanban_a", "Quadro", "fixa", None);
        let mut cat = Catalogo::carregar(d.path());

        assert_eq!(cat.contar_do_modulo("ai-log-manager"), 2);
        assert!(!cat.esta_oculta("logs_set"));

        cat.ocultar_modulo("ai-log-manager");

        assert!(cat.obter("logs_set").is_none());
        assert!(cat.obter("logs_status").is_none());
        assert!(cat.obter("kanban_a").is_some());
        assert!(!cat.todas().any(|t| t.modulo == "ai-log-manager"));
        assert_eq!(
            cat.fixas()
                .iter()
                .map(|t| t.id.as_str())
                .collect::<Vec<_>>(),
            vec!["kanban_a"]
        );
        assert_eq!(cat.modulos(), vec!["ai-ecosystem", "ai-kanban"]);
        assert_eq!(cat.contar_do_modulo("ai-log-manager"), 0);
        assert_eq!(cat.contar_do_modulo("ai-kanban"), 1);
        assert!(cat.esta_oculta("logs_set"));
        assert!(cat.esta_oculta("logs_status"));
        assert!(!cat.esta_oculta("kanban_a"));
        assert!(!cat.esta_oculta("desconhecida"));

        cat.mostrar_modulo("ai-log-manager");

        assert!(cat.obter("logs_set").is_some());
        assert!(cat.obter("logs_status").is_some());
        assert_eq!(cat.contar_do_modulo("ai-log-manager"), 2);
        assert_eq!(
            cat.modulos(),
            vec!["ai-ecosystem", "ai-kanban", "ai-log-manager"]
        );
        assert!(!cat.esta_oculta("logs_set"));
        assert!(!cat.esta_oculta("logs_status"));
    }

    #[test]
    fn ocultacao_sobrevive_a_recarregar_se_mudou_e_funciona_em_a_partir_de() {
        let d = tempfile::tempdir().unwrap();
        inserir(d.path(), "ai-log-manager", "logs_a", "A", "indice", None);
        let mut cat = Catalogo::carregar(d.path());
        cat.ocultar_modulo("ai-log-manager");
        assert!(cat.esta_oculta("logs_a"));

        std::thread::sleep(Duration::from_millis(1100));
        inserir(d.path(), "ai-log-manager", "logs_b", "B", "fixa", None);
        assert!(cat.recarregar_se_mudou());

        assert!(cat.obter("logs_a").is_none());
        assert!(cat.obter("logs_b").is_none());
        assert_eq!(cat.contar_do_modulo("ai-log-manager"), 0);
        assert!(cat.fixas().is_empty());
        assert!(cat.esta_oculta("logs_a"));
        assert!(cat.esta_oculta("logs_b"));

        let mut em_memoria = Catalogo::a_partir_de(vec![ToolCatalogo {
            modulo: "ai-log-manager".to_string(),
            ..nativa("logs_mem")
        }]);
        em_memoria.ocultar_modulo("ai-log-manager");
        assert!(!em_memoria.recarregar_se_mudou());
        assert!(em_memoria.obter("logs_mem").is_none());
        assert!(em_memoria.esta_oculta("logs_mem"));
        em_memoria.mostrar_modulo("ai-log-manager");
        assert!(em_memoria.obter("logs_mem").is_some());
        assert!(!em_memoria.esta_oculta("logs_mem"));
    }
}
