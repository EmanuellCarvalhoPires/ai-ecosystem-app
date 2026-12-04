//! Hash e verificação da senha de abertura (Argon2id).

use argon2::password_hash::rand_core::OsRng;
use argon2::password_hash::{PasswordHash, PasswordHasher, PasswordVerifier, SaltString};
use argon2::Argon2;

use crate::erros::{ErroNucleo, Resultado};

/// Quantidade mínima de caracteres da senha.
pub const TAMANHO_MINIMO: usize = 8;

/// Gera o hash Argon2id (formato PHC) da senha, com sal aleatório.
/// Devolve SenhaCurta se a senha tiver menos de TAMANHO_MINIMO caracteres.
pub fn gerar_hash(senha: &str) -> Resultado<String> {
    if senha.chars().count() < TAMANHO_MINIMO {
        return Err(ErroNucleo::SenhaCurta);
    }
    let sal = SaltString::generate(&mut OsRng);
    Argon2::default()
        .hash_password(senha.as_bytes(), &sal)
        .map(|hash| hash.to_string())
        .map_err(|erro| ErroNucleo::Hash(erro.to_string()))
}

/// Confere a senha contra um hash gerado por gerar_hash. Hash ilegível ou senha errada devolvem false.
pub fn verificar(senha: &str, hash: &str) -> bool {
    let hash_lido = match PasswordHash::new(hash) {
        Ok(hash_lido) => hash_lido,
        Err(_) => return false,
    };
    Argon2::default()
        .verify_password(senha.as_bytes(), &hash_lido)
        .is_ok()
}

#[cfg(test)]
mod testes {
    use super::*;

    #[test]
    fn senha_curta_e_recusada() {
        assert!(matches!(gerar_hash("1234567"), Err(ErroNucleo::SenhaCurta)));
    }

    #[test]
    fn hash_tem_formato_argon2id_e_nao_revela_a_senha() {
        let hash = gerar_hash("senha-de-teste-1").unwrap();

        assert!(hash.starts_with("$argon2id$"));
        assert!(!hash.contains("senha-de-teste-1"));
    }

    #[test]
    fn verificar_aceita_senha_certa_e_recusa_errada() {
        let hash = gerar_hash("senha-de-teste-1").unwrap();

        assert!(verificar("senha-de-teste-1", &hash));
        assert!(!verificar("outra-senha-9", &hash));
    }

    #[test]
    fn verificar_hash_ilegivel_devolve_false() {
        assert!(!verificar("senha-de-teste-1", "isso não é hash"));
    }

    #[test]
    fn hashes_da_mesma_senha_sao_diferentes() {
        let primeiro = gerar_hash("senha-de-teste-1").unwrap();
        let segundo = gerar_hash("senha-de-teste-1").unwrap();

        assert_ne!(primeiro, segundo);
    }

    #[test]
    fn senha_com_oito_caracteres_acentuados_e_aceita() {
        let senha = "áéíóúçãõ";
        assert_eq!(senha.chars().count(), 8);

        let hash = gerar_hash(senha).unwrap();

        assert!(verificar(senha, &hash));
    }
}
