//! Rascunho de e-mail aberto no Outlook (AIE-92). O crate não conhece o cofre de segredos: recebe
//! o rascunho já com os valores no lugar e só abre a janela. Nunca envia e nunca salva em
//! Rascunhos: o Outlook mostra a mensagem e a pessoa decide.
//!
//! Dois caminhos, nesta ordem:
//!
//! 1. **COM** (Outlook clássico): um script do PowerShell cria o item (`CreateItem`, `HTMLBody`,
//!    `Attachments.Add`) e chama `Display()`. Os dados vão num arquivo temporário (UTF-8) e o
//!    script lê esse arquivo; nenhum valor passa pela linha de comando.
//! 2. **`.eml`** (Outlook novo, que não aceita COM): um arquivo temporário com o cabeçalho
//!    `X-Unsent: 1`, HTML e anexos em MIME, aberto pelo programa padrão do Windows.
//!
//! Os arquivos temporários ficam numa pasta que o chamador escolhe, com nome aleatório, e são
//! apagados depois (o `.eml`, alguns minutos depois, para o Outlook ter tempo de ler).

use std::fmt::Write as _;
use std::fs::File;
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use zeroize::Zeroizing;

/// Quanto o PowerShell pode levar para abrir o rascunho (o Outlook clássico fechado precisa
/// iniciar).
const TEMPO_LIMITE_COM: Duration = Duration::from_secs(90);
/// Quanto tempo o `.eml` fica no disco antes de ser apagado.
const VIDA_DO_EML: Duration = Duration::from_secs(300);
/// Arquivos temporários mais velhos que isto são apagados a cada novo rascunho.
const IDADE_LIMPEZA: Duration = Duration::from_secs(3600);
/// Subpasta (da pasta de dados) em que os temporários ficam.
pub const PASTA_RASCUNHOS: &str = "rascunhos-email";

#[cfg(windows)]
const CREATE_NO_WINDOW: u32 = 0x0800_0000;

/// Script do PowerShell que cria o rascunho no Outlook clássico. Só ASCII: o PowerShell 5.1 lê
/// `.ps1` sem BOM como ANSI.
const SCRIPT_COM: &str = r#"param([string]$Arquivo)
$ErrorActionPreference = 'Stop'
try {
    $texto = [System.IO.File]::ReadAllText($Arquivo, [System.Text.Encoding]::UTF8)
    $d = $texto | ConvertFrom-Json
    $outlook = New-Object -ComObject Outlook.Application
    $item = $outlook.CreateItem(0)
    $item.To = (@($d.para) -join '; ')
    $item.CC = (@($d.cc) -join '; ')
    $item.BCC = (@($d.cco) -join '; ')
    $item.Subject = [string]$d.assunto
    $item.HTMLBody = [string]$d.html
    foreach ($anexo in @($d.anexos)) {
        if ($anexo) { [void]$item.Attachments.Add([string]$anexo) }
    }
    $item.Display()
    exit 0
} catch {
    exit 2
}
"#;

/// Como o rascunho foi aberto.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MetodoAbertura {
    /// Outlook clássico, pela automação COM.
    Com,
    /// Arquivo `.eml` com `X-Unsent: 1`, aberto pelo programa padrão.
    Eml,
}

impl MetodoAbertura {
    /// Nome do método devolvido pela tool (`com` ou `eml`).
    pub fn nome(self) -> &'static str {
        match self {
            Self::Com => "com",
            Self::Eml => "eml",
        }
    }
}

/// Falhas do rascunho. As mensagens nunca trazem endereços, assunto, corpo nem caminhos de
/// anexo: esses textos podem vir de variáveis do cofre.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum ErroEmail {
    #[error("Endereço de e-mail inválido no campo \"{0}\".")]
    EnderecoInvalido(&'static str),

    #[error("O anexo nº {0} não existe ou não é um arquivo.")]
    AnexoInexistente(usize),

    #[error("Não consegui ler o anexo nº {0}.")]
    AnexoIlegivel(usize),

    #[error("Não consegui preparar o rascunho: {0}")]
    Temporario(String),

    #[error("Não consegui abrir o rascunho no Outlook: {0}")]
    Abertura(String),
}

/// Rascunho pronto para abrir (valores já substituídos).
pub struct RascunhoEmail {
    pub para: Vec<String>,
    pub cc: Vec<String>,
    pub cco: Vec<String>,
    pub assunto: String,
    pub corpo_html: Zeroizing<String>,
    pub anexos: Vec<PathBuf>,
}

/// Separa uma lista de destinatários (itens separados por `;`, `,` ou quebra de linha) e confere
/// cada endereço. `campo` só aparece na mensagem de erro (nunca o endereço).
pub fn normalizar_enderecos(
    brutos: &[String],
    campo: &'static str,
) -> Result<Vec<String>, ErroEmail> {
    let mut saida: Vec<String> = Vec::new();
    for bruto in brutos {
        for item in bruto.split([';', ',', '\n', '\r']) {
            let item = item.trim();
            if item.is_empty() {
                continue;
            }
            if !endereco_valido(item) {
                return Err(ErroEmail::EnderecoInvalido(campo));
            }
            if !saida.iter().any(|e| e.eq_ignore_ascii_case(item)) {
                saida.push(item.to_string());
            }
        }
    }
    Ok(saida)
}

fn endereco_valido(endereco: &str) -> bool {
    if endereco.len() > 254 {
        return false;
    }
    let proibido = |c: char| {
        c.is_control() || c.is_whitespace() || matches!(c, '<' | '>' | '"' | '(' | ')' | '\\')
    };
    if endereco.chars().any(proibido) {
        return false;
    }
    let mut partes = endereco.split('@');
    let (Some(local), Some(dominio), None) = (partes.next(), partes.next(), partes.next()) else {
        return false;
    };
    !local.is_empty()
        && !dominio.is_empty()
        && !dominio.starts_with('.')
        && !dominio.ends_with('.')
        && !dominio.contains("..")
}

/// Assunto de uma linha só (quebra de linha no assunto viraria injeção de cabeçalho).
pub fn limpar_assunto(assunto: &str) -> String {
    assunto
        .chars()
        .map(|c| if c.is_control() { ' ' } else { c })
        .collect::<String>()
        .trim()
        .to_string()
}

// ---------------------------------------------------------------------------------------------
// MIME (.eml)
// ---------------------------------------------------------------------------------------------

const ALFABETO: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";

fn base64(bytes: &[u8]) -> String {
    let mut saida = String::with_capacity(bytes.len().div_ceil(3) * 4);
    for bloco in bytes.chunks(3) {
        let b = [
            bloco[0],
            bloco.get(1).copied().unwrap_or(0),
            bloco.get(2).copied().unwrap_or(0),
        ];
        let n = (u32::from(b[0]) << 16) | (u32::from(b[1]) << 8) | u32::from(b[2]);
        saida.push(ALFABETO[((n >> 18) & 63) as usize] as char);
        saida.push(ALFABETO[((n >> 12) & 63) as usize] as char);
        saida.push(if bloco.len() > 1 {
            ALFABETO[((n >> 6) & 63) as usize] as char
        } else {
            '='
        });
        saida.push(if bloco.len() > 2 {
            ALFABETO[(n & 63) as usize] as char
        } else {
            '='
        });
    }
    saida
}

/// Base64 em linhas de 76 caracteres, terminadas em CRLF.
fn base64_em_linhas(bytes: &[u8]) -> String {
    let codificado = base64(bytes);
    let mut saida = String::with_capacity(codificado.len() + codificado.len() / 76 * 2 + 2);
    for linha in codificado.as_bytes().chunks(76) {
        saida.push_str(&String::from_utf8_lossy(linha));
        saida.push_str("\r\n");
    }
    saida
}

/// Cabeçalho com texto fora do ASCII: palavras codificadas (RFC 2047), uma por pedaço.
fn cabecalho_texto(texto: &str) -> String {
    if texto.is_ascii() {
        return texto.to_string();
    }
    let mut pedacos: Vec<String> = Vec::new();
    let mut atual = String::new();
    for c in texto.chars() {
        if atual.len() + c.len_utf8() > 42 {
            pedacos.push(std::mem::take(&mut atual));
        }
        atual.push(c);
    }
    if !atual.is_empty() {
        pedacos.push(atual);
    }
    pedacos
        .iter()
        .map(|p| format!("=?UTF-8?B?{}?=", base64(p.as_bytes())))
        .collect::<Vec<_>>()
        .join("\r\n ")
}

/// Lista de endereços em cabeçalho, dobrada em linhas curtas.
fn cabecalho_enderecos(nome: &str, enderecos: &[String]) -> String {
    let mut saida = format!("{nome}: ");
    let mut linha = saida.len();
    for (i, e) in enderecos.iter().enumerate() {
        let sep = if i + 1 < enderecos.len() { "," } else { "" };
        if i > 0 && linha + e.len() + 2 > 76 {
            saida.push_str("\r\n ");
            linha = 1;
        } else if i > 0 {
            saida.push(' ');
            linha += 1;
        }
        let _ = write!(saida, "{e}{sep}");
        linha += e.len() + sep.len();
    }
    saida.push_str("\r\n");
    saida
}

fn percentual(texto: &str) -> String {
    let mut saida = String::new();
    for b in texto.bytes() {
        if b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_' | b'.') {
            saida.push(b as char);
        } else {
            let _ = write!(saida, "%{b:02X}");
        }
    }
    saida
}

fn nome_do_anexo(caminho: &Path) -> String {
    let nome = caminho
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_else(|| "anexo".to_string());
    limpar_assunto(&nome)
}

fn nome_ascii(nome: &str) -> String {
    nome.chars()
        .map(|c| {
            if c.is_ascii_graphic() && !matches!(c, '"' | '\\' | ';') || c == ' ' {
                c
            } else {
                '_'
            }
        })
        .collect()
}

fn fronteira() -> Result<String, ErroEmail> {
    let mut bytes = [0u8; 12];
    getrandom::fill(&mut bytes).map_err(|e| ErroEmail::Temporario(e.to_string()))?;
    let hex: String = bytes.iter().map(|b| format!("{b:02x}")).collect();
    Ok(format!("----=_AIE_{hex}"))
}

/// Escreve o `.eml` do rascunho em `saida`, lendo os anexos aos pedaços (sem carregar o arquivo
/// inteiro na memória). O cabeçalho `X-Unsent: 1` faz o Outlook abrir a mensagem como rascunho
/// editável, nunca como mensagem recebida.
pub fn escrever_eml(rascunho: &RascunhoEmail, saida: &mut impl Write) -> Result<(), ErroEmail> {
    let io = |e: std::io::Error| ErroEmail::Temporario(e.to_string());
    let mut cabecalho = String::from("X-Unsent: 1\r\n");
    if !rascunho.para.is_empty() {
        cabecalho.push_str(&cabecalho_enderecos("To", &rascunho.para));
    }
    if !rascunho.cc.is_empty() {
        cabecalho.push_str(&cabecalho_enderecos("Cc", &rascunho.cc));
    }
    if !rascunho.cco.is_empty() {
        cabecalho.push_str(&cabecalho_enderecos("Bcc", &rascunho.cco));
    }
    let _ = write!(
        cabecalho,
        "Subject: {}\r\nMIME-Version: 1.0\r\n",
        cabecalho_texto(&limpar_assunto(&rascunho.assunto))
    );
    let corpo = base64_em_linhas(rascunho.corpo_html.as_bytes());
    if rascunho.anexos.is_empty() {
        cabecalho.push_str(
            "Content-Type: text/html; charset=\"utf-8\"\r\nContent-Transfer-Encoding: base64\r\n\r\n",
        );
        saida.write_all(cabecalho.as_bytes()).map_err(io)?;
        saida.write_all(corpo.as_bytes()).map_err(io)?;
        return Ok(());
    }

    let marca = fronteira()?;
    let _ = write!(
        cabecalho,
        "Content-Type: multipart/mixed; boundary=\"{marca}\"\r\n\r\n"
    );
    saida.write_all(cabecalho.as_bytes()).map_err(io)?;
    let parte_html = format!(
        "--{marca}\r\nContent-Type: text/html; charset=\"utf-8\"\r\nContent-Transfer-Encoding: base64\r\n\r\n{corpo}\r\n"
    );
    saida.write_all(parte_html.as_bytes()).map_err(io)?;

    for (i, caminho) in rascunho.anexos.iter().enumerate() {
        let numero = i + 1;
        if !caminho.is_file() {
            return Err(ErroEmail::AnexoInexistente(numero));
        }
        let mut arquivo = File::open(caminho).map_err(|_| ErroEmail::AnexoIlegivel(numero))?;
        let nome = nome_do_anexo(caminho);
        let parte = format!(
            "--{marca}\r\nContent-Type: application/octet-stream; name=\"{ascii}\"\r\nContent-Transfer-Encoding: base64\r\nContent-Disposition: attachment; filename=\"{ascii}\"; filename*=UTF-8''{pct}\r\n\r\n",
            ascii = nome_ascii(&nome),
            pct = percentual(&nome)
        );
        saida.write_all(parte.as_bytes()).map_err(io)?;
        // 57 bytes viram exatamente 76 caracteres em base64: um múltiplo de 57 por leitura
        // mantém as linhas completas.
        let mut buffer = vec![0u8; 57 * 1024];
        loop {
            let lidos = ler_completo(&mut arquivo, &mut buffer)
                .map_err(|_| ErroEmail::AnexoIlegivel(numero))?;
            if lidos == 0 {
                break;
            }
            saida
                .write_all(base64_em_linhas(&buffer[..lidos]).as_bytes())
                .map_err(io)?;
            if lidos < buffer.len() {
                break;
            }
        }
        saida.write_all(b"\r\n").map_err(io)?;
    }
    saida
        .write_all(format!("--{marca}--\r\n").as_bytes())
        .map_err(io)
}

fn ler_completo(origem: &mut impl Read, buffer: &mut [u8]) -> std::io::Result<usize> {
    let mut total = 0;
    while total < buffer.len() {
        let n = origem.read(&mut buffer[total..])?;
        if n == 0 {
            break;
        }
        total += n;
    }
    Ok(total)
}

// ---------------------------------------------------------------------------------------------
// Abertura
// ---------------------------------------------------------------------------------------------

fn id_aleatorio() -> Result<String, ErroEmail> {
    let mut bytes = [0u8; 8];
    getrandom::fill(&mut bytes).map_err(|e| ErroEmail::Temporario(e.to_string()))?;
    Ok(bytes.iter().map(|b| format!("{b:02x}")).collect())
}

/// Apaga temporários antigos que ficaram (app fechado antes da limpeza, por exemplo).
fn limpar_antigos(pasta: &Path) {
    let Ok(entradas) = std::fs::read_dir(pasta) else {
        return;
    };
    for entrada in entradas.flatten() {
        let velho = entrada
            .metadata()
            .and_then(|m| m.modified())
            .ok()
            .and_then(|m| m.elapsed().ok())
            .is_some_and(|idade| idade > IDADE_LIMPEZA);
        if velho {
            let _ = std::fs::remove_file(entrada.path());
        }
    }
}

/// Dados do rascunho para o script do PowerShell (JSON UTF-8).
fn dados_do_script(rascunho: &RascunhoEmail) -> Zeroizing<String> {
    let anexos: Vec<String> = rascunho
        .anexos
        .iter()
        .map(|a| a.display().to_string())
        .collect();
    Zeroizing::new(
        serde_json::json!({
            "para": rascunho.para,
            "cc": rascunho.cc,
            "cco": rascunho.cco,
            "assunto": limpar_assunto(&rascunho.assunto),
            "html": rascunho.corpo_html.as_str(),
            "anexos": anexos,
        })
        .to_string(),
    )
}

/// Abre o rascunho no Outlook: tenta o COM do clássico e, se falhar, o `.eml`.
/// `pasta` guarda os temporários (criada se não existir).
pub fn abrir_rascunho(rascunho: &RascunhoEmail, pasta: &Path) -> Result<MetodoAbertura, ErroEmail> {
    preparar_abertura(rascunho, pasta)?;
    match abrir_por_com(rascunho, pasta) {
        Ok(()) => Ok(MetodoAbertura::Com),
        Err(_) => {
            abrir_por_eml(rascunho, pasta)?;
            Ok(MetodoAbertura::Eml)
        }
    }
}

/// Abre o rascunho só pelo método pedido, sem o plano B (conferência manual de cada Outlook).
pub fn abrir_rascunho_por(
    rascunho: &RascunhoEmail,
    pasta: &Path,
    metodo: MetodoAbertura,
) -> Result<MetodoAbertura, ErroEmail> {
    preparar_abertura(rascunho, pasta)?;
    match metodo {
        MetodoAbertura::Com => abrir_por_com(rascunho, pasta)?,
        MetodoAbertura::Eml => abrir_por_eml(rascunho, pasta)?,
    }
    Ok(metodo)
}

fn preparar_abertura(rascunho: &RascunhoEmail, pasta: &Path) -> Result<(), ErroEmail> {
    for (i, anexo) in rascunho.anexos.iter().enumerate() {
        if !anexo.is_file() {
            return Err(ErroEmail::AnexoInexistente(i + 1));
        }
    }
    std::fs::create_dir_all(pasta).map_err(|e| ErroEmail::Temporario(e.to_string()))?;
    limpar_antigos(pasta);
    Ok(())
}

#[cfg(windows)]
fn abrir_por_com(rascunho: &RascunhoEmail, pasta: &Path) -> Result<(), ErroEmail> {
    use std::os::windows::process::CommandExt;
    use std::process::{Command, Stdio};

    let id = id_aleatorio()?;
    let arquivo_dados = pasta.join(format!("rascunho-{id}.json"));
    let arquivo_script = pasta.join(format!("rascunho-{id}.ps1"));
    let resultado = (|| -> Result<(), ErroEmail> {
        std::fs::write(&arquivo_dados, dados_do_script(rascunho).as_bytes())
            .map_err(|e| ErroEmail::Temporario(e.to_string()))?;
        std::fs::write(&arquivo_script, SCRIPT_COM)
            .map_err(|e| ErroEmail::Temporario(e.to_string()))?;
        let mut filho = Command::new("powershell.exe")
            .args([
                "-NoProfile",
                "-NonInteractive",
                "-ExecutionPolicy",
                "Bypass",
                "-WindowStyle",
                "Hidden",
                "-File",
            ])
            .arg(&arquivo_script)
            .arg(&arquivo_dados)
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .creation_flags(CREATE_NO_WINDOW)
            .spawn()
            .map_err(|e| ErroEmail::Abertura(e.to_string()))?;
        let inicio = Instant::now();
        loop {
            match filho.try_wait() {
                Ok(Some(status)) if status.success() => return Ok(()),
                Ok(Some(_)) => {
                    return Err(ErroEmail::Abertura(
                        "o Outlook clássico não respondeu à automação (COM)".to_string(),
                    ))
                }
                Ok(None) if inicio.elapsed() > TEMPO_LIMITE_COM => {
                    let _ = filho.kill();
                    let _ = filho.wait();
                    return Err(ErroEmail::Abertura(
                        "o Outlook clássico demorou demais para abrir".to_string(),
                    ));
                }
                Ok(None) => std::thread::sleep(Duration::from_millis(50)),
                Err(e) => return Err(ErroEmail::Abertura(e.to_string())),
            }
        }
    })();
    let _ = std::fs::remove_file(&arquivo_dados);
    let _ = std::fs::remove_file(&arquivo_script);
    resultado
}

#[cfg(not(windows))]
fn abrir_por_com(_rascunho: &RascunhoEmail, _pasta: &Path) -> Result<(), ErroEmail> {
    Err(ErroEmail::Abertura(
        "a automação do Outlook só existe no Windows".to_string(),
    ))
}

fn abrir_por_eml(rascunho: &RascunhoEmail, pasta: &Path) -> Result<(), ErroEmail> {
    let caminho = pasta.join(format!("rascunho-{}.eml", id_aleatorio()?));
    let gravacao = (|| -> Result<(), ErroEmail> {
        let arquivo = File::create(&caminho).map_err(|e| ErroEmail::Temporario(e.to_string()))?;
        let mut escritor = std::io::BufWriter::new(arquivo);
        escrever_eml(rascunho, &mut escritor)?;
        escritor
            .flush()
            .map_err(|e| ErroEmail::Temporario(e.to_string()))
    })();
    if let Err(e) = gravacao {
        let _ = std::fs::remove_file(&caminho);
        return Err(e);
    }
    if let Err(e) = abrir_no_programa_padrao(&caminho) {
        let _ = std::fs::remove_file(&caminho);
        return Err(ErroEmail::Abertura(e));
    }
    // O Outlook lê o arquivo ao abrir; apaga depois de um tempo (e, se o app fechar antes, a
    // limpeza do próximo rascunho leva o que sobrou).
    std::thread::spawn(move || {
        std::thread::sleep(VIDA_DO_EML);
        let _ = std::fs::remove_file(&caminho);
    });
    Ok(())
}

#[cfg(windows)]
fn abrir_no_programa_padrao(caminho: &Path) -> Result<(), String> {
    use windows::core::PCWSTR;
    use windows::Win32::UI::Shell::ShellExecuteW;
    use windows::Win32::UI::WindowsAndMessaging::SW_SHOWNORMAL;

    let bruto = caminho.to_string_lossy();
    let alvo = bruto.strip_prefix(r"\\?\").unwrap_or(&bruto);
    let operacao: Vec<u16> = "open\0".encode_utf16().collect();
    let arquivo: Vec<u16> = alvo.encode_utf16().chain(std::iter::once(0)).collect();
    // SAFETY: os dois ponteiros UTF-16 terminam em NUL e valem durante toda a chamada.
    let resultado = unsafe {
        ShellExecuteW(
            None,
            PCWSTR(operacao.as_ptr()),
            PCWSTR(arquivo.as_ptr()),
            PCWSTR::null(),
            PCWSTR::null(),
            SW_SHOWNORMAL,
        )
    };
    match resultado.0 as isize {
        c if c > 32 => Ok(()),
        31 => Err("nenhum programa padrão está associado a arquivos .eml".to_string()),
        c => Err(format!(
            "o Windows não conseguiu abrir o arquivo (código {c})"
        )),
    }
}

#[cfg(not(windows))]
fn abrir_no_programa_padrao(_caminho: &Path) -> Result<(), String> {
    Err("abrir o rascunho só existe no Windows".to_string())
}

#[cfg(test)]
mod testes {
    use super::*;

    fn rascunho(anexos: Vec<PathBuf>) -> RascunhoEmail {
        RascunhoEmail {
            para: vec!["teste@exemplo.invalid".to_string()],
            cc: vec!["copia@exemplo.invalid".to_string()],
            cco: vec!["oculta@exemplo.invalid".to_string()],
            assunto: "Proposta açaí".to_string(),
            corpo_html: Zeroizing::new("<p>Olá, mundo</p>".to_string()),
            anexos,
        }
    }

    fn eml(r: &RascunhoEmail) -> String {
        let mut buf = Vec::new();
        escrever_eml(r, &mut buf).unwrap();
        String::from_utf8(buf).unwrap()
    }

    #[test]
    fn base64_confere_os_vetores_do_rfc_4648() {
        for (entrada, esperado) in [
            ("", ""),
            ("f", "Zg=="),
            ("fo", "Zm8="),
            ("foo", "Zm9v"),
            ("foob", "Zm9vYg=="),
            ("fooba", "Zm9vYmE="),
            ("foobar", "Zm9vYmFy"),
        ] {
            assert_eq!(base64(entrada.as_bytes()), esperado);
        }
    }

    #[test]
    fn enderecos_sao_separados_conferidos_e_sem_repeticao() {
        let ok = normalizar_enderecos(
            &["a@x.invalid; B@x.invalid, a@X.invalid\nc@y.invalid".to_string()],
            "para",
        )
        .unwrap();
        assert_eq!(ok, ["a@x.invalid", "B@x.invalid", "c@y.invalid"]);
        assert!(normalizar_enderecos(&[], "para").unwrap().is_empty());
        for ruim in [
            "sem-arroba",
            "@x.invalid",
            "a@",
            "a@@x.invalid",
            "a b@x.invalid",
            "a@x..invalid",
            "<a@x.invalid>",
            "a@x.invalid\u{0}",
        ] {
            let e = normalizar_enderecos(&[ruim.to_string()], "cc").unwrap_err();
            assert_eq!(e, ErroEmail::EnderecoInvalido("cc"));
            assert!(!e.to_string().contains(ruim.trim()) || ruim.trim().is_empty());
        }
    }

    #[test]
    fn assunto_nao_quebra_o_cabecalho() {
        assert_eq!(
            limpar_assunto("Oi\r\nBcc: alguem@x.invalid"),
            "Oi  Bcc: alguem@x.invalid"
        );
    }

    #[test]
    fn eml_sem_anexo_tem_x_unsent_destinatarios_e_html_em_base64() {
        let texto = eml(&rascunho(vec![]));
        assert!(texto.starts_with("X-Unsent: 1\r\n"));
        assert!(texto.contains("To: teste@exemplo.invalid\r\n"));
        assert!(texto.contains("Cc: copia@exemplo.invalid\r\n"));
        assert!(texto.contains("Bcc: oculta@exemplo.invalid\r\n"));
        assert!(texto.contains("Subject: =?UTF-8?B?"));
        assert!(texto.contains("Content-Type: text/html; charset=\"utf-8\""));
        assert!(!texto.contains("multipart"));
        let corpo = texto.split("\r\n\r\n").nth(1).unwrap();
        assert_eq!(corpo.trim(), base64("<p>Olá, mundo</p>".as_bytes()));
        // O corpo nunca vai em claro no arquivo.
        assert!(!texto.contains("mundo"));
    }

    #[test]
    fn eml_com_anexo_e_multipart_com_nome_em_utf8() {
        let dir = tempfile::tempdir().unwrap();
        let anexo = dir.path().join("relatório ç.7z");
        let conteudo: Vec<u8> = (0..=255u8).cycle().take(57 * 1024 + 10).collect();
        std::fs::write(&anexo, &conteudo).unwrap();
        let texto = eml(&rascunho(vec![anexo]));
        assert!(texto.contains("Content-Type: multipart/mixed; boundary=\""));
        assert!(texto.contains("Content-Disposition: attachment; filename=\"relat_rio _.7z\""));
        assert!(texto.contains("filename*=UTF-8''relat%C3%B3rio%20%C3%A7.7z"));
        assert!(texto.trim_end().ends_with("--"));
        // Todas as linhas ficam dentro do limite do MIME.
        assert!(texto.split("\r\n").all(|l| l.len() <= 998));
        // O anexo volta inteiro ao decodificar.
        let marca = "Content-Disposition: attachment";
        let parte = texto.split(marca).nth(1).unwrap();
        let b64: String = parte
            .split("\r\n\r\n")
            .nth(1)
            .unwrap()
            .lines()
            .take_while(|l| !l.starts_with("--"))
            .collect();
        assert_eq!(b64, base64(&conteudo));
    }

    #[test]
    fn anexo_inexistente_recusa_sem_abrir_nada() {
        let dir = tempfile::tempdir().unwrap();
        let r = rascunho(vec![dir.path().join("nao-existe.7z")]);
        assert_eq!(
            abrir_rascunho(&r, &dir.path().join("tmp")).unwrap_err(),
            ErroEmail::AnexoInexistente(1)
        );
        // Nada foi criado na pasta temporária.
        assert!(!dir.path().join("tmp").exists());
    }

    #[test]
    fn dados_do_script_levam_tudo_em_json() {
        let r = rascunho(vec![PathBuf::from("C:\\x\\a.7z")]);
        let dados: serde_json::Value = serde_json::from_str(&dados_do_script(&r)).unwrap();
        assert_eq!(dados["para"][0], "teste@exemplo.invalid");
        assert_eq!(dados["html"], "<p>Olá, mundo</p>");
        assert_eq!(dados["anexos"][0], "C:\\x\\a.7z");
    }

    #[test]
    fn script_com_e_ascii_e_nunca_envia() {
        assert!(SCRIPT_COM.is_ascii());
        assert!(SCRIPT_COM.contains("Display()"));
        assert!(!SCRIPT_COM.contains(".Send"));
        assert!(!SCRIPT_COM.contains(".Save"));
    }

    #[test]
    fn limpeza_apaga_so_o_que_e_velho() {
        let dir = tempfile::tempdir().unwrap();
        let novo = dir.path().join("novo.eml");
        std::fs::write(&novo, b"x").unwrap();
        limpar_antigos(dir.path());
        assert!(novo.exists());
    }
}
