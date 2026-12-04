//! Testes de integração (BDDs) para substituição validada de documentos, conversão HTML→PDF,
//! DOCX/XLSX com runs partidos, gravação atômica `.7z` AES-256, fila de senhas em memória
//! no `ServicoSegredos` e tool MCP nativa `fill_document`.

use std::io::{Cursor, Read, Write};
use std::path::Path;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use ai_ecosystem_core::compartilhado::ServicosCompartilhados;
use ai_ecosystem_core::cripto::Chave;
use ai_ecosystem_core::nativos::{ContextoModulo, FabricaModulo, ModuloNativo};
use ai_ecosystem_vault::agrupamentos::{NovoAgrupamento, NovoCampoAgrupamento, Sensibilidade};
use ai_ecosystem_vault::modelo::{
    Aprovacao, NovoSegredo, NovoValor, TipoSegredo, TipoValor, ValorSecreto,
};
use ai_ecosystem_vault::servico::{AlcaSegredos, FabricaSegredos, ServicoSegredos};
use ai_ecosystem_vault::substituicao::{
    ErroSubstituicao, OrigemPreenchimento, PedidoPreenchimento,
};
use serde_json::{json, Value};
use sevenz_rust2::Password;
use tempfile::TempDir;
use zeroize::Zeroizing;
use zip::write::SimpleFileOptions;
use zip::{CompressionMethod, ZipArchive, ZipWriter};

fn configurar_modulo() -> (
    TempDir,
    TempDir,
    Arc<AlcaSegredos>,
    FabricaSegredos,
    Arc<dyn ModuloNativo>,
    Arc<ServicoSegredos>,
) {
    let cofre = TempDir::new().expect("temp cofre");
    let dados = TempDir::new().expect("temp dados");
    let alca = AlcaSegredos::nova();
    let fabrica = FabricaSegredos { alca: alca.clone() };
    let ctx = ContextoModulo {
        pasta_cofre: cofre.path().to_path_buf(),
        pasta_dados: dados.path().to_path_buf(),
        pastas_projeto: vec![],
        limite_resposta: 50_000,
        chave: Some(Chave::de_bytes([17u8; 32])),
        aprovacoes: None,
        espera_aprovacao: Duration::from_secs(5),
        servicos: ServicosCompartilhados::novo(),
    };

    let modulo = fabrica.abrir(&ctx).expect("abrir módulo");
    let servico = alca.servico().expect("serviço ativo");

    servico
        .criar_agrupamento(NovoAgrupamento {
            nome: "Cliente_A".to_string(),
            tipo_id: "empresa".to_string(),
            descricao: "Cliente A para testes".to_string(),
            campos: vec![
                NovoCampoAgrupamento {
                    chave: "razao_social".to_string(),
                    rotulo: "Razão social".to_string(),
                    tipo_valor: TipoValor::Texto,
                    sensibilidade: Sensibilidade::Visivel,
                    valor: ValorSecreto::novo("Acme Tecnologia & Serviços Ltda."),
                    descricao: "Razão social".to_string(),
                },
                NovoCampoAgrupamento {
                    chave: "cnpj".to_string(),
                    rotulo: "CNPJ".to_string(),
                    tipo_valor: TipoValor::Texto,
                    sensibilidade: Sensibilidade::DadoPessoal,
                    valor: ValorSecreto::novo("12.345.678/0001-99"),
                    descricao: "CNPJ".to_string(),
                },
                NovoCampoAgrupamento {
                    chave: "socios".to_string(),
                    rotulo: "Sócios".to_string(),
                    tipo_valor: TipoValor::Texto,
                    sensibilidade: Sensibilidade::DadoPessoal,
                    valor: ValorSecreto::novo("Ana Silva; Bruno Costa"),
                    descricao: "Sócios".to_string(),
                },
                NovoCampoAgrupamento {
                    chave: "observacao_vazia".to_string(),
                    rotulo: "Observação".to_string(),
                    tipo_valor: TipoValor::Texto,
                    sensibilidade: Sensibilidade::Visivel,
                    valor: ValorSecreto::novo(""),
                    descricao: "Vazia".to_string(),
                },
            ],
        })
        .expect("criar agrupamento");

    // Cria também segredo e value para comprovar que {{secret:...}} e {{value:...}} são recusados.
    servico
        .criar_segredo(NovoSegredo {
            nome: "TOKEN".to_string(),
            tipo: TipoSegredo::Token,
            usuario: None,
            valor: ValorSecreto::novo("tok_proibido_nao_usar_999"),
            descricao: "Token proibido em documentos".to_string(),
            hosts_permitidos: vec!["api.exemplo.invalid".to_string()],
            qualquer_host: false,
            acesso_total: false,
            http_localhost: false,
            posicao_url: false,
            posicao_corpo: false,
            aprovacao: Aprovacao::Never,
        })
        .expect("criar segredo");

    servico
        .criar_valor(NovoValor {
            nome: "CFG".to_string(),
            tipo: TipoValor::Texto,
            valor: ValorSecreto::novo("cfg_proibido_123"),
            descricao: "Value proibido em documentos".to_string(),
            hosts_permitidos: vec![],
        })
        .expect("criar value");

    (cofre, dados, alca, fabrica, modulo, servico)
}

fn extrair_7z_com_senha(caminho_7z: &Path, senha: &str, pasta_saida: &Path) {
    sevenz_rust2::decompress_file_with_password(caminho_7z, pasta_saida, Password::from(senha))
        .expect("descompactar .7z com senha da fila");
}

fn afirmar_resposta_sem_segredos(resp: &Value, senha: Option<&str>) {
    let texto = resp.to_string();
    for sensivel in [
        "Acme Tecnologia",
        "12.345.678/0001-99",
        "12345678000199",
        "Ana Silva",
        "Bruno Costa",
        "tok_proibido_nao_usar_999",
        "cfg_proibido_123",
    ] {
        assert!(
            !texto.contains(sensivel),
            "resposta MCP não pode conter valor ({sensivel}): {texto}"
        );
    }
    if let Some(s) = senha {
        assert!(
            !texto.contains(s),
            "resposta MCP não pode conter a senha do .7z"
        );
    }
}

fn criar_zip_com_entradas(entradas: &[(&str, &[u8])]) -> Vec<u8> {
    let mut writer = ZipWriter::new(Cursor::new(Vec::new()));
    let opts = SimpleFileOptions::default().compression_method(CompressionMethod::Deflated);
    for (nome, dados) in entradas {
        writer.start_file(*nome, opts).expect("start_file");
        writer.write_all(dados).expect("write_all");
    }
    writer.finish().expect("finish").into_inner()
}

fn ler_entrada_zip(zip_bytes: &[u8], nome: &str) -> String {
    let mut archive = ZipArchive::new(Cursor::new(zip_bytes)).expect("zip válido");
    let mut file = archive.by_name(nome).expect("entrada existe");
    let mut s = String::new();
    file.read_to_string(&mut s).expect("utf-8");
    s
}

#[tokio::test]
async fn bdd_a_html_para_pdf_gera_7z_valido_com_senha_em_memoria_sem_vazar_dados() {
    if ai_ecosystem_documentos::html_pdf::localizar_navegador().is_none() {
        panic!("Edge/Chromium não encontrado no ambiente para BDD (a)");
    }

    let (_cofre, _dados, _alca, _fabrica, modulo, servico) = configurar_modulo();
    let pasta_modelo = TempDir::new().expect("modelo");
    let pasta_destino = TempDir::new().expect("destino");

    let html_path = pasta_modelo.path().join("contrato.html");
    std::fs::write(
        &html_path,
        "<!DOCTYPE html><html><head><meta charset=\"utf-8\"></head><body><h1>{{Cliente_A.razao_social}}</h1><p>CNPJ: {{Cliente_A.cnpj}}</p></body></html>",
    )
    .expect("grava html");

    let resp = modulo
        .chamar(
            "fill_document",
            json!({
                "source": html_path.display().to_string(),
                "destination": pasta_destino.path().display().to_string(),
                "output_format": "pdf"
            }),
        )
        .await;

    assert_eq!(resp["isError"], json!(false), "resp={resp}");
    let sc = &resp["structuredContent"];
    assert_eq!(sc["ok"], json!(true));
    assert_eq!(sc["formato"], json!("pdf"));
    assert_eq!(sc["protegido"], json!(true));
    assert_eq!(sc["trocadas"], json!(2));
    assert_eq!(
        sc["chaves_usadas"],
        json!(["Cliente_A.razao_social", "Cliente_A.cnpj"])
    );

    let caminho_7z = Path::new(sc["caminho"].as_str().expect("caminho")).to_path_buf();
    assert!(caminho_7z.is_file());
    assert!(caminho_7z
        .extension()
        .is_some_and(|e| e.eq_ignore_ascii_case("7z")));

    // Apenas o .7z existe na pasta de destino: nenhum PDF, HTML ou .parcial em claro.
    let arquivos_destino: Vec<_> = std::fs::read_dir(pasta_destino.path())
        .expect("dir destino")
        .map(|e| e.expect("entry").path())
        .collect();
    assert_eq!(arquivos_destino, vec![caminho_7z.clone()]);

    // Arquivo .7z bruto não contém os valores em claro nem o nome interno (cabeçalho cifrado).
    let bruto_7z = std::fs::read(&caminho_7z).expect("lê 7z");
    let lossy = String::from_utf8_lossy(&bruto_7z);
    assert!(!lossy.contains("Acme Tecnologia"));
    assert!(!lossy.contains("12.345.678/0001-99"));
    assert!(!lossy.contains("contrato.pdf"));

    // Senha está na fila em memória e seu Debug é mascarado.
    let entregas = servico.listar_entregas_documentos();
    assert_eq!(entregas.len(), 1);
    let entrega = &entregas[0];
    assert_eq!(entrega.caminho_7z, caminho_7z.display().to_string());
    assert_eq!(entrega.nome_arquivo, "contrato.pdf");
    assert_eq!(entrega.formato, "pdf");
    assert_eq!(entrega.trocadas, 2);
    assert_eq!(
        entrega.chaves_usadas,
        vec![
            "Cliente_A.razao_social".to_string(),
            "Cliente_A.cnpj".to_string()
        ]
    );
    assert!(!format!("{entrega:?}").contains(entrega.senha.as_str()));
    afirmar_resposta_sem_segredos(&resp, Some(entrega.senha.as_str()));

    // Senha errada não abre; senha da fila extrai PDF válido.
    let pasta_errada = TempDir::new().expect("errada");
    let tentativa_errada = sevenz_rust2::decompress_file_with_password(
        &caminho_7z,
        pasta_errada.path(),
        Password::from("senha-errada-123456"),
    );
    assert!(tentativa_errada.is_err() || !pasta_errada.path().join("contrato.pdf").exists());

    let pasta_extraida = TempDir::new().expect("extraida");
    extrair_7z_com_senha(&caminho_7z, &entrega.senha, pasta_extraida.path());
    let pdf_extraido = std::fs::read(pasta_extraida.path().join("contrato.pdf")).expect("lê pdf");
    assert!(pdf_extraido.starts_with(b"%PDF-"));
    assert!(pdf_extraido.len() > 500);
}

#[tokio::test]
async fn bdd_b_docx_com_runs_partidos_em_body_header_e_footer_preenche_completo_sem_marcadores() {
    let (_cofre, _dados, _alca, _fabrica, modulo, servico) = configurar_modulo();
    let pasta_modelo = TempDir::new().expect("modelo");
    let pasta_destino = TempDir::new().expect("destino");

    // Placeholder partido em 3 runs no corpo, mais header e footer também com runs partidos.
    let doc_xml = r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<w:document xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main">
  <w:body>
    <w:p>
      <w:r><w:t xml:space="preserve">CNPJ: </w:t></w:r>
      <w:r><w:rPr><w:b/></w:rPr><w:t>{{Clie</w:t></w:r>
      <w:proofErr w:type="spellStart"/>
      <w:r><w:t>nte_A.</w:t></w:r>
      <w:r><w:t>cnpj}}</w:t></w:r>
    </w:p>
    <w:p>
      <w:r><w:t>{{group:Cliente_A:</w:t></w:r>
      <w:r><w:t>socios | lista_itens}}</w:t></w:r>
    </w:p>
  </w:body>
</w:document>"#;

    let header_xml = r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<w:hdr xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main">
  <w:p>
    <w:r><w:t>{{Cliente_A</w:t></w:r>
    <w:r><w:t>.razao_social}}</w:t></w:r>
  </w:p>
</w:hdr>"#;

    let footer_xml = r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<w:ftr xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main">
  <w:p>
    <w:r><w:t>Doc CNPJ: {{Cliente_A.</w:t></w:r>
    <w:r><w:t>cnpj | sem_pontuacao}}</w:t></w:r>
  </w:p>
</w:ftr>"#;

    let docx_bytes = criar_zip_com_entradas(&[
        (
            "[Content_Types].xml",
            br#"<?xml version="1.0" encoding="UTF-8"?><Types xmlns="http://schemas.openxmlformats.org/package/2006/content-types"/>"#,
        ),
        ("word/document.xml", doc_xml.as_bytes()),
        ("word/header1.xml", header_xml.as_bytes()),
        ("word/footer1.xml", footer_xml.as_bytes()),
    ]);
    let docx_path = pasta_modelo.path().join("proposta.docx");
    std::fs::write(&docx_path, &docx_bytes).expect("grava docx");

    let destino_7z = pasta_destino.path().join("proposta_cliente.7z");
    let resp = modulo
        .chamar(
            "fill_document",
            json!({
                "source": docx_path.display().to_string(),
                "destination": destino_7z.display().to_string()
            }),
        )
        .await;

    assert_eq!(resp["isError"], json!(false), "resp={resp}");
    assert_eq!(resp["structuredContent"]["trocadas"], json!(4));
    assert_eq!(resp["structuredContent"]["formato"], json!("docx"));
    assert_eq!(resp["structuredContent"]["protegido"], json!(true));

    let entregas = servico.listar_entregas_documentos();
    assert_eq!(entregas.len(), 1);
    let entrega = &entregas[0];
    assert_eq!(entrega.nome_arquivo, "proposta_cliente.docx");
    afirmar_resposta_sem_segredos(&resp, Some(entrega.senha.as_str()));

    let pasta_extraida = TempDir::new().expect("extraida");
    extrair_7z_com_senha(&destino_7z, &entrega.senha, pasta_extraida.path());
    let docx_preenchido =
        std::fs::read(pasta_extraida.path().join("proposta_cliente.docx")).expect("lê docx");

    let corpo = ler_entrada_zip(&docx_preenchido, "word/document.xml");
    assert!(corpo.contains("12.345.678/0001-99"), "corpo={corpo}");
    assert!(corpo.contains("<w:b/>"), "formatação do 1o run preservada");
    assert!(corpo.contains("- Ana Silva<"));
    assert!(corpo.contains("<w:br/>"));
    assert!(corpo.contains("- Bruno Costa<"));
    assert!(!corpo.contains("{{") && !corpo.contains("}}"));

    let hdr = ler_entrada_zip(&docx_preenchido, "word/header1.xml");
    assert!(hdr.contains("Acme Tecnologia &amp; Serviços Ltda."));
    assert!(!hdr.contains("{{") && !hdr.contains("}}"));

    let ftr = ler_entrada_zip(&docx_preenchido, "word/footer1.xml");
    assert!(ftr.contains("12345678000199"));
    assert!(!ftr.contains("{{") && !ftr.contains("}}"));
}

#[tokio::test]
async fn bdd_c_referencia_inexistente_ou_secret_ou_malformada_retorna_erro_e_nada_e_gravado() {
    let (_cofre, _dados, _alca, _fabrica, modulo, servico) = configurar_modulo();
    let pasta_modelo = TempDir::new().expect("modelo");
    let pasta_destino = TempDir::new().expect("destino");

    for (nome, conteudo, trecho_esperado) in [
        (
            "inexistente.md",
            "CNPJ: {{Cliente_A.inexistente}}",
            "Cliente_A.inexistente",
        ),
        ("segredo.md", "Token: {{secret:TOKEN}}", "{{secret:TOKEN}}"),
        ("value.md", "Cfg: {{value:CFG}}", "{{value:CFG}}"),
        (
            "vazio_ref.md",
            "Campo: {{Cliente_A.observacao_vazia}}",
            "vazio",
        ),
        ("chaves_vazias.md", "Vazio: {{   }}", "vazio"),
        (
            "sem_fechar.md",
            "Quebrado: {{Cliente_A.cnpj",
            "sem fechamento",
        ),
    ] {
        let src = pasta_modelo.path().join(nome);
        std::fs::write(&src, conteudo).expect("grava modelo");

        let resp = modulo
            .chamar(
                "fill_document",
                json!({
                    "source": src.display().to_string(),
                    "destination": pasta_destino.path().display().to_string()
                }),
            )
            .await;

        assert_eq!(resp["isError"], json!(true), "caso={nome} resp={resp}");
        assert_eq!(
            resp["structuredContent"]["error"]["code"],
            json!("invalid_references"),
            "caso={nome}"
        );
        let msg = resp["structuredContent"]["error"]["message"]
            .as_str()
            .expect("msg");
        assert!(
            msg.contains(trecho_esperado),
            "caso={nome} msg={msg} deveria citar {trecho_esperado}"
        );
        assert_eq!(
            std::fs::read_dir(pasta_destino.path())
                .expect("dir")
                .count(),
            0,
            "nenhum arquivo deve ser criado em erro ({nome})"
        );
        assert!(servico.listar_entregas_documentos().is_empty());
    }
}

#[tokio::test]
async fn bdd_d_cofre_travado_zera_e_esvazia_fila_de_senhas_e_recusa_fill_document() {
    let (_cofre, _dados, _alca, fabrica, modulo, servico) = configurar_modulo();
    let pasta_modelo = TempDir::new().expect("modelo");
    let pasta_destino = TempDir::new().expect("destino");

    let md_path = pasta_modelo.path().join("nota.md");
    std::fs::write(&md_path, "Empresa: {{Cliente_A.razao_social}}").expect("grava");

    let resp_ok = modulo
        .chamar(
            "fill_document",
            json!({
                "source": md_path.display().to_string(),
                "destination": pasta_destino.path().display().to_string()
            }),
        )
        .await;
    assert_eq!(resp_ok["isError"], json!(false));
    assert_eq!(servico.listar_entregas_documentos().len(), 1);

    // Trava o cofre -> fila é zerada e esvaziada imediatamente.
    fabrica.fechar();
    assert!(servico.listar_entregas_documentos().is_empty());

    let err_direto = servico
        .preencher_documento(&PedidoPreenchimento::de_arquivo(
            md_path.clone(),
            pasta_destino.path().join("outro.7z"),
        ))
        .expect_err("travado");
    assert_eq!(err_direto, ErroSubstituicao::CofreTravado);

    let resp_travada = modulo
        .chamar(
            "fill_document",
            json!({
                "source": md_path.display().to_string(),
                "destination": pasta_destino.path().join("outro2.7z").display().to_string()
            }),
        )
        .await;
    assert_eq!(resp_travada["isError"], json!(true));
    assert_eq!(
        resp_travada["structuredContent"]["error"]["code"],
        json!("vault_locked")
    );
}

#[tokio::test]
async fn xlsx_shared_strings_e_celulas_inline_preenchidos_em_7z() {
    let (_cofre, _dados, _alca, _fabrica, modulo, servico) = configurar_modulo();
    let pasta_modelo = TempDir::new().expect("modelo");
    let pasta_destino = TempDir::new().expect("destino");

    let shared_strings = r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<sst xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main" count="2" uniqueCount="2">
  <si><t>{{Cliente_A.razao_social}}</t></si>
  <si>
    <r><t>{{Clie</t></r>
    <r><t>nte_A.cnpj}}</t></r>
  </si>
</sst>"#;

    let sheet1 = r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<worksheet xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main">
  <sheetData>
    <row r="1">
      <c r="A1" t="s"><v>0</v></c>
      <c r="B1" t="s"><v>1</v></c>
      <c r="C1" t="inlineStr"><is><r><t>{{Cliente_A.</t></r><r><t>cnpj | sem_pontuacao}}</t></r></is></c>
    </row>
  </sheetData>
</worksheet>"#;

    let workbook = r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<workbook xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main"/>"#;

    let xlsx_bytes = criar_zip_com_entradas(&[
        ("xl/workbook.xml", workbook.as_bytes()),
        ("xl/sharedStrings.xml", shared_strings.as_bytes()),
        ("xl/worksheets/sheet1.xml", sheet1.as_bytes()),
    ]);
    let xlsx_path = pasta_modelo.path().join("planilha.xlsx");
    std::fs::write(&xlsx_path, &xlsx_bytes).expect("grava xlsx");

    let resp = modulo
        .chamar(
            "fill_document",
            json!({
                "source": xlsx_path.display().to_string(),
                "destination": pasta_destino.path().display().to_string()
            }),
        )
        .await;
    assert_eq!(resp["isError"], json!(false), "resp={resp}");
    assert_eq!(resp["structuredContent"]["formato"], json!("xlsx"));
    assert_eq!(resp["structuredContent"]["trocadas"], json!(3));

    let entregas = servico.listar_entregas_documentos();
    let entrega = &entregas[0];
    let pasta_extraida = TempDir::new().expect("extraida");
    extrair_7z_com_senha(
        Path::new(&entrega.caminho_7z),
        &entrega.senha,
        pasta_extraida.path(),
    );
    let xlsx_out = std::fs::read(pasta_extraida.path().join("planilha.xlsx")).expect("lê xlsx");

    let ss_out = ler_entrada_zip(&xlsx_out, "xl/sharedStrings.xml");
    assert!(ss_out.contains("Acme Tecnologia &amp; Serviços Ltda."));
    assert!(ss_out.contains("12.345.678/0001-99"));
    assert!(!ss_out.contains("{{") && !ss_out.contains("}}"));

    let sheet_out = ler_entrada_zip(&xlsx_out, "xl/worksheets/sheet1.xml");
    assert!(sheet_out.contains("12345678000199"));
    assert!(!sheet_out.contains("{{") && !sheet_out.contains("}}"));
}

#[tokio::test]
async fn dry_run_overwrite_hook_e_descarte_de_entregas_e_conversoes_md() {
    let (_cofre, _dados, alca, _fabrica, modulo, servico) = configurar_modulo();
    let pasta_modelo = TempDir::new().expect("modelo");
    let pasta_destino = TempDir::new().expect("destino");

    let recebidas: Arc<Mutex<Vec<String>>> = Arc::new(Mutex::new(Vec::new()));
    let chamadas = Arc::new(AtomicUsize::new(0));
    let recebidas_cb = recebidas.clone();
    let chamadas_cb = chamadas.clone();
    let servico_cb = servico.clone();
    alca.definir_aviso_entrega(Some(Arc::new(move |entrega| {
        chamadas_cb.fetch_add(1, Ordering::SeqCst);
        recebidas_cb.lock().unwrap().push(entrega.id.clone());
        // Garante que listar dentro do callback não causa deadlock.
        assert!(!servico_cb.listar_entregas_documentos().is_empty());
    })));

    let md_path = pasta_modelo.path().join("resumo.md");
    std::fs::write(
        &md_path,
        "# {{Cliente_A.razao_social}}\n\nCNPJ: {{Cliente_A.cnpj}}\n",
    )
    .expect("grava md");

    // 1. dry_run: valida e retorna contagens sem gravar arquivo nem enfileirar entrega.
    let dry = modulo
        .chamar(
            "fill_document",
            json!({
                "source": md_path.display().to_string(),
                "destination": pasta_destino.path().display().to_string(),
                "output_format": "docx",
                "dry_run": true
            }),
        )
        .await;
    assert_eq!(dry["isError"], json!(false));
    assert_eq!(
        dry["structuredContent"],
        json!({
            "ok": true,
            "dry_run": true,
            "formato": "docx",
            "chaves_usadas": ["Cliente_A.razao_social", "Cliente_A.cnpj"],
            "total_referencias": 2
        })
    );
    afirmar_resposta_sem_segredos(&dry, None);
    assert_eq!(std::fs::read_dir(pasta_destino.path()).unwrap().count(), 0);
    assert!(servico.listar_entregas_documentos().is_empty());
    assert_eq!(chamadas.load(Ordering::SeqCst), 0);

    // 2. Conversões a partir de .md: txt, html, docx, pdf e md (same).
    for fmt in ["same", "txt", "html", "docx", "pdf"] {
        let dest_7z = pasta_destino.path().join(format!("saida_{fmt}.7z"));
        let r = modulo
            .chamar(
                "fill_document",
                json!({
                    "source": md_path.display().to_string(),
                    "destination": dest_7z.display().to_string(),
                    "output_format": fmt
                }),
            )
            .await;
        assert_eq!(r["isError"], json!(false), "fmt={fmt} r={r}");
        let esperado_fmt = if fmt == "same" { "md" } else { fmt };
        assert_eq!(r["structuredContent"]["formato"], json!(esperado_fmt));
    }
    assert_eq!(chamadas.load(Ordering::SeqCst), 5);
    assert_eq!(servico.listar_entregas_documentos().len(), 5);

    // 3. Sem overwrite:true, destino existente é recusado.
    let alvo_colisao = pasta_destino.path().join("saida_txt.7z");
    let sem_overwrite = modulo
        .chamar(
            "fill_document",
            json!({
                "source": md_path.display().to_string(),
                "destination": alvo_colisao.display().to_string(),
                "output_format": "txt"
            }),
        )
        .await;
    assert_eq!(sem_overwrite["isError"], json!(true));
    assert_eq!(
        sem_overwrite["structuredContent"]["error"]["code"],
        json!("destination_exists")
    );

    // 4. Com overwrite:true, substitui o .7z atomicamente e gera nova entrega.
    let com_overwrite = modulo
        .chamar(
            "fill_document",
            json!({
                "source": md_path.display().to_string(),
                "destination": alvo_colisao.display().to_string(),
                "output_format": "txt",
                "overwrite": true
            }),
        )
        .await;
    assert_eq!(com_overwrite["isError"], json!(false));
    let entregas = servico.listar_entregas_documentos();
    let ultima = entregas.last().expect("última entrega");
    let pasta_txt = TempDir::new().expect("txt");
    extrair_7z_com_senha(&alvo_colisao, &ultima.senha, pasta_txt.path());
    let txt = std::fs::read_to_string(pasta_txt.path().join("saida_txt.txt")).expect("lê txt");
    assert!(txt.contains("Acme Tecnologia & Serviços Ltda."));
    assert!(txt.contains("12.345.678/0001-99"));

    // 5. Descartar entrega remove da fila.
    let id_descartar = ultima.id.clone();
    assert!(servico.descartar_entrega_documento(&id_descartar));
    assert!(!servico.descartar_entrega_documento(&id_descartar));
    assert!(!servico
        .listar_entregas_documentos()
        .iter()
        .any(|e| e.id == id_descartar));
}

#[tokio::test]
async fn fill_document_com_content_html_para_pdf_gera_7z_valido_sem_vazar_content_valores_ou_senha()
{
    if ai_ecosystem_documentos::html_pdf::localizar_navegador().is_none() {
        panic!("Edge/Chromium não encontrado no ambiente para teste de content inline HTML->PDF");
    }

    let (_cofre, _dados, alca, _fabrica, modulo, servico) = configurar_modulo();
    let pasta_destino = TempDir::new().expect("destino");

    let chamadas = Arc::new(AtomicUsize::new(0));
    let chamadas_cb = chamadas.clone();
    alca.definir_aviso_entrega(Some(Arc::new(move |_| {
        chamadas_cb.fetch_add(1, Ordering::SeqCst);
    })));

    let html_inline = "<!DOCTYPE html><html><head><meta charset=\"utf-8\"><style>body{font-family:sans-serif}</style></head><body><h1>Ficha cadastral</h1><p>{{Cliente_A.razao_social}}</p><p>CNPJ: {{group:Cliente_A:cnpj}}</p></body></html>";

    let resp = modulo
        .chamar(
            "fill_document",
            json!({
                "content": html_inline,
                "source_format": "html",
                "output_format": "pdf",
                "file_name": "../../ficha_cliente",
                "destination": pasta_destino.path().display().to_string()
            }),
        )
        .await;

    assert_eq!(resp["isError"], json!(false), "resp={resp}");
    let sc = &resp["structuredContent"];
    assert_eq!(sc["ok"], json!(true));
    assert_eq!(sc["formato"], json!("pdf"));
    assert_eq!(sc["protegido"], json!(true));
    assert_eq!(sc["trocadas"], json!(2));

    let caminho_7z = Path::new(sc["caminho"].as_str().expect("caminho")).to_path_buf();
    assert_eq!(
        caminho_7z.file_name().and_then(|s| s.to_str()),
        Some("ficha_cliente.7z")
    );
    assert!(caminho_7z.is_file());

    // Apenas o .7z existe na pasta de destino.
    let arquivos_destino: Vec<_> = std::fs::read_dir(pasta_destino.path())
        .expect("dir destino")
        .map(|e| e.expect("entry").path())
        .collect();
    assert_eq!(arquivos_destino, vec![caminho_7z.clone()]);

    assert_eq!(chamadas.load(Ordering::SeqCst), 1);
    let entregas = servico.listar_entregas_documentos();
    assert_eq!(entregas.len(), 1);
    let entrega = &entregas[0];
    assert_eq!(entrega.nome_arquivo, "ficha_cliente.pdf");

    // Resposta MCP não vaza valores, senha nem o content HTML enviado.
    afirmar_resposta_sem_segredos(&resp, Some(entrega.senha.as_str()));
    let texto_resp = resp.to_string();
    assert!(!texto_resp.contains("<!DOCTYPE html>"));
    assert!(!texto_resp.contains("Ficha cadastral"));
    assert!(!texto_resp.contains("font-family:sans-serif"));

    // Descompacta e valida PDF gerado.
    let pasta_extraida = TempDir::new().expect("extraida");
    extrair_7z_com_senha(&caminho_7z, &entrega.senha, pasta_extraida.path());
    let pdf_extraido =
        std::fs::read(pasta_extraida.path().join("ficha_cliente.pdf")).expect("lê pdf");
    assert!(pdf_extraido.starts_with(b"%PDF-"));
    assert!(pdf_extraido.len() > 500);

    // Também cobre conversões de content Markdown (docx, html, txt) e JSON inline.
    for (fmt_origem, conteudo_inline, fmt_saida, nome_esp) in [
        (
            "md",
            "# {{Cliente_A.razao_social}}\n\nCNPJ: {{Cliente_A.cnpj}}\n",
            "docx",
            "documento.docx",
        ),
        (
            "md",
            "Empresa: {{Cliente_A.razao_social}}",
            "txt",
            "documento.txt",
        ),
        (
            "json",
            r#"{"empresa":"{{Cliente_A.razao_social}}","cnpj":"{{Cliente_A.cnpj}}"}"#,
            "same",
            "documento.json",
        ),
    ] {
        let pasta_caso = TempDir::new().expect("caso");
        let r = modulo
            .chamar(
                "fill_document",
                json!({
                    "content": conteudo_inline,
                    "source_format": fmt_origem,
                    "output_format": fmt_saida,
                    "destination": pasta_caso.path().display().to_string()
                }),
            )
            .await;
        assert_eq!(
            r["isError"],
            json!(false),
            "fmt={fmt_origem}->{fmt_saida} r={r}"
        );
        afirmar_resposta_sem_segredos(&r, None);
        let ultima = servico.listar_entregas_documentos().pop().expect("entrega");
        assert_eq!(ultima.nome_arquivo, nome_esp);
        let p7z = Path::new(r["structuredContent"]["caminho"].as_str().unwrap());
        let out_dir = TempDir::new().expect("out");
        extrair_7z_com_senha(p7z, &ultima.senha, out_dir.path());
        assert!(out_dir.path().join(nome_esp).is_file());
    }
}

#[tokio::test]
async fn fill_document_rejeita_source_e_content_juntos_nenhum_ou_source_format_invalido() {
    let (_cofre, _dados, _alca, _fabrica, modulo, servico) = configurar_modulo();
    let pasta_modelo = TempDir::new().expect("modelo");
    let pasta_destino = TempDir::new().expect("destino");

    let md_path = pasta_modelo.path().join("modelo.md");
    std::fs::write(&md_path, "Empresa: {{Cliente_A.razao_social}}").expect("grava");

    let casos_invalidos = vec![
        (
            "ambos source e content",
            json!({
                "source": md_path.display().to_string(),
                "content": "Empresa: {{Cliente_A.razao_social}}",
                "source_format": "md",
                "destination": pasta_destino.path().display().to_string()
            }),
        ),
        (
            "nem source nem content",
            json!({
                "destination": pasta_destino.path().display().to_string()
            }),
        ),
        (
            "content sem source_format",
            json!({
                "content": "<p>{{Cliente_A.razao_social}}</p>",
                "destination": pasta_destino.path().display().to_string()
            }),
        ),
        (
            "content com source_format pdf",
            json!({
                "content": "<p>{{Cliente_A.razao_social}}</p>",
                "source_format": "pdf",
                "destination": pasta_destino.path().display().to_string()
            }),
        ),
        (
            "content com source_format docx",
            json!({
                "content": "<p>{{Cliente_A.razao_social}}</p>",
                "source_format": "docx",
                "destination": pasta_destino.path().display().to_string()
            }),
        ),
        (
            "content com source_format vazio",
            json!({
                "content": "<p>{{Cliente_A.razao_social}}</p>",
                "source_format": "   ",
                "destination": pasta_destino.path().display().to_string()
            }),
        ),
        (
            "source com source_format",
            json!({
                "source": md_path.display().to_string(),
                "source_format": "md",
                "destination": pasta_destino.path().display().to_string()
            }),
        ),
    ];

    for (rotulo, payload) in casos_invalidos {
        let resp = modulo.chamar("fill_document", payload).await;
        assert_eq!(resp["isError"], json!(true), "caso={rotulo} resp={resp}");
        assert_eq!(
            resp["structuredContent"]["error"]["code"],
            json!("invalid_argument"),
            "caso={rotulo} resp={resp}"
        );
    }

    assert_eq!(std::fs::read_dir(pasta_destino.path()).unwrap().count(), 0);
    assert!(servico.listar_entregas_documentos().is_empty());
}

#[tokio::test]
async fn preencher_documento_com_proteger_false_grava_em_claro_sem_fila_e_mcp_recusa_proteger() {
    let (_cofre, _dados, alca, _fabrica, modulo, servico) = configurar_modulo();
    let pasta_modelo = TempDir::new().expect("modelo");
    let pasta_destino = TempDir::new().expect("destino");

    let chamadas = Arc::new(AtomicUsize::new(0));
    let chamadas_cb = chamadas.clone();
    alca.definir_aviso_entrega(Some(Arc::new(move |_| {
        chamadas_cb.fetch_add(1, Ordering::SeqCst);
    })));

    let md_path = pasta_modelo.path().join("ficha.md");
    std::fs::write(
        &md_path,
        "# {{Cliente_A.razao_social}}\nCNPJ: {{Cliente_A.cnpj}}\n",
    )
    .expect("grava");

    // 1. API Rust com proteger: false e destino sendo uma pasta -> grava <nome_base>.<ext_saida> direto.
    let res_pasta = servico
        .preencher_documento(&PedidoPreenchimento {
            origem: OrigemPreenchimento::Arquivo(md_path.clone()),
            nome_arquivo: None,
            destino: pasta_destino.path().to_path_buf(),
            formato_saida: Some("html".to_string()),
            sobrescrever: false,
            dry_run: false,
            proteger: false,
        })
        .expect("preenchimento sem proteção em pasta");

    assert!(!res_pasta.protegido);
    assert_eq!(res_pasta.formato, "html");
    assert_eq!(res_pasta.trocadas, 2);
    let esperado_html = pasta_destino.path().join("ficha.html");
    assert_eq!(
        res_pasta.caminho.as_deref(),
        Some(esperado_html.display().to_string().as_str())
    );
    assert!(esperado_html.is_file());
    let conteudo_html = std::fs::read_to_string(&esperado_html).expect("lê html");
    assert!(conteudo_html.contains("Acme Tecnologia &amp; Serviços Ltda."));
    assert!(conteudo_html.contains("12.345.678/0001-99"));
    assert!(!conteudo_html.contains("{{"));

    // Nenhum .7z, nenhum .parcial, nenhuma senha na fila, nenhum aviso disparado.
    assert!(servico.listar_entregas_documentos().is_empty());
    assert_eq!(chamadas.load(Ordering::SeqCst), 0);
    let arquivos_dir: Vec<_> = std::fs::read_dir(pasta_destino.path())
        .unwrap()
        .map(|e| e.unwrap().path())
        .collect();
    assert_eq!(arquivos_dir, vec![esperado_html.clone()]);

    // 2. Sem sobrescrever: true, recusa sobrescrever arquivo existente.
    let err_colisao = servico
        .preencher_documento(&PedidoPreenchimento {
            origem: OrigemPreenchimento::Arquivo(md_path.clone()),
            nome_arquivo: None,
            destino: esperado_html.clone(),
            formato_saida: Some("html".to_string()),
            sobrescrever: false,
            dry_run: false,
            proteger: false,
        })
        .expect_err("não pode sobrescrever sem sobrescrever=true");
    assert!(matches!(err_colisao, ErroSubstituicao::DestinoExistente(_)));

    // 3. Nunca sobrescreve o próprio modelo.
    let err_modelo = servico
        .preencher_documento(&PedidoPreenchimento {
            origem: OrigemPreenchimento::Arquivo(md_path.clone()),
            nome_arquivo: None,
            destino: md_path.clone(),
            formato_saida: None,
            sobrescrever: true,
            dry_run: false,
            proteger: false,
        })
        .expect_err("nunca sobrescreve o modelo");
    assert_eq!(err_modelo, ErroSubstituicao::NaoPodeSobrescreverModelo);

    // 4. Com proteger: false e conteúdo inline -> arquivo direto sem .7z.
    let caminho_txt = pasta_destino.path().join("inline_direto.txt");
    let res_inline = servico
        .preencher_documento(&PedidoPreenchimento {
            origem: OrigemPreenchimento::Conteudo {
                conteudo: Zeroizing::new("CNPJ={{Cliente_A.cnpj}}".to_string()),
                formato_origem: ai_ecosystem_vault::substituicao::FormatoDocumento::Txt,
            },
            nome_arquivo: None,
            destino: caminho_txt.clone(),
            formato_saida: None,
            sobrescrever: false,
            dry_run: false,
            proteger: false,
        })
        .expect("inline sem proteção");
    assert!(!res_inline.protegido);
    assert_eq!(
        std::fs::read_to_string(&caminho_txt).expect("lê txt"),
        "CNPJ=12.345.678/0001-99"
    );
    assert!(servico.listar_entregas_documentos().is_empty());
    assert_eq!(chamadas.load(Ordering::SeqCst), 0);

    // 5. Via MCP, 'proteger' é recusado como propriedade desconhecida e chamadas normais sempre geram .7z.
    let resp_recusada = modulo
        .chamar(
            "fill_document",
            json!({
                "source": md_path.display().to_string(),
                "destination": pasta_destino.path().display().to_string(),
                "proteger": false
            }),
        )
        .await;
    assert_eq!(resp_recusada["isError"], json!(true));
    assert_eq!(
        resp_recusada["structuredContent"]["error"]["code"],
        json!("invalid_argument")
    );
    assert!(resp_recusada["structuredContent"]["error"]["message"]
        .as_str()
        .unwrap()
        .contains("proteger"));

    let resp_mcp = modulo
        .chamar(
            "fill_document",
            json!({
                "source": md_path.display().to_string(),
                "destination": pasta_destino.path().display().to_string()
            }),
        )
        .await;
    assert_eq!(resp_mcp["isError"], json!(false), "resp={resp_mcp}");
    assert_eq!(resp_mcp["structuredContent"]["protegido"], json!(true));
    assert!(resp_mcp["structuredContent"]["caminho"]
        .as_str()
        .unwrap()
        .ends_with(".7z"));
    assert_eq!(servico.listar_entregas_documentos().len(), 1);
    assert_eq!(chamadas.load(Ordering::SeqCst), 1);
}
