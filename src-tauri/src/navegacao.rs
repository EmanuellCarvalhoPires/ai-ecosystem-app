//! Comandos de navegação do cofre: árvore, busca, tags, menções, grafo, operações de arquivo,
//! histórico, favoritos e nota diária.

use std::path::Path;
use std::sync::Arc;
use std::time::{SystemTime, UNIX_EPOCH};

use ai_ecosystem_core::pastas::{self, pasta_dados, ARQUIVO_FAVORITOS, PASTA_HISTORICO};
use ai_ecosystem_index::cofre::IndiceCofre;
use ai_ecosystem_index::navegacao::{
    self as indice, DeltaArvore, EntradaArvore, Grafo, LinkSaida, Mencao, OpcoesGrafo,
    ResultadoBusca, TagContagem,
};
use ai_ecosystem_index::parser::Cabecalho;
use ai_ecosystem_notas::arquivos::{self, RelatorioRenomeacao};
use ai_ecosystem_notas::caminho::{
    normalizar_relativo, normalizar_relativo_arquivo, normalizar_relativo_pasta, resolver_no_cofre,
    resolver_pasta_no_cofre,
};
use ai_ecosystem_notas::historico::{self, VersaoHistorico};
use ai_ecosystem_notas::nota::ResultadoSalvar;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use tauri::State;

use super::notas::{em_segundo_plano, pasta_do_cofre};
use super::{texto, EstadoApp};

/// Erro devolvido quando um comando precisa do índice do cofre e o app está travado.
const ERRO_INDICE_FECHADO: &str = "O índice do cofre não está aberto. Destrave o app.";

/// Quantidade máxima de favoritos guardados.
pub(crate) const LIMITE_FAVORITOS: usize = 500;

/// Versão do formato do arquivo de favoritos.
const VERSAO_ARQUIVO_FAVORITOS: u32 = 1;

/// Instante atual em milissegundos desde 1970.
pub(crate) fn agora_ms() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| i64::try_from(d.as_millis()).unwrap_or(i64::MAX))
        .unwrap_or(0)
}

// ---------------------------------------------------------------------------
// Favoritos
// ---------------------------------------------------------------------------

/// Arquivo favorito do cofre.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub(crate) struct Favorito {
    pub caminho: String,
    #[serde(default)]
    pub titulo: Option<String>,
}

/// Conteúdo de `favoritos.json`.
#[derive(Debug, Serialize, Deserialize)]
struct ArquivoFavoritos {
    #[serde(default)]
    versao: u32,
    #[serde(default)]
    itens: Vec<Favorito>,
}

/// Percorre os itens do bookmarks.json do Obsidian (grupos incluídos) e junta os arquivos.
fn coletar_bookmarks(itens: &[Value], saida: &mut Vec<Favorito>) {
    for item in itens {
        match item.get("type").and_then(Value::as_str) {
            Some(tipo @ ("file" | "folder")) => {
                let Some(caminho) = item.get("path").and_then(Value::as_str) else {
                    continue;
                };
                // Arquivo precisa de extensão; pasta, não.
                let normalizado = if tipo == "folder" {
                    normalizar_relativo_pasta(caminho)
                } else {
                    normalizar_relativo_arquivo(caminho)
                };
                let Ok(normalizado) = normalizado else {
                    continue;
                };
                if saida.iter().any(|f| f.caminho == normalizado) {
                    continue;
                }
                let titulo = item
                    .get("title")
                    .and_then(Value::as_str)
                    .filter(|t| !t.trim().is_empty())
                    .map(str::to_string);
                saida.push(Favorito {
                    caminho: normalizado,
                    titulo,
                });
            }
            Some("group") => {
                if let Some(filhos) = item.get("items").and_then(Value::as_array) {
                    coletar_bookmarks(filhos, saida);
                }
            }
            _ => {}
        }
    }
}

/// Converte o conteúdo de `.obsidian\bookmarks.json` em favoritos: itens "file" e "folder" de caminho
/// válido (grupos são percorridos), sem repetir caminho. JSON inválido devolve lista vazia.
pub(crate) fn importar_bookmarks(texto: &str) -> Vec<Favorito> {
    let Ok(dados) = serde_json::from_str::<Value>(texto.trim_start_matches('\u{feff}')) else {
        return Vec::new();
    };
    let mut saida = Vec::new();
    if let Some(itens) = dados.get("items").and_then(Value::as_array) {
        coletar_bookmarks(itens, &mut saida);
    }
    saida
}

/// Grava os favoritos em `<pasta_dados>\favoritos.json`.
fn gravar_favoritos(pasta_dados: &Path, itens: &[Favorito]) -> Result<(), String> {
    let arquivo = ArquivoFavoritos {
        versao: VERSAO_ARQUIVO_FAVORITOS,
        itens: itens.to_vec(),
    };
    let conteudo = serde_json::to_string_pretty(&arquivo).map_err(texto)?;
    pastas::gravar_atomico(&pasta_dados.join(ARQUIVO_FAVORITOS), conteudo.as_bytes()).map_err(texto)
}

/// Lê os favoritos do app. Se `favoritos.json` ainda não existe, importa uma única vez o
/// `.obsidian\bookmarks.json` do cofre (só leitura) e grava o resultado.
pub(crate) fn ler_favoritos_em(pasta_dados: &Path, cofre: &Path) -> Vec<Favorito> {
    let arquivo = pasta_dados.join(ARQUIVO_FAVORITOS);
    if arquivo.exists() {
        return std::fs::read_to_string(&arquivo)
            .ok()
            .and_then(|t| {
                serde_json::from_str::<ArquivoFavoritos>(t.trim_start_matches('\u{feff}')).ok()
            })
            .map(|a| a.itens)
            .unwrap_or_default();
    }
    let Ok(bookmarks) = std::fs::read_to_string(cofre.join(".obsidian").join("bookmarks.json"))
    else {
        return Vec::new();
    };
    let itens = importar_bookmarks(&bookmarks);
    // Se não gravar, a importação se repete na próxima leitura; a lista devolvida vale igual.
    let _ = gravar_favoritos(pasta_dados, &itens);
    itens
}

/// Valida, limpa e grava os favoritos: caminhos normalizados, sem repetidos (vale a primeira
/// ocorrência) e no máximo `LIMITE_FAVORITOS`.
pub(crate) fn salvar_favoritos_em(
    pasta_dados: &Path,
    itens: Vec<Favorito>,
) -> Result<Vec<Favorito>, String> {
    let mut limpos: Vec<Favorito> = Vec::new();
    for item in itens {
        // Favorito é arquivo ou pasta: só as regras gerais de segurança do caminho.
        let caminho = normalizar_relativo_pasta(&item.caminho).map_err(texto)?;
        if limpos.iter().any(|f| f.caminho == caminho) {
            continue;
        }
        limpos.push(Favorito {
            caminho,
            titulo: item.titulo,
        });
    }
    limpos.truncate(LIMITE_FAVORITOS);
    gravar_favoritos(pasta_dados, &limpos)?;
    Ok(limpos)
}

/// Acompanha um arquivo ou pasta renomeado: o caminho igual a `de` vira `para`, e (pasta) os
/// caminhos dentro de `de` trocam o prefixo.
pub(crate) fn renomear_favoritos(
    itens: &[Favorito],
    de: &str,
    para: &str,
    eh_pasta: bool,
) -> Vec<Favorito> {
    let prefixo = format!("{de}/");
    itens
        .iter()
        .map(|item| {
            let caminho = if eh_pasta {
                match item.caminho.strip_prefix(&prefixo) {
                    Some(resto) => format!("{para}/{resto}"),
                    None => item.caminho.clone(),
                }
            } else if item.caminho == de {
                para.to_string()
            } else {
                item.caminho.clone()
            };
            Favorito {
                caminho,
                titulo: item.titulo.clone(),
            }
        })
        .collect()
}

/// Tira dos favoritos o arquivo excluído ou, para pasta, tudo o que estava dentro dela.
pub(crate) fn remover_favoritos(
    itens: &[Favorito],
    caminho: &str,
    eh_pasta: bool,
) -> Vec<Favorito> {
    let prefixo = format!("{caminho}/");
    itens
        .iter()
        .filter(|item| {
            if eh_pasta {
                !item.caminho.starts_with(&prefixo)
            } else {
                item.caminho != caminho
            }
        })
        .cloned()
        .collect()
}

// ---------------------------------------------------------------------------
// Nota diária
// ---------------------------------------------------------------------------

/// Abre a nota diária do dia: tenta o molde `nota_diaria` via módulo opcional `moldes` quando
/// instalado; sem o módulo ou sem o molde, cria/abre `YYYY-MM-DD.md` na raiz do cofre.
fn nota_diaria_em(pasta_dados: &Path, cofre: &Path) -> Result<String, String> {
    let sem_segredos = std::collections::BTreeMap::new();
    let args = serde_json::json!({
        "template_id": "nota_diaria",
        "data": {}
    });
    if let Ok(ai_ecosystem_core::modulos_opcionais::Despacho::Resposta(previa)) =
        ai_ecosystem_core::modulos_opcionais::executar_tool(
            pasta_dados,
            cofre,
            "preview_template",
            args.clone(),
            &sem_segredos,
        )
    {
        if let Some(alvo) = previa
            .pointer("/structuredContent/target_path")
            .or_else(|| previa.get("target_path"))
            .and_then(Value::as_str)
        {
            let normalizado = normalizar_relativo(&alvo.replace('\\', "/")).map_err(texto)?;
            if resolver_no_cofre(cofre, &normalizado)
                .map_err(texto)?
                .is_file()
            {
                return Ok(normalizado);
            }
            if let Ok(ai_ecosystem_core::modulos_opcionais::Despacho::Resposta(criada)) =
                ai_ecosystem_core::modulos_opcionais::executar_tool(
                    pasta_dados,
                    cofre,
                    "create_note_from_template",
                    args,
                    &sem_segredos,
                )
            {
                if let Some(caminho) = criada
                    .pointer("/structuredContent/file_path")
                    .or_else(|| criada.get("file_path"))
                    .and_then(Value::as_str)
                {
                    return Ok(caminho.replace('\\', "/"));
                }
            }
        }
    }

    let hoje = chrono::Local::now().format("%Y-%m-%d").to_string();
    let relativo = format!("{hoje}.md");
    let absoluto = resolver_no_cofre(cofre, &relativo).map_err(texto)?;
    if !absoluto.is_file() {
        let conteudo = format!("---\ndata: {hoje}\n---\n\n# {hoje}\n\n");
        ai_ecosystem_core::pastas::gravar_atomico(&absoluto, conteudo.as_bytes()).map_err(texto)?;
    }
    Ok(relativo)
}

// ---------------------------------------------------------------------------
// Comandos de leitura do índice
// ---------------------------------------------------------------------------

/// Roda `consulta` sobre o índice do cofre fora do executor assíncrono.
async fn ler_indice<T, F>(estado: &EstadoApp, consulta: F) -> Result<T, String>
where
    T: Send + 'static,
    F: FnOnce(&IndiceCofre) -> T + Send + 'static,
{
    let alca = Arc::clone(&estado.alcas.busca);
    em_segundo_plano(move || {
        alca.ler(consulta)
            .ok_or_else(|| ERRO_INDICE_FECHADO.to_string())
    })
    .await
}

/// Pastas e arquivos do cofre.
#[tauri::command]
pub(crate) async fn cofre_arvore(
    estado: State<'_, EstadoApp>,
) -> Result<Vec<EntradaArvore>, String> {
    ler_indice(&estado, indice::arvore).await
}

/// Mudanças incrementais na árvore do cofre para os caminhos informados.
#[tauri::command]
pub(crate) async fn cofre_arvore_delta(
    estado: State<'_, EstadoApp>,
    caminhos: Vec<String>,
) -> Result<DeltaArvore, String> {
    ler_indice(&estado, move |i| indice::arvore_delta(i, &caminhos)).await
}

/// Caminho absoluto da pasta do cofre no sistema de arquivos.
#[tauri::command]
pub(crate) async fn cofre_caminho(estado: State<'_, EstadoApp>) -> Result<String, String> {
    let cofre = pasta_do_cofre(&estado).await?;
    Ok(cofre.display().to_string())
}

/// Busca notas por texto.
#[tauri::command]
pub(crate) async fn cofre_buscar(
    estado: State<'_, EstadoApp>,
    consulta: String,
    limite: usize,
) -> Result<Vec<ResultadoBusca>, String> {
    let alca = Arc::clone(&estado.alcas.busca);
    em_segundo_plano(move || {
        alca.buscar(&consulta, limite)
            .ok_or_else(|| ERRO_INDICE_FECHADO.to_string())
    })
    .await
}

/// Tags do cofre com a contagem de notas.
#[tauri::command]
pub(crate) async fn cofre_tags(estado: State<'_, EstadoApp>) -> Result<Vec<TagContagem>, String> {
    ler_indice(&estado, indice::tags).await
}

/// Notas que têm a tag (ou uma subtag dela).
#[tauri::command]
pub(crate) async fn cofre_notas_da_tag(
    estado: State<'_, EstadoApp>,
    tag: String,
) -> Result<Vec<String>, String> {
    ler_indice(&estado, move |i| indice::notas_com_tag(i, &tag)).await
}

/// Notas que mencionam a nota.
#[tauri::command]
pub(crate) async fn nota_mencoes(
    estado: State<'_, EstadoApp>,
    caminho: String,
) -> Result<Vec<Mencao>, String> {
    ler_indice(&estado, move |i| indice::mencoes(i, &caminho)).await
}

/// Links que saem da nota.
#[tauri::command]
pub(crate) async fn nota_links_saida(
    estado: State<'_, EstadoApp>,
    caminho: String,
) -> Result<Vec<LinkSaida>, String> {
    ler_indice(&estado, move |i| indice::links_saida(i, &caminho)).await
}

/// Cabeçalhos da nota (linha a partir de 0).
#[tauri::command]
pub(crate) async fn nota_cabecalhos(
    estado: State<'_, EstadoApp>,
    caminho: String,
) -> Result<Vec<Cabecalho>, String> {
    ler_indice(&estado, move |i| indice::cabecalhos(i, &caminho)).await
}

/// Grafo de ligações do cofre.
#[tauri::command]
pub(crate) async fn cofre_grafo(
    estado: State<'_, EstadoApp>,
    opcoes: OpcoesGrafo,
) -> Result<Grafo, String> {
    ler_indice(&estado, move |i| indice::grafo(i, &opcoes)).await
}

// ---------------------------------------------------------------------------
// Operações de arquivo
// ---------------------------------------------------------------------------

/// Renomeia ou move um arquivo ou pasta: atualiza links, histórico e favoritos.
#[tauri::command]
pub(crate) async fn arquivo_renomear(
    estado: State<'_, EstadoApp>,
    de: String,
    para: String,
) -> Result<RelatorioRenomeacao, String> {
    let cofre = pasta_do_cofre(&estado).await?;
    let cofre_trabalho = cofre.clone();
    let alca_busca = Arc::clone(&estado.alcas.busca);
    let relatorio = em_segundo_plano(move || {
        let cofre = cofre_trabalho;
        let relatorio = arquivos::renomear(&cofre, &de, &para).map_err(texto)?;
        let dados = pasta_dados();
        let pasta_historico = dados.join(PASTA_HISTORICO);
        for movido in &relatorio.movidos {
            // Melhor esforço: o histórico não deve impedir a operação.
            let _ = historico::mover_historico(&pasta_historico, &movido.de, &movido.para);
        }
        let favoritos = ler_favoritos_em(&dados, &cofre);
        let novos = renomear_favoritos(
            &favoritos,
            &relatorio.de,
            &relatorio.para,
            relatorio.eh_pasta,
        );
        if novos != favoritos {
            let _ = salvar_favoritos_em(&dados, novos);
        }
        let mut afetados = vec![relatorio.de.clone(), relatorio.para.clone()];
        afetados.extend(relatorio.notas_atualizadas.iter().cloned());
        alca_busca.atualizar_caminhos(&afetados);
        Ok(relatorio)
    })
    .await?;
    estado.alcas.notas.indice(&cofre).invalidar();
    Ok(relatorio)
}

/// Cria uma pasta no cofre.
#[tauri::command]
pub(crate) async fn pasta_criar(
    estado: State<'_, EstadoApp>,
    caminho: String,
) -> Result<String, String> {
    let cofre = pasta_do_cofre(&estado).await?;
    let criada =
        em_segundo_plano(move || arquivos::criar_pasta(&cofre, &caminho).map_err(texto)).await?;
    let alca_busca = Arc::clone(&estado.alcas.busca);
    let caminho_indice = criada.clone();
    tokio::task::spawn_blocking(move || {
        alca_busca.atualizar_caminhos(&[caminho_indice]);
    });
    Ok(criada)
}

/// Move um arquivo ou pasta para a lixeira do cofre e o tira dos favoritos.
#[tauri::command]
pub(crate) async fn arquivo_excluir(
    estado: State<'_, EstadoApp>,
    caminho: String,
) -> Result<String, String> {
    let cofre = pasta_do_cofre(&estado).await?;
    let cofre_trabalho = cofre.clone();
    let caminho_normalizado =
        normalizar_relativo_pasta(&caminho).unwrap_or_else(|_| caminho.clone());
    let destino = em_segundo_plano(move || {
        let cofre = cofre_trabalho;
        let eh_pasta = resolver_pasta_no_cofre(&cofre, &caminho)
            .map(|real| real.is_dir())
            .unwrap_or(false);
        let destino = arquivos::excluir_para_lixeira(&cofre, &caminho).map_err(texto)?;
        let normalizado = normalizar_relativo_pasta(&caminho).unwrap_or(caminho);
        let dados = pasta_dados();
        let favoritos = ler_favoritos_em(&dados, &cofre);
        let restantes = remover_favoritos(&favoritos, &normalizado, eh_pasta);
        if restantes != favoritos {
            let _ = salvar_favoritos_em(&dados, restantes);
        }
        Ok(destino)
    })
    .await?;
    estado.alcas.notas.indice(&cofre).invalidar();
    let alca_busca = Arc::clone(&estado.alcas.busca);
    tokio::task::spawn_blocking(move || {
        alca_busca.atualizar_caminhos(&[caminho_normalizado]);
    });
    Ok(destino)
}

// ---------------------------------------------------------------------------
// Histórico
// ---------------------------------------------------------------------------

/// Versões guardadas de um arquivo, da mais nova para a mais antiga.
#[tauri::command]
pub(crate) async fn historico_listar(caminho: String) -> Result<Vec<VersaoHistorico>, String> {
    em_segundo_plano(move || {
        historico::listar_versoes(&pasta_dados().join(PASTA_HISTORICO), &caminho).map_err(texto)
    })
    .await
}

/// Conteúdo de uma versão guardada.
#[tauri::command]
pub(crate) async fn historico_ler(caminho: String, id: String) -> Result<String, String> {
    em_segundo_plano(move || {
        historico::ler_versao(&pasta_dados().join(PASTA_HISTORICO), &caminho, &id).map_err(texto)
    })
    .await
}

/// Volta o arquivo para uma versão guardada.
#[tauri::command]
pub(crate) async fn historico_restaurar(
    estado: State<'_, EstadoApp>,
    caminho: String,
    id: String,
) -> Result<ResultadoSalvar, String> {
    let cofre = pasta_do_cofre(&estado).await?;
    em_segundo_plano(move || {
        historico::restaurar_versao(
            &pasta_dados().join(PASTA_HISTORICO),
            &cofre,
            &caminho,
            &id,
            agora_ms(),
        )
        .map_err(texto)
    })
    .await
}

// ---------------------------------------------------------------------------
// Favoritos e nota diária
// ---------------------------------------------------------------------------

/// Favoritos do app (importa os do Obsidian na primeira leitura).
#[tauri::command]
pub(crate) async fn favoritos_ler(estado: State<'_, EstadoApp>) -> Result<Vec<Favorito>, String> {
    let cofre = pasta_do_cofre(&estado).await?;
    em_segundo_plano(move || Ok(ler_favoritos_em(&pasta_dados(), &cofre))).await
}

/// Salva a lista de favoritos e devolve a lista limpa.
#[tauri::command]
pub(crate) async fn favoritos_salvar(itens: Vec<Favorito>) -> Result<Vec<Favorito>, String> {
    em_segundo_plano(move || salvar_favoritos_em(&pasta_dados(), itens)).await
}

/// Abre a nota diária do dia, criando-a pelo molde `nota_diaria` (quando disponível) ou em Markdown.
#[tauri::command]
pub(crate) async fn nota_diaria(estado: State<'_, EstadoApp>) -> Result<String, String> {
    let cofre = pasta_do_cofre(&estado).await?;
    let dados = pasta_dados();
    em_segundo_plano(move || nota_diaria_em(&dados, &cofre)).await
}

#[cfg(test)]
mod testes {
    use super::*;

    fn favorito(caminho: &str, titulo: Option<&str>) -> Favorito {
        Favorito {
            caminho: caminho.to_string(),
            titulo: titulo.map(str::to_string),
        }
    }

    const BOOKMARKS: &str = r#"{
        "items": [
            {"type": "file", "ctime": 1, "path": "Notas\\a.md", "title": "Alfa"},
            {"type": "file", "path": "b.md", "title": "  "},
            {"type": "folder", "path": "Pasta"},
            {"type": "search", "query": "tag:#x"},
            {"type": "file", "path": "../fora.md"},
            {"type": "file", "path": "semextensao"},
            {"type": "group", "title": "Grupo", "items": [
                {"type": "file", "path": "Dentro/c.md"},
                {"type": "group", "items": [
                    {"type": "file", "path": "Fundo/d.pdf", "title": "Doc"}
                ]}
            ]},
            {"type": "file", "path": "Notas/a.md", "title": "Repetido"}
        ]
    }"#;

    #[test]
    fn importa_favoritos_do_bookmarks() {
        let esperado = vec![
            favorito("Notas/a.md", Some("Alfa")),
            favorito("b.md", None),
            favorito("Pasta", None),
            favorito("Dentro/c.md", None),
            favorito("Fundo/d.pdf", Some("Doc")),
        ];
        assert_eq!(importar_bookmarks(BOOKMARKS), esperado);
        assert!(importar_bookmarks("{ não é json").is_empty());

        let dados = tempfile::tempdir().unwrap();
        let cofre = tempfile::tempdir().unwrap();
        std::fs::create_dir_all(cofre.path().join(".obsidian")).unwrap();
        std::fs::write(
            cofre.path().join(".obsidian").join("bookmarks.json"),
            BOOKMARKS,
        )
        .unwrap();
        assert_eq!(ler_favoritos_em(dados.path(), cofre.path()), esperado);
        // O resultado foi gravado no formato { versao, itens }.
        let gravado: Value = serde_json::from_str(
            &std::fs::read_to_string(dados.path().join(ARQUIVO_FAVORITOS)).unwrap(),
        )
        .unwrap();
        assert_eq!(gravado["versao"], 1);
        assert_eq!(gravado["itens"].as_array().unwrap().len(), 5);
    }

    #[test]
    fn importa_so_uma_vez() {
        let dados = tempfile::tempdir().unwrap();
        let cofre = tempfile::tempdir().unwrap();
        std::fs::write(
            dados.path().join(ARQUIVO_FAVORITOS),
            r#"{"versao": 1, "itens": [{"caminho": "meu.md", "titulo": null}]}"#,
        )
        .unwrap();
        std::fs::create_dir_all(cofre.path().join(".obsidian")).unwrap();
        std::fs::write(
            cofre.path().join(".obsidian").join("bookmarks.json"),
            BOOKMARKS,
        )
        .unwrap();
        assert_eq!(
            ler_favoritos_em(dados.path(), cofre.path()),
            vec![favorito("meu.md", None)]
        );
    }

    #[test]
    fn renomear_favoritos_de_arquivo_e_pasta() {
        let itens = vec![
            favorito("A/x.md", Some("X")),
            favorito("A/sub/y.md", None),
            favorito("AB/z.md", None),
            favorito("outro.md", None),
        ];
        let arquivo = renomear_favoritos(&itens, "A/x.md", "B/x.md", false);
        assert_eq!(arquivo[0], favorito("B/x.md", Some("X")));
        assert_eq!(&arquivo[1..], &itens[1..]);

        let pasta = renomear_favoritos(&itens, "A", "C/D", true);
        assert_eq!(
            pasta,
            vec![
                favorito("C/D/x.md", Some("X")),
                favorito("C/D/sub/y.md", None),
                favorito("AB/z.md", None),
                favorito("outro.md", None),
            ]
        );
    }

    #[test]
    fn remover_favoritos_de_pasta() {
        let itens = vec![
            favorito("A/x.md", None),
            favorito("A/sub/y.md", None),
            favorito("AB/z.md", None),
            favorito("A", None),
        ];
        assert_eq!(
            remover_favoritos(&itens, "A", true),
            vec![favorito("AB/z.md", None), favorito("A", None)]
        );
        assert_eq!(
            remover_favoritos(&itens, "A/x.md", false),
            itens[1..].to_vec()
        );
    }

    #[test]
    fn salvar_favoritos_recusa_caminho_invalido() {
        let dados = tempfile::tempdir().unwrap();
        let erro = salvar_favoritos_em(
            dados.path(),
            vec![favorito("ok.md", None), favorito("../fora.md", None)],
        )
        .unwrap_err();
        assert!(erro.contains("inválido"), "mensagem: {erro}");
        assert!(!dados.path().join(ARQUIVO_FAVORITOS).exists());
    }

    #[test]
    fn salvar_favoritos_aceita_pasta() {
        let dados = tempfile::tempdir().unwrap();
        let salvos = salvar_favoritos_em(
            dados.path(),
            vec![favorito("Arquivado", None), favorito("Notas\\a.md", None)],
        )
        .unwrap();
        assert_eq!(
            salvos,
            vec![favorito("Arquivado", None), favorito("Notas/a.md", None)]
        );
    }

    #[test]
    fn salvar_favoritos_tira_repetidos() {
        let dados = tempfile::tempdir().unwrap();
        let salvos = salvar_favoritos_em(
            dados.path(),
            vec![
                favorito("Pasta\\a.md", Some("Primeiro")),
                favorito("b.md", None),
                favorito("Pasta/a.md", Some("Segundo")),
            ],
        )
        .unwrap();
        assert_eq!(
            salvos,
            vec![
                favorito("Pasta/a.md", Some("Primeiro")),
                favorito("b.md", None)
            ]
        );
        let cofre = tempfile::tempdir().unwrap();
        assert_eq!(ler_favoritos_em(dados.path(), cofre.path()), salvos);
    }
}
