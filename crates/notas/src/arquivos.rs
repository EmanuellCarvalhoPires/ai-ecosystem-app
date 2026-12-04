//! Operações de arquivo do cofre: renomear e mover (atualizando os links das outras notas), criar
//! pasta e excluir para a lixeira do cofre.

use std::collections::BTreeMap;
use std::fs;
use std::io::ErrorKind;
use std::path::{Path, PathBuf};

use ai_ecosystem_core::escrita::{gravar_se_inalterado, ResultadoGravacao, Versao};
use ai_ecosystem_index::cofre::varrer;
use ai_ecosystem_index::links::ResolvedorLinks;
use serde::Serialize;

use crate::caminho::{
    normalizar_relativo_arquivo, normalizar_relativo_pasta, resolver_arquivo_no_cofre,
    resolver_pasta_no_cofre,
};
use crate::erros::{ErroNota, ResultadoNota};
use crate::reescrita::{reescrever_links, ContextoReescrita, TextoReescrito};

/// Pasta da lixeira do cofre (a mesma do Obsidian).
pub const PASTA_LIXEIRA: &str = ".trash";

/// Quantidade máxima de sufixos tentados ao achar um nome livre na lixeira.
const MAXIMO_SUFIXOS: u32 = 9999;

/// Um arquivo que mudou de caminho.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct ArquivoMovido {
    pub de: String,
    pub para: String,
}

/// O que aconteceu ao renomear ou mover um arquivo ou pasta.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct RelatorioRenomeacao {
    pub de: String,
    pub para: String,
    pub eh_pasta: bool,
    /// Cada arquivo movido (um só para arquivo; todos os de dentro para pasta).
    pub movidos: Vec<ArquivoMovido>,
    /// Quantos links foram reescritos nas notas gravadas.
    pub links_atualizados: usize,
    /// Notas cujos links foram atualizados (caminho depois da mudança).
    pub notas_atualizadas: Vec<String>,
    /// Notas que mudaram no disco no meio da operação: nada foi gravado nelas.
    pub notas_com_conflito: Vec<String>,
    /// Notas que não puderam ser lidas ou gravadas.
    pub notas_com_erro: Vec<String>,
}

/// Erro de disco com o caminho.
fn erro_disco(caminho: &Path, erro: std::io::Error) -> ErroNota {
    ErroNota::Disco(format!("{}: {erro}", caminho.display()))
}

/// Junta o caminho relativo (com "/") ao cofre.
fn caminho_real(cofre: &Path, relativo: &str) -> PathBuf {
    let mut real = cofre.to_path_buf();
    for segmento in relativo.split('/') {
        real.push(segmento);
    }
    real
}

/// Extensão do último segmento, em minúsculas ("" se não houver).
fn extensao(caminho: &str) -> String {
    let nome = caminho.rsplit('/').next().unwrap_or(caminho);
    match nome.rfind('.') {
        Some(i) if i > 0 => nome[i + 1..].to_lowercase(),
        _ => String::new(),
    }
}

/// Diz se existe algo (arquivo, pasta ou link simbólico) no caminho.
fn existe(real: &Path) -> bool {
    fs::symlink_metadata(real).is_ok()
}

struct AlvoFiltro {
    stem: String,
    tem_pontuacao: bool,
    tokens: Vec<String>,
}

/// Pré-filtro rápido de notas candidatas a apontar para algum arquivo movido.
struct FiltroAlvos {
    alvos: Vec<AlvoFiltro>,
    sem_filtro: bool,
    todos_ascii: bool,
}

impl FiltroAlvos {
    fn de_mapa(mapa: &BTreeMap<String, String>) -> Self {
        let mut alvos = Vec::with_capacity(mapa.len());
        let mut sem_filtro = false;
        let mut todos_ascii = true;

        for de_rel in mapa.keys() {
            let nome = de_rel.rsplit('/').next().unwrap_or(de_rel);
            let nome_bytes = nome.as_bytes();
            let base = if nome_bytes.len() >= 3
                && nome_bytes[nome_bytes.len() - 3..].eq_ignore_ascii_case(b".md")
            {
                &nome[..nome.len() - 3]
            } else {
                nome
            };
            if base.is_empty() {
                sem_filtro = true;
                break;
            }
            let stem = base.to_lowercase();
            if !stem.is_ascii() {
                todos_ascii = false;
            }
            let tokens: Vec<String> = stem
                .split(|c: char| c.is_ascii_punctuation())
                .filter(|t| !t.is_empty())
                .map(str::to_string)
                .collect();
            if tokens.is_empty() {
                sem_filtro = true;
                break;
            }
            let tem_pontuacao = stem.chars().any(|c| c.is_ascii_punctuation());
            alvos.push(AlvoFiltro {
                stem,
                tem_pontuacao,
                tokens,
            });
        }

        Self {
            alvos,
            sem_filtro,
            todos_ascii,
        }
    }

    /// Indica se `texto` pode conter algum link afetado, evitando hash SHA-256 e parser completo
    /// na imensa maioria das notas do cofre.
    fn pode_conter_link(&self, texto: &str) -> bool {
        let tem_wiki = texto.contains("[[");
        let tem_md = texto.contains("](");
        if !tem_wiki && !tem_md {
            return false;
        }
        if self.sem_filtro {
            return true;
        }
        let texto_min = if self.todos_ascii && texto.is_ascii() {
            texto.to_ascii_lowercase()
        } else {
            texto.to_lowercase()
        };
        for alvo in &self.alvos {
            if texto_min.contains(&alvo.stem) {
                return true;
            }
            if alvo.tem_pontuacao
                && tem_md
                && alvo.tokens.iter().all(|t| texto_min.contains(t.as_str()))
            {
                return true;
            }
        }
        tem_md && contem_percent_hex(texto)
    }
}

fn contem_percent_hex(texto: &str) -> bool {
    let bytes = texto.as_bytes();
    bytes
        .windows(3)
        .any(|w| w[0] == b'%' && w[1].is_ascii_hexdigit() && w[2].is_ascii_hexdigit())
}

enum ResultadoAnaliseNota {
    Ignorar,
    Erro,
    Reescrever(Versao, TextoReescrito),
}

fn analisar_nota_para_plano(
    cofre: &Path,
    origem_antes: &str,
    origem_depois: &str,
    ctx: &ContextoReescrita,
    filtro: &FiltroAlvos,
) -> ResultadoAnaliseNota {
    let bytes = match fs::read(caminho_real(cofre, origem_antes)) {
        Ok(b) => b,
        Err(erro) if erro.kind() == ErrorKind::NotFound => return ResultadoAnaliseNota::Ignorar,
        Err(_) => return ResultadoAnaliseNota::Erro,
    };
    let Ok(texto) = String::from_utf8(bytes) else {
        return ResultadoAnaliseNota::Erro;
    };
    if !filtro.pode_conter_link(&texto) {
        return ResultadoAnaliseNota::Ignorar;
    }
    match reescrever_links(&texto, origem_antes, origem_depois, ctx) {
        Some(reescrito) => ResultadoAnaliseNota::Reescrever(Versao::de_texto(&texto), reescrito),
        None => ResultadoAnaliseNota::Ignorar,
    }
}

/// Renomeia ou move um arquivo ou pasta do cofre e atualiza os links das notas que apontam para
/// o que foi movido. Cada nota só é gravada se não mudou desde a leitura.
pub fn renomear(cofre: &Path, de: &str, para: &str) -> ResultadoNota<RelatorioRenomeacao> {
    // (1) O que existe em `de`.
    let mut de_n = normalizar_relativo_pasta(de)?;
    let real_de = resolver_pasta_no_cofre(cofre, &de_n)?;
    let metadados = match fs::metadata(&real_de) {
        Ok(m) => m,
        Err(erro) if erro.kind() == ErrorKind::NotFound => {
            return Err(ErroNota::ArquivoNaoExiste(de_n))
        }
        Err(erro) => return Err(erro_disco(&real_de, erro)),
    };
    let eh_pasta = metadados.is_dir();

    // (2) Regras do destino.
    let para_n = if eh_pasta {
        let para_n = normalizar_relativo_pasta(para)?;
        if para_n == de_n || para_n.starts_with(&format!("{de_n}/")) {
            return Err(ErroNota::OperacaoInvalida(
                "Uma pasta não pode ser movida para dentro dela mesma.".to_string(),
            ));
        }
        para_n
    } else {
        de_n = normalizar_relativo_arquivo(de)?;
        let para_n = normalizar_relativo_arquivo(para)?;
        if extensao(&de_n) != extensao(&para_n) {
            return Err(ErroNota::OperacaoInvalida(
                "A extensão do arquivo não pode mudar ao renomear.".to_string(),
            ));
        }
        para_n
    };

    // (3) Nada a fazer.
    if de_n == para_n {
        return Err(ErroNota::OperacaoInvalida(
            "O nome novo é igual ao atual.".to_string(),
        ));
    }

    // (4) Destino livre (só trocar maiúsculas é permitido sobre o mesmo arquivo).
    let real_para = if eh_pasta {
        resolver_pasta_no_cofre(cofre, &para_n)?
    } else {
        resolver_arquivo_no_cofre(cofre, &para_n)?
    };
    if existe(&real_para) && de_n.to_lowercase() != para_n.to_lowercase() {
        return Err(ErroNota::DestinoJaExiste(para_n));
    }

    // (5) Mapa de caminho antigo → caminho novo.
    let varredura = varrer(cofre);
    let mut mapa: BTreeMap<String, String> = BTreeMap::new();
    if eh_pasta {
        let prefixo = format!("{de_n}/");
        for chave in varredura.arquivos.keys() {
            if let Some(resto) = chave.strip_prefix(&prefixo) {
                mapa.insert(chave.clone(), format!("{para_n}/{resto}"));
            }
        }
    } else {
        mapa.insert(de_n.clone(), para_n.clone());
    }

    // (6) Resolvedores antes e depois da mudança.
    let antes = ResolvedorLinks::novo(varredura.arquivos.keys().cloned());
    let depois = ResolvedorLinks::novo(
        varredura
            .arquivos
            .keys()
            .map(|chave| mapa.get(chave).cloned().unwrap_or_else(|| chave.clone())),
    );
    let ctx = ContextoReescrita {
        antes: &antes,
        depois: &depois,
        mapa: &mapa,
    };

    // (7) Plano: lê cada nota e calcula o texto novo antes de mexer no disco.
    // Notas que não mencionam nenhum arquivo movido são puladas antes do hash SHA-256 e do parser.
    let mut notas_atualizadas = Vec::new();
    let mut notas_com_conflito = Vec::new();
    let mut notas_com_erro = Vec::new();
    let mut plano: Vec<(String, Versao, TextoReescrito)> = Vec::new();
    let filtro = FiltroAlvos::de_mapa(&mapa);
    if !mapa.is_empty() {
        let candidatas: Vec<(&str, String)> = varredura
            .arquivos
            .keys()
            .filter(|origem_antes| {
                let bytes = origem_antes.as_bytes();
                bytes.len() >= 3 && bytes[bytes.len() - 3..].eq_ignore_ascii_case(b".md")
            })
            .map(|origem_antes| {
                let origem_depois = mapa
                    .get(origem_antes)
                    .cloned()
                    .unwrap_or_else(|| origem_antes.clone());
                (origem_antes.as_str(), origem_depois)
            })
            .collect();

        if candidatas.len() < 64 {
            for (origem_antes, origem_depois) in &candidatas {
                match analisar_nota_para_plano(cofre, origem_antes, origem_depois, &ctx, &filtro) {
                    ResultadoAnaliseNota::Ignorar => {}
                    ResultadoAnaliseNota::Erro => notas_com_erro.push(origem_depois.clone()),
                    ResultadoAnaliseNota::Reescrever(versao, reescrito) => {
                        plano.push((origem_depois.clone(), versao, reescrito));
                    }
                }
            }
        } else {
            let trabalhadores = std::thread::available_parallelism()
                .map_or(4, |n| n.get().clamp(2, 8))
                .min(candidatas.len());
            let fatia = candidatas.len().div_ceil(trabalhadores);
            let ctx_ref = &ctx;
            let filtro_ref = &filtro;
            let resultados_lotes = std::thread::scope(|escopo| {
                let mut alcas = Vec::with_capacity(trabalhadores);
                for bloco in candidatas.chunks(fatia) {
                    alcas.push(escopo.spawn(move || {
                        let mut plano_local = Vec::new();
                        let mut erros_local = Vec::new();
                        for (origem_antes, origem_depois) in bloco {
                            match analisar_nota_para_plano(
                                cofre,
                                origem_antes,
                                origem_depois,
                                ctx_ref,
                                filtro_ref,
                            ) {
                                ResultadoAnaliseNota::Ignorar => {}
                                ResultadoAnaliseNota::Erro => {
                                    erros_local.push(origem_depois.clone())
                                }
                                ResultadoAnaliseNota::Reescrever(versao, reescrito) => {
                                    plano_local.push((origem_depois.clone(), versao, reescrito));
                                }
                            }
                        }
                        (plano_local, erros_local)
                    }));
                }
                alcas
                    .into_iter()
                    .map(|h| h.join().unwrap_or_default())
                    .collect::<Vec<_>>()
            });
            for (mut plano_local, mut erros_local) in resultados_lotes {
                plano.append(&mut plano_local);
                notas_com_erro.append(&mut erros_local);
            }
        }
    }

    // (8) Move o arquivo ou a pasta.
    if let Some(pai) = real_para.parent() {
        fs::create_dir_all(pai).map_err(|erro| erro_disco(pai, erro))?;
    }
    fs::rename(&real_de, &real_para).map_err(|erro| erro_disco(&real_de, erro))?;

    // (9) Grava as notas, cada uma só se não mudou desde a leitura.
    let mut links_atualizados = 0usize;
    for (origem_depois, versao, reescrito) in plano {
        let real = caminho_real(cofre, &origem_depois);
        match gravar_se_inalterado(&real, Some(&versao), &reescrito.texto) {
            Ok(ResultadoGravacao::Gravado(_)) => {
                notas_atualizadas.push(origem_depois);
                links_atualizados += reescrito.links;
            }
            Ok(ResultadoGravacao::Conflito) => notas_com_conflito.push(origem_depois),
            Err(_) => notas_com_erro.push(origem_depois),
        }
    }

    // (10) Relatório em ordem.
    let movidos = mapa
        .into_iter()
        .map(|(de, para)| ArquivoMovido { de, para })
        .collect();
    notas_atualizadas.sort();
    notas_com_conflito.sort();
    notas_com_erro.sort();

    Ok(RelatorioRenomeacao {
        de: de_n,
        para: para_n,
        eh_pasta,
        movidos,
        links_atualizados,
        notas_atualizadas,
        notas_com_conflito,
        notas_com_erro,
    })
}

/// Cria uma pasta (e as pastas-pai que faltarem). Recusa se já existir algo no caminho.
pub fn criar_pasta(cofre: &Path, caminho: &str) -> ResultadoNota<String> {
    let normalizado = normalizar_relativo_pasta(caminho)?;
    let real = resolver_pasta_no_cofre(cofre, &normalizado)?;
    if existe(&real) {
        return Err(ErroNota::DestinoJaExiste(normalizado));
    }
    fs::create_dir_all(&real).map_err(|erro| erro_disco(&real, erro))?;
    Ok(normalizado)
}

/// Nome com o sufixo numérico: "<base> N<.ext>" para arquivo e "<nome> N" para pasta.
fn nome_com_sufixo(nome: &str, numero: u32, eh_pasta: bool) -> String {
    if !eh_pasta {
        if let Some(i) = nome.rfind('.').filter(|i| *i > 0) {
            return format!("{} {numero}{}", &nome[..i], &nome[i..]);
        }
    }
    format!("{nome} {numero}")
}

/// Move um arquivo ou pasta para a lixeira do cofre (`.trash`), sem sobrescrever o que já estiver
/// lá. Devolve o caminho relativo final dentro da lixeira.
pub fn excluir_para_lixeira(cofre: &Path, caminho: &str) -> ResultadoNota<String> {
    let normalizado = normalizar_relativo_pasta(caminho)?;
    let real = resolver_pasta_no_cofre(cofre, &normalizado)?;
    let metadados = match fs::symlink_metadata(&real) {
        Ok(m) => m,
        Err(erro) if erro.kind() == ErrorKind::NotFound => {
            return Err(ErroNota::ArquivoNaoExiste(normalizado))
        }
        Err(erro) => return Err(erro_disco(&real, erro)),
    };
    let eh_pasta = metadados.is_dir();

    let lixeira = cofre.join(PASTA_LIXEIRA);
    fs::create_dir_all(&lixeira).map_err(|erro| erro_disco(&lixeira, erro))?;

    let nome = normalizado
        .rsplit('/')
        .next()
        .unwrap_or(&normalizado)
        .to_string();
    let mut final_ = nome.clone();
    let mut numero = 0u32;
    while existe(&lixeira.join(&final_)) {
        numero += 1;
        if numero > MAXIMO_SUFIXOS {
            return Err(ErroNota::Limite(
                "Há arquivos com esse nome demais na lixeira. Esvazie a lixeira.".to_string(),
            ));
        }
        final_ = nome_com_sufixo(&nome, numero, eh_pasta);
    }

    let destino = lixeira.join(&final_);
    fs::rename(&real, &destino).map_err(|erro| erro_disco(&real, erro))?;
    Ok(format!("{PASTA_LIXEIRA}/{final_}"))
}
