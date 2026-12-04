use ai_ecosystem_logs::formato::{
    formatar_resposta, formatar_solicitacao, truncar_prompt_subagente, DadosResposta,
    DadosSolicitacao,
};
use ai_ecosystem_logs::nota::{
    acrescentar_entradas, adicionar_a_lista, adicionar_fatos, caminho_unico, definir_propriedade,
    mesclar_entidades, montar_nota, nome_arquivo, renomear_titulo, Agente, CabecalhoNota,
    EntradaNota,
};
use ai_ecosystem_logs::redator::{redigir, MASCARA_REDIGIDA};
use ai_ecosystem_logs::tempo::{carimbo_arquivo, carimbo_entrada};
use ai_ecosystem_logs::titulo::{
    gerar_titulo_entrada, limpar_titulo_cabecalho, normalizar_nome_sessao, DadosTurnoTitulo,
};
use chrono::{TimeZone, Utc};
use std::collections::HashSet;
use std::path::Path;
use std::sync::{Arc, Mutex};

static TRINCO_TESTE_REDATOR: Mutex<()> = Mutex::new(());

#[test]
fn titulo_regras_1_a_8() {
    // Regra 1: Link obsidian vira "Link da nota [[X]]"
    let t1 = DadosTurnoTitulo {
        texto_usuario: "Veja obsidian://open?vault=Cofre&file=Nota%20Especial por favor"
            .to_string(),
        ..Default::default()
    };
    assert_eq!(
        gerar_titulo_entrada(&t1, ""),
        "Link da nota [[Nota Especial]]"
    );

    // Regra 2: Primeira frase do texto do usuário (CLAUDE.md fica inteiro)
    let t2 = DadosTurnoTitulo {
        texto_usuario: "Ajusta o CLAUDE.md do projeto. Depois testa.".to_string(),
        ..Default::default()
    };
    assert_eq!(
        gerar_titulo_entrada(&t2, ""),
        "Ajusta o CLAUDE.md do projeto"
    );

    // Regra 2 longa: mais de 55 caracteres corta em até 50
    let t2_longa = DadosTurnoTitulo {
        texto_usuario: "Preciso que você altere a implementação de autenticação dos usuários do sistema porque ocorreu um erro grave".to_string(),
        ..Default::default()
    };
    assert_eq!(
        gerar_titulo_entrada(&t2_longa, ""),
        "Preciso que você altere a implementação de"
    );

    // Regra 3: Anexo de arquivo
    let t3_log = DadosTurnoTitulo {
        texto_bruto: "@\"build/pipelinelog.txt\"".to_string(),
        ..Default::default()
    };
    assert_eq!(
        gerar_titulo_entrada(&t3_log, ""),
        "Análise do log do pipeline"
    );

    let t3_arq = DadosTurnoTitulo {
        texto_bruto: "@\"src/motor_de_busca_avancado.rs\"".to_string(),
        ..Default::default()
    };
    assert_eq!(
        gerar_titulo_entrada(&t3_arq, ""),
        "Análise do arquivo motor_de_busca_avancado"
    );

    // Regra 4: Nome da sessão válido (não genérico)
    let t4 = DadosTurnoTitulo {
        texto_usuario: "Oi".to_string(),
        ..Default::default()
    };
    assert_eq!(
        gerar_titulo_entrada(&t4, "Refatoração do Núcleo"),
        "Refatoração do Núcleo"
    );
    // Nome genérico não é usado
    assert_ne!(
        gerar_titulo_entrada(&t4, "Sessão Claude Code"),
        "Sessão Claude Code"
    );

    // Regra 5: Linha do texto do assistente
    let t5 = DadosTurnoTitulo {
        texto_usuario: "Oi".to_string(),
        textos_assistente: vec!["# Fix\nImplementei o fix necessário no banco.".to_string()],
        ..Default::default()
    };
    assert_eq!(
        gerar_titulo_entrada(&t5, "untitled session"),
        "Implementei o fix necessário no banco"
    );

    // Regra 6: Alterações em arquivos
    let t6 = DadosTurnoTitulo {
        texto_usuario: "Ok".to_string(),
        arquivos_modificados: vec!["main.rs".to_string(), "lib.rs".to_string()],
        ..Default::default()
    };
    assert_eq!(
        gerar_titulo_entrada(&t6, ""),
        "Alterações em main.rs, lib.rs"
    );

    // Regra 7: Imagem/print enviado
    let t7 = DadosTurnoTitulo {
        texto_usuario: "".to_string(),
        imagens: 1,
        ..Default::default()
    };
    assert_eq!(
        gerar_titulo_entrada(&t7, ""),
        "Análise de print / imagem enviada"
    );

    // Regra 8: Fallback
    let t8 = DadosTurnoTitulo::default();
    assert_eq!(gerar_titulo_entrada(&t8, ""), "Solicitação do usuário");

    // Funções auxiliares
    assert_eq!(
        limpar_titulo_cabecalho("Link [[Nota|apelido]] e [[Outra]]"),
        "Link Nota e Outra"
    );
    assert_eq!(limpar_titulo_cabecalho("a | b # c ^ d"), "a b c d");
    assert_eq!(
        normalizar_nome_sessao("https://github.com/repo/meu-projeto/"),
        "meu-projeto"
    );
}

#[test]
fn solicitacao_com_anexos_e_prints() {
    let dados = DadosSolicitacao {
        imagens: 2,
        texto_usuario: "favor revisar o código".to_string(),
        texto_bruto: "favor revisar o código @\"docs/plano.md\" obsidian://open?vault=Cofre&file=Especificacao%20Tecnica".to_string(),
    };
    let resultado = formatar_solicitacao(&dados);
    assert!(resultado.contains("O usuário enviou print(s)/imagem(ns)"));
    assert!(resultado.contains("anexou arquivo(s) (plano.md)"));
    assert!(resultado.contains("enviou link da nota [[Especificacao Tecnica]]"));
    assert!(resultado.contains("e solicitou: \"favor revisar o código\""));
}

#[test]
fn resposta_com_arquivos_modificados() {
    let dados = DadosResposta {
        arquivos_modificados: vec!["src/main.rs".to_string(), "Cargo.toml".to_string()],
        textos_assistente: vec![
            "# Tarefa Finalizada\n\nAtualizei os módulos solicitados.\n\nDevo atualizar o log?"
                .to_string(),
        ],
    };
    let resultado = formatar_resposta(&dados);
    assert!(resultado.starts_with("Arquivos modificados/criados: `src/main.rs`, `Cargo.toml`."));
    assert!(resultado.contains("**Tarefa Finalizada**"));
    assert!(resultado.contains("Atualizei os módulos solicitados."));
    // Padrão de fecho descartado
    assert!(!resultado.contains("Devo atualizar o log?"));
}

#[test]
fn resposta_vazia_vira_padrao() {
    let vazia = DadosResposta::default();
    assert_eq!(
        formatar_resposta(&vazia),
        "Solicitação processada e concluída."
    );

    let com_arquivos = DadosResposta {
        arquivos_modificados: vec!["teste.rs".to_string()],
        textos_assistente: vec![],
    };
    assert_eq!(
        formatar_resposta(&com_arquivos),
        "Arquivos modificados/criados: `teste.rs`."
    );
}

#[test]
fn redacao_bearer_e_parametros() {
    let s1 = "Header Bearer abcdef1234567890 no pedido";
    assert_eq!(
        redigir(s1),
        format!("Header Bearer {MASCARA_REDIGIDA} no pedido")
    );

    // Basic com dígito mascara
    let s2 = "Authorization: Basic user123token";
    assert_eq!(
        redigir(s2),
        format!("Authorization: Basic {MASCARA_REDIGIDA}")
    );

    // Basic com mistura de maiúscula e minúscula mascara
    let s3 = "Authorization: Basic userToken";
    assert_eq!(
        redigir(s3),
        format!("Authorization: Basic {MASCARA_REDIGIDA}")
    );

    // Basic sem dígito, sem '=' e sem mistura NÃO mascara
    let s4 = "Authorization: Basic secrettoken";
    assert_eq!(redigir(s4), "Authorization: Basic secrettoken");

    // Parâmetros de URL
    let s5 = "https://example.com/api?api_key=mySecretKey987654321&token=abc123def456&ok=1";
    assert_eq!(
        redigir(s5),
        format!("https://example.com/api?api_key={MASCARA_REDIGIDA}&token={MASCARA_REDIGIDA}&ok=1")
    );
}

#[test]
fn redacao_json_e_tokens_conhecidos() {
    let json_sensivel = r#"{"access_token": "super-secret-value-123456"}"#;
    assert_eq!(
        redigir(json_sensivel),
        format!(r#"{{"access_token": "{MASCARA_REDIGIDA}"}}"#)
    );

    let json_nao_sensivel = r#"{"max_tokens": 4096}"#;
    assert_eq!(redigir(json_nao_sensivel), json_nao_sensivel);

    let tokens = [
        "ghp_1234567890abcdefghijklmnopqrstuvwx",
        "github_pat_1234567890abcdefghijklmnopqrstuvwx",
        "xoxb-1234567890-abcdefghij",
        "sk-ant-api03-1234567890abcdefghijklmnopqrstuvwx",
        "AKIA1234567890ABCDEF",
        "ATATT1234567890abcdefghijklmnopqrstuvwx",
        "eco_1234567890abcdef1234567890abcdef",
    ];
    for t in tokens {
        assert_eq!(redigir(t), MASCARA_REDIGIDA);
    }

    let telegram = "Token bot 123456789:abcdefghijklmnopqrstuvwxyz012345678 pronto";
    assert_eq!(
        redigir(telegram),
        format!("Token bot {MASCARA_REDIGIDA} pronto")
    );
}

#[test]
fn redacao_preserva_placeholders() {
    let texto = "Use {{secret:API_KEY}} e {{bearer:JIRA_TOKEN}} e {{basic:AUTH}} aqui";
    assert_eq!(redigir(texto), texto);

    let json_com_placeholder = r#"{"token": "{{secret:TOKEN_PROD}}"}"#;
    assert_eq!(redigir(json_com_placeholder), json_com_placeholder);

    let url_com_placeholder = "https://api.com?key={{secret:CHAVE_ACESSO}}";
    assert_eq!(redigir(url_com_placeholder), url_com_placeholder);
}

#[test]
fn redacao_usa_redator_externo() {
    let _g = TRINCO_TESTE_REDATOR
        .lock()
        .unwrap_or_else(|e| e.into_inner());
    ai_ecosystem_core::redacao::definir_redator_externo(Some(Arc::new(|t: &str| {
        t.replace("palavra-secreta-externa", "[REDACTED_EXT]")
    })));

    let entrada = "Usando palavra-secreta-externa e Bearer tokenSecreto12345678";
    let saida = redigir(entrada);
    assert!(saida.contains("[REDACTED_EXT]"));
    assert!(saida.contains(&format!("Bearer {MASCARA_REDIGIDA}")));

    ai_ecosystem_core::redacao::definir_redator_externo(None);
}

#[test]
fn nota_nova_frontmatter_e_corpo() {
    let cab = CabecalhoNota {
        agente: Agente::Claude,
        tags_extras: vec![],
        up: vec!["Memória Claude".to_string()],
        sessao: "local_cea0d387-07a9-4f9e-ab2d-dc26f54ffba2".to_string(),
        props_extras: vec![],
        jsonl: None,
        jsonl_caminho: None,
        projeto: None,
        branches: vec![],
        tickets: vec![],
        prs: vec![],
        projetos_citados: vec![],
        subagentes: vec![],
        forks: vec![],
    };

    let entrada = EntradaNota {
        carimbo: "01/10/2026 - 09:07".to_string(),
        titulo: "Pode deixar mais claro".to_string(),
        solicitacao: "Pode deixar mais claro".to_string(),
        resposta: "Arquivos modificados/criados: `nota.md`.\n\nTexto da resposta.".to_string(),
    };

    let conteudo = montar_nota("CLAUDE.md do Cofre - log automático", &cab, &[], &[entrada]);

    let esperado = r#"---
tags:
  - log
  - claude
  - sessao/ativo
up: "[[Memória Claude]]"
sessao: local_cea0d387-07a9-4f9e-ab2d-dc26f54ffba2
Status da Sessão: Ativo
---
# CLAUDE.md do Cofre - log automático

## Sumário
- [[#01/10/2026 - 09:07 - Pode deixar mais claro|01/10/2026 - 09:07 - Pode deixar mais claro]]

---

## 01/10/2026 - 09:07 - Pode deixar mais claro

**Solicitação:** Pode deixar mais claro

**Resposta:** Arquivos modificados/criados: `nota.md`.

Texto da resposta.
"#;

    assert_eq!(conteudo, esperado);
}

#[test]
fn nota_com_projeto_up_duplo() {
    let cab = CabecalhoNota {
        agente: Agente::Claude,
        tags_extras: vec![],
        up: vec![
            "Memória Claude".to_string(),
            "Clonador de Projetos - Logs".to_string(),
        ],
        sessao: "local_d498cfa5-a73b-40ec-9a38-34a08c81e457".to_string(),
        props_extras: vec![],
        jsonl: Some("d498cfa5.jsonl".to_string()),
        jsonl_caminho: Some("C:/projects/d498cfa5.jsonl".to_string()),
        projeto: Some("Clonador de Projetos".to_string()),
        branches: vec!["feature/m5".to_string()],
        tickets: vec!["DEVAT-27".to_string()],
        prs: vec!["PR #36".to_string()],
        projetos_citados: vec!["Clonador de Projetos".to_string()],
        subagentes: vec![],
        forks: vec![],
    };

    let conteudo = montar_nota("Claude.md script para logs", &cab, &[], &[]);
    assert!(conteudo
        .contains("up:\n  - \"[[Memória Claude]]\"\n  - \"[[Clonador de Projetos - Logs]]\""));
    assert!(conteudo.contains("projeto: \"[[Clonador de Projetos]]\""));
    assert!(conteudo.contains("branches:\n  - \"[[feature/m5]]\""));
    assert!(conteudo.contains("tickets_citados:\n  - DEVAT-27"));
    assert!(conteudo.contains("prs_citados:\n  - \"PR #36\""));
    assert!(conteudo.contains("projetos_citados:\n  - \"[[Clonador de Projetos]]\""));

    let com_entidades = mesclar_entidades(
        &conteudo,
        &["DEVAT-99".to_string()],
        &["PR #40".to_string()],
        &["Outro Projeto".to_string()],
    );
    assert!(com_entidades.contains("  - DEVAT-99"));
    assert!(com_entidades.contains("  - \"PR #40\""));
    assert!(com_entidades.contains("  - \"[[Outro Projeto]]\""));

    let com_prop = definir_propriedade(&com_entidades, "Status da Sessão", "Concluído");
    assert!(com_prop.contains("Status da Sessão: Concluído"));
}

#[test]
fn nota_de_subagente() {
    let cab = CabecalhoNota {
        agente: Agente::Claude,
        tags_extras: vec!["subagente".to_string()],
        up: vec!["Nota Principal de Log".to_string()],
        sessao: "agent-sub123".to_string(),
        props_extras: vec![
            ("sessao_pai".to_string(), "sess-principal-999".to_string()),
            ("subagente_tipo".to_string(), "Explore".to_string()),
        ],
        jsonl: None,
        jsonl_caminho: None,
        projeto: None,
        branches: vec![],
        tickets: vec![],
        prs: vec![],
        projetos_citados: vec![],
        subagentes: vec![],
        forks: vec![],
    };

    let conteudo = montar_nota("Subagente - Explorar código", &cab, &[], &[]);
    assert!(conteudo.contains("tags:\n  - log\n  - claude\n  - subagente\n  - sessao/ativo"));
    assert!(conteudo.contains("up: \"[[Nota Principal de Log]]\""));
    assert!(conteudo.contains("sessao: agent-sub123"));
    assert!(conteudo.contains("sessao_pai: \"sess-principal-999\""));
    assert!(conteudo.contains("subagente_tipo: \"Explore\""));

    let prompt_truncado = truncar_prompt_subagente(&"a".repeat(2000));
    assert_eq!(prompt_truncado.chars().count(), 1501);
    assert!(prompt_truncado.ends_with('…'));

    let com_lista = adicionar_a_lista(&conteudo, "forks", "Fork - Teste");
    assert!(com_lista.contains("forks:\n  - \"[[Fork - Teste]]\""));
}

#[test]
fn append_nao_altera_texto_antigo() {
    let cab = CabecalhoNota {
        agente: Agente::Claude,
        tags_extras: vec![],
        up: vec!["Memória Claude".to_string()],
        sessao: "sess-1".to_string(),
        props_extras: vec![],
        jsonl: None,
        jsonl_caminho: None,
        projeto: None,
        branches: vec![],
        tickets: vec![],
        prs: vec![],
        projetos_citados: vec![],
        subagentes: vec![],
        forks: vec![],
    };
    let e1 = EntradaNota {
        carimbo: "21/10/2026 - 12:00".to_string(),
        titulo: "Primeiro".to_string(),
        solicitacao: "Primeiro pedido".to_string(),
        resposta: "Primeira resposta.".to_string(),
    };
    let nota_inicial = montar_nota("Título Teste", &cab, &[], std::slice::from_ref(&e1));

    let e2 = EntradaNota {
        carimbo: "21/10/2026 - 12:05".to_string(),
        titulo: "Segundo".to_string(),
        solicitacao: "Segundo pedido".to_string(),
        resposta: "Segunda resposta.".to_string(),
    };

    let (atualizada, adicionadas) = acrescentar_entradas(&nota_inicial, &[e1, e2]);
    assert_eq!(adicionadas, 1);
    assert!(atualizada.contains("## 21/10/2026 - 12:00 - Primeiro\n\n**Solicitação:** Primeiro pedido\n\n**Resposta:** Primeira resposta."));
    assert!(atualizada.contains("## 21/10/2026 - 12:05 - Segundo\n\n**Solicitação:** Segundo pedido\n\n**Resposta:** Segunda resposta."));
    assert!(
        atualizada.contains("- [[#21/10/2026 - 12:00 - Primeiro|21/10/2026 - 12:00 - Primeiro]]")
    );
    assert!(atualizada.contains("- [[#21/10/2026 - 12:05 - Segundo|21/10/2026 - 12:05 - Segundo]]"));
}

#[test]
fn append_idempotente() {
    let cab = CabecalhoNota {
        agente: Agente::Claude,
        tags_extras: vec![],
        up: vec!["Memória Claude".to_string()],
        sessao: "sess-1".to_string(),
        props_extras: vec![],
        jsonl: None,
        jsonl_caminho: None,
        projeto: None,
        branches: vec![],
        tickets: vec![],
        prs: vec![],
        projetos_citados: vec![],
        subagentes: vec![],
        forks: vec![],
    };
    let e1 = EntradaNota {
        carimbo: "21/10/2026 - 12:00".to_string(),
        titulo: "Primeiro".to_string(),
        solicitacao: "Primeiro pedido".to_string(),
        resposta: "Primeira resposta.".to_string(),
    };
    let nota = montar_nota("Título Teste", &cab, &[], std::slice::from_ref(&e1));

    let (res1, add1) = acrescentar_entradas(&nota, std::slice::from_ref(&e1));
    assert_eq!(add1, 0);
    assert_eq!(res1, nota);
}

#[test]
fn append_por_posicao_com_fuso_diferente() {
    let cab = CabecalhoNota {
        agente: Agente::Claude,
        tags_extras: vec![],
        up: vec!["Memória Claude".to_string()],
        sessao: "sess-1".to_string(),
        props_extras: vec![],
        jsonl: None,
        jsonl_caminho: None,
        projeto: None,
        branches: vec![],
        tickets: vec![],
        prs: vec![],
        projetos_citados: vec![],
        subagentes: vec![],
        forks: vec![],
    };
    let e1 = EntradaNota {
        carimbo: "21/10/2026 - 12:00".to_string(),
        titulo: "Primeiro".to_string(),
        solicitacao: "Primeiro pedido".to_string(),
        resposta: "Primeira resposta.".to_string(),
    };
    let nota_inicial = montar_nota("Título", &cab, &[], &[e1]);

    // Troca o fuso: o primeiro turno agora teria carimbo "21/10/2026 - 13:00"
    let e1_fuso_novo = EntradaNota {
        carimbo: "21/10/2026 - 13:00".to_string(),
        titulo: "Primeiro".to_string(),
        solicitacao: "Primeiro pedido".to_string(),
        resposta: "Primeira resposta.".to_string(),
    };
    let e2_fuso_novo = EntradaNota {
        carimbo: "21/10/2026 - 13:05".to_string(),
        titulo: "Segundo".to_string(),
        solicitacao: "Segundo pedido".to_string(),
        resposta: "Segunda resposta.".to_string(),
    };

    let (atualizada, adicionadas) =
        acrescentar_entradas(&nota_inicial, &[e1_fuso_novo, e2_fuso_novo]);
    assert_eq!(adicionadas, 1);
    // Preserva o carimbo antigo da primeira entrada
    assert!(atualizada.contains("## 21/10/2026 - 12:00 - Primeiro"));
    assert!(atualizada.contains("## 21/10/2026 - 13:05 - Segundo"));
}

#[test]
fn dois_sim_no_mesmo_minuto() {
    let cab = CabecalhoNota {
        agente: Agente::Claude,
        tags_extras: vec![],
        up: vec!["Memória Claude".to_string()],
        sessao: "sess-1".to_string(),
        props_extras: vec![],
        jsonl: None,
        jsonl_caminho: None,
        projeto: None,
        branches: vec![],
        tickets: vec![],
        prs: vec![],
        projetos_citados: vec![],
        subagentes: vec![],
        forks: vec![],
    };
    let e1 = EntradaNota {
        carimbo: "21/10/2026 - 12:00".to_string(),
        titulo: "Solicitação do usuário".to_string(),
        solicitacao: "sim".to_string(),
        resposta: "Primeira confirmação feita.".to_string(),
    };
    let e2 = EntradaNota {
        carimbo: "21/10/2026 - 12:00".to_string(),
        titulo: "Solicitação do usuário".to_string(),
        solicitacao: "sim".to_string(),
        resposta: "Segunda confirmação feita.".to_string(),
    };

    let nota = montar_nota("Título", &cab, &[], &[e1, e2]);
    assert!(nota.contains("Primeira confirmação feita."));
    assert!(nota.contains("Segunda confirmação feita."));
    let ocorrencias_sim = nota.matches("**Solicitação:** sim").count();
    assert_eq!(ocorrencias_sim, 2);
}

#[test]
fn continuacao_da_resposta() {
    let cab = CabecalhoNota {
        agente: Agente::Claude,
        tags_extras: vec![],
        up: vec!["Memória Claude".to_string()],
        sessao: "sess-1".to_string(),
        props_extras: vec![],
        jsonl: None,
        jsonl_caminho: None,
        projeto: None,
        branches: vec![],
        tickets: vec![],
        prs: vec![],
        projetos_citados: vec![],
        subagentes: vec![],
        forks: vec![],
    };
    let e1 = EntradaNota {
        carimbo: "21/10/2026 - 12:00".to_string(),
        titulo: "Subagente".to_string(),
        solicitacao: "Roda subagente".to_string(),
        resposta: "Iniciei o subagente.".to_string(),
    };
    let nota = montar_nota("Título", &cab, &[], &[e1]);

    // O assistente concluiu o turno adicionando mais texto
    let e1_expandido = EntradaNota {
        carimbo: "21/10/2026 - 12:00".to_string(),
        titulo: "Subagente".to_string(),
        solicitacao: "Roda subagente".to_string(),
        resposta: "Iniciei o subagente.\n\nO subagente concluiu com sucesso.".to_string(),
    };

    let (atualizada, adicionados) = acrescentar_entradas(&nota, &[e1_expandido]);
    assert_eq!(adicionados, 1);
    assert!(atualizada.contains("**Resposta:** Iniciei o subagente."));
    assert!(atualizada.contains("**Resposta (continuação):** O subagente concluiu com sucesso."));
}

#[test]
fn fatos_sem_duplicar() {
    let cab = CabecalhoNota {
        agente: Agente::Claude,
        tags_extras: vec![],
        up: vec!["Memória Claude".to_string()],
        sessao: "sess-1".to_string(),
        props_extras: vec![],
        jsonl: None,
        jsonl_caminho: None,
        projeto: None,
        branches: vec![],
        tickets: vec![],
        prs: vec![],
        projetos_citados: vec![],
        subagentes: vec![],
        forks: vec![],
    };
    let e1 = EntradaNota {
        carimbo: "21/10/2026 - 12:00".to_string(),
        titulo: "Turno".to_string(),
        solicitacao: "Pedido".to_string(),
        resposta: "Resposta.".to_string(),
    };
    let nota = montar_nota("Título", &cab, &[], &[e1]);

    let (c1, add1) = adicionar_fatos(&nota, &["[05/11/2026 14:30] Definido uso de RRF"]);
    assert_eq!(add1, 1);
    assert!(c1.contains(
        "## Decisões e Fatos da Sessão\n- [05/11/2026 14:30] Definido uso de RRF\n\n---"
    ));

    // Adiciona o mesmo fato e um novo
    let (c2, add2) = adicionar_fatos(
        &c1,
        &[
            "[05/11/2026 14:30] Definido uso de RRF",
            "[05/11/2026 15:00] Arquitetura aprovada",
        ],
    );
    assert_eq!(add2, 1);
    assert!(c2.contains("- [05/11/2026 15:00] Arquitetura aprovada"));

    // Repetir sem novidades
    let (_, add3) = adicionar_fatos(&c2, &["[05/11/2026 15:00] Arquitetura aprovada"]);
    assert_eq!(add3, 0);
}

#[test]
fn nome_de_arquivo_e_colisao() {
    let t = Utc.with_ymd_and_hms(2026, 10, 21, 15, 0, 0).unwrap();
    assert_eq!(carimbo_entrada(t, Some(-180)), "21/10/2026 - 12:00");
    assert_eq!(carimbo_arquivo(t, Some(-180)), "21-10-2026 - 12h00");
    let nome = nome_arquivo(t, "Título: Com/Barras*e?Asas", Some(-180));
    assert_eq!(nome, "21-10-2026 - 12h00 - Título ComBarraseAsas.md");

    let pasta = Path::new("C:/vault/logs");
    let mut arquivos_existentes = HashSet::new();

    let unico1 = caminho_unico(pasta, &nome, "bbbb9999-3333", &|p| {
        arquivos_existentes.contains(p)
    });
    assert_eq!(
        unico1,
        pasta.join("21-10-2026 - 12h00 - Título ComBarraseAsas.md")
    );
    arquivos_existentes.insert(unico1);

    // Segunda sessão com mesmo timestamp e título
    let unico2 = caminho_unico(pasta, &nome, "bbbb9999-3333", &|p| {
        arquivos_existentes.contains(p)
    });
    assert_eq!(
        unico2,
        pasta.join("21-10-2026 - 12h00 - Título ComBarraseAsas (bbbb99).md")
    );
    arquivos_existentes.insert(unico2);

    // Terceira colisão (com mesmo sufixo curto)
    let unico3 = caminho_unico(pasta, &nome, "bbbb9999-3333", &|p| {
        arquivos_existentes.contains(p)
    });
    assert_eq!(
        unico3,
        pasta.join("21-10-2026 - 12h00 - Título ComBarraseAsas (bbbb9999-3333).md")
    );
    arquivos_existentes.insert(unico3);

    // Quarta colisão
    let unico4 = caminho_unico(pasta, &nome, "bbbb9999-3333", &|p| {
        arquivos_existentes.contains(p)
    });
    assert_eq!(
        unico4,
        pasta.join("21-10-2026 - 12h00 - Título ComBarraseAsas (bbbb99-2).md")
    );
}

#[test]
fn rename_preserva_carimbo() {
    let nota = r#"---
tags:
  - log
  - claude
---
# Título Antigo

## Sumário
- [[#21/10/2026 - 12:00 - Primeiro|21/10/2026 - 12:00 - Primeiro]]

---

## 21/10/2026 - 12:00 - Primeiro

**Solicitação:** Pedido

**Resposta:** Feito.
"#;

    let renomeada = renomear_titulo(nota, "Título Novo e Melhor");
    assert!(renomeada
        .starts_with("---\ntags:\n  - log\n  - claude\n---\n# Título Novo e Melhor\n\n## Sumário"));
    assert!(renomeada.contains("## 21/10/2026 - 12:00 - Primeiro"));
}

#[test]
fn rename_com_cifrao_literal() {
    let nota = "# Título Original\n\nCorpo da nota.";
    let renomeada = renomear_titulo(nota, "Custo $& e $1 no título");
    assert_eq!(renomeada, "# Custo $& e $1 no título\n\nCorpo da nota.");
}
