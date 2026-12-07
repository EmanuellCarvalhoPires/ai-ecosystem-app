//! Comandos do editor de notas: leitura e gravação de notas, nomes, links, propriedades e propostas.
//! Não exigem o app destravado: só precisam da pasta do cofre configurada.

use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Duration;

use ai_ecosystem_core::pastas;
use ai_ecosystem_notas::anexos::{self, AnexoCriado};
use ai_ecosystem_notas::caminho::{normalizar_relativo, resolver_no_cofre};
use ai_ecosystem_notas::historico;
use ai_ecosystem_notas::nomes::{PropriedadeConhecida, SugestaoLink, SugestaoNota, TituloNota};
use ai_ecosystem_notas::nota::{self, FimDeLinha, NotaLida, ResultadoSalvar, VersaoNota};
use ai_ecosystem_notas::propostas::Proposta;
use ai_ecosystem_notas::propriedades::{self, Edicao, Propriedades};
use tauri::State;

use super::navegacao::agora_ms;
use super::{texto, EstadoApp};

/// Idade máxima do índice de nomes antes de reler o cofre.
const IDADE_MAXIMA_INDICE: Duration = Duration::from_secs(3);

/// Lê a pasta do cofre sem segurar o Mutex do serviço depois.
pub(crate) async fn pasta_do_cofre(estado: &EstadoApp) -> Result<PathBuf, String> {
    let pasta = estado.servico.lock().await.estado().pasta_cofre;
    pasta
        .map(PathBuf::from)
        .ok_or_else(|| "O cofre ainda não foi configurado.".to_string())
}

/// Espera o trabalho de disco rodar fora do executor assíncrono.
pub(crate) async fn em_segundo_plano<T, F>(trabalho: F) -> Result<T, String>
where
    T: Send + 'static,
    F: FnOnce() -> Result<T, String> + Send + 'static,
{
    tokio::task::spawn_blocking(trabalho).await.map_err(texto)?
}

/// Lê uma nota do cofre.
#[tauri::command]
pub(crate) async fn nota_ler(
    estado: State<'_, EstadoApp>,
    caminho: String,
) -> Result<NotaLida, String> {
    let cofre = pasta_do_cofre(&estado).await?;
    em_segundo_plano(move || nota::ler_nota(&cofre, &caminho).map_err(texto)).await
}

/// Salva uma nota se o arquivo ainda estiver na versão base.
#[tauri::command]
pub(crate) async fn nota_salvar(
    estado: State<'_, EstadoApp>,
    caminho: String,
    texto: String,
    fim_de_linha: FimDeLinha,
    bom: bool,
    versao_base: String,
) -> Result<ResultadoSalvar, String> {
    let cofre = pasta_do_cofre(&estado).await?;
    em_segundo_plano(move || {
        let resultado =
            nota::salvar_nota(&cofre, &caminho, &texto, fim_de_linha, bom, &versao_base)
                .map_err(super::texto)?;
        if matches!(resultado, ResultadoSalvar::Gravado { .. }) {
            // O histórico é de melhor esforço: qualquer erro é ignorado.
            let _ = guardar_no_historico(&cofre, &caminho);
        }
        Ok(resultado)
    })
    .await
}

/// Guarda no histórico o conteúdo que ficou no disco depois de salvar (respeita o intervalo
/// mínimo entre versões). Devolve `None` em qualquer falha.
fn guardar_no_historico(cofre: &Path, caminho: &str) -> Option<bool> {
    let real = resolver_no_cofre(cofre, caminho).ok()?;
    let texto_disco = std::fs::read_to_string(real).ok()?;
    let normalizado = normalizar_relativo(caminho).ok()?;
    let pasta_historico = pastas::pasta_dados().join(pastas::PASTA_HISTORICO);
    historico::registrar_versao(
        &pasta_historico,
        &normalizado,
        &texto_disco,
        agora_ms(),
        false,
    )
    .ok()
}

/// Normaliza o fim de linha de uma nota para `fim_de_linha` (`lf` ou `crlf`), grava no disco e
/// devolve a nota relida (liberada para edição).
#[tauri::command]
pub(crate) async fn nota_normalizar_fim_de_linha(
    estado: State<'_, EstadoApp>,
    caminho: String,
    fim_de_linha: FimDeLinha,
    versao_base: String,
) -> Result<NotaLida, String> {
    let cofre = pasta_do_cofre(&estado).await?;
    em_segundo_plano(move || {
        let lida = nota::normalizar_fim_de_linha(&cofre, &caminho, fim_de_linha, &versao_base)
            .map_err(super::texto)?;
        let _ = guardar_no_historico(&cofre, &caminho);
        Ok(lida)
    })
    .await
}

/// Devolve a versão atual da nota no disco, ou nada se ela não existe.
#[tauri::command]
pub(crate) async fn nota_versao(
    estado: State<'_, EstadoApp>,
    caminho: String,
) -> Result<Option<VersaoNota>, String> {
    let cofre = pasta_do_cofre(&estado).await?;
    em_segundo_plano(move || nota::versao_nota(&cofre, &caminho).map_err(texto)).await
}

/// Cria uma nota nova com o texto inicial.
#[tauri::command]
pub(crate) async fn nota_criar(
    estado: State<'_, EstadoApp>,
    caminho: String,
    texto_inicial: String,
) -> Result<NotaLida, String> {
    let cofre = pasta_do_cofre(&estado).await?;
    let cofre_trabalho = cofre.clone();
    let nota = em_segundo_plano(move || {
        nota::criar_nota(&cofre_trabalho, &caminho, &texto_inicial).map_err(texto)
    })
    .await?;
    estado.alcas.notas.indice(&cofre).invalidar();
    let alca_busca = Arc::clone(&estado.alcas.busca);
    let caminho_indice = nota.caminho.clone();
    tokio::task::spawn_blocking(move || {
        alca_busca.atualizar_caminhos(&[caminho_indice]);
    });
    Ok(nota)
}

/// Cria uma nota vazia chamada "Sem título" na raiz do cofre.
#[tauri::command]
pub(crate) async fn nota_nova(estado: State<'_, EstadoApp>) -> Result<NotaLida, String> {
    let cofre = pasta_do_cofre(&estado).await?;
    let cofre_trabalho = cofre.clone();
    let nota =
        em_segundo_plano(move || nota::criar_nota_sem_titulo(&cofre_trabalho).map_err(texto))
            .await?;
    estado.alcas.notas.indice(&cofre).invalidar();
    let alca_busca = Arc::clone(&estado.alcas.busca);
    let caminho_indice = nota.caminho.clone();
    tokio::task::spawn_blocking(move || {
        alca_busca.atualizar_caminhos(&[caminho_indice]);
    });
    Ok(nota)
}

/// Copia um arquivo escolhido pelo usuário para a pasta de anexos do cofre, sem sobrescrever.
#[tauri::command]
pub(crate) async fn nota_anexar(
    estado: State<'_, EstadoApp>,
    origem: String,
) -> Result<AnexoCriado, String> {
    let cofre = pasta_do_cofre(&estado).await?;
    em_segundo_plano(move || anexos::anexar_arquivo(&cofre, Path::new(&origem)).map_err(texto))
        .await
}

/// Decodifica texto percent-encoded (UTF-8) vindo de cabeçalhos HTTP do IPC.
fn decodificar_cabecalho(bruto: &str) -> Result<String, String> {
    let bytes = bruto.as_bytes();
    let mut saida = Vec::with_capacity(bytes.len());
    let mut i = 0usize;
    while i < bytes.len() {
        if bytes[i] == b'%' {
            if i + 2 >= bytes.len() {
                return Err("Cabeçalho com codificação percentual inválida.".to_string());
            }
            let h1 = (bytes[i + 1] as char)
                .to_digit(16)
                .ok_or_else(|| "Cabeçalho com codificação percentual inválida.".to_string())?;
            let h2 = (bytes[i + 2] as char)
                .to_digit(16)
                .ok_or_else(|| "Cabeçalho com codificação percentual inválida.".to_string())?;
            saida.push(((h1 << 4) | h2) as u8);
            i += 3;
        } else {
            saida.push(bytes[i]);
            i += 1;
        }
    }
    String::from_utf8(saida).map_err(|_| "Cabeçalho com UTF-8 inválido.".to_string())
}

/// Grava um arquivo recebido no corpo bruto do IPC na pasta de anexos do cofre (até 200 MB).
#[tauri::command]
pub(crate) async fn nota_anexar_bytes(
    request: tauri::ipc::Request<'_>,
    estado: State<'_, EstadoApp>,
) -> Result<AnexoCriado, String> {
    let nome = request
        .headers()
        .get("x-nome")
        .and_then(|v| v.to_str().ok())
        .map(decodificar_cabecalho)
        .transpose()?
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
        .ok_or_else(|| "Cabeçalho x-nome ausente.".to_string())?;

    let tauri::ipc::InvokeBody::Raw(bytes) = request.body() else {
        return Err("Corpo binário esperado ao anexar arquivo.".to_string());
    };
    anexos::validar_tamanho(bytes.len() as u64).map_err(texto)?;
    let dados = bytes.clone();
    let cofre = pasta_do_cofre(&estado).await?;
    em_segundo_plano(move || anexos::anexar_bytes(&cofre, &nome, &dados).map_err(texto)).await
}

/// Sugere notas pelo nome para o seletor de notas (e opcionalmente `.canvas` / `.base`).
#[tauri::command]
pub(crate) async fn notas_sugerir(
    estado: State<'_, EstadoApp>,
    consulta: String,
    limite: usize,
    incluir_outros: Option<bool>,
) -> Result<Vec<SugestaoNota>, String> {
    let cofre = pasta_do_cofre(&estado).await?;
    let indice = estado.alcas.notas.indice(&cofre);
    let incluir = incluir_outros.unwrap_or(false);
    em_segundo_plano(move || {
        indice.atualizar_se_velho(IDADE_MAXIMA_INDICE);
        if incluir {
            Ok(indice.sugerir_abertura(&consulta, limite))
        } else {
            Ok(indice.sugerir_notas(&consulta, limite))
        }
    })
    .await
}

/// Sugere links para o autocompletar de `[[`.
#[tauri::command]
pub(crate) async fn links_sugerir(
    estado: State<'_, EstadoApp>,
    consulta: String,
    origem: String,
    limite: usize,
) -> Result<Vec<SugestaoLink>, String> {
    let cofre = pasta_do_cofre(&estado).await?;
    let indice = estado.alcas.notas.indice(&cofre);
    em_segundo_plano(move || {
        indice.atualizar_se_velho(IDADE_MAXIMA_INDICE);
        Ok(indice.sugerir_links(&consulta, &origem, limite))
    })
    .await
}

/// Resolve um link para o caminho da nota, se existir.
#[tauri::command]
pub(crate) async fn link_resolver(
    estado: State<'_, EstadoApp>,
    link: String,
    origem: String,
) -> Result<Option<String>, String> {
    let cofre = pasta_do_cofre(&estado).await?;
    let indice = estado.alcas.notas.indice(&cofre);
    em_segundo_plano(move || {
        indice.atualizar_se_velho(IDADE_MAXIMA_INDICE);
        Ok(indice.resolver(&link, &origem))
    })
    .await
}

/// Lista os títulos (cabeçalhos) de uma nota.
#[tauri::command]
pub(crate) async fn nota_titulos(
    estado: State<'_, EstadoApp>,
    caminho: String,
) -> Result<Vec<TituloNota>, String> {
    let cofre = pasta_do_cofre(&estado).await?;
    let indice = estado.alcas.notas.indice(&cofre);
    em_segundo_plano(move || indice.titulos(&caminho).map_err(texto)).await
}

/// Lista as propriedades que existem no cofre (nas notas e em `.obsidian/types.json`), com o tipo.
#[tauri::command]
pub(crate) async fn propriedades_conhecidas(
    estado: State<'_, EstadoApp>,
) -> Result<Vec<PropriedadeConhecida>, String> {
    let cofre = pasta_do_cofre(&estado).await?;
    let indice = estado.alcas.notas.indice(&cofre);
    em_segundo_plano(move || Ok(indice.propriedades_conhecidas())).await
}

/// Lê as propriedades do frontmatter de um texto, sem tocar no disco.
#[tauri::command]
pub(crate) async fn propriedades_ler(texto: String) -> Result<Propriedades, String> {
    Ok(propriedades::ler_propriedades(&texto))
}

/// Aplica uma edição de propriedade ao texto e devolve o texto novo.
#[tauri::command]
pub(crate) async fn propriedades_aplicar(texto: String, edicao: Edicao) -> Result<String, String> {
    propriedades::aplicar_edicao(&texto, &edicao).map_err(super::texto)
}

/// Lista as propostas de edição pendentes, de uma nota ou de todas.
#[tauri::command]
pub(crate) async fn propostas_listar(
    estado: State<'_, EstadoApp>,
    caminho: Option<String>,
) -> Result<Vec<Proposta>, String> {
    Ok(estado.alcas.notas.propostas().listar(caminho.as_deref()))
}

/// Descarta uma proposta; devolve se ela existia.
#[tauri::command]
pub(crate) async fn proposta_descartar(
    estado: State<'_, EstadoApp>,
    id: String,
) -> Result<bool, String> {
    Ok(estado.alcas.notas.propostas().descartar(&id))
}

/// Total de notas do cofre no índice.
#[tauri::command]
pub(crate) async fn cofre_notas_total(estado: State<'_, EstadoApp>) -> Result<usize, String> {
    let cofre = pasta_do_cofre(&estado).await?;
    let indice = estado.alcas.notas.indice(&cofre);
    em_segundo_plano(move || {
        indice.atualizar_se_velho(IDADE_MAXIMA_INDICE);
        Ok(indice.total_notas())
    })
    .await
}

/// Localiza uma nota que saiu do `caminho_antigo` (movida ou renomeada) dentro do cofre.
/// Devolve `Ok(None)` quando o caminho antigo ainda existe ou nenhuma nota corresponde.
pub(crate) fn localizar_nota_movida(
    cofre: &Path,
    caminho_antigo: &str,
    versao_base: &str,
    texto_atual: &str,
) -> Result<Option<String>, String> {
    if let Ok(real_antigo) = resolver_no_cofre(cofre, caminho_antigo) {
        if real_antigo.is_file() {
            return Ok(None);
        }
    }

    let nome_antigo = caminho_antigo
        .replace('\\', "/")
        .rsplit('/')
        .next()
        .unwrap_or(caminho_antigo)
        .to_string();

    let varredura = ai_ecosystem_index::cofre::varrer(cofre);
    let notas_md: Vec<&str> = varredura
        .arquivos
        .values()
        .filter(|a| a.extensao == "md")
        .map(|a| a.caminho.as_str())
        .collect();

    // 1) Versão base (hash SHA-256 exato do conteúdo no disco).
    if !versao_base.is_empty() {
        let mut por_versao: Vec<&str> = Vec::new();
        for &cam in &notas_md {
            if let Ok(Some(v)) = nota::versao_nota(cofre, cam) {
                if v.versao == versao_base {
                    por_versao.push(cam);
                }
            }
        }
        if !por_versao.is_empty() {
            if let Some(&mesmo_nome) = por_versao
                .iter()
                .find(|&&c| c.rsplit('/').next() == Some(nome_antigo.as_str()))
            {
                return Ok(Some(mesmo_nome.to_string()));
            }
            return Ok(Some(por_versao[0].to_string()));
        }
    }

    // 2) Conteúdo normalizado (\r\n -> \n), apenas quando único no cofre.
    if !texto_atual.is_empty() {
        let texto_norm = texto_atual.replace("\r\n", "\n");
        let mut por_texto: Vec<&str> = Vec::new();
        for &cam in &notas_md {
            let Ok(real) = resolver_no_cofre(cofre, cam) else {
                continue;
            };
            let Ok(conteudo) = std::fs::read_to_string(&real) else {
                continue;
            };
            let sem_bom = conteudo.strip_prefix('\u{feff}').unwrap_or(&conteudo);
            if sem_bom.replace("\r\n", "\n") == texto_norm {
                por_texto.push(cam);
            }
        }
        if por_texto.len() == 1 {
            return Ok(Some(por_texto[0].to_string()));
        }
    }

    // 3) Único arquivo .md com o mesmo nome no cofre.
    let por_nome: Vec<&str> = notas_md
        .iter()
        .copied()
        .filter(|&c| c.rsplit('/').next() == Some(nome_antigo.as_str()))
        .collect();
    if por_nome.len() == 1 {
        return Ok(Some(por_nome[0].to_string()));
    }

    Ok(None)
}

/// Tenta localizar no cofre uma nota que saiu do caminho original (movida ou renomeada).
#[tauri::command]
pub(crate) async fn nota_localizar_movida(
    estado: State<'_, EstadoApp>,
    caminho_antigo: String,
    versao_base: String,
    texto_atual: String,
) -> Result<Option<String>, String> {
    let cofre = pasta_do_cofre(&estado).await?;
    em_segundo_plano(move || {
        localizar_nota_movida(&cofre, &caminho_antigo, &versao_base, &texto_atual)
    })
    .await
}

#[cfg(test)]
mod testes {
    use super::localizar_nota_movida;
    use ai_ecosystem_notas::nota;
    use std::fs;
    use std::path::Path;

    fn escrever(cofre: &Path, relativo: &str, texto: &str) {
        let destino = cofre.join(relativo);
        fs::create_dir_all(destino.parent().expect("pai")).expect("criar pasta");
        fs::write(destino, texto).expect("gravar arquivo");
    }

    #[test]
    fn retorna_none_quando_caminho_antigo_ainda_existe() {
        let dir = tempfile::tempdir().expect("tempdir");
        escrever(dir.path(), "nota.md", "conteudo");
        let versao = nota::versao_nota(dir.path(), "nota.md")
            .expect("versao")
            .expect("existe")
            .versao;

        let achada =
            localizar_nota_movida(dir.path(), "nota.md", &versao, "conteudo").expect("localizar");
        assert_eq!(achada, None);
    }

    #[test]
    fn localiza_por_versao_preferindo_mesmo_nome() {
        let dir = tempfile::tempdir().expect("tempdir");
        escrever(dir.path(), "pasta/copia.md", "texto identico");
        escrever(dir.path(), "arquivo/alvo.md", "texto identico");
        let versao = nota::versao_nota(dir.path(), "arquivo/alvo.md")
            .expect("versao")
            .expect("existe")
            .versao;

        let achada = localizar_nota_movida(dir.path(), "alvo.md", &versao, "").expect("localizar");
        assert_eq!(achada.as_deref(), Some("arquivo/alvo.md"));
    }

    #[test]
    fn localiza_por_texto_normalizado_quando_versao_nao_bate() {
        let dir = tempfile::tempdir().expect("tempdir");
        escrever(dir.path(), "sub/renomeada.md", "linha 1\r\nlinha 2");

        let achada =
            localizar_nota_movida(dir.path(), "original.md", "hash-antigo", "linha 1\nlinha 2")
                .expect("localizar");
        assert_eq!(achada.as_deref(), Some("sub/renomeada.md"));
    }

    #[test]
    fn localiza_por_nome_unico_quando_conteudo_mudou() {
        let dir = tempfile::tempdir().expect("tempdir");
        escrever(dir.path(), "nova-pasta/minha.md", "texto atualizado");

        let achada =
            localizar_nota_movida(dir.path(), "antiga/minha.md", "hash-antigo", "texto antigo")
                .expect("localizar");
        assert_eq!(achada.as_deref(), Some("nova-pasta/minha.md"));
    }

    #[test]
    fn retorna_none_quando_apagada_ou_ambigua() {
        let dir = tempfile::tempdir().expect("tempdir");
        escrever(dir.path(), "a/mesma.md", "texto a");
        escrever(dir.path(), "b/mesma.md", "texto b");

        let achada = localizar_nota_movida(
            dir.path(),
            "mesma.md",
            "hash-inexistente",
            "texto inexistente",
        )
        .expect("localizar");
        assert_eq!(achada, None);
    }
}
