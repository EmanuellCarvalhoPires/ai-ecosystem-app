//! Testes de integração do módulo nativo `ai-ecosystem-notas` (`ModuloNotas`, `FabricaNotas`).

use std::fs;
use std::path::PathBuf;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::Arc;
use std::time::Duration;

use ai_ecosystem_core::compartilhado::ServicosCompartilhados;
use ai_ecosystem_core::contrato::texto_do_resultado;
use ai_ecosystem_core::nativos::{
    ContextoChamadaNativa, ContextoModulo, FabricaModulo, ModuloNativo,
};
use ai_ecosystem_notas::modulo::catalogo;
use ai_ecosystem_notas::propostas::Proposta;
use ai_ecosystem_notas::{AlcaNotas, FabricaNotas, ModuloNotas, MODULO};
use serde_json::{json, Value};
use tempfile::TempDir;

const NOTA: &str = "Projetos/X/Plano.md";
const TEXTO_ORIGINAL: &str = "---\ntags: [plano]\n---\n# Plano\n\nEntrega em março.\n";
const TEXTO_NOVO: &str =
    "---\ntags: [plano]\n---\n# Plano\n\nEntrega em abril: TEXTO-SECRETO-DA-PROPOSTA.\n";

struct AmbienteNotas {
    _dir: TempDir,
    cofre: PathBuf,
    pasta_dados: PathBuf,
    servicos: Arc<ServicosCompartilhados>,
}

impl AmbienteNotas {
    fn novo() -> Self {
        let dir = TempDir::new().expect("tempdir");
        let cofre = dir.path().join("cofre");
        let pasta_dados = dir.path().join("dados");
        fs::create_dir_all(&cofre).expect("criar cofre");
        fs::create_dir_all(&pasta_dados).expect("criar dados");
        let ambiente = Self {
            _dir: dir,
            cofre,
            pasta_dados,
            servicos: ServicosCompartilhados::novo(),
        };
        ambiente.escrever(NOTA, TEXTO_ORIGINAL);
        ambiente
    }

    fn escrever(&self, relativo: &str, conteudo: &str) {
        let destino = self.caminho(relativo);
        if let Some(pai) = destino.parent() {
            fs::create_dir_all(pai).expect("criar pasta pai");
        }
        fs::write(destino, conteudo).expect("escrever nota");
    }

    fn caminho(&self, relativo: &str) -> PathBuf {
        self.cofre
            .join(relativo.replace('/', std::path::MAIN_SEPARATOR_STR))
    }

    fn contexto(&self) -> ContextoModulo {
        ContextoModulo {
            pasta_cofre: self.cofre.clone(),
            pasta_dados: self.pasta_dados.clone(),
            pastas_projeto: Vec::new(),
            limite_resposta: 20_000,
            chave: None,
            aprovacoes: None,
            espera_aprovacao: Duration::from_secs(5),
            servicos: Arc::clone(&self.servicos),
        }
    }

    fn abrir(&self) -> (Arc<AlcaNotas>, Arc<ModuloNotas>) {
        let alca = AlcaNotas::nova();
        let modulo = ModuloNotas::abrir(&self.contexto(), Arc::clone(&alca));
        (alca, modulo)
    }
}

fn contexto_claude() -> ContextoChamadaNativa {
    ContextoChamadaNativa {
        agente: "claude-code".into(),
        sessao: "s1".into(),
        projeto: None,
    }
}

fn eh_erro(resultado: &Value) -> bool {
    resultado["isError"].as_bool().unwrap_or(false)
}

#[test]
fn catalogo_tem_so_a_tool_propor_edicao_nota() {
    let tools = catalogo();
    assert_eq!(tools.len(), 1);
    let tool = &tools[0];
    assert_eq!(tool.id, "propor_edicao_nota");
    assert_eq!(tool.modulo, MODULO);
    assert_eq!(tool.titulo.as_deref(), Some("Propor edição de nota"));
    assert_eq!(tool.categoria, "notas");
    assert_eq!(tool.efeito, "cofre");
    assert_eq!(tool.exposicao, "indice");
    assert_eq!(tool.kind, "tool");
    assert!(tool.substituta.is_none());
    assert!(tool.descricao.contains("NÃO altera a nota"));
    let schema = tool.schema.as_ref().expect("schema");
    assert_eq!(schema["required"], json!(["caminho"]));
    for propriedade in ["caminho", "texto", "motivo", "line_text"] {
        assert_eq!(schema["properties"][propriedade]["type"], "string");
    }
    assert_eq!(schema["properties"]["edits"]["type"], "array");
    assert_eq!(schema["properties"]["frontmatter"]["type"], "object");
    for propriedade in ["line_start", "line_end"] {
        assert_eq!(schema["properties"][propriedade]["type"], "integer");
    }

    let ambiente = AmbienteNotas::novo();
    let (_, modulo) = ambiente.abrir();
    assert_eq!(modulo.modulo(), MODULO);
    assert_eq!(modulo.tools().len(), 1);
    assert!(!modulo.tools_assumidas());
    assert!(!modulo.oculta_tools_do_plugin());
    assert!(!modulo.comparar_na_sombra("propor_edicao_nota"));
}

#[tokio::test]
async fn propor_edicao_registra_a_proposta_e_nao_grava_a_nota() {
    let ambiente = AmbienteNotas::novo();
    let (alca, modulo) = ambiente.abrir();

    let resultado = modulo
        .chamar_com_contexto(
            &contexto_claude(),
            "propor_edicao_nota",
            json!({"caminho": NOTA, "texto": TEXTO_NOVO, "motivo": "Atualiza a data."}),
        )
        .await;
    assert!(!eh_erro(&resultado), "{}", texto_do_resultado(&resultado));

    let propostas = alca.propostas().listar(None);
    assert_eq!(propostas.len(), 1);
    let proposta = &propostas[0];
    assert_eq!(proposta.caminho, NOTA);
    assert_eq!(proposta.texto_proposto, TEXTO_NOVO);
    assert_eq!(proposta.motivo.as_deref(), Some("Atualiza a data."));

    let no_disco = fs::read_to_string(ambiente.caminho(NOTA)).expect("ler nota");
    assert_eq!(no_disco, TEXTO_ORIGINAL);
}

#[tokio::test]
async fn proposta_chama_o_aviso_uma_vez() {
    let ambiente = AmbienteNotas::novo();
    let (alca, modulo) = ambiente.abrir();
    let chamadas = Arc::new(AtomicUsize::new(0));
    let contador = Arc::clone(&chamadas);
    alca.propostas()
        .definir_aviso(Arc::new(move |_: &Proposta| {
            contador.fetch_add(1, Ordering::SeqCst);
        }));

    let resultado = modulo
        .chamar_com_contexto(
            &contexto_claude(),
            "propor_edicao_nota",
            json!({"caminho": NOTA, "texto": TEXTO_NOVO}),
        )
        .await;
    assert!(!eh_erro(&resultado), "{}", texto_do_resultado(&resultado));
    assert_eq!(chamadas.load(Ordering::SeqCst), 1);
}

#[tokio::test]
async fn origem_vem_do_agente_claude_code() {
    let ambiente = AmbienteNotas::novo();
    let (alca, modulo) = ambiente.abrir();

    modulo
        .chamar_com_contexto(
            &contexto_claude(),
            "propor_edicao_nota",
            json!({"caminho": NOTA, "texto": TEXTO_NOVO}),
        )
        .await;
    assert_eq!(alca.propostas().listar(None)[0].origem, "Claude Code");

    // Sem contexto, a origem é genérica.
    let resultado = modulo
        .chamar(
            "propor_edicao_nota",
            json!({"caminho": NOTA, "texto": "outro texto\n"}),
        )
        .await;
    assert!(!eh_erro(&resultado), "{}", texto_do_resultado(&resultado));
    assert_eq!(alca.propostas().listar(None)[0].origem, "IA");

    // Antigravity e Gemini viram "Antigravity"; outros agentes ficam com o próprio nome.
    for (agente, esperado) in [
        ("antigravity", "Antigravity"),
        ("Gemini-CLI", "Antigravity"),
        ("Claude Desktop", "Claude Code"),
        ("codex", "codex"),
    ] {
        let ctx = ContextoChamadaNativa {
            agente: agente.into(),
            sessao: "s2".into(),
            projeto: None,
        };
        let resultado = modulo
            .chamar_com_contexto(
                &ctx,
                "propor_edicao_nota",
                json!({"caminho": NOTA, "texto": format!("texto de {agente}\n")}),
            )
            .await;
        assert!(!eh_erro(&resultado), "{}", texto_do_resultado(&resultado));
        assert_eq!(alca.propostas().listar(None)[0].origem, esperado);
    }
}

#[tokio::test]
async fn texto_igual_devolve_erro_sem_proposta() {
    let ambiente = AmbienteNotas::novo();
    let (alca, modulo) = ambiente.abrir();

    let resultado = modulo
        .chamar_com_contexto(
            &contexto_claude(),
            "propor_edicao_nota",
            json!({"caminho": NOTA, "texto": TEXTO_ORIGINAL}),
        )
        .await;
    assert!(eh_erro(&resultado));
    let texto = texto_do_resultado(&resultado);
    assert!(texto.starts_with("Error: "), "{texto}");
    assert!(texto.contains("Nada a propor"), "{texto}");
    assert_eq!(alca.propostas().total(), 0);
}

#[tokio::test]
async fn nota_inexistente_devolve_erro() {
    let ambiente = AmbienteNotas::novo();
    let (alca, modulo) = ambiente.abrir();

    let resultado = modulo
        .chamar_com_contexto(
            &contexto_claude(),
            "propor_edicao_nota",
            json!({"caminho": "Projetos/X/Inexistente.md", "texto": TEXTO_NOVO}),
        )
        .await;
    assert!(eh_erro(&resultado));
    let texto = texto_do_resultado(&resultado);
    assert!(texto.starts_with("Error: "), "{texto}");
    assert!(texto.contains("não existe"), "{texto}");
    assert_eq!(alca.propostas().total(), 0);
    assert!(!ambiente.caminho("Projetos/X/Inexistente.md").exists());
}

#[tokio::test]
async fn argumentos_ausentes_dao_erro_claro() {
    let ambiente = AmbienteNotas::novo();
    let (alca, modulo) = ambiente.abrir();
    let ctx = contexto_claude();

    let sem_caminho = modulo
        .chamar_com_contexto(&ctx, "propor_edicao_nota", json!({"texto": TEXTO_NOVO}))
        .await;
    assert!(eh_erro(&sem_caminho));
    let texto = texto_do_resultado(&sem_caminho);
    assert!(texto.contains("`caminho`"), "{texto}");
    assert!(texto.contains("Exemplo de chamada"), "{texto}");

    let sem_texto = modulo
        .chamar_com_contexto(&ctx, "propor_edicao_nota", json!({"caminho": NOTA}))
        .await;
    assert!(eh_erro(&sem_texto));
    let texto = texto_do_resultado(&sem_texto);
    assert!(texto.contains("`texto`"), "{texto}");
    assert!(texto.contains("Exemplo de chamada"), "{texto}");

    let texto_numero = modulo
        .chamar_com_contexto(
            &ctx,
            "propor_edicao_nota",
            json!({"caminho": NOTA, "texto": 42}),
        )
        .await;
    assert!(eh_erro(&texto_numero));
    assert!(texto_do_resultado(&texto_numero).contains("`texto`"));

    let desconhecida = modulo
        .chamar_com_contexto(&ctx, "outra_tool", json!({}))
        .await;
    assert!(eh_erro(&desconhecida));
    assert_eq!(
        texto_do_resultado(&desconhecida),
        "Error: tool desconhecida no módulo de notas: outra_tool"
    );

    assert_eq!(alca.propostas().total(), 0);
}

#[tokio::test]
async fn resposta_de_sucesso_nao_traz_o_texto() {
    let ambiente = AmbienteNotas::novo();
    let (alca, modulo) = ambiente.abrir();

    let resultado = modulo
        .chamar_com_contexto(
            &contexto_claude(),
            "propor_edicao_nota",
            json!({"caminho": NOTA, "texto": TEXTO_NOVO}),
        )
        .await;
    assert!(!eh_erro(&resultado));
    let texto = texto_do_resultado(&resultado);
    let id = alca.propostas().listar(None)[0].id.clone();
    assert!(
        texto.starts_with("Proposta registrada para \"Projetos/X/Plano.md\""),
        "{texto}"
    );
    assert!(texto.contains(&format!("(id {id})")), "{texto}");
    assert!(!texto.contains("TEXTO-SECRETO-DA-PROPOSTA"), "{texto}");
    assert!(!texto.contains("Entrega em março"), "{texto}");
    assert!(!texto.contains("Entrega em abril"), "{texto}");
}

#[tokio::test]
async fn estado_conta_pendentes() {
    let ambiente = AmbienteNotas::novo();
    ambiente.escrever("Outra.md", "# Outra\n");
    let (_, modulo) = ambiente.abrir();
    assert_eq!(
        modulo.estado(),
        json!({"propostas_pendentes": 0, "tools": 1})
    );

    let ctx = contexto_claude();
    modulo
        .chamar_com_contexto(
            &ctx,
            "propor_edicao_nota",
            json!({"caminho": NOTA, "texto": TEXTO_NOVO}),
        )
        .await;
    modulo
        .chamar_com_contexto(
            &ctx,
            "propor_edicao_nota",
            json!({"caminho": "Outra.md", "texto": "# Outra nova\n"}),
        )
        .await;
    // Uma nova proposta para a mesma nota substitui a anterior.
    modulo
        .chamar_com_contexto(
            &ctx,
            "propor_edicao_nota",
            json!({"caminho": NOTA, "texto": "# Plano reescrito\n"}),
        )
        .await;
    assert_eq!(
        modulo.estado(),
        json!({"propostas_pendentes": 2, "tools": 1})
    );
}

#[tokio::test]
async fn fabrica_abre_o_modulo_com_a_alca() {
    let ambiente = AmbienteNotas::novo();
    let alca = AlcaNotas::nova();
    let fabrica = FabricaNotas {
        alca: Arc::clone(&alca),
    };
    assert_eq!(fabrica.modulo(), MODULO);

    let modulo = fabrica.abrir(&ambiente.contexto()).expect("abrir módulo");
    assert_eq!(modulo.modulo(), MODULO);

    let resultado = modulo
        .chamar_com_contexto(
            &contexto_claude(),
            "propor_edicao_nota",
            json!({"caminho": NOTA, "texto": TEXTO_NOVO}),
        )
        .await;
    assert!(!eh_erro(&resultado), "{}", texto_do_resultado(&resultado));
    // A proposta fica na alça que a fábrica recebeu.
    assert_eq!(alca.propostas().total(), 1);

    // Um novo destravar abre outro módulo com a mesma alça e vê as mesmas propostas.
    let reaberto = fabrica.abrir(&ambiente.contexto()).expect("reabrir módulo");
    assert_eq!(reaberto.estado()["propostas_pendentes"], 1);
    fabrica.fechar();
    assert_eq!(alca.propostas().total(), 1);
}

// --- AIE-45: edição parcial (trechos, intervalo de linhas e frontmatter) ---

const NOTA_LONGA: &str = "Projetos/X/Longa.md";
const TEXTO_LONGO: &str = "---\n# comentário do topo\ntags: [plano] # tags do plano\nstatus: rascunho\nprazo: 2026-11-30\n---\n# Plano\n\nEntrega em março.\nResponsável: Ana.\nResponsável: Ana.\nFim.\n";

async fn propor(modulo: &ModuloNotas, args: Value) -> Value {
    modulo
        .chamar_com_contexto(&contexto_claude(), "propor_edicao_nota", args)
        .await
}

fn proposta_de(alca: &AlcaNotas, caminho: &str) -> String {
    alca.propostas().listar(Some(caminho))[0]
        .texto_proposto
        .clone()
}

#[tokio::test]
async fn edicao_parcial_troca_um_trecho_e_resposta_continua_enxuta() {
    let ambiente = AmbienteNotas::novo();
    ambiente.escrever(NOTA_LONGA, TEXTO_LONGO);
    let (alca, modulo) = ambiente.abrir();

    let resultado = propor(
        &modulo,
        json!({"caminho": NOTA_LONGA, "edits": [{"target": "Entrega em março.", "replacement": "Entrega em abril."}]}),
    )
    .await;
    assert!(!eh_erro(&resultado), "{}", texto_do_resultado(&resultado));
    let texto = texto_do_resultado(&resultado);
    assert!(texto.starts_with("Proposta registrada para"), "{texto}");
    assert!(!texto.contains("abril"), "{texto}");
    assert!(texto.contains("não fique consultando"), "{texto}");
    assert_eq!(
        proposta_de(&alca, NOTA_LONGA),
        TEXTO_LONGO.replace("Entrega em março.", "Entrega em abril.")
    );
    // A nota no disco não muda.
    assert_eq!(
        fs::read_to_string(ambiente.caminho(NOTA_LONGA)).unwrap(),
        TEXTO_LONGO
    );
}

#[tokio::test]
async fn edicao_parcial_aplica_varios_trechos_em_ordem() {
    let ambiente = AmbienteNotas::novo();
    ambiente.escrever(NOTA_LONGA, TEXTO_LONGO);
    let (alca, modulo) = ambiente.abrir();

    let resultado = propor(
        &modulo,
        json!({"caminho": NOTA_LONGA, "edits": [
            {"target": "# Plano\n", "replacement": "# Plano revisado\n"},
            {"target": "Fim.", "replacement": "Fim do plano."},
            // Aliases em português também valem.
            {"alvo": "Entrega em março.", "substituicao": ""}
        ]}),
    )
    .await;
    assert!(!eh_erro(&resultado), "{}", texto_do_resultado(&resultado));
    let esperado = TEXTO_LONGO
        .replace("# Plano\n", "# Plano revisado\n")
        .replace("Fim.", "Fim do plano.")
        .replace("Entrega em março.", "");
    assert_eq!(proposta_de(&alca, NOTA_LONGA), esperado);
}

#[tokio::test]
async fn edicao_parcial_falha_com_alvo_ausente_ou_ambiguo() {
    let ambiente = AmbienteNotas::novo();
    ambiente.escrever(NOTA_LONGA, TEXTO_LONGO);
    let (alca, modulo) = ambiente.abrir();

    let ausente = propor(
        &modulo,
        json!({"caminho": NOTA_LONGA, "edits": [
            {"target": "Fim.", "replacement": "Fim!"},
            {"target": "Entrega em maio.", "replacement": "x"}
        ]}),
    )
    .await;
    assert!(eh_erro(&ausente));
    let texto = texto_do_resultado(&ausente);
    assert!(texto.contains("edits[1]"), "{texto}");
    assert!(texto.contains("não existe na nota"), "{texto}");

    let ambiguo = propor(
        &modulo,
        json!({"caminho": NOTA_LONGA, "edits": [{"target": "Responsável: Ana.", "replacement": "Responsável: Bia."}]}),
    )
    .await;
    assert!(eh_erro(&ambiguo));
    let texto = texto_do_resultado(&ambiguo);
    assert!(texto.contains("aparece 2 vezes"), "{texto}");

    let vazio = propor(
        &modulo,
        json!({"caminho": NOTA_LONGA, "edits": [{"target": "", "replacement": "x"}]}),
    )
    .await;
    assert!(eh_erro(&vazio));

    // Nenhuma das tentativas registrou proposta (nem parcial).
    assert_eq!(alca.propostas().total(), 0);
}

#[tokio::test]
async fn edicao_parcial_por_intervalo_de_linhas() {
    let ambiente = AmbienteNotas::novo();
    ambiente.escrever(NOTA_LONGA, TEXTO_LONGO);
    let (alca, modulo) = ambiente.abrir();

    // Linhas 10 e 11: as duas "Responsável: Ana.".
    let resultado = propor(
        &modulo,
        json!({"caminho": NOTA_LONGA, "line_start": 10, "line_end": 11, "line_text": "Responsáveis: Ana e Bia."}),
    )
    .await;
    assert!(!eh_erro(&resultado), "{}", texto_do_resultado(&resultado));
    assert_eq!(
        proposta_de(&alca, NOTA_LONGA),
        TEXTO_LONGO.replace(
            "Responsável: Ana.\nResponsável: Ana.\n",
            "Responsáveis: Ana e Bia.\n"
        )
    );
    let id = alca.propostas().listar(None)[0].id.clone();
    assert!(alca.propostas().descartar(&id));

    // Texto vazio apaga a linha; line_end padrão = line_start.
    let apaga = propor(
        &modulo,
        json!({"caminho": NOTA_LONGA, "line_start": 12, "line_text": ""}),
    )
    .await;
    assert!(!eh_erro(&apaga), "{}", texto_do_resultado(&apaga));
    assert_eq!(
        proposta_de(&alca, NOTA_LONGA),
        TEXTO_LONGO.replace("Fim.\n", "")
    );

    // Fora da nota, intervalo invertido ou sem texto: erro claro.
    let fora = propor(
        &modulo,
        json!({"caminho": NOTA_LONGA, "line_start": 99, "line_text": "x"}),
    )
    .await;
    assert!(eh_erro(&fora));
    // Há uma proposta pendente (a de apagar a linha 12): as linhas contam sobre o texto dela.
    assert!(texto_do_resultado(&fora).contains("11 linha(s)"));
    let invertido = propor(
        &modulo,
        json!({"caminho": NOTA_LONGA, "line_start": 5, "line_end": 3, "line_text": "x"}),
    )
    .await;
    assert!(eh_erro(&invertido));
    let sem_texto = propor(&modulo, json!({"caminho": NOTA_LONGA, "line_start": 5})).await;
    assert!(eh_erro(&sem_texto));
    assert!(texto_do_resultado(&sem_texto).contains("line_text"));
    let zero = propor(
        &modulo,
        json!({"caminho": NOTA_LONGA, "line_start": 0, "line_text": "x"}),
    )
    .await;
    assert!(eh_erro(&zero));
}

#[tokio::test]
async fn edicao_parcial_preserva_bom_e_crlf() {
    let ambiente = AmbienteNotas::novo();
    let crlf = format!("\u{feff}{}", TEXTO_LONGO.replace('\n', "\r\n"));
    ambiente.escrever(NOTA_LONGA, &crlf);
    let (alca, modulo) = ambiente.abrir();

    // O alvo pode vir com \r\n: é normalizado como o texto da nota.
    let resultado = propor(
        &modulo,
        json!({"caminho": NOTA_LONGA,
               "edits": [{"target": "# Plano\r\n\r\nEntrega em março.", "replacement": "# Plano\r\n\r\nEntrega em abril."}],
               "frontmatter": {"set": {"status": "feito"}}}),
    )
    .await;
    assert!(!eh_erro(&resultado), "{}", texto_do_resultado(&resultado));
    let proposta = alca.propostas().listar(None)[0].clone();
    // A proposta guarda o texto normalizado (sem BOM, com \n), como o modo de texto completo;
    // o BOM e o CRLF do arquivo voltam na gravação pelo editor.
    assert_eq!(
        proposta.texto_proposto,
        TEXTO_LONGO
            .replace("Entrega em março.", "Entrega em abril.")
            .replace("status: rascunho", "status: feito")
    );
    let nota = ai_ecosystem_notas::nota::ler_nota(&ambiente.cofre, NOTA_LONGA).unwrap();
    assert!(nota.bom);
    assert_eq!(proposta.versao_base, nota.versao);
    assert_eq!(
        fs::read_to_string(ambiente.caminho(NOTA_LONGA)).unwrap(),
        crlf
    );
}

#[tokio::test]
async fn frontmatter_set_remove_rename_preserva_comentarios_e_corpo() {
    let ambiente = AmbienteNotas::novo();
    ambiente.escrever(NOTA_LONGA, TEXTO_LONGO);
    let (alca, modulo) = ambiente.abrir();

    let resultado = propor(
        &modulo,
        json!({"caminho": NOTA_LONGA, "frontmatter": {
            "rename": {"prazo": "entrega"},
            "set": {"status": "feito", "prioridade": 2, "revisores": ["Ana", "Bia"]},
            "remove": ["tags"]
        }}),
    )
    .await;
    assert!(!eh_erro(&resultado), "{}", texto_do_resultado(&resultado));
    let proposto = proposta_de(&alca, NOTA_LONGA);
    assert!(
        proposto.starts_with("---\n# comentário do topo\n"),
        "{proposto}"
    );
    assert!(!proposto.contains("tags:"), "{proposto}");
    assert!(proposto.contains("status: feito\n"), "{proposto}");
    assert!(proposto.contains("entrega: 2026-11-30\n"), "{proposto}");
    assert!(!proposto.contains("prazo:"), "{proposto}");
    assert!(proposto.contains("prioridade: 2\n"), "{proposto}");
    assert!(proposto.contains("revisores:"), "{proposto}");
    // O corpo sai idêntico.
    let corpo = &TEXTO_LONGO[TEXTO_LONGO.find("# Plano").unwrap()..];
    assert!(proposto.ends_with(corpo), "{proposto}");

    let props = ai_ecosystem_notas::propriedades::ler_propriedades(&proposto);
    assert!(props.valida);
    let mut chaves: Vec<&str> = props.itens.iter().map(|p| p.chave.as_str()).collect();
    chaves.sort_unstable();
    assert_eq!(
        chaves,
        ["entrega", "prioridade", "revisores", "status"],
        "{proposto}"
    );
}

#[tokio::test]
async fn frontmatter_mantem_comentarios_das_outras_linhas() {
    let ambiente = AmbienteNotas::novo();
    ambiente.escrever(NOTA_LONGA, TEXTO_LONGO);
    let (alca, modulo) = ambiente.abrir();

    let resultado = propor(
        &modulo,
        json!({"caminho": NOTA_LONGA, "frontmatter": {"set": {"status": "feito"}}}),
    )
    .await;
    assert!(!eh_erro(&resultado), "{}", texto_do_resultado(&resultado));
    // Só a linha da chave muda: comentários YAML e o resto ficam idênticos.
    assert_eq!(
        proposta_de(&alca, NOTA_LONGA),
        TEXTO_LONGO.replace("status: rascunho", "status: feito")
    );
}

#[tokio::test]
async fn frontmatter_valida_as_operacoes() {
    let ambiente = AmbienteNotas::novo();
    ambiente.escrever(NOTA_LONGA, TEXTO_LONGO);
    let (alca, modulo) = ambiente.abrir();

    let remover_inexistente = propor(
        &modulo,
        json!({"caminho": NOTA_LONGA, "frontmatter": {"remove": ["nao_existe"]}}),
    )
    .await;
    assert!(eh_erro(&remover_inexistente));
    assert!(texto_do_resultado(&remover_inexistente).contains("nao_existe"));

    let renomear_para_existente = propor(
        &modulo,
        json!({"caminho": NOTA_LONGA, "frontmatter": {"rename": {"prazo": "status"}}}),
    )
    .await;
    assert!(eh_erro(&renomear_para_existente));
    assert!(texto_do_resultado(&renomear_para_existente).contains("já existe"));

    let chave_invalida = propor(
        &modulo,
        json!({"caminho": NOTA_LONGA, "frontmatter": {"set": {"a: b": 1}}}),
    )
    .await;
    assert!(eh_erro(&chave_invalida));

    let operacao_desconhecida = propor(
        &modulo,
        json!({"caminho": NOTA_LONGA, "frontmatter": {"delete": ["tags"]}}),
    )
    .await;
    assert!(eh_erro(&operacao_desconhecida));
    assert!(texto_do_resultado(&operacao_desconhecida).contains("frontmatter.delete"));

    let sem_mudanca = propor(
        &modulo,
        json!({"caminho": NOTA_LONGA, "frontmatter": {"set": {"status": "rascunho"}}}),
    )
    .await;
    assert!(eh_erro(&sem_mudanca));
    assert!(texto_do_resultado(&sem_mudanca).contains("Nada a propor"));

    assert_eq!(alca.propostas().total(), 0);
}

#[tokio::test]
async fn frontmatter_cria_bloco_quando_a_nota_nao_tem() {
    let ambiente = AmbienteNotas::novo();
    ambiente.escrever("Simples.md", "# Simples\n\nCorpo.\n");
    let (alca, modulo) = ambiente.abrir();

    let resultado = propor(
        &modulo,
        json!({"caminho": "Simples.md", "frontmatter": {"set": {"status": "novo"}}}),
    )
    .await;
    assert!(!eh_erro(&resultado), "{}", texto_do_resultado(&resultado));
    assert_eq!(
        proposta_de(&alca, "Simples.md"),
        "---\nstatus: novo\n---\n# Simples\n\nCorpo.\n"
    );
}

#[tokio::test]
async fn texto_e_edicao_parcial_juntos_ou_vazios_dao_erro() {
    let ambiente = AmbienteNotas::novo();
    let (alca, modulo) = ambiente.abrir();

    let juntos = propor(
        &modulo,
        json!({"caminho": NOTA, "texto": TEXTO_NOVO, "edits": [{"target": "março", "replacement": "abril"}]}),
    )
    .await;
    assert!(eh_erro(&juntos));
    assert!(texto_do_resultado(&juntos).contains("não os dois"));

    let edits_vazio = propor(&modulo, json!({"caminho": NOTA, "edits": []})).await;
    assert!(eh_erro(&edits_vazio));
    assert!(texto_do_resultado(&edits_vazio).contains("Exemplo de chamada"));

    let edits_sem_replacement = propor(
        &modulo,
        json!({"caminho": NOTA, "edits": [{"target": "x"}]}),
    )
    .await;
    assert!(eh_erro(&edits_sem_replacement));
    assert!(texto_do_resultado(&edits_sem_replacement).contains("replacement"));

    assert_eq!(alca.propostas().total(), 0);
}

#[tokio::test]
async fn edicoes_parciais_se_somam_e_texto_completo_substitui() {
    let ambiente = AmbienteNotas::novo();
    ambiente.escrever(NOTA_LONGA, TEXTO_LONGO);
    let (alca, modulo) = ambiente.abrir();

    let primeira = propor(
        &modulo,
        json!({"caminho": NOTA_LONGA, "edits": [{"target": "Entrega em março.", "replacement": "Entrega em abril."}]}),
    )
    .await;
    assert!(!texto_do_resultado(&primeira).contains("somada"));
    let segunda = propor(
        &modulo,
        json!({"caminho": NOTA_LONGA, "frontmatter": {"set": {"status": "feito"}}}),
    )
    .await;
    assert!(!eh_erro(&segunda), "{}", texto_do_resultado(&segunda));
    assert!(texto_do_resultado(&segunda).contains("somada à proposta pendente"));
    assert_eq!(alca.propostas().total(), 1);
    assert_eq!(
        proposta_de(&alca, NOTA_LONGA),
        TEXTO_LONGO
            .replace("Entrega em março.", "Entrega em abril.")
            .replace("status: rascunho", "status: feito")
    );

    // O modo de texto completo continua substituindo a proposta pendente.
    let completo = propor(
        &modulo,
        json!({"caminho": NOTA_LONGA, "texto": "# Reescrita\n"}),
    )
    .await;
    assert!(!eh_erro(&completo));
    assert_eq!(alca.propostas().total(), 1);
    assert_eq!(proposta_de(&alca, NOTA_LONGA), "# Reescrita\n");

    // Se a nota mudou no disco, o patch parte da nota nova, não da proposta antiga.
    let mudada = TEXTO_LONGO.replace("Fim.", "Fim da nota.");
    ambiente.escrever(NOTA_LONGA, &mudada);
    let depois_de_mudar = propor(
        &modulo,
        json!({"caminho": NOTA_LONGA, "edits": [{"target": "Fim da nota.", "replacement": "Fim!"}]}),
    )
    .await;
    assert!(
        !eh_erro(&depois_de_mudar),
        "{}",
        texto_do_resultado(&depois_de_mudar)
    );
    assert!(!texto_do_resultado(&depois_de_mudar).contains("somada"));
    assert_eq!(
        proposta_de(&alca, NOTA_LONGA),
        mudada.replace("Fim da nota.", "Fim!")
    );
}
