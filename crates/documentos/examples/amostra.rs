//! Gera um arquivo de cada formato a partir de um Markdown de exemplo, para conferir à mão.
//! Uso: cargo run -p ai-ecosystem-documentos --example amostra -- <pasta de saída>

use ai_ecosystem_documentos::{gerar, FormatoSaida};

const MD: &str = "# Proposta de suporte Jira\n\nCliente: **Empresa de exemplo Ltda.**, CNPJ `12.345.678/0001-90`. Ação, coração, é, ü, ç, ñ.\n\n## Escopo\n\nTexto longo para conferir a quebra de linha: Lorem ipsum dolor sit amet, consectetur adipiscing elit, sed do eiusmod tempor incididunt ut labore et dolore magna aliqua. *Itálico*, ~~riscado~~ e [um link](https://exemplo.com).\n\n- Primeiro item\n- Segundo item com texto suficiente para passar de uma linha e conferir o recuo da segunda linha do item\n  - Item interno\n\n1. Passo um\n2. Passo dois\n\n> Uma citação importante\n> em duas linhas.\n\n| Campo | Valor |\n|---|---|\n| razao_social | Empresa de exemplo Ltda. |\n| email | contato@exemplo.com |\n\n```\nlinha de código 1\n  linha de código 2\n```\n\n---\n\nFim.\n";

fn main() {
    let pasta = std::env::args().nth(1).expect("informe a pasta de saída");
    std::fs::create_dir_all(&pasta).expect("pasta");
    for (formato, nome) in [
        (FormatoSaida::Pdf, "amostra.pdf"),
        (FormatoSaida::Docx, "amostra.docx"),
        (FormatoSaida::Html, "amostra.html"),
        (FormatoSaida::Txt, "amostra.txt"),
        (FormatoSaida::Md, "amostra.md"),
    ] {
        let bytes = gerar(formato, MD, None).expect("gera");
        std::fs::write(std::path::Path::new(&pasta).join(nome), bytes).expect("grava");
    }
}
