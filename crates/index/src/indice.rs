//! Índice BM25 com pesos por campo (porte de indice-bm25.ts).
//! Índice invertido em memória, pontuado com BM25 e com peso por campo (título > tags > up > corpo).
//! Puro: não lê disco. Quem o mantém em dia com o cofre é o índice do cofre.

use std::collections::{HashMap, HashSet};

use serde::{Deserialize, Serialize};

use crate::texto::tokenizar;

/// Campos de um documento, já como texto.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct CamposDocumento {
    pub titulo: String,
    pub tags: String,
    pub up: String,
    pub corpo: String,
    /// Linhas de seções prioritárias (decisões, estado atual): pesam mais que o corpo.
    pub prioritario: String,
    /// Linhas invalidadas: indexadas à parte para a consulta incluir ou pular sem reconstruir.
    pub invalidado: String,
}

/// Um termo da consulta. Cada variante é uma palavra normalizada; variantes vazias são ignoradas.
pub struct TermoConsulta {
    pub variantes: Vec<String>,
    /// Regex de palavra inteira pré-compilada para o modo exato (usada fora do índice).
    pub regex_exato: Option<regex::Regex>,
}

/// Opções de `IndiceBm25::pontuar`.
pub struct OpcoesPontuacao<'a> {
    pub exato: bool,
    /// Restringe os ids devolvidos (df e N continuam globais).
    pub candidatos: Option<&'a HashSet<String>>,
    /// Conta também o campo invalidado.
    pub incluir_invalidados: bool,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Campo {
    Titulo,
    Tags,
    Up,
    Corpo,
    Prioritario,
    Invalidado,
}

impl Campo {
    fn texto(self, campos: &CamposDocumento) -> &str {
        match self {
            Campo::Titulo => &campos.titulo,
            Campo::Tags => &campos.tags,
            Campo::Up => &campos.up,
            Campo::Corpo => &campos.corpo,
            Campo::Prioritario => &campos.prioritario,
            Campo::Invalidado => &campos.invalidado,
        }
    }
}

/// Campos na ordem do plugin, com o peso de cada um.
const PESOS: [(Campo, f64); 6] = [
    (Campo::Titulo, 3.0),
    (Campo::Tags, 1.5),
    (Campo::Up, 1.0),
    (Campo::Corpo, 1.0),
    (Campo::Prioritario, 1.5),
    (Campo::Invalidado, 1.0),
];
const K1: f64 = 1.2;
const B: f64 = 0.75;

struct DocumentoIndexado {
    comprimento: usize,
    comprimento_inv: usize,
    tokens: Vec<String>,
    tokens_inv: Vec<String>,
}

/// token → (id do documento → frequência ponderada).
type Invertido = HashMap<String, HashMap<String, f64>>;
/// Prefixo de 1 a 3 caracteres → tokens do vocabulário que começam com ele.
type Prefixos = HashMap<String, HashSet<String>>;

/// Os primeiros `maximo` caracteres do texto (ou ele todo, se for mais curto).
fn prefixo(texto: &str, maximo: usize) -> &str {
    match texto.char_indices().nth(maximo) {
        Some((i, _)) => &texto[..i],
        None => texto,
    }
}

fn chave_prefixo(token: &str) -> &str {
    prefixo(token, 3)
}

/// Grava as frequências de um documento no índice invertido e no mapa de prefixos.
fn gravar(id: &str, origem: &[(String, f64)], destino: &mut Invertido, mapa_pref: &mut Prefixos) {
    for (token, peso) in origem {
        let por_doc = destino.entry(token.clone()).or_insert_with(|| {
            mapa_pref
                .entry(chave_prefixo(token).to_string())
                .or_default()
                .insert(token.clone());
            HashMap::new()
        });
        por_doc.insert(id.to_string(), *peso);
    }
}

/// Tira o documento do índice invertido e apaga tokens e prefixos que ficarem vazios.
fn limpar(id: &str, tokens: &[String], mapa: &mut Invertido, mapa_pref: &mut Prefixos) {
    for token in tokens {
        let Some(por_doc) = mapa.get_mut(token) else {
            continue;
        };
        por_doc.remove(id);
        if por_doc.is_empty() {
            mapa.remove(token);
            let pref = chave_prefixo(token);
            if let Some(grupo) = mapa_pref.get_mut(pref) {
                grupo.remove(token);
                if grupo.is_empty() {
                    mapa_pref.remove(pref);
                }
            }
        }
    }
}

/// Tokens do vocabulário que casam alguma variante: igualdade no modo exato, senão começo do token.
fn tokens_casados<'m>(
    variantes: &[&str],
    exato: bool,
    mapa: &'m Invertido,
    mapa_pref: &'m Prefixos,
) -> HashSet<&'m str> {
    let mut achados: HashSet<&'m str> = HashSet::new();
    if exato {
        for v in variantes {
            if let Some((token, _)) = mapa.get_key_value(*v) {
                achados.insert(token.as_str());
            }
        }
        return achados;
    }

    for v in variantes {
        if v.chars().count() >= 3 {
            let Some(candidatos) = mapa_pref.get(prefixo(v, 3)) else {
                continue;
            };
            for token in candidatos {
                if token.starts_with(v) {
                    achados.insert(token.as_str());
                }
            }
        } else {
            // Termo curto: percorre os prefixos que começam com ele.
            for (pref, candidatos) in mapa_pref {
                if !pref.starts_with(v) {
                    continue;
                }
                for token in candidatos {
                    if token.starts_with(v) {
                        achados.insert(token.as_str());
                    }
                }
            }
        }
    }
    achados
}

/// Soma, por documento, a frequência ponderada de todo token que casa alguma variante.
fn somar<'m>(
    tf_por_doc: &mut HashMap<&'m str, f64>,
    variantes: &[&str],
    exato: bool,
    mapa: &'m Invertido,
    mapa_pref: &'m Prefixos,
) {
    for token in tokens_casados(variantes, exato, mapa, mapa_pref) {
        let Some(por_doc) = mapa.get(token) else {
            continue;
        };
        for (id, tf) in por_doc {
            *tf_por_doc.entry(id.as_str()).or_insert(0.0) += tf;
        }
    }
}

/// Índice BM25 em memória.
#[derive(Default)]
pub struct IndiceBm25 {
    invertido: Invertido,
    /// Mesmo formato, só do campo invalidado.
    invertido_inv: Invertido,
    prefixos: Prefixos,
    prefixos_inv: Prefixos,
    docs: HashMap<String, DocumentoIndexado>,
    soma_comprimentos: usize,
    soma_comprimentos_inv: usize,
}

impl IndiceBm25 {
    pub fn new() -> Self {
        Self::default()
    }

    /// Quantidade de documentos.
    pub fn tamanho(&self) -> usize {
        self.docs.len()
    }

    pub fn tem(&self, id: &str) -> bool {
        self.docs.contains_key(id)
    }

    /// Indexa (ou reindexa) o documento.
    pub fn atualizar(&mut self, id: &str, campos: &CamposDocumento) {
        self.remover(id);

        // Frequências na ordem da primeira ocorrência (como o Map do JavaScript).
        let mut tf: Vec<(String, f64)> = Vec::new();
        let mut tf_inv: Vec<(String, f64)> = Vec::new();
        let mut pos: HashMap<String, usize> = HashMap::new();
        let mut pos_inv: HashMap<String, usize> = HashMap::new();
        let mut comprimento = 0usize;
        let mut comprimento_inv = 0usize;
        for (campo, peso) in PESOS {
            let tokens = tokenizar(campo.texto(campos));
            let invalido = campo == Campo::Invalidado;
            // O comprimento conta cada token sem peso; só a frequência é ponderada.
            if invalido {
                comprimento_inv += tokens.len();
            } else {
                comprimento += tokens.len();
            }
            let (alvo, posicoes) = if invalido {
                (&mut tf_inv, &mut pos_inv)
            } else {
                (&mut tf, &mut pos)
            };
            for token in tokens {
                match posicoes.get(&token) {
                    Some(&i) => alvo[i].1 += peso,
                    None => {
                        posicoes.insert(token.clone(), alvo.len());
                        alvo.push((token, peso));
                    }
                }
            }
        }

        gravar(id, &tf, &mut self.invertido, &mut self.prefixos);
        gravar(id, &tf_inv, &mut self.invertido_inv, &mut self.prefixos_inv);
        self.docs.insert(
            id.to_string(),
            DocumentoIndexado {
                comprimento,
                comprimento_inv,
                tokens: tf.into_iter().map(|(t, _)| t).collect(),
                tokens_inv: tf_inv.into_iter().map(|(t, _)| t).collect(),
            },
        );
        self.soma_comprimentos += comprimento;
        self.soma_comprimentos_inv += comprimento_inv;
    }

    pub fn remover(&mut self, id: &str) {
        let Some(doc) = self.docs.remove(id) else {
            return;
        };
        limpar(id, &doc.tokens, &mut self.invertido, &mut self.prefixos);
        limpar(
            id,
            &doc.tokens_inv,
            &mut self.invertido_inv,
            &mut self.prefixos_inv,
        );
        self.soma_comprimentos -= doc.comprimento;
        self.soma_comprimentos_inv -= doc.comprimento_inv;
    }

    /// Pontua os documentos. Os termos são OR: o documento pontua se algum termo o casar.
    pub fn pontuar(
        &self,
        termos: &[TermoConsulta],
        opcoes: &OpcoesPontuacao,
    ) -> HashMap<String, f64> {
        let mut pontuacao: HashMap<String, f64> = HashMap::new();
        if self.docs.is_empty() {
            return pontuacao;
        }
        let incluir_inv = opcoes.incluir_invalidados;
        let n = self.docs.len() as f64;
        let soma = self.soma_comprimentos
            + if incluir_inv {
                self.soma_comprimentos_inv
            } else {
                0
            };
        let media = soma as f64 / n;
        // Como `media || 1` no plugin.
        let divisor = if media == 0.0 { 1.0 } else { media };

        for termo in termos {
            let variantes: Vec<&str> = termo
                .variantes
                .iter()
                .map(String::as_str)
                .filter(|v| !v.is_empty())
                .collect();
            if variantes.is_empty() {
                continue;
            }

            let mut tf_por_doc: HashMap<&str, f64> = HashMap::new();
            somar(
                &mut tf_por_doc,
                &variantes,
                opcoes.exato,
                &self.invertido,
                &self.prefixos,
            );
            if incluir_inv {
                somar(
                    &mut tf_por_doc,
                    &variantes,
                    opcoes.exato,
                    &self.invertido_inv,
                    &self.prefixos_inv,
                );
            }

            // df e N são sempre globais, mesmo quando candidatos restringe a saída.
            let df = tf_por_doc.len() as f64;
            if tf_por_doc.is_empty() {
                continue;
            }
            let idf = (1.0 + (n - df + 0.5) / (df + 0.5)).ln();

            for (id, tf) in tf_por_doc {
                if opcoes.candidatos.is_some_and(|c| !c.contains(id)) {
                    continue;
                }
                let Some(doc) = self.docs.get(id) else {
                    continue;
                };
                let comprimento =
                    doc.comprimento + if incluir_inv { doc.comprimento_inv } else { 0 };
                let normalizacao = 1.0 - B + (B * comprimento as f64) / divisor;
                let peso = (idf * (tf * (K1 + 1.0))) / (tf + K1 * normalizacao);
                *pontuacao.entry(id.to_string()).or_insert(0.0) += peso;
            }
        }
        pontuacao
    }
}

#[cfg(test)]
mod testes {
    use super::*;

    fn doc(titulo: &str, corpo: &str) -> CamposDocumento {
        CamposDocumento {
            titulo: titulo.to_string(),
            corpo: corpo.to_string(),
            ..Default::default()
        }
    }

    fn corpo(texto: &str) -> CamposDocumento {
        doc("", texto)
    }

    fn termo(variantes: &[&str]) -> TermoConsulta {
        TermoConsulta {
            variantes: variantes.iter().map(|v| v.to_string()).collect(),
            regex_exato: None,
        }
    }

    fn opcoes(exato: bool) -> OpcoesPontuacao<'static> {
        OpcoesPontuacao {
            exato,
            candidatos: None,
            incluir_invalidados: false,
        }
    }

    #[test]
    fn tokenizar_normaliza_e_separa() {
        assert_eq!(
            tokenizar("Ação Rápida: Fluxo_2"),
            vec!["acao", "rapida", "fluxo", "2"]
        );
    }

    #[test]
    fn titulo_pontua_mais_que_corpo() {
        let mut indice = IndiceBm25::new();
        indice.atualizar("A", &doc("alvo", "um dois tres"));
        indice.atualizar("B", &doc("nome", "um alvo tres"));
        indice.atualizar("C", &doc("outro", "quatro cinco seis"));

        let pontos = indice.pontuar(&[termo(&["alvo"])], &opcoes(false));

        assert!(!pontos.contains_key("C"));
        assert!(pontos["A"] > pontos["B"]);
    }

    #[test]
    fn termo_raro_pontua_mais_que_comum() {
        let mut indice = IndiceBm25::new();
        indice.atualizar("D1", &corpo("raro comum x"));
        indice.atualizar("D2", &corpo("comum y z"));
        indice.atualizar("D3", &corpo("comum w v"));

        let raro = indice.pontuar(&[termo(&["raro"])], &opcoes(false))["D1"];
        let comum = indice.pontuar(&[termo(&["comum"])], &opcoes(false))["D1"];

        assert!(raro > comum);
    }

    #[test]
    fn saturacao_limita_repeticoes() {
        let mut indice = IndiceBm25::new();
        indice.atualizar("A", &corpo("alvo alvo alvo"));
        indice.atualizar("B", &corpo("alvo ".repeat(100).trim()));
        indice.atualizar("C", &corpo("x y z"));

        let pontos = indice.pontuar(&[termo(&["alvo"])], &opcoes(false));

        assert!(pontos["B"] / pontos["A"] < 10.0);
    }

    #[test]
    fn exato_so_casa_igualdade() {
        let mut indice = IndiceBm25::new();
        indice.atualizar("D1", &corpo("validar regras"));

        assert!(indice
            .pontuar(&[termo(&["valid"])], &opcoes(false))
            .contains_key("D1"));
        assert!(!indice
            .pontuar(&[termo(&["valid"])], &opcoes(true))
            .contains_key("D1"));
        assert!(indice
            .pontuar(&[termo(&["validar"])], &opcoes(true))
            .contains_key("D1"));
    }

    #[test]
    fn termo_curto_percorre_prefixos() {
        let mut indice = IndiceBm25::new();
        indice.atualizar("D1", &corpo("validar regras"));
        indice.atualizar("D2", &corpo("outro texto"));

        let pontos = indice.pontuar(&[termo(&["va"])], &opcoes(false));

        assert!(pontos.contains_key("D1"));
        assert!(!pontos.contains_key("D2"));
    }

    #[test]
    fn remover_tira_do_resultado() {
        let mut indice = IndiceBm25::new();
        indice.atualizar("D1", &corpo("alvo"));
        indice.atualizar("D2", &corpo("alvo outro"));

        indice.remover("D1");

        assert!(!indice.tem("D1"));
        assert_eq!(indice.tamanho(), 1);
        let pontos = indice.pontuar(&[termo(&["alvo"])], &opcoes(false));
        assert!(!pontos.contains_key("D1"));
        assert!(pontos.contains_key("D2"));
    }

    #[test]
    fn atualizar_troca_sem_crescer() {
        let mut indice = IndiceBm25::new();
        indice.atualizar("D1", &corpo("antigo"));

        indice.atualizar("D1", &corpo("novo"));

        assert_eq!(indice.tamanho(), 1);
        assert!(!indice
            .pontuar(&[termo(&["antigo"])], &opcoes(false))
            .contains_key("D1"));
        assert!(indice
            .pontuar(&[termo(&["novo"])], &opcoes(false))
            .contains_key("D1"));
    }

    #[test]
    fn candidatos_restringem_sem_mudar_pontuacao() {
        let mut indice = IndiceBm25::new();
        indice.atualizar("A", &doc("alvo", "um dois"));
        indice.atualizar("B", &corpo("alvo tres quatro"));
        indice.atualizar("C", &corpo("cinco seis sete"));

        let sem_filtro = indice.pontuar(&[termo(&["alvo"])], &opcoes(false));
        let filtro: HashSet<String> = ["A".to_string()].into_iter().collect();
        let com_filtro = indice.pontuar(
            &[termo(&["alvo"])],
            &OpcoesPontuacao {
                exato: false,
                candidatos: Some(&filtro),
                incluir_invalidados: false,
            },
        );

        assert_eq!(com_filtro.keys().collect::<Vec<_>>(), vec!["A"]);
        assert!((com_filtro["A"] - sem_filtro["A"]).abs() < 1e-12);
    }

    #[test]
    fn sem_resultado_devolve_vazio() {
        let mut indice = IndiceBm25::new();
        assert!(indice
            .pontuar(&[termo(&["alvo"])], &opcoes(false))
            .is_empty());

        indice.atualizar("D1", &corpo("outro texto"));
        assert!(indice
            .pontuar(&[termo(&["inexistente"])], &opcoes(false))
            .is_empty());
    }

    #[test]
    fn dois_termos_pontuam_mais_que_um() {
        let mut indice = IndiceBm25::new();
        indice.atualizar("D1", &corpo("alfa beta x"));
        indice.atualizar("D2", &corpo("alfa y z"));

        let pontos = indice.pontuar(&[termo(&["alfa"]), termo(&["beta"])], &opcoes(false));

        assert!(pontos["D1"] > pontos["D2"]);
    }

    #[test]
    fn ignora_variantes_vazias() {
        let mut indice = IndiceBm25::new();
        indice.atualizar("D1", &corpo("alvo"));

        assert!(indice.pontuar(&[termo(&[""])], &opcoes(false)).is_empty());
    }

    #[test]
    fn invalidado_so_conta_quando_pedido() {
        let mut indice = IndiceBm25::new();
        indice.atualizar(
            "D1",
            &CamposDocumento {
                invalidado: "antigo".to_string(),
                corpo: "atual".to_string(),
                ..Default::default()
            },
        );

        assert!(indice
            .pontuar(&[termo(&["antigo"])], &opcoes(false))
            .is_empty());
        let com_inv = indice.pontuar(
            &[termo(&["antigo"])],
            &OpcoesPontuacao {
                exato: false,
                candidatos: None,
                incluir_invalidados: true,
            },
        );
        assert!(com_inv.contains_key("D1"));
    }

    #[test]
    fn deploy_no_titulo_fica_acima_de_deploy_no_corpo() {
        let mut indice = IndiceBm25::new();
        indice.atualizar("A", &doc("deploy", "passos da publicacao"));
        indice.atualizar("B", &doc("roteiro", "passos do deploy"));

        let pontos = indice.pontuar(&[termo(&["deploy"])], &opcoes(false));

        assert!(pontos["A"] > pontos["B"]);
    }
}
