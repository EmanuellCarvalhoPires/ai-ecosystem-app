//! Parser de CSV e TSV (porte de tabular-parser.ts) e ajudantes de referência de célula
//! no estilo de planilha.

const DELIMITADORES: [char; 3] = [',', ';', '\t'];

/// Resultado de `analisar_delimitado`: o delimitador detectado e as linhas de células.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TabelaDelimitada {
    pub delimitador: char,
    pub linhas: Vec<Vec<String>>,
}

/// Letra da coluna para um índice a partir de 0: 0 vira "A", 25 vira "Z", 26 vira "AA".
pub fn letra_da_coluna(indice0: usize) -> String {
    let mut letras: Vec<char> = Vec::new();
    let mut n = indice0 + 1;
    while n > 0 {
        let resto = (n - 1) % 26;
        letras.push((b'A' + resto as u8) as char);
        n = (n - 1) / 26;
    }
    letras.iter().rev().collect()
}

/// Inverso de `letra_da_coluna`, sem diferenciar maiúsculas. `None` quando a letra é inválida.
pub fn indice_da_coluna(letra: &str) -> Option<usize> {
    let maiuscula = letra.to_uppercase();
    if maiuscula.is_empty() || !maiuscula.chars().all(|c| c.is_ascii_uppercase()) {
        return None;
    }
    let mut valor: usize = 0;
    for c in maiuscula.chars() {
        valor = valor
            .saturating_mul(26)
            .saturating_add(c as usize - 'A' as usize + 1);
    }
    Some(valor - 1)
}

/// Referência da célula a partir de coluna (base 0) e linha (base 1): `referencia_celula(1, 14)` é "B14".
pub fn referencia_celula(coluna0: usize, linha1: usize) -> String {
    format!("{}{}", letra_da_coluna(coluna0), linha1)
}

/// Conta os delimitadores candidatos no primeiro registro não vazio, fora de aspas.
fn contar_delimitadores(texto: &[char]) -> [usize; 3] {
    let mut contagem = [0usize; 3];
    let mut dentro_aspas = false;
    let mut iniciou = false;
    for &ch in texto {
        if ch == '"' {
            dentro_aspas = !dentro_aspas;
            iniciou = true;
            continue;
        }
        if !dentro_aspas && (ch == '\n' || ch == '\r') {
            if iniciou {
                break;
            }
            continue;
        }
        let posicao = DELIMITADORES.iter().position(|&d| d == ch);
        match posicao {
            Some(p) if !dentro_aspas => {
                contagem[p] += 1;
                iniciou = true;
            }
            _ => {
                if ch != ' ' && ch != '\t' {
                    iniciou = true;
                }
            }
        }
    }
    contagem
}

/// Escolhe o delimitador de maior contagem; empate ou zero voltam para ",".
fn detectar_delimitador(texto: &[char]) -> char {
    let contagem = contar_delimitadores(texto);
    let mut melhor = ',';
    let mut maximo = 0;
    let mut empate = false;
    for (i, &delimitador) in DELIMITADORES.iter().enumerate() {
        let valor = contagem[i];
        if valor > maximo {
            maximo = valor;
            melhor = delimitador;
            empate = false;
        } else if valor == maximo && valor > 0 {
            empate = true;
        }
    }
    if maximo == 0 || empate {
        ','
    } else {
        melhor
    }
}

/// Lê texto CSV/TSV em linhas de células; aceita campos entre aspas e BOM no início.
pub fn analisar_delimitado(texto: &str) -> TabelaDelimitada {
    let sem_bom = texto.strip_prefix('\u{feff}').unwrap_or(texto);
    let chars: Vec<char> = sem_bom.chars().collect();
    let delimitador = detectar_delimitador(&chars);

    let mut linhas: Vec<Vec<String>> = Vec::new();
    // Linhas em branco esperam aqui: só contam se um registro não vazio vier depois delas.
    let mut pendentes: Vec<Vec<String>> = Vec::new();
    let mut linha: Vec<String> = Vec::new();
    let mut campo = String::new();
    let mut dentro_aspas = false;
    let mut tem_conteudo = false;

    // Fecha o registro atual: vai para `linhas` (com as vazias pendentes antes) ou fica pendente.
    fn fechar_linha(
        linha: &mut Vec<String>,
        campo: &mut String,
        tem_conteudo: &mut bool,
        pendentes: &mut Vec<Vec<String>>,
        linhas: &mut Vec<Vec<String>>,
    ) {
        linha.push(std::mem::take(campo));
        let pronta = std::mem::take(linha);
        if *tem_conteudo {
            linhas.append(pendentes);
            linhas.push(pronta);
        } else {
            pendentes.push(pronta);
        }
        *tem_conteudo = false;
    }

    let mut i = 0;
    while i < chars.len() {
        let ch = chars[i];
        i += 1;
        if ch != '\n' && ch != '\r' {
            tem_conteudo = true;
        }
        if dentro_aspas {
            if ch == '"' {
                if chars.get(i) == Some(&'"') {
                    campo.push('"');
                    i += 1;
                } else {
                    dentro_aspas = false;
                }
            } else {
                campo.push(ch);
            }
            continue;
        }
        if ch == '"' && campo.is_empty() {
            dentro_aspas = true;
        } else if ch == delimitador {
            linha.push(std::mem::take(&mut campo));
        } else if ch == '\r' && chars.get(i) == Some(&'\n') {
            continue;
        } else if ch == '\n' || ch == '\r' {
            fechar_linha(
                &mut linha,
                &mut campo,
                &mut tem_conteudo,
                &mut pendentes,
                &mut linhas,
            );
        } else {
            campo.push(ch);
        }
    }

    // Grava o último registro, a menos que o texto termine em quebra de linha.
    // Linhas em branco no fim (pendentes) são descartadas de propósito.
    if tem_conteudo {
        fechar_linha(
            &mut linha,
            &mut campo,
            &mut tem_conteudo,
            &mut pendentes,
            &mut linhas,
        );
    }

    TabelaDelimitada {
        delimitador,
        linhas,
    }
}

#[cfg(test)]
mod testes {
    use super::*;

    fn l(itens: &[&[&str]]) -> Vec<Vec<String>> {
        itens
            .iter()
            .map(|r| r.iter().map(|c| c.to_string()).collect())
            .collect()
    }

    #[test]
    fn converte_indices_de_coluna_em_letras() {
        assert_eq!(letra_da_coluna(0), "A");
        assert_eq!(letra_da_coluna(25), "Z");
        assert_eq!(letra_da_coluna(26), "AA");
        assert_eq!(letra_da_coluna(701), "ZZ");
    }

    #[test]
    fn converte_letras_em_indice_aceitando_minusculas_e_rejeitando_invalidos() {
        assert_eq!(indice_da_coluna("AA"), Some(26));
        assert_eq!(indice_da_coluna("aa"), Some(26));
        assert_eq!(indice_da_coluna("1"), None);
        assert_eq!(indice_da_coluna(""), None);
    }

    #[test]
    fn monta_a_referencia_da_celula() {
        assert_eq!(referencia_celula(1, 14), "B14");
    }

    #[test]
    fn detecta_ponto_e_virgula_e_le_as_linhas() {
        assert_eq!(
            analisar_delimitado("id;nome\n1;Ana\n2;Beto\n"),
            TabelaDelimitada {
                delimitador: ';',
                linhas: l(&[&["id", "nome"], &["1", "Ana"], &["2", "Beto"]]),
            }
        );
    }

    #[test]
    fn trata_campos_entre_aspas_com_delimitador_e_aspas_duplicadas() {
        let t = analisar_delimitado("a,b\n\"x,y\",\"dis \"\"ok\"\"\"\n");
        assert_eq!(
            t.linhas[1],
            vec!["x,y".to_string(), "dis \"ok\"".to_string()]
        );
    }

    #[test]
    fn detecta_tabulacao_em_texto_tsv() {
        assert_eq!(analisar_delimitado("a\tb\n1\t2\n").delimitador, '\t');
    }

    #[test]
    fn remove_o_bom_do_inicio() {
        assert_eq!(analisar_delimitado("\u{feff}a,b\n").linhas[0][0], "a");
    }

    #[test]
    fn usa_virgula_quando_nao_ha_delimitador_ou_ha_empate() {
        assert_eq!(analisar_delimitado("texto simples\n").delimitador, ',');
        assert_eq!(analisar_delimitado("a;b,c\n").delimitador, ',');
    }

    #[test]
    fn aceita_crlf_ignora_a_linha_vazia_final_e_nao_preenche_colunas_faltantes() {
        assert_eq!(
            analisar_delimitado("a,b,c\r\n1,2\r\n"),
            TabelaDelimitada {
                delimitador: ',',
                linhas: l(&[&["a", "b", "c"], &["1", "2"]]),
            }
        );
    }

    #[test]
    fn aceita_quebra_de_linha_dentro_de_campo_entre_aspas() {
        let t = analisar_delimitado("a,b\n\"linha1\nlinha2\",x\n");
        assert_eq!(
            t.linhas[1],
            vec!["linha1\nlinha2".to_string(), "x".to_string()]
        );
    }

    #[test]
    fn ignora_linhas_vazias_no_fim_do_texto() {
        assert_eq!(analisar_delimitado("a,b\n\n").linhas, l(&[&["a", "b"]]));
        assert_eq!(
            analisar_delimitado("a,b\n1,2\n\n").linhas,
            l(&[&["a", "b"], &["1", "2"]])
        );
        assert_eq!(
            analisar_delimitado("a,b\r\n1,2\r\n\r\n").linhas,
            l(&[&["a", "b"], &["1", "2"]])
        );
        assert_eq!(
            analisar_delimitado("a,b\n1,2\n\n\n").linhas,
            l(&[&["a", "b"], &["1", "2"]])
        );
    }

    #[test]
    fn mantem_linhas_vazias_no_meio_do_texto() {
        assert_eq!(
            analisar_delimitado("a\n\nb\n").linhas,
            l(&[&["a"], &[""], &["b"]])
        );
    }
}
