use std::collections::BTreeMap;
use std::fs;
use std::path::Path;
use std::sync::{Arc, Mutex};

use ai_ecosystem_core::compartilhado::ExecutorTools;
use ai_ecosystem_core::mcp::Futuro;
use ai_ecosystem_kanban::adf_markdown::{adf_para_markdown, adf_para_markdown_padrao, OpcoesAdf};
use ai_ecosystem_kanban::cofre::CofreNotas;
use ai_ecosystem_kanban::configuracao::ConfiguracaoKanban;
use ai_ecosystem_kanban::jira::{
    analisar_nota_de_prefixos, analisar_referencias_jira, buscar_issue, carregar_instancias_jira,
    instancia_da_nota, neutralizar_titulos_de_secao, resolver_referencia_jira, url_navegador,
    CodigoErroJira, ErroReferenciaJira, ErroResolucaoJira, InstanciaJira, MotivoEscolhaJira,
    OrigemResolucaoJira, ResolucaoReferenciaJira, CAMPOS_JIRA,
};
use ai_ecosystem_kanban::operacoes::{AcaoChecklist, AlvoChecklist};
use ai_ecosystem_kanban::quadro::analisar_quadro;
use ai_ecosystem_kanban::servico::{OpcoesNovoTicket, ServicoKanban};
use ai_ecosystem_kanban::skills::{
    analisar_skill_markdown, aplicar_mudancas_de_skills, descobrir_skills, instrucao_de_skills,
    resolver_skills_do_ticket, FonteDeSkills, HarnessSkill, OrigemSkill, SkillDescoberta,
    SkillTicket, TicketSkillStatus,
};
use ai_ecosystem_kanban::ticket::{analisar_ticket, Agora};
use ai_ecosystem_kanban::tipos::TipoVinculo;
use serde_json::{json, Map, Value};
use tempfile::tempdir;

const QUADRO: &str = "Projetos/Board1.md";
const QUADRO_MD: &str =
    "---\nkanban-plugin: board\n---\n\n## Backlog\n\n## Em Andamento\n\n## Concluído\n";

fn agora_fixa() -> Agora {
    Agora::fixa(
        "2026-11-15T12:00:00.000Z",
        1_763_208_000_000,
        "15/11/2026, 09:00:00",
    )
}

fn escrever_arquivo(raiz: &Path, rel: &str, conteudo: &str) {
    let destino = raiz.join(rel.replace('/', std::path::MAIN_SEPARATOR_STR));
    if let Some(pai) = destino.parent() {
        fs::create_dir_all(pai).unwrap();
    }
    fs::write(destino, conteudo).unwrap();
}

#[derive(Clone)]
struct ChamadaExecutor {
    tool_id: String,
    args: Value,
    modulo: String,
}

struct ExecutorFalso {
    chamadas: Mutex<Vec<ChamadaExecutor>>,
    respostas: Mutex<Vec<Value>>,
}

impl ExecutorFalso {
    fn com_respostas(respostas: Vec<Value>) -> Arc<Self> {
        Arc::new(Self {
            chamadas: Mutex::new(Vec::new()),
            respostas: Mutex::new(respostas),
        })
    }

    fn chamadas(&self) -> Vec<ChamadaExecutor> {
        self.chamadas.lock().unwrap().clone()
    }
}

impl ExecutorTools for ExecutorFalso {
    fn executar<'a>(
        &'a self,
        tool_id: &'a str,
        args: Value,
        modulo_chamador: &'a str,
    ) -> Futuro<'a, Value> {
        let tid = tool_id.to_string();
        let mod_str = modulo_chamador.to_string();
        Box::pin(async move {
            self.chamadas.lock().unwrap().push(ChamadaExecutor {
                tool_id: tid,
                args,
                modulo: mod_str,
            });
            let mut fila = self.respostas.lock().unwrap();
            if fila.len() > 1 {
                fila.remove(0)
            } else {
                fila.first()
                    .cloned()
                    .unwrap_or_else(|| json!({"isError": true, "content": [{"type": "text", "text": "sem resposta configurada"}]}))
            }
        })
    }
}

fn envelope_mcp_body(status: u16, body: &str) -> Value {
    let payload = json!({
        "status": status,
        "ok": (200..300).contains(&status),
        "headers": {},
        "body": body,
    });
    json!({
        "content": [{"type": "text", "text": payload.to_string()}],
        "isError": false,
    })
}

fn issue_exemplo_json() -> Value {
    json!({
        "key": "ATL-437",
        "fields": {
            "summary": "  Corrigir o login  ",
            "status": { "name": "Em andamento" },
            "issuetype": { "name": "Bug" },
            "assignee": { "displayName": "Ana Souza" },
            "duedate": "2026-12-01",
            "labels": ["api", "urgente"],
            "priority": { "name": "High" },
            "description": {
                "type": "doc",
                "version": 1,
                "content": [
                    { "type": "paragraph", "content": [{ "type": "text", "text": "Falha ao " }, { "type": "text", "text": "entrar", "marks": [{"type": "strong"}] }, { "type": "text", "text": "." }] }
                ]
            }
        }
    })
}

fn criar_instancias_e_prefixos(raiz: &Path) {
    escrever_arquivo(
        raiz,
        "MCP/Jira Instance Access/Jira Access - Globex.md",
        "---\ntags:\n  - atlassian/instance\nurl: https://globex.atlassian.net/\n---\n",
    );
    escrever_arquivo(
        raiz,
        "MCP/Jira Instance Access/Jira Access - Acme.md",
        "---\ntags: [jira/instance]\nurl: https://acme.atlassian.net\n---\n",
    );
    escrever_arquivo(
        raiz,
        "MCP/Jira Instance Access/Jira Access - Initech.md",
        "---\ntags: [\"#atlassian/instance\"]\nurl: https://initech.atlassian.net\n---\n",
    );
    escrever_arquivo(
        raiz,
        "MCP/Jira Instance Access/Prefixos de Projetos Jira.md",
        [
            "---",
            "tags: [jira]",
            "---",
            "# Prefixos de Projetos Jira",
            "",
            "## Prefixos que existem em mais de uma instância",
            "",
            "| Prefixo | Instâncias |",
            "| --- | --- |",
            "| `ATL` | Globex, Acme |",
            "| `OG` | Globex, Initech |",
            "",
            "## Globex (58 projetos)",
            "",
            "| Prefixo | Projeto | Tipo |",
            "| --- | --- | --- |",
            "| `ATL` | Globex - Agile Tools | software |",
            "| `DEVAT` | Desenvolvimento Atlassian | software |",
            "",
            "## Acme (39 projetos)",
            "",
            "| Prefixo | Projeto | Tipo |",
            "| --- | --- | --- |",
            "| `ATL` | Atlas | software |",
            "| `ZED` | Zed | software |",
        ]
        .join("\n")
        .as_str(),
    );
}

fn skill_fake(harness: HarnessSkill, name: &str, path: &str) -> SkillDescoberta {
    SkillDescoberta {
        harness,
        name: name.to_string(),
        description: format!("Desc {name}"),
        origin: OrigemSkill::User,
        plugin: None,
        path: path.to_string(),
    }
}

// ============================================================================
// 6.2 Skills
// ============================================================================

#[test]
fn skills_instrucao_e_status() {
    assert_eq!(instrucao_de_skills(&[]), None);

    let fonte = FonteDeSkills::fixa(
        vec![
            skill_fake(HarnessSkill::Claude, "grill-me", "/c/grill-me/SKILL.md"),
            skill_fake(HarnessSkill::Antigravity, "guide", "C:/g/guide/SKILL.md"),
        ],
        true,
    );

    let ticket_skills = vec![
        SkillTicket {
            harness: HarnessSkill::Claude,
            name: "grill-me".to_string(),
        },
        SkillTicket {
            harness: HarnessSkill::Claude,
            name: "plug:revisar".to_string(),
        },
        SkillTicket {
            harness: HarnessSkill::Antigravity,
            name: "guide".to_string(),
        },
    ];

    let resolvido = resolver_skills_do_ticket(&ticket_skills, Some(&fonte));
    assert_eq!(
        resolvido,
        vec![
            TicketSkillStatus {
                harness: HarnessSkill::Claude,
                name: "grill-me".to_string(),
                found: Some(true),
                path: Some("/c/grill-me/SKILL.md".to_string()),
            },
            TicketSkillStatus {
                harness: HarnessSkill::Claude,
                name: "plug:revisar".to_string(),
                found: Some(false),
                path: None,
            },
            TicketSkillStatus {
                harness: HarnessSkill::Antigravity,
                name: "guide".to_string(),
                found: Some(true),
                path: Some("C:/g/guide/SKILL.md".to_string()),
            },
        ]
    );

    let texto = instrucao_de_skills(&resolvido).expect("instrucao presente");
    assert!(texto.contains("OBRIGATÓRIO"));
    assert!(texto.contains("3 skill(s)"));
    assert!(texto.contains("Skill tool"));
    assert!(texto.contains("grill-me"));
    assert!(texto.contains("plug:revisar (NÃO ENCONTRADA no disco: avise o usuário)"));
    assert!(texto.contains("guide (C:/g/guide/SKILL.md)"));

    // Sem fonte (ou fonte não suportada), found/path não vêm preenchidos, mas instrução sai.
    let sem_disco =
        resolver_skills_do_ticket(&ticket_skills, Some(&FonteDeSkills::fixa(vec![], false)));
    assert!(sem_disco
        .iter()
        .all(|s| s.found.is_none() && s.path.is_none()));
    assert!(instrucao_de_skills(&sem_disco)
        .unwrap()
        .contains("grill-me"));
}

#[test]
fn skills_harness_invalido() {
    let err = aplicar_mudancas_de_skills(&[], "gemini", &["x"], &[], None).unwrap_err();
    assert_eq!(
        err.to_string(),
        "Harness inválido: \"gemini\". Use \"claude\" ou \"antigravity\"."
    );
}

#[test]
fn skills_aceita_qualquer_nome_sem_fonte() {
    let dir = tempdir().unwrap();
    escrever_arquivo(dir.path(), QUADRO, QUADRO_MD);
    let cofre = Arc::new(CofreNotas::abrir(dir.path().to_path_buf()));
    let servico_livre = ServicoKanban::novo(
        Arc::clone(&cofre),
        ConfiguracaoKanban {
            usuario_ativo: "Mel".to_string(),
            ..Default::default()
        },
    );
    let agora = agora_fixa();

    let ticket = servico_livre
        .criar_ticket(
            QUADRO,
            "Backlog",
            "Card com skills",
            OpcoesNovoTicket::default(),
            "",
            &agora,
        )
        .unwrap()
        .ticket;

    let atualizado = servico_livre
        .definir_skills_do_ticket(
            &ticket.file_path,
            "claude",
            &["qualquer-skill"],
            &[],
            "",
            &agora,
        )
        .unwrap();
    assert_eq!(
        atualizado.skills,
        vec![SkillTicket {
            harness: HarnessSkill::Claude,
            name: "qualquer-skill".to_string(),
        }]
    );
    assert_eq!(
        atualizado.activity[0].action,
        "ativou a skill \"qualquer-skill\" (Claude)"
    );
    assert_eq!(atualizado.activity[0].author, "Mel");

    // Com fonte restrita: rejeita nome desconhecido listando amostra, mas permite desativar a skill que sumiu.
    let servico_estrito = servico_livre
        .clone()
        .com_fonte_de_skills(FonteDeSkills::fixa(
            vec![
                skill_fake(HarnessSkill::Claude, "grill-me", "/c/grill-me/SKILL.md"),
                skill_fake(HarnessSkill::Claude, "Obsidian", "/c/obsidian/SKILL.md"),
            ],
            true,
        ));
    let erro_desconhecida = servico_estrito
        .definir_skills_do_ticket(
            &ticket.file_path,
            "claude",
            &["inexistente"],
            &[],
            "",
            &agora,
        )
        .unwrap_err();
    assert_eq!(
        erro_desconhecida.to_string(),
        "A skill \"inexistente\" não existe para Claude neste computador. Skills disponíveis (amostra): grill-me, Obsidian."
    );

    // Ativa com grafia diferente e grava a grafia canônica do catálogo.
    let com_canonica = servico_estrito
        .definir_skills_do_ticket(
            &ticket.file_path,
            "claude",
            &["GRILL-ME"],
            &[],
            "Claude",
            &agora,
        )
        .unwrap();
    assert!(com_canonica
        .skills
        .iter()
        .any(|s| s.name == "grill-me" && s.harness == HarnessSkill::Claude));

    // Desativar sempre funciona mesmo que não exista no catálogo.
    let apos_off = servico_estrito
        .definir_skills_do_ticket(
            &ticket.file_path,
            "claude",
            &[],
            &["qualquer-skill"],
            "",
            &agora,
        )
        .unwrap();
    assert_eq!(
        apos_off.skills,
        vec![SkillTicket {
            harness: HarnessSkill::Claude,
            name: "grill-me".to_string(),
        }]
    );
    assert_eq!(
        apos_off.activity[0].action,
        "desativou a skill \"qualquer-skill\" (Claude)"
    );
}

#[test]
fn espelho_skills_parse_e_descoberta_no_disco() {
    // parseSkillMarkdown
    assert_eq!(
        analisar_skill_markdown(
            "---\nname: grill-me\ndescription: Entrevista o usuário\n---\n\n# x\n",
            "pasta"
        )
        .name,
        "grill-me"
    );
    assert_eq!(
        analisar_skill_markdown(
            "---\nname: x\ndescription: >\n  primeira linha\n  segunda linha\n---\n",
            "p"
        )
        .description,
        "primeira linha segunda linha"
    );
    assert_eq!(
        analisar_skill_markdown(
            "---\nname: abrir-pr\ndescription: Abre o PR. Use quando: o usuário pedir\n---\n",
            "pasta"
        )
        .description,
        "Abre o PR. Use quando: o usuário pedir"
    );
    let sem_fm =
        analisar_skill_markdown("\u{feff}# Título\n\nPrimeira linha útil.\n", "minha-pasta");
    assert_eq!(sem_fm.name, "minha-pasta");
    assert_eq!(sem_fm.description, "Primeira linha útil.");

    // discoverSkills em home e cofre temporários
    let dir = tempdir().unwrap();
    let home = dir.path().join("home");
    let vault = dir.path().join("vault");
    fs::create_dir_all(&home).unwrap();
    fs::create_dir_all(&vault).unwrap();

    assert!(descobrir_skills(&home, Some(&vault)).is_empty());

    escrever_arquivo(
        &home,
        ".claude/skills/grill-me/SKILL.md",
        "---\nname: grill-me\ndescription: Entrevista\n---\n",
    );
    escrever_arquivo(
        &home,
        ".claude/skills/synced/abc-123/docx/SKILL.md",
        "---\nname: docx\ndescription: Word\n---\n",
    );
    escrever_arquivo(
        &vault,
        ".claude/skills/proj/SKILL.md",
        "---\nname: proj\ndescription: Do projeto\n---\n",
    );
    escrever_arquivo(
        &vault,
        ".claude/skills/grill-me/SKILL.md",
        "---\nname: grill-me\ndescription: Versão do projeto\n---\n",
    );

    let plug_new = home.join(".claude/plugins/cache/mk/plug/2.0.0");
    let plug_old = home.join(".claude/plugins/cache/mk/plug/1.0.0");
    escrever_arquivo(
        &plug_new,
        "skills/revisar/SKILL.md",
        "---\nname: revisar\ndescription: Revisa\n---\n",
    );
    escrever_arquivo(
        &plug_old,
        "skills/antiga/SKILL.md",
        "---\nname: antiga\ndescription: Velha\n---\n",
    );
    escrever_arquivo(
        &plug_new,
        "inactive-skills/inativa/SKILL.md",
        "---\nname: inativa\ndescription: Não conta\n---\n",
    );
    escrever_arquivo(
        &home,
        ".claude/plugins/installed_plugins.json",
        &json!({
            "version": 2,
            "plugins": {
                "plug@mk": [{ "scope": "user", "installPath": plug_new.to_string_lossy() }]
            }
        })
        .to_string(),
    );
    escrever_arquivo(
        &home,
        ".claude/plugins/marketplaces/mk/plugins/plug/skills/catalogo/SKILL.md",
        "---\nname: catalogo\ndescription: Só catálogo\n---\n",
    );

    // Antigravity
    escrever_arquivo(
        &vault,
        ".agents/skills/ws/SKILL.md",
        "---\nname: ws\ndescription: Workspace\n---\n",
    );
    escrever_arquivo(
        &vault,
        "_agent/skills/outra/SKILL.md",
        "---\nname: outra\ndescription: Alternativa\n---\n",
    );
    escrever_arquivo(
        &home,
        ".gemini/config/skills/global/SKILL.md",
        "---\nname: global\ndescription: Global\n---\n",
    );
    escrever_arquivo(
        &home,
        ".gemini/config/plugins/gplug/skills/gp/SKILL.md",
        "---\nname: gp\ndescription: Do plugin\n---\n",
    );
    escrever_arquivo(
        &home,
        ".gemini/antigravity/builtin/skills/guide/SKILL.md",
        "---\nname: guide\ndescription: Nativa\n---\n",
    );
    escrever_arquivo(
        &home,
        ".gemini/antigravity-cli/builtin/skills/guide/SKILL.md",
        "---\nname: guide\ndescription: Nativa do CLI\n---\n",
    );
    escrever_arquivo(
        &home,
        ".gemini/antigravity/cache/marketplaces/x/plugins/p/1.0.0/skills/cache/SKILL.md",
        "---\nname: cache\ndescription: Não conta\n---\n",
    );

    let fonte = FonteDeSkills::com_raizes(home, Some(vault));
    let todas = fonte.listar();

    let mut nomes_claude: Vec<&str> = todas
        .iter()
        .filter(|s| s.harness == HarnessSkill::Claude)
        .map(|s| s.name.as_str())
        .collect();
    nomes_claude.sort();
    assert_eq!(
        nomes_claude,
        vec!["anthropic-skills:docx", "grill-me", "plug:revisar", "proj"]
    );
    let gm = todas
        .iter()
        .find(|s| s.harness == HarnessSkill::Claude && s.name == "grill-me")
        .unwrap();
    assert_eq!(gm.origin, OrigemSkill::Project);
    assert_eq!(gm.description, "Versão do projeto");

    let mut nomes_agy: Vec<&str> = todas
        .iter()
        .filter(|s| s.harness == HarnessSkill::Antigravity)
        .map(|s| s.name.as_str())
        .collect();
    nomes_agy.sort();
    assert_eq!(nomes_agy, vec!["global", "gp", "guide", "outra", "ws"]);
    let gp = todas
        .iter()
        .find(|s| s.harness == HarnessSkill::Antigravity && s.name == "gp")
        .unwrap();
    assert_eq!(gp.origin, OrigemSkill::Plugin);
    assert_eq!(gp.plugin.as_deref(), Some("gplug"));
}

// ============================================================================
// 6.3 Jira
// ============================================================================

#[tokio::test]
async fn jira_adicionar_ticket_com_executor_falso() {
    let dir = tempdir().unwrap();
    escrever_arquivo(dir.path(), QUADRO, QUADRO_MD);
    criar_instancias_e_prefixos(dir.path());

    let issue_1 = issue_exemplo_json();
    let issue_acme = json!({
        "key": "ATL-437",
        "fields": {
            "summary": "Mesma chave outra instância",
            "priority": { "name": "media" },
            "description": "## Checklist\n\nitem\n\n### Description\n\ntexto"
        }
    });

    let executor = ExecutorFalso::com_respostas(vec![
        envelope_mcp_body(200, &issue_1.to_string()),
        envelope_mcp_body(200, &issue_acme.to_string()),
    ]);

    let cofre = Arc::new(CofreNotas::abrir(dir.path().to_path_buf()));
    let servico = ServicoKanban::novo(
        Arc::clone(&cofre),
        ConfiguracaoKanban {
            usuario_ativo: "Mel".to_string(),
            ..Default::default()
        },
    )
    .com_executor(Arc::clone(&executor) as Arc<dyn ExecutorTools>);

    let agora = agora_fixa();
    // Pela URL: identifica Globex mesmo com prefixo ATL ambíguo.
    let res = servico
        .adicionar_ticket_do_jira(
            QUADRO,
            "Backlog",
            "https://globex.atlassian.net/browse/ATL-437",
            None,
            "Claude",
            &agora,
        )
        .await
        .unwrap();

    assert!(res.created);
    assert_eq!(
        res.ticket.file_path,
        "Projetos/Board1 - Cards/ATL-437 - Corrigir o login.md"
    );
    assert_eq!(res.ticket.key.as_deref(), Some("ATL-437"));
    assert_eq!(res.ticket.title.as_deref(), Some("Corrigir o login"));
    assert_eq!(res.ticket.status, "Backlog");
    assert_eq!(res.ticket.description, "Falha ao **entrar**.");
    assert_eq!(res.ticket.members, vec!["Ana Souza"]);
    assert_eq!(res.ticket.labels, vec!["api", "urgente"]);
    assert_eq!(
        res.ticket.custom_fields.get("priority"),
        Some(&json!("High"))
    );
    let jira = res.ticket.jira.as_ref().unwrap();
    assert_eq!(jira.key, "ATL-437");
    assert_eq!(jira.instance, "Globex");
    assert_eq!(jira.url, "https://globex.atlassian.net/browse/ATL-437");
    assert_eq!(jira.status.as_deref(), Some("Em andamento"));
    assert_eq!(jira.tipo.as_deref(), Some("Bug"));
    assert_eq!(jira.synced_at.as_deref(), Some(agora.iso.as_str()));
    assert_eq!(
        res.ticket.activity[0].action,
        "importou do Jira ATL-437 para \"Backlog\""
    );
    assert_eq!(res.ticket.activity[0].author, "Claude");

    // Confere a chamada exata ao ExecutorTools.
    let chamadas = executor.chamadas();
    assert_eq!(chamadas.len(), 1);
    assert_eq!(chamadas[0].tool_id, "jira_get_issue");
    assert_eq!(chamadas[0].modulo, "ai-kanban");
    assert_eq!(
        chamadas[0].args,
        json!({
            "instance": "Globex",
            "issueIdOrKey": "ATL-437",
            "fields": CAMPOS_JIRA,
        })
    );

    // Mesma chave na mesma instância não duplica e não chama executor.
    let dup = servico
        .adicionar_ticket_do_jira(QUADRO, "Concluído", "ATL-437", Some("Globex"), "", &agora)
        .await
        .unwrap();
    assert!(!dup.created);
    assert_eq!(dup.ticket.file_path, res.ticket.file_path);
    assert_eq!(executor.chamadas().len(), 1);

    // Mesma chave em OUTRA instância (Acme) é permitida, mapeia prioridade "media" -> "Média"
    // e neutraliza títulos de seção internos.
    let outra = servico
        .adicionar_ticket_do_jira(QUADRO, "Backlog", "ATL-437", Some("Acme"), "", &agora)
        .await
        .unwrap();
    assert!(outra.created);
    assert_eq!(
        outra.ticket.file_path,
        "Projetos/Board1 - Cards/ATL-437 - Mesma chave outra instância.md"
    );
    assert_eq!(
        outra.ticket.custom_fields.get("priority"),
        Some(&json!("Média"))
    );
    assert_eq!(
        outra.ticket.description,
        "#### Checklist\n\nitem\n\n#### Description\n\ntexto"
    );
    let nota_outra = cofre.ler(&outra.ticket.file_path).unwrap();
    let relido = analisar_ticket(&nota_outra, &outra.ticket.file_path, &agora);
    assert!(relido.checklists.is_empty());
    assert_eq!(
        neutralizar_titulos_de_secao("## Histórico\n#### Checklist"),
        "#### Histórico\n#### Checklist"
    );
}

#[tokio::test]
async fn jira_atualizar_ticket_preserva_colunas() {
    let dir = tempdir().unwrap();
    escrever_arquivo(dir.path(), QUADRO, QUADRO_MD);
    criar_instancias_e_prefixos(dir.path());

    let executor = ExecutorFalso::com_respostas(vec![
        envelope_mcp_body(200, &issue_exemplo_json().to_string()),
        // Segunda resposta: mudou tudo no Jira, inclusive status para "Done" e título com "[v2]"
        envelope_mcp_body(
            200,
            &json!({
                "key": "ATL-437",
                "fields": {
                    "summary": "Corrigir o login [v2]",
                    "status": { "name": "Done" },
                    "issuetype": { "name": "Story" },
                    "assignee": { "displayName": "Bruno Lima" },
                    "duedate": "2027-01-15",
                    "labels": ["sso", "backend"],
                    "priority": { "name": "Urgente" },
                    "description": "Nova descrição"
                }
            })
            .to_string(),
        ),
    ]);

    let cofre = Arc::new(CofreNotas::abrir(dir.path().to_path_buf()));
    let servico = ServicoKanban::novo(
        Arc::clone(&cofre),
        ConfiguracaoKanban {
            usuario_ativo: "Mel".to_string(),
            ..Default::default()
        },
    )
    .com_executor(Arc::clone(&executor) as Arc<dyn ExecutorTools>);

    let agora_inicial = agora_fixa();
    let mut ticket = servico
        .adicionar_ticket_do_jira(
            QUADRO,
            "Em Andamento",
            "https://globex.atlassian.net/browse/ATL-437",
            None,
            "",
            &agora_inicial,
        )
        .await
        .unwrap()
        .ticket;

    // Edições locais do usuário / IA antes de atualizar do Jira.
    servico
        .gerenciar_checklist(
            &ticket.file_path,
            AcaoChecklist::Add,
            AlvoChecklist::Texto("Escrever teste"),
            "",
            &agora_inicial,
        )
        .unwrap();
    servico
        .adicionar_comentario_ao_ticket(
            &ticket.file_path,
            "Mel",
            "Falar com o cliente",
            &agora_inicial,
        )
        .unwrap();
    servico
        .anexar_bytes(
            &ticket.file_path,
            QUADRO,
            "doc.pdf",
            &[1u8, 2, 3],
            "",
            &agora_inicial,
        )
        .unwrap();
    let outro = servico
        .criar_ticket(
            QUADRO,
            "Backlog",
            "Outro",
            OpcoesNovoTicket::default(),
            "",
            &agora_inicial,
        )
        .unwrap()
        .ticket;
    servico
        .vincular_tickets(
            &ticket.file_path,
            &outro.file_path,
            TipoVinculo::Blocks,
            "",
            &agora_inicial,
        )
        .unwrap();
    servico
        .vincular_nota(&ticket.file_path, "Notas/Reuniao.md", "", &agora_inicial)
        .unwrap();

    ticket = servico
        .obter_ticket_com_agora(&ticket.file_path, QUADRO, &agora_inicial)
        .unwrap()
        .unwrap();
    ticket.cover_color = Some("#61bd4f".to_string());
    ticket
        .custom_fields
        .insert("sprint".to_string(), json!("S12"));
    if let Some(ref mut d) = ticket.dates {
        d.start = Some("2026-11-01".to_string());
        d.completed = Some(true);
    }
    servico
        .atualizar_ticket(ticket.clone(), QUADRO, "", &agora_inicial)
        .unwrap();

    let agora_refresh = Agora::fixa(
        "2026-11-16T10:00:00.000Z",
        1_763_287_200_000,
        "16/11/2026, 07:00:00",
    );
    let atualizado = servico
        .atualizar_ticket_do_jira(&ticket.file_path, QUADRO, "Gemini", &agora_refresh)
        .await
        .unwrap();

    // Campos do Jira atualizados:
    assert_eq!(atualizado.title.as_deref(), Some("Corrigir o login [v2]"));
    assert_eq!(atualizado.description, "Nova descrição");
    assert_eq!(atualizado.members, vec!["Bruno Lima"]);
    assert_eq!(atualizado.labels, vec!["sso", "backend"]);
    assert_eq!(
        atualizado.custom_fields.get("priority"),
        Some(&json!("Urgente"))
    );
    assert_eq!(
        atualizado.jira.as_ref().and_then(|j| j.status.as_deref()),
        Some("Done")
    );
    assert_eq!(
        atualizado.jira.as_ref().and_then(|j| j.tipo.as_deref()),
        Some("Story")
    );
    assert_eq!(atualizado.activity[0].action, "atualizou do Jira");
    assert_eq!(atualizado.activity[0].author, "Gemini");

    // Tudo que é local fica preservado, inclusive a coluna "Em Andamento" (não vai para "Concluído").
    assert_eq!(atualizado.status, "Em Andamento");
    assert_eq!(atualizado.checklists[0].text, "Escrever teste");
    assert_eq!(atualizado.comments[0].content, "Falar com o cliente");
    assert_eq!(atualizado.attachments[0].name, "doc.pdf");
    assert_eq!(atualizado.links.len(), 1);
    assert_eq!(atualizado.links[0].tipo, TipoVinculo::Blocks);
    assert_eq!(atualizado.notes[0].link, "Notas/Reuniao");
    assert_eq!(atualizado.cover_color.as_deref(), Some("#61bd4f"));
    assert_eq!(atualizado.custom_fields.get("sprint"), Some(&json!("S12")));
    assert_eq!(
        atualizado.dates.as_ref().and_then(|d| d.start.as_deref()),
        Some("2026-11-01")
    );
    assert_eq!(
        atualizado.dates.as_ref().and_then(|d| d.completed),
        Some(true)
    );
    assert_eq!(
        atualizado.dates.as_ref().and_then(|d| d.due.as_deref()),
        Some("2027-01-15")
    );
    assert_eq!(
        atualizado.created_at.as_deref(),
        Some(agora_inicial.iso.as_str())
    );

    let quadro_raw = cofre.ler(QUADRO).unwrap();
    assert!(quadro_raw.contains("[[ATL-437 - Corrigir o login|Corrigir o login (v2)]]"));
    let quadro = analisar_quadro(&quadro_raw, QUADRO);
    assert!(quadro.columns[1]
        .cards
        .iter()
        .any(|c| c.key.as_deref() == Some("ATL-437")));
    assert!(quadro.columns[2].cards.is_empty());

    // Ticket comum sem vínculo Jira falha com mensagem literal.
    let erro_nao_jira = servico
        .atualizar_ticket_do_jira(&outro.file_path, QUADRO, "", &agora_refresh)
        .await
        .unwrap_err();
    assert_eq!(erro_nao_jira.to_string(), "Este ticket não veio do Jira.");
}

#[tokio::test]
async fn jira_prefixo_ambiguo_pede_instancia() {
    let dir = tempdir().unwrap();
    escrever_arquivo(dir.path(), QUADRO, QUADRO_MD);
    criar_instancias_e_prefixos(dir.path());

    let executor = ExecutorFalso::com_respostas(vec![]);
    let cofre = Arc::new(CofreNotas::abrir(dir.path().to_path_buf()));
    let servico = ServicoKanban::novo(Arc::clone(&cofre), ConfiguracaoKanban::default())
        .com_executor(Arc::clone(&executor) as Arc<dyn ExecutorTools>);

    let erro = servico
        .adicionar_ticket_do_jira(QUADRO, "Backlog", "ATL-437", None, "", &agora_fixa())
        .await
        .unwrap_err()
        .to_string();

    assert!(
        erro.contains("O prefixo ATL existe em mais de uma instância"),
        "{erro}"
    );
    assert!(erro.contains("Acme"), "{erro}");
    assert!(erro.contains("Globex"), "{erro}");
    assert!(erro.contains("Informe o parâmetro \"instance\""), "{erro}");
    assert!(executor.chamadas().is_empty());

    // Outras validações literais de resolveJiraInstance.
    let err_inst = servico
        .adicionar_ticket_do_jira(QUADRO, "Backlog", "ATL-1", Some("Nada"), "", &agora_fixa())
        .await
        .unwrap_err()
        .to_string();
    assert!(err_inst.contains("Instância \"Nada\" não encontrada. Instâncias disponíveis:"));

    let err_pref = servico
        .adicionar_ticket_do_jira(QUADRO, "Backlog", "ZZZ-1", None, "", &agora_fixa())
        .await
        .unwrap_err()
        .to_string();
    assert!(err_pref.contains("Prefixo ZZZ não encontrado. Informe o parâmetro \"instance\"."));

    let err_conflito_url = servico
        .adicionar_ticket_do_jira(
            QUADRO,
            "Backlog",
            "https://acme.atlassian.net/browse/ATL-1",
            Some("Globex"),
            "",
            &agora_fixa(),
        )
        .await
        .unwrap_err()
        .to_string();
    assert!(err_conflito_url
        .contains("A URL pertence à instância \"Acme\", mas foi pedida a instância \"Globex\"."));

    let err_host = servico
        .adicionar_ticket_do_jira(
            QUADRO,
            "Backlog",
            "https://outra.atlassian.net/browse/ATL-1",
            None,
            "",
            &agora_fixa(),
        )
        .await
        .unwrap_err()
        .to_string();
    assert!(err_host.contains("Nenhuma instância do cofre usa o endereço outra.atlassian.net."));
}

#[tokio::test]
async fn jira_sem_executor_devolve_erro_do_plugin() {
    let dir = tempdir().unwrap();
    escrever_arquivo(dir.path(), QUADRO, QUADRO_MD);
    criar_instancias_e_prefixos(dir.path());

    let cofre = Arc::new(CofreNotas::abrir(dir.path().to_path_buf()));
    let servico = ServicoKanban::novo(Arc::clone(&cofre), ConfiguracaoKanban::default());

    let erro = servico
        .adicionar_ticket_do_jira(QUADRO, "Backlog", "DEVAT-45", None, "", &agora_fixa())
        .await
        .unwrap_err();
    assert_eq!(
        erro.to_string(),
        "Ative o AI Ecosystem e o Environment Keys para consultar o Jira."
    );
}

#[tokio::test]
async fn jira_issue_inexistente_404() {
    let dir = tempdir().unwrap();
    escrever_arquivo(dir.path(), QUADRO, QUADRO_MD);
    criar_instancias_e_prefixos(dir.path());

    let executor = ExecutorFalso::com_respostas(vec![envelope_mcp_body(404, "{}")]);
    let cofre = Arc::new(CofreNotas::abrir(dir.path().to_path_buf()));
    let servico = ServicoKanban::novo(Arc::clone(&cofre), ConfiguracaoKanban::default())
        .com_executor(Arc::clone(&executor) as Arc<dyn ExecutorTools>);

    let erro = servico
        .adicionar_ticket_do_jira(QUADRO, "Backlog", "DEVAT-9", None, "", &agora_fixa())
        .await
        .unwrap_err();
    assert_eq!(
        erro.to_string(),
        "Ticket DEVAT-9 não encontrado na instância Globex."
    );

    // Nenhuma nota de ticket criada no cofre.
    let mds = cofre.listar_markdown();
    assert!(!mds.iter().any(|p| p.contains("DEVAT-9")));

    // Espelho de JiraClient para códigos de erro e envelopes variados.
    let instancias = carregar_instancias_jira(&cofre);

    for status in [401u16, 403u16] {
        let exec = ExecutorFalso::com_respostas(vec![envelope_mcp_body(status, "{}")]);
        let err = buscar_issue(Some(exec.as_ref()), &instancias, "Globex", "ATL-9")
            .await
            .unwrap_err();
        assert_eq!(err.codigo, CodigoErroJira::Auth);
        assert!(err.mensagem.contains(&format!("HTTP {status}")));
    }

    let exec_500 = ExecutorFalso::com_respostas(vec![envelope_mcp_body(500, "{}")]);
    assert_eq!(
        buscar_issue(Some(exec_500.as_ref()), &instancias, "Globex", "ATL-9")
            .await
            .unwrap_err()
            .codigo,
        CodigoErroJira::Http
    );

    let env_truncado = json!({
        "content": [{"type": "text", "text": json!({"status": 200, "ok": true, "truncated": true, "body": "{}"}).to_string()}]
    });
    let exec_trunc = ExecutorFalso::com_respostas(vec![env_truncado]);
    assert_eq!(
        buscar_issue(Some(exec_trunc.as_ref()), &instancias, "Globex", "ATL-1")
            .await
            .unwrap_err()
            .codigo,
        CodigoErroJira::BadResponse
    );

    // structuredContent com campo `json` (formato em memória do Environment Keys)
    let env_inproc = json!({
        "status": 200,
        "statusText": "OK",
        "ok": true,
        "headers": {},
        "truncated": false,
        "json": issue_exemplo_json(),
    });
    let exec_inproc = ExecutorFalso::com_respostas(vec![json!({
        "content": [{"type": "text", "text": env_inproc.to_string()}],
        "structuredContent": env_inproc,
        "isError": false,
    })]);
    let ok_inproc = buscar_issue(Some(exec_inproc.as_ref()), &instancias, "Globex", "ATL-437")
        .await
        .unwrap();
    assert_eq!(ok_inproc.summary, "Corrigir o login");

    // isError sem envelope JSON
    let exec_erro_is = ExecutorFalso::com_respostas(vec![json!({
        "isError": true,
        "content": [{"type": "text", "text": "Instância não encontrada"}],
    })]);
    let err_unavail = buscar_issue(Some(exec_erro_is.as_ref()), &instancias, "X", "ATL-1")
        .await
        .unwrap_err();
    assert_eq!(err_unavail.codigo, CodigoErroJira::Unavailable);
    assert!(err_unavail.mensagem.contains("Instância não encontrada"));
}

#[test]
fn espelho_jira_instances_e_prefixos() {
    let mut fm = Map::new();
    fm.insert(
        "url".to_string(),
        Value::String("https://globex.atlassian.net/".to_string()),
    );
    let inst = instancia_da_nota(
        "Jira Access - Globex",
        &fm,
        &[
            "access".to_string(),
            "jira/instance".to_string(),
            "atlassian/instance".to_string(),
        ],
    )
    .unwrap();
    assert_eq!(
        inst,
        InstanciaJira {
            name: "Globex".to_string(),
            url: "https://globex.atlassian.net".to_string(),
        }
    );

    assert!(instancia_da_nota(
        "Jira Access - Template",
        &fm,
        &["jira/instance".to_string(), "template".to_string()]
    )
    .is_none());

    let dir = tempdir().unwrap();
    criar_instancias_e_prefixos(dir.path());
    let cofre = CofreNotas::abrir(dir.path().to_path_buf());
    let instancias = carregar_instancias_jira(&cofre);
    assert_eq!(
        instancias
            .iter()
            .map(|i| i.name.as_str())
            .collect::<Vec<_>>(),
        vec!["Acme", "Globex", "Initech"]
    );

    let mapa = analisar_nota_de_prefixos(
        "## Prefixos que existem em mais de uma instância\n| `ATL` | Globex, Acme |\n## Globex (2 projetos)\n| `DEVAT` | x | software |\n",
    );
    assert_eq!(mapa.get("DEVAT").unwrap(), &vec!["Globex".to_string()]);
    assert_eq!(
        mapa.get("ATL").unwrap(),
        &vec!["Globex".to_string(), "Acme".to_string()]
    );

    let refs = analisar_referencias_jira(
        "https://globex.atlassian.net/browse/ATL-437, devat-45 https://globex.atlassian.net/jira/software/c/projects/ATL/boards/12?selectedIssue=ATL-99 oi https://globex.atlassian.net/jira/dashboards",
    );
    assert_eq!(refs[0].key.as_deref(), Some("ATL-437"));
    assert_eq!(refs[0].host.as_deref(), Some("globex.atlassian.net"));
    assert_eq!(refs[1].key.as_deref(), Some("DEVAT-45"));
    assert_eq!(refs[2].key.as_deref(), Some("ATL-99"));
    assert_eq!(refs[3].error, Some(ErroReferenciaJira::InvalidToken));
    assert_eq!(refs[4].error, Some(ErroReferenciaJira::UrlWithoutKey));

    assert!(matches!(
        resolver_referencia_jira(&refs[1], &instancias, &mapa),
        ResolucaoReferenciaJira::Resolved {
            source: OrigemResolucaoJira::Prefix,
            ..
        }
    ));
    let mut r_amb = analisar_referencias_jira("ATL-437");
    assert!(matches!(
        resolver_referencia_jira(&r_amb.pop().unwrap(), &instancias, &mapa),
        ResolucaoReferenciaJira::Choose {
            reason: MotivoEscolhaJira::Ambiguous,
            ..
        }
    ));
    let mut r_host = analisar_referencias_jira("https://outra.atlassian.net/browse/ATL-1");
    assert!(matches!(
        resolver_referencia_jira(&r_host.pop().unwrap(), &instancias, &mapa),
        ResolucaoReferenciaJira::Error {
            error: ErroResolucaoJira::UnknownHost,
            ..
        }
    ));
    assert_eq!(
        url_navegador("https://globex.atlassian.net/", "ATL-437"),
        "https://globex.atlassian.net/browse/ATL-437"
    );
}

#[test]
fn espelho_adf_para_markdown() {
    let doc = |content: Vec<Value>| -> Value {
        json!({ "type": "doc", "version": 1, "content": content })
    };
    let p = |content: Vec<Value>| -> Value { json!({ "type": "paragraph", "content": content }) };
    let t = |txt: &str, marks: Vec<Value>| -> Value {
        if marks.is_empty() {
            json!({ "type": "text", "text": txt })
        } else {
            json!({ "type": "text", "text": txt, "marks": marks })
        }
    };

    assert_eq!(adf_para_markdown_padrao(&Value::Null), "");
    assert_eq!(adf_para_markdown_padrao(&json!(42)), "");
    assert_eq!(
        adf_para_markdown_padrao(&json!("  texto simples  ")),
        "texto simples"
    );
    assert_eq!(
        adf_para_markdown_padrao(&json!(doc(vec![p(vec![t("oi", vec![])])]).to_string())),
        "oi"
    );
    assert_eq!(
        adf_para_markdown_padrao(&doc(vec![
            p(vec![t("um", vec![])]),
            json!({ "type": "rule" }),
            p(vec![t("dois", vec![])]),
        ])),
        "um\n\n---\n\ndois"
    );

    // Headings (inclusive remoção de strong redundante)
    assert_eq!(
        adf_para_markdown_padrao(&doc(vec![json!({
            "type": "heading",
            "attrs": { "level": 3 },
            "content": [t("Descrição Geral", vec![json!({ "type": "strong" })])]
        })])),
        "### Descrição Geral"
    );

    // Marks e escapes
    assert_eq!(
        adf_para_markdown_padrao(&doc(vec![p(vec![
            t("a ", vec![]),
            t(" negrito ", vec![json!({ "type": "strong" })]),
            t(" b", vec![])
        ])])),
        "a  **negrito**  b"
    );
    assert_eq!(
        adf_para_markdown_padrao(&doc(vec![p(vec![t(
            "site",
            vec![json!({ "type": "link", "attrs": { "href": "https://example.com/a b" } })]
        )])])),
        "[site](https://example.com/a%20b)"
    );
    assert_eq!(
        adf_para_markdown_padrao(&doc(vec![p(vec![t(
            "a*b_c",
            vec![json!({ "type": "code" })]
        )])])),
        "`a*b_c`"
    );
    assert_eq!(
        adf_para_markdown_padrao(&doc(vec![p(vec![t(
            "2 * 3 e snake_case e _enfase_",
            vec![]
        )])])),
        "2 \\* 3 e snake_case e \\_enfase\\_"
    );
    assert_eq!(
        adf_para_markdown_padrao(&doc(vec![p(vec![t("# nao e titulo", vec![])])])),
        "\\# nao e titulo"
    );
    assert_eq!(
        adf_para_markdown_padrao(&doc(vec![p(vec![t("1. nao e lista", vec![])])])),
        "1\\. nao e lista"
    );

    // Listas e tarefas
    assert_eq!(
        adf_para_markdown_padrao(&doc(vec![json!({
            "type": "bulletList",
            "content": [
                { "type": "listItem", "content": [
                    p(vec![t("pai", vec![])]),
                    { "type": "orderedList", "attrs": { "order": 3 }, "content": [
                        { "type": "listItem", "content": [p(vec![t("filho", vec![])])] }
                    ]}
                ]},
                { "type": "listItem", "content": [p(vec![t("irmao", vec![])])] }
            ]
        })])),
        "- pai\n  3. filho\n- irmao"
    );
    assert_eq!(
        adf_para_markdown_padrao(&doc(vec![json!({
            "type": "taskList",
            "content": [
                { "type": "taskItem", "attrs": { "state": "DONE" }, "content": [t("feito", vec![])] },
                { "type": "taskItem", "attrs": { "state": "TODO" }, "content": [t("a fazer", vec![])] }
            ]
        })])),
        "- [x] feito\n- [ ] a fazer"
    );

    // Bloco de código com fence maior, painel, tabela, expand, mídia e inline nodes
    assert_eq!(
        adf_para_markdown_padrao(&doc(vec![json!({
            "type": "codeBlock",
            "content": [t("```\ninner\n```", vec![])]
        })])),
        "````\n```\ninner\n```\n````"
    );
    let mut panel_titles = BTreeMap::new();
    panel_titles.insert("info".to_string(), "Information".to_string());
    assert_eq!(
        adf_para_markdown(
            &doc(vec![json!({
                "type": "panel",
                "attrs": { "panelType": "info" },
                "content": [p(vec![t("x", vec![])])]
            })]),
            &OpcoesAdf {
                media_placeholder: Some("[file]".to_string()),
                panel_titles,
            }
        ),
        "> **Information**\n>\n> x"
    );
    assert_eq!(
        adf_para_markdown_padrao(&doc(vec![json!({
            "type": "table",
            "content": [
                { "type": "tableRow", "content": [
                    { "type": "tableHeader", "content": [p(vec![t("Nome", vec![])])] },
                    { "type": "tableHeader", "content": [p(vec![t("Valor", vec![])])] }
                ]},
                { "type": "tableRow", "content": [
                    { "type": "tableCell", "content": [p(vec![t("a|b", vec![])])] },
                    { "type": "tableCell", "content": [p(vec![t("1", vec![])]), p(vec![t("2", vec![])])] }
                ]},
                { "type": "tableRow", "content": [
                    { "type": "tableCell", "content": [p(vec![t("so um", vec![])])] }
                ]}
            ]
        })])),
        "| Nome | Valor |\n| --- | --- |\n| a\\|b | 1<br>2 |\n| so um |  |"
    );
    assert_eq!(
        adf_para_markdown_padrao(&doc(vec![p(vec![
            json!({ "type": "mention", "attrs": { "id": "1", "text": "@Ana Souza" } }),
            t(" ", vec![]),
            json!({ "type": "emoji", "attrs": { "shortName": ":smile:" } }),
            t(" ", vec![]),
            json!({ "type": "status", "attrs": { "text": "EM ANDAMENTO" } }),
            t(" ", vec![]),
            json!({ "type": "mediaInline", "attrs": {} }),
            t(" ", vec![]),
            json!({ "type": "inlineCard", "attrs": { "url": "https://a.b/c" } }),
        ])])),
        "@Ana Souza :smile: `EM ANDAMENTO` [anexo no Jira] <https://a.b/c>"
    );
}
