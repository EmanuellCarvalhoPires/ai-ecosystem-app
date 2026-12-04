//! Testes de integração e unidade para frontmatter, notas, skills e perfil Sobre mim.

use std::fs;

use ai_ecosystem_scripts::frontmatter::{corpo_da_nota, ler_props, limpar, tags, Valor};
use ai_ecosystem_scripts::notas::listar_notas;
use ai_ecosystem_scripts::perfil::{json_antigravity, json_claude, montar_perfil, ConfigPerfil};
use ai_ecosystem_scripts::skills::{gerar, planejar, sincronizar, slug};
use ai_ecosystem_scripts::MARCA_SKILL;

#[test]
fn frontmatter_props_simples_e_listas() {
    let texto = r#"---
titulo: Teste de Frontmatter
versao: 2
tags:
  - #tag1
  - tag2
autores:
  - Alice
  - Bob
---
Corpo aqui
"#;

    let props = ler_props(texto);
    assert_eq!(
        props.get("titulo").unwrap().como_texto(),
        Some("Teste de Frontmatter")
    );
    assert_eq!(props.get("versao").unwrap().como_texto(), Some("2"));

    let lista_autores = props.get("autores").unwrap().como_lista();
    assert_eq!(lista_autores, vec!["Alice".to_string(), "Bob".to_string()]);

    let t = tags(&props);
    assert_eq!(t, vec!["tag1".to_string(), "tag2".to_string()]);
}

#[test]
fn frontmatter_valor_vazio_vira_lista() {
    let texto = r#"---
itens:
  - primeiro
  - segundo
vazio:
---
"#;

    let props = ler_props(texto);
    assert_eq!(props.get("vazio").unwrap().como_texto(), None);
    assert_eq!(
        props.get("vazio").unwrap().como_lista(),
        Vec::<String>::new()
    );

    let itens = props.get("itens").unwrap().como_lista();
    assert_eq!(itens, vec!["primeiro".to_string(), "segundo".to_string()]);
}

#[test]
fn frontmatter_sem_fechamento_devolve_vazio() {
    let sem_fechamento = "---\n\
titulo: Teste\n\
descricao: sem o separador final\n";
    assert!(ler_props(sem_fechamento).is_empty());

    let sem_abertura = "titulo: Teste\n---\nCorpo\n";
    assert!(ler_props(sem_abertura).is_empty());
}

#[test]
fn frontmatter_remove_aspas() {
    assert_eq!(
        limpar("\"texto com aspas duplas\""),
        "texto com aspas duplas"
    );
    assert_eq!(
        limpar("'texto com aspas simples'"),
        "texto com aspas simples"
    );
    assert_eq!(limpar("\"aspas misturadas'"), "\"aspas misturadas'");
    assert_eq!(limpar("sem aspas"), "sem aspas");
    assert_eq!(limpar("\"\""), "");
    assert_eq!(limpar("''"), "");
    assert_eq!(limpar("\""), "\"");
}

#[test]
fn corpo_remove_frontmatter() {
    let com_fm = "---\n\
titulo: Nota\n\
---\n\n\
Linha 1 do corpo.\n\
Linha 2 do corpo.\n";
    assert_eq!(
        corpo_da_nota(com_fm),
        "Linha 1 do corpo.\nLinha 2 do corpo.\n"
    );

    let sem_fm = "Texto simples\nsem frontmatter\n";
    assert_eq!(corpo_da_nota(sem_fm), "Texto simples\nsem frontmatter\n");

    let fm_sem_fechamento = "---\n\
resto do texto aqui\n\
outra linha\n";
    assert_eq!(
        corpo_da_nota(fm_sem_fechamento),
        "resto do texto aqui\noutra linha\n"
    );
}

#[test]
fn slug_remove_acentos_e_limita_64() {
    let original = "  Ação Rápida & Execução de Fluxo: Teste! Com Muita Acentuação e Palavras Longas Demais Para Caber  ";
    let s = slug(original);
    assert_eq!(
        s,
        "acao-rapida-execucao-de-fluxo-teste-com-muita-acentuacao-e-palav"
    );
    assert!(s.chars().count() <= 64);
    assert!(!s.starts_with('-'));
    assert!(!s.ends_with('-'));
    assert_eq!(slug("---teste---"), "teste");
}

#[test]
fn skill_gerada_formato_exato() {
    let mut props = std::collections::BTreeMap::new();
    props.insert("skill".to_string(), Valor::Texto("true".to_string()));
    props.insert(
        "skill_descricao".to_string(),
        Valor::Texto("Cria um commit com mensagem padrão.".to_string()),
    );
    props.insert(
        "skill_nome".to_string(),
        Valor::Texto("commit-padrao".to_string()),
    );
    props.insert(
        "efeito".to_string(),
        Valor::Texto("grava alterações no git".to_string()),
    );

    let corpo = "1. git add .\n2. git commit\n";
    let (nome, conteudo) = gerar("Fluxo Commit", &props, corpo).unwrap();

    assert_eq!(nome, "commit-padrao");

    let esperado = "---\n\
name: commit-padrao\n\
description: \"Cria um commit com mensagem padrão.\"\n\
---\n\n\
> Skill gerada da nota [[Fluxo Commit]] do cofre por `scripts/sincronizar_skills.py`.\n\
> Não edite aqui: edite a nota e rode o script (ele também roda ao abrir uma sessão).\n\
> Efeito do fluxo: `grava alterações no git` (regras de confirmação no CLAUDE.md do cofre).\n\n\
# Fluxo Commit\n\n\
1. git add .\n\
2. git commit\n";

    assert_eq!(conteudo, esperado);
}

#[test]
fn skill_sem_descricao_e_erro() {
    let mut props = std::collections::BTreeMap::new();
    props.insert("skill".to_string(), Valor::Texto("true".to_string()));

    let erro = gerar("Minha Nota", &props, "corpo").unwrap_err();
    assert_eq!(
        erro,
        "a nota 'Minha Nota' tem skill: true, mas não tem skill_descricao"
    );

    props.insert(
        "skill_descricao".to_string(),
        Valor::Texto("   ".to_string()),
    );
    let erro2 = gerar("Minha Nota", &props, "corpo").unwrap_err();
    assert_eq!(
        erro2,
        "a nota 'Minha Nota' tem skill: true, mas não tem skill_descricao"
    );

    props.insert(
        "skill_descricao".to_string(),
        Valor::Lista(vec!["item 1".to_string()]),
    );
    let erro3 = gerar("Minha Nota", &props, "corpo").unwrap_err();
    assert_eq!(
        erro3,
        "a nota 'Minha Nota' tem skill: true, mas skill_descricao não pode ser uma lista"
    );
}

#[test]
fn descricao_com_aspas_e_dois_pontos() {
    let mut props = std::collections::BTreeMap::new();
    props.insert("skill".to_string(), Valor::Texto("true".to_string()));
    props.insert(
        "skill_descricao".to_string(),
        Valor::Texto("Dispara quando o usuário diz: \"iniciar build\"".to_string()),
    );

    let (nome, conteudo) = gerar("Build", &props, "executar cargo build\n").unwrap();
    assert_eq!(nome, "build");
    assert!(
        conteudo.contains("description: \"Dispara quando o usuário diz: \\\"iniciar build\\\"\"")
    );
}

#[test]
fn varredura_ignora_pastas() {
    let temp = tempfile::tempdir().unwrap();
    let cofre = temp.path();

    let pastas = [
        ".obsidian",
        ".trash",
        ".git",
        "scratch",
        "Legado",
        "node_modules",
        ".claude",
        ".agents",
        "MCPs/Tools",
        "MCPs/Requests",
    ];

    for p in &pastas {
        let dir = cofre.join(p);
        fs::create_dir_all(&dir).unwrap();
        fs::write(dir.join("nota.md"), "# Ignorada").unwrap();
    }

    let pasta_valida = cofre.join("Fluxos");
    fs::create_dir_all(&pasta_valida).unwrap();
    fs::write(pasta_valida.join("nota_valida.md"), "# Valida").unwrap();

    let pasta_mcp_valida = cofre.join("MCPs").join("Docs");
    fs::create_dir_all(&pasta_mcp_valida).unwrap();
    fs::write(pasta_mcp_valida.join("manual.md"), "# MCP Doc").unwrap();

    let notas = listar_notas(cofre);
    assert_eq!(notas.len(), 2);
    assert_eq!(
        notas[0].file_name().unwrap().to_str().unwrap(),
        "nota_valida.md"
    );
    assert_eq!(notas[1].file_name().unwrap().to_str().unwrap(), "manual.md");
}

#[test]
fn sincroniza_cria_nos_dois_destinos() {
    let temp = tempfile::tempdir().unwrap();
    let cofre = temp.path();

    let nota_path = cofre.join("Fluxo.md");
    fs::write(
        &nota_path,
        "---\n\
skill: true\n\
skill_descricao: Descricao do fluxo\n\
---\n\
# Fluxo\n\
Passo 1.\n",
    )
    .unwrap();

    let relatorio = sincronizar(cofre, false);
    assert_eq!(relatorio.ativas, 1);
    assert!(relatorio.erros.is_empty());
    assert_eq!(relatorio.mudancas.len(), 2);
    assert!(relatorio.mudancas[0].contains("criada (.claude): fluxo  <- [[Fluxo]]"));
    assert!(relatorio.mudancas[1].contains("criada (.agents): fluxo  <- [[Fluxo]]"));

    let skill_claude = cofre
        .join(".claude")
        .join("skills")
        .join("fluxo")
        .join("SKILL.md");
    let marca_claude = cofre
        .join(".claude")
        .join("skills")
        .join("fluxo")
        .join(MARCA_SKILL);
    let skill_agents = cofre
        .join(".agents")
        .join("skills")
        .join("fluxo")
        .join("SKILL.md");
    let marca_agents = cofre
        .join(".agents")
        .join("skills")
        .join("fluxo")
        .join(MARCA_SKILL);

    assert!(skill_claude.exists());
    assert!(marca_claude.exists());
    assert!(skill_agents.exists());
    assert!(marca_agents.exists());

    let marca_conteudo = fs::read_to_string(&marca_claude).unwrap();
    assert_eq!(marca_conteudo, "Gerada por scripts/sincronizar_skills.py\n");
}

#[test]
fn sincroniza_idempotente_nao_reescreve() {
    let temp = tempfile::tempdir().unwrap();
    let cofre = temp.path();

    fs::write(
        cofre.join("Nota.md"),
        "---\n\
skill: true\n\
skill_descricao: Teste\n\
---\n\
Corpo\n",
    )
    .unwrap();

    let r1 = sincronizar(cofre, false);
    assert_eq!(r1.mudancas.len(), 2);

    let r2 = sincronizar(cofre, false);
    assert!(r2.mudancas.is_empty());
    assert!(r2.erros.is_empty());
    assert_eq!(r2.ativas, 1);
}

#[test]
fn sincroniza_remove_so_com_marca() {
    let temp = tempfile::tempdir().unwrap();
    let cofre = temp.path();

    let skill_orfa = cofre.join(".claude").join("skills").join("antiga");
    fs::create_dir_all(&skill_orfa).unwrap();
    fs::write(skill_orfa.join("SKILL.md"), "antigo").unwrap();
    fs::write(
        skill_orfa.join(MARCA_SKILL),
        "Gerada por scripts/sincronizar_skills.py\n",
    )
    .unwrap();

    let r = sincronizar(cofre, false);
    assert_eq!(r.ativas, 0);
    assert_eq!(r.mudancas.len(), 1);
    assert!(r.mudancas[0].contains("removida (.claude): antiga (a nota não tem mais skill: true)"));
    assert!(!skill_orfa.exists());
}

#[test]
fn sincroniza_nao_sobrescreve_skill_sem_marca() {
    let temp = tempfile::tempdir().unwrap();
    let cofre = temp.path();

    let skill_manual = cofre.join(".claude").join("skills").join("meu-fluxo");
    fs::create_dir_all(&skill_manual).unwrap();
    fs::write(skill_manual.join("SKILL.md"), "conteudo manual original").unwrap();

    fs::write(
        cofre.join("meu-fluxo.md"),
        "---\n\
skill: true\n\
skill_descricao: Descricao\n\
---\n\
Novo corpo\n",
    )
    .unwrap();

    let r = sincronizar(cofre, false);
    assert!(!r.erros.is_empty());
    assert!(r
        .erros
        .iter()
        .any(|e| e.contains("já existe sem a marca .gerado-pelo-cofre")));

    let lido = fs::read_to_string(skill_manual.join("SKILL.md")).unwrap();
    assert_eq!(lido, "conteudo manual original");
}

#[test]
fn sincroniza_dry_run_nao_grava() {
    let temp = tempfile::tempdir().unwrap();
    let cofre = temp.path();

    fs::write(
        cofre.join("Fluxo.md"),
        "---\n\
skill: true\n\
skill_descricao: Descricao simulada\n\
---\n\
Corpo\n",
    )
    .unwrap();

    let relatorio = sincronizar(cofre, true);
    assert_eq!(relatorio.mudancas.len(), 2);
    assert!(relatorio.erros.is_empty());

    let skill_claude = cofre
        .join(".claude")
        .join("skills")
        .join("fluxo")
        .join("SKILL.md");
    assert!(!skill_claude.exists());
}

#[test]
fn nome_duplicado_e_erro() {
    let temp = tempfile::tempdir().unwrap();
    let cofre = temp.path();

    fs::write(
        cofre.join("a_duplicado.md"),
        "---\n\
skill: true\n\
skill_nome: duplicado\n\
skill_descricao: Desc 1\n\
---\n\
Corpo 1\n",
    )
    .unwrap();

    fs::write(
        cofre.join("b_duplicado.md"),
        "---\n\
skill: true\n\
skill_nome: duplicado\n\
skill_descricao: Desc 2\n\
---\n\
Corpo 2\n",
    )
    .unwrap();

    let plan = planejar(cofre);
    assert_eq!(plan.skills.len(), 1);
    assert_eq!(plan.skills[0].nota, "a_duplicado");
    assert_eq!(plan.erros.len(), 1);
    assert!(plan.erros[0].contains("duas notas geram o mesmo nome de skill 'duplicado'"));
}

#[test]
fn perfil_inclui_so_notas_do_moc() {
    let temp = tempfile::tempdir().unwrap();
    let cofre = temp.path();
    let sobre_mim = cofre.join("Sobre mim");
    fs::create_dir_all(&sobre_mim).unwrap();

    fs::write(
        sobre_mim.join("Hobbies.md"),
        "---\n\
up: \"[[MOC - Sobre mim]]\"\n\
---\n\
Gosto de programação e música.\n",
    )
    .unwrap();

    fs::write(
        sobre_mim.join("Outra.md"),
        "---\n\
up: \"[[Outro MOC]]\"\n\
---\n\
Não deve entrar.\n",
    )
    .unwrap();

    let cfg = ConfigPerfil {
        moc: "MOC - Sobre mim".to_string(),
        pasta: "Sobre mim".to_string(),
        excluir: vec!["Logins e Senhas".to_string()],
        limite: 10_000,
    };

    let perfil = montar_perfil(cofre, &cfg);
    assert!(perfil.contains("## Nota: Hobbies"));
    assert!(perfil.contains("Gosto de programação e música."));
    assert!(!perfil.contains("## Nota: Outra"));
    assert!(!perfil.contains("Não deve entrar."));
}

#[test]
fn perfil_exclui_logins_e_contatos() {
    let temp = tempfile::tempdir().unwrap();
    let cofre = temp.path();
    let sobre_mim = cofre.join("Sobre mim");
    fs::create_dir_all(&sobre_mim).unwrap();

    fs::write(
        sobre_mim.join("Logins e Senhas.md"),
        "---\n\
up: \"[[MOC - Sobre mim]]\"\n\
---\n\
usuario: teste\n\
senha: 123\n",
    )
    .unwrap();

    fs::write(
        sobre_mim.join("Contatos Telefônicos.md"),
        "---\n\
up: \"[[MOC - Sobre mim]]\"\n\
---\n\
telefone: 9999-8888\n",
    )
    .unwrap();

    fs::write(
        sobre_mim.join("Bio.md"),
        "---\n\
up: \"[[MOC - Sobre mim]]\"\n\
---\n\
Biografia pública.\n",
    )
    .unwrap();

    let cfg = ConfigPerfil {
        moc: "MOC - Sobre mim".to_string(),
        pasta: "Sobre mim".to_string(),
        excluir: vec![
            "Logins e Senhas".to_string(),
            "Contatos Telefônicos".to_string(),
        ],
        limite: 10_000,
    };

    let perfil = montar_perfil(cofre, &cfg);
    assert!(!perfil.contains("Logins e Senhas"));
    assert!(!perfil.contains("Contatos Telefônicos"));
    assert!(perfil.contains("## Nota: Bio"));
    assert!(perfil.contains("Biografia pública."));
}

#[test]
fn perfil_ordem_perfil_para_o_claude_primeiro() {
    let temp = tempfile::tempdir().unwrap();
    let cofre = temp.path();
    let sobre_mim = cofre.join("Sobre mim");
    fs::create_dir_all(&sobre_mim).unwrap();

    fs::write(
        sobre_mim.join("A - Geral.md"),
        "---\n\
up: \"[[MOC - Sobre mim]]\"\n\
---\n\
Geral.\n",
    )
    .unwrap();

    fs::write(
        sobre_mim.join("Perfil para o Claude.md"),
        "---\n\
up: \"[[MOC - Sobre mim]]\"\n\
---\n\
Instruções prioritárias para o Claude.\n",
    )
    .unwrap();

    fs::write(
        sobre_mim.join("Z - Final.md"),
        "---\n\
up: \"[[MOC - Sobre mim]]\"\n\
---\n\
Final.\n",
    )
    .unwrap();

    let cfg = ConfigPerfil {
        moc: "MOC - Sobre mim".to_string(),
        pasta: "Sobre mim".to_string(),
        excluir: Vec::new(),
        limite: 10_000,
    };

    let perfil = montar_perfil(cofre, &cfg);
    let pos_claude = perfil.find("## Nota: Perfil para o Claude").unwrap();
    let pos_a = perfil.find("## Nota: A - Geral").unwrap();
    let pos_z = perfil.find("## Nota: Z - Final").unwrap();

    assert!(pos_claude < pos_a);
    assert!(pos_a < pos_z);
}

#[test]
fn perfil_respeita_limite_em_chars() {
    let temp = tempfile::tempdir().unwrap();
    let cofre = temp.path();
    let sobre_mim = cofre.join("Sobre mim");
    fs::create_dir_all(&sobre_mim).unwrap();

    fs::write(
        sobre_mim.join("Texto.md"),
        "---\n\
up: \"[[MOC - Sobre mim]]\"\n\
---\n\
Ação, emoção, coração, café, maçã, João, bênção, água, 🌟, 🚀.\n",
    )
    .unwrap();

    let limite = 175;
    let cfg = ConfigPerfil {
        moc: "MOC - Sobre mim".to_string(),
        pasta: "Sobre mim".to_string(),
        excluir: Vec::new(),
        limite,
    };

    let perfil = montar_perfil(cofre, &cfg);
    assert!(perfil.chars().count() <= limite);
    assert!(!perfil.is_empty());
}

#[test]
fn perfil_cai_para_cofre_inteiro_sem_pasta() {
    let temp = tempfile::tempdir().unwrap();
    let cofre = temp.path();

    fs::write(
        cofre.join("NaRaiz.md"),
        "---\n\
up: \"[[MOC - Sobre mim]]\"\n\
---\n\
Nota na raiz.\n",
    )
    .unwrap();

    let cfg = ConfigPerfil {
        moc: "MOC - Sobre mim".to_string(),
        pasta: "Sobre mim".to_string(),
        excluir: Vec::new(),
        limite: 10_000,
    };

    let perfil = montar_perfil(cofre, &cfg);
    assert!(perfil.contains("## Nota: NaRaiz"));
    assert!(perfil.contains("Nota na raiz."));
}

#[test]
fn perfil_json_claude_e_antigravity() {
    let ctx = "Contexto de teste para Claude e Antigravity";

    let j_claude = json_claude(ctx);
    assert_eq!(
        j_claude["hookSpecificOutput"]["hookEventName"],
        "SessionStart"
    );
    assert_eq!(j_claude["hookSpecificOutput"]["additionalContext"], ctx);

    let j_anti = json_antigravity(ctx);
    assert_eq!(
        j_anti["injectSteps"][0]["systemMessage"]["systemMessage"],
        ctx
    );
}
