//! Anexos: copia um arquivo escolhido pelo usuário (em qualquer lugar do computador) para a pasta
//! de anexos do cofre, sem nunca sobrescrever um arquivo que já existe.

use std::fs::{self, OpenOptions};
use std::io::{self, ErrorKind};
use std::path::{Component, Path, PathBuf};

use serde::Serialize;

use crate::caminho::nome_reservado_do_windows;
use crate::erros::{ErroNota, ResultadoNota};

/// Pasta de anexos na raiz do cofre. É uma pasta do COFRE do usuário (combinada com ele e
/// descrita no CLAUDE.md do cofre), não uma pasta de dados do app; por isso fica aqui e não em
/// `ai_ecosystem_core::pastas`.
pub const PASTA_ANEXOS: &str = "Anexos";

/// Tamanho máximo, em bytes, de um arquivo anexado (200 MB).
pub const LIMITE_ANEXO_BYTES: u64 = 200 * 1024 * 1024;

/// Quantidade máxima de caracteres do nome do arquivo anexado.
const MAXIMO_CARACTERES_NOME: usize = 200;

/// Maior número acrescentado ao nome quando ele já existe ("foto 999.png").
const MAXIMO_NUMERO: u32 = 999;

/// Quantas vezes a reserva do nome é refeita quando outro programa cria o mesmo nome no meio.
const TENTATIVAS_RESERVA: u32 = 5;

/// Nome usado quando o nome de origem fica vazio depois de saneado.
const NOME_PADRAO: &str = "anexo";

/// Extensões (minúsculas) que o Obsidian mostra embutidas: imagens, áudio, vídeo e PDF.
const EXTENSOES_MIDIA: [&str; 20] = [
    "png", "jpg", "jpeg", "gif", "webp", "svg", "bmp", "avif", "mp3", "wav", "ogg", "m4a", "flac",
    "webm", "opus", "mp4", "mov", "mkv", "ogv", "pdf",
];

/// Anexo copiado para o cofre.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct AnexoCriado {
    /// Caminho relativo ao cofre, com "/" (ex.: "Anexos/foto.png").
    pub caminho: String,
    /// Nome do arquivo na pasta de anexos.
    pub nome: String,
    /// Tamanho copiado, em bytes.
    pub tamanho: u64,
    /// Indica se o anexo deve entrar como embed (`![[...]]`).
    pub eh_midia: bool,
}

/// Cria o erro de disco com o caminho.
fn disco(caminho: &Path, erro: io::Error) -> ErroNota {
    ErroNota::Disco(format!("{}: {erro}", caminho.display()))
}

/// Separa o nome em base e extensão (com o ponto). Um ponto no começo não inicia extensão.
fn separar_extensao(nome: &str) -> (&str, &str) {
    match nome.rfind('.') {
        Some(indice) if indice > 0 => nome.split_at(indice),
        _ => (nome, ""),
    }
}

/// Tira espaços e pontos do fim.
fn aparar_fim(texto: &str) -> &str {
    texto.trim_end_matches([' ', '.'])
}

/// Corta o nome em `MAXIMO_CARACTERES_NOME` caracteres preservando a extensão, quando ela é curta.
fn limitar_caracteres(nome: &str) -> String {
    if nome.chars().count() <= MAXIMO_CARACTERES_NOME {
        return nome.to_string();
    }
    let (base, extensao) = separar_extensao(nome);
    let tamanho_extensao = extensao.chars().count();
    if extensao.is_empty() || tamanho_extensao >= MAXIMO_CARACTERES_NOME / 2 {
        let cortado: String = nome.chars().take(MAXIMO_CARACTERES_NOME).collect();
        return aparar_fim(&cortado).to_string();
    }
    let cortada: String = base
        .chars()
        .take(MAXIMO_CARACTERES_NOME - tamanho_extensao)
        .collect();
    let base_final = aparar_fim(&cortada);
    if base_final.is_empty() {
        format!("{NOME_PADRAO}{extensao}")
    } else {
        format!("{base_final}{extensao}")
    }
}

/// Caracteres que quebram um wikilink no Obsidian (`[[...]]`, `#` de título, `^` de bloco).
fn quebra_wikilink(c: char) -> bool {
    matches!(c, '[' | ']' | '#' | '^')
}

/// Saneia o nome de um arquivo para gravá-lo na pasta de anexos: troca `<>:"/\|?*`, os
/// caracteres que quebram wikilinks (`[`, `]`, `#`, `^`) e os de controle por "_", troca o ponto
/// inicial de um nome oculto por "_", tira espaços e pontos do começo e do fim, limita a 200
/// caracteres preservando a extensão e prefixa "_" em nomes reservados do Windows. Nome vazio vira
/// "anexo". Anexos não exigem extensão.
pub fn nome_de_anexo_seguro(nome: &str) -> String {
    let trocado: String = nome
        .chars()
        .map(|c| {
            if c.is_control()
                || quebra_wikilink(c)
                || matches!(c, '<' | '>' | ':' | '"' | '/' | '\\' | '|' | '?' | '*')
            {
                '_'
            } else {
                c
            }
        })
        .collect();
    let sem_espacos = trocado.trim_matches(' ');
    // Só espaços e pontos ("...", " . "): não há nome a preservar.
    if sem_espacos.trim_matches([' ', '.']).is_empty() {
        return NOME_PADRAO.to_string();
    }
    // O ponto inicial de um nome oculto (".env") vira "_" antes de aparar, para não sumir.
    let visivel = match sem_espacos.strip_prefix('.') {
        Some(resto) => format!("_{resto}"),
        None => sem_espacos.to_string(),
    };
    let aparado = visivel.trim_matches([' ', '.']);
    let mut final_ = limitar_caracteres(aparado);
    if final_.is_empty() {
        return NOME_PADRAO.to_string();
    }
    if nome_reservado_do_windows(&final_) {
        final_.insert(0, '_');
    }
    final_
}

/// Devolve o primeiro nome livre: o próprio `nome`, ou "base 1.ext", "base 2.ext"... até 999,
/// como o Obsidian faz. `None` se todos estiverem ocupados.
pub fn proximo_nome_livre(existe: impl Fn(&str) -> bool, nome: &str) -> Option<String> {
    if !existe(nome) {
        return Some(nome.to_string());
    }
    let (base, extensao) = separar_extensao(nome);
    (1..=MAXIMO_NUMERO)
        .map(|numero| format!("{base} {numero}{extensao}"))
        .find(|candidato| !existe(candidato))
}

/// Diz se o anexo é mídia que o Obsidian embute (imagem, áudio, vídeo ou PDF), pela extensão.
pub fn eh_midia(nome: &str) -> bool {
    let (_, extensao) = separar_extensao(nome);
    let Some(sem_ponto) = extensao.strip_prefix('.') else {
        return false;
    };
    EXTENSOES_MIDIA.contains(&sem_ponto.to_lowercase().as_str())
}

/// Confere o tamanho do arquivo contra `LIMITE_ANEXO_BYTES`.
pub fn validar_tamanho(tamanho: u64) -> ResultadoNota<()> {
    if tamanho > LIMITE_ANEXO_BYTES {
        let megabytes = format!("{:.1}", tamanho as f64 / (1024.0 * 1024.0)).replace('.', ",");
        return Err(ErroNota::Limite(format!(
            "O arquivo tem {megabytes} MB; o limite para anexos é 200 MB."
        )));
    }
    Ok(())
}

/// Garante a pasta de anexos e devolve o caminho canônico dela, conferindo que continua dentro do
/// cofre mesmo se for um link simbólico. Não cria nada através de um link quebrado.
fn preparar_pasta_anexos(cofre: &Path, cofre_canonico: &Path) -> ResultadoNota<PathBuf> {
    let pasta = cofre.join(PASTA_ANEXOS);
    match fs::symlink_metadata(&pasta) {
        Ok(_) => {}
        Err(erro) if erro.kind() == ErrorKind::NotFound => match fs::create_dir(&pasta) {
            Ok(()) => {}
            Err(erro) if erro.kind() == ErrorKind::AlreadyExists => {}
            Err(erro) => return Err(disco(&pasta, erro)),
        },
        Err(erro) => return Err(disco(&pasta, erro)),
    }
    // Um link simbólico quebrado existe no disco mas não se resolve: não é seguro.
    let canonica = fs::canonicalize(&pasta).map_err(|_| ErroNota::ForaDoCofre)?;
    if !canonica.starts_with(cofre_canonico) {
        return Err(ErroNota::ForaDoCofre);
    }
    if !canonica.is_dir() {
        return Err(ErroNota::Disco(format!(
            "{}: já existe e não é uma pasta",
            pasta.display()
        )));
    }
    Ok(canonica)
}

/// Recusa a origem que está dentro de uma pasta (ou é um arquivo) oculta do cofre.
fn conferir_origem_no_cofre(origem_canonica: &Path, cofre_canonico: &Path) -> ResultadoNota<()> {
    let Ok(relativo) = origem_canonica.strip_prefix(cofre_canonico) else {
        return Ok(());
    };
    let oculto = relativo.components().any(|componente| {
        matches!(componente, Component::Normal(parte) if parte.to_string_lossy().starts_with('.'))
    });
    if oculto {
        return Err(ErroNota::Limite(
            "O arquivo está numa pasta oculta do cofre e não pode ser anexado.".to_string(),
        ));
    }
    Ok(())
}

/// Reserva o nome final criando um arquivo vazio com `create_new`, que falha se o nome já existe.
/// Se outro programa criar o mesmo nome entre a procura e a reserva, procura de novo.
fn reservar_destino(pasta: &Path, nome: &str) -> ResultadoNota<(String, PathBuf)> {
    for _ in 0..TENTATIVAS_RESERVA {
        let Some(candidato) =
            proximo_nome_livre(|n| fs::symlink_metadata(pasta.join(n)).is_ok(), nome)
        else {
            break;
        };
        let destino = pasta.join(&candidato);
        match OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&destino)
        {
            Ok(_) => return Ok((candidato, destino)),
            Err(erro) if erro.kind() == ErrorKind::AlreadyExists => continue,
            Err(erro) => return Err(disco(&destino, erro)),
        }
    }
    Err(ErroNota::Limite(format!(
        "Já existem anexos demais chamados \"{nome}\". Renomeie o arquivo e tente de novo."
    )))
}

/// Reserva o nome, executa `gravar` no arquivo temporário, valida o tamanho final e move para o
/// destino final. Se qualquer etapa falhar, limpa o temporário e a reserva.
fn gravar_anexo_no_destino(
    pasta: &Path,
    nome: &str,
    gravar: impl FnOnce(&Path) -> ResultadoNota<u64>,
) -> ResultadoNota<AnexoCriado> {
    let (nome_final, destino) = reservar_destino(pasta, nome)?;
    let temporario = pasta.join(format!(".{nome_final}.aie-tmp-{}", std::process::id()));
    let desfazer = |erro: ErroNota| {
        let _ = fs::remove_file(&temporario);
        let _ = fs::remove_file(&destino);
        erro
    };

    let gravados = gravar(&temporario).map_err(desfazer)?;
    validar_tamanho(gravados).map_err(desfazer)?;
    fs::rename(&temporario, &destino).map_err(|erro| desfazer(disco(&destino, erro)))?;

    Ok(AnexoCriado {
        caminho: format!("{PASTA_ANEXOS}/{nome_final}"),
        eh_midia: eh_midia(&nome_final),
        nome: nome_final,
        tamanho: gravados,
    })
}

/// Copia o arquivo `origem` (que pode estar fora do cofre) para a pasta de anexos do cofre, com o
/// nome saneado e numerado se já existir. Nunca sobrescreve um arquivo existente.
///
/// A cópia vai primeiro para um temporário oculto na mesma pasta (`.<nome>.aie-tmp-<pid>`) e
/// depois é renomeada para o nome final. O nome final é reservado antes com um arquivo vazio
/// criado por `create_new`, então dois anexos nunca disputam o mesmo nome; o `rename` substitui só
/// essa reserva. Resta um risco pequeno: se outro programa gravar no arquivo reservado (vazio)
/// entre a reserva e o `rename`, essa gravação se perde. Se a cópia ou o `rename` falhar, o
/// temporário e a reserva são apagados.
pub fn anexar_arquivo(cofre: &Path, origem: &Path) -> ResultadoNota<AnexoCriado> {
    let cofre_canonico = fs::canonicalize(cofre).map_err(|erro| disco(cofre, erro))?;

    let metadados = match fs::metadata(origem) {
        Ok(metadados) => metadados,
        Err(erro) if erro.kind() == ErrorKind::NotFound => {
            return Err(ErroNota::Limite(format!(
                "O arquivo escolhido não existe: {}",
                origem.display()
            )))
        }
        Err(erro) => return Err(disco(origem, erro)),
    };
    if metadados.is_dir() {
        return Err(ErroNota::Limite(
            "Escolha um arquivo: pastas não podem ser anexadas.".to_string(),
        ));
    }
    if !metadados.is_file() {
        return Err(ErroNota::Limite(
            "O item escolhido não é um arquivo comum e não pode ser anexado.".to_string(),
        ));
    }
    validar_tamanho(metadados.len())?;

    let origem_canonica = fs::canonicalize(origem).map_err(|erro| disco(origem, erro))?;
    conferir_origem_no_cofre(&origem_canonica, &cofre_canonico)?;

    let nome_origem = origem_canonica
        .file_name()
        .map(|nome| nome.to_string_lossy().into_owned())
        .unwrap_or_default();
    let nome = nome_de_anexo_seguro(&nome_origem);

    let pasta = preparar_pasta_anexos(cofre, &cofre_canonico)?;

    // A origem já é o próprio destino (o arquivo está em Anexos com esse nome): não duplica.
    if let Ok(destino_existente) = fs::canonicalize(pasta.join(&nome)) {
        if destino_existente == origem_canonica {
            return Err(ErroNota::Limite(format!(
                "O arquivo já está na pasta de anexos: {PASTA_ANEXOS}/{nome}"
            )));
        }
    }

    gravar_anexo_no_destino(&pasta, &nome, |temporario| {
        fs::copy(&origem_canonica, temporario).map_err(|erro| disco(&origem_canonica, erro))
    })
}

/// Grava um arquivo recebido em memória (ex.: arrastar e soltar do Windows Explorer) na pasta
/// de anexos do cofre, com nome saneado e numerado se já existir. Nunca sobrescreve.
pub fn anexar_bytes(cofre: &Path, nome_origem: &str, dados: &[u8]) -> ResultadoNota<AnexoCriado> {
    validar_tamanho(dados.len() as u64)?;
    let cofre_canonico = fs::canonicalize(cofre).map_err(|erro| disco(cofre, erro))?;
    let nome = nome_de_anexo_seguro(nome_origem);
    let pasta = preparar_pasta_anexos(cofre, &cofre_canonico)?;

    gravar_anexo_no_destino(&pasta, &nome, |temporario| {
        fs::write(temporario, dados).map_err(|erro| disco(temporario, erro))?;
        Ok(dados.len() as u64)
    })
}
