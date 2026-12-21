//! Memória curada (ADR 0032): operações `add`, `patch` (trecho único) e `remove` aplicadas em lote
//! atômico sobre o arquivo de um escopo, com orçamento de caracteres validado só no resultado final,
//! varredura de segurança em todo texto novo, gravação atômica e entrada no Registro de mutações.

use std::fs;
use std::io::ErrorKind;
use std::path::Path;
use std::sync::{Arc, Mutex, PoisonError};

use ai_ecosystem_core::pastas::gravar_atomico;
use ai_ecosystem_core::protecao::Redator;
use serde::Serialize;
use serde_json::Value;

use crate::entradas::{contem_delimitador, normalizar_entrada, DocumentoMemoria, EntradaListada};
use crate::erros::{ErroAprendizado, Resultado};
use crate::escopo::AlvoMemoria;
use crate::registro::{NovaMutacao, RegistroMutacoes, Reversao, Reversor};
use crate::seguranca::varrer;

/// Tipo de alvo das mutações da Memória curada no Registro de mutações.
pub const TIPO_ALVO_MEMORIA: &str = "memoria";

/// Mensagem para quem tenta `replace`.
pub const MENSAGEM_REPLACE: &str = "a ação `replace` não existe: ela apagaria a memória inteira. Use `patch` (old_text único + new_text) para corrigir um trecho, `remove` para tirar uma entrada ou `operations` para compactar várias entradas num lote atômico.";

/// Uma operação sobre a Memória curada.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Operacao {
    /// Acrescenta uma entrada (duplicata exata é ignorada sem erro).
    Adicionar { conteudo: String },
    /// Troca um trecho que aparece uma única vez em toda a memória.
    Corrigir { antigo: String, novo: String },
    /// Remove a única entrada que contém o trecho.
    Remover { trecho: String },
}

fn texto_arg<'a>(v: &'a Value, nomes: &[&str]) -> Option<&'a str> {
    nomes.iter().find_map(|n| v.get(*n).and_then(Value::as_str))
}

impl Operacao {
    /// Lê uma operação de `{action, content, old_text, new_text}`.
    pub fn de_json(v: &Value) -> Result<Operacao, String> {
        let acao = texto_arg(v, &["action", "acao"])
            .ok_or("falta `action` (add, patch ou remove)")?
            .trim()
            .to_lowercase();
        match acao.as_str() {
            "add" => {
                let conteudo =
                    texto_arg(v, &["content", "conteudo"]).ok_or("`add` precisa de `content`")?;
                Ok(Operacao::Adicionar {
                    conteudo: conteudo.to_string(),
                })
            }
            "patch" => {
                let antigo = texto_arg(v, &["old_text", "antigo"])
                    .ok_or("`patch` precisa de `old_text` (trecho único atual)")?;
                let novo = texto_arg(v, &["new_text", "novo"])
                    .ok_or("`patch` precisa de `new_text` (\"\" apaga o trecho)")?;
                Ok(Operacao::Corrigir {
                    antigo: antigo.to_string(),
                    novo: novo.to_string(),
                })
            }
            "remove" => {
                let trecho = texto_arg(v, &["old_text", "trecho", "content"]).ok_or(
                    "`remove` precisa de `old_text` (trecho que identifica uma única entrada)",
                )?;
                Ok(Operacao::Remover {
                    trecho: trecho.to_string(),
                })
            }
            "replace" => Err(MENSAGEM_REPLACE.to_string()),
            outra => Err(format!(
                "ação desconhecida `{outra}`; use add, patch ou remove"
            )),
        }
    }

    fn rotulo(&self) -> &'static str {
        match self {
            Operacao::Adicionar { .. } => "add",
            Operacao::Corrigir { .. } => "patch",
            Operacao::Remover { .. } => "remove",
        }
    }
}

/// Situação de uso do orçamento de um arquivo.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct UsoOrcamento {
    pub caracteres: usize,
    pub orcamento: usize,
    /// Percentual inteiro (arredondado para baixo) do orçamento em uso.
    pub percentual: usize,
    pub entradas: usize,
}

impl UsoOrcamento {
    fn de(doc: &DocumentoMemoria, orcamento: usize) -> Self {
        let caracteres = doc.caracteres();
        Self {
            caracteres,
            orcamento,
            percentual: percentual(caracteres, orcamento),
            entradas: doc.entradas.len(),
        }
    }
}

/// Percentual inteiro de `parte` em `total`.
pub fn percentual(parte: usize, total: usize) -> usize {
    (parte * 100).checked_div(total).unwrap_or(0)
}

/// Estado de um escopo para `memory_status` e para a interface.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct EstadoEscopo {
    pub escopo: &'static str,
    pub alvo: AlvoMemoria,
    pub existe: bool,
    #[serde(flatten)]
    pub uso: UsoOrcamento,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub lista: Option<Vec<EntradaListada>>,
}

/// Resultado de `memory_mutate`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(tag = "resultado", rename_all = "snake_case")]
pub enum ResultadoMutacao {
    /// Gravado no disco e no Registro de mutações.
    Aplicada {
        alvo: String,
        #[serde(flatten)]
        uso: UsoOrcamento,
        aplicadas: Vec<String>,
        ignoradas: Vec<String>,
        segredos_redigidos: bool,
        registro: String,
    },
    /// Nada mudou (só duplicatas exatas).
    SemMudanca {
        alvo: String,
        #[serde(flatten)]
        uso: UsoOrcamento,
        ignoradas: Vec<String>,
    },
    /// Recusado por estourar o orçamento; nada foi gravado.
    Estouro {
        alvo: String,
        orcamento: usize,
        caracteres_resultantes: usize,
        excesso: usize,
        entradas_atuais: Vec<EntradaListada>,
    },
}

/// Lê o documento do alvo (vazio quando o arquivo não existe) e os bytes brutos.
pub fn ler_documento(alvo: &AlvoMemoria) -> Resultado<(DocumentoMemoria, Option<Vec<u8>>)> {
    match fs::read(&alvo.absoluto) {
        Ok(bytes) => Ok((
            DocumentoMemoria::ler(&String::from_utf8_lossy(&bytes)),
            Some(bytes),
        )),
        Err(erro) if erro.kind() == ErrorKind::NotFound => Ok((DocumentoMemoria::default(), None)),
        Err(erro) => Err(ErroAprendizado::arquivo(&alvo.absoluto)(erro)),
    }
}

/// Estado de um escopo (`com_entradas` inclui o texto de cada entrada).
pub fn estado(alvo: &AlvoMemoria, orcamento: usize, com_entradas: bool) -> Resultado<EstadoEscopo> {
    let (doc, bytes) = ler_documento(alvo)?;
    Ok(EstadoEscopo {
        escopo: alvo.escopo.id(),
        alvo: alvo.clone(),
        existe: bytes.is_some(),
        uso: UsoOrcamento::de(&doc, orcamento),
        lista: com_entradas.then(|| doc.listar()),
    })
}

/// Serviço da Memória curada: serializa as mutações e grava no Registro de mutações.
pub struct Memoria {
    registro: Arc<RegistroMutacoes>,
    trava: Mutex<()>,
}

impl Memoria {
    pub fn nova(registro: Arc<RegistroMutacoes>) -> Self {
        Self {
            registro,
            trava: Mutex::new(()),
        }
    }

    /// Registro de mutações usado pela memória.
    pub fn registro(&self) -> &Arc<RegistroMutacoes> {
        &self.registro
    }

    /// Aplica as operações em lote atômico: ou todas entram, ou nada é gravado.
    pub fn mutar(
        &self,
        alvo: &AlvoMemoria,
        orcamento: usize,
        operacoes: &[Operacao],
        origem: &str,
        acao: &str,
        redator: Option<&Redator>,
    ) -> Resultado<ResultadoMutacao> {
        self.mutar_na_rodada(alvo, orcamento, operacoes, origem, acao, redator, None)
    }

    /// Como [`Memoria::mutar`], gravando a entrada do Registro de mutações numa rodada (AIE-249:
    /// uma passada do Revisor agrupa memória e skills para o desfazer por rodada).
    #[allow(clippy::too_many_arguments)]
    pub fn mutar_na_rodada(
        &self,
        alvo: &AlvoMemoria,
        orcamento: usize,
        operacoes: &[Operacao],
        origem: &str,
        acao: &str,
        redator: Option<&Redator>,
        rodada: Option<&str>,
    ) -> Resultado<ResultadoMutacao> {
        if operacoes.is_empty() {
            return Err(ErroAprendizado::Invalido(
                "nenhuma operação enviada".to_string(),
            ));
        }
        let _guarda = self.trava.lock().unwrap_or_else(PoisonError::into_inner);
        let (original, bytes_antes) = ler_documento(alvo)?;
        let mut doc = original.clone();
        if bytes_antes.is_none() && alvo.sob_demanda {
            if let Some(repo) = &alvo.repositorio {
                doc.cabecalho = format!(
                    "---\nrepositorio: \"{}\"\ntags: [memoria]\n---\n",
                    repo.replace('"', "'")
                );
            }
        }

        let mut aplicadas = Vec::new();
        let mut ignoradas = Vec::new();
        let mut redigiu = false;
        for (i, op) in operacoes.iter().enumerate() {
            let prefixo = format!("operação {} ({})", i + 1, op.rotulo());
            let falha = |msg: String| ErroAprendizado::Invalido(format!("{prefixo}: {msg}"));
            match op {
                Operacao::Adicionar { conteudo } => {
                    let limpo = normalizar_entrada(conteudo);
                    validar_texto_entrada(&limpo).map_err(falha)?;
                    let varrido = varrer(&limpo, redator)
                        .map_err(|m| ErroAprendizado::Seguranca(format!("{prefixo}: {m}")))?;
                    redigiu |= varrido.segredos_redigidos;
                    if doc.entradas.contains(&varrido.texto) {
                        ignoradas.push(format!("{prefixo}: duplicata exata ignorada"));
                    } else {
                        aplicadas.push(format!("{prefixo}: {}", resumir(&varrido.texto)));
                        doc.entradas.push(varrido.texto);
                    }
                }
                Operacao::Corrigir { antigo, novo } => {
                    let antigo = antigo.replace("\r\n", "\n");
                    let novo = novo.replace("\r\n", "\n");
                    if antigo.trim().is_empty() {
                        return Err(falha("`old_text` vazio".to_string()));
                    }
                    let indice = indice_unico(&doc, &antigo, true).map_err(falha)?;
                    let trocada =
                        normalizar_entrada(&doc.entradas[indice].replacen(&antigo, &novo, 1));
                    if trocada.is_empty() {
                        doc.entradas.remove(indice);
                        aplicadas.push(format!(
                            "{prefixo}: entrada {} esvaziada e removida",
                            indice + 1
                        ));
                        continue;
                    }
                    validar_texto_entrada(&trocada).map_err(falha)?;
                    let varrido = varrer(&trocada, redator)
                        .map_err(|m| ErroAprendizado::Seguranca(format!("{prefixo}: {m}")))?;
                    redigiu |= varrido.segredos_redigidos;
                    aplicadas.push(format!(
                        "{prefixo}: entrada {} → {}",
                        indice + 1,
                        resumir(&varrido.texto)
                    ));
                    doc.entradas[indice] = varrido.texto;
                }
                Operacao::Remover { trecho } => {
                    let trecho = trecho.replace("\r\n", "\n");
                    if trecho.trim().is_empty() {
                        return Err(falha("`old_text` vazio".to_string()));
                    }
                    let indice = indice_unico(&doc, &trecho, false).map_err(falha)?;
                    let removida = doc.entradas.remove(indice);
                    aplicadas.push(format!("{prefixo}: removida \"{}\"", resumir(&removida)));
                }
            }
        }

        if aplicadas.is_empty() || doc == original {
            return Ok(ResultadoMutacao::SemMudanca {
                alvo: alvo.relativo.clone(),
                uso: UsoOrcamento::de(&original, orcamento),
                ignoradas,
            });
        }

        let caracteres = doc.caracteres();
        if caracteres > orcamento {
            return Ok(ResultadoMutacao::Estouro {
                alvo: alvo.relativo.clone(),
                orcamento,
                caracteres_resultantes: caracteres,
                excesso: caracteres - orcamento,
                entradas_atuais: original.listar(),
            });
        }

        let texto = doc.texto();
        gravar_atomico(&alvo.absoluto, texto.as_bytes())
            .map_err(|e| ErroAprendizado::do_nucleo(&alvo.absoluto, e))?;
        let entrada = self.registro.registrar(
            NovaMutacao {
                origem: origem.to_string(),
                tipo_alvo: TIPO_ALVO_MEMORIA.to_string(),
                alvo: alvo.relativo.clone(),
                acao: acao.to_string(),
                resumo: format!("{} em {}: {}", acao, alvo.relativo, aplicadas.join("; ")),
                rodada: rodada.map(str::to_string),
            },
            bytes_antes.as_deref(),
            Some(texto.as_bytes()),
        )?;
        Ok(ResultadoMutacao::Aplicada {
            alvo: alvo.relativo.clone(),
            uso: UsoOrcamento::de(&doc, orcamento),
            aplicadas,
            ignoradas,
            segredos_redigidos: redigiu,
            registro: entrada.id,
        })
    }

    /// Desfaz uma mutação da memória (ou de outro tipo, com reversão de arquivo inteiro) pelo id.
    pub fn desfazer(
        &self,
        cofre: &Path,
        id: &str,
        origem: &str,
    ) -> Resultado<crate::registro::ResultadoDesfazer> {
        let _guarda = self.trava.lock().unwrap_or_else(PoisonError::into_inner);
        let entrada = self.registro.obter(id)?.ok_or_else(|| {
            ErroAprendizado::Invalido(format!("mutação {id} não está no registro"))
        })?;
        let caminho = caminho_no_cofre(cofre, &entrada.alvo)?;
        if entrada.tipo_alvo == TIPO_ALVO_MEMORIA {
            self.registro
                .desfazer(id, &caminho, &ReversorMemoria, origem)
        } else {
            self.registro.desfazer(
                id,
                &caminho,
                &crate::registro::ReversorArquivoInteiro,
                origem,
            )
        }
    }
}

/// Resolve um caminho relativo do registro dentro do cofre, recusando `..` e caminhos absolutos.
pub fn caminho_no_cofre(cofre: &Path, relativo: &str) -> Resultado<std::path::PathBuf> {
    let partes: Vec<&str> = relativo
        .split(['/', '\\'])
        .filter(|p| !p.is_empty())
        .collect();
    let invalido = partes.is_empty()
        || relativo.contains(':')
        || relativo.starts_with('/')
        || relativo.starts_with('\\')
        || partes.iter().any(|p| *p == ".." || *p == ".");
    if invalido {
        return Err(ErroAprendizado::Invalido(format!(
            "alvo fora do cofre: {relativo}"
        )));
    }
    Ok(partes
        .iter()
        .fold(cofre.to_path_buf(), |acc, p| acc.join(p)))
}

/// Texto da única entrada que contém o trecho (base do alvo travado das remoções que o Revisor
/// manda para aprovação).
pub fn entrada_com_trecho(alvo: &AlvoMemoria, trecho: &str) -> Resultado<String> {
    let (doc, _) = ler_documento(alvo)?;
    let trecho = trecho.replace("\r\n", "\n");
    let indice = indice_unico(&doc, &trecho, false).map_err(ErroAprendizado::Invalido)?;
    Ok(doc.entradas[indice].clone())
}

fn validar_texto_entrada(texto: &str) -> Result<(), String> {
    if texto.is_empty() {
        return Err("entrada vazia".to_string());
    }
    if contem_delimitador(texto) {
        return Err(
            "a entrada não pode ter uma linha só com `§` (é o separador de entradas)".to_string(),
        );
    }
    Ok(())
}

/// Índice da única entrada que contém o trecho. Com `ocorrencia_unica`, o trecho precisa aparecer
/// uma única vez em toda a memória (não só numa entrada).
fn indice_unico(
    doc: &DocumentoMemoria,
    trecho: &str,
    ocorrencia_unica: bool,
) -> Result<usize, String> {
    let contagens: Vec<(usize, usize)> = doc
        .entradas
        .iter()
        .enumerate()
        .map(|(i, e)| (i, e.matches(trecho).count()))
        .filter(|(_, n)| *n > 0)
        .collect();
    let total: usize = contagens.iter().map(|(_, n)| n).sum();
    match contagens.as_slice() {
        [] => Err(format!(
            "trecho não encontrado na memória: \"{}\"",
            resumir(trecho)
        )),
        [(i, n)] if !ocorrencia_unica || *n == 1 => Ok(*i),
        _ => Err(format!(
            "o trecho aparece {total} vezes em {} entrada(s); inclua mais contexto para que seja único",
            contagens.len()
        )),
    }
}

fn resumir(texto: &str) -> String {
    let uma_linha = texto.replace('\n', " ");
    let mut saida: String = uma_linha.chars().take(80).collect();
    if uma_linha.chars().count() > 80 {
        saida.push('…');
    }
    saida
}

/// Reversor cirúrgico da Memória curada: desfaz só as entradas que a mutação acrescentou ou
/// tirou, preservando as mudanças feitas depois dela.
pub struct ReversorMemoria;

impl Reversor for ReversorMemoria {
    fn reverter(
        &self,
        antes: Option<&[u8]>,
        depois: Option<&[u8]>,
        atual: Option<&[u8]>,
    ) -> Result<Reversao, String> {
        if atual == depois {
            return Ok(Reversao {
                conteudo: antes.map(<[u8]>::to_vec),
                conflitos: Vec::new(),
            });
        }
        let ler = |b: Option<&[u8]>| {
            b.map(|b| DocumentoMemoria::ler(&String::from_utf8_lossy(b)))
                .unwrap_or_default()
        };
        let doc_antes = ler(antes);
        let doc_depois = ler(depois);
        let mut doc = ler(atual);
        if atual.is_none() {
            doc.cabecalho = doc_antes.cabecalho.clone();
        }
        let mut conflitos = Vec::new();
        for acrescentada in doc_depois
            .entradas
            .iter()
            .filter(|e| !doc_antes.entradas.contains(e))
        {
            match doc.entradas.iter().position(|e| e == acrescentada) {
                Some(i) => {
                    doc.entradas.remove(i);
                }
                None => conflitos.push(format!(
                    "a entrada \"{}\" mudou depois e foi mantida",
                    resumir(acrescentada)
                )),
            }
        }
        for retirada in doc_antes
            .entradas
            .iter()
            .filter(|e| !doc_depois.entradas.contains(e))
        {
            if !doc.entradas.contains(retirada) {
                doc.entradas.push(retirada.clone());
            }
        }
        let conteudo = if antes.is_none() && doc.entradas.is_empty() {
            None
        } else {
            Some(doc.texto().into_bytes())
        };
        Ok(Reversao {
            conteudo,
            conflitos,
        })
    }
}
