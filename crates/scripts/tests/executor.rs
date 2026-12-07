//! Testes de integração para corte de saída e motor de execução de scripts.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::{Duration, SystemTime};

use ai_ecosystem_core::protecao::Redator;
use ai_ecosystem_scripts::executor::{executar, EntradaExecucao};
use ai_ecosystem_scripts::interpretador::Interpretador;
use ai_ecosystem_scripts::linguagem::Linguagem;
use ai_ecosystem_scripts::politica::PlanoExecucao;
use ai_ecosystem_scripts::saida::{cortar_saida_em, Fluxo};

#[test]
fn cortar_saida_curta_nao_corta() {
    let dir = tempfile::tempdir().unwrap();
    let texto = "saida curta sem necessidade de corte";
    let cortada = cortar_saida_em(dir.path(), texto, 50, Fluxo::Out);

    assert_eq!(cortada.texto, texto);
    assert_eq!(cortada.omitidos, 0);
    assert!(cortada.arquivo.is_none());
}

#[test]
fn cortar_saida_guarda_inicio_e_fim() {
    let dir = tempfile::tempdir().unwrap();
    // 10.000 caracteres: 1.000 de A, 6.000 de B, 3.000 de C
    let texto = format!(
        "{}{}{}",
        "A".repeat(1000),
        "B".repeat(6000),
        "C".repeat(3000)
    );
    let cortada = cortar_saida_em(dir.path(), &texto, 4000, Fluxo::Out);

    assert_eq!(cortada.omitidos, 6000);
    assert!(cortada.arquivo.is_some());

    // Começo com 1.000 caracteres (4000 / 4)
    assert!(cortada.texto.starts_with(&"A".repeat(1000)));
    // Fim com 3.000 caracteres (4000 - 1000)
    assert!(cortada.texto.ends_with(&"C".repeat(3000)));
    assert!(cortada
        .texto
        .contains("\n[... 6000 characters omitted; full output in "));
}

#[test]
fn cortar_saida_grava_arquivo_completo() {
    let dir = tempfile::tempdir().unwrap();
    let texto = "Z".repeat(8000);
    let cortada = cortar_saida_em(dir.path(), &texto, 2000, Fluxo::Err);

    let arquivo = cortada.arquivo.expect("Deve haver arquivo gravado");
    assert!(arquivo.exists());
    let conteudo = std::fs::read_to_string(&arquivo).unwrap();
    assert_eq!(conteudo, texto);
    assert!(arquivo.to_string_lossy().ends_with(".err.txt"));
}

#[test]
fn arquivos_de_saida_velhos_sao_apagados() {
    let dir = tempfile::tempdir().unwrap();

    let arquivo_velho = dir.path().join("velho.out.txt");
    std::fs::write(&arquivo_velho, "conteudo com mais de 24 horas").unwrap();

    let f = std::fs::OpenOptions::new()
        .write(true)
        .open(&arquivo_velho)
        .unwrap();
    let tempo_velho = SystemTime::now() - Duration::from_secs(25 * 3600);
    f.set_modified(tempo_velho).unwrap();
    drop(f);

    let arquivo_novo = dir.path().join("novo.out.txt");
    std::fs::write(&arquivo_novo, "conteudo recente").unwrap();

    // Executa um corte na pasta para disparar a limpeza
    cortar_saida_em(dir.path(), &"K".repeat(300), 100, Fluxo::Out);

    assert!(
        !arquivo_velho.exists(),
        "Arquivo com mais de 24 horas deve ser apagado"
    );
    assert!(
        arquivo_novo.exists(),
        "Arquivo recente não deve ser apagado"
    );
}

#[test]
fn cortar_saida_conta_chars_nao_bytes() {
    let dir = tempfile::tempdir().unwrap();
    // O emoji 🦀 ocupa 4 bytes em UTF-8, mas conta como 1 char
    let texto = "🦀".repeat(10);
    // Limite em 4 caracteres: início 1 char, fim 3 chars, 6 omitidos
    let cortada = cortar_saida_em(dir.path(), &texto, 4, Fluxo::Out);

    assert_eq!(cortada.omitidos, 6);
    assert!(cortada.texto.starts_with("🦀\n[... 6 characters omitted"));
    assert!(cortada.texto.ends_with("...]\n🦀🦀🦀"));
}

#[cfg(windows)]
fn redator_passagem() -> Redator {
    Arc::new(|t: &str| t.to_string())
}

#[cfg(windows)]
fn interpretador_powershell() -> Interpretador {
    Interpretador {
        comando: PathBuf::from("powershell.exe"),
        args_prefixo: Vec::new(),
    }
}

#[cfg(windows)]
fn plano_padrao(
    cwd: &Path,
    timeout: Duration,
    script_abs: Option<PathBuf>,
    codigo: Option<String>,
) -> PlanoExecucao {
    PlanoExecucao {
        linguagem: Linguagem::Powershell,
        script_abs,
        codigo,
        cwd_abs: cwd.to_path_buf(),
        args: Vec::new(),
        timeout,
        env: BTreeMap::new(),
        precisa_segredos: false,
        sem_restricoes: true,
        alvo_exibicao: "teste".to_string(),
    }
}

#[tokio::test]
#[cfg(windows)]
async fn executa_e_captura_stdout_stderr_e_codigo() {
    let dir = tempfile::tempdir().unwrap();
    let script = dir.path().join("teste_saida.ps1");
    std::fs::write(
        &script,
        "Write-Output 'linha stdout'\n[Console]::Error.WriteLine('linha stderr')\nexit 0",
    )
    .unwrap();

    let plano = plano_padrao(dir.path(), Duration::from_secs(10), Some(script), None);
    let entrada = EntradaExecucao {
        plano,
        interpretador: interpretador_powershell(),
        env_extra: BTreeMap::new(),
        args: Vec::new(),
        redator: redator_passagem(),
    };

    let res = executar(entrada).await.unwrap();
    assert_eq!(res.exit_code, 0);
    assert!(!res.morto);
    assert!(res.stdout.contains("linha stdout"));
    assert!(res.stderr.contains("linha stderr"));
}

#[tokio::test]
#[cfg(windows)]
async fn codigo_de_saida_diferente_de_zero() {
    let dir = tempfile::tempdir().unwrap();
    let script = dir.path().join("teste_falha.ps1");
    std::fs::write(&script, "Write-Output 'falhou com codigo 3'\nexit 3").unwrap();

    let plano = plano_padrao(dir.path(), Duration::from_secs(10), Some(script), None);
    let entrada = EntradaExecucao {
        plano,
        interpretador: interpretador_powershell(),
        env_extra: BTreeMap::new(),
        args: Vec::new(),
        redator: redator_passagem(),
    };

    let res = executar(entrada).await.unwrap();
    assert_eq!(res.exit_code, 3);
    assert!(!res.morto);
    assert!(res.stdout.contains("falhou com codigo 3"));
}

#[tokio::test]
#[cfg(windows)]
async fn timeout_mata_o_processo() {
    let dir = tempfile::tempdir().unwrap();
    let script = dir.path().join("dormir.ps1");
    std::fs::write(&script, "Start-Sleep -Seconds 30").unwrap();

    let plano = plano_padrao(dir.path(), Duration::from_secs(2), Some(script), None);
    let entrada = EntradaExecucao {
        plano,
        interpretador: interpretador_powershell(),
        env_extra: BTreeMap::new(),
        args: Vec::new(),
        redator: redator_passagem(),
    };

    let inicio = std::time::Instant::now();
    let res = executar(entrada).await.unwrap();
    let duracao = inicio.elapsed();

    assert!(res.morto);
    assert_eq!(res.exit_code, -1);
    assert!(
        duracao < Duration::from_secs(10),
        "Duração deve ser inferior a 10 s, mas foi {:?}",
        duracao
    );
    assert!(
        duracao >= Duration::from_millis(1500),
        "Duração deve ser de pelo menos cerca de 2 s"
    );
}

#[tokio::test]
#[cfg(windows)]
async fn timeout_mata_filhos() {
    let dir = tempfile::tempdir().unwrap();
    let pid_file = dir.path().join("filho.pid");
    let script = dir.path().join("pai.ps1");

    let pid_file_str = pid_file.to_string_lossy().replace('\\', "/");
    let conteudo = format!(
        "$filho = Start-Process powershell.exe -ArgumentList '-NoProfile','-Command','Start-Sleep -Seconds 60' -PassThru\n\
         $filho.Id | Out-File -FilePath \"{}\" -Encoding ascii\n\
         Start-Sleep -Seconds 30",
        pid_file_str
    );
    std::fs::write(&script, conteudo).unwrap();

    let plano = plano_padrao(dir.path(), Duration::from_secs(2), Some(script), None);
    let entrada = EntradaExecucao {
        plano,
        interpretador: interpretador_powershell(),
        env_extra: BTreeMap::new(),
        args: Vec::new(),
        redator: redator_passagem(),
    };

    let res = executar(entrada).await.unwrap();
    assert!(res.morto);

    // Aguarda o arquivo do PID estar pronto caso haja ligeiro atraso de I/O
    tokio::time::sleep(Duration::from_millis(500)).await;

    assert!(pid_file.exists(), "Arquivo com PID do filho deve existir");
    let pid_texto = std::fs::read_to_string(&pid_file).unwrap();
    let filho_pid: u32 = pid_texto.trim().parse().expect("PID válido");

    // Verifica que o processo filho foi encerrado pelo taskkill /T /F
    tokio::time::sleep(Duration::from_millis(1500)).await;
    let checagem = std::process::Command::new("tasklist")
        .args(["/FI", &format!("PID eq {}", filho_pid)])
        .output()
        .unwrap();
    let saida_tasklist = String::from_utf8_lossy(&checagem.stdout);
    assert!(
        !saida_tasklist.contains(&filho_pid.to_string()),
        "Processo filho {} ainda está ativo: {}",
        filho_pid,
        saida_tasklist
    );
}

#[tokio::test]
#[cfg(windows)]
async fn saida_grande_e_cortada_pelo_cabo() {
    let dir = tempfile::tempdir().unwrap();
    let script = dir.path().join("saida_gigante.ps1");
    // Gera mais de 1.048.576 caracteres em stdout
    std::fs::write(
        &script,
        "$chunk = 'X' * 100000\nfor ($i = 0; $i -lt 12; $i++) { [Console]::Out.Write($chunk) }",
    )
    .unwrap();

    let plano = plano_padrao(dir.path(), Duration::from_secs(15), Some(script), None);
    let entrada = EntradaExecucao {
        plano,
        interpretador: interpretador_powershell(),
        env_extra: BTreeMap::new(),
        args: Vec::new(),
        redator: redator_passagem(),
    };

    let res = executar(entrada).await.unwrap();
    assert_eq!(res.exit_code, 0);
    assert!(
        res.stdout.starts_with("[output truncated]\n"),
        "A saída deve começar com [output truncated]\\n"
    );

    let prefixo_len = "[output truncated]\n".chars().count();
    let chars_total = res.stdout.chars().count();
    assert_eq!(chars_total - prefixo_len, 1_048_576);
}

#[tokio::test]
#[cfg(windows)]
async fn redator_mascara_saida() {
    let dir = tempfile::tempdir().unwrap();
    let script = dir.path().join("segredo.ps1");
    std::fs::write(&script, "Write-Output 'TOKEN=minha_senha_super_secreta'").unwrap();

    let redator: Redator = Arc::new(|t: &str| t.replace("super_secreta", "******"));
    let plano = plano_padrao(dir.path(), Duration::from_secs(10), Some(script), None);
    let entrada = EntradaExecucao {
        plano,
        interpretador: interpretador_powershell(),
        env_extra: BTreeMap::new(),
        args: Vec::new(),
        redator,
    };

    let res = executar(entrada).await.unwrap();
    assert_eq!(res.exit_code, 0);
    assert!(res.stdout.contains("TOKEN=minha_senha_******"));
    assert!(!res.stdout.contains("super_secreta"));
}

#[tokio::test]
#[cfg(windows)]
async fn env_extra_chega_ao_processo() {
    let dir = tempfile::tempdir().unwrap();
    let script = dir.path().join("env_teste.ps1");
    std::fs::write(&script, "Write-Output \"VALOR=$env:CHAVE_DE_TESTE_AIE\"").unwrap();

    let mut env_extra = BTreeMap::new();
    env_extra.insert(
        "CHAVE_DE_TESTE_AIE".to_string(),
        "conteudo_especial_de_teste".to_string(),
    );

    let plano = plano_padrao(dir.path(), Duration::from_secs(10), Some(script), None);
    let entrada = EntradaExecucao {
        plano,
        interpretador: interpretador_powershell(),
        env_extra,
        args: Vec::new(),
        redator: redator_passagem(),
    };

    let res = executar(entrada).await.unwrap();
    assert_eq!(res.exit_code, 0);
    assert!(res.stdout.contains("VALOR=conteudo_especial_de_teste"));
}

#[tokio::test]
#[cfg(windows)]
async fn interpretador_inexistente_e_recusa() {
    let dir = tempfile::tempdir().unwrap();
    let plano = plano_padrao(
        dir.path(),
        Duration::from_secs(5),
        Some(dir.path().join("inexistente.ps1")),
        None,
    );

    let entrada = EntradaExecucao {
        plano,
        interpretador: Interpretador {
            comando: PathBuf::from("executavel_totalmente_inexistente_123.exe"),
            args_prefixo: Vec::new(),
        },
        env_extra: BTreeMap::new(),
        args: Vec::new(),
        redator: redator_passagem(),
    };

    let err = executar(entrada).await.unwrap_err();
    assert_eq!(err.codigo, "interpreter-not-found");
    assert!(!err.motivo.is_empty());
}

#[tokio::test]
#[cfg(windows)]
async fn codigo_inline_roda_e_apaga_o_temporario() {
    let dir = tempfile::tempdir().unwrap();
    let codigo = "Write-Output 'executado via codigo inline'".to_string();

    let plano = plano_padrao(dir.path(), Duration::from_secs(10), None, Some(codigo));
    let entrada = EntradaExecucao {
        plano,
        interpretador: interpretador_powershell(),
        env_extra: BTreeMap::new(),
        args: Vec::new(),
        redator: redator_passagem(),
    };

    let res = executar(entrada).await.unwrap();
    assert_eq!(res.exit_code, 0);
    assert!(res.stdout.contains("executado via codigo inline"));

    // O arquivo temporário aie-<16hex>.ps1 deve ter sido apagado de temp_dir
    let temp_dir = std::env::temp_dir();
    let arquivos_orfaos: Vec<_> = std::fs::read_dir(temp_dir)
        .unwrap()
        .flatten()
        .filter(|e| {
            let n = e.file_name().to_string_lossy().to_string();
            n.starts_with("aie-") && n.ends_with(".ps1")
        })
        .filter(|e| {
            if let Ok(meta) = e.metadata() {
                if let Ok(modificado) = meta.modified() {
                    if let Ok(idade) = SystemTime::now().duration_since(modificado) {
                        return idade < Duration::from_secs(3);
                    }
                }
            }
            false
        })
        .collect();

    assert!(
        arquivos_orfaos.is_empty(),
        "Nenhum arquivo temporário inline recém-criado deve sobrar: {:?}",
        arquivos_orfaos
    );
}

#[tokio::test]
#[cfg(windows)]
async fn abandonar_o_futuro_mata_o_processo() {
    let dir = tempfile::tempdir().unwrap();
    let pid_file = dir.path().join("abandonado.pid");
    let script = dir.path().join("abandonar.ps1");

    let pid_file_str = pid_file.to_string_lossy().replace('\\', "/");
    let conteudo = format!(
        "[System.Diagnostics.Process]::GetCurrentProcess().Id | Out-File -FilePath \"{}\" -Encoding ascii\n\
         Start-Sleep -Seconds 60",
        pid_file_str
    );
    std::fs::write(&script, conteudo).unwrap();

    let plano = plano_padrao(dir.path(), Duration::from_secs(30), Some(script), None);
    let entrada = EntradaExecucao {
        plano,
        interpretador: interpretador_powershell(),
        env_extra: BTreeMap::new(),
        args: Vec::new(),
        redator: redator_passagem(),
    };

    let fut = executar(entrada);

    // Aguarda o processo iniciar e gravar seu PID (até 15 s em runners CI), depois abandona o futuro
    let esperar_pid = async {
        let limite = std::time::Instant::now() + Duration::from_secs(15);
        while !pid_file.exists()
            || std::fs::read_to_string(&pid_file)
                .map(|s| s.trim().is_empty())
                .unwrap_or(true)
        {
            assert!(
                std::time::Instant::now() < limite,
                "Arquivo com PID não apareceu em 15 s"
            );
            tokio::time::sleep(Duration::from_millis(100)).await;
        }
    };
    tokio::select! {
        _ = fut => panic!("Futuro não deveria terminar antes do sleep"),
        _ = esperar_pid => {}
    }

    // O futuro foi descartado (drop), o que dispara o GuardaProcesso e mata a árvore
    tokio::time::sleep(Duration::from_millis(500)).await;

    assert!(pid_file.exists(), "Arquivo com PID deve existir");
    let pid_texto = std::fs::read_to_string(&pid_file).unwrap();
    let proc_pid: u32 = pid_texto.trim().parse().expect("PID válido");

    // Verifica que o processo não existe mais
    let checagem = std::process::Command::new("tasklist")
        .args(["/FI", &format!("PID eq {}", proc_pid)])
        .output()
        .unwrap();
    let saida = String::from_utf8_lossy(&checagem.stdout);
    assert!(
        !saida.contains(&proc_pid.to_string()),
        "Processo {} deveria ter sido morto ao abandonar o futuro: {}",
        proc_pid,
        saida
    );
}
