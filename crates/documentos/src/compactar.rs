//! Arquivo `.7z` com senha (AES-256 com a chave derivada por SHA-256). O cabeçalho também é
//! cifrado, então nem o nome do arquivo aparece sem a senha.

use std::io::Cursor;
use std::path::Path;

use sevenz_rust2::encoder_options::{AesEncoderOptions, Lzma2Options};
use sevenz_rust2::{ArchiveEntry, ArchiveWriter, Password};

use crate::erros::ErroDocumento;

fn falha(e: impl std::fmt::Display) -> ErroDocumento {
    ErroDocumento::Gravacao(format!("compactação: {e}"))
}

/// Cria `destino` (.7z) com um único arquivo `nome`, cifrado com `senha`. Grava num temporário na
/// mesma pasta e renomeia, então um erro nunca deixa um arquivo pela metade.
pub fn compactar_com_senha(
    nome: &str,
    conteudo: &[u8],
    destino: &Path,
    senha: &str,
) -> Result<(), ErroDocumento> {
    crate::senha::validar_senha(senha)?;
    let temporario = destino.with_extension("7z.parcial");
    let resultado = (|| -> Result<(), ErroDocumento> {
        let mut escritor = ArchiveWriter::create(&temporario).map_err(falha)?;
        escritor.set_content_methods(vec![
            AesEncoderOptions::new(Password::from(senha)).into(),
            Lzma2Options::from_level(6).into(),
        ]);
        escritor
            .push_archive_entry(ArchiveEntry::new_file(nome), Some(Cursor::new(conteudo)))
            .map_err(falha)?;
        escritor.finish().map_err(falha)?;
        std::fs::rename(&temporario, destino).map_err(falha)?;
        Ok(())
    })();
    if resultado.is_err() {
        let _ = std::fs::remove_file(&temporario);
    }
    resultado
}

#[cfg(test)]
mod testes {
    use super::*;

    #[test]
    fn so_abre_com_a_senha_certa() {
        let pasta = tempfile::tempdir().expect("pasta");
        let destino = pasta.path().join("saida.7z");
        let senha = "senha-bem-comprida-123";
        compactar_com_senha("nota.md", b"# Titulo\nValor secreto 123", &destino, senha)
            .expect("compactado");
        assert!(destino.exists());
        let bruto = std::fs::read(&destino).expect("lê");
        assert!(!String::from_utf8_lossy(&bruto).contains("Valor secreto"));

        let certa = pasta.path().join("certa");
        sevenz_rust2::decompress_file_with_password(&destino, &certa, Password::from(senha))
            .expect("abre");
        assert_eq!(
            std::fs::read_to_string(certa.join("nota.md")).expect("lê"),
            "# Titulo\nValor secreto 123"
        );

        let errada = pasta.path().join("errada");
        let r = sevenz_rust2::decompress_file_with_password(
            &destino,
            &errada,
            Password::from("outra-senha-errada"),
        );
        assert!(r.is_err() || !errada.join("nota.md").exists());
    }

    #[test]
    fn recusa_senha_curta() {
        let pasta = tempfile::tempdir().expect("pasta");
        let r = compactar_com_senha("a.md", b"x", &pasta.path().join("a.7z"), "curta");
        assert!(matches!(r, Err(ErroDocumento::SenhaCurta { .. })));
        assert!(!pasta.path().join("a.7z").exists());
    }
}
