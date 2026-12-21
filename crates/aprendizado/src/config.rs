//! Configuração do módulo Aprendizado (`<pasta_dados>\aprendizado\config.json`): orçamentos de
//! caracteres de cada escopo da Memória curada (ADR 0032) e o Revisor em segundo plano (AIE-249:
//! liga/desliga, janela de ociosidade, teto de espera, limiares e a fila de contas/CLIs).

use std::fs;
use std::path::{Path, PathBuf};

use ai_ecosystem_core::pastas::gravar_atomico;
use serde::{Deserialize, Serialize};

use crate::erros::{ErroAprendizado, Resultado};
use crate::escopo::Escopo;
use crate::revisor::executor::ContaCli;

/// Pasta do módulo dentro da pasta de dados do app.
pub const PASTA_APRENDIZADO: &str = "aprendizado";
/// Arquivo de configuração do módulo.
pub const ARQUIVO_CONFIG: &str = "config.json";
/// Subpasta do Registro de mutações.
pub const PASTA_REGISTRO: &str = "registro";

/// Orçamento padrão do perfil do usuário (`USER.md`).
pub const ORCAMENTO_USUARIO_PADRAO: usize = 1_500;
/// Orçamento padrão da memória global (`MEMORY.md`).
pub const ORCAMENTO_GLOBAL_PADRAO: usize = 2_200;
/// Orçamento padrão da memória de um Projeto ou Repositório.
pub const ORCAMENTO_PROJETO_PADRAO: usize = 2_200;
/// Menor orçamento aceito para um escopo.
pub const ORCAMENTO_MINIMO: usize = 200;
/// Maior orçamento aceito para um escopo (a memória é enxuta por desenho).
pub const ORCAMENTO_MAXIMO: usize = 20_000;

/// Orçamento, em caracteres, de cada escopo.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Orcamentos {
    pub usuario: usize,
    pub global: usize,
    pub projeto: usize,
}

impl Default for Orcamentos {
    fn default() -> Self {
        Self {
            usuario: ORCAMENTO_USUARIO_PADRAO,
            global: ORCAMENTO_GLOBAL_PADRAO,
            projeto: ORCAMENTO_PROJETO_PADRAO,
        }
    }
}

impl Orcamentos {
    /// Orçamento do escopo.
    pub fn de(&self, escopo: Escopo) -> usize {
        match escopo {
            Escopo::Usuario => self.usuario,
            Escopo::Global => self.global,
            Escopo::Projeto => self.projeto,
        }
    }

    /// Prende cada orçamento entre [`ORCAMENTO_MINIMO`] e [`ORCAMENTO_MAXIMO`].
    fn limitados(self) -> Self {
        let prender = |v: usize| v.clamp(ORCAMENTO_MINIMO, ORCAMENTO_MAXIMO);
        Self {
            usuario: prender(self.usuario),
            global: prender(self.global),
            projeto: prender(self.projeto),
        }
    }
}

/// Configuração do Revisor em segundo plano (AIE-249).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct ConfigRevisor {
    /// Revisão automática ligada. Desligada por padrão: só o disparo manual (`/refine` e
    /// "Revisar agora") chama as CLIs até o usuário ligar na aba Worker & Contas.
    pub ligado: bool,
    /// Segundos sem eventos novos da sessão antes de revisar.
    pub janela_ociosidade_seg: u64,
    /// Teto de espera (segundos desde o primeiro evento acumulado): revisa mesmo sem ociosidade.
    pub teto_espera_seg: u64,
    /// Turnos novos desde a última revisão que tornam a sessão elegível.
    pub limiar_turnos: u64,
    /// Chamadas de ferramenta novas desde a última revisão que tornam a sessão elegível.
    pub limiar_ferramentas: u64,
    /// Turnos mínimos para uma sessão encerrada (`SessionEnd`) ser revisada.
    pub minimo_turnos_fim_sessao: u64,
    /// Intervalo da thread que olha a fila, em segundos.
    pub intervalo_seg: u64,
    /// Tempo máximo de cada chamada de CLI, em segundos.
    pub timeout_cli_seg: u64,
    /// Fila de contas/CLIs em ordem de prioridade. Vazia: Claude Code e depois Antigravity, ambos
    /// com a conta ativa.
    pub contas: Vec<ContaCli>,
}

/// Janela de ociosidade padrão (5 minutos).
pub const JANELA_OCIOSIDADE_PADRAO: u64 = 300;
/// Teto de espera padrão (1 hora).
pub const TETO_ESPERA_PADRAO: u64 = 3_600;

impl Default for ConfigRevisor {
    fn default() -> Self {
        Self {
            ligado: false,
            janela_ociosidade_seg: JANELA_OCIOSIDADE_PADRAO,
            teto_espera_seg: TETO_ESPERA_PADRAO,
            limiar_turnos: 10,
            limiar_ferramentas: 40,
            minimo_turnos_fim_sessao: 3,
            intervalo_seg: 60,
            timeout_cli_seg: 240,
            contas: Vec::new(),
        }
    }
}

impl ConfigRevisor {
    /// Prende os números em faixas seguras.
    fn limitada(mut self) -> Self {
        self.janela_ociosidade_seg = self.janela_ociosidade_seg.clamp(30, 86_400);
        self.teto_espera_seg = self
            .teto_espera_seg
            .clamp(self.janela_ociosidade_seg, 7 * 86_400);
        self.limiar_turnos = self.limiar_turnos.clamp(1, 1_000);
        self.limiar_ferramentas = self.limiar_ferramentas.clamp(1, 10_000);
        self.minimo_turnos_fim_sessao = self.minimo_turnos_fim_sessao.clamp(1, 1_000);
        self.intervalo_seg = self.intervalo_seg.clamp(10, 3_600);
        self.timeout_cli_seg = self.timeout_cli_seg.clamp(30, 1_800);
        self
    }

    /// Confere a configuração antes de gravar.
    pub fn validar(&self) -> Result<(), String> {
        let mut ids = std::collections::HashSet::new();
        for conta in &self.contas {
            conta.validar()?;
            if !ids.insert(conta.id.as_str()) {
                return Err(format!("a conta `{}` aparece duas vezes na fila", conta.id));
            }
        }
        if self.contas.len() > 12 {
            return Err("a fila aceita no máximo 12 contas".to_string());
        }
        Ok(())
    }
}

/// Configuração do Curador de Skills aprendidas (AIE-251).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct ConfigCurador {
    /// Fase 1 automática (sem LLM, por inatividade, semanal). Ligada por padrão.
    pub automatico: bool,
    /// Dias sem atividade para uma skill do agente virar `obsoleta`.
    pub dias_obsoleta: u64,
    /// Dias sem atividade para uma skill `obsoleta` ser arquivada em `.archive/`.
    pub dias_arquivar: u64,
    /// Carência (`stale_after_days`): skill com `use_count == 0` criada, adotada ou restaurada há
    /// menos que isto não transita.
    pub carencia_dias: u64,
    /// Intervalo entre rodadas automáticas da Fase 1.
    pub intervalo_dias: u64,
    /// A primeira rodada automática espera isto depois da instalação.
    pub adiamento_inicial_dias: u64,
    /// Minutos sem atividade dos agentes (hooks) para a rodada automática começar.
    pub ociosidade_min: u64,
}

impl Default for ConfigCurador {
    fn default() -> Self {
        Self {
            automatico: true,
            dias_obsoleta: 14,
            dias_arquivar: 30,
            carencia_dias: 14,
            intervalo_dias: 7,
            adiamento_inicial_dias: 7,
            ociosidade_min: 30,
        }
    }
}

impl ConfigCurador {
    /// Prende os números em faixas seguras (arquivar sempre depois de obsoleta).
    fn limitada(mut self) -> Self {
        self.dias_obsoleta = self.dias_obsoleta.clamp(1, 365);
        self.dias_arquivar = self.dias_arquivar.clamp(self.dias_obsoleta + 1, 730);
        self.carencia_dias = self.carencia_dias.min(365);
        self.intervalo_dias = self.intervalo_dias.clamp(1, 90);
        self.adiamento_inicial_dias = self.adiamento_inicial_dias.min(90);
        self.ociosidade_min = self.ociosidade_min.clamp(1, 1_440);
        self
    }
}

/// Configuração do módulo Aprendizado.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct ConfigAprendizado {
    pub orcamentos: Orcamentos,
    /// Revisor em segundo plano (AIE-249).
    pub revisor: ConfigRevisor,
    /// Curador de Skills aprendidas (AIE-251).
    pub curador: ConfigCurador,
}

/// Pasta do módulo (`<pasta_dados>\aprendizado`).
pub fn pasta_aprendizado(pasta_dados: &Path) -> PathBuf {
    pasta_dados.join(PASTA_APRENDIZADO)
}

/// Pasta do Registro de mutações (`<pasta_dados>\aprendizado\registro`).
pub fn pasta_registro(pasta_dados: &Path) -> PathBuf {
    pasta_aprendizado(pasta_dados).join(PASTA_REGISTRO)
}

/// Lê a configuração; arquivo ausente ou inválido vira o padrão, e orçamentos fora da faixa são
/// presos aos limites.
pub fn carregar_config(pasta_dados: &Path) -> ConfigAprendizado {
    let caminho = pasta_aprendizado(pasta_dados).join(ARQUIVO_CONFIG);
    let lida = fs::read_to_string(&caminho)
        .ok()
        .and_then(|texto| serde_json::from_str::<ConfigAprendizado>(&texto).ok())
        .unwrap_or_default();
    ConfigAprendizado {
        orcamentos: lida.orcamentos.limitados(),
        revisor: lida.revisor.limitada(),
        curador: lida.curador.limitada(),
    }
}

/// Valida e grava a configuração de forma atômica.
pub fn salvar_config(pasta_dados: &Path, config: &ConfigAprendizado) -> Resultado<()> {
    for (nome, valor) in [
        ("usuario", config.orcamentos.usuario),
        ("global", config.orcamentos.global),
        ("projeto", config.orcamentos.projeto),
    ] {
        if !(ORCAMENTO_MINIMO..=ORCAMENTO_MAXIMO).contains(&valor) {
            return Err(ErroAprendizado::Invalido(format!(
                "o orçamento `{nome}` precisa ficar entre {ORCAMENTO_MINIMO} e {ORCAMENTO_MAXIMO} caracteres (recebido {valor})"
            )));
        }
    }
    config
        .revisor
        .validar()
        .map_err(ErroAprendizado::Invalido)?;
    let config = &ConfigAprendizado {
        curador: config.curador.clone().limitada(),
        ..config.clone()
    };
    let caminho = pasta_aprendizado(pasta_dados).join(ARQUIVO_CONFIG);
    let json = serde_json::to_vec_pretty(config)
        .map_err(|e| ErroAprendizado::Invalido(format!("configuração inválida: {e}")))?;
    gravar_atomico(&caminho, &json).map_err(|e| ErroAprendizado::do_nucleo(&caminho, e))
}

#[cfg(test)]
mod testes {
    use super::*;

    #[test]
    fn config_ausente_usa_padroes() {
        let dir = tempfile::tempdir().unwrap();
        let config = carregar_config(dir.path());
        assert_eq!(config.orcamentos, Orcamentos::default());
    }

    #[test]
    fn salvar_e_carregar_ida_e_volta() {
        let dir = tempfile::tempdir().unwrap();
        let config = ConfigAprendizado {
            orcamentos: Orcamentos {
                usuario: 900,
                global: 3_000,
                projeto: 1_000,
            },
            ..Default::default()
        };
        salvar_config(dir.path(), &config).unwrap();
        assert_eq!(carregar_config(dir.path()), config);
    }

    #[test]
    fn salvar_recusa_orcamento_fora_da_faixa() {
        let dir = tempfile::tempdir().unwrap();
        let mut config = ConfigAprendizado::default();
        config.orcamentos.global = 10;
        assert!(salvar_config(dir.path(), &config).is_err());
    }

    #[test]
    fn carregar_prende_orcamentos_fora_da_faixa() {
        let dir = tempfile::tempdir().unwrap();
        let pasta = pasta_aprendizado(dir.path());
        fs::create_dir_all(&pasta).unwrap();
        fs::write(
            pasta.join(ARQUIVO_CONFIG),
            r#"{"orcamentos": {"usuario": 5, "global": 999999}}"#,
        )
        .unwrap();
        let config = carregar_config(dir.path());
        assert_eq!(config.orcamentos.usuario, ORCAMENTO_MINIMO);
        assert_eq!(config.orcamentos.global, ORCAMENTO_MAXIMO);
        assert_eq!(config.orcamentos.projeto, ORCAMENTO_PROJETO_PADRAO);
    }

    #[test]
    fn revisor_vem_desligado_e_prende_limites() {
        let dir = tempfile::tempdir().unwrap();
        assert!(!carregar_config(dir.path()).revisor.ligado);
        let pasta = pasta_aprendizado(dir.path());
        fs::create_dir_all(&pasta).unwrap();
        fs::write(
            pasta.join(ARQUIVO_CONFIG),
            r#"{"revisor": {"ligado": true, "janela_ociosidade_seg": 1, "limiar_turnos": 0}}"#,
        )
        .unwrap();
        let config = carregar_config(dir.path());
        assert!(config.revisor.ligado);
        assert_eq!(config.revisor.janela_ociosidade_seg, 30);
        assert_eq!(config.revisor.limiar_turnos, 1);
        assert_eq!(config.orcamentos, Orcamentos::default());
    }
}
