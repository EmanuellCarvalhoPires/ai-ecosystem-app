//! Testes de paridade com dados reais (somente leitura) para o crate `ai-ecosystem-scripts`.
//!
//! Todos os testes ficam ignorados por padrão e nunca escrevem no cofre, `~/.claude` nem `~/.gemini`.
//! Imprimem apenas contagens, nomes de skills e booleanos, nunca o conteúdo de notas.
//! Execute com: `cargo test -p ai-ecosystem-scripts --test reais -- --ignored --nocapture`.

use std::collections::BTreeMap;
use std::fs;
use std::io::ErrorKind;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::Arc;
use std::time::Instant;

use ai_ecosystem_core::config::ConfigScripts;
use ai_ecosystem_core::integracao::{
    caminho_hooks_antigravity, caminho_settings_cofre, pasta_pessoal,
    situacao_hook_inicio_antigravity, situacao_hook_inicio_claude, NOME_EXE_HOOK,
};
use ai_ecosystem_scripts::linguagem::Linguagem;
use ai_ecosystem_scripts::perfil::{self, ConfigPerfil};
use ai_ecosystem_scripts::politica::{self, ParametrosPolitica, PedidoExecucao};
use ai_ecosystem_scripts::servico::ServicoScripts;
use ai_ecosystem_scripts::{
    declarados, importacao, skills, CAMINHO_DATA_JSON_PLUGIN, MARCA_SKILL, TOOL_EXECUTAR,
};
use serde_json::{json, Value};

static COFRE_REAL: std::sync::LazyLock<String> = std::sync::LazyLock::new(|| {
    std::env::var("AIE_COFRE_REAL").expect("defina a variável de ambiente AIE_COFRE_REAL")
});

fn sha256_hex(dados: &[u8]) -> String {
    const K: [u32; 64] = [
        0x428a2f98, 0x71374491, 0xb5c0fbcf, 0xe9b5dba5, 0x3956c25b, 0x59f111f1, 0x923f82a4,
        0xab1c5ed5, 0xd807aa98, 0x12835b01, 0x243185be, 0x550c7dc3, 0x72be5d74, 0x80deb1fe,
        0x9bdc06a7, 0xc19bf174, 0xe49b69c1, 0xefbe4786, 0x0fc19dc6, 0x240ca1cc, 0x2de92c6f,
        0x4a7484aa, 0x5cb0a9dc, 0x76f988da, 0x983e5152, 0xa831c66d, 0xb00327c8, 0xbf597fc7,
        0xc6e00bf3, 0xd5a79147, 0x06ca6351, 0x14292967, 0x27b70a85, 0x2e1b2138, 0x4d2c6dfc,
        0x53380d13, 0x650a7354, 0x766a0abb, 0x81c2c92e, 0x92722c85, 0xa2bfe8a1, 0xa81a664b,
        0xc24b8b70, 0xc76c51a3, 0xd192e819, 0xd6990624, 0xf40e3585, 0x106aa070, 0x19a4c116,
        0x1e376c08, 0x2748774c, 0x34b0bcb5, 0x391c0cb3, 0x4ed8aa4a, 0x5b9cca4f, 0x682e6ff3,
        0x748f82ee, 0x78a5636f, 0x84c87814, 0x8cc70208, 0x90befffa, 0xa4506ceb, 0xbef9a3f7,
        0xc67178f2,
    ];
    let mut h: [u32; 8] = [
        0x6a09e667, 0xbb67ae85, 0x3c6ef372, 0xa54ff53a, 0x510e527f, 0x9b05688c, 0x1f83d9ab,
        0x5be0cd19,
    ];

    let bit_len = (dados.len() as u64).wrapping_mul(8);
    let mut msg = Vec::with_capacity(dados.len() + 64);
    msg.extend_from_slice(dados);
    msg.push(0x80);
    while (msg.len() % 64) != 56 {
        msg.push(0);
    }
    msg.extend_from_slice(&bit_len.to_be_bytes());

    for bloco in msg.as_chunks::<64>().0 {
        let mut w = [0u32; 64];
        for (i, parte) in bloco.as_chunks::<4>().0.iter().enumerate() {
            w[i] = u32::from_be_bytes(*parte);
        }
        for i in 16..64 {
            let s0 = w[i - 15].rotate_right(7) ^ w[i - 15].rotate_right(18) ^ (w[i - 15] >> 3);
            let s1 = w[i - 2].rotate_right(17) ^ w[i - 2].rotate_right(19) ^ (w[i - 2] >> 10);
            w[i] = w[i - 16]
                .wrapping_add(s0)
                .wrapping_add(w[i - 7])
                .wrapping_add(s1);
        }

        let [mut a, mut b, mut c, mut d, mut e, mut f, mut g, mut hh] = h;
        for i in 0..64 {
            let s1 = e.rotate_right(6) ^ e.rotate_right(11) ^ e.rotate_right(25);
            let ch = (e & f) ^ ((!e) & g);
            let temp1 = hh
                .wrapping_add(s1)
                .wrapping_add(ch)
                .wrapping_add(K[i])
                .wrapping_add(w[i]);
            let s0 = a.rotate_right(2) ^ a.rotate_right(13) ^ a.rotate_right(22);
            let maj = (a & b) ^ (a & c) ^ (b & c);
            let temp2 = s0.wrapping_add(maj);

            hh = g;
            g = f;
            f = e;
            e = d.wrapping_add(temp1);
            d = c;
            c = b;
            b = a;
            a = temp1.wrapping_add(temp2);
        }

        h[0] = h[0].wrapping_add(a);
        h[1] = h[1].wrapping_add(b);
        h[2] = h[2].wrapping_add(c);
        h[3] = h[3].wrapping_add(d);
        h[4] = h[4].wrapping_add(e);
        h[5] = h[5].wrapping_add(f);
        h[6] = h[6].wrapping_add(g);
        h[7] = h[7].wrapping_add(hh);
    }

    let mut hex = String::with_capacity(64);
    for palavra in h {
        hex.push_str(&format!("{palavra:08x}"));
    }
    hex
}

fn contar_scripts_em_pasta(pasta: &Path, profundidade: usize) -> usize {
    if profundidade > 6 {
        return 0;
    }
    let Ok(entradas) = fs::read_dir(pasta) else {
        return 0;
    };
    let mut total = 0usize;
    for entrada in entradas.flatten() {
        let nome = entrada.file_name().to_string_lossy().into_owned();
        if nome.starts_with('.') || nome == "node_modules" {
            continue;
        }
        let Ok(tipo) = entrada.file_type() else {
            continue;
        };
        if tipo.is_dir() {
            total += contar_scripts_em_pasta(&entrada.path(), profundidade + 1);
        } else if tipo.is_file() && Linguagem::inferir_do_caminho(&nome).is_some() {
            total += 1;
        }
    }
    total
}

#[test]
#[ignore]
fn real_skills_paridade_com_as_geradas_pelo_python() {
    let cofre = Path::new(COFRE_REAL.as_str());
    let plan = skills::planejar(cofre);
    let pasta_claude_skills = cofre.join(".claude").join("skills");

    let mut com_marca = 0usize;
    let mut identicas = 0usize;
    let mut com_crlf_no_disco = 0usize;
    let mut diferentes: Vec<String> = Vec::new();
    let mut sem_pasta = 0usize;

    for skill in &plan.skills {
        let pasta_skill = pasta_claude_skills.join(&skill.nome);
        if !pasta_skill.is_dir() {
            sem_pasta += 1;
            continue;
        }
        let marca = pasta_skill.join(MARCA_SKILL);
        if !marca.is_file() {
            continue;
        }
        com_marca += 1;
        let arq = pasta_skill.join("SKILL.md");
        match fs::read_to_string(&arq) {
            Ok(atual) => {
                if atual.contains("\r\n") {
                    com_crlf_no_disco += 1;
                }
                let atual_norm = atual.replace("\r\n", "\n");
                if atual_norm == skill.conteudo {
                    identicas += 1;
                } else {
                    diferentes.push(skill.nome.clone());
                }
            }
            Err(_) => {
                diferentes.push(skill.nome.clone());
            }
        }
    }

    println!(
        "[real_skills] planejadas={} com_marca={} identicas={} com_crlf_no_disco={} diferentes_qtd={} diferentes={:?} sem_pasta={} erros={:?}",
        plan.skills.len(),
        com_marca,
        identicas,
        com_crlf_no_disco,
        diferentes.len(),
        diferentes,
        sem_pasta,
        plan.erros
    );

    assert!(
        diferentes.is_empty(),
        "skills com marca .gerado-pelo-cofre diferentes do esperado: {:?}",
        diferentes
    );
}

#[test]
#[ignore]
fn real_perfil_paridade_com_o_hook_python() {
    let cofre = Path::new(COFRE_REAL.as_str());
    let script_py = cofre.join("scripts").join("hook_perfil_sobre_mim.py");

    let saida_cmd = match Command::new("python")
        .arg(&script_py)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .output()
    {
        Ok(out) => out,
        Err(e) if e.kind() == ErrorKind::NotFound => {
            println!(
                "[real_perfil] aviso: python não encontrado no PATH; teste encerrado sem falhar"
            );
            return;
        }
        Err(e) => panic!("falha ao executar python: {e}"),
    };

    if !saida_cmd.status.success() {
        let stderr = String::from_utf8_lossy(&saida_cmd.stderr);
        if stderr.contains("not found") || stderr.contains("não foi encontrado") {
            println!("[real_perfil] aviso: python indisponível; teste encerrado sem falhar");
            return;
        }
        panic!(
            "hook_perfil_sobre_mim.py terminou com status {:?}",
            saida_cmd.status.code()
        );
    }

    let json_impresso: Value = serde_json::from_slice(&saida_cmd.stdout)
        .expect("saída do hook_perfil_sobre_mim.py deve ser JSON válido");
    let ctx_python = json_impresso
        .get("hookSpecificOutput")
        .and_then(|h| h.get("additionalContext"))
        .and_then(Value::as_str)
        .expect("JSON deve conter hookSpecificOutput.additionalContext");

    let cfg_perfil = ConfigPerfil::from(&ConfigScripts::default());
    let ctx_rust = perfil::montar_perfil(cofre, &cfg_perfil);

    let len_python_chars = ctx_python.chars().count();
    let len_rust_chars = ctx_rust.chars().count();
    let identicos = ctx_python == ctx_rust;

    println!(
        "[real_perfil] len_python_chars={} len_rust_chars={} len_python_bytes={} len_rust_bytes={} identicos={}",
        len_python_chars,
        len_rust_chars,
        ctx_python.len(),
        ctx_rust.len(),
        identicos
    );

    assert!(identicos, "perfil montado pelo Rust difere do hook Python");
}

#[test]
#[ignore]
fn real_lista_de_scripts_cobre_a_pasta_scripts() {
    let cofre = Path::new(COFRE_REAL.as_str());
    let pastas_permitidas = vec!["scripts".to_string()];
    let listados = declarados::listar_scripts(cofre, &pastas_permitidas, &[]);
    let contagem_fs = contar_scripts_em_pasta(&cofre.join("scripts"), 0);

    println!(
        "[real_lista_scripts] listar_scripts={} contagem_pasta_scripts={}",
        listados.len(),
        contagem_fs
    );

    assert_eq!(
        listados.len(),
        contagem_fs,
        "contagem de listar_scripts difere da contagem real em <cofre>\\scripts"
    );
}

#[test]
#[ignore]
fn real_importacao_do_plugin_mantem_restricoes_ligadas() {
    let cofre = Path::new(COFRE_REAL.as_str());
    let caminho_data = cofre.join(CAMINHO_DATA_JSON_PLUGIN);
    assert!(
        caminho_data.is_file(),
        "data.json do plugin não encontrado em {}",
        caminho_data.display()
    );

    let bytes_antes = fs::read(&caminho_data).expect("ler data.json antes");
    let hash_antes = sha256_hex(&bytes_antes);

    let (efetiva, importado) = importacao::efetiva(&ConfigScripts::default(), cofre);

    let bytes_depois = fs::read(&caminho_data).expect("ler data.json depois");
    let hash_depois = sha256_hex(&bytes_depois);

    println!(
        "[real_importacao] importado={} pastas_permitidas={:?} timeout_maximo_segundos={} restricoes_ligadas={} hash_inalterado={}",
        importado,
        efetiva.pastas_permitidas,
        efetiva.timeout_maximo_segundos,
        efetiva.restricoes_ligadas,
        hash_antes == hash_depois
    );

    assert_eq!(hash_antes, hash_depois, "hash do data.json mudou");
    assert!(
        efetiva.restricoes_ligadas,
        "restricoes_ligadas deve permanecer verdadeiro após importar do plugin"
    );
}

#[test]
#[ignore]
fn real_politica_com_a_configuracao_importada() {
    let cofre = Path::new(COFRE_REAL.as_str());
    let (efetiva, _) = importacao::efetiva(&ConfigScripts::default(), cofre);

    let params = ParametrosPolitica {
        pasta_cofre: cofre,
        restricoes_ligadas: efetiva.restricoes_ligadas,
        pastas_permitidas: &efetiva.pastas_permitidas,
        declarados: &[],
        timeout_maximo_segundos: efetiva.timeout_maximo_segundos,
        segredos_disponiveis: false,
        segredos_travados: false,
    };

    let montar_pedido = |caminho: &str| PedidoExecucao {
        linguagem: Linguagem::Python,
        caminho_script: Some(caminho.to_string()),
        codigo: None,
        args: Vec::new(),
        cwd: None,
        timeout_segundos: None,
        env: BTreeMap::new(),
    };

    let ok_sincronizar =
        politica::validar(&montar_pedido("scripts/sincronizar_skills.py"), &params);
    let rec_knowledge = politica::validar(&montar_pedido("Knowledge/x.py"), &params)
        .expect_err("Knowledge/x.py deve ser recusado");
    let rec_windows = politica::validar(&montar_pedido(r"C:\Windows\System32\x.py"), &params)
        .expect_err(r"C:\Windows\System32\x.py deve ser recusado");
    let rec_fuga = politica::validar(&montar_pedido(r"..\x.py"), &params)
        .expect_err(r"..\x.py deve ser recusado");

    println!(
        "[real_politica] sincronizar_aceito={} recusa_knowledge={} recusa_windows={} recusa_fuga={}",
        ok_sincronizar.is_ok(),
        rec_knowledge.codigo,
        rec_windows.codigo,
        rec_fuga.codigo
    );

    assert!(
        ok_sincronizar.is_ok(),
        "scripts/sincronizar_skills.py deveria ser aceito pela política"
    );
}

#[test]
#[ignore]
fn real_executa_script_permitido_so_leitura() {
    let cofre = PathBuf::from(COFRE_REAL.as_str());
    let (efetiva, _) = importacao::efetiva(&ConfigScripts::default(), &cofre);
    let servico = ServicoScripts::novo(cofre, efetiva, Arc::new(|| None));

    let rt = tokio::runtime::Runtime::new().expect("criar runtime tokio");
    let resp = rt.block_on(servico.chamar(
        TOOL_EXECUTAR,
        json!({
            "path": "scripts/sincronizar_skills.py",
            "args": ["--dry-run", "--quiet"]
        }),
    ));

    if resp["structuredContent"]["refused"] == json!("interpreter-not-found") {
        println!(
            "[real_executa] aviso: interpretador Python não encontrado; teste encerrado sem falhar"
        );
        return;
    }

    let exit_code = resp["structuredContent"]["exitCode"]
        .as_i64()
        .expect("exitCode deve estar presente em structuredContent");
    let texto_saida = resp["content"][0]["text"].as_str().unwrap_or("");
    let tamanho_saida = texto_saida.len();

    println!(
        "[real_executa] exit_code={} tamanho_saida_bytes={}",
        exit_code, tamanho_saida
    );

    assert_eq!(exit_code, 0, "esperado código de saída 0");
}

#[test]
#[ignore]
fn real_declarados_do_cofre() {
    let cofre = Path::new(COFRE_REAL.as_str());
    let inicio = Instant::now();
    let declarados = declarados::coletar_declarados(cofre);
    let duracao_ms = inicio.elapsed().as_millis();

    println!(
        "[real_declarados] quantidade={} duracao_ms={}",
        declarados.len(),
        duracao_ms
    );
}

#[test]
#[ignore]
fn real_situacao_do_hook_de_inicio() {
    let cofre = Path::new(COFRE_REAL.as_str());
    let settings_claude = caminho_settings_cofre(cofre);
    let hooks_ag = caminho_hooks_antigravity(&pasta_pessoal());

    let exe = std::env::current_exe()
        .ok()
        .and_then(|atual| {
            atual
                .parent()
                .and_then(|deps| deps.parent())
                .map(|target| target.join(NOME_EXE_HOOK))
        })
        .unwrap_or_else(|| PathBuf::from(NOME_EXE_HOOK));

    let sit_claude = situacao_hook_inicio_claude(&settings_claude, &exe);
    let ag_existe = hooks_ag.is_file();
    let sit_ag = situacao_hook_inicio_antigravity(&hooks_ag, &exe);

    println!(
        "[real_hook_inicio] claude_settings_existe={} claude_instalado={} claude_scripts_antigos={} antigravity_hooks_existe={} antigravity_instalado={} antigravity_scripts_antigos={}",
        settings_claude.is_file(),
        sit_claude.instalado,
        sit_claude.scripts_antigos,
        ag_existe,
        sit_ag.instalado,
        sit_ag.scripts_antigos
    );
}
