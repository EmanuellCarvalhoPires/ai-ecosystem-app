//! Módulo nativo de notificações e pedidos de aprovação no app (AIE-235).
//!
//! Substitui o antigo plugin `telegram-ai-gateway` por duas tools nativas:
//! - `app_notificar`: exibe um aviso/toast dentro do app e, quando a janela não está em foco
//!   (ou está minimizada), envia uma notificação nativa do Windows — sem nenhuma chamada externa.
//! - `app_pedir_aprovacao`: coloca um pedido explícito de decisão na fila nativa de Aprovações
//!   do app e aguarda a resposta do usuário (aprovar ou recusar).

use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use chrono::Utc;
use serde::Serialize;
use serde_json::{json, Value};

use crate::catalogo::ToolCatalogo;
use crate::contrato::resultado_texto;
use crate::erros::Resultado;
use crate::mcp::Futuro;
use crate::nativos::{ContextoChamadaNativa, ContextoModulo, FabricaModulo, ModuloNativo};
use crate::porteiro::{Aprovacoes, DecisaoAprovacao, PedidoAprovacao};

/// Id do módulo nativo de notificações do app.
pub const MODULO: &str = "ai-ecosystem-notificacoes";

/// Tool para exibir um aviso/notificação nativa no app.
pub const TOOL_NOTIFICAR: &str = "app_notificar";

/// Tool para pedir uma decisão explícita do usuário na fila de Aprovações do app.
pub const TOOL_PEDIR_APROVACAO: &str = "app_pedir_aprovacao";

/// Tempo mínimo de espera em `app_pedir_aprovacao` (segundos).
const TIMEOUT_MINIMO_SEG: u64 = 5;
/// Tempo máximo de espera em `app_pedir_aprovacao` (segundos — 1 hora).
const TIMEOUT_MAXIMO_SEG: u64 = 3600;
/// Tempo padrão de espera em `app_pedir_aprovacao` quando não informado (segundos — 5 minutos).
const TIMEOUT_PADRAO_SEG: u64 = 300;
/// Limite de caracteres da mensagem enviada ao toast/notificação.
const LIMITE_MENSAGEM: usize = 1000;
/// Limite de caracteres do título.
const LIMITE_TITULO: usize = 120;

/// Notificação emitida por um agente para ser exibida no app.
#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct NotificacaoApp {
    pub id: String,
    pub titulo: String,
    pub mensagem: String,
    /// "info", "sucesso", "aviso" ou "erro".
    pub tipo: String,
    pub agente: String,
    pub sessao: String,
    pub criado_em: String,
}

/// Callback registrado pelo app Tauri para exibir toasts e notificações do Windows.
pub type OuvinteNotificacao = Arc<dyn Fn(NotificacaoApp) + Send + Sync>;

/// Alça compartilhada entre o módulo nativo e o app Tauri.
pub struct AlcaNotificacoes {
    ouvinte: Mutex<Option<OuvinteNotificacao>>,
    sequencia: AtomicU64,
}

impl AlcaNotificacoes {
    pub fn nova() -> Arc<Self> {
        Arc::new(Self {
            ouvinte: Mutex::new(None),
            sequencia: AtomicU64::new(0),
        })
    }

    /// Registra quem recebe as notificações emitidas pelos agentes.
    pub fn definir_ouvinte(&self, ouvinte: OuvinteNotificacao) {
        let mut guarda = self.ouvinte.lock().unwrap_or_else(|e| e.into_inner());
        *guarda = Some(ouvinte);
    }

    /// Próximo identificador sequencial de notificação.
    fn proximo_id(&self) -> String {
        let n = self.sequencia.fetch_add(1, Ordering::Relaxed) + 1;
        format!("notif-{n}")
    }

    /// Entrega a notificação ao ouvinte registrado (se houver).
    pub fn emitir(&self, notificacao: NotificacaoApp) {
        let ouvinte = self
            .ouvinte
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .clone();
        if let Some(cb) = ouvinte {
            cb(notificacao);
        }
    }

    /// Quantidade total de notificações emitidas nesta sessão.
    pub fn total_enviadas(&self) -> u64 {
        self.sequencia.load(Ordering::Relaxed)
    }
}

/// Fábrica do módulo nativo de notificações do app.
pub struct FabricaNotificacoes {
    pub alca: Arc<AlcaNotificacoes>,
}

impl FabricaModulo for FabricaNotificacoes {
    fn modulo(&self) -> &str {
        MODULO
    }

    fn abrir(&self, ctx: &ContextoModulo) -> Resultado<Arc<dyn ModuloNativo>> {
        Ok(Arc::new(ModuloNotificacoes {
            alca: Arc::clone(&self.alca),
            aprovacoes: ctx.aprovacoes.clone(),
            espera_aprovacao: ctx.espera_aprovacao,
            sequencia_aprovacao: AtomicU64::new(0),
        }))
    }
}

struct ModuloNotificacoes {
    alca: Arc<AlcaNotificacoes>,
    aprovacoes: Option<Arc<Aprovacoes>>,
    espera_aprovacao: Duration,
    sequencia_aprovacao: AtomicU64,
}

fn texto_campo(args: &Value, chaves: &[&str]) -> Option<String> {
    for chave in chaves {
        if let Some(texto) = args.get(*chave).and_then(Value::as_str) {
            let limpo = texto.trim();
            if !limpo.is_empty() {
                return Some(limpo.to_string());
            }
        }
    }
    None
}

fn cortar(texto: &str, limite: usize) -> String {
    if texto.chars().count() <= limite {
        return texto.to_string();
    }
    let prefixo: String = texto.chars().take(limite.saturating_sub(1)).collect();
    format!("{prefixo}…")
}

fn normalizar_tipo(valor: Option<&str>) -> &'static str {
    match valor.map(str::to_ascii_lowercase).as_deref() {
        Some("sucesso" | "success" | "ok") => "sucesso",
        Some("aviso" | "warning" | "warn") => "aviso",
        Some("erro" | "error") => "erro",
        _ => "info",
    }
}

impl ModuloNotificacoes {
    fn executar_notificar(&self, ctx: &ContextoChamadaNativa, args: Value) -> Value {
        let Some(mensagem_bruta) = texto_campo(&args, &["mensagem", "message"]) else {
            return resultado_texto(
                "Argumento obrigatório ausente: informe `mensagem` com o texto da notificação."
                    .to_string(),
                true,
            );
        };
        let titulo = texto_campo(&args, &["titulo", "title"])
            .map(|t| cortar(&t, LIMITE_TITULO))
            .unwrap_or_else(|| "AI Ecosystem".to_string());
        let mensagem = cortar(&mensagem_bruta, LIMITE_MENSAGEM);
        let tipo = normalizar_tipo(args.get("tipo").and_then(Value::as_str)).to_string();
        let id = self.alca.proximo_id();

        let notificacao = NotificacaoApp {
            id: id.clone(),
            titulo,
            mensagem,
            tipo,
            agente: ctx.agente.clone(),
            sessao: ctx.sessao.clone(),
            criado_em: Utc::now().to_rfc3339(),
        };
        self.alca.emitir(notificacao);

        resultado_texto(format!("Notificação exibida no app (id: {id})."), false)
    }

    async fn executar_pedir_aprovacao(&self, ctx: &ContextoChamadaNativa, args: Value) -> Value {
        let Some(mensagem_bruta) = texto_campo(&args, &["mensagem", "message"]) else {
            return resultado_texto(
                "Argumento obrigatório ausente: informe `mensagem` descrevendo o que precisa ser aprovado."
                    .to_string(),
                true,
            );
        };
        let Some(aprovacoes) = &self.aprovacoes else {
            return resultado_texto(
                "A fila de aprovações do app não está disponível nesta sessão.".to_string(),
                true,
            );
        };

        let titulo = texto_campo(&args, &["titulo", "title"]);
        let resumo_args = match titulo {
            Some(t) => format!(
                "{}: {}",
                cortar(&t, LIMITE_TITULO),
                cortar(&mensagem_bruta, LIMITE_MENSAGEM)
            ),
            None => cortar(&mensagem_bruta, LIMITE_MENSAGEM),
        };

        let espera = match args.get("timeout_segundos").and_then(Value::as_u64) {
            Some(seg) => Duration::from_secs(seg.clamp(TIMEOUT_MINIMO_SEG, TIMEOUT_MAXIMO_SEG)),
            None => self
                .espera_aprovacao
                .max(Duration::from_secs(TIMEOUT_PADRAO_SEG)),
        };

        let seq = self.sequencia_aprovacao.fetch_add(1, Ordering::Relaxed) + 1;
        let id = format!("app-aprov-{seq}");
        let pedido = PedidoAprovacao {
            id: id.clone(),
            tool: TOOL_PEDIR_APROVACAO.to_string(),
            agente: if ctx.agente.is_empty() {
                "Agente".to_string()
            } else {
                ctx.agente.clone()
            },
            sessao: ctx.sessao.clone(),
            projeto: ctx.projeto.clone(),
            resumo_args,
            criado_em: Utc::now().to_rfc3339(),
        };

        let decisao = aprovacoes.pedir(pedido, espera).await;
        let (status, texto) = match decisao {
            DecisaoAprovacao::Aprovado => ("aprovado", "Aprovado pelo usuário no app."),
            DecisaoAprovacao::Recusado => ("recusado", "Recusado pelo usuário no app."),
            DecisaoAprovacao::Expirado => ("expirado", "Pedido expirou sem resposta no app."),
        };

        let resposta = json!({
            "id": id,
            "status": status,
            "aprovado": decisao == DecisaoAprovacao::Aprovado,
            "mensagem": texto,
        });
        resultado_texto(resposta.to_string(), false)
    }
}

impl ModuloNativo for ModuloNotificacoes {
    fn modulo(&self) -> &str {
        MODULO
    }

    fn tools(&self) -> Vec<ToolCatalogo> {
        vec![
            ToolCatalogo {
                id: TOOL_NOTIFICAR.to_string(),
                modulo: MODULO.to_string(),
                titulo: Some("Notificar no app".to_string()),
                resumo: "Exibe um aviso nativo dentro do app (e notificação do Windows se minimizado)".to_string(),
                descricao: "Exibe uma notificação nativa dentro do AI Ecosystem App (toast na interface e notificação do Windows quando a janela não está em foco). Use para avisar o usuário ao concluir uma tarefa, desenvolvimento ou quando um processo ficar pausado aguardando atenção.".to_string(),
                categoria: "notificacoes".to_string(),
                efeito: "leitura".to_string(),
                exposicao: "fixa".to_string(),
                kind: "tool".to_string(),
                schema: Some(json!({
                    "type": "object",
                    "properties": {
                        "mensagem": {
                            "type": "string",
                            "description": "Texto do aviso a exibir para o usuário."
                        },
                        "titulo": {
                            "type": "string",
                            "description": "Título curto da notificação (padrão: AI Ecosystem)."
                        },
                        "tipo": {
                            "type": "string",
                            "enum": ["info", "sucesso", "aviso", "erro"],
                            "description": "Tipo visual do aviso no app (padrão: info)."
                        }
                    },
                    "required": ["mensagem"]
                })),
                substituta: None,
            },
            ToolCatalogo {
                id: TOOL_PEDIR_APROVACAO.to_string(),
                modulo: MODULO.to_string(),
                titulo: Some("Pedir aprovação no app".to_string()),
                resumo: "Envia um pedido de decisão para a fila nativa de Aprovações do app e aguarda resposta".to_string(),
                descricao: "Coloca um pedido explícito de aprovação na fila nativa de Aprovações do AI Ecosystem App, traz a janela para a frente (e notifica no Windows se fora de foco) e aguarda o usuário aprovar ou recusar. Use antes de ações sensíveis fora do cofre ou decisões que precisam de confirmação explícita.".to_string(),
                categoria: "notificacoes".to_string(),
                efeito: "leitura".to_string(),
                exposicao: "fixa".to_string(),
                kind: "tool".to_string(),
                schema: Some(json!({
                    "type": "object",
                    "properties": {
                        "mensagem": {
                            "type": "string",
                            "description": "Descrição clara da ação ou decisão que precisa da aprovação do usuário."
                        },
                        "titulo": {
                            "type": "string",
                            "description": "Título curto do pedido (opcional)."
                        },
                        "timeout_segundos": {
                            "type": "integer",
                            "minimum": 5,
                            "maximum": 3600,
                            "description": "Tempo máximo de espera pela decisão, em segundos (padrão: 300)."
                        }
                    },
                    "required": ["mensagem"]
                })),
                substituta: None,
            },
        ]
    }

    fn chamar<'a>(&'a self, tool: &'a str, args: Value) -> Futuro<'a, Value> {
        let ctx = ContextoChamadaNativa::default();
        Box::pin(async move { self.chamar_com_contexto(&ctx, tool, args).await })
    }

    fn chamar_com_contexto<'a>(
        &'a self,
        ctx: &'a ContextoChamadaNativa,
        tool: &'a str,
        args: Value,
    ) -> Futuro<'a, Value> {
        Box::pin(async move {
            match tool {
                TOOL_NOTIFICAR => self.executar_notificar(ctx, args),
                TOOL_PEDIR_APROVACAO => self.executar_pedir_aprovacao(ctx, args).await,
                outra => resultado_texto(
                    format!("Tool desconhecida no módulo de notificações: {outra}."),
                    true,
                ),
            }
        })
    }

    fn estado(&self) -> Value {
        json!({
            "pronto": true,
            "notificacoes_enviadas": self.alca.total_enviadas(),
        })
    }

    fn tools_assumidas(&self) -> bool {
        true
    }

    fn modulos_do_plugin_ocultos(&self) -> Vec<String> {
        vec!["telegram-ai-gateway".to_string()]
    }
}

#[cfg(test)]
mod testes {
    use super::*;
    use crate::compartilhado::ServicosCompartilhados;
    use std::path::PathBuf;

    fn contexto_teste(aprovacoes: Option<Arc<Aprovacoes>>) -> ContextoModulo {
        ContextoModulo {
            pasta_cofre: PathBuf::from("cofre"),
            pasta_dados: PathBuf::from("dados"),
            pastas_projeto: vec![],
            limite_resposta: 10_000,
            chave: None,
            aprovacoes,
            espera_aprovacao: Duration::from_secs(5),
            servicos: ServicosCompartilhados::novo(),
        }
    }

    #[tokio::test]
    async fn app_notificar_emite_evento_e_valida_mensagem() {
        let alca = AlcaNotificacoes::nova();
        let recebidas = Arc::new(Mutex::new(Vec::<NotificacaoApp>::new()));
        let copia = Arc::clone(&recebidas);
        alca.definir_ouvinte(Arc::new(move |n| {
            copia.lock().unwrap().push(n);
        }));

        let fabrica = FabricaNotificacoes {
            alca: Arc::clone(&alca),
        };
        let modulo = fabrica.abrir(&contexto_teste(None)).unwrap();

        let erro = modulo.chamar(TOOL_NOTIFICAR, json!({})).await;
        assert_eq!(erro["isError"], true);

        let ctx = ContextoChamadaNativa {
            agente: "Claude Code".into(),
            sessao: "s1".into(),
            projeto: Some("AIE".into()),
        };
        let ok = modulo
            .chamar_com_contexto(
                &ctx,
                TOOL_NOTIFICAR,
                json!({"titulo": "Build concluído", "mensagem": "Tudo verde.", "tipo": "sucesso"}),
            )
            .await;
        assert_eq!(ok["isError"], false);

        // Também aceita apelidos em inglês (message/title).
        let ok_en = modulo
            .chamar_com_contexto(
                &ctx,
                TOOL_NOTIFICAR,
                json!({"title": "Done", "message": "Finished task"}),
            )
            .await;
        assert_eq!(ok_en["isError"], false);

        let lista = recebidas.lock().unwrap();
        assert_eq!(lista.len(), 2);
        assert_eq!(lista[0].titulo, "Build concluído");
        assert_eq!(lista[0].mensagem, "Tudo verde.");
        assert_eq!(lista[0].tipo, "sucesso");
        assert_eq!(lista[0].agente, "Claude Code");
        assert_eq!(lista[1].titulo, "Done");
        assert_eq!(lista[1].mensagem, "Finished task");
        assert_eq!(lista[1].tipo, "info");
        assert_eq!(alca.total_enviadas(), 2);
    }

    #[tokio::test]
    async fn app_pedir_aprovacao_usa_fila_nativa_e_devolve_decisao() {
        let aprovacoes = Aprovacoes::nova();
        let aprovacoes_cb = Arc::clone(&aprovacoes);
        aprovacoes.definir_aviso(Arc::new(move |pedido| {
            let aprovado = pedido.resumo_args.contains("PR #42");
            aprovacoes_cb.decidir(&pedido.id, aprovado);
        }));

        let fabrica = FabricaNotificacoes {
            alca: AlcaNotificacoes::nova(),
        };
        let modulo = fabrica
            .abrir(&contexto_teste(Some(Arc::clone(&aprovacoes))))
            .unwrap();

        let res_ok = modulo
            .chamar(
                TOOL_PEDIR_APROVACAO,
                json!({"titulo": "Merge", "mensagem": "Posso fazer o merge do PR #42?"}),
            )
            .await;
        assert_eq!(res_ok["isError"], false);
        let payload: Value =
            serde_json::from_str(res_ok["content"][0]["text"].as_str().unwrap()).unwrap();
        assert_eq!(payload["status"], "aprovado");
        assert_eq!(payload["aprovado"], true);

        let res_nao = modulo
            .chamar(
                TOOL_PEDIR_APROVACAO,
                json!({"mensagem": "Apagar ambiente de produção?"}),
            )
            .await;
        let payload_nao: Value =
            serde_json::from_str(res_nao["content"][0]["text"].as_str().unwrap()).unwrap();
        assert_eq!(payload_nao["status"], "recusado");
        assert_eq!(payload_nao["aprovado"], false);
    }

    #[test]
    fn oculta_plugin_legado_do_telegram() {
        let fabrica = FabricaNotificacoes {
            alca: AlcaNotificacoes::nova(),
        };
        let modulo = fabrica.abrir(&contexto_teste(None)).unwrap();
        assert!(modulo
            .modulos_do_plugin_ocultos()
            .contains(&"telegram-ai-gateway".to_string()));
    }
}
