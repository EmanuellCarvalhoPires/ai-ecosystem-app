//! Testes de integração para sintaxe `{{Grupo.campo}}`, filtros, resolução,
//! metadados para IA e tool MCP nativa `list_groups`.

use std::time::Duration;

use ai_ecosystem_core::compartilhado::ServicosCompartilhados;
use ai_ecosystem_core::cripto::Chave;
use ai_ecosystem_core::nativos::{ContextoModulo, FabricaModulo};
use ai_ecosystem_vault::agrupamentos::{
    Agrupamento, CampoAgrupamento, NovoAgrupamento, NovoCampoAgrupamento, Sensibilidade,
};
use ai_ecosystem_vault::modelo::{TipoValor, ValorSecreto};
use ai_ecosystem_vault::servico::{AlcaSegredos, FabricaSegredos};
use ai_ecosystem_vault::sintaxe::{
    encontrar_referencias, formato_do_campo, metadados_para_ia, resolver_referencias,
    todos_filtros, validar_referencias, ErroReferencia, Filtro,
};
use ai_ecosystem_vault::tools::{chamar_listar_agrupamentos, definicoes_nativas};
use serde_json::{json, Value};
use tempfile::TempDir;

fn campo(
    chave: &str,
    rotulo: &str,
    tipo_valor: TipoValor,
    sensibilidade: Sensibilidade,
    valor: &str,
    descricao: &str,
) -> CampoAgrupamento {
    CampoAgrupamento {
        chave: chave.to_string(),
        rotulo: rotulo.to_string(),
        tipo_valor,
        sensibilidade,
        valor: ValorSecreto::novo(valor),
        descricao: descricao.to_string(),
    }
}

fn agrupamentos_exemplo() -> Vec<Agrupamento> {
    vec![
        Agrupamento {
            id: "ag-empresa-1".to_string(),
            nome: "Empresa_Acme".to_string(),
            tipo_id: "empresa".to_string(),
            descricao: "Cadastro da Acme".to_string(),
            campos: vec![
                campo(
                    "razao_social",
                    "Razão social",
                    TipoValor::Texto,
                    Sensibilidade::Visivel,
                    "Acme Tecnologia Ltda.",
                    "Razão social oficial",
                ),
                campo(
                    "cnpj",
                    "CNPJ",
                    TipoValor::Texto,
                    Sensibilidade::DadoPessoal,
                    "12.345.678/0001-99",
                    "CNPJ da matriz",
                ),
                campo(
                    "email",
                    "E-mail",
                    TipoValor::Email,
                    Sensibilidade::DadoPessoal,
                    "contato@acme.invalid",
                    "E-mail principal",
                ),
                campo(
                    "socios",
                    "Sócios",
                    TipoValor::Texto,
                    Sensibilidade::Visivel,
                    "  Ana Silva ; Bruno Costa \n Carla Dias , , ; ",
                    "Lista de sócios",
                ),
                campo(
                    "inscricao_vazia",
                    "Inscrição estadual",
                    TipoValor::Texto,
                    Sensibilidade::Visivel,
                    "",
                    "Campo opcional vazio",
                ),
                campo(
                    "somente_espacos",
                    "Observação",
                    TipoValor::Texto,
                    Sensibilidade::Visivel,
                    "   \t  ",
                    "Campo com espaços",
                ),
            ],
            criado_em: "2026-11-19T00:00:00.000Z".to_string(),
            atualizado_em: "2026-11-19T00:00:00.000Z".to_string(),
        },
        Agrupamento {
            id: "ag-cred-1".to_string(),
            nome: "Api_Pagamentos".to_string(),
            tipo_id: "credencial_api".to_string(),
            descricao: "Credencial de pagamentos".to_string(),
            campos: vec![
                campo(
                    "url_base",
                    "URL base",
                    TipoValor::Url,
                    Sensibilidade::Visivel,
                    "https://api.pagamentos.invalid/v1",
                    "URL base da API",
                ),
                campo(
                    "chave_privada",
                    "Chave privada",
                    TipoValor::Senha,
                    Sensibilidade::Token,
                    "tok_pagamentos_ultra_secreto_987654",
                    "Token de assinatura",
                ),
            ],
            criado_em: "2026-11-19T00:00:00.000Z".to_string(),
            atualizado_em: "2026-11-19T00:00:00.000Z".to_string(),
        },
    ]
}

#[test]
fn parser_encontra_referencias_com_espacos_filtros_e_coexiste_com_placeholders_de_segredo() {
    let texto = concat!(
        "Atenção: {{secret:API_KEY}} e {{ basic : JIRA_CREDS }} e {{bearer:GH_TOK}} e {{value:CFG}} ",
        "e {{secret:CRED.user}} devem ser ignorados.\n",
        "Empresa: {{Empresa_Acme.razao_social}}\n",
        "CNPJ: {{  Empresa_Acme.cnpj  |  sem_pontuacao  }}\n",
        "Sócios: {{Empresa_Acme.socios|lista|maiusculo}} e {{ Empresa_Acme.socios | lista_itens | maiusculo }}\n",
        "Inválidos: {{sem_ponto}} {{123.abc}} {{Empresa_Acme.}} {{.cnpj}} {{Empresa_Acme.cnpj |}} {{Empresa_Acme . cnpj}}"
    );

    let refs = encontrar_referencias(texto);
    assert_eq!(refs.len(), 4);

    assert_eq!(refs[0].grupo, "Empresa_Acme");
    assert_eq!(refs[0].campo, "razao_social");
    assert!(refs[0].filtros.is_empty());
    assert_eq!(refs[0].bruto, "{{Empresa_Acme.razao_social}}");
    assert_eq!(&texto[refs[0].inicio..refs[0].fim], refs[0].bruto);

    assert_eq!(refs[1].grupo, "Empresa_Acme");
    assert_eq!(refs[1].campo, "cnpj");
    assert_eq!(refs[1].filtros, vec!["sem_pontuacao"]);
    assert_eq!(refs[1].bruto, "{{  Empresa_Acme.cnpj  |  sem_pontuacao  }}");
    assert_eq!(&texto[refs[1].inicio..refs[1].fim], refs[1].bruto);

    assert_eq!(refs[2].grupo, "Empresa_Acme");
    assert_eq!(refs[2].campo, "socios");
    assert_eq!(refs[2].filtros, vec!["lista", "maiusculo"]);
    assert_eq!(&texto[refs[2].inicio..refs[2].fim], refs[2].bruto);

    assert_eq!(refs[3].grupo, "Empresa_Acme");
    assert_eq!(refs[3].campo, "socios");
    assert_eq!(refs[3].filtros, vec!["lista_itens", "maiusculo"]);
    assert_eq!(&texto[refs[3].inicio..refs[3].fim], refs[3].bruto);

    // Qualquer {{...}} com ':' é ignorado mesmo se parecer conter ponto.
    let com_dois_pontos = "{{custom:Empresa_Acme.cnpj}} {{outra_coisa:A.b | maiusculo}}";
    assert!(encontrar_referencias(com_dois_pontos).is_empty());
}

#[test]
fn parser_e_resolucao_aceitam_a_forma_group_de_tres_niveis() {
    let texto = "A={{group:Empresa_Acme:razao_social}} B={{ GROUP : Empresa_Acme : socios | lista | maiusculo }} C={{Empresa_Acme.razao_social}} D={{group:Empresa_Acme}} E={{secret:X}}";
    let refs = encontrar_referencias(texto);
    assert_eq!(refs.len(), 3);
    assert_eq!(refs[0].bruto, "{{group:Empresa_Acme:razao_social}}");
    assert_eq!(refs[0].grupo, "Empresa_Acme");
    assert_eq!(refs[0].campo, "razao_social");
    assert_eq!(refs[1].campo, "socios");
    assert_eq!(refs[1].filtros, vec!["lista", "maiusculo"]);
    assert_eq!(refs[2].bruto, "{{Empresa_Acme.razao_social}}");
    assert!(refs[0].inicio < refs[1].inicio && refs[1].inicio < refs[2].inicio);

    let grupos = agrupamentos_exemplo();
    let res = resolver_referencias(
        "{{group:Empresa_Acme:razao_social}} | {{group:Empresa_Acme:socios | lista | maiusculo}} | {{group:Nao_Existe:x}}",
        &grupos,
    );
    assert_eq!(
        res.texto.as_str(),
        "Acme Tecnologia Ltda. | ANA SILVA, BRUNO COSTA, CARLA DIAS | {{group:Nao_Existe:x}}"
    );
    assert_eq!(
        res.erros,
        vec![ErroReferencia::GrupoNaoEncontrado {
            grupo: "Nao_Existe".to_string()
        }]
    );
}

#[test]
fn parser_limita_grupo_e_campo_a_64_caracteres() {
    let id64 = format!("G{}", "a".repeat(63));
    let id65 = format!("G{}", "a".repeat(64));
    let id70 = format!("G{}", "a".repeat(69));
    assert_eq!(id64.len(), 64);
    assert_eq!(id65.len(), 65);

    // Limite exato de 64 caracteres em grupo e campo é aceito.
    let limite = format!("{{{{{id64}.{id64}}}}}");
    let refs = encontrar_referencias(&limite);
    assert_eq!(refs.len(), 1);
    assert_eq!(refs[0].grupo, id64);
    assert_eq!(refs[0].campo, id64);

    // Grupo ou campo com 65+ caracteres não é reconhecido.
    for texto in [
        format!("{{{{{id65}.campo}}}}"),
        format!("{{{{{id70}.campo | maiusculo}}}}"),
        format!("{{{{Grupo.{id65}}}}}"),
        format!("{{{{ Grupo.{id70} | lista }}}}"),
    ] {
        assert!(
            encontrar_referencias(&texto).is_empty(),
            "identificador longo não deveria ser reconhecido: {texto}"
        );
    }
}

#[test]
fn filtros_individuais_encadeamento_e_catalogo_todos_filtros() {
    assert_eq!(
        Filtro::SemPontuacao.aplicar("12.345.678/0001-99"),
        "12345678000199"
    );
    assert_eq!(
        Filtro::SemPontuacao.aplicar("(11) 99888-7766"),
        "11998887766"
    );
    assert_eq!(
        Filtro::SemPontuacao.aplicar("São Paulo - SP!"),
        "SãoPauloSP"
    );

    assert_eq!(
        Filtro::Maiusculo.aplicar("Razão Social Ltda."),
        "RAZÃO SOCIAL LTDA."
    );

    assert_eq!(
        Filtro::Lista.aplicar("  um ; dois \n três , , ; quatro  "),
        "um, dois, três, quatro"
    );
    assert_eq!(Filtro::Lista.aplicar(" , ; \n "), "");

    assert_eq!(
        Filtro::ListaItens.aplicar("  alfa ; beta \n gama , "),
        "- alfa\n- beta\n- gama"
    );
    assert_eq!(Filtro::ListaItens.aplicar(" ; \n "), "");

    assert_eq!(Filtro::de_nome("sem_pontuacao"), Some(Filtro::SemPontuacao));
    assert_eq!(Filtro::de_nome("maiusculo"), Some(Filtro::Maiusculo));
    assert_eq!(Filtro::de_nome("lista"), Some(Filtro::Lista));
    assert_eq!(Filtro::de_nome("lista_itens"), Some(Filtro::ListaItens));
    assert_eq!(Filtro::de_nome("inexistente"), None);

    let catalogo = todos_filtros();
    assert_eq!(catalogo.len(), 4);
    let nomes: Vec<&str> = catalogo.iter().map(|f| f.nome).collect();
    assert_eq!(
        nomes,
        vec!["sem_pontuacao", "maiusculo", "lista", "lista_itens"]
    );
    for info in &catalogo {
        assert!(!info.descricao.trim().is_empty());
        assert!(info.exemplo.contains(info.nome));
    }

    // Encadeamento na resolução: lista -> maiusculo e maiusculo -> lista_itens
    let grupos = agrupamentos_exemplo();
    let res = resolver_referencias(
        "A={{Empresa_Acme.socios | lista | maiusculo}}\nB=\n{{Empresa_Acme.socios | maiusculo | lista_itens}}",
        &grupos,
    );
    assert!(res.erros.is_empty());
    assert_eq!(
        res.texto.as_str(),
        "A=ANA SILVA, BRUNO COSTA, CARLA DIAS\nB=\n- ANA SILVA\n- BRUNO COSTA\n- CARLA DIAS"
    );
}

#[test]
fn resolver_referencias_sucesso_chaves_usadas_coexistencia_e_quatro_erros() {
    let grupos = agrupamentos_exemplo();

    // 1. Sucesso + coexistência + deduplicação de chaves_usadas preservando ordem.
    let entrada_ok = "Auth: {{secret:API_KEY}} | {{Empresa_Acme.razao_social}} | CNPJ={{ Empresa_Acme.cnpj | sem_pontuacao }} | Repetida={{Empresa_Acme.razao_social | maiusculo}} | Key={{Api_Pagamentos.chave_privada}}";
    let res_ok = resolver_referencias(entrada_ok, &grupos);
    assert!(res_ok.erros.is_empty());
    assert_eq!(
        res_ok.texto.as_str(),
        "Auth: {{secret:API_KEY}} | Acme Tecnologia Ltda. | CNPJ=12345678000199 | Repetida=ACME TECNOLOGIA LTDA. | Key=tok_pagamentos_ultra_secreto_987654"
    );
    assert_eq!(
        res_ok.chaves_usadas,
        vec![
            "Empresa_Acme.razao_social".to_string(),
            "Empresa_Acme.cnpj".to_string(),
            "Api_Pagamentos.chave_privada".to_string(),
        ]
    );
    assert!(validar_referencias(entrada_ok, &grupos).is_empty());

    // 2. Todos os 4 erros de ErroReferencia + preservação de referências inválidas.
    let entrada_erros = concat!(
        "ok={{Empresa_Acme.razao_social}} ",
        "e1={{Grupo_Inexistente.campo}} ",
        "e2={{Empresa_Acme.campo_inexistente}} ",
        "e3={{Empresa_Acme.inscricao_vazia}} ",
        "e4={{Empresa_Acme.somente_espacos}} ",
        "e5={{Empresa_Acme.razao_social | filtro_desconhecido}}"
    );
    let res_err = resolver_referencias(entrada_erros, &grupos);
    assert_eq!(res_err.chaves_usadas, vec!["Empresa_Acme.razao_social"]);
    assert_eq!(
        res_err.texto.as_str(),
        concat!(
            "ok=Acme Tecnologia Ltda. ",
            "e1={{Grupo_Inexistente.campo}} ",
            "e2={{Empresa_Acme.campo_inexistente}} ",
            "e3={{Empresa_Acme.inscricao_vazia}} ",
            "e4={{Empresa_Acme.somente_espacos}} ",
            "e5={{Empresa_Acme.razao_social | filtro_desconhecido}}"
        )
    );

    assert_eq!(res_err.erros.len(), 5);
    assert!(matches!(
        &res_err.erros[0],
        ErroReferencia::GrupoNaoEncontrado { grupo } if grupo == "Grupo_Inexistente"
    ));
    assert!(matches!(
        &res_err.erros[1],
        ErroReferencia::CampoNaoEncontrado { grupo, campo }
            if grupo == "Empresa_Acme" && campo == "campo_inexistente"
    ));
    assert!(matches!(
        &res_err.erros[2],
        ErroReferencia::CampoVazio { grupo, campo }
            if grupo == "Empresa_Acme" && campo == "inscricao_vazia"
    ));
    assert!(matches!(
        &res_err.erros[3],
        ErroReferencia::CampoVazio { grupo, campo }
            if grupo == "Empresa_Acme" && campo == "somente_espacos"
    ));
    assert!(matches!(
        &res_err.erros[4],
        ErroReferencia::FiltroDesconhecido { referencia, filtro }
            if referencia == "Empresa_Acme.razao_social" && filtro == "filtro_desconhecido"
    ));

    // Display em português para todos os erros e igualdade com validar_referencias.
    assert!(res_err.erros[0].to_string().contains("não encontrado"));
    assert!(res_err.erros[1].to_string().contains("não encontrado"));
    assert!(res_err.erros[2].to_string().contains("vazio"));
    assert!(res_err.erros[4].to_string().contains("desconhecido"));
    assert_eq!(validar_referencias(entrada_erros, &grupos), res_err.erros);
}

#[test]
fn formato_do_campo_e_list_groups_respeitam_privacidade_filtros_e_validacao_args() {
    assert_eq!(
        formato_do_campo("cnpj", TipoValor::Texto),
        "CNPJ (00.000.000/0000-00)"
    );
    assert_eq!(
        formato_do_campo("cnpj_matriz", TipoValor::Texto),
        "CNPJ (00.000.000/0000-00)"
    );
    assert_eq!(
        formato_do_campo("cpf", TipoValor::Texto),
        "CPF (000.000.000-00)"
    );
    assert_eq!(
        formato_do_campo("cpf_socio", TipoValor::Texto),
        "CPF (000.000.000-00)"
    );
    assert_eq!(formato_do_campo("telefone", TipoValor::Texto), "telefone");
    assert_eq!(
        formato_do_campo("celular_comercial", TipoValor::Texto),
        "telefone"
    );
    assert_eq!(formato_do_campo("cep", TipoValor::Texto), "texto");
    assert_eq!(formato_do_campo("email", TipoValor::Email), "e-mail");
    assert_eq!(formato_do_campo("url_base", TipoValor::Url), "URL");
    assert_eq!(formato_do_campo("auth_json", TipoValor::Json), "JSON");
    assert_eq!(formato_do_campo("porta", TipoValor::Numero), "número");
    assert_eq!(formato_do_campo("segredo", TipoValor::Senha), "secreto");
    assert_eq!(formato_do_campo("razao_social", TipoValor::Texto), "texto");

    let grupos = agrupamentos_exemplo();

    // 1. Sem filtro ({}) -> lista todos os agrupamentos sem vazar Token nem DadoPessoal.
    let resp_todos = chamar_listar_agrupamentos(&grupos, &json!({}));
    assert_eq!(resp_todos["isError"], json!(false));
    assert_eq!(resp_todos["structuredContent"]["ok"], json!(true));
    // filters ausente equivale a true: inclui os 4 filtros.
    assert_eq!(
        resp_todos["structuredContent"]["filters"]
            .as_array()
            .unwrap()
            .len(),
        4
    );
    // Somente filters: false omite os filtros.
    let resp_sem_filtros = chamar_listar_agrupamentos(&grupos, &json!({ "filters": false }));
    assert_eq!(resp_sem_filtros["isError"], json!(false));
    assert!(resp_sem_filtros["structuredContent"]
        .get("filters")
        .is_none());

    let texto_json = resp_todos["content"][0]["text"].as_str().unwrap();
    for valor_sensivel in [
        "12.345.678/0001-99",
        "contato@acme.invalid",
        "tok_pagamentos_ultra_secreto_987654",
    ] {
        assert!(
            !texto_json.contains(valor_sensivel),
            "valor sensível vazou na resposta de list_groups: {valor_sensivel}"
        );
    }
    let structured_str = serde_json::to_string(&resp_todos["structuredContent"]).unwrap();
    assert!(!structured_str.contains("12.345.678/0001-99"));
    assert!(!structured_str.contains("contato@acme.invalid"));
    assert!(!structured_str.contains("tok_pagamentos_ultra_secreto_987654"));

    let lista = resp_todos["structuredContent"]["groups"]
        .as_array()
        .unwrap();
    assert_eq!(lista.len(), 2);

    let emp_campos = lista[0]["campos"].as_array().unwrap();
    let razao = emp_campos
        .iter()
        .find(|c| c["chave"] == "razao_social")
        .unwrap();
    assert_eq!(razao["rotulo"], json!("Razão social"));
    assert_eq!(razao["tipo"], json!("texto"));
    assert_eq!(razao["formato"], json!("texto"));
    assert_eq!(razao["sensibilidade"], json!("visivel"));
    assert_eq!(razao["descricao"], json!("Razão social oficial"));
    assert_eq!(razao["preenchido"], json!(true));
    assert_eq!(
        razao["referencia"],
        json!("{{group:Empresa_Acme:razao_social}}")
    );
    assert_eq!(razao["valor_visivel"], json!("Acme Tecnologia Ltda."));

    let cnpj = emp_campos.iter().find(|c| c["chave"] == "cnpj").unwrap();
    assert_eq!(cnpj["formato"], json!("CNPJ (00.000.000/0000-00)"));
    assert_eq!(cnpj["sensibilidade"], json!("dado_pessoal"));
    assert_eq!(cnpj["preenchido"], json!(true));
    assert_eq!(cnpj["referencia"], json!("{{group:Empresa_Acme:cnpj}}"));
    assert!(cnpj.as_object().unwrap().get("valor_visivel").is_none());

    let vazia = emp_campos
        .iter()
        .find(|c| c["chave"] == "inscricao_vazia")
        .unwrap();
    assert_eq!(vazia["preenchido"], json!(false));
    assert!(vazia.as_object().unwrap().get("valor_visivel").is_none());

    // Campo só com espaços usa o mesmo critério de CampoVazio: não preenchido e sem valor_visivel.
    let espacos = emp_campos
        .iter()
        .find(|c| c["chave"] == "somente_espacos")
        .unwrap();
    assert_eq!(espacos["preenchido"], json!(false));
    assert!(espacos.as_object().unwrap().get("valor_visivel").is_none());

    let cred_campos = lista[1]["campos"].as_array().unwrap();
    let tok = cred_campos
        .iter()
        .find(|c| c["chave"] == "chave_privada")
        .unwrap();
    assert_eq!(tok["sensibilidade"], json!("token"));
    assert_eq!(tok["preenchido"], json!(true));
    assert_eq!(
        tok["referencia"],
        json!("{{group:Api_Pagamentos:chave_privada}}")
    );
    assert!(tok.as_object().unwrap().get("valor_visivel").is_none());

    // 2. Com filters: true e group existente (case-insensitive).
    let resp_filtrado = chamar_listar_agrupamentos(
        &grupos,
        &json!({ "group": "api_pagamentos", "filters": true }),
    );
    assert_eq!(resp_filtrado["isError"], json!(false));
    let filtrados = resp_filtrado["structuredContent"]["groups"]
        .as_array()
        .unwrap();
    assert_eq!(filtrados.len(), 1);
    assert_eq!(filtrados[0]["nome"], json!("Api_Pagamentos"));
    let filtros_resp = resp_filtrado["structuredContent"]["filters"]
        .as_array()
        .unwrap();
    assert_eq!(filtros_resp.len(), 4);

    // 3. Filtro por group inexistente devolve ok: false com erro claro.
    let resp_vazio = chamar_listar_agrupamentos(&grupos, &json!({ "group": "NaoExiste" }));
    assert_eq!(resp_vazio["isError"], json!(true));
    assert_eq!(resp_vazio["structuredContent"]["ok"], json!(false));
    let msg_vazio = resp_vazio["structuredContent"]["error"]["message"]
        .as_str()
        .unwrap();
    assert!(msg_vazio.contains("\"NaoExiste\""));
    assert!(msg_vazio.contains("não encontrado"));

    // 4. Null é tratado como objeto vazio.
    let resp_null = chamar_listar_agrupamentos(&grupos, &Value::Null);
    assert_eq!(resp_null["isError"], json!(false));
    assert_eq!(
        resp_null["structuredContent"]["groups"]
            .as_array()
            .unwrap()
            .len(),
        2
    );

    // 5. Argumentos inválidos retornam erro MCP invalid_argument.
    for invalido in [
        json!(123),
        json!(["Empresa_Acme"]),
        json!({ "extra": true }),
        json!({ "group": 42 }),
        json!({ "filters": "sim" }),
    ] {
        let resp_err = chamar_listar_agrupamentos(&grupos, &invalido);
        assert_eq!(resp_err["isError"], json!(true), "args={invalido}");
        assert_eq!(
            resp_err["structuredContent"]["error"]["code"],
            json!("invalid_argument"),
            "args={invalido}"
        );
    }

    // metadados_para_ia também funciona diretamente com None.
    assert_eq!(metadados_para_ia(&grupos, None).len(), 2);
}

#[tokio::test]
async fn servico_despacha_list_groups_aberto_e_recusa_quando_travado() {
    let defs = definicoes_nativas();
    assert_eq!(defs.len(), 7);
    let def_list_groups = defs
        .iter()
        .find(|d| d.id == "list_groups")
        .expect("list_groups deve estar em definicoes_nativas");
    assert_eq!(def_list_groups.categoria, "Segredos");
    assert_eq!(def_list_groups.efeito, "leitura");
    assert_eq!(def_list_groups.exposicao, "indice");
    let schema = def_list_groups.schema.as_ref().unwrap();
    assert_eq!(schema["additionalProperties"], json!(false));
    assert_eq!(schema["properties"]["group"]["type"], json!("string"));
    assert_eq!(schema["properties"]["filters"]["type"], json!("boolean"));

    let cofre = TempDir::new().unwrap();
    let dados = TempDir::new().unwrap();
    let alca = AlcaSegredos::nova();
    let fabrica = FabricaSegredos { alca: alca.clone() };
    let ctx = ContextoModulo {
        pasta_cofre: cofre.path().to_path_buf(),
        pasta_dados: dados.path().to_path_buf(),
        pastas_projeto: vec![],
        limite_resposta: 50_000,
        chave: Some(Chave::de_bytes([42u8; 32])),
        aprovacoes: None,
        espera_aprovacao: Duration::from_secs(5),
        servicos: ServicosCompartilhados::novo(),
    };

    let modulo = fabrica.abrir(&ctx).unwrap();
    let servico = alca.servico().unwrap();
    servico
        .criar_agrupamento(NovoAgrupamento {
            nome: "Cliente_Beta".to_string(),
            tipo_id: "empresa".to_string(),
            descricao: "Cliente teste".to_string(),
            campos: vec![
                NovoCampoAgrupamento {
                    chave: "razao_social".to_string(),
                    rotulo: "Razão social".to_string(),
                    tipo_valor: TipoValor::Texto,
                    sensibilidade: Sensibilidade::Visivel,
                    valor: ValorSecreto::novo("Beta Sistemas Ltda"),
                    descricao: "Razão social".to_string(),
                },
                NovoCampoAgrupamento {
                    chave: "cnpj".to_string(),
                    rotulo: "CNPJ".to_string(),
                    tipo_valor: TipoValor::Texto,
                    sensibilidade: Sensibilidade::DadoPessoal,
                    valor: ValorSecreto::novo("98.765.432/0001-10"),
                    descricao: "CNPJ".to_string(),
                },
                NovoCampoAgrupamento {
                    chave: "segredo_api".to_string(),
                    rotulo: "Segredo API".to_string(),
                    tipo_valor: TipoValor::Senha,
                    sensibilidade: Sensibilidade::Token,
                    valor: ValorSecreto::novo("tok_beta_secreto_123456"),
                    descricao: "Chave secreta".to_string(),
                },
            ],
        })
        .unwrap();

    // Cofre aberto: list_groups funciona via ModuloNativo e nunca expõe Token/DadoPessoal.
    let resp_aberta = modulo
        .chamar("list_groups", json!({ "filters": true }))
        .await;
    assert_eq!(resp_aberta["isError"], json!(false));
    let txt_aberta = resp_aberta["content"][0]["text"].as_str().unwrap();
    assert!(txt_aberta.contains("Beta Sistemas Ltda"));
    assert!(!txt_aberta.contains("98.765.432/0001-10"));
    assert!(!txt_aberta.contains("tok_beta_secreto_123456"));
    assert_eq!(
        resp_aberta["structuredContent"]["groups"][0]["nome"],
        json!("Cliente_Beta")
    );
    assert_eq!(
        resp_aberta["structuredContent"]["filters"]
            .as_array()
            .unwrap()
            .len(),
        4
    );

    // Cofre travado: devolve erro MCP claro com vault_locked.
    fabrica.fechar();
    let resp_travada = modulo.chamar("list_groups", json!({})).await;
    assert_eq!(resp_travada["isError"], json!(true));
    assert_eq!(
        resp_travada["structuredContent"]["error"]["code"],
        json!("vault_locked")
    );
    let msg_travada = resp_travada["structuredContent"]["error"]["message"]
        .as_str()
        .unwrap();
    assert!(msg_travada.to_lowercase().contains("travado"));
    assert!(msg_travada.contains("Destrave os segredos no app"));
    assert!(!msg_travada.contains("tools de API"));
}
