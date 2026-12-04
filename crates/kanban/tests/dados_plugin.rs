use std::fs;
use std::path::Path;
use std::sync::Arc;

use ai_ecosystem_kanban::cofre::CofreNotas;
use ai_ecosystem_kanban::configuracao::ConfiguracaoKanban;
use ai_ecosystem_kanban::dados_plugin::DadosPlugin;
use ai_ecosystem_kanban::servico::ServicoKanban;
use ai_ecosystem_kanban::tipos::TipoCampoPersonalizado;
use ai_ecosystem_kanban::CAMINHO_DADOS_PLUGIN;
use serde_json::{json, Value};

fn servico_em(raiz: &Path) -> ServicoKanban {
    ServicoKanban::novo(
        Arc::new(CofreNotas::abrir(raiz.to_path_buf())),
        ConfiguracaoKanban::default(),
    )
}

fn escrever_dados_plugin(raiz: &Path, conteudo: &str) {
    let destino = raiz.join(CAMINHO_DADOS_PLUGIN);
    if let Some(pai) = destino.parent() {
        fs::create_dir_all(pai).unwrap();
    }
    fs::write(destino, conteudo).unwrap();
}

#[test]
fn dados_do_plugin_leem_cores_favoritas_e_campos() {
    let dir = tempfile::tempdir().unwrap();
    let servico = servico_em(dir.path());

    // 1. Arquivo ausente => padrões sem erro
    let padrao = DadosPlugin::carregar(&servico);
    assert_eq!(
        padrao.cores_etiquetas.get("Bug").map(String::as_str),
        Some("#eb5a46")
    );
    assert!(padrao.favoritas.claude.is_empty());
    assert!(padrao.favoritas.antigravity.is_empty());
    assert_eq!(padrao.campos_personalizados.len(), 1);
    assert_eq!(padrao.campos_personalizados[0].id, "priority");
    assert!(padrao.exibir_badge_descricao);

    // 2. Arquivo corrompido => padrões sem erro
    escrever_dados_plugin(dir.path(), "{json quebrado");
    let corrompido = DadosPlugin::carregar(&servico);
    assert_eq!(corrompido, padrao);

    // 3. Arquivo válido => lê labelColors, favoriteSkills, customFields e showDescriptionBadge
    let json_valido = json!({
        "labelColors": {
            "Backend": "#0079bf",
            "Frontend": "#c377e0"
        },
        "favoriteSkills": {
            "claude": ["  skill-um ", "SKILL-UM", "skill-dois"],
            "antigravity": ["ag-skill"]
        },
        "customFields": [
            {
                "id": "priority",
                "name": "Prioridade",
                "type": "select",
                "options": ["Baixa", "Alta"],
                "showBadge": true
            },
            {
                "id": "estimativa",
                "name": "Estimativa",
                "type": "number",
                "showBadge": false
            }
        ],
        "showDescriptionBadge": false
    });
    escrever_dados_plugin(
        dir.path(),
        &format!(
            "\u{feff}{}",
            serde_json::to_string_pretty(&json_valido).unwrap()
        ),
    );

    let lido = DadosPlugin::carregar(&servico);
    assert_eq!(lido.cores_etiquetas.len(), 2);
    assert_eq!(
        lido.cores_etiquetas.get("Backend").map(String::as_str),
        Some("#0079bf")
    );
    assert_eq!(lido.favoritas.claude, vec!["skill-um", "skill-dois"]);
    assert_eq!(lido.favoritas.antigravity, vec!["ag-skill"]);
    assert_eq!(lido.campos_personalizados.len(), 2);
    assert_eq!(lido.campos_personalizados[1].id, "estimativa");
    assert_eq!(
        lido.campos_personalizados[1].tipo,
        TipoCampoPersonalizado::Number
    );
    assert!(!lido.exibir_badge_descricao);
}

#[test]
fn favorita_grava_preservando_chaves_desconhecidas() {
    let dir = tempfile::tempdir().unwrap();
    let servico = servico_em(dir.path());

    // Agente inválido é recusado
    let err = servico
        .definir_favorita("codex", "skill-x", true)
        .unwrap_err();
    assert_eq!(err.to_string(), "Agente inválido.");

    let inicial = json!({
        "cardsFolderTemplate": "Cards/{{boardName}}",
        "activeUserName": "Ana",
        "boardKeys": { "PROJ": "Projetos/Quadro.md" },
        "labelColors": { "Bug": "#ff0000" },
        "chaveDesconhecida": { "aninhada": [1, 2, 3], "ativa": true },
        "favoriteSkills": {
            "claude": ["Skill-A"],
            "subDesconhecida": "manter"
        }
    });
    escrever_dados_plugin(dir.path(), &serde_json::to_string_pretty(&inicial).unwrap());

    // Duplicata (com trim e outra caixa) não repete; nova skill é adicionada
    let fav1 = servico
        .definir_favorita("claude", "  skill-a  ", true)
        .unwrap();
    assert_eq!(fav1.claude, vec!["Skill-A"]);

    let fav2 = servico
        .definir_favorita("claude", "  Skill-B ", true)
        .unwrap();
    assert_eq!(fav2.claude, vec!["Skill-A", "Skill-B"]);

    let fav3 = servico
        .definir_favorita("antigravity", "Skill-G", true)
        .unwrap();
    assert_eq!(fav3.claude, vec!["Skill-A", "Skill-B"]);
    assert_eq!(fav3.antigravity, vec!["Skill-G"]);

    // Desfavorita case-insensitive
    let fav4 = servico
        .definir_favorita("claude", "SKILL-A", false)
        .unwrap();
    assert_eq!(fav4.claude, vec!["Skill-B"]);
    assert_eq!(fav4.antigravity, vec!["Skill-G"]);

    // Confere que todas as chaves originais desconhecidas e conhecidas foram preservadas no disco
    let bruto = fs::read_to_string(dir.path().join(CAMINHO_DADOS_PLUGIN)).unwrap();
    let salvo: Value = serde_json::from_str(&bruto).unwrap();
    assert_eq!(salvo["cardsFolderTemplate"], json!("Cards/{{boardName}}"));
    assert_eq!(salvo["activeUserName"], json!("Ana"));
    assert_eq!(salvo["boardKeys"]["PROJ"], json!("Projetos/Quadro.md"));
    assert_eq!(salvo["labelColors"]["Bug"], json!("#ff0000"));
    assert_eq!(
        salvo["chaveDesconhecida"],
        json!({ "aninhada": [1, 2, 3], "ativa": true })
    );
    assert_eq!(salvo["favoriteSkills"]["subDesconhecida"], json!("manter"));
    assert_eq!(salvo["favoriteSkills"]["claude"], json!(["Skill-B"]));
    assert_eq!(salvo["favoriteSkills"]["antigravity"], json!(["Skill-G"]));

    // Também cria do zero quando data.json não existe
    let dir_vazio = tempfile::tempdir().unwrap();
    let servico_vazio = servico_em(dir_vazio.path());
    let fav_novo = servico_vazio
        .definir_favorita("claude", "Primeira", true)
        .unwrap();
    assert_eq!(fav_novo.claude, vec!["Primeira"]);
    assert!(dir_vazio.path().join(CAMINHO_DADOS_PLUGIN).exists());
}

#[test]
fn etiquetas_novas_entram_no_catalogo_global() {
    // Sem data.json: semeia o catálogo padrão e acrescenta só a etiqueta nova.
    let dir = tempfile::tempdir().unwrap();
    let servico = servico_em(dir.path());
    let novas = servico
        .registrar_etiquetas_no_catalogo(&[" Infra ".to_string(), "bug".to_string(), String::new()])
        .unwrap();
    assert_eq!(novas, vec!["Infra"]);
    let dados = DadosPlugin::carregar(&servico);
    assert!(dados.cores_etiquetas.contains_key("Infra"));
    assert_eq!(
        dados.cores_etiquetas.get("Bug").map(String::as_str),
        Some("#eb5a46")
    );
    assert!(dados.cores_etiquetas["Infra"].starts_with('#'));

    // Etiqueta já conhecida (outra caixa) não grava de novo; chaves desconhecidas são preservadas.
    escrever_dados_plugin(
        dir.path(),
        &serde_json::to_string(&json!({
            "labelColors": { "Backend": "#123456" },
            "chaveDesconhecida": 7
        }))
        .unwrap(),
    );
    assert!(servico
        .registrar_etiquetas_no_catalogo(&["backend".to_string()])
        .unwrap()
        .is_empty());
    let novas2 = servico
        .registrar_etiquetas_no_catalogo(&["Frontend".to_string()])
        .unwrap();
    assert_eq!(novas2, vec!["Frontend"]);
    let salvo: Value =
        serde_json::from_str(&fs::read_to_string(dir.path().join(CAMINHO_DADOS_PLUGIN)).unwrap())
            .unwrap();
    assert_eq!(salvo["labelColors"]["Backend"], json!("#123456"));
    assert!(salvo["labelColors"]["Frontend"].is_string());
    assert_eq!(salvo["chaveDesconhecida"], json!(7));
}
