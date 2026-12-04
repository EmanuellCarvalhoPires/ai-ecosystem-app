//! Testes de integração do módulo `aparencia` (M10): escolha de tema, temas, trechos e validação.

use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};

use ai_ecosystem_core::aparencia::{
    aparencia_ativa, css_do_tema, exportar_tema, gravar_aparencia, instalar_tema_de_pasta,
    ler_aparencia, ler_variaveis, listar_temas, listar_trechos, remover_tema, salvar_tema,
    slug_tema, validar_css, variaveis_do_tema, Aparencia, ModoTema, NovoTema, OrigemTema,
    LIMITE_TEMA_BYTES,
};
use ai_ecosystem_core::erros::ErroNucleo;

const CSS_VALIDO: &str = "/* Tema de teste */\n:root {\n  --radius-sm: 6px;\n}\n\n[data-theme=\"light\"] {\n  color-scheme: light;\n  --bg: #ffffff;\n  --accent-soft: #eeeeee;\n  --accent: #112233;\n}\n\n[data-theme=\"dark\"] {\n  color-scheme: dark;\n  --bg: #000000;\n  --accent-soft: #222222;\n  --accent: #ddeeff;\n}\n";

fn manifesto_json(nome: &str) -> String {
    format!(
        "{{\"nome\":\"{nome}\",\"autor\":\"Teste\",\"versao\":\"1.0.0\",\"modos\":[\"claro\",\"escuro\"],\"descricao\":\"Tema de teste.\"}}"
    )
}

/// Cria `<raiz>\<subpasta>` com manifest.json e theme.css e devolve o caminho.
fn criar_origem(raiz: &Path, subpasta: &str, nome: &str, css: &str) -> PathBuf {
    let pasta = raiz.join(subpasta);
    fs::create_dir_all(&pasta).unwrap();
    fs::write(pasta.join("manifest.json"), manifesto_json(nome)).unwrap();
    fs::write(pasta.join("theme.css"), css).unwrap();
    pasta
}

fn mensagem_tema(erro: ErroNucleo) -> String {
    match erro {
        ErroNucleo::Tema(mensagem) => mensagem,
        outro => panic!("esperava ErroNucleo::Tema, veio {outro:?}"),
    }
}

fn mapa(pares: &[(&str, &str)]) -> BTreeMap<String, String> {
    pares
        .iter()
        .map(|(chave, valor)| (chave.to_string(), valor.to_string()))
        .collect()
}

fn tema_do_editor(nome: &str) -> NovoTema {
    NovoTema {
        nome: nome.to_string(),
        autor: String::new(),
        comuns: mapa(&[
            ("font-sans", "\"Figtree\", \"Segoe UI\", sans-serif"),
            ("radius-sm", "4px"),
            ("icon-stroke", "2.0"),
        ]),
        claro: mapa(&[
            ("bg", "#fafafa"),
            ("accent", "#336699"),
            ("focus-ring", "var(--accent)"),
            ("shadow-sm", "0 1px 2px rgba(0, 0, 0, 0.1)"),
        ]),
        escuro: mapa(&[("bg", "#111"), ("accent", "#99ccff")]),
    }
}

#[test]
fn aparencia_padrao_quando_arquivo_ausente() {
    let pasta = tempfile::tempdir().unwrap();

    let aparencia = ler_aparencia(pasta.path()).unwrap();

    assert_eq!(aparencia, Aparencia::default());
    assert_eq!(aparencia.tema, "areia");
    assert_eq!(aparencia.modo, ModoTema::Sistema);
    assert!(aparencia.trechos_ativos.is_empty());
}

#[test]
fn aparencia_padrao_quando_json_invalido() {
    let pasta = tempfile::tempdir().unwrap();
    let caminho = pasta.path().join("aparencia.json");
    fs::write(&caminho, "{ isto não é json").unwrap();

    let aparencia = ler_aparencia(pasta.path()).unwrap();

    assert_eq!(aparencia, Aparencia::default());
    assert_eq!(fs::read_to_string(&caminho).unwrap(), "{ isto não é json");
}

#[test]
fn grava_e_le_aparencia() {
    let pasta = tempfile::tempdir().unwrap();
    let pedida = Aparencia {
        tema: "salvia".to_string(),
        modo: ModoTema::Escuro,
        trechos_ativos: Vec::new(),
    };

    let gravada = gravar_aparencia(pasta.path(), &pedida).unwrap();

    assert_eq!(gravada, pedida);
    assert!(pasta.path().join("aparencia.json").is_file());
    assert_eq!(ler_aparencia(pasta.path()).unwrap(), pedida);
}

#[test]
fn recusa_tema_inexistente_ao_gravar() {
    let pasta = tempfile::tempdir().unwrap();
    let pedida = Aparencia {
        tema: "nao-existe".to_string(),
        ..Aparencia::default()
    };

    let erro = gravar_aparencia(pasta.path(), &pedida).unwrap_err();

    assert_eq!(mensagem_tema(erro), "Tema não encontrado: nao-existe");
    assert!(!pasta.path().join("aparencia.json").exists());
}

#[test]
fn trechos_ativos_inexistentes_sao_descartados() {
    let pasta = tempfile::tempdir().unwrap();
    let trechos = pasta.path().join("trechos");
    fs::create_dir_all(&trechos).unwrap();
    fs::write(trechos.join("a.css"), "body { color: red; }").unwrap();
    fs::write(trechos.join("b.css"), "body { color: blue; }").unwrap();
    fs::write(trechos.join("nota.txt"), "não é css").unwrap();
    let pedida = Aparencia {
        tema: "areia".to_string(),
        modo: ModoTema::Claro,
        trechos_ativos: ["a.css", "fantasma.css", "a.css", "nota.txt", "b.css"]
            .iter()
            .map(|nome| nome.to_string())
            .collect(),
    };

    let gravada = gravar_aparencia(pasta.path(), &pedida).unwrap();

    assert_eq!(gravada.trechos_ativos, vec!["a.css", "b.css"]);
    assert_eq!(ler_aparencia(pasta.path()).unwrap(), gravada);
}

#[test]
fn lista_temas_incluidos_na_ordem() {
    let pasta = tempfile::tempdir().unwrap();

    let lista = listar_temas(pasta.path()).unwrap();

    let ids: Vec<&str> = lista.temas.iter().map(|tema| tema.id.as_str()).collect();
    assert_eq!(ids, vec!["areia", "salvia", "azul-suave", "lavanda"]);
    assert_eq!(lista.temas[0].origem, OrigemTema::Padrao);
    for tema in &lista.temas[1..] {
        assert_eq!(tema.origem, OrigemTema::Incluido);
    }
    assert_eq!(
        lista.temas[0].amostra_claro,
        vec!["#fbf8f3", "#f3e2d6", "#9c5030"]
    );
    assert!(lista.ignorados.is_empty());
}

#[test]
fn areia_igual_aos_tokens_da_interface() {
    let pasta = tempfile::tempdir().unwrap();
    let areia = ler_variaveis(&css_do_tema(pasta.path(), "areia").unwrap());
    let caminho_tokens =
        Path::new(env!("CARGO_MANIFEST_DIR")).join("../../ui/src/estilos/tokens.css");
    let tokens = ler_variaveis(&fs::read_to_string(&caminho_tokens).unwrap());

    assert!(!areia.comuns.is_empty());
    assert!(!areia.claro.is_empty());
    assert!(!areia.escuro.is_empty());
    for (grupo, da_areia, dos_tokens) in [
        ("comuns", &areia.comuns, &tokens.comuns),
        ("claro", &areia.claro, &tokens.claro),
        ("escuro", &areia.escuro, &tokens.escuro),
    ] {
        for (chave, valor) in da_areia {
            assert_eq!(
                dos_tokens.get(chave),
                Some(valor),
                "variável --{chave} ({grupo}) difere de tokens.css"
            );
        }
    }
}

#[test]
fn le_variaveis_por_bloco() {
    let css = "/* comentário com :root { --falso: 1; } */\n\
        :root { --font-sans: \"Figtree\", sans-serif; --radius-sm: 6px; }\n\
        [data-theme='light'] { color-scheme: light; --bg: #fff; --bg: #eee; --accent: #123456 }\n\
        @media (prefers-reduced-motion: reduce) { :root { --radius-sm: 0px; } }\n\
        [data-theme=\"dark\"] { color-scheme: dark; --bg: #000; /* meio */ --text: #fff; }\n\
        .outro { --ignorada: 1; }\n";

    let variaveis = ler_variaveis(css);

    assert_eq!(
        variaveis.comuns,
        mapa(&[
            ("font-sans", "\"Figtree\", sans-serif"),
            ("radius-sm", "6px")
        ])
    );
    assert_eq!(
        variaveis.claro,
        mapa(&[("bg", "#eee"), ("accent", "#123456")])
    );
    assert_eq!(variaveis.escuro, mapa(&[("bg", "#000"), ("text", "#fff")]));
}

#[test]
fn instala_tema_de_pasta_valida() {
    let dados = tempfile::tempdir().unwrap();
    let fonte = tempfile::tempdir().unwrap();
    let origem = criar_origem(fonte.path(), "qualquer", "Meu Tema", CSS_VALIDO);
    fs::write(origem.join("leia-me.txt"), "não deve ser copiado").unwrap();

    let instalado = instalar_tema_de_pasta(dados.path(), &origem).unwrap();

    assert_eq!(instalado.id, "meu-tema");
    assert_eq!(instalado.origem, OrigemTema::Instalado);
    assert_eq!(instalado.manifesto.nome, "Meu Tema");
    assert_eq!(
        instalado.amostra_claro,
        vec!["#ffffff", "#eeeeee", "#112233"]
    );
    assert_eq!(
        instalado.amostra_escuro,
        vec!["#000000", "#222222", "#ddeeff"]
    );
    let destino = dados.path().join("temas").join("meu-tema");
    assert!(destino.join("manifest.json").is_file());
    assert!(destino.join("theme.css").is_file());
    assert!(!destino.join("leia-me.txt").exists());
    let lista = listar_temas(dados.path()).unwrap();
    assert_eq!(lista.temas.len(), 5);
    assert_eq!(lista.temas[4].id, "meu-tema");
    assert_eq!(css_do_tema(dados.path(), "meu-tema").unwrap(), CSS_VALIDO);
}

#[test]
fn recusa_instalar_sem_manifesto() {
    let dados = tempfile::tempdir().unwrap();
    let fonte = tempfile::tempdir().unwrap();
    let origem = fonte.path().join("sem-manifesto");
    fs::create_dir_all(&origem).unwrap();
    fs::write(origem.join("theme.css"), CSS_VALIDO).unwrap();

    let erro = instalar_tema_de_pasta(dados.path(), &origem).unwrap_err();

    assert_eq!(
        mensagem_tema(erro),
        "A pasta precisa ter manifest.json e theme.css."
    );
    assert!(!dados.path().join("temas").exists());
}

#[test]
fn recusa_instalar_id_de_tema_incluido() {
    let dados = tempfile::tempdir().unwrap();
    let fonte = tempfile::tempdir().unwrap();
    let origem = criar_origem(fonte.path(), "t", "Sálvia", CSS_VALIDO);

    let erro = instalar_tema_de_pasta(dados.path(), &origem).unwrap_err();

    assert_eq!(
        mensagem_tema(erro),
        "O nome \"Sálvia\" é de um tema incluído. Renomeie o tema no manifest.json."
    );
    assert!(!dados.path().join("temas").join("salvia").exists());
}

#[test]
fn recusa_instalar_tema_ja_instalado() {
    let dados = tempfile::tempdir().unwrap();
    let fonte = tempfile::tempdir().unwrap();
    let origem = criar_origem(fonte.path(), "t", "Meu Tema", CSS_VALIDO);
    instalar_tema_de_pasta(dados.path(), &origem).unwrap();

    let erro = instalar_tema_de_pasta(dados.path(), &origem).unwrap_err();

    assert_eq!(
        mensagem_tema(erro),
        "Já existe um tema instalado com o id meu-tema. Remova-o antes de instalar de novo."
    );
}

#[test]
fn recusa_css_com_import() {
    let dados = tempfile::tempdir().unwrap();
    let fonte = tempfile::tempdir().unwrap();
    let css = format!("@IMPORT \"outro.css\";\n{CSS_VALIDO}");
    let origem = criar_origem(fonte.path(), "t", "Com Import", &css);

    let erro = instalar_tema_de_pasta(dados.path(), &origem).unwrap_err();

    assert_eq!(
        mensagem_tema(erro),
        "Temas e trechos não podem usar @import."
    );
    assert!(!dados.path().join("temas").exists());
    assert_eq!(
        validar_css("a { b: c } </STYLE>", 1024).unwrap_err(),
        "O CSS não pode conter </style>."
    );
}

#[test]
fn recusa_css_com_url_remota() {
    for endereco in [
        "https://exemplo.com/a.png",
        "http://exemplo.com/a.png",
        "//exemplo.com/a.png",
    ] {
        for abertura in ["URL(", "url( \"", "url('"] {
            let css = format!("body {{ background: {abertura}{endereco}\"); }}");
            assert_eq!(
                validar_css(&css, 1024).unwrap_err(),
                "Temas e trechos não podem carregar arquivos da internet.",
                "deveria recusar: {css}"
            );
        }
    }
}

#[test]
fn aceita_css_com_url_data() {
    let css = "a { background: url(data:image/png;base64,AAAA); }\nb { background: url(\"imagens/fundo.png\"); }";

    assert_eq!(validar_css(css, 1024), Ok(()));

    let dados = tempfile::tempdir().unwrap();
    let fonte = tempfile::tempdir().unwrap();
    let completo = format!("{CSS_VALIDO}\n{css}\n");
    let origem = criar_origem(fonte.path(), "t", "Com Data", &completo);
    assert!(instalar_tema_de_pasta(dados.path(), &origem).is_ok());
}

#[test]
fn recusa_css_acima_do_limite() {
    let dados = tempfile::tempdir().unwrap();
    let fonte = tempfile::tempdir().unwrap();
    let css = format!("/* {} */", "a".repeat(LIMITE_TEMA_BYTES));
    let origem = criar_origem(fonte.path(), "t", "Gigante", &css);

    let erro = instalar_tema_de_pasta(dados.path(), &origem).unwrap_err();

    assert_eq!(mensagem_tema(erro), "O arquivo passa do limite de 512 KB.");
    assert_eq!(validar_css("1234", 4), Ok(()));
    assert_eq!(
        validar_css("12345", 4).unwrap_err(),
        "O arquivo passa do limite de 0 KB."
    );
}

#[test]
fn pasta_invalida_aparece_em_ignorados() {
    let dados = tempfile::tempdir().unwrap();
    let temas = dados.path().join("temas");
    // Sem manifest.json.
    let sem_manifesto = temas.join("sem-manifesto");
    fs::create_dir_all(&sem_manifesto).unwrap();
    fs::write(sem_manifesto.join("theme.css"), CSS_VALIDO).unwrap();
    // Com modos fora de claro/escuro.
    let modo_errado = criar_origem(&temas, "modo-errado", "Modo Errado", CSS_VALIDO);
    fs::write(
        modo_errado.join("manifest.json"),
        "{\"nome\":\"Modo Errado\",\"modos\":[\"sepia\"]}",
    )
    .unwrap();
    // Com CSS reprovado.
    criar_origem(&temas, "css-ruim", "Css Ruim", "@import url(x.css);");
    // Válida.
    criar_origem(&temas, "bom-tema", "Bom Tema", CSS_VALIDO);

    let lista = listar_temas(dados.path()).unwrap();

    let ids: Vec<&str> = lista.temas.iter().map(|tema| tema.id.as_str()).collect();
    assert_eq!(
        ids,
        vec!["areia", "salvia", "azul-suave", "lavanda", "bom-tema"]
    );
    let pastas: Vec<&str> = lista.ignorados.iter().map(|i| i.pasta.as_str()).collect();
    assert_eq!(pastas, vec!["css-ruim", "modo-errado", "sem-manifesto"]);
    assert!(lista.ignorados.iter().all(|i| !i.motivo.is_empty()));
}

#[test]
fn remover_tema_ativo_volta_para_areia() {
    let dados = tempfile::tempdir().unwrap();
    let fonte = tempfile::tempdir().unwrap();
    let origem = criar_origem(fonte.path(), "t", "Meu Tema", CSS_VALIDO);
    instalar_tema_de_pasta(dados.path(), &origem).unwrap();
    gravar_aparencia(
        dados.path(),
        &Aparencia {
            tema: "meu-tema".to_string(),
            modo: ModoTema::Claro,
            trechos_ativos: Vec::new(),
        },
    )
    .unwrap();

    remover_tema(dados.path(), "meu-tema").unwrap();

    assert!(!dados.path().join("temas").join("meu-tema").exists());
    let aparencia = ler_aparencia(dados.path()).unwrap();
    assert_eq!(aparencia.tema, "areia");
    assert_eq!(aparencia.modo, ModoTema::Claro);
    // Ids que escapariam da pasta de temas são recusados sem apagar nada.
    let erro = remover_tema(dados.path(), "..").unwrap_err();
    assert_eq!(mensagem_tema(erro), "Id de tema inválido.");
    assert!(dados.path().join("temas").exists());
    let erro = remover_tema(dados.path(), "").unwrap_err();
    assert_eq!(mensagem_tema(erro), "Id de tema inválido.");
    assert!(dados.path().join("temas").exists());
}

#[test]
fn recusa_remover_tema_incluido() {
    let dados = tempfile::tempdir().unwrap();

    let erro = remover_tema(dados.path(), "lavanda").unwrap_err();

    assert_eq!(
        mensagem_tema(erro),
        "Temas incluídos não podem ser removidos."
    );
    let erro = remover_tema(dados.path(), "nao-existe").unwrap_err();
    assert_eq!(mensagem_tema(erro), "Tema não encontrado: nao-existe");
}

#[test]
fn salva_tema_do_editor_e_le_de_volta() {
    let dados = tempfile::tempdir().unwrap();
    let novo = tema_do_editor("Meu Tema do Editor");

    let salvo = salvar_tema(dados.path(), &novo, false).unwrap();

    assert_eq!(salvo.id, "meu-tema-do-editor");
    assert_eq!(salvo.origem, OrigemTema::Instalado);
    assert_eq!(salvo.manifesto.autor, "Usuário");
    assert_eq!(salvo.manifesto.versao, "1.0.0");
    assert_eq!(salvo.manifesto.modos, vec!["claro", "escuro"]);
    assert_eq!(salvo.manifesto.descricao, "Criado no editor de tema.");
    assert_eq!(salvo.amostra_claro, vec!["#fafafa", "", "#336699"]);
    let variaveis = variaveis_do_tema(dados.path(), "meu-tema-do-editor").unwrap();
    assert_eq!(variaveis.comuns, novo.comuns);
    assert_eq!(variaveis.claro, novo.claro);
    assert_eq!(variaveis.escuro, novo.escuro);
    let css = css_do_tema(dados.path(), "meu-tema-do-editor").unwrap();
    assert!(css.starts_with(
        "/* Tema Meu Tema do Editor, criado no editor de tema do AI Ecosystem. */\n:root {\n"
    ));
    assert!(css.contains("\n[data-theme=\"light\"] {\n  color-scheme: light;\n"));
    assert!(css.contains("\n[data-theme=\"dark\"] {\n  color-scheme: dark;\n"));
    // Também aparece na lista de temas.
    let lista = listar_temas(dados.path()).unwrap();
    assert!(lista
        .temas
        .iter()
        .any(|tema| tema.id == "meu-tema-do-editor"));
}

#[test]
fn recusa_variavel_nao_editavel() {
    let dados = tempfile::tempdir().unwrap();
    let mut novo = tema_do_editor("Extra");
    novo.comuns.insert("space-1".to_string(), "4px".to_string());

    let erro = salvar_tema(dados.path(), &novo, false).unwrap_err();

    assert_eq!(mensagem_tema(erro), "Variável não editável: --space-1");
    // Uma cor do modo não vale como variável comum, e vice-versa.
    let mut novo = tema_do_editor("Extra");
    novo.claro
        .insert("radius-sm".to_string(), "4px".to_string());
    let erro = salvar_tema(dados.path(), &novo, false).unwrap_err();
    assert_eq!(mensagem_tema(erro), "Variável não editável: --radius-sm");
    assert!(!dados.path().join("temas").exists());
}

#[test]
fn recusa_cor_invalida() {
    let dados = tempfile::tempdir().unwrap();
    for (chave, valor) in [
        ("bg", "azul"),
        ("bg", "#12"),
        ("accent", "#12345g"),
        ("bg", "red; }"),
    ] {
        let mut novo = tema_do_editor("Cor Ruim");
        novo.claro.insert(chave.to_string(), valor.to_string());
        let erro = salvar_tema(dados.path(), &novo, false).unwrap_err();
        assert_eq!(
            mensagem_tema(erro),
            format!("Valor inválido para --{chave}: {valor}")
        );
    }
    let mut novo = tema_do_editor("Raio Ruim");
    novo.comuns
        .insert("radius-sm".to_string(), "33px".to_string());
    let erro = salvar_tema(dados.path(), &novo, false).unwrap_err();
    assert_eq!(mensagem_tema(erro), "Valor inválido para --radius-sm: 33px");
    let mut novo = tema_do_editor("Traco Ruim");
    novo.comuns
        .insert("icon-stroke".to_string(), "3.5".to_string());
    let erro = salvar_tema(dados.path(), &novo, false).unwrap_err();
    assert_eq!(
        mensagem_tema(erro),
        "Valor inválido para --icon-stroke: 3.5"
    );
    assert!(!dados.path().join("temas").exists());
}

#[test]
fn recusa_salvar_sem_sobrescrever_quando_existe() {
    let dados = tempfile::tempdir().unwrap();
    let novo = tema_do_editor("Repetido");
    salvar_tema(dados.path(), &novo, false).unwrap();

    let erro = salvar_tema(dados.path(), &novo, false).unwrap_err();
    assert_eq!(mensagem_tema(erro), "Já existe um tema chamado Repetido.");

    let mut alterado = tema_do_editor("Repetido");
    alterado
        .claro
        .insert("bg".to_string(), "#abcdef".to_string());
    let salvo = salvar_tema(dados.path(), &alterado, true).unwrap();
    assert_eq!(salvo.amostra_claro[0], "#abcdef");
    let variaveis = variaveis_do_tema(dados.path(), "repetido").unwrap();
    assert_eq!(variaveis.claro["bg"], "#abcdef");

    let erro = salvar_tema(dados.path(), &tema_do_editor("Lavanda"), true).unwrap_err();
    assert_eq!(
        mensagem_tema(erro),
        "O nome \"Lavanda\" é de um tema incluído. Escolha outro nome."
    );
}

#[test]
fn exporta_tema_para_pasta() {
    let dados = tempfile::tempdir().unwrap();
    let destino = tempfile::tempdir().unwrap();

    let alvo = exportar_tema(dados.path(), "lavanda", destino.path()).unwrap();

    assert_eq!(alvo, destino.path().join("lavanda"));
    let css = fs::read_to_string(alvo.join("theme.css")).unwrap();
    assert_eq!(css, css_do_tema(dados.path(), "lavanda").unwrap());
    assert!(css.contains("--accent: #6e5ca3;"));
    let manifesto = fs::read_to_string(alvo.join("manifest.json")).unwrap();
    assert!(manifesto.contains("\"nome\": \"Lavanda\""));
    // Exportar de novo para o mesmo destino é recusado; destino inexistente também.
    let erro = exportar_tema(dados.path(), "lavanda", destino.path()).unwrap_err();
    assert!(mensagem_tema(erro).ends_with(" já existe."));
    let erro =
        exportar_tema(dados.path(), "lavanda", &destino.path().join("nao-existe")).unwrap_err();
    assert_eq!(mensagem_tema(erro), "A pasta de destino não existe.");
}

#[test]
fn slug_remove_acentos_e_espacos() {
    assert_eq!(slug_tema("Azul suave"), "azul-suave");
    assert_eq!(slug_tema("Areia (cópia)"), "areia-copia");
    assert_eq!(slug_tema("  "), "");
    assert_eq!(slug_tema("Sálvia"), "salvia");
    assert_eq!(slug_tema("Ação  Çürüpiñã!! 2"), "acao-curupina-2");
    assert_eq!(slug_tema("--a__b--"), "a-b");
}

#[test]
fn aparencia_ativa_cai_para_areia_se_tema_sumiu() {
    let dados = tempfile::tempdir().unwrap();
    let caminho = dados.path().join("aparencia.json");
    let original = "{\"tema\":\"apagado-a-mao\",\"modo\":\"escuro\",\"trechos_ativos\":[]}";
    fs::write(&caminho, original).unwrap();

    let ativa = aparencia_ativa(dados.path()).unwrap();

    assert_eq!(ativa.aparencia.tema, "areia");
    assert_eq!(ativa.aparencia.modo, ModoTema::Escuro);
    assert_eq!(ativa.css_tema, css_do_tema(dados.path(), "areia").unwrap());
    assert!(ativa.trechos.is_empty());
    assert_eq!(fs::read_to_string(&caminho).unwrap(), original);
}

#[test]
fn trecho_invalido_aparece_com_erro_e_fica_fora_do_css() {
    let dados = tempfile::tempdir().unwrap();
    let trechos = dados.path().join("trechos");
    fs::create_dir_all(&trechos).unwrap();
    fs::write(trechos.join("bom.css"), "body { color: red; }").unwrap();
    fs::write(trechos.join("ruim.css"), "@import url(x.css);").unwrap();
    fs::write(trechos.join("anotacao.txt"), "ignorado").unwrap();
    gravar_aparencia(
        dados.path(),
        &Aparencia {
            tema: "areia".to_string(),
            modo: ModoTema::Sistema,
            trechos_ativos: vec!["ruim.css".to_string(), "bom.css".to_string()],
        },
    )
    .unwrap();

    let lista = listar_trechos(dados.path()).unwrap();

    let nomes: Vec<&str> = lista.iter().map(|t| t.nome.as_str()).collect();
    assert_eq!(nomes, vec!["bom.css", "ruim.css"]);
    assert!(lista[0].ativo && lista[0].erro.is_none());
    assert_eq!(lista[0].tamanho_bytes, "body { color: red; }".len() as u64);
    assert!(lista[1].ativo);
    assert_eq!(
        lista[1].erro.as_deref(),
        Some("Temas e trechos não podem usar @import.")
    );
    let ativa = aparencia_ativa(dados.path()).unwrap();
    assert_eq!(ativa.trechos.len(), 1);
    assert_eq!(ativa.trechos[0].nome, "bom.css");
    assert_eq!(ativa.trechos[0].css, "body { color: red; }");
}
