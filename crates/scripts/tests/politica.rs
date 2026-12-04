//! Testes da política de execução de scripts, descoberta de interpretadores e scripts declarados.

use ai_ecosystem_scripts::declarados::{coletar_declarados, listar_scripts};
use ai_ecosystem_scripts::interpretador::{montar_args, resolver, AmbienteBusca};
use ai_ecosystem_scripts::linguagem::Linguagem;
use ai_ecosystem_scripts::politica::{validar, ParametrosPolitica, PedidoExecucao};
use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::time::Duration;

#[test]
fn recusa_codigo_inline_com_restricoes() {
    let cofre = tempfile::tempdir().unwrap();
    let pedido = PedidoExecucao {
        linguagem: Linguagem::Python,
        caminho_script: None,
        codigo: Some("print('ola')".into()),
        args: vec![],
        cwd: None,
        timeout_segundos: None,
        env: BTreeMap::new(),
    };
    let param = ParametrosPolitica {
        pasta_cofre: cofre.path(),
        restricoes_ligadas: true,
        pastas_permitidas: &[],
        declarados: &[],
        timeout_maximo_segundos: 300,
        segredos_disponiveis: true,
        segredos_travados: false,
    };

    let res = validar(&pedido, &param);
    assert!(res.is_err());
    let recusa = res.unwrap_err();
    assert_eq!(recusa.codigo, "inline-refused");
}

#[test]
fn aceita_codigo_inline_sem_restricoes() {
    let cofre = tempfile::tempdir().unwrap();
    let pedido = PedidoExecucao {
        linguagem: Linguagem::Python,
        caminho_script: None,
        codigo: Some("print('ola')".into()),
        args: vec![],
        cwd: None,
        timeout_segundos: None,
        env: BTreeMap::new(),
    };
    let param = ParametrosPolitica {
        pasta_cofre: cofre.path(),
        restricoes_ligadas: false,
        pastas_permitidas: &[],
        declarados: &[],
        timeout_maximo_segundos: 300,
        segredos_disponiveis: true,
        segredos_travados: false,
    };

    let plano = validar(&pedido, &param).expect("deveria aceitar inline sem restrições");
    assert_eq!(plano.codigo, Some("print('ola')".into()));
    assert_eq!(plano.alvo_exibicao, "inline (python)");
    assert!(plano.sem_restricoes);
    assert_eq!(plano.cwd_abs, cofre.path());
}

#[test]
fn recusa_env_perigosa_com_restricoes() {
    let cofre = tempfile::tempdir().unwrap();
    let mut env = BTreeMap::new();
    env.insert("PYTHONPATH".into(), "C:\\malicioso".into());

    let pedido = PedidoExecucao {
        linguagem: Linguagem::Python,
        caminho_script: Some("scripts/x.py".into()),
        codigo: None,
        args: vec![],
        cwd: None,
        timeout_segundos: None,
        env,
    };
    let param = ParametrosPolitica {
        pasta_cofre: cofre.path(),
        restricoes_ligadas: true,
        pastas_permitidas: &["scripts".into()],
        declarados: &[],
        timeout_maximo_segundos: 300,
        segredos_disponiveis: true,
        segredos_travados: false,
    };

    let res = validar(&pedido, &param);
    assert!(res.is_err());
    let recusa = res.unwrap_err();
    assert_eq!(recusa.codigo, "env-key-refused");
}

#[test]
fn aceita_env_perigosa_sem_restricoes() {
    let cofre = tempfile::tempdir().unwrap();
    let script_abs = cofre.path().join("x.py");
    fs::write(&script_abs, "print('ok')").unwrap();

    let mut env = BTreeMap::new();
    env.insert("PYTHONPATH".into(), "C:\\custom".into());

    let pedido = PedidoExecucao {
        linguagem: Linguagem::Python,
        caminho_script: Some("x.py".into()),
        codigo: None,
        args: vec![],
        cwd: None,
        timeout_segundos: None,
        env,
    };
    let param = ParametrosPolitica {
        pasta_cofre: cofre.path(),
        restricoes_ligadas: false,
        pastas_permitidas: &[],
        declarados: &[],
        timeout_maximo_segundos: 300,
        segredos_disponiveis: true,
        segredos_travados: false,
    };

    let plano = validar(&pedido, &param).expect("deveria aceitar env perigosa sem restrições");
    assert!(plano.env.contains_key("PYTHONPATH"));
    assert!(plano.sem_restricoes);
}

#[test]
fn recusa_caminho_absoluto_com_restricoes() {
    let cofre = tempfile::tempdir().unwrap();
    let pedido = PedidoExecucao {
        linguagem: Linguagem::Python,
        caminho_script: Some("C:\\Windows\\System32\\calc.py".into()),
        codigo: None,
        args: vec![],
        cwd: None,
        timeout_segundos: None,
        env: BTreeMap::new(),
    };
    let param = ParametrosPolitica {
        pasta_cofre: cofre.path(),
        restricoes_ligadas: true,
        pastas_permitidas: &["scripts".into()],
        declarados: &[],
        timeout_maximo_segundos: 300,
        segredos_disponiveis: true,
        segredos_travados: false,
    };

    let res = validar(&pedido, &param);
    assert!(res.is_err());
    assert_eq!(res.unwrap_err().codigo, "path-not-allowed");
}

#[test]
fn recusa_caminho_fora_do_cofre() {
    let cofre = tempfile::tempdir().unwrap();
    let pedido = PedidoExecucao {
        linguagem: Linguagem::Python,
        caminho_script: Some("../x.py".into()),
        codigo: None,
        args: vec![],
        cwd: None,
        timeout_segundos: None,
        env: BTreeMap::new(),
    };
    let param = ParametrosPolitica {
        pasta_cofre: cofre.path(),
        restricoes_ligadas: true,
        pastas_permitidas: &["scripts".into()],
        declarados: &[],
        timeout_maximo_segundos: 300,
        segredos_disponiveis: true,
        segredos_travados: false,
    };

    let res = validar(&pedido, &param);
    assert!(res.is_err());
    assert_eq!(res.unwrap_err().codigo, "path-not-allowed");
}

#[test]
fn recusa_script_fora_das_pastas() {
    let cofre = tempfile::tempdir().unwrap();
    let knowledge = cofre.path().join("Knowledge");
    fs::create_dir_all(&knowledge).unwrap();
    fs::write(knowledge.join("x.py"), "print(1)").unwrap();

    let pedido = PedidoExecucao {
        linguagem: Linguagem::Python,
        caminho_script: Some("Knowledge/x.py".into()),
        codigo: None,
        args: vec![],
        cwd: None,
        timeout_segundos: None,
        env: BTreeMap::new(),
    };
    let param = ParametrosPolitica {
        pasta_cofre: cofre.path(),
        restricoes_ligadas: true,
        pastas_permitidas: &["scripts".into()],
        declarados: &[],
        timeout_maximo_segundos: 300,
        segredos_disponiveis: true,
        segredos_travados: false,
    };

    let res = validar(&pedido, &param);
    assert!(res.is_err());
    assert_eq!(res.unwrap_err().codigo, "path-not-allowed");
}

#[test]
fn aceita_script_em_pasta_permitida() {
    let cofre = tempfile::tempdir().unwrap();
    let scripts = cofre.path().join("scripts");
    fs::create_dir_all(&scripts).unwrap();
    fs::write(scripts.join("x.py"), "print('ok')").unwrap();

    let pedido = PedidoExecucao {
        linguagem: Linguagem::Python,
        caminho_script: Some("scripts/x.py".into()),
        codigo: None,
        args: vec![],
        cwd: None,
        timeout_segundos: None,
        env: BTreeMap::new(),
    };
    let param = ParametrosPolitica {
        pasta_cofre: cofre.path(),
        restricoes_ligadas: true,
        pastas_permitidas: &["scripts".into()],
        declarados: &[],
        timeout_maximo_segundos: 300,
        segredos_disponiveis: true,
        segredos_travados: false,
    };

    let plano = validar(&pedido, &param).expect("deve aceitar script em pasta permitida");
    assert_eq!(plano.alvo_exibicao, "scripts/x.py");
}

#[test]
fn aceita_script_declarado() {
    let cofre = tempfile::tempdir().unwrap();
    let avulso = cofre.path().join("avulso");
    fs::create_dir_all(&avulso).unwrap();
    fs::write(avulso.join("x.py"), "print('ok')").unwrap();

    let pedido = PedidoExecucao {
        linguagem: Linguagem::Python,
        caminho_script: Some("avulso/x.py".into()),
        codigo: None,
        args: vec![],
        cwd: None,
        timeout_segundos: None,
        env: BTreeMap::new(),
    };
    let param = ParametrosPolitica {
        pasta_cofre: cofre.path(),
        restricoes_ligadas: true,
        pastas_permitidas: &["scripts".into()],
        declarados: &["avulso/x.py".into()],
        timeout_maximo_segundos: 300,
        segredos_disponiveis: true,
        segredos_travados: false,
    };

    let plano = validar(&pedido, &param).expect("deve aceitar script declarado");
    assert_eq!(plano.alvo_exibicao, "avulso/x.py");
}

#[test]
fn pasta_permitida_nao_casa_prefixo_parcial() {
    let cofre = tempfile::tempdir().unwrap();
    let scripts2 = cofre.path().join("scripts2");
    fs::create_dir_all(&scripts2).unwrap();
    fs::write(scripts2.join("x.py"), "print('ok')").unwrap();

    let pedido = PedidoExecucao {
        linguagem: Linguagem::Python,
        caminho_script: Some("scripts2/x.py".into()),
        codigo: None,
        args: vec![],
        cwd: None,
        timeout_segundos: None,
        env: BTreeMap::new(),
    };
    let param = ParametrosPolitica {
        pasta_cofre: cofre.path(),
        restricoes_ligadas: true,
        pastas_permitidas: &["scripts".into()],
        declarados: &[],
        timeout_maximo_segundos: 300,
        segredos_disponiveis: true,
        segredos_travados: false,
    };

    let res = validar(&pedido, &param);
    assert!(res.is_err());
    assert_eq!(res.unwrap_err().codigo, "path-not-allowed");
}

#[cfg(windows)]
#[test]
fn pasta_permitida_sem_diferenca_de_caixa() {
    let cofre = tempfile::tempdir().unwrap();
    let scripts = cofre.path().join("Scripts");
    fs::create_dir_all(&scripts).unwrap();
    fs::write(scripts.join("X.PY"), "print('ok')").unwrap();

    let pedido = PedidoExecucao {
        linguagem: Linguagem::Python,
        caminho_script: Some("Scripts/X.PY".into()),
        codigo: None,
        args: vec![],
        cwd: None,
        timeout_segundos: None,
        env: BTreeMap::new(),
    };
    let param = ParametrosPolitica {
        pasta_cofre: cofre.path(),
        restricoes_ligadas: true,
        pastas_permitidas: &["scripts".into()],
        declarados: &[],
        timeout_maximo_segundos: 300,
        segredos_disponiveis: true,
        segredos_travados: false,
    };

    let plano = validar(&pedido, &param).expect("deve aceitar independente de caixa no Windows");
    assert_eq!(plano.alvo_exibicao, "Scripts/X.PY");
}

#[test]
fn recusa_extensao_errada() {
    let cofre = tempfile::tempdir().unwrap();
    let scripts = cofre.path().join("scripts");
    fs::create_dir_all(&scripts).unwrap();
    fs::write(scripts.join("x.js"), "console.log(1)").unwrap();

    let pedido = PedidoExecucao {
        linguagem: Linguagem::Python,
        caminho_script: Some("scripts/x.js".into()),
        codigo: None,
        args: vec![],
        cwd: None,
        timeout_segundos: None,
        env: BTreeMap::new(),
    };
    let param = ParametrosPolitica {
        pasta_cofre: cofre.path(),
        restricoes_ligadas: true,
        pastas_permitidas: &["scripts".into()],
        declarados: &[],
        timeout_maximo_segundos: 300,
        segredos_disponiveis: true,
        segredos_travados: false,
    };

    let res = validar(&pedido, &param);
    assert!(res.is_err());
    assert_eq!(res.unwrap_err().codigo, "extension-mismatch");
}

#[test]
fn script_inexistente() {
    let cofre = tempfile::tempdir().unwrap();
    let scripts = cofre.path().join("scripts");
    fs::create_dir_all(&scripts).unwrap();

    let pedido = PedidoExecucao {
        linguagem: Linguagem::Python,
        caminho_script: Some("scripts/fantasma.py".into()),
        codigo: None,
        args: vec![],
        cwd: None,
        timeout_segundos: None,
        env: BTreeMap::new(),
    };
    let param = ParametrosPolitica {
        pasta_cofre: cofre.path(),
        restricoes_ligadas: true,
        pastas_permitidas: &["scripts".into()],
        declarados: &[],
        timeout_maximo_segundos: 300,
        segredos_disponiveis: true,
        segredos_travados: false,
    };

    let res = validar(&pedido, &param);
    assert!(res.is_err());
    assert_eq!(res.unwrap_err().codigo, "script-not-found");
}

#[test]
fn recusa_cwd_absoluto_e_fora() {
    let cofre = tempfile::tempdir().unwrap();
    let scripts = cofre.path().join("scripts");
    fs::create_dir_all(&scripts).unwrap();
    fs::write(scripts.join("x.py"), "print(1)").unwrap();

    let param = ParametrosPolitica {
        pasta_cofre: cofre.path(),
        restricoes_ligadas: true,
        pastas_permitidas: &["scripts".into()],
        declarados: &[],
        timeout_maximo_segundos: 300,
        segredos_disponiveis: true,
        segredos_travados: false,
    };

    // Absoluto
    let pedido_abs = PedidoExecucao {
        linguagem: Linguagem::Python,
        caminho_script: Some("scripts/x.py".into()),
        codigo: None,
        args: vec![],
        cwd: Some("C:\\Windows".into()),
        timeout_segundos: None,
        env: BTreeMap::new(),
    };
    let res_abs = validar(&pedido_abs, &param);
    assert!(res_abs.is_err());
    assert_eq!(res_abs.unwrap_err().codigo, "cwd-not-allowed");

    // Fora do cofre via ..
    let pedido_fora = PedidoExecucao {
        linguagem: Linguagem::Python,
        caminho_script: Some("scripts/x.py".into()),
        codigo: None,
        args: vec![],
        cwd: Some("../outro".into()),
        timeout_segundos: None,
        env: BTreeMap::new(),
    };
    let res_fora = validar(&pedido_fora, &param);
    assert!(res_fora.is_err());
    assert_eq!(res_fora.unwrap_err().codigo, "cwd-not-allowed");
}

#[test]
fn cwd_inexistente() {
    let cofre = tempfile::tempdir().unwrap();
    let scripts = cofre.path().join("scripts");
    fs::create_dir_all(&scripts).unwrap();
    fs::write(scripts.join("x.py"), "print(1)").unwrap();

    let pedido = PedidoExecucao {
        linguagem: Linguagem::Python,
        caminho_script: Some("scripts/x.py".into()),
        codigo: None,
        args: vec![],
        cwd: Some("pasta_inexistente".into()),
        timeout_segundos: None,
        env: BTreeMap::new(),
    };
    let param = ParametrosPolitica {
        pasta_cofre: cofre.path(),
        restricoes_ligadas: true,
        pastas_permitidas: &["scripts".into()],
        declarados: &[],
        timeout_maximo_segundos: 300,
        segredos_disponiveis: true,
        segredos_travados: false,
    };

    let res = validar(&pedido, &param);
    assert!(res.is_err());
    assert_eq!(res.unwrap_err().codigo, "cwd-not-found");
}

#[test]
fn timeout_limitado_ao_maximo() {
    let cofre = tempfile::tempdir().unwrap();
    let scripts = cofre.path().join("scripts");
    fs::create_dir_all(&scripts).unwrap();
    fs::write(scripts.join("x.py"), "print(1)").unwrap();

    let pedido = PedidoExecucao {
        linguagem: Linguagem::Python,
        caminho_script: Some("scripts/x.py".into()),
        codigo: None,
        args: vec![],
        cwd: None,
        timeout_segundos: Some(9999),
        env: BTreeMap::new(),
    };
    let param = ParametrosPolitica {
        pasta_cofre: cofre.path(),
        restricoes_ligadas: true,
        pastas_permitidas: &["scripts".into()],
        declarados: &[],
        timeout_maximo_segundos: 300,
        segredos_disponiveis: true,
        segredos_travados: false,
    };

    let plano = validar(&pedido, &param).expect("deve validar");
    assert_eq!(plano.timeout, Duration::from_secs(300));
}

#[test]
fn timeout_padrao_e_o_maximo() {
    let cofre = tempfile::tempdir().unwrap();
    let scripts = cofre.path().join("scripts");
    fs::create_dir_all(&scripts).unwrap();
    fs::write(scripts.join("x.py"), "print(1)").unwrap();

    let pedido = PedidoExecucao {
        linguagem: Linguagem::Python,
        caminho_script: Some("scripts/x.py".into()),
        codigo: None,
        args: vec![],
        cwd: None,
        timeout_segundos: None,
        env: BTreeMap::new(),
    };
    let param = ParametrosPolitica {
        pasta_cofre: cofre.path(),
        restricoes_ligadas: true,
        pastas_permitidas: &["scripts".into()],
        declarados: &[],
        timeout_maximo_segundos: 0, // 0 vira 300
        segredos_disponiveis: true,
        segredos_travados: false,
    };

    let plano = validar(&pedido, &param).expect("deve validar");
    assert_eq!(plano.timeout, Duration::from_secs(300));
}

#[test]
fn segredos_indisponiveis_e_travados() {
    let cofre = tempfile::tempdir().unwrap();
    let scripts = cofre.path().join("scripts");
    fs::create_dir_all(&scripts).unwrap();
    fs::write(scripts.join("x.py"), "print(1)").unwrap();

    let mut env = BTreeMap::new();
    env.insert("CHAVE".into(), "{{secret:API_KEY}}".into());

    let pedido = PedidoExecucao {
        linguagem: Linguagem::Python,
        caminho_script: Some("scripts/x.py".into()),
        codigo: None,
        args: vec![],
        cwd: None,
        timeout_segundos: None,
        env,
    };

    // Segredos indisponíveis
    let param_indisp = ParametrosPolitica {
        pasta_cofre: cofre.path(),
        restricoes_ligadas: true,
        pastas_permitidas: &["scripts".into()],
        declarados: &[],
        timeout_maximo_segundos: 300,
        segredos_disponiveis: false,
        segredos_travados: false,
    };
    let res_indisp = validar(&pedido, &param_indisp);
    assert!(res_indisp.is_err());
    assert_eq!(res_indisp.unwrap_err().codigo, "secrets-unavailable");

    // Segredos travados
    let param_trav = ParametrosPolitica {
        pasta_cofre: cofre.path(),
        restricoes_ligadas: true,
        pastas_permitidas: &["scripts".into()],
        declarados: &[],
        timeout_maximo_segundos: 300,
        segredos_disponiveis: true,
        segredos_travados: true,
    };
    let res_trav = validar(&pedido, &param_trav);
    assert!(res_trav.is_err());
    assert_eq!(res_trav.unwrap_err().codigo, "secrets-locked");
}

#[test]
fn sem_restricoes_aceita_absoluto() {
    let cofre = tempfile::tempdir().unwrap();
    let fora = tempfile::tempdir().unwrap();
    let script_fora = fora.path().join("avulso.py");
    fs::write(&script_fora, "print(1)").unwrap();

    let pedido = PedidoExecucao {
        linguagem: Linguagem::Python,
        caminho_script: Some(script_fora.to_string_lossy().into_owned()),
        codigo: None,
        args: vec![],
        cwd: None,
        timeout_segundos: None,
        env: BTreeMap::new(),
    };
    let param = ParametrosPolitica {
        pasta_cofre: cofre.path(),
        restricoes_ligadas: false,
        pastas_permitidas: &[],
        declarados: &[],
        timeout_maximo_segundos: 300,
        segredos_disponiveis: true,
        segredos_travados: false,
    };

    let plano = validar(&pedido, &param).expect("deve aceitar absoluto sem restrições");
    assert!(plano.sem_restricoes);
    assert_eq!(plano.script_abs, Some(script_fora));
}

#[test]
fn recusa_link_simbolico_que_escapa() {
    let cofre = tempfile::tempdir().unwrap();
    let fora = tempfile::tempdir().unwrap();
    let alvo_real = fora.path().join("perigo.py");
    fs::write(&alvo_real, "print(1)").unwrap();

    let scripts = cofre.path().join("scripts");
    fs::create_dir_all(&scripts).unwrap();
    let link_symlink = scripts.join("link.py");

    #[cfg(windows)]
    let res_link = std::os::windows::fs::symlink_file(&alvo_real, &link_symlink);
    #[cfg(not(windows))]
    let res_link = std::os::unix::fs::symlink(&alvo_real, &link_symlink);

    if let Err(e) = res_link {
        println!(
            "Não foi possível criar link simbólico (falta de privilégio no sistema): {}",
            e
        );
        return;
    }

    let pedido = PedidoExecucao {
        linguagem: Linguagem::Python,
        caminho_script: Some("scripts/link.py".into()),
        codigo: None,
        args: vec![],
        cwd: None,
        timeout_segundos: None,
        env: BTreeMap::new(),
    };
    let param = ParametrosPolitica {
        pasta_cofre: cofre.path(),
        restricoes_ligadas: true,
        pastas_permitidas: &["scripts".into()],
        declarados: &[],
        timeout_maximo_segundos: 300,
        segredos_disponiveis: true,
        segredos_travados: false,
    };

    let res = validar(&pedido, &param);
    assert!(res.is_err());
    assert_eq!(res.unwrap_err().codigo, "path-not-allowed");
}

#[test]
fn python_prefere_venv_do_cwd() {
    let cwd = PathBuf::from("C:\\projeto");
    let cofre = PathBuf::from("C:\\cofre");
    let venv_python = cwd.join(".venv").join("Scripts").join("python.exe");

    let amb = AmbienteBusca::novo(
        vec![PathBuf::from("C:\\Python312")],
        vec![".EXE".into()],
        BTreeMap::new(),
    );

    let existe = |p: &Path| -> bool { p == venv_python };

    let interp = resolver(Linguagem::Python, &cwd, &cofre, None, &amb, &existe)
        .expect("deve encontrar venv");
    assert_eq!(interp.comando, venv_python);
    assert!(interp.args_prefixo.is_empty());
}

#[test]
fn python_ignora_stub_windowsapps() {
    let cwd = PathBuf::from("C:\\projeto");
    let cofre = PathBuf::from("C:\\cofre");
    let stub = PathBuf::from("C:\\Users\\User\\AppData\\Local\\Microsoft\\WindowsApps\\python.exe");
    let python_real = PathBuf::from("C:\\Python312\\python.exe");

    let amb = AmbienteBusca::novo(
        vec![
            PathBuf::from("C:\\Users\\User\\AppData\\Local\\Microsoft\\WindowsApps"),
            PathBuf::from("C:\\Python312"),
        ],
        vec![".exe".into()],
        BTreeMap::new(),
    );

    let existe = |p: &Path| -> bool { p == stub || p == python_real };

    let interp = resolver(Linguagem::Python, &cwd, &cofre, None, &amb, &existe)
        .expect("deve encontrar python real ignorando stub");
    assert_eq!(interp.comando, python_real);
    assert!(interp.args_prefixo.is_empty());
}

#[test]
fn python_cai_para_py_launcher() {
    let cwd = PathBuf::from("C:\\projeto");
    let cofre = PathBuf::from("C:\\cofre");
    let stub = PathBuf::from("C:\\Users\\User\\AppData\\Local\\Microsoft\\WindowsApps\\python.exe");
    let py_launcher = PathBuf::from("C:\\Windows\\py.exe");

    let amb = AmbienteBusca::novo(
        vec![
            PathBuf::from("C:\\Users\\User\\AppData\\Local\\Microsoft\\WindowsApps"),
            PathBuf::from("C:\\Windows"),
        ],
        vec![".exe".into()],
        BTreeMap::new(),
    );

    let existe = |p: &Path| -> bool { p == stub || p == py_launcher };

    let interp = resolver(Linguagem::Python, &cwd, &cofre, None, &amb, &existe)
        .expect("deve cair para py launcher");
    assert_eq!(interp.comando, py_launcher);
    assert_eq!(interp.args_prefixo, vec!["-3"]);
}

#[test]
fn python_stub_como_ultimo_recurso() {
    let cwd = PathBuf::from("C:\\projeto");
    let cofre = PathBuf::from("C:\\cofre");
    let stub = PathBuf::from("C:\\Users\\User\\AppData\\Local\\Microsoft\\WindowsApps\\python.exe");

    let amb = AmbienteBusca::novo(
        vec![PathBuf::from(
            "C:\\Users\\User\\AppData\\Local\\Microsoft\\WindowsApps",
        )],
        vec![".exe".into()],
        BTreeMap::new(),
    );

    let existe = |p: &Path| -> bool { p == stub };

    let interp = resolver(Linguagem::Python, &cwd, &cofre, None, &amb, &existe)
        .expect("deve aceitar stub como último recurso");
    assert_eq!(interp.comando, stub);
    assert!(interp.args_prefixo.is_empty());
}

#[test]
fn sobrescrita_inexistente_e_erro() {
    let cwd = PathBuf::from("C:\\projeto");
    let cofre = PathBuf::from("C:\\cofre");
    let amb = AmbienteBusca::novo(vec![], vec![], BTreeMap::new());

    let res = resolver(
        Linguagem::Python,
        &cwd,
        &cofre,
        Some("C:\\inexistente\\python.exe"),
        &amb,
        &|_| false,
    );
    assert!(res.is_err());
    assert_eq!(
        res.unwrap_err(),
        "O interpretador de python configurado não foi encontrado: C:\\inexistente\\python.exe"
    );
}

#[test]
fn powershell_flags() {
    let script = Path::new("C:\\scripts\\teste.ps1");
    let args = vec!["-Param1".to_string(), "Valor1".to_string()];
    let res = montar_args(Linguagem::Powershell, script, &args, &[]);

    assert_eq!(
        res,
        vec![
            "-NoProfile",
            "-NonInteractive",
            "-ExecutionPolicy",
            "Bypass",
            "-File",
            "C:\\scripts\\teste.ps1",
            "-Param1",
            "Valor1"
        ]
    );
}

#[test]
fn bash_usa_barras() {
    let script = Path::new("C:\\scripts\\teste.sh");
    let args = vec!["arg1".to_string()];
    let res = montar_args(Linguagem::Bash, script, &args, &[]);

    assert_eq!(res, vec!["C:/scripts/teste.sh", "arg1"]);
}

#[test]
fn node_e_so_o_comando() {
    let node_path = PathBuf::from("C:\\Program Files\\nodejs\\node.exe");
    let amb = AmbienteBusca::novo(
        vec![PathBuf::from("C:\\Program Files\\nodejs")],
        vec![".exe".into()],
        BTreeMap::new(),
    );

    let existe = |p: &Path| -> bool { p == node_path };

    let interp = resolver(
        Linguagem::Node,
        Path::new("C:\\app"),
        Path::new("C:\\cofre"),
        None,
        &amb,
        &existe,
    )
    .expect("deve encontrar node");

    assert_eq!(interp.comando, node_path);
    assert!(interp.args_prefixo.is_empty());

    let script = Path::new("C:\\scripts\\app.js");
    let args = vec!["--port".to_string(), "3000".to_string()];
    let montados = montar_args(Linguagem::Node, script, &args, &interp.args_prefixo);
    assert_eq!(montados, vec!["C:\\scripts\\app.js", "--port", "3000"]);
}

#[test]
fn declarado_por_tag_e_script() {
    let cofre = tempfile::tempdir().unwrap();
    let nota = cofre.path().join("NotaTag.md");
    let conteudo = "---\nscript: scripts/meu_script.py\ntags:\n  - mcp/script\n---\nCorpo";
    fs::write(&nota, conteudo).unwrap();

    let declarados = coletar_declarados(cofre.path());
    assert_eq!(declarados, vec!["scripts/meu_script.py"]);
}

#[test]
fn declarado_por_script_id_e_path() {
    let cofre = tempfile::tempdir().unwrap();
    let nota = cofre.path().join("NotaId.md");
    let conteudo = "---\nscript_id: export-report\nscript_path: scripts/export.py\n---\nCorpo";
    fs::write(&nota, conteudo).unwrap();

    let declarados = coletar_declarados(cofre.path());
    assert_eq!(declarados, vec!["scripts/export.py"]);
}

#[test]
fn declarado_recusa_caminho_com_pontos() {
    let cofre = tempfile::tempdir().unwrap();
    let nota = cofre.path().join("NotaEscapa.md");
    let conteudo = "---\nscript: ../fora.py\ntags:\n  - mcp/script\n---\nCorpo";
    fs::write(&nota, conteudo).unwrap();

    let declarados = coletar_declarados(cofre.path());
    assert!(declarados.is_empty());
}

#[test]
fn listar_ordena_e_limita() {
    let cofre = tempfile::tempdir().unwrap();
    let scripts = cofre.path().join("scripts");
    fs::create_dir_all(&scripts).unwrap();

    fs::write(scripts.join("c.py"), "print(3)").unwrap();
    fs::write(scripts.join("a.py"), "print(1)").unwrap();
    fs::write(scripts.join("b.py"), "print(2)").unwrap();

    let pastas = vec!["scripts".to_string()];
    let listados = listar_scripts(cofre.path(), &pastas, &[]);

    let caminhos: Vec<String> = listados.into_iter().map(|s| s.caminho).collect();
    assert_eq!(
        caminhos,
        vec![
            "scripts/a.py".to_string(),
            "scripts/b.py".to_string(),
            "scripts/c.py".to_string()
        ]
    );
}

#[test]
fn listar_ignora_pontos_e_node_modules() {
    let cofre = tempfile::tempdir().unwrap();
    let scripts = cofre.path().join("scripts");
    let node_modules = scripts.join("node_modules");
    fs::create_dir_all(&node_modules).unwrap();

    fs::write(scripts.join(".oculto.py"), "print(0)").unwrap();
    fs::write(node_modules.join("dep.js"), "console.log(1)").unwrap();
    fs::write(scripts.join("visivel.py"), "print(1)").unwrap();

    let pastas = vec!["scripts".to_string()];
    let listados = listar_scripts(cofre.path(), &pastas, &[]);

    let caminhos: Vec<String> = listados.into_iter().map(|s| s.caminho).collect();
    assert_eq!(caminhos, vec!["scripts/visivel.py".to_string()]);
}
