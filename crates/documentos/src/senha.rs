//! Senhas do arquivo protegido: geração aleatória e conferência do tamanho mínimo. O app nunca
//! guarda a senha: ela existe só na memória durante a exportação.

use crate::erros::ErroDocumento;

/// Tamanho mínimo da senha digitada pelo usuário.
pub const SENHA_MINIMA: usize = 12;

/// Tamanho da senha aleatória.
pub const SENHA_ALEATORIA: usize = 16;

/// 64 símbolos, sem as letras que se confundem (I, O, l) nem o zero e o um: o tamanho da lista é
/// potência de 2, então `byte & 63` não enviesa o sorteio.
const ALFABETO: &[u8; 64] = b"ABCDEFGHJKLMNPQRSTUVWXYZabcdefghijkmnopqrstuvwxyz23456789#-_@!%+";

/// Sorteia uma senha forte com o gerador seguro do sistema.
pub fn gerar_senha_aleatoria() -> Result<String, ErroDocumento> {
    let mut bytes = [0u8; SENHA_ALEATORIA];
    getrandom::fill(&mut bytes)
        .map_err(|e| ErroDocumento::Gravacao(format!("sorteio da senha: {e}")))?;
    Ok(bytes
        .iter()
        .map(|b| char::from(ALFABETO[usize::from(b & 63)]))
        .collect())
}

/// Confere a senha digitada.
pub fn validar_senha(senha: &str) -> Result<(), ErroDocumento> {
    if senha.chars().count() < SENHA_MINIMA {
        return Err(ErroDocumento::SenhaCurta {
            minimo: SENHA_MINIMA,
        });
    }
    Ok(())
}

#[cfg(test)]
mod testes {
    use super::*;

    #[test]
    fn senha_aleatoria_tem_tamanho_e_alfabeto() {
        let a = gerar_senha_aleatoria().expect("senha");
        let b = gerar_senha_aleatoria().expect("senha");
        assert_eq!(a.chars().count(), SENHA_ALEATORIA);
        assert_ne!(a, b);
        assert!(a.bytes().all(|c| ALFABETO.contains(&c)));
    }

    #[test]
    fn senha_curta_e_recusada() {
        assert!(validar_senha("curta").is_err());
        assert!(validar_senha("uma-senha-longa-ok").is_ok());
    }
}
