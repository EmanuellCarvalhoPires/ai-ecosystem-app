use ai_ecosystem_core::yaml::{de_json, emitir, para_json, parsear, separar_frontmatter};
use serde_json::json;
use serde_yaml::value::{Tag, TaggedValue};
use serde_yaml::{Mapping, Value as YamlValue};

#[test]
fn yaml_separar_frontmatter_com_crlf() {
    let texto = "---\r\nkanban-plugin: board\r\ntags:\r\n  - dev\r\n---\r\n\r\n## Coluna 1\r\n\r\nConteúdo\r\n";
    let (fm, corpo) = separar_frontmatter(texto);
    assert_eq!(
        fm.as_deref(),
        Some("kanban-plugin: board\r\ntags:\r\n  - dev")
    );
    assert_eq!(corpo, "\r\n## Coluna 1\r\n\r\nConteúdo\r\n");

    let sem_quebra_final = "---\r\na: 1\r\n---";
    let (fm2, corpo2) = separar_frontmatter(sem_quebra_final);
    assert_eq!(fm2.as_deref(), Some("a: 1"));
    assert_eq!(corpo2, "");

    let vazio = "---\r\n\r\n---\r\nCorpo";
    let (fm3, corpo3) = separar_frontmatter(vazio);
    assert_eq!(fm3.as_deref(), Some(""));
    assert_eq!(corpo3, "Corpo");
}

#[test]
fn yaml_separar_sem_frontmatter() {
    let texto = "# Nota comum\r\n\r\nSem frontmatter no topo.\r\n---\nMeio\n---\n";
    let (fm, corpo) = separar_frontmatter(texto);
    assert_eq!(fm, None);
    assert_eq!(corpo, texto);

    let incompleto = "---\nchave: valor\nsem fechamento";
    let (fm2, corpo2) = separar_frontmatter(incompleto);
    assert_eq!(fm2, None);
    assert_eq!(corpo2, incompleto);
}

#[test]
fn yaml_parsear_frontmatter_de_quadro() {
    let texto = "kanban-plugin: board\nkanban-key: AIE\nkanban-done-columns:\n  - Concluído\n";
    let valor = parsear(texto).expect("parse do quadro");
    let json = para_json(&valor);
    assert_eq!(json["kanban-plugin"], json!("board"));
    assert_eq!(json["kanban-key"], json!("AIE"));
    assert_eq!(json["kanban-done-columns"], json!(["Concluído"]));

    assert_eq!(parsear("   \n\t ").unwrap(), YamlValue::Null);
}

#[test]
fn yaml_parsear_texto_invalido_devolve_erro() {
    let erro = parsear("chave:\n  - [\ninvalido: :").expect_err("YAML inválido deve falhar");
    assert!(!erro.is_empty());
}

#[test]
fn yaml_ida_e_volta_json() {
    let original = json!({
        "zebra": 10,
        "alpha": 1.5,
        "ativo": true,
        "vazio": null,
        "lista": ["um", {"dois": 2, "tres": false}],
    });
    let em_yaml = de_json(&original);
    let de_volta = para_json(&em_yaml);
    assert_eq!(de_volta, original);

    // Garante preservação da ordem de inserção (zebra antes de alpha).
    let chaves: Vec<&String> = de_volta.as_object().unwrap().keys().collect();
    assert_eq!(chaves, vec!["zebra", "alpha", "ativo", "vazio", "lista"]);

    // Chaves não textuais viram texto e tags são ignoradas.
    let mut mapa = Mapping::new();
    mapa.insert(
        YamlValue::Number(42.into()),
        YamlValue::String("num".into()),
    );
    mapa.insert(YamlValue::Bool(true), YamlValue::String("bool".into()));
    mapa.insert(
        YamlValue::String("com_tag".into()),
        YamlValue::Tagged(Box::new(TaggedValue {
            tag: Tag::new("!custom"),
            value: YamlValue::String("ok".into()),
        })),
    );
    let convertido = para_json(&YamlValue::Mapping(mapa));
    assert_eq!(
        convertido,
        json!({
            "42": "num",
            "true": "bool",
            "com_tag": "ok",
        })
    );
}

#[test]
fn yaml_emitir_casos_dourados() {
    let casos: &[(&str, serde_json::Value, &str)] = &[
        (
            "mapa_kanban_skills",
            json!({
                "status": "Em Andamento",
                "labels": ["Bug", "Feature"],
                "dates": {
                    "start": "2026-11-01",
                    "due": "2026-11-15",
                    "completed": false,
                },
                "skills": [
                    {
                        "harness": "claude",
                        "name": "grill-me",
                    }
                ],
            }),
            "status: Em Andamento\nlabels:\n  - Bug\n  - Feature\ndates:\n  start: 2026-11-01\n  due: 2026-11-15\n  completed: false\nskills:\n  - harness: claude\n    name: grill-me",
        ),
        (
            "quadro_kanban_realista",
            json!({
                "kanban-plugin": "board",
                "kanban-key": "AIE",
                "kanban-next-id": 14,
                "kanban-done-columns": ["Concluído", "Arquivado"],
                "hide-tags-in-title": true,
            }),
            "kanban-plugin: board\nkanban-key: AIE\nkanban-next-id: 14\nkanban-done-columns:\n  - Concluído\n  - Arquivado\nhide-tags-in-title: true",
        ),
        (
            "titulo_com_acento_e_emoji",
            json!({"title": "🚀 Lançamento da versão 2.0 — Ação rápida"}),
            "title: 🚀 Lançamento da versão 2.0 — Ação rápida",
        ),
        (
            "titulo_com_dois_pontos_espaco",
            json!({"title": "Etapa 2: compatibilidade YAML"}),
            "title: \"Etapa 2: compatibilidade YAML\"",
        ),
        (
            "comecando_com_hifen_espaco",
            json!({"item": "- primeiro"}),
            "item: \"- primeiro\"",
        ),
        (
            "apenas_hifen",
            json!({"simbolo": "-"}),
            "simbolo: \"-\"",
        ),
        (
            "string_true",
            json!({"s": "true"}),
            "s: \"true\"",
        ),
        (
            "string_123",
            json!({"s": "123"}),
            "s: \"123\"",
        ),
        (
            "string_vazia",
            json!({"vazio": ""}),
            "vazio: \"\"",
        ),
        (
            "dobra_150_caracteres",
            json!({"resumo": "Este é um texto longo com mais de cento e cinquenta caracteres pensado para exercitar exatamente a dobra de linha em oitenta colunas com acentuação e espaços normais"}),
            "resumo: Este é um texto longo com mais de cento e cinquenta caracteres pensado\n  para exercitar exatamente a dobra de linha em oitenta colunas com acentuação e\n  espaços normais",
        ),
        (
            "multilinha_strip",
            json!({"notas": "linha um\nlinha dois\nlinha três"}),
            "notas: |-\n  linha um\n  linha dois\n  linha três",
        ),
        (
            "multilinha_clip",
            json!({"notas": "linha um\nlinha dois\n"}),
            "notas: |\n  linha um\n  linha dois",
        ),
        (
            "multilinha_keep",
            json!({"notas": "linha um\nlinha dois\n\n"}),
            "notas: |+\n  linha um\n  linha dois",
        ),
        (
            "url_longa_sem_espacos",
            json!({"link": "https://exemplo.com.br/workspace/projeto/repositorio/commits/1234567890abcdef1234567890abcdef1234567890"}),
            "link: https://exemplo.com.br/workspace/projeto/repositorio/commits/1234567890abcdef1234567890abcdef1234567890",
        ),
        ("lista_vazia", json!([]), "[]"),
        ("mapa_vazio", json!({}), "{}"),
        (
            "colecoes_vazias_aninhadas",
            json!({"a": {}, "b": [], "c": {"d": [], "e": {}}}),
            "a: {}\nb: []\nc:\n  d: []\n  e: {}",
        ),
        (
            "lista_de_listas",
            json!([[1, 2], [3, [4, 5]], []]),
            "- - 1\n  - 2\n- - 3\n  - - 4\n    - 5\n- []",
        ),
        (
            "lista_de_mapas",
            json!([{"a": 1, "b": 2}, {}, {"c": [{"d": 3}]}]),
            "- a: 1\n  b: 2\n- {}\n- c:\n    - d: 3",
        ),
        (
            "mapa_com_valor_null",
            json!({"a": null, "b": 1, "c": null}),
            "a: null\nb: 1\nc: null",
        ),
        (
            "dobra_aninhada_profunda",
            json!({"nivel1": {"nivel2": {"nivel3": {"texto": "uma frase comprida dentro de mapas profundamente aninhados para conferir a coluna de corte e a indentação das linhas seguintes"}}}}),
            "nivel1:\n  nivel2:\n    nivel3:\n      texto: uma frase comprida dentro de mapas profundamente aninhados para conferir\n        a coluna de corte e a indentação das linhas seguintes",
        ),
        (
            "aspas_simples_e_duplas",
            json!({
                "duplas": "tem \"aspas\" duplas",
                "simples": "tem 'aspas' simples",
                "ambas": "ambas ' e \" misturadas",
                "forca_simples": "com \"aspas\" e espaço no fim ",
            }),
            "duplas: tem \"aspas\" duplas\nsimples: tem 'aspas' simples\nambas: ambas ' e \" misturadas\nforca_simples: 'com \"aspas\" e espaço no fim '",
        ),
        (
            "yaml11_yes_no_plain_no_core",
            json!({"s1": "yes", "s2": "no", "s3": "on", "s4": "off", "s5": "y", "s6": "n"}),
            "s1: yes\ns2: no\ns3: on\ns4: off\ns5: y\ns6: n",
        ),
        (
            "raiz_marcador_hifens",
            json!("---"),
            "|-\n  ---",
        ),
    ];

    for (nome, valor, esperado) in casos {
        let obtido = emitir(&de_json(valor));
        assert_eq!(obtido, *esperado, "falha no caso dourado '{nome}'");
    }
}

#[test]
fn yaml_correcoes_escapes_blocos_marcadores_e_dobras() {
    // 1. Escapes literais `\\n` e `\\u0001` em strings >= 40 caracteres com controle.
    let com_escapes = json!({
        "n": "\u{0001}aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa\\nbbbb",
        "u": "\u{0001}aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa\\u0001bbbb",
    });
    let emitido_escapes = emitir(&de_json(&com_escapes));
    assert_eq!(para_json(&parsear(&emitido_escapes).unwrap()), com_escapes);

    // 2. Bloco iniciado com `\n` + espaço gera indicador numérico `|2-` e parseia corretamente.
    let bloco_nl_espaco = json!({ "a": "\n linha1\nlinha2" });
    let yaml_bloco = emitir(&de_json(&bloco_nl_espaco));
    assert_eq!(yaml_bloco, "a: |2-\n  \n   linha1\n  linha2");
    assert_eq!(para_json(&parsear(&yaml_bloco).unwrap()), bloco_nl_espaco);

    // 3. Espaços antes do `\n` final preservados + marcador de documento após `\n` na raiz.
    let espacos_fim = json!({ "a": "texto\n \n", "b": 1 });
    let yaml_espacos = emitir(&de_json(&espacos_fim));
    assert_eq!(yaml_espacos, "a: |+\n  texto\n   \nb: 1");
    assert_eq!(para_json(&parsear(&yaml_espacos).unwrap()), espacos_fim);

    assert_eq!(emitir(&de_json(&json!("abc\n---"))), "|-\n  abc\n  ---");
    assert_eq!(emitir(&de_json(&json!("abc\n..."))), "|-\n  abc\n  ...");

    // 4. Dobras em listas e na raiz sem somar recuo extra + dobra inicial com chave > 60 chars.
    let lista_longa = json!(["uma frase suficientemente longa dentro de uma lista na raiz que precisa dobrar com dois espacos"]);
    assert_eq!(
        emitir(&de_json(&lista_longa)),
        "- uma frase suficientemente longa dentro de uma lista na raiz que precisa dobrar\n  com dois espacos"
    );

    let raiz_longa = json!("uma frase suficientemente longa diretamente na raiz do documento que deve dobrar sem recuo nenhum");
    assert_eq!(
        emitir(&de_json(&raiz_longa)),
        "uma frase suficientemente longa diretamente na raiz do documento que deve dobrar\nsem recuo nenhum"
    );

    let chave_61 = json!({
        "chave_muito_longa_com_mais_de_sessenta_caracteres_para_disparar": "valor longo para dobrar na linha seguinte ao passar de sessenta colunas no inicio"
    });
    let yaml_chave_61 = emitir(&de_json(&chave_61));
    assert!(yaml_chave_61.starts_with(
        "chave_muito_longa_com_mais_de_sessenta_caracteres_para_disparar:\n  valor longo"
    ));

    // 5. `parsear` aceita bloco raiz com indicador numérico (`|1-` / `|1+` / `>1-`).
    let v1 = parsear("|1-\n linha1\nlinha2").unwrap();
    assert_eq!(para_json(&v1), json!(" linha1\nlinha2"));
    let v2 = parsear("|1+\n linha1\nlinha2\n\n").unwrap();
    assert_eq!(para_json(&v2), json!(" linha1\nlinha2\n\n"));
    let v3 = parsear(">1-\n linha1\nlinha2\nlinha3").unwrap();
    assert_eq!(para_json(&v3), json!(" linha1\nlinha2 linha3"));
}
