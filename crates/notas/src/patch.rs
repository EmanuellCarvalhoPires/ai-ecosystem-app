//! Edição parcial de notas para a tool `propor_edicao_nota` (AIE-45): em vez do texto completo,
//! a IA envia só o delta (substituições de trechos, um intervalo de linhas e operações no
//! frontmatter) e o patch é aplicado em memória sobre o texto da nota, gerando o mesmo texto
//! completo que uma proposta comum.
//!
//! O texto recebido é o da nota já normalizado (`NotaLida::texto`: sem BOM e com `\n`); o BOM e o
//! `\r\n` do arquivo voltam na gravação, como em qualquer edição do editor.

use serde_json::Value;

use crate::erros::{ErroNota, ResultadoNota};
use crate::propriedades::{aplicar_edicao, valor_de_json, Edicao};

/// Máximo de caracteres de um trecho citado numa mensagem de erro.
const LIMITE_CITACAO: usize = 80;

/// Troca de um trecho único da nota por outro texto.
#[derive(Debug, Clone, PartialEq)]
pub struct Substituicao {
    pub alvo: String,
    pub substituicao: String,
}

/// Troca das linhas `inicio..=fim` (contadas a partir de 1) por outro texto.
#[derive(Debug, Clone, PartialEq)]
pub struct Intervalo {
    pub inicio: usize,
    pub fim: usize,
    pub texto: String,
}

/// Edição parcial de uma nota. Ordem de aplicação: intervalo de linhas, substituições e frontmatter.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct AlteracaoParcial {
    pub intervalo: Option<Intervalo>,
    pub substituicoes: Vec<Substituicao>,
    /// Edições de propriedades, na ordem: renomear, definir e remover.
    pub frontmatter: Vec<Edicao>,
}

impl AlteracaoParcial {
    pub fn vazia(&self) -> bool {
        self.intervalo.is_none() && self.substituicoes.is_empty() && self.frontmatter.is_empty()
    }

    /// Lê a edição parcial dos argumentos da tool (`edits`, `line_start`, `line_end`, `line_text`
    /// e `frontmatter`). Devolve `None` quando nenhum desses argumentos veio.
    pub fn de_argumentos(args: &Value) -> Result<Option<AlteracaoParcial>, String> {
        let tem_algum = [
            "edits",
            "line_start",
            "line_end",
            "line_text",
            "frontmatter",
        ]
        .iter()
        .any(|nome| args.get(nome).is_some_and(|v| !v.is_null()));
        if !tem_algum {
            return Ok(None);
        }
        let alteracao = AlteracaoParcial {
            intervalo: ler_intervalo(args)?,
            substituicoes: ler_substituicoes(args)?,
            frontmatter: ler_frontmatter(args)?,
        };
        if alteracao.vazia() {
            return Err(
                "nenhuma alteração: `edits` e `frontmatter` vieram vazios. Envie ao menos um trecho, um intervalo de linhas ou uma operação de frontmatter.".to_string(),
            );
        }
        Ok(Some(alteracao))
    }
}

fn ler_intervalo(args: &Value) -> Result<Option<Intervalo>, String> {
    let inicio = args.get("line_start").filter(|v| !v.is_null());
    let fim = args.get("line_end").filter(|v| !v.is_null());
    let texto = args.get("line_text").filter(|v| !v.is_null());
    let Some(inicio) = inicio else {
        if fim.is_some() || texto.is_some() {
            return Err("`line_end` e `line_text` exigem `line_start`.".to_string());
        }
        return Ok(None);
    };
    let inicio = linha_positiva(inicio, "line_start")?;
    let fim = match fim {
        Some(valor) => linha_positiva(valor, "line_end")?,
        None => inicio,
    };
    if fim < inicio {
        return Err(format!(
            "`line_end` ({fim}) não pode ser menor que `line_start` ({inicio})."
        ));
    }
    let texto = match texto {
        Some(Value::String(t)) => t.replace("\r\n", "\n"),
        Some(_) => return Err("`line_text` precisa ser texto.".to_string()),
        None => {
            return Err(
                "falta `line_text`: o texto que substitui as linhas (\"\" apaga as linhas)."
                    .to_string(),
            )
        }
    };
    Ok(Some(Intervalo { inicio, fim, texto }))
}

fn linha_positiva(valor: &Value, nome: &str) -> Result<usize, String> {
    valor
        .as_u64()
        .filter(|n| *n >= 1)
        .and_then(|n| usize::try_from(n).ok())
        .ok_or_else(|| format!("`{nome}` precisa ser um número inteiro a partir de 1."))
}

fn ler_substituicoes(args: &Value) -> Result<Vec<Substituicao>, String> {
    let itens = match args.get("edits") {
        None | Some(Value::Null) => return Ok(Vec::new()),
        Some(Value::Array(itens)) => itens,
        Some(_) => {
            return Err(
                "`edits` precisa ser uma lista de {\"target\": ..., \"replacement\": ...}."
                    .to_string(),
            )
        }
    };
    itens
        .iter()
        .enumerate()
        .map(|(posicao, item)| {
            let campo = |ingles: &str, portugues: &str| {
                item.get(ingles)
                    .or_else(|| item.get(portugues))
                    .and_then(Value::as_str)
                    .map(|t| t.replace("\r\n", "\n"))
            };
            let alvo = campo("target", "alvo").ok_or_else(|| {
                format!("`edits[{posicao}]` precisa de `target` (texto) e `replacement` (texto).")
            })?;
            let substituicao = campo("replacement", "substituicao").ok_or_else(|| {
                format!("`edits[{posicao}]` precisa de `replacement` (texto; \"\" apaga o trecho).")
            })?;
            if alvo.is_empty() {
                return Err(format!("`edits[{posicao}].target` não pode ser vazio."));
            }
            Ok(Substituicao { alvo, substituicao })
        })
        .collect()
}

fn ler_frontmatter(args: &Value) -> Result<Vec<Edicao>, String> {
    let objeto = match args.get("frontmatter") {
        None | Some(Value::Null) => return Ok(Vec::new()),
        Some(Value::Object(objeto)) => objeto,
        Some(_) => {
            return Err(
                "`frontmatter` precisa ser um objeto com `set`, `remove` e/ou `rename`."
                    .to_string(),
            )
        }
    };
    if let Some(desconhecida) = objeto
        .keys()
        .find(|k| !matches!(k.as_str(), "set" | "remove" | "rename"))
    {
        return Err(format!(
            "`frontmatter.{desconhecida}` não existe; use `set`, `remove` e/ou `rename`."
        ));
    }
    let mut edicoes = Vec::new();
    match objeto.get("rename") {
        None | Some(Value::Null) => {}
        Some(Value::Object(pares)) => {
            for (de, para) in pares {
                let para = para.as_str().ok_or_else(|| {
                    format!("`frontmatter.rename.{de}` precisa ser o nome novo (texto).")
                })?;
                edicoes.push(Edicao::Renomear {
                    de: de.clone(),
                    para: para.to_string(),
                });
            }
        }
        Some(_) => {
            return Err(
                "`frontmatter.rename` precisa ser um objeto {\"nome_atual\": \"nome_novo\"}."
                    .to_string(),
            )
        }
    }
    match objeto.get("set") {
        None | Some(Value::Null) => {}
        Some(Value::Object(pares)) => {
            for (chave, valor) in pares {
                edicoes.push(Edicao::Definir {
                    chave: chave.clone(),
                    valor: valor_de_json(valor),
                });
            }
        }
        Some(_) => {
            return Err(
                "`frontmatter.set` precisa ser um objeto {\"propriedade\": valor}.".to_string(),
            )
        }
    }
    match objeto.get("remove") {
        None | Some(Value::Null) => {}
        Some(Value::String(chave)) => edicoes.push(Edicao::Remover {
            chave: chave.clone(),
        }),
        Some(Value::Array(chaves)) => {
            for chave in chaves {
                let chave = chave.as_str().ok_or_else(|| {
                    "`frontmatter.remove` precisa ser uma lista de nomes (texto).".to_string()
                })?;
                edicoes.push(Edicao::Remover {
                    chave: chave.to_string(),
                });
            }
        }
        Some(_) => return Err("`frontmatter.remove` precisa ser uma lista de nomes.".to_string()),
    }
    Ok(edicoes)
}

/// Aplica a edição parcial sobre o texto (normalizado, com `\n`) e devolve o texto completo novo.
pub fn aplicar(texto: &str, alteracao: &AlteracaoParcial) -> ResultadoNota<String> {
    let mut resultado = match &alteracao.intervalo {
        Some(intervalo) => aplicar_intervalo(texto, intervalo)?,
        None => texto.to_string(),
    };
    for (posicao, substituicao) in alteracao.substituicoes.iter().enumerate() {
        resultado = aplicar_substituicao(&resultado, substituicao, posicao)?;
    }
    for edicao in &alteracao.frontmatter {
        resultado = aplicar_edicao(&resultado, edicao)?;
    }
    Ok(resultado)
}

/// Troca as linhas `inicio..=fim` pelo texto novo, mantendo a quebra da última linha trocada.
pub fn aplicar_intervalo(texto: &str, intervalo: &Intervalo) -> ResultadoNota<String> {
    let linhas: Vec<&str> = texto.split_inclusive('\n').collect();
    let total = linhas.len();
    if intervalo.inicio < 1 || intervalo.fim < intervalo.inicio || intervalo.fim > total {
        return Err(ErroNota::OperacaoInvalida(format!(
            "o intervalo de linhas {}-{} não existe: a nota tem {total} linha(s).",
            intervalo.inicio, intervalo.fim
        )));
    }
    let antes: String = linhas[..intervalo.inicio - 1].concat();
    let depois: String = linhas[intervalo.fim..].concat();
    let mut novo = intervalo.texto.replace("\r\n", "\n");
    let tinha_quebra = linhas[intervalo.fim - 1].ends_with('\n');
    if tinha_quebra && !novo.is_empty() && !novo.ends_with('\n') {
        novo.push('\n');
    }
    Ok(format!("{antes}{novo}{depois}"))
}

/// Troca a única ocorrência do alvo; erra se o alvo não existe ou aparece mais de uma vez.
pub fn aplicar_substituicao(
    texto: &str,
    substituicao: &Substituicao,
    posicao: usize,
) -> ResultadoNota<String> {
    let alvo = substituicao.alvo.as_str();
    if alvo.is_empty() {
        return Err(ErroNota::OperacaoInvalida(format!(
            "edits[{posicao}]: o trecho alvo não pode ser vazio."
        )));
    }
    let mut ocorrencias = texto.match_indices(alvo);
    let Some((inicio, _)) = ocorrencias.next() else {
        return Err(ErroNota::OperacaoInvalida(format!(
            "edits[{posicao}]: o trecho \"{}\" não existe na nota; copie o trecho exato (releia a nota com get_section). Nada foi proposto.",
            citar(alvo)
        )));
    };
    let vezes = 1 + ocorrencias.count();
    if vezes > 1 {
        return Err(ErroNota::OperacaoInvalida(format!(
            "edits[{posicao}]: o trecho \"{}\" aparece {vezes} vezes na nota; inclua mais contexto para ele ser único. Nada foi proposto.",
            citar(alvo)
        )));
    }
    let mut resultado = String::with_capacity(texto.len() + substituicao.substituicao.len());
    resultado.push_str(&texto[..inicio]);
    resultado.push_str(&substituicao.substituicao);
    resultado.push_str(&texto[inicio + alvo.len()..]);
    Ok(resultado)
}

/// Trecho curto e numa linha só, para citar numa mensagem de erro.
fn citar(trecho: &str) -> String {
    let uma_linha = trecho.replace('\n', "\\n");
    if uma_linha.chars().count() > LIMITE_CITACAO {
        let curto: String = uma_linha.chars().take(LIMITE_CITACAO).collect();
        format!("{curto}…")
    } else {
        uma_linha
    }
}
