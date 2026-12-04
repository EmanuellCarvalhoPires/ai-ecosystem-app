//! Pacote, processo filho, máscara de segredo e entrevista do módulo opcional.

use std::collections::BTreeMap;
use std::fs::{self, File};
use std::io::Write;
use std::path::{Path, PathBuf};

use ai_ecosystem_core::configuracao_modulos;
use ai_ecosystem_core::modulos_opcionais::{self, Despacho};
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use zip::write::SimpleFileOptions;
use zip::ZipWriter;

fn eco() -> PathBuf {
    if let Ok(caminho) = std::env::var("CARGO_BIN_EXE_modulo_eco") {
        return PathBuf::from(caminho);
    }
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("..")
        .join("..")
        .join("target")
        .join("debug")
        .join("modulo-eco.exe")
}

fn zip_com(caminho: &Path, arquivos: &[(&str, &[u8])]) {
    let arquivo = File::create(caminho).unwrap();
    let mut zip = ZipWriter::new(arquivo);
    for (nome, bytes) in arquivos {
        zip.start_file(*nome, SimpleFileOptions::default()).unwrap();
        zip.write_all(bytes).unwrap();
    }
    zip.finish().unwrap();
}

fn sha256(caminho: &Path) -> String {
    let bytes = fs::read(caminho).unwrap();
    hex::encode(Sha256::digest(bytes))
}

fn manifesto(capacidades: &[&str], tem_tools_ia: bool) -> Vec<u8> {
    let entrevista = if tem_tools_ia {
        json!({
            "skill_id": "configurar-modulo-eco",
            "arquivo_skill": "skill/SKILL.md",
            "arquivo_questionario": "skill/questionario.md",
            "palavras_destrave": ["configurar o módulo eco"]
        })
    } else {
        Value::Null
    };
    serde_json::to_vec_pretty(&json!({
        "id": "eco",
        "nome": "Eco",
        "versao": "0.1.0",
        "descricao": "Módulo de teste",
        "protocolo": 1,
        "executavel": "eco.exe",
        "inicio": "demanda",
        "tem_tools_ia": tem_tools_ia,
        "capacidades": capacidades,
        "entrevista": entrevista,
        "tools": [
            { "id": "eco", "resumo": "Devolve o que recebeu", "expor": true },
            { "id": "ler", "resumo": "Lê uma nota", "expor": true },
            { "id": "segredo", "resumo": "Pede um placeholder", "expor": false }
        ]
    }))
    .unwrap()
}

fn texto(despacho: Despacho) -> String {
    match despacho {
        Despacho::NaoEhModulo => panic!("a tool deveria ser do módulo"),
        Despacho::Resposta(valor) => valor.to_string(),
    }
}

#[test]
fn pacote_com_sha_errado_ou_caminho_escapando_nao_instala() {
    let raiz = tempfile::tempdir().unwrap();
    let dados = raiz.path().join("dados");
    let zip_caminho = raiz.path().join("eco.zip");
    fs::create_dir_all(&dados).unwrap();
    let exe = fs::read(eco()).unwrap();
    zip_com(
        &zip_caminho,
        &[
            (
                "modulo.json",
                manifesto(&["cofre.leitura"], false).as_slice(),
            ),
            ("eco.exe", exe.as_slice()),
            ("../fora.txt", b"nao"),
        ],
    );
    let erro = modulos_opcionais::instalar_zip(&dados, None, &zip_caminho, None, None).unwrap_err();
    assert!(erro.to_string().contains("fora da pasta"));
    assert!(!raiz.path().join("fora.txt").exists());

    zip_com(
        &zip_caminho,
        &[
            (
                "modulo.json",
                manifesto(&["cofre.leitura"], false).as_slice(),
            ),
            ("eco.exe", exe.as_slice()),
        ],
    );
    let erro = modulos_opcionais::instalar_zip(
        &dados,
        None,
        &zip_caminho,
        Some("0000000000000000000000000000000000000000000000000000000000000000"),
        None,
    )
    .unwrap_err();
    assert!(erro.to_string().contains("SHA-256"));
    assert!(modulos_opcionais::listar(&dados, None).unwrap().is_empty());
}

#[test]
fn modulo_nao_ve_segredo_nem_o_arquivo_de_segredos_e_a_entrevista_bloqueia() {
    let raiz = tempfile::tempdir().unwrap();
    let dados = raiz.path().join("dados");
    let cofre = raiz.path().join("cofre");
    fs::create_dir_all(&dados).unwrap();
    fs::create_dir_all(&cofre).unwrap();
    fs::write(cofre.join("nota.md"), "olá").unwrap();
    fs::write(cofre.join("segredos.enc"), b"segredo-cru-no-disco").unwrap();
    let zip_caminho = raiz.path().join("eco.zip");
    let exe = fs::read(eco()).unwrap();
    let skill = b"---\nname: configurar-modulo-eco\n---\nEntrevista.\n";
    let pergunta = b"Pergunte a pasta.\n";
    zip_com(
        &zip_caminho,
        &[
            (
                "modulo.json",
                manifesto(&["cofre.leitura", "mcp.chamar_tool"], true).as_slice(),
            ),
            ("eco.exe", exe.as_slice()),
            ("skill/SKILL.md", skill),
            ("skill/questionario.md", pergunta),
        ],
    );
    let hash = sha256(&zip_caminho);
    let tamanho = fs::metadata(&zip_caminho).unwrap().len();
    let instalado = modulos_opcionais::instalar_zip(
        &dados,
        Some(&cofre),
        &zip_caminho,
        Some(&hash),
        Some(tamanho),
    )
    .unwrap();
    assert!(instalado.entrevista_pendente);
    assert!(cofre
        .join(".claude/skills/configurar-modulo-eco/SKILL.md")
        .is_file());

    let bloqueio = texto(
        modulos_opcionais::executar_tool(&dados, &cofre, "eco", json!({}), &BTreeMap::new())
            .unwrap(),
    );
    assert!(bloqueio.contains("modulo_nao_configurado"));

    configuracao_modulos::concluir(&cofre, "eco").unwrap();
    assert!(configuracao_modulos::pendencias(&dados, &cofre).is_empty());

    let lido = texto(
        modulos_opcionais::executar_tool(
            &dados,
            &cofre,
            "ler",
            json!({ "caminho": "nota.md" }),
            &BTreeMap::new(),
        )
        .unwrap(),
    );
    assert!(lido.contains("olá"));

    let negado = texto(
        modulos_opcionais::executar_tool(
            &dados,
            &cofre,
            "ler",
            json!({ "caminho": "segredos.enc" }),
            &BTreeMap::new(),
        )
        .unwrap(),
    );
    assert!(negado.contains("segredos.enc"));
    assert!(!negado.contains("segredo-cru-no-disco"));

    let mut segredos = BTreeMap::new();
    segredos.insert("TOKEN".to_string(), "valor-super-secreto".to_string());
    let mascarado = texto(
        modulos_opcionais::executar_tool(
            &dados,
            &cofre,
            "segredo",
            json!({ "url": "https://exemplo", "Authorization": "{{secret:TOKEN}}" }),
            &segredos,
        )
        .unwrap(),
    );
    assert!(mascarado.contains("***"), "{mascarado}");
    assert!(!mascarado.contains("false"), "{mascarado}");
    assert!(!mascarado.contains("valor-super-secreto"), "{mascarado}");

    modulos_opcionais::desinstalar(&dados, Some(&cofre), "eco").unwrap();
    assert!(modulos_opcionais::listar(&dados, Some(&cofre))
        .unwrap()
        .is_empty());
    assert!(!cofre.join(".claude/skills/configurar-modulo-eco").exists());
}

#[test]
fn sem_a_capacidade_o_core_recusa_o_pedido() {
    let raiz = tempfile::tempdir().unwrap();
    let dados = raiz.path().join("dados");
    let cofre = raiz.path().join("cofre");
    fs::create_dir_all(&dados).unwrap();
    fs::create_dir_all(&cofre).unwrap();
    fs::write(cofre.join("nota.md"), "olá").unwrap();
    let zip_caminho = raiz.path().join("eco.zip");
    let exe = fs::read(eco()).unwrap();
    zip_com(
        &zip_caminho,
        &[
            ("modulo.json", manifesto(&[], false).as_slice()),
            ("eco.exe", exe.as_slice()),
        ],
    );
    modulos_opcionais::instalar_zip(&dados, Some(&cofre), &zip_caminho, None, None).unwrap();
    let negado = texto(
        modulos_opcionais::executar_tool(
            &dados,
            &cofre,
            "ler",
            json!({ "caminho": "nota.md" }),
            &BTreeMap::new(),
        )
        .unwrap(),
    );
    assert!(negado.contains("não declarou"));
    assert!(!negado.contains("olá"));
}
