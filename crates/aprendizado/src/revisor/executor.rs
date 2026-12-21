//! Fronteira de processo do Revisor em segundo plano (AIE-249): a costura injetável
//! [`ExecutorCli`], a fila de contas/CLIs em ordem de prioridade com failover e o executor real
//! que chama as CLIs oficiais instaladas (`claude -p` e `agy -p`) em passada única, sem tools e
//! com saída JSON.
//!
//! Contas:
//! - **Claude Code**: `apelido` aponta o segredo `CLAUDE_CODE_TOKEN_<APELIDO>` do cofre de
//!   segredos, entregue só ao subprocesso em `CLAUDE_CODE_OAUTH_TOKEN` (o valor nunca aparece em
//!   log, tela ou teste). Sem apelido, usa a conta ativa do Claude Code.
//! - **Antigravity**: a CLI `agy` instalada não tem perfil nem troca de conta por linha de comando
//!   (conferido no `agy --help`: só `--model`, `--effort`, `--mode`, `--settings`...), então a
//!   conta do Antigravity é sempre a ativa; o campo `perfil` fica guardado para quando houver
//!   mecanismo oficial e hoje é ignorado.

use std::collections::BTreeMap;
use std::path::Path;
use std::process::Command;
use std::sync::Arc;
use std::time::Duration;

use ai_ecosystem_core::clis::{
    caminho_agy, caminho_claude, ler_resposta_agy, ler_resposta_claude, resolver_id_modelo_agy,
    VARIAVEL_TOKEN_CLAUDE,
};
use ai_ecosystem_core::compartilhado::ServicosCompartilhados;
use ai_ecosystem_core::processo::rodar;
use serde::{Deserialize, Serialize};

use crate::revisor::captura::VARIAVEL_REVISOR;
use crate::MODULO;

/// Prefixo dos segredos com o token do Claude Code (mesma convenção da tela de chaves).
pub const PREFIXO_TOKEN_CLAUDE: &str = "CLAUDE_CODE_TOKEN_";
/// Maior prompt aceito pelo `agy -p` (vai como argumento da linha de comando).
pub const LIMITE_PROMPT_AGY: usize = 24_000;

/// CLI de uma conta.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum TipoCli {
    Claude,
    Antigravity,
}

/// Uma conta na fila de prioridade do Revisor.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ContaCli {
    /// Id estável na fila (letras, números, `-` e `_`).
    pub id: String,
    pub cli: TipoCli,
    /// Nome mostrado na tela.
    #[serde(default)]
    pub rotulo: String,
    /// Claude Code: apelido do segredo `CLAUDE_CODE_TOKEN_<APELIDO>`. Vazio = conta ativa.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub apelido: Option<String>,
    /// Antigravity: perfil (sem mecanismo oficial na versão instalada; ignorado).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub perfil: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub modelo: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub esforco: Option<String>,
    /// Conta desligada fica na fila, mas é pulada.
    #[serde(default = "verdadeiro")]
    pub ativa: bool,
}

fn verdadeiro() -> bool {
    true
}

impl ContaCli {
    /// Conta ativa padrão de uma CLI.
    pub fn padrao(cli: TipoCli) -> Self {
        let (id, rotulo) = match cli {
            TipoCli::Claude => ("claude-ativa", "Claude Code (conta ativa)"),
            TipoCli::Antigravity => ("antigravity-ativa", "Antigravity (conta ativa)"),
        };
        Self {
            id: id.to_string(),
            cli,
            rotulo: rotulo.to_string(),
            apelido: None,
            perfil: None,
            modelo: None,
            esforco: None,
            ativa: true,
        }
    }

    /// Nome do segredo do token (só Claude Code com apelido).
    pub fn nome_segredo(&self) -> Option<String> {
        if self.cli != TipoCli::Claude {
            return None;
        }
        let apelido = self.apelido.as_deref()?.trim();
        if apelido.is_empty() {
            return None;
        }
        if apelido.starts_with(PREFIXO_TOKEN_CLAUDE) {
            return Some(apelido.to_string());
        }
        let limpo: String = apelido
            .chars()
            .map(|c| {
                if c.is_ascii_alphanumeric() {
                    c.to_ascii_uppercase()
                } else {
                    '_'
                }
            })
            .collect();
        Some(format!("{PREFIXO_TOKEN_CLAUDE}{limpo}"))
    }

    /// Confere o formato da conta.
    pub fn validar(&self) -> Result<(), String> {
        let id_ok = !self.id.is_empty()
            && self.id.len() <= 64
            && self
                .id
                .chars()
                .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_');
        if !id_ok {
            return Err(format!(
                "id de conta inválido `{}`: use letras, números, - e _ (até 64)",
                self.id
            ));
        }
        if self.cli == TipoCli::Antigravity && self.apelido.is_some() {
            return Err(
                "contas do Antigravity não usam apelido de token: a CLI usa a conta ativa"
                    .to_string(),
            );
        }
        if let Some(e) = &self.esforco {
            if !["low", "medium", "high", "xhigh", "max"].contains(&e.as_str()) {
                return Err(format!("esforço inválido `{e}`"));
            }
        }
        Ok(())
    }
}

/// Fila efetiva: as contas configuradas e ativas, ou Claude Code e Antigravity com a conta ativa.
pub fn fila_efetiva(contas: &[ContaCli]) -> Vec<ContaCli> {
    if contas.is_empty() {
        return vec![
            ContaCli::padrao(TipoCli::Claude),
            ContaCli::padrao(TipoCli::Antigravity),
        ];
    }
    contas.iter().filter(|c| c.ativa).cloned().collect()
}

/// Pedido para uma CLI.
#[derive(Debug, Clone)]
pub struct PedidoCli<'a> {
    pub prompt: &'a str,
    pub pasta_trabalho: &'a Path,
    pub timeout: Duration,
}

/// Como uma conta falhou.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum FalhaCli {
    /// CLI não instalada, segredo ausente ou cofre travado.
    Indisponivel(String),
    /// Limite de uso ou cota da conta.
    Cota(String),
    /// Qualquer outro erro (tempo, autenticação, resposta de erro).
    Erro(String),
}

impl FalhaCli {
    /// Rótulo curto (`indisponivel`, `cota` ou `erro`).
    pub fn rotulo(&self) -> &'static str {
        match self {
            FalhaCli::Indisponivel(_) => "indisponivel",
            FalhaCli::Cota(_) => "cota",
            FalhaCli::Erro(_) => "erro",
        }
    }

    pub fn detalhe(&self) -> &str {
        match self {
            FalhaCli::Indisponivel(d) | FalhaCli::Cota(d) | FalhaCli::Erro(d) => d,
        }
    }
}

/// Costura injetável na fronteira de processo: os testes trocam por um executor falso e nunca
/// acionam binários reais.
pub trait ExecutorCli: Send + Sync {
    /// Roda o pedido na conta e devolve o texto da resposta.
    fn executar(&self, conta: &ContaCli, pedido: &PedidoCli<'_>) -> Result<String, FalhaCli>;
}

/// Uma tentativa na fila.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Tentativa {
    pub conta: String,
    /// `ok`, `indisponivel`, `cota` ou `erro`.
    pub resultado: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub detalhe: String,
}

/// Resposta da fila: a conta que respondeu e o texto, mais as tentativas feitas.
#[derive(Debug, Clone)]
pub struct RespostaFila {
    pub conta: Option<String>,
    pub texto: Option<String>,
    pub tentativas: Vec<Tentativa>,
}

fn cortar(texto: &str, limite: usize) -> String {
    let mut s: String = texto.chars().take(limite).collect();
    if texto.chars().count() > limite {
        s.push('…');
    }
    s
}

/// Tenta as contas em ordem; erro ou cota passam para a próxima (failover). `redigir` limpa os
/// detalhes antes de guardar (nenhum segredo nas tentativas).
pub fn executar_fila(
    executor: &dyn ExecutorCli,
    contas: &[ContaCli],
    pedido: &PedidoCli<'_>,
    redigir: &dyn Fn(&str) -> String,
) -> RespostaFila {
    let mut tentativas = Vec::new();
    for conta in contas {
        match executor.executar(conta, pedido) {
            Ok(texto) => {
                tentativas.push(Tentativa {
                    conta: conta.id.clone(),
                    resultado: "ok".to_string(),
                    detalhe: String::new(),
                });
                return RespostaFila {
                    conta: Some(conta.id.clone()),
                    texto: Some(texto),
                    tentativas,
                };
            }
            Err(falha) => tentativas.push(Tentativa {
                conta: conta.id.clone(),
                resultado: falha.rotulo().to_string(),
                detalhe: cortar(&redigir(falha.detalhe()), 300),
            }),
        }
    }
    RespostaFila {
        conta: None,
        texto: None,
        tentativas,
    }
}

/// Verdadeiro se o texto de erro indica limite de uso ou cota.
pub fn parece_cota(texto: &str) -> bool {
    let t = texto.to_lowercase();
    [
        "rate limit",
        "rate_limit",
        "quota",
        "usage limit",
        "limit reached",
        "resource_exhausted",
        "resource exhausted",
        "too many requests",
        " 429",
        "overloaded",
        "cota",
        "limite de uso",
    ]
    .iter()
    .any(|p| t.contains(p))
}

fn classificar(erro: String) -> FalhaCli {
    if parece_cota(&erro) {
        FalhaCli::Cota(erro)
    } else {
        FalhaCli::Erro(erro)
    }
}

/// O que a aba Worker & Contas pode oferecer: CLIs instaladas e os **nomes** dos segredos de
/// token do Claude Code (`CLAUDE_CODE_TOKEN_*`). Nenhum valor sai daqui.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
pub struct ContasDisponiveis {
    pub claude_instalado: bool,
    pub antigravity_instalado: bool,
    /// O Antigravity instalado não tem perfil por linha de comando: só a conta ativa.
    pub antigravity_perfis: bool,
    pub cofre_travado: bool,
    /// Nomes dos segredos com token do Claude Code, em ordem alfabética.
    pub tokens_claude: Vec<String>,
}

/// Levanta as contas disponíveis na máquina (só nomes, nunca valores).
pub fn contas_disponiveis(servicos: &ServicosCompartilhados) -> ContasDisponiveis {
    let (cofre_travado, mut tokens_claude) = match servicos.cofre() {
        Some(cofre) if !cofre.esta_travado() => (
            false,
            cofre
                .listar_metadados()
                .into_iter()
                .map(|m| m.nome)
                .filter(|n| n.starts_with(PREFIXO_TOKEN_CLAUDE))
                .collect::<Vec<_>>(),
        ),
        _ => (true, Vec::new()),
    };
    tokens_claude.sort();
    ContasDisponiveis {
        claude_instalado: caminho_claude().is_some(),
        antigravity_instalado: caminho_agy().is_some(),
        antigravity_perfis: false,
        cofre_travado,
        tokens_claude,
    }
}

/// Executor real: chama as CLIs oficiais instaladas. Nunca é usado nos testes.
pub struct ExecutorReal {
    servicos: Arc<ServicosCompartilhados>,
}

impl ExecutorReal {
    pub fn novo(servicos: Arc<ServicosCompartilhados>) -> Self {
        Self { servicos }
    }

    fn token(&self, nome: &str) -> Result<String, FalhaCli> {
        let cofre = self.servicos.cofre().ok_or_else(|| {
            FalhaCli::Indisponivel("o cofre de segredos não está disponível".to_string())
        })?;
        if cofre.esta_travado() {
            return Err(FalhaCli::Indisponivel(
                "o cofre de segredos está travado".to_string(),
            ));
        }
        let mut mapa = BTreeMap::new();
        mapa.insert(
            VARIAVEL_TOKEN_CLAUDE.to_string(),
            format!("{{{{secret:{nome}}}}}"),
        );
        let valores = cofre
            .ambiente_com_segredos(&mapa, MODULO)
            .map_err(|_| FalhaCli::Indisponivel(format!("o segredo {nome} não foi encontrado")))?;
        valores
            .get(VARIAVEL_TOKEN_CLAUDE)
            .map(|v| v.as_str().to_string())
            .filter(|v| !v.is_empty())
            .ok_or_else(|| FalhaCli::Indisponivel(format!("o segredo {nome} está vazio")))
    }

    fn claude(&self, conta: &ContaCli, pedido: &PedidoCli<'_>) -> Result<String, FalhaCli> {
        let caminho = caminho_claude().ok_or_else(|| {
            FalhaCli::Indisponivel("Claude Code não encontrado na máquina".to_string())
        })?;
        let token = match conta.nome_segredo() {
            Some(nome) => Some(self.token(&nome)?),
            None => None,
        };
        let modelo = conta.modelo.as_deref().unwrap_or("sonnet");
        let esforco = conta.esforco.as_deref().unwrap_or("medium");
        let mut cmd = Command::new(&caminho);
        cmd.arg("-p")
            .args(["--model", modelo])
            .args(["--effort", esforco])
            .args(["--output-format", "json"])
            .arg("--no-session-persistence")
            .args(["--tools", ""])
            .args(["--permission-mode", "dontAsk"])
            .args(["--settings", r#"{"disableAllHooks":true}"#])
            .env(VARIAVEL_REVISOR, "1")
            .current_dir(pedido.pasta_trabalho);
        if let Some(tok) = token.as_deref() {
            cmd.env(VARIAVEL_TOKEN_CLAUDE, tok)
                .env_remove("ANTHROPIC_API_KEY");
        }
        let saida = rodar(&mut cmd, Some(pedido.prompt), pedido.timeout, None)
            .map_err(FalhaCli::Indisponivel)?;
        if saida.estourou_tempo {
            return Err(FalhaCli::Erro(
                "o Claude Code passou do tempo limite".to_string(),
            ));
        }
        if !saida.sucesso() && saida.stdout.trim().is_empty() {
            return Err(classificar(format!(
                "o Claude Code falhou: {}",
                cortar(saida.stderr.trim(), 300)
            )));
        }
        ler_resposta_claude(&saida.stdout).map_err(classificar)
    }

    fn agy(&self, conta: &ContaCli, pedido: &PedidoCli<'_>) -> Result<String, FalhaCli> {
        let caminho = caminho_agy().ok_or_else(|| {
            FalhaCli::Indisponivel("a CLI do Antigravity (agy) não foi encontrada".to_string())
        })?;
        if pedido.prompt.chars().count() > LIMITE_PROMPT_AGY {
            return Err(FalhaCli::Erro(
                "o resumo da sessão passou do limite da linha de comando do agy".to_string(),
            ));
        }
        let esforco = conta.esforco.as_deref().unwrap_or("medium");
        let modelo = resolver_id_modelo_agy(conta.modelo.as_deref().unwrap_or("flash"), esforco);
        let limite = format!("{}s", pedido.timeout.as_secs().saturating_sub(5).max(15));
        let mut cmd = Command::new(&caminho);
        cmd.args(["-p", pedido.prompt])
            .args(["--model", &modelo])
            .args(["--effort", esforco])
            .args(["--output-format", "json"])
            .args(["--mode", "plan"])
            .arg("--disable-slash-commands")
            .args(["--print-timeout", &limite])
            .env(VARIAVEL_REVISOR, "1")
            .current_dir(pedido.pasta_trabalho);
        let saida = rodar(&mut cmd, None, pedido.timeout, None).map_err(FalhaCli::Indisponivel)?;
        if saida.estourou_tempo {
            return Err(FalhaCli::Erro(
                "o Antigravity passou do tempo limite".to_string(),
            ));
        }
        if saida.stdout.trim().is_empty() {
            return Err(classificar(format!(
                "o Antigravity falhou: {}",
                cortar(saida.stderr.trim(), 300)
            )));
        }
        ler_resposta_agy(&saida.stdout).map_err(classificar)
    }
}

impl ExecutorCli for ExecutorReal {
    fn executar(&self, conta: &ContaCli, pedido: &PedidoCli<'_>) -> Result<String, FalhaCli> {
        match conta.cli {
            TipoCli::Claude => self.claude(conta, pedido),
            TipoCli::Antigravity => self.agy(conta, pedido),
        }
    }
}

#[cfg(test)]
mod testes {
    use super::*;
    use std::sync::Mutex;

    struct Roteiro(Mutex<Vec<(String, Result<String, FalhaCli>)>>);

    impl ExecutorCli for Roteiro {
        fn executar(&self, conta: &ContaCli, _: &PedidoCli<'_>) -> Result<String, FalhaCli> {
            let mut lista = self.0.lock().unwrap();
            let pos = lista.iter().position(|(id, _)| *id == conta.id).unwrap();
            lista.remove(pos).1
        }
    }

    fn conta(id: &str, cli: TipoCli) -> ContaCli {
        ContaCli {
            id: id.into(),
            ..ContaCli::padrao(cli)
        }
    }

    #[test]
    fn failover_passa_por_cota_e_erro_ate_a_conta_que_responde() {
        let exec = Roteiro(Mutex::new(vec![
            ("a".into(), Err(FalhaCli::Cota("usage limit".into()))),
            ("b".into(), Err(FalhaCli::Erro("token sk-123".into()))),
            ("c".into(), Ok("{}".into())),
        ]));
        let contas = vec![
            conta("a", TipoCli::Claude),
            conta("b", TipoCli::Claude),
            conta("c", TipoCli::Antigravity),
        ];
        let pedido = PedidoCli {
            prompt: "x",
            pasta_trabalho: Path::new("."),
            timeout: Duration::from_secs(1),
        };
        let r = executar_fila(&exec, &contas, &pedido, &|t| {
            t.replace("sk-123", "[REDIGIDO]")
        });
        assert_eq!(r.conta.as_deref(), Some("c"));
        let resultados: Vec<&str> = r.tentativas.iter().map(|t| t.resultado.as_str()).collect();
        assert_eq!(resultados, vec!["cota", "erro", "ok"]);
        assert!(!r.tentativas[1].detalhe.contains("sk-123"));
    }

    #[test]
    fn fila_padrao_e_contas_desligadas() {
        let padrao = fila_efetiva(&[]);
        assert_eq!(padrao.len(), 2);
        assert_eq!(padrao[0].cli, TipoCli::Claude);
        let mut desligada = conta("x", TipoCli::Claude);
        desligada.ativa = false;
        assert!(fila_efetiva(&[desligada]).is_empty());
    }

    #[test]
    fn nome_do_segredo_e_validacao() {
        let mut c = conta("pessoal", TipoCli::Claude);
        assert_eq!(c.nome_segredo(), None);
        c.apelido = Some("Conta Pessoal".into());
        assert_eq!(
            c.nome_segredo().as_deref(),
            Some("CLAUDE_CODE_TOKEN_CONTA_PESSOAL")
        );
        assert!(c.validar().is_ok());
        c.id = "com espaço".into();
        assert!(c.validar().is_err());
        let mut g = conta("g", TipoCli::Antigravity);
        g.apelido = Some("X".into());
        assert!(g.validar().is_err());
        assert!(parece_cota("Error: 429 Too Many Requests"));
        assert!(!parece_cota("arquivo não encontrado"));
    }
}
