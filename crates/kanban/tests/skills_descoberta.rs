use std::fs;
use std::path::Path;

use ai_ecosystem_kanban::skills::{
    analisar_skill_markdown, FonteDeSkills, HarnessSkill, OrigemSkill,
};
use tempfile::tempdir;

fn escrever(raiz: &Path, rel: &str, conteudo: &str) {
    let destino = raiz.join(rel.replace('/', std::path::MAIN_SEPARATOR_STR));
    if let Some(pai) = destino.parent() {
        fs::create_dir_all(pai).unwrap();
    }
    fs::write(destino, conteudo).unwrap();
}

#[test]
fn descoberta_le_frontmatter_tolerante() {
    let temp = tempdir().unwrap();
    let home = temp.path().join("home");
    let cofre = temp.path().join("cofre");

    // Frontmatter YAML inválido por causa de ": " sem aspas -> leitor tolerante + continuação indentada.
    escrever(
        &home,
        ".claude/skills/tdd/skill.md",
        "---\nname: \"tdd-strict\"\ndescription: Use when: x\n  and y\n---\nCorpo ignorado.\n",
    );
    // Sem frontmatter e `>` isolado -> fallback para primeira linha não-título do corpo (até 240 chars).
    escrever(
        &home,
        ".claude/skills/sem-fm/SKILL.md",
        "# Titulo\n\nPrimeira linha util do corpo.\n",
    );
    escrever(
        &home,
        ".claude/skills/bloco-vazio/SKILL.md",
        "---\nname: bloco-vazio\ndescription: >\n---\n## Subtitulo\nDescricao vinda do corpo.\n",
    );

    let fonte = FonteDeSkills::com_raizes(home, Some(cofre));
    let skills = fonte.listar();

    let tdd = skills.iter().find(|s| s.name == "tdd-strict").unwrap();
    assert_eq!(tdd.harness, HarnessSkill::Claude);
    assert_eq!(tdd.origin, OrigemSkill::User);
    assert_eq!(tdd.description, "Use when: x and y");

    let sem_fm = skills.iter().find(|s| s.name == "sem-fm").unwrap();
    assert_eq!(sem_fm.description, "Primeira linha util do corpo.");

    let bloco_vazio = skills.iter().find(|s| s.name == "bloco-vazio").unwrap();
    assert_eq!(bloco_vazio.description, "Descricao vinda do corpo.");

    // Verifica também `|` isolado e BOM diretamente.
    let meta_pipe = analisar_skill_markdown(
        "\u{feff}---\nname: pipe-test\ndescription: |\n---\nTexto final\n",
        "fallback",
    );
    assert_eq!(meta_pipe.name, "pipe-test");
    assert_eq!(meta_pipe.description, "Texto final");
}

#[test]
fn descoberta_deduplica_pela_prioridade() {
    let temp = tempdir().unwrap();
    let home = temp.path().join("home");
    let cofre = temp.path().join("cofre");

    // Claude: projeto vence usuário (mesmo com caixa diferente no nome).
    escrever(
        &cofre,
        ".claude/skills/mesma/SKILL.md",
        "---\nname: MesmaSkill\ndescription: Do projeto\n---\n",
    );
    escrever(
        &home,
        ".claude/skills/mesma/SKILL.md",
        "---\nname: mesmaskill\ndescription: Do usuario\n---\n",
    );

    // Antigravity: projeto (.agents) > usuário (.gemini/config/skills) > plugin > nativa;
    // cache (~/.gemini/antigravity/cache) NÃO deve ser lido.
    escrever(
        &cofre,
        ".agents/skills/multi/SKILL.md",
        "---\nname: multi\ndescription: Projeto ag\n---\n",
    );
    escrever(
        &home,
        ".gemini/config/skills/multi/SKILL.md",
        "---\nname: multi\ndescription: Usuario ag\n---\n",
    );
    escrever(
        &home,
        ".gemini/config/plugins/meu-plugin/skills/multi/SKILL.md",
        "---\nname: multi\ndescription: Plugin ag\n---\n",
    );
    escrever(
        &home,
        ".gemini/antigravity/builtin/skills/multi/SKILL.md",
        "---\nname: multi\ndescription: Nativa ag\n---\n",
    );

    // Usuário vence plugin e nativa.
    escrever(
        &home,
        ".gemini/antigravity/skills/user-wins/SKILL.md",
        "---\nname: user-wins\ndescription: Usuario vence\n---\n",
    );
    escrever(
        &home,
        ".gemini/antigravity-cli/builtin/skills/user-wins/SKILL.md",
        "---\nname: user-wins\ndescription: Nativa perde\n---\n",
    );

    // Plugin vence nativa.
    escrever(
        &home,
        ".gemini/config/plugins/p1/skills/plugin-wins/SKILL.md",
        "---\nname: plugin-wins\ndescription: Plugin vence\n---\n",
    );
    escrever(
        &home,
        ".gemini/antigravity-ide/builtin/skills/plugin-wins/SKILL.md",
        "---\nname: plugin-wins\ndescription: Nativa perde\n---\n",
    );

    // Cache do Antigravity não é lido.
    escrever(
        &home,
        ".gemini/antigravity/cache/ignored/skills/do-cache/SKILL.md",
        "---\nname: do-cache\ndescription: Nao deve aparecer\n---\n",
    );

    let skills = FonteDeSkills::com_raizes(home, Some(cofre)).listar();

    let claude_mesma: Vec<_> = skills
        .iter()
        .filter(|s| s.harness == HarnessSkill::Claude && s.name.eq_ignore_ascii_case("mesmaskill"))
        .collect();
    assert_eq!(claude_mesma.len(), 1);
    assert_eq!(claude_mesma[0].origin, OrigemSkill::Project);
    assert_eq!(claude_mesma[0].description, "Do projeto");

    let ag_multi: Vec<_> = skills
        .iter()
        .filter(|s| s.harness == HarnessSkill::Antigravity && s.name == "multi")
        .collect();
    assert_eq!(ag_multi.len(), 1);
    assert_eq!(ag_multi[0].origin, OrigemSkill::Project);
    assert_eq!(ag_multi[0].description, "Projeto ag");

    let ag_user = skills
        .iter()
        .find(|s| s.harness == HarnessSkill::Antigravity && s.name == "user-wins")
        .unwrap();
    assert_eq!(ag_user.origin, OrigemSkill::User);

    let ag_plugin = skills
        .iter()
        .find(|s| s.harness == HarnessSkill::Antigravity && s.name == "plugin-wins")
        .unwrap();
    assert_eq!(ag_plugin.origin, OrigemSkill::Plugin);

    assert!(!skills.iter().any(|s| s.name == "do-cache"));
}

#[test]
fn descoberta_qualifica_skill_de_plugin() {
    let temp = tempdir().unwrap();
    let home = temp.path().join("home");
    let install_dir = temp.path().join("plugin-instalado");

    // Plugin do Claude via installed_plugins.json -> nome qualificado "<plugin>:<name>".
    escrever(
        &install_dir,
        "skills/revisar/SKILL.md",
        "---\nname: revisar\ndescription: Revisa codigo\n---\n",
    );
    let install_json = serde_json::json!({
        "plugins": {
            "frontend-design@oficial": [
                { "installPath": install_dir.to_string_lossy() }
            ]
        }
    });
    escrever(
        &home,
        ".claude/plugins/installed_plugins.json",
        &install_json.to_string(),
    );

    // Synced do Claude -> plugin "anthropic-skills".
    escrever(
        &home,
        ".claude/skills/synced/conta1/docx/SKILL.md",
        "---\nname: docx\ndescription: Documentos\n---\n",
    );

    // Plugin do Antigravity -> nome puro, mas com campo `plugin` preenchido.
    escrever(
        &home,
        ".gemini/config/plugins/meu-ag/skills/planejar/SKILL.md",
        "---\nname: planejar\ndescription: Planeja tarefas\n---\n",
    );

    let skills = FonteDeSkills::com_raizes(home, None).listar();

    let claude_plugin = skills
        .iter()
        .find(|s| s.harness == HarnessSkill::Claude && s.name == "frontend-design:revisar")
        .unwrap();
    assert_eq!(claude_plugin.origin, OrigemSkill::Plugin);
    assert_eq!(claude_plugin.plugin.as_deref(), Some("frontend-design"));

    let claude_synced = skills
        .iter()
        .find(|s| s.harness == HarnessSkill::Claude && s.name == "anthropic-skills:docx")
        .unwrap();
    assert_eq!(claude_synced.origin, OrigemSkill::Plugin);
    assert_eq!(claude_synced.plugin.as_deref(), Some("anthropic-skills"));

    let ag_plugin = skills
        .iter()
        .find(|s| s.harness == HarnessSkill::Antigravity && s.name == "planejar")
        .unwrap();
    assert_eq!(ag_plugin.origin, OrigemSkill::Plugin);
    assert_eq!(ag_plugin.plugin.as_deref(), Some("meu-ag"));
}
