//! Rotas dos módulos (modulos.json): plugin, sombra ou serviço. Módulos que só existem no app
//! (sem plugin no Obsidian) têm sempre o destino serviço.

use std::collections::BTreeMap;
use std::fs;
use std::io::ErrorKind;
use std::path::Path;

use serde::{Deserialize, Serialize};

use crate::erros::{ErroNucleo, Resultado};
use crate::pastas::{gravar_atomico, ARQUIVO_MODULOS};

/// Para onde a chamada de um módulo é enviada.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Destino {
    Plugin,
    Sombra,
    Servico,
}

/// Módulos já portados para o núcleo (M2: Vault Search, M3: Environment Keys, M5: AI Log Manager,
/// M6: AI Ecosystem Scripts, M7: AI Kanban e AI Templates, ADR 0009: AI Git Tools).
pub const MODULOS_PORTADOS: &[&str] = &[
    "ai-vault-search",
    "environment-variables",
    "ai-log-manager",
    "ai-ecosystem-scripts",
    "ai-kanban",
    "ai-templates",
    "ai-git-tools",
];

/// Módulos que só existem no app, sem plugin no Obsidian (M11: AI Ecosystem Notas; AIE-47:
/// Sticky Notes e Foco; AIE-211: Grafo de código; ADR 0009 / AIE-234: AI Git Tools, cujo plugin
/// do Obsidian foi descontinuado; AIE-235: Notificações do app). O destino deles é sempre serviço.
pub const MODULOS_SO_NO_APP: &[&str] = &[
    "ai-ecosystem-notas",
    "ai-ecosystem-notificacoes",
    "ai-ecosystem-sticky",
    "ai-ecosystem-codigo",
    "ai-git-tools",
];

/// Módulos do plugin do Obsidian que não têm rota configurável no app (ex.: `ai-ecosystem`, cujas
/// tools de descoberta `tools_find` e `tools_describe` são atendidas direto pelo porteiro, em
/// `indice_tools`, e as demais — `tela_*`, setup guiado,
/// diagnóstico — não fazem parte do app).
pub const MODULOS_SEM_ROTA: &[&str] = &["ai-ecosystem"];

/// Diz se o módulo só existe no app (não tem plugin no Obsidian).
pub fn so_no_app(modulo: &str) -> bool {
    MODULOS_SO_NO_APP.contains(&modulo)
}

/// Diz se o módulo fica fora da lista de rotas configuráveis.
pub fn sem_rota(modulo: &str) -> bool {
    MODULOS_SEM_ROTA.contains(&modulo)
}

/// Diz se o módulo já foi portado para o núcleo (os módulos só no app contam como portados).
pub fn esta_portado(modulo: &str) -> bool {
    MODULOS_PORTADOS.contains(&modulo) || so_no_app(modulo)
}

/// Mapa de módulo para destino, gravado em modulos.json como objeto JSON simples.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(transparent)]
pub struct Rotas {
    mapa: BTreeMap<String, Destino>,
}

impl Rotas {
    /// Lê <pasta_dados>\modulos.json. Arquivo ausente vale como mapa vazio.
    pub fn carregar(pasta_dados: &Path) -> Resultado<Rotas> {
        let caminho = pasta_dados.join(ARQUIVO_MODULOS);
        let texto = match fs::read_to_string(&caminho) {
            Ok(texto) => texto,
            Err(erro) if erro.kind() == ErrorKind::NotFound => return Ok(Rotas::default()),
            Err(erro) => return Err(ErroNucleo::arquivo(&caminho)(erro)),
        };
        serde_json::from_str(&texto).map_err(|erro| ErroNucleo::ConfigInvalida {
            caminho,
            detalhe: format!("{erro}. Corrija o arquivo ou apague-o para voltar ao padrão"),
        })
    }

    /// Grava o mapa em <pasta_dados>\modulos.json, de forma atômica.
    pub fn salvar(&self, pasta_dados: &Path) -> Resultado<()> {
        let caminho = pasta_dados.join(ARQUIVO_MODULOS);
        let conteudo =
            serde_json::to_vec_pretty(self).map_err(|erro| ErroNucleo::ConfigInvalida {
                caminho: caminho.clone(),
                detalhe: erro.to_string(),
            })?;
        gravar_atomico(&caminho, &conteudo)
    }

    /// Destino do módulo. O app responde sozinho: plugin e sombra do Obsidian não existem mais.
    pub fn destino(&self, _modulo: &str) -> Destino {
        Destino::Servico
    }

    /// Define o destino de um módulo. Só módulos portados aceitam destino diferente de Plugin;
    /// módulos só no app aceitam apenas Servico.
    pub fn definir(&mut self, modulo: &str, destino: Destino) -> Resultado<()> {
        if so_no_app(modulo) && destino != Destino::Servico {
            return Err(ErroNucleo::SoNoApp(modulo.to_string()));
        }
        if destino != Destino::Plugin && !esta_portado(modulo) {
            return Err(ErroNucleo::DestinoIndisponivel(modulo.to_string()));
        }
        self.mapa.insert(modulo.to_string(), destino);
        Ok(())
    }

    /// Acrescenta os módulos que faltam, sempre como serviço.
    /// Ignora módulos sem rota configurável. Devolve se algo mudou.
    pub fn completar(&mut self, modulos: &[String]) -> bool {
        let mut mudou = false;
        for modulo in modulos {
            if sem_rota(modulo) {
                continue;
            }
            if !self.mapa.contains_key(modulo) {
                self.mapa.insert(modulo.clone(), Destino::Servico);
                mudou = true;
            }
        }
        mudou
    }

    /// Lista os módulos com o destino efetivo, em ordem alfabética, omitindo módulos sem rota.
    pub fn listar(&self) -> Vec<(String, Destino)> {
        self.mapa
            .keys()
            .filter(|modulo| !sem_rota(modulo))
            .map(|modulo| (modulo.clone(), self.destino(modulo)))
            .collect()
    }
}

#[cfg(test)]
mod testes {
    use super::*;

    #[test]
    fn modulo_ausente_vale_servico() {
        assert_eq!(Rotas::default().destino("ai-kanban"), Destino::Servico);
    }

    #[test]
    fn completar_acrescenta_e_informa_mudanca() {
        let mut rotas = Rotas::default();
        let modulos = vec!["ai-kanban".to_string(), "ai-git-tools".to_string()];
        assert!(rotas.completar(&modulos));
        assert!(!rotas.completar(&modulos));
        assert_eq!(rotas.listar().len(), 2);
    }

    #[test]
    fn salvar_e_carregar_mantem_o_mapa() {
        let pasta = tempfile::tempdir().unwrap();
        let mut rotas = Rotas::default();
        rotas.completar(&["ai-kanban".to_string()]);
        rotas.definir("ai-git-tools", Destino::Servico).unwrap();
        rotas.salvar(pasta.path()).unwrap();

        let texto = fs::read_to_string(pasta.path().join(ARQUIVO_MODULOS)).unwrap();
        let valor: serde_json::Value = serde_json::from_str(&texto).unwrap();
        assert_eq!(valor["ai-kanban"], "servico");
        assert_eq!(valor["ai-git-tools"], "servico");

        assert_eq!(Rotas::carregar(pasta.path()).unwrap(), rotas);
    }

    #[test]
    fn arquivo_ausente_da_rotas_vazias() {
        let pasta = tempfile::tempdir().unwrap();
        assert!(Rotas::carregar(pasta.path()).unwrap().listar().is_empty());
    }

    #[test]
    fn definir_sombra_em_modulo_nao_portado_da_erro() {
        let mut rotas = Rotas::default();
        let erro = rotas
            .definir("modulo-nao-portado", Destino::Sombra)
            .unwrap_err();
        assert!(matches!(erro, ErroNucleo::DestinoIndisponivel(m) if m == "modulo-nao-portado"));
    }

    #[test]
    fn valor_salvo_de_modulo_nao_portado_volta_para_plugin() {
        let pasta = tempfile::tempdir().unwrap();
        fs::write(
            pasta.path().join(ARQUIVO_MODULOS),
            r#"{"modulo-nao-portado":"servico"}"#,
        )
        .unwrap();
        let rotas = Rotas::carregar(pasta.path()).unwrap();
        assert_eq!(rotas.destino("modulo-nao-portado"), Destino::Servico);
    }

    #[test]
    fn vault_search_aceita_servico() {
        let mut rotas = Rotas::default();
        rotas.definir("ai-vault-search", Destino::Servico).unwrap();
        assert_eq!(rotas.destino("ai-vault-search"), Destino::Servico);
        assert!(esta_portado("ai-vault-search"));
        assert!(!esta_portado("modulo-nao-portado"));
    }

    #[test]
    fn environment_variables_aceita_servico_e_esta_portado() {
        let mut rotas = Rotas::default();
        rotas
            .definir("environment-variables", Destino::Servico)
            .unwrap();
        assert_eq!(rotas.destino("environment-variables"), Destino::Servico);
        assert!(esta_portado("environment-variables"));
    }

    #[test]
    fn git_tools_e_notificacoes_sao_nativos_so_no_app() {
        assert!(esta_portado("ai-git-tools"));
        assert!(so_no_app("ai-git-tools"));
        assert!(esta_portado("ai-ecosystem-notificacoes"));
        assert!(so_no_app("ai-ecosystem-notificacoes"));
        let mut rotas = Rotas::default();
        assert_eq!(rotas.destino("ai-git-tools"), Destino::Servico);
        assert_eq!(rotas.destino("ai-ecosystem-notificacoes"), Destino::Servico);
        rotas.definir("ai-git-tools", Destino::Servico).unwrap();
        assert_eq!(rotas.destino("ai-git-tools"), Destino::Servico);
        let erro_plugin = rotas.definir("ai-git-tools", Destino::Plugin).unwrap_err();
        assert!(matches!(erro_plugin, ErroNucleo::SoNoApp(m) if m == "ai-git-tools"));
        let erro_nao_portado = rotas
            .definir("plugin-externo-desconhecido", Destino::Sombra)
            .unwrap_err();
        assert!(
            matches!(erro_nao_portado, ErroNucleo::DestinoIndisponivel(m) if m == "plugin-externo-desconhecido")
        );
    }

    #[test]
    fn modulos_json_antigo_com_git_em_plugin_vira_servico_e_desconhecido_cai_em_plugin() {
        let pasta = tempfile::tempdir().unwrap();
        fs::write(
            pasta.path().join(ARQUIVO_MODULOS),
            r#"{"ai-git-tools":"plugin","plugin-externo":"sombra","ai-kanban":"servico"}"#,
        )
        .unwrap();
        let rotas = Rotas::carregar(pasta.path()).unwrap();
        assert_eq!(rotas.destino("ai-git-tools"), Destino::Servico);
        assert_eq!(rotas.destino("plugin-externo"), Destino::Servico);
        assert_eq!(rotas.destino("ai-kanban"), Destino::Servico);
        let listadas = rotas.listar();
        assert!(listadas.contains(&("ai-git-tools".to_string(), Destino::Servico)));
        assert!(listadas.contains(&("plugin-externo".to_string(), Destino::Servico)));
    }

    #[test]
    fn rotas_inclui_log_manager() {
        assert!(esta_portado("ai-log-manager"));
    }

    #[test]
    fn rotas_inclui_scripts() {
        assert!(esta_portado("ai-ecosystem-scripts"));
    }

    #[test]
    fn rotas_inclui_kanban_e_templates() {
        assert!(esta_portado("ai-kanban"));
        assert!(esta_portado("ai-templates"));
        let mut rotas = Rotas::default();
        rotas.definir("ai-kanban", Destino::Servico).unwrap();
        rotas.definir("ai-templates", Destino::Sombra).unwrap();
        assert_eq!(rotas.destino("ai-kanban"), Destino::Servico);
        assert_eq!(rotas.destino("ai-templates"), Destino::Servico);
    }

    #[test]
    fn modulo_so_no_app_vale_servico_sem_entrada() {
        assert!(so_no_app("ai-ecosystem-notas"));
        assert!(so_no_app("ai-ecosystem-sticky"));
        assert_eq!(
            Rotas::default().destino("ai-ecosystem-sticky"),
            Destino::Servico
        );
        assert!(esta_portado("ai-ecosystem-notas"));
        assert!(!so_no_app("ai-kanban"));
        let rotas = Rotas::default();
        assert_eq!(rotas.destino("ai-ecosystem-notas"), Destino::Servico);

        // Mesmo um valor gravado à mão como plugin não muda o destino.
        let pasta = tempfile::tempdir().unwrap();
        fs::write(
            pasta.path().join(ARQUIVO_MODULOS),
            r#"{"ai-ecosystem-notas":"plugin"}"#,
        )
        .unwrap();
        let rotas = Rotas::carregar(pasta.path()).unwrap();
        assert_eq!(rotas.destino("ai-ecosystem-notas"), Destino::Servico);
        assert!(rotas
            .listar()
            .contains(&("ai-ecosystem-notas".to_string(), Destino::Servico)));
    }

    #[test]
    fn definir_plugin_em_modulo_so_no_app_da_erro() {
        let mut rotas = Rotas::default();
        let erro = rotas
            .definir("ai-ecosystem-notas", Destino::Plugin)
            .unwrap_err();
        assert!(matches!(erro, ErroNucleo::SoNoApp(ref m) if m == "ai-ecosystem-notas"));
        assert_eq!(
            erro.to_string(),
            "O módulo ai-ecosystem-notas só existe no app: o destino dele é sempre serviço."
        );
        let erro = rotas
            .definir("ai-ecosystem-notas", Destino::Sombra)
            .unwrap_err();
        assert!(matches!(erro, ErroNucleo::SoNoApp(m) if m == "ai-ecosystem-notas"));
        rotas
            .definir("ai-ecosystem-notas", Destino::Servico)
            .unwrap();
        assert_eq!(rotas.destino("ai-ecosystem-notas"), Destino::Servico);
    }

    #[test]
    fn completar_poe_servico_no_modulo_so_no_app() {
        let mut rotas = Rotas::default();
        let modulos = vec!["ai-ecosystem-notas".to_string(), "ai-kanban".to_string()];
        assert!(rotas.completar(&modulos));
        assert_eq!(
            rotas.mapa.get("ai-ecosystem-notas"),
            Some(&Destino::Servico)
        );
        assert_eq!(rotas.mapa.get("ai-kanban"), Some(&Destino::Servico));
        let pasta = tempfile::tempdir().unwrap();
        rotas.salvar(pasta.path()).unwrap();
        let texto = fs::read_to_string(pasta.path().join(ARQUIVO_MODULOS)).unwrap();
        let valor: serde_json::Value = serde_json::from_str(&texto).unwrap();
        assert_eq!(valor["ai-ecosystem-notas"], "servico");
    }

    #[test]
    fn ai_ecosystem_fica_fora_das_rotas() {
        assert!(sem_rota("ai-ecosystem"));
        assert!(!sem_rota("ai-ecosystem-scripts"));

        let mut rotas = Rotas::default();
        assert!(!rotas.completar(&["ai-ecosystem".to_string()]));
        assert!(rotas.listar().is_empty());

        // Mesmo que modulos.json já tenha "ai-ecosystem" gravado, ele não aparece na listagem.
        let pasta = tempfile::tempdir().unwrap();
        fs::write(
            pasta.path().join(ARQUIVO_MODULOS),
            r#"{"ai-ecosystem":"plugin","ai-kanban":"servico"}"#,
        )
        .unwrap();
        let carregadas = Rotas::carregar(pasta.path()).unwrap();
        assert_eq!(
            carregadas.listar(),
            vec![("ai-kanban".to_string(), Destino::Servico)]
        );
    }

    #[test]
    fn arquivo_invalido_da_erro() {
        let pasta = tempfile::tempdir().unwrap();
        fs::write(pasta.path().join(ARQUIVO_MODULOS), "{lixo").unwrap();
        let erro = Rotas::carregar(pasta.path()).unwrap_err();
        assert!(matches!(erro, ErroNucleo::ConfigInvalida { .. }));
    }
}
