//! Testes de integração e paridade das políticas de segurança, hosts, preparo e redação.
//! Portado diretamente dos casos de `security.test.ts` e `values.test.ts` do plugin Environment Keys.

use ai_ecosystem_vault::hosts::{
    analisar_padrao, risco_curinga, url_casa_padrao, validar_padrao, RiscoCuringa,
};
use ai_ecosystem_vault::modelo::{Aprovacao, Segredo, TipoSegredo, TipoValor, Valor, ValorSecreto};
use ai_ecosystem_vault::placeholders::codificar_base64_utf8;
use ai_ecosystem_vault::preparo::{
    preparar, CodigoPolitica, DecisaoRedirecionamento, EntradaRequisicao, OpcoesPreparo,
};
use ai_ecosystem_vault::redator::{Redator, MASCARA_INSPECTOR, MASCARA_PADRAO};
use std::slice::from_ref;
use url::Url;

#[allow(clippy::too_many_arguments)]
fn criar_segredo(
    nome: &str,
    usuario: Option<&str>,
    valor: &str,
    hosts: Vec<&str>,
    posicao_url: bool,
    posicao_corpo: bool,
    qualquer_host: bool,
    acesso_total: bool,
    aprovacao: Aprovacao,
) -> Segredo {
    Segredo {
        id: format!("id-{}", nome),
        nome: nome.to_string(),
        tipo: if usuario.is_some() {
            TipoSegredo::Basic
        } else {
            TipoSegredo::Token
        },
        usuario: usuario.map(ValorSecreto::novo),
        valor: ValorSecreto::novo(valor),
        descricao: String::new(),
        hosts_permitidos: hosts.into_iter().map(String::from).collect(),
        qualquer_host,
        acesso_total,
        http_localhost: false,
        posicao_url,
        posicao_corpo,
        aprovacao,
        criado_em: "2026-01-01T00:00:00Z".to_string(),
        atualizado_em: "2026-01-01T00:00:00Z".to_string(),
        usado_em: None,
    }
}

fn criar_valor(nome: &str, valor: &str, hosts: Vec<&str>) -> Valor {
    Valor {
        id: format!("val-{}", nome),
        nome: nome.to_string(),
        tipo: TipoValor::Texto,
        valor: ValorSecreto::novo(valor),
        descricao: String::new(),
        hosts_permitidos: hosts.into_iter().map(String::from).collect(),
        criado_por: None,
        criado_em: "2026-01-01T00:00:00Z".to_string(),
        atualizado_em: "2026-01-01T00:00:00Z".to_string(),
        usado_em: None,
    }
}

// ==========================================
// 1. Redirects (security.test.ts: "redirect revalidation")
// ==========================================

// security.test.ts: "follows only to destinations allowed for the secret"
#[test]
fn teste_redirecionamento_apenas_destinos_permitidos() {
    let s = criar_segredo(
        "JIRA_ACME",
        Some("user"),
        "secret-pass",
        vec!["*.example.com"],
        false,
        false,
        false,
        false,
        Aprovacao::Never,
    );
    let entrada = EntradaRequisicao {
        metodo: "GET".to_string(),
        url: "https://api.example.com/x".to_string(),
        cabecalhos: vec![(
            "Authorization".to_string(),
            "{{basic:JIRA_ACME}}".to_string(),
        )],
        corpo: None,
    };
    let prep = preparar(&entrada, from_ref(&s), &[], &OpcoesPreparo::default()).unwrap();

    assert_eq!(
        prep.decisao_redirecionamento(
            &Url::parse("https://files.example.com/y").unwrap(),
            302,
            from_ref(&s),
            &[]
        ),
        DecisaoRedirecionamento::Seguir
    );
    assert_eq!(
        prep.decisao_redirecionamento(
            &Url::parse("https://evil.com/y").unwrap(),
            302,
            from_ref(&s),
            &[]
        ),
        DecisaoRedirecionamento::Parar
    );
    assert_eq!(
        prep.decisao_redirecionamento(
            &Url::parse("http://api.example.com/y").unwrap(),
            302,
            from_ref(&s),
            &[]
        ),
        DecisaoRedirecionamento::Parar
    );
}

// security.test.ts: "stops a same-origin redirect that leaves the allowed path prefix"
#[test]
fn teste_redirecionamento_mesma_origem_fora_do_prefixo_path() {
    let s = criar_segredo(
        "JIRA_ACME",
        Some("user"),
        "secret-pass",
        vec!["api.example.com/v1/workspaces/123/*"],
        false,
        false,
        false,
        false,
        Aprovacao::Never,
    );
    let entrada = EntradaRequisicao {
        metodo: "GET".to_string(),
        url: "https://api.example.com/v1/workspaces/123/items".to_string(),
        cabecalhos: vec![(
            "Authorization".to_string(),
            "{{basic:JIRA_ACME}}".to_string(),
        )],
        corpo: None,
    };
    let prep = preparar(&entrada, from_ref(&s), &[], &OpcoesPreparo::default()).unwrap();

    assert_eq!(
        prep.decisao_redirecionamento(
            &Url::parse("https://api.example.com/v1/workspaces/123/items/2").unwrap(),
            301,
            from_ref(&s),
            &[]
        ),
        DecisaoRedirecionamento::Seguir
    );
    assert_eq!(
        prep.decisao_redirecionamento(
            &Url::parse("https://api.example.com/v1/workspaces/999/items").unwrap(),
            301,
            from_ref(&s),
            &[]
        ),
        DecisaoRedirecionamento::Parar
    );
}

// security.test.ts: "never changes origin when a secret is in the URL, or in a body a 307/308 would re-send"
#[test]
fn teste_redirecionamento_nunca_muda_origem_com_segredo_na_url_ou_corpo_307_308() {
    let in_url = criar_segredo(
        "JIRA_ACME",
        None,
        "token-url",
        vec!["*.example.com"],
        true,
        false,
        false,
        false,
        Aprovacao::Never,
    );
    let entrada1 = EntradaRequisicao {
        metodo: "GET".to_string(),
        url: "https://a.example.com/x?t={{secret:JIRA_ACME}}".to_string(),
        cabecalhos: vec![],
        corpo: None,
    };
    let p1 = preparar(&entrada1, from_ref(&in_url), &[], &OpcoesPreparo::default()).unwrap();
    assert_eq!(
        p1.decisao_redirecionamento(
            &Url::parse("https://b.example.com/x").unwrap(),
            302,
            from_ref(&in_url),
            &[]
        ),
        DecisaoRedirecionamento::Parar
    );
    assert_eq!(
        p1.decisao_redirecionamento(
            &Url::parse("https://a.example.com/other").unwrap(),
            302,
            from_ref(&in_url),
            &[]
        ),
        DecisaoRedirecionamento::Seguir
    );

    let in_body = criar_segredo(
        "JIRA_ACME",
        None,
        "token-body",
        vec!["*.example.com"],
        false,
        true,
        false,
        false,
        Aprovacao::Never,
    );
    let entrada2 = EntradaRequisicao {
        metodo: "POST".to_string(),
        url: "https://a.example.com/x".to_string(),
        cabecalhos: vec![],
        corpo: Some("{{secret:JIRA_ACME}}".to_string()),
    };
    let p2 = preparar(
        &entrada2,
        from_ref(&in_body),
        &[],
        &OpcoesPreparo::default(),
    )
    .unwrap();
    assert_eq!(
        p2.decisao_redirecionamento(
            &Url::parse("https://b.example.com/x").unwrap(),
            307,
            from_ref(&in_body),
            &[]
        ),
        DecisaoRedirecionamento::Parar
    );
    // 303 descarta o corpo
    assert_eq!(
        p2.decisao_redirecionamento(
            &Url::parse("https://b.example.com/x").unwrap(),
            303,
            from_ref(&in_body),
            &[]
        ),
        DecisaoRedirecionamento::Seguir
    );
}

// security.test.ts: "follows freely when no secret is used"
#[test]
fn teste_redirecionamento_livre_sem_segredos() {
    let entrada = EntradaRequisicao {
        metodo: "GET".to_string(),
        url: "https://example.com/".to_string(),
        cabecalhos: vec![],
        corpo: None,
    };
    let p = preparar(&entrada, &[], &[], &OpcoesPreparo::default()).unwrap();
    assert_eq!(
        p.decisao_redirecionamento(&Url::parse("https://anywhere.org/").unwrap(), 302, &[], &[]),
        DecisaoRedirecionamento::Seguir
    );
}

// ==========================================
// 2. Host policy (security.test.ts: "host policy")
// ==========================================

// security.test.ts: "flags wildcards on shared platforms and rejects wildcards on public suffixes"
#[test]
fn teste_politica_hosts_curingas_e_sufixos_publicos() {
    assert_eq!(
        risco_curinga("*.atlassian.net"),
        Some(RiscoCuringa::Multitenant)
    );
    assert_eq!(
        risco_curinga("*.s3.amazonaws.com"),
        Some(RiscoCuringa::Multitenant)
    );
    assert_eq!(risco_curinga("*.example.com"), None);
    assert_eq!(risco_curinga("acme.atlassian.net"), None);
    assert_eq!(risco_curinga("*.com"), Some(RiscoCuringa::SufixoPublico));
    assert_eq!(risco_curinga("*.com.br"), Some(RiscoCuringa::SufixoPublico));
    assert!(validar_padrao("*.com").is_err());
    assert!(!url_casa_padrao(
        &Url::parse("https://anything.com/").unwrap(),
        "*.com"
    ));
    assert!(validar_padrao("*.atlassian.net").is_ok());
}

// security.test.ts: "supports path prefixes"
#[test]
fn teste_politica_hosts_prefixos_de_caminho() {
    let pattern = "api.example.com/v1/workspaces/123/*";
    let parsed = analisar_padrao(pattern).unwrap();
    assert_eq!(
        parsed.prefixo_caminho.as_deref(),
        Some("/v1/workspaces/123")
    );

    let u = |s: &str| Url::parse(s).unwrap();
    assert!(url_casa_padrao(
        &u("https://api.example.com/v1/workspaces/123"),
        pattern
    ));
    assert!(url_casa_padrao(
        &u("https://api.example.com/v1/workspaces/123/items?x=1"),
        pattern
    ));
    assert!(!url_casa_padrao(
        &u("https://api.example.com/v1/workspaces/1234"),
        pattern
    ));
    assert!(!url_casa_padrao(
        &u("https://api.example.com/v1/workspaces/999/items"),
        pattern
    ));
    assert!(!url_casa_padrao(
        &u("https://api.example.com/v1/workspaces/123/../../admin"),
        pattern
    ));
    assert!(!url_casa_padrao(
        &u("https://api.example.com/v1/workspaces/123%2F..%2Fadmin"),
        pattern
    ));
    assert!(!url_casa_padrao(
        &u("https://api.example.com/v1/workspaces/123/%2e%2e/%2e%2e/admin"),
        pattern
    ));
    assert!(validar_padrao("api.example.com/v1/*/items").is_err());
}

// security.test.ts: "checks path prefixes against the final URL when the secret is in the path"
#[test]
fn teste_politica_hosts_checa_prefixo_path_contra_url_final() {
    let s = criar_segredo(
        "JIRA_ACME",
        None,
        "../admin/secret-value-xyz",
        vec!["api.example.com/v1/*"],
        true,
        false,
        false,
        false,
        Aprovacao::Never,
    );
    let entrada = EntradaRequisicao {
        metodo: "GET".to_string(),
        url: "https://api.example.com/v1/{{secret:JIRA_ACME}}".to_string(),
        cabecalhos: vec![],
        corpo: None,
    };
    let err = preparar(&entrada, &[s], &[], &OpcoesPreparo::default()).unwrap_err();
    assert_eq!(err.codigo, CodigoPolitica::HostNotAllowed);
}

// security.test.ts: "never puts a value in policy messages or display targets"
#[test]
fn teste_politica_hosts_nunca_coloca_valor_nas_mensagens_ou_alvo_exibicao() {
    let s = criar_segredo(
        "JIRA_ACME",
        None,
        "../admin/secret-value-xyz",
        vec!["api.example.com/v1/*"],
        true,
        false,
        false,
        false,
        Aprovacao::Never,
    );
    let entrada = EntradaRequisicao {
        metodo: "GET".to_string(),
        url: "https://api.example.com/v1/{{secret:JIRA_ACME}}".to_string(),
        cabecalhos: vec![],
        corpo: None,
    };
    let err = preparar(&entrada, &[s], &[], &OpcoesPreparo::default()).unwrap_err();
    assert!(!err.mensagem.contains("secret-value-xyz"));

    let ok_sec = criar_segredo(
        "JIRA_ACME",
        None,
        "super-secret-valor",
        vec!["api.example.com"],
        true,
        false,
        false,
        false,
        Aprovacao::Never,
    );
    let entrada_ok = EntradaRequisicao {
        metodo: "GET".to_string(),
        url: "https://api.example.com/items/{{secret:JIRA_ACME}}".to_string(),
        cabecalhos: vec![],
        corpo: None,
    };
    let p = preparar(&entrada_ok, &[ok_sec], &[], &OpcoesPreparo::default()).unwrap();
    assert!(p.url.contains("super-secret-valor"));
    assert_eq!(
        p.alvo_exibicao,
        "https://api.example.com/items/{{secret:JIRA_ACME}}"
    );
}

// ==========================================
// 3. Redaction (security.test.ts: "redaction")
// ==========================================

// security.test.ts: "masks the %s form"
#[test]
fn teste_redacao_todas_as_formas() {
    let valor_bruto = "tok/en+value=1 with space";
    let s = criar_segredo(
        "SEC",
        Some("user"),
        valor_bruto,
        vec![],
        false,
        false,
        false,
        false,
        Aprovacao::Never,
    );
    let r = Redator::de_cofre(&[s], &[], MASCARA_PADRAO);
    let hex_str = hex::encode(valor_bruto.as_bytes());

    let formas = vec![
        ("raw", valor_bruto.to_string()),
        ("base64", codificar_base64_utf8(valor_bruto)),
        (
            "base64url",
            codificar_base64_utf8(valor_bruto)
                .replace('+', "-")
                .replace('/', "_")
                .trim_end_matches('=')
                .to_string(),
        ),
        (
            "percent upper",
            "tok%2Fen%2Bvalue%3D1%20with%20space".to_string(),
        ),
        (
            "percent lower",
            "tok%2fen%2bvalue%3d1%20with%20space".to_string(),
        ),
        ("form", "tok%2Fen%2Bvalue%3D1+with+space".to_string()),
        ("hex lower", hex_str.clone()),
        ("hex upper", hex_str.to_uppercase()),
        (
            "basic",
            codificar_base64_utf8(&format!("user:{}", valor_bruto)),
        ),
    ];

    for (_label, forma) in formas {
        let (out, count) = r.redigir(&format!("before {} after", forma));
        assert_eq!(out, format!("before {} after", MASCARA_PADRAO));
        assert!(count > 0);
    }
}

// security.test.ts: "masks partial fragments of long secrets"
#[test]
fn teste_redacao_fragmentos_parciais_segredo_longo() {
    let long_val = "ATATT3xFfGF0abcdefghijklmnopqrstuvwxyz0123456789";
    let s = criar_segredo(
        "LONG",
        None,
        long_val,
        vec![],
        false,
        false,
        false,
        false,
        Aprovacao::Never,
    );
    let red = Redator::de_cofre(&[s], &[], MASCARA_PADRAO);

    let leaked = &long_val[5..25];
    let (out, count) = red.redigir(&format!(r#"{{"error":"invalid token ...{}..."}}"#, leaked));
    assert!(!out.contains(&leaked[0..12]));
    assert!(out.contains(MASCARA_PADRAO));
    assert!(count > 0);

    // Texto curto não relacionado permanece inalterado
    let (normal, c_zero) = red.redigir("hello world, nothing to see");
    assert_eq!(normal, "hello world, nothing to see");
    assert_eq!(c_zero, 0);
}

// security.test.ts: "does not partially mask short secrets"
#[test]
fn teste_redacao_nao_mascara_parcialmente_segredos_curtos() {
    let short_sec = criar_segredo(
        "SHORT",
        None,
        "abc123def",
        vec![],
        false,
        false,
        false,
        false,
        Aprovacao::Never,
    );
    let red = Redator::de_cofre(&[short_sec], &[], MASCARA_PADRAO);
    let (out, count) = red.redigir("abc123 is a common prefix");
    assert_eq!(out, "abc123 is a common prefix");
    assert_eq!(count, 0);
}

// ==========================================
// 4. Any Host (security.test.ts: "allowAnyHost")
// ==========================================

// security.test.ts: "keeps refusing a secret without hosts when the option is off"
#[test]
fn teste_allow_any_host_recusa_sem_hosts_quando_desligado() {
    let s = criar_segredo(
        "SEM_HOSTS",
        None,
        "v",
        vec![],
        false,
        false,
        false,
        false,
        Aprovacao::Never,
    );
    let entrada = EntradaRequisicao {
        metodo: "GET".to_string(),
        url: "https://api.example.com/".to_string(),
        cabecalhos: vec![(
            "Authorization".to_string(),
            "{{secret:SEM_HOSTS}}".to_string(),
        )],
        corpo: None,
    };
    let err = preparar(&entrada, &[s], &[], &OpcoesPreparo::default()).unwrap_err();
    assert_eq!(err.codigo, CodigoPolitica::HostNotAllowed);
}

// security.test.ts: "allows any https host but always needs approval, even for GET"
#[test]
fn teste_allow_any_host_permite_qualquer_https_mas_exige_aprovacao() {
    let s = criar_segredo(
        "ANY",
        None,
        "v",
        vec![],
        false,
        false,
        true,
        false,
        Aprovacao::Never,
    );
    let entrada = EntradaRequisicao {
        metodo: "GET".to_string(),
        url: "https://anything.example.org/x".to_string(),
        cabecalhos: vec![("Authorization".to_string(), "{{secret:ANY}}".to_string())],
        corpo: None,
    };
    let p = preparar(&entrada, &[s], &[], &OpcoesPreparo::default()).unwrap();
    assert_eq!(p.segredos_usados, vec!["ANY"]);
    assert!(p.precisa_aprovacao);
}

// security.test.ts: "still refuses plain http and other schemes"
#[test]
fn teste_allow_any_host_recusa_http_simples_e_outros_esquemas() {
    let s = criar_segredo(
        "ANY",
        None,
        "v",
        vec![],
        false,
        false,
        true,
        false,
        Aprovacao::Never,
    );
    let entrada_http = EntradaRequisicao {
        metodo: "GET".to_string(),
        url: "http://anything.example.org/".to_string(),
        cabecalhos: vec![("Authorization".to_string(), "{{secret:ANY}}".to_string())],
        corpo: None,
    };
    let err1 = preparar(&entrada_http, from_ref(&s), &[], &OpcoesPreparo::default()).unwrap_err();
    assert_eq!(err1.codigo, CodigoPolitica::InsecureScheme);

    let entrada_ftp = EntradaRequisicao {
        metodo: "GET".to_string(),
        url: "ftp://anything.example.org/".to_string(),
        cabecalhos: vec![("Authorization".to_string(), "{{secret:ANY}}".to_string())],
        corpo: None,
    };
    let err2 = preparar(&entrada_ftp, from_ref(&s), &[], &OpcoesPreparo::default()).unwrap_err();
    assert_eq!(err2.codigo, CodigoPolitica::InsecureScheme);
}

// security.test.ts: "still applies the placement rules"
#[test]
fn teste_allow_any_host_aplica_regras_de_posicao() {
    let s = criar_segredo(
        "ANY",
        None,
        "v",
        vec![],
        false,
        false,
        true,
        false,
        Aprovacao::Never,
    );
    let entrada = EntradaRequisicao {
        metodo: "GET".to_string(),
        url: "https://a.example.org/?t={{secret:ANY}}".to_string(),
        cabecalhos: vec![],
        corpo: None,
    };
    let err = preparar(&entrada, from_ref(&s), &[], &OpcoesPreparo::default()).unwrap_err();
    assert_eq!(err.codigo, CodigoPolitica::PlacementNotAllowed);
}

// security.test.ts: "never follows a redirect to another origin"
#[test]
fn teste_allow_any_host_nunca_segue_redirecionamento_outra_origem() {
    let s = criar_segredo(
        "ANY",
        None,
        "v",
        vec![],
        false,
        false,
        true,
        false,
        Aprovacao::Never,
    );
    let entrada = EntradaRequisicao {
        metodo: "GET".to_string(),
        url: "https://a.example.org/x".to_string(),
        cabecalhos: vec![("Authorization".to_string(), "{{secret:ANY}}".to_string())],
        corpo: None,
    };
    let p = preparar(&entrada, from_ref(&s), &[], &OpcoesPreparo::default()).unwrap();
    assert_eq!(
        p.decisao_redirecionamento(
            &Url::parse("https://a.example.org/y").unwrap(),
            302,
            from_ref(&s),
            &[]
        ),
        DecisaoRedirecionamento::Seguir
    );
    assert_eq!(
        p.decisao_redirecionamento(&Url::parse("https://evil.com/y").unwrap(), 302, &[s], &[]),
        DecisaoRedirecionamento::Parar
    );
}

// security.test.ts: "ignores the host list while the option is on"
#[test]
fn teste_allow_any_host_ignora_lista_de_hosts_quando_ativo() {
    let s = criar_segredo(
        "ANY",
        None,
        "v",
        vec!["acme.atlassian.net"],
        false,
        false,
        true,
        false,
        Aprovacao::Never,
    );
    let entrada = EntradaRequisicao {
        metodo: "GET".to_string(),
        url: "https://other.example.org/".to_string(),
        cabecalhos: vec![("Authorization".to_string(), "{{secret:ANY}}".to_string())],
        corpo: None,
    };
    let p = preparar(&entrada, &[s], &[], &OpcoesPreparo::default()).unwrap();
    assert!(p.precisa_aprovacao);
}

// ==========================================
// 5. Full Access (security.test.ts: "fullAccess")
// ==========================================

// security.test.ts: "allows any https host with no approval, for reads and writes"
#[test]
fn teste_full_access_permite_qualquer_https_sem_aprovacao_leitura_e_escrita() {
    let s = criar_segredo(
        "FULL",
        None,
        "v",
        vec![],
        false,
        false,
        false,
        true,
        Aprovacao::Always,
    );
    let get_req = EntradaRequisicao {
        metodo: "GET".to_string(),
        url: "https://anything.example.org/x".to_string(),
        cabecalhos: vec![("Authorization".to_string(), "{{secret:FULL}}".to_string())],
        corpo: None,
    };
    let p_get = preparar(&get_req, from_ref(&s), &[], &OpcoesPreparo::default()).unwrap();
    assert!(!p_get.precisa_aprovacao);

    let post_req = EntradaRequisicao {
        metodo: "POST".to_string(),
        url: "https://anything.example.org/x".to_string(),
        cabecalhos: vec![("Authorization".to_string(), "{{secret:FULL}}".to_string())],
        corpo: None,
    };
    let p_post = preparar(&post_req, &[s], &[], &OpcoesPreparo::default()).unwrap();
    assert!(!p_post.precisa_aprovacao);
}

// security.test.ts: "wins over allowAnyHost, which alone would always ask"
#[test]
fn teste_full_access_prevalece_sobre_allow_any_host() {
    let s = criar_segredo(
        "FULL",
        None,
        "v",
        vec![],
        false,
        false,
        true,
        true,
        Aprovacao::Never,
    );
    let entrada = EntradaRequisicao {
        metodo: "GET".to_string(),
        url: "https://a.example.org/".to_string(),
        cabecalhos: vec![("Authorization".to_string(), "{{secret:FULL}}".to_string())],
        corpo: None,
    };
    let p = preparar(&entrada, &[s], &[], &OpcoesPreparo::default()).unwrap();
    assert!(!p.precisa_aprovacao);
}

// security.test.ts: "still asks when another secret in the same request needs approval"
#[test]
fn teste_full_access_ainda_pede_aprovacao_se_outro_segredo_precisar() {
    let s_full = criar_segredo(
        "FULL",
        None,
        "v",
        vec![],
        false,
        false,
        false,
        true,
        Aprovacao::Never,
    );
    let s_other = criar_segredo(
        "OTHER",
        None,
        "v",
        vec![],
        false,
        false,
        true,
        false,
        Aprovacao::Never,
    );

    let entrada = EntradaRequisicao {
        metodo: "GET".to_string(),
        url: "https://a.example.org/".to_string(),
        cabecalhos: vec![
            ("A".to_string(), "{{secret:FULL}}".to_string()),
            ("B".to_string(), "{{secret:OTHER}}".to_string()),
        ],
        corpo: None,
    };
    let p = preparar(&entrada, &[s_full, s_other], &[], &OpcoesPreparo::default()).unwrap();
    assert!(p.precisa_aprovacao);
}

// security.test.ts: "still refuses plain http and the placement rules"
#[test]
fn teste_full_access_ainda_recusa_http_simples_e_regras_de_posicao() {
    let s = criar_segredo(
        "FULL",
        None,
        "v",
        vec![],
        false,
        false,
        false,
        true,
        Aprovacao::Never,
    );
    let entrada_http = EntradaRequisicao {
        metodo: "GET".to_string(),
        url: "http://anything.example.org/".to_string(),
        cabecalhos: vec![("Authorization".to_string(), "{{secret:FULL}}".to_string())],
        corpo: None,
    };
    assert_eq!(
        preparar(&entrada_http, from_ref(&s), &[], &OpcoesPreparo::default())
            .unwrap_err()
            .codigo,
        CodigoPolitica::InsecureScheme
    );

    let entrada_url = EntradaRequisicao {
        metodo: "GET".to_string(),
        url: "https://a.example.org/?t={{secret:FULL}}".to_string(),
        cabecalhos: vec![],
        corpo: None,
    };
    assert_eq!(
        preparar(&entrada_url, from_ref(&s), &[], &OpcoesPreparo::default())
            .unwrap_err()
            .codigo,
        CodigoPolitica::PlacementNotAllowed
    );
}

// security.test.ts: "follows redirects to another https origin"
#[test]
fn teste_full_access_segue_redirecionamento_outra_origem_https() {
    let s = criar_segredo(
        "FULL",
        None,
        "v",
        vec![],
        false,
        false,
        true,
        true,
        Aprovacao::Never,
    );
    let entrada = EntradaRequisicao {
        metodo: "GET".to_string(),
        url: "https://a.example.org/x".to_string(),
        cabecalhos: vec![("Authorization".to_string(), "{{secret:FULL}}".to_string())],
        corpo: None,
    };
    let p = preparar(&entrada, from_ref(&s), &[], &OpcoesPreparo::default()).unwrap();
    assert_eq!(
        p.decisao_redirecionamento(
            &Url::parse("https://b.example.org/y").unwrap(),
            302,
            from_ref(&s),
            &[]
        ),
        DecisaoRedirecionamento::Seguir
    );
}

// ==========================================
// 6. Values (values.test.ts)
// ==========================================

// values.test.ts: "values in http_request: resolves them in headers, URL and body when the host is one of the value's own"
#[test]
fn teste_values_resolucao_headers_url_e_corpo() {
    let v_proj = criar_valor("PROJECT_KEY", "ACMEPROJ-77", vec!["acme.atlassian.net"]);
    let v_page = criar_valor("PAGE_SIZE", "250", vec![]);

    let entrada = EntradaRequisicao {
        metodo: "POST".to_string(),
        url: "https://acme.atlassian.net/rest/api/3/search?size={{secret:PAGE_SIZE}}".to_string(),
        cabecalhos: vec![(
            "X-Project".to_string(),
            "{{secret:PROJECT_KEY}}".to_string(),
        )],
        corpo: Some(r#"{"jql":"project = {{secret:PROJECT_KEY}}"}"#.to_string()),
    };
    let p = preparar(&entrada, &[], &[v_proj, v_page], &OpcoesPreparo::default()).unwrap();
    assert_eq!(
        p.url.as_str(),
        "https://acme.atlassian.net/rest/api/3/search?size=250"
    );
    assert_eq!(p.cabecalhos[0].1.as_str(), "ACMEPROJ-77");
    assert_eq!(
        p.corpo.as_ref().unwrap().as_str(),
        r#"{"jql":"project = ACMEPROJ-77"}"#
    );
    // PAGE_SIZE não tem hosts permitidos configurados, logo fica fora do host e exige aprovação
    assert_eq!(p.valores_fora_do_host, vec!["PAGE_SIZE"]);
    assert!(p.precisa_aprovacao);
}

// values.test.ts: "values in http_request: asks for approval when the host is outside the value's allowed hosts"
#[test]
fn teste_values_exige_aprovacao_fora_do_host() {
    let v = criar_valor("PROJECT_KEY", "ACMEPROJ-77", vec!["acme.atlassian.net"]);
    let entrada = EntradaRequisicao {
        metodo: "GET".to_string(),
        url: "https://elsewhere.example.com/x".to_string(),
        cabecalhos: vec![(
            "X-Project".to_string(),
            "{{secret:PROJECT_KEY}}".to_string(),
        )],
        corpo: None,
    };
    let p = preparar(&entrada, &[], &[v], &OpcoesPreparo::default()).unwrap();
    assert!(p.precisa_aprovacao);
    assert_eq!(p.valores_fora_do_host, vec!["PROJECT_KEY"]);
}

// values.test.ts: "values in http_request: only goes over https, and never follows a redirect to another origin once approved for one"
#[test]
fn teste_values_apenas_https_e_trava_redirecionamento_apos_aprovado() {
    let v = criar_valor("PROJECT_KEY", "ACMEPROJ-77", vec!["acme.atlassian.net"]);
    let entrada_http = EntradaRequisicao {
        metodo: "GET".to_string(),
        url: "http://acme.atlassian.net/x".to_string(),
        cabecalhos: vec![("X-P".to_string(), "{{secret:PROJECT_KEY}}".to_string())],
        corpo: None,
    };
    let err = preparar(&entrada_http, &[], from_ref(&v), &OpcoesPreparo::default()).unwrap_err();
    assert_eq!(err.codigo, CodigoPolitica::InsecureScheme);

    let entrada_fora = EntradaRequisicao {
        metodo: "GET".to_string(),
        url: "https://elsewhere.example.com/x".to_string(),
        cabecalhos: vec![("X-P".to_string(), "{{secret:PROJECT_KEY}}".to_string())],
        corpo: None,
    };
    let p = preparar(&entrada_fora, &[], from_ref(&v), &OpcoesPreparo::default()).unwrap();
    // Aprovado para elsewhere.example.com, segue na mesma origem mas para em outra origem
    assert_eq!(
        p.decisao_redirecionamento(
            &Url::parse("https://elsewhere.example.com/other").unwrap(),
            302,
            &[],
            from_ref(&v)
        ),
        DecisaoRedirecionamento::Seguir
    );
    assert_eq!(
        p.decisao_redirecionamento(
            &Url::parse("https://evil.example.org/y").unwrap(),
            302,
            &[],
            from_ref(&v)
        ),
        DecisaoRedirecionamento::Parar
    );
}

// values.test.ts: "masking values: masks a value of 6 characters or more, and not a shorter one"
#[test]
fn teste_mascara_values_minimo_6_caracteres() {
    let v_six = criar_valor("SIX", "abcdef", vec![]);
    let v_five = criar_valor("FIVE", "vwxyz", vec![]);
    let red = Redator::de_cofre(&[], &[v_six, v_five], MASCARA_INSPECTOR);

    let (out1, c1) = red.redigir("a abcdef b");
    assert_eq!(out1, "a [REDACTED] b");
    assert_eq!(c1, 1);

    let (out2, c2) = red.redigir("a vwxyz b");
    assert_eq!(out2, "a vwxyz b");
    assert_eq!(c2, 0);

    let (out3, c3) = red.redigir(&format!("b64 {}", codificar_base64_utf8("abcdef")));
    assert_eq!(out3, "b64 [REDACTED]");
    assert_eq!(c3, 1);
}

// values.test.ts: "corpo_cru recusa corpo com valor guardado (secret_in_body)"
#[test]
fn teste_corpo_cru_recusa_com_secret_in_body() {
    let s = criar_segredo(
        "SECRET_TOKEN",
        None,
        "super-secret-valor-1234",
        vec!["api.example.com"],
        false,
        false,
        false,
        false,
        Aprovacao::Never,
    );
    let entrada = EntradaRequisicao {
        metodo: "POST".to_string(),
        url: "https://api.example.com/upload".to_string(),
        cabecalhos: vec![],
        corpo: Some("conteudo com super-secret-valor-1234 inserido".to_string()),
    };
    let err = preparar(
        &entrada,
        &[s],
        &[],
        &OpcoesPreparo {
            permitir_url_e_corpo: false,
            corpo_cru: true,
        },
    )
    .unwrap_err();
    assert_eq!(err.codigo, CodigoPolitica::SecretInBody);
    assert_eq!(
        err.mensagem,
        "The body contains the value of a secret in Environment Keys, so it was not sent. Remove the value from the body."
    );
}
