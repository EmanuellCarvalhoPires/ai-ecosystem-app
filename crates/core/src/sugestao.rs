//! Catálogo federado de tools, lido dos tools.db dos plugins do Obsidian.
//! Sugestão do id certo quando o agente chama uma tool que não existe.

use crate::catalogo::Catalogo;

/// Distância de Levenshtein entre duas strings, por caracteres.
pub fn levenshtein(a: &str, b: &str) -> usize {
    let b: Vec<char> = b.chars().collect();
    let mut anterior: Vec<usize> = (0..=b.len()).collect();
    let mut atual = vec![0; b.len() + 1];
    for (i, ca) in a.chars().enumerate() {
        atual[0] = i + 1;
        for (j, cb) in b.iter().enumerate() {
            let custo = usize::from(ca != *cb);
            atual[j + 1] = (anterior[j] + custo)
                .min(anterior[j + 1] + 1)
                .min(atual[j] + 1);
        }
        std::mem::swap(&mut anterior, &mut atual);
    }
    anterior[b.len()]
}

/// Grupos de verbos equivalentes (português e inglês).
const GRUPOS: &[&[&str]] = &[
    &[
        "set",
        "create",
        "criar",
        "new",
        "novo",
        "definir",
        "gravar",
        "add",
        "adicionar",
    ],
    &["get", "read", "ler", "obter", "show", "mostrar", "describe"],
    &["list", "listar", "ls", "listagem"],
    &["delete", "remove", "remover", "apagar", "excluir", "rm"],
    &["update", "edit", "editar", "atualizar", "alterar"],
    &["run", "executar", "exec", "rodar"],
    &["find", "search", "buscar", "procurar", "pesquisar"],
    &["status", "estado", "saude"],
];

fn mesmo_grupo(a: &str, b: &str) -> bool {
    a == b || GRUPOS.iter().any(|g| g.contains(&a) && g.contains(&b))
}

/// Divide em (prefixo, resto) no primeiro "_".
fn dividir(id: &str) -> (&str, &str) {
    id.split_once('_').unwrap_or((id, ""))
}

fn verbo(resto: &str) -> &str {
    resto.split('_').next().unwrap_or("")
}

/// Sugere até `maximo` ids existentes parecidos com o pedido. Obsoletas nunca entram.
pub fn sugerir(pedido: &str, catalogo: &Catalogo, maximo: usize) -> Vec<String> {
    let normalizado = pedido.trim().to_lowercase().replace(['-', ' '], "_");
    let candidatos: Vec<_> = catalogo
        .todas()
        .filter(|t| t.substituta.is_none())
        .collect();
    if normalizado != pedido && candidatos.iter().any(|t| t.id == normalizado) {
        return vec![normalizado];
    }
    let (prefixo, resto) = dividir(&normalizado);
    let verbo_pedido = verbo(resto);
    let limite = 3usize.max(normalizado.chars().count() / 3);

    let mut pontuados: Vec<(u8, usize, &str)> = Vec::new();
    for t in candidatos {
        let (p, r) = dividir(&t.id);
        if p == prefixo {
            let nivel = if mesmo_grupo(verbo_pedido, verbo(r)) {
                0
            } else {
                1
            };
            pontuados.push((nivel, levenshtein(resto, r), t.id.as_str()));
        } else {
            let d = levenshtein(&normalizado, &t.id);
            if d <= limite {
                pontuados.push((2, d, t.id.as_str()));
            }
        }
    }
    pontuados.sort();
    pontuados
        .into_iter()
        .take(maximo)
        .map(|(_, _, id)| id.to_string())
        .collect()
}

#[cfg(test)]
mod testes {
    use super::*;
    use crate::catalogo::ToolCatalogo;

    fn tool(id: &str, resumo: &str) -> ToolCatalogo {
        ToolCatalogo {
            id: id.to_string(),
            modulo: "m".to_string(),
            titulo: None,
            resumo: resumo.to_string(),
            descricao: String::new(),
            categoria: String::new(),
            efeito: "leitura".to_string(),
            exposicao: "indice".to_string(),
            kind: "tool".to_string(),
            schema: None,
            substituta: resumo
                .strip_prefix("Obsoleta: use ")
                .map(|s| s.split(' ').next().unwrap_or("").to_string()),
        }
    }

    fn catalogo() -> Catalogo {
        Catalogo::a_partir_de(vec![
            tool("logs_set", "Grava"),
            tool("logs_status", "Estado"),
            tool("logs_rename", "Renomeia"),
            tool("logs_add_fact", "Fato"),
            tool("logs_create", "Obsoleta: use logs_set (mesmos argumentos)"),
            tool("kanban_list_boards", "Lista"),
            tool("kanban_get_board", "Quadro"),
        ])
    }

    #[test]
    fn criar_sugere_set_e_nunca_a_obsoleta() {
        let r = sugerir("logs_criar", &catalogo(), 5);
        assert_eq!(r[0], "logs_set");
        assert!(!r.contains(&"logs_create".to_string()));
    }

    #[test]
    fn list_board_sugere_list_boards() {
        let r = sugerir("kanban_list_board", &catalogo(), 3);
        assert_eq!(r[0], "kanban_list_boards");
    }

    #[test]
    fn sem_parecido_devolve_vazio() {
        assert!(sugerir("zzzz", &catalogo(), 5).is_empty());
    }

    #[test]
    fn maiuscula_e_hifen_devolvem_so_o_id() {
        assert_eq!(sugerir("LOGS-SET", &catalogo(), 5), vec!["logs_set"]);
    }

    #[test]
    fn distancia_de_levenshtein() {
        assert_eq!(levenshtein("create", "set"), 4);
        assert_eq!(levenshtein("", "abc"), 3);
    }
}
