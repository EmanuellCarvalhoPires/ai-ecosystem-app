//! Propriedades do frontmatter YAML: leitura tipada e edição cirúrgica que só mexe nas linhas da chave editada.
//!
//! As funções aceitam tanto a nota inteira quanto só o bloco do frontmatter (de `---` a `---`).
//! Todo o resto do texto (outras chaves, comentários, linhas em branco e corpo) sai idêntico, byte a byte.

use ai_ecosystem_core::yaml;
use serde::{Deserialize, Serialize};
use serde_yaml::{Mapping as YamlMapping, Number as YamlNumber, Value as YamlValue};

use crate::erros::{ErroNota, ResultadoNota};

/// Tamanho máximo, em caracteres, do nome de uma propriedade.
const TAMANHO_MAXIMO_CHAVE: usize = 100;

/// Caracteres com que o nome de uma propriedade não pode começar (indicadores do YAML).
const INICIOS_PROIBIDOS: [char; 14] = [
    ' ', '-', '[', '{', '&', '*', '!', '|', '>', '%', '@', '`', '"', '\'',
];

/// Valor tipado de uma propriedade, no formato que a interface entende.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "tipo", content = "valor", rename_all = "snake_case")]
pub enum ValorPropriedade {
    Texto(String),
    Numero(f64),
    Booleano(bool),
    Lista(Vec<String>),
    Data(String),
    DataHora(String),
    Nulo,
    Complexo(serde_json::Value),
}

/// Uma propriedade de topo do frontmatter.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Propriedade {
    pub chave: String,
    pub valor: ValorPropriedade,
}

/// Resultado da leitura do frontmatter de um texto.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Propriedades {
    /// O texto tem um bloco de frontmatter.
    pub existe: bool,
    /// O bloco é um YAML legível cuja raiz é um mapa (ou está vazio).
    pub valida: bool,
    /// Mensagem do problema quando o bloco não é válido.
    pub erro: Option<String>,
    /// Propriedades de topo, na ordem do arquivo.
    pub itens: Vec<Propriedade>,
}

/// Edição de uma propriedade do frontmatter, enviada pelo painel de propriedades.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "acao", rename_all = "snake_case")]
pub enum Edicao {
    Definir {
        chave: String,
        valor: ValorPropriedade,
    },
    Remover {
        chave: String,
    },
    Renomear {
        de: String,
        para: String,
    },
}

/// Lê as propriedades de topo do frontmatter de uma nota inteira ou de um bloco isolado.
pub fn ler_propriedades(texto: &str) -> Propriedades {
    let Some(bloco) = dividir_bloco(texto) else {
        return Propriedades {
            existe: false,
            valida: true,
            erro: None,
            itens: Vec::new(),
        };
    };
    let yaml_texto = bloco.linhas.join("\n");
    match yaml::parsear(&yaml_texto) {
        Ok(YamlValue::Null) => Propriedades {
            existe: true,
            valida: true,
            erro: None,
            itens: Vec::new(),
        },
        Ok(YamlValue::Mapping(mapa)) => Propriedades {
            existe: true,
            valida: true,
            erro: None,
            itens: mapa
                .iter()
                .map(|(chave, valor)| Propriedade {
                    chave: chave_para_texto(chave),
                    valor: converter_valor(valor),
                })
                .collect(),
        },
        Ok(_) => frontmatter_invalido(
            "o frontmatter não é uma lista de propriedades no formato \"chave: valor\"."
                .to_string(),
        ),
        Err(erro) => frontmatter_invalido(erro),
    }
}

/// Aplica uma edição ao frontmatter de uma nota inteira ou de um bloco isolado e devolve o texto novo.
///
/// Só as linhas da chave editada mudam; outras chaves, comentários e o corpo saem idênticos.
/// Se o valor novo é igual ao atual, o texto volta sem nenhuma mudança.
pub fn aplicar_edicao(texto: &str, edicao: &Edicao) -> ResultadoNota<String> {
    let propriedades = ler_propriedades(texto);
    if propriedades.existe && !propriedades.valida {
        return Err(ErroNota::FrontmatterInvalido(
            propriedades.erro.unwrap_or_default(),
        ));
    }
    let resultado = match edicao {
        Edicao::Definir { chave, valor } => definir(texto, &propriedades, chave, valor)?,
        Edicao::Remover { chave } => remover(texto, &propriedades, chave)?,
        Edicao::Renomear { de, para } => renomear(texto, &propriedades, de, para)?,
    };
    if resultado != texto {
        conferir_resultado(&resultado, &propriedades, edicao)?;
    }
    Ok(resultado)
}

fn buscar<'p>(propriedades: &'p Propriedades, chave: &str) -> Option<&'p Propriedade> {
    propriedades.itens.iter().find(|p| p.chave == chave)
}

fn definir(
    texto: &str,
    propriedades: &Propriedades,
    chave: &str,
    valor: &ValorPropriedade,
) -> ResultadoNota<String> {
    let atual = buscar(propriedades, chave);
    match atual {
        Some(propriedade) if propriedade.valor == *valor => return Ok(texto.to_string()),
        Some(_) => {}
        None => validar_chave(chave)?,
    }
    let novas = linhas_da_chave(chave, valor);
    let Some(bloco) = dividir_bloco(texto) else {
        return Ok(format!("---\n{}\n---\n{texto}", novas.join("\n")));
    };
    let segmentos = segmentar(&bloco.linhas);
    let mut linhas = linhas_proprias(&bloco);
    let faixa = if atual.is_some() {
        let segmento = segmento_da_chave(&segmentos, chave)?;
        segmento.inicio..segmento.fim
    } else {
        let posicao = segmentos.last().map_or(linhas.len(), |s| s.fim);
        posicao..posicao
    };
    linhas.splice(faixa, novas);
    Ok(bloco.montar(&linhas))
}

fn remover(texto: &str, propriedades: &Propriedades, chave: &str) -> ResultadoNota<String> {
    if buscar(propriedades, chave).is_none() {
        return Err(ErroNota::ChaveNaoExiste(chave.to_string()));
    }
    let Some(bloco) = dividir_bloco(texto) else {
        return Err(ErroNota::ChaveNaoExiste(chave.to_string()));
    };
    let segmentos = segmentar(&bloco.linhas);
    let segmento = segmento_da_chave(&segmentos, chave)?;
    let mut linhas = linhas_proprias(&bloco);
    linhas.drain(segmento.inicio..segmento.fim);
    Ok(bloco.montar(&linhas))
}

fn renomear(
    texto: &str,
    propriedades: &Propriedades,
    de: &str,
    para: &str,
) -> ResultadoNota<String> {
    validar_chave(para)?;
    if buscar(propriedades, de).is_none() {
        return Err(ErroNota::ChaveNaoExiste(de.to_string()));
    }
    if de == para {
        return Ok(texto.to_string());
    }
    if buscar(propriedades, para).is_some() {
        return Err(ErroNota::ChaveJaExiste(para.to_string()));
    }
    let Some(bloco) = dividir_bloco(texto) else {
        return Err(ErroNota::ChaveNaoExiste(de.to_string()));
    };
    let segmentos = segmentar(&bloco.linhas);
    let segmento = segmento_da_chave(&segmentos, de)?;
    let linha = bloco.linhas[segmento.inicio];
    let trecho = localizar_chave(linha).ok_or_else(|| linha_nao_encontrada(de))?;
    let novo_nome = match trecho.aspas {
        Some('"') if para.contains(['"', '\\']) => {
            return Err(chave_invalida(
                para,
                "o nome não pode conter aspas duplas nem barra invertida aqui",
            ));
        }
        Some('\'') if para.contains('\'') => {
            return Err(chave_invalida(
                para,
                "o nome não pode conter aspas simples aqui",
            ));
        }
        Some(aspas) => format!("{aspas}{para}{aspas}"),
        None if chave_dispensa_aspas(para) => para.to_string(),
        None => {
            return Err(chave_invalida(
                para,
                "o nome precisaria de aspas no YAML; escolha um nome simples",
            ));
        }
    };
    let mut linhas = linhas_proprias(&bloco);
    linhas[segmento.inicio] = format!("{novo_nome}{}", &linha[trecho.fim..]);
    Ok(bloco.montar(&linhas))
}

fn linhas_proprias(bloco: &Bloco<'_>) -> Vec<String> {
    bloco.linhas.iter().map(|linha| linha.to_string()).collect()
}

fn segmento_da_chave<'s>(segmentos: &'s [Segmento], chave: &str) -> ResultadoNota<&'s Segmento> {
    segmentos
        .iter()
        .find(|segmento| segmento.chave == chave)
        .ok_or_else(|| linha_nao_encontrada(chave))
}

fn linha_nao_encontrada(chave: &str) -> ErroNota {
    ErroNota::FrontmatterInvalido(format!(
        "não encontrei a linha da propriedade \"{chave}\"; edite-a direto no texto."
    ))
}

fn chave_invalida(chave: &str, motivo: &str) -> ErroNota {
    ErroNota::ChaveInvalida(format!("\"{chave}\" ({motivo})"))
}

/// Confere se o nome serve para uma propriedade nova.
fn validar_chave(chave: &str) -> ResultadoNota<()> {
    let motivo = if chave.is_empty() {
        Some("o nome não pode ficar vazio".to_string())
    } else if chave.chars().count() > TAMANHO_MAXIMO_CHAVE {
        Some(format!("o nome passa de {TAMANHO_MAXIMO_CHAVE} caracteres"))
    } else if chave.contains([':', '#', '\n', '\r']) {
        Some("o nome não pode conter \":\", \"#\" nem quebra de linha".to_string())
    } else if chave.trim() != chave {
        Some("o nome não pode começar nem terminar com espaço".to_string())
    } else {
        chave
            .chars()
            .next()
            .filter(|c| INICIOS_PROIBIDOS.contains(c))
            .map(|primeiro| format!("o nome não pode começar com \"{primeiro}\""))
    };
    match motivo {
        Some(motivo) => Err(chave_invalida(chave, &motivo)),
        None => Ok(()),
    }
}

/// Converte o valor tipado no valor YAML que o emissor grava.
fn valor_para_yaml(valor: &ValorPropriedade) -> YamlValue {
    match valor {
        ValorPropriedade::Texto(s) | ValorPropriedade::Data(s) | ValorPropriedade::DataHora(s) => {
            YamlValue::String(s.clone())
        }
        ValorPropriedade::Numero(f) => {
            let inteiro = f.fract() == 0.0 && *f >= i64::MIN as f64 && *f < i64::MAX as f64;
            if inteiro {
                YamlValue::Number(YamlNumber::from(*f as i64))
            } else {
                YamlValue::Number(YamlNumber::from(*f))
            }
        }
        ValorPropriedade::Booleano(b) => YamlValue::Bool(*b),
        ValorPropriedade::Lista(itens) => {
            YamlValue::Sequence(itens.iter().cloned().map(YamlValue::String).collect())
        }
        ValorPropriedade::Nulo => YamlValue::Null,
        ValorPropriedade::Complexo(json) => yaml::de_json(json),
    }
}

/// Emite as linhas YAML de uma única chave (sem quebra no fim).
fn linhas_da_chave(chave: &str, valor: &ValorPropriedade) -> Vec<String> {
    let mut mapa = YamlMapping::new();
    mapa.insert(YamlValue::String(chave.to_string()), valor_para_yaml(valor));
    yaml::emitir(&YamlValue::Mapping(mapa))
        .trim_end_matches('\n')
        .split('\n')
        .map(str::to_string)
        .collect()
}

/// O nome sai do emissor sem aspas (pode ser escrito puro na linha).
fn chave_dispensa_aspas(chave: &str) -> bool {
    linhas_da_chave(chave, &ValorPropriedade::Nulo)
        .first()
        .is_some_and(|linha| *linha == format!("{chave}: null"))
}

/// Rede de segurança: relê o resultado e confere que só a chave editada mudou.
fn conferir_resultado(resultado: &str, antes: &Propriedades, edicao: &Edicao) -> ResultadoNota<()> {
    let depois = ler_propriedades(resultado);
    let (tocadas, presente, ausente): (Vec<&str>, Option<&str>, Option<&str>) = match edicao {
        Edicao::Definir { chave, .. } => (vec![chave], Some(chave), None),
        Edicao::Remover { chave } => (vec![chave], None, Some(chave)),
        Edicao::Renomear { de, para } => (vec![de, para], Some(para), Some(de)),
    };
    let intocadas = |p: &'_ Propriedades| -> Vec<Propriedade> {
        p.itens
            .iter()
            .filter(|item| !tocadas.contains(&item.chave.as_str()))
            .cloned()
            .collect()
    };
    let valor_preservado = match edicao {
        Edicao::Renomear { de, para } => {
            buscar(antes, de).map(|p| &p.valor) == buscar(&depois, para).map(|p| &p.valor)
        }
        _ => true,
    };
    let certo = depois.valida
        && presente.into_iter().all(|c| buscar(&depois, c).is_some())
        && ausente.into_iter().all(|c| buscar(&depois, c).is_none())
        && valor_preservado
        && intocadas(antes) == intocadas(&depois);
    if certo {
        Ok(())
    } else {
        Err(ErroNota::FrontmatterInvalido(
            "a edição mexeria em outras partes do frontmatter, então nada foi alterado; edite a propriedade direto no texto.".to_string(),
        ))
    }
}

fn frontmatter_invalido(erro: String) -> Propriedades {
    Propriedades {
        existe: true,
        valida: false,
        erro: Some(erro),
        itens: Vec::new(),
    }
}

/// Representação em texto de uma chave YAML (chaves não textuais viram o texto do valor).
fn chave_para_texto(chave: &YamlValue) -> String {
    match chave {
        YamlValue::Null => "null".to_string(),
        YamlValue::Bool(b) => b.to_string(),
        YamlValue::Number(n) => n.to_string(),
        YamlValue::String(s) => s.clone(),
        YamlValue::Tagged(t) => chave_para_texto(&t.value),
        YamlValue::Sequence(_) | YamlValue::Mapping(_) => yaml::para_json(chave).to_string(),
    }
}

/// Converte um valor YAML no tipo de propriedade que a interface mostra.
fn converter_valor(valor: &YamlValue) -> ValorPropriedade {
    match valor {
        YamlValue::Null => ValorPropriedade::Nulo,
        YamlValue::Bool(b) => ValorPropriedade::Booleano(*b),
        YamlValue::Number(n) => match n.as_f64() {
            Some(f) => ValorPropriedade::Numero(f),
            None => ValorPropriedade::Complexo(yaml::para_json(valor)),
        },
        YamlValue::String(s) => classificar_texto(s),
        YamlValue::Sequence(itens) if itens.iter().all(eh_escalar) => {
            ValorPropriedade::Lista(itens.iter().map(escalar_para_texto).collect())
        }
        YamlValue::Tagged(t) => converter_valor(&t.value),
        YamlValue::Sequence(_) | YamlValue::Mapping(_) => {
            ValorPropriedade::Complexo(yaml::para_json(valor))
        }
    }
}

fn eh_escalar(valor: &YamlValue) -> bool {
    matches!(
        valor,
        YamlValue::Null | YamlValue::Bool(_) | YamlValue::Number(_) | YamlValue::String(_)
    )
}

fn escalar_para_texto(valor: &YamlValue) -> String {
    match valor {
        YamlValue::Bool(b) => b.to_string(),
        YamlValue::Number(n) => n.to_string(),
        YamlValue::String(s) => s.clone(),
        _ => String::new(),
    }
}

/// Converte um valor JSON (enviado por uma IA) no valor tipado de uma propriedade.
///
/// Textos no formato de data viram `Data`/`DataHora`, listas só de textos viram `Lista` e o
/// resto (objetos, listas com outros tipos) vira `Complexo`.
pub fn valor_de_json(valor: &serde_json::Value) -> ValorPropriedade {
    use serde_json::Value as Json;
    match valor {
        Json::Null => ValorPropriedade::Nulo,
        Json::Bool(b) => ValorPropriedade::Booleano(*b),
        Json::Number(n) => match n.as_f64() {
            Some(f) => ValorPropriedade::Numero(f),
            None => ValorPropriedade::Complexo(valor.clone()),
        },
        Json::String(s) => classificar_texto(s),
        Json::Array(itens) if itens.iter().all(Json::is_string) => ValorPropriedade::Lista(
            itens
                .iter()
                .filter_map(|item| item.as_str().map(str::to_string))
                .collect(),
        ),
        Json::Array(_) | Json::Object(_) => ValorPropriedade::Complexo(valor.clone()),
    }
}

/// Separa texto comum de datas (`AAAA-MM-DD`) e datas com hora (`AAAA-MM-DDTHH:MM[:SS]`, ou com espaço no lugar do `T`).
fn classificar_texto(texto: &str) -> ValorPropriedade {
    if eh_data(texto) {
        ValorPropriedade::Data(texto.to_string())
    } else if eh_data_hora(texto) {
        ValorPropriedade::DataHora(texto.to_string())
    } else {
        ValorPropriedade::Texto(texto.to_string())
    }
}

/// Confere se os bytes casam com um molde em que `9` representa um dígito e os demais caracteres são literais.
fn casa_molde(bytes: &[u8], molde: &[u8]) -> bool {
    bytes.len() == molde.len()
        && bytes.iter().zip(molde).all(|(b, m)| match m {
            b'9' => b.is_ascii_digit(),
            _ => b == m,
        })
}

fn eh_data(texto: &str) -> bool {
    casa_molde(texto.as_bytes(), b"9999-99-99")
}

fn eh_data_hora(texto: &str) -> bool {
    let bytes = texto.as_bytes();
    if bytes.len() < 16
        || !casa_molde(&bytes[..10], b"9999-99-99")
        || !matches!(bytes[10], b'T' | b' ')
    {
        return false;
    }
    let hora = &bytes[11..];
    casa_molde(hora, b"99:99") || casa_molde(hora, b"99:99:99")
}

/// Texto dividido em volta do frontmatter, com as linhas do YAML separadas e sem as quebras.
struct Bloco<'a> {
    /// Quebra de linha da linha de abertura (`"\r\n"` ou `"\n"`).
    eol: &'static str,
    /// A linha `---` de abertura com a quebra.
    prefixo: &'a str,
    /// Linhas do YAML, sem a quebra de linha.
    linhas: Vec<&'a str>,
    /// Da linha `---` de fechamento até o fim do texto (inclui o corpo).
    sufixo: &'a str,
}

/// Divide o texto no frontmatter; `None` quando o texto não tem frontmatter.
///
/// O fechamento é o primeiro `"\n---"` depois da abertura, como em `separar_frontmatter`;
/// além disso, um `---` logo na linha seguinte à abertura é aceito como frontmatter vazio.
fn dividir_bloco(texto: &str) -> Option<Bloco<'_>> {
    let (tamanho_abertura, eol) = if texto.starts_with("---\r\n") {
        (5, "\r\n")
    } else if texto.starts_with("---\n") {
        (4, "\n")
    } else {
        return None;
    };
    let prefixo = &texto[..tamanho_abertura];
    let restante = &texto[tamanho_abertura..];
    if restante.starts_with("---") {
        return Some(Bloco {
            eol,
            prefixo,
            linhas: Vec::new(),
            sufixo: restante,
        });
    }
    let idx_quebra = restante.find("\n---")?;
    let yaml_bruto = &restante[..idx_quebra];
    let linhas = yaml_bruto
        .split('\n')
        .map(|linha| {
            if eol == "\r\n" {
                linha.strip_suffix('\r').unwrap_or(linha)
            } else {
                linha
            }
        })
        .collect();
    Some(Bloco {
        eol,
        prefixo,
        linhas,
        sufixo: &restante[idx_quebra + 1..],
    })
}

impl Bloco<'_> {
    /// Remonta o texto com novas linhas de YAML, mantendo abertura, fechamento, corpo e quebra de linha originais.
    fn montar(&self, linhas: &[String]) -> String {
        let mut saida = String::with_capacity(
            self.prefixo.len()
                + self.sufixo.len()
                + linhas.iter().map(|l| l.len() + 2).sum::<usize>(),
        );
        saida.push_str(self.prefixo);
        if !linhas.is_empty() {
            saida.push_str(&linhas.join(self.eol));
            saida.push_str(self.eol);
        }
        saida.push_str(self.sufixo);
        saida
    }
}

/// Faixa de linhas do YAML que pertence a uma chave de topo (`fim` exclusivo).
#[derive(Debug, Clone, PartialEq)]
struct Segmento {
    chave: String,
    inicio: usize,
    fim: usize,
}

/// Posição do nome da chave numa linha de início de chave.
struct TrechoChave {
    /// Nome da chave, sem aspas externas e sem espaços nas pontas.
    nome: String,
    /// Byte onde termina o nome na linha (aspas incluídas, espaços antes do `:` excluídos).
    fim: usize,
    /// Aspas externas do original, se havia.
    aspas: Option<char>,
}

/// Agrupa as linhas do YAML por chave de topo.
///
/// Linhas recuadas, itens `- x` na coluna 0 e continuações de bloco pertencem à chave anterior;
/// linhas em branco e comentários no fim de uma chave ficam fora dela, assim como as linhas antes da primeira chave.
fn segmentar(linhas: &[&str]) -> Vec<Segmento> {
    let mut segmentos: Vec<Segmento> = Vec::new();
    for (indice, linha) in linhas.iter().enumerate() {
        if let Some(trecho) = localizar_chave(linha) {
            segmentos.push(Segmento {
                chave: trecho.nome,
                inicio: indice,
                fim: indice + 1,
            });
        } else if let Some(atual) = segmentos.last_mut() {
            let eh_borda = linha.trim().is_empty() || linha.starts_with('#');
            if !eh_borda {
                atual.fim = indice + 1;
            }
        }
    }
    segmentos
}

/// Reconhece uma linha de início de chave de topo e devolve onde está o nome.
fn localizar_chave(linha: &str) -> Option<TrechoChave> {
    let primeiro = linha.chars().next()?;
    if matches!(primeiro, ' ' | '\t' | '#') {
        return None;
    }
    if linha == "-" || linha.starts_with("- ") || linha.starts_with("-\t") {
        return None;
    }
    let inicio_busca = match primeiro {
        '"' | '\'' => fim_das_aspas(linha, primeiro)?,
        _ => 0,
    };
    let bytes = linha.as_bytes();
    let pos_dois_pontos = (inicio_busca..bytes.len()).find(|&i| {
        bytes[i] == b':' && matches!(bytes.get(i + 1), None | Some(b' ' | b'\t' | b'\r'))
    })?;
    let token = linha[..pos_dois_pontos].trim_end();
    let entre_aspas = token.len() >= 2
        && ((token.starts_with('"') && token.ends_with('"'))
            || (token.starts_with('\'') && token.ends_with('\'')));
    let (nome, aspas) = if entre_aspas {
        (&token[1..token.len() - 1], Some(primeiro))
    } else {
        (token, None)
    };
    Some(TrechoChave {
        nome: nome.trim().to_string(),
        fim: token.len(),
        aspas,
    })
}

/// Byte logo depois das aspas de fechamento de uma chave que começa com aspas.
fn fim_das_aspas(linha: &str, aspas: char) -> Option<usize> {
    let bytes = linha.as_bytes();
    let marca = aspas as u8;
    let mut i = 1;
    while i < bytes.len() {
        let b = bytes[i];
        if aspas == '"' && b == b'\\' {
            i += 2;
            continue;
        }
        if b == marca {
            if aspas == '\'' && bytes.get(i + 1) == Some(&b'\'') {
                i += 2;
                continue;
            }
            return Some(i + 1);
        }
        i += 1;
    }
    None
}
