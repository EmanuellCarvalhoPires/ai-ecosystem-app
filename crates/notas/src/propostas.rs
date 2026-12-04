//! Armazém em memória de propostas de edição de notas (feitas por IA, decididas pelo usuário).

use std::path::Path;
use std::sync::{Arc, Mutex};

use serde::Serialize;

use crate::caminho::normalizar_relativo;
use crate::erros::{ErroNota, ResultadoNota};
use crate::nota::ler_nota;
use crate::patch::{self, AlteracaoParcial};

/// Tamanho máximo, em bytes, do texto de uma proposta.
pub const LIMITE_TEXTO_PROPOSTA: usize = 1_000_000;
/// Máximo de propostas pendentes ao mesmo tempo.
pub const MAXIMO_PENDENTES: usize = 50;
/// Máximo de caracteres do motivo.
pub const LIMITE_MOTIVO: usize = 500;

/// Uma proposta de novo texto para uma nota.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Proposta {
    pub id: String,
    pub caminho: String,
    pub texto_proposto: String,
    pub versao_base: String,
    pub origem: String,
    pub motivo: Option<String>,
    pub criada_em: String,
}

type Aviso = Arc<dyn Fn(&Proposta) + Send + Sync>;

/// Propostas pendentes.
pub struct Propostas {
    itens: Mutex<Vec<Proposta>>,
    aviso: Mutex<Option<Aviso>>,
}

impl Propostas {
    pub fn nova() -> Arc<Propostas> {
        Arc::new(Propostas {
            itens: Mutex::new(Vec::new()),
            aviso: Mutex::new(None),
        })
    }

    fn itens(&self) -> std::sync::MutexGuard<'_, Vec<Proposta>> {
        self.itens.lock().unwrap_or_else(|e| e.into_inner())
    }

    /// Define a função chamada a cada proposta nova.
    pub fn definir_aviso(&self, aviso: Arc<dyn Fn(&Proposta) + Send + Sync>) {
        *self.aviso.lock().unwrap_or_else(|e| e.into_inner()) = Some(aviso);
    }

    /// Guarda uma proposta nova, substituindo a anterior da mesma nota.
    pub fn adicionar(
        &self,
        cofre: &Path,
        caminho: &str,
        texto: &str,
        origem: &str,
        motivo: Option<&str>,
    ) -> ResultadoNota<Proposta> {
        let texto = texto.replace("\r\n", "\n");
        conferir_tamanho(&texto)?;
        self.registrar(cofre, caminho, origem, motivo, |_| Ok(texto))
            .map(|(proposta, _)| proposta)
    }

    /// Guarda uma proposta gerada por edição parcial (trechos, intervalo de linhas ou
    /// frontmatter), aplicada em memória sobre o texto da nota.
    ///
    /// Se já há uma proposta pendente para a mesma nota, feita sobre a versão atual do disco, o
    /// patch é aplicado sobre o texto dela (as edições parciais se somam); senão, sobre a nota.
    /// Devolve a proposta e se ela somou a uma pendente.
    pub fn adicionar_parcial(
        &self,
        cofre: &Path,
        caminho: &str,
        alteracao: &AlteracaoParcial,
        origem: &str,
        motivo: Option<&str>,
    ) -> ResultadoNota<(Proposta, bool)> {
        self.registrar(cofre, caminho, origem, motivo, |base| {
            let texto = patch::aplicar(base, alteracao)?;
            conferir_tamanho(&texto)?;
            Ok(texto)
        })
    }

    /// Lê a nota, gera o texto proposto a partir da base e guarda a proposta.
    fn registrar(
        &self,
        cofre: &Path,
        caminho: &str,
        origem: &str,
        motivo: Option<&str>,
        gerar: impl FnOnce(&str) -> ResultadoNota<String>,
    ) -> ResultadoNota<(Proposta, bool)> {
        let caminho = normalizar_relativo(caminho)?;
        // Leitura de disco fora do Mutex.
        let nota = ler_nota(cofre, &caminho)?;
        let pendente = self
            .itens()
            .iter()
            .find(|p| p.caminho == caminho && p.versao_base == nota.versao)
            .map(|p| p.texto_proposto.clone());
        let somada = pendente.is_some();
        let texto = gerar(pendente.as_deref().unwrap_or(&nota.texto))?;
        if texto == nota.texto {
            return Err(ErroNota::Limite(
                "Nada a propor: o texto é igual ao da nota.".to_string(),
            ));
        }
        let motivo = motivo
            .map(|m| m.trim().chars().take(LIMITE_MOTIVO).collect::<String>())
            .filter(|m| !m.is_empty());
        let proposta = Proposta {
            id: uuid::Uuid::new_v4().to_string(),
            caminho: caminho.clone(),
            texto_proposto: texto,
            versao_base: nota.versao,
            origem: origem.to_string(),
            motivo,
            criada_em: chrono::Utc::now().to_rfc3339(),
        };
        {
            let mut itens = self.itens();
            let de_outras = itens.iter().filter(|p| p.caminho != caminho).count();
            if de_outras >= MAXIMO_PENDENTES {
                return Err(ErroNota::Limite(
                    "Há propostas demais pendentes. Peça ao usuário para decidir as anteriores."
                        .to_string(),
                ));
            }
            itens.retain(|p| p.caminho != caminho);
            itens.push(proposta.clone());
        }
        let aviso = self.aviso.lock().unwrap_or_else(|e| e.into_inner()).clone();
        if let Some(aviso) = aviso {
            aviso(&proposta);
        }
        Ok((proposta, somada))
    }

    /// Lista as propostas, da mais antiga à mais nova.
    pub fn listar(&self, caminho: Option<&str>) -> Vec<Proposta> {
        match caminho {
            None => self.itens().clone(),
            Some(c) => match normalizar_relativo(c) {
                Ok(n) => self
                    .itens()
                    .iter()
                    .filter(|p| p.caminho == n)
                    .cloned()
                    .collect(),
                Err(_) => Vec::new(),
            },
        }
    }

    pub fn obter(&self, id: &str) -> Option<Proposta> {
        self.itens().iter().find(|p| p.id == id).cloned()
    }

    /// Remove a proposta; devolve se ela existia.
    pub fn descartar(&self, id: &str) -> bool {
        let mut itens = self.itens();
        let antes = itens.len();
        itens.retain(|p| p.id != id);
        itens.len() != antes
    }

    pub fn total(&self) -> usize {
        self.itens().len()
    }
}

fn conferir_tamanho(texto: &str) -> ResultadoNota<()> {
    if texto.len() > LIMITE_TEXTO_PROPOSTA {
        return Err(ErroNota::Limite(
            "A proposta passa de 1.000.000 bytes.".to_string(),
        ));
    }
    Ok(())
}
