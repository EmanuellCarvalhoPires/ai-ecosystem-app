//! Testes do módulo de escrita segura com detecção de conflito e releitura.

use std::fs;
use std::time::Duration;

use ai_ecosystem_core::escrita::{
    atualizar_com_releitura, gravar_se_inalterado, ler_versionado, ResultadoGravacao,
    SaidaAtualizacao, Versao, TENTATIVAS_PADRAO,
};

#[test]
fn escrita_grava_arquivo_novo() {
    let pasta = tempfile::tempdir().unwrap();
    let caminho = pasta.path().join("nota.md");

    let saida = atualizar_com_releitura(&caminho, TENTATIVAS_PADRAO, |atual| {
        assert_eq!(atual, None);
        Ok(Some("conteúdo inicial\n".to_string()))
    })
    .unwrap();

    assert_eq!(
        saida,
        SaidaAtualizacao {
            gravou: true,
            tentativas: 1,
            texto_final: Some("conteúdo inicial\n".to_string()),
        }
    );
    assert_eq!(fs::read_to_string(&caminho).unwrap(), "conteúdo inicial\n");
}

#[test]
fn escrita_cria_pastas() {
    let pasta = tempfile::tempdir().unwrap();
    let caminho = pasta.path().join("nivel1").join("nivel2").join("nota.md");

    let resultado = gravar_se_inalterado(&caminho, None, "texto").unwrap();
    assert_eq!(
        resultado,
        ResultadoGravacao::Gravado(Versao::de_texto("texto"))
    );
    assert_eq!(fs::read_to_string(&caminho).unwrap(), "texto");
}

#[test]
fn escrita_sem_mudanca_nao_toca_o_arquivo() {
    let pasta = tempfile::tempdir().unwrap();
    let caminho = pasta.path().join("estavel.md");
    fs::write(&caminho, "inalterado\n").unwrap();
    let mtime_antes = fs::metadata(&caminho).unwrap().modified().unwrap();

    // Garante diferença de relógio caso o arquivo fosse regravado.
    std::thread::sleep(Duration::from_millis(50));

    let saida = atualizar_com_releitura(&caminho, TENTATIVAS_PADRAO, |atual| {
        Ok(atual.map(str::to_string))
    })
    .unwrap();

    assert_eq!(
        saida,
        SaidaAtualizacao {
            gravou: false,
            tentativas: 1,
            texto_final: Some("inalterado\n".to_string()),
        }
    );
    let mtime_depois = fs::metadata(&caminho).unwrap().modified().unwrap();
    assert_eq!(mtime_antes, mtime_depois);
}

#[test]
fn escrita_gravar_se_inalterado_detecta_conflito() {
    let pasta = tempfile::tempdir().unwrap();
    let caminho = pasta.path().join("conflito.md");

    fs::write(&caminho, "v1").unwrap();
    // Esperava arquivo inexistente, mas já existe.
    assert_eq!(
        gravar_se_inalterado(&caminho, None, "novo").unwrap(),
        ResultadoGravacao::Conflito
    );
    assert_eq!(fs::read_to_string(&caminho).unwrap(), "v1");

    let lido = ler_versionado(&caminho).unwrap().unwrap();
    fs::write(&caminho, "v2 externa").unwrap();

    assert_eq!(
        gravar_se_inalterado(&caminho, Some(&lido.versao), "v2 minha").unwrap(),
        ResultadoGravacao::Conflito
    );
    assert_eq!(fs::read_to_string(&caminho).unwrap(), "v2 externa");
}

#[test]
fn escrita_conflito_rele_e_reaplica() {
    let pasta = tempfile::tempdir().unwrap();
    let caminho = pasta.path().join("quadro.md");
    fs::write(&caminho, "linha 1\n").unwrap();

    let mut chamadas = 0u32;
    let saida = atualizar_com_releitura(&caminho, TENTATIVAS_PADRAO, |atual| {
        chamadas += 1;
        let base = atual.unwrap();
        if chamadas == 1 {
            // Outro programa grava no disco entre a leitura e a tentativa de gravação.
            fs::write(&caminho, format!("{base}linha externa\n")).unwrap();
        }
        Ok(Some(format!("{base}linha minha\n")))
    })
    .unwrap();

    assert!(saida.gravou);
    assert_eq!(saida.tentativas, 2);
    let esperado = "linha 1\nlinha externa\nlinha minha\n";
    assert_eq!(saida.texto_final.as_deref(), Some(esperado));
    assert_eq!(fs::read_to_string(&caminho).unwrap(), esperado);
}

#[test]
fn escrita_esgota_tentativas() {
    let pasta = tempfile::tempdir().unwrap();
    let caminho = pasta.path().join("disputado.md");
    fs::write(&caminho, "inicio\n").unwrap();

    let mut rodada = 0u32;
    let erro = atualizar_com_releitura(&caminho, 3, |atual| {
        rodada += 1;
        let base = atual.unwrap();
        fs::write(&caminho, format!("{base}externo {rodada}\n")).unwrap();
        Ok(Some(format!("{base}interno {rodada}\n")))
    })
    .unwrap_err();

    let mensagem = erro.to_string();
    assert!(
        mensagem.contains("3 tentativas"),
        "Mensagem não cita tentativas: {mensagem}"
    );
    assert!(
        mensagem.contains(&caminho.display().to_string()),
        "Mensagem não cita caminho: {mensagem}"
    );
}

#[test]
fn escrita_nao_remove_bom() {
    let pasta = tempfile::tempdir().unwrap();
    let caminho = pasta.path().join("com-bom.md");
    let conteudo = "\u{FEFF}---\r\ntitulo: Nota\r\n---\r\nCorpo\r\n";
    fs::write(&caminho, conteudo.as_bytes()).unwrap();

    let lido = ler_versionado(&caminho).unwrap().unwrap();
    assert!(lido.texto.starts_with('\u{FEFF}'));
    assert_eq!(lido.texto, conteudo);
    assert_eq!(lido.versao, Versao::de_texto(conteudo));
}

#[test]
fn escrita_criacao_exclusiva_concorrente_tem_um_unico_vencedor() {
    use std::sync::{Arc, Barrier};
    use std::thread;

    let pasta = tempfile::tempdir().unwrap();
    let threads = 8usize;

    for rodada in 0..20 {
        let caminho = Arc::new(pasta.path().join(format!("disputa-{rodada}.md")));
        let barreira = Arc::new(Barrier::new(threads));

        let mut handles = Vec::new();
        for tid in 0..threads {
            let caminho = Arc::clone(&caminho);
            let barreira = Arc::clone(&barreira);
            handles.push(thread::spawn(move || {
                let conteudo = format!("vencedor-{tid}");
                barreira.wait();
                let res = gravar_se_inalterado(&caminho, None, &conteudo).unwrap();
                (conteudo, res)
            }));
        }

        let mut vencedores = Vec::new();
        let mut conflitos = 0usize;
        for handle in handles {
            let (conteudo, res) = handle.join().unwrap();
            match res {
                ResultadoGravacao::Gravado(versao) => {
                    assert_eq!(versao, Versao::de_texto(&conteudo));
                    vencedores.push(conteudo);
                }
                ResultadoGravacao::Conflito => conflitos += 1,
            }
        }

        assert_eq!(
            vencedores.len(),
            1,
            "rodada {rodada}: devia haver 1 vencedor"
        );
        assert_eq!(
            conflitos,
            threads - 1,
            "rodada {rodada}: devia haver N-1 conflitos"
        );
        assert_eq!(fs::read_to_string(&*caminho).unwrap(), vencedores[0]);
    }

    let restantes: Vec<_> = fs::read_dir(pasta.path())
        .unwrap()
        .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
        .collect();
    assert_eq!(restantes.len(), 20);
    assert!(restantes.iter().all(|nome| !nome.contains(".tmp")));
}

#[test]
fn escrita_atualizar_com_releitura_concorrente_preserva_todas_as_linhas() {
    use std::sync::{Arc, Barrier};
    use std::thread;

    let pasta = tempfile::tempdir().unwrap();
    let caminho = Arc::new(pasta.path().join("colaborativo.md"));
    fs::write(&*caminho, "cabecalho\n").unwrap();

    let threads = 4usize;
    let barreira = Arc::new(Barrier::new(threads));
    let mut handles = Vec::new();

    for tid in 0..threads {
        let caminho = Arc::clone(&caminho);
        let barreira = Arc::clone(&barreira);
        handles.push(thread::spawn(move || {
            let marcador = format!("linha-{tid}\n");
            barreira.wait();
            atualizar_com_releitura(&caminho, TENTATIVAS_PADRAO, |atual| {
                let base = atual.unwrap_or("");
                if base.contains(&marcador) {
                    return Ok(None);
                }
                Ok(Some(format!("{base}{marcador}")))
            })
            .unwrap();
        }));
    }

    for handle in handles {
        handle.join().unwrap();
    }

    let final_texto = fs::read_to_string(&*caminho).unwrap();
    assert!(final_texto.starts_with("cabecalho\n"));
    for tid in 0..threads {
        let marcador = format!("linha-{tid}\n");
        assert!(
            final_texto.contains(&marcador),
            "faltou {marcador} em: {final_texto}"
        );
    }
}

#[test]
fn escrita_diretorio_existente_continua_dando_erro_em_esperado_none() {
    let pasta = tempfile::tempdir().unwrap();
    let dir_existente = pasta.path().join("ja_e_pasta");
    fs::create_dir(&dir_existente).unwrap();

    let erro_none = gravar_se_inalterado(&dir_existente, None, "texto").unwrap_err();
    assert!(matches!(
        erro_none,
        ai_ecosystem_core::erros::ErroNucleo::Arquivo { .. }
    ));
}
