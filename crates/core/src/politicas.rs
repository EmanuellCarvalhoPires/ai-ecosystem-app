//! Motor de políticas por tool e por projeto (politicas.json).

use std::fs;
use std::io::ErrorKind;
use std::path::Path;

use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::erros::{ErroNucleo, Resultado};
use crate::pastas::{gravar_atomico, ARQUIVO_POLITICAS};

/// Versão do formato do arquivo de políticas.
const VERSAO_ARQUIVO: u32 = 1;

/// Chaves dos argumentos que indicam o projeto da chamada, em ordem de preferência.
const CHAVES_DE_PROJETO: &[&str] = &[
    "repo",
    "repositorio",
    "projeto",
    "cwd",
    "pasta",
    "caminho",
    "path",
];

/// O que fazer quando uma regra casa.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Acao {
    Permitir,
    Aprovar,
    Negar,
}

impl Acao {
    /// Precedência: Negar vence Aprovar, que vence Permitir.
    fn precedencia(self) -> u8 {
        match self {
            Acao::Permitir => 0,
            Acao::Aprovar => 1,
            Acao::Negar => 2,
        }
    }
}

/// Uma regra de política.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Regra {
    pub id: String,
    pub tool: String,
    pub projeto: Option<String>,
    pub acao: Acao,
    pub descricao: Option<String>,
}

/// Dados para criar uma regra.
#[derive(Debug, Clone, Deserialize)]
pub struct NovaRegra {
    pub tool: String,
    pub projeto: Option<String>,
    pub acao: Acao,
    pub descricao: Option<String>,
}

#[derive(Serialize, Deserialize)]
struct ArquivoPoliticas {
    #[serde(default)]
    versao: u32,
    #[serde(default)]
    regras: Vec<Regra>,
}

/// Conjunto de regras. Sem regras, tudo é permitido.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Politicas {
    regras: Vec<Regra>,
}

/// Texto sem espaços nas pontas; vazio vira None.
fn texto_opcional(valor: Option<String>) -> Option<String> {
    valor
        .map(|v| v.trim().to_string())
        .filter(|v| !v.is_empty())
}

impl Politicas {
    /// Lê <pasta_dados>\politicas.json. Arquivo ausente vale como sem regras.
    pub fn carregar(pasta_dados: &Path) -> Resultado<Politicas> {
        let caminho = pasta_dados.join(ARQUIVO_POLITICAS);
        let texto = match fs::read_to_string(&caminho) {
            Ok(texto) => texto,
            Err(erro) if erro.kind() == ErrorKind::NotFound => return Ok(Politicas::default()),
            Err(erro) => return Err(ErroNucleo::arquivo(&caminho)(erro)),
        };
        let arquivo: ArquivoPoliticas =
            serde_json::from_str(&texto).map_err(|erro| ErroNucleo::ConfigInvalida {
                caminho,
                detalhe: format!("{erro}. Corrija o arquivo ou apague-o para remover as regras"),
            })?;
        Ok(Politicas {
            regras: arquivo.regras,
        })
    }

    /// Grava as regras em <pasta_dados>\politicas.json, de forma atômica.
    pub fn salvar(&self, pasta_dados: &Path) -> Resultado<()> {
        let caminho = pasta_dados.join(ARQUIVO_POLITICAS);
        let arquivo = ArquivoPoliticas {
            versao: VERSAO_ARQUIVO,
            regras: self.regras.clone(),
        };
        let conteudo =
            serde_json::to_vec_pretty(&arquivo).map_err(|erro| ErroNucleo::ConfigInvalida {
                caminho: caminho.clone(),
                detalhe: erro.to_string(),
            })?;
        gravar_atomico(&caminho, &conteudo)
    }

    pub fn regras(&self) -> &[Regra] {
        &self.regras
    }

    /// Cria uma regra nova com id curto e a acrescenta ao fim da lista.
    pub fn adicionar(&mut self, nova: NovaRegra) -> Resultado<Regra> {
        let tool = nova.tool.trim().to_string();
        if tool.is_empty() {
            return Err(ErroNucleo::RegraInvalida(
                "o padrão da tool não pode ficar vazio".to_string(),
            ));
        }
        let id: String = uuid::Uuid::new_v4()
            .simple()
            .to_string()
            .chars()
            .take(8)
            .collect();
        let regra = Regra {
            id,
            tool,
            projeto: texto_opcional(nova.projeto),
            acao: nova.acao,
            descricao: texto_opcional(nova.descricao),
        };
        self.regras.push(regra.clone());
        Ok(regra)
    }

    /// Edita uma regra existente pelo id mantendo sua posição na lista.
    pub fn editar(&mut self, id: &str, alterada: NovaRegra) -> Resultado<Regra> {
        let tool = alterada.tool.trim().to_string();
        if tool.is_empty() {
            return Err(ErroNucleo::RegraInvalida(
                "o padrão da tool não pode ficar vazio".to_string(),
            ));
        }
        let Some(regra) = self.regras.iter_mut().find(|r| r.id == id) else {
            return Err(ErroNucleo::RegraInvalida(format!(
                "regra não encontrada: {id}"
            )));
        };
        regra.tool = tool;
        regra.projeto = texto_opcional(alterada.projeto);
        regra.acao = alterada.acao;
        regra.descricao = texto_opcional(alterada.descricao);
        Ok(regra.clone())
    }

    /// Remove a regra pelo id. Devolve se ela existia.
    pub fn remover(&mut self, id: &str) -> bool {
        let antes = self.regras.len();
        self.regras.retain(|r| r.id != id);
        self.regras.len() != antes
    }

    /// Regra que vale para a chamada: entre as que casam, a de maior precedência
    /// (Negar > Aprovar > Permitir; empate fica com a primeira). None significa permitido.
    pub fn avaliar(&self, tool: &str, projeto: Option<&str>) -> Option<&Regra> {
        let mut escolhida: Option<&Regra> = None;
        for regra in &self.regras {
            if !casa_padrao(&regra.tool, tool) {
                continue;
            }
            let projeto_casa = match (&regra.projeto, projeto) {
                (None, _) => true,
                (Some(padrao), Some(valor)) => casa_padrao(padrao, valor),
                (Some(_), None) => false,
            };
            if !projeto_casa {
                continue;
            }
            let vence = match escolhida {
                None => true,
                Some(atual) => regra.acao.precedencia() > atual.acao.precedencia(),
            };
            if vence {
                escolhida = Some(regra);
            }
        }
        escolhida
    }
}

/// Forma comparável: minúsculas e "/" tratado como "\\".
fn forma_de_caminho(texto: &str) -> Vec<char> {
    texto
        .to_lowercase()
        .chars()
        .map(|c| if c == '/' { '\\' } else { c })
        .collect()
}

/// Compara o valor com o padrão sem diferenciar maiúsculas, tratando "/" como "\\".
/// "*" casa qualquer sequência, inclusive vazia; não existe outro curinga.
pub fn casa_padrao(padrao: &str, valor: &str) -> bool {
    let p = forma_de_caminho(padrao);
    let v = forma_de_caminho(valor);
    let (mut i, mut j) = (0, 0);
    let mut ultimo_asterisco: Option<usize> = None;
    let mut retomada = 0;
    while j < v.len() {
        if i < p.len() && p[i] == '*' {
            ultimo_asterisco = Some(i);
            retomada = j;
            i += 1;
        } else if i < p.len() && p[i] == v[j] {
            i += 1;
            j += 1;
        } else if let Some(asterisco) = ultimo_asterisco {
            retomada += 1;
            j = retomada;
            i = asterisco + 1;
        } else {
            return false;
        }
    }
    while i < p.len() && p[i] == '*' {
        i += 1;
    }
    i == p.len()
}

/// Projeto da chamada: primeiro texto não vazio entre as chaves conhecidas dos argumentos.
pub fn projeto_dos_args(args: &Value) -> Option<String> {
    CHAVES_DE_PROJETO.iter().find_map(|chave| {
        args.get(*chave)
            .and_then(|v| v.as_str())
            .filter(|texto| !texto.is_empty())
            .map(str::to_string)
    })
}

#[cfg(test)]
mod testes {
    use super::*;
    use serde_json::json;

    fn nova(tool: &str, projeto: Option<&str>, acao: Acao) -> NovaRegra {
        NovaRegra {
            tool: tool.to_string(),
            projeto: projeto.map(str::to_string),
            acao,
            descricao: None,
        }
    }

    #[test]
    fn sem_regras_nao_ha_decisao() {
        assert!(Politicas::default().avaliar("git_status", None).is_none());
    }

    #[test]
    fn padrao_com_asterisco() {
        assert!(casa_padrao("git_*", "git_status"));
        assert!(!casa_padrao("git_*", "kanban_x"));
        assert!(casa_padrao("*", ""));
        assert!(casa_padrao("a*c*e", "abcde"));
        assert!(!casa_padrao("git", "git_status"));
        assert!(casa_padrao("GIT_status", "git_STATUS"));
    }

    #[test]
    fn negar_vence_permitir() {
        let mut p = Politicas::default();
        p.adicionar(nova("git_*", None, Acao::Permitir)).unwrap();
        p.adicionar(nova("git_push", None, Acao::Negar)).unwrap();
        assert_eq!(p.avaliar("git_push", None).unwrap().acao, Acao::Negar);
        assert_eq!(p.avaliar("git_status", None).unwrap().acao, Acao::Permitir);
    }

    #[test]
    fn aprovar_vence_permitir() {
        let mut p = Politicas::default();
        p.adicionar(nova("*", None, Acao::Permitir)).unwrap();
        p.adicionar(nova("git_commit", None, Acao::Aprovar))
            .unwrap();
        assert_eq!(p.avaliar("git_commit", None).unwrap().acao, Acao::Aprovar);
    }

    #[test]
    fn empate_fica_com_a_primeira() {
        let mut p = Politicas::default();
        let primeira = p.adicionar(nova("git_*", None, Acao::Aprovar)).unwrap();
        p.adicionar(nova("git_status", None, Acao::Aprovar))
            .unwrap();
        assert_eq!(p.avaliar("git_status", None).unwrap().id, primeira.id);
    }

    #[test]
    fn regra_com_projeto() {
        let mut p = Politicas::default();
        p.adicionar(nova("*", Some("C:/repos/*"), Acao::Negar))
            .unwrap();
        assert!(p.avaliar("git_status", Some("c:\\repos\\app")).is_some());
        assert!(p.avaliar("git_status", Some("d:\\outro")).is_none());
        assert!(p.avaliar("git_status", None).is_none());
    }

    #[test]
    fn adicionar_valida_e_normaliza() {
        let mut p = Politicas::default();
        let erro = p.adicionar(nova("  ", None, Acao::Negar)).unwrap_err();
        assert!(matches!(erro, ErroNucleo::RegraInvalida(_)));

        let regra = p
            .adicionar(NovaRegra {
                tool: " git_* ".to_string(),
                projeto: Some("  ".to_string()),
                acao: Acao::Aprovar,
                descricao: Some(String::new()),
            })
            .unwrap();
        assert_eq!(regra.tool, "git_*");
        assert_eq!(regra.projeto, None);
        assert_eq!(regra.descricao, None);
        assert_eq!(regra.id.len(), 8);
        assert!(regra.id.chars().all(|c| c.is_ascii_hexdigit()));
    }

    #[test]
    fn remover_devolve_se_existia() {
        let mut p = Politicas::default();
        let regra = p.adicionar(nova("git_*", None, Acao::Negar)).unwrap();
        assert!(p.remover(&regra.id));
        assert!(!p.remover(&regra.id));
        assert!(p.regras().is_empty());
    }

    #[test]
    fn editar_atualiza_regra_mantendo_id_e_posicao() {
        let mut p = Politicas::default();
        let r1 = p.adicionar(nova("git_*", None, Acao::Permitir)).unwrap();
        let r2 = p
            .adicionar(nova("jira_*", Some("ProjA"), Acao::Aprovar))
            .unwrap();

        let editada = p
            .editar(
                &r1.id,
                NovaRegra {
                    tool: " git_push ".to_string(),
                    projeto: Some(" Clonador* ".to_string()),
                    acao: Acao::Negar,
                    descricao: Some(" Bloquear push ".to_string()),
                },
            )
            .unwrap();

        assert_eq!(editada.id, r1.id);
        assert_eq!(editada.tool, "git_push");
        assert_eq!(editada.projeto.as_deref(), Some("Clonador*"));
        assert_eq!(editada.acao, Acao::Negar);
        assert_eq!(editada.descricao.as_deref(), Some("Bloquear push"));
        assert_eq!(p.regras().len(), 2);
        assert_eq!(p.regras()[0], editada);
        assert_eq!(p.regras()[1], r2);

        let err_vazia = p
            .editar(&r1.id, nova("   ", None, Acao::Permitir))
            .unwrap_err();
        assert!(matches!(err_vazia, ErroNucleo::RegraInvalida(_)));

        let err_inexistente = p
            .editar("inexistente", nova("git_*", None, Acao::Permitir))
            .unwrap_err();
        assert!(matches!(err_inexistente, ErroNucleo::RegraInvalida(_)));
    }

    #[test]
    fn salvar_e_carregar_mantem_as_regras() {
        let pasta = tempfile::tempdir().unwrap();
        let mut p = Politicas::default();
        p.adicionar(nova("git_*", Some("C:/repos/*"), Acao::Aprovar))
            .unwrap();
        p.adicionar(nova("kanban_*", None, Acao::Negar)).unwrap();
        p.salvar(pasta.path()).unwrap();

        let texto = fs::read_to_string(pasta.path().join(ARQUIVO_POLITICAS)).unwrap();
        let valor: Value = serde_json::from_str(&texto).unwrap();
        assert_eq!(valor["versao"], 1);

        let carregado = Politicas::carregar(pasta.path()).unwrap();
        assert_eq!(carregado.regras(), p.regras());
    }

    #[test]
    fn arquivo_ausente_ou_invalido() {
        let pasta = tempfile::tempdir().unwrap();
        assert!(Politicas::carregar(pasta.path())
            .unwrap()
            .regras()
            .is_empty());
        fs::write(pasta.path().join(ARQUIVO_POLITICAS), "{lixo").unwrap();
        assert!(matches!(
            Politicas::carregar(pasta.path()).unwrap_err(),
            ErroNucleo::ConfigInvalida { .. }
        ));
    }

    #[test]
    fn projeto_dos_args_prefere_repo() {
        let args = json!({"caminho": "C:/b", "repo": "C:/a", "path": "C:/c"});
        assert_eq!(projeto_dos_args(&args), Some("C:/a".to_string()));
        let args = json!({"repo": "", "caminho": "C:/b"});
        assert_eq!(projeto_dos_args(&args), Some("C:/b".to_string()));
        assert_eq!(projeto_dos_args(&json!({"x": 1})), None);
    }
}
