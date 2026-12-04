//! Cripto pública do núcleo: chave de 32 bytes, derivação por senha e cifra autenticada.
//!
//! A cifra é ChaCha20-Poly1305 com nonce aleatório de 12 bytes. A chave se apaga da memória ao
//! sair de escopo (zeroize).

use argon2::password_hash::rand_core::{OsRng, RngCore};
use argon2::Argon2;
use chacha20poly1305::aead::{Aead, KeyInit, Payload};
use chacha20poly1305::{ChaCha20Poly1305, Key, Nonce};
use zeroize::{Zeroize, ZeroizeOnDrop, Zeroizing};

use crate::erros::{ErroNucleo, Resultado};

/// Chave de 32 bytes (por exemplo, derivada da senha de abertura).
#[derive(Clone, Zeroize, ZeroizeOnDrop)]
pub struct Chave([u8; 32]);

impl std::fmt::Debug for Chave {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("Chave(...)")
    }
}

impl Chave {
    /// Cria a chave a partir de 32 bytes.
    pub fn de_bytes(bytes: [u8; 32]) -> Chave {
        Chave(bytes)
    }

    /// Gera uma chave aleatória.
    pub fn aleatoria() -> Chave {
        let mut bytes = [0u8; 32];
        OsRng.fill_bytes(&mut bytes);
        Chave(bytes)
    }

    /// Os 32 bytes da chave.
    pub fn bytes(&self) -> &[u8; 32] {
        &self.0
    }
}

/// Deriva a chave de cifra da senha e do sal (Argon2id com parâmetros padrão).
pub fn derivar_chave(senha: &str, sal: &[u8]) -> Resultado<Chave> {
    let mut saida = [0u8; 32];
    Argon2::default()
        .hash_password_into(senha.as_bytes(), sal, &mut saida)
        .map_err(|e| ErroNucleo::Hash(e.to_string()))?;
    let chave = Chave(saida);
    saida.zeroize();
    Ok(chave)
}

/// Bytes aleatórios do sistema operacional.
pub fn bytes_aleatorios(n: usize) -> Vec<u8> {
    let mut bytes = vec![0u8; n];
    OsRng.fill_bytes(&mut bytes);
    bytes
}

/// Cifra `texto` com nonce aleatório e dados associados `aad`. Devolve (nonce, cifrado).
pub fn cifrar_bytes(chave: &Chave, texto: &[u8], aad: &[u8]) -> Resultado<(Vec<u8>, Vec<u8>)> {
    let cifra = ChaCha20Poly1305::new(Key::from_slice(&chave.0));
    let nonce = bytes_aleatorios(12);
    let cifrado = cifra
        .encrypt(Nonce::from_slice(&nonce), Payload { msg: texto, aad })
        .map_err(|_| ErroNucleo::Cifra("falha ao cifrar".to_string()))?;
    Ok((nonce, cifrado))
}

/// Decifra e confere a tag. Nonce de tamanho errado ou tag inválida dão erro.
pub fn decifrar_bytes(
    chave: &Chave,
    nonce: &[u8],
    cifrado: &[u8],
    aad: &[u8],
) -> Resultado<Zeroizing<Vec<u8>>> {
    let erro = || ErroNucleo::Cifra("não consegui decifrar".to_string());
    if nonce.len() != 12 {
        return Err(erro());
    }
    let cifra = ChaCha20Poly1305::new(Key::from_slice(&chave.0));
    let aberto = cifra
        .decrypt(Nonce::from_slice(nonce), Payload { msg: cifrado, aad })
        .map_err(|_| erro())?;
    Ok(Zeroizing::new(aberto))
}

#[cfg(test)]
mod testes {
    use super::*;

    #[test]
    fn ida_e_volta_sem_aad() {
        let chave = Chave::aleatoria();
        let (nonce, cifrado) = cifrar_bytes(&chave, b"texto", b"").unwrap();
        let aberto = decifrar_bytes(&chave, &nonce, &cifrado, b"").unwrap();
        assert_eq!(aberto.as_slice(), b"texto");
    }

    #[test]
    fn ida_e_volta_com_aad() {
        let chave = Chave::aleatoria();
        let (nonce, cifrado) = cifrar_bytes(&chave, b"texto", b"a").unwrap();
        let aberto = decifrar_bytes(&chave, &nonce, &cifrado, b"a").unwrap();
        assert_eq!(aberto.as_slice(), b"texto");
    }

    #[test]
    fn aad_diferente_falha() {
        let chave = Chave::aleatoria();
        let (nonce, cifrado) = cifrar_bytes(&chave, b"texto", b"a").unwrap();
        let resultado = decifrar_bytes(&chave, &nonce, &cifrado, b"b");
        assert!(matches!(resultado, Err(ErroNucleo::Cifra(_))));
    }

    #[test]
    fn nonce_de_11_bytes_falha() {
        let chave = Chave::aleatoria();
        let (nonce, cifrado) = cifrar_bytes(&chave, b"texto", b"").unwrap();
        let resultado = decifrar_bytes(&chave, &nonce[..11], &cifrado, b"");
        assert!(matches!(resultado, Err(ErroNucleo::Cifra(_))));
    }

    #[test]
    fn de_bytes_e_bytes_conferem() {
        let chave = Chave::de_bytes([7u8; 32]);
        assert_eq!(chave.bytes(), &[7u8; 32]);
        assert_eq!(format!("{chave:?}"), "Chave(...)");
    }
}
