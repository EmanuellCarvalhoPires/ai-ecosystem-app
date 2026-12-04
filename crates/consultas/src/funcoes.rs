//! Funções (contains, flat, list...) e métodos (file.hasTag, texto.startsWith...) das consultas.
//! Os erros são só a mensagem; quem avalia acrescenta a posição.

use crate::valores::{iguais, texto_de, verdadeiro, LinkValor, Valor};

/// Dados da linha que os métodos do objeto file usam.
pub struct ContextoMetodo<'a> {
    /// Tags da nota, sem "#".
    pub tags: &'a [String],
    /// Caminho relativo da nota.
    pub caminho: &'a str,
    /// Chaves do frontmatter.
    pub frontmatter_chaves: &'a [String],
    /// Caminhos resolvidos dos links de saída.
    pub links: &'a [String],
}

/// Argumentos em número exato, ou o erro "A função ... espera N argumento(s).".
fn exatos<const N: usize>(nome: &str, argumentos: Vec<Valor>) -> Result<[Valor; N], String> {
    <[Valor; N]>::try_from(argumentos)
        .map_err(|_| format!("A função {nome} espera {N} argumento(s)."))
}

/// Argumentos em número exato de um método.
fn exatos_metodo<const N: usize>(nome: &str, argumentos: Vec<Valor>) -> Result<[Valor; N], String> {
    <[Valor; N]>::try_from(argumentos)
        .map_err(|_| format!("O método {nome} espera {N} argumento(s)."))
}

/// Igualdade que ignora maiúsculas entre textos (para icontains).
fn iguais_sem_caixa(a: &Valor, b: &Valor) -> bool {
    match (a, b) {
        (Valor::Texto(x), Valor::Texto(y)) => x.to_lowercase() == y.to_lowercase(),
        _ => iguais(a, b),
    }
}

/// contains e icontains: lista tem o item; texto tem o trecho; objeto tem a chave; link é igual.
fn contem(a: &Valor, b: &Valor, sem_caixa: bool) -> bool {
    match a {
        Valor::Nulo => false,
        Valor::Lista(itens) => itens.iter().any(|item| {
            if sem_caixa {
                iguais_sem_caixa(item, b)
            } else {
                iguais(item, b)
            }
        }),
        Valor::Texto(texto) => {
            let trecho = texto_de(b);
            if sem_caixa {
                texto.to_lowercase().contains(&trecho.to_lowercase())
            } else {
                texto.contains(&trecho)
            }
        }
        Valor::Objeto(pares) => {
            let chave = texto_de(b);
            if sem_caixa {
                let chave = chave.to_lowercase();
                pares.iter().any(|(k, _)| k.to_lowercase() == chave)
            } else {
                pares.iter().any(|(k, _)| *k == chave)
            }
        }
        _ => iguais(a, b),
    }
}

/// Achata as listas internas até a profundidade dada.
fn achatar(itens: Vec<Valor>, profundidade: i64) -> Vec<Valor> {
    let mut saida = Vec::new();
    for item in itens {
        match item {
            Valor::Lista(internos) if profundidade > 0 => {
                saida.extend(achatar(internos, profundidade - 1));
            }
            outro => saida.push(outro),
        }
    }
    saida
}

/// Aplica a transformação ao texto; outros valores passam como estão.
fn mapear_texto(valor: Valor, transformar: impl Fn(&str) -> String) -> Valor {
    match valor {
        Valor::Texto(texto) => Valor::Texto(transformar(&texto)),
        outro => outro,
    }
}

/// Chama uma função das consultas. O nome vem em minúsculas do analisador.
pub fn chamar_funcao(nome: &str, argumentos: Vec<Valor>) -> Result<Valor, String> {
    match nome.to_lowercase().as_str() {
        "contains" => {
            let [a, b] = exatos::<2>(nome, argumentos)?;
            Ok(Valor::Booleano(contem(&a, &b, false)))
        }
        "icontains" => {
            let [a, b] = exatos::<2>(nome, argumentos)?;
            Ok(Valor::Booleano(contem(&a, &b, true)))
        }
        "flat" => {
            let mut argumentos = argumentos.into_iter();
            let (Some(lista), profundidade, None) =
                (argumentos.next(), argumentos.next(), argumentos.next())
            else {
                return Err(format!("A função {nome} espera 1 ou 2 argumento(s)."));
            };
            let profundidade = match profundidade {
                None => 1,
                Some(Valor::Numero(n)) if n.is_finite() => n as i64,
                Some(_) => {
                    return Err(format!(
                        "O segundo argumento de {nome} precisa ser um número."
                    ))
                }
            };
            Ok(match lista {
                Valor::Lista(itens) => Valor::Lista(achatar(itens, profundidade)),
                outro => outro,
            })
        }
        "list" => Ok(Valor::Lista(argumentos)),
        "length" => {
            let [a] = exatos::<1>(nome, argumentos)?;
            let tamanho = match &a {
                Valor::Lista(itens) => itens.len(),
                Valor::Objeto(pares) => pares.len(),
                Valor::Texto(texto) => texto.chars().count(),
                _ => 0,
            };
            Ok(Valor::Numero(tamanho as f64))
        }
        "lower" => {
            let [a] = exatos::<1>(nome, argumentos)?;
            Ok(mapear_texto(a, str::to_lowercase))
        }
        "upper" => {
            let [a] = exatos::<1>(nome, argumentos)?;
            Ok(mapear_texto(a, str::to_uppercase))
        }
        "default" => {
            let [a, b] = exatos::<2>(nome, argumentos)?;
            Ok(if a == Valor::Nulo { b } else { a })
        }
        "choice" => {
            let [condicao, a, b] = exatos::<3>(nome, argumentos)?;
            Ok(if verdadeiro(&condicao) { a } else { b })
        }
        "startswith" => {
            let [texto, prefixo] = exatos::<2>(nome, argumentos)?;
            Ok(Valor::Booleano(match &texto {
                Valor::Texto(t) => t.starts_with(&texto_de(&prefixo)),
                _ => false,
            }))
        }
        "endswith" => {
            let [texto, sufixo] = exatos::<2>(nome, argumentos)?;
            Ok(Valor::Booleano(match &texto {
                Valor::Texto(t) => t.ends_with(&texto_de(&sufixo)),
                _ => false,
            }))
        }
        _ => Err(format!("Função não suportada no app: {nome}.")),
    }
}

/// Tira o ".md" final e passa para minúsculas, para comparar destinos de links.
fn destino_normalizado(texto: &str) -> String {
    crate::valores::sem_md(texto).to_lowercase()
}

/// Destino que hasLink procura: o caminho resolvido do link ou o texto dado.
fn destino_procurado(valor: &Valor) -> String {
    match valor {
        Valor::Link(LinkValor {
            caminho: Some(caminho),
            ..
        }) => destino_normalizado(caminho),
        Valor::Link(link) => destino_normalizado(&link.alvo),
        outro => destino_normalizado(&texto_de(outro)),
    }
}

/// Chama um método sobre o objeto file (com os dados da linha em `contexto`) ou sobre um texto.
pub fn chamar_metodo(
    alvo: &Valor,
    nome: &str,
    argumentos: Vec<Valor>,
    contexto: &ContextoMetodo,
) -> Result<Valor, String> {
    let minusculo = nome.to_lowercase();
    match (alvo, minusculo.as_str()) {
        (Valor::Objeto(_), "hastag") => {
            if argumentos.is_empty() {
                return Err(format!("O método {nome} espera 1 argumento(s)."));
            }
            let tem = argumentos.iter().any(|argumento| {
                let texto = texto_de(argumento);
                let procurada = texto.strip_prefix('#').unwrap_or(&texto).to_lowercase();
                let prefixo = format!("{procurada}/");
                contexto.tags.iter().any(|tag| {
                    let tag = tag.strip_prefix('#').unwrap_or(tag).to_lowercase();
                    tag == procurada || tag.starts_with(&prefixo)
                })
            });
            Ok(Valor::Booleano(tem))
        }
        (Valor::Objeto(_), "infolder") => {
            let [pasta] = exatos_metodo::<1>(nome, argumentos)?;
            let pasta = texto_de(&pasta);
            let pasta = pasta.trim_end_matches('/');
            Ok(Valor::Booleano(
                pasta.is_empty() || contexto.caminho.starts_with(&format!("{pasta}/")),
            ))
        }
        (Valor::Objeto(_), "hasproperty") => {
            let [chave] = exatos_metodo::<1>(nome, argumentos)?;
            let chave = texto_de(&chave);
            Ok(Valor::Booleano(
                contexto.frontmatter_chaves.contains(&chave),
            ))
        }
        (Valor::Objeto(_), "haslink") => {
            let [destino] = exatos_metodo::<1>(nome, argumentos)?;
            let procurado = destino_procurado(&destino);
            let sufixo = format!("/{procurado}");
            let tem = contexto.links.iter().any(|link| {
                let link = destino_normalizado(link);
                link == procurado || link.ends_with(&sufixo)
            });
            Ok(Valor::Booleano(tem))
        }
        (Valor::Texto(texto), "contains") => {
            let [trecho] = exatos_metodo::<1>(nome, argumentos)?;
            Ok(Valor::Booleano(texto.contains(&texto_de(&trecho))))
        }
        (Valor::Texto(texto), "startswith") => {
            let [prefixo] = exatos_metodo::<1>(nome, argumentos)?;
            Ok(Valor::Booleano(texto.starts_with(&texto_de(&prefixo))))
        }
        (Valor::Texto(texto), "endswith") => {
            let [sufixo] = exatos_metodo::<1>(nome, argumentos)?;
            Ok(Valor::Booleano(texto.ends_with(&texto_de(&sufixo))))
        }
        (Valor::Texto(texto), "lower") => {
            exatos_metodo::<0>(nome, argumentos)?;
            Ok(Valor::Texto(texto.to_lowercase()))
        }
        (Valor::Texto(texto), "upper") => {
            exatos_metodo::<0>(nome, argumentos)?;
            Ok(Valor::Texto(texto.to_uppercase()))
        }
        _ => Err(format!("Método não suportado no app: {nome}.")),
    }
}
