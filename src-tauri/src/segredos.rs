//! Comandos do cofre de segredos (Environment Keys): segredos, valores, catálogo de API, senha e recuperação.

use std::path::PathBuf;
use std::sync::Arc;

use ai_ecosystem_core::pastas;
use ai_ecosystem_core::servico::EstadoServico;
use ai_ecosystem_vault::importacao::{self, RelatorioImportacao};
use ai_ecosystem_vault::modelo::{
    AlteracaoSegredo, AlteracaoValor, NovoSegredo, NovoValor, SegredoResumo, ValorResumo,
};
use ai_ecosystem_vault::pedidos::PedidoSegredo;
use ai_ecosystem_vault::servico::{AlcaSegredos, EstadoSegredos, ServicoSegredos};
use tauri::{AppHandle, State};
use tauri_plugin_dialog::DialogExt;

use crate::bandeja::{avisar_mudanca, emitir_estado_atual};
use crate::{texto, EstadoApp};

/// Erro exibido quando comandos do cofre de segredos rodam com os segredos travados.
pub(crate) const ERRO_COFRE_FECHADO: &str =
    "Os segredos do Environment Keys estão travados. Libere os segredos para continuar.";

fn exigir_servico_segredos(alca: &AlcaSegredos) -> Result<Arc<ServicoSegredos>, String> {
    alca.servico().ok_or_else(|| ERRO_COFRE_FECHADO.to_string())
}

pub(crate) fn servico_segredos(estado: &EstadoApp) -> Result<Arc<ServicoSegredos>, String> {
    exigir_servico_segredos(&estado.alcas.segredos)
}

#[tauri::command]
pub async fn destravar_segredos(
    app: AppHandle,
    estado: State<'_, EstadoApp>,
    senha: String,
) -> Result<EstadoServico, String> {
    let novo = {
        let mut servico = estado.servico.lock().await;
        servico
            .destravar_segredos(&senha)
            .await
            .map_err(|e| e.to_string())?;
        servico.estado()
    };
    avisar_mudanca(&app, &estado.menu, &novo);
    Ok(novo)
}

#[tauri::command]
pub async fn travar_segredos(
    app: AppHandle,
    estado: State<'_, EstadoApp>,
) -> Result<EstadoServico, String> {
    let novo = {
        let mut servico = estado.servico.lock().await;
        servico.travar_segredos().await.map_err(|e| e.to_string())?;
        servico.estado()
    };
    avisar_mudanca(&app, &estado.menu, &novo);
    Ok(novo)
}

#[tauri::command]
pub async fn estado_segredos(estado: State<'_, EstadoApp>) -> Result<EstadoSegredos, String> {
    if let Some(serv) = estado.alcas.segredos.servico() {
        return tokio::task::spawn_blocking(move || serv.estado_segredos())
            .await
            .map_err(texto);
    }

    let (erro, pasta_cofre) = {
        let servico = estado.servico.lock().await;
        let erro = servico
            .estado_nativos()
            .into_iter()
            .find(|m| m.modulo == ai_ecosystem_vault::MODULO)
            .and_then(|m| m.erro);
        let pasta_cofre = servico.config().map(|c| c.pasta_cofre.clone());
        (erro, pasta_cofre)
    };
    let plugin_tem_cofre = match pasta_cofre {
        Some(pasta) => tokio::task::spawn_blocking(move || importacao::plugin_tem_cofre(&pasta))
            .await
            .map_err(texto)?,
        None => false,
    };
    Ok(EstadoSegredos {
        aberto: false,
        erro,
        segredos: 0,
        valores: 0,
        agrupamentos: 0,
        pacotes: 0,
        tools_api: 0,
        instancias: 0,
        plugin_tem_cofre,
        codigo_pendente: false,
    })
}

/// Resumo do catálogo de API (instâncias, tools e requests) para as telas do Environment Keys.
/// Vem do cache do serviço já em JSON (AIE-52): só a primeira chamada depois de destravar monta
/// o resumo.
#[tauri::command]
pub async fn catalogo_api_resumo(
    estado: State<'_, EstadoApp>,
) -> Result<tauri::ipc::Response, String> {
    let serv = servico_segredos(&estado)?;
    let json = tokio::task::spawn_blocking(move || serv.resumo_catalogo_api_json())
        .await
        .map_err(texto)?;
    Ok(tauri::ipc::Response::new(json.as_str().to_string()))
}

/// `true` quando um `.db` ou uma nota mudou depois da última carga do catálogo de API.
#[tauri::command]
pub async fn catalogo_api_desatualizado(estado: State<'_, EstadoApp>) -> Result<bool, String> {
    Ok(servico_segredos(&estado)?.catalogo_desatualizado())
}

/// Relê os pacotes `.db` e as notas de instância do disco e devolve o resumo novo.
#[tauri::command]
pub async fn recarregar_catalogo_api(
    estado: State<'_, EstadoApp>,
) -> Result<tauri::ipc::Response, String> {
    let serv = servico_segredos(&estado)?;
    let json = tokio::task::spawn_blocking(move || serv.recarregar_catalogo_api())
        .await
        .map_err(texto)?;
    Ok(tauri::ipc::Response::new(json.as_str().to_string()))
}

#[tauri::command]
pub async fn listar_segredos(estado: State<'_, EstadoApp>) -> Result<Vec<SegredoResumo>, String> {
    let serv = servico_segredos(&estado)?;
    Ok(serv.resumo_segredos())
}

#[tauri::command]
pub async fn criar_segredo(
    app: AppHandle,
    estado: State<'_, EstadoApp>,
    novo: NovoSegredo,
) -> Result<(), String> {
    let serv = servico_segredos(&estado)?;
    tokio::task::spawn_blocking(move || serv.criar_segredo(novo))
        .await
        .map_err(texto)?
        .map_err(texto)?;
    emitir_estado_atual(&app, &estado).await;
    Ok(())
}

#[tauri::command]
pub async fn editar_segredo(
    app: AppHandle,
    estado: State<'_, EstadoApp>,
    nome: String,
    alteracao: AlteracaoSegredo,
) -> Result<(), String> {
    let serv = servico_segredos(&estado)?;
    tokio::task::spawn_blocking(move || serv.editar_segredo(&nome, alteracao))
        .await
        .map_err(texto)?
        .map_err(texto)?;
    emitir_estado_atual(&app, &estado).await;
    Ok(())
}

#[tauri::command]
pub async fn remover_segredo(
    app: AppHandle,
    estado: State<'_, EstadoApp>,
    nome: String,
) -> Result<bool, String> {
    let serv = servico_segredos(&estado)?;
    let removeu = tokio::task::spawn_blocking(move || serv.remover_segredo(&nome))
        .await
        .map_err(texto)?
        .map_err(texto)?;
    emitir_estado_atual(&app, &estado).await;
    Ok(removeu)
}

#[tauri::command]
pub async fn listar_valores(estado: State<'_, EstadoApp>) -> Result<Vec<ValorResumo>, String> {
    let serv = servico_segredos(&estado)?;
    Ok(serv.resumo_valores())
}

#[tauri::command]
pub async fn criar_valor(
    app: AppHandle,
    estado: State<'_, EstadoApp>,
    novo: NovoValor,
) -> Result<(), String> {
    let serv = servico_segredos(&estado)?;
    tokio::task::spawn_blocking(move || serv.criar_valor(novo))
        .await
        .map_err(texto)?
        .map_err(texto)?;
    emitir_estado_atual(&app, &estado).await;
    Ok(())
}

#[tauri::command]
pub async fn editar_valor(
    app: AppHandle,
    estado: State<'_, EstadoApp>,
    nome: String,
    alteracao: AlteracaoValor,
) -> Result<(), String> {
    let serv = servico_segredos(&estado)?;
    tokio::task::spawn_blocking(move || serv.editar_valor(&nome, alteracao))
        .await
        .map_err(texto)?
        .map_err(texto)?;
    emitir_estado_atual(&app, &estado).await;
    Ok(())
}

#[tauri::command]
pub async fn remover_valor(
    app: AppHandle,
    estado: State<'_, EstadoApp>,
    nome: String,
) -> Result<bool, String> {
    let serv = servico_segredos(&estado)?;
    let removeu = tokio::task::spawn_blocking(move || serv.remover_valor(&nome))
        .await
        .map_err(texto)?
        .map_err(texto)?;
    emitir_estado_atual(&app, &estado).await;
    Ok(removeu)
}

#[tauri::command]
pub async fn importar_segredos_plugin(
    app: AppHandle,
    estado: State<'_, EstadoApp>,
    senha_plugin: String,
) -> Result<RelatorioImportacao, String> {
    let serv = servico_segredos(&estado)?;
    let relatorio = tokio::task::spawn_blocking(move || serv.importar_do_plugin(&senha_plugin))
        .await
        .map_err(texto)?
        .map_err(texto)?;
    emitir_estado_atual(&app, &estado).await;
    Ok(relatorio)
}

#[tauri::command]
pub async fn codigo_recuperacao_pendente(
    estado: State<'_, EstadoApp>,
) -> Result<Option<String>, String> {
    let _ = servico_segredos(&estado)?;
    Ok(estado
        .alcas
        .segredos
        .codigo_pendente()
        .map(|codigo| codigo.to_string()))
}

#[tauri::command]
pub async fn confirmar_codigo_recuperacao(
    app: AppHandle,
    estado: State<'_, EstadoApp>,
) -> Result<EstadoServico, String> {
    let _ = servico_segredos(&estado)?;
    estado.alcas.segredos.confirmar_codigo_pendente();
    let atual = estado.servico.lock().await.estado();
    avisar_mudanca(&app, &estado.menu, &atual);
    Ok(atual)
}

#[tauri::command]
pub async fn salvar_codigo_recuperacao(app: AppHandle, codigo: String) -> Result<bool, String> {
    let codigo_limpo = codigo.trim().to_string();
    if codigo_limpo.is_empty() {
        return Err("Nenhum código de recuperação disponível para salvar.".to_string());
    }
    let destino: Option<PathBuf> = tokio::task::spawn_blocking(move || {
        let escolhido = app
            .dialog()
            .file()
            .set_title("Salvar código de recuperação")
            .set_file_name("ai-ecosystem-codigo-recuperacao.txt")
            .add_filter("Arquivo de texto", &["txt"])
            .blocking_save_file();
        match escolhido {
            None => Ok(None),
            Some(caminho) => caminho.into_path().map(Some).map_err(|e| e.to_string()),
        }
    })
    .await
    .map_err(texto)??;
    let Some(mut destino) = destino else {
        return Ok(false);
    };
    if destino.extension().is_none() {
        destino.set_extension("txt");
    }
    let conteudo = format!(
        "AI Ecosystem — Código de recuperação\r\n\r\n\
        Guarde este arquivo em um local seguro.\r\n\
        Use este código na tela de destravar para criar uma nova senha caso você a esqueça.\r\n\r\n\
        Código de recuperação:\r\n\
        {codigo_limpo}\r\n"
    );
    tokio::task::spawn_blocking(move || pastas::gravar_atomico(&destino, conteudo.as_bytes()))
        .await
        .map_err(texto)?
        .map_err(texto)?;
    Ok(true)
}

#[tauri::command]
pub async fn gerar_novo_codigo_recuperacao(
    app: AppHandle,
    estado: State<'_, EstadoApp>,
) -> Result<String, String> {
    let serv = servico_segredos(&estado)?;
    let codigo = tokio::task::spawn_blocking(move || serv.novo_codigo())
        .await
        .map_err(texto)?
        .map_err(texto)?;
    emitir_estado_atual(&app, &estado).await;
    Ok(codigo.to_string())
}

#[tauri::command]
pub async fn trocar_senha(
    estado: State<'_, EstadoApp>,
    atual: String,
    nova: String,
) -> Result<(), String> {
    let _ = servico_segredos(&estado)?;
    estado
        .servico
        .lock()
        .await
        .trocar_senha(&atual, &nova)
        .await
        .map_err(texto)
}

#[tauri::command]
pub async fn recuperar_senha(
    app: AppHandle,
    estado: State<'_, EstadoApp>,
    codigo: String,
    nova: String,
) -> Result<usize, String> {
    let descartados = estado
        .servico
        .lock()
        .await
        .recuperar_senha(&codigo, &nova)
        .await
        .map_err(texto)?;
    emitir_estado_atual(&app, &estado).await;
    Ok(descartados)
}

#[tauri::command]
pub async fn pedidos_segredo_pendentes(
    estado: State<'_, EstadoApp>,
) -> Result<Vec<PedidoSegredo>, String> {
    let _ = servico_segredos(&estado)?;
    Ok(estado.alcas.segredos.pedidos().pendentes())
}

#[tauri::command]
pub async fn responder_pedido_segredo(
    estado: State<'_, EstadoApp>,
    id: String,
    resposta: Option<NovoSegredo>,
) -> Result<bool, String> {
    let _ = servico_segredos(&estado)?;
    Ok(estado.alcas.segredos.pedidos().responder(&id, resposta))
}

#[cfg(test)]
mod testes {
    use ai_ecosystem_core::ErroNucleo;

    use super::*;
    use crate::testes_suporte::{porta_livre, PastaTemp};
    use crate::{criar_servico_app, AlcasModulos};

    #[tokio::test]
    async fn ciclo_completo_segredos_troca_travamento_e_recuperacao() {
        use ai_ecosystem_vault::modelo::{Aprovacao, TipoSegredo, ValorSecreto};

        let temp = PastaTemp::nova("segredos");
        let dados = temp.raiz.join("dados");
        let cofre = temp.raiz.join("cofre");
        std::fs::create_dir_all(&dados).expect("criar dados");
        std::fs::create_dir_all(&cofre).expect("criar cofre");

        let alcas = AlcasModulos::novas();
        let alca = Arc::clone(&alcas.segredos);
        let mut servico = criar_servico_app(dados, &alcas).expect("criar servico do app");

        // Ao configurar pela primeira vez, gera o código de recuperação e o mantém idempotente até confirmação.
        servico
            .configurar(cofre, porta_livre(), "senha-inicial-123")
            .await
            .expect("configurar");
        assert!(servico.estado().codigo_pendente);
        let codigo = alca
            .codigo_pendente()
            .expect("codigo pendente ao criar cofre");
        let codigo_repetido = alca
            .codigo_pendente()
            .expect("leitura repetida preserva codigo pendente");
        assert_eq!(codigo.as_str(), codigo_repetido.as_str());
        assert!(alca.confirmar_codigo_pendente());
        assert!(alca.codigo_pendente().is_none());
        assert!(!servico.estado().codigo_pendente);

        // Cria um segredo e emite token.
        {
            let segredos = exigir_servico_segredos(&alca).expect("cofre aberto");
            segredos
                .criar_segredo(NovoSegredo {
                    nome: "CHAVE_API".into(),
                    tipo: TipoSegredo::Bearer,
                    usuario: None,
                    valor: ValorSecreto::novo("segredo-teste-nao-logar"),
                    descricao: "Token de teste".into(),
                    hosts_permitidos: vec!["api.exemplo.com".into()],
                    qualquer_host: false,
                    acesso_total: false,
                    http_localhost: false,
                    posicao_url: false,
                    posicao_corpo: false,
                    aprovacao: Aprovacao::Never,
                })
                .expect("criar segredo");
            assert_eq!(segredos.resumo_segredos().len(), 1);
        }

        let token_app = servico
            .emitir_token("agente", "claude-code")
            .expect("emitir token");
        assert!(!token_app.is_empty());

        // Troca a senha destravado: senha antiga para de abrir; nova senha abre e mantém segredo.
        servico
            .trocar_senha("senha-inicial-123", "senha-trocada-456")
            .await
            .expect("trocar senha");
        servico.travar().await.expect("travar");
        assert_eq!(
            exigir_servico_segredos(&alca).err(),
            Some(ERRO_COFRE_FECHADO.to_string())
        );

        let err_antiga = servico.destravar("senha-inicial-123").await.unwrap_err();
        assert!(matches!(err_antiga, ErroNucleo::SenhaIncorreta));

        servico
            .destravar("senha-trocada-456")
            .await
            .expect("destravar com nova senha");
        assert_eq!(
            exigir_servico_segredos(&alca)
                .expect("cofre reaberto")
                .resumo_segredos()
                .len(),
            1
        );

        // Recuperação exige app travado e recifra o cofre para a nova senha.
        assert!(servico
            .recuperar_senha(&codigo, "senha-recuperada-789")
            .await
            .is_err());
        servico.travar().await.expect("travar para recuperar");
        let descartados = servico
            .recuperar_senha(&codigo, "senha-recuperada-789")
            .await
            .expect("recuperar senha");
        assert_eq!(descartados, 0);

        servico
            .destravar("senha-recuperada-789")
            .await
            .expect("destravar apos recuperacao");
        let resumo = exigir_servico_segredos(&alca)
            .expect("cofre aberto apos recuperacao")
            .resumo_segredos();
        assert_eq!(resumo.len(), 1);
        assert_eq!(resumo[0].nome, "CHAVE_API");

        servico.travar().await.expect("travar no fim");
    }
}
