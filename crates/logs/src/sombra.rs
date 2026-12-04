//! Comparação entre notas geradas no modo sombra e notas correspondentes no cofre.

use std::collections::HashMap;
use std::fs;
use std::path::{Path, PathBuf};

use ai_ecosystem_core::redacao::redigir_externo;
use regex::Regex;

use crate::adocao;

const LIMITE_TRECHO_DIFERENCA: usize = 2000;

/// Resultado da comparação entre a nota gravada em sombra e a nota do cofre.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ResumoDiferenca {
    pub resumo: String,
    pub cofre: String,
    pub sombra: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct EntradaComparacao {
    carimbo: String,
    titulo: String,
    solicitacao: String,
    resposta: String,
}

/// Compara a nota gerada em `saida/nota_relativa` com a nota do `cofre` que possui a mesma propriedade `sessao`.
/// Devolve `None` se não houver nota correspondente no cofre ou se todas as entradas em comum forem idênticas.
pub fn comparar_com_cofre(
    cofre: &Path,
    saida: &Path,
    nota_relativa: &str,
) -> Option<ResumoDiferenca> {
    let caminho_sombra = saida.join(nota_relativa);
    let conteudo_sombra = ler_texto_normalizado(&caminho_sombra)?;
    let sessao = extrair_sessao_frontmatter(&conteudo_sombra)?;
    let mut ids = vec![sessao.clone()];
    if let Some(sem_local) = sessao.strip_prefix("local_") {
        if !sem_local.is_empty() {
            ids.push(sem_local.to_string());
        }
    } else {
        ids.push(format!("local_{sessao}"));
    }

    let caminho_cofre = adocao::procurar_por_sessao(cofre, &[PathBuf::from("")], &ids)?;
    let conteudo_cofre = ler_texto_normalizado(&caminho_cofre)?;

    let entradas_cofre = extrair_entradas(&conteudo_cofre);
    let entradas_sombra = extrair_entradas(&conteudo_sombra);

    comparar_entradas(&entradas_cofre, &entradas_sombra)
}

fn ler_texto_normalizado(caminho: &Path) -> Option<String> {
    let bruto = fs::read_to_string(caminho).ok()?;
    let sem_bom = bruto.strip_prefix('\u{feff}').unwrap_or(&bruto);
    Some(sem_bom.replace("\r\n", "\n").replace('\r', "\n"))
}

fn extrair_sessao_frontmatter(conteudo: &str) -> Option<String> {
    let mut linhas = conteudo.lines();
    if linhas.next()?.trim() != "---" {
        return None;
    }

    for linha in linhas {
        let aparada = linha.trim();
        if aparada == "---" {
            break;
        }
        if let Some(resto) = aparada.strip_prefix("sessao:") {
            let valor = resto.trim().trim_matches('"').trim_matches('\'').trim();
            if !valor.is_empty() {
                return Some(valor.to_string());
            }
            return None;
        }
    }

    None
}

fn extrair_entradas(conteudo: &str) -> Vec<EntradaComparacao> {
    let re = Regex::new(r"(?m)^##\s+.*?(\d{2}/\d{2}/\d{4}\s*-\s*\d{2}:\d{2})\s*-\s*(.*)$")
        .expect("regex de cabeçalho de entrada válido");

    let mut cabecalhos = Vec::new();
    for cap in re.captures_iter(conteudo) {
        let Some(total) = cap.get(0) else {
            continue;
        };
        let carimbo = cap
            .get(1)
            .map(|m| normalizar_carimbo(m.as_str()))
            .unwrap_or_default();
        let titulo = cap
            .get(2)
            .map(|m| m.as_str().trim().to_string())
            .unwrap_or_default();
        cabecalhos.push((total.start(), total.end(), carimbo, titulo));
    }

    let mut saida = Vec::with_capacity(cabecalhos.len());
    for i in 0..cabecalhos.len() {
        let (_, fim_cabecalho, ref carimbo, ref titulo) = cabecalhos[i];
        let fim_secao = cabecalhos
            .get(i + 1)
            .map(|(inicio, _, _, _)| *inicio)
            .unwrap_or(conteudo.len());
        let corpo = conteudo[fim_cabecalho..fim_secao].trim();
        let (solicitacao, resposta) = extrair_campos_entrada(corpo);
        saida.push(EntradaComparacao {
            carimbo: carimbo.clone(),
            titulo: titulo.clone(),
            solicitacao,
            resposta,
        });
    }

    saida
}

fn normalizar_carimbo(carimbo: &str) -> String {
    let partes: Vec<&str> = carimbo.split('-').map(str::trim).collect();
    if partes.len() == 2 {
        format!("{} - {}", partes[0], partes[1])
    } else {
        carimbo.trim().to_string()
    }
}

fn extrair_campos_entrada(corpo: &str) -> (String, String) {
    let marcador_sol = "**Solicitação:**";
    let marcador_resp = "**Resposta:**";
    let marcador_cont = "\n\n**Resposta (continuação):**";

    let Some(idx_sol) = corpo.find(marcador_sol) else {
        return (String::new(), String::new());
    };
    let apos_sol = &corpo[idx_sol + marcador_sol.len()..];

    let Some(idx_resp) = apos_sol.find(marcador_resp) else {
        return (apos_sol.trim().to_string(), String::new());
    };

    let solicitacao = apos_sol[..idx_resp].trim().to_string();
    let resposta_bruta = apos_sol[idx_resp + marcador_resp.len()..].trim();
    let resposta = if resposta_bruta.contains(marcador_cont) {
        resposta_bruta
            .split(marcador_cont)
            .map(str::trim)
            .filter(|parte| !parte.is_empty())
            .collect::<Vec<_>>()
            .join("\n\n")
    } else {
        resposta_bruta.to_string()
    };

    (solicitacao, resposta)
}

fn chavear_entradas(
    entradas: &[EntradaComparacao],
) -> HashMap<(String, usize), &EntradaComparacao> {
    let mut contadores: HashMap<String, usize> = HashMap::new();
    let mut mapa = HashMap::with_capacity(entradas.len());

    for entrada in entradas {
        let ordinal = {
            let entry = contadores.entry(entrada.carimbo.clone()).or_insert(0);
            let atual = *entry;
            *entry += 1;
            atual
        };
        mapa.insert((entrada.carimbo.clone(), ordinal), entrada);
    }

    mapa
}

fn comparar_entradas(
    entradas_cofre: &[EntradaComparacao],
    entradas_sombra: &[EntradaComparacao],
) -> Option<ResumoDiferenca> {
    let mapa_cofre = chavear_entradas(entradas_cofre);
    let mapa_sombra = chavear_entradas(entradas_sombra);

    let mut comuns = 0usize;
    let mut diferentes = 0usize;
    let mut so_sombra = 0usize;
    let mut trechos_cofre = Vec::new();
    let mut trechos_sombra = Vec::new();
    let mut contadores_sombra: HashMap<String, usize> = HashMap::new();

    for entrada_sombra in entradas_sombra {
        let ordinal = {
            let entry = contadores_sombra
                .entry(entrada_sombra.carimbo.clone())
                .or_insert(0);
            let atual = *entry;
            *entry += 1;
            atual
        };
        let chave = (entrada_sombra.carimbo.clone(), ordinal);
        match mapa_cofre.get(&chave) {
            Some(entrada_cofre) => {
                comuns += 1;
                if *entrada_cofre != entrada_sombra {
                    diferentes += 1;
                    trechos_cofre.push(formatar_entrada(entrada_cofre));
                    trechos_sombra.push(formatar_entrada(entrada_sombra));
                }
            }
            None => {
                so_sombra += 1;
            }
        }
    }

    let so_cofre = mapa_cofre
        .keys()
        .filter(|chave| !mapa_sombra.contains_key(*chave))
        .count();

    if diferentes == 0 {
        return None;
    }

    let resumo = format!(
        "{diferentes} de {comuns} entradas em comum diferem (só no cofre: {so_cofre}, só na sombra: {so_sombra})"
    );
    let cofre = limitar_e_redigir(&trechos_cofre.join("\n\n"));
    let sombra = limitar_e_redigir(&trechos_sombra.join("\n\n"));

    Some(ResumoDiferenca {
        resumo,
        cofre,
        sombra,
    })
}

fn formatar_entrada(entrada: &EntradaComparacao) -> String {
    format!(
        "## {} - {}\n\n**Solicitação:** {}\n\n**Resposta:** {}",
        entrada.carimbo, entrada.titulo, entrada.solicitacao, entrada.resposta
    )
}

fn limitar_e_redigir(texto: &str) -> String {
    let pos_local = crate::redator::redigir(texto);
    let redigido = redigir_externo(&pos_local);
    cortar_texto(&redigido, LIMITE_TRECHO_DIFERENCA)
}

fn cortar_texto(texto: &str, limite: usize) -> String {
    let total = texto.chars().count();
    if total <= limite {
        return texto.to_string();
    }
    if limite <= 3 {
        return texto.chars().take(limite).collect();
    }
    let prefixo: String = texto.chars().take(limite - 3).collect();
    format!("{prefixo}...")
}

#[cfg(test)]
mod testes {
    use std::sync::Arc;

    use ai_ecosystem_core::redacao::definir_redator_externo;
    use tempfile::tempdir;

    use super::*;

    struct LimparRedatorExterno;
    impl Drop for LimparRedatorExterno {
        fn drop(&mut self) {
            definir_redator_externo(None);
        }
    }

    #[test]
    fn retorna_none_quando_nao_ha_nota_no_cofre() {
        let dir = tempdir().unwrap();
        let cofre = dir.path().join("cofre");
        let sombra = dir.path().join("sombra");
        fs::create_dir_all(&cofre).unwrap();
        fs::create_dir_all(&sombra).unwrap();

        let rel = "Sessoes/nota.md";
        fs::create_dir_all(sombra.join("Sessoes")).unwrap();
        fs::write(
            sombra.join(rel),
            "---\nsessao: abc-123\n---\n\n## 21/10/2026 - 10:00 - Teste\n\n**Solicitação:** oi\n\n**Resposta:** olá\n",
        )
        .unwrap();

        assert!(comparar_com_cofre(&cofre, &sombra, rel).is_none());
    }

    #[test]
    fn corta_trecho_em_2000_caracteres_e_redige_segredos() {
        let _guard = LimparRedatorExterno;
        let segredo_cofre = "valor_cofre_ficticio_99999";
        definir_redator_externo(Some(Arc::new(|t: &str| {
            t.replace("valor_cofre_ficticio_99999", "[SEG:TESTE]")
        })));

        let dir = tempdir().unwrap();
        let cofre = dir.path().join("cofre");
        let sombra = dir.path().join("sombra");
        fs::create_dir_all(cofre.join("Logs")).unwrap();
        fs::create_dir_all(sombra.join("Logs")).unwrap();

        let segredo_padrao = "sk-ant-api03-1234567890abcdef1234567890abcdef";
        let longo = "x".repeat(2500);

        fs::write(
            cofre.join("Logs/nota.md"),
            format!(
                "---\nsessao: ses-red\n---\n\n## 21/10/2026 - 10:00 - Título\n\n**Solicitação:** pedido\n\n**Resposta:** {segredo_padrao} {segredo_cofre} {longo}\n"
            ),
        )
        .unwrap();
        fs::write(
            sombra.join("Logs/nota.md"),
            "---\nsessao: ses-red\n---\n\n## 21/10/2026 - 10:00 - Título\n\n**Solicitação:** pedido\n\n**Resposta:** diferente\n",
        )
        .unwrap();

        let dif = comparar_com_cofre(&cofre, &sombra, "Logs/nota.md").expect("deve detectar diff");
        assert!(dif.cofre.chars().count() <= 2000);
        assert!(!dif.cofre.contains(segredo_padrao));
        assert!(!dif.cofre.contains(segredo_cofre));
        assert!(dif.cofre.contains("[SEG:TESTE]"));
        assert!(dif.resumo.contains("1 de 1"));
    }
}
