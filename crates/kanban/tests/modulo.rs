//! Testes de integração do módulo nativo `ai-kanban` (`ModuloKanban`, `FabricaKanban`, `AlcaKanban`).

use std::collections::BTreeSet;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::Arc;
use std::time::Duration;

use ai_ecosystem_core::compartilhado::ServicosCompartilhados;
use ai_ecosystem_core::contrato::texto_do_resultado;
use ai_ecosystem_core::nativos::{
    ContextoChamadaNativa, ContextoModulo, FabricaModulo, ModuloNativo,
};
use ai_ecosystem_core::rotas::Destino;
use ai_ecosystem_kanban::ferramentas::{autor_da_ia, catalogo, harness_da_ia};
use ai_ecosystem_kanban::tipos::HarnessSkill;
use ai_ecosystem_kanban::{AlcaKanban, FabricaKanban, ModuloKanban, MODULO};
use serde::Deserialize;
use serde_json::{json, Value};
use tempfile::TempDir;

struct AmbienteKanban {
    _dir: TempDir,
    cofre: PathBuf,
    pasta_dados: PathBuf,
    servicos: Arc<ServicosCompartilhados>,
}

impl AmbienteKanban {
    fn novo() -> Self {
        let dir = TempDir::new().expect("tempdir");
        let base = dir.path();
        let cofre = base.join("cofre");
        let pasta_dados = base.join("dados");
        fs::create_dir_all(&cofre).expect("criar cofre");
        fs::create_dir_all(&pasta_dados).expect("criar dados");

        Self {
            _dir: dir,
            cofre,
            pasta_dados,
            servicos: ServicosCompartilhados::novo(),
        }
    }

    fn escrever(&self, relativo: &str, conteudo: &str) {
        let destino = self
            .cofre
            .join(relativo.replace('/', std::path::MAIN_SEPARATOR_STR));
        if let Some(pai) = destino.parent() {
            fs::create_dir_all(pai).expect("criar pasta pai");
        }
        fs::write(destino, conteudo).expect("escrever nota");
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

    fn abrir(&self) -> (Arc<AlcaKanban>, FabricaKanban, Arc<ModuloKanban>) {
        let alca = AlcaKanban::nova();
        let fabrica = FabricaKanban {
            alca: Arc::clone(&alca),
        };
        let _trait_obj = fabrica.abrir(&self.contexto()).expect("abrir ModuloKanban");
        let modulo = alca.obter().expect("alça deve guardar o módulo aberto");
        (alca, fabrica, modulo)
    }

    fn preparar_quadro_padrao(&self) {
        self.escrever(
            "Projetos/Quadro.md",
            "---\nkanban-plugin: board\nkanban-key: QDR\nkanban-counter: 2\n---\n\n## Backlog\n\n- [ ] [[QDR-1 Primeiro ticket|Primeiro ticket]]\n\n## Em Andamento\n\n- [ ] [[QDR-2 Segundo ticket|Segundo ticket]]\n\n## Feito\n",
        );
        self.escrever(
            "Projetos/Quadro - Cards/QDR-1 Primeiro ticket.md",
            "---\nkey: QDR-1\ntitle: \"Primeiro ticket\"\nstatus: \"Backlog\"\n---\n\n## Descrição\n\nPrimeira demanda.\n",
        );
        self.escrever(
            "Projetos/Quadro - Cards/QDR-2 Segundo ticket.md",
            "---\nkey: QDR-2\ntitle: \"Segundo ticket\"\nstatus: \"Em Andamento\"\n---\n\n## Descrição\n\nSegunda demanda.\n",
        );
    }
}

fn eh_erro(resultado: &Value) -> bool {
    resultado
        .get("isError")
        .and_then(Value::as_bool)
        .unwrap_or(false)
}

fn parse_texto_json(resultado: &Value) -> Value {
    assert!(
        !eh_erro(resultado),
        "resultado não deveria ser erro: {resultado}"
    );
    let texto = texto_do_resultado(resultado);
    serde_json::from_str(&texto).expect("resposta da tool deve ser JSON válido")
}

#[test]
fn modulo_expoe_as_19_tools() {
    let env = AmbienteKanban::novo();
    let (_alca, _fabrica, modulo) = env.abrir();

    assert_eq!(modulo.modulo(), MODULO);
    let tools = modulo.tools();
    assert_eq!(tools.len(), 19);

    let ids: BTreeSet<&str> = tools.iter().map(|t| t.id.as_str()).collect();
    let esperados: BTreeSet<&str> = [
        "kanban_add_comment",
        "kanban_add_jira_ticket",
        "kanban_archive_ticket",
        "kanban_attach_file",
        "kanban_convert_card",
        "kanban_create_ticket",
        "kanban_get_board",
        "kanban_get_column",
        "kanban_get_ticket",
        "kanban_link_kanban",
        "kanban_link_log",
        "kanban_link_note",
        "kanban_link_tickets",
        "kanban_list_boards",
        "kanban_manage_checklist",
        "kanban_refresh_jira_ticket",
        "kanban_set_done_column",
        "kanban_set_ticket_skills",
        "kanban_update_ticket",
    ]
    .into_iter()
    .collect();

    assert_eq!(ids, esperados);
    assert!(tools
        .iter()
        .all(|t| t.modulo == "ai-kanban" && t.schema.is_some()));
}

#[test]
fn modulo_assume_tools_e_nao_oculta_plugin() {
    let env = AmbienteKanban::novo();
    let (alca, fabrica, modulo) = env.abrir();

    assert!(modulo.tools_assumidas());
    assert!(!modulo.oculta_tools_do_plugin());
    assert_eq!(fabrica.modulo(), "ai-kanban");
    assert!(alca.estado().is_some());

    fabrica.fechar();
    assert!(alca.obter().is_none());
    assert!(alca.estado().is_none());
}

#[tokio::test]
async fn tool_list_boards_responde_json() {
    let env = AmbienteKanban::novo();
    env.preparar_quadro_padrao();
    let (_alca, _fabrica, modulo) = env.abrir();

    let res = modulo.chamar("kanban_list_boards", json!({})).await;
    let payload = parse_texto_json(&res);

    assert_eq!(payload["total"], 1);
    let boards = payload["boards"].as_array().expect("boards array");
    assert_eq!(boards.len(), 1);
    assert_eq!(boards[0]["filePath"], "Projetos/Quadro.md");
    assert_eq!(boards[0]["title"], "Quadro");
    assert_eq!(boards[0]["cardsCount"], 2);
}

#[tokio::test]
async fn tool_get_ticket_inclui_instrucoes() {
    let env = AmbienteKanban::novo();
    env.escrever(
        "Projetos/Quadro.md",
        "---\nkanban-plugin: board\nkanban-key: QDR\n---\n\n## Backlog\n\n- [ ] [[QDR-1 Com contexto|Com contexto]]\n",
    );
    env.escrever(
        "Knowledge/Logs/Conversa Teste.md",
        "---\ntags:\n  - log\n  - claude\n---\n\n# Log\n",
    );
    env.escrever(
        ".agents/skills/skill-projeto/SKILL.md",
        "---\nname: skill-projeto\ndescription: Skill de teste.\n---\n\nCorpo.\n",
    );
    env.escrever(
        "Projetos/Quadro - Cards/QDR-1 Com contexto.md",
        "---\nkey: QDR-1\ntitle: \"Com contexto\"\nstatus: \"Backlog\"\nskills:\n  - \"antigravity: skill-projeto\"\n---\n\n## Logs vinculados\n\n- [[Knowledge/Logs/Conversa Teste]]\n",
    );

    let (_alca, _fabrica, modulo) = env.abrir();
    let res = modulo
        .chamar(
            "kanban_get_ticket",
            json!({
                "ticket_path": "Projetos/Quadro - Cards/QDR-1 Com contexto.md",
                "board_path": "Projetos/Quadro.md"
            }),
        )
        .await;
    let payload = parse_texto_json(&res);

    assert_eq!(payload["arquivado"], false);
    assert!(payload["instrucao_logs"]
        .as_str()
        .is_some_and(|s| s.contains("OBRIGATÓRIO") && s.contains("Conversa Teste.md")));
    assert!(payload["instrucao_skills"]
        .as_str()
        .is_some_and(|s| s.contains("OBRIGATÓRIO") && s.contains("skill-projeto")));
    assert_eq!(payload["skills"][0]["harness"], "antigravity");
    assert_eq!(payload["skills"][0]["name"], "skill-projeto");
    assert_eq!(payload["skills"][0]["found"], true);
}

#[tokio::test]
async fn tool_get_ticket_aceita_so_a_chave_do_ticket() {
    let env = AmbienteKanban::novo();
    env.preparar_quadro_padrao();
    let (_alca, _fabrica, modulo) = env.abrir();

    for ticket_path in ["QDR-2", "qdr-2"] {
        let res = modulo
            .chamar("kanban_get_ticket", json!({ "ticket_path": ticket_path }))
            .await;
        let payload = parse_texto_json(&res);
        assert_eq!(payload["key"], "QDR-2", "ticket_path = {ticket_path}");
    }

    let res = modulo
        .chamar(
            "kanban_get_ticket",
            json!({ "ticket_path": "QDR-2", "board_path": "Projetos/Quadro.md" }),
        )
        .await;
    assert_eq!(parse_texto_json(&res)["key"], "QDR-2");

    let res = modulo
        .chamar("kanban_get_ticket", json!({ "ticket_path": "QDR-99" }))
        .await;
    assert!(eh_erro(&res));
}

#[tokio::test]
async fn tool_get_column_por_link_e_erro_lista_colunas() {
    let env = AmbienteKanban::novo();
    env.preparar_quadro_padrao();
    let (_alca, _fabrica, modulo) = env.abrir();

    let res_ok = modulo
        .chamar(
            "kanban_get_column",
            json!({
                "link": "obsidian://open?vault=Cofre&file=Projetos%2FQuadro%23Em%20Andamento"
            }),
        )
        .await;
    let col = parse_texto_json(&res_ok);
    assert_eq!(col["board"], "Quadro");
    assert_eq!(col["filePath"], "Projetos/Quadro.md");
    assert_eq!(col["name"], "Em Andamento");
    assert_eq!(col["cardsCount"], 1);
    assert_eq!(col["cards"][0]["title"], "Segundo ticket");

    let res_err = modulo
        .chamar(
            "kanban_get_column",
            json!({
                "board_path": "Projetos/Quadro.md",
                "column": "Inexistente"
            }),
        )
        .await;
    assert!(eh_erro(&res_err));
    let txt_err = texto_do_resultado(&res_err);
    assert!(txt_err.starts_with("Error: "));
    assert!(txt_err.contains("Colunas disponíveis: \"Backlog\", \"Em Andamento\", \"Feito\"."));
}

#[tokio::test]
async fn tool_create_ticket_e_update_ticket() {
    let env = AmbienteKanban::novo();
    env.preparar_quadro_padrao();
    let (_alca, _fabrica, modulo) = env.abrir();

    let ctx_claude = ContextoChamadaNativa {
        agente: "claude-code".to_string(),
        sessao: "s1".to_string(),
        projeto: None,
    };

    let criado_res = modulo
        .chamar_com_contexto(
            &ctx_claude,
            "kanban_create_ticket",
            json!({
                "board_path": "Projetos/Quadro.md",
                "column": "Backlog",
                "title": "Nova tarefa",
                "description": "Detalhes da tarefa.",
                "labels": ["backend"],
                "due": "2026-12-01",
                "detalhe": true
            }),
        )
        .await;
    let criado = parse_texto_json(&criado_res);
    assert_eq!(criado["sucesso"], true);
    assert_eq!(criado["boardPath"], "Projetos/Quadro.md");
    let ticket_path = criado["ticket"]["filePath"]
        .as_str()
        .expect("filePath criado")
        .to_string();
    assert_eq!(criado["ticket"]["key"], "QDR-3");
    assert_eq!(criado["ticket"]["activity"][0]["author"], "Claude");

    let atual_res = modulo
        .chamar_com_contexto(
            &ctx_claude,
            "kanban_update_ticket",
            json!({
                "ticket_path": ticket_path,
                "board_path": "Projetos/Quadro.md",
                "status": "Feito",
                "completed": true,
                "detalhe": true
            }),
        )
        .await;
    let atualizado = parse_texto_json(&atual_res);
    assert_eq!(atualizado["sucesso"], true);
    assert_eq!(atualizado["ticket"]["status"], "Feito");
    assert_eq!(atualizado["ticket"]["dates"]["completed"], true);
    assert_eq!(atualizado["ticket"]["activity"][0]["author"], "Claude");

    let quadro_res = modulo
        .chamar(
            "kanban_get_board",
            json!({ "board_path": "Projetos/Quadro.md" }),
        )
        .await;
    let quadro = parse_texto_json(&quadro_res);
    let feito = quadro["columns"]
        .as_array()
        .unwrap()
        .iter()
        .find(|c| c["name"] == "Feito")
        .unwrap();
    assert_eq!(feito["cardsCount"], 1);
    assert_eq!(feito["cards"][0]["title"], "Nova tarefa");
}

#[tokio::test]
async fn escritas_devolvem_retorno_enxuto_minificado_e_detalhe_opcional() {
    let env = AmbienteKanban::novo();
    env.preparar_quadro_padrao();
    let (_alca, _fabrica, modulo) = env.abrir();
    let t1 = "Projetos/Quadro - Cards/QDR-1 Primeiro ticket.md";

    let crua = texto_do_resultado(
        &modulo
            .chamar(
                "kanban_add_comment",
                json!({ "ticket_path": t1, "content": "Olá" }),
            )
            .await,
    );
    assert!(!crua.contains('\n'), "JSON deve vir minificado: {crua}");
    let enxuto: serde_json::Value = serde_json::from_str(&crua).unwrap();
    assert_eq!(enxuto["sucesso"], true);
    assert_eq!(enxuto["key"], "QDR-1");
    assert_eq!(enxuto["filePath"], t1);
    assert!(enxuto["title"].is_string());
    assert!(enxuto["status"].is_string());
    assert!(enxuto["comment_added"]["id"].is_string());
    assert!(enxuto.get("ticket").is_none());

    let chk = parse_texto_json(
        &modulo
            .chamar(
                "kanban_manage_checklist",
                json!({ "ticket_path": t1, "action": "add", "item": "Passo" }),
            )
            .await,
    );
    assert_eq!(chk["checklist_item"]["text"], "Passo");
    assert_eq!(chk["checklist_total"], 1);
    assert_eq!(chk["checklist_done"], 0);
    assert!(chk.get("ticket").is_none());

    let upd = parse_texto_json(
        &modulo
            .chamar(
                "kanban_update_ticket",
                json!({ "ticket_path": t1, "status": "Feito", "detalhe": true }),
            )
            .await,
    );
    assert_eq!(upd["status"], "Feito");
    assert_eq!(upd["ticket"]["status"], "Feito");
    assert_eq!(upd["ticket"]["comments"][0]["content"], "Olá");
    assert_eq!(upd["ticket"]["checklists"][0]["text"], "Passo");
}

#[tokio::test]
async fn tool_erro_vira_error_prefixado() {
    let env = AmbienteKanban::novo();
    let (_alca, _fabrica, modulo) = env.abrir();

    let res = modulo
        .chamar(
            "kanban_get_ticket",
            json!({ "ticket_path": "nao/existe.md" }),
        )
        .await;

    assert!(eh_erro(&res));
    let txt = texto_do_resultado(&res);
    assert!(
        txt.starts_with("Error: "),
        "esperado prefixo 'Error: ', obtido: {txt}"
    );
    assert!(txt.contains("nao/existe.md"));
}

#[tokio::test]
async fn autor_da_ia_claude_gemini_ou_ia() {
    assert_eq!(autor_da_ia("Claude Code", None), "Claude");
    assert_eq!(autor_da_ia("claude-code", None), "Claude");
    assert_eq!(autor_da_ia("Antigravity", None), "Gemini");
    assert_eq!(autor_da_ia("antigravity", None), "Gemini");
    assert_eq!(autor_da_ia("Cursor", None), "Cursor");
    assert_eq!(autor_da_ia("", None), "IA");
    assert_eq!(autor_da_ia("Claude Code", Some("Revisor")), "Revisor");

    let env = AmbienteKanban::novo();
    env.preparar_quadro_padrao();
    let (_alca, _fabrica, modulo) = env.abrir();
    let ticket = "Projetos/Quadro - Cards/QDR-1 Primeiro ticket.md";

    for (agente, esperado) in [
        ("Claude Code", "Claude"),
        ("Antigravity", "Gemini"),
        ("Cursor", "Cursor"),
        ("", "IA"),
    ] {
        let ctx = ContextoChamadaNativa {
            agente: agente.to_string(),
            sessao: "s".to_string(),
            projeto: None,
        };
        let res = modulo
            .chamar_com_contexto(
                &ctx,
                "kanban_add_comment",
                json!({
                    "ticket_path": ticket,
                    "content": format!("Comentário de {esperado}"),
                    "detalhe": true
                }),
            )
            .await;
        let payload = parse_texto_json(&res);
        let comments = payload["ticket"]["comments"].as_array().unwrap();
        assert_eq!(comments.last().unwrap()["author"], esperado);
        assert_eq!(payload["ticket"]["activity"][0]["author"], esperado);
    }
}

#[test]
fn sombra_nao_compara_get_ticket() {
    let env = AmbienteKanban::novo();
    let (_alca, _fabrica, modulo) = env.abrir();

    assert!(!modulo.comparar_na_sombra("kanban_get_ticket"));
    assert!(modulo.comparar_na_sombra("kanban_list_boards"));
    assert!(modulo.comparar_na_sombra("kanban_get_board"));
    assert!(modulo.comparar_na_sombra("kanban_get_column"));
}

#[test]
fn modulo_estado_conta_quadros() {
    let env = AmbienteKanban::novo();
    env.preparar_quadro_padrao();
    env.escrever(
        "Outro/Segundo.md",
        "---\nkanban-plugin: board\n---\n\n## A fazer\n",
    );
    let (_alca, _fabrica, modulo) = env.abrir();

    let inicial = modulo.estado();
    assert_eq!(inicial["rota"], "servico");
    assert_eq!(inicial["quadros"], 2);
    assert_eq!(inicial["tools"], 19);
    assert!(inicial["ultimo_erro"].is_null());

    modulo.rota_mudou(Destino::Servico);
    let depois = modulo.estado();
    assert_eq!(depois["rota"], "servico");
    assert_eq!(depois["quadros"], 2);
}

#[derive(Deserialize)]
struct ToolBanco {
    id: String,
    efeito: String,
}

#[test]
#[ignore = "precisa do banco tools.db real do cofre"]
fn ids_batem_com_tools_db_real() {
    let cofre_real = PathBuf::from(
        std::env::var("AIE_COFRE_REAL").expect("defina a variável de ambiente AIE_COFRE_REAL"),
    );
    let banco = cofre_real
        .join(".obsidian")
        .join("plugins")
        .join("ai-kanban")
        .join("tools.db");
    assert!(banco.exists(), "banco {} deve existir", banco.display());

    let manifest_dir = Path::new(env!("CARGO_MANIFEST_DIR"));
    let raiz_workspace = manifest_dir
        .parent()
        .and_then(|p| p.parent())
        .expect("raiz do workspace");
    let script = raiz_workspace
        .join("tests")
        .join("oraculo-m7")
        .join("exportar-tools.py");
    assert!(script.exists(), "script {} deve existir", script.display());

    let dir_tmp = TempDir::new().expect("tempdir");
    let saida_json = dir_tmp.path().join("tools_banco.json");

    let output = Command::new("python")
        .arg(&script)
        .arg("ai-kanban")
        .arg(&banco)
        .arg(&saida_json)
        .output()
        .expect("executar exportar-tools.py");

    assert!(
        output.status.success(),
        "exportar-tools.py falhou ({}): stdout={} stderr={}",
        output.status,
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );

    let conteudo = fs::read_to_string(&saida_json).expect("ler JSON exportado");
    let do_banco: Vec<ToolBanco> = serde_json::from_str(&conteudo).expect("parsear JSON do banco");
    let do_modulo = catalogo();

    let ids_banco: Vec<&str> = do_banco.iter().map(|t| t.id.as_str()).collect();
    let ids_modulo: Vec<&str> = do_modulo.iter().map(|t| t.id.as_str()).collect();
    assert_eq!(ids_banco.len(), 19);
    assert_eq!(ids_modulo, ids_banco);

    let efeitos_banco: Vec<(&str, &str)> = do_banco
        .iter()
        .map(|t| (t.id.as_str(), t.efeito.as_str()))
        .collect();
    let efeitos_modulo: Vec<(&str, &str)> = do_modulo
        .iter()
        .map(|t| (t.id.as_str(), t.efeito.as_str()))
        .collect();
    assert_eq!(efeitos_modulo, efeitos_banco);
}

#[tokio::test]
async fn demais_tools_despacham_via_modulo() {
    let env = AmbienteKanban::novo();
    env.preparar_quadro_padrao();
    env.escrever(
        "Projetos/Quadro.md",
        "---\nkanban-plugin: board\nkanban-key: QDR\nkanban-counter: 2\n---\n\n## Backlog\n\n- [ ] [[QDR-1 Primeiro ticket|Primeiro ticket]]\n- [ ] Card legado solto\n\n## Em Andamento\n\n- [ ] [[QDR-2 Segundo ticket|Segundo ticket]]\n\n## Feito\n",
    );
    env.escrever("Notas/Resumo.md", "# Resumo\n");
    env.escrever(
        "Knowledge/Logs/LogX.md",
        "---\ntags:\n  - log\n---\n\n# Log X\n",
    );
    env.escrever(
        ".agents/skills/revisar/SKILL.md",
        "---\nname: revisar\ndescription: Skill.\n---\n",
    );
    env.escrever("Anexos/doc.txt", "conteudo");

    let (_alca, _fabrica, modulo) = env.abrir();
    let ctx = ContextoChamadaNativa {
        agente: "antigravity".to_string(),
        sessao: "s2".to_string(),
        projeto: None,
    };
    let t1 = "Projetos/Quadro - Cards/QDR-1 Primeiro ticket.md";

    let chk = parse_texto_json(
        &modulo
            .chamar_com_contexto(
                &ctx,
                "kanban_manage_checklist",
                json!({ "ticket_path": t1, "action": "add", "item": "Verificar", "detalhe": true }),
            )
            .await,
    );
    assert_eq!(chk["ticket"]["checklists"][0]["text"], "Verificar");

    let lt = parse_texto_json(
        &modulo
            .chamar_com_contexto(
                &ctx,
                "kanban_link_tickets",
                json!({ "source_path": t1, "target": "QDR-2", "type": "blocks" }),
            )
            .await,
    );
    assert_eq!(lt["vinculos"][0]["type"], "blocks");

    let ln = parse_texto_json(
        &modulo
            .chamar_com_contexto(
                &ctx,
                "kanban_link_note",
                json!({ "ticket_path": t1, "note": "Notas/Resumo" }),
            )
            .await,
    );
    assert_eq!(ln["notas"][0]["link"], "Notas/Resumo");

    let lk = parse_texto_json(
        &modulo
            .chamar_com_contexto(
                &ctx,
                "kanban_link_kanban",
                json!({ "ticket_path": t1, "kanban": "Projetos/Quadro" }),
            )
            .await,
    );
    assert_eq!(lk["kanbans"][0]["link"], "Projetos/Quadro");

    let ll = parse_texto_json(
        &modulo
            .chamar_com_contexto(
                &ctx,
                "kanban_link_log",
                json!({ "ticket_path": t1, "log": "Knowledge/Logs/LogX" }),
            )
            .await,
    );
    assert_eq!(ll["logs"][0]["link"], "Knowledge/Logs/LogX");

    let anexo = parse_texto_json(
        &modulo
            .chamar_com_contexto(
                &ctx,
                "kanban_attach_file",
                json!({
                    "ticket_path": t1,
                    "board_path": "Projetos/Quadro.md",
                    "source_path": "Anexos/doc.txt"
                }),
            )
            .await,
    );
    assert_eq!(anexo["anexos"][0]["name"], "doc.txt");

    assert_eq!(
        harness_da_ia("claude-code", None).unwrap(),
        HarnessSkill::Claude
    );
    assert!(harness_da_ia("outro", None).is_err());

    let sk = parse_texto_json(
        &modulo
            .chamar_com_contexto(
                &ctx,
                "kanban_set_ticket_skills",
                json!({ "ticket_path": t1, "activate": ["revisar"], "detalhe": true }),
            )
            .await,
    );
    assert_eq!(sk["harness"], "antigravity");
    assert_eq!(sk["ticket"]["skills"][0]["name"], "revisar");

    let done = parse_texto_json(
        &modulo
            .chamar_com_contexto(
                &ctx,
                "kanban_set_done_column",
                json!({ "board_path": "Projetos/Quadro.md", "column": "Feito", "done": true }),
            )
            .await,
    );
    assert_eq!(done["colunasDeConclusao"], json!(["Feito"]));

    let arq = parse_texto_json(
        &modulo
            .chamar_com_contexto(
                &ctx,
                "kanban_archive_ticket",
                json!({ "board_path": "Projetos/Quadro.md", "ticket_path": t1 }),
            )
            .await,
    );
    assert_eq!(arq["arquivado"], true);
    assert_eq!(arq["key"], "QDR-1");
    assert_eq!(arq["arquivado"], true);
    assert!(arq.get("ticket").is_none());

    let rest = parse_texto_json(
        &modulo
            .chamar_com_contexto(
                &ctx,
                "kanban_archive_ticket",
                json!({ "board_path": "Projetos/Quadro.md", "ticket_path": t1, "restore": true }),
            )
            .await,
    );
    assert_eq!(rest["restaurado"], true);
    assert!(rest.get("ticket").is_none());

    let conv = parse_texto_json(
        &modulo
            .chamar_com_contexto(
                &ctx,
                "kanban_convert_card",
                json!({
                    "board_path": "Projetos/Quadro.md",
                    "column": "Backlog",
                    "card_title": "Card legado solto"
                }),
            )
            .await,
    );
    assert_eq!(conv["key"], "QDR-3");
    assert!(conv["filePath"].as_str().unwrap().contains("QDR-3"));
    assert!(conv.get("ticket").is_none());

    let jira_add = modulo
        .chamar(
            "kanban_add_jira_ticket",
            json!({
                "board_path": "Projetos/Quadro.md",
                "column": "Backlog",
                "ref": "ATL-1"
            }),
        )
        .await;
    assert!(eh_erro(&jira_add));
    assert_eq!(
        texto_do_resultado(&jira_add),
        "Error: A integração com o Jira não está disponível."
    );

    let jira_ref = modulo
        .chamar("kanban_refresh_jira_ticket", json!({ "ticket_path": t1 }))
        .await;
    assert!(eh_erro(&jira_ref));
    assert_eq!(
        texto_do_resultado(&jira_ref),
        "Error: A integração com o Jira não está disponível."
    );
}

#[tokio::test]
async fn ordem_dos_cards_na_coluna_persistida_e_exposta_para_ia() {
    let env = AmbienteKanban::novo();
    env.escrever(
        "Projetos/Quadro.md",
        "---\nkanban-plugin: board\nkanban-key: ORD\n---\n\n## Selecionado\n\n- [ ] Primeiro\n- [ ] Segundo\n- [ ] Terceiro\n",
    );
    let (_alca, _fabrica, modulo) = env.abrir();

    let antes = parse_texto_json(
        &modulo
            .chamar(
                "kanban_get_column",
                json!({
                    "board_path": "Projetos/Quadro.md",
                    "column": "Selecionado"
                }),
            )
            .await,
    );
    assert_eq!(antes["cards"][0]["title"], "Primeiro");
    assert_eq!(antes["cards"][0]["position"], 1);
    assert_eq!(antes["cards"][1]["title"], "Segundo");
    assert_eq!(antes["cards"][1]["position"], 2);
    assert_eq!(antes["cards"][2]["title"], "Terceiro");
    assert_eq!(antes["cards"][2]["position"], 3);
    assert!(antes["instrucao_ordem"]
        .as_str()
        .is_some_and(|s| s.contains("OBRIGATÓRIO") && s.contains("position")));

    // Reordena "Terceiro" para o topo da coluna via serviço e confirma persistência.
    let servico = ai_ecosystem_kanban::servico::ServicoKanban::novo(
        Arc::new(ai_ecosystem_kanban::cofre::CofreNotas::abrir(
            env.cofre.clone(),
        )),
        ai_ecosystem_kanban::configuracao::ConfiguracaoKanban::default(),
    );
    let quadro_atual = servico
        .obter_quadro("Projetos/Quadro.md")
        .expect("quadro lido");
    let id_terceiro = quadro_atual.columns[0].cards[2].id.clone();
    servico
        .mover_card_para(
            "Projetos/Quadro.md",
            &id_terceiro,
            "Selecionado",
            0,
            "Usuário",
            &ai_ecosystem_kanban::ticket::Agora::fixa(
                "2026-11-25T12:00:00.000Z",
                1,
                "25/11/2026, 09:00:00",
            ),
        )
        .expect("card reordenado");

    let depois_col = parse_texto_json(
        &modulo
            .chamar(
                "kanban_get_column",
                json!({
                    "board_path": "Projetos/Quadro.md",
                    "column": "Selecionado"
                }),
            )
            .await,
    );
    assert_eq!(depois_col["cards"][0]["title"], "Terceiro");
    assert_eq!(depois_col["cards"][0]["position"], 1);
    assert_eq!(depois_col["cards"][1]["title"], "Primeiro");
    assert_eq!(depois_col["cards"][1]["position"], 2);
    assert_eq!(depois_col["cards"][2]["title"], "Segundo");
    assert_eq!(depois_col["cards"][2]["position"], 3);

    let depois_board = parse_texto_json(
        &modulo
            .chamar(
                "kanban_get_board",
                json!({ "board_path": "Projetos/Quadro.md" }),
            )
            .await,
    );
    assert!(depois_board["instrucao_ordem"]
        .as_str()
        .is_some_and(|s| s.contains("OBRIGATÓRIO") && s.contains("position")));
    assert_eq!(depois_board["columns"][0]["cards"][0]["title"], "Terceiro");
    assert_eq!(depois_board["columns"][0]["cards"][0]["position"], 1);

    // Confirma que o arquivo Markdown do quadro persiste "card-order" no bloco kanban:settings.
    let md_salvo =
        fs::read_to_string(env.cofre.join("Projetos").join("Quadro.md")).expect("ler quadro salvo");
    assert!(md_salvo.contains("\"card-order\""));
    assert!(
        md_salvo.contains(
            "\"Selecionado\":[{\"position\":1,\"card\":\"Terceiro\"},{\"position\":2,\"card\":\"Primeiro\"},{\"position\":3,\"card\":\"Segundo\"}]"
        ),
        "card-order inesperado no markdown:\n{md_salvo}"
    );
}

#[tokio::test]
async fn campos_modelo_e_esforco_vazios_por_padrao_e_persistidos_no_ticket() {
    let env = AmbienteKanban::novo();
    env.preparar_quadro_padrao();
    let (_alca, _fabrica, modulo) = env.abrir();

    let criado = parse_texto_json(
        &modulo
            .chamar(
                "kanban_create_ticket",
                json!({
                    "board_path": "Projetos/Quadro.md",
                    "column": "Backlog",
                    "title": "Demanda com modelo",
                    "detalhe": true
                }),
            )
            .await,
    );
    let ticket_path = criado["ticket"]["filePath"].as_str().unwrap().to_string();
    assert!(criado["ticket"].get("agentModel").is_none());
    assert!(criado["ticket"].get("agentEffort").is_none());

    let servico = ai_ecosystem_kanban::servico::ServicoKanban::novo(
        Arc::new(ai_ecosystem_kanban::cofre::CofreNotas::abrir(
            env.cofre.clone(),
        )),
        ai_ecosystem_kanban::configuracao::ConfiguracaoKanban::default(),
    );
    let agora = ai_ecosystem_kanban::ticket::Agora::fixa(
        "2026-11-25T12:10:00.000Z",
        2,
        "25/11/2026, 09:10:00",
    );
    servico
        .atualizar_campos_do_ticket(
            &ticket_path,
            "Projetos/Quadro.md",
            ai_ecosystem_kanban::edicoes::CamposTicket {
                agent_model: Some("sonnet".to_string()),
                agent_effort: Some("medium".to_string()),
                ..Default::default()
            },
            "Usuário",
            &agora,
        )
        .expect("campos salvos");

    let lido = parse_texto_json(
        &modulo
            .chamar("kanban_get_ticket", json!({ "ticket_path": ticket_path }))
            .await,
    );
    assert_eq!(lido["agentModel"], "sonnet");
    assert_eq!(lido["agentEffort"], "medium");

    let coluna = parse_texto_json(
        &modulo
            .chamar(
                "kanban_get_column",
                json!({ "board_path": "Projetos/Quadro.md", "column": "Backlog" }),
            )
            .await,
    );
    let card = coluna["cards"]
        .as_array()
        .unwrap()
        .iter()
        .find(|c| c["title"] == "Demanda com modelo")
        .expect("card na coluna");
    assert_eq!(card["agentModel"], "sonnet");
    assert_eq!(card["agentEffort"], "medium");

    // Limpar volta a ficar ausente (vazio por padrão).
    servico
        .atualizar_campos_do_ticket(
            &ticket_path,
            "Projetos/Quadro.md",
            ai_ecosystem_kanban::edicoes::CamposTicket {
                agent_model: Some(String::new()),
                agent_effort: Some(String::new()),
                ..Default::default()
            },
            "Usuário",
            &agora,
        )
        .expect("campos limpos");

    let limpo = parse_texto_json(
        &modulo
            .chamar("kanban_get_ticket", json!({ "ticket_path": ticket_path }))
            .await,
    );
    assert!(limpo.get("agentModel").is_none());
    assert!(limpo.get("agentEffort").is_none());
}

#[tokio::test]
async fn tools_mcp_preenchem_assignee_sem_sobrescrever_members_humanos() {
    let env = AmbienteKanban::novo();
    env.preparar_quadro_padrao();
    let (_alca, _fabrica, modulo) = env.abrir();

    let ctx_claude = ContextoChamadaNativa {
        agente: "claude-code".to_string(),
        sessao: "sess-1".to_string(),
        projeto: None,
    };
    let ticket_path = "Projetos/Quadro - Cards/QDR-1 Primeiro ticket.md";
    let atualizado = parse_texto_json(
        &modulo
            .chamar_com_contexto(
                &ctx_claude,
                "kanban_update_ticket",
                json!({
                    "ticket_path": ticket_path,
                    "board_path": "Projetos/Quadro.md",
                    "status": "Em Andamento",
                    "members": ["Pessoa"]
                }),
            )
            .await,
    );
    assert_eq!(atualizado["status"], "Em Andamento");
    let completo = parse_texto_json(
        &modulo
            .chamar("kanban_get_ticket", json!({ "ticket_path": ticket_path }))
            .await,
    );
    assert_eq!(completo["assignee"], "Claude");
    assert_eq!(completo["members"], json!(["Pessoa"]));

    let ctx_antigravity = ContextoChamadaNativa {
        agente: "antigravity".to_string(),
        sessao: "sess-2".to_string(),
        projeto: None,
    };
    let comentado = parse_texto_json(
        &modulo
            .chamar_com_contexto(
                &ctx_antigravity,
                "kanban_add_comment",
                json!({
                    "ticket_path": ticket_path,
                    "content": "Validado no sandbox"
                }),
            )
            .await,
    );
    assert!(comentado["comment_added"]["id"].is_string());
    let completo = parse_texto_json(
        &modulo
            .chamar("kanban_get_ticket", json!({ "ticket_path": ticket_path }))
            .await,
    );
    assert_eq!(completo["assignee"], "Antigravity");
    assert_eq!(completo["members"], json!(["Pessoa"]));

    let coluna = parse_texto_json(
        &modulo
            .chamar(
                "kanban_get_column",
                json!({ "board_path": "Projetos/Quadro.md", "column": "Em Andamento" }),
            )
            .await,
    );
    let qdr1 = coluna["cards"]
        .as_array()
        .unwrap()
        .iter()
        .find(|c| c["title"] == "Primeiro ticket")
        .expect("QDR-1 na coluna Em Andamento");
    assert_eq!(qdr1["assignee"], "Antigravity");
}
