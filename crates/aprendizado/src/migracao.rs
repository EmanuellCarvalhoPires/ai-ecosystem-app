//! Migração assistida do perfil "Sobre mim" para `USER.md` (ADR 0032).
//!
//! Lê SOMENTE as notas de `Perfil para o Claude/` e o arquivo `Sobre mim.md` da pasta do perfil;
//! nunca lê outras notas de `Dados Pessoais/` e nunca entra em `Anotações Pessoais/`. Nada é
//! gravado nas notas de origem: a migração só acrescenta entradas ao `USER.md`, dentro do
//! orçamento, pelo mesmo caminho do `memory_mutate` (varredura de segurança, gravação atômica e
//! Registro de mutações, com desfazer).

use std::fs;
use std::path::{Path, PathBuf};

use ai_ecosystem_core::protecao::Redator;
use serde::Serialize;

use crate::config::carregar_config;
use crate::entradas::{
    contar_caracteres, contem_delimitador, normalizar_entrada, separar_frontmatter,
};
use crate::erros::{ErroAprendizado, Resultado};
use crate::escopo::{alvo_usuario, Escopo};
use crate::memoria::{ler_documento, Memoria, Operacao, ResultadoMutacao};
use crate::seguranca::varrer;

/// Subpasta com as notas de perfil escritas para a IA.
pub const PASTA_PERFIL_CLAUDE: &str = "Perfil para o Claude";
/// Nota de apresentação do usuário.
pub const ARQUIVO_SOBRE_MIM: &str = "Sobre mim.md";
/// Subpasta que a migração nunca abre.
pub const PASTA_ANOTACOES_PESSOAIS: &str = "Anotações Pessoais";
/// Origem gravada no Registro de mutações.
pub const ORIGEM_MIGRACAO: &str = "migracao";
/// Profundidade máxima da busca pela pasta do perfil no cofre.
const PROFUNDIDADE_BUSCA: usize = 4;

/// Uma nota de origem lida pela migração.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct FonteMigracao {
    /// Caminho relativo ao cofre, com `/`.
    pub relativo: String,
    /// Entradas candidatas tiradas da nota.
    pub entradas: usize,
}

/// Prévia da migração: o que entra no `USER.md` e o que fica de fora.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct PreviaMigracao {
    /// Pasta do perfil encontrada (relativa ao cofre).
    pub pasta_perfil: Option<String>,
    pub fontes: Vec<FonteMigracao>,
    /// Entradas que cabem no orçamento, na ordem em que serão gravadas.
    pub selecionadas: Vec<String>,
    /// Entradas que não couberam (o usuário pode escolher outras ou compactar).
    pub excedentes: Vec<String>,
    /// Entradas recusadas pela varredura de segurança.
    pub recusadas: usize,
    /// Entradas que já estão no `USER.md`.
    pub duplicadas: usize,
    pub caracteres_atuais: usize,
    pub caracteres_finais: usize,
    pub orcamento: usize,
}

/// Localiza a pasta do perfil: `<cofre>/<pasta>` ou, se não existir, a primeira pasta com o
/// mesmo nome dentro do cofre (ex.: `Knowledge/Sobre mim`).
pub fn localizar_pasta_perfil(cofre: &Path, pasta: &str) -> Option<PathBuf> {
    let pasta = pasta.trim().trim_matches(['/', '\\']);
    if pasta.is_empty() {
        return None;
    }
    let direta = pasta
        .split(['/', '\\'])
        .fold(cofre.to_path_buf(), |acc, p| acc.join(p));
    if direta.is_dir() {
        return Some(direta);
    }
    let nome = pasta.rsplit(['/', '\\']).next()?.to_string();
    buscar_pasta(cofre, &nome, 0)
}

fn buscar_pasta(atual: &Path, nome: &str, profundidade: usize) -> Option<PathBuf> {
    if profundidade > PROFUNDIDADE_BUSCA {
        return None;
    }
    let mut filhas: Vec<PathBuf> = fs::read_dir(atual)
        .ok()?
        .flatten()
        .filter(|e| e.file_type().is_ok_and(|t| t.is_dir()))
        .filter(|e| !e.file_name().to_string_lossy().starts_with('.'))
        .map(|e| e.path())
        .collect();
    filhas.sort();
    if let Some(achada) = filhas
        .iter()
        .find(|p| p.file_name().is_some_and(|n| n.to_string_lossy() == nome))
    {
        return Some(achada.clone());
    }
    filhas
        .iter()
        .find_map(|p| buscar_pasta(p, nome, profundidade + 1))
}

/// Notas de origem: as de `Perfil para o Claude/` (ordenadas) e depois `Sobre mim.md`.
pub fn fontes(pasta_perfil: &Path) -> Vec<PathBuf> {
    let mut lista = Vec::new();
    coletar_md(&pasta_perfil.join(PASTA_PERFIL_CLAUDE), &mut lista);
    lista.sort();
    if let Some(sobre) = achar_sobre_mim(pasta_perfil, 0) {
        lista.push(sobre);
    }
    lista
}

fn coletar_md(pasta: &Path, saida: &mut Vec<PathBuf>) {
    let Ok(entradas) = fs::read_dir(pasta) else {
        return;
    };
    for e in entradas.flatten() {
        let nome = e.file_name().to_string_lossy().to_string();
        if nome.starts_with('.') {
            continue;
        }
        let caminho = e.path();
        match e.file_type() {
            Ok(t) if t.is_dir() => coletar_md(&caminho, saida),
            Ok(t)
                if t.is_file()
                    && caminho
                        .extension()
                        .is_some_and(|x| x.eq_ignore_ascii_case("md")) =>
            {
                saida.push(caminho)
            }
            _ => {}
        }
    }
}

/// `Sobre mim.md` direto na pasta do perfil ou numa subpasta (nunca em `Anotações Pessoais/`).
/// Só o nome exato é aceito: as outras notas das subpastas não são abertas.
fn achar_sobre_mim(pasta: &Path, profundidade: usize) -> Option<PathBuf> {
    let direto = pasta.join(ARQUIVO_SOBRE_MIM);
    if direto.is_file() {
        return Some(direto);
    }
    if profundidade >= 2 {
        return None;
    }
    let mut filhas: Vec<PathBuf> = fs::read_dir(pasta)
        .ok()?
        .flatten()
        .filter(|e| e.file_type().is_ok_and(|t| t.is_dir()))
        .map(|e| e.path())
        .filter(|p| {
            p.file_name().is_some_and(|n| {
                let n = n.to_string_lossy();
                !n.starts_with('.') && n != PASTA_ANOTACOES_PESSOAIS && n != PASTA_PERFIL_CLAUDE
            })
        })
        .collect();
    filhas.sort();
    filhas
        .iter()
        .find_map(|p| achar_sobre_mim(p, profundidade + 1))
}

/// Entradas candidatas de uma nota: cada item de lista e cada parágrafo vira uma entrada;
/// títulos, blocos de código, separadores e o frontmatter ficam de fora.
pub fn entradas_da_nota(texto: &str) -> Vec<String> {
    let normalizado = texto.replace("\r\n", "\n");
    let (_, corpo) = separar_frontmatter(&normalizado);
    let mut entradas = Vec::new();
    let mut atual = String::new();
    let mut em_codigo = false;
    let fechar = |atual: &mut String, entradas: &mut Vec<String>| {
        let limpo = normalizar_entrada(atual);
        if limpo.chars().count() >= 3 && !contem_delimitador(&limpo) {
            entradas.push(limpo);
        }
        atual.clear();
    };
    for linha in corpo.lines() {
        let aparada = linha.trim();
        if aparada.starts_with("```") || aparada.starts_with("~~~") {
            em_codigo = !em_codigo;
            fechar(&mut atual, &mut entradas);
            continue;
        }
        if em_codigo {
            continue;
        }
        let separador = !aparada.is_empty()
            && aparada.chars().all(|c| matches!(c, '-' | '*' | '_' | ' '))
            && aparada.chars().filter(|c| !c.is_whitespace()).count() >= 3;
        if aparada.is_empty() || aparada.starts_with('#') || separador {
            fechar(&mut atual, &mut entradas);
            continue;
        }
        if let Some(item) = item_de_lista(aparada) {
            fechar(&mut atual, &mut entradas);
            atual.push_str(item);
            continue;
        }
        if !atual.is_empty() {
            atual.push('\n');
        }
        atual.push_str(aparada);
    }
    fechar(&mut atual, &mut entradas);
    entradas
}

fn item_de_lista(linha: &str) -> Option<&str> {
    for marca in ["- [ ] ", "- [x] ", "- ", "* ", "+ "] {
        if let Some(resto) = linha.strip_prefix(marca) {
            return Some(resto.trim());
        }
    }
    let digitos = linha.chars().take_while(|c| c.is_ascii_digit()).count();
    if digitos > 0 {
        let resto = &linha[digitos..];
        if let Some(r) = resto
            .strip_prefix(". ")
            .or_else(|| resto.strip_prefix(") "))
        {
            return Some(r.trim());
        }
    }
    None
}

fn relativo(cofre: &Path, caminho: &Path) -> String {
    caminho
        .strip_prefix(cofre)
        .map(|r| {
            r.components()
                .map(|c| c.as_os_str().to_string_lossy().to_string())
                .collect::<Vec<_>>()
                .join("/")
        })
        .unwrap_or_else(|_| caminho.display().to_string())
}

/// Prévia da migração (só leitura): o que cabe no orçamento do `USER.md`.
pub fn previa(
    cofre: &Path,
    pasta_dados: &Path,
    pasta_perfil: &str,
    redator: Option<&Redator>,
) -> Resultado<PreviaMigracao> {
    let orcamento = carregar_config(pasta_dados).orcamentos.de(Escopo::Usuario);
    let alvo = alvo_usuario(cofre);
    let (atual, _) = ler_documento(&alvo)?;
    let pasta = localizar_pasta_perfil(cofre, pasta_perfil);
    let mut fontes_lidas = Vec::new();
    let mut candidatas: Vec<String> = Vec::new();
    let mut recusadas = 0;
    let mut duplicadas = 0;
    if let Some(pasta) = &pasta {
        for arquivo in fontes(pasta) {
            let Ok(texto) = fs::read_to_string(&arquivo) else {
                continue;
            };
            let entradas = entradas_da_nota(&texto);
            fontes_lidas.push(FonteMigracao {
                relativo: relativo(cofre, &arquivo),
                entradas: entradas.len(),
            });
            for entrada in entradas {
                match varrer(&entrada, redator) {
                    Ok(v) if atual.entradas.contains(&v.texto) => duplicadas += 1,
                    Ok(v) if candidatas.contains(&v.texto) => {}
                    Ok(v) => candidatas.push(v.texto),
                    Err(_) => recusadas += 1,
                }
            }
        }
    }
    let mut selecionadas = Vec::new();
    let mut excedentes = Vec::new();
    let mut todas = atual.entradas.clone();
    for c in candidatas {
        todas.push(c.clone());
        if contar_caracteres(&todas) <= orcamento {
            selecionadas.push(c);
        } else {
            todas.pop();
            excedentes.push(c);
        }
    }
    Ok(PreviaMigracao {
        pasta_perfil: pasta.as_deref().map(|p| relativo(cofre, p)),
        fontes: fontes_lidas,
        selecionadas,
        excedentes,
        recusadas,
        duplicadas,
        caracteres_atuais: atual.caracteres(),
        caracteres_finais: contar_caracteres(&todas),
        orcamento,
    })
}

/// Aplica a migração: grava no `USER.md` as entradas escolhidas (`selecao`) ou, sem escolha, as
/// selecionadas pela prévia. Passa pelo orçamento, pela varredura e pelo Registro de mutações.
pub fn aplicar(
    memoria: &Memoria,
    cofre: &Path,
    pasta_dados: &Path,
    pasta_perfil: &str,
    selecao: Option<Vec<String>>,
    redator: Option<&Redator>,
) -> Resultado<ResultadoMutacao> {
    let entradas = match selecao {
        Some(lista) => lista,
        None => previa(cofre, pasta_dados, pasta_perfil, redator)?.selecionadas,
    };
    let operacoes: Vec<Operacao> = entradas
        .into_iter()
        .filter(|e| !e.trim().is_empty())
        .map(|conteudo| Operacao::Adicionar { conteudo })
        .collect();
    if operacoes.is_empty() {
        return Err(ErroAprendizado::Invalido(
            "nada para migrar: nenhuma entrada nova de Perfil para o Claude ou Sobre mim.md cabe no USER.md".to_string(),
        ));
    }
    let orcamento = carregar_config(pasta_dados).orcamentos.de(Escopo::Usuario);
    memoria.mutar(
        &alvo_usuario(cofre),
        orcamento,
        &operacoes,
        ORIGEM_MIGRACAO,
        "migracao",
        redator,
    )
}

#[cfg(test)]
mod testes {
    use super::*;

    #[test]
    fn entradas_por_item_e_paragrafo_sem_titulos_nem_codigo() {
        let texto = "---\ntags: [x]\n---\n# Título\n\n- Prefere pt-BR\n- Usa Windows\n  continua\n\nParágrafo um\nlinha dois\n\n```\ncodigo\n```\n---\n1. Numerado\n";
        assert_eq!(
            entradas_da_nota(texto),
            vec![
                "Prefere pt-BR",
                "Usa Windows\ncontinua",
                "Parágrafo um\nlinha dois",
                "Numerado"
            ]
        );
    }
}
