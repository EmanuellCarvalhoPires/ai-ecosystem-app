//! Conferência manual do rascunho de e-mail (AIE-92) em cada Outlook desta máquina.
//!
//! `cargo run -p ai-ecosystem-documentos --example rascunho_outlook -- <pasta temporária> com|eml|auto`
//!
//! Abre um rascunho com destinatários fictícios (`.invalid`) e um anexo de teste. Nunca envia:
//! feche a janela do Outlook SEM salvar. O anexo é um arquivo de texto criado na pasta indicada.

use std::path::PathBuf;

use ai_ecosystem_documentos::email::{
    abrir_rascunho, abrir_rascunho_por, MetodoAbertura, RascunhoEmail,
};
use zeroize::Zeroizing;

fn main() {
    let mut args = std::env::args().skip(1);
    let pasta = PathBuf::from(args.next().expect("informe a pasta temporária"));
    let metodo = args.next().unwrap_or_else(|| "auto".to_string());
    std::fs::create_dir_all(&pasta).expect("criar a pasta");
    let anexo = pasta.join("anexo-de-teste.7z");
    std::fs::write(&anexo, b"conteudo de teste, nao e um .7z de verdade").expect("anexo");

    let rascunho = RascunhoEmail {
        para: vec!["teste@exemplo.invalid".to_string()],
        cc: vec!["copia@exemplo.invalid".to_string()],
        cco: vec!["oculta@exemplo.invalid".to_string()],
        assunto: "Teste AIE-92 - proposta açaí".to_string(),
        corpo_html: Zeroizing::new(
            "<h2>Olá, Fulano de Teste!</h2><p>Este é um <b>rascunho</b> com acentuação: ção, é, ü.</p><ul><li>item 1</li><li>item 2</li></ul>"
                .to_string(),
        ),
        anexos: vec![anexo],
    };
    let resultado = match metodo.as_str() {
        "com" => abrir_rascunho_por(&rascunho, &pasta.join("tmp"), MetodoAbertura::Com),
        "eml" => abrir_rascunho_por(&rascunho, &pasta.join("tmp"), MetodoAbertura::Eml),
        _ => abrir_rascunho(&rascunho, &pasta.join("tmp")),
    };
    match resultado {
        Ok(m) => println!("rascunho aberto pelo método: {}", m.nome()),
        Err(e) => println!("falhou: {e}"),
    }
    // O .eml é apagado por uma thread depois de alguns minutos; no exemplo, o processo termina antes.
}
