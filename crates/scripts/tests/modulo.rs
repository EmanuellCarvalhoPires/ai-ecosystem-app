//! Testes de integração do módulo nativo `ai-ecosystem-scripts`: rotas, observador, importação, tools e Inspector.

use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::thread;
use std::time::{Duration, Instant, SystemTime};

use ai_ecosystem_core::compartilhado::ServicosCompartilhados;
use ai_ecosystem_core::config::{Config, ConfigKanban, ConfigLogs, ConfigScripts, ConfigTemplates};
use ai_ecosystem_core::nativos::{ContextoModulo, FabricaModulo, ModuloNativo};
use ai_ecosystem_core::pastas::ARQUIVO_CONFIG;
use ai_ecosystem_core::registro::RegistroUso;
use ai_ecosystem_core::rotas::Destino;
use ai_ecosystem_core::uso::{BancoUso, FiltroChamadas};
use ai_ecosystem_scripts::interpretador::{self, AmbienteBusca};
use ai_ecosystem_scripts::observador::caminho_relevante;
use ai_ecosystem_scripts::{
    AlcaScripts, FabricaScripts, ModuloScripts, CAMINHO_DATA_JSON_PLUGIN, MARCA_SKILL, MODULO,
    MODULO_AI_SCRIPTS, TOOL_EXECUTAR, TOOL_LISTAR,
};
use serde_json::json;
use tempfile::TempDir;

struct Ambiente {
    _dir: TempDir,
    cofre: PathBuf,
    pasta_dados: PathBuf,
    servicos: Arc<ServicosCompartilhados>,
}

impl Ambiente {
    fn novo() -> Self {
        let dir = TempDir::new().expect("tempdir");
        let base = dir.path().to_path_buf();
        let cofre = base.join("cofre");
        let pasta_dados = base.join("dados");

        fs::create_dir_all(&cofre).expect("criar pasta cofre");
        fs::create_dir_all(&pasta_dados).expect("criar pasta dados");

        let mut env = Self {
            _dir: dir,
            cofre,
            pasta_dados,
            servicos: ServicosCompartilhados::novo(),
        };
        env.salvar_config(ConfigScripts {
            debounce_segundos: 1,
            ..ConfigScripts::default()
        });
        env
    }

    fn salvar_config(&mut self, scripts: ConfigScripts) {
        let cfg = Config {
            versao: 1,
            pasta_cofre: self.cofre.clone(),
            porta: 28457,
            senha_hash: String::from("hash-de-teste"),
            retencao_dias: 7,
            limite_resposta: 20_000,
            porta_plugin: None,
            pastas_projeto: None,
            pastas_indexadas: Vec::new(),
            logs: ConfigLogs::default(),
            scripts,
            kanban: ConfigKanban::default(),
            templates: ConfigTemplates::default(),
            animacoes: Default::default(),
            sticky: Default::default(),
            ordem_modulos: Vec::new(),
            caminhos: Default::default(),
            verificar_atualizacoes_ao_abrir: true,
            modo_desenvolvedor: false,
        };
        cfg.salvar(&self.pasta_dados).expect("salvar config.json");
    }

    fn contexto(&self) -> ContextoModulo {
        ContextoModulo {
            pasta_cofre: self.cofre.clone(),
            pasta_dados: self.pasta_dados.clone(),
            pastas_projeto: Vec::new(),
            limite_resposta: 20_000,
            chave: None,
            aprovacoes: None,
            espera_aprovacao: Duration::from_secs(5),
            servicos: Arc::clone(&self.servicos),
        }
    }

    fn abrir(&self) -> (Arc<AlcaScripts>, FabricaScripts, Arc<ModuloScripts>) {
        let alca = AlcaScripts::nova();
        let fabrica = FabricaScripts {
            alca: Arc::clone(&alca),
        };
        let _dyn_mod = fabrica
            .abrir(&self.contexto())
            .expect("abrir via FabricaScripts");
        let modulo = alca.obter().expect("módulo guardado na alça");
        (alca, fabrica, modulo)
    }

    fn ativar_inspector(&self) -> (RegistroUso, PathBuf) {
        let banco_path = self.pasta_dados.join("uso.db");
        let reg = RegistroUso::iniciar(&banco_path).expect("iniciar RegistroUso");
        self.servicos.definir_registro(Some(reg.registrador()));
        (reg, banco_path)
    }

    fn escrever_nota(&self, rel: &str, conteudo: &str) -> PathBuf {
        let caminho = self.cofre.join(rel);
        if let Some(pai) = caminho.parent() {
            fs::create_dir_all(pai).expect("criar pasta pai da nota");
        }
        fs::write(&caminho, conteudo).expect("escrever nota");
        caminho
    }

    fn escrever_data_json_plugin(&self, conteudo: &str) -> PathBuf {
        let caminho = self.cofre.join(CAMINHO_DATA_JSON_PLUGIN);
        if let Some(pai) = caminho.parent() {
            fs::create_dir_all(pai).expect("criar pasta do plugin");
        }
        fs::write(&caminho, conteudo).expect("escrever data.json");
        caminho
    }
}

fn nota_skill(nome_skill: &str, descricao: &str, corpo: &str) -> String {
    format!(
        "---\nskill: true\nskill_nome: {nome_skill}\nskill_descricao: {descricao}\nefeito: leitura\n---\n\n{corpo}\n"
    )
}

fn esperar<F: FnMut() -> bool>(limite: Duration, mut condicao: F) {
    let inicio = Instant::now();
    loop {
        if condicao() {
            return;
        }
        if inicio.elapsed() >= limite {
            panic!("tempo esgotado esperando condição após {limite:?}");
        }
        thread::sleep(Duration::from_millis(50));
    }
}

/// A primeira sincronização das skills roda em segundo plano depois de `rota_mudou(Servico)`.
fn esperar_sincronizacao(modulo: &ModuloScripts) {
    esperar(Duration::from_secs(20), || {
        modulo.estado()["ultima_sincronizacao"].is_string()
    });
}

fn estado_arquivo(caminho: &Path) -> (Vec<u8>, Option<SystemTime>) {
    let bytes = fs::read(caminho).expect("ler arquivo para conferência");
    let mtime = fs::metadata(caminho).ok().and_then(|m| m.modified().ok());
    (bytes, mtime)
}

#[cfg(windows)]
fn powershell_exe() -> PathBuf {
    let amb = AmbienteBusca::do_processo();
    interpretador::procurar_no_path("powershell.exe", &amb, &|p| p.exists())
        .or_else(|| interpretador::procurar_no_path("pwsh.exe", &amb, &|p| p.exists()))
        .or_else(|| interpretador::procurar_no_path("powershell", &amb, &|p| p.exists()))
        .expect("powershell.exe deve existir no PATH do sistema")
}

#[test]
fn modulo_tem_as_duas_tools_e_assume_a_posse() {
    let env = Ambiente::novo();
    let (alca, fabrica, modulo) = env.abrir();

    assert_eq!(fabrica.modulo(), MODULO);
    assert_eq!(modulo.modulo(), "ai-ecosystem-scripts");
    assert!(modulo.tools_assumidas());
    assert!(!modulo.oculta_tools_do_plugin());

    let tools = modulo.tools();
    let ids: Vec<&str> = tools.iter().map(|t| t.id.as_str()).collect();
    assert_eq!(ids, vec![TOOL_LISTAR, TOOL_EXECUTAR]);

    fabrica.fechar();
    assert!(alca.obter().is_none());
}

#[test]
fn modulo_declara_ai_scripts_como_modulo_oculto() {
    let env = Ambiente::novo();
    let (_alca, _fabrica, modulo) = env.abrir();

    assert_eq!(
        modulo.modulos_do_plugin_ocultos(),
        vec![MODULO_AI_SCRIPTS.to_string()]
    );
}

#[test]
fn rota_plugin_nao_sincroniza_skills() {
    let env = Ambiente::novo();
    env.escrever_nota(
        "Fluxos/Fluxo A.md",
        &nota_skill("fluxo-a", "Descrição do fluxo A", "Passo 1"),
    );

    let (_alca, _fabrica, modulo) = env.abrir();
    modulo.rota_mudou(Destino::Plugin);
    thread::sleep(Duration::from_millis(200));

    assert!(!env.cofre.join(".claude/skills").exists());
    assert!(!env.cofre.join(".agents/skills").exists());

    let estado = modulo.estado();
    assert_eq!(estado["rota"], json!("plugin"));
    assert_eq!(estado["observando"], json!(false));
    assert!(estado["ultima_sincronizacao"].is_null());
}

#[test]
fn rota_sombra_nao_grava_skills() {
    let env = Ambiente::novo();
    env.escrever_nota(
        "Fluxos/Fluxo Sombra.md",
        &nota_skill("fluxo-sombra", "Descrição sombra", "Corpo sombra"),
    );

    let (_alca, _fabrica, modulo) = env.abrir();
    modulo.rota_mudou(Destino::Sombra);
    thread::sleep(Duration::from_millis(200));

    assert!(!env.cofre.join(".claude/skills").exists());
    assert!(!env.cofre.join(".agents/skills").exists());

    let estado = modulo.estado();
    assert_eq!(estado["rota"], json!("sombra"));
    assert_eq!(estado["observando"], json!(false));
    assert!(estado["ultima_sincronizacao"].is_null());
}

#[test]
fn rota_servico_sincroniza_skills_ao_abrir() {
    let env = Ambiente::novo();
    env.escrever_nota(
        "Fluxos/Fluxo Servico.md",
        &nota_skill("fluxo-servico", "Descrição em serviço", "Conteúdo inicial"),
    );

    let (_alca, _fabrica, modulo) = env.abrir();
    modulo.rota_mudou(Destino::Servico);
    esperar_sincronizacao(&modulo);

    let claude_skill = env.cofre.join(".claude/skills/fluxo-servico/SKILL.md");
    let claude_marca = env
        .cofre
        .join(".claude/skills/fluxo-servico")
        .join(MARCA_SKILL);
    let agents_skill = env.cofre.join(".agents/skills/fluxo-servico/SKILL.md");
    let agents_marca = env
        .cofre
        .join(".agents/skills/fluxo-servico")
        .join(MARCA_SKILL);

    assert!(claude_skill.is_file());
    assert!(claude_marca.is_file());
    assert!(agents_skill.is_file());
    assert!(agents_marca.is_file());

    let texto = fs::read_to_string(&claude_skill).expect("ler SKILL.md");
    assert!(texto.contains("Conteúdo inicial"));

    let estado = modulo.estado();
    assert_eq!(estado["rota"], json!("servico"));
    assert_eq!(estado["observando"], json!(true));
    assert_eq!(estado["skills_ativas"], json!(1));
    assert!(estado["ultima_sincronizacao"].is_string());
    assert!(!estado["ultimo_relatorio"]["mudancas"]
        .as_array()
        .unwrap()
        .is_empty());
}

#[test]
fn observador_regenera_skill_ao_alterar_nota() {
    let mut env = Ambiente::novo();
    env.salvar_config(ConfigScripts {
        debounce_segundos: 1,
        ..ConfigScripts::default()
    });
    env.escrever_nota(
        "Fluxos/Fluxo Vivo.md",
        &nota_skill("fluxo-vivo", "Descrição inicial", "Versão 1"),
    );

    let (_alca, _fabrica, modulo) = env.abrir();
    modulo.rota_mudou(Destino::Servico);
    esperar_sincronizacao(&modulo);

    let claude_skill = env.cofre.join(".claude/skills/fluxo-vivo/SKILL.md");
    let agents_skill = env.cofre.join(".agents/skills/fluxo-vivo/SKILL.md");
    assert!(fs::read_to_string(&claude_skill)
        .unwrap_or_default()
        .contains("Versão 1"));

    env.escrever_nota(
        "Fluxos/Fluxo Vivo.md",
        &nota_skill(
            "fluxo-vivo",
            "Descrição atualizada",
            "Versão 2 do observador",
        ),
    );

    esperar(Duration::from_secs(15), || {
        fs::read_to_string(&claude_skill)
            .map(|c| c.contains("Versão 2 do observador"))
            .unwrap_or(false)
            && fs::read_to_string(&agents_skill)
                .map(|c| c.contains("Versão 2 do observador"))
                .unwrap_or(false)
    });
}

#[test]
fn observador_ignora_gravacao_em_skills_e_obsidian() {
    let mut env = Ambiente::novo();
    env.salvar_config(ConfigScripts {
        debounce_segundos: 1,
        ..ConfigScripts::default()
    });
    let (_reg, uso_db) = env.ativar_inspector();
    env.escrever_nota(
        "Fluxos/Base.md",
        &nota_skill("skill-base", "Descrição base", "Corpo base"),
    );

    assert!(!caminho_relevante(
        &env.cofre,
        &env.cofre.join(".claude/skills/skill-base/SKILL.md")
    ));
    assert!(!caminho_relevante(
        &env.cofre,
        &env.cofre.join(".agents/skills/skill-base/SKILL.md")
    ));
    assert!(!caminho_relevante(
        &env.cofre,
        &env.cofre.join(".obsidian/NotaOculta.md")
    ));
    assert!(!caminho_relevante(
        &env.cofre,
        &env.cofre.join("node_modules/pacote/README.md")
    ));
    assert!(caminho_relevante(
        &env.cofre,
        &env.cofre.join("Fluxos/Base.md")
    ));

    let (_alca, _fabrica, modulo) = env.abrir();
    modulo.rota_mudou(Destino::Servico);

    esperar(Duration::from_secs(5), || {
        BancoUso::abrir(&uso_db)
            .and_then(|b| b.listar(&FiltroChamadas::default()))
            .map(|l| l.iter().filter(|c| c.tool == "scripts:skills").count() == 1)
            .unwrap_or(false)
    });

    // Grava em .claude/skills, .agents/skills e .obsidian: nenhuma deve disparar nova rodada.
    env.escrever_nota(".claude/skills/extra/SKILL.md", "# Ignorar");
    env.escrever_nota(".agents/skills/extra/SKILL.md", "# Ignorar");
    env.escrever_nota(".obsidian/Ignorar.md", "# Ignorar");

    thread::sleep(Duration::from_millis(1600));

    let banco = BancoUso::abrir(&uso_db).expect("abrir uso.db");
    let chamadas = banco
        .listar(&FiltroChamadas::default())
        .expect("listar chamadas");
    let total_skills = chamadas
        .iter()
        .filter(|c| c.tool == "scripts:skills")
        .count();
    assert_eq!(total_skills, 1);
}

#[test]
fn skill_removida_quando_a_nota_perde_skill_true() {
    let mut env = Ambiente::novo();
    env.salvar_config(ConfigScripts {
        debounce_segundos: 1,
        ..ConfigScripts::default()
    });
    env.escrever_nota(
        "Fluxos/Temporaria.md",
        &nota_skill("skill-temp", "Vai sair", "Corpo temporário"),
    );

    let (_alca, _fabrica, modulo) = env.abrir();
    modulo.rota_mudou(Destino::Servico);
    esperar_sincronizacao(&modulo);

    let pasta_claude = env.cofre.join(".claude/skills/skill-temp");
    let pasta_agents = env.cofre.join(".agents/skills/skill-temp");
    assert!(pasta_claude.is_dir());
    assert!(pasta_agents.is_dir());

    // Remove `skill: true` da nota.
    env.escrever_nota(
        "Fluxos/Temporaria.md",
        "---\nskill_nome: skill-temp\nskill_descricao: Sem skill\n---\n\nCorpo normal\n",
    );

    esperar(Duration::from_secs(15), || {
        !pasta_claude.exists() && !pasta_agents.exists()
    });
}

#[test]
fn troca_para_plugin_para_o_observador() {
    let mut env = Ambiente::novo();
    env.salvar_config(ConfigScripts {
        debounce_segundos: 1,
        ..ConfigScripts::default()
    });

    let (_alca, _fabrica, modulo) = env.abrir();
    modulo.rota_mudou(Destino::Servico);
    assert_eq!(modulo.estado()["observando"], json!(true));

    modulo.rota_mudou(Destino::Plugin);
    let estado = modulo.estado();
    assert_eq!(estado["rota"], json!("plugin"));
    assert_eq!(estado["observando"], json!(false));

    env.escrever_nota(
        "Fluxos/DepoisDoPlugin.md",
        &nota_skill("depois-do-plugin", "Não deve gerar", "Corpo"),
    );
    thread::sleep(Duration::from_millis(1600));

    assert!(!env
        .cofre
        .join(".claude/skills/depois-do-plugin/SKILL.md")
        .exists());
    assert!(!env
        .cofre
        .join(".agents/skills/depois-do-plugin/SKILL.md")
        .exists());
}

#[test]
fn importa_config_do_plugin_sem_escrever_nada() {
    let mut env = Ambiente::novo();
    env.salvar_config(ConfigScripts::default());

    let caminho_data = env.escrever_data_json_plugin(
        &json!({
            "scripts": {
                "allowedFolders": ["scripts", "automacoes\\python"],
                "maxTimeoutSeconds": 180,
                "interpreterPaths": {
                    "python": "C:/Python312/python.exe",
                    "node": "C:/nodejs/node.exe",
                    "bash": "",
                    "ruby": "ignorado"
                }
            }
        })
        .to_string(),
    );
    let caminho_config = env.pasta_dados.join(ARQUIVO_CONFIG);

    let antes_data = estado_arquivo(&caminho_data);
    let antes_config = estado_arquivo(&caminho_config);

    let (alca, _fabrica, modulo) = env.abrir();
    let efetiva = alca.configuracao_efetiva().expect("config efetiva");

    assert_eq!(
        efetiva.pastas_permitidas,
        vec!["scripts".to_string(), "automacoes/python".to_string()]
    );
    assert_eq!(efetiva.timeout_maximo_segundos, 180);
    assert_eq!(
        efetiva.interpretadores.get("python").map(String::as_str),
        Some("C:/Python312/python.exe")
    );
    assert_eq!(
        efetiva.interpretadores.get("node").map(String::as_str),
        Some("C:/nodejs/node.exe")
    );
    assert!(!efetiva.interpretadores.contains_key("bash"));
    assert!(!efetiva.interpretadores.contains_key("ruby"));

    let estado = modulo.estado();
    assert_eq!(estado["importado_do_plugin"], json!(true));
    assert_eq!(
        estado["pastas_permitidas"],
        json!(["scripts", "automacoes/python"])
    );
    assert_eq!(estado["timeout_maximo_segundos"], json!(180));

    let depois_data = estado_arquivo(&caminho_data);
    let depois_config = estado_arquivo(&caminho_config);
    assert_eq!(antes_data, depois_data, "data.json não pode ser alterado");
    assert_eq!(
        antes_config, depois_config,
        "config.json não pode ser alterado"
    );
}

#[test]
fn importacao_nao_sobrescreve_valores_do_usuario() {
    let mut env = Ambiente::novo();
    let mut interpretadores = BTreeMap::new();
    interpretadores.insert("python".to_string(), "meu-python".to_string());

    env.salvar_config(ConfigScripts {
        pastas_permitidas: vec!["meus_scripts".to_string()],
        timeout_maximo_segundos: 90,
        interpretadores,
        importou_do_plugin: false,
        ..ConfigScripts::default()
    });

    env.escrever_data_json_plugin(
        &json!({
            "scripts": {
                "allowedFolders": ["scripts_do_plugin"],
                "maxTimeoutSeconds": 600,
                "interpreterPaths": {
                    "python": "python_do_plugin",
                    "node": "node_do_plugin"
                }
            }
        })
        .to_string(),
    );

    let (alca, _fabrica, _modulo) = env.abrir();
    let efetiva = alca.configuracao_efetiva().expect("config efetiva");

    assert_eq!(efetiva.pastas_permitidas, vec!["meus_scripts".to_string()]);
    assert_eq!(efetiva.timeout_maximo_segundos, 90);
    assert_eq!(
        efetiva.interpretadores.get("python").map(String::as_str),
        Some("meu-python")
    );
    assert!(!efetiva.interpretadores.contains_key("node"));

    // Quando importou_do_plugin já é true, não importa nem campos em valor padrão.
    env.salvar_config(ConfigScripts {
        importou_do_plugin: true,
        ..ConfigScripts::default()
    });
    let (alca2, _fabrica2, modulo2) = env.abrir();
    let efetiva2 = alca2.configuracao_efetiva().expect("config efetiva 2");
    assert!(efetiva2.pastas_permitidas.is_empty());
    assert_eq!(efetiva2.timeout_maximo_segundos, 300);
    assert_eq!(modulo2.estado()["importado_do_plugin"], json!(false));
}

#[test]
fn importacao_nao_traz_restricoes_desligadas() {
    let mut env = Ambiente::novo();
    env.salvar_config(ConfigScripts::default());

    env.escrever_data_json_plugin(
        &json!({
            "scripts": {
                "restrictionsDisabled": true,
                "allowedFolders": ["scripts"]
            }
        })
        .to_string(),
    );

    let (alca, _fabrica, modulo) = env.abrir();
    let efetiva = alca.configuracao_efetiva().expect("config efetiva");

    assert!(efetiva.restricoes_ligadas);
    assert_eq!(efetiva.pastas_permitidas, vec!["scripts".to_string()]);
    assert_eq!(modulo.estado()["restricoes_ligadas"], json!(true));
    assert_eq!(modulo.estado()["pastas_permitidas"], json!(["scripts"]));
}

#[test]
fn importacao_com_data_json_corrompido_e_ignorada() {
    let mut env = Ambiente::novo();
    env.salvar_config(ConfigScripts::default());
    env.escrever_data_json_plugin("{ json corrompido !!!");

    let (alca, _fabrica, modulo) = env.abrir();
    let efetiva = alca.configuracao_efetiva().expect("config efetiva");

    assert_eq!(efetiva, ConfigScripts::default());
    let estado = modulo.estado();
    assert_eq!(estado["importado_do_plugin"], json!(false));
    assert!(estado["ultimo_erro"].is_null());
}

#[tokio::test]
async fn list_scripts_via_modulo() {
    let mut env = Ambiente::novo();
    env.salvar_config(ConfigScripts {
        pastas_permitidas: vec!["scripts".to_string()],
        restricoes_ligadas: true,
        ..ConfigScripts::default()
    });
    let pasta_scripts = env.cofre.join("scripts");
    fs::create_dir_all(&pasta_scripts).expect("criar pasta scripts");
    fs::write(pasta_scripts.join("relatorio.py"), "print('ok')\n").expect("escrever script");

    let (alca, _fabrica, modulo) = env.abrir();
    let listados = alca.listar_scripts();
    assert_eq!(listados.len(), 1);
    assert_eq!(listados[0].caminho, "scripts/relatorio.py");

    let resp = modulo.chamar(TOOL_LISTAR, json!({})).await;
    assert_eq!(resp["isError"], json!(false));
    assert_eq!(resp["structuredContent"]["restrictionsOn"], json!(true));
    assert_eq!(
        resp["structuredContent"]["scripts"],
        json!(["scripts/relatorio.py"])
    );
    assert_eq!(resp["content"][0]["text"], json!("scripts/relatorio.py"));
}

#[cfg(windows)]
#[tokio::test]
async fn run_script_permitido_via_modulo() {
    let mut env = Ambiente::novo();
    let mut interpretadores = BTreeMap::new();
    interpretadores.insert(
        "powershell".to_string(),
        powershell_exe().to_string_lossy().into_owned(),
    );
    env.salvar_config(ConfigScripts {
        pastas_permitidas: vec!["scripts".to_string()],
        restricoes_ligadas: true,
        interpretadores,
        ..ConfigScripts::default()
    });

    let pasta_scripts = env.cofre.join("scripts");
    fs::create_dir_all(&pasta_scripts).expect("criar pasta scripts");
    fs::write(
        pasta_scripts.join("ola.ps1"),
        "Write-Output 'ola-via-modulo'\n",
    )
    .expect("escrever ola.ps1");

    let (_alca, _fabrica, modulo) = env.abrir();
    let resp = modulo
        .chamar(TOOL_EXECUTAR, json!({"path": "scripts/ola.ps1"}))
        .await;

    assert_eq!(resp["isError"], json!(false), "{resp}");
    assert_eq!(resp["structuredContent"]["exitCode"], json!(0));
    assert_eq!(resp["structuredContent"]["killed"], json!(false));
    let texto = resp["content"][0]["text"].as_str().unwrap_or_default();
    assert!(texto.contains("Exit code: 0"), "{texto}");
    assert!(texto.contains("ola-via-modulo"), "{texto}");
}

#[tokio::test]
async fn run_script_fora_das_pastas_e_recusado_via_modulo() {
    let mut env = Ambiente::novo();
    env.salvar_config(ConfigScripts {
        pastas_permitidas: vec!["scripts".to_string()],
        restricoes_ligadas: true,
        ..ConfigScripts::default()
    });

    let pasta_proibida = env.cofre.join("outra");
    fs::create_dir_all(&pasta_proibida).expect("criar pasta outra");
    fs::write(pasta_proibida.join("proibido.py"), "print('nao')\n").expect("escrever script");

    let (_alca, _fabrica, modulo) = env.abrir();
    let resp = modulo
        .chamar(TOOL_EXECUTAR, json!({"path": "outra/proibido.py"}))
        .await;

    assert_eq!(resp["isError"], json!(true), "{resp}");
    assert_eq!(
        resp["structuredContent"]["refused"],
        json!("path-not-allowed")
    );
    let texto = resp["content"][0]["text"].as_str().unwrap_or_default();
    assert!(
        texto.contains("Script recusado (path-not-allowed)"),
        "{texto}"
    );
}

#[test]
fn estado_mostra_rota_e_contagens() {
    let mut env = Ambiente::novo();
    env.salvar_config(ConfigScripts {
        pastas_permitidas: vec!["scripts".to_string()],
        timeout_maximo_segundos: 240,
        debounce_segundos: 1,
        ..ConfigScripts::default()
    });

    let pasta_scripts = env.cofre.join("scripts");
    fs::create_dir_all(&pasta_scripts).expect("criar pasta scripts");
    fs::write(pasta_scripts.join("a.py"), "print(1)\n").expect("escrever a.py");
    fs::write(pasta_scripts.join("b.ps1"), "Write-Output 2\n").expect("escrever b.ps1");

    env.escrever_nota(
        "Fluxos/Skill 1.md",
        &nota_skill("skill-1", "Primeira skill", "Corpo 1"),
    );

    let (alca, _fabrica, modulo) = env.abrir();
    let antes = modulo.estado();
    assert_eq!(antes["modulo"], json!(MODULO));
    assert_eq!(antes["rota"], json!("servico"));
    assert_eq!(antes["restricoes_ligadas"], json!(true));
    assert_eq!(antes["pastas_permitidas"], json!(["scripts"]));
    assert_eq!(antes["timeout_maximo_segundos"], json!(240));
    assert_eq!(antes["importado_do_plugin"], json!(false));
    assert_eq!(antes["scripts"], json!(2));
    assert_eq!(antes["skills_ativas"], json!(1));
    assert_eq!(antes["observando"], json!(false));
    assert!(antes["ultima_sincronizacao"].is_null());
    assert_eq!(
        antes["ultimo_relatorio"],
        json!({"mudancas": [], "erros": []})
    );
    assert!(antes["ultimo_erro"].is_null());
    let interp = antes["interpretadores"]
        .as_object()
        .expect("objeto interpretadores");
    for chave in ["python", "node", "bash", "powershell"] {
        assert!(interp.contains_key(chave), "faltou chave {chave}");
        assert!(
            interp[chave].is_string() || interp[chave].is_null(),
            "valor inválido para {chave}"
        );
    }

    modulo.rota_mudou(Destino::Servico);
    esperar_sincronizacao(&modulo);
    let depois = alca.estado().expect("estado via alça");
    assert_eq!(depois["rota"], json!("servico"));
    assert_eq!(depois["observando"], json!(true));
    assert!(depois["ultima_sincronizacao"].is_string());
    assert_eq!(
        depois["ultimo_relatorio"]["mudancas"]
            .as_array()
            .unwrap()
            .len(),
        2
    );
}

#[test]
fn declarados_cache_invalida_com_mudanca_de_nota() {
    let mut env = Ambiente::novo();
    env.salvar_config(ConfigScripts {
        pastas_permitidas: Vec::new(),
        debounce_segundos: 1,
        ..ConfigScripts::default()
    });

    let pasta_avulsa = env.cofre.join("avulsos");
    fs::create_dir_all(&pasta_avulsa).expect("criar pasta avulsos");
    fs::write(pasta_avulsa.join("declarado.py"), "print('ok')\n").expect("escrever declarado.py");

    env.escrever_nota(
        "Notas/ToolScript.md",
        "---\ntitulo: Sem script ainda\n---\n\nTexto\n",
    );

    let (alca, _fabrica, modulo) = env.abrir();
    modulo.rota_mudou(Destino::Servico);

    // Popula o cache de declarados como vazio.
    assert!(alca.listar_scripts().is_empty());

    // Altera a nota declarando o script via #mcp/script.
    env.escrever_nota(
        "Notas/ToolScript.md",
        "---\nscript: avulsos/declarado.py\ntags:\n  - mcp/script\n---\n\nAgora declarado\n",
    );

    esperar(Duration::from_secs(15), || {
        alca.listar_scripts()
            .iter()
            .any(|s| s.caminho == "avulsos/declarado.py")
    });
}

#[test]
fn sombra_compara_so_a_listagem() {
    let env = Ambiente::novo();
    let (_alca, _fabrica, modulo) = env.abrir();

    assert!(modulo.comparar_na_sombra(TOOL_LISTAR));
    assert!(!modulo.comparar_na_sombra(TOOL_EXECUTAR));
    assert!(!modulo.comparar_na_sombra("outra_tool"));
}

#[test]
fn inspector_registra_sincronizacao_de_skills() {
    let env = Ambiente::novo();
    let (reg, uso_db) = env.ativar_inspector();
    env.escrever_nota(
        "Fluxos/Fluxo Inspector.md",
        &nota_skill("fluxo-inspector", "Descrição inspector", "Corpo inspector"),
    );

    let (_alca, _fabrica, modulo) = env.abrir();
    modulo.rota_mudou(Destino::Servico);
    esperar_sincronizacao(&modulo);

    reg.parar();

    let banco = BancoUso::abrir(&uso_db).expect("abrir uso.db");
    let chamadas = banco
        .listar(&FiltroChamadas::default())
        .expect("listar chamadas");
    let chamada = chamadas
        .iter()
        .find(|c| c.tool == "scripts:skills")
        .expect("chamada scripts:skills registrada no Inspector");

    assert_eq!(chamada.destino, "servico");
    assert!(chamada.erro.is_none());
    assert_eq!(chamada.bytes_resposta, 0);
}
