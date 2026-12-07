//! Testes de integração para Agrupamentos, tipos predefinidos/personalizados,
//! retrocompatibilidade de `segredos.enc`, `Redator` e `ServicoSegredos`.

use std::fs;
use std::time::Duration;

use ai_ecosystem_core::compartilhado::ServicosCompartilhados;
use ai_ecosystem_core::cripto::{bytes_aleatorios, cifrar_bytes, derivar_chave, Chave};
use ai_ecosystem_core::nativos::{ContextoModulo, FabricaModulo};
use ai_ecosystem_vault::agrupamentos::{
    tipos_predefinidos, AgrupamentoResumo, AlteracaoAgrupamento, AlteracaoCampoAgrupamento,
    CampoAgrupamento, CampoTipo, NovoAgrupamento, NovoCampoAgrupamento, NovoTipoAgrupamento,
    Sensibilidade,
};
use ai_ecosystem_vault::cofre::CofreArquivo;
use ai_ecosystem_vault::erros::ErroSegredos;
use ai_ecosystem_vault::modelo::{TipoValor, ValorSecreto};
use ai_ecosystem_vault::redator::{Redator, MASCARA_INSPECTOR, MASCARA_PADRAO};
use ai_ecosystem_vault::servico::{AlcaSegredos, FabricaSegredos};
use base64::prelude::*;
use serde::Serialize;
use tempfile::tempdir;

fn campo_novo(
    chave: &str,
    rotulo: &str,
    tipo_valor: TipoValor,
    sensibilidade: Sensibilidade,
    valor: &str,
) -> NovoCampoAgrupamento {
    NovoCampoAgrupamento {
        chave: chave.to_string(),
        rotulo: rotulo.to_string(),
        tipo_valor,
        sensibilidade,
        valor: ValorSecreto::novo(valor),
        descricao: String::new(),
    }
}

fn campo_alteracao(
    chave: &str,
    rotulo: &str,
    tipo_valor: TipoValor,
    sensibilidade: Sensibilidade,
    valor: Option<&str>,
) -> AlteracaoCampoAgrupamento {
    AlteracaoCampoAgrupamento {
        chave: chave.to_string(),
        rotulo: rotulo.to_string(),
        tipo_valor,
        sensibilidade,
        valor: valor.map(ValorSecreto::novo),
        descricao: String::new(),
    }
}

#[test]
fn retrocompatibilidade_segredos_enc_sem_agrupamentos_ou_tipos() {
    #[derive(Serialize)]
    struct BlocoCifradoTeste {
        nonce: String,
        cifrado: String,
    }

    #[derive(Serialize)]
    struct BlocoRecuperacaoTeste {
        sal: String,
        nonce: String,
        cifrado: String,
    }

    #[derive(Serialize)]
    struct EnvelopeTeste {
        formato: String,
        versao: u32,
        dek_senha: BlocoCifradoTeste,
        recuperacao: BlocoRecuperacaoTeste,
        dados: BlocoCifradoTeste,
    }

    let dir = tempdir().unwrap();
    let chave_app = Chave::de_bytes([15u8; 32]);
    let dek = Chave::aleatoria();

    let (nonce_senha, cifrado_senha) = cifrar_bytes(
        &chave_app,
        dek.bytes(),
        b"ai-ecosystem-segredos:1:dek-senha",
    )
    .unwrap();

    let sal_rec = bytes_aleatorios(16);
    let chave_rec = derivar_chave("00001111222233334444555566667777", &sal_rec).unwrap();
    let (nonce_rec, cifrado_rec) = cifrar_bytes(
        &chave_rec,
        dek.bytes(),
        b"ai-ecosystem-segredos:1:dek-recuperacao",
    )
    .unwrap();

    // JSON no formato legado (sem as chaves `agrupamentos` e `tipos_agrupamento`)
    let json_legado = serde_json::json!({
        "segredos": [
            {
                "id": "id-legado-1",
                "nome": "TOKEN_LEGADO",
                "tipo": "token",
                "usuario": null,
                "valor": "valor-legado-super-secreto",
                "descricao": "segredo anterior",
                "hosts_permitidos": ["api.exemplo.com"],
                "qualquer_host": false,
                "acesso_total": false,
                "http_localhost": false,
                "posicao_url": false,
                "posicao_corpo": false,
                "aprovacao": "never",
                "criado_em": "2026-10-01T00:00:00.000Z",
                "atualizado_em": "2026-10-01T00:00:00.000Z",
                "usado_em": null
            }
        ],
        "valores": [
            {
                "id": "id-legado-2",
                "nome": "VALOR_LEGADO",
                "tipo": "texto",
                "valor": "conteudo-legado",
                "descricao": "valor anterior",
                "hosts_permitidos": [],
                "criado_por": null,
                "criado_em": "2026-10-01T00:00:00.000Z",
                "atualizado_em": "2026-10-01T00:00:00.000Z",
                "usado_em": null
            }
        ]
    });
    let dados_bytes = serde_json::to_vec(&json_legado).unwrap();
    let (nonce_dados, cifrado_dados) =
        cifrar_bytes(&dek, &dados_bytes, b"ai-ecosystem-segredos:1:dados").unwrap();

    let envelope = EnvelopeTeste {
        formato: "ai-ecosystem-segredos".to_string(),
        versao: 1,
        dek_senha: BlocoCifradoTeste {
            nonce: hex::encode(nonce_senha),
            cifrado: hex::encode(cifrado_senha),
        },
        recuperacao: BlocoRecuperacaoTeste {
            sal: hex::encode(sal_rec),
            nonce: hex::encode(nonce_rec),
            cifrado: hex::encode(cifrado_rec),
        },
        dados: BlocoCifradoTeste {
            nonce: hex::encode(nonce_dados),
            cifrado: hex::encode(cifrado_dados),
        },
    };
    fs::write(
        CofreArquivo::caminho_padrao(dir.path()),
        serde_json::to_vec_pretty(&envelope).unwrap(),
    )
    .unwrap();

    let mut cofre = CofreArquivo::abrir(dir.path(), &chave_app).unwrap();
    assert_eq!(cofre.segredos().len(), 1);
    assert_eq!(cofre.valores().len(), 1);
    assert_eq!(
        cofre.segredo("TOKEN_LEGADO").unwrap().valor.expor(),
        "valor-legado-super-secreto"
    );
    assert!(cofre.agrupamentos().is_empty());
    assert!(cofre.tipos_personalizados().is_empty());
    assert_eq!(cofre.listar_todos_tipos().len(), 4);

    // Criar agrupamento sobre o cofre legado persiste sem perder dados antigos
    cofre
        .criar_agrupamento(NovoAgrupamento {
            nome: "EMPRESA_LEGADA".to_string(),
            tipo_id: "empresa".to_string(),
            descricao: "Cadastro migrado".to_string(),
            campos: vec![campo_novo(
                "razao_social",
                "Razão social",
                TipoValor::Texto,
                Sensibilidade::Visivel,
                "Empresa Legada Ltda",
            )],
        })
        .unwrap();

    let reaberto = CofreArquivo::abrir(dir.path(), &chave_app).unwrap();
    assert_eq!(reaberto.segredos().len(), 1);
    assert_eq!(reaberto.valores().len(), 1);
    assert_eq!(reaberto.agrupamentos().len(), 1);
    assert_eq!(reaberto.agrupamentos()[0].nome, "EMPRESA_LEGADA");
}

#[test]
fn tipos_predefinidos_e_protecao_contra_remocao_ou_sobrescrita() {
    let dir = tempdir().unwrap();
    let chave = Chave::de_bytes([21u8; 32]);
    let (mut cofre, _) = CofreArquivo::criar(dir.path(), &chave).unwrap();

    let predefinidos = tipos_predefinidos();
    assert_eq!(predefinidos.len(), 4);
    assert_eq!(cofre.listar_todos_tipos(), predefinidos);

    let ids: Vec<&str> = predefinidos.iter().map(|t| t.id.as_str()).collect();
    assert_eq!(ids, vec!["empresa", "pessoa", "credencial_api", "livre"]);
    assert!(predefinidos.iter().all(|t| t.predefinido));

    let empresa = &predefinidos[0];
    assert!(empresa.campos.iter().any(|c| c.chave == "razao_social"
        && c.obrigatorio
        && c.sensibilidade_padrao == Sensibilidade::Visivel));
    assert!(empresa.campos.iter().any(|c| c.chave == "cnpj"
        && !c.obrigatorio
        && c.sensibilidade_padrao == Sensibilidade::DadoPessoal));

    let pessoa = &predefinidos[1];
    assert!(pessoa.campos.iter().any(|c| c.chave == "nome_completo"
        && c.obrigatorio
        && c.sensibilidade_padrao == Sensibilidade::DadoPessoal));
    assert!(pessoa.campos.iter().any(|c| c.chave == "cargo"
        && !c.obrigatorio
        && c.sensibilidade_padrao == Sensibilidade::Visivel));

    let cred = &predefinidos[2];
    assert!(cred.campos.iter().any(|c| {
        c.chave == "auth_json"
            && c.tipo_valor == TipoValor::Json
            && c.sensibilidade_padrao == Sensibilidade::Token
            && c.obrigatorio
    }));

    let livre = &predefinidos[3];
    assert!(livre.campos.is_empty());

    for id_protegido in ["empresa", "pessoa", "credencial_api", "livre", "Empresa"] {
        let err_rem = cofre.remover_tipo_agrupamento(id_protegido).unwrap_err();
        assert!(matches!(err_rem, ErroSegredos::TipoPredefinidoProtegido(_)));
    }

    let err_sobrescrever_id = cofre
        .criar_tipo_agrupamento(NovoTipoAgrupamento {
            id: "empresa".to_string(),
            nome: "Minha Empresa".to_string(),
            descricao: "tentativa de sobrescrita".to_string(),
            campos: vec![],
        })
        .unwrap_err();
    assert!(matches!(
        err_sobrescrever_id,
        ErroSegredos::TipoPredefinidoProtegido(_)
    ));

    let err_sobrescrever_nome = cofre
        .criar_tipo_agrupamento(NovoTipoAgrupamento {
            id: "outro_id".to_string(),
            nome: "Credencial de API".to_string(),
            descricao: "tentativa pelo nome".to_string(),
            campos: vec![],
        })
        .unwrap_err();
    assert!(matches!(
        err_sobrescrever_nome,
        ErroSegredos::TipoPredefinidoProtegido(_)
    ));
}

#[test]
fn criar_e_remover_tipo_personalizado_e_validacoes() {
    let dir = tempdir().unwrap();
    let chave = Chave::de_bytes([22u8; 32]);
    let (mut cofre, _) = CofreArquivo::criar(dir.path(), &chave).unwrap();

    // Id inválido
    let err_id = cofre
        .criar_tipo_agrupamento(NovoTipoAgrupamento {
            id: "123-invalido".to_string(),
            nome: "Tipo Inválido".to_string(),
            descricao: String::new(),
            campos: vec![],
        })
        .unwrap_err();
    assert!(matches!(err_id, ErroSegredos::NomeInvalido(_)));

    // Nome de exibição vazio
    let err_nome_vazio = cofre
        .criar_tipo_agrupamento(NovoTipoAgrupamento {
            id: "tipo_valido".to_string(),
            nome: "   ".to_string(),
            descricao: String::new(),
            campos: vec![],
        })
        .unwrap_err();
    assert!(matches!(err_nome_vazio, ErroSegredos::NomeInvalido(_)));

    // Chaves duplicadas case-insensitive dentro do tipo
    let err_campo_dup = cofre
        .criar_tipo_agrupamento(NovoTipoAgrupamento {
            id: "tipo_dup".to_string(),
            nome: "Tipo Duplicado".to_string(),
            descricao: String::new(),
            campos: vec![
                CampoTipo {
                    chave: "Chave_Um".to_string(),
                    rotulo: "Chave Um".to_string(),
                    tipo_valor: TipoValor::Texto,
                    sensibilidade_padrao: Sensibilidade::Visivel,
                    obrigatorio: true,
                    descricao: String::new(),
                },
                CampoTipo {
                    chave: "chave_um".to_string(),
                    rotulo: "Outra".to_string(),
                    tipo_valor: TipoValor::Texto,
                    sensibilidade_padrao: Sensibilidade::Visivel,
                    obrigatorio: false,
                    descricao: String::new(),
                },
            ],
        })
        .unwrap_err();
    assert!(matches!(err_campo_dup, ErroSegredos::CampoRepetido(_)));

    // Criação válida
    let criado = cofre
        .criar_tipo_agrupamento(NovoTipoAgrupamento {
            id: "fornecedor_cloud".to_string(),
            nome: "Fornecedor Cloud".to_string(),
            descricao: "Conta em provedor cloud".to_string(),
            campos: vec![CampoTipo {
                chave: "account_id".to_string(),
                rotulo: "Account ID".to_string(),
                tipo_valor: TipoValor::Texto,
                sensibilidade_padrao: Sensibilidade::DadoPessoal,
                obrigatorio: true,
                descricao: "Identificador da conta".to_string(),
            }],
        })
        .unwrap();
    assert!(!criado.predefinido);
    assert_eq!(cofre.tipos_personalizados().len(), 1);
    assert_eq!(cofre.listar_todos_tipos().len(), 5);

    // Duplicidade de tipo (case-insensitive)
    let err_dup = cofre
        .criar_tipo_agrupamento(NovoTipoAgrupamento {
            id: "Fornecedor_Cloud".to_string(),
            nome: "Outro Nome".to_string(),
            descricao: String::new(),
            campos: vec![],
        })
        .unwrap_err();
    assert!(matches!(err_dup, ErroSegredos::TipoRepetido(_)));

    // Persiste no arquivo cifrado
    let mut reaberto = CofreArquivo::abrir(dir.path(), &chave).unwrap();
    assert_eq!(reaberto.tipos_personalizados().len(), 1);
    assert_eq!(reaberto.tipos_personalizados()[0].id, "fornecedor_cloud");

    // Remoção
    assert!(reaberto
        .remover_tipo_agrupamento("fornecedor_cloud")
        .unwrap());
    assert!(!reaberto
        .remover_tipo_agrupamento("fornecedor_cloud")
        .unwrap());
    assert_eq!(reaberto.listar_todos_tipos().len(), 4);
}

#[test]
fn crud_agrupamentos_tipos_predefinidos_e_validacao_json() {
    let dir = tempdir().unwrap();
    let chave = Chave::de_bytes([23u8; 32]);
    let (mut cofre, _) = CofreArquivo::criar(dir.path(), &chave).unwrap();

    // Empresa
    let emp = cofre
        .criar_agrupamento(NovoAgrupamento {
            nome: "CSP_TECH".to_string(),
            tipo_id: "empresa".to_string(),
            descricao: "Dados da empresa".to_string(),
            campos: vec![
                campo_novo(
                    "razao_social",
                    "Razão social",
                    TipoValor::Texto,
                    Sensibilidade::Visivel,
                    "Globex Tecnologia Ltda",
                ),
                campo_novo(
                    "cnpj",
                    "CNPJ",
                    TipoValor::Texto,
                    Sensibilidade::DadoPessoal,
                    "12.345.678/0001-99",
                ),
            ],
        })
        .unwrap();

    // Pessoa
    let pes = cofre
        .criar_agrupamento(NovoAgrupamento {
            nome: "CONTATO_PRINCIPAL".to_string(),
            tipo_id: "pessoa".to_string(),
            descricao: "Responsável técnico".to_string(),
            campos: vec![
                campo_novo(
                    "nome_completo",
                    "Nome completo",
                    TipoValor::Texto,
                    Sensibilidade::DadoPessoal,
                    "Ana Beatriz Silva",
                ),
                campo_novo(
                    "cargo",
                    "Cargo",
                    TipoValor::Texto,
                    Sensibilidade::Visivel,
                    "Diretora de Engenharia",
                ),
            ],
        })
        .unwrap();

    // Credencial de API com JSON inválido deve falhar
    let err_json = cofre
        .criar_agrupamento(NovoAgrupamento {
            nome: "API_JIRA".to_string(),
            tipo_id: "credencial_api".to_string(),
            descricao: String::new(),
            campos: vec![campo_novo(
                "auth_json",
                "Autenticação (JSON ENV-1)",
                TipoValor::Json,
                Sensibilidade::Token,
                "{invalido",
            )],
        })
        .unwrap_err();
    assert!(matches!(err_json, ErroSegredos::JsonInvalido { .. }));

    // Credencial de API com JSON ENV-1 válido
    let cred = cofre
        .criar_agrupamento(NovoAgrupamento {
            nome: "API_JIRA".to_string(),
            tipo_id: "credencial_api".to_string(),
            descricao: "Credencial Jira".to_string(),
            campos: vec![
                campo_novo(
                    "url_base",
                    "URL base",
                    TipoValor::Url,
                    Sensibilidade::Visivel,
                    "https://acme.atlassian.net",
                ),
                campo_novo(
                    "auth_json",
                    "Autenticação (JSON ENV-1)",
                    TipoValor::Json,
                    Sensibilidade::Token,
                    r#"{"headers":{"Authorization":"Bearer tok_env1_jira_secreto_123456"}}"#,
                ),
            ],
        })
        .unwrap();

    // Livre (também aceita campo Json vazio)
    let livre = cofre
        .criar_agrupamento(NovoAgrupamento {
            nome: "CONFIG_LIVRE".to_string(),
            tipo_id: "livre".to_string(),
            descricao: "Notas extras".to_string(),
            campos: vec![campo_novo(
                "payload_opcional",
                "Payload opcional",
                TipoValor::Json,
                Sensibilidade::Visivel,
                "",
            )],
        })
        .unwrap();

    // Nome duplicado (case-insensitive), tipo desconhecido e chave duplicada
    assert!(matches!(
        cofre
            .criar_agrupamento(NovoAgrupamento {
                nome: "csp_tech".to_string(),
                tipo_id: "empresa".to_string(),
                descricao: String::new(),
                campos: vec![],
            })
            .unwrap_err(),
        ErroSegredos::AgrupamentoRepetido(_)
    ));
    assert!(matches!(
        cofre
            .criar_agrupamento(NovoAgrupamento {
                nome: "OUTRO".to_string(),
                tipo_id: "inexistente".to_string(),
                descricao: String::new(),
                campos: vec![],
            })
            .unwrap_err(),
        ErroSegredos::TipoNaoEncontrado(_)
    ));
    assert!(matches!(
        cofre
            .criar_agrupamento(NovoAgrupamento {
                nome: "CHAVES_DUP".to_string(),
                tipo_id: "livre".to_string(),
                descricao: String::new(),
                campos: vec![
                    campo_novo("a", "A", TipoValor::Texto, Sensibilidade::Visivel, "1"),
                    campo_novo("A", "A2", TipoValor::Texto, Sensibilidade::Visivel, "2"),
                ],
            })
            .unwrap_err(),
        ErroSegredos::CampoRepetido(_)
    ));

    // Editar inexistente
    assert!(matches!(
        cofre
            .editar_agrupamento("nao_existe", AlteracaoAgrupamento::default())
            .unwrap_err(),
        ErroSegredos::AgrupamentoNaoEncontrado(_)
    ));

    // Reabrir e remover
    let mut reaberto = CofreArquivo::abrir(dir.path(), &chave).unwrap();
    assert_eq!(reaberto.agrupamentos().len(), 4);
    assert!(reaberto.agrupamento(&emp.id).is_some());
    assert!(reaberto.agrupamento(&pes.id).is_some());
    assert!(reaberto.agrupamento(&cred.id).is_some());
    assert!(reaberto.agrupamento(&livre.id).is_some());

    assert!(reaberto.remover_agrupamento(&livre.id).unwrap());
    assert!(!reaberto.remover_agrupamento(&livre.id).unwrap());
    assert_eq!(reaberto.agrupamentos().len(), 3);
}

#[test]
fn editar_agrupamento_preserva_valor_secreto_quando_none() {
    let dir = tempdir().unwrap();
    let chave = Chave::de_bytes([24u8; 32]);
    let (mut cofre, _) = CofreArquivo::criar(dir.path(), &chave).unwrap();

    let criado = cofre
        .criar_agrupamento(NovoAgrupamento {
            nome: "API_STRIPE".to_string(),
            tipo_id: "credencial_api".to_string(),
            descricao: "Original".to_string(),
            campos: vec![
                campo_novo(
                    "url_base",
                    "URL base",
                    TipoValor::Url,
                    Sensibilidade::Visivel,
                    "https://api.stripe.com",
                ),
                campo_novo(
                    "auth_json",
                    "Autenticação (JSON ENV-1)",
                    TipoValor::Json,
                    Sensibilidade::Token,
                    r#"{"headers":{"Authorization":"Bearer sk_live_secret_preservado_123456"}}"#,
                ),
            ],
        })
        .unwrap();

    let editado = cofre
        .editar_agrupamento(
            &criado.id,
            AlteracaoAgrupamento {
                nome: Some("API_STRIPE_V2".to_string()),
                tipo_id: None,
                descricao: Some("Atualizada".to_string()),
                campos: Some(vec![
                    campo_alteracao(
                        "url_base",
                        "URL base",
                        TipoValor::Url,
                        Sensibilidade::Visivel,
                        Some("https://api.stripe.com/v2"),
                    ),
                    campo_alteracao(
                        "auth_json",
                        "Autenticação (JSON ENV-1)",
                        TipoValor::Json,
                        Sensibilidade::Token,
                        None,
                    ),
                    campo_alteracao(
                        "hosts_permitidos",
                        "Hosts permitidos",
                        TipoValor::Texto,
                        Sensibilidade::Visivel,
                        None,
                    ),
                ]),
            },
        )
        .unwrap();

    assert_eq!(editado.nome, "API_STRIPE_V2");
    assert_eq!(editado.descricao, "Atualizada");

    let reaberto = CofreArquivo::abrir(dir.path(), &chave).unwrap();
    let salvo = reaberto.agrupamento(&criado.id).unwrap();
    assert_eq!(salvo.campos[0].valor.expor(), "https://api.stripe.com/v2");
    assert_eq!(
        salvo.campos[1].valor.expor(),
        r#"{"headers":{"Authorization":"Bearer sk_live_secret_preservado_123456"}}"#
    );
    assert_eq!(salvo.campos[2].valor.expor(), "");
}

#[test]
fn resumo_seguro_e_debug_nao_vazam_valores_secretos() {
    let dir = tempdir().unwrap();
    let chave = Chave::de_bytes([25u8; 32]);
    let (mut cofre, _) = CofreArquivo::criar(dir.path(), &chave).unwrap();

    let agrupamento = cofre
        .criar_agrupamento(NovoAgrupamento {
            nome: "AG_CONFIDENCIAL".to_string(),
            tipo_id: "livre".to_string(),
            descricao: "Teste de segurança".to_string(),
            campos: vec![
                campo_novo(
                    "campo_visivel",
                    "Visível",
                    TipoValor::Texto,
                    Sensibilidade::Visivel,
                    "valor_publico_visivel",
                ),
                campo_novo(
                    "campo_visivel_vazio",
                    "Visível vazio",
                    TipoValor::Texto,
                    Sensibilidade::Visivel,
                    "",
                ),
                campo_novo(
                    "campo_pessoal",
                    "Dado Pessoal",
                    TipoValor::Texto,
                    Sensibilidade::DadoPessoal,
                    "cpf-sigiloso-987654321",
                ),
                campo_novo(
                    "campo_token",
                    "Token",
                    TipoValor::Senha,
                    Sensibilidade::Token,
                    "token-ultra-secreto-xyz123",
                ),
            ],
        })
        .unwrap();

    let resumo = AgrupamentoResumo::from(&agrupamento);
    assert!(resumo.campos[0].preenchido);
    assert_eq!(
        resumo.campos[0].valor_visivel.as_deref(),
        Some("valor_publico_visivel")
    );
    assert!(!resumo.campos[1].preenchido);
    assert_eq!(resumo.campos[1].valor_visivel, None);
    assert!(resumo.campos[2].preenchido);
    assert_eq!(resumo.campos[2].valor_visivel, None);
    assert!(resumo.campos[3].preenchido);
    assert_eq!(resumo.campos[3].valor_visivel, None);

    let debug_ag = format!("{agrupamento:?}");
    let debug_resumo = format!("{resumo:?}");
    let json_resumo = serde_json::to_string(&resumo).unwrap();
    let debug_cofre = format!("{cofre:?}");

    for texto in [&debug_ag, &debug_resumo, &json_resumo, &debug_cofre] {
        assert!(!texto.contains("cpf-sigiloso-987654321"));
        assert!(!texto.contains("token-ultra-secreto-xyz123"));
    }
    assert!(debug_ag.contains("***"));
    assert!(debug_cofre.contains("agrupamentos: 1"));

    // Arquivo cifrado em disco não vaza nomes nem valores em claro
    let bytes_disco = fs::read(CofreArquivo::caminho_padrao(dir.path())).unwrap();
    let texto_disco = String::from_utf8_lossy(&bytes_disco);
    assert!(!texto_disco.contains("AG_CONFIDENCIAL"));
    assert!(!texto_disco.contains("valor_publico_visivel"));
    assert!(!texto_disco.contains("cpf-sigiloso-987654321"));
    assert!(!texto_disco.contains("token-ultra-secreto-xyz123"));
}

#[test]
fn redator_de_cofre_completo_respeita_sensibilidade_e_json() {
    let agrupamento = ai_ecosystem_vault::agrupamentos::Agrupamento {
        id: "ag-1".to_string(),
        nome: "CREDENCIAL_COMPLEXA".to_string(),
        tipo_id: "credencial_api".to_string(),
        descricao: String::new(),
        campos: vec![
            CampoAgrupamento {
                chave: "url_base".to_string(),
                rotulo: "URL base".to_string(),
                tipo_valor: TipoValor::Url,
                sensibilidade: Sensibilidade::Visivel,
                valor: ValorSecreto::novo("https://publico.exemplo.com/api"),
                descricao: String::new(),
            },
            CampoAgrupamento {
                chave: "cpf".to_string(),
                rotulo: "CPF".to_string(),
                tipo_valor: TipoValor::Texto,
                sensibilidade: Sensibilidade::DadoPessoal,
                valor: ValorSecreto::novo("123.456.789-00"),
                descricao: String::new(),
            },
            CampoAgrupamento {
                chave: "token_simples".to_string(),
                rotulo: "Token".to_string(),
                tipo_valor: TipoValor::Senha,
                sensibilidade: Sensibilidade::Token,
                valor: ValorSecreto::novo("tok_simples_abcdefghijklmnopqrstuvwxyz"),
                descricao: String::new(),
            },
            CampoAgrupamento {
                chave: "auth_json".to_string(),
                rotulo: "Autenticação (JSON ENV-1)".to_string(),
                tipo_valor: TipoValor::Json,
                sensibilidade: Sensibilidade::Token,
                valor: ValorSecreto::novo(
                    r#"{"headers":{"Authorization":"tok_json_super_secreto_987654321","X-Short":"ab"},"tokens":["chave8ch"]}"#,
                ),
                descricao: String::new(),
            },
        ],
        criado_em: "2026-11-19T00:00:00.000Z".to_string(),
        atualizado_em: "2026-11-19T00:00:00.000Z".to_string(),
    };

    let red = Redator::de_cofre_completo(&[], &[], &[agrupamento], MASCARA_PADRAO);

    // Visível nunca é redigido
    let (out_vis, c_vis) = red.redigir("GET https://publico.exemplo.com/api/status");
    assert_eq!(out_vis, "GET https://publico.exemplo.com/api/status");
    assert_eq!(c_vis, 0);

    // DadoPessoal: redigido por completo e em base64, mas NÃO em janela parcial de 12 chars
    let cpf_b64 = BASE64_STANDARD.encode(b"123.456.789-00");
    let (out_cpf, c_cpf) = red.redigir(&format!("cpf=123.456.789-00 b64={cpf_b64}"));
    assert_eq!(out_cpf, "cpf=*** b64=***");
    assert_eq!(c_cpf, 2);

    let (out_cpf_parcial, c_cpf_parcial) = red.redigir("prefixo 123.456.789- ignorado");
    assert_eq!(out_cpf_parcial, "prefixo 123.456.789- ignorado");
    assert_eq!(c_cpf_parcial, 0);

    // Token simples: completo e janela parcial de 12 chars
    let (out_tok, c_tok) = red.redigir("tok=tok_simples_abcdefghijklmnopqrstuvwxyz");
    assert_eq!(out_tok, "tok=***");
    assert!(c_tok >= 1);

    let (out_tok_parcial, c_tok_parcial) = red.redigir("vazou trecho abcdefghijkl aqui");
    assert_eq!(out_tok_parcial, "vazou trecho *** aqui");
    assert_eq!(c_tok_parcial, 1);

    // Token JSON: folhas >= MIN_TAMANHO_VALOR (6) entram como token; folhas curtas (< 6) não
    let json_tok_b64 = BASE64_STANDARD.encode(b"tok_json_super_secreto_987654321");
    let (out_json_tok, c_json_tok) = red.redigir(&format!(
        "hdr=tok_json_super_secreto_987654321 b64={json_tok_b64} curto=chave8ch"
    ));
    assert_eq!(out_json_tok, "hdr=*** b64=*** curto=***");
    assert_eq!(c_json_tok, 3);

    let (out_json_parcial, c_json_parcial) = red.redigir("trecho super_secreto no log");
    assert_eq!(out_json_parcial, "trecho *** no log");
    assert_eq!(c_json_parcial, 1);

    // Folha "ab" (len < 6) não deve causar falso positivo
    let (out_curto, c_curto) = red.redigir("palavra abre com ab");
    assert_eq!(out_curto, "palavra abre com ab");
    assert_eq!(c_curto, 0);

    // Redator com máscara de inspector também funciona
    let red_insp = Redator::de_cofre_completo(&[], &[], &[], MASCARA_INSPECTOR);
    assert_eq!(red_insp.redigir("nada").0, "nada");
}

#[test]
fn servico_segredos_gerencia_agrupamentos_tipos_estado_e_redator() {
    let cofre_dir = tempdir().unwrap();
    let dados_dir = tempdir().unwrap();
    let alca = AlcaSegredos::nova();
    let fabrica = FabricaSegredos { alca: alca.clone() };
    let ctx = ContextoModulo {
        pasta_cofre: cofre_dir.path().to_path_buf(),
        pasta_dados: dados_dir.path().to_path_buf(),
        pastas_projeto: vec![],
        limite_resposta: 50_000,
        chave: Some(Chave::de_bytes([31u8; 32])),
        aprovacoes: None,
        espera_aprovacao: Duration::from_secs(5),
        servicos: ServicosCompartilhados::novo(),
    };

    let modulo = fabrica.abrir(&ctx).unwrap();
    let servico = alca.servico().unwrap();
    let cofre_segredos = modulo.cofre_segredos().unwrap();
    let redator_core = modulo.redator().unwrap();

    assert_eq!(servico.estado_segredos().agrupamentos, 0);
    assert_eq!(servico.resumo_tipos_agrupamento().len(), 4);

    // Tipo personalizado pelo serviço
    let tipo = servico
        .criar_tipo_agrupamento(NovoTipoAgrupamento {
            id: "gateway_pagamento".to_string(),
            nome: "Gateway de Pagamento".to_string(),
            descricao: "Credenciais de gateway".to_string(),
            campos: vec![],
        })
        .unwrap();
    assert_eq!(tipo.id, "gateway_pagamento");
    assert_eq!(servico.resumo_tipos_agrupamento().len(), 5);

    // Criar agrupamento atualiza estado e redatores (módulo e inspector)
    let criado = servico
        .criar_agrupamento(NovoAgrupamento {
            nome: "PAG_SANDBOX".to_string(),
            tipo_id: "credencial_api".to_string(),
            descricao: "Sandbox".to_string(),
            campos: vec![
                campo_novo(
                    "url_base",
                    "URL base",
                    TipoValor::Url,
                    Sensibilidade::Visivel,
                    "https://sandbox.pag.exemplo.com",
                ),
                campo_novo(
                    "auth_json",
                    "Autenticação (JSON ENV-1)",
                    TipoValor::Json,
                    Sensibilidade::Token,
                    r#"{"headers":{"X-Secret":"tok_servico_super_secreto_12345"}}"#,
                ),
            ],
        })
        .unwrap();

    assert_eq!(servico.estado_segredos().agrupamentos, 1);
    assert_eq!(servico.resumo_agrupamentos().len(), 1);
    assert_eq!(
        redator_core("token=tok_servico_super_secreto_12345"),
        "token=***"
    );
    assert_eq!(
        cofre_segredos.redigir("token=tok_servico_super_secreto_12345"),
        "token=[REDACTED]"
    );

    // Editar agrupamento preservando o segredo quando valor = None
    let editado = servico
        .editar_agrupamento(
            &criado.id,
            AlteracaoAgrupamento {
                nome: None,
                tipo_id: None,
                descricao: Some("Sandbox atualizado".to_string()),
                campos: Some(vec![
                    campo_alteracao(
                        "url_base",
                        "URL base",
                        TipoValor::Url,
                        Sensibilidade::Visivel,
                        Some("https://sandbox-v2.pag.exemplo.com"),
                    ),
                    campo_alteracao(
                        "auth_json",
                        "Autenticação (JSON ENV-1)",
                        TipoValor::Json,
                        Sensibilidade::Token,
                        None,
                    ),
                ]),
            },
        )
        .unwrap();
    assert_eq!(editado.descricao, "Sandbox atualizado");
    assert_eq!(
        redator_core("token=tok_servico_super_secreto_12345"),
        "token=***"
    );

    // Remover agrupamento atualiza estado e limpa o redator
    assert!(servico.remover_agrupamento(&criado.id).unwrap());
    assert_eq!(servico.estado_segredos().agrupamentos, 0);
    assert_eq!(
        redator_core("token=tok_servico_super_secreto_12345"),
        "token=tok_servico_super_secreto_12345"
    );

    // Remover tipo personalizado
    assert!(servico
        .remover_tipo_agrupamento("gateway_pagamento")
        .unwrap());
    assert_eq!(servico.resumo_tipos_agrupamento().len(), 4);

    // Reabrir pela fábrica reconstruindo redatores do disco
    let criado2 = servico
        .criar_agrupamento(NovoAgrupamento {
            nome: "PERSISTIDO_REABRIR".to_string(),
            tipo_id: "pessoa".to_string(),
            descricao: String::new(),
            campos: vec![campo_novo(
                "cpf",
                "CPF",
                TipoValor::Texto,
                Sensibilidade::DadoPessoal,
                "999.888.777-66",
            )],
        })
        .unwrap();
    assert_eq!(criado2.nome, "PERSISTIDO_REABRIR");
    drop(servico);
    drop(cofre_segredos);
    drop(redator_core);
    drop(modulo);
    alca.limpar();

    let modulo2 = fabrica.abrir(&ctx).unwrap();
    let servico2 = alca.servico().unwrap();
    assert_eq!(servico2.estado_segredos().agrupamentos, 1);
    assert_eq!(modulo2.redator().unwrap()("cpf=999.888.777-66"), "cpf=***");
}

#[test]
fn redator_json_nao_gera_falsos_positivos_em_chaves_json() {
    let auth_json = r#"{"headers":{"Authorization":"Bearer tok_env1_segredo_completo_987654"},"query":{},"body":{}}"#;
    let agrupamento = ai_ecosystem_vault::agrupamentos::Agrupamento {
        id: "ag-json-1".to_string(),
        nome: "CREDENCIAL_ENV1".to_string(),
        tipo_id: "credencial_api".to_string(),
        descricao: String::new(),
        campos: vec![CampoAgrupamento {
            chave: "auth_json".to_string(),
            rotulo: "Autenticação (JSON ENV-1)".to_string(),
            tipo_valor: TipoValor::Json,
            sensibilidade: Sensibilidade::Token,
            valor: ValorSecreto::novo(auth_json),
            descricao: String::new(),
        }],
        criado_em: "2026-11-19T00:00:00.000Z".to_string(),
        atualizado_em: "2026-11-19T00:00:00.000Z".to_string(),
    };

    let red = Redator::de_cofre_completo(&[], &[], &[agrupamento], MASCARA_PADRAO);

    // Token secreto interno (completo e fragmento parcial >= 16) é redigido
    let (out_completo, cnt_completo) =
        red.redigir("header=Bearer tok_env1_segredo_completo_987654");
    assert_eq!(out_completo, "header=***");
    assert_eq!(cnt_completo, 1);

    let (out_parcial, cnt_parcial) = red.redigir("vazou fragmento segredo_completo_987654 no log");
    assert_eq!(out_parcial, "vazou fragmento *** no log");
    assert_eq!(cnt_parcial, 1);

    // O JSON bruto completo ainda é redigido quando aparece na íntegra
    let (out_bruto, cnt_bruto) = red.redigir(&format!("payload={auth_json}"));
    assert_eq!(out_bruto, "payload=***");
    assert!(cnt_bruto >= 1);

    // Texto JSON não relacionado com mesma estrutura de chaves NÃO é mascarado
    let json_nao_relacionado =
        r#"{"headers":{"Content-Type":"application/json"},"query":{},"body":{}}"#;
    let (out_livre, cnt_livre) = red.redigir(json_nao_relacionado);
    assert_eq!(out_livre, json_nao_relacionado);
    assert_eq!(cnt_livre, 0);
}

#[test]
fn servico_resumo_agrupamentos_cliente_empresa_exibe_apenas_visivel() {
    let cofre_dir = tempdir().unwrap();
    let dados_dir = tempdir().unwrap();
    let alca = AlcaSegredos::nova();
    let fabrica = FabricaSegredos { alca: alca.clone() };
    let ctx = ContextoModulo {
        pasta_cofre: cofre_dir.path().to_path_buf(),
        pasta_dados: dados_dir.path().to_path_buf(),
        pastas_projeto: vec![],
        limite_resposta: 50_000,
        chave: Some(Chave::de_bytes([35u8; 32])),
        aprovacoes: None,
        espera_aprovacao: Duration::from_secs(5),
        servicos: ServicosCompartilhados::novo(),
    };

    let _modulo = fabrica.abrir(&ctx).unwrap();
    let servico = alca.servico().unwrap();

    servico
        .criar_agrupamento(NovoAgrupamento {
            nome: "ClienteA".to_string(),
            tipo_id: "empresa".to_string(),
            descricao: "Cliente corporativo".to_string(),
            campos: vec![
                campo_novo(
                    "razao_social",
                    "Razão social",
                    TipoValor::Texto,
                    Sensibilidade::Visivel,
                    "Cliente A Tecnologia S.A.",
                ),
                campo_novo(
                    "cnpj",
                    "CNPJ",
                    TipoValor::Texto,
                    Sensibilidade::DadoPessoal,
                    "12.345.678/0001-90",
                ),
            ],
        })
        .unwrap();

    let resumos = servico.resumo_agrupamentos();
    assert_eq!(resumos.len(), 1);
    assert_eq!(resumos[0].nome, "ClienteA");
    assert_eq!(resumos[0].tipo_id, "empresa");

    let razao = resumos[0]
        .campos
        .iter()
        .find(|c| c.chave == "razao_social")
        .expect("campo razao_social");
    assert!(razao.preenchido);
    assert_eq!(
        razao.valor_visivel.as_deref(),
        Some("Cliente A Tecnologia S.A.")
    );

    let cnpj = resumos[0]
        .campos
        .iter()
        .find(|c| c.chave == "cnpj")
        .expect("campo cnpj");
    assert!(cnpj.preenchido);
    assert_eq!(cnpj.valor_visivel, None);

    let json = serde_json::to_string(&resumos).unwrap();
    assert!(!json.contains("12.345.678/0001-90"));
}

#[test]
fn remover_tipo_agrupamento_bloqueia_predefinido_e_em_uso_mas_permite_sem_uso() {
    let dir = tempdir().unwrap();
    let chave = Chave::de_bytes([36u8; 32]);
    let (mut cofre, _) = CofreArquivo::criar(dir.path(), &chave).unwrap();

    // 1) Tipo predefinido continua não removível
    let err_pred = cofre.remover_tipo_agrupamento("empresa").unwrap_err();
    assert!(matches!(
        err_pred,
        ErroSegredos::TipoPredefinidoProtegido(_)
    ));

    // Cria tipo personalizado
    cofre
        .criar_tipo_agrupamento(NovoTipoAgrupamento {
            id: "provedor_erp".to_string(),
            nome: "Provedor ERP".to_string(),
            descricao: "Credenciais de ERP".to_string(),
            campos: vec![CampoTipo {
                chave: "token_erp".to_string(),
                rotulo: "Token ERP".to_string(),
                tipo_valor: TipoValor::Senha,
                sensibilidade_padrao: Sensibilidade::Token,
                obrigatorio: true,
                descricao: String::new(),
            }],
        })
        .unwrap();

    // Cria 2 agrupamentos usando esse tipo, com valores secretos
    let ag1 = cofre
        .criar_agrupamento(NovoAgrupamento {
            nome: "ERP_MATRIZ".to_string(),
            tipo_id: "provedor_erp".to_string(),
            descricao: String::new(),
            campos: vec![campo_novo(
                "token_erp",
                "Token ERP",
                TipoValor::Senha,
                Sensibilidade::Token,
                "segredo-erp-matriz-super-confidencial",
            )],
        })
        .unwrap();

    let ag2 = cofre
        .criar_agrupamento(NovoAgrupamento {
            nome: "ERP_FILIAL".to_string(),
            tipo_id: "provedor_erp".to_string(),
            descricao: String::new(),
            campos: vec![campo_novo(
                "token_erp",
                "Token ERP",
                TipoValor::Senha,
                Sensibilidade::Token,
                "segredo-erp-filial-super-confidencial",
            )],
        })
        .unwrap();

    // 2) Tipo em uso por 2 agrupamentos é recusado com contagem e sem vazar segredos (Princípio I)
    let err_dois = cofre.remover_tipo_agrupamento("provedor_erp").unwrap_err();
    assert!(matches!(
        &err_dois,
        ErroSegredos::TipoEmUso { id, em_uso: 2 } if id == "provedor_erp"
    ));
    let msg_dois = err_dois.to_string();
    assert!(msg_dois.contains("2 agrupamentos"), "mensagem: {msg_dois}");
    assert!(!msg_dois.contains("segredo-erp-matriz-super-confidencial"));
    assert!(!msg_dois.contains("segredo-erp-filial-super-confidencial"));
    assert_eq!(cofre.tipos_personalizados().len(), 1);

    // Muda o tipo de ag1 para "livre" -> agora resta 1 agrupamento usando o tipo
    cofre
        .editar_agrupamento(
            &ag1.id,
            AlteracaoAgrupamento {
                nome: None,
                tipo_id: Some("livre".to_string()),
                descricao: None,
                campos: None,
            },
        )
        .unwrap();

    let err_um = cofre.remover_tipo_agrupamento("provedor_erp").unwrap_err();
    assert!(matches!(
        &err_um,
        ErroSegredos::TipoEmUso { id, em_uso: 1 } if id == "provedor_erp"
    ));
    let msg_um = err_um.to_string();
    assert!(msg_um.contains("1 agrupamento"), "mensagem: {msg_um}");
    assert!(!msg_um.contains("segredo-erp-filial-super-confidencial"));

    // 3) Remove ag2 -> tipo fica sem uso e passa a ser removível
    assert!(cofre.remover_agrupamento(&ag2.id).unwrap());
    assert!(cofre.remover_tipo_agrupamento("provedor_erp").unwrap());
    assert!(cofre.tipos_personalizados().is_empty());
    assert!(!cofre.remover_tipo_agrupamento("provedor_erp").unwrap());
}

#[test]
fn retrocompatibilidade_cofre_com_agrupamento_orfao_continua_abrindo() {
    #[derive(Serialize)]
    struct BlocoCifradoTeste {
        nonce: String,
        cifrado: String,
    }

    #[derive(Serialize)]
    struct BlocoRecuperacaoTeste {
        sal: String,
        nonce: String,
        cifrado: String,
    }

    #[derive(Serialize)]
    struct EnvelopeTeste {
        formato: String,
        versao: u32,
        dek_senha: BlocoCifradoTeste,
        recuperacao: BlocoRecuperacaoTeste,
        dados: BlocoCifradoTeste,
    }

    let dir = tempdir().unwrap();
    let chave_app = Chave::de_bytes([37u8; 32]);
    let dek = Chave::aleatoria();

    let (nonce_senha, cifrado_senha) = cifrar_bytes(
        &chave_app,
        dek.bytes(),
        b"ai-ecosystem-segredos:1:dek-senha",
    )
    .unwrap();
    let sal_rec = bytes_aleatorios(16);
    let chave_rec = derivar_chave("00001111222233334444555566667777", &sal_rec).unwrap();
    let (nonce_rec, cifrado_rec) = cifrar_bytes(
        &chave_rec,
        dek.bytes(),
        b"ai-ecosystem-segredos:1:dek-recuperacao",
    )
    .unwrap();

    // Cofre antigo com agrupamento cujo tipo_id já foi removido anteriormente
    let json_orfao = serde_json::json!({
        "segredos": [],
        "valores": [],
        "tipos_agrupamento": [],
        "agrupamentos": [
            {
                "id": "ag-orfao-1",
                "nome": "ORFAO_ANTIGO",
                "tipo_id": "tipo_removido_no_passado",
                "descricao": "Agrupamento legado",
                "campos": [],
                "criado_em": "2026-10-01T00:00:00.000Z",
                "atualizado_em": "2026-10-01T00:00:00.000Z"
            }
        ]
    });
    let dados_bytes = serde_json::to_vec(&json_orfao).unwrap();
    let (nonce_dados, cifrado_dados) =
        cifrar_bytes(&dek, &dados_bytes, b"ai-ecosystem-segredos:1:dados").unwrap();

    let envelope = EnvelopeTeste {
        formato: "ai-ecosystem-segredos".to_string(),
        versao: 1,
        dek_senha: BlocoCifradoTeste {
            nonce: hex::encode(nonce_senha),
            cifrado: hex::encode(cifrado_senha),
        },
        recuperacao: BlocoRecuperacaoTeste {
            sal: hex::encode(sal_rec),
            nonce: hex::encode(nonce_rec),
            cifrado: hex::encode(cifrado_rec),
        },
        dados: BlocoCifradoTeste {
            nonce: hex::encode(nonce_dados),
            cifrado: hex::encode(cifrado_dados),
        },
    };
    fs::write(
        CofreArquivo::caminho_padrao(dir.path()),
        serde_json::to_vec_pretty(&envelope).unwrap(),
    )
    .unwrap();

    let cofre = CofreArquivo::abrir(dir.path(), &chave_app).unwrap();
    assert_eq!(cofre.agrupamentos().len(), 1);
    assert_eq!(cofre.agrupamentos()[0].tipo_id, "tipo_removido_no_passado");
}
