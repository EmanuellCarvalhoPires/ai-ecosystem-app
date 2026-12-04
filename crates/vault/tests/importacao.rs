use std::fs;
use std::path::{Path, PathBuf};

use ai_ecosystem_core::cripto::Chave;
use ai_ecosystem_vault::cofre::CofreArquivo;
use ai_ecosystem_vault::erros::ErroSegredos;
use ai_ecosystem_vault::importacao::{
    caminho_vault_plugin, importar_do_plugin, ler_vault_plugin, plugin_tem_cofre,
};
use ai_ecosystem_vault::modelo::{TipoSegredo, TipoValor};
use tempfile::TempDir;

const SENHA_TESTE: &str = "senha-de-teste-plugin";
const CODIGO_RECUPERACAO_TESTE: &str = "83D7-CC18-9BCF-703C-5FE7-1B72-B511-12BE";

fn caminho_fixture(nome: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests")
        .join("fixtures")
        .join(nome)
}

#[test]
fn test_ler_fixtures_com_senha() {
    let fixtures = ["vault-v2.enc", "vault-v2-recuperacao.enc", "vault-v1.enc"];

    for fixture in fixtures {
        let caminho = caminho_fixture(fixture);
        assert!(caminho.exists(), "fixture deve existir: {:?}", caminho);

        // 1. Abre com senha correta
        let (segredos, valores) =
            ler_vault_plugin(&caminho, SENHA_TESTE).expect("deve abrir fixture com senha correta");

        assert_eq!(
            segredos.len(),
            3,
            "fixture {} deve conter 3 segredos",
            fixture
        );
        assert_eq!(
            valores.len(),
            2,
            "fixture {} deve conter 2 valores",
            fixture
        );

        // Confere TESTE_TOKEN
        let token = segredos
            .iter()
            .find(|s| s.nome == "TESTE_TOKEN")
            .expect("deve conter TESTE_TOKEN");
        assert_eq!(token.tipo, TipoSegredo::Token);
        assert_eq!(token.hosts_permitidos, vec!["api.exemplo.com"]);
        assert!(!token.qualquer_host);
        assert_eq!(token.valor.expor(), "valor-de-teste-0000000000000001");

        // Confere TESTE_BASIC
        let basic = segredos
            .iter()
            .find(|s| s.nome == "TESTE_BASIC")
            .expect("deve conter TESTE_BASIC");
        assert_eq!(basic.tipo, TipoSegredo::Basic);
        assert_eq!(
            basic.usuario.as_ref().map(|u| u.expor()),
            Some("usuario@exemplo.com")
        );
        assert_eq!(basic.hosts_permitidos, vec!["api.exemplo.com"]);
        assert_eq!(basic.valor.expor(), "valor-de-teste-0000000000000002");

        // Confere TESTE_BEARER
        let bearer = segredos
            .iter()
            .find(|s| s.nome == "TESTE_BEARER")
            .expect("deve conter TESTE_BEARER");
        assert_eq!(bearer.tipo, TipoSegredo::Bearer);
        assert!(bearer.qualquer_host);
        assert_eq!(bearer.valor.expor(), "valor-de-teste-0000000000000003");

        // Confere TESTE_URL
        let val_url = valores
            .iter()
            .find(|v| v.nome == "TESTE_URL")
            .expect("deve conter TESTE_URL");
        assert_eq!(val_url.tipo, TipoValor::Url);
        assert_eq!(val_url.hosts_permitidos, vec!["api.exemplo.com"]);
        assert_eq!(val_url.valor.expor(), "valor-de-teste-0000000000000004");

        // Confere TESTE_SENHA
        let val_senha = valores
            .iter()
            .find(|v| v.nome == "TESTE_SENHA")
            .expect("deve conter TESTE_SENHA");
        assert_eq!(val_senha.tipo, TipoValor::Senha);
        assert_eq!(val_senha.hosts_permitidos, vec!["api.exemplo.com"]);
        assert_eq!(val_senha.valor.expor(), "valor-de-teste-0000000000000005");

        // 2. Senha errada deve retornar SenhaPluginNaoAbre
        let err = ler_vault_plugin(&caminho, "senha-completamente-errada")
            .expect_err("senha errada deve falhar");
        assert!(
            matches!(err, ErroSegredos::SenhaPluginNaoAbre),
            "esperado SenhaPluginNaoAbre para fixture {}, obteve {:?}",
            fixture,
            err
        );
    }
}

#[test]
fn test_abrir_com_codigo_recuperacao() {
    let caminho = caminho_fixture("vault-v2-recuperacao.enc");

    // Abre com o código formatado com hífens
    let (segredos, valores) = ler_vault_plugin(&caminho, CODIGO_RECUPERACAO_TESTE)
        .expect("deve abrir com código de recuperação formatado");
    assert_eq!(segredos.len(), 3);
    assert_eq!(valores.len(), 2);

    // Abre com o código em minúsculas e sem hífens
    let codigo_limpo = CODIGO_RECUPERACAO_TESTE.replace('-', "").to_lowercase();
    let (segredos2, valores2) = ler_vault_plugin(&caminho, &codigo_limpo)
        .expect("deve abrir com código de recuperação sem hífens e minúsculo");
    assert_eq!(segredos2.len(), 3);
    assert_eq!(valores2.len(), 2);

    // Código inválido deve falhar
    let err = ler_vault_plugin(&caminho, "0000-0000-0000-0000-0000-0000-0000-0000")
        .expect_err("código errado deve falhar");
    assert!(matches!(err, ErroSegredos::SenhaPluginNaoAbre));

    // Arquivo v2 sem recuperação não abre com o código
    let caminho_sem_rec = caminho_fixture("vault-v2.enc");
    let err_sem_rec = ler_vault_plugin(&caminho_sem_rec, CODIGO_RECUPERACAO_TESTE)
        .expect_err("v2 sem recuperação não deve abrir com código");
    assert!(matches!(err_sem_rec, ErroSegredos::SenhaPluginNaoAbre));
}

#[test]
fn test_aad_protege_cabecalho() {
    let caminho = caminho_fixture("vault-v2.enc");
    let conteudo_original = fs::read_to_string(&caminho).expect("lê fixture original");
    let mut envelope: serde_json::Value =
        serde_json::from_str(&conteudo_original).expect("parse JSON da fixture");

    let temp_dir = TempDir::new().expect("cria temp dir");

    // Caso 1: altera params.iterations de 1000 para 2000 no JSON
    envelope["kdf"]["params"]["iterations"] = serde_json::json!(2000);
    let caminho_tamper_iterations = temp_dir.path().join("vault-tamper-it.enc");
    fs::write(
        &caminho_tamper_iterations,
        serde_json::to_string_pretty(&envelope).unwrap(),
    )
    .unwrap();

    let err_it = ler_vault_plugin(&caminho_tamper_iterations, SENHA_TESTE)
        .expect_err("alterar iterations deve invalidar autenticação AAD");
    assert!(
        matches!(err_it, ErroSegredos::SenhaPluginNaoAbre),
        "esperado SenhaPluginNaoAbre após adulterar iterations, obteve {:?}",
        err_it
    );

    // Caso 2: restaura iterations e altera o salt
    envelope["kdf"]["params"]["iterations"] = serde_json::json!(1000);
    let salt_original = envelope["kdf"]["salt"].as_str().unwrap();
    // Altera o primeiro caractere do salt em base64
    let mut salt_modificado = salt_original.to_string();
    if salt_modificado.starts_with('A') {
        salt_modificado.replace_range(0..1, "B");
    } else {
        salt_modificado.replace_range(0..1, "A");
    }
    envelope["kdf"]["salt"] = serde_json::json!(salt_modificado);

    let caminho_tamper_salt = temp_dir.path().join("vault-tamper-salt.enc");
    fs::write(
        &caminho_tamper_salt,
        serde_json::to_string_pretty(&envelope).unwrap(),
    )
    .unwrap();

    let err_salt = ler_vault_plugin(&caminho_tamper_salt, SENHA_TESTE)
        .expect_err("alterar salt deve falhar na autenticação AAD ou derivação");
    assert!(
        matches!(err_salt, ErroSegredos::SenhaPluginNaoAbre),
        "esperado SenhaPluginNaoAbre após adulterar salt, obteve {:?}",
        err_salt
    );
}

#[test]
fn test_importar_do_plugin_e_repeticao() {
    let temp_cofre = TempDir::new().expect("cria temp dir para cofre obsidian");
    let pasta_plugin = temp_cofre
        .path()
        .join(".obsidian")
        .join("plugins")
        .join("environment-variables");
    fs::create_dir_all(&pasta_plugin).expect("cria pasta do plugin");

    let caminho_vault = pasta_plugin.join("vault.enc");
    fs::copy(caminho_fixture("vault-v2.enc"), &caminho_vault).expect("copia fixture");

    assert!(plugin_tem_cofre(temp_cofre.path()));
    assert_eq!(caminho_vault_plugin(temp_cofre.path()), caminho_vault);

    // Cria cofre de destino do app em outra pasta temporária
    let temp_dados = TempDir::new().expect("cria temp dir para dados do app");
    let chave_app = Chave::de_bytes([7u8; 32]);
    let (mut cofre_app, _) =
        CofreArquivo::criar(temp_dados.path(), &chave_app).expect("cria cofre do app");

    // 1. Primeira importação: importa 3 segredos e 2 Values
    let relatorio1 = importar_do_plugin(temp_cofre.path(), SENHA_TESTE, &mut cofre_app)
        .expect("primeira importação com sucesso");
    assert_eq!(relatorio1.segredos_importados, 3);
    assert_eq!(relatorio1.valores_importados, 2);
    assert!(relatorio1.ignorados.is_empty());

    assert_eq!(cofre_app.segredos().len(), 3);
    assert_eq!(cofre_app.valores().len(), 2);

    // 2. Repetição da importação: nenhum item novo importado, 5 ignorados
    let relatorio2 = importar_do_plugin(temp_cofre.path(), SENHA_TESTE, &mut cofre_app)
        .expect("segunda importação deve processar sem erro");
    assert_eq!(relatorio2.segredos_importados, 0);
    assert_eq!(relatorio2.valores_importados, 0);
    assert_eq!(relatorio2.ignorados.len(), 5);

    let mut nomes_esperados = vec![
        "TESTE_TOKEN",
        "TESTE_BASIC",
        "TESTE_BEARER",
        "TESTE_URL",
        "TESTE_SENHA",
    ];
    nomes_esperados.sort();
    let mut nomes_ignorados = relatorio2.ignorados;
    nomes_ignorados.sort();
    assert_eq!(nomes_ignorados, nomes_esperados);

    // Verifica que o cofre do app mantém exatamente os 3 segredos e 2 Values
    assert_eq!(cofre_app.segredos().len(), 3);
    assert_eq!(cofre_app.valores().len(), 2);
}

#[test]
fn test_plugin_sem_cofre_retorna_erro() {
    let temp_cofre = TempDir::new().expect("cria temp dir vazio");
    assert!(!plugin_tem_cofre(temp_cofre.path()));

    let temp_dados = TempDir::new().expect("cria temp dir para dados");
    let chave_app = Chave::de_bytes([7u8; 32]);
    let (mut cofre_app, _) =
        CofreArquivo::criar(temp_dados.path(), &chave_app).expect("cria cofre");

    let err = importar_do_plugin(temp_cofre.path(), SENHA_TESTE, &mut cofre_app)
        .expect_err("deve falhar se plugin não tem cofre");

    match err {
        ErroSegredos::PluginSemCofre(caminho) => {
            assert!(caminho.contains("vault.enc"));
        }
        outro => panic!("esperado PluginSemCofre, obteve {:?}", outro),
    }
}

#[test]
#[ignore]
fn importa_vault_real() {
    let senha = match std::env::var("AIE_SENHA_PLUGIN") {
        Ok(s) if !s.is_empty() => s,
        _ => {
            println!("AIE_SENHA_PLUGIN não definida; teste ignorado.");
            return;
        }
    };

    let caminho = Path::new(
        r"C:\Users\Pessoa\Documents\Cofre\.obsidian\plugins\environment-variables\vault.enc",
    );
    if !caminho.exists() {
        println!("Arquivo do cofre real não encontrado em {:?}", caminho);
        return;
    }

    let (segredos, valores) = ler_vault_plugin(caminho, &senha).expect("falha ao ler cofre real");
    println!("segredos: {}, valores: {}", segredos.len(), valores.len());
}
