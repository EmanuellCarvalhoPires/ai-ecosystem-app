//! Testes da migração assistida do perfil "Sobre mim" para `USER.md` e da ação explícita de Fonte
//! Única da Verdade (AIE-246), em pastas temporárias (nunca tocam no cofre real, em `~/.claude`
//! nem em `~/.codex`).

use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::time::Duration;

use ai_ecosystem_aprendizado::config::{salvar_config, ConfigAprendizado, Orcamentos};
use ai_ecosystem_aprendizado::memoria::ResultadoMutacao;
use ai_ecosystem_aprendizado::ssot::{self, MARCA_INICIO};
use ai_ecosystem_aprendizado::ModuloAprendizado;
use ai_ecosystem_core::compartilhado::ServicosCompartilhados;
use ai_ecosystem_core::nativos::ContextoModulo;
use serde_json::{json, Value};
use tempfile::TempDir;

struct Ambiente {
    _dir: TempDir,
    raiz: PathBuf,
    cofre: PathBuf,
    dados: PathBuf,
}

fn escrever(caminho: &Path, texto: &str) {
    fs::create_dir_all(caminho.parent().unwrap()).unwrap();
    fs::write(caminho, texto).unwrap();
}

impl Ambiente {
    fn novo() -> Self {
        let dir = TempDir::new().unwrap();
        let raiz = dir.path().to_path_buf();
        let cofre = raiz.join("cofre");
        let dados = raiz.join("dados");
        fs::create_dir_all(&cofre).unwrap();
        fs::create_dir_all(&dados).unwrap();
        Self {
            _dir: dir,
            raiz,
            cofre,
            dados,
        }
    }

    fn abrir(&self) -> std::sync::Arc<ModuloAprendizado> {
        ModuloAprendizado::abrir(&ContextoModulo {
            pasta_cofre: self.cofre.clone(),
            pasta_dados: self.dados.clone(),
            pastas_projeto: Vec::new(),
            limite_resposta: 20_000,
            chave: None,
            aprovacoes: None,
            espera_aprovacao: Duration::from_secs(5),
            servicos: ServicosCompartilhados::novo(),
        })
    }

    /// Pasta "Sobre mim" como no cofre real: perfil para a IA, dados e anotações pessoais.
    fn perfil(&self) -> PathBuf {
        let pasta = self.cofre.join("Knowledge").join("Sobre mim");
        escrever(
            &pasta.join("Perfil para o Claude/Preferências de Trabalho.md"),
            "---\ntags: [pessoal]\n---\n# Preferências\n\n- Respostas curtas e diretas.\n- Sempre em português do Brasil.\n",
        );
        escrever(
            &pasta.join("Perfil para o Claude/Dicionário de Fala.md"),
            "\"Manda ver\" quer dizer pode executar.\n",
        );
        escrever(
            &pasta.join("Dados Pessoais/Sobre mim.md"),
            "# Sobre mim\n\nDesenvolvedor e consultor Atlassian.\n",
        );
        escrever(
            &pasta.join("Dados Pessoais/Logins e Senhas.md"),
            "Login: DADO-PESSOAL-QUE-NAO-MIGRA\n",
        );
        escrever(
            &pasta.join("Anotações Pessoais/Sobre mim.md"),
            "ANOTACAO-QUE-NAO-MIGRA\n",
        );
        escrever(
            &pasta.join("Anotações Pessoais/Teclado.md"),
            "ANOTACAO-QUE-NAO-MIGRA\n",
        );
        pasta
    }
}

/// Conteúdo de todos os arquivos de uma pasta (para conferir que nada mudou).
fn fotografia(pasta: &Path) -> BTreeMap<PathBuf, Vec<u8>> {
    let mut mapa = BTreeMap::new();
    let mut pilha = vec![pasta.to_path_buf()];
    while let Some(atual) = pilha.pop() {
        for e in fs::read_dir(&atual).unwrap().flatten() {
            let p = e.path();
            if p.is_dir() {
                pilha.push(p);
            } else {
                mapa.insert(p.clone(), fs::read(&p).unwrap());
            }
        }
    }
    mapa
}

#[test]
fn migracao_importa_so_perfil_para_o_claude_e_sobre_mim_sem_tocar_nas_origens() {
    let amb = Ambiente::novo();
    let pasta = amb.perfil();
    let antes = fotografia(&pasta);
    let modulo = amb.abrir();

    let previa = modulo.previa_migracao("Sobre mim").unwrap();
    assert_eq!(previa.pasta_perfil.as_deref(), Some("Knowledge/Sobre mim"));
    let fontes: Vec<&str> = previa.fontes.iter().map(|f| f.relativo.as_str()).collect();
    assert_eq!(
        fontes,
        vec![
            "Knowledge/Sobre mim/Perfil para o Claude/Dicionário de Fala.md",
            "Knowledge/Sobre mim/Perfil para o Claude/Preferências de Trabalho.md",
            "Knowledge/Sobre mim/Dados Pessoais/Sobre mim.md",
        ]
    );
    assert_eq!(
        previa.selecionadas,
        vec![
            "\"Manda ver\" quer dizer pode executar.",
            "Respostas curtas e diretas.",
            "Sempre em português do Brasil.",
            "Desenvolvedor e consultor Atlassian.",
        ]
    );
    assert!(previa.excedentes.is_empty());
    assert_eq!(fotografia(&pasta), antes, "a prévia não grava nada");
    assert!(!amb.cofre.join("Knowledge/Memoria/USER.md").exists());

    let resultado = modulo.aplicar_migracao("Sobre mim", None).unwrap();
    assert!(matches!(resultado, ResultadoMutacao::Aplicada { .. }));
    let user = fs::read_to_string(amb.cofre.join("Knowledge/Memoria/USER.md")).unwrap();
    assert!(user.contains("Respostas curtas e diretas."));
    assert!(user.contains("Desenvolvedor e consultor Atlassian."));
    assert!(!user.contains("NAO-MIGRA"), "{user}");
    assert_eq!(
        fotografia(&pasta),
        antes,
        "as notas de origem ficam intactas"
    );

    let historico = modulo.historico().unwrap();
    assert_eq!(historico[0].origem, "migracao");

    // Rodar de novo não duplica: tudo já está no USER.md.
    let previa = modulo.previa_migracao("Sobre mim").unwrap();
    assert!(previa.selecionadas.is_empty());
    assert_eq!(previa.duplicadas, 4);
    assert!(modulo.aplicar_migracao("Sobre mim", None).is_err());

    // A migração se desfaz pelo Registro de mutações.
    modulo.desfazer(&historico[0].id, "usuario").unwrap();
    assert!(!amb.cofre.join("Knowledge/Memoria/USER.md").exists());
}

#[test]
fn migracao_respeita_o_orcamento_e_aceita_selecao_do_usuario() {
    let amb = Ambiente::novo();
    amb.perfil();
    salvar_config(
        &amb.dados,
        &ConfigAprendizado {
            orcamentos: Orcamentos {
                usuario: 200,
                global: 2200,
                projeto: 2200,
            },
            ..Default::default()
        },
    )
    .unwrap();
    let pasta = amb.cofre.join("Knowledge/Sobre mim/Perfil para o Claude");
    escrever(&pasta.join("Longo.md"), &format!("{}\n", "x".repeat(150)));
    let modulo = amb.abrir();

    let previa = modulo.previa_migracao("Sobre mim").unwrap();
    assert!(previa.caracteres_finais <= 200, "{previa:?}");
    assert!(!previa.excedentes.is_empty());

    // Seleção que estoura: nada é gravado e vem o excesso.
    let tudo: Vec<String> = previa
        .selecionadas
        .iter()
        .chain(previa.excedentes.iter())
        .cloned()
        .collect();
    let r = modulo.aplicar_migracao("Sobre mim", Some(tudo)).unwrap();
    assert!(matches!(r, ResultadoMutacao::Estouro { excesso, .. } if excesso > 0));
    assert!(!amb.cofre.join("Knowledge/Memoria/USER.md").exists());

    // Seleção feita pelo usuário dentro do orçamento.
    let r = modulo
        .aplicar_migracao(
            "Sobre mim",
            Some(vec!["Respostas curtas e diretas.".into()]),
        )
        .unwrap();
    assert!(matches!(r, ResultadoMutacao::Aplicada { .. }));
    assert_eq!(
        fs::read_to_string(amb.cofre.join("Knowledge/Memoria/USER.md")).unwrap(),
        "Respostas curtas e diretas.\n"
    );
}

fn backups(dados: &Path, prefixo: &str) -> usize {
    fs::read_dir(dados.join("backups"))
        .map(|l| {
            l.flatten()
                .filter(|e| e.file_name().to_string_lossy().starts_with(prefixo))
                .count()
        })
        .unwrap_or(0)
}

#[test]
fn ssot_liga_e_desliga_com_backup_e_devolve_o_estado_anterior() {
    let amb = Ambiente::novo();
    let pessoal = amb.raiz.join("pessoal");
    let settings = pessoal.join(".claude/settings.json");
    let agents = pessoal.join(".codex/AGENTS.md");
    escrever(
        &settings,
        &json!({"theme": "dark", "autoMemoryEnabled": true}).to_string(),
    );
    escrever(&agents, "# Minhas regras\n\nUse testes.\n");
    let original_agents = fs::read_to_string(&agents).unwrap();

    let antes = ssot::situacao(&pessoal);
    assert!(antes.claude.instalado && !antes.claude.ligado);
    assert!(antes.codex.instalado && !antes.codex.ligado);

    let r = ssot::definir(&pessoal, &amb.dados, true).unwrap();
    assert!(r.situacao.claude.ligado && r.situacao.codex.ligado);
    let lido: Value = serde_json::from_str(&fs::read_to_string(&settings).unwrap()).unwrap();
    assert_eq!(lido["autoMemoryEnabled"], json!(false));
    assert_eq!(lido["theme"], "dark");
    let texto = fs::read_to_string(&agents).unwrap();
    assert!(texto.starts_with("# Minhas regras\n\nUse testes.\n\n"));
    assert!(texto.contains(MARCA_INICIO) && texto.contains("memory_mutate"));
    assert_eq!(backups(&amb.dados, "settings.json."), 1);
    assert_eq!(backups(&amb.dados, "AGENTS.md."), 1);

    // Ligar de novo não mexe em nada.
    ssot::definir(&pessoal, &amb.dados, true).unwrap();
    assert_eq!(backups(&amb.dados, "settings.json."), 1);

    let r = ssot::definir(&pessoal, &amb.dados, false).unwrap();
    assert!(!r.situacao.claude.ligado && !r.situacao.codex.ligado);
    let lido: Value = serde_json::from_str(&fs::read_to_string(&settings).unwrap()).unwrap();
    assert_eq!(
        lido["autoMemoryEnabled"],
        json!(true),
        "volta ao valor anterior"
    );
    assert_eq!(fs::read_to_string(&agents).unwrap(), original_agents);
    assert_eq!(backups(&amb.dados, "settings.json."), 2);
}

#[test]
fn ssot_sem_agentes_nao_cria_nada_e_codex_sem_agents_md_e_limpo_ao_desligar() {
    let amb = Ambiente::novo();
    let pessoal = amb.raiz.join("pessoal");
    fs::create_dir_all(&pessoal).unwrap();
    let r = ssot::definir(&pessoal, &amb.dados, true).unwrap();
    assert!(r.claude.contains("não encontrado") && r.codex.contains("não encontrado"));
    assert!(!pessoal.join(".claude").exists() && !pessoal.join(".codex").exists());

    fs::create_dir_all(pessoal.join(".codex")).unwrap();
    fs::create_dir_all(pessoal.join(".claude")).unwrap();
    ssot::definir(&pessoal, &amb.dados, true).unwrap();
    let agents = pessoal.join(".codex/AGENTS.md");
    assert!(fs::read_to_string(&agents)
        .unwrap()
        .starts_with(MARCA_INICIO));
    let settings: Value =
        serde_json::from_str(&fs::read_to_string(pessoal.join(".claude/settings.json")).unwrap())
            .unwrap();
    assert_eq!(settings, json!({"autoMemoryEnabled": false}));

    ssot::definir(&pessoal, &amb.dados, false).unwrap();
    assert!(
        !agents.exists(),
        "o AGENTS.md criado pelo app sai ao desligar"
    );
    let settings: Value =
        serde_json::from_str(&fs::read_to_string(pessoal.join(".claude/settings.json")).unwrap())
            .unwrap();
    assert_eq!(
        settings,
        json!({}),
        "a chave criada pelo app sai ao desligar"
    );
}
