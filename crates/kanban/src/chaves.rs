//! Chaves únicas de quadros Kanban (`BOAR` em `BOAR-12`) e mensagens de validação.

use std::fmt;

use crate::quadro::gerar_chave_do_quadro;

/// Quantidade máxima de letras permitidas para a chave de um quadro (`BOARD_KEY_MAX_LENGTH`).
pub const TAMANHO_MAXIMO_CHAVE_QUADRO: usize = 5;

/// Chave padrão quando não é possível extrair letras do título do quadro (`DEFAULT_BOARD_KEY`).
pub const CHAVE_QUADRO_PADRAO: &str = "KB";

/// Motivo de rejeição do formato de uma chave informada pelo usuário (`BoardKeyFormatError`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MotivoFormatoChave {
    Vazia,
    MuitoLonga,
    CaracteresInvalidos,
}

/// Resultado da verificação de formato de uma chave de quadro (`BoardKeyFormat`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum FormatoChaveQuadro {
    Valida(String),
    Invalida(MotivoFormatoChave),
}

/// Erro lançado quando um quadro tenta criar tickets com uma chave pertencente a outro quadro.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ErroConflitoDeChave {
    pub chave: String,
    /// Caminho relativo ao cofre do quadro que possui a chave.
    pub dono: String,
}

impl fmt::Display for ErroConflitoDeChave {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "A chave \"{}\" já é usada pelo quadro \"{}\". Nenhum ticket foi criado: defina outra chave para este quadro (clique na chave no cabeçalho do quadro) antes de criar tickets.",
            self.chave,
            rotulo_do_quadro(&self.dono)
        )
    }
}

impl std::error::Error for ErroConflitoDeChave {}

/// Remove espaços das extremidades e converte a chave para maiúsculas (`normalizeBoardKey`).
pub fn normalizar_chave(bruto: &str) -> String {
    bruto.trim().to_uppercase()
}

/// Valida uma chave de quadro (1 a 5 letras ASCII A-Z; minúsculas são aceitas e convertidas) (`checkBoardKeyFormat`).
pub fn verificar_formato_da_chave(bruto: &str) -> FormatoChaveQuadro {
    let texto = bruto.trim();
    if texto.is_empty() {
        return FormatoChaveQuadro::Invalida(MotivoFormatoChave::Vazia);
    }
    if !texto.chars().all(|c| c.is_ascii_alphabetic()) {
        return FormatoChaveQuadro::Invalida(MotivoFormatoChave::CaracteresInvalidos);
    }
    if texto.chars().count() > TAMANHO_MAXIMO_CHAVE_QUADRO {
        return FormatoChaveQuadro::Invalida(MotivoFormatoChave::MuitoLonga);
    }
    FormatoChaveQuadro::Valida(texto.to_ascii_uppercase())
}

/// Deriva a chave a partir do título do quadro: apenas letras A-Z, no máximo 5, nunca vazia (`deriveBoardKey`).
pub fn derivar_chave_do_quadro(titulo: &str) -> String {
    let letras: String = gerar_chave_do_quadro(titulo)
        .chars()
        .filter(|c| c.is_ascii_alphabetic())
        .map(|c| c.to_ascii_uppercase())
        .take(TAMANHO_MAXIMO_CHAVE_QUADRO)
        .collect();
    if letras.is_empty() {
        CHAVE_QUADRO_PADRAO.to_string()
    } else {
        letras
    }
}

/// Nome amigável do quadro para exibição em mensagens: nome do arquivo sem pastas nem `.md` (`boardLabel`).
pub fn rotulo_do_quadro(caminho: &str) -> String {
    let base = caminho.rsplit(['/', '\\']).next().unwrap_or(caminho);
    base.strip_suffix(".md").unwrap_or(base).to_string()
}

/// Mensagem traduzida (PT-BR) correspondente ao motivo de formato inválido (`boardKeyFormatMessage`).
pub fn mensagem_formato_da_chave(motivo: MotivoFormatoChave) -> String {
    match motivo {
        MotivoFormatoChave::Vazia => "Informe uma chave.".to_string(),
        MotivoFormatoChave::MuitoLonga => {
            format!("A chave pode ter no máximo {TAMANHO_MAXIMO_CHAVE_QUADRO} letras.")
        }
        MotivoFormatoChave::CaracteresInvalidos => {
            "Use apenas letras de A a Z, sem números, espaços ou símbolos.".to_string()
        }
    }
}
