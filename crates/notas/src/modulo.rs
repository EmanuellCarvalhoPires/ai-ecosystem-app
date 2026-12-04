//! Módulo nativo `ai-ecosystem-notas` (`ModuloNativo`): a tool `propor_edicao_nota`, que guarda
//! propostas de edição em memória para o usuário decidir no editor do app. A tool nunca grava a nota.
//! A nota nova chega inteira (`texto`) ou como edição parcial (`edits`, intervalo de linhas e
//! `frontmatter`; ver `patch`), aplicada em memória para gerar a mesma proposta.

use std::sync::Arc;

use ai_ecosystem_core::catalogo::ToolCatalogo;
use ai_ecosystem_core::contrato::resultado_texto;
use ai_ecosystem_core::mcp::Futuro;
use ai_ecosystem_core::nativos::{ContextoChamadaNativa, ContextoModulo, ModuloNativo};
use serde::Deserialize;
use serde_json::{json, Value};

use crate::alca::AlcaNotas;
use crate::patch::AlteracaoParcial;
use crate::MODULO;

const TOOLS_JSON: &str = include_str!("tools.json");

/// Id da única tool do módulo.
const TOOL_PROPOR_EDICAO: &str = "propor_edicao_nota";

/// Exemplo de chamada mostrado quando falta um argumento.
const EXEMPLO_CHAMADA: &str = r#"{"caminho": "Projetos/X/Plano.md", "texto": "---\ntags: []\n---\n# Plano\n...", "motivo": "Corrige a data da entrega."}"#;

/// Exemplo de chamada com edição parcial, mostrado quando os argumentos dela estão errados.
const EXEMPLO_PARCIAL: &str = r#"{"caminho": "Projetos/X/Plano.md", "edits": [{"target": "Entrega em março.", "replacement": "Entrega em abril."}], "frontmatter": {"set": {"status": "feito"}}}"#;

#[derive(Deserialize)]
struct ToolExportada {
    id: String,
    modulo: String,
    titulo: Option<String>,
    resumo: String,
    descricao: String,
    categoria: String,
    efeito: String,
    exposicao: String,
    kind: String,
    schema: Option<Value>,
}

/// Carrega o catálogo das tools do módulo de notas a partir de `tools.json`.
pub fn catalogo() -> Vec<ToolCatalogo> {
    let exportadas: Vec<ToolExportada> =
        serde_json::from_str(TOOLS_JSON).expect("tools.json embutido deve ser um JSON válido");

    exportadas
        .into_iter()
        .map(|item| ToolCatalogo {
            id: item.id,
            modulo: item.modulo,
            titulo: item.titulo,
            resumo: item.resumo,
            descricao: item.descricao,
            categoria: item.categoria,
            efeito: item.efeito,
            exposicao: item.exposicao,
            kind: item.kind,
            schema: item.schema,
            substituta: None,
        })
        .collect()
}

/// Nome amigável de quem propõe, a partir do agente que chamou a tool.
fn origem_do_agente(agente: &str) -> String {
    let limpo = agente.trim();
    if limpo.is_empty() {
        return "IA".to_string();
    }
    let minusculo = limpo.to_lowercase();
    if minusculo.contains("claude") {
        return "Claude Code".to_string();
    }
    if minusculo.contains("antigravity") || minusculo.contains("gemini") {
        return "Antigravity".to_string();
    }
    limpo.to_string()
}

/// Lê um argumento de texto obrigatório; em falta, devolve a mensagem de erro para a IA.
fn argumento_obrigatorio(args: &Value, nome: &str) -> Result<String, String> {
    match args.get(nome) {
        Some(Value::String(valor)) => Ok(valor.clone()),
        Some(_) => Err(format!(
            "o argumento `{nome}` precisa ser texto. Exemplo de chamada: {EXEMPLO_CHAMADA}"
        )),
        None => Err(format!(
            "falta o argumento `{nome}`. Envie `caminho` e `texto` (nota inteira) ou a edição parcial (`edits`, `line_start`/`line_end`/`line_text`, `frontmatter`); `motivo` é opcional. Exemplo de chamada: {EXEMPLO_CHAMADA} ou {EXEMPLO_PARCIAL}"
        )),
    }
}

/// Módulo nativo de notas (`ai-ecosystem-notas`), que só existe no app.
pub struct ModuloNotas {
    ctx: ContextoModulo,
    alca: Arc<AlcaNotas>,
}

impl ModuloNotas {
    /// Abre o módulo com o contexto do núcleo e a alça compartilhada com os comandos do app.
    pub fn abrir(ctx: &ContextoModulo, alca: Arc<AlcaNotas>) -> Arc<ModuloNotas> {
        Arc::new(ModuloNotas {
            ctx: ctx.clone(),
            alca,
        })
    }

    async fn executar(&self, agente: &str, tool: &str, args: Value) -> Value {
        if tool != TOOL_PROPOR_EDICAO {
            return resultado_texto(
                format!("Error: tool desconhecida no módulo de notas: {tool}"),
                true,
            );
        }

        let caminho = match argumento_obrigatorio(&args, "caminho") {
            Ok(valor) => valor,
            Err(msg) => return resultado_texto(format!("Error: {msg}"), true),
        };
        let parcial = match AlteracaoParcial::de_argumentos(&args) {
            Ok(parcial) => parcial,
            Err(msg) => {
                return resultado_texto(
                    format!("Error: {msg} Exemplo de chamada: {EXEMPLO_PARCIAL}"),
                    true,
                )
            }
        };
        let tem_texto = args.get("texto").is_some_and(|v| !v.is_null());
        let modo = match (parcial, tem_texto) {
            (Some(_), true) => {
                return resultado_texto(
                    "Error: envie `texto` (nota inteira) OU a edição parcial (`edits`, `line_start`/`line_end`/`line_text`, `frontmatter`), não os dois.".to_string(),
                    true,
                )
            }
            (Some(parcial), false) => Modo::Parcial(parcial),
            (None, _) => match argumento_obrigatorio(&args, "texto") {
                Ok(texto) => Modo::TextoCompleto(texto),
                Err(msg) => return resultado_texto(format!("Error: {msg}"), true),
            },
        };
        let motivo = args
            .get("motivo")
            .and_then(Value::as_str)
            .map(str::to_string);
        let origem = origem_do_agente(agente);

        let propostas = self.alca.propostas();
        let cofre = self.ctx.pasta_cofre.clone();
        let registrado = tokio::task::spawn_blocking(move || match modo {
            Modo::TextoCompleto(texto) => propostas
                .adicionar(&cofre, &caminho, &texto, &origem, motivo.as_deref())
                .map(|proposta| (proposta, false)),
            Modo::Parcial(parcial) => {
                propostas.adicionar_parcial(&cofre, &caminho, &parcial, &origem, motivo.as_deref())
            }
        })
        .await;

        match registrado {
            Ok(Ok((proposta, somada))) => resultado_texto(
                format!(
                    "Proposta registrada para \"{caminho}\" (id {id}){somada}. O usuário vai ver a diferença no editor do app e decidir; a nota só muda se ele aceitar. Esta tool não informa a decisão: não fique consultando, continue o trabalho.",
                    caminho = proposta.caminho,
                    id = proposta.id,
                    somada = if somada {
                        ", somada à proposta pendente desta nota"
                    } else {
                        ""
                    },
                ),
                false,
            ),
            Ok(Err(erro)) => resultado_texto(format!("Error: {erro}"), true),
            Err(erro) => resultado_texto(
                format!("Error: falha interna ao registrar a proposta: {erro}"),
                true,
            ),
        }
    }
}

/// Como a nota nova chega: texto completo (modo original) ou edição parcial (AIE-45).
enum Modo {
    TextoCompleto(String),
    Parcial(AlteracaoParcial),
}

impl ModuloNativo for ModuloNotas {
    fn modulo(&self) -> &str {
        MODULO
    }

    fn tools(&self) -> Vec<ToolCatalogo> {
        catalogo()
    }

    fn chamar<'a>(&'a self, tool: &'a str, args: Value) -> Futuro<'a, Value> {
        Box::pin(async move { self.executar("", tool, args).await })
    }

    fn chamar_com_contexto<'a>(
        &'a self,
        ctx: &'a ContextoChamadaNativa,
        tool: &'a str,
        args: Value,
    ) -> Futuro<'a, Value> {
        Box::pin(async move { self.executar(&ctx.agente, tool, args).await })
    }

    fn estado(&self) -> Value {
        json!({
            "propostas_pendentes": self.alca.propostas().total(),
            "tools": 1,
        })
    }

    fn tools_assumidas(&self) -> bool {
        false
    }

    fn oculta_tools_do_plugin(&self) -> bool {
        false
    }

    fn comparar_na_sombra(&self, tool: &str) -> bool {
        let _ = tool;
        false
    }
}
