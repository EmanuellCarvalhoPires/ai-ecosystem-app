//! Escolha do cabeçalho pedido (porte de cabecalho.ts).

use crate::texto::normalizar;

/// Pontuação: 4 exato, 3 prefixo de palavra inteira, 2 prefixo, 1 contém, 0 não casa.
fn pontuar(titulo: &str, alvo: &str) -> u8 {
    if titulo == alvo {
        return 4;
    }
    if let Some(resto) = titulo.strip_prefix(alvo) {
        return match resto.chars().next() {
            None => 3,
            Some(c) if !c.is_ascii_lowercase() && !c.is_ascii_digit() => 3,
            Some(_) => 2,
        };
    }
    u8::from(titulo.contains(alvo))
}

/// Índice do cabeçalho que melhor casa com o título pedido. Em empate vence o primeiro.
pub fn escolher_cabecalho<T>(
    itens: &[T],
    titulo: impl Fn(&T) -> &str,
    alvo: &str,
) -> Option<usize> {
    let a = normalizar(alvo);
    if a.is_empty() {
        return None;
    }
    let mut melhor: Option<usize> = None;
    let mut melhor_pontos = 0;
    for (i, item) in itens.iter().enumerate() {
        let pontos = pontuar(&normalizar(titulo(item)), &a);
        // Estritamente maior: em empate vence o primeiro cabeçalho na ordem do documento.
        if pontos > melhor_pontos {
            melhor = Some(i);
            melhor_pontos = pontos;
        }
    }
    melhor
}

#[cfg(test)]
mod testes {
    use super::*;

    fn escolher<'a>(itens: &'a [&'a str], alvo: &str) -> Option<&'a str> {
        escolher_cabecalho(itens, |s| s, alvo).map(|i| itens[i])
    }

    #[test]
    fn prefere_o_exato_a_um_que_apenas_comeca_igual() {
        assert_eq!(escolher(&["Catálogo de Logs", "Log"], "Log"), Some("Log"));
    }

    #[test]
    fn prefere_o_prefixo_de_palavra_inteira() {
        assert_eq!(
            escolher(
                &["Fluxos Automatizados", "Fluxo de Desenvolvimento"],
                "Fluxo"
            ),
            Some("Fluxo de Desenvolvimento")
        );
    }

    #[test]
    fn o_exato_vence_o_prefixo_de_palavra_inteira() {
        assert_eq!(
            escolher(
                &["Fluxos Automatizados", "Fluxo", "Fluxo de Desenvolvimento"],
                "fluxo"
            ),
            Some("Fluxo")
        );
    }

    #[test]
    fn prefere_o_prefixo_de_palavra_a_um_que_contem_no_meio() {
        assert_eq!(
            escolher(&["Catálogo de Logs", "Logs de hoje"], "Logs"),
            Some("Logs de hoje")
        );
    }

    #[test]
    fn nenhum_casa() {
        assert_eq!(escolher(&["Outra"], "Passos"), None);
    }

    #[test]
    fn ignora_acentos() {
        assert_eq!(
            escolher(&["Notificações no Telegram"], "notificacoes"),
            Some("Notificações no Telegram")
        );
    }

    #[test]
    fn alvo_vazio() {
        assert_eq!(escolher(&["Qualquer"], ""), None);
        assert_eq!(escolher(&["Qualquer"], "   "), None);
    }

    #[test]
    fn empate_devolve_o_primeiro() {
        assert_eq!(escolher(&["Plano A", "Plano B"], "Plano"), Some("Plano A"));
    }
}
