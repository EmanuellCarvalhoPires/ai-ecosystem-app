//! Serviço central de execução e listagem de scripts do cofre.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

use ai_ecosystem_core::compartilhado::ServicosCompartilhados;
use ai_ecosystem_core::config::ConfigScripts;
use ai_ecosystem_core::contrato::resultado_texto;
use ai_ecosystem_core::protecao::{redigir, Redator};
use ai_ecosystem_core::segredos::CofreSegredos;
use serde_json::{json, Value};

use crate::declarados::{self, ScriptListado};
use crate::executor::{self, EntradaExecucao};
use crate::interpretador::{self, AmbienteBusca};
use crate::linguagem::Linguagem;
use crate::politica::{self, ParametrosPolitica, PedidoExecucao, Recusa};
use crate::saida::{self, Fluxo};
use crate::{MODULO, TOOL_EXECUTAR, TOOL_LISTAR};

/// Serviço responsável pelas tools `ecosystem_list_scripts` e `ecosystem_run_script`.
pub struct ServicoScripts {
    pasta_cofre: PathBuf,
    config: ConfigScripts,
    cofre: Arc<dyn Fn() -> Option<Arc<dyn CofreSegredos>> + Send + Sync>,
    redator_fn: Arc<dyn Fn() -> Option<Redator> + Send + Sync>,
    cache_declarados: Mutex<Option<Vec<String>>>,
}

struct RequisicaoRun {
    path: Option<String>,
    code: Option<String>,
    cwd: Option<String>,
    timeout_segundos: Option<u64>,
    args: Vec<String>,
    env: BTreeMap<String, String>,
    language: Linguagem,
    max_chars: usize,
}

fn extrair_requisicao_run(args: Value) -> Result<RequisicaoRun, String> {
    let mut obj = match args {
        Value::Object(m) => m,
        _ => return Err("Os argumentos precisam ser um objeto JSON.".to_string()),
    };

    // Sinônimos
    if !obj.contains_key("path") {
        if let Some(v) = obj.remove("caminho") {
            obj.insert("path".to_string(), v);
        }
    }
    if !obj.contains_key("args") {
        if let Some(v) = obj.remove("argumentos") {
            obj.insert("args".to_string(), v);
        }
    }
    if !obj.contains_key("timeoutSeconds") {
        if let Some(v) = obj
            .remove("timeout_segundos")
            .or_else(|| obj.remove("timeout"))
        {
            obj.insert("timeoutSeconds".to_string(), v);
        }
    }
    if !obj.contains_key("language") {
        if let Some(v) = obj.remove("linguagem") {
            obj.insert("language".to_string(), v);
        }
    }
    if !obj.contains_key("code") {
        if let Some(v) = obj.remove("codigo") {
            obj.insert("code".to_string(), v);
        }
    }

    if obj.contains_key("script_id") && !obj["script_id"].is_null() {
        return Err(
            "script_id não existe mais (o AI Scripts saiu da suíte); passe path.".to_string(),
        );
    }

    let path = match obj.get("path") {
        Some(Value::String(s)) => {
            let t = s.trim().to_string();
            if t.is_empty() {
                None
            } else {
                Some(t)
            }
        }
        Some(Value::Null) | None => None,
        Some(_) => return Err("path deve ser uma string.".to_string()),
    };

    let code = match obj.get("code") {
        Some(Value::String(s)) => Some(s.clone()),
        Some(Value::Null) | None => None,
        Some(_) => return Err("code deve ser uma string.".to_string()),
    };

    let cwd = match obj.get("cwd") {
        Some(Value::String(s)) => Some(s.clone()),
        Some(Value::Null) | None => None,
        Some(_) => return Err("cwd deve ser uma string.".to_string()),
    };

    let timeout_segundos = match obj.get("timeoutSeconds") {
        Some(Value::Number(n)) => {
            if let Some(u) = n.as_u64() {
                Some(u)
            } else if let Some(f) = n.as_f64() {
                if f.is_finite() && f >= 0.0 {
                    Some(f as u64)
                } else {
                    return Err("timeoutSeconds deve ser um número.".to_string());
                }
            } else {
                return Err("timeoutSeconds deve ser um número.".to_string());
            }
        }
        Some(Value::Null) | None => None,
        Some(_) => return Err("timeoutSeconds deve ser um número.".to_string()),
    };

    let args_lista = match obj.get("args") {
        Some(Value::Array(arr)) => {
            let mut list = Vec::new();
            for item in arr {
                match item {
                    Value::String(s) => list.push(s.clone()),
                    _ => return Err("args deve ser uma lista de strings.".to_string()),
                }
            }
            list
        }
        Some(Value::Null) | None => Vec::new(),
        Some(_) => return Err("args deve ser uma lista de strings.".to_string()),
    };

    let env_mapa = match obj.get("env") {
        Some(Value::Object(map)) => {
            let mut env = BTreeMap::new();
            for (k, v) in map {
                match v {
                    Value::String(s) => {
                        env.insert(k.clone(), s.clone());
                    }
                    _ => return Err("env deve ser um objeto com valores de texto.".to_string()),
                }
            }
            env
        }
        Some(Value::Null) | None => BTreeMap::new(),
        Some(_) => return Err("env deve ser um objeto com valores de texto.".to_string()),
    };

    let language_opt = match obj.get("language") {
        Some(Value::String(s)) => match Linguagem::de_texto(s) {
            Some(l) => Some(l),
            None => {
                return Err(
                    "language deve ser uma das linguagens suportadas: python, node, bash, powershell."
                        .to_string(),
                );
            }
        },
        Some(Value::Null) | None => None,
        Some(_) => {
            return Err(
                "language deve ser uma das linguagens suportadas: python, node, bash, powershell."
                    .to_string(),
            );
        }
    };

    let max_chars = match obj.get("max_chars") {
        Some(Value::Number(n)) => {
            if let Some(i) = n.as_i64() {
                if i < 1 {
                    return Err("max_chars deve ser um número inteiro positivo.".to_string());
                }
                (i as usize).min(100_000)
            } else {
                return Err("max_chars deve ser um número inteiro positivo.".to_string());
            }
        }
        Some(Value::Null) | None => 4000,
        Some(_) => return Err("max_chars deve ser um número inteiro positivo.".to_string()),
    };

    if code.is_none() && path.is_none() {
        return Err(
            "path é obrigatório: informe o caminho de um script do cofre ou passe code com language."
                .to_string(),
        );
    }

    if code.is_some() && language_opt.is_none() {
        return Err("language é obrigatória quando code é fornecido.".to_string());
    }

    let language = match language_opt {
        Some(l) => l,
        None => {
            let p = path.as_deref().unwrap_or("");
            match Linguagem::inferir_do_caminho(p) {
                Some(l) => l,
                None => {
                    return Err(format!(
                        "Não foi possível inferir a linguagem a partir de \"{}\". Informe language (python, node, bash, powershell).",
                        p
                    ));
                }
            }
        }
    };

    Ok(RequisicaoRun {
        path,
        code,
        cwd,
        timeout_segundos,
        args: args_lista,
        env: env_mapa,
        language,
        max_chars,
    })
}

fn formatar_recusa(recusa: &Recusa) -> Value {
    json!({
        "content": [{
            "type": "text",
            "text": format!(
                "Script recusado ({}): {} Só rodam scripts das pastas permitidas ou declarados por notas #mcp/script (veja ecosystem_list_scripts); código inline exige desligar as restrições em Configurações > Scripts.",
                recusa.codigo, recusa.motivo
            )
        }],
        "structuredContent": {
            "refused": recusa.codigo,
            "reason": recusa.motivo,
        },
        "isError": true
    })
}

impl ServicoScripts {
    /// Inicializa uma nova instância do serviço de scripts.
    pub fn novo(
        pasta_cofre: PathBuf,
        config: ConfigScripts,
        cofre: Arc<dyn Fn() -> Option<Arc<dyn CofreSegredos>> + Send + Sync>,
    ) -> Self {
        Self {
            pasta_cofre,
            config,
            cofre,
            redator_fn: Arc::new(|| None),
            cache_declarados: Mutex::new(None),
        }
    }

    /// Inicializa o serviço ligado aos serviços compartilhados do núcleo (cofre e redator).
    pub fn novo_com_servicos(
        pasta_cofre: PathBuf,
        config: ConfigScripts,
        servicos: Arc<ServicosCompartilhados>,
    ) -> Self {
        let servicos_cofre = Arc::clone(&servicos);
        Self {
            pasta_cofre,
            config,
            cofre: Arc::new(move || servicos_cofre.cofre()),
            redator_fn: Arc::new(move || servicos.redator()),
            cache_declarados: Mutex::new(None),
        }
    }

    /// Invalida o cache em memória dos scripts declarados por notas.
    pub fn invalidar_declarados(&self) {
        if let Ok(mut g) = self.cache_declarados.lock() {
            *g = None;
        }
    }

    /// Lista os scripts do cofre que podem ser executados (pastas permitidas e declarados).
    pub fn listar(&self) -> Vec<ScriptListado> {
        let declarados = self.declarados();
        declarados::listar_scripts(
            &self.pasta_cofre,
            &self.config.pastas_permitidas,
            &declarados,
        )
    }

    /// Indica se as restrições do Script Engine estão ativas na configuração.
    pub fn restricoes_ligadas(&self) -> bool {
        self.config.restricoes_ligadas
    }

    /// Retorna a lista de scripts declarados por notas com cache preguiçoso.
    pub fn declarados(&self) -> Vec<String> {
        if let Ok(g) = self.cache_declarados.lock() {
            if let Some(ref list) = *g {
                return list.clone();
            }
        }
        let coletados = declarados::coletar_declarados(&self.pasta_cofre);
        if let Ok(mut g) = self.cache_declarados.lock() {
            *g = Some(coletados.clone());
        }
        coletados
    }

    /// Executa uma tool do módulo de scripts pelo identificador.
    pub async fn chamar(&self, tool: &str, args: Value) -> Value {
        match tool {
            TOOL_LISTAR => self.executar_listar().await,
            TOOL_EXECUTAR => self.executar_run(args).await,
            _ => resultado_texto(format!("Tool desconhecida: {}", tool), true),
        }
    }

    async fn executar_listar(&self) -> Value {
        let pasta_cofre = self.pasta_cofre.clone();
        let pastas_permitidas = self.config.pastas_permitidas.clone();
        let declarados = self.declarados();

        let scripts = tokio::task::spawn_blocking(move || {
            declarados::listar_scripts(&pasta_cofre, &pastas_permitidas, &declarados)
        })
        .await
        .unwrap_or_default();

        let restrictions_on = self.restricoes_ligadas();
        let caminhos: Vec<String> = scripts.into_iter().map(|s| s.caminho).collect();
        let texto = if caminhos.is_empty() {
            "Nenhum script disponível. Acrescente uma pasta em Configurações > Scripts > Pastas permitidas.".to_string()
        } else {
            caminhos.join("\n")
        };

        json!({
            "content": [{"type": "text", "text": texto}],
            "structuredContent": {
                "scripts": caminhos,
                "restrictionsOn": restrictions_on,
            },
            "isError": false,
        })
    }

    async fn executar_run(&self, args: Value) -> Value {
        let req = match extrair_requisicao_run(args) {
            Ok(r) => r,
            Err(motivo) => {
                return resultado_texto(format!("Argumentos inválidos: {}", motivo), true);
            }
        };

        let pedido = PedidoExecucao {
            linguagem: req.language,
            caminho_script: req.path,
            codigo: req.code,
            args: req.args,
            cwd: req.cwd,
            timeout_segundos: req.timeout_segundos,
            env: req.env,
        };

        let cofre_opt = (self.cofre)();
        let segredos_disponiveis = cofre_opt.is_some();
        let segredos_travados = cofre_opt
            .as_ref()
            .map(|c| c.esta_travado())
            .unwrap_or(false);
        let declarados = self.declarados();

        let parametros = ParametrosPolitica {
            pasta_cofre: &self.pasta_cofre,
            restricoes_ligadas: self.config.restricoes_ligadas,
            pastas_permitidas: &self.config.pastas_permitidas,
            declarados: &declarados,
            timeout_maximo_segundos: self.config.timeout_maximo_segundos,
            segredos_disponiveis,
            segredos_travados,
        };

        let plano = match politica::validar(&pedido, &parametros) {
            Ok(pl) => pl,
            Err(recusa) => return formatar_recusa(&recusa),
        };

        let mut env_extra = BTreeMap::new();
        let mut args_finais = plano.args.clone();

        if plano.precisa_segredos {
            let Some(ref cofre) = cofre_opt else {
                return formatar_recusa(&Recusa {
                    codigo: "secrets-unavailable".to_string(),
                    motivo: "Variáveis de ambiente e argumentos com marcadores de segredo {{secret:...}} necessitam do cofre de segredos disponível.".to_string(),
                });
            };

            let mut mapa_resolver = BTreeMap::new();
            for (k, v) in &plano.env {
                mapa_resolver.insert(k.clone(), v.clone());
            }
            for (pos, arg) in plano.args.iter().enumerate() {
                if arg.contains("{{secret:") {
                    mapa_resolver.insert(format!("__ARG_{}", pos), arg.clone());
                }
            }

            let resolvido = match cofre.ambiente_com_segredos(&mapa_resolver, MODULO) {
                Ok(r) => r,
                Err(e) => {
                    let motivo = cofre.redigir(&e);
                    return formatar_recusa(&Recusa {
                        codigo: "secrets-refused".to_string(),
                        motivo,
                    });
                }
            };

            for k in plano.env.keys() {
                if let Some(val) = resolvido.get(k) {
                    env_extra.insert(k.clone(), val.to_string());
                }
            }

            for (pos, arg) in args_finais.iter_mut().enumerate() {
                let chave = format!("__ARG_{}", pos);
                if let Some(val) = resolvido.get(&chave) {
                    *arg = val.to_string();
                }
            }
        }

        let sobrescrita = self
            .config
            .interpretadores
            .get(plano.linguagem.id())
            .map(|s| s.as_str());
        let amb = AmbienteBusca::do_processo();
        let existe_fn = |p: &Path| p.exists();

        let interpretador = match interpretador::resolver(
            plano.linguagem,
            &plano.cwd_abs,
            &self.pasta_cofre,
            sobrescrita,
            &amb,
            &existe_fn,
        ) {
            Ok(interp) => interp,
            Err(e) => {
                return formatar_recusa(&Recusa {
                    codigo: "interpreter-not-found".to_string(),
                    motivo: e,
                });
            }
        };

        let cofre_redator = cofre_opt.clone();
        let redator_externo = (self.redator_fn)();
        let redator: Redator = Arc::new(move |texto: &str| {
            let mascarado = if let Some(ref c) = cofre_redator {
                c.redigir(texto)
            } else {
                texto.to_string()
            };
            redigir(&mascarado, redator_externo.as_ref())
        });

        let entrada = EntradaExecucao {
            plano,
            interpretador,
            env_extra,
            args: args_finais,
            redator,
        };

        let resultado = match executor::executar(entrada).await {
            Ok(r) => r,
            Err(recusa) => return formatar_recusa(&recusa),
        };

        let out_cortado = saida::cortar_saida(&resultado.stdout, req.max_chars, Fluxo::Out);
        let err_cortado = saida::cortar_saida(&resultado.stderr, req.max_chars, Fluxo::Err);

        let killed_str = if resultado.morto {
            "yes (timeout or cancel)"
        } else {
            "no"
        };
        let stdout_str = if out_cortado.texto.is_empty() {
            "(empty)"
        } else {
            &out_cortado.texto
        };
        let stderr_str = if err_cortado.texto.is_empty() {
            "(empty)"
        } else {
            &err_cortado.texto
        };

        let texto_formatado = format!(
            "Exit code: {}\nKilled: {}\nDuration: {} ms\n\nstdout:\n{}\n\nstderr:\n{}",
            resultado.exit_code, killed_str, resultado.duracao_ms, stdout_str, stderr_str
        );

        let truncated = out_cortado.omitidos > 0 || err_cortado.omitidos > 0;
        let mut structured = json!({
            "exitCode": resultado.exit_code,
            "killed": resultado.morto,
            "durationMs": resultado.duracao_ms,
            "truncated": truncated,
        });

        if let Some(ref p) = out_cortado.arquivo {
            structured["stdout_file"] = json!(p.to_string_lossy().to_string());
        }
        if let Some(ref p) = err_cortado.arquivo {
            structured["stderr_file"] = json!(p.to_string_lossy().to_string());
        }

        json!({
            "content": [{"type": "text", "text": texto_formatado}],
            "structuredContent": structured,
            "isError": resultado.exit_code != 0,
        })
    }
}
