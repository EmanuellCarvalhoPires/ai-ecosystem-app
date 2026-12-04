//! Corte e retenção de saídas extensas de execução de scripts.

use std::collections::hash_map::RandomState;
use std::hash::{BuildHasher, Hasher};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

static CONTADOR: AtomicU64 = AtomicU64::new(1);

/// Gera uma cadeia de caracteres hexadecimais aleatórios com comprimento `bytes_len * 2`.
pub(crate) fn gerar_hex(bytes_len: usize) -> String {
    let mut resultado = String::with_capacity(bytes_len * 2);
    while resultado.len() < bytes_len * 2 {
        let state = RandomState::new();
        let mut hasher = state.build_hasher();
        let seq = CONTADOR.fetch_add(1, Ordering::Relaxed);
        let now = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap_or_default()
            .as_nanos();
        let pid = std::process::id();
        hasher.write_u128(now);
        hasher.write_u64(seq);
        hasher.write_u32(pid);
        let h = hasher.finish();
        resultado.push_str(&format!("{:016x}", h));
    }
    resultado.truncate(bytes_len * 2);
    resultado
}

/// Identifica o fluxo de saída padrão ou de erro.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Fluxo {
    Out,
    Err,
}

/// Resultado do corte de uma saída de script.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SaidaCortada {
    pub texto: String,
    pub omitidos: usize,
    pub arquivo: Option<PathBuf>,
}

/// Corta uma saída extensa gravando o conteúdo integral no diretório padrão temporário do sistema.
pub fn cortar_saida(completo: &str, maximo: usize, fluxo: Fluxo) -> SaidaCortada {
    let pasta = std::env::temp_dir().join("ai-ecosystem-runs");
    cortar_saida_em(&pasta, completo, maximo, fluxo)
}

/// Corta uma saída extensa gravando o conteúdo integral na pasta especificada caso ultrapasse o limite.
pub fn cortar_saida_em(pasta: &Path, completo: &str, maximo: usize, fluxo: Fluxo) -> SaidaCortada {
    let total = completo.chars().count();
    if total <= maximo {
        return SaidaCortada {
            texto: completo.to_string(),
            omitidos: 0,
            arquivo: None,
        };
    }

    let omitidos = total - maximo;

    // Limpa arquivos com mais de 24 horas antes de gravar
    let _ = std::fs::create_dir_all(pasta);
    let agora = SystemTime::now();
    let limite_idade = Duration::from_secs(24 * 60 * 60);

    if let Ok(entradas) = std::fs::read_dir(pasta) {
        for entrada in entradas.flatten() {
            let path = entrada.path();
            if path.is_file() {
                if let Ok(meta) = entrada.metadata() {
                    if let Ok(modificado) = meta.modified() {
                        if let Ok(idade) = agora.duration_since(modificado) {
                            if idade > limite_idade {
                                let _ = std::fs::remove_file(&path);
                            }
                        }
                    }
                }
            }
        }
    }

    let epoch_ms = agora
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_millis();
    let hex8 = gerar_hex(4);
    let ext = match fluxo {
        Fluxo::Out => "out",
        Fluxo::Err => "err",
    };
    let nome_arquivo = format!("{}-{}.{}.txt", epoch_ms, hex8, ext);
    let caminho_arquivo = pasta.join(nome_arquivo);

    let (arquivo, marcador) = if std::fs::write(&caminho_arquivo, completo).is_ok() {
        let marcador = format!(
            "\n[... {} characters omitted; full output in {} ...]\n",
            omitidos,
            caminho_arquivo.display()
        );
        (Some(caminho_arquivo), marcador)
    } else {
        let marcador = format!("\n[... {} characters omitted ...]\n", omitidos);
        (None, marcador)
    };

    let inicio_len = maximo / 4;
    let fim_len = maximo - inicio_len;
    let inicio: String = completo.chars().take(inicio_len).collect();
    let fim: String = completo.chars().skip(total - fim_len).collect();

    let texto = format!("{}{}{}", inicio, marcador, fim);

    SaidaCortada {
        texto,
        omitidos,
        arquivo,
    }
}
